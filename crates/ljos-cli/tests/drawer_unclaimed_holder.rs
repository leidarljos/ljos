//! A per-issue drawer another seat holds, when the board names nobody.
//!
//! Finish names that seat and writes nothing. The sitting stays open.
//! A refused write of the issue file, with no claim graph node, names
//! this seat and the write error when the board names this seat or
//! names nobody. A board naming some other seat keeps the send message.

ljos_test_boot::harness!();

use std::path::Path;
use std::process::Command;

fn running_as_root() -> bool {
    std::fs::read_to_string("/proc/self/status")
        .unwrap_or_default()
        .lines()
        .find_map(|line| line.strip_prefix("Uid:"))
        .and_then(|rest| rest.split_whitespace().next())
        == Some("0")
}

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

fn subject_read_fails(path: &Path) -> bool {
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut cmd = if running_as_root() {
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
            "cat",
        ]);
        cmd
    } else {
        Command::new("cat")
    };
    cmd.arg(path);
    let out = cmd.output().unwrap();
    !out.status.success()
}

fn script(dir: &Path, name: &str, body: &str) {
    let path = dir.join(name);
    ljos_cli::install_executable(&path, body).unwrap();
}

const NO_GRAPH: &str = "#!/bin/sh\ncase \"$1\" in\n  get) echo 'not found' >&2; exit 1 ;;\n  \
upsert) exit 0 ;;\n  release) echo 'release: status todo' >&2; exit 1 ;;\n  *) exit 0 ;;\nesac\n";

const FILE_INKY: &str = "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 10\n\
* STARTED [#C] edge\n:PROPERTIES:\n:ID:         proj-edge\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: inky@main\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\n#+VISSUE_LEDGER_LOG:\n";

const FILE_SELF: &str = "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 12\n\
* STARTED [#C] edge\n:PROPERTIES:\n:ID:         proj-edge\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@oldtag\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n\n\
#+VISSUE_LEDGER_LOG:\n";

const BOARD_TODO: &str = "#+TITLE: proj issues\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* TODO [#C] edge\n:PROPERTIES:\n:ID:         proj-edge\n:CREATED:    [2026-10-11 Sun]\n:END:\n";

const BOARD_STARTED_NONE: &str = "#+TITLE: proj issues\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* STARTED [#C] edge\n:PROPERTIES:\n:ID:         proj-edge\n:CREATED:    [2026-10-11 Sun]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"BLOCKED\" [2026-10-11 Sun 05:00]\n:END:\n";

const BOARD_SELF: &str = "#+TITLE: proj issues\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* STARTED [#C] edge\n:PROPERTIES:\n:ID:         proj-edge\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@oldtag\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n";

fn plant(graph: &str, board: &str, copy: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    script(dir.path(), "claimdag", graph);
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
    std::fs::write(issues.join("proj-edge.org"), copy).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    std::fs::create_dir_all(dir.path().join("home")).unwrap();
    std::fs::create_dir_all(dir.path().join("run")).unwrap();
    dir
}

fn finish(dir: &Path) -> (bool, String) {
    let path = format!("{}:/usr/bin:/bin", dir.display());
    let home = dir.join("home");
    let runtime = dir.join("run");
    let out = ljos_cmd()
        .args(["finish", "proj-edge", "--assignee", "saddle@oldtag"])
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

fn release_at(dir: &Path) -> (bool, String) {
    let path = format!("{}:/usr/bin:/bin", dir.display());
    let home = dir.join("home");
    let runtime = dir.join("run");
    let out = ljos_cmd()
        .args(["release", "proj-edge", "--assignee", "saddle@oldtag"])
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

fn stored(dir: &Path) -> (String, String) {
    let board = dir.join("tracker/Software/proj/issues.org");
    let file = dir.join("tracker/Software/proj/issues/proj-edge.org");
    (
        std::fs::read_to_string(board).unwrap(),
        std::fs::read_to_string(file).unwrap(),
    )
}

/// The board is already TODO and names nobody. The per-issue drawer names
/// another seat, and the claim graph has no node.
#[test]
fn finish_names_another_seat_when_the_board_names_nobody() {
    let dir = plant(NO_GRAPH, BOARD_TODO, FILE_INKY);
    let (ok, said) = finish(dir.path());
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by inky@main"),
        "an unclaimed board hid the issue file's seat: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "an unclaimed board still ended the sitting: {said}"
    );
    assert!(
        !said.contains("Finished by"),
        "an unclaimed board still finished: {said}"
    );
    let (board, copy) = stored(dir.path());
    assert_eq!(board, BOARD_TODO, "the unclaimed board was rewritten");
    assert_eq!(copy, FILE_INKY, "another seat's issue file was rewritten");
}

/// The board is STARTED and names nobody. The per-issue drawer names another
/// seat. Finish names that seat and leaves both copies as they were.
#[test]
fn finish_names_another_seat_when_a_started_board_names_nobody() {
    let dir = plant(NO_GRAPH, BOARD_STARTED_NONE, FILE_INKY);
    let (ok, said) = finish(dir.path());
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by inky@main"),
        "a started board with nobody on it hid the issue file's seat: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "a started board with nobody on it still ended the sitting: {said}"
    );
    let (board, copy) = stored(dir.path());
    assert_eq!(
        board, BOARD_STARTED_NONE,
        "the unclaimed started board was rewritten"
    );
    assert_eq!(copy, FILE_INKY, "another seat's issue file was rewritten");
}

/// The claim graph has no node, and the per-issue file cannot be written.
/// Finish names the holder. It does not replace that line with the graph's
/// `status todo`, and it does not say the sitting ended.
#[test]
fn finish_names_the_holder_when_the_issue_file_cannot_be_written_and_no_graph_holds_it() {
    let dir = plant(NO_GRAPH, BOARD_SELF, FILE_SELF);
    let issues = dir.path().join("tracker/Software/proj/issues");
    ljos_cli::change_mode(&issues, 0o555).unwrap();
    let (ok, said) = finish(dir.path());
    ljos_cli::change_mode(&issues, 0o755).unwrap();
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a missing graph hid the holder when the issue file could not be written: {said}"
    );
    assert!(
        said.contains("Permission denied"),
        "a missing graph hid the write error: {said}"
    );
    assert!(
        !said.contains("was not handed back"),
        "a missing graph replaced the holder with the graph error: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "a missing graph still ended the sitting: {said}"
    );
    let (_, copy) = stored(dir.path());
    assert_eq!(copy, FILE_SELF, "the issue file changed");
}

fn subject_list_fails(path: &Path) -> bool {
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut cmd = if running_as_root() {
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
            "ls",
        ]);
        cmd
    } else {
        Command::new("ls")
    };
    cmd.arg(path);
    let out = cmd.output().unwrap();
    !out.status.success()
}

struct PutModeBack<'a> {
    file: &'a std::fs::File,
    mode: u32,
}

impl Drop for PutModeBack<'_> {
    fn drop(&mut self) {
        let _ = ljos_cli::change_mode_of(self.file, self.mode);
    }
}

/// The board is TODO and names nobody. The per-issue file cannot be read.
/// Finish names the holder and the read error. It does not say the ticket
/// is unclaimed, and it does not say the sitting ended.
#[test]
fn finish_names_the_holder_when_the_issue_file_cannot_be_read_and_the_board_names_nobody() {
    let dir = plant(NO_GRAPH, BOARD_TODO, FILE_SELF);
    let file = dir
        .path()
        .join("tracker/Software/proj/issues/proj-edge.org");
    // `change_mode` opens the path, so a mode of 000 cannot be put back that
    // way. The open descriptor can. Root can still read mode 000, so the
    // subject drops the file-mode override and the check does too.
    let opened = std::fs::File::open(&file).unwrap();
    ljos_cli::change_mode_of(&opened, 0o000).unwrap();
    let _back = PutModeBack {
        file: &opened,
        mode: 0o644,
    };
    assert!(subject_read_fails(&file), "mode 000 was still readable");
    let (ok, said) = finish(dir.path());
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "an unreadable issue file was treated as nobody's claim: {said}"
    );
    assert!(
        said.contains("Permission denied"),
        "an unreadable issue file hid the read error: {said}"
    );
    assert!(
        !said.contains("is not claimed"),
        "an unreadable issue file said the ticket was not claimed: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "an unreadable issue file still ended the sitting: {said}"
    );
    drop(_back);
    let (board, copy) = stored(dir.path());
    assert_eq!(board, BOARD_TODO, "the unclaimed board was rewritten");
    assert_eq!(copy, FILE_SELF, "the unreadable issue file changed");
}

/// Mode 000 on the issues directory never reaches the file read.
/// `is_file` does not see the drawer, and finish still keeps the stays line.
#[test]
fn finish_names_the_holder_when_the_issues_directory_cannot_be_searched() {
    let dir = plant(NO_GRAPH, BOARD_TODO, FILE_SELF);
    let issues = dir.path().join("tracker/Software/proj/issues");
    let opened = std::fs::File::open(&issues).unwrap();
    ljos_cli::change_mode_of(&opened, 0o000).unwrap();
    let _back = PutModeBack {
        file: &opened,
        mode: 0o755,
    };
    assert!(subject_list_fails(&issues), "mode 000 was still searchable");
    let (ok, said) = finish(dir.path());
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "an unsearchable issues directory was treated as nobody's claim: {said}"
    );
    assert!(
        said.contains("Permission denied"),
        "an unsearchable issues directory hid the error: {said}"
    );
    assert!(
        !said.contains("is not claimed"),
        "an unsearchable issues directory said the ticket was not claimed: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "an unsearchable issues directory still ended the sitting: {said}"
    );
    drop(_back);
    let (board, copy) = stored(dir.path());
    assert_eq!(board, BOARD_TODO, "the unclaimed board was rewritten");
    assert_eq!(copy, FILE_SELF, "the issue file changed");
}

fn mark_ledger(dir: &Path) {
    let marker = dir.join("tracker/Software/proj/issues/.ledger");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(marker, "1\n").unwrap();
}

fn releasing_graph(log: &Path) -> String {
    format!(
        "#!/bin/sh\necho \"claimdag $*\" >> '{}'\ncase \"$1\" in\n  \
         get) echo 'gen=2 state=claimed' ;;\n  release) echo gen=3 ;;\n  \
         *) exit 0 ;;\nesac\n",
        log.display()
    )
}

fn logged_quiet_graph(log: &Path) -> String {
    format!(
        "#!/bin/sh\necho \"claimdag $*\" >> '{}'\n{NO_GRAPH}",
        log.display()
    )
}

fn graph_calls(log: &Path) -> String {
    std::fs::read_to_string(log).unwrap_or_default()
}

/// The project is a ledger. A read of the issue file fails, and the claim
/// graph would release. Finish names this seat and the read error. The
/// graph stays, both files stay, and the sitting stays open.
#[test]
fn finish_names_the_holder_when_a_ledger_issue_file_cannot_be_read() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let dir = plant(&releasing_graph(&log), BOARD_SELF, FILE_SELF);
    mark_ledger(dir.path());
    let file = dir
        .path()
        .join("tracker/Software/proj/issues/proj-edge.org");
    let opened = std::fs::File::open(&file).unwrap();
    ljos_cli::change_mode_of(&opened, 0o000).unwrap();
    let _back = PutModeBack {
        file: &opened,
        mode: 0o644,
    };
    assert!(
        subject_read_fails(&file),
        "mode 000 on the ledger issue file was still readable"
    );
    let (ok, said) = finish(dir.path());
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "an unreadable ledger issue file was dropped: {said}"
    );
    assert!(
        said.contains("Permission denied"),
        "an unreadable ledger issue file hid the read error: {said}"
    );
    assert!(
        !said.contains("could not drop"),
        "an unreadable ledger issue file was reported after the graph moved: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "an unreadable ledger issue file still ended the sitting: {said}"
    );
    assert!(
        !said.contains("is not claimed"),
        "an unreadable ledger issue file said the ticket was not claimed: {said}"
    );
    let calls = graph_calls(&log);
    assert!(
        !calls.contains("claimdag release"),
        "an unreadable ledger issue file still released the graph claim: {calls}"
    );
    assert!(
        !calls.contains("claimdag claim"),
        "an unreadable ledger issue file minted a graph claim: {calls}"
    );
    drop(_back);
    let (board, copy) = stored(dir.path());
    assert_eq!(board, BOARD_SELF, "the ledger board was rewritten");
    assert_eq!(copy, FILE_SELF, "the unreadable ledger issue file changed");
}

/// The board is TODO and names nobody. A read of the ledger issue file
/// fails, and the claim graph has no node. Finish keeps the stays line.
#[test]
fn finish_names_the_holder_when_a_ledger_issue_file_cannot_be_read_and_the_board_names_nobody() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let dir = plant(&logged_quiet_graph(&log), BOARD_TODO, FILE_SELF);
    mark_ledger(dir.path());
    let file = dir
        .path()
        .join("tracker/Software/proj/issues/proj-edge.org");
    let opened = std::fs::File::open(&file).unwrap();
    ljos_cli::change_mode_of(&opened, 0o000).unwrap();
    let _back = PutModeBack {
        file: &opened,
        mode: 0o644,
    };
    assert!(subject_read_fails(&file), "mode 000 was still readable");
    let (ok, said) = finish(dir.path());
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "an unreadable ledger file on an unclaimed board was nobody's claim: {said}"
    );
    assert!(
        said.contains("Permission denied"),
        "an unreadable ledger file on an unclaimed board hid the read error: {said}"
    );
    assert!(
        !said.contains("is not claimed"),
        "an unreadable ledger file said the ticket was not claimed: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "an unreadable ledger file still ended the sitting: {said}"
    );
    let calls = graph_calls(&log);
    assert!(
        !calls.contains("claimdag release"),
        "an unreadable ledger file still released the graph claim: {calls}"
    );
    drop(_back);
    let (board, copy) = stored(dir.path());
    assert_eq!(board, BOARD_TODO, "the unclaimed board was rewritten");
    assert_eq!(copy, FILE_SELF, "the unreadable ledger issue file changed");
}

/// A directory stands at the ledger issue path. The read fails with an
/// error other than permission denied. Finish names this seat, leaves the
/// claim graph, and keeps the sitting open.
#[test]
fn finish_names_the_holder_when_a_ledger_issue_path_is_a_directory() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let dir = plant(&releasing_graph(&log), BOARD_SELF, FILE_SELF);
    mark_ledger(dir.path());
    let file = dir
        .path()
        .join("tracker/Software/proj/issues/proj-edge.org");
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    assert!(
        subject_read_fails(&file),
        "a directory at the ledger issue path was still readable"
    );
    let (ok, said) = finish(dir.path());
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a directory at the ledger issue path was dropped: {said}"
    );
    assert!(
        said.contains("Is a directory"),
        "a directory at the ledger issue path hid the read error: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "a directory at the ledger issue path still ended the sitting: {said}"
    );
    assert!(
        !said.contains("could not drop"),
        "a directory at the ledger issue path was reported after the graph moved: {said}"
    );
    let calls = graph_calls(&log);
    assert!(
        !calls.contains("claimdag release"),
        "a directory at the ledger issue path still released the graph claim: {calls}"
    );
    let board =
        std::fs::read_to_string(dir.path().join("tracker/Software/proj/issues.org")).unwrap();
    assert_eq!(board, BOARD_SELF, "the ledger board was rewritten");
    assert!(
        file.is_dir(),
        "the ledger issue path was no longer a directory"
    );
}

/// The project directory's case differs from the id. The project is a
/// ledger, and a read of the issue file fails. Finish names this seat.
/// The claim graph stays.
#[test]
fn finish_names_the_holder_when_a_case_different_ledger_issue_file_cannot_be_read() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let dir = plant(&releasing_graph(&log), BOARD_SELF, FILE_SELF);
    mark_ledger(dir.path());
    let from = dir.path().join("tracker/Software/proj");
    let dest = dir.path().join("tracker/Software/Proj");
    #[expect(
        clippy::disallowed_methods,
        reason = "renames a project directory in the test tracker"
    )]
    std::fs::rename(&from, &dest).unwrap();
    let file = dest.join("issues/proj-edge.org");
    let opened = std::fs::File::open(&file).unwrap();
    ljos_cli::change_mode_of(&opened, 0o000).unwrap();
    let _back = PutModeBack {
        file: &opened,
        mode: 0o644,
    };
    assert!(
        subject_read_fails(&file),
        "mode 000 on the case-different ledger issue file was still readable"
    );
    let (ok, said) = finish(dir.path());
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a case-different ledger issue file was dropped: {said}"
    );
    assert!(
        said.contains("Permission denied"),
        "a case-different ledger issue file hid the read error: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "a case-different ledger issue file still ended the sitting: {said}"
    );
    assert!(
        !said.contains("is not claimed"),
        "a case-different ledger issue file said the ticket was not claimed: {said}"
    );
    let calls = graph_calls(&log);
    assert!(
        !calls.contains("claimdag release"),
        "a case-different ledger issue file still released the graph claim: {calls}"
    );
    drop(_back);
    let board = std::fs::read_to_string(dest.join("issues.org")).unwrap();
    assert_eq!(
        board, BOARD_SELF,
        "the case-different ledger board was rewritten"
    );
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        FILE_SELF,
        "the case-different ledger issue file changed"
    );
}

/// A readable ledger issue file keeps the finish path it has now. The
/// early board check and the lock refusal leave that path in place.
#[test]
fn finish_still_ends_when_a_ledger_issue_file_can_be_read() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let dir = plant(&releasing_graph(&log), BOARD_SELF, FILE_SELF);
    mark_ledger(dir.path());
    let (ok, said) = finish(dir.path());
    assert!(ok, "{said}");
    assert!(
        said.contains("sitting ended"),
        "a readable ledger issue file did not end the sitting: {said}"
    );
    assert!(
        !said.contains("stays claimed"),
        "a readable ledger issue file was refused: {said}"
    );
    let calls = graph_calls(&log);
    assert!(
        calls.contains("claimdag release"),
        "a readable ledger issue file left the claim graph: {calls}"
    );
}

/// The board is TODO and names nobody. The ledger issue file has a heading
/// with no `:ID:`, so it does not fold. The claim graph has no node.
/// Finish names this seat. It does not say the ticket is not claimed.
#[test]
fn finish_names_the_holder_when_a_ledger_issue_file_does_not_parse_and_the_board_names_nobody() {
    let stray = FILE_SELF.replace(
        "\n#+VISSUE_LEDGER_LOG:\n",
        "\n* TODO stray\n\n#+VISSUE_LEDGER_LOG:\n",
    );
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let dir = plant(&logged_quiet_graph(&log), BOARD_TODO, &stray);
    mark_ledger(dir.path());
    let (ok, said) = finish(dir.path());
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "an unparsed ledger file on an unclaimed board was nobody's claim: {said}"
    );
    assert!(
        said.contains(":ID: property missing"),
        "an unparsed ledger file hid the parse error: {said}"
    );
    assert!(
        !said.contains("is not claimed"),
        "an unparsed ledger file said the ticket was not claimed: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "an unparsed ledger file still ended the sitting: {said}"
    );
    let calls = graph_calls(&log);
    assert!(
        !calls.contains("claimdag release"),
        "an unparsed ledger file still released the graph claim: {calls}"
    );
    let (board, copy) = stored(dir.path());
    assert_eq!(board, BOARD_TODO, "the unclaimed board was rewritten");
    assert_eq!(copy, stray, "the unparsed ledger issue file changed");
}

const FILE_NO_HEADING: &str = "\
#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 2\n\n\
#+VISSUE_LEDGER_LOG:\n%% prop 24\nCLAIMED_BY\nsaddle@oldtag\n";

fn assert_ledger_fold_stays(dir: &Path, log: &Path, filed: &str, why: &str, marker: &str) {
    let (ok, said) = finish(dir);
    assert!(ok, "{why} finish failed: {said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "{why} finish dropped the holder: {said}"
    );
    assert!(
        said.contains(marker),
        "{why} finish hid the fold error: {said}"
    );
    assert!(
        !said.contains("is not claimed"),
        "{why} finish said the ticket was not claimed: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "{why} finish ended the sitting: {said}"
    );
    let (ok, said) = release_at(dir);
    assert!(ok, "{why} release failed: {said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "{why} release dropped the holder: {said}"
    );
    assert!(
        !said.contains("is not claimed"),
        "{why} release said the ticket was not claimed: {said}"
    );
    let calls = graph_calls(log);
    assert!(
        !calls.contains("claimdag release"),
        "{why} released the graph claim: {calls}"
    );
    let (board, copy) = stored(dir);
    assert_eq!(board, BOARD_TODO, "{why} rewrote the board");
    assert_eq!(copy, filed, "{why} rewrote the issue file");
}

/// The board is TODO with nobody on it. The ledger snapshot parses, and
/// the log's replace record fails to apply, so `ledger::load` fails. The
/// claim graph has no node. Finish and release name this seat. The
/// unclaimed line stays out, and the sitting stays open.
#[test]
fn finish_names_the_holder_when_a_ledger_log_record_does_not_apply() {
    let mut filed = FILE_SELF.to_string();
    filed.push_str("%% replace 13\n* TODO stray\n");
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let dir = plant(&logged_quiet_graph(&log), BOARD_TODO, &filed);
    mark_ledger(dir.path());
    assert_ledger_fold_stays(
        dir.path(),
        &log,
        &filed,
        "a ledger log record",
        ":ID: property missing",
    );
}

/// The board is TODO with nobody on it. The ledger issue file has no
/// heading. The log still names this seat, so the fold fails. Finish and
/// release name this seat.
#[test]
fn finish_names_the_holder_when_a_ledger_issue_file_has_no_heading() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let dir = plant(&logged_quiet_graph(&log), BOARD_TODO, FILE_NO_HEADING);
    mark_ledger(dir.path());
    assert_ledger_fold_stays(
        dir.path(),
        &log,
        FILE_NO_HEADING,
        "a ledger file with no heading",
        "no heading",
    );
}

fn file_held_by(who: &str) -> String {
    FILE_SELF.replace(":CLAIMED_BY: saddle@oldtag", &format!(":CLAIMED_BY: {who}"))
}

fn ledger_rec(op: &str, payload: &str) -> String {
    format!("%% {op} {}\n{payload}\n", payload.len())
}

const BOARD_NO_ID: &str = "#+TITLE: proj issues\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* TODO [#C] edge\n:PROPERTIES:\n:CREATED:    [2026-10-11 Sun]\n:END:\n";

const FILE_NO_HEADING_INKY: &str = "\
#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 2\n\n\
#+VISSUE_LEDGER_LOG:\n%% prop 20\nCLAIMED_BY\ninky@main\n";

fn assert_other_seat_stays(
    dir: &Path,
    log: &Path,
    filed: &str,
    board: &str,
    why: &str,
    marker: &str,
) {
    let (ok, said) = finish(dir);
    assert!(ok, "{why} finish failed: {said}");
    assert!(
        said.contains("stays claimed by inky@main"),
        "{why} finish dropped the holder: {said}"
    );
    assert!(
        !said.contains("stays claimed by saddle@oldtag"),
        "{why} finish named the caller: {said}"
    );
    assert!(
        said.contains(marker),
        "{why} finish hid the fold error: {said}"
    );
    assert!(
        !said.contains("is not claimed"),
        "{why} finish said the ticket was not claimed: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "{why} finish ended the sitting: {said}"
    );
    let (ok, said) = release_at(dir);
    assert!(ok, "{why} release failed: {said}");
    assert!(
        said.contains("stays claimed by inky@main"),
        "{why} release dropped the holder: {said}"
    );
    assert!(
        !said.contains("stays claimed by saddle@oldtag"),
        "{why} release named the caller: {said}"
    );
    assert!(
        !said.contains("is not claimed"),
        "{why} release said the ticket was not claimed: {said}"
    );
    let calls = graph_calls(log);
    assert!(
        !calls.contains("claimdag release"),
        "{why} released the graph claim: {calls}"
    );
    let (stored_board, copy) = stored(dir);
    assert_eq!(stored_board, board, "{why} rewrote the board");
    assert_eq!(copy, filed, "{why} rewrote the issue file");
}

/// The board is TODO and names nobody. The ledger snapshot names another
/// seat, and a later replace record fails to apply. Finish and release
/// name that seat.
#[test]
fn finish_names_the_other_seat_when_a_ledger_log_record_does_not_apply() {
    let mut filed = file_held_by("inky@main");
    filed.push_str("%% replace 13\n* TODO stray\n");
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let dir = plant(&logged_quiet_graph(&log), BOARD_TODO, &filed);
    mark_ledger(dir.path());
    assert_other_seat_stays(
        dir.path(),
        &log,
        &filed,
        BOARD_TODO,
        "a ledger snapshot naming another seat",
        ":ID: property missing",
    );
}

/// The snapshot names this seat. A log prop then names another seat, and
/// the next record fails to apply. The holder that remains is the prop.
#[test]
fn finish_names_the_log_holder_when_a_ledger_prop_lands_before_a_bad_record() {
    let mut filed = FILE_SELF.to_string();
    filed.push_str(&ledger_rec("prop", "CLAIMED_BY\ninky@main"));
    filed.push_str("%% replace 13\n* TODO stray\n");
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let dir = plant(&logged_quiet_graph(&log), BOARD_TODO, &filed);
    mark_ledger(dir.path());
    assert_other_seat_stays(
        dir.path(),
        &log,
        &filed,
        BOARD_TODO,
        "a ledger prop before a bad record",
        ":ID: property missing",
    );
}

/// The snapshot names this seat. A replace record names another seat, and
/// a later prop has no value. The holder that remains is the replace.
#[test]
fn finish_names_the_replace_holder_when_a_later_ledger_prop_does_not_apply() {
    let heading = "\
* STARTED [#C] edge\n:PROPERTIES:\n:ID:         proj-edge\n\
:CREATED:    [2026-10-11 Sun]\n:CLAIMED_BY: inky@main\n:END:\n";
    let mut filed = FILE_SELF.to_string();
    filed.push_str(&ledger_rec("replace", heading));
    filed.push_str(&ledger_rec("prop", "NOVALUE"));
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let dir = plant(&logged_quiet_graph(&log), BOARD_TODO, &filed);
    mark_ledger(dir.path());
    assert_other_seat_stays(
        dir.path(),
        &log,
        &filed,
        BOARD_TODO,
        "a ledger replace before a bad prop",
        "missing a value",
    );
}

/// The snapshot has no heading. The log's prop names another seat.
/// Finish and release name that seat.
#[test]
fn finish_names_the_log_holder_when_a_ledger_file_has_no_heading() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let dir = plant(&logged_quiet_graph(&log), BOARD_TODO, FILE_NO_HEADING_INKY);
    mark_ledger(dir.path());
    assert_other_seat_stays(
        dir.path(),
        &log,
        FILE_NO_HEADING_INKY,
        BOARD_TODO,
        "a ledger file with no heading naming another seat",
        "no heading",
    );
}

/// The snapshot does not parse, and its raw `CLAIMED_BY` line names
/// another seat. The board is TODO and names nobody. Finish names the
/// raw holder.
#[test]
fn finish_names_the_raw_holder_when_a_ledger_snapshot_does_not_parse() {
    let stray = file_held_by("inky@main").replace(
        "\n#+VISSUE_LEDGER_LOG:\n",
        "\n* TODO stray\n\n#+VISSUE_LEDGER_LOG:\n",
    );
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let dir = plant(&logged_quiet_graph(&log), BOARD_TODO, &stray);
    mark_ledger(dir.path());
    assert_other_seat_stays(
        dir.path(),
        &log,
        &stray,
        BOARD_TODO,
        "an unparsed ledger snapshot naming another seat",
        ":ID: property missing",
    );
}

/// The board has no `:ID:`, so it does not parse, and the issue file's
/// snapshot does not parse either. The raw line names another seat.
/// Finish names that seat and does not call the claim graph.
#[test]
fn finish_names_the_raw_holder_when_a_ledger_board_does_not_parse() {
    let stray = file_held_by("inky@main").replace(
        "\n#+VISSUE_LEDGER_LOG:\n",
        "\n* TODO stray\n\n#+VISSUE_LEDGER_LOG:\n",
    );
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let dir = plant(&logged_quiet_graph(&log), BOARD_NO_ID, &stray);
    mark_ledger(dir.path());
    assert_other_seat_stays(
        dir.path(),
        &log,
        &stray,
        BOARD_NO_ID,
        "a ledger board that does not parse",
        ":ID: property missing",
    );
}

/// The board heading names this seat. The ledger fold stops on a record
/// that left another seat. The stopped fold is the name that remains.
#[test]
fn finish_names_the_stopped_fold_when_the_board_names_this_seat() {
    let mut filed = FILE_SELF.to_string();
    filed.push_str(&ledger_rec("prop", "CLAIMED_BY\ninky@main"));
    filed.push_str("%% replace 13\n* TODO stray\n");
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let dir = plant(&logged_quiet_graph(&log), BOARD_SELF, &filed);
    mark_ledger(dir.path());
    let (ok, said) = finish(dir.path());
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by inky@main"),
        "a stopped fold lost to the board heading: {said}"
    );
    assert!(
        !said.contains("stays claimed by saddle@oldtag"),
        "a stopped fold named the heading: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "a stopped fold ended the sitting: {said}"
    );
    let calls = graph_calls(&log);
    assert!(
        !calls.contains("claimdag release"),
        "a stopped fold released the graph: {calls}"
    );
    let (board, copy) = stored(dir.path());
    assert_eq!(board, BOARD_SELF, "the board heading was rewritten");
    assert_eq!(copy, filed, "the issue file was rewritten");
}

/// `ljos release` names the holder a stopped ledger fold still has.
/// The board heading names this seat. The fold stops on another seat.
/// The graph stays, and both files stay.
#[test]
fn release_names_the_stopped_fold_when_the_board_names_this_seat() {
    let mut filed = FILE_SELF.to_string();
    filed.push_str(&ledger_rec("prop", "CLAIMED_BY\ninky@main"));
    filed.push_str("%% replace 13\n* TODO stray\n");
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let dir = plant(&logged_quiet_graph(&log), BOARD_SELF, &filed);
    mark_ledger(dir.path());
    let (ok, said) = release_at(dir.path());
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by inky@main"),
        "a stopped fold lost to the board heading: {said}"
    );
    assert!(
        !said.contains("stays claimed by saddle@oldtag"),
        "a stopped fold named the heading: {said}"
    );
    let calls = graph_calls(&log);
    assert!(
        !calls.contains("claimdag release"),
        "a stopped fold released the graph: {calls}"
    );
    let (board, copy) = stored(dir.path());
    assert_eq!(board, BOARD_SELF, "the board heading was rewritten");
    assert_eq!(copy, filed, "the issue file was rewritten");
}

fn done_graph(log: &Path) -> String {
    let actor = ljos_cli::work_id("inky@main:proj-edge");
    format!(
        "#!/bin/sh\necho \"claimdag $*\" >> '{log}'\ncase \"$1\" in\n  \
         get) echo \"$2 done task unset gen=2 assignee={actor} proj-edge\" ;;\n  \
         release) echo 'release: status done' >&2; exit 1 ;;\n  \
         *) exit 0 ;;\nesac\n",
        log = log.display(),
        actor = actor,
    )
}

/// The folded log names another seat and the node is already done.
/// Finish names that seat. The sitting stays open and both files stay.
#[test]
fn finish_names_the_folded_seat_when_the_ledger_node_is_finished() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let dir = plant(&done_graph(&log), BOARD_TODO, FILE_INKY);
    mark_ledger(dir.path());
    let (ok, said) = finish(dir.path());
    assert!(!ok, "{said}");
    assert!(
        said.contains("held by another (inky@main)")
            && said.contains("not by saddle@oldtag")
            && said.contains("ljos send inky TEXT"),
        "a finished ledger node hid the folded seat: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "a finished ledger node ended the sitting: {said}"
    );
    let (board, copy) = stored(dir.path());
    assert_eq!(board, BOARD_TODO, "the board was rewritten");
    assert_eq!(copy, FILE_INKY, "the folded issue file was rewritten");
}

/// The log already released the snapshot, and the node is done. The
/// snapshot still names another seat. The folded log is the live claim,
/// so finish ends the sitting and leaves the snapshot in the file.
#[test]
fn finish_keeps_a_released_ledger_snapshot_when_the_node_is_finished() {
    let drop_by = format!("%% prop-del {}\nCLAIMED_BY\n", "CLAIMED_BY".len());
    let drop_at = format!("%% prop-del {}\nCLAIMED_AT\n", "CLAIMED_AT".len());
    let filed = format!("{FILE_INKY}{drop_by}{drop_at}");
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let dir = plant(&done_graph(&log), BOARD_TODO, &filed);
    mark_ledger(dir.path());
    let (ok, said) = finish(dir.path());
    assert!(ok, "{said}");
    assert!(
        said.contains("sitting ended"),
        "a released ledger snapshot left the sitting open: {said}"
    );
    assert!(
        !said.contains("held by another"),
        "a released ledger snapshot was a finished holder: {said}"
    );
    let (board, copy) = stored(dir.path());
    assert_eq!(board, BOARD_TODO, "the board was rewritten");
    assert!(
        copy.contains(":CLAIMED_BY: inky@main") && copy.contains("%% prop-del"),
        "the released ledger snapshot was cleared:\n{copy}"
    );
}
