//! Regression tests for `ljos finish` sync and sidecar status output.

ljos_test_boot::harness!();

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

#[path = "common/sibling.rs"]
mod sibling;

const ISSUE: &str = "demo-f1n1";

struct World {
    root: tempfile::TempDir,
    siblings: PathBuf,
    tracker: PathBuf,
    home: PathBuf,
    key: PathBuf,
}

impl World {
    fn new(with_remote: bool) -> Self {
        let claimdag = sibling::require("claimdag").unwrap_or_else(|line| panic!("{line}"));
        let vissue = sibling::require("vissue").unwrap_or_else(|line| panic!("{line}"));
        let siblings = claimdag.parent().unwrap().to_path_buf();
        assert_eq!(vissue.parent(), Some(siblings.as_path()));
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("home");
        let tracker = root.path().join("tracker");
        let key = root.path().join("tracker-log.key");
        for path in [
            root.path().join("bin"),
            root.path().join("graph"),
            root.path().join("run"),
            home.join(".config/ljos"),
            home.join(".local/share"),
            home.join(".local/state"),
            home.join(".cache"),
            tracker.join("Software/demo"),
            tracker.join(".ljos"),
        ] {
            std::fs::create_dir_all(path).unwrap();
        }
        ljos_cli::install_executable(&root.path().join("bin/deedar"), "#!/bin/sh\necho head\n")
            .unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes test fixture vissue.toml outside git hook code"
        )]
        std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes test fixture sync.toml outside git hook code"
        )]
        std::fs::write(
            tracker.join(".ljos/sync.toml"),
            "name = \"demo\"\nrecipients = []\n",
        )
        .unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes test fixture issues.org outside git hook code"
        )]
        std::fs::write(
            tracker.join("Software/demo/issues.org"),
            "#+TITLE: demo\n#+VISSUE: 1\n#+CATEGORY: demo\n\
             #+TODO: TODO STARTED | DONE CANCELLED\n\n\
             * TODO [#A] Clarify finish sync status\n:PROPERTIES:\n:ID:         demo-f1n1\n:END:\n",
        )
        .unwrap();

        run_git(&tracker, &["init", "-q", "-b", "main"]);
        run_git(
            &tracker,
            &["config", "user.email", "tester@example.invalid"],
        );
        run_git(&tracker, &["config", "user.name", "Tester"]);
        run_git(&tracker, &["add", "."]);
        run_git(&tracker, &["commit", "-q", "-m", "init tracker"]);

        if with_remote {
            let remote = root.path().join("remote.git");
            std::fs::create_dir_all(&remote).unwrap();
            run_git(&remote, &["init", "--bare", "-q", "-b", "main"]);
            run_git(
                &tracker,
                &["remote", "add", "origin", remote.to_str().unwrap()],
            );
            run_git(&tracker, &["push", "-q", "-u", "origin", "main"]);
            run_git(&tracker, &["remote", "set-head", "origin", "main"]);
        }

        Self {
            root,
            siblings,
            tracker,
            home,
            key,
        }
    }

    fn run(&self, args: &[&str], extra_env: &[(&str, &str)]) -> Output {
        #[expect(
            clippy::disallowed_methods,
            reason = "starts the built ljos binary in an integration test"
        )]
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ljos"));
        cmd.args(args)
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env(
                "PATH",
                format!(
                    "{}:{}:/usr/bin:/bin",
                    self.root.path().join("bin").display(),
                    self.siblings.display()
                ),
            )
            .env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", self.home.join(".config"))
            .env("XDG_DATA_HOME", self.home.join(".local/share"))
            .env("XDG_STATE_HOME", self.home.join(".local/state"))
            .env("XDG_CACHE_HOME", self.home.join(".cache"))
            .env("XDG_RUNTIME_DIR", self.root.path().join("run"))
            .env("VISSUE_ROOT", &self.tracker)
            .env("ISSUE_ROOT", &self.tracker)
            .env("VISSUE_NO_ROUTE", "1")
            .env("CLAIMDAG_DIR", self.root.path().join("graph"))
            .env("LJOS_SEAT", "ada")
            .env("LJOS_HOOKD", "off")
            .env("PACKSET_URL", "off")
            .env("PACKSET_AUTH", "off")
            .env("LJOS_TRACKER_GIT", "log")
            .env("LJOS_TRACKER_LOG_KEY", &self.key)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .current_dir(&self.tracker)
            .stdin(Stdio::null());
        for (k, v) in extra_env {
            cmd.env(k, v);
        }
        cmd.output().unwrap()
    }
}

fn run_git(dir: &Path, args: &[&str]) -> String {
    #[expect(
        clippy::disallowed_methods,
        reason = "runs git in an integration test sandbox"
    )]
    let out = Command::new("git")
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .current_dir(dir)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?} failed:\n{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn combined(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[test]
fn finish_in_sidecar_log_mode_with_push_off_reports_clear_local_and_remote_status() {
    let world = World::new(true);
    let sitting = world.run(
        &["sitting", ISSUE],
        &[
            ("LJOS_TRACKER_GIT_NO_SPAWN", "1"),
            ("LJOS_TRACKER_GIT_PUSH", "0"),
        ],
    );
    assert!(sitting.status.success(), "{}", combined(&sitting));

    let finished = world.run(
        &["finish", ISSUE, "--verbose"],
        &[
            ("LJOS_TRACKER_GIT_MAX_WRITES", "1"),
            ("LJOS_TRACKER_GIT_PUSH", "0"),
        ],
    );
    let out = combined(&finished);
    assert!(finished.status.success(), "{out}");
    assert!(
        out.contains(
            "saved locally in sidecar; background local git commit scheduled; \
             other machines: not visible (LJOS_TRACKER_GIT_PUSH is off)"
        ),
        "{out}"
    );
    assert!(
        out.contains(
            "sync: skipped (tracker_git=log); atom log not sealed or pushed; \
             other machines: not visible until `ljos sync`"
        ),
        "{out}"
    );
    assert!(!out.contains("async git flush scheduled"), "{out}");
    assert!(!out.contains("sync: off"), "{out}");
}

#[test]
fn finish_in_sidecar_log_mode_with_remote_and_push_on_schedules_push() {
    let world = World::new(true);
    let sitting = world.run(
        &["sitting", ISSUE],
        &[
            ("LJOS_TRACKER_GIT_NO_SPAWN", "1"),
            ("LJOS_TRACKER_GIT_PUSH", "1"),
        ],
    );
    assert!(sitting.status.success(), "{}", combined(&sitting));

    let finished = world.run(
        &["finish", ISSUE, "--verbose"],
        &[
            ("LJOS_TRACKER_GIT_MAX_WRITES", "1"),
            ("LJOS_TRACKER_GIT_PUSH", "1"),
        ],
    );
    let out = combined(&finished);
    assert!(finished.status.success(), "{out}");
    assert!(
        out.contains(
            "saved locally in sidecar; background git commit and push scheduled; \
             other machines: not visible until flush finishes"
        ),
        "{out}"
    );
    assert!(
        out.contains(
            "sync: skipped (tracker_git=log); atom log not sealed or pushed; \
             other machines: not visible until `ljos sync`"
        ),
        "{out}"
    );
    assert!(!out.contains("async git flush scheduled"), "{out}");
    assert!(!out.contains("sync: off"), "{out}");
}

#[test]
fn finish_in_sidecar_log_mode_without_remote_reports_no_git_remote_in_json() {
    let world = World::new(false);
    let sitting = world.run(
        &["sitting", ISSUE],
        &[
            ("LJOS_TRACKER_GIT_NO_SPAWN", "1"),
            ("LJOS_TRACKER_GIT_PUSH", "1"),
        ],
    );
    assert!(sitting.status.success(), "{}", combined(&sitting));

    let finished = world.run(
        &["finish", ISSUE, "--json"],
        &[
            ("LJOS_TRACKER_GIT_MAX_WRITES", "1"),
            ("LJOS_TRACKER_GIT_PUSH", "1"),
        ],
    );
    let out = combined(&finished);
    assert!(finished.status.success(), "{out}");
    let json: serde_json::Value = serde_json::from_slice(&finished.stdout).unwrap();
    let tracker_lines: Vec<&str> = json["tracker_git"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(serde_json::Value::as_str)
        .collect();
    let sync_lines: Vec<&str> = json["sync"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(serde_json::Value::as_str)
        .collect();
    assert!(
        tracker_lines.iter().any(|l| l.contains(
            "background local git commit scheduled; \
             other machines: not visible (no git remote)"
        )),
        "{json}"
    );
    assert!(
        sync_lines
            .iter()
            .any(|l| l.starts_with("sync: skipped (tracker_git=log)")),
        "{json}"
    );
    assert!(
        !tracker_lines
            .iter()
            .any(|l| l.contains("async git flush scheduled")),
        "{json}"
    );
    assert!(
        !sync_lines.iter().any(|l| l.contains("sync: off")),
        "{json}"
    );
}

#[test]
fn finish_in_sidecar_log_mode_push_on_non_default_target_skips_push() {
    let world = World::new(true);
    run_git(&world.tracker, &["config", "push.default", "upstream"]);
    run_git(
        &world.tracker,
        &["push", "-q", "-u", "origin", "main:feature"],
    );
    let sitting = world.run(
        &["sitting", ISSUE],
        &[
            ("LJOS_TRACKER_GIT_NO_SPAWN", "1"),
            ("LJOS_TRACKER_GIT_PUSH", "1"),
        ],
    );
    assert!(sitting.status.success(), "{}", combined(&sitting));

    let finished = world.run(
        &["finish", ISSUE, "--verbose"],
        &[
            ("LJOS_TRACKER_GIT_MAX_WRITES", "1"),
            ("LJOS_TRACKER_GIT_PUSH", "1"),
        ],
    );
    let out = combined(&finished);
    assert!(finished.status.success(), "{out}");
    assert!(
        out.contains(
            "saved locally in sidecar; background local git commit scheduled; \
             push skipped (push target is not origin default branch); \
             other machines: not visible"
        ),
        "{out}"
    );
    assert!(out.contains("sync: skipped (tracker_git=log)"), "{out}");
    assert!(
        !out.contains("background git commit and push scheduled"),
        "{out}"
    );
    assert!(!out.contains("not visible until flush finishes"), "{out}");
    assert!(!out.contains("async git flush scheduled"), "{out}");
    assert!(!out.contains("sync: off"), "{out}");
}

#[test]
fn finish_in_sidecar_log_mode_push_on_does_not_wait_on_the_remote() {
    let world = World::new(true);
    run_git(&world.tracker, &["remote", "set-head", "origin", "-d"]);
    run_git(
        &world.tracker,
        &[
            "config",
            "remote.origin.uploadpack",
            "sleep 20; git-upload-pack",
        ],
    );
    let sitting = world.run(
        &["sitting", ISSUE],
        &[
            ("LJOS_TRACKER_GIT_NO_SPAWN", "1"),
            ("LJOS_TRACKER_GIT_PUSH", "1"),
        ],
    );
    assert!(sitting.status.success(), "{}", combined(&sitting));

    let started = Instant::now();
    let finished = world.run(
        &["finish", ISSUE, "--verbose"],
        &[
            ("LJOS_TRACKER_GIT_MAX_WRITES", "1"),
            ("LJOS_TRACKER_GIT_PUSH", "1"),
        ],
    );
    let took = started.elapsed();
    let out = combined(&finished);
    assert!(finished.status.success(), "{out}");
    assert!(
        took < Duration::from_secs(10),
        "finish waited {took:?} on the remote:\n{out}"
    );
    assert!(
        out.contains(
            "saved locally in sidecar; background git commit scheduled; \
             push follows if origin's default branch is the push target; \
             other machines: not visible until flush finishes"
        ),
        "{out}"
    );
    assert!(!out.contains("push skipped"), "{out}");
}

#[test]
fn finish_in_sidecar_log_mode_push_on_unpushed_non_tracker_commit_skips_push() {
    let _env_read = ljos_test_boot::env_read_lock();
    let world = World::new(true);
    let remote = world.root.path().join("remote.git");
    let remote_before = run_git(&remote, &["rev-parse", "main"]);

    #[expect(
        clippy::disallowed_methods,
        reason = "writes test fixture non-tracker file outside git hook code"
    )]
    std::fs::write(world.tracker.join("notes.txt"), "local work\n").unwrap();
    run_git(&world.tracker, &["add", "notes.txt"]);
    run_git(
        &world.tracker,
        &["commit", "-q", "-m", "local non-tracker edit"],
    );

    let sitting = world.run(
        &["sitting", ISSUE],
        &[
            ("LJOS_TRACKER_GIT_NO_SPAWN", "1"),
            ("LJOS_TRACKER_GIT_PUSH", "1"),
        ],
    );
    assert!(sitting.status.success(), "{}", combined(&sitting));

    let finished = world.run(
        &["finish", ISSUE, "--verbose"],
        &[
            ("LJOS_TRACKER_GIT_MAX_WRITES", "1"),
            ("LJOS_TRACKER_GIT_PUSH", "1"),
        ],
    );
    let out = combined(&finished);
    assert!(finished.status.success(), "{out}");
    assert!(
        out.contains(
            "saved locally in sidecar; background local git commit scheduled; \
             push skipped (unpushed non-tracker commits); \
             other machines: not visible"
        ),
        "{out}"
    );
    assert!(out.contains("sync: skipped (tracker_git=log)"), "{out}");
    assert!(
        !out.contains("background git commit and push scheduled"),
        "{out}"
    );
    assert!(!out.contains("not visible until flush finishes"), "{out}");
    assert!(!out.contains("async git flush scheduled"), "{out}");
    assert!(!out.contains("sync: off"), "{out}");

    let deadline = Instant::now() + Duration::from_secs(15);
    let mut local_commits = 2usize;
    while Instant::now() < deadline {
        local_commits = run_git(&world.tracker, &["rev-list", "--count", "HEAD"])
            .trim()
            .parse()
            .unwrap_or(2);
        if local_commits >= 3 {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(
        local_commits >= 3,
        "local flush commit missing: {local_commits}"
    );
    std::thread::sleep(Duration::from_millis(200));

    let remote_after = run_git(&remote, &["rev-parse", "main"]);
    let remote_log = run_git(&remote, &["log", "--format=%s", "main"]);
    assert_eq!(
        remote_after, remote_before,
        "remote main advanced:\n{remote_log}"
    );
    assert!(
        !remote_log.contains(ISSUE),
        "remote main has ticket:\n{remote_log}"
    );
    assert!(
        !remote_log.contains("local non-tracker edit"),
        "{remote_log}"
    );
}
