//! `ljos file --scope` without `--encrypt` is refused by ljos, before vissue.

ljos_test_boot::harness!();

#[path = "common/deed_world.rs"]
mod deed_world;

use std::path::PathBuf;
use std::process::Output;

use deed_world::{answer, mcp, said, stderr, World};

/// The line ljos prints for `--scope` without `--encrypt`.
const REFUSAL: &str = "ljos file: --scope needs --encrypt.";

/// A `vissue` first on `PATH` that records a run and exits 99.
fn shimmed(world: &World, args: &[&str]) -> (Output, PathBuf) {
    let marker = world.dir().join("vissue-ran");
    let dir = world.dir().join("shim");
    let body = "#!/bin/sh\nprintf ran > \"$VISSUE_RAN_MARKER\"\nexit 99\n";
    ljos_cli::install_executable_mode(&dir.join("vissue"), body, 0o755).unwrap();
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
    assert_eq!(filed.status.code(), Some(2), "{}", said(&filed));
    assert!(filed.stdout.is_empty(), "{}", said(&filed));
    let err = stderr(&filed);
    assert!(err.contains(REFUSAL), "{err}");
    assert!(err.contains("--scope"), "{err}");
    assert!(err.contains("--encrypt"), "{err}");
    assert!(!err.contains("vissue"), "{err}");
    assert_eq!(world.commits(), before, "{}", said(&filed));
    assert!(!marker.exists(), "vissue ran\n{}", said(&filed));
    assert!(!board_has_title(&world, "x"), "{}", said(&filed));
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
    let answers = mcp(&world, &calls);
    let (is_error, text) = answer(&answers, 2);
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
