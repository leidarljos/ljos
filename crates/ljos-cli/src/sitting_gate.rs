//! Under an agent runner, `judge_line` labels a hold-record write.
//! It also labels a protected-branch push while the ticket still awaits a settled consensus.
//! The labeled command runs.
//! `git commit`, `merge`, `rebase`, `cherry-pick`, `revert`, `am`, `pull`, and a topic `push` stay outside that label.
//! One active seat settles a protected push only on a go.
//! `revise`, `reject` and `block` leave that push unsettled.
//! With two or more names, or an empty roster, the push warns until the names reach a settled consensus.
//! The default `quorum` is 2.
//! A user or seat layer can set another number.
//! A repository layer can raise it.
//! `pre-push` returns an error when the ref list or a commit cannot be read.
//! `git push` aborts when that hook exits non-zero.
//! A runner's pre-command hook shows the same rule as one warning line, and the call runs.
//! The check lets a person at their own terminal through.
//! `LJOS_OFF` leaves the rest of the guard out, and this check stays.

use std::path::Path;

use crate::gates::GitCall;
use crate::Rule;

/// The git verbs that write history: a commit, a merge, a rebase, a
/// cherry-pick, a revert, a patch applied with `am`, a pull, a push.
const WRITES: &[&str] = &[
    "commit",
    "merge",
    "rebase",
    "cherry-pick",
    "revert",
    "am",
    "pull",
    "push",
];

/// Flags that write nothing, or step out of a merge, rebase or pick
/// already under way.
const NO_WRITE: &[&str] = &["-h", "--help", "--abort", "--quit", "--dry-run"];

#[cfg(test)]
thread_local! {
    /// Whether this thread poses as a runner. Unit tests share one
    /// process environment, so the gate does not read it here.
    static RUNNER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(not(test))]
fn runner() -> bool {
    crate::under_a_runner()
}

#[cfg(test)]
fn runner() -> bool {
    RUNNER.with(std::cell::Cell::get)
}

/// The warning for `line` run from `cwd` under a runner: a tool command
/// that writes a sitting record, or a push that may land on a branch
/// [`crate::gates::consensus_push`] names while the sitting's ticket does
/// not clear it. The line runs either way; the rule's verdict is a label.
/// `None` when no runner is above this process, when the line writes no
/// history, or when both hold. An unattributed call, one whose payload
/// and environment name no conversation, is a line in the book log.
#[must_use]
pub fn guard_line(line: &str, cwd: Option<&Path>) -> Option<Rule> {
    if crate::user_rules::allows(line).is_some() {
        return None;
    }
    judge_line(line, cwd)
}

fn judge_line(line: &str, cwd: Option<&Path>) -> Option<Rule> {
    if !runner() {
        return None;
    }
    if crate::writes_hold_record(line, cwd) {
        return Some(refusal(
            "a tool command under a runner may not write a sitting record",
        ));
    }
    let calls = match crate::gates::git_calls(line, cwd) {
        Ok(calls) => calls,
        Err(why) => {
            let note = format!("ljos: the guard could not judge ({why}); the call is allowed");
            say!("{note}");
            crate::bookkeep::log_line(&note);
            return None;
        }
    };
    if let Some(rule) = protected_branch_ask(&calls, line) {
        return Some(rule);
    }
    if crate::call_unattributed() && history_or_unread(line, cwd) {
        crate::bookkeep::log_line("hook: unattributed call, no conversation id");
    }
    None
}

/// The open sitting this conversation already holds. Prefers the live hold
/// record on disk (shared authoritatively across CLI and MCP for this
/// conversation's holder) over the in-process cache so a stale cross-project
/// ticket never overrides the claimed issue. A policy check does not file a ticket.
pub(crate) fn open_or_name_sitting() -> Option<String> {
    if let Some((issue, _)) = crate::live_held_issue() {
        return Some(issue);
    }
    crate::bookkeep::open_issue()
}

/// A cloud seat refuses a force, mirror or delete push. So on a cloud seat
/// none of them is judged here. Anywhere else each runs with a warning and
/// is judged here like any other push.
fn plain_protected_push(args: &[String]) -> bool {
    let refused = |arg: &String| {
        arg.starts_with("--force")
            || arg == "--mirror"
            || arg == "--delete"
            || arg == "-d"
            || arg.starts_with(':')
    };
    !(crate::cloud::cloud_seat() && args.iter().any(refused))
}

/// A push onto a protected branch is an `ask` label while that push awaits a settled consensus.
/// One active seat settles when its ballot is a go.
/// `revise`, `reject` and `block` leave that push unsettled.
/// Two or more names use the `quorum`.
fn protected_branch_ask(calls: &[GitCall], line: &str) -> Option<Rule> {
    for push in calls
        .iter()
        .filter(|call| call.sub == "push" && writes_history(call))
        .filter(|call| plain_protected_push(&call.args))
    {
        let cfg = match crate::hook_timed("push_gate_settings", || {
            crate::gates::consensus_push(Some(&push.cwd))
        }) {
            Ok(cfg) => cfg,
            Err(why) => return Some(asked(&unread_settings(&why))),
        };
        let Some(dest) = crate::gates::protected_push(push, line, &cfg.branches) else {
            continue;
        };
        let seat = crate::seat_name();
        let Some(issue) = crate::hook_timed("push_gate_held", crate::seat_held_issue) else {
            if let Some(cite) = std::env::var("LJOS_CITE")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
            {
                if crate::seat_roster::push_grant_note(&seat, &cite).is_some() {
                    continue;
                }
            }
            return Some(asked(&protected_ask(&dest, &cfg.branches)));
        };
        if crate::seat_roster::push_grant_note(&seat, &issue).is_some() {
            continue;
        }
        if let Err(reason) = crate::protected_push_refusal(&issue, &seat, cfg.quorum) {
            let why = format!("the sitting has no settled consensus: {reason}");
            return Some(asked(&seats_wait(&dest, &cfg.branches, &issue, &why)));
        }
    }
    None
}

fn protected_ask(dest: &str, branches: &[String]) -> String {
    format!(
        "`git push` may land on {dest}, and a push onto {} warns until the sitting's ticket \
         has a settled consensus (one active seat settles on its own ballot, and two or more \
         names use the ordinary quorum), so run `ljos consensus`.",
        quoted_list(branches)
    )
}

/// Why `git VERB` waits for a sitting, from [`live_sitting`]'s `why`.
#[must_use]
pub fn no_sitting(verb: &str, why: &str) -> String {
    format!(
        "`git {verb}` writes history, and {why}, and a subagent whose parent holds ID opens \
         a child under that id while a new ticket is filed under the parent first, and \
         {NOT_GATED}, so run `ljos sitting ID`."
    )
}

/// Why a push that `dest` (`may land on BRANCH`) is refused for a call
/// that names no conversation: no ticket's seats can clear it.
#[must_use]
pub fn unattributed_push(dest: &str, branches: &[String]) -> String {
    format!(
        "`git push` {dest}, and a runner's push onto {} waits for the seats on the ticket \
         it sits on, but this call names no conversation and holds no live sitting and sits \
         on no ticket, a push onto a topic branch is not held, and {NOT_GATED}, so run \
         `ljos sitting ID`.",
        quoted_list(branches)
    )
}

/// How a refusal under a runner in the tree or the scope ends.
const NOT_GATED: &str = "the person at their own terminal is not gated";

/// `detail`, a refusal from this module, for a call a runner variable
/// alone refused: the closing sentence names the variables in `marks`
/// and the two ways out. `has_key` is whether a person passphrase is
/// kept, and `why` is what the prompt said when one was.
#[must_use]
pub fn for_marks(detail: &str, marks: &[String], verb: &str, has_key: bool, why: &str) -> String {
    let base = without_next(detail);
    let names = marks.join(", ");
    let cause = format!(
        "this shell carries {names}, which a runner leaves on what it starts, and nothing \
         above it shows a terminal ljos can attribute to you"
    );
    if has_key {
        format!(
            "{base}, and {cause}, and if this is you, type your person passphrase when asked \
             or run the {verb} from your own machine, and the prompt did not let it through: \
             {why}, so run `ljos person-key set`."
        )
    } else {
        format!(
            "{base}, and {cause}, and no person passphrase is set and ljos asked for a yes at \
             your terminal: {why}, and if this is you, run the {verb} again and type yes or \
             run the {verb} from your own machine, so run `ljos person-key set`."
        )
    }
}

/// The fault in `detail` without its closing next-command and without
/// [`NOT_GATED`], which a mark-only refusal replaces with its own command.
fn without_next(detail: &str) -> String {
    let text = detail.replace(NOT_GATED, "");
    let text = match text.rfind(", so run `") {
        Some(at) => text[..at].to_string(),
        None => text.trim_end_matches('.').to_string(),
    };
    text.trim()
        .trim_end_matches(',')
        .trim()
        .trim_end_matches("and")
        .trim()
        .trim_end_matches(',')
        .trim()
        .to_string()
}

/// Why a push waits when [`crate::gates::consensus_push`] does not read.
#[must_use]
pub fn unread_settings(why: &str) -> String {
    format!(
        "the settings that name the protected branches do not read: {why}, so run `ljos doctor`."
    )
}

/// Why a push that `dest` (`may land on BRANCH`) waits for the seats on
/// `issue`, from [`crate::protected_push_stands`]'s `why`.
#[must_use]
pub fn seats_wait(dest: &str, branches: &[String], issue: &str, why: &str) -> String {
    format!(
        "`git push` {dest}, and a runner's push onto {} waits for the seats on the ticket \
         it sits on: {why}. The shell check lets a topic push through, \
         and {NOT_GATED}, so run `ljos consensus {issue} --no-file`.",
        quoted_list(branches)
    )
}

/// Branch names as a reader says them: `` `develop` or `main` ``.
#[must_use]
pub(crate) fn quoted_list(items: &[String]) -> String {
    let named: Vec<String> = items.iter().map(|item| format!("`{item}`")).collect();
    match named.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} or {last}", rest.join(", ")),
    }
}

/// How the doctor's `sitting gate` row begins where no runner is above
/// this shell; [`crate::doctor_word`] reads that row as `info`.
pub const GATE_IDLE: &str = "not active here: no agent runner is above this shell";

/// The doctor row for this check.
/// Under a runner the row names the seat.
/// When the settings read, it also names the sitting and the wait for a protected push from `cwd`.
/// Settings whose read returns `Err` fail the row.
/// For the person, the row begins with `not active here: no agent runner is above this shell`.
#[must_use]
pub fn doctor_row(cwd: Option<&Path>) -> crate::Habitat {
    let row = |state: String, ok: bool| crate::Habitat {
        name: "sitting gate",
        state,
        ok,
    };
    if !runner() {
        return row(
            format!(
                "{GATE_IDLE}, so the person's git is not gated; under one, a commit, merge, \
                 rebase, cherry-pick or push waits for a live sitting"
            ),
            true,
        );
    }
    let seat = crate::seat_name();
    let cfg = match crate::gates::consensus_push(cwd) {
        Ok(cfg) => cfg,
        Err(why) => {
            return row(
                format!(
                    "active for {seat}, and {}, so every push onto a protected branch is refused",
                    unread_settings(&why)
                ),
                false,
            )
        }
    };
    let sitting = match live_sitting() {
        Ok(issue) => format!("this conversation sits on {issue}"),
        Err(why) => format!(
            "{why}; a commit, merge, rebase, cherry-pick or push opens a sitting or names the open one"
        ),
    };
    row(
        format!(
            "active for {seat}: {sitting}; a push onto {} also waits for a quorum of {} names \
             on that ticket",
            quoted_list(&cfg.branches),
            cfg.quorum
        ),
        true,
    )
}

/// Whether the sitting check would have a decision on `line`: it writes
/// history, or it cannot be read as a git command.
fn history_or_unread(line: &str, cwd: Option<&Path>) -> bool {
    match crate::gates::git_calls(line, cwd) {
        Ok(calls) => calls.iter().any(writes_history),
        Err(_) => true,
    }
}

fn writes_history(call: &GitCall) -> bool {
    if !WRITES.contains(&call.sub.as_str()) {
        return false;
    }
    if call.args.iter().any(|a| NO_WRITE.contains(&a.as_str())) {
        return false;
    }
    !(call.sub == "push" && crate::gates::is_dry(&call.args))
}

/// The ticket this conversation sits on, or why it sits on none. The
/// claim is a hold record whose conversation still runs
/// ([`crate::live_held_issue`]), and the tracker reads its ticket as open
/// and claimed by this seat. A tracker that does not answer is no sitting.
///
/// # Errors
///
/// Why there is no live sitting, in words that follow "and".
pub fn live_sitting() -> Result<String, String> {
    live_sitting_for(None)
}

pub(crate) fn live_sitting_for(expected: Option<&str>) -> Result<String, String> {
    if crate::call_conversation_unusable() {
        return Err(
            "the hook payload's conversation id names no conversation, so this conversation holds no live sitting"
                .into(),
        );
    }
    let candidates = crate::live_held_issues();
    if crate::push_slow() {
        return Err(crate::push_slow_line().to_string());
    }
    if candidates.is_empty() {
        return Err("this conversation holds no live sitting".into());
    }
    let mut first_err = None;
    for (issue, hold) in candidates {
        if expected.is_some_and(|id| id != issue) {
            continue;
        }
        if expected.is_some() && crate::hold_names_other_tracker(&issue) {
            return Err(format!(
                "the release ticket {issue} is held on another tracker"
            ));
        }
        let card = match crate::held_issue_record(&issue) {
            Ok(c) => c,
            Err(e) => {
                first_err.get_or_insert_with(|| {
                    format!("the tracker does not read {issue} ({e:#}), so its sitting cannot be checked")
                });
                continue;
            }
        };
        if expected.is_some() && card["id"].as_str() != Some(issue.as_str()) {
            return Err(format!(
                "the tracker did not return the release ticket {issue}"
            ));
        }
        let state = card["state"].as_str().unwrap_or("").trim();
        if state.is_empty() || matches!(state, "DONE" | "CANCELLED") {
            let state = if state.is_empty() {
                "in no state"
            } else {
                state
            };
            first_err.get_or_insert_with(|| format!("{issue} is {state} on the tracker, not open"));
            continue;
        }
        let by = card["claimed_by"].as_str().unwrap_or("").trim();
        if !crate::same_seat_here(by, &hold.assignee)
            || !crate::same_conversation_tag(by, &hold.assignee)
        {
            first_err.get_or_insert_with(|| {
                if by.is_empty() {
                    format!("the tracker names no holder on {issue}")
                } else {
                    format!("the tracker has {issue} claimed by {by}, not by this seat")
                }
            });
            continue;
        }
        return Ok(issue);
    }
    Err(first_err.unwrap_or_else(|| "this conversation holds no live sitting".into()))
}

fn refusal(detail: &str) -> Rule {
    Rule {
        pattern: "sitting-gate".into(),
        verdict: "deny".into(),
        reason: format!("sitting-gate: {detail}"),
    }
}

fn asked(detail: &str) -> Rule {
    Rule {
        pattern: "sitting-gate".into(),
        verdict: "ask".into(),
        reason: format!("sitting-gate: {detail}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Posed;

    impl Posed {
        fn runner() -> Self {
            RUNNER.with(|r| r.set(true));
            Self
        }
    }

    impl Drop for Posed {
        fn drop(&mut self) {
            RUNNER.with(|r| r.set(false));
        }
    }

    /// A refusal a runner variable alone caused names the variable and
    /// both ways out, and drops the closing sentence a hard runner gets.
    #[test]
    fn a_mark_only_refusal_names_the_variable_and_the_ways_out() {
        let _env_read = crate::test_env_read_lock();
        let hard = no_sitting("push", "this conversation holds no live sitting");
        assert!(hard.contains(NOT_GATED), "{hard}");
        assert!(hard.ends_with(", so run `ljos sitting ID`."), "{hard}");
        let marks = vec!["CURSOR_AGENT".to_string()];
        let keyed = for_marks(&hard, &marks, "push", true, "the passphrase did not match");
        assert!(!keyed.contains(NOT_GATED), "{keyed}");
        assert!(keyed.starts_with("`git push` writes history"), "{keyed}");
        assert!(
            keyed.ends_with(", so run `ljos person-key set`."),
            "{keyed}"
        );
        for part in [
            "this shell carries CURSOR_AGENT, which a runner leaves on what it starts",
            "type your person passphrase when asked",
            "run the push from your own machine",
            "the prompt did not let it through: the passphrase did not match",
        ] {
            assert!(keyed.contains(part), "{part:?} missing: {keyed}");
        }
        let unkeyed = for_marks(
            &hard,
            &marks,
            "push",
            false,
            "nothing was typed at the terminal",
        );
        assert!(!unkeyed.contains(NOT_GATED), "{unkeyed}");
        assert!(
            unkeyed.ends_with(", so run `ljos person-key set`."),
            "{unkeyed}"
        );
        for part in [
            "no person passphrase is set and ljos asked for a yes at your terminal: nothing was typed at the terminal",
            "run the push again and type yes",
        ] {
            assert!(unkeyed.contains(part), "{part:?} missing: {unkeyed}");
        }
        let two = vec!["CLAUDECODE".to_string(), "CURSOR_AGENT".to_string()];
        let both = for_marks(
            &seats_wait("may land on `main`", &[], "x-1", "no seat voted on x-1"),
            &two,
            "push",
            true,
            "nothing was typed at the passphrase prompt",
        );
        assert!(
            both.contains("this shell carries CLAUDECODE, CURSOR_AGENT,"),
            "{both}"
        );
    }

    #[test]
    fn an_idle_gate_informs_and_fails_no_doctor() {
        let _env_read = crate::test_env_read_lock();
        let row = doctor_row(None);
        assert_eq!(crate::doctor_word(&row), "info", "{}", row.state);
        assert!(crate::healthy(&[row]));
    }

    #[test]
    fn two_branches_are_read_with_or() {
        let _env_read = crate::test_env_read_lock();
        assert_eq!(super::quoted_list(&[]), "");
        assert_eq!(super::quoted_list(&["develop".into()]), "`develop`");
        assert_eq!(
            super::quoted_list(&["develop".into(), "main".into()]),
            "`develop` or `main`"
        );
        assert_eq!(
            super::quoted_list(&["develop".into(), "main".into(), "release".into()]),
            "`develop`, `main` or `release`"
        );
    }

    #[test]
    fn only_a_history_write_under_a_runner_is_judged() {
        let _env_read = crate::test_env_read_lock();
        assert!(guard_line("git commit -m x", None).is_none());
        let _posed = Posed::runner();
        for line in [
            "git status",
            "git log -1",
            "git fetch origin",
            "git push --dry-run origin main",
            "git rebase --abort",
            "git commit --help",
            "echo commit",
        ] {
            assert!(guard_line(line, None).is_none(), "{line}");
        }
        for line in [
            "git commit -m x",
            "git commit -n -m x",
            "git merge topic",
            "git rebase main",
            "git cherry-pick abc",
            "git revert abc",
            "git am x.patch",
            "git pull",
            "git push origin topic",
        ] {
            let calls = crate::gates::git_calls(line, None).unwrap();
            assert!(calls.iter().any(writes_history), "{line}");
        }
    }

    fn row(agent: &str, choice: &str) -> serde_json::Value {
        serde_json::json!({"agent": agent, "choice": choice})
    }

    /// [`crate::protected_push_outcome`] for a push, as a yes or no. One
    /// name in the roster: that seat's own go decides the push. Two or more
    /// use the ordinary quorum. A persona ballot counts toward it.
    fn settled(
        roster: &[String],
        rows: &[serde_json::Value],
        personas: &std::collections::BTreeSet<String>,
        pusher: &str,
        quorum: usize,
    ) -> bool {
        crate::protected_push_outcome("push", roster, rows, personas, pusher, quorum).is_ok()
    }

    /// One active seat settles the push when its ballot is a go.
    #[test]
    fn one_active_seat_settles_on_its_own_vote() {
        let _env_read = crate::test_env_read_lock();
        let one = vec!["ada".to_string()];
        let voted = vec![row("ada", "ship")];
        let none = std::collections::BTreeSet::new();
        assert!(settled(&one, &voted, &none, "ada", 2));
        assert!(crate::solo_vote_settles("ada", &voted));
        let quiet = vec![row("ada", "")];
        assert!(!settled(&one, &quiet, &none, "ada", 2));
        assert!(!settled(&one, &[], &none, "ada", 2));
    }

    /// One active seat whose ballot is `block` refuses the protected push.
    #[test]
    fn one_active_seat_block_refuses_the_push() {
        let _env_read = crate::test_env_read_lock();
        let one = vec!["ada".to_string()];
        let blocked = vec![row("ada", "block")];
        let none = std::collections::BTreeSet::new();
        assert!(!settled(&one, &blocked, &none, "ada", 2));
    }

    /// One active seat whose only ballot is `hold` leaves the protected push unsettled.
    #[test]
    fn one_active_seat_hold_leaves_the_push_unsettled() {
        let _env_read = crate::test_env_read_lock();
        let one = vec!["ada".to_string()];
        let held = vec![row("ada", "hold")];
        let none = std::collections::BTreeSet::new();
        assert!(!settled(&one, &held, &none, "ada", 2));
    }

    #[test]
    fn two_active_seats_keep_the_quorum() {
        let _env_read = crate::test_env_read_lock();
        let two = vec!["ada".to_string(), "bea".to_string()];
        let only_ada = vec![row("ada", "ship")];
        let none = std::collections::BTreeSet::new();
        assert!(
            !settled(&two, &only_ada, &none, "ada", 2),
            "one vote of two seats is not a quorum"
        );
        let both = vec![row("ada", "ship"), row("bea", "ship")];
        assert!(settled(&two, &both, &none, "ada", 2));
        let mut personas = std::collections::BTreeSet::new();
        personas.insert("persona-1".to_string());
        let posed = vec![row("ada", "ship"), row("persona-1", "ship")];
        assert!(
            settled(&two, &posed, &personas, "ada", 2),
            "a persona ballot counts toward the quorum"
        );
        let split = vec![row("ada", "ship"), row("bea", "hold")];
        assert!(!settled(&two, &split, &none, "ada", 2));
    }

    /// A gates file that does not parse asks. The push is not a hard denial.
    #[test]
    fn a_gates_file_that_does_not_parse_asks() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let git = |args: &[&str]| {
            let out = crate::git_cmd()
                .arg("-C")
                .arg(dir.path())
                .args(args)
                .output()
                .unwrap();
            assert!(out.status.success(), "{args:?}");
        };
        git(&["init", "-q", "-b", "develop"]);
        std::fs::create_dir_all(dir.path().join(".ljos")).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(dir.path().join(".ljos/gates.toml"), "quorum = [\n").unwrap();
        let _posed = Posed::runner();
        let rule = guard_line("git push origin develop", Some(dir.path())).unwrap();
        assert_eq!(rule.verdict, "ask");
        assert!(rule.reason.contains("do not read"), "{}", rule.reason);
    }

    /// A git alias nest the guard cannot read allows the line and warns.
    #[test]
    fn an_unreadable_git_line_is_allowed() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let out = crate::git_cmd()
            .arg("-C")
            .arg(dir.path())
            .args(["init", "-q"])
            .output()
            .unwrap();
        assert!(out.status.success());
        for (name, next) in [("a", "b"), ("b", "c"), ("c", "d"), ("d", "e")] {
            let out = crate::git_cmd()
                .arg("-C")
                .arg(dir.path())
                .args(["config", &format!("alias.{name}"), &format!("!git {next}")])
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{name}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
        let _posed = Posed::runner();
        assert!(guard_line("git a", Some(dir.path())).is_none());
    }

    #[test]
    fn open_or_name_sitting_prefers_live_hold_over_stale_bookkeep_issue() {
        let _env_read = crate::test_env_read_lock();
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let prev_run = std::env::var_os("XDG_RUNTIME_DIR");
        let prev_seat = std::env::var_os("LJOS_SEAT");
        let prev_sess = std::env::var_os("LJOS_SESSION_ID");
        crate::with_env_mutation(|| unsafe {
            std::env::set_var("XDG_RUNTIME_DIR", dir.path());
            std::env::set_var("LJOS_SEAT", "codex");
            std::env::set_var("LJOS_SESSION_ID", "conv-align-hold-test");
        });

        crate::bookkeep::remember_issue("stale-cross-project-1");
        assert_eq!(
            open_or_name_sitting().as_deref(),
            Some("stale-cross-project-1")
        );

        let holder = crate::holder_name();
        crate::write_hold("codex", &holder, "active-claimed-2");
        assert_eq!(
            open_or_name_sitting().as_deref(),
            Some("active-claimed-2"),
            "the guard sitting must follow the live hold rather than a stale in-process issue"
        );

        crate::bookkeep::note_finished("stale-cross-project-1");
        crate::with_env_mutation(|| unsafe {
            match prev_run {
                Some(v) => std::env::set_var("XDG_RUNTIME_DIR", v),
                None => std::env::remove_var("XDG_RUNTIME_DIR"),
            }
            match prev_seat {
                Some(v) => std::env::set_var("LJOS_SEAT", v),
                None => std::env::remove_var("LJOS_SEAT"),
            }
            match prev_sess {
                Some(v) => std::env::set_var("LJOS_SESSION_ID", v),
                None => std::env::remove_var("LJOS_SESSION_ID"),
            }
        });
    }
}
