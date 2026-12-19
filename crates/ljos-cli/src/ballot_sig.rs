//! Signed seat ballots. A seat signs each ballot it casts with its own
//! ed25519 key, made on its first vote at
//! `$XDG_DATA_HOME/ljos/seats/SEAT/ballot.key` (or `LJOS_SEAT_KEY`), so
//! seats sharing one HOME still sign apart. The signature rides on the
//! issue as a `ballot-sig:` note. The tracker pins each seat's public key
//! the first time it signs (`.ljos-seat-keys` on the tracker that holds the
//! issue, committed). A packet `VISSUE_ROOT` that does not hold the issue
//! is not that tracker. Another key is refused with `will not re-sign`.
//! A key that differs from the pin, including a pin stored on another row
//! for the same seat, does not sign and does not change the pin file. The
//! refusal names the machine, the seat and the pin row (`the signature was
//! not written`). A tracker write that already landed stays unsigned. The
//! drawer row stays. The count reads the drawer agent.
//! Each voter name counts once, and that name's newest row is the one
//! that counts.
//!
//! A ballot carries the harness session and a marker (`ljos-ballot/v2`):
//! `-`, or [`SEAT_NONCE`] when only the seat named the session. The
//! session is the harness id, else `VISSUE_AGENT`, else `LJOS_SEAT`, else
//! the MCP connection. Another name in the same session is another ballot.

use anyhow::{bail, Context, Result};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The note prefix a signature rides under.
pub const SIG_NOTE: &str = "ballot-sig: ";
/// The note prefix for who cast a persona ballot:
/// `ballot-from: PERSONA CASTER PARENT`.
pub const FROM_NOTE: &str = "ballot-from: ";
/// Drawer agent for a caster's persona ballot of a protected name:
/// `persona:CASTER:PERSONA`. It is not that seat's own ballot.
pub const PERSONA_VOTER: &str = "persona:";
/// The note prefix a withdrawn ballot rides under.
pub const WITHDRAWN_NOTE: &str = "ballot-withdrawn: ";
/// The pin file at the tracker root.
pub const PIN_FILE: &str = ".ljos-seat-keys";

/// The bytes a ballot signature covers. v1 is the choice alone. v2 also
/// covers the harness session and its marker, so a later edit of either
/// fails the check.
#[must_use]
pub fn message(issue: &str, voter: &str, choice: &str) -> Vec<u8> {
    format!(
        "ljos-ballot/v1\n{}\n{}\n{}\n",
        issue.trim(),
        voter.trim(),
        choice.trim()
    )
    .into_bytes()
}

/// [`message`] plus the session binding.
#[must_use]
pub fn message_v2(issue: &str, voter: &str, choice: &str, harness: &str, nonce: &str) -> Vec<u8> {
    format!(
        "ljos-ballot/v2\n{}\n{}\n{}\n{}\n{}\n",
        issue.trim(),
        voter.trim(),
        choice.trim(),
        harness.trim(),
        nonce.trim()
    )
    .into_bytes()
}

/// The session the environment claimed, recorded on the signature.
struct ClaimedSession<'a> {
    harness: &'a str,
    nonce: &'a str,
    /// `shell` or `harness`.
    link: &'a str,
}

/// [`message_v2`] plus the session the environment claimed and the link
/// the signature records (`shell` or `harness`).
#[must_use]
fn message_v3(
    issue: &str,
    voter: &str,
    choice: &str,
    harness: &str,
    nonce: &str,
    claimed: ClaimedSession<'_>,
) -> Vec<u8> {
    format!(
        "ljos-ballot/v3\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n",
        issue.trim(),
        voter.trim(),
        choice.trim(),
        harness.trim(),
        nonce.trim(),
        claimed.harness.trim(),
        claimed.nonce.trim(),
        claimed.link.trim()
    )
    .into_bytes()
}

/// A signature note's fields. `harness` and `nonce` are set when the note
/// is a v2 binding. A tree-bound note also names the session the
/// environment claimed (`claimed_harness`, `claimed_nonce`) and the link
/// (`shell` or `harness`). The signature covers those fields. The count
/// reads the drawer agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SigNote {
    pub voter: String,
    pub choice: String,
    pub key: String,
    pub sig: String,
    pub harness: Option<String>,
    pub nonce: Option<String>,
    pub claimed_harness: Option<String>,
    pub claimed_nonce: Option<String>,
    pub link: Option<String>,
}

impl SigNote {
    /// Whether only the seat named the session this ballot is bound to.
    #[must_use]
    pub fn seat_only(&self) -> bool {
        self.nonce.as_deref() == Some(SEAT_NONCE)
    }
}

/// `ballot-sig: VOTER CHOICE KEYHEX SIGHEX`, or the same plus
/// `HARNESS NONCE` when the ballot is bound to a session. A tree-bound
/// note adds `CLAIMED_HARNESS CLAIMED_NONCE LINK`. The choice may hold
/// spaces (`beside binary`): the key and signature are found by their hex
/// lengths, counted from the end, and the choice is the text between the
/// voter and the key. A note whose key is not 64 hex digits parses only
/// in the four- or six-field shape. A six-field note has no claimed
/// session and no link.
#[must_use]
pub fn parse_note(note: &str) -> Option<SigNote> {
    let rest = note.trim().strip_prefix(SIG_NOTE)?;
    let at = spans(rest);
    let n = at.len();
    if n < 4 {
        return None;
    }
    let tok = |i: usize| &rest[at[i].0..at[i].1];
    let key_at = |i: usize| is_hex_len(tok(i), 64) && is_hex_len(tok(i + 1), 128);
    // Where the key sits, and how many session fields follow the signature.
    // 3: session, claimed session, and link. 2: session. 1: choice only.
    let (k, kind) = if n >= 9 && key_at(n - 7) {
        (n - 7, 3)
    } else if n >= 6 && key_at(n - 4) {
        (n - 4, 2)
    } else if key_at(n - 2) {
        (n - 2, 1)
    } else if n == 6 {
        (2, 2)
    } else if n == 4 {
        (2, 1)
    } else {
        return None;
    };
    let choice = rest[at[1].0..at[k - 1].1].trim();
    Some(SigNote {
        voter: tok(0).to_string(),
        choice: choice.to_string(),
        key: tok(k).to_string(),
        sig: tok(k + 1).to_string(),
        harness: (kind >= 2).then(|| tok(k + 2).to_string()),
        nonce: (kind >= 2).then(|| tok(k + 3).to_string()),
        claimed_harness: (kind == 3).then(|| tok(k + 4).to_string()),
        claimed_nonce: (kind == 3).then(|| tok(k + 5).to_string()),
        link: (kind == 3).then(|| tok(k + 6).to_string()),
    })
}

/// The session a ballot note binds, as [`crate::panel_gate::session_key`]
/// reads it. A note that does not parse but has six or more fields still
/// names its session in the last two. The cast gate does not use that
/// fallback: it requires [`parse_note`] and [`verifies`] for the issue
/// being cast on. `None` when the note is not a ballot signature.
#[must_use]
pub fn note_session(note: &str) -> Option<(String, String)> {
    if let Some(sig) = parse_note(note) {
        return Some((
            sig.harness.unwrap_or_default(),
            sig.nonce.unwrap_or_default(),
        ));
    }
    let rest = note.trim().strip_prefix(SIG_NOTE)?;
    let at = spans(rest);
    let n = at.len();
    if n < 6 {
        return None;
    }
    let tok = |i: usize| rest[at[i].0..at[i].1].to_string();
    Some((tok(n - 2), tok(n - 1)))
}

/// A withdrawn ballot: `ballot-withdrawn: VOTER HARNESS NONCE`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WithdrawnNote {
    pub voter: String,
    pub harness: String,
    pub nonce: String,
    pub issue: Option<String>,
}

/// One token per field, so the note stays three words.
#[must_use]
pub fn withdrawn_line(voter: &str, harness: &str, nonce: &str) -> String {
    withdrawn_line_on(voter, harness, nonce, None)
}

/// A withdrawn ballot that names the issue it applies to:
/// `ballot-withdrawn: VOTER HARNESS NONCE ISSUE`.
#[must_use]
pub fn withdrawn_line_on(voter: &str, harness: &str, nonce: &str, issue: Option<&str>) -> String {
    let issue = issue.map(field).filter(|id| id != "-");
    if let Some(issue) = issue {
        return format!(
            "{WITHDRAWN_NOTE}{} {} {} {}",
            field(voter),
            field(harness),
            field(nonce),
            issue
        );
    }
    format!(
        "{WITHDRAWN_NOTE}{} {} {}",
        field(voter),
        field(harness),
        field(nonce)
    )
}

/// `ballot-withdrawn: VOTER HARNESS NONCE` (legacy), or
/// `ballot-withdrawn: VOTER HARNESS NONCE ISSUE`.
#[must_use]
pub fn parse_withdrawn(note: &str) -> Option<WithdrawnNote> {
    let rest = note.trim().strip_prefix(WITHDRAWN_NOTE)?;
    let parts: Vec<&str> = rest.split_whitespace().collect();
    let (voter, harness, nonce, issue) = match parts.as_slice() {
        [voter, harness, nonce] => (*voter, *harness, *nonce, None),
        [voter, harness, nonce, issue] => (*voter, *harness, *nonce, Some((*issue).to_string())),
        _ => return None,
    };
    Some(WithdrawnNote {
        voter: voter.to_string(),
        harness: harness.to_string(),
        nonce: nonce.to_string(),
        issue,
    })
}

/// Byte ranges of the whitespace-separated fields of `text`.
fn spans(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in text.char_indices() {
        if c.is_whitespace() {
            if let Some(b) = start.take() {
                out.push((b, i));
            }
        } else if start.is_none() {
            start = Some(i);
        }
    }
    if let Some(b) = start {
        out.push((b, text.len()));
    }
    out
}

pub(crate) fn is_hex_len(text: &str, len: usize) -> bool {
    text.len() == len && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Whether `sig_hex` is an ed25519 signature by `key_hex` over `message`.
///
/// The check is strict: a small-order key or `R` never verifies. The
/// plain equation holds for the identity key, `R` the identity and
/// `s = 0` over every message.
#[must_use]
pub fn signature_ok(key_hex: &str, sig_hex: &str, message: &[u8]) -> bool {
    let (Ok(key), Ok(sig)) = (hex::decode(key_hex), hex::decode(sig_hex)) else {
        return false;
    };
    let (Ok(key), Ok(sig)) = (<[u8; 32]>::try_from(key), <[u8; 64]>::try_from(sig)) else {
        return false;
    };
    let Ok(verifying) = VerifyingKey::from_bytes(&key) else {
        return false;
    };
    verifying
        .verify_strict(message, &Signature::from_bytes(&sig))
        .is_ok()
}

/// Whether `key_hex` is an ed25519 point of small order.
#[must_use]
pub fn weak_key(key_hex: &str) -> bool {
    let Ok(Ok(key)) = hex::decode(key_hex).map(<[u8; 32]>::try_from) else {
        return false;
    };
    VerifyingKey::from_bytes(&key).is_ok_and(|key| key.is_weak())
}

/// One name per signing key, for counting keys: the key with its
/// small-order part cleared, in lower-case hex. Strict verification
/// refuses a small-order key but not a key with a small-order part, so
/// one secret signs under eight public keys that differ only there, and
/// under either case of hex digit. A string that is not a key is its hex
/// in lower case.
#[must_use]
pub fn key_fingerprint(key_hex: &str) -> String {
    let key = hex::decode(key_hex)
        .ok()
        .and_then(|bytes| <[u8; 32]>::try_from(bytes).ok())
        .and_then(|bytes| VerifyingKey::from_bytes(&bytes).ok());
    match key {
        Some(key) => hex::encode(key.to_edwards().mul_by_cofactor().compress().to_bytes()),
        None => key_hex.to_ascii_lowercase(),
    }
}

/// Public key and signature, both lower-case hex, for `message` under `key`.
#[must_use]
pub fn signed_hex(key: &SigningKey, message: &[u8]) -> (String, String) {
    (
        hex::encode(key.verifying_key().to_bytes()),
        hex::encode(key.sign(message).to_bytes()),
    )
}

/// Remember `key` as `voter`'s pin, or refuse a different key.
///
/// # Errors
///
/// `voter` is already pinned to another key.
pub fn observe_pin(pins: &mut BTreeMap<String, String>, voter: &str, key: &str) -> Result<()> {
    let fingerprint = key_fingerprint(key);
    match pins.get(voter) {
        Some(pinned) if key_fingerprint(pinned) != fingerprint => bail!(
            "{voter} is pinned to key {}…, got {}…",
            key_prefix(pinned),
            key_prefix(key)
        ),
        Some(_) => Ok(()),
        None => {
            pins.insert(voter.to_string(), key.to_string());
            Ok(())
        }
    }
}

fn key_prefix(key: &str) -> String {
    key.chars().take(12).collect()
}

pub(crate) fn key_from_file(path: &std::path::Path) -> Result<SigningKey> {
    let raw = std::fs::read(path).with_context(|| format!("seat key {}", path.display()))?;
    let seed: [u8; 32] = raw
        .get(..32)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| anyhow::anyhow!("seat key {} holds fewer than 32 bytes", path.display()))?;
    Ok(SigningKey::from_bytes(&seed))
}

/// Where `seat`'s ballot key lives: `LJOS_SEAT_KEY` when that path is this
/// seat's own key and not the machine key, else
/// `$XDG_DATA_HOME/ljos/seats/SEAT/ballot.key` (`~/.local/share` when unset).
/// Seats that share one HOME still get one key each. The machine key at
/// `~/.config/deedar/host.key` is never used.
#[must_use]
pub fn seat_key_path(seat: &str) -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("LJOS_SEAT_KEY").filter(|p| !p.is_empty()) {
        let path = PathBuf::from(p);
        if !is_box_host_key(&path) && seat_may_use_override(seat) {
            return Some(path);
        }
    }
    seat_key_file(seat)
}

struct SeatBallotPaths {
    current: PathBuf,
    folded_old: PathBuf,
    name: String,
    folded: String,
}

fn seat_ballot_paths(seat: &str) -> Option<SeatBallotPaths> {
    let base = std::env::var_os("XDG_DATA_HOME")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    let seats = base.join("ljos").join("seats");
    let seat = seat.trim();
    let name = seat_dir_name(seat);
    let folded = folded_seat_dir_name(seat);
    Some(SeatBallotPaths {
        current: seats.join(&name).join("ballot.key"),
        folded_old: seats.join(&folded).join("ballot.key"),
        name,
        folded,
    })
}

/// The per-seat key file, ignoring `LJOS_SEAT_KEY`.
///
/// The directory keeps ASCII letters, digits, `-` and `.`, and writes any
/// other byte, `_` included, and a leading `.` as `%HH`, so no two seats
/// share a file. Older builds folded those bytes to `_`; a key at that
/// folded name moves here on first use. No name written here has a `_`,
/// so the folded file is no seat's current key.
#[must_use]
pub fn seat_key_file(seat: &str) -> Option<PathBuf> {
    let layout = seat_ballot_paths(seat)?;
    let path = layout.current;
    if layout.folded != layout.name
        && !layout.folded.starts_with('.')
        && !path.exists()
        && layout.folded_old.is_file()
    {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "renames a path that is not a git hook"
        )]
        let _ = std::fs::rename(&layout.folded_old, &path);
    }
    Some(path)
}

/// A `cp` line when an older folded ballot key still sits on disk and was
/// not renamed into the seat path.
#[must_use]
pub fn seat_key_copy_line(seat: &str) -> Option<String> {
    let layout = seat_ballot_paths(seat)?;
    if layout.folded == layout.name || layout.current.is_file() || !layout.folded_old.is_file() {
        return None;
    }
    Some(format!(
        "seat key: copy with {}",
        crate::tools::shell_cp(
            &layout.folded_old.display().to_string(),
            &layout.current.display().to_string(),
        )
    ))
}

fn seat_dir_name(seat: &str) -> String {
    let mut out = String::with_capacity(seat.len());
    for (at, b) in seat.bytes().enumerate() {
        if b.is_ascii_alphanumeric() || b == b'-' || (b == b'.' && at > 0) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02x}"));
        }
    }
    out
}

fn folded_seat_dir_name(seat: &str) -> String {
    seat.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// The machine deed key. A seat key must not be this file.
#[must_use]
pub fn is_box_host_key(path: &std::path::Path) -> bool {
    path.ends_with("deedar/host.key")
}

fn seat_may_use_override(seat: &str) -> bool {
    let seat = seat.trim();
    let own = |key: &str| std::env::var(key).ok().is_some_and(|v| v.trim() == seat);
    match (
        std::env::var("LJOS_SEAT")
            .ok()
            .filter(|s| !s.trim().is_empty()),
        std::env::var("VISSUE_AGENT")
            .ok()
            .filter(|s| !s.trim().is_empty()),
    ) {
        (None, None) => true,
        _ => own("LJOS_SEAT") || own("VISSUE_AGENT"),
    }
}

/// The key at `path`, made on first use: 32 random bytes, mode 0600.
///
/// # Errors
///
/// The key cannot be read or written.
pub fn load_or_create(path: &std::path::Path) -> Result<SigningKey> {
    if !path.exists() {
        use std::io::Read;
        use std::os::unix::fs::OpenOptionsExt;
        let mut seed = [0u8; 32];
        std::fs::File::open("/dev/urandom")?.read_exact(&mut seed)?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "opens a path that is not a git hook"
        )]
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
            .with_context(|| format!("seat key {}", path.display()))?;
        std::io::Write::write_all(&mut f, &seed)?;
    }
    key_from_file(path)
}

/// Whether `voter`'s ballot for `choice` on `issue` was recorded before
/// signing began in this tracker, by commit order: its `] VOTER: CHOICE`
/// line is in that issue's own entry in every parent of each commit that
/// brought the pin file into a tree none of its parents held it in. No
/// git date is read. `Ok(false)` on a tracker that is not a git repository
/// or has no pin committed.
///
/// # Errors
///
/// [`crate::slot::require_tracker_history`] could not make the history
/// readable. A missing parent is not "the ballot was not there yet".
pub fn recorded_before_signing(issue: &str, voter: &str, choice: &str) -> Result<bool, String> {
    let Some(root) = pin_root_for(issue) else {
        return Ok(false);
    };
    recorded_before_signing_in(&root, issue, voter, choice)
}

/// [`recorded_before_signing`] in the tracker at `root`.
///
/// # Errors
///
/// [`crate::slot::require_tracker_history`] could not make the history
/// readable.
pub fn recorded_before_signing_in(
    root: &Path,
    issue: &str,
    voter: &str,
    choice: &str,
) -> Result<bool, String> {
    crate::slot::require_tracker_history(root)?;
    let log = git_in(
        root,
        &[
            "--no-pager",
            "log",
            "--full-history",
            "-m",
            "--diff-filter=A",
            "--format=%H %P",
            "--",
            PIN_FILE,
        ],
    )
    .unwrap_or_default();
    let held = |commit: &str| crate::slot::file_at_in(root, commit, PIN_FILE).is_some();
    let starts: Vec<Vec<&str>> = log
        .lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let commit = parts.next()?;
            let parents: Vec<&str> = parts.collect();
            (held(commit) && !parents.iter().any(|p| held(p))).then_some(parents)
        })
        .collect();
    let needle = format!("] {}: {}", voter.trim(), choice.trim());
    Ok(!starts.is_empty()
        && starts.iter().all(|parents| {
            !parents.is_empty()
                && parents
                    .iter()
                    .all(|p| crate::slot::note_on_issue_at_in(root, p, issue, &needle))
        }))
}

pub(crate) fn env_root() -> Option<PathBuf> {
    std::env::var_os("ISSUE_ROOT")
        .filter(|r| !r.is_empty())
        .or_else(|| std::env::var_os("VISSUE_ROOT").filter(|r| !r.is_empty()))
        .map(PathBuf::from)
}

/// What `git ARGS` prints in `root`, trimmed, when it succeeds.
/// Replacements and grafts are off ([`git_history`]).
pub(crate) fn tracker_git_in(root: &Path, args: &[&str]) -> Option<String> {
    git_in(root, args)
}

/// Whether `VISSUE_ROOT` names a git checkout. `None` when no tracker root is
/// configured or git could not run.
#[must_use]
pub fn tracker_is_git_checkout() -> Option<bool> {
    let root = env_root()?;
    let out = git_history(&root)
        .args(["rev-parse", "--is-inside-work-tree"])
        .output()
        .ok()?;
    if !out.status.success() {
        return Some(false);
    }
    Some(String::from_utf8_lossy(&out.stdout).trim() == "true")
}

/// Whether `root` is a git work tree. False when git did not say so.
#[must_use]
pub(crate) fn tracker_is_git_checkout_in(root: &Path) -> bool {
    tracker_git_in(root, &["rev-parse", "--is-inside-work-tree"]).as_deref() == Some("true")
}

/// `git` in `root` with replacements and grafts off. Pin order is the
/// parents stored in the commits. A `refs/replace` ref or `info/grafts`
/// rewrites those parents, so a read of tracker history must not follow
/// either. An exported `GIT_DIR` or object directory would answer for
/// another repository in place of `root`, so those are dropped too.
pub(crate) fn git_history(root: &Path) -> std::process::Command {
    let mut cmd = crate::git_cmd();
    crate::clear_git_repo_env(&mut cmd);
    cmd.arg("--no-replace-objects")
        .arg("-C")
        .arg(root)
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .env("GIT_GRAFT_FILE", "/dev/null");
    // Stop the walk at the parent. A scratch directory inside another
    // checkout is not that checkout, and a repository of its own is found
    // before the walk reaches the ceiling.
    if let Some(parent) = root
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        let ceiling = std::fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf());
        cmd.env("GIT_CEILING_DIRECTORIES", ceiling);
    }
    cmd
}

/// What `git ARGS` prints in `root`, trimmed, when it succeeds.
/// Replacements and grafts are off ([`git_history`]).
pub(crate) fn git_in(root: &Path, args: &[&str]) -> Option<String> {
    let mut cmd = git_history(root);
    cmd.args(args);
    let out = crate::bounded_output(&mut cmd).ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// The note text for a ballot signed by `key` (v1, choice only).
#[must_use]
pub fn sign_with(key: &SigningKey, issue: &str, voter: &str, choice: &str) -> String {
    let (public, sig) = signed_hex(key, &message(issue, voter, choice));
    format!(
        "{SIG_NOTE}{} {} {} {}",
        voter.trim(),
        choice.trim(),
        public,
        sig
    )
}

/// The note text for a ballot bound to a harness session and its marker.
#[must_use]
pub fn sign_bound(
    key: &SigningKey,
    issue: &str,
    voter: &str,
    choice: &str,
    harness: &str,
    nonce: &str,
) -> String {
    let harness = field(harness);
    let nonce = field(nonce);
    let (public, sig) = signed_hex(key, &message_v2(issue, voter, choice, &harness, &nonce));
    format!(
        "{SIG_NOTE}{} {} {} {} {} {}",
        voter.trim(),
        choice.trim(),
        public,
        sig,
        harness,
        nonce
    )
}

/// Fields of a tree-bound signature: the bound session, the claimed
/// session, and why (`shell` or `harness`). The tally counts each name.
pub(crate) struct LinkedFields<'a> {
    pub harness: &'a str,
    pub nonce: &'a str,
    pub claimed_harness: &'a str,
    pub claimed_nonce: &'a str,
    pub link: &'a str,
}

/// A ballot signed with the bound session in `fields`, keeping the session
/// the environment claimed.
#[must_use]
pub(crate) fn sign_linked(
    key: &SigningKey,
    issue: &str,
    voter: &str,
    choice: &str,
    fields: LinkedFields<'_>,
) -> String {
    let harness = field(fields.harness);
    let nonce = field(fields.nonce);
    let claimed_harness = field(fields.claimed_harness);
    let claimed_nonce = field(fields.claimed_nonce);
    let link = field(fields.link);
    let (public, sig) = signed_hex(
        key,
        &message_v3(
            issue,
            voter,
            choice,
            &harness,
            &nonce,
            ClaimedSession {
                harness: &claimed_harness,
                nonce: &claimed_nonce,
                link: &link,
            },
        ),
    );
    format!(
        "{SIG_NOTE}{} {} {} {} {} {} {} {} {}",
        voter.trim(),
        choice.trim(),
        public,
        sig,
        harness,
        nonce,
        claimed_harness,
        claimed_nonce,
        link
    )
}

fn covered(issue: &str, note: &SigNote) -> Vec<u8> {
    if let (Some(h), Some(n), Some(ch), Some(cn), Some(link)) = (
        &note.harness,
        &note.nonce,
        &note.claimed_harness,
        &note.claimed_nonce,
        &note.link,
    ) {
        return message_v3(
            issue,
            &note.voter,
            &note.choice,
            h,
            n,
            ClaimedSession {
                harness: ch,
                nonce: cn,
                link,
            },
        );
    }
    match (&note.harness, &note.nonce) {
        (Some(h), Some(n)) => message_v2(issue, &note.voter, &note.choice, h, n),
        _ => message(issue, &note.voter, &note.choice),
    }
}

/// Whether `note` is a valid signature over this issue's ballot.
#[must_use]
pub fn verifies(issue: &str, note: &SigNote) -> bool {
    signature_ok(&note.key, &note.sig, &covered(issue, note))
}

/// Root whose `.ljos-seat-keys` belongs to `issue`.
///
/// [`crate::issue_spot::find`] names the tracker that holds `issue`, so a
/// packet `VISSUE_ROOT` is not where the pin is read or written. When the
/// id is not found, [`vissue_core::Layout::resolve`] is used only when that
/// layout has a tracker. A guessed working directory that is not a tracker
/// is refused, and [`env_root`] is the fallback.
pub(crate) fn pin_root_for(issue: &str) -> Option<PathBuf> {
    if let Some(spot) = crate::issue_spot::find(issue) {
        return Some(spot.layout.root().to_path_buf());
    }
    vissue_core::Layout::resolve(None, None)
        .ok()
        .filter(|layout| layout.require_tracker().is_ok())
        .map(|layout| layout.root().to_path_buf())
        .or_else(env_root)
}

/// `.ljos-seat-keys` for [`pin_root_for`].
fn pin_path_for(issue: &str) -> Option<PathBuf> {
    Some(pin_root_for(issue)?.join(PIN_FILE))
}

/// `.ljos-seat-keys` at [`env_root`].
///
/// Doctor reads this file. Nothing is created and the pin is not written.
/// Signing an issue uses [`pin_path_for`], so a packet `VISSUE_ROOT` that
/// does not hold the issue is not where that pin is read or written.
fn pin_path() -> Option<PathBuf> {
    Some(env_root()?.join(PIN_FILE))
}

/// The issue is in the tracker [`pin_root_for`] would pin. A missing id
/// must fail before [`signing_key`] writes `.ljos-seat-keys`.
///
/// [`crate::issue_spot::find`] already searches the process layout and the
/// configured tracker. A miss falls through to [`vissue_core::ops::ballots`],
/// which is `IssueNotFound` when the resolved layout does not hold the id.
/// When that also misses and the `vissue` on `PATH` is a script, a record
/// [`crate::issue_record`] reads from that script counts. The tracker's own
/// executable is not asked, and a script that does not print the issue
/// still fails here, before a key is pinned.
fn require_recorded_issue(issue: &str) -> Result<()> {
    if crate::issue_spot::find(issue).is_some() {
        return Ok(());
    }
    let layout = layout_for_issue(issue).with_context(|| {
        format!("issue {issue} is not in the tracker; the signature was not written")
    })?;
    if let Err(err) = vissue_core::ops::ballots(&layout, issue) {
        // A real `vissue` is not asked: the short-circuit skips `issue_record`.
        if !crate::issue_spot::tracker_is_executable() && crate::issue_record(issue).is_ok() {
            return Ok(());
        }
        return Err(err).with_context(|| {
            format!("issue {issue} is not in the tracker; the signature was not written")
        });
    }
    Ok(())
}

/// Layout that holds `issue`.
///
/// [`crate::issue_spot::find`] wins over the process root. When the id is
/// not found, [`vissue_core::Layout::resolve`] is the fallback.
fn layout_for_issue(issue: &str) -> Result<vissue_core::Layout> {
    if let Some(spot) = crate::issue_spot::find(issue) {
        return Ok(spot.layout);
    }
    vissue_core::Layout::resolve(None, None).map_err(anyhow::Error::from)
}

/// `voter keyhex` lines.
#[must_use]
pub fn parse_pins(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            Some((it.next()?.to_string(), it.next()?.to_string()))
        })
        .collect()
}

fn parse_pins_strict(text: &str) -> Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    for (idx, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let mut it = line.split_whitespace();
        let Some(voter) = it.next() else {
            continue;
        };
        let key = it
            .next()
            .ok_or_else(|| anyhow::anyhow!("pin line {} must be `voter key`", idx + 1))?;
        if it.next().is_some() {
            bail!("pin line {} must be `voter key`", idx + 1);
        }
        if out.insert(voter.to_string(), key.to_string()).is_some() {
            bail!("duplicate pin voter `{voter}`");
        }
    }
    Ok(out)
}

/// The pinned keys for record checking, and where they came from.
///
/// This is the process root (`VISSUE_ROOT`). A check that names an issue
/// uses [`pins_for_check_of`], so a packet root does not stand in for the
/// tracker that holds the issue.
///
/// When there is no pin file, checking starts with no pins and the source is
/// `none: first-seen in this check`. A link to a missing file is a pin file
/// that cannot be read, not an absent one.
pub fn pins_for_check() -> Result<(BTreeMap<String, String>, String)> {
    match env_root() {
        Some(root) => pins_for_check_in(&root),
        None => Ok((BTreeMap::new(), NO_PIN_FILE.into())),
    }
}

/// [`pins_for_check`] for the tracker that holds `issue`.
///
/// [`crate::issue_spot::find`] names that tracker. When the id is not found,
/// a resolved layout is used only when it has a tracker, and then [`env_root`].
///
/// # Errors
///
/// The pin file exists and cannot be read, or a line is not `voter key`.
pub fn pins_for_check_of(issue: &str) -> Result<(BTreeMap<String, String>, String)> {
    match pin_root_for(issue) {
        Some(root) => pins_for_check_in(&root),
        None => Ok((BTreeMap::new(), NO_PIN_FILE.into())),
    }
}

const NO_PIN_FILE: &str = "none: first-seen in this check";

/// [`pins_for_check`] for the tracker at `root`.
pub fn pins_for_check_in(root: &Path) -> Result<(BTreeMap<String, String>, String)> {
    let path = root.join(PIN_FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            if std::fs::symlink_metadata(&path).is_ok() {
                bail!("pin file {} is a link to a missing file", path.display());
            }
            return Ok((BTreeMap::new(), NO_PIN_FILE.into()));
        }
        Err(err) => return Err(err).with_context(|| format!("pin file {}", path.display())),
    };
    let pins = parse_pins_strict(&text).with_context(|| format!("pin file {}", path.display()))?;
    Ok((pins, path.display().to_string()))
}

/// The pinned keys, empty when there is no pin file.
#[must_use]
pub fn pins() -> BTreeMap<String, String> {
    env_root().map(|root| pins_in(&root)).unwrap_or_default()
}

/// The pinned keys at `root`, empty when that file is absent.
#[must_use]
pub(crate) fn pins_in(root: &Path) -> BTreeMap<String, String> {
    std::fs::read_to_string(root.join(PIN_FILE))
        .ok()
        .map(|text| parse_pins(&text))
        .unwrap_or_default()
}

/// A token safe to put in a signature note: no whitespace.
#[must_use]
pub fn field(raw: &str) -> String {
    let t: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':' | '@') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if t.is_empty() {
        "-".into()
    } else {
        t
    }
}

/// The harness session, and a nonce that is not a process id. The session
/// comes from the MCP connection, the hook, or the environment, then from
/// `VISSUE_AGENT` or `LJOS_SEAT`. The nonce is `-`, or [`SEAT_NONCE`] when
/// the seat stands in for the session: one holder is one session across
/// processes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionIdentity {
    pub harness: String,
    pub nonce: String,
}

/// The nonce of a session only the seat names: no harness session and no
/// run id was found. [`crate::panel_gate::session_key`] reads the harness
/// alone when one is set, so the key is still the seat.
pub const SEAT_NONCE: &str = "seat";

impl SessionIdentity {
    /// Whether only the seat names this session.
    #[must_use]
    pub fn seat_only(&self) -> bool {
        self.nonce == SEAT_NONCE
    }
}

tokio::task_local! {
    static CALL_SESSION: String;
    static CALL_AGENT: String;
}

std::thread_local! {
    static HOOK_SESSION: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    static BOUND_CALL_SESSION: std::cell::RefCell<Option<String>> =
        const { std::cell::RefCell::new(None) };
    static BOUND_CALL_AGENT: std::cell::RefCell<Option<String>> =
        const { std::cell::RefCell::new(None) };
}

/// Restores the MCP session and subagent bound on a blocking worker thread.
pub(crate) struct BoundCallSession {
    prev_session: Option<String>,
    prev_agent: Option<String>,
}

impl Drop for BoundCallSession {
    fn drop(&mut self) {
        let prev_session = self.prev_session.take();
        let prev_agent = self.prev_agent.take();
        BOUND_CALL_SESSION.with(|slot| *slot.borrow_mut() = prev_session);
        BOUND_CALL_AGENT.with(|slot| *slot.borrow_mut() = prev_agent);
    }
}

/// Snapshot the task- or thread-bound MCP session and subagent for a
/// `spawn_blocking` worker.
pub(crate) fn call_session_snapshot() -> (Option<String>, Option<String>) {
    let session = CALL_SESSION
        .try_with(Clone::clone)
        .ok()
        .or_else(|| BOUND_CALL_SESSION.with(|slot| slot.borrow().clone()));
    let agent = CALL_AGENT
        .try_with(Clone::clone)
        .ok()
        .or_else(|| BOUND_CALL_AGENT.with(|slot| slot.borrow().clone()));
    (session, agent)
}

#[must_use]
pub(crate) fn bind_call_session(
    session: Option<String>,
    agent: Option<String>,
) -> BoundCallSession {
    let prev_session = BOUND_CALL_SESSION.with(|slot| slot.replace(session));
    let prev_agent = BOUND_CALL_AGENT.with(|slot| slot.replace(agent));
    BoundCallSession {
        prev_session,
        prev_agent,
    }
}

/// The session id the MCP call named, when this task is inside one.
#[must_use]
pub fn call_session() -> Option<String> {
    CALL_SESSION
        .try_with(|s| s.clone())
        .ok()
        .or_else(|| BOUND_CALL_SESSION.with(|slot| slot.borrow().clone()))
        .filter(|s| !s.is_empty())
}

/// Run `f` as an MCP call that named `session`, made by the subagent
/// `agent`. One server answers a parent and all its subagents, so a call
/// that names no agent is the parent's, whatever this process holds.
pub async fn scope_session<F: std::future::Future>(
    session: Option<String>,
    agent: Option<String>,
    f: F,
) -> F::Output {
    let agent = agent
        .map(|a| field(&a))
        .filter(|a| a != "-")
        .unwrap_or_default();
    let f = CALL_AGENT.scope(agent, f);
    match session.map(|s| field(&s)).filter(|s| s != "-") {
        Some(s) => CALL_SESSION.scope(s, f).await,
        None => f.await,
    }
}

static PROCESS_AGENT: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();

/// Name the subagent a hook payload says this hook process runs for.
pub fn hook_agent(agent: Option<String>) {
    let _ = PROCESS_AGENT.set(agent);
}

/// The subagent this process or MCP call runs for under `parent`, when the
/// harness named one: the agent a hook saw make this call, else a command harness
/// thread under its root session. The command line takes no agent, so a
/// parent cannot cast as its subagent.
fn subagent(parent: &str) -> Option<String> {
    if let Ok(agent) = CALL_AGENT.try_with(Clone::clone) {
        return (!agent.is_empty()).then_some(agent);
    }
    if let Some(agent) = BOUND_CALL_AGENT.with(|slot| slot.borrow().clone()) {
        return (!agent.is_empty()).then_some(agent);
    }
    PROCESS_AGENT
        .get_or_init(|| {
            crate::subagent::claim_command(parent)
                .filter(|a| !a.is_empty())
                .map(|a| field(&a))
                .or_else(|| codex_thread(parent))
        })
        .clone()
}

static HOOKED: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();

/// The session a hook saw run this process's `ljos` line, plus its
/// subagent, for a process whose environment names no session: a seat
/// whose runner stamps no id in the shell still binds what its hook saw,
/// rather than the seat. An MCP call names its own session.
fn hooked_session() -> Option<String> {
    if CALL_AGENT.try_with(|_| ()).is_ok() {
        return None;
    }
    HOOKED
        .get_or_init(|| {
            let (session, agent) = crate::subagent::claim_unsessioned_command()?;
            let (session, agent) = (field(&session), field(&agent));
            Some(if agent == "-" {
                session
            } else {
                format!("{session}:{agent}")
            })
        })
        .clone()
}

/// The thread the command harness runs a subagent in, under the root session:
/// `the command harness thread id` when it is not `the command harness session id`, the root's.
fn codex_thread(parent: &str) -> Option<String> {
    let root = env_token("CODEX_SESSION_ID")?;
    let thread = env_token("CODEX_THREAD_ID")?;
    (root == parent && thread != root).then_some(thread)
}

/// Remember the hook payload's session for this process, and export it for
/// a child when the environment has not already named one. An id that
/// names nobody ([`crate::usable_session_id`]) is no session.
pub fn export_hook_session(id: Option<&str>) {
    crate::with_env_mutation(|| {
        let id = id.and_then(crate::usable_session_id).map(field);
        HOOK_SESSION.with(|c| *c.borrow_mut() = id.clone());
        if let Some(id) = id {
            if std::env::var("LJOS_HARNESS_SESSION")
                .ok()
                .filter(|s| !s.trim().is_empty())
                .is_none()
            {
                std::env::set_var("LJOS_HARNESS_SESSION", id);
            }
        }
    });
}

fn env_token(key: &str) -> Option<String> {
    let v = std::env::var(key).ok()?;
    let v = v.trim();
    if v.is_empty() {
        return None;
    }
    Some(field(v))
}

static CONNECTION: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Pin the MCP connection's session for this process. The first call wins.
/// A later `_meta` session id and a later `seat` argument do not replace it.
/// With no hint, the runner's `LJOS_HARNESS_SESSION` is the connection.
/// Nothing is pinned when that is empty: a per-process nonce is not a session.
pub fn pin_connection_session(hint: Option<&str>) {
    let Some(chosen) = hint
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(field)
        .filter(|s| s != "-")
        .or_else(|| env_token("LJOS_HARNESS_SESSION"))
    else {
        return;
    };
    let _ = CONNECTION.set(chosen);
}

/// The session pinned for this MCP connection, when [`pin_connection_session`]
/// has run.
#[must_use]
pub fn connection_session() -> Option<String> {
    CONNECTION.get().cloned()
}

/// The harness session id: the MCP connection, then the MCP call, then the
/// hook, then a runner-stamped `*_SESSION_ID` / thread / conversation id,
/// then `LJOS_HARNESS_SESSION`, then the run ([`run_session`]).
/// The connection pin is the process, not the `seat` argument.
#[must_use]
pub fn harness_session() -> String {
    if let Some(s) = connection_session() {
        return s;
    }
    if let Some(s) = call_session() {
        return s;
    }
    if let Some(s) = HOOK_SESSION.with(|c| c.borrow().clone()) {
        return s;
    }
    let stamped = crate::stamped_sessions();
    const PREFER: &[&str] = &[
        "CURSOR_SESSION_ID",
        "CLAUDE_SESSION_ID",
        // A command harness subagent's thread is not its session: the thread helper
        // names it under the root.
        "CODEX_SESSION_ID",
        "CODEX_THREAD_ID",
        "SEAT_SESSION_ID",
        "LJOS_SESSION_ID",
        // the terminal harness also stamps a remote-control id that comes and goes,
        // and opencode may run under another runner's id. Each names its
        // own session here, so the ballot binds the id its hook reports.
        "CLAUDE_CODE_SESSION_ID",
        "OPENCODE_SESSION_ID",
    ];
    for key in PREFER {
        if let Some(s) = stamped
            .iter()
            .find(|(k, _)| k == *key)
            .map(|(_, v)| field(v))
            .or_else(|| env_token(key))
        {
            // A shell runner's env file shares `NAME-shell` across every
            // conversation; it holds claims and names no session.
            if s.len() >= 8 && !(*key == "LJOS_SESSION_ID" && crate::is_shared_holder_id(&s)) {
                return s;
            }
        }
    }
    if let Some(s) = crate::runner_session_id().map(|s| field(&s)) {
        return s;
    }
    if let Some(s) = env_token("LJOS_HARNESS_SESSION") {
        return s;
    }
    run_session().unwrap_or_default()
}

#[cfg(test)]
static RUNNER_SESSIONS: std::sync::Mutex<Option<Vec<String>>> = std::sync::Mutex::new(None);

/// Stand in for the runner a unit test runs without, until the value
/// returned is dropped.
#[cfg(test)]
#[must_use]
pub(crate) fn fake_runner_sessions(ids: &[&str]) -> impl Drop {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            *RUNNER_SESSIONS
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        }
    }
    *RUNNER_SESSIONS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) =
        Some(ids.iter().map(|s| (*s).to_string()).collect());
    Reset
}

/// The sessions the runner above this process gave the process it
/// started, read from that process's environment and never from this
/// one's: `LJOS_HARNESS_SESSION=forged ljos ...` sets ours, not that.
/// Every id there is the runner's, so a bind may name any of them. The
/// session an MCP call's `_meta` names is not: any client of the server
/// writes it, so it scopes a call ([`call_session`]) and never vouches
/// for one. Empty when no runner is above this process.
#[must_use]
pub fn runner_sessions() -> Vec<String> {
    #[cfg(test)]
    if let Some(ids) = RUNNER_SESSIONS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
    {
        return ids;
    }
    let Some(started) = crate::proc_tree::started_by_runner() else {
        return Vec::new();
    };
    crate::proc_tree::environ(started)
        .unwrap_or_default()
        .into_iter()
        .filter(|(k, v)| k == "LJOS_HARNESS_SESSION" || crate::runner_session_var(k, v))
        .map(|(_, v)| field(v.trim()))
        .filter(|v| !v.is_empty() && v != "-")
        .collect()
}

/// The run this process belongs to, when no conversation id was stamped:
/// a GitHub Actions run, else a cloud runner. Every process of one run is
/// one session, as `ljos cloud up` gives the run one seat.
fn run_session() -> Option<String> {
    let actions = std::env::var("GITHUB_ACTIONS").is_ok_and(|v| {
        let v = v.trim();
        !v.is_empty() && !matches!(v, "0" | "false")
    });
    let ci: &[&str] = if actions { &["GITHUB_RUN_ID"] } else { &[] };
    ci.iter()
        .chain(&["CURSOR_AGENT_ID", "CLOUD_AGENT_ID"])
        .filter_map(|key| env_token(key))
        .find(|s| s.len() >= 8)
}

fn random_hex(n: usize) -> String {
    use std::io::Read;
    let mut buf = vec![0u8; n];
    if std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut buf))
        .is_ok()
    {
        return hex::encode(buf);
    }
    format!("{:x}{:x}", std::process::id(), std::process::id())
}

static PROCESS_NONCE: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// The nonce of this process, handed to a child `ljos`. No ballot carries
/// it: [`identity`] binds the session alone.
#[must_use]
pub fn process_nonce() -> String {
    if let Some(s) = env_token("LJOS_PROCESS_NONCE") {
        if s != "-" {
            return s;
        }
    }
    PROCESS_NONCE.get_or_init(|| random_hex(16)).clone()
}

/// A person-named agent or seat, when it is not a pronoun.
fn named_session_actor(key: &str) -> Option<String> {
    let name = env_token(key)?;
    let lower = name.to_ascii_lowercase();
    if matches!(lower.as_str(), "seat" | "you" | "agent" | "runner" | "-") {
        return None;
    }
    Some(name)
}

/// The session a process-tree match records on this signature, plus the
/// session the environment claimed. The tally counts each name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VoiceBind {
    pub harness: String,
    pub nonce: String,
    pub claimed_harness: String,
    pub claimed_nonce: String,
    /// `shell` or `harness`.
    pub why: String,
}

std::thread_local! {
    static CAST_ISSUE: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    static VOICE_BIND: std::cell::RefCell<Option<VoiceBind>> = const { std::cell::RefCell::new(None) };
}

/// This cast is on `issue`. A later [`identity`] can see that issue's
/// tree before it falls back to the seat.
pub(crate) fn begin_cast(issue: &str) {
    CAST_ISSUE.with(|c| *c.borrow_mut() = Some(issue.to_string()));
    VOICE_BIND.with(|c| *c.borrow_mut() = None);
}

/// Forget the cast scope and any voice bound for it.
pub(crate) fn end_cast() {
    CAST_ISSUE.with(|c| *c.borrow_mut() = None);
    VOICE_BIND.with(|c| *c.borrow_mut() = None);
}

pub(crate) fn set_voice_bind(bind: VoiceBind) {
    VOICE_BIND.with(|c| *c.borrow_mut() = Some(bind));
}

pub(crate) fn clear_voice_bind() {
    VOICE_BIND.with(|c| *c.borrow_mut() = None);
}

pub(crate) fn current_bind() -> Option<VoiceBind> {
    VOICE_BIND.with(|c| c.borrow().clone())
}

/// The session the environment, the hook or the seat names, before a
/// process-tree voice replaces a fresh seat.
#[must_use]
pub fn claimed_identity() -> SessionIdentity {
    let harness = harness_session();
    if !harness.is_empty() {
        let harness = match subagent(&harness) {
            Some(agent) => format!("{harness}:{agent}"),
            None => harness,
        };
        return SessionIdentity {
            harness,
            nonce: "-".into(),
        };
    }
    if let Some(harness) = hooked_session() {
        return SessionIdentity {
            harness,
            nonce: "-".into(),
        };
    }
    match named_session_actor("VISSUE_AGENT").or_else(|| named_session_actor("LJOS_SEAT")) {
        Some(seat) => SessionIdentity {
            harness: seat,
            nonce: SEAT_NONCE.into(),
        },
        None => SessionIdentity {
            harness: "-".into(),
            nonce: "-".into(),
        },
    }
}

/// This process's session identity, the session the signature records.
/// Stable across processes of one holder.
/// A subagent the harness named is `SESSION:AGENT`, a session of its own.
/// With no session in the environment, the one the hook saw run this
/// line comes before the seat. A seat's own session is recorded when this
/// cast has no process tree and no earlier row: the tree-bound session
/// comes first. The tally counts each name.
#[must_use]
pub fn identity() -> SessionIdentity {
    if let Some(bind) = current_bind() {
        return SessionIdentity {
            harness: bind.harness,
            nonce: bind.nonce,
        };
    }
    let claimed = claimed_identity();
    if !claimed.seat_only() {
        return claimed;
    }
    let Some(issue) = CAST_ISSUE.with(|c| c.borrow().clone()) else {
        return claimed;
    };
    if let Some(bind) = crate::panel_gate::peek_bound(&issue, &claimed) {
        return SessionIdentity {
            harness: bind.harness,
            nonce: bind.nonce,
        };
    }
    claimed
}

/// What an operator does when this machine cannot sign under the pin.
/// The pin file is never rewritten to make the local key fit.
pub const PIN_REMEDIATION: &str = "Put the pinned signing key on this machine, or write from the machine that holds it. The pin file .ljos-seat-keys was left unchanged. Do not replace the pin.";

/// This machine's signing key does not match the seat pin.
///
/// Fingerprints are short prefixes. The secret seed and the full public
/// key are not stored here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SigningMismatch {
    pub seat: String,
    pub machine: String,
    /// Pin-file rows that bind this seat. Empty when the file could not be read.
    pub pins: Vec<String>,
    /// Display fingerprints of [`Self::pins`], in the same order.
    pub pinned_fingerprints: Vec<String>,
    pub local_fingerprint: String,
    /// Why the pin file could not be compared, when it could not.
    pub detail: Option<String>,
}

impl std::fmt::Display for SigningMismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.prose())
    }
}

impl std::error::Error for SigningMismatch {}

impl SigningMismatch {
    /// The sentence operators read on a successful unsigned write.
    #[must_use]
    pub fn prose(&self) -> String {
        if self.pins.is_empty() {
            let why = self
                .detail
                .as_deref()
                .unwrap_or("The pin file .ljos-seat-keys could not be read.");
            return format!(
                "unsigned: seat {seat} on machine {machine} did not sign. {why} This machine's signing key fingerprint is {local}. The tracker write stands unsigned. {rem}",
                seat = self.seat,
                machine = self.machine,
                local = self.local_fingerprint,
                rem = PIN_REMEDIATION,
            );
        }
        if self.pins.len() == 1 {
            let pinned = self
                .pinned_fingerprints
                .first()
                .map(String::as_str)
                .unwrap_or("?");
            return format!(
                "unsigned: seat {seat} on machine {machine} did not sign. This machine's signing key (fingerprint {local}) differs from the pinned key (fingerprint {pinned}) on pin `{pin}`. The tracker write stands unsigned. {rem}",
                seat = self.seat,
                machine = self.machine,
                local = self.local_fingerprint,
                pin = self.pins[0],
                rem = PIN_REMEDIATION,
            );
        }
        let listed = self
            .pins
            .iter()
            .zip(self.pinned_fingerprints.iter())
            .map(|(pin, fp)| format!("`{pin}` (fingerprint {fp})"))
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "unsigned: seat {seat} on machine {machine} did not sign. This machine's signing key (fingerprint {local}) differs from the pinned keys on {listed}. The tracker write stands unsigned. {rem}",
            seat = self.seat,
            machine = self.machine,
            local = self.local_fingerprint,
            rem = PIN_REMEDIATION,
        )
    }

    /// `command` plus [`Self::prose`], for a CLI or MCP success text.
    #[must_use]
    pub fn command_line(&self, command: &str) -> String {
        format!("{command}: {}\n", self.prose())
    }

    /// Structured fields for `--json`. No secret and no full public key.
    #[must_use]
    pub fn json_value(&self) -> serde_json::Value {
        let mut value = serde_json::json!({
            "unsigned": true,
            "seat": self.seat,
            "machine": self.machine,
            "pins": self.pins,
            "pinned_fingerprints": self.pinned_fingerprints,
            "local_fingerprint": self.local_fingerprint,
            "remediation": PIN_REMEDIATION,
        });
        if let Some(detail) = &self.detail {
            value["detail"] = serde_json::Value::String(detail.clone());
        }
        value
    }
}

/// The lines a note command adds when signing the seat's own ballot fails,
/// and the mismatch when that failure is a pin mismatch.
pub struct NoteSignReport {
    pub text: String,
    pub mismatch: Option<SigningMismatch>,
}

/// Turn a signature error into the note command's success text.
#[must_use]
pub fn sign_failure_line(err: &anyhow::Error) -> NoteSignReport {
    if let Some(pin) = err.downcast_ref::<PinMismatch>() {
        return NoteSignReport {
            text: format!("{}{}", pin.signing.command_line("ljos note"), pin.report),
            mismatch: Some(pin.signing.clone()),
        };
    }
    if let Some(found) = err.downcast_ref::<SigningMismatch>() {
        return NoteSignReport {
            text: found.command_line("ljos note"),
            mismatch: Some(found.clone()),
        };
    }
    NoteSignReport {
        text: format!("ljos note: {err:#}\n"),
        mismatch: None,
    }
}

/// Sign this process's ballot on `issue`, or describe why it stayed unsigned.
#[must_use]
pub fn note_sign_report(issue: &str) -> NoteSignReport {
    match sign_own_ballot(issue) {
        Ok(text) => NoteSignReport {
            text,
            mismatch: None,
        },
        Err(err) => sign_failure_line(&err),
    }
}

/// Add the signing object to a write's JSON. `rendered` is returned as it
/// is when it is not a JSON object.
#[must_use]
pub fn attach_signing_json(rendered: &str, mismatch: &SigningMismatch) -> String {
    let Ok(mut value) = serde_json::from_str::<serde_json::Value>(rendered) else {
        return rendered.to_string();
    };
    let Some(obj) = value.as_object_mut() else {
        return rendered.to_string();
    };
    obj.insert("unsigned".into(), serde_json::Value::Bool(true));
    obj.insert("signing".into(), mismatch.json_value());
    format!(
        "{}\n",
        serde_json::to_string_pretty(&value).unwrap_or_else(|_| rendered.trim_end().to_string())
    )
}

/// A doctor row when `seat`'s local signing key misses the pin.
/// Nothing is created and the pin file is not written.
#[must_use]
pub fn seat_signing_habitat_for(seat: &str) -> Option<crate::Habitat> {
    let path = seat_key_path(seat)?;
    if !path.is_file() {
        return None;
    }
    let key = key_from_file(&path).ok()?;
    let mine = hex::encode(key.verifying_key().to_bytes());
    let pin = pin_path()?;
    if !pin.is_file() {
        return None;
    }
    let text = std::fs::read_to_string(&pin).ok()?;
    let mismatch = match parse_pins_strict(&text) {
        Ok(pins) => mismatch_against(&pins, seat, &mine)?,
        Err(err) => SigningMismatch::unreadable(seat, &mine, &format!("{err:#}")),
    };
    Some(crate::Habitat {
        name: "seat signing key",
        state: mismatch.prose(),
        ok: false,
    })
}

impl SigningMismatch {
    fn unreadable(voter: &str, public_hex: &str, detail: &str) -> Self {
        Self {
            seat: seat_of_pin_row(voter).unwrap_or_else(|| voter.trim().to_string()),
            machine: crate::sync::host(),
            pins: Vec::new(),
            pinned_fingerprints: Vec::new(),
            local_fingerprint: show_fingerprint(public_hex),
            detail: Some(detail.to_string()),
        }
    }
}

/// A seat key that is not the key pinned for that seat on this issue's tracker.
///
/// The note confirmation uses `report` (`note stored unsigned`). Callers that
/// print the error see [`SigningMismatch::prose`], which names the machine,
/// the seat and the pin row, plus the legacy sentence (`the signature was
/// not written`) when a pinned key was read. A missing issue, or a ballot
/// read that failed, is not this error.
#[derive(Debug)]
struct PinMismatch {
    detail: String,
    report: String,
    signing: SigningMismatch,
}

impl std::fmt::Display for PinMismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.detail.is_empty() {
            f.write_str(&self.signing.prose())
        } else {
            write!(f, "{} {}", self.signing.prose(), self.detail)
        }
    }
}

impl std::error::Error for PinMismatch {}

fn unsigned_pin_report(voter: &str, pinned: &str, mine: &str) -> String {
    format!(
        "note stored unsigned: seat {voter} is pinned to key {}…, and this machine's key is {}…; .ljos-seat-keys was left unchanged\n",
        key_prefix(pinned),
        key_prefix(mine),
    )
}

/// [`PinMismatch`] for a pin [`reconcile_signing_pin_file`] refused.
///
/// The report keeps the stored-unsigned line. The displayed error is the
/// mismatch prose. The pin file is only read here.
fn stored_pin_mismatch(
    voter: &str,
    mine: &str,
    pin_file: &Path,
    mismatch: SigningMismatch,
) -> PinMismatch {
    let voter = voter.trim();
    let pinned_raw = std::fs::read_to_string(pin_file)
        .ok()
        .and_then(|text| parse_pins_strict(&text).ok())
        .and_then(|pins| {
            bound_rows(&pins, voter)
                .into_iter()
                .find(|(_, key)| key_fingerprint(key) != key_fingerprint(mine))
                .map(|(_, key)| key.to_string())
        })
        .unwrap_or_default();
    let report = if pinned_raw.is_empty() {
        format!(
            "note stored unsigned: seat {voter} did not sign; .ljos-seat-keys was left unchanged\n"
        )
    } else {
        unsigned_pin_report(voter, &pinned_raw, mine)
    };
    let detail = if pinned_raw.is_empty() {
        String::new()
    } else {
        format!(
            "seat {voter} is pinned to key {}…, and this key is {}…; the signature was not written",
            key_prefix(&pinned_raw),
            key_prefix(mine),
        )
    };
    PinMismatch {
        detail,
        report,
        signing: mismatch,
    }
}

/// The key `voter` signs with on the tracker that holds `issue`.
///
/// A seat with no pin yet is appended as one new line on that tracker.
/// An existing pin, including a row that names the same seat under another
/// identity, is never rewritten. A different key returns [`PinMismatch`],
/// whose prose is the [`SigningMismatch`]. A packet `VISSUE_ROOT` that does
/// not hold `issue` is not the pin file.
fn signing_key(issue: &str, voter: &str) -> Result<(SigningKey, String)> {
    let path = seat_key_path(voter).ok_or_else(|| {
        anyhow::anyhow!(
            "no place for a seat key: HOME and XDG_DATA_HOME are unset; the signature was not written"
        )
    })?;
    let key = load_or_create(&path)?;
    let mine = hex::encode(key.verifying_key().to_bytes());
    if voter.trim().is_empty() {
        bail!("unsigned: no seat name; the signature was not written. {PIN_REMEDIATION}");
    }
    let refused = match pin_path_for(issue) {
        Some(pin_file) => reconcile_signing_pin_file(&pin_file, voter, &mine)?
            .map(|mismatch| stored_pin_mismatch(voter, &mine, &pin_file, mismatch)),
        None => None,
    };
    if let Some(refused) = refused {
        return Err(refused.into());
    }
    Ok((key, mine))
}

/// Compare `public_hex` with the pins for `voter` in [`pin_path`].
///
/// An issue is signed with [`reconcile_signing_pin_file`] on [`pin_path_for`],
/// so a packet `VISSUE_ROOT` is not that tracker. `Ok(None)` means the key
/// may sign. The pin file is unchanged when a row already binds the seat.
/// A new seat is one appended line. `Ok(Some)` is a mismatch and the file
/// is unchanged.
#[cfg(test)]
pub(crate) fn reconcile_signing_pin(
    voter: &str,
    public_hex: &str,
) -> Result<Option<SigningMismatch>> {
    if voter.trim().is_empty() {
        bail!("unsigned: no seat name; the signature was not written. {PIN_REMEDIATION}");
    }
    let Some(path) = pin_path() else {
        return Ok(None);
    };
    reconcile_signing_pin_file(&path, voter, public_hex)
}

/// [`reconcile_signing_pin`] against one pin file.
///
/// Signing passes the file [`pin_path_for`] names, so a packet root is not
/// the tracker that holds the issue. A check with no issue uses [`pin_path`].
/// `Ok(None)` means the key may sign. The file is unchanged when a row
/// already binds the seat. A new seat is one appended line. `Ok(Some)` is a
/// mismatch and the file is unchanged.
pub(crate) fn reconcile_signing_pin_file(
    path: &Path,
    voter: &str,
    public_hex: &str,
) -> Result<Option<SigningMismatch>> {
    let voter = voter.trim();
    if voter.is_empty() {
        bail!("unsigned: no seat name; the signature was not written. {PIN_REMEDIATION}");
    }
    if !path.exists() {
        if std::fs::symlink_metadata(path).is_ok() {
            return Ok(Some(SigningMismatch::unreadable(
                voter,
                public_hex,
                "The pin file .ljos-seat-keys is a link to a missing file.",
            )));
        }
        return append_pin_line(path, voter, public_hex);
    }
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) => {
            return Ok(Some(SigningMismatch::unreadable(
                voter,
                public_hex,
                &format!("The pin file .ljos-seat-keys could not be read ({err})."),
            )));
        }
    };
    let pins = match parse_pins_strict(&text) {
        Ok(pins) => pins,
        Err(err) => {
            return Ok(Some(SigningMismatch::unreadable(
                voter,
                public_hex,
                &format!("{err:#}"),
            )));
        }
    };
    if let Some(mismatch) = mismatch_against(&pins, voter, public_hex) {
        return Ok(Some(mismatch));
    }
    if !bound_rows(&pins, voter).is_empty() {
        return Ok(None);
    }
    append_pin_line(path, voter, public_hex)
}

/// Append `voter`'s pin without rewriting the bytes already in the file.
/// A pin that lands first, or that does not match, is left as it was.
fn append_pin_line(path: &Path, voter: &str, public_hex: &str) -> Result<Option<SigningMismatch>> {
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let Some(_held) =
        crate::tracker_commit_lock_by(dir, std::time::Instant::now() + crate::tracker_lock_wait())
    else {
        bail!(
            "another writer held the tracker's commit lock in {} for {}s, so the key pin was not written and this ballot is not signed",
            dir.display(),
            crate::tracker_lock_wait().as_secs()
        );
    };
    let existing = if path.is_file() {
        match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(err) => {
                return Ok(Some(SigningMismatch::unreadable(
                    voter,
                    public_hex,
                    &format!("The pin file .ljos-seat-keys could not be read ({err})."),
                )));
            }
        }
    } else if std::fs::symlink_metadata(path).is_ok() {
        return Ok(Some(SigningMismatch::unreadable(
            voter,
            public_hex,
            "The pin file .ljos-seat-keys is a link to a missing file.",
        )));
    } else {
        String::new()
    };
    if !existing.is_empty() {
        let pins = match parse_pins_strict(&existing) {
            Ok(pins) => pins,
            Err(err) => {
                return Ok(Some(SigningMismatch::unreadable(
                    voter,
                    public_hex,
                    &format!("{err:#}"),
                )));
            }
        };
        if let Some(mismatch) = mismatch_against(&pins, voter, public_hex) {
            return Ok(Some(mismatch));
        }
        if !bound_rows(&pins, voter).is_empty() {
            return Ok(None);
        }
    }
    let mut next = existing;
    if !next.is_empty() && !next.ends_with('\n') {
        next.push('\n');
    }
    next.push_str(&format!("{voter} {public_hex}\n"));
    crate::tracker_tmp::replace_file(path, &next)
        .with_context(|| format!("pin file {}", path.display()))?;
    Ok(None)
}

fn show_fingerprint(key_hex: &str) -> String {
    let fp = key_fingerprint(key_hex);
    let n = 12.min(fp.len());
    format!("{}...", &fp[..n])
}

/// The seat a pin row binds, folded the way a holder name folds.
/// `lab/ada` and `ada` are the same seat. A row with no letter or digit
/// binds nothing.
fn seat_of_pin_row(row: &str) -> Option<String> {
    let seat_part = split_pin_voter(row).map_or(row, |(_, seat)| seat);
    let bare = seat_part
        .split_once('@')
        .map_or(seat_part, |(seat, _)| seat);
    if !bare.bytes().any(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    let seat = crate::seat_slug(bare);
    if seat.starts_with("run-") || seat.starts_with("judge-") {
        return Some(seat);
    }
    Some(crate::seat_slug(&crate::holder_parts(&seat).0))
}

fn split_pin_voter(voter: &str) -> Option<(&str, &str)> {
    let mut parts = voter.split('/');
    let identity = parts.next()?;
    let seat = parts.next()?;
    (parts.next().is_none() && !identity.is_empty() && !seat.is_empty()).then_some((identity, seat))
}

fn bound_rows<'a>(pins: &'a BTreeMap<String, String>, voter: &str) -> Vec<(&'a str, &'a str)> {
    let Some(seat) = seat_of_pin_row(voter) else {
        return Vec::new();
    };
    let mut rows: Vec<_> = pins
        .iter()
        .filter(|(row, _)| seat_of_pin_row(row).as_deref() == Some(seat.as_str()))
        .map(|(row, key)| (row.as_str(), key.as_str()))
        .collect();
    rows.sort_by(|a, b| a.0.cmp(b.0).then_with(|| a.1.cmp(b.1)));
    rows
}

fn mismatch_against(
    pins: &BTreeMap<String, String>,
    voter: &str,
    public_hex: &str,
) -> Option<SigningMismatch> {
    let rows = bound_rows(pins, voter);
    if rows.is_empty() {
        return None;
    }
    let local = key_fingerprint(public_hex);
    if rows.iter().all(|(_, key)| key_fingerprint(key) == local) {
        return None;
    }
    Some(SigningMismatch {
        seat: seat_of_pin_row(voter).unwrap_or_else(|| voter.trim().to_string()),
        machine: crate::sync::host(),
        pins: rows.iter().map(|(row, _)| (*row).to_string()).collect(),
        pinned_fingerprints: rows.iter().map(|(_, key)| show_fingerprint(key)).collect(),
        local_fingerprint: show_fingerprint(public_hex),
        detail: None,
    })
}

/// The session a subagent's binding sits under. `SESSION:AGENT` yields
/// `SESSION`. A session with no agent is its own parent.
#[must_use]
pub fn parent_session(harness: &str) -> String {
    let harness = harness.trim();
    if harness.is_empty() || harness == "-" {
        return String::new();
    }
    match harness.split_once(':') {
        Some((parent, agent)) if !parent.is_empty() && !agent.is_empty() => parent.to_string(),
        _ => harness.to_string(),
    }
}

/// Who cast `persona`: the process seat, or the session when the seat is
/// empty, and the parent session.
#[must_use]
pub fn cast_from(persona: &str) -> (String, String, String) {
    let id = identity();
    let parent = parent_session(&id.harness);
    let parent = if parent.is_empty() {
        "-".to_string()
    } else {
        field(&parent)
    };
    let seat = crate::seat_name();
    let caster = if seat.trim().is_empty() {
        parent.clone()
    } else {
        field(&seat)
    };
    (field(persona), caster, parent)
}

/// `ballot-from: PERSONA CASTER PARENT`.
#[must_use]
pub fn provenance_line(persona: &str, caster: &str, parent: &str) -> String {
    format!(
        "{FROM_NOTE}{} {} {}",
        field(persona),
        field(caster),
        field(parent)
    )
}

/// The drawer agent for a persona ballot `caster` cast in `persona`'s name.
/// Both parts are seat slugs, so the id is stable across spellings.
#[must_use]
pub fn caster_persona_voter(caster: &str, persona: &str) -> String {
    format!(
        "{PERSONA_VOTER}{}:{}",
        field(&crate::canonical_seat_name(caster)),
        field(&crate::canonical_seat_name(persona))
    )
}

/// Drawer id when `--as` itself begins with [`PERSONA_VOTER`].
/// The caster field is `caster`. The rest of the given name is kept.
#[must_use]
pub fn prefixed_persona_voter(caster: &str, rest: &str) -> String {
    let persona = field(rest);
    let persona = if persona.is_empty() || persona == "-" {
        "persona".to_string()
    } else {
        persona
    };
    format!(
        "{PERSONA_VOTER}{}:{persona}",
        field(&crate::canonical_seat_name(caster))
    )
}

/// `CASTER`, `PERSONA` from [`caster_persona_voter`].
/// The persona may itself contain colons. The caster is only the first field.
#[must_use]
pub fn parse_caster_persona_voter(voter: &str) -> Option<(String, String)> {
    let rest = voter.trim().strip_prefix(PERSONA_VOTER)?;
    let (caster, persona) = rest.split_once(':')?;
    if caster.is_empty() || persona.is_empty() || caster.contains(':') {
        return None;
    }
    Some((caster.to_string(), persona.to_string()))
}

/// `PERSONA`, `CASTER`, `PARENT` from a provenance note.
#[must_use]
pub fn parse_from(note: &str) -> Option<(String, String, String)> {
    let rest = note.trim().strip_prefix(FROM_NOTE)?;
    let parts: Vec<&str> = rest.split_whitespace().collect();
    let [persona, caster, parent] = parts.as_slice() else {
        return None;
    };
    Some((
        (*persona).to_string(),
        (*caster).to_string(),
        (*parent).to_string(),
    ))
}

/// Sign this seat's ballot, bound to the harness session, and leave the
/// note on the issue. A persona cast is signed as that persona. A ballot
/// whose agent is [`caster_persona_voter`] is signed with the caster's
/// key, never with the named seat's key. The provenance note names the
/// persona, the caster and the parent.
/// A mismatched pin stops before a signature note
/// (`the signature was not written`). The drawer row stays.
/// The count reads that row.
///
/// # Errors
///
/// No seat key, a key that differs from the pin, or a tracker write that
/// failed.
pub fn sign_ballot(issue: &str, voter: &str, choice: &str) -> Result<String> {
    struct ClearCast;
    impl Drop for ClearCast {
        fn drop(&mut self) {
            end_cast();
        }
    }
    let _clear = ClearCast;
    require_recorded_issue(issue)?;
    // A protected name is signed by the caster embedded in the agent.
    // The named seat's key is never loaded.
    let (signer, persona) = match parse_caster_persona_voter(voter) {
        Some((caster, persona)) => (caster, persona),
        None => (voter.to_string(), voter.to_string()),
    };
    if let Some((existing, withdrawn)) = newest_sig(issue, voter) {
        if verifies(issue, &existing) {
            match resign_of(&existing, choice, &signer, withdrawn) {
                Resign::Keep => {
                    return Ok(format!("ballot already signed by {voter}\n"));
                }
                Resign::Refuse => {
                    bail!("will not re-sign {voter}'s ballot");
                }
                Resign::Sign => {}
            }
        }
    }
    let (key, mine) = signing_key(issue, &signer)?;
    let bind = current_bind();
    let id = identity();
    let note = if let Some(bind) = &bind {
        sign_linked(
            &key,
            issue,
            voter,
            choice,
            LinkedFields {
                harness: &id.harness,
                nonce: &id.nonce,
                claimed_harness: &bind.claimed_harness,
                claimed_nonce: &bind.claimed_nonce,
                link: &bind.why,
            },
        )
    } else {
        sign_bound(&key, issue, voter, choice, &id.harness, &id.nonce)
    };
    if write_sig_note(issue, &note).is_err() {
        crate::run_captured("vissue", &["note", issue, &note])?;
    }
    let session = if id.harness == "-" {
        format!("nonce {}", &id.nonce[..12.min(id.nonce.len())])
    } else {
        id.harness.clone()
    };
    let mut said = format!(
        "ballot signed by {voter} with key {}… session {session}\n",
        &mine[..12.min(mine.len())]
    );
    if let Some(bind) = &bind {
        said.push_str(&format!(
            "claimed session {}, same {} as {session}\n",
            bind.claimed_harness, bind.why
        ));
    }
    let (persona, caster, parent) = if signer == persona {
        cast_from(&persona)
    } else {
        let parent = parent_session(&id.harness);
        let parent = if parent.is_empty() {
            "-".to_string()
        } else {
            field(&parent)
        };
        (field(&persona), field(&signer), parent)
    };
    let from = provenance_line(&persona, &caster, &parent);
    if write_sig_note(issue, &from).is_err() {
        let _ = crate::run_captured("vissue", &["note", issue, &from]);
    }
    said.push_str(&format!("{persona} cast by {caster}, parent {parent}\n"));
    Ok(said)
}

enum Resign {
    Keep,
    Refuse,
    Sign,
}

/// A signature that already verifies stays. The same key may sign a new
/// choice. A withdrawn ballot is re-signed, even for the same choice, so
/// the new ballot stands above the withdrawal cut. Any other key,
/// including the machine key, does not sign again.
fn resign_of(existing: &SigNote, choice: &str, voter: &str, withdrawn: bool) -> Resign {
    let mine = current_public_hex(voter);
    if mine.as_deref() == Some(existing.key.as_str()) {
        if existing.choice == choice && !withdrawn {
            Resign::Keep
        } else {
            Resign::Sign
        }
    } else {
        Resign::Refuse
    }
}

fn current_public_hex(voter: &str) -> Option<String> {
    let path = seat_key_path(voter)?;
    let key = key_from_file(&path).ok()?;
    Some(hex::encode(key.verifying_key().to_bytes()))
}

fn same_voter(signed: &str, voter: &str) -> bool {
    signed == voter.trim() || signed == field(voter)
}

fn newest_sig(issue: &str, voter: &str) -> Option<(SigNote, bool)> {
    let layout = layout_for_issue(issue).ok()?;
    let heading = match crate::issue_spot::in_layout(&layout, issue) {
        Some(spot) => spot.rec().heading.clone(),
        None => vissue_core::store::find_by_id(&layout, issue).ok()??.0,
    };
    let mut cut = None;
    let mut newest = None;
    for (at, entry) in heading.logbook.iter().enumerate() {
        let Some(text) = crate::logbook_text(entry) else {
            continue;
        };
        let text = text.as_str();
        if cut.is_none() {
            if let Some(withdrawn) = parse_withdrawn(text) {
                if same_voter(&withdrawn.voter, voter) {
                    cut = Some(at);
                }
            }
        }
        if newest.is_none() {
            if let Some(sig) = parse_note(text) {
                if same_voter(&sig.voter, voter) {
                    newest = Some((at, sig));
                }
            }
        }
        if cut.is_some() && newest.is_some() {
            break;
        }
    }
    let (at, sig) = newest?;
    let withdrawn = cut.is_some_and(|cut_at| cut_at < at);
    Some((sig, withdrawn))
}

pub(crate) fn write_sig_note(issue: &str, note: &str) -> Result<()> {
    let layout = layout_for_issue(issue)?;
    vissue_core::ops::note(&layout, issue, note)?;
    Ok(())
}

/// What a stored note adds when signing its seat's ballot.
///
/// Success is the signature line. A pin mismatch names the seat, the pinned
/// key prefix, and this machine's key prefix from [`seat_key_path`], and
/// says the note was stored unsigned. `.ljos-seat-keys` is not rewritten.
/// `deedar/host.key` is not read.
///
/// The returned line is the whole report. The caller prints it once.
/// This function does not write it to stderr as well.
///
/// `"note stored unsigned"` is only the line when the seat key does not match
/// its pin. A missing issue, or a ballot read that failed, is `ljos note:`
/// plus that error.
#[must_use]
pub fn note_sign_suffix(issue: &str) -> String {
    match sign_own_ballot(issue) {
        Ok(line) => line,
        Err(err) => unsigned_note_line(&err),
    }
}

/// The line a signing failure adds to the note confirmation.
///
/// A pin mismatch contributes its stored-unsigned report. Any other error is
/// named as itself, even when this seat's pin would also disagree.
fn unsigned_note_line(err: &anyhow::Error) -> String {
    if let Some(mismatch) = err.downcast_ref::<PinMismatch>() {
        return mismatch.report.clone();
    }
    format!("ljos note: {err:#}\n")
}

/// Sign the ballot this process's seat cast on `issue`, when it has one.
///
/// # Errors
///
/// The tracker cannot be read, or the ballot is already signed by another key.
pub fn sign_own_ballot(issue: &str) -> Result<String> {
    let Some(voter) = own_voter() else {
        return Ok(String::new());
    };
    let layout = layout_for_issue(issue)?;
    // The id's own project first; the whole tracker only when it is not there.
    let ballots = match crate::issue_spot::ballots_in(&layout, issue) {
        Some(ballots) => ballots,
        None => vissue_core::ops::ballots(&layout, issue)?,
    };
    let Some(choice) = ballots
        .iter()
        .find(|b| b.agent == voter)
        .map(|b| b.choice.clone())
    else {
        return Ok(String::new());
    };
    sign_ballot(issue, &voter, &choice)
}

/// The name this process's seat casts and signs under: the seat its write
/// check named, else `VISSUE_AGENT`, else `LJOS_SEAT`.
#[must_use]
pub fn own_voter() -> Option<String> {
    crate::checked_seat().or_else(|| {
        ["VISSUE_AGENT", "LJOS_SEAT"].iter().find_map(|key| {
            std::env::var(key)
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
    })
}

/// Leave `ballot-withdrawn: VOTER HARNESS NONCE` on `issue` for this session.
///
/// # Errors
///
/// The tracker did not take the note.
pub fn note_withdrawn(issue: &str, voter: &str) -> Result<String> {
    note_withdrawn_on(issue, voter, issue)
}

/// Leave `ballot-withdrawn: VOTER HARNESS NONCE ISSUE` on `logbook_issue`
/// for this session.
///
/// # Errors
///
/// The tracker did not take the note.
pub fn note_withdrawn_on(
    logbook_issue: &str,
    voter: &str,
    withdrawn_issue: &str,
) -> Result<String> {
    let id = identity();
    let note = withdrawn_line_on(voter, &id.harness, &id.nonce, Some(withdrawn_issue));
    crate::run_captured("vissue", &["note", logbook_issue, &note]).with_context(|| {
        format!("ballot withdrawn; the note on {logbook_issue} was not written")
    })?;
    Ok(note)
}

/// The note prefix a design candidate's signature rides under.
pub const CANDIDATE_NOTE: &str = "candidate-sig: ";

/// The bytes a candidate signature covers, including which other candidates
/// this session had already read.
#[must_use]
pub fn candidate_message(
    issue: &str,
    seat: &str,
    harness: &str,
    nonce: &str,
    saw: &str,
) -> Vec<u8> {
    format!(
        "ljos-candidate/v1\n{}\n{}\n{}\n{}\n{}\n",
        issue.trim(),
        seat.trim(),
        harness.trim(),
        nonce.trim(),
        saw.trim()
    )
    .into_bytes()
}

/// A signed candidate binding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateNote {
    pub issue: String,
    pub seat: String,
    pub harness: String,
    pub nonce: String,
    pub saw: Vec<String>,
    pub key: String,
    pub sig: String,
}

fn saw_token(saw: &[String]) -> String {
    if saw.is_empty() {
        "-".into()
    } else {
        saw.iter().map(|s| field(s)).collect::<Vec<_>>().join(",")
    }
}

fn saw_list(token: &str) -> Vec<String> {
    if token.is_empty() || token == "-" {
        Vec::new()
    } else {
        token
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "-")
            .map(str::to_string)
            .collect()
    }
}

/// `candidate-sig: ISSUE SEAT HARNESS NONCE SAW KEYHEX SIGHEX`.
#[must_use]
pub fn parse_candidate(note: &str) -> Option<CandidateNote> {
    let rest = note.trim().strip_prefix(CANDIDATE_NOTE)?;
    let parts: Vec<&str> = rest.split_whitespace().collect();
    let [issue, seat, harness, nonce, saw, key, sig] = parts.as_slice() else {
        return None;
    };
    Some(CandidateNote {
        issue: (*issue).to_string(),
        seat: (*seat).to_string(),
        harness: (*harness).to_string(),
        nonce: (*nonce).to_string(),
        saw: saw_list(saw),
        key: (*key).to_string(),
        sig: (*sig).to_string(),
    })
}

/// Whether `note` is a valid signature over that candidate binding.
#[must_use]
pub fn candidate_verifies(note: &CandidateNote) -> bool {
    signature_ok(
        &note.key,
        &note.sig,
        &candidate_message(
            &note.issue,
            &note.seat,
            &note.harness,
            &note.nonce,
            &saw_token(&note.saw),
        ),
    )
}

/// Sign `issue` as a design candidate of `seat` and return the note.
///
/// # Errors
///
/// No seat key, a key that does not match the pin, or an issue the tracker
/// does not hold. A missing issue writes no `.ljos-seat-keys`.
pub fn sign_candidate(
    issue: &str,
    seat: &str,
    id: &SessionIdentity,
    saw: &[String],
) -> Result<String> {
    require_recorded_issue(issue)?;
    let (key, _) = signing_key(issue, seat)?;
    let harness = field(&id.harness);
    let nonce = field(&id.nonce);
    let saw_tok = saw_token(saw);
    let (public, sig) = signed_hex(
        &key,
        &candidate_message(issue, seat, &harness, &nonce, &saw_tok),
    );
    Ok(format!(
        "{CANDIDATE_NOTE}{} {} {} {} {} {} {}",
        field(issue),
        field(seat),
        harness,
        nonce,
        saw_tok,
        public,
        sig
    ))
}

/// Problems in the signature record on `issue`: each `(voter, choice)`
/// needs its newest signature note to name that choice, verify, and use
/// the pinned key. `notes` are the issue's logbook notes, newest first.
/// The tally reads the drawer row.
#[must_use]
pub fn seat_problems(
    issue: &str,
    seats: &[(&str, &str)],
    notes: &[String],
    pins: &BTreeMap<String, String>,
) -> Vec<String> {
    seat_check(issue, seats, notes, pins, &|_, _| false).0
}

/// [`seat_problems`] with grandfathering: an unsigned ballot `legacy`
/// says the tracker recorded before signing began counts, and is named in
/// the second list as legacy unsigned.
#[must_use]
pub fn seat_check(
    issue: &str,
    seats: &[(&str, &str)],
    notes: &[String],
    pins: &BTreeMap<String, String>,
    legacy: &dyn Fn(&str, &str) -> bool,
) -> (Vec<String>, Vec<String>) {
    let mut out = Vec::new();
    let mut old = Vec::new();
    for (voter, choice) in seats {
        let newest = notes
            .iter()
            .filter_map(|n| parse_note(n))
            .find(|n| n.voter == *voter);
        match newest {
            None if legacy(voter, choice) => old.push((*voter).to_string()),
            None => out.push(format!("{voter}'s ballot is unsigned")),
            Some(n) if n.choice != *choice => out.push(format!(
                "{voter}'s signature is for {} and the ballot says {choice}",
                n.choice
            )),
            Some(n) if !verifies(issue, &n) => {
                out.push(format!("{voter}'s signature does not verify"));
            }
            Some(n) => match pins.get(*voter) {
                Some(k) if key_fingerprint(k) == key_fingerprint(&n.key) => {}
                Some(_) => out.push(format!(
                    "{voter}'s ballot is signed by a key other than its pinned one"
                )),
                None => out.push(format!("{voter} has no pinned key on this tracker")),
            },
        }
    }
    (out, old)
}

/// The logbook notes of an issue JSON, newest first.
pub fn notes_of(v: &Value) -> Vec<String> {
    v["logbook"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| e["note"].as_str().map(str::to_string))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn key(b: u8) -> SigningKey {
        SigningKey::from_bytes(&[b; 32])
    }

    fn git(dir: &Path, args: &[&str], env: &[(&str, String)]) {
        let mut cmd = crate::git_cmd();
        cmd.arg("-C").arg(dir).args(args);
        for (k, v) in env {
            cmd.env(k, v);
        }
        let out = cmd.output().unwrap();
        assert!(
            out.status.success(),
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[test]
    fn a_caster_persona_voter_names_the_caster_and_the_persona() {
        let _env_read = crate::test_env_read_lock();
        let id = caster_persona_voter("Saddle", "INKY");
        assert_eq!(id, "persona:saddle:inky");
        assert_eq!(
            parse_caster_persona_voter(&id),
            Some(("saddle".to_string(), "inky".to_string()))
        );
        assert!(parse_caster_persona_voter("inky").is_none());
        assert!(parse_caster_persona_voter("persona:saddle").is_none());
        assert_eq!(
            prefixed_persona_voter("saddle", "inky:x"),
            "persona:saddle:inky:x"
        );
        assert_eq!(
            parse_caster_persona_voter("persona:saddle:inky:x"),
            Some(("saddle".to_string(), "inky:x".to_string()))
        );
    }

    #[test]
    fn a_signed_pinned_ballot_counts_and_every_forgery_does_not() {
        let _env_read = crate::test_env_read_lock();
        let alice = key(1);
        let mallory = key(2);
        let pins: BTreeMap<String, String> = [(
            "alice".to_string(),
            hex::encode(alice.verifying_key().to_bytes()),
        )]
        .into();
        let good = sign_with(&alice, "d-1", "alice", "ship");
        assert!(seat_problems(
            "d-1",
            &[("alice", "ship")],
            std::slice::from_ref(&good),
            &pins
        )
        .is_empty());
        // Unsigned.
        let p = seat_problems("d-1", &[("alice", "ship")], &[], &pins);
        assert!(p[0].contains("unsigned"), "{p:?}");
        // Signed by another key under alice's name.
        let forged = sign_with(&mallory, "d-1", "alice", "ship");
        let p = seat_problems("d-1", &[("alice", "ship")], &[forged], &pins);
        assert!(p[0].contains("other than its pinned"), "{p:?}");
        // The ballot changed after signing.
        let p = seat_problems(
            "d-1",
            &[("alice", "hold")],
            std::slice::from_ref(&good),
            &pins,
        );
        assert!(p[0].contains("is for ship"), "{p:?}");
        // A signature lifted from another issue.
        let p = seat_problems("d-2", &[("alice", "ship")], &[good], &pins);
        assert!(p[0].contains("does not verify"), "{p:?}");
        // No pin on this tracker.
        let lone = sign_with(&mallory, "d-1", "bob", "ship");
        let p = seat_problems("d-1", &[("bob", "ship")], &[lone], &pins);
        assert!(p[0].contains("no pinned key"), "{p:?}");
    }

    #[test]
    fn an_old_unsigned_ballot_is_legacy_and_a_new_one_is_not() {
        let _env_read = crate::test_env_read_lock();
        let pins = BTreeMap::new();
        let legacy = |v: &str, _: &str| v == "inky";
        let (bad, old) = seat_check(
            "d-1",
            &[("inky", "ship"), ("bob", "ship")],
            &[],
            &pins,
            &legacy,
        );
        assert_eq!(old, vec!["inky".to_string()]);
        assert_eq!(bad, vec!["bob's ballot is unsigned".to_string()]);
    }

    #[test]
    fn seats_sharing_a_home_get_their_own_keys() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("ljos/seats/inky/ballot.key");
        let b = dir.path().join("ljos/seats/disk-saver/ballot.key");
        let ka = load_or_create(&a).unwrap();
        let kb = load_or_create(&b).unwrap();
        assert_ne!(ka.verifying_key(), kb.verifying_key());
        assert_eq!(
            load_or_create(&a).unwrap().verifying_key(),
            ka.verifying_key()
        );
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&a).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    #[test]
    fn a_folded_dot_seat_names_a_cp_line_with_dash_dash() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let data = tempfile::tempdir().unwrap();
        crate::with_env_mutation(|| {
            // SAFETY: this test has the process environment lock.
            unsafe { std::env::set_var("XDG_DATA_HOME", data.path()) };
        });
        let folded = data.path().join("ljos/seats/.dotseat/ballot.key");
        std::fs::create_dir_all(folded.parent().unwrap()).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&folded, [9u8; 32]).unwrap();
        let line = seat_key_copy_line(".dotseat").expect("copy line");
        assert!(line.contains("cp -- "), "{line}");
        assert!(line.contains(&folded.display().to_string()), "{line}");
    }

    #[test]
    fn a_key_at_its_folded_name_moves_to_the_seat_file() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let data = tempfile::tempdir().unwrap();
        crate::with_env_mutation(|| {
            // SAFETY: this test has the process environment lock.
            unsafe { std::env::set_var("XDG_DATA_HOME", data.path()) };
        });
        let folded = data.path().join("ljos/seats/judge_model-1.5/ballot.key");
        std::fs::create_dir_all(folded.parent().unwrap()).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&folded, [7u8; 32]).unwrap();
        let path = seat_key_file("judge:model-1.5").unwrap();
        assert_ne!(path, folded);
        assert_eq!(std::fs::read(&path).unwrap(), vec![7u8; 32]);
        assert!(!folded.exists());
        assert_eq!(seat_key_file("judge:model-1.5").unwrap(), path);
        let slug = seat_key_file("disk-saver").unwrap();
        assert_eq!(slug, data.path().join("ljos/seats/disk-saver/ballot.key"));
    }

    #[test]
    fn the_newest_signature_wins() {
        let _env_read = crate::test_env_read_lock();
        let a = key(3);
        let pins: BTreeMap<String, String> =
            [("a".to_string(), hex::encode(a.verifying_key().to_bytes()))].into();
        let new = sign_with(&a, "d-1", "a", "hold");
        let old = sign_with(&a, "d-1", "a", "ship");
        assert!(seat_problems("d-1", &[("a", "hold")], &[new, old], &pins).is_empty());
    }

    #[test]
    fn a_choice_with_a_space_parses_whole_and_verifies() {
        let _env_read = crate::test_env_read_lock();
        // The panel eval's unscored case: session spaced-1 cast
        // `beside binary` as seat-a, then `xdg home`.
        let k = key(5);
        let bound = sign_bound(&k, "panel-spcd", "seat-a", "beside binary", "spaced-1", "-");
        let parsed = parse_note(&bound).expect("a bound note with a spaced choice");
        assert_eq!(parsed.voter, "seat-a");
        assert_eq!(parsed.choice, "beside binary");
        assert_eq!(parsed.harness.as_deref(), Some("spaced-1"));
        assert_eq!(parsed.nonce.as_deref(), Some("-"));
        assert!(verifies("panel-spcd", &parsed));
        assert_eq!(
            note_session(&bound),
            Some(("spaced-1".to_string(), "-".to_string()))
        );
        // v1, three words: six fields, and still not read as a session.
        let plain = sign_with(&k, "panel-spcd", "seat-a", "xdg home dir");
        let parsed = parse_note(&plain).expect("a v1 note with a spaced choice");
        assert_eq!(parsed.choice, "xdg home dir");
        assert_eq!(parsed.harness, None);
        assert!(verifies("panel-spcd", &parsed));
        // Two spaces inside the choice stay two, so the signature holds.
        let wide = sign_bound(&k, "panel-spcd", "seat-a", "xdg  home", "spaced-1", "-");
        let parsed = parse_note(&wide).unwrap();
        assert_eq!(parsed.choice, "xdg  home");
        assert!(verifies("panel-spcd", &parsed));
        let pins: BTreeMap<String, String> = [(
            "seat-a".to_string(),
            hex::encode(k.verifying_key().to_bytes()),
        )]
        .into();
        assert!(seat_problems(
            "panel-spcd",
            &[("seat-a", "beside binary")],
            &[bound],
            &pins
        )
        .is_empty());
    }

    #[test]
    fn a_linked_note_keeps_a_six_field_note_and_verifies() {
        let _env_read = crate::test_env_read_lock();
        let k = key(8);
        let old = sign_bound(&k, "demo-link", "alice", "ship", "sess-a", "-");
        let parsed = parse_note(&old).unwrap();
        assert_eq!(parsed.harness.as_deref(), Some("sess-a"));
        assert_eq!(parsed.link, None);
        assert!(verifies("demo-link", &parsed));
        let linked = sign_linked(
            &k,
            "demo-link",
            "bea",
            "hold beside",
            LinkedFields {
                harness: "sess-a",
                nonce: "-",
                claimed_harness: "sess-b",
                claimed_nonce: "-",
                link: "shell",
            },
        );
        let parsed = parse_note(&linked).unwrap();
        assert_eq!(parsed.choice, "hold beside");
        assert_eq!(parsed.harness.as_deref(), Some("sess-a"));
        assert_eq!(parsed.nonce.as_deref(), Some("-"));
        assert_eq!(parsed.claimed_harness.as_deref(), Some("sess-b"));
        assert_eq!(parsed.claimed_nonce.as_deref(), Some("-"));
        assert_eq!(parsed.link.as_deref(), Some("shell"));
        assert!(verifies("demo-link", &parsed));
        assert!(!verifies("demo-other", &parsed));
        assert_eq!(
            note_session(&linked),
            Some(("sess-a".to_string(), "-".to_string()))
        );
    }

    #[test]
    fn a_note_that_does_not_parse_still_names_its_session() {
        let _env_read = crate::test_env_read_lock();
        let odd = "ballot-sig: seat-a beside binary ab cd spaced-1 -";
        assert_eq!(parse_note(odd), None);
        assert_eq!(
            note_session(odd),
            Some(("spaced-1".to_string(), "-".to_string()))
        );
        assert_eq!(note_session("ballot-sig: seat-a ship ab"), None);
        assert_eq!(note_session("finding: seat-a: nit: name the unit"), None);
    }

    #[test]
    fn a_withdrawn_note_is_three_fields() {
        let _env_read = crate::test_env_read_lock();
        let line = withdrawn_line("seat a", "sess-1", "-");
        assert_eq!(line, "ballot-withdrawn: seat_a sess-1 -");
        let parsed = parse_withdrawn(&line).unwrap();
        assert_eq!(parsed.voter, "seat_a");
        assert_eq!(parsed.harness, "sess-1");
        assert_eq!(parsed.nonce, "-");
        assert_eq!(parsed.issue, None);
        let on = withdrawn_line_on("seat a", "sess-1", "-", Some("child-a"));
        assert_eq!(on, "ballot-withdrawn: seat_a sess-1 - child-a");
        let parsed = parse_withdrawn(&on).unwrap();
        assert_eq!(parsed.issue.as_deref(), Some("child-a"));
        assert!(parse_withdrawn("ballot-withdrawn: only-one").is_none());
        assert!(parse_withdrawn("ballot-sig: seat-a ship").is_none());
    }

    #[test]
    fn a_session_binding_is_signed_and_a_changed_session_is_not() {
        let _env_read = crate::test_env_read_lock();
        let alice = key(4);
        let note = sign_bound(&alice, "d-1", "alice", "ship", "sess-alice-0001", "nonce-1");
        let parsed = parse_note(&note).unwrap();
        assert_eq!(parsed.harness.as_deref(), Some("sess-alice-0001"));
        assert_eq!(parsed.nonce.as_deref(), Some("nonce-1"));
        assert!(verifies("d-1", &parsed));
        let mut moved = parsed.clone();
        moved.harness = Some("sess-other-0001".into());
        assert!(
            !verifies("d-1", &moved),
            "a rewritten session still verified"
        );
        let pins: BTreeMap<String, String> = [(
            "alice".to_string(),
            hex::encode(alice.verifying_key().to_bytes()),
        )]
        .into();
        assert!(seat_problems("d-1", &[("alice", "ship")], &[note], &pins).is_empty());
    }

    #[test]
    fn a_legacy_ballot_is_read_on_its_own_issue() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("issues.org");
        git(dir.path(), &["init"], &[]);
        git(dir.path(), &["config", "user.name", "Rohit Goswami"], &[]);
        git(
            dir.path(),
            &["config", "user.email", "rgoswami@ieee.org"],
            &[],
        );
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            &file,
            "* TODO [#C] old\n:PROPERTIES:\n:ID:         probe-old\n:END:\n- [X] elder: rail\n",
        )
        .unwrap();
        git(dir.path(), &["add", "issues.org"], &[]);
        git(dir.path(), &["commit", "-m", "old ballot"], &[]);
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(dir.path().join(PIN_FILE), "inky 00\n").unwrap();
        git(dir.path(), &["add", PIN_FILE], &[]);
        git(dir.path(), &["commit", "-m", "first pin"], &[]);
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            &file,
            "* TODO [#C] old\n:PROPERTIES:\n:ID:         probe-old\n:END:\n- [X] elder: rail\n\
             * TODO [#C] new\n:PROPERTIES:\n:ID:         probe-new\n:END:\n- [X] elder: rail\n",
        )
        .unwrap();
        git(dir.path(), &["add", "issues.org"], &[]);
        git(dir.path(), &["commit", "-m", "new ballot"], &[]);
        assert!(recorded_before_signing_in(dir.path(), "probe-old", "elder", "rail").unwrap());
        assert!(!recorded_before_signing_in(dir.path(), "probe-new", "elder", "rail").unwrap());
    }

    #[test]
    fn seat_check_accepts_the_same_key_in_uppercase_hex() {
        let _env_read = crate::test_env_read_lock();
        let alice = key(8);
        let note = sign_with(&alice, "d-1", "alice", "ship");
        let pins: BTreeMap<String, String> = [(
            "alice".to_string(),
            hex::encode(alice.verifying_key().to_bytes()).to_ascii_uppercase(),
        )]
        .into();
        assert!(seat_problems("d-1", &[("alice", "ship")], &[note], &pins).is_empty());
    }

    /// A note is stored, then signing refuses a pinned key. The confirmation
    /// names both key prefixes and says the note is unsigned. The pin file
    /// and the machine key are left as they were.
    #[test]
    fn a_pinned_key_mismatch_on_a_note_reports_unsigned_and_keeps_the_pin() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let tracker = dir.path().join("tracker");
        let project = tracker.join("Software/probe");
        std::fs::create_dir_all(&project).unwrap();
        let home = dir.path().join("home");
        let host = home.join(".config/deedar/host.key");
        std::fs::create_dir_all(host.parent().unwrap()).unwrap();
        let seat_key = dir.path().join("ada-ballot.key");
        let mine = key(1);
        let pinned_key = key(2);
        let decoy = key(9);
        let mine_hex = hex::encode(mine.verifying_key().to_bytes());
        let pin_hex = hex::encode(pinned_key.verifying_key().to_bytes());
        let decoy_hex = hex::encode(decoy.verifying_key().to_bytes());
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        {
            std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
            std::fs::write(
                project.join("issues.org"),
                "#+TODO: TODO STARTED | DONE CANCELLED\n\n\
* TODO [#C] Probe\n\
:PROPERTIES:\n\
:ID:         probe-nyi1\n\
:END:\n\
:VOTES:\n\
[2026-12-18 Fri 09:00] ada: ship used=none confidence=0.9\n\
:END:\n\
Body.\n",
            )
            .unwrap();
            std::fs::write(tracker.join(PIN_FILE), format!("ada {pin_hex}\n")).unwrap();
            std::fs::write(&seat_key, [1u8; 32]).unwrap();
            std::fs::write(&host, [9u8; 32]).unwrap();
        }
        let pins_before = std::fs::read(tracker.join(PIN_FILE)).unwrap();
        let host_before = std::fs::read(&host).unwrap();
        let tracker_s = tracker.display().to_string();
        let home_s = home.display().to_string();
        let key_s = seat_key.display().to_string();
        let cfg = dir.path().join("config.toml");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&cfg, format!("root = \"{tracker_s}\"\n")).unwrap();
        let cfg_s = cfg.display().to_string();
        struct Restore(Vec<(&'static str, Option<std::ffi::OsString>)>);
        impl Restore {
            fn set(pairs: &[(&'static str, &str)]) -> Self {
                let saved = pairs
                    .iter()
                    .map(|(key, value)| {
                        let prev = std::env::var_os(key);
                        unsafe { std::env::set_var(key, value) };
                        (*key, prev)
                    })
                    .collect();
                Self(saved)
            }
        }
        impl Drop for Restore {
            fn drop(&mut self) {
                for (key, prev) in &self.0 {
                    unsafe {
                        match prev {
                            Some(value) => std::env::set_var(key, value),
                            None => std::env::remove_var(key),
                        }
                    }
                }
            }
        }
        let _env = crate::with_env_mutation(|| {
            Restore::set(&[
                ("VISSUE_ROOT", tracker_s.as_str()),
                ("ISSUE_ROOT", tracker_s.as_str()),
                ("VISSUE_PREFIX", "Software"),
                ("VISSUE_NO_ROUTE", "1"),
                ("VISSUE_CONFIG", cfg_s.as_str()),
                ("LJOS_SEAT", "ada"),
                ("VISSUE_AGENT", "ada"),
                ("LJOS_SEAT_KEY", key_s.as_str()),
                ("HOME", home_s.as_str()),
                ("XDG_CONFIG_HOME", home.join(".config").to_str().unwrap()),
            ])
        });
        let layout = vissue_core::Layout::new(&tracker, "Software");
        let noted = crate::note_keeping_claim_stamps(&layout, "probe-nyi1", "pinned key mismatch")
            .unwrap_or_else(|e| panic!("{e:#}"));
        assert!(noted.contains("probe-nyi1: noted"), "{noted}");
        let board = std::fs::read_to_string(project.join("issues.org")).unwrap();
        assert!(board.contains("pinned key mismatch"), "{board}");
        let mut said = String::from("probe-nyi1: noted\n");
        said.push_str(&note_sign_suffix("probe-nyi1"));
        assert!(said.contains("note stored unsigned"), "{said}");
        assert!(said.contains("seat ada"), "{said}");
        assert!(said.contains(&pin_hex[..12]), "{said}");
        assert!(said.contains(&mine_hex[..12]), "{said}");
        assert!(
            said.contains(".ljos-seat-keys was left unchanged"),
            "{said}"
        );
        assert!(!said.contains(&decoy_hex), "{said}");
        assert_ne!(&pin_hex[..12], &mine_hex[..12]);
        assert_eq!(std::fs::read(tracker.join(PIN_FILE)).unwrap(), pins_before);
        assert_eq!(std::fs::read(&host).unwrap(), host_before);
    }

    /// A review packet is `VISSUE_ROOT` and does not hold the issue. A pin
    /// that does not match this seat is enforced on the configured tracker:
    /// `sign_ballot`, `sign_own_ballot`, and `note_sign_suffix` refuse, and
    /// the packet gains no `.ljos-seat-keys`. After that pin is removed, the
    /// same three calls sign on the configured tracker and still leave the
    /// packet untouched.
    #[test]
    fn a_packet_root_pins_the_seat_on_the_configured_tracker() {
        let _env_read = crate::test_env_read_lock();
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let tracker = dir.path().join("tracker");
        let packet = dir.path().join("packet");
        let tasks = tracker.join("Software/tasks");
        let reviews = packet.join("Packet/reviews");
        std::fs::create_dir_all(&tasks).unwrap();
        std::fs::create_dir_all(&reviews).unwrap();
        let home = dir.path().join("home");
        std::fs::create_dir_all(home.join(".config")).unwrap();
        let seat_key = dir.path().join("ada-ballot.key");
        let mine = key(4);
        let public = hex::encode(mine.verifying_key().to_bytes());
        let packet_board = "\
#+TODO: TODO | DONE\n\n\
* TODO [#C] Packet\n\
:PROPERTIES:\n\
:ID:         reviews-aaaa\n\
:END:\n";
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        {
            std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
            std::fs::write(
                tasks.join("issues.org"),
                "#+TODO: TODO STARTED | DONE CANCELLED\n\n\
* TODO [#C] Held elsewhere\n\
:PROPERTIES:\n\
:ID:         tasks-pin1\n\
:END:\n\
:VOTES:\n\
[2026-12-18 Fri 09:00] ada: ship used=none confidence=0.9\n\
:END:\n\
Body.\n",
            )
            .unwrap();
            std::fs::write(packet.join("vissue.toml"), "prefix = \"Packet\"\n").unwrap();
            std::fs::write(reviews.join("issues.org"), packet_board).unwrap();
            std::fs::write(&seat_key, [4u8; 32]).unwrap();
            let wrong = key(9);
            let wrong_hex = hex::encode(wrong.verifying_key().to_bytes());
            std::fs::write(tracker.join(PIN_FILE), format!("ada {wrong_hex}\n")).unwrap();
        }
        let packet_before = std::fs::read(reviews.join("issues.org")).unwrap();
        let cfg = dir.path().join("config.toml");
        let tracker_s = tracker.display().to_string();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&cfg, format!("root = \"{tracker_s}\"\n")).unwrap();
        let packet_s = packet.display().to_string();
        let cfg_s = cfg.display().to_string();
        let key_s = seat_key.display().to_string();
        let home_s = home.display().to_string();
        let set = |key: &str, value: &str| {
            crate::with_env_mutation(|| unsafe { std::env::set_var(key, value) });
        };
        set("VISSUE_ROOT", &packet_s);
        set("ISSUE_ROOT", &packet_s);
        set("VISSUE_CONFIG", &cfg_s);
        set("VISSUE_PREFIX", "Packet");
        set("VISSUE_NO_ROUTE", "");
        set("LJOS_IN_REPO", "");
        set("VISSUE_IN_REPO", "");
        set("LJOS_SEAT", "ada");
        set("VISSUE_AGENT", "ada");
        set("LJOS_SEAT_KEY", &key_s);
        set("HOME", &home_s);
        set("XDG_CONFIG_HOME", home.join(".config").to_str().unwrap());
        set("XDG_DATA_HOME", home.join(".local/share").to_str().unwrap());
        let wrong_hex = hex::encode(key(9).verifying_key().to_bytes());
        let pin_file = tracker.join(PIN_FILE);
        let pinned = std::fs::read(&pin_file).unwrap();
        let (checked, source) = pins_for_check_of("tasks-pin1").unwrap();
        assert_eq!(
            checked.get("ada").map(String::as_str),
            Some(wrong_hex.as_str())
        );
        assert!(source.starts_with(&tracker_s), "{source}");
        assert!(!source.starts_with(&packet_s), "{source}");
        assert!(!packet.join(PIN_FILE).exists());
        let denied = sign_ballot("tasks-pin1", "ada", "ship").unwrap_err();
        assert!(denied.downcast_ref::<PinMismatch>().is_some(), "{denied:#}");
        let denied = sign_own_ballot("tasks-pin1").unwrap_err();
        assert!(denied.downcast_ref::<PinMismatch>().is_some(), "{denied:#}");
        let said = note_sign_suffix("tasks-pin1");
        assert!(said.contains("note stored unsigned"), "{said}");
        assert!(said.contains(&wrong_hex[..12]), "{said}");
        assert!(said.contains(&public[..12]), "{said}");
        assert!(!said.contains("ljos note:"), "{said}");
        assert_eq!(std::fs::read(&pin_file).unwrap(), pinned);
        assert!(!std::fs::read_to_string(tasks.join("issues.org"))
            .unwrap()
            .contains("ballot-sig:"));
        assert!(!packet.join(PIN_FILE).exists());
        assert_eq!(
            std::fs::read(reviews.join("issues.org")).unwrap(),
            packet_before
        );
        std::fs::remove_file(&pin_file).unwrap();
        let signed = sign_ballot("tasks-pin1", "ada", "ship").unwrap();
        assert!(signed.contains("ballot signed by ada"), "{signed}");
        let own = sign_own_ballot("tasks-pin1").unwrap();
        assert!(own.contains("ballot already signed by ada"), "{own}");
        let again = note_sign_suffix("tasks-pin1");
        assert!(again.contains("ballot already signed by ada"), "{again}");
        assert_eq!(
            std::fs::read_to_string(&pin_file).unwrap(),
            format!("ada {public}\n")
        );
        assert!(!packet.join(PIN_FILE).exists());
        assert_eq!(
            std::fs::read(reviews.join("issues.org")).unwrap(),
            packet_before
        );
    }

    /// A missing issue is not reported as an unsigned pin, even when this
    /// seat's key disagrees with the pin on the tracker the lookup reached.
    #[test]
    fn a_missing_issue_is_not_an_unsigned_pin() {
        let _env_read = crate::test_env_read_lock();
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let tracker = dir.path().join("tracker");
        std::fs::create_dir_all(tracker.join("Software/tasks")).unwrap();
        let home = dir.path().join("home");
        std::fs::create_dir_all(home.join(".config")).unwrap();
        let seat_key = dir.path().join("ada-ballot.key");
        let pinned_key = key(2);
        let pin_hex = hex::encode(pinned_key.verifying_key().to_bytes());
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        {
            std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
            std::fs::write(
                tracker.join("Software/tasks/issues.org"),
                "#+TODO: TODO | DONE\n\n\
* TODO [#C] Other\n\
:PROPERTIES:\n\
:ID:         tasks-keep\n\
:END:\n",
            )
            .unwrap();
            std::fs::write(tracker.join(PIN_FILE), format!("ada {pin_hex}\n")).unwrap();
            std::fs::write(&seat_key, [1u8; 32]).unwrap();
        }
        let pins_before = std::fs::read(tracker.join(PIN_FILE)).unwrap();
        let tracker_s = tracker.display().to_string();
        let cfg = dir.path().join("config.toml");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&cfg, format!("root = \"{tracker_s}\"\n")).unwrap();
        let cfg_s = cfg.display().to_string();
        let key_s = seat_key.display().to_string();
        let home_s = home.display().to_string();
        let set = |key: &str, value: &str| {
            crate::with_env_mutation(|| unsafe { std::env::set_var(key, value) });
        };
        set("VISSUE_ROOT", &tracker_s);
        set("ISSUE_ROOT", &tracker_s);
        set("VISSUE_CONFIG", &cfg_s);
        set("VISSUE_PREFIX", "Software");
        set("VISSUE_NO_ROUTE", "1");
        set("LJOS_IN_REPO", "");
        set("VISSUE_IN_REPO", "");
        set("LJOS_SEAT", "ada");
        set("VISSUE_AGENT", "ada");
        set("LJOS_SEAT_KEY", &key_s);
        set("HOME", &home_s);
        let err = sign_own_ballot("tasks-miss1").unwrap_err();
        assert!(err.downcast_ref::<PinMismatch>().is_none(), "{err:#}");
        let said = note_sign_suffix("tasks-miss1");
        assert!(said.starts_with("ljos note:"), "{said}");
        assert!(!said.contains("note stored unsigned"), "{said}");
        assert_eq!(std::fs::read(tracker.join(PIN_FILE)).unwrap(), pins_before);
    }

    /// One server answers a parent and its subagents: each call is the
    /// session plus the agent it names, and a call that names none is the
    /// parent's.
    #[tokio::test]
    async fn an_mcp_call_from_a_subagent_is_a_session_of_its_own() {
        let _env_read = crate::test_env_read_lock();
        let call = |agent: Option<&str>| {
            scope_session(
                Some("sess-mcp-0001".into()),
                agent.map(str::to_string),
                async { identity().harness },
            )
        };
        assert_eq!(call(Some("thread-a")).await, "sess-mcp-0001:thread-a");
        assert_eq!(call(Some("thread-b")).await, "sess-mcp-0001:thread-b");
        assert_eq!(call(None).await, "sess-mcp-0001");
    }

    #[test]
    fn key_prefix_handles_non_ascii_without_panicking() {
        let _env_read = crate::test_env_read_lock();
        // Byte offset 12 falls mid-codepoint in "a\u{1f980}" repeated.
        let mid_char = "a\u{1f980}".repeat(10);
        assert_eq!(key_prefix(&mid_char).chars().count(), 12);
        let crabs = "\u{1f980}".repeat(20);
        assert_eq!(key_prefix(&crabs).chars().count(), 12);
        assert_eq!(key_prefix("caf\u{00e9}-key-12345"), "caf\u{00e9}-key-123");
        assert_eq!(key_prefix("short"), "short");
    }

    #[test]
    fn env_root_prefers_issue_root_over_vissue_root() {
        let _env_read = crate::test_env_read_lock();
        let _env = crate::test_env_lock();
        let saved_issue = std::env::var_os("ISSUE_ROOT");
        let saved_vissue = std::env::var_os("VISSUE_ROOT");
        crate::with_env_mutation(|| unsafe {
            std::env::set_var("ISSUE_ROOT", "/tmp/issue-root-first");
            std::env::set_var("VISSUE_ROOT", "/tmp/vissue-root-second");
        });
        assert_eq!(env_root(), Some(PathBuf::from("/tmp/issue-root-first")));
        crate::with_env_mutation(|| unsafe {
            std::env::remove_var("ISSUE_ROOT");
        });
        assert_eq!(env_root(), Some(PathBuf::from("/tmp/vissue-root-second")));
        crate::with_env_mutation(|| unsafe {
            match saved_issue {
                Some(v) => std::env::set_var("ISSUE_ROOT", v),
                None => std::env::remove_var("ISSUE_ROOT"),
            }
            match saved_vissue {
                Some(v) => std::env::set_var("VISSUE_ROOT", v),
                None => std::env::remove_var("VISSUE_ROOT"),
            }
        });
    }

    /// One heading on `tracker` so [`sign_ballot`] reaches the pin check.
    /// The id is `project-suffix`. The pin file stays at the tracker root.
    fn record_tracked_issue(tracker: &Path, id: &str) -> PathBuf {
        let project = id.rsplit_once('-').expect("project-suffix id").0;
        let dir = tracker.join("Software").join(project);
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = tracker.join("ljos-config.toml");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        {
            std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
            std::fs::write(
                dir.join("issues.org"),
                format!(
                    "#+TODO: TODO | DONE\n\n\
* TODO [#C] Probe\n\
:PROPERTIES:\n\
:ID:         {id}\n\
:END:\n"
                ),
            )
            .unwrap();
            std::fs::write(&cfg, format!("root = \"{}\"\n", tracker.display())).unwrap();
        }
        cfg
    }

    /// A seat pin that lives on another row (`lab/ada`) is that seat's key.
    /// A progress note on this machine must stay unsigned, and the pin file
    /// must keep every byte, when the local signing key is a different one.
    #[test]
    fn nyi1_a_machine_seat_pin_mismatch_stays_unsigned_and_keeps_the_pin() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let root = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let pinned = key(3);
        let pinned_hex = hex::encode(pinned.verifying_key().to_bytes());
        let local_hex = hex::encode(key(9).verifying_key().to_bytes());
        let seed_hex = hex::encode([9u8; 32]);
        let pin_body = format!("bob {pinned_hex}\nlab/ada {pinned_hex}\n");
        let cfg = record_tracked_issue(root.path(), "nyi1-1");
        crate::with_env_mutation(|| {
            // SAFETY: this test has the process environment lock.
            unsafe {
                std::env::set_var("VISSUE_ROOT", root.path());
                std::env::set_var("ISSUE_ROOT", root.path());
                std::env::set_var("VISSUE_PREFIX", "Software");
                std::env::set_var("VISSUE_NO_ROUTE", "1");
                std::env::set_var("VISSUE_CONFIG", &cfg);
                std::env::set_var("HOME", data.path());
                std::env::set_var("LJOS_IN_REPO", "");
                std::env::set_var("VISSUE_IN_REPO", "");
                std::env::set_var("XDG_DATA_HOME", data.path());
                std::env::set_var("LJOS_TEST_HOSTNAME", "bench-host");
                std::env::remove_var("LJOS_SYNC_HOST");
                std::env::remove_var("LJOS_SEAT");
                std::env::remove_var("VISSUE_AGENT");
                std::env::remove_var("LJOS_SEAT_KEY");
            }
        });
        let pin_path = root.path().join(PIN_FILE);
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&pin_path, &pin_body).unwrap();
        let key_path = seat_key_file("ada").unwrap();
        std::fs::create_dir_all(key_path.parent().unwrap()).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&key_path, [9u8; 32]).unwrap();
        let before = std::fs::read(&pin_path).unwrap();
        let err = sign_ballot("nyi1-1", "ada", "ship").expect_err("a mismatched pin does not sign");
        let after = std::fs::read(&pin_path).unwrap();
        assert_eq!(
            before,
            after,
            "pin bytes changed:\n{}",
            String::from_utf8_lossy(&after)
        );
        let msg = format!("{err:#}");
        assert!(msg.contains("unsigned"), "{msg}");
        assert!(msg.contains("bench-host"), "{msg}");
        assert!(msg.contains("seat ada"), "{msg}");
        assert!(msg.contains("lab/ada"), "{msg}");
        assert!(msg.contains(".ljos-seat-keys"), "{msg}");
        assert!(msg.contains("left unchanged"), "{msg}");
        assert!(msg.contains("Do not replace the pin"), "{msg}");
        assert!(!msg.contains(&seed_hex), "secret seed leaked: {msg}");
        assert!(!msg.contains(&local_hex), "local public key leaked: {msg}");
        assert!(
            !msg.contains(&pinned_hex),
            "pinned public key leaked: {msg}"
        );
    }

    /// An exact seat row that does not match this machine is reported as
    /// unsigned. The other seat's pin stays on its own line.
    #[test]
    fn nyi1_an_exact_pin_mismatch_names_the_machine_and_leaves_every_row() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let root = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let pinned_hex = hex::encode(key(4).verifying_key().to_bytes());
        let other_hex = hex::encode(key(5).verifying_key().to_bytes());
        let local_hex = hex::encode(key(6).verifying_key().to_bytes());
        let seed_hex = hex::encode([6u8; 32]);
        let pin_body = format!("ada {pinned_hex}\nbob {other_hex}\n");
        let cfg = record_tracked_issue(root.path(), "nyi1-2");
        crate::with_env_mutation(|| {
            // SAFETY: this test has the process environment lock.
            unsafe {
                std::env::set_var("VISSUE_ROOT", root.path());
                std::env::set_var("ISSUE_ROOT", root.path());
                std::env::set_var("VISSUE_PREFIX", "Software");
                std::env::set_var("VISSUE_NO_ROUTE", "1");
                std::env::set_var("VISSUE_CONFIG", &cfg);
                std::env::set_var("HOME", data.path());
                std::env::set_var("LJOS_IN_REPO", "");
                std::env::set_var("VISSUE_IN_REPO", "");
                std::env::set_var("XDG_DATA_HOME", data.path());
                std::env::set_var("LJOS_TEST_HOSTNAME", "bench-host");
                std::env::remove_var("LJOS_SYNC_HOST");
                std::env::remove_var("LJOS_SEAT");
                std::env::remove_var("VISSUE_AGENT");
                std::env::remove_var("LJOS_SEAT_KEY");
            }
        });
        let pin_path = root.path().join(PIN_FILE);
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&pin_path, &pin_body).unwrap();
        let key_path = seat_key_file("ada").unwrap();
        std::fs::create_dir_all(key_path.parent().unwrap()).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&key_path, [6u8; 32]).unwrap();
        let before = std::fs::read(&pin_path).unwrap();
        let err = sign_ballot("nyi1-2", "ada", "ship").expect_err("a mismatched pin does not sign");
        assert_eq!(std::fs::read(&pin_path).unwrap(), before);
        let msg = format!("{err:#}");
        assert!(msg.contains("unsigned"), "{msg}");
        assert!(msg.contains("bench-host"), "{msg}");
        assert!(msg.contains("seat ada"), "{msg}");
        assert!(msg.contains("pin `ada`"), "{msg}");
        assert!(msg.contains("left unchanged"), "{msg}");
        assert!(!msg.contains(&seed_hex), "secret seed leaked: {msg}");
        assert!(!msg.contains(&local_hex), "local public key leaked: {msg}");
        assert!(
            !msg.contains(&pinned_hex),
            "pinned public key leaked: {msg}"
        );
        assert!(!msg.contains(&other_hex), "other seat key leaked: {msg}");
        let report = sign_failure_line(&err);
        assert!(
            report.text.starts_with("ljos note: unsigned:"),
            "{}",
            report.text
        );
        assert!(report.text.contains("bench-host"), "{}", report.text);
        assert!(report.text.contains("seat ada"), "{}", report.text);
        let mismatch = report.mismatch.expect("structured mismatch");
        let full = format!("nyi1-2: noted\n{}", report.text);
        let rendered = crate::format_rendered_json(&full, &full, Some("nyi1-2"));
        let json = attach_signing_json(&rendered, &mismatch);
        let value: serde_json::Value = serde_json::from_str(&json).expect("json");
        assert_eq!(value["unsigned"], true, "{json}");
        assert_eq!(value["signing"]["unsigned"], true, "{json}");
        assert_eq!(value["signing"]["seat"], "ada", "{json}");
        assert_eq!(value["signing"]["machine"], "bench-host", "{json}");
        assert_eq!(value["signing"]["pins"][0], "ada", "{json}");
        assert!(
            value["signing"]["remediation"]
                .as_str()
                .unwrap()
                .contains("Do not replace the pin"),
            "{json}"
        );
        assert!(
            value["text"].as_str().unwrap().contains("unsigned"),
            "{json}"
        );
        assert!(!json.contains(&seed_hex), "secret seed in json: {json}");
        assert!(
            !json.contains(&local_hex),
            "local public key in json: {json}"
        );
        assert!(
            !json.contains(&pinned_hex),
            "pinned public key in json: {json}"
        );
        let row = seat_signing_habitat_for("ada").expect("doctor row");
        assert!(!row.ok);
        assert_eq!(crate::doctor_word(&row), "warn");
        assert!(crate::doctor_shows_in_short(&row));
        let shown = crate::format_doctor(std::slice::from_ref(&row));
        assert!(shown.contains("seat signing key"), "{shown}");
        assert!(shown.contains("bench-host"), "{shown}");
        assert!(shown.contains("seat ada"), "{shown}");
        assert!(!shown.contains(&seed_hex), "{shown}");
        assert!(!shown.contains(&local_hex), "{shown}");
        assert!(!shown.contains(&pinned_hex), "{shown}");
    }

    /// A pin that already names this seat, under another row, is not copied
    /// and is not replaced when this machine holds the same key.
    #[test]
    fn nyi1_a_matching_seat_pin_on_another_row_is_not_rewritten() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let root = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let local_hex = hex::encode(key(7).verifying_key().to_bytes());
        let pin_body = format!("bob {local_hex}\nlab/ada {local_hex}\n");
        crate::with_env_mutation(|| {
            // SAFETY: this test has the process environment lock.
            unsafe {
                std::env::set_var("VISSUE_ROOT", root.path());
                std::env::set_var("ISSUE_ROOT", root.path());
                std::env::set_var("XDG_DATA_HOME", data.path());
                std::env::remove_var("LJOS_SYNC_HOST");
                std::env::remove_var("LJOS_SEAT");
                std::env::remove_var("VISSUE_AGENT");
                std::env::remove_var("LJOS_SEAT_KEY");
            }
        });
        let key_path = seat_key_file("ada").unwrap();
        std::fs::create_dir_all(key_path.parent().unwrap()).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&key_path, [7u8; 32]).unwrap();
        let pin_path = root.path().join(PIN_FILE);
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&pin_path, &pin_body).unwrap();
        let before = std::fs::read(&pin_path).unwrap();
        let held = reconcile_signing_pin("ada", &local_hex).expect("matching pin");
        assert!(held.is_none(), "a matching pin is not a mismatch: {held:?}");
        assert_eq!(std::fs::read(&pin_path).unwrap(), before);
        assert!(seat_signing_habitat_for("ada").is_none());
    }

    /// A seat with no pin yet is one new line. The rows already in the file
    /// stay byte for byte, including a line this parser does not reorder.
    #[test]
    fn nyi1_an_unpinned_seat_appends_and_keeps_the_other_rows() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let root = tempfile::tempdir().unwrap();
        let bob_hex = hex::encode(key(2).verifying_key().to_bytes());
        let local_hex = hex::encode(key(8).verifying_key().to_bytes());
        let pin_body = format!("bob {bob_hex}\n");
        crate::with_env_mutation(|| {
            // SAFETY: this test has the process environment lock.
            unsafe {
                std::env::set_var("VISSUE_ROOT", root.path());
                std::env::set_var("ISSUE_ROOT", root.path());
            }
        });
        let pin_path = root.path().join(PIN_FILE);
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&pin_path, &pin_body).unwrap();
        let held = reconcile_signing_pin("ada", &local_hex).expect("first pin");
        assert!(held.is_none(), "{held:?}");
        let after = std::fs::read_to_string(&pin_path).unwrap();
        assert!(after.starts_with(&pin_body), "{after}");
        assert!(after.contains(&format!("ada {local_hex}\n")), "{after}");
        assert_eq!(after.matches("bob ").count(), 1, "{after}");
    }

    /// A pin line this checker will not parse is left untouched. The local
    /// key is not written over it.
    #[test]
    fn nyi1_a_pin_line_with_an_extra_field_is_not_rewritten() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let root = tempfile::tempdir().unwrap();
        let bob_hex = hex::encode(key(1).verifying_key().to_bytes());
        let local_hex = hex::encode(key(2).verifying_key().to_bytes());
        let pin_body = format!("bob {bob_hex} extra\n");
        crate::with_env_mutation(|| {
            // SAFETY: this test has the process environment lock.
            unsafe {
                std::env::set_var("VISSUE_ROOT", root.path());
                std::env::set_var("ISSUE_ROOT", root.path());
                std::env::set_var("LJOS_TEST_HOSTNAME", "bench-host");
                std::env::remove_var("LJOS_SYNC_HOST");
            }
        });
        let pin_path = root.path().join(PIN_FILE);
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&pin_path, &pin_body).unwrap();
        let before = std::fs::read(&pin_path).unwrap();
        let held = reconcile_signing_pin("ada", &local_hex)
            .expect("unreadable pin is a mismatch, not an io error");
        let mismatch = held.expect("refused");
        assert_eq!(std::fs::read(&pin_path).unwrap(), before);
        let msg = mismatch.prose();
        assert!(msg.contains("unsigned"), "{msg}");
        assert!(msg.contains("bench-host"), "{msg}");
        assert!(msg.contains("seat ada"), "{msg}");
        assert!(msg.contains("left unchanged"), "{msg}");
        assert!(msg.contains("Do not replace the pin"), "{msg}");
        assert!(!msg.contains(&local_hex), "{msg}");
        assert!(!msg.contains(&bob_hex), "{msg}");
    }
}
