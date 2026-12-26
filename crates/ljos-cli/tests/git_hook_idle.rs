//! `ljos git-hook NAME` for a hook ljos does nothing with exits at once,
//! silent, and a hook it acts on does not send or report the note queue.

use std::time::{Duration, Instant};

fn ljos(home: &std::path::Path, args: &[&str]) -> (std::process::Output, Duration) {
    let started = Instant::now();
    let out = ljos_cli::program(env!("CARGO_BIN_EXE_ljos"))
        .expect("ljos is not a writing program")
        .args(args)
        .current_dir(home)
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_STATE_HOME", home.join("state"))
        .env("XDG_RUNTIME_DIR", home.join("run"))
        // Nothing listens here: a call that reaches the pack would wait or complain.
        .env("PACKSET_URL", "http://127.0.0.1:9")
        .env("INSIDE_MEMORY_URL", "http://127.0.0.1:9")
        .output()
        .expect("ljos runs");
    (out, started.elapsed())
}

#[test]
fn a_hook_ljos_does_nothing_for_is_silent_and_immediate() {
    let home = tempfile::tempdir().unwrap();
    for name in [
        "reference-transaction",
        "post-index-change",
        "prepare-commit-msg",
        "commit-msg",
        "post-checkout",
        "fsmonitor-watchman",
    ] {
        let (out, took) = ljos(home.path(), &["git-hook", name, "committed"]);
        assert!(out.status.success(), "{name}: {out:?}");
        assert!(out.stdout.is_empty(), "{name}: {out:?}");
        assert!(out.stderr.is_empty(), "{name}: {out:?}");
        assert!(took < Duration::from_secs(1), "{name} took {took:?}");
    }
    // It read nothing, so it created nothing.
    assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0);
}

#[test]
fn the_names_ljos_acts_on_are_the_booking_and_the_gating_hooks() {
    for name in ["pre-commit", "pre-push", "post-commit", "post-rewrite"] {
        assert!(ljos_cli::git_hooks::acts_on(name), "{name}");
        assert!(!ljos_cli::git_hooks::idle(name), "{name}");
    }
    for name in ["reference-transaction", "post-index-change", "commit-msg"] {
        assert!(ljos_cli::git_hooks::idle(name), "{name}");
    }
    // A name install does not write is not idle: it reaches the parser.
    assert!(!ljos_cli::git_hooks::idle("not-a-hook"));
}

#[test]
fn a_hook_ljos_acts_on_says_nothing_about_the_queue() {
    let home = tempfile::tempdir().unwrap();
    let (out, _) = ljos(home.path(), &["git-hook", "pre-commit"]);
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(!said.contains("still queued"), "{said}");
}
