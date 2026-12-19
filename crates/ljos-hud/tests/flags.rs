//! Process-line checks for the HUD size and watch flags.
//!
//! A bad value is refused before a window or a socket is made.

use std::process::{Command, Stdio};

fn hud() -> Command {
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ljos-hud"));
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_remove("LJOS_HUD_SIZE")
        .env_remove("LJOS_HUD_WATCH_SECS");
    cmd
}

#[test]
fn bad_size_exits_2_before_a_window() {
    let dir = tempfile::tempdir().unwrap();
    let out = hud()
        .env("XDG_RUNTIME_DIR", dir.path())
        .args(["--size", "bad", "--foreground"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(
        out.stdout.is_empty(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let err = String::from_utf8(out.stderr).unwrap();
    assert_eq!(
        err.trim_end(),
        "--size: expected WxH such as 1100x720, with width and height from 320 to 8192"
    );
    assert!(!dir.path().join("ljos").join("hud.sock").exists());
}

#[test]
fn bad_watch_period_exits_2_and_names_the_flag() {
    let out = hud()
        .args(["--size", "900x600", "--watch-secs", "0", "--foreground"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8(out.stderr).unwrap();
    assert_eq!(
        err.trim_end(),
        "--watch-secs: expected a whole number of seconds from 1 to 3600"
    );
}

#[test]
fn a_bad_size_variable_exits_2_and_names_the_variable() {
    let out = hud()
        .env("LJOS_HUD_SIZE", "nope")
        .args(["--foreground"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(err.starts_with("LJOS_HUD_SIZE: "), "{err}");
    assert!(err.contains("1100x720"), "{err}");
    assert!(err.contains("320") && err.contains("8192"), "{err}");
}

const SIZE_LINE: &str =
    "--size: expected WxH such as 1100x720, with width and height from 320 to 8192";
const WATCH_LINE: &str = "--watch-secs: expected a whole number of seconds from 1 to 3600";

fn refused(args: &[&str], line: &str) {
    let dir = tempfile::tempdir().unwrap();
    let out = hud()
        .env("XDG_RUNTIME_DIR", dir.path())
        .args(args)
        .output()
        .unwrap();
    let err = String::from_utf8(out.stderr).unwrap();
    assert_eq!(out.status.code(), Some(2), "{args:?}\n{err}");
    assert!(
        out.stdout.is_empty(),
        "{args:?}\n{}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert_eq!(err.trim_end(), line, "{args:?}");
    assert!(!err.contains("unexpected argument"), "{err}");
    assert!(!err.contains("has no flag"), "{err}");
    assert!(!dir.path().join("ljos").join("hud.sock").exists());
}

#[test]
fn a_dash_value_exits_2_with_the_named_line() {
    let rows: &[(&[&str], &str)] = &[
        (&["--watch-secs", "-1"], WATCH_LINE),
        (&["--watch-secs=-1"], WATCH_LINE),
        (&["--size", "-1x720"], SIZE_LINE),
        (&["--size=-1x720"], SIZE_LINE),
        (&["--size", "-5x720"], SIZE_LINE),
        (&["--size=-5x720"], SIZE_LINE),
    ];
    for (args, line) in rows {
        refused(args, line);
    }
}

#[test]
fn a_blank_flag_value_is_still_refused() {
    refused(&["--size", ""], SIZE_LINE);
    refused(&["--watch-secs="], WATCH_LINE);
    refused(&["--size", "   "], SIZE_LINE);
    refused(&["--watch-secs", " "], WATCH_LINE);
}

#[test]
fn a_blank_variable_counts_as_unset() {
    for (name, value) in [
        ("LJOS_HUD_SIZE", ""),
        ("LJOS_HUD_SIZE", "   "),
        ("LJOS_HUD_SIZE", "\t"),
        ("LJOS_HUD_WATCH_SECS", ""),
        ("LJOS_HUD_WATCH_SECS", " \n"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let out = hud()
            .env("XDG_RUNTIME_DIR", dir.path())
            .env(name, value)
            .args(["--hide"])
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{name}={value:?}\n{err}");
        assert!(out.stdout.is_empty(), "{name}");
        assert!(err.trim().is_empty(), "{name}={value:?}\n{err}");
        assert!(!dir.path().join("ljos").join("hud.sock").exists());
    }
}

#[test]
fn a_good_flag_wins_over_a_blank_variable() {
    let dir = tempfile::tempdir().unwrap();
    let out = hud()
        .env("XDG_RUNTIME_DIR", dir.path())
        .env("LJOS_HUD_SIZE", "")
        .env("LJOS_HUD_WATCH_SECS", "   ")
        .args(["--hide", "--size", "800x600", "--watch-secs", "5"])
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{err}");
    assert!(err.trim().is_empty(), "{err}");
    assert!(!dir.path().join("ljos").join("hud.sock").exists());
}

#[test]
fn help_lists_size_and_watch() {
    let out = hud().arg("--help").output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("--size"), "{text}");
    assert!(text.contains("--watch-secs"), "{text}");
}
