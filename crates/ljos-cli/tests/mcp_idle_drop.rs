//! An ljos-mcp gives back what a burst of calls took, when it is idle and
//! when calls keep coming.
//!
//! The pack here lists twenty thousand atoms, so one `ljos_doctor` grows
//! the server by tens of MiB. With a short `LJOS_MCP_IDLE_DROP` its
//! anonymous memory falls back near where it started within a few seconds.
//! The reading kept is the lowest one in that window. What remains has to
//! be under a sixth of the growth: glibc can hold a few mebibytes of arena
//! after the trim, and that floor moves when other tests are running.
#![cfg(all(target_os = "linux", target_env = "gnu"))]

ljos_test_boot::harness!();
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

fn listing() -> String {
    let atoms: Vec<_> = (0..20_000)
        .map(|i| {
            serde_json::json!({
                "id": format!("{i:032x}"),
                "workspace": "probe",
                "kind": "preference",
                "text": format!("Run the release review set before tagging, item {i}."),
                "origin": "user-declared",
                "ts": "2026-10-22T00:00:00Z",
                "updated": "2026-10-22T00:00:00Z",
                "links": [],
                "review": {"reps": 0, "interval_s": 86400, "ease": 2.5},
            })
        })
        .collect();
    serde_json::json!({ "atoms": atoms }).to_string()
}

fn serve() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let body = listing();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let mut head = [0u8; 4096];
            let n = stream.read(&mut head).unwrap_or(0);
            let line = String::from_utf8_lossy(&head[..n]);
            let payload = if line.starts_with("GET /v1/atoms") {
                body.as_str()
            } else {
                "{}"
            };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                payload.len()
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.write_all(payload.as_bytes());
        }
    });
    format!("http://{addr}")
}

/// A server over that listing, past its handshake.
struct Server {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
    asked: u64,
    _home: tempfile::TempDir,
}

impl Server {
    fn start(window: &str) -> Self {
        let home = tempfile::tempdir().unwrap();
        let tracker = home.path().join("tracker");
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
        let mut child = Command::new(env!("CARGO_BIN_EXE_ljos-mcp"))
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", home.path())
            .env("XDG_CONFIG_HOME", home.path().join(".config"))
            .env("XDG_STATE_HOME", home.path().join("state"))
            .env("VISSUE_ROOT", &tracker)
            .env("LJOS_SEAT", "probe")
            .env("PACKSET_URL", serve())
            .env("PACKSET_WORKSPACE", "probe")
            .env("LJOS_MCP_IDLE_DROP", window)
            .current_dir(home.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut server = Self {
            stdin: child.stdin.take(),
            stdout: BufReader::new(child.stdout.take().unwrap()),
            child,
            asked: 0,
            _home: home,
        };
        server.ask(
            "initialize",
            json!({
                "protocolVersion": "2025-06-18", "capabilities": {},
                "clientInfo": {"name": "probe", "version": "0"}}),
        );
        server.write(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        server
    }

    fn write(&mut self, line: &Value) {
        writeln!(self.stdin.as_mut().unwrap(), "{line}").unwrap();
    }

    /// Send one request and read up to its answer.
    fn ask(&mut self, method: &str, params: Value) {
        self.asked += 1;
        self.write(
            &json!({"jsonrpc": "2.0", "id": self.asked, "method": method, "params": params}),
        );
        loop {
            let mut line = String::new();
            assert!(
                self.stdout.read_line(&mut line).unwrap() > 0,
                "server closed"
            );
            if serde_json::from_str::<Value>(&line).is_ok_and(|value| value["id"] == self.asked) {
                return;
            }
        }
    }

    fn call(&mut self, tool: &str, arguments: Value) {
        self.ask("tools/call", json!({"name": tool, "arguments": arguments}));
    }

    /// Anonymous pages only: the code a call first runs stays mapped from
    /// the binary and is not what the drop returns.
    fn anon_kib(&self) -> u64 {
        let status = std::fs::read_to_string(format!("/proc/{}/status", self.child.id())).unwrap();
        status
            .lines()
            .find_map(|line| line.strip_prefix("RssAnon:"))
            .and_then(|rest| rest.split_whitespace().next())
            .and_then(|kib| kib.parse().ok())
            .unwrap()
    }

    /// Grow the server by one listing, run `between` twice a second, and
    /// check that the memory falls back.
    fn returns_a_burst(mut self, mut between: impl FnMut(&mut Self)) {
        std::thread::sleep(Duration::from_secs(3));
        let idle = self.anon_kib();
        self.call("ljos_doctor", json!({}));
        let burst = self.anon_kib();
        let growth = burst.saturating_sub(idle);
        assert!(
            growth > 20 * 1024,
            "the listing did not grow the server: {idle} KiB idle, {burst} KiB after"
        );
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut best = burst;
        while Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(500));
            between(&mut self);
            best = best.min(self.anon_kib());
            if best.saturating_sub(idle) * 6 < growth {
                break;
            }
        }
        drop(self.stdin.take());
        let _ = self.child.wait();
        let kept = best.saturating_sub(idle);
        assert!(
            kept * 6 < growth,
            "still {best} KiB after the drop: {idle} KiB idle, {burst} KiB after the burst"
        );
    }
}

#[test]
fn an_idle_server_returns_the_burst_to_the_system() {
    Server::start("1").returns_a_burst(|_| {});
}

/// A server that many conversations share is seldom without a call for the
/// whole window. It gives the memory back between two of them.
#[test]
fn a_busy_server_returns_the_burst_between_calls() {
    Server::start("3").returns_a_burst(|server| {
        server.call("ljos_show", json!({"issue": "probe-0000"}));
    });
}
