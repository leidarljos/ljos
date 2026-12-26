//! Regression for seat and session holder claim dedupe across MCP starts.

#![allow(
    clippy::disallowed_macros,
    reason = "a test writes its notes to the test harness, not to a person"
)]

ljos_test_boot::harness!();

#[path = "common/sibling.rs"]
mod sibling;

use std::io::{BufRead as _, BufReader, Write as _};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

const READ_TIMEOUT: Duration = Duration::from_secs(15);

fn result_text(answer: &serde_json::Value) -> String {
    answer["result"]["structuredContent"]["text"]
        .as_str()
        .map(str::to_string)
        .unwrap_or_else(|| answer.to_string())
}

fn spawn_stdout_reader(stdout: std::process::ChildStdout) -> Receiver<String> {
    let (tx, rx) = mpsc::channel();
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
    rx
}

fn read_response(lines: &Receiver<String>, id: u64) -> serde_json::Value {
    let deadline = Instant::now() + READ_TIMEOUT;
    loop {
        let now = Instant::now();
        assert!(
            now < deadline,
            "timed out after {READ_TIMEOUT:?} waiting for response {id}"
        );
        let line = lines
            .recv_timeout(deadline - now)
            .unwrap_or_else(|err| panic!("no response for {id} within {READ_TIMEOUT:?}: {err}"));
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        if value["id"].as_u64() == Some(id) {
            return value;
        }
    }
}

fn started_ids(org: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_started = false;
    for line in org.lines() {
        let line = line.trim_end();
        if line.starts_with("* STARTED ") {
            in_started = true;
            continue;
        }
        if line.starts_with("* ") {
            in_started = false;
            continue;
        }
        if in_started {
            if let Some(id) = line.trim().strip_prefix(":ID:") {
                let id = id.trim();
                if !id.is_empty() {
                    out.push(id.to_string());
                }
            }
        }
    }
    out
}

fn claim_rows(org: &str) -> Vec<String> {
    org.lines()
        .filter_map(|line| line.trim().strip_prefix(":CLAIMED_BY:"))
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

fn claimed_id(text: &str) -> Option<String> {
    text.lines()
        .find_map(|line| line.strip_prefix("claimed "))
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
}

fn started_under(text: &str, issue: &str) -> Option<String> {
    let prefix = format!("tracker: {issue} STARTED under ");
    text.lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .map(str::trim)
        .filter(|holder| !holder.is_empty())
        .map(str::to_string)
}

fn assert_seat_tag_shape(holder: &str) {
    assert!(
        holder.starts_with("saddle@"),
        "expected holder to start with saddle@, got {holder}"
    );
    assert_ne!(holder, "saddle", "expected tagged holder, got {holder}");
    let tag = holder.strip_prefix("saddle@").unwrap_or("");
    assert!(
        !tag.is_empty(),
        "expected non-empty tag after @ in {holder}"
    );
}

struct Env {
    _root: tempfile::TempDir,
    path: String,
    home: PathBuf,
    runtime: PathBuf,
    repo: PathBuf,
    tracker: PathBuf,
}

impl Env {
    fn spawn_mcp(&self) -> std::process::Child {
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ljos-mcp"));
        cmd.env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("PATH", &self.path)
            .env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", self.home.join(".config"))
            .env("XDG_DATA_HOME", self.home.join(".local/share"))
            .env("XDG_STATE_HOME", self.home.join(".local/state"))
            .env("XDG_RUNTIME_DIR", &self.runtime)
            .env("VISSUE_ROOT", &self.tracker)
            .env("VISSUE_NO_ROUTE", "1")
            // Exercise completion and table writes as well as the core tools.
            .env("LJOS_MCP_TOOLS", "all")
            .env("LJOS_TRACKER_GIT", "off")
            .env("LJOS_HOOKD", "off")
            .env("PACKSET_URL", "off")
            .current_dir(&self.repo)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        cmd.spawn().unwrap()
    }

    fn issue_org(&self, id: &str) -> String {
        let layout = vissue_core::Layout::new(&self.tracker, "Software");
        let project = self.repo.file_name().unwrap().to_str().unwrap();
        let doc = vissue_core::IssueDoc::parse_file(project, &layout.project_issues_path(project))
            .unwrap();
        assert_eq!(doc.headings.len(), 1, "a start must not fork the issue");
        assert_eq!(doc.headings[0].id, id);
        doc.render_string()
    }

    fn claimdag_get(&self, issue: &str) -> String {
        let node = ljos_cli::work_id(issue);
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let out = Command::new("claimdag")
            .arg("get")
            .arg(&node)
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("PATH", &self.path)
            .env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", self.home.join(".config"))
            .env("XDG_DATA_HOME", self.home.join(".local/share"))
            .env("XDG_STATE_HOME", self.home.join(".local/state"))
            .env("XDG_RUNTIME_DIR", &self.runtime)
            .env("VISSUE_ROOT", &self.tracker)
            .env("VISSUE_NO_ROUTE", "1")
            .env("LJOS_TRACKER_GIT", "off")
            .env("LJOS_HOOKD", "off")
            .current_dir(&self.repo)
            .output()
            .unwrap();
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    }
}

fn setup(case: &str) -> Env {
    let vissue = sibling::require("vissue").unwrap_or_else(|e| panic!("{e}"));
    let claimdag = sibling::require("claimdag").unwrap_or_else(|e| panic!("{e}"));
    let _deedar = sibling::require("deedar").unwrap_or_else(|e| panic!("{e}"));
    let siblings = vissue.parent().unwrap();
    assert_eq!(claimdag.parent(), Some(siblings));
    let path = format!("{}:/usr/bin:/bin", siblings.display());

    let root = tempfile::tempdir().unwrap();
    let home = root.path().join(format!("{case}-home"));
    let repo = root.path().join(format!("{case}-repo"));
    let tracker = root.path().join(format!("{case}-tracker"));
    let runtime = root.path().join(format!("{case}-run"));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&runtime).unwrap();
    std::fs::create_dir_all(tracker.join("Software")).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "seats = [\"saddle\"]\n").unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(repo.join("README.md"), "seed\n").unwrap();

    Env {
        _root: root,
        path,
        home,
        runtime,
        repo,
        tracker,
    }
}

fn assert_owner(case: &str, env: &Env, issue: &str, org: &str, expected_holder: &str) {
    let starts = started_ids(org);
    let claims = claim_rows(org);
    let get = env.claimdag_get(issue);
    let expected_actor = ljos_cli::work_id(&format!("{expected_holder}:{issue}"));
    assert_eq!(
        starts,
        vec![issue.to_owned()],
        "{case} started ids mismatch\n{org}"
    );
    assert_eq!(claims.len(), 1, "{case} claim rows mismatch\n{org}");
    assert_eq!(
        claims[0], expected_holder,
        "{case} claim row mismatch\nclaims={claims:?}\norg:\n{org}"
    );
    let first_line = get.lines().next().unwrap_or_default();
    let status = first_line.split_whitespace().nth(1);
    assert_eq!(
        status,
        Some("claimed"),
        "{case} claimdag status column mismatch\nget:\n{get}\norg:\n{org}"
    );
    assert!(
        first_line
            .split_whitespace()
            .any(|field| field == format!("assignee={expected_actor}")),
        "{case} claimdag occupancy mismatch\nexpected assignee={expected_actor}\nget:\n{get}\norg:\n{org}"
    );
}

fn assert_refused(answer: &serde_json::Value, issue: &str, owner: &str) {
    // A policy refusal carries the label and retry step in the two text
    // blocks. A protocol error would not say who holds the ticket.
    assert!(answer.get("error").is_none(), "{answer}");
    let result = &answer["result"];
    assert_eq!(result["isError"], false, "{answer}");
    let blocks = result["content"].as_array().unwrap();
    assert_eq!(blocks.len(), 2, "{answer}");
    let refusal = blocks[0]["text"].as_str().unwrap();
    let prefix = format!("label claim-conflict: claim: {issue} is held by another ({owner},");
    assert!(refusal.starts_with(&prefix), "{answer}");
    assert!(claimed_id(refusal).is_none(), "{refusal}");
    assert_eq!(
        blocks[1]["text"],
        "next: ljos_start did not do its work; follow the step the label names, or tell the person, then call ljos_start again",
        "{answer}"
    );
}

fn connect(
    env: &Env,
) -> (
    std::process::Child,
    std::process::ChildStdin,
    Receiver<String>,
) {
    let mut child = env.spawn_mcp();
    let mut stdin = child.stdin.take().unwrap();
    let stdout = spawn_stdout_reader(child.stdout.take().unwrap());
    writeln!(
        stdin,
        "{}",
        serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "probe", "version": "0"}
            }
        })
    )
    .unwrap();
    let _initialized = read_response(&stdout, 1);
    writeln!(
        stdin,
        "{}",
        serde_json::json!({"jsonrpc":"2.0","method":"notifications/initialized"})
    )
    .unwrap();
    (child, stdin, stdout)
}

fn check_exit(mut child: std::process::Child) {
    let wait_deadline = Instant::now() + READ_TIMEOUT;
    loop {
        if child.try_wait().unwrap().is_some() {
            break;
        }
        assert!(
            Instant::now() < wait_deadline,
            "timed out after {READ_TIMEOUT:?} waiting for ljos-mcp exit"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    let out = child.wait_with_output().unwrap();
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(!stderr.contains("panicked"), "{stderr}");
}

fn run_order(case: &str, first_meta: bool) {
    let env = setup(case);
    let seat = "saddle";
    let session = "harness-session-xyz1";
    let session_holder = format!("{seat}@{}", ljos_cli::session_tag(session));
    assert_seat_tag_shape(&session_holder);
    let (child, mut stdin, stdout) = connect(&env);

    let plain = serde_json::json!({
        "jsonrpc":"2.0","id":2,"method":"tools/call",
        "params":{"name":"ljos_start","arguments":{"seat":seat,"task":"plain start","repo":env.repo.display().to_string()}}
    });
    let meta = serde_json::json!({
        "jsonrpc":"2.0","id":3,"method":"tools/call",
        "params":{"name":"ljos_start","arguments":{"seat":seat,"task":"meta start","repo":env.repo.display().to_string()},"_meta":{"session_id":session}}
    });

    let (first, mut second, expected_first_holder, expected_holder) = if first_meta {
        (meta, plain, session_holder.as_str(), seat)
    } else {
        (plain, meta, seat, session_holder.as_str())
    };
    let mut call = |request: &serde_json::Value| {
        writeln!(stdin, "{request}").unwrap();
        read_response(&stdout, request["id"].as_u64().unwrap())
    };
    let first_text = result_text(&call(&first));
    let first_issue = claimed_id(&first_text).unwrap_or_default();
    assert!(
        !first_issue.is_empty(),
        "{case} first call did not claim an issue\n{first_text}"
    );
    let original = env.issue_org(&first_issue);
    assert_owner(case, &env, &first_issue, &original, expected_first_holder);

    // A bare caller and a tagged caller are distinct even on one connection.
    // A refusal must leave the task, options, checklist and owner unchanged.
    second["params"]["arguments"]["options"] = serde_json::json!(["ship", "hold"]);
    let refused = call(&second);
    assert_refused(&refused, &first_issue, expected_first_holder);
    assert_eq!(env.issue_org(&first_issue), original);

    let mut implicit_plan = second.clone();
    implicit_plan["id"] = serde_json::json!(7);
    implicit_plan["params"]["arguments"]["items"] = serde_json::json!(["a new plan"]);
    assert_refused(&call(&implicit_plan), &first_issue, expected_first_holder);
    assert_eq!(env.issue_org(&first_issue), original);

    let mut named = second.clone();
    named["id"] = serde_json::json!(8);
    named["params"]["arguments"]["issue"] = serde_json::json!(first_issue);
    assert_refused(&call(&named), &first_issue, expected_first_holder);
    assert_eq!(env.issue_org(&first_issue), original);

    let mut checklist = second.clone();
    checklist["id"] = serde_json::json!(4);
    checklist["params"]["arguments"]["issue"] = serde_json::json!(first_issue);
    checklist["params"]["arguments"]["items"] = serde_json::json!(["an unauthorized change"]);
    let denied = call(&checklist);
    assert_refused(&denied, &first_issue, expected_first_holder);
    assert_eq!(env.issue_org(&first_issue), original);
    assert_owner(case, &env, &first_issue, &original, expected_first_holder);

    // An explicit id still belongs to its holder. In particular a sitting
    // must check the holder before adding the first checklist child.
    let (other, mut sink, reply) = connect(&env);
    for (id, tool, args) in [
        (
            9,
            "ljos_note",
            serde_json::json!({"issue":first_issue,"text":"another note"}),
        ),
        (
            10,
            "ljos_options",
            serde_json::json!({"issue":first_issue,"options":["a","b"]}),
        ),
        (
            11,
            "ljos_sitting",
            serde_json::json!({"issue":first_issue,"items":["new item"]}),
        ),
        (12, "ljos_claim", serde_json::json!({"node":first_issue})),
        (13, "ljos_complete", serde_json::json!({"node":first_issue})),
        (
            14,
            "ljos_finish",
            serde_json::json!({"issue":first_issue,"lesson":"wrong owner"}),
        ),
        (15, "ljos_release", serde_json::json!({"node":first_issue})),
        (
            16,
            "ljos_note",
            serde_json::json!({"id":first_issue,"text":"alias note"}),
        ),
        (
            17,
            "ljos_options",
            serde_json::json!({"id":first_issue,"options":["a","b"]}),
        ),
        (
            18,
            "ljos_deed",
            serde_json::json!({"id":first_issue,"add":"deed-file-fixture"}),
        ),
        (
            19,
            "ljos_table",
            serde_json::json!({"id":first_issue,"name":"data","csv":"k,v\nx,1"}),
        ),
        (
            20,
            "ljos_finish",
            serde_json::json!({"id":first_issue,"lesson":"wrong holder"}),
        ),
        (
            21,
            "ljos_sitting",
            serde_json::json!({"id":first_issue,"items":["another"]}),
        ),
    ] {
        let mut peer = second.clone();
        peer["id"] = serde_json::json!(id);
        peer["params"]["name"] = serde_json::json!(tool);
        peer["params"]["arguments"] = args;
        peer["params"]["arguments"]["seat"] = serde_json::json!(seat);
        // A server with no in-memory sitting must enforce the same rule.
        let check_refusal = |response: serde_json::Value| {
            let prefix = format!("label claim-conflict: claim: {first_issue} is held by another ({expected_first_holder},");
            assert!(
                response["result"]["content"][0]["text"]
                    .as_str()
                    .is_some_and(|s| s.starts_with(&prefix)),
                "{tool}: {response}"
            );
            assert_eq!(env.issue_org(&first_issue), original, "{tool}");
            assert_owner(case, &env, &first_issue, &original, expected_first_holder);
        };
        check_refusal(call(&peer));
        writeln!(sink, "{peer}").unwrap();
        check_refusal(read_response(&reply, peer["id"].as_u64().unwrap()));
    }
    drop(sink);
    drop(reply);
    check_exit(other);

    // Only the owner releases the ticket. The second caller then takes
    // the same ticket, with one tracker entry and one matching graph actor.
    let mut release = first.clone();
    release["id"] = serde_json::json!(5);
    release["params"]["name"] = serde_json::json!("ljos_release");
    release["params"]["arguments"] = serde_json::json!({"seat": seat, "node": first_issue});
    let released = call(&release);
    assert!(
        released["result"]["structuredContent"]["text"].is_string(),
        "{released}"
    );
    let vacant = env.issue_org(&first_issue);
    assert!(started_ids(&vacant).is_empty(), "{vacant}");
    assert!(claim_rows(&vacant).is_empty(), "{vacant}");
    second["id"] = serde_json::json!(6);
    second["params"]["arguments"]["issue"] = serde_json::json!(first_issue);
    second["params"]["arguments"]["options"] = serde_json::json!([]);
    let second_text = result_text(&call(&second));
    drop(stdin);
    drop(stdout);
    check_exit(child);

    let second_issue = claimed_id(&second_text).unwrap_or_default();
    assert_eq!(
        first_issue, second_issue,
        "{case} issue ids mismatch\nfirst:\n{first_text}\nsecond:\n{second_text}"
    );
    let issue = second_issue;
    let first_holder = started_under(&first_text, &issue).unwrap_or_default();
    let second_holder = started_under(&second_text, &issue).unwrap_or_default();
    if first_meta {
        assert_seat_tag_shape(&first_holder);
    } else {
        assert_seat_tag_shape(&second_holder);
    }
    assert_eq!(
        first_holder, expected_first_holder,
        "{case} first caller holder mismatch\nfirst:\n{first_text}"
    );
    assert_eq!(
        second_holder, expected_holder,
        "{case} second caller holder mismatch\nsecond:\n{second_text}"
    );
    let org = env.issue_org(&issue);
    assert_owner(case, &env, &issue, &org, expected_holder);
    if !first_meta {
        assert_seat_tag_shape(&claim_rows(&org)[0]);
    }
}

#[test]
fn plain_then_session_meta_keeps_one_started_claim() {
    run_order("plain-then-meta", false);
}

#[test]
fn session_meta_then_plain_keeps_one_started_claim() {
    run_order("meta-then-plain", true);
}
