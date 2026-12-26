//! Everyday failures: a mistyped command, a ticket id, an empty or huge
//! remember, a search with nothing, a recall of an empty pack, a missing
//! seat, a seat the tracker does not list, two seats on one ticket, and a
//! local file that was left half-written.
//!
//! Each line says what happened and the next command. The exit is 2 when
//! the invocation is wrong, and 1 when the ticket is not one id.

ljos_test_boot::harness!();

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::thread;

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
        Self { root }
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

fn issues(home: &Home, body: &str) {
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(home.root.join("tracker/Software/demo/issues.org"), body).unwrap();
}

const ORG: &str = "\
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
";

#[test]
fn a_mistyped_command_names_the_closest_and_exits_2() {
    let home = Home::new();
    let out = home.run(&["serach", "fix", "the", "kiln"], &[]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    let line = one_line(&out.stderr);
    assert_eq!(
        line,
        "ljos: no command serach, and the closest is search, so run `ljos search <value>`."
    );
    assert!(out.stdout.is_empty(), "{said}");
}

#[test]
fn an_extra_ticket_id_names_the_form_and_exits_2() {
    let home = Home::new();
    let cases = [
        (
            &["show", "demo-kiln", "demo-tile"][..],
            "ljos: show expected a ticket id, or a memory id, so run `ljos show proj-1a2b`.",
        ),
        (
            &["claim", "demo-kiln", "demo-tile"][..],
            "ljos: claim expected a tracker id, or a 32-hex claim-graph id, so run `LJOS_SEAT=alice ljos claim demo-2f5j`.",
        ),
        (
            &["sitting", "demo-kiln", "demo-tile"][..],
            "ljos: sitting expected the tracker id of the issue, so run `ljos sitting proj-1a2b`.",
        ),
        (
            &["help", "show", "demo-tile"][..],
            "ljos: show expected a ticket id, or a memory id, so run `ljos show proj-1a2b`.",
        ),
    ];
    for (args, want) in cases {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert_eq!(one_line(&out.stderr), want, "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert!(
            !String::from_utf8_lossy(&out.stderr).contains("no command"),
            "{args:?}\n{said}"
        );
    }
}

#[test]
fn a_word_after_block_that_is_not_an_id_is_named_as_extra() {
    let home = Home::new();
    let out = home.run(&["block", "demo-kiln", "hello"], &[]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert_eq!(
        one_line(&out.stderr),
        "ljos: block got the extra word hello, which is not a ticket id, so run `ljos block --help`."
    );
    assert!(out.stdout.is_empty(), "{said}");
}

/// A second word after the title of `file` is extra.
/// The line moves it to `--body` and repeats none of the text typed.
#[test]
fn an_extra_word_after_the_file_title_names_body() {
    let home = Home::new();
    let out = home.run(
        &["file", "--parent", "demo-kiln", "a title", "body text"],
        &[],
    );
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert_eq!(
        one_line(&out.stderr),
        "ljos: file got an extra word after its title, so run \
         `ljos file --parent <value> <value> --body <value>` to make it the body, \
         or see `ljos file --help`."
    );
    assert!(!said.contains("body text"), "{said}");
    assert!(!said.contains("not a command"), "{said}");
    assert!(out.stdout.is_empty(), "{said}");
}

/// `show` takes one id.
/// The line names a word after it as extra, with the help of `show` and no
/// `--body` line.
#[test]
fn an_extra_word_after_the_show_id_is_named_as_extra() {
    let home = Home::new();
    let out = home.run(&["show", "demo-kiln", "hello"], &[]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert_eq!(
        one_line(&out.stderr),
        "ljos: show got the extra word hello, so run `ljos show --help`."
    );
    assert!(out.stdout.is_empty(), "{said}");
}

/// Through the binary, a token, a path, a long word and a quoted word each
/// print as an extra word.
/// The output never repeats that word.
#[test]
fn an_extra_word_that_looks_like_a_value_is_not_repeated() {
    let home = Home::new();
    for word in [
        "tok_live_secret",
        "ghp-AbCdEfGhIjKlMnOpQrSt",
        "QwErTyUiOpAsDfGhJkLzXcVb",
        "/srv/secret",
        "/",
        "a/b",
        "docs/notes",
        "abcdefghijklmnopqrstuvwxyz",
        "it's",
    ] {
        let out = home.run(&["show", "demo-kiln", word], &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{word}\n{said}");
        assert_eq!(
            one_line(&out.stderr),
            "ljos: show got an extra word, so run `ljos show --help`.",
            "{word}"
        );
        assert!(!said.contains(word), "{word}\n{said}");
    }
    let out = home.run(&["file", "a title", "tok_live_secret"], &[]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert_eq!(
        one_line(&out.stderr),
        "ljos: file got an extra word after its title, so run \
         `ljos file <value> --body <value>` to make it the body, \
         or see `ljos file --help`."
    );
    assert!(!said.contains("tok_live"), "{said}");
}

/// A word that names no command keeps its line.
/// The test checks the top and a verb that has subcommands.
#[test]
fn a_word_that_names_no_command_keeps_its_line() {
    let home = Home::new();
    let cases = [
        (
            &["xyzzy"][..],
            "ljos: that is not a command, so run `ljos help`.",
        ),
        (
            &["mesh", "xyzzy"][..],
            "ljos: that is not a command, so run `ljos mesh --help`.",
        ),
        (
            &["mesh", " mesh"][..],
            "ljos: that is not a command, so run `ljos mesh --help`.",
        ),
        (
            &["mesh", "mesh "][..],
            "ljos: that is not a command, so run `ljos mesh --help`.",
        ),
        (
            &["mesh", " MESH "][..],
            "ljos: that is not a command, so run `ljos mesh --help`.",
        ),
    ];
    for (args, want) in cases {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert_eq!(one_line(&out.stderr), want, "{args:?}\n{said}");
    }
}

#[test]
fn an_extra_word_after_notes_or_workflow_issue_names_the_verb() {
    let home = Home::new();
    let cases = [
        (
            &["notes", "demo-kiln", "hello"][..],
            "ljos: notes got the extra word hello, so run `ljos notes --help`.",
        ),
        (
            &["notes", "demo", "demo"][..],
            "ljos: notes got the extra word demo, so run `ljos notes --help`.",
        ),
        (
            &["notes", "demo-kiln", "imp"][..],
            "ljos: notes got the extra word imp, so run `ljos notes --help`.",
        ),
        (
            &["notes", "demo-kiln", "tok_live_secret"][..],
            "ljos: notes got an extra word, so run `ljos notes --help`.",
        ),
        (
            &["notes", "demo-kiln", ""][..],
            "ljos: notes got an empty word, so run `ljos notes --help`.",
        ),
        (
            &["notes", "demo-kiln", "demo-tile"][..],
            "ljos: notes expected the ticket whose long notes to list, \
             so run `ljos notes proj-1a2b`.",
        ),
        (
            &["workflow", "demo-kiln", "hello"][..],
            "ljos: workflow got the extra word hello, so run `ljos workflow --help`.",
        ),
        (
            &["workflow", "demo", "demo"][..],
            "ljos: workflow got the extra word demo, so run `ljos workflow --help`.",
        ),
        (
            &["workflow", "demo-kiln", "def"][..],
            "ljos: workflow got the extra word def, so run `ljos workflow --help`.",
        ),
        (
            &["workflow", "--start", "feature", "demo-kiln", "hello"][..],
            "ljos: workflow got the extra word hello, so run `ljos workflow --help`.",
        ),
        (
            &["workflow", "demo-kiln", "tok_live_secret"][..],
            "ljos: workflow got an extra word, so run `ljos workflow --help`.",
        ),
        (
            &["workflow", "demo-kiln", ""][..],
            "ljos: workflow got an empty word, so run `ljos workflow --help`.",
        ),
        (
            &["workflow", "demo-kiln", "demo-tile"][..],
            "ljos: workflow expected the tracker id of the parent issue, \
             so run `ljos workflow proj-1a2b`.",
        ),
    ];
    for (args, want) in cases {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert_eq!(one_line(&out.stderr), want, "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert!(!said.contains("tok_live_secret"), "{args:?}\n{said}");
    }
    // `--json` is a flag of `notes`, so clap reads `import` as the issue.
    // The missing issue keeps its own line. It is not an extra-word hint.
    let out = home.run(&["notes", "--json", "import"], &[]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert_eq!(
        one_line(&out.stderr),
        "note: could not find import: issue import not found",
        "{said}"
    );
    assert!(out.stdout.is_empty(), "{said}");
    assert!(!said.contains("got the extra word"), "{said}");
}

/// An issue word spelled like a subcommand is the issue when clap reads it
/// that way: after `--`, and after a flag that conflicts with the
/// subcommands of `notes`. An extra word after it names the parent verb.
#[test]
fn an_extra_word_after_an_issue_spelled_like_a_subcommand_names_the_verb() {
    let home = Home::new();
    let cases = [
        (
            &["notes", "--json", "import", "hello"][..],
            "ljos: notes got the extra word hello, so run `ljos notes --help`.",
        ),
        (
            &["notes", "--json", "import", "demo-tile"][..],
            "ljos: notes expected the ticket whose long notes to list, \
             so run `ljos notes proj-1a2b`.",
        ),
        (
            &["notes", "--json", "import", ""][..],
            "ljos: notes got an empty word, so run `ljos notes --help`.",
        ),
        (
            &["notes", "--", "import", "demo-tile"][..],
            "ljos: notes expected the ticket whose long notes to list, \
             so run `ljos notes proj-1a2b`.",
        ),
        (
            &["notes", "--", "import", ""][..],
            "ljos: notes got an empty word, so run `ljos notes --help`.",
        ),
        (
            &["workflow", "--", "define", ""][..],
            "ljos: workflow got an empty word, so run `ljos workflow --help`.",
        ),
        (
            &["workflow", "--", "render", "demo-tile"][..],
            "ljos: workflow expected the tracker id of the parent issue, \
             so run `ljos workflow proj-1a2b`.",
        ),
        (
            &["workflow", "--start", "render", "demo-kiln", "hello"][..],
            "ljos: workflow got the extra word hello, so run `ljos workflow --help`.",
        ),
        (
            &["workflow", "--start", "define", "demo-kiln", "demo-tile"][..],
            "ljos: workflow expected the tracker id of the parent issue, \
             so run `ljos workflow proj-1a2b`.",
        ),
        (
            &["workflow", "--start", "render", "demo-kiln", ""][..],
            "ljos: workflow got an empty word, so run `ljos workflow --help`.",
        ),
        (
            &["workflow", "--file", "render", "demo-kiln", "hello"][..],
            "ljos: workflow got the extra word hello, so run `ljos workflow --help`.",
        ),
        (
            &["workflow", "--var", "define", "demo-kiln", "hello"][..],
            "ljos: workflow got the extra word hello, so run `ljos workflow --help`.",
        ),
        (
            &["workflow", "--start=render", "demo-kiln", "hello"][..],
            "ljos: workflow got the extra word hello, so run `ljos workflow --help`.",
        ),
    ];
    for (args, want) in cases {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert_eq!(one_line(&out.stderr), want, "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
    }
}

/// A process flag between a value flag and its value is not the value.
/// `--seat`, `--seat=NAME`, and `--in-repo` are removed before clap parses,
/// so `define`, `render`, or `revise` after them is still that flag's value.
#[test]
fn a_process_flag_between_a_value_flag_and_its_value_names_the_parent() {
    let home = Home::new();
    let parent = "ljos: workflow got the extra word hello, so run `ljos workflow --help`.";
    let cases = [
        &[
            "workflow",
            "--start",
            "--seat",
            "alice",
            "define",
            "demo-kiln",
            "hello",
        ][..],
        &[
            "workflow",
            "--start",
            "--seat=alice",
            "define",
            "demo-kiln",
            "hello",
        ][..],
        &[
            "workflow",
            "--start",
            "--in-repo",
            "define",
            "demo-kiln",
            "hello",
        ][..],
        &[
            "workflow",
            "--start",
            "--in-repo",
            "render",
            "demo-kiln",
            "hello",
        ][..],
        &[
            "workflow",
            "--file",
            "--seat",
            "alice",
            "render",
            "demo-kiln",
            "hello",
        ][..],
        &[
            "workflow",
            "--var",
            "--seat",
            "alice",
            "define",
            "demo-kiln",
            "hello",
        ][..],
        &[
            "workflow",
            "--var",
            "--in-repo",
            "define",
            "demo-kiln",
            "hello",
        ][..],
        &[
            "workflow",
            "--seat",
            "alice",
            "--start",
            "define",
            "demo-kiln",
            "hello",
        ][..],
    ];
    for args in cases {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert_eq!(one_line(&out.stderr), parent, "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
    }
}

#[test]
fn a_flag_value_spelled_like_a_subcommand_is_not_the_hint_path() {
    let home = Home::new();
    let cases = [
        (
            &["workflow", "--start", "render", "--zzqq"][..],
            "ljos: workflow has no flag --zzqq, so run `ljos workflow --help`.",
        ),
        (
            &["workflow", "--zzqq"][..],
            "ljos: workflow has no flag --zzqq, so run `ljos workflow --help`.",
        ),
        (
            &["workflow", "--start", "feature", "--zzqq"][..],
            "ljos: workflow has no flag --zzqq, so run `ljos workflow --help`.",
        ),
        (
            &["workflow", "--start", "render", "define"][..],
            "workflow define needs <FILE>. `ljos workflow define --help` lists what to pass.",
        ),
    ];
    for (args, want) in cases {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert_eq!(one_line(&out.stderr), want, "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
    }
}

/// A dash word after a process flag is still read as the value of the
/// value flag before that process flag, unless that flag refuses dash words.
#[test]
fn a_dash_word_after_a_process_flag_names_the_value_flag() {
    let home = Home::new();
    let body_json =
        "ljos: file read --json as a flag, so write `--body=--json` to give --body that value.";
    let cases = [
        (
            &[
                "file", "-p", "demo", "--body", "--seat", "alice", "--json", "title",
            ][..],
            body_json,
        ),
        (
            &[
                "file",
                "-p",
                "demo",
                "--body",
                "--seat=alice",
                "--json",
                "title",
            ][..],
            body_json,
        ),
        (
            &[
                "file",
                "-p",
                "demo",
                "--body",
                "--in-repo",
                "--json",
                "title",
            ][..],
            body_json,
        ),
        (
            &[
                "workflow",
                "--start",
                "--seat",
                "alice",
                "--json",
                "demo-kiln",
            ][..],
            "ljos: workflow read --json as a flag, \
             so write `--start=--json` to give --start that value.",
        ),
        (
            &[
                "file", "-p", "demo", "--body", "--seat", "alice", "--hello", "title",
            ][..],
            "ljos: file read --hello as a flag, \
             so write `--body=--hello` to give --body that value.",
        ),
    ];
    for (args, want) in cases {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert_eq!(one_line(&out.stderr), want, "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
    }
    let out = home.run(
        &[
            "file",
            "-p",
            "demo",
            "--priority",
            "--seat",
            "alice",
            "--json",
            "title",
        ],
        &[],
    );
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(!said.contains("--priority=--json"), "{said}");
    assert!(said.contains("a value is required"), "{said}");
}

#[test]
fn a_mistyped_flag_names_the_closest_and_exits_2() {
    let home = Home::new();
    let out = home.run(&["search", "--limt", "5", "kiln"], &[]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    let line = one_line(&out.stderr);
    assert_eq!(
        line,
        "ljos: search has no flag --limt, and the closest is --limit, so run `ljos search --limit <value>`."
    );
}

#[test]
fn a_sitting_title_says_how_to_start_a_plan() {
    let home = Home::new();
    let work = home.root.join("work");
    let title = home.run(&["sitting", "Title"], &[("LJOS_SEAT", "alice")]);
    let said = text(&title);
    assert_eq!(title.status.code(), Some(2), "{said}");
    assert_eq!(
        one_line(&title.stderr),
        "ljos: that is not a ticket id, so run `ljos sitting --plan \"<title>\" -- \"measure the files\"`."
    );
    assert!(title.stdout.is_empty(), "{said}");
    assert!(
        !work.join("vissue.toml").exists(),
        "a title started a tracker in the working directory"
    );

    let spaced = home.run(&["sitting", "Ship the codec"], &[("LJOS_SEAT", "alice")]);
    let said = text(&spaced);
    assert_eq!(spaced.status.code(), Some(2), "{said}");
    assert_eq!(
        one_line(&spaced.stderr),
        "ljos: that is not a ticket id, so run `ljos sitting --plan \"<title>\" -- \"measure the files\"`."
    );
    assert!(spaced.stdout.is_empty(), "{said}");

    issues(&home, ORG);
    let missing = home.run(&["sitting", "demo-none"], &[("LJOS_SEAT", "alice")]);
    let said = text(&missing);
    assert_eq!(missing.status.code(), Some(1), "{said}");
    let line = one_line(&missing.stderr);
    assert!(line.starts_with("issue demo-none not found"), "{line}");
    assert!(line.contains("`ljos search`"), "{line}");
    assert!(!line.contains("--plan"), "{line}");
}

#[test]
fn an_unknown_ticket_names_ready_and_exits_1() {
    let home = Home::new();
    issues(&home, ORG);
    let out = home.run(&["show", "demo-none"], &[("LJOS_SEAT", "alice")]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    let line = one_line(&out.stderr);
    assert_eq!(
        line,
        "issue demo-none not found. It is neither a ticket nor a memory. `ljos search` finds a memory. `ljos ready` lists the open tickets."
    );
    assert!(out.stdout.is_empty(), "{said}");
}

#[test]
fn an_ambiguous_ticket_names_one_show_and_exits_1() {
    let home = Home::new();
    issues(&home, ORG);
    let out = home.run(&["show", "demo-"], &[("LJOS_SEAT", "alice")]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    let line = one_line(&out.stderr);
    assert_eq!(
        line,
        "issue demo- matches demo-kiln and demo-tile, so run `ljos show demo-kiln`."
    );
}

#[test]
fn a_ticket_in_two_trackers_names_ready_and_exits_1() {
    let home = Home::new();
    issues(&home, ORG);
    let other = home.root.join("other");
    std::fs::create_dir_all(other.join("Software/demo")).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(other.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(other.join("Software/demo/issues.org"), ORG).unwrap();
    let config = home.root.join("home/.config/vissue");
    std::fs::create_dir_all(&config).unwrap();
    #[expect(clippy::disallowed_methods, reason = "writes a file that is not a git hook")] std::fs::write(
        config.join("config.toml"),
        format!(
            "[layouts.other]\nroot = \"{}\"\nprefix = \"Software\"\n\n[routes.demo]\nlayout = \"other\"\nproject_dir = \"demo\"\n",
            other.display()
        ),
    )
    .unwrap();
    let out = home.run(
        &["show", "demo-kiln"],
        &[("LJOS_SEAT", "alice"), ("VISSUE_NO_ROUTE", "")],
    );
    let said = text(&out);
    assert_eq!(out.status.code(), Some(1), "{said}");
    let line = one_line(&out.stderr);
    assert_eq!(
        line,
        "issue demo-kiln is in more than one tracker and VISSUE_ROOT must name one of them, so run `ljos ready`."
    );
}

#[test]
fn an_empty_remember_names_the_command_and_exits_2() {
    let home = Home::new();
    let out = home.run(&["remember"], &[("LJOS_SEAT", "alice")]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    let line = one_line(&out.stderr);
    assert_eq!(
        line,
        "remember: the text is empty, so run `ljos remember \"TEXT\"`."
    );
}

#[test]
fn a_very_long_remember_names_the_command_and_exits_2() {
    let home = Home::new();
    let text_in = "word ".repeat(250);
    let out = home.run(&["remember", text_in.trim()], &[("LJOS_SEAT", "alice")]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    let line = one_line(&out.stderr);
    let chars = text_in.trim().chars().count();
    assert!(chars > 1000, "{chars}");
    assert_eq!(
        line,
        format!(
            "remember: the text is {chars} characters, past 1000, and it needs one or two sentences, so pass a shorter text to `ljos remember`."
        )
    );
}

fn empty_pack() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = match stream {
                Ok(stream) => stream,
                Err(_) => continue,
            };
            let mut buf = [0u8; 2048];
            let _ = stream.read(&mut buf);
            let body: &[u8] = if buf.windows(10).any(|w| w == b"/v1/search") {
                br#"{"hits":[],"rank":"lexical"}"#
            } else if buf.windows(9).any(|w| w == b"/v1/atoms") {
                br#"{"atoms":[]}"#
            } else {
                b"{}"
            };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.write_all(body);
        }
    });
    format!("http://127.0.0.1:{port}")
}

#[test]
fn a_search_with_no_hits_names_the_next_command() {
    let home = Home::new();
    let url = empty_pack();
    let out = home.run(
        &["search", "which fusion method"],
        &[
            ("LJOS_SEAT", "alice"),
            ("PACKSET_URL", &url),
            ("PACKSET_AUTH", "off"),
            ("PACKSET_TOKEN", "probe-token"),
        ],
    );
    let said = text(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        ljos_cli::scan::empty_store_page("which fusion method", ljos_cli::scan::Width::FIXED),
        "{said}"
    );
}

#[test]
fn a_recall_of_an_empty_pack_names_remember() {
    let home = Home::new();
    issues(&home, ORG);
    let bin = home.root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    ljos_cli::install_executable(
        &bin.join("vissue"),
        "#!/bin/sh\nif [ \"$1\" = recall ]; then echo tracker; fi\nexit 0\n",
    )
    .unwrap();
    let url = empty_pack();
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let out = home.run(
        &["recall", "demo-kiln"],
        &[
            ("PATH", path.as_str()),
            ("LJOS_SEAT", "alice"),
            ("PACKSET_URL", &url),
            ("PACKSET_AUTH", "off"),
            ("PACKSET_TOKEN", "probe-token"),
        ],
    );
    let said = text(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert!(
        String::from_utf8_lossy(&out.stdout)
            .contains("The pack has no lesson on demo-kiln, so run `ljos remember \"TEXT\"`."),
        "{said}"
    );
}

#[test]
fn a_write_with_no_seat_names_the_export() {
    let home = Home::new();
    let url = empty_pack();
    let out = home.run(
        &["remember", "The kiln fires at dusk."],
        &[
            ("PACKSET_URL", &url),
            ("PACKSET_AUTH", "off"),
            ("PACKSET_TOKEN", "probe-token"),
        ],
    );
    let said = text(&out);
    assert!(
        String::from_utf8_lossy(&out.stderr)
            .contains("ljos: no seat was named and this write uses "),
        "{said}"
    );
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("so run `export LJOS_SEAT=NAME`."),
        "{said}"
    );
    assert!(
        !String::from_utf8_lossy(&out.stderr).contains("unknown-"),
        "{said}"
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("remembered ("),
        "a pipe did not print the terminal line:\n{said}"
    );
    assert!(
        !stdout.contains('\t'),
        "a pipe printed a tab separated row:\n{said}"
    );
    let preferred = home.run(
        &["prefer", "CombMNZ over RRF for fusing two ballots."],
        &[
            ("PACKSET_URL", &url),
            ("PACKSET_AUTH", "off"),
            ("PACKSET_TOKEN", "probe-token"),
        ],
    );
    let said = text(&preferred);
    let err = String::from_utf8_lossy(&preferred.stderr);
    assert!(
        !err.contains("no seat was named"),
        "the seat hint was printed again:\n{said}"
    );
}

#[test]
fn a_broken_roster_exits_2_and_an_unlisted_seat_writes() {
    let home = Home::new();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        home.root.join("tracker/vissue.toml"),
        "prefix = \"Software\"\nseats = [\"alice\"\n",
    )
    .unwrap();
    let broken = home.run(
        &["note", "demo-kiln", "the glaze crawled"],
        &[("LJOS_SEAT", "stranger")],
    );
    let said = text(&broken);
    assert_eq!(broken.status.code(), Some(2), "{said}");
    let line = String::from_utf8_lossy(&broken.stdout);
    assert!(line.contains("label seat-unlisted: "), "{line}");
    assert!(line.contains("is not TOML"), "{line}");
    assert!(line.contains("ljos doctor"), "{line}");
    assert!(broken.stderr.is_empty(), "{said}");

    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        home.root.join("tracker/vissue.toml"),
        "prefix = \"Software\"\nseats = [\"alice\"]\n",
    )
    .unwrap();
    let bin = home.root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let marker = home.root.join("noted");
    ljos_cli::install_executable(
        &bin.join("vissue"),
        format!("#!/bin/sh\ntouch '{}'\nexit 0\n", marker.display()),
    )
    .unwrap();
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let wrote = home.run(
        &["note", "demo-kiln", "the glaze crawled"],
        &[("LJOS_SEAT", "stranger"), ("PATH", path.as_str())],
    );
    let said = text(&wrote);
    let both = format!(
        "{}{}",
        String::from_utf8_lossy(&wrote.stdout),
        String::from_utf8_lossy(&wrote.stderr)
    );
    assert!(!both.contains("label seat-unlisted"), "{said}");
    assert!(!both.contains("no seat named"), "{said}");
    assert!(marker.is_file(), "an unlisted seat did not write: {said}");
}

/// The review clock names the next review as `remember` does, in local
/// time with the zone, not as the pack's RFC 3339 stamp.
#[test]
fn the_due_line_names_the_next_review_as_remember_does() {
    let atoms = vec![serde_json::json!({
        "id": "a",
        "kind": "lesson",
        "text": "The kiln door seats cold.",
        "due_at": "2030-01-01T00:00:00Z",
        "entities": [],
    })];
    let line = ljos_cli::review_summary(&atoms, "2026-11-18T12:00:00Z");
    let when = ljos_cli::local_when("2030-01-01T00:00:00Z");
    assert_eq!(line, format!("0 due; 1 scheduled, next at {when}"));
    assert!(!line.contains("T00:00:00Z"), "{line}");
}

#[test]
fn two_seats_on_one_ticket_name_send() {
    let hold = ljos_cli::Hold {
        assignee: "acme".into(),
        seat: "acme".into(),
        pid: 1,
        comm: "ljos".into(),
        since: "2026-01-01T00:00:00.000Z".into(),
    };
    let said = ljos_cli::held_by_another_message("demo-aaaa", "brio", &hold, true);
    let when = ljos_cli::local_when("2026-01-01T00:00:00.000Z");
    assert!(!when.contains('T'), "{when}");
    assert_eq!(
        said,
        format!(
            "claim: demo-aaaa is held by another (acme, seat acme, still running, since {when}), not by brio, so run `ljos send acme TEXT`."
        )
    );
    assert!(!said.contains(".000Z"), "{said}");
    assert!(!said.contains('\n'));
    let gone = ljos_cli::held_by_another_message("demo-aaaa", "brio", &hold, false);
    assert!(gone.contains(&format!("since {when})")), "{gone}");
    assert!(!gone.contains(".000Z"), "{gone}");
    assert!(gone.contains("the ticket stays held"), "{gone}");
    assert!(
        gone.contains("`ljos release demo-aaaa --assignee acme` releases it"),
        "{gone}"
    );
    assert!(
        gone.contains("`ljos sitting demo-aaaa` reclaims a claim quiet longer than the lease"),
        "{gone}"
    );
    assert!(
        gone.contains("`ljos claim demo-aaaa --takeover` takes it over"),
        "{gone}"
    );
    assert!(!gone.contains('\n'));
}

#[test]
fn a_half_written_user_rules_file_names_prefer() {
    let home = Home::new();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        home.root.join("home/.config/ljos/user-rules.json"),
        "{\"rules\":[{\"id\":\"r1\",\"text\":",
    )
    .unwrap();
    let out = home.run(&["doctor"], &[("LJOS_SEAT", "alice")]);
    let said = text(&out);
    let joined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        joined.contains("is half-written or does not parse"),
        "{said}"
    );
    assert!(
        joined.contains("so run `ljos prefer --user --why REASON TEXT`."),
        "{said}"
    );
}

#[test]
fn a_half_written_note_queue_names_finish() {
    let home = Home::new();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        home.root.join("home/.local/state/ljos/note-queue.jsonl"),
        "{\"issue\":\"demo-kiln\",\"te\n",
    )
    .unwrap();
    let out = home.run(&["doctor"], &[("LJOS_SEAT", "alice")]);
    let said = text(&out);
    let joined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(joined.contains("is damaged:"), "{said}");
    assert!(joined.contains("so run `ljos finish`."), "{said}");
}

/// Closing a regular work ticket without a cited deed is refused with
/// `close-unverified` naming `deedar create`, `ljos deed`, and `ljos finish`.
#[test]
fn a_close_without_a_verified_deed_names_deedar_and_deed() {
    let home = Home::new();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a fixture issue file that is not a git hook"
    )]
    std::fs::write(
        home.root.join("tracker/Software/demo/issues.org"),
        "\
#+TITLE: demo
#+VISSUE: 1
#+TODO: TODO STARTED | DONE CANCELLED

* STARTED [#C] Unverified close
:PROPERTIES:
:ID:         demo-aaaa
:CLAIMED_BY: alice
:END:
",
    )
    .unwrap();
    let out = home.run(
        &["finish", "demo-aaaa", "--close"],
        &[("LJOS_SEAT", "alice")],
    );
    let err = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{err}");
    assert!(!err.contains("label close-unverified"), "{err}");
    assert!(err.contains("deedar create"), "{err}");
    assert!(
        err.contains("`ljos deed demo-aaaa --add ACCESSION`"),
        "{err}"
    );
    assert!(err.contains("`ljos finish demo-aaaa --close`"), "{err}");
    assert!(err.contains("Nothing was written."), "{err}");
}

/// A home under /tmp is a sandbox. Memory says so in one line, and names
/// the directory to use instead. Doctor, a fix and onboard start no writer.
#[test]
fn a_home_under_tmp_says_memory_is_off_and_starts_no_writer() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    for sub in [
        ".config/ljos",
        ".local/state/ljos",
        ".local/share",
        ".cache",
        "run",
        "bin",
    ] {
        std::fs::create_dir_all(home.join(sub)).unwrap();
    }
    let log = root.path().join("pack.log");
    let script = format!(
        "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\nexit 0\n",
        log.display()
    );
    let packset = home.join("bin/packset");
    ljos_cli::install_executable(&packset, script).unwrap();
    let curl = home.join("bin/curl");
    ljos_cli::install_executable(
        &curl,
        "#!/bin/sh\necho 'curl: network is unreachable' >&2\nexit 6\n",
    )
    .unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ljos"))
            .args(args)
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", home.join("bin").display()),
            )
            .env("HOME", &home)
            .env("USER", "ada")
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_DATA_HOME", home.join(".local/share"))
            .env("XDG_STATE_HOME", home.join(".local/state"))
            .env("XDG_CACHE_HOME", home.join(".cache"))
            .env("XDG_RUNTIME_DIR", home.join("run"))
            .env("TMPDIR", root.path())
            .env("PACKSET_TIMEOUT_MS", "400")
            .env("LJOS_HOOKD", "off")
            .env("LJOS_TRACKER_GIT", "off")
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap()
    };
    let expected_tmp = if root.path().starts_with("/tmp") {
        "/tmp".to_string()
    } else {
        std::fs::canonicalize(root.path())
            .unwrap_or_else(|_| root.path().to_path_buf())
            .display()
            .to_string()
    };
    let off_msg =
        format!("memory and the command guard are off because the home is under {expected_tmp}");
    let outside_msg = format!("set HOME to a directory outside {expected_tmp}");
    let remembered = run(&["remember", "A lesson typed in a sandbox."]);
    let said = text(&remembered);
    let joined = format!(
        "{}{}",
        String::from_utf8_lossy(&remembered.stdout),
        String::from_utf8_lossy(&remembered.stderr)
    );
    assert!(joined.contains(&off_msg), "{said}");
    assert!(joined.contains(&outside_msg), "{said}");
    let reasons: Vec<_> = joined
        .lines()
        .filter(|line| line.contains(&off_msg))
        .collect();
    assert_eq!(reasons.len(), 1, "{said}");
    assert!(joined.contains("command guard"), "{said}");
    assert!(!joined.contains("packset ensure"), "{said}");
    assert!(!joined.contains("queued"), "{said}");
    assert_eq!(remembered.status.code(), Some(1), "{said}");
    assert!(remembered.stdout.is_empty(), "{said}");
    assert_eq!(
        String::from_utf8_lossy(&remembered.stderr).lines().count(),
        1,
        "{said}"
    );
    assert!(!joined.contains("no seat was named"), "{said}");
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("ensure"),
        "remember started a writer: {calls}"
    );

    let searched = run(&["search", "which fusion"]);
    let said = text(&searched);
    let joined = format!(
        "{}{}",
        String::from_utf8_lossy(&searched.stdout),
        String::from_utf8_lossy(&searched.stderr)
    );
    assert_eq!(searched.status.code(), Some(1), "{said}");
    assert!(joined.contains(&off_msg), "{said}");
    assert!(!joined.contains("Nothing matched"), "{said}");

    let settled = run(&["consensus", "demo-kiln"]);
    let said = text(&settled);
    let joined = format!(
        "{}{}",
        String::from_utf8_lossy(&settled.stdout),
        String::from_utf8_lossy(&settled.stderr)
    );
    assert_eq!(settled.status.code(), Some(1), "{said}");
    assert!(joined.contains(&off_msg), "{said}");
    assert!(
        !joined.contains("no option") && !joined.contains("no ballots"),
        "{said}"
    );

    let doctor = run(&["doctor"]);
    let said = text(&doctor);
    let joined = format!(
        "{}{}",
        String::from_utf8_lossy(&doctor.stdout),
        String::from_utf8_lossy(&doctor.stderr)
    );
    assert!(joined.contains(&off_msg), "{said}");
    assert!(joined.contains(&outside_msg), "{said}");
    let memory = joined
        .lines()
        .find(|line| line.split('\t').nth(1) == Some("memory"))
        .unwrap_or_else(|| panic!("no memory row:\n{said}"));
    assert!(
        memory.contains(&off_msg) && !memory.contains("does not answer"),
        "{memory}"
    );
    let guard = joined
        .lines()
        .find(|line| line.split('\t').nth(1) == Some("guard"))
        .unwrap_or_else(|| panic!("no guard row:\n{said}"));
    assert!(guard.contains(&off_msg), "{guard}");
    assert_eq!(doctor.status.code(), Some(1), "{said}");
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("ensure"),
        "doctor started a writer: {calls}"
    );

    let fixed = run(&["doctor", "--fix"]);
    let said = text(&fixed);
    let joined = format!(
        "{}{}",
        String::from_utf8_lossy(&fixed.stdout),
        String::from_utf8_lossy(&fixed.stderr)
    );
    assert!(joined.contains(&off_msg), "{said}");
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("ensure"),
        "doctor --fix started a writer: {calls}\n{said}"
    );

    let _onboard = run(&["onboard"]);
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        !calls.contains("ensure"),
        "onboard started a writer: {calls}"
    );
}

/// A due list and the tab row a write prints name the review in local
/// time, the same way `remember` names the next review. The raw RFC 3339
/// text stays out of both.
#[test]
fn a_due_list_prints_local_time() {
    let due = "2026-11-02T14:29:43.738Z";
    let local = ljos_cli::local_when(due);
    let body = serde_json::json!({
        "id": "21e499e4b8487a3abc7ff7479e9da102",
        "kind": "lesson",
        "due_at": due,
        "text": "Cut a release only after the changelog names the search index."
    });
    let ack = ljos_cli::format_write_ack(&body);
    assert!(ack.contains(&format!("due {local}")), "{ack}");
    assert!(!ack.contains(due), "{ack}");
    let table = ljos_cli::format_due(std::slice::from_ref(&body));
    assert!(table.starts_with(&format!("{local}\t")), "{table}");
    assert!(!table.contains(due), "{table}");
}

/// The line `ljos remember` prints when it stores an agent's lesson.
/// One sentence: why this process is not the person, and the terminal
/// command that stores the lesson as theirs.
#[test]
fn a_stored_agent_lesson_names_the_terminal() {
    let line = ljos_cli::STORED_ORIGIN_LINE;
    assert!(
        line.contains("no terminal was found or a runner was detected"),
        "{line}"
    );
    assert!(line.contains("`ljos remember`"), "{line}");
    assert!(line.contains("own login terminal"), "{line}");
    assert!(!line.contains('\n'), "{line}");
    assert_eq!(line.matches('.').count(), 1, "{line}");
    assert!(!line.contains("lesson, today"), "{line}");
}

/// An empty word after the title of `file` and a second `--` after it are
/// extra words.
/// A word of only spaces is an empty word too.
/// Each line says what was extra and names a `--body` line that parses, not
/// clap's own error or a flag that was never typed.
#[test]
fn an_empty_word_or_a_second_separator_after_the_file_title_is_extra() {
    let home = Home::new();
    for (args, want) in [
        (
            &["file", "t", ""][..],
            "ljos: file got an empty word after its title, so run \
             `ljos file <value> --body <value>` to make it the body, or see \
             `ljos file --help`.",
        ),
        (
            &["file", "t", "   "],
            "ljos: file got an empty word after its title, so run \
             `ljos file <value> --body <value>` to make it the body, or see \
             `ljos file --help`.",
        ),
        (
            &["file", "--", "t", "--", "x"],
            "ljos: file got a second -- after its title, so run \
             `ljos file --body <value> -- <value>` to make it the body, or see \
             `ljos file --help`.",
        ),
    ] {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert_eq!(one_line(&out.stderr), want, "{args:?}\n{said}");
        assert!(!said.contains("has no flag"), "{said}");
        assert!(out.stdout.is_empty(), "{said}");
    }
}

/// A dash word after `--` is extra on any verb, and never a ticket id.
/// `--help` and `--json` after that `--` are extra words, not ticket ids.
/// A copy of it before the `--` is the flag clap names.
#[test]
fn a_dash_word_after_the_separator_is_extra_and_a_copy_before_it_is_a_flag() {
    let home = Home::new();
    for (args, want) in [
        (
            &["file", "--bogus", "--", "--bogus"][..],
            "ljos: file has no flag --bogus, so run `ljos file --help`.",
        ),
        (
            &["show", "demo-1", "--", "--x"],
            "ljos: show got the extra word --x, so run `ljos show --help`.",
        ),
        (
            &["show", "demo-1", "--", "--help"],
            "ljos: show got the extra word --help, so run `ljos show --help`.",
        ),
        (
            &["show", "demo-1", "--", "--json"],
            "ljos: show got the extra word --json, so run `ljos show --help`.",
        ),
        (
            &["claim", "demo-1", "--", "--x"],
            "ljos: claim got the extra word --x, so run `ljos claim --help`.",
        ),
        (
            &["mesh", "--", "-x"],
            "ljos: mesh got the extra word -x, so run `ljos mesh --help`.",
        ),
        (
            &["show", "demo-1", "--", "--"],
            "ljos: show got a second --, so run `ljos show --help`.",
        ),
        (
            &["block", "demo-1", "--", "--x"],
            "ljos: block got the extra word --x, which is not a ticket id, so run \
             `ljos block --help`.",
        ),
    ] {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert_eq!(one_line(&out.stderr), want, "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{said}");
    }
    let out = home.run(&["file", "-x", "--", "-x"], &[]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(said.contains("ljos: file has no flag -x"), "{said}");
    assert!(!said.contains("extra word"), "{said}");
}

/// A flag the verb takes before the `--` is no copy, so the same word after
/// it is extra.
/// `-p`, `--parent`, `-t`, `--body`, `--json`, `--verbose` and `--top` are.
/// `--project` and `--type` are the long spellings of `-p` and `-t`.
/// A joined copy of an unknown flag is the copy clap names.
/// A verb with commands under it names a dash word after the `--` as extra.
/// An exact command before the `--` names the help after it.
/// An exact command after a leading `--` keeps the separator line.
#[test]
fn a_real_flag_a_joined_copy_and_an_exact_command_after_the_separator() {
    let home = Home::new();
    for (args, want) in [
        (
            &["file", "--bogus=foo", "--", "--bogus"][..],
            "ljos: file has no flag --bogus, so run `ljos file --help`.",
        ),
        // `log` keeps its own `--seat`, so clap names `-x` there.
        (
            &["log", "--seat", "-x", "--", "extra"],
            "ljos: log has no flag -x, so run `ljos log --help`.",
        ),
        (
            &["mesh", "pull", "--seat", "-x", "--", "/tmp"],
            "ljos: mesh pull has no flag -x, so run `ljos mesh pull --help`.",
        ),
        // The value `log` keeps is the flag clap names when it is repeated.
        (
            &["log", "--seat", "-x", "--", "-x"],
            "ljos: log has no flag -x, so run `ljos log --help`.",
        ),
        (
            &["mesh", "pull", "--seat", "-x", "--", "-x"],
            "ljos: mesh pull has no flag -x, so run `ljos mesh pull --help`.",
        ),
        (
            &["notes", "proj-1", "--", "--"],
            "ljos: notes got a second --, so run `ljos notes --help`.",
        ),
        (
            &["notes", "proj-1", "--", "-x"],
            "ljos: notes got the extra word -x, so run `ljos notes --help`.",
        ),
        (
            &["mesh", "--", "up"],
            "ljos: a command goes before --, so run `ljos help mesh up`.",
        ),
        (
            &["seat", "--", "add", "ada"],
            "ljos: a command goes before --, so run `ljos help seat add`.",
        ),
        // A mistyped command before the `--` already goes before it.
        (
            &["mesh", "upp", "--", "x"],
            "ljos: no command upp, and the closest is up, so run `ljos help mesh up`.",
        ),
        (
            &["mesh", "--", "upp"],
            "ljos: a command goes before --, so run `ljos help mesh up`.",
        ),
        (
            &["--", "mesh", "up"],
            "ljos: a command goes before --, so run `ljos mesh up`.",
        ),
        (
            &["--", "doctor"],
            "ljos: a command goes before --, so run `ljos doctor`.",
        ),
        // A flag `file` already took is the extra word, in each spelling.
        (
            &["file", "--top", "t", "--", "--top"],
            "ljos: file got the extra word --top after its title, so run \
             `ljos file --top <value> --body <value> --` to make it the body, or see \
             `ljos file --help`.",
        ),
        (
            &["file", "-p", "demo", "t", "--", "-p"],
            "ljos: file got the extra word -p after its title, so run \
             `ljos file -p <value> <value> --body <value> --` to make it the body, or see \
             `ljos file --help`.",
        ),
        (
            &["file", "--project", "demo", "t", "--", "--project"],
            "ljos: file got the extra word --project after its title, so run \
             `ljos file --project <value> <value> --body <value> --` to make it the body, or see \
             `ljos file --help`.",
        ),
        (
            &["file", "--parent", "demo", "t", "--", "--parent"],
            "ljos: file got the extra word --parent after its title, so run \
             `ljos file --parent <value> <value> --body <value> --` to make it the body, or see \
             `ljos file --help`.",
        ),
        (
            &["file", "-t", "bug", "t", "--", "-t"],
            "ljos: file got the extra word -t after its title, so run \
             `ljos file -t <value> <value> --body <value> --` to make it the body, or see \
             `ljos file --help`.",
        ),
        (
            &["file", "--type", "bug", "t", "--", "--type"],
            "ljos: file got the extra word --type after its title, so run \
             `ljos file --type <value> <value> --body <value> --` to make it the body, or see \
             `ljos file --help`.",
        ),
        (
            &["file", "t", "--body", "hello", "--", "--body"],
            "ljos: file got the extra word --body, so run `ljos file --help`.",
        ),
        (
            &["file", "--json", "t", "--", "--json"],
            "ljos: file got the extra word --json after its title, so run \
             `ljos file --json <value> --body <value> --` to make it the body, or see \
             `ljos file --help`.",
        ),
        (
            &["file", "--verbose", "t", "--", "--verbose"],
            "ljos: file got the extra word --verbose after its title, so run \
             `ljos file --verbose <value> --body <value> --` to make it the body, or see \
             `ljos file --help`.",
        ),
        (
            &["show", "demo-1", "--json", "--", "--json"],
            "ljos: show got the extra word --json, so run `ljos show --help`.",
        ),
    ] {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert_eq!(one_line(&out.stderr), want, "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{said}");
    }
    let out = home.run(&["notes", "proj-1", ""], &[]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert_eq!(
        one_line(&out.stderr),
        "ljos: notes got an empty word, so run `ljos notes --help`.",
        "{said}"
    );
    assert!(out.stdout.is_empty(), "{said}");
}

/// A title after `--` that reads like `--from` conflicts with the `--from`
/// before it. clap reports a conflict, not an extra word, so the line used
/// to be clap's own error. It is the extra-word line now, exit 2.
/// A conflict between flags before the `--` keeps clap's error.
#[test]
fn a_from_copy_after_the_separator_is_extra_and_other_conflicts_keep_clap() {
    let home = Home::new();
    let out = home.run(&["file", "--from", "rows.jsonl", "--", "--from"], &[]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert_eq!(
        one_line(&out.stderr),
        "ljos: file got the extra word --from, so run `ljos file --help`.",
        "{said}"
    );
    assert!(out.stdout.is_empty(), "{said}");
    assert!(!said.contains("cannot be used with"), "{said}");
    let out = home.run(
        &["file", "--from", "rows.jsonl", "--json", "--", "--x"],
        &[],
    );
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(said.contains("cannot be used with"), "{said}");
    assert!(!said.contains("ljos: file got"), "{said}");
}

/// After `file --from rows.jsonl --`, a plain word keeps clap's conflict
/// error. `-` and a second `--` are dash words, so each gets its own
/// extra-word line, exit 2.
#[test]
fn a_plain_word_after_the_from_separator_keeps_clap_and_dash_words_are_extra() {
    let home = Home::new();
    let out = home.run(&["file", "--from", "rows.jsonl", "--", "title"], &[]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(out.stdout.is_empty(), "{said}");
    assert!(said.contains("cannot be used with"), "{said}");
    assert!(!said.contains("ljos: file got"), "{said}");
    for (word, line) in [
        (
            "-",
            "ljos: file got the extra word -, so run `ljos file --help`.",
        ),
        (
            "--",
            "ljos: file got a second --, so run `ljos file --help`.",
        ),
    ] {
        let out = home.run(&["file", "--from", "rows.jsonl", "--", word], &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{said}");
        assert!(out.stdout.is_empty(), "{said}");
        assert_eq!(one_line(&out.stderr), line, "{said}");
    }
}

/// A dash word right after `--body` names the joined form.
/// A misspelled flag still names the closest real flag.
#[test]
fn a_dash_value_after_body_names_the_joined_form() {
    let home = Home::new();
    let out = home.run(&["file", "-p", "demo", "--body", "--hello", "title"], &[]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(out.stdout.is_empty(), "{said}");
    assert_eq!(
        one_line(&out.stderr),
        "ljos: file read --hello as a flag, so write `--body=--hello` to give --body that value.",
        "{said}"
    );
    let out = home.run(
        &["file", "-p", "demo", "--body", "b", "--prioritty", "A", "t"],
        &[],
    );
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(out.stdout.is_empty(), "{said}");
    assert_eq!(
        one_line(&out.stderr),
        "ljos: file has no flag --prioritty, and the closest is --priority, so run \
         `ljos file -p <value> --body <value> --priority <value>`.",
        "{said}"
    );
    let out = home.run(&["file", "-p", "demo", "--body", "--json", "title"], &[]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(out.stdout.is_empty(), "{said}");
    assert_eq!(
        one_line(&out.stderr),
        "ljos: file read --json as a flag, so write `--body=--json` to give --body that value.",
        "{said}"
    );
}

/// A lesson word after the finish separator is an extra word.
#[test]
fn a_lesson_copy_after_the_finish_separator_is_extra() {
    let home = Home::new();
    let out = home.run(
        &["finish", "Rig-0000", "--lesson", "words", "--", "--lesson"],
        &[],
    );
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(out.stdout.is_empty(), "{said}");
    assert_eq!(
        one_line(&out.stderr),
        "ljos: finish got the extra word --lesson, so run `ljos finish --help`.",
        "{said}"
    );
}

/// A bare `--` after `--body` is no value, so clap's error stays.
#[test]
fn a_bare_separator_after_body_keeps_clap() {
    let home = Home::new();
    for args in [
        &["file", "-p", "demo", "--body", "--", "title"][..],
        &["file", "-p", "demo", "--body", "--"][..],
    ] {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{said}");
        assert!(out.stdout.is_empty(), "{said}");
        assert!(
            said.contains("a value is required for '--body <BODY>'"),
            "{said}"
        );
        assert!(!said.contains("ljos: file read"), "{said}");
    }
}

/// A switch before `--body`, or an earlier copy of the dash word, keeps the
/// joined-form line for the flag clap names.
#[test]
fn a_switch_before_body_keeps_the_joined_form() {
    let home = Home::new();
    for args in [
        &["file", "-p", "demo", "--top", "--body", "--json", "title"][..],
        &["file", "-p", "demo", "--json", "--body", "--json", "title"][..],
    ] {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{said}");
        assert!(out.stdout.is_empty(), "{said}");
        assert_eq!(
            one_line(&out.stderr),
            "ljos: file read --json as a flag, so write `--body=--json` to give --body that value.",
            "{said}"
        );
    }
}

/// A switch, or a flag with a value of its own, after `--priority` means the
/// priority was left out, so clap's error stays. A repeated `--body` is the
/// same.
#[test]
fn a_value_flag_after_priority_keeps_clap() {
    let home = Home::new();
    for args in [
        &["file", "-p", "demo", "--priority", "--body", "--hello", "t"][..],
        &["file", "-p", "demo", "--priority", "--body=--hello", "t"][..],
        &["file", "-p", "demo", "--priority", "--body", "text", "t"][..],
        &["file", "-p", "demo", "--priority", "--json", "t"][..],
        &["file", "-p", "demo", "--priority", "--verbose", "t"][..],
    ] {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{said}");
        assert!(out.stdout.is_empty(), "{said}");
        assert!(
            said.contains("a value is required for '--priority <PRIORITY>'"),
            "{said}"
        );
        assert!(!said.contains("ljos: file read"), "{said}");
    }
    let out = home.run(&["file", "-p", "demo", "--body", "--body", "t"], &[]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(out.stdout.is_empty(), "{said}");
    assert!(
        said.contains("a value is required for '--body <BODY>'"),
        "{said}"
    );
}

/// A dash word right after `--tags` or `--parent` names the joined form,
/// as it does after `--body`.
/// A flag that takes no dash word gets no joined form.
/// `an_unknown_word_after_a_limited_value_flag_gets_no_joined_form` covers
/// that.
#[test]
fn a_dash_value_after_a_value_flag_names_the_joined_form() {
    let home = Home::new();
    for (flag, word) in [
        ("--tags", "--foo"),
        ("--parent", "--x"),
        ("--tags", "--json"),
        ("--parent", "--json"),
    ] {
        let out = home.run(&["file", "-p", "demo", flag, word, "title"], &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{said}");
        assert!(out.stdout.is_empty(), "{said}");
        assert_eq!(
            one_line(&out.stderr),
            format!(
                "ljos: file read {word} as a flag, so write `{flag}={word}` \
                 to give {flag} that value."
            ),
            "{said}"
        );
    }
}

/// A flag with a value of its own after `--tags` or `--parent` means the
/// value was left out, so clap's error stays, as it does after `--priority`.
#[test]
fn a_value_flag_after_tags_or_parent_keeps_clap() {
    let home = Home::new();
    for (named, args) in [
        (
            "'--tags <TAGS>'",
            &["file", "-p", "demo", "--tags", "--priority", "A", "t"][..],
        ),
        (
            "'--parent <PARENT>'",
            &["file", "-p", "demo", "--parent", "--tags", "x", "t"][..],
        ),
    ] {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{said}");
        assert!(out.stdout.is_empty(), "{said}");
        assert!(
            said.contains(&format!("a value is required for {named}")),
            "{said}"
        );
        assert!(!said.contains("ljos: file read"), "{said}");
    }
}

/// clap names `--project` when `-p` has no value. No pair in the words has
/// `--project` on its left, so there is no joined-form line for `--body`.
#[test]
fn a_short_project_flag_with_no_value_keeps_clap() {
    let home = Home::new();
    let out = home.run(&["file", "-p", "--top", "--body", "--json", "title"], &[]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(out.stdout.is_empty(), "{said}");
    assert!(
        said.contains("a value is required for '--project <PROJECT>'"),
        "{said}"
    );
    assert!(!said.contains("ljos: file read"), "{said}");
    assert!(!said.contains("--body=--json"), "{said}");
}

/// A short value flag before the dash word is no joined form, so the
/// unknown-flag line stays.
#[test]
fn a_dash_word_after_a_short_value_flag_keeps_the_flag_line() {
    let home = Home::new();
    for args in [
        &["file", "-p", "demo", "-t", "--bogus", "title"][..],
        &["file", "-p", "--bogus", "title"][..],
    ] {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{said}");
        assert_eq!(
            one_line(&out.stderr),
            "ljos: file has no flag --bogus, so run `ljos file --help`.",
            "{args:?}\n{said}"
        );
    }
}

/// A joined copy before the `--` is the flag clap names, and the same word
/// after it has a value flag on its left. That flag is past the `--`, so no
/// joined form is named.
#[test]
fn a_dash_word_after_the_separator_gets_no_joined_form() {
    let home = Home::new();
    let args = ["file", "--bogus=foo", "--", "--body", "--bogus"];
    let out = home.run(&args, &[]);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(out.stdout.is_empty(), "{said}");
    assert_eq!(
        one_line(&out.stderr),
        "ljos: file has no flag --bogus, so run `ljos file --help`.",
        "{said}"
    );
}

/// A misspelled flag right after `--body` names the closest flag, not the
/// joined form.
#[test]
fn a_misspelled_flag_after_body_names_the_closest_flag() {
    let home = Home::new();
    let out = home.run(
        &["file", "-p", "demo", "--body", "--prioritty", "A", "t"],
        &[],
    );
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(out.stdout.is_empty(), "{said}");
    assert!(
        one_line(&out.stderr)
            .starts_with("ljos: file has no flag --prioritty, and the closest is --priority,"),
        "{said}"
    );
}

/// A switch after a flag that takes no dash word means the value was left
/// out, so clap's error stays.
/// `--priority` is that case in `a_value_flag_after_priority_keeps_clap`.
/// `ready` has no `--verbose`, so that row uses `--json`, a switch it takes.
#[test]
fn a_switch_after_a_limited_value_flag_keeps_clap() {
    let home = Home::new();
    let rows: &[(&[&str], &str, &str)] = &[
        (
            &["file", "-p", "demo", "--type", "--json", "t"],
            "'--type <KIND>'",
            "file",
        ),
        (
            &["file", "-p", "demo", "--quorum", "--json", "t"],
            "'--quorum <N>'",
            "file",
        ),
        (
            &["file", "-p", "demo", "--deadline", "--json", "t"],
            "'--deadline <RFC3339>'",
            "file",
        ),
        (
            &["note", "proj-1a2b", "--file", "LAND.md", "--kind", "--json"],
            "'--kind <KIND>'",
            "note",
        ),
        (&["list", "--limit", "--json"], "'--limit <N>'", "list"),
        (&["ready", "--limit", "--json"], "'--limit <N>'", "ready"),
    ];
    for (args, name, verb) in rows {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert!(
            said.contains(&format!("a value is required for {name}")),
            "{args:?}\n{said}"
        );
        assert!(
            !said.contains(&format!("ljos: {verb} read")),
            "{args:?}\n{said}"
        );
        assert!(!said.contains("=--"), "{args:?}\n{said}");
    }
}

/// An unknown word after a flag that takes no dash word gets the
/// unknown-flag line. The line names the verb's help.
/// A word close to a real flag gets that same line.
#[test]
fn an_unknown_word_after_a_limited_value_flag_gets_no_joined_form() {
    let home = Home::new();
    let rows: &[(&[&str], &str)] = &[
        (
            &["file", "-p", "demo", "--priority", "--bogus", "t"],
            "ljos: file has no flag --bogus, so run `ljos file --help`.",
        ),
        (
            &["file", "-p", "demo", "--priority", "--1", "t"],
            "ljos: file has no flag <flag>, so run `ljos file --help`.",
        ),
        (
            &["file", "-p", "demo", "--type", "--bogus", "t"],
            "ljos: file has no flag --bogus, so run `ljos file --help`.",
        ),
        (
            &["file", "-p", "demo", "--type", "--1", "t"],
            "ljos: file has no flag <flag>, so run `ljos file --help`.",
        ),
        (
            &[
                "note",
                "proj-1a2b",
                "--file",
                "LAND.md",
                "--kind",
                "--bogus",
            ],
            "ljos: note has no flag --bogus, so run `ljos note --help`.",
        ),
        (
            &["note", "proj-1a2b", "--file", "LAND.md", "--kind", "--1"],
            "ljos: note has no flag <flag>, so run `ljos note --help`.",
        ),
        (
            &["file", "-p", "demo", "--quorum", "--bogus", "t"],
            "ljos: file has no flag --bogus, so run `ljos file --help`.",
        ),
        (
            &["file", "-p", "demo", "--quorum", "--1", "t"],
            "ljos: file has no flag <flag>, so run `ljos file --help`.",
        ),
        (
            &["file", "-p", "demo", "--deadline", "--bogus", "t"],
            "ljos: file has no flag --bogus, so run `ljos file --help`.",
        ),
        (
            &["file", "-p", "demo", "--deadline", "--1", "t"],
            "ljos: file has no flag <flag>, so run `ljos file --help`.",
        ),
        (
            &["list", "--limit", "--bogus"],
            "ljos: list has no flag --bogus, so run `ljos list --help`.",
        ),
        (
            &["list", "--limit", "--1"],
            "ljos: list has no flag <flag>, so run `ljos list --help`.",
        ),
    ];
    for (args, line) in rows {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(one_line(&out.stderr), *line, "{args:?}\n{said}");
        assert!(!said.contains("=--"), "{args:?}\n{said}");
    }
}

/// A switch after `--quorum` or `--deadline` on `consensus` means the value
/// was left out, so clap's error stays. `--deadline` requires `--quorum`.
#[test]
fn a_switch_after_quorum_or_deadline_on_consensus_keeps_clap() {
    let home = Home::new();
    let rows: &[(&[&str], &str)] = &[
        (
            &["consensus", "proj-1a2b", "--quorum", "--json"],
            "'--quorum <N>'",
        ),
        (
            &[
                "consensus",
                "proj-1a2b",
                "--quorum",
                "2",
                "--deadline",
                "--json",
            ],
            "'--deadline <RFC3339>'",
        ),
    ];
    for (args, name) in rows {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert!(
            said.contains(&format!("a value is required for {name}")),
            "{args:?}\n{said}"
        );
        assert!(!said.contains("ljos: consensus read"), "{args:?}\n{said}");
        assert!(!said.contains("=--"), "{args:?}\n{said}");
    }
}

/// An unknown word after `--quorum` or `--deadline` on `consensus` gets the
/// unknown-flag line. `--1` is printed as `<flag>`.
#[test]
fn an_unknown_word_after_quorum_or_deadline_on_consensus_gets_the_unknown_flag_line() {
    let home = Home::new();
    let rows: &[(&[&str], &str)] = &[
        (
            &["consensus", "proj-1a2b", "--quorum", "--bogus"],
            "ljos: consensus has no flag --bogus, so run `ljos consensus --help`.",
        ),
        (
            &["consensus", "proj-1a2b", "--quorum", "--1"],
            "ljos: consensus has no flag <flag>, so run `ljos consensus --help`.",
        ),
        (
            &[
                "consensus",
                "proj-1a2b",
                "--quorum",
                "2",
                "--deadline",
                "--bogus",
            ],
            "ljos: consensus has no flag --bogus, so run `ljos consensus --help`.",
        ),
        (
            &[
                "consensus",
                "proj-1a2b",
                "--quorum",
                "2",
                "--deadline",
                "--1",
            ],
            "ljos: consensus has no flag <flag>, so run `ljos consensus --help`.",
        ),
    ];
    for (args, line) in rows {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(one_line(&out.stderr), *line, "{args:?}\n{said}");
        assert!(!said.contains("=--"), "{args:?}\n{said}");
        assert!(!said.contains("closest"), "{args:?}\n{said}");
    }
}

/// A switch after `--limit` means the count was left out, so clap's error
/// stays. These verbs are the ones besides `list` and `ready`.
/// `conflicts` has no `--json`. `--help` is the switch it takes, and the
/// missing count is still clap's error.
/// `hook` has no `--json`. `--prompt` is a switch it takes.
/// A flag `HookFast` rejects falls through to the full parser, so `hook`
/// prints the same clap error as the other verbs.
#[test]
fn a_switch_after_limit_on_the_other_verbs_keeps_clap() {
    let home = Home::new();
    let rows: &[(&[&str], &str)] = &[
        (&["search", "--limit", "--json"], "'--limit <LIMIT>'"),
        (
            &["timeline", "proj-1a2b", "--limit", "--json"],
            "'--limit <LIMIT>'",
        ),
        (&["conflicts", "--limit", "--help"], "'--limit <LIMIT>'"),
        (&["hubs", "--limit", "--json"], "'--limit <LIMIT>'"),
        (
            &["tracker", "log", "--limit", "--json"],
            "'--limit <LIMIT>'",
        ),
        (&["hook", "--limit", "--prompt"], "'--limit <LIMIT>'"),
    ];
    for (args, name) in rows {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert!(
            said.contains(&format!("a value is required for {name}")),
            "{args:?}\n{said}"
        );
        assert!(!said.contains("read --"), "{args:?}\n{said}");
        assert!(!said.contains("=--"), "{args:?}\n{said}");
    }
}

/// An unknown word after `--limit` on these verbs gets the unknown-flag
/// line. `--1` is printed as `<flag>`.
/// `hook` prints that line too: a flag `HookFast` rejects falls through to
/// the full parser.
#[test]
fn an_unknown_word_after_limit_on_the_other_verbs_gets_the_unknown_flag_line() {
    let home = Home::new();
    let rows: &[(&[&str], &str)] = &[
        (
            &["search", "--limit", "--bogus"],
            "ljos: search has no flag --bogus, so run `ljos search --help`.",
        ),
        (
            &["search", "--limit", "--1"],
            "ljos: search has no flag <flag>, so run `ljos search --help`.",
        ),
        (
            &["timeline", "proj-1a2b", "--limit", "--bogus"],
            "ljos: timeline has no flag --bogus, so run `ljos timeline --help`.",
        ),
        (
            &["timeline", "proj-1a2b", "--limit", "--1"],
            "ljos: timeline has no flag <flag>, so run `ljos timeline --help`.",
        ),
        (
            &["conflicts", "--limit", "--bogus"],
            "ljos: conflicts has no flag --bogus, so run `ljos conflicts --help`.",
        ),
        (
            &["conflicts", "--limit", "--1"],
            "ljos: conflicts has no flag <flag>, so run `ljos conflicts --help`.",
        ),
        (
            &["hubs", "--limit", "--bogus"],
            "ljos: hubs has no flag --bogus, so run `ljos hubs --help`.",
        ),
        (
            &["hubs", "--limit", "--1"],
            "ljos: hubs has no flag <flag>, so run `ljos hubs --help`.",
        ),
        (
            &["tracker", "log", "--limit", "--bogus"],
            "ljos: tracker log has no flag --bogus, so run `ljos tracker log --help`.",
        ),
        (
            &["tracker", "log", "--limit", "--1"],
            "ljos: tracker log has no flag <flag>, so run `ljos tracker log --help`.",
        ),
        (
            &["hook", "--limit", "--bogus"],
            "ljos: hook has no flag --bogus, so run `ljos hook --help`.",
        ),
        (
            &["hook", "--limit", "--1"],
            "ljos: hook has no flag <flag>, so run `ljos hook --help`.",
        ),
    ];
    for (args, line) in rows {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(one_line(&out.stderr), *line, "{args:?}\n{said}");
        assert!(!said.contains("=--"), "{args:?}\n{said}");
        assert!(!said.contains("closest"), "{args:?}\n{said}");
    }
}

fn value_refused(verb: &str, flag: &str) -> String {
    format!(
        "{verb}: {flag} does not accept that value. \
         The values it takes are in `ljos {verb} --help`."
    )
}

fn no_such_flag(verb: &str, word: &str) -> String {
    format!("ljos: {verb} has no flag {word}, so run `ljos {verb} --help`.")
}

/// A negative number after a flag that refuses one is a bad value.
/// The line is the one a joined form such as `--limit=-1` already prints.
/// The flag is named as it was typed.
#[test]
fn a_negative_number_after_a_value_flag_is_refused() {
    let home = Home::new();
    let rows: &[(&[&str], &str, &str)] = &[
        (&["list", "--limit", "-1"], "list", "--limit"),
        (&["list", "--limit", "-0"], "list", "--limit"),
        (&["list", "--limit", "-15"], "list", "--limit"),
        (&["list", "--limit", "-0.5"], "list", "--limit"),
        (&["list", "-n", "-5"], "list", "-n"),
        (&["list", "-n", "-0"], "list", "-n"),
        (&["ready", "--limit", "-1"], "ready", "--limit"),
        (&["ready", "--limit", "-0"], "ready", "--limit"),
        (&["ready", "-n", "-5"], "ready", "-n"),
        (&["ready", "-n", "-0"], "ready", "-n"),
        (&["search", "--limit", "-3", "x"], "search", "--limit"),
        (&["search", "--limit", "-0", "x"], "search", "--limit"),
        (
            &["timeline", "proj-1a2b", "--limit", "-1"],
            "timeline",
            "--limit",
        ),
        (
            &["timeline", "proj-1a2b", "--limit", "-0"],
            "timeline",
            "--limit",
        ),
        (&["conflicts", "--limit", "-1"], "conflicts", "--limit"),
        (&["conflicts", "--limit", "-0"], "conflicts", "--limit"),
        (&["hubs", "--limit", "-1"], "hubs", "--limit"),
        (&["hubs", "--limit", "-0"], "hubs", "--limit"),
        (
            &["file", "-p", "demo", "--priority", "-1", "t"],
            "file",
            "--priority",
        ),
        (
            &["note", "proj-1a2b", "--file", "x", "--kind", "-1"],
            "note",
            "--kind",
        ),
    ];
    for (args, verb, flag) in rows {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(
            one_line(&out.stderr),
            value_refused(verb, flag),
            "{args:?}\n{said}"
        );
    }
    let spaced = home.run(&["list", "--limit", "-1"], &[]);
    let joined = home.run(&["list", "--limit=-1"], &[]);
    let spaced_said = text(&spaced);
    let joined_said = text(&joined);
    assert_eq!(spaced.status.code(), Some(2), "{spaced_said}");
    assert_eq!(joined.status.code(), Some(2), "{joined_said}");
    assert!(spaced.stdout.is_empty(), "{spaced_said}");
    assert!(joined.stdout.is_empty(), "{joined_said}");
    assert_eq!(
        one_line(&spaced.stderr),
        one_line(&joined.stderr),
        "{spaced_said}{joined_said}"
    );
    let spaced_zero = home.run(&["list", "--limit", "-0"], &[]);
    let joined_zero = home.run(&["list", "--limit=-0"], &[]);
    let spaced_zero_said = text(&spaced_zero);
    let joined_zero_said = text(&joined_zero);
    assert_eq!(spaced_zero.status.code(), Some(2), "{spaced_zero_said}");
    assert_eq!(joined_zero.status.code(), Some(2), "{joined_zero_said}");
    assert!(spaced_zero.stdout.is_empty(), "{spaced_zero_said}");
    assert!(joined_zero.stdout.is_empty(), "{joined_zero_said}");
    assert_eq!(
        one_line(&spaced_zero.stderr),
        one_line(&joined_zero.stderr),
        "{spaced_zero_said}{joined_zero_said}"
    );
    assert_eq!(
        one_line(&spaced_zero.stderr),
        value_refused("list", "--limit"),
        "{spaced_zero_said}"
    );
}

/// A number a signed flag took does not hide a refused number after it.
/// Clap names `-15` and `-1` both as `-1`, so the earlier value shares the
/// word clap names.
/// A word the signed flag did not take, such as `-1x`, keeps the no-flag
/// line.
#[test]
fn a_taken_number_before_a_refused_one_still_names_the_flag() {
    let home = Home::new();
    let refused: &[(&[&str], &str, &str)] = &[
        (
            &["search", "x", "--min-score", "-1", "--limit", "-1"],
            "search",
            "--limit",
        ),
        (
            &["search", "x", "--min-score", "-15", "--limit", "-1"],
            "search",
            "--limit",
        ),
        (
            &["search", "x", "--min-score", "-10", "--limit", "-12"],
            "search",
            "--limit",
        ),
        (
            &["search", "x", "--min-score", "-1.", "--limit", "-1"],
            "search",
            "--limit",
        ),
        (
            &["search", "x", "--min-score", "-1", "-n", "-1"],
            "search",
            "-n",
        ),
        (
            &[
                "file",
                "-p",
                "demo",
                "--type",
                "-1",
                "--priority",
                "-1",
                "t",
            ],
            "file",
            "--priority",
        ),
        (
            &[
                "file",
                "-p",
                "demo",
                "--deadline",
                "-15",
                "--priority",
                "-1",
                "t",
            ],
            "file",
            "--priority",
        ),
    ];
    for (args, verb, flag) in refused {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(
            one_line(&out.stderr),
            value_refused(verb, flag),
            "{args:?}\n{said}"
        );
    }
    let kept: &[(&[&str], &str)] = &[
        (
            &["search", "x", "--min-score", "-1x", "--limit", "-1"],
            "search",
        ),
        (
            &[
                "file",
                "-p",
                "demo",
                "--body",
                "-1",
                "--priority",
                "-1",
                "t",
            ],
            "file",
        ),
        (&["list", "-1", "--limit", "-1"], "list"),
    ];
    for (args, verb) in kept {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(
            one_line(&out.stderr),
            no_such_flag(verb, "<flag>"),
            "{args:?}\n{said}"
        );
    }
}

/// A dash word that is not a whole negative number keeps the no-flag line.
/// So does a number with no flag before it, a switch before it, a value
/// joined onto the flag, and a text flag such as `--body`.
/// A signed flag such as `--min-score` takes the number as its value instead.
/// The word in the line is the one the no-flag line already prints.
#[test]
fn a_negative_number_that_is_not_a_value_keeps_the_no_flag_line() {
    let home = Home::new();
    let rows: &[(&[&str], &str, &str)] = &[
        (&["list", "--limit", "-x"], "list", "-x"),
        (&["list", "--json", "-1"], "list", "<flag>"),
        (&["list", "-1"], "list", "<flag>"),
        (&["list", "-1", "--limit", "-1"], "list", "<flag>"),
        (&["list", "-n5", "-1"], "list", "<flag>"),
        (&["list", "--limit", "-1x"], "list", "<flag>"),
        (
            &["file", "-p", "demo", "--body", "-5", "t"],
            "file",
            "<flag>",
        ),
    ];
    for (args, verb, word) in rows {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(
            one_line(&out.stderr),
            no_such_flag(verb, word),
            "{args:?}\n{said}"
        );
    }
}

/// A spaced negative number on a flag that takes one matches the joined form.
/// Neither form says that the flag does not accept that value.
/// Both forms hand the same number to the handler, so the lines match.
#[test]
fn a_spaced_negative_on_a_taking_flag_matches_the_joined_form() {
    let rows: &[(&[&str], &[&str])] = &[
        (
            &["search", "x", "--min-score", "-0"],
            &["search", "x", "--min-score=-0"],
        ),
        (
            &["search", "x", "--min-score", "-0.0"],
            &["search", "x", "--min-score=-0.0"],
        ),
        (
            &["search", "x", "--min-score", "-0.5"],
            &["search", "x", "--min-score=-0.5"],
        ),
        (
            &["memories", "prune", "--stale", "--days", "-1"],
            &["memories", "prune", "--stale", "--days=-1"],
        ),
        (
            &["memories", "prune", "--stale", "--days", "-0"],
            &["memories", "prune", "--stale", "--days=-0"],
        ),
        (
            &["release", "--stale", "--days", "-0"],
            &["release", "--stale", "--days=-0"],
        ),
        (
            &[
                "consensus",
                "proj-1a2b",
                "--quorum",
                "1",
                "--deadline",
                "-1",
            ],
            &["consensus", "proj-1a2b", "--quorum", "1", "--deadline=-1"],
        ),
        (&["persona", "--anchor", "-0"], &["persona", "--anchor=-0"]),
        (&["finish", "--beta", "-0"], &["finish", "--beta=-0"]),
        (
            &["learn", "proj-1a2b", "--share", "-0"],
            &["learn", "proj-1a2b", "--share=-0"],
        ),
        (
            &["file", "-p", "demo", "--type", "-1", "t"],
            &["file", "-p", "demo", "--type=-1", "t"],
        ),
        (
            &[
                "file",
                "-p",
                "demo",
                "--quorum",
                "1",
                "--deadline",
                "-1",
                "t",
            ],
            &["file", "-p", "demo", "--quorum", "1", "--deadline=-1", "t"],
        ),
    ];
    for (spaced, joined) in rows {
        // A fresh home for each form. A write records the seat hint once,
        // so a second run on the same home drops that line.
        let left = Home::new().run(spaced, &[]);
        let right = Home::new().run(joined, &[]);
        let left_said = text(&left);
        let right_said = text(&right);
        assert!(
            !left_said.contains("does not accept that value"),
            "{spaced:?}\n{left_said}"
        );
        assert!(
            !right_said.contains("does not accept that value"),
            "{joined:?}\n{right_said}"
        );
        assert_eq!(
            left.status.code(),
            right.status.code(),
            "{spaced:?}\n{left_said}{right_said}"
        );
        assert_eq!(
            left.stdout, right.stdout,
            "{spaced:?}\n{left_said}{right_said}"
        );
        assert_eq!(
            left.stderr, right.stderr,
            "{spaced:?}\n{left_said}{right_said}"
        );
    }
}

/// A spaced negative on a duration flag names that flag.
/// The joined form keeps the handler line.
/// A text flag keeps the no-flag line.
#[test]
fn a_spaced_negative_on_a_duration_flag_names_that_flag() {
    let home = Home::new();
    let rows: &[(&[&str], &str, &str)] = &[
        (&["reap", "--idle", "-5m"], "reap", "--idle"),
        (&["reap", "--idle", "-2"], "reap", "--idle"),
        (&["reap", "--idle", "-5x"], "reap", "--idle"),
        (
            &["release", "--stale", "--older-than", "-1d"],
            "release",
            "--older-than",
        ),
        (
            &["release", "--stale", "--older-than", "-2"],
            "release",
            "--older-than",
        ),
        (
            &["release", "--stale", "--older-than", "-1x"],
            "release",
            "--older-than",
        ),
        (&["habit", "steps", "--every", "-2d"], "habit", "--every"),
        (&["habit", "steps", "--every", "-2"], "habit", "--every"),
        (&["habit", "steps", "--every", "-5x"], "habit", "--every"),
    ];
    for (args, verb, flag) in rows {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(
            one_line(&out.stderr),
            value_refused(verb, flag),
            "{args:?}\n{said}"
        );
    }
    let joined: &[(&[&str], &str)] = &[
        (
            &["reap", "--idle=-5m"],
            "reap: --idle wants a number and s, m, h or d",
        ),
        (
            &["reap", "--idle=-2"],
            "reap: --idle wants a number and s, m, h or d",
        ),
        (
            &["reap", "--idle=-5x"],
            "reap: --idle wants a number and s, m, h or d",
        ),
        (
            &["release", "--stale", "--older-than=-1d"],
            "release: --older-than wants a duration such as 900, 15m, 6h or 2d",
        ),
        (
            &["release", "--stale", "--older-than=-2"],
            "release: --older-than wants a duration such as 900, 15m, 6h or 2d",
        ),
        (
            &["release", "--stale", "--older-than=-1x"],
            "release: --older-than wants a duration such as 900, 15m, 6h or 2d",
        ),
        (
            &["habit", "steps", "3", "--every=-2"],
            "habit: --every must be positive",
        ),
        (
            &["habit", "steps", "3", "--every=-2d"],
            "habit: --every must be positive",
        ),
        (
            &["habit", "steps", "3", "--every=-5x"],
            "habit: unknown unit \"x\" in --every; write d, h, w, m or s",
        ),
    ];
    for (args, line) in joined {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(1), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(one_line(&out.stderr), *line, "{args:?}\n{said}");
    }
    for args in [
        &["habit", "steps", "--every=-2"][..],
        &["habit", "steps", "--every=-2d"][..],
        &["habit", "steps", "--every=-5x"][..],
    ] {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(1), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        let line = one_line(&out.stderr);
        assert!(
            !line.contains("does not accept that value"),
            "{args:?}\n{said}"
        );
    }
    let plain: &[(&[&str], &str, &str)] = &[
        (
            &["file", "-p", "demo", "--body", "-5m", "t"],
            "file",
            "<flag>",
        ),
        (&["habit", "steps", "--unit", "-3"], "habit", "<flag>"),
        (&["list", "--limit", "-1x"], "list", "<flag>"),
    ];
    for (args, verb, word) in plain {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(
            one_line(&out.stderr),
            no_such_flag(verb, word),
            "{args:?}\n{said}"
        );
    }
}

/// A spaced number on the habit reading matches the form after `--`.
/// The trust weight does the same.
/// `habit -3` and `trust -0.5 bob 0.5` keep the no-flag line.
#[test]
fn a_spaced_negative_on_a_number_word_matches_the_separator_form() {
    let pairs: &[(&[&str], &[&str])] = &[
        (&["habit", "steps", "-3"], &["habit", "steps", "--", "-3"]),
        (
            &["trust", "alice", "bob", "-0.5"],
            &["trust", "alice", "bob", "--", "-0.5"],
        ),
    ];
    for (spaced, dashed) in pairs {
        let left = Home::new().run(spaced, &[]);
        let right = Home::new().run(dashed, &[]);
        let left_said = text(&left);
        let right_said = text(&right);
        assert_eq!(
            left.status.code(),
            right.status.code(),
            "{spaced:?}\n{left_said}{right_said}"
        );
        assert_eq!(
            left.stdout, right.stdout,
            "{spaced:?}\n{left_said}{right_said}"
        );
        assert_eq!(
            left.stderr, right.stderr,
            "{spaced:?}\n{left_said}{right_said}"
        );
        assert!(
            !left_said.contains("does not accept that value"),
            "{spaced:?}\n{left_said}"
        );
    }
    let home = Home::new();
    let kept: &[(&[&str], &str)] = &[
        (&["habit", "-3"], "habit"),
        (&["habit", "-3", "--every", "-2"], "habit"),
        (&["habit", "-3", "--every", "-2d"], "habit"),
        (&["trust", "-0.5", "bob", "0.5"], "trust"),
    ];
    for (args, verb) in kept {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(
            one_line(&out.stderr),
            no_such_flag(verb, "<flag>"),
            "{args:?}\n{said}"
        );
    }
}

/// An earlier number that shares clap's prefix does not hide a duration flag.
/// The line names that flag and does not use the no-flag line.
/// The earlier number is a reading or a value a signed flag took.
#[test]
fn an_earlier_number_does_not_hide_a_refused_duration_flag() {
    let home = Home::new();
    let rows: &[(&[&str], &str, &str)] = &[
        (
            &["habit", "steps", "-2", "--every", "-2d"],
            "habit",
            "--every",
        ),
        (
            &["habit", "steps", "-2", "--every", "-2"],
            "habit",
            "--every",
        ),
        (
            &["release", "--stale", "--days", "-1", "--older-than", "-1d"],
            "release",
            "--older-than",
        ),
        (
            &["release", "--stale", "--days", "-15", "--older-than", "-1d"],
            "release",
            "--older-than",
        ),
        (
            &["release", "--stale", "--days", "-1", "--older-than", "-15d"],
            "release",
            "--older-than",
        ),
        (
            &["release", "--stale", "--days", "-5", "--older-than", "-5m"],
            "release",
            "--older-than",
        ),
        (
            &["release", "--stale", "--days", "-1", "--older-than", "-1x"],
            "release",
            "--older-than",
        ),
    ];
    for (args, verb, flag) in rows {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(
            one_line(&out.stderr),
            value_refused(verb, flag),
            "{args:?}\n{said}"
        );
        assert!(!said.contains("has no flag"), "{args:?}\n{said}");
    }
}

/// A word near `help`, or a near-miss of another flag, after a flag that
/// takes no dash word gets the unknown-flag line.
/// The output does not name a closest flag.
#[test]
fn a_word_near_a_flag_after_a_limited_value_flag_gets_the_unknown_flag_line() {
    let home = Home::new();
    let rows: &[(&[&str], &str)] = &[
        (
            &["list", "--limit", "--hello"],
            "ljos: list has no flag --hello, so run `ljos list --help`.",
        ),
        (
            &["list", "--limit", "--lmit"],
            "ljos: list has no flag --lmit, so run `ljos list --help`.",
        ),
        (
            &["list", "--limit", "--jsno"],
            "ljos: list has no flag --jsno, so run `ljos list --help`.",
        ),
        (
            &["file", "-p", "demo", "--type", "--hello", "t"],
            "ljos: file has no flag --hello, so run `ljos file --help`.",
        ),
        (
            &["file", "-p", "demo", "--priority", "--bodi", "t"],
            "ljos: file has no flag --bodi, so run `ljos file --help`.",
        ),
    ];
    for (args, line) in rows {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(one_line(&out.stderr), *line, "{args:?}\n{said}");
        assert!(!said.contains("closest"), "{args:?}\n{said}");
        assert!(!said.contains("=--"), "{args:?}\n{said}");
    }
}

/// An unknown word after a numeric flag, other than `--limit` and
/// `--quorum`, gets the unknown-flag line for that verb.
/// The joined form is not named.
#[test]
fn a_dash_word_after_a_numeric_value_flag_gets_no_joined_form() {
    let home = Home::new();
    let rows: &[(&[&str], &str)] = &[
        (
            &["memories", "prune", "--stale", "--days", "--bogus"],
            "ljos: memories prune has no flag --bogus, so run `ljos memories prune --help`.",
        ),
        (
            &["wake", "--command", "true", "--timeout", "--bogus"],
            "ljos: wake has no flag --bogus, so run `ljos wake --help`.",
        ),
        (
            &["search", "--min-score", "--bogus"],
            "ljos: search has no flag --bogus, so run `ljos search --help`.",
        ),
        (
            &["flow", "--window", "--bogus"],
            "ljos: flow has no flag --bogus, so run `ljos flow --help`.",
        ),
        (
            &["schedule", "--workers", "--bogus"],
            "ljos: schedule has no flag --bogus, so run `ljos schedule --help`.",
        ),
        (
            &["mesh", "up", "--socks-port", "--bogus"],
            "ljos: mesh up has no flag --bogus, so run `ljos mesh up --help`.",
        ),
        (
            &["hook", "--budget-tokens", "--bogus"],
            "ljos: hook has no flag --bogus, so run `ljos hook --help`.",
        ),
        (
            &["vote", "proj-1a2b", "--confidence", "--bogus"],
            "ljos: vote has no flag --bogus, so run `ljos vote --help`.",
        ),
        (
            &["calibrate", "--project", "demo", "--rounds", "--bogus"],
            "ljos: calibrate has no flag --bogus, so run `ljos calibrate --help`.",
        ),
        (
            &["finish", "--beta", "--bogus"],
            "ljos: finish has no flag --bogus, so run `ljos finish --help`.",
        ),
        (
            &[
                "persona", "editor", "--view", "reads", "--anchor", "--bogus",
            ],
            "ljos: persona has no flag --bogus, so run `ljos persona --help`.",
        ),
        (
            &[
                "learn",
                "proj-1a2b",
                "--outcome",
                "keep",
                "--share",
                "--bogus",
            ],
            "ljos: learn has no flag --bogus, so run `ljos learn --help`.",
        ),
    ];
    for (args, line) in rows {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(one_line(&out.stderr), *line, "{args:?}\n{said}");
        assert!(!said.contains("=--"), "{args:?}\n{said}");
        assert!(!said.contains("closest"), "{args:?}\n{said}");
    }
}

/// A short spelling of a flag that takes no dash word is the same case
/// as its long spelling.
/// A word close to a real flag gets the unknown-flag line, not a closest
/// line that repeats the command without the value.
/// The last letter of a short cluster is the one that takes the next word.
#[test]
fn a_word_near_a_flag_after_a_short_no_dash_flag_gets_the_unknown_flag_line() {
    let home = Home::new();
    let rows: &[(&[&str], &str)] = &[
        (
            &["list", "-n", "--hello"],
            "ljos: list has no flag --hello, so run `ljos list --help`.",
        ),
        (
            &["ready", "-n", "--lmit"],
            "ljos: ready has no flag --lmit, so run `ljos ready --help`.",
        ),
        (
            &["search", "-n", "--jsno"],
            "ljos: search has no flag --jsno, so run `ljos search --help`.",
        ),
        (
            &["hubs", "-n", "--hello"],
            "ljos: hubs has no flag --hello, so run `ljos hubs --help`.",
        ),
        (
            &["tracker", "log", "-n", "--hello"],
            "ljos: tracker log has no flag --hello, so run `ljos tracker log --help`.",
        ),
        (
            &["timeline", "proj-1a2b", "-n", "--hello"],
            "ljos: timeline has no flag --hello, so run `ljos timeline --help`.",
        ),
        (
            &["conflicts", "-n", "--hello"],
            "ljos: conflicts has no flag --hello, so run `ljos conflicts --help`.",
        ),
        (
            &["file", "-p", "demo", "-t", "--hello", "t"],
            "ljos: file has no flag --hello, so run `ljos file --help`.",
        ),
        (
            &["file", "-p", "demo", "-qt", "--hello", "t"],
            "ljos: file has no flag --hello, so run `ljos file --help`.",
        ),
    ];
    for (args, line) in rows {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(one_line(&out.stderr), *line, "{args:?}\n{said}");
        assert!(!said.contains("closest"), "{args:?}\n{said}");
        assert!(!said.contains("=--"), "{args:?}\n{said}");
    }
}

/// A switch after a short no-dash flag means the value was left out, so
/// clap's error stays.
#[test]
fn a_switch_after_a_short_no_dash_flag_keeps_clap() {
    let home = Home::new();
    let rows: &[(&[&str], &str)] = &[
        (&["list", "-n", "--json"], "'--limit <N>'"),
        (&["ready", "-n", "--json"], "'--limit <N>'"),
        (&["search", "-n", "--json"], "'--limit <LIMIT>'"),
        (&["conflicts", "-n", "--help"], "'--limit <LIMIT>'"),
        (
            &["file", "-p", "demo", "-t", "--json", "t"],
            "'--type <KIND>'",
        ),
    ];
    for (args, name) in rows {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert!(
            said.contains(&format!("a value is required for {name}")),
            "{args:?}\n{said}"
        );
        assert!(!said.contains("read --"), "{args:?}\n{said}");
        assert!(!said.contains("=--"), "{args:?}\n{said}");
    }
}

/// A short flag that does take a dash word still names the closest flag.
/// A value joined onto a short no-dash flag was supplied, so the closest
/// line stays for the word after it.
/// The line keeps that value as `<value>`, so it does not drop the count.
#[test]
fn a_short_flag_that_takes_a_dash_word_keeps_the_closest_line() {
    let home = Home::new();
    let rows: &[(&[&str], &str)] = &[
        (
            &["file", "-p", "--hello", "title"],
            "ljos: file has no flag --hello, and the closest is --help, \
             so run `ljos file -p --help <value>`.",
        ),
        (
            &["list", "-n5", "--hello"],
            "ljos: list has no flag --hello, and the closest is --help, \
             so run `ljos list -n<value> --help`.",
        ),
        (
            &["file", "-p", "demo", "-t5", "--hello", "t"],
            "ljos: file has no flag --hello, and the closest is --help, \
             so run `ljos file -p <value> -t<value> --help <value>`.",
        ),
    ];
    for (args, line) in rows {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(one_line(&out.stderr), *line, "{args:?}\n{said}");
    }
}

/// A closest-flag line keeps every letter of a short cluster it repeats.
/// `-qp demo` stays `-qp <value>`, and a value joined with `=` stays
/// `-p=<value>`.
#[test]
fn a_closest_line_keeps_a_short_cluster_whole() {
    let home = Home::new();
    let rows: &[(&[&str], &str)] = &[
        (
            &["file", "-qp", "demo", "--bodi", "x", "t"],
            "ljos: file has no flag --bodi, and the closest is --body, \
             so run `ljos file -qp <value> --body <value>`.",
        ),
        (
            &["file", "-p=demo", "--bodi", "x", "t"],
            "ljos: file has no flag --bodi, and the closest is --body, \
             so run `ljos file -p=<value> --body <value>`.",
        ),
    ];
    for (args, line) in rows {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(one_line(&out.stderr), *line, "{args:?}\n{said}");
    }
}

/// Only a flag that takes the next word counts as the flag before a dash
/// word.
/// After a value joined with `=`, or after a switch, the closest line
/// stays, and a switch gets no joined form.
#[test]
fn a_joined_value_or_a_switch_before_a_dash_word_keeps_the_closest_line() {
    let home = Home::new();
    let rows: &[(&[&str], &str)] = &[
        (
            &["list", "--limit=5", "--hello"],
            "ljos: list has no flag --hello, and the closest is --help, \
             so run `ljos list --limit=<value> --help`.",
        ),
        (
            &["list", "--json", "--hello"],
            "ljos: list has no flag --hello, and the closest is --help, \
             so run `ljos list --json --help`.",
        ),
        (
            &["file", "-p", "demo", "--top", "--hello", "t"],
            "ljos: file has no flag --hello, and the closest is --help, \
             so run `ljos file -p <value> --top --help <value>`.",
        ),
    ];
    for (args, line) in rows {
        let out = home.run(args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(one_line(&out.stderr), *line, "{args:?}\n{said}");
        assert!(!said.contains("=--"), "{args:?}\n{said}");
    }
}
