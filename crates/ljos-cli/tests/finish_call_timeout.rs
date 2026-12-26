//! `ljos finish` that runs out of time names `ljos show ID`.
//!
//! `LJOS_CALL_TIMEOUT` stops a sleeping `claimdag`. The stall line is
//! followed by the finish `next:` line. `LJOS_CLAIM_GRAPH_WAIT` holds
//! the finish on the graph longer.

ljos_test_boot::harness!();

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;

fn script(dir: &Path, name: &str, body: &str) {
    let path = dir.join(name);
    ljos_cli::install_executable(&path, body).unwrap();
}

/// `ljos finish demo-uqy6` against a `claimdag` that sleeps, with
/// `extra` added to the seat's environment. Returns the time it took,
/// its stdout and stderr together, and its exit code.
fn finish_with_a_sleeping_graph(
    extra: &[(&str, &str)],
) -> (std::time::Duration, String, Option<i32>) {
    let dir = tempfile::tempdir().unwrap();
    let tracker = dir.path().join("tracker");
    let project = tracker.join("Software/demo");
    std::fs::create_dir_all(&project).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        project.join("issues.org"),
        "\
#+TITLE: demo
#+VISSUE: 1
#+CATEGORY: demo
#+TODO: TODO STARTED | DONE CANCELLED

* STARTED [#C] Pick a codec
:PROPERTIES:
:ID:         demo-uqy6
:CLAIMED_BY: alice
:END:
",
    )
    .unwrap();
    script(dir.path(), "claimdag", "#!/bin/sh\nexec sleep 30\n");
    script(
        dir.path(),
        "vissue",
        "#!/bin/sh\ncase \"$1\" in\n  show) echo '{\"id\":\"demo-uqy6\",\"state\":\"STARTED\",\"claimed_by\":\"alice\"}' ;;\nesac\nexit 0\n",
    );
    script(dir.path(), "packset", "#!/bin/sh\nexit 1\n");
    let home = dir.path().join("home");
    std::fs::create_dir_all(home.join("run")).unwrap();
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    let started = Instant::now();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["finish", "demo-uqy6"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", &home)
        .env("XDG_RUNTIME_DIR", home.join("run"))
        .env("VISSUE_ROOT", &tracker)
        .env("LJOS_SEAT", "bob")
        .env("LJOS_TRACKER_GIT", "off")
        .env("PACKSET_URL", "off")
        .env("LJOS_HOOKD", "off")
        .envs(extra.iter().copied())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(dir.path())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let took = started.elapsed();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (took, text, out.status.code())
}

#[test]
fn finish_that_runs_out_of_time_names_ljos_show() {
    let (took, text, _) = finish_with_a_sleeping_graph(&[("LJOS_CALL_TIMEOUT", "1")]);
    assert!(
        took < std::time::Duration::from_secs(8),
        "finish waited {took:?}\n{text}"
    );
    assert!(text.contains("claim graph did not answer in 1s"), "{text}");
    assert!(
        text.lines()
            .any(|line| line.trim() == ljos_cli::FINISH_TIMEOUT_NEXT_CLI),
        "{text}"
    );
}

/// `LJOS_CLAIM_GRAPH_WAIT` gives a sleeping claim graph 5 s instead of the
/// default 3 s, and the stall line names the 5 s it waited.
#[test]
fn a_raised_claim_graph_wait_holds_the_finish_longer() {
    let (took, text, _) =
        finish_with_a_sleeping_graph(&[("LJOS_CLAIM_GRAPH_WAIT", "5"), ("LJOS_CALL_TIMEOUT", "8")]);
    assert!(text.contains("claim graph did not answer in 5s"), "{text}");
    assert!(
        took >= std::time::Duration::from_secs(4) && took < std::time::Duration::from_secs(20),
        "finish waited {took:?}\n{text}"
    );
}

/// A 3 s `LJOS_CALL_TIMEOUT` inside a 5 s claim graph wait, which is less
/// than twice the timeout, still ends the finish on its stall line, and
/// the finish exits 1. The 3s in that line, not the clock, shows the call
/// timeout ended the wait. The clock bound only catches a hang.
#[test]
fn a_shorter_call_timeout_ends_a_finish_whose_graph_wait_is_under_twice_it() {
    let (took, text, code) =
        finish_with_a_sleeping_graph(&[("LJOS_CLAIM_GRAPH_WAIT", "5"), ("LJOS_CALL_TIMEOUT", "3")]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("claim graph did not answer in 3s"), "{text}");
    assert!(
        !text.contains("a later call settles the claim graph"),
        "{text}"
    );
    assert!(
        text.lines()
            .any(|line| line.trim() == ljos_cli::FINISH_TIMEOUT_NEXT_CLI),
        "{text}"
    );
    assert!(
        took < std::time::Duration::from_secs(20),
        "finish waited {took:?}
{text}"
    );
}

/// `ljos finish ID --gen` with a sleeping `claimdag` and `LJOS_CALL_TIMEOUT`
/// unset returns the stall. The stall line and the `ljos show ID` line are
/// two stderr lines.
#[test]
fn finish_gen_stall_prints_the_show_line_on_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let tracker = dir.path().join("tracker");
    let project = tracker.join("Software/demo");
    std::fs::create_dir_all(&project).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        project.join("issues.org"),
        "\
#+TITLE: demo
#+VISSUE: 1
#+CATEGORY: demo
#+TODO: TODO STARTED | DONE CANCELLED

* STARTED [#C] Pick a codec
:PROPERTIES:
:ID:         demo-uqy6
:CLAIMED_BY: alice
:END:
",
    )
    .unwrap();
    script(dir.path(), "claimdag", "#!/bin/sh\nexec sleep 30\n");
    script(
        dir.path(),
        "vissue",
        "#!/bin/sh\ncase \"$1\" in\n  show) echo '{\"id\":\"demo-uqy6\",\"state\":\"STARTED\",\"claimed_by\":\"alice\"}' ;;\nesac\nexit 0\n",
    );
    script(dir.path(), "packset", "#!/bin/sh\nexit 1\n");
    let home = dir.path().join("home");
    std::fs::create_dir_all(home.join("run")).unwrap();
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    let started = Instant::now();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["finish", "demo-uqy6", "--gen", "2"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", &home)
        .env("XDG_RUNTIME_DIR", home.join("run"))
        .env("VISSUE_ROOT", &tracker)
        .env("LJOS_SEAT", "bob")
        .env("LJOS_TRACKER_GIT", "off")
        .env("PACKSET_URL", "off")
        .env("LJOS_HOOKD", "off")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(dir.path())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let took = started.elapsed();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        took < std::time::Duration::from_secs(20),
        "finish waited {took:?}\n{stderr}"
    );
    assert!(!out.status.success(), "{stderr}");
    let lines: Vec<_> = stderr.lines().map(str::trim).collect();
    assert!(
        lines
            .iter()
            .any(|line| line.contains("did not answer in ") && !line.contains("ljos show")),
        "{stderr}"
    );
    assert_eq!(
        lines
            .iter()
            .filter(|line| **line == ljos_cli::FINISH_TIMEOUT_NEXT_CLI)
            .count(),
        1,
        "{stderr}"
    );
}

/// A returned refusal whose text quotes `did not answer in ` does not print
/// `FINISH_TIMEOUT_NEXT_CLI`.
#[test]
fn finish_refusal_echoing_stall_phrase_omits_ljos_show() {
    let dir = tempfile::tempdir().unwrap();
    let tracker = dir.path().join("tracker");
    let project = tracker.join("Software/demo");
    std::fs::create_dir_all(&project).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        project.join("issues.org"),
        "\
#+TITLE: demo
#+VISSUE: 1
#+CATEGORY: demo
#+TODO: TODO STARTED | DONE CANCELLED

* STARTED [#C] Pick a codec
:PROPERTIES:
:ID:         demo-uqy6
:CLAIMED_BY: alice
:END:
",
    )
    .unwrap();
    script(
        dir.path(),
        "claimdag",
        "#!/bin/sh\necho 'ticket says did not answer in 60s'\nexit 0\n",
    );
    script(
        dir.path(),
        "vissue",
        concat!(
            "#!/bin/sh\ncase \"$1\" in\n",
            "  show) echo '{\"id\":\"demo-uqy6\",\"state\":\"STARTED\",",
            "\"claimed_by\":\"alice\"}' ;;\nesac\nexit 0\n",
        ),
    );
    script(dir.path(), "packset", "#!/bin/sh\nexit 1\n");
    let home = dir.path().join("home");
    std::fs::create_dir_all(home.join("run")).unwrap();
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["finish", "demo-uqy6", "--gen", "2"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", &home)
        .env("XDG_RUNTIME_DIR", home.join("run"))
        .env("VISSUE_ROOT", &tracker)
        .env("LJOS_SEAT", "bob")
        .env("LJOS_TRACKER_GIT", "off")
        .env("PACKSET_URL", "off")
        .env("LJOS_HOOKD", "off")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(dir.path())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{stderr}");
    assert!(stderr.contains("did not answer in 60s"), "{stderr}");
    assert!(
        !stderr
            .lines()
            .any(|line| line.trim() == ljos_cli::FINISH_TIMEOUT_NEXT_CLI),
        "{stderr}"
    );
}
