//! A note written after a commit.
//!
//! The claim book is gone. What stays is the guard's notion of a temporary
//! home, a durable file replace, and one line in the runtime log when a
//! commit lands.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use serde_json::Value;

static LAST_ACTIVITY: AtomicU64 = AtomicU64::new(0);
static DURABLE_WRITES: AtomicUsize = AtomicUsize::new(0);
/// Per-conversation issue `ljos_start` / `ljos_sitting` / `ljos_claim` opened
/// in this process, keyed by conversation/holder scope so a shared MCP server
/// never leaks one conversation's sitting into another.
type IssueKey = (String, String);

struct OpenIssue {
    id: String,
    tagged: bool,
}

static OPEN_ISSUES: std::sync::Mutex<std::collections::BTreeMap<IssueKey, OpenIssue>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

/// Held for the body of a write that replaces a file.
pub struct DurableWrite(());

impl Drop for DurableWrite {
    fn drop(&mut self) {
        DURABLE_WRITES.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Mark one write in progress. Drop the guard when the write returns.
#[must_use]
pub fn durable_write() -> DurableWrite {
    DURABLE_WRITES.fetch_add(1, Ordering::AcqRel);
    DurableWrite(())
}

/// A [`durable_write`] guard is still held.
#[must_use]
pub fn durable_pending() -> bool {
    DURABLE_WRITES.load(Ordering::Acquire) > 0
}

/// MCP tools that write a habitat. The book no longer joins them to a claim.
const MCP_WRITES: &[&str] = &[
    "ljos_remember",
    "ljos_prefer",
    "ljos_forget",
    "ljos_deed",
    "ljos_table",
    "ljos_rule",
    "ljos_vote",
    "ljos_learn",
    "ljos_trust",
    "ljos_persona",
    "ljos_playbook",
    "ljos_graded",
    "ljos_consolidate",
    "ljos_calibrate",
    "ljos_habit",
];

/// Whether this MCP tool writes a habitat.
#[must_use]
pub fn mcp_tool_writes(name: &str) -> bool {
    MCP_WRITES.contains(&name)
}

/// A write tool runs on its own. The book does not attach it to a claim.
pub fn before_mcp_write(_name: &str, _args: Option<&serde_json::Map<String, Value>>) {}

/// The server exit no longer finishes claims.
pub fn mcp_shutdown() {}

/// Note that a tool ran, so the idle watcher waits another window.
pub fn touch_activity() {
    LAST_ACTIVITY.store(now_secs(), Ordering::Relaxed);
}

/// Unix seconds of the last [`touch_activity`], or zero.
#[must_use]
pub fn last_activity() -> u64 {
    LAST_ACTIVITY.load(Ordering::Relaxed)
}

/// Unix seconds now.
#[must_use]
pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}

/// Count one tool call in this process.
pub fn note_mcp_process_call() {}

/// The next process does not finish a claim book.
pub fn resume_seat() {}

/// How long a silent MCP server sits. Unset is thirty minutes.
#[must_use]
pub fn idle_limit() -> Option<Duration> {
    idle_limit_from(std::env::var("LJOS_MCP_IDLE").ok().as_deref())
}

/// How [`idle_limit_from`] read one value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IdleRead {
    /// `0`, `off`, `false`, `no`, or a zero duration.
    Off,
    /// A quiet window.
    Window(Duration),
    /// Empty or not a window. Thirty minutes is in effect.
    Fallback(Duration),
}

/// The same reading as [`idle_limit_from`], with a fallback named apart
/// from an explicit off.
#[must_use]
pub(crate) fn idle_limit_read(raw: Option<&str>) -> IdleRead {
    let Some(raw) = raw.map(str::trim).filter(|text| !text.is_empty()) else {
        return IdleRead::Fallback(Duration::from_secs(30 * 60));
    };
    let lowered = raw.to_ascii_lowercase();
    if matches!(lowered.as_str(), "0" | "off" | "false" | "no") {
        return IdleRead::Off;
    }
    match super::reap::parse_idle(raw) {
        Ok(window) if window.is_zero() => IdleRead::Off,
        Ok(window) => IdleRead::Window(window),
        Err(_) => IdleRead::Fallback(Duration::from_secs(30 * 60)),
    }
}

/// [`idle_limit`] from an already-read value.
#[must_use]
pub fn idle_limit_from(raw: Option<&str>) -> Option<Duration> {
    match idle_limit_read(raw) {
        IdleRead::Off => None,
        IdleRead::Window(window) | IdleRead::Fallback(window) => Some(window),
    }
}

/// Whether `now` is at least `limit` past `last`.
#[must_use]
pub fn idle_due(now: u64, last: u64, limit: Duration) -> bool {
    last > 0 && now.saturating_sub(last) >= limit.as_secs()
}

/// The idle watcher does not finish a claim book.
pub fn spawn_idle_finish() {}

/// Words a model passes when it does not know the issue id.
#[must_use]
pub fn blank_issue(id: &str) -> bool {
    matches!(
        id.trim().to_ascii_lowercase().as_str(),
        "" | "none"
            | "null"
            | "nil"
            | "n/a"
            | "na"
            | "undefined"
            | "unknown"
            | "-"
            | "n.a."
            | "n.a"
    )
}

// The default sitting and a plain start are the same caller. Only
// the reserved seat key has this spelling. Real session tags stay distinct.
pub(crate) fn caller_holder(raw: &str) -> &str {
    let Some((seat, _)) = raw.split_once('@') else {
        return raw;
    };
    if raw == super::holder_for_session(seat, &super::seat_conversation_key(seat)) {
        seat
    } else {
        raw
    }
}

fn peer_issue(raw: &str) -> Option<String> {
    let (seat, scope) = issue_scope_key(None);
    let raw = raw.trim();
    let slots = OPEN_ISSUES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    slots.iter().find_map(|((other, key), slot)| {
        (other == &seat
            && key != &scope
            && (slot.id == raw || (raw.len() == 32 && super::work_id(&slot.id) == raw)))
            .then(|| slot.id.clone())
    })
}

fn check_shared_target(raw: &str) -> anyhow::Result<()> {
    let assignee = super::holder_name();
    if let Some(issue) = peer_issue(raw) {
        return check_start_target(&issue, &assignee);
    }
    // A different server may own the sitting. Check the ticket's project
    // directly, without treating a graph node or prose as a tracker id.
    let id = raw.trim();
    let Some(spot) = super::issue_spot::find(id) else {
        return Ok(());
    };
    let card = spot
        .card()
        .ok_or_else(|| anyhow::anyhow!("claim: cannot read the holder of {id}"))?;
    let held = super::unscoped_holder(card["claimed_by"].as_str().unwrap_or_default(), id);
    // Other seats can contribute to the ticket under their own names.
    if !held.is_empty() && super::holder_parts(held).0 == super::holder_parts(&assignee).0 {
        check_recorded_holder(id, &assignee, &card)?;
    }
    Ok(())
}

/// Protect a ticket open in another conversation of the same seat.
/// Re-read the holder after a handoff or a new connection.
///
/// # Errors
///
/// The tracker cannot confirm the caller or still names another holder.
pub async fn check_shared_write(raw: &str) -> anyhow::Result<()> {
    let raw = raw.to_string();
    super::tool_bound::blocking(move || check_shared_target(&raw)).await?
}

fn issue_scope_key(session: Option<&str>) -> IssueKey {
    let seat = super::canonical_seat_name(&super::seat_name());
    let id = session
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(super::ballot_sig::call_session)
        .or_else(super::conversation_id);
    let scope = match id {
        Some(id) => format!("session:{id}"),
        None => format!("holder:{}", caller_holder(&super::holder_name())),
    };
    (seat, scope)
}

/// The issue `raw` names. A placeholder is not an issue. A blank argument
/// is the issue [`session_issue`] holds for this conversation.
#[must_use]
pub fn canonical_issue(raw: Option<&str>, session: Option<&str>) -> Option<String> {
    if let Some(id) = raw
        .map(str::trim)
        .filter(|id| !blank_issue(id))
        .map(str::to_string)
    {
        return Some(id);
    }
    session_issue(session)
}

/// The issue this conversation's `ljos_start` / `ljos_sitting` opened.
#[must_use]
pub fn session_issue(session: Option<&str>) -> Option<String> {
    let key = issue_scope_key(session);
    OPEN_ISSUES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(&key)
        .map(|slot| slot.id.clone())
}

/// The issue [`start_work`] filed and claimed for the current conversation,
/// until [`note_finished`].
#[must_use]
pub fn open_issue() -> Option<String> {
    session_issue(None)
}

/// Remember `id` as the issue this conversation writes on.
pub fn remember_issue(id: &str) {
    let id = id.trim();
    if id.is_empty() {
        return;
    }
    let key = issue_scope_key(None);
    let slot = OpenIssue {
        id: id.to_string(),
        tagged: super::holder_parts(caller_holder(&super::holder_name()))
            .1
            .is_some(),
    };
    OPEN_ISSUES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(key, slot);
}

/// Drop the issue [`start_work`] opened for the current conversation, once that
/// issue is finished or released.
pub fn note_finished(issue: &str) {
    let key = issue_scope_key(None);
    let mut slots = OPEN_ISSUES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if slots.get(&key).is_some_and(|slot| slot.id == issue) {
        slots.remove(&key);
    }
}

/// A write cannot take a different caller's issue by spelling only the
/// shared seat. Re-read the tracker so release still permits a handoff.
pub(crate) fn check_start_target(issue: &str, assignee: &str) -> anyhow::Result<()> {
    check_recorded_holder(issue, assignee, &super::tracker_show_json(issue)?)
}

fn check_recorded_holder(issue: &str, assignee: &str, card: &Value) -> anyhow::Result<()> {
    if matches!(card["state"].as_str(), Some("DONE" | "CANCELLED")) {
        return Ok(());
    }
    let held = card["claimed_by"].as_str().unwrap_or_default().trim();
    let clean = super::unscoped_holder(held, issue);
    if !held.is_empty()
        && caller_holder(clean) != caller_holder(super::unscoped_holder(assignee, issue))
    {
        let seat = super::holder_parts(clean).0;
        if let Some(quiet) = super::takeover::quiet_peer(issue, assignee, &seat, card) {
            let span = super::takeover::span_words(quiet);
            return Err(super::policy_label::labelled(
                "claim-conflict",
                format!(
                    "claim: {issue} is held by another conversation ({held}, seat {seat}). The holder looks stale: the claim has been quiet {span} and no running conversation on this host is named for it. To take it over, call `ljos_claim` on this connection with seat `{seat}`, node `{issue}` and `takeover=true`."
                ),
            ));
        }
        return Err(super::policy_label::labelled(
            "claim-conflict",
            format!(
                "claim: {issue} is held by another ({held}, seat {seat}), not by {assignee}, so run `ljos send {} TEXT`.",
                super::mailbox_of(clean)
            ),
        ));
    }
    Ok(())
}

/// Two tagged sessions may work independently. A call that gained or
/// lost its tag must resolve the existing claim before filing a new one.
pub(crate) fn check_start_owner(assignee: &str) -> anyhow::Result<()> {
    let (seat, _) = issue_scope_key(None);
    let tagged = super::holder_parts(caller_holder(assignee)).1.is_some();
    let candidates: Vec<String> = OPEN_ISSUES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .filter(|((other_seat, _), slot)| *other_seat == seat && slot.tagged != tagged)
        .map(|(_, slot)| slot.id.clone())
        .collect();
    for issue in candidates {
        check_start_target(&issue, assignee)?;
    }
    Ok(())
}

fn claim_error(err: &anyhow::Error, id: &str) -> String {
    if let Some(policy) = super::policy_label::as_policy(err) {
        format!("label {}: {}", policy.label, policy.detail)
    } else {
        format!("ljos_start could not claim {id}: {err:#}")
    }
}

/// File one issue for `task` when this conversation has none, claim it, and
/// remember it. Passing an explicit `issue` switches this conversation to that
/// issue instead of silently reusing an older sitting.
///
/// # Errors
///
/// The task is empty, the tracker cannot find or file the issue, or the
/// caller cannot claim it. A refusal leaves the current sitting alone.
pub fn start_work(issue: Option<&str>, repo: Option<&str>, task: &str) -> Result<String, String> {
    let task = task.split_whitespace().collect::<Vec<_>>().join(" ");
    if task.is_empty() {
        return Err("ljos_start: pass the task in one sentence".into());
    }
    let explicit = issue
        .map(str::trim)
        .filter(|id| !blank_issue(id))
        .map(str::to_string);
    let current = open_issue();
    let assignee = super::holder_name();
    if let Some(id) = explicit.as_ref().or(current.as_ref()) {
        check_start_target(id, &assignee).map_err(|err| claim_error(&err, id))?;
    }
    let (id, fresh) = if let Some(explicit_id) = explicit {
        if current.as_deref() == Some(explicit_id.as_str()) {
            (explicit_id, false)
        } else {
            (explicit_id, true)
        }
    } else if let Some(id) = current {
        (id, false)
    } else {
        check_start_owner(&assignee).map_err(|err| claim_error(&err, "a new ticket"))?;
        (file_task(&task, repo)?, true)
    };
    let claimed = super::claim(&id, &assignee).map_err(|err| claim_error(&err, &id))?;
    remember_issue(&id);
    let noted = if fresh {
        String::new()
    } else {
        super::attach_to_issue(&id, &task).unwrap_or_else(|err| format!("note: {err:#}\n"))
    };
    log_line(&format!("start: {id} {task}"));
    Ok(format!("claimed {id}\n{noted}{claimed}"))
}

/// File `task` as one issue in the seat's tracker. The project is the last
/// path component of `repo`, else `work`.
fn file_task(task: &str, repo: Option<&str>) -> Result<String, String> {
    super::tracker_place::pin_root();
    super::tracker_place::aim_tracker()?;
    let layout =
        vissue_core::Layout::resolve(None, None).map_err(|err| format!("ljos_start: {err}"))?;
    if let Some(repo) = super::tracker_place::product_checkout(layout.root()) {
        return Err(super::tracker_place::product_write_refusal(&repo));
    }
    let project = repo
        .map(std::path::Path::new)
        .and_then(|path| path.file_name())
        .and_then(|name| name.to_str())
        .map(str::trim)
        .filter(|name| !name.is_empty() && *name != "." && *name != "..")
        .unwrap_or("work")
        .to_string();
    let project = super::project_name(&project)?;
    let dir = layout.projects_dir().join(&project);
    std::fs::create_dir_all(&dir).map_err(|err| format!("ljos_start: {err}"))?;
    let made = vissue_core::ops::create(
        &layout,
        &project,
        task,
        vissue_core::ops::CreateOpts {
            quiet: true,
            issue_type: Some("task"),
            ..vissue_core::ops::CreateOpts::default()
        },
    )
    .map_err(|err| format!("ljos_start: {err}"))?;
    let id = made.trim().to_string();
    if id.is_empty() || !id.contains('-') {
        return Err("ljos_start: filing printed no id".into());
    }
    let _ = super::persist_tracker(&id, "filed");
    Ok(id)
}

/// Finishes nothing. Bind it so a drop is still a drop.
pub struct ShutdownFinish;

impl Drop for ShutdownFinish {
    fn drop(&mut self) {}
}

/// Append one line to the seat's `book.log`.
pub fn log_line(line: &str) {
    let dir = super::runtime_dir();
    let _ = std::fs::create_dir_all(&dir);
    #[expect(
        clippy::disallowed_methods,
        reason = "opens a path that is not a git hook"
    )]
    let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("book.log"))
    else {
        return;
    };
    use std::io::Write;
    let _ = writeln!(file, "{line}");
}

/// The seat name, or this process, for a caller that still asks.
#[must_use]
pub fn seat_session() -> String {
    std::env::var("LJOS_SEAT")
        .ok()
        .map(|raw| raw.trim().to_string())
        .filter(|raw| !raw.is_empty())
        .unwrap_or_else(|| std::process::id().to_string())
}

/// The issue argument when it is not a placeholder. A missing or blank
/// argument is the issue this seat holds.
///
/// # Errors
///
/// The argument is a placeholder, or it is blank and this seat holds no issue.
pub fn note_issue(raw: Option<&str>) -> Result<String, String> {
    if let Some(id) = canonical_issue(raw, None) {
        return Ok(id);
    }
    match super::held_issue_read() {
        Ok(Some(id)) => {
            check_shared_target(&id).map_err(|err| claim_error(&err, &id))?;
            Ok(id)
        }
        Ok(None) => Err("ljos_note: pass an issue id".into()),
        Err(err) => Err(err.to_string()),
    }
}

/// No claims to list.
#[must_use]
pub fn prompt_claims() -> String {
    String::new()
}

/// A commit message does not book an issue.
#[must_use]
pub fn named_open_issue(_message: &str) -> Option<String> {
    None
}

/// The SessionStart brief is not printed. The book does not keep one.
pub fn print_brief_once() {}

/// Nothing to recall onto a commit.
#[must_use]
pub fn commit_recall_line(_session: &str, _repo: &str, _subject: &str) -> Option<String> {
    None
}

/// One line after `head` lands in `repo`.
#[must_use]
pub fn note_after_commit(repo: &str, head: &str, subject: &str) -> String {
    let subject = subject.split_whitespace().collect::<Vec<_>>().join(" ");
    let short = head.chars().take(12).collect::<String>();
    let line = if subject.is_empty() {
        format!("note: {short} in {repo}")
    } else {
        format!("note: {short} {subject}")
    };
    log_line(&line);
    line
}

/// Whether the guard should stay out of this process.
#[must_use]
pub fn guard_suspended() -> bool {
    ljos_off() || (temp_home().is_some() && !guard_forced_on())
}

/// `LJOS_GUARD` set to one of the on-switches.
#[must_use]
pub fn guard_forced_on() -> bool {
    matches!(
        std::env::var("LJOS_GUARD").ok().as_deref(),
        Some("1" | "true" | "TRUE" | "yes" | "YES" | "on" | "ON")
    )
}

fn ljos_off() -> bool {
    matches!(
        std::env::var("LJOS_OFF").ok().as_deref(),
        Some("1" | "true" | "TRUE" | "yes" | "YES" | "on" | "ON")
    )
}

/// Whether `LJOS_OFF` is set to one of its on-switches.
#[must_use]
pub fn ljos_is_off() -> bool {
    ljos_off()
}

/// `HOME` when it is a temporary directory or sits inside one.
#[must_use]
pub fn temp_home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|home| path_is_temp(Some(home.as_path())))
}

/// Why [`guard_suspended`] holds. `None` when the guard is on.
#[must_use]
pub fn guard_off_reason() -> Option<String> {
    if ljos_off() {
        return Some("off: LJOS_OFF is set".to_string());
    }
    if guard_forced_on() {
        return None;
    }
    temp_home().map(|home| {
        let shown = home.display().to_string();
        format!(
            "off: HOME ({}) is a temporary directory, and ljos stays out of test sandboxes. \
             `LJOS_GUARD=on` keeps it on",
            shown.escape_debug()
        )
    })
}

/// Whether `path` is a temporary directory or sits inside one.
#[must_use]
pub fn path_is_temp(path: Option<&Path>) -> bool {
    path.is_some_and(|path| path_is_temp_in(path, &temp_roots()))
}

/// [`path_is_temp`] against the given temp roots.
fn path_is_temp_in(path: &Path, roots: &[PathBuf]) -> bool {
    if path.as_os_str().is_empty() {
        return false;
    }
    let path = canonical_existing_prefix(path);
    roots.iter().any(|root| path.starts_with(root))
}

/// `path` with the longest existing prefix resolved, and the missing
/// tail put back. `canonicalize` of a path that does not exist yet
/// returns the spelling unchanged, so `/tmp/scratch` would not match a
/// temp root of `/private/tmp` when `/tmp` is a symlink. On macOS `/tmp`
/// resolves to `/private/tmp`.
fn canonical_existing_prefix(path: &Path) -> PathBuf {
    let mut missing = Vec::new();
    let mut cur = path.to_path_buf();
    loop {
        if let Ok(mut real) = std::fs::canonicalize(&cur) {
            for name in missing.iter().rev() {
                if name == "." {
                    continue;
                }
                if name == ".." {
                    real.pop();
                } else {
                    real.push(name);
                }
            }
            return real;
        }
        let seg = match cur.components().next_back() {
            Some(std::path::Component::Normal(name)) => name.to_os_string(),
            Some(std::path::Component::ParentDir) => std::ffi::OsString::from(".."),
            Some(std::path::Component::CurDir) => std::ffi::OsString::from("."),
            _ => return path.to_path_buf(),
        };
        missing.push(seg);
        if !cur.pop() {
            return path.to_path_buf();
        }
    }
}

/// [`path_is_temp`] for a path already resolved.
#[must_use]
pub fn resolved_path_is_temp(path: &Path) -> bool {
    temp_roots().iter().any(|root| path.starts_with(root))
}

#[cfg(test)]
thread_local! {
    /// Temp roots that stand in for the machine's on one test thread.
    pub(crate) static TEST_TEMP_ROOTS: std::cell::RefCell<Option<Vec<PathBuf>>> =
        const { std::cell::RefCell::new(None) };
}

fn per_session_tmpdir(raw: &std::ffi::OsStr, passwd_home: Option<&Path>) -> Option<PathBuf> {
    if raw.is_empty() {
        return None;
    }
    let candidate = Path::new(raw);
    if !candidate.is_absolute() {
        return None;
    }
    let resolved = canonical_existing_prefix(candidate);
    if resolved.components().count() < 3 {
        return None;
    }
    // Without a passwd home there is no telling a sandbox TMPDIR from one
    // that holds the person's own home, so TMPDIR is not a temp root.
    let pw = canonical_existing_prefix(passwd_home?);
    if pw.starts_with(&resolved) {
        return None;
    }
    Some(resolved)
}

pub(crate) fn temp_roots() -> Vec<PathBuf> {
    #[cfg(test)]
    if let Some(roots) = TEST_TEMP_ROOTS.with(|r| r.borrow().clone()) {
        return roots;
    }
    // A relative or empty `TMPDIR` is not a temp root. The bytes stay as
    // given, so this read is that value and not a path this process stored.
    let tmpdir = std::env::var_os("TMPDIR");
    temp_roots_for(tmpdir.as_deref(), crate::proc_tree::own_home().as_deref())
}

/// The temp roots for a `TMPDIR` value and a passwd home.
fn temp_roots_for(tmpdir: Option<&std::ffi::OsStr>, passwd_home: Option<&Path>) -> Vec<PathBuf> {
    let mut roots = vec![
        #[cfg(not(unix))]
        std::env::temp_dir(),
        PathBuf::from("/tmp"),
        PathBuf::from("/var/tmp"),
        PathBuf::from("/private/tmp"),
        PathBuf::from("/dev/shm"),
    ];
    if let Some(tmp) = tmpdir.and_then(|t| per_session_tmpdir(t, passwd_home)) {
        roots.push(tmp);
    }
    roots
        .into_iter()
        .map(|root| std::fs::canonicalize(&root).unwrap_or(root))
        .collect()
}

/// Hook events are not booked.
#[must_use]
pub fn books(_event: &str) -> bool {
    false
}

/// Nothing to recall.
#[must_use]
pub fn recall_for(_raw: &str, _call: &super::HookCall) -> String {
    String::new()
}

pub(crate) type ActingFor = ((u32, u64), Option<String>);

pub(crate) fn act_for(_owner: Option<ActingFor>) {}

pub(crate) fn observe_queued(_raw: &str, _call: &super::HookCall) -> bool {
    false
}

pub(crate) fn session_key(call: &super::HookCall) -> String {
    call.session
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| std::process::id().to_string())
}

pub(crate) fn hook_owner() -> (u32, u64) {
    (0, 0)
}

enum Persistence {
    Sync,
    Hint,
}

/// Sync the new file before renaming it over `path`.
pub(crate) fn replace_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    replace_file(path, bytes, Persistence::Sync)
}

/// Publish a whole file whose contents the reader can always rebuild.
pub(crate) fn replace_hint(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    replace_file(path, bytes, Persistence::Hint)
}

fn replace_file(path: &Path, bytes: &[u8], persistence: Persistence) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let mut tmp_name = path
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_else(|| "note".into());
    tmp_name.push(format!(".tmp-{}-{stamp}", std::process::id()));
    let tmp = dir.join(tmp_name);
    #[cfg(unix)]
    let mode = existing_mode(path);
    {
        let mut options = std::fs::OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "opens a path that is not a git hook"
        )]
        let mut out = options.open(&tmp)?;
        out.write_all(bytes)?;
        if matches!(persistence, Persistence::Sync) {
            out.sync_all()?;
        }
    }
    #[cfg(unix)]
    {
        crate::change_mode(&tmp, mode & 0o666)?;
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "renames a path that is not a git hook"
    )]
    if let Err(err) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}

#[cfg(unix)]
fn existing_mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::symlink_metadata(path)
        .ok()
        .filter(|meta| meta.file_type().is_file())
        .map(|meta| meta.permissions().mode() & 0o777)
        .unwrap_or(0o600)
}

/// Read a regular file, at most a megabyte.
pub(crate) fn read_text_bounded(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > 1_048_576 {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

#[cfg(test)]
mod temp_path_tests {
    use super::*;

    /// A path that is not created yet, under a symlink the temp root
    /// resolves through, is still inside that root.
    #[test]
    fn a_missing_path_under_a_symlinked_temp_is_temporary() {
        let _env_read = crate::test_env_read_lock();
        let root = tempfile::tempdir().unwrap();
        let real = root.path().join("private/tmp");
        std::fs::create_dir_all(&real).unwrap();
        let link = root.path().join("tmp");
        #[expect(
            clippy::disallowed_methods,
            reason = "links a path that is not a git hook"
        )]
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let canon = std::fs::canonicalize(&link).unwrap();
        TEST_TEMP_ROOTS.with(|roots| roots.replace(Some(vec![canon.clone()])));
        let missing = link.join("scratch");
        assert!(
            path_is_temp(Some(&missing)),
            "{} against {}",
            missing.display(),
            canon.display()
        );
        TEST_TEMP_ROOTS.with(|roots| roots.replace(None));
    }

    #[test]
    fn guard_off_reason_escapes_home_newlines() {
        let _env_read = crate::test_env_read_lock();
        let _env = crate::test_env_lock();
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("home\nrun-this");
        std::fs::create_dir_all(&home).unwrap();
        crate::with_env_mutation(|| unsafe {
            std::env::set_var("HOME", &home);
            std::env::remove_var("LJOS_OFF");
            std::env::remove_var("LJOS_GUARD");
        });
        let reason = guard_off_reason().unwrap();
        assert!(!reason.contains('\n'), "{reason:?}");
        assert!(reason.contains("\\nrun-this"), "{reason}");
    }

    // Only the reserved default maps to the bare caller.
    #[test]
    fn the_default_sitting_and_a_plain_start_share_one_holder() {
        let _read = crate::test_env_read_lock();
        let seat = "scope-default";
        let bare = crate::holder_for_session(seat, &crate::seat_conversation_key(seat));
        let tagged = crate::holder_for_session(seat, "explicit-session");
        assert_eq!(caller_holder(&bare), seat);
        assert_eq!(caller_holder(seat), seat);
        assert_eq!(caller_holder(&tagged), tagged);
    }

    #[test]
    fn a_shared_server_keys_an_issue_by_both_seat_and_call() {
        let _read = crate::test_env_read_lock();
        let seat = |name: &str| {
            crate::BoundCallSeat::enter(crate::Seat {
                seat: name.into(),
                holder: format!("{name}@testholder"),
                source: "test".into(),
            })
        };
        let _first = seat("scope-first");
        let _outer = crate::BoundCallConversation::enter("dialogue-a".into());
        remember_issue("example-alpha");
        {
            let _second = seat("scope-second");
            assert_eq!(open_issue(), None);
            remember_issue("example-beta");
            assert_eq!(open_issue().as_deref(), Some("example-beta"));
            note_finished("example-beta");
        }
        {
            let _other = crate::ballot_sig::bind_call_session(Some("dialogue-b".into()), None);
            assert_eq!(open_issue(), None);
            remember_issue("example-alpha");
            note_finished("example-alpha");
            assert_eq!(open_issue(), None);
        }
        assert_eq!(open_issue().as_deref(), Some("example-alpha"));
        assert_eq!(
            canonical_issue(Some("example-next"), None).as_deref(),
            Some("example-next")
        );
        note_finished("example-alpha");
    }

    #[test]
    fn open_issues_stay_isolated_across_conversations_in_one_process() {
        let _env_read = crate::test_env_read_lock();
        let _env = crate::test_env_lock();
        let prev = std::env::var_os("LJOS_SESSION_ID");

        crate::with_env_mutation(|| unsafe {
            std::env::set_var("LJOS_SESSION_ID", "conv-alpha-isolation-test");
        });
        remember_issue("proj-alpha-1");
        assert_eq!(open_issue().as_deref(), Some("proj-alpha-1"));

        crate::with_env_mutation(|| unsafe {
            std::env::set_var("LJOS_SESSION_ID", "conv-beta-isolation-test");
        });
        assert_eq!(
            open_issue(),
            None,
            "a second conversation must not inherit the first conversation's sitting issue"
        );
        remember_issue("proj-beta-2");
        assert_eq!(open_issue().as_deref(), Some("proj-beta-2"));
        assert_eq!(
            session_issue(Some("conv-alpha-isolation-test")).as_deref(),
            Some("proj-alpha-1")
        );
        assert_eq!(
            session_issue(Some("conv-beta-isolation-test")).as_deref(),
            Some("proj-beta-2")
        );

        note_finished("proj-beta-2");
        assert_eq!(open_issue(), None);
        assert_eq!(
            session_issue(Some("conv-alpha-isolation-test")).as_deref(),
            Some("proj-alpha-1"),
            "finishing one conversation must leave the other conversation's sitting intact"
        );

        crate::with_env_mutation(|| unsafe {
            std::env::set_var("LJOS_SESSION_ID", "conv-alpha-isolation-test");
        });
        note_finished("proj-alpha-1");
        assert_eq!(open_issue(), None);

        crate::with_env_mutation(|| unsafe {
            match prev {
                Some(v) => std::env::set_var("LJOS_SESSION_ID", v),
                None => std::env::remove_var("LJOS_SESSION_ID"),
            }
        });
    }
}
