//! `ljos finish` that runs out of time names `ljos show ID`.
//!
//! `LJOS_CALL_TIMEOUT` stops a sleeping `claimdag`. The stall line is
//! followed by the finish `next:` line.

ljos_test_boot::harness!();

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;

fn script(dir: &Path, name: &str, body: &str) {
    let path = dir.join(name);
    ljos_cli::install_executable(&path, body).unwrap();
}

#[test]
fn finish_that_runs_out_of_time_names_ljos_show() {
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
        .env("PATH", &path)
        .env("HOME", &home)
        .env("XDG_RUNTIME_DIR", home.join("run"))
        .env("VISSUE_ROOT", &tracker)
        .env("LJOS_SEAT", "bob")
        .env("LJOS_TRACKER_GIT", "off")
        .env("PACKSET_URL", "off")
        .env("LJOS_HOOKD", "off")
        .env("LJOS_CALL_TIMEOUT", "1")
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
