//! One MCP call's pack stall stays on that call.
//!
//! `BUSY_IN_REPLY`: `ljos_sitting` with a silent pack returns
//! [`ljos_cli::degraded::BUSY_LINE`] in the tool reply.
//! `SAID_PER_CALL`: the next sitting on the same server returns it too.
//! `OVERLAP_FLAGS`: while that sitting's `QuietPack` is still alive, a
//! concurrent `ljos_digest` reads an answering pack and its reply has the
//! memory row and no busy line.
//! `ljos_search` waits behind `ljos_sitting` in the call queue, so the
//! overlapping call is `ljos_digest`, which is free and reads the pack.

ljos_test_boot::harness!();

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ljos_cli::degraded::BUSY_LINE;

const MEMORY: &str = "overlap-kept-memory";

struct Seat {
    root: tempfile::TempDir,
    issue: String,
    log: PathBuf,
}

impl Seat {
    fn open(recall_holds: bool) -> Self {
        let root = tempfile::tempdir().unwrap();
        let log = root.path().join("calls.log");
        let home = root.path().join("home");
        std::fs::create_dir_all(home.join(".cursor")).unwrap();
        std::fs::create_dir_all(root.path().join("run")).unwrap();
        let tracker = root.path().join("tracker");
        std::fs::create_dir_all(tracker.join("Software")).unwrap();
        let recall = if recall_holds {
            format!(
                "printf '%s\\n' recall-held >> '{}'\nsleep 30\necho noted\n",
                log.display()
            )
        } else {
            "echo noted\n".to_string()
        };
        script(
            root.path(),
            "vissue",
            &format!(
                "#!/bin/sh\nprintf '%s\\n' \"vissue $*\" >> '{log}'\ncase \"$1\" in\n  show) printf '%s\\n' '{{\"id\":\"probe-sit\",\"title\":\"stallpack probe\",\"state\":\"TODO\"}}' ;;\n  recall) {recall} ;;\n  identity) printf '%s\\n' 'vissue test' 'root={tracker}' 'prefix=Software' ;;\nesac\nexit 0\n",
                log = log.display(),
                tracker = tracker.display(),
                recall = recall,
            ),
        );
        script(
            root.path(),
            "claimdag",
            &format!(
                "#!/bin/sh\nprintf '%s\\n' \"claimdag $*\" >> '{}'\ncase \"$1\" in\n  get) echo 'not found' >&2; exit 1 ;;\nesac\necho '[]'\nexit 0\n",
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
        vissue_core::ops::create(&layout, "probe", "stallpack probe", Default::default()).unwrap();
        let doc = vissue_core::IssueDoc::parse_file("probe", &layout.project_issues_path("probe"))
            .unwrap();
        let issue = doc.headings[0].id.clone();
        Self { root, issue, log }
    }

    fn calls(&self) -> String {
        std::fs::read_to_string(&self.log).unwrap_or_default()
    }
}

fn script(dir: &Path, name: &str, body: &str) {
    ljos_cli::install_executable(&dir.join(name), body).unwrap();
}

/// `/v1/search` accepts and then stays silent. Every other path answers.
/// `atoms` counts `GET /v1/atoms`.
fn pack(atoms: Arc<AtomicUsize>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut sock) = stream else { break };
            let atoms = Arc::clone(&atoms);
            std::thread::spawn(move || {
                let _ = sock.set_read_timeout(Some(Duration::from_secs(2)));
                let mut buf = Vec::new();
                let mut tmp = [0u8; 2048];
                loop {
                    match sock.read(&mut tmp) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            buf.extend_from_slice(&tmp[..n]);
                            if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                                break;
                            }
                        }
                    }
                }
                let req = String::from_utf8_lossy(&buf);
                let line = req.lines().next().unwrap_or("");
                if line.contains("/v1/search") {
                    let _ = sock.set_read_timeout(Some(Duration::from_secs(15)));
                    let mut tmp = [0u8; 256];
                    loop {
                        match sock.read(&mut tmp) {
                            Ok(0) | Err(_) => break,
                            Ok(_) => {}
                        }
                    }
                    return;
                }
                if line.contains("/v1/atoms") {
                    atoms.fetch_add(1, Ordering::SeqCst);
                }
                let body = if line.contains("/v1/atoms") {
                    format!(
                        r#"{{"atoms":[{{"id":"overlapmem1","kind":"lesson","text":"{MEMORY}","ts":"2026-12-08T12:00:00Z","source":{{"at":"2026-12-08T12:00:00Z","seat":"ada"}}}}]}}"#
                    )
                } else if line.contains("/v1/activate") {
                    r#"{"island":[],"fired":0}"#.to_string()
                } else {
                    r#"{"embedder":{"available":true,"answering":true}}"#.to_string()
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = sock.write_all(resp.as_bytes());
            });
        }
    });
    format!("http://{addr}")
}

struct Session {
    child: std::process::Child,
    stdin: std::process::ChildStdin,
    lines: Receiver<String>,
    stderr: Arc<std::sync::Mutex<String>>,
}

impl Session {
    fn open(seat: &Seat, url: &str) -> Self {
        let home = seat.root.path().join("home");
        let path = format!("{}:/usr/bin:/bin", seat.root.path().display());
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut child = Command::new(env!("CARGO_BIN_EXE_ljos-mcp"))
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("PATH", path)
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_STATE_HOME", home.join(".state"))
            .env("XDG_RUNTIME_DIR", seat.root.path().join("run"))
            .env("VISSUE_ROOT", seat.root.path().join("tracker"))
            .env("VISSUE_NO_ROUTE", "1")
            .env("LJOS_SEAT", "ada")
            .env("LJOS_MCP_TOOLS", "all")
            .env("LJOS_TRACKER_GIT", "off")
            .env("LJOS_HOOKD", "off")
            .env("LJOS_MCP_ORPHAN_IDLE", "off")
            .env("LJOS_SEARCH_WAIT", "0")
            .env("LJOS_SEARCH_WARMUP_WAIT", "0")
            .env("PACKSET_AUTH", "off")
            .env("PACKSET_WORKSPACE", "ada")
            .env("PACKSET_URL", url)
            .current_dir(seat.root.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let stderr = child.stderr.take().unwrap();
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
        let err_text = Arc::new(std::sync::Mutex::new(String::new()));
        let err_slot = Arc::clone(&err_text);
        std::thread::spawn(move || {
            let mut stderr = stderr;
            let mut buf = [0u8; 1024];
            loop {
                match stderr.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => err_slot
                        .lock()
                        .unwrap()
                        .push_str(&String::from_utf8_lossy(&buf[..n])),
                }
            }
        });
        let mut session = Self {
            child,
            stdin,
            lines,
            stderr: err_text,
        };
        session.send(&serde_json::json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": "2025-06-18", "capabilities": {},
                "clientInfo": {"name": "probe", "version": "0"}}
        }));
        session.send(&serde_json::json!({
            "jsonrpc": "2.0", "method": "notifications/initialized"
        }));
        let init = session.next(Duration::from_secs(20));
        assert_eq!(
            init["result"]["serverInfo"]["name"],
            "ljos",
            "{init}\n{}",
            session.err()
        );
        session
    }

    fn send(&mut self, value: &serde_json::Value) {
        writeln!(self.stdin, "{value}").unwrap();
        let _ = self.stdin.flush();
    }

    fn next(&self, timeout: Duration) -> serde_json::Value {
        let line = self.lines.recv_timeout(timeout).unwrap_or_else(|err| {
            panic!("no line ({err})\n{}", self.err());
        });
        serde_json::from_str(&line).unwrap_or_else(|err| panic!("{err}: {line}\n{}", self.err()))
    }

    fn err(&self) -> String {
        self.stderr.lock().unwrap().clone()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn sitting_call(id: i64, issue: &str) -> serde_json::Value {
    serde_json::json!({
        "jsonrpc": "2.0", "id": id, "method": "tools/call",
        "params": {"name": "ljos_sitting", "arguments": {"issue": issue, "seat": "ada"}}
    })
}

fn page(message: &serde_json::Value) -> serde_json::Value {
    let structured = message["result"]["structuredContent"].clone();
    if structured.is_object() {
        return structured;
    }
    let text = message["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or("");
    serde_json::from_str(text).unwrap_or_else(|_| serde_json::json!({"text": text}))
}

fn assert_ok(message: &serde_json::Value, stderr: &str) {
    assert!(
        message.get("error").is_none() && message["result"]["isError"] != true,
        "{message}\n{stderr}"
    );
}

/// `BUSY_IN_REPLY`.
#[test]
fn busy_in_reply_a_silent_pack_puts_the_busy_line_in_the_sitting_reply() {
    let seat = Seat::open(false);
    let url = pack(Arc::new(AtomicUsize::new(0)));
    let mut session = Session::open(&seat, &url);
    session.send(&sitting_call(2, &seat.issue));
    let answer = session.next(Duration::from_secs(25));
    let stderr = session.err();
    assert_ok(&answer, &stderr);
    let said = page(&answer);
    let aside = said["aside"].as_str().unwrap_or("");
    let text = said["text"].as_str().unwrap_or("");
    assert_eq!(
        aside,
        ljos_cli::degraded::State::Busy.line(),
        "the reply left the busy line off aside:\n{said}\n{stderr}\n{}",
        seat.calls()
    );
    assert!(
        !text.contains(BUSY_LINE),
        "the sitting text repeated the busy line:\n{text}"
    );
}

/// `SAID_PER_CALL`.
#[test]
fn said_per_call_two_sequential_silent_sittings_each_carry_the_busy_line() {
    let seat = Seat::open(false);
    let url = pack(Arc::new(AtomicUsize::new(0)));
    let mut session = Session::open(&seat, &url);
    let mut lines = Vec::new();
    for id in [2, 3] {
        session.send(&sitting_call(id, &seat.issue));
        let answer = session.next(Duration::from_secs(25));
        let stderr = session.err();
        assert_ok(&answer, &stderr);
        let said = page(&answer);
        let aside = said["aside"].as_str().unwrap_or("").to_string();
        assert_eq!(
            aside,
            ljos_cli::degraded::State::Busy.line(),
            "sitting {id} left the busy line off aside:\n{said}\n{stderr}"
        );
        lines.push(aside);
    }
    assert!(lines.iter().all(|line| line.contains(BUSY_LINE)));
}

/// `OVERLAP_FLAGS`.
///
/// Call A is `ljos_sitting` against a search that never answers. Its
/// `vissue recall` sleeps inside the sitting's `QuietPack`. Call B is
/// `ljos_digest`, started once that recall is in the log, against the
/// atom path that answers.
/// With tool time left the sitting stays a success after a recall past `SITTING_TRACKER_RECALL`.
/// The busy line is the `aside`.
/// B is the overlap check.
#[test]
fn overlap_flags_a_second_call_keeps_its_memory_while_the_first_guard_is_alive() {
    let seat = Seat::open(true);
    let atoms = Arc::new(AtomicUsize::new(0));
    let url = pack(Arc::clone(&atoms));
    let mut session = Session::open(&seat, &url);
    session.send(&sitting_call(2, &seat.issue));
    let started = Instant::now();
    loop {
        if seat.calls().contains("recall-held") {
            break;
        }
        if started.elapsed() > Duration::from_secs(20) {
            panic!(
                "the sitting never reached recall\n{}\n{}",
                seat.calls(),
                session.err()
            );
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    session.send(&serde_json::json!({
        "jsonrpc": "2.0", "id": 3, "method": "tools/call",
        "params": {"name": "ljos_digest", "arguments": {"seat": "ada"}}
    }));
    let mut sitting = None;
    let mut digest = None;
    let wait = Instant::now();
    while sitting.is_none() || digest.is_none() {
        if wait.elapsed() > Duration::from_secs(30) {
            panic!(
                "missing reply sitting={sitting:?} digest={digest:?}\n{}\n{}",
                seat.calls(),
                session.err()
            );
        }
        let message = session.next(Duration::from_secs(30));
        match message["id"].as_i64() {
            Some(2) => sitting = Some(message),
            Some(3) => digest = Some(message),
            _ => {}
        }
    }
    let stderr = session.err();
    let sitting = sitting.expect("sitting");
    let digest = digest.expect("digest");
    assert_ok(&digest, &stderr);
    let _ = sitting;
    let dig = page(&digest);
    let text = dig["text"].as_str().unwrap_or("");
    let aside = dig["aside"].as_str().unwrap_or("");
    assert!(
        text.contains(MEMORY),
        "the overlapping digest lost the memory row (atoms {}):\n{dig}\n{stderr}\n{}",
        atoms.load(Ordering::SeqCst),
        seat.calls()
    );
    assert!(
        !text.contains(BUSY_LINE) && !aside.contains(BUSY_LINE),
        "the overlapping digest carried the busy line:\n{dig}"
    );
}
