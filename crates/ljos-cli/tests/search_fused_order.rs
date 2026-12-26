//! The page follows the pack's fused order.
//!
//! `dense_rank` is the encoder's order. It can disagree with the fused
//! list. The tracker page reorders by coverage after the pack order.

ljos_test_boot::harness!();

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::Duration;

const MORNING: &str = "the kiln schedule is the morning plan";
const WARMUP: &str = "kiln schedule warmup restart";
const ADA: &str = "Ada kiln schedule for the docks";

struct Seat {
    url: String,
    home: tempfile::TempDir,
}

fn content_length(head: &str) -> usize {
    head.lines()
        .find_map(|line| {
            let rest = line
                .strip_prefix("Content-Length:")
                .or_else(|| line.strip_prefix("content-length:"))?;
            rest.trim().parse().ok()
        })
        .unwrap_or(0)
}

fn fused_body() -> String {
    format!(
        r#"{{"hits":[
            {{"id":"ada","kind":"lesson","text":"{ADA}","score":90,"cosine":0.95,"dense_rank":1,"entities":["seat:ada"],"ballots":1,"of":1}},
            {{"id":"morning","kind":"lesson","text":"{MORNING}","score":80,"cosine":0.21,"dense_rank":3,"entities":["seat:travel"],"ballots":2,"of":2}},
            {{"id":"warmup","kind":"lesson","text":"{WARMUP}","score":70,"cosine":0.40,"dense_rank":2,"entities":["seat:travel"],"ballots":2,"of":2}}
        ],"rank":"fused"}}"#
    )
}

fn serve() -> Seat {
    let home = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let hits = fused_body();
    thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            let hits = hits.clone();
            thread::spawn(move || {
                let mut sock = conn;
                let _ = sock.set_read_timeout(Some(Duration::from_secs(2)));
                let mut buf = Vec::new();
                let mut tmp = [0u8; 4096];
                while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                    match sock.read(&mut tmp) {
                        Ok(0) | Err(_) => return,
                        Ok(n) => buf.extend_from_slice(&tmp[..n]),
                    }
                }
                let head_end = buf.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
                let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
                let path = head.split_whitespace().nth(1).unwrap_or("/");
                let path = path.split('?').next().unwrap_or("/");
                let cl = content_length(&head);
                while buf.len() < head_end + cl {
                    match sock.read(&mut tmp) {
                        Ok(0) | Err(_) => return,
                        Ok(n) => buf.extend_from_slice(&tmp[..n]),
                    }
                }
                let (status, body) = if path == "/health" {
                    (200, "packsetd ok".to_string())
                } else if path == "/v1/status" {
                    (
                        200,
                        r#"{"embedder":{"available":true,"answering":true,"enabled":true},"search":{"ranks":["fused","relevance"]}}"#
                            .to_string(),
                    )
                } else if path == "/v1/search" && head.contains("rank=") {
                    (
                        400,
                        r#"{"error":"rank must be fused or relevance"}"#.to_string(),
                    )
                } else if path == "/v1/search" {
                    (200, hits)
                } else if path == "/v1/atoms" {
                    (200, r#"{"atoms":[]}"#.to_string())
                } else {
                    (200, r#"{"ok":true}"#.to_string())
                };
                let resp = format!(
                    "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = sock.write_all(resp.as_bytes());
            });
        }
    });
    Seat {
        url: format!("http://127.0.0.1:{port}"),
        home,
    }
}

#[test]
fn the_page_follows_fused_order_when_dense_rank_disagrees() {
    let seat = serve();
    let home = seat.home.path();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["search", "kiln", "schedule"])
        .current_dir(home)
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("XDG_RUNTIME_DIR", home.join("run"))
        .env("TMPDIR", home)
        .env("PACKSET_URL", &seat.url)
        .env("PACKSET_WORKSPACE", "seat")
        .env("PACKSET_AUTH", "off")
        .env("LJOS_NO_AUTOSTART", "1")
        .env("LJOS_HOOKD", "off")
        .env("LJOS_TRACKER_GIT", "off")
        .env("LJOS_SEARCH_WAIT", "0")
        .env("LJOS_SEARCH_WARMUP_WAIT", "0")
        .env("NO_COLOR", "1")
        .env("LJOS_SEAT", "travel")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let said = format!("{stdout}{stderr}");
    assert!(out.status.success(), "{said}");
    let morning = stdout.find(MORNING).expect(&said);
    let warmup = stdout.find(WARMUP).expect(&said);
    let ada = stdout.find(ADA).expect(&said);
    assert!(
        morning < warmup && warmup < ada,
        "fused order puts this seat's earlier row first:\n{stdout}"
    );
    assert!(
        stderr.contains(ljos_cli::MEANING_AND_WORDS_LINE),
        "the line should name the fused rank:\n{stderr}"
    );
    assert!(
        !stderr.contains("matched by meaning"),
        "dense rank is not the order:\n{stderr}"
    );
}

fn search_at(seat: &Seat, args: &[&str], tracker: &Path) -> Output {
    let home = seat.home.path();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(args)
        .current_dir(home)
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("XDG_RUNTIME_DIR", home.join("run"))
        .env("TMPDIR", home)
        .env("PACKSET_URL", &seat.url)
        .env("PACKSET_WORKSPACE", "seat")
        .env("PACKSET_AUTH", "off")
        .env("LJOS_NO_AUTOSTART", "1")
        .env("LJOS_HOOKD", "off")
        .env("LJOS_TRACKER_GIT", "off")
        .env("LJOS_SEARCH_WAIT", "0")
        .env("LJOS_SEARCH_WARMUP_WAIT", "0")
        .env("VISSUE_ROOT", tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("NO_COLOR", "1")
        .env("LJOS_SEAT", "travel")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap()
}

const SEAT_FIRST: &str = "This seat's rows come first.";

/// No tracker, and a tracker path that is not a tracker, both leave this
/// seat's rows first. The legend says that. `--as-of` says it too, and
/// names the flag that skips the tracker.
#[test]
fn a_seat_with_no_tracker_prints_the_seat_first_legend() {
    let seat = serve();
    let home = seat.home.path();
    let empty = home.join("empty-tracker");
    std::fs::create_dir_all(&empty).unwrap();
    let out = search_at(&seat, &["search", "kiln", "schedule"], &empty);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let said = format!("{stdout}{stderr}");
    assert!(out.status.success(), "{said}");
    assert!(stderr.contains(ljos_cli::MEANING_AND_WORDS_LINE), "{said}");
    assert!(stdout.contains(SEAT_FIRST), "{said}");
    assert!(!stdout.contains("Closer rows come first"), "{said}");
    let morning = stdout.find(MORNING).expect(&said);
    let ada = stdout.find(ADA).expect(&said);
    assert!(morning < ada, "{stdout}");

    let explained = search_at(&seat, &["search", "--explain", "kiln", "schedule"], &empty);
    let explain = String::from_utf8_lossy(&explained.stdout);
    assert!(explained.status.success(), "{explain}");
    assert!(explain.contains(SEAT_FIRST), "{explain}");
    assert!(!explain.contains("Closer rows come first"), "{explain}");
    assert!(!explain.contains("--as-of"), "{explain}");
    assert!(explain.contains("0 to 100"), "{explain}");
    assert!(explain.contains("CombMNZ"), "{explain}");

    let dated = search_at(
        &seat,
        &["search", "--as-of", "2026-01-01", "kiln", "schedule"],
        &empty,
    );
    let dated_out = String::from_utf8_lossy(&dated.stdout);
    assert!(dated.status.success(), "{dated_out}");
    assert!(dated_out.contains(SEAT_FIRST), "{dated_out}");
    let dated_explain = search_at(
        &seat,
        &[
            "search",
            "--explain",
            "--as-of",
            "2026-01-01",
            "kiln",
            "schedule",
        ],
        &empty,
    );
    let dated_page = String::from_utf8_lossy(&dated_explain.stdout);
    assert!(dated_explain.status.success(), "{dated_page}");
    assert!(dated_page.contains("skip the tracker"), "{dated_page}");
    assert!(dated_page.contains("so that order stays"), "{dated_page}");

    let bogus = home.join("not-a-tracker");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&bogus, "not a tracker\n").unwrap();
    let unread = search_at(&seat, &["search", "kiln", "schedule"], &bogus);
    let unread_out = String::from_utf8_lossy(&unread.stdout);
    assert!(unread.status.success(), "{unread_out}");
    assert!(unread_out.contains(SEAT_FIRST), "{unread_out}");
    assert!(
        !unread_out.contains("Closer rows come first"),
        "{unread_out}"
    );
}
