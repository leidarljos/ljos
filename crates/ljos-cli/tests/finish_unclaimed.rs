//! `ljos finish` on a ticket that was filed and never claimed.
//!
//! The ticket stays TODO. Nothing is written. The line names `ljos sitting`.

ljos_test_boot::harness!();

use std::path::Path;
use std::process::{Command, Stdio};

const ISSUE: &str = "demo-open";

const ORG: &str = "\
#+TITLE: demo
#+VISSUE: 1
#+CATEGORY: demo
#+TODO: TODO STARTED | DONE CANCELLED

* TODO [#C] Pick a codec
:PROPERTIES:
:ID:         demo-open
:END:

the codec is one file
";

fn run(root: &Path, args: &[&str]) -> std::process::Output {
    let home = root.join("home");
    let tracker = root.join("tracker");
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    return Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(args)
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .env("XDG_CACHE_HOME", home.join(".cache"))
        .env("XDG_RUNTIME_DIR", home.join("run"))
        .env("TMPDIR", root.join("tmp"))
        .env("VISSUE_ROOT", &tracker)
        .env("LJOS_SEAT", "alice")
        .env("LJOS_TRACKER_GIT", "off")
        .env("PACKSET_URL", "off")
        .env("LJOS_HOOKD", "off")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(&home)
        .stdin(Stdio::null())
        .output()
        .unwrap_or_else(|err| panic!("ljos {}: {err}", args.join(" ")));
}

fn seat(root: &Path) {
    let home = root.join("home");
    for sub in [".config", ".local/share", ".local/state", ".cache", "run"] {
        std::fs::create_dir_all(home.join(sub)).unwrap();
    }
    std::fs::create_dir_all(root.join("tmp")).unwrap();
    let project = root.join("tracker/Software/demo");
    std::fs::create_dir_all(&project).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(root.join("tracker/vissue.toml"), "prefix = \"Software\"\n").unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(project.join("issues.org"), ORG).unwrap();
}

#[test]
fn finish_of_an_unclaimed_ticket_names_sitting_and_writes_nothing() {
    let root = tempfile::tempdir().unwrap();
    seat(root.path());
    let file = root.path().join("tracker/Software/demo/issues.org");
    let before = std::fs::read(&file).unwrap();
    let out = run(root.path(), &["finish", ISSUE]);
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(out.stdout.is_empty(), "{text}");
    assert_eq!(
        text.trim(),
        "demo-open is not claimed and stays TODO, so run `ljos sitting demo-open`."
    );
    assert!(!text.contains("finished"), "{text}");
    assert!(!text.contains("sitting ended"), "{text}");
    assert!(!text.contains("nothing to commit"), "{text}");
    assert!(!text.contains("as done"), "{text}");
    assert_eq!(std::fs::read(&file).unwrap(), before, "{text}");

    // A lesson is still stored. With the pack off, that attempt is said,
    // the ticket stays TODO, and the same next command is named.
    let with_lesson = run(
        root.path(),
        &["finish", ISSUE, "--lesson", "The codec is one file."],
    );
    let lesson_text = format!(
        "{}{}",
        String::from_utf8_lossy(&with_lesson.stdout),
        String::from_utf8_lossy(&with_lesson.stderr)
    );
    assert_eq!(with_lesson.status.code(), Some(0), "{lesson_text}");
    assert!(
        lesson_text.contains("the lesson was not kept"),
        "{lesson_text}"
    );
    assert!(
        lesson_text
            .contains("demo-open is not claimed and stays TODO, so run `ljos sitting demo-open`."),
        "{lesson_text}"
    );
    assert!(!lesson_text.contains("finished"), "{lesson_text}");
    assert!(!lesson_text.contains("sitting ended"), "{lesson_text}");
    assert_eq!(std::fs::read(&file).unwrap(), before, "{lesson_text}");
}

/// Split-brain recovery: when the tracker stayed TODO with no CLAIMED_BY
/// (for example after a stamp timeout) while claimdag and a live hold record
/// still hold the node for this seat, `ljos finish ISSUE` must release both
/// instead of returning early on `unclaimed_open_line`.
#[test]
fn finish_releases_split_brain_claimdag_claim_on_todo_ticket() {
    let root = tempfile::tempdir().unwrap();
    seat(root.path());
    let home = root.path().join("home");
    let tracker = root.path().join("tracker");
    let bin = root.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let log = root.path().join("claimdag.log");
    let actor = ljos_cli::work_id(&format!("alice:{ISSUE}"));
    let node_id = ljos_cli::work_id(ISSUE);

    ljos_cli::install_executable(
        &bin.join("claimdag"),
        format!(
            "#!/bin/sh\necho \"$*\" >> '{}'\ncase \"$1\" in\n  get) echo '{node_id}  claimed  task  unset  gen=6  assignee={actor}  parent=00000000000000000000000000000000  {ISSUE}' ;;\n  release) echo 'gen=7' ;;\n  *) exit 0 ;;\nesac\n",
            log.display()
        ),
    )
    .unwrap();
    ljos_cli::install_executable(
        &bin.join("vissue"),
        format!(
            "#!/bin/sh\ncase \"$1\" in\n  show) echo '{{\"id\":\"{ISSUE}\",\"state\":\"TODO\",\"title\":\"Pick a codec\",\"claimed_by\":null}}' ;;\n  *) exit 0 ;;\nesac\n"
        ),
    )
    .unwrap();

    let run_dir = home.join("run/ljos");
    std::fs::create_dir_all(&run_dir).unwrap();
    let hold_path = run_dir.join(format!("hold-{actor}"));
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a hold fixture that is not a git hook"
    )]
    std::fs::write(
        &hold_path,
        format!(
            "alice\nalice\n{}\ntest\n2026-12-06T01:17:00.000Z\n{ISSUE}\n-\n",
            std::process::id()
        ),
    )
    .unwrap();

    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["finish", ISSUE])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .env("XDG_CACHE_HOME", home.join(".cache"))
        .env("XDG_RUNTIME_DIR", home.join("run"))
        .env("TMPDIR", root.path().join("tmp"))
        .env("VISSUE_ROOT", &tracker)
        .env("LJOS_SEAT", "alice")
        .env("LJOS_TRACKER_GIT", "off")
        .env("PACKSET_URL", "off")
        .env("LJOS_HOOKD", "off")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(&home)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{text}");
    assert!(
        !text.contains("is not claimed and stays TODO"),
        "split-brain claim leaked:\n{text}"
    );
    assert!(
        text.contains(&format!("sitting ended; ticket {ISSUE} is still open")),
        "{text}"
    );
    assert!(
        !hold_path.exists(),
        "hold file {} was not removed",
        hold_path.display()
    );
    let calls = std::fs::read_to_string(&log).unwrap();
    assert!(
        calls.contains(&format!("release {node_id} --actor {actor}")),
        "claimdag release was not called:\n{calls}"
    );
}
