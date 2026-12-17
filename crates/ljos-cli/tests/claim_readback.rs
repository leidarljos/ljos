//! A `vissue claim` that writes the ticket and then sleeps past the wait is
//! one claim. The sitting reads the ticket back, leaves no pending file,
//! and `ljos finish` does not write a second `Claimed by` line.
//!
//! A claim that never writes ends with
//! `tracker did not answer after 1 retry`
//! under `LJOS_TRACKER_VERB_WAIT=4`, and leaves the ticket unclaimed.

ljos_test_boot::harness!();

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

fn script(dir: &Path, name: &str, body: &str) {
    ljos_cli::install_executable(&dir.join(name), body).unwrap();
}

struct Board {
    dir: tempfile::TempDir,
    root: PathBuf,
    home: PathBuf,
    run: PathBuf,
    issue: String,
    log: PathBuf,
}

fn vissue_script(root: &Path, claim_arm: &str) -> String {
    format!(
        "#!/bin/sh\ncase \"$1\" in\n  identity)\n    printf '%s\\n' 'vissue test' 'root={root}' 'prefix=Software' ;;\n  claim)\n    {claim_arm}\n    ;;\n  *) exit 0 ;;\nesac\n",
        root = root.display(),
    )
}

impl Board {
    fn new(claim_arm: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("tracker");
        let home = dir.path().join("home");
        let run = dir.path().join("run");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&run).unwrap();
        let layout = vissue_core::Layout::new(&root, "Software");
        std::fs::create_dir_all(layout.projects_dir()).unwrap();
        vissue_core::ops::create(&layout, "probe", "wait for the writer", Default::default())
            .unwrap();
        let issue =
            vissue_core::IssueDoc::parse_file("probe", &layout.project_issues_path("probe"))
                .unwrap()
                .headings[0]
                .id
                .clone();
        let log = dir.path().join("claims");
        script(dir.path(), "vissue", &vissue_script(&root, claim_arm));
        script(
            dir.path(),
            "claimdag",
            "#!/bin/sh\ncase \"$1\" in\n  get) echo 'not found' >&2; exit 1 ;;\n  list) echo '[]' ;;\n  *) echo 'gen=1' ;;\nesac\n",
        );
        script(dir.path(), "deedar", "#!/bin/sh\necho head\n");
        Self {
            dir,
            root,
            home,
            run,
            issue,
            log,
        }
    }

    fn issue_path(&self) -> PathBuf {
        self.root.join("Software/probe/issues.org")
    }

    fn pending(&self) -> PathBuf {
        self.run
            .join("ljos")
            .join("claim-pending")
            .join(&self.issue)
    }

    fn org(&self) -> String {
        std::fs::read_to_string(self.issue_path()).unwrap_or_default()
    }

    fn claims(&self) -> usize {
        self.log_lines("claim")
    }

    fn log_lines(&self, word: &str) -> usize {
        std::fs::read_to_string(&self.log)
            .unwrap_or_default()
            .lines()
            .filter(|line| *line == word)
            .count()
    }

    fn set_vissue(&self, body: &str) {
        script(self.dir.path(), "vissue", body);
    }

    fn ljos(&self, args: &[&str]) -> (Output, Duration) {
        self.ljos_env(args, &[])
    }

    fn ljos_env(&self, args: &[&str], extra: &[(&str, &str)]) -> (Output, Duration) {
        let started = Instant::now();
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
            .args(args)
            .current_dir(self.dir.path())
            .env_clear()
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", self.dir.path().display()),
            )
            .env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", self.home.join(".config"))
            .env("XDG_STATE_HOME", self.home.join(".state"))
            .env("XDG_RUNTIME_DIR", &self.run)
            .env("VISSUE_ROOT", &self.root)
            .env("VISSUE_NO_ROUTE", "1")
            .env("LJOS_SEAT", "saddle")
            .env("LJOS_TRACKER_GIT", "off")
            .env("LJOS_HOOKD", "off")
            .env("LJOS_LEASE_SECS", "0")
            .env("LJOS_SITTING_CLAIM_WAIT", "30")
            .env("LJOS_USER_RULES_SYNC", "off")
            .env("PACKSET_URL", "off")
            .env("PACKSET_AUTH", "off")
            .env("CLAIM_LOG", &self.log)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .envs(extra.iter().copied())
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        (out, started.elapsed())
    }
}

fn text_of(out: &Output) -> String {
    format!(
        "status {}\nstdout:\n{}\nstderr:\n{}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn claimed_by_lines(org: &str) -> usize {
    org.lines()
        .filter(|line| line.trim_start().starts_with("- Claimed by "))
        .count()
}

/// `* STARTED` under `holder`, with no write from this sitting.
fn started_under(board: &Board, holder: &str) {
    let path = board.issue_path();
    let org = std::fs::read_to_string(&path).unwrap();
    let org = org.replacen("* TODO ", "* STARTED ", 1);
    let end = org.find(":END:").expect("properties");
    let org = format!(
        "{}:CLAIMED_BY: {holder}\n:END:\n:LOGBOOK:\n- Claimed by {holder} [2026-12-06 Sun 18:00]\n:END:\n{}",
        &org[..end],
        &org[end + ":END:".len()..]
    );
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&path, org).unwrap();
}

fn stamp_then_sleep() -> String {
    r#"exec python3 -c '
import os, pathlib, time, sys
root = os.environ["VISSUE_ROOT"]
path = pathlib.Path(root) / "Software" / "probe" / "issues.org"
agent = os.environ.get("VISSUE_AGENT", "").strip()
log = os.environ["CLAIM_LOG"]
text = path.read_text()
if "* TODO " not in text and "* STARTED " not in text:
    sys.exit("no heading")
text = text.replace("* TODO ", "* STARTED ", 1)
if ":CLAIMED_BY:" not in text:
    end = text.find(":END:")
    if end < 0:
        sys.exit("no properties")
    text = text[:end] + ":CLAIMED_BY: " + agent + "\n" + text[end:]
claim = "- Claimed by " + agent + " [2026-12-06 Sun 18:00]\n"
marker = ":LOGBOOK:\n"
at = text.find(marker)
if at < 0:
    end = text.find(":END:")
    after = end + len(":END:")
    if text[after:after + 1] == "\n":
        after += 1
    text = text[:after] + marker + claim + ":END:\n" + text[after:]
else:
    insert = at + len(marker)
    text = text[:insert] + claim + text[insert:]
path.write_text(text)
with open(log, "a", encoding="utf-8") as handle:
    handle.write("claim\n")
time.sleep(30)
'"#
    .to_string()
}

/// The `stamp_then_sleep` write, after `secs` and with no trailing sleep.
fn stamp_after(secs: f64) -> String {
    format!(
        r#"exec python3 -c '
import os, pathlib, time, sys
time.sleep({secs})
root = os.environ["VISSUE_ROOT"]
path = pathlib.Path(root) / "Software" / "probe" / "issues.org"
agent = os.environ.get("VISSUE_AGENT", "").strip()
log = os.environ["CLAIM_LOG"]
text = path.read_text()
if "* TODO " not in text and "* STARTED " not in text:
    sys.exit("no heading")
text = text.replace("* TODO ", "* STARTED ", 1)
if ":CLAIMED_BY:" not in text:
    end = text.find(":END:")
    if end < 0:
        sys.exit("no properties")
    text = text[:end] + ":CLAIMED_BY: " + agent + "\n" + text[end:]
claim = "- Claimed by " + agent + " [2026-12-06 Sun 18:00]\n"
marker = ":LOGBOOK:\n"
at = text.find(marker)
if at < 0:
    end = text.find(":END:")
    after = end + len(":END:")
    if text[after:after + 1] == "\n":
        after += 1
    text = text[:after] + marker + claim + ":END:\n" + text[after:]
else:
    insert = at + len(marker)
    text = text[:insert] + claim + text[insert:]
path.write_text(text)
with open(log, "a", encoding="utf-8") as handle:
    handle.write("claim\n")
'"#
    )
}

#[test]
fn a_claim_that_lands_and_then_sleeps_is_not_written_again() {
    let board = Board::new(&stamp_then_sleep());
    let (sitting, took) = board.ljos(&["sitting", &board.issue]);
    let said = text_of(&sitting);
    assert!(
        sitting.status.success(),
        "sitting failed after {took:?}\n{said}\n{}",
        board.org()
    );
    assert!(
        !said.contains("tracker did not answer"),
        "sitting treated a landed claim as a miss after {took:?}\n{said}"
    );
    assert!(
        !board.pending().exists(),
        "pending file after a landed claim: {}",
        std::fs::read_to_string(board.pending()).unwrap_or_default()
    );
    assert_eq!(board.claims(), 1, "claim runs before finish:\n{said}");
    let (finish, finish_took) = board.ljos(&["finish", &board.issue]);
    let finished = text_of(&finish);
    assert!(
        finish.status.success(),
        "finish failed after {finish_took:?}\n{finished}\n{}",
        board.org()
    );
    assert_eq!(
        board.claims(),
        1,
        "finish claimed again\n{finished}\n{}",
        board.org()
    );
    assert_eq!(
        claimed_by_lines(&board.org()),
        1,
        "Claimed by lines after finish:\n{}\n{finished}",
        board.org()
    );
    assert!(
        !board.pending().exists(),
        "pending file survived finish\n{finished}"
    );
}

#[test]
fn a_claim_behind_a_slow_commit_is_written_by_the_sitting() {
    let board = Board::new(&stamp_after(2.6));
    let (sitting, took) = board.ljos(&["sitting", &board.issue]);
    let said = text_of(&sitting);
    assert!(
        sitting.status.success(),
        "sitting failed after {took:?}\n{said}\n{}",
        board.org()
    );
    assert!(
        !said.contains("claim-pending"),
        "a slow commit left the claim pending after {took:?}\n{said}"
    );
    assert!(
        !said.contains("claim graph did not answer"),
        "the sitting took the quiet-graph arm after {took:?}\n{said}"
    );
    assert!(
        !board.pending().exists(),
        "pending file after a slow commit: {}",
        std::fs::read_to_string(board.pending()).unwrap_or_default()
    );
    assert_eq!(board.claims(), 1, "claim runs:\n{said}");
    assert!(
        board.org().contains(":CLAIMED_BY: saddle"),
        "holder:\n{}\n{said}",
        board.org()
    );
}

#[test]
fn a_quiet_graph_still_writes_a_claim_behind_a_slow_commit() {
    let board = Board::new(&stamp_after(2.6));
    script(
        board.dir.path(),
        "claimdag",
        "#!/bin/sh\n\
         case \"$1\" in\n\
           list)\n\
             echo 'claim graph refused' >&2\n\
             exit 1 ;;\n\
           *) exit 0 ;;\n\
         esac\n",
    );
    let (sitting, took) = board.ljos(&["sitting", &board.issue]);
    let said = text_of(&sitting);
    assert!(
        sitting.status.success(),
        "sitting failed after {took:?}\n{said}\n{}",
        board.org()
    );
    assert!(
        !said.contains("the tracker did not stamp"),
        "a slow commit did not stamp after {took:?}\n{said}\n{}",
        board.org()
    );
    assert!(
        board.org().contains(":CLAIMED_BY: saddle"),
        "holder:\n{}\n{said}",
        board.org()
    );
}

#[test]
fn a_pending_claim_behind_a_slow_commit_is_written_on_note() {
    let board = Board::new(&stamp_after(2.6));
    let pending = board.pending();
    std::fs::create_dir_all(pending.parent().unwrap()).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&pending, "saddle\nseeded\n").unwrap();
    let (note, took) = board.ljos(&["note", &board.issue, "probe note"]);
    let said = text_of(&note);
    assert!(
        note.status.success(),
        "note failed after {took:?}\n{said}\n{}",
        board.org()
    );
    assert!(
        !said.contains("claim-pending:"),
        "a slow commit left the claim pending after {took:?}\n{said}"
    );
    assert!(!pending.exists(), "pending file kept\n{said}");
    assert!(
        board.org().contains(":CLAIMED_BY: saddle"),
        "holder:\n{}\n{said}",
        board.org()
    );
}

#[test]
fn a_claim_that_never_lands_reports_the_tracker_stall() {
    let board = Board::new("exec sleep 60");
    let (sitting, took) = board.ljos_env(
        &["sitting", &board.issue],
        &[("LJOS_TRACKER_VERB_WAIT", "4")],
    );
    let said = text_of(&sitting);
    assert!(
        took < Duration::from_secs(45),
        "a claim that never writes waited {took:?}\n{said}"
    );
    assert!(
        said.contains("tracker did not answer after 1 retry"),
        "{said}"
    );
    let org = board.org();
    assert!(
        !org.contains("CLAIMED_BY"),
        "an unanswered claim stamped the ticket:\n{org}"
    );
    assert!(
        org.contains("* TODO "),
        "an unanswered claim moved the ticket:\n{org}"
    );
}

/// `STARTED` under `saddle@other` is another conversation. A `vissue claim`
/// that sleeps and writes nothing is not this sitting's claim, and the
/// sitting does not print `STARTED under`.
/// The claim gets one retry, so the bound covers two 15 s waits and the
/// playbook note.
#[test]
fn a_foreign_tag_is_not_read_back_as_this_claim() {
    let board = Board::new("printf '%s\\n' claim >> \"$CLAIM_LOG\"\nexec sleep 60");
    started_under(&board, "saddle@other");
    let (sitting, took) =
        board.ljos_env(&["sitting", &board.issue], &[("LJOS_HOLD", "saddle@mine")]);
    let said = text_of(&sitting);
    assert!(
        took < Duration::from_secs(55),
        "foreign tag waited {took:?}\n{said}"
    );
    assert!(
        !said.contains("STARTED under"),
        "a foreign tag was reported as this claim after {took:?}\n{said}\n{}",
        board.org()
    );
    assert!(
        said.contains("tracker did not answer"),
        "the missed claim reported success\n{said}\n{}",
        board.org()
    );
    let org = board.org();
    assert!(
        org.contains(":CLAIMED_BY: saddle@other"),
        "the other tag was replaced:\n{org}"
    );
    assert!(
        !org.contains("saddle@mine"),
        "this sitting wrote its own tag:\n{org}"
    );
}

/// `vissue claim` says `already DONE` and `vissue update` sleeps past the
/// sitting's wall. The update hands its stall line back, and the sitting
/// reaches the local claim instead of exiting.
#[test]
fn a_sitting_reaches_its_local_claim_when_update_passes_the_wall() {
    let board = Board::new("exit 0");
    let root = board.root.display();
    board.set_vissue(&format!(
        "#!/bin/sh\ncase \"$1\" in\n  identity)\n    printf '%s\\n' 'vissue test' 'root={root}' 'prefix=Software' ;;\n  claim)\n    printf '%s\\n' claim >> \"$CLAIM_LOG\"\n    echo 'already DONE' >&2\n    exit 1 ;;\n  update)\n    printf '%s\\n' update >> \"$CLAIM_LOG\"\n    exec sleep 30 ;;\n  *) exit 0 ;;\nesac\n",
    ));
    let (sitting, took) = board.ljos(&["sitting", &board.issue]);
    let said = text_of(&sitting);
    assert!(
        took < Duration::from_secs(45),
        "wall update waited {took:?}\n{said}"
    );
    assert!(
        sitting.status.success(),
        "the update exited the sitting\n{said}"
    );
    assert!(board.log_lines("update") >= 1, "update was not run\n{said}");
    assert!(
        said.contains("claim-pending:") || said.contains("claim graph did not answer"),
        "the sitting did not reach its local claim\n{said}"
    );
    assert!(
        board.claims() >= 2,
        "the local claim did not run vissue claim\n{said}"
    );
}

/// The S2 sitting with a `vissue note` that sleeps. The playbook note is
/// asked under the sitting wall, and the wall stops it. The sitting says
/// the playbook was not bound instead of printing it as bound.
#[test]
fn a_sitting_whose_playbook_note_stalls_does_not_report_it_bound() {
    let board = Board::new("exit 0");
    let root = board.root.display();
    board.set_vissue(&format!(
        "#!/bin/sh\ncase \"$1\" in\n  identity)\n    printf '%s\\n' 'vissue test' 'root={root}' 'prefix=Software' ;;\n  claim)\n    echo 'already DONE' >&2\n    exit 1 ;;\n  update) exec sleep 30 ;;\n  note)\n    printf '%s\\n' note >> \"$CLAIM_LOG\"\n    exec sleep 30 ;;\n  *) exit 0 ;;\nesac\n",
    ));
    let (sitting, took) = board.ljos_env(
        &["sitting", &board.issue],
        &[("LJOS_SITTING_CLAIM_WAIT", "4")],
    );
    let said = text_of(&sitting);
    assert!(took < Duration::from_secs(20), "waited {took:?}\n{said}");
    assert!(
        said.contains("claim-pending:"),
        "the sitting wall was not kept\n{said}"
    );
    assert!(
        said.contains("playbook: ") && said.contains("tracker did not answer"),
        "a stalled playbook note was reported as bound\n{said}"
    );
    assert!(
        said.contains("the note was not written"),
        "a stalled playbook note was reported as bound\n{said}"
    );
}

/// `ljos claim` with no id under the claim wall: the claim graph answers,
/// `vissue claim` says `already DONE`, and the `vissue update` that reopens
/// the ticket sleeps. That is the tracker not answering, not a slow graph.
#[test]
fn a_bare_claim_whose_tracker_update_stalls_does_not_blame_the_graph() {
    let board = Board::new("exit 0");
    let root = board.root.display();
    board.set_vissue(&format!(
        "#!/bin/sh\ncase \"$1\" in\n  identity)\n    printf '%s\\n' 'vissue test' 'root={root}' 'prefix=Software' ;;\n  claim)\n    echo 'already DONE' >&2\n    exit 1 ;;\n  update)\n    printf '%s\\n' update >> \"$CLAIM_LOG\"\n    exec sleep 30 ;;\n  *) exit 0 ;;\nesac\n",
    ));
    let (claim, took) = board.ljos_env(&["claim"], &[("LJOS_SITTING_CLAIM_WAIT", "3")]);
    let said = text_of(&claim);
    assert!(took < Duration::from_secs(20), "waited {took:?}\n{said}");
    assert!(board.log_lines("update") >= 1, "update was not run\n{said}");
    assert!(!claim.status.success(), "a stalled update claimed\n{said}");
    assert!(
        !said.contains("claim graph is slow"),
        "a tracker stall was reported as a slow claim graph\n{said}"
    );
    assert!(said.contains("the tracker would not reopen"), "{said}");
}

#[test]
fn finish_drops_a_pending_claim_the_tracker_already_shows() {
    let board = Board::new("printf '%s\\n' claim >> \"$CLAIM_LOG\"\n    exit 0");
    let path = board.issue_path();
    let org = std::fs::read_to_string(&path).unwrap();
    let org = org.replacen("* TODO ", "* STARTED ", 1);
    let end = org.find(":END:").expect("properties");
    let org = format!(
        "{}:CLAIMED_BY: saddle\n:END:\n:LOGBOOK:\n- Claimed by saddle [2026-12-06 Sun 18:00]\n:END:\n{}",
        &org[..end],
        &org[end + ":END:".len()..]
    );
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&path, org).unwrap();
    let pending = board.pending();
    std::fs::create_dir_all(pending.parent().unwrap()).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&pending, "saddle\nthe claim graph did not answer\n").unwrap();
    script(board.dir.path(), "claimdag", "#!/bin/sh\nexec sleep 30\n");
    let (finish, took) = board.ljos(&["finish", &board.issue]);
    let said = text_of(&finish);
    assert!(
        took < Duration::from_secs(20),
        "finish waited on the claim graph {took:?}\n{said}"
    );
    assert!(finish.status.success(), "{said}\n{}", board.org());
    assert_eq!(board.claims(), 0, "finish ran vissue claim\n{said}");
    assert_eq!(claimed_by_lines(&board.org()), 1, "{}\n{said}", board.org());
    assert!(!pending.exists(), "pending file kept\n{said}");
}

#[test]
fn finish_skips_the_graph_claim_when_the_pending_reason_is_the_graph_miss() {
    let board = Board::new("printf '%s\\n' claim >> \"$CLAIM_LOG\"\n    exit 0");
    let path = board.issue_path();
    let org = std::fs::read_to_string(&path).unwrap();
    let org = org.replacen("* TODO ", "* STARTED ", 1);
    let end = org.find(":END:").expect("properties");
    let org = format!(
        "{}:CLAIMED_BY: saddle\n:END:\n:LOGBOOK:\n- Claimed by saddle [2026-12-06 Sun 18:00]\n:END:\n{}",
        &org[..end],
        &org[end + ":END:".len()..]
    );
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&path, org).unwrap();
    let pending = board.pending();
    std::fs::create_dir_all(pending.parent().unwrap()).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&pending, "saddle\nthe claim graph did not answer\n").unwrap();
    let graph = board.dir.path().join("graph-calls");
    script(
        board.dir.path(),
        "claimdag",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\nexit 0\n",
            graph.display()
        ),
    );
    let (finish, took) = board.ljos(&["finish", &board.issue]);
    let said = text_of(&finish);
    assert!(
        took < Duration::from_secs(20),
        "finish waited {took:?}\n{said}"
    );
    assert!(finish.status.success(), "{said}\n{}", board.org());
    let graph_calls = std::fs::read_to_string(&graph).unwrap_or_default();
    assert!(
        graph_calls.lines().any(|line| line.starts_with("release ")),
        "finish released the tracker claim on the graph\n{graph_calls}\n{said}"
    );
    assert!(
        !graph_calls.lines().any(|line| line.starts_with("claim ")),
        "finish claimed on the graph\n{graph_calls}\n{said}"
    );
    assert_eq!(board.claims(), 0, "finish ran vissue claim\n{said}");
    assert_eq!(claimed_by_lines(&board.org()), 1, "{}\n{said}", board.org());
    assert!(!pending.exists(), "pending file kept\n{said}");
}

/// `2020-01-01 00:00:00 UTC`, before the stamp `started_under` writes.
const PENDING_OLDER_THAN_CLAIM: u64 = 1_577_836_800;
/// `2026-12-16 00:00:00 UTC`, after the stamp `started_under` writes.
const PENDING_NEWER_THAN_CLAIM: u64 = 1_797_379_200;

/// Set `path`'s mtime to `secs` after the Unix epoch.
fn set_pending_mtime(path: &Path, secs: u64) {
    let file = std::fs::File::open(path).unwrap();
    let when = std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs);
    file.set_times(std::fs::FileTimes::new().set_modified(when))
        .unwrap();
}

/// Write a claim-pending file for the board's ticket holding `body`.
/// The mtime is [`PENDING_OLDER_THAN_CLAIM`], so a drop that compares the
/// file with `started_under`'s claim stamp sees an older file.
fn seed_pending(board: &Board, body: &str) -> PathBuf {
    let pending = board.pending();
    std::fs::create_dir_all(pending.parent().unwrap()).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&pending, body).unwrap();
    set_pending_mtime(&pending, PENDING_OLDER_THAN_CLAIM);
    pending
}

/// A finish whose release removes the pending file prints no
/// `claim-pending:` line, though the retry at the top of the finish missed.
///
/// The file names `carol` and the tracker shows `saddle`, so the retry is
/// refused and writes the file again. The release that follows removes it.
#[test]
fn a_finish_whose_release_drops_the_pending_claim_prints_no_pending_line() {
    let board = Board::new("printf '%s\\n' claim >> \"$CLAIM_LOG\"\n    exit 0");
    started_under(&board, "saddle");
    let pending = seed_pending(&board, "carol\ntracker did not answer in 4s\n");
    let (finish, took) = board.ljos(&["finish", &board.issue]);
    let said = text_of(&finish);
    assert!(
        took < Duration::from_secs(20),
        "finish waited {took:?}\n{said}"
    );
    assert!(finish.status.success(), "{said}\n{}", board.org());
    assert!(!pending.exists(), "pending file kept\n{said}");
    assert!(
        !said.contains("claim-pending"),
        "the answer names the claim the release removed\n{said}"
    );
}

/// Make the board a git checkout and give `saddle` a standing grant to
/// close its ticket, so `ljos finish --close` reaches the claim graph.
fn grant_close(board: &Board) {
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["config", "user.email", "seat@example.invalid"],
        &["config", "user.name", "seat"],
        &["config", "commit.gpgsign", "false"],
        &["config", "core.hooksPath", "/dev/null"],
        &["add", "."],
        &["commit", "-q", "-m", "seed"],
    ] {
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let out = Command::new("git")
            .args(args)
            .current_dir(&board.root)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("HOME", &board.home)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}\n{}", text_of(&out));
    }
    let close = format!("close={}", board.issue);
    let quote = format!("yes saddle may close {}", board.issue);
    for (seat, args) in [
        ("clerk", vec!["seat", "add", "clerk"]),
        ("clerk", vec!["seat", "add", "saddle"]),
        (
            "clerk",
            vec![
                "seat",
                "grant",
                "saddle",
                &close,
                "--quote",
                &quote,
                "--at",
                "2026-12-06T00:00:00Z",
                "--via",
                "clerk",
            ],
        ),
    ] {
        let (out, _) = board.ljos_env(&args, &[("LJOS_SEAT", seat)]);
        assert!(out.status.success(), "{args:?}\n{}", text_of(&out));
    }
}

/// A close the claim graph answers removes the pending file, so the
/// retry's `claim-pending:` line is left out of the answer and later notes
/// on the closed ticket do not claim it again.
///
/// The file names `carol` and the tracker shows `saddle`, so the retry is
/// refused and writes the file again before the close. The claim graph has
/// no node for the ticket, so the close drops the tracker's claim and runs
/// no `claimdag complete`.
#[test]
fn a_close_the_claim_graph_answers_drops_the_pending_claim() {
    let board = Board::new("printf '%s\\n' claim >> \"$CLAIM_LOG\"\n    exit 0");
    started_under(&board, "saddle");
    grant_close(&board);
    let pending = seed_pending(&board, "carol\ntracker did not answer in 4s\n");
    let (finish, took) = board.ljos(&["finish", &board.issue, "--close"]);
    let said = text_of(&finish);
    assert!(
        took < Duration::from_secs(20),
        "finish waited {took:?}\n{said}"
    );
    assert!(finish.status.success(), "{said}\n{}", board.org());
    assert!(!pending.exists(), "the close left the pending file\n{said}");
    assert!(
        !said.contains("claim-pending:"),
        "the answer names a claim the close removed\n{said}"
    );
}

/// A close the claim graph completes removes the pending file and prints no
/// `claim-pending:` line.
///
/// The claim graph gives a generation and takes the complete, so the close
/// runs `claimdag complete` once.
#[test]
fn a_close_the_claim_graph_completes_drops_the_pending_claim() {
    let board = Board::new("printf '%s\\n' claim >> \"$CLAIM_LOG\"\n    exit 0");
    started_under(&board, "saddle");
    grant_close(&board);
    script(
        board.dir.path(),
        "claimdag",
        "#!/bin/sh\ncase \"$1\" in\n  get) echo 'gen=1' ;;\n  complete) printf '%s\\n' complete >> \"$CLAIM_LOG\"; echo 'gen=2 status done' ;;\n  list) echo '[]' ;;\n  *) echo 'gen=1' ;;\nesac\n",
    );
    let pending = seed_pending(&board, "carol\ntracker did not answer in 4s\n");
    let (finish, took) = board.ljos(&["finish", &board.issue, "--close"]);
    let said = text_of(&finish);
    assert!(
        took < Duration::from_secs(20),
        "finish waited {took:?}\n{said}"
    );
    assert!(finish.status.success(), "{said}\n{}", board.org());
    assert_eq!(
        board.log_lines("complete"),
        1,
        "the close did not complete the node\n{said}"
    );
    assert!(!pending.exists(), "the close left the pending file\n{said}");
    assert!(
        !said.contains("claim-pending:"),
        "the answer names a claim the close removed\n{said}"
    );
}

/// A close the claim graph refuses leaves the ticket open, so the pending
/// file stays for the next call to retry.
///
/// The claim graph gives a generation and then refuses the complete. That
/// is an answer and not a stall, so the finish fails off the quiet-graph
/// path.
#[test]
fn a_close_the_claim_graph_refuses_keeps_the_pending_claim() {
    let board = Board::new("printf '%s\\n' claim >> \"$CLAIM_LOG\"\n    exit 0");
    started_under(&board, "saddle");
    grant_close(&board);
    script(
        board.dir.path(),
        "claimdag",
        "#!/bin/sh\ncase \"$1\" in\n  get) echo 'gen=1' ;;\n  complete) echo 'claimdag: stale generation' >&2; exit 1 ;;\n  list) echo '[]' ;;\n  *) echo 'gen=1' ;;\nesac\n",
    );
    let pending = seed_pending(&board, "carol\ntracker did not answer in 4s\n");
    let (finish, took) = board.ljos(&["finish", &board.issue, "--close"]);
    let said = text_of(&finish);
    assert!(
        took < Duration::from_secs(20),
        "finish waited {took:?}\n{said}"
    );
    assert!(!finish.status.success(), "{said}\n{}", board.org());
    assert!(
        said.contains("was not completed"),
        "the close failed before the claim graph\n{said}"
    );
    let kept = std::fs::read_to_string(&pending).unwrap_or_default();
    assert!(
        kept.starts_with("carol\n"),
        "the refused close removed the pending file\n{said}"
    );
}

/// A finish whose retry lands the pending claim prints that claim, though
/// the file is gone by the time the finish answers.
#[test]
fn a_finish_prints_the_pending_claim_its_retry_landed() {
    let board = Board::new(&stamp_after(0.1));
    script(
        board.dir.path(),
        "claimdag",
        "#!/bin/sh\ncase \"$1\" in\n  get) echo 'not found' >&2; exit 1 ;;\n  list) echo '[]' ;;\n  claim) printf '%s\\n' 'gen=1' 'the graph took the claim' ;;\n  *) echo 'gen=1' ;;\nesac\n",
    );
    let pending = seed_pending(&board, "saddle\ntracker did not answer in 4s\n");
    let (finish, took) = board.ljos(&["finish", &board.issue]);
    let said = text_of(&finish);
    assert!(
        took < Duration::from_secs(20),
        "finish waited {took:?}\n{said}"
    );
    assert!(finish.status.success(), "{said}\n{}", board.org());
    assert_eq!(board.claims(), 1, "the retry did not claim\n{said}");
    assert!(!pending.exists(), "pending file kept\n{said}");
    assert!(
        said.contains("the graph took the claim"),
        "the answer dropped the claim the retry landed\n{said}"
    );
    assert!(!said.contains("claim-pending"), "{said}");
}

/// The claim arm the finish tests use logs one claim line and succeeds.
fn fast_claim_arm() -> &'static str {
    "printf '%s\\n' claim >> \"$CLAIM_LOG\"\n    exit 0"
}

/// A claimdag that records every call and succeeds.
fn record_graph(board: &Board) -> PathBuf {
    let graph = board.dir.path().join("graph-calls");
    script(
        board.dir.path(),
        "claimdag",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\nexit 0\n",
            graph.display()
        ),
    );
    graph
}

/// `ljos note` under `LJOS_HOLD` names this conversation.
fn note_as(board: &Board, holder: &str) -> (Output, Duration) {
    board.ljos_env(
        &["note", &board.issue, "probe note"],
        &[("LJOS_HOLD", holder)],
    )
}

/// An older tag of this seat is dropped once this conversation holds the ticket.
/// No claim runs under the old tag.
#[test]
fn a_note_drops_a_pending_claim_an_older_tag_of_the_seat_left() {
    let board = Board::new(fast_claim_arm());
    started_under(&board, "saddle@newtag");
    let pending = seed_pending(&board, "saddle@oldtag\nthe claim graph did not answer\n");
    let graph = record_graph(&board);
    let (note, took) = note_as(&board, "saddle@newtag");
    let said = text_of(&note);
    assert!(
        took < Duration::from_secs(20),
        "note waited {took:?}\n{said}"
    );
    let graph_calls = std::fs::read_to_string(&graph).unwrap_or_default();
    let claimed_old = said.contains("STARTED under saddle@oldtag")
        || board.claims() != 0
        || graph_calls
            .lines()
            .any(|line| line.starts_with("claim ") || line.starts_with("release "));
    assert!(
        !claimed_old,
        "a claim under the old tag\n{said}\ngraph:\n{graph_calls}"
    );
    assert!(note.status.success(), "{said}\n{}", board.org());
    assert!(!said.contains("claim-pending:"), "{said}");
    assert!(!pending.exists(), "pending file kept\n{said}");
    let org = board.org();
    assert!(
        org.contains(":CLAIMED_BY: saddle@newtag"),
        "holder:\n{org}\n{said}"
    );
    assert!(
        !org.contains("saddle@oldtag"),
        "the old tag was written:\n{org}\n{said}"
    );
}

/// This conversation's pending claim is retried when an older tag holds the ticket.
#[test]
fn a_note_retries_a_pending_claim_of_this_conversation() {
    let board = Board::new(fast_claim_arm());
    started_under(&board, "saddle@oldtag");
    let pending = seed_pending(&board, "saddle@newtag\nthe tracker timed out\n");
    let (note, took) = note_as(&board, "saddle@newtag");
    let said = text_of(&note);
    assert!(
        took < Duration::from_secs(20),
        "note waited {took:?}\n{said}"
    );
    assert!(
        note.status.success() && board.claims() == 1,
        "the live pending claim was dropped\n{said}"
    );
    assert!(!pending.exists(), "pending file kept\n{said}");
}

/// A pending claim that names another seat stays, with or without a tag.
#[test]
fn a_note_keeps_a_pending_claim_that_names_another_seat() {
    for other in ["carol", "carol@othertag"] {
        let board = Board::new(fast_claim_arm());
        started_under(&board, "saddle@newtag");
        let pending = seed_pending(&board, &format!("{other}\nthe tracker timed out\n"));
        let (note, took) = note_as(&board, "saddle@newtag");
        let said = text_of(&note);
        assert!(
            took < Duration::from_secs(20),
            "note waited {took:?}\n{said}"
        );
        assert!(
            note.status.success() && said.contains("claim-pending:"),
            "{other}'s pending claim was dropped\n{said}"
        );
        let kept = std::fs::read_to_string(&pending).unwrap_or_default();
        assert!(
            kept.starts_with(&format!("{other}\n")),
            "{other}'s pending claim was dropped\n{kept}\n{said}"
        );
        assert_eq!(board.claims(), 0, "note ran vissue claim\n{said}");
        let org = board.org();
        assert!(
            org.contains(":CLAIMED_BY: saddle@newtag"),
            "holder:\n{org}\n{said}"
        );
    }
}

/// The pending file names the tag the tracker shows, so the note drops it.
#[test]
fn a_note_drops_a_pending_claim_the_tracker_already_shows() {
    let board = Board::new(fast_claim_arm());
    started_under(&board, "saddle@newtag");
    let pending = seed_pending(&board, "saddle@newtag\nthe claim graph did not answer\n");
    let (note, took) = note_as(&board, "saddle@newtag");
    let said = text_of(&note);
    assert!(
        took < Duration::from_secs(20),
        "note waited {took:?}\n{said}"
    );
    assert!(note.status.success(), "{said}\n{}", board.org());
    assert!(!said.contains("claim-pending:"), "{said}");
    assert!(!pending.exists(), "pending file kept\n{said}");
    assert_eq!(board.claims(), 0, "note ran vissue claim\n{said}");
    assert_eq!(claimed_by_lines(&board.org()), 1, "{}\n{said}", board.org());
}

/// A finish drops the pending claim an older tag of this seat left, as a
/// note does. No claim runs under the old tag before the release.
#[test]
fn a_finish_drops_a_pending_claim_an_older_tag_of_the_seat_left() {
    let board = Board::new(fast_claim_arm());
    started_under(&board, "saddle@newtag");
    let pending = seed_pending(&board, "saddle@oldtag\nthe claim graph did not answer\n");
    let graph = record_graph(&board);
    let (finish, took) =
        board.ljos_env(&["finish", &board.issue], &[("LJOS_HOLD", "saddle@newtag")]);
    let said = text_of(&finish);
    assert!(
        took < Duration::from_secs(20),
        "finish waited {took:?}\n{said}"
    );
    let graph_calls = std::fs::read_to_string(&graph).unwrap_or_default();
    let claimed_old = said.contains("STARTED under saddle@oldtag")
        || board.claims() != 0
        || graph_calls.lines().any(|line| line.starts_with("claim "));
    assert!(
        !claimed_old,
        "a claim under the old tag\n{said}\ngraph:\n{graph_calls}"
    );
    assert!(finish.status.success(), "{said}\n{}", board.org());
    assert!(!said.contains("claim-pending:"), "{said}");
    assert!(!pending.exists(), "pending file kept\n{said}");
    let org = board.org();
    assert!(
        !org.contains("saddle@oldtag"),
        "the old tag was written:\n{org}\n{said}"
    );
}

/// A pending file with no holder on its first line is left as it is, and
/// nothing is claimed.
#[test]
fn a_note_leaves_a_pending_file_that_names_no_holder() {
    let board = Board::new(fast_claim_arm());
    started_under(&board, "saddle@newtag");
    let body = "\nthe tracker timed out\n";
    let pending = seed_pending(&board, body);
    let (note, took) = note_as(&board, "saddle@newtag");
    let said = text_of(&note);
    assert!(
        took < Duration::from_secs(20),
        "note waited {took:?}\n{said}"
    );
    assert!(note.status.success(), "{said}\n{}", board.org());
    assert_eq!(board.claims(), 0, "note ran vissue claim\n{said}");
    let kept = std::fs::read_to_string(&pending).unwrap_or_default();
    assert_eq!(kept, body, "the pending file changed\n{said}");
}

/// An older tag's pending claim is retried when this conversation's name
/// is left on a ticket that is no longer `STARTED`.
#[test]
fn a_note_retries_an_older_tag_on_a_ticket_that_is_not_started() {
    let board = Board::new(fast_claim_arm());
    started_under(&board, "saddle@newtag");
    let org = board.org().replacen("* STARTED ", "* TODO ", 1);
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(board.issue_path(), org).unwrap();
    let pending = seed_pending(&board, "saddle@oldtag\nthe tracker timed out\n");
    let (note, took) = note_as(&board, "saddle@newtag");
    let said = text_of(&note);
    assert!(
        took < Duration::from_secs(20),
        "note waited {took:?}\n{said}"
    );
    assert!(
        note.status.success() && board.claims() == 1,
        "the pending claim was dropped\n{said}\n{}",
        board.org()
    );
    assert!(!pending.exists(), "pending file kept\n{said}");
}

/// An older tag's pending claim is retried when the ticket names no holder,
/// whether it is still `TODO` or `STARTED` with an empty `CLAIMED_BY`.
#[test]
fn a_note_retries_an_older_tag_on_a_ticket_nobody_holds() {
    for started in [false, true] {
        let board = Board::new(fast_claim_arm());
        if started {
            started_under(&board, "");
        }
        let pending = seed_pending(&board, "saddle@oldtag\nthe tracker timed out\n");
        let (note, took) = note_as(&board, "saddle@newtag");
        let said = text_of(&note);
        assert!(
            took < Duration::from_secs(20),
            "note waited {took:?}\n{said}"
        );
        assert!(
            note.status.success() && board.claims() == 1,
            "started {started}: the pending claim was dropped\n{said}\n{}",
            board.org()
        );
        assert!(
            !pending.exists(),
            "started {started}: pending file kept\n{said}"
        );
    }
}

/// The old holder notes while a newer tag's pending file is on disk.
/// The claim stamp is older than the file, so the note retries that claim.
fn retry_newer_tag(board: &Board, pending: &Path, said: &str, took: Duration, ok: bool) {
    assert!(took < Duration::from_secs(20), "waited {took:?}\n{said}");
    assert!(
        ok && board.claims() == 1 && said.contains("STARTED under saddle@mine"),
        "the newer pending claim was dropped\n{said}\n{}",
        board.org()
    );
    assert!(!pending.exists(), "the retry left the pending file\n{said}");
}

/// A newer tag's pending file is retried when the old holder notes.
/// The card stays `STARTED` under `saddle@other` and the file is newer
/// than that claim, so the note claims `saddle@mine` instead of deleting
/// the file.
#[test]
fn a_note_retries_a_newer_tag_the_old_holder_left() {
    let board = Board::new(fast_claim_arm());
    started_under(&board, "saddle@other");
    let pending = seed_pending(&board, "saddle@mine\nthe claim graph did not answer\n");
    set_pending_mtime(&pending, PENDING_NEWER_THAN_CLAIM);
    let (note, took) = note_as(&board, "saddle@other");
    retry_newer_tag(
        &board,
        &pending,
        &text_of(&note),
        took,
        note.status.success(),
    );
}

/// A finish by the old holder retries a newer tag's pending file, as a
/// note does.
#[test]
fn a_finish_retries_a_newer_tag_the_old_holder_left() {
    let board = Board::new(fast_claim_arm());
    started_under(&board, "saddle@other");
    let pending = seed_pending(&board, "saddle@mine\nthe claim graph did not answer\n");
    set_pending_mtime(&pending, PENDING_NEWER_THAN_CLAIM);
    let (finish, took) =
        board.ljos_env(&["finish", &board.issue], &[("LJOS_HOLD", "saddle@other")]);
    retry_newer_tag(
        &board,
        &pending,
        &text_of(&finish),
        took,
        finish.status.success(),
    );
}

/// `2026-12-06 18:00:00 UTC`, the claim stamp `started_under` writes when
/// the note runs under `TZ=UTC`.
const CLAIM_STAMP_UTC: u64 = 1_796_580_000;

/// Rewrite the board's ticket with `edit`.
fn edit_org(board: &Board, edit: impl FnOnce(String) -> String) {
    let org = edit(board.org());
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(board.issue_path(), org).unwrap();
}

/// Give the ticket a `CLAIMED_AT` of `at`.
fn set_claimed_at(board: &Board, at: &str) {
    edit_org(board, |org| {
        let end = org.find(":END:").expect("properties");
        format!("{}:CLAIMED_AT: {at}\n{}", &org[..end], &org[end..])
    });
}

/// Drop every `Claimed by` logbook line from the ticket.
fn drop_claim_lines(board: &Board) {
    edit_org(board, |org| {
        org.lines()
            .filter(|line| !line.trim_start().starts_with("- Claimed by "))
            .map(|line| format!("{line}\n"))
            .collect()
    });
}

/// `saddle@newtag` holds the ticket, `saddle@oldtag` left the pending file,
/// and `note_by` notes. `ready` shapes the ticket and the file first.
fn note_on_older_tag(note_by: &str, ready: impl FnOnce(&Board, &Path)) -> (Board, PathBuf, Output) {
    let board = Board::new(fast_claim_arm());
    started_under(&board, "saddle@newtag");
    let pending = seed_pending(&board, "saddle@oldtag\nthe tracker timed out\n");
    ready(&board, &pending);
    let (note, took) = board.ljos_env(
        &["note", &board.issue, "probe note"],
        &[("LJOS_HOLD", note_by), ("TZ", "UTC")],
    );
    assert!(
        took < Duration::from_secs(20),
        "note waited {took:?}\n{}",
        text_of(&note)
    );
    (board, pending, note)
}

/// The note claimed under the old tag once and the file is gone.
fn assert_retried(board: &Board, pending: &Path, note: &Output, case: &str) {
    let said = text_of(note);
    assert!(
        note.status.success() && board.claims() == 1,
        "{case}: the pending claim was dropped\n{said}\n{}",
        board.org()
    );
    assert!(!pending.exists(), "{case}: pending file kept\n{said}");
}

/// The note dropped the file and claimed nothing.
fn assert_dropped(board: &Board, pending: &Path, note: &Output, case: &str) {
    let said = text_of(note);
    assert!(note.status.success(), "{case}: {said}\n{}", board.org());
    assert_eq!(
        board.claims(),
        0,
        "{case}: a claim under the old tag\n{said}"
    );
    assert!(!said.contains("claim-pending:"), "{case}: {said}");
    assert!(!pending.exists(), "{case}: pending file kept\n{said}");
}

/// A card with `claimed_at` is read by it, so a `claimed_at` newer than
/// the file drops it with no `Claimed by` line on the card.
#[test]
fn a_note_drops_an_older_tag_by_claimed_at() {
    let (board, pending, note) = note_on_older_tag("saddle@newtag", |board, _| {
        drop_claim_lines(board);
        set_claimed_at(board, "[2026-12-06 Sun 18:00]");
    });
    assert_dropped(&board, &pending, &note, "claimed_at alone");
}

/// A `claimed_at` older than the file wins over a newer `Claimed by` line,
/// so the older tag is retried.
#[test]
fn a_note_takes_claimed_at_over_a_newer_claim_line() {
    let (board, pending, note) = note_on_older_tag("saddle@newtag", |board, _| {
        set_claimed_at(board, "[2019-06-01 Sat 12:00]");
    });
    assert_retried(&board, &pending, &note, "claimed_at older than the file");
}

/// A `claimed_at` that does not parse is no claim time, even with a newer
/// `Claimed by` line, so the older tag is retried.
#[test]
fn a_note_retries_an_older_tag_when_claimed_at_does_not_parse() {
    let (board, pending, note) = note_on_older_tag("saddle@newtag", |board, _| {
        set_claimed_at(board, "[2026-12-06 Sun 18:00:30]");
    });
    assert_retried(&board, &pending, &note, "claimed_at with seconds");
}

/// A card with no claim time retries the older tag.
#[test]
fn a_note_retries_an_older_tag_when_the_card_has_no_claim_time() {
    let (board, pending, note) = note_on_older_tag("saddle@newtag", |board, _| {
        drop_claim_lines(board);
    });
    assert_retried(&board, &pending, &note, "no claim time");
}

/// A file time before the epoch cannot be read, so the older tag is
/// retried.
#[test]
fn a_note_retries_an_older_tag_when_the_file_time_cannot_be_read() {
    let (board, pending, note) = note_on_older_tag("saddle@newtag", |_, pending| {
        let file = std::fs::File::open(pending).unwrap();
        let when = std::time::UNIX_EPOCH - Duration::from_secs(86_400);
        file.set_times(std::fs::FileTimes::new().set_modified(when))
            .unwrap();
    });
    assert_retried(&board, &pending, &note, "file time before the epoch");
}

/// The claim time is read to the minute. A file written one second before
/// that minute is dropped; a file written at it or later in that minute
/// is retried.
#[test]
fn a_note_drops_an_older_tag_only_from_an_earlier_minute() {
    let (board, pending, note) = note_on_older_tag("saddle@newtag", |_, pending| {
        set_pending_mtime(pending, CLAIM_STAMP_UTC - 1);
    });
    assert_dropped(&board, &pending, &note, "one second before the claim");
    for (case, secs) in [
        ("at the claim minute", CLAIM_STAMP_UTC),
        ("late in the claim minute", CLAIM_STAMP_UTC + 59),
    ] {
        let (board, pending, note) = note_on_older_tag("saddle@newtag", |_, pending| {
            set_pending_mtime(pending, secs);
        });
        assert_retried(&board, &pending, &note, case);
    }
}

/// A third tag of the seat does not hold the ticket, so its note retries
/// the older tag's file rather than dropping it.
#[test]
fn a_note_by_another_tag_retries_an_older_tag() {
    let (board, pending, note) = note_on_older_tag("saddle@third", |_, _| {});
    assert_retried(&board, &pending, &note, "a note by saddle@third");
}
