//! Two sessions of one runner, with `LJOS_SEAT` unset, are two seats.
//!
//! Mail uses the session name. Recall still reads the runner's family.
//! An exported `LJOS_SEAT` is the seat.

ljos_test_boot::harness!();

#[path = "common/seat_env.rs"]
mod seat_env;

use std::process::Command;

struct World {
    root: tempfile::TempDir,
}

impl World {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("home");
        std::fs::create_dir_all(home.join(".config/ljos")).unwrap();
        std::fs::create_dir_all(home.join(".local/state")).unwrap();
        std::fs::create_dir_all(root.path().join("run")).unwrap();
        Self { root }
    }

    fn home(&self) -> std::path::PathBuf {
        self.root.path().join("home")
    }

    fn ljos(&self, args: &[&str], extra: &[(&str, &str)]) -> std::process::Output {
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ljos"));
        cmd.args(args)
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", self.home())
            .env("XDG_CONFIG_HOME", self.home().join(".config"))
            .env("XDG_STATE_HOME", self.home().join(".local/state"))
            .env("XDG_RUNTIME_DIR", self.root.path().join("run"))
            .env("LJOS_SYNC_HOST", "box")
            .env("LJOS_TRACKER_GIT", "off")
            .env("PACKSET_URL", "off");
        seat_env::clear(&mut cmd);
        for (key, value) in extra {
            cmd.env(key, value);
        }
        cmd.output().unwrap()
    }
}

fn said(out: &std::process::Output) -> String {
    format!(
        "status {:?}\nstdout:\n{}\nstderr:\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn field<'a>(text: &'a str, name: &str) -> &'a str {
    text.lines()
        .find_map(|line| line.strip_prefix(&format!("{name}\t")))
        .unwrap_or_else(|| panic!("no {name} in {text}"))
}

#[test]
fn two_sessions_differ_and_an_explicit_seat_wins() {
    let _process = ljos_test_boot::env_lock();
    let world = World::new();
    let one = world.ljos(
        &["seat"],
        &[("CLAUDE_CODE_SESSION_ID", "0199a1b2-claude-session-one")],
    );
    let two = world.ljos(
        &["seat"],
        &[("CLAUDE_CODE_SESSION_ID", "0199a1b2-claude-session-two")],
    );
    let left = said(&one);
    let right = said(&two);
    assert!(one.status.success(), "{left}");
    assert!(two.status.success(), "{right}");
    let left_out = String::from_utf8_lossy(&one.stdout);
    let right_out = String::from_utf8_lossy(&two.stdout);
    let a = field(&left_out, "seat");
    let b = field(&right_out, "seat");
    assert_ne!(a, b, "{left}{right}");
    assert!(a.starts_with("claude-"), "{left}");
    assert!(b.starts_with("claude-"), "{right}");
    assert_eq!(
        field(&left_out, "source"),
        "CLAUDE_CODE_SESSION_ID in this process",
        "{left}"
    );
    assert!(
        !left_out.contains("most recent write"),
        "a fresh session names the variable, not a write: {left}"
    );

    let named = world.ljos(
        &["seat"],
        &[
            ("LJOS_SEAT", "ada"),
            ("CLAUDE_CODE_SESSION_ID", "0199a1b2-claude-session-one"),
        ],
    );
    let text = said(&named);
    assert!(named.status.success(), "{text}");
    let stdout = String::from_utf8_lossy(&named.stdout);
    assert_eq!(field(&stdout, "seat"), "ada", "{text}");
    assert!(field(&stdout, "source").contains("LJOS_SEAT"), "{text}");
    assert!(
        !String::from_utf8_lossy(&named.stderr).contains("writing as"),
        "an exported seat warned against the session name:\n{text}"
    );
}

/// The parent has a Claude session id. This process is started without it,
/// so the parent's id does not name the seat.
#[test]
fn a_parent_session_id_does_not_name_this_process() {
    let _process = ljos_test_boot::env_lock();
    let world = World::new();
    let id = "0199a1b2-claude-parent-only";
    let forbidden = format!("claude-{}", ljos_cli::session_tag(id));
    let previous = std::env::var_os("CLAUDE_CODE_SESSION_ID");
    std::env::set_var("CLAUDE_CODE_SESSION_ID", id);
    let out = world.ljos(&["seat"], &[]);
    match previous {
        Some(value) => std::env::set_var("CLAUDE_CODE_SESSION_ID", value),
        None => std::env::remove_var("CLAUDE_CODE_SESSION_ID"),
    }
    let text = said(&out);
    assert!(out.status.success(), "{text}");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_ne!(field(&stdout, "seat"), forbidden.as_str(), "{text}");
    assert!(
        stdout.contains("no seat is set")
            || stdout.contains("every-seat")
            || stdout.contains("reading every seat"),
        "{text}"
    );
}

/// After this session has written, `ljos seat` still names the variable
/// the seat came from. A bare runner name with no id says so, and the
/// fix is one export.
#[test]
fn the_source_names_this_process_and_a_missing_id_says_so() {
    let _process = ljos_test_boot::env_lock();
    let world = World::new();
    let id = "0199a1b2-claude-session-one";
    let first = world.ljos(&["seat"], &[("CLAUDE_CODE_SESSION_ID", id)]);
    let text = said(&first);
    assert!(first.status.success(), "{text}");
    let seat = field(&String::from_utf8_lossy(&first.stdout), "seat").to_string();
    let log = world.home().join(".local/state/ljos/seat-writes.log");
    std::fs::create_dir_all(log.parent().unwrap()).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&log, format!("2026-11-13T00:00:00.000Z\t{seat}\tbox\n")).unwrap();
    let again = world.ljos(&["seat"], &[("CLAUDE_CODE_SESSION_ID", id)]);
    let text = said(&again);
    assert!(again.status.success(), "{text}");
    let stdout = String::from_utf8_lossy(&again.stdout);
    assert_eq!(field(&stdout, "seat"), seat, "{text}");
    assert_eq!(
        field(&stdout, "source"),
        "CLAUDE_CODE_SESSION_ID in this process",
        "{text}"
    );

    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&log, "2026-11-13T00:00:00.000Z\tclaude\tbox\n").unwrap();
    let shared = world.ljos(&["seat"], &[]);
    let text = said(&shared);
    assert!(shared.status.success(), "{text}");
    let stdout = String::from_utf8_lossy(&shared.stdout);
    let stderr = String::from_utf8_lossy(&shared.stderr);
    assert_eq!(field(&stdout, "seat"), "claude", "{text}");
    assert!(
        field(&stdout, "source").contains("this session has no id"),
        "{text}"
    );
    assert!(
        stderr.contains("export LJOS_SEAT="),
        "the fix is one export: {text}"
    );

    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&log, format!("2026-11-13T00:00:00.000Z\t{seat}\tbox\n")).unwrap();
    let cursor = world.ljos(
        &["seat"],
        &[("CURSOR_CONVERSATION_ID", "0199c0de-cursor-conversation-one")],
    );
    let text = said(&cursor);
    assert!(cursor.status.success(), "{text}");
    let cursor_out = String::from_utf8_lossy(&cursor.stdout);
    let cursor_seat = field(&cursor_out, "seat");
    assert!(
        cursor_seat.starts_with("cursor-"),
        "another runner's session is not the last write: {text}"
    );
    assert_ne!(cursor_seat, seat, "{text}");
    assert_eq!(
        field(&cursor_out, "source"),
        "CURSOR_CONVERSATION_ID in this process",
        "{text}"
    );

    let wrote = world.ljos(
        &["remember", "The lexical default is BM25+."],
        &[("CLAUDE_CODE_SESSION_ID", id)],
    );
    let wrote_err = String::from_utf8_lossy(&wrote.stderr);
    assert!(
        !wrote_err.contains("unknown-") && !wrote_err.contains("no seat was named"),
        "a session id is the seat, so the write does not say unknown: {wrote_err}"
    );

    let help = world.ljos(&["seat", "--help"], &[]);
    let text = said(&help);
    assert!(help.status.success(), "{text}");
    let help_out = String::from_utf8_lossy(&help.stdout);
    assert!(
        help_out.contains("in this process"),
        "seat help names where the session id is read: {text}"
    );
}
