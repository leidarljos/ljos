//! Child deadlines under an armed tool bound.
//!
//! A stall names the child clock. `failure()` stays empty while the bound
//! still has time. `call_deadline::stop` is the CLI exit, so these tests
//! keep running and read the error.

use std::path::Path;
use std::time::{Duration, Instant};

use super::bookkeep;
use super::call_deadline;
use super::digest;
use super::output_wrap::Width;
use super::tool_bound;

fn script(dir: &Path, name: &str, body: &str) {
    crate::install_executable(&dir.join(name), body).unwrap();
}

fn sleeping_vissue(dir: &Path, log: &Path) {
    script(
        dir,
        "vissue",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"vissue $*\" >> '{}'\nsleep 8\nexit 0\n",
            log.display()
        ),
    );
}

fn arm_and_path(dir: &Path) -> tool_bound::ThreadGuard {
    crate::disarm_wall();
    tool_bound::disarm();
    let path = format!("{}:/usr/bin:/bin", dir.display());
    // SAFETY: the caller holds `env_guard`.
    unsafe {
        std::env::set_var("PATH", &path);
        std::env::remove_var("LJOS_IN_HOOK");
        std::env::remove_var("LJOS_PROJECT");
        std::env::remove_var("VISSUE_ROOT");
        std::env::remove_var("ISSUE_ROOT");
    }
    tool_bound::arm(Duration::from_secs(30))
}

fn stall_text(err: &anyhow::Error) -> String {
    err.to_string()
}

/// `vissue create`, `append`, and `edit` at 400 ms, and `note` past the
/// retry budget, return the stall line. The process stays up and
/// `failure()` stays empty.
#[test]
fn exit_on_create_returns_the_stall_line() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let log = root.path().join("calls.log");
    sleeping_vissue(root.path(), &log);
    let _bound = arm_and_path(root.path());
    for (verb, args, needle) in [
        (
            "create",
            vec!["create", "probe-title"],
            "the tracker was not written",
        ),
        (
            "append",
            vec!["append", "probe-b", "line"],
            "the tracker was not written",
        ),
        (
            "edit",
            vec!["edit", "probe-b", "line"],
            "the tracker was not written",
        ),
    ] {
        tool_bound::disarm();
        let _bound = tool_bound::arm(Duration::from_secs(30));
        let started = Instant::now();
        let err = super::run_captured_within("vissue", &args, None, Duration::from_millis(400))
            .expect_err(verb);
        let text = stall_text(&err);
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "{verb} waited {:?}",
            started.elapsed()
        );
        assert!(
            call_deadline::stalled(&text) && text.contains(needle),
            "{verb}: {text}"
        );
        assert!(
            tool_bound::failure().is_none(),
            "{verb}: {:?}",
            tool_bound::failure()
        );
    }
    tool_bound::disarm();
    let _bound = tool_bound::arm(Duration::from_secs(30));
    let started = Instant::now();
    let err = super::run_captured_within(
        "vissue",
        &["note", "probe-b", "a note"],
        None,
        Duration::from_millis(4200),
    )
    .expect_err("note");
    let text = stall_text(&err);
    assert!(
        started.elapsed() < Duration::from_secs(8),
        "note waited {:?}",
        started.elapsed()
    );
    assert!(
        call_deadline::stalled(&text) && text.contains("the note was not written"),
        "{text}"
    );
    assert!(
        tool_bound::failure().is_none(),
        "{:?}",
        tool_bound::failure()
    );
    let _ = log;
}

/// A 2 s `vissue claim` under a 3 s tool bound returns inside that bound.
/// `failure()` is set only when the bound itself is spent.
#[test]
fn claim_overrun_stays_inside_the_tool_bound() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let log = root.path().join("calls.log");
    sleeping_vissue(root.path(), &log);
    crate::disarm_wall();
    tool_bound::disarm();
    let path = format!("{}:/usr/bin:/bin", root.path().display());
    unsafe {
        std::env::set_var("PATH", path);
    }
    let _bound = tool_bound::arm(Duration::from_secs(3));
    let started = Instant::now();
    let err = super::run_captured_within(
        "vissue",
        &["claim", "probe-b"],
        None,
        Duration::from_secs(2),
    )
    .expect_err("claim");
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_millis(3300),
        "overran the 3 s tool bound: {elapsed:?}: {err}"
    );
    let text = stall_text(&err);
    assert!(
        call_deadline::stalled(&text) || text.contains("timed out"),
        "{text}"
    );
    if let Some(line) = tool_bound::failure() {
        let left = tool_bound::remaining().unwrap_or_default();
        assert!(
            left <= Duration::from_millis(400),
            "marked the tool spent with {left:?} left ({line})"
        );
    }
}

fn plain_success(ok_without_stall: bool, failure: &Option<String>, text: &str) -> bool {
    ok_without_stall
        && failure.is_none()
        && !call_deadline::stalled(text)
        && !text.contains("timed out")
}

/// `ljos_note` with no id, after a `vissue claims` stall, is not a plain success.
#[test]
fn swallow_note_surfaces_the_stall() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let log = root.path().join("calls.log");
    sleeping_vissue(root.path(), &log);
    crate::disarm_wall();
    tool_bound::disarm();
    let path = format!("{}:/usr/bin:/bin", root.path().display());
    let home = root.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    unsafe {
        std::env::set_var("PATH", path);
        std::env::set_var("HOME", &home);
        std::env::set_var("XDG_STATE_HOME", home.join("state"));
        std::env::remove_var("LJOS_IN_HOOK");
        std::env::remove_var("LJOS_SEAT");
        std::env::remove_var("LJOS_HOLD");
        std::env::set_var("LJOS_TRACKER_LOCK_WAIT", "2");
    }
    let _bound = tool_bound::arm(Duration::from_secs(30));
    let started = Instant::now();
    let result = bookkeep::note_issue(None);
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_secs(8),
        "note held for {elapsed:?}: {result:?}"
    );
    let failure = tool_bound::failure();
    let err_text = match &result {
        Err(text) => text.clone(),
        Ok(text) => text.clone(),
    };
    let unattached = matches!(result, Err(ref text) if text == "ljos_note: pass an issue id");
    assert!(
        !plain_success(unattached, &failure, &err_text),
        "plain success: {result:?} failure={failure:?}"
    );
    let shown = if unattached {
        failure.clone().unwrap_or_default()
    } else {
        err_text
    };
    assert!(
        call_deadline::stalled(&shown) || shown.contains("timed out"),
        "stall missing: {shown} result={result:?} failure={failure:?}"
    );
}

fn git(dir: &Path, args: &[&str]) {
    let out = crate::git_cmd()
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// `ljos_digest` after a `deedar evidence` stall is not a plain success.
#[test]
fn swallow_digest_surfaces_the_stall() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let log = root.path().join("calls.log");
    script(
        &bin,
        "deedar",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"deedar $*\" >> '{}'\nsleep 8\nexit 0\n",
            log.display()
        ),
    );
    let tracker = root.path().join("tracker");
    std::fs::create_dir_all(tracker.join("Software/probe")).unwrap();
    git(&tracker, &["init", "-q", "-b", "main"]);
    git(&tracker, &["config", "user.email", "seat@example.invalid"]);
    git(&tracker, &["config", "user.name", "seat"]);
    git(&tracker, &["config", "commit.gpgsign", "false"]);
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        tracker.join("Software/probe/issues.org"),
        "* TODO [#C] One\n:PROPERTIES:\n:ID:         probe-b\n:DEEDS:      deed-1\n:END:\n",
    )
    .unwrap();
    git(&tracker, &["add", "."]);
    git(
        &tracker,
        &["commit", "-q", "-m", "chore(issues): probe-b filed"],
    );
    let home = root.path().join("home");
    std::fs::create_dir_all(home.join("state")).unwrap();
    crate::disarm_wall();
    tool_bound::disarm();
    let path = format!("{}:/usr/bin:/bin", bin.display());
    unsafe {
        std::env::set_var("PATH", path);
        std::env::set_var("HOME", &home);
        std::env::set_var("XDG_STATE_HOME", home.join("state"));
        std::env::set_var("XDG_DATA_HOME", home.join("data"));
        std::env::set_var("XDG_CONFIG_HOME", home.join("config"));
        std::env::set_var("VISSUE_ROOT", &tracker);
        std::env::remove_var("ISSUE_ROOT");
        std::env::set_var("PACKSET_URL", "off");
        std::env::set_var("LJOS_TRACKER_GIT", "off");
    }
    let _bound = tool_bound::arm(Duration::from_secs(30));
    let started = Instant::now();
    let result = digest::digest_for_tool(None, false);
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_secs(8),
        "digest held for {elapsed:?}: {result:?}"
    );
    let failure = tool_bound::failure();
    let text = result.as_deref().unwrap_or("").to_string();
    let ok_plain = result.is_ok();
    assert!(
        !plain_success(ok_plain, &failure, &text),
        "plain success: {text} failure={failure:?}"
    );
    let shown = failure.clone().unwrap_or(text.clone());
    assert!(
        call_deadline::stalled(&shown) || shown.contains("timed out"),
        "stall missing: shown={shown} text={text} failure={failure:?}"
    );
}

/// `ljos finish` with a lesson, after `claimdag get` stalls, is not a
/// success that says the ticket is not claimed.
#[test]
fn finish_after_a_claim_stall_is_not_an_unclaimed_success() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    script(
        &bin,
        "claimdag",
        "#!/bin/sh\ncase \"$1\" in\n  get) sleep 8; echo 'not found' >&2; exit 1 ;;\nesac\necho '[]'\nexit 0\n",
    );
    script(
        &bin,
        "vissue",
        "#!/bin/sh\nprintf '%s\\n' '{\"id\":\"demo-open\",\"title\":\"Pick a codec\",\"state\":\"TODO\"}'\nexit 0\n",
    );
    let tracker = root.path().join("tracker");
    let project = tracker.join("Software/demo");
    std::fs::create_dir_all(&project).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        project.join("issues.org"),
        "\
#+TITLE: demo
#+VISSUE: 1
#+CATEGORY: demo
#+TODO: TODO STARTED | DONE CANCELLED

* TODO [#C] Pick a codec
:PROPERTIES:
:ID:         demo-open
:END:
",
    )
    .unwrap();
    let home = root.path().join("home");
    std::fs::create_dir_all(home.join("state")).unwrap();
    crate::disarm_wall();
    tool_bound::disarm();
    let path = format!("{}:/usr/bin:/bin", bin.display());
    unsafe {
        std::env::set_var("PATH", path);
        std::env::set_var("HOME", &home);
        std::env::set_var("XDG_STATE_HOME", home.join("state"));
        std::env::set_var("XDG_CONFIG_HOME", home.join("config"));
        std::env::set_var("XDG_DATA_HOME", home.join("data"));
        std::env::set_var("VISSUE_ROOT", &tracker);
        std::env::set_var("LJOS_TRACKER_GIT", "off");
        std::env::set_var("PACKSET_URL", "off");
        std::env::set_var("LJOS_SEAT", "ada");
        std::env::remove_var("LJOS_IN_HOOK");
    }
    let _bound = tool_bound::arm(Duration::from_secs(30));
    let started = Instant::now();
    let result = super::finish(
        "demo-open",
        "done",
        Some("The codec is one file."),
        None,
        false,
        0.5,
        "ada",
        None,
        false,
        false,
        Width::FIXED,
    );
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_secs(8),
        "finish held for {elapsed:?}: {result:?}"
    );
    match result {
        Ok(text) => panic!("success says the ticket is not claimed:\n{text}"),
        Err(err) => {
            let text = format!("{err:#}");
            assert!(!text.contains("is not claimed"), "{text}");
            assert!(
                call_deadline::stalled(&text) || text.contains("timed out"),
                "{text}"
            );
        }
    }
}

/// A close whose holder read stalls and whose `claimdag complete` answers
/// removes the pending file and prints no `claim-pending:` line.
///
/// The first `claimdag get` answers and every later one sleeps. Under the
/// tool bound, the 1 s call cap returns the holder read's stall, so the
/// finish answers `Ok` with its claim graph wait line. The complete still
/// ran, so the claim graph ended the claim.
#[test]
fn a_close_whose_holder_read_stalls_drops_the_pending_claim() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    let home = root.path().join("home");
    let run = root.path().join("run");
    for dir in [&bin, &home, &run] {
        std::fs::create_dir_all(dir).unwrap();
    }
    let tracker = root.path().join("tracker");
    let layout = vissue_core::Layout::new(&tracker, "Software");
    std::fs::create_dir_all(layout.projects_dir()).unwrap();
    vissue_core::ops::create(&layout, "probe", "close the probe", Default::default()).unwrap();
    let issues = layout.project_issues_path("probe");
    let issue = vissue_core::IssueDoc::parse_file("probe", &issues)
        .unwrap()
        .headings[0]
        .id
        .clone();
    let org = std::fs::read_to_string(&issues)
        .unwrap()
        .replacen("* TODO ", "* STARTED ", 1);
    let end = org.find(":END:").expect("properties");
    let org = format!(
        "{}:CLAIMED_BY: saddle\n:END:\n:LOGBOOK:\n- Claimed by saddle [2026-12-06 Sun 18:00]\n:END:\n{}",
        &org[..end],
        &org[end + ":END:".len()..]
    );
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&issues, org).unwrap();
    let log = root.path().join("calls.log");
    let answered = root.path().join("answered");
    script(
        &bin,
        "vissue",
        &format!(
            "#!/bin/sh\ncase \"$1\" in\n  identity) printf '%s\\n' 'vissue test' 'root={}' 'prefix=Software' ;;\n  *) exit 0 ;;\nesac\n",
            tracker.display()
        ),
    );
    script(
        &bin,
        "claimdag",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"$1\" >> '{log}'\ncase \"$1\" in\n  get)\n    if [ -e '{answered}' ]; then sleep 5; fi\n    touch '{answered}'\n    echo 'gen=1' ;;\n  complete) echo 'gen=2 status done' ;;\n  list) echo '[]' ;;\n  *) echo 'gen=1' ;;\nesac\n",
            log = log.display(),
            answered = answered.display(),
        ),
    );
    script(&bin, "deedar", "#!/bin/sh\necho head\n");
    crate::disarm_wall();
    tool_bound::disarm();
    // SAFETY: `env_guard` holds the environment lock.
    unsafe {
        std::env::set_var("PATH", format!("{}:/usr/bin:/bin", bin.display()));
        std::env::set_var("HOME", &home);
        std::env::set_var("XDG_CONFIG_HOME", home.join(".config"));
        std::env::set_var("XDG_STATE_HOME", home.join(".state"));
        std::env::set_var("XDG_DATA_HOME", home.join(".data"));
        std::env::set_var("XDG_RUNTIME_DIR", &run);
        std::env::set_var("VISSUE_ROOT", &tracker);
        std::env::set_var("VISSUE_NO_ROUTE", "1");
        std::env::remove_var("ISSUE_ROOT");
        std::env::remove_var("LJOS_IN_HOOK");
        std::env::remove_var("LJOS_PROJECT");
        std::env::set_var("LJOS_TRACKER_GIT", "off");
        std::env::set_var("LJOS_HOOKD", "off");
        std::env::set_var("LJOS_LEASE_SECS", "0");
        std::env::set_var("LJOS_USER_RULES_SYNC", "off");
        std::env::set_var("PACKSET_URL", "off");
        std::env::set_var("PACKSET_AUTH", "off");
        std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
    }
    git(&tracker, &["init", "-q", "-b", "main"]);
    git(&tracker, &["config", "user.email", "seat@example.invalid"]);
    git(&tracker, &["config", "user.name", "seat"]);
    git(&tracker, &["config", "commit.gpgsign", "false"]);
    git(&tracker, &["config", "core.hooksPath", "/dev/null"]);
    git(&tracker, &["add", "."]);
    git(&tracker, &["commit", "-q", "-m", "seed"]);
    // SAFETY: `env_guard` holds the environment lock.
    unsafe {
        std::env::set_var("LJOS_SEAT", "clerk");
    }
    super::seat_roster::add("clerk").unwrap();
    super::seat_roster::add("saddle").unwrap();
    super::seat_roster::grant(
        "saddle",
        &format!("close={issue}"),
        &format!("yes saddle may close {issue}"),
        "2026-12-06T00:00:00Z",
        "clerk",
        None,
    )
    .unwrap();
    // SAFETY: `env_guard` holds the environment lock.
    unsafe {
        std::env::set_var("LJOS_SEAT", "saddle");
        std::env::set_var("LJOS_CALL_TIMEOUT", "1");
        std::env::set_var("LJOS_CLAIM_GRAPH_WAIT", "10");
    }
    let pending = run.join("ljos").join("claim-pending").join(&issue);
    std::fs::create_dir_all(pending.parent().unwrap()).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&pending, "carol\ntracker did not answer in 4s\n").unwrap();
    let _bound = tool_bound::arm(Duration::from_secs(30));
    let started = Instant::now();
    let result = super::finish(
        &issue,
        "done",
        None,
        None,
        false,
        0.5,
        "saddle",
        Some(1),
        true,
        false,
        Width::FIXED,
    );
    let elapsed = started.elapsed();
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    let said = result.unwrap_or_else(|err| panic!("the close failed: {err:#}\n{calls}"));
    assert!(
        elapsed < Duration::from_secs(20),
        "finish held for {elapsed:?}\n{said}"
    );
    assert_eq!(
        calls.lines().filter(|line| *line == "complete").count(),
        1,
        "the close did not complete the node\n{calls}\n{said}"
    );
    assert!(
        said.contains("claim graph did not answer in 10s"),
        "the holder read did not stall\n{calls}\n{said}"
    );
    assert!(!pending.exists(), "the close left the pending file\n{said}");
    assert!(
        !said.contains("claim-pending:"),
        "the answer names a claim the close removed\n{said}"
    );
}

/// A timed-out `vissue note` on a sealed ticket reads the ticket back with
/// `vissue show`. That show is stopped before the call returns. A show
/// left running would wait the call cap with no tool bound and then exit
/// the whole process, an MCP server included.
#[cfg(unix)]
#[test]
fn a_sealed_read_back_does_not_outlive_the_call() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let show_pid = root.path().join("show.pid");
    script(
        &bin,
        "vissue",
        &format!(
            "#!/bin/sh\nif [ \"$1\" = show ]; then echo $$ > '{}'; fi\nexec sleep 30\n",
            show_pid.display()
        ),
    );
    let tracker = root.path().join("tracker");
    std::fs::create_dir_all(tracker.join("Software/probe/issues/probe-b.sealed")).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    crate::disarm_wall();
    tool_bound::disarm();
    put_dir_on_path(&bin);
    // SAFETY: `env_guard` holds the environment lock.
    unsafe {
        std::env::set_var("VISSUE_ROOT", &tracker);
        std::env::remove_var("ISSUE_ROOT");
        std::env::remove_var("LJOS_IN_HOOK");
        std::env::set_var("LJOS_TRACKER_GIT", "off");
    }
    assert!(super::sealed_dir_for("probe-b").is_some(), "not sealed");

    let _bound = tool_bound::arm(Duration::from_millis(1500));
    let started = Instant::now();
    let err = super::run_captured_within(
        "vissue",
        &["note", "probe-b", "a note"],
        None,
        Duration::from_millis(400),
    )
    .expect_err("note");
    let elapsed = started.elapsed();
    assert!(
        elapsed < Duration::from_secs(3),
        "note waited {elapsed:?}: {err}"
    );
    let pid: i32 = std::fs::read_to_string(&show_pid)
        .expect("the read-back did not run `vissue show`")
        .trim()
        .parse()
        .unwrap();
    // SAFETY: signal 0 only asks whether `pid` exists.
    let alive = unsafe { libc::kill(pid, 0) } == 0;
    assert!(
        !alive,
        "`vissue show` {pid} still runs after the call returned"
    );
}

/// `sealed_show_wait` returns `left` at 2 s with the wall disarmed.
/// `arm_wall_budget_for` at `Duration::ZERO` makes the wait `None`.
/// A live wall of 300 ms caps a 5 s `left` at 300 ms.
#[test]
fn sealed_show_wait_follows_the_armed_wall() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    crate::disarm_wall();
    tool_bound::disarm();
    // SAFETY: `env_guard` is the environment lock for this test.
    unsafe {
        std::env::remove_var("LJOS_CALL_TIMEOUT");
    }
    assert_eq!(
        super::sealed_show_wait(Duration::from_secs(2)),
        Some(Duration::from_secs(2))
    );
    {
        let _wall = super::arm_wall_budget_for(Duration::ZERO, "hook wall budget");
        assert_eq!(super::sealed_show_wait(Duration::from_secs(5)), None);
    }
    let _wall = super::arm_wall_budget_for(Duration::from_millis(300), "hook wall budget");
    let got = super::sealed_show_wait(Duration::from_secs(5)).expect("300 ms wall");
    assert!(
        got <= Duration::from_millis(300) && got >= Duration::from_millis(1),
        "{got:?}"
    );
}

/// A spent wall makes `tracker_show_within` return `None`.
/// `tracker_show_within` starts no `vissue show`, so the stub writes no pid.
/// `capture_child` names `vissue` as the tool stage before it starts a child.
/// The stage still names the probe afterwards, so no child started.
#[cfg(unix)]
#[test]
fn a_spent_wall_starts_no_sealed_show() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let show_pid = root.path().join("show.pid");
    script(
        &bin,
        "vissue",
        &format!(
            "#!/bin/sh\nif [ \"$1\" = show ]; then echo $$ > '{}'; fi\nexec sleep 30\n",
            show_pid.display()
        ),
    );
    let tracker = root.path().join("tracker");
    std::fs::create_dir_all(tracker.join("Software/probe/issues/probe-b.sealed")).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    crate::disarm_wall();
    tool_bound::disarm();
    put_dir_on_path(&bin);
    // SAFETY: `env_guard` is the environment lock for this test.
    unsafe {
        std::env::set_var("VISSUE_ROOT", &tracker);
        std::env::remove_var("ISSUE_ROOT");
        std::env::remove_var("LJOS_IN_HOOK");
        std::env::set_var("LJOS_TRACKER_GIT", "off");
    }
    assert!(super::sealed_dir_for("probe-b").is_some(), "not sealed");
    let _bound = tool_bound::arm(Duration::from_secs(30));
    tool_bound::note("spent-wall probe");
    let _wall = super::arm_wall_budget_for(Duration::ZERO, "hook wall budget");
    let started = Instant::now();
    let got = super::tracker_show_within("probe-b", Duration::from_secs(5));
    let elapsed = started.elapsed();
    assert!(got.is_none(), "{got:?}");
    assert!(elapsed < Duration::from_secs(1), "show waited {elapsed:?}");
    std::thread::sleep(Duration::from_millis(300));
    if show_pid.is_file() {
        let raw = std::fs::read_to_string(&show_pid).unwrap_or_default();
        let pid: i32 = raw.trim().parse().unwrap_or(0);
        if pid > 0 {
            // SAFETY: `SIGKILL` stops only the pid the stub wrote.
            unsafe { libc::kill(pid, libc::SIGKILL) };
        }
        panic!("`vissue show` {pid} started on a spent wall");
    }
    assert_eq!(tool_bound::timeout_line(), "spent-wall probe timed out");
}

/// Child waits for a test whose stub has to start inside the wait,
/// shortest first.
/// The stub writes its marker as it starts, and the bound reads zero once
/// the marker exists.
/// On a loaded macOS runner the stub had not written it after 400 ms.
/// The child was stopped first, so the bound never ran out and the
/// spent-bound mark did not run.
/// A wait that ends on a stall line and no marker runs again at the next
/// length.
const STUB_START_WAITS: [Duration; 3] = [
    Duration::from_millis(400),
    Duration::from_secs(2),
    Duration::from_secs(8),
];

/// Added to the child wait for the elapsed cap.
/// It covers the stop, the reap and the reads after the wait.
const ELAPSED_CAP_MARGIN: Duration = Duration::from_secs(3);

/// The stub sleeps past the longest of [`STUB_START_WAITS`], so every
/// wait ends with the child still running.
fn marked_sleeper(dir: &Path, name: &str, marker: &Path) {
    script(
        dir,
        name,
        &format!("#!/bin/sh\n: > '{}'\nsleep 30\nexit 0\n", marker.display()),
    );
}

fn put_dir_on_path(dir: &Path) {
    let path = format!("{}:/usr/bin:/bin", dir.display());
    // SAFETY: the caller holds `env_guard`.
    unsafe {
        std::env::set_var("PATH", &path);
        std::env::remove_var("LJOS_CALL_TIMEOUT");
    }
}

/// What the run that [`spent_after_start`] kept saw.
/// Its bound stays armed until this drops.
struct SpentRun {
    text: String,
    wait: Duration,
    elapsed: Duration,
    _bound: tool_bound::ThreadGuard,
}

/// Run `call` with each wait in [`STUB_START_WAITS`], under a fresh 30 s
/// bound that reads zero once `marker` exists.
/// Keep the first run whose stub wrote `marker`, or whose text is not a
/// stall line.
fn spent_after_start(marker: &Path, mut call: impl FnMut(Duration) -> String) -> SpentRun {
    for wait in STUB_START_WAITS {
        tool_bound::disarm();
        let bound = tool_bound::arm(Duration::from_secs(30));
        tool_bound::ticket()
            .expect("armed")
            .expire_once_file(marker);
        let started = Instant::now();
        let text = call(wait);
        let elapsed = started.elapsed();
        if marker.is_file() || !call_deadline::stalled(&text) {
            return SpentRun {
                text,
                wait,
                elapsed,
                _bound: bound,
            };
        }
    }
    panic!(
        "the stub never wrote {} inside any of {STUB_START_WAITS:?}",
        marker.display()
    );
}

/// The run kept under a bound that ran out once the child started.
/// The stall line comes back, the bound reads zero, and `failure()`
/// stores that same line.
fn assert_spent_run(run: &SpentRun, marker: &Path, what: &str) {
    assert!(call_deadline::stalled(&run.text), "{what}: {}", run.text);
    assert!(marker.is_file(), "child marker missing");
    assert!(
        run.elapsed >= run.wait * 7 / 8 && run.elapsed < run.wait + ELAPSED_CAP_MARGIN,
        "{what} waited {:?} on a {:?} wait: {}",
        run.elapsed,
        run.wait,
        run.text
    );
    let left = tool_bound::remaining().unwrap_or_default();
    assert!(left.is_zero(), "expired bound still had {left:?}");
    assert_eq!(
        tool_bound::failure().as_deref(),
        Some(run.text.as_str()),
        "failure {:?} err {}",
        tool_bound::failure(),
        run.text
    );
}

fn pause_cmd() -> std::process::Command {
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let cmd = std::process::Command::new("pause");
    cmd
}

/// The test spends a 30 s tool bound once the `vissue create` child has
/// started.
/// `failure()` records the stall line.
/// The same 400 ms wait, with the bound left running, returns the stall
/// line with tool time left and `failure()` empty.
#[test]
fn a_bound_spent_during_a_child_wait_is_marked() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let marker = root.path().join("started");
    crate::disarm_wall();
    tool_bound::disarm();
    marked_sleeper(root.path(), "vissue", &marker);
    put_dir_on_path(root.path());

    // Before the marker exists, reads keep the clock, the `attempt_limit`
    // read before the spawn among them. Once it exists, the next
    // `remaining` read returns zero, and the check after the wait reads
    // that zero again.
    let run = spent_after_start(&marker, |wait| {
        let err = super::run_captured_within("vissue", &["create", "probe-title"], None, wait)
            .expect_err("create");
        stall_text(&err)
    });
    assert_spent_run(&run, &marker, "create");

    tool_bound::disarm();
    let _bound = tool_bound::arm(Duration::from_secs(30));
    let started = Instant::now();
    let err = super::run_captured_within(
        "vissue",
        &["create", "probe-title"],
        None,
        Duration::from_millis(400),
    )
    .expect_err("create");
    let elapsed = started.elapsed();
    assert!(
        elapsed >= Duration::from_millis(350)
            && elapsed < Duration::from_millis(400) + ELAPSED_CAP_MARGIN,
        "open bound waited {elapsed:?}: {err}"
    );
    let text = stall_text(&err);
    assert!(call_deadline::stalled(&text), "{text}");
    assert!(
        tool_bound::failure().is_none(),
        "{:?}",
        tool_bound::failure()
    );
    let left = tool_bound::remaining().unwrap_or_default();
    assert!(left > Duration::from_secs(20), "open bound left {left:?}");
}

/// A spawn that blocks counts against the wait.
/// Each child sleeps 2 s before it execs.
/// Under a 3 s wait the stall comes about 3 s after the call, not 3 s after
/// the child started.
/// Under a 400 ms wait it comes before the spawn returns.
#[test]
fn a_slow_spawn_counts_against_the_child_wait() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let marker = root.path().join("started");
    crate::disarm_wall();
    tool_bound::disarm();
    marked_sleeper(root.path(), "vissue", &marker);
    put_dir_on_path(root.path());
    let _bound = tool_bound::arm(Duration::from_secs(30));
    let _slow = super::delay_spawns_for_test(Duration::from_secs(2));

    for wait in [Duration::from_secs(3), Duration::from_millis(400)] {
        let started = Instant::now();
        let err = super::run_captured_within("vissue", &["create", "probe-title"], None, wait)
            .expect_err("create");
        let elapsed = started.elapsed();
        let text = stall_text(&err);
        assert!(call_deadline::stalled(&text), "{text}");
        assert!(
            elapsed < wait + Duration::from_millis(1200),
            "create waited {elapsed:?} on a {wait:?} wait with a 2 s spawn: {text}"
        );
    }
    assert!(
        tool_bound::failure().is_none(),
        "{:?}",
        tool_bound::failure()
    );
}

/// The setup before the spawn counts against the first wait too.
/// The setup takes 2 s and the child sleeps 3 s before it execs.
/// Under a 3 s wait the stall comes about 3 s after the call, not 3 s after
/// the setup.
#[test]
fn a_slow_setup_counts_against_the_child_wait() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let marker = root.path().join("started");
    crate::disarm_wall();
    tool_bound::disarm();
    marked_sleeper(root.path(), "vissue", &marker);
    put_dir_on_path(root.path());
    let _bound = tool_bound::arm(Duration::from_secs(30));
    let _setup = super::delay_setup_for_test(Duration::from_secs(2));
    let _slow = super::delay_spawns_for_test(Duration::from_secs(3));

    let wait = Duration::from_secs(3);
    let started = Instant::now();
    let err = super::run_captured_within("vissue", &["create", "probe-title"], None, wait)
        .expect_err("create");
    let elapsed = started.elapsed();
    let text = stall_text(&err);
    assert!(call_deadline::stalled(&text), "{text}");
    assert!(
        elapsed < wait + Duration::from_millis(1200),
        "create waited {elapsed:?} on a {wait:?} wait after a 2 s setup and a 3 s spawn: {text}"
    );
}

fn sleep_cmd(secs: &str) -> std::process::Command {
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut cmd = std::process::Command::new("sleep");
    cmd.arg(secs);
    cmd
}

/// The test spends a 30 s bound once the `output_within` child has
/// started.
/// `failure()` records the stall line this function returns.
/// The same 400 ms wait, with the bound left running, returns the stall
/// line with tool time left and `failure()` empty.
#[test]
fn output_within_marks_a_bound_spent_during_the_wait() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let marker = root.path().join("started");
    crate::disarm_wall();
    tool_bound::disarm();
    marked_sleeper(root.path(), "pause", &marker);
    put_dir_on_path(root.path());

    let run = spent_after_start(&marker, |wait| {
        super::output_within(pause_cmd(), None, wait)
            .expect_err("pause")
            .to_string()
    });
    assert_spent_run(&run, &marker, "pause");

    let marker = root.path().join("started-open");
    marked_sleeper(root.path(), "pause", &marker);
    tool_bound::disarm();
    let _bound = tool_bound::arm(Duration::from_secs(30));
    let started = Instant::now();
    let err =
        super::output_within(pause_cmd(), None, Duration::from_millis(400)).expect_err("pause");
    let elapsed = started.elapsed();
    assert!(
        elapsed >= Duration::from_millis(350)
            && elapsed < Duration::from_millis(400) + ELAPSED_CAP_MARGIN,
        "open bound waited {elapsed:?}: {err}"
    );
    let text = err.to_string();
    assert!(call_deadline::stalled(&text), "{text}");
    assert!(
        tool_bound::failure().is_none(),
        "{:?}",
        tool_bound::failure()
    );
    let left = tool_bound::remaining().unwrap_or_default();
    assert!(left > Duration::from_secs(20), "open bound left {left:?}");
}

/// When the tool bound is the shorter clock from the start, `output_within`
/// records the stall line it returns.
#[test]
fn output_within_records_the_line_it_returns() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    crate::disarm_wall();
    tool_bound::disarm();
    // SAFETY: `env_guard` holds the environment lock.
    unsafe {
        std::env::remove_var("LJOS_CALL_TIMEOUT");
    }
    let _bound = tool_bound::arm(Duration::from_millis(250));
    let err =
        super::output_within(sleep_cmd("30"), None, Duration::from_secs(2)).expect_err("sleep");
    let text = err.to_string();
    assert!(call_deadline::stalled(&text), "{text}");
    assert_eq!(tool_bound::failure().as_deref(), Some(text.as_str()));
    assert!(
        tool_bound::remaining().unwrap_or_default() <= Duration::from_millis(50),
        "{:?}",
        tool_bound::remaining()
    );
}

/// The call cap under a longer tool bound returns the stall line.
/// `hook budget spent` is the thread-wall line.
#[test]
fn a_call_cap_under_a_longer_tool_bound_returns_the_stall_line() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    crate::disarm_wall();
    tool_bound::disarm();
    // SAFETY: `env_guard` holds the environment lock.
    unsafe {
        std::env::set_var("LJOS_CALL_TIMEOUT", "1");
    }
    let _bound = tool_bound::arm(Duration::from_secs(5));
    let started = Instant::now();
    let err = super::bounded_output(&mut sleep_cmd("30")).expect_err("sleep");
    let elapsed = started.elapsed();
    assert!(
        elapsed >= Duration::from_millis(800) && elapsed < Duration::from_secs(4),
        "waited {elapsed:?}: {err}"
    );
    let text = err.to_string();
    let want = call_deadline::stall_line("sleep", &["30"], Duration::from_secs(1));
    assert_eq!(text, want);
    assert!(
        tool_bound::failure().is_none(),
        "{:?}",
        tool_bound::failure()
    );
    let left = tool_bound::remaining().unwrap_or_default();
    assert!(
        left > Duration::from_millis(500),
        "call cap left {left:?} on the tool bound"
    );
}

/// A thread wall shorter than the tool bound is `hook budget spent`.
#[test]
fn a_thread_wall_reports_hook_budget_spent() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    crate::disarm_wall();
    tool_bound::disarm();
    // SAFETY: `env_guard` holds the environment lock.
    unsafe {
        std::env::remove_var("LJOS_CALL_TIMEOUT");
    }
    let _wall = super::arm_wall_budget_for(Duration::from_millis(200), "hook wall budget");
    let _bound = tool_bound::arm(Duration::from_secs(30));
    let started = Instant::now();
    let err = super::bounded_output(&mut sleep_cmd("30")).expect_err("sleep");
    let elapsed = started.elapsed();
    assert!(
        elapsed >= Duration::from_millis(150) && elapsed < Duration::from_secs(2),
        "wall waited {elapsed:?}: {err}"
    );
    assert_eq!(err.to_string(), "hook budget spent");
    assert!(
        tool_bound::failure().is_none(),
        "{:?}",
        tool_bound::failure()
    );
    let left = tool_bound::remaining().unwrap_or_default();
    assert!(
        left > Duration::from_secs(20),
        "thread wall marked the tool bound, left {left:?}"
    );
}

/// `attempt_limit` reads `tool_bound::remaining` once and does not mark
/// `tool_spent` when the thread wall is shorter by less than two milliseconds.
#[test]
fn attempt_limit_reads_tool_bound_once_and_keeps_a_close_thread_wall() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    crate::disarm_wall();
    tool_bound::disarm();
    // SAFETY: `env_guard` holds the environment lock.
    unsafe {
        std::env::remove_var("LJOS_CALL_TIMEOUT");
    }

    let _bound = tool_bound::arm(Duration::from_millis(500));
    let ticket = tool_bound::ticket().expect("armed");
    ticket.hold_after(2);
    let started = Instant::now();
    let limit = super::attempt_limit(Duration::from_secs(5));
    assert!(
        started.elapsed() < tool_bound::HOLD_LIMIT / 2,
        "attempt_limit read remaining more than once: {:?}",
        started.elapsed()
    );
    assert!(limit.tool_spent);

    tool_bound::disarm();
    let _wall = super::arm_wall_budget_for(Duration::from_millis(500), "hook wall budget");
    let _bound = tool_bound::arm(Duration::from_micros(501_500));
    let limit = super::attempt_limit(Duration::from_secs(5));
    assert!(
        !limit.tool_spent,
        "close thread wall was attributed to tool_bound: wait={:?}",
        limit.wait
    );
}
