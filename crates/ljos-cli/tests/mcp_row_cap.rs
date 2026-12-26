//! `LJOS_MCP_ROW_CAP` sets how many characters of a search row the
//! `ljos-mcp` tool keeps. A longer row still ends in `...`, and the reading
//! still names `ljos search`.

ljos_test_boot::harness!();

use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

const QUERY: &str = "kiln";
const CUT_LINE: &str = "A row was cut, so run `ljos search kiln`.";

fn long_lesson() -> String {
    let sentence = "The kiln schedule stays on the review board. ";
    let mut text = String::new();
    while text.chars().count() < 4_500 {
        text.push_str(sentence);
    }
    text
}

fn read_http(stream: &mut std::net::TcpStream) -> String {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    loop {
        let n = match stream.read(&mut tmp) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        buf.extend_from_slice(&tmp[..n]);
        let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") else {
            continue;
        };
        let header = String::from_utf8_lossy(&buf[..pos]);
        let len = header
            .lines()
            .find_map(|line| {
                let (key, value) = line.split_once(':')?;
                key.eq_ignore_ascii_case("content-length")
                    .then(|| value.trim().parse::<usize>().ok())
                    .flatten()
            })
            .unwrap_or(0);
        if buf.len() >= pos + 4 + len {
            break;
        }
    }
    String::from_utf8_lossy(&buf).into_owned()
}

struct Pack {
    texts: Mutex<Vec<String>>,
}

fn serve(pack: Arc<Pack>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let pack = Arc::clone(&pack);
            thread::spawn(move || {
                let req = read_http(&mut stream);
                let path = req.lines().next().unwrap_or("");
                let body = req.split_once("\r\n\r\n").map(|(_, b)| b).unwrap_or("");
                let payload = if path.starts_with("POST /v1/atoms") {
                    let mut atom: serde_json::Value =
                        serde_json::from_str(body).unwrap_or(serde_json::json!({}));
                    if let Some(text) = atom.get("text").and_then(|v| v.as_str()) {
                        pack.texts.lock().unwrap().push(text.to_string());
                    }
                    if atom.get("id").and_then(|v| v.as_str()).is_none() {
                        atom["id"] = serde_json::json!("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
                    }
                    atom.to_string()
                } else if path.starts_with("GET /v1/search") {
                    let texts = pack.texts.lock().unwrap().clone();
                    // One lesson may be shorter than the row the test asks
                    // for. Several stored claims become one search row.
                    let text = texts.join(" ");
                    let hits = if text.is_empty() {
                        Vec::new()
                    } else {
                        vec![serde_json::json!({
                            "id": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                            "text": text,
                            "kind": "lesson",
                            "score": 1.0,
                        })]
                    };
                    serde_json::json!({"hits": hits}).to_string()
                } else {
                    "{}".to_string()
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n{payload}",
                    payload.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            });
        }
    });
    format!("http://{addr}")
}

struct Page {
    reading: String,
    row: String,
    stored: String,
}

fn search_page(cap: Option<&str>) -> Page {
    let home = tempfile::tempdir().unwrap();
    let tracker = home.path().join("tracker");
    std::fs::create_dir_all(&tracker).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "seats = [\"probe\"]\n").unwrap();
    let pack = Arc::new(Pack {
        texts: Mutex::new(Vec::new()),
    });
    let url = serve(Arc::clone(&pack));
    let lesson = long_lesson();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ljos-mcp"));
    cmd.env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home.path())
        .env("XDG_CONFIG_HOME", home.path().join(".config"))
        .env("XDG_STATE_HOME", home.path().join("state"))
        .env("XDG_RUNTIME_DIR", home.path())
        .env("VISSUE_ROOT", &tracker)
        .env("LJOS_SEAT", "probe")
        .env("PACKSET_URL", &url)
        .env("PACKSET_WORKSPACE", "probe")
        .env("PACKSET_TOKEN", "probe-token")
        .env("PACKSET_AUTH", "off")
        .env("LJOS_SEARCH_WAIT", "0")
        .env("LJOS_SEARCH_WARMUP_WAIT", "0")
        .env("LJOS_SEARCH_BUSY_WAIT", "0")
        .current_dir(home.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(value) = cap {
        cmd.env("LJOS_MCP_ROW_CAP", value);
    }
    let mut child = cmd.spawn().unwrap();
    let pid = child.id();
    let (done, watchdog) = std::sync::mpsc::channel();
    thread::spawn(move || {
        if watchdog.recv_timeout(Duration::from_secs(60)).is_err() {
            #[expect(
                clippy::disallowed_methods,
                reason = "starts a program outside git hook code"
            )]
            let _ = Command::new("kill").arg(pid.to_string()).status();
        }
    });
    let remember = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": {
            "name": "ljos_remember",
            "arguments": {"text": lesson, "transient": false, "seat": "probe"}
        }
    });
    let search = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/call",
        "params": {
            "name": "ljos_search",
            "arguments": {"query": QUERY, "min_score": 0}
        }
    });
    {
        let stdin = child.stdin.as_mut().unwrap();
        for line in [
            serde_json::json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
                "protocolVersion":"2025-06-18","capabilities":{},
                "clientInfo":{"name":"probe","version":"0"}}}),
            serde_json::json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            remember,
            search,
        ] {
            writeln!(stdin, "{line}").unwrap();
        }
    }
    drop(child.stdin.take());
    let out = child.wait_with_output().unwrap();
    let _ = done.send(());
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let messages: Vec<serde_json::Value> = stdout
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();
    let remembered = messages.iter().find(|v| v["id"] == 2);
    let answer = messages.iter().find(|v| v["id"] == 3);
    let stored = pack.texts.lock().unwrap().join(" ");
    let answer = answer.unwrap_or_else(|| {
        panic!("no search answer\nremembered: {remembered:?}\nstored: {stored}\n{stdout}\n{stderr}")
    });
    assert_ne!(
        answer["result"]["isError"], true,
        "search failed: {answer}\n{stderr}"
    );
    let reading = answer["result"]["structuredContent"]["reading"]
        .as_str()
        .unwrap_or("")
        .to_string();
    let row = answer["result"]["structuredContent"]["rows"][0]["text"]
        .as_str()
        .unwrap_or("")
        .to_string();
    assert!(
        !stored.is_empty(),
        "remember stored nothing: {remembered:?}\n{stderr}"
    );
    Page {
        reading,
        row,
        stored,
    }
}

fn prefix(text: &str, cap: usize) -> String {
    text.chars().take(cap).collect()
}

#[test]
fn an_unset_row_cap_cuts_a_long_search_row_near_four_thousand() {
    let page = search_page(None);
    assert!(
        page.stored.chars().count() > 4_000,
        "stored lesson has {} characters",
        page.stored.chars().count()
    );
    assert_eq!(
        page.row.chars().count(),
        4_003,
        "row has {} characters",
        page.row.chars().count()
    );
    assert!(page.row.ends_with("..."), "row does not end in `...`");
    assert_eq!(prefix(&page.row, 4_000), prefix(&page.stored, 4_000));
    assert!(page.reading.contains(CUT_LINE), "reading: {}", page.reading);
}

#[test]
fn a_row_cap_of_two_hundred_cuts_the_search_row_there() {
    let page = search_page(Some("200"));
    assert_eq!(
        page.row.chars().count(),
        203,
        "row has {} characters",
        page.row.chars().count()
    );
    assert!(page.row.ends_with("..."));
    assert_eq!(prefix(&page.row, 200), prefix(&page.stored, 200));
    assert!(page.reading.contains(CUT_LINE), "reading: {}", page.reading);
}

#[test]
fn a_row_cap_past_the_lesson_leaves_the_search_row_whole() {
    let page = search_page(Some("100000"));
    assert!(
        page.stored.chars().count() > 4_000,
        "stored lesson has {} characters",
        page.stored.chars().count()
    );
    assert_eq!(page.row, page.stored);
    assert!(
        !page.row.contains("..."),
        "a whole row was cut: {} characters",
        page.row.chars().count()
    );
    assert!(
        !page.reading.contains("A row was cut"),
        "reading: {}",
        page.reading
    );
}
