//! `ljos consensus` refuses an issue with no ballots, and `--json` prints
//! one JSON document a caller can parse whole. A pack that does not
//! answer leaves the push cite standing on nothing, as at the push gate.
//! `PACKSET_URL=off` is that same unread roster. A document whose cite
//! stands is read against a pack that answers with no personas.

ljos_test_boot::harness!();

#[path = "common/pty.rs"]
mod pty;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn script(dir: &Path, name: &str, body: &str) {
    let path = dir.join(name);
    ljos_cli::install_executable(&path, body).unwrap();
}

/// Fakes for the tracker and the model crate. `vissue vote ID --json`
/// answers `ballots`; the settles print what each tool prints.
fn fakes(ballots: &str) -> (tempfile::TempDir, PathBuf) {
    fakes_with(ballots, "consensus: rrf 2 of 2, settled")
}

/// [`fakes`] whose `vissue consensus` prints `settle`.
fn fakes_with(ballots: &str, settle: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    script(
        dir.path(),
        "vissue",
        &format!(
            "#!/bin/sh\ncase \"$1\" in\n  vote) echo '{ballots}' ;;\n  show) echo '{{\"id\":\"'\"$2\"'\"}}' ;;\n  consensus) echo '{settle}' ;;\n  *) exit 1 ;;\nesac\n"
        ),
    );
    script(
        dir.path(),
        "ljos-consensus",
        "#!/bin/sh\ncase \"$1\" in\n  settle) echo '{\"settled\":true,\"winner\":\"rrf\",\"shares\":{\"rrf\":1.0}}' ;;\n  *) echo '{}' ;;\nesac\n",
    );
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    (dir, home)
}

fn consensus(dir: &Path, home: &Path, args: &[&str]) -> Output {
    consensus_on(dir, home, args, "off")
}

/// [`consensus`] with `PACKSET_URL` set to `pack`.
fn consensus_on(dir: &Path, home: &Path, args: &[&str], pack: &str) -> Output {
    let mut all = vec!["consensus"];
    all.extend_from_slice(args);
    ljos_on(dir, home, &all, pack)
}

fn ljos_on(dir: &Path, home: &Path, args: &[&str], pack: &str) -> Output {
    let path = format!(
        "{}:{}",
        dir.display(),
        std::env::var("PATH").unwrap_or_default()
    );
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    return Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(args)
        .current_dir(dir)
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", path)
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join(".state"))
        .env("XDG_RUNTIME_DIR", home)
        .env("VISSUE_ROOT", home.join("tracker"))
        .env("PACKSET_URL", pack)
        // A consensus that may file a dissent is a tracker write.
        .env("LJOS_SEAT", "saddle")
        // The stub tracker holds no signature notes; this test reads the
        // shape of the JSON, and signed ballots have their own suite.
        .output()
        .unwrap();
}

#[test]
fn an_issue_with_no_ballots_does_not_settle() {
    let (dir, home) = fakes("[]");
    let out = consensus(dir.path(), &home, &["proj-n0v0"]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "settled with no ballots: {out:?}");
    assert!(err.contains("holds no ballots"), "{err}");
}

fn one_document(stdout: &[u8]) -> serde_json::Value {
    let text = String::from_utf8(stdout.to_vec()).unwrap();
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("not one JSON document ({e}): {text}"))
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
            let _ = std::io::Write::write_all(&mut stream, resp.as_bytes());
        }
    });
    format!("http://{addr}")
}

#[test]
fn json_is_one_document() {
    let (dir, home) = fakes(r#"[{"agent":"alice","choice":"rrf"},{"agent":"bob","choice":"rrf"}]"#);
    let pack = empty_pack();
    let out = consensus_on(dir.path(), &home, &["proj-v0te", "--json"], &pack);
    assert!(out.status.success(), "{out:?}");
    let doc = one_document(&out.stdout);
    assert_eq!(doc["push_cite"]["stands"], true, "{doc}");
    assert_eq!(doc["push_cite"]["choice"], "rrf", "{doc}");
    assert_eq!(doc["settle"]["winner"], "rrf", "{doc}");
    assert!(doc.get("tracker").is_none(), "{doc}");

    let compared = consensus_on(
        dir.path(),
        &home,
        &["proj-v0te", "--json", "--compare"],
        &pack,
    );
    assert!(compared.status.success(), "{compared:?}");
    let doc = one_document(&compared.stdout);
    assert_eq!(doc["settle"]["winner"], "rrf", "{doc}");
    assert_eq!(doc["tracker"], "consensus: rrf 2 of 2, settled", "{doc}");
}

/// Beside the push cite, the reading says whether the issue clears a
/// runner's push onto develop or main, under the quorum the person sets.
#[test]
fn the_reading_says_whether_a_protected_push_clears() {
    let (dir, home) = fakes(r#"[{"agent":"alice","choice":"rrf"},{"agent":"bob","choice":"rrf"}]"#);
    let pack = empty_pack();
    let out = consensus_on(dir.path(), &home, &["proj-v0te", "--json"], &pack);
    assert!(out.status.success(), "{out:?}");
    let doc = one_document(&out.stdout);
    let protected = &doc["protected_push"];
    // Two named ballots clear quorum 2.
    assert_eq!(protected["stands"], true, "{doc}");
    assert!(protected.get("refusal").is_none(), "{doc}");
    assert_eq!(protected["quorum"], 2, "{doc}");
    assert_eq!(
        protected["branches"],
        serde_json::json!(["develop", "main"]),
        "{doc}"
    );

    let config = home.join(".config").join("ljos");
    std::fs::create_dir_all(&config).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(config.join("ljos.toml"), "[gates]\nquorum = 3\n").unwrap();
    let out = consensus_on(dir.path(), &home, &["proj-v0te"], &pack);
    assert!(out.status.success(), "{out:?}");
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains(
            "protected push: proj-v0te does not clear a push onto `develop` or `main`: \
             the sitting has no settled consensus: 2 of the 3 names"
        ),
        "{text}"
    );
    let first = text.lines().next().unwrap_or("");
    assert_eq!(
        first,
        "verdict: the ballots pick rrf. They do not clear a push onto `develop` or `main`."
    );
    assert!(
        text.find("verdict:").unwrap() < text.find("settle").unwrap_or(usize::MAX),
        "the verdict leads, and the settle stays under it:\n{text}"
    );
}

#[test]
fn a_pack_that_does_not_answer_still_counts_the_ballots() {
    let (dir, home) = fakes(r#"[{"agent":"alice","choice":"rrf"},{"agent":"bob","choice":"rrf"}]"#);
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let down = format!("http://{}", closed.local_addr().unwrap());
    drop(closed);
    let out = consensus_on(dir.path(), &home, &["proj-v0te", "--json"], &down);
    let doc = one_document(&out.stdout);
    assert_eq!(doc["push_cite"]["stands"], true, "{doc}");
    let counted = doc["push_cite"]["counted"].as_str().unwrap_or_default();
    assert!(counted.contains("alice for rrf"), "{doc}");
    assert!(counted.contains("bob for rrf"), "{doc}");
}

#[test]
fn unresolved_verdict_names_the_issue_id() {
    let pack = empty_pack();
    for ballots in [
        r#"[{"agent":"saddle","choice":"rrf"}]"#,
        r#"[{"agent":"alice","choice":"rrf"},{"agent":"bob","choice":"bm25"}]"#,
    ] {
        let (dir, home) = fakes(ballots);
        let out = consensus_on(dir.path(), &home, &["proj-v0te", "--no-file"], &pack);
        assert!(out.status.success(), "{out:?}");
        let text = String::from_utf8_lossy(&out.stdout);
        let first = text.lines().next().unwrap_or("");
        assert!(
            first.contains("ljos vote proj-v0te --for OPTION") && !first.contains("ISSUE"),
            "verdict did not name proj-v0te:\n{text}"
        );
    }
}

/// The command a line tells the caller to run, with the placeholder filled.
fn named_vote(line: &str) -> Vec<String> {
    let command = line
        .split('`')
        .find(|part| part.starts_with("ljos vote "))
        .unwrap_or_else(|| panic!("no vote command in {line:?}"));
    command
        .split_whitespace()
        .skip(1)
        .map(|word| if word == "OPTION" { "rrf" } else { word }.to_string())
        .collect()
}

#[test]
fn the_vote_a_consensus_names_is_one_the_vote_command_takes() {
    let pack = empty_pack();
    let (dir, home) = fakes(r#"[{"agent":"saddle","choice":"rrf"}]"#);
    let out = consensus_on(dir.path(), &home, &["proj-v0te", "--no-file"], &pack);
    assert!(out.status.success(), "{out:?}");
    let verdict = String::from_utf8_lossy(&out.stdout).to_string();
    let mut said = vec![verdict.lines().next().unwrap_or("").to_string()];

    let (empty, empty_home) = fakes("[]");
    let refused = consensus_on(empty.path(), &empty_home, &["proj-n0v0"], &pack);
    said.push(String::from_utf8_lossy(&refused.stderr).to_string());

    for line in said {
        let words = named_vote(&line);
        let args: Vec<&str> = words.iter().map(String::as_str).collect();
        let (dir, home) = fakes("[]");
        let ran = ljos_on(dir.path(), &home, &args, &pack);
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&ran.stdout),
            String::from_utf8_lossy(&ran.stderr)
        );
        assert!(
            !text.contains("a ballot records what it used"),
            "`ljos {}` was refused for a missing `--used`:\n{text}",
            args.join(" ")
        );
    }
}

/// The tracker's settle is the page a person reads. On a terminal it wraps
/// to the width, and on a pipe it is the tracker's text as it printed it.
#[test]
fn the_tracker_settle_page_wraps_on_a_tty() {
    let settle = "consensus: rrf 2 of 2 settled by social power over every ballot the tracker read for this issue";
    let (dir, home) = fakes_with(
        r#"[{"agent":"alice","choice":"rrf"},{"agent":"bob","choice":"rrf"}]"#,
        settle,
    );
    let piped = consensus(dir.path(), &home, &["proj-v0te", "--no-file"]);
    assert!(piped.status.success(), "{piped:?}");
    let piped = String::from_utf8_lossy(&piped.stdout).into_owned();
    assert!(piped.contains(&format!("{settle}\n")), "{piped}");

    let cols = 40;
    let path = format!(
        "{}:{}",
        dir.path().display(),
        std::env::var("PATH").unwrap_or_default()
    );
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ljos"));
    cmd.args(["consensus", "proj-v0te", "--no-file"])
        .current_dir(dir.path())
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join(".state"))
        .env("XDG_RUNTIME_DIR", &home)
        .env("VISSUE_ROOT", home.join("tracker"))
        .env("PACKSET_URL", "off")
        .env("LJOS_SEAT", "saddle")
        .env("COLUMNS", cols.to_string())
        .stdin(std::process::Stdio::null());
    let term = pty::Pty::open();
    term.attach_output(&mut cmd);
    let child = term.spawn(&mut cmd);
    let out = term.wait_output(child, 30);
    term.finish_reading();
    let shown = term.shown().replace("\r\n", "\n");
    assert!(out.status.success(), "{shown}");
    let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(words(&shown).contains(settle), "{shown}");
    assert!(
        !shown.contains(settle),
        "the settle line did not wrap:\n{shown}"
    );
    let page = &shown[shown.find("consensus: rrf").expect("the settle page")..];
    for line in page.lines() {
        assert!(
            line.chars().count() <= cols,
            "cols={cols}: {line:?}\n{shown}"
        );
    }
}
