//! Whole-file tracker writes through a temporary that cleans up after itself.
//!
//! A board or pin file is replaced by writing `.NAME.tmp.PID-NANOS-SEQ`
//! beside it and renaming that over it. A write that fails, panics or
//! returns early drops the guard, and the drop removes the temporary. A
//! process killed between the write and the rename leaves one behind;
//! [`sweep_stale`] removes those once they are an hour old and the
//! process named in them is gone. A writer holds a lock on its temporary
//! until the rename, and a locked one is never swept.

use std::collections::HashSet;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The sweep leaves a temporary younger than this even when its writer is
/// gone. Age alone never removes one: a writer stopped for an hour, or a
/// clock stepped forward, still owns its temporary.
pub(crate) const STALE_AFTER: Duration = Duration::from_secs(60 * 60);

static SEQ: AtomicU64 = AtomicU64::new(0);

/// Directories this process has already swept.
static SWEPT: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

/// A temporary file that is removed on drop unless it was renamed.
pub(crate) struct TempFile {
    path: PathBuf,
    published: bool,
}

impl TempFile {
    /// A fresh temporary beside `target`, named so [`is_temp_name`] knows it.
    /// A dotfile target keeps its one leading dot: the temporary of
    /// `.ljos-commit.pending` is `.ljos-commit.pending.tmp.SUFFIX`, which
    /// the `info/exclude` line `/.ljos-commit.*.tmp.*` matches.
    fn beside(target: &Path) -> std::io::Result<(Self, std::fs::File)> {
        let parent = target
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        std::fs::create_dir_all(parent)?;
        let base = target
            .file_name()
            .and_then(|s| s.to_str())
            .map(|s| s.trim_start_matches('.'))
            .filter(|s| !s.is_empty())
            .unwrap_or("output");
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!(".{base}.tmp.{}-{nanos}-{seq}", std::process::id()));
        #[expect(
            clippy::disallowed_methods,
            reason = "opens a path that is not a git hook"
        )]
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        // The kernel drops the lock with the process. A filesystem without
        // locks leaves the sweep with the pid in the name.
        let _ = file.try_lock();
        Ok((
            Self {
                path,
                published: false,
            },
            file,
        ))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    fn publish(mut self, target: &Path) -> std::io::Result<()> {
        #[expect(
            clippy::disallowed_methods,
            reason = "renames a path that is not a git hook"
        )]
        std::fs::rename(&self.path, target)?;
        self.published = true;
        Ok(())
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        if !self.published {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Replace `path` with `body` through a synced temporary and a rename.
///
/// # Errors
///
/// The directory cannot be made, the temporary cannot be written or
/// synced, or the rename fails. The temporary is gone in every case.
pub(crate) fn replace_file(path: &Path, body: &str) -> std::io::Result<()> {
    replace_bytes(path, body.as_bytes())
}

/// Replace `path` with `bytes`, whole, through the same temporary as
/// [`replace_file`]. A roll back writes the bytes it read, including
/// bytes that are not UTF-8.
///
/// # Errors
///
/// The directory cannot be made, the temporary cannot be written or
/// synced, or the rename fails. The temporary is gone in every case.
pub(crate) fn replace_bytes(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let (tmp, mut file) = TempFile::beside(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    let published = tmp.publish(path);
    let _ = file.unlock();
    published
}

/// [`replace_file`] with `before_rename` run on the synced temporary, so a
/// test can fail the write at the last step.
pub(crate) fn replace_file_with(
    path: &Path,
    body: &str,
    before_rename: impl FnOnce(&Path) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let (tmp, mut file) = TempFile::beside(path)?;
    file.write_all(body.as_bytes())?;
    file.sync_all()?;
    before_rename(tmp.path())?;
    // The lock holds until the temporary has the name of `path`. A child
    // that another thread has just started shares it, so closing `file`
    // alone could leave it held for a moment.
    let published = tmp.publish(path);
    let _ = file.unlock();
    published
}

/// Whether `name` is a temporary this module or vissue writes:
/// `.NAME.tmp.SUFFIX`.
pub(crate) fn is_temp_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix('.') else {
        return false;
    };
    rest.find(".tmp.")
        .is_some_and(|at| at > 0 && at + ".tmp.".len() < rest.len())
}

/// The writer pid in a temporary's name: the digits after `.tmp.` up to
/// the first `-`. Both this module and vissue put it there.
pub(crate) fn temp_writer_pid(name: &str) -> Option<u32> {
    let rest = name.strip_prefix('.')?;
    let at = rest.find(".tmp.")?;
    let suffix = &rest[at + ".tmp.".len()..];
    let pid = suffix.split('-').next()?;
    if pid.is_empty() || !pid.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    pid.parse().ok().filter(|pid| *pid > 0)
}

/// Whether a process with `pid` exists. One owned by another user still
/// counts: `kill` then fails with `EPERM`.
fn writer_alive(pid: u32) -> bool {
    let Ok(pid) = i32::try_from(pid) else {
        return false;
    };
    // SAFETY: signal 0 only probes for the process; nothing is delivered.
    if unsafe { libc::kill(pid, 0) } == 0 {
        return true;
    }
    std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

/// Remove temporaries in `dir` older than [`STALE_AFTER`] whose writer pid
/// is no longer running. Returns how many went. A file with no pid in its
/// name, one that its writer has locked, or one that cannot be read or
/// removed, is left.
pub(crate) fn sweep_stale(dir: &Path) -> usize {
    sweep_older_than(dir, STALE_AFTER, |pid| !writer_alive(pid))
}

/// [`sweep_stale`] once per directory per process. A tracker write opens
/// the same directory many times in a sitting.
pub(crate) fn sweep_stale_once(dir: &Path) -> usize {
    if first_sweep(dir) {
        sweep_stale(dir)
    } else {
        0
    }
}

/// [`sweep_stale_once`] for a directory whose only writer is this module.
///
/// A writer in a process namespace of its own is process 1 there, and a host
/// always has a process 1. Every writer here holds a lock on its temporary,
/// so one of writer 1 that nobody has locked was abandoned.
pub(crate) fn sweep_own_once(dir: &Path) -> usize {
    if first_sweep(dir) {
        sweep_older_than(dir, STALE_AFTER, |pid| pid == 1 || !writer_alive(pid))
    } else {
        0
    }
}

/// Whether this process has not swept `dir` yet.
fn first_sweep(dir: &Path) -> bool {
    let key = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    SWEPT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get_or_insert_with(HashSet::new)
        .insert(key)
}

fn sweep_older_than(dir: &Path, age: Duration, gone: impl Fn(u32) -> bool) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|entry| old_temp_writer(entry, age).is_some_and(&gone))
        .map(|entry| entry.path())
        .filter(|path| !locked(path) && std::fs::remove_file(path).is_ok())
        .count()
}

/// The writer pid in the name of `entry`, when that is a temporary last
/// written at least `age` ago.
fn old_temp_writer(entry: &std::fs::DirEntry, age: Duration) -> Option<u32> {
    let name = entry.file_name();
    let writer = temp_writer_pid(name.to_str().filter(|name| is_temp_name(name))?)?;
    let meta = entry.metadata().ok().filter(std::fs::Metadata::is_file)?;
    let since = SystemTime::now().duration_since(meta.modified().ok()?);
    since.is_ok_and(|since| since >= age).then_some(writer)
}

/// Whether a process holds a lock on `path`.
fn locked(path: &Path) -> bool {
    std::fs::File::open(path).is_ok_and(|file| {
        matches!(
            file.try_lock_shared(),
            Err(std::fs::TryLockError::WouldBlock)
        )
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn temps(dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|name| is_temp_name(name))
            .collect()
    }

    #[test]
    fn a_write_replaces_the_file_and_leaves_no_temporary() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("issues.org");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&path, "old\n").unwrap();
        replace_file(&path, "new\n").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new\n");
        assert!(temps(dir.path()).is_empty());
    }

    /// The temporary of a dotfile keeps one leading dot, so the pending
    /// list's matches `/.ljos-commit.*.tmp.*` in `info/exclude`.
    #[test]
    fn a_dotfile_temporary_has_one_leading_dot() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".ljos-commit.pending");
        let mut seen = String::new();
        replace_file_with(&path, "a\n", |tmp| {
            seen = tmp.file_name().unwrap().to_string_lossy().into_owned();
            Ok(())
        })
        .unwrap();
        assert!(seen.starts_with(".ljos-commit.pending.tmp."), "{seen}");
        assert!(is_temp_name(&seen), "{seen}");
        assert_eq!(temp_writer_pid(&seen), Some(std::process::id()));
    }

    #[test]
    fn a_failed_rename_step_leaves_the_old_file_and_no_temporary() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("issues.org");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&path, "old\n").unwrap();
        let mut seen = PathBuf::new();
        let err = replace_file_with(&path, "new\n", |tmp| {
            seen = tmp.to_path_buf();
            assert!(tmp.is_file());
            Err(std::io::Error::other("injected"))
        })
        .unwrap_err();
        assert_eq!(err.to_string(), "injected");
        assert!(!seen.exists(), "{} was left", seen.display());
        assert!(temps(dir.path()).is_empty());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "old\n");
    }

    #[test]
    fn a_panic_mid_write_leaves_no_temporary() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("issues.org");
        let caught = std::panic::catch_unwind(|| {
            let _ = replace_file_with(&path, "new\n", |_| panic!("injected"));
        });
        assert!(caught.is_err());
        assert!(temps(dir.path()).is_empty());
        assert!(!path.exists());
    }

    #[test]
    fn a_rename_onto_a_directory_fails_and_leaves_no_temporary() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("issues.org");
        std::fs::create_dir(&path).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(path.join("keep"), "x").unwrap();
        assert!(replace_file(&path, "new\n").is_err());
        assert!(temps(dir.path()).is_empty());
    }

    /// The pid of a process that has exited and been reaped.
    pub(crate) fn dead_pid() -> u32 {
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut child = std::process::Command::new("true").spawn().unwrap();
        let pid = child.id();
        child.wait().unwrap();
        pid
    }

    pub(crate) fn age(path: &Path, by: Duration) {
        #[expect(
            clippy::disallowed_methods,
            reason = "opens a path that is not a git hook"
        )]
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(SystemTime::now() - by)
            .unwrap();
    }

    #[test]
    fn the_sweep_takes_old_temporaries_and_leaves_young_ones_and_others() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let gone = dead_pid();
        let old = dir.path().join(format!(".issues.org.tmp.{gone}-2-3"));
        let young = dir.path().join(format!(".issues.org.tmp.{gone}-5-6"));
        let board = dir.path().join("issues.org");
        let dotted = dir.path().join(".ljos-commit.pending");
        let bare = dir.path().join(".tmp.x");
        for path in [&old, &young, &board, &dotted, &bare] {
            #[expect(
                clippy::disallowed_methods,
                reason = "writes a file that is not a git hook"
            )]
            std::fs::write(path, "x").unwrap();
        }
        for path in [&old, &board, &dotted, &bare] {
            age(path, STALE_AFTER + Duration::from_secs(5));
        }
        assert_eq!(sweep_stale(dir.path()), 1);
        assert!(!old.exists());
        for path in [&young, &board, &dotted, &bare] {
            assert!(path.exists(), "{} was swept", path.display());
        }
    }

    /// A writer that is still running after an hour, stopped or slow or
    /// behind a clock step, keeps its temporary. So does one whose name
    /// carries no pid. A dead writer's goes.
    #[test]
    fn the_sweep_leaves_an_old_temporary_whose_writer_is_alive() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let mine = dir
            .path()
            .join(format!(".issues.org.tmp.{}-1-0", std::process::id()));
        let init = dir.path().join(".issues.org.tmp.1-1-0");
        let vissue = dir
            .path()
            .join(format!(".issues.org.tmp.{}-7", std::process::id()));
        let unnamed = dir.path().join(".issues.org.tmp.x-1-0");
        let dead = dir
            .path()
            .join(format!(".issues.org.tmp.{}-1-0", dead_pid()));
        for path in [&mine, &init, &vissue, &unnamed, &dead] {
            #[expect(
                clippy::disallowed_methods,
                reason = "writes a file that is not a git hook"
            )]
            std::fs::write(path, "half a board").unwrap();
            age(path, STALE_AFTER * 3);
        }
        assert_eq!(sweep_stale(dir.path()), 1);
        for path in [&mine, &init, &vissue, &unnamed] {
            assert!(path.exists(), "{} was swept", path.display());
        }
        assert!(!dead.exists());
    }

    /// In a directory that only this module writes to, the lock tells
    /// whether writer 1 is at work: on the host that number is always taken.
    #[test]
    fn an_unlocked_temporary_of_writer_one_goes_where_every_writer_locks() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let place = |suffix: &str| dir.path().join(format!(".1.leaf.tmp.{suffix}"));
        let left = place("1-1-0");
        let at_work = place("1-2-0");
        let young = place("1-3-0");
        let mine = place(&format!("{}-1-0", std::process::id()));
        for path in [&left, &at_work, &young, &mine] {
            #[expect(
                clippy::disallowed_methods,
                reason = "writes a file that is not a git hook"
            )]
            std::fs::write(path, "half a write").unwrap();
        }
        for path in [&left, &at_work, &mine] {
            age(path, STALE_AFTER * 3);
        }
        let writer = std::fs::File::open(&at_work).unwrap();
        writer.try_lock().unwrap();
        assert_eq!(sweep_own_once(dir.path()), 1);
        assert!(!left.exists());
        for path in [&at_work, &young, &mine] {
            assert!(path.exists(), "{} was swept", path.display());
        }
        assert_eq!(sweep_own_once(dir.path()), 0, "once per process");
    }

    /// A temporary is locked from its first byte to the rename, so a sweep
    /// by any process on the host leaves it, however old it is.
    #[test]
    fn a_writer_at_work_holds_the_lock_on_its_temporary() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("issues.org");
        replace_file_with(&path, "new\n", |tmp| {
            assert!(locked(tmp), "{}", tmp.display());
            age(tmp, STALE_AFTER * 3);
            assert_eq!(sweep_older_than(dir.path(), STALE_AFTER, |_| true), 0);
            Ok(())
        })
        .unwrap();
        assert!(!locked(&path), "the published file is free");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new\n");
    }

    #[test]
    fn the_writer_pid_is_the_number_before_the_first_dash() {
        let _env_read = crate::test_env_read_lock();
        assert_eq!(temp_writer_pid(".issues.org.tmp.123-45-6"), Some(123));
        assert_eq!(temp_writer_pid(".pins.tmp.77-1"), Some(77));
        assert_eq!(temp_writer_pid(".pins.tmp.77"), Some(77));
        assert_eq!(temp_writer_pid(".pins.tmp.x-1"), None);
        assert_eq!(temp_writer_pid(".pins.tmp.0-1"), None);
        assert_eq!(temp_writer_pid(".pins.tmp.-1"), None);
        assert_eq!(temp_writer_pid("pins.tmp.1-1"), None);
    }

    #[test]
    fn temporary_names_are_dot_name_tmp_suffix() {
        let _env_read = crate::test_env_read_lock();
        assert!(is_temp_name(".issues.org.tmp.12-34"));
        assert!(is_temp_name(".pins.tmp.1"));
        assert!(!is_temp_name("issues.org.tmp.1"));
        assert!(!is_temp_name(".tmp.1"));
        assert!(!is_temp_name(".issues.org.tmp."));
        assert!(!is_temp_name(".issues.org"));
    }
}
