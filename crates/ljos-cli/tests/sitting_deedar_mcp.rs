//! MCP_SITTING_DEEDAR. `ljos_sitting` with a `deedar` that sleeps on
//! `host` and `evidence` returns the sitting, claimed, with the stall lines.

ljos_test_boot::harness!();

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

fn script(dir: &Path, name: &str, body: &str) {
    ljos_cli::install_executable(&dir.join(name), body).unwrap();
}

/// The sitting body inside the tool envelope.
/// The content block is one JSON object, so a raw line walk sees one line.
fn sitting_body(raw: &str) -> String {
    for line in raw.lines() {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if let Some(body) = value.get("text").and_then(serde_json::Value::as_str) {
            return body.to_string();
        }
    }
    raw.to_string()
}

fn fast_pack() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut sock) = stream else { break };
            thread::spawn(move || {
                let _ = sock.set_read_timeout(Some(Duration::from_secs(2)));
                let mut buf = Vec::new();
                let mut tmp = [0u8; 2048];
                loop {
                    match sock.read(&mut tmp) {
                        Ok(0) | Err(_) => return,
                        Ok(n) => {
                            buf.extend_from_slice(&tmp[..n]);
                            if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                                break;
                            }
                        }
                    }
                }
                let request = String::from_utf8_lossy(&buf);
                let line = request.lines().next().unwrap_or("");
                let body = if line.contains("/v1/search") {
                    r#"{"hits":[]}"#
                } else if line.contains("/v1/atoms") {
                    r#"{"atoms":[]}"#
                } else {
                    r#"{"embedder":{"available":true,"answering":true}}"#
                };
                let response = format!(
                    "HTTP/1.1 200 OK\r\n\
                     Content-Type: application/json\r\n\
                     Content-Length: {}\r\n\
                     Connection: close\r\n\r\n\
                     {body}",
                    body.len()
                );
                let _ = sock.write_all(response.as_bytes());
            });
        }
    });
    port
}

#[test]
fn mcp_sitting_deedar() {
    let root = tempfile::tempdir().unwrap();
    let log = root.path().join("calls.log");
    let home = root.path().join("home");
    std::fs::create_dir_all(home.join(".cursor")).unwrap();
    std::fs::create_dir_all(root.path().join("run")).unwrap();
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
    let tracker = root.path().join("tracker");
    std::fs::create_dir_all(tracker.join("Software")).unwrap();
    script(
        root.path(),
        "vissue",
        &format!(
            "#!/bin/sh\n\
             printf '%s\\n' \"vissue $*\" >> '{}'\n\
             case \"$1\" in\n\
               show) printf '%s\\n' \
                 '{{\"id\":\"probe-sit\",\"title\":\"probe\",\"state\":\"TODO\"}}' ;;\n\
               recall) printf '%s\\n' 'recall line' ;;\n\
               identity) printf '%s\\n' 'vissue test' 'root={}' 'prefix=Software' ;;\n\
             esac\n\
             exit 0\n",
            log.display(),
            tracker.display()
        ),
    );
    script(
        root.path(),
        "claimdag",
        &format!(
            "#!/bin/sh\n\
             printf '%s\\n' \"claimdag $*\" >> '{}'\n\
             case \"$1\" in\n\
               get) echo 'not found' >&2; exit 1 ;;\n\
             esac\n\
             echo '[]'\n\
             exit 0\n",
            log.display()
        ),
    );
    script(
        root.path(),
        "deedar",
        &format!(
            "#!/bin/sh\n\
             printf '%s\\n' \"deedar $*\" >> '{}'\n\
             case \"$1\" in\n\
               host|evidence) sleep 10 ;;\n\
             esac\n\
             echo head\n\
             exit 0\n",
            log.display()
        ),
    );
    let layout = vissue_core::Layout::new(&tracker, "Software");
    vissue_core::ops::create(&layout, "probe", "probe work", Default::default()).unwrap();
    let issues = layout.project_issues_path("probe");
    let body = std::fs::read_to_string(&issues).unwrap();
    let body = body.replacen(":END:", ":DEEDS:      deed-a deed-b deed-c\n:END:", 1);
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&issues, &body).unwrap();
    assert!(
        body.contains(":DEEDS:"),
        "issue file has no deeds drawer:\n{body}"
    );
    let doc = vissue_core::IssueDoc::parse_file("probe", &issues).unwrap();
    let issue = doc.headings[0].id.clone();
    let port = fast_pack();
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
        .env("XDG_RUNTIME_DIR", root.path().join("run"))
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("VISSUE_ROOT", &tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_SEAT", "ada")
        .env("LJOS_TRACKER_GIT", "off")
        .env("LJOS_HOOKD", "off")
        .env("PACKSET_AUTH", "off")
        .env("PACKSET_URL", format!("http://127.0.0.1:{port}"))
        .env("PACKSET_WORKSPACE", "seat")
        .env("DEEDAR_HOST_SIGNING_KEY", &key)
        .env("LJOS_MCP_TIMEOUT_MS", "30000")
        .env("LJOS_HOOK_TIMING", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    thread::spawn(move || {
        thread::sleep(Duration::from_secs(25));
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
            "name":"ljos_sitting","arguments":{"seat":"ada","issue": issue}}}),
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
    let started = Instant::now();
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
    let took = started.elapsed();
    let _ = child.kill();
    let _ = child.wait();
    let stderr = stderr_task.join().unwrap_or_default();
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    let answer =
        answer.unwrap_or_else(|| panic!("no answer from `ljos_sitting`:\n{stderr}\n{calls}"));
    let text = answer["result"]["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|block| block["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let text = sitting_body(&text);
    assert!(
        took < Duration::from_secs(10),
        "`ljos_sitting` held for {took:?}:\n{text}\n{stderr}\n{calls}"
    );
    assert!(
        answer.get("error").is_none() && answer["result"]["isError"] != true,
        "`ljos_sitting` result:\n{answer}\n{stderr}\n{calls}"
    );
    assert!(
        text.contains("STARTED") || text.contains("claimed"),
        "sitting was not claimed:\n{text}"
    );
    assert!(
        text.lines()
            .any(|line| line.contains("signing key") && line.contains("did not answer in 2s")),
        "host stall missing from the host key line:\n{text}\n{calls}"
    );
    assert!(
        text.lines()
            .any(|line| line.contains("deeds were left out")),
        "evidence stall missing:\n{text}\n{calls}"
    );
    assert!(
        stderr.contains("hook-timing exec deedar host"),
        "host timing missing:\n{stderr}"
    );
    assert!(
        stderr.contains("hook-timing exec deedar evidence"),
        "evidence timing missing:\n{stderr}"
    );
}
