//! Row files a hook reads whole before every command.
//!
//! Such a file is only appended to, and most of its rows stop mattering. A
//! writer cuts one that has grown past its cap to the rows that still
//! decide. A gate appends here, so nothing waits for a lock: a writer looks
//! whether the file was replaced while it wrote, and the process that
//! replaced it carries over what was written meanwhile.

use std::fs::File;
use std::io::{Read as _, Write as _};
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

fn try_cut(path: &Path, cap: u64, keep: impl FnOnce(&str) -> Option<String>) -> Option<()> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() <= cap {
        return None;
    }
    // The lock goes with the descriptor. A file replaced before the lock
    // was taken has been cut already.
    let mut old = File::open(path).ok()?;
    if old.try_lock().is_err() || !names(path, &old) {
        return None;
    }
    let mut text = String::new();
    old.read_to_string(&mut text).ok()?;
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
    old.read_to_end(&mut late).ok()?;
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
        let held = File::open(&path).unwrap();
        held.lock().unwrap();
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
