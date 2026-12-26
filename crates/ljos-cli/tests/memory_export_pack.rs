//! A pack that misses the export probe fails the command.
//! `--tracker-only` is the opt-in that writes the tracker rows alone.

ljos_test_boot::harness!();

use std::io::{Read, Write};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The busy export finishes inside `LJOS_EXPORT_WAIT` plus this margin.
/// The margin covers process start and scheduling.
/// The 200 ms probe counts inside the wait.
const EXPORT_WAIT_MARGIN: Duration = Duration::from_secs(3);

/// A held file returns inside this bound while `LJOS_EXPORT_WAIT` is longer.
const HELD_RETURN_BOUND: Duration = Duration::from_secs(10);

const TRACKER_LESSON: &str = "The tracker keeps the west kiln shelf.";

struct Seat {
    root: tempfile::TempDir,
    home: std::path::PathBuf,
    tracker: std::path::PathBuf,
}

impl Seat {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("home");
        let tracker = root.path().join("tracker");
        std::fs::create_dir_all(home.join("tmp")).unwrap();
        std::fs::create_dir_all(&tracker).unwrap();
        Self {
            root,
            home,
            tracker,
        }
    }

    fn run(&self, pack: &str, wait: &str, args: &[&str]) -> std::process::Output {
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        return Command::new(env!("CARGO_BIN_EXE_ljos"))
            .args(args)
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("HOME", &self.home)
            .env("PATH", "/usr/bin:/bin")
            .env("LANG", "C.UTF-8")
            .env("TMPDIR", self.home.join("tmp"))
            .env("XDG_CONFIG_HOME", self.home.join(".config"))
            .env("XDG_DATA_HOME", self.home.join(".local/share"))
            .env("XDG_STATE_HOME", self.home.join(".local/state"))
            .env("XDG_CACHE_HOME", self.home.join(".cache"))
            .env("VISSUE_ROOT", &self.tracker)
            .env("LJOS_SEAT", "ada")
            .env("LJOS_TRACKER_GIT", "off")
            .env("LJOS_SYNC_HOST", "kiln")
            .env("LJOS_EXPORT_WAIT", wait)
            .env("PACKSET_URL", pack)
            .env("PACKSET_AUTH", "off")
            .env("PACKSET_WORKSPACE", "seat")
            .output()
            .expect("ljos");
    }
}

fn text(out: &std::process::Output) -> String {
    format!(
        "status {}\n{}{}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn plant(seat: &Seat) {
    let kept = seat.tracker.join(".ljos/memory/kept");
    std::fs::create_dir_all(&kept).unwrap();
    let row = serde_json::json!({
        "id": "local:west",
        "text": TRACKER_LESSON,
        "kind": "lesson",
        "entities": ["seat:ada"],
        "machine": "kiln",
        "seat": "ada",
    });
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        kept.join("west.json"),
        serde_json::to_vec_pretty(&row).unwrap(),
    )
    .unwrap();
}

fn copies(seat: &Seat) -> Vec<std::path::PathBuf> {
    let dir = seat.tracker.join(".ljos/memory/exports/ada");
    let mut paths = Vec::new();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return paths;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) == Some("jsonl") {
            paths.push(path);
        }
    }
    paths
}

fn dead_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    port
}

enum Mode {
    /// Accept and stay silent, the way a busy writer does.
    Stall,
    /// The first accept stays silent. Later accepts answer `texts`.
    StallThen { texts: Vec<String> },
    /// Answer status and list `texts`.
    Answer { texts: Vec<String> },
    /// Status answers. The listing returns 500.
    ListingFail,
    /// Status answers. The first `fails` listing reads return 500, then `texts`.
    ListingThen { fails: usize, texts: Vec<String> },
    /// Status answers at once. The listing sleeps `delay`, then lists `texts`.
    SlowListing { delay: Duration, texts: Vec<String> },
}

struct Stub {
    url: String,
    stop: Arc<AtomicBool>,
    accepts: Arc<AtomicUsize>,
    listings: Arc<AtomicUsize>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl Stub {
    fn start(mode: Mode) -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let stop = Arc::new(AtomicBool::new(false));
        let accepts = Arc::new(AtomicUsize::new(0));
        let listings = Arc::new(AtomicUsize::new(0));
        let stop_flag = Arc::clone(&stop);
        let call_count = Arc::clone(&accepts);
        let listing_count = Arc::clone(&listings);
        let join =
            std::thread::spawn(move || serve(listener, stop_flag, call_count, listing_count, mode));
        Self {
            url,
            stop,
            accepts,
            listings,
            join: Some(join),
        }
    }
}

impl Drop for Stub {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

fn serve(
    listener: std::net::TcpListener,
    stop: Arc<AtomicBool>,
    accepts: Arc<AtomicUsize>,
    listings: Arc<AtomicUsize>,
    mode: Mode,
) {
    let _ = listener.set_nonblocking(true);
    while !stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                let n = accepts.fetch_add(1, Ordering::Relaxed);
                let stop_flag = Arc::clone(&stop);
                let listing_count = Arc::clone(&listings);
                match &mode {
                    Mode::Stall => {
                        std::thread::spawn(move || hold(stream, &stop_flag));
                    }
                    Mode::StallThen { .. } if n == 0 => {
                        std::thread::spawn(move || hold(stream, &stop_flag));
                    }
                    Mode::StallThen { texts } => reply(stream, false, texts),
                    Mode::Answer { texts } => reply(stream, false, texts),
                    Mode::ListingFail => reply(stream, true, &[]),
                    Mode::ListingThen { fails, texts } => {
                        reply_listing(stream, texts, *fails, None, &listing_count, &stop_flag)
                    }
                    Mode::SlowListing { delay, texts } => {
                        reply_listing(stream, texts, 0, Some(*delay), &listing_count, &stop_flag)
                    }
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(_) => break,
        }
    }
}

fn hold(mut stream: std::net::TcpStream, stop: &AtomicBool) {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
    let mut buf = [0u8; 1024];
    let _ = stream.read(&mut buf);
    let mut waited = Duration::ZERO;
    while waited < Duration::from_secs(30) && !stop.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(50));
        waited += Duration::from_millis(50);
    }
}

fn read_request(stream: &mut std::net::TcpStream) -> String {
    let _ = stream.set_read_timeout(Some(Duration::from_millis(300)));
    let mut buf = Vec::new();
    let mut tmp = [0u8; 1024];
    loop {
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&tmp[..n]);
                if buf.windows(4).any(|w| w == b"\r\n\r\n") || buf.len() > 8192 {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    String::from_utf8_lossy(&buf).into_owned()
}

fn write_http(stream: &mut std::net::TcpStream, status: &str, body: &str) {
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes());
}

fn write_answer(
    stream: &mut std::net::TcpStream,
    req: &str,
    listing_fails: bool,
    texts: &[String],
) {
    if listing_fails && req.contains("GET /v1/atoms") {
        let resp =
            "HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
        let _ = stream.write_all(resp.as_bytes());
        return;
    }
    let body = if req.contains("GET /v1/status") || req.is_empty() {
        r#"{"last_write_ts":"2026-12-08T03:05:16Z"}"#.to_string()
    } else {
        let atoms: Vec<_> = texts
            .iter()
            .enumerate()
            .map(|(i, text)| {
                serde_json::json!({
                    "id": format!("pack-{i}"),
                    "kind": "lesson",
                    "text": text,
                    "origin": "agent-derived",
                })
            })
            .collect();
        serde_json::json!({ "atoms": atoms }).to_string()
    };
    write_http(stream, "200 OK", &body);
}

fn reply(mut stream: std::net::TcpStream, listing_fails: bool, texts: &[String]) {
    let req = read_request(&mut stream);
    write_answer(&mut stream, &req, listing_fails, texts);
}

/// `true` when the whole delay elapsed with `stop` still clear.
fn sleep_for(total: Duration, stop: &AtomicBool) -> bool {
    let step = Duration::from_millis(20);
    let mut waited = Duration::ZERO;
    while waited < total {
        if stop.load(Ordering::Relaxed) {
            return false;
        }
        let slice = step.min(total - waited);
        std::thread::sleep(slice);
        waited += slice;
    }
    !stop.load(Ordering::Relaxed)
}

fn reply_listing(
    mut stream: std::net::TcpStream,
    texts: &[String],
    listing_fails: usize,
    delay: Option<Duration>,
    listings: &AtomicUsize,
    stop: &AtomicBool,
) {
    let req = read_request(&mut stream);
    if req.contains("GET /v1/atoms") {
        let seen = listings.fetch_add(1, Ordering::Relaxed);
        if seen < listing_fails {
            let resp =
                "HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
            let _ = stream.write_all(resp.as_bytes());
            return;
        }
        if let Some(delay) = delay {
            if !sleep_for(delay, stop) {
                return;
            }
        }
    }
    write_answer(&mut stream, &req, false, texts);
}

fn plant_lesson(seat: &Seat, id: &str, text: &str) {
    let kept = seat.tracker.join(".ljos/memory/kept");
    std::fs::create_dir_all(&kept).unwrap();
    let row = serde_json::json!({
        "id": id,
        "text": text,
        "kind": "lesson",
        "entities": ["seat:ada"],
        "machine": "kiln",
        "seat": "ada",
    });
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        kept.join(format!("{id}.json")),
        serde_json::to_vec_pretty(&row).unwrap(),
    )
    .unwrap();
}

fn plant_copy(
    seat: &Seat,
    name: &str,
    machine: &str,
    seat_name: &str,
    exported_at: &str,
    lessons: &[String],
) {
    let dir = seat.tracker.join(".ljos/memory/exports/ada");
    std::fs::create_dir_all(&dir).unwrap();
    let mut lines = vec![serde_json::json!({
        "format": "ljos-memory-1",
        "record": "export",
        "machine": machine,
        "seat": seat_name,
        "exported_at": exported_at,
        "exporter_revision": "1.2.0",
    })
    .to_string()];
    for (i, text) in lessons.iter().enumerate() {
        lines.push(
            serde_json::json!({
                "format": "ljos-memory-1",
                "kind": "lesson",
                "text": text,
                "atom_id": format!("decoy-{name}-{i}"),
            })
            .to_string(),
        );
    }
    let mut body = lines.join("\n");
    body.push('\n');
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(dir.join(format!("{name}.jsonl")), body).unwrap();
}

fn fresh_miss(seat: &Seat, pack: &str, wait: &str) -> std::process::Output {
    let out = seat.root.path().join("fresh.jsonl");
    seat.run(
        pack,
        wait,
        &[
            "memory",
            "export",
            "--out",
            out.to_str().unwrap(),
            "--machine",
            "kiln",
        ],
    )
}

fn assert_unwritten(seat: &Seat, out: &std::process::Output, needle: &str, prior_copies: usize) {
    assert!(!out.status.success(), "{}", text(out));
    assert_eq!(out.status.code(), Some(1), "{}", text(out));
    let fresh = seat.root.path().join("fresh.jsonl");
    assert!(!fresh.exists(), "fresh export was written\n{}", text(out));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains(needle), "{err}");
    assert!(err.contains("`--tracker-only`"), "{err}");
    assert!(out.stdout.is_empty(), "{}", text(out));
    assert_eq!(
        copies(seat).len(),
        prior_copies,
        "exports changed: {:?}",
        copies(seat)
    );
    if prior_copies == 0 {
        assert!(!seat
            .tracker
            .join(".ljos/memory/exports/ada/watch.json")
            .exists());
    }
}

#[test]
fn an_unreachable_pack_leaves_a_fresh_export_unwritten() {
    let seat = Seat::new();
    plant(&seat);
    let port = dead_port();
    let url = format!("http://127.0.0.1:{port}");
    let out = fresh_miss(&seat, &url, "0");
    assert_unwritten(&seat, &out, "the pack gave no answer in 0 s", 0);
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("unknown"),
        "{}",
        text(&out)
    );
    let dash = seat.run(
        &url,
        "0",
        &["memory", "export", "--out", "-", "--machine", "kiln"],
    );
    assert_eq!(dash.status.code(), Some(1), "{}", text(&dash));
    assert!(dash.stdout.is_empty(), "{}", text(&dash));
    assert!(
        String::from_utf8_lossy(&dash.stderr).contains("the pack gave no answer in 0 s"),
        "{}",
        text(&dash)
    );
}

#[test]
fn a_busy_pack_fails_inside_the_wait() {
    let stub = Stub::start(Mode::Stall);
    let seat = Seat::new();
    plant(&seat);
    let started = Instant::now();
    let out = fresh_miss(&seat, &stub.url, "1");
    let took = started.elapsed();
    assert_unwritten(&seat, &out, "the pack gave no answer in 1 s", 0);
    assert!(
        took + Duration::from_millis(100) >= Duration::from_secs(1),
        "busy export took {took:?}"
    );
    assert!(
        took < Duration::from_secs(1) + EXPORT_WAIT_MARGIN,
        "busy export took {took:?}"
    );
}

#[test]
fn a_busy_export_names_the_pack_only_lesson_count() {
    let seat = Seat::new();
    plant(&seat);
    let two = vec![
        "The pack keeps the east kiln shelf.".to_string(),
        "The pack keeps the south kiln shelf.".to_string(),
    ];
    let answer = Stub::start(Mode::Answer { texts: two.clone() });
    let full = seat.root.path().join("full.jsonl");
    let wrote = seat.run(
        &answer.url,
        "2",
        &[
            "memory",
            "export",
            "--out",
            full.to_str().unwrap(),
            "--machine",
            "kiln",
        ],
    );
    assert!(wrote.status.success(), "{}", text(&wrote));
    let body = std::fs::read_to_string(&full).unwrap();
    assert!(body.contains(&two[0]), "{body}");
    assert!(body.contains(&two[1]), "{body}");
    drop(answer);
    let kept = copies(&seat).len();
    let watch = seat.tracker.join(".ljos/memory/exports/ada/watch.json");
    let watch_bytes = std::fs::read(&watch).ok();
    let busy = Stub::start(Mode::Stall);
    let missed = fresh_miss(&seat, &busy.url, "0");
    assert_unwritten(
        &seat,
        &missed,
        "held 2 lessons stored only in the pack",
        kept,
    );
    assert_eq!(std::fs::read(&watch).ok(), watch_bytes);
    drop(busy);
    std::thread::sleep(Duration::from_millis(1100));
    let five: Vec<String> = (0..5)
        .map(|n| format!("Pack shelf {n} stands alone in the east room."))
        .collect();
    let again = Stub::start(Mode::Answer {
        texts: five.clone(),
    });
    let second = seat.root.path().join("second.jsonl");
    let wrote = seat.run(
        &again.url,
        "2",
        &[
            "memory",
            "export",
            "--out",
            second.to_str().unwrap(),
            "--machine",
            "kiln",
        ],
    );
    assert!(wrote.status.success(), "{}", text(&wrote));
    drop(again);
    plant_copy(
        &seat,
        "foreign-machine",
        "other-host",
        "ada",
        "2099-01-01T00:00:00Z",
        &(0..8)
            .map(|n| format!("Foreign machine shelf {n} stands in the west room."))
            .collect::<Vec<_>>(),
    );
    plant_copy(
        &seat,
        "foreign-seat",
        "kiln",
        "other-seat",
        "2099-06-01T00:00:00Z",
        &(0..9)
            .map(|n| format!("Foreign seat shelf {n} stands in the west room."))
            .collect::<Vec<_>>(),
    );
    plant_copy(
        &seat,
        "unparsed-clock",
        "kiln",
        "ada",
        "9",
        &(0..7)
            .map(|n| format!("Unparsed clock shelf {n} stands in the west room."))
            .collect::<Vec<_>>(),
    );
    let kept = copies(&seat).len();
    let busy = Stub::start(Mode::Stall);
    let missed = fresh_miss(&seat, &busy.url, "0");
    assert_unwritten(
        &seat,
        &missed,
        "held 5 lessons stored only in the pack",
        kept,
    );
}

#[test]
fn tracker_only_skips_the_pack() {
    let pack_lesson = "The pack keeps a lesson the tracker lacks.";
    let stub = Stub::start(Mode::Answer {
        texts: vec![pack_lesson.to_string()],
    });
    let seat = Seat::new();
    plant(&seat);
    let out = seat.root.path().join("tracker.jsonl");
    let wrote = seat.run(
        &stub.url,
        "2",
        &[
            "memory",
            "export",
            "--tracker-only",
            "--out",
            out.to_str().unwrap(),
            "--machine",
            "kiln",
        ],
    );
    assert!(wrote.status.success(), "{}", text(&wrote));
    let said = String::from_utf8_lossy(&wrote.stdout);
    assert!(
        said.contains("tracker memories") && said.contains("(pack skipped)"),
        "{said}"
    );
    let body = std::fs::read_to_string(&out).unwrap();
    assert!(body.contains(TRACKER_LESSON), "{body}");
    assert!(!body.contains(pack_lesson), "{body}");
    assert_eq!(stub.accepts.load(Ordering::Relaxed), 0);
    let json_out = seat.root.path().join("tracker-json.jsonl");
    let json = seat.run(
        &stub.url,
        "2",
        &[
            "export",
            "--tracker-only",
            "--json",
            "--out",
            json_out.to_str().unwrap(),
            "--machine",
            "kiln",
        ],
    );
    assert!(json.status.success(), "{}", text(&json));
    let value: serde_json::Value =
        serde_json::from_str(&String::from_utf8_lossy(&json.stdout)).unwrap();
    assert_eq!(value["tracker_only"], serde_json::json!(true));
    assert_eq!(value["unchanged"], serde_json::json!(false));
    assert!(value["memories"].as_u64().unwrap() >= 1);
    assert_eq!(stub.accepts.load(Ordering::Relaxed), 0);
}

#[test]
fn a_pack_that_answers_after_a_quiet_probe_is_exported() {
    let pack_lesson = "The pack answers after the first quiet probe.";
    let stub = Stub::start(Mode::StallThen {
        texts: vec![pack_lesson.to_string()],
    });
    let seat = Seat::new();
    plant(&seat);
    let out = seat.root.path().join("recovered.jsonl");
    let started = Instant::now();
    let wrote = seat.run(
        &stub.url,
        "2",
        &[
            "memory",
            "export",
            "--out",
            out.to_str().unwrap(),
            "--machine",
            "kiln",
        ],
    );
    let took = started.elapsed();
    assert!(wrote.status.success(), "{}", text(&wrote));
    let body = std::fs::read_to_string(&out).unwrap();
    assert!(body.contains(pack_lesson), "{body}");
    assert!(body.contains(TRACKER_LESSON), "{body}");
    assert!(
        took < Duration::from_secs(2) + EXPORT_WAIT_MARGIN,
        "recovered export took {took:?}"
    );
    assert!(stub.accepts.load(Ordering::Relaxed) >= 2);
}

#[test]
fn a_failed_listing_leaves_a_fresh_export_unwritten() {
    let stub = Stub::start(Mode::ListingFail);
    let seat = Seat::new();
    plant(&seat);
    let out = fresh_miss(&seat, &stub.url, "0");
    assert_unwritten(&seat, &out, "the pack listing failed in 0 s", 0);
}

#[test]
fn a_failed_listing_is_read_again_inside_the_wait() {
    let pack_lesson = "The pack lists the shelf after the first failure.";
    let stub = Stub::start(Mode::ListingThen {
        fails: 1,
        texts: vec![pack_lesson.to_string()],
    });
    let seat = Seat::new();
    plant(&seat);
    let out = seat.root.path().join("listed.jsonl");
    let wrote = seat.run(
        &stub.url,
        "2",
        &[
            "memory",
            "export",
            "--out",
            out.to_str().unwrap(),
            "--machine",
            "kiln",
        ],
    );
    assert!(wrote.status.success(), "{}", text(&wrote));
    let body = std::fs::read_to_string(&out).unwrap();
    assert!(body.contains(pack_lesson), "{body}");
    assert!(body.contains(TRACKER_LESSON), "{body}");
    assert!(stub.listings.load(Ordering::Relaxed) >= 2);
}

fn held_export(seat: &Seat, url: &str, path: &std::path::Path, lessons: &[String]) {
    let wrote = seat.run(
        url,
        "2",
        &[
            "memory",
            "export",
            "--out",
            path.to_str().unwrap(),
            "--machine",
            "kiln",
        ],
    );
    assert!(wrote.status.success(), "{}", text(&wrote));
    let body = std::fs::read_to_string(path).unwrap();
    for lesson in lessons {
        assert!(body.contains(lesson), "{body}");
    }
    assert!(body.contains(TRACKER_LESSON), "{body}");
}

fn assert_held_unchanged(seat: &Seat, url: &str, path: &std::path::Path, before: &[u8]) {
    let started = Instant::now();
    let wrote = seat.run(
        url,
        "30",
        &[
            "memory",
            "export",
            "--out",
            path.to_str().unwrap(),
            "--machine",
            "kiln",
        ],
    );
    let took = started.elapsed();
    assert!(wrote.status.success(), "{}", text(&wrote));
    assert_eq!(std::fs::read(path).unwrap(), before);
    assert!(took < HELD_RETURN_BOUND, "held export took {took:?}");
}

fn assert_held_rows(seat: &Seat, url: &str, path: &std::path::Path, pack_lessons: &[String]) {
    let extra = "The tracker keeps the north kiln shelf.";
    let wrote = seat.run(
        url,
        "3",
        &[
            "memory",
            "export",
            "--out",
            path.to_str().unwrap(),
            "--machine",
            "kiln",
        ],
    );
    assert!(wrote.status.success(), "{}", text(&wrote));
    let body = std::fs::read_to_string(path).unwrap();
    for lesson in pack_lessons {
        assert!(body.contains(lesson), "{body}");
    }
    assert!(body.contains(TRACKER_LESSON), "{body}");
    assert!(body.contains(extra), "{body}");
}

#[test]
fn a_held_export_keeps_its_rows_when_the_pack_misses() {
    let pack_lessons = vec![
        "The pack keeps the east kiln shelf.".to_string(),
        "The pack keeps the south kiln shelf.".to_string(),
    ];
    let answer = Stub::start(Mode::Answer {
        texts: pack_lessons.clone(),
    });
    let seat = Seat::new();
    plant(&seat);
    let held = seat.root.path().join("held.jsonl");
    let held_list = seat.root.path().join("held-list.jsonl");
    held_export(&seat, &answer.url, &held, &pack_lessons);
    held_export(&seat, &answer.url, &held_list, &pack_lessons);
    drop(answer);
    let held_bytes = std::fs::read(&held).unwrap();
    let list_bytes = std::fs::read(&held_list).unwrap();
    let dead = format!("http://127.0.0.1:{}", dead_port());
    assert_held_unchanged(&seat, &dead, &held, &held_bytes);
    let listing = Stub::start(Mode::ListingFail);
    assert_held_unchanged(&seat, &listing.url, &held_list, &list_bytes);
    drop(listing);
    plant_lesson(&seat, "north", "The tracker keeps the north kiln shelf.");
    let dead = format!("http://127.0.0.1:{}", dead_port());
    assert_held_rows(&seat, &dead, &held, &pack_lessons);
    let listing = Stub::start(Mode::ListingFail);
    assert_held_rows(&seat, &listing.url, &held_list, &pack_lessons);
}

/// A held export stays put when `LJOS_EXPORT_WAIT` overflows the clock.
#[test]
fn a_held_export_with_a_wait_past_the_clock_stays() {
    let pack_lessons = vec!["The pack keeps the east kiln shelf.".to_string()];
    let answer = Stub::start(Mode::Answer {
        texts: pack_lessons.clone(),
    });
    let seat = Seat::new();
    plant(&seat);
    let held = seat.root.path().join("held-max.jsonl");
    held_export(&seat, &answer.url, &held, &pack_lessons);
    let before = std::fs::read(&held).unwrap();
    drop(answer);
    let stub = Stub::start(Mode::Stall);
    let started = Instant::now();
    let wrote = seat.run(
        &stub.url,
        "18446744073709551615",
        &[
            "memory",
            "export",
            "--out",
            held.to_str().unwrap(),
            "--machine",
            "kiln",
        ],
    );
    let took = started.elapsed();
    let stderr = String::from_utf8_lossy(&wrote.stderr);
    assert!(wrote.status.success(), "{}", text(&wrote));
    assert_eq!(std::fs::read(&held).unwrap(), before);
    assert!(!stderr.contains("panicked"), "{stderr}");
    assert!(took < Duration::from_secs(10), "held export took {took:?}");
}

fn slow_export(wait: &str, delay: Duration) -> (std::process::Output, usize, Duration, String) {
    let pack_lesson = "The pack lists the shelf after a slow listing.";
    let stub = Stub::start(Mode::SlowListing {
        delay,
        texts: vec![pack_lesson.to_string()],
    });
    let seat = Seat::new();
    plant(&seat);
    let out = seat.root.path().join("slow.jsonl");
    let started = Instant::now();
    let wrote = seat.run(
        &stub.url,
        wait,
        &[
            "memory",
            "export",
            "--out",
            out.to_str().unwrap(),
            "--machine",
            "kiln",
        ],
    );
    let took = started.elapsed();
    let listings = stub.listings.load(Ordering::Relaxed);
    let body = std::fs::read_to_string(&out).unwrap_or_default();
    drop(stub);
    (wrote, listings, took, body)
}

#[test]
fn a_slow_listing_inside_the_wait_is_exported() {
    let (wrote, listings, took, body) = slow_export("3", Duration::from_millis(700));
    assert!(wrote.status.success(), "{}", text(&wrote));
    assert!(
        body.contains("The pack lists the shelf after a slow listing."),
        "{body}"
    );
    assert!(body.contains(TRACKER_LESSON), "{body}");
    assert_eq!(listings, 1);
    assert!(
        took < Duration::from_secs(3) + EXPORT_WAIT_MARGIN,
        "slow listing took {took:?}"
    );
}

#[test]
fn a_slow_listing_on_a_zero_wait_is_exported() {
    let (wrote, listings, _took, body) = slow_export("0", Duration::from_millis(700));
    assert!(wrote.status.success(), "{}", text(&wrote));
    assert!(
        body.contains("The pack lists the shelf after a slow listing."),
        "{body}"
    );
    assert!(body.contains(TRACKER_LESSON), "{body}");
    assert_eq!(listings, 1);
}

#[test]
fn a_listing_slower_than_the_wait_is_cut() {
    let seat = Seat::new();
    plant(&seat);
    let stub = Stub::start(Mode::SlowListing {
        delay: Duration::from_secs(5),
        texts: vec!["The pack lists this shelf too late.".to_string()],
    });
    let started = Instant::now();
    let out = fresh_miss(&seat, &stub.url, "1");
    let took = started.elapsed();
    assert_unwritten(&seat, &out, "the pack listing failed in 1 s", 0);
    assert!(
        took < Duration::from_secs(1) + EXPORT_WAIT_MARGIN,
        "cut listing took {took:?}"
    );
    assert!(took >= Duration::from_secs(1), "cut listing took {took:?}");
    assert_eq!(stub.listings.load(Ordering::Relaxed), 1);
    drop(stub);
}
