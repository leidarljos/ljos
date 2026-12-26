//! MCP `ljos_release` on a finished node whose text only names a gone hold.
//! The tracker logbook and `HEAD` stay on the seed commit.

ljos_test_boot::harness!();

use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

fn script(dir: &Path, name: &str, body: &str) {
    ljos_cli::install_executable(&dir.join(name), body).unwrap();
}

fn git(tracker: &Path, args: &[&str]) -> String {
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("git")
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .args(args)
        .current_dir(tracker)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// `ljos_release` on a finished node with a gone older-tag hold.
/// The tracker names `other-seat`.
/// The file is byte-equal, with no `Released by`, and `HEAD` is the seed.
#[test]
fn release_naming_only_mcp_leaves_the_tracker_file() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let run = root.path().join("run");
    let tracker = root.path().join("tracker");
    std::fs::create_dir_all(home.join(".cursor")).unwrap();
    std::fs::create_dir_all(&run).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        home.join(".cursor/mcp.json"),
        r#"{"mcpServers":{"ljos":{"command":"/no/such/ljos-mcp"}}}"#,
    )
    .unwrap();
    let key = root.path().join("host.key");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&key, [0u8; 32]).unwrap();
    let issues = tracker.join("Software/Software/issues.org");
    std::fs::create_dir_all(issues.parent().unwrap()).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        &issues,
        "\
#+TITLE: Software issues
#+VISSUE: 1
#+CATEGORY: Software
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED

* STARTED [#C] Hand a heading back
:PROPERTIES:
:ID:         Software-ai7h
:CLAIMED_BY: other-seat
:END:
",
    )
    .unwrap();
    git(&tracker, &["init", "-q"]);
    git(&tracker, &["config", "user.email", "seat@example.invalid"]);
    git(&tracker, &["config", "user.name", "seat"]);
    git(&tracker, &["config", "core.hooksPath", "/dev/null"]);
    git(&tracker, &["add", "."]);
    git(&tracker, &["commit", "-q", "-m", "seed"]);
    let seed = git(&tracker, &["rev-parse", "HEAD"]);
    let seeded = std::fs::read(&issues).unwrap();
    let state = root.path().join("holder");
    let actor = ljos_cli::work_id("disk-saver@qi054obior:Software-ai7h");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&state, &actor).unwrap();
    script(
        root.path(),
        "claimdag",
        &format!(
            "#!/bin/sh\nstate='{state}'\ncmd=\"$1\"\nid=\"$2\"\ncase \"$cmd\" in\n  get)\n    [ -f \"$state\" ] || {{ echo 'not found' >&2; exit 1; }}\n    h=$(cat \"$state\")\n    echo \"$id done task gen=2 assignee=$h\" ;;\n  release)\n    echo 'release: status done' >&2; exit 1 ;;\n  *) echo \"unexpected $cmd\" >&2; exit 1 ;;\nesac\n",
            state = state.display(),
        ),
    );
    script(
        root.path(),
        "vissue",
        "#!/bin/sh\ncase \"$1\" in\n  *) exit 0 ;;\nesac\n",
    );
    let hold = run.join("ljos").join(format!("hold-{actor}"));
    std::fs::create_dir_all(hold.parent().unwrap()).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        &hold,
        "disk-saver@qi054obior\ndisk-saver\n999999999\ngone\n2026-12-08T00:00:00Z\nSoftware-ai7h\n-\n",
    )
    .unwrap();
    let path = format!("{}:/usr/bin:/bin", root.path().display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut child = Command::new(env!("CARGO_BIN_EXE_ljos-mcp"))
        .current_dir(root.path())
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .env("XDG_RUNTIME_DIR", &run)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("VISSUE_ROOT", &tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_SEAT", "disk-saver")
        .env("LJOS_TRACKER_GIT", "commit")
        .env("LJOS_TRACKER_BATCH_SECS", "0")
        .env("LJOS_HOOKD", "off")
        .env("PACKSET_URL", "off")
        .env("PACKSET_AUTH", "off")
        .env("DEEDAR_HOST_SIGNING_KEY", &key)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    thread::spawn(move || {
        thread::sleep(Duration::from_secs(30));
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let _ = Command::new("kill").arg(pid.to_string()).status();
    });
    let mut stdin = child.stdin.take().unwrap();
    for line in [
        serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "protocolVersion":"2025-06-18","capabilities":{},
            "clientInfo":{"name":"probe","version":"0"}}}),
        serde_json::json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        serde_json::json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{
            "name":"ljos_release","arguments":{
                "seat":"disk-saver","assignee":"disk-saver","node":"Software-ai7h"}}}),
    ] {
        writeln!(stdin, "{line}").unwrap();
    }
    stdin.flush().unwrap();
    drop(stdin);
    let stderr_pipe = child.stderr.take().unwrap();
    let stderr_task = thread::spawn(move || {
        let mut buf = Vec::new();
        let mut pipe = stderr_pipe;
        let _ = pipe.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    });
    let mut answer = None;
    for line in BufReader::new(child.stdout.take().unwrap()).lines() {
        let Ok(line) = line else { break };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        if value["id"] == 2 {
            answer = Some(value);
            break;
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    let stderr = stderr_task.join().unwrap_or_default();
    let answer = answer.unwrap_or_else(|| panic!("no answer from `ljos_release`:\n{stderr}"));
    let text = answer["result"]["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|block| block["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let success = answer.get("error").is_none() && answer["result"]["isError"] != true;
    assert!(success, "m8c refused:\n{text}\n{answer}\n{stderr}");
    assert!(
        text.contains(concat!(
            "released Software-ai7h under disk-saver@qi054obior, ",
            "another conversation of seat disk-saver (gone, held since ",
        )),
        "m8c named: {text}"
    );
    assert!(!hold.exists(), "m8c hold: {text}");
    let after = std::fs::read(&issues).unwrap();
    let board = String::from_utf8_lossy(&after);
    assert_eq!(after, seeded, "m8c tracker:\n{text}\n{board}");
    assert!(
        !board.contains("Released by"),
        "m8c logbook:\n{text}\n{board}"
    );
    assert_eq!(
        git(&tracker, &["rev-parse", "HEAD"]),
        seed,
        "m8c head:\n{text}"
    );
}
