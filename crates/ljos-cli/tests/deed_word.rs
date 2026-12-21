//! `ljos evidence` and `ljos current` name a command when a word is not a deed id.
//!
//! A stored deed prints `deedar`'s own text, and `ljos evidence` adds its `at=` lines.
//! A missing deed keeps `deedar`'s own text, also when the store path holds the phrase.
//! `record` with no command, and two words, keep the lines they already print.

ljos_test_boot::harness!();

#[path = "common/deed_world.rs"]
mod deed_world;

use std::path::{Path, PathBuf};
use std::process::Output;

use deed_world::{said, stderr, stdout, World};

const CSV: &str = "model,score\nalpha,0.91\nbeta,0.87\n";

fn refusal_line(verb: &str, word: &str) -> String {
    format!(
        "{verb}: {word} is not a deed accession. \
         `ljos {verb} ACCESSION` takes the id= line `deedar create` prints, \
         and `ljos deed ISSUE` lists the deeds a ticket cites."
    )
}

/// A `deedar` that prints the phrase the refusal keys on.
///
/// Pinned `deedar` 0.8.1 says `unknown accession` for every unmatched word,
/// so these rows speak the older line the refusal reads.
fn speak_invalid(world: &World) -> PathBuf {
    let dir = world.dir().join("shim-deedar");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("deedar");
    ljos_cli::install_executable(
        &path,
        "#!/bin/sh\n\
         if [ \"$1\" = \"--version\" ]; then\n\
           printf '%s\\n' 'deedar 0.8.1'\n\
           exit 0\n\
         fi\n\
         word=$2\n\
         if [ \"$DEED_SHIM\" = missing ]; then\n\
           printf 'deedar: deed not found: %s\\n' \"$word\" >&2\n\
           exit 1\n\
         fi\n\
         if [ \"$DEED_SHIM\" = store ]; then\n\
           printf '%s\\n' 'deedar: store io: open /tmp/invalid deed id: denied' >&2\n\
           exit 1\n\
         fi\n\
         printf 'deedar: invalid deed id: %s\\n' \"$word\" >&2\n\
         exit 1\n",
    )
    .unwrap_or_else(|err| panic!("install deedar shim: {err}"));
    dir
}

fn ljos_shim(world: &World, dir: &Path, mode: Option<&str>, args: &[&str]) -> Output {
    let path = format!(
        "{}:{}",
        dir.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let mut cmd = world.command(env!("CARGO_BIN_EXE_ljos"));
    cmd.env("PATH", path);
    if let Some(mode) = mode {
        cmd.env("DEED_SHIM", mode);
    }
    cmd.args(args).output().unwrap()
}

fn assert_refusal(out: &Output, verb: &str, word: &str) {
    assert_eq!(out.status.code(), Some(1), "{}", said(out));
    assert!(stdout(out).is_empty(), "{}", said(out));
    let err = stderr(out);
    assert!(err.contains(&refusal_line(verb, word)), "{err}");
    assert!(!err.contains("deedar failed"), "{err}");
    assert!(!err.contains("deedar exited"), "{err}");
    assert!(!err.contains("invalid deed id"), "{err}");
    assert!(err.contains(verb), "{err}");
    assert!(err.contains(word), "{err}");
    assert!(err.contains("ljos deed ISSUE"), "{err}");
}

fn stored(world: &World) -> String {
    let path = world.write("scores.csv", CSV);
    let made = world
        .command("deedar")
        .args([
            "create", "file", "--name", "scores", "--path", &path, "--agent", "alice",
        ])
        .output()
        .unwrap();
    assert!(made.status.success(), "{}", said(&made));
    stdout(&made)
        .lines()
        .find_map(|line| line.strip_prefix("accession="))
        .unwrap()
        .to_string()
}

#[test]
fn a_ticket_id_is_not_a_deed_accession() {
    let world = World::new();
    let dir = speak_invalid(&world);
    for verb in ["evidence", "current"] {
        let out = ljos_shim(&world, &dir, None, &[verb, "proj-1a2b"]);
        assert_refusal(&out, verb, "proj-1a2b");
    }
}

#[test]
fn the_word_show_is_not_a_deed_accession() {
    let world = World::new();
    let dir = speak_invalid(&world);
    for verb in ["evidence", "current"] {
        let out = ljos_shim(&world, &dir, None, &[verb, "show"]);
        assert_refusal(&out, verb, "show");
    }
}

#[test]
fn a_stored_deed_prints_the_same_lines_as_deedar() {
    let world = World::new();
    let accession = stored(&world);

    let evidence = world
        .command("deedar")
        .args(["evidence", &accession])
        .output()
        .unwrap();
    assert!(evidence.status.success(), "{}", said(&evidence));
    let via = world.ljos(&["evidence", &accession]);
    assert!(via.status.success(), "{}", said(&via));
    assert_eq!(stderr(&via), stderr(&evidence));
    assert_eq!(
        stdout(&via),
        ljos_cli::evidence_here(&stdout(&evidence)),
        "{}",
        said(&via)
    );

    let current = world
        .command("deedar")
        .args(["current", &accession])
        .output()
        .unwrap();
    assert!(current.status.success(), "{}", said(&current));
    let via = world.ljos(&["current", &accession]);
    assert!(via.status.success(), "{}", said(&via));
    assert_eq!(stdout(&via), stdout(&current), "{}", said(&via));
    assert_eq!(stderr(&via), stderr(&current), "{}", said(&via));
}

#[test]
fn a_missing_deed_keeps_deedar_not_found() {
    let world = World::new();
    let dir = speak_invalid(&world);
    let word = "deed-file-nosuch-v1";
    for verb in ["evidence", "current"] {
        let out = ljos_shim(&world, &dir, Some("missing"), &[verb, word]);
        assert_eq!(out.status.code(), Some(1), "{}", said(&out));
        let err = stderr(&out);
        assert!(err.contains("deed not found"), "{err}");
        assert!(err.contains(word), "{err}");
        assert!(!err.contains("is not a deed accession"), "{err}");
        assert!(!err.contains("ljos deed ISSUE"), "{err}");
    }
}

#[test]
fn a_store_path_with_the_phrase_keeps_deedar_text() {
    let world = World::new();
    let dir = speak_invalid(&world);
    for verb in ["evidence", "current"] {
        let out = ljos_shim(&world, &dir, Some("store"), &[verb, "proj-1a2b"]);
        assert_eq!(out.status.code(), Some(1), "{}", said(&out));
        let err = stderr(&out);
        assert!(err.contains("deedar failed (exit 1): store io"), "{err}");
        assert!(!err.contains("is not a deed accession"), "{err}");
    }
}

#[test]
fn a_store_url_with_the_phrase_keeps_unknown_accession() {
    let world = World::new();
    let store = world.dir().join("invalid deed id");
    std::fs::create_dir_all(&store).unwrap();
    let word = "deed-file-nosuch-v1";
    for verb in ["evidence", "current"] {
        let out = world
            .command(env!("CARGO_BIN_EXE_ljos"))
            .env("DEEDAR_URL", format!("file://{}", store.display()))
            .args([verb, word])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1), "{}", said(&out));
        let err = stderr(&out);
        assert!(
            err.contains("deedar failed (exit 1): unknown accession"),
            "{err}"
        );
        assert!(err.contains(word), "{err}");
        assert!(!err.contains("is not a deed accession"), "{err}");
    }
}

#[test]
fn a_missing_accession_on_the_pinned_deedar_is_not_rewritten() {
    let world = World::new();
    let word = "deed-file-nosuch-v1";
    for verb in ["evidence", "current"] {
        let out = world.ljos(&[verb, word]);
        assert_eq!(out.status.code(), Some(1), "{}", said(&out));
        let err = stderr(&out);
        assert!(err.contains("unknown accession"), "{err}");
        assert!(err.contains(word), "{err}");
        assert!(err.contains("deedar failed"), "{err}");
        assert!(!err.contains("deedar exited"), "{err}");
        assert!(!err.contains("invalid deed id"), "{err}");
        assert!(!err.contains("is not a deed accession"), "{err}");
        assert!(!err.contains("ljos deed ISSUE"), "{err}");
    }
}

#[test]
fn a_ticket_word_on_the_pinned_deedar_is_not_rewritten() {
    let world = World::new();
    for (verb, word) in [("evidence", "proj-1a2b"), ("current", "show")] {
        let out = world.ljos(&[verb, word]);
        assert_eq!(out.status.code(), Some(1), "{}", said(&out));
        let err = stderr(&out);
        assert!(err.contains("unknown accession"), "{err}");
        assert!(err.contains(word), "{err}");
        assert!(err.contains("deedar failed"), "{err}");
        assert!(!err.contains("deedar exited"), "{err}");
        assert!(!err.contains("is not a deed accession"), "{err}");
    }
}

#[test]
fn evidence_record_without_a_command_keeps_its_line() {
    let world = World::new();
    let out = world.ljos(&["evidence", "record"]);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert!(stdout(&out).is_empty(), "{}", said(&out));
    let want = "evidence record: pass the test command after `--`, \
                as in `ljos evidence record -- cargo test`.";
    assert_eq!(stderr(&out).trim_end(), want);
}

#[test]
fn two_evidence_words_keep_their_line() {
    let world = World::new();
    let out = world.ljos(&["evidence", "a", "b"]);
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert!(stdout(&out).is_empty(), "{}", said(&out));
    assert_eq!(
        stderr(&out).trim_end(),
        "evidence: pass one deed accession, or `record -- COMMAND`"
    );
}

#[test]
fn the_helper_rewrites_an_invalid_deed_id_only() {
    let flat = anyhow::anyhow!("deedar failed (exit 1): invalid deed id: proj-1a2b");
    let got = ljos_cli::deed_id_refusal("evidence", "proj-1a2b", flat);
    assert_eq!(got.to_string(), refusal_line("evidence", "proj-1a2b"));

    let chained = anyhow::anyhow!("invalid deed id: show").context("deedar failed (exit 1)");
    let got = ljos_cli::deed_id_refusal("current", "show", chained);
    assert_eq!(got.to_string(), refusal_line("current", "show"));

    let other = anyhow::anyhow!("deedar failed (exit 1): deed not found: deed-file-nosuch-v1");
    let kept = format!("{other:#}");
    let got = ljos_cli::deed_id_refusal("evidence", "deed-file-nosuch-v1", other);
    assert_eq!(format!("{got:#}"), kept);
    assert!(!got.to_string().contains("is not a deed accession"));

    let spaced = anyhow::anyhow!("invalid deed id: a b");
    let got = ljos_cli::deed_id_refusal("current", "a b", spaced);
    assert_eq!(got.to_string(), refusal_line("current", "a b"));
    assert!(got
        .to_string()
        .contains("current: a b is not a deed accession"));

    let dashed = anyhow::anyhow!("invalid deed id: -show").context("outer");
    let got = ljos_cli::deed_id_refusal("evidence", "-show", dashed);
    assert_eq!(got.to_string(), refusal_line("evidence", "-show"));
    assert!(got
        .to_string()
        .starts_with("evidence: -show is not a deed accession"));

    for line in [
        "deedar failed (exit 1): unknown accession proj-1a2b; \
         `deedar --url file:///tmp/invalid deed id list`",
        "deedar failed (exit 1): store io: open /tmp/invalid deed id/store: permission denied",
    ] {
        let got = ljos_cli::deed_id_refusal("current", "proj-1a2b", anyhow::anyhow!("{line}"));
        assert_eq!(format!("{got:#}"), line);
    }
}
