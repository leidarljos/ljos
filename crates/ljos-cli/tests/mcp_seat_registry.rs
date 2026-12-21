//! A tracker write through the server accepts any valid seat name, including
//! one `vissue.toml` does not list. Reads stay open.

ljos_test_boot::harness!();
use std::path::Path;

/// A server under `root` with a cleared environment, and a way to call it.
fn server(root: &Path) -> impl Fn(&str, serde_json::Value) -> String {
    server_with(root, "seats = [\"cursor\", \"saddle\"]\n", "")
}

fn server_with(
    root: &Path,
    vissue_toml: &str,
    extra_env: &str,
) -> impl Fn(&str, serde_json::Value) -> String {
    let tracker = root.join("tracker");
    std::fs::create_dir_all(&tracker).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), vissue_toml).unwrap();
    let quote = |value: &str| format!("'{}'", value.replace('\'', "'\"'\"'"));
    let server = root.join("server");
    let body = format!(
        "#!/bin/sh\nexec env -i PATH=/usr/bin:/bin HOME={home} \
         XDG_CONFIG_HOME={home}/config XDG_RUNTIME_DIR={home} \
         XDG_STATE_HOME={home}/state XDG_DATA_HOME={home}/data \
         VISSUE_ROOT={tracker} ISSUE_ROOT={tracker} VISSUE_NO_ROUTE=1 \
         LJOS_TRACKER_GIT=off PACKSET_URL=off LJOS_ASK_PACK=off LJOS_MCP_TOOLS=all \
         {extra_env} {binary}\n",
        home = quote(root.to_str().unwrap()),
        tracker = quote(tracker.to_str().unwrap()),
        binary = quote(env!("CARGO_BIN_EXE_ljos-mcp")),
    );
    ljos_cli::install_executable_mode(&server, body, 0o700).unwrap();
    move |name: &str, arguments: serde_json::Value| {
        ljos_cli::mcp_forward(
            &server,
            "LJOS_MCP_FORWARDED",
            Some(serde_json::json!({
                "protocolVersion": "2025-06-18", "capabilities": {},
                "clientInfo": {"name": "some-client", "version": "1"}
            })),
            serde_json::json!({"name": name, "arguments": arguments}),
        )
        .unwrap()
        .to_string()
    }
}

#[test]
fn any_named_seat_writes_even_when_vissue_toml_lists_other_seats() {
    let root = tempfile::tempdir().unwrap();
    let call = server(root.path());
    let note = |seat: &str| {
        call(
            "ljos_note",
            serde_json::json!({"seat": seat, "issue": "proj-aaaa", "text": "progress"}),
        )
    };

    for seat in ["cursor-nrfrlk4f2u", "stranger"] {
        for (tool, mut args) in [
            (
                "ljos_finish",
                serde_json::json!({"issue": "proj-aaaa", "lesson": "x"}),
            ),
            (
                "ljos_note",
                serde_json::json!({"issue": "proj-aaaa", "text": "progress"}),
            ),
            ("ljos_claim", serde_json::json!({"node": "proj-aaaa"})),
            (
                "ljos_playbook",
                serde_json::json!({"issue": "proj-aaaa", "name": "sit"}),
            ),
            (
                "ljos_vote",
                serde_json::json!({"issue": "proj-aaaa", "choice": "accept", "used": "none"}),
            ),
            (
                "ljos_vote",
                serde_json::json!({"issue": "proj-aaaa", "withdraw": true}),
            ),
            (
                "ljos_predict",
                serde_json::json!({"issue": "proj-aaaa", "expect": "accept"}),
            ),
            (
                "ljos_bump_plan",
                serde_json::json!({"bundle": "bundle", "project": "proj", "parent": "proj-aaaa"}),
            ),
        ] {
            args["seat"] = serde_json::Value::from(seat);
            let said = call(tool, args);
            assert!(!said.contains("no seat named"), "{seat} {tool}: {said}");
            assert!(!said.contains("seat-unlisted"), "{seat} {tool}: {said}");
        }
    }
    let tally = call(
        "ljos_vote",
        serde_json::json!({"seat": "saddle", "issue": "proj-aaaa"}),
    );
    assert!(
        !tally.contains("no seat named"),
        "a tally is a read: {tally}"
    );
    let dry = call(
        "ljos_bump_plan",
        serde_json::json!({"seat": "saddle", "bundle": "bundle", "project": "proj", "parent": "proj-aaaa", "dry_run": true}),
    );
    assert!(!dry.contains("no seat named"), "a dry run is a read: {dry}");

    let listed = note("saddle");
    assert!(!listed.contains("no seat named"), "{listed}");
    let read = call(
        "ljos_deed",
        serde_json::json!({"seat": "saddle", "issue": "proj-aaaa"}),
    );
    assert!(!read.contains("no seat named"), "listing is a read: {read}");
}

#[test]
fn a_listed_seat_cannot_write_as_another_assignee() {
    let root = tempfile::tempdir().unwrap();
    let call = server(root.path());
    for (tool, args) in [
        ("ljos_claim", serde_json::json!({"node": "proj-aaaa"})),
        ("ljos_release", serde_json::json!({"node": "proj-aaaa"})),
        ("ljos_complete", serde_json::json!({"node": "proj-aaaa"})),
        ("ljos_sitting", serde_json::json!({"issue": "proj-aaaa"})),
        (
            "ljos_finish",
            serde_json::json!({"issue": "proj-aaaa", "lesson": "x"}),
        ),
    ] {
        let mut args = args;
        args["seat"] = "saddle".into();
        args["assignee"] = "stranger".into();
        let said = call(tool, args);
        assert!(said.contains("\"isError\":false"), "{tool}: {said}");
        assert!(said.contains("label assignee-mismatch"), "{tool}: {said}");
        assert!(
            said.contains("stranger is not this seat, saddle"),
            "{tool}: {said}"
        );
    }
}

#[test]
fn a_listed_seat_records_a_persona_ballot() {
    let root = tempfile::tempdir().unwrap();
    let call = server(root.path());
    let seats = root.path().join("config/ljos/seats.toml");
    std::fs::create_dir_all(seats.parent().unwrap()).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&seats, "seats = [\"saddle\", \"stranger\"]\n").unwrap();
    for args in [
        serde_json::json!({"issue": "proj-aaaa", "choice": "accept", "used": "none"}),
        serde_json::json!({"issue": "proj-aaaa", "withdraw": true}),
    ] {
        let mut args = args;
        args["seat"] = "saddle".into();
        args["as"] = "stranger".into();
        let said = call("ljos_vote", args);
        assert!(!said.contains("not this seat"), "{said}");
    }
}

#[test]
fn a_listed_seat_forecasts_as_a_persona() {
    let root = tempfile::tempdir().unwrap();
    let call = server(root.path());
    let said = call(
        "ljos_predict",
        serde_json::json!({"seat": "saddle", "issue": "proj-aaaa", "expect": "accept", "as": "stranger"}),
    );
    assert!(!said.contains("not this seat"), "{said}");
}

#[test]
fn malformed_seat_names_are_refused_on_mcp_writes_without_fallback() {
    let too_long = "a".repeat(65);
    let malformed = [
        "../evil",
        "a/b",
        "a\\b",
        "--flag",
        "alice\nbob",
        "alice\tfoo",
        "alice  bob",
        "alice\n",
        "caf\u{00e9}",
        "..",
        "---",
        "/",
        "\u{1f980}",
        "runner",
        "agent",
        "seat",
        "you",
        "every-seat",
        "sand-subagent-1",
        "example-host-sand-sub",
        too_long.as_str(),
    ];

    for extra_env in ["", "LJOS_SEAT=saddle"] {
        let root = tempfile::tempdir().unwrap();
        let call = server_with(root.path(), "seats = [\"cursor\", \"saddle\"]\n", extra_env);
        for bad in malformed {
            let said = call(
                "ljos_note",
                serde_json::json!({"seat": bad, "issue": "proj-aaaa", "text": "progress"}),
            );
            assert!(
                said.contains("\"isError\":true"),
                "env={extra_env:?} ljos_note seat={bad:?} was not refused as error: {said}"
            );
            assert!(
                !said.contains("proj-aaaa"),
                "env={extra_env:?} ljos_note seat={bad:?} reached tracker handler: {said}"
            );
        }
        for bad in [
            "../evil",
            "--flag",
            "alice\nbob",
            "alice  bob",
            "runner",
            "agent",
            "sand-subagent-1",
        ] {
            for (tool, mut args) in [
                ("ljos_claim", serde_json::json!({"node": "proj-aaaa"})),
                (
                    "ljos_vote",
                    serde_json::json!({"issue": "proj-aaaa", "choice": "accept", "used": "none"}),
                ),
                ("ljos_remember", serde_json::json!({"text": "some lesson"})),
            ] {
                args["seat"] = serde_json::Value::from(bad);
                let said = call(tool, args);
                assert!(
                    said.contains("\"isError\":true"),
                    "env={extra_env:?} {tool} seat={bad:?} was not refused as error: {said}"
                );
                assert!(
                    !said.contains("proj-aaaa"),
                    "env={extra_env:?} {tool} seat={bad:?} reached tracker handler: {said}"
                );
            }
        }
    }

    // Malformed `assignee` on MCP claim is rejected with isError:true, including
    // traversal disguised as the calling seat and malformed `@tag` / `:scope`.
    let root = tempfile::tempdir().unwrap();
    let call = server(root.path());
    for bad in [
        "../evil",
        "../saddle",
        "a/b",
        "--flag",
        "alice\nbob",
        "alice\tfoo",
        "alice  bob",
        "saddle\n",
        "caf\u{00e9}",
        "\u{1f980}",
        "runner",
        "saddle@../evil",
        "saddle:../evil",
    ] {
        let said = call(
            "ljos_claim",
            serde_json::json!({"seat": "saddle", "node": "proj-aaaa", "assignee": bad}),
        );
        assert!(
            said.contains("\"isError\":true"),
            "ljos_claim assignee={bad:?} was not refused as error: {said}"
        );
        assert!(
            !said.contains("proj-aaaa"),
            "ljos_claim assignee={bad:?} reached claim handler: {said}"
        );
    }

    // Valid single-name and name-hash seats still pass seat validation.
    for good in [
        "cursor",
        "cursor-nrfrlk4f2u",
        "impl-a",
        "ttech-rev-a",
        "rgplot-review-01",
        "seat-7acf430",
    ] {
        let said = call(
            "ljos_note",
            serde_json::json!({"seat": good, "issue": "proj-aaaa", "text": "progress"}),
        );
        assert!(
            !said.contains("invalid seat name") && !said.contains("seat-unlisted"),
            "valid seat {good:?} failed validation: {said}"
        );
    }
}

#[test]
fn display_name_seat_is_accepted_on_mcp_remember_note_and_search() {
    let _env_read = ljos_test_boot::env_read_lock();
    let root = tempfile::tempdir().unwrap();
    let call = server(root.path());

    let remembered = call(
        "ljos_remember",
        serde_json::json!({"seat": "Anneal Paper", "text": "Use the hyphenated seat slug."}),
    );
    assert!(
        !remembered.contains("invalid seat name"),
        "display name seat was rejected on ljos_remember: {remembered}"
    );

    let noted = call(
        "ljos_note",
        serde_json::json!({"seat": "Anneal Paper", "issue": "proj-aaaa", "text": "progress"}),
    );
    assert!(
        !noted.contains("invalid seat name") && !noted.contains("seat-unlisted"),
        "display name seat was rejected on ljos_note: {noted}"
    );

    let searched = call(
        "ljos_search",
        serde_json::json!({"seat": "Anneal Paper", "query": "seat"}),
    );
    assert!(
        !searched.contains("invalid seat name"),
        "display name seat failed on ljos_search: {searched}"
    );

    let bad = call(
        "ljos_remember",
        serde_json::json!({"seat": "anneal_paper", "text": "bad seat"}),
    );
    assert!(
        bad.contains("\"isError\":true")
            && bad.contains("invalid seat name")
            && bad.contains("try `anneal-paper`"),
        "malformed seat did not return normalized suggestion: {bad}"
    );
}

#[test]
fn corrupt_vissue_toml_refuses_mcp_tracker_writes() {
    let root = tempfile::tempdir().unwrap();
    let call = server_with(root.path(), "seats = [\"saddle\"\n", "");
    let said = call(
        "ljos_note",
        serde_json::json!({"seat": "saddle", "issue": "proj-aaaa", "text": "progress"}),
    );
    assert!(said.contains("label seat-unlisted"), "{said}");
    assert!(said.contains("is not TOML"), "{said}");
}
