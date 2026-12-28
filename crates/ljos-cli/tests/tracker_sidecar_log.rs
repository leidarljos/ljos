//! End-to-end integration tests for `LJOS_TRACKER_GIT=log` (`stackhands/rfc9162`
//! sidecar pack at `.sidecar/pack`, `ljos tracker status|log|verify|flush`,
//! sans-git mode, `ljos sync` flushing, and lock-coalesced background auto-flush).

ljos_test_boot::harness!();

#[path = "common/git.rs"]
mod isolated_git;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

struct Sandbox {
    _dir: tempfile::TempDir,
    home: PathBuf,
    tracker: PathBuf,
    key: PathBuf,
}

impl Sandbox {
    fn new(init_git: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let tracker = dir.path().join("tracker");
        let key = dir.path().join("tracker-log.key");
        std::fs::create_dir_all(home.join(".config/ljos")).unwrap();
        std::fs::create_dir_all(home.join(".local/share")).unwrap();
        std::fs::create_dir_all(home.join(".local/state")).unwrap();
        std::fs::create_dir_all(home.join(".cache")).unwrap();
        std::fs::create_dir_all(tracker.join("Software/demo")).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes test fixture vissue.toml outside git hook code"
        )]
        std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes test fixture issues.org outside git hook code"
        )]
        std::fs::write(
            tracker.join("Software/demo/issues.org"),
            "#+TITLE: demo\n#+VISSUE: 1\n#+CATEGORY: demo\n\
             #+TODO: TODO STARTED | DONE CANCELLED\n\n\
             * TODO [#A] Sidecar sample\n:PROPERTIES:\n:ID:         demo-s1d2\n:END:\n",
        )
        .unwrap();
        if init_git {
            run_git(&tracker, &["init", "-q"]);
            run_git(
                &tracker,
                &["config", "user.email", "tester@example.invalid"],
            );
            run_git(&tracker, &["config", "user.name", "Tester"]);
            run_git(&tracker, &["add", "."]);
            run_git(&tracker, &["commit", "-q", "-m", "init tracker"]);
        }
        Self {
            _dir: dir,
            home,
            tracker,
            key,
        }
    }

    fn ljos(&self, args: &[&str], extra_env: &[(&str, &str)]) -> Output {
        #[expect(
            clippy::disallowed_methods,
            reason = "starts the built ljos binary in an integration test"
        )]
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ljos"));
        cmd.args(args)
            .current_dir(&self.tracker)
            .env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", self.home.join(".config"))
            .env("XDG_DATA_HOME", self.home.join(".local/share"))
            .env("XDG_STATE_HOME", self.home.join(".local/state"))
            .env("XDG_CACHE_HOME", self.home.join(".cache"))
            .env("XDG_RUNTIME_DIR", &self.home)
            .env("VISSUE_ROOT", &self.tracker)
            .env("ISSUE_ROOT", &self.tracker)
            .env("VISSUE_NO_ROUTE", "1")
            .env("PACKSET_URL", "off")
            .env("LJOS_HOOKD", "off")
            .env("LJOS_SEAT", "ada")
            .env("LJOS_TRACKER_GIT", "log")
            .env("LJOS_TRACKER_LOG_KEY", &self.key)
            .env("LJOS_TRACKER_GIT_PUSH", "0")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .stdin(Stdio::null());
        for (k, v) in extra_env {
            cmd.env(k, v);
        }
        cmd.output().unwrap()
    }
}

fn run_git(dir: &Path, args: &[&str]) -> String {
    let out = isolated_git::command()
        .current_dir(dir)
        .args(args)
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
fn git_mode_logs_in_rfc9162_sidecar_and_flushes_in_one_batched_commit() {
    let sb = Sandbox::new(true);
    let no_spawn = &[("LJOS_TRACKER_GIT_NO_SPAWN", "1")];

    // Two hot-path writes should append to `.sidecar/pack` without creating any git commit.
    let n1 = sb.ljos(&["note", "demo-s1d2", "first sidecar note"], no_spawn);
    assert!(n1.status.success(), "note 1 failed:\n{}", combined(&n1));
    let n2 = sb.ljos(&["note", "demo-s1d2", "second sidecar note"], no_spawn);
    assert!(n2.status.success(), "note 2 failed:\n{}", combined(&n2));

    assert_eq!(
        run_git(&sb.tracker, &["rev-list", "--count", "HEAD"]).trim(),
        "1",
        "hot-path writes must not create synchronous git commits"
    );
    assert!(
        sb.tracker.join(".sidecar/pack").is_file(),
        "expected stackhands rfc9162 sidecar pack at .sidecar/pack"
    );
    let status_out = run_git(&sb.tracker, &["status", "--porcelain"]);
    assert!(
        !status_out.contains(".sidecar"),
        ".sidecar must stay excluded from git status:\n{status_out}"
    );

    // `ljos tracker status --json` and `ljos tracker log --json` reflect the two writes.
    let st_out = sb.ljos(&["tracker", "status", "--json"], no_spawn);
    assert!(st_out.status.success(), "status:\n{}", combined(&st_out));
    let st: serde_json::Value = serde_json::from_slice(&st_out.stdout).unwrap();
    assert_eq!(st["log_mode_active"], true);
    assert_eq!(st["pack_exists"], true);
    assert!(st["unflushed_writes"].as_u64().unwrap_or(0) >= 2);

    let log_out = sb.ljos(&["tracker", "log", "--json"], no_spawn);
    assert!(log_out.status.success(), "log:\n{}", combined(&log_out));
    let entries: Vec<serde_json::Value> = serde_json::from_slice(&log_out.stdout).unwrap();
    assert!(
        entries.len() >= 2,
        "expected >= 2 sidecar log entries: {entries:?}"
    );

    // Flush seals a C2SP checkpoint and lands all unflushed writes in one git commit.
    let flush_out = sb.ljos(&["tracker", "flush", "--no-push", "--json"], no_spawn);
    assert!(
        flush_out.status.success(),
        "flush:\n{}",
        combined(&flush_out)
    );
    let flush: serde_json::Value = serde_json::from_slice(&flush_out.stdout).unwrap();
    assert_eq!(flush["skipped"], false);
    assert_eq!(flush["committed_paths"], 1);
    assert!(flush["git_commit"].as_str().is_some());
    assert_eq!(
        run_git(&sb.tracker, &["rev-list", "--count", "HEAD"]).trim(),
        "2"
    );
    let body = run_git(&sb.tracker, &["log", "-1", "--format=%B"]);
    assert!(body.contains("RFC9162-Origin:"), "{body}");
    assert!(body.contains("RFC9162-Size:"), "{body}");
    assert!(body.contains("RFC9162-Root:"), "{body}");
    assert!(body.contains("RFC9162-Verifier:"), "{body}");

    // `ljos tracker verify --json` verifies checkpoint signature, consistency, inclusion, and blobs.
    let ver_out = sb.ljos(&["tracker", "verify", "--json"], no_spawn);
    assert!(ver_out.status.success(), "verify:\n{}", combined(&ver_out));
    let ver: serde_json::Value = serde_json::from_slice(&ver_out.stdout).unwrap();
    assert_eq!(ver["ok"], true);
    assert_eq!(ver["checkpoint_verified"], true);
    assert_eq!(ver["consistency_verified"], true);
    assert!(ver["entries_checked"].as_u64().unwrap_or(0) >= 2);
    assert!(ver["blobs_checked"].as_u64().unwrap_or(0) >= 2);

    // Native stackhands `rfc9162_log::store::Index` and C2SP checkpoint verifier
    // can directly read and verify the exact `.sidecar/pack` written by ljos.
    let pack_store = rfc9162_tiles::PackStore::open_read(sb.tracker.join(".sidecar/pack")).unwrap();
    let tree_state = rfc9162_tiles::log::TreeState::read(&pack_store)
        .unwrap()
        .expect("tree state present");
    assert_eq!(tree_state.size, ver["tree_size"].as_u64().unwrap());
    let index_view = rfc9162_log::store::Index::at(
        &pack_store,
        tree_state.size,
        tree_state.root,
        rfc9162_log::sidecar::sidecar_keys(),
    )
    .unwrap();
    let indexed_hits = index_view.find(b"path=Software/demo/issues.org").unwrap();
    assert!(
        indexed_hits.len() >= 2,
        "expected >= 2 indexed path hits via stackhands rfc9162-log Index::at"
    );

    // Indexed `--path` log and verify queries exercise `Index::at`.
    let path_log = sb.ljos(
        &[
            "tracker",
            "log",
            "--path",
            "Software/demo/issues.org",
            "--json",
        ],
        no_spawn,
    );
    assert!(
        path_log.status.success(),
        "path log:\n{}",
        combined(&path_log)
    );
    let path_entries: Vec<serde_json::Value> = serde_json::from_slice(&path_log.stdout).unwrap();
    assert!(path_entries.len() >= 2);

    let path_ver = sb.ljos(
        &[
            "tracker",
            "verify",
            "--path",
            "Software/demo/issues.org",
            "--json",
        ],
        no_spawn,
    );
    assert!(
        path_ver.status.success(),
        "path verify:\n{}",
        combined(&path_ver)
    );
    let path_ver_json: serde_json::Value = serde_json::from_slice(&path_ver.stdout).unwrap();
    assert_eq!(path_ver_json["ok"], true);
    assert!(path_ver_json["entries_checked"].as_u64().unwrap_or(0) >= 2);

    // If `rfc9162-sidecar` binary from stackhands/rfc9162 is installed on PATH,
    // verify direct CLI interoperability against `.sidecar/pack`.
    if let Ok(sidecar_bin) = which::which("rfc9162-sidecar") {
        let verifier = flush["checkpoint_verifier"].as_str().unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "verifies interoperability with stackhands rfc9162-sidecar CLI in integration test"
        )]
        let sc_out = Command::new(sidecar_bin)
            .args(["verify", "--dir"])
            .arg(&sb.tracker)
            .args(["--trusted", verifier, "--path", "Software/demo/issues.org"])
            .output()
            .unwrap();
        assert!(
            sc_out.status.success(),
            "rfc9162-sidecar verify failed:\n{}",
            combined(&sc_out)
        );
    }

    // A `--no-git` flush inside a git checkout seals a checkpoint without
    // clearing pending git paths; the subsequent real flush commits them.
    let n3 = sb.ljos(&["note", "demo-s1d2", "third sidecar note"], no_spawn);
    assert!(n3.status.success(), "note 3:\n{}", combined(&n3));
    let no_git_flush = sb.ljos(&["tracker", "flush", "--no-git", "--json"], no_spawn);
    assert!(
        no_git_flush.status.success(),
        "no-git flush:\n{}",
        combined(&no_git_flush)
    );
    let st_after_nogit = sb.ljos(&["tracker", "status", "--json"], no_spawn);
    let st_ng: serde_json::Value = serde_json::from_slice(&st_after_nogit.stdout).unwrap();
    assert!(
        st_ng["unflushed_writes"].as_u64().unwrap_or(0) >= 1,
        "--no-git inside a git checkout must keep paths pending for git flush: {st_ng}"
    );
    let final_flush = sb.ljos(&["tracker", "flush", "--no-push", "--json"], no_spawn);
    assert!(
        final_flush.status.success(),
        "final flush:\n{}",
        combined(&final_flush)
    );
    assert_eq!(
        run_git(&sb.tracker, &["rev-list", "--count", "HEAD"]).trim(),
        "3"
    );
}

#[test]
fn sans_git_tracker_records_checkpoints_and_verifies_without_git() {
    let sb = Sandbox::new(false);
    let no_spawn = &[("LJOS_TRACKER_GIT_NO_SPAWN", "1")];

    let n1 = sb.ljos(&["note", "demo-s1d2", "sans-git write one"], no_spawn);
    assert!(n1.status.success(), "note 1:\n{}", combined(&n1));
    assert!(!sb.tracker.join(".git").exists());
    assert!(sb.tracker.join(".sidecar/pack").is_file());

    let flush = sb.ljos(&["tracker", "flush", "--json"], no_spawn);
    assert!(flush.status.success(), "flush:\n{}", combined(&flush));
    let report: serde_json::Value = serde_json::from_slice(&flush.stdout).unwrap();
    assert_eq!(report["skipped"], false);
    assert!(report["git_commit"].is_null());
    assert!(report["checkpoint_origin"].as_str().is_some());

    let n2 = sb.ljos(&["note", "demo-s1d2", "sans-git write two"], no_spawn);
    assert!(n2.status.success(), "note 2:\n{}", combined(&n2));

    let ver_out = sb.ljos(&["tracker", "verify", "--json"], no_spawn);
    assert!(ver_out.status.success(), "verify:\n{}", combined(&ver_out));
    let ver: serde_json::Value = serde_json::from_slice(&ver_out.stdout).unwrap();
    assert_eq!(ver["ok"], true);
    assert_eq!(ver["checkpoint_verified"], true);
    assert_eq!(ver["consistency_verified"], true);
    assert!(ver["entries_checked"].as_u64().unwrap_or(0) >= 2);
}

#[test]
fn a_commit_observer_sees_the_checkpoint_before_git_settles_the_batch() {
    let sb = Sandbox::new(true);
    let no_spawn = &[("LJOS_TRACKER_GIT_NO_SPAWN", "1")];
    let note = sb.ljos(&["note", "demo-s1d2", "checkpoint order"], no_spawn);
    assert!(note.status.success(), "note:\n{}", combined(&note));

    // The hook runs after HEAD moves and before the flush can settle the batch.
    ljos_cli::install_executable(
        &sb.tracker.join(".git/hooks/post-commit"),
        "#!/bin/sh\ncat .sidecar/ljos-state.json > .git/at-commit.json\n",
    )
    .unwrap();
    let out = sb.ljos(&["tracker", "flush", "--no-push", "--json"], no_spawn);
    assert!(out.status.success(), "flush:\n{}", combined(&out));
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(report["git_commit"].is_string());
    assert!(report["checkpoint_verifier"].is_string());
    assert!(report["log_size"].as_u64().unwrap() > 0);

    let read = |name: &str| -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(sb.tracker.join(name)).unwrap()).unwrap()
    };
    let seen = read(".git/at-commit.json");
    assert_eq!(seen["last_checkpoint_size"], report["log_size"]);
    assert_eq!(seen["last_checkpoint_root"], report["log_root"]);
    assert_eq!(seen["last_checkpoint_origin"], report["checkpoint_origin"]);
    assert_eq!(
        seen["last_checkpoint_verifier"],
        report["checkpoint_verifier"]
    );
    assert_eq!(seen["last_git_flush_size"], 0);
    assert_eq!(seen["unflushed_writes"], report["committed_writes"]);
    assert!(seen["unflushed_writes"].as_u64().unwrap() > 0);

    let settled = read(".sidecar/ljos-state.json");
    assert_eq!(settled["last_git_flush_size"], report["log_size"]);
    assert_eq!(settled["last_git_commit"], report["git_commit"]);
    assert_eq!(settled["unflushed_writes"], 0);
}

#[test]
fn auto_flush_threshold_spawns_coalesced_background_git_commit() {
    let sb = Sandbox::new(true);
    let env = &[("LJOS_TRACKER_GIT_MAX_WRITES", "2")];

    let n1 = sb.ljos(&["note", "demo-s1d2", "threshold write 1"], env);
    assert!(n1.status.success(), "note 1:\n{}", combined(&n1));
    assert_eq!(
        run_git(&sb.tracker, &["rev-list", "--count", "HEAD"]).trim(),
        "1"
    );

    let n2 = sb.ljos(&["note", "demo-s1d2", "threshold write 2"], env);
    assert!(n2.status.success(), "note 2:\n{}", combined(&n2));

    // Wait up to 15s for the detached background `ljos tracker flush --background --quiet` to finish.
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut commits = 1usize;
    while Instant::now() < deadline {
        commits = run_git(&sb.tracker, &["rev-list", "--count", "HEAD"])
            .trim()
            .parse()
            .unwrap_or(1);
        if commits >= 2 {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(
        commits, 2,
        "background auto-flush did not land a batched commit within 15s"
    );

    let ver_out = sb.ljos(
        &["tracker", "verify", "--json"],
        &[("LJOS_TRACKER_GIT_NO_SPAWN", "1")],
    );
    assert!(ver_out.status.success(), "verify:\n{}", combined(&ver_out));
    let ver: serde_json::Value = serde_json::from_slice(&ver_out.stdout).unwrap();
    assert_eq!(ver["ok"], true);
    assert_eq!(ver["checkpoint_verified"], true);
    assert_eq!(ver["consistency_verified"], true);
}

#[test]
fn ljos_toml_tracker_git_log_activates_sidecar_without_env() {
    let sb = Sandbox::new(true);
    #[expect(
        clippy::disallowed_methods,
        reason = "writes test fixture ljos.toml outside git hook code"
    )]
    std::fs::write(
        sb.home.join(".config/ljos/ljos.toml"),
        "tracker_git = \"log\"\n",
    )
    .unwrap();

    #[expect(
        clippy::disallowed_methods,
        reason = "starts the built ljos binary in an integration test"
    )]
    let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["note", "demo-s1d2", "config-driven sidecar write"])
        .current_dir(&sb.tracker)
        .env("HOME", &sb.home)
        .env("XDG_CONFIG_HOME", sb.home.join(".config"))
        .env("XDG_DATA_HOME", sb.home.join(".local/share"))
        .env("XDG_STATE_HOME", sb.home.join(".local/state"))
        .env("XDG_CACHE_HOME", sb.home.join(".cache"))
        .env("XDG_RUNTIME_DIR", &sb.home)
        .env("VISSUE_ROOT", &sb.tracker)
        .env("ISSUE_ROOT", &sb.tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("PACKSET_URL", "off")
        .env("LJOS_HOOKD", "off")
        .env("LJOS_SEAT", "ada")
        .env_remove("LJOS_TRACKER_GIT")
        .env("LJOS_TRACKER_GIT_NO_SPAWN", "1")
        .env("LJOS_TRACKER_LOG_KEY", &sb.key)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(out.status.success(), "note failed:\n{}", combined(&out));
    assert_eq!(
        run_git(&sb.tracker, &["rev-list", "--count", "HEAD"]).trim(),
        "1",
        "ljos.toml tracker_git = \"log\" must skip hot-path git commit"
    );
    assert!(sb.tracker.join(".sidecar/pack").is_file());
}
