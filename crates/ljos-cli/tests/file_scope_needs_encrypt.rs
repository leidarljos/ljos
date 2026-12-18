//! `ljos file --scope` without `--encrypt` is refused by ljos, before vissue.

ljos_test_boot::harness!();

#[path = "common/deed_world.rs"]
mod deed_world;

use std::path::PathBuf;
use std::process::Output;

use deed_world::{answer, mcp, mcp_with_path, said, stderr, stdout, World};

/// The line ljos prints for `--scope` without `--encrypt`.
const REFUSAL: &str = "ljos file: --scope needs --encrypt.";

/// `--quorum` and `--scope` together, with neither partner flag.
const BOTH: &str = "ljos file: --scope needs --encrypt, and --quorum needs --deadline.";

/// The line `--quorum` prints when `--deadline` is the only thing missing.
const DEADLINE: &str = "file needs --deadline <RFC3339>. `ljos file --help` lists what to pass.";

/// The shim body. It records a run and exits 99.
const SHIM: &str = "#!/bin/sh\nprintf ran > \"$VISSUE_RAN_MARKER\"\nexit 99\n";

/// A `vissue` first on `PATH` that records a run and exits 99.
fn install_shim(world: &World) -> (PathBuf, PathBuf) {
    let marker = world.dir().join("vissue-ran");
    let dir = world.dir().join("shim");
    ljos_cli::install_executable_mode(&dir.join("vissue"), SHIM, 0o755).unwrap();
    (dir, marker)
}

fn shimmed(world: &World, args: &[&str]) -> (Output, PathBuf) {
    let (dir, marker) = install_shim(world);
    let path = format!("{}:/usr/bin:/bin", dir.display());
    let out = world
        .command(env!("CARGO_BIN_EXE_ljos"))
        .env("PATH", path)
        .env("VISSUE_RAN_MARKER", &marker)
        .args(args)
        .output()
        .unwrap();
    (out, marker)
}

fn create_help_lists_encrypt(world: &World) -> bool {
    let help = world
        .command("vissue")
        .args(["create", "--help"])
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&help.stdout),
        String::from_utf8_lossy(&help.stderr)
    );
    text.split_whitespace().any(|word| word == "--encrypt")
}

fn enroll(world: &World, scope: Option<&str>) {
    let mut args = vec!["secret", "keygen", "--enroll"];
    if let Some(name) = scope {
        args.extend(["--scope", name]);
    }
    let enrolled = world.command("vissue").args(&args).output().unwrap();
    assert!(enrolled.status.success(), "{}", said(&enrolled));
}

/// The title is not a heading on the plain board.
fn board_has_title(world: &World, title: &str) -> bool {
    let path = world.tracker().join("Software/demo/issues.org");
    let org = std::fs::read_to_string(&path).unwrap_or_default();
    org.lines().any(|line| line.contains(title))
}

#[test]
fn scope_without_encrypt_is_refused_by_ljos() {
    let world = World::with_vissue_on_path();
    let before = world.commits();
    let (filed, marker) = shimmed(
        &world,
        &["file", "--scope", "team", "-p", "demo", "--top", "x"],
    );
    assert!(!marker.exists(), "vissue ran\n{}", said(&filed));
    assert_eq!(filed.status.code(), Some(2), "{}", said(&filed));
    assert!(filed.stdout.is_empty(), "{}", said(&filed));
    let err = stderr(&filed);
    assert!(err.contains(REFUSAL), "{err}");
    assert!(err.contains("--scope"), "{err}");
    assert!(err.contains("--encrypt"), "{err}");
    assert!(!err.contains("vissue"), "{err}");
    assert_eq!(world.commits(), before, "{}", said(&filed));
    assert!(!board_has_title(&world, "x"), "{}", said(&filed));
}

/// `--quorum` without `--deadline`, beside `--scope` without `--encrypt`,
/// names both missing requirements. vissue does not run.
#[test]
fn scope_and_quorum_name_deadline_and_encrypt() {
    let world = World::with_vissue_on_path();
    let before = world.commits();
    let (filed, marker) = shimmed(
        &world,
        &[
            "file", "--quorum", "3", "--scope", "team", "-p", "demo", "x",
        ],
    );
    assert_eq!(filed.status.code(), Some(2), "{}", said(&filed));
    assert!(filed.stdout.is_empty(), "{}", said(&filed));
    let err = stderr(&filed);
    assert_eq!(err.trim(), BOTH, "{err}");
    assert!(err.contains("--deadline"), "{err}");
    assert!(err.contains("--encrypt"), "{err}");
    assert!(!err.contains("vissue"), "{err}");
    assert_eq!(world.commits(), before, "{}", said(&filed));
    assert!(!marker.exists(), "vissue ran\n{}", said(&filed));
    assert!(!board_has_title(&world, "x"), "{}", said(&filed));
}

/// `--quorum` and `--scope`, with no title, name all three missing pieces.
#[test]
fn scope_and_quorum_without_a_title_name_three_clauses() {
    let world = World::with_vissue_on_path();
    let before = world.commits();
    let (filed, marker) = shimmed(
        &world,
        &["file", "--quorum", "3", "--scope", "team", "-p", "demo"],
    );
    assert_eq!(filed.status.code(), Some(2), "{}", said(&filed));
    assert!(filed.stdout.is_empty(), "{}", said(&filed));
    let err = stderr(&filed);
    assert_eq!(
        err.trim(),
        "ljos file: --scope needs --encrypt, --quorum needs --deadline, and <TITLE>.",
        "{err}"
    );
    assert_eq!(world.commits(), before, "{}", said(&filed));
    assert!(!marker.exists(), "vissue ran\n{}", said(&filed));
}

/// Any other missing name beside the scope keeps clap's value name.
#[test]
fn scope_keeps_the_value_name_of_another_missing_flag() {
    let world = World::with_vissue_on_path();
    let before = world.commits();
    let (filed, marker) = shimmed(
        &world,
        &[
            "file",
            "--type-checked",
            "--scope",
            "team",
            "-p",
            "demo",
            "x",
        ],
    );
    assert_eq!(filed.status.code(), Some(2), "{}", said(&filed));
    assert!(filed.stdout.is_empty(), "{}", said(&filed));
    let err = stderr(&filed);
    assert_eq!(
        err.trim(),
        "ljos file: --scope needs --encrypt, and --type <KIND>.",
        "{err}"
    );
    assert_eq!(world.commits(), before, "{}", said(&filed));
    assert!(!marker.exists(), "vissue ran\n{}", said(&filed));
}

/// A valid `--encrypt` leaves a missing `--deadline` on the plain line.
#[test]
fn quorum_with_encrypt_keeps_the_deadline_line() {
    let world = World::with_vissue_on_path();
    let before = world.commits();
    for args in [
        &[
            "file",
            "--quorum",
            "3",
            "--encrypt",
            "--scope",
            "team",
            "-p",
            "demo",
            "x",
        ][..],
        &["file", "--quorum", "3", "--encrypt", "-p", "demo", "x"][..],
    ] {
        let filed = world.ljos(args);
        let err = stderr(&filed);
        assert_eq!(filed.status.code(), Some(2), "{args:?}\n{err}");
        assert!(filed.stdout.is_empty(), "{args:?}\n{err}");
        assert_eq!(err.trim(), DEADLINE, "{args:?}\n{err}");
        assert!(!err.contains(REFUSAL), "{args:?}\n{err}");
        assert!(!err.contains("--scope needs"), "{args:?}\n{err}");
        assert_eq!(world.commits(), before, "{args:?}\n{err}");
    }
}

#[test]
fn encrypt_alone_still_files() {
    let world = World::with_vissue_on_path();
    let lists = create_help_lists_encrypt(&world);
    if lists {
        enroll(&world, None);
    }
    let filed = world.ljos(&[
        "file",
        "--encrypt",
        "-p",
        "demo",
        "--top",
        "Rotate the signing keys",
    ]);
    let err = stderr(&filed);
    assert!(
        !err.contains(REFUSAL),
        "encrypt alone was refused\n{}",
        said(&filed)
    );
    if lists {
        assert!(filed.status.success(), "{}", said(&filed));
    }
}

#[test]
fn encrypt_with_scope_is_not_refused_by_ljos() {
    let world = World::with_vissue_on_path();
    let lists = create_help_lists_encrypt(&world);
    if lists {
        enroll(&world, Some("team"));
    }
    let filed = world.ljos(&[
        "file",
        "--encrypt",
        "--scope",
        "team",
        "-p",
        "demo",
        "--top",
        "scope team",
    ]);
    let err = stderr(&filed);
    assert!(!err.contains(REFUSAL), "{err}");
    if lists {
        assert!(filed.status.success(), "{}", said(&filed));
        assert!(
            err.contains("[sealed:team]"),
            "scope was not team\n{}",
            said(&filed)
        );
    }
}

#[test]
fn the_mcp_file_tool_refuses_scope_without_encrypt() {
    let world = World::with_vissue_on_path();
    let before = world.commits();
    let (dir, marker) = install_shim(&world);
    let calls = [serde_json::json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": {
            "name": "ljos_file",
            "arguments": {
                "title": "x",
                "scope": "team",
                "project": "demo",
                "seat": "alice"
            }
        }
    })];
    let answers = mcp_with_path(&world, &calls, Some(&dir));
    let (is_error, text) = answer(&answers, 2);
    assert!(!marker.exists(), "vissue ran\n{text}");
    assert!(is_error, "{text}");
    assert!(text.contains(REFUSAL), "{text}");
    assert!(
        text.contains("--scope") && text.contains("--encrypt"),
        "{text}"
    );
    assert!(!text.contains("vissue"), "{text}");
    assert_eq!(world.commits(), before, "{text}");
    assert!(!board_has_title(&world, "x"), "{text}");
}

/// The `scope` field an agent reads from `tools/list` names `encrypt`.
#[test]
fn the_file_tool_scope_field_says_encrypt() {
    let world = World::with_vissue_on_path();
    let calls = [serde_json::json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/list"
    })];
    let answers = mcp(&world, &calls);
    let listed = answers
        .iter()
        .find(|answer| answer["id"] == 2)
        .unwrap_or_else(|| panic!("no tools/list: {answers:?}"));
    let desc = listed["result"]["tools"]
        .as_array()
        .unwrap_or_else(|| panic!("{listed}"))
        .iter()
        .find(|tool| tool["name"] == "ljos_file")
        .unwrap_or_else(|| panic!("{listed}"))["inputSchema"]["properties"]["scope"]["description"]
        .as_str()
        .unwrap_or_else(|| panic!("{listed}"));
    assert!(desc.contains("needs `encrypt`"), "{desc}");
}

/// `ljos file --help` says a scope needs `--encrypt`, and keeps the vissue sentence.
#[test]
fn file_help_says_scope_needs_encrypt() {
    let world = World::with_vissue_on_path();
    let help = world.ljos(&["file", "--help"]);
    let text = format!("{}{}", stdout(&help), stderr(&help));
    let start = text
        .find("Recipient scope")
        .unwrap_or_else(|| panic!("{text}"));
    let rest = &text[start..];
    let paragraph = rest.split("\n\n").next().unwrap_or(rest);
    assert!(
        paragraph.contains("--encrypt"),
        "scope paragraph lacks --encrypt:\n{paragraph}"
    );
    assert!(
        paragraph.contains("0.26.0"),
        "scope paragraph lost the vissue sentence:\n{paragraph}"
    );
}

#[test]
fn from_conflict_message_is_unchanged() {
    let world = World::with_vissue_on_path();
    let before = world.commits();
    let filed = world.ljos(&["file", "--from", "rows.tsv", "--scope", "team"]);
    assert_eq!(filed.status.code(), Some(2), "{}", said(&filed));
    let err = stderr(&filed);
    assert!(err.contains("cannot be used with"), "{err}");
    assert!(err.contains("--from"), "{err}");
    assert!(err.contains("--scope"), "{err}");
    assert!(!err.contains(REFUSAL), "{err}");
    assert_eq!(world.commits(), before, "{}", said(&filed));
}
