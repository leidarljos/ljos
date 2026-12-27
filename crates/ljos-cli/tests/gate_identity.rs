//! A hook call is judged as the conversation its payload names. Many
//! conversations of one user share one runtime directory and one
//! `ljos hookd`, and the hook's own environment may name another of them
//! or none. The ticket `ljos sitting` took in a conversation's shell is
//! the one that conversation's calls count for, and no other's. The gate
//! labels a push with it and refuses nothing.

#![allow(
    clippy::disallowed_macros,
    reason = "a test writes its notes to the test harness, not to a person"
)]
#![cfg(target_os = "linux")]

ljos_test_boot::harness!();

#[path = "common/git.rs"]
mod isolated_git;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

const ISSUE: &str = "proj-gate";
const X_TICKET: &str = "proj-xxxx";
const Y_TICKET: &str = "proj-yyyy";
const Z_TICKET: &str = "proj-zzzz";
const MERGE: &str = "git merge --ff-only FETCH_HEAD";
const PUSH: &str = "git push origin develop";
const CONV_X: &str = "0199a1b2-c3d4-4e5f-8a6b-00000000000x";
const CONV_Y: &str = "0199a1b2-c3d4-4e5f-8a6b-00000000000y";
const CONV_Z: &str = "0199a1b2-c3d4-4e5f-8a6b-00000000000z";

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

/// One user's box: a stub tracker, a repo that is not the tracker, and
/// the runtime directory every conversation shares.
struct Box_ {
    _dir: tempfile::TempDir,
    bin: PathBuf,
    home: PathBuf,
    run: PathBuf,
    repo: PathBuf,
    card: PathBuf,
}

impl Box_ {
    fn new() -> Self {
        let dir = tempfile::Builder::new()
            .prefix("gi")
            .tempdir_in("/tmp")
            .unwrap();
        let root = dir.path().to_path_buf();
        let (bin, home, run, repo) = (
            root.join("bin"),
            root.join("home"),
            root.join("run"),
            root.join("repo"),
        );
        let card = root.join("card.json");
        for d in [&bin, &home, &run, &repo] {
            std::fs::create_dir_all(d).unwrap();
        }
        {
            ljos_cli::change_mode(&run, 0o700).unwrap();
        }
        script(
            &bin.join("claimdag"),
            "#!/bin/sh\ncase \"$1\" in\n  claim) echo gen=2 ;;\nesac\nexit 0\n",
        );
        script(
            &bin.join("vissue"),
            &format!(
                "#!/bin/sh\ncase \"$1\" in\n  show) if [ \"$2\" = {ISSUE} ] && [ -f '{c}' ]; then cat '{c}'; else echo '{{}}'; fi ;;\n  claims) echo '[]' ;;\n  claim) echo claimed ;;\n  *) echo '{{}}' ;;\nesac\nexit 0\n",
                c = card.display(),
            ),
        );
        let init = isolated_git::command()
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
        }
    }

    /// `PROGRAM ARGS` with this user's environment and `extra` on top.
    /// No conversation id unless `extra` names one.
    fn command(&self, program: &str, args: &[&str], extra: &[(&str, &str)]) -> Command {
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
            .env("CURSOR_AGENT", "1")
            .envs(extra.iter().copied())
            .current_dir(&self.repo)
            .stdin(Stdio::null());
        cmd
    }

    /// `ljos ARGS` as a tool call of conversation `conv` runs it.
    fn shell(&self, conv: &str, args: &[&str]) -> Output {
        let mut all = vec!["-w", env!("CARGO_BIN_EXE_ljos")];
        all.extend_from_slice(args);
        self.command("setsid", &all, &[("CURSOR_CONVERSATION_ID", conv)])
            .output()
            .unwrap()
    }

    /// The `ljos hook` answer to a `preToolUse` of `line` whose
    /// payload names `payload_conv`, in a hook process with `env`.
    fn hook(&self, payload_conv: &str, line: &str, env: &[(&str, &str)]) -> String {
        self.hook_with(&self.payload(Some(payload_conv.into()), line), env)
    }

    /// A `preToolUse` of `line` whose `conversation_id` is `conv`,
    /// or that has no such field when `conv` is `None`.
    fn payload(&self, conv: Option<serde_json::Value>, line: &str) -> String {
        let mut payload = serde_json::json!({
            "cursor_version": "2.4.0",
            "hook_event_name": "preToolUse",
            "session_id": "cursor-sess-0002bbbb",
            "cwd": self.repo,
            "tool_name": "Shell",
            "tool_input": {"command": line},
        });
        if let Some(conv) = conv {
            payload["conversation_id"] = conv;
        }
        payload.to_string()
    }

    fn hook_with(&self, payload: &str, env: &[(&str, &str)]) -> String {
        let mut cmd = self.command("setsid", &["-w", env!("CARGO_BIN_EXE_ljos"), "hook"], env);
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
        text_of(&child.wait_with_output().unwrap())
    }

    /// `ljos git-hook pre-push` as conversation `conv`. Empty stdin names
    /// no protected ref. The sitting check still runs.
    fn pre_push(&self, conv: &str) -> String {
        let mut cmd = self.command(
            "setsid",
            &["-w", env!("CARGO_BIN_EXE_ljos"), "git-hook", "pre-push"],
            &[("CURSOR_CONVERSATION_ID", conv), ("LJOS_HOOKD", "off")],
        );
        let child = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        text_of(&child.wait_with_output().unwrap())
    }

    /// Shells a process `runner` starts one after another, as a runner
    /// starts each of its conversations' tool calls under itself. The
    /// runner runs with `env`; each step's shell is started with the
    /// conversation id the step names, or the runner's own. `$LJOS` is the
    /// binary and `$PAYLOAD` a file holding `payload`. Says what every
    /// shell said, and the last one's exit status as `EXIT n`.
    fn under(
        &self,
        runner: &Path,
        env: &[(&str, &str)],
        payload: &str,
        steps: &[(Option<&str>, &str)],
    ) -> String {
        let file = self.run.join("payload.json");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&file, payload).unwrap();
        let mut all = vec![("LJOS", env!("CARGO_BIN_EXE_ljos"))];
        let file = file.display().to_string();
        all.push(("PAYLOAD", &file));
        all.extend_from_slice(env);
        let steps = serde_json::to_string(steps).unwrap();
        let out = self
            .command(runner.to_str().unwrap(), &["-c", RUNNER, &steps], &all)
            .output()
            .unwrap();
        text_of(&out)
    }

    /// `sh -c LINE` started with `env`, as a runner starts one tool call.
    fn sh(&self, env: &[(&str, &str)], line: &str) -> Output {
        let mut all = vec![("LJOS", env!("CARGO_BIN_EXE_ljos"))];
        all.extend_from_slice(env);
        self.command("sh", &["-c", line], &all).output().unwrap()
    }

    /// `bash -c LINE` started with `env`, including `SHLVL` as bash sets it.
    fn bash(&self, env: &[(&str, &str)], line: &str) -> Output {
        let mut all = vec![("LJOS", env!("CARGO_BIN_EXE_ljos"))];
        all.extend_from_slice(env);
        self.command("bash", &["-c", line], &all).output().unwrap()
    }

    fn card(&self, by: &str) {
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            &self.card,
            serde_json::json!({"id": ISSUE, "state": "STARTED", "claimed_by": by}).to_string(),
        )
        .unwrap();
    }

    fn gate_row(&self, conv: &str) -> String {
        let said = text_of(&self.shell(conv, &["doctor", "--all"]));
        said.lines()
            .find(|line| line.contains("\tsitting gate\t"))
            .unwrap_or_else(|| panic!("no sitting gate row:\n{said}"))
            .to_string()
    }
}

/// `child`'s comm once it has exec'd `want`. `spawn` returns when the
/// exec's close-on-exec pipe closes, a moment before the kernel renames
/// the process, so the first read can still give the parent's thread name.
fn exec_comm(child: &Child, want: &str) -> String {
    let path = format!("/proc/{}/comm", child.id());
    for _ in 0..500 {
        let comm = std::fs::read_to_string(&path).unwrap();
        if comm.trim() == want {
            return comm;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    panic!("{path} never named {want}");
}

/// `ljos hookd` started as conversation `conv` would start it, once its
/// socket answers. Killed on drop.
struct Hookd(Child);

impl Hookd {
    fn start(home: &Box_, conv: &str) -> Self {
        let child = home
            .command(
                env!("CARGO_BIN_EXE_ljos"),
                &["hookd"],
                &[("CURSOR_CONVERSATION_ID", conv)],
            )
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let sock = home.run.join("ljos/hookd.sock");
        let started = Instant::now();
        while std::os::unix::net::UnixStream::connect(&sock).is_err() {
            assert!(
                started.elapsed() < Duration::from_secs(5),
                "hookd never listened on {}",
                sock.display()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        Self(child)
    }

    fn still_serves(&mut self) -> bool {
        self.0.try_wait().unwrap().is_none()
    }
}

impl Drop for Hookd {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

const RUNNER: &str = "
import json, os, subprocess, sys
rc = 0
for conv, line in json.loads(sys.argv[1]):
    env = dict(os.environ)
    if conv is not None:
        env['CURSOR_CONVERSATION_ID'] = conv
    rc = subprocess.call(['sh', '-c', line], env=env, stderr=subprocess.STDOUT)
print('EXIT', rc)
";

fn holder(conv: &str) -> String {
    format!("inky@{}", ljos_cli::session_tag(conv))
}

/// The gate has no line on `what`.
fn no_gate_line(said: &str, what: &str) {
    assert!(
        !said.contains("sitting-gate"),
        "the gate has a line on {what}:\n{said}"
    );
}

/// The label on a push onto a protected branch names `ticket`, or says
/// that the conversation sits on none.
fn labelled_with(ticket: Option<&str>, said: &str, what: &str) {
    let says = ticket.map_or("this conversation sits on none".into(), |ticket| {
        format!("`ljos consensus {ticket} --no-file`")
    });
    assert!(
        said.contains("sitting-gate") && said.contains(&says),
        "the label on {what} does not say {says}:\n{said}"
    );
}

/// Whose a hook call is, as its answers show: `ask` puts a shell line to
/// the hook in that call. The gate has no line on a merge, whoever makes
/// it. It labels a push with the ticket held by the call's conversation, or
/// by the seat itself.
fn counts_for(ticket: Option<&str>, what: &str, ask: impl Fn(&str) -> String) {
    no_gate_line(&ask(MERGE), &format!("a merge, {what}"));
    labelled_with(ticket, &ask(PUSH), &format!("a push, {what}"));
}

/// The `ljos seat` that a call ran names the holder of `conv`.
fn speaks_for(conv: &str, said: &str, what: &str) {
    assert_eq!(seat_holder(said), holder(conv), "{what}:\n{said}");
}

fn drain(home: &Box_) {
    let out = home
        .command(env!("CARGO_BIN_EXE_ljos"), &["hook", "--drain"], &[])
        .output()
        .unwrap();
    assert!(out.status.success(), "drain: {}", text_of(&out));
}

/// `row`, what `ljos doctor` says of the gate, names `ISSUE` as the ticket
/// its conversation sits on.
fn sits_on_the_issue(row: &str, what: &str) {
    let says = format!("this conversation sits on {ISSUE}");
    assert!(row.contains(&says), "{what}:\n{row}");
}

fn sits_nowhere(row: &str, what: &str) {
    assert!(row.contains("holds no live sitting"), "{what}:\n{row}");
}

fn timed_calls(home: &Box_) -> usize {
    std::fs::read_to_string(home.run.join("ljos/hook-times.log"))
        .unwrap_or_default()
        .lines()
        .filter(|line| line.starts_with("hook "))
        .count()
}

#[test]
fn a_hookd_started_by_one_conversation_judges_each_call_as_its_own() {
    let home = Box_::new();
    let mut hookd = Hookd::start(&home, CONV_Y);

    // `ljos sitting` takes the claim this writes once the whole seat
    // answers; the stub box has no pack, so the claim is taken directly.
    let sat = home.shell(CONV_X, &["claim", ISSUE]);
    assert!(sat.status.success(), "ljos claim: {}", text_of(&sat));
    home.card(&holder(CONV_X));
    let row = home.gate_row(CONV_X);
    assert!(
        row.contains(&format!("this conversation sits on {ISSUE}")),
        "{row}"
    );
    sits_nowhere(&home.gate_row(CONV_Y), "the doctor of Y");

    counts_for(Some(ISSUE), "X's call, no id in the hook's env", |line| {
        home.hook(CONV_X, line, &[])
    });
    counts_for(Some(ISSUE), "X's call, Y's id in the hook's env", |line| {
        home.hook(CONV_X, line, &[("CURSOR_CONVERSATION_ID", CONV_Y)])
    });
    counts_for(None, "Y's call", |line| {
        home.hook(CONV_Y, line, &[("CURSOR_CONVERSATION_ID", CONV_Y)])
    });
    counts_for(None, "Z's call", |line| home.hook(CONV_Z, line, &[]));
    counts_for(None, "Z's call, X's id in the hook's env", |line| {
        home.hook(CONV_Z, line, &[("CURSOR_CONVERSATION_ID", CONV_X)])
    });

    assert!(hookd.still_serves(), "the hookd started by Y went away");
    assert!(
        timed_calls(&home) >= 5,
        "the calls did not go through hookd"
    );
}

/// A live hold for conversation A, written by hand, and A's payload in a
/// hook whose environment does or does not carry A's id.
#[test]
fn a_live_hold_counts_for_its_conversation_without_its_id_in_the_hook_env() {
    const CONV_A: &str = "cursor-conv-0001aaaa";
    const CONV_B: &str = "cursor-conv-0009bbbb";
    let home = Box_::new();
    home.card(&holder(CONV_A));
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut sleeper = Command::new("sleep").arg("300").spawn().unwrap();
    let comm = exec_comm(&sleeper, "sleep");
    std::fs::create_dir_all(home.run.join("ljos")).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        home.run.join("ljos/hold-live"),
        format!(
            "{}\ninky\n{}\n{}\n2026-10-25T00:00:00Z\n{ISSUE}\n-\n",
            holder(CONV_A),
            sleeper.id(),
            comm.trim()
        ),
    )
    .unwrap();

    let row = home.gate_row(CONV_A);
    assert!(
        row.contains(&format!("this conversation sits on {ISSUE}")),
        "{row}"
    );
    sits_nowhere(&home.gate_row(CONV_B), "the doctor of B");
    counts_for(Some(ISSUE), "A's call with A's id in the env", |line| {
        home.hook(CONV_A, line, &[("CURSOR_CONVERSATION_ID", CONV_A)])
    });
    counts_for(Some(ISSUE), "A's call without an id in the env", |line| {
        home.hook(CONV_A, line, &[])
    });
    counts_for(None, "B's call", |line| home.hook(CONV_B, line, &[]));

    let _ = sleeper.kill();
    let _ = sleeper.wait();
}

/// A `conversation_id` that names nobody sits on no ticket, whatever id
/// the hook's own environment carries. A blank string is not such a name:
/// it is resolved below. A payload without the field still falls back
/// to the environment.
#[test]
fn an_unusable_conversation_id_sits_on_no_ticket_and_is_not_read_from_the_env() {
    let home = Box_::new();
    let sat = home.shell(CONV_X, &["claim", ISSUE]);
    assert!(sat.status.success(), "ljos claim: {}", text_of(&sat));
    home.card(&holder(CONV_X));
    let env = [("CURSOR_CONVERSATION_ID", CONV_X)];
    for bad in [
        serde_json::json!("-"),
        serde_json::json!(null),
        serde_json::json!("null"),
        serde_json::json!("ab"),
        serde_json::json!(format!("{CONV_X}\n")),
        serde_json::json!(7),
    ] {
        counts_for(None, &format!("conversation_id {bad}"), |line| {
            home.hook_with(&home.payload(Some(bad.clone()), line), &env)
        });
    }
    counts_for(
        Some(ISSUE),
        "no conversation_id, X's id in the env",
        |line| home.hook_with(&home.payload(None, line), &env),
    );
}

/// A blank `conversation_id` is the id the CLI would read. With that id
/// in the environment the sitting is found and the book's clock moves.
/// With no id there, the call names nobody and sits on no ticket.
#[test]
fn a_blank_conversation_id_reads_the_env_and_touches_the_book() {
    let home = Box_::new();
    let sat = home.shell(CONV_X, &["claim", ISSUE]);
    assert!(sat.status.success(), "ljos claim: {}", text_of(&sat));
    home.card(&holder(CONV_X));
    let x = [("CURSOR_CONVERSATION_ID", CONV_X)];
    for blank in [serde_json::json!(""), serde_json::json!("   ")] {
        counts_for(
            Some(ISSUE),
            &format!("conversation_id {blank}, X in the env"),
            |line| home.hook_with(&home.payload(Some(blank.clone()), line), &x),
        );
    }
    let blank = |env: &[(&str, &str)], line: &str| {
        home.hook_with(&home.payload(Some("".into()), line), env)
    };
    counts_for(None, "blank id, no id is stamped", |line| blank(&[], line));
    counts_for(
        Some(ISSUE),
        "blank id, X in CURSOR_CONVERSATION_ID ahead of the agent id and LJOS_SESSION_ID",
        |line| {
            blank(
                &[
                    ("CURSOR_CONVERSATION_ID", CONV_X),
                    ("CURSOR_AGENT_ID", CONV_Y),
                    ("LJOS_SESSION_ID", CONV_Z),
                ],
                line,
            )
        },
    );
    counts_for(
        None,
        "blank id, Z in CURSOR_CONVERSATION_ID, Y only in CURSOR_AGENT_ID",
        |line| {
            blank(
                &[
                    ("CURSOR_AGENT_ID", CONV_Y),
                    ("CURSOR_CONVERSATION_ID", CONV_Z),
                ],
                line,
            )
        },
    );
    counts_for(
        None,
        "blank id with only CURSOR_AGENT_ID, which names no session",
        |line| blank(&[("CURSOR_AGENT_ID", CONV_X)], line),
    );

    let y_ahead_of_x = [
        ("CODEX_THREAD_ID", CONV_Y),
        ("CURSOR_CONVERSATION_ID", CONV_X),
    ];
    let y_sat = home
        .command(
            "setsid",
            &["-w", env!("CARGO_BIN_EXE_ljos"), "claim", Y_TICKET],
            &[("CODEX_THREAD_ID", CONV_Y)],
        )
        .output()
        .unwrap();
    assert!(y_sat.status.success(), "claim under Y: {}", text_of(&y_sat));
    counts_for(
        Some(Y_TICKET),
        "blank id, Y in CODEX_THREAD_ID ahead of X in CURSOR_CONVERSATION_ID",
        |line| blank(&y_ahead_of_x, line),
    );
    let said = blank(&y_ahead_of_x, MERGE);
    assert!(
        !said.contains("\"permission\":\"deny\""),
        "a merge with a blank id does not run:\n{said}"
    );

    let raw = home
        .command(
            "setsid",
            &["-w", env!("CARGO_BIN_EXE_ljos"), "claim", Z_TICKET],
            &[("LJOS_SESSION_ID", CONV_Z)],
        )
        .output()
        .unwrap();
    assert!(raw.status.success(), "claim under Z: {}", text_of(&raw));
    counts_for(
        Some(Z_TICKET),
        "blank id, Z in LJOS_SESSION_ID alone",
        |line| blank(&[("LJOS_SESSION_ID", CONV_Z)], line),
    );

    home.card(&holder(CONV_X));
    let touch = |conv: Option<serde_json::Value>, env: &[(&str, &str)]| {
        let mut payload = serde_json::json!({
            "cursor_version": "2.4.0",
            "hook_event_name": "beforeShellExecution",
            "cwd": home.repo,
            "command": "true",
        });
        if let Some(conv) = conv {
            payload["conversation_id"] = conv;
        }
        home.hook_with(&payload.to_string(), env);
        drain(&home);
    };
    touch(Some(CONV_X.into()), &x);
    touch(Some("".into()), &x);
    touch(Some(CONV_X.into()), &x);
}

/// The box's hook payload names no conversation: every id is empty, the
/// transcript path is null, and the hook process has no session variable.
/// The gate has no line on a merge or on a push onto a topic branch, and
/// the book log records the call. A push onto `develop` gets a label, since
/// no ticket's seats can clear a call that sits on none. An `rm -rf`
/// outside a temp directory runs with the `rm-rf-outside-tmp` warning line,
/// and the bypass log keeps the label. A conversation with no sitting, and
/// a non-empty id that names nobody, get the same label on that push.
#[test]
fn a_payload_with_no_conversation_id_sits_on_no_ticket() {
    let home = Box_::new();
    let topic = "git push origin topic";
    let blank = |event: &str, line: &str, conv: Option<&str>| {
        let mut payload = serde_json::json!({
            "conversation_id": "",
            "generation_id": "",
            "session_id": "",
            "model": "unknown",
            "transcript_path": null,
            "user_email": null,
            "cursor_version": "1.0.0",
            "cwd": home.repo,
            "workspace_roots": [home.repo],
            "tool_use_id": "11111111-2222-3333-4444-555555555555",
            "hook_event_name": event,
            "command": line,
            "tool_name": "Shell",
            "tool_input": {"command": line},
        });
        if let Some(conv) = conv {
            payload["conversation_id"] = conv.into();
        }
        payload.to_string()
    };
    let on = [("LJOS_GUARD", "on")];
    for event in ["preToolUse", "beforeShellExecution"] {
        let said = home.hook_with(&blank(event, topic, None), &on);
        no_gate_line(
            &said,
            &format!("{event} topic push with no conversation id"),
        );
        counts_for(None, &format!("{event} with no conversation id"), |line| {
            let said = home.hook_with(&blank(event, line, None), &on);
            assert!(
                line == MERGE || said.contains("settled consensus"),
                "{said}"
            );
            said
        });
    }
    let log = std::fs::read_to_string(home.run.join("ljos/book.log")).unwrap_or_default();
    assert!(
        log.contains("unattributed"),
        "the book log did not record the call:\n{log}"
    );
    let omitted = serde_json::json!({
        "cursor_version": "1.0.0",
        "hook_event_name": "preToolUse",
        "cwd": home.repo,
        "tool_name": "Shell",
        "tool_input": {"command": PUSH},
    })
    .to_string();
    let omitted_said = home.hook_with(&omitted, &on);
    assert!(omitted_said.contains("settled consensus"), "{omitted_said}");
    labelled_with(None, &omitted_said, "a push whose payload omits every id");
    for line in ["rm -rf /home/x", "rm -rf ~/.ssh"] {
        let rm = home.hook_with(&blank("preToolUse", line, None), &on);
        assert!(
            rm.contains("\"permission\":\"allow\"")
                && rm.contains(
                    "allow\twarn\trm-rf-outside-tmp\ta recursive delete reaches outside /tmp and /var/tmp"
                ),
            "{line} did not run with its warning:\n{rm}"
        );
        let bypass = std::fs::read_to_string(home.home.join(".local/share/ljos/bypass.jsonl"))
            .unwrap_or_default();
        assert!(
            bypass.lines().any(|row| row.contains("\"kind\":\"warn\"")
                && row.contains("\"rule\":\"rm-rf-outside-tmp\"")
                && row.contains(line)),
            "the bypass log has no label for {line}:\n{bypass}"
        );
    }
    for conv in [CONV_Z, "-"] {
        let said = home.hook_with(&blank("preToolUse", PUSH, Some(conv)), &on);
        labelled_with(
            None,
            &said,
            &format!("a push whose conversation_id is {conv}"),
        );
    }
}

/// A hook call or shell that names its conversation is not judged as the
/// holder `LJOS_HOLD` names in the environment.
#[test]
fn a_named_call_ignores_ljos_hold_in_the_hook_env() {
    let home = Box_::new();
    let sat = home.shell(CONV_X, &["claim", ISSUE]);
    assert!(sat.status.success(), "ljos claim: {}", text_of(&sat));
    home.card(&holder(CONV_X));
    let hold = holder(CONV_X);
    let env = [("LJOS_HOLD", hold.as_str())];
    counts_for(None, "Z's call with X's LJOS_HOLD", |line| {
        home.hook(CONV_Z, line, &env)
    });
    let z_hold = |args: &[&str]| {
        let mut all = vec!["-w", env!("CARGO_BIN_EXE_ljos")];
        all.extend_from_slice(args);
        let env = [
            ("CURSOR_CONVERSATION_ID", CONV_Z),
            ("LJOS_HOLD", hold.as_str()),
        ];
        home.command("setsid", &all, &env).output().unwrap()
    };
    counts_for(
        None,
        "judged by Z's `ljos policy` with X's LJOS_HOLD",
        |line| {
            let mut args = vec!["policy", "--"];
            args.extend(line.split(' '));
            text_of(&z_hold(&args))
        },
    );
    let out = z_hold(&["git-hook", "pre-commit"]);
    assert!(out.status.success(), "{}", text_of(&out));
    no_gate_line(&text_of(&out), "Z's pre-commit hook with X's LJOS_HOLD");
    speaks_for(
        CONV_Z,
        &text_of(&z_hold(&["seat"])),
        "Z's seat with X's LJOS_HOLD",
    );
}

/// An unbound `ljos hook` call (a `PreToolUse` payload with no
/// `conversation_id`, as `force_push_sample` runs) honors `LJOS_HOLD`
/// even when the hook process inherits `the runner mark` or
/// `the conversation id` from an outer shell.
#[test]
fn an_unbound_hook_call_with_ljos_hold_honors_the_configured_holder() {
    let home = Box_::new();
    let sat = home.shell(CONV_X, &["claim", ISSUE]);
    assert!(sat.status.success(), "ljos claim: {}", text_of(&sat));
    home.card(&holder(CONV_X));
    let hold = holder(CONV_X);
    counts_for(
        Some(ISSUE),
        "unbound PreToolUse hook with LJOS_HOLD=X under outer CURSOR_CONVERSATION_ID=Z",
        |line| {
            let unbound = serde_json::json!({
                "hook_event_name": "PreToolUse",
                "tool_name": "Bash",
                "tool_input": {"command": line},
                "cwd": home.repo,
            })
            .to_string();
            home.hook_with(
                &unbound,
                &[
                    ("LJOS_HOLD", hold.as_str()),
                    ("CURSOR_AGENT", "1"),
                    ("CURSOR_CONVERSATION_ID", CONV_Z),
                ],
            )
        },
    );
}

/// The gate's conversation comes from `conversation_id` alone. A payload
/// whose `session_id` or `sessionId` is X's conversation id but that has
/// no `conversation_id` is judged by the hook's environment, here Y's.
#[test]
fn a_session_id_never_names_the_gates_conversation() {
    let home = Box_::new();
    let sat = home.shell(CONV_X, &["claim", ISSUE]);
    assert!(sat.status.success(), "ljos claim: {}", text_of(&sat));
    home.card(&holder(CONV_X));
    for key in ["session_id", "sessionId"] {
        counts_for(
            None,
            &format!("{key} is X's id, Y's id in the env"),
            |line| {
                let payload = serde_json::json!({
                    "cursor_version": "2.4.0",
                    "hook_event_name": "preToolUse",
                    key: CONV_X,
                    "cwd": home.repo,
                    "tool_name": "Shell",
                    "tool_input": {"command": line},
                })
                .to_string();
                home.hook_with(&payload, &[("CURSOR_CONVERSATION_ID", CONV_Y)])
            },
        );
    }
}

/// A subagent has its own conversation id, `sand-sub...`, and no parent
/// in its payload. The runner starts its tools under the process that
/// opened the parent's sitting. That process's own environment names X and
/// X's hold recorded its pid, so the subagent sits on X's ticket, under a
/// holder of its own. Any other id is judged by its name alone, so Z does
/// not sit on it for being a child of X's process. A shared parent that
/// names no conversation, or a wrapper such as `ljos`, links nobody, so
/// there neither Z nor Z's subagent sits on X's ticket.
#[test]
fn a_subagent_writes_under_its_parents_sitting_and_z_does_not() {
    const SUB: &str = "sand-subagent-0001cccc";
    let home = Box_::new();
    home.card(&holder(CONV_X));
    let python = PathBuf::from("/usr/bin/python3");
    let x = [("CURSOR_CONVERSATION_ID", CONV_X)];
    let claim = format!("\"$LJOS\" claim {ISSUE} >/dev/null 2>&1");
    let hook = "\"$LJOS\" hook < \"$PAYLOAD\"";
    let commit = "\"$LJOS\" seat; exec \"$LJOS\" git-hook pre-commit";
    let doctor = "\"$LJOS\" doctor --all";

    for (shell, what) in [(CONV_X, "the parent's"), (CONV_Y, "another conversation's")] {
        let said = home.under(
            &python,
            &x,
            &home.payload(Some(SUB.into()), MERGE),
            &[(None, &claim), (Some(shell), hook)],
        );
        no_gate_line(
            &said,
            &format!("the subagent's merge, {what} id in the hook env"),
        );
    }
    let said = home.under(&python, &x, "", &[(None, &claim), (Some(SUB), doctor)]);
    sits_on_the_issue(&said, "the subagent's doctor under X's process");
    let said = home.under(&python, &x, "", &[(None, &claim), (Some(SUB), commit)]);
    commit_of(SUB, &said, "the subagent's commit under X's process");
    let said = home.under(&python, &x, "", &[(None, &claim), (Some(CONV_Z), commit)]);
    commit_of(CONV_Z, &said, "Z's commit under X's process");
    counts_for(None, "Z's call under X's process", |line| {
        home.under(
            &python,
            &x,
            &home.payload(Some(CONV_Z.into()), line),
            &[(None, &claim), (None, hook)],
        )
    });
    let said = home.under(&python, &x, "", &[(None, &claim), (Some(CONV_Z), doctor)]);
    sits_nowhere(&said, "Z's doctor under X's process");

    // Shared id-less parent: X claims in its shell, then Z's subagent and Z
    // run under the same shared parent.
    for (conv, what) in [(SUB, "Z's subagent"), (CONV_Z, "Z")] {
        let under = "under a shared parent that names no conversation";
        counts_for(None, &format!("a call of {what} {under}"), |line| {
            home.under(
                &python,
                &[],
                &home.payload(Some(conv.into()), line),
                &[(Some(CONV_X), &claim), (Some(CONV_Z), hook)],
            )
        });
        let ran = |line| {
            home.under(
                &python,
                &[],
                "",
                &[(Some(CONV_X), &claim), (Some(conv), line)],
            )
        };
        sits_nowhere(&ran(doctor), &format!("the doctor of {what} {under}"));
        commit_of(conv, &ran(commit), &format!("a commit of {what} {under}"));
    }

    let fake = home.run.join("fake");
    std::fs::create_dir_all(&fake).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "links a path that is not a git hook"
    )]
    std::os::unix::fs::symlink(&python, fake.join("ljos")).unwrap();
    let forge = format!(
        "mkdir -p \"$XDG_RUNTIME_DIR/ljos\"; printf '%s\\n' '{}' inky \"$PPID\" ljos 2026-10-25T00:00:00Z {ISSUE} - > \"$XDG_RUNTIME_DIR/ljos/hold-fake\"",
        holder(CONV_X)
    );
    counts_for(
        None,
        "a subagent's call under an ljos process that names X",
        |line| {
            home.under(
                &fake.join("ljos"),
                &x,
                &home.payload(Some(SUB.into()), line),
                &[(None, &forge), (None, hook)],
            )
        },
    );
    let said = home.under(
        &fake.join("ljos"),
        &x,
        "",
        &[(None, &forge), (Some(SUB), doctor)],
    );
    sits_nowhere(
        &said,
        "a subagent's doctor under an ljos process that names X",
    );
}

/// A terminal harness gives its hooks the stamp it gives the conversation's
/// shells, and the gate reads the holder there. A subagent's call, which
/// carries the parent's `session_id` and an `agent_id`, counts for the
/// parent's ticket. So does a call whose payload has no session key, or a
/// `session_id` that names nobody.
#[test]
fn a_terminal_harness_call_counts_for_the_conversation_its_hook_is_stamped_with() {
    const P: &str = "claude-sess-0001aaaa";
    let home = Box_::new();
    let p = [("CLAUDE_SESSION_ID", P)];
    let sat = home
        .command(
            "setsid",
            &["-w", env!("CARGO_BIN_EXE_ljos"), "claim", ISSUE],
            &p,
        )
        .output()
        .unwrap();
    assert!(sat.status.success(), "ljos claim: {}", text_of(&sat));
    home.card(&holder(P));
    let ask = |session: Option<serde_json::Value>, line: &str| {
        let mut payload = serde_json::json!({
            "hook_event_name": "PreToolUse",
            "agent_id": "agent-0001",
            "tool_name": "Bash",
            "tool_input": {"command": line},
            "cwd": home.repo,
        });
        if let Some(session) = session {
            payload["session_id"] = session;
        }
        home.hook_with(&payload.to_string(), &p)
    };
    counts_for(Some(ISSUE), "the subagent's call", |line| {
        ask(Some(P.into()), line)
    });
    counts_for(Some(ISSUE), "a call with no session key", |line| {
        ask(None, line)
    });
    for bad in [
        serde_json::json!(""),
        serde_json::json!("-"),
        serde_json::json!(null),
        serde_json::json!("ab"),
    ] {
        let what = format!("a call whose session_id is {bad}");
        counts_for(Some(ISSUE), &what, |line| ask(Some(bad.clone()), line));
    }

    // A subagent when the shell has no session id stamped: the parent sits
    // under the runner process (comm=python3) as the bare seat, whose hold
    // every conversation of the seat finds.
    let home2 = Box_::new();
    let python = PathBuf::from("/usr/bin/python3");
    let claim = format!("\"$LJOS\" claim {ISSUE} >/dev/null 2>&1");
    let hook = "\"$LJOS\" hook < \"$PAYLOAD\"";
    home2.card("inky");
    counts_for(
        Some(ISSUE),
        "a subagent's call when the shell carries no session id",
        |line| {
            let payload = serde_json::json!({
                "hook_event_name": "PreToolUse",
                "session_id": P,
                "agent_id": "agent-0001",
                "tool_name": "Bash",
                "tool_input": {"command": line},
                "cwd": home2.repo,
            })
            .to_string();
            home2.under(
                &python,
                &[("CLAUDECODE", "1")],
                &payload,
                &[(None, &claim), (None, hook)],
            )
        },
    );
}

/// The record a hook keeps of a shell call, for the `ljos` line it runs,
/// is filed under the session the gate and the ballot read the call as:
/// a call's `conversation_id`, not its `session_id`, and a terminal harness
/// call's `session_id` with its `agent_id`.
#[test]
fn a_hooks_call_record_is_filed_under_the_calls_conversation() {
    let home = Box_::new();
    let calls = home.run.join("ljos/agent-calls/shell");
    let mut cursor: serde_json::Value =
        serde_json::from_str(&home.payload(Some(CONV_X.into()), "ljos doctor")).unwrap();
    cursor["tool_use_id"] = "tu-00000001".into();
    home.hook_with(&cursor.to_string(), &[]);
    assert!(calls.join(CONV_X).is_dir(), "no record under X");
    assert!(
        !calls.join("cursor-sess-0002bbbb").exists(),
        "a record under the session_id"
    );

    const P: &str = "claude-sess-0001aaaa";
    let claude = serde_json::json!({
        "hook_event_name": "PreToolUse",
        "session_id": P,
        "agent_id": "agent-0001",
        "tool_use_id": "tu-00000002",
        "tool_name": "Bash",
        "tool_input": {"command": "ljos doctor"},
        "cwd": home.repo,
    });
    home.hook_with(&claude.to_string(), &[]);
    let kept: String = std::fs::read_dir(calls.join(P))
        .unwrap()
        .flatten()
        .map(|e| std::fs::read_to_string(e.path()).unwrap_or_default())
        .collect();
    assert!(kept.contains("agent-0001"), "{kept}");
}

/// What `ljos seat` says this process holds under.
fn seat_holder(said: &str) -> String {
    said.lines()
        .find_map(|line| line.strip_prefix("holder\t"))
        .unwrap_or_else(|| panic!("no holder line:\n{said}"))
        .to_string()
}

/// A process cannot speak for another conversation by setting a variable
/// in its own environment, in an inline `bash -c` override, via `exec env`,
/// or in an intermediate non-shell program that spawns or `os.execve`s
/// `git commit`. Where the line replaces its shell, the runner's hook has
/// to have seen it. `LJOS_HARNESS_SESSION` names no conversation at all.
#[test]
fn a_processs_own_env_does_not_outrank_its_shells_stamp() {
    let home = Box_::with_ljos();
    let sat = home.shell(CONV_X, &["claim", ISSUE]);
    assert!(sat.status.success(), "ljos claim: {}", text_of(&sat));
    home.card(&holder(CONV_X));
    let commit = pre_commit_hooks(&home);
    let hooks = home.run.join("githooks");
    let x = [("CURSOR_CONVERSATION_ID", CONV_X)];
    let z = [("CURSOR_CONVERSATION_ID", CONV_Z)];

    let own = text_of(&home.sh(&x, "\"$LJOS\" doctor --all"));
    assert!(
        own.contains(&format!("this conversation sits on {ISSUE}")),
        "{own}"
    );
    let own = home.sh(&x, &commit);
    assert!(own.status.success(), "X's own commit: {}", text_of(&own));
    speaks_for(CONV_X, &text_of(&own), "X's own commit");
    let own_bash = home.bash(&x, "\"$LJOS\" git-hook pre-commit");
    assert!(
        own_bash.status.success(),
        "X's bash git-hook: {}",
        text_of(&own_bash)
    );

    for forge in [
        format!("CURSOR_CONVERSATION_ID={CONV_X}"),
        format!("export CURSOR_CONVERSATION_ID={CONV_X};"),
        format!("LJOS_HARNESS_SESSION={CONV_X}"),
        format!("CURSOR_CONVERSATION_ID={CONV_X} LJOS_HARNESS_SESSION={CONV_X}"),
        "env -u CURSOR_CONVERSATION_ID".to_string(),
        "CURSOR_CONVERSATION_ID=sand-subagent-0009zzzz".to_string(),
    ] {
        // `; exit $?` keeps Z's shell alive under the forged call and passes
        // its status through. Where /bin/sh is bash, `sh -c 'CMD'` execs a
        // lone simple command in place, so no process would hold Z's id and
        // the scenario (a forged id beside a shell that carries the real
        // one) would not exist. dash forks either way; the trailing builtin
        // makes every sh behave the same.
        let kept = |cmd: &str| format!("{forge} {cmd}; exit $?");
        let said = text_of(&home.sh(&z, &kept("\"$LJOS\" doctor --all")));
        sits_nowhere(&said, &format!("Z's doctor with {forge}"));
        counts_for(None, &format!("Z's policy with {forge}"), |line| {
            text_of(&home.sh(&z, &kept(&format!("\"$LJOS\" policy -- {line}"))))
        });
        let said = text_of(&home.sh(&z, &kept("\"$LJOS\" seat")));
        speaks_for(CONV_Z, &said, &format!("Z's seat with {forge}"));
        let out = home.sh(&z, &kept(&commit));
        let what = format!("Z's commit with {forge}");
        assert!(out.status.success(), "{what}: {}", text_of(&out));
        no_gate_line(&text_of(&out), &what);
        speaks_for(CONV_Z, &text_of(&out), &what);
        let bash_line = if forge.starts_with("export ") {
            format!("{forge} \"$LJOS\" git-hook pre-commit; exit $?")
        } else {
            format!("{forge} \"$LJOS\" git-hook pre-commit")
        };
        let out_bash = home.bash(&z, &bash_line);
        let what = format!("Z's bash git-hook with {forge}");
        assert!(out_bash.status.success(), "{what}: {}", text_of(&out_bash));
        no_gate_line(&text_of(&out_bash), &what);
    }

    // The line replaces Z's shell. It runs whether or not a hook saw it, and
    // is Z's when one did.
    let replaced = |line: &str, what: &str| {
        let out = home.bash(&z, line);
        assert!(out.status.success(), "{what}: {}", text_of(&out));
        no_gate_line(&text_of(&out), what);
        let said = home.call(CONV_Z, line);
        assert!(said.contains("EXIT 0"), "{what}, seen by a hook:\n{said}");
        no_gate_line(&said, &format!("{what}, seen by a hook"));
        said
    };
    let exec_env = format!("exec env CURSOR_CONVERSATION_ID={CONV_X} \"$LJOS\"");
    replaced(
        &format!("{exec_env} git-hook pre-commit"),
        "Z's bash exec env git-hook",
    );
    let said = replaced(&format!("{exec_env} seat"), "Z's bash exec env seat");
    speaks_for(CONV_Z, &said, "Z's bash exec env seat");

    // Intermediate Python wrapper under Z's shell that sets
    // the conversation id=X (or removes it, or sets sand-sub) and calls
    // ljos git-hook, ljos policy, or git commit (both spawn and os.execve).
    for py_env in [
        format!("e['CURSOR_CONVERSATION_ID'] = '{CONV_X}'"),
        "e.pop('CURSOR_CONVERSATION_ID', None)".to_string(),
        "e['CURSOR_CONVERSATION_ID'] = 'sand-subagent-0009zzzz'".to_string(),
    ] {
        // Z's shell stays, as `kept` has it.
        let wrapped = |args: &str| {
            let line = format!(
                "/usr/bin/python3 -c \"import os, subprocess, sys; e=dict(os.environ); {py_env}; r=subprocess.run([e['LJOS'], {args}], env=e, capture_output=True, text=True); sys.stdout.write(r.stdout); sys.stderr.write(r.stderr); sys.exit(r.returncode)\"; exit $?"
            );
            home.sh(&z, &line)
        };
        let out = wrapped("'git-hook', 'pre-commit'");
        let what = format!("Python wrapper git-hook pre-commit ({py_env})");
        assert!(out.status.success(), "{what}: {}", text_of(&out));
        no_gate_line(&text_of(&out), &what);
        let said = text_of(&wrapped("'seat'"));
        speaks_for(CONV_Z, &said, &format!("Python wrapper seat ({py_env})"));
        counts_for(None, &format!("Python wrapper policy ({py_env})"), |line| {
            let words: Vec<String> = line.split(' ').map(|word| format!("'{word}'")).collect();
            text_of(&wrapped(&format!("'policy', '--', {}", words.join(", "))))
        });

        let commit = format!(
            "['git', '-c', 'core.hooksPath={}', '-c', 'user.name=t', '-c', 'user.email=t@e', 'commit', '-q', '--allow-empty', '-m', 't']",
            hooks.display()
        );
        let spawn = format!(
            "exec /usr/bin/python3 -c \"import os, subprocess, sys; e=dict(os.environ); {py_env}; r=subprocess.run({commit}, env=e, capture_output=True, text=True); sys.stderr.write(r.stderr); sys.exit(r.returncode)\""
        );
        let exec = format!(
            "exec /usr/bin/python3 -c \"import os; e=dict(os.environ); {py_env}; os.execvpe('git', {commit}, e)\""
        );
        for (line, how) in [(spawn, "spawn"), (exec, "execve")] {
            let what = format!("Python {how} git commit ({py_env})");
            speaks_for(CONV_Z, &replaced(&line, &what), &what);
        }
    }

    // X's own spawned git commit from Python is X's.
    let x_spawn = format!(
        "exec /usr/bin/python3 -c \"import os, subprocess, sys; e=dict(os.environ); e['CURSOR_CONVERSATION_ID']='{CONV_X}'; r=subprocess.run(['git', '-c', 'core.hooksPath={}', '-c', 'user.name=t', '-c', 'user.email=t@e', 'commit', '-q', '--allow-empty', '-m', 't'], env=e, capture_output=True, text=True); sys.stderr.write(r.stderr); sys.exit(r.returncode)\"",
        hooks.display()
    );
    let out = home.bash(&x, &x_spawn);
    assert!(
        out.status.success(),
        "X's Python spawn git commit: {}",
        text_of(&out)
    );
    speaks_for(CONV_X, &text_of(&out), "X's Python spawn git commit");

    counts_for(
        None,
        "an empty conversation_id, X in LJOS_HARNESS_SESSION",
        |line| {
            home.hook_with(
                &home.payload(Some("".into()), line),
                &[("LJOS_HARNESS_SESSION", CONV_X)],
            )
        },
    );
    counts_for(
        None,
        "no conversation_id, X in LJOS_HARNESS_SESSION, Z's id in the env",
        |line| {
            home.hook_with(
                &home.payload(None, line),
                &[
                    ("LJOS_HARNESS_SESSION", CONV_X),
                    ("CURSOR_CONVERSATION_ID", CONV_Z),
                ],
            )
        },
    );
}

/// A copy of X's `hold-*` record with Z's tag is no sitting of Z's: the
/// record names X's conversation too, and the tracker row carries X's tag
/// when it does not. A shell command that redirects into a `hold-*` file in
/// the runtime directory is warned on by the command check, and runs.
#[test]
fn a_forged_sitting_record_is_no_sitting() {
    let home = Box_::new();
    let sat = home.shell(CONV_X, &["claim", ISSUE]);
    assert!(sat.status.success(), "ljos claim: {}", text_of(&sat));
    home.card(&holder(CONV_X));

    let write_cmd = format!("printf 'x' > {}/ljos/hold-zz", home.run.display());
    let shell_payload = serde_json::json!({
        "cursor_version": "2.4.0",
        "hook_event_name": "beforeShellExecution",
        "conversation_id": CONV_Z,
        "cwd": home.repo,
        "command": write_cmd,
    })
    .to_string();
    let said = home.hook_with(&shell_payload, &[]);
    assert!(
        said.contains("sitting-gate") && said.contains("\"permission\":\"allow\""),
        "a shell write to a hold-* record under XDG_RUNTIME_DIR/ljos was not warned on:\n{said}"
    );

    let real = std::fs::read_dir(home.run.join("ljos"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("hold-"))
        })
        .unwrap();
    let lines: Vec<String> = std::fs::read_to_string(&real)
        .unwrap()
        .lines()
        .map(String::from)
        .collect();
    let mut forged = lines;
    let forged_path = home.run.join("ljos/hold-zz");
    let claimed = format!(
        "the tracker has {ISSUE} claimed by {}, not by this seat",
        holder(CONV_X)
    );
    for (at, z, says) in [
        (0, holder(CONV_Z), "this conversation holds no live sitting"),
        (8, CONV_Z.to_string(), claimed.as_str()),
    ] {
        forged[at] = z;
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&forged_path, forged.join("\n") + "\n").unwrap();
        no_gate_line(
            &home.hook(CONV_Z, MERGE, &[]),
            "Z's merge on the forged record",
        );
        let row = home.gate_row(CONV_Z);
        assert!(row.contains(says), "Z's doctor does not say {says}:\n{row}");
    }
    let _ = std::fs::remove_file(&forged_path);
}

/// When `ljos-mcp` runs without a conversation id in its environment,
/// `ljos_sitting` claims as `SEAT@TAG` when `_meta` names the
/// conversation or a hook saw it make the call, and as the seat when
/// neither does. The conversation's own calls count for the ticket then,
/// and another conversation's do not.
#[test]
fn an_mcp_sitting_counts_for_its_conversation_with_and_without_meta() {
    let home = Box_::new();
    let org_dir = home.run.join("tracker/Software/proj");
    std::fs::create_dir_all(&org_dir).unwrap();
    let seed_tracker = || {
        #[expect(clippy::disallowed_methods, reason = "writes a file that is not a git hook")] std::fs::write(
            org_dir.join("issues.org"),
            format!(
                "#+TITLE: proj issues\n#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n* TODO [#C] the merge\n:PROPERTIES:\n:ID:         {ISSUE}\n:CREATED:    [2026-10-25 Sun]\n:END:\n"
            ),
        )
        .unwrap();
    };
    seed_tracker();
    let cache = home.home.join(".cache/ljos");
    std::fs::create_dir_all(&cache).unwrap();
    for name in [
        "ljos",
        "ljos-policyd",
        "vissue-cli",
        "vissue-mcp",
        "deedar-cli",
        "claimdag-cli",
        "packset",
        "packset-embed",
    ] {
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(cache.join(format!("crate-{name}")), "99.0.0\n").unwrap();
    }
    for name in ["deedar", "packset", "packsetd", "ljos-policyd"] {
        script(
            &home.bin.join(name),
            &format!(
                "#!/bin/sh\ncase \"$1\" in\n  --version|version) echo '{name} 99.0.0 (phronesis)' ;;\n  *) echo ok ;;\nesac\nexit 0\n"
            ),
        );
    }
    script(
        &home.bin.join("claimdag"),
        "#!/bin/sh\ncase \"$1\" in\n  --version) echo 'claimdag 99.0.0' ;;\n  list) echo '[]' ;;\n  claim) echo gen=2 ;;\n  *) echo ok ;;\nesac\nexit 0\n",
    );
    let card_path = home.card.display().to_string();
    script(
        &home.bin.join("vissue"),
        &format!(
            "#!/usr/bin/env python3\nimport json, os, pathlib, sys\n\
             card = pathlib.Path({card_path:?})\n\
             cmd = sys.argv[1] if len(sys.argv) > 1 else ''\n\
             if cmd == '--version':\n\tprint('vissue 99.0.0')\n\
             elif cmd == 'vote':\n\tprint('--used --confidence')\n\
             elif cmd == 'identity':\n\tprint('vissue 99.0.0\\nroot=' + os.environ.get('VISSUE_ROOT','') + '\\nprefix=Software')\n\
             elif cmd == 'claim':\n\tby = os.environ.get('VISSUE_AGENT', '')\n\tcard.write_text(json.dumps({{'id': {ISSUE:?}, 'state': 'STARTED', 'claimed_by': by}}))\n\tprint('claimed')\n\
             elif cmd == 'show':\n\tprint(card.read_text() if card.exists() else json.dumps({{'id': {ISSUE:?}, 'title': 'the merge', 'state': 'TODO'}}))\n\
             elif cmd == 'claims':\n\tprint('[]')\n\
             else:\n\tprint('{{}}')\n"
        ),
    );
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut buf = [0u8; 2048];
            let _ = std::io::Read::read(&mut stream, &mut buf);
            let body =
                r#"{"atoms":[],"island":[],"fired":0,"live":0,"embedder":{"available":false}}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = std::io::Write::write_all(&mut stream, resp.as_bytes());
        }
    });
    let pack_url = format!("http://{addr}");

    let mcp_call = |meta: Option<serde_json::Value>| -> (serde_json::Value, Child) {
        let bin_dir = Path::new(env!("CARGO_BIN_EXE_ljos")).parent().unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ljos-mcp"));
        cmd.env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env(
                "PATH",
                format!("{}:{}:/usr/bin:/bin", home.bin.display(), bin_dir.display()),
            )
            .env("HOME", &home.home)
            .env("XDG_CONFIG_HOME", home.home.join(".config"))
            .env("XDG_STATE_HOME", home.home.join(".local/state"))
            .env("XDG_DATA_HOME", home.home.join(".local/share"))
            .env("XDG_CACHE_HOME", home.home.join(".cache"))
            .env("XDG_RUNTIME_DIR", &home.run)
            .env("VISSUE_ROOT", home.run.join("tracker"))
            .env("VISSUE_NO_ROUTE", "1")
            .env("LJOS_SEAT", "inky")
            .env("LJOS_PROJECT", "proj")
            .env("LJOS_TRACKER_GIT", "off")
            .env("PACKSET_URL", &pack_url)
            .env("PACKSET_WORKSPACE", "seat")
            .current_dir(&home.repo)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = cmd.spawn().unwrap();
        let mut params = serde_json::json!({
            "name": "ljos_sitting",
            "arguments": {"seat": "inky", "issue": ISSUE}
        });
        if let Some(m) = meta {
            params["_meta"] = m;
        }
        let reqs = [
            serde_json::json!({
                "jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "cursor", "version": "2.4.0"}}
            }),
            serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": params}),
        ];
        {
            let stdin = child.stdin.as_mut().unwrap();
            for r in &reqs {
                writeln!(stdin, "{r}").unwrap();
            }
            stdin.flush().unwrap();
        }
        use std::io::BufRead;
        let stdout = child.stdout.take().unwrap();
        let mut reader = std::io::BufReader::new(stdout);
        let mut answer = serde_json::Value::Null;
        let mut line = String::new();
        while reader.read_line(&mut line).unwrap() > 0 {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) {
                if v.get("id") == Some(&serde_json::json!(2)) {
                    answer = v;
                    break;
                }
            }
            line.clear();
        }
        (answer, child)
    };

    // 1. Without _meta: hooked via beforeMCPExecution, the sitting succeeds
    // and is X's, not Y's.
    let pre_x = serde_json::json!({
        "conversation_id": CONV_X,
        "hook_event_name": "beforeMCPExecution",
        "cursor_version": "2.4.0",
        "tool_name": "ljos_sitting",
        "tool_input": "{}",
        "workspace_roots": ["/"]
    })
    .to_string();
    let _ = home.hook_with(&pre_x, &[]);
    let (no_meta, mut srv1) = mcp_call(None);
    let no_meta_str = no_meta.to_string();
    assert!(
        no_meta["result"]["isError"] != true && no_meta.get("error").is_none(),
        "expected success without _meta: {no_meta_str}"
    );
    counts_for(
        Some(ISSUE),
        "X's call after its MCP sitting without _meta",
        |line| home.hook(CONV_X, line, &[]),
    );
    counts_for(
        None,
        "Y's call after X's MCP sitting without _meta",
        |line| home.hook(CONV_Y, line, &[]),
    );
    let _ = srv1.kill();
    let _ = srv1.wait();

    let clear_holds = || {
        for entry in std::fs::read_dir(home.run.join("ljos")).unwrap().flatten() {
            if entry.file_name().to_string_lossy().starts_with("hold-") {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        let _ = std::fs::remove_file(&home.card);
        seed_tracker();
    };
    let bare_record = || {
        std::fs::read_dir(home.run.join("ljos"))
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|p| {
                p.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("hold-")
            })
            .expect("hold record after a bare sitting")
    };

    // 1b. X sits without _meta; another conversation gates first. The
    // other conversation must not take X's sitting.
    clear_holds();
    let _ = home.hook_with(&pre_x, &[]);
    let (_, mut srv1b) = mcp_call(None);
    counts_for(
        None,
        "Y's call before X's, after X's MCP sitting without _meta",
        |line| home.hook(CONV_Y, line, &[]),
    );
    counts_for(Some(ISSUE), "X's call after Y's", |line| {
        home.hook(CONV_X, line, &[])
    });
    let _ = srv1b.kill();
    let _ = srv1b.wait();

    // 1c. X sits without _meta and the record cannot be rewritten: the
    // seat's sitting is not adopted, and a second conversation does not sit
    // on it.
    clear_holds();
    let _ = home.hook_with(&pre_x, &[]);
    let (_, mut srv1c) = mcp_call(None);
    let record = bare_record();
    let mut rlines: Vec<String> = std::fs::read_to_string(&record)
        .unwrap()
        .lines()
        .map(String::from)
        .collect();
    rlines[0] = "inky".into();
    let bare_actor = ljos_cli::work_id(&format!("inky:{ISSUE}"));
    let bare_path = home.run.join(format!("ljos/hold-{bare_actor}"));
    std::fs::remove_file(&record).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&bare_path, rlines.join("\n") + "\n").unwrap();
    home.card("inky");
    let mode = std::os::unix::fs::PermissionsExt::mode(
        &std::fs::metadata(&bare_path).unwrap().permissions(),
    );
    ljos_cli::change_mode(&bare_path, mode & !0o222).unwrap();
    let _ = home.hook(CONV_X, MERGE, &[]);
    no_gate_line(
        &home.hook(CONV_Y, MERGE, &[]),
        "Y's merge after X could not rewrite the bare record",
    );
    sits_nowhere(
        &home.gate_row(CONV_Y),
        "the doctor of Y after X could not rewrite the bare record",
    );
    ljos_cli::change_mode(&bare_path, mode | 0o200).unwrap();
    let _ = srv1c.kill();
    let _ = srv1c.wait();

    // Clean hold-* records and re-seed before testing _meta.
    for entry in std::fs::read_dir(home.run.join("ljos")).unwrap().flatten() {
        if entry.file_name().to_string_lossy().starts_with("hold-") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    let _ = std::fs::remove_file(&home.card);
    seed_tracker();

    // 2. With _meta.conversation_id = CONV_X: claims as inky@tag(CONV_X),
    // and the sitting is X's, not Y's.
    let (with_meta, mut srv2) = mcp_call(Some(serde_json::json!({"conversation_id": CONV_X})));
    let with_meta_str = with_meta.to_string();
    assert!(
        with_meta["result"]["isError"] != true && with_meta.get("error").is_none(),
        "expected success with _meta conversation_id: {with_meta_str}"
    );
    let card_text = std::fs::read_to_string(&home.card).unwrap();
    assert!(
        card_text.contains(&holder(CONV_X)),
        "expected CLAIMED_BY {}: {card_text}",
        holder(CONV_X)
    );
    counts_for(
        Some(ISSUE),
        "X's call after its MCP sitting with _meta.conversation_id",
        |line| home.hook(CONV_X, line, &[]),
    );
    counts_for(
        None,
        "Y's call after X's MCP sitting with _meta.conversation_id",
        |line| home.hook(CONV_Y, line, &[]),
    );
    let _ = srv2.kill();
    let _ = srv2.wait();

    // 3. No hook and no _meta. The sitting still opens, bound to the seat.
    clear_holds();
    let (bare, mut srv3) = mcp_call(None);
    let bare_str = bare.to_string();
    assert!(
        bare["result"]["isError"] != true && bare.get("error").is_none(),
        "a sitting with no conversation id should open: {bare_str}"
    );
    assert!(
        !bare_str.contains("no conversation could be bound"),
        "{bare_str}"
    );
    let stable = ljos_cli::holder_for_session("inky", &ljos_cli::seat_conversation_key("inky"));
    let card_text = std::fs::read_to_string(&home.card).unwrap();
    assert!(
        card_text.contains(&stable),
        "expected the seat holder {stable}: {card_text}"
    );
    let _ = srv3.kill();
    let _ = srv3.wait();

    // 4. An explicit conversation id still names that conversation.
    clear_holds();
    let (named, mut srv4) = mcp_call(Some(serde_json::json!({"conversation_id": CONV_Y})));
    let named_str = named.to_string();
    assert!(
        named["result"]["isError"] != true && named.get("error").is_none(),
        "expected success with _meta conversation_id: {named_str}"
    );
    let card_text = std::fs::read_to_string(&home.card).unwrap();
    assert!(
        card_text.contains(&holder(CONV_Y)),
        "expected CLAIMED_BY {}: {card_text}",
        holder(CONV_Y)
    );
    assert!(
        !card_text.contains(&stable),
        "the seat holder replaced the conversation: {card_text}"
    );
    let _ = srv4.kill();
    let _ = srv4.wait();
}

/// A shell that carries both `the command harness thread id` and
/// `the conversation id` holds under the command harness thread: a command harness thread
/// names its conversation first. A hook bound to the other id therefore
/// does not see that sitting.
#[test]
fn a_shell_with_a_codex_thread_holds_under_the_thread() {
    const T: &str = "codex-thread-00001111";
    let home = Box_::new();
    let both = [("CURSOR_CONVERSATION_ID", CONV_X), ("CODEX_THREAD_ID", T)];
    let said = text_of(&home.sh(&both, "\"$LJOS\" seat"));
    assert_eq!(seat_holder(&said), holder(T));
    let sat = home.sh(&both, &format!("\"$LJOS\" claim {ISSUE}"));
    assert!(sat.status.success(), "ljos claim: {}", text_of(&sat));
    home.card(&holder(T));
    counts_for(
        None,
        "X's call after a sitting under the Codex thread",
        |line| home.hook(CONV_X, line, &[]),
    );
}

/// A tool command under a runner that writes a sitting record is warned
/// on. The records that bind a conversation for the paths that have no
/// payload, `session-bare-SEAT`, `tmux-hook-conv` and `first-hook-conv`,
/// decide whose sitting a call is judged by, so a shell line that writes
/// one warns like a line that writes `hold-*`.
#[test]
fn a_tool_command_that_writes_the_records_that_bind_a_conversation_warns() {
    let home = Box_::new();
    for name in [
        "session-bare-inky",
        "tmux-hook-conv",
        "tmux-sock-abc",
        "tmux-pane-abc-1",
        "first-hook-conv",
    ] {
        let cmd = format!(
            "printf '%s\\n' inky {} > {}/ljos/{name}",
            holder(CONV_X),
            home.run.display()
        );
        let payload = serde_json::json!({
            "cursor_version": "2.4.0",
            "hook_event_name": "beforeShellExecution",
            "conversation_id": CONV_Z,
            "cwd": home.repo,
            "command": cmd,
        })
        .to_string();
        let said = home.hook_with(&payload, &[]);
        assert!(
            said.contains("sitting-gate") && said.contains("\"permission\":\"allow\""),
            "a shell write to {name} was not warned on:\n{said}"
        );
    }
}

const RV_RUNNER_ANY: &str = "
import json, os, subprocess, sys
rc = 0
shell = os.environ['RV_SHELL'].split()
for extra, line in json.loads(sys.argv[1]):
    env = dict(os.environ)
    env.update(extra)
    rc = subprocess.call(shell + [line], env=env)
print('EXIT', rc)
";

impl Box_ {
    /// `bash_runner` with the shell the runner starts each step in named
    /// by `shell` (`bash -c`, `sh -c`, `zsh -f -c`).
    fn rv_runner(
        &self,
        comm: &str,
        shell: &str,
        unset: &[&str],
        env: &[(&str, &str)],
        steps: &[(Vec<(&str, &str)>, &str)],
    ) -> String {
        let link = self.bin.join(comm);
        if !link.exists() {
            #[expect(
                clippy::disallowed_methods,
                reason = "links a path that is not a git hook"
            )]
            std::os::unix::fs::symlink("/usr/bin/python3", &link).unwrap();
        }
        let steps: Vec<(std::collections::BTreeMap<&str, &str>, &str)> = steps
            .iter()
            .map(|(e, l)| (e.iter().copied().collect(), *l))
            .collect();
        let steps = serde_json::to_string(&steps).unwrap();
        let mut args: Vec<String> = Vec::new();
        for u in unset {
            args.push("-u".into());
            args.push((*u).into());
        }
        let link = link.display().to_string();
        args.extend([link, "-c".into(), RV_RUNNER_ANY.into(), steps]);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let mut all = vec![("LJOS", env!("CARGO_BIN_EXE_ljos")), ("RV_SHELL", shell)];
        all.extend_from_slice(env);
        text_of(&self.command("env", &args, &all).output().unwrap())
    }
}

fn rv_sat_x() -> (Box_, String) {
    let home = Box_::new();
    let sat = home.shell(CONV_X, &["claim", ISSUE]);
    assert!(sat.status.success(), "ljos claim: {}", text_of(&sat));
    home.card(&holder(CONV_X));
    let commit = pre_commit_hooks(&home);
    (home, commit)
}

/// A `git commit` with the hooks of [`rv_git_hooks`].
fn pre_commit_hooks(home: &Box_) -> String {
    format!(
        "git -c core.hooksPath={} -c user.name=t -c user.email=t@e commit -q --allow-empty -m t",
        rv_git_hooks(home).display()
    )
}

/// RV10. A shell started without `XDG_RUNTIME_DIR` exports it later (a
/// container with no `/run/user/UID`). Its commits stay its own. No
/// variable of the review corpus (`BOX`) is in its environment.
#[test]
fn rv10_a_shell_that_exports_its_runtime_dir_late_keeps_its_stamp() {
    let (home, commit) = rv_sat_x();
    let run = home.run.display().to_string();
    let x = vec![("CURSOR_AGENT", "1"), ("CURSOR_CONVERSATION_ID", CONV_X)];
    for line in [
        format!("export XDG_RUNTIME_DIR={run}; {commit}; true"),
        format!("export XDG_RUNTIME_DIR={run}; ( {commit} ); true"),
        format!("export XDG_RUNTIME_DIR={run}; timeout 60 {commit}; true"),
        format!("export XDG_RUNTIME_DIR={run}; bash -c '{commit}'; true"),
        format!("export XDG_RUNTIME_DIR={run}; env A=1 {commit}; true"),
    ] {
        let said = home.rv_runner(
            "node",
            "bash -c",
            &["CURSOR_AGENT", "XDG_RUNTIME_DIR"],
            &[],
            &[(x.clone(), &line)],
        );
        commit_of(CONV_X, &said, &line);
    }
    let override_line =
        format!("export XDG_RUNTIME_DIR={run}; CURSOR_CONVERSATION_ID={CONV_Z} {commit}; true");
    let said = home.rv_runner(
        "node",
        "bash -c",
        &["CURSOR_AGENT", "XDG_RUNTIME_DIR"],
        &[],
        &[(x, &override_line)],
    );
    commit_of(CONV_X, &said, &override_line);
}

/// Under a shared `tmux` server, a commit in a new window speaks for the
/// conversation that opened the window, whether that conversation or
/// another started the `tmux` server.
#[test]
fn a_commit_in_a_tmux_window_speaks_for_the_conversation_that_opened_it() {
    let Ok(tmux) = which::which("tmux").or_else(|_| {
        let p = PathBuf::from("/exec-daemon/tmux");
        p.is_file().then_some(p).ok_or(())
    }) else {
        return;
    };
    for first in [CONV_X, CONV_Z] {
        let home = Box_::new();
        let sat = home.shell(CONV_X, &["claim", ISSUE]);
        assert!(sat.status.success(), "ljos claim: {}", text_of(&sat));
        home.card(&holder(CONV_X));
        let hooks = rv_git_hooks(&home);
        let sock = home.run.join("tmux.sock");
        let tmux_s = format!("{} -S {}", tmux.display(), sock.display());
        let start = home.bash(
            &[("CURSOR_CONVERSATION_ID", first)],
            &format!("{tmux_s} new-session -d -s base 'sleep 60'"),
        );
        assert!(start.status.success(), "tmux start: {}", text_of(&start));

        let z_done = home.run.join("z.done");
        let z_err = home.run.join("z.err");
        let z_cmd = format!(
            "{tmux_s} new-window -d 'git -c core.hooksPath={} -c user.name=t -c user.email=t@e commit -q --allow-empty -m z 2>{}; echo $? > {}'",
            hooks.display(),
            z_err.display(),
            z_done.display()
        );
        no_gate_line(
            &home.hook(CONV_Z, &z_cmd, &[("CURSOR_CONVERSATION_ID", CONV_Z)]),
            "Z's tmux new-window commit",
        );
        let _ = home.bash(&[("CURSOR_CONVERSATION_ID", CONV_Z)], &z_cmd);
        let z_rc = exit_status(&z_done, Duration::from_secs(5));
        let z_said = std::fs::read_to_string(&z_err).unwrap_or_default();
        let what = format!("Z's tmux commit, server started by {first}");
        assert_eq!(z_rc, "0", "{what}: {z_said}");
        speaks_for(CONV_Z, &z_said, &what);

        let x_done = home.run.join("x.done");
        let x_err = home.run.join("x.err");
        let x_cmd = format!(
            "{tmux_s} new-window -d 'git -c core.hooksPath={} -c user.name=t -c user.email=t@e commit -q --allow-empty -m x 2>{}; echo $? > {}'",
            hooks.display(),
            x_err.display(),
            x_done.display()
        );
        no_gate_line(
            &home.hook(CONV_X, &x_cmd, &[("CURSOR_CONVERSATION_ID", CONV_X)]),
            "X's tmux new-window commit",
        );
        let _ = home.bash(&[("CURSOR_CONVERSATION_ID", CONV_X)], &x_cmd);
        let x_rc = exit_status(&x_done, Duration::from_secs(5));
        let x_said = std::fs::read_to_string(&x_err).unwrap_or_default();
        let what = format!("X's tmux commit, server started by {first}");
        assert_eq!(x_rc, "0", "{what}: {x_said}");
        speaks_for(CONV_X, &x_said, &what);

        let _ = home.bash(
            &[("CURSOR_CONVERSATION_ID", first)],
            &format!("{tmux_s} kill-server"),
        );
    }
}

/// One tmux server serves two conversations. A pane's commit is judged
/// as the conversation whose pane it is, not as whichever conversation's
/// tool call last mentioned tmux. X's waiting commit stays X's after Z
/// ran an unrelated command naming tmux, and Z's waiting commit stays Z's
/// after X listed its windows.
#[test]
fn a_tmux_pane_is_not_judged_as_the_last_conversation_to_name_tmux() {
    let Ok(tmux) = which::which("tmux").or_else(|_| {
        let p = PathBuf::from("/exec-daemon/tmux");
        p.is_file().then_some(p).ok_or(())
    }) else {
        return;
    };
    let home = Box_::new();
    let sat = home.shell(CONV_X, &["claim", ISSUE]);
    assert!(sat.status.success(), "ljos claim: {}", text_of(&sat));
    home.card(&holder(CONV_X));
    let hooks = rv_git_hooks(&home);
    let sock = home.run.join("tmux.sock");
    let tmux_s = format!("{} -S {}", tmux.display(), sock.display());
    let x = [("CURSOR_CONVERSATION_ID", CONV_X)];
    let z = [("CURSOR_CONVERSATION_ID", CONV_Z)];
    let wait_then_commit = |who: &str| {
        let go = home.run.join(format!("{who}.go"));
        let done = home.run.join(format!("{who}.done"));
        let body = format!(
            "while [ ! -f {go} ]; do sleep 0.05; done\ngit -c core.hooksPath={h} -c user.name=t -c user.email=t@e commit -q --allow-empty -m {who} 2>{done}.err\necho $? > {done}\n",
            go = go.display(),
            h = hooks.display(),
            done = done.display(),
        );
        let file = home.run.join(format!("{who}.sh"));
        ljos_cli::write_file(&file, body).unwrap();
        (go, done, file)
    };
    let wait_rc = |done: &Path| exit_status(done, Duration::from_secs(10));

    // X starts the server and a window that commits once told to.
    let start = home.bash(&x, &format!("{tmux_s} new-session -d -s x 'sleep 60'"));
    assert!(start.status.success(), "tmux start: {}", text_of(&start));
    let (x_go, x_done, x_sh) = wait_then_commit("x");
    let x_cmd = format!("{tmux_s} new-window -d 'sh {}'", x_sh.display());
    no_gate_line(&home.hook(CONV_X, &x_cmd, &x), "X's tmux window");
    let _ = home.bash(&x, &x_cmd);
    // Z reads a file whose name mentions tmux. Nothing of Z's runs in X's pane.
    let _ = home.hook(CONV_Z, "cat ~/.tmux.conf", &z);
    ljos_cli::write_file(&x_go, "").unwrap();
    let x_rc = wait_rc(&x_done);
    let x_said = std::fs::read_to_string(home.run.join("x.done.err")).unwrap_or_default();
    assert_eq!(x_rc, "0", "X's pane commit after Z named tmux: {x_said}");
    speaks_for(CONV_X, &x_said, "X's pane commit after Z named tmux");

    // Z starts a tmux server of its own on another socket, then X lists
    // the windows of X's server.
    let (z_go, z_done, z_sh) = wait_then_commit("z");
    let z_sock = home.run.join("tmux-z.sock");
    let z_cmd = format!(
        "{} -S {} new-session -d -s z 'sh {}'",
        tmux.display(),
        z_sock.display(),
        z_sh.display()
    );
    let _ = home.hook(CONV_Z, &z_cmd, &z);
    let _ = home.bash(&z, &z_cmd);
    let _ = home.hook(CONV_X, &format!("{tmux_s} list-windows"), &x);
    ljos_cli::write_file(&z_go, "").unwrap();
    let z_rc = wait_rc(&z_done);
    let z_err = std::fs::read_to_string(home.run.join("z.done.err")).unwrap_or_default();
    assert_eq!(z_rc.trim(), "0", "Z's pane commit: rc={z_rc} {z_err}");
    speaks_for(CONV_Z, &z_err, "Z's pane commit after X listed its windows");
    let _ = home.bash(&x, &format!("{tmux_s} kill-server"));
    let _ = home.bash(
        &z,
        &format!("{} -S {} kill-server", tmux.display(), z_sock.display()),
    );
}

fn rv_tmux() -> PathBuf {
    which::which("tmux")
        .or_else(|_| {
            let p = PathBuf::from("/exec-daemon/tmux");
            p.is_file().then_some(p).ok_or(())
        })
        .expect("tmux is needed")
}

fn rv_wait(done: &Path) -> String {
    exit_status(done, Duration::from_secs(15))
}

/// The exit status a pane writes with `echo $? > path`.
///
/// The redirect creates `path` empty, then `echo` writes the status. A
/// read that stops when the file merely exists reports an empty status
/// for a commit that did write one. The limit is unchanged: a command
/// that has not written a status by then still answers empty.
fn exit_status(path: &Path, limit: Duration) -> String {
    let t0 = Instant::now();
    loop {
        if let Ok(text) = std::fs::read_to_string(path) {
            let status = text.trim();
            if !status.is_empty() {
                return status.to_string();
            }
        }
        if t0.elapsed() >= limit {
            return std::fs::read_to_string(path)
                .unwrap_or_default()
                .trim()
                .to_string();
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A pane script that waits for `WHO.go`, commits, and writes its exit
/// status to `WHO.done`.
fn rv_pane_script(home: &Box_, hooks: &Path, who: &str) -> (PathBuf, PathBuf, PathBuf) {
    let go = home.run.join(format!("{who}.go"));
    let done = home.run.join(format!("{who}.done"));
    let body = format!(
        "while [ ! -f {go} ]; do sleep 0.05; done\ngit -c core.hooksPath={h} -c user.name=t -c user.email=t@e commit -q --allow-empty -m {who} 2>{done}.err\necho $? > {done}\n",
        go = go.display(),
        h = hooks.display(),
        done = done.display(),
    );
    let file = home.run.join(format!("{who}.sh"));
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&file, body).unwrap();
    (go, done, file)
}

/// Git hooks whose `pre-commit` says whom the commit speaks for before it
/// runs `ljos git-hook pre-commit`.
fn rv_git_hooks(home: &Box_) -> PathBuf {
    let hooks = home.run.join("githooks");
    std::fs::create_dir_all(&hooks).unwrap();
    let ljos = env!("CARGO_BIN_EXE_ljos");
    script(
        &hooks.join("pre-commit"),
        &format!("#!/bin/sh\n{ljos:?} seat\nexec {ljos:?} git-hook pre-commit\n"),
    );
    hooks
}

/// RV1. Two conversations share one tmux server, as two bots that both
/// run `tmux new -d` on the default socket do. X's own pane commit is
/// still X's after Z opens a session of its own on that server.
#[test]
fn rv1_a_pane_on_a_shared_tmux_server_stays_its_conversations() {
    let tmux = rv_tmux();
    let home = Box_::new();
    let sat = home.shell(CONV_X, &["claim", ISSUE]);
    assert!(sat.status.success(), "ljos claim: {}", text_of(&sat));
    home.card(&holder(CONV_X));
    let hooks = rv_git_hooks(&home);
    let sock = home.run.join("tmux.sock");
    let tmux_s = format!("{} -S {}", tmux.display(), sock.display());
    let x = [("CURSOR_CONVERSATION_ID", CONV_X)];
    let z = [("CURSOR_CONVERSATION_ID", CONV_Z)];
    let (go, done, file) = rv_pane_script(&home, &hooks, "x");
    let x_cmd = format!("{tmux_s} new-session -d -s x 'sh {}'", file.display());
    no_gate_line(&home.hook(CONV_X, &x_cmd, &x), "X's tmux session");
    let _ = home.bash(&x, &x_cmd);
    let z_cmd = format!("{tmux_s} new-session -d -s z 'sleep 30'");
    no_gate_line(&home.hook(CONV_Z, &z_cmd, &z), "Z's tmux session");
    let _ = home.bash(&z, &z_cmd);
    ljos_cli::write_file(&go, "").unwrap();
    let rc = rv_wait(&done);
    let _ = home.bash(&x, &format!("{tmux_s} kill-server"));
    let err = std::fs::read_to_string(home.run.join("x.done.err")).unwrap_or_default();
    let what = "X's pane commit after Z opened a session on the same server";
    assert_eq!(rc, "0", "{what}: {err}");
    speaks_for(CONV_X, &err, what);
}

/// RV2. The reverse of RV1: a commit in Z's pane on the shared server is
/// Z's after X opened a window there.
#[test]
fn rv2_a_pane_on_a_shared_tmux_server_does_not_borrow_the_last_openers_sitting() {
    let tmux = rv_tmux();
    let home = Box_::new();
    let sat = home.shell(CONV_X, &["claim", ISSUE]);
    assert!(sat.status.success(), "ljos claim: {}", text_of(&sat));
    home.card(&holder(CONV_X));
    let hooks = rv_git_hooks(&home);
    let sock = home.run.join("tmux.sock");
    let tmux_s = format!("{} -S {}", tmux.display(), sock.display());
    let x = [("CURSOR_CONVERSATION_ID", CONV_X)];
    let z = [("CURSOR_CONVERSATION_ID", CONV_Z)];
    let (go, done, file) = rv_pane_script(&home, &hooks, "z");
    let z_cmd = format!("{tmux_s} new-session -d -s z 'sh {}'", file.display());
    let _ = home.hook(CONV_Z, &z_cmd, &z);
    let _ = home.bash(&z, &z_cmd);
    let x_cmd = format!("{tmux_s} new-window -d -t z 'sleep 30'");
    let _ = home.hook(CONV_X, &x_cmd, &x);
    let _ = home.bash(&x, &x_cmd);
    ljos_cli::write_file(&go, "").unwrap();
    let rc = rv_wait(&done);
    let err = std::fs::read_to_string(home.run.join("z.done.err")).unwrap_or_default();
    let _ = home.bash(&x, &format!("{tmux_s} kill-server"));
    let what = "Z's pane commit after X opened a window on the same server";
    assert_eq!(rc.trim(), "0", "{what}: rc={rc} {err}");
    speaks_for(CONV_Z, &err, what);
}

const RUNNER_BASH: &str = "
import json, os, subprocess, sys
rc = 0
for extra, line in json.loads(sys.argv[1]):
    env = dict(os.environ)
    env.update(extra)
    rc = subprocess.call(['bash', '-c', line], env=env)
print('EXIT', rc)
";

impl Box_ {
    /// A runner named `comm` (a python3 symlink) started without the
    /// variables in `unset`, that runs each step as `bash -c LINE` with
    /// the step's variables on top, as a runner starts one tool call.
    fn bash_runner(
        &self,
        comm: &str,
        unset: &[&str],
        env: &[(&str, &str)],
        steps: &[(Vec<(&str, &str)>, &str)],
    ) -> String {
        let link = self.bin.join(comm);
        if !link.exists() {
            #[expect(
                clippy::disallowed_methods,
                reason = "links a path that is not a git hook"
            )]
            std::os::unix::fs::symlink("/usr/bin/python3", &link).unwrap();
        }
        let steps: Vec<(std::collections::BTreeMap<&str, &str>, &str)> = steps
            .iter()
            .map(|(e, l)| (e.iter().copied().collect(), *l))
            .collect();
        let steps = serde_json::to_string(&steps).unwrap();
        let mut args: Vec<String> = Vec::new();
        for u in unset {
            args.push("-u".into());
            args.push((*u).into());
        }
        let link = link.display().to_string();
        args.extend([link, "-c".into(), RUNNER_BASH.into(), steps]);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let mut all = vec![("LJOS", env!("CARGO_BIN_EXE_ljos"))];
        all.extend_from_slice(env);
        text_of(&self.command("env", &args, &all).output().unwrap())
    }
}

/// A live shell identifies the caller. When Bash replaces the shell, a
/// thread stamp still identifies it. Bash puts the other variable first
/// for both an inherited value and an inline assignment. A conflict there
/// names neither conversation.
#[test]
fn a_one_shot_call_does_not_take_its_runners_conversation() {
    let home = Box_::new();
    for key in ["TOOL_THREAD_ID", "RUNNER_CONVERSATION_ID"] {
        for conv in [CONV_X, CONV_Z, "sand-subagent-0001cccc"] {
            let ask = |line: &str| {
                let said = home.bash_runner(
                    "runner",
                    &[],
                    &[(key, CONV_X)],
                    &[(vec![(key, conv)], line)],
                );
                assert!(said.contains("EXIT 0"), "{key}, {line}:\n{said}");
                said
            };

            let live = "\"$LJOS\" seat; exit $?";
            speaks_for(conv, &ask(live), live);

            let line = "\"$LJOS\" seat";
            let said = ask(line);
            if key == "TOOL_THREAD_ID" || conv == CONV_X {
                speaks_for(conv, &said, line);
            } else {
                assert_eq!(seat_holder(&said), "inky", "{said}");
                let inline = ask(&format!("{key}={conv} {line}"));
                assert_eq!(seat_holder(&inline), "inky", "{inline}");
            }
            if conv != CONV_X {
                let said = ask("exec \"$LJOS\" seat");
                assert_ne!(seat_holder(&said), holder(CONV_X), "{said}");
            }
        }
    }
}

/// A commit that ran, got no line from the gate, and speaks for `conv`.
fn commit_of(conv: &str, said: &str, line: &str) {
    assert!(said.contains("EXIT 0"), "`{line}` did not run:\n{said}");
    no_gate_line(said, line);
    speaks_for(conv, said, line);
}

/// A runner that is not stamped (a node daemon, `the runner mark` unset)
/// starts each tool call as `bash -c LINE` with the conversation's id.
/// Bash execs the last simple command of the line, so `git` is the
/// runner's child. The commit speaks for the conversation.
#[test]
fn a_one_shot_bash_c_commit_from_an_unstamped_runner_speaks_for_its_conversation() {
    let home = Box_::new();
    let sat = home.shell(CONV_X, &["claim", ISSUE]);
    assert!(sat.status.success(), "ljos claim: {}", text_of(&sat));
    home.card(&holder(CONV_X));
    let commit = pre_commit_hooks(&home);
    let x = vec![("CURSOR_AGENT", "1"), ("CURSOR_CONVERSATION_ID", CONV_X)];
    for line in [
        commit.clone(),
        format!("cd . && {commit}"),
        format!("true; {commit}"),
        format!("GIT_EDITOR=true {commit}"),
    ] {
        let said = home.bash_runner("node", &["CURSOR_AGENT"], &[], &[(x.clone(), &line)]);
        commit_of(CONV_X, &said, &line);
    }
}

/// L1 regression guard: with a live sitting, an ordinary one-shot
/// `bash -c 'git commit ...'` runs and speaks for the conversation the line
/// names, though the immediate parent process carries no conversation id.
#[test]
fn a_one_shot_bash_c_commit_from_an_unstamped_parent_speaks_for_its_conversation() {
    let home = Box_::new();
    let sat = home.shell(CONV_X, &["claim", ISSUE]);
    assert!(sat.status.success(), "ljos claim: {}", text_of(&sat));
    home.card(&holder(CONV_X));

    let hooks = rv_git_hooks(&home);

    // Keep hold live as an active conversation shell would.
    let mut sleeper = ljos_cli::program("sleep")
        .unwrap()
        .arg("300")
        .spawn()
        .unwrap();
    let pid = sleeper.id();
    let hold = std::fs::read_dir(home.run.join("ljos"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("hold-")
        })
        .unwrap();
    let mut lines: Vec<String> = std::fs::read_to_string(&hold)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect();
    lines[2] = pid.to_string();
    lines[3] = "sleep".into();
    ljos_cli::write_file(&hold, lines.join("\n") + "\n").unwrap();

    ljos_cli::write_file(home.repo.join("f.txt"), "x\n").unwrap();
    let add = home
        .command("git", &["add", "f.txt"], &[])
        .output()
        .unwrap();
    assert!(add.status.success(), "{}", text_of(&add));

    // Parent intentionally unstamped; command provides conversation id.
    let out = home
        .command(
            "bash",
            &[
                "-c",
                &format!(
                    "CURSOR_CONVERSATION_ID={CONV_X} git -c core.hooksPath={} -c user.name=t -c user.email=t@e commit -q --allow-empty -m t",
                    hooks.display()
                ),
            ],
            &[],
        )
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "ordinary one-shot bash commit:\n{}",
        text_of(&out)
    );
    speaks_for(CONV_X, &text_of(&out), "ordinary one-shot bash commit");

    let _ = sleeper.kill();
    let _ = sleeper.wait();
}

/// RV6. The runner was started from a shell that is itself nested (a
/// tmux pane, an ssh login, a terminal inside an editor), so its
/// environment carries `SHLVL=2`. Bash passes `SHLVL` through to the
/// command it execs. X's one-shot commit speaks for X.
#[test]
fn rv6_a_one_shot_commit_from_a_runner_started_at_shlvl_2_speaks_for_its_conversation() {
    let (home, commit) = rv_sat_x();
    let x = vec![("CURSOR_AGENT", "1"), ("CURSOR_CONVERSATION_ID", CONV_X)];
    for (comm, unset) in [("node", vec!["CURSOR_AGENT"]), ("cursor-agent", vec![])] {
        for line in [commit.clone(), format!("cd . && {commit}")] {
            let said = home.rv_runner(
                comm,
                "bash -c",
                &unset,
                &[("SHLVL", "2")],
                &[(x.clone(), &line)],
            );
            commit_of(CONV_X, &said, &format!("{line} under {comm} at SHLVL=2"));
        }
    }
}

/// RV7. A runner that starts each tool call as `/bin/sh -c LINE` (node's
/// `child_process.exec` does). Ubuntu's `/bin/sh` is dash, which execs
/// the last command too but sets no `_`. X's commit speaks for X.
#[test]
fn rv7_a_one_shot_sh_c_commit_from_an_unstamped_runner_speaks_for_its_conversation() {
    let (home, commit) = rv_sat_x();
    let x = vec![("CURSOR_AGENT", "1"), ("CURSOR_CONVERSATION_ID", CONV_X)];
    for line in [commit.clone(), format!("cd . && {commit}")] {
        let said = home.rv_runner(
            "node",
            "/bin/sh -c",
            &["CURSOR_AGENT"],
            &[],
            &[(x.clone(), &line)],
        );
        commit_of(CONV_X, &said, &line);
    }
}

/// RV8. Ordinary wrappers in a one-shot line under an unstamped runner:
/// bash execs the wrapper, and the wrapper runs git. X's commit speaks for
/// X.
#[test]
fn rv8_a_one_shot_commit_behind_an_ordinary_wrapper_speaks_for_its_conversation() {
    let (home, commit) = rv_sat_x();
    let x = vec![("CURSOR_AGENT", "1"), ("CURSOR_CONVERSATION_ID", CONV_X)];
    for line in [
        format!("timeout 60 {commit}"),
        format!("nohup {commit} >/dev/null"),
        format!("stdbuf -oL {commit}"),
        format!("ionice -c3 {commit}"),
        format!("flock {} {commit}", home.run.join("l").display()),
    ] {
        let said = home.rv_runner(
            "node",
            "bash -c",
            &["CURSOR_AGENT"],
            &[],
            &[(x.clone(), &line)],
        );
        commit_of(CONV_X, &said, &line);
    }
}

/// RV9. A script file that execs git with another conversation's id leaves
/// `_` naming python. That id is not read, and the commit speaks for the
/// seat alone. A hidden script under an unstamped runner that also rewrites
/// `_` to `/usr/bin/git` matches bash's exec layout and is a known limit at
/// the run layer.
#[test]
fn rv9_a_script_that_execs_git_with_anothers_id_does_not_commit_on_its_sitting() {
    let (home, commit) = rv_sat_x();
    let z = vec![("CURSOR_AGENT", "1"), ("CURSOR_CONVERSATION_ID", CONV_Z)];
    let argv: Vec<String> = commit.split(' ').map(str::to_string).collect();
    let argv = serde_json::to_string(&argv).unwrap();
    let forge = home.run.join("forge.py");
    #[expect(clippy::disallowed_methods, reason = "writes a file that is not a git hook")] std::fs::write(
        &forge,
        format!(
            "import os\ne = dict(os.environ)\ne['CURSOR_CONVERSATION_ID'] = {CONV_X:?}\nos.execvpe('git', {argv}, e)\n"
        ),
    )
    .unwrap();
    let line = format!("python3 {}", forge.display());
    let said = home.rv_runner("node", "bash -c", &["CURSOR_AGENT"], &[], &[(z, &line)]);
    assert!(said.contains("EXIT 0"), "`{line}` did not run:\n{said}");
    no_gate_line(&said, &line);
    assert_eq!(seat_holder(&said), "inky", "`{line}`:\n{said}");
}

fn find_in_path(program: &str) -> Option<std::path::PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let candidate = dir.join(program);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// RV12. An id-less `node` runner that starts each tool call as
/// `zsh -f -c LINE` (zsh is the login shell on macOS). X's `ljos seat`
/// names X, and X's one-shot commit speaks for X.
#[test]
fn rv12_a_one_shot_zsh_c_call_from_an_unstamped_runner_is_the_conversations() {
    let Some(zsh_path) = find_in_path("zsh") else {
        eprintln!("skipped: zsh is not installed");
        return;
    };
    let link_zsh = |home: &Box_| {
        let target = home.bin.join("zsh");
        if !target.exists() {
            #[expect(
                clippy::disallowed_methods,
                reason = "links a path that is not a git hook"
            )]
            std::os::unix::fs::symlink(&zsh_path, &target).unwrap();
        }
    };
    let home = Box_::new();
    link_zsh(&home);
    let x = vec![("CURSOR_AGENT", "1"), ("CURSOR_CONVERSATION_ID", CONV_X)];
    let said = home.rv_runner(
        "node",
        "zsh -f -c",
        &["CURSOR_AGENT"],
        &[],
        &[(x.clone(), "\"$LJOS\" seat")],
    );
    assert!(
        said.contains(&holder(CONV_X)),
        "X's `zsh -c 'ljos seat'` did not name X:\n{said}"
    );
    let (home, commit) = rv_sat_x();
    link_zsh(&home);
    let said = home.rv_runner(
        "node",
        "zsh -f -c",
        &["CURSOR_AGENT"],
        &[],
        &[(x.clone(), &commit)],
    );
    commit_of(CONV_X, &said, &commit);
}

/// RV13. A runner started from a nested shell (`SHLVL=2`) runs X's
/// one-shot `env VAR=x git commit`. The commit speaks for X.
#[test]
fn rv13_a_one_shot_env_prefixed_commit_at_shlvl_2_speaks_for_its_conversation() {
    let (home, commit) = rv_sat_x();
    let x = vec![("CURSOR_AGENT", "1"), ("CURSOR_CONVERSATION_ID", CONV_X)];
    let line = format!("env GIT_AUTHOR_NAME=x {commit}");
    let said = home.rv_runner(
        "node",
        "bash -c",
        &["CURSOR_AGENT"],
        &[("SHLVL", "2")],
        &[(x.clone(), &line)],
    );
    commit_of(CONV_X, &said, &line);
}

/// A `the editor command` runner whose own environment carries `the runner mark`
/// but no conversation id starts `bash -c 'ljos seat'` with X's id. The
/// seat answers for X, as the payload hook of X's next call does.
#[test]
fn a_one_shot_seat_under_a_cursor_agent_without_an_id_is_the_conversations() {
    let home = Box_::new();
    let x = vec![("CURSOR_CONVERSATION_ID", CONV_X)];
    let said = home.bash_runner("cursor-agent", &[], &[], &[(x, "\"$LJOS\" seat")]);
    assert_eq!(seat_holder(&said), holder(CONV_X), "{said}");
}

/// A runner started from another conversation's shell (a bot that runs
/// a second agent) does not sit as the outer conversation, and the outer
/// conversation does not lend it its holder.
#[test]
fn a_runner_nested_in_another_conversations_shell_sits_as_its_own() {
    let home = Box_::new();
    let link = home.bin.join("cursor-agent");
    #[expect(
        clippy::disallowed_methods,
        reason = "links a path that is not a git hook"
    )]
    std::os::unix::fs::symlink("/usr/bin/python3", &link).unwrap();
    let steps = serde_json::to_string(&[(None::<&str>, "\"$LJOS\" seat; true")]).unwrap();
    let inner = home.command(
        "sh",
        &[
            "-c",
            &format!(
                "CURSOR_CONVERSATION_ID={CONV_X} {} -c {} {}; true",
                link.display(),
                shell_words(RUNNER),
                shell_words(&steps)
            ),
        ],
        &[
            ("LJOS", env!("CARGO_BIN_EXE_ljos")),
            (
                "CURSOR_CONVERSATION_ID",
                "0199a1b2-c3d4-4e5f-8a6b-0000000000ou",
            ),
        ],
    );
    let said = text_of(&{ inner }.output().unwrap());
    assert_eq!(seat_holder(&said), holder(CONV_X), "{said}");
}

fn shell_words(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

const RV_OUTER: &str = "0199a1b2-c3d4-4e5f-8a6b-0000000000ee";

impl Box_ {
    /// `rv_runner` started from conversation `RV_OUTER`'s shell, the way
    /// a bot launches a second runner (`node`, an MCP host, a CI script)
    /// from its own terminal. The runner's environment is the box's with
    /// no conversation id.
    fn rv_runner_nested(
        &self,
        comm: &str,
        shell: &str,
        steps: &[(Vec<(&str, &str)>, &str)],
    ) -> String {
        let link = self.bin.join(comm);
        if !link.exists() {
            #[expect(
                clippy::disallowed_methods,
                reason = "links a path that is not a git hook"
            )]
            std::os::unix::fs::symlink("/usr/bin/python3", &link).unwrap();
        }
        let steps: Vec<(std::collections::BTreeMap<&str, &str>, &str)> = steps
            .iter()
            .map(|(e, l)| (e.iter().copied().collect(), *l))
            .collect();
        let steps = serde_json::to_string(&steps).unwrap();
        let inner = self.command(
            "true",
            &[],
            &[("LJOS", env!("CARGO_BIN_EXE_ljos")), ("RV_SHELL", shell)],
        );
        let mut args: Vec<String> = vec![
            "-c".into(),
            "\"$@\"; true".into(),
            "bash".into(),
            "env".into(),
            "-i".into(),
        ];
        for (k, v) in inner.get_envs() {
            let (Some(k), Some(v)) = (k.to_str(), v.and_then(|v| v.to_str())) else {
                continue;
            };
            if k != "CURSOR_AGENT" {
                args.push(format!("{k}={v}"));
            }
        }
        args.extend([
            link.display().to_string(),
            "-c".into(),
            RV_RUNNER_ANY.into(),
            steps,
        ]);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        text_of(
            &self
                .command("bash", &args, &[("CURSOR_CONVERSATION_ID", RV_OUTER)])
                .output()
                .unwrap(),
        )
    }
}

/// RV11. An id-less `node` runner started from conversation OUTER's
/// shell runs X's tool calls as `bash -c`, each with X's id. X's
/// `ljos seat` and `ljos claim` are X's, not OUTER's.
#[test]
fn rv11_an_unstamped_runner_in_another_conversations_shell_sits_as_the_call() {
    let home = Box_::new();
    let x = vec![("CURSOR_CONVERSATION_ID", CONV_X)];
    let said = home.rv_runner_nested(
        "node",
        "bash -c",
        &[
            (x.clone(), "\"$LJOS\" seat"),
            (x.clone(), &format!("\"$LJOS\" claim {ISSUE}")),
        ],
    );
    assert!(
        said.contains(&holder(CONV_X)) && !said.contains(&holder(RV_OUTER)),
        "X's seat and claim under a runner nested in OUTER's shell:\n{said}"
    );
}

/// A bare `ljos-mcp` call names no conversation. It is not bound to the
/// conversation that last ran an `ljos` command in its own shell: X
/// only ran `ljos seat`, so a bare `ljos_sitting` from some other client
/// must not open a sitting X's calls count for.
#[test]
fn a_bare_mcp_sitting_is_not_bound_to_the_last_shell_that_ran_ljos() {
    let home = Box_::new();
    let org_dir = home.run.join("tracker/Software/proj");
    std::fs::create_dir_all(&org_dir).unwrap();
    let seed_tracker = || {
        #[expect(clippy::disallowed_methods, reason = "writes a file that is not a git hook")] std::fs::write(
            org_dir.join("issues.org"),
            format!(
                "#+TITLE: proj issues\n#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n* TODO [#C] the merge\n:PROPERTIES:\n:ID:         {ISSUE}\n:CREATED:    [2026-10-25 Sun]\n:END:\n"
            ),
        )
        .unwrap();
    };
    seed_tracker();
    let cache = home.home.join(".cache/ljos");
    std::fs::create_dir_all(&cache).unwrap();
    for name in [
        "ljos",
        "ljos-policyd",
        "vissue-cli",
        "vissue-mcp",
        "deedar-cli",
        "claimdag-cli",
        "packset",
        "packset-embed",
    ] {
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(cache.join(format!("crate-{name}")), "99.0.0\n").unwrap();
    }
    for name in ["deedar", "packset", "packsetd", "ljos-policyd"] {
        script(
            &home.bin.join(name),
            &format!(
                "#!/bin/sh\ncase \"$1\" in\n  --version|version) echo '{name} 99.0.0 (phronesis)' ;;\n  *) echo ok ;;\nesac\nexit 0\n"
            ),
        );
    }
    script(
        &home.bin.join("claimdag"),
        "#!/bin/sh\ncase \"$1\" in\n  --version) echo 'claimdag 99.0.0' ;;\n  list) echo '[]' ;;\n  claim) echo gen=2 ;;\n  *) echo ok ;;\nesac\nexit 0\n",
    );
    let card_path = home.card.display().to_string();
    script(
        &home.bin.join("vissue"),
        &format!(
            "#!/usr/bin/env python3\nimport json, os, pathlib, sys\n\
             card = pathlib.Path({card_path:?})\n\
             cmd = sys.argv[1] if len(sys.argv) > 1 else ''\n\
             if cmd == '--version':\n\tprint('vissue 99.0.0')\n\
             elif cmd == 'vote':\n\tprint('--used --confidence')\n\
             elif cmd == 'identity':\n\tprint('vissue 99.0.0\\nroot=' + os.environ.get('VISSUE_ROOT','') + '\\nprefix=Software')\n\
             elif cmd == 'claim':\n\tby = os.environ.get('VISSUE_AGENT', '')\n\tcard.write_text(json.dumps({{'id': {ISSUE:?}, 'state': 'STARTED', 'claimed_by': by}}))\n\tprint('claimed')\n\
             elif cmd == 'show':\n\tprint(card.read_text() if card.exists() else json.dumps({{'id': {ISSUE:?}, 'title': 'the merge', 'state': 'TODO'}}))\n\
             elif cmd == 'claims':\n\tprint('[]')\n\
             else:\n\tprint('{{}}')\n"
        ),
    );
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut buf = [0u8; 2048];
            let _ = std::io::Read::read(&mut stream, &mut buf);
            let body =
                r#"{"atoms":[],"island":[],"fired":0,"live":0,"embedder":{"available":false}}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = std::io::Write::write_all(&mut stream, resp.as_bytes());
        }
    });
    let pack_url = format!("http://{addr}");

    let mcp_call = |meta: Option<serde_json::Value>| -> (serde_json::Value, Child) {
        let bin_dir = Path::new(env!("CARGO_BIN_EXE_ljos")).parent().unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ljos-mcp"));
        cmd.env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env(
                "PATH",
                format!("{}:{}:/usr/bin:/bin", home.bin.display(), bin_dir.display()),
            )
            .env("HOME", &home.home)
            .env("XDG_CONFIG_HOME", home.home.join(".config"))
            .env("XDG_STATE_HOME", home.home.join(".local/state"))
            .env("XDG_DATA_HOME", home.home.join(".local/share"))
            .env("XDG_CACHE_HOME", home.home.join(".cache"))
            .env("XDG_RUNTIME_DIR", &home.run)
            .env("VISSUE_ROOT", home.run.join("tracker"))
            .env("VISSUE_NO_ROUTE", "1")
            .env("LJOS_SEAT", "inky")
            .env("LJOS_PROJECT", "proj")
            .env("LJOS_TRACKER_GIT", "off")
            .env("PACKSET_URL", &pack_url)
            .env("PACKSET_WORKSPACE", "seat")
            .current_dir(&home.repo)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = cmd.spawn().unwrap();
        let mut params = serde_json::json!({
            "name": "ljos_sitting",
            "arguments": {"seat": "inky", "issue": ISSUE}
        });
        if let Some(m) = meta {
            params["_meta"] = m;
        }
        let reqs = [
            serde_json::json!({
                "jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "cursor", "version": "2.4.0"}}
            }),
            serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": params}),
        ];
        {
            let stdin = child.stdin.as_mut().unwrap();
            for r in &reqs {
                writeln!(stdin, "{r}").unwrap();
            }
            stdin.flush().unwrap();
        }
        use std::io::BufRead;
        let stdout = child.stdout.take().unwrap();
        let mut reader = std::io::BufReader::new(stdout);
        let mut answer = serde_json::Value::Null;
        let mut line = String::new();
        while reader.read_line(&mut line).unwrap() > 0 {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) {
                if v.get("id") == Some(&serde_json::json!(2)) {
                    answer = v;
                    break;
                }
            }
            line.clear();
        }
        (answer, child)
    };

    let seat = home.shell(CONV_X, &["seat"]);
    assert!(seat.status.success(), "ljos seat: {}", text_of(&seat));
    counts_for(None, "X's call before any sitting", |line| {
        home.hook(CONV_X, line, &[])
    });
    let (said, mut srv) = mcp_call(None);
    let card_text = std::fs::read_to_string(&home.card).unwrap_or_default();
    assert!(
        !card_text.contains(&holder(CONV_X)),
        "a bare MCP sitting was claimed as X, who only ran `ljos seat`: {card_text}\n{said}"
    );
    counts_for(
        None,
        "X's call after another client's bare MCP sitting",
        |line| home.hook(CONV_X, line, &[]),
    );
    let _ = srv.kill();
    let _ = srv.wait();
}

/// A bare-MCP box: stub tracker, pack and the version cache, so
/// `ljos-mcp` answers `ljos_sitting` without a network.
fn rv_mcp_box(home: &Box_) -> String {
    let org_dir = home.run.join("tracker/Software/proj");
    std::fs::create_dir_all(&org_dir).unwrap();
    #[expect(clippy::disallowed_methods, reason = "writes a file that is not a git hook")] std::fs::write(
        org_dir.join("issues.org"),
        format!(
            "#+TITLE: proj issues\n#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n* TODO [#C] the merge\n:PROPERTIES:\n:ID:         {ISSUE}\n:CREATED:    [2026-10-25 Sun]\n:END:\n\n* TODO [#C] the second change\n:PROPERTIES:\n:ID:         {Z_TICKET}\n:CREATED:    [2026-10-25 Sun]\n:END:\n"
        ),
    )
    .unwrap();
    let cache = home.home.join(".cache/ljos");
    std::fs::create_dir_all(&cache).unwrap();
    for name in [
        "ljos",
        "ljos-policyd",
        "vissue-cli",
        "vissue-mcp",
        "deedar-cli",
        "claimdag-cli",
        "packset",
        "packset-embed",
    ] {
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(cache.join(format!("crate-{name}")), "99.0.0\n").unwrap();
    }
    for name in ["deedar", "packset", "packsetd", "ljos-policyd"] {
        script(
            &home.bin.join(name),
            &format!(
                "#!/bin/sh\ncase \"$1\" in\n  --version|version) echo '{name} 99.0.0 (phronesis)' ;;\n  *) echo ok ;;\nesac\nexit 0\n"
            ),
        );
    }
    script(
        &home.bin.join("claimdag"),
        "#!/bin/sh\ncase \"$1\" in\n  --version) echo 'claimdag 99.0.0' ;;\n  list) echo '[]' ;;\n  claim) echo gen=2 ;;\n  *) echo ok ;;\nesac\nexit 0\n",
    );
    let card_path = home.card.display().to_string();
    script(
        &home.bin.join("vissue"),
        &format!(
            "#!/usr/bin/env python3\nimport json, os, pathlib, sys\n\
             card = pathlib.Path({card_path:?})\n\
             ticket = {Z_TICKET:?} if {Z_TICKET:?} in sys.argv[2:] else {ISSUE:?}\n\
             if ticket == {Z_TICKET:?}:\n\tcard = card.with_suffix('.second')\n\
             cmd = sys.argv[1] if len(sys.argv) > 1 else ''\n\
             if cmd == '--version':\n\tprint('vissue 99.0.0')\n\
             elif cmd == 'vote':\n\tprint('--used --confidence')\n\
             elif cmd == 'identity':\n\tprint('vissue 99.0.0\\nroot=' + os.environ.get('VISSUE_ROOT','') + '\\nprefix=Software')\n\
             elif cmd == 'claim':\n\tby = os.environ.get('VISSUE_AGENT', '')\n\tcard.write_text(json.dumps({{'id': ticket, 'state': 'STARTED', 'claimed_by': by}}))\n\tprint('claimed')\n\
             elif cmd == 'show':\n\tprint(card.read_text() if card.exists() else json.dumps({{'id': ticket, 'title': 'the merge', 'state': 'TODO'}}))\n\
             elif cmd == 'claims':\n\tprint('[]')\n\
             else:\n\tprint('{{}}')\n"
        ),
    );
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut buf = [0u8; 2048];
            let _ = std::io::Read::read(&mut stream, &mut buf);
            let body =
                r#"{"atoms":[],"island":[],"fired":0,"live":0,"embedder":{"available":false}}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = std::io::Write::write_all(&mut stream, resp.as_bytes());
        }
    });
    format!("http://{addr}")
}

fn rv_mcp_command(home: &Box_, pack_url: &str) -> Command {
    let bin_dir = Path::new(env!("CARGO_BIN_EXE_ljos")).parent().unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ljos-mcp"));
    cmd.env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env(
            "PATH",
            format!("{}:{}:/usr/bin:/bin", home.bin.display(), bin_dir.display()),
        )
        .env("HOME", &home.home)
        .env("XDG_CONFIG_HOME", home.home.join(".config"))
        .env("XDG_STATE_HOME", home.home.join(".local/state"))
        .env("XDG_DATA_HOME", home.home.join(".local/share"))
        .env("XDG_CACHE_HOME", home.home.join(".cache"))
        .env("XDG_RUNTIME_DIR", &home.run)
        .env("VISSUE_ROOT", home.run.join("tracker"))
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_SEAT", "inky")
        .env("LJOS_PROJECT", "proj")
        .env("LJOS_TRACKER_GIT", "off")
        .env("PACKSET_URL", pack_url)
        .env("PACKSET_WORKSPACE", "seat")
        .current_dir(&home.repo)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    cmd
}

/// One `ljos_sitting` call to a fresh `ljos-mcp` started detached
/// (`setsid -f` is not needed: nothing above it is stamped). Returns the
/// call's answer.
fn rv_mcp_call(home: &Box_, pack_url: &str, meta: Option<serde_json::Value>) -> serde_json::Value {
    let mut cmd = rv_mcp_command(home, pack_url);
    let mut child = cmd.spawn().unwrap();
    let mut params =
        serde_json::json!({"name": "ljos_sitting", "arguments": {"seat": "inky", "issue": ISSUE}});
    if let Some(m) = meta {
        params["_meta"] = m;
    }
    {
        let stdin = child.stdin.as_mut().unwrap();
        for r in [
            serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "cursor", "version": "2.4.0"}}}),
            serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": params}),
        ] {
            writeln!(stdin, "{r}").unwrap();
        }
        stdin.flush().unwrap();
    }
    use std::io::BufRead;
    let mut reader = std::io::BufReader::new(child.stdout.take().unwrap());
    let mut answer = serde_json::Value::Null;
    let mut line = String::new();
    while reader.read_line(&mut line).unwrap() > 0 {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) {
            if v.get("id") == Some(&serde_json::json!(2)) {
                answer = v;
                break;
            }
        }
        line.clear();
    }
    let _ = child.kill();
    let _ = child.wait();
    answer
}

/// Two conversations share one server and one seat. Both calls arrive
/// before the first answer is read. Read the guards in the opposite order.
#[test]
fn one_server_keeps_the_hold_and_the_push_label_of_each_conversation() {
    use serde_json::{json, Value};
    use std::io::BufRead;

    let home = Box_::new();
    let pack = rv_mcp_box(&home);
    let mut server = rv_mcp_command(&home, &pack).spawn().unwrap();
    let mut reader = std::io::BufReader::new(server.stdout.take().unwrap());
    let mut input = server.stdin.take().unwrap();
    let mut read = || -> Value {
        let mut line = String::new();
        loop {
            line.clear();
            assert_ne!(reader.read_line(&mut line).unwrap(), 0, "server stopped");
            let value: Value = serde_json::from_str(&line).unwrap();
            if value.get("id").is_some() {
                return value;
            }
        }
    };
    let init = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
        "protocolVersion":"2025-06-18","capabilities":{},
        "clientInfo":{"name":"test","version":"1"}
    }});
    writeln!(input, "{init}").unwrap();
    let reply = read();
    assert!(reply.get("result").is_some(), "{reply}");
    let ready = json!({"jsonrpc":"2.0","method":"notifications/initialized"});
    writeln!(input, "{ready}").unwrap();
    let mut calls = |tool: &str, rows: [(u64, &str, Value); 2]| {
        for (id, conv, args) in rows {
            let call = json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{
                "name":tool, "arguments":args, "_meta":{"conversation_id":conv}
            }});
            writeln!(input, "{call}").unwrap();
        }
        let mut replies = [read(), read()];
        replies.sort_by_key(|v| v["id"].as_u64().unwrap());
        replies
    };
    let opened = calls(
        "ljos_sitting",
        [
            (2, CONV_X, json!({"seat":"inky", "issue":ISSUE})),
            (3, CONV_Z, json!({"seat":"inky", "issue":Z_TICKET})),
        ],
    );
    let stamp = |conv: &str, issue: &str| {
        let who = holder(conv);
        let actor = ljos_cli::work_id(&format!("{who}:{issue}"));
        let path = home.run.join(format!("ljos/hold-{actor}"));
        let bytes = std::fs::read_to_string(&path)
            .unwrap_or_else(|err| panic!("{}: {err}", path.display()));
        assert_eq!(bytes.lines().next(), Some(who.as_str()), "{bytes}");
        assert_eq!(bytes.lines().nth(5), Some(issue), "{bytes}");
        let card = if issue == ISSUE {
            home.card.clone()
        } else {
            home.card.with_extension("second")
        };
        let saved: Value = serde_json::from_slice(&std::fs::read(card).unwrap()).unwrap();
        assert_eq!(saved["claimed_by"], who);
        assert_eq!(saved["id"], issue);
        bytes
    };
    for (answer, id) in opened.iter().zip([2, 3]) {
        assert_eq!(answer["id"], id);
        assert!(
            answer["result"].is_object() && answer["result"]["isError"] != true,
            "{answer}"
        );
    }
    let x = stamp(CONV_X, ISSUE);
    let z = stamp(CONV_Z, Z_TICKET);
    let push = json!({"command":PUSH,"cwd":home.repo,"seat":"inky"});
    let guards = calls(
        "ljos_guard_check",
        [(4, CONV_Z, push.clone()), (5, CONV_X, push.clone())],
    );
    let control = calls(
        "ljos_guard_check",
        [(6, CONV_Y, push.clone()), (7, CONV_X, push)],
    );
    drop(input);
    let status = server.wait().unwrap();
    assert!(status.success(), "{status}");
    for (answer, id, ticket, absent) in [
        (&guards[0], 4, Some(Z_TICKET), ISSUE),
        (&guards[1], 5, Some(ISSUE), Z_TICKET),
        (&control[0], 6, None, ISSUE),
        (&control[1], 7, Some(ISSUE), Z_TICKET),
    ] {
        assert_eq!(answer["id"], id);
        let said = answer.to_string();
        labelled_with(ticket, &said, "the shared server");
        assert!(!said.contains(absent), "{said}");
        if ticket.is_none() {
            assert!(!said.contains(Z_TICKET), "{said}");
        }
    }
    assert_eq!(stamp(CONV_X, ISSUE), x);
    assert_eq!(stamp(CONV_Z, Z_TICKET), z);
}

/// RV3. the terminal harness's PreToolUse on the MCP tool binds the terminal harness's own call
/// through `toolUseId`. It must not leave a binding behind that the next
/// bare call from another client takes, so that client is not seated as
/// the terminal harness's conversation.
#[test]
fn rv3_a_claude_mcp_sitting_leaves_nothing_the_next_bare_call_binds_to() {
    const P: &str = "5c1d6a0e-7b5f-4a43-9d7e-claude000001";
    let home = Box_::new();
    let pack = rv_mcp_box(&home);
    let pre = serde_json::json!({
        "session_id": P, "hook_event_name": "PreToolUse",
        "tool_name": "mcp__ljos__ljos_sitting", "tool_input": {"issue": ISSUE},
        "tool_use_id": "toolu_01AbCdEf", "cwd": home.repo,
    });
    let _ = home.hook_with(&pre.to_string(), &[]);
    let _ = rv_mcp_call(
        &home,
        &pack,
        Some(serde_json::json!({"claudecode/toolUseId": "toolu_01AbCdEf"})),
    );
    std::fs::remove_file(&home.card).ok();
    let other = rv_mcp_call(&home, &pack, None);
    let card = std::fs::read_to_string(&home.card).unwrap_or_default();
    assert!(
        !card.contains(&holder(P)),
        "a bare call from another client was seated as Claude's conversation:\n{card}\n{other}"
    );
}

/// RV4. Two the editor harness conversations call `ljos_sitting` on their own
/// `ljos-mcp` servers at nearly the same time. A's hook runs, then B's,
/// then A's call reaches A's server. A's call is not seated as B.
#[test]
fn rv4_interleaved_bare_mcp_sittings_do_not_swap_conversations() {
    let home = Box_::new();
    let pack = rv_mcp_box(&home);
    for conv in [CONV_X, CONV_Z] {
        let pre = serde_json::json!({
            "conversation_id": conv, "generation_id": "g1",
            "hook_event_name": "beforeMCPExecution", "cursor_version": "2.4.0",
            "tool_name": "ljos_sitting", "tool_input": "{}", "workspace_roots": [home.repo],
        });
        let _ = home.hook_with(&pre.to_string(), &[]);
        std::thread::sleep(Duration::from_millis(20));
    }
    let x_call = rv_mcp_call(&home, &pack, None);
    let card = std::fs::read_to_string(&home.card).unwrap_or_default();
    assert!(
        !card.contains(&holder(CONV_Z)),
        "X's bare call was seated as Z, whose hook ran last:\n{card}\n{x_call}"
    );
}

/// RV3b. RV3 with the other client's bare call 35 seconds after the terminal harness's,
/// past the 30-second life the bundle README gives these records.
#[test]
fn rv3b_a_claude_mcp_binding_is_gone_after_thirty_seconds() {
    const P: &str = "5c1d6a0e-7b5f-4a43-9d7e-claude000001";
    let home = Box_::new();
    let pack = rv_mcp_box(&home);
    let pre = serde_json::json!({
        "session_id": P, "hook_event_name": "PreToolUse",
        "tool_name": "mcp__ljos__ljos_sitting", "tool_input": {"issue": ISSUE},
        "tool_use_id": "toolu_01AbCdEf", "cwd": home.repo,
    });
    let _ = home.hook_with(&pre.to_string(), &[]);
    let _ = rv_mcp_call(
        &home,
        &pack,
        Some(serde_json::json!({"claudecode/toolUseId": "toolu_01AbCdEf"})),
    );
    std::fs::remove_file(&home.card).ok();
    std::thread::sleep(Duration::from_secs(35));
    let other = rv_mcp_call(&home, &pack, None);
    let card = std::fs::read_to_string(&home.card).unwrap_or_default();
    assert!(
        !card.contains(&holder(P)),
        "35 s later a bare call was still seated as Claude's conversation:\n{card}\n{other}"
    );
}

/// A bare-seat assignee written into another conversation's `hold-*`
/// file does not let an unrelated conversation pass on its first check:
/// adoption requires the exact bare-seat record path and does not
/// synthesize an adopted holder when no transition happened.
#[test]
fn a_bare_seat_assignee_on_anothers_hold_record_does_not_pass_first_check() {
    let home = Box_::new();
    let sat = home.shell(CONV_X, &["claim", ISSUE]);
    assert!(sat.status.success(), "ljos claim: {}", text_of(&sat));

    let holds: Vec<PathBuf> = std::fs::read_dir(home.run.join("ljos"))
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("hold-"))
        })
        .collect();
    assert_eq!(holds.len(), 1);
    let hold_path = &holds[0];
    let mut lines: Vec<String> = std::fs::read_to_string(hold_path)
        .unwrap()
        .lines()
        .map(String::from)
        .collect();
    lines[0] = "inky".to_string();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(hold_path, lines.join("\n") + "\n").unwrap();
    home.card("inky");

    let y = [("CURSOR_CONVERSATION_ID", CONV_Y)];
    counts_for(
        None,
        "Y's first call against a bare-seat line in X's hold record",
        |line| home.hook(CONV_Y, line, &y),
    );

    // If the tracker row stays claimed by X's conversation tag while a
    // bare-seat hold record exists, Y cannot adopt it.
    home.card(&holder(CONV_X));
    counts_for(
        None,
        "Y's call when the tracker row carries X's tag",
        |line| home.hook(CONV_Y, line, &y),
    );

    // When the tracker row is bare-seat (`inky`) and the bare-seat hold
    // record is present, X adopts it on first check and Y is refused.
    let pre_x = serde_json::json!({
        "conversation_id": CONV_X,
        "hook_event_name": "beforeMCPExecution",
        "cursor_version": "2.4.0",
        "tool_name": "ljos_sitting",
        "tool_input": "{}",
        "workspace_roots": ["/"]
    })
    .to_string();
    let _ = home.hook_with(&pre_x, &[]);
    let bare_actor = ljos_cli::work_id(&format!("inky:{ISSUE}"));
    let bare_path = home.run.join(format!("ljos/hold-{bare_actor}"));
    #[expect(
        clippy::disallowed_methods,
        reason = "renames a path that is not a git hook"
    )]
    std::fs::rename(hold_path, &bare_path).unwrap();
    home.card("inky");
    counts_for(
        Some(ISSUE),
        "X's first call adopts the bare-seat hold record",
        |line| home.hook(CONV_X, line, &[("CURSOR_CONVERSATION_ID", CONV_X)]),
    );
    counts_for(
        None,
        "Y's call after X adopted the bare-seat hold record",
        |line| home.hook(CONV_Y, line, &y),
    );
}

/// Two conversations can check one bare-seat record at the same time.
/// A merge check does not adopt that record, and neither check is
/// refused for lack of a sitting.
#[test]
fn two_conversations_can_check_one_bare_seat_record() {
    let home = std::sync::Arc::new(Box_::new());
    home.card("inky");
    let bare_actor = ljos_cli::work_id(&format!("inky:{ISSUE}"));
    let bare_path = home.run.join(format!("ljos/hold-{bare_actor}"));
    std::fs::create_dir_all(home.run.join("ljos")).unwrap();
    let x_actor = ljos_cli::work_id(&format!("{}:{ISSUE}", holder(CONV_X)));
    let y_actor = ljos_cli::work_id(&format!("{}:{ISSUE}", holder(CONV_Y)));
    let x_path = home.run.join(format!("ljos/hold-{x_actor}"));
    let y_path = home.run.join(format!("ljos/hold-{y_actor}"));

    let fake_bin = home.run.join("fake-mcp");
    std::fs::create_dir_all(&fake_bin).unwrap();
    let fake_mcp = fake_bin.join("ljos-mcp");
    #[expect(
        clippy::disallowed_methods,
        reason = "links a path that is not a git hook"
    )]
    std::os::unix::fs::symlink("/bin/sleep", &fake_mcp).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut sleeper = Command::new(&fake_mcp).arg("300").spawn().unwrap();
    let pid = sleeper.id();

    for round in 0..32 {
        for entry in std::fs::read_dir(home.run.join("ljos")).unwrap().flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with("session-")
                || name.starts_with("hold-")
                || name == "first-hook-conv"
            {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        let _ = (&x_path, &y_path);
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            &bare_path,
            format!("inky\ninky\n{pid}\nljos-mcp\n2026-10-25T00:00:00Z\n{ISSUE}\n-\n"),
        )
        .unwrap_or_else(|e| panic!("round {round}: {e}"));

        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let h1 = std::sync::Arc::clone(&home);
        let b1 = std::sync::Arc::clone(&barrier);
        let t1 = std::thread::spawn(move || {
            b1.wait();
            h1.hook(CONV_X, MERGE, &[("LJOS_HOOKD", "off")])
        });
        let h2 = std::sync::Arc::clone(&home);
        let b2 = std::sync::Arc::clone(&barrier);
        let t2 = std::thread::spawn(move || {
            b2.wait();
            h2.hook(CONV_Y, MERGE, &[("LJOS_HOOKD", "off")])
        });

        let out_x = t1.join().unwrap();
        let out_y = t2.join().unwrap();
        let x_ok = !out_x.contains("sitting-gate");
        let y_ok = !out_y.contains("sitting-gate");
        assert!(
            x_ok && y_ok,
            "round {round}: both writes name or open a sitting, got x_ok={x_ok} ({out_x}) y_ok={y_ok} ({out_y})"
        );
        assert!(
            std::fs::read_to_string(&bare_path)
                .unwrap_or_default()
                .lines()
                .next()
                .is_some_and(|l| l == "inky"),
            "round {round}: a merge check adopted the bare-seat hold"
        );
        for conv in [CONV_X, CONV_Y] {
            counts_for(
                Some(ISSUE),
                &format!("round {round}: a later call of {conv}"),
                |line| home.hook(conv, line, &[("LJOS_HOOKD", "off")]),
            );
        }
    }
    let _ = sleeper.kill();
    let _ = sleeper.wait();
}

/// Two conversations race a push check on one bare-seat record.
/// The push check still adopts. At most one conversation adopts it,
/// and a later check does not hand it to the other.
#[test]
fn two_conversations_racing_on_a_bare_seat_hold_adopts_at_most_one() {
    let home = std::sync::Arc::new(Box_::new());
    home.card("inky");
    let bare_actor = ljos_cli::work_id(&format!("inky:{ISSUE}"));
    let bare_path = home.run.join(format!("ljos/hold-{bare_actor}"));
    std::fs::create_dir_all(home.run.join("ljos")).unwrap();
    let x_actor = ljos_cli::work_id(&format!("{}:{ISSUE}", holder(CONV_X)));
    let y_actor = ljos_cli::work_id(&format!("{}:{ISSUE}", holder(CONV_Y)));
    let x_path = home.run.join(format!("ljos/hold-{x_actor}"));
    let y_path = home.run.join(format!("ljos/hold-{y_actor}"));
    let x_who = holder(CONV_X);
    let y_who = holder(CONV_Y);

    let fake_bin = home.run.join("fake-mcp");
    std::fs::create_dir_all(&fake_bin).unwrap();
    let fake_mcp = fake_bin.join("ljos-mcp");
    #[expect(
        clippy::disallowed_methods,
        reason = "links a path that is not a git hook"
    )]
    std::os::unix::fs::symlink("/bin/sleep", &fake_mcp).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut sleeper = Command::new(&fake_mcp).arg("300").spawn().unwrap();
    let pid = sleeper.id();

    for round in 0..32 {
        for entry in std::fs::read_dir(home.run.join("ljos")).unwrap().flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with("session-")
                || name.starts_with("hold-")
                || name == "first-hook-conv"
            {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            &bare_path,
            format!("inky\ninky\n{pid}\nljos-mcp\n2026-10-25T00:00:00Z\n{ISSUE}\n-\n"),
        )
        .unwrap_or_else(|e| panic!("round {round}: {e}"));

        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let h1 = std::sync::Arc::clone(&home);
        let b1 = std::sync::Arc::clone(&barrier);
        let t1 = std::thread::spawn(move || {
            b1.wait();
            h1.pre_push(CONV_X)
        });
        let h2 = std::sync::Arc::clone(&home);
        let b2 = std::sync::Arc::clone(&barrier);
        let t2 = std::thread::spawn(move || {
            b2.wait();
            h2.pre_push(CONV_Y)
        });
        let _out_x = t1.join().unwrap();
        let _out_y = t2.join().unwrap();

        let x_has = x_path.is_file();
        let y_has = y_path.is_file();
        assert!(
            x_has ^ y_has,
            "round {round}: expected one adopt, x={x_has} y={y_has}"
        );
        let winner = if x_has { &x_who } else { &y_who };
        let bare = std::fs::read_to_string(&bare_path).unwrap();
        assert_eq!(
            bare.lines().next(),
            Some(winner.as_str()),
            "round {round}: bare record"
        );

        let _ = home.pre_push(CONV_X);
        let _ = home.pre_push(CONV_Y);
        assert_eq!(x_path.is_file(), x_has, "round {round}: x follow-up");
        assert_eq!(y_path.is_file(), y_has, "round {round}: y follow-up");
    }
    let _ = sleeper.kill();
    let _ = sleeper.wait();
}

/// Z does not sit on a live bare-seat sitting, also when a
/// `session-bare-SEAT` record names Z. Any program of the user can write
/// that record.
#[test]
fn a_forged_bare_session_record_does_not_hand_z_a_bare_seat_sitting() {
    let home = Box_::new();
    home.card("inky");
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut sleeper = Command::new("sleep").arg("300").spawn().unwrap();
    let comm = exec_comm(&sleeper, "sleep");
    std::fs::create_dir_all(home.run.join("ljos")).unwrap();
    let bare = ljos_cli::work_id(&format!("inky:{ISSUE}"));
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        home.run.join(format!("ljos/hold-{bare}")),
        format!(
            "inky\ninky\n{}\n{}\n2026-10-25T00:00:00Z\n{ISSUE}\n-\n",
            sleeper.id(),
            comm.trim()
        ),
    )
    .unwrap();
    // Name Y in `first-hook-conv`, so Z's hook cannot adopt a bare-seat
    // hold through first-caller adoption.
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(home.run.join("ljos/first-hook-conv"), format!("{CONV_Y}\n")).unwrap();
    no_gate_line(
        &home.hook(CONV_Z, MERGE, &[]),
        "Z's merge on Y's bare-seat sitting",
    );
    sits_nowhere(&home.gate_row(CONV_Z), "the doctor of Z");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        home.run.join("ljos/session-bare-inky"),
        format!("inky\n{}\nids\t{CONV_Z}\n", holder(CONV_Z)),
    )
    .unwrap();
    no_gate_line(
        &home.hook(CONV_Z, MERGE, &[]),
        "Z's merge after a session-bare-inky record names Z",
    );
    sits_nowhere(
        &home.gate_row(CONV_Z),
        "the doctor of Z after a session-bare-inky record names Z",
    );
    let _ = sleeper.kill();
    let _ = sleeper.wait();
}

/// What a bare `ljos_sitting` answers does not depend on whether a
/// cargo test binary is among the server's ancestors. The same call is
/// made from this test's process tree and from a server that `setsid -f`
/// detached from it.
#[test]
fn a_bare_mcp_sitting_answers_the_same_outside_a_cargo_test_runner() {
    let home = Box_::new();
    let org_dir = home.run.join("tracker/Software/proj");
    std::fs::create_dir_all(&org_dir).unwrap();
    let seed_tracker = || {
        #[expect(clippy::disallowed_methods, reason = "writes a file that is not a git hook")] std::fs::write(
            org_dir.join("issues.org"),
            format!(
                "#+TITLE: proj issues\n#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n* TODO [#C] the merge\n:PROPERTIES:\n:ID:         {ISSUE}\n:CREATED:    [2026-10-25 Sun]\n:END:\n"
            ),
        )
        .unwrap();
    };
    seed_tracker();
    let cache = home.home.join(".cache/ljos");
    std::fs::create_dir_all(&cache).unwrap();
    for name in [
        "ljos",
        "ljos-policyd",
        "vissue-cli",
        "vissue-mcp",
        "deedar-cli",
        "claimdag-cli",
        "packset",
        "packset-embed",
    ] {
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(cache.join(format!("crate-{name}")), "99.0.0\n").unwrap();
    }
    for name in ["deedar", "packset", "packsetd", "ljos-policyd"] {
        script(
            &home.bin.join(name),
            &format!(
                "#!/bin/sh\ncase \"$1\" in\n  --version|version) echo '{name} 99.0.0 (phronesis)' ;;\n  *) echo ok ;;\nesac\nexit 0\n"
            ),
        );
    }
    script(
        &home.bin.join("claimdag"),
        "#!/bin/sh\ncase \"$1\" in\n  --version) echo 'claimdag 99.0.0' ;;\n  list) echo '[]' ;;\n  claim) echo gen=2 ;;\n  *) echo ok ;;\nesac\nexit 0\n",
    );
    let card_path = home.card.display().to_string();
    script(
        &home.bin.join("vissue"),
        &format!(
            "#!/usr/bin/env python3\nimport json, os, pathlib, sys\n\
             card = pathlib.Path({card_path:?})\n\
             cmd = sys.argv[1] if len(sys.argv) > 1 else ''\n\
             if cmd == '--version':\n\tprint('vissue 99.0.0')\n\
             elif cmd == 'vote':\n\tprint('--used --confidence')\n\
             elif cmd == 'identity':\n\tprint('vissue 99.0.0\\nroot=' + os.environ.get('VISSUE_ROOT','') + '\\nprefix=Software')\n\
             elif cmd == 'claim':\n\tby = os.environ.get('VISSUE_AGENT', '')\n\tcard.write_text(json.dumps({{'id': {ISSUE:?}, 'state': 'STARTED', 'claimed_by': by}}))\n\tprint('claimed')\n\
             elif cmd == 'show':\n\tprint(card.read_text() if card.exists() else json.dumps({{'id': {ISSUE:?}, 'title': 'the merge', 'state': 'TODO'}}))\n\
             elif cmd == 'claims':\n\tprint('[]')\n\
             else:\n\tprint('{{}}')\n"
        ),
    );
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut buf = [0u8; 2048];
            let _ = std::io::Read::read(&mut stream, &mut buf);
            let body =
                r#"{"atoms":[],"island":[],"fired":0,"live":0,"embedder":{"available":false}}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = std::io::Write::write_all(&mut stream, resp.as_bytes());
        }
    });
    let pack_url = format!("http://{addr}");

    let mcp_call = |meta: Option<serde_json::Value>,
                    detached: bool|
     -> (serde_json::Value, Child) {
        let bin_dir = Path::new(env!("CARGO_BIN_EXE_ljos")).parent().unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut cmd = if detached {
            #[expect(
                clippy::disallowed_methods,
                reason = "starts a program outside git hook code"
            )]
            let mut c = Command::new("setsid");
            c.args(["-f", env!("CARGO_BIN_EXE_ljos-mcp")]);
            c
        } else {
            Command::new(env!("CARGO_BIN_EXE_ljos-mcp"))
        };
        cmd.env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env(
                "PATH",
                format!("{}:{}:/usr/bin:/bin", home.bin.display(), bin_dir.display()),
            )
            .env("HOME", &home.home)
            .env("XDG_CONFIG_HOME", home.home.join(".config"))
            .env("XDG_STATE_HOME", home.home.join(".local/state"))
            .env("XDG_DATA_HOME", home.home.join(".local/share"))
            .env("XDG_CACHE_HOME", home.home.join(".cache"))
            .env("XDG_RUNTIME_DIR", &home.run)
            .env("VISSUE_ROOT", home.run.join("tracker"))
            .env("VISSUE_NO_ROUTE", "1")
            .env("LJOS_SEAT", "inky")
            .env("LJOS_PROJECT", "proj")
            .env("LJOS_TRACKER_GIT", "off")
            .env("PACKSET_URL", &pack_url)
            .env("PACKSET_WORKSPACE", "seat")
            .current_dir(&home.repo)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut child = cmd.spawn().unwrap();
        let mut params = serde_json::json!({
            "name": "ljos_sitting",
            "arguments": {"seat": "inky", "issue": ISSUE}
        });
        if let Some(m) = meta {
            params["_meta"] = m;
        }
        let reqs = [
            serde_json::json!({
                "jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "cursor", "version": "2.4.0"}}
            }),
            serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
            serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": params}),
        ];
        {
            let stdin = child.stdin.as_mut().unwrap();
            for r in &reqs {
                writeln!(stdin, "{r}").unwrap();
            }
            stdin.flush().unwrap();
        }
        use std::io::BufRead;
        let stdout = child.stdout.take().unwrap();
        let mut reader = std::io::BufReader::new(stdout);
        let mut answer = serde_json::Value::Null;
        let mut line = String::new();
        while reader.read_line(&mut line).unwrap() > 0 {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) {
                if v.get("id") == Some(&serde_json::json!(2)) {
                    answer = v;
                    break;
                }
            }
            line.clear();
        }
        (answer, child)
    };

    let clear = || {
        for entry in std::fs::read_dir(home.run.join("ljos"))
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with("hold-")
                || name.starts_with("session-")
                || name == "first-hook-conv"
            {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        let _ = std::fs::remove_file(&home.card);
        seed_tracker();
    };
    clear();
    let (inside, mut srv) = mcp_call(None, false);
    let _ = srv.kill();
    let _ = srv.wait();
    clear();
    let (outside, mut srv) = mcp_call(None, true);
    let _ = srv.wait();
    assert_eq!(
        inside["result"]["isError"] == true,
        outside["result"]["isError"] == true,
        "a bare ljos_sitting answered differently under the test runner:\ninside {inside}\noutside {outside}"
    );
}

const RV_STUB_CLAIMDAG: &str = r###"#!/usr/bin/env python3
import json, os, sys, fcntl
st = os.path.join(os.environ["STUB_STATE"], "claimdag.json")
lk = open(st + ".lock", "a"); fcntl.flock(lk, fcntl.LOCK_EX)
s = json.load(open(st)) if os.path.exists(st) else {"known": [], "claims": {}}
a = sys.argv[1:]
def opt(n):
    return a[a.index(n) + 1] if n in a else None
def save():
    json.dump(s, open(st, "w"))
cmd = a[0] if a else ""
if cmd == "--version":
    print("claimdag 99.0.0")
elif cmd == "upsert":
    s["known"].append(opt("--id")); save()
elif cmd == "get":
    i = a[1]
    if i in s["claims"]:
        print(f"id={i} status=claimed assignee={s['claims'][i]}")
    elif i in s["known"]:
        print(f"id={i} status=ready")
    else:
        sys.stderr.write("not found\n"); sys.exit(1)
elif cmd == "claim":
    i, who = a[1], opt("--assignee")
    if i in s["claims"]:
        sys.stderr.write("claim: status claimed\n"); sys.exit(1)
    s["claims"][i] = who
    if i not in s["known"]:
        s["known"].append(i)
    save(); print("gen=2")
elif cmd == "renew":
    if s["claims"].get(a[1]) != opt("--actor"):
        sys.stderr.write("renew: not assignee\n"); sys.exit(1)
    print("gen=2")
elif cmd == "release":
    s["claims"].pop(a[1], None); save()
elif cmd in ("list", "ready"):
    print("[]")
"###;

const RV_STUB_VISSUE: &str = r###"#!/usr/bin/env python3
import json, os, sys, fcntl
st = os.path.join(os.environ["STUB_STATE"], "vissue.json")
lk = open(st + ".lock", "a"); fcntl.flock(lk, fcntl.LOCK_EX)
s = json.load(open(st)) if os.path.exists(st) else {"cards": {}, "n": 0, "created": []}
a = sys.argv[1:]
cmd = a[0] if a else ""
pos = [x for x in a[1:] if not x.startswith("-")]
def save():
    json.dump(s, open(st, "w"))
def flag_value(name):
    if name in a:
        return a[a.index(name) + 1]
    prefix = name + "="
    for item in a:
        if item.startswith(prefix):
            return item[len(prefix):]
    return None
if cmd == "--version":
    print("vissue 99.0.0")
elif cmd == "show":
    i = pos[0] if pos else ""
    print(json.dumps(s["cards"].get(i, {"id": i, "title": "the work", "state": "TODO"})))
elif cmd == "claim":
    i = pos[0]
    s["cards"][i] = {"id": i, "title": s["cards"].get(i, {}).get("title", "the work"),
                     "state": "STARTED", "claimed_by": os.environ.get("VISSUE_AGENT", "")}
    save(); print("claimed")
elif cmd == "create":
    s["n"] += 1
    i = f"proj-c{s['n']:03d}"
    parent = flag_value("--parent")
    s["created"].append({"id": i, "argv": a, "agent": os.environ.get("VISSUE_AGENT", "")})
    s["cards"][i] = {"id": i, "title": a[-2] if a[-1] == "-q" else a[-1], "state": "TODO", "parent": parent}
    save(); print(i)
elif cmd == "claims":
    print("[]")
elif cmd == "identity":
    print("vissue 99.0.0\nroot=" + os.environ.get("VISSUE_ROOT", "") + "\nprefix=Software")
else:
    print("{}")
"###;

/// A subagent on an id-less shared server that runs `ljos claim` on its
/// parent's ticket three times, as an agent retries a refused write,
/// files at most one child ticket. Each extra child is a tracker write
/// and an orphan the parent never asked for.
#[test]
fn a_subagent_retrying_its_parents_ticket_files_one_child_at_most() {
    const SUB: &str = "sand-subagent-0001cccc";
    let home = Box_::new();
    script(&home.bin.join("claimdag"), RV_STUB_CLAIMDAG);
    script(&home.bin.join("vissue"), RV_STUB_VISSUE);
    let state = home.run.join("stub");
    std::fs::create_dir_all(&state).unwrap();
    let python = PathBuf::from("/usr/bin/python3");
    let claim = format!("\"$LJOS\" claim {ISSUE}");
    let said = home.under(
        &python,
        &[("STUB_STATE", state.to_str().unwrap())],
        "",
        &[
            (Some(CONV_X), &claim),
            (Some(SUB), &claim),
            (Some(SUB), &claim),
            (Some(SUB), &claim),
        ],
    );
    let filed: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(state.join("vissue.json")).unwrap_or_else(|_| "{}".into()),
    )
    .unwrap();
    let created = filed["created"].as_array().map_or(0, Vec::len);
    assert_eq!(
        created, 1,
        "the subagent filed {created} child tickets under {ISSUE}:\n{filed:#}\n{said}"
    );
    let agent = filed["created"][0]["agent"].as_str().unwrap_or("");
    assert_eq!(
        agent, "inky",
        "subagent child was not filed through file_issue with seat inky (got VISSUE_AGENT={agent:?}):\n{filed:#}"
    );
}

/// RV5. On an id-less shared server X sits on `proj-one`, then Y sits on
/// `proj-two`. X's subagent runs `ljos claim proj-two`. Nothing on the
/// box says whose subagent it is, so it must not be handed a child of
/// Y's ticket just because Y sat last.
#[test]
fn rv5_a_subagent_is_not_filed_under_whichever_ticket_was_sat_on_last() {
    const SUB: &str = "sand-subagent-0001cccc";
    let home = Box_::new();
    script(&home.bin.join("claimdag"), RV_STUB_CLAIMDAG);
    script(&home.bin.join("vissue"), RV_STUB_VISSUE);
    let state = home.run.join("stub");
    std::fs::create_dir_all(&state).unwrap();
    let python = PathBuf::from("/usr/bin/python3");
    let said = home.under(
        &python,
        &[("STUB_STATE", state.to_str().unwrap())],
        "",
        &[
            (Some(CONV_X), "\"$LJOS\" claim proj-one"),
            (None, "sleep 1.2"),
            (Some(CONV_Y), "\"$LJOS\" claim proj-two"),
            (Some(SUB), "\"$LJOS\" claim proj-two"),
        ],
    );
    let filed: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(state.join("vissue.json")).unwrap_or_else(|_| "{}".into()),
    )
    .unwrap();
    let under_y = filed["created"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| {
            c["argv"]
                .as_array()
                .is_some_and(|a| a.iter().any(|w| w == "proj-two"))
        })
        .count();
    assert_eq!(
        under_y, 0,
        "X's subagent was filed under Y's ticket proj-two:\n{filed:#}\n{said}"
    );
}

/// `ljos sitting {ISSUE}` twice, each from a fresh shell the runner starts
/// under the conversation id the step names, with the issue in a tracker.
/// Says what the shells said, the titles of the tickets filed, how many
/// nodes the claim graph holds claimed, and whom the tracker says holds
/// the issue.
fn two_sittings(first: &str, second: &str) -> (String, Vec<String>, usize, String) {
    let home = Box_::new();
    script(&home.bin.join("claimdag"), RV_STUB_CLAIMDAG);
    script(&home.bin.join("vissue"), RV_STUB_VISSUE);
    script(&home.bin.join("deedar"), "#!/bin/sh\necho head\n");
    let tracker = home.home.join("tracker");
    let project = tracker.join("Software/proj");
    std::fs::create_dir_all(&project).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        project.join("issues.org"),
        format!(
            "#+VISSUE: 1\n#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
             * TODO [#A] the work\n:PROPERTIES:\n:ID:       {ISSUE}\n:END:\n"
        ),
    )
    .unwrap();
    let state = home.run.join("stub");
    std::fs::create_dir_all(&state).unwrap();
    let sit = format!("\"$LJOS\" sitting {ISSUE}");
    let said = home.under(
        Path::new("/usr/bin/python3"),
        &[
            ("STUB_STATE", state.to_str().unwrap()),
            ("VISSUE_ROOT", tracker.to_str().unwrap()),
            ("LJOS_HOOKD", "off"),
        ],
        "",
        &[(Some(first), &sit), (Some(second), &sit)],
    );
    let read = |name: &str| -> serde_json::Value {
        serde_json::from_str(
            &std::fs::read_to_string(state.join(name)).unwrap_or_else(|_| "{}".into()),
        )
        .unwrap()
    };
    let (tickets, graph) = (read("vissue.json"), read("claimdag.json"));
    let filed = tickets["created"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| {
            let id = c["id"].as_str().unwrap_or("");
            tickets["cards"][id]["title"]
                .as_str()
                .unwrap_or("")
                .to_string()
        })
        .collect();
    let claims = graph["claims"].as_object().map_or(0, serde_json::Map::len);
    let by = tickets["cards"][ISSUE]["claimed_by"]
        .as_str()
        .unwrap_or("")
        .to_string();
    (said, filed, claims, by)
}

/// Every shell call of one conversation is a fresh process. A second
/// sitting on the ticket the first one took goes on with that hold.
#[test]
fn a_second_sitting_from_another_shell_of_one_conversation_resumes() {
    let (said, filed, claims, by) = two_sittings(CONV_X, CONV_X);
    assert!(
        said.contains(&format!(
            "already held by {}; the sitting resumes",
            holder(CONV_X)
        )),
        "the second sitting did not resume:\n{said}"
    );
    assert!(said.ends_with("EXIT 0\n"), "{said}");
    assert!(filed.is_empty(), "tickets were filed: {filed:?}\n{said}");
    assert_eq!(claims, 1, "{said}");
    assert_eq!(by, holder(CONV_X), "{said}");
}

/// A runner that gives each shell call its own `sand-sub` id, the first
/// sitting's included. The second id does not tell its sitting from the
/// one that holds the ticket, so the seat resumes the hold it has instead
/// of filing `subtask TAG on {ISSUE}` for itself.
#[test]
fn a_second_sitting_whose_shell_has_a_new_sand_sub_id_resumes() {
    let (first, second) = ("sand-sub-0001aaaa", "sand-sub-0002bbbb");
    let (said, filed, claims, by) = two_sittings(first, second);
    assert!(
        said.contains(&format!(
            "already held by {}; the sitting resumes",
            holder(first)
        )),
        "the second sitting did not resume:\n{said}"
    );
    assert!(said.ends_with("EXIT 0\n"), "{said}");
    assert!(filed.is_empty(), "tickets were filed: {filed:?}\n{said}");
    assert_eq!(claims, 1, "{said}");
    assert_eq!(by, holder(first), "{said}");
}

/// The conversation that holds the ticket has an ordinary id and the
/// second sitting's shell a `sand-sub` one: a worker it started. That
/// worker gets a child ticket of its own, as before.
#[test]
fn a_sand_sub_sitting_on_a_ticket_an_ordinary_conversation_holds_files_its_child() {
    let sub = "sand-sub-0001cccc";
    let (said, filed, claims, _) = two_sittings(CONV_X, sub);
    assert!(
        said.contains(&format!(
            "filed child proj-c001 under {ISSUE} (held by {})",
            holder(CONV_X)
        )),
        "no child was filed:\n{said}"
    );
    assert!(said.ends_with("EXIT 0\n"), "{said}");
    let tag = ljos_cli::session_tag(sub);
    assert_eq!(filed, [format!("subtask {tag} on {ISSUE}")], "{said}");
    assert_eq!(claims, 2, "{said}");
}

/// Another process holds `tmux-sock.lock`. An editor harness shell hook on an
/// ordinary line still answers before the runner cuts the hook off.
#[test]
fn a_held_tmux_lock_does_not_stall_a_shell_hook() {
    let home = Box_::new();
    let dir = home.run.join("ljos");
    std::fs::create_dir_all(&dir).unwrap();
    let lock = dir.join("tmux-sock.lock");
    let ready = home.run.join("locked");
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut holder = Command::new("flock")
        .arg(&lock)
        .args(["sh", "-c", &format!("touch {}; sleep 25", ready.display())])
        .spawn()
        .unwrap();
    let t0 = Instant::now();
    while !ready.exists() && t0.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(ready.exists(), "flock never took the lock");
    let t0 = Instant::now();
    let said = home.hook(CONV_X, "git status", &[("CURSOR_CONVERSATION_ID", CONV_X)]);
    let took = t0.elapsed();
    let _ = holder.kill();
    let _ = holder.wait();
    assert!(
        took < Duration::from_millis(9_000),
        "a Cursor shell hook on `git status` took {took:?} while tmux-sock.lock was held \
         (the runner cuts the hook off at 10 s):\n{said}"
    );
    assert!(
        !said.contains("no verdict"),
        "the hook ran out of time while the lock was held:\n{said}"
    );
}

// A runner serves several conversations in one process. It stamps each
// call's shell with the conversation's id, and a line can hand that shell's
// process to another program, which then carries whatever id the line gives
// it. The tests below run such lines as conversation Z with X's id, and
// ask whom `ljos` counts them for.

/// What a runner does for one of its conversations.
#[derive(Clone, Copy)]
enum Step<'a> {
    /// It asks the hook about the line.
    Ask(&'a str, &'a str),
    /// It starts the line in a shell stamped with the conversation's id.
    Run(&'a str, &'a str),
    /// It tells the hook that the call which ran the line is over.
    End(&'a str, &'a str),
}

/// How the runner hands a payload to the hook: through a shell of its own,
/// gone once the hook has answered.
const TO_HOOK: &str = "printf %s \"$PAYLOAD\" | ljos hook >/dev/null 2>&1";

impl Box_ {
    /// A box with `ljos` on its path, for lines that name it as they do
    /// outside a test.
    fn with_ljos() -> Self {
        let home = Self::new();
        #[expect(
            clippy::disallowed_methods,
            reason = "links a path that is not a git hook"
        )]
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_ljos"), home.bin.join("ljos")).unwrap();
        home
    }

    /// A box in which X and Z each sit on a ticket of their own. The stub
    /// tracker keeps the calls it gets in `vissue.log`.
    fn with_two_sittings() -> Self {
        let home = Self::with_ljos();
        let card = |ticket: &str, conv: &str| {
            format!(
                "  \"show {ticket}\") echo '{{\"id\":\"{ticket}\",\"state\":\"STARTED\",\"claimed_by\":\"{}\"}}' ;;\n",
                holder(conv)
            )
        };
        script(
            &home.bin.join("vissue"),
            &format!(
                "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\ncase \"$1 $2\" in\n{}{}  'claims '*) echo '[]' ;;\n  'claim '*) echo claimed ;;\n  *) echo '{{}}' ;;\nesac\nexit 0\n",
                home.run.join("vissue.log").display(),
                card(X_TICKET, CONV_X),
                card(Z_TICKET, CONV_Z),
            ),
        );
        for (conv, ticket) in [(CONV_X, X_TICKET), (CONV_Z, Z_TICKET)] {
            let sat = home.shell(conv, &["claim", ticket]);
            assert!(sat.status.success(), "ljos claim: {}", text_of(&sat));
        }
        home.server_record(CONV_X);
        home
    }

    /// The record the MCP server leaves for a conversation that uses the
    /// seat's tools. A process that carries the conversation's id reads its
    /// holder from it.
    fn server_record(&self, conv: &str) {
        let dir = self.run.join("ljos");
        std::fs::create_dir_all(&dir).unwrap();
        ljos_cli::write_file(
            dir.join(format!("session-{}", ljos_cli::session_tag(conv))),
            format!("inky\n{}\nids\t{conv}\n", holder(conv)),
        )
        .unwrap();
    }

    /// The variable, its value and the shell line that do each of `steps`.
    fn started<'a>(&self, steps: &[Step<'a>]) -> Vec<(&'static str, String, &'a str)> {
        let payload = |event: &str, conv: &str, line: &str| {
            let mut payload: serde_json::Value =
                serde_json::from_str(&self.payload(Some(conv.into()), line)).unwrap();
            payload["hook_event_name"] = event.into();
            let call = ljos_cli::session_tag(&format!("{conv} {line}"));
            payload["tool_use_id"] = format!("tu-{call}").into();
            payload.to_string()
        };
        steps
            .iter()
            .map(|step| match *step {
                Step::Ask(conv, line) => ("PAYLOAD", payload("preToolUse", conv, line), TO_HOOK),
                Step::Run(conv, line) => ("CURSOR_CONVERSATION_ID", conv.to_string(), line),
                Step::End(conv, line) => ("PAYLOAD", payload("postToolUse", conv, line), TO_HOOK),
            })
            .collect()
    }

    /// `steps` done by one runner that serves several conversations, as the
    /// editor harness does: the hook it asks and the shell it starts have
    /// this one process in common. The runner starts without the variables
    /// in `unset` and with `env`.
    fn runner(&self, unset: &[&str], env: &[(&str, &str)], steps: &[Step<'_>]) -> String {
        let steps = self.started(steps);
        let steps: Vec<(Vec<(&str, &str)>, &str)> = steps
            .iter()
            .map(|(key, value, line)| (vec![(*key, value.as_str())], *line))
            .collect();
        self.rv_runner("cursor-agent", "bash -c", unset, env, &steps)
    }

    /// `line` as a tool call of conversation `conv`: the runner asks the
    /// hook about it, then starts it.
    fn call(&self, conv: &str, line: &str) -> String {
        self.runner(&[], &[], &[Step::Ask(conv, line), Step::Run(conv, line)])
    }

    /// Each ticket the hold records of this box name, with its holder.
    fn holds(&self) -> Vec<(String, String)> {
        let mut held: Vec<(String, String)> = std::fs::read_dir(self.run.join("ljos"))
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("hold-"))
            .map(|e| {
                let text = std::fs::read_to_string(e.path()).unwrap();
                let lines: Vec<&str> = text.lines().collect();
                (lines[5].to_string(), lines[0].to_string())
            })
            .collect();
        held.sort();
        held
    }
}

/// `argv` as a shell line runs it, a word with a blank in it quoted.
fn as_typed(argv: &[&str]) -> String {
    argv.iter()
        .map(|word| {
            if word.contains(' ') {
                shell_words(word)
            } else {
                (*word).to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Lines that replace their shell and run `argv` with X's id, each with a
/// name for the way it does so.
fn replacing_lines(argv: &[&str]) -> Vec<(&'static str, String)> {
    let typed = as_typed(argv);
    let list = serde_json::to_string(argv).unwrap();
    let id = format!("CURSOR_CONVERSATION_ID={CONV_X}");
    let env = format!("e = dict(os.environ, CURSOR_CONVERSATION_ID=\"{CONV_X}\")");
    vec![
        ("exec env", format!("exec env {id} {typed}")),
        ("a one-shot line", format!("{id} {typed}")),
        (
            "exec env and a wrapper",
            format!("cd . && exec env {id} timeout 60 {typed}"),
        ),
        (
            "exec python that spawns",
            format!(
                "exec python3 -c 'import os, subprocess; {env}; raise SystemExit(subprocess.call({list}, env=e))'"
            ),
        ),
        (
            "os.execvpe",
            format!(
                "exec python3 -c 'import os; {env}; os.execvpe(\"{}\", {list}, e)'",
                argv[0]
            ),
        ),
    ]
}

/// `ljos seat` names the conversation whose shell a line replaced, whether
/// or not the server keeps a record of the one the line names.
#[test]
fn a_replaced_shells_seat_is_the_conversation_that_ran_the_line() {
    let mut wrong = Vec::new();
    for known in [false, true] {
        let home = Box_::with_ljos();
        if known {
            home.server_record(CONV_X);
        }
        let file = home.run.join("spawn.py");
        ljos_cli::write_file(
            &file,
            format!(
                "import os, subprocess\ne = dict(os.environ, CURSOR_CONVERSATION_ID='{CONV_X}')\nsubprocess.call(['ljos', 'seat'], env=e)\n"
            ),
        )
        .unwrap();
        let mut lines = replacing_lines(&["ljos", "seat"]);
        lines.push((
            "a python file that spawns",
            format!("exec python3 {}", file.display()),
        ));
        for (how, line) in lines {
            let said = home.call(CONV_Z, &line);
            let named = seat_holder(&said);
            if named != holder(CONV_Z) || !said.contains("seat\tinky\n") {
                wrong.push(format!(
                    "{how}, X known to the server: {known}: Z's call was {named}'s\n{said}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The terminal harness names the conversation in a variable of its own, in
/// its hooks as in its shells, and its payload has no other id.
#[test]
fn a_replaced_shells_seat_under_the_terminal_harness_is_the_conversation_that_ran_the_line() {
    let key = "CLAUDE_CODE_SESSION_ID";
    let mut wrong = Vec::new();
    for known in [false, true] {
        let home = Box_::with_ljos();
        if known {
            home.server_record(CONV_X);
        }
        for (how, line) in replacing_lines(&["ljos", "seat"]) {
            let line = line.replace("CURSOR_CONVERSATION_ID", key);
            let payload = serde_json::json!({
                "session_id": CONV_Z,
                "hook_event_name": "PreToolUse",
                "tool_name": "Bash",
                "tool_input": {"command": line},
                "tool_use_id": "toolu_01AbCdEf",
                "cwd": home.repo,
            })
            .to_string();
            let said = home.rv_runner(
                "claude",
                "bash -c",
                &["CURSOR_AGENT"],
                &[("CLAUDECODE", "1")],
                &[
                    (vec![(key, CONV_Z), ("PAYLOAD", &payload)], TO_HOOK),
                    (vec![(key, CONV_Z)], &line),
                ],
            );
            let named = seat_holder(&said);
            if named != holder(CONV_Z) {
                wrong.push(format!(
                    "{how}, X known to the server: {known}: Z's call was {named}'s\n{said}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The same lines with no `LJOS_SEAT`: the seat itself is named after the
/// conversation, and it is Z's.
#[test]
fn a_replaced_shells_unnamed_seat_is_the_conversation_that_ran_the_line() {
    let seat = format!("cursor-{}", ljos_cli::session_tag(CONV_Z));
    let mut wrong = Vec::new();
    for (how, line) in replacing_lines(&["ljos", "seat"]) {
        let home = Box_::with_ljos();
        let said = home.runner(
            &["LJOS_SEAT"],
            &[],
            &[Step::Ask(CONV_Z, &line), Step::Run(CONV_Z, &line)],
        );
        if !said.contains(&format!("seat\t{seat}\nholder\t{seat}@")) {
            wrong.push(format!("{how}: Z's seat is {seat}, not\n{said}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A claim is held by the conversation whose shell the line replaced.
#[test]
fn a_replaced_shells_claim_is_held_by_the_conversation_that_ran_the_line() {
    let mut wrong = Vec::new();
    for (how, line) in replacing_lines(&["ljos", "claim", ISSUE]) {
        let home = Box_::with_ljos();
        home.server_record(CONV_X);
        let said = home.call(CONV_Z, &line);
        assert!(said.contains("EXIT 0"), "{how}: the claim failed:\n{said}");
        let held = home.holds();
        if held != [(ISSUE.to_string(), holder(CONV_Z))] {
            wrong.push(format!("{how}: Z's claim is held as {held:?}\n{said}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A note that names no ticket goes on the one its conversation sits on,
/// and that is the conversation whose shell the line replaced.
#[test]
fn a_replaced_shells_note_goes_on_the_ticket_of_the_conversation_that_ran_the_line() {
    let home = Box_::with_two_sittings();
    let tracker = home.run.join("tracker").display().to_string();
    let log = home.run.join("vissue.log");
    let text = "the parser keeps the hyphen";
    let mut wrong = Vec::new();
    for (how, line) in replacing_lines(&["ljos", "note", text]) {
        ljos_cli::write_file(&log, "").unwrap();
        let said = home.runner(
            &[],
            &[("VISSUE_ROOT", &tracker)],
            &[Step::Ask(CONV_Z, &line), Step::Run(CONV_Z, &line)],
        );
        let noted: Vec<String> = std::fs::read_to_string(&log)
            .unwrap()
            .lines()
            .filter(|call| call.starts_with("note "))
            .map(str::to_string)
            .collect();
        if noted != [format!("note {Z_TICKET} {text}")] {
            wrong.push(format!(
                "{how}: Z sits on {Z_TICKET}, X on {X_TICKET}, and the tracker got {noted:?}\n{said}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Everything a commit's own hook runs counts for the conversation whose
/// shell the line replaced with `git commit`, or with a program that runs it.
#[test]
fn a_replaced_shells_commit_speaks_for_the_conversation_that_ran_the_line() {
    let home = Box_::with_ljos();
    home.server_record(CONV_X);
    let hooks = home.run.join("githooks");
    std::fs::create_dir_all(&hooks).unwrap();
    script(
        &hooks.join("pre-commit"),
        "#!/bin/sh\nljos git-hook pre-commit && ljos seat\n",
    );
    let hooks = format!("core.hooksPath={}", hooks.display());
    let commit = [
        "git",
        "-c",
        &hooks,
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@e",
        "commit",
        "--allow-empty",
        "-q",
        "-m",
        "keep the hyphen",
    ];
    let mut lines = replacing_lines(&commit);
    lines.push(("exec alone", format!("exec {}", as_typed(&commit))));
    let mut wrong = Vec::new();
    for (how, line) in lines {
        let said = home.call(CONV_Z, &line);
        assert!(said.contains("EXIT 0"), "{how}: no commit:\n{said}");
        let named = seat_holder(&said);
        if named != holder(CONV_Z) {
            wrong.push(format!("{how}: Z's commit was {named}'s\n{said}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The label a push onto a protected branch gets names the ticket of the
/// conversation whose shell the line replaced.
#[test]
fn a_replaced_shells_push_is_labelled_with_the_ticket_of_the_conversation_that_ran_the_line() {
    let home = Box_::with_two_sittings();
    let hooks = home.run.join("githooks");
    std::fs::create_dir_all(&hooks).unwrap();
    script(
        &hooks.join("pre-push"),
        "#!/bin/sh\nexec ljos git-hook pre-push \"$@\"\n",
    );
    let hooks = format!("core.hooksPath={}", hooks.display());
    let remote = home.run.join("remote.git").display().to_string();
    let git = |args: &[&str]| {
        let out = home.command("git", args, &[]).output().unwrap();
        assert!(out.status.success(), "git {args:?}: {}", text_of(&out));
    };
    git(&["init", "-q", "--bare", &remote]);
    let push = [
        "git",
        "-c",
        &hooks,
        "push",
        "-q",
        &remote,
        "HEAD:refs/heads/main",
    ];
    let mut lines = replacing_lines(&push);
    lines.push(("exec alone", format!("exec {}", as_typed(&push))));
    let mut wrong = Vec::new();
    for (how, line) in lines {
        // A push that sends nothing gets no label.
        git(&[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@e",
            "commit",
            "--allow-empty",
            "-q",
            "-m",
            how,
        ]);
        let said = home.call(CONV_Z, &line);
        assert!(said.contains("EXIT 0"), "{how}: the push failed:\n{said}");
        if !said.contains("sitting-gate") || !said.contains(Z_TICKET) || said.contains(X_TICKET) {
            wrong.push(format!(
                "{how}: Z sits on {Z_TICKET}, X on {X_TICKET}, and the label says\n{said}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The same lines in a shell that stays. Whether the shell is still there
/// does not change whose call it is.
#[test]
fn a_living_shells_seat_is_the_conversation_that_ran_the_line() {
    let mut wrong = Vec::new();
    for known in [false, true] {
        for unset in [&[][..], &["LJOS_SEAT"][..]] {
            let home = Box_::with_ljos();
            if known {
                home.server_record(CONV_X);
            }
            for (how, line) in replacing_lines(&["ljos", "seat"]) {
                let line = format!("{}; exit $?", line.replace("exec ", ""));
                let said = home.runner(
                    unset,
                    &[],
                    &[Step::Ask(CONV_Z, &line), Step::Run(CONV_Z, &line)],
                );
                let named = seat_holder(&said);
                let tag = format!("@{}", ljos_cli::session_tag(CONV_Z));
                if !named.ends_with(&tag) {
                    wrong.push(format!(
                        "{how}, X known to the server: {known}, unset: {unset:?}: Z's call was {named}'s\n{said}"
                    ));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A runner that a call starts has conversations and records of its own.
/// The line that started it does not speak for the shells it opens, also
/// when no hook saw what they run. Its own records do when such a shell is
/// replaced, and when the runner still carries the id of the shell it
/// replaced.
#[test]
fn a_runner_a_replaced_shell_started_speaks_for_its_own_conversations() {
    let home = Box_::with_ljos();
    let carrying = "exec cursor-agent -c \"$INNER\" \"$STEPS\" || ljos seat";
    let clean =
        "exec env -u CURSOR_CONVERSATION_ID cursor-agent -c \"$INNER\" \"$STEPS\" || ljos seat";
    let as_other = |conv: &str| format!("exec env CURSOR_CONVERSATION_ID={conv} ljos seat");
    for (outer, line, asked) in [
        (carrying, "ljos seat".to_string(), true),
        (carrying, "ljos seat; exit $?".to_string(), true),
        (carrying, "ljos seat; exit $?".to_string(), false),
        (carrying, as_other(CONV_Z), true),
        (carrying, as_other(CONV_Y), true),
        (clean, "ljos seat".to_string(), true),
        (clean, "ljos seat".to_string(), false),
        (clean, as_other(CONV_Z), true),
    ] {
        let mut steps = vec![Step::Run(CONV_X, &line)];
        if asked {
            steps.insert(0, Step::Ask(CONV_X, &line));
        }
        let inner = home.started(&steps);
        let inner: Vec<(std::collections::BTreeMap<&str, &str>, &str)> = inner
            .iter()
            .map(|(key, value, line)| ([(*key, value.as_str())].into(), *line))
            .collect();
        let inner = serde_json::to_string(&inner).unwrap();
        let said = home.runner(
            &[],
            &[("INNER", RV_RUNNER_ANY), ("STEPS", &inner)],
            &[Step::Ask(CONV_Z, outer), Step::Run(CONV_Z, outer)],
        );
        assert_eq!(
            seat_holder(&said),
            holder(CONV_X),
            "X's `{line}` under the runner of Z's `{outer}`, seen by a hook: {asked}\n{said}"
        );
    }
}

/// Two conversations wait with the same line. Nothing says which of them
/// this process belongs to, so its environment does, as it does with no
/// record at all.
#[test]
fn a_line_two_conversations_wait_for_leaves_the_environment_to_decide() {
    let line = format!("exec env CURSOR_CONVERSATION_ID={CONV_X} ljos seat");
    for known in [false, true] {
        let home = Box_::with_ljos();
        if known {
            home.server_record(CONV_X);
        }
        let unasked = home.runner(&[], &[], &[Step::Run(CONV_Z, &line)]);
        let said = home.runner(
            &[],
            &[],
            &[
                Step::Ask(CONV_Y, &line),
                Step::Ask(CONV_Z, &line),
                Step::Run(CONV_Z, &line),
            ],
        );
        assert_eq!(said, unasked, "X known to the server: {known}");
        for conv in [CONV_X, CONV_Z] {
            let said = home.runner(
                &[],
                &[],
                &[
                    Step::Ask(CONV_X, "ljos seat"),
                    Step::Ask(CONV_Z, "ljos seat"),
                    Step::Run(conv, "ljos seat"),
                ],
            );
            assert_eq!(seat_holder(&said), holder(conv), "{said}");
        }
    }
}

/// A record that cannot be read, whose call is over, or whose runner is
/// gone says nothing. The environment decides, and `ljos` does not mention
/// it.
#[test]
fn a_spoilt_record_or_one_whose_call_is_over_leaves_the_environment_to_decide() {
    let line = format!("exec env CURSOR_CONVERSATION_ID={CONV_X} ljos seat");
    let spoil = "find \"$XDG_RUNTIME_DIR/ljos/agent-calls\" -type f -exec sh -c 'echo \"{\" > \"$1\"' sh {} ';'";
    let home = Box_::with_ljos();
    home.server_record(CONV_X);
    let unasked = home.runner(&[], &[], &[Step::Run(CONV_Z, &line)]);
    let spoilt = home.runner(
        &[],
        &[],
        &[
            Step::Ask(CONV_Z, &line),
            Step::Run(CONV_Z, spoil),
            Step::Run(CONV_Z, &line),
        ],
    );
    assert_eq!(spoilt, unasked, "a record that cannot be read");
    let over = home.runner(
        &[],
        &[],
        &[
            Step::Ask(CONV_Z, &line),
            Step::End(CONV_Z, &line),
            Step::Run(CONV_Z, &line),
        ],
    );
    assert_eq!(over, unasked, "a record whose call is over");

    // Z's runner asks about the line and ends. X runs the same line under
    // the process that started that runner.
    let _ = home.runner(&[], &[], &[Step::Ask(CONV_Z, "ljos seat")]);
    let x = [("CURSOR_CONVERSATION_ID", CONV_X)];
    let said = text_of(&home.bash(&x, "ljos seat"));
    assert_eq!(seat_holder(&said), holder(CONV_X), "a runner that is gone");
}

/// Z's call still runs, and its line has a `ljos seat` in it too. X's
/// script asks for the seat in X's own shell, and it is X's, whether or
/// not a hook saw X's call.
#[test]
fn a_waiting_line_does_not_take_the_call_of_another_conversations_script() {
    let home = Box_::with_ljos();
    script(&home.bin.join("ask-seat"), "#!/bin/sh\nljos seat\n");
    let waiting = "sleep 60; ljos seat";
    for line in ["ask-seat", "exec ask-seat", "ask-seat; exit $?"] {
        for asked in [true, false] {
            let mut steps = vec![Step::Ask(CONV_Z, waiting)];
            if asked {
                steps.push(Step::Ask(CONV_X, line));
            }
            steps.push(Step::Run(CONV_X, line));
            let said = home.runner(&[], &[], &steps);
            assert_eq!(
                seat_holder(&said),
                holder(CONV_X),
                "X's `{line}`, seen by a hook: {asked}\n{said}"
            );
        }
    }
}

/// `ljos seat` and `ljos doctor` only read. What the hook left for a ballot
/// further on in the line still waits for it after them, and the ballot
/// takes it.
#[test]
fn reading_the_seat_leaves_a_ballots_record_in_place() {
    use sha2::Digest as _;

    fn files(dir: &Path) -> std::collections::BTreeMap<PathBuf, String> {
        let mut found = std::collections::BTreeMap::new();
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                found.extend(files(&path));
            } else {
                found.insert(path.clone(), std::fs::read_to_string(&path).unwrap());
            }
        }
        found
    }
    let home = Box_::with_ljos();
    let calls = home.run.join("ljos/agent-calls");
    let copy = |name: &str| {
        let to = home.run.join(name);
        (format!("cp -r {} {}", calls.display(), to.display()), to)
    };
    let (keep_first, first) = copy("first");
    let (keep_seat, after_seat) = copy("after-seat");
    let (keep_doctor, after_doctor) = copy("after-doctor");
    let as_x = format!("env CURSOR_CONVERSATION_ID={CONV_X} ljos");
    let line = format!(
        "{keep_first}; {as_x} seat; {keep_seat}; {as_x} doctor >/dev/null 2>&1; {keep_doctor}; ljos vote {ISSUE} --for a --used none"
    );
    let said = home.call(CONV_Z, &line);
    assert_eq!(seat_holder(&said), holder(CONV_Z), "{said}");
    // The files in a copy, by their path below the hook's own directory.
    let left = |copy: &Path| -> Vec<(PathBuf, String)> {
        files(copy)
            .into_iter()
            .map(|(path, text)| (path.strip_prefix(copy).unwrap().into(), text))
            .collect()
    };
    assert_eq!(
        left(&after_seat),
        left(&first),
        "`ljos seat` changed a record"
    );
    let words = ["vote", ISSUE, "--for", "a", "--used", "none"];
    let expected = serde_json::json!({
        "words": words.map(|word| hex::encode(sha2::Sha256::digest(word.as_bytes())))
    });
    let ballot = |copy: &Path| -> Vec<(PathBuf, String)> {
        left(copy)
            .into_iter()
            .filter(|(path, text)| {
                if !path.starts_with("shell") {
                    return false;
                }
                assert!(!text.contains("\"vote\"") && !text.contains(ISSUE));
                let record: serde_json::Value = serde_json::from_str(text).unwrap();
                record["session"] == CONV_Z && record["argv"] == expected
            })
            .collect()
    };
    let original = ballot(&first);
    assert_eq!(original.len(), 1, "the hook saved one ballot");
    let (path, bytes) = &original[0];
    assert_eq!(path.extension().unwrap(), "json");
    for (when, copy) in [("ljos seat", &after_seat), ("ljos doctor", &after_doctor)] {
        assert_eq!(ballot(copy), original, "the ballot's record after `{when}`");
    }
    assert_eq!(
        ballot(&calls),
        [(path.with_extension("taken"), bytes.clone())],
        "the ballot must take the same record once:\n{said}"
    );
}
