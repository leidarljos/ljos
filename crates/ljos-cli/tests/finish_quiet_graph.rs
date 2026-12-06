//! A quiet-graph `ljos_finish` over MCP stays a success.
//!
//! A sleeping `claimdag` spends the finish wall. The answer carries the
//! local-claim line. The timeout `next:` line stays off that answer.

ljos_test_boot::harness!();

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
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
            "claim graph did not answer; the claim is in the tracker and reconciles later"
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
            "claim graph did not answer; the claim is in the tracker and reconciles later"
        ),
        "{text}"
    );
    assert!(
        !text.contains("the finish did not answer in time"),
        "{text}"
    );
}
