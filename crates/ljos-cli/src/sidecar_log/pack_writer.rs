//! Inspect the outer file lock without making a claim on the pack.
//! Only a serialized writer with an exact local ownership record may recover it.

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Read};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;

use serde::{Deserialize, Serialize};

/// State of the outer pack lock, independent of the advisory tracker lock.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum PackWriter {
    /// A local process exists or the caller lacks permission to query it.
    Present {
        /// Recorded process identifier.
        pid: i32,
    },
    /// No process with this PID runs in this caller's namespace: the kernel
    /// knows none, or the one it knows was killed and nobody collected it.
    AbsentLocally {
        /// Recorded process identifier.
        pid: i32,
        /// Device containing the inspected lock.
        device: u64,
        /// Inode to compare when rechecking the lock.
        inode: u64,
    },
    /// The file, its ownership, or the PID cannot be verified.
    Unknown,
}

impl std::fmt::Display for PackWriter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Present { pid } => write!(f, ".sidecar/pack.lock records live PID {pid}"),
            Self::AbsentLocally { pid, device, inode } => write!(
                f,
                ".sidecar/pack.lock records PID {pid}, absent locally (device {device}, inode {inode}). Check the writer host and PID namespace before recovery"
            ),
            Self::Unknown => f.write_str(".sidecar/pack.lock owner is unverified. Leave the lock in place"),
        }
    }
}

pub(super) fn inspect(root: &Path) -> Option<PackWriter> {
    let parent = root.join(".sidecar");
    let dir = match fs::symlink_metadata(&parent) {
        Ok(meta) => meta,
        Err(err) if err.kind() == ErrorKind::NotFound => return None,
        Err(_) => return Some(PackWriter::Unknown),
    };
    if !dir.is_dir() {
        return Some(PackWriter::Unknown);
    }
    let path = parent.join("pack.lock");
    let lock = match fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == ErrorKind::NotFound => return None,
        Err(_) => return Some(PackWriter::Unknown),
    };
    // SAFETY: geteuid takes no arguments and only reads process state.
    let uid = unsafe { libc::geteuid() };
    if dir.uid() != uid || dir.mode() & 0o022 != 0 || !trusted(&lock, uid) {
        return Some(PackWriter::Unknown);
    }
    Some(read_owner(&path, &lock, uid).unwrap_or(PackWriter::Unknown))
}

// Outer writers use a PID line or a PID, sequence and nanosecond token.
// Inner checkpoint locks use the PID line alone.
const MAX_TOKEN_BYTES: u64 = 10 + 1 + 20 + 1 + 39 + 1;

fn pack_pid(payload: &str) -> Option<i32> {
    if let Some(pid) = canonical_pid(payload) {
        return Some(pid);
    }
    let mut fields = payload.strip_suffix('\n')?.split(' ');
    let pid = fields.next()?.parse::<i32>().ok()?;
    let sequence = fields.next()?.parse::<u64>().ok()?;
    let nanos = fields.next()?.parse::<u128>().ok()?;
    (pid > 0 && sequence > 0 && nanos > 0 && payload == format!("{pid} {sequence} {nanos}\n"))
        .then_some(pid)
}

fn trusted(meta: &fs::Metadata, uid: u32) -> bool {
    meta.is_file()
        && meta.uid() == uid
        && meta.nlink() == 1
        && meta.mode() & 0o022 == 0
        && (2..=MAX_TOKEN_BYTES).contains(&meta.len())
}

pub(super) fn canonical_pid(payload: &str) -> Option<i32> {
    let pid = payload.strip_suffix('\n')?.parse::<i32>().ok()?;
    (pid > 0 && payload == format!("{pid}\n")).then_some(pid)
}

fn read_owner(path: &Path, lock: &fs::Metadata, uid: u32) -> Option<PackWriter> {
    #[expect(
        clippy::disallowed_methods,
        reason = "File::open cannot refuse symlinks and nonblocking FIFO replacements"
    )]
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    let opened = file.metadata().ok()?;
    if !trusted(&opened, uid) || (opened.dev(), opened.ino()) != (lock.dev(), lock.ino()) {
        return None;
    }
    let mut payload = String::new();
    file.take(MAX_TOKEN_BYTES + 1)
        .read_to_string(&mut payload)
        .ok()?;
    let pid = pack_pid(&payload)?;
    // A killed writer that nobody has collected still answers a signal. It
    // holds no file any more, so it is as absent as one the kernel forgot.
    if crate::proc_tree::running(u32::try_from(pid).ok()?) {
        return Some(PackWriter::Present { pid });
    }
    Some(PackWriter::AbsentLocally {
        pid,
        device: opened.dev(),
        inode: opened.ino(),
    })
}

/// Check the library's PID file only while holding the same advisory lock
/// that serialized its creator. Readers never invoke recovery.
pub(super) fn check(root: &Path, guard: &super::FileLock) -> anyhow::Result<()> {
    let Some(writer) = inspect(root) else {
        return Ok(());
    };
    if recoverable(root, &guard.0, writer) {
        rfc9162_tiles::PackStore::break_lock(root.join(super::TRACKER_PACK_FILE))?;
        return Ok(());
    }
    anyhow::bail!("{writer}. Pending writes are retained")
}

/// Keep one pack lock for the whole transaction so its identity is stable
/// across the tile updates, manifest and checkpoint.
pub(super) fn open(
    root: &Path,
    guard: &super::FileLock,
) -> anyhow::Result<rfc9162_tiles::PackStore> {
    open_with(root, guard, |path| rfc9162_tiles::PackStore::open(path))
}

// The tile store creates its PID file before scanning the pack. A hook can
// be killed during that scan, while the caller has no store to inspect.
pub(super) fn open_with(
    root: &Path,
    guard: &super::FileLock,
    load: impl FnOnce(&Path) -> std::io::Result<rfc9162_tiles::PackStore>,
) -> anyhow::Result<rfc9162_tiles::PackStore> {
    check(root, guard)?;
    #[cfg(target_os = "linux")]
    let owner = Owner::begin(root, &guard.0)?;
    let result = load(&root.join(super::TRACKER_PACK_FILE));
    #[cfg(target_os = "linux")]
    if let Some(owner) = owner {
        owner.finish(root, &guard.0, result.is_ok())?;
    }
    Ok(result?)
}

#[cfg(target_os = "linux")]
struct Owner {
    pid: i32,
    source: String,
    loading: String,
}

#[cfg(target_os = "linux")]
impl Owner {
    fn local(root: &Path, guard: &fs::File, pid: i32) -> Option<Self> {
        let advisory = guard.metadata().ok()?;
        let at_path = fs::symlink_metadata(root.join(super::TRACKER_PACK_LOCK)).ok()?;
        if !at_path.is_file()
            || advisory.nlink() != 1
            || advisory.mode() & 0o022 != 0
            || advisory.uid() != crate::euid()
            || (at_path.dev(), at_path.ino()) != (advisory.dev(), advisory.ino())
        {
            return None;
        }
        let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
        let boot = boot.trim();
        if boot.is_empty() {
            return None;
        }
        let namespace = fs::metadata("/proc/self/ns/pid").ok()?.ino();
        let source = format!("{boot} {namespace} {pid}");
        let loading = format!(
            "ljos-load-v1 {source} {} {}\n",
            advisory.dev(),
            advisory.ino()
        );
        Some(Self {
            pid,
            source,
            loading,
        })
    }

    fn begin(root: &Path, mut guard: &fs::File) -> std::io::Result<Option<Self>> {
        use std::io::Write as _;
        let Some(owner) = Self::local(root, guard, std::process::id() as i32) else {
            return Ok(None);
        };
        guard.set_len(0)?;
        guard.write_all(owner.loading.as_bytes())?;
        Ok(Some(owner))
    }

    fn confirmed(&self, root: &Path) -> Option<String> {
        let lock = fs::symlink_metadata(root.join(".sidecar/pack.lock")).ok()?;
        if !trusted(&lock, crate::euid()) {
            return None;
        }
        Some(format!(
            "ljos-pack-v1 {} {} {} {} {}\n",
            self.source,
            lock.dev(),
            lock.ino(),
            lock.ctime(),
            lock.ctime_nsec()
        ))
    }

    fn finish(&self, root: &Path, mut guard: &fs::File, opened: bool) -> std::io::Result<()> {
        use std::io::Write as _;
        if opened && inspect(root) == Some(PackWriter::Present { pid: self.pid }) {
            if let Some(record) = self.confirmed(root) {
                // Append to the intent. Truncating here would leave a window
                // where the PID file exists without an ownership record.
                return guard.write_all(record.as_bytes());
            }
        }
        // An unrelated writer may have won the race to create the PID file.
        guard.set_len(0)
    }

    fn matches(&self, root: &Path, guard: &fs::File) -> bool {
        use std::os::unix::fs::FileExt;
        let mut bytes = [0; 512];
        let Ok(n) = guard.read_at(&mut bytes, 0) else {
            return false;
        };
        if !guard.metadata().is_ok_and(|meta| meta.len() == n as u64) {
            return false;
        }
        let record = &bytes[..n];
        let Some(confirmed) = self.confirmed(root) else {
            return false;
        };
        if record == self.loading.as_bytes() {
            // A file that predates this attempt belongs to another writer.
            let (Ok(start), Ok(lock)) = (
                guard.metadata(),
                fs::symlink_metadata(root.join(".sidecar/pack.lock")),
            ) else {
                return false;
            };
            return (start.mtime(), start.mtime_nsec()) <= (lock.ctime(), lock.ctime_nsec());
        }
        // A complete record must match the PID file exactly, including
        // after an upgrade from a writer that stored just the second line.
        record
            .strip_prefix(self.loading.as_bytes())
            .unwrap_or(record)
            == confirmed.as_bytes()
    }
}

#[cfg(target_os = "linux")]
fn recoverable(root: &Path, guard: &fs::File, writer: PackWriter) -> bool {
    let PackWriter::AbsentLocally { pid, .. } = writer else {
        return false;
    };
    let Some(owner) = Owner::local(root, guard, pid) else {
        return false;
    };
    owner.matches(root, guard)
        && inspect(root) == Some(writer)
        && Owner::local(root, guard, pid)
            .is_some_and(|current| current.loading == owner.loading && current.matches(root, guard))
}

#[cfg(not(target_os = "linux"))]
fn recoverable(_: &Path, _: &fs::File, _: PackWriter) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, std::path::PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join(".sidecar");
        fs::create_dir(&dir).unwrap();
        crate::change_mode(&dir, 0o700).unwrap();
        (root, dir.join("pack.lock"))
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn failed_open_does_not_claim_the_winning_writers_file() {
        use crate::sidecar_log::{FileLock, TRACKER_PACK_LOCK};

        let _env = crate::test_env_read_lock();
        let (root, lock) = fixture();
        let advisory = root.path().join(TRACKER_PACK_LOCK);
        let guard = FileLock::acquire(&advisory, false).unwrap().unwrap();
        let other = format!("{}\n", i32::MAX);
        let result = open_with(root.path(), &guard, |path| {
            assert!(!fs::read(&advisory)?.is_empty());
            crate::write_file(&lock, &other)?;
            rfc9162_tiles::PackStore::open(path)
        });
        assert!(result.is_err());
        assert!(fs::read(&advisory).unwrap().is_empty());
        assert!(check(root.path(), &guard).is_err());
        assert_eq!(fs::read_to_string(lock).unwrap(), other);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn an_unfinished_scan_needs_the_exact_local_guard() {
        use crate::sidecar_log::{FileLock, TRACKER_PACK_LOCK};

        let _env = crate::test_env_read_lock();
        let (root, lock) = fixture();
        let advisory = root.path().join(TRACKER_PACK_LOCK);
        let guard = FileLock::acquire(&advisory, false).unwrap().unwrap();
        let owner = Owner::local(root.path(), &guard.0, i32::MAX).unwrap();
        let pid_file = format!("{}\n", owner.pid);
        for marker in [
            format!("{}ljos-pack-v1 ", owner.loading),
            owner
                .loading
                .replace(&owner.source, &format!("other-boot 1 {}", owner.pid)),
            owner.loading.replace("ljos-load-v1", "ljos-load-v2"),
        ] {
            crate::write_file(&advisory, marker).unwrap();
            crate::write_file(&lock, &pid_file).unwrap();
            assert!(check(root.path(), &guard).is_err());
            assert_eq!(fs::read_to_string(&lock).unwrap(), pid_file);
        }

        crate::write_file(&advisory, &owner.loading).unwrap();
        crate::write_file(&lock, &pid_file).unwrap();
        let writer = inspect(root.path()).unwrap();
        assert!(recoverable(root.path(), &guard.0, writer));
        crate::tracker_tmp::replace_file(&advisory, &owner.loading).unwrap();
        assert!(!recoverable(root.path(), &guard.0, writer));
        let replacement = FileLock::acquire(&advisory, true).unwrap().unwrap();
        assert!(check(root.path(), &replacement).is_err());
        assert_eq!(fs::read_to_string(lock).unwrap(), pid_file);
    }

    #[test]
    fn reports_identity_without_altering_the_writer() {
        let _env = crate::test_env_read_lock();
        let (root, lock) = fixture();
        assert_eq!(inspect(root.path()), None);
        let pid = std::process::id() as i32;
        crate::write_file(&lock, format!("{pid}\n")).unwrap();
        assert_eq!(inspect(root.path()), Some(PackWriter::Present { pid }));
        let dead = i32::MAX;
        let record = format!("{dead}\n");
        crate::write_file(&lock, &record).unwrap();
        let meta = lock.metadata().unwrap();
        let stale = PackWriter::AbsentLocally {
            pid: dead,
            device: meta.dev(),
            inode: meta.ino(),
        };
        assert_eq!(inspect(root.path()), Some(stale));
        assert_eq!(fs::read_to_string(&lock).unwrap(), record);
        assert_eq!(lock.metadata().unwrap().ino(), meta.ino());
        assert!(!trusted(&meta, meta.uid().wrapping_add(1)));
    }

    #[test]
    fn a_killed_writer_that_nobody_collected_is_absent() {
        let _env = crate::test_env_read_lock();
        let (root, lock) = fixture();
        let mut writer = crate::program("sleep").unwrap().arg("60").spawn().unwrap();
        let pid = i32::try_from(writer.id()).unwrap();
        crate::write_file(&lock, format!("{pid}\n")).unwrap();
        let held = Some(PackWriter::Present { pid });
        assert_eq!(inspect(root.path()), held);
        writer.kill().unwrap();
        // Nothing waits for the writer here, so it stays a zombie.
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while inspect(root.path()) == held {
            assert!(
                std::time::Instant::now() < until,
                "a killed writer still holds the pack"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let meta = lock.metadata().unwrap();
        let left = PackWriter::AbsentLocally {
            pid,
            device: meta.dev(),
            inode: meta.ino(),
        };
        assert_eq!(inspect(root.path()), Some(left));
        writer.wait().unwrap();
        assert_eq!(inspect(root.path()), Some(left));
    }

    #[test]
    fn refuses_ambiguous_or_out_of_range_process_identifiers() {
        let _env = crate::test_env_read_lock();
        let (root, lock) = fixture();
        for raw in [
            "",
            "0\n",
            "-1\n",
            "+1\n",
            "01\n",
            "3",
            "4\r\n",
            "5 \n",
            " 6\n",
            "7\n8\n",
            "2147483648\n",
            "12345678901\n",
        ] {
            crate::write_file(&lock, raw).unwrap();
            assert_eq!(inspect(root.path()), Some(PackWriter::Unknown), "{raw:?}");
        }
        crate::write_file(&lock, [0xff, b'\n']).unwrap();
        assert_eq!(inspect(root.path()), Some(PackWriter::Unknown));
    }

    #[test]
    fn a_pack_token_has_three_canonical_fields() {
        let _env = crate::test_env_read_lock();
        let (root, lock) = fixture();
        let pid = std::process::id() as i32;
        let token = format!("{pid} 1 1770000123456789123\n");
        crate::write_file(&lock, &token).unwrap();
        assert_eq!(inspect(root.path()), Some(PackWriter::Present { pid }));
        assert_eq!(canonical_pid(&token), None);
        for payload in [
            "1 2 3",
            "1 0 3\n",
            "1 2 0\n",
            "1  2 3\n",
            "1 +2 3\n",
            "1 2 03\n",
            "1 2 3 extra\n",
            "1 18446744073709551616 3\n",
            "1 2 340282366920938463463374607431768211456\n",
        ] {
            crate::write_file(&lock, payload).unwrap();
            assert_eq!(
                inspect(root.path()),
                Some(PackWriter::Unknown),
                "{payload:?}"
            );
        }
    }

    #[test]
    fn refuses_links_and_writable_files_or_directories() {
        let _env = crate::test_env_read_lock();
        let (root, lock) = fixture();
        let outside = root.path().join("outside");
        crate::write_file(&outside, b"1\n").unwrap();
        #[expect(clippy::disallowed_methods, reason = "fixture for a linked lock")]
        std::os::unix::fs::symlink(&outside, &lock).unwrap();
        assert_eq!(inspect(root.path()), Some(PackWriter::Unknown));
        assert_eq!(fs::read(&outside).unwrap(), b"1\n");

        let (root, lock) = fixture();
        crate::write_file(&lock, b"1\n").unwrap();
        crate::change_mode(&lock, 0o666).unwrap();
        assert_eq!(inspect(root.path()), Some(PackWriter::Unknown));
        crate::change_mode(&lock, 0o600).unwrap();
        let parent = lock.parent().unwrap();
        crate::change_mode(parent, 0o770).unwrap();
        assert_eq!(inspect(root.path()), Some(PackWriter::Unknown));
        crate::change_mode(parent, 0o700).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "fixture for a second directory entry"
        )]
        fs::hard_link(&lock, root.path().join("alias")).unwrap();
        assert_eq!(inspect(root.path()), Some(PackWriter::Unknown));
    }
}
