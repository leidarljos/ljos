//! Evidence-based close on `ljos finish --close` and MCP `ljos_finish`,
//! plus legacy `vissue.toml` seat-grant parsing and `push=` orthogonality.

ljos_test_boot::harness!();

#[path = "common/seat_env.rs"]
mod seat_env;

use std::io::{BufRead, BufReader, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::mpsc;
use std::time::Duration;

fn script(dir: &Path, name: &str, body: &str) {
    let path = dir.join(name);
    ljos_cli::install_executable(&path, body).unwrap();
}

const ORG: &str = "\
#+TITLE: proj issues
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED

* STARTED [#C] papers holds this
:PROPERTIES:
:ID:         proj-own
:CREATED:    [2026-10-11 Sun]
:CLAIMED_BY: papers
:CLAIMED_AT: [2026-10-11 Sun 05:00]
:DEEDS:      deed-own1
:END:

* STARTED [#C] inky holds this
:PROPERTIES:
:ID:         proj-else
:CREATED:    [2026-10-11 Sun]
:CLAIMED_BY: inky
:CLAIMED_AT: [2026-10-11 Sun 05:00]
:DEEDS:      deed-else1
:END:

* TODO [#C] papers filed this
:PROPERTIES:
:ID:         proj-filed
:CREATED:    [2026-10-11 Sun]
:DEEDS:      deed-filed1
:END:
:LOGBOOK:
- Filed by papers [2026-10-11 Sun 05:00]
:END:

* STARTED [#C] no deed cited
:PROPERTIES:
:ID:         proj-nodeed
:CREATED:    [2026-10-11 Sun]
:CLAIMED_BY: papers
:CLAIMED_AT: [2026-10-11 Sun 05:00]
:END:

* STARTED [#C] corrupted deed cited
:PROPERTIES:
:ID:         proj-baddeed
:CREATED:    [2026-10-11 Sun]
:CLAIMED_BY: papers
:CLAIMED_AT: [2026-10-11 Sun 05:00]
:DEEDS:      deed-bad1
:END:

* STARTED [#C] custom quorum three
:PROPERTIES:
:ID:         proj-q3
:CREATED:    [2026-10-11 Sun]
:CLAIMED_BY: papers
:CLAIMED_AT: [2026-10-11 Sun 05:00]
:DEEDS:      deed-q3
:QUORUM:     3
:END:

* TODO [#C] already returned sitting
:PROPERTIES:
:ID:         proj-todo
:CREATED:    [2026-10-11 Sun]
:DEEDS:      deed-todo1
:END:

* STARTED [#C] clerk holds this
:PROPERTIES:
:ID:         proj-clerk
:CREATED:    [2026-10-11 Sun]
:CLAIMED_BY: clerk
:CLAIMED_AT: [2026-10-11 Sun 05:00]
:END:

* STARTED [#C] decision without deed
:PROPERTIES:
:ID:         proj-dec1
:CREATED:    [2026-10-11 Sun]
:TYPE:       decision
:CLAIMED_BY: papers
:CLAIMED_AT: [2026-10-11 Sun 05:00]
:END:
Options: keep, drop

* STARTED [#C] decision with bad deed
:PROPERTIES:
:ID:         proj-decbad
:CREATED:    [2026-10-11 Sun]
:TYPE:       decision
:CLAIMED_BY: papers
:CLAIMED_AT: [2026-10-11 Sun 05:00]
:DEEDS:      deed-bad2
:END:
Options: keep, drop

* STARTED [#C] decision with good deed
:PROPERTIES:
:ID:         proj-decok
:CREATED:    [2026-10-11 Sun]
:TYPE:       decision
:CLAIMED_BY: papers
:CLAIMED_AT: [2026-10-11 Sun 05:00]
:DEEDS:      deed-dec1
:END:
Options: keep, drop

* STARTED [#C] single caller self vote
:PROPERTIES:
:ID:         proj-self
:CREATED:    [2026-10-11 Sun]
:CLAIMED_BY: papers
:CLAIMED_AT: [2026-10-11 Sun 05:00]
:DEEDS:      deed-self1
:END:

* STARTED [#C] already tagged :double_check:
:PROPERTIES:
:ID:         proj-dchk
:CREATED:    [2026-10-11 Sun]
:CLAIMED_BY: papers
:CLAIMED_AT: [2026-10-11 Sun 05:00]
:DEEDS:      deed-dchk
:VISSUE_TAGS: double_check
:END:

* STARTED [#C] two judges close this
:PROPERTIES:
:ID:         proj-judges
:CREATED:    [2026-10-11 Sun]
:CLAIMED_BY: papers
:CLAIMED_AT: [2026-10-11 Sun 05:00]
:DEEDS:      deed-judges
:QUORUM:     2
:END:

* STARTED [#C] two personas close this
:PROPERTIES:
:ID:         proj-personas
:CREATED:    [2026-10-11 Sun]
:CLAIMED_BY: papers
:CLAIMED_AT: [2026-10-11 Sun 05:00]
:DEEDS:      deed-personas
:QUORUM:     2
:END:
";

struct World {
    root: PathBuf,
    tracker: PathBuf,
    home: PathBuf,
    path: String,
    log: PathBuf,
    votes_dir: PathBuf,
    children_dir: PathBuf,
    graph_dir: PathBuf,
}

impl World {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap().keep();
        let tracker = root.join("tracker");
        let home = root.join("home");
        let bin = root.join("bin");
        let votes_dir = root.join("votes");
        let children_dir = root.join("children");
        let graph_dir = root.join("graph");
        for dir in [&tracker, &home, &bin, &votes_dir, &children_dir, &graph_dir] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let log = root.join("calls.log");
        let log_s = log.display();
        script(
            &bin,
            "claimdag",
            &format!(
                "#!/bin/sh\necho \"claimdag $*\" >> '{log_s}'\ncase \"$1\" in\n  get)\n    if [ -f '{graph}/'$2'.state' ]; then\n      cat '{graph}/'$2'.state'\n    else\n      echo 'gen=2 state=claimed'\n    fi ;;\n  complete)\n    if [ -f '{graph}/'$2'.complete_err' ]; then\n      cat '{graph}/'$2'.complete_err' >&2\n      exit 1\n    fi\n    echo done ;;\n  release) echo gen=3 ;;\nesac\nexit 0\n",
                graph = graph_dir.display(),
            ),
        );
        script(
            &bin,
            "deedar",
            &format!(
                "#!/bin/sh\necho \"deedar $*\" >> '{log_s}'\ncase \"$1\" in\n  evidence)\n    case \"$2\" in\n      deed-bad*) echo \"deed $2 corrupted\" >&2; exit 1 ;;\n      *) echo \"deed $2 intact\"; exit 0 ;;\n    esac ;;\nesac\nexit 0\n"
            ),
        );
        script(
            &bin,
            "vissue",
            &format!(
                "#!/bin/sh\necho \"vissue $*\" >> '{log_s}'\ncase \"$1\" in\n  vote)\n    if [ -f '{votes}/'$2'.err' ]; then\n      cat '{votes}/'$2'.err' >&2\n      exit 1\n    fi\n    if [ -f '{votes}/'$2'.json' ]; then\n      cat '{votes}/'$2'.json'\n    else\n      printf '%s' '[]'\n    fi ;;\n  children)\n    if [ -f '{children}/'$2'.json' ]; then\n      cat '{children}/'$2'.json'\n    else\n      printf '%s' '[]'\n    fi ;;\nesac\nexit 0\n",
                votes = votes_dir.display(),
                children = children_dir.display(),
            ),
        );
        let file = tracker.join("Software/proj/issues.org");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&file, ORG).unwrap();
        let git = |args: &[&str]| {
            #[expect(
                clippy::disallowed_methods,
                reason = "starts a program outside git hook code"
            )]
            let out = Command::new("git")
                .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
                .arg("-C")
                .arg(&tracker)
                .args(args)
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("HOME", &tracker)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "git {args:?}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        };
        git(&["init", "-q", "-b", "main"]);
        git(&["config", "user.name", "Rohit Goswami"]);
        git(&["config", "user.email", "rgoswami@ieee.org"]);
        git(&["config", "commit.gpgsign", "false"]);
        git(&["config", "core.hooksPath", "/dev/null"]);
        let path = format!("{}:/usr/bin:/bin", bin.display());
        Self {
            root,
            tracker,
            home,
            path,
            log,
            votes_dir,
            children_dir,
            graph_dir,
        }
    }

    fn set_vote_error(&self, issue: &str) {
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a fixture ballot error that is not a git hook"
        )]
        std::fs::write(
            self.votes_dir.join(format!("{issue}.err")),
            "tracker down\n",
        )
        .unwrap();
    }

    fn set_votes(&self, issue: &str, ballots: &[(&str, &str)]) {
        let rows: Vec<serde_json::Value> = ballots
            .iter()
            .map(|(agent, choice)| serde_json::json!({"agent": agent, "choice": choice}))
            .collect();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a fixture ballot file that is not a git hook"
        )]
        std::fs::write(
            self.votes_dir.join(format!("{issue}.json")),
            serde_json::to_string(&rows).unwrap(),
        )
        .unwrap();
    }

    fn set_children(&self, issue: &str, children_json: &str) {
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a fixture children file that is not a git hook"
        )]
        std::fs::write(
            self.children_dir.join(format!("{issue}.json")),
            children_json,
        )
        .unwrap();
    }

    fn org(&self) -> String {
        std::fs::read_to_string(self.tracker.join("Software/proj/issues.org")).unwrap()
    }

    fn heading(&self, id: &str) -> String {
        let org = self.org();
        let at = org.find(&format!(":ID:         {id}")).unwrap();
        let start = org[..at].rfind("\n* ").unwrap();
        let end = org[at..].find("\n* ").map_or(org.len(), |e| at + e);
        org[start..end].to_string()
    }

    fn ljos(&self, seat: &str, args: &[&str], runner: bool) -> std::process::Output {
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ljos"));
        cmd.args(args)
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("PATH", &self.path)
            .env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", self.home.join(".config"))
            .env("XDG_STATE_HOME", self.home.join(".state"))
            .env("XDG_RUNTIME_DIR", self.root.join("run"))
            .env("VISSUE_ROOT", &self.tracker);
        seat_env::clear(&mut cmd);
        cmd.env("LJOS_SEAT", seat)
            .env("LJOS_TRACKER_GIT", "off")
            .env("PACKSET_URL", "off");
        if runner {
            cmd.env("CURSOR_AGENT", "1");
        }
        cmd.output().unwrap()
    }
}

/// Puts a directory's mode back when the test ends, including after a panic.
struct DirMode {
    path: PathBuf,
    mode: u32,
}

impl Drop for DirMode {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt as _;
        #[expect(
            clippy::disallowed_methods,
            reason = "restores a directory mode; `change_mode` cannot open mode `000`"
        )]
        let _ = std::fs::set_permissions(&self.path, std::fs::Permissions::from_mode(self.mode));
    }
}

fn text(out: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn finish_close(w: &World, seat: &str, issue: &str) -> std::process::Output {
    w.ljos(
        seat,
        &["finish", issue, "--close", "--gen", "2", "--assignee", seat],
        true,
    )
}

/// `ljos hook` under a runner, judging `line` and not running it.
fn hook_line(w: &World, session: &str, line: &str) -> Output {
    let payload = serde_json::json!({
        "hook_event_name": "PreToolUse",
        "session_id": session,
        "cwd": &w.root,
        "tool_name": "Bash",
        "tool_input": {"command": line},
    });
    let mut cmd = runner_cmd(w, &["hook"]);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(payload.to_string().as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn runner_cmd(w: &World, args: &[&str]) -> Command {
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ljos"));
    cmd.args(args)
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &w.path)
        .env("HOME", &w.home)
        .env("XDG_CONFIG_HOME", w.home.join(".config"))
        .env("XDG_STATE_HOME", w.home.join(".state"))
        .env("XDG_RUNTIME_DIR", w.root.join("run"))
        .env("VISSUE_ROOT", &w.tracker)
        .env("LJOS_TRACKER_GIT", "off")
        .env("PACKSET_URL", "off")
        .env("LJOS_ASK_PACK", "off")
        .env("LJOS_GUARD", "on")
        .env("LJOS_USER_RULES_SYNC", "off")
        .env("CURSOR_AGENT", "1");
    seat_env::clear(&mut cmd);
    cmd.stdin(Stdio::null());
    // SAFETY: setsid is async-signal-safe and the closure touches nothing
    // of the parent's.
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let _ = std::fs::create_dir_all(w.root.join("run"));
    cmd
}

fn runner_finish(w: &World, seat: &str, issue: &str) -> Output {
    runner_cmd(
        w,
        &["finish", issue, "--close", "--gen", "2", "--assignee", seat],
    )
    .env("LJOS_SEAT", seat)
    .output()
    .unwrap()
}

fn hook_allows(out: &Output) -> bool {
    out.status.success() && !ljos_cli::answer_denies(&String::from_utf8_lossy(&out.stdout))
}

fn log_updates(w: &World, issue: &str) -> usize {
    std::fs::read_to_string(&w.log)
        .unwrap_or_default()
        .matches(&format!("vissue update {issue} "))
        .count()
}

fn log_has_line(w: &World, line: &str) -> bool {
    std::fs::read_to_string(&w.log)
        .unwrap_or_default()
        .lines()
        .any(|have| have == line)
}

/// A non-TTY runner seat with no owner grant closes a regular work ticket
/// once a verified `deedar` deed and settled 2-voter consensus exist, and
/// also closes an already-returned `TODO` ticket whose claimdag node is `ready`.
#[test]
fn non_tty_runner_closes_regular_and_returned_tickets_with_verified_deed_and_consensus() {
    let w = World::new();
    w.set_votes("proj-own", &[("papers", "ship"), ("clerk", "ship")]);
    let closed = runner_finish(&w, "papers", "proj-own");
    let said = text(&closed);
    assert!(closed.status.success(), "verified runner close: {said}");
    assert!(
        said.contains("closed the ticket proj-own as DONE"),
        "{said}"
    );
    assert!(
        said.contains(
            "closed on verified deed deed-own1 and consensus (ship; counted papers for ship, clerk for ship)."
        ),
        "{said}"
    );
    let calls = std::fs::read_to_string(&w.log).unwrap();
    assert!(calls.contains("deedar evidence deed-own1"), "{calls}");
    assert!(
        calls.contains(
            "vissue note proj-own closed on verified deed deed-own1 and consensus (ship; counted papers for ship, clerk for ship)."
        ),
        "{calls}"
    );
    assert!(calls.contains("vissue update proj-own -s DONE"), "{calls}");

    // Already-returned TODO ticket whose claimdag node is `ready` (not held)
    // closes cleanly without needing a re-claim or `--gen`.
    let node_id = ljos_cli::work_id("proj-todo");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a fixture claimdag state file that is not a git hook"
    )]
    std::fs::write(
        w.graph_dir.join(format!("{node_id}.state")),
        format!(
            "{node_id}  ready  task  unset  gen=3  assignee=00000000000000000000000000000000  proj-todo\n"
        ),
    )
    .unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a fixture claimdag error file that is not a git hook"
    )]
    std::fs::write(
        w.graph_dir.join(format!("{node_id}.complete_err")),
        "complete: status ready\n",
    )
    .unwrap();
    w.set_votes("proj-todo", &[("papers", "ship"), ("judge:gpt-5", "ship")]);
    let todo = runner_cmd(&w, &["finish", "proj-todo", "--close"])
        .env("LJOS_SEAT", "papers")
        .output()
        .unwrap();
    let said = text(&todo);
    assert!(todo.status.success(), "returned TODO close: {said}");
    assert!(
        said.contains("closed the ticket proj-todo as DONE"),
        "{said}"
    );
    assert!(
        said.contains("closed on verified deed deed-todo1 and consensus (ship; counted papers for ship, judge:gpt-5 for ship)."),
        "{said}"
    );
    assert_eq!(log_updates(&w, "proj-todo"), 1);
}

/// Regular ticket `--close` fails closed (`close-unverified`, keeping claim
/// intact and writing nothing) on a missing deed, failing `deedar evidence`,
/// an explicit `:QUORUM: 3` that is short (0 ballots, 2 ballots, or 2
/// self-votes), split ballots, and every blocking choice. Three distinct
/// voters close without tagging `double_check`.
#[test]
fn regular_close_fails_closed_on_missing_or_invalid_deed_and_consensus() {
    let w = World::new();

    // 1. Missing deed.
    w.set_votes("proj-nodeed", &[("papers", "ship"), ("clerk", "ship")]);
    let missing_deed = runner_finish(&w, "papers", "proj-nodeed");
    let said = text(&missing_deed);
    assert!(missing_deed.status.success(), "{said}");
    assert!(!said.contains("label close-unverified"), "{said}");
    assert!(said.contains("deedar create"), "{said}");
    assert!(
        said.contains("ljos deed proj-nodeed --add ACCESSION"),
        "{said}"
    );
    assert!(said.contains("Nothing was written."), "{said}");
    assert_eq!(log_updates(&w, "proj-nodeed"), 0);
    assert!(w.heading("proj-nodeed").contains(":CLAIMED_BY: papers"));

    // 2. Failing `deedar evidence`.
    w.set_votes("proj-baddeed", &[("papers", "ship"), ("clerk", "ship")]);
    let bad_deed = runner_finish(&w, "papers", "proj-baddeed");
    let said = text(&bad_deed);
    assert!(bad_deed.status.success(), "{said}");
    assert!(!said.contains("label close-unverified"), "{said}");
    assert!(said.contains("deedar create"), "{said}");
    assert!(
        said.contains("ljos deed proj-baddeed --add ACCESSION"),
        "{said}"
    );
    assert!(said.contains("Nothing was written."), "{said}");
    assert_eq!(log_updates(&w, "proj-baddeed"), 0);
    assert!(w.heading("proj-baddeed").contains(":CLAIMED_BY: papers"));

    // 3. Explicit `:QUORUM: 3` with 0 ballots, then 2 ballots, then 2 self-votes.
    let zero_q3 = runner_finish(&w, "papers", "proj-q3");
    let said = text(&zero_q3);
    assert!(zero_q3.status.success(), "{said}");
    assert!(said.contains("0 of 3"), "{said}");
    assert!(said.contains("Nothing was written."), "{said}");
    assert_eq!(log_updates(&w, "proj-q3"), 0);
    assert!(w.heading("proj-q3").contains(":CLAIMED_BY: papers"));

    w.set_votes("proj-q3", &[("papers", "ship"), ("clerk", "ship")]);
    let under_q3 = runner_finish(&w, "papers", "proj-q3");
    let said = text(&under_q3);
    assert!(under_q3.status.success(), "{said}");
    assert!(said.contains("2 of 3"), "{said}");
    assert!(said.contains("Nothing was written."), "{said}");
    assert_eq!(log_updates(&w, "proj-q3"), 0);

    w.set_votes("proj-q3", &[("papers", "ship"), ("papers@sess2", "ship")]);
    let self_q3 = runner_finish(&w, "papers", "proj-q3");
    let said = text(&self_q3);
    assert!(self_q3.status.success(), "{said}");
    assert!(said.contains("1 of 3"), "{said}");
    assert!(said.contains("Nothing was written."), "{said}");
    assert_eq!(log_updates(&w, "proj-q3"), 0);

    w.set_votes(
        "proj-q3",
        &[
            ("papers", "ship"),
            ("reviewer", "ship"),
            ("judge:gpt-5", "ship"),
        ],
    );
    let pass_q3 = runner_finish(&w, "papers", "proj-q3");
    let said = text(&pass_q3);
    assert!(pass_q3.status.success(), "{said}");
    assert!(said.contains("closed the ticket proj-q3 as DONE"), "{said}");
    assert!(said.contains("and consensus ("), "{said}");
    assert!(!said.contains("single caller"), "{said}");
    assert!(!said.contains("double_check"), "{said}");
    assert!(
        log_has_line(&w, "vissue update proj-q3 -s DONE"),
        "{}",
        std::fs::read_to_string(&w.log).unwrap()
    );
    assert_eq!(log_updates(&w, "proj-q3"), 1);

    // 4. Split ballots.
    w.set_votes("proj-own", &[("papers", "ship"), ("clerk", "hold")]);
    let split = runner_finish(&w, "papers", "proj-own");
    let said = text(&split);
    assert!(split.status.success(), "{said}");
    assert!(said.contains("split"), "{said}");
    assert!(said.contains("ljos vote proj-own <choice>"), "{said}");
    assert!(said.contains("Nothing was written."), "{said}");
    assert_eq!(log_updates(&w, "proj-own"), 0);

    // 5. Blocking choices (case-insensitive).
    for choice in ["revise", "REVISE", "reject", "block", "hold", "no", "fail"] {
        w.set_votes("proj-own", &[("papers", choice), ("clerk", choice)]);
        let blocked = runner_finish(&w, "papers", "proj-own");
        let said = text(&blocked);
        assert!(blocked.status.success(), "{choice}: {said}");
        assert!(said.contains("blocking choice"), "{choice}: {said}");
        assert!(said.contains("Nothing was written."), "{choice}: {said}");
        assert_eq!(log_updates(&w, "proj-own"), 0, "{choice} closed");
    }
    assert!(w.heading("proj-own").contains(":CLAIMED_BY: papers"));
}

/// A regular ticket with a verified deed closes from one caller when no
/// explicit quorum of 2 or more is set: zero ballots, one ballot, or a
/// self-vote only. The close is tagged `double_check`.
#[test]
fn regular_ticket_closes_on_a_verified_deed_by_a_single_caller() {
    let w = World::new();

    let zero = runner_finish(&w, "papers", "proj-own");
    let said = text(&zero);
    assert!(zero.status.success(), "{said}");
    assert!(
        said.contains("closed the ticket proj-own as DONE"),
        "{said}"
    );
    assert!(
        said.contains(
            "closed on verified deed deed-own1 by single caller papers; tagged double_check for follow-up review."
        ),
        "{said}"
    );
    assert!(
        log_has_line(&w, "vissue update proj-own -s DONE -t double_check"),
        "{}",
        std::fs::read_to_string(&w.log).unwrap()
    );

    w.set_votes("proj-else", &[("clerk", "ship")]);
    let one = runner_finish(&w, "inky", "proj-else");
    let said = text(&one);
    assert!(one.status.success(), "{said}");
    assert!(
        said.contains("closed the ticket proj-else as DONE"),
        "{said}"
    );
    assert!(
        said.contains(
            "closed on verified deed deed-else1 by single caller inky (counted clerk for ship); tagged double_check for follow-up review."
        ),
        "{said}"
    );
    assert!(
        log_has_line(&w, "vissue update proj-else -s DONE -t double_check"),
        "{}",
        std::fs::read_to_string(&w.log).unwrap()
    );

    w.set_votes("proj-self", &[("papers", "ship"), ("papers@sess2", "ship")]);
    let self_only = runner_finish(&w, "papers", "proj-self");
    let said = text(&self_only);
    assert!(self_only.status.success(), "{said}");
    assert!(
        said.contains("closed the ticket proj-self as DONE"),
        "{said}"
    );
    assert!(
        said.contains(
            "by single caller papers (counted papers for ship, papers@sess2 for ship); tagged double_check for follow-up review."
        ),
        "{said}"
    );
    assert!(
        log_has_line(&w, "vissue update proj-self -s DONE -t double_check"),
        "{}",
        std::fs::read_to_string(&w.log).unwrap()
    );
}

/// Two distinct `judge:` ballots, and two distinct `persona:` ballots, each
/// meet an explicit quorum of 2. They are not one voter, so the close is
/// consensus and is not tagged `double_check`.
#[test]
fn distinct_judge_and_persona_ballots_close_quorum_two_without_double_check() {
    let w = World::new();
    w.set_votes(
        "proj-judges",
        &[("judge:model-a", "ship"), ("judge:model-b", "ship")],
    );
    let judges = runner_finish(&w, "papers", "proj-judges");
    let said = text(&judges);
    assert!(judges.status.success(), "{said}");
    assert!(
        said.contains("closed the ticket proj-judges as DONE"),
        "{said}"
    );
    assert!(
        said.contains(
            "closed on verified deed deed-judges and consensus (ship; counted judge:model-a for ship, judge:model-b for ship)."
        ),
        "{said}"
    );
    assert!(!said.contains("1 of 2"), "{said}");
    assert!(!said.contains("Nothing was written."), "{said}");
    assert!(!said.contains("single caller"), "{said}");
    assert!(!said.contains("double_check"), "{said}");
    let calls = std::fs::read_to_string(&w.log).unwrap();
    assert!(
        log_has_line(&w, "vissue update proj-judges -s DONE"),
        "{calls}"
    );
    assert!(
        !calls.contains("vissue update proj-judges -s DONE -t double_check"),
        "{calls}"
    );

    w.set_votes(
        "proj-personas",
        &[
            ("persona:saddle:inky", "ship"),
            ("persona:flint:reviewer", "ship"),
        ],
    );
    let personas = runner_finish(&w, "papers", "proj-personas");
    let said = text(&personas);
    assert!(personas.status.success(), "{said}");
    assert!(
        said.contains("closed the ticket proj-personas as DONE"),
        "{said}"
    );
    assert!(
        said.contains(
            "closed on verified deed deed-personas and consensus (ship; counted persona:saddle:inky for ship, persona:flint:reviewer for ship)."
        ),
        "{said}"
    );
    assert!(!said.contains("1 of 2"), "{said}");
    assert!(!said.contains("Nothing was written."), "{said}");
    assert!(!said.contains("single caller"), "{said}");
    assert!(!said.contains("double_check"), "{said}");
    let calls = std::fs::read_to_string(&w.log).unwrap();
    assert!(
        log_has_line(&w, "vissue update proj-personas -s DONE"),
        "{calls}"
    );
    assert!(
        !calls.contains("vissue update proj-personas -s DONE -t double_check"),
        "{calls}"
    );
}

/// Settled consensus on a ticket already tagged `double_check` removes the tag.
#[test]
fn settled_consensus_untags_double_check() {
    let w = World::new();
    w.set_votes("proj-dchk", &[("papers", "ship"), ("clerk", "ship")]);
    let closed = runner_finish(&w, "papers", "proj-dchk");
    let said = text(&closed);
    assert!(closed.status.success(), "{said}");
    assert!(
        said.contains("closed the ticket proj-dchk as DONE"),
        "{said}"
    );
    assert!(
        said.contains(
            "closed on verified deed deed-dchk and consensus (ship; counted papers for ship, clerk for ship)."
        ),
        "{said}"
    );
    assert!(!said.contains("single caller"), "{said}");
    assert!(
        log_has_line(&w, "vissue update proj-dchk -s DONE --untag double_check"),
        "{}",
        std::fs::read_to_string(&w.log).unwrap()
    );
    assert!(!std::fs::read_to_string(&w.log)
        .unwrap()
        .contains("-t double_check"));
}

#[test]
fn sample_audits_one_eligible_ticket_without_writing() {
    let w = World::new();
    let path = w.tracker.join("Software/proj/issues.org");
    let org = w.org().replace(
        "* STARTED [#C] already tagged",
        "* DONE [#C] already tagged",
    );
    #[expect(
        clippy::disallowed_methods,
        reason = "sets the tagged fixture ticket to its completed state"
    )]
    std::fs::write(path, &org).unwrap();
    script(
        &w.root.join("bin"),
        "vissue",
        &format!(
            r#"#!/bin/sh
echo "vissue $*" >> '{}'
case "$*" in
    'list --project proj --state DONE --tag double_check --json')
        echo '[{{"id":"proj-dchk","state":"DONE","project":"proj"}}]' ;;
    'vote proj-dchk --json') echo '[]' ;;
    *) exit 1 ;;
esac
"#,
            w.log.display()
        ),
    );
    let args = ["audit", "--sample", "proj", "--round", "2", "--json"];
    let run = w.ljos("papers", &args, false);
    assert!(run.status.success(), "{}", text(&run));
    let report: serde_json::Value = serde_json::from_slice(&run.stdout).unwrap();
    assert_eq!(report["issue"], "proj-dchk");
    assert_eq!(report["deeds"][0]["accession"], "deed-dchk");
    assert!(report["notes"]
        .to_string()
        .contains("Sample round 2 from 1"));
    assert_eq!(w.org(), org);
    let calls = std::fs::read_to_string(&w.log).unwrap();
    assert!(!calls.contains("vissue update"), "{calls}");
    assert!(!calls.contains("vissue note"), "{calls}");
    assert!(!calls.contains("claimdag complete"), "{calls}");
    assert!(!calls.contains("vissue consensus"), "{calls}");
}

#[test]
fn sample_rejects_a_stale_ticket_and_invalid_rounds() {
    let w = World::new();
    script(
        &w.root.join("bin"),
        "vissue",
        r#"#!/bin/sh
echo '[{"id":"proj-own","state":"DONE","project":"proj"}]'
"#,
    );
    for args in [
        vec!["audit", "--sample", "proj", "--round", "1"],
        vec!["audit", "--sample", "proj", "--round", "0"],
        vec!["audit", "--sample", "proj"],
        vec!["audit", "proj-own", "--sample", "proj", "--round", "1"],
        vec!["audit", "proj-own", "--round", "1"],
    ] {
        let run = w.ljos("papers", &args, false);
        assert!(!run.status.success(), "{args:?}: {}", text(&run));
    }
}

#[test]
fn malformed_ballots_cannot_become_a_solo_close() {
    for invalid in [
        "",
        "[",
        "null",
        "{}",
        "[null]",
        r#"[{"agent":"clerk"}]"#,
        r#"[{"agent":" ","choice":"block"}]"#,
        r#"[{"agent":"clerk","choice":" "},{"agent":"papers","choice":"ship"}]"#,
    ] {
        let w = World::new();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a malformed tracker response to the fixture"
        )]
        std::fs::write(w.votes_dir.join("proj-own.json"), invalid).unwrap();
        let refused = runner_finish(&w, "papers", "proj-own");
        let said = text(&refused);
        assert!(said.contains("Nothing was written."), "{invalid:?}: {said}");
        assert!(said.contains("ballots"), "{said}");
        assert_eq!(log_updates(&w, "proj-own"), 0);
        assert!(w.heading("proj-own").contains(":CLAIMED_BY: papers"));
        assert!(!std::fs::read_to_string(&w.log)
            .unwrap()
            .contains("claimdag complete"));
    }
}

#[test]
fn an_unreadable_vote_stops_cancellation() {
    let w = World::new();
    w.set_vote_error("proj-own");
    let result = w.ljos(
        "papers",
        &["finish", "proj-own", "--status", "cancelled", "--close"],
        true,
    );
    let said = text(&result);
    assert!(said.contains("Nothing was written."), "{said}");
    assert_eq!(log_updates(&w, "proj-own"), 0);
    assert!(w.heading("proj-own").contains(":CLAIMED_BY: papers"));
}

fn audit_json(w: &World, issue: &str, success: bool) -> serde_json::Value {
    let result = w.ljos("papers", &["audit", issue, "--json"], false);
    assert_eq!(result.status.success(), success, "{}", text(&result));
    let report: serde_json::Value = serde_json::from_slice(&result.stdout)
        .unwrap_or_else(|err| panic!("{err}: {}", text(&result)));
    assert_eq!(report["ok"], success, "{report}");
    report
}

#[test]
fn a_settled_distribution_cannot_clear_an_objection_on_closed_work() {
    for (votes, choice, pass, winner) in [
        (vec![("papers", "ship")], "ship", true, None),
        (vec![("papers", "hold")], "hold", false, None),
        (
            vec![("papers", "ship"), ("clerk", "hold")],
            "ship",
            false,
            None,
        ),
        (
            vec![("papers", "ship"), ("clerk", "ship")],
            "ship",
            true,
            Some("ship"),
        ),
    ] {
        let w = World::new();
        let org = w.org().replace(
            "* STARTED [#C] already tagged",
            "* DONE [#C] already tagged",
        );
        #[expect(
            clippy::disallowed_methods,
            reason = "sets the tagged fixture ticket to its completed state"
        )]
        std::fs::write(w.tracker.join("Software/proj/issues.org"), &org).unwrap();
        w.set_votes("proj-dchk", &votes);
        script(
            &w.root.join("bin"),
            "vissue",
            &format!(
                r#"#!/bin/sh
case "$1" in
    vote) cat '{}/proj-dchk.json' ;;
    consensus) echo '{{"settling":"agreed","choices":["{choice}"],"consensus":[1.0]}}' ;;
    *) exit 1 ;;
esac
"#,
                w.votes_dir.display()
            ),
        );
        let report = audit_json(&w, "proj-dchk", pass);
        assert_eq!(report["consensus_winner"].as_str(), winner, "{report}");
        if pass && winner.is_none() {
            assert!(report["consensus_ok"].is_null(), "{report}");
            assert!(report["notes"].to_string().contains("solo"), "{report}");
        } else {
            assert_eq!(report["consensus_ok"], pass, "{report}");
        }
        assert_eq!(w.org(), org);
    }
}

#[test]
fn audit_checks_the_latest_signature_on_the_ticket_against_its_pin() {
    use ljos_cli::ballot_sig;

    let w = World::new();
    let issue = "proj-dchk";
    let org = w.org().replace(
        "* STARTED [#C] already tagged",
        "* DONE [#C] already tagged",
    );
    let write = |path: &str, text: &str| {
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a private tracker fixture"
        )]
        std::fs::write(w.tracker.join(path), text).unwrap();
    };
    write("Software/proj/issues.org", &org);
    script(
        &w.root.join("bin"),
        "vissue",
        r#"#!/bin/sh
test "$1" = vote || exit 1
echo '[{"agent":"clerk","choice":"hold"},{"agent":"clerk","choice":"ship","sig":"yes","signature":"yes"}]'
"#,
    );
    let layout = vissue_core::Layout::new(w.tracker.clone(), "Software");
    let note = |text: &str| vissue_core::ops::note(&layout, issue, text).unwrap();
    let key = ed25519_dalek::SigningKey::from_bytes(&[11; 32]);
    let public = hex::encode(key.verifying_key().to_bytes());
    let pin = format!("clerk {public}\n");
    let sign =
        |id: &str, choice: &str| ballot_sig::sign_bound(&key, id, "clerk", choice, "reader", "-");
    let check = |n: usize| {
        let before = w.org();
        let report = audit_json(&w, issue, true);
        assert_eq!(report["ballots"], 1, "{report}");
        assert_eq!(report["signed_ballots"], n, "{report}");
        assert!(report["consensus_ok"].is_null(), "{report}");
        assert_eq!(w.org(), before);
        report
    };

    let pins = ".ljos-seat-keys";
    assert_eq!(check(0)["verdict"], "warn");
    note(&sign(issue, "ship"));
    check(0);
    write(pins, &pin);
    check(1);
    write(pins, &format!("{pin}reviewer {public}\n"));
    check(0);
    write(pins, &format!("{pin}{pin}"));
    assert!(check(0)["notes"].to_string().contains("signing pins"));
    write(pins, &pin);
    note(&sign("proj-own", "ship"));
    check(0);
    note(&sign(issue, "hold"));
    check(0);
    note(&sign(issue, "ship"));
    check(1);
    note(&ballot_sig::withdrawn_line("clerk", "reader", "-"));
    check(0);
    note(&sign(issue, "ship"));
    check(1);
}

#[test]
fn audit_distinguishes_a_read_error_from_no_ballots() {
    let w = World::new();
    let empty = audit_json(&w, "proj-own", true);
    assert!(empty["consensus_ok"].is_null(), "{empty}");
    w.set_vote_error("proj-own");
    let broken = audit_json(&w, "proj-own", false);
    assert_eq!(broken["consensus_ok"], false, "{broken}");
    assert!(broken["notes"].to_string().contains("ballots unreadable"));
    assert_eq!(log_updates(&w, "proj-own"), 0);
}

#[test]
fn audit_requires_agreement_and_reports_the_choice() {
    for (reply, pass) in [
        (r#"{"settling":"split","consensus":null}"#, false),
        (
            r#"{"settling":"agreed","choices":["a","b"],"consensus":[0.5,0.5]}"#,
            false,
        ),
        (
            r#"{"settling":"agreed","choices":["ship"],"consensus":[1.0]}"#,
            true,
        ),
        ("{}", false),
    ] {
        let w = World::new();
        script(
            &w.root.join("bin"),
            "vissue",
            &format!(
                "#!/bin/sh\ncase \"$1\" in\n vote) echo '[{{\"agent\":\"clerk\",\"choice\":\"ship\"}},{{\"agent\":\"papers\",\"choice\":\"ship\"}}]' ;;\n consensus) echo '{reply}' ;;\n *) exit 1 ;;\nesac\n"
            ),
        );
        let report = audit_json(&w, "proj-own", pass);
        assert_eq!(report["consensus_ok"], pass, "{report}");
        if pass {
            assert_eq!(report["consensus_winner"], "ship");
        } else {
            assert!(report["consensus_winner"].is_null());
        }
    }
}

/// A `vissue vote` that errors still fails closed. A missing ballot list is
/// not the same as an unreadable one.
#[test]
fn broken_vote_read_still_fails_closed() {
    let w = World::new();
    w.set_vote_error("proj-own");
    let refused = runner_finish(&w, "papers", "proj-own");
    let said = text(&refused);
    assert!(refused.status.success(), "{said}");
    assert!(!said.contains("label close-unverified"), "{said}");
    assert!(said.contains("could not read consensus ballots"), "{said}");
    assert!(said.contains("Nothing was written."), "{said}");
    assert!(!said.contains("closed the ticket"), "{said}");
    assert_eq!(log_updates(&w, "proj-own"), 0);
    assert!(w.heading("proj-own").contains(":CLAIMED_BY: papers"));
    let calls = std::fs::read_to_string(&w.log).unwrap();
    assert!(!calls.contains("vissue note proj-own"), "{calls}");
    assert!(!calls.contains("vissue update proj-own"), "{calls}");
}

/// A configured solo-seat roster (`vissue.toml` with 1 seat) uses quorum 1.
#[test]
fn solo_seat_roster_closes_with_one_ballot_and_verified_deed() {
    let w = World::new();
    let add = w.ljos("papers", &["seat", "add", "papers"], false);
    assert!(add.status.success(), "{}", text(&add));
    w.set_votes("proj-own", &[("papers", "ship")]);
    let closed = runner_finish(&w, "papers", "proj-own");
    let said = text(&closed);
    assert!(closed.status.success(), "{said}");
    assert!(
        said.contains("closed the ticket proj-own as DONE"),
        "{said}"
    );
    assert_eq!(log_updates(&w, "proj-own"), 1);
}

/// `--status cancelled --close` closes as `CANCELLED` without a deed, still
/// refusing open children and split ballots.
#[test]
fn cancelled_close_needs_no_deed_but_refuses_open_children_and_split_ballots() {
    let w = World::new();

    // Open child blocks cancellation.
    w.set_children(
        "proj-nodeed",
        r#"[{"id":"proj-child1","state":"TODO","title":"still open"}]"#,
    );
    let open_child = runner_cmd(
        &w,
        &[
            "finish",
            "proj-nodeed",
            "--status",
            "cancelled",
            "--close",
            "--gen",
            "2",
            "--assignee",
            "papers",
        ],
    )
    .env("LJOS_SEAT", "papers")
    .output()
    .unwrap();
    let said = text(&open_child);
    assert!(said.contains("open child"), "{said}");
    assert!(said.contains("proj-child1"), "{said}");
    assert!(said.contains("Nothing was written"), "{said}");
    assert_eq!(log_updates(&w, "proj-nodeed"), 0);

    // Split ballots block cancellation even after children close.
    w.set_children("proj-nodeed", "[]");
    w.set_votes("proj-nodeed", &[("papers", "drop"), ("clerk", "keep")]);
    let split = runner_cmd(
        &w,
        &[
            "finish",
            "proj-nodeed",
            "--status",
            "cancelled",
            "--close",
            "--gen",
            "2",
            "--assignee",
            "papers",
        ],
    )
    .env("LJOS_SEAT", "papers")
    .output()
    .unwrap();
    let said = text(&split);
    assert!(said.contains("split"), "{said}");
    assert!(said.contains("Nothing was written."), "{said}");
    assert_eq!(log_updates(&w, "proj-nodeed"), 0);

    // No open children and no ballots (and no deed!) closes as CANCELLED.
    w.set_votes("proj-nodeed", &[]);
    let ok = runner_cmd(
        &w,
        &[
            "finish",
            "proj-nodeed",
            "--status",
            "cancelled",
            "--close",
            "--gen",
            "2",
            "--assignee",
            "papers",
        ],
    )
    .env("LJOS_SEAT", "papers")
    .output()
    .unwrap();
    let said = text(&ok);
    assert!(ok.status.success(), "{said}");
    assert!(
        said.contains("closed the ticket proj-nodeed as CANCELLED"),
        "{said}"
    );
    let calls = std::fs::read_to_string(&w.log).unwrap();
    assert!(
        calls.contains("vissue update proj-nodeed -s CANCELLED"),
        "{calls}"
    );
}

/// Decision tickets require settled consensus meeting quorum (never bypassed
/// by terminal presence or legacy close grants) and verify cited `:DEEDS:`
/// when present.
#[test]
fn decision_ticket_close_enforces_consensus_and_optional_deed_verification() {
    let w = World::new();
    for name in ["clerk", "papers"] {
        let out = w.ljos("clerk", &["seat", "add", name], false);
        assert!(out.status.success(), "add {name}: {}", text(&out));
    }
    // Even with a legacy cross-seat close grant, decision close still enforces consensus.
    let grant = w.ljos(
        "clerk",
        &[
            "seat",
            "grant",
            "papers",
            "close=proj-dec1",
            "--quote",
            "legacy grant",
            "--at",
            "2026-10-29T00:00:00Z",
            "--via",
            "clerk",
        ],
        false,
    );
    assert!(grant.status.success(), "{}", text(&grant));

    // 0 ballots -> refused even when runner=false.
    let zero = w.ljos(
        "papers",
        &[
            "finish",
            "proj-dec1",
            "--close",
            "--gen",
            "2",
            "--assignee",
            "papers",
        ],
        false,
    );
    let said = text(&zero);
    assert!(zero.status.success(), "{said}");
    assert!(said.contains("Nothing was written."), "{said}");
    assert!(said.contains("ljos vote proj-dec1 <choice>"), "{said}");
    assert_eq!(log_updates(&w, "proj-dec1"), 0);

    // 2 settled ballots, no deeds -> closes cleanly as DONE.
    w.set_votes("proj-dec1", &[("papers", "keep"), ("clerk", "keep")]);
    let ok = runner_finish(&w, "papers", "proj-dec1");
    let said = text(&ok);
    assert!(ok.status.success(), "{said}");
    assert!(
        said.contains("closed the ticket proj-dec1 as DONE"),
        "{said}"
    );
    assert!(
        said.contains("closed on consensus (keep; counted papers for keep, clerk for keep)."),
        "{said}"
    );
    assert_eq!(log_updates(&w, "proj-dec1"), 1);

    // Cited bad deed on a decision ticket -> refused even with settled consensus.
    w.set_votes("proj-decbad", &[("papers", "keep"), ("clerk", "keep")]);
    let bad = runner_finish(&w, "papers", "proj-decbad");
    let said = text(&bad);
    assert!(bad.status.success(), "{said}");
    assert!(said.contains("deedar evidence"), "{said}");
    assert!(said.contains("Nothing was written."), "{said}");
    assert_eq!(log_updates(&w, "proj-decbad"), 0);

    // Cited valid deed + settled consensus on a decision ticket -> closes as DONE.
    w.set_votes("proj-decok", &[("papers", "keep"), ("clerk", "keep")]);
    let good = runner_finish(&w, "papers", "proj-decok");
    let said = text(&good);
    assert!(good.status.success(), "{said}");
    assert!(
        said.contains("closed the ticket proj-decok as DONE"),
        "{said}"
    );
    assert!(
        said.contains("closed on verified deed deed-dec1 and consensus (keep; counted papers for keep, clerk for keep)."),
        "{said}"
    );
    assert_eq!(log_updates(&w, "proj-decok"), 1);
}

/// MCP `ljos_finish` exposes `close: true`, closing a ticket when a deed and
/// consensus verify, closing a deed-backed regular ticket with no ballots
/// as a single caller tagged `double_check`, refusing with `isError` when
/// the deed is missing, and keeping the ticket open when `close` is omitted.
#[test]
fn mcp_finish_close_succeeds_with_evidence_and_refuses_without() {
    let w = World::new();
    w.set_votes("proj-own", &[("papers", "ship"), ("clerk", "ship")]);
    w.set_votes("proj-nodeed", &[("papers", "ship"), ("clerk", "ship")]);
    // proj-else has deed-else1 and no ballots: a single caller may close it.

    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut child = Command::new(env!("CARGO_BIN_EXE_ljos-mcp"))
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &w.path)
        .env("HOME", &w.home)
        .env("XDG_CONFIG_HOME", w.home.join(".config"))
        .env("XDG_STATE_HOME", w.home.join(".state"))
        .env("XDG_RUNTIME_DIR", w.root.join("run"))
        .env("VISSUE_ROOT", &w.tracker)
        .env("LJOS_SEAT", "papers")
        .env("LJOS_TRACKER_GIT", "off")
        .env("PACKSET_URL", "off")
        .env("LJOS_HOOKD", "off")
        .env("LJOS_MCP_ORPHAN_IDLE", "off")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(&w.root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let (tx, lines) = mpsc::channel();
    std::thread::spawn(move || {
        let mut stdout = BufReader::new(stdout);
        let mut line = String::new();
        while stdout.read_line(&mut line).unwrap_or(0) > 0 {
            if tx.send(line.clone()).is_err() {
                break;
            }
            line.clear();
        }
    });
    let mut send = |value: serde_json::Value| {
        writeln!(stdin, "{value}").unwrap();
        stdin.flush().unwrap();
    };
    let recv_id = |want: u64| -> serde_json::Value {
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        while std::time::Instant::now() < deadline {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            let Ok(line) = lines.recv_timeout(left.max(Duration::from_millis(1))) else {
                break;
            };
            let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else {
                continue;
            };
            if value["id"] == want {
                return value;
            }
        }
        panic!("no MCP response for id {want}");
    };
    let reply_text = |value: &serde_json::Value| -> String {
        value["result"]["content"]
            .as_array()
            .map(|blocks| {
                blocks
                    .iter()
                    .filter_map(|block| block["text"].as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default()
    };

    send(serde_json::json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "seat-close-test", "version": "0"}
        }
    }));
    let _ = recv_id(1);
    send(serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));

    // 1. close: true with verified deed + consensus succeeds.
    send(serde_json::json!({
        "jsonrpc": "2.0", "id": 2, "method": "tools/call",
        "params": {
            "name": "ljos_finish",
            "arguments": {"seat": "papers", "issue": "proj-own", "close": true}
        }
    }));
    let ok = recv_id(2);
    let ok_text = reply_text(&ok);
    assert_ne!(ok["result"]["isError"], true, "{ok_text}");
    assert!(
        ok_text.contains("closed the ticket proj-own as DONE"),
        "{ok_text}"
    );
    assert!(
        ok_text.contains("closed on verified deed deed-own1 and consensus"),
        "{ok_text}"
    );
    assert!(!ok_text.contains("was not closed:"), "{ok_text}");
    assert_eq!(log_updates(&w, "proj-own"), 1);

    // 2. close: true without a deed refuses with isError and keeps claim.
    send(serde_json::json!({
        "jsonrpc": "2.0", "id": 3, "method": "tools/call",
        "params": {
            "name": "ljos_finish",
            "arguments": {"seat": "papers", "issue": "proj-nodeed", "close": true}
        }
    }));
    let no_deed = recv_id(3);
    let no_deed_text = reply_text(&no_deed);
    assert_eq!(no_deed["result"]["isError"], true, "{no_deed_text}");
    assert!(no_deed_text.contains("deedar create"), "{no_deed_text}");
    assert!(
        no_deed_text.contains("Nothing was written."),
        "{no_deed_text}"
    );
    assert_eq!(log_updates(&w, "proj-nodeed"), 0);
    assert!(w.heading("proj-nodeed").contains(":CLAIMED_BY: papers"));

    // 3. close: true with a verified deed and no ballots tags double_check.
    send(serde_json::json!({
        "jsonrpc": "2.0", "id": 4, "method": "tools/call",
        "params": {
            "name": "ljos_finish",
            "arguments": {"seat": "inky", "issue": "proj-else", "close": true}
        }
    }));
    let single = recv_id(4);
    let single_text = reply_text(&single);
    assert_ne!(single["result"]["isError"], true, "{single_text}");
    assert!(
        single_text.contains("closed the ticket proj-else as DONE"),
        "{single_text}"
    );
    assert!(single_text.contains("by single caller"), "{single_text}");
    assert!(
        single_text.contains("tagged double_check for follow-up review."),
        "{single_text}"
    );
    assert!(
        log_has_line(&w, "vissue update proj-else -s DONE -t double_check"),
        "{}",
        std::fs::read_to_string(&w.log).unwrap()
    );

    // 4. close omitted leaves ticket open and names close=true.
    send(serde_json::json!({
        "jsonrpc": "2.0", "id": 5, "method": "tools/call",
        "params": {
            "name": "ljos_finish",
            "arguments": {"seat": "clerk", "issue": "proj-clerk"}
        }
    }));
    let open = recv_id(5);
    let open_text = reply_text(&open);
    assert_ne!(open["result"]["isError"], true, "{open_text}");
    assert!(
        open_text.contains("ticket proj-clerk was not closed: pass close=true or run `ljos finish proj-clerk --close`"),
        "{open_text}"
    );
    assert!(
        !open_text.contains("ljos_finish does not close a ticket"),
        "{open_text}"
    );

    let _ = child.kill();
    let _ = child.wait();
}

/// The hook allows `ljos finish ID --close`, finish enforces evidence +
/// consensus, and a raw `vissue close` under a runner warns naming `finish`.
#[test]
fn finish_close_passes_the_hook_and_unverified_close_stays_open() {
    let w = World::new();
    w.set_votes("proj-own", &[("papers", "ship"), ("clerk", "ship")]);

    let line = "LJOS_SEAT=papers ljos finish proj-own --close";
    let judged = hook_line(&w, "evidence-close-own", line);
    let said = text(&judged);
    assert!(hook_allows(&judged), "finish close was refused:\n{said}");

    let closed = runner_finish(&w, "papers", "proj-own");
    let said = text(&closed);
    assert!(closed.status.success(), "verified finish: {said}");
    assert!(said.contains("closed on verified deed deed-own1"), "{said}");
    let calls = std::fs::read_to_string(&w.log).unwrap();
    assert!(calls.contains("vissue update proj-own -s DONE"), "{calls}");

    let bare = "LJOS_SEAT=clerk ljos finish proj-clerk --close";
    let judged = hook_line(&w, "evidence-close-none", bare);
    let said = text(&judged);
    assert!(
        hook_allows(&judged),
        "unverified close was refused before finish:\n{said}"
    );
    let refused = runner_finish(&w, "clerk", "proj-clerk");
    let said = text(&refused);
    assert!(refused.status.success(), "unverified close wrote: {said}");
    assert!(!said.contains("label close-unverified"), "{said}");
    assert!(said.contains("deedar create"), "{said}");
    assert!(said.contains("Nothing was written."), "{said}");
    assert_eq!(
        log_updates(&w, "proj-clerk"),
        0,
        "an unverified close wrote"
    );

    let raw = hook_line(&w, "evidence-close-raw", "vissue close proj-clerk");
    let said = text(&raw);
    assert!(hook_allows(&raw), "raw close was refused:\n{said}");
    assert!(
        said.contains("warning: "),
        "raw close had no warning:\n{said}"
    );
    assert!(
        said.contains("ljos finish proj-clerk"),
        "raw close did not name finish:\n{said}"
    );
    assert!(
        !said.contains("--close"),
        "raw close named the flag:\n{said}"
    );
    assert_eq!(log_updates(&w, "proj-clerk"), 0, "a raw close wrote");
}

/// A second `close=ID` self-grant that leaves an open ticket off the list
/// names `close=proj-else,proj-filed` and writes nothing.
#[test]
fn a_named_self_grant_that_omits_an_open_ticket_writes_nothing() {
    let w = World::new();
    for name in ["clerk", "papers"] {
        let out = w.ljos("clerk", &["seat", "add", name], false);
        assert!(out.status.success(), "add {name}: {}", text(&out));
    }
    let quote = "Yes, close proj-else when CI is green";
    let at = "2026-10-29T00:00:00Z";
    let granted = w.ljos(
        "papers",
        &[
            "seat",
            "grant",
            "papers",
            "close=proj-else",
            "--quote",
            quote,
            "--at",
            at,
            "--via",
            "papers",
        ],
        false,
    );
    assert!(granted.status.success(), "first grant: {}", text(&granted));
    let before = std::fs::read_to_string(w.tracker.join("vissue.toml")).unwrap();

    let second = w.ljos(
        "papers",
        &[
            "seat",
            "grant",
            "papers",
            "close=proj-filed",
            "--quote",
            "Yes, close proj-filed too",
            "--at",
            at,
            "--via",
            "papers",
        ],
        false,
    );
    let said = text(&second);
    assert!(
        said.contains("close=proj-else,proj-filed"),
        "second grant: {said}"
    );
    assert!(said.contains("Nothing was written"), "{said}");
    let after = std::fs::read_to_string(w.tracker.join("vissue.toml")).unwrap();
    assert_eq!(after, before, "the second grant wrote\n{said}");
}

/// `papers` has honored `close=proj-else`. `clerk` records `close=own`.
/// The line names `proj-else`, and the roster row stays.
#[test]
fn a_close_own_grant_over_an_unowned_open_ticket_writes_nothing() {
    let w = World::new();
    for name in ["clerk", "papers"] {
        let out = w.ljos("clerk", &["seat", "add", name], false);
        assert!(out.status.success(), "add {name}: {}", text(&out));
    }
    let quote = "Yes, close proj-else when CI is green";
    let at = "2026-10-29T00:00:00Z";
    let granted = w.ljos(
        "papers",
        &[
            "seat",
            "grant",
            "papers",
            "close=proj-else",
            "--quote",
            quote,
            "--at",
            at,
            "--via",
            "papers",
        ],
        false,
    );
    assert!(granted.status.success(), "first grant: {}", text(&granted));
    let before = std::fs::read_to_string(w.tracker.join("vissue.toml")).unwrap();

    let second = w.ljos(
        "clerk",
        &[
            "seat",
            "grant",
            "papers",
            "close=own",
            "--quote",
            "papers may close what papers filed",
            "--at",
            at,
            "--via",
            "clerk",
        ],
        false,
    );
    let said = text(&second);
    assert!(said.contains("proj-else"), "second grant: {said}");
    assert!(said.contains("Nothing was written"), "{said}");
    let after = std::fs::read_to_string(w.tracker.join("vissue.toml")).unwrap();
    assert_eq!(after, before, "the second grant wrote\n{said}");
}

/// Honored `close=proj-else,proj-filed`. The project directory is mode `000`.
/// `vissue show` answers `issue {id} not found`, the line a deleted id gets.
/// A named grant that drops `proj-else` is refused and the roster stays.
#[test]
fn a_named_grant_that_cannot_read_a_dropped_ticket_writes_nothing() {
    use std::os::unix::fs::PermissionsExt as _;
    let w = World::new();
    for name in ["clerk", "papers"] {
        let out = w.ljos("clerk", &["seat", "add", name], false);
        assert!(out.status.success(), "add {name}: {}", text(&out));
    }
    let quote = "Yes, close proj-else and proj-filed when CI is green";
    let at = "2026-10-29T00:00:00Z";
    let granted = w.ljos(
        "papers",
        &[
            "seat",
            "grant",
            "papers",
            "close=proj-else,proj-filed",
            "--quote",
            quote,
            "--at",
            at,
            "--via",
            "papers",
        ],
        false,
    );
    assert!(granted.status.success(), "first grant: {}", text(&granted));
    let before = std::fs::read_to_string(w.tracker.join("vissue.toml")).unwrap();

    let log_s = w.log.display().to_string();
    script(
        &w.root.join("bin"),
        "vissue",
        &format!(
            "#!/bin/sh\necho \"vissue $*\" >> '{log_s}'\ncase \"$1\" in\n  show) echo \"issue $2 not found\" >&2; exit 1 ;;\nesac\nexit 0\n"
        ),
    );
    let project = w.tracker.join("Software/proj");
    let mode = std::fs::metadata(&project).unwrap().permissions().mode() & 0o7777;
    let _restore = DirMode {
        path: project.clone(),
        mode,
    };
    #[expect(
        clippy::disallowed_methods,
        reason = "sets a directory mode; `change_mode` cannot open mode `000` to put it back"
    )]
    std::fs::set_permissions(&project, std::fs::Permissions::from_mode(0o000)).unwrap();

    let second = w.ljos(
        "papers",
        &[
            "seat",
            "grant",
            "papers",
            "close=proj-filed",
            "--quote",
            "Yes, close proj-filed when CI is green",
            "--at",
            at,
            "--via",
            "papers",
        ],
        false,
    );
    #[expect(
        clippy::disallowed_methods,
        reason = "puts the directory mode back before the assertions"
    )]
    std::fs::set_permissions(&project, std::fs::Permissions::from_mode(mode)).unwrap();
    let said = text(&second);
    assert!(
        !second.status.success(),
        "unreadable grant exited 0: {said}"
    );
    assert!(said.contains("could not be read"), "second grant: {said}");
    assert!(said.contains("Nothing was written"), "{said}");
    let after = std::fs::read_to_string(w.tracker.join("vissue.toml")).unwrap();
    assert_eq!(after, before, "the second grant wrote\n{said}");
}

/// Honored `close=away-k9k9,box-abcd,proj-filed`. `away-k9k9` is filed under
/// `home`, and `box-abcd` under `nest/box`. Each of those directories is mode
/// `000` in turn, and then the nested `issues.org` file is mode `000`, while
/// `away` stays readable. A named grant that drops the hidden id is refused
/// and the roster stays.
#[test]
fn a_grant_that_drops_an_id_on_another_unreadable_board_writes_nothing() {
    use std::os::unix::fs::PermissionsExt as _;
    let w = World::new();
    for name in ["clerk", "papers"] {
        let out = w.ljos("clerk", &["seat", "add", name], false);
        assert!(out.status.success(), "add {name}: {}", text(&out));
    }
    let write_board = |rel: &str, body: &str| {
        let file = w.tracker.join(rel);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        #[expect(clippy::disallowed_methods, reason = "writes a fixture issue file")]
        std::fs::write(&file, body).unwrap();
    };
    write_board(
        "Software/away/issues.org",
        "\
#+TITLE: away issues
#+TODO: TODO | DONE

* TODO readable own project
:PROPERTIES:
:ID:         away-own1
:END:
",
    );
    write_board(
        "Software/home/issues.org",
        "\
#+TITLE: home issues
#+TODO: TODO | DONE

* TODO filed under home
:PROPERTIES:
:ID:         away-k9k9
:END:
",
    );
    write_board(
        "Software/nest/box/issues.org",
        "\
#+TITLE: box issues
#+VISSUE: 1
#+TODO: TODO | DONE

* TODO nested board
:PROPERTIES:
:ID:         box-abcd
:END:
",
    );
    let quote = "Yes, close away-k9k9, box-abcd and proj-filed when CI is green";
    let at = "2026-10-29T00:00:00Z";
    let granted = w.ljos(
        "papers",
        &[
            "seat",
            "grant",
            "papers",
            "close=away-k9k9,box-abcd,proj-filed",
            "--quote",
            quote,
            "--at",
            at,
            "--via",
            "papers",
        ],
        false,
    );
    assert!(granted.status.success(), "first grant: {}", text(&granted));
    let before = std::fs::read_to_string(w.tracker.join("vissue.toml")).unwrap();
    let log_s = w.log.display().to_string();
    script(
        &w.root.join("bin"),
        "vissue",
        &format!(
            "#!/bin/sh\necho \"vissue $*\" >> '{log_s}'\ncase \"$1\" in\n  show) echo \"issue $2 not found\" >&2; exit 1 ;;\nesac\nexit 0\n"
        ),
    );

    let hide = |rel: &str| {
        let path = w.tracker.join(rel);
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o7777;
        let restore = DirMode {
            path: path.clone(),
            mode,
        };
        #[expect(
            clippy::disallowed_methods,
            reason = "sets a path mode; `change_mode` cannot open mode `000` to put it back"
        )]
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
        (path, mode, restore)
    };
    let show = |path: &std::path::Path, mode: u32| {
        #[expect(
            clippy::disallowed_methods,
            reason = "puts the path mode back before the next case"
        )]
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    let narrow = |label: &str, close: &str, quote: &str| {
        let second = w.ljos(
            "papers",
            &[
                "seat", "grant", "papers", close, "--quote", quote, "--at", at, "--via", "papers",
            ],
            false,
        );
        let said = text(&second);
        assert!(!second.status.success(), "{label} exited 0: {said}");
        assert!(said.contains("could not be read"), "{label}: {said}");
        assert!(said.contains("Nothing was written"), "{label}: {said}");
        let after = std::fs::read_to_string(w.tracker.join("vissue.toml")).unwrap();
        assert_eq!(after, before, "{label} wrote\n{said}");
    };

    let (home, home_mode, _home_restore) = hide("Software/home");
    narrow(
        "other project",
        "close=box-abcd,proj-filed",
        "Yes, close box-abcd and proj-filed when CI is green",
    );
    show(&home, home_mode);

    let (nested, nested_mode, _nested_restore) = hide("Software/nest/box");
    narrow(
        "nested board",
        "close=away-k9k9,proj-filed",
        "Yes, close away-k9k9 and proj-filed when CI is green",
    );
    show(&nested, nested_mode);

    let (file, file_mode, _file_restore) = hide("Software/nest/box/issues.org");
    narrow(
        "nested file",
        "close=away-k9k9,proj-filed",
        "Yes, close away-k9k9 and proj-filed when CI is green",
    );
    show(&file, file_mode);
}

/// Legacy `close=` rows in `vissue.toml` stay parseable alongside `push=`
/// grants, and `push=` grants remain completely orthogonal.
#[test]
fn additive_close_grant_merges_open_ids_and_push_grant_stays_orthogonal() {
    let w = World::new();
    for name in ["clerk", "papers"] {
        let out = w.ljos("clerk", &["seat", "add", name], false);
        assert!(out.status.success(), "add {name}: {}", text(&out));
    }
    let at = "2026-12-06T00:00:00Z";
    let first = w.ljos(
        "papers",
        &[
            "seat",
            "grant",
            "papers",
            "close=proj-else",
            "--quote",
            "Yes, close proj-else once verified",
            "--at",
            at,
            "--via",
            "papers",
        ],
        false,
    );
    assert!(first.status.success(), "first grant: {}", text(&first));

    let added = w.ljos(
        "papers",
        &[
            "seat",
            "grant",
            "papers",
            "close+=proj-filed",
            "--quote",
            "Yes, also close proj-filed now",
            "--at",
            at,
            "--via",
            "papers",
        ],
        false,
    );
    let added_text = text(&added);
    assert!(added.status.success(), "additive grant: {added_text}");
    assert!(
        added_text.contains("proj-else,proj-filed"),
        "merged ids missing: {added_text}"
    );

    // Adding a `push=` grant on the same seat never clobbers the legacy `close=` row.
    let pushed = w.ljos(
        "papers",
        &[
            "seat",
            "grant",
            "papers",
            "push=proj-else",
            "--quote",
            "Owner approved pushing proj-else in chat",
            "--at",
            at,
            "--via",
            "papers",
        ],
        false,
    );
    let pushed_text = text(&pushed);
    assert!(pushed.status.success(), "push grant: {pushed_text}");
    assert!(
        pushed_text.contains("granted papers push of proj-else"),
        "{pushed_text}"
    );

    // Both tickets close via evidence + consensus regardless of the legacy close row.
    w.set_votes("proj-else", &[("papers", "ship"), ("clerk", "ship")]);
    w.set_votes("proj-filed", &[("papers", "ship"), ("clerk", "ship")]);
    let c1 = finish_close(&w, "papers", "proj-else");
    assert!(c1.status.success(), "close proj-else: {}", text(&c1));
    assert_eq!(log_updates(&w, "proj-else"), 1);

    let c2 = finish_close(&w, "papers", "proj-filed");
    assert!(c2.status.success(), "close proj-filed: {}", text(&c2));
    assert_eq!(log_updates(&w, "proj-filed"), 1);
}
