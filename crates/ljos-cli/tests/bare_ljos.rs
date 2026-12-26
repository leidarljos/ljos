//! `ljos` with no arguments, and a mistyped command or flag.
//!
//! The bare screen names what ljos is, the seat a read would use and
//! where that came from, then install, doctor, remember and search, and
//! the command reference. A mistyped word names the closest real command
//! or flag and the command to run, and exits 2.

ljos_test_boot::harness!();

#[path = "common/seat_env.rs"]
mod seat_env;
#[path = "common/tools.rs"]
mod tools;

use std::path::Path;
use std::process::{Command, Output, Stdio};

fn run(root: &Path, args: &[&str], extra: &[(&str, &str)]) -> Output {
    run_in(None, root, args, extra)
}

fn run_in(cwd: Option<&Path>, root: &Path, args: &[&str], extra: &[(&str, &str)]) -> Output {
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ljos"));
    if let Some(cwd) = cwd {
        cmd.current_dir(cwd);
    }
    cmd.args(args)
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", root)
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("XDG_DATA_HOME", root.join("data"))
        .env("XDG_STATE_HOME", root.join("state"))
        .env("XDG_RUNTIME_DIR", root.join("run"))
        .env("TMPDIR", root)
        .env("LJOS_OFF", "1")
        .env("LJOS_HOOKD", "off")
        .env("PACKSET_URL", "off")
        .stdin(Stdio::null());
    seat_env::clear(&mut cmd);
    for (key, value) in extra {
        cmd.env(key, value);
    }
    cmd.output()
        .unwrap_or_else(|err| panic!("ljos {}: {err}", args.join(" ")))
}

fn screen(seat: &str) -> String {
    let install = ljos_cli::RELEASE_INSTALL_COMMAND;
    let width = install.len();
    format!(
        "\
Memory, a work tracker and a command guard for coding runners.

{seat}

  {install:<width$}  install ljos
  {doctor:<width$}  check that ljos is ready
  {remember:<width$}  store one lesson
  {search:<width$}  find what is stored

The docs are at https://leidarljos.github.io/ljos/reference-commands.html.
",
        doctor = "ljos doctor",
        remember = "ljos remember TEXT",
        search = "ljos search QUERY",
    )
}

fn text(out: &Output) -> String {
    format!(
        "status {:?}\nstdout:\n{}\nstderr:\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[test]
fn a_cargo_build_names_install_and_an_installed_copy_does_not() {
    assert!(ljos_cli::exe_from_cargo_target(std::path::Path::new(
        "/work/ljos/target/debug/ljos"
    )));
    assert!(ljos_cli::exe_from_cargo_target(std::path::Path::new(
        "/work/ljos/target/release/deps/ljos-abc"
    )));
    assert!(!ljos_cli::exe_from_cargo_target(std::path::Path::new(
        "/home/ada/.local/bin/ljos"
    )));
}

/// A `CARGO_TARGET_DIR` of another name is still a cargo build: cargo
/// leaves `.cargo-lock` in the profile directory it builds into.
#[test]
fn a_cargo_build_in_another_target_dir_names_install() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("build-out/debug");
    std::fs::create_dir_all(profile.join("deps")).unwrap();
    assert!(!ljos_cli::exe_from_cargo_build(&profile.join("ljos")));
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(profile.join(".cargo-lock"), "").unwrap();
    assert!(ljos_cli::exe_from_cargo_build(&profile.join("ljos")));
    assert!(ljos_cli::exe_from_cargo_build(
        &profile.join("deps/ljos-abc")
    ));
    let installed = dir.path().join("bin");
    std::fs::create_dir_all(&installed).unwrap();
    assert!(!ljos_cli::exe_from_cargo_build(&installed.join("ljos")));
    assert!(ljos_cli::exe_from_cargo_build(std::path::Path::new(
        "/work/ljos/target/debug/ljos"
    )));
}

#[test]
fn bare_ljos_names_the_seat_and_the_first_commands() {
    let dir = tempfile::tempdir().unwrap();
    let out = run(dir.path(), &[], &[]);
    let said = text(&out);
    assert!(out.status.success(), "{said}");
    assert!(out.stderr.is_empty(), "{said}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        screen("No seat is set. Reads use every seat, so run `export LJOS_SEAT=NAME`.")
    );
}

#[test]
fn seat_says_none_is_set_instead_of_naming_the_read_sentinel() {
    let dir = tempfile::tempdir().unwrap();
    let out = run(dir.path(), &["seat"], &[]);
    let said = text(&out);
    assert!(out.status.success(), "{said}");
    assert!(out.stderr.is_empty(), "{said}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "seat\tnone\n\
         holder\tnone\n\
         source\tno seat is set; reads use every seat\n\
         pick\tSet LJOS_SEAT with `export LJOS_SEAT=NAME`.\n"
    );
}

#[test]
fn seat_help_and_docs_report_none_instead_of_every_seat() {
    let dir = tempfile::tempdir().unwrap();
    let out = run(dir.path(), &["seat", "--help"], &[]);
    let said = text(&out);
    assert!(out.status.success(), "{said}");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        !stdout.contains("every-seat"),
        "seat --help still names every-seat:\n{stdout}"
    );
    assert!(
        stdout.contains("`none`") && stdout.contains("every seat"),
        "seat --help missing none/every seat:\n{stdout}"
    );
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    for rel in [
        "docs/orgmode/howto-agents.org",
        "docs/source/howto-agents.rst",
        "docs/orgmode/howto-seats.org",
        "docs/source/howto-seats.rst",
    ] {
        let body = std::fs::read_to_string(root.join(rel)).unwrap();
        assert!(
            !body.contains("every-seat"),
            "{rel} still says a read prints every-seat"
        );
    }
}

#[test]
fn bare_ljos_names_an_exported_seat() {
    let dir = tempfile::tempdir().unwrap();
    let out = run(dir.path(), &[], &[("LJOS_SEAT", "ada")]);
    let said = text(&out);
    assert!(out.status.success(), "{said}");
    assert!(out.stderr.is_empty(), "{said}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        screen("This seat is ada, named by LJOS_SEAT.")
    );
}

#[test]
fn bare_ljos_names_a_session_seat() {
    let dir = tempfile::tempdir().unwrap();
    let id = "cursor-session-example";
    let seat = format!("cursor-{}", ljos_cli::session_tag(id));
    let out = run(dir.path(), &[], &[("CURSOR_CONVERSATION_ID", id)]);
    let said = text(&out);
    assert!(out.status.success(), "{said}");
    assert!(out.stderr.is_empty(), "{said}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        screen(&format!(
            "This seat is {seat}, named by CURSOR_CONVERSATION_ID in this process."
        ))
    );
}

/// The line a person reads. Stdout stays empty and the status is 2.
const TYPO_LINES: &[(&[&str], &str)] = &[
    (
        &["serch"],
        "ljos: no command serch, and the closest is search, so run `ljos search`.\n",
    ),
    (
        &["remeber"],
        "ljos: no command remeber, and the closest is remember, so run `ljos remember`.\n",
    ),
    (
        &["finsh", "proj-1a2b"],
        "ljos: no command finsh, and the closest is finish, so run `ljos finish <value>`.\n",
    ),
    (
        &["search", "--josn", "kiln"],
        "ljos: search has no flag --josn, and the closest is --json, so run `ljos search --json <value>`.\n",
    ),
    (
        &["find", "kiln"],
        "ljos: no command find, and the closest is search, so run `ljos search <value>`.\n",
    ),
    (
        &["add", "cold metal"],
        "ljos: no command add, and the closest is remember, so run `ljos remember <value>`.\n",
    ),
    (
        &["note-add", "the", "door", "sticks"],
        "ljos: no command note-add, and the closest is note, so run `ljos note <value>`.\n",
    ),
    (
        &["--seat", "ada", "find", "kiln"],
        "ljos: no command find, and the closest is search, so run `ljos --seat <value> search <value>`.\n",
    ),
    (
        &["search", "-x"],
        "ljos: search has no flag -x, so run `ljos search --help`.\n",
    ),
    (
        &["completions"],
        "ljos: completions needs a shell, so run `ljos completions bash`.\n",
    ),
    (
        &["completions", "bsh"],
        "ljos: no shell bsh, and the closest is bash, so run `ljos completions bash`.\n",
    ),
    (
        &["completions", "pwsh"],
        "ljos: no shell pwsh, and the closest is powershell, so run `ljos completions powershell`.\n",
    ),
    (
        &["finish", "--lesons"],
        "ljos: finish has no flag --lesons, and the closest is --lesson, so run `ljos finish --lesson`.\n",
    ),
    (
        &["help", "serch"],
        "ljos: no command serch, and the closest is search, so run `ljos help search`.\n",
    ),
    (
        &["help", "find"],
        "ljos: no command find, and the closest is search, so run `ljos help search`.\n",
    ),
    (
        &["close", "demo-4b1s"],
        "ljos: no command close, and the closest is finish, so run `ljos finish <value>`.\n",
    ),
    (
        &["create", "Pick a codec"],
        "ljos: no command create, and the closest is file, so run `ljos file <value>`.\n",
    ),
    (
        &["new", "Pick a codec"],
        "ljos: no command new, and the closest is file, so run `ljos file <value>`.\n",
    ),
    (
        &["delete", "a6ae2751"],
        "ljos: no command delete, and the closest is forget, so run `ljos forget <value>`.\n",
    ),
    (
        &["rm", "a6ae2751"],
        "ljos: no command rm, and the closest is forget, so run `ljos forget <value>`.\n",
    ),
    (
        &["view", "demo-4b1s"],
        "ljos: no command view, and the closest is show, so run `ljos show <value>`.\n",
    ),
    (
        &["info", "demo-4b1s"],
        "ljos: no command info, and the closest is show, so run `ljos show <value>`.\n",
    ),
    (
        &["children", "demo-4b1s"],
        "ljos: no command children, and the closest is show, so run `ljos show <value>`.\n",
    ),
    (
        &["get", "demo-4b1s"],
        "ljos: no command get, and the closest is show, so run `ljos show <value>`.\n",
    ),
    (
        &["details", "demo-4b1s"],
        "ljos: no command details, and the closest is show, so run `ljos show <value>`.\n",
    ),
    (
        &["describe", "demo-4b1s"],
        "ljos: no command describe, and the closest is show, so run `ljos show <value>`.\n",
    ),
    (
        &["unclaim", "demo-4b1s"],
        "ljos: no command unclaim, and the closest is release, so run `ljos release <value>`.\n",
    ),
    (
        &["unassign", "demo-4b1s"],
        "ljos: no command unassign, and the closest is release, so run `ljos release <value>`.\n",
    ),
    (
        &["help", "info"],
        "ljos: no command info, and the closest is show, so run `ljos help show`.\n",
    ),
    (
        &["stats"],
        "ljos: no command stats, and the closest is digest, so run `ljos digest`.\n",
    ),
    (
        &["edit"],
        "ljos: no command edit, and the closest is memories, so run `ljos memories`.\n",
    ),
    (
        &["help", "close"],
        "ljos: no command close, and the closest is finish, so run `ljos help finish`.\n",
    ),
    (
        &["lessons"],
        "ljos: no command lessons. To find lessons run `ljos search \"<words>\"`, to save one run `ljos remember \"The lexical default is BM25+.\"`, and to review the ones waiting run `ljos proposals`.\n",
    ),
    (
        &["lesson"],
        "ljos: no command lesson. To find lessons run `ljos search \"<words>\"`, to save one run `ljos remember \"The lexical default is BM25+.\"`, and to review the ones waiting run `ljos proposals`.\n",
    ),
    (
        &["learnings"],
        "ljos: no command learnings. To find lessons run `ljos search \"<words>\"`, to save one run `ljos remember \"The lexical default is BM25+.\"`, and to review the ones waiting run `ljos proposals`.\n",
    ),
    (
        &["LeSsOnS"],
        "ljos: no command. To find lessons run `ljos search \"<words>\"`, to save one run `ljos remember \"The lexical default is BM25+.\"`, and to review the ones waiting run `ljos proposals`.\n",
    ),
    (
        &["leSSOns"],
        "ljos: no command. To find lessons run `ljos search \"<words>\"`, to save one run `ljos remember \"The lexical default is BM25+.\"`, and to review the ones waiting run `ljos proposals`.\n",
    ),
    (
        &["LeArNiNgS"],
        "ljos: no command. To find lessons run `ljos search \"<words>\"`, to save one run `ljos remember \"The lexical default is BM25+.\"`, and to review the ones waiting run `ljos proposals`.\n",
    ),
    (
        &["help", "LeSsOnS"],
        "ljos: no command. To find lessons run `ljos search \"<words>\"`, to save one run `ljos remember \"The lexical default is BM25+.\"`, and to review the ones waiting run `ljos proposals`.\n",
    ),
    (
        &["LESSONS"],
        "ljos: no command LESSONS. To find lessons run `ljos search \"<words>\"`, to save one run `ljos remember \"The lexical default is BM25+.\"`, and to review the ones waiting run `ljos proposals`.\n",
    ),
    (
        &["IsSuEs"],
        "ljos: no command, and the closest is ready, so run `ljos ready`. `ljos claims` lists what is held.\n",
    ),
    (
        &["help", "IsSuEs"],
        "ljos: no command, and the closest is ready, so run `ljos ready`. `ljos claims` lists what is held.\n",
    ),
    (
        &["ToDo"],
        "ljos: no command, and the closest is ready, so run `ljos ready`. `ljos claims` lists what is held.\n",
    ),
    (
        &["iSsues"],
        "ljos: no command, and the closest is ready, so run `ljos ready`. `ljos claims` lists what is held.\n",
    ),
    (
        &["help", "iSsues"],
        "ljos: no command, and the closest is ready, so run `ljos ready`. `ljos claims` lists what is held.\n",
    ),
    (
        &["help", "ToDo"],
        "ljos: no command, and the closest is ready, so run `ljos ready`. `ljos claims` lists what is held.\n",
    ),
    (
        &["file", "t", "Re-Run"],
        "ljos: file got an extra word after its title, so run `ljos file <value> --body <value>` to make it the body, or see `ljos file --help`.\n",
    ),
    (
        &["file", "t", "RE-run"],
        "ljos: file got an extra word after its title, so run `ljos file <value> --body <value>` to make it the body, or see `ljos file --help`.\n",
    ),
    (
        &["file", "t", "re-run"],
        "ljos: file got the extra word re-run after its title, so run `ljos file <value> --body <value>` to make it the body, or see `ljos file --help`.\n",
    ),
    (
        &["help", "search-lessons"],
        "ljos: no command search-lessons, and the closest is search, so run `ljos help search`.\n",
    ),
    (
        &["completions", "ba-sh"],
        "ljos: no shell ba-sh, and the closest is bash, so run `ljos completions bash`.\n",
    ),
    (
        &["Lessons"],
        "ljos: no command Lessons. To find lessons run `ljos search \"<words>\"`, to save one run `ljos remember \"The lexical default is BM25+.\"`, and to review the ones waiting run `ljos proposals`.\n",
    ),
    (
        &["help", "lessons"],
        "ljos: no command lessons. To find lessons run `ljos search \"<words>\"`, to save one run `ljos remember \"The lexical default is BM25+.\"`, and to review the ones waiting run `ljos proposals`.\n",
    ),
    (
        &["lessons", "kiln"],
        "ljos: no command lessons. To find lessons run `ljos search \"<words>\"`, to save one run `ljos remember \"The lexical default is BM25+.\"`, and to review the ones waiting run `ljos proposals`.\n",
    ),
    (
        &["--seat", "ada", "lessons", "cold", "metal", "-p", "demo"],
        "ljos: no command lessons. To find lessons run `ljos search \"<words>\"`, to save one run `ljos remember \"The lexical default is BM25+.\"`, and to review the ones waiting run `ljos proposals`.\n",
    ),
    (
        &["lessons", "--json"],
        "ljos: no command lessons. To find lessons run `ljos search \"<words>\"`, to save one run `ljos remember \"The lexical default is BM25+.\"`, and to review the ones waiting run `ljos proposals`.\n",
    ),
    (
        &["prop"],
        "ljos: no command prop, and the closest is proposals, so run `ljos proposals`.\n",
    ),
    (
        &["remembering", "cold metal"],
        "ljos: no command remembering, and the closest is remember, so run `ljos remember <value>`.\n",
    ),
    (
        &["searches", "kiln"],
        "ljos: no command searches, and the closest is search, so run `ljos search <value>`.\n",
    ),
    (
        &["search-lessons", "kiln"],
        "ljos: no command search-lessons, and the closest is search, so run `ljos search <value>`.\n",
    ),
    (
        &["note_add", "the door sticks"],
        "ljos: no command, and the closest is note, so run `ljos note <value>`.\n",
    ),
    (
        &["ShoW", "demo-1"],
        "ljos: no command, and the closest is show, so run `ljos show <value>`.\n",
    ),
    (
        &["completions", "ba_sh"],
        "ljos: no shell, and the closest is bash, so run `ljos completions bash`.\n",
    ),
    (
        &["completions", "BaSh"],
        "ljos: no shell, and the closest is bash, so run `ljos completions bash`.\n",
    ),
    (
        &["help", "sho_w"],
        "ljos: no command, and the closest is show, so run `ljos help show`.\n",
    ),
    (
        &["memorize", "cold metal"],
        "ljos: no command memorize, and the closest is remember, so run `ljos remember <value>`.\n",
    ),
    (
        &["review"],
        "ljos: no command review, and the closest is proposals, so run `ljos proposals`.\n",
    ),
    (
        &["help", "prop"],
        "ljos: no command prop, and the closest is proposals, so run `ljos help proposals`.\n",
    ),
    (
        &["claims", "--bogus"],
        "ljos: claims has no flag --bogus, so run `ljos claims --help`.\n",
    ),
    (
        &["claims", "--stal"],
        "ljos: claims has no flag --stal, and the closest is --stale, so run `ljos claims --stale`.\n",
    ),
    (
        &["claims", "--mine", "--bogus"],
        "ljos: claims has no flag --bogus, so run `ljos claims --help`.\n",
    ),
    (
        &["claims", "--rot", "/x"],
        "ljos: claims has no flag --rot, and the closest is --root, so run `ljos claims --root <value>`.\n",
    ),
    (
        &["claims", "--root", "/x", "--mine"],
        "ljos: claims --mine does not go with --root, which is passed to vissue claims, so drop one of them.\n",
    ),
    (
        &["claims", "demo", "--agent", "ada", "--mine"],
        "ljos: claims --mine does not go with the words passed to vissue claims, so drop one of them.\n",
    ),
    (
        &["claims", "demo", "--agent", "--json", "--mine"],
        "ljos: claims --mine does not go with the words passed to vissue claims, so drop one of them.\n",
    ),
    (
        &["claims", "demo", "--by", "ada", "--mine"],
        "ljos: claims --mine does not go with --by, which is passed to vissue claims, so drop one of them.\n",
    ),
    (
        &["claims", "--mine", "--root"],
        "ljos: claims --mine does not go with --root, which is passed to vissue claims, so drop one of them.\n",
    ),
    (
        &["claims", "--agent", "ada", "--mine"],
        "ljos: claims --mine does not go with --agent, so drop one of them.\n",
    ),
    (
        &["claims", "demo", "--mine", "--", "--root"],
        "ljos: claims --mine does not go with the words passed to vissue claims, so drop one of them.\n",
    ),
    (
        &["claims", "demo", "--mine", "--agent", "--", "--root"],
        "ljos: claims --mine does not go with the words passed to vissue claims, so drop one of them.\n",
    ),
    (
        &["claims", "demo", "--mine", "--agent", "ada", "--", "--root"],
        "ljos: claims --mine does not go with the words passed to vissue claims, so drop one of them.\n",
    ),
    (
        &["claims", "--mine", "--", "--root"],
        "ljos: claims --mine does not go with the words passed to vissue claims, so drop one of them.\n",
    ),
    (
        &["claims", "demo", "--mine", "--agent=ada", "--", "--root"],
        "ljos: claims --mine does not go with the words passed to vissue claims, so drop one of them.\n",
    ),
    (
        &["claims", "--mine", "--prefix", "--", "--root"],
        "ljos: claims --mine does not go with --prefix, which is passed to vissue claims, so drop one of them.\n",
    ),
    (
        &["claims", "--stale", "--days", "3", "--", "--root"],
        "ljos: claims --stale does not go with the words passed to vissue claims, so drop one of them.\n",
    ),
    (
        &["--seat", "claims", "claims", "--mine", "--root"],
        "ljos: claims --mine does not go with --root, which is passed to vissue claims, so drop one of them.\n",
    ),
    (
        &["claims", "--mine", "--seat", "ada", "--root"],
        "ljos: claims --mine does not go with --root, which is passed to vissue claims, so drop one of them.\n",
    ),
    (
        &["claims", "--seat", "ada", "--mine", "--root"],
        "ljos: claims --mine does not go with --root, which is passed to vissue claims, so drop one of them.\n",
    ),
    (
        &["claims", "--mine", "--in-repo", "--root"],
        "ljos: claims --mine does not go with --root, which is passed to vissue claims, so drop one of them.\n",
    ),
    (
        &["claims", "--mine", "--json", "--root"],
        "ljos: claims --mine does not go with --root, which is passed to vissue claims, so drop one of them.\n",
    ),
    (
        &["--seat=claims", "claims", "--mine", "--root"],
        "ljos: claims --mine does not go with --root, which is passed to vissue claims, so drop one of them.\n",
    ),
    (
        &["--in-repo", "claims", "--mine", "--root"],
        "ljos: claims --mine does not go with --root, which is passed to vissue claims, so drop one of them.\n",
    ),
    (
        &["claims", "--no-rote=/x"],
        "ljos: claims has no flag --no-rote, and the closest is --no-route, so run `ljos claims --no-route`.\n",
    ),
    // The run line keeps `--in-repo` and `--seat` in their places.
    (
        &["claims", "--no-rote", "--in-repo"],
        "ljos: claims has no flag --no-rote, and the closest is --no-route, so run `ljos claims --no-route --in-repo`.\n",
    ),
    (
        &["claims", "--seat", "ada", "--no-rote", "--in-repo"],
        "ljos: claims has no flag --no-rote, and the closest is --no-route, so run `ljos claims --seat <value> --no-route --in-repo`.\n",
    ),
    (
        &["--in-repo", "--seat=ada", "claims", "--no-rote"],
        "ljos: claims has no flag --no-rote, and the closest is --no-route, so run `ljos --in-repo --seat=<value> claims --no-route`.\n",
    ),
    (
        &["search", "--tok_live_secret"],
        "ljos: search has no flag <flag>, so run `ljos search --help`.\n",
    ),
    (
        &["search", "--ghp-AbCdEfGhIjKlMnOpQrSt"],
        "ljos: search has no flag <flag>, so run `ljos search --help`.\n",
    ),
    (
        &["search", "--Tok_Live"],
        "ljos: search has no flag <flag>, so run `ljos search --help`.\n",
    ),
    (
        &["claims", "--tok_live_secret"],
        "ljos: claims has no flag <flag>, so run `ljos claims --help`.\n",
    ),
    (
        &["claims", "--ghp-AbCdEfGhIjKlMnOpQrSt"],
        "ljos: claims has no flag <flag>, so run `ljos claims --help`.\n",
    ),
    (
        &["claims", "--Tok_Live"],
        "ljos: claims has no flag <flag>, so run `ljos claims --help`.\n",
    ),
    (
        &["memory", "export", "--tok_live_secret"],
        "ljos: memory export has no flag <flag>, so run `ljos memory export --help`.\n",
    ),
    (
        &["memory", "export", "--ghp-AbCdEfGhIjKlMnOpQrSt"],
        "ljos: memory export has no flag <flag>, so run `ljos memory export --help`.\n",
    ),
    (
        &["memory", "export", "--Tok_Live"],
        "ljos: memory export has no flag <flag>, so run `ljos memory export --help`.\n",
    ),
    (
        &["search", "--caf\u{e9}"],
        "ljos: search has no flag <flag>, so run `ljos search --help`.\n",
    ),
    (
        &["search", "--js\u{43e}n"],
        "ljos: search has no flag <flag>, and the closest is --json, so run `ljos search --json`.\n",
    ),
];

#[test]
fn mistyped_commands_and_flags_print_one_line() {
    let dir = tempfile::tempdir().unwrap();
    for (args, line) in TYPO_LINES {
        let out = run(dir.path(), args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(String::from_utf8_lossy(&out.stderr), *line, "{args:?}");
        assert!(
            !String::from_utf8_lossy(&out.stderr).contains("Usage:"),
            "{args:?} printed clap's usage\n{said}"
        );
    }
}

/// A `=value` on a token-like flag prints `<flag>=<value>`.
/// The rewritten command names no part of that flag.
#[test]
fn a_token_like_flag_value_prints_as_flag_equals_value() {
    let dir = tempfile::tempdir().unwrap();
    let word = "tok_live_secret";
    let out = run(
        dir.path(),
        &["search", "--josn", &format!("--{word}=x")],
        &[],
    );
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(out.stdout.is_empty(), "{said}");
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "ljos: search has no flag --josn, and the closest is --json, so run `ljos search --json <flag>=<value>`.\n",
    );
    assert!(!said.contains(word), "{said}");
}

/// No usage line prints back a typed word that looks like a token.
#[test]
fn a_token_like_typed_word_is_never_printed_back() {
    let dir = tempfile::tempdir().unwrap();
    for (args, word) in [
        (&["tok_live_secret"][..], "tok_live_secret"),
        (&["ghp-AbCdEfGhIjKlMnOpQrSt"], "ghp-AbCdEfGhIjKlMnOpQrSt"),
        (&["completions", "ba_sh"], "ba_sh"),
        (&["help", "tok_live_secret"], "tok_live_secret"),
        (&["help", "ShoW"], "ShoW"),
        (&["searchsearchsearchsearchs"], "searchsearchsearchsearchs"),
    ] {
        let out = run(dir.path(), args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(!said.contains(word), "{args:?}\n{said}");
    }
}

/// A `--since` the digest cannot read names the forms it takes and exits 2.
#[test]
fn a_since_the_digest_cannot_read_names_the_forms() {
    let dir = tempfile::tempdir().unwrap();
    for since in [
        "banana",
        "2026-13-40",
        "2026-12-13T09:00-06:00",
        "2026-12-13T09:00+02:00",
        "2026-12-13Tbanana",
        "2026-12-13T09:00 later",
        "2026-12- 3",
        "2026- 1-05",
        "2026-12-13T 9:00",
        "2026-12-13T09: 0",
        "2026-12-13T09:00: 5",
        "2026-12-13T09:00:60",
        "2026-12-13T09:00:60Z",
        "2026-12-13T09:00:60-06:00",
        "2026-12-13T23:59:60",
    ] {
        let out = run(dir.path(), &["digest", "--since", since], &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{since}\n{said}");
        assert!(out.stdout.is_empty(), "{since}\n{said}");
        assert_eq!(
            String::from_utf8_lossy(&out.stderr),
            "digest: --since takes a day (YYYY-MM-DD), a time (YYYY-MM-DDTHH:MM in UTC, \
             or RFC 3339) or last, so run `ljos digest --since last`.\n",
            "{since}"
        );
        assert!(!said.contains(since), "{since}\n{said}");
    }
}

/// A type the tracker does not know is refused before anything is filed.
#[test]
fn file_refuses_a_type_it_does_not_know() {
    let dir = tempfile::tempdir().unwrap();
    let empty = dir.path().join("no-tracker");
    let tracker = [
        ("VISSUE_ROOT", empty.to_str().unwrap()),
        ("VISSUE_NO_ROUTE", "1"),
    ];
    let types = "bug, feature, task, chore, plan and decision";
    let rows: [(&[&str], String); 2] = [
        (
            &["file", "-t", "nonsense", "Pick a codec"],
            format!(
                "file: \"nonsense\" is not a type, so run `ljos file -t task \"TITLE\"`. The types are {types}.\n"
            ),
        ),
        (
            &["file", "--type", "feat", "Pick a codec"],
            format!(
                "file: \"feat\" is not a type, and the closest is feature, so run `ljos file -t feature \"TITLE\"`. The types are {types}.\n"
            ),
        ),
    ];
    for (args, line) in rows {
        let out = run(dir.path(), args, &tracker);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(String::from_utf8_lossy(&out.stderr), line, "{args:?}");
    }
    for kind in ["decision", "Bug", "TASK"] {
        let out = run(dir.path(), &["file", "-t", kind, "Pick a codec"], &tracker);
        let said = text(&out);
        assert!(!said.contains("is not a type"), "{kind}: {said}");
    }
}

/// A type that is not a plain word is refused without printing it back.
#[test]
fn file_does_not_print_a_type_that_is_not_a_plain_word() {
    let dir = tempfile::tempdir().unwrap();
    let empty = dir.path().join("no-tracker");
    let tracker = [
        ("VISSUE_ROOT", empty.to_str().unwrap()),
        ("VISSUE_NO_ROUTE", "1"),
    ];
    for (flag, kind) in [
        ("-t", "tok_live_secret"),
        ("--type", "ghp-AbCdEfGhIjKlMnOpQrSt"),
        ("-t", "search-search-search-abcd"),
    ] {
        let out = run(dir.path(), &["file", flag, kind, "Pick a codec"], &tracker);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{kind}\n{said}");
        assert!(out.stdout.is_empty(), "{kind}\n{said}");
        let line = String::from_utf8_lossy(&out.stderr);
        assert!(line.starts_with("file: that word is not a type"), "{said}");
        assert!(!said.contains(kind), "{said}");
    }
}

/// A type a ticket on the tracker already carries is known, in any case.
/// A word that is neither built in nor in use is still refused, with the
/// types in use on the list, and the tracker is left as it was.
#[test]
fn file_takes_a_type_the_tracker_already_carries() {
    let dir = tempfile::tempdir().unwrap();
    let tracker = dir.path().join("tracker");
    let project = tracker.join("Software/demo");
    std::fs::create_dir_all(&project).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    let board = "\
#+TITLE: demo
#+VISSUE: 1
#+CATEGORY: demo
#+TODO: TODO STARTED | DONE CANCELLED

* TODO [#B] Fire the kiln
:PROPERTIES:
:ID:         demo-kiln
:CREATED:    [2026-06-01 Mon]
:TYPE:       epic
:END:
";
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(project.join("issues.org"), board).unwrap();
    let env = [
        ("VISSUE_ROOT", tracker.to_str().unwrap()),
        ("VISSUE_NO_ROUTE", "1"),
        ("LJOS_TRACKER_GIT", "off"),
    ];
    let out = run(
        dir.path(),
        &["file", "-t", "nonsense", "-p", "demo", "Pick a codec"],
        &env,
    );
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(out.stdout.is_empty(), "{said}");
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "file: \"nonsense\" is not a type, so run `ljos file -t task \"TITLE\"`. The types are bug, feature, task, chore, plan, decision and epic.\n"
    );
    assert_eq!(
        std::fs::read_to_string(project.join("issues.org")).unwrap(),
        board
    );
    for kind in ["epic", "Epic"] {
        let out = run(
            dir.path(),
            &["file", "-t", kind, "-p", "demo", "Pick a codec"],
            &env,
        );
        let said = text(&out);
        assert!(!said.contains("is not a type"), "{kind}: {said}");
    }
}

/// Standing in a tracker files there, so the types in use are read there
/// and not from the tracker the seat's configuration names.
#[test]
fn file_reads_the_types_of_the_tracker_it_stands_in() {
    let dir = tempfile::tempdir().unwrap();
    let seat_tracker = dir.path().join("seat-tracker");
    let here = dir.path().join("here");
    for (tracker, kind) in [(&seat_tracker, "relic"), (&here, "epic")] {
        let project = tracker.join("Software/demo");
        std::fs::create_dir_all(&project).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
        let board = format!(
            "\
#+TITLE: demo
#+VISSUE: 1
#+CATEGORY: demo
#+TODO: TODO STARTED | DONE CANCELLED

* TODO [#B] Fire the kiln
:PROPERTIES:
:ID:         demo-kiln
:CREATED:    [2026-06-01 Mon]
:TYPE:       {kind}
:END:
"
        );
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(project.join("issues.org"), board).unwrap();
    }
    let config = dir.path().join("config/vissue");
    std::fs::create_dir_all(&config).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        config.join("config.toml"),
        format!("root = {:?}\n", seat_tracker.to_str().unwrap()),
    )
    .unwrap();
    let env = [("VISSUE_NO_ROUTE", "1"), ("LJOS_TRACKER_GIT", "off")];
    let out = run_in(
        Some(&here),
        dir.path(),
        &["file", "-t", "relic", "-p", "demo", "Pick a codec"],
        &env,
    );
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(out.stdout.is_empty(), "{said}");
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "file: \"relic\" is not a type, and the closest is epic, so run `ljos file -t epic \"TITLE\"`. The types are bug, feature, task, chore, plan, decision and epic.\n"
    );
    let out = run_in(
        Some(&here),
        dir.path(),
        &["file", "-t", "epic", "-p", "demo", "Pick a codec"],
        &env,
    );
    let said = text(&out);
    assert!(!said.contains("is not a type"), "{said}");
}

/// A `--` ends the flag check on `ljos claims` anywhere in its words.
/// `vissue claims` gets the words clap passes on: a `--` clap dropped in
/// front of them stays out, and one inside them stays in.
#[test]
fn claims_ends_the_flag_check_at_the_separator() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    ljos_cli::install_executable(
        &bin.join("vissue"),
        concat!(
            "#!/bin/sh\ncase \"$1\" in\n",
            "  --version) echo 'vissue 0.25.0' ;;\n",
            "  *) echo \"vissue $*\" ;;\nesac\n",
        ),
    )
    .unwrap();
    let path = format!("{}:/usr/bin:/bin", bin.display());
    for (args, sent) in [
        (&["claims", "--", "--bogus"][..], "claims --bogus"),
        (&["claims", "--json", "--", "-x"], "claims --json -x"),
        (
            &["claims", "--prefix", "--", "--bogus"],
            "claims --prefix -- --bogus",
        ),
        (&["claims", "--", "--by", "ada"], "claims --by ada"),
        // Flags end at `--`, so ljos does not take this `--seat`.
        (&["claims", "--", "--seat", "ada"], "claims --seat ada"),
    ] {
        let out = run(dir.path(), args, &[("PATH", &path)]);
        let said = text(&out);
        assert!(out.status.success(), "{args:?}\n{said}");
        assert!(!said.contains("has no flag"), "{args:?}\n{said}");
        assert!(
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .any(|line| line.starts_with("vissue ") && line.ends_with(sent)),
            "{args:?} did not forward {sent:?}\n{said}"
        );
    }
}

/// A `--seat` whose value starts with a dash names no seat, so ljos stops
/// before any command runs, `mcp` included.
/// A command after a leading `--` gets a line that moves it in front.
/// The line runs, or it names the help for that command.
/// A claims forward that vissue refuses names `ljos help`, or
/// `ljos help claims` when `claims` comes first after the `--`.
#[test]
fn a_dash_seat_value_and_a_command_after_the_separator_exit_2() {
    let dir = tempfile::tempdir().unwrap();
    for (args, line) in [
        (
            &["claims", "--seat", "--"][..],
            "ljos: --seat got --, which starts with a dash, so put a seat name right after --seat.",
        ),
        (
            &["claims", "--seat", "--no-rote", "--no-rote"],
            "ljos: --seat got --no-rote, which starts with a dash, so put a seat name right after --seat.",
        ),
        (
            &["--", "--seat", "ada", "claims"],
            "ljos: a command goes before --, so run `ljos --seat <value> claims`.",
        ),
        (
            &["--seat", "ada", "--", "claims", "--mine"],
            "ljos: a command goes before --, so run `ljos --seat <value> claims --mine`.",
        ),
        (
            &["--", "--foo;id", "claims"],
            "ljos: that is not a command, so run `ljos help`.",
        ),
        (
            &["--", "claims", "--json"],
            "ljos: a command goes before --, so run `ljos claims --json`.",
        ),
        (
            &["--project", "demo", "--", "claims"],
            "ljos: a command goes before --, so run `ljos claims --project <value>`.",
        ),
        (
            &["--", "--seat", "file", "claims"],
            "ljos: a command goes before --, so run `ljos --seat <value> claims`.",
        ),
        (
            &["--stale", "--days=3", "--", "claims"],
            "ljos: a command goes before --, so run `ljos claims --stale --days=<value>`.",
        ),
        (
            &["--mine", "--", "claims", "--no-route"],
            "ljos: a command goes before --, so run `ljos help claims`.",
        ),
        (
            &["--seat", "--", "mcp"],
            "ljos: --seat got --, which starts with a dash, so put a seat name right after --seat.",
        ),
        (
            &["mcp", "--seat", "--"],
            "ljos: --seat got --, which starts with a dash, so put a seat name right after --seat.",
        ),
        (
            &["--mine", "--", "claims"],
            "ljos: a command goes before --, so run `ljos claims --mine`.",
        ),
        (
            &["--", "help", "--all"],
            "ljos: a command goes before --, so run `ljos help --all`.",
        ),
        (
            &["--", "claims", "--foo;id"],
            "ljos: a command goes before --, so run `ljos help claims`.",
        ),
    ] {
        let out = run(dir.path(), args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(said.contains(line), "{args:?}\n{said}");
        assert!(!said.contains("ada"), "{args:?}\n{said}");
        assert!(!said.contains("foo"), "{args:?}\n{said}");
        assert!(!said.contains("demo"), "{args:?}\n{said}");
    }
}

/// `vissue claims` takes options only, so a flag after a leading `--`
/// exits 2 there. A `--` clap dropped in front of the forwarded words does
/// not reach it, and the flags after it work.
#[test]
fn claims_sends_no_dropped_separator_to_vissue() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    ljos_cli::install_executable(
        &bin.join("vissue"),
        concat!(
            "#!/bin/sh\ncase \"$1\" in\n",
            "  --version) echo 'vissue 0.25.0' ;;\n",
            "  claims)\n",
            "    for word in \"$@\"; do\n",
            "      if [ \"$word\" = -- ]; then echo 'error: unexpected argument' >&2; exit 2; fi\n",
            "    done\n",
            "    echo \"vissue $*\" ;;\n",
            "esac\n",
        ),
    )
    .unwrap();
    let path = format!("{}:/usr/bin:/bin", bin.display());
    for (args, sent) in [
        (&["claims", "--", "--by", "ada"][..], "claims --by ada"),
        (&["claims", "--", "--agent=ada"], "claims --by=ada"),
        (
            &["claims", "--json", "--", "--root", "/x"],
            "claims --json --root /x",
        ),
        // The value of `--prefix` goes as typed.
        (
            &["claims", "--prefix", "--agent"],
            "claims --prefix --agent",
        ),
    ] {
        let out = run(dir.path(), args, &[("PATH", &path)]);
        let said = text(&out);
        assert!(out.status.success(), "{args:?}\n{said}");
        assert!(!said.contains("unexpected argument"), "{args:?}\n{said}");
        assert!(
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .any(|line| line.strip_prefix("vissue ") == Some(sent)),
            "{args:?} did not send {sent:?}\n{said}"
        );
    }
}

/// The pinned `vissue claims` takes `-P`, the short alias of `--project`
/// its help does not print, so ljos forwards `-P` as a vissue flag. clap
/// reads the words in order, so a `-P` it did not take would end the run
/// with exit 2 before `--help` printed.
#[test]
fn the_pinned_vissue_claims_takes_the_project_alias_ljos_forwards() {
    if tools::halt(tools::Tool::Vissue) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut cmd = Command::new("vissue");
    let out = cmd
        .args(["claims", "-P", "demo", "--help"])
        .current_dir(dir.path())
        .env("HOME", dir.path())
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let said = text(&out);
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("-p, --project"),
        "{said}"
    );
}

/// A tracker at `dir/tracker` whose one ticket carries the type `epic`,
/// and the environment that names it. Returns the board file and its text.
fn epic_tracker(dir: &Path) -> (std::path::PathBuf, String, [(&'static str, String); 3]) {
    let tracker = dir.join("tracker");
    let project = tracker.join("Software/demo");
    std::fs::create_dir_all(&project).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    let board = "\
#+TITLE: demo
#+VISSUE: 1
#+CATEGORY: demo
#+TODO: TODO STARTED | DONE CANCELLED

* TODO [#B] Fire the kiln
:PROPERTIES:
:ID:         demo-kiln
:CREATED:    [2026-06-01 Mon]
:TYPE:       epic
:END:
";
    let issues = project.join("issues.org");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&issues, board).unwrap();
    let env = [
        ("VISSUE_ROOT", tracker.display().to_string()),
        ("VISSUE_NO_ROUTE", "1".to_string()),
        ("LJOS_TRACKER_GIT", "off".to_string()),
    ];
    (issues, board.to_string(), env)
}

fn write_rows(dir: &Path, name: &str, rows: &str) -> String {
    let path = dir.join(name);
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&path, rows).unwrap();
    path.display().to_string()
}

/// The `type` of a `--from` row is checked as `-t` is. A row with a type
/// the tracker does not know files no row, names the row, and exits 2.
/// No seat is named. The refusal is the only line, and the seat hint and
/// the refresh stamps are not written.
#[test]
fn file_from_refuses_a_row_type_it_does_not_know() {
    let dir = tempfile::tempdir().unwrap();
    let (issues, board, env) = epic_tracker(dir.path());
    let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let rows = write_rows(
        dir.path(),
        "rows.jsonl",
        "{\"title\":\"Glaze the pots\",\"type\":\"Epic\"}\n{\"title\":\"Load the kiln\",\"type\":\"nonsense\"}\n",
    );
    let out = run(
        dir.path(),
        &["file", "--from", &rows, "-p", "demo", "--top"],
        &env,
    );
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(out.stdout.is_empty(), "{said}");
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "file --from: row 2: \"nonsense\" is not a type. The types are bug, feature, task, chore, plan, decision and epic.\n"
    );
    assert_eq!(std::fs::read_to_string(&issues).unwrap(), board);
    for rel in [
        "state/ljos/seat-hint",
        "data/ljos/skill-refresh-version",
        "data/ljos/env-refresh-version",
    ] {
        assert!(!dir.path().join(rel).exists(), "{rel}\n{said}");
    }
}

/// A row type that is not a plain word is refused without printing it
/// back.
#[test]
fn file_from_does_not_print_a_row_type_that_is_not_a_plain_word() {
    let dir = tempfile::tempdir().unwrap();
    let (issues, board, env) = epic_tracker(dir.path());
    let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
    for kind in ["tok_live_secret", "ghp-AbCdEfGhIjKlMnOpQrSt"] {
        let rows = write_rows(
            dir.path(),
            "rows.jsonl",
            &format!("{{\"title\":\"Load the kiln\",\"type\":\"{kind}\"}}\n"),
        );
        let out = run(dir.path(), &["file", "--from", &rows, "-p", "demo"], &env);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{kind}\n{said}");
        assert!(out.stdout.is_empty(), "{kind}\n{said}");
        assert_eq!(
            String::from_utf8_lossy(&out.stderr),
            "file --from: row 1: that word is not a type. The types are bug, feature, task, chore, plan, decision and epic.\n",
            "{kind}"
        );
        assert!(!said.contains(kind), "{said}");
        assert_eq!(std::fs::read_to_string(&issues).unwrap(), board);
    }
}

/// A bad row is refused before a hold is resolved. There is no `--top`,
/// so a hold would be resolved, and the record names an issue the tracker
/// does not have. Resolving it would drop the record.
#[test]
fn file_from_refuses_a_row_before_the_hold_is_resolved() {
    let dir = tempfile::tempdir().unwrap();
    let (issues, board, env) = epic_tracker(dir.path());
    let mut env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
    env.push(("LJOS_SEAT", "ada"));
    let hold = dir.path().join("run/ljos/hold-ada");
    std::fs::create_dir_all(hold.parent().unwrap()).unwrap();
    let comm = std::fs::read_to_string("/proc/self/comm").unwrap();
    let record = format!(
        "ada\nada\n{}\n{}\n2026-11-03T00:00:00Z\ndemo-gone\n-\n",
        std::process::id(),
        comm.trim()
    );
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&hold, &record).unwrap();
    let rows = write_rows(
        dir.path(),
        "rows.jsonl",
        "{\"title\":\"Load the kiln\",\"type\":\"nonsense\"}\n",
    );
    let out = run(dir.path(), &["file", "--from", &rows, "-p", "demo"], &env);
    let said = text(&out);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(out.stdout.is_empty(), "{said}");
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "file --from: row 1: \"nonsense\" is not a type. The types are bug, feature, task, chore, plan, decision and epic.\n"
    );
    assert_eq!(std::fs::read_to_string(&issues).unwrap(), board);
    assert_eq!(
        std::fs::read_to_string(&hold).unwrap_or_default(),
        record,
        "{said}"
    );
}

/// A refused row type names the row as the parser's own row errors do:
/// the CSV header is row 1, and a blank JSON Lines line is counted.
#[test]
fn file_from_names_a_refused_row_type_by_its_line() {
    let dir = tempfile::tempdir().unwrap();
    let (issues, board, env) = epic_tracker(dir.path());
    let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
    for (name, rows) in [
        ("rows.csv", "title,type\nGlaze the pots,bug\nLoad the kiln,nonsense\n"),
        (
            "rows.jsonl",
            "{\"title\":\"Glaze the pots\"}\n\n{\"title\":\"Load the kiln\",\"type\":\"nonsense\"}\n",
        ),
    ] {
        let rows = write_rows(dir.path(), name, rows);
        let out = run(
            dir.path(),
            &["file", "--from", &rows, "-p", "demo", "--top"],
            &env,
        );
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{name}: {said}");
        assert_eq!(
            String::from_utf8_lossy(&out.stderr),
            "file --from: row 3: \"nonsense\" is not a type. The types are bug, feature, task, chore, plan, decision and epic.\n",
            "{name}"
        );
        assert_eq!(std::fs::read_to_string(&issues).unwrap(), board, "{name}");
    }
}

/// A known type is filed in lowercase, from `-t` and from a row's `type`.
/// `--type-checked`, which `ljos-mcp` passes once it checked the type,
/// skips the check.
#[test]
fn file_stores_a_known_type_in_lowercase() {
    let dir = tempfile::tempdir().unwrap();
    let (issues, _, env) = epic_tracker(dir.path());
    let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let rows = write_rows(
        dir.path(),
        "rows.jsonl",
        "{\"title\":\"Sweep the floor\"}\n{\"title\":\"Glaze the pots\",\"type\":\"Epic\"}\n",
    );
    let out = run(
        dir.path(),
        &["file", "--from", &rows, "-p", "demo", "--top", "-t", "Bug"],
        &env,
    );
    let said = text(&out);
    assert!(out.status.success(), "{said}");
    let filed = std::fs::read_to_string(&issues).unwrap();
    assert_eq!(filed.matches(":TYPE:       bug\n").count(), 1, "{filed}");
    assert_eq!(filed.matches(":TYPE:       epic\n").count(), 2, "{filed}");
    assert!(!filed.contains(":TYPE:       Bug"), "{filed}");
    assert!(!filed.contains(":TYPE:       Epic"), "{filed}");
    let rows = write_rows(
        dir.path(),
        "more.jsonl",
        "{\"title\":\"Stack the shelves\"}\n",
    );
    let out = run(
        dir.path(),
        &[
            "file",
            "--from",
            &rows,
            "-p",
            "demo",
            "--top",
            "-t",
            "relic",
            "--type-checked",
        ],
        &env,
    );
    let said = text(&out);
    assert!(out.status.success(), "{said}");
    let filed = std::fs::read_to_string(&issues).unwrap();
    assert!(filed.contains(":TYPE:       relic\n"), "{filed}");
}

/// `--type-checked` skips the check, not the lowercase: a `-t` typed with
/// the flag is filed in lowercase.
#[test]
fn a_checked_type_is_still_filed_in_lowercase() {
    let dir = tempfile::tempdir().unwrap();
    let (issues, _, env) = epic_tracker(dir.path());
    let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let rows = write_rows(
        dir.path(),
        "rows.jsonl",
        "{\"title\":\"Sweep the floor\"}\n{\"title\":\"Stack the shelves\"}\n",
    );
    let out = run(
        dir.path(),
        &[
            "file",
            "--from",
            &rows,
            "-p",
            "demo",
            "--top",
            "-t",
            "Relic",
            "--type-checked",
        ],
        &env,
    );
    let said = text(&out);
    assert!(out.status.success(), "{said}");
    let filed = std::fs::read_to_string(&issues).unwrap();
    assert_eq!(filed.matches(":TYPE:       relic\n").count(), 2, "{filed}");
    assert!(!filed.contains(":TYPE:       Relic"), "{filed}");
}

#[test]
fn help_search_prints_the_search_page() {
    let dir = tempfile::tempdir().unwrap();
    let out = run(dir.path(), &["help", "search"], &[]);
    let said = text(&out);
    assert!(out.status.success(), "{said}");
    assert!(out.stderr.is_empty(), "{said}");
    let body = String::from_utf8_lossy(&out.stdout);
    assert!(
        body.contains("Usage: ljos search"),
        "help search did not show search\n{body}"
    );
    assert!(
        body.contains("ljos search"),
        "help search did not name the command\n{body}"
    );
}

#[test]
fn listing_words_point_at_ready_and_claims() {
    let dir = tempfile::tempdir().unwrap();
    let line = |word: &str| {
        format!(
            "ljos: no command {word}, and the closest is ready, so run `ljos ready`. `ljos claims` lists what is held.\n"
        )
    };
    for word in ["issues", "tickets", "todo", "board", "ISSUES"] {
        let out = run(dir.path(), &[word], &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{word}\n{said}");
        assert!(out.stdout.is_empty(), "{word}\n{said}");
        assert_eq!(String::from_utf8_lossy(&out.stderr), line(word), "{word}");
    }
    let help = run(dir.path(), &["help", "issues"], &[]);
    let said = text(&help);
    assert_eq!(help.status.code(), Some(2), "{said}");
    assert!(help.stdout.is_empty(), "{said}");
    assert_eq!(String::from_utf8_lossy(&help.stderr), line("issues"));
    let memories = run(dir.path(), &["memories", "list", "--help"], &[]);
    let said = text(&memories);
    assert!(memories.status.success(), "{said}");
    assert!(
        !String::from_utf8_lossy(&memories.stderr).contains("no command list"),
        "{said}"
    );
}

#[test]
fn mail_words_point_at_inbox_and_send() {
    let dir = tempfile::tempdir().unwrap();
    let bare = run(dir.path(), &["xyzzy"], &[]);
    let said = text(&bare);
    assert_eq!(bare.status.code(), Some(2), "{said}");
    let line = |shown: &str| {
        format!(
            "ljos: no command{shown}. To read mail run `ljos inbox`, \
             and to send a message run `ljos send SEAT TEXT`, \
             or `ljos send --group NAME TEXT` to write to a group.\n"
        )
    };
    for word in ["mail", "mailbox", "message", "messages", "MAIL", "Mail"] {
        let out = run(dir.path(), &[word], &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), bare.status.code(), "{word}\n{said}");
        assert_eq!(out.status.code(), Some(2), "{word}\n{said}");
        assert!(out.stdout.is_empty(), "{word}\n{said}");
        assert_eq!(
            String::from_utf8_lossy(&out.stderr),
            line(&format!(" {word}")),
            "{word}"
        );
    }
    let mixed = run(dir.path(), &["MaIl"], &[]);
    let said = text(&mixed);
    assert_eq!(mixed.status.code(), Some(2), "{said}");
    assert!(mixed.stdout.is_empty(), "{said}");
    assert_eq!(String::from_utf8_lossy(&mixed.stderr), line(""));
    let help = run(dir.path(), &["help", "mail"], &[]);
    let said = text(&help);
    assert_eq!(help.status.code(), Some(2), "{said}");
    assert!(help.stdout.is_empty(), "{said}");
    assert_eq!(String::from_utf8_lossy(&help.stderr), line(" mail"));
    for word in ["inbox", "send"] {
        let out = run(dir.path(), &["help", word], &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(0), "{word}\n{said}");
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            stdout.contains(&format!("Usage: ljos {word}")),
            "{word}\n{said}"
        );
        if word == "send" {
            let about = stdout
                .lines()
                .next()
                .unwrap_or_else(|| panic!("help send printed nothing\n{said}"));
            let pieces: Vec<&str> = about.split('`').skip(1).step_by(2).collect();
            assert_eq!(pieces.len(), 2, "help send's first line changed\n{about}");
            let hint = line("");
            for piece in pieces {
                let want = piece.trim_end_matches('.');
                assert!(
                    !want.trim().is_empty(),
                    "help send's first line has an empty piece\nhelp: {about}"
                );
                assert!(
                    hint.contains(want),
                    "the hint lacks `{want}`, which `ljos help send` prints first\n\
                     help: {about}\nhint: {hint}"
                );
            }
        }
    }
    for (typed, real) in [("INBOX", "inbox"), ("Send", "send")] {
        let out = run(dir.path(), &[typed], &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{typed}\n{said}");
        assert_eq!(
            String::from_utf8_lossy(&out.stderr),
            format!("ljos: no command {typed}, and the closest is {real}, so run `ljos {real}`.\n"),
            "{typed}"
        );
    }
    let mails = run(dir.path(), &["mails"], &[]);
    let said = text(&mails);
    assert_eq!(mails.status.code(), Some(2), "{said}");
    assert_eq!(
        String::from_utf8_lossy(&mails.stderr),
        "ljos: that is not a command, so run `ljos help`.\n"
    );
}

#[test]
fn send_writes_its_words_and_group_the_way_the_mail_hint_does() {
    let dir = tempfile::tempdir().unwrap();
    let mail = run(dir.path(), &["mail"], &[]);
    let hint = String::from_utf8_lossy(&mail.stderr).into_owned();
    assert!(hint.contains("`ljos send SEAT TEXT`"), "{hint}");
    assert!(hint.contains("`ljos send --group NAME TEXT`"), "{hint}");
    let help = run(dir.path(), &["help", "send"], &[]);
    let said = text(&help);
    assert_eq!(help.status.code(), Some(0), "{said}");
    let stdout = String::from_utf8_lossy(&help.stdout);
    let usage = stdout
        .lines()
        .find(|line| line.starts_with("Usage: ljos send"))
        .unwrap_or_else(|| panic!("help send has no Usage line\n{said}"));
    assert!(usage.contains("<SEAT TEXT>..."), "{usage}");
    assert!(stdout.contains("--group <NAME>"), "{stdout}");
    for old in ["<WORDS>", "<GROUP>"] {
        assert!(
            !stdout.contains(old),
            "help send still writes {old}\n{stdout}"
        );
    }
}

#[test]
fn list_and_ls_are_commands_and_a_capital_names_them() {
    let dir = tempfile::tempdir().unwrap();
    for (typed, real) in [("LIST", "list"), ("List", "list"), ("LS", "ls")] {
        let out = run(dir.path(), &[typed], &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{typed}\n{said}");
        assert!(out.stdout.is_empty(), "{typed}\n{said}");
        assert_eq!(
            String::from_utf8_lossy(&out.stderr),
            format!("ljos: no command {typed}, and the closest is {real}, so run `ljos {real}`.\n"),
            "{typed}"
        );
    }
    for word in ["list", "ls"] {
        let out = run(dir.path(), &["help", word], &[]);
        let said = text(&out);
        assert!(out.status.success(), "{word}\n{said}");
        assert!(
            String::from_utf8_lossy(&out.stdout).contains("Usage: ljos list"),
            "{word}\n{said}"
        );
    }
}

#[test]
fn status_runs_the_doctor() {
    let dir = tempfile::tempdir().unwrap();
    let doctor = run(dir.path(), &["doctor"], &[]);
    let status = run(dir.path(), &["status"], &[]);
    let said = text(&status);
    assert_ne!(status.status.code(), Some(2), "{said}");
    assert_eq!(status.status.code(), doctor.status.code(), "{said}");
    assert!(
        !String::from_utf8_lossy(&status.stderr).contains("no command status"),
        "{said}"
    );
    for word in ["stat", "Status", "STATUS"] {
        let out = run(dir.path(), &[word], &[]);
        let said = text(&out);
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(2), "{word}\n{said}");
        assert!(out.stdout.is_empty(), "{word}\n{said}");
        assert!(
            err.contains("ljos doctor"),
            "{word} did not name ljos doctor\n{said}"
        );
        assert!(
            !err.contains("seat") && !err.contains("statusline"),
            "{word} named seat or statusline\n{said}"
        );
    }
    let help = run(dir.path(), &["help", "status"], &[]);
    let said = text(&help);
    assert!(help.status.success(), "{said}");
    assert!(
        String::from_utf8_lossy(&help.stdout).contains("Usage: ljos doctor"),
        "{said}"
    );
}

#[test]
fn a_word_two_verbs_start_with_is_not_guessed() {
    let dir = tempfile::tempdir().unwrap();
    let out = run(dir.path(), &["mem"], &[]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "ljos: that is not a command, so run `ljos help`.\n"
    );
}

#[test]
fn recall_with_several_words_prints_the_search_that_runs() {
    let dir = tempfile::tempdir().unwrap();
    let cases: [(&[&str], &str); 7] = [
        (
            &["recall", "some", "words"],
            "ljos: recall takes one ticket id, so run `ljos search \"<words>\"` to look up words.\n",
        ),
        (
            &["recall", "some", "words", "--json"],
            "ljos: recall takes one ticket id, so run `ljos search \"<words>\"` to look up words.\n",
        ),
        (
            &["--seat", "ada", "recall", "cold", "metal"],
            "ljos: recall takes one ticket id, so run `ljos search \"<words>\"` to look up words.\n",
        ),
        (
            &["recall", "x", "y z"],
            "ljos: recall takes one ticket id, so run `ljos search \"<words>\"` to look up words.\n",
        ),
        (
            &["recall", "--", "--odd", "words"],
            "ljos: recall takes one ticket id, so run `ljos search \"<words>\"` to look up words.\n",
        ),
        (
            &["recall", "demo-1a2b", "and", "more"],
            "ljos: recall takes one ticket id, so run `ljos recall <id>`.\n",
        ),
        (
            &["recall", "usability"],
            "recall: that text is not a ticket id, so run `ljos search \"<words>\"`.\n",
        ),
    ];
    for (args, want) in cases {
        let out = run(dir.path(), args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(2), "{args:?}\n{said}");
        assert!(out.stdout.is_empty(), "{args:?}\n{said}");
        assert_eq!(String::from_utf8_lossy(&out.stderr), want, "{args:?}");
    }
}

#[test]
fn search_takes_unquoted_words_as_one_query_beside_its_flags() {
    let dir = tempfile::tempdir().unwrap();
    let forms: [&[&str]; 4] = [
        &["search", "lexical", "default"],
        &["search", "--limit", "3", "lexical", "default"],
        &["search", "-n", "3", "lexical", "--", "default"],
        &["search", "lexical default"],
    ];
    for args in forms {
        let out = run(dir.path(), args, &[]);
        let said = text(&out);
        assert_eq!(out.status.code(), Some(0), "{args:?}\n{said}");
        assert!(
            String::from_utf8_lossy(&out.stdout).contains("Nothing matched \"lexical default\""),
            "{args:?}\n{said}"
        );
    }
    for args in [
        &["search", "lexical", "default", "-p", "demo"][..],
        &["search", "-p", "demo", "lexical", "default"][..],
    ] {
        let out = run(dir.path(), args, &[]);
        let said = text(&out);
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("project: demo is not a project"),
            "{args:?}\n{said}"
        );
        assert!(!said.contains("no command"), "{args:?}\n{said}");
    }
}
