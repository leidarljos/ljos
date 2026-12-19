//! `LJOS_HOOK_TRACE=FILE`: a hook appends its payload, stdout and stderr
//! to `FILE`, so what a runner sent a hook and what it got back can be
//! read without editing the runner's hook file.
//!
//! The hook keeps its pid, so the runner is still its parent when the
//! prompt hook judges who spawned it. A forked copy holds the runner's
//! stdout and stderr and copies what the hook writes to both the runner
//! and the file.

use std::io::{Read as _, Write as _};
use std::os::fd::IntoRawFd as _;
use std::os::unix::fs::{MetadataExt as _, OpenOptionsExt as _};
use std::sync::atomic::{AtomicI32, Ordering};

/// The copy's pid, for the exit handler that waits for it.
static COPY: AtomicI32 = AtomicI32::new(0);

/// `ljos hook` modes that read no payload, or one of their own.
const UNTRACED: &[&str] = &[
    "-h",
    "--help",
    "--git-hook",
    "--text",
    "--drain",
    "--apply-book",
    "--finish-session",
    "--brief-once",
    "--judge-worker",
    "--git-commit",
];

/// Whether `args`, the words after the program, run a hook on a payload.
fn traced(args: &[String]) -> bool {
    args.first().is_some_and(|a| a == "hook")
        && !args.iter().any(|a| {
            UNTRACED
                .iter()
                .any(|flag| a == flag || a.strip_prefix(flag).is_some_and(|r| r.starts_with('=')))
        })
}

/// Start tracing this process when it is `ljos hook` and
/// `LJOS_HOOK_TRACE` names a file. Call before anything reads stdin or
/// writes output, while the process has one thread.
pub fn start() {
    let Some(path) = std::env::var_os("LJOS_HOOK_TRACE").filter(|p| !p.is_empty()) else {
        return;
    };
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !traced(&args) {
        return;
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "appends to the trace file the person named; it is never executed"
    )]
    let Ok(mut file) = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&path)
    else {
        return;
    };
    // The file holds prompts. One another user can read, or one this user
    // does not own, is not written to.
    let Ok(meta) = file.metadata() else {
        return;
    };
    // SAFETY: getuid has no preconditions.
    if meta.mode() & 0o077 != 0 || meta.uid() != unsafe { libc::getuid() } {
        return;
    }
    let mut payload = Vec::new();
    if std::io::stdin().read_to_end(&mut payload).is_err() {
        return;
    }
    let event = std::env::var("GROK_HOOK_EVENT").unwrap_or_default();
    let header = format!(
        "=== {} pid {} ppid {} {}{}\n--- payload {}\n",
        crate::subagent::now_ms(),
        std::process::id(),
        std::os::unix::process::parent_id(),
        args.join(" "),
        if event.is_empty() {
            String::new()
        } else {
            format!(" (runner event {event})")
        },
        std::process::id(),
    );
    let mut record = header.into_bytes();
    record.extend_from_slice(&payload);
    record.push(b'\n');
    let _ = file.write_all(&record);
    crate::hookd::keep_stdin(payload);
    tee_output(file.into_raw_fd());
}

/// Point this process's stdout and stderr at pipes a forked copy reads,
/// writes on to the runner, and appends to `file`.
fn tee_output(file: libc::c_int) {
    let mut out = [0; 2];
    let mut err = [0; 2];
    // SAFETY: each array has room for the two descriptors pipe fills.
    if unsafe { libc::pipe(out.as_mut_ptr()) } != 0 {
        close_all(&[file]);
        return;
    }
    // SAFETY: as above.
    if unsafe { libc::pipe(err.as_mut_ptr()) } != 0 {
        close_all(&[file, out[0], out[1]]);
        return;
    }
    let hook = std::process::id();
    let headers = [
        format!("--- stdout {hook}\n").into_bytes(),
        format!("--- stderr {hook}\n").into_bytes(),
        format!("\n=== end {hook}\n").into_bytes(),
    ];
    let limit = crate::open_file_scan_limit(0);
    // SAFETY: the process has one thread here; the child's calls include
    // `poll`, `read`, `write`, `close`, `_exit` and `close_inherited_files`.
    // `close_inherited_files` uses async-signal-safe calls and no allocation.
    let pid = unsafe { libc::fork() };
    if pid < 0 {
        close_all(&[file, out[0], out[1], err[0], err[1]]);
        return;
    }
    if pid == 0 {
        close_all(&[out[1], err[1]]);
        // `file` is the log this copy writes. The pipe read ends are not
        // regular files, so they stay. Descriptors 0, 1 and 2 stay too.
        // SAFETY: async-signal-safe calls and no allocation, after `fork`.
        unsafe { crate::close_inherited_files(file, -1, limit) };
        copy_streams([out[0], err[0]], [1, 2], file, &headers);
        // SAFETY: _exit ends the copy without this process's destructors.
        unsafe { libc::_exit(0) };
    }
    // SAFETY: both write ends are open; dup2 replaces fds 1 and 2.
    unsafe {
        libc::dup2(out[1], 1);
        libc::dup2(err[1], 2);
    }
    close_all(&[file, out[0], out[1], err[0], err[1]]);
    COPY.store(pid, Ordering::Relaxed);
    // SAFETY: wait_for_copy is an extern "C" fn that lives for the process.
    unsafe { libc::atexit(wait_for_copy) };
}

/// At exit, after std has flushed stdout: close this process's ends of
/// the pipes and wait until the copy has handed everything to the runner,
/// so a runner that reads output when the hook exits sees all of it. A
/// descendant still holding the pipes keeps the copy open, so the wait
/// ends after [`COPY_WAIT`].
extern "C" fn wait_for_copy() {
    let pid = COPY.swap(0, Ordering::Relaxed);
    if pid <= 0 {
        return;
    }
    close_all(&[1, 2]);
    let deadline = std::time::Instant::now() + COPY_WAIT;
    let mut status = 0;
    while std::time::Instant::now() < deadline {
        // SAFETY: pid is the copy this process forked; status is writable.
        match unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG) } {
            0 => std::thread::sleep(std::time::Duration::from_millis(10)),
            -1 if std::io::Error::last_os_error().raw_os_error() == Some(libc::EINTR) => {}
            _ => return,
        }
    }
}

/// How long the hook waits at exit for its copy.
const COPY_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

fn close_all(fds: &[libc::c_int]) {
    for &fd in fds {
        // SAFETY: each fd is one this module opened and still owns.
        unsafe { libc::close(fd) };
    }
}

/// Copy each of `from`, the hook's stdout and stderr, to the same place
/// in `to` until both close, appending each chunk to `file` under its
/// header in `headers`, and the last header at the end.
fn copy_streams(
    from: [libc::c_int; 2],
    to: [libc::c_int; 2],
    file: libc::c_int,
    headers: &[Vec<u8>; 3],
) {
    let mut fds = [
        libc::pollfd {
            fd: from[0],
            events: libc::POLLIN,
            revents: 0,
        },
        libc::pollfd {
            fd: from[1],
            events: libc::POLLIN,
            revents: 0,
        },
    ];
    let mut open = fds.len();
    let mut buf = [0u8; 8192];
    while open > 0 {
        // SAFETY: fds is a writable array of two pollfd entries.
        if unsafe { libc::poll(fds.as_mut_ptr(), 2, -1) } < 0 {
            if std::io::Error::last_os_error().raw_os_error() == Some(libc::EINTR) {
                continue;
            }
            break;
        }
        for (i, p) in fds.iter_mut().enumerate() {
            if p.fd < 0 || p.revents == 0 {
                continue;
            }
            // SAFETY: p.fd is open for reading and buf is writable.
            let n = unsafe { libc::read(p.fd, buf.as_mut_ptr().cast(), buf.len()) };
            let Ok(n) = usize::try_from(n) else {
                if std::io::Error::last_os_error().raw_os_error() != Some(libc::EINTR) {
                    p.fd = -1;
                    open -= 1;
                }
                continue;
            };
            if n == 0 {
                p.fd = -1;
                open -= 1;
                continue;
            }
            let chunk = &buf[..n];
            write_all(to[i], chunk);
            // Header and chunk in one write, so hooks sharing the file do
            // not split them.
            let mut labelled = Vec::with_capacity(headers[i].len() + n + 1);
            labelled.extend_from_slice(&headers[i]);
            labelled.extend_from_slice(chunk);
            if !chunk.ends_with(b"\n") {
                labelled.push(b'\n');
            }
            write_all(file, &labelled);
        }
    }
    write_all(file, &headers[2]);
}

fn write_all(fd: libc::c_int, mut bytes: &[u8]) {
    while !bytes.is_empty() {
        // SAFETY: bytes is readable for its whole length.
        #[expect(
            clippy::disallowed_methods,
            reason = "the trace copy forwards the hook's own bytes unchanged"
        )]
        let n = unsafe { libc::write(fd, bytes.as_ptr().cast(), bytes.len()) };
        match usize::try_from(n) {
            Ok(0) => return,
            Ok(n) => bytes = &bytes[n..],
            Err(_) if std::io::Error::last_os_error().raw_os_error() == Some(libc::EINTR) => {}
            Err(_) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::io::AsRawFd as _;
    use std::sync::atomic::Ordering;

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn only_a_hook_on_a_payload_is_traced() {
        let _env_read = crate::test_env_read_lock();
        assert!(traced(&words("hook")));
        assert!(traced(&words("hook --event PreToolUse --runner grok")));
        assert!(traced(&words("hook --prompt")));
        assert!(!traced(&words("hook --text")));
        assert!(!traced(&words("hook --apply-book=x")));
        assert!(!traced(&words("hookd")));
        assert!(!traced(&words("hook --help")));
        assert!(!traced(&words("hook -h")));
        assert!(!traced(&words("hook --git-hook=post-commit")));
        assert!(!traced(&words("note ljos-1 hook")));
        assert!(!traced(&[]));
    }

    #[test]
    fn the_copy_reaches_the_runner_and_the_file_under_headers() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let trace = dir.path().join("trace");
        let mut out = [0; 2];
        let mut err = [0; 2];
        // SAFETY: each array has room for two descriptors.
        assert_eq!(unsafe { libc::pipe(out.as_mut_ptr()) }, 0);
        // SAFETY: as above.
        assert_eq!(unsafe { libc::pipe(err.as_mut_ptr()) }, 0);
        crate::write_file(&trace, "").unwrap();
        #[expect(clippy::disallowed_methods, reason = "a test's own scratch file")]
        let file = std::fs::OpenOptions::new()
            .append(true)
            .open(&trace)
            .unwrap()
            .into_raw_fd();
        write_all(out[1], b"answer");
        write_all(err[1], b"aside");
        close_all(&[out[1], err[1]]);
        let mut runner = [0; 2];
        // SAFETY: as above.
        assert_eq!(unsafe { libc::pipe(runner.as_mut_ptr()) }, 0);
        let headers = [
            b"--- stdout 7\n".to_vec(),
            b"--- stderr 7\n".to_vec(),
            b"\n=== end 7\n".to_vec(),
        ];
        copy_streams([out[0], err[0]], [runner[1], runner[1]], file, &headers);
        close_all(&[out[0], err[0], file, runner[1]]);
        let mut seen = [0u8; 64];
        // SAFETY: runner[0] is open for reading and seen is writable.
        let n = unsafe { libc::read(runner[0], seen.as_mut_ptr().cast(), seen.len()) };
        close_all(&[runner[0]]);
        assert_eq!(&seen[..usize::try_from(n).unwrap()], b"answeraside");
        let text = std::fs::read_to_string(&trace).unwrap();
        assert!(text.contains("--- stdout 7\nanswer\n"), "{text}");
        assert!(text.contains("--- stderr 7\naside\n"), "{text}");
        assert!(text.ends_with("=== end 7\n"), "{text}");
    }

    /// Wait until `fd` yields one byte, or five seconds pass.
    fn wait_for_byte(fd: libc::c_int) -> bool {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            let mut poll = libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            };
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            let wait_ms = std::cmp::max(i32::try_from(left.as_millis()).unwrap_or(i32::MAX), 1);
            // SAFETY: `poll` points at one pollfd for a pipe this test owns.
            let ready = unsafe { libc::poll(&mut poll, 1, wait_ms) };
            if ready == 0 {
                continue;
            }
            if ready < 0 {
                if std::io::Error::last_os_error().raw_os_error() == Some(libc::EINTR) {
                    continue;
                }
                return false;
            }
            let mut buf = [0u8; 1];
            // SAFETY: the pipe is open for reading and `buf` holds one byte.
            let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), 1) };
            if n == 1 {
                return true;
            }
            if n < 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::EINTR) {
                continue;
            }
            return false;
        }
        false
    }

    /// Take a non-blocking exclusive lock on `path`, trying again until it
    /// is taken or five seconds pass. A process another test forks shares
    /// this process's descriptors until it closes them or calls `exec`, so
    /// a lock this process has dropped can read as held for a moment.
    fn lock_within(path: &std::path::Path) -> std::io::Result<std::fs::File> {
        let file = std::fs::File::open(path)?;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            // SAFETY: non-blocking flock on a descriptor this function owns.
            if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
                return Ok(file);
            }
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() != Some(libc::EWOULDBLOCK)
                || std::time::Instant::now() >= deadline
            {
                return Err(err);
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    /// The forked trace copy closes an inherited regular-file lock and still
    /// writes `file`. Removing `close_inherited_files` in that copy leaves
    /// the lock held after this process drops its own descriptor. The forked
    /// child closes every other descriptor first, so it does not hold a lock
    /// another test running in this process has open.
    #[test]
    fn the_trace_copy_closes_an_inherited_lock_and_still_writes_the_file() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let lock_path = dir.path().join("held.lock");
        let trace_path = dir.path().join("trace");
        crate::write_file(&lock_path, b"").unwrap();
        crate::write_file(&trace_path, b"").unwrap();
        let lock = std::fs::File::open(&lock_path).unwrap();
        // SAFETY: flock on a descriptor this test owns until `lock` drops.
        assert_eq!(
            unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX) },
            0,
            "lock {}",
            std::io::Error::last_os_error()
        );
        let lock_fd = lock.as_raw_fd();
        let other_path = dir.path().join("other.lock");
        crate::write_file(&other_path, b"").unwrap();
        let other = std::fs::File::open(&other_path).unwrap();
        // SAFETY: flock on a descriptor this test owns until `other` drops.
        assert_eq!(
            unsafe { libc::flock(other.as_raw_fd(), libc::LOCK_EX) },
            0,
            "other lock {}",
            std::io::Error::last_os_error()
        );
        #[expect(clippy::disallowed_methods, reason = "a test's own scratch file")]
        let trace_fd = std::fs::OpenOptions::new()
            .append(true)
            .open(&trace_path)
            .unwrap()
            .into_raw_fd();
        let mut ready = [0; 2];
        let mut done = [0; 2];
        // SAFETY: each array has room for the two descriptors pipe fills.
        assert_eq!(unsafe { libc::pipe(ready.as_mut_ptr()) }, 0, "ready pipe");
        assert_eq!(unsafe { libc::pipe(done.as_mut_ptr()) }, 0, "done pipe");
        let limit = crate::open_file_scan_limit(0);
        assert!(
            lock_fd >= 3 && trace_fd >= 3 && lock_fd != trace_fd,
            "lock {lock_fd} trace {trace_fd}"
        );
        assert!(
            lock_fd < limit && trace_fd < limit,
            "descriptors sit at or above the scan {limit}"
        );

        struct Reap {
            child: libc::pid_t,
            ready_read: libc::c_int,
            done_write: libc::c_int,
            trace_fd: libc::c_int,
        }
        impl Drop for Reap {
            fn drop(&mut self) {
                // SAFETY: these descriptors belong to this test, and `child`
                // is the process it forked. A second wait after a reap errors
                // and is ignored. Signal 9 reaches only that pid.
                unsafe {
                    if self.ready_read >= 0 {
                        libc::close(self.ready_read);
                        self.ready_read = -1;
                    }
                    if self.done_write >= 0 {
                        libc::close(self.done_write);
                        self.done_write = -1;
                    }
                    if self.trace_fd >= 0 {
                        libc::close(self.trace_fd);
                        self.trace_fd = -1;
                    }
                    if self.child > 0 {
                        libc::kill(self.child, libc::SIGKILL);
                        libc::waitpid(self.child, std::ptr::null_mut(), 0);
                        self.child = 0;
                    }
                }
            }
        }

        // SAFETY: fork. The child calls `tee_output` and then `_exit`, so it
        // does not run this process's destructors.
        let pid = unsafe { libc::fork() };
        assert!(pid >= 0, "fork {}", std::io::Error::last_os_error());
        if pid == 0 {
            // SAFETY: `close` is async-signal-safe and does not allocate.
            // This child stays up until the parent releases it, so it keeps
            // only its two pipe ends, the lock and the trace file. A copy of
            // a lock another test holds would keep that lock held until this
            // child exits.
            unsafe {
                let mut fd = 3;
                while fd < limit {
                    if fd != ready[1] && fd != done[0] && fd != lock_fd && fd != trace_fd {
                        libc::close(fd);
                    }
                    fd += 1;
                }
            }
            tee_output(trace_fd);
            let copy = COPY.load(Ordering::Relaxed);
            if copy <= 0 {
                unsafe { libc::_exit(3) };
            }
            unsafe { libc::close(lock_fd) };
            write_all(1, b"kept\n");
            let byte = [1u8];
            #[expect(
                clippy::disallowed_methods,
                reason = "the child signals its parent on a pipe"
            )]
            let wrote = unsafe { libc::write(ready[1], byte.as_ptr().cast(), 1) };
            if wrote != 1 {
                unsafe { libc::_exit(5) };
            }
            let mut got = [0u8; 1];
            loop {
                // SAFETY: `done[0]` is open for reading and `got` holds one byte.
                let n = unsafe { libc::read(done[0], got.as_mut_ptr().cast(), 1) };
                if n == 1 {
                    break;
                }
                if n < 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::EINTR) {
                    continue;
                }
                unsafe { libc::_exit(6) };
            }
            close_all(&[1, 2]);
            let mut status = 0;
            loop {
                // SAFETY: `copy` is the trace copy this child forked.
                let rc = unsafe { libc::waitpid(copy, &mut status, 0) };
                if rc == copy {
                    break;
                }
                if rc < 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::EINTR) {
                    continue;
                }
                unsafe { libc::_exit(4) };
            }
            let code = if libc::WIFEXITED(status) && libc::WEXITSTATUS(status) == 0 {
                0
            } else {
                7
            };
            unsafe { libc::_exit(code) };
        }

        let mut reap = Reap {
            child: pid,
            ready_read: ready[0],
            done_write: done[1],
            trace_fd,
        };
        unsafe {
            libc::close(ready[1]);
            libc::close(done[0]);
        }
        assert!(
            wait_for_byte(reap.ready_read),
            "the trace copy did not stay up"
        );
        drop(other);
        let _other = lock_within(&other_path).unwrap_or_else(|err| {
            panic!("the trace child holds a lock this test did not give it: {err}")
        });
        drop(lock);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let marker = format!("--- stdout {pid}\nkept\n");
        let mut text = String::new();
        while std::time::Instant::now() < deadline {
            text = std::fs::read_to_string(&trace_path).unwrap_or_default();
            if text.contains(&marker) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(
            text.contains(&marker),
            "the trace file was not written: {text:?}"
        );
        let _again = lock_within(&lock_path)
            .unwrap_or_else(|err| panic!("the trace copy still holds the inherited lock: {err}"));
        let byte = [1u8];
        #[expect(
            clippy::disallowed_methods,
            reason = "the parent releases the trace copy on a pipe"
        )]
        let wrote = unsafe { libc::write(reap.done_write, byte.as_ptr().cast(), 1) };
        assert_eq!(wrote, 1, "done signal");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut status = 0;
        let mut waited = 0;
        while std::time::Instant::now() < deadline {
            // SAFETY: `pid` is the child forked above.
            waited = unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG) };
            if waited == pid {
                break;
            }
            if waited < 0 && std::io::Error::last_os_error().raw_os_error() != Some(libc::EINTR) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(waited, pid, "the trace child did not exit");
        reap.child = 0;
        assert!(
            libc::WIFEXITED(status) && libc::WEXITSTATUS(status) == 0,
            "trace child status {status}"
        );
        let text = std::fs::read_to_string(&trace_path).unwrap();
        assert!(
            text.contains(&format!("=== end {pid}\n")),
            "the trace copy did not finish the file: {text:?}"
        );
        // SAFETY: signal 0 only asks whether `pid` still exists.
        let live = unsafe { libc::kill(pid, 0) };
        assert_eq!(live, -1, "the trace child is still running");
        assert_eq!(
            std::io::Error::last_os_error().raw_os_error(),
            Some(libc::ESRCH),
            "the trace child is still running"
        );
    }
}
