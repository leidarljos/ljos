//! `ljos mesh push` reads the pack on the export wait.
//! A missed read exits 1 and leaves `<lane>.jsonl` as it was.

ljos_test_boot::harness!();

use std::io::{Read, Write};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The busy push finishes inside `LJOS_EXPORT_WAIT` plus this margin.
/// The margin covers process start and scheduling.
/// The 200 ms probe counts inside the wait.
const EXPORT_WAIT_MARGIN: Duration = Duration::from_secs(3);

const TRACKER_LESSON: &str = "The tracker keeps the west kiln shelf.";
const PACK_LESSON: &str = "The pack keeps the east kiln shelf.";
const QUEUED_LESSON: &str = "The queue keeps the north kiln shelf.";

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

fn queue_lesson(seat: &Seat) {
    let dir = seat.home.join(".local/state/ljos");
    std::fs::create_dir_all(&dir).unwrap();
    let row = serde_json::json!({
        "issue": "",
        "text": QUEUED_LESSON,
        "workspace": "seat",
        "at": 1,
        "kind": "lesson",
        "seat": "ada",
    });
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(dir.join("note-queue.jsonl"), format!("{row}\n")).unwrap();
}

fn dead_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    port
}

fn lane(dest: &std::path::Path) -> std::path::PathBuf {
    dest.join("kiln.jsonl")
}

fn push_args(dest: &std::path::Path) -> Vec<String> {
    vec![
        "mesh".to_string(),
        "push".to_string(),
        "--seat".to_string(),
        "ada".to_string(),
        "--to".to_string(),
        dest.display().to_string(),
        "--lane".to_string(),
        "kiln".to_string(),
    ]
}

fn prior_lane(dest: &std::path::Path) -> Vec<u8> {
    std::fs::create_dir_all(dest).unwrap();
    let body = b"prior-lane\n".to_vec();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(lane(dest), &body).unwrap();
    body
}

enum Mode {
    Stall,
    StallThen { texts: Vec<String> },
    Answer { texts: Vec<String> },
    ListingFail,
}

struct Stub {
    url: String,
    stop: Arc<AtomicBool>,
    accepts: Arc<AtomicUsize>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl Stub {
    fn start(mode: Mode) -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let stop = Arc::new(AtomicBool::new(false));
        let accepts = Arc::new(AtomicUsize::new(0));
        let stop_flag = Arc::clone(&stop);
        let call_count = Arc::clone(&accepts);
        let join = std::thread::spawn(move || serve(listener, stop_flag, call_count, mode));
        Self {
            url,
            stop,
            accepts,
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
    mode: Mode,
) {
    let _ = listener.set_nonblocking(true);
    while !stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                let n = accepts.fetch_add(1, Ordering::Relaxed);
                let stop_flag = Arc::clone(&stop);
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

fn run_push(seat: &Seat, pack: &str, wait: &str, dest: &std::path::Path) -> std::process::Output {
    let args = push_args(dest);
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    seat.run(pack, wait, &refs)
}

fn assert_stopped(out: &std::process::Output, needle: &str) {
    let said = text(out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(out.stdout.is_empty(), "{said}");
    assert!(
        stderr.starts_with("Error: mesh: the push stopped:"),
        "{said}"
    );
    assert!(stderr.contains(needle), "{said}");
    assert!(stderr.contains("`PACKSET_URL=off`"), "{said}");
    assert!(stderr.contains("--lane kiln`"), "{said}");
}

mod mesh_push {
    use super::*;

    #[test]
    fn a_push_with_an_unreachable_pack_leaves_the_lane_unwritten() {
        let seat = Seat::new();
        plant(&seat);
        let port = dead_port();
        let url = format!("http://127.0.0.1:{port}");
        let kept = seat.root.path().join("kept");
        let before = prior_lane(&kept);
        let out = run_push(&seat, &url, "0", &kept);
        assert_stopped(&out, "the pack gave no answer in 0 s");
        assert_eq!(
            std::fs::read(lane(&kept)).unwrap(),
            before,
            "{}",
            text(&out)
        );
        let fresh = seat.root.path().join("fresh");
        let out = run_push(&seat, &url, "0", &fresh);
        assert_stopped(&out, "the pack gave no answer in 0 s");
        assert!(!fresh.exists(), "{}", text(&out));
    }

    /// The stop line quotes a directory and a lane that have a space.
    /// `sh` splits the command in that line back into the words the push was given.
    #[test]
    fn a_stopped_push_names_a_command_sh_reads_back() {
        let seat = Seat::new();
        plant(&seat);
        let port = dead_port();
        let url = format!("http://127.0.0.1:{port}");
        let dest = seat.root.path().join("hand off");
        let to = dest.display().to_string();
        let args = [
            "mesh",
            "push",
            "--seat",
            "ada",
            "--to",
            to.as_str(),
            "--lane",
            "kiln yard",
        ];
        let out = seat.run(&url, "0", &args);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(1), "{said}");
        assert!(!dest.exists(), "{said}");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains(" stays as it was, so run `ljos mesh push "),
            "{said}"
        );
        assert!(
            stderr.contains("`. `PACKSET_URL=off` pushes the tracker rows alone."),
            "{said}"
        );
        let command = stderr
            .split_once("so run `")
            .and_then(|(_, rest)| rest.split_once("`."))
            .map(|(command, _)| command.to_string())
            .unwrap_or_else(|| panic!("no command in the line: {said}"));
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let split = Command::new("/bin/sh")
            .arg("-c")
            .arg(format!(
                "for word in {command}; do printf '%s\\n' \"$word\"; done"
            ))
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .output()
            .expect("sh");
        let got: Vec<String> = String::from_utf8_lossy(&split.stdout)
            .lines()
            .map(str::to_string)
            .collect();
        let want: Vec<String> = std::iter::once("ljos")
            .chain(args.iter().copied())
            .map(str::to_string)
            .collect();
        assert!(
            split.status.success(),
            "{command}\n{said}\n{}",
            String::from_utf8_lossy(&split.stderr)
        );
        assert_eq!(got, want, "{command}\n{said}");
    }

    /// A lane with a slash is refused before the pack wait.
    #[test]
    fn a_lane_with_a_slash_fails_before_the_pack_wait() {
        let seat = Seat::new();
        plant(&seat);
        let stub = Stub::start(Mode::Stall);
        let dest = seat.root.path().join("slash");
        let to = dest.display().to_string();
        let args = [
            "mesh",
            "push",
            "--seat",
            "ada",
            "--to",
            to.as_str(),
            "--lane",
            "a/b",
        ];
        let started = Instant::now();
        let out = seat.run(&stub.url, "30", &args);
        let took = started.elapsed();
        let said = text(&out);
        assert_eq!(out.status.code(), Some(1), "{said}");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("is not a single name"), "{said}");
        assert!(!stderr.contains("the push stopped"), "{said}");
        assert!(!dest.exists(), "{said}");
        assert!(took < Duration::from_secs(10), "{took:?} {said}");
    }

    /// A lane with surrounding spaces is the trimmed name in the stop line.
    #[test]
    fn a_stopped_push_names_the_trimmed_lane() {
        let seat = Seat::new();
        plant(&seat);
        let port = dead_port();
        let url = format!("http://127.0.0.1:{port}");
        let dest = seat.root.path().join("trim");
        let to = dest.display().to_string();
        let args = [
            "mesh",
            "push",
            "--seat",
            "ada",
            "--to",
            to.as_str(),
            "--lane",
            " kiln ",
        ];
        let out = seat.run(&url, "0", &args);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(1), "{said}");
        let stderr = String::from_utf8_lossy(&out.stderr);
        let lane_file = dest.join("kiln.jsonl");
        assert!(stderr.contains(&lane_file.display().to_string()), "{said}");
        let command = stderr
            .split_once("so run `")
            .and_then(|(_, rest)| rest.split_once("`."))
            .map(|(command, _)| command.to_string())
            .unwrap_or_else(|| panic!("no command in the line: {said}"));
        assert!(command.ends_with("--lane kiln"), "{command}\n{said}");
        assert!(!dest.exists(), "{said}");
    }

    /// The stop line quotes a lane and a directory that carry shell specials.
    /// `sh` splits that command back into the words the push was given.
    #[test]
    fn a_stopped_push_quotes_shell_specials_sh_reads_back() {
        let seat = Seat::new();
        plant(&seat);
        let port = dead_port();
        let url = format!("http://127.0.0.1:{port}");
        let dest = seat.root.path().join("to'name\\dir");
        let to = dest.display().to_string();
        let lane = "-y'x\"z$q`w;s*a&b";
        // Clap reads a separate argument that starts with `-` as a flag.
        // `--lane=<name>` passes that name through.
        let lane_arg = format!("--lane={lane}");
        let args = [
            "mesh",
            "push",
            "--seat",
            "ada",
            "--to",
            to.as_str(),
            lane_arg.as_str(),
        ];
        let out = seat.run(&url, "0", &args);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(1), "{said}");
        assert!(!dest.exists(), "{said}");
        let stderr = String::from_utf8_lossy(&out.stderr);
        let command = stderr
            .split_once("so run `")
            .and_then(|(_, rest)| rest.split_once("`."))
            .map(|(command, _)| command.to_string())
            .unwrap_or_else(|| panic!("no command in the line: {said}"));
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let split = Command::new("/bin/sh")
            .arg("-c")
            .arg(format!(
                "for word in {command}; do printf '%s\\n' \"$word\"; done"
            ))
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .output()
            .expect("sh");
        assert!(
            split.status.success(),
            "{command}\n{said}\n{}",
            String::from_utf8_lossy(&split.stderr)
        );
        let got: Vec<String> = String::from_utf8_lossy(&split.stdout)
            .lines()
            .map(str::to_string)
            .collect();
        let want = [
            "ljos",
            "mesh",
            "push",
            "--seat",
            "ada",
            "--to",
            to.as_str(),
            "--lane",
            lane,
        ]
        .map(str::to_string);
        assert_eq!(got, want, "{command}\n{said}");
    }

    #[test]
    fn a_busy_pack_fails_a_push_inside_the_wait() {
        let seat = Seat::new();
        plant(&seat);
        let stub = Stub::start(Mode::Stall);
        let dest = seat.root.path().join("busy");
        let before = prior_lane(&dest);
        let started = Instant::now();
        let out = run_push(&seat, &stub.url, "1", &dest);
        let took = started.elapsed();
        assert_stopped(&out, "the pack gave no answer in 1 s");
        assert!(
            took < Duration::from_secs(1) + EXPORT_WAIT_MARGIN,
            "{took:?} {}",
            text(&out)
        );
        assert_eq!(
            std::fs::read(lane(&dest)).unwrap(),
            before,
            "{}",
            text(&out)
        );
        assert!(
            stub.accepts.load(Ordering::Relaxed) >= 2,
            "accepts {}",
            stub.accepts.load(Ordering::Relaxed)
        );
    }

    #[test]
    fn a_pack_that_answers_after_a_quiet_probe_is_pushed() {
        let seat = Seat::new();
        plant(&seat);
        let stub = Stub::start(Mode::StallThen {
            texts: vec![PACK_LESSON.to_string()],
        });
        let dest = seat.root.path().join("later");
        let out = run_push(&seat, &stub.url, "5", &dest);
        let said = text(&out);
        assert!(out.status.success(), "{said}");
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            stdout.contains(&format!("pushed 2 memories to {}", dest.display())),
            "{said}"
        );
        let body = std::fs::read_to_string(lane(&dest)).unwrap();
        assert!(body.contains(PACK_LESSON), "{body}");
        assert!(body.contains(TRACKER_LESSON), "{body}");
    }

    #[test]
    fn a_failed_listing_fails_a_push() {
        let seat = Seat::new();
        plant(&seat);
        let stub = Stub::start(Mode::ListingFail);
        let dest = seat.root.path().join("list");
        let before = prior_lane(&dest);
        let out = run_push(&seat, &stub.url, "0", &dest);
        assert_stopped(&out, "the pack listing failed in 0 s");
        assert_eq!(
            std::fs::read(lane(&dest)).unwrap(),
            before,
            "{}",
            text(&out)
        );
    }

    #[test]
    fn an_answering_pack_pushes_pack_and_tracker_rows() {
        let seat = Seat::new();
        plant(&seat);
        let stub = Stub::start(Mode::Answer {
            texts: vec![PACK_LESSON.to_string()],
        });
        let dest = seat.root.path().join("both");
        let out = run_push(&seat, &stub.url, "0", &dest);
        let said = text(&out);
        assert!(out.status.success(), "{said}");
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(stdout.contains("pushed 2 memories"), "{said}");
        let body = std::fs::read_to_string(lane(&dest)).unwrap();
        assert!(body.contains(PACK_LESSON), "{body}");
        assert!(body.contains(TRACKER_LESSON), "{body}");
    }

    #[test]
    fn an_off_pack_names_a_queued_lesson() {
        let seat = Seat::new();
        queue_lesson(&seat);
        let dest = seat.root.path().join("off");
        let out = run_push(&seat, "off", "0", &dest);
        let said = text(&out);
        assert!(out.status.success(), "{said}");
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(stdout.contains("1 lesson queued, not pushed"), "{said}");
        assert!(!stdout.contains("pushed 0 memories"), "{said}");
    }
}
