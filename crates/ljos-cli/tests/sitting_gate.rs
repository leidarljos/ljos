//! Under an agent runner, a git verb that writes history waits for a
//! sitting: a live claim this seat holds on an open tracker ticket. The
//! refusal names `ljos sitting ID`. `LJOS_OFF` and a temporary `HOME` do
//! not lift it. A push onto develop or main also waits for the seats on
//! that ticket, and that refusal names `ljos consensus ID --no-file`. The
//! person at their own terminal is never refused.

#![allow(
    clippy::disallowed_macros,
    reason = "a test writes its notes to the test harness, not to a person"
)]

ljos_test_boot::harness!();
#[path = "common/terminal.rs"]
mod terminal;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const SESSION: &str = "5b0c2a71-9d1e-4f3a-8c6b-2e7f1a0d9c43";
const ISSUE: &str = "proj-gate";

fn script(path: &Path, body: &str) {
    ljos_cli::install_executable(path, body).unwrap();
}

fn text_of(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// A writer that answers `GET /v1/atoms` with an empty roster.
fn empty_pack() -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let mut buf = [0u8; 1024];
            loop {
                let n = std::io::Read::read(&mut stream, &mut buf).unwrap_or(0);
                if n == 0 || buf[..n].windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
            let body = r#"{"atoms":[]}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
        }
    });
    format!("http://{addr}")
}

struct Seat {
    _dir: tempfile::TempDir,
    bin: PathBuf,
    home: PathBuf,
    run: PathBuf,
    repo: PathBuf,
    card: PathBuf,
    ballots: PathBuf,
}

impl Seat {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let bin = root.join("bin");
        let home = root.join("home");
        let run = root.join("run");
        let repo = root.join("repo");
        let card = root.join("card.json");
        let ballots = root.join("ballots.json");
        for d in [&bin, &home, &run, &repo] {
            std::fs::create_dir_all(d).unwrap();
        }
        script(
            &bin.join("claimdag"),
            "#!/bin/sh\ncase \"$1\" in\n  claim) echo gen=2 ;;\nesac\nexit 0\n",
        );
        script(
            &bin.join("vissue"),
            &format!(
                "#!/bin/sh\ncase \"$1\" in\n  show) if [ \"$2\" = {ISSUE} ] && [ -f '{}' ]; then cat '{}'; else echo '{{}}'; fi ;;\n  vote) cat '{}' 2>/dev/null || echo '[]' ;;\n  claim) echo claimed ;;\nesac\nexit 0\n",
                card.display(),
                card.display(),
                ballots.display()
            ),
        );
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let init = Command::new("git")
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .args(["init", "-q"])
            .current_dir(&repo)
            .output()
            .unwrap();
        assert!(init.status.success(), "{}", text_of(&init));
        Self {
            _dir: dir,
            bin,
            home,
            run,
            repo,
            card,
            ballots,
        }
    }

    fn command(&self, program: &str, args: &[&str]) -> Command {
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut cmd = Command::new(program);
        cmd.args(args)
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("PATH", format!("{}:/usr/bin:/bin", self.bin.display()))
            .env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", self.home.join(".config"))
            .env("XDG_STATE_HOME", self.home.join(".local/state"))
            .env("XDG_DATA_HOME", self.home.join(".local/share"))
            .env("XDG_RUNTIME_DIR", &self.run)
            .env("LJOS_SEAT", "inky")
            .env("LJOS_TRACKER_GIT", "off")
            .env("PACKSET_URL", "off")
            .env("SEAT_SESSION_ID", SESSION)
            .current_dir(&self.repo)
            .stdin(Stdio::null());
        cmd
    }

    /// `ljos ARGS` as a runner's tool call runs it: detached from any
    /// terminal, with the runner's session variable set.
    fn runner(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        let mut all = vec!["-w", env!("CARGO_BIN_EXE_ljos")];
        all.extend_from_slice(args);
        let mut cmd = self.command("setsid", &all);
        cmd.envs(env.iter().copied());
        cmd.output().unwrap()
    }

    fn policy(&self, line: &str, env: &[(&str, &str)]) -> String {
        let out = self.runner(&["policy", line], env);
        assert!(out.status.success(), "{line}\n{}", text_of(&out));
        text_of(&out)
    }

    fn hook(&self, line: &str) -> String {
        self.hook_with(line, &[])
    }

    /// A command harness-shaped hook, with the `turn_id` the command harness sends.
    fn hook_turn(&self, line: &str, env: &[(&str, &str)]) -> String {
        let payload = serde_json::json!({
            "hook_event_name": "PreToolUse",
            "session_id": SESSION,
            "turn_id": "turn-cloud",
            "cwd": self.repo,
            "tool_name": "Bash",
            "tool_input": {"command": line},
        })
        .to_string();
        self.hook_payload(&payload, env)
    }

    fn hook_with(&self, line: &str, env: &[(&str, &str)]) -> String {
        let payload = serde_json::json!({
            "hook_event_name": "PreToolUse",
            "session_id": SESSION,
            "cwd": self.repo,
            "tool_name": "Bash",
            "tool_input": {"command": line},
        })
        .to_string();
        self.hook_payload(&payload, env)
    }

    fn hook_payload(&self, payload: &str, env: &[(&str, &str)]) -> String {
        let mut cmd = self.command("setsid", &["-w", env!("CARGO_BIN_EXE_ljos"), "hook"]);
        cmd.envs(env.iter().copied());
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(payload.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success(), "{payload}\n{}", text_of(&out));
        text_of(&out)
    }

    /// `ljos git-hook pre-push` under the same runner, with git's ref list
    /// on stdin.
    fn git_hook_push(&self, refs: &str, env: &[(&str, &str)]) -> Output {
        let mut cmd = self.command(
            "setsid",
            &["-w", env!("CARGO_BIN_EXE_ljos"), "git-hook", "pre-push"],
        );
        cmd.envs(env.iter().copied());
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(refs.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    }

    /// One real commit on both sides, so the message check has nothing new
    /// to read and the sitting check still sees `develop`.
    fn same_commit_refs(&self) -> String {
        let git = |args: &[&str]| {
            #[expect(
                clippy::disallowed_methods,
                reason = "starts a program outside git hook code"
            )]
            let out = Command::new("git")
                .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
                .args(args)
                .current_dir(&self.repo)
                .output()
                .unwrap();
            assert!(out.status.success(), "git {args:?}: {}", text_of(&out));
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        git(&["config", "user.email", "t@example.invalid"]);
        git(&["config", "user.name", "t"]);
        git(&["config", "commit.gpgsign", "false"]);
        git(&["config", "core.hooksPath", "/dev/null"]);
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let head = Command::new("git")
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .args(["rev-parse", "HEAD"])
            .current_dir(&self.repo)
            .output()
            .unwrap();
        if !head.status.success() {
            git(&["commit", "-q", "--allow-empty", "-m", "seed"]);
        }
        let sha = git(&["rev-parse", "HEAD"]);
        format!("refs/heads/develop {sha} refs/heads/develop {sha}\n")
    }

    fn card(&self, state: &str, by: &str) {
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            &self.card,
            serde_json::json!({"id": ISSUE, "state": state, "claimed_by": by}).to_string(),
        )
        .unwrap();
    }

    fn vote(&self, ballots: &[(&str, &str)]) {
        let rows: Vec<_> = ballots
            .iter()
            .map(|(agent, choice)| serde_json::json!({"agent": agent, "choice": choice}))
            .collect();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&self.ballots, serde_json::Value::from(rows).to_string()).unwrap();
    }

    /// Claim the ticket in this conversation and have the tracker read
    /// it as started and held by this seat.
    fn sit(&self) {
        let out = self.runner(&["claim", ISSUE], &[]);
        assert!(out.status.success(), "{}", text_of(&out));
        self.card(
            "STARTED",
            &format!("inky@{}", ljos_cli::session_tag(SESSION)),
        );
    }
}

fn not_refused(said: &str, line: &str) {
    assert!(
        !said.contains("sitting-gate"),
        "`{line}` was refused:\n{said}"
    );
}

#[test]
fn a_runner_without_a_live_sitting_is_not_refused() {
    let seat = Seat::new();
    for line in [
        "git commit -m x",
        "git merge topic",
        "git rebase main",
        "git cherry-pick abc123",
        "git push origin topic",
        "cd . && git -C . commit --amend --no-edit",
        "git status",
        "git log -1",
        "git push --dry-run origin topic",
    ] {
        not_refused(&seat.policy(line, &[]), line);
    }
    not_refused(
        &seat.policy("git commit -m x", &[("LJOS_OFF", "1")]),
        "git commit with LJOS_OFF",
    );
    not_refused(
        &seat.policy("git commit -m x", &[("LJOS_GUARD", "on")]),
        "git commit with the guard on",
    );
    not_refused(&seat.hook("git commit -m x"), "the hook's git commit");

    let out = seat.runner(&["claim", ISSUE], &[]);
    assert!(out.status.success(), "{}", text_of(&out));
    let holder = format!("inky@{}", ljos_cli::session_tag(SESSION));
    seat.card("STARTED", &holder);
    for line in ["git commit -m x", "git push origin topic"] {
        not_refused(&seat.policy(line, &[]), line);
    }
    seat.card("DONE", &holder);
    not_refused(&seat.policy("git commit -m x", &[]), "a finished ticket");
    seat.card("STARTED", "other@abc");
    not_refused(
        &seat.policy("git commit -m x", &[]),
        "another seat's ticket",
    );
}

fn asks_for_consensus(said: &str, line: &str) {
    assert!(
        said.contains("sitting-gate"),
        "`{line}` was not held:\n{said}"
    );
    assert!(said.contains("settled consensus"), "{line}:\n{said}");
}

#[test]
fn a_runner_pushes_onto_develop_or_main_once_the_seats_clear_it() {
    let seat = Seat::new();
    seat.sit();
    let pack = empty_pack();
    // The stub tracker holds no signature notes; signed ballots have
    // their own suite.
    let env = [("PACKSET_URL", pack.as_str())];
    for line in [
        "git push origin topic",
        "git push -u origin HEAD:topic",
        "git push origin --delete topic",
    ] {
        not_refused(&seat.policy(line, &env), line);
    }
    let develop = "git push origin develop";
    let forced = [
        "git push --force origin develop",
        "git push --force-with-lease origin develop",
        "git push --mirror origin",
        "git push origin --delete develop",
        "git push origin :develop",
    ];
    for line in std::iter::once(develop).chain(forced) {
        asks_for_consensus(&seat.policy(line, &env), line);
    }
    seat.vote(&[("flint", "approve")]);
    asks_for_consensus(&seat.policy(develop, &env), develop);
    seat.vote(&[("inky", "approve"), ("flint", "approve")]);
    for line in [develop, "git push origin HEAD:main"] {
        not_refused(&seat.policy(line, &env), line);
    }
    for line in forced {
        not_refused(&seat.policy(line, &env), line);
    }
    not_refused(&seat.hook_with(develop, &env), "the hook's push");

    seat.vote(&[("inky", "revise"), ("flint", "revise")]);
    asks_for_consensus(
        &seat.policy("git push origin HEAD:main", &env),
        "a push onto main",
    );
    asks_for_consensus(&seat.hook_with(develop, &env), "the hook's push");

    seat.vote(&[("inky", "approve"), ("flint", "approve")]);
    let config = seat.home.join(".config/ljos");
    std::fs::create_dir_all(&config).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        config.join("ljos.toml"),
        "[gates]\nquorum = 3\nconsensus_branches = [\"release\"]\n",
    )
    .unwrap();
    asks_for_consensus(
        &seat.policy("git push origin release", &env),
        "a push onto release",
    );
    not_refused(&seat.policy(develop, &env), "develop, no longer named");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(config.join("ljos.toml"), "quorum = 0\n").unwrap();
    let said = seat.policy(develop, &env);
    assert!(said.contains("sitting-gate"), "{said}");
    assert!(said.contains("`quorum`"), "{said}");
}

fn gate_row(out: &Output) -> String {
    let said = text_of(out);
    said.lines()
        .find(|line| line.contains("\tsitting gate\t"))
        .unwrap_or_else(|| panic!("no sitting gate row:\n{said}"))
        .to_string()
}

/// `ljos doctor` says whether the gate holds this seat. Under a runner it
/// names the seat, the sitting it finds and what a protected push waits
/// for, and warns when the settings do not read. For the person it is
/// `info`: nothing there is gated.
#[test]
fn the_doctor_says_whether_the_gate_holds_this_seat() {
    let seat = Seat::new();
    let line = gate_row(&seat.runner(&["doctor", "--all"], &[]));
    assert!(line.starts_with("ok\t"), "{line}");
    assert!(line.contains("active for inky"), "{line}");
    assert!(line.contains("holds no live sitting"), "{line}");
    assert!(line.contains("`develop` or `main`"), "{line}");

    seat.sit();
    let line = gate_row(&seat.runner(&["doctor"], &[]));
    assert!(line.starts_with("ok\t"), "{line}");
    assert!(line.contains(&format!("sits on {ISSUE}")), "{line}");

    let config = seat.home.join(".config/ljos");
    std::fs::create_dir_all(&config).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(config.join("ljos.toml"), "quorum = 0\n").unwrap();
    let line = gate_row(&seat.runner(&["doctor"], &[]));
    assert!(line.starts_with("warn\t"), "{line}");
    assert!(line.contains("`quorum`"), "{line}");

    let typed = terminal::shape("terminal", env!("CARGO_BIN_EXE_ljos"), &["doctor"]);
    let out = seat.command(terminal::PYTHON, &typed).output().unwrap();
    let line = gate_row(&out);
    assert!(line.starts_with("info\t"), "{line}");
    assert!(line.contains("not active here"), "{line}");
}

fn cloud_mark(seat: &Seat) {
    let dir = seat.home.join(".config/ljos");
    std::fs::create_dir_all(&dir).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(dir.join("push-allow"), "").unwrap();
}

fn allow_key(path: &Path) -> String {
    let canon = path.canonicalize().unwrap();
    let text = canon.to_string_lossy().to_string();
    let text = text.trim_end_matches('/');
    text.strip_suffix(".git").unwrap_or(text).to_string()
}

fn write_allow(seat: &Seat, origin: &Path) {
    let path = seat.home.join(".config/ljos/push-allow");
    let body = format!(
        "# ljos cloud push allowlist\ncode\t{}\nbranch\tdevelop\nbranch\tmain\n",
        allow_key(origin)
    );
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(path, body).unwrap();
}

fn git_ok(repo: &Path, args: &[&str]) {
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("git")
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .args(args)
        .current_dir(repo)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}\n{}", text_of(&out));
}

/// A cloud seat cannot collect another seat's ballot: the tracker is
/// private to the run. A protected push that is missing only that ballot
/// warns that the sitting has no settled consensus, in `ljos policy` and
/// in the hook, and the hook still allows it. A force, a delete and a
/// cursor ref stay refused, in `ljos policy` and in the hook.
#[test]
fn a_cloud_seat_warns_on_a_protected_push_when_no_seat_has_voted() {
    let seat = Seat::new();
    let origin = seat._dir.path().join("origin.git");
    let other = seat._dir.path().join("other.git");
    git_ok(
        seat._dir.path(),
        &["init", "--bare", "-q", origin.to_str().unwrap()],
    );
    git_ok(
        seat._dir.path(),
        &["init", "--bare", "-q", other.to_str().unwrap()],
    );
    let origin = origin.canonicalize().unwrap();
    let other = other.canonicalize().unwrap();
    git_ok(
        &seat.repo,
        &["remote", "add", "origin", origin.to_str().unwrap()],
    );
    git_ok(
        &seat.repo,
        &["remote", "add", "other", other.to_str().unwrap()],
    );
    cloud_mark(&seat);
    write_allow(&seat, &origin);
    let pack = empty_pack();
    let env = [
        ("PACKSET_URL", pack.as_str()),
        // A temporary HOME would leave the cloud rules unread. This seat
        // is a cloud seat, so those rules have to run.
        ("LJOS_GUARD", "on"),
    ];
    let develop = "git push origin develop";

    let idle = seat.policy(develop, &env);
    asks_for_consensus(&idle, develop);

    seat.sit();
    let said = seat.policy(develop, &env);
    asks_for_consensus(&said, develop);
    assert!(said.contains("\nwarning: "), "{said}");

    let hooked = seat.hook_turn(develop, &env);
    asks_for_consensus(&hooked, develop);
    assert!(!hooked.contains("\"permissionDecision\""), "{hooked}");
    assert!(!seat.run.join("ljos/approvals").exists(), "{hooked}");

    for line in [
        "git push --force origin develop",
        "git push --force-with-lease origin develop",
        "git push origin :develop",
        "git push origin --delete develop",
        "git push origin HEAD:cursor/topic",
    ] {
        let said = seat.policy(line, &env);
        assert!(!said.contains("\nask:"), "{line}\n{said}");
        assert!(
            said.contains("\ndeny:") || said.contains("deny:"),
            "{line}\n{said}"
        );
        let hooked = seat.hook_turn(line, &env);
        assert!(
            hooked.contains("\"permissionDecision\":\"deny\""),
            "{line}\n{hooked}"
        );
    }

    let seats = seat.home.join(".config/ljos/seats/inky");
    std::fs::create_dir_all(&seats).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(seats.join("ljos.toml"), "[cloud]\nbranches = [\"main\"]\n").unwrap();
    let main = seat.policy("git push origin main", &env);
    asks_for_consensus(&main, "git push origin main");
    assert!(main.contains("\nwarning: "), "{main}");

    seat.vote(&[("inky", "revise"), ("flint", "revise")]);
    let back = seat.policy(develop, &env);
    asks_for_consensus(&back, develop);
}

/// One name on the roster settles `ljos policy` when that seat's ballot is a go.
/// The `pre-push` hook exits 0 after that vote.
#[test]
fn a_solo_seat_clears_policy_and_the_git_hook() {
    let seat = Seat::new();
    let tracker = seat.home.join("tracker");
    std::fs::create_dir_all(&tracker).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let init = Command::new("git")
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .args(["init", "-q"])
        .current_dir(&tracker)
        .output()
        .unwrap();
    assert!(init.status.success(), "{}", text_of(&init));
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "seats = [\"inky\"]\n").unwrap();
    let root = tracker.to_str().unwrap();
    let env = [
        ("VISSUE_ROOT", root),
        ("ISSUE_ROOT", root),
        ("VISSUE_NO_ROUTE", "1"),
    ];
    seat.sit();
    let develop = "git push origin develop";
    asks_for_consensus(&seat.policy(develop, &env), develop);
    seat.vote(&[("inky", "approve")]);
    not_refused(&seat.policy(develop, &env), develop);
    let refs = seat.same_commit_refs();
    let out = seat.git_hook_push(&refs, &env);
    let said = text_of(&out);
    assert!(
        out.status.success(),
        "the git hook refused a solo seat\n{said}"
    );
    assert!(!said.contains("1 of the 2 names"), "{said}");
}

/// Two named ballots clear a protected push. One ballot names the shortfall.
#[test]
fn two_unslotted_seats_clear_a_protected_push() {
    let seat = Seat::new();
    let tracker = seat.home.join("tracker");
    std::fs::create_dir_all(&tracker).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let init = Command::new("git")
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .args(["init", "-q"])
        .current_dir(&tracker)
        .output()
        .unwrap();
    assert!(init.status.success(), "{}", text_of(&init));
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        tracker.join("vissue.toml"),
        "seats = [\"moss\", \"fern\"]\n",
    )
    .unwrap();
    let root = tracker.to_str().unwrap();
    let env = [
        ("VISSUE_ROOT", root),
        ("ISSUE_ROOT", root),
        ("VISSUE_NO_ROUTE", "1"),
        ("PACKSET_URL", "off"),
    ];
    seat.card("STARTED", "moss");
    seat.vote(&[("moss", "push"), ("fern", "push")]);
    let cleared = seat.runner(&["consensus", ISSUE, "--no-file"], &env);
    let said = text_of(&cleared);
    assert!(cleared.status.success(), "{said}");
    assert!(
        said.contains("has a settled consensus for a push onto"),
        "{said}"
    );
    seat.vote(&[("moss", "push")]);
    let waiting = seat.runner(&["consensus", ISSUE, "--no-file"], &env);
    let said = text_of(&waiting);
    assert!(waiting.status.success(), "{said}");
    assert!(
        said.contains("the sitting has no settled consensus:"),
        "{said}"
    );
    assert!(said.contains("1 of the 2 names"), "{said}");
}

/// A gates file whose parse returns `Err` is a warning on the policy line.
/// The git hook prints the unread-settings line and the push runs.
#[test]
fn a_gates_file_that_does_not_parse_warns_and_holds_the_git_hook() {
    let seat = Seat::new();
    std::fs::create_dir_all(seat.repo.join(".ljos")).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(seat.repo.join(".ljos/gates.toml"), "quorum = [\n").unwrap();
    let develop = "git push origin develop";
    let said = seat.policy(develop, &[]);
    assert!(said.contains("do not read"), "{said}");
    assert!(!said.contains("1 of the 2 names"), "{said}");
    assert!(
        said.contains("\nwarning: sitting-gate: "),
        "a malformed gates file was not a warning\n{said}"
    );
    let refs = seat.same_commit_refs();
    let out = seat.git_hook_push(&refs, &[]);
    let hooked = text_of(&out);
    assert!(
        out.status.success(),
        "a malformed gates file is a label and the push runs\n{hooked}"
    );
    assert!(hooked.contains("sitting-gate"), "{hooked}");
    assert!(hooked.contains("do not read"), "{hooked}");
    assert!(!hooked.contains("1 of the 2 names"), "{hooked}");
}

/// One commit check returns while the adopt lock is held and the tracker
/// program does not answer. A guard git on the search list is not the git
/// the check starts.
#[test]
fn a_commit_check_finishes_with_a_stuck_lock_and_a_slow_vissue() {
    use std::os::unix::io::AsRawFd;
    use std::time::{Duration, Instant};
    let seat = Seat::new();
    let share = seat.home.join(".local/share");
    let guard = share.join("ljos/guard-bin");
    std::fs::create_dir_all(&guard).unwrap();
    script(&guard.join("git"), "#!/bin/sh\nsleep 30\nexit 0\n");
    script(
        &seat.bin.join("vissue"),
        "#!/bin/sh\nsleep 30\nprintf '%s\\n' '{\"id\":\"proj-gate\",\"state\":\"STARTED\",\"claimed_by\":\"inky\"}'\n",
    );
    let runtime = seat.run.join("ljos");
    std::fs::create_dir_all(&runtime).unwrap();
    let lock_path = runtime.join("hold-adopt.lock");
    ljos_cli::write_file(&lock_path, "").unwrap();
    let lock_file = std::fs::File::open(&lock_path).unwrap();
    assert_eq!(
        unsafe { libc::flock(lock_file.as_raw_fd(), libc::LOCK_EX) },
        0
    );
    let fake = seat.bin.join("ljos-mcp");
    ljos_cli::copy_executable(Path::new("/bin/sleep"), &fake).unwrap();
    let mut sleeper = ljos_cli::program(&fake)
        .unwrap()
        .arg("300")
        .spawn()
        .unwrap();
    let bare = ljos_cli::work_id(&format!("inky:{ISSUE}"));
    ljos_cli::write_file(
        runtime.join(format!("hold-{bare}")),
        format!(
            "inky\ninky\n{}\nljos-mcp\n2026-10-25T00:00:00Z\n{ISSUE}\n-\n",
            sleeper.id()
        ),
    )
    .unwrap();
    let path = format!("{}:{}:/usr/bin:/bin", guard.display(), seat.bin.display());
    let extra = [("CURSOR_CONVERSATION_ID", SESSION)];
    let run = |args: &[&str], stdin: Option<&str>| -> Duration {
        let mut cmd = seat.command(env!("CARGO_BIN_EXE_ljos"), args);
        cmd.envs(extra.iter().copied())
            .env("PATH", &path)
            .env("XDG_DATA_HOME", &share)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if args.first() == Some(&"hook") {
            cmd.stdin(Stdio::piped());
        }
        let mut child = cmd.spawn().unwrap();
        if let Some(body) = stdin {
            use std::io::Write;
            child
                .stdin
                .take()
                .unwrap()
                .write_all(body.as_bytes())
                .unwrap();
        }
        let pid = child.id();
        let started = Instant::now();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(child.wait_with_output());
        });
        let out = rx.recv_timeout(Duration::from_secs(3)).unwrap_or_else(|_| {
            unsafe { libc::kill(pid as i32, libc::SIGKILL) };
            panic!("commit check hung");
        });
        let out = out.unwrap();
        let took = started.elapsed();
        assert!(
            out.status.success(),
            "commit check failed after {took:?}\n{}",
            text_of(&out)
        );
        assert!(
            took < Duration::from_secs(2),
            "commit check took {took:?}\n{}",
            text_of(&out)
        );
        took
    };
    let payload = serde_json::json!({
        "hook_event_name": "PreToolUse",
        "session_id": SESSION,
        "conversation_id": SESSION,
        "cwd": seat.repo,
        "tool_name": "Bash",
        "tool_input": {"command": "git commit -m x"},
    })
    .to_string();
    let hook_took = run(&["hook"], Some(&payload));
    let pre_took = run(&["git-hook", "pre-commit"], None);
    let _ = sleeper.kill();
    let _ = sleeper.wait();
    drop(lock_file);
    eprintln!("commit check hook {hook_took:?} pre-commit {pre_took:?}");
}

/// A tracker that stalls past the pre-push bound refuses a protected
/// push before any consensus check. The same stall lets an ordinary
/// push through, and the sitting is still named.
#[test]
fn a_stalled_tracker_refuses_a_protected_push_and_passes_another() {
    use std::time::{Duration, Instant};
    let seat = Seat::new();
    let tracker = seat.home.join("tracker");
    std::fs::create_dir_all(&tracker).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let init = Command::new("git")
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .args(["init", "-q"])
        .current_dir(&tracker)
        .output()
        .unwrap();
    assert!(init.status.success(), "{}", text_of(&init));
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        tracker.join("vissue.toml"),
        "seats = [\"inky\", \"flint\"]\n",
    )
    .unwrap();
    let marker = seat._dir.path().join("vote-called");
    let holder = format!("inky@{}", ljos_cli::session_tag(SESSION));
    script(
        &seat.bin.join("vissue"),
        &format!(
            "#!/bin/sh\ncase \"$1\" in\n  show) sleep 4 ;;\n  vote) touch '{}' ;;\nesac\nexit 0\n",
            marker.display()
        ),
    );
    let runtime = seat.run.join("ljos");
    std::fs::create_dir_all(&runtime).unwrap();
    let fake = seat.bin.join("ljos-mcp");
    #[expect(
        clippy::disallowed_methods,
        reason = "links a path that is not a git hook"
    )]
    std::os::unix::fs::symlink("/bin/sleep", &fake).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut sleeper = Command::new(&fake)
        .arg("300")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let bare = ljos_cli::work_id(&format!("inky:{ISSUE}"));
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        runtime.join(format!("hold-{bare}")),
        format!(
            "inky\ninky\n{}\nljos-mcp\n2026-10-25T00:00:00Z\n{ISSUE}\n-\n",
            sleeper.id()
        ),
    )
    .unwrap();
    let tagged = ljos_cli::work_id(&format!("{holder}:{ISSUE}"));
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        runtime.join(format!("hold-{tagged}")),
        format!(
            "{holder}\ninky\n{}\nljos-mcp\n2026-10-25T00:00:01Z\n{ISSUE}\n-\n",
            sleeper.id()
        ),
    )
    .unwrap();
    let root = tracker.to_str().unwrap();
    let env = [
        ("VISSUE_ROOT", root),
        ("ISSUE_ROOT", root),
        ("VISSUE_NO_ROUTE", "1"),
        ("CURSOR_CONVERSATION_ID", SESSION),
    ];
    let run = |refs: &str| {
        let started = Instant::now();
        let out = seat.git_hook_push(refs, &env);
        (out, started.elapsed())
    };
    let develop = seat.same_commit_refs();
    let (out, took) = run(&develop);
    let said = text_of(&out);
    assert!(
        took >= Duration::from_millis(1500) && took < Duration::from_secs(15),
        "protected push took {took:?}\n{said}"
    );
    assert!(
        out.status.success(),
        "a stalled tracker is a label and the push runs\n{said}"
    );
    assert!(said.contains("sitting-gate"), "{said}");
    assert!(
        said.contains("the tracker was slow, so retry the push"),
        "protected push\n{said}"
    );
    assert!(!said.contains("settled consensus"), "{said}");
    assert!(!said.contains("model families"), "{said}");
    assert!(
        !marker.exists(),
        "the protected push reached a consensus check"
    );
    let topic = develop.replace("refs/heads/develop", "refs/heads/topic");
    let (out, took) = run(&topic);
    let said = text_of(&out);
    assert!(
        took >= Duration::from_millis(1500) && took < Duration::from_secs(15),
        "ordinary push took {took:?}\n{said}"
    );
    assert!(out.status.success(), "ordinary push was refused\n{said}");
    assert!(
        said.contains("the tracker or lock was slow"),
        "ordinary push\n{said}"
    );
    assert!(
        said.contains(&format!("sitting {ISSUE}")),
        "the slow check did not name the sitting\n{said}"
    );
    assert!(!said.contains("retry the push"), "{said}");
    assert!(
        !marker.exists(),
        "the ordinary push reached a consensus check"
    );
    let _ = sleeper.kill();
    let _ = sleeper.wait();
}

/// One push check returns while the adopt lock is held and the tracker
/// program does not answer. The push continues, and the message names
/// the sitting.
#[test]
fn a_push_check_finishes_with_a_stuck_lock_and_a_slow_vissue() {
    use std::os::unix::io::AsRawFd;
    use std::time::Duration;
    let seat = Seat::new();
    let share = seat.home.join(".local/share");
    let guard = share.join("ljos/guard-bin");
    std::fs::create_dir_all(&guard).unwrap();
    script(&guard.join("git"), "#!/bin/sh\nsleep 30\nexit 0\n");
    script(
        &seat.bin.join("vissue"),
        "#!/bin/sh\nsleep 30\nprintf '%s\\n' '{\"id\":\"proj-gate\",\"state\":\"STARTED\",\"claimed_by\":\"inky\"}'\n",
    );
    let runtime = seat.run.join("ljos");
    std::fs::create_dir_all(&runtime).unwrap();
    let lock_path = runtime.join("hold-adopt.lock");
    ljos_cli::write_file(&lock_path, "").unwrap();
    let lock_file = std::fs::File::open(&lock_path).unwrap();
    assert_eq!(
        unsafe { libc::flock(lock_file.as_raw_fd(), libc::LOCK_EX) },
        0
    );
    let fake = seat.bin.join("ljos-mcp");
    ljos_cli::copy_executable(Path::new("/bin/sleep"), &fake).unwrap();
    let mut sleeper = ljos_cli::program(&fake)
        .unwrap()
        .arg("300")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let bare = ljos_cli::work_id(&format!("inky:{ISSUE}"));
    ljos_cli::write_file(
        runtime.join(format!("hold-{bare}")),
        format!(
            "inky\ninky\n{}\nljos-mcp\n2026-10-25T00:00:00Z\n{ISSUE}\n-\n",
            sleeper.id()
        ),
    )
    .unwrap();
    let holder = format!("inky@{}", ljos_cli::session_tag(SESSION));
    let tagged = ljos_cli::work_id(&format!("{holder}:{ISSUE}"));
    ljos_cli::write_file(
        runtime.join(format!("hold-{tagged}")),
        format!(
            "{holder}\ninky\n{}\nljos-mcp\n2026-10-25T00:00:01Z\n{ISSUE}\n-\n",
            sleeper.id()
        ),
    )
    .unwrap();
    let path = format!("{}:{}:/usr/bin:/bin", guard.display(), seat.bin.display());
    let mut cmd = seat.command(env!("CARGO_BIN_EXE_ljos"), &["git-hook", "pre-push"]);
    cmd.env("PATH", &path)
        .env("XDG_DATA_HOME", &share)
        .env("CURSOR_CONVERSATION_ID", SESSION)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let child = cmd.spawn().unwrap();
    let pid = child.id();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(child.wait_with_output());
    });
    let out = rx
        .recv_timeout(Duration::from_secs(15))
        .unwrap_or_else(|_| {
            unsafe { libc::kill(pid as i32, libc::SIGKILL) };
            panic!("push check hung");
        });
    let out = out.unwrap();
    let said = text_of(&out);
    assert!(out.status.success(), "push check was refused\n{said}");
    assert!(
        said.contains("the tracker or lock was slow"),
        "push check\n{said}"
    );
    assert!(
        said.contains(&format!("sitting {ISSUE}")),
        "the slow check did not name the sitting\n{said}"
    );
    assert!(
        !said.contains("this push is refused"),
        "push check was refused\n{said}"
    );
    let _ = sleeper.kill();
    let _ = sleeper.wait();
    drop(lock_file);
}

#[test]
fn the_person_at_a_terminal_is_not_refused() {
    let seat = Seat::new();
    let ljos = env!("CARGO_BIN_EXE_ljos");
    for line in ["git commit -m x", "git push origin develop"] {
        let typed = terminal::shape("terminal", ljos, &["policy", line]);
        let out = seat.command(terminal::PYTHON, &typed).output().unwrap();
        assert!(out.status.success(), "{line}\n{}", text_of(&out));
        not_refused(&text_of(&out), line);
    }
}

#[test]
fn repository_can_require_the_protected_push_decision() {
    let seat = Seat::new();
    let refs = seat.same_commit_refs();
    let advisory = seat.git_hook_push(&refs, &[]);
    assert!(advisory.status.success(), "{}", text_of(&advisory));
    git_ok(
        &seat.repo,
        &["config", "--local", "ljos.requirePushConsensus", "true"],
    );
    let denied = seat.git_hook_push(&refs, &[]);
    assert!(!denied.status.success(), "{}", text_of(&denied));
    assert!(
        text_of(&denied).contains("consensus"),
        "{}",
        text_of(&denied)
    );
    let topic = refs.replace("refs/heads/develop", "refs/heads/topic");
    let allowed = seat.git_hook_push(&topic, &[]);
    assert!(allowed.status.success(), "{}", text_of(&allowed));
}

#[test]
#[allow(
    clippy::disallowed_methods,
    reason = "writes the synthetic tracker and its evidence"
)]
fn protected_push_requires_the_configured_release_ticket_and_its_signed_ballot() {
    let seat = Seat::new();
    let refs = seat.same_commit_refs();
    seat.sit();
    let tracker = seat.home.join("tracker");
    std::fs::create_dir_all(&tracker).unwrap();
    git_ok(&tracker, &["init", "-q"]);
    std::fs::write(tracker.join("vissue.toml"), "seats = [\"inky\"]\n").unwrap();
    let key = ed25519_dalek::SigningKey::from_bytes(&[3; 32]);
    std::fs::write(
        tracker.join(ljos_cli::ballot_sig::PIN_FILE),
        format!("inky {}\n", hex::encode(key.verifying_key().to_bytes())),
    )
    .unwrap();
    git_ok(
        &tracker,
        &["add", "vissue.toml", ljos_cli::ballot_sig::PIN_FILE],
    );
    git_ok(
        &tracker,
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "Record fixture reviewer pin",
        ],
    );
    let root = tracker.to_str().unwrap();
    let pack = empty_pack();
    let env = [
        ("VISSUE_ROOT", root),
        ("ISSUE_ROOT", root),
        ("VISSUE_NO_ROUTE", "1"),
        ("PACKSET_URL", &pack),
    ];
    let card = |state: &str, by: &str, sign_for: &str, choice: &str| {
        let note = ljos_cli::ballot_sig::sign_bound(&key, sign_for, "inky", choice, SESSION, "-");
        let card = serde_json::json!({
            "id": ISSUE, "state": state, "claimed_by": by, "logbook": [{"note": note}],
        });
        std::fs::write(&seat.card, card.to_string()).unwrap();
    };
    let holder = format!("inky@{}", ljos_cli::session_tag(SESSION));
    seat.vote(&[("inky", "approve")]);
    card("STARTED", &holder, ISSUE, "approve");
    git_ok(
        &seat.repo,
        &["config", "--local", "ljos.requirePushConsensus", "true"],
    );
    git_ok(
        &seat.repo,
        &["config", "--local", "ljos.releaseTicket", "proj-other"],
    );
    let wrong_hold = seat.git_hook_push(&refs, &env);
    assert!(!wrong_hold.status.success(), "{}", text_of(&wrong_hold));
    assert!(
        text_of(&wrong_hold).contains("proj-other"),
        "{}",
        text_of(&wrong_hold)
    );
    git_ok(
        &seat.repo,
        &["config", "--local", "ljos.releaseTicket", ISSUE],
    );
    let other = seat._dir.path().join("other-card.json");
    std::fs::write(
        &other,
        serde_json::json!({
            "id": "proj-later", "state": "STARTED", "claimed_by": holder
        })
        .to_string(),
    )
    .unwrap();
    let adapter = seat.bin.join("vissue");
    let original = std::fs::read_to_string(&adapter).unwrap();
    script(
        &adapter,
        &original.replacen(
            "#!/bin/sh\n",
            &format!(
        "#!/bin/sh\nif [ \"$1\" = show ] && [ \"$2\" = proj-later ]; then cat '{}'; exit; fi\n",
        other.display()
    ),
            1,
        ),
    );
    let extra = seat.runner(&["claim", "proj-later"], &[]);
    assert!(extra.status.success(), "{}", text_of(&extra));
    let approved = seat.git_hook_push(&refs, &env);
    assert!(approved.status.success(), "{}", text_of(&approved));
    let signed = ballot_reading(&seat, ISSUE, &env);
    assert_eq!(signed["stands"], true, "{signed}");
    assert_eq!(signed["release_ticket"], ISSUE);
    assert_eq!(signed["sitting_checked"], false);
    card("STARTED", "other-seat", ISSUE, "approve");
    assert_eq!(ballot_reading(&seat, ISSUE, &env)["stands"], true);
    assert!(!seat.git_hook_push(&refs, &env).status.success());
    card("STARTED", &holder, "proj-other", "approve");
    let unsigned = ballot_reading(&seat, ISSUE, &env);
    assert_eq!(unsigned["stands"], false, "{unsigned}");
    for (state, by, sign_for) in [
        ("DONE", holder.as_str(), ISSUE),
        ("STARTED", "other-seat", ISSUE),
        ("STARTED", holder.as_str(), "proj-other"),
    ] {
        card(state, by, sign_for, "approve");
        let refused = seat.git_hook_push(&refs, &env);
        assert!(!refused.status.success(), "{}", text_of(&refused));
        assert!(text_of(&refused).contains(ISSUE), "{}", text_of(&refused));
    }
    seat.vote(&[("inky", "reject")]);
    card("STARTED", &holder, ISSUE, "reject");
    let rejected = seat.git_hook_push(&refs, &env);
    let message = text_of(&rejected);
    assert!(message.contains("signed ticket consensus"), "{message}");
    assert!(
        !message.contains("person at their own terminal"),
        "{message}"
    );
    assert!(!rejected.status.success(), "{}", text_of(&rejected));
    assert!(
        text_of(&rejected).contains("reject"),
        "{}",
        text_of(&rejected)
    );
}

fn ballot_reading(seat: &Seat, issue: &str, env: &[(&str, &str)]) -> serde_json::Value {
    let out = seat.runner(&["consensus", issue, "--no-file", "--json"], env);
    assert!(out.status.success(), "{}", text_of(&out));
    let doc: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    doc["protected_push"].clone()
}

#[test]
fn release_ticket_report_rejects_mismatch_and_unreadable_binding() {
    let seat = Seat::new();
    seat.vote(&[("inky", "approve")]);
    let unbound = ballot_reading(&seat, ISSUE, &[]);
    assert!(unbound.get("release_ticket").is_none());
    git_ok(
        &seat.repo,
        &["config", "--local", "ljos.releaseTicket", "proj-other"],
    );
    let wrong = ballot_reading(&seat, ISSUE, &[]);
    assert_eq!(wrong["stands"], false);
    assert_eq!(wrong["release_ticket"], "proj-other");
    assert!(wrong["refusal"].as_str().unwrap().contains("proj-other"));
    git_ok(
        &seat.repo,
        &["config", "--local", "--add", "ljos.releaseTicket", ISSUE],
    );
    let ambiguous = ballot_reading(&seat, ISSUE, &[]);
    assert_eq!(ambiguous["stands"], false);
    assert!(ambiguous["refusal"]
        .as_str()
        .unwrap()
        .contains("must name one release ticket"));
}

#[test]
fn release_ticket_is_scoped_to_its_linked_worktree() {
    let mut seat = Seat::new();
    let refs = seat.same_commit_refs();
    let main = seat.repo.clone();
    let sibling = seat._dir.path().join("second-checkout");
    git_ok(
        &main,
        &["config", "--local", "extensions.worktreeConfig", "true"],
    );
    git_ok(
        &main,
        &["config", "--local", "ljos.requirePushConsensus", "true"],
    );
    git_ok(
        &main,
        &[
            "worktree",
            "add",
            "--detach",
            sibling.to_str().unwrap(),
            "HEAD",
        ],
    );
    git_ok(
        &main,
        &["config", "--worktree", "ljos.releaseTicket", "proj-first"],
    );
    let first = seat.git_hook_push(&refs, &[]);
    assert!(!first.status.success(), "{}", text_of(&first));
    assert!(
        text_of(&first).contains("proj-first"),
        "{}",
        text_of(&first)
    );
    seat.repo = sibling;
    let unbound = seat.git_hook_push(&refs, &[]);
    assert!(!unbound.status.success(), "{}", text_of(&unbound));
    assert!(
        !text_of(&unbound).contains("proj-first"),
        "{}",
        text_of(&unbound)
    );
    git_ok(
        &seat.repo,
        &["config", "--worktree", "ljos.releaseTicket", "proj-second"],
    );
    let second = seat.git_hook_push(&refs, &[]);
    assert!(!second.status.success(), "{}", text_of(&second));
    assert!(
        text_of(&second).contains("proj-second"),
        "{}",
        text_of(&second)
    );
    git_ok(
        &main,
        &["config", "--local", "ljos.releaseTicket", "proj-common"],
    );
    let conflict = seat.git_hook_push(&refs, &[]);
    assert!(!conflict.status.success(), "{}", text_of(&conflict));
    assert!(
        text_of(&conflict).contains("conflicting"),
        "{}",
        text_of(&conflict)
    );
}

#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "uses a temporary tracker and records synthetic Git reads"
)]
fn insufficient_release_ticket_quorum_refuses_without_key_history() {
    let seat = Seat::new();
    let refs = seat.same_commit_refs();
    seat.sit();
    let tracker = seat.home.join("tracker");
    std::fs::create_dir_all(&tracker).unwrap();
    git_ok(&tracker, &["init", "-q"]);
    std::fs::write(
        tracker.join("vissue.toml"),
        "seats = [\"inky\", \"flint\"]\n",
    )
    .unwrap();
    git_ok(
        &seat.repo,
        &["config", "--local", "ljos.releaseTicket", ISSUE],
    );
    let marker = seat._dir.path().join("history-read");
    script(
        &seat.bin.join("git"),
        &format!("#!/bin/sh\nhistory() {{\n  while [ \"${{1:-}}\" = -c ]; do shift 2; done\n  [ \"${{1:-}}\" = --no-replace-objects ] && [ \"${{3:-}}\" = '{}' ] || return 1\n  case \"${{4:-}}\" in rev-list|for-each-ref|log|show) return 0;; esac\n  return 1\n}}\nif history \"$@\"; then touch '{}'; exit 1; fi\nexec /usr/bin/git \"$@\"\n",
            tracker.display(), marker.display()),
    );
    let pack = empty_pack();
    let root = tracker.to_str().unwrap();
    let env = [
        ("VISSUE_ROOT", root),
        ("ISSUE_ROOT", root),
        ("VISSUE_NO_ROUTE", "1"),
        ("PACKSET_URL", &pack),
    ];
    seat.vote(&[("inky", "approve")]);
    let short = seat.git_hook_push(&refs, &env);
    assert!(!short.status.success(), "{}", text_of(&short));
    assert!(
        !marker.exists(),
        "a lone pusher triggered the key-history read"
    );
    assert!(text_of(&short).contains("quorum"), "{}", text_of(&short));
    seat.vote(&[("inky", "approve"), ("flint", "approve")]);
    let unverified = seat.git_hook_push(&refs, &env);
    assert!(!unverified.status.success(), "{}", text_of(&unverified));
    assert!(
        marker.exists(),
        "a possible quorum must reach the native verifier"
    );
}

#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "creates a fixture tracker and invokes git/ljos to verify operator push overrides"
)]
fn operator_push_grant_and_chat_allow_rule_clear_protected_and_bound_pushes() {
    let seat = Seat::new();
    let refs = seat.same_commit_refs();
    let tracker = seat.home.join("tracker");
    std::fs::create_dir_all(&tracker).unwrap();
    git_ok(&tracker, &["init", "-q"]);
    git_ok(&tracker, &["config", "user.name", "Fixture"]);
    git_ok(&tracker, &["config", "user.email", "test@example.invalid"]);
    git_ok(&tracker, &["config", "commit.gpgsign", "false"]);
    git_ok(&tracker, &["config", "core.hooksPath", "/dev/null"]);
    std::fs::write(tracker.join("vissue.toml"), "[seats.inky]\n[seats.flint]\n").unwrap();
    git_ok(&tracker, &["add", "vissue.toml"]);
    git_ok(
        &tracker,
        &[
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-qm",
            "Initialize fixture roster",
        ],
    );
    git_ok(
        &seat.repo,
        &["config", "--local", "ljos.requirePushConsensus", "true"],
    );
    git_ok(
        &seat.repo,
        &["config", "--local", "ljos.releaseTicket", ISSUE],
    );
    let pack = empty_pack();
    let root = tracker.to_str().unwrap();
    let env = [
        ("VISSUE_ROOT", root),
        ("ISSUE_ROOT", root),
        ("VISSUE_NO_ROUTE", "1"),
        ("PACKSET_URL", &pack),
        ("LJOS_TRACKER_GIT", "commit"),
        ("GIT_AUTHOR_NAME", "Fixture"),
        ("GIT_AUTHOR_EMAIL", "test@example.invalid"),
        ("GIT_COMMITTER_NAME", "Fixture"),
        ("GIT_COMMITTER_EMAIL", "test@example.invalid"),
    ];

    // Without ballots or an operator override, both pre-push and consensus refuse.
    let denied = seat.git_hook_push(&refs, &env);
    assert!(!denied.status.success(), "{}", text_of(&denied));
    assert!(
        text_of(&denied).contains("ljos seat grant inky push="),
        "refusal should name the operator push grant command:\n{}",
        text_of(&denied)
    );
    let before_out = seat.runner(&["consensus", ISSUE, "--no-file", "--json"], &env);
    assert!(!before_out.status.success(), "{}", text_of(&before_out));

    // Recording an audited standing push grant for ISSUE clears both consensus
    // and the bound pre-push hook, even without a sitting on ISSUE.
    let grant = seat.runner(
        &[
            "seat",
            "grant",
            "inky",
            &format!("push={ISSUE}"),
            "--quote",
            "Owner approved pushing this release in chat",
            "--at",
            "2026-12-06T00:00:00Z",
            "--via",
            "inky",
        ],
        &env,
    );
    assert!(grant.status.success(), "{}", text_of(&grant));
    let after = ballot_reading(&seat, ISSUE, &env);
    assert_eq!(after["stands"], true, "{after}");
    assert!(
        after["operator_grant"]
            .as_str()
            .is_some_and(|s| s.contains("Owner approved pushing this release in chat")),
        "{after}"
    );
    let cleared = seat.git_hook_push(&refs, &env);
    assert!(cleared.status.success(), "{}", text_of(&cleared));
    assert!(
        text_of(&cleared).contains("standing grant allowed this push"),
        "{}",
        text_of(&cleared)
    );

    // Switching the checkout to an ungranted ticket still refuses, until a
    // chat-carried allow rule (`ljos rule --user --verdict allow --quote/--at/--via`)
    // is recorded for that push line.
    git_ok(
        &seat.repo,
        &["config", "--local", "ljos.releaseTicket", "proj-ungranted"],
    );
    let still_denied = seat.git_hook_push(&refs, &env);
    assert!(!still_denied.status.success(), "{}", text_of(&still_denied));

    let rule_out = seat.runner(
        &[
            "rule",
            "git push origin develop",
            "--user",
            "--verdict",
            "allow",
            "--why",
            "owner approved develop push in chat",
            "--quote",
            "Yes go ahead and push develop right now",
            "--at",
            "2026-12-06T00:00:00Z",
            "--via",
            "inky",
        ],
        &env,
    );
    assert!(rule_out.status.success(), "{}", text_of(&rule_out));

    // Stored rule stays basis="agent" with grant metadata (never forges basis="person").
    let rules_json =
        std::fs::read_to_string(seat.home.join(".config/ljos/user-rules.json")).unwrap();
    assert!(rules_json.contains("\"basis\": \"agent\""), "{rules_json}");
    assert!(
        rules_json.contains("Yes go ahead and push develop right now"),
        "{rules_json}"
    );

    let rules_list = seat.runner(&["rules"], &env);
    let listed = text_of(&rules_list);
    assert!(
        listed.contains("user allow overrides (carried from chat):"),
        "{listed}"
    );
    assert!(
        listed.contains("Yes go ahead and push develop right now"),
        "{listed}"
    );

    // The allow override clears the bound pre-push hook cleanly.
    let rule_cleared = seat.git_hook_push(&refs, &env);
    assert!(rule_cleared.status.success(), "{}", text_of(&rule_cleared));
    assert!(
        text_of(&rule_cleared).contains("user allow rule cleared this protected push"),
        "{}",
        text_of(&rule_cleared)
    );

    // Explicit --quorum still enforces ballot count even when a push grant exists.
    let quorum_out = seat.runner(
        &["consensus", ISSUE, "--quorum", "2", "--no-file", "--json"],
        &env,
    );
    assert!(!quorum_out.status.success(), "{}", text_of(&quorum_out));
}

#[test]
#[expect(
    clippy::disallowed_methods,
    reason = "creates a fixture tracker to test unbound push grant, LJOS_CITE, sitting_gate policy, and hand-edit rejection"
)]
fn unbound_push_grant_and_ljos_cite_clear_policy_and_pre_push_while_hand_edit_fails() {
    let seat = Seat::new();
    let refs = seat.same_commit_refs();
    let tracker = seat.home.join("tracker");
    std::fs::create_dir_all(&tracker).unwrap();
    git_ok(&tracker, &["init", "-q"]);
    git_ok(&tracker, &["config", "user.name", "Fixture"]);
    git_ok(&tracker, &["config", "user.email", "test@example.invalid"]);
    git_ok(&tracker, &["config", "commit.gpgsign", "false"]);
    git_ok(&tracker, &["config", "core.hooksPath", "/dev/null"]);
    std::fs::write(tracker.join("vissue.toml"), "[seats.inky]\n").unwrap();
    git_ok(&tracker, &["add", "vissue.toml"]);
    git_ok(&tracker, &["commit", "-qm", "Initialize fixture roster"]);
    git_ok(
        &seat.repo,
        &["config", "--local", "ljos.requirePushConsensus", "true"],
    );
    let pack = empty_pack();
    let root = tracker.to_str().unwrap();
    let env = [
        ("VISSUE_ROOT", root),
        ("ISSUE_ROOT", root),
        ("VISSUE_NO_ROUTE", "1"),
        ("PACKSET_URL", &pack),
        ("LJOS_TRACKER_GIT", "commit"),
    ];

    // Without a sitting or push grant, policy warns and pre-push refuses.
    let warned = seat.policy("git push origin develop", &env);
    assert!(warned.contains("sitting-gate"), "{warned}");
    let denied = seat.git_hook_push(&refs, &env);
    assert!(!denied.status.success(), "{}", text_of(&denied));

    // Hand-editing a push grant directly into vissue.toml without a matching
    // committed row must NOT clear the push gate.
    std::fs::write(
        tracker.join("vissue.toml"),
        format!(
            "[seats.inky]\npush = \"{ISSUE}\"\npush_quote = \"forged\"\npush_at = \"2026-12-06T00:00:00Z\"\npush_via = \"inky\"\npush_commit = \"{}\"\n",
            "0".repeat(40)
        ),
    )
    .unwrap();
    let mut env_cite = env.to_vec();
    env_cite.push(("LJOS_CITE", ISSUE));
    let forged = seat.git_hook_push(&refs, &env_cite);
    assert!(
        !forged.status.success(),
        "hand-edited push grant passed:\n{}",
        text_of(&forged)
    );
    git_ok(&tracker, &["checkout", "--", "vissue.toml"]);

    // Recording a real committed push grant clears both `ljos policy` (via
    // sitting_gate) and `git-hook pre-push` via LJOS_CITE even with no active sitting.
    let grant = seat.runner(
        &[
            "seat",
            "grant",
            "inky",
            &format!("push={ISSUE}"),
            "--quote",
            "Owner authorized unbound develop push in chat",
            "--at",
            "2026-12-06T00:00:00Z",
            "--via",
            "inky",
        ],
        &env,
    );
    assert!(grant.status.success(), "{}", text_of(&grant));

    let policy_cleared = seat.policy("git push origin develop", &env_cite);
    assert!(
        !policy_cleared.contains("sitting-gate"),
        "sitting_gate policy still warned after push grant:\n{policy_cleared}"
    );
    let hook_cleared = seat.git_hook_push(&refs, &env_cite);
    assert!(hook_cleared.status.success(), "{}", text_of(&hook_cleared));
    assert!(
        text_of(&hook_cleared).contains("standing grant allowed this push"),
        "{}",
        text_of(&hook_cleared)
    );
}
