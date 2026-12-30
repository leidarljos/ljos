//! Releasing or completing a sitting drops the tracker's claim along with
//! the claim graph's. Before, the claim graph freed the node and the
//! tracker kept `CLAIMED_BY`, so `ljos claims` listed every finished
//! sitting as still held. A release also puts the issue
//! back to the state it had before the claim, so it reads as available
//! again; a completion keeps the state. A claim a git hook took under the
//! bare seat is the same holder as `SEAT@TAG`.

ljos_test_boot::harness!();

#[path = "common/git.rs"]
mod isolated_git;
use std::path::Path;
use std::process::Command;

fn script(dir: &Path, name: &str, body: &str) {
    let path = dir.join(name);
    ljos_cli::install_executable(&path, body).unwrap();
}

const ORG: &str = "#+TITLE: proj issues\n#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* STARTED [#C] released\n:PROPERTIES:\n:ID:         proj-aaaa\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@main\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\n\
* STARTED [#C] completed\n:PROPERTIES:\n:ID:         proj-bbbb\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@main\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\n\
* STARTED [#C] someone else's\n:PROPERTIES:\n:ID:         proj-cccc\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: inky@main\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\n\
* STARTED [#C] hook claimed\n:PROPERTIES:\n:ID:         proj-dddd\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"BLOCKED\" [2026-10-11 Sun 05:00]\n:END:\n\n\
* STARTED [#C] hex id, nobody on it\n:PROPERTIES:\n:ID:         aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n\
:CREATED:    [2026-10-11 Sun]\n:END:\n";

fn heading<'a>(org: &'a str, id: &str) -> &'a str {
    let at = org.find(&format!(":ID:         {id}")).unwrap();
    let start = org[..at].rfind("\n* ").unwrap();
    let end = org[at..].find("\n* ").map_or(org.len(), |e| at + e);
    &org[start..end]
}

#[test]
fn release_reopens_and_complete_keeps_the_state() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("calls.log");
    let log_s = log.display();
    script(
        dir.path(),
        "claimdag",
        &format!(
            "#!/bin/sh\necho \"claimdag $*\" >> '{log_s}'\ncase \"$1\" in\n  get) echo 'gen=2 state=claimed' ;;\n  release) echo gen=3 ;;\n  complete) echo done ;;\nesac\nexit 0\n"
        ),
    );
    script(
        dir.path(),
        "vissue",
        &format!("#!/bin/sh\necho \"vissue $*\" >> '{log_s}'\nexit 0\n"),
    );
    let tracker = dir.path().join("tracker");
    let file = tracker.join("Software/proj/issues.org");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&file, ORG).unwrap();
    let home = dir.path().join("home");
    let runtime = dir.path().join("run");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&runtime).unwrap();
    let path = format!(
        "{}:{}",
        dir.path().display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let ljos = |args: &[&str]| {
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
            .args(args)
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("PATH", &path)
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_STATE_HOME", home.join(".state"))
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("VISSUE_ROOT", &tracker)
            .env("LJOS_SEAT", "saddle")
            .env("LJOS_TRACKER_GIT", "off")
            .env("PACKSET_URL", "off")
            .output()
            .unwrap();
        assert!(out.status.success(), "ljos {args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let released = ljos(&["release", "proj-aaaa", "--assignee", "saddle@main"]);
    let completed = ljos(&[
        "complete",
        "proj-bbbb",
        "--assignee",
        "saddle@main",
        "--gen",
        "2",
    ]);
    let other = ljos(&["release", "proj-cccc", "--assignee", "saddle@main"]);
    let bare = ljos(&["release", "proj-dddd", "--assignee", "saddle@main"]);
    // The id is 32 hex, so it is its own claim-graph node. Release still
    // has to leave TODO: STARTED with nobody on it is not a ready issue
    // and not a held one (ljos-cjd8).
    let hex_id = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    assert_eq!(hex_id.len(), 32, "the fixture id has to be 32 hex");
    let hex = ljos(&["release", hex_id, "--assignee", "saddle@main"]);
    let org = std::fs::read_to_string(&file).unwrap();
    for id in ["proj-aaaa", "proj-bbbb", "proj-dddd"] {
        let h = heading(&org, id);
        assert!(!h.contains(":CLAIMED_BY:"), "{id} still claimed:\n{org}");
    }
    assert!(
        heading(&org, "proj-aaaa").starts_with("\n* TODO"),
        "a release with no earlier state is TODO:\n{org}"
    );
    assert!(
        heading(&org, "proj-bbbb").starts_with("\n* STARTED"),
        "a completion keeps its state:\n{org}"
    );
    assert!(
        heading(&org, "proj-dddd").starts_with("\n* BLOCKED"),
        "a release goes back to the state before the claim:\n{org}"
    );
    assert!(
        released.contains("no longer claimed by saddle@main; back to TODO"),
        "{released}"
    );
    assert!(
        completed.contains("no longer claimed by saddle@main; its state stays"),
        "{completed}"
    );
    assert!(
        bare.contains("no longer claimed by saddle; back to BLOCKED"),
        "{bare}"
    );
    assert!(
        heading(&org, "proj-cccc").contains(":CLAIMED_BY: inky@main"),
        "another name's claim stays:\n{org}"
    );
    assert!(
        heading(&org, "proj-cccc").starts_with("\n* STARTED"),
        "another name's claim keeps its state:\n{org}"
    );
    assert!(other.contains("stays claimed by inky@main"), "{other}");
    assert!(
        heading(&org, hex_id).starts_with("\n* TODO"),
        "a release of a STARTED issue with nobody on it is TODO:\n{org}"
    );
    assert!(
        !heading(&org, hex_id).contains(":CLAIMED_BY:"),
        "the hex id grew a claimant:\n{org}"
    );
    assert!(
        hex.contains("nobody held it") || hex.contains("back to TODO"),
        "{hex}"
    );
}

/// `ljos finish` without `--close` ends the sitting the way a release
/// does: the claim goes, and the issue is back to the state before the
/// claim, so nothing reads STARTED with nobody on it (ljos-cjd8). A finish
/// with `--close` closes as DONE when deed and consensus verify (keeping
/// STARTED rather than reverting to TODO), refuses without them, and closes
/// as CANCELLED with `--status cancelled --close` without needing a deed.
#[test]
fn finish_without_close_reopens_and_finish_with_close_does_not() {
    const FINISH_ORG: &str = "#+TITLE: proj issues\n#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* STARTED [#C] finished open\n:PROPERTIES:\n:ID:         proj-eeee\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@main\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\n\
* STARTED [#C] finished closed without evidence\n:PROPERTIES:\n:ID:         proj-ffff\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@main\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\n\
* STARTED [#C] finished closed with evidence\n:PROPERTIES:\n:ID:         proj-evid\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@main\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:DEEDS:      deed-evid\n:END:\n\n\
* STARTED [#C] finished cancelled\n:PROPERTIES:\n:ID:         proj-kkkk\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@main\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n";
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("calls.log");
    let log_s = log.display();
    script(
        dir.path(),
        "claimdag",
        &format!(
            "#!/bin/sh\necho \"claimdag $*\" >> '{log_s}'\ncase \"$1\" in\n  get) echo 'gen=2 state=claimed' ;;\n  release) echo gen=3 ;;\n  complete) echo done ;;\nesac\nexit 0\n"
        ),
    );
    script(
        dir.path(),
        "deedar",
        "#!/bin/sh\necho 'deed-evid verified'\n",
    );
    script(
        dir.path(),
        "vissue",
        &format!(
            "#!/bin/sh\necho \"vissue $*\" >> '{log_s}'\ncase \"$1\" in\n  vote)\n    case \"$2\" in\n      proj-evid) printf '%s' '[{{\"agent\":\"saddle\",\"choice\":\"ship\"}},{{\"agent\":\"clerk\",\"choice\":\"ship\"}}]' ;;\n      *) printf '%s' '[]' ;;\n    esac ;;\nesac\nexit 0\n"
        ),
    );
    let tracker = dir.path().join("tracker");
    let file = tracker.join("Software/proj/issues.org");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&file, FINISH_ORG).unwrap();
    let home = dir.path().join("home");
    let runtime = dir.path().join("run");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&runtime).unwrap();
    let path = format!(
        "{}:{}",
        dir.path().display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let ljos = |args: &[&str], runner: bool| {
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ljos"));
        cmd.args(args)
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("PATH", &path)
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_STATE_HOME", home.join(".state"))
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("VISSUE_ROOT", &tracker)
            .env("LJOS_SEAT", "saddle")
            .env("LJOS_TRACKER_GIT", "off")
            .env("PACKSET_URL", "off");
        if runner {
            cmd.env("CURSOR_AGENT", "1");
        }
        let out = cmd.output().unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.status.success(), "ljos {args:?}: {text}");
        text
    };
    let open = ljos(
        &[
            "finish",
            "proj-eeee",
            "--assignee",
            "saddle@main",
            "--gen",
            "2",
        ],
        false,
    );
    let refused = ljos(
        &[
            "finish",
            "proj-ffff",
            "--assignee",
            "saddle@main",
            "--gen",
            "2",
            "--close",
        ],
        true,
    );
    assert!(
        !refused.contains("label close-unverified") && refused.contains("Nothing was written."),
        "ljos finish proj-ffff --close refusal format changed: {refused}"
    );
    assert!(refused.contains("deedar create"), "{refused}");
    let verified = ljos(
        &[
            "finish",
            "proj-evid",
            "--assignee",
            "saddle@main",
            "--gen",
            "2",
            "--close",
        ],
        true,
    );
    let cancelled = ljos(
        &[
            "finish",
            "proj-kkkk",
            "--status",
            "cancelled",
            "--assignee",
            "saddle@main",
            "--gen",
            "2",
            "--close",
        ],
        true,
    );
    let org = std::fs::read_to_string(&file).unwrap();
    assert!(
        !heading(&org, "proj-eeee").contains(":CLAIMED_BY:"),
        "proj-eeee still claimed:\n{org}"
    );
    assert!(
        heading(&org, "proj-ffff").contains(":CLAIMED_BY:"),
        "a refused close still wrote:\n{org}"
    );
    assert!(
        !heading(&org, "proj-evid").contains(":CLAIMED_BY:"),
        "proj-evid still claimed after close:\n{org}"
    );
    assert!(
        heading(&org, "proj-evid").starts_with("\n* STARTED"),
        "a finish with --close keeps STARTED for the DONE update:\n{org}"
    );
    assert!(
        !heading(&org, "proj-kkkk").contains(":CLAIMED_BY:"),
        "proj-kkkk still claimed after cancel:\n{org}"
    );
    assert!(
        heading(&org, "proj-kkkk").starts_with("\n* STARTED"),
        "a cancelled --close keeps STARTED for the CANCELLED update:\n{org}"
    );
    assert!(
        heading(&org, "proj-eeee").starts_with("\n* TODO"),
        "a finish without a close hands the issue back:\n{org}"
    );
    assert!(
        open.contains("sitting ended; ticket proj-eeee is still open"),
        "{open}"
    );
    assert!(
        !open.contains("back to TODO"),
        "finish must not read as the work being undone: {open}"
    );
    assert!(!open.contains("stays open and nobody holds it"), "{open}");
    assert!(!open.contains("--close"), "{open}");
    assert!(
        verified.contains("closed the ticket proj-evid as DONE"),
        "{verified}"
    );
    assert!(
        cancelled.contains("closed the ticket proj-kkkk as CANCELLED"),
        "{cancelled}"
    );
    let calls = std::fs::read_to_string(&log).unwrap();
    assert!(
        !calls.contains("vissue update proj-ffff -s DONE"),
        "{calls}"
    );
    assert!(calls.contains("vissue update proj-evid -s DONE"), "{calls}");
    assert!(
        calls.contains("vissue update proj-kkkk -s CANCELLED"),
        "{calls}"
    );
}

/// The claim graph refuses a release of a node nobody holds there: a
/// lease reclaim already freed it, a completion ended it, or the graph
/// never had it. The tracker can still read STARTED under this holder or
/// under nobody, and a release is the only verb that hands it back, so it
/// still has to (ljos-cjd8). A heading another name holds, or one that is
/// not STARTED and unclaimed, is left alone and the release still fails.
#[test]
fn release_hands_the_tracker_back_when_the_claim_graph_holds_nothing() {
    const UNHELD_ORG: &str = "#+TITLE: proj issues\n#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* STARTED [#C] lease reclaimed\n:PROPERTIES:\n:ID:         proj-gggg\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@main\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\n\
* STARTED [#C] completed, nobody on it\n:PROPERTIES:\n:ID:         proj-hhhh\n:CREATED:    [2026-10-11 Sun]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"BLOCKED\" [2026-10-11 Sun 05:00]\n:END:\n\n\
* STARTED [#C] hex id the graph never had\n:PROPERTIES:\n:ID:         bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb\n\
:CREATED:    [2026-10-11 Sun]\n:END:\n\n\
* STARTED [#C] someone else's\n:PROPERTIES:\n:ID:         proj-iiii\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: inky@main\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\n\
* TODO [#C] nothing to hand back\n:PROPERTIES:\n:ID:         proj-jjjj\n:CREATED:    [2026-10-11 Sun]\n:END:\n\n\
* TODO [#C] session already finished\n:PROPERTIES:\n\
:ID:         cccccccccccccccccccccccccccccccc\n:CREATED:    [2026-10-11 Sun]\n:END:\n";
    let dir = tempfile::tempdir().unwrap();
    // The shim prints `release: status ready` and `release: status done` for a node that is not
    // claimed or running, as claimdag 0.10.0 does. For an id it has no node for, 0.10.0 prints
    // `release: unknown id HEX. claimdag list --all`. The shim's `release: not found` is the older
    // wording of that last one, which ljos reads the same way (`claim_node_unknown`).
    script(
        dir.path(),
        "claimdag",
        "#!/bin/sh\ncase \"$1\" in\n  release)\n    case \"$2\" in\n      bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb) echo 'release: not found' >&2 ;;\n      cccccccccccccccccccccccccccccccc) echo 'release: status done' >&2 ;;\n      *) echo 'release: status ready' >&2 ;;\n    esac\n    exit 1 ;;\nesac\nexit 0\n",
    );
    script(dir.path(), "vissue", "#!/bin/sh\nexit 0\n");
    let tracker = dir.path().join("tracker");
    let file = tracker.join("Software/proj/issues.org");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&file, UNHELD_ORG).unwrap();
    let home = dir.path().join("home");
    let runtime = dir.path().join("run");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&runtime).unwrap();
    let path = format!(
        "{}:{}",
        dir.path().display(),
        std::env::var("PATH").unwrap_or_default()
    );
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let release = |id: &str| {
        Command::new(env!("CARGO_BIN_EXE_ljos"))
            .args(["release", id, "--assignee", "saddle@main"])
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("PATH", &path)
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_STATE_HOME", home.join(".state"))
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("VISSUE_ROOT", &tracker)
            .env("LJOS_SEAT", "saddle")
            .env("LJOS_TRACKER_GIT", "off")
            .env("PACKSET_URL", "off")
            .output()
            .unwrap()
    };
    let hex_id = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    for (id, back) in [
        (
            "proj-gggg",
            "no longer claimed by saddle@main; back to TODO",
        ),
        ("proj-hhhh", "back to BLOCKED; nobody held it"),
        (hex_id, "back to TODO; nobody held it"),
    ] {
        let out = release(id);
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "release {id}: {out:?}");
        assert!(said.contains(back), "release {id}: {said}");
    }
    for id in ["proj-iiii", "proj-jjjj"] {
        let out = release(id);
        assert!(!out.status.success(), "release {id} passed: {out:?}");
    }
    let already_done = release("cccccccccccccccccccccccccccccccc");
    assert!(
        already_done.status.success(),
        "release of finished session: {already_done:?}"
    );
    assert!(already_done.stdout.is_empty(), "{already_done:?}");
    assert!(already_done.stderr.is_empty(), "{already_done:?}");
    let org = std::fs::read_to_string(&file).unwrap();
    for (id, state) in [
        ("proj-gggg", "TODO"),
        ("proj-hhhh", "BLOCKED"),
        (hex_id, "TODO"),
        ("proj-iiii", "STARTED"),
        ("proj-jjjj", "TODO"),
    ] {
        assert!(
            heading(&org, id).starts_with(&format!("\n* {state}")),
            "{id} is not {state}:\n{org}"
        );
    }
    for id in ["proj-gggg", "proj-hhhh", hex_id] {
        assert!(
            !heading(&org, id).contains(":CLAIMED_BY:"),
            "{id} still claimed:\n{org}"
        );
    }
    assert!(
        heading(&org, "proj-iiii").contains(":CLAIMED_BY: inky@main"),
        "another name's claim went:\n{org}"
    );
}

/// `ljos release` on a finished node with a gone older-tag hold prints
/// the naming line.
/// The hold file goes, and the tracker file and the tracker `HEAD` stay
/// unchanged.
#[test]
fn release_of_a_finished_node_with_a_gone_hold_leaves_the_tracker_file() {
    const TODO_NOBODY: &str = r#"#+TITLE: proj issues
#+VISSUE: 1
#+CATEGORY: proj
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED

* TODO [#C] Hand a heading back
:PROPERTIES:
:ID:         proj-ai7h
:END:
"#;
    let dir = tempfile::tempdir().unwrap();
    let tracker = dir.path().join("tracker");
    let issues = tracker.join("Software/proj/issues.org");
    std::fs::create_dir_all(issues.parent().unwrap()).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&issues, TODO_NOBODY).unwrap();
    let git = |args: &[&str]| {
        let out = isolated_git::command()
            .args(args)
            .current_dir(&tracker)
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .env("GIT_TERMINAL_PROMPT", "0")
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    git(&["init", "-q"]);
    git(&["config", "user.email", "seat@example.invalid"]);
    git(&["config", "user.name", "seat"]);
    git(&["config", "core.hooksPath", "/dev/null"]);
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "seed"]);
    let seed = git(&["rev-parse", "HEAD"]);
    let seeded = std::fs::read(&issues).unwrap();
    let state = dir.path().join("holder");
    let bare = ljos_cli::work_id("disk-saver:proj-ai7h");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&state, &bare).unwrap();
    script(
        dir.path(),
        "claimdag",
        &format!(
            "#!/bin/sh\nstate='{state}'\ncmd=\"$1\"\nid=\"$2\"\ncase \"$cmd\" in\n  get)\n    [ -f \"$state\" ] || {{ echo 'not found' >&2; exit 1; }}\n    h=$(cat \"$state\")\n    echo \"$id done task gen=2 assignee=$h\" ;;\n  release)\n    echo 'release: status done' >&2; exit 1 ;;\n  *) echo \"unexpected $cmd\" >&2; exit 1 ;;\nesac\n",
            state = state.display(),
        ),
    );
    script(
        dir.path(),
        "vissue",
        "#!/bin/sh\ncase \"$1\" in\n  show) printf '%s\\n' '{\"id\":\"proj-ai7h\",\"state\":\"TODO\",\"claimed_by\":\"\"}' ;;\n  *) exit 0 ;;\nesac\n",
    );
    let home = dir.path().join("home");
    let runtime = dir.path().join("run");
    std::fs::create_dir_all(&home).unwrap();
    let actor = ljos_cli::work_id("disk-saver@qi054obior:proj-ai7h");
    let hold = runtime.join("ljos").join(format!("hold-{actor}"));
    std::fs::create_dir_all(hold.parent().unwrap()).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        &hold,
        "disk-saver@qi054obior\ndisk-saver\n999999999\ngone\n2026-12-08T00:00:00Z\nproj-ai7h\n-\n",
    )
    .unwrap();
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["release", "proj-ai7h", "--assignee", "disk-saver"])
        .current_dir(dir.path())
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join(".state"))
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("VISSUE_ROOT", &tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_SEAT", "disk-saver")
        .env("LJOS_TRACKER_GIT", "commit")
        .env("LJOS_TRACKER_PUSH_WAIT", "0")
        .env("LJOS_HOOKD", "off")
        .env("PACKSET_URL", "off")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let after = std::fs::read(&issues).unwrap();
    let board = String::from_utf8_lossy(&after);
    let shown = format!("stdout:\n{stdout}\nstderr:\n{stderr}\nboard:\n{board}");
    assert!(out.status.success(), "exit:\n{shown}");
    let lines: Vec<&str> = stdout.lines().collect();
    assert!(
        lines.len() == 1
            && lines[0].contains("under disk-saver@qi054obior")
            && lines[0].contains("another conversation of seat disk-saver"),
        "naming line:\n{shown}"
    );
    assert!(!hold.is_file(), "hold file:\n{shown}");
    assert_eq!(after, seeded, "tracker bytes:\n{shown}");
    assert!(!board.contains("Released by"), "logbook:\n{shown}");
    assert_eq!(git(&["rev-parse", "HEAD"]), seed, "tracker HEAD:\n{shown}");
}

struct LiveSleeper(std::process::Child);

impl LiveSleeper {
    fn spawn() -> Self {
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let child = Command::new("sleep")
            .arg("30")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        Self(child)
    }

    fn pid(&self) -> u32 {
        self.0.id()
    }
}

impl Drop for LiveSleeper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn finish_takes_over_older_holders_of_same_seat_and_respects_live_and_other_seats() {
    const TAKEOVER_ORG: &str = "#+TITLE: proj issues\n#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* STARTED [#C] graph already reclaimed\n:PROPERTIES:\n:ID:         proj-oc9m\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: dseams-paper@dorx1f91mq\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\n\
* STARTED [#C] graph held, hold file gone\n:PROPERTIES:\n:ID:         proj-oc9n\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: dseams-paper@dorx1f91mq\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\n\
* STARTED [#C] dead session hold file\n:PROPERTIES:\n:ID:         proj-oc9o\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: dseams-paper@dorx1f91mq\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\n\
* STARTED [#C] live conversation on this host\n:PROPERTIES:\n:ID:         proj-oc9p\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: dseams-paper@live111111\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\n\
* STARTED [#C] other seat\n:PROPERTIES:\n:ID:         proj-oc9q\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: other-seat@dorx1f91mq\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n";

    let dir = tempfile::tempdir().unwrap();
    let oc9m = ljos_cli::work_id("proj-oc9m");
    let oc9n = ljos_cli::work_id("proj-oc9n");
    let oc9o = ljos_cli::work_id("proj-oc9o");
    let oc9p = ljos_cli::work_id("proj-oc9p");
    let oc9q = ljos_cli::work_id("proj-oc9q");
    let actor_oc9n = ljos_cli::work_id("dseams-paper@dorx1f91mq:proj-oc9n");
    let actor_oc9o = ljos_cli::work_id("dseams-paper@dorx1f91mq:proj-oc9o");
    let actor_oc9p = ljos_cli::work_id("dseams-paper@live111111:proj-oc9p");
    let actor_oc9q = ljos_cli::work_id("other-seat@dorx1f91mq:proj-oc9q");

    script(
        dir.path(),
        "claimdag",
        &format!(
            "#!/bin/sh\n\
case \"$1\" in\n\
  get)\n\
    case \"$2\" in\n\
      {oc9m}) echo \"$2  ready  task  unset  gen=2  assignee=00000000000000000000000000000000  proj-oc9m\" ;;\n\
      {oc9n}) echo \"$2  claimed  task  unset  gen=2  assignee={actor_oc9n}  proj-oc9n\" ;;\n\
      {oc9o}) echo \"$2  claimed  task  unset  gen=2  assignee={actor_oc9o}  proj-oc9o\" ;;\n\
      {oc9p}) echo \"$2  claimed  task  unset  gen=2  assignee={actor_oc9p}  proj-oc9p\" ;;\n\
      {oc9q}) echo \"$2  claimed  task  unset  gen=2  assignee={actor_oc9q}  proj-oc9q\" ;;\n\
    esac ;;\n\
  release|complete)\n\
    actor=$4\n\
    case \"$2\" in\n\
      {oc9m}) echo \"$2 done\" ;;\n\
      {oc9n}) [ \"$actor\" = '{actor_oc9n}' ] || {{ echo 'complete: not assignee' >&2; exit 1; }}; echo \"$2 done\" ;;\n\
      {oc9o}) [ \"$actor\" = '{actor_oc9o}' ] || {{ echo 'complete: not assignee' >&2; exit 1; }}; echo \"$2 done\" ;;\n\
      {oc9p}) [ \"$actor\" = '{actor_oc9p}' ] || {{ echo 'complete: not assignee' >&2; exit 1; }}; echo \"$2 done\" ;;\n\
      {oc9q}) [ \"$actor\" = '{actor_oc9q}' ] || {{ echo 'complete: not assignee' >&2; exit 1; }}; echo \"$2 done\" ;;\n\
    esac ;;\n\
esac\nexit 0\n"
        ),
    );
    script(
        dir.path(),
        "vissue",
        "#!/bin/sh\necho '{\"state\":\"STARTED\"}' ; exit 0\n",
    );

    let tracker = dir.path().join("tracker");
    let file = tracker.join("Software/proj/issues.org");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&file, TAKEOVER_ORG).unwrap();
    let home = dir.path().join("home");
    let runtime = dir.path().join("run");
    let ljos_run = runtime.join("ljos");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&ljos_run).unwrap();
    #[expect(clippy::disallowed_methods, reason = "writes a file that is not a git hook")] std::fs::write(
        ljos_run.join(format!("hold-{actor_oc9o}")),
        "dseams-paper@dorx1f91mq:proj-oc9o\ndseams-paper\n4194303\nno-such-runner\n2026-10-11T05:00:00Z\nproj-oc9o\n-\n",
    )
    .unwrap();
    let sleeper = LiveSleeper::spawn();
    let live_hold = ljos_run.join(format!("hold-{actor_oc9p}"));
    #[expect(clippy::disallowed_methods, reason = "writes a file that is not a git hook")] std::fs::write(
        &live_hold,
        format!(
            "dseams-paper@live111111:proj-oc9p\ndseams-paper\n{}\nsleep\n2026-10-11T05:00:00Z\nproj-oc9p\n-\n",
            sleeper.pid(),
        ),
    )
    .unwrap();

    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ljos"))
            .args(args)
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("PATH", &path)
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_STATE_HOME", home.join(".state"))
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("VISSUE_ROOT", &tracker)
            .env("VISSUE_NO_ROUTE", "1")
            .env("LJOS_SEAT", "dseams-paper")
            .env("CURSOR_CONVERSATION_ID", "li41adshxv-current-session")
            .env("LJOS_TRACKER_GIT", "off")
            .env("PACKSET_URL", "off")
            .output()
            .unwrap()
    };

    for id in ["proj-oc9m", "proj-oc9n", "proj-oc9o"] {
        let out = run(&["finish", id]);
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.status.success(), "finish {id}: {said}");
        assert!(
            !said.contains("stays claimed"),
            "finish {id} stayed claimed: {said}"
        );
        let takeover_lines: Vec<_> = said
            .lines()
            .filter(|l| l.contains("dseams-paper@dorx1f91mq"))
            .collect();
        assert_eq!(
            takeover_lines.len(),
            1,
            "finish {id} should print one line naming the old holder:\n{said}"
        );
    }

    for id in ["proj-oc9p", "proj-oc9q"] {
        let out = run(&["finish", id]);
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(!out.status.success(), "finish {id} should refuse: {said}");
    }

    let org = std::fs::read_to_string(&file).unwrap();
    for id in ["proj-oc9m", "proj-oc9n", "proj-oc9o"] {
        let h = heading(&org, id);
        assert!(h.starts_with("\n* TODO"), "{id} not TODO:\n{org}");
        assert!(!h.contains(":CLAIMED_BY:"), "{id} still claimed:\n{org}");
    }
    assert!(
        heading(&org, "proj-oc9p").contains(":CLAIMED_BY: dseams-paper@live111111"),
        "live conversation claim was dropped:\n{org}"
    );
    assert!(
        live_hold.is_file(),
        "live conversation hold record was dropped"
    );
    assert!(
        heading(&org, "proj-oc9q").contains(":CLAIMED_BY: other-seat@dorx1f91mq"),
        "other seat claim was dropped:\n{org}"
    );
}

/// A live process recorded under the bare seat is another conversation.
/// The tagged name of this seat must not finish or release that claim.
#[test]
fn finish_and_release_refuse_a_live_bare_seat_claim() {
    const ORG: &str = "#+TITLE: proj issues\n#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* STARTED [#C] live bare seat finish\n:PROPERTIES:\n:ID:         proj-bare\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: dseams-paper\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\n\
* STARTED [#C] live bare seat release\n:PROPERTIES:\n:ID:         proj-bar2\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: dseams-paper\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n";

    let dir = tempfile::tempdir().unwrap();
    let bare = ljos_cli::work_id("proj-bare");
    let bar2 = ljos_cli::work_id("proj-bar2");
    let actor_bare = ljos_cli::work_id("dseams-paper:proj-bare");
    let actor_bar2 = ljos_cli::work_id("dseams-paper:proj-bar2");
    script(
        dir.path(),
        "claimdag",
        &format!(
            "#!/bin/sh\n\
case \"$1\" in\n\
  get)\n\
    case \"$2\" in\n\
      {bare}) echo \"$2  claimed  task  unset  gen=2  assignee={actor_bare}  proj-bare\" ;;\n\
      {bar2}) echo \"$2  claimed  task  unset  gen=2  assignee={actor_bar2}  proj-bar2\" ;;\n\
    esac ;;\n\
  release|complete)\n\
    actor=$4\n\
    case \"$2\" in\n\
      {bare}) [ \"$actor\" = '{actor_bare}' ] || {{ echo \"$1: not assignee\" >&2; exit 1; }}; echo \"$2 done\" ;;\n\
      {bar2}) [ \"$actor\" = '{actor_bar2}' ] || {{ echo \"$1: not assignee\" >&2; exit 1; }}; echo \"$2 done\" ;;\n\
    esac ;;\n\
esac\nexit 0\n"
        ),
    );
    script(
        dir.path(),
        "vissue",
        "#!/bin/sh\necho '{{\"state\":\"STARTED\"}}' ; exit 0\n",
    );
    let tracker = dir.path().join("tracker");
    let file = tracker.join("Software/proj/issues.org");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&file, ORG).unwrap();
    let home = dir.path().join("home");
    let runtime = dir.path().join("run");
    let ljos_run = runtime.join("ljos");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&ljos_run).unwrap();
    let sleeper = LiveSleeper::spawn();
    for (actor, id) in [
        (actor_bare.as_str(), "proj-bare"),
        (actor_bar2.as_str(), "proj-bar2"),
    ] {
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            ljos_run.join(format!("hold-{actor}")),
            format!(
                "dseams-paper:{id}\ndseams-paper\n{}\nsleep\n2026-10-11T05:00:00Z\n{id}\n-\n",
                sleeper.pid()
            ),
        )
        .unwrap();
    }
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ljos"))
            .args(args)
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("PATH", &path)
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_STATE_HOME", home.join(".state"))
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("VISSUE_ROOT", &tracker)
            .env("VISSUE_NO_ROUTE", "1")
            .env("LJOS_SEAT", "dseams-paper")
            .env("CURSOR_CONVERSATION_ID", "li41adshxv-current-session")
            .env("LJOS_TRACKER_GIT", "off")
            .env("PACKSET_URL", "off")
            .output()
            .unwrap()
    };
    for (cmd, id) in [("finish", "proj-bare"), ("release", "proj-bar2")] {
        let out = run(&[cmd, id]);
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            !out.status.success(),
            "{cmd} {id} stole a live claim:\n{said}"
        );
        assert!(
            said.contains("still running")
                || said.contains("another conversation")
                || said.contains("stays claimed"),
            "{cmd} {id} did not name the live claim:\n{said}"
        );
    }
    let org = std::fs::read_to_string(&file).unwrap();
    for id in ["proj-bare", "proj-bar2"] {
        assert!(
            heading(&org, id).contains(":CLAIMED_BY: dseams-paper"),
            "{id} claim was cleared:\n{org}"
        );
        assert!(
            heading(&org, id).starts_with("\n* STARTED"),
            "{id} left STARTED:\n{org}"
        );
    }
}

/// `ljos release` on a finished node with a gone older-tag hold prints
/// the dropped-hold line and leaves the git-tracked tracker untouched.
#[test]
fn release_cli_finished_gone_hold_leaves_tracker_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let issue = "proj-ai7h";
    let old = "disk-saver@qi054obior";
    let stale_actor = ljos_cli::work_id(&format!("{old}:{issue}"));
    script(
        dir.path(),
        "claimdag",
        &format!(
            "#!/bin/sh\ncase \"$1\" in\n  get) echo \"$2 done task gen=2 assignee={stale_actor}\" ;;\n  release) echo 'release: status done' >&2; exit 1 ;;\n  *) echo \"unexpected $1\" >&2; exit 1 ;;\nesac\n"
        ),
    );
    script(
        dir.path(),
        "vissue",
        &format!(
            "#!/bin/sh\ncase \"$1\" in\n  show) printf '%s\\n' '{{\"id\":\"{issue}\",\"state\":\"TODO\",\"claimed_by\":\"\"}}' ;;\n  *) exit 0 ;;\nesac\n"
        ),
    );
    let tracker = dir.path().join("tracker");
    let board = tracker.join("Software/proj");
    std::fs::create_dir_all(&board).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    let issues = board.join("issues.org");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        &issues,
        "\
#+TITLE: proj issues
#+VISSUE: 1
#+CATEGORY: proj
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED

* TODO [#C] Hand a heading back
:PROPERTIES:
:ID:         proj-ai7h
:END:
",
    )
    .unwrap();
    let git = |args: &[&str]| {
        let o = isolated_git::command()
            .arg("-C")
            .arg(&tracker)
            .args(args)
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    };
    git(&["init", "-q"]);
    git(&["config", "user.email", "seat@example.invalid"]);
    git(&["config", "user.name", "seat"]);
    git(&["config", "core.hooksPath", "/dev/null"]);
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "seed"]);
    let seed = git(&["rev-parse", "HEAD"]);
    let home = dir.path().join("home");
    let runtime = dir.path().join("run");
    let ljos_run = runtime.join("ljos");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&ljos_run).unwrap();
    let stale = ljos_run.join(format!("hold-{stale_actor}"));
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        &stale,
        format!("{old}\ndisk-saver\n999999999\ngone\n2026-12-08T00:00:00Z\n{issue}\n-\n"),
    )
    .unwrap();
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["release", issue])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join(".state"))
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("VISSUE_ROOT", &tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_SEAT", "disk-saver")
        .env("LJOS_TRACKER_GIT", "commit")
        .env("PACKSET_URL", "off")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "stdout={stdout}\nstderr={stderr}");
    assert!(
        stdout.contains("under disk-saver@qi054obior"),
        "stdout={stdout}"
    );
    assert!(!stale.exists(), "stale hold stayed: {stdout}");
    let board_text = std::fs::read_to_string(&issues).unwrap();
    assert!(
        board_text.contains("* TODO [#C] Hand a heading back"),
        "{board_text}"
    );
    assert!(!board_text.contains("Released by"), "{board_text}");
    assert_eq!(git(&["rev-parse", "HEAD"]), seed);
}

/// A claim that lives only in the PROPERTIES drawer is handed back on the
/// board and on the per-issue file. A ledger log that records the claim
/// keeps the finish path it has now: the board is handed back, and the
/// per-issue file is left as it stands. Another seat's copy stays.
#[test]
fn finish_hands_a_drawer_only_claim_back_on_the_board_and_the_issue_file() {
    const BOARD: &str = "#+TITLE: proj issues\n#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* STARTED [#C] drawer only\n:PROPERTIES:\n:ID:         proj-draw\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@oldtag\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n\n\
* STARTED [#C] other seat\n:PROPERTIES:\n:ID:         proj-othr\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: inky@main\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\n\
* STARTED [#C] ledger log\n:PROPERTIES:\n:ID:         proj-ledg\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@oldtag\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n";
    const DRAWER_FILE: &str = "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 12\n\
* STARTED [#C] drawer only\n:PROPERTIES:\n:ID:         proj-draw\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@oldtag\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n\n\
#+VISSUE_LEDGER_LOG:\n";
    const OTHER_FILE: &str = "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 10\n\
* STARTED [#C] other seat\n:PROPERTIES:\n:ID:         proj-othr\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: inky@main\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\n#+VISSUE_LEDGER_LOG:\n";
    const LOG_FILE: &str = "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 14\n\
* STARTED [#C] ledger log\n:PROPERTIES:\n:ID:         proj-ledg\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@oldtag\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n\n\
#+VISSUE_LEDGER_LOG:\n%% prop 24\nCLAIMED_BY\nsaddle@oldtag\n";

    let dir = tempfile::tempdir().unwrap();
    script(
        dir.path(),
        "claimdag",
        "#!/bin/sh\ncase \"$1\" in\n  get) echo 'gen=2 state=claimed' ;;\n  release) echo gen=3 ;;\n  complete) echo done ;;\nesac\nexit 0\n",
    );
    script(dir.path(), "vissue", "#!/bin/sh\nexit 0\n");
    let tracker = dir.path().join("tracker");
    let file = tracker.join("Software/proj/issues.org");
    let issues = file.parent().unwrap().join("issues");
    std::fs::create_dir_all(&issues).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&file, BOARD).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(issues.join("proj-draw.org"), DRAWER_FILE).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(issues.join("proj-othr.org"), OTHER_FILE).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(issues.join("proj-ledg.org"), LOG_FILE).unwrap();
    let git = |args: &[&str]| {
        let o = isolated_git::command()
            .arg("-C")
            .arg(&tracker)
            .args(args)
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        String::from_utf8_lossy(&o.stdout).into_owned()
    };
    git(&["init", "-q"]);
    git(&["config", "user.email", "seat@example.invalid"]);
    git(&["config", "user.name", "seat"]);
    git(&["config", "core.hooksPath", "/dev/null"]);
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "seed"]);
    let home = dir.path().join("home");
    let runtime = dir.path().join("run");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&runtime).unwrap();
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    let run = |id: &str| {
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
            .args(["finish", id, "--assignee", "saddle@oldtag"])
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("PATH", &path)
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_STATE_HOME", home.join(".state"))
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("VISSUE_ROOT", &tracker)
            .env("VISSUE_NO_ROUTE", "1")
            .env("LJOS_SEAT", "saddle")
            .env("LJOS_TRACKER_GIT", "commit")
            .env("PACKSET_URL", "off")
            .output()
            .unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.status.success(), "finish {id}: {text}");
        text
    };
    let drawn = run("proj-draw");
    assert!(
        drawn.contains("sitting ended"),
        "a handed-back drawer claim says the sitting ended: {drawn}"
    );
    let board = std::fs::read_to_string(&file).unwrap();
    let draw_heading = heading(&board, "proj-draw");
    assert!(
        draw_heading.contains("* TODO"),
        "board drawer heading:\n{draw_heading}"
    );
    assert!(
        !draw_heading.contains(":CLAIMED_BY:"),
        "board drawer claim stayed:\n{draw_heading}"
    );
    let draw_file = std::fs::read_to_string(issues.join("proj-draw.org")).unwrap();
    assert!(
        draw_file.contains("* TODO"),
        "issue file stayed STARTED:\n{draw_file}"
    );
    assert!(
        !draw_file.contains(":CLAIMED_BY:"),
        "issue file kept the drawer claim:\n{draw_file}"
    );
    assert!(
        draw_file.contains("#+VISSUE_LEDGER_LOG:"),
        "issue file lost its ledger mark:\n{draw_file}"
    );
    let committed = git(&["show", "HEAD:Software/proj/issues/proj-draw.org"]);
    assert!(
        committed.contains("* TODO") && !committed.contains(":CLAIMED_BY:"),
        "finish commit left the issue file claimed:\n{committed}"
    );
    let committed_board = git(&["show", "HEAD:Software/proj/issues.org"]);
    let committed_draw = heading(&committed_board, "proj-draw");
    assert!(
        committed_draw.contains("* TODO") && !committed_draw.contains(":CLAIMED_BY:"),
        "finish commit left the board claimed:\n{committed_draw}"
    );
    let other = run("proj-othr");
    assert!(
        other.contains("stays claimed"),
        "another seat was handed back: {other}"
    );
    assert!(
        !other.contains("sitting ended"),
        "a claim that stayed still said the sitting ended: {other}"
    );
    let board = std::fs::read_to_string(&file).unwrap();
    let other_heading = heading(&board, "proj-othr");
    assert!(
        other_heading.contains("* STARTED") && other_heading.contains(":CLAIMED_BY: inky@main"),
        "other seat board:\n{other_heading}"
    );
    let other_file = std::fs::read_to_string(issues.join("proj-othr.org")).unwrap();
    assert!(
        other_file.contains("* STARTED") && other_file.contains(":CLAIMED_BY: inky@main"),
        "other seat issue file:\n{other_file}"
    );
    assert!(
        !other_heading.contains("Finished by") && !other_file.contains("Finished by"),
        "a claim that stayed was stamped finished"
    );
    let logged = run("proj-ledg");
    assert!(
        logged.contains("sitting ended"),
        "a ledger-log claim still finishes the board: {logged}"
    );
    let board = std::fs::read_to_string(&file).unwrap();
    let ledg_heading = heading(&board, "proj-ledg");
    assert!(
        ledg_heading.contains("* TODO") && !ledg_heading.contains(":CLAIMED_BY:"),
        "ledger-log board:\n{ledg_heading}"
    );
    let ledg_file = std::fs::read_to_string(issues.join("proj-ledg.org")).unwrap();
    let ledg_copy = heading(&ledg_file, "proj-ledg");
    assert!(
        ledg_copy.contains("* TODO") && !ledg_copy.contains(":CLAIMED_BY:"),
        "a log that still named this seat kept the drawer:\n{ledg_copy}"
    );
    assert!(
        ledg_file.contains("%% prop") && ledg_file.contains("%% prop-del"),
        "the log claim was not handed back:\n{ledg_file}"
    );
}

/// The ledger log has already released the claim, and the drawer snapshot
/// still names this seat. Finish clears that snapshot on the per-issue file
/// and on the board. The log's `prop-del` stays.
#[test]
fn finish_clears_a_drawer_snapshot_the_ledger_log_already_released() {
    const BOARD: &str = "#+TITLE: proj issues\n#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* STARTED [#C] stale drawer\n:PROPERTIES:\n:ID:         proj-stale\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@oldtag\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n";
    let prop = format!(
        "%% prop {}\nCLAIMED_BY\nsaddle@oldtag\n",
        "CLAIMED_BY\nsaddle@oldtag".len()
    );
    let drop_by = format!("%% prop-del {}\nCLAIMED_BY\n", "CLAIMED_BY".len());
    let drop_at = format!("%% prop-del {}\nCLAIMED_AT\n", "CLAIMED_AT".len());
    let state = format!("%% state {}\nTODO\n", "TODO".len());
    let file_body = format!(
        "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 12\n\
* STARTED [#C] stale drawer\n:PROPERTIES:\n:ID:         proj-stale\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@oldtag\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n\n\
#+VISSUE_LEDGER_LOG:\n{prop}{drop_by}{drop_at}{state}"
    );

    let dir = tempfile::tempdir().unwrap();
    script(
        dir.path(),
        "claimdag",
        "#!/bin/sh\ncase \"$1\" in\n  get) echo 'gen=2 state=claimed' ;;\n  \
         release) echo gen=3 ;;\n  complete) echo done ;;\nesac\nexit 0\n",
    );
    script(dir.path(), "vissue", "#!/bin/sh\nexit 0\n");
    let tracker = dir.path().join("tracker");
    let board = tracker.join("Software/proj/issues.org");
    let issues = board.parent().unwrap().join("issues");
    std::fs::create_dir_all(&issues).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&board, BOARD).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(issues.join("proj-stale.org"), &file_body).unwrap();
    let git = |args: &[&str]| {
        let o = isolated_git::command()
            .arg("-C")
            .arg(&tracker)
            .args(args)
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        String::from_utf8_lossy(&o.stdout).into_owned()
    };
    git(&["init", "-q"]);
    git(&["config", "user.email", "seat@example.invalid"]);
    git(&["config", "user.name", "seat"]);
    git(&["config", "core.hooksPath", "/dev/null"]);
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "seed"]);
    let home = dir.path().join("home");
    let runtime = dir.path().join("run");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&runtime).unwrap();
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["finish", "proj-stale", "--assignee", "saddle@oldtag"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join(".state"))
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("VISSUE_ROOT", &tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_SEAT", "saddle")
        .env("LJOS_TRACKER_GIT", "commit")
        .env("PACKSET_URL", "off")
        .output()
        .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{said}");
    assert!(
        said.contains("sitting ended"),
        "a released log still left the sitting open: {said}"
    );
    let board_text = std::fs::read_to_string(&board).unwrap();
    let board_heading = heading(&board_text, "proj-stale");
    assert!(
        board_heading.contains("* TODO") && !board_heading.contains(":CLAIMED_BY:"),
        "board kept the stale claim:\n{board_heading}"
    );
    let stored = std::fs::read_to_string(issues.join("proj-stale.org")).unwrap();
    let file_heading = heading(&stored, "proj-stale");
    assert!(
        file_heading.contains("* TODO") && !file_heading.contains(":CLAIMED_BY:"),
        "stale drawer snapshot stayed:\n{file_heading}"
    );
    assert!(
        stored.contains("%% prop-del") && stored.contains("#+VISSUE_LEDGER_LOG:"),
        "the release record was rewritten:\n{stored}"
    );
    let committed = git(&["show", "HEAD:Software/proj/issues/proj-stale.org"]);
    let committed_heading = heading(&committed, "proj-stale");
    assert!(
        committed_heading.contains("* TODO") && !committed_heading.contains(":CLAIMED_BY:"),
        "finish commit left the stale drawer:\n{committed_heading}"
    );
    assert!(
        committed.contains("%% prop-del"),
        "finish commit rewrote the ledger log:\n{committed}"
    );
    let committed_board = git(&["show", "HEAD:Software/proj/issues.org"]);
    let committed_board_heading = heading(&committed_board, "proj-stale");
    assert!(
        committed_board_heading.contains("* TODO")
            && !committed_board_heading.contains(":CLAIMED_BY:"),
        "finish commit left the board claimed:\n{committed_board_heading}"
    );
}

/// The board heading is already unclaimed. The per-issue drawer still names
/// this seat. Finish visits that file and clears it.
#[test]
fn finish_visits_the_issue_file_when_the_board_is_already_unclaimed() {
    const BOARD: &str = "#+TITLE: proj issues\n#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* TODO [#C] already open\n:PROPERTIES:\n:ID:         proj-open\n:CREATED:    [2026-10-11 Sun]\n\
:END:\n";
    const COPY: &str = "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 10\n\
* STARTED [#C] already open\n:PROPERTIES:\n:ID:         proj-open\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@oldtag\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n\n\
#+VISSUE_LEDGER_LOG:\n";

    let dir = tempfile::tempdir().unwrap();
    script(
        dir.path(),
        "claimdag",
        "#!/bin/sh\ncase \"$1\" in\n  get) echo 'gen=2 state=claimed' ;;\n  \
         release) echo gen=3 ;;\n  *) exit 0 ;;\nesac\n",
    );
    script(dir.path(), "vissue", "#!/bin/sh\nexit 0\n");
    let tracker = dir.path().join("tracker");
    let board = tracker.join("Software/proj/issues.org");
    let issues = board.parent().unwrap().join("issues");
    std::fs::create_dir_all(&issues).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&board, BOARD).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(issues.join("proj-open.org"), COPY).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    let home = dir.path().join("home");
    let runtime = dir.path().join("run");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&runtime).unwrap();
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["finish", "proj-open", "--assignee", "saddle@oldtag"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join(".state"))
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("VISSUE_ROOT", &tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_SEAT", "saddle")
        .env("LJOS_TRACKER_GIT", "off")
        .env("PACKSET_URL", "off")
        .output()
        .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{said}");
    assert!(
        said.contains("sitting ended"),
        "an unclaimed board left the issue file: {said}"
    );
    let copy = std::fs::read_to_string(issues.join("proj-open.org")).unwrap();
    let copy_heading = heading(&copy, "proj-open");
    assert!(
        copy_heading.contains("* TODO") && !copy_heading.contains(":CLAIMED_BY:"),
        "unclaimed board left the issue drawer:\n{copy_heading}"
    );
}

/// The per-issue drawer names another seat. Finish refuses, writes neither
/// copy, and does not say the sitting ended.
#[test]
fn finish_refuses_when_the_issue_file_names_another_seat() {
    const BOARD: &str = "#+TITLE: proj issues\n#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* STARTED [#C] split seats\n:PROPERTIES:\n:ID:         proj-splt\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@oldtag\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n";
    const COPY: &str = "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 10\n\
* STARTED [#C] split seats\n:PROPERTIES:\n:ID:         proj-splt\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: inky@main\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\n#+VISSUE_LEDGER_LOG:\n";

    let dir = tempfile::tempdir().unwrap();
    script(
        dir.path(),
        "claimdag",
        "#!/bin/sh\ncase \"$1\" in\n  get) echo 'gen=2 state=claimed' ;;\n  \
         release) echo gen=3 ;;\n  *) exit 0 ;;\nesac\n",
    );
    script(dir.path(), "vissue", "#!/bin/sh\nexit 0\n");
    let tracker = dir.path().join("tracker");
    let board = tracker.join("Software/proj/issues.org");
    let issues = board.parent().unwrap().join("issues");
    std::fs::create_dir_all(&issues).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&board, BOARD).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(issues.join("proj-splt.org"), COPY).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    let home = dir.path().join("home");
    let runtime = dir.path().join("run");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&runtime).unwrap();
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["finish", "proj-splt", "--assignee", "saddle@oldtag"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join(".state"))
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("VISSUE_ROOT", &tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_SEAT", "saddle")
        .env("LJOS_TRACKER_GIT", "off")
        .env("PACKSET_URL", "off")
        .output()
        .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{said}");
    assert!(
        said.contains("stays claimed by inky@main"),
        "another seat's issue file was not named: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "another seat's issue file still ended the sitting: {said}"
    );
    let board_text = std::fs::read_to_string(&board).unwrap();
    let board_heading = heading(&board_text, "proj-splt");
    assert!(
        board_heading.contains("* STARTED") && board_heading.contains(":CLAIMED_BY: saddle@oldtag"),
        "the board was handed back beside another seat's file:\n{board_heading}"
    );
    let copy = std::fs::read_to_string(issues.join("proj-splt.org")).unwrap();
    assert!(
        copy.contains("* STARTED") && copy.contains(":CLAIMED_BY: inky@main"),
        "another seat's issue file was rewritten:\n{copy}"
    );
}

/// A ledger project's log still names this seat. Finish leaves that file
/// to the ledger write: the drawer snapshot stays, and the original `prop`
/// record stays.
#[test]
fn finish_keeps_a_ledger_projects_log_on_its_own_path() {
    const BOARD: &str = "#+TITLE: proj issues\n#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* STARTED [#C] ledger project\n:PROPERTIES:\n:ID:         proj-real\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@oldtag\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n";
    const COPY: &str = "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 14\n\
* STARTED [#C] ledger project\n:PROPERTIES:\n:ID:         proj-real\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@oldtag\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n\n\
#+VISSUE_LEDGER_LOG:\n%% prop 24\nCLAIMED_BY\nsaddle@oldtag\n";

    let dir = tempfile::tempdir().unwrap();
    script(
        dir.path(),
        "claimdag",
        "#!/bin/sh\ncase \"$1\" in\n  get) echo 'gen=2 state=claimed' ;;\n  \
         release) echo gen=3 ;;\n  *) exit 0 ;;\nesac\n",
    );
    script(dir.path(), "vissue", "#!/bin/sh\nexit 0\n");
    let tracker = dir.path().join("tracker");
    let board = tracker.join("Software/proj/issues.org");
    let issues = board.parent().unwrap().join("issues");
    std::fs::create_dir_all(&issues).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&board, BOARD).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(issues.join("proj-real.org"), COPY).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(issues.join(".ledger"), "1\n").unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    let home = dir.path().join("home");
    let runtime = dir.path().join("run");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&runtime).unwrap();
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["finish", "proj-real", "--assignee", "saddle@oldtag"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join(".state"))
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("VISSUE_ROOT", &tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_SEAT", "saddle")
        .env("LJOS_TRACKER_GIT", "off")
        .env("PACKSET_URL", "off")
        .output()
        .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{said}");
    assert!(
        said.contains("sitting ended"),
        "a ledger project did not finish: {said}"
    );
    let copy = std::fs::read_to_string(issues.join("proj-real.org")).unwrap();
    let (snapshot, log) = copy.split_once("#+VISSUE_LEDGER_LOG:").unwrap();
    assert!(
        snapshot.contains(":CLAIMED_BY: saddle@oldtag"),
        "a ledger project rewrote its drawer snapshot:\n{snapshot}"
    );
    assert!(
        log.contains("%% prop"),
        "a ledger project dropped its log:\n{log}"
    );
}

/// A ledger project's log has already released the claim, and the drawer
/// snapshot still names this seat. Finish leaves that file on the ledger
/// path: the snapshot is not spliced, and the `prop-del` stays.
#[test]
fn finish_leaves_a_released_ledger_snapshot_on_the_ledger_path() {
    const BOARD: &str = "#+TITLE: proj issues\n#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* STARTED [#C] released ledger\n:PROPERTIES:\n:ID:         proj-gone\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@oldtag\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n";
    let prop = format!(
        "%% prop {}\nCLAIMED_BY\nsaddle@oldtag\n",
        "CLAIMED_BY\nsaddle@oldtag".len()
    );
    let drop_by = format!("%% prop-del {}\nCLAIMED_BY\n", "CLAIMED_BY".len());
    let drop_at = format!("%% prop-del {}\nCLAIMED_AT\n", "CLAIMED_AT".len());
    let state = format!("%% state {}\nTODO\n", "TODO".len());
    let copy = format!(
        "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 14\n\
* STARTED [#C] released ledger\n:PROPERTIES:\n:ID:         proj-gone\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@oldtag\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n\n\
#+VISSUE_LEDGER_LOG:\n{prop}{drop_by}{drop_at}{state}"
    );

    let dir = tempfile::tempdir().unwrap();
    // The folded card is already TODO, so finish reaches the hand-back
    // only when the claim graph still holds the ticket.
    let actor = ljos_cli::work_id("saddle@oldtag");
    script(
        dir.path(),
        "claimdag",
        &format!(
            "#!/bin/sh\ncase \"$1\" in\n  get) echo 'gen=2 state=claimed assignee={actor}' ;;\n  \
             release) echo gen=3 ;;\n  *) exit 0 ;;\nesac\n"
        ),
    );
    script(dir.path(), "vissue", "#!/bin/sh\nexit 0\n");
    let tracker = dir.path().join("tracker");
    let board = tracker.join("Software/proj/issues.org");
    let issues = board.parent().unwrap().join("issues");
    std::fs::create_dir_all(&issues).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&board, BOARD).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(issues.join("proj-gone.org"), &copy).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(issues.join(".ledger"), "1\n").unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    let home = dir.path().join("home");
    let runtime = dir.path().join("run");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&runtime).unwrap();
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["finish", "proj-gone", "--assignee", "saddle@oldtag"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join(".state"))
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("VISSUE_ROOT", &tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_SEAT", "saddle")
        .env("LJOS_TRACKER_GIT", "off")
        .env("PACKSET_URL", "off")
        .output()
        .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{said}");
    assert!(
        said.contains("sitting ended"),
        "a released ledger snapshot did not finish: {said}"
    );
    let stored = std::fs::read_to_string(issues.join("proj-gone.org")).unwrap();
    assert_eq!(
        stored, copy,
        "a ledger project spliced a snapshot its log had already released"
    );
}

fn ledger_rec(op: &str, payload: &str) -> String {
    format!("%% {op} {}\n{payload}\n", payload.len())
}

fn ledger_copy(title: &str, id: &str, who: &str, log: &str) -> String {
    format!(
        "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 14\n\
* STARTED [#C] {title}\n:PROPERTIES:\n:ID:         {id}\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: {who}\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n\n\
#+VISSUE_LEDGER_LOG:\n{log}"
    )
}

struct LedgerFinish {
    success: bool,
    said: String,
    stored: String,
}

fn finish_ledger_project(issue: &str, board: &str, copy: &str, claimdag: &str) -> LedgerFinish {
    let dir = tempfile::tempdir().unwrap();
    script(dir.path(), "claimdag", claimdag);
    script(dir.path(), "vissue", "#!/bin/sh\nexit 0\n");
    let tracker = dir.path().join("tracker");
    let board_path = tracker.join("Software/proj/issues.org");
    let issues = board_path.parent().unwrap().join("issues");
    std::fs::create_dir_all(&issues).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&board_path, board).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(issues.join(format!("{issue}.org")), copy).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(issues.join(".ledger"), "1\n").unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    let home = dir.path().join("home");
    let runtime = dir.path().join("run");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&runtime).unwrap();
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["finish", issue, "--assignee", "saddle@oldtag"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join(".state"))
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("VISSUE_ROOT", &tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_SEAT", "saddle")
        .env("LJOS_TRACKER_GIT", "off")
        .env("PACKSET_URL", "off")
        .output()
        .unwrap();
    LedgerFinish {
        success: out.status.success(),
        said: format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
        stored: std::fs::read_to_string(issues.join(format!("{issue}.org"))).unwrap(),
    }
}

const LEDGER_BOARD: &str =
    "#+TITLE: proj issues\n#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* STARTED [#C] ledger project\n:PROPERTIES:\n\
:ID:         proj-real\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@oldtag\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n";

const GRAPH_RELEASES: &str = "#!/bin/sh\ncase \"$1\" in\n  get) echo 'gen=2 state=claimed' ;;\n  \
release) echo gen=3 ;;\n  *) exit 0 ;;\nesac\n";

/// The snapshot still names another seat. The log names this seat. Finish
/// hands that log back and leaves the snapshot where migrate wrote it.
#[test]
fn finish_hands_a_ledger_log_back_when_the_snapshot_names_another_seat() {
    let log = ledger_rec("prop-del", "CLAIMED_BY")
        + &ledger_rec("prop-del", "CLAIMED_AT")
        + &ledger_rec("prop", "CLAIMED_BY\nsaddle@oldtag")
        + &ledger_rec("prop", "CLAIMED_AT\n[2026-10-12 Mon 05:00]")
        + &ledger_rec("state", "STARTED");
    let copy = ledger_copy("taken over", "proj-real", "inky@main", &log);
    let got = finish_ledger_project("proj-real", LEDGER_BOARD, &copy, GRAPH_RELEASES);
    assert!(
        got.success,
        "a ledger log this seat holds did not finish: {}",
        got.said
    );
    assert!(
        got.said.contains("sitting ended"),
        "the stale snapshot kept the sitting: {}",
        got.said
    );
    assert!(
        !got.said.contains("stays claimed"),
        "the snapshot was named as the holder: {}",
        got.said
    );
    let (snapshot, after) = got.stored.split_once("#+VISSUE_LEDGER_LOG:").unwrap();
    assert!(
        snapshot.contains(":CLAIMED_BY: inky@main"),
        "a ledger project spliced its snapshot:\n{snapshot}"
    );
    assert_eq!(
        after.matches("%% prop-del 10\nCLAIMED_BY\n").count(),
        2,
        "the log claim was not handed back:\n{after}"
    );
    assert!(
        after.contains("%% state 4\nTODO\n"),
        "the ledger write did not record TODO:\n{after}"
    );
}

/// The log has already released another seat, and the claim graph still
/// holds this seat. Finish ends the sitting and does not splice the snapshot.
#[test]
fn finish_ends_a_held_sitting_when_a_released_ledger_snapshot_names_another_seat() {
    let actor = ljos_cli::work_id("saddle@oldtag");
    let claimdag = format!(
        "#!/bin/sh\ncase \"$1\" in\n  get) echo 'gen=2 state=claimed assignee={actor}' ;;\n  \
         release) echo gen=3 ;;\n  *) exit 0 ;;\nesac\n"
    );
    let log = ledger_rec("prop-del", "CLAIMED_BY")
        + &ledger_rec("prop-del", "CLAIMED_AT")
        + &ledger_rec("state", "TODO");
    let copy = ledger_copy("released ledger", "proj-free", "inky@main", &log);
    let board = "#+TITLE: proj issues\n#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* TODO [#C] released ledger\n:PROPERTIES:\n:ID:         proj-free\n:CREATED:    [2026-10-11 Sun]\n\
:END:\n";
    let got = finish_ledger_project("proj-free", board, &copy, &claimdag);
    assert!(got.success, "{}", got.said);
    assert!(
        got.said.contains("sitting ended"),
        "a released snapshot blocked the graph hold: {}",
        got.said
    );
    assert!(
        !got.said.contains("stays claimed"),
        "a released seat was still the holder: {}",
        got.said
    );
    assert_eq!(
        got.stored, copy,
        "a ledger project spliced a snapshot its log had already released"
    );
}

/// The folded log names another seat. The snapshot names this seat. Finish
/// refuses that live claim and leaves the file alone.
#[test]
fn finish_refuses_a_ledger_log_held_by_another_seat() {
    let actor = ljos_cli::work_id("saddle@oldtag");
    let claimdag = format!(
        "#!/bin/sh\ncase \"$1\" in\n  get) echo 'gen=2 state=claimed assignee={actor}' ;;\n  \
         release) echo gen=3 ;;\n  *) exit 0 ;;\nesac\n"
    );
    let log = ledger_rec("prop", "CLAIMED_BY\ninky@main");
    let copy = ledger_copy("other log", "proj-real", "saddle@oldtag", &log);
    let got = finish_ledger_project("proj-real", LEDGER_BOARD, &copy, &claimdag);
    assert!(got.success, "{}", got.said);
    assert!(
        got.said.contains("stays claimed by inky@main"),
        "another seat's ledger claim was not named: {}",
        got.said
    );
    assert!(
        !got.said.contains("sitting ended"),
        "another seat's ledger claim ended the sitting: {}",
        got.said
    );
    assert_eq!(got.stored, copy, "another seat's ledger file was rewritten");
}

const NO_GRAPH: &str = "#!/bin/sh\ncase \"$1\" in\n  get) echo 'not found' >&2; exit 1 ;;\n  \
upsert) exit 0 ;;\n  release) echo 'release: status todo' >&2; exit 1 ;;\n  *) exit 0 ;;\nesac\n";

/// The board is already TODO and the claim graph has no node. The per-issue
/// drawer still names this seat. Finish still clears that file.
#[test]
fn finish_visits_the_issue_file_when_no_graph_holds_the_ticket() {
    const BOARD: &str = "#+TITLE: proj issues\n#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* TODO [#C] already open\n:PROPERTIES:\n:ID:         proj-none\n:CREATED:    [2026-10-11 Sun]\n\
:END:\n";
    const COPY: &str = "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 10\n\
* STARTED [#C] already open\n:PROPERTIES:\n:ID:         proj-none\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@oldtag\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n\n\
#+VISSUE_LEDGER_LOG:\n";

    let dir = tempfile::tempdir().unwrap();
    script(dir.path(), "claimdag", NO_GRAPH);
    script(dir.path(), "vissue", "#!/bin/sh\nexit 0\n");
    let tracker = dir.path().join("tracker");
    let board = tracker.join("Software/proj/issues.org");
    let issues = board.parent().unwrap().join("issues");
    std::fs::create_dir_all(&issues).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&board, BOARD).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(issues.join("proj-none.org"), COPY).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    let home = dir.path().join("home");
    let runtime = dir.path().join("run");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&runtime).unwrap();
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["finish", "proj-none", "--assignee", "saddle@oldtag"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join(".state"))
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("VISSUE_ROOT", &tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_SEAT", "saddle")
        .env("LJOS_TRACKER_GIT", "off")
        .env("PACKSET_URL", "off")
        .output()
        .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{said}");
    assert!(
        said.contains("sitting ended"),
        "a missing graph left the issue file: {said}"
    );
    let copy = std::fs::read_to_string(issues.join("proj-none.org")).unwrap();
    let copy_heading = heading(&copy, "proj-none");
    assert!(
        copy_heading.contains("* TODO") && !copy_heading.contains(":CLAIMED_BY:"),
        "a missing graph left the issue drawer:\n{copy_heading}"
    );
}

/// The claim graph has no node, and the per-issue drawer names another seat.
/// Finish names that seat, writes nothing, and does not say the sitting ended.
#[test]
fn finish_names_another_seat_on_the_issue_file_when_no_graph_holds_it() {
    const BOARD: &str = "#+TITLE: proj issues\n#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* STARTED [#C] split seats\n:PROPERTIES:\n:ID:         proj-miss\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@oldtag\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n";
    const COPY: &str = "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 10\n\
* STARTED [#C] split seats\n:PROPERTIES:\n:ID:         proj-miss\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: inky@main\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\n#+VISSUE_LEDGER_LOG:\n";

    let dir = tempfile::tempdir().unwrap();
    script(dir.path(), "claimdag", NO_GRAPH);
    script(dir.path(), "vissue", "#!/bin/sh\nexit 0\n");
    let tracker = dir.path().join("tracker");
    let board = tracker.join("Software/proj/issues.org");
    let issues = board.parent().unwrap().join("issues");
    std::fs::create_dir_all(&issues).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&board, BOARD).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(issues.join("proj-miss.org"), COPY).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    let home = dir.path().join("home");
    let runtime = dir.path().join("run");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&runtime).unwrap();
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["finish", "proj-miss", "--assignee", "saddle@oldtag"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join(".state"))
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("VISSUE_ROOT", &tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_SEAT", "saddle")
        .env("LJOS_TRACKER_GIT", "off")
        .env("PACKSET_URL", "off")
        .output()
        .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{said}");
    assert!(
        said.contains("stays claimed by inky@main"),
        "a missing graph did not name the issue file's seat: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "a missing graph still ended the sitting: {said}"
    );
    let board_text = std::fs::read_to_string(&board).unwrap();
    assert!(
        board_text.contains(":CLAIMED_BY: saddle@oldtag"),
        "the board was handed back:\n{board_text}"
    );
    let copy = std::fs::read_to_string(issues.join("proj-miss.org")).unwrap();
    assert!(
        copy.contains(":CLAIMED_BY: inky@main"),
        "another seat's issue file was rewritten:\n{copy}"
    );
}

/// The board is already TODO and names nobody. The per-issue drawer is an
/// older tag of another seat. Finish names that tag, writes nothing, and
/// does not say the sitting ended. The current tag of this seat is not the
/// tag on the drawer.
#[test]
fn finish_names_another_seats_older_tag_when_the_board_is_unclaimed() {
    const BOARD: &str = "#+TITLE: proj issues\n#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* TODO [#C] other older tag\n:PROPERTIES:\n:ID:         proj-uold\n:CREATED:    [2026-10-11 Sun]\n\
:END:\n";
    const COPY: &str = "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 12\n\
* STARTED [#C] other older tag\n:PROPERTIES:\n:ID:         proj-uold\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: inky@oldtag\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n\n\
#+VISSUE_LEDGER_LOG:\n";

    let dir = tempfile::tempdir().unwrap();
    script(dir.path(), "claimdag", NO_GRAPH);
    script(dir.path(), "vissue", "#!/bin/sh\nexit 0\n");
    let tracker = dir.path().join("tracker");
    let board = tracker.join("Software/proj/issues.org");
    let issues = board.parent().unwrap().join("issues");
    std::fs::create_dir_all(&issues).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&board, BOARD).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(issues.join("proj-uold.org"), COPY).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    let git = |args: &[&str]| {
        let o = isolated_git::command()
            .arg("-C")
            .arg(&tracker)
            .args(args)
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
    };
    git(&["init", "-q"]);
    git(&["config", "user.email", "seat@example.invalid"]);
    git(&["config", "user.name", "seat"]);
    git(&["config", "core.hooksPath", "/dev/null"]);
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "seed"]);
    let seed = git_stdout(&tracker, &["rev-parse", "HEAD"]);
    let home = dir.path().join("home");
    let runtime = dir.path().join("run");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&runtime).unwrap();
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    let run = |args: &[&str]| {
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
            .args(args)
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("PATH", &path)
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_STATE_HOME", home.join(".state"))
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("VISSUE_ROOT", &tracker)
            .env("VISSUE_NO_ROUTE", "1")
            .env("LJOS_SEAT", "saddle")
            .env("LJOS_TRACKER_GIT", "commit")
            .env("PACKSET_URL", "off")
            .output()
            .unwrap();
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        (out.status.success(), said)
    };
    let (ok, said) = run(&["finish", "proj-uold", "--assignee", "saddle@newtag"]);
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by inky@oldtag"),
        "an unclaimed board did not name the other seat's older tag: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "another seat's older tag still ended the sitting: {said}"
    );
    let board_text = std::fs::read_to_string(&board).unwrap();
    assert!(
        board_text.contains("* TODO") && !board_text.contains(":CLAIMED_BY:"),
        "the unclaimed board was rewritten:\n{board_text}"
    );
    assert!(
        !board_text.contains("Finished by") && !board_text.contains("Released by"),
        "a refusal stamped the board:\n{board_text}"
    );
    let copy = std::fs::read_to_string(issues.join("proj-uold.org")).unwrap();
    assert!(
        copy.contains("* STARTED") && copy.contains(":CLAIMED_BY: inky@oldtag"),
        "another seat's older tag was cleared:\n{copy}"
    );
    let (released, release_said) = run(&["release", "proj-uold", "--assignee", "saddle@newtag"]);
    assert!(released, "{release_said}");
    assert!(
        release_said.contains("stays claimed by inky@oldtag"),
        "release did not name the other seat's older tag: {release_said}"
    );
    assert!(
        !release_said.contains("committed"),
        "release recorded a refusal: {release_said}"
    );
    let head = git_stdout(&tracker, &["rev-parse", "HEAD"]);
    assert_eq!(head, seed, "a refusal commit landed: {release_said}");
    let board_text = std::fs::read_to_string(&board).unwrap();
    assert!(
        !board_text.contains("Released by"),
        "release stamped a board that names nobody:\n{board_text}"
    );
}

fn git_stdout(tracker: &Path, args: &[&str]) -> String {
    let o = isolated_git::command()
        .arg("-C")
        .arg(tracker)
        .args(args)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

/// The board still names this seat's older tag and the per-issue drawer
/// names another seat's older tag. `ljos release` names that seat and does
/// not stamp `Released by` or commit the refusal.
#[test]
fn release_does_not_stamp_another_seats_older_tag() {
    const BOARD: &str = "#+TITLE: proj issues\n#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* STARTED [#C] split older tags\n:PROPERTIES:\n:ID:         proj-rold\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@oldtag\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n";
    const COPY: &str = "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 12\n\
* STARTED [#C] split older tags\n:PROPERTIES:\n:ID:         proj-rold\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: inky@oldtag\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n\n\
#+VISSUE_LEDGER_LOG:\n";

    let dir = tempfile::tempdir().unwrap();
    script(dir.path(), "claimdag", NO_GRAPH);
    script(dir.path(), "vissue", "#!/bin/sh\nexit 0\n");
    let tracker = dir.path().join("tracker");
    let board = tracker.join("Software/proj/issues.org");
    let issues = board.parent().unwrap().join("issues");
    std::fs::create_dir_all(&issues).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&board, BOARD).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(issues.join("proj-rold.org"), COPY).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    let git = |args: &[&str]| {
        let o = isolated_git::command()
            .arg("-C")
            .arg(&tracker)
            .args(args)
            .output()
            .unwrap();
        assert!(
            o.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    };
    git(&["init", "-q"]);
    git(&["config", "user.email", "seat@example.invalid"]);
    git(&["config", "user.name", "seat"]);
    git(&["config", "core.hooksPath", "/dev/null"]);
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "seed"]);
    let seed = git(&["rev-parse", "HEAD"]);
    let home = dir.path().join("home");
    let runtime = dir.path().join("run");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&runtime).unwrap();
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["release", "proj-rold", "--assignee", "saddle@newtag"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join(".state"))
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("VISSUE_ROOT", &tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_SEAT", "saddle")
        .env("LJOS_TRACKER_GIT", "commit")
        .env("PACKSET_URL", "off")
        .output()
        .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{said}");
    assert!(
        said.contains("stays claimed by inky@oldtag"),
        "release did not name the other seat's older tag: {said}"
    );
    assert!(
        !said.contains("committed"),
        "a refusal was committed: {said}"
    );
    let board_text = std::fs::read_to_string(&board).unwrap();
    assert!(
        board_text.contains("* STARTED") && board_text.contains(":CLAIMED_BY: saddle@oldtag"),
        "this seat's older tag was cleared:\n{board_text}"
    );
    assert!(
        !board_text.contains("Released by"),
        "a refusal stamped Released by:\n{board_text}"
    );
    let copy = std::fs::read_to_string(issues.join("proj-rold.org")).unwrap();
    assert!(
        copy.contains("* STARTED") && copy.contains(":CLAIMED_BY: inky@oldtag"),
        "another seat's older tag was cleared:\n{copy}"
    );
    assert_eq!(
        git(&["rev-parse", "HEAD"]),
        seed,
        "a refusal commit landed: {said}"
    );
}

fn finish_released_ledger_snapshot(issue: &str, who: &str) -> (bool, String, String, String) {
    let released = format!(
        "%% prop {}\nCLAIMED_BY\nsaddle@oldtag\n%% prop-del {}\nCLAIMED_BY\n\
%% prop-del {}\nCLAIMED_AT\n%% state {}\nTODO\n",
        "CLAIMED_BY\nsaddle@oldtag".len(),
        "CLAIMED_BY".len(),
        "CLAIMED_AT".len(),
        "TODO".len()
    );
    let board = format!(
        "#+TITLE: proj issues\n#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* TODO [#C] released ledger\n:PROPERTIES:\n:ID:         {issue}\n\
:CREATED:    [2026-10-11 Sun]\n:END:\n"
    );
    let copy = format!(
        "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 14\n\
* STARTED [#C] released ledger\n:PROPERTIES:\n:ID:         {issue}\n\
:CREATED:    [2026-10-11 Sun]\n:CLAIMED_BY: {who}\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n\n\
#+VISSUE_LEDGER_LOG:\n{released}"
    );
    let dir = tempfile::tempdir().unwrap();
    script(dir.path(), "claimdag", NO_GRAPH);
    script(dir.path(), "vissue", "#!/bin/sh\nexit 0\n");
    let tracker = dir.path().join("tracker");
    let board_path = tracker.join("Software/proj/issues.org");
    let issues = board_path.parent().unwrap().join("issues");
    std::fs::create_dir_all(&issues).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&board_path, board).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(issues.join(format!("{issue}.org")), &copy).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(issues.join(".ledger"), "1\n").unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    let home = dir.path().join("home");
    let runtime = dir.path().join("run");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&runtime).unwrap();
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["finish", issue, "--assignee", "saddle@oldtag"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join(".state"))
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("VISSUE_ROOT", &tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_SEAT", "saddle")
        .env("LJOS_TRACKER_GIT", "off")
        .env("PACKSET_URL", "off")
        .output()
        .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stored = std::fs::read_to_string(issues.join(format!("{issue}.org"))).unwrap();
    (out.status.success(), said, stored, copy)
}

/// The log has already released the claim, with no graph hold on the
/// ticket. A snapshot that still names a seat is not a sitting, so finish
/// keeps the unclaimed line and leaves the ledger file alone.
#[test]
fn finish_keeps_the_unclaimed_line_for_a_released_ledger_snapshot() {
    for (id, who) in [("proj-gone", "saddle@oldtag"), ("proj-free", "inky@main")] {
        let (success, said, stored, copy) = finish_released_ledger_snapshot(id, who);
        assert!(!success, "{id} finished a released ledger: {said}");
        assert!(
            said.contains("is not claimed and stays TODO"),
            "{id} left the unclaimed line: {said}"
        );
        assert!(
            !said.contains("was not handed back") && !said.contains("claimdag failed"),
            "{id} took the release path: {said}"
        );
        assert!(
            !said.contains("sitting ended") && !said.contains("stays claimed"),
            "{id} treated the snapshot as a live claim: {said}"
        );
        assert_eq!(stored, copy, "{id} rewrote a released ledger");
    }
}

/// The board names this seat. The per-issue snapshot still names another
/// seat, and the log has already deleted that claim. Finish clears the
/// snapshot and hands the board back. A later prop that puts the other
/// seat back is still a refusal.
#[test]
fn finish_clears_a_released_snapshot_that_names_another_seat() {
    const BOARD: &str = "#+TITLE: proj issues\n#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* STARTED [#C] stale other\n:PROPERTIES:\n:ID:         proj-rels\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@oldtag\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n";
    let released = format!(
        "{}{}{}",
        ledger_rec("prop", "CLAIMED_BY\ninky@main"),
        ledger_rec("prop-del", "CLAIMED_BY"),
        ledger_rec("prop-del", "CLAIMED_AT"),
    );
    let copy = format!(
        "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 12\n\
* STARTED [#C] stale other\n:PROPERTIES:\n:ID:         proj-rels\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: inky@main\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n\n\
#+VISSUE_LEDGER_LOG:\n{released}"
    );
    let dir = tempfile::tempdir().unwrap();
    script(dir.path(), "claimdag", NO_GRAPH);
    script(dir.path(), "vissue", "#!/bin/sh\nexit 0\n");
    let tracker = dir.path().join("tracker");
    let board = tracker.join("Software/proj/issues.org");
    let issues = board.parent().unwrap().join("issues");
    std::fs::create_dir_all(&issues).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&board, BOARD).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(issues.join("proj-rels.org"), &copy).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    let home = dir.path().join("home");
    let runtime = dir.path().join("run");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&runtime).unwrap();
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["finish", "proj-rels", "--assignee", "saddle@oldtag"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join(".state"))
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("VISSUE_ROOT", &tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_SEAT", "saddle")
        .env("LJOS_TRACKER_GIT", "off")
        .env("PACKSET_URL", "off")
        .output()
        .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{said}");
    assert!(
        said.contains("sitting ended"),
        "a released snapshot kept the sitting: {said}"
    );
    assert!(
        !said.contains("stays claimed"),
        "a released seat was still the holder: {said}"
    );
    let board_text = std::fs::read_to_string(&board).unwrap();
    let board_heading = heading(&board_text, "proj-rels");
    assert!(
        board_heading.contains("* TODO") && !board_heading.contains(":CLAIMED_BY:"),
        "the board stayed claimed:\n{board_heading}"
    );
    let stored = std::fs::read_to_string(issues.join("proj-rels.org")).unwrap();
    let stored_heading = heading(&stored, "proj-rels");
    assert!(
        stored_heading.contains("* TODO") && !stored_heading.contains(":CLAIMED_BY:"),
        "the released snapshot stayed claimed:\n{stored_heading}"
    );
    assert!(
        stored.contains("#+VISSUE_LEDGER_LOG:"),
        "the issue file lost its ledger mark:\n{stored}"
    );
}

/// The log released another seat and then claimed them again. The snapshot
/// still names that seat. Finish leaves both copies alone.
#[test]
fn finish_keeps_a_snapshot_when_the_log_claims_another_seat_again() {
    const BOARD: &str = "#+TITLE: proj issues\n#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* STARTED [#C] claimed again\n:PROPERTIES:\n:ID:         proj-reclaim\n\
:CREATED:    [2026-10-11 Sun]\n:CLAIMED_BY: saddle@oldtag\n\
:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n";
    let log = format!(
        "{}{}{}",
        ledger_rec("prop-del", "CLAIMED_BY"),
        ledger_rec("prop-del", "CLAIMED_AT"),
        ledger_rec("prop", "CLAIMED_BY\ninky@main"),
    );
    let copy = format!(
        "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 12\n\
* STARTED [#C] claimed again\n:PROPERTIES:\n:ID:         proj-reclaim\n\
:CREATED:    [2026-10-11 Sun]\n:CLAIMED_BY: inky@main\n\
:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n\n\
#+VISSUE_LEDGER_LOG:\n{log}"
    );
    let dir = tempfile::tempdir().unwrap();
    script(dir.path(), "claimdag", NO_GRAPH);
    script(dir.path(), "vissue", "#!/bin/sh\nexit 0\n");
    let tracker = dir.path().join("tracker");
    let board = tracker.join("Software/proj/issues.org");
    let issues = board.parent().unwrap().join("issues");
    std::fs::create_dir_all(&issues).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&board, BOARD).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(issues.join("proj-reclaim.org"), &copy).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    let home = dir.path().join("home");
    let runtime = dir.path().join("run");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&runtime).unwrap();
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["finish", "proj-reclaim", "--assignee", "saddle@oldtag"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join(".state"))
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("VISSUE_ROOT", &tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_SEAT", "saddle")
        .env("LJOS_TRACKER_GIT", "off")
        .env("PACKSET_URL", "off")
        .output()
        .unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{said}");
    assert!(
        said.contains("stays claimed by inky@main"),
        "a live log claim was cleared: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "another seat's log claim ended the sitting: {said}"
    );
    assert_eq!(
        std::fs::read_to_string(&board).unwrap(),
        BOARD,
        "the board was rewritten"
    );
    assert_eq!(
        std::fs::read_to_string(issues.join("proj-reclaim.org")).unwrap(),
        copy,
        "a live log claim was rewritten"
    );
}
