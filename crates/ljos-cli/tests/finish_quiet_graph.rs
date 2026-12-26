//! A quiet-graph `ljos_finish` over MCP stays a success.
//!
//! A sleeping `claimdag` spends the finish wall. The answer carries the
//! local-claim line. The timeout `next:` line stays off that answer.
//!
//! A CLI `ljos finish` by the seat with the claim hands the heading back.

ljos_test_boot::harness!();

#[path = "common/seat_env.rs"]
mod seat_env;

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

fn script(dir: &Path, name: &str, body: &str) {
    ljos_cli::install_executable(&dir.join(name), body).unwrap();
}

#[test]
fn a_quiet_graph_finish_over_mcp_keeps_the_local_claim() {
    let dir = tempfile::tempdir().unwrap();
    let tracker = dir.path().join("tracker");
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

* STARTED [#C] Pick a codec
:PROPERTIES:
:ID:         demo-uqy6
:CLAIMED_BY: ada
:END:
",
    )
    .unwrap();
    script(dir.path(), "claimdag", "#!/bin/sh\nexec sleep 30\n");
    script(
        dir.path(),
        "vissue",
        "#!/bin/sh\ncase \"$1\" in\n  show) echo '{\"id\":\"demo-uqy6\",\"state\":\"STARTED\",\"title\":\"Pick a codec\",\"claimed_by\":\"ada\"}' ;;\nesac\nexit 0\n",
    );
    let home = dir.path().join("home");
    std::fs::create_dir_all(home.join("run")).unwrap();
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut child = Command::new(env!("CARGO_BIN_EXE_ljos-mcp"))
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("XDG_RUNTIME_DIR", home.join("run"))
        .env("VISSUE_ROOT", &tracker)
        .env("LJOS_SEAT", "ada")
        .env("LJOS_TRACKER_GIT", "off")
        .env("PACKSET_URL", "off")
        .env("LJOS_HOOKD", "off")
        .env("LJOS_MCP_ORPHAN_IDLE", "off")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let (tx, lines) = mpsc::channel();
    std::thread::spawn(move || {
        let mut stdout = BufReader::new(stdout);
        let mut line = String::new();
        while stdout.read_line(&mut line).unwrap_or(0) > 0 {
            if tx.send(line.clone()).is_err() {
                break;
            }
            line.clear();
        }
    });
    let send = |stdin: &mut std::process::ChildStdin, value: serde_json::Value| {
        writeln!(stdin, "{value}").unwrap();
        stdin.flush().unwrap();
    };
    send(
        &mut stdin,
        serde_json::json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18", "capabilities": {},
                "clientInfo": {"name": "probe", "version": "0"}
            }
        }),
    );
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
    );
    send(
        &mut stdin,
        serde_json::json!({
            "jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": {
                "name": "ljos_finish",
                "arguments": {"seat": "ada", "issue": "demo-uqy6"}
            }
        }),
    );
    let mut answer = None;
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while answer.is_none() && std::time::Instant::now() < deadline {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        let Ok(line) = lines.recv_timeout(left.max(Duration::from_millis(1))) else {
            break;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        if value["id"] == 2 {
            answer = Some(value);
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    let answer = answer.unwrap_or_else(|| panic!("no ljos_finish answer"));
    let text = answer["result"]["content"]
        .as_array()
        .map(|blocks| {
            blocks
                .iter()
                .filter_map(|block| block["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    assert_ne!(answer["result"]["isError"], true, "{answer}");
    assert!(
        text.contains(
            "claim graph did not answer; the finish is saved in the tracker, so there is nothing to run again"
        ),
        "{text}"
    );
    assert!(
        !text.contains("the finish did not answer in time"),
        "{text}"
    );
}

/// A quiet-graph `ljos_finish` with `outcome` `shipped` stays a success.
///
/// A sleeping `claimdag` spends the finish wall. The answer carries the
/// local-claim line and has no timeout `next:` line.
#[test]
fn a_quiet_graph_finish_with_outcome_keeps_the_local_claim() {
    let dir = tempfile::tempdir().unwrap();
    let tracker = dir.path().join("tracker");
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

* STARTED [#C] Pick a codec
:PROPERTIES:
:ID:         demo-uqy6
:CLAIMED_BY: ada
:END:
",
    )
    .unwrap();
    script(dir.path(), "claimdag", "#!/bin/sh\nexec sleep 30\n");
    script(
        dir.path(),
        "vissue",
        "#!/bin/sh\ncase \"$1\" in\n  show) echo '{\"id\":\"demo-uqy6\",\"state\":\"STARTED\",\"title\":\"Pick a codec\",\"claimed_by\":\"ada\"}' ;;\nesac\nexit 0\n",
    );
    let home = dir.path().join("home");
    std::fs::create_dir_all(home.join("run")).unwrap();
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut child = Command::new(env!("CARGO_BIN_EXE_ljos-mcp"))
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("XDG_RUNTIME_DIR", home.join("run"))
        .env("VISSUE_ROOT", &tracker)
        .env("LJOS_SEAT", "ada")
        .env("LJOS_TRACKER_GIT", "off")
        .env("PACKSET_URL", "off")
        .env("LJOS_HOOKD", "off")
        .env("LJOS_MCP_ORPHAN_IDLE", "off")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let (tx, lines) = mpsc::channel();
    std::thread::spawn(move || {
        let mut stdout = BufReader::new(stdout);
        let mut line = String::new();
        while stdout.read_line(&mut line).unwrap_or(0) > 0 {
            if tx.send(line.clone()).is_err() {
                break;
            }
            line.clear();
        }
    });
    let send = |stdin: &mut std::process::ChildStdin, value: serde_json::Value| {
        writeln!(stdin, "{value}").unwrap();
        stdin.flush().unwrap();
    };
    send(
        &mut stdin,
        serde_json::json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18", "capabilities": {},
                "clientInfo": {"name": "probe", "version": "0"}
            }
        }),
    );
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
    );
    send(
        &mut stdin,
        serde_json::json!({
            "jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": {
                "name": "ljos_finish",
                "arguments": {"seat": "ada", "issue": "demo-uqy6", "outcome": "shipped"}
            }
        }),
    );
    let mut answer = None;
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while answer.is_none() && std::time::Instant::now() < deadline {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        let Ok(line) = lines.recv_timeout(left.max(Duration::from_millis(1))) else {
            break;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        if value["id"] == 2 {
            answer = Some(value);
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    let answer = answer.unwrap_or_else(|| panic!("no ljos_finish answer"));
    let text = answer["result"]["content"]
        .as_array()
        .map(|blocks| {
            blocks
                .iter()
                .filter_map(|block| block["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    assert_ne!(answer["result"]["isError"], true, "{answer}");
    assert!(
        text.contains(
            "claim graph did not answer; the finish is saved in the tracker, so there is nothing to run again"
        ),
        "{text}"
    );
    assert!(text.contains("the ballots were not read"), "{text}");
    assert!(
        text.contains("`ljos learn demo-uqy6 --outcome shipped`"),
        "{text}"
    );
    assert!(!text.contains("fewer than two ballots"), "{text}");
    assert!(
        !text.contains("the finish did not answer in time"),
        "{text}"
    );
}

const LOCAL_CLAIM: &str =
    "claim graph did not answer; the finish is saved in the tracker, so there is nothing to run again";

const BOARD: &str = "\
#+TITLE: demo
#+VISSUE: 1
#+CATEGORY: demo
#+TODO: TODO STARTED | DONE CANCELLED

* STARTED [#C] Pick a codec
:PROPERTIES:
:ID:         demo-uqy6
:CLAIMED_BY: ada
:END:
";

fn write_board(tracker: &Path) {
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
    std::fs::write(project.join("issues.org"), BOARD).unwrap();
}

fn git(cwd: &Path, args: &[&str]) {
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("git")
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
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
}

/// A tracker whose `pre-push` hook sleeps, so the background push stays up.
fn hanging_push_tracker(dir: &Path) -> PathBuf {
    let tracker = dir.join("tracker");
    let remote = dir.join("remote.git");
    write_board(&tracker);
    git(
        dir,
        &[
            "init",
            "-q",
            "-b",
            "main",
            "--bare",
            &remote.display().to_string(),
        ],
    );
    git(&tracker, &["init", "-q", "-b", "main"]);
    git(&tracker, &["config", "user.email", "seat@example.invalid"]);
    git(&tracker, &["config", "user.name", "seat"]);
    git(&tracker, &["add", "."]);
    git(&tracker, &["commit", "-q", "-m", "seed"]);
    git(
        &tracker,
        &["remote", "add", "origin", &remote.display().to_string()],
    );
    git(&tracker, &["push", "-q", "-u", "origin", "HEAD"]);
    let hooks = dir.join("hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    script(&hooks, "pre-push", "#!/bin/sh\nexec sleep 60\n");
    git(
        &tracker,
        &["config", "core.hooksPath", &hooks.display().to_string()],
    );
    tracker
}

fn kill_tree(pid: u32) {
    if pid < 2 {
        return;
    }
    let kids =
        std::fs::read_to_string(format!("/proc/{pid}/task/{pid}/children")).unwrap_or_default();
    for word in kids.split_whitespace() {
        if let Ok(child) = word.parse::<u32>() {
            kill_tree(child);
        }
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let _ = Command::new("kill")
        .args(["-9", &pid.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Stop background pushes this test's runtime directory recorded.
fn reap_pushes(runtime: &Path) {
    let Ok(entries) = std::fs::read_dir(runtime.join("ljos")) else {
        return;
    };
    for ent in entries.flatten() {
        let name = ent.file_name();
        let name = name.to_string_lossy();
        let Some(rest) = name
            .strip_prefix("tracker-push-")
            .and_then(|stem| stem.strip_suffix(".child"))
        else {
            continue;
        };
        if let Ok(pid) = rest.parse::<u32>() {
            kill_tree(pid);
        }
        if let Ok(text) = std::fs::read_to_string(ent.path()) {
            if let Ok(pid) = text.trim().parse::<u32>() {
                kill_tree(pid);
            }
        }
    }
}

struct Reap(std::path::PathBuf);

impl Drop for Reap {
    fn drop(&mut self) {
        reap_pushes(&self.0);
    }
}

fn seat_env(dir: &Path, tracker: &Path, home: &Path) -> Vec<(String, String)> {
    vec![
        ("PATH".into(), format!("{}:/usr/bin:/bin", dir.display())),
        ("HOME".into(), home.display().to_string()),
        (
            "XDG_CONFIG_HOME".into(),
            home.join(".config").display().to_string(),
        ),
        (
            "XDG_STATE_HOME".into(),
            home.join("state").display().to_string(),
        ),
        (
            "XDG_RUNTIME_DIR".into(),
            home.join("run").display().to_string(),
        ),
        ("VISSUE_ROOT".into(), tracker.display().to_string()),
        ("LJOS_SEAT".into(), "ada".into()),
        ("PACKSET_URL".into(), "off".into()),
        ("LJOS_HOOKD".into(), "off".into()),
        ("GIT_CONFIG_NOSYSTEM".into(), "1".into()),
    ]
}

fn apply_env(cmd: &mut Command, env: &[(String, String)]) {
    cmd.env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling());
    for (key, value) in env {
        cmd.env(key, value);
    }
}

fn background_wait_secs(text: &str) -> u64 {
    let line = text
        .lines()
        .find(|line| line.contains("push still running "))
        .unwrap_or_else(|| panic!("no background push line\n{text}"));
    assert!(line.contains("finishing in the background (log "), "{line}");
    assert!(
        !line.contains("after 0s"),
        "a sub-second wait says under 1s: {line}"
    );
    if line.contains("push still running under 1s") {
        return 0;
    }
    let rest = line
        .split("push still running after ")
        .nth(1)
        .unwrap_or_else(|| panic!("no wait in {line}"));
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits
        .parse()
        .unwrap_or_else(|_| panic!("wait seconds in {line}"))
}

fn assert_budgeted_push(
    text: &str,
    took: Duration,
    budget: Duration,
    label: &str,
    follow_up_stopped: bool,
) {
    if follow_up_stopped {
        ljos_cli::say!(
            "{label} elapsed_ms={} budget_ms={} follow_up_stopped=1",
            took.as_millis(),
            budget.as_millis()
        );
        assert!(
            text.contains("the follow-up stopped and the checkout was left clean"),
            "{label} missing the stopped follow-up line\n{text}"
        );
        assert!(
            !text.contains("push still running"),
            "{label} a stalled follow-up is not still running\n{text}"
        );
    } else {
        let n = background_wait_secs(text);
        ljos_cli::say!(
            "{label} elapsed_ms={} wait_secs={n} budget_ms={}",
            took.as_millis(),
            budget.as_millis()
        );
        assert!(
            n < ljos_cli::DEFAULT_PUSH_WAIT_SECS,
            "{label} background line says {n}s after {took:?}\n{text}"
        );
        assert!(
            Duration::from_secs(n) <= took,
            "{label} background line says {n}s, which is longer than the call {took:?}\n{text}"
        );
    }
    assert!(
        took < budget + Duration::from_secs(2),
        "{label} waited {took:?}, budget {budget:?}\n{text}"
    );
    assert!(text.contains(LOCAL_CLAIM), "{text}");
}

struct McpFinish {
    took: Duration,
    text: String,
    is_error: bool,
}

fn mcp_finish(
    dir: &Path,
    mut env: Vec<(String, String)>,
    arguments: serde_json::Value,
) -> McpFinish {
    env.push(("LJOS_MCP_ORPHAN_IDLE".into(), "off".into()));
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut child = Command::new(env!("CARGO_BIN_EXE_ljos-mcp"));
    apply_env(&mut child, &env);
    let mut child = child
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let (tx, lines) = mpsc::channel();
    std::thread::spawn(move || {
        let mut stdout = BufReader::new(stdout);
        let mut line = String::new();
        while stdout.read_line(&mut line).unwrap_or(0) > 0 {
            if tx.send(line.clone()).is_err() {
                break;
            }
            line.clear();
        }
    });
    let send = |stdin: &mut std::process::ChildStdin, value: serde_json::Value| {
        writeln!(stdin, "{value}").unwrap();
        stdin.flush().unwrap();
    };
    send(
        &mut stdin,
        serde_json::json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18", "capabilities": {},
                "clientInfo": {"name": "probe", "version": "0"}
            }
        }),
    );
    send(
        &mut stdin,
        serde_json::json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
    );
    let started = std::time::Instant::now();
    send(
        &mut stdin,
        serde_json::json!({
            "jsonrpc": "2.0", "id": 2, "method": "tools/call",
            "params": {"name": "ljos_finish", "arguments": arguments}
        }),
    );
    let mut answer = None;
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while answer.is_none() && std::time::Instant::now() < deadline {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        let Ok(line) = lines.recv_timeout(left.max(Duration::from_millis(1))) else {
            break;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        if value["id"] == 2 {
            answer = Some(value);
        }
    }
    let took = started.elapsed();
    let _ = child.kill();
    let _ = child.wait();
    let answer = answer.unwrap_or_else(|| panic!("no ljos_finish answer after {took:?}"));
    let text = answer["result"]["content"]
        .as_array()
        .map(|blocks| {
            blocks
                .iter()
                .filter_map(|block| block["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    McpFinish {
        took,
        text,
        is_error: answer["result"]["isError"] == true,
    }
}

/// A quiet-graph `ljos_finish` with `LJOS_TRACKER_GIT` unset must return
/// in under its call budget plus 2 seconds. That budget is shorter than
/// `LJOS_TRACKER_PUSH_WAIT`.
///
/// `claimdag` sleeps. The tracker's `pre-push` hook sleeps. The background
/// line's seconds are the push wait's whole seconds. A wait shorter than
/// one second says `under 1s`.
#[test]
fn a_quiet_graph_finish_returns_inside_a_short_mcp_budget() {
    let dir = tempfile::tempdir().unwrap();
    let tracker = hanging_push_tracker(dir.path());
    script(dir.path(), "claimdag", "#!/bin/sh\nexec sleep 30\n");
    script(
        dir.path(),
        "vissue",
        "#!/bin/sh\ncase \"$1\" in\n  show) echo '{\"id\":\"demo-uqy6\",\"state\":\"STARTED\",\"title\":\"Pick a codec\",\"claimed_by\":\"ada\"}' ;;\nesac\nexit 0\n",
    );
    let home = dir.path().join("home");
    std::fs::create_dir_all(home.join("run")).unwrap();
    let _reap = Reap(home.join("run"));
    let mut env = seat_env(dir.path(), &tracker, &home);
    let budget = Duration::from_secs(4);
    env.push(("LJOS_MCP_TIMEOUT_MS".into(), "4000".into()));
    let answer = mcp_finish(
        dir.path(),
        env,
        serde_json::json!({"seat": "ada", "issue": "demo-uqy6"}),
    );
    assert!(!answer.is_error, "{}", answer.text);
    assert!(
        !answer.text.contains("the finish did not answer in time"),
        "{}",
        answer.text
    );
    assert_budgeted_push(&answer.text, answer.took, budget, "quiet-push-mcp", false);
}

/// `ljos finish` has `LJOS_CALL_TIMEOUT` as its budget. A quiet-graph finish
/// whose push hangs must return in under that budget plus 2 seconds. The
/// budget is shorter than `LJOS_TRACKER_PUSH_WAIT`.
#[test]
fn a_quiet_graph_finish_on_the_cli_returns_inside_the_call_budget() {
    let dir = tempfile::tempdir().unwrap();
    let tracker = hanging_push_tracker(dir.path());
    script(dir.path(), "claimdag", "#!/bin/sh\nexec sleep 30\n");
    script(
        dir.path(),
        "vissue",
        "#!/bin/sh\ncase \"$1\" in\n  show) echo '{\"id\":\"demo-uqy6\",\"state\":\"STARTED\",\"title\":\"Pick a codec\",\"claimed_by\":\"ada\"}' ;;\nesac\nexit 0\n",
    );
    let home = dir.path().join("home");
    std::fs::create_dir_all(home.join("run")).unwrap();
    let _reap = Reap(home.join("run"));
    let mut env = seat_env(dir.path(), &tracker, &home);
    let budget = Duration::from_secs(4);
    env.push(("LJOS_CALL_TIMEOUT".into(), "4".into()));
    let started = std::time::Instant::now();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ljos"));
    apply_env(&mut cmd, &env);
    let out = cmd
        .args(["finish", "--json", "demo-uqy6"])
        .current_dir(dir.path())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let took = started.elapsed();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let value: serde_json::Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|err| panic!("finish --json was not an object ({err})\n{stdout}{stderr}"));
    let mut text = value["text"].as_str().unwrap_or("").to_string();
    if let Some(lines) = value["tracker_git"].as_array() {
        for line in lines {
            text.push('\n');
            text.push_str(line.as_str().unwrap_or(""));
        }
    }
    text.push_str(&stderr);
    assert!(out.status.success(), "{text}");
    assert_budgeted_push(&text, took, budget, "quiet-push-cli", false);
}

fn head_of(tracker: &Path) -> String {
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("git")
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .arg("-C")
        .arg(tracker)
        .args(["rev-parse", "HEAD"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// A quiet-graph `ljos_finish` with `outcome` keeps the local-claim line
/// when `vissue vote` hangs past the leftover deadline.
///
/// The tracker is a real git checkout and `LJOS_TRACKER_GIT` is unset.
/// The answer adds one line that says the ballots were not read and names
/// `ljos learn demo-uqy6 --outcome shipped`. The result has no `isError`.
/// The checkout sentence stays out of the answer. A `tracker git:` line
/// that says the commit landed has a new `HEAD`. Any other `tracker git:`
/// line leaves `HEAD` on the seed commit.
#[test]
fn a_quiet_graph_finish_keeps_the_claim_when_the_ballot_read_runs_out_of_time() {
    let dir = tempfile::tempdir().unwrap();
    let tracker = dir.path().join("tracker");
    write_board(&tracker);
    git(&tracker, &["init", "-q", "-b", "main"]);
    git(&tracker, &["config", "user.email", "seat@example.invalid"]);
    git(&tracker, &["config", "user.name", "seat"]);
    git(&tracker, &["config", "core.hooksPath", "/dev/null"]);
    git(&tracker, &["add", "."]);
    git(&tracker, &["commit", "-q", "-m", "seed"]);
    let seed = head_of(&tracker);
    script(dir.path(), "claimdag", "#!/bin/sh\nexec sleep 30\n");
    script(
        dir.path(),
        "vissue",
        "#!/bin/sh\ncase \"$1\" in\n  show) echo '{\"id\":\"demo-uqy6\",\"state\":\"STARTED\",\"title\":\"Pick a codec\",\"claimed_by\":\"ada\"}' ;;\n  vote) exec sleep 30 ;;\nesac\nexit 0\n",
    );
    let home = dir.path().join("home");
    std::fs::create_dir_all(home.join("run")).unwrap();
    let mut env = seat_env(dir.path(), &tracker, &home);
    env.push(("LJOS_MCP_TIMEOUT_MS".into(), "8000".into()));
    let answer = mcp_finish(
        dir.path(),
        env,
        serde_json::json!({"seat": "ada", "issue": "demo-uqy6", "outcome": "shipped"}),
    );
    ljos_cli::say!(
        "quiet-outcome elapsed_ms={} is_error={}",
        answer.took.as_millis(),
        answer.is_error
    );
    assert!(
        answer.took < Duration::from_secs(12),
        "ballot read waited {:?}\n{}",
        answer.took,
        answer.text
    );
    assert!(!answer.is_error, "{}", answer.text);
    assert!(answer.text.contains(LOCAL_CLAIM), "{}", answer.text);
    assert!(
        answer.text.contains("the ballots were not read"),
        "{}",
        answer.text
    );
    assert!(
        answer
            .text
            .contains("`ljos learn demo-uqy6 --outcome shipped`"),
        "{}",
        answer.text
    );
    assert!(
        !answer.text.contains("the finish did not answer in time"),
        "{}",
        answer.text
    );
    assert!(
        !answer.text.contains("the tracker is not a git checkout"),
        "{}",
        answer.text
    );
    let git_lines: Vec<&str> = answer
        .text
        .lines()
        .filter(|line| line.contains("tracker git:"))
        .collect();
    assert!(
        !git_lines.is_empty(),
        "no tracker git line\n{}",
        answer.text
    );
    let head = head_of(&tracker);
    ljos_cli::say!(
        "quiet-outcome head={head} seed={seed} git={}",
        git_lines.join(" | ")
    );
    if git_lines.iter().any(|line| line.contains("committed")) {
        assert_ne!(
            head, seed,
            "the line says the commit landed and HEAD stayed {seed}\n{}",
            answer.text
        );
    } else {
        assert_eq!(
            head, seed,
            "the line names no commit and HEAD moved from {seed} to {head}\n{}",
            answer.text
        );
    }
}

fn ljos_text(
    dir: &Path,
    env: &[(String, String)],
    seat: &str,
    runner: bool,
    args: &[&str],
) -> (bool, String) {
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ljos"));
    apply_env(&mut cmd, env);
    seat_env::clear(&mut cmd);
    cmd.env("LJOS_SEAT", seat);
    if runner {
        cmd.env("CURSOR_AGENT", "1");
    }
    let out = cmd
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.success(), text)
}

/// `ljos finish --close` with `outcome` appends the learn line and closes
/// the ticket when `vissue vote` runs out of time.
///
/// `claimdag` sleeps, so the claim graph times out and the finish continues.
/// `vissue vote` exits with `vissue timed out`, the text a `raw_ballot_json`
/// timeout returns. The answer has the `ljos learn` line and `closed the ticket`.
#[test]
fn a_close_prints_the_learn_line_when_the_ballot_read_runs_out_of_time() {
    let dir = tempfile::tempdir().unwrap();
    let tracker = dir.path().join("tracker");
    write_board(&tracker);
    let issues = tracker.join("Software/demo/issues.org");
    let org = std::fs::read_to_string(&issues).unwrap();
    let end = org.find(":END:").expect("properties");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a fixture issue file that is not a git hook"
    )]
    std::fs::write(
        &issues,
        format!("{}:DEEDS:      deed-uqy6\n{}", &org[..end], &org[end..]),
    )
    .unwrap();
    git(&tracker, &["init", "-q", "-b", "main"]);
    git(&tracker, &["config", "user.email", "seat@example.invalid"]);
    git(&tracker, &["config", "user.name", "seat"]);
    git(&tracker, &["config", "commit.gpgsign", "false"]);
    git(&tracker, &["config", "core.hooksPath", "/dev/null"]);
    git(&tracker, &["add", "."]);
    git(&tracker, &["commit", "-q", "-m", "seed"]);
    script(
        dir.path(),
        "claimdag",
        "#!/bin/sh\ncase \"$1\" in\n  get|complete|release|claim) exec sleep 30 ;;\nesac\nexit 0\n",
    );
    script(
        dir.path(),
        "deedar",
        "#!/bin/sh\necho 'deed-uqy6 verified'\n",
    );
    let vote_once = dir.path().join("voted");
    script(
        dir.path(),
        "vissue",
        &format!(
            "#!/bin/sh\ncase \"$1\" in\n  vote)\n    if [ ! -e '{}' ]; then\n      touch '{}'\n      printf '%s' '[{{\"agent\":\"ada\",\"choice\":\"ship\"}},{{\"agent\":\"clerk\",\"choice\":\"ship\"}}]'\n      exit 0\n    fi\n    echo 'vissue timed out' >&2\n    exit 1 ;;\nesac\nexit 0\n",
            vote_once.display(),
            vote_once.display(),
        ),
    );
    let home = dir.path().join("home");
    std::fs::create_dir_all(home.join("run")).unwrap();
    let mut env = seat_env(dir.path(), &tracker, &home);
    env.push(("LJOS_TRACKER_GIT".into(), "off".into()));
    let (ok, said) = ljos_text(
        dir.path(),
        &env,
        "ada",
        true,
        &[
            "finish",
            "demo-uqy6",
            "--close",
            "--outcome",
            "shipped",
            "--assignee",
            "ada",
        ],
    );
    assert!(ok, "{said}");
    assert!(said.contains("the ballots were not read"), "{said}");
    assert!(
        said.contains("`ljos learn demo-uqy6 --outcome shipped`"),
        "{said}"
    );
    assert!(
        said.contains("closed the ticket demo-uqy6 as DONE"),
        "{said}"
    );
}

/// A tracker whose push is rejected at once and whose fetch then stalls.
fn rejected_stalled_tracker(dir: &Path) -> PathBuf {
    let tracker = dir.join("tracker");
    let remote = dir.join("remote.git");
    write_board(&tracker);
    git(
        dir,
        &[
            "init",
            "-q",
            "-b",
            "main",
            "--bare",
            &remote.display().to_string(),
        ],
    );
    git(&tracker, &["init", "-q", "-b", "main"]);
    git(&tracker, &["config", "user.email", "seat@example.invalid"]);
    git(&tracker, &["config", "user.name", "seat"]);
    git(&tracker, &["config", "commit.gpgsign", "false"]);
    git(&tracker, &["add", "."]);
    git(&tracker, &["commit", "-q", "-m", "seed"]);
    git(
        &tracker,
        &["remote", "add", "origin", &remote.display().to_string()],
    );
    git(&tracker, &["push", "-q", "-u", "origin", "HEAD"]);
    git(&tracker, &["remote", "set-head", "origin", "main"]);
    git(
        &tracker,
        &[
            "remote",
            "set-url",
            "origin",
            "ssh://git@127.0.0.1/repo.git",
        ],
    );
    script(
        dir,
        "stall-ssh",
        "#!/bin/sh\n\
         for arg in \"$@\"; do\n\
           case \"$arg\" in\n\
             *receive-pack*)\n\
               echo \"error: failed to push some refs to 'origin'\" >&2\n\
               echo \"! [rejected] main -> main (non-fast-forward)\" >&2\n\
               exit 1\n\
               ;;\n\
             *upload-pack*)\n\
               exec sleep 30\n\
               ;;\n\
           esac\n\
         done\n\
         echo \"error: failed to push some refs to 'origin'\" >&2\n\
         exit 1\n",
    );
    tracker
}

fn assert_tracker_idle(tracker: &Path) {
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let git_dir = Command::new("git")
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .arg("-C")
        .arg(tracker)
        .args(["rev-parse", "--absolute-git-dir"])
        .output()
        .unwrap();
    assert!(
        git_dir.status.success(),
        "{}",
        String::from_utf8_lossy(&git_dir.stderr)
    );
    let git_dir = PathBuf::from(String::from_utf8_lossy(&git_dir.stdout).trim());
    for name in ["rebase-merge", "rebase-apply", "MERGE_HEAD"] {
        let path = git_dir.join(name);
        assert!(!path.exists(), "{name} still at {}", path.display());
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let head = Command::new("git")
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .arg("-C")
        .arg(tracker)
        .args(["symbolic-ref", "--short", "HEAD"])
        .output()
        .unwrap();
    assert!(
        head.status.success(),
        "{}",
        String::from_utf8_lossy(&head.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&head.stdout).trim(), "main");
}

/// A rejected background push whose remote then stalls on fetch returns
/// inside the finish budget and leaves the tracker with no rebase and no
/// merge in progress.
///
/// `LJOS_TRACKER_PUSH_WAIT` is longer than `LJOS_CALL_TIMEOUT`, so the
/// bound is the finish budget. The first push is refused as
/// non-fast-forward. The follow-up fetch sleeps. The answer says the
/// follow-up stopped and the checkout was left clean.
#[test]
fn a_rejected_push_with_a_stalled_remote_stays_inside_the_finish_budget() {
    let dir = tempfile::tempdir().unwrap();
    let tracker = rejected_stalled_tracker(dir.path());
    script(dir.path(), "claimdag", "#!/bin/sh\nexec sleep 30\n");
    script(
        dir.path(),
        "vissue",
        "#!/bin/sh\ncase \"$1\" in\n  show) echo '{\"id\":\"demo-uqy6\",\"state\":\"STARTED\",\"title\":\"Pick a codec\",\"claimed_by\":\"ada\"}' ;;\nesac\nexit 0\n",
    );
    let home = dir.path().join("home");
    std::fs::create_dir_all(home.join("run")).unwrap();
    let _reap = Reap(home.join("run"));
    let mut env = seat_env(dir.path(), &tracker, &home);
    let budget = Duration::from_secs(4);
    env.push(("LJOS_CALL_TIMEOUT".into(), "4".into()));
    env.push(("LJOS_TRACKER_PUSH_WAIT".into(), "30".into()));
    env.push((
        "GIT_SSH_COMMAND".into(),
        dir.path().join("stall-ssh").display().to_string(),
    ));
    let started = std::time::Instant::now();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut child = Command::new(env!("CARGO_BIN_EXE_ljos"));
    apply_env(&mut child, &env);
    let mut child = child
        .args(["finish", "--json", "demo-uqy6"])
        .current_dir(dir.path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let cap = Duration::from_secs(12);
    let status = loop {
        match child.try_wait().unwrap() {
            Some(status) => break status,
            None if started.elapsed() > cap => {
                let _ = child.kill();
                let _ = child.wait();
                panic!("ljos finish did not return within {cap:?}");
            }
            None => std::thread::sleep(Duration::from_millis(30)),
        }
    };
    let took = started.elapsed();
    let mut stdout = String::new();
    let mut stderr = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut stdout)
        .unwrap();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .unwrap();
    let value: serde_json::Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|err| panic!("finish --json was not an object ({err})\n{stdout}{stderr}"));
    let mut text = value["text"].as_str().unwrap_or("").to_string();
    if let Some(lines) = value["tracker_git"].as_array() {
        for line in lines {
            text.push('\n');
            text.push_str(line.as_str().unwrap_or(""));
        }
    }
    text.push_str(&stderr);
    assert!(status.success(), "{text}");
    assert_budgeted_push(&text, took, budget, "rejected-stalled-push", true);
    assert_tracker_idle(&tracker);
}

fn write_text(path: &Path, text: &str) {
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(path, text).unwrap();
}

/// A tracker stall from the claim graph keeps the finish error.
///
/// `claimdag` prints the stall on stderr and exits 1.
/// `LJOS_TRACKER_GIT` is `off`.
/// One run prints `vissue timed out`.
/// The next prints `tracker did not answer in 3s; nothing was written`.
/// Each answer is an error, names that stall, and has no local-claim line.
#[test]
fn a_tracker_stall_from_the_claim_graph_keeps_the_finish_error() {
    for stall in [
        "vissue timed out",
        "tracker did not answer in 3s; nothing was written",
    ] {
        let answer = tracker_stall_finish(stall);
        assert!(answer.is_error, "{stall}\n{}", answer.text);
        assert!(
            !answer.text.contains(LOCAL_CLAIM),
            "{stall}\n{}",
            answer.text
        );
        assert!(answer.text.contains(stall), "{stall}\n{}", answer.text);
    }
}

fn tracker_stall_finish(stall: &str) -> McpFinish {
    let dir = tempfile::tempdir().unwrap();
    let tracker = dir.path().join("tracker");
    write_board(&tracker);
    script(
        dir.path(),
        "claimdag",
        &format!("#!/bin/sh\necho '{stall}' >&2\nexit 1\n"),
    );
    script(
        dir.path(),
        "vissue",
        "#!/bin/sh\ncase \"$1\" in\n  show) echo '{\"id\":\"demo-uqy6\",\"state\":\"STARTED\",\"title\":\"Pick a codec\",\"claimed_by\":\"ada\"}' ;;\nesac\nexit 0\n",
    );
    let home = dir.path().join("home");
    std::fs::create_dir_all(home.join("run")).unwrap();
    let mut env = seat_env(dir.path(), &tracker, &home);
    env.push(("LJOS_TRACKER_GIT".into(), "off".into()));
    mcp_finish(
        dir.path(),
        env,
        serde_json::json!({"seat": "ada", "issue": "demo-uqy6"}),
    )
}

/// A stored `git timed out` keeps the finish error.
///
/// The heading is `STARTED` with no `CLAIMED_BY`, so the pending claim runs.
/// The pending file names `ada` and a reason.
/// `claimdag` answers the claim.
/// `git` sleeps for 30 s, and `LJOS_MCP_TIMEOUT_MS` is `2000`.
/// The release returns the stored `git timed out` without running `claimdag`.
/// The answer is an error, has no local-claim line and names `git timed out`.
#[test]
fn a_stored_git_stall_keeps_the_finish_error() {
    let answer = stored_git_stall();
    assert!(answer.is_error, "{}", answer.text);
    assert!(!answer.text.contains(LOCAL_CLAIM), "{}", answer.text);
    assert!(answer.text.contains("git timed out"), "{}", answer.text);
}

fn stored_git_stall() -> McpFinish {
    let dir = tempfile::tempdir().unwrap();
    let tracker = hanging_push_tracker(dir.path());
    let org = tracker.join("Software/demo/issues.org");
    let text = std::fs::read_to_string(&org)
        .unwrap()
        .replace(":CLAIMED_BY: ada\n", "");
    write_text(&org, &text);
    script(
        dir.path(),
        "claimdag",
        "#!/bin/sh\ncase \"$1\" in\n  get) echo 'not found' >&2; exit 1 ;;\n  *) exit 0 ;;\nesac\n",
    );
    script(
        dir.path(),
        "vissue",
        "#!/bin/sh\ncase \"$1\" in\n  show) echo '{\"id\":\"demo-uqy6\",\"state\":\"STARTED\",\"title\":\"Pick a codec\",\"claimed_by\":\"ada\"}' ;;\nesac\nexit 0\n",
    );
    script(dir.path(), "git", "#!/bin/sh\nexec sleep 30\n");
    let home = dir.path().join("home");
    std::fs::create_dir_all(home.join("run")).unwrap();
    let pending = home.join("run/ljos/claim-pending");
    std::fs::create_dir_all(&pending).unwrap();
    write_text(
        &pending.join("demo-uqy6"),
        "ada\nthe claim graph did not answer\n",
    );
    let mut env = seat_env(dir.path(), &tracker, &home);
    env.push(("LJOS_MCP_TIMEOUT_MS".into(), "2000".into()));
    let _reap = Reap(home.join("run"));
    mcp_finish(
        dir.path(),
        env,
        serde_json::json!({"seat": "ada", "issue": "demo-uqy6"}),
    )
}

/// A quiet-graph finish clears the stored claim-graph line.
///
/// `claimdag` sleeps for 30 s.
/// `LJOS_MCP_TIMEOUT_MS` is `1500`, shorter than the 3 s finish wall.
/// The tool bound stores `claimdag timed out`.
/// The answer has the local-claim line and no `claimdag timed out`.
#[test]
fn a_quiet_graph_finish_clears_the_stored_claim_graph_line() {
    let answer = quiet_clear_finish();
    assert!(answer.text.contains(LOCAL_CLAIM), "{}", answer.text);
    assert!(
        !answer.text.contains("claimdag timed out"),
        "{}",
        answer.text
    );
}

fn quiet_clear_finish() -> McpFinish {
    let dir = tempfile::tempdir().unwrap();
    let tracker = hanging_push_tracker(dir.path());
    script(dir.path(), "claimdag", "#!/bin/sh\nexec sleep 30\n");
    script(
        dir.path(),
        "vissue",
        "#!/bin/sh\ncase \"$1\" in\n  show) echo '{\"id\":\"demo-uqy6\",\"state\":\"STARTED\",\"title\":\"Pick a codec\",\"claimed_by\":\"ada\"}' ;;\nesac\nexit 0\n",
    );
    let home = dir.path().join("home");
    std::fs::create_dir_all(home.join("run")).unwrap();
    let _reap = Reap(home.join("run"));
    let mut env = seat_env(dir.path(), &tracker, &home);
    env.push(("LJOS_MCP_TIMEOUT_MS".into(), "1500".into()));
    mcp_finish(
        dir.path(),
        env,
        serde_json::json!({"seat": "ada", "issue": "demo-uqy6"}),
    )
}

/// `finish` on a claim this seat already has prints the local-claim line.
/// The heading afterwards reads `* TODO`.
/// The same seat adds no `took over from` line.
#[test]
fn a_quiet_graph_finish_for_the_same_seat_hands_the_heading_back() {
    let dir = tempfile::tempdir().unwrap();
    let tracker = dir.path().join("tracker");
    let project = tracker.join("Software/demo");
    std::fs::create_dir_all(&project).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    let issues = project.join("issues.org");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        &issues,
        "\
#+TITLE: demo
#+VISSUE: 1
#+CATEGORY: demo
#+TODO: TODO STARTED | DONE CANCELLED

* STARTED [#C] Pick a codec
:PROPERTIES:
:ID:         demo-uqy6
:CLAIMED_BY: ada
:END:
:LOGBOOK:
- State \"STARTED\" from \"TODO\" [2026-12-08 Mon 00:00]
:END:
",
    )
    .unwrap();
    script(dir.path(), "claimdag", "#!/bin/sh\nexec sleep 30\n");
    script(
        dir.path(),
        "vissue",
        "#!/bin/sh\ncase \"$1\" in\n  show) echo '{\"id\":\"demo-uqy6\",\"state\":\"STARTED\",\"title\":\"Pick a codec\",\"claimed_by\":\"ada\"}' ;;\nesac\nexit 0\n",
    );
    let home = dir.path().join("home");
    std::fs::create_dir_all(home.join("run")).unwrap();
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    let started = std::time::Instant::now();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["finish", "demo-uqy6"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("XDG_RUNTIME_DIR", home.join("run"))
        .env("VISSUE_ROOT", &tracker)
        .env("LJOS_SEAT", "ada")
        .env("LJOS_TRACKER_GIT", "off")
        .env("PACKSET_URL", "off")
        .env("LJOS_HOOKD", "off")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(dir.path())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let took = started.elapsed();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        took < Duration::from_secs(15),
        "finish waited {took:?}\n{text}"
    );
    assert!(out.status.success(), "{text}");
    assert!(
        text.contains(
            "claim graph did not answer; the finish is saved in the tracker, so there is nothing to run again"
        ),
        "{text}"
    );
    assert!(!text.contains("took over from"), "{text}");
    let org = std::fs::read_to_string(&issues).unwrap();
    let heading = org.find("* ").map(|at| &org[at..]).unwrap_or(&org);
    let first = heading.lines().next().unwrap_or("");
    assert!(first.starts_with("* TODO"), "{org}");
    assert!(!heading.contains(":CLAIMED_BY:"), "{org}");
}

/// A CLI `finish` by `ada` while the claim graph sleeps, on a board whose
/// one heading is `heading`. The fake `vissue show` names `claimed_by`.
/// Returns the output and the board afterwards.
fn quiet_cli_finish(heading: &str, claimed_by: &str) -> (String, String) {
    let (text, org, _) = quiet_cli_finish_pending(heading, claimed_by, None);
    (text, org)
}

/// [`quiet_cli_finish`], with a claim-pending file holding `pending`
/// written for the ticket first. The third value says whether that file is
/// still there after the finish.
fn quiet_cli_finish_pending(
    heading: &str,
    claimed_by: &str,
    pending: Option<&str>,
) -> (String, String, bool) {
    let dir = tempfile::tempdir().unwrap();
    let tracker = dir.path().join("tracker");
    let project = tracker.join("Software/demo");
    std::fs::create_dir_all(&project).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    let issues = project.join("issues.org");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        &issues,
        format!("#+TITLE: demo\n#+VISSUE: 1\n#+CATEGORY: demo\n#+TODO: TODO STARTED | DONE CANCELLED\n\n{heading}"),
    )
    .unwrap();
    script(dir.path(), "claimdag", "#!/bin/sh\nexec sleep 30\n");
    script(
        dir.path(),
        "vissue",
        &format!(
            "#!/bin/sh\ncase \"$1\" in\n  show) echo '{{\"id\":\"demo-uqy6\",\"state\":\"STARTED\",\"title\":\"Pick a codec\",\"claimed_by\":\"{claimed_by}\"}}' ;;\nesac\nexit 0\n"
        ),
    );
    let home = dir.path().join("home");
    std::fs::create_dir_all(home.join("run")).unwrap();
    let pending_file = home.join("run/ljos/claim-pending/demo-uqy6");
    if let Some(body) = pending {
        std::fs::create_dir_all(pending_file.parent().unwrap()).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&pending_file, body).unwrap();
    }
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["finish", "demo-uqy6"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("XDG_RUNTIME_DIR", home.join("run"))
        .env("VISSUE_ROOT", &tracker)
        .env("LJOS_SEAT", "ada")
        .env("LJOS_TRACKER_GIT", "off")
        .env("PACKSET_URL", "off")
        .env("LJOS_HOOKD", "off")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(dir.path())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let org = std::fs::read_to_string(&issues).unwrap();
    (text, org, pending_file.exists())
}

/// A quiet-graph `finish` on a heading another seat holds writes nothing.
/// The answer names that seat and does not say the finish is saved.
#[test]
fn a_quiet_graph_finish_on_another_seats_claim_does_not_say_saved() {
    let (text, org) = quiet_cli_finish(
        "* STARTED [#C] Pick a codec\n:PROPERTIES:\n:ID:         demo-uqy6\n:CLAIMED_BY: bob\n:END:\n",
        "ada",
    );
    assert!(
        text.contains("tracker: demo-uqy6 stays claimed by bob, not ada"),
        "{text}"
    );
    assert!(!text.contains(LOCAL_CLAIM), "{text}");
    assert!(org.contains(":CLAIMED_BY: bob"), "{org}");
}

/// A quiet-graph `finish` on a heading nobody holds, with no state to
/// restore, writes nothing and does not say the finish is saved.
#[test]
fn a_quiet_graph_finish_with_nothing_to_hand_back_does_not_say_saved() {
    let heading = "* DONE [#C] Pick a codec\n:PROPERTIES:\n:ID:         demo-uqy6\n:END:\n";
    let (text, org) = quiet_cli_finish(heading, "ada");
    assert!(!text.contains(LOCAL_CLAIM), "{text}");
    assert!(org.ends_with(heading), "{org}");
}

/// A quiet-graph `finish` removes the claim a sitting left pending and
/// does not announce it.
///
/// The pending file names another holder, so the retry at the top of the
/// finish cannot clear it and prints a `claim-pending:` line. The finish
/// hands the heading back without the claim graph and drops the file, so a
/// later note or finish on the ticket does not claim it again, and the
/// answer has no line for the claim it dropped.
#[test]
fn a_quiet_graph_finish_drops_the_pending_claim() {
    let (text, org, left) = quiet_cli_finish_pending(
        concat!(
            "* STARTED [#C] Pick a codec\n:PROPERTIES:\n:ID:         demo-uqy6\n",
            ":CLAIMED_BY: ada\n:END:\n:LOGBOOK:\n",
            "- State \"STARTED\" from \"TODO\" [2026-12-08 Mon 00:00]\n:END:\n",
        ),
        "ada",
        Some("bob\ntracker did not answer after 2 retries\n"),
    );
    assert!(text.contains(LOCAL_CLAIM), "{text}");
    assert!(!left, "the pending claim outlived the finish\n{text}");
    assert!(!text.contains("claim-pending"), "{text}");
    let heading = org.find("* ").map(|at| &org[at..]).unwrap_or(&org);
    assert!(heading.starts_with("* TODO"), "{org}");
    assert!(!heading.contains(":CLAIMED_BY:"), "{org}");
}

/// A quiet-graph `finish` on a heading another seat holds hands nothing
/// back, and still drops the claim this sitting left pending.
#[test]
fn a_quiet_graph_finish_on_another_seats_claim_drops_the_pending_claim() {
    let (text, org, left) = quiet_cli_finish_pending(
        "* STARTED [#C] Pick a codec\n:PROPERTIES:\n:ID:         demo-uqy6\n:CLAIMED_BY: bob\n:END:\n",
        "ada",
        Some("carol\ntracker did not answer after 2 retries\n"),
    );
    assert!(org.contains(":CLAIMED_BY: bob"), "{org}");
    assert!(!left, "the pending claim outlived the finish\n{text}");
    assert!(!text.contains("claim-pending"), "{text}");
}
