//! The per-issue file is written before the board.
//!
//! A directory that cannot take the replacement leaves the board claimed.
//! Finish names the holder and does not say the sitting ended.

ljos_test_boot::harness!();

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

fn script(dir: &Path, name: &str, body: &str) {
    let path = dir.join(name);
    ljos_cli::install_executable(&path, body).unwrap();
}

const GRAPH: &str = "#!/bin/sh\ncase \"$1\" in\n  get) echo 'gen=2 state=claimed' ;;\n  \
         release) echo gen=3 ;;\n  *) exit 0 ;;\nesac\n";

const BOARD: &str = "#+TITLE: proj issues\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* STARTED [#C] edge\n:PROPERTIES:\n:ID:         proj-edge\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@oldtag\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n";

const COPY: &str = "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 12\n\
* STARTED [#C] edge\n:PROPERTIES:\n:ID:         proj-edge\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: saddle@oldtag\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n\n\
#+VISSUE_LEDGER_LOG:\n";

#[test]
fn finish_leaves_the_board_claimed_when_the_issue_file_cannot_be_written() {
    let dir = tempfile::tempdir().unwrap();
    script(dir.path(), "claimdag", GRAPH);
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
    ljos_cli::change_mode(&issues, 0o555).unwrap();
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    let out = ljos_cmd()
        .args(["finish", "proj-edge", "--assignee", "saddle@oldtag"])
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
    ljos_cli::change_mode(&issues, 0o755).unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a file that could not be written did not name the holder: {said}"
    );
    assert!(
        said.contains("Permission denied"),
        "a file that could not be written hid the error: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "a file that could not be written still ended the sitting: {said}"
    );
    let board_text = std::fs::read_to_string(&board).unwrap();
    let copy = std::fs::read_to_string(issues.join("proj-edge.org")).unwrap();
    assert_eq!(
        board_text, BOARD,
        "the board was handed back when the issue file could not be written"
    );
    assert_eq!(copy, COPY, "the issue file changed");
}

/// Puts a directory back to mode `0o755` when the test drops it, including
/// when an assertion fails.
struct OpenAgain(std::path::PathBuf);

impl Drop for OpenAgain {
    fn drop(&mut self) {
        let _ = ljos_cli::change_mode(&self.0, 0o755);
    }
}

/// The per-issue file is written, then the board write fails. Finish puts
/// the file back and leaves the board claimed.
#[test]
fn finish_restores_the_issue_file_when_the_board_cannot_be_written() {
    let dir = tempfile::tempdir().unwrap();
    script(dir.path(), "claimdag", GRAPH);
    script(dir.path(), "vissue", "#!/bin/sh\nexit 0\n");
    let tracker = dir.path().join("tracker");
    let board = tracker.join("Software/proj/issues.org");
    let proj = board.parent().unwrap().to_path_buf();
    let issues = proj.join("issues");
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
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(proj.join("issues.org.lock"), b"").unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(proj.join("issues.org.turn.lock"), b"").unwrap();
    let home = dir.path().join("home");
    let runtime = dir.path().join("run");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&runtime).unwrap();
    let _open = OpenAgain(proj.clone());
    ljos_cli::change_mode(&proj, 0o555).unwrap();
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    let out = ljos_cmd()
        .args(["finish", "proj-edge", "--assignee", "saddle@oldtag"])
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
    ljos_cli::change_mode(&proj, 0o755).unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a board that could not be written did not name the holder: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "a board that could not be written still ended the sitting: {said}"
    );
    let board_text = std::fs::read_to_string(&board).unwrap();
    let copy = std::fs::read_to_string(issues.join("proj-edge.org")).unwrap();
    assert_eq!(
        board_text, BOARD,
        "the board changed when its write failed:\n{board_text}"
    );
    assert_eq!(copy, COPY, "the per-issue file was not put back:\n{copy}");
}

/// The claim graph releases, then the issue-file write fails. Both copies
/// stay claimed, and the graph claim is put back.
#[test]
fn finish_restores_the_graph_when_the_drawer_write_fails() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("claimdag.log");
    let graph = format!(
        "#!/bin/sh\necho \"claimdag $*\" >> '{}'\ncase \"$1\" in\n  \
         get) echo 'gen=2 state=claimed' ;;\n  release) echo gen=3; exit 0 ;;\n  \
         claim) exit 0 ;;\n  *) exit 0 ;;\nesac\n",
        log.display()
    );
    script(dir.path(), "claimdag", &graph);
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
    ljos_cli::change_mode(&issues, 0o555).unwrap();
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    let out = ljos_cmd()
        .args(["finish", "proj-edge", "--assignee", "saddle@oldtag"])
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
    ljos_cli::change_mode(&issues, 0o755).unwrap();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a drawer write that failed did not name this seat: {said}"
    );
    assert!(
        said.contains("Permission denied"),
        "a drawer write that failed hid the error: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "a drawer write that failed still ended the sitting: {said}"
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
        COPY
    );
}

const HOLD: &str = "saddle@oldtag:proj-edge\n\
saddle\n\
999999\n\
gone-seat\n\
2026-01-01T00:00:00Z\n\
proj-edge\n\
-\n";

fn plant_records(runtime: &Path) {
    let root = runtime.join("ljos");
    std::fs::create_dir_all(root.join("claim-pending")).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(root.join("hold-deadbeefdeadbeefdeadbeefdeadbeef"), HOLD).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(root.join("playbook-proj-edge"), "company-panel\n").unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        root.join("claim-pending/proj-edge"),
        "saddle@oldtag\nkept\n",
    )
    .unwrap();
}

fn release_with_records(dir: &tempfile::TempDir, lock_issues: bool) -> (bool, String, PathBuf) {
    release_with_claim(dir, lock_issues, true)
}

fn release_with_claim(
    dir: &tempfile::TempDir,
    lock_issues: bool,
    claim_ok: bool,
) -> (bool, String, PathBuf) {
    let log = dir.path().join("claimdag.log");
    let claim = if claim_ok {
        "exit 0"
    } else {
        "echo denied >&2; exit 1"
    };
    let graph = format!(
        "#!/bin/sh\necho \"claimdag $*\" >> '{}'\ncase \"$1\" in\n  \
         get) echo 'gen=2 state=claimed' ;;\n  release) echo gen=3; exit 0 ;;\n  \
         claim) {claim} ;;\n  *) exit 0 ;;\nesac\n",
        log.display(),
        claim = claim,
    );
    script(dir.path(), "claimdag", &graph);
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
    plant_records(&runtime);
    if lock_issues {
        ljos_cli::change_mode(&issues, 0o555).unwrap();
    }
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    let out = ljos_cmd()
        .args(["release", "proj-edge", "--assignee", "saddle@oldtag"])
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
    if lock_issues {
        ljos_cli::change_mode(&issues, 0o755).unwrap();
    }
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.success(), said, log)
}

/// The drawer write fails and the graph claim is put back. The hold, the
/// playbook, and the pending receipt stay, and the answer does not say the
/// hold was released.
#[test]
fn release_keeps_the_hold_when_the_drawer_write_fails() {
    let dir = tempfile::tempdir().unwrap();
    let issues = dir.path().join("tracker/Software/proj/issues");
    let _open = OpenAgain(issues.clone());
    let (ok, said, log) = release_with_records(&dir, true);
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
        !said.contains("caller's own hold"),
        "a restored claim still said the hold was released: {said}"
    );
    assert!(
        !said.contains("another conversation"),
        "a restored claim still said another hold was released: {said}"
    );
    let root = dir.path().join("run/ljos");
    assert_eq!(
        std::fs::read_to_string(root.join("hold-deadbeefdeadbeefdeadbeefdeadbeef")).unwrap(),
        HOLD,
        "the hold was dropped before the drawer write failed"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("playbook-proj-edge")).unwrap(),
        "company-panel\n",
        "the playbook was cleared before the drawer write failed"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("claim-pending/proj-edge")).unwrap(),
        "saddle@oldtag\nkept\n",
        "the pending receipt was removed before the drawer write failed"
    );
    let calls = std::fs::read_to_string(&log).unwrap();
    let released = calls.find("claimdag release").expect(&calls);
    let restored = match calls.find("claimdag claim") {
        Some(at) => at,
        None => panic!("the graph claim was not put back:\n{calls}"),
    };
    assert!(restored > released, "{calls}");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("tracker/Software/proj/issues.org")).unwrap(),
        BOARD
    );
    assert_eq!(
        std::fs::read_to_string(issues.join("proj-edge.org")).unwrap(),
        COPY
    );
}

/// The drawer write fails and the graph claim is not put back. The hold,
/// the playbook, and the pending receipt go, and the answer names that
/// failure.
#[test]
fn release_drops_the_hold_when_the_restore_fails() {
    let dir = tempfile::tempdir().unwrap();
    let issues = dir.path().join("tracker/Software/proj/issues");
    let _open = OpenAgain(issues.clone());
    let (ok, said, log) = release_with_claim(&dir, true, false);
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a drawer write that failed did not name this seat: {said}"
    );
    assert!(
        said.contains("the claim graph was not put back"),
        "a failed restore hid the failure: {said}"
    );
    assert!(
        said.contains("caller's own hold"),
        "a failed restore left the dropped hold unnamed: {said}"
    );
    let root = dir.path().join("run/ljos");
    assert!(
        !root.join("hold-deadbeefdeadbeefdeadbeefdeadbeef").exists(),
        "a failed restore left the hold"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("playbook-proj-edge")).unwrap(),
        "\n",
        "a failed restore left the playbook name"
    );
    assert!(
        !root.join("claim-pending/proj-edge").exists(),
        "a failed restore left the pending receipt"
    );
    let calls = std::fs::read_to_string(&log).unwrap();
    let released = calls.find("claimdag release").expect(&calls);
    let restored = match calls.find("claimdag claim") {
        Some(at) => at,
        None => panic!("the restore was not asked:\n{calls}"),
    };
    assert!(restored > released, "{calls}");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("tracker/Software/proj/issues.org")).unwrap(),
        BOARD
    );
    assert_eq!(
        std::fs::read_to_string(issues.join("proj-edge.org")).unwrap(),
        COPY
    );
}

/// A drawer write that lands still drops the hold, the playbook, and the
/// pending receipt, and still names the gone hold.
#[test]
fn release_drops_the_hold_when_the_drawer_write_lands() {
    let dir = tempfile::tempdir().unwrap();
    let (ok, said, _) = release_with_records(&dir, false);
    assert!(ok, "{said}");
    assert!(
        said.contains("caller's own hold"),
        "a landed hand-back did not name the gone hold: {said}"
    );
    assert!(
        !said.contains("stays claimed"),
        "a landed hand-back said the claim stayed: {said}"
    );
    let root = dir.path().join("run/ljos");
    assert!(
        !root.join("hold-deadbeefdeadbeefdeadbeefdeadbeef").exists(),
        "a landed hand-back left the hold"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("playbook-proj-edge")).unwrap(),
        "\n",
        "a landed hand-back left the playbook name"
    );
    assert!(
        !root.join("claim-pending/proj-edge").exists(),
        "a landed hand-back left the pending receipt"
    );
    let board =
        std::fs::read_to_string(dir.path().join("tracker/Software/proj/issues.org")).unwrap();
    assert!(
        !board.contains("CLAIMED_BY"),
        "a landed hand-back left the board claimed:\n{board}"
    );
}

const UNCLAIMED: &str = "#+TITLE: proj issues\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* TODO [#C] edge\n:PROPERTIES:\n:ID:         proj-edge\n\
:CREATED:    [2026-10-11 Sun]\n:END:\n";

fn missing_graph(log: &Path) -> String {
    let mut graph = String::from("#!/bin/sh\n");
    graph.push_str(&format!("echo \"claimdag $*\" >> '{}'\n", log.display()));
    graph.push_str("case \"$1\" in\n");
    graph.push_str("  get) echo 'not found' >&2; exit 1 ;;\n");
    graph.push_str("  *) exit 0 ;;\nesac\n");
    graph
}

fn release_when_the_node_is_missing(
    dir: &tempfile::TempDir,
    lock_issues: bool,
) -> (bool, String, PathBuf) {
    let log = dir.path().join("claimdag.log");
    script(dir.path(), "claimdag", &missing_graph(&log));
    script(dir.path(), "vissue", "#!/bin/sh\nexit 0\n");
    let tracker = dir.path().join("tracker");
    let board = tracker.join("Software/proj/issues.org");
    let issues = board.parent().unwrap().join("issues");
    std::fs::create_dir_all(&issues).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&board, UNCLAIMED).unwrap();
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
    plant_records(&runtime);
    if lock_issues {
        ljos_cli::change_mode(&issues, 0o555).unwrap();
    }
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    let out = ljos_cmd()
        .args(["release", "proj-edge", "--assignee", "saddle@oldtag"])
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
    if lock_issues {
        ljos_cli::change_mode(&issues, 0o755).unwrap();
    }
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.success(), said, log)
}

/// The graph node is already missing. A failed drawer write leaves the
/// gone hold, the playbook, and the pending receipt, and the answer does
/// not say the hold was released.
#[test]
fn release_keeps_the_hold_when_a_missing_node_cannot_be_written() {
    let dir = tempfile::tempdir().unwrap();
    let issues = dir.path().join("tracker/Software/proj/issues");
    let _open = OpenAgain(issues.clone());
    let (ok, said, log) = release_when_the_node_is_missing(&dir, true);
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a missing node whose drawer write failed did not name this seat: {said}"
    );
    assert!(
        said.contains("Permission denied"),
        "a missing node whose drawer write failed hid the error: {said}"
    );
    assert!(
        !said.contains("caller's own hold"),
        "a failed write still said the hold was released: {said}"
    );
    let root = dir.path().join("run/ljos");
    assert_eq!(
        std::fs::read_to_string(root.join("hold-deadbeefdeadbeefdeadbeefdeadbeef")).unwrap(),
        HOLD,
        "the gone hold was dropped before the drawer write failed"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("playbook-proj-edge")).unwrap(),
        "company-panel\n",
        "the playbook was cleared before the drawer write failed"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("claim-pending/proj-edge")).unwrap(),
        "saddle@oldtag\nkept\n",
        "the pending receipt was removed before the drawer write failed"
    );
    let calls = std::fs::read_to_string(&log).unwrap();
    assert!(
        calls.contains("claimdag get"),
        "the missing node was not asked: {calls}"
    );
    assert!(
        !calls.contains("claimdag release"),
        "a missing node was released:\n{calls}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("tracker/Software/proj/issues.org")).unwrap(),
        UNCLAIMED
    );
    assert_eq!(
        std::fs::read_to_string(issues.join("proj-edge.org")).unwrap(),
        COPY
    );
}

/// The graph node is already missing and the drawer write lands. The gone
/// hold, the playbook, and the pending receipt go, and the answer names
/// the hold.
#[test]
fn release_drops_the_hold_when_a_missing_node_is_handed_back() {
    let dir = tempfile::tempdir().unwrap();
    let (ok, said, log) = release_when_the_node_is_missing(&dir, false);
    assert!(ok, "{said}");
    assert!(
        said.contains("caller's own hold"),
        "a landed hand-back of a missing node did not name the gone hold: {said}"
    );
    assert!(
        !said.contains("stays claimed"),
        "a landed hand-back of a missing node said the claim stayed: {said}"
    );
    let root = dir.path().join("run/ljos");
    assert!(
        !root.join("hold-deadbeefdeadbeefdeadbeefdeadbeef").exists(),
        "a landed hand-back of a missing node left the hold"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("playbook-proj-edge")).unwrap(),
        "\n",
        "a landed hand-back of a missing node left the playbook name"
    );
    assert!(
        !root.join("claim-pending/proj-edge").exists(),
        "a landed hand-back of a missing node left the pending receipt"
    );
    let calls = std::fs::read_to_string(&log).unwrap();
    assert!(
        !calls.contains("claimdag release"),
        "a missing node was released:\n{calls}"
    );
    let stored = std::fs::read_to_string(
        dir.path()
            .join("tracker/Software/proj/issues/proj-edge.org"),
    )
    .unwrap();
    assert!(
        stored.contains("* TODO") && !stored.contains("CLAIMED_BY"),
        "a landed hand-back left the issue file claimed:\n{stored}"
    );
}

const OPEN_BOARD: &str = "#+TITLE: proj issues\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* TODO [#C] edge\n:PROPERTIES:\n:ID:         proj-edge\n\
:CREATED:    [2026-10-11 Sun]\n:END:\n";

fn release_when_the_graph_node_is_missing(lock_issues: bool) -> (bool, String) {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("claimdag.log");
    let graph = format!(
        "#!/bin/sh\necho \"claimdag $*\" >> '{}'\ncase \"$1\" in\n  \
         get) echo 'not found' >&2; exit 1 ;;\n  *) exit 0 ;;\nesac\n",
        log.display()
    );
    script(dir.path(), "claimdag", &graph);
    script(dir.path(), "vissue", "#!/bin/sh\nexit 0\n");
    let tracker = dir.path().join("tracker");
    let board = tracker.join("Software/proj/issues.org");
    let issues = board.parent().unwrap().join("issues");
    std::fs::create_dir_all(&issues).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&board, OPEN_BOARD).unwrap();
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
    plant_records(&runtime);
    if lock_issues {
        ljos_cli::change_mode(&issues, 0o555).unwrap();
    }
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    let out = ljos_cmd()
        .args(["release", "proj-edge", "--assignee", "saddle@oldtag"])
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
    if lock_issues {
        ljos_cli::change_mode(&issues, 0o755).unwrap();
    }
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let root = runtime.join("ljos");
    let hold_path = root.join("hold-deadbeefdeadbeefdeadbeefdeadbeef");
    if lock_issues {
        assert!(
            said.contains("stays claimed by saddle@oldtag"),
            "a missing node with a failed drawer write did not name this seat: {said}"
        );
        assert!(
            !said.contains("caller's own hold"),
            "a failed drawer write said the gone hold was released: {said}"
        );
        assert_eq!(
            std::fs::read_to_string(&hold_path).unwrap(),
            HOLD,
            "a missing graph node dropped the hold before the drawer write failed"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("playbook-proj-edge")).unwrap(),
            "company-panel\n",
            "a missing graph node cleared the playbook before the drawer write failed"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("claim-pending/proj-edge")).unwrap(),
            "saddle@oldtag\nkept\n",
            "a missing graph node removed the pending receipt before the drawer write failed"
        );
    } else {
        assert!(
            said.contains("caller's own hold"),
            "a stored hand-back of a missing node did not name the gone hold: {said}"
        );
        assert!(
            !hold_path.exists(),
            "a stored hand-back of a missing node left the hold"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("playbook-proj-edge")).unwrap(),
            "\n"
        );
        assert!(!root.join("claim-pending/proj-edge").exists());
    }
    (out.status.success(), said)
}

/// The claim graph has no node. A gone hold and the playbook stay when the
/// drawer write fails, and the answer leaves out the released-hold line.
#[test]
fn release_keeps_a_gone_hold_when_the_node_is_missing_and_the_write_fails() {
    let (ok, said) = release_when_the_graph_node_is_missing(true);
    assert!(ok, "{said}");
}

/// The claim graph has no node, and the drawer write is stored. The gone
/// hold, the playbook, and the pending receipt then go.
#[test]
fn release_drops_a_gone_hold_when_the_missing_node_write_is_stored() {
    let (ok, said) = release_when_the_graph_node_is_missing(false);
    assert!(ok, "{said}");
}

/// `claimdag` that logs every call. `break_lock` replaces the issues lock
/// with a directory during `release`, after the preview has opened it.
fn lock_graph(log: &Path, lock: &Path, break_lock: bool) -> String {
    let mut graph = format!("#!/bin/sh\necho \"claimdag $*\" >> '{}'\n", log.display());
    graph.push_str("case \"$1\" in\n");
    graph.push_str("  get) echo 'gen=2 state=claimed' ;;\n");
    if break_lock {
        graph.push_str(&format!(
            "  release) rm -f '{}'; mkdir '{}'; echo gen=3 ;;\n",
            lock.display(),
            lock.display()
        ));
    } else {
        graph.push_str("  release) echo gen=3 ;;\n");
    }
    graph.push_str("  claim) exit 0 ;;\n");
    graph.push_str("  *) exit 0 ;;\n");
    graph.push_str("esac\n");
    graph
}

fn run_with_issues_lock(
    break_lock: bool,
    finish: bool,
) -> (bool, String, PathBuf, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("claimdag.log");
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
    let lock = board.with_extension("org.lock");
    script(dir.path(), "claimdag", &lock_graph(&log, &lock, break_lock));
    script(dir.path(), "vissue", "#!/bin/sh\nexit 0\n");
    let home = dir.path().join("home");
    let runtime = dir.path().join("run");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&runtime).unwrap();
    plant_records(&runtime);
    if !break_lock {
        std::fs::create_dir(&lock).unwrap();
    }
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    let mut args = vec!["release", "proj-edge", "--assignee", "saddle@oldtag"];
    if finish {
        args[0] = "finish";
    }
    let out = ljos_cmd()
        .args(&args)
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
    (out.status.success(), said, log, dir)
}

fn assert_lock_keeps_records(dir: &Path, said: &str, keep_pending: bool) {
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a lock that cannot be opened did not name this seat: {said}"
    );
    assert!(
        said.contains("Is a directory"),
        "a directory lock hid the error: {said}"
    );
    assert!(
        !said.contains("could not drop"),
        "a lock failure stayed off the stays line: {said}"
    );
    let root = dir.join("run/ljos");
    assert_eq!(
        std::fs::read_to_string(root.join("hold-deadbeefdeadbeefdeadbeefdeadbeef")).unwrap(),
        HOLD,
        "the hold was dropped when the issues lock could not be opened"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("playbook-proj-edge")).unwrap(),
        "company-panel\n",
        "the playbook was cleared when the issues lock could not be opened"
    );
    let pending = root.join("claim-pending/proj-edge");
    if keep_pending {
        assert_eq!(
            std::fs::read_to_string(&pending).unwrap(),
            "saddle@oldtag\nkept\n",
            "the pending receipt was removed when the issues lock could not be opened"
        );
    }
    let board = dir.join("tracker/Software/proj/issues.org");
    assert_eq!(std::fs::read_to_string(&board).unwrap(), BOARD);
    assert_eq!(
        std::fs::read_to_string(board.parent().unwrap().join("issues/proj-edge.org")).unwrap(),
        COPY
    );
}

/// The issues lock is a directory before release asks the drawer. The graph
/// stays, and the hold, the playbook, and the pending receipt stay.
#[test]
fn release_keeps_the_graph_when_the_issues_lock_is_not_a_file() {
    let (ok, said, log, dir) = run_with_issues_lock(false, false);
    assert!(ok, "{said}");
    assert_lock_keeps_records(dir.path(), &said, true);
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("claimdag release"),
        "a directory lock still released the graph claim:\n{calls}"
    );
    assert!(
        !calls.contains("claimdag claim"),
        "a directory lock minted a graph claim:\n{calls}"
    );
}

/// The preview opens the lock, then release replaces that lock with a
/// directory. The graph claim is put back, and the local records stay.
#[test]
fn release_restores_the_graph_when_the_lock_breaks_after_release() {
    let (ok, said, log, dir) = run_with_issues_lock(true, false);
    assert!(ok, "{said}");
    assert_lock_keeps_records(dir.path(), &said, true);
    assert!(
        !said.contains("caller's own hold"),
        "a restored claim still said the hold was released: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap();
    let released = calls.find("claimdag release").expect(&calls);
    let restored = match calls.find("claimdag claim") {
        Some(at) => at,
        None => panic!("the graph claim was not put back:\n{calls}"),
    };
    assert!(restored > released, "{calls}");
}

/// Finish shares that restore. The sitting stays open.
#[test]
fn finish_does_not_end_when_the_lock_breaks_after_release() {
    let (ok, said, log, dir) = run_with_issues_lock(true, true);
    assert!(ok, "{said}");
    // Finish retries a receipt the tracker already shows, before the
    // hand-back. The retry stands apart from this lock failure.
    assert_lock_keeps_records(dir.path(), &said, false);
    assert!(
        !said.contains("sitting ended"),
        "a lock that broke after the release still ended the sitting: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap();
    let released = calls.find("claimdag release").expect(&calls);
    let restored = match calls.find("claimdag claim") {
        Some(at) => at,
        None => panic!("finish did not put the graph claim back:\n{calls}"),
    };
    assert!(restored > released, "{calls}");
}

/// The preview parses the project file. Release then appends a heading
/// with no `:ID:`. The lock's parse fails, the stays line names this seat,
/// and the graph claim is put back.
#[test]
fn release_restores_the_graph_when_the_board_parse_breaks_after_release() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("claimdag.log");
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
    let graph = format!(
        "#!/bin/sh\necho \"claimdag $*\" >> '{log}'\ncase \"$1\" in\n  \
         get) echo 'gen=2 state=claimed' ;;\n  \
         release) cat >> '{board}' << 'END'\n\n* TODO stray\nEND\necho gen=3 ;;\n  \
         claim) exit 0 ;;\n  *) exit 0 ;;\nesac\n",
        log = log.display(),
        board = board.display(),
    );
    script(dir.path(), "claimdag", &graph);
    script(dir.path(), "vissue", "#!/bin/sh\nexit 0\n");
    let home = dir.path().join("home");
    let runtime = dir.path().join("run");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&runtime).unwrap();
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    let out = ljos_cmd()
        .args(["release", "proj-edge", "--assignee", "saddle@oldtag"])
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
        said.contains("stays claimed by saddle@oldtag"),
        "a parse that broke after release did not name this seat: {said}"
    );
    assert!(
        said.contains(":ID: property missing"),
        "a parse that broke after release hid the parse error: {said}"
    );
    assert!(
        !said.contains("could not drop"),
        "a parse that broke after release stayed off the stays line: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "a parse that broke after release ended the sitting: {said}"
    );
    let calls = std::fs::read_to_string(&log).unwrap();
    let released = calls.find("claimdag release").expect(&calls);
    let restored = match calls.find("claimdag claim") {
        Some(at) => at,
        None => panic!("the graph claim was not put back:\n{calls}"),
    };
    assert!(restored > released, "{calls}");
    let board_text = std::fs::read_to_string(&board).unwrap();
    assert!(
        board_text.contains("* TODO stray"),
        "the broken heading was rewritten away:\n{board_text}"
    );
    assert_eq!(
        std::fs::read_to_string(issues.join("proj-edge.org")).unwrap(),
        COPY
    );
}

/// claimdag 0.10.0 keeps one assignee in `state`. `release` clears it and
/// exits 0 even when `--actor` is not that assignee. `get` reports whoever
/// is left. `break_lock` replaces the issues lock during `release`.
fn permissive_release(
    log: &Path,
    lock: &Path,
    state: &Path,
    break_lock: bool,
    status: &str,
) -> String {
    let mut graph = format!("#!/bin/sh\necho \"claimdag $*\" >> '{}'\n", log.display());
    graph.push_str(&format!("state='{}'\n", state.display()));
    graph.push_str("cmd=\"$1\"\nid=\"$2\"\nshift 2\nactor=\n");
    graph.push_str("while [ $# -gt 0 ]; do\n");
    graph.push_str("  case \"$1\" in\n");
    graph.push_str("    --assignee|--actor) actor=$2; shift 2 ;;\n");
    graph.push_str("    *) shift ;;\n");
    graph.push_str("  esac\ndone\n");
    graph.push_str("case \"$cmd\" in\n");
    graph.push_str("  get)\n");
    graph.push_str("    h=$(cat \"$state\" 2>/dev/null || true)\n");
    graph.push_str("    if [ -n \"$h\" ]; then\n");
    graph.push_str(&format!(
        "      echo \"$id {status} task unset gen=2 assignee=$h proj-edge\"\n"
    ));
    graph.push_str("    else\n");
    graph.push_str("      echo \"$id ready task unset gen=1 ");
    graph.push_str("assignee=00000000000000000000000000000000 proj-edge\"\n");
    graph.push_str("    fi ;;\n");
    if break_lock {
        graph.push_str(&format!(
            "  release) : > \"$state\"; rm -f '{}'; mkdir '{}'; echo gen=3 ;;\n",
            lock.display(),
            lock.display()
        ));
    } else {
        graph.push_str("  release) : > \"$state\"; echo gen=3 ;;\n");
    }
    graph.push_str("  claim) printf '%s' \"$actor\" > \"$state\"; echo gen=4 ;;\n");
    graph.push_str("  *) exit 0 ;;\n");
    graph.push_str("esac\n");
    graph
}

fn run_permissive(
    holder: &str,
    board: &str,
    copy: &str,
    assignee: &str,
    break_lock: bool,
    finish: bool,
    status: &str,
) -> (bool, String, String, tempfile::TempDir) {
    run_permissive_blocked(
        holder, board, copy, assignee, break_lock, finish, false, false, status,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "the permissive release, the get status, and the two blocked drawer writes"
)]
fn run_permissive_blocked(
    holder: &str,
    board: &str,
    copy: &str,
    assignee: &str,
    break_lock: bool,
    finish: bool,
    block_write: bool,
    dir_lock: bool,
    status: &str,
) -> (bool, String, String, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("claimdag.log");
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
    let lock = board_path.with_extension("org.lock");
    let state = dir.path().join("holder");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&state, holder).unwrap();
    script(
        dir.path(),
        "claimdag",
        &permissive_release(&log, &lock, &state, break_lock, status),
    );
    script(dir.path(), "vissue", "#!/bin/sh\nexit 0\n");
    let home = dir.path().join("home");
    let runtime = dir.path().join("run");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&runtime).unwrap();
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    let mut args = vec!["release", "proj-edge", "--assignee", assignee];
    if finish {
        args[0] = "finish";
    }
    if block_write {
        ljos_cli::change_mode(&issues, 0o555).unwrap();
    }
    if dir_lock {
        std::fs::create_dir(&lock).unwrap();
    }
    let out = ljos_cmd()
        .args(&args)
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
    if block_write {
        ljos_cli::change_mode(&issues, 0o755).unwrap();
    }
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    (out.status.success(), said, calls, dir)
}

/// An older tag holds the graph. claimdag would free that node for the
/// caller's actor and exit 0. The lock breaks during the release. The
/// stays line names the older tag, and the graph is claimed again as that
/// tag's actor.
#[test]
fn finish_restores_the_older_tag_when_the_lock_breaks_after_release() {
    let old_actor = ljos_cli::work_id("saddle@oldtag:proj-edge");
    let id = ljos_cli::work_id("proj-edge");
    let (ok, said, calls, dir) = run_permissive(
        &old_actor,
        BOARD,
        COPY,
        "saddle@newtag",
        true,
        true,
        "claimed",
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a newer tag was named while the older tag still holds the drawer: {said}"
    );
    assert!(
        !said.contains("stays claimed by saddle@newtag"),
        "the stays line named the caller: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "a lock that broke after the release still ended the sitting: {said}"
    );
    assert!(
        calls.contains(&format!("release {id} --actor {old_actor}")),
        "the older tag's actor was not the one released:\n{calls}"
    );
    assert!(
        calls.contains(&format!("claim {id} --assignee {old_actor}")),
        "the graph was not put back under the older tag:\n{calls}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("holder")).unwrap(),
        old_actor,
        "the graph was left with the caller:\n{calls}"
    );
    let board = dir.path().join("tracker/Software/proj/issues.org");
    assert_eq!(std::fs::read_to_string(&board).unwrap(), BOARD);
    assert_eq!(
        std::fs::read_to_string(board.parent().unwrap().join("issues/proj-edge.org")).unwrap(),
        COPY
    );
}

/// `ljos release` of that older tag restores the same actor.
#[test]
fn release_restores_the_older_tag_when_the_lock_breaks_after_release() {
    let old_actor = ljos_cli::work_id("saddle@oldtag:proj-edge");
    let id = ljos_cli::work_id("proj-edge");
    let (ok, said, calls, dir) = run_permissive(
        &old_actor,
        BOARD,
        COPY,
        "saddle@newtag",
        true,
        false,
        "claimed",
    );
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a newer tag was named while the older tag still holds the drawer: {said}"
    );
    assert!(
        !said.contains("stays claimed by saddle@newtag"),
        "the stays line named the caller: {said}"
    );
    assert!(
        calls.contains(&format!("release {id} --actor {old_actor}")),
        "the older tag's actor was not the one released:\n{calls}"
    );
    assert!(
        calls.contains(&format!("claim {id} --assignee {old_actor}")),
        "the graph was not put back under the older tag:\n{calls}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("holder")).unwrap(),
        old_actor,
        "the graph was left with the caller:\n{calls}"
    );
    let board = dir.path().join("tracker/Software/proj/issues.org");
    assert_eq!(std::fs::read_to_string(&board).unwrap(), BOARD);
    assert_eq!(
        std::fs::read_to_string(board.parent().unwrap().join("issues/proj-edge.org")).unwrap(),
        COPY
    );
}

/// The board and the graph name another seat. claimdag would release that
/// node for this seat and exit 0. The node is left as that seat, and the
/// command refuses.
#[test]
fn release_keeps_another_seats_graph_when_claimdag_releases_anyway() {
    let theirs = ljos_cli::work_id("inky@main:proj-edge");
    let id = ljos_cli::work_id("proj-edge");
    let board = BOARD.replace("saddle@oldtag", "inky@main");
    let copy = COPY.replace("saddle@oldtag", "inky@main");
    let (ok, said, calls, dir) = run_permissive(
        &theirs,
        &board,
        &copy,
        "saddle@newtag",
        false,
        false,
        "claimed",
    );
    assert!(!ok, "{said}");
    assert!(
        said.contains("held by another (inky@main)")
            && said.contains("not by saddle@newtag")
            && said.contains("ljos send inky TEXT"),
        "another seat's graph was not left with the send message: {said}"
    );
    assert!(
        !calls.contains(&format!("release {id} --actor {theirs}")),
        "another seat's actor was released:\n{calls}"
    );
    assert!(
        !calls.contains("claim ") && !calls.contains("release "),
        "another seat's node was released or claimed again:\n{calls}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("holder")).unwrap(),
        theirs,
        "another seat's node was left released:\n{calls}"
    );
    let stored = dir.path().join("tracker/Software/proj/issues.org");
    assert_eq!(std::fs::read_to_string(&stored).unwrap(), board);
    assert_eq!(
        std::fs::read_to_string(stored.parent().unwrap().join("issues/proj-edge.org")).unwrap(),
        copy
    );
}

const BOARD_TODO: &str = "#+TITLE: proj issues\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* TODO [#C] edge\n:PROPERTIES:\n:ID:         proj-edge\n:CREATED:    [2026-10-11 Sun]\n:END:\n";

fn assert_unclaimed_older_tag(said: &str, calls: &str, dir: &tempfile::TempDir) {
    let old_actor = ljos_cli::work_id("saddle@oldtag:proj-edge");
    let id = ljos_cli::work_id("proj-edge");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "the unclaimed board named somebody other than the drawer holder: {said}"
    );
    assert!(
        !said.contains("stays claimed by saddle@newtag"),
        "the stays line named the caller while the drawer still holds the older tag: {said}"
    );
    assert!(
        said.contains("Permission denied"),
        "the write error was left out: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "a write that failed still ended the sitting: {said}"
    );
    assert!(
        calls.contains(&format!("claim {id} --assignee {old_actor}")),
        "the older tag was not claimed again after the release:\n{calls}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("holder")).unwrap(),
        old_actor,
        "the graph was left with the caller:\n{calls}"
    );
    let board = dir.path().join("tracker/Software/proj/issues.org");
    assert_eq!(std::fs::read_to_string(&board).unwrap(), BOARD_TODO);
    assert_eq!(
        std::fs::read_to_string(board.parent().unwrap().join("issues/proj-edge.org")).unwrap(),
        COPY
    );
}

/// The board heading is already TODO and names nobody. The per-issue file
/// and the claim graph hold this seat's older tag. claimdag frees that
/// node for the caller's actor. The issue directory cannot be written.
/// The stays line names the older tag, and the graph is that actor again.
#[test]
fn finish_names_the_older_tag_when_an_unclaimed_board_cannot_be_written() {
    let old_actor = ljos_cli::work_id("saddle@oldtag:proj-edge");
    let (ok, said, calls, dir) = run_permissive_blocked(
        &old_actor,
        BOARD_TODO,
        COPY,
        "saddle@newtag",
        false,
        true,
        true,
        false,
        "claimed",
    );
    assert!(ok, "{said}");
    assert_unclaimed_older_tag(&said, &calls, &dir);
}

/// `ljos release` of that unclaimed board names the same older tag.
#[test]
fn release_names_the_older_tag_when_an_unclaimed_board_cannot_be_written() {
    let old_actor = ljos_cli::work_id("saddle@oldtag:proj-edge");
    let (ok, said, calls, dir) = run_permissive_blocked(
        &old_actor,
        BOARD_TODO,
        COPY,
        "saddle@newtag",
        false,
        false,
        true,
        false,
        "claimed",
    );
    assert!(ok, "{said}");
    assert_unclaimed_older_tag(&said, &calls, &dir);
}

fn assert_unclaimed_dir_lock(said: &str, calls: &str, dir: &tempfile::TempDir) {
    let old_actor = ljos_cli::work_id("saddle@oldtag:proj-edge");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a directory lock named somebody other than the drawer holder: {said}"
    );
    assert!(
        !said.contains("stays claimed by saddle@newtag"),
        "a directory lock named the caller: {said}"
    );
    assert!(
        said.contains("Is a directory"),
        "a directory lock hid the error: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "a directory lock ended the sitting: {said}"
    );
    assert!(
        !calls.contains("release"),
        "a directory lock released the graph:\n{calls}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("holder")).unwrap(),
        old_actor,
        "a directory lock moved the graph:\n{calls}"
    );
    let board = dir.path().join("tracker/Software/proj/issues.org");
    assert_eq!(std::fs::read_to_string(&board).unwrap(), BOARD_TODO);
    assert_eq!(
        std::fs::read_to_string(board.parent().unwrap().join("issues/proj-edge.org")).unwrap(),
        COPY
    );
}

/// The issues lock is a directory before finish asks the drawer. The
/// board names nobody. The stays line names the older tag, and the
/// graph is not released.
#[test]
fn finish_names_the_older_tag_when_the_lock_is_not_a_file() {
    let old_actor = ljos_cli::work_id("saddle@oldtag:proj-edge");
    let (ok, said, calls, dir) = run_permissive_blocked(
        &old_actor,
        BOARD_TODO,
        COPY,
        "saddle@newtag",
        false,
        true,
        false,
        true,
        "claimed",
    );
    assert!(ok, "{said}");
    assert_unclaimed_dir_lock(&said, &calls, &dir);
}

/// `ljos release` of that directory lock names the same older tag.
#[test]
fn release_names_the_older_tag_when_the_lock_is_not_a_file() {
    let old_actor = ljos_cli::work_id("saddle@oldtag:proj-edge");
    let (ok, said, calls, dir) = run_permissive_blocked(
        &old_actor,
        BOARD_TODO,
        COPY,
        "saddle@newtag",
        false,
        false,
        false,
        true,
        "claimed",
    );
    assert!(ok, "{said}");
    assert_unclaimed_dir_lock(&said, &calls, &dir);
}

/// The board and the graph name another seat, and `get` says the node is
/// running. claimdag 0.10.0 would free a running node for a foreign actor
/// and exit 0, the same way it frees a claimed node. The node stays
/// running for that seat, and the command refuses.
#[test]
fn release_keeps_another_seats_running_graph_when_claimdag_releases_anyway() {
    let theirs = ljos_cli::work_id("inky@main:proj-edge");
    let id = ljos_cli::work_id("proj-edge");
    let board = BOARD.replace("saddle@oldtag", "inky@main");
    let copy = COPY.replace("saddle@oldtag", "inky@main");
    let (ok, said, calls, dir) = run_permissive(
        &theirs,
        &board,
        &copy,
        "saddle@newtag",
        false,
        false,
        "running",
    );
    assert!(!ok, "{said}");
    assert!(
        said.contains("held by another (inky@main)")
            && said.contains("not by saddle@newtag")
            && said.contains("ljos send inky TEXT"),
        "another seat's running graph was not left with the send message: {said}"
    );
    assert!(
        !calls.contains(&format!("release {id} --actor {theirs}")),
        "another seat's running actor was released:\n{calls}"
    );
    assert!(
        !calls.contains("claim ") && !calls.contains("release "),
        "another seat's running node was released or claimed again:\n{calls}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("holder")).unwrap(),
        theirs,
        "another seat's running node was left released:\n{calls}"
    );
    let stored = dir.path().join("tracker/Software/proj/issues.org");
    assert_eq!(std::fs::read_to_string(&stored).unwrap(), board);
    assert_eq!(
        std::fs::read_to_string(stored.parent().unwrap().join("issues/proj-edge.org")).unwrap(),
        copy
    );
}

/// The board heading is already TODO and names nobody. The per-issue file
/// and the claim graph hold this seat's older tag, and `get` says that
/// node is running. claimdag frees it for the caller. The issue directory
/// cannot be written. The stays line names the older tag, and the graph
/// is that actor again.
#[test]
fn finish_names_the_older_running_tag_when_an_unclaimed_board_cannot_be_written() {
    let old_actor = ljos_cli::work_id("saddle@oldtag:proj-edge");
    let (ok, said, calls, dir) = run_permissive_blocked(
        &old_actor,
        BOARD_TODO,
        COPY,
        "saddle@newtag",
        false,
        true,
        true,
        false,
        "running",
    );
    assert!(ok, "{said}");
    assert_unclaimed_older_tag(&said, &calls, &dir);
}

fn assert_board_tag_dir_lock(said: &str, calls: &str, dir: &tempfile::TempDir) {
    let old_actor = ljos_cli::work_id("saddle@oldtag:proj-edge");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a directory lock named somebody other than the board holder: {said}"
    );
    assert!(
        !said.contains("stays claimed by saddle@newtag"),
        "a directory lock named the caller while the board shows the older tag: {said}"
    );
    assert!(
        said.contains("Is a directory"),
        "a directory lock hid the error: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "a directory lock ended the sitting: {said}"
    );
    assert!(
        !calls.contains("release"),
        "a directory lock released the graph:\n{calls}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("holder")).unwrap(),
        old_actor,
        "a directory lock moved the graph:\n{calls}"
    );
    let board = dir.path().join("tracker/Software/proj/issues.org");
    assert_eq!(std::fs::read_to_string(&board).unwrap(), BOARD);
    assert_eq!(
        std::fs::read_to_string(board.parent().unwrap().join("issues/proj-edge.org")).unwrap(),
        COPY
    );
}

/// The board heading already names this seat's older tag. The issues
/// lock is a directory before finish asks the drawer. The stays line
/// names that tag, and the graph is not released.
#[test]
fn finish_names_the_board_tag_when_the_lock_is_not_a_file() {
    let old_actor = ljos_cli::work_id("saddle@oldtag:proj-edge");
    let (ok, said, calls, dir) = run_permissive_blocked(
        &old_actor,
        BOARD,
        COPY,
        "saddle@newtag",
        false,
        true,
        false,
        true,
        "claimed",
    );
    assert!(ok, "{said}");
    assert_board_tag_dir_lock(&said, &calls, &dir);
}

/// `ljos release` of that claimed board names the same older tag.
#[test]
fn release_names_the_board_tag_when_the_lock_is_not_a_file() {
    let old_actor = ljos_cli::work_id("saddle@oldtag:proj-edge");
    let (ok, said, calls, dir) = run_permissive_blocked(
        &old_actor,
        BOARD,
        COPY,
        "saddle@newtag",
        false,
        false,
        false,
        true,
        "claimed",
    );
    assert!(ok, "{said}");
    assert_board_tag_dir_lock(&said, &calls, &dir);
}

fn assert_board_tag_write_fail(said: &str, calls: &str, dir: &tempfile::TempDir) {
    let caller = ljos_cli::work_id("saddle@newtag:proj-edge");
    let id = ljos_cli::work_id("proj-edge");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "a failed write named somebody other than the board holder: {said}"
    );
    assert!(
        !said.contains("stays claimed by saddle@newtag"),
        "a failed write named the caller while the board shows the older tag: {said}"
    );
    assert!(
        said.contains("Permission denied"),
        "the write error was left out: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "a write that failed still ended the sitting: {said}"
    );
    assert!(
        calls.contains(&format!("release {id} --actor {caller}")),
        "the caller's actor was not released:\n{calls}"
    );
    assert!(
        calls.contains(&format!("claim {id} --assignee {caller}")),
        "the graph was not put back under the caller:\n{calls}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("holder")).unwrap(),
        caller,
        "the graph was left released:\n{calls}"
    );
    let board = dir.path().join("tracker/Software/proj/issues.org");
    assert_eq!(std::fs::read_to_string(&board).unwrap(), BOARD);
    assert_eq!(
        std::fs::read_to_string(board.parent().unwrap().join("issues/proj-edge.org")).unwrap(),
        COPY
    );
}

/// The board heading already names this seat's older tag. The claim
/// graph holds the caller's actor. claimdag releases that actor. The
/// issue directory cannot be written. The stays line names the older
/// tag, and the graph is the caller's actor again.
#[test]
fn finish_names_the_board_tag_when_its_write_fails() {
    let caller = ljos_cli::work_id("saddle@newtag:proj-edge");
    let (ok, said, calls, dir) = run_permissive_blocked(
        &caller,
        BOARD,
        COPY,
        "saddle@newtag",
        false,
        true,
        true,
        false,
        "claimed",
    );
    assert!(ok, "{said}");
    assert_board_tag_write_fail(&said, &calls, &dir);
}

/// `ljos release` of that claimed board names the same older tag.
#[test]
fn release_names_the_board_tag_when_its_write_fails() {
    let caller = ljos_cli::work_id("saddle@newtag:proj-edge");
    let (ok, said, calls, dir) = run_permissive_blocked(
        &caller,
        BOARD,
        COPY,
        "saddle@newtag",
        false,
        false,
        true,
        false,
        "claimed",
    );
    assert!(ok, "{said}");
    assert_board_tag_write_fail(&said, &calls, &dir);
}
