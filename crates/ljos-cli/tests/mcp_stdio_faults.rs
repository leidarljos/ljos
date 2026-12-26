//! `ljos mcp` stays up over stdio. A failure is one line and names the command.
//!
//! The pack here is a stand-in on a free port. The show case uses the real
//! `vissue` and the real `ljos` binary.

ljos_test_boot::harness!();

#[path = "common/sibling.rs"]
mod sibling;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::fd::{AsRawFd, FromRawFd, RawFd};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::Duration;

fn pack(body_for: impl Fn(&str) -> (u16, &'static str) + Send + Sync + 'static) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let body_for = Arc::new(body_for);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let body_for = body_for.clone();
            std::thread::spawn(move || {
                let mut buf = [0u8; 8192];
                let n = stream.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]);
                let path = head.split_whitespace().nth(1).unwrap_or("/");
                let (code, payload) = body_for(path);
                let reason = if code == 503 {
                    "Service Unavailable"
                } else {
                    "OK"
                };
                let resp = format!(
                    "HTTP/1.1 {code} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                    payload.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            });
        }
    });
    format!("http://{addr}")
}

fn hits() -> String {
    pack(|path| {
        if path.starts_with("/v1/search") {
            (
                200,
                r#"{"hits":[{"id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","text":"Seat the kiln door only when cold.","kind":"lesson","score":0.9}]}"#,
            )
        } else {
            (200, r#"{"line":"ok","ready":true,"atoms":[]}"#)
        }
    })
}

fn lexical_hits() -> String {
    pack(|path| {
        if path.starts_with("/v1/search") {
            (
                200,
                r#"{"hits":[{"id":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb","text":"The greeting prints only when GREET is yes.","kind":"lesson","score":0.4}]}"#,
            )
        } else if path.starts_with("/v1/status") {
            (200, r#"{"embedder":{"available":false}}"#)
        } else {
            (200, r#"{"ready":true,"atoms":[]}"#)
        }
    })
}

fn busy() -> String {
    pack(|_path| (503, r#"{"error":"busy","line":"busy, retrying"}"#))
}

/// Search answers busy. The atom list has one lesson the query names.
fn busy_lesson() -> String {
    pack(|path| {
        if path.starts_with("/v1/search") {
            (503, r#"{"error":"busy","line":"busy, retrying"}"#)
        } else if path.starts_with("/v1/atoms") {
            (
                200,
                r#"{"atoms":[{"id":"kiln1","kind":"lesson","text":"Seat the kiln door only when cold.","entities":["seat:ada"]}]}"#,
            )
        } else if path.starts_with("/v1/status") {
            (
                200,
                r#"{"embedder":{"available":true,"answering":true,"enabled":true}}"#,
            )
        } else {
            (200, r#"{"ready":true,"atoms":[]}"#)
        }
    })
}

struct Session {
    child: std::process::Child,
    stdin: std::process::ChildStdin,
    lines: Receiver<String>,
    home: tempfile::TempDir,
}

impl Session {
    fn open(extra: &[(&str, &str)]) -> Self {
        let home = tempfile::tempdir().unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ljos-mcp"));
        cmd.env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", home.path())
            .env("XDG_CONFIG_HOME", home.path().join(".config"))
            .env("XDG_STATE_HOME", home.path().join("state"))
            .env("PACKSET_AUTH", "off")
            .env("PACKSET_TOKEN", "probe-token")
            .env("PACKSET_WORKSPACE", "ada")
            .env("PACKSET_TIMEOUT_MS", "800")
            .env("LJOS_SEARCH_WAIT", "0")
            .env("LJOS_SEARCH_WARMUP_WAIT", "0")
            .env("LJOS_MCP_ORPHAN_IDLE", "off")
            .env("LJOS_TRACKER_GIT", "off")
            .env("LJOS_SEAT", "ada")
            .current_dir(home.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        for (key, value) in extra {
            cmd.env(key, value);
        }
        let mut child = cmd.spawn().unwrap();
        let stdin = child.stdin.take().unwrap();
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
        let mut session = Self {
            child,
            stdin,
            lines,
            home,
        };
        session.send(
            &serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
                "protocolVersion":"2025-06-18","capabilities":{},
                "clientInfo":{"name":"probe","version":"0"}
            }}),
        );
        session.send(&serde_json::json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
        let init = session.next(Duration::from_secs(8));
        assert_eq!(init["result"]["serverInfo"]["name"], "ljos", "{init}");
        session
    }

    fn send(&mut self, value: &serde_json::Value) {
        writeln!(self.stdin, "{value}").unwrap();
        self.stdin.flush().unwrap();
    }

    fn send_raw(&mut self, text: &str) {
        self.stdin.write_all(text.as_bytes()).unwrap();
        self.stdin.flush().unwrap();
    }

    fn next(&self, timeout: Duration) -> serde_json::Value {
        let line = self
            .lines
            .recv_timeout(timeout)
            .unwrap_or_else(|err| panic!("no line ({err}), alive={}", self.child.id()));
        serde_json::from_str(&line).unwrap_or_else(|err| panic!("{err}: {line}"))
    }

    fn alive(&mut self) -> bool {
        self.child.try_wait().ok().flatten().is_none()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.home.path();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn text_of(value: &serde_json::Value) -> String {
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
}

fn first_line(value: &serde_json::Value) -> String {
    value["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or("")
        .to_string()
}

fn call(
    session: &mut Session,
    id: u64,
    name: &str,
    arguments: serde_json::Value,
) -> serde_json::Value {
    session.send(&serde_json::json!({
        "jsonrpc": "2.0", "id": id, "method": "tools/call",
        "params": {"name": name, "arguments": arguments}
    }));
    session.next(Duration::from_secs(12))
}

#[test]
fn a_bad_line_names_the_command_and_the_server_stays_up() {
    let url = hits();
    let mut session = Session::open(&[("PACKSET_URL", &url)]);
    session.send_raw("not json\n");
    session.send_raw("{}\n");
    session.send(&serde_json::json!({"jsonrpc":"2.0","id":9,"method":"no/such"}));
    session.send(
        &serde_json::json!({"jsonrpc":"2.0","id":10,"method":"tools/call","params":{
            "name":"ljos_nope","arguments":{}
        }}),
    );
    session.send(
        &serde_json::json!({"jsonrpc":"2.0","id":11,"method":"tools/call","params":{
            "name":"ljos_search","arguments":{"query":1}
        }}),
    );
    let mut saw_plain = false;
    let mut saw_invalid = false;
    let mut saw_method = false;
    let mut saw_tool = false;
    let mut saw_args = false;
    for _ in 0..5 {
        let value = session.next(Duration::from_secs(8));
        let raw = value.to_string();
        if raw.contains("ljos mcp --help") && raw.contains("not JSON") {
            saw_plain = true;
        }
        if raw.contains("ljos mcp --help") && raw.contains("not a JSON-RPC call") {
            saw_invalid = true;
        }
        if raw.contains("no/such") && raw.contains("ljos mcp --help") {
            saw_method = true;
        }
        if value["id"] == 10 {
            let line = first_line(&value);
            assert!(value["result"]["isError"] == true, "{value}");
            assert!(line.contains("run `ljos help`"), "{line}");
            assert!(!line.contains('\n'), "{line}");
            saw_tool = true;
        }
        if value["id"] == 11 {
            let line = first_line(&value);
            assert!(value["result"]["isError"] == true, "{value}");
            assert!(line.contains("ljos help search"), "{line}");
            assert!(!line.contains('\n'), "{line}");
            #[expect(
                clippy::disallowed_methods,
                reason = "starts a program outside git hook code"
            )]
            let help = Command::new(env!("CARGO_BIN_EXE_ljos"))
                .args(["help", "search"])
                .output()
                .unwrap();
            assert!(
                help.status.success(),
                "hinted command failed: {}{}",
                String::from_utf8_lossy(&help.stdout),
                String::from_utf8_lossy(&help.stderr)
            );
            saw_args = true;
        }
    }
    assert!(saw_plain, "a bad line did not name ljos mcp --help");
    assert!(saw_invalid, "an empty object did not name ljos mcp --help");
    assert!(saw_method, "an unknown method did not name ljos mcp --help");
    assert!(saw_tool, "an unknown tool did not name ljos help");
    assert!(saw_args, "bad arguments did not name ljos help search");
    let search = call(
        &mut session,
        12,
        "ljos_search",
        serde_json::json!({"query": "kiln"}),
    );
    assert_ne!(search["result"]["isError"], true, "{search}");
    assert!(session.alive(), "the server exited");
}

#[test]
fn a_missing_seat_and_a_missing_tracker_name_the_command() {
    let url = hits();
    let mut seated = Session::open(&[("PACKSET_URL", &url)]);
    // The open helper sets LJOS_SEAT. A write still needs the argument.
    let remember = call(
        &mut seated,
        2,
        "ljos_remember",
        serde_json::json!({"text": "Seat the kiln door only when cold."}),
    );
    let line = first_line(&remember);
    assert_eq!(remember["result"]["isError"], true, "{remember}");
    assert!(line.contains("`ljos seat`"), "{line}");
    assert!(!line.contains('\n'), "{line}");
    assert!(seated.alive());

    let mut bare = Session::open(&[("PACKSET_URL", &url)]);
    let filed = call(
        &mut bare,
        2,
        "ljos_file",
        serde_json::json!({"title": "Pick a codec", "project": "demo", "seat": "ada"}),
    );
    let line = text_of(&filed);
    assert_eq!(filed["result"]["isError"], true, "{filed}");
    assert!(line.contains("`ljos onboard`"), "{line}");
    assert!(bare.alive());
}

/// With no cargo on `PATH` the encoder's install is a download, and a search
/// reading does not tell an agent to fetch and run it.
#[test]
fn a_word_search_with_only_curl_points_at_the_install_page() {
    let url = lexical_hits();
    let tools = tempfile::tempdir().unwrap();
    let curl = tools.path().join("curl");
    ljos_cli::install_executable(&curl, "#!/bin/sh\nexit 0\n").unwrap();
    let path = tools.path().display().to_string();
    let mut session = Session::open(&[("PACKSET_URL", &url), ("PATH", &path)]);
    let search = call(
        &mut session,
        2,
        "ljos_search",
        serde_json::json!({"query": "greeting", "seat": "ada"}),
    );
    assert_ne!(search["result"]["isError"], true, "{search}");
    let reading = search["result"]["structuredContent"]["reading"]
        .as_str()
        .unwrap_or("");
    assert!(
        reading.contains(
            "matched by words (encoder not installed), so read \
             https://leidarljos.github.io/ljos/getting-started.html#install or run `ljos doctor`."
        ),
        "{reading}"
    );
    for word in ["curl", "install.sh", "| sh", "&& sh"] {
        assert!(!reading.contains(word), "{word} in {reading}");
    }
    let again = call(
        &mut session,
        3,
        "ljos_search",
        serde_json::json!({"query": "greeting", "seat": "ada"}),
    );
    let reading = again["result"]["structuredContent"]["reading"]
        .as_str()
        .unwrap_or("");
    assert!(
        reading.contains("matched by words (encoder not installed).")
            && !reading.contains("getting-started"),
        "{reading}"
    );
}

#[test]
fn a_word_search_names_the_missing_encoder() {
    let url = lexical_hits();
    let mut session = Session::open(&[("PACKSET_URL", &url)]);
    let search = call(
        &mut session,
        2,
        "ljos_search",
        serde_json::json!({"query": "greeting", "seat": "ada"}),
    );
    assert_ne!(search["result"]["isError"], true, "{search}");
    let reading = search["result"]["structuredContent"]["reading"]
        .as_str()
        .unwrap_or("");
    assert!(
        reading.contains("encoder not installed")
            && (reading.contains("packset-embed") || reading.contains("getting-started.html")),
        "{reading}"
    );
    assert!(
        !reading.contains("install.sh") && !reading.contains("curl "),
        "{reading}"
    );
    assert!(
        !reading.contains("fraction") && !reading.contains("how many checks"),
        "{reading}"
    );
    assert!(session.alive());
}

#[test]
fn a_busy_pack_names_the_search_to_run_again() {
    let url = busy();
    let mut session = Session::open(&[("PACKSET_URL", &url)]);
    let search = call(
        &mut session,
        2,
        "ljos_search",
        serde_json::json!({"query": "kiln door"}),
    );
    assert_ne!(search["result"]["isError"], true, "{search}");
    let reading = search["result"]["structuredContent"]["reading"]
        .as_str()
        .unwrap_or("");
    assert_eq!(reading, ljos_cli::degraded::BUSY_LINE, "{reading}");
    let quoted = call(
        &mut session,
        4,
        "ljos_search",
        serde_json::json!({"query": "\""}),
    );
    assert_ne!(quoted["result"]["isError"], true, "{quoted}");
    let quoted = quoted["result"]["structuredContent"]["reading"]
        .as_str()
        .unwrap_or("")
        .to_string();
    assert_eq!(quoted, ljos_cli::degraded::BUSY_LINE, "{quoted}");
    assert!(session.alive());
    let remember = call(
        &mut session,
        3,
        "ljos_remember",
        serde_json::json!({"text": "Seat the kiln door only when cold.", "seat": "ada"}),
    );
    let line = first_line(&remember);
    assert!(
        line.contains("The pack is busy")
            && (line.contains("`ljos remember`") || line.contains("`ljos doctor`")),
        "{line}"
    );
    assert!(!line.contains('\n'), "{line}");
    assert!(session.alive());
}

fn serve_lines(handler: impl Fn(&str) -> (u16, String) + Send + Sync + 'static) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let handler = Arc::new(handler);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let handler = handler.clone();
            std::thread::spawn(move || {
                let mut buf = [0u8; 8192];
                let n = stream.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]);
                let path = head.split_whitespace().nth(1).unwrap_or("/");
                let (code, payload) = handler(path);
                let phrase = match code {
                    200 => "OK",
                    408 => "Request Timeout",
                    503 => "Service Unavailable",
                    _ => "Error",
                };
                let resp = format!(
                    "HTTP/1.1 {code} {phrase}\r\nContent-Type: application/json\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                    payload.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            });
        }
    });
    format!("http://{addr}")
}

/// Status is cold until the first search, then a failed encode.
fn cold_then_failed_pack(page: &'static str) -> String {
    let searches = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    serve_lines(move |path| {
        if path.starts_with("/v1/search") {
            searches.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            (200, page.to_string())
        } else if path.starts_with("/v1/status") {
            let body = if searches.load(std::sync::atomic::Ordering::Relaxed) > 0 {
                concat!(
                    r#"{"embedder":{"enabled":true,"binary":"/x/packset-embed","#,
                    r#""available":true,"answering":false,"#,
                    r#""error":"the runtime is missing"}}"#,
                )
            } else {
                concat!(
                    r#"{"embedder":{"enabled":true,"binary":"/x/packset-embed","#,
                    r#""available":true,"answering":null}}"#,
                )
            };
            (200, body.to_string())
        } else if path.starts_with("/v1/atoms") {
            (200, r#"{"atoms":[]}"#.to_string())
        } else {
            (200, r#"{"ready":true}"#.to_string())
        }
    })
}

/// `answering: false` with the writer's reason, and a fast search.
fn fast_failed_pack(page: &'static str) -> String {
    serve_lines(move |path| {
        if path.starts_with("/v1/search") {
            (200, page.to_string())
        } else if path.starts_with("/v1/status") {
            let body = concat!(
                r#"{"embedder":{"enabled":true,"binary":"/x/packset-embed","#,
                r#""available":true,"answering":false,"#,
                r#""error":"the runtime is missing"}}"#,
            );
            (200, body.to_string())
        } else if path.starts_with("/v1/atoms") {
            (200, r#"{"atoms":[]}"#.to_string())
        } else {
            (200, r#"{"ready":true}"#.to_string())
        }
    })
}

/// `answering: true` with no time left, and a fast search.
fn fast_answered_pack(page: &'static str) -> String {
    serve_lines(move |path| {
        if path.starts_with("/v1/search") {
            (200, page.to_string())
        } else if path.starts_with("/v1/status") {
            let body = concat!(
                r#"{"embedder":{"enabled":true,"binary":"/x/packset-embed","#,
                r#""available":true,"answering":true}}"#,
            );
            (200, body.to_string())
        } else if path.starts_with("/v1/atoms") {
            (200, r#"{"atoms":[]}"#.to_string())
        } else {
            (200, r#"{"ready":true}"#.to_string())
        }
    })
}

/// `answering: true` beside a positive `remaining_ms`, and a fast search.
fn fast_loading_pack(page: &'static str) -> String {
    serve_lines(move |path| {
        if path.starts_with("/v1/search") {
            (200, page.to_string())
        } else if path.starts_with("/v1/status") {
            let body = concat!(
                r#"{"embedder":{"enabled":true,"binary":"/x/packset-embed","#,
                r#""available":true,"answering":true,"remaining_ms":4000}}"#,
            );
            (200, body.to_string())
        } else if path.starts_with("/v1/atoms") {
            (200, r#"{"atoms":[]}"#.to_string())
        } else {
            (200, r#"{"ready":true}"#.to_string())
        }
    })
}

/// `answering: true` beside a positive `remaining_ms`, and a slow search.
fn slow_loading_pack() -> String {
    serve_lines(|path| {
        if path.starts_with("/v1/search") {
            std::thread::sleep(Duration::from_millis(2000));
            (200, r#"{"hits":[]}"#.to_string())
        } else if path.starts_with("/v1/status") {
            let body = concat!(
                r#"{"embedder":{"enabled":true,"binary":"/x/packset-embed","#,
                r#""available":true,"answering":true,"remaining_ms":4000}}"#,
            );
            (200, body.to_string())
        } else if path.starts_with("/v1/atoms") {
            (200, r#"{"atoms":[]}"#.to_string())
        } else {
            (200, r#"{"ready":true}"#.to_string())
        }
    })
}

/// Status reads during one `ljos_search`.
///
/// The rank probe reads status and does not note it. The search then
/// notes a failed encode. `ranking_now` is the writer's HTTP 408. A
/// later read, the one a second sentence read would make, is warm.
fn failed_then_shed_then_warm(page: &'static str) -> (String, Arc<std::sync::atomic::AtomicUsize>) {
    let reads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let seen = Arc::clone(&reads);
    let url = serve_lines(move |path| {
        if path.starts_with("/v1/search") {
            (200, page.to_string())
        } else if path.starts_with("/v1/status") {
            let n = seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            // 0 is the rank probe. 1 notes the failure. 2 is the shed
            // `ranking_now` reads. Anything after that is warm.
            if n <= 1 {
                let body = concat!(
                    r#"{"embedder":{"enabled":true,"binary":"/x/packset-embed","#,
                    r#""available":true,"answering":false,"#,
                    r#""error":"the runtime is missing"}}"#,
                );
                (200, body.to_string())
            } else if n == 2 {
                (
                    408,
                    r#"{"error":"the deadline passed before this request ran"}"#.to_string(),
                )
            } else {
                let body = concat!(
                    r#"{"embedder":{"enabled":true,"binary":"/x/packset-embed","#,
                    r#""available":true,"answering":true}}"#,
                );
                (200, body.to_string())
            }
        } else if path.starts_with("/v1/atoms") {
            (200, r#"{"atoms":[]}"#.to_string())
        } else {
            (200, r#"{"ready":true}"#.to_string())
        }
    });
    (url, reads)
}

#[test]
fn a_failed_ranking_keeps_the_writer_reason_on_ljos_search_after_a_shed() {
    let words = concat!(
        r#"{"hits":[{"id":"k1","kind":"lesson","text":"the kiln fires at dusk","#,
        r#""score":0.8,"ts":"2026-01-01T00:00:00.000Z","entities":["seat:ada"]}]}"#,
    );
    let (url, reads) = failed_then_shed_then_warm(words);
    let mut session = Session::open(&[
        ("PACKSET_URL", &url),
        ("LJOS_SEARCH_WAIT", "0"),
        ("LJOS_SEARCH_WARMUP_WAIT", "0"),
        ("LJOS_SEARCH_BUSY_WAIT", "0"),
        // Zero leaves the search path to read status, which notes the failure
        // before `ranking_now` is shed.
        ("PACKSET_TIMEOUT_MS", "0"),
    ]);
    let search = call(
        &mut session,
        2,
        "ljos_search",
        serde_json::json!({"query": "kiln", "seat": "ada"}),
    );
    assert_ne!(search["result"]["isError"], true, "{search}");
    let reading = search["result"]["structuredContent"]["reading"]
        .as_str()
        .unwrap_or("");
    assert!(
        reading.contains("The encoder failed (the runtime is missing)")
            && reading.contains("these rows match words")
            && !reading.contains("the last encode did not answer")
            && !reading.contains("not answered"),
        "{reading} status_reads={}",
        reads.load(std::sync::atomic::Ordering::SeqCst)
    );
}

#[test]
fn a_failed_encode_after_the_first_page_is_named_on_ljos_search() {
    let words = concat!(
        r#"{"hits":[{"id":"k1","kind":"lesson","text":"the kiln fires at dusk","#,
        r#""score":0.8,"ts":"2026-01-01T00:00:00.000Z","entities":["seat:ada"]}]}"#,
    );
    let url = cold_then_failed_pack(words);
    let mut session = Session::open(&[("PACKSET_URL", &url)]);
    let search = call(
        &mut session,
        2,
        "ljos_search",
        serde_json::json!({"query": "kiln", "seat": "ada"}),
    );
    assert_ne!(search["result"]["isError"], true, "{search}");
    let reading = search["result"]["structuredContent"]["reading"]
        .as_str()
        .unwrap_or("");
    assert!(
        reading.contains("The encoder failed (the runtime is missing)")
            && reading.contains("these rows match words")
            && reading.contains("packset stop && packset ensure")
            && !reading.contains("not answered"),
        "{reading}"
    );
    let empty_url = cold_then_failed_pack(r#"{"hits":[]}"#);
    let mut empty = Session::open(&[("PACKSET_URL", &empty_url)]);
    let search = call(
        &mut empty,
        2,
        "ljos_search",
        serde_json::json!({"query": "kiln", "seat": "ada"}),
    );
    let reading = search["result"]["structuredContent"]["reading"]
        .as_str()
        .unwrap_or("");
    assert!(
        reading.contains("The encoder failed (the runtime is missing)")
            && reading.contains("these rows match words"),
        "{reading}"
    );
}

#[test]
fn a_loading_child_with_time_left_warms_ljos_search() {
    let url = slow_loading_pack();
    let mut session = Session::open(&[
        ("PACKSET_URL", &url),
        ("LJOS_SEARCH_BUSY_WAIT", "0"),
        ("LJOS_CALL_TIMEOUT", "1"),
        // A positive PACKSET_TIMEOUT_MS skips the cold-encoder budget.
        ("PACKSET_TIMEOUT_MS", "0"),
    ]);
    let search = call(
        &mut session,
        2,
        "ljos_search",
        serde_json::json!({"query": "kiln", "seat": "ada"}),
    );
    assert_ne!(search["result"]["isError"], true, "{search}");
    let reading = search["result"]["structuredContent"]["reading"]
        .as_str()
        .unwrap_or("");
    assert_eq!(reading, ljos_cli::degraded::WARMING_LINE, "{reading}");
    assert!(!reading.contains("busy"), "{reading}");
}

#[test]
fn a_loading_child_with_time_left_names_loading_on_fast_ljos_search() {
    let words = concat!(
        r#"{"hits":[{"id":"k1","kind":"lesson","text":"the kiln fires at dusk","#,
        r#""score":0.8,"ts":"2026-01-01T00:00:00.000Z","entities":["seat:ada"]}]}"#,
    );
    let url = fast_loading_pack(words);
    let mut session = Session::open(&[
        ("PACKSET_URL", &url),
        ("LJOS_SEARCH_WAIT", "0"),
        ("LJOS_SEARCH_WARMUP_WAIT", "0"),
        ("LJOS_SEARCH_BUSY_WAIT", "0"),
    ]);
    let search = call(
        &mut session,
        2,
        "ljos_search",
        serde_json::json!({"query": "kiln", "seat": "ada"}),
    );
    assert_ne!(search["result"]["isError"], true, "{search}");
    let reading = search["result"]["structuredContent"]["reading"]
        .as_str()
        .unwrap_or("");
    assert!(
        reading.contains("These are word matches; the encoder is loading")
            && !reading.contains("Matched by the memory search."),
        "{reading}"
    );
    let empty_url = fast_loading_pack(r#"{"hits":[]}"#);
    let mut empty = Session::open(&[
        ("PACKSET_URL", &empty_url),
        ("LJOS_SEARCH_WAIT", "0"),
        ("LJOS_SEARCH_WARMUP_WAIT", "0"),
        ("LJOS_SEARCH_BUSY_WAIT", "0"),
    ]);
    let search = call(
        &mut empty,
        2,
        "ljos_search",
        serde_json::json!({"query": "kiln", "seat": "ada"}),
    );
    assert_ne!(search["result"]["isError"], true, "{search}");
    let reading = search["result"]["structuredContent"]["reading"]
        .as_str()
        .unwrap_or("");
    assert!(
        reading.contains("The encoder is loading")
            && !reading.contains("Matched by the memory search."),
        "{reading}"
    );
    // The server's own arguments are not the search it ran.
    assert!(
        reading.contains("rerun `ljos search kiln`") && !reading.contains("rerun `ljos`"),
        "{reading}"
    );
}

/// Status is a failed encode until `shed` is set, then every read is the
/// writer's HTTP 408.
fn failed_until_shed(page: &'static str) -> (String, Arc<std::sync::atomic::AtomicBool>) {
    let shed = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = Arc::clone(&shed);
    let url = serve_lines(move |path| {
        if path.starts_with("/v1/search") {
            (200, page.to_string())
        } else if path.starts_with("/v1/status") {
            if flag.load(std::sync::atomic::Ordering::SeqCst) {
                (
                    408,
                    r#"{"error":"the deadline passed before this request ran"}"#.to_string(),
                )
            } else {
                let body = concat!(
                    r#"{"embedder":{"enabled":true,"binary":"/x/packset-embed","#,
                    r#""available":true,"answering":false,"#,
                    r#""error":"the runtime is missing"}}"#,
                );
                (200, body.to_string())
            }
        } else if path.starts_with("/v1/atoms") {
            (200, r#"{"atoms":[]}"#.to_string())
        } else {
            (200, r#"{"ready":true}"#.to_string())
        }
    });
    (url, shed)
}

/// One session runs two calls. The first notes a failed encode. The
/// second one's status reads are all shed, so it has no failure of its own
/// to name and must not repeat the first call's reason.
#[test]
fn a_second_ljos_search_does_not_name_the_first_calls_failed_encode() {
    let words = concat!(
        r#"{"hits":[{"id":"k1","kind":"lesson","text":"the kiln fires at dusk","#,
        r#""score":0.8,"ts":"2026-01-01T00:00:00.000Z","entities":["seat:ada"]}]}"#,
    );
    let (url, shed) = failed_until_shed(words);
    let mut session = Session::open(&[("PACKSET_URL", &url), ("PACKSET_TIMEOUT_MS", "0")]);
    let first = call(
        &mut session,
        2,
        "ljos_search",
        serde_json::json!({"query": "kiln", "seat": "ada"}),
    );
    assert_ne!(first["result"]["isError"], true, "{first}");
    let reading = first["result"]["structuredContent"]["reading"]
        .as_str()
        .unwrap_or("");
    assert!(
        reading.contains("The encoder failed (the runtime is missing)"),
        "{reading}"
    );
    shed.store(true, std::sync::atomic::Ordering::SeqCst);
    let second = call(
        &mut session,
        3,
        "ljos_search",
        serde_json::json!({"query": "kiln", "seat": "ada"}),
    );
    assert_ne!(second["result"]["isError"], true, "{second}");
    let reading = second["result"]["structuredContent"]["reading"]
        .as_str()
        .unwrap_or("");
    assert!(
        !reading.contains("The encoder failed") && !reading.contains("the runtime is missing"),
        "{reading}"
    );
}

/// A dated `ljos_search` drops the same rows while the encoder loads, and
/// after a failed encode, as it does once the encoder has answered. A
/// loading page does not call the rows word matches. A kiln store is empty
/// for "a tuesday weather report".
#[test]
fn a_dated_ljos_search_filters_like_a_warm_search_while_the_encoder_loads() {
    let kiln_only = concat!(
        r#"{"hits":[{"id":"k1","kind":"lesson","text":"the kiln fires at dusk","#,
        r#""score":0.8,"ts":"2026-01-01T00:00:00.000Z","entities":["seat:ada"]}]}"#,
    );
    let mixed = concat!(
        r#"{"hits":[{"id":"k1","kind":"lesson","text":"the kiln fires at dusk","#,
        r#""score":0.8,"ts":"2026-01-01T00:00:00.000Z","entities":["seat:ada"]},"#,
        r#"{"id":"k2","kind":"lesson","text":"a tuesday weather report","#,
        r#""score":0.7,"ts":"2026-01-01T00:00:00.000Z","entities":["seat:ada"]}]}"#,
    );
    let cases = [
        (kiln_only, "a tuesday weather report", vec![]),
        (
            mixed,
            "a tuesday weather report",
            vec!["a tuesday weather report"],
        ),
        (mixed, "kiln", vec!["the kiln fires at dusk"]),
    ];
    for (page, query, want) in cases {
        for (name, url) in [
            ("cold", fast_loading_pack(page)),
            ("warm", fast_answered_pack(page)),
            ("failed", fast_failed_pack(page)),
        ] {
            let mut session = Session::open(&[
                ("PACKSET_URL", &url),
                ("LJOS_SEARCH_WAIT", "0"),
                ("LJOS_SEARCH_WARMUP_WAIT", "0"),
                ("LJOS_SEARCH_BUSY_WAIT", "0"),
            ]);
            let search = call(
                &mut session,
                2,
                "ljos_search",
                serde_json::json!({"query": query, "seat": "ada", "as_of": "2026-01-01"}),
            );
            assert_ne!(
                search["result"]["isError"], true,
                "{name} {query}: {search}"
            );
            let body = &search["result"]["structuredContent"];
            let reading = body["reading"].as_str().unwrap_or("");
            if name == "failed" {
                assert!(
                    reading.contains("The encoder failed"),
                    "{name} {query}: {reading}"
                );
            } else {
                assert!(
                    !reading.contains("word matches") && !reading.contains("encoder is loading"),
                    "{name} {query}: {reading}"
                );
            }
            let mut texts = Vec::new();
            for row in body["rows"].as_array().into_iter().flatten() {
                texts.push(row["text"].as_str().unwrap_or(""));
            }
            assert_eq!(texts, want, "{name} {query}: {body}");
        }
    }
}

/// `status` for the encoder, and `page` for a search dated 2026-01-01.
/// A search of now gets no hits.
fn dated_pack(status: &'static str, page: &'static str) -> String {
    serve_lines(move |path| {
        if path.starts_with("/v1/search") {
            let dated = path.contains("as_of=2026-01-01");
            let body = if dated { page } else { r#"{"hits":[]}"# };
            (200, body.to_string())
        } else if path.starts_with("/v1/status") {
            (200, status.to_string())
        } else if path.starts_with("/v1/atoms") {
            (200, r#"{"atoms":[]}"#.to_string())
        } else {
            (200, r#"{"ready":true}"#.to_string())
        }
    })
}

/// A dated `ljos_search` drops the row that does not bear on the query
/// and keeps the other three in the order the pack sent them, while the
/// encoder loads, after it has answered, and after a failed encode. That
/// order is not a score sort, an id sort either way, or the reverse.
#[test]
fn a_dated_ljos_search_keeps_three_kept_rows_in_pack_order() {
    let page = concat!(
        r#"{"hits":[{"id":"k2","kind":"lesson","text":"kiln door plan","#,
        r#""score":0.55,"ts":"2026-01-01T00:00:00.000Z","entities":["seat:ada"]},"#,
        r#"{"id":"w1","kind":"lesson","text":"a tuesday weather report","#,
        r#""score":0.7,"ts":"2026-01-01T00:00:00.000Z","entities":["seat:ada"]},"#,
        r#"{"id":"k3","kind":"lesson","text":"the kiln cools by dawn","#,
        r#""score":0.6,"ts":"2026-01-01T00:00:00.000Z","entities":["seat:ada"]},"#,
        r#"{"id":"k1","kind":"lesson","text":"the kiln fires at dusk","#,
        r#""score":0.9,"ts":"2026-01-01T00:00:00.000Z","entities":["seat:ada"]}]}"#,
    );
    let want = [
        "kiln door plan",
        "the kiln cools by dawn",
        "the kiln fires at dusk",
    ];
    let loading = concat!(
        r#"{"embedder":{"enabled":true,"binary":"/x/packset-embed","#,
        r#""available":true,"answering":true,"remaining_ms":4000}}"#,
    );
    let answered = concat!(
        r#"{"embedder":{"enabled":true,"binary":"/x/packset-embed","#,
        r#""available":true,"answering":true}}"#,
    );
    let failed = concat!(
        r#"{"embedder":{"enabled":true,"binary":"/x/packset-embed","#,
        r#""available":true,"answering":false,"#,
        r#""error":"the runtime is missing"}}"#,
    );
    for (name, url) in [
        ("cold", dated_pack(loading, page)),
        ("warm", dated_pack(answered, page)),
        ("failed", dated_pack(failed, page)),
    ] {
        let mut session = Session::open(&[
            ("PACKSET_URL", &url),
            ("LJOS_SEARCH_WAIT", "0"),
            ("LJOS_SEARCH_WARMUP_WAIT", "0"),
            ("LJOS_SEARCH_BUSY_WAIT", "0"),
        ]);
        let search = call(
            &mut session,
            2,
            "ljos_search",
            serde_json::json!({"query": "kiln", "as_of": "2026-01-01"}),
        );
        assert_ne!(search["result"]["isError"], true, "{name}: {search}");
        let body = &search["result"]["structuredContent"];
        let mut texts = Vec::new();
        for row in body["rows"].as_array().into_iter().flatten() {
            texts.push(row["text"].as_str().unwrap_or(""));
        }
        assert_eq!(texts, want, "{name}: {body}");
    }
}

/// This process's short name as a hold records it: procfs on Linux,
/// `/bin/ps` where there is none.
fn own_comm() -> String {
    if let Ok(comm) = std::fs::read_to_string("/proc/self/comm") {
        return comm.trim().to_string();
    }
    let pid = std::process::id().to_string();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut ps = Command::new("/bin/ps");
    let out = ps.args(["-o", "comm=", "-p", &pid]).output().unwrap();
    assert!(out.status.success(), "ps could not name pid {pid}");
    let text = String::from_utf8(out.stdout).unwrap();
    let path = std::path::Path::new(text.trim());
    path.file_name().unwrap().to_str().unwrap().to_string()
}

/// A dated `ljos_search` keeps another seat's row filed on the project of
/// the sitting this seat holds, as `ljos search --as-of` does. With no
/// hold, the same row is a weak cross-seat row and is dropped. The
/// relevance floor is off, so only the cross-seat filter decides.
#[test]
fn a_dated_ljos_search_keeps_a_foreign_row_on_the_sittings_project() {
    let page = concat!(
        r#"{"hits":[{"id":"k1","kind":"lesson","text":"the kiln fires at dusk","#,
        r#""score":0.8,"ts":"2026-01-01T00:00:00.000Z","#,
        r#""entities":["seat:bob","issue:demo-ab12"]}]}"#,
    );
    let comm = own_comm();
    for held in [true, false] {
        let run = tempfile::tempdir().unwrap();
        if held {
            let dir = run.path().join("ljos");
            std::fs::create_dir_all(&dir).unwrap();
            ljos_cli::write_file(
                dir.join("hold-ada"),
                format!(
                    "ada\nada\n{}\n{}\n2026-01-01T00:00:00Z\ndemo-cd34\n-\n",
                    std::process::id(),
                    comm
                ),
            )
            .unwrap();
        }
        let runtime = run.path().to_string_lossy().into_owned();
        for (name, url) in [
            ("cold", fast_loading_pack(page)),
            ("warm", fast_answered_pack(page)),
            ("failed", fast_failed_pack(page)),
        ] {
            let mut session = Session::open(&[
                ("PACKSET_URL", &url),
                ("XDG_RUNTIME_DIR", &runtime),
                ("LJOS_SEARCH_BUSY_WAIT", "0"),
            ]);
            let search = call(
                &mut session,
                2,
                "ljos_search",
                serde_json::json!({
                    "query": "kiln temperature schedule",
                    "seat": "ada",
                    "as_of": "2026-01-01",
                    "min_score": 0,
                }),
            );
            assert_ne!(search["result"]["isError"], true, "{name} {held}: {search}");
            let body = &search["result"]["structuredContent"];
            let texts: Vec<&str> = body["rows"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|row| row["text"].as_str().unwrap_or(""))
                .collect();
            let want: Vec<&str> = if held {
                vec!["the kiln fires at dusk"]
            } else {
                vec![]
            };
            assert_eq!(texts, want, "{name} held={held}: {body}");
        }
    }
}

#[test]
fn a_busy_pack_with_a_word_match_is_one_result_line() {
    let url = busy_lesson();
    let mut session = Session::open(&[("PACKSET_URL", &url), ("LJOS_SEARCH_BUSY_WAIT", "0")]);
    let search = call(
        &mut session,
        2,
        "ljos_search",
        serde_json::json!({"query": "kiln door", "seat": "ada"}),
    );
    assert_ne!(search["result"]["isError"], true, "{search}");
    let reading = search["result"]["structuredContent"]["reading"]
        .as_str()
        .unwrap_or("");
    assert_eq!(reading, ljos_cli::degraded::BUSY_LINE, "{search}");
    let body = search.to_string();
    assert!(
        body.contains("Seat the kiln door only when cold."),
        "{search}"
    );
    assert!(!body.contains("pack busy, try again"), "{search}");
    assert_eq!(
        body.matches(ljos_cli::degraded::BUSY_LINE).count(),
        2,
        "the line is the reading and its text copy, and nothing else: {search}"
    );
    assert!(session.alive());
}

/// Listen on `127.0.0.1:port`. Port 0 asks the kernel for a free port.
///
/// `SO_REUSEPORT` is set before bind, so a second call can bind the same
/// port while this socket is still open. The descriptor is close-on-exec.
fn listen_loopback(port: u16) -> TcpListener {
    // SAFETY: the address lives only for bind. On success the fd belongs
    // to the TcpListener. On failure it is closed before the error returns.
    let fd = unsafe { listen_loopback_fd(port) }
        .unwrap_or_else(|err| panic!("listen 127.0.0.1:{port}: {err}"));
    #[expect(
        clippy::disallowed_methods,
        reason = "the fd is a loopback socket, not a terminal"
    )]
    unsafe {
        TcpListener::from_raw_fd(fd)
    }
}

/// Open, bind and listen. The caller owns `fd` on success.
///
/// # Safety
///
/// The returned fd is open and not owned by any other safe wrapper.
unsafe fn listen_loopback_fd(port: u16) -> std::io::Result<std::os::fd::RawFd> {
    let cloexec: libc::c_int = {
        #[cfg(any(target_os = "linux", target_os = "android"))]
        {
            libc::SOCK_CLOEXEC
        }
        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        {
            0
        }
    };
    let fd = libc::socket(libc::AF_INET, libc::SOCK_STREAM | cloexec, 0);
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    if cloexec == 0 {
        let flags = libc::fcntl(fd, libc::F_GETFD);
        if flags < 0 || libc::fcntl(fd, libc::F_SETFD, flags | libc::FD_CLOEXEC) < 0 {
            let err = std::io::Error::last_os_error();
            libc::close(fd);
            return Err(err);
        }
    }
    let one: libc::c_int = 1;
    let optlen = libc::socklen_t::try_from(std::mem::size_of::<libc::c_int>()).unwrap_or(4);
    if libc::setsockopt(
        fd,
        libc::SOL_SOCKET,
        libc::SO_REUSEADDR,
        (&one as *const libc::c_int).cast(),
        optlen,
    ) != 0
        || libc::setsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_REUSEPORT,
            (&one as *const libc::c_int).cast(),
            optlen,
        ) != 0
    {
        let err = std::io::Error::last_os_error();
        libc::close(fd);
        return Err(err);
    }
    let mut addr: libc::sockaddr_in = std::mem::zeroed();
    addr.sin_family = libc::AF_INET as libc::sa_family_t;
    addr.sin_port = libc::htons(port);
    addr.sin_addr = libc::in_addr {
        s_addr: libc::htonl(libc::INADDR_LOOPBACK),
    };
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "tvos",
        target_os = "watchos",
    ))]
    {
        addr.sin_len = u8::try_from(std::mem::size_of::<libc::sockaddr_in>()).unwrap_or(16);
    }
    let len = libc::socklen_t::try_from(std::mem::size_of::<libc::sockaddr_in>())
        .unwrap_or(libc::socklen_t::MAX);
    if libc::bind(fd, (&addr as *const libc::sockaddr_in).cast(), len) != 0
        || libc::listen(fd, 128) != 0
    {
        let err = std::io::Error::last_os_error();
        libc::close(fd);
        return Err(err);
    }
    Ok(fd)
}

fn rcvbuf(sock: &TcpListener) -> libc::c_int {
    let mut val: libc::c_int = 0;
    let mut len = libc::socklen_t::try_from(std::mem::size_of::<libc::c_int>()).unwrap_or(4);
    // SAFETY: `val` is a C int. `sock` is an open listener.
    let rc = unsafe {
        libc::getsockopt(
            sock.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_RCVBUF,
            (&mut val as *mut libc::c_int).cast(),
            &mut len,
        )
    };
    assert_eq!(rc, 0, "{}", std::io::Error::last_os_error());
    val
}

/// One `accept` error that belongs to a single queued connection.
///
/// `WouldBlock` is an empty nonblocking queue. `Interrupted` is a caught
/// signal. `ECONNABORTED` is one connection that aborted before `accept`
/// returned it. Rust maps that errno to `ErrorKind::ConnectionAborted`.
/// The listener stays open.
fn accept_is_retry(err: &std::io::Error) -> bool {
    err.kind() == std::io::ErrorKind::WouldBlock
        || err.kind() == std::io::ErrorKind::Interrupted
        || err.kind() == std::io::ErrorKind::ConnectionAborted
        || err.raw_os_error() == Some(libc::ECONNABORTED)
}

fn set_rcvbuf(sock: &TcpListener, val: libc::c_int) {
    let len = libc::socklen_t::try_from(std::mem::size_of::<libc::c_int>()).unwrap_or(4);
    // SAFETY: `val` is a C int. `sock` is an open listener.
    let rc = unsafe {
        libc::setsockopt(
            sock.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_RCVBUF,
            (&val as *const libc::c_int).cast(),
            len,
        )
    };
    assert_eq!(rc, 0, "{}", std::io::Error::last_os_error());
}

/// Accept loopback clients and answer each one until `stop` is set.
///
/// The listener is nonblocking. Each iteration reads `stop`, then waits
/// in `poll` with a timeout of 20ms. `accept` runs when `revents`
/// contains `POLLIN`. A negative `poll` continues when the error is
/// `Interrupted` and leaves on any other error. A timeout (`ready == 0`)
/// continues. A wakeup with `ready > 0` whose `revents` lacks `POLLIN`
/// leaves when `revents` contains `POLLERR`, `POLLHUP`, or `POLLNVAL`,
/// and continues otherwise. `accept` continues on `Interrupted`,
/// `WouldBlock`, or `ConnectionAborted` (`ECONNABORTED`) and leaves on
/// any other error.
fn serve_until_stop(listener: TcpListener, stop: &std::sync::atomic::AtomicBool) {
    listener
        .set_nonblocking(true)
        .expect("the listener accepts without blocking");
    let fd = listener.as_raw_fd();
    serve_accept_loop(stop, || wait_accept(&listener, fd));
}

enum AcceptWait {
    Again,
    Leave,
    Accepted(std::io::Result<(TcpStream, std::net::SocketAddr)>),
}

fn wait_accept(listener: &TcpListener, fd: RawFd) -> AcceptWait {
    let mut pfd = libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    };
    // A `connect` to this listener wakes this `poll` while the call is blocked.
    // SAFETY: `pfd` is one pollfd for this listener. The timeout is 20ms.
    let ready = unsafe { libc::poll(&mut pfd, 1, 20) };
    if ready < 0 {
        let err = std::io::Error::last_os_error();
        if err.kind() == std::io::ErrorKind::Interrupted {
            return AcceptWait::Again;
        }
        return AcceptWait::Leave;
    }
    if ready == 0 || (pfd.revents & libc::POLLIN) == 0 {
        if ready > 0 && (pfd.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL)) != 0 {
            return AcceptWait::Leave;
        }
        return AcceptWait::Again;
    }
    AcceptWait::Accepted(listener.accept())
}

/// Answers each accepted socket, and continues after a retryable error.
///
/// The loop continues whenever `accept_is_retry(&err)` is true and leaves
/// on any other error.
fn serve_accept_loop(stop: &std::sync::atomic::AtomicBool, mut next: impl FnMut() -> AcceptWait) {
    while !stop.load(std::sync::atomic::Ordering::Acquire) {
        match next() {
            AcceptWait::Again => continue,
            AcceptWait::Leave => break,
            AcceptWait::Accepted(Ok((mut stream, _))) => {
                stream
                    .set_nonblocking(false)
                    .expect("the accepted socket reads the request");
                answer_client(&mut stream);
            }
            AcceptWait::Accepted(Err(err)) if accept_is_retry(&err) => continue,
            AcceptWait::Accepted(Err(_)) => break,
        }
    }
}

fn answer_client(stream: &mut TcpStream) {
    let mut buf = [0u8; 8192];
    let n = stream.read(&mut buf).unwrap_or(0);
    let head = String::from_utf8_lossy(&buf[..n]);
    let path = head.split_whitespace().nth(1).unwrap_or("/");
    let payload = if path.starts_with("/v1/search") {
        r#"{"hits":[{"id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","text":"Seat the kiln door only when cold.","kind":"lesson","score":0.9}]}"#
    } else {
        r#"{"line":"ok","ready":true,"atoms":[]}"#
    };
    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
        payload.len()
    );
    let _ = stream.write_all(resp.as_bytes());
}

#[test]
fn an_aborted_accept_is_retried() {
    let aborted = std::io::Error::from_raw_os_error(libc::ECONNABORTED);
    assert_eq!(aborted.kind(), std::io::ErrorKind::ConnectionAborted);
    assert_eq!(aborted.raw_os_error(), Some(libc::ECONNABORTED));
    assert!(accept_is_retry(&aborted));
    assert!(accept_is_retry(&std::io::Error::from_raw_os_error(
        libc::EAGAIN
    )));
    assert!(accept_is_retry(&std::io::Error::from_raw_os_error(
        libc::EINTR
    )));
    let bad = std::io::Error::from_raw_os_error(libc::EBADF);
    assert!(!accept_is_retry(&bad), "{bad}");

    let (mut client, server, addr) = connected_search();
    drive_accepts(vec![
        AcceptWait::Accepted(Err(std::io::Error::from_raw_os_error(libc::ECONNABORTED))),
        AcceptWait::Accepted(Ok((server, addr))),
    ]);
    let body = buffered_response(&mut client);
    assert!(
        body.contains("kiln door"),
        "the connection after ECONNABORTED was not answered: {body}"
    );

    let (mut client, server, addr) = connected_search();
    drive_accepts(vec![
        AcceptWait::Accepted(Err(bad)),
        AcceptWait::Accepted(Ok((server, addr))),
    ]);
    let body = buffered_response(&mut client);
    assert!(
        body.is_empty(),
        "the connection after EBADF was answered: {body}"
    );
}

fn connected_search() -> (TcpStream, TcpStream, std::net::SocketAddr) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("loopback listener");
    let port = listener.local_addr().expect("loopback port").port();
    let mut client = TcpStream::connect(("127.0.0.1", port)).expect("loopback client");
    client.set_nodelay(true).expect("loopback nodelay");
    let (server, addr) = listener.accept().expect("loopback accept");
    client
        .write_all(b"GET /v1/search HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
        .expect("loopback request");
    (client, server, addr)
}

fn drive_accepts(steps: Vec<AcceptWait>) {
    let stop = std::sync::atomic::AtomicBool::new(false);
    let mut steps = steps.into_iter();
    serve_accept_loop(&stop, || match steps.next() {
        Some(step) => step,
        None => {
            stop.store(true, std::sync::atomic::Ordering::Release);
            AcceptWait::Again
        }
    });
}

/// Milliseconds for `poll`.
///
/// `Duration::as_millis` truncates. Adding 999_999 ns before that
/// conversion rounds a nonzero remainder up to the next millisecond.
/// An exact number of milliseconds stays on that number.
/// `i32::try_from` returns `Err` past `i32::MAX`, and
/// `unwrap_or(i32::MAX)` turns that into the cap.
fn poll_timeout_ms(left: Duration) -> i32 {
    let ms = left
        .checked_add(Duration::from_nanos(999_999))
        .unwrap_or(left)
        .as_millis();
    i32::try_from(ms).unwrap_or(i32::MAX)
}

#[test]
fn a_sub_millisecond_poll_remainder_rounds_up() {
    assert_eq!(
        (
            poll_timeout_ms(Duration::from_micros(1)),
            poll_timeout_ms(Duration::from_millis(5)),
        ),
        (1, 5)
    );
}

fn buffered_response(client: &mut TcpStream) -> String {
    client
        .set_nonblocking(true)
        .expect("the client reads without waiting");
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    // The reply carries `Connection: close`. The server stream is dropped
    // after the write. `poll` waits for the client socket, at most 2s, and
    // this loop reads until EOF.
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    loop {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            break;
        }
        let mut pfd = libc::pollfd {
            fd: client.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let ms = poll_timeout_ms(left);
        // SAFETY: `pfd` is one pollfd for this client. The timeout is the
        // time left rounded up to a whole millisecond, at most 2000.
        let ready = unsafe { libc::poll(&mut pfd, 1, ms) };
        if ready == 0 {
            break;
        }
        if ready < 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            break;
        }
        if (pfd.revents & (libc::POLLIN | libc::POLLERR | libc::POLLHUP)) == 0 {
            break;
        }
        match client.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => out.extend_from_slice(&buf[..n]),
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => continue,
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `second` is bound to `port` and is not a dup of `held`.
///
/// Darwin reports `st_ino` 0 for every TCP socket, so the inode cannot
/// tell two listeners apart. The receive buffer belongs to the socket:
/// a dup sees a change and a new socket does not.
fn assert_new_listener(held: &TcpListener, second: &TcpListener, port: u16) {
    assert_eq!(
        second.local_addr().unwrap().port(),
        port,
        "the restart left the port"
    );
    let before = rcvbuf(held);
    set_rcvbuf(held, before.saturating_add(65_536));
    let changed = rcvbuf(held);
    let other = rcvbuf(second);
    // Linux doubles the size it stores. Darwin keeps the value it was given.
    set_rcvbuf(held, before);
    if rcvbuf(held) != before {
        set_rcvbuf(held, before / 2);
    }
    assert_eq!(rcvbuf(held), before, "the socket buffer did not go back");
    assert_ne!(changed, before, "the socket buffer did not move");
    assert_ne!(other, changed, "the restart used the same socket");
}

#[test]
fn a_restarted_writer_is_reached_on_the_next_call() {
    let first = listen_loopback(0);
    let port = first.local_addr().unwrap().port();
    // Keeps the first socket open until the new listener is bound.
    let held = first.try_clone().unwrap();
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (done_tx, done_rx) = mpsc::channel();
    let first_stop = Arc::clone(&stop);
    let first_thread = std::thread::spawn(move || {
        serve_until_stop(first, &first_stop);
        let _ = done_tx.send(());
    });
    let url = format!("http://127.0.0.1:{port}");
    let mut session = Session::open(&[("PACKSET_URL", &url)]);
    let before = call(
        &mut session,
        2,
        "ljos_search",
        serde_json::json!({"query": "kiln"}),
    );
    assert!(text_of(&before).contains("kiln door"), "{before}");
    stop.store(true, std::sync::atomic::Ordering::Release);
    // Each iteration reads the stop flag, then waits in `poll` with a
    // timeout of 20ms. The listener is nonblocking, and `accept` runs
    // when `revents` contains `POLLIN`. This wait is one second. The
    // join runs after the thread has left the loop. If the wait
    // expires, the check fails.
    match done_rx.recv_timeout(Duration::from_secs(1)) {
        Err(mpsc::RecvTimeoutError::Timeout) => {
            drop(first_thread);
            panic!("the first listener accept loop did not stop within 1s");
        }
        Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => {
            first_thread
                .join()
                .expect("the first listener thread panicked");
        }
    }
    let second_listener = listen_loopback(port);
    assert_new_listener(&held, &second_listener, port);
    drop(held);
    // Sixteen tries. A try that fails to connect in 200ms is skipped.
    // The `poll` timeout is 20ms. `accept` runs when `revents` contains
    // `POLLIN`. The probe is nonblocking, so `accept` returns when the
    // queue is empty. When all 16 tries fail, the assertion fails.
    let probe = second_listener.try_clone().unwrap();
    probe
        .set_nonblocking(true)
        .expect("the probe accepts without blocking");
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let mut took = false;
    for _ in 0..16 {
        let Ok(stream) = std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(200))
        else {
            continue;
        };
        let mut pfd = libc::pollfd {
            fd: probe.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: `pfd` is one pollfd for the probe. The wait is 20ms.
        let ready = unsafe { libc::poll(&mut pfd, 1, 20) };
        if ready > 0 && (pfd.revents & libc::POLLIN) != 0 && probe.accept().is_ok() {
            drop(stream);
            took = true;
            break;
        }
        drop(stream);
    }
    assert!(took, "the new listener took no connection in 16 tries");
    let again = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let second_stop = Arc::clone(&again);
    let second = std::thread::spawn(move || serve_until_stop(second_listener, &second_stop));
    let after = call(
        &mut session,
        3,
        "ljos_search",
        serde_json::json!({"query": "kiln"}),
    );
    assert!(
        text_of(&after).contains("kiln door"),
        "the restarted writer was not reached: {after}"
    );
    assert!(session.alive());
    again.store(true, std::sync::atomic::Ordering::Release);
    let _ = std::net::TcpStream::connect(("127.0.0.1", port));
    drop(second);
}

#[test]
fn a_quiet_client_keeps_the_server_and_a_long_row_is_cut() {
    let url = hits();
    let mut quiet = Session::open(&[("PACKSET_URL", &url), ("LJOS_MCP_ORPHAN_IDLE", "1")]);
    std::thread::sleep(Duration::from_secs(3));
    assert!(quiet.alive(), "a live client lost the server");
    quiet.send(&serde_json::json!({"jsonrpc":"2.0","id":4,"method":"tools/list"}));
    let listed = quiet.next(Duration::from_secs(8));
    assert!(listed["result"]["tools"].is_array(), "{listed}");

    let huge = "word ".repeat(20_000);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let payload = serde_json::json!({
        "hits": [{"id": "c".repeat(32), "text": huge, "kind": "lesson", "score": 1.0}],
        "line": "ok", "ready": true
    })
    .to_string();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let payload = payload.clone();
            std::thread::spawn(move || {
                let mut buf = [0u8; 1024];
                let _ = stream.read(&mut buf);
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                    payload.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            });
        }
    });
    let url = format!("http://{addr}");
    let mut session = Session::open(&[("PACKSET_URL", &url)]);
    let search = call(
        &mut session,
        2,
        "ljos_search",
        serde_json::json!({"query": "word"}),
    );
    let raw = search.to_string();
    assert!(raw.contains("A row was cut"), "{raw}");
    assert!(raw.contains("ljos search"), "{raw}");
    assert!(
        raw.len() < 20_000,
        "the tool result was {} bytes",
        raw.len()
    );
    let again = call(
        &mut session,
        3,
        "ljos_search",
        serde_json::json!({"query": "word"}),
    );
    assert!(again.get("result").is_some(), "{again}");
    assert!(session.alive());
}

#[test]
fn show_over_mcp_prints_the_ticket() {
    let vissue = sibling::require("vissue").unwrap_or_else(|line| panic!("{line}"));
    let path = format!(
        "{}:{}:/usr/bin:/bin",
        vissue.parent().unwrap().display(),
        std::path::Path::new(env!("CARGO_BIN_EXE_ljos"))
            .parent()
            .unwrap()
            .display()
    );
    let home = tempfile::tempdir().unwrap();
    let root = home.path().join("tracker");
    std::fs::create_dir_all(&root).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(root.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    let long_title = "Pick a kiln damper codec that handles cold winter condensation and keeps every reading under eighty columns cleanly";
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let filed = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args([
            "file",
            long_title,
            "--top",
            "-p",
            "demo",
            "--body",
            "The door needs a codec.\n\nSecond paragraph on condensation.",
        ])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", home.path())
        .env("VISSUE_ROOT", &root)
        .env("LJOS_SEAT", "ada")
        .env("LJOS_TRACKER_GIT", "off")
        .env("PACKSET_URL", "off")
        .env("VISSUE_NO_ROUTE", "1")
        .output()
        .unwrap();
    assert!(
        filed.status.success(),
        "{}",
        String::from_utf8_lossy(&filed.stderr)
    );
    let id = String::from_utf8_lossy(&filed.stdout)
        .lines()
        .next()
        .unwrap()
        .trim()
        .to_string();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let noted = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["note", &id, "measured cold damper clearance"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", home.path())
        .env("VISSUE_ROOT", &root)
        .env("LJOS_SEAT", "ada")
        .env("LJOS_TRACKER_GIT", "off")
        .env("PACKSET_URL", "off")
        .env("VISSUE_NO_ROUTE", "1")
        .output()
        .unwrap();
    assert!(
        noted.status.success(),
        "{}",
        String::from_utf8_lossy(&noted.stderr)
    );
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let cli_out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["show", &id])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", home.path())
        .env("VISSUE_ROOT", &root)
        .env("LJOS_SEAT", "ada")
        .env("LJOS_TRACKER_GIT", "off")
        .env("PACKSET_URL", "off")
        .env("VISSUE_NO_ROUTE", "1")
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    assert!(cli_out.status.success());
    let cli_page = String::from_utf8_lossy(&cli_out.stdout).into_owned();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ljos-mcp"));
    cmd.env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", home.path())
        .env("VISSUE_ROOT", &root)
        .env("LJOS_SEAT", "ada")
        .env("LJOS_TRACKER_GIT", "off")
        .env("PACKSET_URL", "off")
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_MCP_ORPHAN_IDLE", "off")
        .current_dir(home.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    for line in [
        serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"probe","version":"0"}
        }}),
        serde_json::json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        serde_json::json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{
            "name":"ljos_show","arguments":{"issue": id, "seat": "ada"}
        }}),
    ] {
        writeln!(stdin, "{line}").unwrap();
    }
    let mut shown = None;
    let deadline = std::time::Instant::now() + Duration::from_secs(20);
    while std::time::Instant::now() < deadline {
        if let Ok(line) = rx.recv_timeout(Duration::from_secs(1)) {
            if line.contains("\"id\":2") || line.contains("\"id\": 2") {
                shown = Some(line);
                break;
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    let shown = shown.expect("ljos_show did not answer");
    assert!(!shown.contains("\"isError\":true"), "{shown}");
    let doc: serde_json::Value = serde_json::from_str(&shown).unwrap();
    let mcp_text = doc["result"]["structuredContent"]["text"]
        .as_str()
        .or_else(|| doc["result"]["content"][0]["text"].as_str())
        .unwrap_or_else(|| panic!("no text in {doc}"));
    assert_eq!(mcp_text, cli_page);
    assert!(mcp_text.contains(&id), "{mcp_text}");
    assert!(mcp_text.contains("condensation"), "{mcp_text}");
    assert!(
        mcp_text.contains("measured cold damper clearance"),
        "{mcp_text}"
    );
}

/// A value of the wrong type for a property of a tool's input schema.
fn wrong_typed(schema: &serde_json::Value) -> serde_json::Value {
    let takes_string = match &schema["type"] {
        serde_json::Value::String(kind) => kind == "string",
        serde_json::Value::Array(kinds) => kinds.iter().any(|kind| kind == "string"),
        _ => false,
    };
    if takes_string {
        serde_json::json!(1)
    } else {
        serde_json::json!("x")
    }
}

#[test]
fn every_tool_that_names_a_help_command_names_one_that_answers() {
    let mut session = Session::open(&[("LJOS_MCP_TOOLS", "all")]);
    session.send(&serde_json::json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}));
    let listed = session.next(Duration::from_secs(8));
    let tools = listed["result"]["tools"].as_array().expect("tools");
    assert!(tools.len() > 40, "{listed}");
    let mut hinted = Vec::new();
    for (index, tool) in tools.iter().enumerate() {
        let name = tool["name"].as_str().unwrap();
        let Some(properties) = tool["inputSchema"]["properties"].as_object() else {
            continue;
        };
        let Some((field, schema)) = properties.iter().find(|(field, _)| *field != "seat") else {
            continue;
        };
        let reply = call(
            &mut session,
            100 + index as u64,
            name,
            serde_json::json!({ "seat": "ada", field: wrong_typed(schema) }),
        );
        let line = first_line(&reply);
        if !line.contains("the arguments do not match the tool") {
            continue;
        }
        let command = line
            .split('`')
            .nth(1)
            .unwrap_or_else(|| panic!("{name} named no command: {line}"));
        let words: Vec<&str> = command.split_whitespace().collect();
        assert_eq!(&words[..1], &["ljos"], "{name}: {line}");
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let help = Command::new(env!("CARGO_BIN_EXE_ljos"))
            .args(&words[1..])
            .output()
            .unwrap();
        assert!(
            help.status.success(),
            "{name} says to run `{command}`, which failed: {}{}",
            String::from_utf8_lossy(&help.stdout),
            String::from_utf8_lossy(&help.stderr)
        );
        hinted.push(name.to_string());
    }
    for name in ["ljos_guard_check", "ljos_bump_plan", "ljos_mail_search"] {
        assert!(
            hinted.iter().any(|seen| seen == name),
            "{name} was not reached, so its hint went unchecked: {hinted:?}"
        );
    }
}

use std::sync::atomic::{AtomicI32, AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};

/// Listener fd after `arm_second` stores it, and `-1` at every other time.
///
/// `arm_second` stores the listener fd before the server `accept` runs.
/// `pause_second` stores `-1` before it waits on `TAKE_CV`, so `ARMED` is
/// `-1` for that whole wait. `release_second` stores `-1` again. An
/// `accept` whose fd differs leaves the value in place and calls libc.
static ARMED: AtomicI32 = AtomicI32::new(-1);
static WOULD_BLOCK: AtomicUsize = AtomicUsize::new(0);

struct TakeState {
    entered: bool,
    released: bool,
    noted: bool,
}

static TAKE: Mutex<TakeState> = Mutex::new(TakeState {
    entered: false,
    released: false,
    noted: false,
});
static TAKE_CV: Condvar = Condvar::new();

fn take_lock() -> std::sync::MutexGuard<'static, TakeState> {
    TAKE.lock().unwrap_or_else(|err| err.into_inner())
}

fn errno_slot() -> *mut i32 {
    #[cfg(any(
        target_os = "dragonfly",
        target_os = "freebsd",
        target_os = "ios",
        target_os = "macos",
        target_os = "netbsd",
        target_os = "openbsd",
        target_os = "tvos",
        target_os = "watchos",
    ))]
    unsafe {
        libc::__error()
    }
    #[cfg(not(any(
        target_os = "dragonfly",
        target_os = "freebsd",
        target_os = "ios",
        target_os = "macos",
        target_os = "netbsd",
        target_os = "openbsd",
        target_os = "tvos",
        target_os = "watchos",
    )))]
    unsafe {
        libc::__errno_location()
    }
}

fn read_errno() -> i32 {
    // SAFETY: `errno_slot` points at this thread's errno.
    unsafe { *errno_slot() }
}

fn write_errno(value: i32) {
    // SAFETY: `errno_slot` points at this thread's errno.
    unsafe { *errno_slot() = value }
}

#[cfg(any(
    target_os = "android",
    target_os = "cygwin",
    target_os = "dragonfly",
    target_os = "freebsd",
    target_os = "hurd",
    target_os = "illumos",
    target_os = "linux",
    target_os = "netbsd",
    target_os = "openbsd",
))]
type Accept4Fn = unsafe extern "C" fn(
    libc::c_int,
    *mut libc::sockaddr,
    *mut libc::socklen_t,
    libc::c_int,
) -> libc::c_int;

#[cfg(not(any(
    target_os = "android",
    target_os = "cygwin",
    target_os = "dragonfly",
    target_os = "freebsd",
    target_os = "hurd",
    target_os = "illumos",
    target_os = "linux",
    target_os = "netbsd",
    target_os = "openbsd",
)))]
type AcceptFn =
    unsafe extern "C" fn(libc::c_int, *mut libc::sockaddr, *mut libc::socklen_t) -> libc::c_int;

fn load_next(name: &std::ffi::CStr) -> *mut libc::c_void {
    // SAFETY: `name` is a C string. `RTLD_NEXT` names the next loaded image.
    let sym = unsafe { libc::dlsym(libc::RTLD_NEXT, name.as_ptr()) };
    assert!(!sym.is_null(), "dlsym `{}`", name.to_string_lossy());
    sym
}

#[cfg(any(
    target_os = "android",
    target_os = "cygwin",
    target_os = "dragonfly",
    target_os = "freebsd",
    target_os = "hurd",
    target_os = "illumos",
    target_os = "linux",
    target_os = "netbsd",
    target_os = "openbsd",
))]
fn real_accept4() -> Accept4Fn {
    static REAL: OnceLock<Accept4Fn> = OnceLock::new();
    *REAL.get_or_init(|| {
        let sym = load_next(c"accept4");
        // SAFETY: `dlsym` returned the libc `accept4` pointer, which matches
        // `Accept4Fn`.
        unsafe { std::mem::transmute(sym) }
    })
}

#[cfg(not(any(
    target_os = "android",
    target_os = "cygwin",
    target_os = "dragonfly",
    target_os = "freebsd",
    target_os = "hurd",
    target_os = "illumos",
    target_os = "linux",
    target_os = "netbsd",
    target_os = "openbsd",
)))]
fn real_accept() -> AcceptFn {
    static REAL: OnceLock<AcceptFn> = OnceLock::new();
    *REAL.get_or_init(|| {
        let sym = load_next(c"accept");
        // SAFETY: `dlsym` returned the libc `accept` pointer, which matches
        // `AcceptFn`.
        unsafe { std::mem::transmute(sym) }
    })
}

fn prepare_accept_symbol() {
    #[cfg(any(
        target_os = "android",
        target_os = "cygwin",
        target_os = "dragonfly",
        target_os = "freebsd",
        target_os = "hurd",
        target_os = "illumos",
        target_os = "linux",
        target_os = "netbsd",
        target_os = "openbsd",
    ))]
    {
        let _ = real_accept4();
    }
    #[cfg(not(any(
        target_os = "android",
        target_os = "cygwin",
        target_os = "dragonfly",
        target_os = "freebsd",
        target_os = "hurd",
        target_os = "illumos",
        target_os = "linux",
        target_os = "netbsd",
        target_os = "openbsd",
    )))]
    {
        let _ = real_accept();
        #[cfg(any(
            target_os = "ios",
            target_os = "macos",
            target_os = "tvos",
            target_os = "watchos",
        ))]
        {
            let _ = ACCEPT_INTERPOSE.replacement;
        }
    }
}

/// When `ARMED` matches `fd` under the mutex, stores `-1`, sets `entered`,
/// notifies `TAKE_CV`, and blocks in `TAKE_CV.wait`.
fn pause_second(fd: libc::c_int) -> bool {
    if ARMED.load(Ordering::Acquire) != fd {
        return false;
    }
    let mut guard = take_lock();
    if ARMED.load(Ordering::Acquire) != fd {
        return false;
    }
    ARMED.store(-1, Ordering::Release);
    guard.entered = true;
    TAKE_CV.notify_all();
    while !guard.released {
        guard = TAKE_CV.wait(guard).unwrap_or_else(|err| err.into_inner());
    }
    true
}

fn hooked_accept(fd: libc::c_int, real: impl FnOnce() -> libc::c_int) -> libc::c_int {
    let pause = pause_second(fd);
    let rc = real();
    let saved = read_errno();
    if pause {
        if rc < 0 && (saved == libc::EAGAIN || saved == libc::EWOULDBLOCK) {
            WOULD_BLOCK.fetch_add(1, Ordering::Relaxed);
        }
        let mut guard = take_lock();
        guard.noted = true;
        TAKE_CV.notify_all();
    }
    write_errno(saved);
    rc
}

/// Linux `std` reaches `TcpListener::accept` through `accept4`.
///
/// # Safety
///
/// `addr` and `len` are the pointers the caller passes to `accept4`.
/// This function forwards them to libc `accept4`.
#[cfg(any(
    target_os = "android",
    target_os = "cygwin",
    target_os = "dragonfly",
    target_os = "freebsd",
    target_os = "hurd",
    target_os = "illumos",
    target_os = "linux",
    target_os = "netbsd",
    target_os = "openbsd",
))]
#[no_mangle]
pub unsafe extern "C" fn accept4(
    fd: libc::c_int,
    addr: *mut libc::sockaddr,
    len: *mut libc::socklen_t,
    flags: libc::c_int,
) -> libc::c_int {
    hooked_accept(fd, || unsafe { real_accept4()(fd, addr, len, flags) })
}

/// macOS `std` reaches `TcpListener::accept` through `accept`.
///
/// # Safety
///
/// `addr` and `len` are the pointers the caller passes to `accept`.
/// This function forwards them to libc `accept`.
#[cfg(not(any(
    target_os = "android",
    target_os = "cygwin",
    target_os = "dragonfly",
    target_os = "freebsd",
    target_os = "hurd",
    target_os = "illumos",
    target_os = "linux",
    target_os = "netbsd",
    target_os = "openbsd",
)))]
#[no_mangle]
pub unsafe extern "C" fn accept(
    fd: libc::c_int,
    addr: *mut libc::sockaddr,
    len: *mut libc::socklen_t,
) -> libc::c_int {
    hooked_accept(fd, || unsafe { real_accept()(fd, addr, len) })
}

#[cfg(any(
    target_os = "ios",
    target_os = "macos",
    target_os = "tvos",
    target_os = "watchos",
))]
#[repr(C)]
struct AcceptInterpose {
    replacement: *const (),
    original: *const (),
}

// SAFETY: both fields are function addresses. The static is never mutated.
#[cfg(any(
    target_os = "ios",
    target_os = "macos",
    target_os = "tvos",
    target_os = "watchos",
))]
unsafe impl Sync for AcceptInterpose {}

/// `RuntimeState::buildInterposingTables` reads `__DATA,__interpose` from dylibs.
/// This test binary is `MH_EXECUTE`, so this tuple stays in the executable.
/// `InterposeTupleSpecific` keeps an interposing dylib's own binds on the
/// call-through symbol. Rust 1.89 `std` calls `libc::accept` in this executable.
/// The static linker binds that call to `accept`. The server `accept` waits
/// there while the `try_clone` acceptor takes the queued socket, and libc
/// `accept` returns `EAGAIN`.
#[cfg(any(
    target_os = "ios",
    target_os = "macos",
    target_os = "tvos",
    target_os = "watchos",
))]
#[used]
#[link_section = "__DATA,__interpose,interposing"]
static ACCEPT_INTERPOSE: AcceptInterpose = AcceptInterpose {
    replacement: accept as *const (),
    original: libc::accept as *const (),
};

fn arm_second(fd: libc::c_int) {
    let mut guard = take_lock();
    guard.entered = false;
    guard.released = false;
    guard.noted = false;
    WOULD_BLOCK.store(0, Ordering::Relaxed);
    ARMED.store(fd, Ordering::Release);
}

/// Sets `released`, stores `-1` in `ARMED`, and notifies `TAKE_CV`.
fn release_second() {
    let mut guard = take_lock();
    guard.released = true;
    ARMED.store(-1, Ordering::Release);
    TAKE_CV.notify_all();
}

/// Returns with the mutex released. `false` means `pred` was false under
/// the mutex.
fn wait_take(mut pred: impl FnMut(&TakeState) -> bool) -> bool {
    let mut guard = take_lock();
    let start = std::time::Instant::now();
    loop {
        if pred(&guard) {
            return true;
        }
        let left = Duration::from_secs(1).saturating_sub(start.elapsed());
        if left.is_zero() {
            return false;
        }
        let (next, status) = TAKE_CV
            .wait_timeout(guard, left)
            .unwrap_or_else(|err| err.into_inner());
        guard = next;
        if status.timed_out() && !pred(&guard) {
            return false;
        }
    }
}

/// `drop` calls `release_second`.
struct ReleaseSecond;

impl Drop for ReleaseSecond {
    fn drop(&mut self) {
        release_second();
    }
}

fn response_within(client: &mut TcpStream, bound: Duration) -> String {
    client
        .set_nonblocking(true)
        .expect("the client reads without waiting");
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    let deadline = std::time::Instant::now() + bound;
    while std::time::Instant::now() < deadline {
        let mut pfd = libc::pollfd {
            fd: client.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: `pfd` is one pollfd for this client. The timeout is 20ms.
        let ready = unsafe { libc::poll(&mut pfd, 1, 20) };
        if ready > 0 && (pfd.revents & libc::POLLIN) != 0 {
            match client.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => out.extend_from_slice(&buf[..n]),
                Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => continue,
                Err(_) => break,
            }
        }
        if String::from_utf8_lossy(&out).contains("kiln door") {
            break;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `serve_until_stop` answers a client after `accept` returns `WouldBlock`.
///
/// The listener is a real loopback socket. `poll` waits 20ms, so an idle
/// queue makes that call return 0 and the loop continues. The test sleeps
/// 50ms before `arm_second` so that idle `poll` can return. How many
/// timeouts finish depends on scheduling, and an idle machine finishes
/// two. One connection is then queued. `poll` reports `POLLIN`, and the
/// accept thread's `pause_second` blocks in `TAKE_CV.wait` while a second
/// `accept` on a `try_clone` takes that socket. The server `accept` then
/// returns `EAGAIN` or `EWOULDBLOCK`. Rust reports that as
/// `ErrorKind::WouldBlock`, and the loop continues. The next client reads
/// a body that contains `kiln door`. `stop` is set, and the thread is
/// joined within one second.
#[test]
fn serve_until_stop_answers_after_wouldblock() {
    /// `drop` stores `stop` and calls `connect`. It calls `join` when
    /// `take()` returns the handle.
    struct StopJoin {
        stop: Arc<std::sync::atomic::AtomicBool>,
        port: u16,
        server: Option<std::thread::JoinHandle<()>>,
    }

    impl Drop for StopJoin {
        fn drop(&mut self) {
            self.stop.store(true, std::sync::atomic::Ordering::Release);
            // `connect` wakes `poll` when the accept thread is blocked in
            // `poll` inside `wait_accept`. On the passing path and on the
            // `join().expect` unwind, that thread has finished, and
            // `connect` lands on the socket `drainer` keeps open with
            // `try_clone`.
            let _ = TcpStream::connect(("127.0.0.1", self.port));
            if let Some(server) = self.server.take() {
                let _ = server.join();
            }
        }
    }

    prepare_accept_symbol();
    let listener = listen_loopback(0);
    let port = listener.local_addr().expect("loopback port").port();
    let fd = listener.as_raw_fd();
    let drainer = listener
        .try_clone()
        .expect("a second acceptor on the listener");
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (done_tx, done_rx) = mpsc::channel();
    let server_stop = Arc::clone(&stop);
    let server = std::thread::spawn(move || {
        serve_until_stop(listener, &server_stop);
        let _ = done_tx.send(());
    });
    let mut stop_join = StopJoin {
        stop: Arc::clone(&stop),
        port,
        server: Some(server),
    };
    // Sleep while the listener is idle so `poll` can time out before
    // `arm_second`. The timeout is 20ms. How many timeouts finish depends
    // on scheduling, and an idle machine finishes two.
    std::thread::sleep(Duration::from_millis(50));
    // A paused `accept` has `pause_second` blocked in `TAKE_CV.wait`,
    // reached from `listener.accept()` after `poll` returned. `_release`
    // is declared after `stop_join`, so `_release` drops before
    // `stop_join`. `release_second` notifies `TAKE_CV` before
    // `StopJoin::drop` calls `connect`.
    let _release = ReleaseSecond;
    arm_second(fd);
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let queued = TcpStream::connect_timeout(&addr, Duration::from_millis(50))
        .expect("the queued client reaches the listener");
    // `wait_take` can return `false` and release the mutex before this
    // `assert!` panics. `pause_second` can store `entered` in that gap.
    // This `assert!` can fail when `wait_take` returns `false` with
    // `entered` still false.
    assert!(
        wait_take(|state| state.entered),
        "the server `accept` did not start after `poll` reported `POLLIN`"
    );
    drainer
        .set_nonblocking(true)
        .expect("the second acceptor takes a socket without blocking");
    match drainer.accept() {
        Ok(conn) => drop(conn),
        Err(err) => panic!("the second `accept` did not take the queued socket: {err}"),
    }
    drop(queued);
    release_second();
    assert!(
        wait_take(|state| state.noted),
        "the server `accept` did not return"
    );
    assert_eq!(
        WOULD_BLOCK.load(Ordering::Relaxed),
        1,
        "the server `accept` did not return `EAGAIN`"
    );
    let mut client = TcpStream::connect_timeout(&addr, Duration::from_millis(50))
        .expect("the client reaches the listener");
    client
        .write_all(b"GET /v1/search HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
        .expect("the client sends the search");
    let body = response_within(&mut client, Duration::from_secs(1));
    assert!(
        body.contains("kiln door"),
        "the listener answered after `accept` returned `WouldBlock`: {body}"
    );
    stop.store(true, std::sync::atomic::Ordering::Release);
    let _ = TcpStream::connect(("127.0.0.1", port));
    match done_rx.recv_timeout(Duration::from_secs(1)) {
        Err(mpsc::RecvTimeoutError::Timeout) => {
            // Dropping the `JoinHandle` detaches the thread. `join` waits
            // until the thread finishes.
            if let Some(server) = stop_join.server.take() {
                drop(server);
            }
            panic!("the accept loop did not stop within 1s");
        }
        Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => {
            stop_join
                .server
                .take()
                .unwrap()
                .join()
                .expect("the accept loop panicked");
        }
    }
}
