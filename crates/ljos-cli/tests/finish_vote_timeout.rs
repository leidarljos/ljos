//! A stalled `vissue vote` during `ljos finish` comes back.
//!
//! `LJOS_CALL_TIMEOUT` is shorter than the sleep. The harness is a runner,
//! `CURSOR_AGENT=1`, with a `close=own` grant that names no ticket. A
//! decision `--close` with nobody present and no cross-seat close grant is
//! refused when its read times out, the process exits non-zero, and the
//! ticket stays open. An `--outcome` read that runs out of time says
//! reading its ballots ran out of time and the finish continues. When two
//! agreeing ballots were already counted, a later `--outcome` read that
//! runs out of time prints that clause and the close goes on. A workflow
//! `--close` whose panel-child `vissue vote` stalls comes back as `status
//! could not be read`, and the ticket stays open. A stalled `vissue
//! children` read on that close still stops the process. A `vissue vote`
//! that exits at once with stderr `connection timed out` fails the ballot
//! read on a decision `--close` and exits non-zero. The same stderr on
//! `--outcome` prints reading its ballots failed and exits non-zero. The
//! line `vissue timed out` on that decision `--close` is `ballots-unread`.
//! A missing `vissue` on that close is an error. An empty ballot list is
//! still refused. A split is refused either way the ballots are ordered.
//! Two agreeing `ship` ballots still close.

ljos_test_boot::harness!();

#[path = "common/seat_env.rs"]
mod seat_env;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

fn script(dir: &Path, name: &str, body: &str) {
    ljos_cli::install_executable(&dir.join(name), body).unwrap();
}

const FLOW_ORG: &str = "\
#+TITLE: proj issues
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED

* STARTED [#C] feature parent
:PROPERTIES:
:ID:         proj-flow
:CREATED:    [2026-10-11 Sun]
:CLAIMED_BY: papers
:CLAIMED_AT: [2026-10-11 Sun 05:00]
:VISSUE_TAGS: workflow-feature
:END:

* TODO [#C] panel r1: round
:PROPERTIES:
:ID:         proj-panel
:CREATED:    [2026-10-11 Sun]
:PARENT:     proj-flow
:VISSUE_TAGS: stage-panel
:END:
";

const ORG: &str = "\
#+TITLE: proj issues
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED

* STARTED [#C] papers holds this :decision:
:PROPERTIES:
:ID:         proj-own
:CREATED:    [2026-10-11 Sun]
:CLAIMED_BY: papers
:CLAIMED_AT: [2026-10-11 Sun 05:00]
:TYPE:       decision
:END:
Options: ship, hold
";

struct World {
    root: PathBuf,
    tracker: PathBuf,
    home: PathBuf,
    bin: PathBuf,
    path: String,
    log: PathBuf,
}

impl World {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap().keep();
        let tracker = root.join("tracker");
        let home = root.join("home");
        let bin = root.join("bin");
        std::fs::create_dir_all(home.join(".config")).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(root.join("run")).unwrap();
        let log = root.join("calls.log");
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
        let world = Self {
            root,
            tracker,
            home,
            bin,
            path,
            log,
        };
        let log_s = world.log.display();
        script(
            &world.bin,
            "claimdag",
            &format!(
                concat!(
                    "#!/bin/sh\necho \"claimdag $*\" >> '{log_s}'\n",
                    "case \"$1\" in\n  complete) echo done ;;\n",
                    "esac\nexit 0\n"
                ),
                log_s = log_s,
            ),
        );
        script(
            &world.bin,
            "vissue",
            &format!("#!/bin/sh\necho \"vissue $*\" >> '{log_s}'\nexit 0\n"),
        );
        for name in ["clerk", "papers"] {
            let out = world.ljos("clerk", &["seat", "add", name], false, &[]);
            assert!(out.status.success(), "add {name}: {}", text(&out));
        }
        let granted = world.ljos(
            "clerk",
            &[
                "seat",
                "grant",
                "papers",
                "close=own",
                "--quote",
                "yes papers may close its own",
                "--at",
                "2026-10-29T00:00:00Z",
                "--via",
                "clerk",
            ],
            false,
            &[],
        );
        assert!(granted.status.success(), "grant: {}", text(&granted));
        world
    }

    fn install_vissue(&self, body: &str) {
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&self.log, "").unwrap();
        let log_s = self.log.display();
        script(
            &self.bin,
            "vissue",
            &format!("#!/bin/sh\necho \"vissue $*\" >> '{log_s}'\n{body}\nexit 0\n"),
        );
    }

    fn write_flow(&self) {
        let file = self.tracker.join("Software/proj/issues.org");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&file, FLOW_ORG).unwrap();
    }

    /// `vissue show` answers. `vote` on the panel child and `children` on
    /// the workflow parent run the given shell, then the other ids answer.
    fn flow_vissue(&self, vote_panel: &str, children_parent: &str) {
        let show_parent = concat!(
            r#"{"id":"proj-flow","title":"feature parent","#,
            r#""state":"STARTED","tags":["workflow-feature"]}"#,
        );
        let show_child = concat!(
            r#"{"id":"proj-panel","title":"panel r1: round","#,
            r#""state":"TODO","tags":["stage-panel"]}"#,
        );
        let children_json = concat!(
            r#"[{"id":"proj-panel","title":"panel r1: round","#,
            r#""state":"TODO","tags":["stage-panel"]}]"#,
        );
        let body = r#"case "$1" in
  show)
    case "$2" in
      proj-flow) printf '%s\n' 'SHOW_PARENT' ;;
      proj-panel) printf '%s\n' 'SHOW_CHILD' ;;
    esac ;;
  vote)
    if [ "$2" = proj-panel ]; then
      VOTE_PANEL
    fi
    printf '%s\n' '[]' ;;
  children)
    if [ "$2" = proj-flow ]; then
      CHILDREN_PARENT
    fi
    printf '%s\n' '[]' ;;
esac
"#
        .replace("SHOW_PARENT", show_parent)
        .replace("SHOW_CHILD", show_child)
        .replace("VOTE_PANEL", vote_panel)
        .replace("CHILDREN_PARENT", children_parent)
        .replace("CHILDREN_JSON", children_json);
        self.install_vissue(&body);
    }

    fn vote_error(&self, stderr: &str) {
        let body = format!(
            concat!(
                "case \"$1\" in\n  vote) printf '%s\\n' '{stderr}' >&2; exit 1 ;;\n",
                "  children) printf '%s\\n' '[]' ;;\nesac\n",
            ),
            stderr = stderr,
        );
        self.install_vissue(&body);
    }

    /// `vote --json` prints one ballot for `ada` and one for `bea`.
    fn cast(&self, ada: &str, bea: &str) {
        let rows = format!(
            "[{{\"agent\":\"ada\",\"choice\":\"{ada}\"}},\
             {{\"agent\":\"bea\",\"choice\":\"{bea}\"}}]"
        );
        self.vote_stub(&format!("printf '%s\\n' '{rows}'"));
    }

    fn vote_stub(&self, vote: &str) {
        let log_s = self.log.display();
        script(
            &self.bin,
            "vissue",
            &format!(
                concat!(
                    "#!/bin/sh\necho \"vissue $*\" >> '{log_s}'\n",
                    "case \"$1\" in\n  vote) {vote} ;;\n",
                    "  children) echo '[]' ;;\nesac\nexit 0\n"
                ),
                log_s = log_s,
                vote = vote,
            ),
        );
    }

    /// First `vote --json` prints two agreeing `ship` ballots.
    /// Every later `vote` sleeps.
    fn vote_then_stall(&self) {
        let log_s = self.log.display();
        let count = self.root.join("votes.count");
        let count_s = count.display();
        let ballots = r#"[{"agent":"ada","choice":"ship"},{"agent":"bea","choice":"ship"}]"#;
        script(
            &self.bin,
            "vissue",
            &format!(
                concat!(
                    "#!/bin/sh\necho \"vissue $*\" >> '{log_s}'\n",
                    "case \"$1\" in\n  vote)\n",
                    "    n=$(cat '{count_s}' 2>/dev/null || echo 0)\n",
                    "    n=$((n + 1))\n    echo \"$n\" > '{count_s}'\n",
                    "    if [ \"$n\" -eq 1 ]; then printf '%s\\n' '{ballots}';",
                    " else exec sleep 30; fi ;;\n",
                    "  children) echo '[]' ;;\nesac\nexit 0\n"
                ),
                log_s = log_s,
                count_s = count_s,
                ballots = ballots,
            ),
        );
    }

    fn ljos(
        &self,
        seat: &str,
        args: &[&str],
        runner: bool,
        extra: &[(&str, &str)],
    ) -> std::process::Output {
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
            .env("VISSUE_ROOT", &self.tracker)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("LJOS_HOOKD", "off");
        seat_env::clear(&mut cmd);
        cmd.env("LJOS_SEAT", seat)
            .env("LJOS_TRACKER_GIT", "off")
            .env("PACKSET_URL", "off")
            .current_dir(&self.root)
            .stdin(Stdio::null());
        if runner {
            cmd.env("CURSOR_AGENT", "1");
        }
        for (key, value) in extra {
            cmd.env(key, value);
        }
        cmd.output().unwrap()
    }
}

fn text(out: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn finish_close(
    world: &World,
    extra: &[(&str, &str)],
) -> (std::process::Output, std::time::Duration) {
    let started = Instant::now();
    let out = world.ljos(
        "papers",
        &[
            "finish",
            "proj-own",
            "--close",
            "--gen",
            "2",
            "--assignee",
            "papers",
        ],
        true,
        extra,
    );
    (out, started.elapsed())
}

fn finish_outcome(
    world: &World,
    extra: &[(&str, &str)],
) -> (std::process::Output, std::time::Duration) {
    let started = Instant::now();
    let out = world.ljos(
        "papers",
        &[
            "finish",
            "proj-own",
            "--outcome",
            "ship",
            "--assignee",
            "papers",
        ],
        true,
        extra,
    );
    (out, started.elapsed())
}

fn finish_close_outcome(
    world: &World,
    extra: &[(&str, &str)],
) -> (std::process::Output, std::time::Duration) {
    let started = Instant::now();
    let out = world.ljos(
        "papers",
        &[
            "finish",
            "proj-own",
            "--close",
            "--outcome",
            "ship",
            "--gen",
            "2",
            "--assignee",
            "papers",
        ],
        true,
        extra,
    );
    (out, started.elapsed())
}

#[test]
fn finish_close_refuses_when_the_vote_read_stalls() {
    let _process = ljos_test_boot::env_lock();
    let world = World::new();
    world.vote_stub("exec sleep 30");
    let (out, took) = finish_close(&world, &[("LJOS_CALL_TIMEOUT", "1")]);
    let said = text(&out);
    assert!(
        took < std::time::Duration::from_secs(8),
        "finish waited {took:?}\n{said}"
    );
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(said.contains("label ballots-unread:"), "{said}");
    assert!(
        said.contains("the ballots on proj-own were not read"),
        "{said}"
    );
    assert!(said.contains("Nothing was closed"), "{said}");
    assert!(!said.contains("closed the ticket"), "{said}");
    assert!(
        !said.contains("the finish did not answer in time"),
        "{said}"
    );
    assert!(!said.contains("panel-incomplete"), "{said}");
    let calls = std::fs::read_to_string(&world.log).unwrap();
    assert!(calls.contains("vissue vote proj-own --json"), "{calls}");
    assert!(
        !calls.contains("vissue update proj-own -s DONE"),
        "{calls}\n{said}"
    );
}

#[test]
fn finish_outcome_continues_when_the_vote_read_stalls() {
    let _process = ljos_test_boot::env_lock();
    let world = World::new();
    world.vote_stub("exec sleep 30");
    let (out, took) = finish_outcome(&world, &[("LJOS_CALL_TIMEOUT", "1")]);
    let said = text(&out);
    assert!(
        took < std::time::Duration::from_secs(8),
        "finish waited {took:?}\n{said}"
    );
    assert!(out.status.success(), "{said}");
    assert!(
        said.contains("reading its ballots ran out of time"),
        "{said}"
    );
    assert!(
        said.contains("`ljos learn proj-own --outcome ship` retries"),
        "{said}"
    );
    assert!(said.contains("ticket proj-own is still open"), "{said}");
    assert!(!said.contains("Nothing was closed"), "{said}");
    assert!(!said.contains("ballots-unread"), "{said}");
    assert!(!said.contains("closed the ticket"), "{said}");
    let calls = std::fs::read_to_string(&world.log).unwrap();
    assert!(calls.contains("vissue vote proj-own --json"), "{calls}");
    assert!(
        !calls.contains("vissue update proj-own -s DONE"),
        "{calls}\n{said}"
    );
}

#[test]
fn finish_close_still_refuses_an_empty_ballot_list() {
    let _process = ljos_test_boot::env_lock();
    let world = World::new();
    world.vote_stub("echo '[]'");
    let (out, took) = finish_close(&world, &[("LJOS_CALL_TIMEOUT", "1")]);
    let said = text(&out);
    assert!(
        took < std::time::Duration::from_secs(8),
        "finish waited {took:?}\n{said}"
    );
    assert!(out.status.success(), "{said}");
    assert!(said.contains("holds 0 ballots"), "{said}");
    assert!(said.contains("Nothing was written"), "{said}");
    assert!(!said.contains("the ballots were not read"), "{said}");
    assert!(!said.contains("closed the ticket"), "{said}");
    let calls = std::fs::read_to_string(&world.log).unwrap();
    assert!(calls.contains("vissue vote proj-own --json"), "{calls}");
    assert!(
        !calls.contains("vissue update proj-own -s DONE"),
        "{calls}\n{said}"
    );
}

#[test]
fn finish_close_continues_when_the_later_outcome_read_stalls() {
    let _process = ljos_test_boot::env_lock();
    let world = World::new();
    world.vote_then_stall();
    let (out, took) = finish_close_outcome(&world, &[("LJOS_CALL_TIMEOUT", "1")]);
    let said = text(&out);
    assert!(
        took < std::time::Duration::from_secs(8),
        "finish waited {took:?}\n{said}"
    );
    assert!(out.status.success(), "{said}");
    assert!(
        said.contains("reading its ballots ran out of time"),
        "{said}"
    );
    assert!(
        said.contains("`ljos learn proj-own --outcome ship` retries"),
        "{said}"
    );
    assert!(said.contains("finished proj-own as done"), "{said}");
    assert!(
        said.contains("closed the ticket proj-own as DONE"),
        "{said}"
    );
    assert!(!said.contains("the ballots were not read"), "{said}");
    assert!(!said.contains("ballots-unread"), "{said}");
    assert!(!said.contains("Nothing was closed"), "{said}");
    assert!(
        !said.contains("the finish did not answer in time"),
        "{said}"
    );
    let calls = std::fs::read_to_string(&world.log).unwrap();
    assert_eq!(
        calls.matches("vissue vote proj-own --json").count(),
        2,
        "{calls}\n{said}"
    );
    assert!(
        calls.contains("vissue update proj-own -s DONE"),
        "{calls}\n{said}"
    );
}

fn finish_flow(
    world: &World,
    extra: &[(&str, &str)],
) -> (std::process::Output, std::time::Duration) {
    let started = Instant::now();
    let out = world.ljos(
        "papers",
        &[
            "finish",
            "proj-flow",
            "--close",
            "--gen",
            "2",
            "--assignee",
            "papers",
        ],
        true,
        extra,
    );
    (out, started.elapsed())
}

#[test]
fn finish_close_refuses_when_the_panel_child_vote_stalls() {
    let _process = ljos_test_boot::env_lock();
    let world = World::new();
    world.write_flow();
    world.flow_vissue("exec sleep 30", "printf '%s\\n' 'CHILDREN_JSON'; exit 0");
    let (out, took) = finish_flow(&world, &[("LJOS_CALL_TIMEOUT", "1")]);
    let said = text(&out);
    assert!(
        took < std::time::Duration::from_secs(8),
        "finish waited {took:?}\n{said}"
    );
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(said.contains("status could not be read"), "{said}");
    assert!(said.contains("Nothing was written"), "{said}");
    assert!(
        !said.contains("the finish did not answer in time"),
        "{said}"
    );
    assert!(!said.contains("closed the ticket"), "{said}");
    let calls = std::fs::read_to_string(&world.log).unwrap();
    assert!(
        calls.contains("vissue children proj-flow --json"),
        "{calls}"
    );
    assert!(calls.contains("vissue vote proj-panel --json"), "{calls}");
    assert!(!calls.contains("vissue update"), "{calls}\n{said}");
    let board = std::fs::read_to_string(world.tracker.join("Software/proj/issues.org")).unwrap();
    assert!(board.contains("* STARTED [#C] feature parent"), "{board}");
}

#[test]
fn finish_close_stops_when_the_children_read_stalls() {
    let _process = ljos_test_boot::env_lock();
    let world = World::new();
    world.write_flow();
    world.flow_vissue("printf '%s\\n' '[]'", "exec sleep 30");
    let (out, took) = finish_flow(&world, &[("LJOS_CALL_TIMEOUT", "1")]);
    let said = text(&out);
    assert!(
        took < std::time::Duration::from_secs(8),
        "finish waited {took:?}\n{said}"
    );
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(
        said.contains("tracker did not answer in 1s; nothing was written"),
        "{said}"
    );
    assert!(said.contains("the finish did not answer in time"), "{said}");
    assert!(!said.contains("status could not be read"), "{said}");
    let calls = std::fs::read_to_string(&world.log).unwrap();
    assert!(
        calls.contains("vissue children proj-flow --json"),
        "{calls}"
    );
    assert!(!calls.contains("vissue update"), "{calls}\n{said}");
}

#[test]
fn finish_close_fails_when_the_vote_error_says_timed_out() {
    let _process = ljos_test_boot::env_lock();
    let world = World::new();
    world.vote_error("connection timed out");
    let (out, took) = finish_close(&world, &[("LJOS_CALL_TIMEOUT", "1")]);
    let said = text(&out);
    assert!(
        took < std::time::Duration::from_secs(8),
        "finish waited {took:?}\n{said}"
    );
    assert!(!out.status.success(), "{said}");
    assert!(said.contains("the ballots could not be read"), "{said}");
    assert!(said.contains("Nothing was written"), "{said}");
    assert!(!said.contains("panel-incomplete"), "{said}");
    assert!(!said.contains("ballots-unread"), "{said}");
    assert!(!said.contains("Nothing was closed"), "{said}");
    assert!(!said.contains("ran out of time"), "{said}");
    assert!(!said.contains("closed the ticket"), "{said}");
    let calls = std::fs::read_to_string(&world.log).unwrap();
    assert!(calls.contains("vissue vote proj-own --json"), "{calls}");
    assert!(!calls.contains("vissue update"), "{calls}\n{said}");
}

#[test]
fn finish_close_is_ballots_unread_when_vissue_says_timed_out() {
    let _process = ljos_test_boot::env_lock();
    let world = World::new();
    world.vote_error("vissue timed out");
    let (out, took) = finish_close(&world, &[("LJOS_CALL_TIMEOUT", "1")]);
    let said = text(&out);
    assert!(
        took < std::time::Duration::from_secs(8),
        "finish waited {took:?}\n{said}"
    );
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(said.contains("label ballots-unread:"), "{said}");
    assert!(
        said.contains("the ballots on proj-own were not read"),
        "{said}"
    );
    assert!(said.contains("Nothing was closed"), "{said}");
    assert!(!said.contains("panel-incomplete"), "{said}");
    assert!(!said.contains("closed the ticket"), "{said}");
    let calls = std::fs::read_to_string(&world.log).unwrap();
    assert!(calls.contains("vissue vote proj-own --json"), "{calls}");
    assert!(
        !calls.contains("vissue update proj-own -s DONE"),
        "{calls}\n{said}"
    );
}

#[test]
fn finish_close_fails_when_vissue_is_missing() {
    let _process = ljos_test_boot::env_lock();
    let world = World::new();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&world.log, "").unwrap();
    let (out, took) = finish_close(
        &world,
        &[("LJOS_CALL_TIMEOUT", "1"), ("PATH", "/usr/bin:/bin")],
    );
    let said = text(&out);
    assert!(
        took < std::time::Duration::from_secs(8),
        "finish waited {took:?}\n{said}"
    );
    assert!(!out.status.success(), "{said}");
    // The cause chain names a missing `vissue`, so the printed line is the
    // install line. It is still a failed read, not an empty panel.
    assert!(said.contains("vissue is not on PATH"), "{said}");
    assert!(!said.contains("panel-incomplete"), "{said}");
    assert!(!said.contains("ballots-unread"), "{said}");
    assert!(!said.contains("Nothing was closed"), "{said}");
    assert!(!said.contains("closed the ticket"), "{said}");
    let calls = std::fs::read_to_string(&world.log).unwrap_or_default();
    assert!(
        !calls.contains("vissue update proj-own -s DONE"),
        "{calls}\n{said}"
    );
}

fn assert_split(out: &std::process::Output) {
    let said = text(out);
    assert!(out.status.success(), "{said}");
    assert!(
        said.contains("consensus ballots on proj-own are split"),
        "{said}"
    );
    assert!(said.contains("Nothing was written"), "{said}");
    assert!(!said.contains("blocking choice"), "{said}");
    assert!(!said.contains("closed the ticket"), "{said}");
    assert!(!said.contains("panel-incomplete"), "{said}");
}

#[test]
fn finish_close_refuses_an_unattended_split_and_closes_two_ships() {
    let _process = ljos_test_boot::env_lock();
    let world = World::new();
    world.cast("ship", "hold");
    let (out, took) = finish_close(&world, &[("LJOS_CALL_TIMEOUT", "1")]);
    assert!(
        took < std::time::Duration::from_secs(8),
        "finish waited {took:?}\n{}",
        text(&out)
    );
    assert_split(&out);
    let calls = std::fs::read_to_string(&world.log).unwrap();
    assert!(calls.contains("vissue vote proj-own --json"), "{calls}");
    assert!(
        !calls.contains("vissue update proj-own -s DONE"),
        "{calls}\n{}",
        text(&out)
    );

    world.cast("hold", "ship");
    let (out, took) = finish_close(&world, &[("LJOS_CALL_TIMEOUT", "1")]);
    assert!(
        took < std::time::Duration::from_secs(8),
        "finish waited {took:?}\n{}",
        text(&out)
    );
    assert_split(&out);
    let calls = std::fs::read_to_string(&world.log).unwrap();
    assert!(
        !calls.contains("vissue update proj-own -s DONE"),
        "{calls}\n{}",
        text(&out)
    );

    world.cast("ship", "ship");
    let (out, took) = finish_close(&world, &[("LJOS_CALL_TIMEOUT", "1")]);
    let said = text(&out);
    assert!(
        took < std::time::Duration::from_secs(8),
        "finish waited {took:?}\n{said}"
    );
    assert!(out.status.success(), "{said}");
    assert!(
        said.contains("closed the ticket proj-own as DONE"),
        "{said}"
    );
    assert!(!said.contains("are split"), "{said}");
    let calls = std::fs::read_to_string(&world.log).unwrap();
    assert!(
        calls.contains("vissue update proj-own -s DONE"),
        "{calls}\n{said}"
    );
}

#[test]
fn finish_outcome_fails_when_the_vote_error_says_timed_out() {
    let _process = ljos_test_boot::env_lock();
    let world = World::new();
    world.vote_error("connection timed out");
    let (out, took) = finish_outcome(&world, &[("LJOS_CALL_TIMEOUT", "1")]);
    let said = text(&out);
    assert!(
        took < std::time::Duration::from_secs(8),
        "finish waited {took:?}\n{said}"
    );
    assert!(!out.status.success(), "{said}");
    assert!(said.contains("reading its ballots failed"), "{said}");
    assert!(!said.contains("ran out of time"), "{said}");
}
