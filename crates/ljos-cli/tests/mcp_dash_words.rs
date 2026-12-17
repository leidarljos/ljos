//! `ljos_file` and `ljos_note` hand a word that starts with a dash to
//! `ljos` as written, and `ljos note` hands it on to vissue the same way.
//! These tests run the real `vissue` on a git tracker in commit mode.
//! They also run a note on a held issue.

ljos_test_boot::harness!();

#[path = "common/deed_world.rs"]
mod deed_world;

use deed_world::{answer, mcp, said, World, ISSUE};

fn board(world: &World) -> String {
    std::fs::read_to_string(world.tracker().join("Software/demo/issues.org")).unwrap()
}

#[test]
fn the_mcp_file_tool_files_a_dash_title_and_body() {
    let world = World::new();
    let before = world.commits();
    let call = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {
    "name": "ljos_file", "arguments": {
        "seat": "alice",
        "project": "demo",
        "top": true,
        "title": "--force the deploy",
        "body": "--hello world",
        "priority": "B",
    }}});
    let (failed, text) = answer(&mcp(&world, &[call]), 1);
    assert!(!failed, "{text}");
    assert_eq!(world.commits(), before + 1, "{text}");
    let org = board(&world);
    assert!(org.contains("[#B] --force the deploy"), "{org}\n{text}");
    assert!(
        org.lines().any(|line| line == "--hello world"),
        "{org}\n{text}"
    );
}

#[test]
fn the_mcp_note_tool_notes_a_dash_text() {
    let world = World::new();
    let before = world.commits();
    let call = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {
    "name": "ljos_note", "arguments": {
        "seat": "alice",
        "issue": ISSUE,
        "text": "--tried a longer timeout",
    }}});
    let (failed, text) = answer(&mcp(&world, &[call]), 1);
    assert!(!failed, "{text}");
    assert_eq!(world.commits(), before + 1, "{text}");
    let org = board(&world);
    assert!(org.contains("--tried a longer timeout"), "{org}\n{text}");
    assert!(!org.contains("-- --tried"), "{org}\n{text}");
}

#[test]
fn ljos_note_hands_a_dash_text_to_vissue_after_the_separator() {
    let world = World::new();
    let before = world.commits();
    let noted = world.ljos(&["note", ISSUE, "--", "--tried a longer timeout"]);
    assert!(noted.status.success(), "{}", said(&noted));
    assert_eq!(world.commits(), before + 1, "{}", said(&noted));
    let org = board(&world);
    assert!(
        org.contains("--tried a longer timeout"),
        "{org}\n{}",
        said(&noted)
    );
    assert!(!org.contains("-- --tried"), "{org}\n{}", said(&noted));
}

fn noted(org: &str, text: &str) -> bool {
    let line = format!("- Note: \"{text}\" [");
    org.lines().any(|found| found.starts_with(&line))
}

#[test]
fn ljos_note_keeps_a_text_that_is_the_separator() {
    let world = World::new();
    let before = world.commits();
    let noted_it = world.ljos(&["note", ISSUE, "--", "--"]);
    assert!(noted_it.status.success(), "{}", said(&noted_it));
    assert_eq!(world.commits(), before + 1, "{}", said(&noted_it));
    let org = board(&world);
    assert!(noted(&org, "--"), "{org}\n{}", said(&noted_it));
}

#[test]
fn ljos_note_keeps_a_separator_word_in_front_of_more_text() {
    let world = World::new();
    let before = world.commits();
    let noted_it = world.ljos(&["note", ISSUE, "--", "--", "hello"]);
    assert!(noted_it.status.success(), "{}", said(&noted_it));
    assert_eq!(world.commits(), before + 1, "{}", said(&noted_it));
    let org = board(&world);
    assert!(noted(&org, "-- hello"), "{org}\n{}", said(&noted_it));
    assert!(!noted(&org, "hello"), "{org}\n{}", said(&noted_it));
}

#[test]
fn the_mcp_note_tool_notes_a_text_that_is_the_separator() {
    let world = World::new();
    let before = world.commits();
    let call = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {
    "name": "ljos_note", "arguments": {
        "seat": "alice",
        "issue": ISSUE,
        "text": "--",
    }}});
    let (failed, text) = answer(&mcp(&world, &[call]), 1);
    assert!(!failed, "{text}");
    assert_eq!(world.commits(), before + 1, "{text}");
    let org = board(&world);
    assert!(noted(&org, "--"), "{org}\n{text}");
}

/// A hold, and a `--` that is a word of the note. The note on the held
/// issue keeps that word.
#[test]
fn ljos_note_on_a_hold_keeps_a_separator_word_in_front_of_more_text() {
    let world = World::new();
    world.hold(ISSUE);
    let before = world.commits();
    let noted_it = world.ljos(&["note", "ljos-hud", "--", "--", "hello"]);
    assert!(noted_it.status.success(), "{}", said(&noted_it));
    assert_eq!(world.commits(), before + 1, "{}", said(&noted_it));
    let org = board(&world);
    assert!(
        noted(&org, "ljos-hud -- hello"),
        "{org}\n{}",
        said(&noted_it)
    );
    assert!(!noted(&org, "ljos-hud hello"), "{org}\n{}", said(&noted_it));
}

/// A hold, and a note that is only the word `--`.
#[test]
fn ljos_note_on_a_hold_keeps_a_text_that_is_the_separator() {
    let world = World::new();
    world.hold(ISSUE);
    let before = world.commits();
    let noted_it = world.ljos(&["note", "--", "--"]);
    assert!(noted_it.status.success(), "{}", said(&noted_it));
    assert_eq!(world.commits(), before + 1, "{}", said(&noted_it));
    let org = board(&world);
    assert!(noted(&org, "--"), "{org}\n{}", said(&noted_it));
}
