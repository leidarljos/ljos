//! An ljos-mcp ends when its input does or its client dies, and answers
//! what it already read first. A shell that only launched it is not the
//! client.
//!
//! The pack here says when a search reaches it and answers seven seconds
//! later, longer than the five seconds rmcp waits for a handler once the
//! input ends. The client closes stdin as soon as the search is in
//! flight; the answer still arrives and the server exits cleanly.

ljos_test_boot::harness!();
use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn slow_pack(delay: Duration) -> (String, mpsc::Receiver<()>) {
    let (arrived, search_arrived) = mpsc::channel();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let arrived = arrived.clone();
            std::thread::spawn(move || {
                let mut head = [0u8; 4096];
                let n = stream.read(&mut head).unwrap_or(0);
                let line = String::from_utf8_lossy(&head[..n]);
                let payload = if line.starts_with("GET /v1/search") {
                    let _ = arrived.send(());
                    std::thread::sleep(delay);
                    r#"{"hits":[{"id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","text":"Pin the review set before a release.","kind":"preference","score":1.0}]}"#
                } else {
                    "{}"
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                    payload.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            });
        }
    });
    (format!("http://{addr}"), search_arrived)
}

fn server(home: &std::path::Path) -> Command {
    let tracker = home.join("tracker");
    std::fs::create_dir_all(&tracker).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "seats = [\"probe\"]\n").unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ljos-mcp"));
    cmd.env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("VISSUE_ROOT", &tracker)
        .env("LJOS_SEAT", "probe")
        .env("PACKSET_WORKSPACE", "probe")
        // A search asks the writer only when this seat can show a token.
        // The stand-in answers without checking it.
        .env("PACKSET_TOKEN", "probe-token")
        .current_dir(home);
    cmd
}

fn initialize() -> [serde_json::Value; 2] {
    [
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "probe", "version": "0"}}}),
        serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    ]
}

#[test]
fn stdin_eof_answers_the_call_in_flight_then_exits() {
    let home = tempfile::tempdir().unwrap();
    let (url, search_arrived) = slow_pack(Duration::from_secs(7));
    let mut child = server(home.path())
        .env("PACKSET_URL", url)
        // The deadline client keeps an MCP read to about a second unless
        // the seat raised both of these. Seven seconds is longer than the
        // five rmcp waits after the input ends.
        .env("PACKSET_TIMEOUT_MS", "15000")
        .env("LJOS_MCP_TIMEOUT", "60")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let pid = child.id();
    let (exited, watchdog) = mpsc::channel::<()>();
    std::thread::spawn(move || {
        if watchdog.recv_timeout(Duration::from_secs(60)).is_err() {
            #[expect(
                clippy::disallowed_methods,
                reason = "starts a program outside git hook code"
            )]
            let _ = Command::new("kill").arg(pid.to_string()).status();
        }
    });
    let mut stdin = child.stdin.take().unwrap();
    for line in initialize() {
        writeln!(stdin, "{line}").unwrap();
    }
    let search = serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
        "params": {"name": "ljos_search", "arguments": {"query": "review set"}}});
    writeln!(stdin, "{search}").unwrap();
    search_arrived
        .recv_timeout(Duration::from_secs(30))
        .expect("the search never reached the pack");
    let started = Instant::now();
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let took = started.elapsed();
    let _ = exited.send(());
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(out.status.success(), "{:?}\n{stdout}", out.status);
    assert!(took < Duration::from_secs(45), "took {took:?}");
    let answer = stdout
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .find(|value| value["id"] == 2)
        .unwrap_or_else(|| panic!("no answer to the search after {took:?}:\n{stdout}"));
    assert!(
        answer.to_string().contains("Pin the review set"),
        "{answer}"
    );
}

#[cfg(unix)]
fn run_case(lines: &[serde_json::Value]) -> (bool, std::process::Output, String) {
    let home = tempfile::tempdir().unwrap();
    let mut child = server(home.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let pid = child.id();
    let mut stdin = child.stdin.take().unwrap();
    for line in initialize().iter().chain(lines) {
        writeln!(stdin, "{line}").unwrap();
    }
    drop(stdin);
    let ended = ended_within(pid, Duration::from_secs(10));
    if !ended {
        stop(pid);
    }
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    (ended, out, stdout)
}

#[cfg(unix)]
fn response_ids(stdout: &str) -> Vec<i64> {
    stdout
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter_map(|value| value.get("id").and_then(serde_json::Value::as_i64))
        .collect()
}

/// A malformed guard check does not block ordered calls that follow it,
/// even when one reuses the malformed call's id.
#[test]
#[cfg(unix)]
fn malformed_call_then_reused_id_ordered_calls_still_answer() {
    let lines = vec![
        serde_json::json!({"jsonrpc":"2.0","id":2,"method":"tools/call",
            "params":{"name":"ljos_guard_check","arguments":"bad"}}),
        serde_json::json!({"jsonrpc":"2.0","id":2,"method":"tools/call",
            "params":{"name":"ljos_note","arguments":{"text":"reuse"}}}),
        serde_json::json!({"jsonrpc":"2.0","id":3,"method":"tools/call",
            "params":{"name":"ljos_note","arguments":{"text":"fresh"}}}),
    ];
    let (ended, out, stdout) = run_case(&lines);
    assert!(ended, "still running 10 s after stdin closed\n{stdout}");
    assert!(out.status.success(), "{:?}\n{stdout}", out.status);
    let ids = response_ids(&stdout);
    assert!(ids.contains(&2), "no response for id 2\n{stdout}");
    assert!(ids.contains(&3), "no response for id 3\n{stdout}");
}

/// Unknown and invalid tool calls do not hold later ordered writes.
#[test]
#[cfg(unix)]
fn unknown_or_invalid_tool_call_does_not_hold_later_ordered_write() {
    let cases = [
        (
            "unknown tool",
            vec![
                serde_json::json!({"jsonrpc":"2.0","id":4,"method":"tools/call",
                    "params":{"name":"ljos_no_such_tool","arguments":{}}}),
                serde_json::json!({"jsonrpc":"2.0","id":5,"method":"tools/call",
                    "params":{"name":"ljos_note","arguments":{"text":"after unknown"}}}),
            ],
            5,
        ),
        (
            "missing arguments",
            vec![
                serde_json::json!({"jsonrpc":"2.0","id":6,"method":"tools/call",
                    "params":{"name":"ljos_note"}}),
                serde_json::json!({"jsonrpc":"2.0","id":7,"method":"tools/call",
                    "params":{"name":"ljos_note","arguments":{"text":"after missing"}}}),
            ],
            7,
        ),
    ];
    for (case, lines, must_answer) in cases {
        let (ended, out, stdout) = run_case(&lines);
        assert!(
            ended,
            "{case}: still running 10 s after stdin closed\n{stdout}"
        );
        assert!(out.status.success(), "{case}: {:?}\n{stdout}", out.status);
        let ids = response_ids(&stdout);
        assert!(
            ids.contains(&must_answer),
            "{case}: no response for id {must_answer}\n{stdout}"
        );
    }
}

/// One malformed ordered write must not hold later ordered writes forever.
#[test]
#[cfg(unix)]
fn malformed_ordered_write_does_not_block_following_writes() {
    let lines = vec![
        serde_json::json!({"jsonrpc":"2.0","id":8,"method":"tools/call",
            "params":{"name":"ljos_note","arguments":"bad"}}),
        serde_json::json!({"jsonrpc":"2.0","id":9,"method":"tools/call",
            "params":{"name":"ljos_note","arguments":{"text":"first"}}}),
        serde_json::json!({"jsonrpc":"2.0","id":10,"method":"tools/call",
            "params":{"name":"ljos_note","arguments":{"text":"second"}}}),
    ];
    let (ended, out, stdout) = run_case(&lines);
    assert!(ended, "still running 10 s after stdin closed\n{stdout}");
    assert!(out.status.success(), "{:?}\n{stdout}", out.status);
    let ids = response_ids(&stdout);
    let first = ids
        .iter()
        .position(|id| *id == 9)
        .unwrap_or_else(|| panic!("no response for id 9\n{stdout}"));
    let second = ids
        .iter()
        .position(|id| *id == 10)
        .unwrap_or_else(|| panic!("no response for id 10\n{stdout}"));
    assert!(first < second, "id 9 answered after id 10\n{stdout}");
}

/// A malformed call holds no slot at the end of input. A search is in
/// flight when bad params, an unknown tool and a line that is not JSON
/// arrive, and then stdin closes. The search answers and the server exits
/// inside the longest a call may run. A slot no request owned would hold
/// the input for the whole drain, which is that limit plus a margin; the
/// pack gets the same limit, so the server derives its drain from it too.
#[test]
#[cfg(unix)]
fn malformed_calls_hold_no_slot_and_the_call_before_eof_answers() {
    let home = tempfile::tempdir().unwrap();
    let bound = ljos_cli::longest_call_timeout();
    let (url, search_arrived) = slow_pack(Duration::from_secs(7));
    let mut child = server(home.path())
        .env("PACKSET_URL", url)
        .env("PACKSET_TIMEOUT_MS", bound.as_millis().to_string())
        // The default tool bound caps an MCP read at about a second. This
        // seat raises it so the seven-second stand-in still answers.
        .env("LJOS_MCP_TIMEOUT", "60")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let pid = child.id();
    let mut stdin = child.stdin.take().unwrap();
    for line in initialize() {
        writeln!(stdin, "{line}").unwrap();
    }
    let search = serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
        "params": {"name": "ljos_search", "arguments": {"query": "review set"}}});
    writeln!(stdin, "{search}").unwrap();
    search_arrived
        .recv_timeout(Duration::from_secs(30))
        .expect("the search never reached the pack");
    for line in [
        serde_json::json!({"jsonrpc":"2.0","id":3,"method":"tools/call",
            "params":{"name":"ljos_note","arguments":"bad"}}),
        serde_json::json!({"jsonrpc":"2.0","id":4,"method":"tools/call",
            "params":{"name":"ljos_no_such_tool","arguments":{}}}),
    ] {
        writeln!(stdin, "{line}").unwrap();
    }
    writeln!(stdin, "this line is not json {{").unwrap();
    let started = Instant::now();
    drop(stdin);
    let ended = ended_within(pid, bound);
    let took = started.elapsed();
    if !ended {
        stop(pid);
    }
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        ended,
        "still running {took:?} after stdin closed, past the {bound:?} a call may run\n{stdout}"
    );
    assert!(out.status.success(), "{:?}\n{stdout}", out.status);
    let answer = stdout
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .find(|value| value["id"] == 2)
        .unwrap_or_else(|| panic!("no answer to the search after {took:?}:\n{stdout}"));
    assert!(
        answer.to_string().contains("Pin the review set"),
        "{answer}"
    );
}

/// A search slower than the old fixed 35 s drain. The pack is allowed 45 s
/// and the tool call 60 s, so the server holds the end of stdin until the
/// answer is written. The default tool bound is 30 s and would cut this
/// call; the test sets the bound the way a seat allows a long pack read.
#[test]
fn a_call_longer_than_the_old_drain_still_answers_on_eof() {
    let home = tempfile::tempdir().unwrap();
    let (url, _search_arrived) = slow_pack(Duration::from_secs(36));
    let mut child = server(home.path())
        .env("PACKSET_URL", url)
        .env("PACKSET_TIMEOUT_MS", "45000")
        .env("LJOS_MCP_TIMEOUT", "60")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let pid = child.id();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(90));
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let _ = Command::new("kill").arg(pid.to_string()).status();
    });
    let mut stdin = child.stdin.take().unwrap();
    for line in initialize() {
        writeln!(stdin, "{line}").unwrap();
    }
    let search = serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
        "params": {"name": "ljos_search", "arguments": {"query": "review set"}}});
    writeln!(stdin, "{search}").unwrap();
    let started = Instant::now();
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let took = started.elapsed();
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(out.status.success(), "{:?}\n{stdout}", out.status);
    assert!(
        took > Duration::from_secs(35),
        "the call returned in {took:?}, inside the old 35 s drain"
    );
    assert!(took < Duration::from_secs(80), "took {took:?}");
    let answer = stdout
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .find(|value| value["id"] == 2)
        .unwrap_or_else(|| panic!("no answer to the search after {took:?}:\n{stdout}"));
    assert!(
        answer.to_string().contains("Pin the review set"),
        "{answer}"
    );
}

/// Gone, or exited and not yet reaped. A zombie still counts: the client
/// is dead, and `kill -0` would still succeed.
#[cfg(unix)]
fn process_ended(pid: u32) -> bool {
    #[cfg(target_os = "linux")]
    {
        let Ok(status) = std::fs::read_to_string(format!("/proc/{pid}/status")) else {
            return true;
        };
        status
            .lines()
            .find_map(|line| line.strip_prefix("State:"))
            .and_then(|rest| rest.trim().chars().next())
            .is_some_and(|state| state == 'Z' || state == 'X')
    }
    #[cfg(not(target_os = "linux"))]
    {
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let Ok(out) = Command::new("ps")
            .args(["-o", "stat=", "-p", &pid.to_string()])
            .output()
        else {
            return true;
        };
        if !out.status.success() {
            return true;
        }
        let stat = String::from_utf8_lossy(&out.stdout);
        let stat = stat.trim();
        stat.is_empty() || stat.starts_with('Z')
    }
}

#[cfg(unix)]
fn stop(pid: u32) {
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let _ = Command::new("kill").arg(pid.to_string()).status();
}

/// `python3` is the client. It is not a shell, so it is the ancestor the
/// server records. The test keeps the write end of stdin.
#[cfg(unix)]
const CLIENT_LAUNCH: &str = r#"
import sys, subprocess, time
mcp = sys.argv[1]
child = subprocess.Popen(
    [mcp], stdin=sys.stdin, stdout=sys.stdout, stderr=subprocess.DEVNULL
)
print(child.pid, flush=True)
sys.stdin.close()
time.sleep(600)
"#;

/// `python3` starts a shell that starts the server and then sleeps. The
/// shell is a launcher. Killing python leaves the shell, and the server
/// must still exit. The test keeps the write end of stdin.
#[cfg(unix)]
const LAUNCHER_LAUNCH: &str = r#"
import os, sys, subprocess, time
mcp = sys.argv[1]
os.dup2(1, 3)
sh = subprocess.Popen(
    ["/bin/sh", "-c", 'exec 4<&0; "$0" <&4 >&3 2>/dev/null & echo $!; exec 3>&-; exec 4>&-; sleep 600', mcp],
    stdin=sys.stdin,
    stdout=subprocess.PIPE,
    stderr=subprocess.DEVNULL,
    pass_fds=(3,),
)
mcp_pid = sh.stdout.readline().decode().strip()
print(f"{sh.pid} {mcp_pid}", flush=True)
sys.stdin.close()
time.sleep(600)
"#;

#[cfg(unix)]
fn python_client(home: &std::path::Path, script: &str) -> std::process::Child {
    let template = server(home);
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    return Command::new("python3")
        .args(["-c", script, env!("CARGO_BIN_EXE_ljos-mcp")])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .envs(template.get_envs().filter_map(|(k, v)| Some((k, v?))))
        .current_dir(home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
}

#[cfg(unix)]
fn await_initialize(stdout: &mut impl std::io::BufRead) {
    let mut line = String::new();
    loop {
        line.clear();
        assert!(
            stdout.read_line(&mut line).unwrap() > 0,
            "the server closed before initialize"
        );
        if serde_json::from_str::<serde_json::Value>(&line).is_ok_and(|value| value["id"] == 1) {
            break;
        }
    }
}

/// `pid` has exited within `limit`, or the last look says it has not.
#[cfg(unix)]
fn ended_within(pid: u32, limit: Duration) -> bool {
    let deadline = Instant::now() + limit;
    while Instant::now() < deadline {
        if process_ended(pid) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    process_ended(pid)
}

/// The client is python, not a shell. Killing it leaves stdin open in
/// this test. The server must exit.
#[test]
#[cfg(unix)]
fn the_clients_death_ends_the_server_with_stdin_still_open() {
    use std::io::BufRead as _;
    let home = tempfile::tempdir().unwrap();
    let mut child = python_client(home.path(), CLIENT_LAUNCH);
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = std::io::BufReader::new(child.stdout.take().unwrap());
    let mut err = child.stderr.take().unwrap();
    let mut line = String::new();
    stdout.read_line(&mut line).unwrap();
    let pid: u32 = line
        .trim()
        .parse()
        .unwrap_or_else(|_| panic!("the server's pid from {line:?}"));
    for line in initialize() {
        writeln!(stdin, "{line}").unwrap();
    }
    await_initialize(&mut stdout);
    child.kill().unwrap();
    child.wait().unwrap();
    let ended = ended_within(pid, Duration::from_secs(10));
    if !ended {
        stop(pid);
    }
    drop(stdin);
    let mut stderr = String::new();
    let _ = err.read_to_string(&mut stderr);
    assert!(ended, "the server outlived its client by 10 s\n{stderr}");
}

/// No request for the orphan window. The client that started the server
/// is still there, so the server stays up and still answers. Stdin stays
/// open.
#[test]
#[cfg(unix)]
fn an_orphan_exits_only_when_no_editor_holds_it() {
    let home = tempfile::tempdir().unwrap();
    let mut child = server(home.path())
        .env("LJOS_MCP_ORPHAN_IDLE", "2")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let pid = child.id();
    let watch = pid;
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(30));
        stop(watch);
    });
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = std::io::BufReader::new(child.stdout.take().unwrap());
    for line in initialize() {
        writeln!(stdin, "{line}").unwrap();
    }
    await_initialize(&mut stdout);
    // The process that started the server is the client, and it is still
    // here. A quiet stretch does not end the server. It still answers.
    std::thread::sleep(Duration::from_secs(6));
    let alive = !process_ended(pid);
    assert!(alive, "the client was still there and the server exited");
    let ping = serde_json::json!({"jsonrpc": "2.0", "id": 9, "method": "tools/list"});
    writeln!(stdin, "{ping}").unwrap();
    let mut line = String::new();
    let got = std::io::BufRead::read_line(&mut stdout, &mut line).unwrap();
    let _ = child.kill();
    let _ = child.wait();
    drop(stdin);
    assert!(got > 0, "no answer after the quiet stretch");
    assert!(
        line.contains("\"id\":9") || line.contains("\"id\": 9"),
        "{line}"
    );
}

/// A shell between the client and the server stays up. The server still
/// exits, because the client it recorded was the process behind the shell.
#[test]
#[cfg(unix)]
fn a_surviving_launcher_does_not_keep_the_server() {
    use std::io::BufRead as _;
    let home = tempfile::tempdir().unwrap();
    let mut child = python_client(home.path(), LAUNCHER_LAUNCH);
    let mut stdin = child.stdin.take().unwrap();
    let mut stdout = std::io::BufReader::new(child.stdout.take().unwrap());
    let mut err = child.stderr.take().unwrap();
    let mut line = String::new();
    stdout.read_line(&mut line).unwrap();
    let mut ids = line.split_whitespace();
    let sh_pid: u32 = ids
        .next()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("the shell's pid from {line:?}"));
    let mcp_pid: u32 = ids
        .next()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("the server's pid from {line:?}"));
    for line in initialize() {
        writeln!(stdin, "{line}").unwrap();
    }
    await_initialize(&mut stdout);
    child.kill().unwrap();
    child.wait().unwrap();
    let ended = ended_within(mcp_pid, Duration::from_secs(10));
    let launcher_alive = !process_ended(sh_pid);
    if !ended {
        stop(mcp_pid);
    }
    stop(sh_pid);
    drop(stdin);
    let mut stderr = String::new();
    let _ = err.read_to_string(&mut stderr);
    assert!(
        ended,
        "the server outlived the client behind its launcher by 10 s\n{stderr}"
    );
    assert!(
        launcher_alive,
        "the launcher died with the client\n{stderr}"
    );
}
