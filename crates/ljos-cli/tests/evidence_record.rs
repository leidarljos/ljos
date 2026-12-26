//! `ljos evidence record -- COMMAND` runs the command at the checkout's
//! tip and stores a passing run where the push check reads it.

ljos_test_boot::harness!();

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn git(dir: &Path, args: &[&str]) -> String {
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("/usr/bin/git")
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("PATH", "/usr/bin:/bin")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "Ada")
        .env("GIT_AUTHOR_EMAIL", "ada@example.com")
        .env("GIT_COMMITTER_NAME", "Ada")
        .env("GIT_COMMITTER_EMAIL", "ada@example.com")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn put(path: &Path, body: &str) {
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(path, body).unwrap();
}

/// A checkout under `root` with one commit.
fn checkout(root: &Path) -> PathBuf {
    let repo = root.join("work");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "commit.gpgsign", "false"]);
    put(&repo.join("f.txt"), "one\n");
    git(&repo, &["add", "f.txt"]);
    git(&repo, &["commit", "-q", "-m", "seed"]);
    repo
}

fn ljos(root: &Path, repo: &Path, args: &[&str]) -> Output {
    let home = root.join("home");
    for sub in [".config/ljos", ".local/state/ljos", ".local/share"] {
        std::fs::create_dir_all(home.join(sub)).unwrap();
    }
    std::fs::create_dir_all(root.join("run")).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ljos"));
    cmd.args(args)
        .current_dir(repo)
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .env("XDG_RUNTIME_DIR", root.join("run"))
        .env("TMPDIR", root)
        .env("LJOS_TRACKER_GIT", "off")
        .env("LJOS_HOOKD", "off")
        .env("LJOS_OFF", "1")
        .env("PACKSET_URL", "off")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("LANG", "C.UTF-8")
        .stdin(std::process::Stdio::null());
    cmd.output().unwrap()
}

/// Both streams, with each run of whitespace one space, so a wrapped line
/// still reads as one sentence.
fn said(out: &Output) -> String {
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn a_passing_run_is_stored_for_the_tip_and_a_failing_one_is_not() {
    let root = tempfile::tempdir().unwrap();
    let repo = checkout(root.path());
    let sha = git(&repo, &["rev-parse", "HEAD"]);
    let out = ljos(root.path(), &repo, &["evidence", "record", "--", "true"]);
    assert!(out.status.success(), "{}", said(&out));
    let path = repo.join(".git/ljos-evidence").join(format!("{sha}.json"));
    let run: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(run["exit"], 0, "{run}");
    assert_eq!(run["sha"], sha.as_str(), "{run}");
    assert_eq!(run["command"], "true", "{run}");
    assert_eq!(run["argv"], serde_json::json!(["true"]), "{run}");
    assert!(
        run["ts"].as_str().is_some_and(|ts| ts.ends_with('Z')),
        "{run}"
    );
    let left: Vec<_> = std::fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(left, [format!("{sha}.json")], "{left:?}");

    put(&repo.join("f.txt"), "two\n");
    git(&repo, &["commit", "-q", "-am", "two"]);
    let tip = git(&repo, &["rev-parse", "HEAD"]);
    let out = ljos(root.path(), &repo, &["evidence", "record", "--", "false"]);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert!(said(&out).contains("no run was recorded"), "{}", said(&out));
    assert!(
        !repo
            .join(".git/ljos-evidence")
            .join(format!("{tip}.json"))
            .exists(),
        "a failing run left a record"
    );
}

#[test]
fn a_checkout_with_uncommitted_changes_records_nothing() {
    let root = tempfile::tempdir().unwrap();
    let repo = checkout(root.path());
    put(&repo.join("f.txt"), "changed\n");
    let out = ljos(root.path(), &repo, &["evidence", "record", "--", "true"]);
    assert!(!out.status.success(), "{}", said(&out));
    assert!(said(&out).contains("uncommitted changes"), "{}", said(&out));
    assert!(!repo.join(".git/ljos-evidence").exists());
}

#[test]
fn a_record_with_no_command_names_the_form() {
    let root = tempfile::tempdir().unwrap();
    let repo = checkout(root.path());
    let out = ljos(root.path(), &repo, &["evidence", "record", "--"]);
    assert!(!out.status.success(), "{}", said(&out));
    assert!(
        said(&out).contains("ljos evidence record -- cargo test"),
        "{}",
        said(&out)
    );
}
