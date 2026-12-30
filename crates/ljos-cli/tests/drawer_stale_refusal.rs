//! `ljos release --stale` does not count a hand-back the per-issue drawer refused.

ljos_test_boot::harness!();

use std::process::Command;

fn running_as_root() -> bool {
    std::fs::read_to_string("/proc/self/status")
        .unwrap_or_default()
        .lines()
        .find_map(|line| line.strip_prefix("Uid:"))
        .and_then(|rest| rest.split_whitespace().next())
        == Some("0")
}

/// `ljos`, or `ljos` without the root file-mode override.
///
/// Mode `000` and mode `0555` are real denials for this process. A root
/// test drops `dac_override` and `dac_read_search` so those modes hold.
fn ljos_cmd() -> Command {
    if running_as_root() {
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut cmd = Command::new("setpriv");
        cmd.args([
            "--securebits",
            "+noroot",
            "--bounding-set",
            "-dac_override,-dac_read_search",
            "--inh-caps",
            "-dac_override,-dac_read_search",
            "--ambient-caps",
            "-dac_override,-dac_read_search",
            "--",
            env!("CARGO_BIN_EXE_ljos"),
        ]);
        cmd
    } else {
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        Command::new(env!("CARGO_BIN_EXE_ljos"))
    }
}

const BOARD: &str = "#+TITLE: proj issues\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* STARTED [#C] edge\n:PROPERTIES:\n:ID:         proj-edge\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@oldtag\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n";

const COPY: &str = "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 10\n\
* STARTED [#C] edge\n:PROPERTIES:\n:ID:         proj-edge\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: inky@main\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\n#+VISSUE_LEDGER_LOG:\n";

#[test]
fn release_stale_does_not_count_a_drawer_another_seat_holds() {
    let dir = tempfile::tempdir().unwrap();
    ljos_cli::install_executable(
        &dir.path().join("claimdag"),
        "#!/bin/sh\ncase \"$1\" in\n  list) echo '[]' ;;\n  *) exit 0 ;;\nesac\n",
    )
    .unwrap();
    ljos_cli::install_executable(&dir.path().join("vissue"), "#!/bin/sh\nexit 0\n").unwrap();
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
    std::fs::write(issues.join("proj-edge.org"), COPY).unwrap();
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
    let out = ljos_cmd()
        .args(["release", "--stale", "--older-than", "1", "--verbose"])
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
        "a refused hand-back did not name the issue file's seat: {said}"
    );
    assert!(
        !said.contains("released proj-edge"),
        "a refused hand-back was counted as released: {said}"
    );
    assert!(
        said.contains("released 0 quiet claims"),
        "a refused hand-back was not left at zero: {said}"
    );
    let board_text = std::fs::read_to_string(&board).unwrap();
    let copy = std::fs::read_to_string(issues.join("proj-edge.org")).unwrap();
    assert_eq!(
        board_text, BOARD,
        "the board was handed back:\n{board_text}"
    );
    assert_eq!(copy, COPY, "another seat's issue file was rewritten");
}

fn plant(graph: &str) -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    ljos_cli::install_executable(&dir.path().join("claimdag"), graph).unwrap();
    ljos_cli::install_executable(&dir.path().join("vissue"), "#!/bin/sh\nexit 0\n").unwrap();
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
    std::fs::write(issues.join("proj-edge.org"), COPY).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    std::fs::create_dir_all(dir.path().join("home")).unwrap();
    std::fs::create_dir_all(dir.path().join("run")).unwrap();
    (dir, board, issues)
}

fn release_at(dir: &std::path::Path, args: &[&str]) -> (bool, String) {
    let path = format!("{}:/usr/bin:/bin", dir.display());
    let home = dir.join("home");
    let runtime = dir.join("run");
    let out = ljos_cmd()
        .args(args)
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join(".state"))
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("VISSUE_ROOT", dir.join("tracker"))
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
    (out.status.success(), said)
}

/// The claim graph still holds this seat. The per-issue drawer names
/// another seat. A stale release leaves the graph node where it was.
#[test]
fn release_stale_leaves_the_graph_when_the_drawer_refuses() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let actor = "a".repeat(32);
    let id = "b".repeat(32);
    let listed = format!(
        "[{{\"id\":\"{id}\",\"status\":\"claimed\",\"assignee\":\"{actor}\",\
         \"summary\":\"proj-edge\",\"updated_unix\":1}}]"
    );
    let mut graph = String::from("#!/bin/sh\n");
    graph.push_str(&format!("echo \"claimdag $*\" >> '{}'\n", log.display()));
    graph.push_str("case \"$1\" in\n");
    graph.push_str(&format!(
        "  list) printf '%s\\n' '{listed}' ;;\n",
        listed = listed
    ));
    graph.push_str("  *) exit 0 ;;\nesac\n");
    let (dir, board, issues) = plant(&graph);
    let (ok, said) = release_at(
        dir.path(),
        &["release", "--stale", "--older-than", "1", "--verbose"],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by inky@main"),
        "a refused drawer did not name the other seat: {said}"
    );
    assert!(
        !said.contains("released proj-edge"),
        "a refused drawer was counted as released: {said}"
    );
    assert!(
        said.contains("released 0 quiet claims"),
        "a refused drawer was not left at zero: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap();
    assert!(
        calls.contains("claimdag list"),
        "the claim graph was not listed: {calls}"
    );
    assert!(
        !calls.contains("claimdag release"),
        "a refused drawer still released the graph claim: {calls}"
    );
    assert_eq!(std::fs::read_to_string(&board).unwrap(), BOARD);
    assert_eq!(
        std::fs::read_to_string(issues.join("proj-edge.org")).unwrap(),
        COPY
    );
}

/// The day-counted stale loop used to count an Ok stays line. A refused
/// drawer stays out of that count, and both files stay as planted.
#[test]
fn release_stale_days_does_not_count_a_refused_drawer() {
    let graph = "#!/bin/sh\ncase \"$1\" in\n  get) echo 'not found' >&2; exit 1 ;;\n  \
         release) echo 'release: status todo' >&2; exit 1 ;;\n  *) exit 0 ;;\nesac\n";
    let (dir, board, issues) = plant(graph);
    let (ok, said) = release_at(
        dir.path(),
        &[
            "release",
            "--stale",
            "--days",
            "0",
            "--yes",
            "--assignee",
            "saddle@oldtag",
        ],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by inky@main"),
        "a refused drawer did not name the other seat: {said}"
    );
    assert!(
        said.contains("released 0 of 1"),
        "a refused drawer was counted in the day-counted release: {said}"
    );
    assert!(
        !said.contains("released 1"),
        "a refused drawer was counted as released: {said}"
    );
    assert_eq!(std::fs::read_to_string(&board).unwrap(), BOARD);
    assert_eq!(
        std::fs::read_to_string(issues.join("proj-edge.org")).unwrap(),
        COPY
    );
}

const COPY_SELF: &str = "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 12\n\
* STARTED [#C] edge\n:PROPERTIES:\n:ID:         proj-edge\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@oldtag\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n\n\
#+VISSUE_LEDGER_LOG:\n";

/// The drawer would accept the hand-back. The claim graph then refuses the
/// release. Both files stay claimed, and the answer says the claim stayed.
#[test]
fn release_stale_keeps_the_drawer_when_the_graph_release_fails() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let actor = "a".repeat(32);
    let id = "b".repeat(32);
    let listed = format!(
        "[{{\"id\":\"{id}\",\"status\":\"claimed\",\"assignee\":\"{actor}\",\
         \"summary\":\"proj-edge\",\"updated_unix\":1}}]"
    );
    let mut graph = String::from("#!/bin/sh\n");
    graph.push_str(&format!("echo \"claimdag $*\" >> '{}'\n", log.display()));
    graph.push_str("case \"$1\" in\n");
    graph.push_str(&format!(
        "  list) printf '%s\\n' '{listed}' ;;\n",
        listed = listed
    ));
    graph.push_str("  release) echo 'release: not assignee' >&2; exit 1 ;;\n");
    graph.push_str("  *) exit 0 ;;\nesac\n");
    let (dir, board, issues) = plant(&graph);
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(issues.join("proj-edge.org"), COPY_SELF).unwrap();
    let (ok, said) = release_at(
        dir.path(),
        &["release", "--stale", "--older-than", "1", "--verbose"],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stayed claimed"),
        "a graph release that failed did not say the claim stayed: {said}"
    );
    assert!(
        said.contains("not assignee"),
        "a graph release that failed hid the graph error: {said}"
    );
    assert!(
        !said.contains("released proj-edge"),
        "a graph release that failed was counted as released: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap();
    assert!(
        calls.contains("claimdag release"),
        "the claim graph was not asked: {calls}"
    );
    assert_eq!(
        std::fs::read_to_string(&board).unwrap(),
        BOARD,
        "the board was cleared when the graph release failed"
    );
    assert_eq!(
        std::fs::read_to_string(issues.join("proj-edge.org")).unwrap(),
        COPY_SELF,
        "the issue file was cleared when the graph release failed"
    );
}

/// The graph release succeeds and the later drawer write fails. Both copies
/// stay claimed, and the claim is put back on the graph.
#[test]
fn release_stale_restores_the_graph_when_the_drawer_write_fails() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let actor = "c".repeat(32);
    let id = "d".repeat(32);
    let listed = format!(
        "[{{\"id\":\"{id}\",\"status\":\"claimed\",\"assignee\":\"{actor}\",\
         \"summary\":\"proj-edge\",\"updated_unix\":1}}]"
    );
    let mut graph = String::from("#!/bin/sh\n");
    graph.push_str(&format!("echo \"claimdag $*\" >> '{}'\n", log.display()));
    graph.push_str("case \"$1\" in\n");
    graph.push_str(&format!(
        "  list) printf '%s\\n' '{listed}' ;;\n",
        listed = listed
    ));
    graph.push_str("  release) exit 0 ;;\n");
    graph.push_str("  claim) exit 0 ;;\n");
    graph.push_str("  *) exit 0 ;;\nesac\n");
    let (dir, board, issues) = plant(&graph);
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(issues.join("proj-edge.org"), COPY_SELF).unwrap();
    ljos_cli::change_mode(&issues, 0o555).unwrap();
    let (ok, said) = release_at(
        dir.path(),
        &["release", "--stale", "--older-than", "1", "--verbose"],
    );
    ljos_cli::change_mode(&issues, 0o755).unwrap();
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a drawer write that failed did not name this seat: {said}"
    );
    assert!(
        said.contains("Permission denied"),
        "a drawer write that failed hid the error: {said}"
    );
    assert!(
        !said.contains("released proj-edge"),
        "a drawer write that failed was counted as released: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap();
    let released = calls.find("claimdag release").expect(&calls);
    let restored = match calls.find("claimdag claim") {
        Some(at) => at,
        None => panic!("the graph claim was not put back:\n{calls}"),
    };
    assert!(
        restored > released,
        "the graph was not claimed again after the release:\n{calls}"
    );
    assert_eq!(std::fs::read_to_string(&board).unwrap(), BOARD);
    assert_eq!(
        std::fs::read_to_string(issues.join("proj-edge.org")).unwrap(),
        COPY_SELF
    );
}

/// `ljos release ID` releases the graph and then writes the drawer.
/// A write that cannot land puts the graph claim back, and both copies stay.
#[test]
fn release_restores_the_graph_when_the_drawer_write_fails() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let mut graph = String::from("#!/bin/sh\n");
    graph.push_str(&format!("echo \"claimdag $*\" >> '{}'\n", log.display()));
    graph.push_str("case \"$1\" in\n");
    graph.push_str("  get) echo 'gen=2 state=claimed' ;;\n");
    graph.push_str("  release) echo gen=3; exit 0 ;;\n");
    graph.push_str("  claim) exit 0 ;;\n");
    graph.push_str("  *) exit 0 ;;\nesac\n");
    let (dir, board, issues) = plant(&graph);
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(issues.join("proj-edge.org"), COPY_SELF).unwrap();
    ljos_cli::change_mode(&issues, 0o555).unwrap();
    let (ok, said) = release_at(
        dir.path(),
        &["release", "proj-edge", "--assignee", "saddle@oldtag"],
    );
    ljos_cli::change_mode(&issues, 0o755).unwrap();
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a drawer write that failed did not name this seat: {said}"
    );
    assert!(
        said.contains("Permission denied"),
        "a drawer write that failed hid the error: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap();
    let released = calls.find("claimdag release").expect(&calls);
    let restored = match calls.find("claimdag claim") {
        Some(at) => at,
        None => panic!("the graph claim was not put back:\n{calls}"),
    };
    assert!(
        restored > released,
        "the graph was not claimed again after the release:\n{calls}"
    );
    assert_eq!(std::fs::read_to_string(&board).unwrap(), BOARD);
    assert_eq!(
        std::fs::read_to_string(issues.join("proj-edge.org")).unwrap(),
        COPY_SELF
    );
}

/// `--dry-run` on the lease path asks the per-issue drawer. A refused
/// drawer is named and left out of the would-release count.
#[test]
fn release_stale_dry_run_asks_the_drawer() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let actor = "e".repeat(32);
    let id = "f".repeat(32);
    let listed = format!(
        "[{{\"id\":\"{id}\",\"status\":\"claimed\",\"assignee\":\"{actor}\",\
         \"summary\":\"proj-edge\",\"updated_unix\":1}}]"
    );
    let mut graph = String::from("#!/bin/sh\n");
    graph.push_str(&format!("echo \"claimdag $*\" >> '{}'\n", log.display()));
    graph.push_str("case \"$1\" in\n");
    graph.push_str(&format!(
        "  list) printf '%s\\n' '{listed}' ;;\n",
        listed = listed
    ));
    graph.push_str("  *) exit 0 ;;\nesac\n");
    let (dir, board, issues) = plant(&graph);
    let (ok, said) = release_at(
        dir.path(),
        &["release", "--stale", "--older-than", "1", "--dry-run"],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by inky@main"),
        "the dry run skipped the per-issue drawer: {said}"
    );
    assert!(
        said.contains("would release 0 quiet claims"),
        "the dry run counted a drawer it would refuse: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap();
    assert!(
        !calls.contains("claimdag release"),
        "the dry run released the graph claim: {calls}"
    );
    assert_eq!(std::fs::read_to_string(&board).unwrap(), BOARD);
    assert_eq!(
        std::fs::read_to_string(issues.join("proj-edge.org")).unwrap(),
        COPY
    );
}

fn logging_graph(dir: &std::path::Path) -> std::path::PathBuf {
    let log = dir.join("claimdag.log");
    let graph = format!(
        "#!/bin/sh\necho \"claimdag $*\" >> '{}'\nexit 0\n",
        log.display()
    );
    ljos_cli::install_executable(&dir.join("claimdag"), graph).unwrap();
    log
}

fn graph_log(log: &std::path::Path) -> String {
    std::fs::read_to_string(log).unwrap_or_default()
}

/// `--days --yes` used to release the graph node and then report that the
/// drawer stayed. The node stays, and both files stay as planted.
#[test]
fn release_stale_days_keeps_the_graph_when_the_drawer_refuses() {
    let (dir, board, issues) = plant("#!/bin/sh\nexit 0\n");
    let log = logging_graph(dir.path());
    let (ok, said) = release_at(
        dir.path(),
        &[
            "release",
            "--stale",
            "--days",
            "0",
            "--yes",
            "--assignee",
            "saddle@oldtag",
        ],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by inky@main"),
        "a refused drawer did not name the other seat: {said}"
    );
    assert!(
        said.contains("released 0 of 1"),
        "a refused drawer was counted in the day-counted release: {said}"
    );
    let calls = graph_log(&log);
    assert!(
        !calls.contains("claimdag release"),
        "a refused drawer still released the graph claim: {calls}"
    );
    assert_eq!(std::fs::read_to_string(&board).unwrap(), BOARD);
    assert_eq!(
        std::fs::read_to_string(issues.join("proj-edge.org")).unwrap(),
        COPY
    );
}

/// A refused day-counted release used to say each handed-back ticket is TODO.
/// Nothing was handed back, so the count does not say that.
#[test]
fn release_stale_days_does_not_call_a_kept_claim_todo() {
    let (dir, _, _) = plant("#!/bin/sh\nexit 0\n");
    let _log = logging_graph(dir.path());
    let (ok, said) = release_at(
        dir.path(),
        &[
            "release",
            "--stale",
            "--days",
            "0",
            "--yes",
            "--assignee",
            "saddle@oldtag",
        ],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("released 0 of 1 claim."),
        "a kept claim was not left at zero: {said}"
    );
    assert!(
        !said.contains("TODO again"),
        "a kept claim was called TODO: {said}"
    );
    assert!(
        said.contains("stays claimed by inky@main"),
        "a kept claim did not name the other seat: {said}"
    );
}

/// The day-counted preview used to promise a hand-back the drawer refuses.
#[test]
fn release_stale_days_preview_leaves_out_a_refused_drawer() {
    let (dir, board, issues) = plant("#!/bin/sh\nexit 0\n");
    let log = logging_graph(dir.path());
    let (ok, said) = release_at(
        dir.path(),
        &[
            "release",
            "--stale",
            "--days",
            "0",
            "--assignee",
            "saddle@oldtag",
        ],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by inky@main"),
        "the preview did not name the other seat: {said}"
    );
    assert!(
        !said.contains("would go back"),
        "the preview counted a drawer the release would refuse: {said}"
    );
    let calls = graph_log(&log);
    assert!(
        !calls.contains("claimdag release"),
        "the preview released the graph claim: {calls}"
    );
    assert_eq!(std::fs::read_to_string(&board).unwrap(), BOARD);
    assert_eq!(
        std::fs::read_to_string(issues.join("proj-edge.org")).unwrap(),
        COPY
    );
}

/// `ljos release ID` shares the gate. Another seat's file keeps the graph.
#[test]
fn release_keeps_the_graph_when_the_issue_file_names_another_seat() {
    let (dir, board, issues) = plant("#!/bin/sh\nexit 0\n");
    let log = logging_graph(dir.path());
    let (ok, said) = release_at(
        dir.path(),
        &["release", "proj-edge", "--assignee", "saddle@oldtag"],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by inky@main"),
        "another seat's issue file was not named: {said}"
    );
    let calls = graph_log(&log);
    assert!(
        !calls.contains("claimdag release"),
        "another seat's issue file still released the graph claim: {calls}"
    );
    assert_eq!(std::fs::read_to_string(&board).unwrap(), BOARD);
    assert_eq!(
        std::fs::read_to_string(issues.join("proj-edge.org")).unwrap(),
        COPY
    );
}

/// Finish shares the gate. The sitting stays open and the graph stays put.
#[test]
fn finish_keeps_the_graph_when_the_issue_file_names_another_seat() {
    let (dir, board, issues) = plant("#!/bin/sh\nexit 0\n");
    let log = logging_graph(dir.path());
    let (ok, said) = release_at(
        dir.path(),
        &["finish", "proj-edge", "--assignee", "saddle@oldtag"],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by inky@main"),
        "another seat's issue file was not named: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "another seat's issue file still ended the sitting: {said}"
    );
    let calls = graph_log(&log);
    assert!(
        !calls.contains("claimdag release"),
        "another seat's issue file still released the graph claim: {calls}"
    );
    assert_eq!(std::fs::read_to_string(&board).unwrap(), BOARD);
    assert_eq!(
        std::fs::read_to_string(issues.join("proj-edge.org")).unwrap(),
        COPY
    );
}

/// The day count used to call the ticket TODO when the issues lock broke
/// after the graph release. The claim is put back, and the zero line stands
/// on its own.
#[test]
fn release_stale_days_does_not_call_a_locked_drawer_todo() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant("#!/bin/sh\nexit 0\n");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(issues.join("proj-edge.org"), COPY_SELF).unwrap();
    let lock = board.with_extension("org.lock");
    let graph = format!(
        "#!/bin/sh\necho \"claimdag $*\" >> '{}'\ncase \"$1\" in\n  \
         get) echo 'gen=2 state=claimed' ;;\n  \
         release) rm -f '{}'; mkdir '{}'; echo gen=3 ;;\n  \
         claim) exit 0 ;;\n  *) exit 0 ;;\nesac\n",
        log.display(),
        lock.display(),
        lock.display(),
    );
    ljos_cli::install_executable(&dir.path().join("claimdag"), graph).unwrap();
    let (ok, said) = release_at(
        dir.path(),
        &[
            "release",
            "--stale",
            "--days",
            "0",
            "--yes",
            "--assignee",
            "saddle@oldtag",
        ],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a lock that broke did not name this seat: {said}"
    );
    assert!(
        said.contains("released 0 of 1 claim."),
        "a kept lock failure was not left at zero: {said}"
    );
    assert!(
        !said.contains("TODO again"),
        "a kept lock failure was called TODO: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap();
    let released = calls.find("claimdag release").expect(&calls);
    let restored = match calls.find("claimdag claim") {
        Some(at) => at,
        None => panic!("the graph claim was not put back:\n{calls}"),
    };
    assert!(restored > released, "{calls}");
    assert_eq!(std::fs::read_to_string(&board).unwrap(), BOARD);
    assert_eq!(
        std::fs::read_to_string(issues.join("proj-edge.org")).unwrap(),
        COPY_SELF
    );
}
