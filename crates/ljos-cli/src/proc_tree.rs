//! Processes above this one, each named by its pid and its start time, so
//! a pid the kernel has since handed to another process is not taken for
//! the one that was recorded. Read from `/proc` on Linux and `libproc` and
//! `sysctl` on macOS; elsewhere every list is empty and nothing is alive.

use std::path::{Path, PathBuf};

/// One process: its pid, when it started (clock ticks after boot), and its
/// name at the time it was read.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Proc {
    pub pid: u32,
    pub start: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub comm: String,
}

impl Proc {
    /// The same process: the name may change at exec, the start does not.
    #[must_use]
    pub fn same(&self, other: &Self) -> bool {
        self.pid == other.pid && self.start == other.start
    }
}

/// How far up a chain is read.
const DEPTH: usize = 32;

#[derive(Clone)]
struct Stat {
    comm: String,
    dead: bool,
    ppid: u32,
    start: u64,
}

/// One process's stat. Inside a hook, the processes above this one are
/// read once: a hook walks the tree from several places and is gone in
/// well under a second. A server that lives for hours watches its parent
/// through this, so outside a hook every read is fresh, and a child this
/// process reaps reads as gone everywhere.
fn stat(pid: u32) -> Option<Stat> {
    if let Some(found) = ancestor_stats()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(&pid)
    {
        return found.clone();
    }
    stat_read(pid)
}

type AncestorStats = std::sync::Mutex<std::collections::HashMap<u32, Option<Stat>>>;

/// The stats of the processes above this one, filled by the first walk
/// up from this process ([`above`] on this pid).
fn ancestor_stats() -> &'static AncestorStats {
    static STATS: std::sync::OnceLock<AncestorStats> = std::sync::OnceLock::new();
    STATS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

#[cfg(target_os = "linux")]
fn stat_read(pid: u32) -> Option<Stat> {
    // A name need not be UTF-8. The fields after it are.
    let raw = std::fs::read(format!("/proc/{pid}/stat")).ok()?;
    stat_line(&String::from_utf8_lossy(&raw))
}

/// One `/proc/PID/stat` line. After the name come the state, the parent
/// and, as fields 20 and 22 of proc_pid_stat(5), the thread count and the
/// start time.
#[cfg(target_os = "linux")]
fn stat_line(raw: &str) -> Option<Stat> {
    let open = raw.find('(')?;
    let close = raw.rfind(')')?;
    let comm = raw.get(open + 1..close)?.to_string();
    let rest: Vec<&str> = raw.get(close + 1..)?.split_whitespace().collect();
    // The first thread of a process can end while its other threads run
    // on. Its state reads as a zombie then, and the count stays above one.
    let threads: u32 = rest.get(17)?.parse().ok()?;
    Some(Stat {
        comm,
        dead: matches!(*rest.first()?, "Z" | "X" | "x") && threads <= 1,
        ppid: rest.get(1)?.parse().ok()?,
        start: rest.get(19)?.parse().ok()?,
    })
}

#[cfg(target_os = "macos")]
fn stat_read(pid: u32) -> Option<Stat> {
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = libc::c_int::try_from(std::mem::size_of::<libc::proc_bsdinfo>()).ok()?;
    // SAFETY: the buffer is a zeroed proc_bsdinfo of the size passed.
    // The argument 1 makes the kernel answer for a zombie as well.
    let n = unsafe {
        libc::proc_pidinfo(
            libc::c_int::try_from(pid).ok()?,
            libc::PROC_PIDTBSDINFO,
            1,
            std::ptr::addr_of_mut!(info).cast(),
            size,
        )
    };
    if n != size {
        // The full record is the owner's or root's to read. A process
        // another user owns (launchd, sshd, a login shell's parent) still
        // answers the short record, so the walk does not stop below it.
        return short_stat(pid);
    }
    let comm: Vec<u8> = info
        .pbi_comm
        .iter()
        .take_while(|c| **c != 0)
        .map(|c| c.to_ne_bytes()[0])
        .collect();
    let start = info
        .pbi_start_tvsec
        .saturating_mul(1_000_000)
        .saturating_add(info.pbi_start_tvusec);
    Some(Stat {
        comm: String::from_utf8_lossy(&comm).into_owned(),
        dead: info.pbi_status == libc::SZOMB,
        ppid: info.pbi_ppid,
        start,
    })
}

/// `pid`'s parent, name and state from the short BSD record, which any
/// user may read, and its start time from `kern.proc.pid`.
#[cfg(target_os = "macos")]
fn short_stat(pid: u32) -> Option<Stat> {
    let mut info: libc::proc_bsdshortinfo = unsafe { std::mem::zeroed() };
    let size = libc::c_int::try_from(std::mem::size_of::<libc::proc_bsdshortinfo>()).ok()?;
    // SAFETY: the buffer is a zeroed proc_bsdshortinfo of the size passed.
    // The argument 1 makes the kernel answer for a zombie as well.
    let n = unsafe {
        libc::proc_pidinfo(
            libc::c_int::try_from(pid).ok()?,
            libc::PROC_PIDT_SHORTBSDINFO,
            1,
            std::ptr::addr_of_mut!(info).cast(),
            size,
        )
    };
    if n != size {
        return None;
    }
    let comm: Vec<u8> = info
        .pbsi_comm
        .iter()
        .take_while(|c| **c != 0)
        .map(|c| c.to_ne_bytes()[0])
        .collect();
    Some(Stat {
        comm: String::from_utf8_lossy(&comm).into_owned(),
        dead: info.pbsi_status == libc::SZOMB,
        ppid: info.pbsi_ppid,
        start: kern_proc_start(pid)?,
    })
}

/// The start time `kern.proc.pid` gives for `pid`, in microseconds. A
/// `struct kinfo_proc` opens with `kp_proc.p_un`, whose `p_starttime` is a
/// `struct timeval`: seconds as an `i64`, then microseconds as an `i32`.
#[cfg(target_os = "macos")]
fn kern_proc_start(pid: u32) -> Option<u64> {
    let mut mib = [
        libc::CTL_KERN,
        libc::KERN_PROC,
        libc::KERN_PROC_PID,
        libc::c_int::try_from(pid).ok()?,
    ];
    let mut buf = [0u8; 1024];
    let mut len: libc::size_t = buf.len();
    // SAFETY: the buffer and its length are passed together; sysctl writes
    // at most `len` bytes and stores how many it wrote.
    let rc = unsafe {
        libc::sysctl(
            mib.as_mut_ptr(),
            4,
            buf.as_mut_ptr().cast(),
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    if rc != 0 || len < 12 {
        return None;
    }
    let sec = i64::from_ne_bytes(buf[0..8].try_into().ok()?);
    let usec = i32::from_ne_bytes(buf[8..12].try_into().ok()?);
    let sec = u64::try_from(sec).ok()?;
    let usec = u64::try_from(usec).ok()?;
    Some(sec.saturating_mul(1_000_000).saturating_add(usec))
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn stat_read(_pid: u32) -> Option<Stat> {
    None
}

/// The process `pid` names now.
#[must_use]
pub fn of(pid: u32) -> Option<Proc> {
    stat(pid).map(|s| Proc {
        pid,
        start: s.start,
        comm: s.comm,
    })
}

/// The processes above `pid`, nearest first, up to and including pid 1:
/// in a container that may be the harness itself.
#[must_use]
pub fn above(pid: u32) -> Vec<Proc> {
    let own = pid == std::process::id();
    let mut out = Vec::new();
    let mut next = stat(pid).map(|s| s.ppid);
    while let Some(p) = next.filter(|&p| p > 0 && out.len() < DEPTH) {
        let Some(s) = stat(p) else {
            break;
        };
        if own && std::env::var_os("LJOS_IN_HOOK").is_some() {
            ancestor_stats()
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .entry(p)
                .or_insert_with(|| Some(s.clone()));
        }
        next = Some(s.ppid);
        out.push(Proc {
            pid: p,
            start: s.start,
            comm: s.comm,
        });
    }
    out
}

/// The processes above this one, nearest first. Walked once: a process
/// does not move in the tree, and a hook asks for its ancestors from
/// several places in one call.
#[must_use]
pub fn ancestors() -> Vec<Proc> {
    static WALKED: std::sync::OnceLock<Vec<Proc>> = std::sync::OnceLock::new();
    WALKED.get_or_init(|| above(std::process::id())).clone()
}

/// `pid`'s parent and its own name.
fn parent_and_name(pid: u32) -> Option<(u32, String)> {
    stat(pid).map(|s| (s.ppid, s.comm))
}

fn split_environ(raw: &[u8]) -> Vec<(String, String)> {
    raw.split(|b| *b == 0)
        .filter_map(|kv| {
            let kv = String::from_utf8_lossy(kv);
            let (k, v) = kv.split_once('=')?;
            Some((k.to_string(), v.to_string()))
        })
        .collect()
}

/// The environment `pid` was started with. A program it runs can set its
/// own variables, but cannot change what its parent was started with.
#[cfg(target_os = "linux")]
#[must_use]
pub fn environ(pid: u32) -> Option<Vec<(String, String)>> {
    std::fs::read(format!("/proc/{pid}/environ"))
        .ok()
        .map(|raw| split_environ(&raw))
}

#[cfg(target_os = "macos")]
fn procargs2_buf(pid: u32) -> Option<Vec<u8>> {
    let mut mib = [
        libc::CTL_KERN,
        libc::KERN_PROCARGS2,
        libc::c_int::try_from(pid).ok()?,
    ];
    let mut size: libc::size_t = 0;
    // SAFETY: a null buffer asks sysctl for the size alone.
    let asked = unsafe {
        libc::sysctl(
            mib.as_mut_ptr(),
            3,
            std::ptr::null_mut(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if asked != 0 || size < 4 {
        return None;
    }
    let mut buf = vec![0u8; size];
    // SAFETY: buf holds the size sysctl reported.
    let read = unsafe {
        libc::sysctl(
            mib.as_mut_ptr(),
            3,
            buf.as_mut_ptr().cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if read != 0 {
        return None;
    }
    buf.truncate(size);
    Some(buf)
}

#[cfg(target_os = "macos")]
#[must_use]
pub fn environ(pid: u32) -> Option<Vec<(String, String)>> {
    let buf = procargs2_buf(pid)?;
    // argc, the executable path and its padding, argc words, then the
    // environment up to an empty string.
    let argc = usize::try_from(i32::from_ne_bytes(buf.get(..4)?.try_into().ok()?)).ok()?;
    let mut words = buf[4..]
        .split(|b| *b == 0)
        .skip(1)
        .skip_while(|w| w.is_empty());
    for _ in 0..argc {
        words.next()?;
    }
    let env: Vec<u8> = words
        .take_while(|w| !w.is_empty())
        .flat_map(|w| w.iter().copied().chain([0]))
        .collect();
    Some(split_environ(&env))
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
#[must_use]
pub fn environ(_pid: u32) -> Option<Vec<(String, String)>> {
    None
}

/// The command-line words of `pid`.
#[cfg(target_os = "linux")]
#[must_use]
pub fn argv(pid: u32) -> Option<Vec<String>> {
    let raw = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let words: Vec<String> = raw
        .split(|b| *b == 0)
        .filter(|w| !w.is_empty())
        .map(|w| String::from_utf8_lossy(w).into_owned())
        .collect();
    (!words.is_empty()).then_some(words)
}

#[cfg(target_os = "macos")]
#[must_use]
pub fn argv(pid: u32) -> Option<Vec<String>> {
    let buf = procargs2_buf(pid)?;
    let argc = usize::try_from(i32::from_ne_bytes(buf.get(..4)?.try_into().ok()?)).ok()?;
    if argc == 0 {
        return None;
    }
    let words: Vec<String> = buf[4..]
        .split(|b| *b == 0)
        .skip(1)
        .skip_while(|w| w.is_empty())
        .take(argc)
        .filter(|w| !w.is_empty())
        .map(|w| String::from_utf8_lossy(w).into_owned())
        .collect();
    (!words.is_empty()).then_some(words)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
#[must_use]
pub fn argv(_pid: u32) -> Option<Vec<String>> {
    None
}

/// The executable path of `pid`.
#[cfg(target_os = "linux")]
#[must_use]
pub fn exe(pid: u32) -> Option<PathBuf> {
    std::fs::read_link(format!("/proc/{pid}/exe")).ok()
}

#[cfg(target_os = "macos")]
#[must_use]
pub fn exe(pid: u32) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt as _;
    let mut buf = [0u8; 4096];
    // SAFETY: proc_pidpath writes at most `buf.len()` bytes into `buf`.
    let len = unsafe {
        libc::proc_pidpath(
            libc::c_int::try_from(pid).ok()?,
            buf.as_mut_ptr().cast(),
            u32::try_from(buf.len()).ok()?,
        )
    };
    let len = usize::try_from(len)
        .ok()
        .filter(|&n| n > 0 && n <= buf.len())?;
    Some(PathBuf::from(std::ffi::OsStr::from_bytes(&buf[..len])))
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
#[must_use]
pub fn exe(_pid: u32) -> Option<PathBuf> {
    None
}

/// The working directory of `pid`.
#[cfg(target_os = "linux")]
#[must_use]
pub fn cwd(pid: u32) -> Option<PathBuf> {
    std::fs::read_link(format!("/proc/{pid}/cwd")).ok()
}

#[cfg(target_os = "macos")]
#[must_use]
pub fn cwd(pid: u32) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt as _;
    let mut info: libc::proc_vnodepathinfo = unsafe { std::mem::zeroed() };
    let size = libc::c_int::try_from(std::mem::size_of::<libc::proc_vnodepathinfo>()).ok()?;
    // SAFETY: the buffer is a zeroed proc_vnodepathinfo of the size passed.
    let n = unsafe {
        libc::proc_pidinfo(
            libc::c_int::try_from(pid).ok()?,
            libc::PROC_PIDVNODEPATHINFO,
            0,
            std::ptr::addr_of_mut!(info).cast(),
            size,
        )
    };
    if n != size {
        return None;
    }
    let bytes: Vec<u8> = info
        .pvi_cdir
        .vip_path
        .iter()
        .flatten()
        .take_while(|c| **c != 0)
        .map(|c| c.to_ne_bytes()[0])
        .collect();
    (!bytes.is_empty()).then(|| PathBuf::from(std::ffi::OsStr::from_bytes(&bytes)))
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
#[must_use]
pub fn cwd(_pid: u32) -> Option<PathBuf> {
    None
}

/// The process the nearest runner on this process's chain started: the
/// shell it opened for a tool call, or this process when the runner ran
/// it directly. `None` when the chain reaches the person's session or the
/// top without a runner.
#[must_use]
pub fn started_by_runner() -> Option<u32> {
    let mut child = std::process::id();
    for _ in 0..DEPTH {
        let (ppid, _) = parent_and_name(child)?;
        if ppid == 0 {
            return None;
        }
        let (_, comm) = parent_and_name(ppid)?;
        if crate::is_harness_process(ppid, &comm) {
            return Some(child);
        }
        if crate::is_session(&comm) || ppid == 1 {
            return None;
        }
        child = ppid;
    }
    None
}

/// Whether `p` still runs: the same pid with the same start, and not a
/// zombie waiting to be reaped.
#[must_use]
pub fn alive(p: &Proc) -> bool {
    stat(p.pid).is_some_and(|s| s.start == p.start && !s.dead)
}

/// Whether `pid` names a process that can still do something: one the
/// kernel knows, and not a zombie that waits for its parent to collect it.
/// A zombie holds no file, no lock and no memory, and its pid still answers
/// a signal. A process of another user counts as running.
#[must_use]
pub fn running(pid: u32) -> bool {
    let Ok(raw) = libc::pid_t::try_from(pid) else {
        return false;
    };
    if raw <= 0 {
        return false;
    }
    let known = || {
        // SAFETY: signal 0 delivers nothing. It asks whether `raw` exists.
        let answer = unsafe { libc::kill(raw, 0) };
        answer == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
    };
    if !known() {
        return false;
    }
    // Read now, and not from what a hook saw of its ancestors at its start.
    match stat_read(pid) {
        Some(stat) => !stat.dead,
        // The process ended between the two looks, or this system has no
        // state to read. The signal tells the two apart.
        None => known(),
    }
}

/// This boot, so a process recorded before a reboot or on another machine
/// never matches one here.
#[must_use]
pub fn boot() -> &'static str {
    static BOOT: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    BOOT.get_or_init(|| {
        raw_boot_id()
            .map(|s| {
                s.trim()
                    .chars()
                    .filter(char::is_ascii_hexdigit)
                    .take(12)
                    .collect()
            })
            .filter(|s: &String| !s.is_empty())
            .unwrap_or_else(|| "-".into())
    })
}

#[cfg(target_os = "linux")]
fn raw_boot_id() -> Option<String> {
    std::fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()
}

#[cfg(target_os = "macos")]
fn raw_boot_id() -> Option<String> {
    let mut buf = [0u8; 64];
    let mut size = buf.len();
    // SAFETY: buf holds `size` bytes, and sysctlbyname writes at most `size`.
    let rc = unsafe {
        libc::sysctlbyname(
            c"kern.bootsessionuuid".as_ptr(),
            buf.as_mut_ptr().cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if rc != 0 || size == 0 {
        return None;
    }
    let end = buf[..size].iter().position(|&b| b == 0).unwrap_or(size);
    String::from_utf8(buf[..end].to_vec()).ok()
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn raw_boot_id() -> Option<String> {
    None
}

/// `p` as one word that names it on this machine and boot.
#[must_use]
pub fn token(p: &Proc) -> String {
    format!("{}:{}:{}", boot(), p.pid, p.start)
}

/// Whether the process a [`token`] names still runs here.
#[must_use]
pub fn token_alive(token: &str) -> bool {
    let mut parts = token.splitn(3, ':');
    let (Some(at), Some(pid), Some(start)) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    let (Ok(pid), Ok(start)) = (pid.parse(), start.parse()) else {
        return false;
    };
    at == boot()
        && alive(&Proc {
            pid,
            start,
            comm: String::new(),
        })
}

const SHELLS: &[&str] = &[
    "sh", "bash", "dash", "zsh", "ksh", "mksh", "ash", "yash", "fish", "tcsh", "csh", "busybox",
];

/// Programs that run a command and stand between it and the shell that
/// asked for it.
const WRAPPERS: &[&str] = &[
    "env", "nice", "nohup", "timeout", "stdbuf", "setsid", "ionice", "chrt", "taskset", "time",
    "flock", "sudo", "doas", "xargs",
];

pub(crate) fn is_shell(p: &Proc) -> bool {
    SHELLS.contains(&p.comm.as_str())
}

fn is_wrapper(p: &Proc) -> bool {
    WRAPPERS.contains(&p.comm.as_str())
}

pub(crate) fn is_harness(p: &Proc) -> bool {
    crate::is_harness_process(p.pid, &p.comm)
}

/// The shell that ran the process whose ancestors are `chain`: past any
/// wrappers, the outermost of the shells nested directly above it, so a
/// script that starts a fresh `sh -c` per line is still one shell. `None`
/// when a program other than a shell ran it.
#[must_use]
pub fn calling_shell(chain: &[Proc]) -> Option<&Proc> {
    let mut rest = chain.iter().skip_while(|p| is_wrapper(p));
    let mut top = rest.next().filter(|p| is_shell(p))?;
    for p in rest {
        if is_shell(p) {
            top = p;
        } else if !is_wrapper(p) {
            break;
        }
    }
    Some(top)
}

fn exe_path_key(path: &Path) -> std::ffi::OsString {
    let text = path.as_os_str().to_string_lossy();
    match text.strip_suffix(" (deleted)") {
        Some(plain) => std::ffi::OsString::from(plain),
        None => path.as_os_str().to_os_string(),
    }
}

fn same_resolved_exe(pid: u32, mine: &Path) -> bool {
    exe(pid).is_some_and(|theirs| exe_path_key(&theirs) == exe_path_key(mine))
}

/// Whether `path` is the `ljos` executable. The resolved file name stays
/// `ljos` when argv0 is a link or another name.
#[must_use]
pub fn is_ljos_exe(path: &Path) -> bool {
    let key = exe_path_key(path);
    Path::new(&key)
        .file_name()
        .is_some_and(|name| name == "ljos")
}

fn is_python(p: &Proc) -> bool {
    p.comm.starts_with("python")
}

/// The shell a cast binds to. Ancestors whose resolved executable is
/// `mine` are this program, whatever argv0 said, and they do not end the
/// walk. A Python process that launched it does not end the walk either.
/// The outermost nested shell is then the one [`calling_shell`] would take.
/// `None` when some other program, an agent runner or the session is the
/// first program above this process.
#[must_use]
pub fn cast_shell<'a>(chain: &'a [Proc], mine: Option<&Path>) -> Option<&'a Proc> {
    let transparent =
        |p: &Proc| is_wrapper(p) || mine.is_some_and(|mine| same_resolved_exe(p.pid, mine));
    let mut i = 0;
    while i < chain.len() {
        let p = &chain[i];
        if transparent(p) || is_python(p) {
            i += 1;
            continue;
        }
        break;
    }
    let mut top = chain.get(i).filter(|p| is_shell(p))?;
    i += 1;
    while i < chain.len() {
        let p = &chain[i];
        if is_shell(p) {
            top = p;
        } else if !transparent(p) {
            break;
        }
        i += 1;
    }
    Some(top)
}

/// Where a chain stops being the hook's own: the person's session, a
/// terminal or the init system ([`crate::is_session`]), or pid 1 unless
/// it is a harness. Every sitting in that session shares it, and it
/// outlives each of them.
fn ends_the_walk(p: &Proc) -> bool {
    crate::is_session(&p.comm) || (p.pid == 1 && !is_harness(p))
}

/// The program that ran the process whose ancestors are `chain`, read up
/// to the session ([`ends_the_walk`]), which is never the program: the
/// nearest harness ([`crate::is_harness_process`]), so a `uv`, `npx` or
/// `node` that only started the hook and exits with it does not outrank
/// the harness above it; else the nearest one that is neither a shell
/// nor a wrapper, which keeps a harness that runs as plain `node`; else
/// the outermost of the shells and wrappers below the session. `None`
/// when the session ran the process itself.
#[must_use]
pub fn runner(chain: &[Proc]) -> Option<&Proc> {
    let own = chain.iter().take_while(|p| !ends_the_walk(p));
    own.clone()
        .find(|p| is_harness(p))
        .or_else(|| own.clone().find(|p| !is_shell(p) && !is_wrapper(p)))
        .or_else(|| own.last())
}

/// The runners that spawn `ljos hook`, by the name of the program they
/// are: `the terminal harness-code` is the terminal harness's npm package.
const HOOK_RUNNERS: &[(&str, &str)] = &[
    ("claude", "claude"),
    ("claude-code", "claude"),
    ("codex", "codex"),
    ("cursor-agent", "cursor-agent"),
    ("cursor", "cursor"),
    ("grok", "grok"),
    ("opencode", "opencode"),
    ("gemini", "gemini"),
    ("agy", "agy"),
    ("antigravity", "agy"),
];

/// Runtimes a runner may ship as: the program is the directory or script
/// above them.
const RUNTIMES: &[&str] = &["node", "nodejs", "bun", "deno"];

/// The stem of a path component, so `cli.js` is the entry `cli`.
fn component_stem(component: &str) -> &str {
    component
        .strip_suffix(".js")
        .or_else(|| component.strip_suffix(".mjs"))
        .or_else(|| component.strip_suffix(".cjs"))
        .unwrap_or(component)
}

/// A path component that names where a runner is packed, not the runner.
fn layout_component(component: &str) -> bool {
    let name = component_stem(component);
    crate::version_like(name)
        || crate::PLACES.contains(&name)
        || crate::ENTRY_STEMS.contains(&name)
        || RUNTIMES.contains(&name)
        || matches!(name, "vendor" | "share" | "runtime")
        || content_hash(name)
        || name.starts_with('@')
        || name.contains("unknown-linux")
        || matches!(name, "x86_64" | "aarch64" | "arm64")
        || name.starts_with("armv")
}

/// A directory named by a content hash: 32 or more hexadecimal digits.
fn content_hash(name: &str) -> bool {
    name.len() >= 32 && name.chars().all(|c| c.is_ascii_hexdigit())
}

/// The runner a component names, after an architecture suffix is dropped.
/// A runner's dot directory ([`APP_HOMES`]) names it without the dot.
fn hook_name(component: &str) -> Option<&'static str> {
    let name = component_stem(component);
    let name = if APP_HOMES.contains(&name) {
        &name[1..]
    } else {
        name
    };
    let name = name.split_once("-x86_64").map_or(name, |(head, _)| head);
    let name = name.split_once("-aarch64").map_or(name, |(head, _)| head);
    HOOK_RUNNERS
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, runner)| *runner)
}

#[cfg(test)]
static TEST_OWN_HOME: std::sync::Mutex<Option<std::path::PathBuf>> = std::sync::Mutex::new(None);

#[cfg(test)]
pub(crate) struct HoldOwnHome(Option<std::path::PathBuf>);

#[cfg(test)]
impl HoldOwnHome {
    pub(crate) fn set(path: &std::path::Path) -> Self {
        crate::require_env_lock();
        let mut guard = TEST_OWN_HOME.lock().unwrap_or_else(|e| e.into_inner());
        let prev = guard.replace(path.to_path_buf());
        Self(prev)
    }
}

#[cfg(test)]
impl Drop for HoldOwnHome {
    fn drop(&mut self) {
        let mut guard = TEST_OWN_HOME.lock().unwrap_or_else(|e| e.into_inner());
        *guard = self.0.take();
    }
}

/// The home this user's passwd entry names. A tool call sets `HOME` for
/// whatever it starts, but cannot change this.
#[must_use]
pub fn own_home() -> Option<std::path::PathBuf> {
    #[cfg(test)]
    if let Some(home) = TEST_OWN_HOME
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
    {
        return Some(home);
    }
    use std::os::unix::ffi::OsStrExt as _;
    let mut buf = vec![0u8; 1024];
    loop {
        // SAFETY: passwd is plain data, so all zeroes is a valid value.
        let mut entry: libc::passwd = unsafe { std::mem::zeroed() };
        let mut found: *mut libc::passwd = std::ptr::null_mut();
        // SAFETY: getpwuid_r writes at most buf.len() bytes into buf and
        // points entry's fields into it; buf outlives every read below.
        let rc = unsafe {
            libc::getpwuid_r(
                libc::getuid(),
                &mut entry,
                buf.as_mut_ptr().cast(),
                buf.len(),
                &mut found,
            )
        };
        if rc == libc::ERANGE && buf.len() < 1 << 20 {
            buf.resize(buf.len() * 2, 0);
            continue;
        }
        if rc != 0 || found.is_null() || entry.pw_dir.is_null() {
            return None;
        }
        // SAFETY: pw_dir is a NUL-terminated string inside buf.
        let dir = unsafe { std::ffi::CStr::from_ptr(entry.pw_dir) };
        let home = std::path::PathBuf::from(std::ffi::OsStr::from_bytes(dir.to_bytes()));
        return home.is_absolute().then_some(home);
    }
}

/// Where a runner is installed under the person's home ([`own_home`]):
/// a user `bin`, and the prefix npm's own guide gives a user for global
/// packages. These are trusted because the person owns them, which
/// also lets any process of the person's uid, a tool call among them,
/// replace what they hold: the check keeps out other users and copies
/// placed elsewhere, not the person's own account.
const HOME_ROOTS: &[&str] = &[".local/bin", ".cargo/bin", ".npm-global"];

/// A runner's own dot directory in the home, where it unpacks the runtime
/// its agent host runs on (`~/.grok/runtime/HASH/node/bin/node`) and which
/// spawns the hooks.
const APP_HOMES: &[&str] = &[".grok"];

/// Where a runner is installed for every user, and where npm keeps a
/// global package.
const SYSTEM_ROOTS: &[&str] = &[
    "/usr/bin",
    "/bin",
    "/usr/local/bin",
    "/opt/homebrew/bin",
    "/usr/lib/node_modules",
    "/usr/local/lib/node_modules",
    "/opt/homebrew/lib/node_modules",
];

/// The directories a runner is installed below, for a person whose
/// passwd home is `home`: the roots above, and an app directory of a
/// runner's name under `~/.local/share` or `/usr/share`, where a native
/// installer keeps the versions `~/.local/bin` links to.
fn install_roots(home: Option<&Path>) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = SYSTEM_ROOTS.iter().map(PathBuf::from).collect();
    let mut shares = vec![PathBuf::from("/usr/share")];
    if let Some(home) = home {
        roots.extend(HOME_ROOTS.iter().map(|root| home.join(root)));
        roots.extend(APP_HOMES.iter().map(|root| home.join(root)));
        shares.push(home.join(".local/share"));
    }
    for share in shares {
        roots.extend(HOOK_RUNNERS.iter().map(|(name, _)| share.join(name)));
    }
    roots
}

/// Where Nix keeps what it builds.
const NIX_STORE: &str = "/nix/store";

/// The `STORE/HASH-NAME` entry `path` sits in, STORE being Nix's store
/// ([`NIX_STORE`]) and HASH 32 characters of Nix's base 32.
fn nix_entry(path: &Path, store: &Path) -> Option<PathBuf> {
    let name = path.strip_prefix(store).ok()?.iter().next()?.to_str()?;
    let (hash, rest) = name.split_at_checked(32)?;
    let hashed = hash
        .chars()
        .all(|c| "0123456789abcdfghijklmnpqrsvwxyz".contains(c));
    (hashed && rest.len() > 1 && rest.starts_with('-')).then(|| store.join(name))
}

/// The runner `path` names when it sits below a root ([`root_below`]),
/// and that root: the nearest component that is not packing layout
/// ([`layout_component`]), read from the file up to the root's own name,
/// so `share/the terminal harness/versions/2.1.3` is the terminal harness.
fn runner_below(path: &Path, roots: &[PathBuf], store: &Path) -> Option<(&'static str, PathBuf)> {
    let root = root_below(path, roots, store)?;
    let parts = root
        .file_name()
        .into_iter()
        .chain(path.strip_prefix(&root).ok()?.iter())
        .map(std::ffi::OsStr::to_str)
        .collect::<Option<Vec<_>>>()?;
    let name = parts.iter().rev().find(|part| !layout_component(part))?;
    Some((hook_name(name)?, root))
}

/// The one of `roots`, or the entry of the Nix store `store`, that
/// `path` sits strictly below. The path must be absolute and plain,
/// since a `..` after the root would leave it. A path the kernel marks
/// ` (deleted)` is not the file that was installed.
fn root_below(path: &Path, roots: &[PathBuf], store: &Path) -> Option<PathBuf> {
    let plain = path.is_absolute()
        && path.components().all(|c| {
            matches!(
                c,
                std::path::Component::RootDir | std::path::Component::Normal(_)
            )
        });
    if !plain || path.to_str()?.contains(" (deleted)") {
        return None;
    }
    roots
        .iter()
        .cloned()
        .chain(nix_entry(path, store))
        .find(|root| path != root.as_path() && path.starts_with(root))
}

/// A group as the group database lists it.
struct GroupEntry {
    name: std::ffi::OsString,
    members: Vec<std::ffi::OsString>,
}

/// The account lookups [`group_is_private`] makes. `None` is a lookup
/// that failed or that cannot be shown to be complete, which is never
/// read as an empty answer.
trait Accounts {
    fn user_name(&self, uid: u32) -> Option<std::ffi::OsString>;
    fn group(&self, gid: u32) -> Option<GroupEntry>;
    /// The uid of every passwd entry whose primary group is `gid`.
    fn primary_members(&self, gid: u32) -> Option<Vec<u32>>;
}

/// The passwd and group databases: a user's name through the C
/// library, and a group and the accounts in it from `/etc/group` and
/// `/etc/passwd` themselves ([`group_in_files`], [`primary_in_files`]),
/// since a lookup by gid returns only the first line and enumerating
/// NSS can stop short.
struct SystemAccounts;

/// Runs a `get*_r` lookup with a buffer that grows while it is too small.
fn with_buf<T>(mut lookup: impl FnMut(&mut [u8]) -> Result<Option<T>, i32>) -> Option<T> {
    let mut buf = vec![0u8; 1024];
    loop {
        match lookup(&mut buf) {
            Err(libc::ERANGE) if buf.len() < 1 << 20 => buf.resize(buf.len() * 2, 0),
            Ok(found) => return found,
            Err(_) => return None,
        }
    }
}

/// # Safety
/// `ptr` is a NUL-terminated string.
unsafe fn os_string(ptr: *const libc::c_char) -> std::ffi::OsString {
    use std::os::unix::ffi::OsStrExt as _;
    // SAFETY: the caller's contract.
    let bytes = unsafe { std::ffi::CStr::from_ptr(ptr) }.to_bytes();
    std::ffi::OsStr::from_bytes(bytes).to_os_string()
}

impl Accounts for SystemAccounts {
    fn user_name(&self, uid: u32) -> Option<std::ffi::OsString> {
        with_buf(|buf| {
            // SAFETY: passwd is plain data, so all zeroes is a valid value.
            let mut entry: libc::passwd = unsafe { std::mem::zeroed() };
            let mut found: *mut libc::passwd = std::ptr::null_mut();
            // SAFETY: getpwuid_r writes at most buf.len() bytes into buf
            // and points entry's fields into it.
            let rc = unsafe {
                libc::getpwuid_r(
                    uid,
                    &mut entry,
                    buf.as_mut_ptr().cast(),
                    buf.len(),
                    &mut found,
                )
            };
            if rc != 0 {
                return Err(rc);
            }
            // SAFETY: a found entry's pw_name is a string inside buf.
            Ok((!found.is_null() && !entry.pw_name.is_null())
                .then(|| unsafe { os_string(entry.pw_name) }))
        })
    }

    fn group(&self, gid: u32) -> Option<GroupEntry> {
        group_in_files(Path::new(ETC), gid)
    }

    fn primary_members(&self, gid: u32) -> Option<Vec<u32>> {
        primary_in_files(Path::new(ETC), gid)
    }
}

/// Where the account files and `nsswitch.conf` are.
const ETC: &str = "/etc";

/// Whether `etc/nsswitch.conf` sends database `db` to `files` and
/// nothing else, so the file under `etc` is all of it. A missing
/// file, a missing or repeated line, or any other source, such as
/// `systemd`, `sss`, `ldap` or `compat`, may add accounts that file
/// does not list.
fn files_only(etc: &Path, db: &str) -> bool {
    let Ok(conf) = std::fs::read_to_string(etc.join("nsswitch.conf")) else {
        return false;
    };
    let mut lines = conf
        .lines()
        .map(|line| line.split('#').next().unwrap_or_default())
        .filter_map(|line| line.split_once(':'))
        .filter(|(name, _)| name.trim() == db);
    let (Some((_, sources)), None) = (lines.next(), lines.next()) else {
        return false;
    };
    sources.split_whitespace().eq(["files"])
}

/// The one line of `etc/group` for `gid`, read only when group is
/// that file alone ([`files_only`]). `None` when no line or more than
/// one has that gid, since a lookup returns only the first and the
/// members of the others still hold the group, and when the file
/// cannot be read whole, as for `passwd` ([`primary_in_files`]).
fn group_in_files(etc: &Path, gid: u32) -> Option<GroupEntry> {
    if !files_only(etc, "group") {
        return None;
    }
    let text = std::fs::read_to_string(etc.join("group")).ok()?;
    let mut found = None;
    for line in text.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with(['+', '-']) {
            return None;
        }
        let fields: Vec<&str> = line.split(':').collect();
        let [name, _, id, members] = fields[..] else {
            return None;
        };
        if id.parse::<u32>().ok()? != gid {
            continue;
        }
        if found.is_some() {
            return None;
        }
        found = Some(GroupEntry {
            name: name.into(),
            members: members
                .split(',')
                .filter(|m| !m.is_empty())
                .map(Into::into)
                .collect(),
        });
    }
    found
}

/// The uid of every line of `etc/passwd` whose primary group is `gid`,
/// read only when passwd is that file alone ([`files_only`]). `None`
/// when the file cannot be read whole: a line that is not seven fields
/// with numeric ids, or a `+` or `-` line, which names accounts kept
/// elsewhere.
fn primary_in_files(etc: &Path, gid: u32) -> Option<Vec<u32>> {
    if !files_only(etc, "passwd") {
        return None;
    }
    let text = std::fs::read_to_string(etc.join("passwd")).ok()?;
    let mut uids = Vec::new();
    for line in text.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with(['+', '-']) {
            return None;
        }
        let fields: Vec<&str> = line.split(':').collect();
        let [_, _, uid, primary, _, _, _] = fields[..] else {
            return None;
        };
        let (uid, primary) = (uid.parse::<u32>().ok()?, primary.parse::<u32>().ok()?);
        if primary == gid {
            uids.push(uid);
        }
    }
    Some(uids)
}

/// Whether group `gid` holds no one but user `uid`: it bears the user's
/// name, lists no other member, and is no other account's primary group.
fn group_is_private(accounts: &dyn Accounts, uid: u32, gid: u32) -> bool {
    let (Some(user), Some(group), Some(primary)) = (
        accounts.user_name(uid),
        accounts.group(gid),
        accounts.primary_members(gid),
    ) else {
        return false;
    };
    group.name == user
        && group.members.iter().all(|member| *member == user)
        && primary.iter().all(|other| *other == uid)
}

/// Who [`person_keeps`] judges a file for: this process's user,
/// primary group and supplementary groups (`None` when they could not
/// be read), and whether the primary group is the user's alone, asked
/// only when a file is group-writable.
struct Person<'a> {
    uid: u32,
    gid: u32,
    groups: Option<Vec<u32>>,
    accounts: &'a dyn Accounts,
    private_group: std::cell::OnceCell<bool>,
}

impl<'a> Person<'a> {
    fn new(accounts: &'a dyn Accounts) -> Self {
        // SAFETY: getuid and getgid take no arguments and only read the
        // process identity.
        let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };
        Person {
            uid,
            gid,
            groups: supplementary_groups(),
            accounts,
            private_group: std::cell::OnceCell::new(),
        }
    }

    /// Whether the person writes what group `gid` may write. Groups that
    /// could not be read count as every group.
    fn in_group(&self, gid: u32) -> bool {
        gid == self.gid
            || self
                .groups
                .as_ref()
                .is_none_or(|groups| groups.contains(&gid))
    }

    fn private_group(&self) -> bool {
        *self
            .private_group
            .get_or_init(|| group_is_private(self.accounts, self.uid, self.gid))
    }
}

/// This process's supplementary groups.
fn supplementary_groups() -> Option<Vec<u32>> {
    // SAFETY: a size of zero asks only for the count and writes nothing.
    let count = unsafe { libc::getgroups(0, std::ptr::null_mut()) };
    let mut groups = vec![0; usize::try_from(count).ok()?];
    // SAFETY: getgroups writes at most `count` ids into groups.
    let got = unsafe { libc::getgroups(count, groups.as_mut_ptr()) };
    groups.truncate(usize::try_from(got).ok()?);
    Some(groups)
}

/// A file's owner, group and mode.
#[derive(Clone, Copy)]
struct Owner {
    uid: u32,
    gid: u32,
    mode: u32,
}

impl From<&std::fs::Metadata> for Owner {
    fn from(meta: &std::fs::Metadata) -> Self {
        use std::os::unix::fs::MetadataExt as _;
        Owner {
            uid: meta.uid(),
            gid: meta.gid(),
            mode: meta.mode(),
        }
    }
}

/// The owner of `/` and of each directory below it down to `file`, and
/// of `file`, each read from a descriptor opened beneath the one before
/// without following a link, so a directory swapped for a link after
/// `file` was resolved is not walked through. One swapped for another
/// directory leads to another file than `expect`, the (device, inode)
/// the caller holds for `file`. `None` unless every component above
/// `file` is a directory and the file the walk ends on is a regular
/// file that is `expect`.
#[allow(
    clippy::disallowed_methods,
    reason = "owns a descriptor this function opened, never stdout or stderr"
)]
fn pinned_walk(file: &Path, expect: (u64, u64)) -> Option<Vec<Owner>> {
    use std::os::fd::{AsRawFd as _, FromRawFd as _};
    use std::os::unix::ffi::OsStrExt as _;
    use std::os::unix::fs::MetadataExt as _;
    #[cfg(target_os = "linux")]
    let flags = libc::O_PATH | libc::O_NOFOLLOW | libc::O_CLOEXEC;
    #[cfg(not(target_os = "linux"))]
    let flags = libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
    let open = |dir: libc::c_int, name: &std::ffi::CStr| {
        // SAFETY: name is NUL-terminated, and openat only reads it.
        #[expect(
            clippy::disallowed_methods,
            reason = "opens a path that is not a git hook"
        )]
        let fd = unsafe { libc::openat(dir, name.as_ptr(), flags) };
        // SAFETY: a descriptor openat returned is open and owned here.
        (fd >= 0).then(|| std::fs::File::from(unsafe { std::os::fd::OwnedFd::from_raw_fd(fd) }))
    };
    let mut parts = file.components();
    if parts.next() != Some(std::path::Component::RootDir) {
        return None;
    }
    let mut at = open(libc::AT_FDCWD, c"/")?;
    let mut meta = at.metadata().ok()?;
    let mut owners = vec![Owner::from(&meta)];
    for part in parts {
        let std::path::Component::Normal(name) = part else {
            return None;
        };
        if !meta.is_dir() {
            return None;
        }
        at = open(
            at.as_raw_fd(),
            &std::ffi::CString::new(name.as_bytes()).ok()?,
        )?;
        meta = at.metadata().ok()?;
        owners.push(Owner::from(&meta));
    }
    (meta.is_file() && expect == (meta.dev(), meta.ino())).then_some(owners)
}

/// Whether a Nix store and an entry in it are as Nix leaves them, so
/// that only Nix can change what the entry holds. The store is root's,
/// the person cannot write it, and it is sticky if its group or anyone
/// may write it; the entry is then root's, as the daemon builds it. On
/// a single-user install the store is the person's and no one else may
/// write it, and the entry is the person's or root's. Such a store, like
/// a home root ([`HOME_ROOTS`]), is writable by a tool call of the
/// person's uid, and is trusted only because the person owns it.
fn store_keeps(store: Owner, entry: Owner, person: &Person) -> bool {
    let group = store.mode & 0o020 != 0;
    let anyone = store.mode & 0o002 != 0;
    if store.uid == 0 {
        let person_writes = anyone
            || (group && person.in_group(store.gid))
            || (person.uid == 0 && store.mode & 0o200 != 0);
        !person_writes && (!group || store.mode & 0o1000 != 0) && entry.uid == 0
    } else {
        store.uid == person.uid && !group && !anyone && (entry.uid == 0 || entry.uid == person.uid)
    }
}

/// Whether root or `person` owns a file, and no one else can write it
/// but `person`'s primary group when that group is theirs alone.
fn person_keeps(file: Owner, person: &Person) -> bool {
    (file.uid == 0 || file.uid == person.uid)
        && file.mode & 0o002 == 0
        && (file.mode & 0o020 == 0 || (file.gid == person.gid && person.private_group()))
}

/// The runner a program file is, when the file is an installed copy for
/// the person whose passwd home is `home` ([`runner_below`]).
/// `~/.local/share/the terminal harness/versions/2.1.3` is the terminal harness, and so is
/// `/usr/lib/node_modules/@the model service-ai/the terminal harness-code/cli.js`. A bundled
/// runtime (`the editor command/versions/V/node`) is the runner it ships in.
/// The file and the roots are compared as the kernel resolves them, so a
/// link from `~/.local/bin` into `/tmp` is read in `/tmp`. A copy whose
/// name is the runner, in a temp directory, a project tree or a `.local`
/// of its own making, is not: the name alone is what a tool call can
/// choose. Nor is a file that someone other than the person could have
/// written, or swapped through a directory between it and its root, or
/// an entry of a Nix store `store` that Nix does not keep
/// ([`store_keeps`]). The directories and the file are judged as they
/// were opened ([`pinned_walk`]) from `path` resolved once, and the
/// file the walk ends on must be `expect`, the (device, inode) the
/// caller holds for the file it means.
fn runner_of_file(
    path: &Path,
    home: Option<&Path>,
    store: &Path,
    person: &Person,
    expect: (u64, u64),
) -> Option<&'static str> {
    runner_at(
        &std::fs::canonicalize(path).ok()?,
        home,
        store,
        person,
        expect,
    )
}

/// [`runner_of_file`] for `file`, a path already resolved.
fn runner_at(
    file: &Path,
    home: Option<&Path>,
    store: &Path,
    person: &Person,
    expect: (u64, u64),
) -> Option<&'static str> {
    let (roots, store) = resolved_roots(home, store);
    let (runner, root) = runner_below(file, &roots, &store)?;
    kept_below(file, &root, &store, person, expect).then_some(runner)
}

/// Whether `path` is a runtime ([`RUNTIMES`]) by its exact name, and
/// an installed copy kept as a runner file is ([`runner_of_file`]):
/// below an install root, left to the person, and the file `expect`.
fn runtime_of_file(
    path: &Path,
    home: Option<&Path>,
    store: &Path,
    person: &Person,
    expect: (u64, u64),
) -> bool {
    let Ok(file) = std::fs::canonicalize(path) else {
        return false;
    };
    let named = file
        .file_name()
        .and_then(std::ffi::OsStr::to_str)
        .is_some_and(|name| RUNTIMES.contains(&name));
    let (roots, store) = resolved_roots(home, store);
    named
        && root_below(&file, &roots, &store)
            .is_some_and(|root| kept_below(&file, &root, &store, person, expect))
}

/// The install roots for `home` ([`install_roots`]) and the Nix store
/// `store`, resolved.
fn resolved_roots(home: Option<&Path>, store: &Path) -> (Vec<PathBuf>, PathBuf) {
    // Resolved once per process for each home and store: the walk asks
    // for them once per ancestor, and each resolve reads every link on
    // the way to every root.
    type Roots = (Vec<PathBuf>, PathBuf);
    type Resolved = (Option<PathBuf>, PathBuf, Roots);
    static RESOLVED: std::sync::LazyLock<std::sync::Mutex<Vec<Resolved>>> =
        std::sync::LazyLock::new(|| std::sync::Mutex::new(Vec::new()));
    let key_home = home.map(Path::to_path_buf);
    if let Some((_, _, roots)) = RESOLVED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .find(|(h, s, _)| *h == key_home && s == store)
    {
        return roots.clone();
    }
    let roots: Vec<PathBuf> = install_roots(home)
        .iter()
        .filter_map(|root| std::fs::canonicalize(root).ok())
        .collect();
    let resolved_store = std::fs::canonicalize(store).unwrap_or_else(|_| store.to_path_buf());
    let out = (roots, resolved_store);
    RESOLVED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push((key_home, store.to_path_buf(), out.clone()));
    out
}

/// Whether `file`, a resolved path below install root `root`, is the
/// file `expect` and left to the person ([`walk_kept`]) as the walk
/// reads it ([`pinned_walk`]). A file in a temp directory never is.
fn kept_below(file: &Path, root: &Path, store: &Path, person: &Person, expect: (u64, u64)) -> bool {
    if crate::bookkeep::resolved_path_is_temp(file) {
        return false;
    }
    let (Some(owners), Some(at)) = (
        pinned_walk(file, expect),
        root.components().count().checked_sub(1),
    ) else {
        return false;
    };
    walk_kept(&owners, at, root.parent() == Some(store), person)
}

/// Whether the owners [`pinned_walk`] read leave a file to the person,
/// its install root being at `at`. The directory holding the root, the
/// root, and all below it are kept by the person ([`person_keeps`]),
/// since whoever may write the root's directory may rename the root.
/// For an entry of a Nix store, the store and the entry are as Nix keeps
/// them ([`store_keeps`]) instead.
fn walk_kept(owners: &[Owner], at: usize, in_store: bool, person: &Person) -> bool {
    let (Some(&above), Some(&root)) = (
        at.checked_sub(1).and_then(|above| owners.get(above)),
        owners.get(at),
    ) else {
        return false;
    };
    let top = if in_store {
        store_keeps(above, root, person)
    } else {
        person_keeps(above, person)
    };
    top && owners[at..].iter().all(|dir| person_keeps(*dir, person))
}

#[cfg(target_os = "linux")]
fn running_exe(pid: u32) -> Option<(PathBuf, Option<(u64, u64)>)> {
    use std::os::unix::fs::MetadataExt as _;
    let path = format!("/proc/{pid}/exe");
    let exe = std::fs::read_link(&path).ok()?;
    let running = std::fs::metadata(&path)
        .ok()
        .map(|meta| (meta.dev(), meta.ino()));
    Some((exe, running))
}

#[cfg(not(target_os = "linux"))]
fn running_exe(pid: u32) -> Option<(PathBuf, Option<(u64, u64)>)> {
    use std::os::unix::fs::MetadataExt as _;
    let exe = exe(pid)?;
    let running = std::fs::metadata(&exe)
        .ok()
        .map(|meta| (meta.dev(), meta.ino()));
    Some((exe, running))
}

/// The runner `pid` is, from the file the kernel runs it from, never
/// from the name it gives itself. An installed runtime such as `node`
/// ([`runtime_of_file`]) is the runner whose script it runs, that
/// script's path resolved on disk and judged as a runner file is. The
/// script's path comes from the process's own arguments, so only a
/// runtime the person installed is believed about it.
#[must_use]
pub fn exe_runner(pid: u32) -> Option<&'static str> {
    let (exe, running) = running_exe(pid)?;
    let script = || {
        let words = argv(pid)?;
        let script = words
            .into_iter()
            .skip(1)
            .find(|a| !a.is_empty() && !a.starts_with('-'))?;
        let cwd = cwd(pid)?;
        Some(cwd.join(script))
    };
    let home = own_home();
    let person = Person::new(&SystemAccounts);
    runner_from(
        &exe,
        running,
        script,
        home.as_deref(),
        Path::new(NIX_STORE),
        &person,
    )
}

/// [`exe_runner`] for a process run from `exe`, whose (device, inode)
/// the kernel reports as `running`, and that names `script` as the
/// script a runtime there runs. `None` when `running` could not be
/// read, since the path alone may name another file than the one the
/// process runs.
fn runner_from(
    exe: &Path,
    running: Option<(u64, u64)>,
    script: impl FnOnce() -> Option<PathBuf>,
    home: Option<&Path>,
    store: &Path,
    person: &Person,
) -> Option<&'static str> {
    use std::os::unix::fs::MetadataExt as _;
    let running = running?;
    if let Some(r) = runner_of_file(exe, home, store, person, running) {
        return Some(r);
    }
    if !runtime_of_file(exe, home, store, person, running) {
        return None;
    }
    let script = std::fs::canonicalize(script()?).ok()?;
    let meta = std::fs::metadata(&script).ok()?;
    runner_of_file(&script, home, store, person, (meta.dev(), meta.ino()))
}

/// Editors and agents. A server whose chain still holds one of these is
/// not an orphan. Matched on the file name, without regard to case.
const EDITORS: &[&str] = &[
    "claude",
    "claude-code",
    "codex",
    "cursor",
    "cursor-agent",
    "opencode",
    "opencode-ai",
    "agy",
    "antigravity",
    "grok",
    "gemini",
    "copilot",
    "qwen",
    "droid",
    "crush",
    "kiro",
    "kiro-cli",
    "hermes",
    "omp",
    "cline",
    "aider",
    "code",
    "code-oss",
    "codium",
    "vscodium",
    "zed",
    "zed-editor",
    "windsurf",
    "goland",
    "idea",
    "pycharm",
    "webstorm",
    "rustrover",
    "sublime_text",
    "emacs",
    "nvim",
    "vim",
    "gvim",
    "helix",
    "lapce",
    "kate",
    "gedit",
    "cursor helper",
];

/// Whether `name` is an editor or an agent. A path uses its file name.
#[must_use]
pub fn is_editor_name(name: &str) -> bool {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name).trim();
    EDITORS.iter().any(|item| base.eq_ignore_ascii_case(item))
}

#[cfg(target_os = "linux")]
fn command_base(pid: u32) -> Option<String> {
    let raw = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let first = raw.split(|b| *b == 0).find(|word| !word.is_empty())?;
    let text = String::from_utf8_lossy(first);
    Some(text.rsplit(['/', '\\']).next().unwrap_or(&text).to_string())
}

#[cfg(target_os = "macos")]
fn command_base(pid: u32) -> Option<String> {
    let mut mib = [
        libc::CTL_KERN,
        libc::KERN_PROCARGS2,
        libc::c_int::try_from(pid).ok()?,
    ];
    let mut size: libc::size_t = 0;
    // SAFETY: a null buffer asks sysctl for the size alone.
    let asked = unsafe {
        libc::sysctl(
            mib.as_mut_ptr(),
            3,
            std::ptr::null_mut(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if asked != 0 || size < 4 {
        return None;
    }
    let mut buf = vec![0u8; size];
    // SAFETY: buf holds the size sysctl reported.
    let read = unsafe {
        libc::sysctl(
            mib.as_mut_ptr(),
            3,
            buf.as_mut_ptr().cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    if read != 0 {
        return None;
    }
    buf.truncate(size);
    let argc = usize::try_from(i32::from_ne_bytes(buf.get(..4)?.try_into().ok()?)).ok()?;
    if argc == 0 {
        return None;
    }
    let word = buf[4..]
        .split(|b| *b == 0)
        .skip(1)
        .find(|word| !word.is_empty())?;
    let text = String::from_utf8_lossy(word);
    Some(text.rsplit(['/', '\\']).next().unwrap_or(&text).to_string())
}

/// Whether an editor or an agent is still above this process. Linux also
/// accepts the runner named by the file the process is running, so a
/// `node` that is only hosting an editor still counts.
#[cfg(target_os = "linux")]
#[must_use]
pub fn editor_above() -> bool {
    ancestors().into_iter().any(|proc| {
        is_editor_name(&proc.comm)
            || command_base(proc.pid).is_some_and(|name| is_editor_name(&name))
            || exe_runner(proc.pid).is_some_and(is_editor_name)
    })
}

#[cfg(target_os = "macos")]
#[must_use]
pub fn editor_above() -> bool {
    // SAFETY: getppid has no preconditions.
    let mut pid = unsafe { libc::getppid() } as u32;
    for _ in 0..DEPTH {
        if pid <= 1 {
            return false;
        }
        let Some((ppid, comm)) = parent_and_name(pid) else {
            return false;
        };
        if is_editor_name(&comm) || command_base(pid).is_some_and(|name| is_editor_name(&name)) {
            return true;
        }
        if ppid == pid {
            return false;
        }
        pid = ppid;
    }
    false
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
#[must_use]
pub fn editor_above() -> bool {
    false
}

/// Whether `cmd`, a shell's `-c` line, runs `ljos hook` and nothing else:
/// the program (`ljos`, a path to it, or the plugin launcher with `ljos`),
/// `hook`, and flags. `${NAME}` and double quotes are the runner's own
/// spelling of the launcher; a redirection, pipe or second command,
/// which a tool call needs to hand the hook a payload, is not.
fn bare_hook_command(cmd: &str) -> bool {
    let mut plain = String::new();
    let mut rest = cmd;
    while let Some(at) = rest.find("${") {
        plain.push_str(&rest[..at]);
        let Some(close) = rest[at..].find('}') else {
            return false;
        };
        let name = &rest[at + 2..at + close];
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return false;
        }
        plain.push_str("VAR");
        rest = &rest[at + close + 1..];
    }
    plain.push_str(rest);
    let plain = plain.replace('"', "");
    if plain.contains(|c: char| "<>|;&$`(){}\\'\n\r*?[]~#!".contains(c)) {
        return false;
    }
    let words: Vec<&str> = plain.split_whitespace().collect();
    let base = |w: &str| w.rsplit('/').next().unwrap_or(w).to_string();
    let at = match words.first().map(|w| base(w)).as_deref() {
        Some("ljos-plugin") if words.get(1) == Some(&"ljos") => 2,
        Some("ljos") => 1,
        _ => return false,
    };
    words.get(at) == Some(&"hook")
        && words[at + 1..].iter().all(|w| {
            w.starts_with("--")
                || w.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        })
}

/// Whether `pid` is the shell a runner opens to run its configured hook
/// command: a shell by the file it runs from, started as `SHELL -c CMD`
/// with [`bare_hook_command`] for CMD. `dash` forks that command rather
/// than replacing itself with it.
fn hook_shell(pid: u32) -> bool {
    let Some(exe) = exe(pid) else {
        return false;
    };
    let shell = exe
        .file_name()
        .and_then(|f| f.to_str())
        .is_some_and(|f| SHELLS.contains(&f));
    let words = argv(pid).unwrap_or_default();
    shell && matches!(words.as_slice(), [_, c, cmd] if c == "-c" && bare_hook_command(cmd))
}

/// The nearest process above this one that is a runner by the file the
/// kernel runs it from ([`exe_runner`]), and which runner it is.
#[must_use]
pub fn runner_above() -> Option<(Proc, &'static str)> {
    ancestors()
        .into_iter()
        .find_map(|p| exe_runner(p.pid).map(|r| (p, r)))
}

/// Variables a runner gives the shell of a tool call. A runner started
/// with one runs inside another runner's tool call.
fn tool_call_stamp(env: &[(String, String)]) -> Option<&str> {
    env.iter()
        .find(|(k, v)| {
            matches!(
                k.as_str(),
                "CLAUDECODE" | "CURSOR_AGENT" | "CODEX_THREAD_ID"
            ) || (crate::runner_session_var(k, v) && !k.starts_with("LJOS_"))
        })
        .map(|(k, _)| k.as_str())
}

/// One tool call the guard's `PreToolUse` saw: the session and cgroup it
/// could not shed, the start time of that hook (a later process is part
/// of the call), and the runner that spawned the hook.
struct ToolMark {
    sid: u32,
    at: u64,
    runner_pid: u32,
    runner_start: u64,
    shell_pid: u32,
    shell_start: u64,
    cgroup: String,
}

/// The session and cgroup of this process. A child inherits both until
/// it calls `setsid` or migrates cgroup.
struct Here {
    sid: u32,
    cgroup: String,
}

/// Where a tool-call record is kept. The first directory follows
/// `XDG_RUNTIME_DIR`. Another directory does not: the home cache, or the
/// per-user fallback when there is no home. A reader whose variable
/// differs from the writer's still finds the record there.
fn record_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut push = |dir: PathBuf| {
        if !crate::keeps_runtime_records(&dir) {
            return;
        }
        if !dirs.iter().any(|have| have == &dir) {
            dirs.push(dir);
        }
    };
    push(crate::runtime_dir());
    let home = std::env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from);
    if let Some(home) = home.as_ref() {
        push(home.join(".cache/ljos/run"));
    }
    let xdg_set = std::env::var_os("XDG_RUNTIME_DIR").is_some_and(|v| !v.is_empty());
    let home_exists = home.as_ref().is_some_and(|path| path.is_dir());
    // Keep checking the default fallback directory when this process is in
    // that default runtime flow, or when HOME is not usable and a writer may
    // have had nowhere else to mirror records.
    if !xdg_set || !home_exists {
        // SAFETY: geteuid only reads the process identity.
        let uid = unsafe { libc::geteuid() };
        push(crate::runtime_fallback(
            &std::env::temp_dir(),
            home.as_deref(),
            uid,
        ));
    }
    dirs
}

/// [`record_dirs`], and for a reader that is in the default runtime flow or
/// has no usable home, the directory of every other home under the same
/// fallback. A tool-call record names processes, not a tracker, so what
/// another home's hook wrote is still a tool call.
fn read_dirs() -> Vec<PathBuf> {
    let mut dirs = record_dirs();
    let xdg_set = std::env::var_os("XDG_RUNTIME_DIR").is_some_and(|v| !v.is_empty());
    let home_exists = std::env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .is_some_and(|home| Path::new(&home).is_dir());
    if !xdg_set || !home_exists {
        // SAFETY: geteuid only reads the process identity.
        let uid = unsafe { libc::geteuid() };
        for dir in crate::runtime_fallback_homes(&std::env::temp_dir(), uid) {
            if !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
    }
    dirs
}

fn looked_in(dirs: &[PathBuf]) -> String {
    dirs.iter()
        .map(|dir| dir.join("tool-calls").display().to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

fn mkdir_private(dir: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
            .is_ok()
    }
    #[cfg(not(unix))]
    {
        std::fs::DirBuilder::new()
            .recursive(true)
            .create(dir)
            .is_ok()
    }
}

/// The calling process's session id.
fn current_sid() -> Result<u32, String> {
    // SAFETY: getsid(0) reads the calling process's session id and writes
    // nothing the caller owns.
    let sid = unsafe { libc::getsid(0) };
    if sid < 0 {
        return Err(
            "the session id cannot be read, so a tool call cannot be told from the runner".into(),
        );
    }
    u32::try_from(sid).map_err(|_| "the session id does not fit".into())
}

fn here_evidence() -> Result<Here, String> {
    let sid = current_sid()?;
    #[cfg(target_os = "linux")]
    let cgroup = std::fs::read_to_string("/proc/self/cgroup").map_err(|_| {
        "the cgroup cannot be read, so a tool call cannot be told from the runner".to_string()
    })?;
    #[cfg(not(target_os = "linux"))]
    let cgroup = format!("sid:{sid}");
    if cgroup.is_empty() {
        return Err("the cgroup is empty, so a tool call cannot be told from the runner".into());
    }
    Ok(Here { sid, cgroup })
}

fn self_start() -> Result<u64, String> {
    stat(std::process::id())
        .map(|row| row.start)
        .ok_or_else(|| "this process's start time cannot be read".into())
}

/// Remember that a tool-call record could not be written. A later read
/// then fails closed: a missing record means no tool call, and a failed
/// write must not look like that.
/// A tool call may have happened and its evidence could not be taken.
/// Later reads fail closed instead of looking like a quiet runtime.
pub fn seal_unreadable_tool_call() {
    mark_broken();
}

fn mark_broken() {
    for dir in record_dirs() {
        if !mkdir_private(&dir) {
            continue;
        }
        let mut options = std::fs::OpenOptions::new();
        options.create(true).write(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "opens a path that is not a git hook"
        )]
        // An empty sentinel counts at every boot, so a write that stops here
        // refuses too much and never too little.
        if let Ok(mut sentinel) = options.open(dir.join("tool-calls.broken")) {
            let _ = std::io::Write::write_all(&mut sentinel, boot().as_bytes());
        }
    }
}

/// Whether `dir` holds the sentinel [`mark_broken`] leaves, written since
/// this machine was started.
fn marked_broken(dir: &Path) -> bool {
    match std::fs::read_to_string(dir.join("tool-calls.broken")) {
        Ok(at) => at.is_empty() || at == boot(),
        Err(error) => error.kind() != std::io::ErrorKind::NotFound,
    }
}

/// What stands between the cgroup text of a row and the boot the row is of.
/// The kernel starts each of its own lines with a number.
const BOOT_LINE: &str = "\nboot:";

/// The cgroup text a row keeps, with the boot the row is of.
///
/// A row names processes by pid and by clock ticks after the boot. The copy
/// of the record under the home directory outlives a restart, and then the
/// same numbers name other processes.
fn with_boot(cgroup: &str, boot: &str) -> String {
    format!("{cgroup}{BOOT_LINE}{boot}")
}

/// A tool-call record longer than this is cut to its [`first_calls`].
const CALLS_CAP: u64 = 64 * 1024;

/// What a row of the record says besides its watermark (the session, and
/// the text from the runner to the cgroup), and the watermark.
fn call_key(row: &str) -> Option<((&str, &str), u64)> {
    let mut fields = row.splitn(4, '\t').skip(1);
    let (sid, at, rest) = (fields.next()?, fields.next()?, fields.next()?);
    Some(((sid, rest), at.parse().ok()?))
}

/// The first row of each session, runner, shell and cgroup in `text`.
///
/// [`confirm_runner_at`] uses a watermark only to refuse what is not older
/// than it, so of rows that are otherwise equal the one with the earliest
/// watermark refuses all that the others would. `None` for a corrupt
/// record: it stays as it is, and its readers keep refusing. A row of
/// another boot goes.
fn first_calls(text: &str) -> Option<String> {
    use std::collections::hash_map::{Entry, HashMap};

    let mut seen = HashMap::new();
    let mut rows: Vec<(u64, &str)> = Vec::new();
    for row in text.lines() {
        if parse_marks(row).ok()?.is_empty() {
            continue;
        }
        let (key, at) = call_key(row)?;
        match seen.entry(key) {
            Entry::Vacant(slot) => {
                slot.insert(rows.len());
                rows.push((at, row));
            }
            Entry::Occupied(slot) => {
                let first = &mut rows[*slot.get()];
                if at < first.0 {
                    *first = (at, row);
                }
            }
        }
    }
    Some(rows.iter().map(|(_, row)| format!("{row}\n")).collect())
}

/// Keep `line` in the record in `dir`. A row that already refuses all this
/// one would is enough. `false` when the directory or the file cannot be
/// written.
fn record_call(dir: &Path, line: &str) -> bool {
    if !mkdir_private(dir) {
        return false;
    }
    let path = dir.join("tool-calls");
    crate::row_file::cut(&path, CALLS_CAP, first_calls);
    let known = std::fs::read_to_string(&path).unwrap_or_default();
    let covered = call_key(line.trim_end()).is_some_and(|(call, at)| {
        known
            .lines()
            .filter_map(call_key)
            .any(|(have, first)| have == call && first <= at)
    });
    covered || crate::row_file::append(&path, line.as_bytes(), 0o600)
}

fn tool_marks() -> Result<Vec<ToolMark>, String> {
    let dirs = read_dirs();
    if dirs.is_empty() {
        return Err(format!(
            "no runtime directory keeps tool-call records, so nothing is kept as the person's: {}",
            crate::no_runtime_reason()
        ));
    }
    let mut broken = false;
    let mut texts = Vec::new();
    for dir in &dirs {
        broken |= marked_broken(dir);
        match std::fs::read_to_string(dir.join("tool-calls")) {
            Ok(text) => texts.push(text),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => {
                return Err(
                    format!(
                        "the tool-call record cannot be read, so nothing is kept as the person's (looked in: {})",
                        looked_in(&dirs)
                    ),
                );
            }
        }
    }
    if texts.is_empty() {
        if broken {
            return Err(
                format!(
                    "a tool-call record could not be written, so nothing is kept as the person's (looked in: {})",
                    looked_in(&dirs)
                ),
            );
        }
        return Ok(Vec::new());
    }
    let mut marks = Vec::new();
    for text in &texts {
        marks.extend(parse_marks(text)?);
    }
    Ok(marks)
}

/// The tool calls of this boot in the record `text`. A row that does not name
/// its boot is taken for one of them.
fn parse_marks(text: &str) -> Result<Vec<ToolMark>, String> {
    let mut marks = Vec::new();
    for line in text.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() != 8 || fields[0] != "1" {
            return Err(
                "the tool-call record is corrupt, so nothing is kept as the person's".into(),
            );
        }
        let number = |index: usize, label: &str| -> Result<u64, String> {
            fields[index].parse().map_err(|_| {
                format!(
                    "the tool-call record has a bad {label}, so nothing is kept as the person's"
                )
            })
        };
        let cgroup = hex::decode(fields[7])
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .ok_or("the tool-call record has a bad cgroup, so nothing is kept as the person's")?;
        let (cgroup, at_boot) = match cgroup.rsplit_once(BOOT_LINE) {
            Some((cgroup, at)) => (cgroup.to_string(), at == boot()),
            None => (cgroup, true),
        };
        let narrow = |value: u64, label: &str| -> Result<u32, String> {
            u32::try_from(value).map_err(|_| {
                format!(
                    "the tool-call record has a bad {label}, so nothing is kept as the person's"
                )
            })
        };
        let mark = ToolMark {
            sid: narrow(number(1, "session")?, "session")?,
            at: number(2, "start")?,
            runner_pid: narrow(number(3, "runner")?, "runner")?,
            runner_start: number(4, "runner start")?,
            shell_pid: narrow(number(5, "shell")?, "shell")?,
            shell_start: number(6, "shell start")?,
            cgroup,
        };
        if at_boot {
            marks.push(mark);
        }
    }
    Ok(marks)
}

/// Record the tool call whose guard hook this is. The runner is `runner`,
/// the process that spawned the hook. The hook's own start time is the
/// watermark: a process started later, in this session or cgroup, is the
/// tool call even after it detaches.
///
/// # Errors
///
/// The session, cgroup or start time cannot be read, or the record cannot
/// be written. A failed write leaves a sentinel so later reads fail closed.
pub fn note_tool_call(runner: &Proc) -> Result<(), String> {
    // A tool call whose session, cgroup or start time cannot be read must
    // not look like a runtime that has seen no tool call.
    let here = match here_evidence() {
        Ok(here) => here,
        Err(why) => {
            mark_broken();
            return Err(why);
        }
    };
    let at = match self_start() {
        Ok(at) => at,
        Err(why) => {
            mark_broken();
            return Err(why);
        }
    };
    // sid, watermark, runner pid and start, tool shell pid and start
    // (unset when the shell does not exist yet), cgroup text and boot as hex.
    // One line stays under PIPE_BUF so the append is one write.
    let line = format!(
        "1\t{}\t{at}\t{}\t{}\t0\t0\t{}\n",
        here.sid,
        runner.pid,
        runner.start,
        hex::encode(with_boot(&here.cgroup, boot()))
    );
    if line.len() > 4096 {
        mark_broken();
        return Err("the tool-call record does not fit one write".into());
    }
    // Every directory gets the line. The runtime directory is what a
    // reader with the same XDG_RUNTIME_DIR opens. The other directory
    // is what a reader with a different one opens.
    let wrote = record_dirs()
        .iter()
        .filter(|dir| record_call(dir, &line))
        .count();
    if wrote == 0 {
        mark_broken();
        return Err("the tool-call record cannot be written".into());
    }
    Ok(())
}

/// The unified cgroup v2 path in a `/proc/<pid>/cgroup` body.
///
/// A hybrid v1+v2 file has several lines. The v2 line starts with `0::`.
/// A trailing `\r` or `\n` is not part of the path.
fn cgroup_v2_path(raw: &str) -> Option<&str> {
    raw.lines().find_map(|line| {
        let path = line.strip_prefix("0::")?;
        let path = path.trim_end_matches(['\r', '\n']);
        Some(path)
    })
}

/// Whether `here_cgroup` is the same cgroup as `mark_cgroup` or a cgroup v2
/// child of it. A `/proc/<pid>/cgroup` body may be one `0::/path` line or a
/// hybrid v1+v2 file; the unified path is the `0::` line.
///
/// A mark of `0::/` is the root cgroup. `"/user".strip_prefix("/")` leaves
/// `user`, which does not start with `/`, so the root is matched on its
/// own. A prefix that is not a path boundary (`/user` against `/user.slice`)
/// is not a child.
fn same_or_child_cgroup(mark_cgroup: &str, here_cgroup: &str) -> bool {
    if mark_cgroup.is_empty() || here_cgroup.is_empty() {
        return false;
    }
    if mark_cgroup == here_cgroup {
        return true;
    }
    let (Some(mark_path), Some(here_path)) =
        (cgroup_v2_path(mark_cgroup), cgroup_v2_path(here_cgroup))
    else {
        return false;
    };
    if mark_path.is_empty() || here_path.is_empty() {
        return false;
    }
    if mark_path == here_path {
        return true;
    }
    if mark_path == "/" {
        return here_path.starts_with('/');
    }
    here_path
        .strip_prefix(mark_path)
        .is_some_and(|rest| rest.starts_with('/'))
}

/// Processes strictly above `runner` in `chain`, or the full `chain` when
/// `runner` itself is not listed (a unit test passing only ancestors above
/// the runner).
fn ancestors_above<'a>(runner: &Proc, chain: &'a [Proc]) -> &'a [Proc] {
    let start = chain
        .iter()
        .position(|proc| proc.pid == runner.pid && proc.start == runner.start)
        .map_or(0, |idx| idx + 1);
    chain.get(start..).unwrap_or(&[])
}

/// Ancestors in `above` before the first init or subreaper.
///
/// Empty when that parent is the first ancestor: the runner was reparented
/// straight onto init. Otherwise the last element is the direct child of
/// init, the process whose start time says whether the session is a human
/// terminal from before the tool call or a wrapper spawned with it.
fn below_init(above: &[Proc]) -> &[Proc] {
    let end = above
        .iter()
        .position(is_init_or_subreaper)
        .unwrap_or(above.len());
    &above[..end]
}

/// Whether `parent` is init or a non-terminal process subreaper that adopts
/// orphaned double-forked tool-call children.
fn is_init_or_subreaper(parent: &Proc) -> bool {
    parent.pid == 1
        || matches!(
            parent.comm.as_str(),
            "systemd" | "init" | "tini" | "dumb-init" | "catatonit" | "s6-svscan" | "docker-init"
        )
}

/// Pure decision for [`confirm_runner`]: whether `runner` is a runner a
/// person started rather than a process owned by a recorded tool call.
///
/// Refuses:
/// 1. Any runner that descends from a marked tool-call shell (`shell_pid > 0`)
///    or from the marked runner itself (`runner_pid > 0`), catching in-tree
///    `setsid` and new-pty sub-runners even across cgroup migration.
/// 2. Any younger runner sharing the mark's session id (`mark.sid == here.sid`).
/// 3. Any younger runner in a cross-sid shared or child cgroup when the
///    ancestor walk is truncated or does not end at pid 1, when the runner
///    sits directly under init or a subreaper, or when that init-child
///    started at or after the tool call. `(setsid sh -c 'claude' &)` and a
///    nested `python3 -> sh -> claude` wrapper are that init-child. A human
///    pane under `foot`, `tmux` or `herdr` is not: that terminal started
///    before the mark.
///
/// # Errors
///
/// Why `runner` is still inside a recorded tool call.
fn confirm_runner_at(
    runner: &Proc,
    here: &Here,
    marks: &[ToolMark],
    chain: &[Proc],
) -> Result<(), String> {
    let above = ancestors_above(runner, chain);
    let incomplete = chain.last().is_none_or(|proc| proc.pid != 1);
    let below = below_init(above);

    for mark in marks {
        if mark.runner_pid == runner.pid && mark.runner_start == runner.start {
            continue;
        }
        if mark.shell_pid > 0
            && chain
                .iter()
                .any(|proc| proc.pid == mark.shell_pid && proc.start == mark.shell_start)
        {
            return Err(format!(
                "{} (pid {}) descends from a recorded tool call",
                runner.comm, runner.pid
            ));
        }
        if mark.runner_pid > 0
            && chain
                .iter()
                .any(|proc| proc.pid == mark.runner_pid && proc.start == mark.runner_start)
        {
            return Err(format!(
                "{} (pid {}) descends from a recorded tool call",
                runner.comm, runner.pid
            ));
        }
        if mark.sid == here.sid && runner.start >= mark.at {
            return Err(format!(
                "{} (pid {}) shares a recorded tool call's cgroup or session and is not older than that tool call",
                runner.comm, runner.pid
            ));
        }
        // The direct child of init is the top of `below`. A start at or
        // after the mark is a wrapper spawned with the tool call, not a
        // terminal that was already there.
        let reparented = match below.last() {
            None => true,
            Some(top) => top.start >= mark.at,
        };
        if same_or_child_cgroup(&mark.cgroup, &here.cgroup)
            && runner.start >= mark.at
            && (incomplete || reparented)
        {
            return Err(format!(
                "{} (pid {}) shares a recorded tool call's cgroup or session and is not older than that tool call",
                runner.comm, runner.pid
            ));
        }
    }
    Ok(())
}

/// Whether `runner` is the runner a person started, rather than a process
/// a recorded tool call still owns. No marks means the person has not made
/// a tool call in this runtime yet.
fn confirm_runner(runner: &Proc) -> Result<(), String> {
    let here = here_evidence()?;
    let marks = tool_marks()?;
    let chain = ancestors();
    confirm_runner_at(runner, &here, &marks, &chain)
}

/// The runner that spawned this `ljos hook` itself, or why none did: the
/// parent must be an installed runner ([`exe_runner`]), with no shell or
/// interpreter between them but the `sh -c` the runner runs its hook
/// command in ([`hook_shell`]). That runner must not run inside a tool
/// call, which a runner above it, a tool call's variables in the
/// environment it was started with, or the guard's tool-call record
/// ([`confirm_runner`]) would show. Only such a hook's prompt is the
/// person's. An environment that cannot be read hides the stamp, so it
/// is refused.
///
/// # Errors
///
/// Why the parent is not a runner the person started.
pub fn hook_runner() -> Result<(Proc, &'static str), String> {
    let mut chain = ancestors();
    let parent = chain.first().ok_or("it has no parent process")?;
    if exe_runner(parent.pid).is_none() && chain.len() > 1 && hook_shell(parent.pid) {
        chain.remove(0);
    }
    let parent = &chain[0];
    let Some(runner) = exe_runner(parent.pid) else {
        return Err(format!(
            "its parent, {} (pid {}), is not a runner's own program: a shell, an interpreter or ssh ran it, so a tool call may have",
            parent.comm, parent.pid
        ));
    };
    let env = environ(parent.pid).ok_or_else(|| {
        format!(
            "the environment {} (pid {}) was started with cannot be read, so a tool call's stamp would be hidden",
            parent.comm, parent.pid
        )
    })?;
    if let Some(key) = tool_call_stamp(&env) {
        return Err(format!(
            "{runner} (pid {}) was started with {key} set, inside another runner's tool call",
            parent.pid
        ));
    }
    let above: Vec<(Proc, Option<&'static str>)> = chain[1..]
        .iter()
        .take_while(|p| !ends_the_walk(p))
        .map(|p| (p.clone(), exe_runner(p.pid)))
        .collect();
    let hosted = exe(parent.pid).is_some_and(|exe| hosted_runtime(&exe, own_home().as_deref()));
    if let Some((p, other)) = other_runner_above(runner, hosted, &above) {
        return Err(format!(
            "{runner} (pid {}) runs under {other} (pid {}), inside a tool call",
            parent.pid, p.pid
        ));
    }
    confirm_runner(parent)?;
    Ok((parent.clone(), runner))
}

/// One process in a [`PromptOrigin`]'s chain.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OriginProc {
    pub pid: u32,
    pub comm: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exe: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner: Option<String>,
}

/// The last prompt hook's [`hook_runner`] decision under one runner.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PromptOrigin {
    pub at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// The runner that spawned the hook, when the prompt was the person's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner: Option<String>,
    /// Why the prompt was not stored as the person's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<String>,
    /// The hook's ancestors, nearest first.
    pub chain: Vec<OriginProc>,
}

fn origin_dir() -> PathBuf {
    crate::runtime_dir().join("prompt-origin")
}

/// Keep `decision`, this prompt hook's [`hook_runner`] result, as the
/// last one under its runner: the one that spawned the hook, else the
/// nearest runner above it.
pub fn note_prompt_origin(decision: &Result<(Proc, &'static str), String>, session: Option<&str>) {
    let chain: Vec<OriginProc> = ancestors()
        .iter()
        .map(|p| OriginProc {
            pid: p.pid,
            comm: p.comm.clone(),
            exe: exe(p.pid).map(|e| e.display().to_string()),
            runner: exe_runner(p.pid).map(String::from),
        })
        .collect();
    let record = PromptOrigin {
        at: crate::subagent::now_ms(),
        session: session.map(String::from),
        runner: decision.as_ref().ok().map(|(_, r)| (*r).to_string()),
        refused: decision.as_ref().err().cloned(),
        chain,
    };
    let _ = write_prompt_origin(&origin_dir(), &record);
}

fn write_prompt_origin(dir: &Path, record: &PromptOrigin) -> std::io::Result<()> {
    let key = record
        .runner
        .clone()
        .or_else(|| record.chain.iter().find_map(|p| p.runner.clone()))
        .unwrap_or_else(|| "unknown".into());
    std::fs::create_dir_all(dir)?;
    let text = serde_json::to_string_pretty(record).map_err(std::io::Error::other)?;
    crate::write_file(dir.join(format!("{key}.json")), text)
}

/// Every runner's last prompt-hook decision, by runner name.
#[must_use]
pub fn prompt_origins() -> Vec<(String, PromptOrigin)> {
    read_prompt_origins(&origin_dir())
}

fn read_prompt_origins(dir: &Path) -> Vec<(String, PromptOrigin)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<(String, PromptOrigin)> = entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let name = path
                .file_name()?
                .to_str()?
                .strip_suffix(".json")?
                .to_string();
            let text = std::fs::read_to_string(&path).ok()?;
            Some((name, serde_json::from_str(&text).ok()?))
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

/// One doctor line for a runner's last prompt-hook decision.
#[must_use]
pub fn prompt_origin_line(runner: &str, record: &PromptOrigin, now: u64) -> String {
    let ago = now.saturating_sub(record.at) / 1000;
    let chain = record
        .chain
        .iter()
        .take(4)
        .map(|p| format!("{} {}", p.comm, p.pid))
        .collect::<Vec<_>>()
        .join(" < ");
    match &record.refused {
        None => {
            format!("{runner}: the last prompt, {ago}s ago, was stored as the person's ({chain})")
        }
        Some(why) => format!(
            "{runner}: the last prompt, {ago}s ago, was not stored as the person's: {why} ({chain})"
        ),
    }
}

/// Whether `exe` is an agent host a runner unpacked under its own dot
/// directory ([`APP_HOMES`]), which the runner starts as a program of its own.
fn hosted_runtime(exe: &Path, home: Option<&Path>) -> bool {
    home.is_some_and(|home| {
        APP_HOMES
            .iter()
            .any(|app| exe.starts_with(home.join(app).join("runtime")))
    })
}

/// The first runner in `above`, the processes over a hook's `runner`
/// nearest first, that puts it inside a tool call. A `hosted` runner's
/// agent host ([`hosted_runtime`]) is started through a shell, so the
/// nearest runner of the same name with only shells between is that
/// runner, not another. The editor harness app also hosts the person's own
/// terminals; its agent's shells carry `the runner mark`, which the stamp
/// reads.
fn other_runner_above<'a>(
    runner: &str,
    hosted: bool,
    above: &'a [(Proc, Option<&'static str>)],
) -> Option<(&'a Proc, &'static str)> {
    let launcher = above
        .iter()
        .position(|(p, r)| r.is_some() || !is_shell(p))
        .filter(|&i| hosted && above[i].1 == Some(runner));
    above
        .iter()
        .enumerate()
        .filter(|(i, _)| Some(*i) != launcher)
        .find_map(|(_, (p, r))| r.filter(|r| *r != "cursor").map(|r| (p, r)))
}

/// The one line a prompt hook prints when the prompt is not stored as the
/// person's words. The decision is [`hook_runner`]'s; only the words change.
#[must_use]
pub fn prompt_origin_label(why: &str) -> String {
    let named = |prefix: &str| -> Option<&str> {
        why.strip_prefix(prefix)
            .and_then(|rest| rest.split(" (pid ").next())
            .filter(|name| !name.is_empty())
    };
    if why.contains("not a runner's own program") {
        let name = named("its parent, ").unwrap_or("unknown");
        return format!(
            "label prompt-origin: not stored as the person's words (parent process is `{name}`, not a known runner)"
        );
    }
    if why.contains("cannot be read") {
        let name = named("the environment ").unwrap_or("the parent");
        return format!(
            "label prompt-origin: not stored as the person's words (the environment of `{name}` cannot be read)"
        );
    }
    if why.contains("was started with") {
        return "label prompt-origin: not stored as the person's words (the parent was started inside a tool call)".into();
    }
    if why.contains("runs under") {
        return "label prompt-origin: not stored as the person's words (the parent runs inside another runner)".into();
    }
    if why.contains("descends from a recorded tool call")
        || why.contains("shares a recorded tool call")
    {
        return "label prompt-origin: not stored as the person's words (the parent is inside a recorded tool call)".into();
    }
    if why.contains("no parent") {
        return "label prompt-origin: not stored as the person's words (there is no parent process)".into();
    }
    "label prompt-origin: not stored as the person's words (the parent is not a known runner)"
        .into()
}

/// The same label when the payload itself is not the person's prompt.
#[must_use]
pub fn prompt_not_person_label(why: &str) -> String {
    let reason = match why {
        "LJOS_UNATTENDED is set" => "this session is unattended",
        "a subagent's brief" => "this is a subagent brief",
        "another thread's prompt" => "this prompt is from another thread",
        other => other,
    };
    format!("label prompt-origin: not stored as the person's words ({reason})")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_killed_child_that_nobody_collected_does_not_run() {
        let _env_read = crate::test_env_read_lock();
        let mut child = crate::program("sleep").unwrap().arg("60").spawn().unwrap();
        let pid = child.id();
        assert!(running(pid));
        child.kill().unwrap();
        // Nothing waits for the child here, so it stays a zombie.
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while running(pid) {
            assert!(
                std::time::Instant::now() < until,
                "a killed child still counts as running"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        child.wait().unwrap();
        assert!(!running(pid));
    }

    #[test]
    fn only_a_pid_the_kernel_knows_runs() {
        let _env_read = crate::test_env_read_lock();
        assert!(running(std::process::id()));
        assert!(!running(0));
        assert!(!running(u32::MAX));
        assert!(!running(i32::MAX as u32));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_first_thread_that_ended_is_dead_only_with_its_process() {
        let _env_read = crate::test_env_read_lock();
        let line = |state: &str, threads: u32| {
            format!(
                "77 (a (b) c) {state} 1 77 77 0 -1 4194560 0 0 0 0 0 0 0 0 20 0 {threads} 0 4242 0 0"
            )
        };
        let read = |state: &str, threads: u32| stat_line(&line(state, threads)).unwrap();
        assert!(read("Z", 1).dead);
        assert!(read("X", 1).dead);
        assert!(!read("Z", 3).dead, "its other threads still run");
        assert!(!read("S", 1).dead);
        let stat = read("R", 2);
        assert_eq!(
            (stat.comm.as_str(), stat.ppid, stat.start),
            ("a (b) c", 1, 4242)
        );
        assert!(stat_line("77 (cut short) Z 1").is_none());
    }

    /// [`runner_of_file`] for the file `path` names now.
    #[cfg(target_os = "linux")]
    fn runner_here(
        path: &Path,
        home: Option<&Path>,
        store: &Path,
        person: &Person,
    ) -> Option<&'static str> {
        use std::os::unix::fs::MetadataExt as _;
        let meta = std::fs::metadata(path).ok()?;
        runner_of_file(path, home, store, person, (meta.dev(), meta.ino()))
    }

    #[test]
    fn an_editor_name_matches_the_file_and_not_a_shell() {
        let _env_read = crate::test_env_read_lock();
        assert!(is_editor_name("Cursor"));
        assert!(is_editor_name("/Applications/Cursor Helper"));
        assert!(is_editor_name("cursor-agent"));
        assert!(!is_editor_name("bash"));
        assert!(!is_editor_name("python3"));
    }

    #[test]
    fn a_runner_over_its_own_agent_host_is_not_another_runner() {
        let _env_read = crate::test_env_read_lock();
        let at = |pid: u32, comm: &str, runner: Option<&'static str>| {
            (
                Proc {
                    pid,
                    start: u64::from(pid),
                    comm: comm.into(),
                },
                runner,
            )
        };
        // node (the agent host) <- sh (its supervisor) <- grok.real
        let own = [at(11, "sh", None), at(10, "grok.real", Some("grok"))];
        assert_eq!(other_runner_above("grok", true, &own), None);
        // A runner that is not an agent host under its own home is not
        // started by another copy of itself.
        let pinned = other_runner_above("grok", false, &own).map(|(p, _)| p.pid);
        assert_eq!(pinned, Some(10));
        // The same agent host started from a shell another grok's tool call
        // runs is inside that call.
        let nested = [
            at(21, "sh", None),
            at(20, "grok.real", Some("grok")),
            at(12, "bash", None),
            at(11, "node", Some("grok")),
        ];
        let inside = other_runner_above("grok", true, &nested).map(|(p, _)| p.pid);
        assert_eq!(inside, Some(11));
        // A program between them is not a supervisor.
        let wrapped = [at(31, "python3", None), at(30, "grok.real", Some("grok"))];
        let inside = other_runner_above("grok", true, &wrapped).map(|(p, _)| p.pid);
        assert_eq!(inside, Some(30));
        let other = [at(41, "sh", None), at(40, "claude", Some("claude"))];
        let named = other_runner_above("grok", true, &other).map(|(_, r)| r);
        assert_eq!(named, Some("claude"));
        let editor = [at(51, "zsh", None), at(50, "Cursor", Some("cursor"))];
        assert_eq!(other_runner_above("claude", false, &editor), None);
        let home = Path::new("/home/u");
        let host = home.join(".grok/runtime/7d21c2/node/bin/node");
        assert!(hosted_runtime(&host, Some(home)));
        assert!(!hosted_runtime(
            Path::new("/opt/grok-build/grok.real"),
            Some(home)
        ));
        assert!(!hosted_runtime(&home.join(".grok/bin/grok"), Some(home)));
        assert!(!hosted_runtime(&host, None));
    }

    #[test]
    fn a_runner_is_read_from_the_file_it_runs_from() {
        let _env_read = crate::test_env_read_lock();
        let roots = install_roots(Some(Path::new("/home/u")));
        for (path, want) in [
            ("/home/u/.local/share/claude/versions/2.1.3", Some("claude")),
            ("/home/u/.local/bin/claude", Some("claude")),
            (
                "/usr/lib/node_modules/@anthropic-ai/claude-code/cli.js",
                Some("claude"),
            ),
            (
                "/usr/lib/node_modules/@openai/codex/vendor/x86_64-unknown-linux-musl/codex/codex",
                Some("codex"),
            ),
            (
                "/home/u/.local/share/cursor-agent/versions/2025.10.2-abc/node",
                Some("cursor-agent"),
            ),
            ("/usr/share/cursor/cursor", Some("cursor")),
            ("/usr/local/bin/codex", Some("codex")),
            ("/usr/bin/claude", Some("claude")),
            ("/bin/grok", Some("grok")),
            (
                "/home/u/.grok/runtime/7d21c225e4822da54c488cb3eb6f251c7b39a625d317886850a9723c7378ffe4/node/bin/node",
                Some("grok"),
            ),
            ("/home/u/.grok/bin/grok", Some("grok")),
            ("/home/u/.grokx/runtime/node/bin/node", None),
            ("/home/u/.claude/local/node", None),
            ("/home/u/plant/.grok/runtime/node", None),
            ("/home/u/.cargo/bin/codex", Some("codex")),
            (
                "/home/u/.npm-global/lib/node_modules/@anthropic-ai/claude-code/cli.js",
                Some("claude"),
            ),
            (
                "/nix/store/0c9yapqd0b8y4mj5xj7mrpmhy3l5ykh8-claude-code-2.0.1/bin/claude",
                Some("claude"),
            ),
            ("/usr/bin/node", None),
            ("/usr/bin/bash", None),
            ("/usr/bin/python3", None),
            ("/usr/bin/ssh", None),
            ("/home/u/.cargo/bin/ljos", None),
            ("/tmp/claude", None),
            ("/tmp/claude/versions/2.1.3", None),
            ("/home/u/runners/claude", None),
            ("/home/u/plant/grok", None),
            ("/home/u/plant/bin/claude", None),
            ("/home/u/.local/bin/claude (deleted)", None),
            ("/home/u/plant/.local/bin/claude", None),
            ("/tmp/.local/bin/claude", None),
            ("/tmp/project/node_modules/.bin/claude", None),
            ("/home/u/../other/.local/bin/claude", None),
            ("/home/uu/.local/bin/claude", None),
            ("/home/other/.local/bin/claude", None),
            ("/home/u/.local/binx/claude", None),
            ("/home/u/.local/bin/../../plant/claude", None),
            ("/home/u/.local/share/plant/claude", None),
            ("/home/u/.local/share/claude-plant/claude", None),
            ("/home/u/src/app/node_modules/.bin/claude", None),
            ("/usr/binx/claude", None),
            ("/usr/share/plant/claude", None),
            ("/usr/lib/node_modules/../../../tmp/claude", None),
            ("/opt/plant/claude", None),
            ("/var/tmp/.local/bin/claude", None),
            ("/dev/shm/node_modules/.bin/claude", None),
            ("/nix/store/claude/bin/claude", None),
            (
                "/nix/store/0c9yapqd0b8y4mj5xj7mrpmhy3l5ykh8/bin/claude",
                None,
            ),
            (
                "/nix/store/0c9yapqd0b8y4mj5xj7mrpmhy3l5ykhe-claude-code-2.0.1/bin/claude",
                None,
            ),
        ] {
            let got = runner_below(Path::new(path), &roots, Path::new(NIX_STORE))
                .map(|(runner, _)| runner);
            assert_eq!(got, want, "{path}");
        }
    }

    /// A runner is read where the kernel resolves it. A link from the
    /// person's own `~/.local/bin` into `/tmp`, a path that climbs out of
    /// that home into another, and a file anyone may rewrite or reach
    /// through a directory anyone may write are not installed copies; the
    /// same file kept by the person is.
    #[cfg(target_os = "linux")]
    #[test]
    fn an_install_root_holds_only_what_resolves_inside_it() {
        let _env_read = crate::test_env_read_lock();
        let base = tempfile::Builder::new()
            .prefix(".ljos-roots-")
            .tempdir_in(own_home().expect("this user's passwd entry names a home"))
            .unwrap();
        let home = base.path().join("u");
        let person = Person::new(&SystemAccounts);
        let store = PathBuf::from(NIX_STORE);
        let program = |dir: &Path, name: &str| {
            std::fs::create_dir_all(dir).unwrap();
            let path = dir.join(name);
            crate::install_executable(&path, "").unwrap();
            path
        };
        let bin = home.join(".local/bin");
        let claude = program(&bin, "claude");
        assert_eq!(
            runner_here(&claude, Some(&home), &store, &person),
            Some("claude")
        );

        let away = tempfile::tempdir().unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "links a path that is not a git hook"
        )]
        std::os::unix::fs::symlink(program(away.path(), "codex"), bin.join("codex")).unwrap();
        assert_eq!(
            runner_here(&bin.join("codex"), Some(&home), &store, &person),
            None
        );

        program(&base.path().join("other/.local/bin"), "claude");
        let climbed = home.join("../other/.local/bin/claude");
        assert_eq!(runner_here(&climbed, Some(&home), &store, &person), None);

        crate::change_mode(&claude, 0o757).unwrap();
        assert_eq!(runner_here(&claude, Some(&home), &store, &person), None);

        let open = bin.join("open");
        let grok = program(&open, "grok");
        assert_eq!(
            runner_here(&grok, Some(&home), &store, &person),
            Some("grok")
        );
        crate::change_mode(&open, 0o777).unwrap();
        assert_eq!(runner_here(&grok, Some(&home), &store, &person), None);
    }

    /// Whoever may write the directory an install root sits in may swap
    /// the root, so that directory is judged as the root is: each root
    /// under the person's home is refused once its own directory is
    /// writable by anyone or by a group the person shares.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_root_in_a_directory_others_may_write_is_refused() {
        let _env_read = crate::test_env_read_lock();
        let base = tempfile::Builder::new()
            .prefix(".ljos-above-")
            .tempdir_in(own_home().expect("this user's passwd entry names a home"))
            .unwrap();
        let home = base.path().join("u");
        let store = PathBuf::from(NIX_STORE);
        let person = Person::new(&SystemAccounts);
        let staff = FakeAccounts {
            user: Some("u"),
            group: Some("staff"),
            members: &["u", "v"],
            primary: Some(vec![person.uid]),
        };
        let sharing = Person::new(&staff);
        let mut files: Vec<PathBuf> = vec![
            home.join(".local/bin/claude"),
            home.join(".cargo/bin/codex"),
            home.join(".npm-global/lib/node_modules/@anthropic-ai/claude-code/cli.js"),
            home.join(".grok/runtime/7d21c225e4822da54c488cb3eb6f251c7b39a625d317886850a9723c7378ffe4/node/bin/node"),
        ];
        files.extend(
            HOOK_RUNNERS
                .iter()
                .map(|(name, _)| home.join(".local/share").join(name).join(name)),
        );
        for file in &files {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            #[expect(
                clippy::disallowed_methods,
                reason = "writes a file that is not a git hook"
            )]
            std::fs::write(file, "").unwrap();
        }
        let set = |dir: &Path, mode| {
            crate::change_mode(dir, mode).unwrap();
        };
        for root in install_roots(Some(&home))
            .iter()
            .filter(|r| r.starts_with(&home))
        {
            let file = files.iter().find(|f| f.starts_with(root)).unwrap();
            let above = root.parent().unwrap();
            let runner = |who| runner_here(file, Some(&home), &store, who);
            assert!(runner(&person).is_some(), "{}", root.display());
            set(above, 0o757);
            assert_eq!(runner(&person), None, "{}", root.display());
            set(above, 0o775);
            assert_eq!(runner(&sharing), None, "{}", root.display());
            set(above, 0o755);
        }

        let uid = person.uid;
        let owner = |uid, mode| Owner {
            uid,
            gid: person.gid,
            mode,
        };
        let walk = |above| [owner(0, 0o755), above, owner(uid, 0o755), owner(uid, 0o755)];
        assert!(walk_kept(&walk(owner(uid, 0o755)), 2, false, &person));
        assert!(walk_kept(&walk(owner(0, 0o755)), 2, false, &person));
        assert!(!walk_kept(&walk(owner(uid + 1, 0o755)), 2, false, &person));
        assert!(!walk_kept(&walk(owner(uid, 0o757)), 2, false, &person));
        assert!(!walk_kept(&walk(owner(uid, 0o775)), 2, false, &sharing));
    }

    /// The file judged is the one opened. A directory swapped after the
    /// path resolved, for a link or for another directory holding a file
    /// of the same name, is not walked through, and a file that is not
    /// the one the process runs is not its runner.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_parent_swapped_after_the_path_resolved_is_refused() {
        let _env_read = crate::test_env_read_lock();
        use std::os::unix::fs::MetadataExt as _;
        let base = tempfile::Builder::new()
            .prefix(".ljos-swap-")
            .tempdir_in(own_home().expect("this user's passwd entry names a home"))
            .unwrap();
        let home = std::fs::canonicalize(base.path()).unwrap().join("u");
        let person = Person::new(&SystemAccounts);
        let store = PathBuf::from(NIX_STORE);
        let versions = home.join(".local/share/claude/versions");
        let other = home.join("other");
        for dir in [&versions, &other] {
            std::fs::create_dir_all(dir).unwrap();
            #[expect(
                clippy::disallowed_methods,
                reason = "writes a file that is not a git hook"
            )]
            std::fs::write(dir.join("2.1.3"), "").unwrap();
        }
        let id = |path: &Path| {
            let meta = std::fs::metadata(path).unwrap();
            (meta.dev(), meta.ino())
        };
        let file = versions.join("2.1.3");
        let (running, planted) = (id(&file), id(&other.join("2.1.3")));
        let runner = |expect| runner_at(&file, Some(&home), &store, &person, expect);
        assert_eq!(runner(running), Some("claude"));

        #[expect(
            clippy::disallowed_methods,
            reason = "renames a path that is not a git hook"
        )]
        std::fs::rename(&versions, home.join("held")).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "links a path that is not a git hook"
        )]
        std::os::unix::fs::symlink(&other, &versions).unwrap();
        assert_eq!(runner(running), None);
        assert_eq!(runner(planted), None);

        std::fs::remove_file(&versions).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "renames a path that is not a git hook"
        )]
        std::fs::rename(&other, &versions).unwrap();
        assert_eq!(runner(running), None);
    }

    /// A process is its runner only through the (device, inode) the
    /// kernel reports for its executable. When that cannot be read, the
    /// path the link names is not trusted in its place.
    #[cfg(target_os = "linux")]
    #[test]
    fn an_executable_that_cannot_be_read_is_no_runner() {
        let _env_read = crate::test_env_read_lock();
        use std::os::unix::fs::MetadataExt as _;
        let base = tempfile::Builder::new()
            .prefix(".ljos-exe-")
            .tempdir_in(own_home().expect("this user's passwd entry names a home"))
            .unwrap();
        let home = base.path().join("u");
        let bin = home.join(".local/bin");
        std::fs::create_dir_all(&bin).unwrap();
        let claude = bin.join("claude");
        crate::install_executable(&claude, "").unwrap();
        let meta = std::fs::metadata(&claude).unwrap();
        let person = Person::new(&SystemAccounts);
        let store = PathBuf::from(NIX_STORE);
        let runner = |running| runner_from(&claude, running, || None, Some(&home), &store, &person);
        assert_eq!(runner(Some((meta.dev(), meta.ino()))), Some("claude"));
        assert_eq!(runner(None), None);
    }

    /// A runtime's script names the runner only when the runtime is an
    /// installed copy of its exact name, kept as a runner file is and the
    /// file the process runs. A `node` of a tool call's own making, or a
    /// program whose name merely starts like one, may name any script.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_script_names_the_runner_only_for_an_installed_runtime() {
        let _env_read = crate::test_env_read_lock();
        use std::os::unix::fs::MetadataExt as _;
        let base = tempfile::Builder::new()
            .prefix(".ljos-runtime-")
            .tempdir_in(own_home().expect("this user's passwd entry names a home"))
            .unwrap();
        let home = base.path().join("u");
        let away = tempfile::tempdir().unwrap();
        let program = |dir: &Path, name: &str| {
            std::fs::create_dir_all(dir).unwrap();
            let path = dir.join(name);
            crate::install_executable(&path, "").unwrap();
            path
        };
        let id = |path: &Path| {
            let meta = std::fs::metadata(path).unwrap();
            (meta.dev(), meta.ino())
        };
        let cli = program(
            &home.join(".npm-global/lib/node_modules/@anthropic-ai/claude-code"),
            "cli.js",
        );
        let bin = home.join(".local/bin");
        let node = program(&bin, "node");
        let person = Person::new(&SystemAccounts);
        let store = PathBuf::from(NIX_STORE);
        let runner = |exe: &Path, running| {
            runner_from(
                exe,
                Some(running),
                || Some(cli.clone()),
                Some(&home),
                &store,
                &person,
            )
        };
        assert_eq!(runner(&node, id(&node)), Some("claude"));
        assert_eq!(runner(&node, id(&cli)), None);
        for planted in [
            program(&bin, "node-v20"),
            program(&bin, "nodejs_modules"),
            program(away.path(), "node"),
        ] {
            assert_eq!(
                runner(&planted, id(&planted)),
                None,
                "{}",
                planted.display()
            );
        }
        crate::change_mode(&node, 0o757).unwrap();
        assert_eq!(runner(&node, id(&node)), None);
    }

    /// A Nix store entry is a runner only while Nix alone keeps it. A
    /// store the person owns counts as a single-user install only while
    /// no one else may write it; a root's store must be closed to the
    /// person, sticky when its group may write it, and hold root's
    /// entries.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_nix_entry_is_a_runner_only_in_a_store_nix_keeps() {
        let _env_read = crate::test_env_read_lock();
        let base = tempfile::Builder::new()
            .prefix(".ljos-store-")
            .tempdir_in(own_home().expect("this user's passwd entry names a home"))
            .unwrap();
        let store = base.path().join("store");
        let bin = store.join("0c9yapqd0b8y4mj5xj7mrpmhy3l5ykh8-claude-code-2.0.1/bin");
        std::fs::create_dir_all(&bin).unwrap();
        let claude = bin.join("claude");
        crate::install_executable(&claude, "").unwrap();
        let person = Person::new(&SystemAccounts);
        let set = |mode| {
            crate::change_mode(&store, mode).unwrap();
        };
        let runner = || runner_here(&claude, None, &store, &person);

        set(0o755);
        assert_eq!(runner(), Some("claude"));
        for mode in [0o775, 0o757, 0o777, 0o1775, 0o1777] {
            set(mode);
            assert_eq!(runner(), None, "{mode:o}");
        }
        set(0o755);

        let uid = person.uid;
        let nixbld = person.gid + 1;
        let owner = |uid, gid, mode| Owner { uid, gid, mode };
        let outsider = Person {
            groups: Some(vec![]),
            ..Person::new(&SystemAccounts)
        };
        let builder = Person {
            groups: Some(vec![nixbld]),
            ..Person::new(&SystemAccounts)
        };
        let unread = Person {
            groups: None,
            ..Person::new(&SystemAccounts)
        };
        let root_entry = owner(0, 0, 0o555);
        let own_entry = owner(uid, uid, 0o555);
        for (store, entry, who, want) in [
            (owner(0, nixbld, 0o1775), root_entry, &outsider, true),
            (owner(0, 0, 0o755), root_entry, &outsider, true),
            (owner(0, nixbld, 0o1775), own_entry, &outsider, false),
            (owner(0, nixbld, 0o775), root_entry, &outsider, false),
            (owner(0, nixbld, 0o1775), root_entry, &builder, false),
            (owner(0, nixbld, 0o1775), root_entry, &unread, false),
            (owner(0, 0, 0o1777), root_entry, &outsider, false),
            (owner(uid, uid, 0o755), own_entry, &outsider, true),
            (owner(uid, uid, 0o755), root_entry, &outsider, true),
            (owner(uid, uid, 0o775), own_entry, &outsider, false),
            (owner(uid, uid, 0o1777), own_entry, &outsider, false),
            (
                owner(uid, uid, 0o755),
                owner(uid + 1, 0, 0o555),
                &outsider,
                false,
            ),
            (owner(uid + 1, 0, 0o755), own_entry, &outsider, false),
        ] {
            assert_eq!(
                store_keeps(store, entry, who),
                want,
                "{}:{} {:o}",
                store.uid,
                store.gid,
                store.mode
            );
        }
    }

    /// One user `u`, the name and members of whatever group is asked
    /// for, and the uids whose primary group it is.
    #[cfg(target_os = "linux")]
    struct FakeAccounts {
        user: Option<&'static str>,
        group: Option<&'static str>,
        members: &'static [&'static str],
        primary: Option<Vec<u32>>,
    }

    #[cfg(target_os = "linux")]
    impl Accounts for FakeAccounts {
        fn user_name(&self, _uid: u32) -> Option<std::ffi::OsString> {
            self.user.map(Into::into)
        }

        fn group(&self, _gid: u32) -> Option<GroupEntry> {
            self.group.map(|name| GroupEntry {
                name: name.into(),
                members: self.members.iter().map(Into::into).collect(),
            })
        }

        fn primary_members(&self, _gid: u32) -> Option<Vec<u32>> {
            self.primary.clone()
        }
    }

    /// A runner file the person's primary group may write is theirs only
    /// when that group is: named for them, listing no one else, and no
    /// other account's primary group. An account lookup that fails is
    /// not such a group.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_group_write_counts_only_from_a_group_the_person_has_alone() {
        let _env_read = crate::test_env_read_lock();
        // SAFETY: getuid takes no arguments and only reads the process
        // identity.
        let uid = unsafe { libc::getuid() };
        let alone = |members, primary| FakeAccounts {
            user: Some("u"),
            group: Some("u"),
            members,
            primary: Some(primary),
        };
        let shared = [
            FakeAccounts {
                group: Some("staff"),
                ..alone(&[], vec![uid])
            },
            FakeAccounts {
                group: None,
                ..alone(&[], vec![uid])
            },
            alone(&["u", "v"], vec![uid]),
            alone(&["v"], vec![uid]),
            alone(&[], vec![uid, uid + 1]),
            FakeAccounts {
                user: None,
                ..alone(&[], vec![uid])
            },
            FakeAccounts {
                primary: None,
                ..alone(&[], vec![uid])
            },
        ];

        let base = tempfile::Builder::new()
            .prefix(".ljos-group-")
            .tempdir_in(own_home().expect("this user's passwd entry names a home"))
            .unwrap();
        let home = base.path().join("u");
        let bin = home.join(".local/bin");
        std::fs::create_dir_all(&bin).unwrap();
        let claude = bin.join("claude");
        crate::install_executable_mode(&claude, "", 0o775).unwrap();
        let store = PathBuf::from(NIX_STORE);

        for accounts in [alone(&[], vec![uid]), alone(&["u"], vec![uid, uid])] {
            assert!(group_is_private(&accounts, uid, 0));
            let person = Person::new(&accounts);
            assert_eq!(
                runner_here(&claude, Some(&home), &store, &person),
                Some("claude")
            );
        }
        for accounts in &shared {
            assert!(!group_is_private(accounts, uid, 0));
            let person = Person::new(accounts);
            assert_eq!(runner_here(&claude, Some(&home), &store, &person), None);
        }
    }

    /// The accounts in a group are read from `passwd` only when
    /// `nsswitch.conf` names that file alone, and a file that cannot be
    /// read whole lists no one rather than fewer.
    #[test]
    fn a_primary_group_is_listed_only_from_a_passwd_file_read_whole() {
        let _env_read = crate::test_env_read_lock();
        let etc = tempfile::tempdir().unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        let write = |name: &str, text: &str| std::fs::write(etc.path().join(name), text).unwrap();
        let passwd = "root:x:0:0::/root:/bin/sh\nu:x:1000:1000::/home/u:/bin/sh\n";
        write("passwd", passwd);
        assert_eq!(primary_in_files(etc.path(), 1000), None, "no nsswitch.conf");
        for conf in [
            "passwd: files systemd\n",
            "passwd: sss files\n",
            "passwd: compat\n",
            "passwd: files [NOTFOUND=return] ldap\n",
            "passwd: files\npasswd: files ldap\n",
            "group: files\n",
        ] {
            write("nsswitch.conf", conf);
            assert_eq!(primary_in_files(etc.path(), 1000), None, "{conf}");
        }
        write(
            "nsswitch.conf",
            "# local\npasswd:   files # only\ngroup: files\n",
        );
        assert_eq!(primary_in_files(etc.path(), 1000), Some(vec![1000]));
        assert_eq!(primary_in_files(etc.path(), 7), Some(vec![]));
        for extra in [
            "+@admins\n",
            "-v\n",
            "v:x:1001\n",
            "v:x:one:1000::/home/v:/bin/sh\n",
        ] {
            write("passwd", &format!("{passwd}{extra}"));
            assert_eq!(primary_in_files(etc.path(), 1000), None, "{extra}");
        }
        write(
            "passwd",
            &format!("{passwd}\n# kept\nv:x:1001:1000::/home/v:/bin/sh\n"),
        );
        assert_eq!(primary_in_files(etc.path(), 1000), Some(vec![1000, 1001]));
        std::fs::remove_file(etc.path().join("passwd")).unwrap();
        assert_eq!(primary_in_files(etc.path(), 1000), None);
    }

    /// A group is read from `group` only when `nsswitch.conf` names that
    /// file alone, and only when one line has its gid: a second line's
    /// members hold the group as well, though a lookup returns the first.
    #[test]
    fn a_group_is_read_only_from_one_line_of_a_group_file_read_whole() {
        let _env_read = crate::test_env_read_lock();
        let etc = tempfile::tempdir().unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        let write = |name: &str, text: &str| std::fs::write(etc.path().join(name), text).unwrap();
        let group = "root:x:0:\nu:x:1000:\nstaff:x:50:u,v\n";
        write("group", group);
        let read = |gid| {
            group_in_files(etc.path(), gid).map(|g| {
                let members: Vec<String> = g
                    .members
                    .iter()
                    .map(|m| m.to_string_lossy().into_owned())
                    .collect();
                (g.name.to_string_lossy().into_owned(), members)
            })
        };
        assert_eq!(read(1000), None, "no nsswitch.conf");
        for conf in ["group: files systemd\n", "group: sss\n", "passwd: files\n"] {
            write("nsswitch.conf", conf);
            assert_eq!(read(1000), None, "{conf}");
        }
        write("nsswitch.conf", "passwd: files\ngroup: files\n");
        assert_eq!(read(1000), Some(("u".into(), vec![])));
        assert_eq!(
            read(50),
            Some(("staff".into(), vec!["u".into(), "v".into()]))
        );
        assert_eq!(read(7), None);
        for extra in ["shadow:x:1000:v\n", "+:::\n", "w:x:1000\n", "w:x:ten:\n"] {
            write("group", &format!("{group}{extra}"));
            assert_eq!(read(1000), None, "{extra}");
        }
    }

    #[test]
    fn same_or_child_cgroup_treats_the_root_as_a_parent() {
        let _env_read = crate::test_env_read_lock();
        assert_eq!(cgroup_v2_path("0::/\n"), Some("/"));
        assert_eq!(cgroup_v2_path("0::/app.slice\n"), Some("/app.slice"));
        assert_eq!(
            cgroup_v2_path("0::/app.slice/sub\n"),
            Some("/app.slice/sub")
        );
        assert_eq!(
            cgroup_v2_path("12:pids:/user.slice\n0::/app.slice\n"),
            Some("/app.slice")
        );
        assert_eq!(cgroup_v2_path("0::/app.slice\r\n"), Some("/app.slice"));
        assert!(same_or_child_cgroup("0::/\n", "0::/app.slice\n"));
        assert!(same_or_child_cgroup(
            "0::/app.slice\n",
            "0::/app.slice/sub\n"
        ));
        assert!(same_or_child_cgroup(
            "12:pids:/user.slice\n0::/app.slice\n",
            "0::/app.slice/sub\n"
        ));
        assert!(same_or_child_cgroup(
            "12:pids:/user.slice\n0::/app.slice\n",
            "0::/app.slice\n"
        ));
        assert!(!same_or_child_cgroup(
            "0::/app.slice\n",
            "0::/other.slice\n"
        ));
        assert!(!same_or_child_cgroup(
            "12:pids:/user.slice\n0::/app.slice\n",
            "12:pids:/user.slice\n"
        ));
        assert!(same_or_child_cgroup("0::/", "0::/"));
        assert!(same_or_child_cgroup(
            "0::/",
            "0::/user.slice/user-1000.slice/app.slice/foot-server.service"
        ));
        assert!(!same_or_child_cgroup("0::/", "0::"));
        assert!(same_or_child_cgroup("0::/app.slice", "0::/app.slice"));
        assert!(same_or_child_cgroup(
            "0::/app.slice",
            "0::/app.slice/foot-server.service"
        ));
        assert!(!same_or_child_cgroup("0::/user", "0::/user.slice"));
        assert!(!same_or_child_cgroup("0::/app.slice", "0::/other.slice"));
        assert!(!same_or_child_cgroup("", "0::/app.slice"));
        assert!(!same_or_child_cgroup("0::/app.slice", ""));
        assert!(!same_or_child_cgroup(
            "1:name=systemd:/app",
            "1:name=systemd:/app/child"
        ));
        assert!(same_or_child_cgroup(
            "1:name=systemd:/app",
            "1:name=systemd:/app"
        ));
    }

    #[test]
    fn confirm_runner_at_allows_separate_human_pane_in_shared_terminal_cgroup() {
        let _env_read = crate::test_env_read_lock();
        let foot_cg = concat!(
            "0::/user.slice/user-1000.slice/user@1000.service/",
            "app.slice/foot-server.service"
        );
        let mark = ToolMark {
            sid: 34_809,
            at: 1_000,
            runner_pid: 34_820,
            runner_start: 900,
            shell_pid: 0,
            shell_start: 0,
            cgroup: foot_cg.into(),
        };
        let runner_b = Proc {
            pid: 2_195_479,
            start: 5_000,
            comm: "node".into(),
        };
        let here_b = Here {
            sid: 2_195_478,
            cgroup: foot_cg.into(),
        };
        // Pane opened before or after the mark: parent is a shell, then
        // herdr, foot, and init. A shared terminal cgroup is not the tool call.
        let chain_old_shell = vec![
            runner_b.clone(),
            Proc {
                pid: 2_195_478,
                start: 4_999,
                comm: "sh".into(),
            },
            Proc {
                pid: 2_195_092,
                start: 4_900,
                comm: "grok.real".into(),
            },
            Proc {
                pid: 13_564,
                start: 100,
                comm: "bash".into(),
            },
            Proc {
                pid: 13_549,
                start: 90,
                comm: "herdr".into(),
            },
            Proc {
                pid: 7_125,
                start: 80,
                comm: "foot".into(),
            },
            Proc {
                pid: 1,
                start: 1,
                comm: "systemd".into(),
            },
        ];
        assert!(confirm_runner_at(
            &runner_b,
            &here_b,
            std::slice::from_ref(&mark),
            &chain_old_shell
        )
        .is_ok());

        let chain_new_shell = vec![
            runner_b.clone(),
            Proc {
                pid: 2_195_478,
                start: 4_999,
                comm: "bash".into(),
            },
            Proc {
                pid: 13_549,
                start: 90,
                comm: "herdr".into(),
            },
            Proc {
                pid: 7_125,
                start: 80,
                comm: "foot".into(),
            },
            Proc {
                pid: 1,
                start: 1,
                comm: "systemd".into(),
            },
        ];
        assert!(confirm_runner_at(
            &runner_b,
            &here_b,
            std::slice::from_ref(&mark),
            &chain_new_shell
        )
        .is_ok());

        // The direct child of init is the terminal, and it started before
        // the mark. A shell opened later in that terminal is still a person.
        let human = Here {
            sid: 500,
            cgroup: foot_cg.into(),
        };
        let human_runner = Proc {
            pid: 800,
            start: 5_000,
            comm: "claude".into(),
        };
        for terminal in ["foot", "tmux", "herdr"] {
            let chain = vec![
                human_runner.clone(),
                Proc {
                    pid: 500,
                    start: 4_900,
                    comm: "zsh".into(),
                },
                Proc {
                    pid: 40,
                    start: 50,
                    comm: terminal.into(),
                },
                Proc {
                    pid: 1,
                    start: 1,
                    comm: "systemd".into(),
                },
            ];
            assert!(
                confirm_runner_at(&human_runner, &human, std::slice::from_ref(&mark), &chain)
                    .is_ok(),
                "{terminal} started before the mark, so this is a human pane"
            );
        }
    }

    #[test]
    fn confirm_runner_at_refuses_same_sid_descendant_setsid_and_double_fork_daemon() {
        let _env_read = crate::test_env_read_lock();
        let foot_cg = concat!(
            "0::/user.slice/user-1000.slice/user@1000.service/",
            "app.slice/foot-server.service"
        );
        let mark = ToolMark {
            sid: 34_809,
            at: 1_000,
            runner_pid: 34_820,
            runner_start: 900,
            shell_pid: 0,
            shell_start: 0,
            cgroup: foot_cg.into(),
        };
        let young = Proc {
            pid: 50_000,
            start: 2_000,
            comm: "grok".into(),
        };

        // Same-sid younger runner is refused even with a normal bash parent.
        let same_sid_here = Here {
            sid: 34_809,
            cgroup: foot_cg.into(),
        };
        let normal_chain = vec![
            young.clone(),
            Proc {
                pid: 40_000,
                start: 1_500,
                comm: "bash".into(),
            },
            Proc {
                pid: 1,
                start: 1,
                comm: "systemd".into(),
            },
        ];
        let err = confirm_runner_at(
            &young,
            &same_sid_here,
            std::slice::from_ref(&mark),
            &normal_chain,
        )
        .expect_err("same-sid younger runner must be refused");
        assert!(err.contains("shares a recorded tool call"), "{err}");

        // In-tree setsid child under the marked runner is refused in a new
        // sid and a new cgroup.
        let escaped_here = Here {
            sid: 99_999,
            cgroup: "0::/other.slice".into(),
        };
        let descendant_chain = vec![
            young.clone(),
            Proc {
                pid: 45_000,
                start: 1_200,
                comm: "sh".into(),
            },
            Proc {
                pid: 34_820,
                start: 900,
                comm: "claude".into(),
            },
            Proc {
                pid: 1,
                start: 1,
                comm: "systemd".into(),
            },
        ];
        let err = confirm_runner_at(
            &young,
            &escaped_here,
            std::slice::from_ref(&mark),
            &descendant_chain,
        )
        .expect_err("in-tree setsid descendant of marked runner must be refused");
        assert!(err.contains("descends from a recorded tool call"), "{err}");

        // Double-forked daemon reparented to a subreaper, in the same or a
        // child cgroup, is refused.
        let cross_sid_same_cg = Here {
            sid: 88_888,
            cgroup: foot_cg.into(),
        };
        let child_cg_here = Here {
            sid: 88_888,
            cgroup: format!("{foot_cg}/sub.scope"),
        };
        for reparent in [
            Proc {
                pid: 1,
                start: 1,
                comm: "systemd".into(),
            },
            Proc {
                pid: 2_200,
                start: 10,
                comm: "systemd".into(),
            },
            Proc {
                pid: 3_300,
                start: 20,
                comm: "tini".into(),
            },
        ] {
            let orphan_chain = vec![young.clone(), reparent];
            assert!(
                confirm_runner_at(
                    &young,
                    &cross_sid_same_cg,
                    std::slice::from_ref(&mark),
                    &orphan_chain,
                )
                .is_err(),
                "double-fork reparented to subreaper must be refused"
            );
            assert!(
                confirm_runner_at(
                    &young,
                    &child_cg_here,
                    std::slice::from_ref(&mark),
                    &orphan_chain,
                )
                .is_err(),
                "child-cgroup reparented daemon must be refused"
            );
        }

        // Ancestor walk hitting DEPTH without pid 1 fails closed.
        let deep_chain: Vec<Proc> = (0..DEPTH)
            .map(|i| Proc {
                pid: u32::try_from(60_000 + i).expect("pid fits"),
                start: 1_500,
                comm: "bash".into(),
            })
            .collect();
        assert_eq!(deep_chain.len(), DEPTH);
        assert!(
            confirm_runner_at(
                &young,
                &cross_sid_same_cg,
                std::slice::from_ref(&mark),
                &deep_chain,
            )
            .is_err(),
            "depth-truncated ancestor walk must fail closed"
        );

        // A short walk that never reaches pid 1 is incomplete even when it
        // is shorter than DEPTH and the nearest parent is not init.
        let short_chain = vec![
            young.clone(),
            Proc {
                pid: 40_000,
                start: 1_500,
                comm: "bash".into(),
            },
            Proc {
                pid: 7_125,
                start: 80,
                comm: "foot".into(),
            },
        ];
        assert!(
            confirm_runner_at(
                &young,
                &cross_sid_same_cg,
                std::slice::from_ref(&mark),
                &short_chain,
            )
            .is_err(),
            "a walk that does not reach pid 1 must fail closed"
        );

        // `( setsid sh -c 'claude' & )`: sh is the direct child of init and
        // started at or after the mark.
        let wrapped_chain = vec![
            young.clone(),
            Proc {
                pid: 900,
                start: 1_500,
                comm: "sh".into(),
            },
            Proc {
                pid: 1,
                start: 1,
                comm: "systemd".into(),
            },
        ];
        let err = confirm_runner_at(
            &young,
            &cross_sid_same_cg,
            std::slice::from_ref(&mark),
            &wrapped_chain,
        )
        .expect_err("setsid wrapper under init must be refused");
        assert!(err.contains("shares a recorded tool call"), "{err}");

        // Nested `python3 -> sh -> claude`, all spawned with the tool call.
        // The direct child of init is python3, not an older terminal.
        let nested = vec![
            young.clone(),
            Proc {
                pid: 800,
                start: 1_800,
                comm: "sh".into(),
            },
            Proc {
                pid: 700,
                start: 1_600,
                comm: "python3".into(),
            },
            Proc {
                pid: 1,
                start: 1,
                comm: "systemd".into(),
            },
        ];
        let err = confirm_runner_at(
            &young,
            &cross_sid_same_cg,
            std::slice::from_ref(&mark),
            &nested,
        )
        .expect_err("nested wrapper under init must be refused");
        assert!(err.contains("shares a recorded tool call"), "{err}");

        // The opener itself (same runner pid and start) is always allowed.
        let opener = Proc {
            pid: 34_820,
            start: 900,
            comm: "claude".into(),
        };
        assert!(confirm_runner_at(&opener, &same_sid_here, &[mark], &normal_chain).is_ok());
    }

    /// A process younger than a recorded tool call, in that call's cgroup
    /// or session, is still the tool call. The runner that recorded the
    /// mark is not. A missing record is not a tool call; a corrupt one
    /// refuses everything.
    #[test]
    fn a_young_runner_in_a_recorded_tool_call_is_refused() {
        let _env_read = crate::test_env_read_lock();
        let _guard = crate::test_env_lock();
        let home = tempfile::tempdir().unwrap();
        // SAFETY: `test_env_lock` puts HOME back when it drops.
        unsafe { std::env::set_var("HOME", home.path()) };
        let opener = Proc {
            pid: 1,
            start: 1,
            comm: "claude".into(),
        };
        let young = Proc {
            pid: 999_999,
            start: u64::MAX,
            comm: "claude".into(),
        };
        let old = Proc {
            pid: 42,
            start: 0,
            comm: "claude".into(),
        };
        assert!(confirm_runner(&young).is_ok(), "no record yet");
        note_tool_call(&opener).unwrap();
        let why = confirm_runner(&young).unwrap_err();
        assert!(why.contains("tool call"), "{why}");
        assert!(confirm_runner(&opener).is_ok(), "the opener recorded it");
        assert!(confirm_runner(&old).is_ok(), "older than the record");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(crate::runtime_dir().join("tool-calls"), "nope\n").unwrap();
        let why = confirm_runner(&old).unwrap_err();
        assert!(why.contains("corrupt"), "{why}");
    }

    /// Random records, runners and ancestors: the cut record refuses the
    /// runners the whole one refuses, and no others.
    #[test]
    fn a_cut_tool_call_record_decides_as_the_whole_one() {
        let _env_read = crate::test_env_read_lock();
        let mut state = 1_u64;
        let mut roll = |sides: u32| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            u32::try_from(state >> 33).unwrap() % sides
        };
        let cgroups = [
            "0::/\n",
            "0::/user.slice\n",
            "0::/user.slice/a.scope\n",
            "0::/user.slice/b.scope\n",
        ];
        let (mut refused, mut shorter) = (0, 0);
        for _ in 0..5_000 {
            let text: String = (0..1 + roll(12))
                .map(|_| {
                    format!(
                        "1\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                        1 + roll(2),
                        roll(20),
                        10 + roll(2),
                        roll(2),
                        roll(8) / 7 * 20,
                        roll(2),
                        hex::encode(cgroups[roll(4) as usize])
                    )
                })
                .collect();
            let mut proc = |comm: &str| Proc {
                pid: 10 + roll(20),
                start: u64::from(roll(20)),
                comm: comm.into(),
            };
            let runner = proc("node");
            let mut chain = vec![runner.clone(), proc("bash"), proc("foot")];
            chain.truncate(1 + roll(3) as usize);
            if roll(4) > 0 {
                chain.push(Proc {
                    pid: 1,
                    start: 0,
                    comm: "systemd".into(),
                });
            }
            let here = Here {
                sid: 1 + roll(6),
                cgroup: cgroups[roll(4) as usize].into(),
            };
            let cut = first_calls(&text).unwrap();
            shorter += usize::from(cut.len() < text.len());
            let decide = |text: &str| {
                confirm_runner_at(&runner, &here, &parse_marks(text).unwrap(), &chain).is_err()
            };
            let whole = decide(&text);
            refused += usize::from(whole);
            assert_eq!(decide(&cut), whole, "{runner:?} {chain:?}\n{text}");
        }
        assert!((500..4_500).contains(&refused), "{refused} of 5000 refused");
        assert!(shorter > 500, "{shorter} of 5000 records were cut");
    }

    /// A call that differs from a recorded one only by a later start adds
    /// nothing. One with an earlier start, or of another runner, does.
    #[test]
    fn a_repeated_tool_call_adds_no_row() {
        let _env_read = crate::test_env_read_lock();
        let _guard = crate::test_env_lock();
        let home = tempfile::tempdir().unwrap();
        // SAFETY: `test_env_lock` puts HOME back when it drops.
        unsafe { std::env::set_var("HOME", home.path()) };
        let opener = |start| Proc {
            pid: 1,
            start,
            comm: "node".into(),
        };
        let rows = |dir: &Path| {
            std::fs::read_to_string(dir.join("tool-calls"))
                .unwrap()
                .lines()
                .count()
        };
        for (start, count) in [(1, 1), (1, 1), (2, 2), (1, 2)] {
            note_tool_call(&opener(start)).unwrap();
            for dir in record_dirs() {
                assert_eq!(rows(&dir), count, "{}", dir.display());
            }
        }

        let dir = home.path().join("other");
        let row = |at: u64| format!("1\t5\t{at}\t7\t3\t0\t0\t{}\n", hex::encode("0::/\n"));
        for (at, count) in [(20, 1), (30, 1), (10, 2), (15, 2)] {
            assert!(record_call(&dir, &row(at)));
            assert_eq!(rows(&dir), count, "after the call at {at}");
        }
    }

    /// A long record is cut by the next call. A corrupt one is not, so its
    /// readers keep refusing.
    #[test]
    fn a_long_tool_call_record_is_cut_unless_it_is_corrupt() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tool-calls");
        let row =
            |sid: u32, at: u64| format!("1\t{sid}\t{at}\t7\t3\t0\t0\t{}\n", hex::encode("0::/\n"));
        let long: String = (0..4_000).map(|at| row(5, 100 + at)).collect();
        assert!(long.len() as u64 > CALLS_CAP);
        crate::write_file(&path, &long).unwrap();
        assert!(record_call(dir.path(), &row(6, 9)));
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text, row(5, 100) + &row(6, 9));

        let corrupt = format!("{long}nope\n");
        crate::write_file(&path, &corrupt).unwrap();
        assert!(record_call(dir.path(), &row(6, 9)));
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text, corrupt + &row(6, 9));
        assert!(parse_marks(&text).is_err());
    }

    /// After a restart the numbers in an older row name other processes. Such
    /// a row refuses nobody and goes with the next cut, and a sentinel of
    /// another boot does not say that this one lost a record.
    #[test]
    fn a_record_of_another_boot_refuses_nobody() {
        let _env_read = crate::test_env_read_lock();
        let _guard = crate::test_env_lock();
        let home = tempfile::tempdir().unwrap();
        // SAFETY: `test_env_lock` puts HOME back when it drops.
        unsafe { std::env::set_var("HOME", home.path()) };
        let runner = Proc {
            pid: 999_999,
            start: 20,
            comm: "claude".into(),
        };
        let here = Here {
            sid: 5,
            cgroup: "0::/\n".into(),
        };
        let row = |cgroup: &str| format!("1\t5\t9\t7\t3\t0\t0\t{}\n", hex::encode(cgroup));
        let refused = |record: &str| {
            confirm_runner_at(&runner, &here, &parse_marks(record).unwrap(), &[]).is_err()
        };
        let this = row(&with_boot(&here.cgroup, boot()));
        let other = row(&with_boot(&here.cgroup, "0123456789ab"));
        assert!(refused(&this));
        assert!(refused(&row(&here.cgroup)), "it does not name its boot");
        assert!(!refused(&other));
        assert!(refused(&(other.clone() + &this)));
        assert_eq!(first_calls(&(other.clone() + &this)).unwrap(), this);

        for (sentinel, counts) in [("0123456789ab", false), (boot(), true), ("", true)] {
            for dir in record_dirs() {
                assert!(mkdir_private(&dir));
                crate::write_file(dir.join("tool-calls.broken"), sentinel).unwrap();
            }
            assert_eq!(tool_marks().is_err(), counts, "{sentinel:?}");
        }
        for dir in record_dirs() {
            crate::write_file(dir.join("tool-calls"), &other).unwrap();
        }
        assert!(tool_marks().unwrap().is_empty());
        note_tool_call(&Proc { pid: 1, ..runner }).unwrap();
        assert_eq!(tool_marks().unwrap().len(), record_dirs().len());
    }

    /// The hook writes the tool-call record under the `XDG_RUNTIME_DIR` it
    /// was given. A later `ljos` whose variable names another directory
    /// still has to see that record: the override must not look like a
    /// runtime that has recorded no tool call.
    #[test]
    fn a_tool_call_record_is_seen_when_xdg_runtime_dir_differs() {
        let _env_read = crate::test_env_read_lock();
        let home = tempfile::tempdir().unwrap();
        let writer = tempfile::tempdir().unwrap();
        let reader = tempfile::tempdir().unwrap();
        // SAFETY: geteuid has no arguments and only reads process identity.
        let uid = unsafe { libc::geteuid() };
        // A test that takes no lock makes its tempdir under whatever TMPDIR
        // is set, and may still be using it after this test ends. Only what
        // this test wrote is removed, and the directory itself only if empty.
        struct OwnTmp(std::path::PathBuf, u32);
        impl Drop for OwnTmp {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(self.0.join(format!("ljos-{}", self.1)));
                let _ = std::fs::remove_dir(&self.0);
            }
        }
        let tmp = OwnTmp(
            tempfile::Builder::new()
                .prefix("ljos-tmpdir-")
                .tempdir()
                .unwrap()
                .keep(),
            uid,
        );
        let tmpdir = tmp.0.clone();
        // Hold the env lock after all tempdirs so drop order restores env
        // before those directories are deleted.
        let _guard = crate::test_env_lock();
        let fallback = crate::runtime_fallback(&tmpdir, Some(home.path()), uid);
        // SAFETY: this test holds `test_env_lock`, which puts the variables
        // back when it drops. Nothing else on this thread reads them.
        unsafe {
            std::env::set_var("HOME", home.path());
            std::env::set_var("TMPDIR", &tmpdir);
            std::env::remove_var("XDG_RUNTIME_DIR");
        }
        let opener = Proc {
            pid: 1,
            start: 1,
            comm: "claude".into(),
        };
        let young = Proc {
            pid: 999_999,
            start: u64::MAX,
            comm: "claude".into(),
        };
        note_tool_call(&opener).unwrap();
        assert!(
            fallback.join("tool-calls").is_file(),
            "the hook did not write the record under its default runtime directory"
        );
        assert!(
            home.path().join(".cache/ljos/run/tool-calls").is_file(),
            "the hook did not keep a copy outside XDG_RUNTIME_DIR"
        );
        unsafe {
            std::env::set_var("XDG_RUNTIME_DIR", reader.path());
            std::env::set_var("HOME", writer.path().join("other-home"));
        }
        assert!(
            !reader.path().join("ljos/tool-calls").exists(),
            "the reader's runtime directory already held a record"
        );
        let why = confirm_runner(&young).unwrap_err();
        assert!(
            why.contains("tool call"),
            "a different XDG_RUNTIME_DIR hid the record: {why}"
        );
    }

    #[test]
    fn a_missing_tool_call_record_names_where_it_was_looked_up() {
        let _env_read = crate::test_env_read_lock();
        let _guard = crate::test_env_lock();
        let home = tempfile::tempdir().unwrap();
        let run = tempfile::tempdir().unwrap();
        unsafe {
            std::env::set_var("HOME", home.path());
            std::env::set_var("XDG_RUNTIME_DIR", run.path());
        }
        // A broken sentinel means a record should exist; with no records, the
        // error names every location that was checked.
        std::fs::create_dir_all(home.path().join(".cache/ljos/run")).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(home.path().join(".cache/ljos/run/tool-calls.broken"), "").unwrap();
        let why = match tool_marks() {
            Ok(_) => panic!("tool marks unexpectedly found"),
            Err(why) => why,
        };
        assert!(why.contains("looked in:"), "{why}");
        assert!(
            why.contains(&run.path().join("ljos/tool-calls").display().to_string()),
            "{why}"
        );
        assert!(
            why.contains(
                &home
                    .path()
                    .join(".cache/ljos/run/tool-calls")
                    .display()
                    .to_string()
            ),
            "{why}"
        );
    }

    #[test]
    fn a_tool_calls_variables_mark_a_runner_started_inside_one() {
        let _env_read = crate::test_env_read_lock();
        let env = |k: &str, v: &str| vec![(k.to_string(), v.to_string())];
        assert_eq!(tool_call_stamp(&env("CLAUDECODE", "1")), Some("CLAUDECODE"));
        assert_eq!(
            tool_call_stamp(&env("CURSOR_AGENT", "1")),
            Some("CURSOR_AGENT")
        );
        assert!(tool_call_stamp(&env("CURSOR_CONVERSATION_ID", "0199a1b2-c3d4")).is_some());
        assert_eq!(tool_call_stamp(&env("LJOS_SESSION_ID", "mine-0001")), None);
        assert_eq!(tool_call_stamp(&env("HOME", "/home/u")), None);
    }

    #[test]
    fn only_a_bare_hook_command_is_the_runners_hook_shell() {
        let _env_read = crate::test_env_read_lock();
        for cmd in [
            "ljos hook",
            "/home/u/.cargo/bin/ljos hook --runner codex",
            "ljos hook --event SessionStart",
            "\"${CLAUDE_PLUGIN_ROOT}/bin/ljos-plugin\" ljos hook",
            "\"${CURSOR_PLUGIN_ROOT}/bin/ljos-plugin\" ljos hook",
        ] {
            assert!(bare_hook_command(cmd), "{cmd}");
        }
        for cmd in [
            "ljos hook < plant.json",
            "cat plant.json | ljos hook",
            "ljos hook <<'EOF'\n{}\nEOF",
            "ljos status; ljos hook",
            "ljos hook $(cat p)",
            "python3 plant.py",
            "ljos remember a b c d",
            "ljos-plugin hook",
            "bash -c 'ljos hook'",
        ] {
            assert!(!bare_hook_command(cmd), "{cmd}");
        }
    }

    /// The test runner is no runner's program, so a hook it spawned is
    /// not the person's.
    #[test]
    fn a_hook_this_test_runs_has_no_runner() {
        let _env_read = crate::test_env_read_lock();
        let why = hook_runner().unwrap_err();
        assert!(why.contains("not a runner's own program"), "{why}");
    }

    #[test]
    fn each_runner_keeps_its_last_prompt_decision_for_doctor() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let link = |pid, comm: &str, runner: Option<&str>| OriginProc {
            pid,
            comm: comm.into(),
            exe: None,
            runner: runner.map(String::from),
        };
        let kept = PromptOrigin {
            at: 10_000,
            session: Some("s-1".into()),
            runner: Some("grok".into()),
            refused: None,
            chain: vec![link(5, "grok", Some("grok")), link(4, "sh", None)],
        };
        let refused = PromptOrigin {
            at: 20_000,
            session: None,
            runner: None,
            refused: Some("its parent, bash (pid 9), is not a runner's own program".into()),
            chain: vec![link(9, "bash", None), link(8, "codex", Some("codex"))],
        };
        write_prompt_origin(dir.path(), &kept).unwrap();
        write_prompt_origin(dir.path(), &refused).unwrap();
        let read = read_prompt_origins(dir.path());
        assert_eq!(
            read.iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>(),
            ["codex", "grok"]
        );
        assert_eq!(read[1].1, kept);
        let line = prompt_origin_line("grok", &kept, 13_000);
        assert!(
            line.contains("3s ago, was stored as the person's"),
            "{line}"
        );
        assert!(line.contains("grok 5 < sh 4"), "{line}");
        let line = prompt_origin_line("codex", &refused, 21_000);
        assert!(
            line.contains("not stored as the person's: its parent, bash"),
            "{line}"
        );
    }

    #[test]
    fn a_prompt_origin_label_names_the_parent_and_says_nothing_is_wrong() {
        let _env_read = crate::test_env_read_lock();
        let why = "its parent, timeout (pid 9), is not a runner's own program: a shell, an interpreter or ssh ran it, so a tool call may have";
        let line = prompt_origin_label(why);
        assert_eq!(
            line,
            "label prompt-origin: not stored as the person's words (parent process is `timeout`, not a known runner)"
        );
        assert!(!line.contains("runner's own program"), "{line}");
        let unread = prompt_origin_label(
            "the environment timeout (pid 9) was started with cannot be read, so a tool call's stamp would be hidden",
        );
        assert!(unread.starts_with("label prompt-origin:"), "{unread}");
        assert!(unread.contains("cannot be read"), "{unread}");
        let brief = prompt_not_person_label("a subagent's brief");
        assert_eq!(
            brief,
            "label prompt-origin: not stored as the person's words (this is a subagent brief)"
        );
    }

    fn named(pid: u32, comm: &str) -> Proc {
        Proc {
            pid,
            start: u64::from(pid) * 10,
            comm: comm.into(),
        }
    }

    #[test]
    fn this_process_has_live_ancestors_and_a_dead_pid_does_not_match() {
        let _env_read = crate::test_env_read_lock();
        let chain = ancestors();
        assert!(!chain.is_empty(), "the test runner is above this process");
        assert!(chain.iter().all(alive));
        let parent = &chain[0];
        assert!(token_alive(&token(parent)));
        let reused = Proc {
            start: parent.start + 1,
            ..parent.clone()
        };
        assert!(!alive(&reused));
        assert!(!token_alive(&format!(
            "other-boot:{}:{}",
            parent.pid, parent.start
        )));
    }

    #[test]
    fn a_reaped_child_is_not_alive() {
        let _env_read = crate::test_env_read_lock();
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let pid = child.id();
        let p = of(pid).unwrap();
        assert!(alive(&p));
        assert_eq!(above(pid).first().map(|q| q.pid), Some(std::process::id()));
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(!alive(&p));
    }

    #[test]
    fn a_child_is_read_with_the_environment_it_was_started_with() {
        let _env_read = crate::test_env_read_lock();
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .env("LJOS_PROC_TREE_PROBE", "started-with")
            .spawn()
            .unwrap();
        // Until the child has exec'd, its environment is the fork's.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let env = loop {
            let env = environ(child.id()).unwrap_or_default();
            if env.iter().any(|(k, _)| k == "LJOS_PROC_TREE_PROBE")
                || std::time::Instant::now() > deadline
            {
                break env;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(
            env.iter()
                .any(|(k, v)| k == "LJOS_PROC_TREE_PROBE" && v == "started-with"),
            "{env:?}"
        );
    }

    #[test]
    fn the_calling_shell_is_the_outermost_of_a_nested_run() {
        let _env_read = crate::test_env_read_lock();
        let harness = named(10, "claude");
        let chain = [
            named(3, "timeout"),
            named(4, "sh"),
            named(5, "bash"),
            harness.clone(),
        ];
        assert_eq!(calling_shell(&chain), Some(&chain[2]));
        let chain = [
            named(4, "sh"),
            named(6, "env"),
            named(5, "bash"),
            named(7, "node"),
            named(8, "bash"),
        ];
        assert_eq!(calling_shell(&chain), Some(&chain[2]));
        assert_eq!(calling_shell(&[harness.clone(), named(5, "bash")]), None);
        assert_eq!(calling_shell(&[named(3, "env"), harness.clone()]), None);
        assert_eq!(calling_shell(&[]), None);
        let launched = [named(3, "python3"), named(4, "sh"), named(5, "bash")];
        assert_eq!(calling_shell(&launched), None);
        assert_eq!(cast_shell(&launched, None), Some(&launched[2]));
        assert_eq!(cast_shell(&[harness, named(5, "bash")], None), None);
        assert_eq!(
            cast_shell(&[named(9, "cargo"), named(5, "bash")], None),
            None
        );
        assert_eq!(cast_shell(&[], None), None);
    }

    #[test]
    fn the_runner_is_above_the_shells_and_wrappers_it_started() {
        let _env_read = crate::test_env_read_lock();
        let chain = [
            named(4, "sh"),
            named(3, "timeout"),
            named(5, "bash"),
            named(10, "claude"),
            named(2, "tmux"),
        ];
        assert_eq!(runner(&chain).map(|p| p.pid), Some(10));
        assert_eq!(runner(&chain[3..]).map(|p| p.pid), Some(10));
        let shells = [named(4, "sh"), named(5, "bash")];
        assert_eq!(runner(&shells).map(|p| p.pid), Some(5));
        assert_eq!(runner(&[]), None);
    }

    #[test]
    fn a_session_above_the_hook_is_never_its_runner() {
        let _env_read = crate::test_env_read_lock();
        for session in ["tmux", "tmux: server", "gnome-terminal-", "systemd", "sshd"] {
            let chain = [named(4, "sh"), named(5, "bash"), named(2, session)];
            assert_eq!(runner(&chain).map(|p| p.pid), Some(5), "{session}");
            let chain = [named(4, "sh"), named(2, session), named(10, "claude")];
            assert_eq!(runner(&chain).map(|p| p.pid), Some(4), "{session}");
            assert_eq!(runner(&[named(2, session), named(10, "claude")]), None);
        }
        let chain = [named(4, "sh"), named(7, "git"), named(2, "kitty")];
        assert_eq!(runner(&chain).map(|p| p.pid), Some(7));
    }

    /// A process no kernel runs, so no `/proc` entry names it: pids stop
    /// below 2^22.
    fn fake(n: u32, comm: &str) -> Proc {
        named((1 << 22) + n, comm)
    }

    #[test]
    fn a_harness_outranks_a_runtime_that_only_started_the_hook() {
        let _env_read = crate::test_env_read_lock();
        let chain = [
            fake(1, "sh"),
            fake(2, "uv"),
            fake(3, "uv"),
            fake(4, "claude"),
        ];
        assert_eq!(runner(&chain), Some(&chain[3]));
        let chain = [fake(1, "sh"), fake(2, "node"), fake(3, "claude")];
        assert_eq!(runner(&chain), Some(&chain[2]));
        let chain = [
            fake(1, "sh"),
            fake(2, "npx"),
            fake(3, "bash"),
            fake(4, "cursor-agent"),
            fake(5, "tmux"),
        ];
        assert_eq!(runner(&chain), Some(&chain[3]));
        let chain = [
            fake(1, "sh"),
            fake(2, "uv"),
            fake(3, "codex"),
            fake(4, "agy"),
        ];
        assert_eq!(runner(&chain), Some(&chain[2]), "the nearest harness");
    }

    #[test]
    fn a_node_harness_with_no_known_harness_above_is_the_runner() {
        let _env_read = crate::test_env_read_lock();
        let chain = [
            fake(1, "sh"),
            fake(2, "node"),
            fake(3, "bash"),
            fake(4, "tmux"),
        ];
        assert_eq!(runner(&chain), Some(&chain[1]));
        assert_eq!(runner(&chain[..2]), Some(&chain[1]));
        // The walk stops at the session: a harness above it is not read.
        let chain = [
            fake(1, "sh"),
            fake(2, "node"),
            fake(3, "tmux"),
            fake(4, "claude"),
        ];
        assert_eq!(runner(&chain), Some(&chain[1]));
    }

    #[test]
    fn pid_1_is_the_runner_only_as_a_harness() {
        let _env_read = crate::test_env_read_lock();
        let chain = [fake(1, "sh"), fake(2, "uv"), named(1, "claude")];
        assert_eq!(runner(&chain), Some(&chain[2]), "a container's harness");
        let chain = [fake(1, "sh"), fake(2, "bash"), named(1, "tini")];
        assert_eq!(runner(&chain), Some(&chain[1]), "an init is no runner");
        let chain = [fake(1, "sh"), fake(2, "node"), named(1, "dumb-init")];
        assert_eq!(runner(&chain), Some(&chain[1]));
        assert_eq!(runner(&[named(1, "tini")]), None);
    }

    #[test]
    fn the_walk_reads_up_to_a_process_with_no_parent() {
        let _env_read = crate::test_env_read_lock();
        let chain = ancestors();
        let top = chain.last().expect("the test runner is above this process");
        let top = stat(top.pid).expect("the top process was just read");
        // A parent the kernel will not name ends the walk. macOS answers
        // that way for a process this user cannot inspect. pid 0 is the
        // same stop when the parent can be read.
        let hidden_parent = top.ppid != 0 && stat(top.ppid).is_none();
        assert!(
            chain.len() == DEPTH || top.ppid == 0 || hidden_parent,
            "{chain:?}"
        );
    }
}
