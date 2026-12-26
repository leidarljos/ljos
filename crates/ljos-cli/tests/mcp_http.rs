//! `ljos-mcp --listen` serves one tracker copy over Streamable HTTP.
//!
//! A request without `Authorization: Bearer` is 401. A token file that is
//! not mode 0600 refuses to start. One `ljos_note` commits on the copy,
//! `SIGTERM` exits 0, and `git fetch` plus `git merge` fold that note into
//! the main tracker.
//!
//! The windows of a machine share one server too. Streams and connections
//! they leave open keep nobody else waiting, and an install or a service
//! manager can hand the server its socket.

ljos_test_boot::harness!();

use std::io::{BufRead, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

const NOTE: &str = "the panel kept the hyphen";
const HELD: &str = "the panel left the latch";

struct Board {
    _dir: tempfile::TempDir,
    main: PathBuf,
    copy: PathBuf,
    cwd: PathBuf,
    home: PathBuf,
    path: String,
    gitconfig: PathBuf,
    token: PathBuf,
}

impl Board {
    fn new(token_mode: u32) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("main");
        let copy = dir.path().join("copy");
        let cwd = dir.path().join("cwd");
        let home = dir.path().join("home");
        let bin = dir.path().join("bin");
        std::fs::create_dir_all(main.join("Software/probe")).unwrap();
        std::fs::create_dir_all(&cwd).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        ljos_cli::install_executable(
            &bin.join("vissue"),
            "#!/bin/sh\nif [ \"$1\" = note ]; then printf '%s\\n' \"$3\" >> \"$VISSUE_ROOT/Software/probe/issues.org\"; fi\nexit 0\n",
        )
        .unwrap();
        ljos_cli::install_executable(&bin.join("claimdag"), "#!/bin/sh\nexit 1\n").unwrap();
        ljos_cli::install_executable(&bin.join("deedar"), "#!/bin/sh\nexit 0\n").unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "links a path that is not a git hook"
        )]
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_ljos"), bin.join("ljos")).unwrap();
        let gitconfig = dir.path().join("gitconfig");
        ljos_cli::write_file(
            &gitconfig,
            "[core]\n\thooksPath = /dev/null\n[commit]\n\tgpgsign = false\n[user]\n\tname = Ada Example\n\temail = ada@example.invalid\n",
        )
        .unwrap();
        let token = dir.path().join("token");
        ljos_cli::write_file(&token, "panel-token\n").unwrap();
        ljos_cli::change_mode(&token, token_mode).unwrap();
        let board = Self {
            main,
            copy,
            cwd,
            home,
            path: format!("{}:/usr/bin:/bin", bin.display()),
            gitconfig,
            token,
            _dir: dir,
        };
        board.git(&board.main, &["init", "-q", "-b", "main"]);
        let issues = board.main.join("Software/probe/issues.org");
        ljos_cli::write_file(
            &issues,
            "* TODO [#C] Probe\n:PROPERTIES:\n:ID:         probe-a1b2\n:END:\n",
        )
        .unwrap();
        board.git(&board.main, &["add", "."]);
        board.git(
            &board.main,
            &[
                "-c",
                "user.name=Ada Example",
                "-c",
                "user.email=ada@example.invalid",
                "commit",
                "-q",
                "-m",
                "seed",
            ],
        );
        let main = board.main.to_str().unwrap().to_string();
        let copy = board.copy.to_str().unwrap().to_string();
        board.git_here(&["clone", "--no-hardlinks", &main, &copy]);
        board
    }

    fn git_here(&self, args: &[&str]) {
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let out = Command::new("git")
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .args(args)
            .env("GIT_CONFIG_GLOBAL", &self.gitconfig)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_AUTHOR_NAME", "Ada Example")
            .env("GIT_AUTHOR_EMAIL", "ada@example.invalid")
            .env("GIT_COMMITTER_NAME", "Ada Example")
            .env("GIT_COMMITTER_EMAIL", "ada@example.invalid")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn git(&self, root: &Path, args: &[&str]) -> String {
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let out = Command::new("git")
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .arg("-C")
            .arg(root)
            .args(args)
            .env("GIT_CONFIG_GLOBAL", &self.gitconfig)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_AUTHOR_NAME", "Ada Example")
            .env("GIT_AUTHOR_EMAIL", "ada@example.invalid")
            .env("GIT_COMMITTER_NAME", "Ada Example")
            .env("GIT_COMMITTER_EMAIL", "ada@example.invalid")
            .output()
            .unwrap();
        let text = format!(
            "stdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            out.status.success(),
            "git {args:?} in {}:\n{text}",
            root.display()
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn spawn(&self, args: &[&str]) -> Child {
        self.command(Path::new(env!("CARGO_BIN_EXE_ljos-mcp")))
            .args(args)
            .spawn()
            .unwrap()
    }

    /// `program` with this board's homes and tools and nothing else of the
    /// machine the test runs on.
    fn command(&self, program: &Path) -> Command {
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut command = Command::new(program);
        command
            .current_dir(&self.cwd)
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("PATH", &self.path)
            .env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", self.home.join(".config"))
            .env("XDG_STATE_HOME", self.home.join(".state"))
            .env("XDG_RUNTIME_DIR", self.home.join("run"))
            .env("GIT_CONFIG_GLOBAL", &self.gitconfig)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_AUTHOR_NAME", "Ada Example")
            .env("GIT_AUTHOR_EMAIL", "ada@example.invalid")
            .env("GIT_COMMITTER_NAME", "Ada Example")
            .env("GIT_COMMITTER_EMAIL", "ada@example.invalid")
            .env("VISSUE_NO_ROUTE", "1")
            .env("LJOS_TRACKER_GIT", "commit")
            .env("LJOS_TRACKER_BATCH_SECS", "600")
            .env("PACKSET_URL", "off")
            .env("LJOS_HOOKD", "off")
            .env("LJOS_SYNC_HOST", "runner")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        command
    }

    /// The arguments that serve this board's copy at `addr`.
    fn listen_at(&self, addr: &str) -> [String; 8] {
        [
            "--listen",
            addr,
            "--token-file",
            &self.token.to_string_lossy(),
            "--tracker",
            &self.copy.to_string_lossy(),
            "--seat",
            "panel",
        ]
        .map(str::to_string)
    }
}

/// One client's session.
struct Session {
    id: String,
    version: String,
}

impl Session {
    fn open(addr: &str) -> Self {
        let (status, headers, value) = call(
            addr,
            Some("panel-token"),
            &[],
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {
                    "protocolVersion": "2025-11-25",
                    "capabilities": {},
                    "clientInfo": {"name": "probe", "version": "0"}
                }
            }),
        );
        assert_eq!(status, 200, "{value}");
        let session = Self {
            id: header(&headers, "mcp-session-id").unwrap().to_string(),
            version: value["result"]["protocolVersion"]
                .as_str()
                .unwrap()
                .to_string(),
        };
        let (status, _, value) = call(
            addr,
            Some("panel-token"),
            &session.headers(),
            serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        );
        assert!((200..300).contains(&status), "{status} {value}");
        session
    }

    fn headers(&self) -> [(&str, &str); 2] {
        [
            ("mcp-session-id", &self.id),
            ("MCP-Protocol-Version", &self.version),
        ]
    }

    /// Open the stream a client reads the server's own messages from. The
    /// server never ends it.
    fn stream(&self, addr: &str) -> TcpStream {
        let mut stream = TcpStream::connect(addr).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(20)))
            .unwrap();
        let mut head = format!(
            "GET /mcp HTTP/1.1\r\nHost: {addr}\r\nAccept: text/event-stream\r\nAuthorization: Bearer panel-token\r\n"
        );
        for (name, value) in self.headers() {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str("\r\n");
        stream.write_all(head.as_bytes()).unwrap();
        let mut answer = Vec::new();
        let mut byte = [0u8; 1];
        while !answer.ends_with(b"\r\n\r\n") {
            assert_eq!(stream.read(&mut byte).unwrap(), 1, "the stream ended");
            answer.push(byte[0]);
        }
        assert!(
            answer.starts_with(b"HTTP/1.1 200 "),
            "{}",
            String::from_utf8_lossy(&answer)
        );
        stream
    }
}

fn stderr_lines(child: &mut Child) -> Receiver<String> {
    let stderr = child.stderr.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::BufReader::new(stderr).lines() {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    rx
}

fn wait_listening(child: &mut Child, rx: &Receiver<String>) -> String {
    let start = Instant::now();
    let mut lines = Vec::new();
    loop {
        if start.elapsed() > Duration::from_secs(20) {
            let _ = child.kill();
            panic!("no listening line: {lines:?}");
        }
        if let Some(status) = child.try_wait().unwrap() {
            while let Ok(line) = rx.try_recv() {
                lines.push(line);
            }
            panic!("ljos-mcp exited {status}: {lines:?}");
        }
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(line) => {
                if let Some(addr) = line.strip_prefix("ljos-mcp listening on ") {
                    return addr.trim().to_string();
                }
                lines.push(line);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                let status = child.wait().unwrap();
                panic!("stderr closed, exit {status}: {lines:?}");
            }
        }
    }
}

fn http(
    addr: &str,
    token: Option<&str>,
    extra: &[(&str, &str)],
    body: &str,
) -> (u16, Vec<(String, String)>, Vec<u8>) {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    let mut head = format!(
        "POST /mcp HTTP/1.1\r\nHost: {addr}\r\nAccept: application/json, text/event-stream\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    if let Some(token) = token {
        head.push_str(&format!("Authorization: Bearer {token}\r\n"));
    }
    for (name, value) in extra {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    head.push_str(body);
    stream.write_all(head.as_bytes()).unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).unwrap();
    parse_http(&raw)
}

fn parse_http(raw: &[u8]) -> (u16, Vec<(String, String)>, Vec<u8>) {
    let split = raw
        .windows(4)
        .position(|mark| mark == b"\r\n\r\n")
        .unwrap_or_else(|| panic!("no header end: {}", String::from_utf8_lossy(raw)));
    let head = String::from_utf8_lossy(&raw[..split]).into_owned();
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap_or("");
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse().ok())
        .unwrap_or_else(|| panic!("status line {status_line}"));
    let mut headers = Vec::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
        }
    }
    let body = &raw[split + 4..];
    let chunked = headers.iter().any(|(name, value)| {
        name == "transfer-encoding" && value.to_ascii_lowercase().contains("chunked")
    });
    let body = if chunked {
        decode_chunks(body)
    } else {
        body.to_vec()
    };
    (status, headers, body)
}

fn decode_chunks(mut body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let line_end = body
            .windows(2)
            .position(|mark| mark == b"\r\n")
            .unwrap_or_else(|| panic!("chunk size: {}", String::from_utf8_lossy(body)));
        let line = std::str::from_utf8(&body[..line_end]).unwrap();
        let size = usize::from_str_radix(line.split(';').next().unwrap_or(line).trim(), 16)
            .unwrap_or_else(|err| panic!("chunk size {line}: {err}"));
        body = &body[line_end + 2..];
        if size == 0 {
            break;
        }
        assert!(body.len() >= size + 2, "short chunk");
        out.extend_from_slice(&body[..size]);
        body = &body[size + 2..];
    }
    out
}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

fn rpc(body: &[u8]) -> serde_json::Value {
    let text = String::from_utf8_lossy(body);
    let trimmed = text.trim();
    if trimmed.starts_with('{') {
        return serde_json::from_str(trimmed).unwrap_or_else(|err| panic!("json: {err}\n{text}"));
    }
    let mut found = None;
    for line in text.lines() {
        let Some(data) = line.strip_prefix("data:") else {
            continue;
        };
        let data = data.trim();
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(data) {
            if value.get("jsonrpc").is_some() {
                found = Some(value);
            }
        }
    }
    found.unwrap_or_else(|| panic!("no JSON-RPC in\n{text}"))
}

fn call(
    addr: &str,
    token: Option<&str>,
    extra: &[(&str, &str)],
    body: serde_json::Value,
) -> (u16, Vec<(String, String)>, serde_json::Value) {
    let text = body.to_string();
    let (status, headers, raw) = http(addr, token, extra, &text);
    if !(200..300).contains(&status) && status != 202 {
        return (
            status,
            headers,
            serde_json::Value::String(String::from_utf8_lossy(&raw).into_owned()),
        );
    }
    if raw.is_empty() {
        return (status, headers, serde_json::Value::Null);
    }
    (status, headers, rpc(&raw))
}

fn stop(child: &mut Child) {
    let pid = i32::try_from(child.id()).unwrap();
    // SAFETY: `pid` is the child this test spawned, and `SIGTERM` is the stop the listener handles.
    let rc = unsafe { libc::kill(pid, libc::SIGTERM) };
    assert_eq!(rc, 0, "SIGTERM");
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(status.success(), "exit {status}");
            return;
        }
        if start.elapsed() > Duration::from_secs(20) {
            let _ = child.kill();
            panic!("ljos-mcp was still running after SIGTERM");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_note_on_the_copy_merges_back_after_sigterm() {
    let board = Board::new(0o600);
    let mut child = board.spawn(&[
        "--listen",
        "127.0.0.1:0",
        "--token-file",
        &board.token.to_string_lossy(),
        "--tracker",
        &board.copy.to_string_lossy(),
        "--seat",
        "panel",
    ]);
    let lines = stderr_lines(&mut child);
    let addr = wait_listening(&mut child, &lines);
    assert!(addr.starts_with("127.0.0.1:"), "{addr}");

    let (status, headers, body) = http(
        &addr,
        None,
        &[],
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\"}",
    );
    assert_eq!(status, 401, "{}", String::from_utf8_lossy(&body));
    assert!(
        header(&headers, "www-authenticate")
            .unwrap_or("")
            .contains("Bearer"),
        "{headers:?}"
    );
    assert!(!String::from_utf8_lossy(&body).contains("panel-token"));

    let (status, _, body) = http(
        &addr,
        Some("other-token"),
        &[],
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\"}",
    );
    assert_eq!(status, 401, "{}", String::from_utf8_lossy(&body));

    let (status, _, body) = http(
        &addr,
        Some("other-token"),
        &[("origin", "https://evil.example")],
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}",
    );
    assert_eq!(status, 403, "{}", String::from_utf8_lossy(&body));

    let (status, _, body) = http(
        &addr,
        Some("panel-token"),
        &[("origin", "https://evil.example")],
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}",
    );
    assert_eq!(status, 403, "{}", String::from_utf8_lossy(&body));

    let init = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-11-25",
            "capabilities": {},
            "clientInfo": {"name": "probe", "version": "0"}
        }
    });
    let (status, headers, value) = call(&addr, Some("panel-token"), &[], init);
    assert_eq!(status, 200, "{value}");
    assert!(value["result"]["protocolVersion"].is_string(), "{value}");
    let session = header(&headers, "mcp-session-id")
        .unwrap_or_else(|| panic!("no session id: {headers:?}\n{value}"))
        .to_string();
    let version = value["result"]["protocolVersion"]
        .as_str()
        .unwrap()
        .to_string();
    let session_headers = [
        ("mcp-session-id", session.as_str()),
        ("MCP-Protocol-Version", version.as_str()),
    ];

    let (status, _, value) = call(
        &addr,
        Some("panel-token"),
        &session_headers,
        serde_json::json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
    );
    assert!(status == 202 || status == 200, "{status} {value}");

    let (status, _, value) = call(
        &addr,
        Some("panel-token"),
        &session_headers,
        serde_json::json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}),
    );
    assert_eq!(status, 200, "{value}");
    let names: Vec<&str> = value["result"]["tools"]
        .as_array()
        .unwrap_or_else(|| panic!("{value}"))
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    assert!(names.contains(&"ljos_note"), "{names:?}");

    for (id, text) in [(3, NOTE), (4, HELD)] {
        let (status, _, value) = call(
            &addr,
            Some("panel-token"),
            &session_headers,
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": id,
                "method": "tools/call",
                "params": {
                    "name": "ljos_note",
                    "arguments": {"seat": "panel", "issue": "probe-a1b2", "text": text}
                }
            }),
        );
        assert_eq!(status, 200, "{value}");
        assert_eq!(value["error"], serde_json::Value::Null, "{value}");
        assert_ne!(value["result"]["isError"], true, "{value}");
        let rendered = value.to_string();
        assert!(rendered.contains("noted"), "{value}");
    }

    let committed = board.git(&board.copy, &["show", "HEAD:Software/probe/issues.org"]);
    assert!(committed.contains(NOTE), "{committed}");
    assert!(committed.contains(HELD), "{committed}");
    let status = board.git(&board.copy, &["status", "--porcelain", "-uno"]);
    assert!(
        status.trim().is_empty(),
        "the copy still has uncommitted notes:\n{status}"
    );

    let before = std::fs::read_to_string(board.main.join("Software/probe/issues.org")).unwrap();
    assert!(!before.contains(NOTE), "{before}");

    stop(&mut child);

    let copy = board.copy.to_str().unwrap().to_string();
    board.git(&board.main, &["fetch", &copy, "HEAD"]);
    board.git(&board.main, &["merge", "--ff-only", "FETCH_HEAD"]);
    let folded = std::fs::read_to_string(board.main.join("Software/probe/issues.org")).unwrap();
    assert!(folded.contains(NOTE), "{folded}");
    assert!(folded.contains(HELD), "{folded}");
}

/// `SIGTERM` while `ljos_note` is still running. The client receives the
/// tool result, and the note is in `HEAD`.
#[test]
fn a_signal_during_a_note_returns_the_result() {
    let board = Board::new(0o600);
    let marker = board.copy.parent().unwrap().join("during-note");
    let bin = board.path.split(':').next().unwrap();
    ljos_cli::install_executable(
        &Path::new(bin).join("vissue"),
        format!(
            "#!/bin/sh\nif [ \"$1\" = note ]; then\n  touch '{}'\n  printf '%s\\n' \"$3\" >> \"$VISSUE_ROOT/Software/probe/issues.org\"\n  sleep 2\nfi\nexit 0\n",
            marker.display()
        ),
    )
    .unwrap();
    let mut child = board.spawn(&[
        "--listen",
        "127.0.0.1:0",
        "--token-file",
        &board.token.to_string_lossy(),
        "--tracker",
        &board.copy.to_string_lossy(),
        "--seat",
        "panel",
    ]);
    let lines = stderr_lines(&mut child);
    let addr = wait_listening(&mut child, &lines);
    let init = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-11-25",
            "capabilities": {},
            "clientInfo": {"name": "probe", "version": "0"}
        }
    });
    let (status, headers, value) = call(&addr, Some("panel-token"), &[], init);
    assert_eq!(status, 200, "{value}");
    let session = header(&headers, "mcp-session-id")
        .unwrap_or_else(|| panic!("no session id: {headers:?}\n{value}"))
        .to_string();
    let version = value["result"]["protocolVersion"]
        .as_str()
        .unwrap()
        .to_string();
    let session_headers = [
        ("mcp-session-id", session.as_str()),
        ("MCP-Protocol-Version", version.as_str()),
    ];
    let (status, _, value) = call(
        &addr,
        Some("panel-token"),
        &session_headers,
        serde_json::json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
    );
    assert!(status == 202 || status == 200, "{status} {value}");

    let addr_for_call = addr.clone();
    let session_owned = session.clone();
    let version_owned = version.clone();
    let worker = std::thread::spawn(move || {
        let headers = [
            ("mcp-session-id", session_owned.as_str()),
            ("MCP-Protocol-Version", version_owned.as_str()),
        ];
        call(
            &addr_for_call,
            Some("panel-token"),
            &headers,
            serde_json::json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": {
                    "name": "ljos_note",
                    "arguments": {"seat": "panel", "issue": "probe-a1b2", "text": NOTE}
                }
            }),
        )
    });
    let start = Instant::now();
    while !marker.exists() {
        if start.elapsed() > Duration::from_secs(20) || worker.is_finished() {
            let _ = child.kill();
            let got = worker.join().ok();
            panic!("the note was not still running when the signal was due: {got:?}");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let pid = i32::try_from(child.id()).unwrap();
    // SAFETY: `pid` is the server this test spawned, and the signal is sent while `ljos_note` is running.
    let rc = unsafe { libc::kill(pid, libc::SIGTERM) };
    assert_eq!(rc, 0, "SIGTERM");
    let (status, _, value) = worker.join().unwrap();
    assert_eq!(status, 200, "{value}");
    let rendered = value.to_string();
    assert!(rendered.contains("noted"), "{value}");
    let committed = board.git(&board.copy, &["show", "HEAD:Software/probe/issues.org"]);
    assert!(committed.contains(NOTE), "{committed}");
    let start = Instant::now();
    loop {
        if let Some(exit) = child.try_wait().unwrap() {
            assert!(exit.success(), "exit {exit}");
            break;
        }
        if start.elapsed() > Duration::from_secs(20) {
            let _ = child.kill();
            panic!("ljos-mcp was still running after the note returned");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The stream a client holds open for the server's own messages has no end.
/// A stop ends it, and a service manager does not have to kill the server.
#[test]
fn a_stop_does_not_wait_for_an_open_stream() {
    let board = Board::new(0o600);
    let mut child = board
        .command(Path::new(env!("CARGO_BIN_EXE_ljos-mcp")))
        .args(board.listen_at("127.0.0.1:0"))
        .spawn()
        .unwrap();
    let lines = stderr_lines(&mut child);
    let addr = wait_listening(&mut child, &lines);
    let _stream = Session::open(&addr).stream(&addr);
    let start = Instant::now();
    stop(&mut child);
    let took = start.elapsed();
    assert!(took < Duration::from_secs(10), "the stop took {took:?}");
}

/// A client library keeps its connections open between calls, and a machine
/// has many windows.
#[test]
fn a_hundred_idle_connections_leave_room_for_a_call() {
    let board = Board::new(0o600);
    let mut child = board
        .command(Path::new(env!("CARGO_BIN_EXE_ljos-mcp")))
        .args(board.listen_at("127.0.0.1:0"))
        .spawn()
        .unwrap();
    let lines = stderr_lines(&mut child);
    let addr = wait_listening(&mut child, &lines);
    let idle: Vec<TcpStream> = (0..100)
        .map(|_| TcpStream::connect(&addr).unwrap())
        .collect();
    Session::open(&addr);
    drop(idle);
    stop(&mut child);
}

/// An install puts a new binary in the old one's place. The server runs it in
/// its own process, on the socket the clients already know.
#[cfg(target_os = "linux")]
#[test]
fn a_new_binary_takes_over_the_socket() {
    let board = Board::new(0o600);
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let program = dir.path().join("ljos-mcp");
    let install = || {
        let _ = std::fs::remove_file(&program);
        #[expect(
            clippy::disallowed_methods,
            reason = "gives the built server a second name on the same disk"
        )]
        std::fs::hard_link(env!("CARGO_BIN_EXE_ljos-mcp"), &program).unwrap();
    };
    install();
    let mut child = board
        .command(&program)
        .args(board.listen_at("127.0.0.1:0"))
        .spawn()
        .unwrap();
    let lines = stderr_lines(&mut child);
    let addr = wait_listening(&mut child, &lines);
    let _stream = Session::open(&addr).stream(&addr);
    let running = PathBuf::from(format!("/proc/{}/exe", child.id()));

    install();
    assert_ne!(std::fs::read_link(&running).unwrap(), program);
    assert_eq!(wait_listening(&mut child, &lines), addr);
    assert_eq!(std::fs::read_link(&running).unwrap(), program);
    Session::open(&addr);
    stop(&mut child);
}

/// A service manager can own the socket and pass it as descriptor 3, with the
/// process it is for in `LISTEN_PID`.
#[test]
fn a_passed_socket_is_served_at_its_own_address_only() {
    use std::os::fd::AsRawFd as _;
    use std::os::unix::process::CommandExt as _;
    let board = Board::new(0o600);
    let socket = TcpListener::bind("127.0.0.1:0").unwrap();
    let bound = socket.local_addr().unwrap().to_string();
    let start = |addr: &str| {
        let passed = socket.as_raw_fd();
        let mut command = board.command(Path::new("/bin/sh"));
        command
            .args(["-c", "export LISTEN_PID=$$; exec \"$0\" \"$@\""])
            .arg(env!("CARGO_BIN_EXE_ljos-mcp"))
            .args(board.listen_at(addr))
            .env("LISTEN_FDS", "1");
        // SAFETY: `dup2` and `fcntl` are async-signal-safe, and the closure
        // allocates nothing.
        unsafe {
            command.pre_exec(move || {
                if libc::dup2(passed, 3) == -1 || libc::fcntl(3, libc::F_SETFD, 0) == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        command.spawn().unwrap()
    };

    let mut other = start("127.0.0.1:9");
    let (code, said) = finish_soon(&mut other);
    assert_ne!(code, Some(0), "{said}");
    assert!(
        said.contains(&bound) && said.contains("127.0.0.1:9"),
        "{said}"
    );
    assert!(!said.contains("listening"), "{said}");

    let mut child = start(&bound);
    let lines = stderr_lines(&mut child);
    assert_eq!(wait_listening(&mut child, &lines), bound);
    Session::open(&bound);
    stop(&mut child);
}

#[test]
fn a_symlink_token_file_is_refused() {
    let board = Board::new(0o600);
    let link = board.token.with_file_name("token-link");
    #[expect(
        clippy::disallowed_methods,
        reason = "plants a symlink the token check must refuse"
    )]
    std::os::unix::fs::symlink(&board.token, &link).unwrap();
    let mut child = board.spawn(&[
        "--listen",
        "127.0.0.1:0",
        "--token-file",
        &link.to_string_lossy(),
    ]);
    let (code, said) = finish_soon(&mut child);
    assert!(
        code.is_some_and(|code| code != 0) && !said.contains("listening"),
        "{code:?} {said}"
    );
}

#[test]
fn a_loose_token_file_is_refused() {
    let board = Board::new(0o644);
    let mut child = board.spawn(&[
        "--listen",
        "127.0.0.1:9",
        "--token-file",
        &board.token.to_string_lossy(),
    ]);
    let (code, said) = finish_soon(&mut child);
    assert_ne!(code, Some(0), "{said}");
    assert!(said.contains("0600"), "{said}");
    assert!(!said.contains("listening"), "{said}");
}

#[test]
fn listen_without_a_token_file_is_refused() {
    let board = Board::new(0o600);
    let mut child = board.spawn(&["--listen", "127.0.0.1:9"]);
    let (code, said) = finish_soon(&mut child);
    assert_ne!(code, Some(0), "{said}");
    assert!(said.contains("--token-file"), "{said}");
    assert!(!said.contains("listening"), "{said}");
}

#[test]
fn help_names_the_listener() {
    let board = Board::new(0o600);
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(env!("CARGO_BIN_EXE_ljos-mcp"))
        .arg("--help")
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &board.path)
        .env("HOME", &board.home)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{said}");
    for flag in [
        "--listen",
        "--token-file",
        "--host",
        "--seat",
        "--tracker",
        "--version",
    ] {
        assert!(said.contains(flag), "{flag} missing:\n{said}");
    }
}

fn finish_soon(child: &mut Child) -> (Option<i32>, String) {
    let stderr = child.stderr.take();
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut err) = stderr {
            let _ = err.read_to_end(&mut buf);
        }
        buf
    });
    let start = Instant::now();
    let code = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status.code();
        }
        if start.elapsed() > Duration::from_secs(2) {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let buf = reader.join().unwrap();
    (code, String::from_utf8_lossy(&buf).into_owned())
}
