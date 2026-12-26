//! Row files a hook reads whole before every command.
//!
//! Such a file is only appended to, and most of its rows stop mattering. A
//! writer cuts one that has grown past its cap to the rows that still
//! decide. A gate appends here, so nothing waits for a lock: a writer looks
//! whether the file was replaced while it wrote, and the process that
//! replaced it carries over what was written meanwhile.

use std::fs::{File, TryLockError};
use std::io::{ErrorKind, Read as _, Write as _};
use std::os::unix::fs::{MetadataExt as _, OpenOptionsExt as _};
use std::path::Path;
use std::time::Duration;

/// How many times [`append`] writes to a file that is replaced meanwhile.
const TRIES: usize = 4;

/// How long a cut waits for a writer that opened the file before it was
/// replaced. A writer of an older version does not look whether it was.
const STRAGGLER: Duration = Duration::from_millis(5);

/// Append `rows` to `path`, made with `mode` when it is missing. `false`
/// when they cannot be written.
pub(crate) fn append(path: &Path, rows: &[u8], mode: u32) -> bool {
    for _ in 0..TRIES {
        #[expect(
            clippy::disallowed_methods,
            reason = "opens a path that is not a git hook"
        )]
        let opened = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .mode(mode & 0o666)
            .open(path);
        let Ok(mut file) = opened else {
            return false;
        };
        if file.write_all(rows).is_err() {
            return false;
        }
        if names(path, &file) {
            return true;
        }
    }
    false
}

/// Cut `path` to what `keep` returns for its text, once it is longer than
/// `cap`. It stays as it is when `keep` returns nothing or more than half
/// of the text, and when another process is cutting it.
pub(crate) fn cut(path: &Path, cap: u64, keep: impl FnOnce(&str) -> Option<String>) {
    let _ = try_cut(path, cap, keep);
}

/// An open file holding an exclusive `flock` that unlocks before close.
///
/// Closing a descriptor alone leaves an `flock` held while a forked child
/// still shares the open file description. Unlocking releases the lock on
/// the description itself.
pub(crate) struct LockedFile(File);

impl LockedFile {
    pub(crate) fn try_open(path: &Path) -> Option<Self> {
        Self::lock(File::open(path).ok()?, false)
    }

    pub(crate) fn lock(file: File, wait: bool) -> Option<Self> {
        loop {
            let err = if wait {
                match file.lock() {
                    Ok(()) => return Some(Self(file)),
                    Err(err) => err,
                }
            } else {
                match file.try_lock() {
                    Ok(()) => return Some(Self(file)),
                    Err(TryLockError::Error(err)) => err,
                    Err(TryLockError::WouldBlock) => return None,
                }
            };
            if err.kind() != ErrorKind::Interrupted {
                return None;
            }
        }
    }
}

impl Drop for LockedFile {
    fn drop(&mut self) {
        while let Err(err) = self.0.unlock() {
            if err.kind() != ErrorKind::Interrupted {
                break;
            }
        }
    }
}

fn try_cut(path: &Path, cap: u64, keep: impl FnOnce(&str) -> Option<String>) -> Option<()> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() <= cap {
        return None;
    }
    // A file replaced before the lock was taken has been cut already.
    let mut old = LockedFile::try_open(path)?;
    if !names(path, &old.0) {
        return None;
    }
    let mut text = String::new();
    old.0.read_to_string(&mut text).ok()?;
    // A row that is still being written is not kept in two parts.
    if !text.ends_with('\n') {
        return None;
    }
    let kept = keep(&text).filter(|kept| kept.len() <= text.len() / 2)?;
    let mode = meta.mode() & 0o666;
    crate::tracker_tmp::replace_file_with(path, &kept, |tmp| crate::change_mode(tmp, mode)).ok()?;
    // Rows that reached the old file after it was read. Its writer writes
    // an unfinished one again.
    std::thread::sleep(STRAGGLER);
    let mut late = Vec::new();
    old.0.read_to_end(&mut late).ok()?;
    let end = late.iter().rposition(|byte| *byte == b'\n')?;
    append(path, &late[..=end], mode).then_some(())
}

/// Whether `path` still names the open `file`.
fn names(path: &Path, file: &File) -> bool {
    match (std::fs::metadata(path), file.metadata()) {
        (Ok(at), Ok(open)) => at.dev() == open.dev() && at.ino() == open.ino(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).unwrap()
    }

    /// Keeps the rows that start with `keep`.
    fn wanted(text: &str) -> Option<String> {
        Some(
            text.lines()
                .filter(|row| row.starts_with("keep"))
                .map(|row| format!("{row}\n"))
                .collect(),
        )
    }

    #[test]
    fn a_row_is_appended_and_the_file_has_the_given_mode() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rows");
        assert!(append(&path, b"one\n", 0o600));
        assert!(append(&path, b"two\n", 0o600));
        assert_eq!(read(&path), "one\ntwo\n");
        assert_eq!(std::fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
        assert!(!append(&dir.path().join("missing/rows"), b"one\n", 0o600));
    }

    #[test]
    fn only_a_long_file_of_whole_rows_is_cut() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rows");
        let long = format!("keep 1\n{}keep 2\n", "drop\n".repeat(20));
        assert!(append(&path, long.as_bytes(), 0o600));

        cut(&path, long.len() as u64, wanted);
        assert_eq!(read(&path), long, "the file is not past its cap");
        cut(&path, 10, |_| None);
        assert_eq!(read(&path), long, "nothing says what to keep");
        cut(&path, 10, |text| Some(text.to_string()));
        assert_eq!(read(&path), long, "nothing would be gained");
        let link = dir.path().join("link");
        #[expect(
            clippy::disallowed_methods,
            reason = "links a path that is not a git hook"
        )]
        std::os::unix::fs::symlink(&path, &link).unwrap();
        cut(&link, 10, wanted);
        assert_eq!(read(&path), long, "a link is not replaced by a file");
        let held = LockedFile::try_open(&path).unwrap();
        cut(&path, 10, wanted);
        assert_eq!(read(&path), long, "another process is cutting it");
        drop(held);

        assert!(append(&path, b"keep 3", 0o600));
        cut(&path, 10, wanted);
        assert_eq!(read(&path), format!("{long}keep 3"), "an unfinished row");
        assert!(append(&path, b"\n", 0o600));
        cut(&path, 10, wanted);
        assert_eq!(read(&path), "keep 1\nkeep 2\nkeep 3\n");
        assert_eq!(std::fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
    }

    /// A child forked while `cut` holds the file lock inherits `old`'s
    /// open file description. Unlocking before close clears the lock on
    /// that description, so a later `cut` runs while the child is still up.
    #[test]
    fn a_forked_child_does_not_keep_a_cut_lock_held() {
        use std::os::unix::io::AsRawFd as _;

        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rows");
        let long = format!("keep 1\n{}keep 2\n", "drop\n".repeat(20));
        assert!(append(&path, long.as_bytes(), 0o600));
        let probe = File::open(&path).unwrap();
        // SAFETY: `libc::stat` is a plain C struct; `fstat` fills it for the
        // open `probe` descriptor.
        let mut target: libc::stat = unsafe { std::mem::zeroed() };
        assert_eq!(unsafe { libc::fstat(probe.as_raw_fd(), &mut target) }, 0);
        drop(probe);
        let mut ready = [0; 2];
        let mut done = [0; 2];
        // SAFETY: each array holds the two descriptors `pipe` fills.
        assert_eq!(unsafe { libc::pipe(ready.as_mut_ptr()) }, 0, "ready pipe");
        assert_eq!(unsafe { libc::pipe(done.as_mut_ptr()) }, 0, "done pipe");

        struct Reap {
            child: libc::pid_t,
            fds: [libc::c_int; 4],
        }
        impl Drop for Reap {
            fn drop(&mut self) {
                // SAFETY: these descriptors and child pid belong to this test.
                unsafe {
                    for fd in &mut self.fds {
                        if *fd >= 0 {
                            libc::close(*fd);
                            *fd = -1;
                        }
                    }
                    if self.child > 0 {
                        libc::kill(self.child, libc::SIGKILL);
                        while libc::waitpid(self.child, std::ptr::null_mut(), 0) < 0
                            && std::io::Error::last_os_error().raw_os_error() == Some(libc::EINTR)
                        {
                        }
                        self.child = 0;
                    }
                }
            }
        }

        let mut reap = Reap {
            child: 0,
            fds: [ready[0], ready[1], done[0], done[1]],
        };
        cut(&path, 10, |_| {
            let limit = crate::open_file_scan_limit(0);
            // SAFETY: after fork the child calls only async-signal-safe
            // functions and `_exit`, keeping its pipe ends and the inherited
            // `rows` descriptor while closing every other descriptor so no
            // sibling test's lock stays held.
            let pid = unsafe { libc::fork() };
            assert!(pid >= 0, "fork {}", std::io::Error::last_os_error());
            if pid == 0 {
                unsafe {
                    let mut kept = 0u8;
                    for fd in 3..limit {
                        if fd == ready[1] || fd == done[0] {
                            continue;
                        }
                        let mut st: libc::stat = std::mem::zeroed();
                        if libc::fstat(fd, &mut st) == 0
                            && st.st_dev == target.st_dev
                            && st.st_ino == target.st_ino
                        {
                            kept = 1;
                            continue;
                        }
                        libc::close(fd);
                    }
                    #[expect(
                        clippy::disallowed_methods,
                        reason = "the child signals its parent on a pipe"
                    )]
                    while libc::write(ready[1], (&raw const kept).cast(), 1) < 0
                        && std::io::Error::last_os_error().raw_os_error() == Some(libc::EINTR)
                    {
                    }
                    libc::close(ready[1]);
                    let mut byte = 0u8;
                    while libc::read(done[0], (&raw mut byte).cast(), 1) < 0
                        && std::io::Error::last_os_error().raw_os_error() == Some(libc::EINTR)
                    {
                    }
                    libc::_exit(0);
                }
            }
            reap.child = pid;
            // SAFETY: parent closes the child's pipe ends.
            unsafe {
                libc::close(ready[1]);
                libc::close(done[0]);
            }
            reap.fds[1] = -1;
            reap.fds[2] = -1;
            let mut kept = 0u8;
            let n = loop {
                // SAFETY: `ready[0]` is open and `kept` holds one byte.
                let n = unsafe { libc::read(ready[0], (&raw mut kept).cast(), 1) };
                if n < 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::EINTR) {
                    continue;
                }
                break n;
            };
            assert_eq!(n, 1, "child did not report readiness");
            assert_eq!(kept, 1, "child did not inherit the locked descriptor");
            None
        });
        assert!(reap.child > 0, "keep callback did not run");
        cut(&path, 10, wanted);
        assert_eq!(read(&path), "keep 1\nkeep 2\n");
        drop(reap);
    }

    /// A row written between the read and the replacement is carried over.
    /// One whose end is missing is left to its writer.
    #[test]
    fn a_row_written_during_a_cut_is_carried_over() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rows");
        assert!(append(&path, "drop\n".repeat(20).as_bytes(), 0o600));
        cut(&path, 10, |text| {
            assert!(append(&path, b"late\nunfini", 0o600));
            wanted(text)
        });
        assert_eq!(read(&path), "late\n");
    }

    /// Four writers and one process that cuts the file twenty times: every
    /// row that is to be kept is there at the end.
    #[test]
    fn no_kept_row_is_lost_between_writers_and_a_cut() {
        use std::sync::atomic::{AtomicBool, Ordering};

        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rows");
        let stop = AtomicBool::new(false);
        let written: Vec<usize> = std::thread::scope(|scope| {
            let writers: Vec<_> = (0..4)
                .map(|writer| {
                    let (path, stop) = (&path, &stop);
                    scope.spawn(move || {
                        let mut row = 0;
                        while !stop.load(Ordering::Relaxed) {
                            let rows = format!("keep {writer} {row}\n{}", "drop\n".repeat(20));
                            assert!(append(path, rows.as_bytes(), 0o600));
                            row += 1;
                            std::thread::sleep(Duration::from_micros(50));
                        }
                        row
                    })
                })
                .collect();
            let mut cuts = 0;
            while cuts < 20 {
                cut(&path, 1024, |text| {
                    cuts += 1;
                    wanted(text)
                });
            }
            stop.store(true, Ordering::Relaxed);
            writers
                .into_iter()
                .map(|writer| writer.join().unwrap())
                .collect()
        });
        let text = read(&path);
        let rows: std::collections::HashSet<&str> = text.lines().collect();
        for (writer, count) in written.into_iter().enumerate() {
            for row in 0..count {
                assert!(
                    rows.contains(format!("keep {writer} {row}").as_str()),
                    "row {row} of writer {writer} is gone"
                );
            }
        }
    }
}
