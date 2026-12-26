//! `ljos note` with no id notes on the issue this seat holds.
//!
//! An id `vissue create` mints still names the issue. A shorter hyphenated
//! word does not. With nothing held and no id, the command exits 1 and
//! names `ljos sitting ISSUE`. The tracker is not asked to note.
//! `ljos_note` with a blank issue and no hold is still stored unattached.

ljos_test_boot::harness!();
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn script(dir: &Path, name: &str, body: &str) {
    let path = dir.join(name);
    ljos_cli::install_executable(&path, body).unwrap();
}

struct Hab {
    dir: tempfile::TempDir,
}

impl Hab {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("calls.log");
        script(
            dir.path(),
            "vissue",
            &format!(
                "#!/bin/sh\nprintf '%s\\n' \"vissue $*\" >> '{}'\nexit 0\n",
                log.display()
            ),
        );
        script(dir.path(), "claimdag", "#!/bin/sh\nexit 1\n");
        #[expect(
            clippy::disallowed_methods,
            reason = "links a path that is not a git hook"
        )]
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_ljos"), dir.path().join("ljos")).unwrap();
        for name in ["home", "run"] {
            std::fs::create_dir_all(dir.path().join(name)).unwrap();
        }
        Self { dir }
    }

    /// A hold record this process's child can read: the seat line is
    /// `saddle`, and the pid is this test, which is the parent of `ljos`
    /// and of `ljos-mcp`.
    fn hold(&self, issue: &str) {
        let run = self.dir.path().join("run/ljos");
        std::fs::create_dir_all(&run).unwrap();
        let comm = std::fs::read_to_string("/proc/self/comm").unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            run.join("hold-sitting"),
            format!(
                "saddle\nsaddle\n{}\n{}\n2026-01-01T00:00:00Z\n{issue}\n-\n",
                std::process::id(),
                comm.trim()
            ),
        )
        .unwrap();
    }

    fn command(&self, bin: &str) -> Command {
        let path = format!("{}:/usr/bin:/bin", self.dir.path().display());
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut cmd = Command::new(bin);
        cmd.env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("PATH", &path)
            .env("HOME", self.dir.path().join("home"))
            .env(
                "XDG_CONFIG_HOME",
                self.dir.path().join("home").join(".config"),
            )
            .env(
                "XDG_STATE_HOME",
                self.dir.path().join("home").join(".state"),
            )
            .env("XDG_RUNTIME_DIR", self.dir.path().join("run"))
            .env("VISSUE_ROOT", self.dir.path().join("tracker"))
            .env("LJOS_SEAT", "saddle")
            .env("LJOS_TRACKER_GIT", "off")
            .env("PACKSET_TIMEOUT_MS", "2000")
            .env("PACKSET_URL", "off")
            .current_dir(self.dir.path());
        cmd
    }

    fn note(&self, args: &[&str]) -> std::process::Output {
        let mut cmd = self.command(env!("CARGO_BIN_EXE_ljos"));
        cmd.args(args);
        cmd.output().unwrap()
    }

    fn calls(&self) -> String {
        std::fs::read_to_string(self.dir.path().join("calls.log")).unwrap_or_default()
    }
}

/// A hold on `proj-aaaa` and a note with no id. The tracker is asked for
/// that issue, and stdout names it.
#[test]
fn a_note_with_no_id_goes_on_the_held_issue() {
    let hab = Hab::new();
    hab.hold("proj-aaaa");
    let out = hab.note(&["note", "the", "parser", "kept", "the", "hyphen"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "ljos note failed: {stdout}{stderr}");
    assert!(
        hab.calls()
            .contains("vissue note proj-aaaa the parser kept the hyphen"),
        "the note did not reach the held issue:\n{}",
        hab.calls()
    );
    assert!(
        stdout.contains("proj-aaaa"),
        "stdout did not name the issue that took the note:\n{stdout}"
    );
}

/// Two threads use the same parent process and leave the optional
/// conversation line empty. The holder tag identifies each sitting.
#[test]
fn a_shared_parent_cannot_select_another_threads_ticket() {
    let hab = Hab::new();
    let run = hab.dir.path().join("run/ljos");
    std::fs::create_dir_all(&run).unwrap();
    let pid = std::process::id();
    let comm = std::fs::read_to_string("/proc/self/comm").unwrap();
    let stamp = |thread: &str, issue: &str, day: u8| {
        let holder = ljos_cli::holder_for_session("saddle", thread);
        let path = run.join(format!("hold-{holder}"));
        ljos_cli::write_file(
            &path,
            format!(
                "{holder}\nsaddle\n{pid}\n{}\n2026-01-{day:02}T00:00:00Z\n{issue}\n-\n\n\n",
                comm.trim()
            ),
        )
        .unwrap();
        path
    };
    let first = "first-work-123";
    let second = "second-work-456";
    let mine = stamp(first, "proj-aaaa", 1);
    let other = stamp(second, "proj-bbbb", 2);
    let original = std::fs::read(&other).unwrap();
    let note = |thread: &str, text: &str| {
        hab.command(env!("CARGO_BIN_EXE_ljos"))
            .env("WORK_THREAD_ID", thread)
            .args(["note", text])
            .output()
            .unwrap()
    };
    for (thread, text, issue) in [
        (first, "first message", "proj-aaaa"),
        (second, "second message", "proj-bbbb"),
    ] {
        let out = note(thread, text);
        assert!(out.status.success(), "{out:?}");
        assert!(
            hab.calls()
                .lines()
                .any(|line| line == format!("vissue note {issue} {text}")),
            "{}",
            hab.calls()
        );
    }
    std::fs::remove_file(mine).unwrap();
    let out = note(first, "after release");
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains(ljos_cli::NO_OPEN_SITTING),
        "{out:?}"
    );
    assert_eq!(
        hab.calls()
            .lines()
            .filter(|line| line.starts_with("vissue note "))
            .count(),
        2
    );
    assert_eq!(std::fs::read(other).unwrap(), original);
}

/// The same hold, and a first word that is an id. The note goes on that
/// id, not on the hold.
#[test]
fn an_id_shaped_first_word_selects_that_issue() {
    let hab = Hab::new();
    hab.hold("proj-aaaa");
    let out = hab.note(&["note", "proj-bbbb", "some", "text"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "ljos note failed: {stdout}{stderr}");
    assert!(
        hab.calls().contains("vissue note proj-bbbb some text"),
        "the named id was not the one noted:\n{}",
        hab.calls()
    );
    assert!(
        !hab.calls().contains("vissue note proj-aaaa"),
        "the hold took a note that named another id:\n{}",
        hab.calls()
    );
}

/// `ljos-hud` is a hyphenated word, three letters after the dash. `vissue
/// create` mints four. The whole line is the note on the hold.
#[test]
fn a_hyphenated_word_shorter_than_a_minted_id_stays_text() {
    let hab = Hab::new();
    hab.hold("proj-aaaa");
    let out = hab.note(&["note", "ljos-hud", "kept", "the", "hyphen"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "ljos note failed: {stdout}{stderr}");
    assert!(
        hab.calls()
            .contains("vissue note proj-aaaa ljos-hud kept the hyphen"),
        "ljos-hud was taken for an id:\n{}",
        hab.calls()
    );
    assert!(
        stdout.contains("proj-aaaa"),
        "stdout did not name the held issue:\n{stdout}"
    );
}

/// A `vissue` that logs each argument on its own line as `[ARG]`, so the
/// test sees where one word ends. Returns the log.
fn argv_vissue(hab: &Hab) -> std::path::PathBuf {
    let log = hab.dir.path().join("argv.log");
    script(
        hab.dir.path(),
        "vissue",
        &format!(
            "#!/bin/sh\nfor a in \"$@\"; do printf '[%s]\\n' \"$a\"; done >> '{}'\nexit 0\n",
            log.display()
        ),
    );
    log
}

/// The same hold, and a `--` that is a word of the note. clap takes the
/// first `--`; the second is text and stays in the note on the hold.
#[test]
fn a_separator_word_stays_in_a_note_on_the_held_issue() {
    let hab = Hab::new();
    hab.hold("proj-aaaa");
    let log = argv_vissue(&hab);
    let out = hab.note(&["note", "ljos-hud", "--", "--", "hello"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "ljos note failed: {stdout}{stderr}");
    let argv = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        argv.contains("[note]\n[proj-aaaa]\n[ljos-hud -- hello]\n"),
        "the note on the hold lost its `--`:\n{argv}"
    );
}

/// The same hold, and a note that is only the word `--`. It goes on the
/// hold after a `--` of its own, so vissue keeps it as text.
#[test]
fn a_note_that_is_the_separator_goes_on_the_held_issue() {
    let hab = Hab::new();
    hab.hold("proj-aaaa");
    let log = argv_vissue(&hab);
    let out = hab.note(&["note", "--", "--"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "ljos note failed: {stdout}{stderr}");
    let argv = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        argv.contains("[note]\n[proj-aaaa]\n[--]\n[--]\n"),
        "the `--` note did not reach the hold as written:\n{argv}"
    );
}

/// A multiline value captured from another command is not one ticket id.
#[test]
fn a_multiline_first_argument_is_refused_as_an_id() {
    let hab = Hab::new();
    hab.hold("proj-aaaa");
    let out = hab.note(&["note", "proj-bbbb\nproject: demo\nfile: /tmp/demo"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stdout}{stderr}");
    assert!(stderr.contains("must be one ticket id"), "{stderr}");
    assert!(!hab.calls().contains("vissue note"), "{}", hab.calls());
}

/// No hold and no id. The command exits 1, names `ljos sitting ISSUE`,
/// and does not ask the tracker to note.
#[test]
fn a_note_with_no_hold_and_no_id_names_sitting() {
    let hab = Hab::new();
    let started = Instant::now();
    let out = hab.note(&["note", "some", "text"]);
    let took = started.elapsed();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stdout}{stderr}");
    assert!(
        took < Duration::from_secs(2),
        "a missing issue took {took:?}: {stderr}"
    );
    assert!(
        !hab.calls().contains("vissue note"),
        "a note was asked for with nothing held:\n{}",
        hab.calls()
    );
    assert!(
        stderr.contains(ljos_cli::NO_OPEN_SITTING),
        "the refusal did not name a sitting:\n{stderr}"
    );
    assert!(
        !stdout.contains("unattached-note"),
        "a missing sitting was stored:\n{stdout}"
    );
}

/// `ljos_note` with no issue, while a hold is on `proj-aaaa`. The tracker
/// is asked for that issue.
#[test]
fn a_blank_mcp_note_goes_on_the_held_issue() {
    let hab = Hab::new();
    hab.hold("proj-aaaa");
    let mut child = hab
        .command(env!("CARGO_BIN_EXE_ljos-mcp"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(30));
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let _ = Command::new("kill").arg(pid.to_string()).status();
    });
    let mut stdin = child.stdin.take().unwrap();
    for line in [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"probe","version":"0"}}}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"ljos_note","arguments":{"seat":"saddle","text":"x"}}}"#,
    ] {
        writeln!(stdin, "{line}").unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "ljos-mcp failed: {stdout}{stderr}");
    assert!(
        hab.calls().contains("vissue note proj-aaaa x"),
        "ljos_note did not note on the hold:\ncalls:\n{}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        hab.calls()
    );
}

/// No issue and no hold. The note is stored with `unattached-note` and the
/// call succeeds. The tracker is not asked.
#[test]
fn a_note_with_no_issue_is_stored_unattached() {
    let hab = Hab::new();
    let mut child = hab
        .command(env!("CARGO_BIN_EXE_ljos-mcp"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(30));
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let _ = Command::new("kill").arg(pid.to_string()).status();
    });
    let mut stdin = child.stdin.take().unwrap();
    for line in [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"probe","version":"0"}}}"#,
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"ljos_note","arguments":{"seat":"saddle","text":"zircon without a ticket"}}}"#,
    ] {
        writeln!(stdin, "{line}").unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "ljos-mcp failed: {stdout}{stderr}");
    assert!(
        stdout.contains("label unattached-note: no open sitting. Start one with `ljos sitting`."),
        "the note did not say to start a sitting:\n{stdout}\n{stderr}"
    );
    assert!(
        stdout.contains("next: start a sitting with ljos_sitting"),
        "the next line still said only to finish:\n{stdout}"
    );
    assert!(
        !stdout.contains("pass an issue id"),
        "the call still asked for an issue:\n{stdout}"
    );
    assert!(
        !stdout.contains("\"isError\":true"),
        "an unattached note was an error:\n{stdout}"
    );
    assert!(
        !hab.calls().contains("vissue note"),
        "the tracker was asked for a note with no issue:\n{}",
        hab.calls()
    );
    let mut labelled = false;
    for entry in walkdir_files(hab.dir.path()) {
        let Ok(text) = std::fs::read_to_string(&entry) else {
            continue;
        };
        if text.contains("unattached-note") && text.contains("zircon without a ticket") {
            labelled = true;
            break;
        }
    }
    assert!(labelled, "no kept row carried unattached-note");
}

fn walkdir_files(root: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                out.push(path);
            }
        }
    }
    out
}
