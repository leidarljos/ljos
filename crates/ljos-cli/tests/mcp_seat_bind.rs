//! One MCP process serves two seats.
//!
//! Each note commit names the seat that call passed.
//! Notes for two seats commit in either order.
//! A write with no `seat` argument and no stamped seat of its own is refused.
//! A read still runs. The runner's seat variables are not this process's seat.

ljos_test_boot::harness!();

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn script(dir: &Path, name: &str, body: &str) {
    let path = dir.join(name);
    ljos_cli::install_executable(&path, body).unwrap();
}

/// Quote `text` for a POSIX shell: single quotes, with each `'` written as `'\''`.
fn sh_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// A fake `vissue` for PATH. `note ISSUE TEXT` appends `- TEXT` to `board`.
/// It takes the exclusive flock on `<board>.lock` first, as the real writers do,
/// so a note and a seat line never write the board together.
/// When the lock is held it creates the file named by `FAKE_VISSUE_WAITING`, if set,
/// and then waits for the lock.
fn fake_vissue_script(board: &Path) -> String {
    format!(
        r##"#!/bin/sh
if [ "$1" = note ]; then
  exec python3 -c 'import fcntl, os, sys
lock = open(sys.argv[1] + ".lock", "a")
try:
    fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
except BlockingIOError:
    mark = os.environ.get("FAKE_VISSUE_WAITING")
    if mark:
        open(mark, "w").close()
    fcntl.flock(lock, fcntl.LOCK_EX)
out = open(sys.argv[1], "a")
out.write("- " + sys.argv[2] + "\n")
out.close()
' {} "$3"
fi
exit 0
"##,
        sh_quote(&board.to_string_lossy())
    )
}

/// Take an exclusive flock on `file`, and retry when a signal interrupts the call.
fn flock_exclusive(file: &std::fs::File) {
    use std::os::unix::io::AsRawFd as _;
    loop {
        // SAFETY: flock on a descriptor that `file` owns for the whole call.
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) } == 0 {
            return;
        }
        let err = std::io::Error::last_os_error();
        assert_eq!(err.kind(), std::io::ErrorKind::Interrupted, "flock: {err}");
    }
}

/// How long a test waits for the fake vissue before it kills the fake.
const FAKE_WAIT: Duration = Duration::from_secs(30);

/// Wait for the fake, and kill it and fail if it outlives [`FAKE_WAIT`].
fn wait_or_kill(child: &mut std::process::Child) -> std::process::ExitStatus {
    let deadline = Instant::now() + FAKE_WAIT;
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        if Instant::now() >= deadline {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("the fake did not finish after the lock was released");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn git(root: &Path, config: &Path, args: &[&str]) -> String {
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("git")
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .arg("-C")
        .arg(root)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", config)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn two_seats_keep_their_notes_and_a_seatless_write_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let tracker = root.path().join("tracker");
    let bin = root.path().join("bin");
    let run = root.path().join("run");
    std::fs::create_dir_all(home.join(".config")).unwrap();
    std::fs::create_dir_all(tracker.join("Software/probe")).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(&run).unwrap();
    let issues = tracker.join("Software/probe/issues.org");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        &issues,
        "* TODO [#C] Probe\n:PROPERTIES:\n:ID:         probe-a1b2\n:END:\n",
    )
    .unwrap();
    script(&bin, "vissue", &fake_vissue_script(&issues));
    script(&bin, "claimdag", "#!/bin/sh\nexit 1\n");
    #[expect(
        clippy::disallowed_methods,
        reason = "links a path that is not a git hook"
    )]
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_ljos"), bin.join("ljos")).unwrap();
    let gitconfig = root.path().join("gitconfig");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&gitconfig, "[core]\n\thooksPath = /dev/null\n").unwrap();
    git(&tracker, &gitconfig, &["init", "-q"]);
    git(
        &tracker,
        &gitconfig,
        &["config", "user.name", "Ada Example"],
    );
    git(
        &tracker,
        &gitconfig,
        &["config", "user.email", "ada@example.invalid"],
    );
    git(
        &tracker,
        &gitconfig,
        &["config", "core.hooksPath", "/dev/null"],
    );
    git(&tracker, &gitconfig, &["add", "."]);
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let seeded = Command::new("git")
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .arg("-C")
        .arg(&tracker)
        .args(["commit", "-q", "-m", "seed"])
        .env("GIT_CONFIG_GLOBAL", &gitconfig)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "Ada Example")
        .env("GIT_AUTHOR_EMAIL", "ada@example.invalid")
        .env("GIT_COMMITTER_NAME", "Ada Example")
        .env("GIT_COMMITTER_EMAIL", "ada@example.invalid")
        .output()
        .unwrap();
    assert!(
        seeded.status.success(),
        "seed: {}",
        String::from_utf8_lossy(&seeded.stderr)
    );

    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut child = Command::new(env!("CARGO_BIN_EXE_ljos-mcp"))
        .current_dir(&tracker)
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .env("XDG_RUNTIME_DIR", &run)
        .env("VISSUE_ROOT", &tracker)
        .env("ISSUE_ROOT", &tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_SEAT", "hlebot")
        .env("LJOS_TRACKER_GIT", "commit")
        // Each note's own commit names its seat.
        .env("LJOS_TRACKER_BATCH_SECS", "0")
        .env("PACKSET_URL", "off")
        .env("LJOS_ASK_PACK", "off")
        .env("LJOS_SYNC_HOST", "runner")
        .env("GIT_CONFIG_GLOBAL", &gitconfig)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(60));
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let _ = Command::new("kill").arg(pid.to_string()).status();
    });
    let note = |id: u64, seat: Option<&str>, text: &str| {
        let mut arguments = serde_json::json!({"issue": "probe-a1b2", "text": text});
        if let Some(seat) = seat {
            arguments["seat"] = serde_json::Value::String(seat.to_string());
        }
        serde_json::json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{
            "name":"ljos_note","arguments": arguments
        }})
    };
    let lines = [
        serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "protocolVersion":"2025-06-18","capabilities":{},
            "clientInfo":{"name":"shared","version":"1"}}}),
        serde_json::json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        note(2, Some("gpridge-paper"), "paper one"),
        note(3, Some("hlebot"), "bot one"),
        note(4, Some("gpridge-paper"), "paper two"),
        note(5, None, "guessed"),
        serde_json::json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{
            "name":"ljos_guard_check","arguments":{"command":"printf ok"}}}),
        serde_json::json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{
        "name":"ljos_finish","arguments":{
            "seat":"gpridge-paper","issue":"probe-a1b2","lesson":"The probe held."
        }}}),
    ];
    let mut stdin = child.stdin.take().unwrap();
    for line in &lines {
        writeln!(stdin, "{line}").unwrap();
    }
    drop(stdin);
    let stdout = child.stdout.take().unwrap();
    let mut answers = std::collections::BTreeMap::new();
    for line in BufReader::new(stdout).lines() {
        let Ok(line) = line else { break };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        if let Some(id) = value["id"].as_u64() {
            answers.insert(id, value);
        }
    }
    let out = child.wait_with_output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!stderr.contains("panicked"), "{stderr}");
    let answer = |id: u64| {
        answers
            .get(&id)
            .unwrap_or_else(|| panic!("no answer {id}: {answers:?}\n{stderr}"))
            .clone()
    };
    let text = |value: &serde_json::Value| {
        value["result"]["content"]
            .as_array()
            .map(|blocks| {
                blocks
                    .iter()
                    .filter_map(|block| block["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default()
    };
    for id in [2, 3, 4] {
        let said = answer(id);
        assert_ne!(
            said["result"]["isError"], true,
            "note {id}: {said}\n{stderr}"
        );
    }
    let refused = answer(5);
    assert_eq!(refused["result"]["isError"], true, "{refused}");
    let refused_text = text(&refused);
    assert!(
        refused_text.contains("seat") && refused_text.lines().count() <= 3,
        "the refusal is not one line naming seat:\n{refused_text}"
    );
    assert!(
        !refused_text.contains("hlebot") && !refused_text.contains("gpridge-paper"),
        "a guessed seat was named:\n{refused_text}"
    );
    let guard = answer(6);
    assert_ne!(
        guard["result"]["isError"], true,
        "a read was refused: {guard}"
    );
    assert!(
        !text(&guard).contains("pass the seat argument"),
        "a read asked for seat: {guard}"
    );
    let finished = text(&answer(7));
    assert!(
        finished.contains("ticket probe-a1b2 was not closed:"),
        "finish did not say why the ticket stayed open:\n{finished}\n{stderr}"
    );
    assert_eq!(finished.matches("was not closed:").count(), 1, "{finished}");

    let subjects = git(&tracker, &gitconfig, &["log", "--reverse", "--format=%s"]);
    let notes: Vec<&str> = subjects
        .lines()
        .filter(|line| line.contains(" noted by "))
        .collect();
    // The two seats take separate lanes, so their notes commit in either order.
    let by = |seat: &str| {
        let want = format!("chore(issues): probe-a1b2 noted by {seat}");
        notes.iter().filter(|line| **line == want).count()
    };
    assert_eq!(notes.len(), 3, "subjects:\n{subjects}");
    assert_eq!(by("gpridge-paper"), 2, "subjects:\n{subjects}");
    assert_eq!(by("hlebot"), 1, "subjects:\n{subjects}");
    let board_text = std::fs::read_to_string(&issues).unwrap();
    assert!(board_text.contains("paper one"), "{board_text}");
    assert!(board_text.contains("bot one"), "{board_text}");
    // A rewrite of the board must keep every note line.
    // A missing line is a note the rewrite dropped.
    assert!(board_text.contains("paper two"), "{board_text}");
    assert!(!board_text.contains("guessed"), "{board_text}");
    let at = |note: &str| {
        board_text
            .find(note)
            .unwrap_or_else(|| panic!("{note} is not on the board:\n{board_text}"))
    };
    // One lane runs its notes in the order they were sent.
    assert!(
        at("paper one") < at("paper two"),
        "the notes of one seat left their order:\n{board_text}"
    );
}

/// A note from the fake `vissue` waits for the issues lock, as the real one does.
/// The real writers take an exclusive flock on `<board>.lock`.
/// The board sits in a directory whose name holds a single quote.
/// The fake reports that it waits by creating a file, so the test needs no sleep.
#[test]
fn the_fake_vissue_waits_for_the_issues_lock() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("o'brien");
    std::fs::create_dir(&dir).unwrap();
    let board = dir.join("issues.org");
    let waiting = root.path().join("waiting");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&board, "* TODO [#C] Probe\n").unwrap();
    script(root.path(), "vissue", &fake_vissue_script(&board));
    #[expect(
        clippy::disallowed_methods,
        reason = "opens a path that is not a git hook"
    )]
    let held = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("issues.org.lock"))
        .unwrap();
    flock_exclusive(&held);
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut child = Command::new(root.path().join("vissue"))
        .args(["note", "probe-a1b2", "waited"])
        .env("FAKE_VISSUE_WAITING", &waiting)
        .stdin(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + FAKE_WAIT;
    while !waiting.exists() {
        let early = child.try_wait().unwrap();
        assert!(
            early.is_none(),
            "the fake finished while the lock was held: {early:?}"
        );
        assert!(
            Instant::now() < deadline,
            "the fake did not report that it waits for the lock"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let early = child.try_wait().unwrap();
    let before = std::fs::read_to_string(&board).unwrap();
    drop(held);
    let status = wait_or_kill(&mut child);
    assert!(
        early.is_none(),
        "the fake finished while the lock was held: {early:?}"
    );
    assert_eq!(before, "* TODO [#C] Probe\n");
    assert!(status.success(), "{status:?}");
    assert_eq!(
        std::fs::read_to_string(&board).unwrap(),
        "* TODO [#C] Probe\n- waited\n"
    );
}
