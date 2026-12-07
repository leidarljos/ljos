//! When the server stops. The end of stdin is held back from rmcp until
//! the tool calls already read have answered: rmcp waits five seconds for
//! a handler after the input ends and then drops its answer, and a pack
//! write may take as long as it was configured to. The death of the client
//! ends the input the same way. A shell or a launcher that only started
//! the server is not the client: the nearest ancestor that is not one of
//! those is, recorded by pid and start time so a reused pid is not taken
//! for it. Stdin EOF is observed by the reader, not by polling the fd
//! from here: tokio takes the bytes on its own thread, and a hangup seen
//! on the bare fd can arrive before those bytes have been parsed.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::task::Waker;
use std::time::Duration;

use rmcp::model::RequestId;

/// How long the end of input waits for calls in flight. A pack request,
/// a listing, the guard and a durable row lock each have their own limit;
/// the drain is the longest of those plus a few seconds, so a call that
/// was allowed to run is allowed to answer.
pub fn settle_window() -> Duration {
    ljos_cli::longest_call_timeout() + Duration::from_secs(5)
}

static IN_FLIGHT: Mutex<Vec<RequestId>> = Mutex::new(Vec::new());
static READER: Mutex<Option<Waker>> = Mutex::new(None);
static CLOSING: AtomicBool = AtomicBool::new(false);
#[cfg(any(test, target_os = "linux"))]
static PRCTL_LOGGED: AtomicBool = AtomicBool::new(false);
/// Unix seconds of the last client request, or zero before the watch starts.
static LAST_REQUEST: AtomicU64 = AtomicU64::new(0);

/// End the input as if stdin had closed.
fn close() {
    CLOSING.store(true, Ordering::Release);
    wake_reader();
}

/// The input was ended by [`close`].
pub fn closing() -> bool {
    CLOSING.load(Ordering::Acquire)
}

/// A process recorded at start: the pid and the start time beside it.
#[derive(Clone, Copy)]
struct Watched {
    pid: u32,
    start: u64,
}

/// Names that only launch the server and are not the client. `node` is
/// here only when it is running npx; a node that is the editor is not.
/// A shell runs its last command in its own process, so `sh -c 'ljos-mcp &
/// sleep 600'` leaves `sleep` where the shell was; `sleep` speaks no MCP.
const LAUNCHERS: &[&str] = &[
    "sh", "bash", "zsh", "fish", "dash", "env", "npx", "uvx", "timeout", "nohup", "setsid",
    "script", "sleep",
];

/// Whether `name` is one of [`LAUNCHERS`], comparing the file name.
fn launcher_name(name: &str) -> bool {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    LAUNCHERS.contains(&base)
}

/// `sudo -n`: non-interactive sudo, which waits in front of the client.
fn sudo_n(argv: &[String]) -> bool {
    argv.iter().any(|arg| {
        arg == "-n" || (arg.starts_with('-') && !arg.starts_with("--") && arg.contains('n'))
    })
}

/// Whether this process is a shell or a wrapper the client started us
/// through, rather than the client.
fn is_launcher(comm: &str, argv: &[String]) -> bool {
    let argv0 = argv.first().map(String::as_str).unwrap_or("");
    let sudo = comm == "sudo" || argv0.rsplit(['/', '\\']).next() == Some("sudo");
    if sudo {
        return sudo_n(argv);
    }
    if launcher_name(comm) || launcher_name(argv0) {
        return true;
    }
    let node = comm == "node"
        || comm == "nodejs"
        || argv0
            .rsplit(['/', '\\'])
            .next()
            .is_some_and(|b| b == "node" || b == "nodejs");
    node && argv.iter().any(|arg| {
        let base = arg.rsplit(['/', '\\']).next().unwrap_or(arg);
        base == "npx" || base.starts_with("npx-")
    })
}

/// Arguments of `pid`, not including the empty terminator.
#[cfg(target_os = "linux")]
fn argv_of(pid: u32) -> Vec<String> {
    std::fs::read(format!("/proc/{pid}/cmdline"))
        .unwrap_or_default()
        .split(|b| *b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect()
}

/// The nearest ancestor that is not a shell or a wrapper, recorded with
/// the start time `/proc` reports. Init is not a client. `None` when
/// every ancestor up to init is a launcher, or `/proc` cannot be read.
#[cfg(target_os = "linux")]
fn client_ancestor() -> Option<Watched> {
    ljos_cli::proc_tree::ancestors()
        .into_iter()
        .find_map(|proc| {
            (proc.pid > 1 && !is_launcher(&proc.comm, &argv_of(proc.pid))).then_some(Watched {
                pid: proc.pid,
                start: proc.start,
            })
        })
}

/// Child pids of `parent`. Linux reads `/proc`. macOS asks
/// `proc_listchildpids`. Anywhere else there is no list.
#[cfg(all(test, target_os = "linux"))]
fn child_pids(parent: u32) -> Vec<u32> {
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return found;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Ok(pid) = name.to_string_lossy().parse::<u32>() else {
            continue;
        };
        let Ok(stat) = std::fs::read_to_string(entry.path().join("stat")) else {
            continue;
        };
        let Some(end) = stat.rfind(')') else {
            continue;
        };
        let mut fields = stat[end + 1..].split_whitespace();
        let _state = fields.next();
        if fields.next().and_then(|ppid| ppid.parse::<u32>().ok()) == Some(parent) {
            found.push(pid);
        }
    }
    found
}

#[cfg(all(test, target_os = "macos"))]
fn child_pids(parent: u32) -> Vec<u32> {
    let Ok(ppid) = libc::pid_t::try_from(parent) else {
        return Vec::new();
    };
    if ppid <= 0 {
        return Vec::new();
    }
    // SAFETY: a null buffer asks only for the count. The second call writes
    // that many pid_t values into `buf`.
    unsafe {
        let count = libc::proc_listchildpids(ppid, std::ptr::null_mut(), 0);
        if count <= 0 {
            return Vec::new();
        }
        let mut buf = vec![0 as libc::pid_t; count as usize];
        let bytes = count * libc::c_int::try_from(std::mem::size_of::<libc::pid_t>()).unwrap_or(0);
        let wrote = libc::proc_listchildpids(ppid, buf.as_mut_ptr().cast(), bytes);
        if wrote <= 0 {
            return Vec::new();
        }
        buf.truncate(wrote as usize);
        buf.into_iter()
            .filter_map(|pid| u32::try_from(pid).ok())
            .filter(|pid| *pid > 0)
            .collect()
    }
}

#[cfg(all(test, not(any(target_os = "linux", target_os = "macos"))))]
fn child_pids(_parent: u32) -> Vec<u32> {
    Vec::new()
}

/// Whether `watched` is still that same process.
#[cfg(target_os = "linux")]
fn still_there(watched: &Watched) -> bool {
    ljos_cli::proc_tree::alive(&ljos_cli::proc_tree::Proc {
        pid: watched.pid,
        start: watched.start,
        comm: String::new(),
    })
}

#[cfg(target_os = "macos")]
struct Info {
    ppid: u32,
    start: u64,
    comm: String,
}

#[cfg(target_os = "macos")]
fn inspect(pid: u32) -> Option<Info> {
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = libc::c_int::try_from(std::mem::size_of::<libc::proc_bsdinfo>()).ok()?;
    // SAFETY: the buffer is a zeroed proc_bsdinfo of the size passed.
    let n = unsafe {
        libc::proc_pidinfo(
            libc::c_int::try_from(pid).ok()?,
            libc::PROC_PIDTBSDINFO,
            0,
            std::ptr::addr_of_mut!(info).cast(),
            size,
        )
    };
    if n != size {
        return None;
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
    Some(Info {
        ppid: info.pbi_ppid,
        start,
        comm: String::from_utf8_lossy(&comm).into_owned(),
    })
}

#[cfg(target_os = "macos")]
fn argv_of(pid: u32) -> Vec<String> {
    let mut mib = [
        libc::CTL_KERN,
        libc::KERN_PROCARGS2,
        libc::c_int::try_from(pid).unwrap_or(0),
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
        return Vec::new();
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
        return Vec::new();
    }
    buf.truncate(size);
    let Some(argc) = buf
        .get(..4)
        .and_then(|b| b.try_into().ok())
        .map(i32::from_ne_bytes)
        .and_then(|n| usize::try_from(n).ok())
    else {
        return Vec::new();
    };
    buf[4..]
        .split(|b| *b == 0)
        .skip(1)
        .skip_while(|w| w.is_empty())
        .take(argc)
        .map(|w| String::from_utf8_lossy(w).into_owned())
        .collect()
}

#[cfg(target_os = "macos")]
fn client_ancestor() -> Option<Watched> {
    // SAFETY: getppid has no preconditions.
    let mut pid = unsafe { libc::getppid() } as u32;
    for _ in 0..32 {
        if pid <= 1 {
            return None;
        }
        let info = inspect(pid)?;
        if !is_launcher(&info.comm, &argv_of(pid)) {
            return Some(Watched {
                pid,
                start: info.start,
            });
        }
        if info.ppid == pid {
            return None;
        }
        pid = info.ppid;
    }
    None
}

#[cfg(target_os = "macos")]
fn still_there(watched: &Watched) -> bool {
    inspect(watched.pid).is_some_and(|info| info.start == watched.start)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn client_ancestor() -> Option<Watched> {
    None
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn still_there(_watched: &Watched) -> bool {
    true
}

/// Report one failed `PR_SET_PDEATHSIG`. Later failures stay quiet.
#[cfg(any(test, target_os = "linux"))]
fn note_prctl(rc: i32) {
    if rc == 0 || PRCTL_LOGGED.swap(true, Ordering::Relaxed) {
        return;
    }
    ljos_cli::say!(
        "ljos-mcp: PR_SET_PDEATHSIG failed ({}); watching the client by its pid",
        std::io::Error::last_os_error()
    );
}

/// Arm the parent-death signal so a parent thread that exits is noticed,
/// and say so once if the kernel refuses. The signal is not the decision:
/// the watched ancestor is. `SIGHUP` is swallowed, because its default
/// action would kill the process before that ancestor can be checked.
#[cfg(target_os = "linux")]
fn arm_pdeathsig() {
    if let Ok(mut hangup) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::hangup()) {
        tokio::spawn(async move { while hangup.recv().await.is_some() {} });
    }
    // SAFETY: PR_SET_PDEATHSIG takes a signal number and no pointers.
    let rc = unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGHUP) };
    note_prctl(rc);
}

/// Kernel-driven process exit watch (`kqueue` on macOS, `pidfd_open`+`poll` on Linux),
/// falling back to timed polling when unavailable.
enum ProcWatch {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    Armed(libc::c_int),
    /// The process was already gone when the watch was armed.
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    Exited,
    Idle,
}

impl Drop for ProcWatch {
    fn drop(&mut self) {
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        if let Self::Armed(fd) = self {
            // SAFETY: the fd was opened by kqueue or pidfd_open and is still open.
            unsafe { libc::close(*fd) };
        }
    }
}

#[cfg(target_os = "linux")]
fn open_watch(watched: &Watched) -> ProcWatch {
    let Ok(pid) = libc::pid_t::try_from(watched.pid) else {
        return ProcWatch::Idle;
    };
    // SAFETY: pidfd_open takes a pid_t and flags=0, returning a new fd or -1.
    #[expect(
        clippy::disallowed_methods,
        reason = "pidfd_open watches the parent process exit without touching files or spawning programs"
    )]
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0 as libc::c_uint) };
    if fd < 0 {
        let gone = std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH);
        return if gone {
            ProcWatch::Exited
        } else {
            ProcWatch::Idle
        };
    }
    let fd = fd as libc::c_int;
    // Verify start time AFTER opening the pidfd to close any PID-reuse window.
    if !still_there(watched) {
        // SAFETY: fd was just returned by pidfd_open.
        unsafe { libc::close(fd) };
        return ProcWatch::Exited;
    }
    ProcWatch::Armed(fd)
}

#[cfg(target_os = "macos")]
fn open_watch(watched: &Watched) -> ProcWatch {
    let pid = watched.pid;
    // SAFETY: kqueue takes no arguments. kevent gets one change owned by
    // this frame and no event buffer: nevents 0 registers and returns.
    unsafe {
        let queue = libc::kqueue();
        if queue < 0 {
            return ProcWatch::Idle;
        }
        let mut change: libc::kevent = std::mem::zeroed();
        change.ident = pid as libc::uintptr_t;
        change.filter = libc::EVFILT_PROC;
        change.flags = libc::EV_ADD | libc::EV_ONESHOT;
        change.fflags = libc::NOTE_EXIT;
        let n = libc::kevent(queue, &change, 1, std::ptr::null_mut(), 0, std::ptr::null());
        if n < 0 {
            let gone = std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH);
            libc::close(queue);
            return if gone {
                ProcWatch::Exited
            } else {
                ProcWatch::Idle
            };
        }
        ProcWatch::Armed(queue)
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn open_watch(_watched: &Watched) -> ProcWatch {
    ProcWatch::Idle
}

/// Block until the watched process exits or the tick window elapses.
/// On Linux with pidfd_open this sleeps with zero `/proc` polling and wakes
/// immediately on process exit.
#[cfg(target_os = "linux")]
fn tick(watch: &ProcWatch) -> bool {
    let ProcWatch::Armed(fd) = watch else {
        if matches!(watch, ProcWatch::Exited) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(200));
        return false;
    };
    let mut pfd = libc::pollfd {
        fd: *fd,
        events: libc::POLLIN,
        revents: 0,
    };
    loop {
        // SAFETY: pfd is a valid single-element pollfd owned by this frame.
        let rc = unsafe { libc::poll(&mut pfd, 1, 5_000) };
        if rc < 0 {
            let errno = std::io::Error::last_os_error().raw_os_error();
            if errno == Some(libc::EINTR) {
                continue;
            }
            return false;
        }
        if rc == 0 {
            return false;
        }
        return (pfd.revents & (libc::POLLIN | libc::POLLHUP | libc::POLLERR)) != 0;
    }
}

/// Block up to 200 ms. `true` when the armed queue sees the process exit.
#[cfg(target_os = "macos")]
fn tick(watch: &ProcWatch) -> bool {
    let ProcWatch::Armed(queue) = watch else {
        if matches!(watch, ProcWatch::Exited) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(200));
        return false;
    };
    // SAFETY: queue is an open kqueue. The event and the timeout are owned
    // by this frame. A null changelist waits for an event already armed.
    unsafe {
        let mut event: libc::kevent = std::mem::zeroed();
        let timeout = libc::timespec {
            tv_sec: 0,
            tv_nsec: 200_000_000,
        };
        loop {
            let n = libc::kevent(*queue, std::ptr::null(), 0, &mut event, 1, &timeout);
            let errno = std::io::Error::last_os_error().raw_os_error();
            if n < 0 && errno == Some(libc::EINTR) {
                continue;
            }
            if n < 0 {
                return errno == Some(libc::ESRCH);
            }
            if n == 0 {
                return false;
            }
            if event.flags & libc::EV_ERROR != 0 {
                return event.data == libc::ESRCH as libc::intptr_t;
            }
            return event.fflags & libc::NOTE_EXIT != 0;
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn tick(_watch: &ProcWatch) -> bool {
    std::thread::sleep(Duration::from_millis(200));
    false
}

/// Note one client request, so an orphan is measured from the last one.
pub fn note_request() {
    LAST_REQUEST.store(ljos_cli::bookkeep::now_secs(), Ordering::Relaxed);
}

fn note_request_if_unset() {
    let now = ljos_cli::bookkeep::now_secs();
    let _ = LAST_REQUEST.compare_exchange(0, now, Ordering::Relaxed, Ordering::Relaxed);
}

/// The quiet window has passed and no editor is still above this process.
/// The editor walk reads the filesystem, so a chain that still holds one
/// is not walked again for half a minute.
fn orphaned(limit: Option<Duration>, looked: &mut std::time::Instant, held: &mut bool) -> bool {
    let Some(limit) = limit else {
        return false;
    };
    let last = LAST_REQUEST.load(Ordering::Relaxed);
    if !ljos_cli::bookkeep::idle_due(ljos_cli::bookkeep::now_secs(), last, limit) {
        return false;
    }
    if *held && looked.elapsed() < Duration::from_secs(30) {
        return false;
    }
    *looked = std::time::Instant::now();
    *held = ljos_cli::proc_tree::editor_above();
    !*held
}

fn watch(client: Option<Watched>, orphan: Option<Duration>) {
    note_request_if_unset();
    let proc_watch = client.as_ref().map(open_watch).unwrap_or(ProcWatch::Idle);
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    let kernel_watched = matches!(proc_watch, ProcWatch::Armed(_));
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let kernel_watched = false;
    let mut looked = std::time::Instant::now()
        .checked_sub(Duration::from_secs(60))
        .unwrap_or_else(std::time::Instant::now);
    let mut held = false;
    loop {
        if !kernel_watched {
            let client_here = client.as_ref().is_some_and(still_there);
            let gone = client.is_some() && !client_here;
            if gone || (!client_here && orphaned(orphan, &mut looked, &mut held)) {
                close();
                return;
            }
        }
        if tick(&proc_watch) {
            close();
            return;
        }
    }
}

/// End the input when the client exits.
///
/// The client is the nearest ancestor that is not a shell or a wrapper
/// (`sh`, `npx`, `uvx`, `sudo -n`, and the rest of that list). Its pid
/// and start time are taken once, here. On Linux the parent-death signal
/// is armed as a hint and its failure is logged once; the decision is the
/// recorded ancestor, because a launcher can outlive the client. On macOS
/// the same ancestor is watched with `kqueue` `NOTE_EXIT`. Stdin EOF is
/// the reader's zero-length read, so a request already in the pipe is
/// parsed before the input ends.
pub fn watch_parent() {
    #[cfg(target_os = "linux")]
    arm_pdeathsig();
    let client = client_ancestor();
    // Read once. An idle server must not reopen `ljos.toml` on every tick.
    let orphan = ljos_cli::idle_drop::orphan_after();
    let _ = std::thread::Builder::new()
        .name("ljos-mcp-client".into())
        .stack_size(64 * 1024)
        .spawn(move || watch(client, orphan));
}

fn in_flight() -> std::sync::MutexGuard<'static, Vec<RequestId>> {
    IN_FLIGHT.lock().unwrap_or_else(|err| err.into_inner())
}

/// A tool call's line was read. rmcp starts the handler on a task of its
/// own, which may run after the reader has already seen the end of input,
/// so the call counts from here rather than from the handler.
pub fn call_read(id: &RequestId) {
    let mut calls = in_flight();
    if !calls.contains(id) {
        calls.push(id.clone());
    }
}

/// Remove a cancelled tool call from the in-flight set and wake the stdin
/// reader if no calls remain.
pub fn call_cancelled(id: &RequestId) {
    let mut calls = in_flight();
    if let Some(pos) = calls.iter().position(|queued| queued == id) {
        calls.swap_remove(pos);
    }
    let settled = calls.is_empty();
    drop(calls);
    if settled {
        wake_reader();
    }
}

/// One tool call between the line being read and its answer being built.
pub struct InFlight(RequestId);

impl Drop for InFlight {
    fn drop(&mut self) {
        let mut calls = in_flight();
        if let Some(pos) = calls.iter().position(|id| *id == self.0) {
            calls.swap_remove(pos);
        }
        let settled = calls.is_empty();
        drop(calls);
        if settled {
            wake_reader();
        }
    }
}

/// Hold for the length of one tool call.
#[must_use]
pub fn call_in_flight(id: &RequestId) -> InFlight {
    call_read(id);
    InFlight(id.clone())
}

/// No tool call is read and unanswered.
pub fn settled() -> bool {
    in_flight().is_empty()
}

#[cfg(test)]
pub fn forget_calls() {
    in_flight().clear();
}

/// Wake `waker` when the last call in flight ends.
pub fn park_reader(waker: &Waker) {
    let mut slot = READER.lock().unwrap_or_else(|err| err.into_inner());
    match slot.as_ref() {
        Some(held) if held.will_wake(waker) => {}
        _ => *slot = Some(waker.clone()),
    }
}

fn wake_reader() {
    let waker = READER.lock().unwrap_or_else(|err| err.into_inner()).take();
    if let Some(waker) = waker {
        waker.wake();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shell_and_npx_are_launchers_and_an_editor_is_not() {
        let _process = crate::process_lock();
        assert!(is_launcher(
            "bash",
            &["bash".into(), "-lc".into(), "ljos-mcp".into()]
        ));
        assert!(is_launcher(
            "sh",
            &["/bin/sh".into(), "-c".into(), "ljos-mcp".into()]
        ));
        assert!(is_launcher("npx", &["npx".into(), "ljos-mcp".into()]));
        assert!(is_launcher("uvx", &["uvx".into(), "ljos-mcp".into()]));
        assert!(is_launcher(
            "node",
            &[
                "node".into(),
                "/usr/lib/node_modules/npm/bin/npx-cli.js".into()
            ]
        ));
        assert!(!is_launcher("node", &["node".into(), "server.js".into()]));
        assert!(is_launcher(
            "sudo",
            &["sudo".into(), "-n".into(), "ljos-mcp".into()]
        ));
        assert!(!is_launcher("sudo", &["sudo".into(), "ljos-mcp".into()]));
        assert!(!is_launcher("cursor", &["cursor".into()]));
        assert!(!is_launcher(
            "python3",
            &["python3".into(), "launch.py".into()]
        ));
    }

    #[test]
    fn the_drain_outlasts_a_raised_pack_timeout() {
        let _process = crate::process_lock();
        let previous = std::env::var("PACKSET_TIMEOUT_MS").ok();
        std::env::set_var("PACKSET_TIMEOUT_MS", "45000");
        let window = settle_window();
        match previous {
            Some(value) => std::env::set_var("PACKSET_TIMEOUT_MS", value),
            None => std::env::remove_var("PACKSET_TIMEOUT_MS"),
        }
        assert!(
            window >= Duration::from_secs(50),
            "drain {window:?} is shorter than a 45 s pack call plus margin"
        );
    }

    /// Stay alive when a child test process selects only this test.
    #[test]
    fn child_pid_process_helper() {
        let _process = crate::process_lock();
        if std::env::var_os("LJOS_CHILD_PID_TEST").is_some() {
            std::thread::sleep(Duration::from_secs(30));
        }
    }

    /// Use this test binary by path because parallel tests can change `PATH`.
    #[test]
    fn child_pids_names_a_live_child() {
        let _process = crate::process_lock();
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "lifetime::tests::child_pid_process_helper"])
            .env("LJOS_CHILD_PID_TEST", "1")
            .spawn()
            .unwrap();
        let pid = child.id();
        let kids = child_pids(std::process::id());
        child.kill().unwrap();
        let _ = child.wait();
        assert!(kids.contains(&pid), "child {pid} missing from {kids:?}");
    }

    #[test]
    fn a_failed_prctl_is_reported_once() {
        let _process = crate::process_lock();
        note_prctl(-1);
        note_prctl(-1);
        assert!(PRCTL_LOGGED.load(Ordering::Relaxed));
    }
}
