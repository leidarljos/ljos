//! A pack that stalls on search does not swallow the claim.
//! The claim is printed before that read, and the sitting exits inside
//! the search budget.

ljos_test_boot::harness!();

const BUSY_LINE: &str =
    "Memory is busy, so these results are ranked by words. If this persists, run `ljos doctor`.";
const DOWN_LINE: &str =
    "Memory is not running, so these results are ranked by words. If this persists, run `ljos doctor`.";

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn script(dir: &Path, name: &str, body: &str) {
    let path = dir.join(name);
    ljos_cli::install_executable(&path, body).unwrap();
}

/// Answers health, status and atom reads. `/v1/search` and `/v1/activate`
/// accept the request and then say nothing.
fn stall_search() -> (u16, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let searches = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&searches);
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut sock) = stream else { break };
            let count = Arc::clone(&count);
            thread::spawn(move || {
                let _ = sock.set_read_timeout(Some(Duration::from_secs(2)));
                let mut buf = Vec::new();
                let mut tmp = [0u8; 2048];
                loop {
                    match sock.read(&mut tmp) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            buf.extend_from_slice(&tmp[..n]);
                            if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                                break;
                            }
                        }
                    }
                }
                let req = String::from_utf8_lossy(&buf);
                let line = req.lines().next().unwrap_or("");
                if line.contains("/v1/search") || line.contains("/v1/activate") {
                    count.fetch_add(1, Ordering::SeqCst);
                    thread::sleep(Duration::from_secs(30));
                    return;
                }
                let body = if line.contains("/v1/atoms") {
                    r#"{"atoms":[]}"#
                } else if line.contains("/v1/status") || line.contains("/health") {
                    r#"{"embedder":{"available":false,"answering":false}}"#
                } else {
                    "{}"
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = sock.write_all(resp.as_bytes());
            });
        }
    });
    (port, searches)
}

#[test]
fn a_stalled_search_still_claims_and_exits_inside_the_budget() {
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
    let tracker = root.path().join("tracker");
    std::fs::create_dir_all(tracker.join("Software")).unwrap();
    script(
        root.path(),
        "vissue",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"vissue $*\" >> '{}'\ncase \"$1\" in\n  show) printf '%s\\n' '{{\"id\":\"probe-sit\",\"title\":\"probe\",\"state\":\"TODO\"}}' ;;\n  recall) echo noted ;;\n  identity) printf '%s\\n' 'vissue test' 'root={}' 'prefix=Software' ;;\nesac\nexit 0\n",
            log.display(),
            tracker.display()
        ),
    );
    script(
        root.path(),
        "claimdag",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"claimdag $*\" >> '{}'\ncase \"$1\" in\n  get) echo 'not found' >&2; exit 1 ;;\nesac\necho '[]'\nexit 0\n",
            log.display()
        ),
    );
    script(
        root.path(),
        "deedar",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"deedar $*\" >> '{}'\necho head\nexit 0\n",
            log.display()
        ),
    );
    let layout = vissue_core::Layout::new(&tracker, "Software");
    vissue_core::ops::create(&layout, "probe", "probe work", Default::default()).unwrap();
    let doc =
        vissue_core::IssueDoc::parse_file("probe", &layout.project_issues_path("probe")).unwrap();
    let issue = doc.headings[0].id.clone();
    let (port, searches) = stall_search();
    let path = format!("{}:/usr/bin:/bin", root.path().display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut child = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["sitting", &issue, "--verbose"])
        .current_dir(root.path())
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_RUNTIME_DIR", root.path().join("run"))
        .env("VISSUE_ROOT", &tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_SEAT", "ada")
        .env("LJOS_TRACKER_GIT", "off")
        .env("LJOS_HOOKD", "off")
        .env("PACKSET_AUTH", "off")
        .env("PACKSET_URL", format!("http://127.0.0.1:{port}"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let seen = Arc::new(Mutex::new(String::new()));
    let reading = Arc::clone(&seen);
    let reader = thread::spawn(move || {
        let mut stdout = stdout;
        let mut buf = [0u8; 1024];
        loop {
            match stdout.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => reading
                    .lock()
                    .unwrap()
                    .push_str(&String::from_utf8_lossy(&buf[..n])),
            }
        }
    });
    let started = Instant::now();
    let mut claimed_at = None;
    let status = loop {
        if claimed_at.is_none() && seen.lock().unwrap().contains("== claim") {
            claimed_at = Some(started.elapsed());
        }
        if let Some(status) = child.try_wait().unwrap() {
            // The child is done. A missing claim is the assertion below.
            break status;
        }
        if started.elapsed() > Duration::from_secs(10) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = reader.join();
            panic!(
                "sitting still running after {:?}; stdout:\n{}",
                started.elapsed(),
                seen.lock().unwrap()
            );
        }
        thread::sleep(Duration::from_millis(20));
    };
    let exited = started.elapsed();
    let _ = reader.join();
    if claimed_at.is_none() && seen.lock().unwrap().contains("== claim") {
        // The reader can deliver the line after the child has gone. The
        // claim was printed before that exit.
        claimed_at = Some(exited);
    }
    let stdout = seen.lock().unwrap().clone();
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        claimed_at.is_some_and(|took| took <= Duration::from_secs(5)),
        "claim was not printed within 5s ({claimed_at:?}):\n{stdout}\ncalls:\n{calls}"
    );
    assert!(
        exited <= Duration::from_secs(10),
        "sitting took {exited:?}\n{stdout}"
    );
    assert!(
        status.success(),
        "sitting refused:\n{stdout}\ncalls:\n{calls}"
    );
    assert!(
        calls.contains("claimdag claim"),
        "the issue was not claimed:\n{calls}"
    );
    assert_eq!(
        searches.load(Ordering::SeqCst),
        1,
        "a sitting asks the search once and does not ask it again:\n{stdout}"
    );
    let mut stderr = String::new();
    if let Some(mut pipe) = child.stderr.take() {
        let _ = pipe.read_to_string(&mut stderr);
    }
    let said: Vec<&str> = stderr
        .lines()
        .filter(|line| line.contains("ranked by words"))
        .collect();
    assert_eq!(
        said,
        [BUSY_LINE],
        "a search that never answers is one line on stderr and the sitting goes on:\n{stderr}"
    );
    assert!(
        !stdout.contains("ranked by words") && !stdout.contains("word matches"),
        "the sitting repeats the line on stdout:\n{stdout}"
    );
}

/// Answers one small search and records every request line.
fn search_pack(lines: Arc<Mutex<Vec<String>>>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut sock) = stream else { break };
            let lines = Arc::clone(&lines);
            thread::spawn(move || {
                let _ = sock.set_read_timeout(Some(Duration::from_secs(2)));
                let mut buf = Vec::new();
                let mut tmp = [0u8; 4096];
                loop {
                    match sock.read(&mut tmp) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            buf.extend_from_slice(&tmp[..n]);
                            if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                                break;
                            }
                        }
                    }
                }
                let req = String::from_utf8_lossy(&buf);
                let line = req.lines().next().unwrap_or("").to_string();
                lines.lock().unwrap().push(line.clone());
                let body = if line.contains("/v1/search") {
                    r#"{"hits":[{"id":"hle-old","kind":"lesson","text":"HLE timing notes from another ticket.","score":0.97,"cosine":0.31,"entities":["seat:hlebot","issue:hle-old"]},{"id":"probe-old","kind":"lesson","text":"The probe project keeps its rollout checklist.","score":0.89,"cosine":0.72,"entities":["seat:bob","issue:probe-old"]},{"id":"oak","kind":"lesson","text":"Oak Tree on Nov 23 is the morning plan.","score":0.84,"cosine":0.82,"ts":"2026-11-01T08:00:00Z","entities":["seat:ada"]},{"id":"maple","kind":"lesson","text":"Oak Tree timing follows the maple calendar.","score":0.96,"cosine":0.93,"entities":["seat:carol","issue:garden-maple"]}]}"#
                } else if line.contains("/v1/atoms") {
                    r#"{"atoms":[{"id":"should-not-list","kind":"lesson","text":"the whole pack was listed"}]}"#
                } else {
                    r#"{"embedder":{"available":true,"answering":true}}"#
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = sock.write_all(resp.as_bytes());
            });
        }
    });
    port
}

#[test]
fn a_sitting_reads_related_memories_with_one_bounded_search() {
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
    let tracker = root.path().join("tracker");
    std::fs::create_dir_all(tracker.join("Software")).unwrap();
    script(
        root.path(),
        "vissue",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"vissue $*\" >> '{}'\ncase \"$1\" in\n  show) printf '%s\\n' '{{\"id\":\"probe-sit\",\"title\":\"Oak Tree timing\",\"body\":\"Nov 23 morning\",\"state\":\"TODO\"}}' ;;\n  recall) echo noted ;;\n  identity) printf '%s\\n' 'vissue test' 'root={}' 'prefix=Software' ;;\nesac\nexit 0\n",
            log.display(),
            tracker.display()
        ),
    );
    script(
        root.path(),
        "claimdag",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"claimdag $*\" >> '{}'\ncase \"$1\" in\n  get) echo 'not found' >&2; exit 1 ;;\nesac\necho '[]'\nexit 0\n",
            log.display()
        ),
    );
    script(
        root.path(),
        "deedar",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"deedar $*\" >> '{}'\necho head\nexit 0\n",
            log.display()
        ),
    );
    let layout = vissue_core::Layout::new(&tracker, "Software");
    vissue_core::ops::create(&layout, "probe", "Oak Tree timing", Default::default()).unwrap();
    let doc =
        vissue_core::IssueDoc::parse_file("probe", &layout.project_issues_path("probe")).unwrap();
    let issue = doc.headings[0].id.clone();
    let lines = Arc::new(Mutex::new(Vec::new()));
    let port = search_pack(Arc::clone(&lines));
    let path = format!("{}:/usr/bin:/bin", root.path().display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["sitting", &issue, "--verbose"])
        .current_dir(root.path())
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_RUNTIME_DIR", root.path().join("run"))
        .env("VISSUE_ROOT", &tracker)
        .env("LJOS_SEAT", "ada")
        .env("LJOS_TRACKER_GIT", "off")
        .env("LJOS_HOOKD", "off")
        .env("PACKSET_AUTH", "off")
        .env("PACKSET_URL", format!("http://127.0.0.1:{port}"))
        .env("PACKSET_WORKSPACE", "seat")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let said = format!("{stdout}{stderr}");
    assert!(out.status.success(), "{said}");
    let asked = lines.lock().unwrap().clone();
    let searches: Vec<_> = asked
        .iter()
        .filter(|line| line.contains("/v1/search"))
        .collect();
    assert_eq!(
        searches.len(),
        1,
        "one search, not a pack listing: {asked:?}\n{said}"
    );
    assert!(
        searches[0].contains("limit=20"),
        "the search limit stays small: {}\n{said}",
        searches[0]
    );
    assert!(
        searches[0].contains("Oak")
            || searches[0].contains("oak")
            || searches[0].contains("Oak%20")
            || searches[0].contains("timing"),
        "the query is the ticket, not the pack: {}\n{said}",
        searches[0]
    );
    assert!(
        searches[0].contains("probe"),
        "the query does not name the ticket's project: {}\n{said}",
        searches[0]
    );
    assert!(
        asked.iter().all(|line| !line.contains("/v1/atoms")),
        "the sitting did not list the pack: {asked:?}\n{said}"
    );
    assert!(
        stdout.contains("Oak Tree on Nov 23 is the morning plan."),
        "{said}"
    );
    assert!(
        !stdout.contains("probe project keeps its rollout checklist"),
        "a lesson tagged to another issue in this project stayed:\n{said}"
    );
    assert!(
        stdout.contains("Oak Tree timing follows the maple calendar"),
        "a strong cross-seat match is missing:\n{said}"
    );
    assert!(
        stdout.contains("from carol") && !stdout.contains("from bob"),
        "cross-seat lessons are not labelled:\n{said}"
    );
    assert!(
        !stdout.contains("HLE timing notes"),
        "a weak lesson from another ticket crowded the sitting:\n{said}"
    );
    let island = stdout.split("== island").nth(1).unwrap_or(&stdout);
    let own = island.find("Oak Tree on Nov 23").unwrap();
    let strong = island.find("Oak Tree timing follows").unwrap();
    assert!(own < strong, "{said}");
    assert!(!said.contains("memory degraded"), "{said}");
    assert!(!stdout.contains("the whole pack was listed"), "{said}");
}

/// Every request is 503 with a long Retry-After. The sitting must not
/// sleep that out, and it must not open a second unbounded read.
fn pressure_pack() -> u16 {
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
                let body = r#"{"error":"packsetd is busy: memory pressure; try again"}"#;
                let resp = format!(
                    "HTTP/1.1 503 Service Unavailable\r\nRetry-After: 60\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = sock.write_all(resp.as_bytes());
            });
        }
    });
    port
}

/// A pack that answers every read with nothing. `search` false is a
/// writer with no `/v1/search`, which the sitting asks for a listing.
fn empty_pack(search: bool) -> u16 {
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
                let (status, body) = if line.contains("/v1/search") {
                    if search {
                        ("200 OK", r#"{"hits":[]}"#)
                    } else {
                        ("404 Not Found", r#"{"error":"not found"}"#)
                    }
                } else if line.contains("/v1/atoms") {
                    ("200 OK", r#"{"atoms":[]}"#)
                } else {
                    (
                        "200 OK",
                        r#"{"embedder":{"available":true,"answering":true}}"#,
                    )
                };
                let response = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = sock.write_all(response.as_bytes());
            });
        }
    });
    port
}

fn sitting_fixture(root: &Path) -> (String, std::path::PathBuf, std::path::PathBuf) {
    let log = root.join("calls.log");
    let home = root.join("home");
    std::fs::create_dir_all(home.join(".cursor")).unwrap();
    std::fs::create_dir_all(root.join("run")).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        home.join(".cursor/mcp.json"),
        r#"{"mcpServers":{"ljos":{"command":"/no/such/ljos-mcp"}}}"#,
    )
    .unwrap();
    let tracker = root.join("tracker");
    std::fs::create_dir_all(tracker.join("Software")).unwrap();
    script(
        root,
        "vissue",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"vissue $*\" >> '{}'\ncase \"$1\" in\n  show) printf '%s\\n' '{{\"id\":\"probe-sit\",\"title\":\"probe\",\"state\":\"TODO\"}}' ;;\n  recall) echo noted ;;\n  identity) printf '%s\\n' 'vissue test' 'root={}' 'prefix=Software' ;;\nesac\nexit 0\n",
            log.display(),
            tracker.display()
        ),
    );
    script(
        root,
        "claimdag",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"claimdag $*\" >> '{}'\ncase \"$1\" in\n  get) echo 'not found' >&2; exit 1 ;;\nesac\necho '[]'\nexit 0\n",
            log.display()
        ),
    );
    script(
        root,
        "deedar",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"deedar $*\" >> '{}'\necho head\nexit 0\n",
            log.display()
        ),
    );
    let layout = vissue_core::Layout::new(&tracker, "Software");
    vissue_core::ops::create(&layout, "probe", "probe work", Default::default()).unwrap();
    let doc =
        vissue_core::IssueDoc::parse_file("probe", &layout.project_issues_path("probe")).unwrap();
    (doc.headings[0].id.clone(), home, tracker)
}

fn run_sitting(root: &Path, url: &str) -> (bool, String, Duration) {
    let (issue, home, tracker) = sitting_fixture(root);
    let path = format!("{}:/usr/bin:/bin", root.display());
    let started = Instant::now();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["sitting", &issue, "--verbose"])
        .current_dir(root)
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_RUNTIME_DIR", root.join("run"))
        .env("VISSUE_ROOT", &tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_SEAT", "ada")
        .env("LJOS_TRACKER_GIT", "off")
        .env("LJOS_HOOKD", "off")
        .env("PACKSET_AUTH", "off")
        .env("PACKSET_URL", url)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let took = started.elapsed();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    (out.status.success(), format!("{stdout}{stderr}"), took)
}

#[test]
fn a_sitting_skips_memory_when_packsetd_answers_503() {
    let root = tempfile::tempdir().unwrap();
    let port = pressure_pack();
    let (ok, said, took) = run_sitting(root.path(), &format!("http://127.0.0.1:{port}"));
    assert!(
        took < Duration::from_secs(8),
        "a 503 with Retry-After 60 held the sitting for {took:?}:\n{said}"
    );
    assert!(ok, "{said}");
    assert_eq!(said.matches(BUSY_LINE).count(), 1, "{said}");
    assert_eq!(said.matches("ranked by words").count(), 1, "{said}");
    assert!(
        said.contains("== claim") || said.contains("claimed"),
        "{said}"
    );
}

#[test]
fn a_sitting_skips_memory_when_packsetd_never_answers() {
    let root = tempfile::tempdir().unwrap();
    let held = ljos_test_boot::ClosedPort::bind().unwrap();
    let url = held.url();
    let (ok, said, took) = run_sitting(root.path(), &url);
    assert!(
        took < Duration::from_secs(8),
        "a closed pack port held the sitting for {took:?}:\n{said}"
    );
    assert!(ok, "{said}");
    assert_eq!(said.matches(DOWN_LINE).count(), 1, "{said}");
    assert_eq!(said.matches("ranked by words").count(), 1, "{said}");
}

/// The lines under the `== island` heading, up to the next heading.
fn island_lines(said: &str) -> Vec<&str> {
    said.lines()
        .skip_while(|line| !line.starts_with("== island"))
        .skip(1)
        .take_while(|line| !line.starts_with("== "))
        .collect()
}

#[test]
fn an_empty_pack_read_prints_only_the_no_matching_memories_line() {
    assert_eq!(
        ljos_cli::NO_MATCHING_MEMORIES_LINE,
        "No matching memories for this task.\n"
    );
    for search in [true, false] {
        let root = tempfile::tempdir().unwrap();
        script(
            root.path(),
            "packset-embed",
            "#!/bin/sh\necho 'packset-embed 0.18.2'\n",
        );
        let port = empty_pack(search);
        let (ok, said, _) = run_sitting(root.path(), &format!("http://127.0.0.1:{port}"));
        assert!(ok, "search {search}: {said}");
        assert_eq!(
            island_lines(&said),
            ["No matching memories for this task."],
            "search {search}: {said}"
        );
        assert_eq!(
            said.matches("No matching memories for this task.").count(),
            1,
            "search {search}: {said}"
        );
        assert!(!said.contains("ranked by words"), "search {search}: {said}");
    }
}

/// `doctor_seat` takes about 1.5s and the pack stub answers at once.
/// `vissue recall` waits 1.1s, past `SITTING_PACK_READ`.
/// The sitting prints `kept recall line`.
#[test]
fn a_slow_doctor_on_a_fast_pack_prints_recall_without_a_busy_line() {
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
            "#!/bin/sh\nprintf '%s\\n' \"vissue $*\" >> '{}'\ncase \"$1\" in\n  show) printf '%s\\n' '{{\"id\":\"probe-sit\",\"title\":\"probe\",\"state\":\"TODO\"}}' ;;\n  recall) sleep 1.1; printf '%s\\n' 'kept recall line' ;;\n  identity) printf '%s\\n' 'vissue test' 'root={}' 'prefix=Software' ;;\nesac\nexit 0\n",
            log.display(),
            tracker.display()
        ),
    );
    script(
        root.path(),
        "claimdag",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"claimdag $*\" >> '{}'\ncase \"$1\" in\n  get) echo 'not found' >&2; exit 1 ;;\nesac\necho '[]'\nexit 0\n",
            log.display()
        ),
    );
    script(
        root.path(),
        "deedar",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"deedar $*\" >> '{}'\nif [ \"$1\" = host ] && [ -z \"$2\" ]; then\n  sleep 1.5\nfi\necho head\nexit 0\n",
            log.display()
        ),
    );
    let layout = vissue_core::Layout::new(&tracker, "Software");
    vissue_core::ops::create(&layout, "probe", "probe work", Default::default()).unwrap();
    let doc =
        vissue_core::IssueDoc::parse_file("probe", &layout.project_issues_path("probe")).unwrap();
    let issue = doc.headings[0].id.clone();
    let port = empty_pack(true);
    let path = format!("{}:/usr/bin:/bin", root.path().display());
    let started = Instant::now();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["sitting", &issue, "--verbose"])
        .current_dir(root.path())
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_RUNTIME_DIR", root.path().join("run"))
        .env("VISSUE_ROOT", &tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_SEAT", "ada")
        .env("LJOS_TRACKER_GIT", "off")
        .env("LJOS_HOOKD", "off")
        .env("PACKSET_AUTH", "off")
        .env("PACKSET_URL", format!("http://127.0.0.1:{port}"))
        .env("PACKSET_WORKSPACE", "seat")
        .env("DEEDAR_HOST_SIGNING_KEY", &key)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let took = started.elapsed();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let said = format!("{stdout}{stderr}");
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(out.status.success(), "{said}\n{calls}");
    assert!(
        calls.contains("deedar host"),
        "call log lacks `deedar host`:\n{calls}"
    );
    assert!(
        took >= Duration::from_millis(2400),
        "`deedar host` and `vissue recall` both waited; elapsed {took:?}:\n{said}\n{calls}"
    );
    assert!(
        took < Duration::from_secs(12),
        "sitting held for {took:?}:\n{said}\n{calls}"
    );
    assert!(!said.contains(BUSY_LINE), "{said}\n{calls}");
    assert!(!said.contains("ranked by words"), "{said}\n{calls}");
    assert!(
        said.contains("kept recall line"),
        "recall text missing:\n{said}\n{calls}"
    );
}

/// The pack stub answers at once.
/// `vissue recall` sleeps past `SITTING_TRACKER_RECALL`.
/// `== recall` prints the tracker stall line.
#[test]
fn a_fast_pack_with_a_recall_past_two_seconds_prints_the_stall_line() {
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
            "#!/bin/sh\nprintf '%s\\n' \"vissue $*\" >> '{}'\ncase \"$1\" in\n  show) printf '%s\\n' '{{\"id\":\"probe-sit\",\"title\":\"probe\",\"state\":\"TODO\"}}' ;;\n  recall) sleep 3; printf '%s\\n' 'late recall line' ;;\n  identity) printf '%s\\n' 'vissue test' 'root={}' 'prefix=Software' ;;\nesac\nexit 0\n",
            log.display(),
            tracker.display()
        ),
    );
    script(
        root.path(),
        "claimdag",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"claimdag $*\" >> '{}'\ncase \"$1\" in\n  get) echo 'not found' >&2; exit 1 ;;\nesac\necho '[]'\nexit 0\n",
            log.display()
        ),
    );
    script(
        root.path(),
        "deedar",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"deedar $*\" >> '{}'\necho head\nexit 0\n",
            log.display()
        ),
    );
    let layout = vissue_core::Layout::new(&tracker, "Software");
    vissue_core::ops::create(&layout, "probe", "probe work", Default::default()).unwrap();
    let doc =
        vissue_core::IssueDoc::parse_file("probe", &layout.project_issues_path("probe")).unwrap();
    let issue = doc.headings[0].id.clone();
    let port = empty_pack(true);
    let path = format!("{}:/usr/bin:/bin", root.path().display());
    let started = Instant::now();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["sitting", &issue, "--verbose"])
        .current_dir(root.path())
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", &path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_RUNTIME_DIR", root.path().join("run"))
        .env("VISSUE_ROOT", &tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_SEAT", "ada")
        .env("LJOS_TRACKER_GIT", "off")
        .env("LJOS_HOOKD", "off")
        .env("PACKSET_AUTH", "off")
        .env("PACKSET_URL", format!("http://127.0.0.1:{port}"))
        .env("PACKSET_WORKSPACE", "seat")
        .env("DEEDAR_HOST_SIGNING_KEY", &key)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let took = started.elapsed();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let said = format!("{stdout}{stderr}");
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    let recall = said
        .split("== recall\n")
        .nth(1)
        .unwrap_or("")
        .split("\n== ")
        .next()
        .unwrap_or("");
    assert!(out.status.success(), "{said}\n{calls}");
    assert!(
        took >= Duration::from_secs(2),
        "`vissue recall` waited out `SITTING_TRACKER_RECALL`; elapsed {took:?}:\n{said}\n{calls}"
    );
    assert!(
        took < Duration::from_secs(12),
        "sitting held for {took:?}:\n{said}\n{calls}"
    );
    assert!(
        recall.contains("recall: tracker did not answer in 2s; nothing was written"),
        "recall stall missing:\n{recall}\n{said}\n{calls}"
    );
    assert!(!said.contains(BUSY_LINE), "{said}\n{calls}");
    assert!(!said.contains("ranked by words"), "{said}\n{calls}");
    assert!(
        !recall.contains("late recall line"),
        "stall still printed tracker text:\n{recall}"
    );
}

/// Cold status at once. `/v1/search` accepts the request and answers only after 20 s.
///
/// Drop sets the stop flag, connects once so `accept` returns, and joins
/// that thread. A search sleep ends on the same flag.
struct ColdSearch {
    port: u16,
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Drop for ColdSearch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = std::net::TcpStream::connect(("127.0.0.1", self.port));
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn cold_slow_search() -> ColdSearch {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    let thread = thread::spawn(move || {
        for stream in listener.incoming() {
            if flag.load(Ordering::SeqCst) {
                break;
            }
            let Ok(mut sock) = stream else { break };
            let flag = Arc::clone(&flag);
            thread::spawn(move || {
                let _ = sock.set_read_timeout(Some(Duration::from_secs(2)));
                let mut buf = Vec::new();
                let mut tmp = [0u8; 4096];
                loop {
                    match sock.read(&mut tmp) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            buf.extend_from_slice(&tmp[..n]);
                            if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                                break;
                            }
                        }
                    }
                }
                let req = String::from_utf8_lossy(&buf);
                let line = req.lines().next().unwrap_or("");
                if line.contains("/v1/search") || line.contains("/v1/activate") {
                    let mut left = Duration::from_secs(20);
                    while left > Duration::ZERO {
                        if flag.load(Ordering::SeqCst) {
                            return;
                        }
                        let step = Duration::from_millis(50).min(left);
                        thread::sleep(step);
                        left = left.saturating_sub(step);
                    }
                }
                let body = if line.contains("/v1/search") {
                    r#"{"hits":[]}"#
                } else if line.contains("/v1/atoms") {
                    r#"{"atoms":[]}"#
                } else {
                    r#"{"embedder":{"enabled":true,"binary":"/x/packset-embed","available":true,"answering":null}}"#
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = sock.write_all(resp.as_bytes());
            });
        }
    });
    ColdSearch {
        port,
        stop,
        thread: Some(thread),
    }
}

/// Seconds from the wall deadline back to the first post-listing `--version`.
/// `SITTING_AFTER_LISTING` is 10.4 s, and the assert allows 0.5 s under it.
const RESERVE_LEFT_MIN_SECS: f64 = 10.4 - 0.5;

/// `LJOS_MCP_TIMEOUT_MS=27000`, in seconds. `sitting_outer_wall` arms this.
const CLI_WALL_SECS: f64 = 27.0;

struct PostListingVersion {
    at: f64,
    args: String,
}

/// The verbose line is the next write after `sitting_outer_wall` arms.
fn note_wall_arm(text: &str, slot: &Mutex<Option<f64>>) {
    if !text.contains("checking blockers") {
        return;
    }
    let mut guard = slot.lock().expect("wall-arm slot");
    if guard.is_none() {
        *guard = Some(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("the clock is past the unix epoch")
                .as_secs_f64(),
        );
    }
}

/// Earliest `--version` after the last `vissue note`: `vissue`, `deedar`, `claimdag`.
fn first_post_listing_version(calls: &str) -> Option<PostListingVersion> {
    let mut stamped = Vec::new();
    for line in calls.lines() {
        let Some((stamp, args)) = line.split_once(' ') else {
            continue;
        };
        let Ok(at) = stamp.parse::<f64>() else {
            continue;
        };
        stamped.push((at, args));
    }
    let note_at = stamped
        .iter()
        .rev()
        .find(|(_, args)| args.starts_with("vissue note "))
        .map(|(at, _)| *at)?;
    stamped
        .into_iter()
        .filter(|(at, args)| *at > note_at && args.split_whitespace().nth(1) == Some("--version"))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(at, args)| PostListingVersion {
            at,
            args: args.to_string(),
        })
}

/// What each probe stub in the cold sitting test leaves of its wait for
/// the shell and the `perl` call that logs the time. Both start slower on
/// a loaded runner.
const STUB_START_ROOM: Duration = Duration::from_millis(500);

/// The `sleep` argument for a stub that answers [`STUB_START_ROOM`] inside
/// `wait`, a probe wait read from the binary. The room must be at least
/// 500 ms, and the sleep must be at least 500 ms under `wait`. Either
/// miss fails in this process.
fn stub_sleep(wait: Duration) -> String {
    let room = STUB_START_ROOM;
    let min_room = Duration::from_millis(500);
    assert!(room >= min_room, "STUB_START_ROOM must be at least 500 ms");
    let sleep = wait.saturating_sub(room);
    assert!(
        wait.saturating_sub(sleep) >= min_room,
        "stub sleep must be at least 500 ms under the wait"
    );
    format!("{:.3}", sleep.as_secs_f64())
}

/// The `== recall` line for a `vissue recall` that runs past
/// `ljos_cli::SITTING_TRACKER_RECALL`, in whole seconds as
/// `call_deadline::stall_line` prints the wait. A literal would stop
/// matching the line when the wait moves.
fn recall_stall_line() -> String {
    format!(
        "recall: tracker did not answer in {}s",
        ljos_cli::SITTING_TRACKER_RECALL.as_secs()
    )
}

/// Fractional seconds from `perl` and `Time::HiRes`, on macOS and Ubuntu.
const CALL_STAMP: &str = "$(perl -MTime::HiRes=time -e 'printf \"%.6f\", time')";

/// What a cold sitting left once its child exited.
struct ColdRun {
    said: String,
    calls: String,
    took: Duration,
    armed: Option<f64>,
    version: Option<PostListingVersion>,
}

/// A cold sitting under the CLI wall: `LJOS_MCP_TIMEOUT_MS=27000`, a pack
/// whose `/v1/search` holds 20 s, and probe stubs that answer
/// [`STUB_START_ROOM`] inside their waits. `vissue recall` sleeps `recall`
/// seconds. The child must finish inside the 30 s bound and exit 0. The
/// harness log records the child time and the reserve.
#[allow(
    clippy::disallowed_macros,
    reason = "the harness log records the child time and the reserve"
)]
fn cold_sitting(recall: &str) -> ColdRun {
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
    let tracker = root.path().join("tracker");
    std::fs::create_dir_all(tracker.join("Software")).unwrap();
    // Each probe stub sleeps `STUB_START_ROOM` under the wait the binary
    // gives it, so a change to a wait moves the stub with it.
    let habitat = stub_sleep(ljos_cli::HABITAT_PROBE);
    let ballot = stub_sleep(ljos_cli::BALLOT_PROBE);
    script(
        root.path(),
        "vissue",
        &format!(
            "#!/bin/sh\nprintf '%s %s\\n' \"{stamp}\" \"vissue $*\" >> '{}'\ncase \"$1\" in\n  --version) echo 'vissue 99.0.0' ;;\n  show) printf '%s\\n' '{{\"id\":\"probe-sit\",\"title\":\"probe\",\"state\":\"TODO\"}}' ;;\n  recall) sleep {recall}; echo noted ;;\n  identity) sleep {habitat}; printf '%s\\n' 'vissue test' 'root={}' 'prefix=Software' ;;\n  vote) sleep {ballot}; echo 'usage: vissue vote --used --confidence' ;;\n  claim) echo claimed ;;\n  note) sleep 5; echo noted ;;\nesac\nexit 0\n",
            log.display(),
            tracker.display(),
            stamp = CALL_STAMP
        ),
    );
    script(
        root.path(),
        "claimdag",
        &format!(
            "#!/bin/sh\nprintf '%s %s\\n' \"{stamp}\" \"claimdag $*\" >> '{}'\ncase \"$1\" in\n  --version) echo 'claimdag 99.0.0' ;;\n  get) echo 'not found' >&2; exit 1 ;;\n  list) sleep {habitat}; echo '[]' ;;\n  claim) sleep 30; echo gen=2 ;;\nesac\necho ok\nexit 0\n",
            log.display(),
            stamp = CALL_STAMP
        ),
    );
    script(
        root.path(),
        "deedar",
        &format!(
            "#!/bin/sh\nprintf '%s %s\\n' \"{stamp}\" \"deedar $*\" >> '{}'\ncase \"$1\" in\n  --version) echo 'deedar 99.0.0' ;;\n  log) sleep {habitat}; echo head ;;\n  *) echo head ;;\nesac\nexit 0\n",
            log.display(),
            stamp = CALL_STAMP
        ),
    );
    let layout = vissue_core::Layout::new(&tracker, "Software");
    vissue_core::ops::create(&layout, "probe", "probe work", Default::default()).unwrap();
    let doc =
        vissue_core::IssueDoc::parse_file("probe", &layout.project_issues_path("probe")).unwrap();
    let issue = doc.headings[0].id.clone();
    let search = cold_slow_search();
    let path = format!("{}:/usr/bin:/bin", root.path().display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut child = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["sitting", &issue, "--verbose"])
        .current_dir(root.path())
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_RUNTIME_DIR", root.path().join("run"))
        .env("VISSUE_ROOT", &tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_SEAT", "ada")
        .env("LJOS_TRACKER_GIT", "off")
        .env("LJOS_HOOKD", "off")
        .env("PACKSET_AUTH", "off")
        .env("PACKSET_URL", format!("http://127.0.0.1:{}", search.port))
        .env("PACKSET_WORKSPACE", "seat")
        .env("LJOS_MCP_TIMEOUT_MS", "27000")
        .env("USER", "ada")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let seen = Arc::new(Mutex::new(String::new()));
    let wall_arm = Arc::new(Mutex::new(None::<f64>));
    let read_out = Arc::clone(&seen);
    let wall_out = Arc::clone(&wall_arm);
    let out_thread = thread::spawn(move || {
        let mut stdout = stdout;
        let mut buf = [0u8; 1024];
        loop {
            match stdout.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let mut guard = read_out.lock().unwrap();
                    guard.push_str(&String::from_utf8_lossy(&buf[..n]));
                    note_wall_arm(&guard, &wall_out);
                }
            }
        }
    });
    let read_err = Arc::clone(&seen);
    let err_thread = thread::spawn(move || {
        let mut stderr = stderr;
        let mut buf = [0u8; 1024];
        loop {
            match stderr.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => read_err
                    .lock()
                    .unwrap()
                    .push_str(&String::from_utf8_lossy(&buf[..n])),
            }
        }
    });
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if started.elapsed() > Duration::from_secs(50) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = out_thread.join();
            let _ = err_thread.join();
            let calls = std::fs::read_to_string(&log).unwrap_or_default();
            panic!(
                "sitting still running after {:?}\n{}\ncalls:\n{calls}",
                started.elapsed(),
                seen.lock().unwrap()
            );
        }
        thread::sleep(Duration::from_millis(50));
    };
    let took = started.elapsed();
    let _ = out_thread.join();
    let _ = err_thread.join();
    let said = seen.lock().unwrap().clone();
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    let armed = *wall_arm.lock().unwrap();
    let version = first_post_listing_version(&calls);
    match (armed, version.as_ref()) {
        (Some(armed_at), Some(found)) => {
            let left = armed_at + CLI_WALL_SECS - found.at;
            eprintln!(
                "RESERVE_LEFT_SECS {left:.6} ANCHOR `{}` after `vissue note`",
                found.args
            );
        }
        _ => eprintln!("RESERVE_LEFT_SECS unset"),
    }
    eprintln!("CHILD_TOOK_SECS {:.6}", took.as_secs_f64());
    assert!(
        took < Duration::from_secs(30),
        "cold sitting took {took:?}; `== recall` has to land inside the 30 s bound\n{said}\ncalls:\n{calls}"
    );
    assert!(
        status.success(),
        "sitting refused after {took:?}:\n{said}\ncalls:\n{calls}"
    );
    drop(search);
    ColdRun {
        said,
        calls,
        took,
        armed,
        version,
    }
}

/// The `== recall` section of a sitting's output, up to the next heading.
fn recall_section(said: &str) -> &str {
    said.split("== recall\n")
        .nth(1)
        .unwrap_or("")
        .split("\n== ")
        .next()
        .unwrap_or("")
}

/// COLD_SITTING_BALLOT: `LJOS_MCP_TIMEOUT_MS=27000` arms the CLI wall
/// under the 30 s harness bound. The child finishes inside that bound,
/// `== recall` carries `noted` after `vissue vote --help`, and the time
/// from that wall's deadline back to the first post-listing `--version`
/// is at least `SITTING_AFTER_LISTING` minus 0.5 s. The anchor is the
/// earliest `vissue --version`, `deedar --version` or `claimdag --version`
/// after `vissue note`.
#[test]
fn a_cold_sitting_under_the_cli_timeout_reaches_recall() {
    let ColdRun {
        said,
        calls,
        took,
        armed,
        version,
    } = cold_sitting(&stub_sleep(ljos_cli::SITTING_TRACKER_RECALL));
    let recall = recall_section(&said);
    assert!(
        recall.contains("noted"),
        "`== recall` carries `noted` after {took:?}:\n{recall}\n{said}\ncalls:\n{calls}"
    );
    assert!(
        !said.contains(&recall_stall_line()),
        "recall stall after {took:?}:\n{said}\ncalls:\n{calls}"
    );
    // `sitting_outer_wall` arms `LJOS_MCP_TIMEOUT_MS` and the next write is
    // `checking blockers`. The deadline is that stamp plus 27 s.
    // The first post-listing `--version` is the earliest of `vissue --version`,
    // `deedar --version` and `claimdag --version` after `vissue note`.
    let armed_at = armed.expect("`checking blockers` stamps the wall arm");
    let found = version.expect("calls.log names a `--version` after `vissue note`");
    let left = armed_at + CLI_WALL_SECS - found.at;
    assert!(
        left >= RESERVE_LEFT_MIN_SECS,
        "wall deadline minus `{}` is {left:.3} s; `SITTING_AFTER_LISTING` minus 0.5 s is 9.9 s\n{calls}",
        found.args
    );
}

/// COLD_SITTING_STALL: the cold sitting above with a `vissue recall` that
/// sleeps 2 s past `SITTING_TRACKER_RECALL`. The pack search is stalled, so
/// the busy line prints, and `== recall` still carries the tracker stall
/// line and not `noted`.
#[test]
fn a_cold_sitting_with_a_late_recall_prints_the_stall_line() {
    let late = ljos_cli::SITTING_TRACKER_RECALL + Duration::from_secs(2);
    let ColdRun {
        said, took, calls, ..
    } = cold_sitting(&format!("{:.3}", late.as_secs_f64()));
    let recall = recall_section(&said);
    assert!(
        said.contains(BUSY_LINE),
        "the pack search did not stall after {took:?}:\n{said}\ncalls:\n{calls}"
    );
    assert!(
        recall.contains(&recall_stall_line()),
        "`== recall` lost the stall line after {took:?}:\n{recall}\n{said}\ncalls:\n{calls}"
    );
    assert!(
        !recall.contains("noted"),
        "`== recall` printed tracker text past the wait:\n{recall}"
    );
}
