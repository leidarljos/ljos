//! Authenticated, git-free tracker write log over `stackhands/rfc9162`
//! (`rfc9162`, `rfc9162-tiles`, `rfc9162-log`) with periodic lock-coalesced
//! asynchronous batched git commits.
//!
//! When `LJOS_TRACKER_GIT` is set to `log` (or aliases `async`, `rfc9162`,
//! `sidecar`), tracker mutations (`file`, `claim`, `note`, `vote`, `finish`,
//! `seal`, etc.) avoid synchronous `git` subprocesses on the hot path.
//! Instead, each written tracker file is stored content-addressed inside a
//! single-file `rfc9162_tiles::PackStore` (`.sidecar/pack`, kept out of
//! `git status` via `.git/info/exclude`, and directly readable by
//! `stackhands/rfc9162`'s `rfc9162-sidecar --dir <tracker_root>`) as an
//! RFC 9162 Merkle-tree leaf via `rfc9162_log::Sidecar`.
//!
//! Periodically -- once `LJOS_TRACKER_GIT_MAX_WRITES` writes accumulate or
//! `LJOS_TRACKER_GIT_INTERVAL_SECS` elapse since the first unflushed write,
//! or on explicit `ljos tracker flush` / `ljos sync` -- a single coalesced
//! flush seals the unsealed tail, signs a C2SP `tlog-checkpoint` note using
//! this host's Ed25519 key, optionally compacts the pack, and (when the
//! tracker sits in a git checkout) lands all unflushed tracker paths in one
//! batched git commit annotated with `RFC9162-*` trailers.

mod ledger;
mod pack_writer;
#[cfg(test)]
mod recovery_tests;
mod writer_tiles;

pub use pack_writer::PackWriter;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, OpenOptions};
use std::io::Write as _;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::AsRawFd;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU32, Ordering};

use anyhow::{anyhow, bail, Context, Result};
use ed25519_dalek::SigningKey;
use rfc9162_log::sidecar::sidecar_keys;
use rfc9162_log::store::{tiles_keys, Index, MANIFEST_MAGIC};
use rfc9162_log::{Change, Op, Sidecar};
use rfc9162_tiles::checkpoint::{self, Checkpoint, Note, Signer, Verifier};
use rfc9162_tiles::layout::{PUBLISH_LOCK, TREE_STATE_LOCK};
use rfc9162_tiles::log::{Reader, TreeState};
use rfc9162_tiles::{PackStore, TileStore};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
    ballot_sig, commit_paths, flock_ex_retry, git_ok_stdout, host_key_path, ledger_issue_file,
    program, settle_ledger_file, stamp_seat_logbook, stamp_write_seats, sweep_tracker_temps,
    tracker_commit_lock, tracker_place, tracker_push, tracker_seat, tracker_sync, tracker_tmp,
    unix_now, unmarked_issues_path, PathCommit,
};

/// Standard `stackhands/rfc9162` sidecar directory beside the tracker root
/// (directly readable by `rfc9162-sidecar --dir <tracker_root>`).
pub const SIDECAR_DIR: &str = ".sidecar";
/// Single-file RFC 9162 packed tile store holding tracker sidecar history.
pub const TRACKER_PACK_FILE: &str = ".sidecar/pack";
/// Exclusive `flock` file serializing `Sidecar::open` writers across concurrent processes.
pub const TRACKER_PACK_LOCK: &str = ".sidecar/ljos-pack.lock";
/// JSON coordination state tracking unflushed writes and flush history.
pub const TRACKER_STATE_FILE: &str = ".sidecar/ljos-state.json";
/// Exclusive `flock` file protecting reads/writes of [`TRACKER_STATE_FILE`].
pub const TRACKER_STATE_LOCK: &str = ".sidecar/ljos-state.lock";
/// Exclusive `flock` file coalescing concurrent flushers to at most one.
pub const TRACKER_FLUSH_LOCK: &str = ".sidecar/ljos-flush.lock";
/// Latest C2SP signed `tlog-checkpoint` note text.
pub const TRACKER_CHECKPOINT_FILE: &str = ".sidecar/checkpoint.note";
/// Bytes a hot-path write spilled while `.sidecar/ljos-pack.lock` was busy.
const PENDING_DIR: &str = ".sidecar/pending";

/// Default interval (seconds) between automatic async git flushes.
pub const DEFAULT_FLUSH_INTERVAL_SECS: u64 = 300;
/// Default number of unflushed tracker writes before triggering an async git flush.
pub const DEFAULT_FLUSH_MAX_WRITES: u64 = 25;
/// Keep commit bodies bounded independently of the number of unsettled writes.
const MAX_SUMMARY_OPS: usize = 64;
/// Pack auto-compaction floor (1 MiB) to avoid rewriting small packs.
const AUTO_COMPACT_MIN_BYTES: u64 = 1024 * 1024;

/// `.git/info/exclude` pattern owned by the `stackhands/rfc9162` sidecar.
pub const EXCLUDE_PATTERNS: &[&str] = &[".sidecar/"];

/// Whether a raw `LJOS_TRACKER_GIT` value selects RFC 9162 sidecar log mode.
#[must_use]
pub fn is_log_mode_value(value: Option<&str>) -> bool {
    let Some(raw) = value else {
        return false;
    };
    matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "log" | "async" | "rfc9162" | "sidecar"
    )
}

/// Effective tracker git mode: `LJOS_TRACKER_GIT` when set and non-empty,
/// else top-level `tracker_git = "..."` in `$XDG_CONFIG_HOME/ljos/ljos.toml`
/// (or `~/.config/ljos/ljos.toml`), else empty string (default `push` mode).
#[must_use]
pub fn effective_tracker_git_mode() -> String {
    if let Ok(raw) = std::env::var("LJOS_TRACKER_GIT") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    let Some(base) = crate::config_base() else {
        return String::new();
    };
    let path = base.join("ljos").join("ljos.toml");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return String::new();
    };
    let Ok(table) = toml::from_str::<toml::Table>(&text) else {
        return String::new();
    };
    table
        .get("tracker_git")
        .and_then(toml::Value::as_str)
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

/// Whether `LJOS_TRACKER_GIT` (or `tracker_git` in `ljos.toml`) currently
/// selects RFC 9162 sidecar log mode.
#[must_use]
pub fn is_log_mode() -> bool {
    is_log_mode_value(Some(&effective_tracker_git_mode()))
}

/// Interval in seconds before the first unflushed write triggers an async git
/// flush. `0` disables the time trigger.
#[must_use]
pub fn flush_interval_secs() -> u64 {
    flush_interval_counted(
        std::env::var("LJOS_TRACKER_GIT_INTERVAL_SECS")
            .ok()
            .as_deref(),
    )
    .value()
}

/// `LJOS_TRACKER_GIT_INTERVAL_SECS` as seconds. Other text stays at the default.
/// `0` is kept.
#[must_use]
pub(crate) fn flush_interval_counted(raw: Option<&str>) -> crate::Counted {
    crate::counted_u64(raw, DEFAULT_FLUSH_INTERVAL_SECS)
}

/// Number of unflushed writes that trigger an async git flush. `0` disables
/// the write-count trigger.
#[must_use]
pub fn flush_max_writes() -> u64 {
    flush_writes_counted(std::env::var("LJOS_TRACKER_GIT_MAX_WRITES").ok().as_deref()).value()
}

/// `LJOS_TRACKER_GIT_MAX_WRITES` as a count. Other text stays at the default.
/// `0` is kept.
#[must_use]
pub(crate) fn flush_writes_counted(raw: Option<&str>) -> crate::Counted {
    crate::counted_u64(raw, DEFAULT_FLUSH_MAX_WRITES)
}

/// Whether periodic flushes push after committing (`LJOS_TRACKER_GIT_PUSH`,
/// enabled by default unless set to `0`/`false`/`off`/`no`).
#[must_use]
pub fn push_enabled() -> bool {
    match std::env::var("LJOS_TRACKER_GIT_PUSH") {
        Ok(raw) => !matches!(
            raw.trim().to_ascii_lowercase().as_str(),
            "0" | "false" | "off" | "no"
        ),
        Err(_) => true,
    }
}

/// One unflushed tracker write recorded in `.sidecar/ljos-state.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingWrite {
    /// Root-relative `/`-separated path recorded in the sidecar.
    pub path: String,
    /// Ticket id affected by the write.
    pub issue: String,
    /// Action verb (`filed`, `claimed`, `noted`, `finished`, etc.).
    pub verb: String,
    /// Seat name that performed the write.
    pub seat: String,
    /// RFC 9162 log leaf index of this change.
    pub log_index: u64,
    /// Unix timestamp in seconds when recorded.
    pub unix_ts: u64,
}

/// Persistent sidecar coordination state stored atomically at `.sidecar/ljos-state.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackerLogState {
    /// State schema version (currently `1`).
    #[serde(default = "default_state_version")]
    pub version: u8,
    /// Number of tracker write operations recorded since the last git flush.
    #[serde(default)]
    pub unflushed_writes: u64,
    /// Unix timestamp of the oldest currently unflushed write, if any.
    #[serde(default)]
    pub first_unflushed_at: Option<u64>,
    /// Root-relative paths modified since the last git flush.
    #[serde(default)]
    pub unflushed_paths: BTreeSet<String>,
    /// Unsettled writes, keyed by their log index for receipt replay.
    #[serde(default)]
    pub unflushed_ops: Vec<PendingWrite>,
    /// Latest RFC 9162 tree size written to the pack.
    #[serde(default)]
    pub last_log_size: u64,
    /// Hex-encoded RFC 9162 Merkle root at `last_log_size`.
    #[serde(default)]
    pub last_log_root: String,
    /// Tree size covered by the last signed C2SP checkpoint.
    #[serde(default)]
    pub last_checkpoint_size: u64,
    /// Hex-encoded Merkle root of the last signed C2SP checkpoint.
    #[serde(default)]
    pub last_checkpoint_root: String,
    /// Origin string of the last signed C2SP checkpoint.
    #[serde(default)]
    pub last_checkpoint_origin: Option<String>,
    /// C2SP verifier key line (`<name>+<keyid>+<b64>`) for offline verification.
    #[serde(default)]
    pub last_checkpoint_verifier: Option<String>,
    /// Unix timestamp of the last successful git batch flush (`0` if never flushed).
    #[serde(default)]
    pub last_git_flush_at: u64,
    /// RFC 9162 tree size at the last successful git batch flush.
    #[serde(default)]
    pub last_git_flush_size: u64,
    /// Hex-encoded RFC 9162 Merkle root at the last successful git batch flush.
    #[serde(default)]
    pub last_git_flush_root: String,
    /// Short git commit hash created by the last successful git batch flush.
    #[serde(default)]
    pub last_git_commit: Option<String>,
    /// Most recent flush error, cleared on the next successful flush.
    #[serde(default)]
    pub last_flush_error: Option<String>,
}

const fn default_state_version() -> u8 {
    1
}

/// Options controlling [`flush_tracker_log`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlushOptions {
    /// Push the git checkout after committing when a safe remote exists.
    pub push: bool,
    /// Force compaction of `.sidecar/pack` even below the auto threshold.
    pub compact: bool,
    /// Seal and checkpoint even when `unflushed_paths` is empty.
    pub force: bool,
    /// Non-blocking lock acquisition: exit cleanly if another flush holds the lock.
    pub background: bool,
    /// Skip git commit/push even inside a git checkout (seal + checkpoint only).
    pub no_git: bool,
}

impl Default for FlushOptions {
    fn default() -> Self {
        Self {
            push: push_enabled(),
            compact: false,
            force: false,
            background: false,
            no_git: false,
        }
    }
}

/// Outcome returned by [`flush_tracker_log`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlushReport {
    /// Tracker root directory that was flushed.
    pub root: String,
    /// Whether the flush was skipped because another flusher held the lock or nothing was pending.
    pub skipped: bool,
    /// RFC 9162 tree size after sealing.
    pub log_size: u64,
    /// Hex-encoded RFC 9162 Merkle root after sealing.
    pub log_root: String,
    /// Origin of the signed C2SP checkpoint, if signed.
    pub checkpoint_origin: Option<String>,
    /// C2SP verifier key line, if signed.
    pub checkpoint_verifier: Option<String>,
    /// Number of unique paths included in the git batch commit.
    pub committed_paths: usize,
    /// Number of tracker write operations settled by this flush.
    pub committed_writes: u64,
    /// Short git commit hash if a git commit was created.
    pub git_commit: Option<String>,
    /// Whether a git push succeeded.
    pub pushed: bool,
    /// `(before_bytes, after_bytes)` if `.sidecar/pack` was compacted.
    pub compacted: Option<(u64, u64)>,
    /// Human-readable status line.
    pub message: String,
}

/// Read-only status snapshot returned by [`status`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackerLogStatus {
    /// Resolved tracker root directory.
    pub root: String,
    /// Active `LJOS_TRACKER_GIT` mode string (`""` when unset).
    pub mode: String,
    /// Whether RFC 9162 sidecar log mode is currently active.
    pub log_mode_active: bool,
    /// Whether `root` sits inside a git checkout.
    pub git_checkout: bool,
    /// Path to `.sidecar/pack`.
    pub pack_path: String,
    /// Whether `.sidecar/pack` exists on disk.
    pub pack_exists: bool,
    /// Local file lock observation. A missing field is an idle pack or an older producer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pack_writer: Option<PackWriter>,
    /// Size of `.sidecar/pack` in bytes.
    pub pack_bytes: u64,
    /// Current RFC 9162 tree size read from the pack (or state fallback).
    pub log_size: u64,
    /// Current hex-encoded RFC 9162 Merkle root.
    pub log_root: String,
    /// Number of unflushed tracker writes awaiting a git batch commit.
    pub unflushed_writes: u64,
    /// Root-relative paths currently awaiting a git batch commit.
    pub unflushed_paths: Vec<String>,
    /// Seconds since the oldest unflushed write, if any.
    pub oldest_unflushed_age_secs: Option<u64>,
    /// Configured flush interval in seconds.
    pub flush_interval_secs: u64,
    /// Configured unflushed-write flush threshold.
    pub flush_max_writes: u64,
    /// Last signed C2SP checkpoint size.
    pub last_checkpoint_size: u64,
    /// Last signed C2SP checkpoint origin.
    pub last_checkpoint_origin: Option<String>,
    /// Last signed C2SP checkpoint verifier line.
    pub last_checkpoint_verifier: Option<String>,
    /// Unix timestamp of the last git flush (`0` if none).
    pub last_git_flush_at: u64,
    /// Tree size at the last git flush.
    pub last_git_flush_size: u64,
    /// Short commit hash of the last git flush.
    pub last_git_commit: Option<String>,
    /// Last recorded flush error, if any.
    pub last_flush_error: Option<String>,
}

/// One decoded sidecar log entry returned by [`read_log`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackerLogEntry {
    /// RFC 9162 leaf index in `.sidecar/pack`.
    pub index: u64,
    /// Sidecar operation (`put`, `delete`, `checkpoint`).
    pub op: String,
    /// Root-relative path of the tracker file.
    pub path: String,
    /// SHA-256 hex digest of the stored blob (for `put`).
    pub blob: Option<String>,
    /// Byte length of the stored blob (for `put`).
    pub size: Option<u64>,
    /// Metadata recorded with the write (`seat`, `issues`, `verbs`, `ts`, `host`).
    pub meta: BTreeMap<String, String>,
}

/// Cryptographic verification report returned by [`verify`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifyReport {
    /// Verified tracker root directory.
    pub root: String,
    /// Whether every applicable cryptographic check succeeded.
    pub ok: bool,
    /// Current RFC 9162 tree size in the pack.
    pub tree_size: u64,
    /// Current hex-encoded RFC 9162 Merkle root.
    pub tree_root: String,
    /// Whether the C2SP signed checkpoint note verified against its verifier key.
    pub checkpoint_verified: bool,
    /// Tree size covered by the verified C2SP checkpoint, if present.
    pub checkpoint_size: Option<u64>,
    /// Whether RFC 9162 consistency proof verified between the last git-flushed
    /// (or checkpointed) tree and the current pack tree.
    pub consistency_verified: bool,
    /// Number of sidecar entries whose RFC 9162 inclusion proofs verified.
    pub entries_checked: u64,
    /// Number of content-addressed blobs whose SHA-256 digests verified.
    pub blobs_checked: u64,
    /// List of verification failures (empty when `ok` is `true`).
    pub errors: Vec<String>,
}

/// Advisory file lock backed by `flock(2)`.
struct FileLock(File);

impl FileLock {
    fn acquire(path: &Path, nonblocking: bool) -> std::io::Result<Option<Self>> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "opens a sidecar lock file that is not a git hook"
        )]
        let file = OpenOptions::new()
            .create(true)
            .read(true)
            .append(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)?;
        if nonblocking {
            // SAFETY: non-blocking advisory flock on an open descriptor owned by `file`.
            let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
            if rc == 0 {
                Ok(Some(Self(file)))
            } else {
                let err = std::io::Error::last_os_error();
                if err.kind() == std::io::ErrorKind::WouldBlock
                    || err.raw_os_error() == Some(libc::EWOULDBLOCK)
                    || err.raw_os_error() == Some(libc::EAGAIN)
                {
                    Ok(None)
                } else {
                    Err(err)
                }
            }
        } else if flock_ex_retry(file.as_raw_fd()) {
            Ok(Some(Self(file)))
        } else {
            Err(std::io::Error::last_os_error())
        }
    }
}

/// Resolve the tracker root directory for `path` without spawning `git`.
#[must_use]
pub fn resolve_tracker_root(path: &Path) -> PathBuf {
    let start = if path.is_dir() {
        path.to_path_buf()
    } else {
        path.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."))
    };
    let abs_start = canonical_or_abs(&start);

    // 1. Respect configured ISSUE_ROOT / VISSUE_ROOT when `path` lies inside it.
    for var in ["ISSUE_ROOT", "VISSUE_ROOT"] {
        if let Some(raw) = std::env::var_os(var).filter(|v| !v.is_empty()) {
            let root = canonical_or_abs(Path::new(&raw));
            if abs_start.starts_with(&root) {
                return root;
            }
        }
    }

    // 2. Walk ancestors looking for `.git`, `.sidecar/pack`, or `vissue.toml`.
    let mut best_vissue: Option<PathBuf> = None;
    let mut cursor = Some(abs_start.as_path());
    while let Some(dir) = cursor {
        if dir.join(".git").exists() {
            return dir.to_path_buf();
        }
        if dir.join(TRACKER_PACK_FILE).is_file() || dir.join(TRACKER_STATE_FILE).is_file() {
            return dir.to_path_buf();
        }
        if best_vissue.is_none() && dir.join("vissue.toml").is_file() {
            best_vissue = Some(dir.to_path_buf());
        }
        cursor = dir.parent();
    }
    if let Some(dir) = best_vissue {
        return dir;
    }

    // 3. Fall back to vissue layout root if `path` sits inside it, else `abs_start`.
    if let Ok(layout) = vissue_core::Layout::resolve(None, None) {
        let root = canonical_or_abs(layout.root());
        if abs_start.starts_with(&root) {
            return root;
        }
    }
    abs_start
}

/// Resolve the active tracker root for CLI subcommands (`ljos tracker ...`).
///
/// # Errors
///
/// Returns an error if no tracker root can be determined.
pub fn active_tracker_root(explicit: Option<&Path>) -> Result<PathBuf> {
    if let Some(root) = explicit {
        return Ok(canonical_or_abs(root));
    }
    for var in ["ISSUE_ROOT", "VISSUE_ROOT"] {
        if let Some(raw) = std::env::var_os(var).filter(|v| !v.is_empty()) {
            return Ok(canonical_or_abs(Path::new(&raw)));
        }
    }
    if let Ok(layout) = vissue_core::Layout::resolve(None, None) {
        return Ok(canonical_or_abs(layout.root()));
    }
    let cwd = std::env::current_dir().context("resolve current directory")?;
    Ok(resolve_tracker_root(&cwd))
}

fn canonical_or_abs(path: &Path) -> PathBuf {
    if let Ok(canon) = std::fs::canonicalize(path) {
        return canon;
    }
    if path.is_absolute() {
        return path.to_path_buf();
    }
    std::env::current_dir()
        .map(|cwd| cwd.join(path))
        .unwrap_or_else(|_| path.to_path_buf())
}

/// Fast, subprocess-free detection of the git common dir for `root`.
#[must_use]
pub fn git_common_dir_fast(root: &Path) -> Option<PathBuf> {
    let dot_git = root.join(".git");
    if dot_git.is_dir() {
        return Some(dot_git);
    }
    if dot_git.is_file() {
        let text = std::fs::read_to_string(&dot_git).ok()?;
        let line = text.lines().next()?.trim();
        let raw = line.strip_prefix("gitdir:")?.trim();
        if raw.is_empty() {
            return None;
        }
        let git_dir = if Path::new(raw).is_absolute() {
            PathBuf::from(raw)
        } else {
            root.join(raw)
        };
        if let Ok(common_text) = std::fs::read_to_string(git_dir.join("commondir")) {
            let rel = common_text.trim();
            if !rel.is_empty() {
                let common = if Path::new(rel).is_absolute() {
                    PathBuf::from(rel)
                } else {
                    git_dir.join(rel)
                };
                return Some(common);
            }
        }
        return Some(git_dir);
    }
    None
}

/// Whether `root` is a git working tree (detected without spawning `git`).
#[must_use]
pub fn is_git_checkout(root: &Path) -> bool {
    git_common_dir_fast(root).is_some()
}

/// Ensure `.sidecar/` is listed in `.git/info/exclude`.
pub fn ensure_excluded(root: &Path) {
    let Some(common) = git_common_dir_fast(root) else {
        return;
    };
    let exclude = common.join("info").join("exclude");
    let text = std::fs::read_to_string(&exclude).unwrap_or_default();
    let mut missing = Vec::new();
    for name in EXCLUDE_PATTERNS {
        let line = format!("/{name}");
        if !text.lines().any(|existing| existing.trim() == line) {
            missing.push(line);
        }
    }
    if missing.is_empty() {
        return;
    }
    let _ = std::fs::create_dir_all(common.join("info"));
    #[expect(
        clippy::disallowed_methods,
        reason = "appends sidecar exclude lines to git info/exclude, not a git hook"
    )]
    let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&exclude) else {
        return;
    };
    let mut gap = if text.is_empty() || text.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    for line in missing {
        let _ = writeln!(file, "{gap}{line}");
        gap = "";
    }
}

/// Normalize a path relative to `root` into a clean `/`-separated sidecar path.
fn relative_sidecar_path(root: &Path, path: &Path) -> Option<String> {
    let candidate = if path.is_absolute() {
        canonical_or_abs(path)
    } else {
        canonical_or_abs(&root.join(path))
    };
    let rel = candidate
        .strip_prefix(root)
        .or_else(|_| path.strip_prefix(root))
        .ok()?;
    let mut parts = Vec::new();
    for comp in rel.components() {
        match comp {
            Component::Normal(seg) => {
                let s = seg.to_str()?;
                if s.is_empty() || s == "." || s == ".." {
                    return None;
                }
                parts.push(s);
            }
            Component::CurDir => {}
            Component::RootDir | Component::Prefix(_) | Component::ParentDir => return None,
        }
    }
    if parts.is_empty() {
        return None;
    }
    let joined = parts.join("/");
    if is_sidecar_internal_path(&joined) {
        return None;
    }
    Some(joined)
}

fn is_sidecar_internal_path(rel: &str) -> bool {
    rel == SIDECAR_DIR
        || rel.starts_with(".sidecar/")
        || rel.starts_with(".ljos-tracker.")
        || rel.starts_with(".ljos-commit.")
        || rel == ".git"
        || rel.starts_with(".git/")
}

/// Read `.sidecar/ljos-state.json` cleanly, defaulting when missing or corrupt.
#[must_use]
pub fn read_state(root: &Path) -> TrackerLogState {
    try_read_state(root).unwrap_or_else(|_| empty_state())
}

fn empty_state() -> TrackerLogState {
    TrackerLogState {
        version: 1,
        ..TrackerLogState::default()
    }
}

fn try_read_state(root: &Path) -> std::io::Result<TrackerLogState> {
    Ok(read_stored_state(root)?.unwrap_or_else(empty_state))
}

fn read_stored_state(root: &Path) -> std::io::Result<Option<TrackerLogState>> {
    let path = root.join(TRACKER_STATE_FILE);
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err),
    };
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))
}

fn write_state(root: &Path, state: &TrackerLogState) -> std::io::Result<()> {
    let state_path = root.join(TRACKER_STATE_FILE);
    if let Some(parent) = state_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(state)
        .map_err(|err| std::io::Error::other(format!("encode tracker log state: {err}")))?;
    tracker_tmp::replace_file(&state_path, &format!("{json}\n"))
}

/// Collect regular files under a directory (such as a `.sealed` ticket dir)
/// sorted deterministically.
fn collect_files_in_target(target: &Path, out: &mut Vec<PathBuf>) {
    if target.is_dir() {
        let Ok(entries) = std::fs::read_dir(target) else {
            return;
        };
        let mut children: Vec<PathBuf> = entries
            .filter_map(std::result::Result::ok)
            .map(|e| e.path())
            .collect();
        children.sort();
        for child in children {
            if child.is_dir() {
                collect_files_in_target(&child, out);
            } else if child.is_file() {
                out.push(child);
            }
        }
    } else {
        out.push(target.to_path_buf());
    }
}

/// Hot-path tracker persistence in RFC 9162 sidecar mode (`LJOS_TRACKER_GIT=log`).
///
/// Never spawns `git` on the hot path. Stamps seat logbook lines, records
/// content-addressed blobs and Merkle leaves into `.sidecar/pack`,
/// updates `.sidecar/ljos-state.json`, and triggers a lock-coalesced detached
/// background git flush once the configured write count or time interval is
/// reached.
pub fn record_writes(
    path: &Path,
    writes: &[(String, String)],
    also: &[String],
    others: &[(PathBuf, Vec<(String, String)>)],
) -> String {
    sweep_tracker_temps(path);
    let unsettled = path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.contains("%2F"));
    let settled = if unsettled {
        settle_ledger_file(path)
    } else {
        path.to_path_buf()
    };
    let root = resolve_tracker_root(&settled);
    if !tracker_place::inside_in_repo_tracker(&settled) {
        if let Some(repo) = tracker_place::product_checkout(&root) {
            return format!("{}\n", tracker_place::product_write_refusal(&repo));
        }
    }

    ensure_excluded(&root);

    // Stamp seat logbook lines onto ledger/board files before hashing bytes.
    let seat = tracker_seat();
    let mut primary_targets: Vec<(PathBuf, Vec<(String, String)>)> = Vec::new();
    if vissue_core::ledger::is_ledger(&settled) && !writes.is_empty() {
        for write in writes {
            let file = ledger_issue_file(&settled, &write.0).unwrap_or_else(|| settled.clone());
            match primary_targets.iter_mut().find(|(seen, _)| *seen == file) {
                Some((_, list)) => list.push(write.clone()),
                None => primary_targets.push((file, vec![write.clone()])),
            }
        }
    } else {
        primary_targets.push((settled.clone(), writes.to_vec()));
    }

    for (target, list) in &primary_targets {
        stamp_write_seats(target, list);
    }
    for (other, list) in others {
        for (issue, verb) in list {
            stamp_seat_logbook(other, issue, verb, &seat);
        }
    }

    // Build deduplicated list of (rel_path, abs_path, associated writes).
    let mut entries_to_log: BTreeMap<String, (PathBuf, Vec<(String, String)>)> = BTreeMap::new();
    for (target, list) in primary_targets.into_iter().chain(others.iter().cloned()) {
        let mut expanded = Vec::new();
        collect_files_in_target(&target, &mut expanded);
        for file in expanded {
            if let Some(rel) = relative_sidecar_path(&root, &file) {
                let slot = entries_to_log
                    .entry(rel)
                    .or_insert_with(|| (file.clone(), Vec::new()));
                for item in &list {
                    if !slot.1.contains(item) {
                        slot.1.push(item.clone());
                    }
                }
            }
        }
    }
    for extra in also {
        let extra_path = root.join(extra);
        let mut expanded = Vec::new();
        collect_files_in_target(&extra_path, &mut expanded);
        for file in expanded {
            if let Some(rel) = relative_sidecar_path(&root, &file) {
                entries_to_log
                    .entry(rel)
                    .or_insert_with(|| (file.clone(), Vec::new()));
            }
        }
    }

    if entries_to_log.is_empty() {
        return "tracker git: nothing to commit\n".into();
    }

    let now = unix_now();
    // Persist each receipt before opening the pack. An interrupted append
    // and a busy writer use the same deduplicated replay path.
    if let Err(err) = queue_pending(&root, &entries_to_log, &seat, now) {
        return format!("tracker git: the write could not be queued: {err}\n");
    }
    let recorded_paths: Vec<String> = entries_to_log.keys().cloned().collect();
    let queue = |reason: &str| {
        let summary = summarize_writes(writes, others, &recorded_paths);
        format!("tracker git: queued {summary} in rfc9162 sidecar pending ({reason})\n")
    };
    let pack_lock = match FileLock::acquire(&root.join(TRACKER_PACK_LOCK), true) {
        Ok(Some(guard)) => guard,
        Ok(None) => return queue("pack lock busy"),
        Err(err) => return queue(&format!("sidecar pack lock failed: {err}")),
    };
    let store = match pack_writer::open(&root, &pack_lock) {
        Ok(store) => writer_tiles::WriterTiles::new(store),
        Err(err) => return queue(&format!("sidecar pack open failed: {err}")),
    };
    let mut sidecar = match open_sidecar_recovering_stale_lock(&store) {
        Ok(sidecar) => sidecar,
        Err(err) => return queue(&format!("sidecar open failed: {err}")),
    };
    let drained = match drain_pending(&root, &store, &mut sidecar) {
        Ok(ops) => ops,
        Err(err) => return queue(&format!("pending drain failed: {err}")),
    };
    let log_size = sidecar.size();
    let root_hex = rfc9162::hex(&sidecar.root());
    drop(sidecar);
    drop(store);
    // Keep appenders serialized until both the pack and its pending path index
    // are durable. Git never runs under either of these locks.
    let state = match remember_writes(&root, &drained.ops, log_size, &root_hex) {
        Ok(state) => state,
        Err(err) => return queue(&format!("persist tracker write state: {err}")),
    };
    if let Err(err) = acknowledge_pending(drained.files) {
        return format!("tracker git: logged writes but pending acknowledgement failed: {err}\n");
    }
    drop(pack_lock);
    let unflushed_writes = state.unflushed_writes;
    let first_unflushed_at = state.first_unflushed_at;
    let max_writes = flush_max_writes();
    let interval = flush_interval_secs();
    let count_due = max_writes > 0 && unflushed_writes >= max_writes;
    let time_due = interval > 0
        && first_unflushed_at.is_some_and(|first| now.saturating_sub(first) >= interval);
    let no_spawn = std::env::var("LJOS_TRACKER_GIT_NO_SPAWN").ok().as_deref() == Some("1");
    let in_git = is_git_checkout(&root);
    let flush_scheduled = if !no_spawn && in_git && (count_due || time_due) {
        maybe_spawn_background_flush(&root)
    } else {
        false
    };
    let push_on = push_enabled();
    let push_check = if flush_scheduled && push_on {
        Some(check_safe_push(&root, PushLookup::LocalOnly))
    } else {
        None
    };

    let summary = summarize_writes(writes, others, &recorded_paths);
    let short_root = &root_hex[..8.min(root_hex.len())];
    let suffix = record_writes_status(in_git, flush_scheduled, push_on, push_check.as_ref());
    let detail = format!("size={log_size}, root={short_root}, {unflushed_writes} unflushed");
    format!("tracker git: logged {summary} in rfc9162 sidecar ({detail}{suffix})\n")
}

enum SafePushCheck {
    Eligible(tracker_sync::PushDestination),
    NoRemote,
    TargetNotOriginDefault,
    NonTrackerUnpushed,
    /// Only the remote knows `origin`'s default branch; the flush asks it.
    Unresolved,
}

/// How [`check_safe_push`] may learn `origin`'s default branch.
#[derive(Clone, Copy)]
enum PushLookup {
    /// Ask the remote when the checkout has not recorded it.
    AskRemote,
    /// Local refs only. The write path takes this, so a write never waits
    /// on the network.
    LocalOnly,
}

/// Check whether background flush can safely push tracker commits.
fn check_safe_push(root: &Path, lookup: PushLookup) -> SafePushCheck {
    let has_remote = git_ok_stdout(root, &["remote"])
        .is_some_and(|text| text.lines().any(|line| !line.trim().is_empty()));
    if !has_remote {
        return SafePushCheck::NoRemote;
    }
    let destination = match lookup {
        PushLookup::AskRemote => tracker_sync::safe_push_destination(root),
        PushLookup::LocalOnly => match tracker_sync::local_push_destination(root) {
            tracker_sync::LocalPushDestination::Found(destination) => Some(destination),
            tracker_sync::LocalPushDestination::NotOriginDefault => None,
            tracker_sync::LocalPushDestination::Unrecorded => return SafePushCheck::Unresolved,
        },
    };
    let Some(destination) = destination else {
        return SafePushCheck::TargetNotOriginDefault;
    };
    if !tracker_sync::non_tracker_unpushed_paths(root, &destination).is_empty() {
        return SafePushCheck::NonTrackerUnpushed;
    }
    SafePushCheck::Eligible(destination)
}

fn record_writes_status(
    in_git: bool,
    flush_scheduled: bool,
    push_on: bool,
    push_check: Option<&SafePushCheck>,
) -> &'static str {
    if !in_git {
        return concat!(
            "; sans-git sidecar; saved locally only; ",
            "other machines: not visible (no git checkout)",
        );
    }
    if !flush_scheduled {
        return concat!(
            "; saved locally in sidecar (git commit pending); ",
            "other machines: not visible until `ljos tracker flush` or `ljos sync`",
        );
    }
    if !push_on {
        return concat!(
            "; saved locally in sidecar; background local git commit scheduled; ",
            "other machines: not visible (LJOS_TRACKER_GIT_PUSH is off)",
        );
    }
    match push_check {
        Some(SafePushCheck::Eligible(_)) => concat!(
            "; saved locally in sidecar; background git commit and push scheduled; ",
            "other machines: not visible until flush finishes",
        ),
        Some(SafePushCheck::TargetNotOriginDefault) => concat!(
            "; saved locally in sidecar; background local git commit scheduled; ",
            "push skipped (push target is not origin default branch); ",
            "other machines: not visible",
        ),
        Some(SafePushCheck::NonTrackerUnpushed) => concat!(
            "; saved locally in sidecar; background local git commit scheduled; ",
            "push skipped (unpushed non-tracker commits); ",
            "other machines: not visible",
        ),
        Some(SafePushCheck::Unresolved) => concat!(
            "; saved locally in sidecar; background git commit scheduled; ",
            "push follows if origin's default branch is the push target; ",
            "other machines: not visible until flush finishes",
        ),
        Some(SafePushCheck::NoRemote) | None => concat!(
            "; saved locally in sidecar; background local git commit scheduled; ",
            "other machines: not visible (no git remote)",
        ),
    }
}

fn summarize_writes(
    writes: &[(String, String)],
    others: &[(PathBuf, Vec<(String, String)>)],
    paths: &[String],
) -> String {
    let mut parts: Vec<String> = writes
        .iter()
        .map(|(issue, verb)| format!("{issue} {verb}"))
        .collect();
    for (_, list) in others {
        for (issue, verb) in list {
            parts.push(format!("{issue} {verb}"));
        }
    }
    if parts.is_empty() {
        return format!("{} path(s)", paths.len());
    }
    if parts.len() <= 3 {
        parts.join(", ")
    } else {
        format!("{} with {} more", parts[0], parts.len() - 1)
    }
}

/// Spawn at most one detached `ljos tracker flush --root ROOT --background --quiet`
/// if no other flusher currently holds `.sidecar/ljos-flush.lock`.
fn maybe_spawn_background_flush(root: &Path) -> bool {
    let lock_path = root.join(TRACKER_FLUSH_LOCK);
    match FileLock::acquire(&lock_path, true) {
        Ok(Some(guard)) => {
            // Release immediately before spawning so the child can take the lock.
            drop(guard);
        }
        Ok(None) | Err(_) => return false,
    }
    spawn_background_flush(root).is_ok()
}

fn resolve_ljos_exe() -> std::io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    if exe.file_stem().and_then(|s| s.to_str()) == Some("ljos") {
        return Ok(exe);
    }
    let bin_name = format!("ljos{}", std::env::consts::EXE_SUFFIX);
    if let Some(parent) = exe.parent() {
        let sibling = parent.join(&bin_name);
        if sibling.is_file() {
            return Ok(sibling);
        }
        if parent.file_name().and_then(|n| n.to_str()) == Some("deps") {
            if let Some(grandparent) = parent.parent() {
                let candidate = grandparent.join(&bin_name);
                if candidate.is_file() {
                    return Ok(candidate);
                }
            }
        }
    }
    which::which("ljos").map_err(|err| std::io::Error::new(std::io::ErrorKind::NotFound, err))
}

fn spawn_background_flush(root: &Path) -> std::io::Result<()> {
    let exe = resolve_ljos_exe()?;
    let mut cmd = program(exe).map_err(std::io::Error::other)?;
    cmd.args(["tracker", "flush", "--root"])
        .arg(root)
        .args(["--background", "--quiet"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    crate::background::spawn(&mut cmd)
}

/// Load or create an Ed25519 signing key for C2SP checkpoints.
///
/// Order: explicit `LJOS_TRACKER_LOG_KEY` (created mode `0600` if absent),
/// then `host_key_path()` (`DEEDAR_HOST_SIGNING_KEY` or
/// `~/.config/deedar/host.key`), then seat ballot key, then
/// `$XDG_CONFIG_HOME/ljos/tracker-log.key` (created mode `0600` on first use,
/// never stored inside the tracker directory).
fn load_or_create_checkpoint_signer(root: &Path) -> Result<(Signer, String)> {
    let origin = checkpoint_origin(root);
    if let Some(override_path) = std::env::var_os("LJOS_TRACKER_LOG_KEY").filter(|v| !v.is_empty())
    {
        let key_path = PathBuf::from(override_path);
        let key = if key_path.is_file() {
            ballot_sig::key_from_file(&key_path)?
        } else {
            let mut seed = [0u8; 32];
            getrandom::fill(&mut seed)
                .map_err(|err| anyhow!("generate tracker checkpoint key: {err}"))?;
            write_private_key(&key_path, &seed)?;
            SigningKey::from_bytes(&seed)
        };
        let signer = Signer::new(&origin, key)
            .map_err(|err| anyhow!("rfc9162 checkpoint signer from override key: {err}"))?;
        return Ok((signer, origin));
    }
    if let Some(path) = host_key_path() {
        if let Ok(key) = ballot_sig::key_from_file(&path) {
            let signer = Signer::new(&origin, key)
                .map_err(|err| anyhow!("rfc9162 checkpoint signer from host key: {err}"))?;
            return Ok((signer, origin));
        }
    }
    let seat = tracker_seat();
    if let Some(path) = ballot_sig::seat_key_path(&seat) {
        if path.is_file() {
            if let Ok(key) = ballot_sig::key_from_file(&path) {
                let signer = Signer::new(&origin, key)
                    .map_err(|err| anyhow!("rfc9162 checkpoint signer from seat key: {err}"))?;
                return Ok((signer, origin));
            }
        }
    }
    let fallback_path = default_tracker_log_key_path()?;
    let key = if fallback_path.is_file() {
        ballot_sig::key_from_file(&fallback_path)?
    } else {
        let mut seed = [0u8; 32];
        getrandom::fill(&mut seed)
            .map_err(|err| anyhow!("generate tracker checkpoint key: {err}"))?;
        write_private_key(&fallback_path, &seed)?;
        SigningKey::from_bytes(&seed)
    };
    let signer = Signer::new(&origin, key)
        .map_err(|err| anyhow!("rfc9162 checkpoint signer from fallback key: {err}"))?;
    Ok((signer, origin))
}

fn default_tracker_log_key_path() -> Result<PathBuf> {
    if let Some(override_path) = std::env::var_os("LJOS_TRACKER_LOG_KEY").filter(|v| !v.is_empty())
    {
        return Ok(PathBuf::from(override_path));
    }
    let config_dir = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .ok_or_else(|| anyhow!("cannot resolve XDG_CONFIG_HOME or HOME for tracker log key"))?;
    Ok(config_dir.join("ljos").join("tracker-log.key"))
}

fn write_private_key(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    crate::write_file(path, bytes).with_context(|| format!("write {}", path.display()))?;
    crate::change_mode(path, 0o600).with_context(|| format!("chmod 0600 {}", path.display()))?;
    Ok(())
}

fn host_label() -> String {
    let raw = std::env::var("HOSTNAME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .unwrap_or_else(|| "local".to_string());
    sanitize_origin_segment(&raw)
}

fn checkpoint_origin(root: &Path) -> String {
    let host = host_label();
    let repo = root
        .file_name()
        .and_then(|s| s.to_str())
        .map(sanitize_origin_segment)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "tracker".to_string());
    format!("ljos.tracker/{host}/{repo}")
}

fn sanitize_origin_segment(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "local".to_string()
    } else {
        cleaned
    }
}

/// Whether `msg` is the tile store refusing because a writer lock is held.
///
/// `rfc9162-tiles` 0.14.1 displays `Error::Locked` as
/// `another writer holds .state/treeState.lock` (or `publish.lock`). That
/// text does not contain the substring `locked`, so a check for `locked`
/// alone never recovers a stale lock. `tiles: locked` still matches.
fn is_tiles_lock_error(msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    lower.contains("locked")
        || lower.contains("another writer holds")
        || lower.contains("treestate.lock")
        || lower.contains("publish.lock")
}

/// Open [`Sidecar`] on `store`, clearing a dead same-host process's stale
/// `.state/treeState.lock` or `.state/publish.lock` when this caller already
/// holds `.sidecar/ljos-pack.lock`.
fn open_sidecar_recovering_stale_lock<S: TileStore>(
    store: &S,
) -> std::result::Result<Sidecar<&S>, rfc9162_log::Error> {
    match Sidecar::open(store) {
        Ok(sidecar) => Ok(sidecar),
        Err(rfc9162_log::Error::Tiles(msg)) if is_tiles_lock_error(&msg) => {
            if clear_dead_pid_lock(store, TREE_STATE_LOCK) {
                Sidecar::open(store)
            } else {
                Err(rfc9162_log::Error::Tiles(msg))
            }
        }
        Err(err) => Err(err),
    }
}

/// Delete `lock_key` only when its payload is `<pid>\n` and that pid no
/// longer runs: the kernel does not know it, or it names a killed process
/// that nobody collected. A live pid, a pid of another user, and an empty
/// or corrupt payload are left in place.
fn clear_dead_pid_lock(store: &impl TileStore, lock_key: &str) -> bool {
    let Ok(Some(bytes)) = store.get(lock_key) else {
        return false;
    };
    let Ok(text) = std::str::from_utf8(&bytes) else {
        return false;
    };
    let Some(pid) = pack_writer::canonical_pid(text) else {
        return false;
    };
    if u32::try_from(pid).is_ok_and(crate::proc_tree::running) {
        return false;
    }
    // A publisher holds the tree lock too. If the owners disagree,
    // preserve both records. Removing the nested lock first lets
    // recovery resume safely after another interruption.
    match store.get(PUBLISH_LOCK) {
        Ok(None) => {}
        Ok(Some(publisher)) if publisher == bytes => {
            if store.delete(PUBLISH_LOCK).is_err() {
                return false;
            }
        }
        _ => return false,
    }
    store.delete(lock_key).is_ok()
}

/// Seal the RFC 9162 sidecar, sign a C2SP checkpoint, compact when needed,
/// and (in a git checkout) batch-commit all unflushed tracker paths into one
/// git commit carrying `RFC9162-*` trailers.
///
/// # Errors
///
/// Returns an error if the pack cannot be opened, checkpointed, or verified.
pub fn flush_tracker_log(root: &Path, opts: FlushOptions) -> Result<FlushReport> {
    let root = canonical_or_abs(root);
    ensure_excluded(&root);

    let lock_path = root.join(TRACKER_FLUSH_LOCK);
    let Some(_flush_lock) = FileLock::acquire(&lock_path, opts.background)
        .with_context(|| format!("lock {}", lock_path.display()))?
    else {
        let state = read_state(&root);
        return Ok(FlushReport {
            root: root.display().to_string(),
            skipped: true,
            log_size: state.last_log_size,
            log_root: state.last_log_root,
            checkpoint_origin: state.last_checkpoint_origin,
            checkpoint_verifier: state.last_checkpoint_verifier,
            committed_paths: 0,
            committed_writes: 0,
            git_commit: None,
            pushed: false,
            compacted: None,
            message: "tracker log: another flush is already running".to_string(),
        });
    };

    // The background caller has no reader for stderr. Record failures
    // while the flush lock is held, after releasing the pack and Git locks.
    let result = flush_locked(&root, opts);
    if let Err(err) = &result {
        if let Err(save) = remember_flush_error(&root, err) {
            return result.context(format!("cannot record the flush failure: {save:#}"));
        }
    }
    result
}

fn remember_flush_error(root: &Path, err: &anyhow::Error) -> Result<()> {
    let _lock = FileLock::acquire(&root.join(TRACKER_STATE_LOCK), false)?;
    // The first receipt can fail before it creates any state. An error
    // report must not make that receipt look as if it has been replayed.
    let Some(mut state) = read_stored_state(root)? else {
        return Ok(());
    };
    state.last_flush_error = Some(format!("{err:#}"));
    write_state(root, &state)?;
    Ok(())
}

fn flush_locked(root: &Path, opts: FlushOptions) -> Result<FlushReport> {
    let pack_path = root.join(TRACKER_PACK_FILE);
    let Some(pack_lock) = FileLock::acquire(&root.join(TRACKER_PACK_LOCK), opts.background)
        .with_context(|| format!("lock {}", root.join(TRACKER_PACK_LOCK).display()))?
    else {
        let state = read_state(root);
        return Ok(FlushReport {
            root: root.display().to_string(),
            skipped: true,
            log_size: state.last_log_size,
            log_root: state.last_log_root,
            checkpoint_origin: state.last_checkpoint_origin,
            checkpoint_verifier: state.last_checkpoint_verifier,
            committed_paths: 0,
            committed_writes: 0,
            git_commit: None,
            pushed: false,
            compacted: None,
            message: "tracker log: pending writes are waiting on the pack lock".to_string(),
        });
    };
    pack_writer::check(root, &pack_lock)?;
    // Take the snapshot under the same guard as pending replay, so a
    // concurrent append cannot change the pack between the two operations.
    if pending_waiting(root) {
        let store = writer_tiles::WriterTiles::new(pack_writer::open(root, &pack_lock)?);
        let mut sidecar = open_sidecar_recovering_stale_lock(&store)
            .map_err(|err| anyhow!("open sidecar: {err}"))?;
        let drained = drain_pending(root, &store, &mut sidecar)
            .map_err(|err| anyhow!("drain pending sidecar writes: {err}"))?;
        let size = sidecar.size();
        let root_hex = rfc9162::hex(&sidecar.root());
        drop(sidecar);
        drop(store);
        remember_writes(root, &drained.ops, size, &root_hex)
            .context("persist drained tracker writes")?;
        acknowledge_pending(drained.files).context("acknowledge drained tracker writes")?;
    }
    let snapshot_state = try_read_state(root).context("read tracker state for flush")?;
    if !pack_path.is_file() && snapshot_state.unflushed_paths.is_empty() && !opts.force {
        return Ok(FlushReport {
            root: root.display().to_string(),
            skipped: true,
            log_size: 0,
            log_root: String::new(),
            checkpoint_origin: None,
            checkpoint_verifier: None,
            committed_paths: 0,
            committed_writes: 0,
            git_commit: None,
            pushed: false,
            compacted: None,
            message: "tracker log: nothing to flush".to_string(),
        });
    }

    let snapshot_paths: Vec<String> = snapshot_state.unflushed_paths.iter().cloned().collect();
    let snapshot_ops: Vec<PendingWrite> = snapshot_state.unflushed_ops.clone();
    let snapshot_writes = snapshot_state.unflushed_writes;
    let snapshot_indices: BTreeSet<_> = snapshot_ops.iter().map(|op| op.log_index).collect();

    if snapshot_paths.is_empty() && !opts.force && !opts.compact {
        return Ok(FlushReport {
            root: root.display().to_string(),
            skipped: true,
            log_size: snapshot_state.last_log_size,
            log_root: snapshot_state.last_log_root,
            checkpoint_origin: snapshot_state.last_checkpoint_origin,
            checkpoint_verifier: snapshot_state.last_checkpoint_verifier,
            committed_paths: 0,
            committed_writes: 0,
            git_commit: snapshot_state.last_git_commit,
            pushed: false,
            compacted: None,
            message: "tracker log: nothing to flush".to_string(),
        });
    }

    // Seal the RFC 9162 sidecar and sign a C2SP checkpoint note.
    let store = writer_tiles::WriterTiles::new(pack_writer::open(root, &pack_lock)?);
    let mut sidecar =
        open_sidecar_recovering_stale_lock(&store).map_err(|err| anyhow!("open sidecar: {err}"))?;
    let (signer, origin) = load_or_create_checkpoint_signer(root)?;
    let verifier_text = signer.verifier().to_text();
    let (checkpoint_size, checkpoint_root_hex, checkpoint_origin) = if sidecar.size() > 0 {
        if opts.compact {
            // Merge live `rfc9162-log` sorted runs before sealing the checkpoint
            // so the signed root covers the compacted run manifest.
            let _ = sidecar.compact();
        }
        let note = sidecar
            .snapshot(&signer, &origin)
            .map_err(|err| anyhow!("snapshot sidecar: {err}"))?;
        let checkpoint =
            Checkpoint::parse(&note.text).map_err(|err| anyhow!("parse checkpoint: {err}"))?;
        let root_hex = rfc9162::hex(&checkpoint.root);
        tracker_tmp::replace_file(&root.join(TRACKER_CHECKPOINT_FILE), &note.to_text())
            .context("persist tracker checkpoint")?;
        (checkpoint.size, root_hex, Some(checkpoint.origin))
    } else {
        (0, rfc9162::hex(&sidecar.root()), Some(origin.clone()))
    };
    drop(sidecar);
    let store = store.into_store();

    let in_git = is_git_checkout(root);
    let git_active = !opts.no_git && in_git;
    let ledgers = if git_active {
        ledger::Ledgers::capture(&store, &snapshot_ops)?
    } else {
        ledger::Ledgers::default()
    };

    // Compact pack if requested or if garbage exceeds 2x live bytes above 1 MiB.
    let compacted = {
        let should_compact = if opts.compact {
            true
        } else {
            match (store.len(), store.live_bytes()) {
                (Ok(len), Ok(live)) => {
                    len >= AUTO_COMPACT_MIN_BYTES && len > live.saturating_mul(2)
                }
                _ => false,
            }
        };
        if should_compact {
            store.compact().ok().map(|c| (c.before, c.after))
        } else {
            None
        }
    };
    drop(store);
    // Release the sidecar pack lock before git commit/push so hot-path writers
    // continue logging into `.sidecar/pack` without blocking on git.
    drop(pack_lock);

    let record_checkpoint = |state: &mut TrackerLogState| {
        state.version = 1;
        state.last_log_size = state.last_log_size.max(checkpoint_size);
        if state.last_log_size == checkpoint_size {
            state.last_log_root = checkpoint_root_hex.clone();
        }
        state.last_checkpoint_size = checkpoint_size;
        state.last_checkpoint_root = checkpoint_root_hex.clone();
        state.last_checkpoint_origin = checkpoint_origin.clone();
        state.last_checkpoint_verifier = Some(verifier_text.clone());
    };
    let mut git_commit: Option<String> = None;
    let mut pushed = false;
    let mut committed_paths_count = 0usize;
    let mut flush_error: Option<String> = None;

    if git_active && !snapshot_paths.is_empty() {
        // HEAD can move before Git returns. Readers need the checkpoint
        // then, but the writes stay pending until the batch settles.
        {
            let _lock = FileLock::acquire(&root.join(TRACKER_STATE_LOCK), false)
                .context("lock tracker state for checkpoint")?;
            let mut state = try_read_state(root).context("read tracker state for checkpoint")?;
            record_checkpoint(&mut state);
            write_state(root, &state).context("persist tracker checkpoint state")?;
        }
        let lock = tracker_commit_lock(root);
        ledgers.check(root)?;
        let mut live_paths: Vec<String> = Vec::new();
        let mut missing: Vec<String> = Vec::new();
        for rel in &snapshot_paths {
            if unmarked_issues_path(root, rel) {
                continue;
            }
            if root.join(rel).exists() {
                live_paths.push(rel.clone());
            } else {
                missing.push(rel.clone());
            }
        }
        // One `git ls-files` for every deleted path, not one process each.
        let tracked = tracked_in_git(root, &missing);
        for rel in missing {
            if tracked.contains(&rel) {
                live_paths.push(rel);
            }
        }
        if !live_paths.is_empty() {
            let seat = tracker_seat();
            let message = build_batch_commit_message(
                &snapshot_ops,
                snapshot_writes,
                &live_paths,
                &seat,
                checkpoint_origin.as_deref().unwrap_or(&origin),
                checkpoint_size,
                &checkpoint_root_hex,
                &verifier_text,
            );
            let refs: Vec<&str> = live_paths.iter().map(String::as_str).collect();
            match commit_paths(root, &refs, &message) {
                PathCommit::Made => {
                    committed_paths_count = live_paths.len();
                    git_commit = git_ok_stdout(root, &["rev-parse", "--short", "HEAD"])
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty());
                }
                PathCommit::AlreadyIn => {
                    committed_paths_count = live_paths.len();
                }
                PathCommit::Refused(why) => {
                    flush_error = Some(format!("commit refused: {why}"));
                }
                PathCommit::Deferred(why) => {
                    flush_error = Some(format!("commit deferred: {why}"));
                }
            }
        }
        if flush_error.is_none() {
            ledgers.confirm(root)?;
        }
        drop(lock);

        if flush_error.is_none() && opts.push {
            pushed = try_safe_push(root, &mut flush_error);
        }
    }

    // Reconcile `.sidecar/ljos-state.json` under state lock without losing writes
    // that landed while the git commit/push ran.
    let now = unix_now();
    let state_lock = FileLock::acquire(&root.join(TRACKER_STATE_LOCK), false)
        .context("lock tracker state for flush")?;
    let mut state = try_read_state(root).context("read tracker state for reconciliation")?;
    record_checkpoint(&mut state);
    // A checkpoint alone cannot clear the reason the Git batch failed.
    if git_active || !in_git {
        state.last_flush_error = flush_error.clone();
    }

    // Clear pending writes only when a git commit settled them or the tracker
    // has no git checkout (`--no-git` inside a git checkout seals a checkpoint
    // while keeping dirty paths pending for the next git flush).
    let settled_pending = flush_error.is_none() && (git_active || !in_git);
    if settled_pending {
        // A concurrent receipt replay can carry an older index. Only the
        // writes examined by this flush can be acknowledged.
        state
            .unflushed_ops
            .retain(|op| !snapshot_indices.contains(&op.log_index));
        let still_dirty_paths: BTreeSet<String> = state
            .unflushed_ops
            .iter()
            .map(|op| op.path.clone())
            .collect();
        for path in &snapshot_paths {
            if !still_dirty_paths.contains(path) {
                state.unflushed_paths.remove(path);
            }
        }
        state.unflushed_writes = if state.unflushed_paths.is_empty() {
            0
        } else {
            state.unflushed_ops.len().max(state.unflushed_paths.len()) as u64
        };
        state.first_unflushed_at = state.unflushed_ops.iter().map(|op| op.unix_ts).min();
        if git_active {
            state.last_git_flush_at = now;
            state.last_git_flush_size = checkpoint_size;
            state.last_git_flush_root = checkpoint_root_hex.clone();
            if let Some(sha) = &git_commit {
                state.last_git_commit = Some(sha.clone());
            }
        }
    }
    write_state(root, &state).context("persist tracker flush state")?;
    drop(state_lock);

    let short_root = &checkpoint_root_hex[..8.min(checkpoint_root_hex.len())];
    let message = if let Some(err) = &flush_error {
        format!("tracker log: checkpointed size={checkpoint_size} root={short_root}; git flush error: {err}")
    } else if git_active {
        let sha_note = git_commit
            .as_deref()
            .map(|s| format!(" commit={s}"))
            .unwrap_or_default();
        let push_note = if pushed { " pushed" } else { "" };
        format!(
            "tracker log: flushed {committed_paths_count} path(s) ({snapshot_writes} writes) at rfc9162 size={checkpoint_size} root={short_root}{sha_note}{push_note}"
        )
    } else {
        format!(
            "tracker log: sealed sans-git checkpoint at rfc9162 size={checkpoint_size} root={short_root}"
        )
    };

    Ok(FlushReport {
        root: root.display().to_string(),
        skipped: false,
        log_size: checkpoint_size,
        log_root: checkpoint_root_hex,
        checkpoint_origin,
        checkpoint_verifier: Some(verifier_text),
        committed_paths: committed_paths_count,
        committed_writes: if committed_paths_count > 0 {
            snapshot_writes
        } else {
            0
        },
        git_commit,
        pushed,
        compacted,
        message,
    })
}

/// Paths among `rels` that the index still tracks. One git process per chunk.
fn tracked_in_git(root: &Path, rels: &[String]) -> BTreeSet<String> {
    let mut tracked = BTreeSet::new();
    if rels.is_empty() {
        return tracked;
    }
    for chunk in rels.chunks(200) {
        let mut args = vec!["ls-files", "--"];
        args.extend(chunk.iter().map(String::as_str));
        let Some(out) = git_ok_stdout(root, &args) else {
            continue;
        };
        for line in out.lines() {
            let line = line.trim();
            if !line.is_empty() {
                tracked.insert(line.to_string());
            }
        }
    }
    tracked
}

fn pending_waiting(root: &Path) -> bool {
    // An inaccessible queue must reach the fallible drain, never the empty path.
    pending_files(root).map_or(true, |files| !files.is_empty())
}

fn pending_files(root: &Path) -> std::io::Result<Vec<PathBuf>> {
    let entries = match std::fs::read_dir(root.join(PENDING_DIR)) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "leaf") {
            if !entry.file_type()?.is_file() {
                return Err(std::io::Error::other("pending leaf must be a regular file"));
            }
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

fn pending_name() -> String {
    static SEQ: AtomicU32 = AtomicU32::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |dur| dur.as_nanos());
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{nanos:020}-{:010}-{seq:04}.leaf", std::process::id())
}

struct QueuedLeaf {
    rel: String,
    op: String,
    seat: String,
    issues: String,
    verbs: String,
    ts: u64,
    bytes: Vec<u8>,
}

type LoggedPaths = BTreeMap<String, (PathBuf, Vec<(String, String)>)>;

fn queue_pending(root: &Path, entries: &LoggedPaths, seat: &str, now: u64) -> std::io::Result<()> {
    let dir = root.join(PENDING_DIR);
    std::fs::create_dir_all(&dir)?;
    tracker_tmp::sweep_own_once(&dir);
    for (rel, (abs, list)) in entries {
        let (op, bytes) = if abs.is_file() {
            ("put", std::fs::read(abs)?)
        } else if !abs.exists() {
            ("delete", Vec::new())
        } else {
            continue;
        };
        let issues = list
            .iter()
            .map(|(id, _)| id.as_str())
            .collect::<Vec<_>>()
            .join(",");
        let verbs = list
            .iter()
            .map(|(_, verb)| verb.as_str())
            .collect::<Vec<_>>()
            .join(",");
        let body = format!(
            "rel {rel}\nop {op}\nseat {}\nissues {}\nverbs {}\nts {now}\nbytes {}\n",
            one_line(seat),
            one_line(&issues),
            one_line(&verbs),
            hex_encode(&bytes)
        );
        let name = pending_name();
        tracker_tmp::replace_file(&dir.join(name), &body)?;
    }
    Ok(())
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(HEX[(byte >> 4) as usize] as char);
        out.push(HEX[(byte & 0x0f) as usize] as char);
    }
    out
}

fn hex_decode(text: &str) -> Option<Vec<u8>> {
    let text = text.trim();
    if text.len() % 2 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() / 2);
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let hi = hex_val(bytes[i])?;
        let lo = hex_val(bytes[i + 1])?;
        out.push((hi << 4) | lo);
        i += 2;
    }
    Some(out)
}

fn hex_val(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn one_line(text: &str) -> String {
    text.replace(['\n', '\r'], " ")
}

fn read_queued(bytes: &[u8]) -> Option<QueuedLeaf> {
    let text = std::str::from_utf8(bytes).ok()?;
    let mut lines = text.lines();
    let rel = lines.next()?.strip_prefix("rel ")?.to_string();
    let op = lines.next()?.strip_prefix("op ")?.to_string();
    let seat = lines.next()?.strip_prefix("seat ")?.to_string();
    let issues = lines.next()?.strip_prefix("issues ")?.to_string();
    let verbs = lines.next()?.strip_prefix("verbs ")?.to_string();
    let ts = lines.next()?.strip_prefix("ts ")?.parse().ok()?;
    let encoded = lines.next()?.strip_prefix("bytes ")?;
    let data = hex_decode(encoded)?;
    if rel.is_empty()
        || !Path::new(&rel)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
        || !matches!(op.as_str(), "put" | "delete")
        || (op == "delete" && !data.is_empty())
        || lines.next().is_some()
    {
        return None;
    }
    Some(QueuedLeaf {
        rel,
        op,
        seat,
        issues,
        verbs,
        ts,
        bytes: data,
    })
}

#[derive(Default)]
struct Drained {
    files: Vec<PathBuf>,
    ops: Vec<PendingWrite>,
}

fn acknowledge_pending(files: Vec<PathBuf>) -> std::io::Result<()> {
    for file in files {
        std::fs::remove_file(file)?;
    }
    Ok(())
}

/// Keep the queue files until the pack and the path index both cover them.
fn drain_pending<S: TileStore>(
    root: &Path,
    store: &S,
    sidecar: &mut Sidecar<&S>,
) -> std::io::Result<Drained> {
    let files = pending_files(root)?;
    if files.is_empty() {
        return Ok(Drained::default());
    }
    // A writer can exit between appending a batch and acknowledging it.
    // The receipt includes both the queue name and contents so equal writes
    // from different callers still count as separate operations.
    // An intervening append or a partially acknowledged batch puts valid
    // receipts outside any fixed tail. Read the path index once per path at
    // the root held by the writer, before publishing any new receipts.
    let view = Index::at(store, sidecar.size(), sidecar.root(), sidecar_keys())
        .map_err(|err| std::io::Error::other(err.to_string()))?;
    let mut seen = BTreeSet::new();
    let mut receipts = BTreeMap::new();
    let mut ops = Vec::new();
    for path in &files {
        let bytes = std::fs::read(path)?;
        let leaf = read_queued(&bytes).ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!(
                    "invalid pending tracker leaf retained at {}",
                    path.display()
                ),
            )
        })?;
        if seen.insert(leaf.rel.clone()) {
            let hits = view
                .find(format!("path={}", leaf.rel).as_bytes())
                .map_err(|err| std::io::Error::other(err.to_string()))?;
            for hit in hits {
                let index = hit.entry.index;
                let raw = view
                    .reader()
                    .get(index)
                    .map_err(|err| std::io::Error::other(err.to_string()))?
                    .ok_or_else(|| {
                        std::io::Error::other(format!("missing pending log entry {index}"))
                    })?;
                let change: Change = serde_json::from_slice(&raw)?;
                if change.path != leaf.rel {
                    return Err(std::io::Error::other(format!(
                        "path mismatch at log entry {index}"
                    )));
                }
                if let Some(receipt) = change.meta.get("pending_id") {
                    receipts.entry(receipt.clone()).or_insert(index);
                }
            }
        }
        let digest: [u8; 32] = Sha256::new()
            .chain_update(path.file_name().unwrap_or_default().as_encoded_bytes())
            .chain_update(&bytes)
            .finalize()
            .into();
        let id = rfc9162::hex(&digest);
        let mut meta = BTreeMap::new();
        meta.insert("pending_id".to_owned(), id.clone());
        meta.insert("seat".to_string(), leaf.seat.clone());
        meta.insert("ts".to_string(), leaf.ts.to_string());
        meta.insert("host".to_string(), host_label());
        if !leaf.issues.is_empty() {
            meta.insert("issues".to_string(), leaf.issues.clone());
            meta.insert("verbs".to_string(), leaf.verbs.clone());
        }
        let index = if let Some(&prior) = receipts.get(&id) {
            prior
        } else if leaf.op == "delete" {
            sidecar
                .delete(&leaf.rel, meta)
                .map_err(|err| std::io::Error::other(err.to_string()))?
        } else {
            sidecar
                .put(&leaf.rel, &leaf.bytes, meta)
                .map_err(|err| std::io::Error::other(err.to_string()))?
        };
        if leaf.issues.is_empty() {
            ops.push(PendingWrite {
                path: leaf.rel.clone(),
                issue: String::new(),
                verb: if leaf.op == "delete" {
                    "deleted"
                } else {
                    "updated"
                }
                .to_string(),
                seat: leaf.seat.clone(),
                log_index: index,
                unix_ts: leaf.ts,
            });
        } else {
            let issues: Vec<&str> = leaf.issues.split(',').filter(|s| !s.is_empty()).collect();
            let verbs: Vec<&str> = leaf.verbs.split(',').collect();
            for (at, issue) in issues.iter().enumerate() {
                ops.push(PendingWrite {
                    path: leaf.rel.clone(),
                    issue: (*issue).to_string(),
                    verb: verbs.get(at).copied().unwrap_or("updated").to_string(),
                    seat: leaf.seat.clone(),
                    log_index: index,
                    unix_ts: leaf.ts,
                });
            }
        }
    }
    Ok(Drained { files, ops })
}

fn remember_writes(
    root: &Path,
    ops: &[PendingWrite],
    size: u64,
    root_hex: &str,
) -> std::io::Result<TrackerLogState> {
    let _state_lock = FileLock::acquire(&root.join(TRACKER_STATE_LOCK), false)?;
    let mut state = try_read_state(root)?;
    state.version = 1;
    state.last_log_size = size;
    state.last_log_root = root_hex.to_owned();
    let recorded: BTreeSet<_> = state.unflushed_ops.iter().map(|op| op.log_index).collect();
    for op in ops.iter().filter(|op| !recorded.contains(&op.log_index)) {
        state.first_unflushed_at = Some(
            state
                .first_unflushed_at
                .map_or(op.unix_ts, |ts| ts.min(op.unix_ts)),
        );
        state.unflushed_writes = state.unflushed_writes.saturating_add(1);
        state.unflushed_paths.insert(op.path.clone());
        state.unflushed_ops.push(op.clone());
    }
    write_state(root, &state)?;
    Ok(state)
}

fn try_safe_push(root: &Path, flush_error: &mut Option<String>) -> bool {
    let SafePushCheck::Eligible(destination) = check_safe_push(root, PushLookup::AskRemote) else {
        return false;
    };
    match tracker_push::publish_explicit(root, &destination.remote, &destination.branch) {
        Ok(()) => true,
        Err(err) => {
            if tracker_push::not_reached(&err).is_none() {
                *flush_error = Some(format!("push failed: {err}"));
            }
            false
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_batch_commit_message(
    ops: &[PendingWrite],
    total_writes: u64,
    paths: &[String],
    seat: &str,
    origin: &str,
    size: u64,
    root_hex: &str,
    verifier: &str,
) -> String {
    let mut seen = BTreeSet::new();
    let distinct_issues: Vec<_> = ops
        .iter()
        .map(|op| op.issue.as_str())
        .filter(|issue| !issue.is_empty() && seen.insert(*issue))
        .collect();
    let subject = if distinct_issues.is_empty() {
        format!(
            "chore(issues): batch {} path(s) ({total_writes} writes) by {seat}",
            paths.len()
        )
    } else if distinct_issues.len() == 1 {
        format!(
            "chore(issues): {} ({total_writes} batched writes) by {seat}",
            distinct_issues[0]
        )
    } else {
        format!(
            "chore(issues): {} with {} more ({total_writes} batched writes) by {seat}",
            distinct_issues[0],
            distinct_issues.len() - 1
        )
    };

    let mut body = String::new();
    body.push_str(&subject);
    body.push_str("\n\n");
    for op in ops.iter().take(MAX_SUMMARY_OPS) {
        if op.issue.is_empty() {
            body.push_str(&format!(
                "- {} {} by {} (log #{})\n",
                op.path, op.verb, op.seat, op.log_index
            ));
        } else {
            body.push_str(&format!(
                "- {} {} by {} (log #{})\n",
                op.issue, op.verb, op.seat, op.log_index
            ));
        }
    }
    if ops.len() > MAX_SUMMARY_OPS {
        body.push_str(&format!(
            "- ... and {} more ops\n",
            ops.len() - MAX_SUMMARY_OPS
        ));
    }
    body.push('\n');
    body.push_str(&format!("RFC9162-Origin: {origin}\n"));
    body.push_str(&format!("RFC9162-Size: {size}\n"));
    body.push_str(&format!("RFC9162-Root: {root_hex}\n"));
    body.push_str(&format!("RFC9162-Verifier: {verifier}\n"));
    body
}

/// Drain queued leaves and settle tracker paths before synchronising the checkout.
///
/// # Errors
///
/// A failed seal or commit must leave the checkout available for recovery.
pub fn flush_for_sync(root: &Path) -> Result<String> {
    let state = try_read_state(root).context("read tracker state before sync")?;
    if state.unflushed_paths.is_empty() && !pending_waiting(root) {
        return Ok(String::new());
    }
    let report = flush_tracker_log(
        root,
        FlushOptions {
            push: false,
            compact: false,
            force: false,
            background: false,
            no_git: false,
        },
    )
    .context("flush tracker before sync")?;
    let state = try_read_state(root).context("confirm tracker flush before sync")?;
    if let Some(err) = state.last_flush_error {
        bail!("cannot sync tracker: {err}");
    }
    if !state.unflushed_paths.is_empty() || pending_waiting(root) {
        bail!(
            "cannot sync while tracker writes are pending: {}",
            report.message
        );
    }
    if report.skipped {
        Ok(String::new())
    } else {
        Ok(format!("{}\n", report.message))
    }
}

/// Read-only status of the RFC 9162 sidecar at `root`.
///
/// # Errors
///
/// Returns an error only if `root` cannot be resolved.
pub fn status(root: &Path) -> Result<TrackerLogStatus> {
    let root = canonical_or_abs(root);
    let state = read_state(&root);
    let pack_path = root.join(TRACKER_PACK_FILE);
    let (pack_exists, pack_bytes, log_size, log_root) = if pack_path.is_file() {
        let bytes = std::fs::metadata(&pack_path).map_or(0, |m| m.len());
        let (size, root_hex) = PackStore::open_read(&pack_path)
            .ok()
            .and_then(|store| TreeState::read(&store).ok().flatten())
            .map_or_else(
                || (state.last_log_size, state.last_log_root.clone()),
                |ts| (ts.size, rfc9162::hex(&ts.root)),
            );
        (true, bytes, size, root_hex)
    } else {
        (false, 0, state.last_log_size, state.last_log_root.clone())
    };
    let now = unix_now();
    let oldest_unflushed_age_secs = state
        .first_unflushed_at
        .map(|first| now.saturating_sub(first));

    Ok(TrackerLogStatus {
        root: root.display().to_string(),
        mode: effective_tracker_git_mode(),
        log_mode_active: is_log_mode(),
        git_checkout: is_git_checkout(&root),
        pack_path: pack_path.display().to_string(),
        pack_exists,
        pack_writer: pack_writer::inspect(&root),
        pack_bytes,
        log_size,
        log_root,
        unflushed_writes: state.unflushed_writes,
        unflushed_paths: state.unflushed_paths.into_iter().collect(),
        oldest_unflushed_age_secs,
        flush_interval_secs: flush_interval_secs(),
        flush_max_writes: flush_max_writes(),
        last_checkpoint_size: state.last_checkpoint_size,
        last_checkpoint_origin: state.last_checkpoint_origin,
        last_checkpoint_verifier: state.last_checkpoint_verifier,
        last_git_flush_at: state.last_git_flush_at,
        last_git_flush_size: state.last_git_flush_size,
        last_git_commit: state.last_git_commit,
        last_flush_error: state.last_flush_error,
    })
}

/// Lock-free read of sidecar entries from `.sidecar/pack`, newest last,
/// optionally filtered to one root-relative path and bounded by `limit`.
///
/// Exact path queries use `stackhands/rfc9162`'s authenticated run index
/// ([`rfc9162_log::store::Index::find`]); unfiltered reads walk backward from
/// the tail so `-n LIMIT` stays `O(limit)`.
///
/// # Errors
///
/// Returns an error if the pack exists but fails to open or decode.
pub fn read_log(
    root: &Path,
    path_filter: Option<&str>,
    limit: usize,
) -> Result<Vec<TrackerLogEntry>> {
    let root = canonical_or_abs(root);
    let pack_path = root.join(TRACKER_PACK_FILE);
    if !pack_path.is_file() {
        return Ok(Vec::new());
    }
    let store = PackStore::open_read(&pack_path)
        .with_context(|| format!("open {}", pack_path.display()))?;
    let Some(ts) = TreeState::read(&store).map_err(|err| anyhow!("read tree state: {err}"))? else {
        return Ok(Vec::new());
    };
    let keys = sidecar_keys();

    if let Some(want) = path_filter {
        let index_view = Index::at(&store, ts.size, ts.root, keys.clone())
            .map_err(|err| anyhow!("open rfc9162 index: {err}"))?;
        let key = format!("path={want}");
        let mut hits: Vec<u64> = index_view
            .find(key.as_bytes())
            .map_err(|err| anyhow!("index lookup {want}: {err}"))?
            .into_iter()
            .map(|loc| loc.entry.index)
            .collect();
        hits.sort_unstable();
        hits.dedup();
        if !hits.is_empty() {
            if limit > 0 && hits.len() > limit {
                hits.drain(0..(hits.len() - limit));
            }
            let mut entries = Vec::with_capacity(hits.len());
            for index in hits {
                let Some(bytes) = index_view
                    .reader()
                    .get(index)
                    .map_err(|err| anyhow!("read entry {index}: {err}"))?
                else {
                    continue;
                };
                if bytes.starts_with(MANIFEST_MAGIC) {
                    continue;
                }
                let Ok(change) = serde_json::from_slice::<Change>(&bytes) else {
                    continue;
                };
                entries.push(TrackerLogEntry {
                    index,
                    op: op_label(change.op).to_string(),
                    path: change.path,
                    blob: change.blob,
                    size: change.size,
                    meta: change.meta,
                });
            }
            return Ok(entries);
        }
    }

    let reader = Reader::at(&store, ts.size, ts.root, tiles_keys(&keys))
        .map_err(|err| anyhow!("open rfc9162 reader: {err}"))?;
    let mut entries = Vec::new();
    for index in (0..ts.size).rev() {
        let Some(bytes) = reader
            .get(index)
            .map_err(|err| anyhow!("read entry {index}: {err}"))?
        else {
            continue;
        };
        if bytes.starts_with(MANIFEST_MAGIC) {
            continue;
        }
        let Ok(change) = serde_json::from_slice::<Change>(&bytes) else {
            continue;
        };
        if let Some(want) = path_filter {
            if change.path != want && !change.path.ends_with(want) {
                continue;
            }
        }
        entries.push(TrackerLogEntry {
            index,
            op: op_label(change.op).to_string(),
            path: change.path,
            blob: change.blob,
            size: change.size,
            meta: change.meta,
        });
        if limit > 0 && entries.len() >= limit {
            break;
        }
    }
    entries.reverse();
    Ok(entries)
}

fn op_label(op: Op) -> &'static str {
    match op {
        Op::Put => "put",
        Op::Delete => "delete",
        Op::Checkpoint => "checkpoint",
    }
}

/// Cryptographically verify the RFC 9162 sidecar pack at `root`:
/// 1. C2SP signed checkpoint signature verification (when checkpoint exists).
/// 2. RFC 9162 consistency proof from the last flushed/checkpointed size to the
///    current pack tree size (`rfc9162::verify_consistency`).
/// 3. RFC 9162 inclusion proof (`rfc9162::verify_inclusion`) and SHA-256 blob
///    content hash verification for every change entry (or `path_filter`).
///
/// # Errors
///
/// Returns an error if `.sidecar/pack` is missing or unreadable.
pub fn verify(root: &Path, path_filter: Option<&str>) -> Result<VerifyReport> {
    let root = canonical_or_abs(root);
    let pack_path = root.join(TRACKER_PACK_FILE);
    if !pack_path.is_file() {
        bail!("no rfc9162 sidecar pack at {}", pack_path.display());
    }
    let state = read_state(&root);
    let store = PackStore::open_read(&pack_path)
        .with_context(|| format!("open {}", pack_path.display()))?;
    let reader = Reader::open(&store, tiles_keys(&sidecar_keys()))
        .map_err(|err| anyhow!("open rfc9162 reader: {err}"))?;
    let tree_size = reader.size();
    let tree_root_bytes = reader.root();
    let tree_root = rfc9162::hex(&tree_root_bytes);

    let mut errors = Vec::new();
    let mut checkpoint_verified = false;
    let mut checkpoint_size: Option<u64> = None;
    let mut consistency_verified = false;

    // 1. Verify C2SP signed checkpoint if present in the pack or sidecar file.
    let checkpoint_text = store
        .get("checkpoint")
        .ok()
        .flatten()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .or_else(|| std::fs::read_to_string(root.join(TRACKER_CHECKPOINT_FILE)).ok());

    let mut anchors: Vec<(&'static str, u64, String)> = Vec::new();
    if let Some(note_text) = checkpoint_text {
        match Note::parse(&note_text) {
            Ok(note) => match Checkpoint::parse(&note.text) {
                Ok(cp) => {
                    checkpoint_size = Some(cp.size);
                    let cp_root = rfc9162::hex(&cp.root);
                    if let Some(verifier_text) = &state.last_checkpoint_verifier {
                        match Verifier::parse(verifier_text) {
                            Ok(verifier) => match checkpoint::verify(&note, &[verifier]) {
                                Ok(signed) => {
                                    if signed.iter().any(|key| key.name() == cp.origin) {
                                        checkpoint_verified = true;
                                        anchors.push(("checkpoint", cp.size, cp_root));
                                    } else {
                                        errors.push(format!(
                                            "checkpoint origin {} does not match any verified signer name",
                                            cp.origin
                                        ));
                                    }
                                }
                                Err(err) => {
                                    errors.push(format!(
                                        "checkpoint signature verification failed: {err}"
                                    ));
                                }
                            },
                            Err(err) => {
                                errors.push(format!("invalid verifier key in state: {err}"));
                            }
                        }
                    } else {
                        anchors.push(("checkpoint", cp.size, cp_root));
                    }
                }
                Err(err) => errors.push(format!("checkpoint parse failed: {err}")),
            },
            Err(err) => errors.push(format!("checkpoint note parse failed: {err}")),
        }
    }

    // 2. Verify RFC 9162 consistency proof from both checkpoint and last git-flushed anchors.
    if state.last_git_flush_size > 0 && !state.last_git_flush_root.is_empty() {
        let already = anchors.iter().any(|(_, sz, rt)| {
            *sz == state.last_git_flush_size && *rt == state.last_git_flush_root
        });
        if !already {
            anchors.push((
                "git flush",
                state.last_git_flush_size,
                state.last_git_flush_root.clone(),
            ));
        }
    }
    if !anchors.is_empty() {
        let mut all_anchors_ok = true;
        for (label, old_size, old_root) in anchors {
            if old_size == 0 || old_size == tree_size {
                if old_size == tree_size && old_root != tree_root {
                    errors.push(format!(
                        "{label} root mismatch at tree size {tree_size}: anchor={old_root}, pack={tree_root}"
                    ));
                    all_anchors_ok = false;
                }
            } else if old_size > tree_size {
                errors.push(format!(
                    "tree shrank from {label} size {old_size} to pack size {tree_size}"
                ));
                all_anchors_ok = false;
            } else {
                match reader.consistency(old_size) {
                    Ok(Some(proof)) => {
                        let ok = rfc9162::verify_consistency(
                            old_size as usize,
                            &old_root,
                            tree_size as usize,
                            &tree_root,
                            &proof,
                        );
                        if !ok {
                            errors.push(format!(
                                "{label} consistency proof failed from size {old_size} to {tree_size}"
                            ));
                            all_anchors_ok = false;
                        }
                    }
                    Ok(None) => {
                        errors.push(format!(
                            "no consistency proof available from {label} size {old_size} to {tree_size}"
                        ));
                        all_anchors_ok = false;
                    }
                    Err(err) => {
                        errors.push(format!("{label} consistency proof read failed: {err}"));
                        all_anchors_ok = false;
                    }
                }
            }
        }
        consistency_verified = all_anchors_ok;
    } else if tree_size > 0 {
        consistency_verified = true;
    }

    // 3. Verify RFC 9162 inclusion proofs (and run manifests for indexed path lookups)
    // and SHA-256 blob hashes.
    let mut entries_checked = 0u64;
    let mut blobs_checked = 0u64;
    let verify_one = |index: u64,
                      bytes: &[u8],
                      change: &Change,
                      proof_override: Option<&[[u8; 32]]>,
                      errors: &mut Vec<String>,
                      entries_checked: &mut u64,
                      blobs_checked: &mut u64| {
        let proof_res = match proof_override {
            Some(proof) => Ok(Some(proof.to_vec())),
            None => reader.inclusion(index),
        };
        match proof_res {
            Ok(Some(proof)) => {
                let leaf = rfc9162::leaf_hash(bytes);
                if rfc9162::verify_inclusion(
                    &leaf,
                    index as usize,
                    tree_size as usize,
                    &proof,
                    &tree_root,
                ) {
                    *entries_checked += 1;
                } else {
                    errors.push(format!(
                        "inclusion proof failed for {} at index {index}",
                        change.path
                    ));
                }
            }
            Ok(None) => errors.push(format!("missing inclusion proof at index {index}")),
            Err(err) => errors.push(format!("inclusion proof error at index {index}: {err}")),
        }
        if let Some(blob_hex) = &change.blob {
            let blob_key = format!("blob/{blob_hex}");
            match store.get(&blob_key) {
                Ok(Some(blob_bytes)) => {
                    let digest: [u8; 32] = Sha256::digest(&blob_bytes).into();
                    let actual = rfc9162::hex(&digest);
                    if actual == *blob_hex {
                        *blobs_checked += 1;
                    } else {
                        errors.push(format!(
                            "blob hash mismatch for {} at index {index}: expected {blob_hex}, got {actual}",
                            change.path
                        ));
                    }
                }
                Ok(None) => errors.push(format!(
                    "missing blob {blob_hex} referenced by {} at index {index}",
                    change.path
                )),
                Err(err) => errors.push(format!(
                    "blob read failed for {blob_hex} at index {index}: {err}"
                )),
            }
        }
    };

    let mut verified_via_index = false;
    if let Some(want) = path_filter {
        if let Ok(index_view) = Index::at(&store, tree_size, tree_root_bytes, sidecar_keys()) {
            let key = format!("path={want}");
            match index_view.find(key.as_bytes()) {
                Ok(located) if !located.is_empty() => {
                    verified_via_index = true;
                    for item in located {
                        let index = item.entry.index;
                        if let Some(run_inc) = &item.run {
                            match index_view.manifest_reader().get(run_inc.index) {
                                Ok(Some(mbytes)) => {
                                    let mleaf = rfc9162::leaf_hash(&mbytes);
                                    if !rfc9162::verify_inclusion(
                                        &mleaf,
                                        run_inc.index as usize,
                                        run_inc.tree_size as usize,
                                        &run_inc.path,
                                        &tree_root,
                                    ) {
                                        errors.push(format!(
                                            "run manifest inclusion proof failed at index {}",
                                            run_inc.index
                                        ));
                                    }
                                }
                                Ok(None) => errors.push(format!(
                                    "missing run manifest at index {}",
                                    run_inc.index
                                )),
                                Err(err) => errors.push(format!(
                                    "run manifest read error at index {}: {err}",
                                    run_inc.index
                                )),
                            }
                        }
                        let bytes = match index_view.reader().get(index) {
                            Ok(Some(bytes)) => bytes,
                            Ok(None) => {
                                errors.push(format!("missing entry at index {index}"));
                                continue;
                            }
                            Err(err) => {
                                errors.push(format!("read error at index {index}: {err}"));
                                continue;
                            }
                        };
                        let change: Change = match serde_json::from_slice(&bytes) {
                            Ok(change) => change,
                            Err(err) => {
                                errors.push(format!("entry {index} decode failed: {err}"));
                                continue;
                            }
                        };
                        verify_one(
                            index,
                            &bytes,
                            &change,
                            Some(&item.entry.path),
                            &mut errors,
                            &mut entries_checked,
                            &mut blobs_checked,
                        );
                    }
                }
                Ok(_) => {}
                Err(err) => errors.push(format!("index lookup failed for {want}: {err}")),
            }
        }
    }

    if !verified_via_index {
        for index in 0..tree_size {
            let bytes = match reader.get(index) {
                Ok(Some(bytes)) => bytes,
                Ok(None) => {
                    errors.push(format!("missing entry at index {index}"));
                    continue;
                }
                Err(err) => {
                    errors.push(format!("read error at index {index}: {err}"));
                    continue;
                }
            };
            if bytes.starts_with(MANIFEST_MAGIC) {
                continue;
            }
            let change: Change = match serde_json::from_slice(&bytes) {
                Ok(change) => change,
                Err(err) => {
                    errors.push(format!("entry {index} decode failed: {err}"));
                    continue;
                }
            };
            if let Some(want) = path_filter {
                if change.path != want && !change.path.ends_with(want) {
                    continue;
                }
            }
            verify_one(
                index,
                &bytes,
                &change,
                None,
                &mut errors,
                &mut entries_checked,
                &mut blobs_checked,
            );
        }
    }

    Ok(VerifyReport {
        root: root.display().to_string(),
        ok: errors.is_empty(),
        tree_size,
        tree_root,
        checkpoint_verified,
        checkpoint_size,
        consistency_verified,
        entries_checked,
        blobs_checked,
        errors,
    })
}

/// Paths tracked in the RFC 9162 sidecar that are intentionally waiting for the
/// next periodic git batch commit, so `ljos doctor` does not flag them as stray
/// uncommitted edits.
#[must_use]
pub fn tracked_unflushed_paths(root: &Path) -> BTreeSet<String> {
    if !is_log_mode() && !root.join(TRACKER_STATE_FILE).is_file() {
        return BTreeSet::new();
    }
    read_state(root).unflushed_paths
}

/// Concise `ljos doctor` telemetry note for the tracker row when RFC 9162
/// sidecar mode is active or a sidecar pack exists.
#[must_use]
pub fn doctor_note(root: &Path) -> Option<(String, bool)> {
    let active = is_log_mode();
    let pack_exists = root.join(TRACKER_PACK_FILE).is_file();
    if !active && !pack_exists {
        return None;
    }
    let state = read_state(root);
    let short_root = if state.last_log_root.len() >= 8 {
        &state.last_log_root[..8]
    } else if state.last_log_root.is_empty() {
        "empty"
    } else {
        &state.last_log_root
    };
    let mut note = format!(
        "rfc9162 size={} root={short_root} ({} unflushed)",
        state.last_log_size, state.unflushed_writes
    );
    if let Some(err) = &state.last_flush_error {
        note.push_str(&format!("; last flush failed: {err}"));
        return Some((note, false));
    }
    Some((note, true))
}

/// Render [`TrackerLogStatus`] as concise human text.
#[must_use]
pub fn render_status(st: &TrackerLogStatus) -> String {
    let short_root = if st.log_root.len() >= 12 {
        &st.log_root[..12]
    } else if st.log_root.is_empty() {
        "empty"
    } else {
        &st.log_root
    };
    let mode_label = if st.mode.is_empty() {
        "default (git)".to_string()
    } else {
        st.mode.clone()
    };
    let mut out = String::new();
    out.push_str(&format!("tracker root: {}\n", st.root));
    out.push_str(&format!(
        "mode: {mode_label} (rfc9162 sidecar {}, git checkout {})\n",
        if st.log_mode_active { "on" } else { "off" },
        if st.git_checkout { "yes" } else { "no" }
    ));
    out.push_str(&format!(
        "sidecar pack: {} ({} bytes, size={}, root={short_root})\n",
        st.pack_path, st.pack_bytes, st.log_size
    ));
    if let Some(writer) = st.pack_writer {
        out.push_str(&format!("{writer}\n"));
    }
    out.push_str(&format!(
        "unflushed: {} write(s) across {} path(s) (flush threshold: {} writes / {}s)\n",
        st.unflushed_writes,
        st.unflushed_paths.len(),
        st.flush_max_writes,
        st.flush_interval_secs
    ));
    if let Some(age) = st.oldest_unflushed_age_secs {
        out.push_str(&format!("oldest unflushed: {age}s ago\n"));
    }
    if st.last_checkpoint_size > 0 {
        out.push_str(&format!(
            "checkpoint: size={} origin={}\n",
            st.last_checkpoint_size,
            st.last_checkpoint_origin.as_deref().unwrap_or("none")
        ));
    }
    if st.last_git_flush_at > 0 {
        out.push_str(&format!(
            "last git flush: size={} commit={}\n",
            st.last_git_flush_size,
            st.last_git_commit.as_deref().unwrap_or("none")
        ));
    }
    if let Some(err) = &st.last_flush_error {
        out.push_str(&format!("last flush error: {err}\n"));
    }
    out
}

/// Render [`TrackerLogEntry`] slices as concise human lines.
#[must_use]
pub fn render_log(entries: &[TrackerLogEntry]) -> String {
    if entries.is_empty() {
        return "tracker log: empty\n".to_string();
    }
    let mut out = String::new();
    for entry in entries {
        let blob_short = entry
            .blob
            .as_deref()
            .map(|h| &h[..8.min(h.len())])
            .unwrap_or("-");
        let seat = entry.meta.get("seat").map(String::as_str).unwrap_or("-");
        let issues = entry.meta.get("issues").map(String::as_str).unwrap_or("");
        let verbs = entry.meta.get("verbs").map(String::as_str).unwrap_or("");
        let detail = if issues.is_empty() {
            String::new()
        } else {
            format!(" [{issues} {verbs}]")
        };
        out.push_str(&format!(
            "#{:<5} {:<10} {} blob={blob_short} seat={seat}{detail}\n",
            entry.index, entry.op, entry.path
        ));
    }
    out
}

/// Render [`VerifyReport`] as concise human text.
#[must_use]
pub fn render_verify(report: &VerifyReport) -> String {
    let short_root = &report.tree_root[..12.min(report.tree_root.len())];
    let verdict = if report.ok { "ok" } else { "FAILED" };
    let mut out = format!(
        "tracker verify: {verdict} (size={}, root={short_root}, entries={}, blobs={}, checkpoint={}, consistency={})\n",
        report.tree_size,
        report.entries_checked,
        report.blobs_checked,
        if report.checkpoint_verified { "verified" } else { "unsigned" },
        if report.consistency_verified { "verified" } else { "failed" }
    );
    for err in &report.errors {
        out.push_str(&format!("  error: {err}\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_aliases_are_recognized() {
        let _env = crate::test_env_read_lock();
        for on in ["log", "async", "rfc9162", "sidecar", "LOG", " RFC9162 "] {
            assert!(is_log_mode_value(Some(on)), "{on}");
        }
        for off in ["", "off", "commit", "push", "0", "false"] {
            assert!(!is_log_mode_value(Some(off)), "{off}");
        }
        assert!(!is_log_mode_value(None));
    }

    #[test]
    fn interrupted_writer_retains_the_leaf_until_recovery() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("tracker");
        std::env::set_var("LJOS_TRACKER_GIT", "log");
        std::env::set_var("LJOS_TRACKER_LOG_KEY", dir.path().join("signing.key"));
        std::env::set_var("LJOS_TRACKER_GIT_NO_SPAWN", "1");
        std::env::set_var("VISSUE_ROOT", &root);
        std::env::set_var("LJOS_SEAT", "tester");
        let issue = root.join("Software/demo/issues/demo-c4d5.org");
        std::fs::create_dir_all(issue.parent().unwrap()).unwrap();
        crate::write_file(
            &issue,
            b"* TODO Sample\n:PROPERTIES:\n:ID: demo-c4d5\n:END:\n",
        )
        .unwrap();

        let lock = root.join(".sidecar/pack.lock");
        std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
        let record = format!("{}\n", i32::MAX);
        crate::write_file(&lock, &record).unwrap();
        let queued = record_writes(&issue, &[("demo-c4d5".into(), "filed".into())], &[], &[]);
        assert!(queued.contains("queued"), "{queued}");
        assert!(queued.contains("absent locally"), "{queued}");
        let st = status(&root).unwrap();
        let Some(PackWriter::AbsentLocally { pid, inode, .. }) = st.pack_writer else {
            panic!("missing lock identity: {:?}", st.pack_writer);
        };
        assert_eq!(pid, i32::MAX);
        assert!(render_status(&st).contains(&format!("inode {inode}")));
        let json = serde_json::to_value(&st).unwrap();
        assert_eq!(json["pack_writer"]["state"], "absent_locally");

        let opts = FlushOptions {
            no_git: true,
            push: false,
            ..FlushOptions::default()
        };
        let blocked = flush_tracker_log(&root, opts).unwrap_err().to_string();
        assert!(blocked.contains("absent locally"), "{blocked}");
        assert!(blocked.contains("Pending writes are retained"), "{blocked}");
        assert_eq!(std::fs::read_to_string(&lock).unwrap(), record);
        assert!(pending_waiting(&root));

        // Simulate the operator removing this fixture's verified stale lock.
        std::fs::remove_file(&lock).unwrap();
        let flushed = flush_tracker_log(&root, opts).unwrap();
        assert!(!flushed.skipped, "{}", flushed.message);
        assert!(!pending_waiting(&root));
        assert!(status(&root).unwrap().pack_writer.is_none());
        flush_tracker_log(&root, opts).unwrap();
        let entries = read_log(&root, None, 10).unwrap();
        assert_eq!(entries.len(), 1, "{entries:?}");
        assert_eq!(
            entries[0].meta.get("verbs").map(String::as_str),
            Some("filed")
        );
        let report = verify(&root, None).unwrap();
        assert!(report.ok, "{:?}", report.errors);
        assert!(report.checkpoint_verified);
        assert_eq!(report.entries_checked, 1);
    }

    #[test]
    fn a_busy_pack_lock_queues_the_leaf_and_flush_keeps_it() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let key_path = root
            .parent()
            .unwrap()
            .join(format!("ljos-test-pending-{}.key", std::process::id()));
        let prev_mode = std::env::var_os("LJOS_TRACKER_GIT");
        let prev_key = std::env::var_os("LJOS_TRACKER_LOG_KEY");
        let prev_spawn = std::env::var_os("LJOS_TRACKER_GIT_NO_SPAWN");
        let prev_root = std::env::var_os("VISSUE_ROOT");
        let prev_seat = std::env::var_os("LJOS_SEAT");
        std::env::set_var("LJOS_TRACKER_GIT", "log");
        std::env::set_var("LJOS_TRACKER_LOG_KEY", &key_path);
        std::env::set_var("LJOS_TRACKER_GIT_NO_SPAWN", "1");
        std::env::set_var("VISSUE_ROOT", root);
        std::env::set_var("LJOS_SEAT", "tester");

        let issue = root.join("Software/demo/issues/demo-a1b2.org");
        std::fs::create_dir_all(issue.parent().unwrap()).unwrap();
        crate::write_file(
            &issue,
            b"* TODO Sample\n:PROPERTIES:\n:ID: demo-a1b2\n:END:\n",
        )
        .unwrap();
        let first = record_writes(&issue, &[("demo-a1b2".into(), "filed".into())], &[], &[]);
        assert!(first.contains("logged"), "{first}");

        let _held = FileLock::acquire(&root.join(TRACKER_PACK_LOCK), false)
            .unwrap()
            .expect("pack lock");
        crate::write_file(
            &issue,
            b"* STARTED Sample\n:PROPERTIES:\n:ID: demo-a1b2\n:END:\nNoted.\n",
        )
        .unwrap();
        let queued = record_writes(&issue, &[("demo-a1b2".into(), "noted".into())], &[], &[]);
        assert!(queued.contains("queued"), "{queued}");
        assert!(queued.contains("pack lock busy"), "{queued}");
        assert!(pending_waiting(root), "the leaf file was not written");
        drop(_held);

        let flush = flush_tracker_log(
            root,
            FlushOptions {
                push: false,
                compact: false,
                force: false,
                background: false,
                no_git: true,
            },
        )
        .unwrap();
        assert!(!flush.skipped, "{}", flush.message);
        let entries = read_log(root, None, 10).unwrap();
        assert_eq!(entries.len(), 2, "{entries:?}");
        assert_eq!(
            entries[1].meta.get("verbs").map(String::as_str),
            Some("noted")
        );
        assert!(
            !pending_waiting(root),
            "a drained leaf file was left behind"
        );

        let _ = std::fs::remove_file(&key_path);
        for (key, value) in [
            ("LJOS_TRACKER_GIT", prev_mode),
            ("LJOS_TRACKER_LOG_KEY", prev_key),
            ("LJOS_TRACKER_GIT_NO_SPAWN", prev_spawn),
            ("VISSUE_ROOT", prev_root),
            ("LJOS_SEAT", prev_seat),
        ] {
            match value {
                Some(value) => std::env::set_var(key, value),
                None => std::env::remove_var(key),
            }
        }
    }

    #[test]
    fn sans_git_record_checkpoint_and_verify_roundtrip() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let key_path = root
            .parent()
            .unwrap()
            .join(format!("ljos-test-log-key-{}.key", std::process::id()));
        let prev_mode = std::env::var_os("LJOS_TRACKER_GIT");
        let prev_key = std::env::var_os("LJOS_TRACKER_LOG_KEY");
        let prev_spawn = std::env::var_os("LJOS_TRACKER_GIT_NO_SPAWN");
        let prev_root = std::env::var_os("VISSUE_ROOT");
        let prev_seat = std::env::var_os("LJOS_SEAT");
        std::env::set_var("LJOS_TRACKER_GIT", "log");
        std::env::set_var("LJOS_TRACKER_LOG_KEY", &key_path);
        std::env::set_var("LJOS_TRACKER_GIT_NO_SPAWN", "1");
        std::env::set_var("VISSUE_ROOT", root);
        std::env::set_var("LJOS_SEAT", "tester");

        let proj_dir = root.join("Software/demo/issues");
        std::fs::create_dir_all(&proj_dir).unwrap();
        let issue_file = proj_dir.join("demo-a1b2.org");
        crate::write_file(
            &issue_file,
            b"* TODO Sample ticket\n:PROPERTIES:\n:ID: demo-a1b2\n:END:\n",
        )
        .unwrap();

        let line1 = record_writes(
            &issue_file,
            &[("demo-a1b2".to_string(), "filed".to_string())],
            &[],
            &[],
        );
        assert!(line1.starts_with("tracker git: logged "), "{line1}");
        assert!(line1.contains("sans-git sidecar"), "{line1}");
        assert!(root.join(TRACKER_PACK_FILE).is_file());

        let flush1 = flush_tracker_log(
            root,
            FlushOptions {
                push: false,
                compact: false,
                force: false,
                background: false,
                no_git: true,
            },
        )
        .unwrap();
        assert!(!flush1.skipped);
        assert!(flush1.log_size >= 1);
        assert!(flush1.checkpoint_origin.is_some());
        assert!(root.join(TRACKER_CHECKPOINT_FILE).is_file());

        // Append a second write and verify consistency + inclusion across updates.
        crate::write_file(
            &issue_file,
            b"* STARTED Sample ticket\n:PROPERTIES:\n:ID: demo-a1b2\n:END:\nNote added.\n",
        )
        .unwrap();
        let line2 = record_writes(
            &issue_file,
            &[("demo-a1b2".to_string(), "noted".to_string())],
            &[],
            &[],
        );
        assert!(line2.starts_with("tracker git: logged "), "{line2}");

        let report = verify(root, None).unwrap();
        assert!(report.ok, "verify errors: {:?}", report.errors);
        assert!(report.checkpoint_verified);
        assert!(report.consistency_verified);
        assert_eq!(report.entries_checked, 2);
        assert_eq!(report.blobs_checked, 2);

        let entries = read_log(root, None, 10).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].path, "Software/demo/issues/demo-a1b2.org");
        assert_eq!(
            entries[1].meta.get("verbs").map(String::as_str),
            Some("noted")
        );

        let _ = std::fs::remove_file(&key_path);
        for (k, v) in [
            ("LJOS_TRACKER_GIT", prev_mode),
            ("LJOS_TRACKER_LOG_KEY", prev_key),
            ("LJOS_TRACKER_GIT_NO_SPAWN", prev_spawn),
            ("VISSUE_ROOT", prev_root),
            ("LJOS_SEAT", prev_seat),
        ] {
            match v {
                Some(val) => std::env::set_var(k, val),
                None => std::env::remove_var(k),
            }
        }
    }

    #[test]
    fn git_checkout_batches_writes_with_rfc9162_trailers_and_excludes_sidecar() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let key_path = root
            .parent()
            .unwrap()
            .join(format!("ljos-test-git-log-key-{}.key", std::process::id()));
        let prev_mode = std::env::var_os("LJOS_TRACKER_GIT");
        let prev_key = std::env::var_os("LJOS_TRACKER_LOG_KEY");
        let prev_spawn = std::env::var_os("LJOS_TRACKER_GIT_NO_SPAWN");
        let prev_root = std::env::var_os("VISSUE_ROOT");
        let prev_seat = std::env::var_os("LJOS_SEAT");
        std::env::set_var("LJOS_TRACKER_GIT", "log");
        std::env::set_var("LJOS_TRACKER_LOG_KEY", &key_path);
        std::env::set_var("LJOS_TRACKER_GIT_NO_SPAWN", "1");
        std::env::set_var("VISSUE_ROOT", root);
        std::env::set_var("LJOS_SEAT", "tester");

        let run_git = |args: &[&str]| {
            let out = crate::program("git")
                .unwrap()
                .current_dir(root)
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "git {:?} failed: {}",
                args,
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8_lossy(&out.stdout).into_owned()
        };
        run_git(&["init", "-q"]);
        run_git(&["config", "user.email", "tester@example.invalid"]);
        run_git(&["config", "user.name", "Tester"]);
        crate::write_file(root.join("README.md"), b"tracker\n").unwrap();
        run_git(&["add", "README.md"]);
        run_git(&["commit", "-q", "-m", "init"]);

        let proj_dir = root.join("Software/demo/issues");
        std::fs::create_dir_all(&proj_dir).unwrap();
        let issue_a = proj_dir.join("demo-aaaa.org");
        let issue_b = proj_dir.join("demo-bbbb.org");
        crate::write_file(
            &issue_a,
            b"* TODO Ticket A\n:PROPERTIES:\n:ID: demo-aaaa\n:END:\n",
        )
        .unwrap();
        crate::write_file(
            &issue_b,
            b"* TODO Ticket B\n:PROPERTIES:\n:ID: demo-bbbb\n:END:\n",
        )
        .unwrap();

        let out_a = record_writes(
            &issue_a,
            &[("demo-aaaa".to_string(), "filed".to_string())],
            &[],
            &[],
        );
        let out_b = record_writes(
            &issue_b,
            &[("demo-bbbb".to_string(), "noted".to_string())],
            &[],
            &[],
        );
        assert!(out_a.starts_with("tracker git: logged "), "{out_a}");
        assert!(out_b.starts_with("tracker git: logged "), "{out_b}");

        // Hot-path writes must not create git commits yet.
        assert_eq!(run_git(&["rev-list", "--count", "HEAD"]).trim(), "1");
        let porcelain = run_git(&["status", "--porcelain"]);
        assert!(
            !porcelain.contains(".sidecar"),
            "sidecar files leaked into git status: {porcelain}"
        );

        let report = flush_tracker_log(
            root,
            FlushOptions {
                push: false,
                compact: false,
                force: false,
                background: false,
                no_git: false,
            },
        )
        .unwrap();
        assert!(!report.skipped);
        assert_eq!(report.committed_paths, 2);
        assert!(report.git_commit.is_some());
        assert_eq!(run_git(&["rev-list", "--count", "HEAD"]).trim(), "2");

        let commit_body = run_git(&["log", "-1", "--format=%B"]);
        assert!(commit_body.contains("RFC9162-Origin:"), "{commit_body}");
        assert!(commit_body.contains("RFC9162-Size:"), "{commit_body}");
        assert!(commit_body.contains("RFC9162-Root:"), "{commit_body}");
        assert!(commit_body.contains("RFC9162-Verifier:"), "{commit_body}");

        let st = status(root).unwrap();
        assert_eq!(st.unflushed_writes, 0);
        assert!(st.unflushed_paths.is_empty());

        let verified = verify(root, None).unwrap();
        assert!(verified.ok, "verify errors: {:?}", verified.errors);
        assert!(verified.checkpoint_verified);
        assert!(verified.consistency_verified);
        assert_eq!(verified.entries_checked, 2);
        assert_eq!(verified.blobs_checked, 2);

        let _ = std::fs::remove_file(&key_path);
        for (k, v) in [
            ("LJOS_TRACKER_GIT", prev_mode),
            ("LJOS_TRACKER_LOG_KEY", prev_key),
            ("LJOS_TRACKER_GIT_NO_SPAWN", prev_spawn),
            ("VISSUE_ROOT", prev_root),
            ("LJOS_SEAT", prev_seat),
        ] {
            match v {
                Some(val) => std::env::set_var(k, val),
                None => std::env::remove_var(k),
            }
        }
    }

    #[test]
    fn tiles_lock_errors_name_the_writer_lock() {
        let _env_read = crate::test_env_read_lock();
        for msg in [
            "another writer holds .state/treeState.lock",
            "another writer holds .state/publish.lock",
            "Another Writer Holds .state/treeState.lock",
            "store: .state/treeState.lock busy",
            "store: .state/publish.lock busy",
            "tiles: locked",
            "LOCKED",
        ] {
            assert!(is_tiles_lock_error(msg), "{msg}");
        }
        for msg in [
            "store: disk full",
            "format: bad checkpoint",
            "Software/demo.org: root mismatch",
            "signature: note was not signed",
            "out of range: tile 4",
            "Cargo.lock: parse error",
            "other.lock: permission denied",
        ] {
            assert!(!is_tiles_lock_error(msg), "{msg}");
        }
    }

    /// A pid that has exited, planted as `.state/treeState.lock`, is removed
    /// and the sidecar opens and appends. The lock the new writer holds is
    /// this process, not the dead one.
    #[test]
    fn a_dead_pid_lock_is_cleared_and_the_sidecar_appends() {
        let _env_read = crate::test_env_read_lock();
        let mut child = crate::program("true")
            .expect("true")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn true");
        let reaped = i32::try_from(child.id()).expect("pid fits");
        assert!(child.wait().expect("wait").success());
        // SAFETY: signal 0 probes existence and does not deliver a signal.
        // Read errno before any later call: a live pid returns 0, `ESRCH` is gone.
        let rc = unsafe { libc::kill(reaped, 0) };
        let gone = std::io::Error::last_os_error();
        assert_ne!(rc, 0, "reaped pid {reaped} is still alive");
        assert_eq!(
            gone.raw_os_error(),
            Some(libc::ESRCH),
            "reaped pid {reaped} was reused"
        );
        let payloads = [format!("{reaped}\n"), format!("{}\n", 999_999_999i32)];
        for payload in payloads {
            let dir = tempfile::tempdir().unwrap();
            let store = PackStore::open(dir.path().join("pack")).unwrap();
            store
                .put(".state/treeState.lock", payload.as_bytes())
                .unwrap();
            let mut sidecar = open_sidecar_recovering_stale_lock(&store).unwrap_or_else(|err| {
                panic!("stale lock {payload:?} was not cleared: {err}");
            });
            sidecar
                .put("issues/demo.org", b"* TODO\n", BTreeMap::new())
                .expect("append");
            let held = store
                .get(".state/treeState.lock")
                .unwrap()
                .expect("the new writer holds the lock");
            let text = String::from_utf8(held).unwrap();
            assert_eq!(text.trim(), std::process::id().to_string(), "{payload}");
            assert_ne!(text.trim(), payload.trim(), "{payload}");
        }
    }

    /// The current process's lock is a live writer. Opening must fail and
    /// the payload must stay. Empty, corrupt, non-positive and init payloads
    /// are not a dead pid either, including `EPERM` from `kill(1, 0)`.
    #[test]
    fn a_live_or_unreadable_lock_is_not_cleared() {
        let _env_read = crate::test_env_read_lock();
        let live = format!("{}\n", std::process::id());
        let dir = tempfile::tempdir().unwrap();
        let store = PackStore::open(dir.path().join("pack")).unwrap();
        store.put(".state/treeState.lock", live.as_bytes()).unwrap();
        let err = open_sidecar_recovering_stale_lock(&store)
            .err()
            .expect("live lock");
        let rfc9162_log::Error::Tiles(msg) = &err else {
            panic!("expected a tiles lock error, got {err}");
        };
        assert!(is_tiles_lock_error(msg), "{msg}");
        assert!(msg.contains("treeState.lock"), "{msg}");
        let still = store.get(".state/treeState.lock").unwrap().unwrap();
        assert_eq!(still, live.as_bytes());

        let kept: &[&[u8]] = &[
            b"",
            b"\n",
            b"nope\n",
            b"12\n34",
            b"-4\n",
            b"0\n",
            b"1\n",
            b"\xFFpid\n",
        ];
        for &payload in kept {
            store.put(".state/treeState.lock", payload).unwrap();
            assert!(
                !clear_dead_pid_lock(&store, ".state/treeState.lock"),
                "{}",
                String::from_utf8_lossy(payload)
            );
            assert_eq!(
                store.get(".state/treeState.lock").unwrap().unwrap(),
                payload
            );
        }
    }
    #[test]
    fn record_writes_status_states_local_and_remote_visibility() {
        let _env_read = crate::test_env_read_lock();
        let sans_git = record_writes_status(false, false, true, None);
        assert!(sans_git.contains("sans-git sidecar"), "{sans_git}");
        assert!(sans_git.contains("saved locally only"), "{sans_git}");
        assert!(
            sans_git.contains("other machines: not visible (no git checkout)"),
            "{sans_git}"
        );

        let pending = record_writes_status(true, false, true, None);
        assert!(
            pending.contains("saved locally in sidecar (git commit pending)"),
            "{pending}"
        );
        assert!(
            pending.contains("other machines: not visible until `ljos tracker flush`"),
            "{pending}"
        );

        let push_off = record_writes_status(true, true, false, None);
        assert!(
            push_off.contains("background local git commit scheduled"),
            "{push_off}"
        );
        assert!(
            push_off.contains("other machines: not visible (LJOS_TRACKER_GIT_PUSH is off)"),
            "{push_off}"
        );

        let no_remote = record_writes_status(true, true, true, Some(&SafePushCheck::NoRemote));
        assert!(
            no_remote.contains("background local git commit scheduled"),
            "{no_remote}"
        );
        assert!(
            no_remote.contains("other machines: not visible (no git remote)"),
            "{no_remote}"
        );

        let wrong_target = record_writes_status(
            true,
            true,
            true,
            Some(&SafePushCheck::TargetNotOriginDefault),
        );
        assert!(
            wrong_target.contains("background local git commit scheduled"),
            "{wrong_target}"
        );
        assert!(
            wrong_target.contains("push skipped (push target is not origin default branch)"),
            "{wrong_target}"
        );
        assert!(
            wrong_target.contains("other machines: not visible"),
            "{wrong_target}"
        );

        let non_tracker =
            record_writes_status(true, true, true, Some(&SafePushCheck::NonTrackerUnpushed));
        assert!(
            non_tracker.contains("background local git commit scheduled"),
            "{non_tracker}"
        );
        assert!(
            non_tracker.contains("push skipped (unpushed non-tracker commits)"),
            "{non_tracker}"
        );
        assert!(
            non_tracker.contains("other machines: not visible"),
            "{non_tracker}"
        );

        let unresolved = record_writes_status(true, true, true, Some(&SafePushCheck::Unresolved));
        assert!(
            unresolved.contains("background git commit scheduled"),
            "{unresolved}"
        );
        assert!(
            unresolved.contains("push follows if origin's default branch is the push target"),
            "{unresolved}"
        );
        assert!(!unresolved.contains("push skipped"), "{unresolved}");

        let dest = tracker_sync::PushDestination {
            remote: "origin".to_string(),
            branch: "main".to_string(),
        };
        let pushing = record_writes_status(true, true, true, Some(&SafePushCheck::Eligible(dest)));
        assert!(
            pushing.contains("background git commit and push scheduled"),
            "{pushing}"
        );
        assert!(
            pushing.contains("other machines: not visible until flush finishes"),
            "{pushing}"
        );

        for line in [
            sans_git,
            pending,
            push_off,
            no_remote,
            wrong_target,
            non_tracker,
            unresolved,
            pushing,
        ] {
            assert!(!line.contains("async git flush scheduled"), "{line}");
        }
    }
}
