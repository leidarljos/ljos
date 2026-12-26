//! A busy pack keeps the lesson, and a later search indexes it once.
#![expect(clippy::disallowed_methods, reason = "the test drives a stub pack")]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const LESSON: &str = "The kiln door stays shut until the shelf is cold.";

ljos_test_boot::harness!();

struct Stub {
    url: String,
    /// `false` answers every write with 503.
    free: Arc<AtomicBool>,
    stored: Arc<AtomicUsize>,
    posts: Arc<Mutex<Vec<String>>>,
}

fn stub(retry_after: bool) -> Stub {
    stub_mode(retry_after, false, Vec::new(), false)
}

fn stub_open(retry_after: bool, open: bool) -> Stub {
    stub_mode(retry_after, open, Vec::new(), false)
}

fn stub_seeded(retry_after: bool, open: bool, seed: Vec<serde_json::Value>) -> Stub {
    stub_mode(retry_after, open, seed, false)
}

/// Answers 200 with the atom already stored for the same text, kind and
/// set, and does not store another.
fn stub_merge() -> Stub {
    stub_mode(false, true, Vec::new(), true)
}

fn stub_mode(retry_after: bool, open: bool, seed: Vec<serde_json::Value>, merge: bool) -> Stub {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let free = Arc::new(AtomicBool::new(open));
    let stored = Arc::new(AtomicUsize::new(0));
    let posts = Arc::new(Mutex::new(Vec::new()));
    let kept = Arc::new(Mutex::new(seed));
    let flag = Arc::clone(&free);
    let count = Arc::clone(&stored);
    let seen = Arc::clone(&posts);
    let saved = Arc::clone(&kept);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let _ = answer(stream, retry_after, merge, &flag, &count, &seen, &saved);
        }
    });
    Stub {
        url: format!("http://127.0.0.1:{port}"),
        free,
        stored,
        posts,
    }
}

fn same_text_kind_set(existing: &serde_json::Value, atom: &serde_json::Value) -> bool {
    existing["text"] == atom["text"]
        && existing["kind"] == atom["kind"]
        && existing["set"] == atom["set"]
}

fn answer(
    mut stream: std::net::TcpStream,
    retry_after: bool,
    merge: bool,
    free: &AtomicBool,
    stored: &AtomicUsize,
    posts: &Mutex<Vec<String>>,
    kept: &Mutex<Vec<serde_json::Value>>,
) -> std::io::Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut buf = [0_u8; 8192];
    let n = stream.read(&mut buf)?;
    let head = String::from_utf8_lossy(&buf[..n]);
    let line = head.lines().next().unwrap_or("");
    let mut parts = line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("").split('?').next().unwrap_or("");
    let posted = if method == "POST" && path == "/v1/atoms" {
        let posted = head
            .split_once("\r\n\r\n")
            .or_else(|| head.split_once("\n\n"))
            .map(|(_, posted)| posted)
            .unwrap_or("");
        posts.lock().expect("posts").push(posted.to_string());
        posted.to_string()
    } else {
        String::new()
    };
    let open = free.load(Ordering::SeqCst);
    let (status, extra, body) = if path == "/health" {
        let text = if open {
            "packsetd ok"
        } else {
            "packsetd ok, busy"
        };
        (200, "", text.to_string())
    } else if path == "/v1/atoms" && method == "POST" && !open {
        let extra = if retry_after {
            "Retry-After: 60\r\n"
        } else {
            ""
        };
        (
            503,
            extra,
            r#"{"error":"packsetd is busy: every worker is answering and the queue is full; try again"}"#
                .to_string(),
        )
    } else if path == "/v1/atoms" && method == "POST" {
        let mut atom: serde_json::Value = serde_json::from_str(&posted)
            .unwrap_or_else(|_| serde_json::json!({ "kind": "lesson", "text": posted }));
        let mut held = kept.lock().expect("kept");
        if merge {
            if let Some(existing) = held.iter().find(|row| same_text_kind_set(row, &atom)) {
                (200, "", existing.to_string())
            } else {
                let n = stored.fetch_add(1, Ordering::SeqCst);
                atom["id"] = serde_json::Value::String(format!("atom-kiln{:02}", n + 1));
                held.push(atom.clone());
                (200, "", atom.to_string())
            }
        } else {
            let n = stored.fetch_add(1, Ordering::SeqCst);
            atom["id"] = serde_json::Value::String(format!("atom-kiln{:02}", n + 1));
            held.push(atom.clone());
            (200, "", atom.to_string())
        }
    } else if path == "/v1/atoms" {
        let atoms = kept.lock().expect("kept").clone();
        (200, "", serde_json::json!({ "atoms": atoms }).to_string())
    } else if path == "/v1/search" {
        (200, "", r#"{"hits":[],"rank":"relevance"}"#.to_string())
    } else if path == "/v1/status" {
        (
            200,
            "",
            r#"{"embedder":{"state":"answering","available":true}}"#.to_string(),
        )
    } else {
        (200, "", "{}".to_string())
    };
    let bytes = body.into_bytes();
    write!(
        stream,
        "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nContent-Type: application/json\r\n{extra}Connection: close\r\n\r\n",
        bytes.len()
    )?;
    stream.write_all(&bytes)
}

fn run(url: &str, home: &Path, wait: &str, args: &[&str]) -> (std::process::Output, Duration) {
    run_seat(url, home, wait, "ada", args)
}

fn run_seat(
    url: &str,
    home: &Path,
    wait: &str,
    seat: &str,
    args: &[&str],
) -> (std::process::Output, Duration) {
    let state = home.join(".local/state");
    let config = home.join(".config");
    let started = Instant::now();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(args)
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", &config)
        .env("XDG_STATE_HOME", &state)
        .env("LJOS_SEAT", seat)
        .env("LJOS_TRACKER_GIT", "off")
        .env("LJOS_HOOKD", "off")
        .env("PACKSET_AUTH", "off")
        .env("PACKSET_URL", url)
        .env("PACKSET_WORKSPACE", "seat")
        .env("LJOS_SEARCH_BUSY_WAIT", wait)
        .env("LJOS_SEARCH_WAIT", "0")
        .env("LJOS_SEARCH_WARMUP_WAIT", "0")
        .env("NO_COLOR", "1")
        .output()
        .expect("ljos");
    (out, started.elapsed())
}

fn queue(home: &Path) -> String {
    let path = home.join(".local/state/ljos/note-queue.jsonl");
    std::fs::read_to_string(&path).unwrap_or_default()
}

fn queue_rows(home: &Path) -> Vec<serde_json::Value> {
    queue(home)
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).unwrap_or_default())
        .collect()
}

fn assert_one_transient_row(home: &Path, lesson: &str) {
    let rows = queue_rows(home);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0]["text"].as_str(), Some(lesson));
    assert_eq!(rows[0]["persona"].as_str(), Some("kilnkeeper"));
    assert_eq!(rows[0]["transient"].as_bool(), Some(true));
}

#[test]
fn a_busy_pack_keeps_the_lesson_and_indexes_it_once() {
    let root = tempfile::tempdir().expect("temp");
    let home = root.path().join("home");
    std::fs::create_dir_all(&home).expect("home");
    let pack = stub(false);
    let (out, took) = run(&pack.url, &home, "0", &["remember", LESSON]);
    let said = format!(
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{said}");
    assert!(took < Duration::from_millis(800), "{took:?} {said}");
    assert!(
        String::from_utf8_lossy(&out.stdout).contains(ljos_cli::REMEMBER_INDEX_WAITS_LINE),
        "{said}"
    );
    let saved = queue(&home);
    assert!(saved.contains(LESSON), "{saved}");
    assert_eq!(pack.stored.load(Ordering::SeqCst), 0, "{said}");
    pack.free.store(true, Ordering::SeqCst);
    let (search, _) = run(&pack.url, &home, "0", &["search", "kiln"]);
    assert!(
        search.status.success(),
        "{}",
        String::from_utf8_lossy(&search.stderr)
    );
    assert_eq!(pack.stored.load(Ordering::SeqCst), 1, "first drain");
    let (again, _) = run(&pack.url, &home, "0", &["search", "kiln"]);
    assert!(
        again.status.success(),
        "{}",
        String::from_utf8_lossy(&again.stderr)
    );
    assert_eq!(
        pack.stored.load(Ordering::SeqCst),
        1,
        "second drain stored again"
    );
    let path = home.join(".local/state/ljos/note-queue.jsonl");
    std::fs::write(&path, &saved).expect("restore the spool");
    let (third, _) = run(&pack.url, &home, "0", &["search", "kiln"]);
    assert!(
        third.status.success(),
        "{}",
        String::from_utf8_lossy(&third.stderr)
    );
    assert_eq!(
        pack.stored.load(Ordering::SeqCst),
        1,
        "a restored row stored again"
    );
}

#[test]
fn a_longer_busy_wait_is_honoured() {
    let root = tempfile::tempdir().expect("temp");
    let home = root.path().join("home");
    std::fs::create_dir_all(&home).expect("home");
    let pack = stub(true);
    let (out, took) = run(&pack.url, &home, "4", &["remember", LESSON]);
    let said = format!(
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{said}");
    assert!(took >= Duration::from_millis(3500), "{took:?} {said}");
    assert!(took < Duration::from_secs(8), "{took:?} {said}");
    assert!(queue(&home).contains(LESSON), "{said}");
    assert_eq!(pack.stored.load(Ordering::SeqCst), 0);
}

/// A busy `--transient --as` drains with the persona and horizon an idle
/// remember stores.
#[test]
fn a_busy_transient_persona_drains_like_an_idle_remember() {
    let lesson = "The shelf is cold before the door opens.";
    let args = ["remember", "--transient", "--as", "kilnkeeper", lesson];
    let idle_root = tempfile::tempdir().expect("temp");
    let idle_home = idle_root.path().join("home");
    std::fs::create_dir_all(&idle_home).expect("home");
    let idle = stub_open(false, true);
    let (idle_out, _) = run(&idle.url, &idle_home, "0", &args);
    let idle_said = format!(
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&idle_out.stdout),
        String::from_utf8_lossy(&idle_out.stderr)
    );
    assert!(idle_out.status.success(), "{idle_said}");
    let idle_post = idle
        .posts
        .lock()
        .expect("posts")
        .last()
        .cloned()
        .unwrap_or_default();

    let root = tempfile::tempdir().expect("temp");
    let home = root.path().join("home");
    std::fs::create_dir_all(&home).expect("home");
    let pack = stub(false);
    let (out, _) = run(&pack.url, &home, "0", &args);
    let said = format!(
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{said}");
    assert_one_transient_row(&home, lesson);
    pack.posts.lock().expect("posts").clear();
    pack.free.store(true, Ordering::SeqCst);
    let (search, _) = run(&pack.url, &home, "0", &["search", "shelf"]);
    assert!(
        search.status.success(),
        "{}",
        String::from_utf8_lossy(&search.stderr)
    );
    let posts = pack.posts.lock().expect("posts").clone();
    assert_eq!(posts.len(), 1, "one drain post: {posts:?}");
    let drained = posts.last().cloned().unwrap_or_default();
    let idle_tags = tag_set(&idle_post);
    let drained_tags = tag_set(&drained);
    assert_eq!(
        drained_tags, idle_tags,
        "idle:\n{idle_post}\ndrained:\n{drained}"
    );
    assert!(
        drained_tags.0.iter().any(|tag| tag == "persona:kilnkeeper"),
        "{drained}"
    );
    assert!(
        drained_tags.0.iter().any(|tag| tag == "horizon:transient"),
        "{drained}"
    );

    let absent_root = tempfile::tempdir().expect("temp");
    let absent_home = absent_root.path().join("home");
    std::fs::create_dir_all(&absent_home).expect("home");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    drop(listener);
    let absent_url = format!("http://127.0.0.1:{port}");
    let (absent_out, _) = run(&absent_url, &absent_home, "0", &args);
    let absent_said = format!(
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&absent_out.stdout),
        String::from_utf8_lossy(&absent_out.stderr)
    );
    assert!(absent_out.status.success(), "{absent_said}");
    assert_one_transient_row(&absent_home, lesson);
    let open = stub_open(false, true);
    let (again, _) = run(&open.url, &absent_home, "0", &["search", "shelf"]);
    assert!(
        again.status.success(),
        "{}",
        String::from_utf8_lossy(&again.stderr)
    );
    let absent_posts = open.posts.lock().expect("posts").clone();
    assert_eq!(absent_posts.len(), 1, "{absent_posts:?}");
    let absent_drained = absent_posts.last().cloned().unwrap_or_default();
    let absent_tags = tag_set(&absent_drained);
    assert_eq!(
        absent_tags, idle_tags,
        "idle:\n{idle_post}\nabsent drain:\n{absent_drained}"
    );
    assert!(
        absent_tags.0.iter().any(|tag| tag == "persona:kilnkeeper"),
        "{absent_drained}"
    );
    assert!(
        absent_tags.0.iter().any(|tag| tag == "horizon:transient"),
        "{absent_drained}"
    );
}

/// The same text for two seats is two lessons, and each one is posted.
#[test]
fn two_seats_with_the_same_text_each_post() {
    let lesson = "The glaze stays matte until the kiln is cold.";
    let root = tempfile::tempdir().expect("temp");
    let home = root.path().join("home");
    std::fs::create_dir_all(&home).expect("home");
    let pack = stub(false);
    let (ada, _) = run_seat(&pack.url, &home, "0", "ada", &["remember", lesson]);
    let ada_said = format!(
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&ada.stdout),
        String::from_utf8_lossy(&ada.stderr)
    );
    assert!(ada.status.success(), "{ada_said}");
    let (bea, _) = run_seat(
        &pack.url,
        &home,
        "0",
        "bea",
        &["remember", "--transient", "--as", "kilnkeeper", lesson],
    );
    let bea_said = format!(
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&bea.stdout),
        String::from_utf8_lossy(&bea.stderr)
    );
    assert!(bea.status.success(), "{bea_said}");
    let rows = queue_rows(&home);
    assert_eq!(rows.len(), 2, "{rows:?}");
    pack.posts.lock().expect("posts").clear();
    pack.free.store(true, Ordering::SeqCst);
    let (search, _) = run(&pack.url, &home, "0", &["search", "glaze"]);
    assert!(
        search.status.success(),
        "{}",
        String::from_utf8_lossy(&search.stderr)
    );
    let posts = pack.posts.lock().expect("posts").clone();
    assert_eq!(
        posts.len(),
        2,
        "posts:\n{posts:?}\nqueue:\n{}",
        queue(&home)
    );
    let ada_post = posts
        .iter()
        .find(|body| body.contains("seat:ada"))
        .cloned()
        .unwrap_or_default();
    let bea_post = posts
        .iter()
        .find(|body| body.contains("seat:bea"))
        .cloned()
        .unwrap_or_default();
    assert!(
        ada_post.contains("horizon:standing"),
        "ada post:\n{ada_post}"
    );
    assert!(
        bea_post.contains("horizon:transient") && bea_post.contains("persona:kilnkeeper"),
        "bea post:\n{bea_post}"
    );
}

/// The pack already stores the text. A queued row with another persona
/// and horizon is still posted.
#[test]
fn a_stored_text_with_another_horizon_is_posted() {
    let lesson = "The cone bends when the kiln is hot.";
    let held = serde_json::json!({
        "id": "atom-000",
        "kind": "lesson",
        "text": lesson,
        "issue": "",
        "workspace": "seat",
        "entities": ["seat:ada", "horizon:standing"],
        "source": {"seat": "ada"},
    });
    let root = tempfile::tempdir().expect("temp");
    let home = root.path().join("home");
    std::fs::create_dir_all(&home).expect("home");
    let pack = stub_seeded(false, false, vec![held]);
    let (out, _) = run(
        &pack.url,
        &home,
        "0",
        &["remember", "--transient", "--as", "kilnkeeper", lesson],
    );
    let said = format!(
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{said}");
    assert!(
        String::from_utf8_lossy(&out.stdout).contains(ljos_cli::REMEMBER_INDEX_WAITS_LINE),
        "{said}"
    );
    assert_one_transient_row(&home, lesson);
    pack.posts.lock().expect("posts").clear();
    pack.free.store(true, Ordering::SeqCst);
    let (search, _) = run(&pack.url, &home, "0", &["search", "cone"]);
    let drained = format!(
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&search.stdout),
        String::from_utf8_lossy(&search.stderr)
    );
    assert!(search.status.success(), "{drained}");
    let posts = pack.posts.lock().expect("posts").clone();
    assert_eq!(posts.len(), 1, "posts:\n{posts:?}\n{drained}");
    let body = posts.last().cloned().unwrap_or_default();
    assert!(
        body.contains("persona:kilnkeeper") && body.contains("horizon:transient"),
        "{body}"
    );
    assert!(
        drained.contains("memory: sent 1 queued note(s):"),
        "{drained}"
    );
    assert!(
        !drained.contains("atom-000"),
        "the stored copy was treated as this row:\n{drained}"
    );
}

/// A busy or absent remember keeps `--valid-from` and `--valid-to`, and
/// the drain posts the same window an idle remember stores.
#[test]
fn a_validity_window_survives_busy_and_not_answering() {
    let lesson = "The glaze is sound from January through June.";
    let args = [
        "remember",
        "--valid-from",
        "2026-01-01",
        "--valid-to",
        "2026-06-30",
        lesson,
    ];
    let idle_root = tempfile::tempdir().expect("temp");
    let idle_home = idle_root.path().join("home");
    std::fs::create_dir_all(&idle_home).expect("home");
    let idle = stub_open(false, true);
    let (idle_out, _) = run(&idle.url, &idle_home, "0", &args);
    let idle_said = format!(
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&idle_out.stdout),
        String::from_utf8_lossy(&idle_out.stderr)
    );
    assert!(idle_out.status.success(), "{idle_said}");
    let idle_post = idle
        .posts
        .lock()
        .expect("posts")
        .last()
        .cloned()
        .unwrap_or_default();
    let idle_tags = tag_set(&idle_post);
    assert!(
        idle_tags.0.iter().any(|tag| tag == "valid_from:2026-01-01")
            && idle_tags.0.iter().any(|tag| tag == "valid_to:2026-06-30"),
        "idle post dropped the window:\n{idle_post}"
    );

    let root = tempfile::tempdir().expect("temp");
    let home = root.path().join("home");
    std::fs::create_dir_all(&home).expect("home");
    let pack = stub(false);
    let (out, _) = run(&pack.url, &home, "0", &args);
    let said = format!(
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{said}");
    let saved = queue(&home);
    assert!(
        saved.contains("valid_from:2026-01-01") && saved.contains("valid_to:2026-06-30"),
        "busy spool dropped the window:\n{saved}"
    );
    pack.posts.lock().expect("posts").clear();
    pack.free.store(true, Ordering::SeqCst);
    let (search, _) = run(&pack.url, &home, "0", &["search", "glaze"]);
    assert!(
        search.status.success(),
        "{}",
        String::from_utf8_lossy(&search.stderr)
    );
    let posts = pack.posts.lock().expect("posts").clone();
    assert_eq!(posts.len(), 1, "one drain post: {posts:?}");
    let drained = posts.last().cloned().unwrap_or_default();
    let drained_tags = tag_set(&drained);
    assert_eq!(
        drained_tags, idle_tags,
        "queue:\n{saved}\nidle:\n{idle_post}\ndrained:\n{drained}"
    );

    let absent_root = tempfile::tempdir().expect("temp");
    let absent_home = absent_root.path().join("home");
    std::fs::create_dir_all(&absent_home).expect("home");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    drop(listener);
    let absent_url = format!("http://127.0.0.1:{port}");
    let (absent_out, _) = run(&absent_url, &absent_home, "0", &args);
    let absent_said = format!(
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&absent_out.stdout),
        String::from_utf8_lossy(&absent_out.stderr)
    );
    assert!(absent_out.status.success(), "{absent_said}");
    let absent_saved = queue(&absent_home);
    assert!(
        absent_saved.contains("valid_from:2026-01-01")
            && absent_saved.contains("valid_to:2026-06-30"),
        "absent spool dropped the window:\n{absent_saved}"
    );
    let open = stub_open(false, true);
    let (again, _) = run(&open.url, &absent_home, "0", &["search", "glaze"]);
    assert!(
        again.status.success(),
        "{}",
        String::from_utf8_lossy(&again.stderr)
    );
    let absent_posts = open.posts.lock().expect("posts").clone();
    assert_eq!(absent_posts.len(), 1, "{absent_posts:?}");
    let absent_drained = absent_posts.last().cloned().unwrap_or_default();
    let absent_tags = tag_set(&absent_drained);
    assert_eq!(
        absent_tags, idle_tags,
        "queue:\n{absent_saved}\nidle:\n{idle_post}\nabsent drain:\n{absent_drained}"
    );
}

fn queued_variant(
    text: &str,
    seat: &str,
    home: &str,
    transient: bool,
    supersedes: &[&str],
) -> String {
    let mut row = serde_json::json!({
        "issue": "",
        "text": text,
        "workspace": "seat",
        "at": 1,
        "kind": "lesson",
        "seat": seat,
        "home": home,
    });
    if transient {
        row["transient"] = serde_json::json!(true);
    }
    if !supersedes.is_empty() {
        row["supersedes"] = serde_json::json!(supersedes);
    }
    row.to_string()
}

/// Eight queued rows share two texts. A writer that returns the atom it
/// already has for that text, kind and set must not clear a row whose
/// seat, home, horizon or supersedes differ.
#[test]
fn a_merged_post_does_not_drop_a_different_row() {
    let first = "The shelf cools before the door opens.";
    let second = "The cone bends when the shelf is hot.";
    let mut lines = Vec::new();
    for text in [first, second] {
        lines.push(queued_variant(text, "ada", "/mem/a", false, &[]));
        lines.push(queued_variant(text, "bea", "/mem/a", false, &[]));
        lines.push(queued_variant(text, "ada", "/mem/b", true, &[]));
        lines.push(queued_variant(text, "ada", "/mem/a", false, &["atom-old"]));
    }
    assert_eq!(lines.len(), 8);
    let root = tempfile::tempdir().expect("temp");
    let home = root.path().join("home");
    let queue_dir = home.join(".local/state/ljos");
    std::fs::create_dir_all(&queue_dir).expect("state");
    std::fs::write(queue_dir.join("note-queue.jsonl"), lines.join("\n") + "\n").expect("queue");
    let pack = stub_merge();
    let (search, _) = run(&pack.url, &home, "0", &["search", "shelf"]);
    let said = format!(
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&search.stdout),
        String::from_utf8_lossy(&search.stderr)
    );
    assert!(search.status.success(), "{said}");
    let left = queue_rows(&home);
    assert_eq!(left.len(), 6, "queue:\n{}\n{said}", queue(&home));
    assert_eq!(pack.stored.load(Ordering::SeqCst), 2, "{said}");
    assert!(
        said.contains("sent 2 queued note"),
        "the two stored rows were not named:\n{said}"
    );
    assert!(
        !said.contains("sent 8 queued note"),
        "every row was reported sent:\n{said}"
    );
    assert!(
        said.contains("not this queued lesson"),
        "a different atom was treated as this row:\n{said}"
    );
}

fn tag_set(body: &str) -> (Vec<String>, String) {
    let value: serde_json::Value = serde_json::from_str(body).unwrap_or_default();
    let mut entities: Vec<String> = value["entities"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(|row| row.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    entities.sort();
    let set = value["set"].as_str().unwrap_or("").to_string();
    (entities, set)
}
