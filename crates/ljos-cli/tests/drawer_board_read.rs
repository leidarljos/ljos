//! An unreadable project file keeps the claim graph.
//!
//! `find` drops a parse error, and the router error is dropped after that.
//! `ljos release` used to free the graph and print the graph's success line
//! while both copies stayed claimed. A read that fails after the release
//! puts the claim back, and finish does not say the sitting ended.

ljos_test_boot::harness!();

use std::os::unix::fs::FileTypeExt as _;
use std::path::{Path, PathBuf};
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
/// Mode `000` is a real denial for this process. A root test drops
/// `dac_override` and `dac_read_search` so that mode holds.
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
    let mut cmd = if running_as_root() {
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
            "cat",
        ]);
        cmd
    } else {
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        Command::new("cat")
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

const BOARD: &str = "#+TITLE: proj issues\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* STARTED [#C] edge\n:PROPERTIES:\n:ID:         proj-edge\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@oldtag\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n";

const FILE: &str = "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 12\n\
* STARTED [#C] edge\n:PROPERTIES:\n:ID:         proj-edge\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@oldtag\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n\n\
#+VISSUE_LEDGER_LOG:\n";

fn plant(graph: &str) -> (tempfile::TempDir, PathBuf, PathBuf) {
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
    std::fs::write(issues.join("proj-edge.org"), FILE).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    std::fs::create_dir_all(dir.path().join("home")).unwrap();
    std::fs::create_dir_all(dir.path().join("run")).unwrap();
    (dir, board, issues)
}

fn run(dir: &Path, args: &[&str]) -> (bool, String) {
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

fn logging_graph(log: &Path) -> String {
    format!(
        "#!/bin/sh\necho \"claimdag $*\" >> '{}'\nexit 0\n",
        log.display()
    )
}

/// The project file cannot be opened. `ljos release` names this seat and
/// does not call the claim graph. Both copies stay as planted.
#[test]
fn release_keeps_the_graph_when_the_board_cannot_be_read() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant(&logging_graph(&log));
    let opened = std::fs::File::open(&board).unwrap();
    ljos_cli::change_mode_of(&opened, 0o000).unwrap();
    let _back = PutModeBack {
        file: &opened,
        mode: 0o644,
    };
    assert!(
        subject_read_fails(&board),
        "mode 000 on the project file was still readable"
    );
    let (ok, said) = run(
        dir.path(),
        &["release", "proj-edge", "--assignee", "saddle@oldtag"],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "an unreadable project file did not name this seat: {said}"
    );
    assert!(
        said.contains("Permission denied"),
        "an unreadable project file hid the read error: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("claimdag release"),
        "an unreadable project file still released the graph claim: {calls}"
    );
    assert!(
        !calls.contains("claimdag claim"),
        "an unreadable project file minted a graph claim: {calls}"
    );
    drop(_back);
    assert_eq!(std::fs::read_to_string(&board).unwrap(), BOARD);
    assert_eq!(
        std::fs::read_to_string(issues.join("proj-edge.org")).unwrap(),
        FILE
    );
}

/// The project file is a directory, so the read fails with an error other
/// than permission denied. `ljos release` names this seat and does not call
/// the claim graph. The issue file stays as planted.
#[test]
fn release_keeps_the_graph_when_the_board_is_not_a_file() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant(&logging_graph(&log));
    std::fs::remove_file(&board).unwrap();
    std::fs::create_dir(&board).unwrap();
    assert!(
        subject_read_fails(&board),
        "a directory at the project path was still readable"
    );
    let (ok, said) = run(
        dir.path(),
        &["release", "proj-edge", "--assignee", "saddle@oldtag"],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a project path that is not a file did not name this seat: {said}"
    );
    assert!(
        said.contains("Is a directory"),
        "a directory was reported as another read error: {said}"
    );
    assert!(
        !said.contains("Permission denied"),
        "a directory was reported as permission denied: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("claimdag release"),
        "a directory still released the graph claim: {calls}"
    );
    assert!(
        !calls.contains("claimdag claim"),
        "a directory minted a graph claim: {calls}"
    );
    assert!(board.is_dir(), "the project path was replaced");
    assert_eq!(
        std::fs::read_to_string(issues.join("proj-edge.org")).unwrap(),
        FILE
    );
}

fn chmod_on_release(log: &Path, board: &Path) -> String {
    let mut graph = String::from("#!/bin/sh\n");
    graph.push_str(&format!("echo \"claimdag $*\" >> '{}'\n", log.display()));
    graph.push_str("case \"$1\" in\n");
    graph.push_str("  get) echo 'gen=2 state=claimed' ;;\n");
    graph.push_str(&format!(
        "  release) chmod 000 '{}'; echo gen=3; exit 0 ;;\n",
        board.display()
    ));
    graph.push_str("  claim) exit 0 ;;\n");
    graph.push_str("  *) exit 0 ;;\nesac\n");
    graph
}

fn assert_same_actor_restored(calls: &str) {
    let release_at = calls.find("claimdag release").expect(calls);
    let claim_at = match calls.find("claimdag claim") {
        Some(at) => at,
        None => panic!("the graph claim was not put back:\n{calls}"),
    };
    assert!(
        claim_at > release_at,
        "the graph was not claimed again after the release:\n{calls}"
    );
    let release_line = calls
        .lines()
        .find(|line| line.starts_with("claimdag release"))
        .expect(calls);
    let claim_line = calls
        .lines()
        .find(|line| line.starts_with("claimdag claim"))
        .expect(calls);
    let mut release_words = release_line.split_whitespace();
    let id = release_words.nth(2).expect(release_line);
    let actor = release_words.nth(1).expect(release_line);
    assert!(
        claim_line.split_whitespace().any(|word| word == id),
        "the restored claim used another id:\n{claim_line}\n{release_line}"
    );
    assert!(
        claim_line.split_whitespace().any(|word| word == actor),
        "the restored claim used another actor:\n{claim_line}\n{release_line}"
    );
}

/// The project file can be read, then the graph release makes it unreadable.
/// Finish puts the claim back and does not say the sitting ended.
#[test]
fn finish_restores_the_graph_when_the_board_cannot_be_read_after_release() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant("#!/bin/sh\nexit 0\n");
    let opened = std::fs::File::open(&board).unwrap();
    let graph = chmod_on_release(&log, &board);
    ljos_cli::install_executable(&dir.path().join("claimdag"), graph).unwrap();
    let _back = PutModeBack {
        file: &opened,
        mode: 0o644,
    };
    let (ok, said) = run(
        dir.path(),
        &["finish", "proj-edge", "--assignee", "saddle@oldtag"],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a project file that could not be read did not name this seat: {said}"
    );
    assert!(
        said.contains("Permission denied"),
        "a project file that could not be read hid the error: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "a project file that could not be read still ended the sitting: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert_same_actor_restored(&calls);
    drop(_back);
    assert_eq!(std::fs::read_to_string(&board).unwrap(), BOARD);
    assert_eq!(
        std::fs::read_to_string(issues.join("proj-edge.org")).unwrap(),
        FILE
    );
}

/// The lease path releases the graph, then the project file cannot be read.
/// The claim goes back on the graph, and the release is not counted.
#[test]
fn release_stale_restores_the_graph_when_the_board_cannot_be_read() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let actor = "c".repeat(32);
    let id = "d".repeat(32);
    let listed = format!(
        "[{{\"id\":\"{id}\",\"status\":\"claimed\",\"assignee\":\"{actor}\",\
         \"summary\":\"proj-edge\",\"updated_unix\":1}}]"
    );
    let (dir, board, issues) = plant("#!/bin/sh\nexit 0\n");
    let opened = std::fs::File::open(&board).unwrap();
    let mut graph = chmod_on_release(&log, &board);
    let list = format!("  list) printf '%s\\n' '{listed}' ;;\n");
    let with_list = graph.replacen("case \"$1\" in\n", &format!("case \"$1\" in\n{list}"), 1);
    graph = with_list;
    ljos_cli::install_executable(&dir.path().join("claimdag"), graph).unwrap();
    let _back = PutModeBack {
        file: &opened,
        mode: 0o644,
    };
    let (ok, said) = run(
        dir.path(),
        &["release", "--stale", "--older-than", "1", "--verbose"],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a project file that could not be read did not name this seat: {said}"
    );
    assert!(
        said.contains("Permission denied"),
        "a project file that could not be read hid the error: {said}"
    );
    assert!(
        said.contains("released 0 quiet claims"),
        "a project file that could not be read was counted as released: {said}"
    );
    assert!(
        !said.contains("released proj-edge"),
        "a project file that could not be read was named as released: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert_same_actor_restored(&calls);
    drop(_back);
    assert_eq!(std::fs::read_to_string(&board).unwrap(), BOARD);
    assert_eq!(
        std::fs::read_to_string(issues.join("proj-edge.org")).unwrap(),
        FILE
    );
}

/// The project path is a symlink loop, so opening it fails with an error
/// other than permission denied. `ljos release` names this seat and does
/// not call the claim graph. The per-issue copy stays as planted.
#[test]
fn release_keeps_the_graph_when_the_board_read_is_not_permission_denied() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant(&logging_graph(&log));
    std::fs::remove_file(&board).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "a symlink loop is the read error under test"
    )]
    std::os::unix::fs::symlink("issues.org", &board).unwrap();
    let (ok, said) = run(
        dir.path(),
        &["release", "proj-edge", "--assignee", "saddle@oldtag"],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "an unreadable project path did not name this seat: {said}"
    );
    assert!(
        said.contains("Too many levels of symbolic links"),
        "a symlink loop hid the read error: {said}"
    );
    assert!(
        !said.contains("Permission denied"),
        "a symlink loop was reported as permission denied: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("claimdag release"),
        "a symlink loop still released the graph claim: {calls}"
    );
    assert!(
        !calls.contains("claimdag claim"),
        "a symlink loop minted a graph claim: {calls}"
    );
    assert!(
        std::fs::symlink_metadata(&board)
            .unwrap()
            .file_type()
            .is_symlink(),
        "the project path was replaced"
    );
    assert_eq!(
        std::fs::read_to_string(issues.join("proj-edge.org")).unwrap(),
        FILE
    );
}

/// The project file is a link whose target is absent. That open error is
/// `NotFound`, not a permission denial. `ljos release` names this seat and
/// leaves the claim graph uncalled.
#[test]
fn release_keeps_the_graph_when_the_board_link_has_no_target() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant(&logging_graph(&log));
    std::fs::remove_file(&board).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "a test plants a dangling link so the open error is NotFound"
    )]
    std::os::unix::fs::symlink("absent-target", &board).unwrap();
    let (ok, said) = run(
        dir.path(),
        &["release", "proj-edge", "--assignee", "saddle@oldtag"],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a link with no target did not name this seat: {said}"
    );
    assert!(
        said.contains("os error 2"),
        "a link with no target was not reported as a missing target: {said}"
    );
    assert!(
        !said.contains("Permission denied"),
        "a link with no target was reported as a permission denial: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("claimdag release"),
        "a link with no target still released the graph claim: {calls}"
    );
    assert!(
        !calls.contains("claimdag claim"),
        "a link with no target minted a graph claim: {calls}"
    );
    assert_eq!(
        std::fs::read_link(&board).unwrap(),
        std::path::PathBuf::from("absent-target")
    );
    assert_eq!(
        std::fs::read_to_string(issues.join("proj-edge.org")).unwrap(),
        FILE
    );
}

fn rename_project(board: &Path, name: &str) -> PathBuf {
    let parent = board.parent().unwrap();
    let dest = parent.parent().unwrap().join(name);
    #[expect(
        clippy::disallowed_methods,
        reason = "renames a project directory in the test tracker"
    )]
    std::fs::rename(parent, &dest).unwrap();
    dest.join("issues.org")
}

/// The project directory's case differs from the id, and the file cannot
/// be read. `ljos release` names this seat and does not call the claim
/// graph. Both copies stay as planted.
#[test]
fn release_keeps_the_graph_when_the_project_directory_case_differs() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, _) = plant(&logging_graph(&log));
    let board = rename_project(&board, "Proj");
    let issues = board.parent().unwrap().join("issues");
    let opened = std::fs::File::open(&board).unwrap();
    ljos_cli::change_mode_of(&opened, 0o000).unwrap();
    let _back = PutModeBack {
        file: &opened,
        mode: 0o644,
    };
    assert!(
        subject_read_fails(&board),
        "mode 000 on the case-different project file was still readable"
    );
    let (ok, said) = run(
        dir.path(),
        &["release", "proj-edge", "--assignee", "saddle@oldtag"],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a case-different project file did not name this seat: {said}"
    );
    assert!(
        said.contains("Permission denied"),
        "a case-different project file hid the read error: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("claimdag release"),
        "a case-different project file still released the graph claim: {calls}"
    );
    assert!(
        !calls.contains("claimdag claim"),
        "a case-different project file minted a graph claim: {calls}"
    );
    drop(_back);
    assert_eq!(std::fs::read_to_string(&board).unwrap(), BOARD);
    assert_eq!(
        std::fs::read_to_string(issues.join("proj-edge.org")).unwrap(),
        FILE
    );
}

/// A nested project file cannot be read. The bare id is the one `find`
/// resolves when the file can be read. `ljos release` names this seat and
/// does not call the claim graph.
#[test]
fn release_keeps_the_graph_when_the_nested_board_cannot_be_read() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant(&logging_graph(&log));
    let board_text = std::fs::read_to_string(&board)
        .unwrap()
        .replace("proj-edge", "brio-3333");
    let file_text = std::fs::read_to_string(issues.join("proj-edge.org"))
        .unwrap()
        .replace("proj-edge", "brio-3333");
    std::fs::remove_dir_all(board.parent().unwrap()).unwrap();
    let nest = dir.path().join("tracker/Software/Infra/brio");
    std::fs::create_dir_all(nest.join("issues")).unwrap();
    let board = nest.join("issues.org");
    let stamped = format!("#+VISSUE: 1\n{board_text}");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&board, &stamped).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(nest.join("issues/brio-3333.org"), &file_text).unwrap();
    let opened = std::fs::File::open(&board).unwrap();
    ljos_cli::change_mode_of(&opened, 0o000).unwrap();
    let _back = PutModeBack {
        file: &opened,
        mode: 0o644,
    };
    assert!(
        subject_read_fails(&board),
        "mode 000 on the nested project file was still readable"
    );
    let (ok, said) = run(
        dir.path(),
        &["release", "brio-3333", "--assignee", "saddle@oldtag"],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "an unreadable nested project file did not name this seat: {said}"
    );
    assert!(
        said.contains("Permission denied"),
        "an unreadable nested project file hid the read error: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("claimdag release"),
        "an unreadable nested project file still released the graph claim: {calls}"
    );
    assert!(
        !calls.contains("claimdag claim"),
        "an unreadable nested project file minted a graph claim: {calls}"
    );
    drop(_back);
    assert_eq!(std::fs::read_to_string(&board).unwrap(), stamped);
    assert_eq!(
        std::fs::read_to_string(nest.join("issues/brio-3333.org")).unwrap(),
        file_text
    );
}

/// The project file reads, and another heading has no `:ID:`. `find` drops
/// that parse error. `ljos release` names this seat and does not call the
/// claim graph. Finish does not say the sitting ended.
#[test]
fn release_keeps_the_graph_when_the_board_does_not_parse() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant(&logging_graph(&log));
    let mut broken = std::fs::read_to_string(&board).unwrap();
    broken.push_str("\n* TODO stray\n");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&board, &broken).unwrap();
    let (ok, said) = run(
        dir.path(),
        &["release", "proj-edge", "--assignee", "saddle@oldtag"],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a project file that does not parse did not name this seat: {said}"
    );
    assert!(
        said.contains(":ID: property missing"),
        "a project file that does not parse hid the parse error: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("claimdag release"),
        "a project file that does not parse still released the graph claim: {calls}"
    );
    assert!(
        !calls.contains("claimdag claim"),
        "a project file that does not parse minted a graph claim: {calls}"
    );
    assert_eq!(std::fs::read_to_string(&board).unwrap(), broken);
    assert_eq!(
        std::fs::read_to_string(issues.join("proj-edge.org")).unwrap(),
        FILE
    );
    let (ok, said) = run(
        dir.path(),
        &["finish", "proj-edge", "--assignee", "saddle@oldtag"],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "finish of a project file that does not parse did not name this seat: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "finish of a project file that does not parse ended the sitting: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("claimdag release"),
        "finish of a project file that does not parse released the graph claim: {calls}"
    );
}

/// The project file is mode 000 before finish starts. Finish names this
/// seat, does not say the sitting ended, and does not call the claim graph.
#[test]
fn finish_names_the_holder_when_the_board_cannot_be_read() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant(&logging_graph(&log));
    let opened = std::fs::File::open(&board).unwrap();
    ljos_cli::change_mode_of(&opened, 0o000).unwrap();
    let _back = PutModeBack {
        file: &opened,
        mode: 0o644,
    };
    assert!(
        subject_read_fails(&board),
        "mode 000 on the project file was still readable"
    );
    let (ok, said) = run(
        dir.path(),
        &["finish", "proj-edge", "--assignee", "saddle@oldtag"],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "finish of an unreadable project file did not name this seat: {said}"
    );
    assert!(
        said.contains("Permission denied"),
        "finish of an unreadable project file hid the read error: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "finish of an unreadable project file ended the sitting: {said}"
    );
    assert!(
        !said.contains("store is not writable"),
        "finish of an unreadable project file blamed the store: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("claimdag"),
        "finish of an unreadable project file called the claim graph: {calls}"
    );
    drop(_back);
    assert_eq!(std::fs::read_to_string(&board).unwrap(), BOARD);
    assert_eq!(
        std::fs::read_to_string(issues.join("proj-edge.org")).unwrap(),
        FILE
    );
}

fn run_within(dir: &Path, args: &[&str], limit: std::time::Duration) -> (bool, String) {
    use std::os::unix::process::CommandExt as _;
    let path = format!("{}:/usr/bin:/bin", dir.display());
    let home = dir.join("home");
    let runtime = dir.join("run");
    let mut cmd = ljos_cmd();
    cmd.args(args)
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
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .process_group(0);
    let child = cmd.spawn().unwrap();
    let id = child.id();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(child.wait_with_output());
    });
    let out = match rx.recv_timeout(limit) {
        Ok(out) => out.unwrap(),
        Err(_) => {
            #[expect(
                clippy::disallowed_methods,
                reason = "stops a hung ljos so the test can fail"
            )]
            let _ = std::process::Command::new("kill")
                .args(["-KILL", &format!("-{id}")])
                .output();
            return (false, "ljos did not return".to_string());
        }
    };
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.success(), said)
}

/// The project file is a fifo. Opening it waits for a writer. Release and
/// finish return the stays line without calling the claim graph.
#[test]
fn release_refuses_a_fifo_project_file_without_waiting() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant(&logging_graph(&log));
    std::fs::remove_file(&board).unwrap();
    let c_path = std::ffi::CString::new(board.to_string_lossy().as_bytes()).unwrap();
    // SAFETY: `c_path` is a NUL-terminated path that lives until mkfifo returns.
    let rc = unsafe { libc::mkfifo(c_path.as_ptr(), 0o644) };
    assert_eq!(rc, 0, "mkfifo: {}", std::io::Error::last_os_error());
    let limit = std::time::Duration::from_secs(5);
    let (ok, said) = run_within(
        dir.path(),
        &["release", "proj-edge", "--assignee", "saddle@oldtag"],
        limit,
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a fifo project file did not name this seat: {said}"
    );
    assert!(
        said.contains("not a regular file"),
        "a fifo project file hid the read error: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("claimdag"),
        "a fifo project file called the claim graph: {calls}"
    );
    let (ok, said) = run_within(
        dir.path(),
        &["finish", "proj-edge", "--assignee", "saddle@oldtag"],
        limit,
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "finish of a fifo project file did not name this seat: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "finish of a fifo project file ended the sitting: {said}"
    );
    assert!(
        said.contains("not a regular file"),
        "finish of a fifo project file hid the read error: {said}"
    );
    assert!(
        std::fs::metadata(&board).unwrap().file_type().is_fifo(),
        "the fifo was replaced"
    );
    assert_eq!(
        std::fs::read_to_string(issues.join("proj-edge.org")).unwrap(),
        FILE
    );
}

/// Two nested project files share a last segment. The earlier directory
/// cannot be read. The later one can. Release names this seat from the
/// earlier file and does not call the claim graph.
#[test]
fn release_keeps_the_graph_when_an_earlier_nested_board_cannot_be_read() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant(&logging_graph(&log));
    let board_text = std::fs::read_to_string(&board)
        .unwrap()
        .replace("proj-edge", "brio-3333");
    let file_text = std::fs::read_to_string(issues.join("proj-edge.org"))
        .unwrap()
        .replace("proj-edge", "brio-3333");
    std::fs::remove_dir_all(board.parent().unwrap()).unwrap();
    let early = dir.path().join("tracker/Software/Aaa/brio");
    let later = dir.path().join("tracker/Software/Zzz/brio");
    std::fs::create_dir_all(early.join("issues")).unwrap();
    std::fs::create_dir_all(later.join("issues")).unwrap();
    let early_board = early.join("issues.org");
    let later_board = later.join("issues.org");
    let stamped = format!("#+VISSUE: 1\n{board_text}");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&early_board, &stamped).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(early.join("issues/brio-3333.org"), &file_text).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&later_board, &stamped).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(later.join("issues/brio-3333.org"), &file_text).unwrap();
    let opened = std::fs::File::open(&early_board).unwrap();
    ljos_cli::change_mode_of(&opened, 0o000).unwrap();
    let _back = PutModeBack {
        file: &opened,
        mode: 0o644,
    };
    assert!(
        subject_read_fails(&early_board),
        "mode 000 on the earlier nested project file was still readable"
    );
    let (ok, said) = run(
        dir.path(),
        &["release", "brio-3333", "--assignee", "saddle@oldtag"],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "an earlier unreadable nest did not name this seat: {said}"
    );
    assert!(
        said.contains("Permission denied"),
        "an earlier unreadable nest was skipped for the readable copy: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("claimdag release"),
        "a later readable nest still released the graph claim: {calls}"
    );
    drop(_back);
    assert_eq!(std::fs::read_to_string(&early_board).unwrap(), stamped);
    assert_eq!(std::fs::read_to_string(&later_board).unwrap(), stamped);
    assert_eq!(
        std::fs::read_to_string(later.join("issues/brio-3333.org")).unwrap(),
        file_text
    );
}

/// The project file is a socket. Opening it waits for a peer. Release and
/// finish return the stays line without calling the claim graph.
#[test]
fn release_refuses_a_socket_project_file_without_waiting() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant(&logging_graph(&log));
    std::fs::remove_file(&board).unwrap();
    let _listener = std::os::unix::net::UnixListener::bind(&board).unwrap();
    assert!(
        std::fs::metadata(&board).unwrap().file_type().is_socket(),
        "the project path was not a socket"
    );
    let limit = std::time::Duration::from_secs(5);
    let (ok, said) = run_within(
        dir.path(),
        &["release", "proj-edge", "--assignee", "saddle@oldtag"],
        limit,
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a socket project file did not name this seat: {said}"
    );
    assert!(
        said.contains("not a regular file"),
        "a socket project file hid the read error: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("claimdag"),
        "a socket project file called the claim graph: {calls}"
    );
    let (ok, said) = run_within(
        dir.path(),
        &["finish", "proj-edge", "--assignee", "saddle@oldtag"],
        limit,
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "finish of a socket project file did not name this seat: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "finish of a socket project file ended the sitting: {said}"
    );
    assert!(
        std::fs::metadata(&board).unwrap().file_type().is_socket(),
        "the socket was replaced"
    );
    assert_eq!(
        std::fs::read_to_string(issues.join("proj-edge.org")).unwrap(),
        FILE
    );
}

/// A project file that parses still reaches the claim graph. The early
/// refusal is for a read or a parse that fails, not for every board.
#[test]
fn release_still_calls_the_graph_when_the_board_parses() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, _) = plant(&logging_graph(&log));
    let (ok, said) = run(
        dir.path(),
        &["release", "proj-edge", "--assignee", "saddle@oldtag"],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("no longer claimed by saddle@oldtag"),
        "a readable project file was refused: {said}"
    );
    assert!(
        said.contains("back to TODO"),
        "a readable project file was not handed back: {said}"
    );
    assert!(
        !said.contains("stays claimed"),
        "a readable project file stayed claimed: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        calls.contains("claimdag release"),
        "a readable project file never called the claim graph: {calls}"
    );
    let board_text = std::fs::read_to_string(&board).unwrap();
    assert!(
        board_text.contains("* TODO") && !board_text.contains(":CLAIMED_BY:"),
        "a readable project file stayed claimed:\n{board_text}"
    );
}

/// The board is a ledger and one heading has no `:ID:`. `IssueDoc::parse`
/// rejects that file. `ledger::load` still reads the issue file. Release
/// calls the claim graph and does not stay on the parse error.
#[test]
fn release_calls_the_graph_when_a_ledger_board_does_not_parse() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant(&logging_graph(&log));
    let broken = BOARD.replace(":ID:         proj-edge\n", "");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&board, broken).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(issues.join(".ledger"), "1\n").unwrap();
    let (ok, said) = run(
        dir.path(),
        &["release", "proj-edge", "--assignee", "saddle@oldtag"],
    );
    assert!(ok, "{said}");
    assert!(
        !said.contains("stays claimed"),
        "a ledger board parse error refused the release: {said}"
    );
    assert!(
        !said.contains(":ID: property missing"),
        "a ledger board was parsed as the project file: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        calls.contains("claimdag release"),
        "a ledger board parse error left the graph claim: {calls}"
    );
}

/// A nested project file can be read. Release hands both copies back to
/// TODO and calls the claim graph. The parse check on that file is not a
/// refusal.
#[test]
fn release_hands_back_a_readable_nested_board() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant(&logging_graph(&log));
    let board_text = std::fs::read_to_string(&board)
        .unwrap()
        .replace("proj-edge", "brio-3333");
    let file_text = std::fs::read_to_string(issues.join("proj-edge.org"))
        .unwrap()
        .replace("proj-edge", "brio-3333");
    std::fs::remove_dir_all(board.parent().unwrap()).unwrap();
    let nest = dir.path().join("tracker/Software/Infra/brio");
    std::fs::create_dir_all(nest.join("issues")).unwrap();
    let board = nest.join("issues.org");
    let stamped = format!("#+VISSUE: 1\n{board_text}");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&board, &stamped).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(nest.join("issues/brio-3333.org"), &file_text).unwrap();
    let (ok, said) = run(
        dir.path(),
        &["release", "brio-3333", "--assignee", "saddle@oldtag"],
    );
    assert!(ok, "{said}");
    assert!(
        !said.contains("stays claimed"),
        "a readable nested project file was refused: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        calls.contains("claimdag release"),
        "a readable nested project file left the graph claim: {calls}"
    );
    let board_now = std::fs::read_to_string(&board).unwrap();
    let copy_now = std::fs::read_to_string(nest.join("issues/brio-3333.org")).unwrap();
    assert!(
        board_now.contains("* TODO") && !board_now.contains(":CLAIMED_BY:"),
        "the nested board stayed claimed:\n{board_now}"
    );
    assert!(
        copy_now.contains("* TODO") && !copy_now.contains(":CLAIMED_BY:"),
        "the nested issue file stayed claimed:\n{copy_now}"
    );
}

/// The nested directory's case differs from the bare id, and the file
/// cannot be read. A readable copy of that shape is handed back. `ljos
/// release` names this seat and does not call the claim graph. Finish
/// does not say the sitting ended. Both copies stay as planted.
#[test]
fn release_keeps_the_graph_when_the_nested_directory_case_differs() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant(&logging_graph(&log));
    let board_text = std::fs::read_to_string(&board)
        .unwrap()
        .replace("proj-edge", "brio-3333");
    let file_text = std::fs::read_to_string(issues.join("proj-edge.org"))
        .unwrap()
        .replace("proj-edge", "brio-3333");
    std::fs::remove_dir_all(board.parent().unwrap()).unwrap();
    let nest = dir.path().join("tracker/Software/Infra/Brio");
    std::fs::create_dir_all(nest.join("issues")).unwrap();
    let board = nest.join("issues.org");
    let stamped = format!("#+VISSUE: 1\n{board_text}");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&board, &stamped).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(nest.join("issues/brio-3333.org"), &file_text).unwrap();
    let opened = std::fs::File::open(&board).unwrap();
    ljos_cli::change_mode_of(&opened, 0o000).unwrap();
    let _back = PutModeBack {
        file: &opened,
        mode: 0o644,
    };
    assert!(
        subject_read_fails(&board),
        "mode 000 on the case-different nested project file was still readable"
    );
    let (ok, said) = run(
        dir.path(),
        &["release", "brio-3333", "--assignee", "saddle@oldtag"],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a case-different nested project file did not name this seat: {said}"
    );
    assert!(
        said.contains("Permission denied"),
        "a case-different nested project file hid the read error: {said}"
    );
    assert!(
        !said.contains("not found"),
        "a case-different nested project file was reported missing: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("claimdag release"),
        "a case-different nested project file still released the graph claim: {calls}"
    );
    assert!(
        !calls.contains("claimdag claim"),
        "a case-different nested project file minted a graph claim: {calls}"
    );
    let (ok, said) = run(
        dir.path(),
        &["finish", "brio-3333", "--assignee", "saddle@oldtag"],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "finish of a case-different nested project file did not name this seat: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "finish of a case-different nested project file ended the sitting: {said}"
    );
    assert!(
        !said.contains("not found"),
        "finish of a case-different nested project file reported it missing: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("claimdag"),
        "finish of a case-different nested project file called the claim graph: {calls}"
    );
    drop(_back);
    assert_eq!(std::fs::read_to_string(&board).unwrap(), stamped);
    assert_eq!(
        std::fs::read_to_string(nest.join("issues/brio-3333.org")).unwrap(),
        file_text
    );
}

/// A second project can be read. The nested directory's case differs, and
/// that file cannot be read. The lookup used to call the id missing and
/// skip the stays line. Release names this seat and leaves the graph.
#[test]
fn release_names_the_holder_when_another_project_can_be_read() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant(&logging_graph(&log));
    let board_text = std::fs::read_to_string(&board)
        .unwrap()
        .replace("proj-edge", "brio-3333");
    let file_text = std::fs::read_to_string(issues.join("proj-edge.org"))
        .unwrap()
        .replace("proj-edge", "brio-3333");
    let other = dir.path().join("tracker/Software/other");
    std::fs::create_dir_all(other.join("issues")).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(other.join("issues.org"), BOARD).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(other.join("issues/proj-edge.org"), FILE).unwrap();
    std::fs::remove_dir_all(board.parent().unwrap()).unwrap();
    let nest = dir.path().join("tracker/Software/Infra/Brio");
    std::fs::create_dir_all(nest.join("issues")).unwrap();
    let board = nest.join("issues.org");
    let stamped = format!("#+VISSUE: 1\n{board_text}");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&board, &stamped).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(nest.join("issues/brio-3333.org"), &file_text).unwrap();
    let opened = std::fs::File::open(&board).unwrap();
    ljos_cli::change_mode_of(&opened, 0o000).unwrap();
    let _back = PutModeBack {
        file: &opened,
        mode: 0o644,
    };
    let (ok, said) = run(
        dir.path(),
        &["release", "brio-3333", "--assignee", "saddle@oldtag"],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "another readable project hid this seat: {said}"
    );
    assert!(
        !said.contains("not found"),
        "another readable project reported the nested file missing: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("claimdag release"),
        "another readable project still released the graph claim: {calls}"
    );
    drop(_back);
    assert_eq!(std::fs::read_to_string(&board).unwrap(), stamped);
    assert_eq!(
        std::fs::read_to_string(other.join("issues.org")).unwrap(),
        BOARD
    );
}

/// The id names a nested project, the directory case differs, and the
/// file cannot be read. `list_projects` drops that file because the open
/// fails, so the case fold never sees it. Release names this seat and
/// leaves the graph. Both copies stay as planted.
#[test]
fn release_keeps_the_graph_when_the_slash_project_case_differs() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant(&logging_graph(&log));
    let board_text = std::fs::read_to_string(&board)
        .unwrap()
        .replace("proj-edge", "Infra/brio-3333");
    let file_text = std::fs::read_to_string(issues.join("proj-edge.org"))
        .unwrap()
        .replace("proj-edge", "Infra/brio-3333");
    std::fs::remove_dir_all(board.parent().unwrap()).unwrap();
    let nest = dir.path().join("tracker/Software/Infra/Brio");
    std::fs::create_dir_all(nest.join("issues")).unwrap();
    let board = nest.join("issues.org");
    let stamped = format!("#+VISSUE: 1\n{board_text}");
    let copy = nest.join("issues/Infra%2Fbrio-3333.org");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&board, &stamped).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&copy, &file_text).unwrap();
    let opened = std::fs::File::open(&board).unwrap();
    ljos_cli::change_mode_of(&opened, 0o000).unwrap();
    let _back = PutModeBack {
        file: &opened,
        mode: 0o644,
    };
    assert!(
        subject_read_fails(&board),
        "mode 000 on the slash project file was still readable"
    );
    let (ok, said) = run(
        dir.path(),
        &["release", "Infra/brio-3333", "--assignee", "saddle@oldtag"],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a case-different slash project did not name this seat: {said}"
    );
    assert!(
        said.contains("Permission denied"),
        "a case-different slash project hid the read error: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("claimdag release"),
        "a case-different slash project still released the graph claim: {calls}"
    );
    let (ok, said) = run(
        dir.path(),
        &["finish", "Infra/brio-3333", "--assignee", "saddle@oldtag"],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "finish of a case-different slash project did not name this seat: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "finish of a case-different slash project ended the sitting: {said}"
    );
    drop(_back);
    assert_eq!(std::fs::read_to_string(&board).unwrap(), stamped);
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), file_text);
}

/// A nested directory whose case differs is still the project file when
/// the file can be read. Release hands both copies back and calls the graph.
#[test]
fn release_hands_back_when_the_nested_directory_case_differs() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant(&logging_graph(&log));
    let board_text = std::fs::read_to_string(&board)
        .unwrap()
        .replace("proj-edge", "brio-3333");
    let file_text = std::fs::read_to_string(issues.join("proj-edge.org"))
        .unwrap()
        .replace("proj-edge", "brio-3333");
    std::fs::remove_dir_all(board.parent().unwrap()).unwrap();
    let nest = dir.path().join("tracker/Software/Infra/Brio");
    std::fs::create_dir_all(nest.join("issues")).unwrap();
    let board = nest.join("issues.org");
    let stamped = format!("#+VISSUE: 1\n{board_text}");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&board, &stamped).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(nest.join("issues/brio-3333.org"), &file_text).unwrap();
    let (ok, said) = run(
        dir.path(),
        &["release", "brio-3333", "--assignee", "saddle@oldtag"],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("no longer claimed by saddle@oldtag"),
        "a readable case-different nest was refused: {said}"
    );
    assert!(
        said.contains("back to TODO"),
        "a readable case-different nest was not handed back: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        calls.contains("claimdag release"),
        "a readable case-different nest left the graph claim: {calls}"
    );
    let board_now = std::fs::read_to_string(&board).unwrap();
    let copy_now = std::fs::read_to_string(nest.join("issues/brio-3333.org")).unwrap();
    assert!(
        board_now.contains("* TODO") && !board_now.contains(":CLAIMED_BY:"),
        "the case-different nested board stayed claimed:\n{board_now}"
    );
    assert!(
        copy_now.contains("* TODO") && !copy_now.contains(":CLAIMED_BY:"),
        "the case-different nested issue file stayed claimed:\n{copy_now}"
    );
}

/// The nested project file is a fifo. Opening it waits for a writer.
/// `list_projects` opens every nested `issues.org` to read the stamp, so
/// release and finish used to wait before the stays line. Both return
/// that line, and the claim graph stays uncalled.
#[test]
fn release_refuses_a_nested_fifo_project_file_without_waiting() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant(&logging_graph(&log));
    let file_text = std::fs::read_to_string(issues.join("proj-edge.org"))
        .unwrap()
        .replace("proj-edge", "brio-3333");
    std::fs::remove_dir_all(board.parent().unwrap()).unwrap();
    let nest = dir.path().join("tracker/Software/Infra/brio");
    std::fs::create_dir_all(nest.join("issues")).unwrap();
    let board = nest.join("issues.org");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(nest.join("issues/brio-3333.org"), &file_text).unwrap();
    let c_path = std::ffi::CString::new(board.to_string_lossy().as_bytes()).unwrap();
    // SAFETY: `c_path` is a NUL-terminated path that lives until mkfifo returns.
    let rc = unsafe { libc::mkfifo(c_path.as_ptr(), 0o644) };
    assert_eq!(rc, 0, "mkfifo: {}", std::io::Error::last_os_error());
    let limit = std::time::Duration::from_secs(5);
    let (ok, said) = run_within(
        dir.path(),
        &["release", "brio-3333", "--assignee", "saddle@oldtag"],
        limit,
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a nested fifo project file did not name this seat: {said}"
    );
    assert!(
        said.contains("not a regular file"),
        "a nested fifo project file hid the read error: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("claimdag"),
        "a nested fifo project file called the claim graph: {calls}"
    );
    let (ok, said) = run_within(
        dir.path(),
        &["finish", "brio-3333", "--assignee", "saddle@oldtag"],
        limit,
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "finish of a nested fifo project file did not name this seat: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "finish of a nested fifo project file ended the sitting: {said}"
    );
    assert!(
        std::fs::metadata(&board).unwrap().file_type().is_fifo(),
        "the nested fifo was replaced"
    );
    assert_eq!(
        std::fs::read_to_string(nest.join("issues/brio-3333.org")).unwrap(),
        file_text
    );
}

/// A nested fifo sits beside a readable project. Listing projects opens
/// every nested `issues.org`, so release of the readable project used to
/// wait. It hands that project back within the bound.
#[test]
fn release_returns_while_a_nested_fifo_sits_beside_the_project() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, _) = plant(&logging_graph(&log));
    let fifo_dir = dir.path().join("tracker/Software/Infra/brio");
    std::fs::create_dir_all(&fifo_dir).unwrap();
    let fifo = fifo_dir.join("issues.org");
    let c_path = std::ffi::CString::new(fifo.to_string_lossy().as_bytes()).unwrap();
    // SAFETY: `c_path` is a NUL-terminated path that lives until mkfifo returns.
    let rc = unsafe { libc::mkfifo(c_path.as_ptr(), 0o644) };
    assert_eq!(rc, 0, "mkfifo: {}", std::io::Error::last_os_error());
    let limit = std::time::Duration::from_secs(5);
    let (ok, said) = run_within(
        dir.path(),
        &["release", "proj-edge", "--assignee", "saddle@oldtag"],
        limit,
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("no longer claimed by saddle@oldtag"),
        "a nested fifo beside the project refused the release: {said}"
    );
    assert!(
        said.contains("back to TODO"),
        "a nested fifo beside the project blocked the hand-back: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        calls.contains("claimdag release"),
        "a nested fifo beside the project left the graph claim: {calls}"
    );
    let board_text = std::fs::read_to_string(&board).unwrap();
    assert!(
        board_text.contains("* TODO") && !board_text.contains(":CLAIMED_BY:"),
        "a nested fifo beside the project left the board claimed:\n{board_text}"
    );
    assert!(
        std::fs::metadata(&fifo).unwrap().file_type().is_fifo(),
        "the nested fifo was replaced"
    );
}

/// The nested project file is a symlink to a character device. Opening it
/// and reading a line waits. Release names this seat without waiting.
#[test]
fn release_refuses_a_nested_device_project_file_without_waiting() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant(&logging_graph(&log));
    let file_text = std::fs::read_to_string(issues.join("proj-edge.org"))
        .unwrap()
        .replace("proj-edge", "brio-3333");
    std::fs::remove_dir_all(board.parent().unwrap()).unwrap();
    let nest = dir.path().join("tracker/Software/Infra/brio");
    std::fs::create_dir_all(nest.join("issues")).unwrap();
    let board = nest.join("issues.org");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(nest.join("issues/brio-3333.org"), &file_text).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "a character device is the project file under test"
    )]
    std::os::unix::fs::symlink("/dev/zero", &board).unwrap();
    let limit = std::time::Duration::from_secs(5);
    let (ok, said) = run_within(
        dir.path(),
        &["release", "brio-3333", "--assignee", "saddle@oldtag"],
        limit,
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a nested device project file did not name this seat: {said}"
    );
    assert!(
        said.contains("not a regular file"),
        "a nested device project file hid the read error: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("claimdag"),
        "a nested device project file called the claim graph: {calls}"
    );
    assert!(
        std::fs::metadata(&board)
            .unwrap()
            .file_type()
            .is_char_device(),
        "the nested device was replaced"
    );
    assert_eq!(
        std::fs::read_to_string(nest.join("issues/brio-3333.org")).unwrap(),
        file_text
    );
}

/// The nested project file is a socket. Opening it waits for a peer.
/// Release and finish name this seat without calling the claim graph.
#[test]
fn release_refuses_a_nested_socket_project_file_without_waiting() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant(&logging_graph(&log));
    let file_text = std::fs::read_to_string(issues.join("proj-edge.org"))
        .unwrap()
        .replace("proj-edge", "brio-3333");
    std::fs::remove_dir_all(board.parent().unwrap()).unwrap();
    let nest = dir.path().join("tracker/Software/Infra/brio");
    std::fs::create_dir_all(nest.join("issues")).unwrap();
    let board = nest.join("issues.org");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(nest.join("issues/brio-3333.org"), &file_text).unwrap();
    let _listener = std::os::unix::net::UnixListener::bind(&board).unwrap();
    assert!(
        std::fs::metadata(&board).unwrap().file_type().is_socket(),
        "the nested project path was not a socket"
    );
    let limit = std::time::Duration::from_secs(5);
    let (ok, said) = run_within(
        dir.path(),
        &["release", "brio-3333", "--assignee", "saddle@oldtag"],
        limit,
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a nested socket project file did not name this seat: {said}"
    );
    assert!(
        said.contains("not a regular file"),
        "a nested socket project file hid the read error: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("claimdag"),
        "a nested socket project file called the claim graph: {calls}"
    );
    let (ok, said) = run_within(
        dir.path(),
        &["finish", "brio-3333", "--assignee", "saddle@oldtag"],
        limit,
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "finish of a nested socket project file did not name this seat: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "finish of a nested socket project file ended the sitting: {said}"
    );
    assert!(
        std::fs::metadata(&board).unwrap().file_type().is_socket(),
        "the nested socket was replaced"
    );
    assert_eq!(
        std::fs::read_to_string(nest.join("issues/brio-3333.org")).unwrap(),
        file_text
    );
}

fn mark_ledger(issues: &Path) {
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(issues.join(".ledger"), "1\n").unwrap();
}

fn write_text(path: &Path, text: &str) {
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(path, text).unwrap();
}

/// The board has no `:ID:` and the issue file is not there. Release and
/// finish say the issue is not there. They do not name a holder and they
/// do not call the claim graph.
#[test]
fn release_leaves_a_missing_ledger_issue_file_unclaimed() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant(&logging_graph(&log));
    let broken = BOARD.replace(":ID:         proj-edge\n", "");
    write_text(&board, &broken);
    std::fs::remove_file(issues.join("proj-edge.org")).unwrap();
    mark_ledger(&issues);
    let (ok, said) = run(
        dir.path(),
        &["release", "proj-edge", "--assignee", "saddle@oldtag"],
    );
    assert!(!ok, "{said}");
    assert!(
        said.contains("not found"),
        "a missing ledger issue file did not say it was missing: {said}"
    );
    assert!(
        !said.contains("stays claimed"),
        "a missing ledger issue file invented a holder: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("claimdag release"),
        "a missing ledger issue file released the graph claim: {calls}"
    );
    let (ok, said) = run(
        dir.path(),
        &["finish", "proj-edge", "--assignee", "saddle@oldtag"],
    );
    assert!(!ok, "{said}");
    assert!(
        said.contains("not found"),
        "finish of a missing ledger issue file did not say it was missing: {said}"
    );
    assert!(
        !said.contains("stays claimed"),
        "finish of a missing ledger issue file invented a holder: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("claimdag"),
        "finish of a missing ledger issue file called the claim graph: {calls}"
    );
}

/// The board has no `:ID:` and the issue file's snapshot has a heading
/// with no `:ID:`. `ledger::load` fails. Release and finish name this seat
/// and leave the graph and both files as they were.
#[test]
fn release_keeps_the_graph_when_a_ledger_issue_file_does_not_parse() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant(&logging_graph(&log));
    let broken = BOARD.replace(":ID:         proj-edge\n", "");
    let stray = FILE.replace(
        "\n#+VISSUE_LEDGER_LOG:\n",
        "\n* TODO stray\n\n#+VISSUE_LEDGER_LOG:\n",
    );
    write_text(&board, &broken);
    write_text(&issues.join("proj-edge.org"), &stray);
    mark_ledger(&issues);
    let (ok, said) = run(
        dir.path(),
        &["release", "proj-edge", "--assignee", "saddle@oldtag"],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "an unparsed ledger issue file released the claim: {said}"
    );
    assert!(
        said.contains(":ID: property missing"),
        "an unparsed ledger issue file hid the parse error: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("claimdag release"),
        "an unparsed ledger issue file still released the graph claim: {calls}"
    );
    assert_eq!(std::fs::read_to_string(&board).unwrap(), broken);
    assert_eq!(
        std::fs::read_to_string(issues.join("proj-edge.org")).unwrap(),
        stray
    );
    let (ok, said) = run(
        dir.path(),
        &["finish", "proj-edge", "--assignee", "saddle@oldtag"],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "finish of an unparsed ledger issue file dropped the holder: {said}"
    );
    assert!(
        said.contains(":ID: property missing"),
        "finish of an unparsed ledger issue file hid the parse error: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "finish of an unparsed ledger issue file ended the sitting: {said}"
    );
    assert!(
        !said.contains("store is not writable"),
        "finish of an unparsed ledger issue file blamed the store: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("claimdag release"),
        "finish of an unparsed ledger issue file released the graph claim: {calls}"
    );
    assert_eq!(std::fs::read_to_string(&board).unwrap(), broken);
    assert_eq!(
        std::fs::read_to_string(issues.join("proj-edge.org")).unwrap(),
        stray
    );
}

/// The board has no `:ID:` and the issue file folds. Finish still calls
/// the claim graph and appends the hand-back. The board text stays.
#[test]
fn finish_hands_back_when_a_ledger_board_does_not_parse() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant(&logging_graph(&log));
    let broken = BOARD.replace(":ID:         proj-edge\n", "");
    write_text(&board, &broken);
    mark_ledger(&issues);
    let (ok, said) = run(
        dir.path(),
        &["finish", "proj-edge", "--assignee", "saddle@oldtag"],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("sitting ended"),
        "a folding ledger issue file did not end the sitting: {said}"
    );
    assert!(
        !said.contains("stays claimed"),
        "a folding ledger issue file was refused: {said}"
    );
    assert!(
        !said.contains(":ID: property missing"),
        "a folding ledger issue file was refused for the board: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        calls.contains("claimdag release"),
        "a folding ledger issue file left the graph claim: {calls}"
    );
    assert_eq!(
        std::fs::read_to_string(&board).unwrap(),
        broken,
        "a ledger board was rewritten"
    );
    let copy = std::fs::read_to_string(issues.join("proj-edge.org")).unwrap();
    assert!(
        copy.starts_with(FILE) && copy.contains("prop-del"),
        "the ledger hand-back did not append:\n{copy}"
    );
}

/// A heading after the ledger log is not part of the snapshot. The board
/// has no `:ID:` and the issue file still folds. Finish hands the claim back.
#[test]
fn finish_hands_back_when_a_ledger_log_line_is_a_heading() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant(&logging_graph(&log));
    let broken = BOARD.replace(":ID:         proj-edge\n", "");
    let filed = format!("{FILE}* TODO stray\n");
    write_text(&board, &broken);
    write_text(&issues.join("proj-edge.org"), &filed);
    mark_ledger(&issues);
    let (ok, said) = run(
        dir.path(),
        &["finish", "proj-edge", "--assignee", "saddle@oldtag"],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("sitting ended"),
        "a ledger log heading did not end the sitting: {said}"
    );
    assert!(
        !said.contains("stays claimed"),
        "a ledger log heading was parsed as the snapshot: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        calls.contains("claimdag release"),
        "a ledger log heading left the graph claim: {calls}"
    );
}

/// The board has no `:ID:` and the issue file is mode `000`. Finish names
/// this seat and the read error. It does not blame the store.
#[test]
fn finish_names_the_holder_when_a_ledger_issue_file_cannot_be_read_and_the_board_does_not_parse() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant(&logging_graph(&log));
    let broken = BOARD.replace(":ID:         proj-edge\n", "");
    write_text(&board, &broken);
    mark_ledger(&issues);
    let file = issues.join("proj-edge.org");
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
    let (ok, said) = run(
        dir.path(),
        &["finish", "proj-edge", "--assignee", "saddle@oldtag"],
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "finish of an unreadable ledger file dropped the holder: {said}"
    );
    assert!(
        said.contains("Permission denied"),
        "finish of an unreadable ledger file hid the read error: {said}"
    );
    assert!(
        !said.contains("store is not writable"),
        "finish of an unreadable ledger file blamed the store: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "finish of an unreadable ledger file ended the sitting: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("claimdag"),
        "finish of an unreadable ledger file called the claim graph: {calls}"
    );
    drop(_back);
    assert_eq!(std::fs::read_to_string(&board).unwrap(), broken);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), FILE);
}

/// The ledger issue file is a fifo. Opening it waits for a writer. Release
/// and finish return the stays line without calling the claim graph.
#[test]
fn release_refuses_a_fifo_ledger_issue_file_without_waiting() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, _board, issues) = plant(&logging_graph(&log));
    let file = issues.join("proj-edge.org");
    std::fs::remove_file(&file).unwrap();
    let c_path = std::ffi::CString::new(file.to_string_lossy().as_bytes()).unwrap();
    // SAFETY: `c_path` is a NUL-terminated path that lives until mkfifo returns.
    let rc = unsafe { libc::mkfifo(c_path.as_ptr(), 0o644) };
    assert_eq!(rc, 0, "mkfifo: {}", std::io::Error::last_os_error());
    mark_ledger(&issues);
    let limit = std::time::Duration::from_secs(5);
    let (ok, said) = run_within(
        dir.path(),
        &["release", "proj-edge", "--assignee", "saddle@oldtag"],
        limit,
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a fifo ledger issue file did not name this seat: {said}"
    );
    assert!(
        said.contains("not a regular file"),
        "a fifo ledger issue file hid the read error: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("claimdag"),
        "a fifo ledger issue file called the claim graph: {calls}"
    );
    let (ok, said) = run_within(
        dir.path(),
        &["finish", "proj-edge", "--assignee", "saddle@oldtag"],
        limit,
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "finish of a fifo ledger issue file did not name this seat: {said}"
    );
    assert!(
        said.contains("not a regular file"),
        "finish of a fifo ledger issue file hid the read error: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "finish of a fifo ledger issue file ended the sitting: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("claimdag"),
        "finish of a fifo ledger issue file called the claim graph: {calls}"
    );
    assert!(
        std::fs::metadata(&file).unwrap().file_type().is_fifo(),
        "the ledger issue path was no longer a fifo"
    );
}

/// The nested directory's case differs from the id, and the project file
/// is a fifo. The case fold and the closed fifo walk are both required.
/// Release and finish name this seat without opening the fifo.
#[test]
fn release_refuses_a_case_different_nested_fifo_without_waiting() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant(&logging_graph(&log));
    let file_text = std::fs::read_to_string(issues.join("proj-edge.org"))
        .unwrap()
        .replace("proj-edge", "brio-3333");
    std::fs::remove_dir_all(board.parent().unwrap()).unwrap();
    let nest = dir.path().join("tracker/Software/Infra/Brio");
    std::fs::create_dir_all(nest.join("issues")).unwrap();
    let board = nest.join("issues.org");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(nest.join("issues/brio-3333.org"), &file_text).unwrap();
    let c_path = std::ffi::CString::new(board.to_string_lossy().as_bytes()).unwrap();
    // SAFETY: `c_path` is a NUL-terminated path that lives until mkfifo returns.
    let rc = unsafe { libc::mkfifo(c_path.as_ptr(), 0o644) };
    assert_eq!(rc, 0, "mkfifo: {}", std::io::Error::last_os_error());
    let limit = std::time::Duration::from_secs(5);
    let (ok, said) = run_within(
        dir.path(),
        &["release", "brio-3333", "--assignee", "saddle@oldtag"],
        limit,
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a case-different nested fifo did not name this seat: {said}"
    );
    assert!(
        said.contains("not a regular file"),
        "a case-different nested fifo hid the read error: {said}"
    );
    assert!(
        !said.contains("not found"),
        "a case-different nested fifo was reported missing: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("claimdag"),
        "a case-different nested fifo called the claim graph: {calls}"
    );
    let (ok, said) = run_within(
        dir.path(),
        &["finish", "brio-3333", "--assignee", "saddle@oldtag"],
        limit,
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "finish of a case-different nested fifo did not name this seat: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "finish of a case-different nested fifo ended the sitting: {said}"
    );
    assert!(
        std::fs::metadata(&board).unwrap().file_type().is_fifo(),
        "the case-different nested fifo was replaced"
    );
    assert_eq!(
        std::fs::read_to_string(nest.join("issues/brio-3333.org")).unwrap(),
        file_text
    );
}

/// Finish of a readable ticket while another project file would wait.
///
/// The checklist load used to open that file, so finish never returned and
/// both copies stayed claimed. Release of the same ticket already hands
/// them back.
fn finish_beside_waiting_file(dir: &Path, board: &Path, issues: &Path, log: &Path) {
    let limit = std::time::Duration::from_secs(5);
    let (ok, said) = run_within(
        dir,
        &["finish", "proj-edge", "--assignee", "saddle@oldtag"],
        limit,
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("sitting ended"),
        "finish waited or refused the readable ticket: {said}"
    );
    assert!(
        !said.contains("stays claimed"),
        "a waiting file beside the project refused the finish: {said}"
    );
    let calls = std::fs::read_to_string(log).unwrap_or_default();
    assert!(
        calls.contains("claimdag release"),
        "a waiting file beside the project left the graph claim: {calls}"
    );
    let board_text = std::fs::read_to_string(board).unwrap();
    let copy = std::fs::read_to_string(issues.join("proj-edge.org")).unwrap();
    assert!(
        board_text.contains("* TODO") && !board_text.contains(":CLAIMED_BY:"),
        "the board stayed claimed:\n{board_text}"
    );
    assert!(
        copy.contains("* TODO") && !copy.contains(":CLAIMED_BY:"),
        "the issue file stayed claimed:\n{copy}"
    );
}

/// A nested fifo sits beside a readable project. Finish of that project
/// used to wait inside the checklist load. It hands both copies back.
#[test]
fn finish_hands_back_while_a_nested_fifo_sits_beside_the_project() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant(&logging_graph(&log));
    let fifo_dir = dir.path().join("tracker/Software/Infra/brio");
    std::fs::create_dir_all(&fifo_dir).unwrap();
    let fifo = fifo_dir.join("issues.org");
    let c_path = std::ffi::CString::new(fifo.to_string_lossy().as_bytes()).unwrap();
    // SAFETY: `c_path` is a NUL-terminated path that lives until mkfifo returns.
    let rc = unsafe { libc::mkfifo(c_path.as_ptr(), 0o644) };
    assert_eq!(rc, 0, "mkfifo: {}", std::io::Error::last_os_error());
    finish_beside_waiting_file(dir.path(), &board, &issues, &log);
    assert!(
        std::fs::metadata(&fifo).unwrap().file_type().is_fifo(),
        "the nested fifo was replaced"
    );
}

/// A nested symlink to a character device sits beside a readable project.
/// Reading it never ends. Finish hands both copies back without opening it.
#[test]
fn finish_hands_back_while_a_nested_device_sits_beside_the_project() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant(&logging_graph(&log));
    let dev_dir = dir.path().join("tracker/Software/Infra/brio");
    std::fs::create_dir_all(&dev_dir).unwrap();
    let dev = dev_dir.join("issues.org");
    #[expect(
        clippy::disallowed_methods,
        reason = "a character device is the project file under test"
    )]
    std::os::unix::fs::symlink("/dev/zero", &dev).unwrap();
    finish_beside_waiting_file(dir.path(), &board, &issues, &log);
    assert!(
        std::fs::metadata(&dev)
            .unwrap()
            .file_type()
            .is_char_device(),
        "the nested device was replaced"
    );
}

/// A fifo is another top-level project file. The checklist load stats it
/// and leaves it closed. Finish hands both copies back, and the fifo stays.
#[test]
fn finish_hands_back_while_a_top_level_fifo_sits_beside_the_project() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant(&logging_graph(&log));
    let other = dir.path().join("tracker/Software/other");
    std::fs::create_dir_all(&other).unwrap();
    let fifo = other.join("issues.org");
    let c_path = std::ffi::CString::new(fifo.to_string_lossy().as_bytes()).unwrap();
    // SAFETY: `c_path` is a NUL-terminated path that lives until mkfifo returns.
    let rc = unsafe { libc::mkfifo(c_path.as_ptr(), 0o644) };
    assert_eq!(rc, 0, "mkfifo: {}", std::io::Error::last_os_error());
    finish_beside_waiting_file(dir.path(), &board, &issues, &log);
    assert!(
        std::fs::metadata(&fifo).unwrap().file_type().is_fifo(),
        "the top-level fifo was replaced"
    );
}

/// A ledger beside the project has an issue file that is a fifo.
/// `ledger::load` opens every issue file, so finish used to wait.
/// The readable ticket is handed back and the fifo stays closed.
#[test]
fn finish_hands_back_while_a_ledger_issue_fifo_sits_beside_the_project() {
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("claimdag.log");
    let (dir, board, issues) = plant(&logging_graph(&log));
    let other_issues = dir.path().join("tracker/Software/other/issues");
    std::fs::create_dir_all(&other_issues).unwrap();
    write_text(
        &other_issues.parent().unwrap().join("issues.org"),
        concat!(
            "#+TITLE: other\n",
            "#+TODO: TODO | DONE\n\n",
            "* TODO other\n",
            ":PROPERTIES:\n",
            ":ID:         other-1\n",
            ":END:\n",
        ),
    );
    mark_ledger(&other_issues);
    let fifo = other_issues.join("other-1.org");
    let c_path = std::ffi::CString::new(fifo.to_string_lossy().as_bytes()).unwrap();
    // SAFETY: `c_path` is a NUL-terminated path that lives until mkfifo returns.
    let rc = unsafe { libc::mkfifo(c_path.as_ptr(), 0o644) };
    assert_eq!(rc, 0, "mkfifo: {}", std::io::Error::last_os_error());
    finish_beside_waiting_file(dir.path(), &board, &issues, &log);
    assert!(
        std::fs::metadata(&fifo).unwrap().file_type().is_fifo(),
        "the ledger issue fifo was replaced"
    );
}
