//! `ljos hud` forwards `--size` and `--watch-secs`, including a dash value.
//!
//! A recording `LJOS_HUD_BIN` keeps the words the child would see.
//! The built `ljos-hud` checks that a dash value exits 2 with one line.

ljos_test_boot::harness!();

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const SIZE_LINE: &str =
    "--size: expected WxH such as 1100x720, with width and height from 320 to 8192";
const WATCH_LINE: &str = "--watch-secs: expected a whole number of seconds from 1 to 3600";

fn home() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    for sub in [".config", ".local/share", ".local/state", ".cache", "run"] {
        std::fs::create_dir_all(root.path().join(sub)).unwrap();
    }
    root
}

fn built_hud() -> PathBuf {
    let mut path = PathBuf::from(env!("CARGO_BIN_EXE_ljos"));
    path.pop();
    path.push("ljos-hud");
    assert!(
        path.is_file(),
        "ljos-hud is not built at {}",
        path.display()
    );
    path
}

fn run(root: &Path, args: &[&str], hud_bin: &Path, argv_log: Option<&Path>) -> Output {
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ljos"));
    cmd.args(args)
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", root)
        .env("XDG_CONFIG_HOME", root.join(".config"))
        .env("XDG_DATA_HOME", root.join(".local/share"))
        .env("XDG_STATE_HOME", root.join(".local/state"))
        .env("XDG_CACHE_HOME", root.join(".cache"))
        .env("XDG_RUNTIME_DIR", root.join("run"))
        .env("TMPDIR", root)
        .env("LJOS_OFF", "1")
        .env("LJOS_HOOKD", "off")
        .env("PACKSET_URL", "off")
        .env("LJOS_HUD_BIN", hud_bin)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(log) = argv_log {
        cmd.env("LJOS_HUD_ARGV_LOG", log);
    }
    cmd.output()
        .unwrap_or_else(|err| panic!("ljos {}: {err}", args.join(" ")))
}

fn recorder(dir: &Path) -> (PathBuf, PathBuf) {
    let bin = dir.join("record-hud");
    let log = dir.join("argv");
    let body = concat!(
        "#!/bin/sh\n",
        ": > \"$LJOS_HUD_ARGV_LOG\"\n",
        "for arg in \"$@\"; do\n",
        "  printf '%s\\n' \"$arg\" >> \"$LJOS_HUD_ARGV_LOG\"\n",
        "done\n",
        "exit 0\n",
    );
    ljos_cli::install_executable(&bin, body).unwrap();
    (bin, log)
}

fn recorded(root: &Path, args: &[&str]) -> Vec<String> {
    let (bin, log) = recorder(root);
    let out = run(root, args, &bin, Some(&log));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "ljos {} -> {:?}\n{err}",
        args.join(" "),
        out.status.code()
    );
    let text = std::fs::read_to_string(&log).unwrap_or_default();
    text.lines().map(str::to_string).collect()
}

#[test]
fn launcher_forwards_size_and_watch_when_set() {
    let root = home();
    let args = recorded(
        root.path(),
        &["hud", "--hide", "--size", "800x600", "--watch-secs", "5"],
    );
    assert_eq!(args, ["--hide", "--size", "800x600", "--watch-secs", "5"]);
}

#[test]
fn launcher_omits_size_and_watch_when_unset() {
    let root = home();
    let args = recorded(root.path(), &["hud", "--hide"]);
    assert_eq!(args, ["--hide"]);
    let root = home();
    let args = recorded(root.path(), &["hud", "--foreground"]);
    assert_eq!(args, ["--foreground"]);
}

#[test]
fn launcher_forwards_a_dash_value_as_its_own_word() {
    let root = home();
    let watch = recorded(root.path(), &["hud", "--watch-secs", "-1"]);
    assert_eq!(watch, ["--watch-secs", "-1"]);
    let root = home();
    let joined = recorded(root.path(), &["hud", "--watch-secs=-1"]);
    assert_eq!(joined, ["--watch-secs", "-1"]);
    let root = home();
    let size = recorded(root.path(), &["hud", "--size", "-1x720"]);
    assert_eq!(size, ["--size", "-1x720"]);
    let root = home();
    let wide = recorded(root.path(), &["hud", "--size=-5x720"]);
    assert_eq!(wide, ["--size", "-5x720"]);
}

fn one_line(root: &Path, args: &[&str], line: &str) {
    let out = run(root, args, &built_hud(), None);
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
}

#[test]
fn a_dash_value_exits_2_with_the_named_line() {
    let rows: &[(&[&str], &str)] = &[
        (&["hud", "--watch-secs", "-1"], WATCH_LINE),
        (&["hud", "--watch-secs=-1"], WATCH_LINE),
        (&["hud", "--size", "-1x720"], SIZE_LINE),
        (&["hud", "--size=-1x720"], SIZE_LINE),
        (&["hud", "--size", "-5x720"], SIZE_LINE),
        (&["hud", "--size=-5x720"], SIZE_LINE),
    ];
    for (args, line) in rows {
        let root = home();
        one_line(root.path(), args, line);
    }
}
