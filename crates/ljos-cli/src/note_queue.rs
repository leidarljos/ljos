//! Memory copies the pack did not take because it was down or did not know
//! this seat.
//!
//! `ljos note` writes the logbook line first, then a `note` atom to the
//! pack. When the pack is off, not answering, or answers 401, the fitted
//! copy waits here, one JSON line per copy. The next command that may
//! send it tries under the remember budget, and tries once more if the
//! pack is still busy. `ljos search` and `ljos sitting` say when a lesson
//! is still waiting. `ljos doctor` only counts it. A copy the pack would refuse is kept in the
//! memory slot with its label and leaves the queue. A line left from
//! before that rule is cut to what the pack takes on the next send, and
//! the original stays in the slot. A note that has to wait stays queued.
//! Later notes are still tried. The queue holds one entry per issue, text,
//! workspace, kind, persona, transient horizon and validity window,
//! and, for a lesson, the atoms it closes. The seat that queued the copy
//! stays on the row, so a later seat does not take it. packsetd answers an
//! identical issue and text with the claim it already holds, so a resend
//! after a lost answer stores nothing new.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const SEAL_CLAIM_TTL_SECS: u64 = 120;
static SEAL_CLAIM_SEQ: AtomicU64 = AtomicU64::new(0);

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn next_claim_owner() -> String {
    let seq = SEAL_CLAIM_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{}-{seq}", std::process::id())
}

fn default_kind() -> String {
    "note".into()
}

/// One memory waiting for the pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Queued {
    pub issue: String,
    pub text: String,
    /// The pack workspace the note was meant for.
    pub workspace: String,
    /// Unix seconds when the pack did not take it.
    pub at: u64,
    /// `note` or `lesson`. A line written before this field reads as `note`.
    #[serde(default = "default_kind")]
    pub kind: String,
    /// Atoms a queued lesson closes. Empty for a note, and for a lesson
    /// that closes nothing. A line written before this field reads as empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub supersedes: Vec<String>,
    /// The seat that queued the copy. Empty on a line written before this
    /// field. The seat that drains the queue does not replace it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub seat: String,
    /// The memory slot (`<tracker>/.ljos/memory`) the copy belongs to.
    /// Empty on a line written before this field.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub home: String,
    /// The tracker project recorded on a queued lesson. Empty when none
    /// was named, or on a line written before this field.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub project: String,
    /// Persona named with `--as`. Empty when none was named, or on a line
    /// written before this field.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub persona: String,
    /// `--transient` on the remember that queued this lesson. A line
    /// written before this field is standing.
    #[serde(default, skip_serializing_if = "is_false")]
    pub transient: bool,
    /// `--valid-from` day, `YYYY-MM-DD`. Empty when the lesson has no
    /// start, or on a line written before this field.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub valid_from: String,
    /// `--valid-to` day, `YYYY-MM-DD`. Empty when the lesson has no end,
    /// or on a line written before this field.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub valid_to: String,
    /// The post body an idle remember would send. Null on a line written
    /// before this field. The drain posts this body when it is an object.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub body: Value,
    /// Earliest unix second when a deterministic-mismatch wait should be
    /// tried again. Absent on lines written before this field and on rows
    /// that have not hit a deterministic mismatch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_retry_at: Option<u64>,
    /// Number of deterministic-mismatch waits recorded for this row.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub wait_count: u32,
}

fn is_false(flag: &bool) -> bool {
    !*flag
}

fn is_zero(count: &u32) -> bool {
    *count == 0
}

/// Cooldown in seconds before re-posting a queued row whose previous send
/// returned a different atom than the queued row. The wait doubles after
/// each mismatch and stops at one hour, so a real mismatch does not retry
/// on every git ref update.
const DETERMINISTIC_WAIT_COOLDOWN_SECS: u64 = 300;

/// Upper bound in seconds for deterministic-mismatch exponential backoff.
const DETERMINISTIC_WAIT_MAX_COOLDOWN_SECS: u64 = 3600;

fn deterministic_cooldown_secs(wait_count: u32) -> u64 {
    DETERMINISTIC_WAIT_COOLDOWN_SECS
        .saturating_mul(1u64 << wait_count.min(4))
        .min(DETERMINISTIC_WAIT_MAX_COOLDOWN_SECS)
}

fn now_unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Whether `reason` is a deterministic mismatch where the pack already
/// holds a different atom for the same key and immediate retries repeat
/// the same answer.
#[must_use]
pub(crate) fn is_deterministic_mismatch(reason: &str) -> bool {
    reason.contains("not this queued lesson")
}

impl Queued {
    pub(crate) fn same(&self, other: &Self) -> bool {
        self.issue.trim() == other.issue.trim()
            && self.text.trim() == other.text.trim()
            && self.workspace == other.workspace
            && self.kind == other.kind
            && self.supersedes == other.supersedes
            && self.seat == other.seat
            && self.home == other.home
            && self.project.trim() == other.project.trim()
            && self.persona.trim() == other.persona.trim()
            && self.transient == other.transient
            && self.valid_from.trim() == other.valid_from.trim()
            && self.valid_to.trim() == other.valid_to.trim()
    }
}

/// What one send says about a queued note.
pub enum Sent {
    /// The pack holds it, under this id.
    Kept(String),
    /// The pack refused it; the reason. The note leaves the queue.
    /// The caller keeps the text in the memory slot.
    Refused(String),
    /// The pack did not answer. The note stays queued. Later notes are
    /// still tried, so one waiting row does not stall the rest.
    Wait(String),
}

/// Lease on a queued seal while one drainer runs it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SealClaim {
    pub owner: String,
    pub at: u64,
}

/// One ticket whose atom log could not be sealed when finish queued a
/// write or found the pack busy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueuedSeal {
    pub issue: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub root: String,
    pub at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claim: Option<SealClaim>,
}

impl QueuedSeal {
    pub(crate) fn same(&self, other: &Self) -> bool {
        self.issue.trim() == other.issue.trim() && self.root.trim() == other.root.trim()
    }
}

fn issue_has_pending_note(dir: &Path, issue: &str) -> bool {
    if !queue_exists(dir) {
        return false;
    }
    let needle = issue.trim();
    read(dir).iter().any(|note| note.issue.trim() == needle)
}

fn claim_is_active(claim: Option<&SealClaim>, now: u64) -> bool {
    claim.is_some_and(|held| now.saturating_sub(held.at) < SEAL_CLAIM_TTL_SECS)
}

/// What one queued seal attempt did.
pub enum SealOutcome {
    /// The ticket's atoms were sealed.
    Sealed(String),
    /// Nothing needed sealing.
    Nothing,
    /// The pack or a queued lesson is not ready. The seal stays queued.
    Wait(String),
    /// Sealing failed and will not succeed on a retry. The seal leaves.
    Drop(String),
}

/// What a drain did.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Drained {
    /// Issue and pack id of each note the pack now holds.
    pub kept: Vec<(String, String)>,
    /// Issue and reason of each note the pack refused.
    pub refused: Vec<(String, String)>,
    /// Notes still waiting.
    pub left: usize,
    /// Why a waiting note did not go, preferring a transient or down-writer
    /// reason over a deterministic-mismatch cooldown.
    pub waiting_on: Option<String>,
    /// Queue bytes that were not a note, moved out before a rewrite.
    pub set_aside: Vec<SetAside>,
    /// Every remaining row was already cooling after a deterministic
    /// mismatch, and this drain did not send. Callers stay quiet so a git
    /// ref update does not print the queue on every hook.
    pub parked: bool,
    /// Issue and sync detail for each queued ticket log sealed this drain.
    pub sealed: Vec<(String, String)>,
    /// Issue and reason for each queued seal that failed for good.
    pub seals_dropped: Vec<(String, String)>,
    /// Queued seals still waiting.
    pub seals_left: usize,
    /// Why the first waiting seal did not run, when one did not.
    pub seal_waiting_on: Option<String>,
    /// Seal queue bytes that were not a seal, moved out before a rewrite.
    pub seals_set_aside: Vec<SetAside>,
}

/// Bytes of the queue a rewrite moved to a file beside it rather than
/// drop: complete lines that did not parse and a last line without its
/// newline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetAside {
    pub path: PathBuf,
    pub bytes: usize,
}

/// The state dir that holds the queue: [`crate::state_base_dir`].
#[must_use]
pub fn state_dir() -> PathBuf {
    crate::state_base_dir()
}

fn queue_file(dir: &Path) -> PathBuf {
    dir.join("note-queue.jsonl")
}

fn seal_queue_file(dir: &Path) -> PathBuf {
    dir.join("seal-queue.jsonl")
}

/// Whether `dir` already holds the queue file. A missing directory or a
/// missing file is false, and neither this nor a later read creates them.
pub(crate) fn queue_exists(dir: &Path) -> bool {
    let path = queue_file(dir);
    let Ok((opened, name)) = crate::open_state_dir(&path) else {
        return false;
    };
    crate::open_regular_at(&opened, &name, &path, libc::O_RDONLY, 0).is_ok()
}

/// Whether `dir` already holds the seal queue file. A missing directory or
/// a missing file is false, and neither this nor a later read creates them.
pub(crate) fn seal_queue_exists(dir: &Path) -> bool {
    let path = seal_queue_file(dir);
    let Ok((opened, name)) = crate::open_state_dir(&path) else {
        return false;
    };
    crate::open_regular_at(&opened, &name, &path, libc::O_RDONLY, 0).is_ok()
}

fn lock_file(dir: &Path) -> PathBuf {
    dir.join("note-queue.lock")
}

fn lock(dir: &Path) -> crate::CommitLock {
    let _ = std::fs::create_dir_all(dir);
    crate::CommitLock::acquire_private(&lock_file(dir))
}

/// The queue lock in `dir` when another ljos holds it now, queueing or
/// sending; tried without waiting for it.
#[must_use]
pub fn busy_in(dir: &Path) -> Option<PathBuf> {
    let lock = lock_file(dir);
    crate::CommitLock::is_held_private(&lock).then_some(lock)
}

fn read(dir: &Path) -> Vec<Queued> {
    read_split(dir).0
}

/// The queue's notes, and its bytes that are not one: each complete line
/// that does not parse, and a last line without its newline. Under the
/// lock no writer is part way through that last line; every append holds
/// it.
fn read_split(dir: &Path) -> (Vec<Queued>, Vec<u8>) {
    let bytes = crate::read_state_file(&queue_file(dir)).unwrap_or_default();
    let mut notes = Vec::new();
    let mut unread = Vec::new();
    for line in bytes.split_inclusive(|&b| b == b'\n') {
        match line.strip_suffix(b"\n").map(serde_json::from_slice) {
            Some(Ok(note)) => notes.push(note),
            _ if line == b"\n" => {}
            _ => unread.extend_from_slice(line),
        }
    }
    (notes, unread)
}

/// Where a rewrite on this day puts the queue bytes it could not read.
fn damaged_file(dir: &Path) -> PathBuf {
    dir.join(format!(
        "note-queue.jsonl.{}.damaged",
        chrono::Utc::now().format("%Y-%m-%d")
    ))
}

/// [`set_aside_at`] for `dir`, opened the way every state-log open is: a
/// link in place of `dir` is refused and lists nothing.
#[must_use]
pub fn set_aside_in(dir: &Path) -> Vec<(PathBuf, u64)> {
    match crate::open_state_dir(&queue_file(dir)) {
        Ok((fd, _)) => set_aside_at(&fd, dir),
        Err(_) => Vec::new(),
    }
}

/// The damaged files a rewrite left in the state dir open as `fd`, named
/// below `dir`, with their sizes, oldest day first. Each name is listed
/// and stated through `fd`, without following a link and without opening
/// one, so name and size come from the same directory; a link or
/// anything else that is not a regular file is left out, since a send
/// never writes through one.
#[must_use]
pub fn set_aside_at(fd: &std::fs::File, dir: &Path) -> Vec<(PathBuf, u64)> {
    damaged_at(fd, dir, "note-queue.jsonl.")
}

/// The damaged files a seal-queue rewrite left, oldest day first.
#[must_use]
pub fn seal_set_aside_at(fd: &std::fs::File, dir: &Path) -> Vec<(PathBuf, u64)> {
    damaged_at(fd, dir, "seal-queue.jsonl.")
}

fn damaged_at(fd: &std::fs::File, dir: &Path, prefix: &str) -> Vec<(PathBuf, u64)> {
    let Ok(names) = crate::deedbag::list_names(fd) else {
        return Vec::new();
    };
    let mut found: Vec<(PathBuf, u64)> = names
        .iter()
        .filter_map(|name| {
            let text = name.to_str().ok()?;
            text.strip_prefix(prefix)?.strip_suffix(".damaged")?;
            let st = crate::deedbag::stat_at(fd, name).ok()??;
            let size = u64::try_from(st.st_size).ok()?;
            ((st.st_mode & libc::S_IFMT) == libc::S_IFREG).then(|| (dir.join(text), size))
        })
        .collect();
    found.sort();
    found
}

/// Add `unread` to the day's damaged file and put it on disk, before the
/// rewrite that leaves those bytes out of the queue.
fn set_aside(dir: &Path, unread: &[u8]) -> Result<Option<SetAside>> {
    set_aside_file(&damaged_file(dir), unread)
}

fn set_aside_file(path: &Path, unread: &[u8]) -> Result<Option<SetAside>> {
    if unread.is_empty() {
        return Ok(None);
    }
    let path = path.to_path_buf();
    crate::append_locked_row(&path, unread, crate::Durability::Durable)
        .and_then(|()| crate::sync_state_file(&path))
        .with_context(|| format!("set aside unreadable queue bytes in {}", path.display()))?;
    Ok(Some(SetAside {
        path,
        bytes: unread.len(),
    }))
}

/// Rewrite the queue to `notes`. `unread`, what [`read_split`] could not
/// read, is set aside first, so a rewrite drops no byte it could not
/// parse.
fn write(dir: &Path, notes: &[Queued], unread: &[u8]) -> Result<Option<SetAside>> {
    let _durable = crate::bookkeep::durable_write();
    let aside = set_aside(dir, unread)?;
    let path = queue_file(dir);
    if notes.is_empty() {
        // Opened, not stat'ed through the path: a dangling link is refused
        // instead of read as no queue.
        let present = crate::open_state_dir(&path)
            .and_then(|(fd, name)| crate::open_regular_at(&fd, &name, &path, libc::O_RDONLY, 0));
        match present {
            Ok(_) => crate::rewrite_state_file(&path, b"")
                .with_context(|| format!("empty {}", path.display()))?,
            Err(err) if err.raw_os_error() == Some(libc::ENOENT) => {}
            Err(err) => return Err(err).with_context(|| format!("empty {}", path.display())),
        }
        return Ok(aside);
    }
    let mut body = String::new();
    for note in notes {
        body.push_str(&serde_json::to_string(note)?);
        body.push('\n');
    }
    crate::rewrite_state_file(&path, body.as_bytes())
        .with_context(|| format!("replace {}", path.display()))?;
    Ok(aside)
}

/// The notes waiting in `dir`, oldest first.
///
/// A read does not create `dir` or `note-queue.lock`. The directory and
/// the lock appear when a lesson is queued, after the pack stays busy.
#[must_use]
pub fn pending_in(dir: &Path) -> Vec<Queued> {
    if !queue_exists(dir) {
        return Vec::new();
    }
    read(dir)
}

fn read_seals(dir: &Path) -> Vec<QueuedSeal> {
    read_seals_split(dir).0
}

/// The seal queue's rows, and its bytes that are not one. Every append
/// holds the lock, so a torn last row seen under it is damage.
fn read_seals_split(dir: &Path) -> (Vec<QueuedSeal>, Vec<u8>) {
    let bytes = crate::read_state_file(&seal_queue_file(dir)).unwrap_or_default();
    let mut seals = Vec::new();
    let mut unread = Vec::new();
    for line in bytes.split_inclusive(|&b| b == b'\n') {
        match line.strip_suffix(b"\n").map(serde_json::from_slice) {
            Some(Ok(seal)) => seals.push(seal),
            _ if line == b"\n" => {}
            _ => unread.extend_from_slice(line),
        }
    }
    (seals, unread)
}

fn seal_damaged_file(dir: &Path) -> PathBuf {
    dir.join(format!(
        "seal-queue.jsonl.{}.damaged",
        chrono::Utc::now().format("%Y-%m-%d")
    ))
}

fn write_seals(dir: &Path, seals: &[QueuedSeal], unread: &[u8]) -> Result<Option<SetAside>> {
    let _durable = crate::bookkeep::durable_write();
    let aside = set_aside_file(&seal_damaged_file(dir), unread)?;
    let path = seal_queue_file(dir);
    if seals.is_empty() {
        let present = crate::open_state_dir(&path)
            .and_then(|(fd, name)| crate::open_regular_at(&fd, &name, &path, libc::O_RDONLY, 0));
        match present {
            Ok(_) => crate::rewrite_state_file(&path, b"")
                .with_context(|| format!("empty {}", path.display()))?,
            Err(err) if err.raw_os_error() == Some(libc::ENOENT) => {}
            Err(err) => return Err(err).with_context(|| format!("empty {}", path.display())),
        }
        return Ok(aside);
    }
    let mut body = String::new();
    for seal in seals {
        body.push_str(&serde_json::to_string(seal)?);
        body.push('\n');
    }
    crate::rewrite_state_file(&path, body.as_bytes())
        .with_context(|| format!("replace {}", path.display()))?;
    Ok(aside)
}

/// The ticket seals waiting in `dir`, oldest first. A read does not create
/// `dir` or the queue lock.
#[must_use]
pub fn pending_seals_in(dir: &Path) -> Vec<QueuedSeal> {
    if !seal_queue_exists(dir) {
        return Vec::new();
    }
    read_seals(dir)
}

/// Add `seal` to the seal queue in `dir`. `false` when that ticket and
/// root already wait there.
///
/// # Errors
///
/// The seal queue file cannot be written.
pub fn push_seal_in(dir: &Path, seal: QueuedSeal) -> Result<bool> {
    let _held = lock(dir);
    if read_seals(dir).iter().any(|seen| seen.same(&seal)) {
        return Ok(false);
    }
    let path = seal_queue_file(dir);
    let mut line = serde_json::to_string(&seal)?;
    line.push('\n');
    crate::append_locked_row(&path, line.as_bytes(), crate::Durability::Durable)
        .with_context(|| format!("append {}", path.display()))?;
    Ok(true)
}

/// Replace the waiting memories in `dir`.
///
/// # Errors
///
/// The queue file cannot be rewritten.
pub fn replace_in(dir: &Path, notes: Vec<Queued>) -> Result<()> {
    let _held = lock(dir);
    let (_, unread) = read_split(dir);
    write(dir, &notes, &unread).map(drop)
}

/// Fit the waiting memories in `dir` with `fit` and set aside the bytes
/// that are not a memory, rewriting the queue only when either changes
/// it. Reading and rewriting under one lock keeps a note queued between
/// them.
///
/// # Errors
///
/// The queue file cannot be rewritten, or the bytes cannot be set aside.
pub fn tidy_in(
    dir: &Path,
    fit: impl FnOnce(Vec<Queued>) -> Vec<Queued>,
) -> Result<Option<SetAside>> {
    let _held = lock(dir);
    let (notes, unread) = read_split(dir);
    let fitted = fit(notes.clone());
    if fitted == notes && unread.is_empty() {
        return Ok(None);
    }
    write(dir, &fitted, &unread)
}

/// Add `note` to the queue in `dir`. `false` when the same copy already
/// waits there, including the atoms a lesson closes.
///
/// # Errors
///
/// The queue file cannot be written or synced.
pub fn push_in(dir: &Path, note: Queued) -> Result<bool> {
    let _held = lock(dir);
    if read(dir).iter().any(|seen| seen.same(&note)) {
        return Ok(false);
    }
    let path = queue_file(dir);
    let created = !queue_exists(dir);
    let mut line = serde_json::to_string(&note)?;
    line.push('\n');
    crate::append_locked_row(&path, line.as_bytes(), crate::Durability::Durable)
        .with_context(|| format!("append {}", path.display()))?;
    std::fs::File::open(&path)
        .and_then(|file| file.sync_all())
        .with_context(|| format!("sync {}", path.display()))?;
    #[cfg(unix)]
    if created {
        std::fs::File::open(dir)
            .and_then(|file| file.sync_all())
            .with_context(|| format!("sync {}", dir.display()))?;
    }
    #[cfg(not(unix))]
    let _ = created;
    Ok(true)
}

/// Drop the one waiting row that is the same write as `note`.
///
/// The row matches by [`Queued::same`], the same check [`drain_in`] uses
/// when it removes one finished note. `false` when that row was not
/// waiting. When the queue is then empty, the file is removed so a stored lesson
/// does not leave an empty spool.
///
/// # Errors
///
/// The queue file cannot be rewritten or removed.
pub fn drop_text_in(dir: &Path, note: &Queued) -> Result<bool> {
    if !queue_exists(dir) {
        return Ok(false);
    }
    let _held = lock(dir);
    let (mut notes, unread) = read_split(dir);
    let Some(at) = notes.iter().position(|row| row.same(note)) else {
        return Ok(false);
    };
    notes.remove(at);
    if notes.is_empty() && unread.is_empty() {
        let path = queue_file(dir);
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(true),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(true),
            Err(err) => Err(err).with_context(|| format!("remove {}", path.display())),
        }
    } else {
        write(dir, &notes, &unread)?;
        Ok(true)
    }
}

/// Send each waiting note in `dir` through `send`, oldest first. A kept
/// or refused note leaves the queue. A note that has to wait stays, and
/// the drain still tries every later note.
///
/// # Errors
///
/// The queue file cannot be rewritten.
pub fn drain_in(dir: &Path, mut send: impl FnMut(&Queued) -> Sent) -> Result<Drained> {
    // The queue lock is the file's. Holding it across the pack post is
    // what made `ljos finish` wait out another seat's lesson. The post
    // runs outside the lock. The rewrite takes the lock again and drops
    // only the notes this drain finished, so a note queued during the
    // post stays.
    let held = lock(dir);
    let (notes, unread) = read_split(dir);
    let mut done = Drained::default();
    if notes.is_empty() {
        if !unread.is_empty() {
            done.set_aside.extend(write(dir, &[], &unread)?);
        }
        return Ok(done);
    }
    drop(held);
    let now = now_unix_secs();
    let mut finished = Vec::with_capacity(notes.len());
    let mut backoff_updates: Vec<(&Queued, u32, u64)> = Vec::new();
    let mut skipped_cooldown = false;
    let mut deterministic_waiting_on: Option<String> = None;
    let mut transient_waiting_on: Option<String> = None;
    for note in &notes {
        if note.next_retry_at.is_some_and(|until| until > now) {
            skipped_cooldown = true;
            if deterministic_waiting_on.is_none() {
                deterministic_waiting_on = Some(
                    "waiting for cooldown after atom mismatch (not this queued lesson)".into(),
                );
            }
            continue;
        }
        match send(note) {
            Sent::Kept(id) => {
                done.kept.push((note.issue.clone(), id));
                finished.push(note);
            }
            Sent::Refused(why) => {
                done.refused.push((note.issue.clone(), why));
                finished.push(note);
            }
            Sent::Wait(why) => {
                if is_deterministic_mismatch(&why) {
                    let cooldown = deterministic_cooldown_secs(note.wait_count);
                    let count = note.wait_count.saturating_add(1);
                    let until = now.saturating_add(cooldown);
                    backoff_updates.push((note, count, until));
                    if deterministic_waiting_on.is_none() {
                        deterministic_waiting_on = Some(why);
                    }
                } else if transient_waiting_on.is_none() {
                    transient_waiting_on = Some(why);
                }
            }
        }
    }
    done.waiting_on = transient_waiting_on.or(deterministic_waiting_on);
    if skipped_cooldown && finished.is_empty() && backoff_updates.is_empty() && unread.is_empty() {
        done.left = notes.len();
        done.parked = true;
        return Ok(done);
    }
    let _held = lock(dir);
    let (mut rest, unread) = read_split(dir);
    for note in finished {
        if let Some(at) = rest.iter().position(|row| row.same(note)) {
            rest.remove(at);
        }
    }
    for (note, count, until) in backoff_updates {
        if let Some(row) = rest.iter_mut().find(|row| row.same(note)) {
            row.wait_count = count;
            row.next_retry_at = Some(until);
        }
    }
    done.left = rest.len();
    done.set_aside.extend(write(dir, &rest, &unread)?);
    Ok(done)
}

/// Lock-checked handle passed to a seal callback so it can verify no note
/// entered for the ticket right before the seal runs.
pub struct SealGate<'a> {
    dir: &'a Path,
    claimed: &'a QueuedSeal,
    claim: &'a SealClaim,
}

impl SealGate<'_> {
    /// `Wait` when this drainer lost its claim or a note for the ticket
    /// arrived after the claim was taken.
    #[must_use]
    pub fn wait_if_blocked(&self) -> Option<SealOutcome> {
        let still_claimed;
        let has_note;
        {
            let _held = lock(self.dir);
            still_claimed = read_seals(self.dir).iter().any(|row| {
                row.same(self.claimed)
                    && row
                        .claim
                        .as_ref()
                        .is_some_and(|cur| cur.owner == self.claim.owner && cur.at == self.claim.at)
            });
            has_note = issue_has_pending_note(self.dir, &self.claimed.issue);
        }
        if !still_claimed {
            return Some(SealOutcome::Wait("seal claim expired".into()));
        }
        if has_note {
            return Some(SealOutcome::Wait("queued note still pending".into()));
        }
        None
    }
}

/// Claim each waiting ticket seal in `dir` under the queue lock before
/// running it through `run`, oldest first. A row whose ticket still has a
/// pending note, or an active claim from another drainer, is skipped.
/// Reconciliation matches only the claim token taken here.
///
/// # Errors
///
/// The seal queue file cannot be rewritten.
pub fn drain_seals_in(
    dir: &Path,
    done: &mut Drained,
    mut run: impl FnMut(&QueuedSeal, &SealGate<'_>) -> SealOutcome,
) -> Result<()> {
    if !seal_queue_exists(dir) {
        return Ok(());
    }
    let mut visited: Vec<QueuedSeal> = Vec::new();
    loop {
        let held = lock(dir);
        let (mut seals, unread) = read_seals_split(dir);
        let now = now_secs();
        let mut pick = None;
        for (idx, row) in seals.iter().enumerate() {
            if visited.iter().any(|seen| seen.same(row)) {
                continue;
            }
            if claim_is_active(row.claim.as_ref(), now) {
                if done.seal_waiting_on.is_none() {
                    done.seal_waiting_on = Some("another seal is running".into());
                }
                continue;
            }
            if issue_has_pending_note(dir, &row.issue) {
                if done.seal_waiting_on.is_none() {
                    done.seal_waiting_on = Some("queued note still pending".into());
                }
                visited.push(row.clone());
                continue;
            }
            pick = Some(idx);
            break;
        }
        let Some(idx) = pick else {
            done.seals_left = seals.len();
            if !unread.is_empty() {
                done.seals_set_aside
                    .extend(write_seals(dir, &seals, &unread)?);
            }
            return Ok(());
        };
        let claim = SealClaim {
            owner: next_claim_owner(),
            at: now,
        };
        seals[idx].claim = Some(claim.clone());
        let claimed = seals[idx].clone();
        done.seals_set_aside
            .extend(write_seals(dir, &seals, &unread)?);
        drop(held);

        let gate = SealGate {
            dir,
            claimed: &claimed,
            claim: &claim,
        };
        let outcome = run(&claimed, &gate);

        let _held = lock(dir);
        let (mut rest, unread) = read_seals_split(dir);
        let Some(at) = rest.iter().position(|row| {
            row.same(&claimed)
                && row
                    .claim
                    .as_ref()
                    .is_some_and(|cur| cur.owner == claim.owner && cur.at == claim.at)
        }) else {
            done.seals_left = rest.len();
            visited.push(claimed);
            continue;
        };
        match outcome {
            SealOutcome::Sealed(said) => {
                if issue_has_pending_note(dir, &claimed.issue) {
                    rest[at].claim = None;
                    if done.seal_waiting_on.is_none() {
                        done.seal_waiting_on = Some("queued note still pending".into());
                    }
                    visited.push(claimed);
                } else {
                    rest.remove(at);
                    done.sealed.push((claimed.issue.clone(), said));
                }
            }
            SealOutcome::Nothing => {
                if issue_has_pending_note(dir, &claimed.issue) {
                    rest[at].claim = None;
                    if done.seal_waiting_on.is_none() {
                        done.seal_waiting_on = Some("queued note still pending".into());
                    }
                    visited.push(claimed);
                } else {
                    rest.remove(at);
                }
            }
            SealOutcome::Drop(why) => {
                rest.remove(at);
                done.seals_dropped.push((claimed.issue.clone(), why));
            }
            SealOutcome::Wait(why) => {
                rest[at].claim = None;
                if done.seal_waiting_on.is_none() {
                    done.seal_waiting_on = Some(why);
                }
                visited.push(claimed);
            }
        }
        done.seals_left = rest.len();
        done.seals_set_aside
            .extend(write_seals(dir, &rest, &unread)?);
    }
}

/// The lines a drain prints: what went, what the pack refused, and what
/// still waits. Empty when nothing was queued.
#[must_use]
pub fn drained_lines(done: &Drained) -> String {
    let mut out = String::new();
    if !done.kept.is_empty() {
        let ids: Vec<String> = done
            .kept
            .iter()
            .map(|(issue, id)| format!("{issue} {}", id.chars().take(8).collect::<String>()))
            .collect();
        out.push_str(&format!(
            "memory: sent {} queued note(s): {}\n",
            done.kept.len(),
            ids.join(", ")
        ));
    }
    if !done.sealed.is_empty() {
        let mut issues: Vec<&str> = Vec::new();
        for (issue, _) in &done.sealed {
            if !issues.contains(&issue.as_str()) {
                issues.push(issue.as_str());
            }
        }
        out.push_str(&format!(
            "sync: sealed queued ticket(s): {}\n",
            issues.join(", ")
        ));
    }
    for (issue, why) in &done.seals_dropped {
        out.push_str(&format!(
            "sync: dropped queued seal for {issue} ({why}); run `ljos sync`\n"
        ));
    }
    for (issue, why) in &done.refused {
        out.push_str(&format!(
            "memory: the pack refused the queued note on {issue} ({why}); it stays on the logbook\n"
        ));
    }
    for aside in &done.set_aside {
        out.push_str(&format!(
            "memory: moved {} byte(s) of the note queue that are not a note to {}; they were not sent\n",
            aside.bytes,
            aside.path.display()
        ));
    }
    for aside in &done.seals_set_aside {
        out.push_str(&format!(
            "sync: moved {} byte(s) of the seal queue that are not a seal to {}; they were not run, so run `ljos sync`.\n",
            aside.bytes,
            aside.path.display()
        ));
    }
    if done.left > 0 && !done.parked {
        out.push_str(&format!(
            "memory: {} note(s) still queued (the lesson is safe and will be sent automatically; {})\n",
            done.left,
            done.waiting_on
                .as_deref()
                .unwrap_or("the pack did not answer")
        ));
    }
    if done.seals_left > 0 {
        out.push_str(&format!(
            "sync: {} ticket seal(s) still queued ({})\n",
            done.seals_left,
            done.seal_waiting_on
                .as_deref()
                .unwrap_or("waiting for pack")
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(issue: &str, text: &str) -> Queued {
        Queued {
            issue: issue.into(),
            text: text.into(),
            workspace: "ws".into(),
            at: 1,
            kind: "note".into(),
            supersedes: Vec::new(),
            seat: String::new(),
            home: String::new(),
            project: String::new(),
            persona: String::new(),
            transient: false,
            valid_from: String::new(),
            valid_to: String::new(),
            body: Value::Null,
            next_retry_at: None,
            wait_count: 0,
        }
    }

    fn test_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/note-queue")
            .join(format!("pid-{}", std::process::id()))
    }

    fn dir(name: &str) -> PathBuf {
        let dir = test_root().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_read_does_not_create_the_queue_dir_or_the_lock() {
        let _env_read = crate::test_env_read_lock();
        let root = test_root().join("absent-read");
        let _ = std::fs::remove_dir_all(&root);
        let missing = root.join("ljos");
        assert!(pending_in(&missing).is_empty());
        assert!(!missing.exists(), "a read created {}", missing.display());
        assert!(!lock_file(&missing).exists());
        let present = dir("empty-read");
        assert!(pending_in(&present).is_empty());
        assert!(!lock_file(&present).exists());
    }

    #[test]
    fn an_old_line_without_kind_is_a_note() {
        let _env_read = crate::test_env_read_lock();
        let dir = dir("old");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            dir.join("note-queue.jsonl"),
            "{\"issue\":\"p-1\",\"text\":\"one line\",\"workspace\":\"ws\",\"at\":1}\n",
        )
        .unwrap();
        let pending = pending_in(&dir);
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].kind, "note");
        assert_eq!(pending[0].text, "one line");
        assert!(pending[0].supersedes.is_empty());
        assert!(pending[0].seat.is_empty());
        assert!(pending[0].home.is_empty());
    }

    #[test]
    fn a_lesson_that_closes_another_atom_is_a_different_copy() {
        let _env_read = crate::test_env_read_lock();
        let dir = dir("closes");
        let mut lesson = note("p-1", "one line");
        lesson.kind = "lesson".into();
        lesson.supersedes = vec!["atom-old".into()];
        assert!(push_in(&dir, lesson.clone()).unwrap());
        assert!(!push_in(&dir, lesson.clone()).unwrap());
        let mut other = lesson;
        other.supersedes = vec!["atom-new".into()];
        assert!(push_in(&dir, other).unwrap());
        assert_eq!(pending_in(&dir).len(), 2);
    }

    /// A copy still being appended is not yet on the queue; the ones
    /// before it are.
    #[test]
    fn a_torn_last_copy_leaves_the_queue() {
        let _env_read = crate::test_env_read_lock();
        let dir = dir("torn");
        let mut bytes =
            format!("{}\n", serde_json::to_string(&note("p-1", "kept")).unwrap()).into_bytes();
        bytes.extend_from_slice(b"{\"issue\":\"p-2\",\"text\":\"caf\xc3");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(dir.join("note-queue.jsonl"), bytes).unwrap();
        let pending = pending_in(&dir);
        assert_eq!(pending.len(), 1, "{pending:?}");
        assert_eq!(pending[0].text, "kept");
    }

    /// The queue is one JSON line per copy. writeln! of that line is two
    /// write calls, and the sidecar lock is skipped when it cannot be
    /// taken, so two copies can still land on one line.
    #[test]
    fn concurrent_queue_rows_each_parse() {
        let _env_read = crate::test_env_read_lock();
        use std::os::unix::fs::PermissionsExt;
        let dir = dir("concurrent");
        const THREADS: usize = 32;
        const EACH: usize = 4;
        let mut handles = Vec::with_capacity(THREADS);
        for thread in 0..THREADS {
            let dir = dir.clone();
            handles.push(std::thread::spawn(move || {
                for n in 0..EACH {
                    let mut queued = note(&format!("p-{thread}"), &format!("text {thread}-{n}"));
                    queued.at = (thread * EACH + n) as u64;
                    push_in(&dir, queued).unwrap();
                }
            }));
        }
        for handle in handles {
            handle.join().expect("queue writer");
        }
        let path = dir.join("note-queue.jsonl");
        let text = std::fs::read_to_string(&path).unwrap();
        let rows: Vec<Queued> = text
            .lines()
            .map(|line| {
                serde_json::from_str(line).unwrap_or_else(|err| {
                    panic!("queue row does not parse ({err}): {line}");
                })
            })
            .collect();
        assert_eq!(rows.len(), THREADS * EACH, "{text}");
        let mode = std::fs::symlink_metadata(&path)
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "queue mode {mode:o}");
    }

    /// A drain rewrites the queue. The file and the lock are ljos's own, so
    /// the rewrite lands mode 0600, not the 0644 a plain `tmp + rename`
    /// leaves, and a symlink swapped in for the queue file is refused rather
    /// than written through to its target.
    #[test]
    fn a_rewrite_stays_private_and_refuses_a_symlink() {
        let _env_read = crate::test_env_read_lock();
        use std::os::unix::fs::PermissionsExt;
        let dir = dir("rewrite");
        push_in(&dir, note("p-1", "a")).unwrap();
        push_in(&dir, note("p-2", "b")).unwrap();
        let done = drain_in(&dir, |n| match n.issue.as_str() {
            "p-1" => Sent::Kept("id".into()),
            _ => Sent::Wait("down".into()),
        })
        .unwrap();
        assert_eq!(done.left, 1);
        let path = queue_file(&dir);
        let mode = std::fs::symlink_metadata(&path)
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "queue mode after rewrite {mode:o}");
        let lock_mode = std::fs::symlink_metadata(dir.join("note-queue.lock"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(lock_mode, 0o600, "lock mode {lock_mode:o}");

        let outside = dir.join("outside");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&outside, "kept\n").unwrap();
        std::fs::remove_file(&path).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "links a path that is not a git hook"
        )]
        std::os::unix::fs::symlink(&outside, &path).unwrap();
        assert!(replace_in(&dir, vec![note("p-9", "forged")]).is_err());
        assert_eq!(std::fs::read_to_string(&outside).unwrap(), "kept\n");
    }

    /// Emptying a queue that is a dangling link is refused, and the link
    /// stays for doctor to name.
    #[test]
    fn emptying_a_dangling_linked_queue_is_refused() {
        let _env_read = crate::test_env_read_lock();
        let dir = dir("empty-dangling");
        let path = queue_file(&dir);
        #[expect(
            clippy::disallowed_methods,
            reason = "links a path that is not a git hook"
        )]
        std::os::unix::fs::symlink(dir.join("gone"), &path).unwrap();
        assert!(replace_in(&dir, Vec::new()).is_err());
        assert!(std::fs::symlink_metadata(&path).unwrap().is_symlink());
    }

    /// A drain rewrites the queue with the notes left. A line that does
    /// not parse and a last line without its newline, even one that
    /// would, go to the day's damaged file byte for byte, not out with
    /// the rewrite.
    #[test]
    fn a_drain_sets_aside_what_it_cannot_read() {
        let _env_read = crate::test_env_read_lock();
        use std::os::unix::fs::PermissionsExt;
        let dir = dir("aside");
        let sent = format!("{}\n", serde_json::to_string(&note("p-1", "sent")).unwrap());
        let waits = format!(
            "{}\n",
            serde_json::to_string(&note("p-2", "waits")).unwrap()
        );
        let cut: &[u8] = b"{\"issue\":\"p-3\",\"te\n";
        let tail: &[u8] =
            br#"{"issue":"p-4","text":"no newline","workspace":"ws","at":1,"kind":"note"}"#;
        let mut bytes = sent.into_bytes();
        bytes.extend_from_slice(cut);
        bytes.extend_from_slice(waits.as_bytes());
        bytes.extend_from_slice(tail);
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(queue_file(&dir), &bytes).unwrap();
        let done = drain_in(&dir, |n| match n.issue.as_str() {
            "p-1" => Sent::Kept("id".into()),
            _ => Sent::Wait("down".into()),
        })
        .unwrap();
        assert_eq!(done.left, 1, "{done:?}");
        assert_eq!(std::fs::read_to_string(queue_file(&dir)).unwrap(), waits);
        let unread = [cut, tail].concat();
        let [aside] = done.set_aside.as_slice() else {
            panic!("{done:?}");
        };
        assert_eq!(aside.bytes, unread.len());
        assert_eq!(std::fs::read(&aside.path).unwrap(), unread);
        let name = aside.path.file_name().unwrap().to_str().unwrap();
        assert!(
            name.starts_with("note-queue.jsonl.") && name.ends_with(".damaged"),
            "{name}"
        );
        let mode = std::fs::metadata(&aside.path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "damaged file mode {mode:o}");
        let lines = drained_lines(&done);
        assert!(lines.contains(&aside.path.display().to_string()), "{lines}");
    }

    /// A queue of nothing but bytes that are not a note is emptied into
    /// the damaged file, and the next tidy finds nothing to move.
    #[test]
    fn a_tidy_sets_aside_a_queue_with_no_note_in_it() {
        let _env_read = crate::test_env_read_lock();
        let dir = dir("tidy");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(queue_file(&dir), b"{\"issue\":\"p-1\",\"te").unwrap();
        let aside = tidy_in(&dir, |notes| notes).unwrap().expect("set aside");
        assert_eq!(
            std::fs::read(&aside.path).unwrap(),
            b"{\"issue\":\"p-1\",\"te"
        );
        assert_eq!(std::fs::read(queue_file(&dir)).unwrap(), b"");
        assert_eq!(tidy_in(&dir, |notes| notes).unwrap(), None);
    }

    /// A damaged name that is a link, to a file outside the state dir or
    /// to nothing, is not listed, and its target is neither read nor
    /// changed.
    #[test]
    fn a_linked_damaged_name_is_not_followed() {
        let _env_read = crate::test_env_read_lock();
        let dir = dir("linked");
        let real = dir.join("note-queue.jsonl.2026-01-01.damaged");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&real, b"cut").unwrap();
        let outside = dir.parent().unwrap().join("linked-outside");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&outside, b"not ljos's own").unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "links a path that is not a git hook"
        )]
        std::os::unix::fs::symlink(&outside, dir.join("note-queue.jsonl.2026-01-02.damaged"))
            .unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "links a path that is not a git hook"
        )]
        std::os::unix::fs::symlink(
            dir.join("gone"),
            dir.join("note-queue.jsonl.2026-01-03.damaged"),
        )
        .unwrap();
        assert_eq!(set_aside_in(&dir), [(real, 3)]);
        assert_eq!(std::fs::read(&outside).unwrap(), b"not ljos's own");
        assert!(!dir.join("gone").exists());
    }

    /// A state dir swapped for a link to a dir that holds a damaged file
    /// lists nothing from that dir.
    #[test]
    fn a_linked_state_dir_lists_nothing_from_outside() {
        let _env_read = crate::test_env_read_lock();
        let root = dir("linked-dir");
        let outside = root.join("outside");
        std::fs::create_dir(&outside).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(outside.join("note-queue.jsonl.2026-01-01.damaged"), b"x").unwrap();
        let state = root.join("ljos");
        #[expect(
            clippy::disallowed_methods,
            reason = "links a path that is not a git hook"
        )]
        std::os::unix::fs::symlink(&outside, &state).unwrap();
        assert_eq!(set_aside_in(&state), []);
    }

    #[test]
    fn the_same_note_waits_once() {
        let _env_read = crate::test_env_read_lock();
        let dir = dir("once");
        assert!(push_in(&dir, note("p-1", "one line")).unwrap());
        assert!(!push_in(&dir, note("p-1", " one line ")).unwrap());
        assert!(push_in(&dir, note("p-2", "one line")).unwrap());
        assert_eq!(pending_in(&dir).len(), 2);
    }

    #[test]
    fn a_remember_drops_only_its_own_queued_row() {
        let _env_read = crate::test_env_read_lock();
        let dir = dir("two-seats");
        let text = "The kiln dries slowly.";
        let mut ada = note("", text);
        ada.kind = "lesson".into();
        ada.seat = "ada".into();
        let mut bea = ada.clone();
        bea.seat = "bea".into();
        assert!(push_in(&dir, ada.clone()).unwrap());
        assert!(push_in(&dir, bea.clone()).unwrap());
        assert!(drop_text_in(&dir, &ada).unwrap());
        let left = pending_in(&dir);
        assert_eq!(left.len(), 1, "{left:?}");
        assert!(left[0].same(&bea), "{left:?}");
    }

    #[test]
    fn a_drain_keeps_waiting_rows_and_tries_later_ones() {
        let _env_read = crate::test_env_read_lock();
        let dir = dir("order");
        for (issue, text) in [("p-1", "a"), ("p-2", "b"), ("p-3", "c"), ("p-4", "d")] {
            push_in(&dir, note(issue, text)).unwrap();
        }
        let mut seen = Vec::new();
        let done = drain_in(&dir, |n| {
            seen.push(n.issue.clone());
            match n.issue.as_str() {
                "p-1" => Sent::Kept("id-1".into()),
                "p-2" => Sent::Refused("too long".into()),
                "p-3" => Sent::Wait("connection refused".into()),
                _ => Sent::Kept("id-4".into()),
            }
        })
        .unwrap();
        assert_eq!(seen, ["p-1", "p-2", "p-3", "p-4"]);
        assert_eq!(
            done.kept,
            [
                ("p-1".to_string(), "id-1".to_string()),
                ("p-4".to_string(), "id-4".to_string())
            ]
        );
        assert_eq!(done.refused.len(), 1);
        assert_eq!(done.left, 1);
        let left: Vec<String> = pending_in(&dir).into_iter().map(|n| n.issue).collect();
        assert_eq!(left, ["p-3"]);
        let lines = drained_lines(&done);
        assert!(
            lines.contains("sent 2 queued note(s): p-1 id-1, p-4 id-4"),
            "{lines}"
        );
        assert!(
            lines.contains(
                "1 note(s) still queued (the lesson is safe and will be sent automatically; connection refused)"
            ),
            "{lines}"
        );
        let done = drain_in(&dir, |_| Sent::Kept("id".into())).unwrap();
        assert_eq!(done.kept.len(), 1);
        assert!(pending_in(&dir).is_empty());
        assert_eq!(
            drained_lines(&drain_in(&dir, |_| unreachable!()).unwrap()),
            ""
        );
    }

    /// The queue file stays locked only around its own read and rewrite.
    /// Another seat can queue a note while this one is asking the pack.
    #[test]
    fn a_drain_does_not_hold_the_queue_lock_while_the_pack_is_asked() {
        let _env_read = crate::test_env_read_lock();
        let dir = dir("lock-during-send");
        push_in(&dir, note("p-1", "held")).unwrap();
        let done = drain_in(&dir, |_| {
            assert!(
                busy_in(&dir).is_none(),
                "the queue lock was held while the pack was asked"
            );
            Sent::Kept("id".into())
        })
        .unwrap();
        assert_eq!(done.kept, [("p-1".to_string(), "id".to_string())]);
        assert!(pending_in(&dir).is_empty());
    }

    #[test]
    fn deterministic_mismatch_cools_down_without_re_sending() {
        let _env_read = crate::test_env_read_lock();
        let dir = dir("mismatch-cooldown");
        push_in(&dir, note("p-1", "different row")).unwrap();
        let mut calls = 0usize;
        let first = drain_in(&dir, |_| {
            calls += 1;
            Sent::Wait(
                "memory: the pack returned a1, and that atom is not this queued lesson, so the row stays queued."
                    .into(),
            )
        })
        .unwrap();
        assert_eq!(calls, 1);
        assert_eq!(first.left, 1);
        let rows = pending_in(&dir);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].wait_count, 1);
        assert!(rows[0].next_retry_at.is_some());

        let second = drain_in(&dir, |_| {
            calls += 1;
            Sent::Kept("should-not-run".into())
        })
        .unwrap();
        assert_eq!(calls, 1, "second drain inside cooldown must skip send");
        assert_eq!(second.left, 1);
        assert!(second.parked, "{second:?}");
        assert!(second
            .waiting_on
            .as_deref()
            .is_some_and(|w| w.contains("not this queued lesson")));
        assert!(
            drained_lines(&first).contains("not this queued lesson"),
            "the first mismatch must be reported once"
        );
        assert_eq!(
            drained_lines(&second),
            "",
            "a parked cooldown must not print on the next drain"
        );
    }

    #[test]
    fn deterministic_cooldown_scales_and_caps() {
        let _env_read = crate::test_env_read_lock();
        assert_eq!(deterministic_cooldown_secs(0), 300);
        assert_eq!(deterministic_cooldown_secs(1), 600);
        assert_eq!(deterministic_cooldown_secs(2), 1200);
        assert_eq!(deterministic_cooldown_secs(3), 2400);
        assert_eq!(deterministic_cooldown_secs(4), 3600);
        assert_eq!(deterministic_cooldown_secs(5), 3600);
        assert_eq!(deterministic_cooldown_secs(u32::MAX), 3600);
    }

    #[test]
    fn stuck_mismatch_row_backs_off_while_healthy_row_drains() {
        let _env_read = crate::test_env_read_lock();
        let dir = dir("stuck-and-healthy");
        push_in(&dir, note("p-stuck", "mismatched row")).unwrap();
        push_in(&dir, note("p-ok", "healthy row")).unwrap();
        let mismatch = "memory: the pack returned a1, and that atom is not this queued lesson, so the row stays queued.";

        let mut seen = Vec::new();
        let before = now_unix_secs();
        let first = drain_in(&dir, |row| {
            seen.push(row.issue.clone());
            match row.issue.as_str() {
                "p-stuck" => Sent::Wait(mismatch.into()),
                "p-ok" => Sent::Kept("id-ok".into()),
                other => panic!("unexpected row {other}"),
            }
        })
        .unwrap();
        assert_eq!(seen, ["p-stuck", "p-ok"]);
        assert_eq!(first.kept, [("p-ok".to_string(), "id-ok".to_string())]);
        assert_eq!(first.left, 1);
        let rows = pending_in(&dir);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].issue, "p-stuck");
        assert_eq!(rows[0].wait_count, 1);
        let retry1 = rows[0].next_retry_at.expect("first cooldown set");
        assert!(retry1 >= before + 300, "retry1={retry1} before={before}");

        // A later healthy row still drains while the cooled-down row is skipped.
        push_in(&dir, note("p-ok-2", "second healthy row")).unwrap();
        seen.clear();
        let second = drain_in(&dir, |row| {
            seen.push(row.issue.clone());
            Sent::Kept("id-ok-2".into())
        })
        .unwrap();
        assert_eq!(seen, ["p-ok-2"]);
        assert_eq!(second.kept, [("p-ok-2".to_string(), "id-ok-2".to_string())]);
        assert_eq!(second.left, 1);

        // Once cooldown expires, a second mismatch doubles the backoff to 600s.
        let mut expired = pending_in(&dir);
        expired[0].next_retry_at = Some(1);
        replace_in(&dir, expired).unwrap();
        let before_second = now_unix_secs();
        let third = drain_in(&dir, |_| Sent::Wait(mismatch.into())).unwrap();
        assert_eq!(third.left, 1);
        let after = pending_in(&dir);
        assert_eq!(after[0].wait_count, 2);
        let retry2 = after[0].next_retry_at.expect("second cooldown set");
        assert!(
            retry2 >= before_second + 600,
            "retry2={retry2} before_second={before_second}"
        );
    }

    #[test]
    fn cooled_mismatch_row_does_not_mask_later_transient_wait() {
        let _env_read = crate::test_env_read_lock();
        let dir = dir("cooled-then-transient");
        let now = now_unix_secs();
        let mut cooled = note("p-stuck", "already cooled down");
        cooled.wait_count = 1;
        cooled.next_retry_at = Some(now.saturating_add(600));
        push_in(&dir, cooled).unwrap();
        push_in(&dir, note("p-down", "transient wait")).unwrap();

        let mut seen = Vec::new();
        let done = drain_in(&dir, |row| {
            seen.push(row.issue.clone());
            Sent::Wait("connection refused".into())
        })
        .unwrap();
        assert_eq!(seen, ["p-down"]);
        assert_eq!(done.left, 2);
        assert_eq!(done.waiting_on.as_deref(), Some("connection refused"));
        assert!(!is_deterministic_mismatch(
            done.waiting_on.as_deref().unwrap()
        ));

        // Same when Row 1 records a fresh mismatch and Row 2 hits a transient wait:
        // Row 1 still persists its backoff, and waiting_on surfaces Row 2's wait.
        let dir2 = dir.join("fresh");
        std::fs::create_dir_all(&dir2).unwrap();
        push_in(&dir2, note("p-mismatch", "fresh mismatch")).unwrap();
        push_in(&dir2, note("p-transient", "writer busy")).unwrap();
        let mismatch = "memory: the pack returned a1, and that atom is not this queued lesson, so the row stays queued.";
        let done2 = drain_in(&dir2, |row| match row.issue.as_str() {
            "p-mismatch" => Sent::Wait(mismatch.into()),
            "p-transient" => Sent::Wait("connection refused".into()),
            other => panic!("unexpected row {other}"),
        })
        .unwrap();
        assert_eq!(done2.left, 2);
        assert_eq!(done2.waiting_on.as_deref(), Some("connection refused"));
        let left = pending_in(&dir2);
        assert_eq!(left.len(), 2);
        assert_eq!(left[0].wait_count, 1);
        assert!(left[0].next_retry_at.is_some());
    }

    #[test]
    fn a_seal_waits_while_the_tickets_lesson_is_queued() {
        let _env_read = crate::test_env_read_lock();
        let root = dir("seal-waits");
        push_in(&root, note("proj-t1", "still queued")).unwrap();
        push_seal_in(
            &root,
            QueuedSeal {
                issue: "proj-t1".into(),
                root: "/tmp/tracker".into(),
                at: 1,
                claim: None,
            },
        )
        .unwrap();
        let mut done = Drained::default();
        drain_seals_in(&root, &mut done, |_, _| {
            panic!("a pending note must keep the seal queued");
        })
        .unwrap();
        assert_eq!(done.seals_left, 1);
        assert_eq!(
            done.seal_waiting_on.as_deref(),
            Some("queued note still pending")
        );
        assert_eq!(pending_seals_in(&root).len(), 1);
    }

    #[test]
    fn a_torn_seal_row_is_set_aside() {
        let _env_read = crate::test_env_read_lock();
        let root = dir("seal-torn");
        let path = root.join("seal-queue.jsonl");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a queue file that is not a git hook"
        )]
        std::fs::write(
            &path,
            b"{\"issue\":\"proj-t1\",\"root\":\"/t\",\"at\":1}\nnot-json\n",
        )
        .unwrap();
        let mut done = Drained::default();
        drain_seals_in(&root, &mut done, |_, gate| {
            assert!(gate.wait_if_blocked().is_none());
            SealOutcome::Nothing
        })
        .unwrap();
        assert!(done.seals_set_aside.iter().any(|aside| aside.bytes > 0));
        assert!(pending_seals_in(&root).is_empty());
        let names = std::fs::read_dir(&root).unwrap();
        assert!(names.filter_map(Result::ok).any(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .contains("seal-queue.jsonl.")
        }));
    }
}
