//! Common commands with nothing set but `LJOS_SEAT`.
//!
//! Search, remember, file, note and finish do not ask a question. A pack
//! that is down does not fail a search or a remember: search falls back,
//! and remember queues the lesson.

ljos_test_boot::harness!();

use std::io::Write;
use std::process::{Command, Output, Stdio};

fn run(args: &[&str], extra: &[(&str, &str)]) -> Output {
    let home = tempfile::tempdir().unwrap();
    for sub in [".config", ".local/state", ".local/share", "run", "tmp"] {
        std::fs::create_dir_all(home.path().join(sub)).unwrap();
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ljos"));
    cmd.args(args)
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HOME", home.path())
        .env("XDG_CONFIG_HOME", home.path().join(".config"))
        .env("XDG_STATE_HOME", home.path().join(".local/state"))
        .env("XDG_DATA_HOME", home.path().join(".local/share"))
        .env("XDG_RUNTIME_DIR", home.path().join("run"))
        .env("TMPDIR", home.path().join("tmp"))
        .env("LJOS_SEAT", "saddle")
        .env("LJOS_TRACKER_GIT", "off")
        .env("PACKSET_AUTH", "off")
        .env("PACKSET_TIMEOUT_MS", "400")
        .envs(extra.iter().copied())
        .current_dir(home.path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Keep the temp dir alive until the child exits.
    let out = cmd.output().unwrap();
    // The directory is dropped here. The child has finished.
    drop(home);
    out
}

fn lines(bytes: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(bytes)
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(str::to_string)
        .collect()
}

#[test]
fn search_and_remember_say_one_line_when_the_pack_is_down() {
    let held = ljos_test_boot::ClosedPort::bind().unwrap();
    let url = held.url();
    let pack = [("PACKSET_URL", url.as_str())];
    let search = run(&["search", "fix the broken links on the docs"], &pack);
    let search_err = lines(&search.stderr);
    assert!(search.status.success(), "{search_err:?}");
    assert!(
        search_err.iter().any(|line| line == "Memory is not running, so these results are ranked by words. If this persists, run `ljos doctor`."),
        "{search_err:?}"
    );
    let remember = run(
        &["remember", "The kiln fires at dusk on the north bench."],
        &pack,
    );
    let remember_out = lines(&remember.stdout);
    assert!(remember.status.success(), "{remember_out:?}");
    assert_eq!(
        remember_out,
        ["Memory busy: queued 1 write, it will be saved on a later call."]
    );
}

#[test]
fn note_without_a_ticket_names_sitting() {
    let out = run(&["note", "the glaze crawled on the north tile"], &[]);
    let stdout = lines(&out.stdout);
    let stderr = lines(&out.stderr);
    assert!(!out.status.success(), "stdout {stdout:?} stderr {stderr:?}");
    assert!(stdout.is_empty(), "{stdout:?}");
    assert_eq!(stderr, [ljos_cli::NO_OPEN_SITTING]);
}

/// A product checkout with no tracker. The line names `ljos onboard`.
/// It does not name the private directory vissue would have stood in.
#[test]
fn file_without_a_tracker_names_onboard() {
    let dir = tempfile::tempdir().unwrap();
    let product = dir.path().join("greet");
    std::fs::create_dir_all(&product).unwrap();
    let git = |args: &[&str]| {
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let out = Command::new("git")
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .args(args)
            .current_dir(&product)
            .env("GIT_CONFIG_GLOBAL", dir.path().join("gitconfig"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {out:?}");
    };
    git(&["init", "-q"]);
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(product.join("greet.sh"), "echo hello\n").unwrap();
    let home = dir.path().join("home");
    for sub in [".config", ".local/state", ".local/share", "run"] {
        std::fs::create_dir_all(home.join(sub)).unwrap();
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["file", "Print hello only when GREET is yes", "-p", "greet"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("XDG_RUNTIME_DIR", home.join("run"))
        .env("GIT_CONFIG_GLOBAL", dir.path().join("gitconfig"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("PACKSET_URL", "off")
        .env("LJOS_SEAT", "ada")
        .env("LJOS_TRACKER_GIT", "off")
        .current_dir(&product)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(!out.status.success(), "{stdout}{err}");
    let lines: Vec<_> = err.lines().filter(|line| !line.is_empty()).collect();
    assert_eq!(lines, ["No tracker found, so run `ljos onboard`. To make one by hand, read https://leidarljos.github.io/ljos/howto-by-hand.html"], "{err}");
    assert!(!err.contains("ljos-vissue"), "{err}");
    assert!(!err.contains("VISSUE_ROOT"), "{err}");
    assert!(
        !product.join("vissue.toml").exists(),
        "file wrote a tracker"
    );
}

#[test]
fn file_and_finish_do_not_ask_and_name_a_missing_tool_in_one_line() {
    let file = run(&["file", "Repair the kiln door"], &[]);
    let file_err = lines(&file.stderr);
    assert!(
        file_err.iter().all(|line| !line.contains("type yes")),
        "{file_err:?}"
    );
    if !file.status.success() {
        assert_eq!(file_err.len(), 1, "{file_err:?}");
    }
    let finish = run(
        &[
            "finish",
            "proj-aaaa",
            "--lesson",
            "The kiln door seats when it is cold.",
        ],
        &[],
    );
    let err = lines(&finish.stderr);
    let out = lines(&finish.stdout);
    assert!(
        err.iter()
            .chain(&out)
            .all(|line| !line.contains("type yes") && !line.contains("--close")),
        "finish asked or closed: stdout {out:?} stderr {err:?}"
    );
    if !finish.status.success() {
        assert_eq!(err.len(), 1, "{err:?}");
        assert!(
            err[0].contains("not on PATH")
                || err[0].contains("unreachable")
                || err[0].contains("not found")
                || err[0].contains("`ljos onboard`")
                || err[0].contains("packset ensure")
                || err[0].contains("cargo install --locked packset"),
            "{err:?}"
        );
    }
}

#[test]
fn cards_name_the_directory_when_both_files_are_missing() {
    let home = tempfile::tempdir().unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["cards"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HOME", home.path())
        .env("XDG_RUNTIME_DIR", home.path().join("run"))
        .env("LJOS_SEAT", "saddle")
        .current_dir(home.path())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text} {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let shown = home.path().canonicalize().unwrap();
    assert!(text.contains(&format!("in {}.", shown.display())), "{text}");
    assert!(!text.contains("in .."), "{text}");
    assert!(text.contains("no USER.md or MEMORY.md"), "{text}");
    assert!(
        text.contains("ljos reads them and does not write them"),
        "{text}"
    );
}

#[test]
fn the_vote_howto_names_used_on_a_persona_ballot() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs");
    for rel in ["source/howto-vote.rst", "orgmode/howto-vote.org"] {
        let text = std::fs::read_to_string(root.join(rel)).unwrap();
        assert!(
            text.contains("ljos vote $id --for hold --used none --as reviewer"),
            "{rel}\n{text}"
        );
        assert!(
            text.contains("ljos vote $id --for ship --used none --as reader"),
            "{rel}"
        );
    }
}

#[test]
fn mesh_pull_names_a_missing_directory() {
    let out = run(
        &[
            "mesh",
            "pull",
            "--seat",
            "box",
            "--from",
            "/no/such-ljos-handoff",
        ],
        &[],
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{err}");
    assert!(err.contains("does not exist"), "{err}");
    assert!(err.contains(".jsonl"), "{err}");
}

#[test]
fn mesh_acl_names_the_example_file() {
    let out = run(&["mesh", "acl"], &[]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{err}");
    assert!(err.contains("examples/mesh.toml"), "{err}");
    assert!(err.contains("ljos mesh up"), "{err}");
    assert!(err.contains("ports.socks"), "{err}");
    assert!(err.contains("shields_up"), "{err}");
    assert!(
        err.contains("only when no flag or environment variable supplies"),
        "{err}"
    );
    assert!(!err.contains("does not read this file"), "{err}");
    assert!(!err.contains("load()"), "{err}");
}

#[test]
fn bump_plan_and_findings_name_the_eb_stack_files() {
    let plan = run(
        &[
            "bump-plan",
            "out",
            "--project",
            "demo",
            "--parent",
            "demo-319z",
            "--dry-run",
        ],
        &[],
    );
    let plan_err = String::from_utf8_lossy(&plan.stderr);
    assert!(!plan.status.success(), "{plan_err}");
    assert!(plan_err.contains("eb-stack"), "{plan_err}");
    let findings = run(&["findings", "out/campaign.json"], &[]);
    let findings_err = String::from_utf8_lossy(&findings.stderr);
    assert!(!findings.status.success(), "{findings_err}");
    assert!(findings_err.contains("campaign.json"), "{findings_err}");
}

#[test]
fn a_failed_wake_shows_the_command_output() {
    let home = tempfile::tempdir().unwrap();
    for sub in [".config/ljos", ".local/state", "run", "tmp"] {
        std::fs::create_dir_all(home.path().join(sub)).unwrap();
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut base = Command::new(env!("CARGO_BIN_EXE_ljos"));
    base.env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HOME", home.path())
        .env("XDG_CONFIG_HOME", home.path().join(".config"))
        .env("XDG_STATE_HOME", home.path().join(".local/state"))
        .env("XDG_RUNTIME_DIR", home.path().join("run"))
        .env("TMPDIR", home.path().join("tmp"))
        .env("LJOS_SEAT", "seat-a")
        .env("LJOS_TRACKER_GIT", "off")
        .current_dir(home.path())
        .stdin(Stdio::null());
    let set = base
        .args([
            "wake",
            "--timeout",
            "5",
            "--command",
            "echo woke-fail >&2; exit 2",
        ])
        .output()
        .unwrap();
    assert!(
        set.status.success(),
        "{}",
        String::from_utf8_lossy(&set.stderr)
    );
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let fired = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["wake", "seat-a", "--fire"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HOME", home.path())
        .env("XDG_CONFIG_HOME", home.path().join(".config"))
        .env("XDG_STATE_HOME", home.path().join(".local/state"))
        .env("XDG_RUNTIME_DIR", home.path().join("run"))
        .env("TMPDIR", home.path().join("tmp"))
        .env("LJOS_SEAT", "seat-a")
        .env("LJOS_TRACKER_GIT", "off")
        .current_dir(home.path())
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&fired.stderr);
    assert!(!fired.status.success(), "{err}");
    assert!(err.contains("woke-fail"), "{err}");
    assert!(err.contains("exited"), "{err}");
}

#[test]
fn seat_grant_names_this_seat_when_via_does_not_match() {
    let out = run(
        &[
            "seat",
            "grant",
            "carol",
            "close=own",
            "--quote",
            "carol may close what she files",
            "--at",
            "2026-10-29T02:00:00Z",
            "--via",
            "bob",
        ],
        &[],
    );
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!out.status.success(), "{text}");
    assert!(text.contains("this seat is saddle"), "{text}");
    assert!(text.contains("--via names bob"), "{text}");
}

/// Caller `saddle` passes `--via carol` on `close=own`. The hint names
/// `--via saddle`.
#[test]
fn seat_grant_close_own_via_the_target_names_this_seat() {
    let out = run(
        &[
            "seat",
            "grant",
            "carol",
            "close=own",
            "--quote",
            "carol may close what she files",
            "--at",
            "2026-10-29T02:00:00Z",
            "--via",
            "carol",
        ],
        &[],
    );
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(text.contains("--via saddle"), "{text}");
    assert!(!text.contains("--via carol"), "{text}");
}

#[test]
fn a_question_is_not_read_from_stdin() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join("run")).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut child = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["note", "left on the bench"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HOME", home.path())
        .env("XDG_STATE_HOME", home.path().join(".local/state"))
        .env("XDG_RUNTIME_DIR", home.path().join("run"))
        .env("LJOS_SEAT", "saddle")
        .env("LJOS_TRACKER_GIT", "off")
        .env("PACKSET_URL", "off")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(b"yes\n").unwrap();
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{stdout}{stderr}");
    assert!(stderr.contains(ljos_cli::NO_OPEN_SITTING), "{stderr}");
    assert!(!stdout.contains("yes"), "{stdout}");
    assert!(!stdout.contains("unattached-note"), "{stdout}");
}
