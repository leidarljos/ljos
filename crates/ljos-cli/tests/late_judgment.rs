//! A judge that answers after the prompt hook went on without it, with the
//! real program. The judge is a process of its own. It outlives the hook and
//! carries its answer out, and the next hook event of the session tells the
//! agent.

ljos_test_boot::harness!();

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

/// A phrase of the hook's list names this one, and it asks how the work
/// stands.
const PROGRESS: &str = "Why haven't you finished the review of the parser yet?";
/// A correction that no phrase names.
const UNNAMED: &str = "The tests belong on the build host. Do not run them here.";
/// A choice that no phrase names.
const CHOICE: &str = "Keep the parser in one crate, or split it in two?";

type Held = Arc<Mutex<Vec<Value>>>;

/// A pack that finds the same two lessons for every prompt, keeps what is
/// posted and deletes what it is told to.
fn serve_pack() -> (String, Held) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let held = Held::default();
    let kept = Arc::clone(&held);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let kept = Arc::clone(&kept);
            std::thread::spawn(move || serve_one(&stream, &kept));
        }
    });
    (url, held)
}

fn serve_one(mut stream: &TcpStream, held: &Held) -> Option<()> {
    let mut reader = BufReader::new(stream);
    let mut first = String::new();
    reader.read_line(&mut first).ok()?;
    let mut length = 0;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 || line == "\r\n" {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse().ok()?;
            }
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    let body = serde_json::from_slice(&body).unwrap_or(Value::Null);
    let (status, reply) = answer(&first, body, &mut held.lock().unwrap());
    let reply = reply.to_string();
    write!(
        stream,
        "HTTP/1.1 {status} Stub\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{reply}",
        reply.len()
    )
    .ok()
}

fn answer(first: &str, body: Value, held: &mut Vec<Value>) -> (u16, Value) {
    if first.contains("/v1/search") {
        let hit = |id: &str, text: &str| {
            json!({"id": id, "text": text, "score": 2.0, "kind": "lesson",
                   "ts": "2026-10-20T09:00:00.000Z", "entities": ["horizon:standing"],
                   "ballots": 2, "of": 3, "dense_rank": 1, "cosine": 0.7})
        };
        let hits = [
            hit("a", "The deploy script reads its token from the vault"),
            hit("b", "The mirror syncs every night at two"),
        ];
        return (200, json!({ "hits": hits }));
    }
    if first.starts_with("POST /v1/atoms/delete ") {
        held.retain(|atom| atom["id"] != body["id"]);
        return (200, json!({"deleted": body["id"]}));
    }
    if first.starts_with("POST /v1/atoms ") {
        let mut atom = body;
        atom["id"] = Value::from(format!("{:032x}", held.len() + 1));
        held.push(atom.clone());
        return (200, atom);
    }
    (404, json!({"error": "missing"}))
}

struct Seat {
    home: tempfile::TempDir,
    url: String,
    held: Held,
}

impl Seat {
    /// The judge answers once the test wrote its answer, so it is late
    /// however fast this machine is.
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let (url, held) = serve_pack();
        let config = home.path().join(".config/ljos");
        std::fs::create_dir_all(&config).unwrap();
        let at = home.path().display();
        let judge = format!(
            "cat >/dev/null; while [ ! -e {at}/speak ]; do sleep 0.05; done; cat {at}/answers"
        );
        ljos_cli::write_file(
            config.join("jev.toml"),
            format!(
                "enabled = true\nbackend = \"command\"\ncache_days = 0\nbudget_ms = 60000\n\
                 command = [\"sh\", \"-c\", \"{judge}\"]\n"
            ),
        )
        .unwrap();
        Self { home, url, held }
    }

    /// What `ljos hook` prints for `payload`.
    fn hook(&self, payload: Value) -> String {
        let home = self.home.path();
        let run = home.join("run");
        std::fs::create_dir_all(&run).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut child = Command::new(env!("CARGO_BIN_EXE_ljos"))
            .arg("hook")
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", home)
            .env("USER", "person")
            .env("XDG_RUNTIME_DIR", &run)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_STATE_HOME", home.join("state"))
            .env("PACKSET_URL", &self.url)
            .env("PACKSET_WORKSPACE", "seat")
            .env("PACKSET_TOKEN", "stub-pack-token")
            .env("LJOS_SEAT", "probe-seat")
            .env("LJOS_USER_RULES_SYNC", "off")
            .env("LJOS_HOOKD", "off")
            .env("VISSUE_NO_ROUTE", "1")
            .current_dir(home)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(payload.to_string().as_bytes()).unwrap();
        drop(stdin);
        let out = child.wait_with_output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{said}");
        String::from_utf8(out.stdout).unwrap()
    }

    /// Let the judge answer how likely the prompt is a correction and a
    /// choice, and wait until its answer is carried out.
    fn judge_says(&self, correction: f64, choice: f64) {
        let noul = |p: f64| json!({ "noul": p });
        let answers = json!({"answers": {
            "bears_0": noul(0.0), "bears_1": noul(0.0),
            "correction": noul(correction), "choice": noul(choice),
        }});
        let home = self.home.path();
        ljos_cli::write_file(home.join("answers"), answers.to_string()).unwrap();
        ljos_cli::write_file(home.join("speak"), "").unwrap();
        let end = Instant::now() + Duration::from_secs(60);
        loop {
            let slots = std::fs::read_dir(home.join("run/ljos/late"));
            let said = slots.into_iter().flatten().flatten().any(|slot| {
                std::fs::read_to_string(slot.path()).is_ok_and(|text| text.contains("\"said\""))
            });
            if said {
                return;
            }
            assert!(Instant::now() < end, "the answer was never carried out");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn held(&self) -> Vec<String> {
        let held = self.held.lock().unwrap();
        held.iter()
            .map(|atom| atom["text"].as_str().unwrap().to_string())
            .collect()
    }
}

#[test]
fn a_late_no_takes_the_correction_back_and_the_next_tool_result_tells_it() {
    let seat = Seat::new();
    let heard = seat.hook(json!({
        "hook_event_name": "UserPromptSubmit", "session_id": "session-late-no",
        "cwd": seat.home.path(), "prompt": PROGRESS,
    }));
    assert!(
        heard.contains("This prompt reads as a correction."),
        "{heard}"
    );
    assert_eq!(seat.held(), [PROGRESS]);
    seat.judge_says(0.0, 0.0);
    assert_eq!(seat.held(), [""; 0]);
    let result = json!({
        "hook_event_name": "PostToolUse", "session_id": "session-late-no",
        "cwd": seat.home.path(), "tool_name": "Bash",
        "tool_input": {"command": "echo hi"}, "tool_response": {"stdout": "hi"},
    });
    let told = "The prompt of this turn is no correction after all";
    let heard = seat.hook(result.clone());
    assert!(heard.contains(told), "{heard}");
    let heard = seat.hook(result);
    assert!(!heard.contains(told), "once: {heard}");
}

/// A runner that drops a prompt hook's output is handed that note at the
/// first tool result. The late answer comes behind it.
#[test]
fn a_late_yes_is_stored_and_told_behind_a_held_note() {
    let seat = Seat::new();
    let heard = seat.hook(json!({
        "hookEventName": "user_prompt_submit", "sessionId": "session-late-yes",
        "cwd": seat.home.path(), "prompt": UNNAMED,
    }));
    assert!(!heard.contains("correction"), "{heard}");
    assert_eq!(seat.held(), [""; 0]);
    seat.judge_says(1.0, 0.0);
    assert_eq!(seat.held(), [UNNAMED]);
    assert_eq!(seat.held.lock().unwrap()[0]["source"]["seat"], "probe-seat");
    let heard = seat.hook(json!({
        "hookEventName": "post_tool_use", "sessionId": "session-late-yes",
        "cwd": seat.home.path(), "toolName": "run_terminal_command",
        "toolInput": {"command": "echo hi"}, "toolOutput": "hi",
    }));
    let note = heard.find("ljos").expect("the held note");
    let told = heard
        .find("The prompt of this turn reads as a correction.")
        .unwrap_or_else(|| panic!("{heard}"));
    assert!(note < told, "{heard}");
}

/// A turn without a tool result hears of the answer at its stop, and a turn
/// that a runner sends no stop for hears of it with the next prompt. That one
/// is too short to ask the judge about.
#[test]
fn a_late_choice_is_told_at_the_stop_or_with_the_next_prompt() {
    for (event, told) in [
        ("Stop", "The prompt of this turn puts a choice."),
        (
            "UserPromptSubmit",
            "The prompt before this one puts a choice.",
        ),
    ] {
        let seat = Seat::new();
        let heard = seat.hook(json!({
            "hook_event_name": "UserPromptSubmit", "session_id": "session-late-choice",
            "cwd": seat.home.path(), "prompt": CHOICE,
        }));
        assert!(!heard.contains("puts a choice"), "{heard}");
        seat.judge_says(0.0, 1.0);
        let heard = seat.hook(json!({
            "hook_event_name": event, "session_id": "session-late-choice",
            "cwd": seat.home.path(), "prompt": "Go on.", "stop_hook_active": false,
        }));
        assert!(heard.contains(told), "{event}: {heard}");
    }
}
