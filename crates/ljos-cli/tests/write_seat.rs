//! A tracker write uses the seat this process already is, including the
//! login when nobody named a seat. The process tree does not name one.
//! A vote records any name. Any other valid seat may write. A
//! `vissue.toml` that does not read refuses the write.

ljos_test_boot::harness!();

#[path = "common/seat_env.rs"]
mod seat_env;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn script(dir: &Path, name: &str, body: &str) {
    let path = dir.join(name);
    ljos_cli::install_executable(&path, body).unwrap();
}

struct Bench {
    _dir: tempfile::TempDir,
    root: PathBuf,
    log: PathBuf,
    tracker: PathBuf,
    path: String,
}

impl Bench {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        let log = root.join("calls.log");
        script(
            &root,
            "vissue",
            &format!(
                "#!/bin/sh\necho \"vissue $* VISSUE_AGENT=${{VISSUE_AGENT:-}}\" >> '{}'\ncase \"$1\" in\n  show) echo '{{}}' ;;\n  list|board) echo '[]' ;;\nesac\nexit 0\n",
                log.display()
            ),
        );
        for sub in ["home", "run", "tracker"] {
            std::fs::create_dir_all(root.join(sub)).unwrap();
        }
        let path = format!(
            "{}:{}",
            root.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        Self {
            _dir: dir,
            tracker: root.join("tracker"),
            root,
            log,
            path,
        }
    }

    fn ljos(&self, seat: Option<&str>, args: &[&str]) -> Output {
        let env: Vec<(&str, &str)> = seat.map(|s| ("LJOS_SEAT", s)).into_iter().collect();
        self.ljos_env(&env, args)
    }

    fn ljos_env(&self, env: &[(&str, &str)], args: &[&str]) -> Output {
        let home = self.root.join("home");
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ljos"));
        cmd.args(args)
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("PATH", &self.path)
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_STATE_HOME", home.join(".state"))
            .env("XDG_RUNTIME_DIR", self.root.join("run"))
            .env("SEAT_SESSION_ID", "2c12969d-0000-4000-8000-000000000000")
            .env("LJOS_TRACKER_GIT", "off")
            .env("PACKSET_URL", "off")
            .env("VISSUE_ROOT", &self.tracker);
        seat_env::clear(&mut cmd);
        cmd.envs(env.iter().copied());
        cmd.output().unwrap()
    }

    fn seats(&self, body: &str) -> PathBuf {
        let dir = self.root.join("home/.config/ljos");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("seats.toml");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&path, body).unwrap();
        path
    }

    /// The tracker's seat list. This is who may write.
    fn roster(&self, body: &str) -> PathBuf {
        let path = self.tracker.join("vissue.toml");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&path, body).unwrap();
        path
    }

    fn calls(&self) -> String {
        std::fs::read_to_string(&self.log).unwrap_or_default()
    }
}

const WRITES: &[&[&str]] = &[
    &["note", "proj-aaaa", "progress"],
    &["claim", "proj-aaaa"],
    &["sitting", "proj-aaaa"],
    &["finish", "proj-aaaa", "--lesson", "x"],
    &["release", "proj-aaaa"],
    &["file", "a new bug", "--top", "-p", "proj"],
    &["options", "proj-aaaa", "a,b"],
    &["deed", "proj-aaaa", "--add", "d-0000"],
    &["deed", "proj-aaaa", "--remove", "d-0000"],
    &["workflow", "proj-aaaa", "--start", "feature"],
    &["workflow", "proj-aaaa", "--round"],
    &["consensus", "proj-aaaa"],
    &["playbook", "proj-aaaa", "sit"],
    &["reap", "--idle", "6h", "--apply"],
    &["vote", "proj-aaaa", "--for", "accept", "--used", "none"],
    &["vote", "proj-aaaa", "--withdraw"],
    &["vote", "proj-aaaa", "--as", "skeptic", "--jev"],
    &["predict", "proj-aaaa", "--expect", "accept"],
    &[
        "slot",
        "proj-aaaa",
        "runner",
        "--model",
        "m",
        "--run",
        "r1",
        "--key",
        "00",
    ],
    &[
        "bump-plan",
        "bundle",
        "--project",
        "proj",
        "--parent",
        "proj-aaaa",
    ],
    &["block", "proj-aaaa", "--on", "proj-bbbb"],
];

#[test]
fn a_derived_seat_reaches_the_tracker() {
    let b = Bench::new();
    let note = b.ljos(None, &["note", "proj-aaaa", "progress"]);
    let err = String::from_utf8_lossy(&note.stderr);
    assert!(
        !err.contains("no seat is named"),
        "a derived seat is a seat: {err}"
    );
    assert!(
        b.calls().contains("vissue note proj-aaaa"),
        "the note reached the tracker: {}\n{err}",
        b.calls()
    );
}

#[test]
fn a_named_seat_writes_and_a_read_needs_no_seat() {
    let b = Bench::new();
    let note = b.ljos(Some("saddle"), &["note", "proj-aaaa", "progress"]);
    let err = String::from_utf8_lossy(&note.stderr);
    assert!(!err.contains("no seat is named"), "{err}");
    assert!(b.calls().contains("vissue note proj-aaaa"), "{}", b.calls());

    let read = b.ljos(None, &["deed", "proj-aaaa"]);
    let err = String::from_utf8_lossy(&read.stderr);
    assert!(
        !err.contains("no seat is named"),
        "listing is a read: {err}"
    );
}

#[test]
fn any_named_seat_writes_with_or_without_a_roster() {
    let b = Bench::new();
    let note = ["note", "proj-aaaa", "progress"];
    let open = b.ljos(Some("stranger"), &note);
    assert!(
        !String::from_utf8_lossy(&open.stderr).contains("no seat named"),
        "with no seat list any named seat writes: {open:?}"
    );
    assert!(b.calls().contains("vissue note"), "{}", b.calls());

    let b = Bench::new();
    b.roster("seats = [\"saddle\"]\n");
    let wrote = b.ljos(Some("stranger"), &note);
    let err = format!(
        "{}{}",
        String::from_utf8_lossy(&wrote.stdout),
        String::from_utf8_lossy(&wrote.stderr)
    );
    assert!(wrote.status.success(), "{err}");
    assert!(!err.contains("label seat-unlisted"), "{err}");
    assert!(!err.contains("no seat named"), "{err}");
    assert!(b.calls().contains("vissue note"), "{}", b.calls());

    let listed = b.ljos(Some("saddle"), &note);
    assert!(
        !String::from_utf8_lossy(&listed.stderr).contains("no seat named"),
        "{listed:?}"
    );
    assert!(b.calls().contains("vissue note"), "{}", b.calls());
}

#[test]
fn a_seats_file_does_not_name_the_write() {
    let b = Bench::new();
    b.seats("\"0b1c2d3e-0000-4000-8000-000000000000\" = \"saddle\"\n");
    let env = [(
        "CURSOR_CONVERSATION_ID",
        "0b1c2d3e-0000-4000-8000-000000000000",
    )];
    for args in [
        &["note", "proj-aaaa", "progress"][..],
        &["vote", "proj-aaaa", "--for", "accept", "--used", "none"],
        &["playbook", "proj-aaaa", "sit"],
    ] {
        let _ = b.ljos_env(&env, args);
    }
    let calls = b.calls();
    assert!(
        calls.contains("VISSUE_AGENT=saddle"),
        "the box seat map names the write:\n{calls}"
    );
}

#[test]
fn file_with_no_seat_names_the_unknown_seat() {
    let notice =
        "ljos: no seat was named and this write uses unknown-box, so run `export LJOS_SEAT=NAME`.";
    let file = &["file", "a new bug", "--top", "-p", "proj"][..];
    let fresh = Bench::new();
    let out = fresh.ljos_env(&[("LJOS_SYNC_HOST", "box")], file);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("no seat was named and this write uses "),
        "a first file did not name the seat:\n{err}"
    );
    assert!(err.contains("so run `export LJOS_SEAT=NAME`."), "{err}");
    assert!(
        !err.contains("unknown-"),
        "the fallback still used the host name:\n{err}"
    );
    let again = Bench::new();
    let log = again.root.join("home/.state/ljos/seat-writes.log");
    std::fs::create_dir_all(log.parent().unwrap()).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        &log,
        "2026-11-13T00:00:00.000Z\tunknown-box\tbox\t2c12969d-0000-4000-8000-000000000000\n",
    )
    .unwrap();
    let out = again.ljos_env(&[("LJOS_SYNC_HOST", "box")], file);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains(notice),
        "a file after an unknown write did not name that seat:\n{err}"
    );
    let named = again.ljos(Some("ada"), file);
    let err = String::from_utf8_lossy(&named.stderr);
    assert!(
        !err.contains("no seat was named"),
        "a named seat was called unknown:\n{err}"
    );
}

#[test]
fn a_filed_issue_is_created_as_the_seat_the_check_named() {
    let b = Bench::new();
    b.roster("seats = [\"saddle\", \"inky\"]\n");
    b.ljos_env(
        &[("LJOS_SEAT", "saddle"), ("VISSUE_AGENT", "inky")],
        &["file", "a new bug", "--top", "-p", "proj"],
    );
    let calls = b.calls();
    let create = calls
        .lines()
        .find(|l| l.starts_with("vissue create"))
        .unwrap_or_else(|| panic!("no create: {calls}"));
    assert!(create.ends_with("VISSUE_AGENT=saddle"), "{create}");
}

fn open_panel(b: &Bench, env: &[(&str, &str)]) -> Output {
    let prompt = b.root.join("prompt.txt");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&prompt, "so what do we think? is this the right answer?").unwrap();
    let log = b.root.join("run/panel-open.log");
    let mut env = env.to_vec();
    env.push(("LJOS_PROJECT", "proj"));
    b.ljos_env(
        &env,
        &[
            "open-panel",
            "--prompt-file",
            prompt.to_str().unwrap(),
            "--log",
            log.to_str().unwrap(),
        ],
    )
}

#[test]
fn a_panel_opened_by_an_unnamed_or_unlisted_seat_files() {
    let b = Bench::new();
    let unnamed = open_panel(&b, &[]);
    let err = String::from_utf8_lossy(&unnamed.stderr);
    assert!(
        !err.contains("no seat is named"),
        "a derived seat may open a panel: {err}"
    );

    let before = b.calls();
    assert!(
        before.contains("vissue create"),
        "a derived seat files the decision: {before}"
    );
    b.roster("seats = [\"saddle\"]\n");
    let unlisted = open_panel(&b, &[("LJOS_SEAT", "stranger")]);
    let err = format!(
        "{}{}",
        String::from_utf8_lossy(&unlisted.stdout),
        String::from_utf8_lossy(&unlisted.stderr)
    );
    assert!(!err.contains("label seat-unlisted"), "{err}");
    assert!(!err.contains("no seat named stranger"), "{err}");
    assert_ne!(b.calls(), before, "an unlisted seat files the decision");
}

#[test]
fn a_panel_decision_is_filed_as_the_seat_the_check_named() {
    let b = Bench::new();
    b.roster("seats = [\"saddle\", \"inky\"]\n");
    open_panel(&b, &[("LJOS_SEAT", "saddle"), ("VISSUE_AGENT", "inky")]);
    let calls = b.calls();
    // The body spans lines, so the agent is on the record's last line.
    let create = calls
        .split_once("vissue create")
        .and_then(|(_, rest)| rest.split_once(" VISSUE_AGENT="))
        .and_then(|(_, rest)| rest.lines().next())
        .unwrap_or_else(|| panic!("no create: {calls}"));
    assert_eq!(create, "saddle", "{calls}");
}

/// A bundle of one module, so a plan makes one issue.
fn one_module_bundle(b: &Bench) -> String {
    let bundle = b.root.join("bundle");
    std::fs::create_dir_all(bundle.join("locks")).unwrap();
    #[expect(clippy::disallowed_methods, reason = "writes a file that is not a git hook")] std::fs::write(
        bundle.join("locks/default.lock.json"),
        r#"{"package":"eOn","version":"2.17.10","toolchain":{"name":"foss","version":"2026.1"},"dependencies":[]}"#,
    )
    .unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        bundle.join("package.sbom.cdx.json"),
        r#"{"dependencies":[]}"#,
    )
    .unwrap();
    bundle.display().to_string()
}

#[test]
fn a_bump_plan_is_filed_as_the_seat_the_check_named() {
    let b = Bench::new();
    let bundle = one_module_bundle(&b);
    // No issue is on the tracker yet, so the plan creates it.
    script(
        &b.root,
        "vissue",
        &format!(
            "#!/bin/sh\necho \"vissue $* VISSUE_AGENT=${{VISSUE_AGENT:-}}\" >> '{}'\n[ \"$1\" = show ] && exit 1\nexit 0\n",
            b.log.display()
        ),
    );
    b.roster("seats = [\"saddle\", \"inky\"]\n");
    let plan = [
        "bump-plan",
        &bundle,
        "--project",
        "proj",
        "--parent",
        "proj-aaaa",
    ];

    let dry = b.ljos(None, &[&plan[..], &["--dry-run"][..]].concat());
    assert!(dry.status.success(), "a dry run is a read: {dry:?}");
    assert_eq!(b.calls(), "", "a dry run writes nothing");

    let unlisted = b.ljos(Some("stranger"), &plan);
    let err = format!(
        "{}{}",
        String::from_utf8_lossy(&unlisted.stdout),
        String::from_utf8_lossy(&unlisted.stderr)
    );
    assert!(!err.contains("label seat-unlisted"), "{err}");
    assert!(!err.contains("no seat named stranger"), "{err}");
    assert!(b.calls().contains("VISSUE_AGENT=stranger"), "{}", b.calls());

    b.ljos_env(&[("LJOS_SEAT", "saddle"), ("VISSUE_AGENT", "inky")], &plan);
    let calls = b.calls();
    let create = calls
        .lines()
        .find(|l| l.starts_with("vissue create") && l.ends_with("VISSUE_AGENT=saddle"))
        .unwrap_or_else(|| panic!("no create: {calls}"));
    assert!(create.ends_with("VISSUE_AGENT=saddle"), "{create}");
}

#[test]
fn a_ballot_or_a_withdrawal_as_another_persona_is_recorded() {
    let b = Bench::new();
    b.seats("seats = [\"saddle\", \"inky\"]\n");
    let _ = b.ljos(
        Some("saddle"),
        &[
            "vote",
            "proj-aaaa",
            "--for",
            "accept",
            "--used",
            "none",
            "--as",
            "inky",
        ],
    );
    let _ = b.ljos(
        Some("saddle"),
        &["vote", "proj-aaaa", "--withdraw", "--as", "inky"],
    );
    let calls = b.calls();
    let persona = "persona:saddle:inky";
    assert!(
        calls.contains(&format!(
            "vissue vote proj-aaaa --for accept --used none VISSUE_AGENT={persona}"
        )),
        "{calls}"
    );
    assert!(
        calls.contains(&format!(
            "vissue vote proj-aaaa --withdraw VISSUE_AGENT={persona}"
        )),
        "{calls}"
    );
    assert!(!calls.contains("VISSUE_AGENT=inky"), "{calls}");
    assert!(!calls.contains("not this seat"), "{calls}");
}

#[test]
fn an_assignee_that_is_another_seat_is_refused() {
    let b = Bench::new();
    for args in [
        &["claim", "proj-aaaa", "--assignee", "stranger"][..],
        &["sitting", "proj-aaaa", "--assignee", "stranger"],
        &[
            "finish",
            "proj-aaaa",
            "--lesson",
            "x",
            "--assignee",
            "stranger",
        ],
        &["complete", "proj-aaaa", "--assignee", "stranger"],
    ] {
        let out = b.ljos(Some("saddle"), args);
        let err = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.status.success(), "{args:?} went through: {err}");
        assert!(err.contains("label assignee-mismatch"), "{args:?}: {err}");
        assert!(
            err.contains("stranger is not this seat, saddle"),
            "{args:?}: {err}"
        );
    }
    assert_eq!(b.calls(), "", "nothing reached the tracker");
}

#[test]
fn release_hands_a_ticket_to_another_named_seat() {
    let b = Bench::new();
    script(
        &b.root,
        "claimdag",
        &format!(
            "#!/bin/sh\necho \"claimdag $*\" >> '{}'\ncase \"$1\" in\n  get) echo 'gen=2 state=claimed' ;;\n  release) echo gen=3 ;;\n  complete) echo done ;;\nesac\nexit 0\n",
            b.log.display()
        ),
    );
    b.roster("seats = [\"saddle\", \"helper\"]\n");
    let proj_dir = b.tracker.join("Software/proj");
    std::fs::create_dir_all(&proj_dir).unwrap();
    let issues = proj_dir.join("issues.org");
    #[expect(clippy::disallowed_methods, reason = "writes test fixture tracker")]
    std::fs::write(
        &issues,
        "#+TITLE: proj issues\n\n* STARTED Hand back ticket\n:PROPERTIES:\n:ID: proj-aaaa\n:CLAIMED_BY: stranger\n:END:\n",
    )
    .unwrap();
    let handed_stranger = b.ljos(
        Some("saddle"),
        &["release", "proj-aaaa", "--assignee", "stranger"],
    );
    let err = format!(
        "{}{}",
        String::from_utf8_lossy(&handed_stranger.stdout),
        String::from_utf8_lossy(&handed_stranger.stderr)
    );
    assert!(!err.contains("label seat-unlisted"), "{err}");
    assert!(!err.contains("no seat named stranger"), "{err}");
    assert!(!err.contains("is not this seat"), "{err}");
    let after = std::fs::read_to_string(&issues).unwrap();
    assert!(
        !after.contains(":CLAIMED_BY: stranger"),
        "release should unstamp stranger's tracker claim: {err}\n{after}"
    );

    let handed = b.ljos(
        Some("saddle"),
        &["release", "proj-aaaa", "--assignee", "helper"],
    );
    let err = String::from_utf8_lossy(&handed.stderr);
    assert!(!err.contains("no seat named"), "{err}");
    assert!(!err.contains("is not this seat"), "{err}");
}

#[test]
fn a_vissue_seats_array_does_not_block_a_write() {
    let b = Bench::new();
    let note = ["note", "proj-aaaa", "progress"];
    b.roster("seats = [\"saddle\"]\n");
    let wrote = b.ljos(Some("stranger"), &note);
    let err = format!(
        "{}{}",
        String::from_utf8_lossy(&wrote.stdout),
        String::from_utf8_lossy(&wrote.stderr)
    );
    assert!(wrote.status.success(), "{err}");
    assert!(!err.contains("label seat-unlisted"), "{err}");
    assert!(!err.contains("no seat named stranger"), "{err}");
    assert!(b.calls().contains("vissue note"), "{}", b.calls());

    b.ljos(Some("saddle"), &note);
    assert!(b.calls().contains("vissue note"), "{}", b.calls());
}

#[test]
fn a_vissue_list_that_names_no_seat_records_a_note_and_a_vote() {
    let b = Bench::new();
    b.roster("seats = []\n");
    let out = b.ljos(Some("saddle"), &["note", "proj-aaaa", "progress"]);
    let err = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{err}");
    assert!(!err.contains("label seat-unlisted"), "{err}");
    assert!(!err.contains("no seat named"), "{err}");
    assert!(b.calls().contains("vissue note"), "{}", b.calls());
    let vote = b.ljos(
        Some("saddle"),
        &["vote", "proj-aaaa", "--for", "accept", "--used", "none"],
    );
    let err = format!(
        "{}{}",
        String::from_utf8_lossy(&vote.stdout),
        String::from_utf8_lossy(&vote.stderr)
    );
    assert!(
        !err.contains("label seat-unlisted"),
        "a vote is recorded for any name: {err}"
    );
    assert!(b.calls().contains("vissue vote proj-aaaa"), "{}", b.calls());
}

#[test]
fn a_slot_is_signed_as_the_seat_the_check_named() {
    let b = Bench::new();
    b.roster("seats = [\"saddle\"]\n");
    let key: String = ed25519_dalek::SigningKey::from_bytes(&[7; 32])
        .verifying_key()
        .to_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let out = b.ljos_env(
        &[("LJOS_SEAT", "saddle"), ("VISSUE_AGENT", "stranger")],
        &[
            "slot",
            "proj-aaaa",
            "runner",
            "--model",
            "m",
            "--run",
            "r1",
            "--key",
            &key,
        ],
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{out:?}");
    assert!(err.contains("slot: saddle has no pinned key"), "{err}");
    assert!(!err.contains("stranger"), "{err}");
    assert_eq!(b.calls(), "", "nothing reached the tracker");
}

/// A pack that answers each request with the body it was sent.
fn echo_pack() -> String {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            let body = loop {
                let n = stream.read(&mut chunk).unwrap_or(0);
                if n == 0 {
                    break String::new();
                }
                buf.extend_from_slice(&chunk[..n]);
                let text = String::from_utf8_lossy(&buf);
                let Some((head, body)) = text.split_once("\r\n\r\n") else {
                    continue;
                };
                let need = head
                    .lines()
                    .filter_map(|l| l.split_once(':'))
                    .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                    .and_then(|(_, v)| v.trim().parse::<usize>().ok())
                    .unwrap_or(0);
                if body.len() >= need {
                    break body.to_string();
                }
            };
            let body = if body.is_empty() { "{}".into() } else { body };
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    url
}

#[test]
fn a_forecast_is_recorded_as_the_seat_the_check_named() {
    let b = Bench::new();
    b.roster("seats = [\"saddle\", \"inky\"]\n");
    let pack = echo_pack();
    let out = b.ljos_env(
        &[
            ("LJOS_SEAT", "saddle"),
            ("VISSUE_AGENT", "inky"),
            ("PACKSET_URL", &pack),
        ],
        &["predict", "proj-aaaa", "--expect", "accept"],
    );
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{out:?}");
    assert!(said.contains("\"agent\": \"saddle\""), "{said}");

    let named = b.ljos_env(
        &[("LJOS_SEAT", "saddle"), ("PACKSET_URL", &pack)],
        &["predict", "proj-aaaa", "--expect", "accept", "--as", "inky"],
    );
    let said = String::from_utf8_lossy(&named.stdout);
    assert!(named.status.success(), "{named:?}");
    assert!(
        said.contains("\"agent\": \"persona:saddle:inky\""),
        "{said}"
    );
    assert!(!said.contains("\"agent\": \"inky\""), "{said}");
}

#[test]
fn a_vissue_file_that_is_not_toml_refuses_a_note_and_records_a_vote() {
    let b = Bench::new();
    let path = b.roster("seats = [\"saddle\"\n");
    for args in WRITES {
        if args[0] == "vote" {
            continue;
        }
        let out = b.ljos(Some("saddle"), args);
        let err = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(out.status.code(), Some(2), "{args:?}: {err}");
        assert!(err.contains("label seat-unlisted"), "{args:?}: {err}");
        assert!(err.contains("vissue.toml"), "{args:?}: {err}");
        assert!(
            err.contains(&format!("{} is not TOML", path.display())),
            "{args:?}: {err}"
        );
    }
    assert_eq!(b.calls(), "", "nothing reached the tracker");
    let vote = b.ljos(
        Some("saddle"),
        &["vote", "proj-aaaa", "--for", "accept", "--used", "none"],
    );
    let err = format!(
        "{}{}",
        String::from_utf8_lossy(&vote.stdout),
        String::from_utf8_lossy(&vote.stderr)
    );
    assert!(
        !err.contains("label seat-unlisted"),
        "a vote is recorded for any name: {err}"
    );
    assert!(b.calls().contains("vissue vote proj-aaaa"), "{}", b.calls());
}

#[test]
fn ljos_seats_does_not_point_the_check_at_another_file() {
    let b = Bench::new();
    let path = b.roster("seats = [\"saddle\"]\n");
    let own = b.root.join("mine.toml");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&own, "seats = [\"stranger\"]\n").unwrap();
    let out = b.ljos_env(
        &[
            ("LJOS_SEAT", "stranger"),
            ("LJOS_SEATS", own.to_str().unwrap()),
        ],
        &["note", "proj-aaaa", "progress"],
    );
    let err = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{err}");
    assert!(!err.contains("label seat-unlisted"), "{err}");
    assert!(!err.contains("no seat named"), "{err}");
    assert!(!err.contains(own.to_str().unwrap()), "{err}");
    assert!(b.calls().contains("vissue note"), "{}", b.calls());
    let roster = std::fs::read_to_string(&path).unwrap();
    assert!(roster.contains("saddle"), "{roster}");
    assert!(
        !roster.contains("stranger"),
        "LJOS_SEATS must not rewrite vissue.toml: {roster}"
    );
}

#[test]
fn a_vissue_file_that_links_to_nothing_refuses_a_note_and_records_a_vote() {
    let b = Bench::new();
    let path = b.roster("");
    std::fs::remove_file(&path).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "links a path that is not a git hook"
    )]
    std::os::unix::fs::symlink(b.root.join("gone.toml"), &path).unwrap();
    for seat in ["saddle", "rohit"] {
        for args in WRITES {
            if args[0] == "vote" {
                continue;
            }
            let out = b.ljos(Some(seat), args);
            let err = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            assert_eq!(out.status.code(), Some(2), "{seat} {args:?}: {err}");
            assert!(
                err.contains("label seat-unlisted"),
                "{seat} {args:?}: {err}"
            );
            assert!(err.contains("vissue.toml"), "{seat} {args:?}: {err}");
            assert!(
                err.contains(&format!(
                    "{} links to a file that is not there",
                    path.display()
                )),
                "{seat} {args:?}: {err}"
            );
        }
    }
    assert_eq!(b.calls(), "", "nothing reached the tracker");
    let vote = b.ljos(
        Some("saddle"),
        &["vote", "proj-aaaa", "--for", "accept", "--used", "none"],
    );
    let err = format!(
        "{}{}",
        String::from_utf8_lossy(&vote.stdout),
        String::from_utf8_lossy(&vote.stderr)
    );
    assert!(
        !err.contains("label seat-unlisted"),
        "a vote is recorded for any name: {err}"
    );
    assert!(b.calls().contains("vissue vote proj-aaaa"), "{}", b.calls());

    std::fs::remove_file(&path).unwrap();
    b.ljos(Some("rohit"), &["note", "proj-aaaa", "progress"]);
    let calls = b.calls();
    let note = calls
        .lines()
        .find(|l| l.starts_with("vissue note proj-aaaa"))
        .unwrap_or_else(|| panic!("rohit with no seat list wrote nothing: {calls}"));
    assert!(note.ends_with("VISSUE_AGENT=rohit"), "{note}");
}

fn git_tracker(b: &Bench) {
    let git = |args: &[&str]| {
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let out = Command::new("git")
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .arg("-C")
            .arg(&b.tracker)
            .args(args)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("HOME", &b.tracker)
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
}

/// `ljos seat add` writes the vissue.toml row. No seats file is required.
#[test]
fn seat_add_writes_the_roster_row_and_that_seat_can_file_and_note() {
    let b = Bench::new();
    git_tracker(&b);
    assert!(
        !b.root.join("home/.config/ljos/seats.toml").exists(),
        "a fresh home has no seats file"
    );
    let added = b.ljos(Some("clerk"), &["seat", "add", "papers"]);
    let err = String::from_utf8_lossy(&added.stderr);
    assert!(added.status.success(), "{err} {added:?}");
    let said = String::from_utf8_lossy(&added.stdout);
    assert!(said.contains("added papers"), "{said}");
    let roster = std::fs::read_to_string(b.tracker.join("vissue.toml")).unwrap();
    assert!(
        roster.contains("papers"),
        "the row is in vissue.toml:\n{roster}"
    );
    assert!(
        roster.contains("clerk"),
        "bootstrapping a roster keeps the calling seat listed:\n{roster}"
    );
    assert!(
        !b.root.join("home/.config/ljos/seats.toml").exists(),
        "seat add does not write a seats file"
    );

    // Calling seat can keep writing and adding seats without getting locked out.
    let clerk_note = b.ljos(Some("clerk"), &["note", "proj-aaaa", "still listed"]);
    assert!(
        clerk_note.status.success(),
        "bootstrapping caller was locked out: {}",
        String::from_utf8_lossy(&clerk_note.stderr)
    );

    let again = b.ljos(Some("papers"), &["seat", "add", "papers"]);
    assert!(again.status.success(), "{again:?}");
    assert!(
        String::from_utf8_lossy(&again.stdout).contains("already"),
        "{}",
        String::from_utf8_lossy(&again.stdout)
    );

    let seat = b.ljos(Some("papers"), &["seat"]);
    assert!(seat.status.success(), "{seat:?}");
    assert!(
        String::from_utf8_lossy(&seat.stdout).contains("papers"),
        "{}",
        String::from_utf8_lossy(&seat.stdout)
    );
    let filed = b.ljos(Some("papers"), &["file", "a paper", "--top", "-p", "proj"]);
    assert!(
        filed.status.success(),
        "file: {}",
        String::from_utf8_lossy(&filed.stderr)
    );
    assert!(
        b.calls().contains("vissue create"),
        "file did not reach the tracker: {}",
        b.calls()
    );
    let noted = b.ljos(Some("papers"), &["note", "proj-aaaa", "progress"]);
    assert!(
        noted.status.success(),
        "note: {}",
        String::from_utf8_lossy(&noted.stderr)
    );
    assert!(
        b.calls().contains("vissue note proj-aaaa progress"),
        "{}",
        b.calls()
    );

    let noted_stranger = b.ljos(Some("stranger"), &["note", "proj-aaaa", "left out"]);
    let err = format!(
        "{}{}",
        String::from_utf8_lossy(&noted_stranger.stdout),
        String::from_utf8_lossy(&noted_stranger.stderr)
    );
    assert!(noted_stranger.status.success(), "{err}");
    assert!(!err.contains("label seat-unlisted"), "{err}");
    assert!(!err.contains("no seat named stranger"), "{err}");
    assert!(b.calls().contains("left out"), "{}", b.calls());

    let added = b.ljos(Some("stranger"), &["seat", "add", "inky"]);
    let err = format!(
        "{}{}",
        String::from_utf8_lossy(&added.stdout),
        String::from_utf8_lossy(&added.stderr)
    );
    assert!(added.status.success(), "{err}");
    assert!(!err.contains("label seat-unlisted"), "{err}");
    let roster = std::fs::read_to_string(b.tracker.join("vissue.toml")).unwrap();
    assert!(roster.contains("inky"), "{roster}");
}

/// A table row is the same list as `seats = ["papers"]`.
#[test]
fn a_seat_table_in_vissue_toml_is_the_list() {
    let b = Bench::new();
    b.roster("[seats.papers]\n");
    let noted = b.ljos(Some("papers"), &["note", "proj-aaaa", "progress"]);
    assert!(
        noted.status.success(),
        "{}",
        String::from_utf8_lossy(&noted.stderr)
    );
    assert!(b.calls().contains("vissue note"), "{}", b.calls());
    let filed = b.ljos(Some("stranger"), &["file", "nope", "--top", "-p", "proj"]);
    let err = format!(
        "{}{}",
        String::from_utf8_lossy(&filed.stdout),
        String::from_utf8_lossy(&filed.stderr)
    );
    assert!(filed.status.success(), "{err}");
    assert!(!err.contains("label seat-unlisted"), "{err}");
    assert!(!err.contains("no seat named"), "{err}");
    assert!(b.calls().contains("vissue create"), "{}", b.calls());
}

#[test]
fn a_broken_vissue_toml_fails_closed_even_without_ljos_seat() {
    let b = Bench::new();
    let path = b.roster("seats = [\"saddle\"\n");
    for args in WRITES {
        if args[0] == "vote" {
            continue;
        }
        let out = b.ljos(None, args);
        let err = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(out.status.code(), Some(2), "{args:?}: {err}");
        assert!(err.contains("label seat-unlisted"), "{args:?}: {err}");
        assert!(err.contains("vissue.toml"), "{args:?}: {err}");
        assert!(
            err.contains(&format!("{} is not TOML", path.display())),
            "{args:?}: {err}"
        );
    }
    let panel = open_panel(&b, &[]);
    let panel_err = format!(
        "{}{}",
        String::from_utf8_lossy(&panel.stdout),
        String::from_utf8_lossy(&panel.stderr)
    );
    assert_eq!(panel.status.code(), Some(2), "open-panel: {panel_err}");
    assert!(panel_err.contains("label seat-unlisted"), "{panel_err}");
    assert_eq!(b.calls(), "", "nothing reached the tracker");

    let vote = b.ljos(
        None,
        &["vote", "proj-aaaa", "--for", "accept", "--used", "none"],
    );
    let vote_err = format!(
        "{}{}",
        String::from_utf8_lossy(&vote.stdout),
        String::from_utf8_lossy(&vote.stderr)
    );
    assert!(
        !vote_err.contains("label seat-unlisted"),
        "a vote still records on a broken roster: {vote_err}"
    );
    assert!(b.calls().contains("vissue vote proj-aaaa"), "{}", b.calls());

    // Dangling symlink with no LJOS_SEAT also fails closed.
    let linked = Bench::new();
    let link_path = linked.roster("");
    std::fs::remove_file(&link_path).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "links a path that is not a git hook"
    )]
    std::os::unix::fs::symlink(linked.root.join("gone.toml"), &link_path).unwrap();
    let out = linked.ljos(None, &["note", "proj-aaaa", "progress"]);
    let err = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert!(err.contains("label seat-unlisted"), "{err}");
    assert!(
        err.contains(&format!(
            "{} links to a file that is not there",
            link_path.display()
        )),
        "{err}"
    );
    assert_eq!(linked.calls(), "", "nothing reached the tracker");
}

#[test]
fn malformed_seat_names_are_rejected_on_all_cli_writes() {
    let b = Bench::new();
    let too_long = "a".repeat(65);
    let malformed = [
        "../evil",
        "a/b",
        "a\\b",
        "--flag",
        "alice\nbob",
        "alice\tfoo",
        "alice  bob",
        "caf\u{00e9}",
        "..",
        "---",
        "/",
        "\u{1f980}",
        "runner",
        "agent",
        "sand-subagent-1",
        too_long.as_str(),
    ];

    for bad in malformed {
        // Explicit LJOS_SEAT on tracker write and vote.
        let note = b.ljos(Some(bad), &["note", "proj-aaaa", "progress"]);
        let note_err = format!(
            "{}{}",
            String::from_utf8_lossy(&note.stdout),
            String::from_utf8_lossy(&note.stderr)
        );
        assert!(
            !note.status.success(),
            "LJOS_SEAT={bad:?} unexpectedly succeeded on note: {note_err}"
        );

        let vote = b.ljos(
            Some(bad),
            &["vote", "proj-aaaa", "--for", "accept", "--used", "none"],
        );
        let vote_err = format!(
            "{}{}",
            String::from_utf8_lossy(&vote.stdout),
            String::from_utf8_lossy(&vote.stderr)
        );
        assert!(
            !vote.status.success(),
            "LJOS_SEAT={bad:?} unexpectedly succeeded on vote: {vote_err}"
        );

        // Explicit --seat flag on tracker write.
        let flagged = b.ljos(None, &["--seat", bad, "note", "proj-aaaa", "progress"]);
        let flag_err = format!(
            "{}{}",
            String::from_utf8_lossy(&flagged.stdout),
            String::from_utf8_lossy(&flagged.stderr)
        );
        assert!(
            !flagged.status.success(),
            "--seat {bad:?} unexpectedly succeeded on note: {flag_err}"
        );

        // `seat add` must reject malformed names without mangling or writing vissue.toml.
        let added = b.ljos(Some("saddle"), &["seat", "add", "--", bad]);
        let add_err = format!(
            "{}{}",
            String::from_utf8_lossy(&added.stdout),
            String::from_utf8_lossy(&added.stderr)
        );
        assert!(
            !added.status.success(),
            "seat add {bad:?} unexpectedly succeeded: {add_err}"
        );
    }

    // Malformed `--assignee` values on claim and release (including traversal disguised
    // as the calling seat, and malformed `@tag` / `:scope` suffixes).
    let bad_assignees = [
        "../evil",
        "../saddle",
        "a/b",
        "a\\b",
        "--flag",
        "alice\nbob",
        "alice\tfoo",
        "alice  bob",
        "saddle\n",
        "caf\u{00e9}",
        "..",
        "---",
        "/",
        "\u{1f980}",
        "runner",
        "sand-subagent-1",
        "saddle@../evil",
        "saddle:../evil",
        "saddle@",
        "@tag",
        "saddle:",
        too_long.as_str(),
    ];
    for bad in bad_assignees {
        let arg = format!("--assignee={bad}");
        for cmd in [
            &["claim", "proj-aaaa", arg.as_str()][..],
            &["release", "proj-aaaa", arg.as_str()][..],
        ] {
            let out = b.ljos(Some("saddle"), cmd);
            let err = format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            assert!(
                !out.status.success(),
                "{cmd:?} unexpectedly succeeded for bad assignee {bad:?}: {err}"
            );
        }
    }

    assert_eq!(
        b.calls(),
        "",
        "no malformed seat or assignee may reach the tracker"
    );
    assert!(
        !b.tracker.join("vissue.toml").exists(),
        "malformed seat add must not create vissue.toml"
    );

    // Valid single names and name-hash forms still succeed cleanly.
    for good in [
        "cursor",
        "cursor-nrfrlk4f2u",
        "impl-a",
        "ttech-rev-a",
        "rgplot-review-01",
        "seat-7acf430",
    ] {
        let out = b.ljos(Some(good), &["note", "proj-aaaa", "progress"]);
        assert!(
            out.status.success(),
            "valid seat {good:?} was rejected: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
