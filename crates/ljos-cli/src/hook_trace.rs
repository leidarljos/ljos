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
}
