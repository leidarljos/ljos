//! `ljos finish` on a ticket another seat holds is one sentence.
//!
//! The sentence names that seat and `ljos send`. It does not talk about a
//! session node, an env file, or `--assignee`.

ljos_test_boot::harness!();

use std::path::Path;
use std::process::{Command, Stdio};

fn script(dir: &Path, name: &str, body: &str) {
    let path = dir.join(name);
    ljos_cli::install_executable(&path, body).unwrap();
}

#[test]
fn finish_of_another_seats_ticket_says_send() {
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
        "#!/bin/sh\ncase \"$1\" in\n  get) echo 'gen=2 assignee=0123456789abcdef0123456789abcdef state=claimed' ;;\n  complete|release) echo \"$1: not assignee\" >&2; exit 1 ;;\n  *) exit 0 ;;\nesac\n",
    );
    script(
        dir.path(),
        "vissue",
        "#!/bin/sh\ncase \"$1\" in\n  show) echo '{\"id\":\"demo-uqy6\",\"state\":\"STARTED\",\"claimed_by\":\"alice\"}' ;;\nesac\nexit 0\n",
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
        .env("LJOS_TEST_HOSTNAME", "laptop")
        .current_dir(dir.path())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!out.status.success(), "{text}");
    assert!(
        text.contains(
            "demo-uqy6 is held by another (alice), not by bob, so run `ljos send alice TEXT`."
        ),
        "{text}"
    );
    assert!(!text.contains("session node"), "{text}");
    assert!(!text.contains("LJOS_SESSION_ID"), "{text}");
    assert!(!text.contains("--assignee"), "{text}");
}
