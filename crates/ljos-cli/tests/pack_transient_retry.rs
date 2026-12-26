//! Loopback connect retries, and a write that left the socket is not sent
//! again.

#![expect(
    clippy::disallowed_methods,
    reason = "the test writes a stub program and drives a stub pack"
)]

ljos_test_boot::harness!();

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

#[path = "common/seat_root.rs"]
mod seat_root;

struct RealSeatHome(PathBuf);

impl RealSeatHome {
    fn new(name: &str) -> Self {
        let dir = seat_root::seat_root(ljos_cli::bookkeep::path_is_temp)
            .join(format!("ljos-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".config")).expect("config");
        std::fs::create_dir_all(dir.join(".local/state")).expect("state");
        std::fs::create_dir_all(dir.join("run")).expect("run");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for RealSeatHome {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const LESSON: &str = "Cold metal seats the door.";
const QUEUED_LINE: &str = "Memory busy: queued 1 write, it will be saved on a later call.";
const BUSY_MISS: &str =
    "Memory is busy, so these results are ranked by words. If this persists, run `ljos doctor`.";

fn read_request(sock: &mut std::net::TcpStream) -> (String, String) {
    let _ = sock.set_read_timeout(Some(Duration::from_secs(2)));
    let mut buf = Vec::new();
    let mut tmp = [0u8; 2048];
    let head_end = loop {
        match sock.read(&mut tmp) {
            Ok(0) | Err(_) => return (String::from_utf8_lossy(&buf).into_owned(), String::new()),
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    break pos;
                }
            }
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let len = head
        .lines()
        .find_map(|line| {
            let (name, val) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| val.trim().parse::<usize>().ok())
                .flatten()
        })
        .unwrap_or(0);
    let mut body = buf[head_end + 4..].to_vec();
    while body.len() < len {
        match sock.read(&mut tmp) {
            Ok(0) | Err(_) => break,
            Ok(n) => body.extend_from_slice(&tmp[..n]),
        }
    }
    body.truncate(len);
    (head, String::from_utf8_lossy(&body).into_owned())
}

fn read_head(sock: &mut std::net::TcpStream) -> String {
    read_request(sock).0
}

fn write_http(sock: &mut std::net::TcpStream, status: u16, body: &str) {
    let reason = match status {
        200 => "OK",
        401 => "Unauthorized",
        503 => "Service Unavailable",
        _ => "Error",
    };
    let resp = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = sock.write_all(resp.as_bytes());
}

/// Stall `stalls` matching requests past the socket timeout so the client
/// observes EAGAIN (`WouldBlock`), then answer 200 OK.
fn serve_stalling(
    target_path: &'static str,
    stalls: usize,
    stall_for: Duration,
    ok_body: &'static str,
) -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let hits = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&hits);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let count = Arc::clone(&count);
            thread::spawn(move || {
                let Ok(mut sock) = stream else { return };
                let head = read_head(&mut sock);
                let line = head.lines().next().unwrap_or("");
                let path = line
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or("/")
                    .split('?')
                    .next()
                    .unwrap_or("/");
                if path == target_path {
                    let n = count.fetch_add(1, Ordering::SeqCst);
                    if n < stalls {
                        thread::sleep(stall_for);
                        return;
                    }
                    write_http(&mut sock, 200, ok_body);
                } else if path == "/v1/status" {
                    write_http(
                        &mut sock,
                        200,
                        r#"{"embedder":{"available":true,"answering":true,"enabled":true},"search":{"ranks":["relevance"]}}"#,
                    );
                } else if path == "/v1/atoms" && line.starts_with("GET") {
                    write_http(&mut sock, 200, r#"{"atoms":[]}"#);
                } else {
                    write_http(&mut sock, 200, "ok");
                }
            });
        }
    });
    (format!("http://127.0.0.1:{port}"), hits)
}

fn seat_home() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    std::fs::create_dir_all(home.join(".config")).unwrap();
    std::fs::create_dir_all(home.join(".local/state")).unwrap();
    std::fs::create_dir_all(home.join("run")).unwrap();
    root
}

fn run_ljos_env(
    url: &str,
    home: &Path,
    args: &[&str],
    timeout_ms: &str,
    extra: &[(&str, &str)],
) -> (std::process::Output, Duration) {
    let started = Instant::now();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ljos"));
    cmd.args(args)
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .env("XDG_RUNTIME_DIR", home.join("run"))
        .env("LJOS_SEAT", "ada")
        .env("LJOS_TRACKER_GIT", "off")
        .env("LJOS_HOOKD", "off")
        .env("PACKSET_AUTH", "off")
        .env("PACKSET_URL", url)
        .env("PACKSET_WORKSPACE", "seat")
        .env("PACKSET_TIMEOUT_MS", timeout_ms)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (k, v) in extra {
        cmd.env(k, v);
    }
    let out = cmd.output().unwrap();
    (out, started.elapsed())
}

fn run_ljos(
    url: &str,
    home: &Path,
    args: &[&str],
    timeout_ms: &str,
) -> (std::process::Output, Duration) {
    run_ljos_env(url, home, args, timeout_ms, &[])
}

fn said(out: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[test]
fn eagain_search_that_stays_busy_stops_bounded_and_prints_busy_line() {
    let _process = ljos_test_boot::env_lock();
    let root = seat_home();
    let home = root.path().join("home");
    let (url, calls) = serve_stalling("/v1/search", usize::MAX, Duration::from_millis(400), "{}");
    let (out, took) = run_ljos(&url, &home, &["search", "unrelated xyzzy query"], "150");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let text = format!("{stdout}{stderr}");
    assert_eq!(out.status.code(), Some(1), "{text}");
    let lines: Vec<&str> = stderr.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(lines, [BUSY_MISS], "{text}");
    assert!(stdout.trim().is_empty(), "{text}");
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "a search whose bytes left was sent again: {text}"
    );
    assert!(took < Duration::from_secs(5), "took {took:?}\n{text}");
}

#[test]
fn withheld_response_post_is_never_sent_twice() {
    let _process = ljos_test_boot::env_lock();
    let root = seat_home();
    let home = root.path().join("home");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let gate_calls = Arc::new(AtomicUsize::new(0));
    let post_count = Arc::new(AtomicUsize::new(0));
    let bodies: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let gate_bg = Arc::clone(&gate_calls);
    let post_count_bg = Arc::clone(&post_count);
    let bodies_bg = Arc::clone(&bodies);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let gate_bg = Arc::clone(&gate_bg);
            let post_count_bg = Arc::clone(&post_count_bg);
            let bodies_bg = Arc::clone(&bodies_bg);
            thread::spawn(move || {
                let Ok(mut sock) = stream else { return };
                let (head, body) = read_request(&mut sock);
                let line = head.lines().next().unwrap_or("");
                let path = line
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or("/")
                    .split('?')
                    .next()
                    .unwrap_or("/");
                if line.starts_with("GET /v1/atoms/") && path.len() > "/v1/atoms/".len() {
                    gate_bg.fetch_add(1, Ordering::SeqCst);
                    write_http(&mut sock, 200, r#"{"atoms":[]}"#);
                } else if line.starts_with("POST /v1/atoms") {
                    post_count_bg.fetch_add(1, Ordering::SeqCst);
                    bodies_bg.lock().unwrap().push(body);
                    thread::sleep(Duration::from_millis(400));
                } else if line.starts_with("GET /v1/atoms") {
                    write_http(&mut sock, 200, r#"{"atoms":[]}"#);
                } else {
                    write_http(&mut sock, 200, "ok");
                }
            });
        }
    });
    let url = format!("http://127.0.0.1:{port}");
    let (out, took) = run_ljos_env(
        &url,
        &home,
        &["remember", LESSON],
        "150",
        &[("PACKSET_AUTH", "on"), ("PACKSET_TOKEN", "probe-token")],
    );
    let text = said(&out);
    assert!(out.status.success(), "{text}");
    assert!(
        String::from_utf8_lossy(&out.stdout).contains(QUEUED_LINE),
        "{text}"
    );
    assert!(gate_calls.load(Ordering::SeqCst) >= 1, "{text}");
    assert_eq!(
        post_count.load(Ordering::SeqCst),
        1,
        "non-idempotent POST was sent more than once (bodies: {:?})\n{text}",
        *bodies.lock().unwrap()
    );
    assert!(took < Duration::from_secs(3), "took {took:?}\n{text}");
}

#[test]
fn withheld_response_prefer_is_never_sent_twice() {
    let _process = ljos_test_boot::env_lock();
    let home = RealSeatHome::new("withheld-prefer");
    let bin = home.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let marker = home.path().join("ensure-called");
    let fake = bin.join("packset");
    std::fs::write(
        &fake,
        format!("#!/bin/sh\necho \"$@\" >> '{}'\n", marker.display()),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let post_count = Arc::new(AtomicUsize::new(0));
    let post_bg = Arc::clone(&post_count);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut sock) = stream else { break };
            let post_bg = Arc::clone(&post_bg);
            thread::spawn(move || {
                let (head, _body) = read_request(&mut sock);
                let line = head.lines().next().unwrap_or("");
                if line.starts_with("POST /v1/atoms") {
                    post_bg.fetch_add(1, Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(400));
                } else if line.starts_with("GET /v1/atoms") {
                    write_http(&mut sock, 200, r#"{"atoms":[]}"#);
                } else {
                    write_http(&mut sock, 200, "ok");
                }
            });
        }
    });

    let path = format!("{}:/usr/bin:/bin", bin.display());
    let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["prefer", "Always verify the seat log before merging."])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", path)
        .env("HOME", home.path())
        .env("XDG_CONFIG_HOME", home.path().join(".config"))
        .env("XDG_STATE_HOME", home.path().join(".local/state"))
        .env("XDG_RUNTIME_DIR", home.path().join("run"))
        .env("LJOS_SEAT", "ada")
        .env("LJOS_TRACKER_GIT", "off")
        .env("LJOS_HOOKD", "off")
        .env("PACKSET_AUTH", "off")
        .env("PACKSET_PORT", port.to_string())
        .env("PACKSET_WORKSPACE", "seat")
        .env("PACKSET_TIMEOUT_MS", "150")
        .env("LJOS_NO_AUTOSTART", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    let text = said(&out);
    assert_eq!(
        post_count.load(Ordering::SeqCst),
        1,
        "ljos prefer must never resend POST /v1/atoms after bytes leave the wire:\n{text}"
    );
    let ensure_calls = std::fs::read_to_string(&marker).unwrap_or_default();
    assert!(
        ensure_calls.trim().is_empty(),
        "with_writer must not call packset ensure after a post-wire write IO error: {ensure_calls:?}\n{text}"
    );
}

#[test]
fn failed_prefer_prints_errno_once_including_verbose() {
    let _process = ljos_test_boot::env_lock();
    let root = seat_home();
    let home = root.path().join("home");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut sock) = stream else { break };
            thread::spawn(move || {
                let mut first = [0u8; 4];
                if sock.read(&mut first).is_err() {
                    return;
                }
                if &first == b"POST" {
                    // Close with unread request bytes in the socket buffer so Linux
                    // emits TCP RST -> ConnectionReset (os error 104) after write bytes
                    // leave for the wire.
                    let mut rest = [0u8; 16];
                    let _ = sock.read(&mut rest);
                    drop(sock);
                } else {
                    let head = read_head(&mut sock);
                    if head.contains("/v1/atoms") {
                        write_http(&mut sock, 200, r#"{"atoms":[]}"#);
                    } else {
                        write_http(&mut sock, 200, "ok");
                    }
                }
            });
        }
    });

    for extra in [&[][..], &[("LJOS_DEBUG", "1")][..]] {
        let (out, _took) = run_ljos_env(
            &format!("http://127.0.0.1:{port}"),
            &home,
            &["prefer", "Always keep error lines short."],
            "150",
            extra,
        );
        let text = said(&out);
        assert!(!out.status.success(), "{text}");
        let phrase = if text.contains("Connection reset by peer") {
            "Connection reset by peer"
        } else if text.contains("Broken pipe") {
            "Broken pipe"
        } else if text.contains("the pack closed the socket") {
            "the pack closed the socket"
        } else {
            panic!("expected post-wire IO failure text in ({extra:?}):\n{text}");
        };
        assert_eq!(
            text.matches(phrase).count(),
            1,
            "failed prefer ({extra:?}) printed '{phrase}' more than once:\n{text}"
        );
    }
}

#[test]
fn concurrent_mcp_blocking_calls_do_not_leak_quiet_across_requests_or_ports() {
    let _process = ljos_test_boot::env_lock();
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let silent_addr = silent.local_addr().unwrap();
    let silent_accepts = Arc::new(AtomicUsize::new(0));
    let silent_bg = Arc::clone(&silent_accepts);
    thread::spawn(move || {
        for stream in silent.incoming() {
            let Ok(sock) = stream else { break };
            silent_bg.fetch_add(1, Ordering::SeqCst);
            thread::spawn(move || {
                let _keep = sock;
                thread::sleep(Duration::from_secs(5));
            });
        }
    });

    let healthy = TcpListener::bind("127.0.0.1:0").unwrap();
    let healthy_addr = healthy.local_addr().unwrap();
    let healthy_accepts = Arc::new(AtomicUsize::new(0));
    let healthy_bg = Arc::clone(&healthy_accepts);
    thread::spawn(move || {
        for stream in healthy.incoming() {
            let Ok(mut sock) = stream else { break };
            healthy_bg.fetch_add(1, Ordering::SeqCst);
            thread::spawn(move || {
                let _ = read_head(&mut sock);
                write_http(&mut sock, 200, r#"{"atoms":[]}"#);
            });
        }
    });

    let silent_url = format!("http://{silent_addr}");
    let healthy_url = format!("http://{healthy_addr}");
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_time()
        .build()
        .unwrap();

    unsafe {
        std::env::set_var("PACKSET_AUTH", "off");
        std::env::set_var("PACKSET_TIMEOUT_MS", "150");
    }

    let (req_a_done, req_b_done) = rt.block_on(async move {
        let ready = Arc::new(tokio::sync::Notify::new());
        let ready_a = Arc::clone(&ready);
        let silent_url_a = silent_url.clone();
        let healthy_url_a = healthy_url.clone();

        let fut_a = ljos_cli::tool_bound::scope("req_a", async move {
            ljos_cli::tool_bound::blocking(move || {
                let first = ljos_cli::PacksetClient::new(silent_url_a.clone())
                    .atoms_of_kind("seat", "lesson");
                assert!(first.is_err(), "silent pack must fail");
                ready_a.notify_one();
                thread::sleep(Duration::from_millis(250));
                let same_req_other_port = ljos_cli::PacksetClient::new(healthy_url_a)
                    .atoms_of_kind("seat", "lesson");
                assert!(
                    same_req_other_port.is_ok(),
                    "quiet on silent port must not silence healthy port on same thread: {same_req_other_port:?}"
                );
                true
            })
            .await
            .unwrap()
        });

        let fut_b = ljos_cli::tool_bound::scope("req_b", async move {
            ready.notified().await;
            ljos_cli::tool_bound::blocking(move || {
                let res = ljos_cli::PacksetClient::new(healthy_url)
                    .atoms_of_kind("seat", "lesson");
                assert!(
                    res.is_ok(),
                    "concurrent MCP request to healthy pack must not fail from another request's quiet state: {res:?}"
                );
                true
            })
            .await
            .unwrap()
        });

        tokio::join!(fut_a, fut_b)
    });

    assert!(req_a_done);
    assert!(req_b_done);
    assert!(silent_accepts.load(Ordering::SeqCst) >= 1);
    assert!(
        healthy_accepts.load(Ordering::SeqCst) >= 2,
        "healthy pack should receive sockets from both requests (accepts={})",
        healthy_accepts.load(Ordering::SeqCst)
    );
}

#[test]
fn remember_recovers_from_transient_connection_refused_on_loopback() {
    let _process = ljos_test_boot::env_lock();
    let root = seat_home();
    let home = root.path().join("home");
    let probe = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);

    let posts = Arc::new(AtomicUsize::new(0));
    let posts_bg = Arc::clone(&posts);
    let bg = thread::spawn(move || {
        thread::sleep(Duration::from_millis(160));
        let listener = TcpListener::bind(format!("127.0.0.1:{port}")).unwrap();
        for stream in listener.incoming() {
            let Ok(mut sock) = stream else { break };
            let posts_bg = Arc::clone(&posts_bg);
            thread::spawn(move || {
                let (head, _body) = read_request(&mut sock);
                let line = head.lines().next().unwrap_or("");
                if line.starts_with("POST /v1/atoms") {
                    posts_bg.fetch_add(1, Ordering::SeqCst);
                    write_http(
                        &mut sock,
                        200,
                        r#"{"id":"atom-refused","kind":"lesson","text":"Cold metal seats the door."}"#,
                    );
                } else if line.starts_with("GET /v1/atoms") {
                    write_http(&mut sock, 200, r#"{"atoms":[]}"#);
                } else {
                    write_http(&mut sock, 200, "ok");
                }
            });
        }
    });

    let url = format!("http://127.0.0.1:{port}");
    let (out, took) = run_ljos(&url, &home, &["remember", LESSON], "2000");
    let text = said(&out);
    assert!(out.status.success(), "{text}");
    assert!(
        String::from_utf8_lossy(&out.stdout).contains(LESSON),
        "remember did not recover after loopback ConnectionRefused:\n{text}"
    );
    assert_eq!(posts.load(Ordering::SeqCst), 1, "{text}");
    assert!(took < Duration::from_secs(4), "took {took:?}\n{text}");
    drop(bg);
}
