//! A person at a terminal sits as the seat they named.
//!
//! A conversation id on the shell, the one a runner left when it started
//! the terminal, does not add a session tag. The sitting line names the
//! seat. The same id with no terminal tags the holder.

ljos_test_boot::harness!();

#[path = "common/terminal.rs"]
mod terminal;

use std::path::Path;
use std::process::{Command, Stdio};

fn script(path: &Path, body: &str) {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).unwrap();
    }
    ljos_cli::install_executable(path, body).unwrap();
}

fn text_of(out: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// `ljos sitting --plan` in `shape`, with a Cursor conversation id set.
fn sit(shape: &str) -> std::process::Output {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let tracker = dir.path().join("tracker");
    let bin = dir.path().join("bin");
    let run = dir.path().join("run");
    for d in [&home, &tracker.join("Software"), &bin, &run] {
        std::fs::create_dir_all(d).unwrap();
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        home.join(".gitconfig"),
        "[user]\n\tname = Your Name\n\temail = you@example.com\n",
    )
    .unwrap();
    script(
        &bin.join("claimdag"),
        "#!/bin/sh\ncase \"$1\" in\n  claim|upsert) echo gen=2 ;;\n  list) echo '[]' ;;\n  get) echo 'not found' >&2; exit 1 ;;\nesac\nexit 0\n",
    );
    script(&bin.join("deedar"), "#!/bin/sh\necho head\nexit 0\n");
    script(
        &bin.join("vissue"),
        "#!/bin/sh\ncase \"$1\" in\n  identity) printf 'vissue test\\nroot=%s\\nprefix=Software\\n' \"$VISSUE_ROOT\" ;;\n  claim|note|update) echo ok ;;\n  show) printf '%s\\n' \"{\\\"id\\\":\\\"$2\\\",\\\"title\\\":\\\"Ship the codec\\\",\\\"state\\\":\\\"TODO\\\"}\" ;;\n  children) echo '[]' ;;\n  *) exit 0 ;;\nesac\n",
    );
    let args = [
        "sitting",
        "--plan",
        "Ship the codec",
        "-p",
        "day",
        "--",
        "measure the files",
        "pick a default",
        "write the note",
    ];
    let shaped = terminal::shape(shape, env!("CARGO_BIN_EXE_ljos"), &args);
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut cmd = Command::new(if shape == "terminal" {
        terminal::PYTHON
    } else {
        "setsid"
    });
    if shape == "terminal" {
        cmd.args(&shaped);
    } else {
        cmd.arg("-w").arg(env!("CARGO_BIN_EXE_ljos")).args(args);
    }
    cmd.env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("XDG_RUNTIME_DIR", &run)
        .env("VISSUE_ROOT", &tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_SEAT", "alice")
        .env("LJOS_TRACKER_GIT", "off")
        .env("LJOS_HOOKD", "off")
        .env("PACKSET_URL", "off")
        .env("PACKSET_AUTH", "off")
        .env(
            "CURSOR_CONVERSATION_ID",
            "bc-872164c1-e14f-56d0-a32e-fc0bd5afad41",
        )
        .env("CURSOR_AGENT", "1")
        .current_dir(&home)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap()
}

#[test]
fn a_terminal_sitting_names_the_seat_and_a_runner_sitting_keeps_the_tag() {
    let person = sit("terminal");
    let said = text_of(&person);
    assert!(person.status.success(), "{said}");
    let started = said
        .lines()
        .find(|line| line.contains("STARTED under"))
        .unwrap_or_else(|| panic!("no STARTED line:\n{said}"));
    assert!(started.contains("STARTED under alice"), "{started}\n{said}");
    assert!(
        !started.contains('@'),
        "a terminal sitting tagged a runner session:\n{started}\n{said}"
    );
    assert_eq!(
        said.lines()
            .filter(|line| line.starts_with("next:"))
            .count(),
        1,
        "a planned sitting printed its next item more than once:\n{said}"
    );

    let runner = sit("runner");
    let said = text_of(&runner);
    assert!(runner.status.success(), "{said}");
    let started = said
        .lines()
        .find(|line| line.contains("STARTED under"))
        .unwrap_or_else(|| panic!("no STARTED line:\n{said}"));
    assert!(
        started.contains("STARTED under alice@"),
        "a runner sitting dropped the session tag:\n{started}\n{said}"
    );
}

/// A person at their own login terminal without `LJOS_SEAT` is not hijacked
/// by a sessionless agent write in `seat-writes.log` and can `--close` a
/// ticket still held in `claimdag` by an agent seat.
#[test]
fn a_terminal_close_ignores_agent_write_log_and_completes_agent_held_ticket() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let tracker = dir.path().join("tracker");
    let bin = dir.path().join("bin");
    let run = dir.path().join("run");
    let project = tracker.join("Software/demo");
    for d in [
        &home,
        &home.join(".local/state/ljos"),
        &project,
        &bin,
        &run,
        &run.join("ljos"),
    ] {
        std::fs::create_dir_all(d).unwrap();
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "writes test fixtures that are not git hooks"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes test fixtures that are not git hooks"
    )]
    std::fs::write(
        project.join("issues.org"),
        "\
#+TITLE: demo
#+VISSUE: 1
#+CATEGORY: demo
#+TODO: TODO STARTED | DONE CANCELLED

* TODO [#A] Ship release
:PROPERTIES:
:ID:         demo-c0q8
:DEEDS:      deed-c0q8
:END:
",
    )
    .unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes test fixtures that are not git hooks"
    )]
    std::fs::write(
        home.join(".local/state/ljos/seat-writes.log"),
        "2026-12-06T06:36:19.104Z\tcursor-kp9o1rltq2\tbox\n",
    )
    .unwrap();

    let agent_holder = "cursor-odbeldjj0k@odbeldjj0k";
    let agent_actor = ljos_cli::work_id(&format!("{agent_holder}:demo-c0q8"));
    let node_id = ljos_cli::work_id("demo-c0q8");
    let hold_path = run.join("ljos").join(format!("hold-{agent_actor}"));
    #[expect(
        clippy::disallowed_methods,
        reason = "writes test fixtures that are not git hooks"
    )]
    std::fs::write(
        &hold_path,
        format!(
            "{agent_holder}\ncursor-odbeldjj0k\n{}\nnode\n2026-12-06T01:17:00.000Z\ndemo-c0q8\n-\n",
            std::process::id()
        ),
    )
    .unwrap();

    let log = dir.path().join("calls.log");
    script(
        &bin.join("claimdag"),
        &format!(
            "#!/bin/sh\necho \"claimdag $*\" >> '{}'\ncase \"$1\" in\n  get) echo '{node_id}  claimed  task  unset  gen=6  assignee={agent_actor}  parent=00000000000000000000000000000000  demo-c0q8' ;;\n  complete)\n    actor=\"\"\n    shift\n    while [ $# -gt 0 ]; do\n      if [ \"$1\" = \"--actor\" ]; then actor=\"$2\"; shift 2; else shift; fi\n    done\n    if [ \"$actor\" != \"{agent_actor}\" ]; then\n      echo \"complete: not assignee\" >&2\n      exit 1\n    fi\n    echo 'gen=7'\n    ;;\n  *) exit 0 ;;\nesac\n",
            log.display()
        ),
    );
    script(
        &bin.join("deedar"),
        "#!/bin/sh\necho 'deed-c0q8 verified'\n",
    );
    script(
        &bin.join("vissue"),
        &format!(
            "#!/bin/sh\necho \"vissue $*\" >> '{}'\ncase \"$1\" in\n  show) echo '{{\"id\":\"demo-c0q8\",\"state\":\"TODO\",\"title\":\"Ship release\",\"claimed_by\":null,\"deeds\":[\"deed-c0q8\"]}}' ;;\n  vote) echo '[{{\"agent\":\"alice\",\"choice\":\"ship\"}},{{\"agent\":\"bob\",\"choice\":\"ship\"}}]' ;;\n  children) echo '[]' ;;\n  *) exit 0 ;;\nesac\n",
            log.display()
        ),
    );

    let args = ["finish", "demo-c0q8", "--close"];
    let shaped = terminal::shape("terminal", env!("CARGO_BIN_EXE_ljos"), &args);
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(terminal::PYTHON)
        .args(&shaped)
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("HOME", &home)
        .env("USER", "alice")
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("XDG_RUNTIME_DIR", &run)
        .env("LJOS_SYNC_HOST", "box")
        .env("VISSUE_ROOT", &tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_TRACKER_GIT", "off")
        .env("LJOS_HOOKD", "off")
        .env("PACKSET_URL", "off")
        .env("PACKSET_AUTH", "off")
        .current_dir(&home)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    let said = text_of(&out);
    assert!(out.status.success(), "{said}");
    assert!(
        !said.contains("cursor-kp9o1rltq2"),
        "human login terminal was hijacked by sessionless agent write-log row:\n{said}"
    );
    assert!(
        said.contains("closed the ticket demo-c0q8 as DONE"),
        "{said}"
    );
    assert!(!hold_path.exists(), "agent hold file was not cleared");
    let calls = std::fs::read_to_string(&log).unwrap();
    assert!(
        calls.contains(&format!(
            "claimdag complete {node_id} --actor {agent_actor}"
        )),
        "{calls}"
    );
    assert!(calls.contains("vissue update demo-c0q8 -s DONE"), "{calls}");
}
