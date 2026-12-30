//! An older `SEAT@TAG` on the per-issue drawer is visible when the claim
//! graph says this conversation is not the assignee.
//!
//! The board can already be unclaimed. The drawer then names either this
//! seat's older tag, which finish hands back, or another seat's older tag,
//! which finish names without releasing the graph. A board that still names
//! this seat's older tag does not print a takeover when the drawer names
//! another seat.

ljos_test_boot::harness!();

use std::path::Path;
use std::process::Command;

const ISSUE: &str = "proj-dold";

fn board(claimed: Option<&str>) -> String {
    let state = if claimed.is_some() { "STARTED" } else { "TODO" };
    let props = match claimed {
        Some(who) => format!(":CLAIMED_BY: {who}\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n"),
        None => String::new(),
    };
    let log = if claimed.is_some() {
        ":LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n"
    } else {
        ""
    };
    format!(
        "#+TITLE: proj issues\n#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* {state} [#C] older drawer\n:PROPERTIES:\n:ID:         {ISSUE}\n:CREATED:    [2026-10-11 Sun]\n\
{props}:END:\n{log}"
    )
}

fn drawer(who: &str) -> String {
    format!(
        "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 12\n\
* STARTED [#C] older drawer\n:PROPERTIES:\n:ID:         {ISSUE}\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: {who}\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n\n\
#+VISSUE_LEDGER_LOG:\n"
    )
}

fn held_graph(log: &Path, actor: &str) -> String {
    format!(
        "#!/bin/sh\necho \"claimdag $*\" >> '{log}'\ncase \"$1\" in\n  \
         get) echo \"$2 claimed task unset gen=2 assignee={actor} {ISSUE}\" ;;\n  \
         release)\n    if [ \"$4\" = '{actor}' ]; then echo \"$2 done\"; exit 0; fi\n    \
         echo 'release: not assignee' >&2\n    exit 1 ;;\n  *) exit 0 ;;\nesac\n",
        log = log.display(),
    )
}

struct Planted {
    dir: tempfile::TempDir,
    board: String,
    file: String,
}

fn plant(board_text: &str, file_text: &str, actor: &str) -> Planted {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("claimdag.log");
    ljos_cli::install_executable(&dir.path().join("claimdag"), held_graph(&log, actor)).unwrap();
    ljos_cli::install_executable(&dir.path().join("vissue"), "#!/bin/sh\nexit 0\n").unwrap();
    let tracker = dir.path().join("tracker");
    let board = tracker.join("Software/proj/issues.org");
    let issues = board.parent().unwrap().join("issues");
    std::fs::create_dir_all(&issues).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&board, board_text).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(issues.join(format!("{ISSUE}.org")), file_text).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    std::fs::create_dir_all(dir.path().join("home")).unwrap();
    std::fs::create_dir_all(dir.path().join("run")).unwrap();
    Planted {
        dir,
        board: board_text.to_string(),
        file: file_text.to_string(),
    }
}

fn running_as_root() -> bool {
    std::fs::read_to_string("/proc/self/status")
        .unwrap_or_default()
        .lines()
        .find_map(|line| line.strip_prefix("Uid:"))
        .and_then(|rest| rest.split_whitespace().next())
        == Some("0")
}

fn ljos(planted: &Planted, args: &[&str]) -> (bool, String, String) {
    ljos_at(planted, args, false)
}

/// `ljos`, and when `drop_dac` is set and this process is root, `ljos`
/// without the root file-mode override. Mode `0555` then denies the child.
fn ljos_at(planted: &Planted, args: &[&str], drop_dac: bool) -> (bool, String, String) {
    let path = format!("{}:/usr/bin:/bin", planted.dir.path().display());
    let home = planted.dir.path().join("home");
    let runtime = planted.dir.path().join("run");
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut cmd = if drop_dac && running_as_root() {
        let mut wrapped = Command::new("setpriv");
        wrapped.args([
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
        wrapped
    } else {
        Command::new(env!("CARGO_BIN_EXE_ljos"))
    };
    let out = cmd
        .args(args)
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join(".state"))
        .env("XDG_RUNTIME_DIR", &runtime)
        .env("VISSUE_ROOT", planted.dir.path().join("tracker"))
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
    let calls =
        std::fs::read_to_string(planted.dir.path().join("claimdag.log")).unwrap_or_default();
    (out.status.success(), said, calls)
}

fn finish(planted: &Planted) -> (bool, String, String) {
    ljos(planted, &["finish", ISSUE, "--assignee", "saddle@newtag"])
}

fn stored(planted: &Planted) -> (String, String) {
    let board = planted.dir.path().join("tracker/Software/proj/issues.org");
    let file = planted
        .dir
        .path()
        .join(format!("tracker/Software/proj/issues/{ISSUE}.org"));
    (
        std::fs::read_to_string(board).unwrap(),
        std::fs::read_to_string(file).unwrap(),
    )
}

/// The board is TODO and names nobody. The per-issue drawer is an older
/// tag of this seat, and the claim graph still names that tag's actor.
/// Finish hands both copies back and releases that actor.
#[test]
fn finish_hands_back_this_seats_older_tag_when_the_graph_holds_it() {
    let actor = ljos_cli::work_id(&format!("saddle@oldtag:{ISSUE}"));
    let file = drawer("saddle@oldtag");
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("took over from saddle@oldtag"),
        "an older tag of this seat was not named: {said}"
    );
    assert!(
        said.contains("sitting ended"),
        "the older tag was not handed back: {said}"
    );
    assert!(
        !said.contains("was not handed back"),
        "the graph refusal hid the drawer: {said}"
    );
    let (board_text, copy) = stored(&planted);
    assert!(
        board_text.contains("* TODO") && !board_text.contains(":CLAIMED_BY:"),
        "the board stayed claimed:\n{board_text}"
    );
    assert!(
        copy.contains("* TODO") && !copy.contains(":CLAIMED_BY:"),
        "the issue file kept this seat's older tag:\n{copy}"
    );
    assert!(
        calls.contains("release") && calls.contains(&actor),
        "the older tag's graph node was not released:\n{calls}"
    );
}

/// The board is TODO and names nobody. The per-issue drawer is an older
/// tag of another seat, and the claim graph names that seat's actor.
/// Finish names the tag, writes nothing, and does not release the graph.
#[test]
fn finish_names_another_seats_older_tag_when_the_graph_holds_it() {
    let actor = ljos_cli::work_id(&format!("inky@oldtag:{ISSUE}"));
    let file = drawer("inky@oldtag");
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by inky@oldtag"),
        "the graph refusal hid the other seat's older tag: {said}"
    );
    assert!(
        said.contains(", not "),
        "the stays line did not name both sides: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "another seat's older tag still ended the sitting: {said}"
    );
    assert!(
        !said.contains("was not handed back"),
        "the graph refusal replaced the holder: {said}"
    );
    assert!(
        !said.contains("no record on this host names the holder"),
        "the drawer holder was reported missing: {said}"
    );
    let (board_text, copy) = stored(&planted);
    assert_eq!(
        board_text, planted.board,
        "the unclaimed board was rewritten"
    );
    assert_eq!(copy, planted.file, "another seat's older tag was cleared");
    assert!(
        !calls.contains("release"),
        "another seat's graph node was released:\n{calls}"
    );
}

/// The board still names this seat's older tag. The per-issue drawer names
/// another seat's older tag, and the graph is held by this seat's older
/// actor. Finish names that other seat. It does not say the older tag was
/// taken over, and it does not release the graph.
#[test]
fn finish_does_not_take_over_when_the_drawer_names_another_seat() {
    let actor = ljos_cli::work_id(&format!("saddle@oldtag:{ISSUE}"));
    let file = drawer("inky@oldtag");
    let planted = plant(&board(Some("saddle@oldtag")), &file, &actor);
    let (ok, said, calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by inky@oldtag"),
        "the other seat's older tag was not named: {said}"
    );
    assert!(
        !said.contains("took over"),
        "a refused drawer still took over this seat's older tag: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "another seat's drawer still ended the sitting: {said}"
    );
    let (board_text, copy) = stored(&planted);
    assert_eq!(
        board_text, planted.board,
        "this seat's older tag was cleared:\n{board_text}"
    );
    assert_eq!(copy, planted.file, "another seat's older tag was cleared");
    assert!(
        !calls.contains("release"),
        "a refused drawer still released the graph:\n{calls}"
    );
}

fn log_over_snapshot(snapshot_who: &str, log_who: &str) -> String {
    let payload = format!("CLAIMED_BY\n{log_who}");
    let rec = format!("%% prop {}\n{payload}\n", payload.len());
    format!(
        "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 12\n\
* STARTED [#C] older drawer\n:PROPERTIES:\n:ID:         {ISSUE}\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: {snapshot_who}\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n\n\
#+VISSUE_LEDGER_LOG:\n{rec}"
    )
}

fn log_only_drawer(who: &str) -> String {
    let payload = format!("CLAIMED_BY\n{who}");
    let rec = format!("%% prop {}\n{payload}\n", payload.len());
    format!(
        "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 12\n\
* STARTED [#C] older drawer\n:PROPERTIES:\n:ID:         {ISSUE}\n:CREATED:    [2026-10-11 Sun]\n\
:END:\n:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n\n\
#+VISSUE_LEDGER_LOG:\n{rec}"
    )
}

/// The board is TODO and names nobody. The snapshot is STARTED and names
/// nobody. The log names this seat's older tag, and the claim graph still
/// holds that tag's actor. Finish hands the log back and releases that actor.
#[test]
fn finish_hands_back_an_older_tag_named_only_by_the_log() {
    let actor = ljos_cli::work_id(&format!("saddle@oldtag:{ISSUE}"));
    let file = log_only_drawer("saddle@oldtag");
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("took over from saddle@oldtag"),
        "the log's older tag was not named: {said}"
    );
    assert!(
        said.contains("sitting ended"),
        "a log claim was not handed back: {said}"
    );
    assert!(
        !said.contains("no record on this host names the holder"),
        "the log holder was reported missing: {said}"
    );
    let (_board_text, copy) = stored(&planted);
    assert!(
        copy.contains("* TODO") && !copy.contains(":CLAIMED_BY:"),
        "the log claim stayed on the issue file:\n{copy}"
    );
    assert!(
        copy.contains("%% prop-del"),
        "the log claim was not deleted:\n{copy}"
    );
    assert!(
        calls.contains("release") && calls.contains(&actor),
        "the older tag's graph node was not released:\n{calls}"
    );
}

/// The board is TODO and names nobody. The per-issue drawer is an older
/// tag of this seat, and the claim graph names another seat's actor.
/// Finish hands both copies of this seat's claim back. It does not release
/// that other actor.
#[test]
fn finish_leaves_another_seats_graph_when_the_drawer_names_this_seat() {
    let actor = ljos_cli::work_id(&format!("inky@oldtag:{ISSUE}"));
    let file = drawer("saddle@oldtag");
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("took over from saddle@oldtag"),
        "this seat's older tag was not handed back: {said}"
    );
    assert!(
        said.contains("sitting ended"),
        "the drawer hand-back did not end the sitting: {said}"
    );
    assert!(
        !said.contains("was not handed back"),
        "the other seat's graph hid the drawer: {said}"
    );
    let (board_text, copy) = stored(&planted);
    assert!(
        board_text.contains("* TODO") && !board_text.contains(":CLAIMED_BY:"),
        "the unclaimed board was claimed:\n{board_text}"
    );
    assert!(
        copy.contains("* TODO") && !copy.contains(":CLAIMED_BY:"),
        "the issue file kept this seat's older tag:\n{copy}"
    );
    let released_foreign = calls
        .lines()
        .any(|line| line.contains("release") && line.contains(&actor));
    assert!(
        !released_foreign,
        "another seat's graph node was released:\n{calls}"
    );
}

/// The board is TODO and names nobody. The snapshot names another seat.
/// A later prop, with no prop-del, names this seat's older tag, and the
/// claim graph still holds that tag. Finish hands the log back and
/// releases that actor. The snapshot name is not the refusal.
#[test]
fn finish_hands_back_a_log_prop_over_another_seats_snapshot() {
    let actor = ljos_cli::work_id(&format!("saddle@oldtag:{ISSUE}"));
    let file = log_over_snapshot("inky@main", "saddle@oldtag");
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("took over from saddle@oldtag"),
        "the log holder was not named: {said}"
    );
    assert!(
        said.contains("sitting ended"),
        "a log prop over a foreign snapshot did not end the sitting: {said}"
    );
    assert!(
        !said.contains("stays claimed"),
        "the snapshot seat was treated as the holder: {said}"
    );
    let (board_text, copy) = stored(&planted);
    assert!(
        board_text.contains("* TODO") && !board_text.contains(":CLAIMED_BY:"),
        "the board stayed claimed:\n{board_text}"
    );
    assert!(
        copy.contains("* TODO") && !copy.contains(":CLAIMED_BY:"),
        "the foreign snapshot stayed on the issue file:\n{copy}"
    );
    assert!(
        copy.contains("%% prop-del"),
        "the log claim was not deleted:\n{copy}"
    );
    let released = calls
        .lines()
        .any(|line| line.contains("release") && line.contains(&actor));
    assert!(
        released,
        "the log tag's graph node was not released:\n{calls}"
    );
}

/// The snapshot names an earlier tag of this seat. A later prop names a
/// newer tag, and the claim graph holds that newer tag. Finish names the
/// log tag and releases its actor.
#[test]
fn finish_names_the_log_tag_when_the_snapshot_names_an_earlier_one() {
    let actor = ljos_cli::work_id(&format!("saddle@oldtag:{ISSUE}"));
    let file = log_over_snapshot("saddle@earlier", "saddle@oldtag");
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("took over from saddle@oldtag"),
        "the log tag was not the takeover: {said}"
    );
    assert!(
        !said.contains("took over from saddle@earlier"),
        "the snapshot tag hid the log tag: {said}"
    );
    assert!(
        said.contains("sitting ended"),
        "the later tag was not handed back: {said}"
    );
    let (board_text, copy) = stored(&planted);
    assert!(
        board_text.contains("* TODO") && !board_text.contains(":CLAIMED_BY:"),
        "the board stayed claimed:\n{board_text}"
    );
    assert!(
        copy.contains("* TODO") && !copy.contains(":CLAIMED_BY:"),
        "the earlier snapshot stayed claimed:\n{copy}"
    );
    assert!(
        copy.contains("%% prop-del"),
        "the log claim was not deleted:\n{copy}"
    );
    let released = calls
        .lines()
        .any(|line| line.contains("release") && line.contains(&actor));
    assert!(
        released,
        "the log tag's graph node was not released:\n{calls}"
    );
}

/// The snapshot names an earlier tag of this seat, and the claim graph
/// still holds that tag. A later prop names a newer tag of this seat.
/// Both tags join the release, so the earlier actor is released and the
/// answer names the log.
#[test]
fn finish_releases_the_snapshot_tag_when_the_log_names_a_later_one() {
    let actor = ljos_cli::work_id(&format!("saddle@earlier:{ISSUE}"));
    let file = log_over_snapshot("saddle@earlier", "saddle@oldtag");
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("took over from saddle@oldtag"),
        "the log tag was not the takeover: {said}"
    );
    assert!(
        said.contains("sitting ended"),
        "the earlier graph node did not end the sitting: {said}"
    );
    assert!(
        !said.contains("was not handed back"),
        "the snapshot tag was treated as another seat: {said}"
    );
    let (_board_text, copy) = stored(&planted);
    assert!(
        copy.contains("* TODO") && !copy.contains(":CLAIMED_BY:"),
        "the drawer stayed claimed:\n{copy}"
    );
    let released = calls
        .lines()
        .any(|line| line.contains("release") && line.contains(&actor));
    assert!(
        released,
        "the snapshot tag's graph node was not released:\n{calls}"
    );
}

/// The snapshot names one seat. A later prop names a different other
/// seat. Finish names the log's seat, writes nothing, and does not end
/// the sitting.
#[test]
fn finish_names_a_later_prop_when_the_snapshot_names_another_seat() {
    let actor = ljos_cli::work_id(&format!("saddle@oldtag:{ISSUE}"));
    let file = log_over_snapshot("inky@main", "pebble@main");
    let planted = plant(&board(Some("saddle@oldtag")), &file, &actor);
    let (ok, said, calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by pebble@main"),
        "the log holder was not the refusal: {said}"
    );
    assert!(
        !said.contains("stays claimed by inky@main"),
        "the snapshot seat was named instead of the log: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "another seat's later prop ended the sitting: {said}"
    );
    let (board_text, copy) = stored(&planted);
    assert_eq!(
        board_text, planted.board,
        "the board was rewritten:\n{board_text}"
    );
    assert_eq!(copy, planted.file, "a refused later prop was cleared");
    assert!(
        !calls.contains("release"),
        "a refused drawer still released the graph:\n{calls}"
    );
}

/// The board is TODO and names nobody. The per-issue drawer is an older
/// tag of this seat, and the claim graph names the bare seat. That actor
/// is this seat, so finish hands the drawer back and releases it.
#[test]
fn finish_releases_the_bare_seat_when_the_drawer_names_this_seat() {
    let actor = ljos_cli::work_id(&format!("saddle:{ISSUE}"));
    let file = drawer("saddle@oldtag");
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("took over from saddle@oldtag"),
        "this seat's older tag was not handed back: {said}"
    );
    assert!(
        said.contains("sitting ended"),
        "the bare seat's node did not end the sitting: {said}"
    );
    let (board_text, copy) = stored(&planted);
    assert!(
        board_text.contains("* TODO") && !board_text.contains(":CLAIMED_BY:"),
        "the unclaimed board was claimed:\n{board_text}"
    );
    assert!(
        copy.contains("* TODO") && !copy.contains(":CLAIMED_BY:"),
        "the issue file kept this seat's older tag:\n{copy}"
    );
    assert!(
        calls.contains("release") && calls.contains(&actor),
        "the bare seat's graph node was not released:\n{calls}"
    );
}

fn released_snapshot(who: &str) -> String {
    let put = format!("CLAIMED_BY\n{who}");
    let prop = format!("%% prop {}\n{put}\n", put.len());
    let drop_by = format!("%% prop-del {}\nCLAIMED_BY\n", "CLAIMED_BY".len());
    let drop_at = format!("%% prop-del {}\nCLAIMED_AT\n", "CLAIMED_AT".len());
    format!(
        "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 12\n\
* STARTED [#C] older drawer\n:PROPERTIES:\n:ID:         {ISSUE}\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: {who}\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n\n\
#+VISSUE_LEDGER_LOG:\n{prop}{drop_by}{drop_at}"
    )
}

/// The board is TODO and names nobody. The snapshot names another seat
/// and the log has already released the claim. The claim graph still
/// holds the other seat's actor. Finish clears the snapshot, leaves
/// the actor in place, and stays free of a takeover line.
#[test]
fn finish_clears_a_released_snapshot_and_leaves_another_seats_graph() {
    let actor = ljos_cli::work_id(&format!("inky@oldtag:{ISSUE}"));
    let file = released_snapshot("inky@main");
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("sitting ended"),
        "a released snapshot did not end the sitting: {said}"
    );
    assert!(
        !said.contains("stays claimed"),
        "a released snapshot was still a holder: {said}"
    );
    assert!(
        !said.contains("was not handed back"),
        "the other seat's graph hid the released snapshot: {said}"
    );
    assert!(
        !said.contains("no record on this host names the holder"),
        "the released snapshot was reported as an unnamed graph: {said}"
    );
    assert!(
        !said.contains("took over"),
        "a released snapshot was reported as a takeover: {said}"
    );
    let (board_text, copy) = stored(&planted);
    assert!(
        board_text.contains("* TODO") && !board_text.contains(":CLAIMED_BY:"),
        "the unclaimed board was claimed:\n{board_text}"
    );
    assert!(
        copy.contains("* TODO") && !copy.contains(":CLAIMED_BY:"),
        "the released snapshot stayed claimed:\n{copy}"
    );
    assert!(
        copy.contains("#+VISSUE_LEDGER_LOG:"),
        "the issue file lost its ledger mark:\n{copy}"
    );
    let released_foreign = calls
        .lines()
        .any(|line| line.contains("release") && line.contains(&actor));
    assert!(
        !released_foreign,
        "another seat's graph node was released:\n{calls}"
    );
}

/// The board names nobody. The snapshot names another seat and the log
/// has already released that claim. The claim graph holds this seat's
/// bare-seat actor, not this conversation's tag. Finish clears the
/// snapshot and releases that actor.
#[test]
fn finish_releases_the_bare_seat_when_a_foreign_snapshot_was_released() {
    let actor = ljos_cli::work_id(&format!("saddle:{ISSUE}"));
    let file = released_snapshot("inky@main");
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("sitting ended"),
        "the bare seat's released snapshot did not end the sitting: {said}"
    );
    assert!(
        !said.contains("took over"),
        "the bare seat's hand-back was reported as a takeover: {said}"
    );
    assert!(
        !said.contains("was not handed back"),
        "the bare seat's graph hid the released snapshot: {said}"
    );
    let (board_text, copy) = stored(&planted);
    assert!(
        board_text.contains("* TODO") && !board_text.contains(":CLAIMED_BY:"),
        "the unclaimed board was claimed:\n{board_text}"
    );
    assert!(
        copy.contains("* TODO") && !copy.contains(":CLAIMED_BY:"),
        "the released snapshot stayed claimed:\n{copy}"
    );
    let released = calls
        .lines()
        .any(|line| line.contains("release") && line.contains(&actor));
    assert!(
        released,
        "the bare seat's graph node was not released:\n{calls}"
    );
}

/// The board names nobody. The released snapshot names this seat, and
/// another seat holds the graph. The snapshot tag joins the names, so the
/// drawer is handed back. That other seat's actor stays.
#[test]
fn finish_hands_back_this_seats_released_snapshot_when_another_seat_holds_the_graph() {
    let actor = ljos_cli::work_id(&format!("inky@oldtag:{ISSUE}"));
    let file = released_snapshot("saddle@oldtag");
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("sitting ended"),
        "this seat's released snapshot did not end the sitting: {said}"
    );
    assert!(
        !said.contains("stays claimed"),
        "this seat's released snapshot was treated as another holder: {said}"
    );
    assert!(
        !said.contains("no record on this host names the holder"),
        "this seat's released snapshot kept the foreign-graph refusal: {said}"
    );
    let (board_text, copy) = stored(&planted);
    assert!(
        board_text.contains("* TODO") && !board_text.contains(":CLAIMED_BY:"),
        "the unclaimed board was claimed:\n{board_text}"
    );
    assert!(
        copy.contains("* TODO") && !copy.contains(":CLAIMED_BY:"),
        "this seat's released snapshot stayed claimed:\n{copy}"
    );
    let released_foreign = calls
        .lines()
        .any(|line| line.contains("release") && line.contains(&actor));
    assert!(
        !released_foreign,
        "another seat's graph node was released:\n{calls}"
    );
}

fn prop_rec(who: &str) -> String {
    let payload = format!("CLAIMED_BY\n{who}");
    format!("%% prop {}\n{payload}\n", payload.len())
}

fn two_later_props(snapshot_who: &str, first: &str, second: &str) -> String {
    format!(
        "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 12\n\
* STARTED [#C] older drawer\n:PROPERTIES:\n:ID:         {ISSUE}\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: {snapshot_who}\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n\n\
#+VISSUE_LEDGER_LOG:\n{first}{second}",
        first = prop_rec(first),
        second = prop_rec(second),
    )
}

/// The snapshot names one seat. The log sets another seat, then a later
/// prop sets this seat. The later prop is the holder. The earlier prop
/// is not the refusal.
#[test]
fn finish_hands_back_the_later_prop_when_an_earlier_prop_names_another_seat() {
    let actor = ljos_cli::work_id(&format!("saddle@oldtag:{ISSUE}"));
    let file = two_later_props("inky@main", "pebble@main", "saddle@oldtag");
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("took over from saddle@oldtag"),
        "the later prop was not the holder: {said}"
    );
    assert!(
        !said.contains("pebble@main"),
        "the earlier prop was the refusal: {said}"
    );
    assert!(
        !said.contains("stays claimed by inky@main"),
        "the snapshot seat was the refusal: {said}"
    );
    assert!(
        said.contains("sitting ended"),
        "the later prop did not end the sitting: {said}"
    );
    let (_board_text, copy) = stored(&planted);
    assert!(
        copy.contains("* TODO") && !copy.contains(":CLAIMED_BY:"),
        "the later prop left the snapshot claimed:\n{copy}"
    );
    assert!(
        copy.contains("%% prop-del"),
        "the later prop was not deleted:\n{copy}"
    );
    let released = calls
        .lines()
        .any(|line| line.contains("release") && line.contains(&actor));
    assert!(
        released,
        "the later prop's graph node was not released:\n{calls}"
    );
}

fn mark_ledger(dir: &std::path::Path) {
    let marker = dir.join("tracker/Software/proj/issues/.ledger");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(marker, "1\n").unwrap();
}

/// The project is a ledger. The snapshot names another seat and the log
/// has already released that claim. The claim graph still holds the other
/// seat. Finish leaves the snapshot and does not end the sitting.
#[test]
fn finish_leaves_a_ledger_snapshot_when_another_seat_holds_the_graph() {
    let actor = ljos_cli::work_id(&format!("inky@oldtag:{ISSUE}"));
    let file = released_snapshot("inky@main");
    let planted = plant(&board(None), &file, &actor);
    mark_ledger(planted.dir.path());
    let (ok, said, _calls) = finish(&planted);
    assert!(!ok, "a ledger snapshot was cleared: {said}");
    assert!(
        said.contains("no record on this host names the holder"),
        "a ledger snapshot took the clear path: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "a ledger snapshot ended the sitting: {said}"
    );
    let (board_text, copy) = stored(&planted);
    assert_eq!(board_text, planted.board, "the ledger board was rewritten");
    assert!(
        copy.contains(":CLAIMED_BY: inky@main"),
        "the ledger snapshot was cleared:\n{copy}"
    );
}

fn started_with_nobody() -> (String, String) {
    let board = format!(
        "#+TITLE: proj issues\n#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
* STARTED [#C] older drawer\n:PROPERTIES:\n:ID:         {ISSUE}\n:CREATED:    [2026-10-11 Sun]\n\
:END:\n:LOGBOOK:\n- State \"STARTED\" from \"BLOCKED\" [2026-10-11 Sun 05:00]\n:END:\n"
    );
    let file = format!(
        "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 8\n\
* STARTED [#C] older drawer\n:PROPERTIES:\n:ID:         {ISSUE}\n:CREATED:    [2026-10-11 Sun]\n\
:END:\n:LOGBOOK:\n- State \"STARTED\" from \"BLOCKED\" [2026-10-11 Sun 05:00]\n:END:\n\n\
#+VISSUE_LEDGER_LOG:\n"
    );
    (board, file)
}

/// The board is STARTED and names nobody. The snapshot names nobody and
/// the log has not released a claim. Another seat holds the graph. Finish
/// leaves both copies and does not end the sitting.
#[test]
fn finish_leaves_an_unreleased_snapshot_when_another_seat_holds_the_graph() {
    let actor = ljos_cli::work_id(&format!("inky@oldtag:{ISSUE}"));
    let (board_text, file) = started_with_nobody();
    let planted = plant(&board_text, &file, &actor);
    let (ok, said, _calls) = finish(&planted);
    assert!(!ok, "an unreleased snapshot was cleared: {said}");
    assert!(
        said.contains("no record on this host names the holder"),
        "an unreleased snapshot took the clear path: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "an unreleased snapshot ended the sitting: {said}"
    );
    let (stored_board, copy) = stored(&planted);
    assert_eq!(
        stored_board, planted.board,
        "an unreleased snapshot rewrote the board"
    );
    assert_eq!(
        copy, planted.file,
        "an unreleased snapshot rewrote the file"
    );
}

fn prop_record(who: &str) -> String {
    let payload = format!("CLAIMED_BY\n{who}");
    format!("%% prop {}\n{payload}\n", payload.len())
}

/// A claimed snapshot plus a heading with no `:ID:`. The snapshot parse
/// fails, so the log is the only holder finish can name.
fn unparsed_with_log(snapshot_who: &str, log_who: &str) -> String {
    let log = prop_record(log_who);
    format!(
        "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 16\n\
* STARTED [#C] older drawer\n:PROPERTIES:\n:ID:         {ISSUE}\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: {snapshot_who}\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n\n\
* TODO stray\n\n\
#+VISSUE_LEDGER_LOG:\n{log}"
    )
}

fn unparsed_claim(who: &str) -> String {
    format!(
        "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 14\n\
* STARTED [#C] older drawer\n:PROPERTIES:\n:ID:         {ISSUE}\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: {who}\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n\n\
* TODO stray\n\n\
#+VISSUE_LEDGER_LOG:\n"
    )
}

fn other_id_with_log(log_who: &str) -> String {
    let log = prop_record(log_who);
    format!(
        "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 12\n\
* STARTED [#C] other\n:PROPERTIES:\n:ID:         proj-other\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: inky@main\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\n\
#+VISSUE_LEDGER_LOG:\n{log}"
    )
}

const NO_GRAPH: &str = "#!/bin/sh\ncase \"$1\" in\n  get) echo 'not found' >&2; exit 1 ;;\n  \
upsert) exit 0 ;;\n  release) echo 'release: status todo' >&2; exit 1 ;;\n  *) exit 0 ;;\nesac\n";

/// The snapshot names another seat and then a heading with no `:ID:`.
/// The log's later prop is a third seat. Finish names that prop.
/// The files stay, and the sitting does not end.
#[test]
fn finish_names_a_later_prop_when_the_snapshot_does_not_parse() {
    let actor = ljos_cli::work_id(&format!("pebble@main:{ISSUE}"));
    let file = unparsed_with_log("inky@main", "pebble@main");
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by pebble@main"),
        "the later prop was not the refusal: {said}"
    );
    assert!(
        !said.contains("stays claimed by saddle@newtag"),
        "the caller hid the later prop: {said}"
    );
    assert!(
        !said.contains("stays claimed by inky@main"),
        "the snapshot name hid the later prop: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "an unparsed snapshot ended the sitting: {said}"
    );
    assert!(
        !said.contains("is not claimed"),
        "an unparsed snapshot was reported unclaimed: {said}"
    );
    let (board_text, copy) = stored(&planted);
    assert_eq!(board_text, planted.board, "the board was rewritten");
    assert_eq!(copy, planted.file, "the unparsed drawer was rewritten");
    assert!(
        !calls.contains("release"),
        "an unparsed drawer released the graph:\n{calls}"
    );
}

/// The snapshot names an earlier tag of this seat and does not parse.
/// The log's later prop is another tag of this seat. Finish names the
/// log tag, leaves both files, and does not release the graph.
#[test]
fn finish_names_this_seats_log_tag_when_the_snapshot_does_not_parse() {
    let actor = ljos_cli::work_id(&format!("saddle@oldtag:{ISSUE}"));
    let file = unparsed_with_log("saddle@earlier", "saddle@oldtag");
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "the log tag was not the refusal: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "an unspliced log prop ended the sitting: {said}"
    );
    let (board_text, copy) = stored(&planted);
    assert_eq!(board_text, planted.board, "the board was rewritten");
    assert_eq!(copy, planted.file, "the unparsed drawer was rewritten");
    assert!(
        !calls.contains("release"),
        "an unspliced log prop released the graph:\n{calls}"
    );
}

/// The board is TODO and names nobody. The claim graph has no node.
/// The snapshot is claimed by this seat and does not parse. Finish does
/// not say the ticket is unclaimed. The stays line names that claim.
#[test]
fn finish_keeps_a_claimed_drawer_when_the_snapshot_does_not_parse() {
    let file = unparsed_claim("saddle@oldtag");
    let planted = plant(&board(None), &file, "unused");
    let claimdag = planted.dir.path().join("claimdag");
    std::fs::remove_file(&claimdag).unwrap();
    ljos_cli::install_executable(&claimdag, NO_GRAPH).unwrap();
    let (ok, said, calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "the unparsed drawer did not name its claim: {said}"
    );
    assert!(
        !said.contains("is not claimed"),
        "a claimed unparsed drawer was reported unclaimed: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "an unparsed drawer ended the sitting: {said}"
    );
    let (board_text, copy) = stored(&planted);
    assert_eq!(board_text, planted.board, "the board was rewritten");
    assert_eq!(copy, planted.file, "the unparsed drawer was rewritten");
    assert!(
        !calls.contains("release"),
        "an unparsed drawer released the graph:\n{calls}"
    );
}

/// The snapshot heading is another id, so this issue has nothing to
/// splice. The log prop names this seat. Finish names that prop.
#[test]
fn finish_names_a_log_prop_when_the_snapshot_heading_is_another_id() {
    let actor = ljos_cli::work_id(&format!("saddle@oldtag:{ISSUE}"));
    let file = other_id_with_log("saddle@oldtag");
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by saddle@oldtag"),
        "the log prop was not the refusal: {said}"
    );
    assert!(
        !said.contains("no record on this host names the holder"),
        "the log prop was reported missing: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "a heading for another id ended the sitting: {said}"
    );
    let (board_text, copy) = stored(&planted);
    assert_eq!(board_text, planted.board, "the board was rewritten");
    assert_eq!(copy, planted.file, "the other heading was rewritten");
    assert!(
        !calls.contains("release"),
        "an unspliced log prop released the graph:\n{calls}"
    );
}

/// A released snapshot whose heading is not STARTED. The log has already
/// dropped the other seat's claim. Finish clears the file and leaves that
/// seat's actor. It does not say this seat took the claim over.
fn released_open_snapshot(who: &str) -> String {
    let put = format!("CLAIMED_BY\n{who}");
    let prop = format!("%% prop {}\n{put}\n", put.len());
    let drop_by = format!("%% prop-del {}\nCLAIMED_BY\n", "CLAIMED_BY".len());
    let drop_at = format!("%% prop-del {}\nCLAIMED_AT\n", "CLAIMED_AT".len());
    format!(
        "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 12\n\
* TODO [#C] older drawer\n:PROPERTIES:\n:ID:         {ISSUE}\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: {who}\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"TODO\" from \"BLOCKED\" [2026-10-11 Sun 05:00]\n:END:\n\n\
#+VISSUE_LEDGER_LOG:\n{prop}{drop_by}{drop_at}"
    )
}

#[test]
fn finish_does_not_take_over_a_released_snapshot_whose_heading_stays() {
    let actor = ljos_cli::work_id(&format!("inky@oldtag:{ISSUE}"));
    let file = released_open_snapshot("inky@main");
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("sitting ended"),
        "a released open snapshot did not end the sitting: {said}"
    );
    assert!(
        !said.contains("stays claimed"),
        "a released open snapshot was still a holder: {said}"
    );
    let (board_text, copy) = stored(&planted);
    assert!(
        board_text.contains("* TODO") && !board_text.contains(":CLAIMED_BY:"),
        "the unclaimed board was claimed:\n{board_text}"
    );
    assert!(
        copy.contains("* TODO") && !copy.contains(":CLAIMED_BY:"),
        "the released snapshot stayed claimed:\n{copy}"
    );
    let released_foreign = calls
        .lines()
        .any(|line| line.contains("release") && line.contains(&actor));
    assert!(
        !released_foreign,
        "another seat's graph node was released:\n{calls}"
    );
    assert!(
        !said.contains("took over"),
        "a released open snapshot was reported as a takeover: {said}\n{calls}"
    );
}

const OPEN_NO_GRAPH: &str = "#!/bin/sh\n\
case \"$1\" in\n\
  get) echo 'not found' >&2; exit 1 ;;\n\
  upsert) exit 0 ;;\n\
  release) echo 'release: status todo' >&2; exit 1 ;;\n\
  *) exit 0 ;;\n\
esac\n";

/// The same released snapshot, with no claim-graph node. Finish clears
/// the file. It does not say this seat took the other seat's claim.
#[test]
fn finish_does_not_take_over_a_released_open_snapshot_when_no_graph_holds_it() {
    let actor = ljos_cli::work_id(&format!("inky@oldtag:{ISSUE}"));
    let file = released_open_snapshot("inky@main");
    let planted = plant(&board(None), &file, &actor);
    let claimdag = planted.dir.path().join("claimdag");
    ljos_cli::install_executable(&claimdag, OPEN_NO_GRAPH).unwrap();
    let (ok, said, _calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("sitting ended"),
        "a released open snapshot with no graph did not end the sitting: {said}"
    );
    assert!(
        !said.contains("took over"),
        "a released open snapshot with no graph was a takeover: {said}"
    );
    let (board_text, copy) = stored(&planted);
    assert!(
        board_text.contains("* TODO") && !board_text.contains(":CLAIMED_BY:"),
        "the unclaimed board was claimed:\n{board_text}"
    );
    assert!(
        copy.contains("* TODO") && !copy.contains(":CLAIMED_BY:"),
        "the released snapshot stayed claimed:\n{copy}"
    );
}

/// claimdag 0.10.0 clears a claimed node and exits 0 when `--actor` is
/// a different seat. `get` reports the assignee left in `state`.
fn exits_zero_on_foreign_release(log: &Path, state: &Path, status: &str) -> String {
    format!(
        "#!/bin/sh\necho \"claimdag $*\" >> '{log}'\nstate='{state}'\n\
         cmd=\"$1\"\nid=\"$2\"\nshift 2\nactor=\n\
         while [ $# -gt 0 ]; do\n  case \"$1\" in\n    \
         --assignee|--actor) actor=$2; shift 2 ;;\n    *) shift ;;\n  \
         esac\ndone\ncase \"$cmd\" in\n  get)\n    \
         h=$(cat \"$state\" 2>/dev/null || true)\n    if [ -n \"$h\" ]; then\n      \
         echo \"$id {status} task unset gen=2 assignee=$h {issue}\"\n    else\n      \
         echo \"$id ready task unset gen=1 \
         assignee=00000000000000000000000000000000 {issue}\"\n    fi ;;\n  \
         release) : > \"$state\"; echo gen=3 ;;\n  \
         claim) printf '%s' \"$actor\" > \"$state\"; echo gen=4 ;;\n  \
         *) exit 0 ;;\nesac\n",
        log = log.display(),
        state = state.display(),
        status = status,
        issue = ISSUE,
    )
}

fn plant_permissive(file: &str, actor: &str, status: &str) -> (Planted, std::path::PathBuf) {
    let planted = plant(&board(None), file, actor);
    let state = planted.dir.path().join("holder");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&state, actor).unwrap();
    let log = planted.dir.path().join("claimdag.log");
    ljos_cli::install_executable(
        &planted.dir.path().join("claimdag"),
        exits_zero_on_foreign_release(&log, &state, status),
    )
    .unwrap();
    (planted, state)
}

/// claimdag 0.10.0 would free this seat's bare-seat node for the caller's
/// actor and exit 0. The node is left in place, then released under the
/// bare actor. The snapshot is cleared and the sitting ends.
#[test]
fn finish_releases_the_bare_seat_when_claimdag_frees_a_foreign_actor() {
    let actor = ljos_cli::work_id(&format!("saddle:{ISSUE}"));
    let id = ljos_cli::work_id(ISSUE);
    let (planted, state) = plant_permissive(&released_snapshot("inky@main"), &actor, "claimed");
    let (ok, said, calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("sitting ended"),
        "a permissive release of the bare seat left the sitting: {said}"
    );
    assert!(
        !said.contains("took over"),
        "a permissive release of the bare seat was a takeover: {said}"
    );
    let (_, copy) = stored(&planted);
    assert!(
        copy.contains("* TODO") && !copy.contains(":CLAIMED_BY:"),
        "the released snapshot stayed claimed:\n{copy}"
    );
    assert!(
        !calls.contains(&format!("claim {id} --assignee {actor}")),
        "the bare seat was claimed again after a release that must not run:\n{calls}"
    );
    assert!(
        calls.contains(&format!("release {id} --actor {actor}")),
        "the restored bare seat was not released:\n{calls}"
    );
    assert_eq!(
        std::fs::read_to_string(&state).unwrap(),
        "",
        "the bare seat's node stayed claimed:\n{calls}"
    );
}

/// The same permissive release, with another seat holding the node.
/// That holder is left in place. The node is not released.
#[test]
fn finish_restores_another_seat_when_claimdag_frees_a_released_snapshot() {
    let actor = ljos_cli::work_id(&format!("inky@oldtag:{ISSUE}"));
    let id = ljos_cli::work_id(ISSUE);
    let (planted, state) = plant_permissive(&released_snapshot("inky@main"), &actor, "claimed");
    let (ok, said, calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("sitting ended"),
        "a permissive release of another seat left the sitting: {said}"
    );
    assert!(
        !said.contains("took over"),
        "a permissive release of another seat was a takeover: {said}"
    );
    let (_, copy) = stored(&planted);
    assert!(
        copy.contains("* TODO") && !copy.contains(":CLAIMED_BY:"),
        "the released snapshot stayed claimed:\n{copy}"
    );
    assert!(
        !calls.contains("claim ") && !calls.contains("release "),
        "another seat's node was released or claimed again:\n{calls}"
    );
    assert!(
        !calls.contains(&format!("release {id} --actor {actor}")),
        "another seat's restored node was released:\n{calls}"
    );
    assert_eq!(
        std::fs::read_to_string(&state).unwrap(),
        actor,
        "another seat's node was left released:\n{calls}"
    );
}

/// A later prop whose value is only whitespace names nobody. The snapshot
/// of another seat is not the holder. Finish clears it and leaves that
/// seat's graph actor.
#[test]
fn finish_clears_a_snapshot_when_a_later_prop_is_empty() {
    let actor = ljos_cli::work_id(&format!("inky@oldtag:{ISSUE}"));
    let payload = "CLAIMED_BY\n   ";
    let rec = format!("%% prop {}\n{payload}\n", payload.len());
    let file = format!(
        "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 12\n\
* STARTED [#C] older drawer\n:PROPERTIES:\n:ID:         {ISSUE}\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: inky@main\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n\n\
#+VISSUE_LEDGER_LOG:\n{rec}"
    );
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("sitting ended"),
        "an empty later prop left the sitting open: {said}"
    );
    assert!(
        !said.contains("stays claimed"),
        "the snapshot from before an empty prop was the holder: {said}"
    );
    assert!(
        !said.contains("took over"),
        "an empty prop over another seat was a takeover: {said}"
    );
    let (_, copy) = stored(&planted);
    assert!(
        !copy.contains("* STARTED") && !copy.contains(":CLAIMED_BY:"),
        "the foreign snapshot stayed claimed:\n{copy}"
    );
    let released_foreign = calls
        .lines()
        .any(|line| line.contains("release") && line.contains(&actor));
    assert!(
        !released_foreign,
        "another seat's graph node was released:\n{calls}"
    );
}

fn released_unparsed(who: &str, started: bool) -> String {
    let put = format!("CLAIMED_BY\n{who}");
    let prop = format!("%% prop {}\n{put}\n", put.len());
    let drop_by = format!("%% prop-del {}\nCLAIMED_BY\n", "CLAIMED_BY".len());
    let drop_at = format!("%% prop-del {}\nCLAIMED_AT\n", "CLAIMED_AT".len());
    let state = if started { "STARTED" } else { "TODO" };
    let from = if started { "TODO" } else { "BLOCKED" };
    format!(
        "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 16\n\
* {state} [#C] older drawer\n:PROPERTIES:\n:ID:         {ISSUE}\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: {who}\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"{state}\" from \"{from}\" [2026-10-11 Sun 05:00]\n:END:\n\n\
* TODO stray\n\n\
#+VISSUE_LEDGER_LOG:\n{prop}{drop_by}{drop_at}"
    )
}

/// The log has already released this seat's claim. A stray heading makes
/// the snapshot fail to parse. Finish still clears that claim, restores
/// TODO, and releases the older tag the graph holds.
#[test]
fn finish_clears_a_released_snapshot_when_the_snapshot_does_not_parse() {
    let actor = ljos_cli::work_id(&format!("saddle@oldtag:{ISSUE}"));
    let file = released_unparsed("saddle@oldtag", true);
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("took over from saddle@oldtag"),
        "the released tag was not handed back: {said}"
    );
    assert!(
        said.contains("sitting ended"),
        "a released unparsed snapshot left the sitting open: {said}"
    );
    assert!(
        !said.contains("stays claimed"),
        "a released snapshot was still a holder: {said}"
    );
    let (board_text, copy) = stored(&planted);
    assert!(
        board_text.contains("* TODO") && !board_text.contains(":CLAIMED_BY:"),
        "the unclaimed board was claimed:\n{board_text}"
    );
    assert!(
        !copy.contains("* STARTED") && !copy.contains(":CLAIMED_BY:"),
        "the released snapshot stayed claimed:\n{copy}"
    );
    assert!(
        copy.contains("* TODO stray"),
        "the stray heading was dropped:\n{copy}"
    );
    assert!(
        copy.contains("%% prop-del"),
        "the release records were dropped:\n{copy}"
    );
    let released = calls
        .lines()
        .any(|line| line.contains("release") && line.contains(&actor));
    assert!(released, "this seat's older tag was not released:\n{calls}");
}

/// The same released snapshot with no claim-graph node. The drawer is the
/// only claim, and the stray heading does not keep it.
#[test]
fn finish_clears_a_released_unparsed_snapshot_when_no_graph_holds_it() {
    let file = released_unparsed("saddle@oldtag", true);
    let planted = plant(&board(None), &file, "unused");
    let claimdag = planted.dir.path().join("claimdag");
    std::fs::remove_file(&claimdag).unwrap();
    ljos_cli::install_executable(&claimdag, NO_GRAPH).unwrap();
    let (ok, said, calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("sitting ended"),
        "a drawer-only released snapshot left the sitting open: {said}"
    );
    assert!(
        !said.contains("stays claimed"),
        "a released snapshot was still a holder: {said}"
    );
    assert!(
        !said.contains("is not claimed"),
        "a released snapshot was reported unclaimed before the clear: {said}"
    );
    let (_, copy) = stored(&planted);
    assert!(
        !copy.contains("* STARTED") && !copy.contains(":CLAIMED_BY:"),
        "the released snapshot stayed claimed:\n{copy}"
    );
    assert!(
        copy.contains("* TODO stray"),
        "the stray heading was dropped:\n{copy}"
    );
    assert!(
        !calls.contains("release"),
        "a missing graph was released:\n{calls}"
    );
}

/// The log released another seat's claim and the snapshot does not parse.
/// Finish clears the file, leaves that seat's actor, and does not take
/// the claim over.
#[test]
fn finish_clears_a_released_foreign_snapshot_when_it_does_not_parse() {
    let actor = ljos_cli::work_id(&format!("inky@oldtag:{ISSUE}"));
    let file = released_unparsed("inky@main", true);
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("sitting ended"),
        "a released foreign snapshot left the sitting open: {said}"
    );
    assert!(
        !said.contains("stays claimed"),
        "a released foreign snapshot was still a holder: {said}"
    );
    assert!(
        !said.contains("took over"),
        "a released foreign snapshot was a takeover: {said}"
    );
    let (_, copy) = stored(&planted);
    assert!(
        !copy.contains("* STARTED") && !copy.contains(":CLAIMED_BY:"),
        "the released snapshot stayed claimed:\n{copy}"
    );
    assert!(
        copy.contains("* TODO stray"),
        "the stray heading was dropped:\n{copy}"
    );
    let released_foreign = calls
        .lines()
        .any(|line| line.contains("release") && line.contains(&actor));
    assert!(
        !released_foreign,
        "another seat's graph node was released:\n{calls}"
    );
}

/// A released open snapshot does not parse. The heading was not STARTED,
/// so the state stays, and the line does not name the other seat.
#[test]
fn finish_clears_a_released_open_snapshot_when_it_does_not_parse() {
    let file = released_unparsed("inky@main", false);
    let planted = plant(&board(None), &file, "unused");
    let claimdag = planted.dir.path().join("claimdag");
    std::fs::remove_file(&claimdag).unwrap();
    ljos_cli::install_executable(&claimdag, NO_GRAPH).unwrap();
    let (ok, said, _calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("sitting ended"),
        "a released open snapshot left the sitting open: {said}"
    );
    assert!(
        !said.contains("took over"),
        "a released open snapshot was a takeover: {said}"
    );
    assert!(
        !said.contains("stays claimed"),
        "a released open snapshot was still a holder: {said}"
    );
    let (_, copy) = stored(&planted);
    assert!(
        copy.contains("* TODO [#C] older drawer") && !copy.contains(":CLAIMED_BY:"),
        "the open snapshot stayed claimed:\n{copy}"
    );
    assert!(
        copy.contains("* TODO stray"),
        "the stray heading was dropped:\n{copy}"
    );
}

fn released_unparsed_heading(who: &str, title: &str, logbook: &str) -> String {
    let put = format!("CLAIMED_BY\n{who}");
    let prop = format!("%% prop {}\n{put}\n", put.len());
    let drop_by = format!("%% prop-del {}\nCLAIMED_BY\n", "CLAIMED_BY".len());
    let drop_at = format!("%% prop-del {}\nCLAIMED_AT\n", "CLAIMED_AT".len());
    format!(
        "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 16\n\
* STARTED [#C] {title}\n:PROPERTIES:\n:ID:         {ISSUE}\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: {who}\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n{logbook}:END:\n\n\
* TODO stray\n\n\
#+VISSUE_LEDGER_LOG:\n{prop}{drop_by}{drop_at}"
    )
}

/// The log released this seat's claim, and a stray heading keeps the
/// snapshot from parsing. The newest logbook line is Org's padded form
/// and names BLOCKED. An older line names CANCELLED. Finish restores
/// BLOCKED, and the padded line stays as written.
#[test]
fn finish_restores_the_padded_logbook_state_when_a_released_snapshot_does_not_parse() {
    let actor = ljos_cli::work_id(&format!("saddle@oldtag:{ISSUE}"));
    let padded = "- State \"STARTED\"       from \"BLOCKED\"    [2026-10-11 Sun 05:00]\n";
    let older = "- State \"STARTED\" from \"CANCELLED\" [2026-10-10 Sat 05:00]\n";
    let file =
        released_unparsed_heading("saddle@oldtag", "older drawer", &format!("{padded}{older}"));
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("took over from saddle@oldtag"),
        "the released tag was not handed back: {said}"
    );
    assert!(
        said.contains("sitting ended"),
        "a padded logbook left the sitting open: {said}"
    );
    assert!(
        !said.contains("stays claimed"),
        "a released snapshot was still a holder: {said}"
    );
    let (_, copy) = stored(&planted);
    assert!(
        copy.contains("* BLOCKED [#C] older drawer"),
        "the padded logbook was not the restored state:\n{copy}"
    );
    assert!(
        !copy.contains("* TODO [#C]") && !copy.contains("* STARTED"),
        "the heading did not go back to BLOCKED:\n{copy}"
    );
    assert!(
        !copy.contains(":CLAIMED_BY:"),
        "the released snapshot kept the claim:\n{copy}"
    );
    assert!(
        copy.contains(padded) && copy.contains(older),
        "the logbook lines were rewritten:\n{copy}"
    );
    assert!(
        copy.contains("* TODO stray"),
        "the stray heading was dropped:\n{copy}"
    );
    assert!(
        copy.contains("%% prop-del") && !copy.contains("%% state"),
        "the ledger log was rewritten:\n{copy}"
    );
    let released = calls
        .lines()
        .any(|line| line.contains("release") && line.contains(&actor));
    assert!(released, "this seat's older tag was not released:\n{calls}");
}

/// The heading title quotes a state line out of CANCELLED. The logbook
/// names BLOCKED. A stray heading keeps the snapshot from parsing.
/// Finish restores BLOCKED from the logbook, not TODO from the title.
#[test]
fn finish_restores_the_logbook_state_when_the_title_quotes_a_state_line() {
    let actor = ljos_cli::work_id(&format!("saddle@oldtag:{ISSUE}"));
    let title = "State \"STARTED\" from \"CANCELLED\" in the name";
    let log_line = "- State \"STARTED\" from \"BLOCKED\" [2026-10-11 Sun 05:00]\n";
    let file = released_unparsed_heading("saddle@oldtag", title, log_line);
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, _) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("took over from saddle@oldtag"),
        "the released tag was not handed back: {said}"
    );
    assert!(
        said.contains("sitting ended"),
        "a quoted title left the sitting open: {said}"
    );
    let (_, copy) = stored(&planted);
    assert!(
        copy.contains(&format!("* BLOCKED [#C] {title}")),
        "the title hid the logbook state:\n{copy}"
    );
    assert!(
        !copy.contains("* TODO [#C]") && !copy.contains(":CLAIMED_BY:"),
        "the heading followed the title instead of the logbook:\n{copy}"
    );
    assert!(
        copy.contains(log_line),
        "the logbook line was rewritten:\n{copy}"
    );
    assert!(
        copy.contains("* TODO stray") && copy.contains("%% prop-del"),
        "the stray heading or the ledger log was dropped:\n{copy}"
    );
}

/// The same released snapshot, with `get` saying the other seat's node is
/// running. claimdag 0.10.0 would free that node and exit 0. The holder
/// is left in place, still running. The snapshot is still cleared.
#[test]
fn finish_restores_another_seats_running_node_on_a_released_snapshot() {
    let actor = ljos_cli::work_id(&format!("inky@oldtag:{ISSUE}"));
    let id = ljos_cli::work_id(ISSUE);
    let (planted, state) = plant_permissive(&released_snapshot("inky@main"), &actor, "running");
    let (ok, said, calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("sitting ended"),
        "a running release of another seat left the sitting: {said}"
    );
    assert!(
        !said.contains("took over"),
        "a running release of another seat was a takeover: {said}"
    );
    let (_, copy) = stored(&planted);
    assert!(
        copy.contains("* TODO") && !copy.contains(":CLAIMED_BY:"),
        "the released snapshot stayed claimed:\n{copy}"
    );
    assert!(
        !calls.contains("claim ") && !calls.contains("release "),
        "another seat's running node was released or claimed again:\n{calls}"
    );
    assert!(
        !calls.contains(&format!("release {id} --actor {actor}")),
        "another seat's running node was released:\n{calls}"
    );
    assert_eq!(
        std::fs::read_to_string(&state).unwrap(),
        actor,
        "another seat's running node was left released:\n{calls}"
    );
}

/// The stand-in clears the holder on `release` and exits 0.
/// `claim` fails with an unfinished dependency, which is what claimdag
/// 0.10.0 does in that case.
/// The tests that install this stand-in call neither command.
fn claim_cannot_restore(log: &Path, state: &Path, status: &str) -> String {
    format!(
        "#!/bin/sh\necho \"claimdag $*\" >> '{log}'\nstate='{state}'\n\
         cmd=\"$1\"\nid=\"$2\"\nshift 2\nactor=\n\
         while [ $# -gt 0 ]; do\n  case \"$1\" in\n    \
         --assignee|--actor) actor=$2; shift 2 ;;\n    *) shift ;;\n  \
         esac\ndone\ncase \"$cmd\" in\n  get)\n    \
         h=$(cat \"$state\" 2>/dev/null || true)\n    if [ -n \"$h\" ]; then\n      \
         echo \"$id {status} task unset gen=2 assignee=$h {issue}\"\n    else\n      \
         echo \"$id ready task unset gen=1 \
         assignee=00000000000000000000000000000000 {issue}\"\n    fi ;;\n  \
         release) : > \"$state\"; echo gen=3 ;;\n  \
         claim) echo 'claim: deps unsatisfied parent (ready)' >&2; exit 1 ;;\n  \
         *) exit 0 ;;\nesac\n",
        log = log.display(),
        state = state.display(),
        status = status,
        issue = ISSUE,
    )
}

fn plant_claim_fails(
    board_text: &str,
    file: &str,
    actor: &str,
    status: &str,
) -> (Planted, std::path::PathBuf) {
    let planted = plant(board_text, file, actor);
    let state = planted.dir.path().join("holder");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&state, actor).unwrap();
    let log = planted.dir.path().join("claimdag.log");
    ljos_cli::install_executable(
        &planted.dir.path().join("claimdag"),
        claim_cannot_restore(&log, &state, status),
    )
    .unwrap();
    (planted, state)
}

/// The board names another seat and the node is running.
/// Finish names that seat and leaves the holder on the node.
/// The release command stays uncalled, so the failing claim stays uncalled.
#[test]
fn finish_keeps_another_seat_when_the_restore_claim_fails() {
    let actor = ljos_cli::work_id(&format!("inky@oldtag:{ISSUE}"));
    let file = drawer("inky@main");
    let (planted, state) = plant_claim_fails(&board(Some("inky@main")), &file, &actor, "running");
    let (ok, said, calls) = finish(&planted);
    assert!(!ok, "{said}");
    assert!(
        said.contains("held by another (inky@main)")
            && said.contains("not by saddle@newtag")
            && said.contains("ljos send inky TEXT"),
        "a failed restore hid the other seat: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "a failed restore ended the sitting: {said}"
    );
    assert!(
        !said.contains("was not handed back"),
        "a failed restore replaced the holder: {said}"
    );
    assert!(
        !calls.contains("release ") && !calls.contains("claim "),
        "the node was released before the failing claim:\n{calls}"
    );
    assert_eq!(
        std::fs::read_to_string(&state).unwrap(),
        actor,
        "the other seat's node was left released:\n{calls}"
    );
    let (board_text, copy) = stored(&planted);
    assert!(
        board_text.contains("* STARTED") && board_text.contains(":CLAIMED_BY: inky@main"),
        "the board was rewritten:\n{board_text}"
    );
    assert!(
        copy.contains("* STARTED") && copy.contains(":CLAIMED_BY: inky@main"),
        "the issue file was rewritten:\n{copy}"
    );
}

/// The same running node, on a released snapshot. The snapshot is cleared
/// and the other seat's node stays running.
/// The release command stays uncalled.
#[test]
fn finish_clears_a_released_snapshot_when_the_restore_claim_fails() {
    let actor = ljos_cli::work_id(&format!("inky@oldtag:{ISSUE}"));
    let (planted, state) = plant_claim_fails(
        &board(None),
        &released_snapshot("inky@main"),
        &actor,
        "running",
    );
    let (ok, said, calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("sitting ended"),
        "a released snapshot stayed open when the restore claim would fail: {said}"
    );
    assert!(
        !said.contains("took over"),
        "a released snapshot was a takeover: {said}"
    );
    let (_, copy) = stored(&planted);
    assert!(
        copy.contains("* TODO") && !copy.contains(":CLAIMED_BY:"),
        "the released snapshot stayed claimed:\n{copy}"
    );
    assert!(
        !calls.contains("release ") && !calls.contains("claim "),
        "the node was released before the failing claim:\n{calls}"
    );
    assert_eq!(
        std::fs::read_to_string(&state).unwrap(),
        actor,
        "the other seat's node was left released:\n{calls}"
    );
}

/// An empty later prop is nobody, and a stray heading makes the snapshot
/// fail to parse. Finish still clears that snapshot and leaves the other
/// seat's graph actor.
#[test]
fn finish_clears_an_unparsed_snapshot_when_a_later_prop_is_empty() {
    let actor = ljos_cli::work_id(&format!("inky@oldtag:{ISSUE}"));
    let payload = "CLAIMED_BY\n   ";
    let rec = format!("%% prop {}\n{payload}\n", payload.len());
    let file = format!(
        "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 16\n\
* STARTED [#C] older drawer\n:PROPERTIES:\n:ID:         {ISSUE}\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: inky@main\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n\n\
* TODO stray\n\n\
#+VISSUE_LEDGER_LOG:\n{rec}"
    );
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("sitting ended"),
        "an empty prop on an unparsed snapshot left the sitting open: {said}"
    );
    assert!(
        !said.contains("stays claimed"),
        "an empty prop left the unparsed snapshot as the holder: {said}"
    );
    assert!(
        !said.contains("took over"),
        "an empty prop on an unparsed foreign snapshot was a takeover: {said}"
    );
    let (_, copy) = stored(&planted);
    assert!(
        !copy.contains("* STARTED") && !copy.contains(":CLAIMED_BY:"),
        "the unparsed snapshot stayed claimed:\n{copy}"
    );
    assert!(
        copy.contains("* TODO stray"),
        "the stray heading was dropped:\n{copy}"
    );
    assert!(
        copy.contains(&rec),
        "the empty prop record was rewritten:\n{copy}"
    );
    let released_foreign = calls
        .lines()
        .any(|line| line.contains("release") && line.contains(&actor));
    assert!(
        !released_foreign,
        "another seat's graph node was released:\n{calls}"
    );
}

/// The log released this seat's claim. The only claimed heading has no
/// `:ID:`, so the snapshot does not parse. Finish still restores the
/// state that heading's logbook names, and the ledger log stays.
#[test]
fn finish_restores_a_released_heading_that_has_no_id() {
    let actor = ljos_cli::work_id(&format!("saddle@oldtag:{ISSUE}"));
    let who = "saddle@oldtag";
    let log_line = "- State \"STARTED\" from \"BLOCKED\" [2026-10-11 Sun 05:00]\n";
    let put = format!("CLAIMED_BY\n{who}");
    let prop = format!("%% prop {}\n{put}\n", put.len());
    let drop_by = format!("%% prop-del {}\nCLAIMED_BY\n", "CLAIMED_BY".len());
    let drop_at = format!("%% prop-del {}\nCLAIMED_AT\n", "CLAIMED_AT".len());
    let file = format!(
        "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 16\n\
* STARTED [#C] older drawer\n:PROPERTIES:\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: {who}\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n{log_line}:END:\n\n\
* TODO stray\n\n\
#+VISSUE_LEDGER_LOG:\n{prop}{drop_by}{drop_at}"
    );
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, calls) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("took over from saddle@oldtag"),
        "the released tag was not handed back: {said}"
    );
    assert!(
        said.contains("sitting ended"),
        "a heading with no id left the sitting open: {said}"
    );
    assert!(
        !said.contains("stays claimed"),
        "a released snapshot was still a holder: {said}"
    );
    let (_, copy) = stored(&planted);
    assert!(
        copy.contains("* BLOCKED [#C] older drawer"),
        "the heading with no id stayed STARTED:\n{copy}"
    );
    assert!(
        !copy.contains("* STARTED") && !copy.contains(":CLAIMED_BY:") && !copy.contains(":ID:"),
        "the claim stayed, or an id was added:\n{copy}"
    );
    assert!(
        copy.contains(log_line) && copy.contains("* TODO stray"),
        "the logbook line or the stray heading was dropped:\n{copy}"
    );
    assert!(
        copy.contains("%% prop-del") && !copy.contains("%% state"),
        "the ledger log was rewritten:\n{copy}"
    );
    let released = calls
        .lines()
        .any(|line| line.contains("release") && line.contains(&actor));
    assert!(released, "this seat's older tag was not released:\n{calls}");
}

/// `get` says the node is finished. `release` refuses with that status.
fn finished_graph(log: &Path, actor: &str) -> String {
    finished_graph_status(log, actor, "done")
}

fn finished_graph_status(log: &Path, actor: &str, status: &str) -> String {
    format!(
        "#!/bin/sh\n\
         echo \"claimdag $*\" >> '{log}'\n\
         case \"$1\" in\n  \
         get) echo \"$2 {status} task unset gen=2 assignee={actor} {issue}\" ;;\n  \
         release) echo 'release: status {status}' >&2; exit 1 ;;\n  \
         *) exit 0 ;;\nesac\n",
        log = log.display(),
        actor = actor,
        issue = ISSUE,
        status = status,
    )
}

/// The board names another seat and the claim-graph node is already done.
/// Finish names that seat and does not say the sitting ended.
#[test]
fn finish_names_another_seat_when_the_graph_node_is_finished() {
    let actor = ljos_cli::work_id(&format!("inky@oldtag:{ISSUE}"));
    let planted = plant(&board(Some("inky@main")), &drawer("inky@main"), &actor);
    let log = planted.dir.path().join("claimdag.log");
    ljos_cli::install_executable(
        &planted.dir.path().join("claimdag"),
        finished_graph(&log, &actor),
    )
    .unwrap();
    let (ok, said, _) = finish(&planted);
    assert!(!ok, "{said}");
    assert!(
        said.contains("held by another (inky@main)")
            && said.contains("not by saddle@newtag")
            && said.contains("ljos send inky TEXT"),
        "a finished node hid the other seat: {said}"
    );
    assert!(
        !said.contains("sitting ended"),
        "a finished node ended the sitting: {said}"
    );
    let (board_text, copy) = stored(&planted);
    assert_eq!(board_text, planted.board, "the board was rewritten");
    assert_eq!(copy, planted.file, "the issue file was rewritten");
}

/// `failed` and `cancelled` are finished the same way `done` is.
/// Finish names the other seat and leaves both files.
#[test]
fn finish_names_another_seat_when_the_graph_node_is_failed_or_cancelled() {
    for status in ["failed", "cancelled"] {
        let actor = ljos_cli::work_id(&format!("inky@oldtag:{ISSUE}"));
        let planted = plant(&board(Some("inky@main")), &drawer("inky@main"), &actor);
        let log = planted.dir.path().join("claimdag.log");
        ljos_cli::install_executable(
            &planted.dir.path().join("claimdag"),
            finished_graph_status(&log, &actor, status),
        )
        .unwrap();
        let (ok, said, _) = finish(&planted);
        assert!(!ok, "{status}: {said}");
        assert!(
            said.contains("held by another (inky@main)") && !said.contains("sitting ended"),
            "{status} hid the other seat: {said}"
        );
        let (board_text, copy) = stored(&planted);
        assert_eq!(board_text, planted.board, "{status} rewrote the board");
        assert_eq!(copy, planted.file, "{status} rewrote the issue file");
    }
}

/// A finished node of another seat refuses before the lesson is filed.
/// The lesson text stays out of the output and out of the scratch home.
#[test]
fn finish_files_no_lesson_when_another_seat_holds_a_finished_node() {
    let actor = ljos_cli::work_id(&format!("inky@oldtag:{ISSUE}"));
    let planted = plant(&board(Some("inky@main")), &drawer("inky@main"), &actor);
    let log = planted.dir.path().join("claimdag.log");
    ljos_cli::install_executable(
        &planted.dir.path().join("claimdag"),
        finished_graph(&log, &actor),
    )
    .unwrap();
    let lesson = "keep the drawer claim on the finished node";
    let (ok, said, _) = ljos(
        &planted,
        &[
            "finish",
            ISSUE,
            "--assignee",
            "saddle@newtag",
            "--lesson",
            lesson,
        ],
    );
    assert!(!ok, "{said}");
    assert!(
        said.contains("held by another (inky@main)") && !said.contains("sitting ended"),
        "{said}"
    );
    assert!(
        !said.contains(lesson) && !said.contains("the lesson was not kept"),
        "the refusal filed a lesson: {said}"
    );
    assert!(
        !scratch_has(&planted.dir.path().join("home"), lesson),
        "the lesson text was stored under the scratch home"
    );
}

/// The log has already released another seat's snapshot, and the node is
/// done. Finish clears the snapshot and leaves the finished node.
#[test]
fn finish_clears_a_released_snapshot_when_the_graph_node_is_finished() {
    let actor = ljos_cli::work_id(&format!("inky@oldtag:{ISSUE}"));
    let planted = plant(&board(None), &released_snapshot("inky@main"), &actor);
    let log = planted.dir.path().join("claimdag.log");
    ljos_cli::install_executable(
        &planted.dir.path().join("claimdag"),
        finished_graph(&log, &actor),
    )
    .unwrap();
    let (ok, said, _) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("sitting ended"),
        "a released snapshot on a finished node left the sitting open: {said}"
    );
    assert!(
        !said.contains("took over") && !said.contains("held by another"),
        "a released snapshot on a finished node was a holder: {said}"
    );
    let (_, copy) = stored(&planted);
    assert!(
        copy.contains("* TODO") && !copy.contains(":CLAIMED_BY:"),
        "the released snapshot stayed claimed:\n{copy}"
    );
}

/// `ljos release` of a finished node clears that same snapshot and drops
/// the caller's hold file.
#[test]
fn release_clears_a_released_snapshot_when_the_graph_node_is_finished() {
    let foreign = ljos_cli::work_id(&format!("inky@oldtag:{ISSUE}"));
    let caller = ljos_cli::work_id(&format!("saddle@newtag:{ISSUE}"));
    let planted = plant(&board(None), &released_snapshot("inky@main"), &foreign);
    let log = planted.dir.path().join("claimdag.log");
    ljos_cli::install_executable(
        &planted.dir.path().join("claimdag"),
        finished_graph(&log, &foreign),
    )
    .unwrap();
    let hold_dir = planted.dir.path().join("run/ljos");
    std::fs::create_dir_all(&hold_dir).unwrap();
    let hold = hold_dir.join(format!("hold-{caller}"));
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        &hold,
        format!("saddle@newtag\nsaddle\n1\nljos\n2026-01-01T00:00:00Z\n{ISSUE}\n-\n"),
    )
    .unwrap();
    let (ok, said, _) = ljos(&planted, &["release", ISSUE, "--assignee", "saddle@newtag"]);
    assert!(ok, "{said}");
    let (_, copy) = stored(&planted);
    assert!(
        copy.contains("* TODO") && !copy.contains(":CLAIMED_BY:"),
        "release left the snapshot claimed:\n{copy}"
    );
    assert!(!hold.exists(), "the caller's hold stayed:\n{said}");
}

fn scratch_has(dir: &Path, needle: &str) -> bool {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(path) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&path) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if std::fs::read_to_string(&path)
                .ok()
                .is_some_and(|text| text.contains(needle))
            {
                return true;
            }
        }
    }
    false
}

/// The top logbook line has no timestamp, so it is not a flip. The next
/// line is `STARTED` from a terminal state. Finish restores TODO, and a
/// later `BLOCKED` line is not the state.
#[test]
fn finish_restores_todo_when_the_first_flip_has_a_terminal_from() {
    let actor = ljos_cli::work_id(&format!("saddle@oldtag:{ISSUE}"));
    let bare = "- started without a timestamp\n";
    let terminal = "- State \"STARTED\" from \"CANCELLED\" [2026-10-11 Sun 05:00]\n";
    let later = "- State \"STARTED\" from \"BLOCKED\" [2026-10-10 Sat 05:00]\n";
    let file = released_unparsed_heading(
        "saddle@oldtag",
        "older drawer",
        &format!("{bare}{terminal}{later}"),
    );
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, _) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("sitting ended"),
        "a terminal from left the sitting open: {said}"
    );
    let (_, copy) = stored(&planted);
    assert!(
        copy.contains("* TODO [#C] older drawer"),
        "a terminal from was not TODO:\n{copy}"
    );
    assert!(
        !copy.contains("* BLOCKED"),
        "a later logbook line replaced the first flip:\n{copy}"
    );
}

/// The log released this seat's claim. The heading has no id, and the
/// logbook line is Org's padded form naming BLOCKED. Finish restores
/// BLOCKED from that line.
#[test]
fn finish_restores_the_padded_state_of_a_heading_that_has_no_id() {
    let actor = ljos_cli::work_id(&format!("saddle@oldtag:{ISSUE}"));
    let who = "saddle@oldtag";
    let log_line = "- State \"STARTED\"       from \"BLOCKED\"    [2026-10-11 Sun 05:00]\n";
    let put = format!("CLAIMED_BY\n{who}");
    let prop = format!("%% prop {}\n{put}\n", put.len());
    let drop_by = format!("%% prop-del {}\nCLAIMED_BY\n", "CLAIMED_BY".len());
    let drop_at = format!("%% prop-del {}\nCLAIMED_AT\n", "CLAIMED_AT".len());
    let file = format!(
        "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 16\n\
* STARTED [#C] older drawer\n:PROPERTIES:\n:CREATED:    [2026-10-11 Sun]\n\
:CLAIMED_BY: {who}\n:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n{log_line}:END:\n\n\
* TODO stray\n\n\
#+VISSUE_LEDGER_LOG:\n{prop}{drop_by}{drop_at}"
    );
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, _) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("took over from saddle@oldtag"),
        "the released tag was not handed back: {said}"
    );
    assert!(
        said.contains("sitting ended"),
        "a padded line on a heading with no id left the sitting open: {said}"
    );
    let (_, copy) = stored(&planted);
    assert!(
        copy.contains("* BLOCKED [#C] older drawer"),
        "the padded line was not the restored state:\n{copy}"
    );
    assert!(
        !copy.contains("* TODO [#C]") && !copy.contains("* STARTED") && !copy.contains(":ID:"),
        "the heading followed a missing id instead of the logbook:\n{copy}"
    );
    assert!(
        copy.contains(log_line) && copy.contains("%% prop-del"),
        "the logbook line or the ledger log was rewritten:\n{copy}"
    );
}

/// The only logbook line is padded, and its previous state is DONE.
/// A terminal previous state restores TODO.
#[test]
fn finish_restores_todo_when_the_padded_from_is_terminal() {
    let actor = ljos_cli::work_id(&format!("saddle@oldtag:{ISSUE}"));
    let padded = "- State \"STARTED\"       from \"DONE\"    [2026-10-11 Sun 05:00]\n";
    let file = released_unparsed_heading("saddle@oldtag", "older drawer", padded);
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, _) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("sitting ended"),
        "a terminal padded from left the sitting open: {said}"
    );
    let (_, copy) = stored(&planted);
    assert!(
        copy.contains("* TODO [#C] older drawer"),
        "a terminal from was not TODO:\n{copy}"
    );
    assert!(
        !copy.contains("* DONE [#C]")
            && !copy.contains("* STARTED")
            && !copy.contains(":CLAIMED_BY:"),
        "the heading kept the terminal from:\n{copy}"
    );
    assert!(
        copy.contains(padded),
        "the padded line was rewritten:\n{copy}"
    );
}

/// The top logbook line has no timestamp. The next line names BLOCKED.
/// Finish restores BLOCKED.
#[test]
fn finish_skips_a_logbook_line_that_has_no_timestamp() {
    let actor = ljos_cli::work_id(&format!("saddle@oldtag:{ISSUE}"));
    let bare = "- State \"STARTED\" from \"CANCELLED\"\n";
    let real = "- State \"STARTED\" from \"BLOCKED\" [2026-10-11 Sun 05:00]\n";
    let file = released_unparsed_heading("saddle@oldtag", "older drawer", &format!("{bare}{real}"));
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, _) = finish(&planted);
    assert!(ok, "{said}");
    let (_, copy) = stored(&planted);
    assert!(
        copy.contains("* BLOCKED [#C] older drawer"),
        "a line with no timestamp hid the logbook state:\n{copy}"
    );
    assert!(
        !copy.contains("* TODO [#C]") && !copy.contains("* CANCELLED [#C]"),
        "the heading followed the line with no timestamp:\n{copy}"
    );
    assert!(
        copy.contains(bare) && copy.contains(real),
        "a logbook line was rewritten:\n{copy}"
    );
}

/// The only logbook line has no timestamp. The heading goes back to TODO.
#[test]
fn finish_restores_todo_when_every_logbook_line_lacks_a_timestamp() {
    let actor = ljos_cli::work_id(&format!("saddle@oldtag:{ISSUE}"));
    let bare = "- State \"STARTED\" from \"BLOCKED\"\n";
    let file = released_unparsed_heading("saddle@oldtag", "older drawer", bare);
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, _) = finish(&planted);
    assert!(ok, "{said}");
    let (_, copy) = stored(&planted);
    assert!(
        copy.contains("* TODO [#C] older drawer"),
        "a line with no timestamp restored BLOCKED:\n{copy}"
    );
    assert!(
        !copy.contains("* BLOCKED [#C]") && !copy.contains("* STARTED"),
        "the heading treated a bare line as a flip:\n{copy}"
    );
    assert!(copy.contains(bare), "the bare line was rewritten:\n{copy}");
}

/// The claimed heading carries another issue's id. Finish keeps that
/// heading's keyword and removes the claim lines. The ledger log stays
/// as written.
#[test]
fn finish_leaves_the_keyword_of_a_heading_that_carries_another_id() {
    let actor = ljos_cli::work_id(&format!("saddle@oldtag:{ISSUE}"));
    let who = "saddle@oldtag";
    let log_line = "- State \"STARTED\" from \"BLOCKED\" [2026-10-11 Sun 05:00]\n";
    let put = format!("CLAIMED_BY\n{who}");
    let prop = format!("%% prop {}\n{put}\n", put.len());
    let drop_by = format!("%% prop-del {}\nCLAIMED_BY\n", "CLAIMED_BY".len());
    let drop_at = format!("%% prop-del {}\nCLAIMED_AT\n", "CLAIMED_AT".len());
    let file = format!(
        "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 16\n\
* STARTED [#C] other issue\n:PROPERTIES:\n:ID:         proj-other\n\
:CREATED:    [2026-10-11 Sun]\n:CLAIMED_BY: {who}\n\
:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n:LOGBOOK:\n{log_line}:END:\n\n\
* TODO stray\n\n\
#+VISSUE_LEDGER_LOG:\n{prop}{drop_by}{drop_at}"
    );
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, _) = finish(&planted);
    assert!(ok, "{said}");
    let (_, copy) = stored(&planted);
    assert!(
        copy.contains("* STARTED [#C] other issue"),
        "another issue's keyword was rewritten:\n{copy}"
    );
    assert!(
        !copy.contains(":CLAIMED_BY:") && !copy.contains(":CLAIMED_AT:"),
        "claim lines stayed on the other heading:\n{copy}"
    );
    assert!(
        !copy.contains("* BLOCKED"),
        "another issue's heading followed its logbook:\n{copy}"
    );
    assert!(
        copy.contains(":ID:         proj-other") && copy.contains(log_line),
        "the other id or its logbook line was dropped:\n{copy}"
    );
    assert!(
        copy.contains("%% prop-del") && !copy.contains("%% state"),
        "the ledger log was rewritten:\n{copy}"
    );
}

fn released_logbook(logbook: &str, stray: bool) -> String {
    let who = "saddle@oldtag";
    let put = format!("CLAIMED_BY\n{who}");
    let prop = format!("%% prop {}\n{put}\n", put.len());
    let drop_by = format!("%% prop-del {}\nCLAIMED_BY\n", "CLAIMED_BY".len());
    let drop_at = format!("%% prop-del {}\nCLAIMED_AT\n", "CLAIMED_AT".len());
    let stray_line = if stray { "* TODO stray\n\n" } else { "" };
    format!(
        "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 16\n\
* STARTED [#C] older drawer\n:PROPERTIES:\n:ID:         {ISSUE}\n\
:CREATED:    [2026-10-11 Sun]\n:CLAIMED_BY: {who}\n\
:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n:LOGBOOK:\n{logbook}:END:\n\n\
{stray_line}#+VISSUE_LEDGER_LOG:\n{prop}{drop_by}{drop_at}"
    )
}

fn assert_restored_state(logbook: &str, stray: bool, keyword: &str) {
    let actor = ljos_cli::work_id(&format!("saddle@oldtag:{ISSUE}"));
    let file = released_logbook(logbook, stray);
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, _) = finish(&planted);
    assert!(ok, "{said}");
    let (_, copy) = stored(&planted);
    assert!(
        copy.contains(&format!("* {keyword} [#C] older drawer")),
        "the heading was not {keyword}:\n{copy}"
    );
    assert!(
        copy.contains(logbook),
        "the logbook bytes were rewritten:\n{copy}"
    );
}

/// A line with no timestamp is not the flip. The padded line after it
/// names BLOCKED. A file that parses and a file that does not both
/// restore that state, and both keep the logbook bytes.
#[test]
fn finish_restores_the_same_state_from_a_padded_logbook_parsed_or_not() {
    let bare = "- State \"STARTED\" from \"BLOCKED\"\n";
    let padded = "- State \"STARTED\"       from \"BLOCKED\"    [2026-10-11 Sun 05:00]\n";
    let older = "- State \"STARTED\" from \"CANCELLED\" [2026-10-10 Sat 05:00]\n";
    let logbook = format!("{bare}{padded}{older}");
    assert_restored_state(&logbook, false, "BLOCKED");
    assert_restored_state(&logbook, true, "BLOCKED");
}

fn released_site_claim(who: &str, heading: &str, stray: bool) -> String {
    let put = format!("CLAIMED_BY\n{who}");
    let prop = format!("%% prop {}\n{put}\n", put.len());
    let drop_by = format!("%% prop-del {}\nCLAIMED_BY\n", "CLAIMED_BY".len());
    let drop_at = format!("%% prop-del {}\nCLAIMED_AT\n", "CLAIMED_AT".len());
    let stray_line = if stray { "* TODO stray\n\n" } else { "" };
    format!(
        "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 16\n\
{heading}\n{stray_line}#+VISSUE_LEDGER_LOG:\n{prop}{drop_by}{drop_at}"
    )
}

fn finish_site_copy(file: &str) -> (bool, String, String) {
    let actor = ljos_cli::work_id(&format!("saddle@oldtag:{ISSUE}"));
    let planted = plant(&board(None), file, &actor);
    let (ok, said, _) = finish(&planted);
    let (_, copy) = stored(&planted);
    (ok, said, copy)
}

/// The first drawer-site logbook is a note. A second drawer, still at
/// the site, names BLOCKED. Both files restore BLOCKED.
#[test]
fn finish_reads_a_later_logbook_still_at_the_drawer_site() {
    let note = "- Note: \"kept\" [2026-10-11 Sun 04:00]\n";
    let padded = "  - State \"STARTED\"  from \"BLOCKED\" [2026-10-11 Sun 05:00]\n";
    let heading = format!(
        "* STARTED [#C] older drawer\n:PROPERTIES:\n:ID:         {ISSUE}\n\
:CREATED:    [2026-10-11 Sun]\n:CLAIMED_BY: saddle@oldtag\n\
:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n:LOGBOOK:\n{note}:END:\n\n\
:LOGBOOK:\n{padded}:END:\n"
    );
    for stray in [false, true] {
        let (ok, said, copy) =
            finish_site_copy(&released_site_claim("saddle@oldtag", &heading, stray));
        assert!(ok, "stray={stray}: {said}");
        assert!(
            copy.contains("* BLOCKED [#C] older drawer"),
            "stray={stray} stopped after the note:\n{copy}"
        );
        assert!(
            copy.contains(padded.trim()),
            "stray={stray} dropped the later drawer:\n{copy}"
        );
    }
}

/// The drawer-site logbook is a note. A later drawer in the body names
/// BLOCKED. The file that parses and the file that does not both restore
/// TODO. The body drawer is not the state before the claim.
#[test]
fn finish_ignores_a_body_drawer_when_a_released_snapshot_is_cleared() {
    let note = "- Note: \"kept\" [2026-10-11 Sun 04:00]\n";
    let body = "- State \"STARTED\" from \"BLOCKED\" [2026-10-11 Sun 05:00]\n";
    let heading = format!(
        "* STARTED [#C] older drawer\n:PROPERTIES:\n:ID:         {ISSUE}\n\
:CREATED:    [2026-10-11 Sun]\n:CLAIMED_BY: saddle@oldtag\n\
:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n:LOGBOOK:\n{note}:END:\n\n\
Example:\n:LOGBOOK:\n{body}:END:\n"
    );
    for stray in [false, true] {
        let file = released_site_claim("saddle@oldtag", &heading, stray);
        let actor = ljos_cli::work_id(&format!("saddle@oldtag:{ISSUE}"));
        let planted = plant(&board(None), &file, &actor);
        let (ok, said, _) = finish(&planted);
        assert!(ok, "stray={stray}: {said}");
        let (_, copy) = stored(&planted);
        assert!(
            copy.contains("* TODO [#C] older drawer"),
            "stray={stray} followed the body drawer:\n{copy}"
        );
        assert!(
            !copy.contains("* BLOCKED [#C]") && !copy.contains("* STARTED [#C]"),
            "stray={stray} kept a keyword from the body:\n{copy}"
        );
        assert!(
            copy.contains(body),
            "stray={stray} rewrote the body:\n{copy}"
        );
    }
}

/// The first logbook line is a note. A child heading then opens a drawer
/// before `:END:`, and that drawer names BLOCKED. The parent's state is
/// TODO. The child's line stays.
#[test]
fn finish_ignores_a_child_drawer_inside_an_unclosed_logbook() {
    let note = "- Note: \"kept\" [2026-10-11 Sun 04:00]\n";
    let child = "- State \"STARTED\" from \"BLOCKED\" [2026-10-11 Sun 05:00]\n";
    let heading = format!(
        "* STARTED [#C] older drawer\n:PROPERTIES:\n:ID:         {ISSUE}\n\
:CREATED:    [2026-10-11 Sun]\n:CLAIMED_BY: saddle@oldtag\n\
:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n:LOGBOOK:\n{note}\
** STARTED child\n:LOGBOOK:\n{child}:END:\n:END:\n"
    );
    for stray in [false, true] {
        let file = released_site_claim("saddle@oldtag", &heading, stray);
        let actor = ljos_cli::work_id(&format!("saddle@oldtag:{ISSUE}"));
        let planted = plant(&board(None), &file, &actor);
        let (ok, said, _) = finish(&planted);
        assert!(ok, "stray={stray}: {said}");
        let (_, copy) = stored(&planted);
        assert!(
            copy.contains("* TODO [#C] older drawer"),
            "stray={stray} followed the child drawer:\n{copy}"
        );
        assert!(
            copy.contains("** STARTED child"),
            "stray={stray} rewrote the child heading:\n{copy}"
        );
        assert!(
            !copy.contains("* BLOCKED [#C]"),
            "stray={stray} used the child's from state:\n{copy}"
        );
    }
}

/// The claimed heading has no id. A child heading has one. Finish restores
/// the parent's logbook state. The child's id stays.
#[test]
fn finish_restores_a_heading_with_no_id_when_a_child_has_one() {
    let log_line = "- State \"STARTED\" from \"BLOCKED\" [2026-10-11 Sun 05:00]\n";
    let heading = format!(
        "* STARTED [#C] older drawer\n:PROPERTIES:\n\
:CREATED:    [2026-10-11 Sun]\n:CLAIMED_BY: saddle@oldtag\n\
:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n:LOGBOOK:\n{log_line}:END:\n\n\
** TODO child\n:PROPERTIES:\n:ID:         child-1\n:END:\n"
    );
    let file = released_site_claim("saddle@oldtag", &heading, true);
    let (ok, said, copy) = finish_site_copy(&file);
    assert!(ok, "{said}");
    assert!(
        copy.contains("* BLOCKED [#C] older drawer"),
        "a child id left the parent STARTED:\n{copy}"
    );
    assert!(
        !copy.contains("* STARTED [#C]") && !copy.contains("* TODO [#C]"),
        "the parent did not follow its logbook:\n{copy}"
    );
    assert!(
        copy.contains(":ID:         child-1") && copy.contains(log_line),
        "the child id or the logbook line was dropped:\n{copy}"
    );
    assert!(
        !copy.contains(":CLAIMED_BY:"),
        "the released claim stayed:\n{copy}"
    );
}

/// The properties drawer names another issue. A child heading names this
/// issue. Finish keeps the other issue's keyword.
#[test]
fn finish_keeps_another_issues_keyword_when_a_child_names_this_issue() {
    let log_line = "- State \"STARTED\" from \"BLOCKED\" [2026-10-11 Sun 05:00]\n";
    let heading = format!(
        "* STARTED [#C] other issue\n:PROPERTIES:\n:ID:         proj-other\n\
:CREATED:    [2026-10-11 Sun]\n:CLAIMED_BY: saddle@oldtag\n\
:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n:LOGBOOK:\n{log_line}:END:\n\n\
** TODO child\n:PROPERTIES:\n:ID:         {ISSUE}\n:END:\n"
    );
    let file = released_site_claim("saddle@oldtag", &heading, true);
    let (ok, said, copy) = finish_site_copy(&file);
    assert!(ok, "{said}");
    assert!(
        copy.contains("* STARTED [#C] other issue"),
        "a child id rewrote the other heading:\n{copy}"
    );
    assert!(
        !copy.contains("* BLOCKED"),
        "the other heading followed its logbook:\n{copy}"
    );
    assert!(
        copy.contains(":ID:         proj-other") && copy.contains(&format!(":ID:         {ISSUE}")),
        "an id line was dropped:\n{copy}"
    );
    assert!(
        copy.contains("%% prop-del") && !copy.contains("%% state"),
        "the ledger log was rewritten:\n{copy}"
    );
}

/// The site claim is removed. A body line and a child drawer that look
/// like claims stay. The parent follows its drawer-site logbook.
#[test]
fn finish_keeps_a_body_claim_and_a_child_claim_when_the_site_claim_is_cleared() {
    let log_line = "- State \"STARTED\" from \"BLOCKED\" [2026-10-11 Sun 05:00]\n";
    let heading = format!(
        "* STARTED [#C] older drawer\n:PROPERTIES:\n:ID:         {ISSUE}\n\
:CREATED:    [2026-10-11 Sun]\n:CLAIMED_BY: saddle@oldtag\n\
:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n:LOGBOOK:\n{log_line}:END:\n\n\
Example:\n:CLAIMED_BY: body-seat\n\n\
** TODO child\n:PROPERTIES:\n:CLAIMED_BY: child-seat\n:END:\n"
    );
    let (ok, said, copy) = finish_site_copy(&released_site_claim("saddle@oldtag", &heading, true));
    assert!(ok, "{said}");
    assert!(
        copy.contains("* BLOCKED [#C] older drawer"),
        "the site logbook was ignored:\n{copy}"
    );
    assert!(
        !copy.contains(":CLAIMED_BY: saddle@oldtag") && !copy.contains(":CLAIMED_AT:"),
        "the site claim stayed:\n{copy}"
    );
    assert!(
        copy.contains(":CLAIMED_BY: body-seat") && copy.contains(":CLAIMED_BY: child-seat"),
        "a body or child claim was stripped:\n{copy}"
    );
    assert!(
        copy.contains("** TODO child"),
        "the child heading was rewritten:\n{copy}"
    );
}

/// The only claim-shaped line is in the body. The drawer site has no
/// claim. Finish leaves the heading and that line, and the sitting stays
/// open.
#[test]
fn finish_leaves_a_body_claim_line_when_the_drawer_site_has_none() {
    let note = "- Note: \"kept\" [2026-10-11 Sun 04:00]\n";
    let body = "- State \"STARTED\" from \"BLOCKED\" [2026-10-11 Sun 05:00]\n";
    let heading = format!(
        "* STARTED [#C] older drawer\n:PROPERTIES:\n:ID:         {ISSUE}\n\
:CREATED:    [2026-10-11 Sun]\n:END:\n:LOGBOOK:\n{note}:END:\n\n\
Example:\n:CLAIMED_BY: body-seat\n:LOGBOOK:\n{body}:END:\n"
    );
    let file = released_site_claim("saddle@oldtag", &heading, true);
    let actor = ljos_cli::work_id(&format!("saddle@oldtag:{ISSUE}"));
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, _) = finish(&planted);
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed") && !said.contains("sitting ended"),
        "a body claim cleared the snapshot: {said}"
    );
    let (_, copy) = stored(&planted);
    assert!(
        copy.contains("* STARTED [#C] older drawer") && copy.contains(":CLAIMED_BY: body-seat"),
        "a body claim was treated as the site claim:\n{copy}"
    );
    assert!(
        !copy.contains("* BLOCKED [#C]") && !copy.contains("* TODO [#C] older drawer"),
        "the body drawer named the state:\n{copy}"
    );
}

/// A source block quotes a headline and this issue's id. The real
/// heading has no id. Finish restores that heading and leaves the quote.
#[test]
fn finish_ignores_a_headline_inside_a_source_block() {
    let log_line = "- State \"STARTED\" from \"BLOCKED\" [2026-10-11 Sun 05:00]\n";
    let heading = format!(
        "#+BEGIN_SRC org\n* STARTED [#C] quoted\n:PROPERTIES:\n\
:ID:         {ISSUE}\n:END:\n#+END_SRC\n\
* STARTED [#C] older drawer\n:PROPERTIES:\n\
:CREATED:    [2026-10-11 Sun]\n:CLAIMED_BY: saddle@oldtag\n\
:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n:LOGBOOK:\n{log_line}:END:\n"
    );
    let (ok, said, copy) = finish_site_copy(&released_site_claim("saddle@oldtag", &heading, true));
    assert!(ok, "{said}");
    assert!(
        copy.contains("* BLOCKED [#C] older drawer"),
        "the quoted headline took the id:\n{copy}"
    );
    assert!(
        copy.contains("* STARTED [#C] quoted"),
        "the quoted headline was rewritten:\n{copy}"
    );
    assert!(
        !copy.contains(":CLAIMED_BY: saddle@oldtag"),
        "the site claim stayed:\n{copy}"
    );
}

/// A tab after the star is not a level-one headline. The properties that
/// follow that line stay in the body. The real heading, which has no id,
/// follows its own logbook.
#[test]
fn finish_does_not_split_the_heading_on_a_tab_after_the_star() {
    let real = "- State \"STARTED\" from \"BLOCKED\" [2026-10-11 Sun 05:00]\n";
    let later = "- State \"STARTED\" from \"LATER\" [2026-10-11 Sun 06:00]\n";
    let heading = format!(
        "* STARTED [#C] older drawer\n:PROPERTIES:\n\
:CREATED:    [2026-10-11 Sun]\n:CLAIMED_BY: saddle@oldtag\n\
:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n:LOGBOOK:\n{real}:END:\n\
*\tnot a headline\n:PROPERTIES:\n:ID:         {ISSUE}\n:END:\n\
:LOGBOOK:\n{later}:END:\n"
    );
    let (ok, said, copy) = finish_site_copy(&released_site_claim("saddle@oldtag", &heading, true));
    assert!(ok, "{said}");
    assert!(
        copy.contains("* BLOCKED [#C] older drawer"),
        "a tabbed star took the heading:\n{copy}"
    );
    assert!(
        copy.contains("*\tnot a headline"),
        "the tabbed line was rewritten:\n{copy}"
    );
    assert!(
        !copy.contains("* LATER"),
        "the later logbook was used:\n{copy}"
    );
}

/// `:ID+:` names this issue, and `:CLAIMED_BY+:` is the claim.
/// The clear removes the appended claim lines.
/// A heading with no id does not take the restore.
#[test]
fn finish_strips_an_appended_claim_property() {
    let decoy = "- State \"STARTED\" from \"CANCELLED\" [2026-10-11 Sun 04:00]\n";
    let real = "- State \"STARTED\" from \"BLOCKED\" [2026-10-11 Sun 05:00]\n";
    let heading = format!(
        "* STARTED [#C] decoy\n:PROPERTIES:\n\
:CREATED:    [2026-10-11 Sun]\n:CLAIMED_BY: saddle@oldtag\n:END:\n\
:LOGBOOK:\n{decoy}:END:\n\n\
* STARTED [#C] older drawer\n:PROPERTIES:\n:ID+:        {ISSUE}\n\
:CREATED:    [2026-10-11 Sun]\n:CLAIMED_BY+: saddle@oldtag\n\
:CLAIMED_AT+: [2026-10-11 Sun 05:00]\n:END:\n:LOGBOOK:\n{real}:END:\n"
    );
    let (ok, said, copy) = finish_site_copy(&released_site_claim("saddle@oldtag", &heading, true));
    assert!(ok, "{said}");
    assert!(
        copy.contains("* BLOCKED [#C] older drawer"),
        "the appended id was not this issue:\n{copy}"
    );
    assert!(
        copy.contains("* STARTED [#C] decoy"),
        "the heading with no id took the restore:\n{copy}"
    );
    assert!(
        copy.contains(":CLAIMED_BY: saddle@oldtag"),
        "the other heading's claim was stripped:\n{copy}"
    );
    assert!(
        !copy.contains(":CLAIMED_BY+") && !copy.contains(":CLAIMED_AT+"),
        "the appended claim stayed:\n{copy}"
    );
}

/// A closed logbook holds a headline-looking line, then the flip. The
/// flip is still the drawer-site state. The inner line is not a new heading.
#[test]
fn finish_reads_the_state_from_a_logbook_that_contains_a_headline() {
    let flip = "- State \"STARTED\" from \"BLOCKED\" [2026-10-11 Sun 05:00]\n";
    let heading = format!(
        "* STARTED [#C] older drawer\n:PROPERTIES:\n:ID:         {ISSUE}\n\
:CREATED:    [2026-10-11 Sun]\n:CLAIMED_BY: saddle@oldtag\n\
:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n:LOGBOOK:\n\
* STARTED inner\n{flip}:END:\n"
    );
    let (ok, said, copy) = finish_site_copy(&released_site_claim("saddle@oldtag", &heading, true));
    assert!(ok, "{said}");
    assert!(
        copy.contains("* BLOCKED [#C] older drawer"),
        "a headline inside the logbook hid the flip:\n{copy}"
    );
    assert!(
        copy.contains("* STARTED inner"),
        "the inner line was rewritten:\n{copy}"
    );
}

/// An unclosed properties drawer holds a headline, then another claim,
/// then `:END:`. The clear removes both claim lines. The logbook after
/// that `:END:` is still the drawer-site state.
#[test]
fn finish_clears_a_claim_past_a_headline_in_an_unclosed_drawer() {
    let flip = "- State \"STARTED\" from \"BLOCKED\" [2026-10-11 Sun 05:00]\n";
    let heading = format!(
        "* STARTED [#C] older drawer\n:PROPERTIES:\n:ID:         {ISSUE}\n\
:CLAIMED_BY: saddle@oldtag\n* STARTED inner\n:CLAIMED_BY: saddle@oldtag\n\
:END:\n:LOGBOOK:\n{flip}:END:\n"
    );
    let (ok, said, copy) = finish_site_copy(&released_site_claim("saddle@oldtag", &heading, true));
    assert!(ok, "{said}");
    assert!(
        copy.contains("* BLOCKED [#C] older drawer"),
        "the span ended at the inner headline:\n{copy}"
    );
    assert!(
        copy.contains("* STARTED inner"),
        "the inner headline was rewritten:\n{copy}"
    );
    assert!(
        !copy.contains(":CLAIMED_BY:"),
        "a claim past the inner headline stayed:\n{copy}"
    );
}

/// A planning line sits between the heading and an indented drawer.
/// The drawer name is lowercase. Finish still reads that logbook.
#[test]
fn finish_reads_an_indented_drawer_after_a_planning_line() {
    let log_line = "- State \"STARTED\" from \"BLOCKED\" [2026-10-11 Sun 05:00]\n";
    let heading = format!(
        "* STARTED [#C] older drawer\nDEADLINE: <2026-10-12 Mon>\n\
  :properties:\n  :ID:         {ISSUE}\n  :CREATED:    [2026-10-11 Sun]\n\
  :CLAIMED_BY: saddle@oldtag\n  :CLAIMED_AT: [2026-10-11 Sun 05:00]\n  :end:\n\
  :logbook:\n{log_line}  :end:\n"
    );
    for stray in [false, true] {
        let (ok, said, copy) =
            finish_site_copy(&released_site_claim("saddle@oldtag", &heading, stray));
        assert!(ok, "stray={stray}: {said}");
        assert!(
            copy.contains("* BLOCKED [#C] older drawer"),
            "stray={stray} stopped at the planning line:\n{copy}"
        );
    }
}

/// The site claim is gone. A body line still looks like a claim.
/// The next finish does not say that body line was cleared, and the
/// line stays in the file.
#[test]
fn finish_does_not_clear_a_body_claim_on_the_next_finish() {
    let log_line = "- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n";
    let heading = format!(
        "* STARTED [#C] older drawer\n:PROPERTIES:\n:ID:         {ISSUE}\n\
:CREATED:    [2026-10-11 Sun]\n:CLAIMED_BY: saddle@oldtag\n:END:\n\
:CLAIMED_BY: pebble@main\n:LOGBOOK:\n{log_line}:END:\n"
    );
    let file = released_site_claim("saddle@oldtag", &heading, true);
    let actor = ljos_cli::work_id(&format!("saddle@oldtag:{ISSUE}"));
    let planted = plant(&board(None), &file, &actor);
    let (ok, said, _) = finish(&planted);
    assert!(ok, "{said}");
    let (_, copy) = stored(&planted);
    assert!(
        copy.contains(":CLAIMED_BY: pebble@main") && !copy.contains(":CLAIMED_BY: saddle@oldtag"),
        "the first finish did not leave the body line:\n{copy}"
    );
    let (_again, said2, _) = finish(&planted);
    assert!(
        !said2.contains("no longer claimed by pebble@main"),
        "the next finish cleared the body line: {said2}"
    );
    let (_, copy2) = stored(&planted);
    assert!(
        copy2.contains(":CLAIMED_BY: pebble@main"),
        "the next finish stripped the body line:\n{copy2}"
    );
}

/// The properties drawer has no id. A body line names another issue.
/// Finish still restores the heading from its drawer-site logbook.
#[test]
fn finish_restores_a_heading_with_no_id_when_the_body_names_another() {
    let log_line = "- State \"STARTED\" from \"BLOCKED\" [2026-10-11 Sun 05:00]\n";
    let heading = format!(
        "* STARTED [#C] older drawer\n:PROPERTIES:\n\
:CREATED:    [2026-10-11 Sun]\n:CLAIMED_BY: saddle@oldtag\n\
:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n:LOGBOOK:\n{log_line}:END:\n\n\
The id sits in the body:\n:ID:         proj-other\n"
    );
    let (ok, said, copy) = finish_site_copy(&released_site_claim("saddle@oldtag", &heading, true));
    assert!(ok, "{said}");
    assert!(
        copy.contains("* BLOCKED [#C] older drawer"),
        "a body id left the parent STARTED:\n{copy}"
    );
    assert!(
        copy.contains(":ID:         proj-other"),
        "the body id was dropped:\n{copy}"
    );
    assert!(
        !copy.contains(":CLAIMED_BY:"),
        "the released claim stayed:\n{copy}"
    );
}

/// The properties drawer names another issue. A body line names this
/// issue. Finish keeps the other issue's keyword and strips its claim.
#[test]
fn finish_keeps_another_issues_keyword_when_the_body_names_this_issue() {
    let log_line = "- State \"STARTED\" from \"BLOCKED\" [2026-10-11 Sun 05:00]\n";
    let heading = format!(
        "* STARTED [#C] other issue\n:PROPERTIES:\n:ID:         proj-other\n\
:CREATED:    [2026-10-11 Sun]\n:CLAIMED_BY: saddle@oldtag\n\
:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n:LOGBOOK:\n{log_line}:END:\n\n\
The id sits in the body:\n:ID:         {ISSUE}\n"
    );
    let (ok, said, copy) = finish_site_copy(&released_site_claim("saddle@oldtag", &heading, true));
    assert!(ok, "{said}");
    assert!(
        copy.contains("* STARTED [#C] other issue"),
        "a body id rewrote the other heading:\n{copy}"
    );
    assert!(
        !copy.contains("* BLOCKED"),
        "the other heading followed its logbook:\n{copy}"
    );
    assert!(
        copy.contains(&format!(":ID:         {ISSUE}")),
        "the body id was dropped:\n{copy}"
    );
    assert!(
        !copy.contains(":CLAIMED_BY:") && !copy.contains(":CLAIMED_AT:"),
        "claim lines stayed on the other heading:\n{copy}"
    );
}

/// Another issue's heading loses its drawer-site claim and keeps its
/// keyword. A claim on that heading's child stays. The ledger log stays.
#[test]
fn finish_keeps_a_child_claim_when_another_issues_heading_loses_its_lines() {
    let log_line = "- State \"STARTED\" from \"BLOCKED\" [2026-10-11 Sun 05:00]\n";
    let heading = format!(
        "* STARTED [#C] other issue\n:PROPERTIES:\n:ID:         proj-other\n\
:CREATED:    [2026-10-11 Sun]\n:CLAIMED_BY: saddle@oldtag\n\
:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n:LOGBOOK:\n{log_line}:END:\n\n\
** TODO child\n:PROPERTIES:\n:CLAIMED_BY: inky@child\n\
:CLAIMED_AT: [2026-10-11 Sun 06:00]\n:END:\n"
    );
    let (ok, said, copy) = finish_site_copy(&released_site_claim("saddle@oldtag", &heading, true));
    assert!(ok, "{said}");
    assert!(
        copy.contains("* STARTED [#C] other issue"),
        "another issue's keyword was rewritten:\n{copy}"
    );
    assert!(
        !copy.contains(":CLAIMED_BY: saddle@oldtag")
            && !copy.contains(":CLAIMED_AT: [2026-10-11 Sun 05:00]"),
        "the other heading kept its claim lines:\n{copy}"
    );
    assert!(
        copy.contains(":CLAIMED_BY: inky@child")
            && copy.contains(":CLAIMED_AT: [2026-10-11 Sun 06:00]"),
        "the child claim was stripped:\n{copy}"
    );
    assert!(
        copy.contains("%% prop-del") && !copy.contains("%% state"),
        "the ledger log was rewritten:\n{copy}"
    );
}

fn live_other_graph(log: &Path, actor: &str) -> String {
    format!(
        "#!/bin/sh\n\
         echo \"claimdag $*\" >> '{log}'\n\
         case \"$1\" in\n  \
         get) echo \"$2 claimed task unset gen=9 assignee={actor} {issue}\" ;;\n  \
         release) echo 'release: not assignee' >&2; exit 1 ;;\n  \
         *) exit 0 ;;\nesac\n",
        log = log.display(),
        actor = actor,
        issue = ISSUE,
    )
}

/// The node is still claimed. The tracker names another seat and `--gen`
/// does not match. Finish reports the stale generation and does not end
/// the sitting. The early get is one call. The generation check after
/// the lesson asks again, so more than one get means this call left that
/// report to the later check.
#[test]
fn finish_reaches_the_later_check_when_a_live_foreign_node_has_a_stale_generation() {
    let actor = ljos_cli::work_id(&format!("inky@oldtag:{ISSUE}"));
    let planted = plant(&board(Some("inky@main")), &drawer("inky@main"), &actor);
    let log = planted.dir.path().join("claimdag.log");
    ljos_cli::install_executable(
        &planted.dir.path().join("claimdag"),
        live_other_graph(&log, &actor),
    )
    .unwrap();
    let lesson = "keep the lesson when the live generation differs";
    let (ok, said, calls) = ljos(
        &planted,
        &[
            "finish",
            ISSUE,
            "--assignee",
            "saddle@newtag",
            "--gen",
            "2",
            "--lesson",
            lesson,
        ],
    );
    assert!(!ok, "{said}");
    assert!(
        said.contains("generation 2 is stale") && said.contains("the live generation is 9"),
        "{said}"
    );
    assert!(!said.contains("sitting ended"), "{said}");
    assert!(
        calls.lines().filter(|line| line.contains(" get ")).count() > 1,
        "the early check reported the stale generation:\n{calls}\n{said}"
    );
    assert!(
        !calls.contains("release"),
        "a live node was released:\n{calls}"
    );
    assert!(
        !said.contains(lesson),
        "the stale line printed the lesson: {said}"
    );
    let (board_text, copy) = stored(&planted);
    assert_eq!(board_text, planted.board, "a live node rewrote the board");
    assert_eq!(copy, planted.file, "a live node rewrote the issue file");
}

/// The node is already done. The tracker names another seat and `--gen`
/// does not match. The stale generation is reported on the early get,
/// before the lesson, and the sitting stays open.
#[test]
fn finish_reports_a_stale_generation_before_the_lesson_when_the_foreign_node_is_finished() {
    let actor = ljos_cli::work_id(&format!("inky@oldtag:{ISSUE}"));
    let planted = plant(&board(Some("inky@main")), &drawer("inky@main"), &actor);
    let log = planted.dir.path().join("claimdag.log");
    ljos_cli::install_executable(
        &planted.dir.path().join("claimdag"),
        finished_graph(&log, &actor),
    )
    .unwrap();
    let lesson = "keep the lesson when the finished generation differs";
    let (ok, said, calls) = ljos(
        &planted,
        &[
            "finish",
            ISSUE,
            "--assignee",
            "saddle@newtag",
            "--gen",
            "9",
            "--lesson",
            lesson,
        ],
    );
    assert!(!ok, "{said}");
    assert!(
        said.contains("generation 9 is stale") && said.contains("the live generation is 2"),
        "{said}"
    );
    assert!(!said.contains("sitting ended"), "{said}");
    assert_eq!(
        calls.lines().filter(|line| line.contains(" get ")).count(),
        1,
        "a finished node left the stale generation until later:\n{calls}\n{said}"
    );
    assert!(
        !calls.contains("release"),
        "a finished node was released:\n{calls}"
    );
    let (board_text, copy) = stored(&planted);
    assert_eq!(
        board_text, planted.board,
        "a finished node rewrote the board"
    );
    assert_eq!(copy, planted.file, "a finished node rewrote the issue file");
}

/// The first `get` fails. Later reads say the node is done, and `release`
/// answers `status done`. Finish must not say the sitting ended.
fn first_get_fails_then(log: &Path, count: &Path, actor: &str, status: &str) -> String {
    format!(
        "#!/bin/sh\n\
         echo \"claimdag $*\" >> '{log}'\n\
         n=0\n\
         if [ -f '{count}' ]; then n=$(cat '{count}'); fi\n\
         n=$((n+1))\n\
         echo \"$n\" > '{count}'\n\
         case \"$1\" in\n  \
         get)\n    \
         if [ \"$n\" -eq 1 ]; then echo locked >&2; exit 1; fi\n    \
         echo \"$2 {status} task unset gen=2 assignee={actor} {issue}\" ;;\n  \
         release) echo 'release: status done' >&2; exit 1 ;;\n  \
         *) exit 0 ;;\nesac\n",
        log = log.display(),
        count = count.display(),
        actor = actor,
        issue = ISSUE,
        status = status,
    )
}

#[test]
fn finish_names_the_seat_when_the_first_get_fails_and_the_node_is_finished() {
    let actor = ljos_cli::work_id(&format!("inky@oldtag:{ISSUE}"));
    let planted = plant(&board(Some("inky@main")), &drawer("inky@main"), &actor);
    let log = planted.dir.path().join("claimdag.log");
    let count = planted.dir.path().join("gets");
    ljos_cli::install_executable(
        &planted.dir.path().join("claimdag"),
        first_get_fails_then(&log, &count, &actor, "done"),
    )
    .unwrap();
    let (ok, said, calls) = finish(&planted);
    assert!(!ok, "{said}");
    assert!(
        said.contains("held by another (inky@main)") && !said.contains("sitting ended"),
        "{said}"
    );
    assert!(
        calls.contains("release")
            && calls.lines().filter(|line| line.contains(" get ")).count() > 1,
        "a failed get refused before release saw the finished node:\n{calls}"
    );
    let (board_text, copy) = stored(&planted);
    assert_eq!(board_text, planted.board, "the board was rewritten");
    assert_eq!(copy, planted.file, "the issue file was rewritten");
}

/// The same failed first `get`, with a lesson. The lesson step runs before
/// release sees the finished node, and release still names the other seat.
#[test]
fn finish_names_the_seat_after_the_lesson_step_when_the_first_get_fails() {
    let actor = ljos_cli::work_id(&format!("inky@oldtag:{ISSUE}"));
    let planted = plant(&board(Some("inky@main")), &drawer("inky@main"), &actor);
    let log = planted.dir.path().join("claimdag.log");
    let count = planted.dir.path().join("gets");
    ljos_cli::install_executable(
        &planted.dir.path().join("claimdag"),
        first_get_fails_then(&log, &count, &actor, "done"),
    )
    .unwrap();
    let (ok, said, calls) = ljos(
        &planted,
        &[
            "finish",
            ISSUE,
            "--assignee",
            "saddle@newtag",
            "--lesson",
            "a failed first get still reaches the finished refusal",
        ],
    );
    assert!(!ok, "{said}");
    assert!(
        said.contains("held by another (inky@main)") && !said.contains("sitting ended"),
        "{said}"
    );
    assert!(
        calls.contains("release")
            && calls.lines().filter(|line| line.contains(" get ")).count() > 1,
        "a failed get refused before release saw the finished node:\n{calls}"
    );
    let (board_text, copy) = stored(&planted);
    assert_eq!(board_text, planted.board, "the board was rewritten");
    assert_eq!(copy, planted.file, "the issue file was rewritten");
}

/// The first `get` fails and a later `get` says the node is still claimed.
/// Finish keeps the live path: more than one get, no release, and the
/// other seat is named.
#[test]
fn finish_keeps_the_live_path_when_the_first_get_fails() {
    let actor = ljos_cli::work_id(&format!("inky@oldtag:{ISSUE}"));
    let planted = plant(&board(Some("inky@main")), &drawer("inky@main"), &actor);
    let log = planted.dir.path().join("claimdag.log");
    let count = planted.dir.path().join("gets");
    ljos_cli::install_executable(
        &planted.dir.path().join("claimdag"),
        first_get_fails_then(&log, &count, &actor, "claimed"),
    )
    .unwrap();
    let (ok, said, calls) = finish(&planted);
    assert!(!ok, "{said}");
    assert!(
        said.contains("held by another (inky@main)")
            && said.contains("not by saddle@newtag")
            && !said.contains("sitting ended")
            && !said.contains("was not handed back"),
        "{said}"
    );
    assert!(
        calls.lines().filter(|line| line.contains(" get ")).count() > 1,
        "a failed get on a live node refused early:\n{calls}"
    );
    assert!(
        !calls.contains(" release"),
        "a live node was released:\n{calls}"
    );
    let (board_text, copy) = stored(&planted);
    assert_eq!(board_text, planted.board, "a live node rewrote the board");
    assert_eq!(copy, planted.file, "a live node rewrote the issue file");
}

/// The log released another seat's snapshot and the node is already done.
/// The issues directory cannot be written, so the snapshot cannot be
/// cleared. Finish and release name the claim the file still shows.
/// The sitting stays open.
#[test]
fn finish_and_release_name_the_snapshot_when_a_finished_clear_cannot_be_written() {
    for finish_cmd in [true, false] {
        let foreign = ljos_cli::work_id(&format!("inky@oldtag:{ISSUE}"));
        let caller = ljos_cli::work_id(&format!("saddle@newtag:{ISSUE}"));
        let planted = plant(&board(None), &released_snapshot("inky@main"), &foreign);
        let log = planted.dir.path().join("claimdag.log");
        ljos_cli::install_executable(
            &planted.dir.path().join("claimdag"),
            finished_graph(&log, &foreign),
        )
        .unwrap();
        let hold_dir = planted.dir.path().join("run/ljos");
        std::fs::create_dir_all(&hold_dir).unwrap();
        let hold = hold_dir.join(format!("hold-{caller}"));
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            &hold,
            format!("saddle@newtag\nsaddle\n1\nljos\n2026-01-01T00:00:00Z\n{ISSUE}\n-\n"),
        )
        .unwrap();
        let issues = planted.dir.path().join("tracker/Software/proj/issues");
        ljos_cli::change_mode(&issues, 0o555).unwrap();
        let args: &[&str] = if finish_cmd {
            &["finish", ISSUE, "--assignee", "saddle@newtag"]
        } else {
            &["release", ISSUE, "--assignee", "saddle@newtag"]
        };
        let (ok, said, calls) = ljos_at(&planted, args, true);
        let _ = ljos_cli::change_mode(&issues, 0o755);
        let which = if finish_cmd { "finish" } else { "release" };
        assert!(ok, "{which}: {said}");
        assert!(
            said.contains("stays claimed by inky@main"),
            "{which} named someone other than the snapshot: {said}"
        );
        assert!(
            !said.contains("saddle@newtag") && !said.contains("sitting ended"),
            "{which} ended the sitting or named the caller: {said}"
        );
        let (board_text, copy) = stored(&planted);
        assert_eq!(board_text, planted.board, "{which} rewrote the board");
        assert_eq!(copy, planted.file, "{which} cleared the snapshot");
        assert!(
            !calls.contains(&format!("--actor {foreign}")) && !calls.contains("claim "),
            "{which} released or claimed the finished node:\n{calls}"
        );
    }
}

/// The snapshot does not parse. A preamble line names the caller, and the
/// drawer site names another seat. A failed clear names the site claim.
#[test]
fn finish_names_the_drawer_site_claim_when_a_finished_clear_cannot_be_written() {
    let foreign = ljos_cli::work_id(&format!("inky@oldtag:{ISSUE}"));
    let who = "inky@main";
    let put = format!("CLAIMED_BY\n{who}");
    let prop = format!("%% prop {}\n{put}\n", put.len());
    let drop_by = format!("%% prop-del {}\nCLAIMED_BY\n", "CLAIMED_BY".len());
    let drop_at = format!("%% prop-del {}\nCLAIMED_AT\n", "CLAIMED_AT".len());
    let file = format!(
        "#+TITLE: proj issues\n#+VISSUE: 1\n#+CATEGORY: proj\n\
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
:CLAIMED_BY: saddle@newtag\n\n\
#+VISSUE_LEDGER:\n#+VISSUE_LINES: 1 16\n\
* STARTED [#C] older drawer\n:PROPERTIES:\n:ID:         {ISSUE}\n\
:CREATED:    [2026-10-11 Sun]\n:CLAIMED_BY: {who}\n\
:CLAIMED_AT: [2026-10-11 Sun 05:00]\n:END:\n\
:LOGBOOK:\n- State \"STARTED\" from \"TODO\" [2026-10-11 Sun 05:00]\n:END:\n\n\
* TODO stray\n\n\
#+VISSUE_LEDGER_LOG:\n{prop}{drop_by}{drop_at}"
    );
    let planted = plant(&board(None), &file, &foreign);
    let log = planted.dir.path().join("claimdag.log");
    ljos_cli::install_executable(
        &planted.dir.path().join("claimdag"),
        finished_graph(&log, &foreign),
    )
    .unwrap();
    let issues = planted.dir.path().join("tracker/Software/proj/issues");
    ljos_cli::change_mode(&issues, 0o555).unwrap();
    let (ok, said, _) = ljos_at(
        &planted,
        &["finish", ISSUE, "--assignee", "saddle@newtag"],
        true,
    );
    let _ = ljos_cli::change_mode(&issues, 0o755);
    assert!(ok, "{said}");
    assert!(
        said.contains("stays claimed by inky@main") && !said.contains("saddle@newtag"),
        "a preamble claim named the caller: {said}"
    );
    assert!(!said.contains("sitting ended"), "{said}");
    let (_, copy) = stored(&planted);
    assert_eq!(copy, planted.file, "a failed clear rewrote the issue file");
}
