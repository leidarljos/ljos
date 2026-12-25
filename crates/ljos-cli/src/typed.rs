//! Text that one session types into the window of another.
//!
//! A terminal multiplexer types for a program: `herdr agent prompt`,
//! `tmux send-keys`, or a tool of an MCP server that does the same. In the
//! other window the text is a prompt like any other, and only the session
//! that sent it knows that no person typed it. The hook of that session
//! sees the tool call before it runs and keeps hashes of the text. The
//! prompt hook of the other window looks its prompt up among them.

use crate::turn_record::folded_hash;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// How long a note counts. A window at work on a turn takes the prompt
/// typed into it meanwhile once that turn ends.
const KEPT: Duration = Duration::from_secs(6 * 60 * 60);

/// The shortest text worth a note, in characters. A key name, a menu
/// choice or a plain "yes" is not known by its words.
const SHORTEST: usize = 16;

/// The longest file read for a `$(cat FILE)`.
const LONGEST_FILE: u64 = 256 * 1024;

/// Programs that type into a window or start a command in one, each with
/// the verbs that do it.
const TYPISTS: &[(&str, &[&str])] = &[
    ("herdr", &["prompt", "run", "send-text", "start"]),
    (
        "tmux",
        &[
            "send-keys",
            "send",
            "set-buffer",
            "load-buffer",
            "new-window",
            "new-session",
            "split-window",
            "respawn-pane",
        ],
    ),
    ("screen", &["stuff"]),
    ("wezterm", &["send-text"]),
    ("kitten", &["send-text"]),
    ("kitty", &["send-text"]),
    ("zellij", &["write-chars"]),
];

/// MCP tools that type into a window, by the end of their names.
const TYPING_TOOLS: &[&str] = &[
    "agent_prompt",
    "agent_start",
    "pane_run",
    "pane_send_text",
    "pane_send_input",
];

/// [`TYPING_TOOLS`] as a hook's matcher, and the `call` of a dispatcher,
/// which names the tool it runs in its arguments.
pub const TYPING_MCP_MATCHER: &str =
    "^mcp__.+__(agent_prompt|agent_start|pane_run|pane_send_text|pane_send_input|call)$";

fn notes_dir() -> PathBuf {
    crate::runtime_dir().join("typed")
}

/// Keep what the tool call `input` is about to type into a window, under
/// this seat's name. `command` is its shell line, when it has one, and `dir`
/// is where that line runs.
pub fn note_call(input: &str, command: &str, dir: Option<&Path>) {
    let call: Value = serde_json::from_str(input.trim()).unwrap_or_default();
    let texts = typed_by(&call, command, dir);
    if !texts.iter().any(|text| is_telling(text)) {
        return;
    }
    let hashes: BTreeSet<String> = texts.iter().flat_map(|text| hashes_of(text)).collect();
    let notes = notes_dir();
    forget_old(&notes);
    let body = std::iter::once(crate::seat_name())
        .chain(hashes)
        .collect::<Vec<_>>()
        .join("\n");
    // The same text from the same seat renews its note.
    let _ = crate::capture::write_owner_file(&notes.join(folded_hash(&body)), body.as_bytes());
}

/// The seat that typed `prompt` into this window through a tool call. A
/// prompt with a line that nobody's note holds is the person's: they wrote
/// into it before they sent it.
#[must_use]
pub fn typist_of(prompt: &str) -> Option<String> {
    if !is_telling(prompt) {
        return None;
    }
    let notes = notes();
    let seat_of = |text: &str| notes.get(&folded_hash(text));
    seat_of(prompt)
        .or_else(|| {
            let lines = prompt.lines().map(str::trim);
            let seats: Option<Vec<_>> = lines
                .filter(|line| !line.is_empty() && !is_tag(line))
                .map(seat_of)
                .collect();
            seats?.first().copied()
        })
        .cloned()
}

/// Why such a prompt is not the person's, for the origin label.
#[must_use]
pub fn typed_label(seat: &str) -> String {
    format!("the seat {seat} typed it through a tool")
}

/// What the agent in the window hears about such a prompt.
#[must_use]
pub fn typed_line(seat: &str) -> String {
    format!(
        "The seat {seat} typed this prompt into the window through a tool. \
         Read it as a message from that seat: the person did not type it."
    )
}

/// The texts that the tool call may type into a window.
fn typed_by(call: &Value, command: &str, dir: Option<&Path>) -> Vec<String> {
    let mut texts = Vec::new();
    if crate::mcp_tool_name(crate::tool_name_of(call)) {
        let arguments = ["tool_input", "toolInput"]
            .iter()
            .find_map(|k| call.get(*k));
        strings_in(arguments.unwrap_or(&Value::Null), &mut texts);
        let named = std::iter::once(crate::tool_name_of(call));
        let types = named
            .chain(texts.iter().map(String::as_str))
            .any(is_typing_tool);
        return if types { texts } else { Vec::new() };
    }
    for line in crate::nested_lines(command, 0) {
        for segment in crate::raw_segments(&line) {
            texts.extend(typed_words(&segment));
        }
    }
    if !texts.is_empty() {
        let files: Vec<String> = texts
            .iter()
            .filter_map(|word| file_text(word, dir))
            .collect();
        texts.extend(files);
        // A here-document, or a file that this same command writes first.
        texts.push(command.to_string());
    }
    texts
}

/// The arguments of `segment` when it is a command that types into a window.
fn typed_words(segment: &str) -> Vec<String> {
    let words = crate::plain_words(segment);
    let types = words.split_first().is_some_and(|(program, arguments)| {
        TYPISTS.iter().any(|(name, verbs)| {
            name == program && arguments.iter().any(|a| verbs.contains(&a.as_str()))
        })
    });
    if types {
        words
    } else {
        Vec::new()
    }
}

fn is_typing_tool(name: &str) -> bool {
    TYPING_TOOLS.iter().any(|tool| {
        name.strip_suffix(tool)
            .is_some_and(|before| before.is_empty() || before.ends_with(['_', ':', '/', '.']))
    })
}

fn strings_in(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::String(text) => match serde_json::from_str(text) {
            // Some runners send the arguments as JSON in a string.
            Ok(inner @ (Value::Object(_) | Value::Array(_))) => strings_in(&inner, out),
            _ => out.push(text.clone()),
        },
        Value::Array(items) => items.iter().for_each(|item| strings_in(item, out)),
        Value::Object(fields) => fields.values().for_each(|field| strings_in(field, out)),
        _ => {}
    }
}

/// The text of the file that `word` names, as it stands or in `$(cat FILE)`
/// or `$(< FILE)`.
fn file_text(word: &str, dir: Option<&Path>) -> Option<String> {
    let name = word
        .strip_prefix("$(")
        .and_then(|rest| rest.strip_suffix(')'))
        .and_then(|inner| {
            let inner = inner.trim();
            inner
                .strip_prefix("cat ")
                .or_else(|| inner.strip_prefix('<'))
        })
        .map_or(word, |file| file.trim().trim_matches(['"', '\'']));
    let path = crate::expand(name);
    let path = dir.map_or_else(|| path.clone(), |dir| dir.join(&path));
    let meta = std::fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > LONGEST_FILE {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

/// What `text` is known by in the other window: the whole of it, each of
/// its lines, and each argument with a blank in it, as in a command that
/// starts a runner with its first prompt.
fn hashes_of(text: &str) -> Vec<String> {
    let arguments = crate::shell_words(text);
    std::iter::once(text)
        .chain(text.lines())
        .chain(
            arguments
                .iter()
                .map(String::as_str)
                .filter(|a| a.contains(' ')),
        )
        .filter(|part| !part.trim().is_empty())
        .map(folded_hash)
        .collect()
}

/// Whether `text` has enough words to be known by them.
fn is_telling(text: &str) -> bool {
    text.trim().chars().count() >= SHORTEST
}

/// A mark of the runner's own round a pasted text.
fn is_tag(line: &str) -> bool {
    line.starts_with('<') && line.ends_with('>')
}

/// Every hash that still counts, with the seat that typed its text.
fn notes() -> HashMap<String, String> {
    let mut seats = HashMap::new();
    for note in std::fs::read_dir(notes_dir())
        .into_iter()
        .flatten()
        .flatten()
    {
        if is_old(&note.path()) {
            continue;
        }
        let body = std::fs::read_to_string(note.path()).unwrap_or_default();
        let mut lines = body.lines();
        if let Some(seat) = lines.next() {
            seats.extend(lines.map(|hash| (hash.to_string(), seat.to_string())));
        }
    }
    seats
}

fn is_old(note: &Path) -> bool {
    let written = std::fs::metadata(note).and_then(|meta| meta.modified());
    written.is_ok_and(|at| {
        SystemTime::now()
            .duration_since(at)
            .is_ok_and(|age| age > KEPT)
    })
}

fn forget_old(notes: &Path) {
    for note in std::fs::read_dir(notes).into_iter().flatten().flatten() {
        if is_old(&note.path()) {
            let _ = std::fs::remove_file(note.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const BRIEF: &str = "The branch is pushed and green.\nFrom now on commit in small steps.";

    fn mcp(tool: &str, arguments: Value) -> Value {
        json!({"hook_event_name": "PreToolUse", "tool_name": tool, "tool_input": arguments})
    }

    fn known(texts: &[String]) -> bool {
        texts
            .iter()
            .any(|text| hashes_of(text).contains(&folded_hash(BRIEF)))
    }

    #[test]
    fn a_tool_that_types_is_known_by_its_name() {
        let _env_read = crate::test_env_read_lock();
        let types =
            |tool: &str, arguments: Value| known(&typed_by(&mcp(tool, arguments), "", None));
        for (tool, arguments) in [
            (
                "mcp__herdr__agent_prompt",
                json!({"target": "w1:p83", "text": BRIEF}),
            ),
            (
                "MCP:pane_send_input",
                json!({"pane_id": "w1:p83", "text": BRIEF, "keys": ["Enter"]}),
            ),
            (
                "mcp__mcp-dispatch__call",
                json!({"server": "herdr", "tool": "pane_send_text", "arguments": {"text": BRIEF}}),
            ),
            (
                "mcp__mcp-dispatch__call",
                json!({"tool": "agent_prompt", "arguments": json!({"text": BRIEF}).to_string()}),
            ),
        ] {
            assert!(types(tool, arguments.clone()), "{tool} {arguments}");
        }
        for (tool, arguments) in [
            ("mcp__herdr__notification_show", json!({"body": BRIEF})),
            (
                "mcp__mcp-dispatch__call",
                json!({"server": "notes", "tool": "write", "arguments": {"text": BRIEF}}),
            ),
            (
                "Write",
                json!({"file_path": "agent_prompt", "content": BRIEF}),
            ),
        ] {
            assert!(!types(tool, arguments.clone()), "{tool} {arguments}");
        }
    }

    #[test]
    fn a_command_that_types_is_known_by_its_verb() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        crate::write_file(dir.path().join("brief.txt"), BRIEF).unwrap();
        let types = |line: &str| {
            known(&typed_by(
                &json!({"tool_name": "Bash"}),
                line,
                Some(dir.path()),
            ))
        };
        for line in [
            format!("herdr agent prompt w1:p83 '{BRIEF}' --wait"),
            format!("cd work && tmux send-keys -t main:2 \"{BRIEF}\" Enter"),
            format!("herdr pane run w1:p83 \"runner '{BRIEF}'\""),
            "herdr agent prompt w1:p83 \"$(cat brief.txt)\"".to_string(),
            "bash -c 'herdr agent prompt w1:p83 \"$(< brief.txt)\"'".to_string(),
            "tmux load-buffer brief.txt && tmux paste-buffer -t main:2".to_string(),
        ] {
            assert!(types(&line), "{line}");
        }
        for line in [
            format!("echo '{BRIEF}'"),
            format!("herdr notification show '{BRIEF}'"),
            "herdr agent read w1:p83".to_string(),
            "cat brief.txt".to_string(),
        ] {
            assert!(!types(&line), "{line}");
        }
    }

    /// The other window knows the prompt whole, with its spacing changed, in
    /// a runner's own marks, and line by line when the text came from a
    /// here-document. A prompt with a line of the person's own is theirs, and
    /// so is one that is too short to know or that was typed long ago.
    #[test]
    fn a_prompt_that_another_seat_typed_names_that_seat() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        // SAFETY: the test holds the environment lock.
        unsafe {
            std::env::set_var("XDG_RUNTIME_DIR", dir.path());
            std::env::set_var("LJOS_SEAT", "scout");
        }
        assert_eq!(typist_of(BRIEF), None);
        let send = |text: &str| {
            let call = mcp("mcp__herdr__agent_prompt", json!({"text": text}));
            note_call(&call.to_string(), "", None);
        };
        send(BRIEF);
        send("yes");
        for prompt in [
            BRIEF.to_string(),
            BRIEF.replace('\n', "\r\n\n "),
            format!("<pasted id=\"1\">\n{BRIEF}\n</pasted>"),
        ] {
            assert_eq!(typist_of(&prompt).as_deref(), Some("scout"), "{prompt:?}");
        }
        for prompt in [
            "yes".to_string(),
            format!("{BRIEF}\nyes"),
            "From now on commit in large steps.".to_string(),
        ] {
            assert_eq!(typist_of(&prompt), None, "{prompt:?}");
        }

        let long = "Read the review first.\nThen answer each of its points.";
        let command = format!("herdr agent prompt w1:p83 \"$(cat <<'EOF'\n{long}\nEOF\n)\"");
        note_call(&json!({"tool_name": "Bash"}).to_string(), &command, None);
        assert_eq!(typist_of(long).as_deref(), Some("scout"));

        for note in std::fs::read_dir(notes_dir()).unwrap().flatten() {
            crate::tracker_tmp::tests::age(&note.path(), KEPT * 2);
        }
        assert_eq!(typist_of(BRIEF), None);
        send("a text for a third window");
        assert_eq!(std::fs::read_dir(notes_dir()).unwrap().count(), 1);
    }

    #[test]
    fn the_matcher_names_every_typing_tool() {
        let _env_read = crate::test_env_read_lock();
        let matcher = regex_automata::meta::Regex::new(TYPING_MCP_MATCHER).unwrap();
        for tool in TYPING_TOOLS {
            assert!(matcher.is_match(&format!("mcp__herdr__{tool}")), "{tool}");
        }
        assert!(matcher.is_match("mcp__mcp-dispatch__call"));
        assert!(!matcher.is_match("mcp__herdr__pane_read"));
    }
}
