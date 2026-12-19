//! Inspect the outer file lock without making a claim on the pack.
//! A PID is local to a namespace, so no observation authorizes an unlink.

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
    /// No such PID exists in this caller's namespace.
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

fn trusted(meta: &fs::Metadata, uid: u32) -> bool {
    meta.is_file()
        && meta.uid() == uid
        && meta.nlink() == 1
        && meta.mode() & 0o022 == 0
        && (2..=11).contains(&meta.len())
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
    file.take(12).read_to_string(&mut payload).ok()?;
    let pid = payload.strip_suffix('\n')?.parse::<i32>().ok()?;
    if pid <= 0 || payload != format!("{pid}\n") {
        return None;
    }
    // SAFETY: signal zero tests existence without delivering a signal.
    if unsafe { libc::kill(pid, 0) } == 0 {
        return Some(PackWriter::Present { pid });
    }
    match std::io::Error::last_os_error().raw_os_error()? {
        libc::EPERM => Some(PackWriter::Present { pid }),
        libc::ESRCH => Some(PackWriter::AbsentLocally {
            pid,
            device: opened.dev(),
            inode: opened.ino(),
        }),
        _ => None,
    }
}
