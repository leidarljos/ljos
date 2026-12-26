//! One line on stderr for the failures a person hits, and the command that fixes it.
//!
//! Exit 2 is a bad invocation. Exit 1 is a runtime failure. Exit 75 is a
//! writer that a later run can reach. The operating system's words come
//! from `from_raw_os_error`, so the line is the same on macOS.

ljos_test_boot::harness!();

#[path = "common/tools.rs"]
mod tools;

use std::path::PathBuf;
use std::process::{Command, Output};

struct Home {
    root: PathBuf,
}

impl Home {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap().keep();
        for sub in [
            "home/.config/ljos",
            "home/.local/state/ljos",
            "home/.local/share",
            "run",
            "work",
            "tracker/Software/demo",
        ] {
            std::fs::create_dir_all(root.join(sub)).unwrap();
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(root.join("tracker/vissue.toml"), "prefix = \"Software\"\n").unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            root.join("tracker/Software/demo/issues.org"),
            "\
#+TITLE: demo
#+VISSUE: 1
#+CATEGORY: demo
#+TODO: TODO STARTED | DONE CANCELLED

* TODO [#B] Fire the kiln
:PROPERTIES:
:ID:         demo-kiln
:CREATED:    [2026-06-01 Mon]
:END:

* TODO [#B] Glaze the tile
:PROPERTIES:
:ID:         demo-tile
:CREATED:    [2026-06-01 Mon]
:END:
",
        )
        .unwrap();
        Self { root }
    }

    fn write_issues(&self, body: &str) {
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(self.root.join("tracker/Software/demo/issues.org"), body).unwrap();
    }

    fn run(&self, args: &[&str], extra: &[(&str, &str)]) -> Output {
        let home = self.root.join("home");
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ljos"));
        cmd.args(args)
            .current_dir(self.root.join("work"))
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_DATA_HOME", home.join(".local/share"))
            .env("XDG_STATE_HOME", home.join(".local/state"))
            .env("XDG_RUNTIME_DIR", self.root.join("run"))
            .env("TMPDIR", &self.root)
            .env("VISSUE_ROOT", self.root.join("tracker"))
            .env("VISSUE_NO_ROUTE", "1")
            .env("LJOS_TRACKER_GIT", "off")
            .env("LJOS_HOOKD", "off")
            .env("LJOS_OFF", "1")
            .env("PACKSET_URL", "off")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("LANG", "C.UTF-8")
            .stdin(std::process::Stdio::null());
        for (key, value) in extra {
            cmd.env(key, value);
        }
        cmd.output().unwrap()
    }
}

fn text(out: &Output) -> String {
    format!(
        "status {:?}\nstdout:\n{}\nstderr:\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn one_line(bytes: &[u8]) -> String {
    let lines: Vec<_> = String::from_utf8_lossy(bytes)
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(str::to_string)
        .collect();
    assert_eq!(lines.len(), 1, "{lines:?}");
    lines.into_iter().next().unwrap()
}

/// The placeholder on the first `Arguments:` line of `ljos help VERB`.
/// Clap prints `<TEXT>...` or `[TEXT]...`. Both come back as `<TEXT>`.
fn help_word(home: &Home, verb: &str) -> String {
    let out = home.run(&["help", verb], &[("LJOS_SEAT", "alice")]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    let Some(index) = lines.iter().position(|line| line.trim() == "Arguments:") else {
        panic!("ljos help {verb} has no Arguments line\n{stdout}");
    };
    let Some(raw) = lines.get(index + 1) else {
        panic!("ljos help {verb} ends at Arguments\n{stdout}");
    };
    let trimmed = raw.trim();
    let head = trimmed
        .split_once("  ")
        .map(|(head, _)| head)
        .unwrap_or(trimmed);
    let head = head.strip_suffix("...").unwrap_or(head);
    let inner = head
        .strip_prefix('<')
        .or_else(|| head.strip_prefix('['))
        .unwrap_or(head);
    let inner = inner
        .strip_suffix('>')
        .or_else(|| inner.strip_suffix(']'))
        .unwrap_or(inner);
    format!("<{inner}>")
}

fn os_words(code: i32) -> String {
    let text = std::io::Error::from_raw_os_error(code).to_string();
    match text.rfind(" (os error ") {
        Some(at) if text.ends_with(')') => text[..at].to_string(),
        _ => text,
    }
}

#[test]
fn a_turned_off_pack_names_unset_and_exits_1() {
    let home = Home::new();
    let out = home.run(
        &["remember", "The kiln fires at dusk."],
        &[("LJOS_SEAT", "alice")],
    );
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert_eq!(
        one_line(&out.stderr),
        "this seat has packs turned off (PACKSET_URL=off); 1 lesson is queued. Run `unset PACKSET_URL` to send it."
    );
    assert!(!said.contains("Caused by"), "{said}");
    assert!(out.stdout.is_empty(), "{said}");
}

#[test]
fn a_slow_writer_names_search_and_exits_75() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let _held = listener;
        std::thread::sleep(std::time::Duration::from_secs(8));
    });
    let home = Home::new();
    let url = format!("http://127.0.0.1:{port}");
    let out = home.run(
        &["remember", "The kiln fires at dusk."],
        &[
            ("LJOS_SEAT", "alice"),
            ("PACKSET_URL", &url),
            ("PACKSET_AUTH", "off"),
            ("PACKSET_TIMEOUT_MS", "300"),
        ],
    );
    let said = text(&out);
    assert!(out.status.success(), "{said}");
    assert_eq!(
        one_line(&out.stdout),
        "Memory busy: queued 1 write, it will be saved on a later call."
    );
    assert!(out.stderr.is_empty(), "{said}");
}

#[test]
fn a_missing_tracker_program_names_the_install_and_exits_1() {
    let home = Home::new();
    let out = home.run(&["note", "demo-kiln", "hello"], &[("LJOS_SEAT", "alice")]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert_eq!(
        one_line(&out.stderr),
        format!(
            "vissue is not on PATH. Install it with `{}`.",
            ljos_cli::RELEASE_INSTALL_COMMAND
        )
    );
}

#[test]
fn conflicts_names_the_missing_landscape_program_and_its_source() {
    let home = Home::new();
    let out = home.run(&["conflicts"], &[]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert_eq!(
        one_line(&out.stderr),
        "conflicts: `landscape` was not found on PATH; install it from https://github.com/leidarljos/landscape"
    );
}

#[test]
fn a_missing_claim_program_names_the_install_and_exits_1() {
    let home = Home::new();
    // A TODO ticket that nobody has claimed stops before the claim graph.
    // A claimed sitting still has to name a missing claimdag.
    home.write_issues(
        "\
#+TITLE: demo
#+VISSUE: 1
#+CATEGORY: demo
#+TODO: TODO STARTED | DONE CANCELLED

* STARTED [#B] Fire the kiln
:PROPERTIES:
:ID:         demo-kiln
:CLAIMED_BY: alice
:CREATED:    [2026-06-01 Mon]
:END:
",
    );
    let out = home.run(&["finish", "demo-kiln"], &[("LJOS_SEAT", "alice")]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert_eq!(
        one_line(&out.stderr),
        format!(
            "claimdag is not on PATH. Install it with `{}`.",
            ljos_cli::RELEASE_INSTALL_COMMAND
        )
    );
}

#[test]
fn an_unknown_ticket_on_tracker_verbs_names_ready_and_exits_1() {
    let home = Home::new();
    let bag = home.root.join("bag");
    let bag_str = bag.to_string_lossy().into_owned();
    let ready = "issue demo-gone not found. `ljos ready` lists the open tickets.";
    let search = "issue demo-gone not found. `ljos search` finds a ticket.";
    let cases: [(&[&str], &str); 16] = [
        (&["sitting", "demo-gone"], search),
        (&["timeline", "demo-gone"], ready),
        (&["claim", "demo-gone"], ready),
        (&["release", "demo-gone"], ready),
        (&["complete", "demo-gone"], ready),
        (&["playbook", "demo-gone", "sit"], ready),
        (&["note", "demo-gone", "still cold"], ready),
        (
            &["vote", "demo-gone", "--for", "keep", "--used", "none"],
            ready,
        ),
        (&["consensus", "demo-gone"], ready),
        (&["deed", "demo-gone"], ready),
        (&["options", "demo-gone", "keep,drop"], ready),
        (&["block", "demo-gone", "demo-kiln"], ready),
        (&["withdraw", "demo-gone"], ready),
        (&["learn", "demo-gone", "--outcome", "keep"], ready),
        (
            &["handover", "--out", &bag_str, "--issue", "demo-gone"],
            ready,
        ),
        (&["predict", "demo-gone", "--expect", "keep"], ready),
    ];
    for (args, want) in cases {
        let out = home.run(args, &[("LJOS_SEAT", "alice")]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(1), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(one_line(&out.stderr), want, "{args:?}\n{said}");
    }
    let prefix = home.run(&["claim", "demo-ki"], &[("LJOS_SEAT", "alice")]);
    let said = text(&prefix);
    assert_eq!(prefix.status.code(), Some(1), "{said}");
    assert!(prefix.stdout.is_empty(), "{said}");
    assert_eq!(
        one_line(&prefix.stderr),
        "issue demo-ki not found, and the closest is demo-kiln, so run `ljos show demo-kiln`."
    );
}

#[test]
fn a_mistyped_ticket_id_names_the_closest_ticket_on_show_note_and_finish() {
    let home = Home::new();
    for args in [
        &["show", "demo-kln"][..],
        &["note", "demo-kln", "left a note"][..],
        &["finish", "demo-kln"][..],
    ] {
        let out = home.run(args, &[("LJOS_SEAT", "alice")]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(1), "{args:?}\n{said}");
        assert_eq!(
            one_line(&out.stderr),
            "issue demo-kln not found, and the closest is demo-kiln, so run `ljos show demo-kiln`.",
            "{args:?}\n{said}"
        );
    }
}

#[test]
fn missing_arguments_on_nested_commands_and_empty_prefer_or_policy_name_their_help() {
    let home = Home::new();
    let cases: [(&[&str], &str); 14] = [
        (
            &["reply"],
            "reply needs <ID>, <TEXT>. `ljos reply --help` lists what to pass.",
        ),
        (
            &["accept"],
            "accept needs <IDS>. `ljos accept --help` lists what to pass.",
        ),
        (
            &["evidence"],
            "evidence needs <ARGS>. `ljos evidence --help` lists what to pass.",
        ),
        (
            &["seat", "add"],
            "seat add needs <NAME>. `ljos seat add --help` lists what to pass.",
        ),
        (
            &["seat", "grant"],
            "seat grant needs --quote <QUOTE>, --at <AT>, --via <VIA>, <SEAT>, <SPEC>. `ljos seat grant --help` lists what to pass.",
        ),
        (
            &["memory", "export"],
            "memory export needs --out <OUT>. `ljos memory export --help` lists what to pass.",
        ),
        (
            &["memory", "import"],
            "memory import needs <PATH>. `ljos memory import --help` lists what to pass.",
        ),
        (
            &["proposals", "amend"],
            "proposals amend needs --text <TEXT>, <ID>. `ljos proposals amend --help` lists what to pass.",
        ),
        (
            &["record", "check"],
            "record check needs <DIR>. `ljos record check --help` lists what to pass.",
        ),
        (
            &["mesh", "pull"],
            "mesh pull needs --seat <SEAT>, --from <DIR>. `ljos mesh pull --help` lists what to pass.",
        ),
        (
            &["mesh", "push"],
            "mesh push needs --seat <SEAT>, --to <DIR>. `ljos mesh push --help` lists what to pass.",
        ),
        (
            &["prefer"],
            "prefer: the text is empty, so run `ljos prefer \"TEXT\"`.",
        ),
        (
            &["prefer", "--user"],
            "prefer: the text is empty, so run `ljos prefer --user --why REASON \"TEXT\"`.",
        ),
        (
            &["policy"],
            "policy: pass the command to check, so run `ljos policy -- git push --force`.",
        ),
    ];
    for (args, want) in cases {
        let out = home.run(args, &[("LJOS_SEAT", "alice")]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(one_line(&out.stderr), want, "{args:?}\n{said}");
    }
    for verb in ["note", "send"] {
        let word = help_word(&home, verb);
        let want = format!("{verb} needs {word}. `ljos {verb} --help` lists what to pass.");
        let out = home.run(&[verb], &[("LJOS_SEAT", "alice")]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{verb}\n{said}");
        assert!(out.stdout.is_empty(), "{verb}\n{said}");
        let line = one_line(&out.stderr);
        assert!(!line.contains("WORDS"), "{verb}\n{said}");
        if verb == "send" {
            assert!(!line.contains("--group"), "{verb}\n{said}");
        }
        assert_eq!(line, want, "{verb}\n{said}");
    }
}

#[test]
fn a_note_with_no_sitting_names_sit() {
    let home = Home::new();
    let out = home.run(&["note", "the glaze crawled"], &[("LJOS_SEAT", "alice")]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(out.stdout.is_empty(), "{said}");
    assert_eq!(one_line(&out.stderr), ljos_cli::NO_OPEN_SITTING);
}

/// An id with no text, or only spaces, names the command to run and exits
/// 2, as an empty `remember` does. The id is a default mint, so no tracker
/// is asked.
#[test]
fn a_note_with_an_id_and_no_text_names_the_command() {
    let home = Home::new();
    for args in [
        &["note", "demo-kiln"][..],
        &["note", "demo-kiln", ""][..],
        &["note", "demo-kiln", "", ""][..],
        &["note", "demo-kiln", " \t "][..],
    ] {
        let out = home.run(args, &[("LJOS_SEAT", "alice")]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(
            one_line(&out.stderr),
            "note: the text is empty, so run `ljos note demo-kiln \"TEXT\"`.",
            "{args:?}\n{said}"
        );
    }
}

/// A seat or a message id with no text, or only spaces, names the command
/// to run and exits 2, as an empty note does.
#[test]
fn a_send_or_reply_with_no_text_names_the_command() {
    let home = Home::new();
    let send = "send: the text is empty, so run `ljos send bob \"TEXT\"`.";
    let group = "send: the text is empty, so run `ljos send --group crew \"TEXT\"`.";
    let reply = "reply: the text is empty, so run `ljos reply 1 \"TEXT\"`.";
    for (args, line) in [
        (&["send", "bob"][..], send),
        (&["send", "bob", ""][..], send),
        (&["send", "bob", "", ""][..], send),
        (&["send", "bob", " \t "][..], send),
        (&["send", "--group", "crew", ""][..], group),
        (&["send", "--group", "crew", " "][..], group),
        (&["send", "--group", "crew"][..], group),
        (&["send", "--group=crew"][..], group),
        (&["send", "--interrupt", "--group", "crew"][..], group),
        (&["reply", "1", ""][..], reply),
        (&["reply", "1", " \t "][..], reply),
    ] {
        let out = home.run(args, &[("LJOS_SEAT", "alice")]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(one_line(&out.stderr), line, "{args:?}\n{said}");
    }
}

#[test]
fn a_bad_limit_names_help_and_exits_2() {
    let home = Home::new();
    let out = home.run(
        &["search", "--limit", "nope", "kiln"],
        &[("LJOS_SEAT", "alice")],
    );
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert_eq!(
        one_line(&out.stderr),
        "search: --limit does not accept that value. The values it takes are in `ljos search --help`."
    );
}

#[test]
fn a_missing_since_names_help_and_exits_2() {
    let home = Home::new();
    let out = home.run(&["usage"], &[]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert_eq!(
        one_line(&out.stderr),
        "usage needs a start day. Pass it as `ljos usage --since YYYY-MM-DD`."
    );
}

#[test]
fn a_bad_day_names_the_flag_and_exits_2() {
    let home = Home::new();
    let out = home.run(
        &[
            "remember",
            "--valid-from",
            "yesterday",
            "The kiln fires at dusk.",
        ],
        &[("LJOS_SEAT", "alice")],
    );
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert_eq!(
        one_line(&out.stderr),
        "remember: --valid-from takes a day written YYYY-MM-DD, not yesterday."
    );
}

#[test]
fn a_bad_exit_kind_names_the_command_and_exits_2() {
    let home = Home::new();
    let out = home.run(
        &[
            "supervise",
            "demo",
            "--harness",
            "shell",
            "--exit",
            "banana",
            "--at",
            "1",
        ],
        &[],
    );
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert_eq!(
        one_line(&out.stderr),
        "supervise: --exit takes clean or crash, not banana."
    );
}

#[test]
fn a_failed_upgrade_download_names_the_retry() {
    let why = "https://api.github.com/repos/leidarljos/ljos/releases/latest: status code 403";
    assert_eq!(
        ljos_cli::upgrade::unreachable_release("ljos", why),
        format!(
            "could not reach the ljos release ({why}). Check the network, then run `ljos upgrade`."
        )
    );
}

#[test]
fn a_read_only_store_names_doctor_and_exits_1() {
    let home = Home::new();
    let config = home.root.join("home/.config");
    ljos_cli::change_mode(&config, 0o555).unwrap();
    ljos_cli::change_mode(config.join("ljos"), 0o555).unwrap();
    let out = home.run(
        &[
            "prefer",
            "--user",
            "--why",
            "because",
            "Keep the glaze thin.",
        ],
        &[("LJOS_SEAT", "alice")],
    );

    let _open = ljos_cli::change_mode(&config, 0o755);

    let _open = ljos_cli::change_mode(config.join("ljos"), 0o755);
    let said = text(&out);
    let words = os_words(libc::EACCES);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert_eq!(
        one_line(&out.stderr),
        format!("The store is not writable ({words}). `ljos doctor` names the directory to fix.")
    );
    assert!(!said.contains("os error"), "{said}");
}

#[test]
fn a_full_disk_names_the_command_again() {
    let again = "ljos remember TEXT";
    let err = anyhow::Error::from(std::io::Error::from_raw_os_error(libc::ENOSPC));
    let line = ljos_cli::user_fault_for(&err, again);
    let words = os_words(libc::ENOSPC);
    assert_eq!(
        line,
        format!("The disk is full ({words}). Free some space, then run `{again}` again.")
    );
    assert!(!line.contains("os error"));
    assert!(!line.contains('\n'));
    let quota = anyhow::Error::from(std::io::Error::from_raw_os_error(libc::EDQUOT));
    let line = ljos_cli::user_fault_for(&quota, again);
    assert!(line.contains(&os_words(libc::EDQUOT)), "{line}");
    let read_only = anyhow::Error::from(std::io::Error::from_raw_os_error(libc::EROFS));
    assert_eq!(
        ljos_cli::user_fault_for(&read_only, again),
        format!(
            "The store is not writable ({}). `ljos doctor` names the directory to fix.",
            os_words(libc::EROFS)
        )
    );
}

#[test]
fn debug_prints_the_cause_after_the_line() {
    let home = Home::new();
    let out = home.run(
        &["remember", "The kiln fires at dusk."],
        &[("LJOS_SEAT", "alice"), ("LJOS_DEBUG", "1")],
    );
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    let err = String::from_utf8_lossy(&out.stderr);
    let lines: Vec<_> = err.lines().filter(|line| !line.trim().is_empty()).collect();
    assert_eq!(lines.len(), 2, "{err}");
    assert_eq!(
        lines[0],
        "this seat has packs turned off (PACKSET_URL=off); 1 lesson is queued. Run `unset PACKSET_URL` to send it."
    );
    assert!(lines[1].contains("packset url missing"), "{err}");
    assert!(!err.contains("Caused by"), "{err}");
}

#[test]
fn a_missing_tracker_names_ljos_onboard_and_exits_1() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let work = root.path().join("work");
    for sub in [".config/ljos", ".local/state/ljos", ".local/share"] {
        std::fs::create_dir_all(home.join(sub)).unwrap();
    }
    std::fs::create_dir_all(&work).unwrap();
    let path_env = std::env::var_os("PATH").unwrap_or_else(|| "/usr/bin:/bin".into());
    let run_unboarded = |args: &[&str], extra_root: Option<&std::path::Path>| {
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ljos"));
        cmd.args(args)
            .current_dir(&work)
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("PATH", &path_env)
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_DATA_HOME", home.join(".local/share"))
            .env("XDG_STATE_HOME", home.join(".local/state"))
            .env("XDG_RUNTIME_DIR", root.path().join("run"))
            .env("TMPDIR", root.path())
            .env("LJOS_TRACKER_GIT", "off")
            .env("LJOS_HOOKD", "off")
            .env("LJOS_OFF", "1")
            .env("PACKSET_URL", "off")
            .env("LJOS_SEAT", "alice");
        if let Some(dir) = extra_root {
            cmd.env("VISSUE_ROOT", dir);
        }
        cmd.output().unwrap()
    };

    let ready = run_unboarded(&["ready"], None);
    let ready_said = text(&ready);
    assert_eq!(ready.status.code(), Some(1), "{ready_said}");
    assert_eq!(
        one_line(&ready.stderr),
        "No tracker found, so run `ljos onboard`. To make one by hand, read https://leidarljos.github.io/ljos/howto-by-hand.html"
    );

    if tools::halt(tools::Tool::Vissue) {
        return;
    }
    let filed = run_unboarded(&["file", "Pick a codec", "-p", "demo"], None);
    let filed_said = text(&filed);
    assert_eq!(filed.status.code(), Some(1), "{filed_said}");
    assert_eq!(
        one_line(&filed.stderr),
        "No tracker found, so run `ljos onboard`. To make one by hand, read https://leidarljos.github.io/ljos/howto-by-hand.html"
    );

    let noted = run_unboarded(&["note", "demo-1234", "note text"], None);
    let noted_said = text(&noted);
    assert_eq!(noted.status.code(), Some(1), "{noted_said}");
    assert_eq!(
        one_line(&noted.stderr),
        "No tracker found, so run `ljos onboard`. To make one by hand, read https://leidarljos.github.io/ljos/howto-by-hand.html"
    );

    let shown = run_unboarded(&["show", "demo-1234"], None);
    let shown_said = text(&shown);
    assert_eq!(shown.status.code(), Some(1), "{shown_said}");
    assert_eq!(
        one_line(&shown.stderr),
        "No tracker found, so run `ljos onboard`. To make one by hand, read https://leidarljos.github.io/ljos/howto-by-hand.html"
    );

    let missing_named = root.path().join("missing-tracker");
    let named_out = run_unboarded(
        &["file", "Pick a codec", "-p", "demo"],
        Some(&missing_named),
    );
    let named_said = text(&named_out);
    assert_eq!(named_out.status.code(), Some(1), "{named_said}");
    assert!(
        !one_line(&named_out.stderr).contains("ljos onboard"),
        "{named_said}"
    );
}

#[test]
fn file_without_a_project_names_the_command_to_run() {
    let home = Home::new();
    let out = home.run(&["file", "Repair the kiln door"], &[("LJOS_SEAT", "alice")]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(out.stdout.is_empty(), "{said}");
    assert_eq!(
        one_line(&out.stderr),
        "no project: name one with -p NAME, so run `ljos file \"TITLE\" -p NAME`."
    );
}

#[test]
fn a_corrupt_tracker_config_names_doctor() {
    let home = Home::new();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(home.root.join("tracker/vissue.toml"), "{bad toml").unwrap();
    let out = home.run(&["show", "demo-kiln"], &[("LJOS_SEAT", "alice")]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(out.stdout.is_empty(), "{said}");
    assert_eq!(
        one_line(&out.stderr),
        "the tracker config does not parse, so run `ljos doctor`."
    );
}

#[test]
fn free_text_on_recall_points_at_search_and_exits_2() {
    let home = Home::new();
    let cases: [(&[&str], &str); 4] = [
        (
            &["recall", "usability first-run ljos cli"],
            "recall: that text is not a ticket id, so run `ljos search \"<words>\"`.",
        ),
        (
            &["recall", "usability"],
            "recall: that text is not a ticket id, so run `ljos search \"<words>\"`.",
        ),
        (
            &["recall", "   "],
            "recall: the issue id is empty, so run `ljos recall proj-1a2b`.",
        ),
        (
            &["recall", "--", "-flag"],
            "recall: that text is not a ticket id, so run `ljos search \"<words>\"`.",
        ),
    ];
    for (args, want) in cases {
        let out = home.run(args, &[("LJOS_SEAT", "alice")]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(one_line(&out.stderr), want, "{args:?}\n{said}");
    }

    // A 32-hex tracker id is an id. A missing one names ready, not search.
    let hex = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let out = home.run(&["recall", hex], &[("LJOS_SEAT", "alice")]);
    let said = text(&out);
    assert_ne!(out.status.code(), Some(2), "{said}");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!err.contains("is not a ticket id"), "{said}");
    assert!(err.contains("`ljos ready`"), "{said}");
}

#[test]
fn search_with_packset_url_off_reports_packs_turned_off() {
    let home = Home::new();
    let out = home.run(&["search", "usability"], &[("LJOS_SEAT", "alice")]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert_eq!(
        one_line(&out.stderr),
        "This seat has packs turned off (PACKSET_URL=off), so nothing was matched by words. Run `unset PACKSET_URL` to turn them on."
    );
    assert!(!said.contains("writer is busy"), "{said}");
}

#[test]
fn unknown_proposals_status_names_valid_values_and_exits_2() {
    let home = Home::new();
    for bad in ["bogus", "", "tok_live_secret", "ShoW"] {
        let out = home.run(&["proposals", "--status", bad], &[("LJOS_SEAT", "alice")]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{bad:?}\n{said}");
        assert!(out.stdout.is_empty(), "{bad:?}\n{said}");
        let want = match bad {
            "" => "proposals: --status takes open, proposed, accepted, refused, already-in-pack, in-pack, or already in pack, not an empty value.",
            "bogus" => "proposals: --status takes open, proposed, accepted, refused, already-in-pack, in-pack, or already in pack, not bogus.",
            _ => "proposals: --status takes open, proposed, accepted, refused, already-in-pack, in-pack, or already in pack.",
        };
        assert_eq!(one_line(&out.stderr), want, "{bad:?}\n{said}");
    }
    for good in ["proposed", "already in pack", "open"] {
        let out = home.run(&["proposals", "--status", good], &[("LJOS_SEAT", "alice")]);
        let said = text(&out);
        assert_ne!(out.status.code(), Some(2), "{good}\n{said}");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "no proposals\n",
            "{good}\n{said}"
        );
    }
}

/// A flag value that is not a plain word is not printed back.
/// A plain word still is.
#[test]
fn a_flag_value_that_is_not_a_plain_word_is_not_printed_back() {
    let home = Home::new();
    let cases: [(&[&str], &str); 11] = [
        (
            &["search", "kiln", "--as-of", "tok_live_secret"],
            "search: --as-of is not a date; write YYYY-MM-DD or RFC 3339.",
        ),
        (
            &["search", "kiln", "--as-of", "ghp-AbCdEfGhIjKlMnOpQrSt"],
            "search: --as-of is not a date; write YYYY-MM-DD or RFC 3339.",
        ),
        (
            &["search", "kiln", "--valid-at", "tok_live_secret"],
            "search: --valid-at takes YYYY-MM-DD or any.",
        ),
        (
            &["search", "kiln", "--valid-at", "2026-02-31"],
            "search: --valid-at takes YYYY-MM-DD or any.",
        ),
        (
            &[
                "calibrate",
                "--project",
                "demo",
                "--method",
                "tok_live_secret",
            ],
            "calibrate: --method takes ds or dmi.",
        ),
        (
            &[
                "calibrate",
                "--project",
                "demo",
                "--method",
                "ghp-AbCdEfGhIjKlMnOpQrSt",
            ],
            "calibrate: --method takes ds or dmi.",
        ),
        (
            &["calibrate", "--project", "demo", "--method", "Bogus"],
            "calibrate: --method takes ds or dmi, not Bogus.",
        ),
        (
            &["calibrate", "--project", "demo", "--method", "bogus"],
            "calibrate: --method takes ds or dmi, not bogus.",
        ),
        (
            &[
                "supervise",
                "demo",
                "--harness",
                "shell",
                "--exit",
                "tok_live_secret",
                "--at",
                "1",
            ],
            "supervise: --exit takes clean or crash.",
        ),
        (
            &[
                "supervise",
                "demo",
                "--harness",
                "shell",
                "--exit",
                "ShoW",
                "--at",
                "1",
            ],
            "supervise: --exit takes clean or crash.",
        ),
        (
            &[
                "supervise",
                "demo",
                "--harness",
                "shell",
                "--exit",
                "banana",
                "--at",
                "1",
            ],
            "supervise: --exit takes clean or crash, not banana.",
        ),
    ];
    for (args, want) in cases {
        let out = home.run(args, &[("LJOS_SEAT", "alice")]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(one_line(&out.stderr), want, "{args:?}\n{said}");
    }
}

/// A bad `--restart` names the word only when it is a plain word.
#[test]
fn a_restart_word_is_named_only_when_it_is_a_plain_word() {
    let home = Home::new();
    for (word, named) in [
        ("tok_live_secret", false),
        ("ghp-AbCdEfGhIjKlMnOpQrSt", false),
        ("sometimes", true),
    ] {
        let out = home.run(
            &[
                "supervise",
                "demo",
                "--harness",
                "shell",
                "--restart",
                word,
                "--exit",
                "clean",
                "--at",
                "1",
            ],
            &[("LJOS_SEAT", "alice")],
        );
        let said = text(&out);
        assert!(!out.status.success(), "{word}\n{said}");
        if named {
            assert!(
                said.contains(&format!(
                    "restart {word}: permanent, transient, or temporary"
                )),
                "{word}\n{said}"
            );
        } else {
            assert!(
                said.contains("restart: permanent, transient, or temporary"),
                "{word}\n{said}"
            );
            assert!(!said.contains(word), "{word}\n{said}");
        }
    }
}

/// A `hook --runner` that names no runner names the word only when it is
/// a plain word.
#[test]
fn a_hook_runner_is_named_only_when_it_is_a_plain_word() {
    let home = Home::new();
    for (runner, named) in [
        ("tok_live_secret", false),
        ("ghp-AbCdEfGhIjKlMnOpQrSt", false),
        ("bogus", true),
    ] {
        let out = home.run(&["hook", "--runner", runner], &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(1), "{runner}\n{said}");
        assert!(out.stdout.is_empty(), "{runner}\n{said}");
        let line = one_line(&out.stderr);
        if named {
            assert!(
                line.starts_with(&format!("hook: no runner \"{runner}\"; --runner takes ")),
                "{said}"
            );
        } else {
            assert!(
                line.starts_with("hook: no runner; --runner takes "),
                "{said}"
            );
            assert!(!said.contains(runner), "{said}");
        }
    }
}

#[test]
fn impossible_as_of_dates_exit_2() {
    let home = Home::new();
    let bad = [
        "2026-02-31",
        "2026-01-01garbage",
        "2025-02-29",
        "1900-02-29",
        "2026-04-31",
    ];
    for value in bad {
        let out = home.run(
            &["search", "kiln", "--as-of", value],
            &[("LJOS_SEAT", "alice")],
        );
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{value}\n{said}");
        assert!(out.stdout.is_empty(), "{value}\n{said}");
        assert_eq!(
            one_line(&out.stderr),
            "search: --as-of is not a date; write YYYY-MM-DD or RFC 3339.",
            "{value}\n{said}"
        );
    }
    // A real day, including a leap day, and an RFC 3339 time, are not usage errors.
    for value in [
        "2024-02-29",
        "2000-02-29",
        "2026-01-01",
        "2026-01-01T00:00:00Z",
    ] {
        let out = home.run(
            &["search", "kiln", "--as-of", value],
            &[("LJOS_SEAT", "alice")],
        );
        let said = text(&out);
        assert_ne!(out.status.code(), Some(2), "{value}\n{said}");
        assert!(
            !String::from_utf8_lossy(&out.stderr).contains("is not a date"),
            "{value}\n{said}"
        );
    }
}

#[test]
fn invalid_flag_values_on_search_and_remember_exit_2() {
    let home = Home::new();
    let cases: [(&[&str], &str); 5] = [
        (
            &["search", "kiln", "--min-score=-1"],
            "search: --min-score takes a number from 0 up, not -1.",
        ),
        (
            &["search", "kiln", "--as-of", "bogus"],
            "search: --as-of \"bogus\" is not a date; write YYYY-MM-DD or RFC 3339.",
        ),
        (
            &["search", "kiln", "--valid-at", "bogus"],
            "search: --valid-at takes YYYY-MM-DD or any, not bogus.",
        ),
        (
            &[
                "remember",
                "--transient",
                "--standing",
                "The kiln fires at dusk.",
            ],
            "remember: pass --transient or --standing, not both.",
        ),
        (
            &[
                "remember",
                "--valid-from",
                "2026-05-10",
                "--valid-to",
                "2026-05-01",
                "The kiln fires at dusk.",
            ],
            "the window ends (2026-05-01) before it starts (2026-05-10)",
        ),
    ];
    for (args, want) in cases {
        let out = home.run(args, &[("LJOS_SEAT", "alice")]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(one_line(&out.stderr), want, "{args:?}\n{said}");
    }
}

/// `send`, `reply` and `note` name a plain seat, group or id.
#[test]
fn a_send_reply_or_note_id_is_named_only_when_it_is_plain() {
    let home = Home::new();
    let cases: [(&[&str], &str, &str); 11] = [
        (
            &["send", "bob"],
            "send: the text is empty, so run `ljos send bob \"TEXT\"`.",
            "",
        ),
        (
            &["send", "tok_live_secret"],
            "send: the text is empty, so run `ljos send SEAT \"TEXT\"`.",
            "tok_live_secret",
        ),
        (
            &["send", "--group", "crew", ""],
            "send: the text is empty, so run `ljos send --group crew \"TEXT\"`.",
            "",
        ),
        (
            &["send", "--group", "tok_live_secret", ""],
            "send: the text is empty, so run `ljos send --group NAME \"TEXT\"`.",
            "tok_live_secret",
        ),
        (
            &["send", "--group", "tok_live_secret"],
            "send: the text is empty, so run `ljos send --group NAME \"TEXT\"`.",
            "tok_live_secret",
        ),
        (
            &["reply", "1", ""],
            "reply: the text is empty, so run `ljos reply 1 \"TEXT\"`.",
            "",
        ),
        (
            &["reply", "tok_live_secret", ""],
            "reply: the text is empty, so run `ljos reply ID \"TEXT\"`.",
            "tok_live_secret",
        ),
        (
            &["send", " bob", " "],
            "send: the text is empty, so run `ljos send bob \"TEXT\"`.",
            "",
        ),
        (
            &["send", "--group", " crew", ""],
            "send: the text is empty, so run `ljos send --group crew \"TEXT\"`.",
            "",
        ),
        (
            &["send", " tok_live_secret", " "],
            "send: the text is empty, so run `ljos send SEAT \"TEXT\"`.",
            "tok_live_secret",
        ),
        (
            &["reply", " 1 ", ""],
            "reply: the text is empty, so run `ljos reply 1 \"TEXT\"`.",
            "",
        ),
    ];
    for (args, want, hidden) in cases {
        let out = home.run(args, &[("LJOS_SEAT", "alice")]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(one_line(&out.stderr), want, "{args:?}\n{said}");
        if !hidden.is_empty() {
            assert!(!said.contains(hidden), "{args:?}\n{said}");
        }
    }
    let note_plain = home.run(&["note", "demo-kiln"], &[("LJOS_SEAT", "alice")]);
    let said = text(&note_plain);
    assert_eq!(note_plain.status.code(), Some(2), "{said}");
    assert!(note_plain.stdout.is_empty(), "{said}");
    assert_eq!(
        one_line(&note_plain.stderr),
        "note: the text is empty, so run `ljos note demo-kiln \"TEXT\"`."
    );
    let note_token = home.run(&["note", "tok_live-ab12"], &[("LJOS_SEAT", "alice")]);
    let said = text(&note_token);
    assert_eq!(note_token.status.code(), Some(2), "{said}");
    assert!(note_token.stdout.is_empty(), "{said}");
    assert_eq!(
        one_line(&note_token.stderr),
        "note: the text is empty, so run `ljos note ID \"TEXT\"`."
    );
    assert!(!said.contains("tok_live"), "{said}");
}

/// A note id with a line break is not printed back.
#[test]
fn a_note_id_with_a_line_break_is_not_printed_back() {
    let home = Home::new();
    let line = "note: an id argument must be one ticket id, and that is not one.";
    for word in ["bogus\nmore", "tok_live_secret\nmore"] {
        let out = home.run(&["note", word], &[("LJOS_SEAT", "alice")]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(1), "{word:?}\n{said}");
        assert!(out.stdout.is_empty(), "{word:?}\n{said}");
        assert_eq!(one_line(&out.stderr), line, "{word:?}\n{said}");
        assert!(!said.contains("bogus"), "{word:?}\n{said}");
        assert!(!said.contains("tok_live_secret"), "{word:?}\n{said}");
    }
}

/// A send or group name with a colon or a comma is not printed back.
#[test]
fn a_send_name_that_is_not_a_name_is_not_printed_back() {
    let home = Home::new();
    let cases: [(&[&str], &str, &str); 3] = [
        (
            &["send", "--group", "bob:", "hello"],
            "send: that is not a name",
            "bob:",
        ),
        (
            &["send", "--group", "tok_live_secret:", "hello"],
            "send: that is not a name",
            "tok_live_secret",
        ),
        (
            &["group", "tok_live_secret,"],
            "group: that is not a name",
            "tok_live_secret",
        ),
    ];
    for (args, want, hidden) in cases {
        let out = home.run(args, &[("LJOS_SEAT", "alice")]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(1), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(one_line(&out.stderr), want, "{args:?}\n{said}");
        assert!(!said.contains(hidden), "{args:?}\n{said}");
    }
    let plain = home.run(&["send", "bob", "hello"], &[("LJOS_SEAT", "alice")]);
    let said = text(&plain);
    assert!(!said.contains("is not a name"), "{said}");
}

/// `supervise --failures` names a count of digits and no other word.
#[test]
fn a_failure_time_is_named_only_when_it_is_digits() {
    let home = Home::new();
    let run = |word: &str| {
        home.run(
            &[
                "supervise",
                "demo",
                "--harness",
                "shell",
                "--exit",
                "clean",
                "--at",
                "1",
                "--failures",
                word,
            ],
            &[("LJOS_SEAT", "alice")],
        )
    };
    let token = run("tok_live_secret");
    let said = text(&token);
    assert_eq!(token.status.code(), Some(1), "{said}");
    assert!(token.stdout.is_empty(), "{said}");
    assert_eq!(
        one_line(&token.stderr),
        "failure time is not a whole number: invalid digit found in string"
    );
    assert!(!said.contains("tok_live_secret"), "{said}");
    let big = "99999999999999999999";
    let plain = run(big);
    let said = text(&plain);
    assert_eq!(plain.status.code(), Some(1), "{said}");
    assert!(plain.stdout.is_empty(), "{said}");
    assert!(
        one_line(&plain.stderr).starts_with(&format!("failure time {big}")),
        "{said}"
    );
    let kept = run("90");
    let said = text(&kept);
    assert!(
        !String::from_utf8_lossy(&kept.stderr).contains("is not a whole number"),
        "{said}"
    );
}

/// `reap --idle` quotes a short span and leaves a token out.
#[test]
fn an_idle_span_is_named_only_when_it_is_short() {
    let home = Home::new();
    let bad = |word: &str| home.run(&["reap", "--idle", word], &[("LJOS_SEAT", "alice")]);
    let token = bad("tok_live_secret");
    let said = text(&token);
    assert_eq!(token.status.code(), Some(1), "{said}");
    assert!(token.stdout.is_empty(), "{said}");
    assert_eq!(
        one_line(&token.stderr),
        "reap: --idle wants a number and s, m, h or d"
    );
    assert!(!said.contains("tok_live_secret"), "{said}");
    let span = bad("9x");
    let said = text(&span);
    assert_eq!(span.status.code(), Some(1), "{said}");
    assert!(span.stdout.is_empty(), "{said}");
    assert_eq!(
        one_line(&span.stderr),
        "reap: --idle \"9x\" wants a number and s, m, h or d"
    );
}

/// A window that does not fit a timestamp, or is shorter than a minute,
/// is a usage error. A long span is not repeated.
#[test]
fn an_idle_or_older_than_that_does_not_fit_is_a_usage_error() {
    let home = Home::new();
    let cases = [
        (
            &["reap", "--idle", "0"][..],
            "reap: --idle \"0\" must be at least 1m because claim times have minute resolution",
        ),
        (
            &["reap", "--idle", "59s"][..],
            "reap: --idle \"59s\" must be at least 1m because claim times have minute resolution",
        ),
        (
            &["reap", "--idle", "18446744073709551615h", "--apply"][..],
            "reap: --idle does not fit in a timestamp",
        ),
        (
            &[
                "release",
                "--stale",
                "--older-than",
                "18446744073709551615h",
            ][..],
            "release: --older-than does not fit in a timestamp",
        ),
    ];
    for (args, want) in cases {
        let out = home.run(args, &[("LJOS_SEAT", "alice")]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(one_line(&out.stderr), want, "{args:?}\n{said}");
        assert!(!said.contains("18446744073709551615"), "{args:?}\n{said}");
    }
}

/// `finish --status` quotes a plain word.
#[test]
fn a_finish_status_is_named_only_when_it_is_plain() {
    let home = Home::new();
    let run = |word: &str| {
        home.run(
            &["finish", "demo-kiln", "--status", word],
            &[("LJOS_SEAT", "alice")],
        )
    };
    let plain = run("bogus");
    let said = text(&plain);
    assert_eq!(plain.status.code(), Some(1), "{said}");
    assert!(plain.stdout.is_empty(), "{said}");
    assert_eq!(
        one_line(&plain.stderr),
        "finish: status \"bogus\" is not one of done, failed, cancelled"
    );
    let token = run("tok_live_secret");
    let said = text(&token);
    assert_eq!(token.status.code(), Some(1), "{said}");
    assert!(token.stdout.is_empty(), "{said}");
    assert_eq!(
        one_line(&token.stderr),
        "finish: that status is not one of done, failed, cancelled"
    );
    assert!(!said.contains("tok_live_secret"), "{said}");
}

/// A playbook name is quoted only when it is a plain word.
/// The line is a policy label on stdout, and the status is 0.
#[test]
fn a_playbook_name_is_named_only_when_it_is_plain() {
    let home = Home::new();
    let run = |word: &str| home.run(&["playbook", "demo-kiln", word], &[("LJOS_SEAT", "alice")]);
    let tail = "the closed set is sit, arena, land, company-panel, overnight, feature";
    let plain = run("bogus");
    let said = text(&plain);
    assert_eq!(plain.status.code(), Some(0), "{said}");
    assert!(plain.stderr.is_empty(), "{said}");
    assert_eq!(
        one_line(&plain.stdout),
        format!("label playbook-warning: playbook: unknown name \"bogus\"; {tail}")
    );
    let token = run("tok_live_secret");
    let said = text(&token);
    assert_eq!(token.status.code(), Some(0), "{said}");
    assert!(token.stderr.is_empty(), "{said}");
    assert_eq!(
        one_line(&token.stdout),
        format!("label playbook-warning: playbook: that name is unknown; {tail}")
    );
    assert!(!said.contains("tok_live_secret"), "{said}");
}
