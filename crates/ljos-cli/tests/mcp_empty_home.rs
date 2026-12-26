//! `tools/list` answers when the home directory is empty.
//!
//! A fresh machine has no tracker, no seat file and no `LJOS_SEAT`. The
//! server still lists every tool. A call with no seat does not stop for
//! that, and the process stays up.

ljos_test_boot::harness!();

#[path = "common/refused_port.rs"]
mod refused_port;

use std::io::Write as _;
use std::process::{Command, Stdio};
use std::time::Duration;

const EVERY_TOOL: &[&str] = &[
    "ljos_rule",
    "ljos_prefer",
    "ljos_remember",
    "ljos_search",
    "ljos_start",
    "ljos_guard_check",
    "ljos_file",
    "ljos_options",
    "ljos_note",
    "ljos_recall",
    "ljos_show",
    "ljos_ready",
    "ljos_sitting",
    "ljos_finish",
    "ljos_claim",
    "ljos_release",
    "ljos_send",
    "ljos_inbox",
    "ljos_reply",
    "ljos_vote",
    "ljos_consensus",
    "ljos_doctor",
    "ljos_bump_plan",
    "ljos_calibrate",
    "ljos_cards",
    "ljos_complete",
    "ljos_conflicts",
    "ljos_consolidate",
    "ljos_current",
    "ljos_deed",
    "ljos_deed_show",
    "ljos_digest",
    "ljos_due",
    "ljos_evidence",
    "ljos_file_from",
    "ljos_findings",
    "ljos_forget",
    "ljos_graded",
    "ljos_group",
    "ljos_habit",
    "ljos_handover",
    "ljos_island",
    "ljos_learn",
    "ljos_mail_search",
    "ljos_mail_show",
    "ljos_notes",
    "ljos_policy",
    "ljos_predict",
    "ljos_read",
    "ljos_receive",
    "ljos_schedule",
    "ljos_show_long",
    "ljos_table",
    "ljos_timeline",
    "ljos_trust",
    "ljos_brief",
    "ljos_persona",
    "ljos_personas",
    "ljos_playbook",
    "ljos_playbooks",
];

fn standard_format(format: &str) -> bool {
    matches!(
        format,
        "date-time"
            | "date"
            | "time"
            | "duration"
            | "email"
            | "idn-email"
            | "hostname"
            | "idn-hostname"
            | "ipv4"
            | "ipv6"
            | "uri"
            | "uri-reference"
            | "iri"
            | "iri-reference"
            | "uuid"
            | "uri-template"
            | "json-pointer"
            | "relative-json-pointer"
            | "regex"
    )
}

fn assert_plain_schema(name: &str, value: &serde_json::Value) {
    match value {
        serde_json::Value::Object(map) => {
            assert!(map.get("$schema").is_none(), "{name}: {value}");
            if let Some(format) = map.get("format").and_then(|value| value.as_str()) {
                assert!(standard_format(format), "{name} format {format}");
            }
            for child in map.values() {
                assert_plain_schema(name, child);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                assert_plain_schema(name, item);
            }
        }
        _ => {}
    }
}

#[test]
fn tools_list_answers_with_an_empty_home_and_no_tracker() {
    let home = tempfile::tempdir().unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut child = Command::new(env!("CARGO_BIN_EXE_ljos-mcp"))
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home.path())
        .env("LJOS_MCP_TOOLS", "all")
        .env_remove("VISSUE_ROOT")
        .env_remove("ISSUE_ROOT")
        .env_remove("LJOS_SEAT")
        .env_remove("VISSUE_AGENT")
        .current_dir(home.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    // A server that never answers fails the test instead of hanging it.
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(60));
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let _ = Command::new("kill").arg(pid.to_string()).status();
    });
    let lines = [
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "probe", "version": "0"}}}),
        serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
        serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
            "name": "ljos_vote", "arguments": {"issue": "probe-abcd", "choice": "accept"}}}),
        serde_json::json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {
            "name": "ljos_file", "arguments": {"title": "a child"}}}),
    ];
    let mut stdin = child.stdin.take().unwrap();
    for line in &lines {
        writeln!(stdin, "{line}").unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        !stderr.contains("panicked"),
        "stderr:\n{stderr}\nstdout:\n{stdout}"
    );
    for line in stdout.lines().filter(|line| !line.is_empty()) {
        serde_json::from_str::<serde_json::Value>(line)
            .unwrap_or_else(|err| panic!("stdout is not JSON: {err}: {line}\nstderr:\n{stderr}"));
    }
    let answers: Vec<serde_json::Value> = stdout
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    let by_id = |id: u64| {
        answers
            .iter()
            .find(|answer| answer["id"] == id)
            .unwrap_or_else(|| panic!("no answer {id}\nstdout:\n{stdout}\nstderr:\n{stderr}"))
            .clone()
    };
    let init = by_id(1);
    assert!(init.get("error").is_none(), "{init}");
    assert_eq!(init["result"]["serverInfo"]["name"], "ljos");
    let list = by_id(2);
    assert!(list.get("error").is_none(), "{list}");
    let tools = list["result"]["tools"].as_array().expect("tools");
    let names: Vec<&str> = tools
        .iter()
        .map(|tool| tool["name"].as_str().expect("name"))
        .collect();
    assert_eq!(names, EVERY_TOOL, "stdout:\n{stdout}");
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        let input = tool
            .get("inputSchema")
            .unwrap_or_else(|| panic!("{name} has no inputSchema"));
        assert_eq!(input["type"], "object", "{name}: {input}");
        assert_plain_schema(name, input);
        if let Some(output) = tool.get("outputSchema") {
            assert_eq!(output["type"], "object", "{name}: {output}");
            assert_plain_schema(name, output);
        }
    }
    let text = |value: &serde_json::Value| {
        value["result"]["content"]
            .as_array()
            .map(|blocks| {
                blocks
                    .iter()
                    .filter_map(|block| block["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default()
    };
    for id in [3, 4] {
        let call = by_id(id);
        assert!(call.get("error").is_none(), "{call}");
        let said = text(&call);
        assert!(
            !said.contains("label seat-unresolved"),
            "id {id}: {said}\nstderr:\n{stderr}"
        );
    }
}

/// A fresh home with no pack writer: search, a pack write and the doctor
/// name the next step. The client's name is not the seat.
#[test]
fn a_missing_pack_names_the_next_step_and_the_client_is_not_the_seat() {
    let home = tempfile::tempdir().unwrap();
    // Held closed, and not the default port. A writer already listening
    // there belongs to another home and is not this seat's pack.
    let held = refused_port::RefusedPort::reserve();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut child = Command::new(env!("CARGO_BIN_EXE_ljos-mcp"))
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home.path())
        .env("USER", "walk")
        .env("LOGNAME", "walk")
        .env("PACKSET_PORT", held.port().to_string())
        .env("PACKSET_TIMEOUT_MS", "400")
        .env("LJOS_PACK_TIMEOUT_MS", "400")
        .env_remove("LJOS_SEAT")
        .env_remove("VISSUE_AGENT")
        .env_remove("PACKSET_URL")
        .env_remove("PACKSET_TOKEN")
        .current_dir(home.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(60));
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let _ = Command::new("kill").arg(pid.to_string()).status();
    });
    let lines = [
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "acme-cli", "version": "1"}}}),
        serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
            "name": "ljos_search", "arguments": {"query": "lexical default"}}}),
        serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
            "name": "ljos_rule", "arguments": {"seat": "saddle", "pattern": "*--force*", "verdict": "deny", "why": "a force push rewrites a published branch"}}}),
        serde_json::json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {
            "name": "ljos_doctor", "arguments": {}}}),
    ];
    let mut stdin = child.stdin.take().unwrap();
    for line in &lines {
        writeln!(stdin, "{line}").unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        !stderr.contains("panicked"),
        "stderr:\n{stderr}\nstdout:\n{stdout}"
    );
    let answers: Vec<serde_json::Value> = stdout
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    let by_id = |id: u64| {
        answers
            .iter()
            .find(|answer| answer["id"] == id)
            .unwrap_or_else(|| panic!("no answer {id}\nstdout:\n{stdout}\nstderr:\n{stderr}"))
            .clone()
    };
    let text = |value: &serde_json::Value| {
        value["result"]["content"]
            .as_array()
            .map(|blocks| {
                blocks
                    .iter()
                    .filter_map(|block| block["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_else(|| value.to_string())
    };
    for id in [2, 3] {
        let call = by_id(id);
        assert!(call.get("error").is_none(), "{call}");
        assert_eq!(call["result"]["isError"], true, "{call}");
        let said = text(&call);
        assert!(
            said.contains("packset is not on PATH")
                && said.contains("cargo install --locked packset"),
            "id {id}: {said}"
        );
        assert!(!said.contains("os error"), "id {id}: {said}");
        assert!(said.contains("next:"), "id {id}: {said}");
        assert!(!said.contains("acme-cli"), "id {id}: {said}");
    }
    let doctor = text(&by_id(4));
    assert!(doctor.contains("packset is not on PATH"), "{doctor}");
    assert!(!doctor.contains("os error"), "{doctor}");
    assert!(
        !doctor.contains("this writer does not ask for one"),
        "{doctor}"
    );
    assert!(!doctor.contains("acme-cli"), "{doctor}");
}

/// A writer that answers, with no token file, puts the next step in the
/// search result. Stderr is not what the model reads.
#[test]
fn a_missing_pack_token_names_the_next_step_in_the_search_result() {
    use std::io::Read;
    use std::net::TcpListener;
    let home = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let mut buf = [0u8; 2048];
            let n = stream.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]);
            let path = req.lines().next().unwrap_or("");
            let body = if path.starts_with("GET /health") {
                "{}"
            } else if path.starts_with("GET /v1/atoms") {
                r#"{"atoms":[{"id":"old","kind":"lesson","text":"The lexical default is BM25+.","ts":"2026-01-01T00:00:00Z","entities":["horizon:standing"]}]}"#
            } else if path.starts_with("GET /v1/status") {
                r#"{"search":{"ranks":["lexical"]}}"#
            } else {
                r#"{"error":"token"}"#
            };
            let code = if path.starts_with("GET /v1/search") {
                401
            } else {
                200
            };
            let msg = format!(
                "HTTP/1.1 {code} OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = std::io::Write::write_all(&mut stream, msg.as_bytes());
        }
    });
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut child = Command::new(env!("CARGO_BIN_EXE_ljos-mcp"))
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home.path())
        .env("USER", "walk")
        .env("PACKSET_URL", format!("http://{addr}"))
        .env("PACKSET_WORKSPACE", "seat")
        .env("PACKSET_HOME", home.path())
        .env_remove("PACKSET_TOKEN")
        .current_dir(home.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(30));
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let _ = Command::new("kill").arg(pid.to_string()).status();
    });
    let lines = [
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "acme-cli", "version": "1"}}}),
        serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
            "name": "ljos_search", "arguments": {"query": "lexical default"}}}),
    ];
    let mut stdin = child.stdin.take().unwrap();
    for line in &lines {
        writeln!(stdin, "{line}").unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        !stderr.contains("panicked"),
        "stderr:\n{stderr}\nstdout:\n{stdout}"
    );
    let answers: Vec<serde_json::Value> = stdout
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    let call = answers
        .iter()
        .find(|answer| answer["id"] == 2)
        .unwrap_or_else(|| panic!("no search answer\nstdout:\n{stdout}\nstderr:\n{stderr}"));
    assert_ne!(call["result"]["isError"], true, "{call}");
    let said = call.to_string();
    assert!(
        said.contains("no token for the search"),
        "{said}\nstderr:\n{stderr}"
    );
    assert!(said.contains("PACKSET_TOKEN"), "{said}");
    assert!(said.contains("PACKSET_HOME"), "{said}");
}

/// A missing habitat binary names the program and points at doctor.
/// The which crate's "cannot find binary path" is not the next step.
#[test]
fn a_missing_habitat_binary_names_doctor() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join(".config")).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        home.path().join(".config/gitconfig"),
        "[user]\n\tname = Walk User\n\temail = walk@example.com\n",
    )
    .unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut child = Command::new(env!("CARGO_BIN_EXE_ljos-mcp"))
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home.path())
        .env("GIT_CONFIG_GLOBAL", home.path().join(".config/gitconfig"))
        .env("LJOS_SEAT", "alice")
        .current_dir(home.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(30));
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let _ = Command::new("kill").arg(pid.to_string()).status();
    });
    let lines = [
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "acme-cli", "version": "1"}}}),
        serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {
            "name": "ljos_recall", "arguments": {"issue": "demo-2f5j"}}}),
    ];
    let mut stdin = child.stdin.take().unwrap();
    for line in &lines {
        writeln!(stdin, "{line}").unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    let stderr = String::from_utf8(out.stderr).unwrap();
    let answers: Vec<serde_json::Value> = stdout
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    let call = answers
        .iter()
        .find(|answer| answer["id"] == 2)
        .unwrap_or_else(|| panic!("no recall answer\nstdout:\n{stdout}\nstderr:\n{stderr}"));
    assert_eq!(call["result"]["isError"], true, "{call}");
    let said = call.to_string();
    assert!(said.contains("vissue not on PATH"), "{said}");
    assert!(said.contains("ljos doctor"), "{said}");
    assert!(!said.contains("cannot find binary path"), "{said}");
}

/// A fresh home has no seat file, no `PACKSET_HOME`, and no writer.
/// `tools/list` is still the whole set, and a search is a tool error that
/// names the install. A protocol error would drop the list.
#[test]
fn tools_list_is_the_full_set_with_an_empty_home_and_no_box_env() {
    let home = tempfile::tempdir().unwrap();
    // Not the default port. A writer another test left on 8761 belongs to
    // another home and is not this seat's pack.
    let held = refused_port::RefusedPort::reserve();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut child = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["mcp"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home.path())
        .env("USER", "walk")
        .env("LOGNAME", "walk")
        .env("LJOS_MCP_TOOLS", "all")
        .env("PACKSET_PORT", held.port().to_string())
        .env("PACKSET_TIMEOUT_MS", "400")
        .env("LJOS_PACK_TIMEOUT_MS", "400")
        .env_remove("LJOS_SEAT")
        .env_remove("VISSUE_AGENT")
        .env_remove("VISSUE_ROOT")
        .env_remove("PACKSET_HOME")
        .env_remove("PACKSET_URL")
        .env_remove("PACKSET_TOKEN")
        .env_remove("PACKSET_TOKEN_FILE")
        .env_remove("LJOS_HOME")
        .current_dir(home.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(20));
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let _ = Command::new("kill").arg(pid.to_string()).status();
    });
    let lines = [
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "probe", "version": "0"}}}),
        serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
        serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
            "name": "ljos_search", "arguments": {"query": "lexical default"}}}),
    ];
    let started = std::time::Instant::now();
    let mut stdin = child.stdin.take().unwrap();
    for line in &lines {
        writeln!(stdin, "{line}").unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let elapsed = started.elapsed();
    let stdout = String::from_utf8(out.stdout).unwrap();
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        elapsed < Duration::from_secs(8),
        "discovery took {elapsed:?}\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(!stderr.contains("panicked"), "stderr:\n{stderr}");
    for line in stdout.lines().filter(|line| !line.is_empty()) {
        serde_json::from_str::<serde_json::Value>(line)
            .unwrap_or_else(|err| panic!("stdout is not JSON: {err}: {line}\nstderr:\n{stderr}"));
    }
    let answers: Vec<serde_json::Value> = stdout
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    let by_id = |id: u64| {
        answers
            .iter()
            .find(|answer| answer["id"] == id)
            .unwrap_or_else(|| panic!("no answer {id}\nstdout:\n{stdout}\nstderr:\n{stderr}"))
            .clone()
    };
    let list = by_id(2);
    assert!(list.get("error").is_none(), "{list}");
    let names: Vec<&str> = list["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .map(|tool| tool["name"].as_str().expect("name"))
        .collect();
    assert_eq!(names, EVERY_TOOL, "stdout:\n{stdout}");
    let search = by_id(3);
    assert!(
        search.get("error").is_none(),
        "a protocol error drops the tool list: {search}"
    );
    assert_eq!(search["result"]["isError"], true, "{search}");
    let said = search.to_string();
    assert!(
        (said.contains("packset is not on PATH")
            && said.contains("cargo install --locked packset"))
            || said.contains("packset ensure"),
        "{said}"
    );
    assert!(!said.contains("os error"), "{said}");
    assert!(!said.contains("Nothing matched"), "{said}");
}

/// A writer that accepts and then says nothing used to come back as a
/// protocol error (`packsetd timed out`). The list stays, and the search
/// is a tool error that names the next command.
#[test]
fn a_silent_writer_is_a_tool_error_and_the_list_stays() {
    use std::io::Read;
    use std::net::TcpListener;
    let home = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            std::thread::sleep(Duration::from_secs(30));
        }
    });
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut child = Command::new(env!("CARGO_BIN_EXE_ljos-mcp"))
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home.path())
        .env("USER", "walk")
        .env("LJOS_MCP_TOOLS", "all")
        .env("PACKSET_URL", format!("http://{addr}"))
        .env("LJOS_MCP_TIMEOUT_MS", "700")
        .env_remove("LJOS_SEAT")
        .env_remove("PACKSET_HOME")
        .env_remove("PACKSET_TOKEN")
        .current_dir(home.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(20));
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let _ = Command::new("kill").arg(pid.to_string()).status();
    });
    let lines = [
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "probe", "version": "0"}}}),
        serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
        serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
            "name": "ljos_search", "arguments": {"query": "lexical default"}}}),
    ];
    let mut stdin = child.stdin.take().unwrap();
    for line in &lines {
        writeln!(stdin, "{line}").unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        !stderr.contains("panicked"),
        "stderr:\n{stderr}\nstdout:\n{stdout}"
    );
    let answers: Vec<serde_json::Value> = stdout
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    let by_id = |id: u64| {
        answers
            .iter()
            .find(|answer| answer["id"] == id)
            .unwrap_or_else(|| panic!("no answer {id}\nstdout:\n{stdout}\nstderr:\n{stderr}"))
            .clone()
    };
    let list = by_id(2);
    assert!(list.get("error").is_none(), "{list}");
    let names: Vec<&str> = list["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .map(|tool| tool["name"].as_str().expect("name"))
        .collect();
    assert_eq!(names, EVERY_TOOL);
    let search = by_id(3);
    assert!(
        search.get("error").is_none(),
        "a protocol error drops the tool list: {search}"
    );
    assert_eq!(search["result"]["isError"], true, "{search}");
    let said = search.to_string();
    assert!(
        said.contains("packset ensure") || said.contains("cargo install --locked packset"),
        "{said}"
    );
    assert!(
        !said.contains("\"code\":-32603") && !said.contains("packsetd timed out"),
        "{said}"
    );
}

/// A writer that answers 401 for this home's token is a tool error, the
/// same sentence `ljos search` prints. An empty "nothing matched" page
/// hides the refusal.
#[test]
fn a_refused_token_is_a_tool_error_and_the_list_stays() {
    use std::io::Read;
    use std::net::TcpListener;
    let home = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let mut buf = [0u8; 2048];
            let _ = stream.read(&mut buf);
            let body = r#"{"error":"token"}"#;
            let msg = format!(
                "HTTP/1.1 401 Unauthorized\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = std::io::Write::write_all(&mut stream, msg.as_bytes());
        }
    });
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut child = Command::new(env!("CARGO_BIN_EXE_ljos-mcp"))
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home.path())
        .env("USER", "walk")
        .env("LJOS_MCP_TOOLS", "all")
        .env("PACKSET_URL", format!("http://{addr}"))
        .env("PACKSET_TOKEN", "seat-token")
        .env("PACKSET_WORKSPACE", "seat")
        .env("PACKSET_TIMEOUT_MS", "800")
        .env_remove("LJOS_SEAT")
        .env_remove("PACKSET_HOME")
        .current_dir(home.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(20));
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let _ = Command::new("kill").arg(pid.to_string()).status();
    });
    let lines = [
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "probe", "version": "0"}}}),
        serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
        serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
            "name": "ljos_search", "arguments": {"query": "lexical default"}}}),
    ];
    let mut stdin = child.stdin.take().unwrap();
    for line in &lines {
        writeln!(stdin, "{line}").unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        !stderr.contains("panicked"),
        "stderr:\n{stderr}\nstdout:\n{stdout}"
    );
    let answers: Vec<serde_json::Value> = stdout
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    let by_id = |id: u64| {
        answers
            .iter()
            .find(|answer| answer["id"] == id)
            .unwrap_or_else(|| panic!("no answer {id}\nstdout:\n{stdout}\nstderr:\n{stderr}"))
            .clone()
    };
    let list = by_id(2);
    assert!(list.get("error").is_none(), "{list}");
    assert_eq!(
        list["result"]["tools"].as_array().expect("tools").len(),
        EVERY_TOOL.len()
    );
    let search = by_id(3);
    assert!(search.get("error").is_none(), "{search}");
    assert_eq!(search["result"]["isError"], true, "{search}");
    let said = search.to_string();
    assert!(said.contains("answered 401"), "{said}");
    assert!(said.contains("packset ensure"), "{said}");
    assert!(!said.contains("Nothing matched"), "{said}");
}
