//! Push a tracker checkout without losing another seat's edits.
//!
//! Seats share one tracker. A later push is rejected as non-fast-forward.
//! A push rebases with autostash only to integrate remote commits.
//! Ljos checks edits outside the tracker and recovers those Git leaves
//! in the stash. When the rebase stops on a conflict, issue org files are
//! merged field by field. Atom logs are re-exported by the `ljos-atoms`
//! driver, which writes this machine's log again rather than keeping
//! either side. A file that still has two headings with one `:ID:` is
//! folded. Nothing is force-pushed.

mod push_urls;

use std::cell::Cell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

static PATHSPEC_SEQ: AtomicU64 = AtomicU64::new(0);

const ATTEMPTS: usize = 6;
/// The status git's `die()` exits with (usage.c). A failed URL, transport
/// or sign-in dies, and so do a missing remote ref, a bad remote name and
/// a locked repository. A refused update exits 1.
const GIT_DIED: i32 = 128;
/// What git or ssh prints, in lower case, when a fetch or push died before
/// the remote took part: the messages of git's http, transport and connect
/// code and of ssh's connect and auth steps.
const UNREACHED_SIGNS: &[&str] = &[
    "authentication failed",
    "could not read username",
    "could not read password",
    "terminal prompts disabled",
    "unable to access",
    "could not resolve host",
    "does not appear to be a git repository",
    "connection refused",
    "timed out",
    "permission denied (publickey",
    "host key verification failed",
    "no route to host",
    "network is unreachable",
];
/// What a fetch or push error starts with when the remote was not reached.
const NOT_REACHED: &str = "remote not reached: ";
const ATTR_ORG: &str = "*.org merge=ljos-org";
const ATTR_ATOMS: &str = ".ljos/atoms/* merge=ljos-atoms";
const DRIVER_KEY: &str = "merge.ljos-atoms.driver";
const DRIVER_NAME_KEY: &str = "merge.ljos-atoms.name";
const DRIVER_NAME: &str = "re-export local atoms";
const ORG_DRIVER_KEY: &str = "merge.ljos-org.driver";
const ORG_DRIVER_NAME_KEY: &str = "merge.ljos-org.name";
const ORG_DRIVER_NAME: &str = "field-merge issue org files";
const ATTR_COMMIT: &str = "chore(tracker): field-merge org files and re-export atoms on merge";
const FOLD_COMMIT: &str = "chore(tracker): fold duplicate issue headings";

/// How long `git rebase --abort` and `git merge --abort` may run after the
/// push deadline. The allowance starts when the abort starts, so a deadline
/// that has already passed still leaves the checkout on its branch.
const ABORT_ALLOWANCE: Duration = Duration::from_secs(5);

thread_local! {
    static PUSH_UNTIL: Cell<Option<Instant>> = const { Cell::new(None) };
    static ABORT_UNTIL: Cell<Option<Instant>> = const { Cell::new(None) };
    static ABORT_DEPTH: Cell<u32> = const { Cell::new(0) };
}

/// One deadline for every git command, commit-lock wait, and pause in a
/// tracker push.
///
/// `git`, `held_lock`, `sleep_bounded`, and `land_deferred_writes` stop
/// at this instant. Dropping the guard restores the previous deadline.
/// `git rebase --abort`, `git merge --abort`, and the commit lock taken
/// before `leave_clean` use [`ABORT_ALLOWANCE`].
#[must_use = "the push deadline lasts until this guard drops"]
pub(crate) struct PushDeadline {
    previous: Option<Instant>,
}

impl PushDeadline {
    /// Stop the push at `until`.
    pub(crate) fn arm(until: Instant) -> Self {
        let previous = PUSH_UNTIL.with(|cell| cell.replace(Some(until)));
        Self { previous }
    }
}

impl Drop for PushDeadline {
    fn drop(&mut self) {
        let previous = self.previous.take();
        PUSH_UNTIL.with(|cell| cell.set(previous));
    }
}

/// Sets [`ABORT_UNTIL`] for one cleanup. Nested opens share the outer
/// instant, so a check and the abort that follows it have one allowance.
/// [`AbortWindow::fresh`] grants a full [`ABORT_ALLOWANCE`] even when an
/// outer window has already spent its budget.
struct AbortWindow {
    previous: Option<Instant>,
}

impl AbortWindow {
    fn open() -> Self {
        let previous = ABORT_UNTIL.with(|cell| {
            let prev = cell.get();
            if prev.is_none() {
                cell.set(Some(Instant::now() + ABORT_ALLOWANCE));
            }
            prev
        });
        ABORT_DEPTH.with(|depth| depth.set(depth.get().saturating_add(1)));
        Self { previous }
    }

    fn fresh() -> Self {
        let previous =
            ABORT_UNTIL.with(|cell| cell.replace(Some(Instant::now() + ABORT_ALLOWANCE)));
        ABORT_DEPTH.with(|depth| depth.set(depth.get().saturating_add(1)));
        Self { previous }
    }
}

impl Drop for AbortWindow {
    fn drop(&mut self) {
        ABORT_DEPTH.with(|depth| {
            let n = depth.get().saturating_sub(1);
            depth.set(n);
            if n == 0 {
                ABORT_UNTIL.with(|cell| cell.set(None));
            } else {
                ABORT_UNTIL.with(|cell| cell.set(self.previous));
            }
        });
    }
}

/// The instant [`PushDeadline`] armed on this thread.
pub(crate) fn push_until() -> Option<Instant> {
    PUSH_UNTIL.with(|cell| cell.get())
}

/// Time left in the open abort window. `None` when the window is closed.
pub(crate) fn abort_allowance_left() -> Option<Duration> {
    ABORT_UNTIL.with(|cell| {
        cell.get()
            .map(|until| until.saturating_duration_since(Instant::now()))
    })
}

/// The instant the next git command must stop. An open abort window wins,
/// so cleanup is not cut by a push deadline that has already passed.
fn command_until() -> Option<Instant> {
    ABORT_UNTIL
        .with(|cell| cell.get())
        .or_else(|| PUSH_UNTIL.with(|cell| cell.get()))
}

fn push_spent() -> bool {
    push_until().is_some_and(|until| Instant::now() >= until)
}

fn abort_window_for_cleanup() -> Option<AbortWindow> {
    push_until().is_some().then(AbortWindow::open)
}

fn abort_window_fresh() -> Option<AbortWindow> {
    push_until().is_some().then(AbortWindow::fresh)
}

fn deadline_line(args: &[&str], limit: Duration) -> String {
    crate::call_deadline::stall_line("git", args, limit)
}

fn spent_output(args: &[&str], limit: Duration) -> Output {
    use std::os::unix::process::ExitStatusExt;
    Output {
        status: std::process::ExitStatus::from_raw(1),
        stdout: Vec::new(),
        stderr: deadline_line(args, limit).into_bytes(),
    }
}

/// Sleep for `pause`, and stop early when the push deadline is sooner.
/// `false` when that deadline has already passed.
fn sleep_bounded(pause: Duration) -> bool {
    match push_until() {
        Some(until) => {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            std::thread::sleep(pause.min(left));
            Instant::now() < until
        }
        None => {
            std::thread::sleep(pause);
            true
        }
    }
}

/// The tracker commit lock, given up at the push deadline. `None` when
/// that deadline has passed or another holder kept the lock until then.
/// With no deadline this is [`crate::tracker_commit_lock`].
fn held_lock(dir: &Path) -> Option<crate::CommitLock> {
    match push_until() {
        Some(until) => {
            if Instant::now() >= until {
                None
            } else {
                crate::tracker_commit_lock_by(dir, until)
            }
        }
        None => Some(crate::tracker_commit_lock(dir)),
    }
}

/// Same publication lock as a background push. Held for the whole
/// publish, so two callers cannot push one repository at the same time.
/// The guard does not time out and push beside the other holder.
fn acquire_publication_lock(dir: &Path) -> Result<crate::PublicationGuard, String> {
    if push_spent() {
        let err = deadline_line(&["push"], Duration::ZERO);
        return Err(with_cleanup_if_unlocked(dir, err));
    }
    match crate::hold_publication_by(dir, crate::publication_lock_deadline()) {
        Ok(guard) => Ok(guard),
        Err(err) if err.kind() == std::io::ErrorKind::TimedOut => Err(with_cleanup_if_unlocked(
            dir,
            deadline_line(&["push"], Duration::ZERO),
        )),
        Err(err) => Err(format!("publication lock: {err}")),
    }
}

/// Commit `dir`'s branch and the headings already on the remote.
///
/// Merge attributes are written and, when `dir` is already a checkout,
/// committed before the push. A branch with no upstream is pushed with
/// `-u origin <branch>`. A non-fast-forward fetch is rebased with
/// `--autostash`. Edits outside the tracker are put back into the work
/// tree; a stash that still holds them is an error. A rebase that stops
/// is aborted and merged. Org conflicts take the per-issue field merge.
/// This machine's atom logs are re-exported. Duplicate `:ID:` headings
/// are folded afterwards.
///
/// # Errors
///
/// The push still failed after a few attempts, or a conflict was not an
/// org file or this machine's atoms log.
pub(crate) fn push_checkout(start: &Path) -> Result<(), String> {
    let owned = repo_root(start);
    let dir = owned.as_path();
    let _publication = acquire_publication_lock(dir)?;
    if let Err(e) = prepare_for_push(dir) {
        if crate::call_deadline::stalled(&e) {
            return Err(with_cleanup_if_unlocked(dir, e));
        }
        return Err(e);
    }
    if let Err(e) = prepare_destinations(dir) {
        if crate::call_deadline::stalled(&e) {
            return Err(with_cleanup_if_unlocked(dir, e));
        }
        return Err(e);
    }
    let mut last = String::from("push refused");
    for _ in 0..ATTEMPTS {
        if push_spent() {
            let err = deadline_line(&["push"], Duration::ZERO);
            return Err(with_cleanup_if_unlocked(dir, err));
        }
        let out = push_once(dir);
        if out.status.success() {
            return push_mirrors(dir);
        }
        let said = output_text(&out);
        last = first_line(&said);
        if crate::call_deadline::stalled(&last) {
            return Err(with_cleanup_if_unlocked(dir, last));
        }
        if unreached(out.status, &said) {
            return Err(format!("{NOT_REACHED}{last}"));
        }
        if !rejected(&said) {
            return Err(last);
        }
        if let Err(e) = integrate(dir) {
            if crate::call_deadline::stalled(&e) {
                return Err(with_cleanup_if_unlocked(dir, e));
            }
            return Err(e);
        }
    }
    Err(format!(
        "{last}; still not a fast-forward after {ATTEMPTS} attempts"
    ))
}

/// Fetch, rebase with the org field merge, and push. Never force.
///
/// A failure leaves the local commits where they are. The next call tries
/// again. `ATTEMPTS` bounds the retries.
///
/// # Errors
///
/// The remote still does not have the commits, or an issue file could not
/// be merged.
pub(crate) fn publish(start: &Path) -> Result<(), String> {
    let owned = repo_root(start);
    let dir = owned.as_path();
    let _publication = acquire_publication_lock(dir)?;
    if let Err(e) = prepare_for_push(dir) {
        if crate::call_deadline::stalled(&e) {
            return Err(with_cleanup_if_unlocked(dir, e));
        }
        return Err(e);
    }
    let mut last = String::from("push refused");
    for attempt in 0..ATTEMPTS {
        if push_spent() {
            let err = deadline_line(&["push"], Duration::ZERO);
            return Err(with_cleanup_if_unlocked(dir, err));
        }
        if attempt > 0
            && !sleep_bounded(Duration::from_millis(
                200 * u64::try_from(attempt).unwrap_or(1),
            ))
        {
            let err = deadline_line(&["push"], Duration::ZERO);
            return Err(with_cleanup_if_unlocked(dir, err));
        }
        if let Err(e) = integrate(dir) {
            last = e;
            if crate::call_deadline::stalled(&last) {
                return Err(with_cleanup_if_unlocked(dir, last));
            }
            if not_reached(&last).is_some() {
                return Err(last);
            }
            if last.starts_with("fetch failed") {
                continue;
            }
            let Some(_held) = (if push_until().is_some() {
                crate::tracker_commit_lock_by(dir, Instant::now() + ABORT_ALLOWANCE)
            } else {
                Some(crate::tracker_commit_lock(dir))
            }) else {
                return Err(last);
            };
            return Err(with_cleanup(dir, last));
        }
        let out = push_once(dir);
        if out.status.success() {
            return push_mirrors(dir);
        }
        let said = output_text(&out);
        last = first_line(&said);
        if crate::call_deadline::stalled(&last) {
            return Err(with_cleanup_if_unlocked(dir, last));
        }
        if unreached(out.status, &said) {
            return Err(format!("{NOT_REACHED}{last}"));
        }
        if rejected(&said) {
            continue;
        }
    }
    Err(format!(
        "{last}; still not pushed after {ATTEMPTS} attempts"
    ))
}

/// Publish `HEAD` to one named remote branch with an explicit refspec.
///
/// The caller has already established that this is the permitted
/// destination. Unlike [`publish`], this does not consult implicit push
/// configuration or update mirrors.
///
/// When [`PushDeadline`] is armed, the fetch, the rebase, the push, and
/// the commit lock stop at that instant. A rebase or a merge still in
/// progress is aborted under [`ABORT_ALLOWANCE`].
pub(crate) fn publish_explicit(start: &Path, remote: &str, branch: &str) -> Result<(), String> {
    let owned = repo_root(start);
    let dir = owned.as_path();
    let _publication = acquire_publication_lock(dir)?;
    if let Err(e) = prepare_for_push(dir) {
        if crate::call_deadline::stalled(&e) {
            return Err(with_cleanup_if_unlocked(dir, e));
        }
        return Err(e);
    }
    let onto = format!("{remote}/{branch}");
    let spec = format!("HEAD:refs/heads/{branch}");
    let mut last = String::from("push refused");
    for attempt in 0..ATTEMPTS {
        if push_spent() {
            let err = deadline_line(&["push"], Duration::ZERO);
            return Err(with_cleanup_if_unlocked(dir, err));
        }
        if attempt > 0
            && !sleep_bounded(Duration::from_millis(
                200 * u64::try_from(attempt).unwrap_or(1),
            ))
        {
            let err = deadline_line(&["push"], Duration::ZERO);
            return Err(with_cleanup_if_unlocked(dir, err));
        }
        if let Err(e) = integrate_from(dir, remote, &onto) {
            last = e;
            if crate::call_deadline::stalled(&last) {
                return Err(with_cleanup_if_unlocked(dir, last));
            }
            if not_reached(&last).is_some() {
                return Err(last);
            }
            if last.starts_with("fetch failed") {
                continue;
            }
            if push_until().is_some() {
                let Some(_held) =
                    crate::tracker_commit_lock_by(dir, Instant::now() + ABORT_ALLOWANCE)
                else {
                    return Err(last);
                };
                return Err(with_cleanup(dir, last));
            }
            let Some(_held) = crate::tracker_commit_lock_by(
                dir,
                std::time::Instant::now() + crate::tracker_lock_wait(),
            ) else {
                return Err(last);
            };
            return Err(with_cleanup(dir, last));
        }
        let out = git_push(dir, &["push", "-q", remote, &spec]);
        if out.status.success() {
            return Ok(());
        }
        let said = output_text(&out);
        last = first_line(&said);
        if crate::call_deadline::stalled(&last) {
            return Err(with_cleanup_if_unlocked(dir, last));
        }
        if unreached(out.status, &said) {
            return Err(format!("{NOT_REACHED}{last}"));
        }
        if !rejected(&said) {
            break;
        }
    }
    Err(format!(
        "{last}; still not pushed after {ATTEMPTS} attempts"
    ))
}

/// Merge setup for a push. A deferred attributes commit is not a failed
/// push: the file stays on disk and the next write commits it. Commits
/// already made are still sent. Other setup errors stop the push.
fn prepare_for_push(dir: &Path) -> Result<(), String> {
    match prepare_tracker(dir, false, true) {
        Ok(()) => {
            land_deferred(dir);
            Ok(())
        }
        Err(e) if crate::commit_was_deferred(&e) => Ok(()),
        Err(e) => Err(e),
    }
}

/// Commit paths an earlier tracker write left on disk, and the notes the
/// batch window holds. Nothing to do when none are waiting. The caller
/// does not already hold the tracker lock.
pub(crate) fn land_deferred(dir: &Path) {
    crate::land_deferred_writes(
        dir,
        "chore(tracker): commit writes deferred while git held the index",
    );
}

/// `git push` while this process holds the tracker lock. A hook that runs
/// git add then keeps other ljos writers on that lock instead of `index.lock`.
fn git_push(dir: &Path, args: &[&str]) -> Output {
    let Some(_held) = held_lock(dir) else {
        return spent_output(args, Duration::ZERO);
    };
    git(dir, args)
}

/// Arguments for one explicit push. No `--force`: a rejected update is
/// rebased and tried again by the caller.
pub(crate) fn push_args_explicit(remote: &str, branch: &str) -> Vec<String> {
    vec![
        "push".to_string(),
        "-q".to_string(),
        remote.to_string(),
        format!("HEAD:refs/heads/{branch}"),
    ]
}

/// Whether git refused the update because the remote moved.
#[must_use]
pub(crate) fn rejected(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("non-fast-forward")
        || lower.contains("failed to push some refs")
        || lower.contains("updates were rejected")
        || lower.contains("fetch first")
        || lower.contains("tip of your current branch is behind")
}

/// Whether a git fetch or push died before it reached the remote. Both the
/// status and what git said must show it.
pub(crate) fn unreached(status: ExitStatus, said: &str) -> bool {
    let lower = said.to_ascii_lowercase();
    status.code() == Some(GIT_DIED) && UNREACHED_SIGNS.iter().any(|s| lower.contains(s))
}

/// What git said when a fetch or push error says the remote was not
/// reached. `None` for any other error.
pub(crate) fn not_reached(err: &str) -> Option<&str> {
    err.strip_prefix(NOT_REACHED)
}

/// The clause a tracker write prints when its push did not reach the
/// remote. The commit stays in the local tracker until a sync reaches it.
pub(crate) fn not_reached_clause(why: &str) -> String {
    format!("the remote was not reached ({why}), so the next sync pushes it")
}

/// Union of two issue org files. Headings are keyed by `:ID:`. The same id
/// is one heading whose properties and body keep every line either side
/// had. A heading with no id stays if its text is not already there.
#[must_use]
pub(crate) fn union_org(ours: &str, theirs: &str) -> String {
    let (pre_ours, ours_heads) = parse_org(ours);
    let (pre_theirs, theirs_heads) = parse_org(theirs);
    let mut preamble = if pre_ours == pre_theirs {
        pre_ours
    } else {
        union_lines(&pre_ours, &pre_theirs)
    };
    if !preamble.is_empty() && !preamble.ends_with('\n') {
        preamble.push('\n');
    }
    let mut seen_ids = BTreeSet::new();
    let mut seen_anon = BTreeSet::new();
    let mut headings = Vec::new();
    for heading in ours_heads.iter().chain(theirs_heads.iter()) {
        if let Some(id) = heading_id(&heading.raw) {
            if !seen_ids.insert(id.clone()) {
                if let Some(pos) = headings
                    .iter()
                    .position(|have: &String| heading_id(have).as_deref() == Some(id.as_str()))
                {
                    headings[pos] = union_heading(&headings[pos], &heading.raw);
                }
                continue;
            }
        } else if !seen_anon.insert(heading.raw.trim().to_string()) {
            continue;
        }
        headings.push(heading.raw.clone());
    }
    let mut out = preamble;
    for heading in headings {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(heading.trim_end());
        out.push('\n');
    }
    out
}

struct OrgHeading {
    raw: String,
}

fn parse_org(text: &str) -> (String, Vec<OrgHeading>) {
    let mut preamble = String::new();
    let mut headings = Vec::new();
    let mut current: Option<String> = None;
    for line in text.split_inclusive('\n') {
        let bare = line.trim_end_matches(['\n', '\r']);
        if is_top_heading(bare) {
            if let Some(raw) = current.take() {
                headings.push(OrgHeading { raw });
            }
            current = Some(String::new());
        }
        if let Some(raw) = current.as_mut() {
            raw.push_str(line);
        } else {
            preamble.push_str(line);
        }
    }
    if let Some(raw) = current {
        headings.push(OrgHeading { raw });
    }
    (preamble, headings)
}

fn is_top_heading(line: &str) -> bool {
    line.starts_with("* ") && !line.starts_with("**")
}

fn heading_id(text: &str) -> Option<String> {
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix(":ID:") {
            let id = rest.trim();
            if !id.is_empty() {
                return Some(id.to_string());
            }
        }
    }
    None
}

fn union_lines(ours: &str, theirs: &str) -> String {
    let mut out = ours.to_string();
    for line in theirs.lines() {
        if line.is_empty() {
            continue;
        }
        if !ours.lines().any(|have| have == line) {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

fn union_heading(ours: &str, theirs: &str) -> String {
    if ours.trim() == theirs.trim() {
        return ours.trim_end().to_string() + "\n";
    }
    let (headline, mut props, mut body) = split_heading(ours);
    let (_, props_b, body_b) = split_heading(theirs);
    for (key, value) in props_b {
        if !props
            .iter()
            .any(|(have_key, have_value)| have_key == &key && have_value == &value)
        {
            props.push((key, value));
        }
    }
    for line in body_b {
        if !body.iter().any(|have| have == &line) {
            body.push(line);
        }
    }
    let mut out = headline;
    out.push('\n');
    if !props.is_empty() {
        out.push_str(":PROPERTIES:\n");
        for (key, value) in props {
            out.push(':');
            out.push_str(&key);
            out.push_str(": ");
            out.push_str(&value);
            out.push('\n');
        }
        out.push_str(":END:\n");
    }
    for line in body {
        out.push_str(&line);
        out.push('\n');
    }
    out
}

fn split_heading(text: &str) -> (String, Vec<(String, String)>, Vec<String>) {
    let mut lines = text.lines();
    let headline = lines.next().unwrap_or("").trim_end().to_string();
    let mut props = Vec::new();
    let mut body = Vec::new();
    let mut in_props = false;
    for line in lines {
        let trimmed = line.trim();
        if !in_props && trimmed == ":PROPERTIES:" {
            in_props = true;
            continue;
        }
        if in_props && trimmed == ":END:" {
            in_props = false;
            continue;
        }
        if in_props {
            if let Some(rest) = trimmed.strip_prefix(':') {
                if let Some((key, value)) = rest.split_once(':') {
                    let key = key.trim();
                    if !key.is_empty() {
                        props.push((key.to_string(), value.trim().to_string()));
                    }
                    continue;
                }
            }
        }
        body.push(line.trim_end().to_string());
    }
    (headline, props, body)
}

fn push_once(dir: &Path) -> Output {
    // Never `--force`. A rejected update is rebased and tried again.
    // The push holds the tracker lock for the whole command, hook included,
    // so a seat's next commit waits instead of meeting the hook on index.lock.
    if upstream_set(dir) {
        git_push(dir, &["push", "-q"])
    } else if let Some(branch) = branch_name(dir) {
        git_push(dir, &["push", "-q", "-u", "origin", &branch])
    } else {
        git_push(dir, &["push", "-q"])
    }
}

fn push_mirrors(dir: &Path) -> Result<(), String> {
    let Some(up) = crate::tracker_upstream(dir) else {
        return Ok(());
    };
    let mirrors = crate::tracker_mirrors(dir, &up).unwrap_or_default();
    for (remote, branch) in mirrors {
        let spec = format!("HEAD:refs/heads/{branch}");
        let out = git_push(dir, &["push", "-q", &remote, &spec]);
        if !out.status.success() {
            return Err(format!(
                "mirror {remote} refused: {}",
                first_line(&output_text(&out))
            ));
        }
    }
    Ok(())
}

fn integrate(dir: &Path) -> Result<(), String> {
    let onto = rebase_target(dir);
    let remote = onto.split_once('/').map_or("origin", |(remote, _)| remote);
    integrate_from(dir, remote, &onto)
}

/// A single destination can reject an optimistic push without moving
/// any other ref. With several destinations one may accept the first
/// push before another refuses it. Read those tips before the first try.
fn prepare_destinations(dir: &Path) -> Result<(), String> {
    let onto = rebase_target(dir);
    let remote = onto.split_once('/').map_or("origin", |(remote, _)| remote);
    let extra = push_urls::extra(dir, remote)?;
    if extra.is_empty() {
        return Ok(());
    }
    integrate_targets(dir, remote, &onto, &extra)
}

fn integrate_from(dir: &Path, remote: &str, onto: &str) -> Result<(), String> {
    let extra = push_urls::extra(dir, remote)?;
    integrate_targets(dir, remote, onto, &extra)
}

fn integrate_targets(dir: &Path, remote: &str, onto: &str, extra: &[String]) -> Result<(), String> {
    if push_spent() {
        let err = deadline_line(&["fetch"], Duration::ZERO);
        return Err(with_cleanup_if_unlocked(dir, err));
    }
    let fetched = git(dir, &["fetch", "-q", remote]);
    // The replay rewrites the index and the working tree, so it waits for
    // a seat's commit in flight and no commit starts until it is done. The
    // fetch, which may wait on the network, is outside. The lock wait stops
    // at the push deadline when one is armed.
    if output_stalled(&fetched) {
        let err = first_line(&output_text(&fetched));
        return Err(with_cleanup_if_unlocked(dir, err));
    }
    let tips = if fetched.status.success() && !extra.is_empty() {
        let branch = onto
            .strip_prefix(remote)
            .and_then(|name| name.strip_prefix('/'))
            .ok_or("the tracker push branch is missing")?;
        push_urls::tips(dir, extra, branch)?
    } else {
        Vec::new()
    };
    let Some(_held) = held_lock(dir) else {
        return Err(deadline_line(&["push"], Duration::ZERO));
    };
    if !fetched.status.success() {
        let said = output_text(&fetched);
        let why = first_line(&said);
        if crate::call_deadline::stalled(&why) {
            return Err(with_cleanup(dir, why));
        }
        let left = abort_rebase(dir)
            .err()
            .map(|why| format!("; git rebase --abort failed: {why}"))
            .unwrap_or_default();
        if unreached(fetched.status, &said) {
            return Err(format!("{NOT_REACHED}{why}{left}"));
        }
        return Err(format!("fetch failed: {why}{left}"));
    }
    // Replaying a commit already on a second destination can make that
    // destination reject the new history. Keep every published parent.
    let integrate = || -> Result<(), String> {
        for target in std::iter::once(onto).chain(tips.iter().map(String::as_str)) {
            let _issues = lock_issue_files(dir, target)?;
            if tips.is_empty() {
                rebase_onto(dir, target)?;
            } else if !git(dir, &["merge-base", "--is-ancestor", target, "HEAD"])
                .status
                .success()
            {
                merge_onto(dir, target)?;
            }
            fold_orgs(dir)?;
            refuse_markers(dir)?;
        }
        Ok(())
    };
    match integrate() {
        Err(e) if crate::call_deadline::stalled(&e) => Err(with_cleanup(dir, e)),
        other => other,
    }
}

fn rebase_target(dir: &Path) -> String {
    if let Some(up) = crate::tracker_upstream(dir) {
        if up != "origin/HEAD" && up.contains('/') {
            return up;
        }
    }
    match branch_name(dir) {
        Some(branch) => format!("origin/{branch}"),
        None => "origin/HEAD".to_string(),
    }
}

/// One `git stash create` of the work tree before a replay, the dirty
/// paths in it that are not tracker files, and `refs/stash` as it was
/// then. `None` from [`vault_snap`] when nothing outside the tracker is
/// dirty. A failed inspection is an error, not `None`.
struct VaultSnap {
    commit: String,
    paths: Vec<String>,
    stash_before: Option<String>,
}

/// What the work tree should hold for the vault paths after the replay.
enum VaultPlan {
    /// The work tree already has those edits, including a clean merge
    /// when the replay also changed the file.
    Matches,
    /// Put `sets` back from `tree` and verify `paths`. Tracker paths are not included.
    Restore {
        tree: String,
        paths: Vec<String>,
        sets: RestoreSets,
    },
    /// The edits and the replay do not merge. Leave the stash in place.
    Conflicted,
}

enum VaultRecovery {
    /// Work tree is missing pre-rebase edits (restore failed or conflicted).
    Unapplied,
    /// Applying edits left unmerged conflict markers in the work tree.
    Unmerged,
    /// Work tree already has newer live edits differing from `HEAD` and the snapshot.
    LiveEdits(Vec<String>),
}

enum VaultOutcome {
    Ok,
    Err(String),
    Unmerged,
    Save {
        why: String,
        recovery: VaultRecovery,
    },
}

/// How many paths one git command is given. A vault can name hundreds of
/// files; one argv that large fails with `E2BIG` on a small `ARG_MAX`.
const VAULT_PATH_CHUNK: usize = 200;

struct RestoreSets {
    /// In `tree`, missing from the index. Stage them so `git diff` sees them.
    stage: Vec<String>,
    /// Tracked, and the work tree still differs from `tree`.
    worktree: Vec<String>,
}

impl RestoreSets {
    fn is_empty(&self) -> bool {
        self.stage.is_empty() && self.worktree.is_empty()
    }
}

fn nul_paths(text: &str) -> Vec<String> {
    text.split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_string)
        .collect()
}

/// Whether `rel` exists in `dir` as any filesystem entry, including a
/// dangling symlink. Fails closed (`true`) on unreadable metadata so a
/// live file is never deleted or overwritten.
fn path_present_on_disk(dir: &Path, rel: &str) -> bool {
    !matches!(
        std::fs::symlink_metadata(dir.join(rel)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound
    )
}

fn changed_paths(dir: &Path) -> Result<Vec<String>, String> {
    let out = git(
        dir,
        &[
            "diff",
            "--name-only",
            "-z",
            "--ignore-submodules=dirty",
            "HEAD",
        ],
    );
    if output_stalled(&out) || !out.status.success() {
        return Err(first_line(&output_text(&out)));
    }
    Ok(nul_paths(&String::from_utf8_lossy(&out.stdout)))
}

/// Inspect staged non-tracker paths against `HEAD`.
///
/// Returns an error naming every non-tracker path whose staged index
/// state differs from the working tree (mixed `MM`/`AM`/`AD`/`MD`,
/// staged-only edits where the work tree matches `HEAD`, or
/// `git rm --cached` where the file is still on disk). Refusing before
/// `git rebase --autostash` leaves both index and work tree untouched.
fn checked_staged_paths(dir: &Path) -> Result<Vec<String>, String> {
    let cached_out = git(
        dir,
        &[
            "-c",
            "diff.renames=false",
            "diff",
            "--cached",
            "--name-status",
            "--no-renames",
            "-z",
            "--ignore-submodules=dirty",
            "HEAD",
        ],
    );
    if output_stalled(&cached_out) || !cached_out.status.success() {
        return Err(first_line(&output_text(&cached_out)));
    }
    let cached_raw = String::from_utf8_lossy(&cached_out.stdout);
    let mut tokens = cached_raw.split('\0').filter(|part| !part.is_empty());
    let mut cached: Vec<(&str, String)> = Vec::new();
    loop {
        let Some(status) = tokens.next() else {
            break;
        };
        if status.starts_with('R') || status.starts_with('C') {
            let Some(old_path) = tokens.next() else {
                break;
            };
            let Some(new_path) = tokens.next() else {
                break;
            };
            if status.starts_with('R') && !crate::tracker_sync::is_tracker_managed_path(old_path) {
                cached.push(("D", old_path.to_string()));
            }
            if !crate::tracker_sync::is_tracker_managed_path(new_path) {
                cached.push(("A", new_path.to_string()));
            }
        } else {
            let Some(path) = tokens.next() else {
                break;
            };
            if !crate::tracker_sync::is_tracker_managed_path(path) {
                cached.push((status, path.to_string()));
            }
        }
    }
    if cached.is_empty() {
        return Ok(Vec::new());
    }
    let wt_out = git(
        dir,
        &["diff", "--name-only", "-z", "--ignore-submodules=dirty"],
    );
    if output_stalled(&wt_out) || !wt_out.status.success() {
        return Err(first_line(&output_text(&wt_out)));
    }
    let wt_dirty: BTreeSet<String> = nul_paths(&String::from_utf8_lossy(&wt_out.stdout))
        .into_iter()
        .collect();
    let mut diverged = Vec::new();
    let mut staged_paths = Vec::new();
    for (status, path) in cached {
        let differs = wt_dirty.contains(&path)
            || (status == "D" && path_present_on_disk(dir, &path))
            || status == "U";
        if differs {
            if !diverged.iter().any(|have| have == &path) {
                diverged.push(path);
            }
        } else if !staged_paths.iter().any(|have| have == &path) {
            staged_paths.push(path);
        }
    }
    if !diverged.is_empty() {
        return Err(format!(
            "refusing to rebase with staged non-tracker changes that differ from the work tree ({}). \
             Commit, stash, or unstage those paths first (local tracker commits stay in {})",
            diverged.join(", "),
            dir.display()
        ));
    }
    Ok(staged_paths)
}

fn vault_snap(dir: &Path) -> Result<Option<VaultSnap>, String> {
    let staged = checked_staged_paths(dir)?;
    let mut paths: Vec<String> = changed_paths(dir)?
        .into_iter()
        .filter(|path| !crate::tracker_sync::is_tracker_managed_path(path))
        .collect();
    for path in staged {
        if !paths.iter().any(|have| have == &path) {
            paths.push(path);
        }
    }
    if paths.is_empty() {
        return Ok(None);
    }
    let stash_before = rev_hash(dir, "refs/stash");
    let out = git(dir, &["stash", "create"]);
    if output_stalled(&out) || !out.status.success() {
        return Err(stash_create_failed(dir, &out));
    }
    let commit = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if commit.is_empty() {
        return Err("git stash create wrote no commit for edits outside the tracker".to_string());
    }
    Ok(Some(VaultSnap {
        commit,
        paths,
        stash_before,
    }))
}

/// Git 2.43 `stash create` exits 1 and prints nothing when it cannot
/// refresh the index, as it does while `index.lock` exists.
fn stash_create_failed(dir: &Path, out: &Output) -> String {
    let said = output_text(out);
    if !said.trim().is_empty() {
        return first_line(&said);
    }
    let lock = git(dir, &["rev-parse", "--git-path", "index.lock"]);
    let lock = String::from_utf8_lossy(&lock.stdout).trim().to_string();
    if lock.is_empty() {
        return "git stash create failed and said nothing".to_string();
    }
    let lock = dir.join(lock);
    if lock.exists() {
        return format!(
            "git stash create failed while {} exists. \
             Another git process may be running; remove that file once none is",
            lock.display()
        );
    }
    "git stash create failed and said nothing".to_string()
}

/// `git diff` on this git has no `--pathspec-from-file`. One
/// `--literal-pathspecs` command compares every path, so a name that
/// contains `[...]`, `*`, or a leading `:` is that file and not a glob.
fn git_literal(dir: &Path, args: &[&str], paths: &[String]) -> Output {
    let mut cmd = Vec::with_capacity(args.len() + paths.len() + 2);
    cmd.push("--literal-pathspecs");
    cmd.extend_from_slice(args);
    if !paths.is_empty() {
        cmd.push("--");
        for path in paths {
            cmd.push(path.as_str());
        }
    }
    git(dir, &cmd)
}

fn nul_stdout(out: &Output) -> Result<Vec<String>, String> {
    if output_stalled(out) || !out.status.success() {
        return Err(first_line(&output_text(out)));
    }
    Ok(nul_paths(&String::from_utf8_lossy(&out.stdout)))
}

fn literal_names(dir: &Path, args: &[&str], paths: &[String]) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    if paths.is_empty() {
        names.extend(nul_stdout(&git_literal(dir, args, &[]))?);
        return Ok(names);
    }
    for chunk in paths.chunks(VAULT_PATH_CHUNK) {
        names.extend(nul_stdout(&git_literal(dir, args, chunk))?);
    }
    Ok(names)
}

fn listed_set(dir: &Path, args: &[&str], paths: &[String]) -> Result<BTreeSet<String>, String> {
    Ok(literal_names(dir, args, paths)?.into_iter().collect())
}

/// Paths whose work tree does not yet hold `tree`. A path absent from both
/// `tree` and the index is already gone and is not listed: `git restore`
/// rejects it. Every indexed path is compared with `git diff`, which omits
/// a file already deleted on disk. `git restore --worktree` then removes a
/// tracked file the tree lacks without staging that deletion.
fn restore_sets(dir: &Path, tree: &str, paths: &[String]) -> Result<RestoreSets, String> {
    if paths.is_empty() {
        return Ok(RestoreSets {
            stage: Vec::new(),
            worktree: Vec::new(),
        });
    }
    let in_tree = listed_set(dir, &["ls-tree", "-z", "--name-only", tree], paths)?;
    let in_index = listed_set(dir, &["ls-files", "-z"], paths)?;
    let mut stage = Vec::new();
    let mut present = Vec::new();
    for path in paths {
        if in_index.contains(path) {
            present.push(path.clone());
        } else if in_tree.contains(path) {
            stage.push(path.clone());
        }
    }
    let worktree = if present.is_empty() {
        Vec::new()
    } else {
        literal_names(
            dir,
            &[
                "diff",
                "--name-only",
                "-z",
                "--ignore-submodules=dirty",
                tree,
            ],
            &present,
        )?
    };
    Ok(RestoreSets { stage, worktree })
}

fn worktree_matches(dir: &Path, tree: &str, paths: &[String]) -> Result<bool, String> {
    Ok(restore_sets(dir, tree, paths)?.is_empty())
}

/// Paths in `sets` whose work tree or index already differs from `HEAD`.
///
/// Every path in `sets` already differs from the merged snapshot `tree`
/// (or is missing from the index while present in `tree`). If it also
/// differs from `HEAD`, restoring from `tree` would clobber a newer edit
/// saved concurrently after `vault_snap`.
fn live_worktree_edits(dir: &Path, sets: &RestoreSets) -> Result<Vec<String>, String> {
    let mut all = Vec::with_capacity(sets.stage.len() + sets.worktree.len());
    all.extend(sets.stage.iter().cloned());
    all.extend(sets.worktree.iter().cloned());
    if all.is_empty() {
        return Ok(Vec::new());
    }
    let mut dirty = listed_set(
        dir,
        &[
            "diff",
            "--name-only",
            "-z",
            "--ignore-submodules=dirty",
            "HEAD",
        ],
        &all,
    )?;
    let cached = listed_set(
        dir,
        &[
            "diff",
            "--cached",
            "--name-only",
            "-z",
            "--ignore-submodules=dirty",
            "HEAD",
        ],
        &all,
    )?;
    dirty.extend(cached);
    // A path in `sets.stage` is absent from the index. If it is also
    // absent from `HEAD`, `git diff HEAD` omits an untracked file on disk;
    // check the filesystem directly so a concurrent file is never clobbered.
    for path in &sets.stage {
        if path_present_on_disk(dir, path) {
            dirty.insert(path.clone());
        }
    }
    let mut out = Vec::new();
    for path in &all {
        if dirty.contains(path) && !out.iter().any(|have| have == path) {
            out.push(path.clone());
        }
    }
    Ok(out)
}

fn merge_tree(
    dir: &Path,
    base: &str,
    head: &str,
    snap: &str,
) -> Result<(String, Vec<String>, bool), String> {
    let out = git(
        dir,
        &[
            "merge-tree",
            "--write-tree",
            "-z",
            "--no-messages",
            "--merge-base",
            base,
            head,
            snap,
        ],
    );
    if output_stalled(&out) {
        return Err(first_line(&output_text(&out)));
    }
    let code = out.status.code();
    if code != Some(0) && code != Some(1) {
        return Err(first_line(&output_text(&out)));
    }
    let fallback = first_line(&output_text(&out));
    let raw = out.stdout;
    let mut parts = raw.split(|byte| *byte == 0).filter(|part| !part.is_empty());
    let Some(oid) = parts.next() else {
        return Err(fallback);
    };
    let oid = String::from_utf8_lossy(oid).trim().to_string();
    if oid.len() < 7 || !oid.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(fallback);
    }
    let mut conflicted = Vec::new();
    for part in parts {
        let text = String::from_utf8_lossy(part);
        let Some((meta, path)) = text.split_once('\t') else {
            continue;
        };
        if path.is_empty() {
            continue;
        }
        let stage = meta.split_whitespace().last().unwrap_or("");
        if matches!(stage, "1" | "2" | "3") && !conflicted.iter().any(|have| have == path) {
            conflicted.push(path.to_string());
        }
    }
    Ok((oid, conflicted, code == Some(1)))
}

/// The work tree matches `snap` when a path the replay did not change
/// still equals the pre-replay edit, and a path the replay also changed
/// equals the clean 3-way merge of that edit with `HEAD`.
fn vault_plan(dir: &Path, snap: &VaultSnap) -> Result<VaultPlan, String> {
    let base = format!("{}^1", snap.commit);
    if rev_hash(dir, &base).is_none() {
        return Err(format!(
            "git stash create {} has no parent to merge with the replay",
            snap.commit
        ));
    }
    let (tree, conflicted, merge_conflict) = merge_tree(dir, &base, "HEAD", &snap.commit)?;
    if (merge_conflict && conflicted.is_empty())
        || conflicted
            .iter()
            .any(|path| !crate::tracker_sync::is_tracker_managed_path(path))
    {
        return Ok(VaultPlan::Conflicted);
    }
    let mut check = snap.paths.clone();
    for path in literal_names(
        dir,
        &[
            "diff",
            "--name-only",
            "-z",
            "--ignore-submodules=dirty",
            "HEAD",
            &tree,
        ],
        &[],
    )? {
        if !crate::tracker_sync::is_tracker_managed_path(&path)
            && !check.iter().any(|have| have == &path)
        {
            check.push(path);
        }
    }
    let sets = restore_sets(dir, &tree, &check)?;
    if sets.is_empty() {
        return Ok(VaultPlan::Matches);
    }
    Ok(VaultPlan::Restore {
        tree,
        paths: check,
        sets,
    })
}

fn rev_hash(dir: &Path, rev: &str) -> Option<String> {
    let out = git(dir, &["rev-parse", "--verify", "--quiet", rev]);
    if !out.status.success() {
        return None;
    }
    let hash = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!hash.is_empty()).then_some(hash)
}

fn stash_lists(dir: &Path, commit: &str) -> bool {
    let Some(want) = rev_hash(dir, commit) else {
        return false;
    };
    let out = git(dir, &["stash", "list", "--format=%H"]);
    if !out.status.success() {
        return false;
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .any(|line| line.trim() == want)
}

/// Put `commit` on the stash list when it is not already there, so a
/// failed apply is not only a dangling object.
fn keep_vault_stash(dir: &Path, commit: &str) -> bool {
    if stash_lists(dir, commit) {
        return true;
    }
    git(
        dir,
        &["stash", "store", "-q", "-m", "ljos: vault edits", commit],
    )
    .status
    .success()
}

/// A stall line would make a later push report a clean checkout while the
/// edits are still only in the stash.
fn unstall(text: &str) -> String {
    text.replace("did not answer in ", "stopped before answering in ")
}

fn is_autostash_subject(text: &str) -> bool {
    text.lines().any(|line| {
        let lower = line.trim().to_ascii_lowercase();
        lower == "autostash" || lower.ends_with(": autostash")
    })
}

fn autostash_tip(dir: &Path, before: Option<&str>) -> Option<String> {
    let now = rev_hash(dir, "refs/stash")?;
    if before == Some(now.as_str()) {
        return None;
    }
    let reflog = git(
        dir,
        &["log", "-1", "--walk-reflogs", "--format=%gs", "refs/stash"],
    );
    let commit = git(dir, &["log", "-1", "--format=%s", "refs/stash"]);
    if !reflog.status.success() || !commit.status.success() {
        return None;
    }
    let reflog_text = String::from_utf8_lossy(&reflog.stdout);
    let commit_text = String::from_utf8_lossy(&commit.stdout);
    (is_autostash_subject(&reflog_text) || is_autostash_subject(&commit_text)).then_some(now)
}

/// Whether the current index already holds any staged delta (`S^2` vs `S^1`)
/// recorded in `tip`. Never drop an autostash whose `S^2` carried staged
/// changes unless the index matches the merged `S^2`.
fn index_matches_stash(dir: &Path, parent: &str, tip: &str) -> bool {
    let index_parent = format!("{tip}^2");
    let Some(parent_tree) = rev_hash(dir, &format!("{parent}^{{tree}}")) else {
        return false;
    };
    let Some(index_tree_orig) = rev_hash(dir, &format!("{index_parent}^{{tree}}")) else {
        return false;
    };
    if parent_tree == index_tree_orig {
        return true;
    }
    let Ok((merged_index_tree, conflicted, merge_conflict)) =
        merge_tree(dir, parent, "HEAD", &index_parent)
    else {
        return false;
    };
    if merge_conflict || !conflicted.is_empty() {
        return false;
    }
    let Ok(mut staged_paths) = literal_names(
        dir,
        &[
            "diff",
            "--name-only",
            "-z",
            "--ignore-submodules=dirty",
            parent,
            &index_parent,
        ],
        &[],
    ) else {
        return false;
    };
    let Ok(extra) = literal_names(
        dir,
        &[
            "diff",
            "--name-only",
            "-z",
            "--ignore-submodules=dirty",
            "HEAD",
            &merged_index_tree,
        ],
        &[],
    ) else {
        return false;
    };
    for path in extra {
        if !staged_paths.iter().any(|have| have == &path) {
            staged_paths.push(path);
        }
    }
    if staged_paths.is_empty() {
        return true;
    }
    literal_names(
        dir,
        &[
            "diff",
            "--cached",
            "--name-only",
            "-z",
            "--ignore-submodules=dirty",
            &merged_index_tree,
        ],
        &staged_paths,
    )
    .is_ok_and(|diff| diff.is_empty())
}

fn tip_applied(dir: &Path, tip: &str) -> bool {
    let parent = format!("{tip}^1");
    if rev_hash(dir, &parent).is_none() {
        return false;
    }
    if !index_matches_stash(dir, &parent, tip) {
        return false;
    }
    let Ok((tree, conflicted, merge_conflict)) = merge_tree(dir, &parent, "HEAD", tip) else {
        return false;
    };
    if merge_conflict || !conflicted.is_empty() {
        return false;
    }
    let Ok(mut check) = literal_names(
        dir,
        &[
            "diff",
            "--name-only",
            "-z",
            "--ignore-submodules=dirty",
            &parent,
            tip,
        ],
        &[],
    ) else {
        return false;
    };
    let Ok(extra) = literal_names(
        dir,
        &[
            "diff",
            "--name-only",
            "-z",
            "--ignore-submodules=dirty",
            "HEAD",
            &tree,
        ],
        &[],
    ) else {
        return false;
    };
    for path in extra {
        if !check.iter().any(|have| have == &path) {
            check.push(path);
        }
    }
    if check.is_empty() {
        return true;
    }
    worktree_matches(dir, &tree, &check).unwrap_or(false)
}

fn drop_autostash(dir: &Path, before: Option<&str>) {
    let Some(tip) = autostash_tip(dir, before) else {
        return;
    };
    if rev_hash(dir, "refs/stash").as_ref() != Some(&tip) {
        return;
    }
    // The autostash also holds tracker edits and staged index state. Drop
    // it only when every part is back in the work tree and index too.
    if !tip_applied(dir, &tip) {
        return;
    }
    let dropped = git(dir, &["stash", "drop", "--quiet"]);
    if !dropped.status.success() {
        say!(
            "ljos: autostash {tip} is back in the work tree, and `git stash drop` failed; \
             it is also still in `git stash list`"
        );
    }
}

fn recovery_commit(dir: &Path, snap: &VaultSnap) -> (String, bool) {
    let _window = abort_window_fresh();
    if let Some(tip) = autostash_tip(dir, snap.stash_before.as_deref()) {
        return (tip, true);
    }
    let stored = stash_lists(dir, &snap.commit) || keep_vault_stash(dir, &snap.commit);
    (snap.commit.clone(), stored)
}

fn vault_unapplied(
    dir: &Path,
    commit: Option<&str>,
    stored: bool,
    why: &str,
    recovery: &VaultRecovery,
) -> String {
    match recovery {
        VaultRecovery::Unapplied => {
            let Some(commit) = commit else {
                return format!(
                    "rebase left uncommitted edits outside the tracker unapplied ({why}) in {}. \
                     No autostash commit was found in `git stash list`.",
                    dir.display()
                );
            };
            let kept = if stored {
                format!("They are in `git stash` ({commit}) ")
            } else {
                format!(
                    "They are commit {commit}, and `git stash store` did not put that commit on the stash list "
                )
            };
            format!(
                "rebase left uncommitted edits outside the tracker unapplied ({why}). \
                 {kept}in {}. Run `git stash apply {commit}` and do not drop that stash until those files are back in the work tree.",
                dir.display()
            )
        }
        VaultRecovery::Unmerged => match commit {
            Some(commit) => {
                let kept = if stored {
                    format!("The pre-rebase backup is in `git stash` ({commit}). ")
                } else {
                    format!(
                        "The pre-rebase backup is commit {commit}, and `git stash store` did not put that commit on the stash list. "
                    )
                };
                format!(
                    "rebase left uncommitted edits outside the tracker unapplied ({why}). \
                     Conflict markers are already in the work tree in {}. \
                     {kept}Resolve the conflicts in the work tree or inspect the backup with `git stash show -p {commit}`, and do not drop that stash until those files are settled.",
                    dir.display()
                )
            }
            None => format!(
                "rebase left uncommitted edits outside the tracker unapplied ({why}). \
                 Conflict markers are already in the work tree in {}, and no autostash commit was found in `git stash list`. \
                 Resolve the conflicts in the work tree before pushing again.",
                dir.display()
            ),
        },
        VaultRecovery::LiveEdits(paths) => {
            let list = paths.join(", ");
            match commit {
                Some(commit) => {
                    let kept = if stored {
                        format!("The pre-rebase snapshot is saved in `git stash` ({commit}) ")
                    } else {
                        format!(
                            "The pre-rebase snapshot is commit {commit}, and `git stash store` did not put that commit on the stash list "
                        )
                    };
                    format!(
                        "left newer live work tree edits intact on {list} ({why}) rather than overwriting them. \
                         {kept}in {}. Inspect it with `git stash show -p {commit}` and do not drop that stash until those edits are reconciled.",
                        dir.display()
                    )
                }
                None => format!(
                    "left newer live work tree edits intact on {list} ({why}) rather than overwriting them in {}.",
                    dir.display()
                ),
            }
        }
    }
}

fn git_dir_file(dir: &Path, name: &str) -> Result<PathBuf, String> {
    let out = git(dir, &["rev-parse", "--git-path", name]);
    if output_stalled(&out) || !out.status.success() {
        return Err(first_line(&output_text(&out)));
    }
    let rel = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if rel.is_empty() {
        return Err(format!("git did not name {name}"));
    }
    let path = PathBuf::from(&rel);
    if path.is_absolute() {
        Ok(path)
    } else {
        Ok(dir.join(path))
    }
}

/// `git restore` takes `--pathspec-from-file` and `--pathspec-file-nul`.
/// The runner closes stdin, so the list is a file in the git directory
/// rather than `-`. `--literal-pathspecs` keeps `[...]` and `:` names.
fn git_pathspec(dir: &Path, args: &[&str], paths: &[String]) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    let seq = PATHSPEC_SEQ.fetch_add(1, Ordering::Relaxed);
    let name = format!("ljos-vault-pathspec-{}-{seq}", std::process::id());
    let spec = git_dir_file(dir, &name)?;
    let mut body = Vec::new();
    for path in paths {
        body.extend(path.as_bytes());
        body.push(0);
    }
    crate::write_file(&spec, &body).map_err(|err| err.to_string())?;
    let out = match spec.to_str() {
        Some(spec_arg) => {
            let from_file = format!("--pathspec-from-file={spec_arg}");
            let mut cmd = Vec::with_capacity(args.len() + 3);
            cmd.push("--literal-pathspecs");
            cmd.extend_from_slice(args);
            cmd.push(&from_file);
            cmd.push("--pathspec-file-nul");
            git(dir, &cmd)
        }
        None => {
            let _ = std::fs::remove_file(&spec);
            return Err(format!("pathspec file {} is not utf-8", spec.display()));
        }
    };
    let _ = std::fs::remove_file(&spec);
    if output_stalled(&out) || !out.status.success() {
        return Err(first_line(&output_text(&out)));
    }
    Ok(())
}

fn restore_paths(dir: &Path, tree: &str, sets: &RestoreSets) -> Result<(), String> {
    git_pathspec(
        dir,
        &["restore", "--source", tree, "--staged", "--worktree"],
        &sets.stage,
    )?;
    git_pathspec(
        dir,
        &["restore", "--source", tree, "--worktree"],
        &sets.worktree,
    )
}

fn replay_idle(dir: &Path) -> bool {
    ["rebase-merge", "rebase-apply", "MERGE_HEAD"]
        .iter()
        .all(|name| match git_dir_file(dir, name) {
            Ok(path) => !path.exists(),
            Err(err) => !crate::call_deadline::stalled(&err),
        })
}

fn saved_vault(dir: &Path, snap: &VaultSnap, why: &str, recovery: &VaultRecovery) -> String {
    let (commit, stored) = recovery_commit(dir, snap);
    unstall(&vault_unapplied(dir, Some(&commit), stored, why, recovery))
}

#[cfg(test)]
fn ensure_vault(dir: &Path, snap: Option<&VaultSnap>) -> Result<(), String> {
    let stash_before = snap.and_then(|s| s.stash_before.as_deref());
    ensure_vault_with_stash(dir, snap, stash_before)
}

fn ensure_vault_with_stash(
    dir: &Path,
    snap: Option<&VaultSnap>,
    stash_before: Option<&str>,
) -> Result<(), String> {
    // Drop the restore abort window before pinning any recovery stash, so a
    // slow restore cannot starve `git stash store`.
    let outcome = {
        let _window = abort_window_for_cleanup();
        ensure_vault_now(dir, snap)
    };
    let result = match outcome {
        VaultOutcome::Ok => Ok(()),
        VaultOutcome::Err(err) => Err(err),
        VaultOutcome::Unmerged => {
            let _window = abort_window_fresh();
            let (commit, stored) = match snap {
                Some(snap) => {
                    let (commit, stored) = recovery_commit(dir, snap);
                    (Some(commit), stored)
                }
                None => {
                    let tip = autostash_tip(dir, stash_before);
                    let stored = tip.is_some();
                    (tip, stored)
                }
            };
            Err(vault_unapplied(
                dir,
                commit.as_deref(),
                stored,
                "applying the edits left unmerged paths",
                &VaultRecovery::Unmerged,
            ))
        }
        VaultOutcome::Save { why, recovery } => {
            let Some(snap) = snap else {
                return Err(unstall(&why));
            };
            Err(saved_vault(dir, snap, &why, &recovery))
        }
    };
    result.map_err(|err| unstall(&err))
}

fn ensure_vault_now(dir: &Path, snap: Option<&VaultSnap>) -> VaultOutcome {
    // A spent push deadline makes `git rev-parse` fail closed, so this
    // check is only meaningful under the abort window `ensure_vault` opened.
    if !replay_idle(dir) {
        return VaultOutcome::Err("rebase or merge still in progress".to_string());
    }
    if has_unmerged(dir) {
        return VaultOutcome::Unmerged;
    }
    let Some(snap) = snap else {
        return VaultOutcome::Ok;
    };
    let plan = match vault_plan(dir, snap) {
        Ok(plan) => plan,
        Err(err) => {
            return VaultOutcome::Save {
                why: err,
                recovery: VaultRecovery::Unapplied,
            };
        }
    };
    match plan {
        VaultPlan::Matches => {
            drop_autostash(dir, snap.stash_before.as_deref());
            VaultOutcome::Ok
        }
        VaultPlan::Conflicted => VaultOutcome::Save {
            why: "the edits do not merge with the commits just replayed".to_string(),
            recovery: VaultRecovery::Unapplied,
        },
        VaultPlan::Restore { tree, paths, sets } => {
            let live = match live_worktree_edits(dir, &sets) {
                Ok(live) => live,
                Err(err) => {
                    return VaultOutcome::Save {
                        why: err,
                        recovery: VaultRecovery::Unapplied,
                    };
                }
            };
            if !live.is_empty() {
                return VaultOutcome::Save {
                    why: "the work tree has newer edits".to_string(),
                    recovery: VaultRecovery::LiveEdits(live),
                };
            }
            if let Err(err) = restore_paths(dir, &tree, &sets) {
                return VaultOutcome::Save {
                    why: err,
                    recovery: VaultRecovery::Unapplied,
                };
            }
            match worktree_matches(dir, &tree, &paths) {
                Ok(true) => {
                    drop_autostash(dir, snap.stash_before.as_deref());
                    VaultOutcome::Ok
                }
                Ok(false) => VaultOutcome::Save {
                    why: "the work tree still differs from the edits taken before the rebase"
                        .to_string(),
                    recovery: VaultRecovery::Unapplied,
                },
                Err(err) => VaultOutcome::Save {
                    why: err,
                    recovery: VaultRecovery::Unapplied,
                },
            }
        }
    }
}

fn rebase_onto(dir: &Path, onto: &str) -> Result<(), String> {
    // Even a no-op rebase with autostash can replace a file under an
    // open editor. Only a settled checkout with no commits to integrate
    // can omit the replay. The caller still folds and checks markers.
    if git(dir, &["merge-base", "--is-ancestor", onto, "HEAD"])
        .status
        .success()
        && replay_idle(dir)
    {
        let index = git(dir, &["ls-files", "--unmerged", "-z"]);
        if index.status.success() && index.stdout.is_empty() {
            return Ok(());
        }
    }
    let snap = vault_snap(dir)?;
    let stash_before = match &snap {
        Some(snap) => snap.stash_before.clone(),
        None => rev_hash(dir, "refs/stash"),
    };
    replay_with_vault(dir, onto, snap.as_ref(), stash_before.as_deref())
}

fn replay_idle_now(dir: &Path) -> bool {
    let _window = abort_window_for_cleanup();
    replay_idle(dir)
}

/// Replay `onto`, and when that stops, abort and merge. Vault edits are
/// checked once neither a rebase nor a merge is still in progress, so the
/// fallback cannot leave them only in `refs/stash`.
fn replay_with_vault(
    dir: &Path,
    onto: &str,
    snap: Option<&VaultSnap>,
    stash_before: Option<&str>,
) -> Result<(), String> {
    let replayed = rebase_onto_now(dir, onto);
    // The abort window is only for cleanup and the idle check after it.
    // `merge_onto` keeps the push deadline; a window held across it would
    // cut that merge down to the abort allowance.
    if let Err(err) = replayed {
        if crate::call_deadline::stalled(&err) {
            let cleaned = with_cleanup(dir, err);
            if replay_idle_now(dir) {
                ensure_vault_with_stash(dir, snap, stash_before)?;
                return Err(cleaned);
            }
            let stalled_out = unstall(&cleaned);
            if let Some(snap) = snap {
                return Err(saved_vault(
                    dir,
                    snap,
                    &stalled_out,
                    &VaultRecovery::Unapplied,
                ));
            }
            return Err(stalled_out);
        }
        let in_progress = {
            let _window = abort_window_for_cleanup();
            rebase_in_progress(dir) || merge_in_progress(dir)
        };
        if in_progress {
            let cleared = {
                let _window = abort_window_for_cleanup();
                clear_stopped(dir)
            };
            if let Err(clear_err) = cleared {
                let clear_err = unstall(&clear_err);
                if let Some(snap) = snap {
                    return Err(saved_vault(
                        dir,
                        snap,
                        &clear_err,
                        &VaultRecovery::Unapplied,
                    ));
                }
                return Err(clear_err);
            }
            if push_spent() {
                let merge_stall = deadline_line(&["merge"], Duration::ZERO);
                if replay_idle_now(dir) {
                    ensure_vault_with_stash(dir, snap, stash_before)?;
                    return Err(merge_stall);
                }
                let stalled_out = unstall(&merge_stall);
                if let Some(snap) = snap {
                    return Err(saved_vault(
                        dir,
                        snap,
                        &stalled_out,
                        &VaultRecovery::Unapplied,
                    ));
                }
                return Err(stalled_out);
            }
            if let Err(merge_err) = merge_onto(dir, onto) {
                let merge_err = if crate::call_deadline::stalled(&merge_err) {
                    with_cleanup(dir, merge_err)
                } else {
                    merge_err
                };
                if replay_idle_now(dir) {
                    ensure_vault_with_stash(dir, snap, stash_before)?;
                    return Err(merge_err);
                }
                let stalled_out = unstall(&merge_err);
                if let Some(snap) = snap {
                    return Err(saved_vault(
                        dir,
                        snap,
                        &stalled_out,
                        &VaultRecovery::Unapplied,
                    ));
                }
                return Err(stalled_out);
            }
        } else if replay_idle_now(dir) {
            let unmerged = {
                let _window = abort_window_for_cleanup();
                has_unmerged(dir)
            };
            if !unmerged {
                ensure_vault_with_stash(dir, snap, stash_before)?;
                return Err(err);
            }
        }
    }
    if !replay_idle_now(dir) {
        let msg = "rebase stopped before the replay finished";
        if let Some(snap) = snap {
            return Err(saved_vault(dir, snap, msg, &VaultRecovery::Unapplied));
        }
        return Err(msg.to_string());
    }
    ensure_vault_with_stash(dir, snap, stash_before)
}

fn rebase_onto_now(dir: &Path, onto: &str) -> Result<(), String> {
    let started = git(dir, &["rebase", "--autostash", onto]);
    if started.status.success() {
        return Ok(());
    }
    let mut last = first_line(&output_text(&started));
    for _ in 0..12 {
        if !rebase_in_progress(dir) {
            // The replay is finished. Unmerged paths here are an autostash
            // apply, not a commit conflict. Resolving them would rewrite a
            // note that is not a tracker file. `ensure_vault` reports it.
            return Err(last);
        }
        if !has_unmerged(dir) {
            return Err(last);
        }
        resolve_unmerged(dir)?;
        let cont = git(dir, &["rebase", "--continue"]);
        if cont.status.success() {
            if rebase_in_progress(dir) && has_unmerged(dir) {
                resolve_unmerged(dir)?;
            }
            return Ok(());
        }
        last = first_line(&output_text(&cont));
        let lower = last.to_ascii_lowercase();
        if lower.contains("no changes")
            || lower.contains("nothing to commit")
            || lower.contains("empty")
        {
            let skip = git(dir, &["rebase", "--skip"]);
            if skip.status.success() {
                return Ok(());
            }
            last = first_line(&output_text(&skip));
        }
    }
    Err(last)
}

fn resolve_unmerged(dir: &Path) -> Result<(), String> {
    let files = unmerged(dir);
    if files.is_empty() {
        return Ok(());
    }
    let mut logs = Vec::new();
    for file in &files {
        if file.ends_with(".org") {
            resolve_org(dir, file)?;
        } else if file == ".gitattributes" {
            resolve_attributes(dir)?;
        } else if let Some(log) = this_host_log(file) {
            if !logs.contains(&log) {
                logs.push(log);
            }
        } else {
            return Err(format!(
                "rebase stopped on {file}, which is not an issue org file"
            ));
        }
    }
    for log in &logs {
        resolve_log(dir, log)?;
    }
    Ok(())
}

fn resolve_org(dir: &Path, file: &str) -> Result<(), String> {
    let base = stage(dir, 1, file).unwrap_or_default();
    let ours = stage(dir, 2, file);
    let theirs = stage(dir, 3, file);
    let merged = match (ours, theirs) {
        (Some(a), Some(b)) => field_or_union(&base, &a, &b, file)?,
        (Some(a), None) | (None, Some(a)) if vissue_core::ledger::is_ledger_text(&a) => a,
        (Some(a), None) | (None, Some(a)) => fold_org_text(&a),
        (None, None) => {
            return Err(format!(
                "rebase stopped on {file} with nothing on either side"
            ));
        }
    };
    if has_conflict_marker(merged.as_bytes()) {
        return Err(format!("{file} still has conflict markers"));
    }
    write_resolved(dir, file, merged.as_bytes())
}

/// An issue board merges field by field. A file that is not one still
/// unions, so a note outside the tracker is not refused.
fn field_or_union(base: &str, ours: &str, theirs: &str, file: &str) -> Result<String, String> {
    match field_merge(base, ours, theirs) {
        Ok(text) => Ok(text),
        Err(err) if looks_like_issue(ours) || looks_like_issue(theirs) => {
            Err(format!("{file}: {err}"))
        }
        Err(_) => Ok(fold_org_text(&union_org(ours, theirs))),
    }
}

fn looks_like_issue(text: &str) -> bool {
    text.lines().any(|line| line.contains(":ID:"))
}

fn field_merge(base: &str, ours: &str, theirs: &str) -> Result<String, String> {
    // A per-issue file of a split board is a heading and appended records.
    // Read as a board, the records are body text: records on both sides
    // conflict, and theirs go to a MERGE_CONFLICT drawer.
    if vissue_core::ledger::is_ledger_text(ours) || vissue_core::ledger::is_ledger_text(theirs) {
        return vissue_core::ledger::merge_file(base, ours, theirs)
            .map(|merged| merged.text)
            .map_err(|e| e.to_string());
    }
    let merged = vissue_core::merge::merge_tracker("tracker", base, ours, theirs)
        .map_err(|e| e.to_string())?;
    if has_conflict_marker(merged.text.as_bytes()) {
        return Err("merged org still has conflict markers".into());
    }
    Ok(merged.text)
}

/// git's `ljos-org` merge driver. `ours` is `%A` and is replaced.
pub(crate) fn merge_org_files(base: &Path, ours: &Path, theirs: &Path) -> Result<(), String> {
    let base_txt = std::fs::read_to_string(base).unwrap_or_default();
    let ours_txt = std::fs::read_to_string(ours).map_err(|e| e.to_string())?;
    let theirs_txt = std::fs::read_to_string(theirs).map_err(|e| e.to_string())?;
    let merged = field_or_union(
        &base_txt,
        &ours_txt,
        &theirs_txt,
        &ours.display().to_string(),
    )?;
    if has_conflict_marker(merged.as_bytes()) {
        return Err("merged org still has conflict markers".into());
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    return std::fs::write(ours, merged).map_err(|e| e.to_string());
}

fn resolve_attributes(dir: &Path) -> Result<(), String> {
    let ours = stage(dir, 2, ".gitattributes").unwrap_or_default();
    let theirs = stage(dir, 3, ".gitattributes").unwrap_or_default();
    let mut merged = if ours.is_empty() {
        theirs
    } else if theirs.is_empty() {
        ours
    } else {
        union_lines(&ours, &theirs)
    };
    if !merged.is_empty() && !merged.ends_with('\n') {
        merged.push('\n');
    }
    for line in [ATTR_ORG, ATTR_ATOMS] {
        if !attr_present(&merged, line) {
            merged.push_str(line);
            merged.push('\n');
        }
    }
    write_resolved(dir, ".gitattributes", merged.as_bytes())
}

/// Resolve a conflict on any file of this host's log at `log_rel`: its
/// base, its digest or one of its chunks. Chunks do not merge, so the
/// log is sealed whole from the pack, its digest names no sealed file,
/// and its chunk directory leaves the index and the work tree.
fn resolve_log(dir: &Path, log_rel: &str) -> Result<(), String> {
    let stem = log_rel.strip_suffix(".jsonl.age").unwrap_or(log_rel);
    let digest_rel = format!("{stem}.digest");
    for file in [log_rel, digest_rel.as_str()] {
        resolve_atoms(dir, file)?;
    }
    let chunks = crate::sync::chunk_dir_rel(log_rel);
    let dropped = git(
        dir,
        &[
            "rm",
            "-r",
            "-q",
            "--cached",
            "--ignore-unmatch",
            "--",
            &chunks,
        ],
    );
    if !dropped.status.success() {
        return Err(format!(
            "could not drop {chunks}: {}",
            first_line(&output_text(&dropped))
        ));
    }
    crate::sync::remove_chunks(dir, log_rel, 0).map_err(|e| format!("atoms merge: {e}"))
}

fn resolve_atoms(dir: &Path, file: &str) -> Result<(), String> {
    let bytes = reexport_local(dir, file)?;
    if has_conflict_marker(&bytes) {
        return Err(format!("{file} still has conflict markers"));
    }
    crate::sync::write_beneath(dir, file, &bytes).map_err(|e| format!("atoms merge: {e}"))?;
    mark_resolved(dir, file)
}

fn write_resolved(dir: &Path, file: &str, bytes: &[u8]) -> Result<(), String> {
    let path = dir.join(file);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    mark_resolved(dir, file)
}

fn mark_resolved(dir: &Path, file: &str) -> Result<(), String> {
    let added = git(dir, &["add", "--", file]);
    if added.status.success() {
        Ok(())
    } else {
        Err(format!(
            "could not mark {file} resolved: {}",
            first_line(&output_text(&added))
        ))
    }
}

fn stage(dir: &Path, n: u8, file: &str) -> Option<String> {
    let spec = format!(":{n}:{file}");
    let out = git(dir, &["show", &spec]);
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn unmerged(dir: &Path) -> Vec<String> {
    let out = git(dir, &["diff", "--name-only", "-z", "--diff-filter=U"]);
    if !out.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|f| !f.is_empty())
        .map(str::to_string)
        .collect()
}

fn has_unmerged(dir: &Path) -> bool {
    !unmerged(dir).is_empty()
}

fn rebase_in_progress(dir: &Path) -> bool {
    ["rebase-merge", "rebase-apply"]
        .iter()
        .any(|name| git_path_exists(dir, name))
}

/// Files git keeps in `rebase-merge/` while a rebase still has commits to
/// replay or a branch to return to. None of them survives a rebase that
/// finished replaying.
const LIVE_REBASE_FILES: &[&str] = &[
    "head-name",
    "onto",
    "orig-head",
    "git-rebase-todo",
    "done",
    "interactive",
];

/// How long `rebase-merge/` must sit untouched before it counts as left
/// behind rather than driven by another process.
const FINISHED_REBASE_AGE: std::time::Duration = std::time::Duration::from_secs(120);

fn rebase_merge_dir(dir: &Path) -> Option<PathBuf> {
    git_dir_file(dir, "rebase-merge").ok()
}

fn autostash_hash(state: &Path) -> Option<String> {
    let text = std::fs::read_to_string(state.join("autostash")).ok()?;
    let hash = text.split_whitespace().next()?;
    if hash.len() < 7 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    Some(hash.to_string())
}

/// A rebase git finished replaying and then died before applying its
/// autostash: `rebase-merge/` holds that file and no branch or todo.
/// `None` for a live rebase, a conflict, or no autostash.
fn finished_autostash(dir: &Path) -> Option<(PathBuf, String)> {
    let state = rebase_merge_dir(dir)?;
    if !state.join("autostash").is_file()
        || LIVE_REBASE_FILES.iter().any(|f| state.join(f).exists())
        || has_unmerged(dir)
    {
        return None;
    }
    let hash = autostash_hash(&state)?;
    Some((state, hash))
}

/// `git rebase --quit` only parks the autostash on the stash list. Apply
/// that commit into the work tree and drop it once the apply lands. An
/// apply that does not land leaves the stash in place and returns the
/// reason.
fn restore_autostash(dir: &Path, hash: &str) -> Result<(), String> {
    let _window = abort_window_fresh();
    restore_autostash_now(dir, hash).map_err(|err| unstall(&err))
}

fn restore_autostash_now(dir: &Path, hash: &str) -> Result<(), String> {
    let quit = git(dir, &["rebase", "--quit"]);
    if !quit.status.success() || rebase_in_progress(dir) {
        return Err(format!(
            "a finished rebase still holds autostash {hash} and `git rebase --quit` failed: {}",
            first_line(&output_text(&quit))
        ));
    }
    let applied = git(dir, &["stash", "apply", "--quiet", hash]);
    if !applied.status.success() {
        let stored = {
            let _fresh = abort_window_fresh();
            stash_lists(dir, hash) || keep_vault_stash(dir, hash)
        };
        let where_kept = if stored {
            format!("It is in `git stash list` in {}.", dir.display())
        } else {
            format!(
                "It is commit {hash} in {}, and `git stash store` did not put it on `git stash list`.",
                dir.display()
            )
        };
        return Err(format!(
            "uncommitted work from rebase autostash {hash} was not applied ({}). \
             {where_kept} Run `git stash apply {hash}` and do not drop it until those files are back in the work tree.",
            first_line(&output_text(&applied)),
        ));
    }
    if let (Some(tip), Some(want)) = (rev_hash(dir, "refs/stash"), rev_hash(dir, hash)) {
        if tip == want {
            let dropped = git(dir, &["stash", "drop", "--quiet"]);
            if !dropped.status.success() {
                say!(
                    "ljos: autostash {hash} is back in the work tree, and `git stash drop` failed; \
                     it is also still in `git stash list`"
                );
            }
        }
    }
    Ok(())
}

/// Clear a rebase that finished replaying but died before git put its
/// autostash back.
///
/// `git rebase --autostash` removes its state last, after it restores the
/// stash. A process killed in between (a runner's command timeout, a closed
/// terminal) leaves `rebase-merge/` holding only `autostash`. Every later git
/// command then reports a rebase in progress, and tracker commits defer
/// behind it until someone clears it by hand.
///
/// `git rebase --quit` removes that state without touching `HEAD` or the
/// work tree, and only saves the autostash to the stash list. The edits
/// are applied back into the work tree. If that apply fails, the stash
/// stays and this returns the error. A directory that still names a
/// branch or a todo list is a live rebase, and one touched within
/// `min_age` may belong to another process; both are left alone.
/// `Ok(true)` when a rebase was cleared and its autostash applied.
fn clear_finished_rebase(dir: &Path, min_age: std::time::Duration) -> Result<bool, String> {
    // The age check and `restore_autostash` both run git. A push deadline
    // that has already passed must not skip them or report a clean checkout.
    let _window = abort_window_for_cleanup();
    let Some((state, hash)) = finished_autostash(dir) else {
        return Ok(false);
    };
    let untouched = std::fs::metadata(&state)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age >= min_age);
    if !untouched {
        return Ok(false);
    }
    restore_autostash(dir, &hash)?;
    say!("ljos: restored uncommitted work that a finished rebase had left in autostash {hash}");
    Ok(true)
}

fn output_stalled(out: &Output) -> bool {
    crate::call_deadline::stalled(&output_text(out))
}

/// Drop a rebase or a merge left by a push that ran out of time.
///
/// The commands run under [`ABORT_ALLOWANCE`], which starts here, so a
/// push deadline that has already passed still lets them finish.
/// It returns the `git rebase --abort` and `git merge --abort` lines that
/// failed, joined by `; `.
/// It returns `None` when both aborts finished or had nothing to do.
/// Callers must hold the tracker commit lock.
fn leave_clean(dir: &Path) -> Option<String> {
    let failed: Vec<String> = [
        abort_rebase(dir)
            .err()
            .map(|why| format!("git rebase --abort failed: {why}")),
        abort_merge(dir)
            .err()
            .map(|why| format!("git merge --abort failed: {why}")),
    ]
    .into_iter()
    .flatten()
    .collect();
    (!failed.is_empty()).then(|| failed.join("; "))
}

/// `err` plus a failed abort line only when that line is new.
/// When cleanup fails or leaves a replay in progress (or leaves unmerged
/// paths after a stall), the returned error is un-stalled so callers never
/// report that the checkout was left clean.
/// Callers must hold the tracker commit lock.
fn with_cleanup(dir: &Path, err: String) -> String {
    if let Some(left) = leave_clean(dir) {
        let combined = if err.contains(&left) {
            err
        } else {
            format!("{err}; {left}")
        };
        return unstall(&combined);
    }
    let (idle, unmerged) = {
        let _window = abort_window_for_cleanup();
        (replay_idle(dir), has_unmerged(dir))
    };
    if !idle {
        let note = "checkout still has a rebase or merge in progress";
        let combined = if err.contains(note) {
            err
        } else {
            format!("{err}; {note}")
        };
        return unstall(&combined);
    }
    if unmerged && crate::call_deadline::stalled(&err) {
        let note = "checkout still has unmerged paths";
        let combined = if err.contains(note) {
            err
        } else {
            format!("{err}; {note}")
        };
        return unstall(&combined);
    }
    err
}

/// [`with_cleanup`] only when no other session holds the tracker commit
/// lock. A stalling session must not abort another writer's active rebase
/// or merge, so a held lock returns `err` unchanged.
fn with_cleanup_if_unlocked(dir: &Path, err: String) -> String {
    let Some(_held) = crate::tracker_commit_lock_by(dir, Instant::now()) else {
        return err;
    };
    with_cleanup(dir, err)
}

fn abort_rebase(dir: &Path) -> Result<(), String> {
    let _window = abort_window_for_cleanup();
    let rebase_merge = git_dir_file(dir, "rebase-merge").map_err(|err| unstall(&err))?;
    let rebase_apply = git_dir_file(dir, "rebase-apply").map_err(|err| unstall(&err))?;
    if !rebase_merge.exists() && !rebase_apply.exists() {
        return Ok(());
    }
    let out = git(dir, &["rebase", "--abort"]);
    if !output_stalled(&out) && out.status.success() {
        if !rebase_merge.exists() && !rebase_apply.exists() {
            return Ok(());
        }
        return Err("rebase state still exists after `git rebase --abort`".to_string());
    }
    // A killed autostash rebase has no `head-name`, so `--abort` cannot
    // run and does not put the edits back. Apply them here.
    let autostash = {
        let _fresh = abort_window_fresh();
        finished_autostash(dir)
    };
    if let Some((_, hash)) = autostash {
        return restore_autostash(dir, &hash);
    }
    Err(unstall(&first_line(&output_text(&out))))
}

fn abort_merge(dir: &Path) -> Result<(), String> {
    let _window = abort_window_for_cleanup();
    // An autostash conflict leaves unmerged paths and no `MERGE_HEAD`.
    // `git merge --abort` then fails with `MERGE_HEAD missing` and hides
    // the stash the caller already reported.
    let merge_head = git_dir_file(dir, "MERGE_HEAD").map_err(|err| unstall(&err))?;
    if !merge_head.exists() {
        return Ok(());
    }
    let out = git(dir, &["merge", "--abort"]);
    if !output_stalled(&out) && (out.status.success() || !merge_head.exists()) {
        if !merge_head.exists() {
            return Ok(());
        }
        return Err("merge state still exists after `git merge --abort`".to_string());
    }
    Err(unstall(&first_line(&output_text(&out))))
}

fn upstream_set(dir: &Path) -> bool {
    git(
        dir,
        &[
            "rev-parse",
            "--abbrev-ref",
            "--symbolic-full-name",
            "@{upstream}",
        ],
    )
    .status
    .success()
}

fn branch_name(dir: &Path) -> Option<String> {
    let out = git(dir, &["symbolic-ref", "--short", "HEAD"]);
    out.status.success().then(|| {
        let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!name.is_empty()).then_some(name)
    })?
}

/// The checkout that holds `start`. Commands below name paths from the
/// root; a subdirectory makes `git diff` and `git add` disagree about them.
pub(crate) fn repo_root(start: &Path) -> PathBuf {
    let out = git(start, &["rev-parse", "--show-toplevel"]);
    if out.status.success() {
        let path = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
        if path.is_dir() {
            return path;
        }
    }
    start.to_path_buf()
}

fn git(dir: &Path, args: &[&str]) -> Output {
    let Some(until) = command_until() else {
        return run_git(dir, args).0;
    };
    let left = until.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return spent_output(args, Duration::ZERO);
    }
    // `bounded_output` stops the child at this wall and returns. A wall is
    // what keeps that helper from exiting the process, the same bound
    // `run_captured_within` keeps when the caller deadline is the shorter one.
    let _wall = crate::arm_wall_budget_for(left, crate::TRACKER_PUSH_WALL);
    let (out, timed_out) = run_git(dir, args);
    if out.status.success() {
        return out;
    }
    let text = output_text(&out);
    // `timed_out` is set when `bounded_output` stops the child. That
    // result is the stall line.
    if timed_out || text.contains("hook budget spent") || crate::call_deadline::stalled(&text) {
        return spent_output(args, left);
    }
    out
}

fn run_git(dir: &Path, args: &[&str]) -> (Output, bool) {
    use std::io::ErrorKind;
    use std::os::unix::process::ExitStatusExt;
    let mut cmd = crate::git_at(dir);
    cmd.args(args)
        .env("GIT_EDITOR", "true")
        .env("GIT_SEQUENCE_EDITOR", "true")
        // `unreached` and `rejected` match English git and ssh text.
        // `LC_ALL=C` makes git print that text whatever locale the seat is in.
        .env("LC_ALL", "C")
        .stdin(std::process::Stdio::null());
    crate::git_hooks::hook_child_env(&mut cmd);
    match crate::seat_git_child(&mut cmd).and_then(|()| crate::bounded_output(&mut cmd)) {
        Ok(out) => (out, false),
        Err(e) => (
            Output {
                status: ExitStatus::from_raw(1),
                stdout: Vec::new(),
                stderr: e.to_string().into_bytes(),
            },
            e.kind() == ErrorKind::TimedOut,
        ),
    }
}

fn output_text(out: &Output) -> String {
    let mut said = String::from_utf8_lossy(&out.stderr).into_owned();
    if said.trim().is_empty() {
        said = String::from_utf8_lossy(&out.stdout).into_owned();
    }
    said
}

fn first_line(text: &str) -> String {
    text.lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("push refused")
        .trim()
        .to_string()
}

/// Write the tracker's merge attributes and register the atoms driver.
///
/// `init` makes a repository when `root` is not one yet, which is how
/// onboard and the tracker step start a new tracker. A sync or a push
/// passes `init` false and leaves a directory that is not a checkout
/// untouched. `commit` records `.gitattributes` when it changed. Running
/// this again changes nothing once both lines and the driver are in place.
///
/// # Errors
///
/// `git init` failed, a finished rebase autostash could not be applied
/// back into the work tree, the attributes could not be written, or the
/// attributes commit was refused.
pub(crate) fn prepare_tracker(root: &Path, init: bool, commit: bool) -> Result<(), String> {
    // Before any write. A test whose tracker root falls back to the crate
    // directory used to commit `.gitattributes` into the ljos checkout.
    crate::refuse_ljos_checkout(root)?;
    if !is_work_tree(root) {
        if !init {
            return Ok(());
        }
        init_repo(root)?;
    }
    // A push deadline stops the lock at that instant and a miss is the
    // stall line. With no deadline the wait is the tracker lock budget,
    // and a miss defers the attributes commit.
    let _held = if push_until().is_some() {
        let Some(held) = held_lock(root) else {
            return Err(deadline_line(&["push"], Duration::ZERO));
        };
        held
    } else {
        let lock_wait = crate::tracker_lock_budget();
        let Some(held) =
            crate::tracker_commit_lock_by(root, std::time::Instant::now() + lock_wait.wait)
        else {
            return Err(crate::tracker_lock_busy(root, lock_wait));
        };
        held
    };
    // The lock can time out or fail to open; the live-file and mtime checks
    // below are what protect a rebase another process is still driving.
    clear_finished_rebase(root, FINISHED_REBASE_AGE)?;
    write_attributes(root)?;
    register_driver(root)?;
    if commit {
        commit_attributes(root)?;
    }
    Ok(())
}

/// git's `ljos-atoms` merge driver. `current` is `%A` and `rel` is `%P`.
/// The file becomes a fresh export of this machine's atoms.
pub(crate) fn merge_atoms_driver(current: &Path, rel: &str) -> Result<(), String> {
    let root = work_tree_of(current).or_else(|_| work_tree_cwd())?;
    let bytes = reexport_local(&root, rel.trim())?;
    // git's cwd is the work tree and `%A` is relative (`.merge_file_XXXX`).
    // `strip_prefix` on that relative path never matches the absolute root,
    // so the driver errors and the merge aborts. Resolve it against the cwd
    // first. Opening the result by name would follow a parent swapped for a
    // symlink; the beneath check stays, and the write goes through the
    // directory fd, the same way the rebase path does.
    let resolved = if current.is_relative() {
        crate::process_cwd()
            .map_err(|e| format!("atoms merge: cwd: {e}"))?
            .join(current)
    } else {
        current.to_path_buf()
    };
    // Only the directory is resolved: `%A` itself is the file written.
    let rel_current = resolved
        .parent()
        .zip(resolved.file_name())
        .and_then(|(dir, name)| Some(Path::new(&crate::rel_to_top(&root, dir)?).join(name)))
        .ok_or_else(|| {
            format!(
                "atoms merge: {} is outside the work tree",
                resolved.display()
            )
        })?;
    let rel_current = rel_current
        .to_str()
        .ok_or_else(|| format!("atoms merge: {} is not a path", resolved.display()))?;
    crate::sync::write_beneath(&root, rel_current, &bytes).map_err(|e| format!("atoms merge: {e}"))
}

/// One org file, after a union. Two headings that share a `:ID:` become
/// one heading that keeps both bodies. Text with no duplicate id is
/// returned unchanged. So is a per-issue file of a split board: its
/// records repeat the heading's `:ID:` and are not headings to merge.
#[must_use]
pub(crate) fn fold_org_text(text: &str) -> String {
    if vissue_core::ledger::is_ledger_text(text) {
        return text.to_string();
    }
    let (_, headings) = parse_org(text);
    let mut seen = BTreeSet::new();
    let mut duplicated = false;
    for heading in &headings {
        if let Some(id) = heading_id(&heading.raw) {
            if !seen.insert(id) {
                duplicated = true;
                break;
            }
        }
    }
    if !duplicated {
        return text.to_string();
    }
    union_org(text, "")
}

fn init_repo(root: &Path) -> Result<(), String> {
    if let Some(parent) = root.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let made = git(root, &["init", "-q", "-b", "main"]);
    if made.status.success() {
        return Ok(());
    }
    let again = git(root, &["init", "-q"]);
    if again.status.success() {
        Ok(())
    } else {
        Err(format!("git init: {}", first_line(&output_text(&again))))
    }
}

fn is_work_tree(root: &Path) -> bool {
    if !root.is_dir() {
        return false;
    }
    let Some(top) = checkout_root(root) else {
        return false;
    };
    let want = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let have = std::fs::canonicalize(&top).unwrap_or(top);
    have == want
}

fn checkout_root(root: &Path) -> Option<PathBuf> {
    let out = git(root, &["rev-parse", "--show-toplevel"]);
    if !out.status.success() {
        return None;
    }
    let top = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if top.is_empty() {
        return None;
    }
    Some(PathBuf::from(top))
}

fn write_attributes(root: &Path) -> Result<(), String> {
    let path = root.join(".gitattributes");
    let have = std::fs::read_to_string(&path).unwrap_or_default();
    let mut lines = Vec::new();
    let mut saw_org = false;
    let mut saw_atoms = false;
    for line in have.lines() {
        let trimmed = line.trim();
        if org_merge_line(trimmed) {
            if !saw_org {
                lines.push(ATTR_ORG.to_string());
                saw_org = true;
            }
            continue;
        }
        if attr_present(line, ATTR_ATOMS) {
            saw_atoms = true;
        }
        lines.push(line.to_string());
    }
    if !saw_org {
        lines.push(ATTR_ORG.to_string());
    }
    if !saw_atoms {
        lines.push(ATTR_ATOMS.to_string());
    }
    let mut out = lines.join("\n");
    if !out.ends_with('\n') {
        out.push('\n');
    }
    if out == have {
        return Ok(());
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    return std::fs::write(path, out).map_err(|e| e.to_string());
}

fn org_merge_line(trimmed: &str) -> bool {
    let mut parts = trimmed.split_whitespace();
    parts.next() == Some("*.org") && parts.any(|word| word.starts_with("merge="))
}

fn attr_present(text: &str, line: &str) -> bool {
    let Some((pattern, attr)) = line.split_once(' ') else {
        return false;
    };
    text.lines().any(|have| {
        let have = have.trim();
        if have.is_empty() || have.starts_with('#') {
            return false;
        }
        let mut parts = have.split_whitespace();
        parts.next() == Some(pattern) && parts.any(|word| word == attr)
    })
}

fn driver_command() -> String {
    match std::env::var("LJOS_ATOMS_DRIVER") {
        Ok(over) if !over.trim().is_empty() => over,
        _ => "ljos merge-atoms %A %P".to_string(),
    }
}

fn org_driver_command() -> String {
    if let Ok(over) = std::env::var("LJOS_ORG_DRIVER") {
        if !over.trim().is_empty() {
            return over;
        }
    }
    match std::env::current_exe() {
        Ok(path) if path.file_name().and_then(|n| n.to_str()) == Some("ljos") => format!(
            "{} merge-org %O %A %B",
            crate::tools::sh_quote(&path.display().to_string())
        ),
        _ => "ljos merge-org %O %A %B".to_string(),
    }
}

fn register_driver(root: &Path) -> Result<(), String> {
    let want = driver_command();
    if local_config(root, DRIVER_KEY).as_deref() != Some(want.as_str()) {
        let set = git(root, &["config", "--local", DRIVER_KEY, &want]);
        if !set.status.success() {
            return Err(format!(
                "could not register the atoms merge driver: {}",
                first_line(&output_text(&set))
            ));
        }
    }
    if local_config(root, DRIVER_NAME_KEY).as_deref() != Some(DRIVER_NAME) {
        let set = git(root, &["config", "--local", DRIVER_NAME_KEY, DRIVER_NAME]);
        if !set.status.success() {
            return Err(format!(
                "could not name the atoms merge driver: {}",
                first_line(&output_text(&set))
            ));
        }
    }
    let org = org_driver_command();
    if local_config(root, ORG_DRIVER_KEY).as_deref() != Some(org.as_str()) {
        let set = git(root, &["config", "--local", ORG_DRIVER_KEY, &org]);
        if !set.status.success() {
            return Err(format!(
                "could not register the org merge driver: {}",
                first_line(&output_text(&set))
            ));
        }
    }
    if local_config(root, ORG_DRIVER_NAME_KEY).as_deref() != Some(ORG_DRIVER_NAME) {
        let set = git(
            root,
            &["config", "--local", ORG_DRIVER_NAME_KEY, ORG_DRIVER_NAME],
        );
        if !set.status.success() {
            return Err(format!(
                "could not name the org merge driver: {}",
                first_line(&output_text(&set))
            ));
        }
    }
    Ok(())
}

fn local_config(dir: &Path, key: &str) -> Option<String> {
    let out = git(dir, &["config", "--local", "--get", key]);
    if !out.status.success() {
        return None;
    }
    let value = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (!value.is_empty()).then_some(value)
}

fn commit_attributes(root: &Path) -> Result<(), String> {
    let mut last = String::new();
    for attempt in 0..=crate::INDEX_LOCK_RETRY_STEPS {
        if attempt > 0 && !sleep_bounded(crate::index_lock_pause(attempt)) {
            return Err(deadline_line(&["commit"], Duration::ZERO));
        }
        match stage_attributes(root) {
            Ok(()) => return Ok(()),
            Err(why) if crate::git_text_index_busy(&why) => {
                if attempt == 0 {
                    if let Some(moved) = crate::set_aside_orphaned_index_lock(root) {
                        crate::say_raw!("{moved}");
                        last = why;
                        continue;
                    }
                    if let Some(orphan) = crate::orphaned_index_lock(root) {
                        crate::note_deferred_paths(root, &[".gitattributes"]);
                        return Err(orphan);
                    }
                }
                last = why;
            }
            Err(why) => return Err(why),
        }
    }
    crate::note_deferred_paths(root, &[".gitattributes"]);
    let _ = last;
    Err(crate::deferred_commit_line(".gitattributes"))
}

fn stage_attributes(root: &Path) -> Result<(), String> {
    let added = git(root, &["add", "--", ".gitattributes"]);
    if !added.status.success() {
        return Err(format!(
            "could not stage .gitattributes: {}",
            first_line(&output_text(&added))
        ));
    }
    let staged = git(
        root,
        &["diff", "--cached", "--quiet", "--", ".gitattributes"],
    );
    if staged.status.success() {
        return Ok(());
    }
    let out = git(
        root,
        &[
            "commit",
            "-q",
            "--only",
            "-m",
            ATTR_COMMIT,
            "--",
            ".gitattributes",
        ],
    );
    if out.status.success() {
        return Ok(());
    }
    let said = output_text(&out);
    let lower = said.to_ascii_lowercase();
    if lower.contains("nothing to commit") || lower.contains("no changes") {
        return Ok(());
    }
    Err(format!(
        "could not commit .gitattributes: {}",
        first_line(&said)
    ))
}

fn work_tree_of(path: &Path) -> Result<PathBuf, String> {
    let start = if path.is_dir() {
        path
    } else {
        path.parent().unwrap_or(path)
    };
    toplevel(start)
}

fn work_tree_cwd() -> Result<PathBuf, String> {
    let out = crate::git_cmd()
        .args(["rev-parse", "--show-toplevel"])
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("atoms merge: {}", first_line(&output_text(&out))));
    }
    let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if path.is_empty() {
        return Err("atoms merge: not a git work tree".into());
    }
    Ok(PathBuf::from(path))
}

fn toplevel(start: &Path) -> Result<PathBuf, String> {
    let out = git(start, &["rev-parse", "--show-toplevel"]);
    if !out.status.success() {
        return Err(format!("atoms merge: {}", first_line(&output_text(&out))));
    }
    let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if path.is_empty() {
        return Err("atoms merge: not a git work tree".into());
    }
    Ok(PathBuf::from(path))
}

/// This machine's file at `rel`, its log or that log's digest, sealed
/// whole from the pack in memory. Another machine's file is refused:
/// re-exporting it would publish our atoms under their name. No scope
/// returns before the pack is asked.
fn reexport_local(root: &Path, rel: &str) -> Result<Vec<u8>, String> {
    if !is_this_host_atoms(rel) {
        return Err(format!(
            "atoms merge: {rel} belongs to another machine; this driver re-exports only {}",
            crate::sync::host()
        ));
    }
    let scope = crate::sync::scope_of_repo(root).map_err(|e| e.to_string())?;
    let Some(scope) = scope else {
        return Err("atoms merge: this tracker names no scope".into());
    };
    let Some(scope_name) = scope_for_this_host_atoms(rel, &scope) else {
        return Err(format!(
            "atoms merge: {rel} names a scope this tracker does not configure"
        ));
    };
    let client = crate::pack().map_err(|e| e.to_string())?;
    let atoms = crate::atoms_lean(&client, &client.workspace()).map_err(|e| e.to_string())?;
    crate::sync::whole_export(&scope, &scope_name, rel, &atoms)
        .map_err(|e| format!("atoms merge: {e}"))
}

fn atoms_file_name(rel: &str) -> Option<&str> {
    Path::new(rel.trim())
        .file_name()
        .and_then(|name| name.to_str())
}

fn is_this_host_atoms(rel: &str) -> bool {
    let Some(name) = atoms_file_name(rel) else {
        return false;
    };
    let host = crate::sync::host();
    if name == format!("{host}.jsonl.age") || name == format!("{host}.digest") {
        return true;
    }
    let Some(rest) = name.strip_prefix(&format!("{host}+")) else {
        return false;
    };
    !rest.is_empty() && (rest.ends_with(".jsonl.age") || rest.ends_with(".digest"))
}

/// The log of this host that `rel` belongs to: the log itself, its
/// digest, or a file in its chunk directory.
fn this_host_log(rel: &str) -> Option<String> {
    let rel = rel.trim();
    let log = if let Some(stem) = rel.strip_suffix(".digest") {
        format!("{stem}.jsonl.age")
    } else if rel.ends_with(".jsonl.age") {
        rel.to_string()
    } else {
        let (chunks, _) = rel.rsplit_once('/')?;
        format!("{}.jsonl.age", chunks.strip_suffix(".chunks")?)
    };
    is_this_host_atoms(&log).then_some(log)
}

fn scope_for_this_host_atoms(rel: &str, scope: &crate::sync::Scope) -> Option<String> {
    let name = atoms_file_name(rel)?;
    let host = crate::sync::host();
    if name == format!("{host}.jsonl.age") || name == format!("{host}.digest") {
        return Some(scope.name.clone());
    }
    scope
        .scopes
        .keys()
        .find(|scope_name| {
            let suffix_age = format!("{host}+{scope_name}.jsonl.age");
            let suffix_digest = format!("{host}+{scope_name}.digest");
            name == suffix_age || name == suffix_digest
        })
        .cloned()
}

fn merge_onto(dir: &Path, onto: &str) -> Result<(), String> {
    crate::refuse_ljos_checkout(dir)?;
    let started = git(dir, &["merge", "-q", "--no-commit", "--no-edit", onto]);
    let stopped = merge_in_progress(dir) || has_unmerged(dir);
    if !started.status.success() && !stopped {
        return Err(first_line(&output_text(&started)));
    }
    if !stopped {
        return Ok(());
    }
    let resolved = (|| {
        if has_unmerged(dir) {
            resolve_unmerged(dir)?;
        }
        refuse_markers(dir)
    })();
    if let Err(e) = resolved {
        let _ = abort_merge(dir);
        return Err(e);
    }
    let cont = git(dir, &["commit", "-q", "--no-edit"]);
    if cont.status.success() {
        return Ok(());
    }
    let said = output_text(&cont);
    let lower = said.to_ascii_lowercase();
    if lower.contains("nothing to commit") || lower.contains("no changes") {
        return Ok(());
    }
    let _ = abort_merge(dir);
    Err(first_line(&said))
}

fn fold_orgs(dir: &Path) -> Result<(), String> {
    crate::refuse_ljos_checkout(dir)?;
    let mut changed = Vec::new();
    for file in tracked(dir, "*.org") {
        let path = dir.join(&file);
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.to_string()),
        };
        let Ok(text) = std::str::from_utf8(&bytes) else {
            continue;
        };
        let folded = fold_org_text(text);
        if folded == text {
            continue;
        }
        if has_conflict_marker(folded.as_bytes()) {
            return Err(format!("{file} still has conflict markers"));
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&path, &folded).map_err(|e| e.to_string())?;
        mark_resolved(dir, &file)?;
        changed.push(file);
    }
    if changed.is_empty() || rebase_in_progress(dir) || merge_in_progress(dir) {
        return Ok(());
    }
    let mut args = vec!["commit", "-q", "--only", "-m", FOLD_COMMIT, "--"];
    args.extend(changed.iter().map(String::as_str));
    let out = git(dir, &args);
    if out.status.success() {
        return Ok(());
    }
    let said = output_text(&out);
    let lower = said.to_ascii_lowercase();
    if lower.contains("nothing to commit") || lower.contains("no changes") {
        return Ok(());
    }
    Err(format!(
        "could not fold duplicate headings: {}",
        first_line(&said)
    ))
}

/// An unresolved Git hunk starts a line. A note can quote its opening inline.
fn has_conflict_marker(bytes: &[u8]) -> bool {
    bytes
        .strip_prefix(b"\xef\xbb\xbf")
        .unwrap_or(bytes)
        .split(|&byte| byte == b'\n')
        .any(|line| line.trim_ascii_start().starts_with(b"<<<<<<<"))
}

fn refuse_markers(dir: &Path) -> Result<(), String> {
    let mut files = tracked(dir, "*.org");
    files.extend(tracked(dir, ".ljos/atoms"));
    for file in files {
        let read = if file.starts_with(".ljos/") {
            crate::sync::read_beneath(dir, &file).map_err(|e| e.to_string())
        } else {
            match std::fs::read(dir.join(&file)) {
                Ok(bytes) => Ok(Some(bytes)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(e.to_string()),
            }
        };
        let Some(bytes) = read? else {
            continue;
        };
        if has_conflict_marker(&bytes) {
            return Err(format!("{file} still has conflict markers"));
        }
    }
    Ok(())
}

fn lock_not_taken(lock: &Path) -> String {
    format!(
        "push: {} was not locked (it could not be opened, or another writer kept it past the wait), so the checkout was not rebased; the next push tries again",
        lock.display()
    )
}

fn not_listed(dir: &Path, what: &str, out: &Output) -> String {
    format!(
        "push: `git {what}` failed in {} ({}), so no issue file was locked or rewritten; the next push tries again",
        dir.display(),
        first_line(&output_text(out))
    )
}

fn listed_files(dir: &Path, args: &[&str], what: &str) -> Result<Vec<String>, String> {
    let out = git(dir, args);
    if !out.status.success() {
        return Err(not_listed(dir, what, &out));
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|file| !file.is_empty())
        .map(str::to_string)
        .collect())
}

/// The issues lock of every `issues.org` the checkout tracks or `onto`
/// has, taken after the commit lock. A listing that fails returns before
/// any of those locks is taken. An `onto` that does not resolve has no
/// remote file to list.
fn lock_issue_files(dir: &Path, onto: &str) -> Result<Vec<crate::CommitLock>, String> {
    let mut files: std::collections::BTreeSet<String> =
        listed_files(dir, &["ls-files", "-z", "--", "*.org"], "ls-files")?
            .into_iter()
            .collect();
    let target = format!("{onto}^{{commit}}");
    if git(dir, &["rev-parse", "-q", "--verify", &target])
        .status
        .success()
    {
        files.extend(listed_files(
            dir,
            &["ls-tree", "-r", "-z", "--name-only", onto],
            &format!("ls-tree {onto}"),
        )?);
    }
    let mut locks = Vec::new();
    for file in files {
        if Path::new(&file)
            .file_name()
            .is_none_or(|name| name != "issues.org")
        {
            continue;
        }
        let path = dir.join(&file);
        let lock = crate::issues_lock_path(&path);
        if let Some(parent) = path.parent() {
            if std::fs::create_dir_all(parent).is_err() {
                return Err(lock_not_taken(&lock));
            }
        }
        let taken = match push_until() {
            Some(until) => match crate::CommitLock::acquire_by(&lock, until) {
                Some(held) => held,
                None => return Err(lock_not_taken(&lock)),
            },
            None => crate::CommitLock::acquire(&lock),
        };
        if !taken.holds() {
            return Err(lock_not_taken(&lock));
        }
        locks.push(taken);
    }
    Ok(locks)
}

fn tracked(dir: &Path, spec: &str) -> Vec<String> {
    let out = git(dir, &["ls-files", "-z", "--", spec]);
    if !out.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter(|file| !file.is_empty())
        .map(str::to_string)
        .collect()
}

fn merge_in_progress(dir: &Path) -> bool {
    git_path_exists(dir, "MERGE_HEAD")
}

fn clear_stopped(dir: &Path) -> Result<(), String> {
    if rebase_in_progress(dir) {
        return abort_rebase(dir);
    }
    abort_merge(dir)
}

fn git_path_exists(dir: &Path, name: &str) -> bool {
    git_dir_file(dir, name).is_ok_and(|path| path.exists())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn a_failed_listing_locks_no_issues_file() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let err = match lock_issue_files(dir.path(), "origin/main") {
            Err(err) => err,
            Ok(_) => panic!("a directory that is not a checkout locked files"),
        };
        assert!(err.contains("no issue file was locked"), "{err}");
        assert!(!dir.path().join("issues.org.lock").exists());
    }

    #[test]
    fn a_replay_locks_every_issues_file() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        git_must(repo, &["init", "-q", "-b", "main"]);
        std::fs::create_dir_all(repo.join("a")).unwrap();
        std::fs::create_dir_all(repo.join("b")).unwrap();
        crate::write_file(repo.join("a/issues.org"), "* TODO a\n").unwrap();
        crate::write_file(repo.join("b/issues.org"), "* TODO b\n").unwrap();
        git_must(repo, &["add", "--", "a/issues.org", "b/issues.org"]);
        let locks = match lock_issue_files(repo, "origin/main") {
            Ok(locks) => locks,
            Err(err) => panic!("{err}"),
        };
        assert_eq!(locks.len(), 2);
        for rel in ["a/issues.org.lock", "b/issues.org.lock"] {
            let path = repo.join(rel);
            #[expect(
                clippy::disallowed_methods,
                reason = "opens a lock file this test holds, not a git hook"
            )]
            let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
            // SAFETY: `file` is open for the rest of this statement.
            let busy = unsafe {
                libc::flock(
                    std::os::unix::io::AsRawFd::as_raw_fd(&file),
                    libc::LOCK_EX | libc::LOCK_NB,
                )
            };
            assert_eq!(busy, -1, "{rel} was not held");
        }
        drop(locks);
    }

    #[test]
    fn push_accepts_inline_marker_examples_and_refuses_conflict_lines() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        git_must(repo, &["init", "-q"]);
        let path = repo.join("notes.org");
        let note = "* Review\n- Note: Resolved a merge conflict (<<<<<<< HEAD).\n";
        crate::write_file(&path, note).unwrap();
        git_must(repo, &["add", "--", "notes.org"]);
        refuse_markers(repo).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), note);

        for line in ["<<<<<<< HEAD", "<<<<<<<", "<<<<<<<< topic\r"] {
            crate::write_file(&path, format!("{note}{line}\nours\n=======\ntheirs\n")).unwrap();
            let err = refuse_markers(repo).unwrap_err();
            assert!(
                err.contains("notes.org still has conflict markers"),
                "{err}"
            );
        }
    }

    fn heading(id: &str, title: &str) -> String {
        format!("* TODO [#C] {title}\n:PROPERTIES:\n:ID:         {id}\n:END:\n")
    }

    /// A checkout left the way a killed `git rebase --autostash` leaves it:
    /// the replay is done and `rebase-merge/` holds only `autostash`, naming
    /// a stash of edits that are no longer in the work tree. `note.md` is
    /// not a tracker file.
    fn checkout_with_finished_rebase() -> (tempfile::TempDir, String) {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        let run = |args: &[&str]| {
            let out = crate::git_at(repo).args(args).output().unwrap();
            assert!(
                out.status.success(),
                "git {args:?}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        run(&["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.email", "seat@example.invalid"),
            ("user.name", "seat"),
            ("core.hooksPath", "/dev/null"),
            ("commit.gpgsign", "false"),
        ] {
            run(&["config", key, value]);
        }
        crate::write_file(repo.join("issues.org"), "#+TITLE: probe\n").unwrap();
        crate::write_file(repo.join("note.md"), "note\n").unwrap();
        run(&["add", "issues.org", "note.md"]);
        run(&["commit", "-q", "-m", "seed"]);
        crate::write_file(repo.join("issues.org"), "#+TITLE: probe\nedited\n").unwrap();
        crate::write_file(repo.join("note.md"), "note DIRTY\n").unwrap();
        let stash = run(&["stash", "create"]);
        assert!(!stash.is_empty());
        run(&["checkout", "--", "issues.org", "note.md"]);
        let state = repo.join(".git/rebase-merge");
        std::fs::create_dir(&state).unwrap();
        crate::write_file(state.join("autostash"), format!("{stash}\n")).unwrap();
        (dir, stash)
    }

    #[test]
    fn a_finished_rebase_left_with_only_an_autostash_is_cleared() {
        let _env = crate::test_env_lock();
        let (dir, stash) = checkout_with_finished_rebase();
        let repo = dir.path();
        assert!(rebase_in_progress(repo));
        assert!(clear_finished_rebase(repo, std::time::Duration::ZERO).unwrap());
        assert!(!rebase_in_progress(repo));
        assert_eq!(
            std::fs::read_to_string(repo.join("issues.org")).unwrap(),
            "#+TITLE: probe\nedited\n"
        );
        assert_eq!(
            std::fs::read_to_string(repo.join("note.md")).unwrap(),
            "note DIRTY\n"
        );
        let list = git(repo, &["stash", "list", "--format=%H"]);
        let listed = String::from_utf8_lossy(&list.stdout);
        assert!(
            !listed.contains(&stash),
            "autostash {stash} is still unapplied:\n{listed}"
        );
    }

    #[test]
    fn a_finished_autostash_that_cannot_be_applied_stays_in_the_stash() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        let run = |args: &[&str]| {
            let out = crate::git_at(repo).args(args).output().unwrap();
            assert!(
                out.status.success(),
                "git {args:?}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        run(&["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.email", "seat@example.invalid"),
            ("user.name", "seat"),
            ("core.hooksPath", "/dev/null"),
            ("commit.gpgsign", "false"),
        ] {
            run(&["config", key, value]);
        }
        crate::write_file(repo.join("issues.org"), "#+TITLE: probe\n").unwrap();
        crate::write_file(repo.join("note.md"), "note\n").unwrap();
        run(&["add", "issues.org", "note.md"]);
        run(&["commit", "-q", "-m", "seed"]);
        crate::write_file(repo.join("note.md"), "note DIRTY\n").unwrap();
        let stash = run(&["stash", "create"]);
        assert!(!stash.is_empty());
        run(&["checkout", "--", "note.md"]);
        std::fs::remove_file(repo.join("note.md")).unwrap();
        std::fs::create_dir(repo.join("note.md")).unwrap();
        let state = repo.join(".git/rebase-merge");
        std::fs::create_dir(&state).unwrap();
        crate::write_file(state.join("autostash"), format!("{stash}\n")).unwrap();
        let err = clear_finished_rebase(repo, std::time::Duration::ZERO).unwrap_err();
        assert!(err.contains(&stash), "{err}");
        assert!(repo.join("note.md").is_dir(), "{err}");
        let list = git(repo, &["stash", "list", "--format=%H"]);
        let listed = String::from_utf8_lossy(&list.stdout);
        assert!(
            listed.contains(&stash),
            "autostash {stash} was dropped:\n{listed}\n{err}"
        );
    }

    #[test]
    fn a_rebase_that_still_names_its_branch_is_left_alone() {
        let _env = crate::test_env_lock();
        let (dir, _) = checkout_with_finished_rebase();
        let repo = dir.path();
        crate::write_file(
            repo.join(".git/rebase-merge/head-name"),
            "refs/heads/main\n",
        )
        .unwrap();
        assert!(!clear_finished_rebase(repo, std::time::Duration::ZERO).unwrap());
        assert!(rebase_in_progress(repo));
    }

    #[test]
    fn a_rebase_touched_recently_is_left_alone() {
        let _env = crate::test_env_lock();
        let (dir, _) = checkout_with_finished_rebase();
        let repo = dir.path();
        assert!(!clear_finished_rebase(repo, std::time::Duration::from_secs(3600)).unwrap());
        assert!(rebase_in_progress(repo));
    }

    #[test]
    fn a_rebase_puts_a_dirty_non_tracker_edit_back() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let remote = dir.path().join("remote.git");
        let repo = dir.path().join("work");
        let other = dir.path().join("other");
        std::fs::create_dir_all(&repo).unwrap();
        let run = |cwd: &std::path::Path, args: &[&str]| {
            let out = crate::git_cmd()
                .arg("-C")
                .arg(cwd)
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "git {args:?}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        };
        run(
            dir.path(),
            &[
                "init",
                "-q",
                "--bare",
                "-b",
                "main",
                &remote.display().to_string(),
            ],
        );
        run(&repo, &["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.email", "seat@example.invalid"),
            ("user.name", "seat"),
            ("commit.gpgsign", "false"),
            ("core.hooksPath", "/dev/null"),
        ] {
            run(&repo, &["config", key, value]);
        }
        run(
            &repo,
            &["remote", "add", "origin", &remote.display().to_string()],
        );
        crate::write_file(repo.join("issues.org"), "* base\n").unwrap();
        crate::write_file(repo.join("note.md"), "v1\n").unwrap();
        crate::write_file(repo.join("other.txt"), "a\n").unwrap();
        run(&repo, &["add", "issues.org", "note.md", "other.txt"]);
        run(&repo, &["commit", "-q", "-m", "seed"]);
        run(&repo, &["push", "-q", "-u", "origin", "HEAD"]);
        run(
            dir.path(),
            &[
                "clone",
                "-q",
                &remote.display().to_string(),
                &other.display().to_string(),
            ],
        );
        for (key, value) in [
            ("user.email", "seat@example.invalid"),
            ("user.name", "seat"),
            ("commit.gpgsign", "false"),
            ("core.hooksPath", "/dev/null"),
        ] {
            run(&other, &["config", key, value]);
        }
        crate::write_file(other.join("other.txt"), "b\n").unwrap();
        run(&other, &["commit", "-q", "-am", "theirs"]);
        run(&other, &["push", "-q"]);
        crate::write_file(repo.join("issues.org"), "* ours\n").unwrap();
        run(&repo, &["commit", "-q", "-am", "ours"]);
        crate::write_file(repo.join("note.md"), "DIRTY\n").unwrap();
        run(&repo, &["fetch", "-q", "origin"]);
        rebase_onto(&repo, "origin/main").unwrap();
        assert_eq!(
            std::fs::read_to_string(repo.join("note.md")).unwrap(),
            "DIRTY\n"
        );
        assert_eq!(
            std::fs::read_to_string(repo.join("issues.org")).unwrap(),
            "* ours\n"
        );
        assert_eq!(
            std::fs::read_to_string(repo.join("other.txt")).unwrap(),
            "b\n"
        );
        let list = git(&repo, &["stash", "list"]);
        let listed = String::from_utf8_lossy(&list.stdout);
        assert!(
            !listed.contains("autostash"),
            "non-tracker edit left in an autostash:\n{listed}"
        );
    }

    fn git_must(dir: &std::path::Path, args: &[&str]) {
        let out = git(dir, args);
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn seat_config(dir: &std::path::Path) {
        for (key, value) in [
            ("user.email", "seat@example.invalid"),
            ("user.name", "seat"),
            ("commit.gpgsign", "false"),
            ("core.hooksPath", "/dev/null"),
        ] {
            git_must(dir, &["config", key, value]);
        }
    }

    fn ten_line_note(first: &str, last: &str) -> String {
        format!("{first}\nline2\nline3\nline4\nline5\nline6\nline7\nline8\nline9\n{last}\n")
    }

    /// Bare `origin` plus `work` and `other`, both on `main`, with a ten-line
    /// note, `issues.org`, and `other.txt`.
    fn diverging_pair() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let remote = dir.path().join("remote.git");
        let work = dir.path().join("work");
        let other = dir.path().join("other");
        std::fs::create_dir_all(&work).unwrap();
        git_must(
            dir.path(),
            &[
                "init",
                "-q",
                "--bare",
                "-b",
                "main",
                &remote.display().to_string(),
            ],
        );
        git_must(&work, &["init", "-q", "-b", "main"]);
        seat_config(&work);
        git_must(
            &work,
            &["remote", "add", "origin", &remote.display().to_string()],
        );
        crate::write_file(work.join("note.md"), ten_line_note("line1", "line10")).unwrap();
        crate::write_file(work.join("issues.org"), "base\n").unwrap();
        crate::write_file(work.join("other.txt"), "a\n").unwrap();
        git_must(&work, &["add", "note.md", "issues.org", "other.txt"]);
        git_must(&work, &["commit", "-q", "-m", "seed"]);
        git_must(&work, &["push", "-q", "-u", "origin", "HEAD"]);
        git_must(
            dir.path(),
            &[
                "clone",
                "-q",
                &remote.display().to_string(),
                &other.display().to_string(),
            ],
        );
        seat_config(&other);
        (dir, work, other)
    }

    fn two_destinations(work: &Path, first: &Path, second: &Path) {
        for url in [first, second] {
            git_must(
                work,
                &[
                    "config",
                    "--add",
                    "remote.origin.pushurl",
                    url.to_str().unwrap(),
                ],
            );
        }
    }

    #[test]
    fn a_second_push_url_that_moved_is_merged_before_the_push() {
        let _env = crate::test_env_lock();
        let (dir, work, other) = diverging_pair();
        let first = dir.path().join("remote.git");
        let second = dir.path().join("second destination.git");
        git_must(
            dir.path(),
            &[
                "init",
                "-q",
                "--bare",
                "-b",
                "main",
                second.to_str().unwrap(),
            ],
        );
        two_destinations(&work, &first, &second);
        for repo in [&first, &second] {
            git_must(repo, &["config", "receive.denyNonFastForwards", "true"]);
        }

        let seed = format!("#+TITLE: Work\n\n{}", heading("seed", "Seed"));
        crate::write_file(work.join("issues.org"), &seed).unwrap();
        git_must(&work, &["commit", "-q", "-am", "shared"]);
        // The absent branch on the second destination can be created.
        publish(&work).unwrap();
        git_must(&other, &["fetch", "-q", "origin"]);
        git_must(&other, &["merge", "-q", "--ff-only", "origin/main"]);

        for (repo, key) in [(&other, "from-c"), (&work, "from-a")] {
            crate::write_file(
                repo.join("issues.org"),
                format!("{seed}{}", heading(key, key)),
            )
            .unwrap();
            git_must(repo, &["commit", "-q", "-am", key]);
        }
        git_must(
            &other,
            &[
                "push",
                "-q",
                second.to_str().unwrap(),
                "HEAD:refs/heads/main",
            ],
        );
        let published = rev_hash(&other, "HEAD").unwrap();
        let own = rev_hash(&work, "HEAD").unwrap();
        crate::write_file(work.join("note.md"), "local edit\n").unwrap();
        publish(&work).unwrap();

        let saved = rev_hash(&work, "HEAD").unwrap();
        for repo in [&first, &second] {
            assert_eq!(rev_hash(repo, "HEAD").unwrap(), saved);
            for parent in [&published, &own] {
                git_must(repo, &["merge-base", "--is-ancestor", parent, "HEAD"]);
            }
            let shown = git(repo, &["show", "HEAD:issues.org"]);
            assert!(shown.status.success());
            let text = String::from_utf8(shown.stdout).unwrap();
            for key in ["seed", "from-a", "from-c"] {
                assert_eq!(
                    text.matches(&format!(":ID:         {key}")).count(),
                    1,
                    "{text}"
                );
            }
            assert!(!text.contains("<<<<<<<"), "{text}");
        }
        assert_eq!(
            std::fs::read_to_string(work.join("note.md")).unwrap(),
            "local edit\n"
        );
        publish(&work).unwrap();
        assert_eq!(rev_hash(&work, "HEAD").unwrap(), saved);
    }

    #[test]
    fn explicit_publication_reads_the_named_branch_of_a_second_destination() {
        let _env = crate::test_env_lock();
        let (dir, work, other) = diverging_pair();
        let first = dir.path().join("remote.git");
        let second = dir.path().join("copy.git");
        let target = "HEAD:refs/heads/team/notes";
        git_must(
            dir.path(),
            &[
                "init",
                "-q",
                "--bare",
                "-b",
                "main",
                second.to_str().unwrap(),
            ],
        );
        git_must(&work, &["push", "-q", "origin", target]);
        two_destinations(&work, &first, &second);
        let main = rev_hash(&first, "HEAD").unwrap();
        crate::write_file(other.join("other.txt"), "from second\n").unwrap();
        git_must(&other, &["commit", "-q", "-am", "from second"]);
        git_must(&other, &["push", "-q", second.to_str().unwrap(), target]);
        publish_explicit(&work, "origin", "team/notes").unwrap();
        let saved = rev_hash(&work, "HEAD").unwrap();
        for repo in [&first, &second] {
            assert_eq!(rev_hash(repo, "refs/heads/team/notes").unwrap(), saved);
            assert_eq!(
                git(repo, &["show", "refs/heads/team/notes:other.txt"]).stdout,
                b"from second\n"
            );
        }
        assert_eq!(rev_hash(&first, "HEAD").unwrap(), main);
    }

    #[test]
    fn a_missing_destination_leaves_the_first_tip_untouched() {
        let _env = crate::test_env_lock();
        let (dir, work, _other) = diverging_pair();
        let first = dir.path().join("remote.git");
        let second = dir.path().join("absent-destination.git");
        two_destinations(&work, &first, &second);
        let before = rev_hash(&first, "HEAD").unwrap();
        crate::write_file(work.join("issues.org"), heading("new", "Local")).unwrap();
        git_must(&work, &["commit", "-q", "-am", "local"]);
        let error = push_checkout(&work).unwrap_err();
        assert!(error.contains("push destination"), "{error}");
        assert!(!error.contains("absent-destination"), "{error}");
        assert_eq!(rev_hash(&first, "HEAD").unwrap(), before);
        assert!(replay_idle(&work));
    }

    fn stash_hashes(dir: &std::path::Path) -> String {
        let list = git(dir, &["stash", "list", "--format=%H"]);
        String::from_utf8_lossy(&list.stdout).into_owned()
    }

    #[test]
    fn direct_push_leaves_a_concurrent_writers_open_file_in_place() {
        use std::os::unix::fs::MetadataExt;

        let _env = crate::test_env_lock();
        let (_dir, work, _other) = diverging_pair();
        let path = work.join("issues.org");
        crate::write_file(&path, "committed\n").unwrap();
        git_must(&work, &["commit", "-q", "-am", "ticket"]);
        crate::write_file(&path, "in progress\n").unwrap();
        let handle = std::fs::File::open(&path).unwrap();
        let inode = handle.metadata().unwrap().ino();
        publish_explicit(&work, "origin", "main").unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().ino(), inode);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "in progress\n");
        let sent = git(&work, &["show", "origin/main:issues.org"]);
        assert_eq!(sent.stdout, b"committed\n");
        assert!(stash_hashes(&work).trim().is_empty());
    }

    #[test]
    fn a_current_branch_preserves_both_versions_of_a_partly_staged_note() {
        let _env = crate::test_env_lock();
        let (_dir, work, _other) = diverging_pair();
        let note = work.join("note.md");
        crate::write_file(&note, "staged\n").unwrap();
        git_must(&work, &["add", "note.md"]);
        crate::write_file(&note, "editing\n").unwrap();
        integrate_from(&work, "origin", "origin/main").unwrap();
        assert_eq!(git(&work, &["show", ":note.md"]).stdout, b"staged\n");
        assert_eq!(std::fs::read_to_string(&note).unwrap(), "editing\n");
        assert!(stash_hashes(&work).trim().is_empty());

        crate::write_file(work.join("issues.org"), "<<<<<<< HEAD\n").unwrap();
        let err = integrate_from(&work, "origin", "origin/main").unwrap_err();
        assert!(
            err.contains("issues.org still has conflict markers"),
            "{err}"
        );
        assert_eq!(git(&work, &["show", ":note.md"]).stdout, b"staged\n");
        assert_eq!(std::fs::read_to_string(&note).unwrap(), "editing\n");
    }

    /// A remote edit on another line of a dirty vault file merges. The
    /// pre-rebase snapshot differs on that line and must not count as loss.
    #[test]
    fn a_rebase_keeps_a_dirty_line_when_the_remote_edits_another() {
        let _env = crate::test_env_lock();
        let (_dir, work, other) = diverging_pair();
        crate::write_file(other.join("note.md"), ten_line_note("REMOTE", "line10")).unwrap();
        git_must(&other, &["commit", "-q", "-am", "theirs"]);
        git_must(&other, &["push", "-q"]);
        crate::write_file(work.join("issues.org"), "ours\n").unwrap();
        git_must(&work, &["commit", "-q", "-am", "ours"]);
        crate::write_file(work.join("note.md"), ten_line_note("line1", "DIRTY")).unwrap();
        git_must(&work, &["fetch", "-q", "origin"]);
        rebase_onto(&work, "origin/main").unwrap();
        let note = std::fs::read_to_string(work.join("note.md")).unwrap();
        assert_eq!(note, ten_line_note("REMOTE", "DIRTY"), "{note}");
        let listed = stash_hashes(&work);
        assert!(
            !listed.contains("autostash") && listed.trim().is_empty(),
            "clean merge left a stash:\n{listed}"
        );
    }

    /// A conflicting autostash is `ensure_vault`'s error. It is not rewritten
    /// into `MERGE_HEAD missing`.
    #[test]
    fn a_conflicted_autostash_returns_the_vault_error() {
        let _env = crate::test_env_lock();
        let (_dir, work, other) = diverging_pair();
        crate::write_file(other.join("note.md"), ten_line_note("REMOTE", "line10")).unwrap();
        git_must(&other, &["commit", "-q", "-am", "theirs"]);
        git_must(&other, &["push", "-q"]);
        crate::write_file(work.join("note.md"), ten_line_note("LOCAL", "line10")).unwrap();
        let err = integrate_from(&work, "origin", "origin/main").unwrap_err();
        assert!(
            err.contains("rebase left uncommitted edits outside the tracker unapplied"),
            "{err}"
        );
        assert!(!err.contains("MERGE_HEAD"), "{err}");
        assert!(
            !err.contains(';'),
            "vault error was joined with another failure: {err}"
        );
        let note = std::fs::read_to_string(work.join("note.md")).unwrap();
        assert!(note.contains("<<<<<<<"), "{note}\n{err}");
        let listed = stash_hashes(&work);
        assert!(
            listed
                .lines()
                .any(|hash| !hash.is_empty() && err.contains(hash.trim())),
            "error does not name the stash:\n{err}\n{listed}"
        );
        assert!(!rebase_in_progress(&work), "{err}");
        assert!(!merge_in_progress(&work), "{err}");
    }

    /// Glob and magic pathspecs (`note [2026].md`, `:weird.md`) stay literal,
    /// so a wiped edit is put back instead of looking clean.
    #[test]
    fn a_rebase_keeps_a_dirty_vault_file_with_a_glob_name() {
        let _env = crate::test_env_lock();
        let (dir, work, other) = diverging_pair();
        let bracket = "note [2026].md";
        let colon = ":weird.md";
        crate::write_file(work.join(bracket), "v1\n").unwrap();
        crate::write_file(work.join(colon), "v1\n").unwrap();
        git_must(&work, &["add", "-A"]);
        git_must(&work, &["commit", "-q", "-m", "names"]);
        git_must(&work, &["push", "-q"]);
        git_must(&other, &["pull", "-q", "--ff-only"]);
        crate::write_file(other.join("other.txt"), "b\n").unwrap();
        git_must(&other, &["commit", "-q", "-am", "theirs"]);
        git_must(&other, &["push", "-q"]);
        crate::write_file(work.join("issues.org"), "ours\n").unwrap();
        git_must(&work, &["commit", "-q", "-am", "ours"]);
        crate::write_file(work.join(bracket), "DIRTY\n").unwrap();
        crate::write_file(work.join(colon), "DIRTY\n").unwrap();
        git_must(&work, &["fetch", "-q", "origin"]);
        rebase_onto(&work, "origin/main").unwrap();
        assert_eq!(
            std::fs::read_to_string(work.join(bracket)).unwrap(),
            "DIRTY\n"
        );
        assert_eq!(
            std::fs::read_to_string(work.join(colon)).unwrap(),
            "DIRTY\n"
        );
        let snap = vault_snap(&work).unwrap().unwrap();
        assert!(
            snap.paths.iter().any(|path| path == bracket),
            "{:?}",
            snap.paths
        );
        assert!(
            snap.paths.iter().any(|path| path == colon),
            "{:?}",
            snap.paths
        );
        git_must(
            &work,
            &["--literal-pathspecs", "checkout", "--", bracket, colon],
        );
        assert_eq!(std::fs::read_to_string(work.join(bracket)).unwrap(), "v1\n");
        assert_eq!(std::fs::read_to_string(work.join(colon)).unwrap(), "v1\n");
        ensure_vault(&work, Some(&snap)).unwrap();
        assert_eq!(
            std::fs::read_to_string(work.join(bracket)).unwrap(),
            "DIRTY\n"
        );
        assert_eq!(
            std::fs::read_to_string(work.join(colon)).unwrap(),
            "DIRTY\n"
        );
        drop(dir);
    }

    /// `vault_snap` is `Ok(None)` with nothing to protect, `Ok(Some)` for a
    /// vault edit, and `Err` when git cannot inspect the tree. The rebase
    /// does not run in that last case.
    #[test]
    fn vault_snap_refuses_a_rebase_when_the_snapshot_fails() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        git_must(repo, &["init", "-q", "-b", "main"]);
        seat_config(repo);
        crate::write_file(repo.join("issues.org"), "base\n").unwrap();
        crate::write_file(repo.join("note.md"), "v1\n").unwrap();
        git_must(repo, &["add", "issues.org", "note.md"]);
        git_must(repo, &["commit", "-q", "-m", "seed"]);
        assert!(vault_snap(repo).unwrap().is_none());
        crate::write_file(repo.join("issues.org"), "tracker\n").unwrap();
        assert!(
            vault_snap(repo).unwrap().is_none(),
            "a tracker edit is not a vault snapshot"
        );
        crate::write_file(repo.join("note.md"), "DIRTY\n").unwrap();
        let snap = vault_snap(repo).unwrap().unwrap();
        assert_eq!(snap.paths, vec!["note.md".to_string()]);
        let head = git(repo, &["rev-parse", "HEAD"]);
        let head = String::from_utf8_lossy(&head.stdout).trim().to_string();
        crate::write_file(repo.join(".git/index.lock"), "locked\n").unwrap();
        let err = rebase_onto(repo, "origin/main").unwrap_err();
        assert!(err.contains("index.lock"), "{err}");
        assert!(!rebase_in_progress(repo), "{err}");
        std::fs::remove_file(repo.join(".git/index.lock")).unwrap();
        let after = git(repo, &["rev-parse", "HEAD"]);
        let after = String::from_utf8_lossy(&after.stdout).trim().to_string();
        assert_eq!(after, head, "{err}");
        assert_eq!(
            std::fs::read_to_string(repo.join("note.md")).unwrap(),
            "DIRTY\n"
        );
        assert!(stash_hashes(repo).trim().is_empty(), "{err}");
    }

    /// A tracker edit that is not the one in the autostash stays on disk,
    /// and that autostash is kept.
    #[test]
    fn a_recovered_vault_edit_keeps_the_autostash_when_tracker_edits_differ() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        git_must(repo, &["init", "-q", "-b", "main"]);
        seat_config(repo);
        crate::write_file(repo.join("issues.org"), "base\n").unwrap();
        crate::write_file(repo.join("note.md"), "v1\n").unwrap();
        git_must(repo, &["add", "issues.org", "note.md"]);
        git_must(repo, &["commit", "-q", "-m", "seed"]);
        crate::write_file(repo.join("issues.org"), "tracker dirty\n").unwrap();
        crate::write_file(repo.join("note.md"), "DIRTY\n").unwrap();
        let snap = vault_snap(repo).unwrap().unwrap();
        assert_eq!(snap.paths, vec!["note.md".to_string()]);
        git_must(repo, &["checkout", "--", "note.md"]);
        assert_eq!(
            std::fs::read_to_string(repo.join("note.md")).unwrap(),
            "v1\n"
        );
        git_must(
            repo,
            &[
                "stash",
                "store",
                "-q",
                "-m",
                "On main: autostash",
                &snap.commit,
            ],
        );
        crate::write_file(repo.join("issues.org"), "seat kept\n").unwrap();
        ensure_vault(repo, Some(&snap)).unwrap();
        assert_eq!(
            std::fs::read_to_string(repo.join("note.md")).unwrap(),
            "DIRTY\n"
        );
        assert_eq!(
            std::fs::read_to_string(repo.join("issues.org")).unwrap(),
            "seat kept\n"
        );
        let listed = stash_hashes(repo);
        assert!(
            listed.contains(snap.commit.trim()),
            "autostash with an unapplied tracker edit was dropped:\n{listed}"
        );
    }

    /// Once every path in the autostash matches the merged work tree, the
    /// orphaned autostash is dropped. A remote edit on another line of the
    /// same file still counts as applied.
    #[test]
    fn a_recovered_autostash_is_dropped_when_the_merge_matches() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        git_must(repo, &["init", "-q", "-b", "main"]);
        seat_config(repo);
        crate::write_file(repo.join("note.md"), ten_line_note("line1", "line10")).unwrap();
        git_must(repo, &["add", "note.md"]);
        git_must(repo, &["commit", "-q", "-m", "seed"]);
        crate::write_file(repo.join("note.md"), ten_line_note("line1", "DIRTY")).unwrap();
        let snap = vault_snap(repo).unwrap().unwrap();
        git_must(repo, &["checkout", "--", "note.md"]);
        crate::write_file(repo.join("note.md"), ten_line_note("REMOTE", "line10")).unwrap();
        git_must(repo, &["commit", "-q", "-am", "onto"]);
        git_must(
            repo,
            &[
                "stash",
                "store",
                "-q",
                "-m",
                "On main: autostash",
                &snap.commit,
            ],
        );
        ensure_vault(repo, Some(&snap)).unwrap();
        assert_eq!(
            std::fs::read_to_string(repo.join("note.md")).unwrap(),
            ten_line_note("REMOTE", "DIRTY")
        );
        let listed = stash_hashes(repo);
        assert!(
            !listed.contains(snap.commit.trim()),
            "merged autostash stayed:\n{listed}"
        );
    }

    /// Deleting a tracked vault file on disk, without staging it, stays an
    /// unstaged deletion after a clean rebase.
    #[test]
    fn an_unstaged_deletion_stays_unstaged_after_a_clean_rebase() {
        let _env = crate::test_env_lock();
        let (_dir, work, other) = diverging_pair();
        crate::write_file(work.join("old.md"), "old\n").unwrap();
        git_must(&work, &["add", "old.md"]);
        git_must(&work, &["commit", "-q", "-m", "old"]);
        git_must(&work, &["push", "-q"]);
        git_must(&other, &["pull", "-q", "--ff-only"]);
        crate::write_file(other.join("other.txt"), "b\n").unwrap();
        git_must(&other, &["commit", "-q", "-am", "theirs"]);
        git_must(&other, &["push", "-q"]);
        std::fs::remove_file(work.join("old.md")).unwrap();
        git_must(&work, &["fetch", "-q", "origin"]);
        rebase_onto(&work, "origin/main").unwrap();
        assert!(!work.join("old.md").exists());
        let cached = git(&work, &["diff", "--cached", "--name-only", "-z"]);
        assert!(
            !String::from_utf8_lossy(&cached.stdout).contains("old.md"),
            "deletion was staged:\n{}",
            String::from_utf8_lossy(&cached.stdout)
        );
        let unstaged = git(&work, &["diff", "--name-only", "-z"]);
        assert!(
            String::from_utf8_lossy(&unstaged.stdout).contains("old.md"),
            "unstaged deletion was lost:\n{}",
            String::from_utf8_lossy(&unstaged.stdout)
        );
    }

    /// A push deadline that has already passed still puts a finished
    /// autostash back. The error must not look like a clean stall.
    #[test]
    fn a_spent_deadline_still_restores_a_finished_autostash() {
        let _env = crate::test_env_lock();
        let (dir, stash) = checkout_with_finished_rebase();
        let repo = dir.path();
        let _deadline = PushDeadline::arm(Instant::now());
        assert!(clear_finished_rebase(repo, std::time::Duration::ZERO).unwrap());
        assert_eq!(
            std::fs::read_to_string(repo.join("note.md")).unwrap(),
            "note DIRTY\n"
        );
        assert!(
            !stash_hashes(repo).contains(&stash),
            "autostash {stash} stayed after a spent deadline"
        );
    }

    /// `ensure_vault` runs its git commands after the push deadline, so the
    /// edits are not left only in the snapshot.
    #[test]
    fn a_spent_deadline_still_puts_vault_edits_back() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        git_must(repo, &["init", "-q", "-b", "main"]);
        seat_config(repo);
        crate::write_file(repo.join("note.md"), "v1\n").unwrap();
        git_must(repo, &["add", "note.md"]);
        git_must(repo, &["commit", "-q", "-m", "seed"]);
        crate::write_file(repo.join("note.md"), "DIRTY\n").unwrap();
        let snap = vault_snap(repo).unwrap().unwrap();
        git_must(repo, &["checkout", "--", "note.md"]);
        let _deadline = PushDeadline::arm(Instant::now());
        ensure_vault(repo, Some(&snap)).unwrap();
        assert_eq!(
            std::fs::read_to_string(repo.join("note.md")).unwrap(),
            "DIRTY\n"
        );
    }

    /// A rebase that stops on a non-org file is aborted and merged. The
    /// final trees merge cleanly, so one merge commit lands, and the dirty
    /// vault file is still in the work tree.
    #[test]
    fn an_aborted_rebase_merge_keeps_the_dirty_vault_file() {
        let _env = crate::test_env_lock();
        let (_dir, work, other) = diverging_pair();
        crate::write_file(other.join("other.txt"), "theirs\n").unwrap();
        git_must(&other, &["commit", "-q", "-am", "theirs"]);
        git_must(&other, &["push", "-q"]);
        crate::write_file(work.join("other.txt"), "ours\n").unwrap();
        git_must(&work, &["commit", "-q", "-am", "ours"]);
        crate::write_file(work.join("other.txt"), "a\n").unwrap();
        git_must(&work, &["commit", "-q", "-am", "revert"]);
        crate::write_file(work.join("note.md"), "DIRTY\n").unwrap();
        integrate_from(&work, "origin", "origin/main").unwrap();
        assert_eq!(
            std::fs::read_to_string(work.join("note.md")).unwrap(),
            "DIRTY\n"
        );
        assert_eq!(
            std::fs::read_to_string(work.join("other.txt")).unwrap(),
            "theirs\n"
        );
        let merges = git(&work, &["rev-list", "--count", "--merges", "HEAD"]);
        assert!(merges.status.success(), "{}", output_text(&merges));
        assert_eq!(String::from_utf8_lossy(&merges.stdout).trim(), "1");
        let listed = stash_hashes(&work);
        assert!(
            listed.trim().is_empty(),
            "abort left the vault edit in a stash:\n{listed}"
        );
        assert!(!rebase_in_progress(&work));
        assert!(!merge_in_progress(&work));
    }

    /// A vault file that was staged but never committed is staged again.
    /// Leaving it untracked makes the next diff look like a deletion.
    #[test]
    fn a_staged_vault_file_is_tracked_again() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        git_must(repo, &["init", "-q", "-b", "main"]);
        seat_config(repo);
        crate::write_file(repo.join("note.md"), "v1\n").unwrap();
        git_must(repo, &["add", "note.md"]);
        git_must(repo, &["commit", "-q", "-m", "seed"]);
        crate::write_file(repo.join("new.md"), "NEW\n").unwrap();
        git_must(repo, &["add", "new.md"]);
        let snap = vault_snap(repo).unwrap().unwrap();
        assert!(snap.paths.iter().any(|path| path == "new.md"));
        git_must(repo, &["rm", "-q", "--cached", "new.md"]);
        std::fs::remove_file(repo.join("new.md")).unwrap();
        ensure_vault(repo, Some(&snap)).unwrap();
        assert_eq!(
            std::fs::read_to_string(repo.join("new.md")).unwrap(),
            "NEW\n"
        );
        let listed = git(repo, &["ls-files", "--", "new.md"]);
        assert_eq!(String::from_utf8_lossy(&listed.stdout).trim(), "new.md");
        let same = git(
            repo,
            &[
                "--literal-pathspecs",
                "diff",
                "--quiet",
                &snap.commit,
                "--",
                "new.md",
            ],
        );
        assert!(same.status.success(), "{}", output_text(&same));
    }

    /// A tracked file both sides deleted is not given to `git restore`, so
    /// the other dirty vault file still comes back.
    #[test]
    fn a_deleted_vault_file_does_not_block_restoring_another() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        git_must(repo, &["init", "-q", "-b", "main"]);
        seat_config(repo);
        crate::write_file(repo.join("note.md"), "v1\n").unwrap();
        crate::write_file(repo.join("old.md"), "old\n").unwrap();
        git_must(repo, &["add", "note.md", "old.md"]);
        git_must(repo, &["commit", "-q", "-m", "seed"]);
        git_must(repo, &["rm", "-q", "old.md"]);
        crate::write_file(repo.join("note.md"), "DIRTY\n").unwrap();
        let snap = vault_snap(repo).unwrap().unwrap();
        assert!(snap.paths.iter().any(|path| path == "old.md"));
        git_must(repo, &["checkout", "--", "note.md"]);
        git_must(repo, &["commit", "-q", "-am", "drop old"]);
        ensure_vault(repo, Some(&snap)).unwrap();
        assert_eq!(
            std::fs::read_to_string(repo.join("note.md")).unwrap(),
            "DIRTY\n"
        );
        assert!(!repo.join("old.md").exists());
    }

    /// A newer concurrent user edit saved after `vault_snap` must never be
    /// overwritten by `ensure_vault`; the live work tree stays intact while
    /// the pre-rebase snapshot is pinned in `git stash list`.
    #[test]
    fn a_concurrent_edit_after_vault_snap_is_never_overwritten() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        git_must(repo, &["init", "-q", "-b", "main"]);
        seat_config(repo);
        crate::write_file(repo.join("note.md"), "v1\n").unwrap();
        git_must(repo, &["add", "note.md"]);
        git_must(repo, &["commit", "-q", "-m", "seed"]);
        crate::write_file(repo.join("note.md"), "pre-rebase\n").unwrap();
        let snap = vault_snap(repo).unwrap().unwrap();
        crate::write_file(repo.join("note.md"), "newer-live-edit\n").unwrap();
        let err = ensure_vault(repo, Some(&snap)).unwrap_err();
        assert_eq!(
            std::fs::read_to_string(repo.join("note.md")).unwrap(),
            "newer-live-edit\n",
            "{err}"
        );
        assert!(!crate::call_deadline::stalled(&err), "{err}");
        assert!(err.contains("note.md"), "{err}");
        assert!(err.contains(snap.commit.trim()), "{err}");
        let listed = stash_hashes(repo);
        assert!(
            listed.contains(snap.commit.trim()),
            "pre-rebase snapshot was not pinned in stash:\n{listed}\n{err}"
        );

        let dir2 = tempfile::tempdir().unwrap();
        let repo2 = dir2.path();
        git_must(repo2, &["init", "-q", "-b", "main"]);
        seat_config(repo2);
        crate::write_file(repo2.join("note.md"), "v1\n").unwrap();
        git_must(repo2, &["add", "note.md"]);
        git_must(repo2, &["commit", "-q", "-m", "seed"]);
        crate::write_file(repo2.join("new.md"), "staged-v1\n").unwrap();
        git_must(repo2, &["add", "new.md"]);
        let snap2 = vault_snap(repo2).unwrap().unwrap();
        git_must(repo2, &["rm", "-q", "--cached", "new.md"]);
        crate::write_file(repo2.join("new.md"), "concurrent-new\n").unwrap();
        let err2 = ensure_vault(repo2, Some(&snap2)).unwrap_err();
        assert_eq!(
            std::fs::read_to_string(repo2.join("new.md")).unwrap(),
            "concurrent-new\n",
            "{err2}"
        );
        assert!(!crate::call_deadline::stalled(&err2), "{err2}");
        assert!(err2.contains("new.md"), "{err2}");
        assert!(err2.contains(snap2.commit.trim()), "{err2}");
        let listed2 = stash_hashes(repo2);
        assert!(
            listed2.contains(snap2.commit.trim()),
            "pre-rebase snapshot was not pinned in stash:\n{listed2}\n{err2}"
        );
    }

    /// `git rm --cached` on a vault file (tracked or gitignored) must refuse
    /// the rebase and leave the file intact on disk and staged for removal.
    #[test]
    fn git_rm_cached_vault_file_is_refused_and_preserved_on_disk() {
        let _env = crate::test_env_lock();
        let (_dir, work, other) = diverging_pair();
        crate::write_file(work.join(".gitignore"), "secret.md\n").unwrap();
        crate::write_file(work.join("secret.md"), "top secret\n").unwrap();
        git_must(&work, &["add", "-f", ".gitignore", "secret.md"]);
        git_must(&work, &["commit", "-q", "-m", "add secret"]);
        git_must(&work, &["push", "-q"]);
        git_must(&other, &["pull", "-q", "--ff-only"]);
        crate::write_file(other.join("other.txt"), "b\n").unwrap();
        git_must(&other, &["commit", "-q", "-am", "theirs"]);
        git_must(&other, &["push", "-q"]);
        crate::write_file(work.join("issues.org"), "ours\n").unwrap();
        git_must(&work, &["commit", "-q", "-am", "ours"]);
        git_must(&work, &["rm", "-q", "--cached", "note.md", "secret.md"]);
        let head_before = rev_hash(&work, "HEAD").unwrap();
        let err = integrate_from(&work, "origin", "origin/main").unwrap_err();
        assert!(!crate::call_deadline::stalled(&err), "{err}");
        assert!(err.contains("note.md"), "{err}");
        assert!(err.contains("secret.md"), "{err}");
        assert_eq!(
            std::fs::read_to_string(work.join("note.md")).unwrap(),
            ten_line_note("line1", "line10")
        );
        assert_eq!(
            std::fs::read_to_string(work.join("secret.md")).unwrap(),
            "top secret\n"
        );
        assert_eq!(
            rev_hash(&work, "HEAD").as_deref(),
            Some(head_before.as_str())
        );
        assert!(!rebase_in_progress(&work));
        assert!(!merge_in_progress(&work));
        assert!(stash_hashes(&work).trim().is_empty());
        let cached = git(&work, &["diff", "--cached", "--name-only", "HEAD"]);
        let cached = String::from_utf8_lossy(&cached.stdout);
        assert!(cached.contains("note.md"), "{cached}");
        assert!(cached.contains("secret.md"), "{cached}");
    }

    /// A staged-only edit where the work tree matches `HEAD` must refuse
    /// the rebase rather than silently dropping the staged change.
    #[test]
    fn a_staged_only_edit_matching_head_in_worktree_is_refused_and_preserved() {
        let _env = crate::test_env_lock();
        let (_dir, work, other) = diverging_pair();
        crate::write_file(other.join("other.txt"), "b\n").unwrap();
        git_must(&other, &["commit", "-q", "-am", "theirs"]);
        git_must(&other, &["push", "-q"]);
        crate::write_file(work.join("issues.org"), "ours\n").unwrap();
        git_must(&work, &["commit", "-q", "-am", "ours"]);
        crate::write_file(work.join("note.md"), "STAGED ONLY\n").unwrap();
        git_must(&work, &["add", "note.md"]);
        crate::write_file(work.join("note.md"), ten_line_note("line1", "line10")).unwrap();
        let wt_head = git(&work, &["diff", "--name-only", "HEAD"]);
        assert!(
            !String::from_utf8_lossy(&wt_head.stdout).contains("note.md"),
            "work tree should match HEAD"
        );
        let err = integrate_from(&work, "origin", "origin/main").unwrap_err();
        assert!(!crate::call_deadline::stalled(&err), "{err}");
        assert!(err.contains("note.md"), "{err}");
        let staged = git(&work, &["show", ":note.md"]);
        assert_eq!(String::from_utf8_lossy(&staged.stdout), "STAGED ONLY\n");
        assert_eq!(
            std::fs::read_to_string(work.join("note.md")).unwrap(),
            ten_line_note("line1", "line10")
        );
        assert!(!rebase_in_progress(&work));
        assert!(!merge_in_progress(&work));
        assert!(stash_hashes(&work).trim().is_empty());
    }

    /// Mixed staged and unstaged edits (`MM`, `HEAD != index != worktree`)
    /// must refuse the rebase so neither the staged `S^2` nor worktree edit is lost.
    #[test]
    fn a_mixed_staged_and_unstaged_vault_edit_is_refused_and_preserved() {
        let _env = crate::test_env_lock();
        let (_dir, work, other) = diverging_pair();
        crate::write_file(other.join("other.txt"), "b\n").unwrap();
        git_must(&other, &["commit", "-q", "-am", "theirs"]);
        git_must(&other, &["push", "-q"]);
        crate::write_file(work.join("issues.org"), "ours\n").unwrap();
        git_must(&work, &["commit", "-q", "-am", "ours"]);
        crate::write_file(work.join("note.md"), "STAGED HUNK\n").unwrap();
        git_must(&work, &["add", "note.md"]);
        crate::write_file(work.join("note.md"), "WORKTREE HUNK\n").unwrap();
        let err = integrate_from(&work, "origin", "origin/main").unwrap_err();
        assert!(!crate::call_deadline::stalled(&err), "{err}");
        assert!(err.contains("note.md"), "{err}");
        let staged = git(&work, &["show", ":note.md"]);
        assert_eq!(String::from_utf8_lossy(&staged.stdout), "STAGED HUNK\n");
        assert_eq!(
            std::fs::read_to_string(work.join("note.md")).unwrap(),
            "WORKTREE HUNK\n"
        );
        assert!(!rebase_in_progress(&work));
        assert!(!merge_in_progress(&work));
        assert!(stash_hashes(&work).trim().is_empty());
    }

    /// `publish_explicit`'s outer `with_cleanup` must keep the vault error
    /// on a real multi-commit rebase with a conflicted autostash and never
    /// classify it as a clean stall.
    #[test]
    fn publish_explicit_with_conflicted_autostash_on_multi_commit_rebase_returns_vault_error() {
        let _env = crate::test_env_lock();
        let (_dir, work, other) = diverging_pair();
        crate::write_file(other.join("other.txt"), "remote1\n").unwrap();
        git_must(&other, &["commit", "-q", "-am", "theirs-1"]);
        crate::write_file(other.join("note.md"), ten_line_note("REMOTE", "line10")).unwrap();
        git_must(&other, &["commit", "-q", "-am", "theirs-2"]);
        git_must(&other, &["push", "-q"]);
        crate::write_file(work.join("issues.org"), "ours1\n").unwrap();
        git_must(&work, &["commit", "-q", "-am", "ours-1"]);
        crate::write_file(work.join("issues.org"), "ours2\n").unwrap();
        git_must(&work, &["commit", "-q", "-am", "ours-2"]);
        crate::write_file(work.join("note.md"), ten_line_note("LOCAL", "line10")).unwrap();
        let err = publish_explicit(&work, "origin", "main").unwrap_err();
        assert!(
            err.contains("rebase left uncommitted edits outside the tracker unapplied"),
            "{err}"
        );
        assert!(!crate::call_deadline::stalled(&err), "{err}");
        assert!(!err.contains("MERGE_HEAD"), "{err}");
        assert!(!err.contains(';'), "{err}");
        let note = std::fs::read_to_string(work.join("note.md")).unwrap();
        assert!(note.contains("<<<<<<<"), "{note}\n{err}");
        let listed = stash_hashes(&work);
        assert!(
            listed
                .lines()
                .any(|hash| !hash.is_empty() && err.contains(hash.trim())),
            "error does not name the stash:\n{err}\n{listed}"
        );
        assert!(!rebase_in_progress(&work), "{err}");
        assert!(!merge_in_progress(&work), "{err}");
    }

    /// A failed abort or failed autostash restore must never stay classified
    /// as `call_deadline::stalled`, and a failed abort of a clean
    /// `--no-commit` merge must not be masked by `!has_unmerged`.
    #[test]
    fn a_failed_abort_or_restore_is_not_classified_as_stalled() {
        let _env = crate::test_env_lock();
        let (_dir, repo) = one_commit_on_main();
        std::fs::create_dir(repo.join(".git/rebase-merge")).unwrap();
        let stall = deadline_line(&["rebase"], Duration::from_secs(1));
        assert!(crate::call_deadline::stalled(&stall), "{stall}");
        let out = with_cleanup(&repo, stall);
        assert!(!crate::call_deadline::stalled(&out), "{out}");
        assert!(out.contains("git rebase --abort failed:"), "{out}");

        let (dir2, stash) = checkout_with_finished_rebase();
        let repo2 = dir2.path();
        std::fs::remove_file(repo2.join("note.md")).unwrap();
        std::fs::create_dir(repo2.join("note.md")).unwrap();
        let stall2 = deadline_line(&["rebase"], Duration::from_secs(1));
        let out2 = with_cleanup(repo2, stall2);
        assert!(!crate::call_deadline::stalled(&out2), "{out2}");
        assert!(out2.contains(&stash), "{out2}");
        assert!(stash_hashes(repo2).contains(&stash));

        let (_dir3, repo3) = one_commit_on_main();
        git_must(&repo3, &["checkout", "-q", "-b", "side"]);
        crate::write_file(repo3.join("side.txt"), "side\n").unwrap();
        git_must(&repo3, &["add", "side.txt"]);
        git_must(&repo3, &["commit", "-q", "-m", "side"]);
        git_must(&repo3, &["checkout", "-q", "main"]);
        crate::write_file(repo3.join("main.txt"), "main\n").unwrap();
        git_must(&repo3, &["add", "main.txt"]);
        git_must(&repo3, &["commit", "-q", "-m", "main"]);
        git_must(&repo3, &["merge", "-q", "--no-commit", "--no-ff", "side"]);
        assert!(merge_in_progress(&repo3));
        assert!(!has_unmerged(&repo3));
        crate::write_file(repo3.join(".git/index.lock"), "locked\n").unwrap();
        let merge_err = abort_merge(&repo3).unwrap_err();
        assert!(!crate::call_deadline::stalled(&merge_err), "{merge_err}");
        assert!(merge_in_progress(&repo3), "{merge_err}");
        std::fs::remove_file(repo3.join(".git/index.lock")).unwrap();
        // A spent abort window must fail closed rather than collapsing `git_dir_file`
        // errors into `!merge_in_progress` and returning Ok(()).
        {
            let _push = PushDeadline::arm(Instant::now() + Duration::from_secs(5));
            let past = Instant::now().checked_sub(Duration::from_secs(1)).unwrap();
            let prev = ABORT_UNTIL.with(|cell| cell.replace(Some(past)));
            let spent_err = abort_merge(&repo3).unwrap_err();
            ABORT_UNTIL.with(|cell| cell.set(prev));
            assert!(!crate::call_deadline::stalled(&spent_err), "{spent_err}");
        }
        assert!(merge_in_progress(&repo3));
        abort_merge(&repo3).unwrap();
        assert!(!merge_in_progress(&repo3));
    }

    /// An untracked file outside the tracker survives a rebase untouched.
    #[test]
    fn an_untracked_vault_file_survives_rebase_untouched() {
        let _env = crate::test_env_lock();
        let (_dir, work, other) = diverging_pair();
        crate::write_file(other.join("other.txt"), "b\n").unwrap();
        git_must(&other, &["commit", "-q", "-am", "theirs"]);
        git_must(&other, &["push", "-q"]);
        crate::write_file(work.join("issues.org"), "ours\n").unwrap();
        git_must(&work, &["commit", "-q", "-am", "ours"]);
        crate::write_file(work.join("scratch.md"), "untracked notes\n").unwrap();
        integrate_from(&work, "origin", "origin/main").unwrap();
        assert_eq!(
            std::fs::read_to_string(work.join("scratch.md")).unwrap(),
            "untracked notes\n"
        );
        assert_eq!(
            std::fs::read_to_string(work.join("other.txt")).unwrap(),
            "b\n"
        );
        assert_eq!(
            std::fs::read_to_string(work.join("issues.org")).unwrap(),
            "ours\n"
        );
        assert!(stash_hashes(&work).trim().is_empty());
    }

    /// `autostash_tip` must match only git autostash subjects, not manual
    /// stashes created on a branch whose name contains `autostash`.
    #[test]
    fn autostash_tip_ignores_manual_stash_on_autostash_branch() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        git_must(repo, &["init", "-q", "-b", "fix/autostash-demo"]);
        seat_config(repo);
        crate::write_file(repo.join("note.md"), "v1\n").unwrap();
        git_must(repo, &["add", "note.md"]);
        git_must(repo, &["commit", "-q", "-m", "seed"]);
        crate::write_file(repo.join("note.md"), "manual1\n").unwrap();
        git_must(repo, &["stash", "push", "-q"]);
        assert!(autostash_tip(repo, None).is_none());
        let before = rev_hash(repo, "refs/stash");
        crate::write_file(repo.join("note.md"), "manual2\n").unwrap();
        git_must(repo, &["stash", "push", "-q", "-m", "save work"]);
        assert!(autostash_tip(repo, before.as_deref()).is_none());
        let before2 = rev_hash(repo, "refs/stash");
        crate::write_file(repo.join("note.md"), "real-auto\n").unwrap();
        let created = git(repo, &["stash", "create"]);
        assert!(created.status.success(), "{}", output_text(&created));
        let oid = String::from_utf8_lossy(&created.stdout).trim().to_string();
        assert!(!oid.is_empty());
        git_must(repo, &["stash", "store", "-q", "-m", "autostash", &oid]);
        assert_eq!(
            autostash_tip(repo, before2.as_deref()).as_deref(),
            Some(oid.as_str())
        );
    }

    /// `ensure_vault`'s restore path actually puts back a dropped worktree
    /// edit and unstaged deletion without staging that deletion.
    #[test]
    fn ensure_vault_restores_dropped_worktree_edit_and_deletion() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        git_must(repo, &["init", "-q", "-b", "main"]);
        seat_config(repo);
        crate::write_file(repo.join("keep.md"), "base\n").unwrap();
        crate::write_file(repo.join("drop.md"), "old\n").unwrap();
        git_must(repo, &["add", "keep.md", "drop.md"]);
        git_must(repo, &["commit", "-q", "-m", "seed"]);
        crate::write_file(repo.join("keep.md"), "EDITED\n").unwrap();
        std::fs::remove_file(repo.join("drop.md")).unwrap();
        let snap = vault_snap(repo).unwrap().unwrap();
        git_must(repo, &["checkout", "--", "keep.md", "drop.md"]);
        assert_eq!(
            std::fs::read_to_string(repo.join("keep.md")).unwrap(),
            "base\n"
        );
        assert!(repo.join("drop.md").is_file());
        assert!(matches!(
            vault_plan(repo, &snap).unwrap(),
            VaultPlan::Restore { .. }
        ));
        ensure_vault(repo, Some(&snap)).unwrap();
        assert_eq!(
            std::fs::read_to_string(repo.join("keep.md")).unwrap(),
            "EDITED\n"
        );
        assert!(!repo.join("drop.md").exists());
        let cached = git(repo, &["diff", "--cached", "--name-only", "-z"]);
        assert!(
            String::from_utf8_lossy(&cached.stdout).is_empty(),
            "deletion was staged: {}",
            String::from_utf8_lossy(&cached.stdout)
        );
        let unstaged = git(repo, &["diff", "--name-only", "-z"]);
        let unstaged = String::from_utf8_lossy(&unstaged.stdout);
        assert!(unstaged.contains("keep.md"), "{unstaged}");
        assert!(unstaged.contains("drop.md"), "{unstaged}");
    }

    /// Belt-and-braces: `drop_autostash` keeps an autostash whose `S^2`
    /// staged index state differs from the current index, and drops it once
    /// both index and work tree match.
    #[test]
    fn a_recovered_autostash_is_kept_when_staged_index_differs() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        git_must(repo, &["init", "-q", "-b", "main"]);
        seat_config(repo);
        crate::write_file(repo.join("note.md"), "v1\n").unwrap();
        git_must(repo, &["add", "note.md"]);
        git_must(repo, &["commit", "-q", "-m", "seed"]);
        crate::write_file(repo.join("note.md"), "v2\n").unwrap();
        git_must(repo, &["add", "note.md"]);
        let snap = vault_snap(repo).unwrap().unwrap();
        git_must(
            repo,
            &[
                "stash",
                "store",
                "-q",
                "-m",
                "On main: autostash",
                &snap.commit,
            ],
        );
        git_must(repo, &["reset", "-q", "HEAD", "--", "note.md"]);
        ensure_vault(repo, Some(&snap)).unwrap();
        assert!(
            stash_hashes(repo).contains(snap.commit.trim()),
            "autostash with unapplied S^2 was dropped"
        );
        git_must(repo, &["add", "note.md"]);
        ensure_vault(repo, Some(&snap)).unwrap();
        assert!(
            !stash_hashes(repo).contains(snap.commit.trim()),
            "autostash stayed after index and worktree both matched"
        );
    }

    /// `push_checkout` and `publish` serialize behind the same common-dir
    /// publication lock as `publish_explicit`.
    #[test]
    fn push_checkout_and_publish_wait_on_the_publication_lock() {
        let _env = crate::test_env_lock();
        let (_dir, repo) = one_commit_on_main();
        let holder = crate::hold_publication_by(&repo, None).unwrap();

        let started = Instant::now();
        let err = {
            let _deadline = PushDeadline::arm(started + Duration::from_millis(120));
            push_checkout(&repo).unwrap_err()
        };
        assert!(crate::call_deadline::stalled(&err), "{err}");
        assert!(
            started.elapsed() >= Duration::from_millis(80),
            "push_checkout did not wait on publication lock: {:?}",
            started.elapsed()
        );

        let started = Instant::now();
        let err = {
            let _deadline = PushDeadline::arm(started + Duration::from_millis(120));
            publish(&repo).unwrap_err()
        };
        assert!(crate::call_deadline::stalled(&err), "{err}");
        assert!(
            started.elapsed() >= Duration::from_millis(80),
            "publish did not wait on publication lock: {:?}",
            started.elapsed()
        );
        drop(holder);
    }

    /// A failed `git rebase --abort` is named in the error.
    /// A second cleanup leaves the text unchanged, and a clean checkout adds
    /// nothing.
    #[test]
    fn a_failed_abort_is_named_in_the_push_error() {
        // The locale test puts a fake `git` first on `PATH`. Hold the read
        // lock so this test runs after that `PATH` is restored.
        let _env_read = crate::test_env_read_lock();
        // Set up `repo` as the helper above does, with one commit on `main`.
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        let run = |args: &[&str]| {
            let out = crate::git_at(repo).args(args).output().unwrap();
            assert!(
                out.status.success(),
                "git {args:?}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        };
        run(&["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.email", "seat@example.invalid"),
            ("user.name", "seat"),
            ("commit.gpgsign", "false"),
        ] {
            run(&["config", key, value]);
        }
        crate::write_file(repo.join("issues.org"), "#+TITLE: probe\n").unwrap();
        run(&["add", "issues.org"]);
        run(&["commit", "-q", "-m", "seed"]);
        assert_eq!(leave_clean(repo), None);
        std::fs::create_dir(repo.join(".git/rebase-merge")).unwrap();
        let err = with_cleanup(repo, "push refused".to_string());
        assert!(
            err.starts_with("push refused; git rebase --abort failed: "),
            "{err}"
        );
        assert_eq!(with_cleanup(repo, err.clone()), err);
    }

    /// A stalled setup in `push_checkout` aborts a rebase in progress.
    /// A stand-in stalls `git config`, so setup returns before the loop.
    #[test]
    fn a_stalled_push_checkout_setup_aborts_a_rebase_in_progress() {
        let _env = crate::test_env_lock();
        let dir = conflicted_rebase();
        let repo = dir.path().join("work");
        assert!(rebase_in_progress(&repo));
        let bin = git_that_stalls_on_config(dir.path());
        let old = std::env::var("PATH").unwrap_or_default();
        let joined = format!("{}:{old}", bin.display());
        std::env::set_var("PATH", joined);
        let until = Instant::now() + Duration::from_secs(2);
        let deadline = PushDeadline::arm(until);
        let err = push_checkout(&repo).unwrap_err();
        drop(deadline);
        assert!(crate::call_deadline::stalled(&err), "{err}");
        assert!(!rebase_in_progress(&repo), "{err}");
        assert!(!merge_in_progress(&repo), "{err}");
    }

    /// A stalled setup in `publish` aborts a rebase in progress.
    /// A stand-in stalls `git config`, so setup returns before the loop.
    #[test]
    fn a_stalled_publish_setup_aborts_a_rebase_in_progress() {
        let _env = crate::test_env_lock();
        let dir = conflicted_rebase();
        let repo = dir.path().join("work");
        assert!(rebase_in_progress(&repo));
        let bin = git_that_stalls_on_config(dir.path());
        let old = std::env::var("PATH").unwrap_or_default();
        let joined = format!("{}:{old}", bin.display());
        std::env::set_var("PATH", joined);
        let until = Instant::now() + Duration::from_secs(2);
        let deadline = PushDeadline::arm(until);
        let err = publish(&repo).unwrap_err();
        drop(deadline);
        assert!(crate::call_deadline::stalled(&err), "{err}");
        assert!(!rebase_in_progress(&repo), "{err}");
        assert!(!merge_in_progress(&repo), "{err}");
    }

    /// A stalled `push_checkout` setup leaves another holder's rebase.
    /// The deadline is still ahead, so the miss is in `prepare_tracker`.
    #[test]
    fn a_stalled_push_checkout_setup_leaves_another_holders_rebase() {
        let _env = crate::test_env_lock();
        let dir = conflicted_rebase();
        let repo = dir.path().join("work");
        assert!(rebase_in_progress(&repo));
        let holder = crate::tracker_commit_lock(&repo);
        let until = Instant::now() + Duration::from_secs(2);
        let deadline = PushDeadline::arm(until);
        let started = Instant::now();
        let err = push_checkout(&repo).unwrap_err();
        let took = started.elapsed();
        drop(deadline);
        assert!(
            took >= Duration::from_millis(500),
            "returned in {took:?}: {err}"
        );
        assert!(crate::call_deadline::stalled(&err), "{err}");
        assert!(rebase_in_progress(&repo), "{err}");
        drop(holder);
    }

    /// A failed fetch names a failed `git rebase --abort`.
    #[test]
    fn a_failed_fetch_names_a_failed_rebase_abort() {
        let _env = crate::test_env_lock();
        let (dir, repo) = one_commit_on_main();
        let missing = dir.path().join("missing.git");
        let missing_s = missing.display().to_string();
        let added = crate::git_at(&repo)
            .args(["remote", "add", "origin", &missing_s])
            .output()
            .unwrap();
        assert!(
            added.status.success(),
            "git remote add: {}",
            String::from_utf8_lossy(&added.stderr)
        );
        std::fs::create_dir(repo.join(".git/rebase-merge")).unwrap();
        let err = integrate_from(&repo, "origin", "origin/main").unwrap_err();
        assert!(not_reached(&err).is_some(), "{err}");
        assert!(err.contains("; git rebase --abort failed: "), "{err}");
    }

    /// A failed fetch keeps the `fetch failed:` prefix with the abort line.
    #[test]
    fn a_failed_fetch_keeps_the_fetch_failed_prefix_with_the_abort_line() {
        let _env = crate::test_env_lock();
        let (dir, repo) = one_commit_on_main();
        let bare = dir.path().join("origin.git");
        let bare_s = bare.display().to_string();
        let made = crate::git_cmd()
            .args(["init", "-q", "--bare", "-b", "main", &bare_s])
            .output()
            .unwrap();
        assert!(
            made.status.success(),
            "git init --bare: {}",
            String::from_utf8_lossy(&made.stderr)
        );
        let added = crate::git_at(&repo)
            .args(["remote", "add", "origin", &bare_s])
            .output()
            .unwrap();
        assert!(
            added.status.success(),
            "git remote add: {}",
            String::from_utf8_lossy(&added.stderr)
        );
        let spec = "+refs/heads/nope:refs/remotes/origin/nope";
        let set = crate::git_at(&repo)
            .args(["config", "remote.origin.fetch", spec])
            .output()
            .unwrap();
        assert!(
            set.status.success(),
            "git config fetch: {}",
            String::from_utf8_lossy(&set.stderr)
        );
        std::fs::create_dir(repo.join(".git/rebase-merge")).unwrap();
        let err = integrate_from(&repo, "origin", "origin/main").unwrap_err();
        assert!(err.starts_with("fetch failed: "), "{err}");
        assert!(err.contains("; git rebase --abort failed: "), "{err}");
    }

    fn git_that_stalls_on_config(dir: &std::path::Path) -> PathBuf {
        let bin = dir.join("bin");
        std::fs::create_dir(&bin).unwrap();
        let body = concat!(
            "#!/bin/sh\n",
            "real=/usr/bin/git\n",
            "prev=\n",
            "for arg in \"$@\"; do\n",
            "  case \"$prev\" in\n",
            "    -C|-c) prev=; continue ;;\n",
            "  esac\n",
            "  case \"$arg\" in\n",
            "    -C|-c) prev=$arg; continue ;;\n",
            "    config)\n",
            "      sleep 30\n",
            "      echo stand-in >&2\n",
            "      exit 1\n",
            "      ;;\n",
            "    *) exec \"$real\" \"$@\" ;;\n",
            "  esac\n",
            "done\n",
            "exec \"$real\" \"$@\"\n",
        );
        crate::install_executable(&bin.join("git"), body).unwrap();
        bin
    }

    fn one_commit_on_main() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("work");
        std::fs::create_dir(&repo).unwrap();
        let run = |args: &[&str]| {
            let out = crate::git_at(&repo).args(args).output().unwrap();
            assert!(
                out.status.success(),
                "git {args:?}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        };
        run(&["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.email", "seat@example.invalid"),
            ("user.name", "seat"),
            ("commit.gpgsign", "false"),
            ("core.hooksPath", "/dev/null"),
        ] {
            run(&["config", key, value]);
        }
        let page = repo.join("issues.org");
        crate::write_file(&page, "#+TITLE: probe\n").unwrap();
        run(&["add", "issues.org"]);
        run(&["commit", "-q", "-m", "seed"]);
        (dir, repo)
    }

    #[test]
    fn only_a_transport_or_sign_in_failure_is_a_remote_not_reached() {
        let _env_read = crate::test_env_read_lock();
        use std::os::unix::process::ExitStatusExt;
        let died = ExitStatus::from_raw(GIT_DIED << 8);
        let refused = ExitStatus::from_raw(1 << 8);
        let missing_ref = "fatal: couldn't find remote ref refs/heads/main\n";
        let no_sign_in = "fatal: Authentication failed for 'https://example.invalid/t.git/'\n";
        assert!(!unreached(died, missing_ref));
        assert!(unreached(died, no_sign_in));
        assert!(!unreached(refused, no_sign_in));
    }

    #[test]
    fn a_union_keeps_both_headings_keyed_by_id() {
        let _env_read = crate::test_env_read_lock();
        let preamble = "#+TITLE: probe\n#+TODO: TODO | DONE\n\n";
        let seed = heading("seed", "Seed");
        let ours = format!("{preamble}{seed}{}", heading("from-a", "From A"));
        let theirs = format!("{preamble}{seed}{}", heading("from-b", "From B"));
        let union = union_org(&ours, &theirs);
        assert!(union.contains(":ID:         seed"), "{union}");
        assert!(union.contains(":ID:         from-a"), "{union}");
        assert!(union.contains(":ID:         from-b"), "{union}");
        assert_eq!(union.matches("* TODO").count(), 3, "{union}");
        let again = union_org(&union, &ours);
        assert_eq!(again.matches("* TODO").count(), 3, "{again}");
    }

    #[test]
    fn two_notes_on_one_issue_merge_by_field() {
        let _env_read = crate::test_env_read_lock();
        let head = "#+VISSUE: 1\n#+TODO: TODO STARTED | DONE\n\n";
        let issue = |log: &str| {
            format!("* TODO [#A] Work\n:PROPERTIES:\n:ID:       acme-1a2b\n:END:\n:LOGBOOK:\n{log}:END:\n")
        };
        let n0 = "- Note: \"started\" [2026-09-20 Sun 10:00]\n";
        let na = "- Note: \"ours saw the build go green\" [2026-09-27 Sun 11:00]\n";
        let nb = "- Note: \"theirs filed the log\" [2026-09-27 Sun 12:00]\n";
        let merged = field_merge(
            &format!("{head}{}", issue(n0)),
            &format!("{head}{}", issue(&format!("{na}{n0}"))),
            &format!("{head}{}", issue(&format!("{nb}{n0}"))),
        )
        .unwrap();
        assert!(merged.contains("ours saw the build go green"), "{merged}");
        assert!(merged.contains("theirs filed the log"), "{merged}");
        assert_eq!(merged.matches("* TODO").count(), 1, "{merged}");
        assert!(!merged.contains("<<<<<<<"), "{merged}");
    }

    #[test]
    fn the_push_does_not_force() {
        let _env_read = crate::test_env_read_lock();
        let args = push_args_explicit("origin", "main");
        assert!(
            !args
                .iter()
                .any(|arg| arg == "--force" || arg == "-f" || arg.contains("force")),
            "{args:?}"
        );
        assert_eq!(
            args.last().map(String::as_str),
            Some("HEAD:refs/heads/main"),
            "{args:?}"
        );
    }

    #[test]
    fn the_same_id_keeps_lines_from_both_sides() {
        let _env_read = crate::test_env_read_lock();
        let ours = "\
* STARTED [#C] Seed
:PROPERTIES:
:ID:         seed
:CLAIMED_BY: a@box
:END:
note from a
";
        let theirs = "\
* STARTED [#C] Seed
:PROPERTIES:
:ID:         seed
:CLAIMED_BY: b@box
:END:
note from b
";
        let union = union_org(ours, theirs);
        assert_eq!(union.matches("* STARTED").count(), 1, "{union}");
        assert!(union.contains("a@box"), "{union}");
        assert!(union.contains("b@box"), "{union}");
        assert!(union.contains("note from a"), "{union}");
        assert!(union.contains("note from b"), "{union}");
    }

    #[test]
    fn a_non_fast_forward_is_the_rejection_that_retries() {
        let _env_read = crate::test_env_read_lock();
        assert!(rejected(
            " ! [rejected] main -> main (non-fast-forward)\nfatal: failed to push some refs"
        ));
        assert!(rejected(
            "Updates were rejected because the tip of your current branch is behind"
        ));
        assert!(!rejected(
            "fatal: 'origin' does not appear to be a git repository"
        ));
    }

    /// A seat locale that is not English still yields the English text
    /// `unreached` matches. The stand-in git prints a French host failure
    /// unless `LC_ALL` is `C`, which is what the git child sets.
    #[test]
    fn a_non_english_locale_still_matches_english_git_text() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        let git_bin = bin.join("git");
        crate::install_executable(
            &git_bin,
            "#!/bin/sh\n\
             if [ \"$LC_ALL\" = C ]; then\n\
               echo 'fatal: Could not resolve host: example.invalid' >&2\n\
             else\n\
               echo \"fatal: impossible de résoudre l'hôte: example.invalid\" >&2\n\
             fi\n\
             exit 128\n",
        )
        .unwrap();
        let _env = crate::test_env_lock();
        let path = std::env::var("PATH").unwrap_or_default();
        std::env::set_var("PATH", format!("{}:{path}", bin.display()));
        std::env::set_var("LC_ALL", "fr_FR.UTF-8");
        std::env::set_var("LANG", "fr_FR.UTF-8");
        std::env::set_var("LANGUAGE", "fr");
        let out = git(dir.path(), &["push", "origin", "HEAD"]);
        let said = output_text(&out);
        assert!(
            unreached(out.status, &said),
            "english host failure was not recognised: {said}"
        );
    }

    #[test]
    fn two_clones_race_and_both_headings_land() {
        let _env_read = crate::test_env_read_lock();
        // The locale test puts a fake git first on PATH. This race needs
        // the real git, so it waits until that test has put PATH back.
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let origin = dir.path().join("origin.git");
        let a = dir.path().join("a");
        let b = dir.path().join("b");
        let run = |cwd: &Path, args: &[&str]| {
            let out = crate::git_at(cwd)
                .args(args)
                .env("GIT_TERMINAL_PROMPT", "0")
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "git {args:?} in {}: {}",
                cwd.display(),
                String::from_utf8_lossy(&out.stderr)
            );
        };
        run(
            dir.path(),
            &[
                "init",
                "-q",
                "--bare",
                "-b",
                "main",
                origin.to_str().unwrap(),
            ],
        );
        run(&origin, &["config", "receive.denyNonFastForwards", "true"]);
        run(
            dir.path(),
            &["clone", "-q", origin.to_str().unwrap(), a.to_str().unwrap()],
        );
        for (key, value) in [
            ("user.email", "seat@example.invalid"),
            ("user.name", "seat"),
            ("core.hooksPath", "/dev/null"),
            ("commit.gpgsign", "false"),
        ] {
            run(&a, &["config", key, value]);
        }
        let preamble = "#+TITLE: probe\n\n";
        let seed = heading("seed", "Seed");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(a.join("issues.org"), format!("{preamble}{seed}")).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            a.join(".gitattributes"),
            "*.org merge=union\n.ljos/atoms/* merge=ljos-atoms\n",
        )
        .unwrap();
        run(&a, &["add", "issues.org", ".gitattributes"]);
        run(&a, &["commit", "-q", "-m", "seed"]);
        run(&a, &["push", "-q", "-u", "origin", "HEAD"]);
        run(
            dir.path(),
            &["clone", "-q", origin.to_str().unwrap(), b.to_str().unwrap()],
        );
        for (key, value) in [
            ("user.email", "seat@example.invalid"),
            ("user.name", "seat"),
            ("core.hooksPath", "/dev/null"),
            ("commit.gpgsign", "false"),
        ] {
            run(&b, &["config", key, value]);
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            a.join("issues.org"),
            format!("{preamble}{seed}{}", heading("from-a", "From A")),
        )
        .unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            b.join("issues.org"),
            format!("{preamble}{seed}{}", heading("from-b", "From B")),
        )
        .unwrap();
        run(&a, &["add", "issues.org"]);
        run(&a, &["commit", "-q", "-m", "from a"]);
        run(&b, &["add", "issues.org"]);
        run(&b, &["commit", "-q", "-m", "from b"]);
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let left = {
            let barrier = barrier.clone();
            let a = a.clone();
            std::thread::spawn(move || {
                barrier.wait();
                push_checkout(&a)
            })
        };
        let right = std::thread::spawn(move || {
            barrier.wait();
            push_checkout(&b)
        });
        let left = left.join().unwrap();
        let right = right.join().unwrap();
        assert!(left.is_ok(), "clone a: {left:?}");
        assert!(right.is_ok(), "clone b: {right:?}");
        let shown = crate::git_cmd()
            .arg("-C")
            .arg(&origin)
            .args(["show", "HEAD:issues.org"])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&shown.stdout);
        assert!(text.contains(":ID:         from-a"), "{text}");
        assert!(text.contains(":ID:         from-b"), "{text}");
        assert!(text.contains(":ID:         seed"), "{text}");
        assert!(!text.contains("<<<<<<<"), "{text}");
    }

    #[test]
    fn duplicate_ids_fold_into_one_heading() {
        let _env_read = crate::test_env_read_lock();
        let text = "\
* TODO [#C] One
:PROPERTIES:
:ID:         same
:END:
body a
* TODO [#C] One
:PROPERTIES:
:ID:         same
:END:
body b
";
        let folded = fold_org_text(text);
        assert_eq!(folded.matches("* TODO").count(), 1, "{folded}");
        assert!(folded.contains("body a"), "{folded}");
        assert!(folded.contains("body b"), "{folded}");
        let plain = "* TODO [#C] Only\n:PROPERTIES:\n:ID:         only\n:END:\n";
        assert_eq!(fold_org_text(plain), plain);
    }

    /// A per-issue file of a split board is a heading and records. A
    /// replace record renders the heading again, `:ID:` and all, and a
    /// fold would merge the two and break the record framing.
    #[test]
    fn a_ledger_file_with_a_replace_record_is_not_folded() {
        let _env_read = crate::test_env_read_lock();
        let heading = "* TODO [#C] One\n:PROPERTIES:\n:ID:         same\n:END:\nbody b\n";
        let text = format!(
            "#+VISSUE_LEDGER:\n#+VISSUE_LINES: 3 7\n* TODO [#C] One\n:PROPERTIES:\n:ID:         same\n:END:\nbody a\n#+VISSUE_LEDGER_LOG:\n%% replace {}\n{heading}\n",
            heading.len()
        );
        assert_eq!(fold_org_text(&text), text);
    }

    #[test]
    fn prepare_writes_the_attributes_and_the_driver_once() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let previous = std::env::var_os("LJOS_ATOMS_DRIVER");
        unsafe { std::env::remove_var("LJOS_ATOMS_DRIVER") };
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let run = |args: &[&str]| {
            let out = crate::git_cmd()
                .arg("-C")
                .arg(root)
                .args(args)
                .env("GIT_TERMINAL_PROMPT", "0")
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "git {args:?}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        };
        prepare_tracker(root, true, false).unwrap();
        run(&["config", "user.email", "seat@example.invalid"]);
        run(&["config", "user.name", "seat"]);
        run(&["config", "commit.gpgsign", "false"]);
        prepare_tracker(root, true, true).unwrap();
        prepare_tracker(root, false, true).unwrap();
        let attrs = std::fs::read_to_string(root.join(".gitattributes")).unwrap();
        assert_eq!(
            attrs
                .lines()
                .filter(|line| line.trim() == "*.org merge=ljos-org")
                .count(),
            1,
            "{attrs}"
        );
        assert_eq!(
            attrs
                .lines()
                .filter(|line| line.trim() == ".ljos/atoms/* merge=ljos-atoms")
                .count(),
            1,
            "{attrs}"
        );
        let driver = crate::git_cmd()
            .arg("-C")
            .arg(root)
            .args(["config", "--local", "--get", "merge.ljos-atoms.driver"])
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&driver.stdout).trim(),
            "ljos merge-atoms %A %P"
        );
        let name = crate::git_cmd()
            .arg("-C")
            .arg(root)
            .args(["config", "--local", "--get", "merge.ljos-atoms.name"])
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&name.stdout).trim(),
            "re-export local atoms"
        );
        let count = crate::git_cmd()
            .arg("-C")
            .arg(root)
            .args(["rev-list", "--count", "HEAD"])
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&count.stdout).trim(), "1");
        unsafe {
            match previous {
                Some(value) => std::env::set_var("LJOS_ATOMS_DRIVER", value),
                None => std::env::remove_var("LJOS_ATOMS_DRIVER"),
            }
        }
    }

    #[test]
    fn prepare_tracker_inits_the_nested_tracker_not_the_enclosing_checkout() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let outer = dir.path().join("repo");
        let nested = outer.join("target/tracker-home");
        std::fs::create_dir_all(&outer).unwrap();
        std::fs::create_dir_all(&nested).unwrap();
        let run_outer = |args: &[&str]| {
            let out = crate::git_cmd()
                .arg("-C")
                .arg(&outer)
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "git {args:?}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        run_outer(&["init", "-q", "-b", "main"]);
        run_outer(&["config", "user.email", "seat@example.invalid"]);
        run_outer(&["config", "user.name", "seat"]);
        run_outer(&["config", "core.hooksPath", "/dev/null"]);
        let config_get = |key: &str| -> String {
            let out = crate::git_cmd()
                .arg("-C")
                .arg(&outer)
                .args(["config", "--local", "--get", key])
                .output()
                .unwrap();
            if out.status.success() {
                String::from_utf8_lossy(&out.stdout).trim().to_string()
            } else {
                String::new()
            }
        };
        let before_exclude =
            std::fs::read_to_string(outer.join(".git/info/exclude")).unwrap_or_default();
        let before_driver = config_get("merge.ljos-atoms.driver");

        prepare_tracker(&nested, true, false).unwrap();
        let _held = crate::tracker_commit_lock(&nested);

        let top_nested = crate::git_cmd()
            .arg("-C")
            .arg(&nested)
            .args(["rev-parse", "--show-toplevel"])
            .output()
            .unwrap();
        assert!(
            top_nested.status.success(),
            "nested rev-parse failed: {}",
            String::from_utf8_lossy(&top_nested.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&top_nested.stdout).trim(),
            nested.display().to_string()
        );
        assert!(
            nested.join(".gitattributes").is_file(),
            "nested tracker owns attributes"
        );
        assert!(
            nested.join(crate::TRACKER_LOCK).is_file(),
            "nested tracker owns the commit lock"
        );
        assert!(
            !outer.join(crate::TRACKER_LOCK).exists(),
            "enclosing checkout gained no lock"
        );
        let after_exclude =
            std::fs::read_to_string(outer.join(".git/info/exclude")).unwrap_or_default();
        assert_eq!(
            after_exclude, before_exclude,
            "enclosing checkout exclude changed"
        );
        let after_driver = config_get("merge.ljos-atoms.driver");
        assert_eq!(
            after_driver, before_driver,
            "enclosing checkout gained a merge driver"
        );
    }

    #[test]
    fn prepare_tracker_does_not_retarget_to_exported_git_dir() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let bare = dir.path().join("dots.git");
        let home = dir.path().join("home");
        let tracker = dir.path().join("tracker");
        std::fs::create_dir_all(&home).unwrap();
        let init = crate::git_cmd()
            .args(["init", "-q", "--bare"])
            .arg(&bare)
            .output()
            .unwrap();
        assert!(
            init.status.success(),
            "bare init: {}",
            String::from_utf8_lossy(&init.stderr)
        );

        let git_bare = |args: &[&str]| -> String {
            let out = crate::git_cmd()
                .arg("--git-dir")
                .arg(&bare)
                .args(args)
                .output()
                .unwrap();
            if out.status.success() {
                String::from_utf8_lossy(&out.stdout).trim().to_string()
            } else {
                String::new()
            }
        };

        let before_bare = git_bare(&["config", "--get", "core.bare"]);
        let before_worktree = git_bare(&["config", "--get", "core.worktree"]);
        let before_driver = git_bare(&["config", "--get", "merge.ljos-atoms.driver"]);
        let old_git_dir = std::env::var_os("GIT_DIR");
        let old_git_work_tree = std::env::var_os("GIT_WORK_TREE");
        unsafe {
            std::env::set_var("GIT_DIR", &bare);
            std::env::set_var("GIT_WORK_TREE", &home);
        }
        prepare_tracker(&tracker, true, false).unwrap();
        unsafe {
            match old_git_dir {
                Some(value) => std::env::set_var("GIT_DIR", value),
                None => std::env::remove_var("GIT_DIR"),
            }
            match old_git_work_tree {
                Some(value) => std::env::set_var("GIT_WORK_TREE", value),
                None => std::env::remove_var("GIT_WORK_TREE"),
            }
        }

        let top = crate::git_cmd()
            .arg("-C")
            .arg(&tracker)
            .args(["rev-parse", "--show-toplevel"])
            .output()
            .unwrap();
        assert!(top.status.success(), "tracker rev-parse failed");
        assert_eq!(
            String::from_utf8_lossy(&top.stdout).trim(),
            tracker.display().to_string()
        );
        assert_eq!(git_bare(&["config", "--get", "core.bare"]), before_bare);
        assert_eq!(
            git_bare(&["config", "--get", "core.worktree"]),
            before_worktree
        );
        assert_eq!(
            git_bare(&["config", "--get", "merge.ljos-atoms.driver"]),
            before_driver
        );
    }

    /// The locale test puts a stand-in git first on `PATH` and a French
    /// locale on the process. This init waits for that stand-in to leave,
    /// or `git init` runs it and exits with the French host line.
    #[test]
    fn the_atoms_driver_stops_before_the_pack_when_the_tracker_has_no_scope() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let out = crate::git_at(root)
            .args(["init", "-q", "-b", "main"])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let host = crate::sync::host();
        let rel = format!(".ljos/atoms/{host}.digest");
        std::fs::create_dir_all(root.join(".ljos/atoms")).unwrap();
        let current = root.join(".ljos/atoms").join(format!("{host}.digest"));
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&current, "local\n").unwrap();
        let err = merge_atoms_driver(&current, &rel).unwrap_err();
        assert!(err.contains("names no scope"), "{err}");
        assert_eq!(std::fs::read_to_string(&current).unwrap(), "local\n");
        let other = merge_atoms_driver(&current, ".ljos/atoms/otherhost.digest").unwrap_err();
        assert!(other.contains("another machine"), "{other}");
    }

    #[test]
    fn three_clones_race_and_atoms_are_reexported() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let origin = dir.path().join("origin.git");
        let host = crate::sync::host();
        let digest = format!(".ljos/atoms/{host}.digest");
        let age = format!(".ljos/atoms/{host}.jsonl.age");
        let script = dir.path().join("atoms-driver");
        crate::install_executable(
            &script,
            "#!/bin/sh\nprintf 're-exported %s\\n' \"$2\" > \"$1\"\nexit 0\n",
        )
        .unwrap();
        let driver = format!("{} %A %P", script.display());
        let previous = std::env::var_os("LJOS_ATOMS_DRIVER");
        unsafe { std::env::set_var("LJOS_ATOMS_DRIVER", &driver) };
        let run = |cwd: &Path, args: &[&str]| {
            let out = crate::git_cmd()
                .arg("-C")
                .arg(cwd)
                .args(args)
                .env("GIT_TERMINAL_PROMPT", "0")
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "git {args:?} in {}: {}",
                cwd.display(),
                String::from_utf8_lossy(&out.stderr)
            );
        };
        run(
            dir.path(),
            &[
                "init",
                "-q",
                "--bare",
                "-b",
                "main",
                origin.to_str().unwrap(),
            ],
        );
        run(&origin, &["config", "receive.denyNonFastForwards", "true"]);
        let clones: Vec<PathBuf> = ["a", "b", "c"]
            .into_iter()
            .map(|name| dir.path().join(name))
            .collect();
        run(
            dir.path(),
            &[
                "clone",
                "-q",
                origin.to_str().unwrap(),
                clones[0].to_str().unwrap(),
            ],
        );
        configure(&clones[0]);
        let preamble = "#+TITLE: probe\n\n";
        let seed = heading("seed", "Seed");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(clones[0].join("issues.org"), format!("{preamble}{seed}")).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            clones[0].join(".gitattributes"),
            "*.org merge=union\n.ljos/atoms/* merge=ljos-atoms\n",
        )
        .unwrap();
        std::fs::create_dir_all(clones[0].join(".ljos/atoms")).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(clones[0].join(&digest), "base\n").unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(clones[0].join(&age), "base\n").unwrap();
        run(
            &clones[0],
            &["add", "issues.org", ".gitattributes", ".ljos/atoms"],
        );
        run(&clones[0], &["commit", "-q", "-m", "seed"]);
        run(&clones[0], &["push", "-q", "-u", "origin", "HEAD"]);
        for clone in &clones[1..] {
            run(
                dir.path(),
                &[
                    "clone",
                    "-q",
                    origin.to_str().unwrap(),
                    clone.to_str().unwrap(),
                ],
            );
            configure(clone);
        }
        for (clone, id) in clones.iter().zip(["from-a", "from-b", "from-c"]) {
            #[expect(
                clippy::disallowed_methods,
                reason = "writes a file that is not a git hook"
            )]
            std::fs::write(
                clone.join("issues.org"),
                format!("{preamble}{seed}{}", heading(id, id)),
            )
            .unwrap();
            #[expect(
                clippy::disallowed_methods,
                reason = "writes a file that is not a git hook"
            )]
            std::fs::write(clone.join(&digest), format!("side-{id}\n")).unwrap();
            #[expect(
                clippy::disallowed_methods,
                reason = "writes a file that is not a git hook"
            )]
            std::fs::write(clone.join(&age), format!("side-{id}\n")).unwrap();
            run(clone, &["add", "issues.org", ".ljos/atoms"]);
            run(clone, &["commit", "-q", "-m", id]);
        }
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(3));
        let mut joins = Vec::new();
        for clone in clones {
            let barrier = barrier.clone();
            joins.push(std::thread::spawn(move || {
                barrier.wait();
                push_checkout(&clone)
            }));
        }
        let results: Vec<_> = joins.into_iter().map(|j| j.join().unwrap()).collect();
        unsafe {
            match previous {
                Some(value) => std::env::set_var("LJOS_ATOMS_DRIVER", value),
                None => std::env::remove_var("LJOS_ATOMS_DRIVER"),
            }
        }
        for (i, result) in results.iter().enumerate() {
            assert!(result.is_ok(), "clone {i}: {result:?}");
        }
        let shown = |spec: &str| {
            let out = crate::git_cmd()
                .arg("-C")
                .arg(&origin)
                .args(["show", &format!("HEAD:{spec}")])
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8_lossy(&out.stdout).into_owned()
        };
        let text = shown("issues.org");
        assert!(text.contains(":ID:         seed"), "{text}");
        assert!(text.contains(":ID:         from-a"), "{text}");
        assert!(text.contains(":ID:         from-b"), "{text}");
        assert!(text.contains(":ID:         from-c"), "{text}");
        assert!(!text.contains("<<<<<<<"), "{text}");
        for spec in [&digest, &age] {
            let body = shown(spec);
            assert!(body.contains("re-exported"), "{spec}: {body}");
            assert!(body.contains(spec), "{spec}: {body}");
            assert!(!body.contains("side-"), "{spec}: {body}");
            assert!(!body.contains("<<<<<<<"), "{spec}: {body}");
        }

        fn configure(dir: &Path) {
            for (key, value) in [
                ("user.email", "seat@example.invalid"),
                ("user.name", "seat"),
                ("core.hooksPath", "/dev/null"),
                ("commit.gpgsign", "false"),
            ] {
                let out = crate::git_cmd()
                    .arg("-C")
                    .arg(dir)
                    .args(["config", key, value])
                    .output()
                    .unwrap();
                assert!(
                    out.status.success(),
                    "{}",
                    String::from_utf8_lossy(&out.stderr)
                );
            }
        }
    }

    #[test]
    fn a_rebase_conflict_merges_and_reexports_atoms() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let origin = dir.path().join("origin.git");
        let a = dir.path().join("a");
        let b = dir.path().join("b");
        let count = dir.path().join("driver-count");
        let host = crate::sync::host();
        let digest = format!(".ljos/atoms/{host}.digest");
        let script = dir.path().join("atoms-driver");
        crate::install_executable(
            &script,
            format!(
                "#!/bin/sh\nf='{}'\nn=0\nif [ -f \"$f\" ]; then n=$(cat \"$f\"); fi\nn=$((n + 1))\nprintf '%s\\n' \"$n\" > \"$f\"\nif [ \"$n\" -eq 1 ]; then exit 1; fi\nprintf 're-exported %s\\n' \"$2\" > \"$1\"\nexit 0\n",
                count.display()
            ),
        )
        .unwrap();
        let driver = format!("{} %A %P", script.display());
        let previous = std::env::var_os("LJOS_ATOMS_DRIVER");
        unsafe { std::env::set_var("LJOS_ATOMS_DRIVER", &driver) };
        let run = |cwd: &Path, args: &[&str]| {
            let out = crate::git_cmd()
                .arg("-C")
                .arg(cwd)
                .args(args)
                .env("GIT_TERMINAL_PROMPT", "0")
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "git {args:?} in {}: {}",
                cwd.display(),
                String::from_utf8_lossy(&out.stderr)
            );
        };
        run(
            dir.path(),
            &[
                "init",
                "-q",
                "--bare",
                "-b",
                "main",
                origin.to_str().unwrap(),
            ],
        );
        run(&origin, &["config", "receive.denyNonFastForwards", "true"]);
        run(
            dir.path(),
            &["clone", "-q", origin.to_str().unwrap(), a.to_str().unwrap()],
        );
        for (key, value) in [
            ("user.email", "seat@example.invalid"),
            ("user.name", "seat"),
            ("core.hooksPath", "/dev/null"),
            ("commit.gpgsign", "false"),
        ] {
            run(&a, &["config", key, value]);
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            a.join(".gitattributes"),
            "*.org merge=union\n.ljos/atoms/* merge=ljos-atoms\n",
        )
        .unwrap();
        std::fs::create_dir_all(a.join(".ljos/atoms")).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(a.join(&digest), "base\n").unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(a.join("issues.org"), heading("seed", "Seed")).unwrap();
        run(&a, &["add", ".gitattributes", "issues.org", ".ljos/atoms"]);
        run(&a, &["commit", "-q", "-m", "seed"]);
        run(&a, &["push", "-q", "-u", "origin", "HEAD"]);
        run(
            dir.path(),
            &["clone", "-q", origin.to_str().unwrap(), b.to_str().unwrap()],
        );
        for (key, value) in [
            ("user.email", "seat@example.invalid"),
            ("user.name", "seat"),
            ("core.hooksPath", "/dev/null"),
            ("commit.gpgsign", "false"),
        ] {
            run(&b, &["config", key, value]);
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(a.join(&digest), "side-a\n").unwrap();
        run(&a, &["add", ".ljos/atoms"]);
        run(&a, &["commit", "-q", "-m", "from a"]);
        run(&a, &["push", "-q"]);
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(b.join(&digest), "side-b\n").unwrap();
        run(&b, &["add", ".ljos/atoms"]);
        run(&b, &["commit", "-q", "-m", "from b"]);
        let pushed = push_checkout(&b);
        unsafe {
            match previous {
                Some(value) => std::env::set_var("LJOS_ATOMS_DRIVER", value),
                None => std::env::remove_var("LJOS_ATOMS_DRIVER"),
            }
        }
        assert!(pushed.is_ok(), "{pushed:?}");
        let body = crate::git_cmd()
            .arg("-C")
            .arg(&origin)
            .args(["show", &format!("HEAD:{digest}")])
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&body.stdout);
        assert!(text.contains("re-exported"), "{text}");
        assert!(text.contains(&digest), "{text}");
        assert!(!text.contains("side-"), "{text}");
        let parents = crate::git_cmd()
            .arg("-C")
            .arg(&origin)
            .args(["rev-list", "--parents", "-n", "1", "HEAD"])
            .output()
            .unwrap();
        let line = String::from_utf8_lossy(&parents.stdout);
        let parent_count = line.split_whitespace().count();
        assert!(
            parent_count >= 3,
            "merge commit should have two parents: {line}"
        );
        let calls = std::fs::read_to_string(&count).unwrap_or_default();
        assert!(
            calls.trim().parse::<u32>().unwrap_or(0) >= 2,
            "driver calls: {calls}"
        );
    }

    /// Two sides that each wrote chunk 1 of this host's log stop the
    /// replay on it, and chunks do not merge. The log is sealed whole from
    /// the pack, its chunk directory leaves the index and the work tree,
    /// and its digest names no sealed file.
    #[test]
    fn a_conflicted_chunk_seals_this_hosts_log_whole() {
        let _env_read = crate::test_env_read_lock();
        if crate::require_tool(crate::test_tools::Tool::AgeKeygen) {
            return;
        }
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        unsafe {
            std::env::set_var("HOME", dir.path());
            std::env::set_var("XDG_CONFIG_HOME", dir.path().join("config"));
            std::env::set_var("XDG_STATE_HOME", dir.path().join("state"));
        }
        let key = crate::sync::identity_path();
        std::fs::create_dir_all(key.parent().unwrap()).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let made = std::process::Command::new("age-keygen")
            .arg("-o")
            .arg(&key)
            .output()
            .unwrap();
        assert!(made.status.success());
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let public = std::process::Command::new("age-keygen")
            .arg("-y")
            .arg(&key)
            .output()
            .unwrap();
        let public = String::from_utf8_lossy(&public.stdout).trim().to_string();
        let (url, store) = crate::serve_sync_pack(crate::SyncPack::Keep);
        unsafe {
            std::env::set_var("PACKSET_URL", &url);
            std::env::set_var("PACKSET_WORKSPACE", "seat");
            std::env::set_var("PACKSET_TIMEOUT_MS", "5000");
        }
        *store.lock().unwrap() = vec![serde_json::json!({
            "id": "a1", "text": "kept in the pack", "kind": "lesson",
            "entities": [], "embedding": [0.1, 0.2]
        })];
        let root = dir.path().join("tracker");
        std::fs::create_dir_all(root.join(".ljos/atoms")).unwrap();
        let run = |args: &[&str]| {
            let out = git(&root, args);
            assert!(
                out.status.success(),
                "git {args:?}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        };
        run(&["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.email", "seat@example.invalid"),
            ("user.name", "seat"),
            ("core.hooksPath", "/dev/null"),
            ("commit.gpgsign", "false"),
        ] {
            run(&["config", key, value]);
        }
        let host = crate::sync::host();
        let log = format!(".ljos/atoms/{host}.jsonl.age");
        let digest = format!(".ljos/atoms/{host}.digest");
        let chunks = format!(".ljos/atoms/{host}.chunks");
        let chunk = format!("{chunks}/1.age");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            root.join(".ljos/sync.toml"),
            format!("name = \"example-host\"\nrecipients = [\"{public}\"]\n"),
        )
        .unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(root.join(&log), "base\n").unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(root.join(&digest), "base\n").unwrap();
        run(&["add", ".ljos"]);
        run(&["commit", "-q", "-m", "seed"]);
        std::fs::create_dir_all(root.join(&chunks)).unwrap();
        run(&["checkout", "-q", "-b", "theirs"]);
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(root.join(&chunk), "theirs\n").unwrap();
        run(&["add", ".ljos"]);
        run(&["commit", "-q", "-m", "theirs"]);
        run(&["checkout", "-q", "main"]);
        std::fs::create_dir_all(root.join(&chunks)).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(root.join(&chunk), "ours\n").unwrap();
        run(&["add", ".ljos"]);
        run(&["commit", "-q", "-m", "ours"]);
        let merged = git(&root, &["merge", "-q", "--no-edit", "theirs"]);
        assert!(!merged.status.success(), "the chunks merged");
        assert_eq!(unmerged(&root), vec![chunk.clone()]);

        resolve_unmerged(&root).unwrap();
        assert!(unmerged(&root).is_empty(), "{:?}", unmerged(&root));
        let listed = git(&root, &["ls-files", "--", &chunks]);
        assert_eq!(String::from_utf8_lossy(&listed.stdout), "");
        assert!(!root.join(&chunks).exists(), "the chunk directory stayed");
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let opened = std::process::Command::new("age")
            .args(["-d", "-i"])
            .arg(&key)
            .arg(root.join(&log))
            .output()
            .unwrap();
        let plain = String::from_utf8_lossy(&opened.stdout);
        assert!(plain.contains("kept in the pack"), "{plain}");
        let digest = std::fs::read_to_string(root.join(&digest)).unwrap();
        assert!(digest.ends_with(" merged\n"), "{digest}");
    }

    /// The built `ljos`, which `cargo test` writes next to this test
    /// binary. `cargo test --lib` builds only the test binary. When the bin
    /// is absent this prints one line and returns `None`.
    /// `LJOS_TEST_REQUIRE_TOOLS=1` fails the test with that line.
    fn ljos_bin() -> Option<PathBuf> {
        let exe = std::env::current_exe().unwrap();
        let bin = exe
            .parent()
            .and_then(|deps| deps.parent())
            .map(|debug| debug.join("ljos"))
            .unwrap();
        if bin.is_file() {
            return Some(bin);
        }
        let line = format!(
            "ljos is not built at {}, so run `cargo build -p ljos`.",
            bin.display()
        );
        assert!(
            std::env::var("LJOS_TEST_REQUIRE_TOOLS").ok().as_deref() != Some("1"),
            "{line}"
        );
        say!("{line}");
        None
    }

    /// git passes `%A` relative to the work tree. A driver that only accepts
    /// an absolute path errors, and catch-up's merge aborts on the conflict.
    #[test]
    fn a_real_merge_reexports_a_conflicted_log_from_a_relative_temp() {
        let _env_read = crate::test_env_read_lock();
        if crate::require_tool(crate::test_tools::Tool::AgeKeygen) {
            return;
        }
        if !crate::tool_installed("packsetd") {
            say!("skipped: packsetd is not installed");
            return;
        }
        let Some(ljos) = ljos_bin() else {
            return;
        };
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let pack_home = dir.path().join("pack");
        std::fs::create_dir_all(home.join(".config/ljos")).unwrap();
        std::fs::create_dir_all(&pack_home).unwrap();
        let mut started = ljos_test_boot::Packsetd::build();
        started.home_at(&pack_home).pack_at(&pack_home);
        started
            .command()
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("PATH", "/usr/bin:/bin")
            .env("PACKSET_AUTH", "off");
        let daemon = started.spawn();
        let port = daemon.port();
        let key = home.join(".config/ljos/age.key");
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let made = std::process::Command::new("age-keygen")
            .arg("-o")
            .arg(&key)
            .output()
            .unwrap();
        assert!(
            made.status.success(),
            "{}",
            String::from_utf8_lossy(&made.stderr)
        );
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let public = std::process::Command::new("age-keygen")
            .arg("-y")
            .arg(&key)
            .output()
            .unwrap();
        assert!(public.status.success());
        let public = String::from_utf8_lossy(&public.stdout).trim().to_string();
        unsafe {
            std::env::set_var("HOME", &home);
            std::env::set_var("XDG_CONFIG_HOME", home.join(".config"));
            std::env::set_var("XDG_STATE_HOME", home.join(".local/state"));
            std::env::set_var("PACKSET_URL", format!("http://127.0.0.1:{port}"));
            std::env::set_var("PACKSET_AUTH", "off");
            std::env::set_var("PACKSET_HOME", &pack_home);
            std::env::set_var("PACKSET_WORKSPACE", "merge-relative");
            std::env::remove_var("LJOS_WRITE_SCOPE");
        }
        let client = crate::pack().unwrap();
        crate::admit::post_kept(
            &client,
            &serde_json::json!({
                "kind": "lesson",
                "level": "explicit",
                "text": "Re-exported by the atoms driver.",
                "workspace": client.workspace(),
                "entities": ["scope:example-host"],
            }),
        )
        .unwrap();
        let record = dir.path().join("percent-a");
        let wrapper = dir.path().join("atoms-driver");
        crate::install_executable(
            &wrapper,
            format!(
                "#!/bin/sh\nprintf '%s\\n' \"$1\" > {}\nexec {} merge-atoms \"$1\" \"$2\"\n",
                crate::tools::sh_quote(&record.display().to_string()),
                crate::tools::sh_quote(&ljos.display().to_string()),
            ),
        )
        .unwrap();
        let driver = format!("{} %A %P", wrapper.display());
        let previous = std::env::var_os("LJOS_ATOMS_DRIVER");
        unsafe { std::env::set_var("LJOS_ATOMS_DRIVER", &driver) };
        let origin = dir.path().join("origin.git");
        let a = dir.path().join("a");
        let b = dir.path().join("b");
        let host = crate::sync::host();
        let rel = format!(".ljos/atoms/{host}.jsonl.age");
        let run = |cwd: &std::path::Path, args: &[&str]| {
            let out = crate::git_cmd()
                .arg("-C")
                .arg(cwd)
                .args(args)
                .env("GIT_TERMINAL_PROMPT", "0")
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "git {args:?} in {}: {}",
                cwd.display(),
                String::from_utf8_lossy(&out.stderr)
            );
        };
        run(
            dir.path(),
            &[
                "init",
                "-q",
                "--bare",
                "-b",
                "main",
                origin.to_str().unwrap(),
            ],
        );
        run(
            dir.path(),
            &["clone", "-q", origin.to_str().unwrap(), a.to_str().unwrap()],
        );
        for (key, value) in [
            ("user.email", "seat@example.invalid"),
            ("user.name", "seat"),
            ("core.hooksPath", "/dev/null"),
            ("commit.gpgsign", "false"),
        ] {
            run(&a, &["config", key, value]);
        }
        std::fs::create_dir_all(a.join(".ljos/atoms")).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            a.join(".ljos/sync.toml"),
            format!("name = \"example-host\"\nrecipients = [\"{public}\"]\n"),
        )
        .unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(a.join(&rel), "base\n").unwrap();
        prepare_tracker(&a, false, false).unwrap();
        run(&a, &["add", ".gitattributes", ".ljos"]);
        run(&a, &["commit", "-q", "-m", "seed"]);
        run(&a, &["push", "-q", "-u", "origin", "HEAD"]);
        run(
            dir.path(),
            &["clone", "-q", origin.to_str().unwrap(), b.to_str().unwrap()],
        );
        for (key, value) in [
            ("user.email", "seat@example.invalid"),
            ("user.name", "seat"),
            ("core.hooksPath", "/dev/null"),
            ("commit.gpgsign", "false"),
        ] {
            run(&b, &["config", key, value]);
        }
        prepare_tracker(&b, false, false).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(a.join(&rel), "side-a\n").unwrap();
        run(&a, &["add", ".ljos/atoms"]);
        run(&a, &["commit", "-q", "-m", "from a"]);
        run(&a, &["push", "-q"]);
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(b.join(&rel), "side-b\n").unwrap();
        run(&b, &["add", ".ljos/atoms"]);
        run(&b, &["commit", "-q", "-m", "from b"]);
        run(&b, &["fetch", "-q", "origin"]);
        let merged = crate::git_cmd()
            .arg("-C")
            .arg(&b)
            .args(["merge", "--no-edit", "origin/main"])
            .env("GIT_TERMINAL_PROMPT", "0")
            .output()
            .unwrap();
        unsafe {
            match previous {
                Some(value) => std::env::set_var("LJOS_ATOMS_DRIVER", value),
                None => std::env::remove_var("LJOS_ATOMS_DRIVER"),
            }
        }
        drop(daemon);
        assert!(
            merged.status.success(),
            "merge: {}\n{}",
            String::from_utf8_lossy(&merged.stdout),
            String::from_utf8_lossy(&merged.stderr)
        );
        let passed = std::fs::read_to_string(&record).unwrap();
        let passed = passed.trim();
        assert!(
            !passed.starts_with('/'),
            "git passed an absolute %A, so this did not exercise the relative temp: {passed}"
        );
        assert!(
            passed.contains("merge_file"),
            "git %A was not its merge temp: {passed}"
        );
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let opened = std::process::Command::new("age")
            .args(["-d", "-i"])
            .arg(&key)
            .arg(b.join(&rel))
            .output()
            .unwrap();
        assert!(
            opened.status.success(),
            "age -d: {}",
            String::from_utf8_lossy(&opened.stderr)
        );
        let plain = String::from_utf8_lossy(&opened.stdout);
        assert!(
            plain.contains("Re-exported by the atoms driver."),
            "{plain}"
        );
        assert!(
            !plain.contains("side-a") && !plain.contains("side-b"),
            "{plain}"
        );
        assert!(!plain.contains("<<<<<<<"), "{plain}");
    }

    /// Two seats that each appended to the same per-issue file of a split
    /// board merge to ours with theirs appended, with no conflict drawer.
    #[test]
    fn a_split_issue_file_merges_both_sides_records() {
        let _env_read = crate::test_env_read_lock();
        let _env = crate::tests::env_guard();
        let dir = tempfile::tempdir().unwrap();
        let board = dir.path().join("Software/probe/issues.org");
        std::fs::create_dir_all(board.parent().unwrap()).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            &board,
            "* TODO [#C] Probe\n:PROPERTIES:\n:ID:         probe-a1b2\n:END:\n",
        )
        .unwrap();
        let layout = vissue_core::Layout::new(dir.path(), "Software");
        vissue_core::ledger::migrate(&layout, false).unwrap();
        let file = dir.path().join("Software/probe/issues/probe-a1b2.org");
        let base = std::fs::read_to_string(&file).unwrap();
        vissue_core::ops::note(&layout, "probe-a1b2", "from ours").unwrap();
        let ours = std::fs::read_to_string(&file).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&file, &base).unwrap();
        vissue_core::ops::note(&layout, "probe-a1b2", "from theirs").unwrap();
        let theirs = std::fs::read_to_string(&file).unwrap();
        let merged = field_merge(&base, &ours, &theirs).unwrap();
        assert!(merged.starts_with(&ours), "{merged}");
        assert!(merged.contains("from theirs"), "{merged}");
        assert!(!merged.contains("MERGE_CONFLICT"), "{merged}");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&file, &merged).unwrap();
        let card = vissue_core::agent::show_json(&layout, "probe-a1b2").unwrap();
        let shown = card.to_string();
        assert!(
            shown.contains("from ours") && shown.contains("from theirs"),
            "{shown}"
        );
    }

    /// A push deadline that has already passed aborts a rebase in progress
    /// and returns without fetching.
    #[test]
    fn a_spent_push_deadline_aborts_a_rebase_in_progress() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("work");
        let remote = dir.path().join("remote.git");
        std::fs::create_dir_all(&repo).unwrap();
        let run = |cwd: &std::path::Path, args: &[&str]| {
            let out = crate::git_cmd()
                .arg("-C")
                .arg(cwd)
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "git {args:?}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        };
        run(
            dir.path(),
            &[
                "init",
                "-q",
                "--bare",
                "-b",
                "main",
                &remote.display().to_string(),
            ],
        );
        run(&repo, &["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.email", "seat@example.invalid"),
            ("user.name", "seat"),
            ("commit.gpgsign", "false"),
            ("core.hooksPath", "/dev/null"),
        ] {
            run(&repo, &["config", key, value]);
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(repo.join("f"), "base\n").unwrap();
        run(&repo, &["add", "f"]);
        run(&repo, &["commit", "-q", "-m", "seed"]);
        run(
            &repo,
            &["remote", "add", "origin", &remote.display().to_string()],
        );
        run(&repo, &["push", "-q", "-u", "origin", "HEAD"]);
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(repo.join("f"), "theirs\n").unwrap();
        run(&repo, &["commit", "-q", "-am", "theirs"]);
        run(&repo, &["push", "-q"]);
        run(&repo, &["reset", "-q", "--hard", "HEAD~1"]);
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(repo.join("f"), "ours\n").unwrap();
        run(&repo, &["commit", "-q", "-am", "ours"]);
        let stopped = crate::git_cmd()
            .arg("-C")
            .arg(&repo)
            .args(["rebase", "origin/main"])
            .output()
            .unwrap();
        assert!(
            !stopped.status.success(),
            "rebase was expected to stop\n{}",
            String::from_utf8_lossy(&stopped.stderr)
        );
        assert!(rebase_in_progress(&repo));
        let until = Instant::now()
            .checked_sub(Duration::from_secs(1))
            .expect("the process instant can move back one second");
        let deadline = PushDeadline::arm(until);
        let started = Instant::now();
        let err = publish_explicit(&repo, "origin", "main").unwrap_err();
        let took = started.elapsed();
        drop(deadline);
        assert!(crate::call_deadline::stalled(&err), "{err}");
        assert!(
            took < ABORT_ALLOWANCE + Duration::from_secs(3),
            "abort took {took:?}: {err}"
        );
        assert!(!rebase_in_progress(&repo), "rebase still in progress");
        assert!(!merge_in_progress(&repo), "merge still in progress");
    }

    /// Inside `tool_bound::scope`, a conflicted rebase whose push wall
    /// expires leaves no `rebase-merge`. The tool budget is still open,
    /// and `tool_bound::failure` stays empty.
    #[test]
    fn a_push_wall_that_expires_inside_the_tool_scope_leaves_no_rebase_merge() {
        let _env = crate::test_env_lock();
        let dir = conflicted_rebase();
        let repo = dir.path().join("work");
        assert!(repo.join(".git/rebase-merge").is_dir());
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(crate::tool_bound::scope("ljos_finish", async {
            let _deadline = PushDeadline::arm(Instant::now() + Duration::from_millis(250));
            let slept = git(&repo, &["-c", "alias.z=!sleep 2", "z"]);
            let slept_text = output_text(&slept);
            assert!(crate::call_deadline::stalled(&slept_text), "{slept_text}");
            assert!(
                crate::tool_bound::failure().is_none(),
                "recorded {:?}",
                crate::tool_bound::failure()
            );
            let err = publish_explicit(&repo, "origin", "main").unwrap_err();
            assert!(crate::call_deadline::stalled(&err), "{err}");
            assert!(
                !repo.join(".git/rebase-merge").exists(),
                "rebase-merge remains"
            );
            assert!(
                !repo.join(".git/rebase-apply").exists(),
                "rebase-apply remains"
            );
            assert!(crate::tool_bound::failure().is_none());
        }));
    }

    /// Inside `tool_bound::scope`, a spent tool budget runs
    /// `git rebase --abort` under [`ABORT_ALLOWANCE`] and leaves no
    /// `rebase-merge`.
    #[test]
    fn a_spent_tool_budget_inside_the_tool_scope_still_aborts_the_rebase() {
        let _env = crate::test_env_lock();
        let dir = conflicted_rebase();
        let repo = dir.path().join("work");
        assert!(repo.join(".git/rebase-merge").is_dir());
        unsafe { std::env::set_var("LJOS_MCP_TIMEOUT_MS", "1") };
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(crate::tool_bound::scope("ljos_finish", async {
            std::thread::sleep(Duration::from_millis(20));
            assert_eq!(crate::tool_bound::remaining(), Some(Duration::ZERO));
            let until = Instant::now()
                .checked_sub(Duration::from_secs(1))
                .expect("the process instant can move back one second");
            let _deadline = PushDeadline::arm(until);
            let err = publish_explicit(&repo, "origin", "main").unwrap_err();
            assert!(crate::call_deadline::stalled(&err), "{err}");
            assert!(
                !repo.join(".git/rebase-merge").exists(),
                "rebase-merge remains"
            );
            assert!(
                !repo.join(".git/rebase-apply").exists(),
                "rebase-apply remains"
            );
        }));
    }

    fn conflicted_rebase() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("work");
        let remote = dir.path().join("remote.git");
        std::fs::create_dir_all(&repo).unwrap();
        let run = |cwd: &std::path::Path, args: &[&str]| {
            let out = crate::git_cmd()
                .arg("-C")
                .arg(cwd)
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "git {args:?}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        };
        run(
            dir.path(),
            &[
                "init",
                "-q",
                "--bare",
                "-b",
                "main",
                &remote.display().to_string(),
            ],
        );
        run(&repo, &["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.email", "seat@example.invalid"),
            ("user.name", "seat"),
            ("commit.gpgsign", "false"),
            ("core.hooksPath", "/dev/null"),
        ] {
            run(&repo, &["config", key, value]);
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(repo.join("f"), "base\n").unwrap();
        run(&repo, &["add", "f"]);
        run(&repo, &["commit", "-q", "-m", "seed"]);
        run(
            &repo,
            &["remote", "add", "origin", &remote.display().to_string()],
        );
        run(&repo, &["push", "-q", "-u", "origin", "HEAD"]);
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(repo.join("f"), "theirs\n").unwrap();
        run(&repo, &["commit", "-q", "-am", "theirs"]);
        run(&repo, &["push", "-q"]);
        run(&repo, &["reset", "-q", "--hard", "HEAD~1"]);
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(repo.join("f"), "ours\n").unwrap();
        run(&repo, &["commit", "-q", "-am", "ours"]);
        let stopped = crate::git_cmd()
            .arg("-C")
            .arg(&repo)
            .args(["rebase", "origin/main"])
            .output()
            .unwrap();
        assert!(
            !stopped.status.success(),
            "rebase was expected to stop\n{}",
            String::from_utf8_lossy(&stopped.stderr)
        );
        dir
    }

    /// A push that stalls while another session holds the tracker commit lock
    /// must not abort that holder's rebase in progress. Once the lock is
    /// dropped, a spent deadline cleans up the orphaned rebase.
    #[test]
    fn a_stalled_push_does_not_abort_another_holders_rebase() {
        let _env = crate::test_env_lock();
        let dir = conflicted_rebase();
        let repo = dir.path().join("work");
        assert!(rebase_in_progress(&repo));

        let holder = crate::tracker_commit_lock(&repo);
        let expired = Instant::now()
            .checked_sub(Duration::from_secs(1))
            .expect("the process instant can move back one second");
        let err = {
            let _deadline = PushDeadline::arm(expired);
            publish_explicit(&repo, "origin", "main").unwrap_err()
        };
        assert!(crate::call_deadline::stalled(&err), "{err}");
        assert!(
            rebase_in_progress(&repo),
            "expired deadline aborted another holder's rebase"
        );

        let started = Instant::now();
        let err = {
            let _deadline = PushDeadline::arm(Instant::now() + Duration::from_millis(150));
            publish_explicit(&repo, "origin", "main").unwrap_err()
        };
        let took = started.elapsed();
        assert!(crate::call_deadline::stalled(&err), "{err}");
        assert!(
            took < Duration::from_secs(3),
            "lock-wait stall took {took:?}: {err}"
        );
        assert!(
            rebase_in_progress(&repo),
            "lock-wait stall aborted another holder's rebase"
        );

        drop(holder);
        let err = {
            let _deadline = PushDeadline::arm(expired);
            publish_explicit(&repo, "origin", "main").unwrap_err()
        };
        assert!(crate::call_deadline::stalled(&err), "{err}");
        assert!(
            !rebase_in_progress(&repo),
            "orphaned rebase was not cleaned"
        );
    }
}
