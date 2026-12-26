//! MCP `ljos_finish` when `claimdag get` stalls for 2 s.
//! The tool result is not a success that says the ticket is not claimed.
//! A decision `--close` whose `vissue vote` stalls is a refused close.

ljos_test_boot::harness!();

use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

fn script(dir: &Path, name: &str, body: &str) {
    ljos_cli::install_executable(&dir.join(name), body).unwrap();
}

#[test]
fn finish_after_a_claim_stall_is_not_an_unclaimed_success() {
    let root = tempfile::tempdir().unwrap();
    let log = root.path().join("calls.log");
    let home = root.path().join("home");
    std::fs::create_dir_all(home.join(".cursor")).unwrap();
    std::fs::create_dir_all(root.path().join("run")).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        home.join(".cursor/mcp.json"),
        r#"{"mcpServers":{"ljos":{"command":"/no/such/ljos-mcp"}}}"#,
    )
    .unwrap();
    let key = root.path().join("host.key");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&key, [0u8; 32]).unwrap();
    let tracker = root.path().join("tracker");
    std::fs::create_dir_all(tracker.join("Software")).unwrap();
    script(
        root.path(),
        "vissue",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"vissue $*\" >> '{}'\ncase \"$1\" in\n  show) printf '%s\\n' '{{\"id\":\"probe-b\",\"title\":\"probe\",\"state\":\"TODO\"}}' ;;\n  identity) printf '%s\\n' 'vissue test' 'root={}' 'prefix=Software' ;;\nesac\nexit 0\n",
            log.display(),
            tracker.display()
        ),
    );
    script(
        root.path(),
        "claimdag",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"claimdag $*\" >> '{}'\ncase \"$1\" in\n  get) sleep 6; echo 'not found' >&2; exit 1 ;;\nesac\necho '[]'\nexit 0\n",
            log.display()
        ),
    );
    script(
        root.path(),
        "deedar",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"deedar $*\" >> '{}'\necho head\nexit 0\n",
            log.display()
        ),
    );
    let layout = vissue_core::Layout::new(&tracker, "Software");
    vissue_core::ops::create(&layout, "probe", "probe work", Default::default()).unwrap();
    let doc =
        vissue_core::IssueDoc::parse_file("probe", &layout.project_issues_path("probe")).unwrap();
    let issue = doc.headings[0].id.clone();
    let path = format!("{}:/usr/bin:/bin", root.path().display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut child = Command::new(env!("CARGO_BIN_EXE_ljos-mcp"))
        .current_dir(root.path())
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .env("XDG_RUNTIME_DIR", root.path().join("run"))
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("VISSUE_ROOT", &tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_SEAT", "ada")
        .env("LJOS_TRACKER_GIT", "off")
        .env("LJOS_HOOKD", "off")
        .env("PACKSET_URL", "off")
        .env("PACKSET_AUTH", "off")
        .env("DEEDAR_HOST_SIGNING_KEY", &key)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    thread::spawn(move || {
        thread::sleep(Duration::from_secs(30));
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let _ = Command::new("kill").arg(pid.to_string()).status();
    });
    let mut stdin = child.stdin.take().unwrap();
    for line in [
        serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "protocolVersion":"2025-06-18","capabilities":{},
            "clientInfo":{"name":"probe","version":"0"}}}),
        serde_json::json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        serde_json::json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{
            "name":"ljos_finish","arguments":{"seat":"ada","issue": issue, "lesson": "The codec is one file."}}}),
    ] {
        writeln!(stdin, "{line}").unwrap();
    }
    stdin.flush().unwrap();
    drop(stdin);
    let stderr_pipe = child.stderr.take().unwrap();
    let stderr_task = thread::spawn(move || {
        let mut buf = Vec::new();
        let mut pipe = stderr_pipe;
        let _ = pipe.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    });
    let started = Instant::now();
    let mut answer = None;
    for line in BufReader::new(child.stdout.take().unwrap()).lines() {
        let Ok(line) = line else { break };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        if value["id"] == 2 {
            answer = Some(value);
            break;
        }
    }
    let took = started.elapsed();
    let _ = child.kill();
    let _ = child.wait();
    let stderr = stderr_task.join().unwrap_or_default();
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    let answer =
        answer.unwrap_or_else(|| panic!("no answer from `ljos_finish`:\n{stderr}\n{calls}"));
    let text = answer["result"]["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|block| block["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        took < Duration::from_secs(20),
        "`ljos_finish` held for {took:?}:\n{text}\n{stderr}\n{calls}"
    );
    let success = answer.get("error").is_none() && answer["result"]["isError"] != true;
    assert!(
        !(success && text.contains("is not claimed")),
        "success says the ticket is not claimed:\n{answer}\n{stderr}\n{calls}"
    );
    assert!(
        text.contains("did not answer") || text.contains("timed out"),
        "stall missing:\n{text}\n{answer}\n{stderr}\n{calls}"
    );
}

const DECISION_ORG: &str = "\
#+TITLE: proj issues
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED

* STARTED [#C] papers holds this :decision:
:PROPERTIES:
:ID:         proj-own
:CREATED:    [2026-10-11 Sun]
:CLAIMED_BY: papers
:CLAIMED_AT: [2026-10-11 Sun 05:00]
:TYPE:       decision
:END:
Options: ship, hold
";

/// `ljos_finish` with `close` on an unattended decision whose vote stalls.
/// The answer is a refused close, and it does not tell the caller to pass `close`.
#[test]
fn finish_close_refuses_when_the_decision_vote_stalls() {
    let root = tempfile::tempdir().unwrap();
    let log = root.path().join("calls.log");
    let home = root.path().join("home");
    let bin = root.path().join("bin");
    std::fs::create_dir_all(home.join(".cursor")).unwrap();
    std::fs::create_dir_all(home.join(".config")).unwrap();
    std::fs::create_dir_all(root.path().join("run")).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        home.join(".cursor/mcp.json"),
        r#"{"mcpServers":{"ljos":{"command":"/no/such/ljos-mcp"}}}"#,
    )
    .unwrap();
    let key = root.path().join("host.key");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&key, [0u8; 32]).unwrap();
    let tracker = root.path().join("tracker");
    let org = tracker.join("Software/proj/issues.org");
    std::fs::create_dir_all(org.parent().unwrap()).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&org, DECISION_ORG).unwrap();
    let git = |args: &[&str]| {
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let out = Command::new("git")
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .arg("-C")
            .arg(&tracker)
            .args(args)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("HOME", &tracker)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    git(&["init", "-q", "-b", "main"]);
    git(&["config", "user.name", "Rohit Goswami"]);
    git(&["config", "user.email", "rgoswami@ieee.org"]);
    git(&["config", "commit.gpgsign", "false"]);
    git(&["config", "core.hooksPath", "/dev/null"]);
    let log_s = log.display().to_string();
    script(
        &bin,
        "vissue",
        &format!(
            concat!(
                "#!/bin/sh\nprintf '%s\\n' \"vissue $*\" >> '{log_s}'\n",
                "case \"$1\" in\n  vote) exec sleep 30 ;;\n",
                "  children) printf '%s\\n' '[]' ;;\nesac\nexit 0\n"
            ),
            log_s = log_s,
        ),
    );
    script(
        &bin,
        "claimdag",
        &format!("#!/bin/sh\nprintf '%s\\n' \"claimdag $*\" >> '{log_s}'\nexit 0\n"),
    );
    script(
        &bin,
        "deedar",
        &format!("#!/bin/sh\nprintf '%s\\n' \"deedar $*\" >> '{log_s}'\necho head\nexit 0\n"),
    );
    let path = format!("{}:/usr/bin:/bin", bin.display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut child = Command::new(env!("CARGO_BIN_EXE_ljos-mcp"))
        .current_dir(root.path())
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .env("XDG_RUNTIME_DIR", root.path().join("run"))
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("VISSUE_ROOT", &tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_SEAT", "ada")
        .env("LJOS_TRACKER_GIT", "off")
        .env("LJOS_HOOKD", "off")
        .env("LJOS_CALL_TIMEOUT", "1")
        .env("CURSOR_AGENT", "1")
        .env("PACKSET_URL", "off")
        .env("PACKSET_AUTH", "off")
        .env("DEEDAR_HOST_SIGNING_KEY", &key)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    thread::spawn(move || {
        thread::sleep(Duration::from_secs(30));
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let _ = Command::new("kill").arg(pid.to_string()).status();
    });
    let mut stdin = child.stdin.take().unwrap();
    for line in [
        serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "protocolVersion":"2025-06-18","capabilities":{},
            "clientInfo":{"name":"probe","version":"0"}}}),
        serde_json::json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        serde_json::json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{
            "name":"ljos_finish","arguments":{"seat":"ada","issue":"proj-own","close":true}}}),
    ] {
        writeln!(stdin, "{line}").unwrap();
    }
    stdin.flush().unwrap();
    drop(stdin);
    let stderr_pipe = child.stderr.take().unwrap();
    let stderr_task = thread::spawn(move || {
        let mut buf = Vec::new();
        let mut pipe = stderr_pipe;
        let _ = pipe.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    });
    let started = Instant::now();
    let mut answer = None;
    for line in BufReader::new(child.stdout.take().unwrap()).lines() {
        let Ok(line) = line else { break };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        if value["id"] == 2 {
            answer = Some(value);
            break;
        }
    }
    let took = started.elapsed();
    let _ = child.kill();
    let _ = child.wait();
    let stderr = stderr_task.join().unwrap_or_default();
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    let answer =
        answer.unwrap_or_else(|| panic!("no answer from `ljos_finish`:\n{stderr}\n{calls}"));
    let raw = answer.to_string();
    assert!(
        took < Duration::from_secs(20),
        "`ljos_finish` held for {took:?}:\n{raw}\n{stderr}\n{calls}"
    );
    assert!(
        calls.contains("vissue vote proj-own --json"),
        "decision read was not reached:\n{raw}\n{stderr}\n{calls}"
    );
    assert!(
        raw.contains("Nothing was closed"),
        "unread refusal missing:\n{raw}\n{stderr}\n{calls}"
    );
    assert!(
        raw.contains("close requirements were not met"),
        "refused close missing:\n{raw}\n{stderr}\n{calls}"
    );
    assert!(
        !raw.contains("pass close=true"),
        "unread refusal tells the caller to pass close:\n{raw}\n{stderr}\n{calls}"
    );
    assert!(
        !calls.contains("vissue update"),
        "close wrote the tracker:\n{calls}\n{raw}"
    );
}
