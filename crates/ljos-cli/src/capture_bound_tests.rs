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

/// `vissue create`, `append`, and `edit` at 400 ms return the stall line.
/// A 4.2 s `note` returns the retry line after one retry.
/// The retry budget fits that retry, and a second one does not fit.
/// The process stays up and `failure()` stays empty.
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
    // The note is not on the ticket yet, so the read is missing.
    let tracker = root.path().join("tracker");
    let project = tracker.join("Software/probe");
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
#+TITLE: probe
#+VISSUE: 1
#+CATEGORY: probe
#+TODO: TODO STARTED | DONE CANCELLED

* TODO [#C] Probe
:PROPERTIES:
:ID:         probe-b
:END:
",
    )
    .unwrap();
    // SAFETY: the caller holds `env_guard`.
    unsafe {
        std::env::set_var("VISSUE_ROOT", &tracker);
        std::env::set_var("VISSUE_NO_ROUTE", "1");
        std::env::set_var("LJOS_TRACKER_GIT", "off");
    }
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
        started.elapsed() < Duration::from_secs(10),
        "note waited {:?}",
        started.elapsed()
    );
    assert_eq!(
        text,
        super::tracker_retry_line(1, &["note", "probe-b", "a note"]),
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
    // The claim is not on the ticket, so the read is missing.
    let tracker = root.path().join("tracker");
    let project = tracker.join("Software/probe");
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
#+TITLE: probe
#+VISSUE: 1
#+CATEGORY: probe
#+TODO: TODO STARTED | DONE CANCELLED

* TODO [#C] Probe
:PROPERTIES:
:ID:         probe-b
:END:
",
    )
    .unwrap();
    crate::disarm_wall();
    tool_bound::disarm();
    let path = format!("{}:/usr/bin:/bin", root.path().display());
    unsafe {
        std::env::set_var("PATH", path);
        std::env::set_var("VISSUE_ROOT", &tracker);
        std::env::set_var("VISSUE_NO_ROUTE", "1");
        std::env::set_var("LJOS_TRACKER_GIT", "off");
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
    // The stub sleeps 8 s, and this stays under that sleep.
    assert!(
        elapsed < Duration::from_secs(5),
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
        "{}:CLAIMED_BY: saddle\n:DEEDS:      deed-probe\n:END:\n:LOGBOOK:\n- Claimed by saddle [2026-12-06 Sun 18:00]\n:END:\n{}",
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
            "#!/bin/sh\ncase \"$1\" in\n  identity) printf '%s\\n' 'vissue test' 'root={}' 'prefix=Software' ;;\n  vote) printf '%s' '[{{\"agent\":\"saddle\",\"choice\":\"ship\"}},{{\"agent\":\"clerk\",\"choice\":\"ship\"}}]' ;;\n  *) exit 0 ;;\nesac\n",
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
    // A show that waits runs toward the 5 s passed to tracker_show_within.
    assert!(elapsed < Duration::from_secs(3), "show waited {elapsed:?}");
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

#[test]
fn setup_counts_once_against_a_shorter_tool_wall() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    crate::disarm_wall();
    tool_bound::disarm();
    script(root.path(), "probe", "#!/bin/sh\necho ready\n");
    put_dir_on_path(root.path());
    let _bound = tool_bound::arm(Duration::from_secs(5));
    let _setup = super::delay_setup_for_test(Duration::from_secs(3));
    let said = super::run_captured_within("probe", &["read"], None, Duration::from_secs(10))
        .expect("two seconds of the tool wall remain after setup");
    assert_eq!(said.stdout.trim(), "ready");
    assert!(tool_bound::failure().is_none());
}

#[test]
fn an_expired_wait_never_starts_a_spawn() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let mut cmd = sleep_cmd("1");
    let gate = super::SpawnGate::on(&mut cmd).unwrap();
    let _ = super::take_late_stops_for_test();
    assert!(matches!(
        super::spawn_within(cmd, &gate, Duration::ZERO),
        super::Spawned::Late(false)
    ));
    assert!(super::take_late_stops_for_test().is_empty());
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

/// A tracker at `VISSUE_ROOT` with one open ticket, `demo-open`, and a
/// `vissue` on `PATH` that logs each call to the returned file and answers
/// at once.
fn late_spawn_board(root: &Path) -> (std::path::PathBuf, tool_bound::ThreadGuard) {
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let log = root.join("calls.log");
    script(
        &bin,
        "vissue",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"vissue $*\" >> '{}'\necho ok\nexit 0\n",
            log.display()
        ),
    );
    let tracker = root.join("tracker");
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
    let bound = arm_and_path(&bin);
    // SAFETY: the caller has taken `env_guard`.
    unsafe {
        std::env::set_var("VISSUE_ROOT", &tracker);
        std::env::set_var("VISSUE_NO_ROUTE", "1");
        std::env::set_var("LJOS_TRACKER_GIT", "off");
        std::env::remove_var("LJOS_TRACKER_VERB_WAIT");
    }
    (log, bound)
}

fn logged_calls(log: &Path) -> Vec<String> {
    std::fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

/// A first spawn that is still blocked when its wait runs out is tried
/// again, as a stall after the spawn is.
/// Only that first child sleeps before exec, for 12 s.
/// The wait is 6 s, so that spawn is the late one.
/// The retry has no pre_exec sleep.
/// A loaded macOS host has taken about 4 s to start a child, and 6 s covers
/// that start.
/// The retry budget is 13 s.
/// A 4 s setup delay is part of the first wait.
/// With it, that wait's age, the 120 ms backoff and the next 6 s wait end
/// near 8.12 s.
/// An age of 4.95 s, which this module has seen, still ends inside the
/// budget.
/// The count waits out the 12 s sleep.
/// A first child that was not stopped runs the tool after that sleep, and
/// one call becomes two.
/// The one retry sleeps the 120 ms backoff first.
#[test]
fn a_late_first_spawn_is_retried() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let (log, _bound) = late_spawn_board(root.path());
    let wait = Duration::from_secs(6);
    let first_sleep = Duration::from_secs(12);
    let setup = Duration::from_secs(4);
    let _slow = super::delay_first_spawn_for_test(first_sleep);
    let _setup = super::delay_setup_for_test(setup);
    let _ = super::take_backoff_slept_for_test();

    let started = Instant::now();
    let said =
        super::run_captured_within("vissue", &["note", "demo-open", "retried note"], None, wait);
    let took = started.elapsed();
    assert!(said.is_ok(), "{said:?}");
    // The first wait ends 6 s after the call starts, and the retry sleeps
    // the 120 ms backoff before its spawn.
    assert!(took >= wait + Duration::from_millis(120), "{took:?}");
    assert_eq!(
        super::take_backoff_slept_for_test(),
        Duration::from_millis(120)
    );
    // Setup, a slow fork, the one-shot sleep, then the tool.
    // A child left running writes its line in that window.
    let settle = setup + Duration::from_secs(4) + first_sleep + Duration::from_secs(2);
    if let Some(rest) = settle.checked_sub(started.elapsed()) {
        std::thread::sleep(rest);
    }
    let calls = logged_calls(&log);
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert!(calls[0].contains("note demo-open"), "{calls:?}");
}

/// A late first spawn whose note is already on the ticket is not written
/// again.
/// This note is the one a killed child could write after exec.
/// The read-back runs before any retry, so the retry never starts.
/// The first child sleeps 12 s before exec, and the wait is 6 s.
/// A loaded macOS host has taken about 4 s to start a child, and 6 s covers
/// that start.
/// The 12 s sleep keeps the wait inside it.
#[test]
fn a_late_spawn_whose_note_landed_is_not_written_again() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let (log, _bound) = late_spawn_board(root.path());
    let tracker = root.path().join("tracker");
    let layout = vissue_core::Layout::new(tracker.as_path(), "Software");
    vissue_core::ops::note(&layout, "demo-open", "landed note").unwrap();
    let _slow = super::delay_first_spawn_for_test(Duration::from_secs(12));

    let said = super::run_captured_within(
        "vissue",
        &["note", "demo-open", "landed note"],
        None,
        Duration::from_secs(6),
    );
    let calls = logged_calls(&log);
    assert!(said.is_ok(), "{said:?}");
    assert!(calls.is_empty(), "the note was written again: {calls:?}");
}

/// A note that starts with a dash follows `--`, and the read-back looks
/// for the note, not for that `--`.
#[test]
fn a_read_back_finds_a_note_written_after_the_separator() {
    use super::ReadBack::{Landed, Missing};
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let left = Duration::from_secs(5);
    let read = |args: &[&str]| super::tracker_read_back(args, None, left, "");
    for (note, args, want) in [
        (
            "--landed note",
            &["note", "demo-open", "--", "--landed note"][..],
            Landed,
        ),
        (
            "--landed note",
            &["note", "demo-open", "--", "--other note"],
            Missing,
        ),
        ("--", &["note", "demo-open", "--", "--"], Landed),
    ] {
        let root = tempfile::tempdir().unwrap();
        let (_log, _bound) = late_spawn_board(root.path());
        let tracker = root.path().join("tracker");
        let layout = vissue_core::Layout::new(tracker.as_path(), "Software");
        vissue_core::ops::note(&layout, "demo-open", note).unwrap();
        assert_eq!(read(args), want, "{note:?} {args:?}");
    }
}

/// A late first spawn whose dash note is already on the ticket is not
/// written again.
/// The timing is the one in
/// [`a_late_spawn_whose_note_landed_is_not_written_again`].
#[test]
fn a_late_spawn_whose_dash_note_landed_is_not_written_again() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let (log, _bound) = late_spawn_board(root.path());
    let tracker = root.path().join("tracker");
    let layout = vissue_core::Layout::new(tracker.as_path(), "Software");
    vissue_core::ops::note(&layout, "demo-open", "--landed note").unwrap();
    let _slow = super::delay_first_spawn_for_test(Duration::from_secs(12));

    let said = super::run_captured_within(
        "vissue",
        &["note", "demo-open", "--", "--landed note"],
        None,
        Duration::from_secs(6),
    );
    let calls = logged_calls(&log);
    assert!(said.is_ok(), "{said:?}");
    assert!(calls.is_empty(), "the note was written again: {calls:?}");
}

/// A spawn that never starts ends in a stall and writes nothing.
/// Every child sleeps 10 s before exec and each wait is 3 s.
/// How many retries fit depends on how late each wait returns on a loaded
/// host, so [`next_attempt_takes_one_retry_inside_the_budget`] checks the
/// count.
#[test]
fn a_late_spawn_that_never_starts_writes_nothing() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let (log, _bound) = late_spawn_board(root.path());
    let _slow = super::delay_spawns_for_test(Duration::from_secs(10));

    let err = super::run_captured_within(
        "vissue",
        &["note", "demo-open", "budget note"],
        None,
        Duration::from_secs(3),
    )
    .expect_err("note");
    let text = stall_text(&err);
    assert!(text.contains("tracker did not answer"), "{text}");
    assert!(logged_calls(&log).is_empty());
    assert!(
        tool_bound::failure().is_none(),
        "{:?}",
        tool_bound::failure()
    );
}

/// A retry is not stopped by the stop byte left for the first child.
/// That child sleeps before its stop check, so the wait ends first and the
/// byte stays in the first child's pipe.
/// The retry builds a new pipe.
/// It has no sleep there, and 6 s covers a host that takes about 4 s to
/// start a child.
/// The budget for a 6 s wait is 13 s.
/// A 4 s setup delay is part of the first wait, so the retry still fits.
/// The check waits out the first child's 12 s sleep.
/// A retry spawned through the first child's gate empties that pipe, so
/// the first child finds no stop byte and goes on to exec.
/// It leaves its mark past the check before the helper kills it.
#[cfg(unix)]
#[test]
fn a_late_retry_is_not_stopped_by_the_first_stop_byte() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let (log, _bound) = late_spawn_board(root.path());
    let first_sleep = Duration::from_secs(12);
    let setup = Duration::from_secs(4);
    let mark = root.path().join("first-past-gate");
    let _slow = super::delay_stop_check_for_test(first_sleep);
    let _setup = super::delay_setup_for_test(setup);
    let _mark = super::mark_past_gate_for_test(&mark);

    let started = Instant::now();
    let said = super::run_captured_within(
        "vissue",
        &["note", "demo-open", "stop byte note"],
        None,
        Duration::from_secs(6),
    );
    assert!(said.is_ok(), "{said:?}");
    let calls = logged_calls(&log);
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert!(calls[0].contains("note demo-open"), "{calls:?}");
    // Setup, a slow fork, the one-shot sleep, then the tool.
    let settle = setup + Duration::from_secs(4) + first_sleep + Duration::from_secs(2);
    if let Some(rest) = settle.checked_sub(started.elapsed()) {
        std::thread::sleep(rest);
    }
    assert!(!mark.exists(), "the first child got past its stop check");
    let calls = logged_calls(&log);
    assert_eq!(calls.len(), 1, "{calls:?}");
}

/// A late child that was stopped before its stop check never ran, so the
/// read-back does not take a matching note already on the ticket as its
/// write.
/// The first child sleeps 12 s before its stop check and the wait is 6 s,
/// so the stop finds no pid and the child is not killed.
/// The retry runs the tool and writes the note.
/// A 4 s setup delay is part of the first wait, so the retry fits in the
/// 13 s budget.
#[test]
fn a_late_spawn_that_never_ran_is_not_read_back() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let (log, _bound) = late_spawn_board(root.path());
    let tracker = root.path().join("tracker");
    let layout = vissue_core::Layout::new(tracker.as_path(), "Software");
    vissue_core::ops::note(&layout, "demo-open", "earlier note").unwrap();
    let _slow = super::delay_stop_check_for_test(Duration::from_secs(12));
    let _setup = super::delay_setup_for_test(Duration::from_secs(4));
    let _ = super::take_late_stops_for_test();

    let said = super::run_captured_within(
        "vissue",
        &["note", "demo-open", "earlier note"],
        None,
        Duration::from_secs(6),
    );
    assert!(said.is_ok(), "{said:?}");
    assert_eq!(super::take_late_stops_for_test(), vec![false]);
    let calls = logged_calls(&log);
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert!(calls[0].contains("note demo-open"), "{calls:?}");
}

/// A late `vissue claim` whose claim is already on the ticket under the
/// same holder is not run again.
/// The read-back is the one a late note uses.
/// The first child sleeps 12 s after its stop check, so it is killed when
/// the 6 s wait ends.
#[test]
fn a_late_spawn_whose_claim_landed_is_not_claimed_again() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let (log, _bound) = late_spawn_board(root.path());
    let tracker = root.path().join("tracker");
    let layout = vissue_core::Layout::new(tracker.as_path(), "Software");
    vissue_core::ops::claim_as(&layout, "demo-open", false, "ada").unwrap();
    let _slow = super::delay_first_spawn_for_test(Duration::from_secs(12));
    let _ = super::take_late_stops_for_test();

    let said = super::run_captured_within(
        "vissue",
        &["claim", "demo-open"],
        Some("ada"),
        Duration::from_secs(6),
    );
    let calls = logged_calls(&log);
    assert!(said.is_ok(), "{said:?}");
    assert_eq!(super::take_late_stops_for_test(), vec![true]);
    assert!(calls.is_empty(), "the claim ran again: {calls:?}");
}

/// A late spawn whose wall cannot fund the backoff and another wait ends
/// on the spent line, with no retry.
/// The 3.5 s wall leaves the first 2 s wait on the child clock.
/// At the stall about 1.5 s is left, under the 2.12 s a retry needs.
#[test]
fn a_late_spawn_without_room_for_a_retry_times_out() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let (log, _bound) = late_spawn_board(root.path());
    let _wall = super::arm_wall_budget_for(Duration::from_millis(3500), "late room");
    let _slow = super::delay_spawns_for_test(Duration::from_secs(10));
    let _ = super::take_late_stops_for_test();

    let err = super::run_captured_within(
        "vissue",
        &["note", "demo-open", "no room note"],
        None,
        Duration::from_secs(2),
    )
    .expect_err("note");
    let text = stall_text(&err);
    assert_eq!(text, "vissue timed out");
    assert_eq!(super::take_late_stops_for_test().len(), 1);
    assert!(logged_calls(&log).is_empty());
    assert!(
        tool_bound::failure().is_none(),
        "{:?}",
        tool_bound::failure()
    );
}

/// A wait over 3.9 s still funds one retry.
/// Each wait here is 5 s, and the budget is two waits plus the room, 11 s.
/// One retry needs the age, the 120 ms backoff and another 5 s wait to end
/// by 11 s, so an age up to 5.88 s takes it.
/// The retry clock gets a fixed age, so no wait has to run.
#[test]
fn next_attempt_funds_one_retry_after_a_long_wait() {
    use super::{AttemptLimit, FiredClock, NextAttempt};
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    crate::disarm_wall();
    tool_bound::disarm();
    for var in [
        "LJOS_TRACKER_VERB_WAIT",
        "LJOS_TRACKER_LOCK_WAIT",
        "LJOS_CALL_TIMEOUT",
    ] {
        // SAFETY: the test has taken `env_guard`.
        unsafe { std::env::remove_var(var) };
    }
    let requested = Duration::from_secs(5);
    let budget = super::tracker_retry_budget(requested);
    assert_eq!(budget, requested * 2 + super::TRACKER_RETRY_ROOM);
    assert_eq!(budget, Duration::from_secs(11));
    assert_eq!(super::attempt_limit(requested).wait, requested);
    let limit = AttemptLimit {
        wait: requested,
        clock: FiredClock::Child,
        tool_spent: false,
    };
    let ms = Duration::from_millis;
    for (age, want) in [
        (ms(5000), NextAttempt::After(ms(120))),
        (ms(5800), NextAttempt::After(ms(120))),
        (ms(5950), NextAttempt::Last),
    ] {
        let got = super::next_attempt(&limit, true, 0, requested, age, budget);
        assert_eq!(got, want, "{age:?}");
    }
}

/// Write `heading` as the only ticket of the board `late_spawn_board` made.
fn board_ticket(root: &Path, heading: &str) {
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        root.join("tracker/Software/demo/issues.org"),
        format!(
            "#+TITLE: demo\n#+VISSUE: 1\n#+CATEGORY: demo\n\
             #+TODO: TODO STARTED | DONE CANCELLED\n\n{heading}"
        ),
    )
    .unwrap();
}

/// The read-back names a write it can see as landed or missing.
/// An update that sets no state, a block and a ticket that is not there are
/// unknown.
/// An update that sets the state and another flag is unknown too.
/// A release with no holder is unknown too.
/// A `CANCELLED` ticket shows a close and a cancel as landed.
#[test]
fn a_read_back_says_landed_missing_or_unknown() {
    use super::ReadBack::{Landed, Missing, Unknown};
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    // Each heading gets its own board, so no read sees an older file.
    let board = |heading: &str| {
        let root = tempfile::tempdir().unwrap();
        let (_log, bound) = late_spawn_board(root.path());
        board_ticket(root.path(), heading);
        (root, bound)
    };
    let left = Duration::from_secs(5);
    let read = |args: &[&str], who: Option<&str>| super::tracker_read_back(args, who, left, "");
    let todo = "* TODO [#C] Pick a codec\n:PROPERTIES:\n:ID:         demo-open\n:END:\n";
    let todo_board = board(todo);
    for (args, who, want) in [
        (&["show", "demo-open"][..], None, Missing),
        (&["close", "demo-open"], None, Missing),
        (&["cancel", "demo-open"], None, Missing),
        (&["update", "demo-open", "-s", "DONE"], None, Missing),
        (&["update", "demo-open", "-t", "bug"], None, Unknown),
        (&["update", "demo-open"], None, Unknown),
        (
            &["update", "demo-open", "-s", "DONE", "-t", "bug"],
            None,
            Unknown,
        ),
        (
            &["update", "demo-open", "-s", "DONE", "--block", "demo-two"],
            None,
            Unknown,
        ),
        (
            &["update", "demo-open", "-t", "bug", "-s", "DONE"],
            None,
            Unknown,
        ),
        (&["block", "demo-open", "--on", "demo-two"], None, Unknown),
        (&["note", "demo-gone", "a note"], None, Unknown),
        (&["release", "demo-open"], Some("ada"), Landed),
        (&["release", "demo-open"], None, Unknown),
    ] {
        assert_eq!(read(args, who), want, "{args:?} {who:?}");
    }
    drop(todo_board);
    let done = "* DONE [#C] Pick a codec\n:PROPERTIES:\n:ID:         demo-open\n:END:\n";
    let done_board = board(done);
    for (args, want) in [
        (&["close", "demo-open"][..], Landed),
        (&["cancel", "demo-open"], Missing),
        (&["update", "demo-open", "-s", "done"], Landed),
        (&["update", "demo-open", "--state=DONE"], Landed),
        (&["update", "demo-open", "-s", "TODO"], Missing),
        (&["update", "demo-open", "-s", "DONE", "-t", "bug"], Unknown),
        (&["update", "demo-open", "-t", "bug", "-s", "DONE"], Unknown),
    ] {
        assert_eq!(read(args, None), want, "{args:?}");
    }
    drop(done_board);
    let cancelled = "* CANCELLED [#C] Pick a codec\n:PROPERTIES:\n:ID:         demo-open\n:END:\n";
    let cancelled_board = board(cancelled);
    for (args, want) in [
        (&["close", "demo-open"][..], Landed),
        (&["cancel", "demo-open"], Landed),
    ] {
        assert_eq!(read(args, None), want, "{args:?}");
    }
    let held = "* STARTED [#C] Pick a codec\n:PROPERTIES:\n:ID:         demo-open\n\
                :CLAIMED_BY: ada\n:END:\n";
    drop(cancelled_board);
    let _held_board = board(held);
    assert_eq!(read(&["claim", "demo-open"], Some("ada")), Landed);
    assert_eq!(read(&["release", "demo-open"], Some("ada")), Missing);
}

/// A late update whose child was killed is read back before any retry.
/// The ticket is already `DONE`, so `update -s DONE` landed and is not run
/// again.
/// The wait is 6 s, and the first child sleeps 12 s past its stop check.
/// The helper kills that child before exec.
#[test]
fn a_late_update_that_landed_is_not_run_again() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let (log, _bound) = late_spawn_board(root.path());
    board_ticket(
        root.path(),
        "* DONE [#C] Pick a codec\n:PROPERTIES:\n:ID:         demo-open\n:END:\n",
    );
    let _slow = super::delay_first_spawn_for_test(Duration::from_secs(12));

    let said = super::run_captured_within(
        "vissue",
        &["update", "demo-open", "-s", "DONE"],
        None,
        Duration::from_secs(6),
    );
    assert!(said.is_ok(), "{said:?}");
    let calls = logged_calls(&log);
    assert!(calls.is_empty(), "the update ran again: {calls:?}");
}

/// A late write the ticket cannot show is not retried.
/// Two writes end on the line that names `ljos show`: an update that sets
/// only a tag, and a note on a ticket that is not there.
/// Each first child is killed before exec, so nothing runs the tool.
#[test]
fn a_late_write_that_cannot_be_read_back_is_not_retried() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let (log, _bound) = late_spawn_board(root.path());
    for args in [
        &["update", "demo-open", "-t", "bug"][..],
        &["note", "demo-gone", "lost note"],
    ] {
        let _slow = super::delay_first_spawn_for_test(Duration::from_secs(12));
        let err = super::run_captured_within("vissue", args, None, Duration::from_secs(6))
            .expect_err("no retry");
        assert_eq!(
            stall_text(&err),
            super::tracker_unread_line(args),
            "{args:?}"
        );
    }
    let calls = logged_calls(&log);
    assert!(calls.is_empty(), "a write was retried: {calls:?}");
    assert!(
        tool_bound::failure().is_none(),
        "{:?}",
        tool_bound::failure()
    );
}

/// A `vissue` that logs every call and sleeps past a 2 s wait on the first.
/// `dir` is the directory `late_spawn_board` put on `PATH`.
/// When `writes` is set, the second call rewrites the board's ticket as
/// `DONE` and then sleeps past the wait.
fn stalling_vissue(dir: &Path, log: &Path, writes: bool) {
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(log, "").unwrap();
    let logged = log.display().to_string();
    let body = if writes {
        let org = dir
            .parent()
            .unwrap_or(dir)
            .join("tracker/Software/demo/issues.org");
        format!(
            "#!/bin/sh\n\
             n=$(wc -l < '{logged}')\n\
             printf '%s\\n' \"vissue $*\" >> '{logged}'\n\
             if [ \"$n\" -eq 0 ]; then\n\
               sleep 8\n\
             else\n\
               cat > '{org}' <<'EOF'\n\
             #+TITLE: demo\n\
             #+VISSUE: 1\n\
             #+CATEGORY: demo\n\
             #+TODO: TODO STARTED | DONE CANCELLED\n\
             \n\
             * DONE [#C] Pick a codec\n\
             :PROPERTIES:\n\
             :ID:         demo-open\n\
             :END:\n\
             landed on the retry\n\
             EOF\n\
             sleep 8\n\
             fi\n\
             echo ok\n",
            org = org.display(),
            logged = logged.as_str(),
        )
    } else {
        format!(
            "#!/bin/sh\n\
             n=$(wc -l < '{logged}')\n\
             printf '%s\\n' \"vissue $*\" >> '{logged}'\n\
             if [ \"$n\" -eq 0 ]; then sleep 8; fi\n\
             echo ok\n",
            logged = logged.as_str(),
        )
    };
    script(dir, "vissue", &body);
}

/// A stalled `update` already at that state is not run again.
/// The first call sleeps past a 2 s wait.
/// The ticket is `DONE`, so the read says the write landed.
/// The call returns empty output, and the log holds that one call.
#[test]
fn a_stalled_update_that_landed_is_not_run_again() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let (log, _bound) = late_spawn_board(root.path());
    board_ticket(
        root.path(),
        "* DONE [#C] Pick a codec\n:PROPERTIES:\n:ID:         demo-open\n:END:\n",
    );
    stalling_vissue(&root.path().join("bin"), &log, false);

    let said = super::run_captured_within(
        "vissue",
        &["update", "demo-open", "-s", "DONE"],
        None,
        Duration::from_secs(2),
    )
    .expect("landed");
    assert_eq!(said.stdout, "");
    assert_eq!(said.stderr, "");
    let calls = logged_calls(&log);
    assert_eq!(calls.len(), 1, "{calls:?}");
}

/// A stalled write the ticket never shows is tried again twice, no more.
/// Every call sleeps past a 2 s wait, and the ticket stays `TODO`.
/// The 8 s budget funds both retries, so the log holds three calls.
/// The error is the line for two retries.
#[test]
fn a_stalled_write_that_stays_missing_is_retried_twice() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let (log, _bound) = late_spawn_board(root.path());
    sleeping_vissue(&root.path().join("bin"), &log);
    let args = ["update", "demo-open", "-s", "DONE"];

    let err = super::run_captured_within("vissue", &args, None, Duration::from_secs(2))
        .expect_err("no write landed");
    assert_eq!(stall_text(&err), super::tracker_retry_line(2, &args));
    let calls = logged_calls(&log);
    assert_eq!(calls.len(), 3, "{calls:?}");
}

/// A stalled write the ticket does not show is tried once more.
/// Each row has its own board and a 2 s wait.
/// The first call sleeps, the retry finishes, and the log holds both.
#[test]
fn a_stalled_write_that_did_not_land_is_retried_once() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let todo = "* TODO [#C] Pick a codec\n:PROPERTIES:\n:ID:         demo-open\n:END:\n";
    let held = "* STARTED [#C] Pick a codec\n:PROPERTIES:\n:ID:         demo-open\n\
                :CLAIMED_BY: ada\n:END:\n";
    for (args, who, heading) in [
        (&["update", "demo-open", "-s", "DONE"][..], None, todo),
        (&["close", "demo-open"][..], None, todo),
        (&["cancel", "demo-open"][..], None, todo),
        (&["release", "demo-open"][..], Some("ada"), held),
    ] {
        let root = tempfile::tempdir().unwrap();
        let (log, _bound) = late_spawn_board(root.path());
        board_ticket(root.path(), heading);
        stalling_vissue(&root.path().join("bin"), &log, false);
        let said = super::run_captured_within("vissue", args, who, Duration::from_secs(2));
        assert!(said.is_ok(), "{args:?} {said:?}");
        let calls = logged_calls(&log);
        assert_eq!(calls.len(), 2, "{args:?} {calls:?}");
    }
}

/// A stalled write the ticket cannot show is not tried again.
/// An update that sets a tag, and a note on a missing ticket, both stop.
/// The error is the unread line, and the log holds one call each.
/// `failure()` stays empty.
#[test]
fn a_stalled_write_that_cannot_be_read_back_is_not_retried() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    for args in [
        &["update", "demo-open", "-t", "bug"][..],
        &["note", "demo-gone", "lost note"],
    ] {
        let root = tempfile::tempdir().unwrap();
        let (log, _bound) = late_spawn_board(root.path());
        stalling_vissue(&root.path().join("bin"), &log, false);
        let err = super::run_captured_within("vissue", args, None, Duration::from_secs(2))
            .expect_err("no retry");
        assert_eq!(
            stall_text(&err),
            super::tracker_unread_line(args),
            "{args:?}"
        );
        let calls = logged_calls(&log);
        assert_eq!(calls.len(), 1, "{args:?} {calls:?}");
        assert!(
            tool_bound::failure().is_none(),
            "{args:?} {:?}",
            tool_bound::failure()
        );
    }
}

/// A retry that lands and then stalls is not run a third time.
/// The first call sleeps and writes nothing, so the read says missing.
/// The retry writes `DONE` and then sleeps past the wait.
/// That read says landed, the call ends, and the log holds two calls.
#[test]
fn a_retry_that_stalls_after_it_landed_is_not_run_a_third_time() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let (log, _bound) = late_spawn_board(root.path());
    board_ticket(
        root.path(),
        "* TODO [#C] Pick a codec\n:PROPERTIES:\n:ID:         demo-open\n:END:\n",
    );
    stalling_vissue(&root.path().join("bin"), &log, true);

    let said = super::run_captured_within(
        "vissue",
        &["update", "demo-open", "-s", "DONE"],
        None,
        Duration::from_secs(2),
    );
    assert!(said.is_ok(), "{said:?}");
    let calls = logged_calls(&log);
    assert_eq!(calls.len(), 2, "{calls:?}");
}

/// Run `update demo-open -s DONE` after the tool bound has run out.
/// The ticket is already `DONE`.
/// The child writes a marker and then sleeps, so the bound reads zero.
/// The marker is removed and the wait retried only when the read returned `Ok`
/// and the marker is under 50 ms old.
/// The kept run stopped on the unread line, with the bound at zero.
fn spent_done_read_back(root: &Path) -> (SpentRun, std::path::PathBuf) {
    let marker = root.join("started");
    {
        let (_log, _bound) = late_spawn_board(root);
        board_ticket(
            root,
            "* DONE [#C] Pick a codec\n:PROPERTIES:\n:ID:         demo-open\n:END:\n",
        );
        marked_sleeper(&root.join("bin"), "vissue", &marker);
    }
    let args = ["update", "demo-open", "-s", "DONE"];
    let run = spent_after_start(&marker, |wait| {
        let result = super::run_captured_within("vissue", &args, None, wait);
        let age = marker
            .metadata()
            .ok()
            .and_then(|meta| meta.modified().ok().and_then(|when| when.elapsed().ok()));
        let Some(age) = age else {
            return "vissue did not answer in time; the child had not started".to_string();
        };
        // The marker showed up as the wait ended, so the read may have run first.
        if result.is_ok() && age < Duration::from_millis(50) {
            let _ = std::fs::remove_file(&marker);
            return "vissue did not answer in time; the marker was late".to_string();
        }
        let err = result.expect_err("the read landed");
        stall_text(&err)
    });
    (run, marker)
}

/// A read-back after the tool bound has run out does not wait or land.
/// The ticket already shows the write.
/// The read is given no time, so the call stops on the unread line.
/// A read that ignores the bound finds `DONE` and returns empty output.
#[test]
fn a_read_back_after_the_tool_bound_ran_out_does_not_wait_or_land() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let (run, _marker) = spent_done_read_back(root.path());
    let args = ["update", "demo-open", "-s", "DONE"];
    assert_eq!(run.text, super::tracker_unread_line(&args), "{}", run.text);
    assert!(
        run.elapsed >= run.wait * 7 / 8 && run.elapsed < run.wait + ELAPSED_CAP_MARGIN,
        "update waited {:?} on a {:?} wait: {}",
        run.elapsed,
        run.wait,
        run.text
    );
    let left = tool_bound::remaining().unwrap_or_default();
    assert!(left.is_zero(), "expired bound still had {left:?}");
}

/// A read-back after the tool bound has run out records that bound.
/// The unread line is the error, and `failure()` stores that same line.
/// A spent bound that is ignored leaves `failure()` empty.
#[test]
fn a_read_back_after_the_tool_bound_ran_out_marks_it_spent() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let (run, marker) = spent_done_read_back(root.path());
    let args = ["update", "demo-open", "-s", "DONE"];
    assert_eq!(run.text, super::tracker_unread_line(&args), "{}", run.text);
    assert!(marker.is_file(), "child marker missing");
    assert!(
        run.elapsed >= run.wait * 7 / 8 && run.elapsed < run.wait + ELAPSED_CAP_MARGIN,
        "update waited {:?} on a {:?} wait: {}",
        run.elapsed,
        run.wait,
        run.text
    );
    let left = tool_bound::remaining().unwrap_or_default();
    assert!(left.is_zero(), "expired bound still had {left:?}");
    assert_eq!(
        tool_bound::failure().as_deref(),
        Some(run.text.as_str()),
        "failure {:?}",
        tool_bound::failure()
    );
}

/// A stalled read-back ends when the retry budget ends.
/// The ticket is sealed, and `vissue` sleeps on the write and on the show.
/// The wait is 5 s, so the budget is 11 s.
/// The show is stopped at what is left, and the call ends within 2.5 s of that budget.
/// A show that starts a fresh retry clock gets the whole budget and ends about 5 s later.
#[test]
fn a_stalled_read_back_ends_with_the_retry_budget() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let log = root.path().join("calls.log");
    script(
        &bin,
        "vissue",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"vissue $*\" >> '{}'\nexec sleep 30\n",
            log.display()
        ),
    );
    let tracker = root.path().join("tracker");
    std::fs::create_dir_all(tracker.join("Software/probe/issues/probe-b.sealed")).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    let _bound = arm_and_path(&bin);
    // SAFETY: `env_guard` holds the environment lock.
    unsafe {
        std::env::set_var("VISSUE_ROOT", &tracker);
        std::env::remove_var("ISSUE_ROOT");
        std::env::remove_var("LJOS_IN_HOOK");
        std::env::set_var("LJOS_TRACKER_GIT", "off");
        std::env::remove_var("LJOS_TRACKER_VERB_WAIT");
        std::env::remove_var("LJOS_TRACKER_LOCK_WAIT");
        std::env::remove_var("LJOS_CALL_TIMEOUT");
        std::env::set_var("VISSUE_NO_ROUTE", "1");
    }
    assert!(super::sealed_dir_for("probe-b").is_some(), "not sealed");
    let wait = Duration::from_secs(5);
    let budget = super::tracker_retry_budget(wait);
    assert_eq!(budget, Duration::from_secs(11));
    let args = ["update", "probe-b", "-s", "DONE"];
    let started = Instant::now();
    let err = super::run_captured_within("vissue", &args, None, wait).expect_err("update");
    let elapsed = started.elapsed();
    let text = stall_text(&err);
    let margin = Duration::from_millis(2500);
    assert_eq!(text, super::tracker_unread_line(&args), "{text}");
    assert!(
        elapsed >= budget.saturating_sub(margin) && elapsed < budget + margin,
        "read-back took {elapsed:?}; budget {budget:?}; margin {margin:?}"
    );
    let calls = logged_calls(&log);
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert!(
        calls[0].contains("update probe-b") && calls[1].contains("show probe-b"),
        "{calls:?}"
    );
}

/// Each late spawn is stopped through the stop pipe of the command it ran.
/// A late retry builds a new command with new pipes.
/// The first command's pipe does not reach the new child.
/// Every child sleeps 20 s after its stop check, so each one is still in
/// that sleep when its 6 s wait ends.
/// The 4 s setup delay is part of the first wait.
/// One retry fits in the 13 s budget and a second does not, so two stops
/// run.
/// The second stop is the retry's, and its full 6 s wait gives that child
/// time to write its pid, so the stop kills it.
#[test]
fn every_late_child_is_stopped_through_its_own_pipe() {
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let (log, _bound) = late_spawn_board(root.path());
    let _slow = super::delay_spawns_for_test(Duration::from_secs(20));
    let _setup = super::delay_setup_for_test(Duration::from_secs(4));
    let _ = super::take_late_stops_for_test();

    let err = super::run_captured_within(
        "vissue",
        &["note", "demo-open", "gate note"],
        None,
        Duration::from_secs(6),
    )
    .expect_err("note");
    let text = stall_text(&err);
    assert!(text.contains("tracker did not answer"), "{text}");
    let stops = super::take_late_stops_for_test();
    assert_eq!(stops.len(), 2, "{stops:?}");
    assert!(stops[1], "the retry's child was not killed: {stops:?}");
    assert!(logged_calls(&log).is_empty());
}

/// This test gives the retry clock a fixed age, so no wait has to run.
/// Each wait is 3 s and the budget is 8 s.
/// One retry after a 3 s wait ends at 6.12 s and fits.
/// One after 4.88 s ends right at the budget and still fits.
/// A second one would end at 9.36 s, so the budget takes one retry and not
/// two.
/// Two retries already done is the cap, so a third does not start.
/// A wall that funds the backoff but not another 3 s wait funds no retry,
/// and neither does a wall shorter than the backoff.
#[test]
fn next_attempt_takes_one_retry_inside_the_budget() {
    use super::{AttemptLimit, FiredClock, NextAttempt};
    let _env_read = crate::test_env_read_lock();
    let _guard = crate::tests::env_guard();
    crate::disarm_wall();
    tool_bound::disarm();
    let requested = Duration::from_secs(3);
    let budget = Duration::from_secs(8);
    assert_eq!(super::attempt_limit(requested).wait, requested);
    let limit = |clock: FiredClock| AttemptLimit {
        wait: requested,
        clock,
        tool_spent: false,
    };
    let ms = Duration::from_millis;
    for (retryable, clock, retries, age, want) in [
        (
            true,
            FiredClock::Child,
            0,
            ms(3000),
            NextAttempt::After(ms(120)),
        ),
        (
            true,
            FiredClock::Child,
            0,
            ms(4880),
            NextAttempt::After(ms(120)),
        ),
        (
            true,
            FiredClock::Child,
            1,
            ms(1000),
            NextAttempt::After(ms(240)),
        ),
        (true, FiredClock::Child, 1, ms(6120), NextAttempt::Last),
        (true, FiredClock::Child, 0, ms(5500), NextAttempt::Last),
        (true, FiredClock::Child, 2, ms(0), NextAttempt::Last),
        (false, FiredClock::Child, 0, ms(0), NextAttempt::Last),
        (true, FiredClock::Spent, 0, ms(0), NextAttempt::Last),
    ] {
        let got = super::next_attempt(&limit(clock), retryable, retries, requested, age, budget);
        assert_eq!(got, want, "{retryable} {clock:?} {retries} {age:?}");
    }
    {
        let _backoff_only = super::arm_wall_budget_for(
            requested + Duration::from_millis(60),
            "retry room for the backoff",
        );
        let left = super::wall_left().expect("wall");
        assert!(left >= Duration::from_millis(120), "{left:?}");
        let got = super::next_attempt(
            &limit(FiredClock::Child),
            true,
            0,
            requested,
            Duration::ZERO,
            budget,
        );
        assert_eq!(got, NextAttempt::NoRoom, "wall {left:?}");
    }
    let _short = super::arm_wall_budget_for(Duration::from_millis(50), "retry room");
    let left = super::wall_left().expect("wall");
    assert!(left < Duration::from_millis(120), "{left:?}");
    let got = super::next_attempt(
        &limit(FiredClock::Child),
        true,
        0,
        requested,
        Duration::ZERO,
        budget,
    );
    assert_eq!(got, NextAttempt::NoRoom, "wall {left:?}");
}
