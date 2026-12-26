//! The subagent a tool call runs for, so its ballot binds its own session
//! rather than its parent's. the terminal harness hands a hook the subagent's
//! `agent_id` and the call's `tool_use_id`, but gives the command it runs
//! no variable that names the agent. The hook leaves the call under the
//! runtime directory, and the `ljos` the command runs, or the MCP server
//! the call reaches, takes it back once. A shell call stays behind as
//! taken until it expires, so the same line run again inside the call
//! binds the session its first run bound and is refused as cast.
//!
//! A shell call is kept with the hook's ancestors, and only a process that
//! runs under the nearest of them still alive takes it: the harness that
//! ran the hook runs the command too. The files are not signed. Anything
//! running as the same user can still write one naming a live ancestor of
//! a later `ljos`; the check stops a record left by hand, or by a process
//! in another tree, from naming a session.

use crate::proc_tree::Proc;
use serde_json::Value;
#[cfg(test)]
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// How long a shell call the hook saw waits to be taken: the longest a
/// the terminal harness shell command runs.
pub(crate) const CALL_TTL_MS: u64 = 600_000;

/// How long an MCP hook call waits to be taken by `ljos-mcp`.
const MCP_CALL_TTL_MS: u64 = 30_000;

/// A shell argument can contain the text of a private note. New records
/// compare fingerprints. A call started before an upgrade can still carry
/// words, and expires on the same schedule.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
enum Arguments {
    Captured { words: Vec<Option<String>> },
    Literal(Vec<String>),
}

pub(crate) fn fingerprint(word: &str) -> String {
    use sha2::Digest as _;
    hex::encode(sha2::Sha256::digest(word.as_bytes()))
}

impl Arguments {
    fn capture(argv: &[String]) -> Self {
        // One expansion stands for one argument, as in argv_matches.
        Self::Captured {
            words: argv
                .iter()
                .map(|word| (!word.contains(EXPANDS)).then(|| fingerprint(word)))
                .collect(),
        }
    }

    fn fits(&self, argv: &[String]) -> bool {
        match self {
            Self::Literal(words) => argv_matches(words, argv),
            Self::Captured { words } => {
                words.len() == argv.len()
                    && words.iter().zip(argv).all(|(expected, arg)| {
                        expected
                            .as_ref()
                            .is_none_or(|hash| *hash == fingerprint(arg))
                    })
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Call {
    session: String,
    agent: String,
    argv: Arguments,
    at: u64,
    /// The hook's ancestors, nearest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    tree: Vec<Proc>,
    /// The seat the hook's runner family and session name, for a
    /// top-level MCP call.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    seat: Option<String>,
    /// The tool an MCP call names, without its server.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tool: Option<String>,
}

pub(crate) fn root() -> PathBuf {
    crate::runtime_dir().join("agent-calls")
}

/// A name safe as one path component. `.` is left out, so it can join a
/// call to its index.
pub(crate) fn token(raw: &str) -> String {
    raw.trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn shell_dir(root: &Path, session: &str) -> PathBuf {
    root.join("shell").join(token(session))
}

fn mcp_path(root: &Path, call: &str) -> PathBuf {
    root.join("mcp").join(format!("{call}.json"))
}

/// Bound both the bytes left by a hook and what another process reads.
const MAX_RECORD: u64 = 1024 * 1024;

pub(crate) fn put(path: &Path, call: &impl serde::Serialize) {
    let Some(dir) = path.parent() else {
        return;
    };
    let Ok(bytes) = serde_json::to_vec(call) else {
        return;
    };
    if bytes.len() as u64 > MAX_RECORD || crate::private_file::ensure_private_dir(dir).is_err() {
        return;
    }
    // Give the private writer a fresh, exclusively created staging name.
    let Ok(tmp) = tempfile::NamedTempFile::new_in(dir) else {
        return;
    };
    let _ = crate::write_private_through(dir, tmp.path(), path, &bytes);
}

pub(crate) fn read_record<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    use std::io::Read as _;

    let (file, meta) = crate::private_file::open_private_file(path)?;
    if meta.len() > MAX_RECORD {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MAX_RECORD + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > MAX_RECORD {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

/// The extension a call takes once a process took it. It stays until
/// [`CALL_TTL_MS`], so the same line run again inside the call binds what
/// the first run bound rather than nothing.
const TAKEN: &str = "taken";

/// The calls under `dir` still waiting, each with its file. A call past
/// [`CALL_TTL_MS`] is dropped.
fn waiting(dir: &Path, now: u64) -> Vec<(PathBuf, Call)> {
    listed(dir, now, "json", CALL_TTL_MS)
}

/// The MCP calls under `dir` still waiting, within [`MCP_CALL_TTL_MS`].
fn mcp_call_ttl_ms() -> u64 {
    call_ttl_counted(std::env::var("LJOS_MCP_CALL_TTL_MS").ok().as_deref()).value()
}

/// `LJOS_MCP_CALL_TTL_MS` as milliseconds. The text is not trimmed.
/// Other text stays at [`MCP_CALL_TTL_MS`]. `0` is kept.
#[must_use]
pub(crate) fn call_ttl_counted(raw: Option<&str>) -> crate::Counted {
    crate::counted_u64_exact(raw, MCP_CALL_TTL_MS)
}

fn waiting_mcp(dir: &Path, now: u64) -> Vec<(PathBuf, Call)> {
    listed(dir, now, "json", mcp_call_ttl_ms())
}

/// The calls under `dir` already taken, within [`CALL_TTL_MS`].
fn spent(dir: &Path, now: u64) -> Vec<(PathBuf, Call)> {
    listed(dir, now, TAKEN, CALL_TTL_MS)
}

fn listed(dir: &Path, now: u64, ext: &str, ttl: u64) -> Vec<(PathBuf, Call)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for path in entries.flatten().map(|e| e.path()) {
        if path.extension().is_none_or(|e| e != ext) {
            continue;
        }
        let Some(call) = read_record::<Call>(&path) else {
            continue;
        };
        if now.saturating_sub(call.at) > ttl {
            let _ = std::fs::remove_file(&path);
            continue;
        }
        out.push((path, call));
    }
    out
}

fn text(v: &Value, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|k| v[*k].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// `mcp__SERVER__NAME`, split on the last `__` so `SERVER` may contain
/// `__`. `None` when the name is not that shape.
#[must_use]
pub fn mcp_prefixed_tool(tool: &str) -> Option<(&str, &str)> {
    let rest = tool.strip_prefix("mcp__")?;
    let (server, name) = rest.rsplit_once("__")?;
    if server.is_empty() || name.is_empty() {
        None
    } else {
        Some((server, name))
    }
}

/// Whether `tool` is one of the seat's MCP tools, `mcp__SERVER__ljos_NAME`,
/// and `SERVER` is a key whose command is the seat's own MCP server.
/// The name shape alone is not enough. An unknown or unreadable config
/// is not a match.
#[must_use]
pub fn is_seat_mcp_tool(tool: &str) -> bool {
    is_confirmed_seat_call(tool, None, None)
}

/// `tool` is `ljos_*` on a server key the seat's MCP config names.
/// `field` is a payload server (`server`, `mcp_server_name`). When both
/// the name and the field name a server, they have to be the same key.
pub(crate) fn is_confirmed_seat_call(
    tool: &str,
    field: Option<&str>,
    command: Option<&str>,
) -> bool {
    // Reject tools that cannot match a seat MCP call before parsing any
    // harness MCP config files from disk.
    let Some(server_key) = seat_call_server(tool, field, crate::build_harness_hook()) else {
        return false;
    };
    // The editor harness payload names the server binary in `command`. When that
    // field is present it has to be the seat server. A key in a config
    // file cannot promote a foreign binary.
    if let Some(command) = command.map(str::trim).filter(|text| !text.is_empty()) {
        if !crate::cloud::payload_command_is_seat(command) {
            return false;
        }
    }
    match crate::cloud::seat_mcp_keys() {
        crate::cloud::SeatMcpKeys::Known(keys) => keys.contains(server_key),
        crate::cloud::SeatMcpKeys::Unknown | crate::cloud::SeatMcpKeys::Ambiguous => false,
    }
}

/// `SERVER__NAME`, the shape the build harness's hooks give an MCP tool,
/// with no `mcp__` in front. Only read when `namespaced`: another runner's
/// built-in tool could have the same shape.
fn namespaced_tool(tool: &str, namespaced: bool) -> Option<(&str, &str)> {
    if !namespaced || tool.starts_with("mcp__") {
        return None;
    }
    let (server, name) = tool.rsplit_once("__")?;
    (!server.is_empty() && !name.is_empty()).then_some((server, name))
}

/// [`mcp_prefixed_tool`], else [`namespaced_tool`] in a build-harness hook.
fn server_tool(tool: &str, namespaced: bool) -> Option<(&str, &str)> {
    mcp_prefixed_tool(tool).or_else(|| namespaced_tool(tool, namespaced))
}

/// The server and tool an MCP tool name carries in this hook's runner.
#[must_use]
pub(crate) fn server_prefixed_tool(tool: &str) -> Option<(&str, &str)> {
    server_tool(tool, crate::build_harness_hook())
}

#[cfg(test)]
pub(crate) fn seat_call_matches(tool: &str, field: Option<&str>, keys: &BTreeSet<String>) -> bool {
    seat_call_matches_as(tool, field, keys, crate::build_harness_hook())
}

fn seat_call_server<'a>(
    tool: &'a str,
    field: Option<&'a str>,
    namespaced: bool,
) -> Option<&'a str> {
    if let Some((embedded, short)) = server_tool(tool, namespaced) {
        if !short.starts_with("ljos_") {
            return None;
        }
        if field.is_some_and(|name| name != embedded) {
            return None;
        }
        return Some(embedded);
    }
    if !tool.starts_with("ljos_") {
        return None;
    }
    field
}

#[cfg(test)]
fn seat_call_matches_as(
    tool: &str,
    field: Option<&str>,
    keys: &BTreeSet<String>,
    namespaced: bool,
) -> bool {
    seat_call_server(tool, field, namespaced).is_some_and(|key| keys.contains(key))
}

/// `mcp__SERVER__ljos_NAME`. The server key is not checked: a subagent
/// vote binds to the agent on this call even when `SERVER` is not one
/// the seat configured.
fn seat_shaped_mcp_tool(tool: &str) -> bool {
    server_tool(tool, crate::build_harness_hook())
        .is_some_and(|(_, name)| name.starts_with("ljos_"))
}

fn is_any_seat_mcp_tool(tool: &str) -> bool {
    let tool = tool.trim();
    seat_shaped_mcp_tool(tool)
        || (tool.starts_with("ljos_") && !tool.contains("__"))
        || tool
            .strip_prefix("MCP:")
            .is_some_and(|rest| rest.starts_with("ljos_"))
}

/// An MCP tool call. Shell-only checks, such as a missing working
/// directory, do not apply to it.
pub fn payload_names_mcp_tool(input: &str) -> bool {
    let Ok(v) = serde_json::from_str::<Value>(input.trim()) else {
        return false;
    };
    text(&v, &["tool_name", "toolName"]).is_some_and(|name| {
        name.starts_with("mcp__")
            || name.starts_with("MCP:")
            || namespaced_tool(&name, crate::build_harness_hook()).is_some()
    })
}

/// Leave what a hook payload says about its tool call. On `PreToolUse`,
/// each `ljos` line of a shell call is kept for the process that runs it,
/// every command of the line for [`crate::call_line`], and a subagent's
/// `mcp__SERVER__ljos_NAME` call for the server, whether or not `SERVER` is
/// a configured key. On `PostToolUse` what the call did not take is
/// dropped. The payload's agent is this hook process's own. Returns whether
/// the call is a `PreToolUse` on a confirmed seat server: the server judges
/// that call, so the hook has nothing more to say.
pub fn note_hook_call(input: &str, event: &str) -> bool {
    let Ok(v) = serde_json::from_str::<Value>(input.trim()) else {
        return false;
    };
    let seen = crate::hook_call_as(input, Some(event));
    let agent = text(&v, &["agent_id", "agentId"]).map(|a| crate::ballot_sig::field(&a));
    crate::ballot_sig::hook_agent(agent.clone());
    let tool = text(&v, &["tool_name", "toolName"]).unwrap_or_default();
    let field = ["mcp_server_name", "mcpServerName", "server_name", "server"]
        .iter()
        .find_map(|key| v[*key].as_str())
        .map(str::trim)
        .filter(|name| !name.is_empty());
    let command = text(&v, &["command"]);
    let shaped = event == "PreToolUse" && seat_shaped_mcp_tool(&tool);
    let seat_tool = shaped && is_confirmed_seat_call(&tool, field, command.as_deref());
    let any_mcp_tool = matches!(event, "PreToolUse" | "preToolUse" | "beforeMCPExecution")
        && is_any_seat_mcp_tool(&tool);
    let session = seen.session.as_deref().map(crate::ballot_sig::field);
    let call = text(&v, &["tool_use_id", "toolUseId"])
        .map(|c| token(&c))
        .filter(|c| !c.is_empty());
    if any_mcp_tool {
        if let Some(ref s) = session {
            if let Some(id) = crate::usable_session_id(s) {
                let root = root();
                let tree = crate::proc_tree::ancestors();
                let top = agent.is_none() && !crate::subagent_id(id);
                let found = Call {
                    session: id.to_string(),
                    agent: agent.clone().unwrap_or_default(),
                    argv: Arguments::Literal(Vec::new()),
                    at: now_ms(),
                    tree,
                    seat: top.then(|| crate::hook_session_seat(id)).flatten(),
                    tool: Some(short_tool(&tool).to_string()),
                };
                if let Some(ref c) = call {
                    put(&mcp_path(&root, c), &found);
                } else if !crate::subagent_id(id) && agent.is_none() {
                    put(
                        &root.join("mcp").join(format!("latest-{}.json", now_ms())),
                        &found,
                    );
                }
            }
        }
    }
    if matches!(event, "PreToolUse" | "preToolUse" | "beforeShellExecution") {
        if let Some(ref s) = session {
            if crate::usable_session_id(s).is_some_and(|id| !crate::subagent_id(id)) {
                let input_obj = if v["tool_input"].is_object() {
                    &v["tool_input"]
                } else {
                    &v["toolInput"]
                };
                let line = input_obj["command"]
                    .as_str()
                    .or_else(|| v["command"].as_str())
                    .unwrap_or("");
                crate::note_tmux_spawn(line, v["cwd"].as_str(), s);
            }
        }
    }
    let (Some(session), Some(call)) = (session, call) else {
        return seat_tool;
    };
    let root = root();
    match event {
        "PreToolUse" if shaped => {}
        "PreToolUse" => {
            let input = if v["tool_input"].is_object() {
                &v["tool_input"]
            } else {
                &v["toolInput"]
            };
            let Some(line) = input["command"].as_str() else {
                return false;
            };
            crate::call_line::keep(&seen, &call, line);
            let at = now_ms();
            let dir = shell_dir(&root, &session);
            let tree = crate::proc_tree::ancestors();
            for (i, argv) in crate::ljos_invocations(line).into_iter().enumerate() {
                let found = Call {
                    session: session.clone(),
                    agent: agent.clone().unwrap_or_default(),
                    argv: Arguments::capture(&argv),
                    at,
                    tree: tree.clone(),
                    seat: None,
                    tool: None,
                };
                put(&dir.join(format!("{call}.{i}.json")), &found);
            }
        }
        "PostToolUse" | "PostToolUseFailure" => {
            forget(&root, &session, &call);
            crate::call_line::forget(&session, &call);
        }
        _ => {}
    }
    seat_tool
}

fn forget(root: &Path, session: &str, call: &str) {
    let _ = std::fs::remove_file(mcp_path(root, call));
    let Ok(entries) = std::fs::read_dir(shell_dir(root, session)) else {
        return;
    };
    let prefix = format!("{call}.");
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(&prefix) && !name.ends_with(&format!(".{TAKEN}")) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// The characters that open a word's expansion: a variable, a
/// substitution, a glob, a tilde.
pub(crate) const EXPANDS: [char; 6] = ['$', '`', '*', '?', '[', '~'];

/// Whether the line a hook saw runs as `argv`. A word the shell expands
/// stands for any one word.
fn argv_matches(written: &[String], argv: &[String]) -> bool {
    written.len() == argv.len()
        && written
            .iter()
            .zip(argv)
            .all(|(w, a)| w == a || w.contains(EXPANDS))
}

/// The process that ran the hook for `call` and runs this line too.
/// A record that names none is no call.
fn harness_of<'a>(call: &'a Call, mine: &[Proc]) -> Option<&'a Proc> {
    shared_runner(&call.tree, mine)
}

/// The nearest of a hook's ancestors `tree` still alive, when it is one of
/// `mine`: the runner that ran the hook, and runs this process too.
pub(crate) fn shared_runner<'a>(tree: &'a [Proc], mine: &[Proc]) -> Option<&'a Proc> {
    let nearest = tree.iter().find(|p| crate::proc_tree::alive(p))?;
    mine.iter().any(|m| m.same(nearest)).then_some(nearest)
}

/// The call a hook saw run this process's `ljos` line, as this process
/// took it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Taken {
    pub session: String,
    pub agent: String,
    /// The harness that ran the hook and runs this process.
    pub harness: Proc,
}

static THIS_CALL: std::sync::OnceLock<Option<Taken>> = std::sync::OnceLock::new();

/// The call this process runs, taken once per process. `session` is the
/// one its environment names: that session's calls are read first, then
/// every session's, since a line whose environment names another session
/// than its hook saw still runs under that hook's harness.
fn this_call(session: Option<&str>) -> Option<Taken> {
    THIS_CALL
        .get_or_init(|| {
            let mine = crate::proc_tree::ancestors();
            claim_in(&root(), session, &this_line()?, now_ms(), &mine)
        })
        .clone()
}

/// The harness of the call this process took, once it has looked for one.
#[must_use]
pub fn taken_harness() -> Option<Proc> {
    THIS_CALL.get()?.as_ref().map(|t| t.harness.clone())
}

/// The agent of the `ljos` line this process runs, when a hook saw it
/// under `session`. The newest call whose line is this argv is taken, so
/// no other process takes it too and a parent's call is never answered
/// by an older one its subagent left. An empty agent is the parent's.
#[must_use]
pub fn claim_command(session: &str) -> Option<String> {
    this_call(Some(session))
        .filter(|t| t.session == session)
        .map(|t| t.agent)
}

/// The session and agent of the `ljos` line this process runs, when this
/// process names no session of its own: a seat whose runner stamps no id
/// in the shell. The hook saw the line under its session, so every
/// session's calls are read, and the newest whose line is this argv is
/// taken once. An empty agent is the parent's.
#[must_use]
pub fn claim_unsessioned_command() -> Option<(String, String)> {
    this_call(None).map(|t| (t.session, t.agent))
}

/// Whether this process is the `ljos` command line, rather than the MCP
/// server or a test.
#[must_use]
pub fn runs_as_ljos() -> bool {
    this_line().is_some()
}

/// This process's argv after the program, when the program is `ljos`: the
/// hook keeps only lines that run it, so the MCP server takes none.
pub(crate) fn this_line() -> Option<Vec<String>> {
    let mut args = std::env::args_os();
    let program = PathBuf::from(args.next()?);
    (program.file_name()? == "ljos")
        .then(|| args.map(|a| a.to_string_lossy().into_owned()).collect())
}

fn claim_in(
    root: &Path,
    session: Option<&str>,
    argv: &[String],
    now: u64,
    mine: &[Proc],
) -> Option<Taken> {
    let fits = |c: &Call| c.argv.fits(argv) && harness_of(c, mine).is_some();
    let own =
        session.and_then(|s| claim_from(&[shell_dir(root, s)], now, |c| c.session == s && fits(c)));
    let call = own.or_else(|| {
        let dirs: Vec<PathBuf> = std::fs::read_dir(root.join("shell"))
            .ok()?
            .flatten()
            .map(|d| d.path())
            .collect();
        claim_from(&dirs, now, fits)
    })?;
    let harness = harness_of(&call, mine)?.clone();
    Some(Taken {
        session: call.session,
        agent: call.agent,
        harness,
    })
}

/// The newest waiting call under `dirs` that `fits`, taken. With none, the
/// newest that fits and was already taken: this line ran before inside
/// the same call, and binds what it bound then.
fn claim_from(dirs: &[PathBuf], now: u64, fits: impl Fn(&Call) -> bool) -> Option<Call> {
    let among = |list: fn(&Path, u64) -> Vec<(PathBuf, Call)>| -> Vec<(PathBuf, Call)> {
        let mut found: Vec<_> = dirs
            .iter()
            .flat_map(|d| list(d, now))
            .filter(|(_, c)| fits(c))
            .collect();
        found.sort_by(|a, b| b.1.at.cmp(&a.1.at).then_with(|| b.0.cmp(&a.0)));
        found
    };
    take_newest(among(waiting)).or_else(|| among(spent).into_iter().next().map(|(_, c)| c))
}

/// The first of `found` this process takes, so no other process takes it
/// too. Its file is left as taken for [`spent`].
fn take_newest(found: Vec<(PathBuf, Call)>) -> Option<Call> {
    #[expect(
        clippy::disallowed_methods,
        reason = "renames a path that is not a git hook"
    )]
    return found.into_iter().find_map(|(path, c)| {
        std::fs::rename(&path, path.with_extension(TAKEN))
            .is_ok()
            .then_some(c)
    });
}

/// The session and subagent of a terminal harness MCP call, by the tool use id
/// its `_meta` carries, when its hook saw a subagent make it. Taken once.
#[must_use]
pub fn claim_mcp_call(call: &str) -> Option<(String, String)> {
    claim_mcp_in(&root(), call, now_ms())
}

fn claim_mcp_in(root: &Path, call: &str, now: u64) -> Option<(String, String)> {
    let call = token(call);
    if call.is_empty() {
        return None;
    }
    let path = mcp_path(root, &call);
    let found = waiting_mcp(&root.join("mcp"), now)
        .into_iter()
        .find(|(p, _)| *p == path)?
        .1;
    std::fs::remove_file(&path).ok()?;
    Some((found.session, found.agent))
}

/// The session of a recent MCP hook call when `_meta` carried no id or
/// `toolUseId`, taken once when only one conversation's hook call is
/// waiting in the last [`MCP_CALL_TTL_MS`].
#[must_use]
pub fn claim_recent_mcp_session() -> Option<String> {
    recent_mcp_session(true)
}

/// [`claim_recent_mcp_session`] without taking the record, for a caller
/// that only wants to know whether the record names it.
#[must_use]
pub fn peek_recent_mcp_session() -> Option<String> {
    recent_mcp_session(false)
}

/// The tool an MCP tool name names, without the server any shape of it
/// carries.
fn short_tool(tool: &str) -> &str {
    let tool = tool.trim();
    let tool = tool.strip_prefix("MCP:").unwrap_or(tool);
    tool.rsplit_once("__").map_or(tool, |(_, name)| name)
}

/// A seat a hook recorded for a seatless write, and the record that names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingSeat {
    pub seat: String,
    path: PathBuf,
}

impl WaitingSeat {
    /// Use the record up, so one hook call seats at most one write.
    pub fn take(self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// The seat for a seatless `tool` write: the one seat every MCP hook call
/// for `tool` still waiting under this server's own runner names. None
/// when any such call is a subagent's, names no seat, or names another
/// seat, or when no hook recorded the call at all. The record stays until
/// [`WaitingSeat::take`], for the seat check that follows.
#[must_use]
pub fn lone_waiting_seat(tool: &str) -> Option<WaitingSeat> {
    lone_waiting_seat_in(&root(), tool, now_ms(), &crate::proc_tree::ancestors())
}

fn lone_waiting_seat_in(root: &Path, tool: &str, now: u64, mine: &[Proc]) -> Option<WaitingSeat> {
    let mut calls: Vec<(PathBuf, Call)> = waiting_mcp(&root.join("mcp"), now)
        .into_iter()
        .filter(|(_, c)| {
            // The runner that ran the hook must be this server's own parent:
            // a server a proxy or a nested runner started under it did not
            // receive the call the hook saw.
            c.tool.as_deref() == Some(tool)
                && harness_of(c, mine)
                    .is_some_and(|runner| mine.first().is_some_and(|p| p.same(runner)))
        })
        .collect();
    let top = |c: &Call| c.agent.is_empty() && !crate::subagent_id(&c.session);
    let seat = calls.first()?.1.seat.clone()?;
    if !calls
        .iter()
        .all(|(_, c)| top(c) && c.seat.as_deref() == Some(seat.as_str()))
    {
        return None;
    }
    calls.sort_by(|a, b| b.1.at.cmp(&a.1.at).then_with(|| b.0.cmp(&a.0)));
    let (path, _) = calls.into_iter().next()?;
    Some(WaitingSeat { seat, path })
}

/// The seats the top-level MCP hook calls still waiting for a server name.
#[must_use]
pub fn waiting_mcp_seats() -> Vec<String> {
    let mut found: Vec<String> = waiting_mcp(&root().join("mcp"), now_ms())
        .into_iter()
        .filter(|(_, c)| c.agent.is_empty() && !crate::subagent_id(&c.session))
        .filter_map(|(_, c)| c.seat)
        .collect();
    found.sort();
    found.dedup();
    found
}

fn recent_mcp_session(consume: bool) -> Option<String> {
    let dir = root().join("mcp");
    let now = now_ms();
    let mut found: Vec<_> = waiting_mcp(&dir, now)
        .into_iter()
        .filter(|(p, c)| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("latest-"))
                && c.agent.is_empty()
                && !crate::subagent_id(&c.session)
        })
        .collect();
    let first_session = found.first()?.1.session.clone();
    if found.iter().any(|(_, c)| c.session != first_session) {
        return None;
    }
    found.sort_by(|a, b| b.1.at.cmp(&a.1.at).then_with(|| b.0.cmp(&a.0)));
    if !consume {
        return Some(first_session);
    }
    found
        .into_iter()
        .find_map(|(path, c)| std::fs::remove_file(&path).ok().map(|()| c.session))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_build_harness_tool_name_is_read_with_its_server() {
        let _env_read = crate::test_env_read_lock();
        let keys: BTreeSet<String> = ["ljos".to_string()].into();
        assert_eq!(
            namespaced_tool("ljos__ljos_note", true),
            Some(("ljos", "ljos_note"))
        );
        assert_eq!(namespaced_tool("ljos__ljos_note", false), None);
        assert_eq!(namespaced_tool("run_terminal_command", true), None);
        assert_eq!(namespaced_tool("mcp__ljos__ljos_note", true), None);
        assert!(seat_call_matches_as("ljos__ljos_note", None, &keys, true));
        assert!(!seat_call_matches_as("other__ljos_note", None, &keys, true));
        assert!(!seat_call_matches_as("ljos__search", None, &keys, true));
        assert!(!seat_call_matches_as("ljos__ljos_note", None, &keys, false));
        assert!(seat_call_matches_as(
            "mcp__ljos__ljos_note",
            None,
            &keys,
            false
        ));
    }

    fn claim_command_in(
        root: &Path,
        session: &str,
        argv: &[String],
        now: u64,
        mine: &[Proc],
    ) -> Option<String> {
        claim_in(root, Some(session), argv, now, mine)
            .filter(|t| t.session == session)
            .map(|t| t.agent)
    }

    fn claim_any_in(
        root: &Path,
        argv: &[String],
        now: u64,
        mine: &[Proc],
    ) -> Option<(String, String)> {
        claim_in(root, None, argv, now, mine).map(|t| (t.session, t.agent))
    }

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_string).collect()
    }

    /// A call as a hook running in this process's place would leave it.
    fn call(session: &str, agent: &str, argv: &str, at: u64) -> Call {
        Call {
            session: session.into(),
            agent: agent.into(),
            argv: Arguments::Literal(words(argv)),
            at,
            tree: crate::proc_tree::ancestors(),
            seat: None,
            tool: None,
        }
    }

    #[test]
    fn shell_records_match_the_same_arguments_without_storing_their_text() {
        let _env_read = crate::test_env_read_lock();
        let argv = words("note demo-a private-sample");
        let saved = Arguments::capture(&argv);
        let encoded = serde_json::to_vec(&saved).unwrap();
        assert!(!String::from_utf8_lossy(&encoded).contains("private-sample"));
        let read: Arguments = serde_json::from_slice(&encoded).unwrap();
        let legacy: Arguments = serde_json::from_value(serde_json::json!(&argv)).unwrap();
        for record in [&read, &legacy] {
            assert!(record.fits(&argv));
            assert!(!record.fits(&words("note demo-a different")));
            assert!(!record.fits(&words("note demo-a")));
        }
        let expanded = Arguments::capture(&words("note $ID private-sample"));
        assert!(expanded.fits(&argv));
        assert!(!expanded.fits(&words("note demo-a other")));
    }

    #[test]
    fn a_line_matches_its_argv_and_an_expanded_word_matches_any() {
        let _env_read = crate::test_env_read_lock();
        let argv = words("vote demo-a --for ship --used none");
        assert!(argv_matches(&argv, &argv));
        assert!(argv_matches(
            &words("vote $ISSUE --for ship --used none"),
            &argv
        ));
        assert!(!argv_matches(
            &words("vote demo-a --for hold --used none"),
            &argv
        ));
        assert!(!argv_matches(&words("vote demo-a --for ship"), &argv));
    }

    #[test]
    fn the_newest_matching_call_is_taken_once_and_a_stale_one_is_dropped() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let shell = shell_dir(dir.path(), "sess-1");
        let line = "vote demo-a --for ship --used none";
        put(
            &shell.join("toolu_old.0.json"),
            &call("sess-1", "agent-b", line, 1_000),
        );
        put(
            &shell.join("toolu_new.0.json"),
            &call("sess-1", "", line, 2_000),
        );
        put(
            &shell.join("toolu_sub.0.json"),
            &call("sess-1", "agent-a", line, 1_500),
        );
        put(
            &shell.join("toolu_other.0.json"),
            &call("sess-1", "agent-c", "recall demo-a", 2_500),
        );
        let argv = words(line);
        let now = 3_000;
        let mine = crate::proc_tree::ancestors();
        assert_eq!(
            claim_command_in(dir.path(), "sess-1", &argv, now, &mine).as_deref(),
            Some("")
        );
        assert_eq!(
            claim_command_in(dir.path(), "sess-1", &argv, now, &mine).as_deref(),
            Some("agent-a")
        );
        assert_eq!(
            claim_command_in(dir.path(), "sess-2", &argv, now, &mine),
            None,
            "another session's call names no agent of this one"
        );
        let late = 2_000 + CALL_TTL_MS + 1;
        assert_eq!(
            claim_command_in(dir.path(), "sess-1", &argv, late, &mine),
            None
        );
        assert!(!shell.join("toolu_old.0.json").exists());
        assert!(!shell.join("toolu_new.0.taken").exists());
    }

    #[test]
    fn a_process_with_no_session_takes_the_newest_call_of_any_session() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let line = "vote demo-a --for ship --used none --as reviewer";
        put(
            &shell_dir(dir.path(), "sess-1").join("toolu_a.0.json"),
            &call("sess-1", "agent-a", line, 1_000),
        );
        put(
            &shell_dir(dir.path(), "sess-2").join("toolu_b.0.json"),
            &call("sess-2", "agent-b", line, 2_000),
        );
        put(
            &shell_dir(dir.path(), "sess-2").join("toolu_c.0.json"),
            &call("sess-2", "", "recall demo-a", 3_000),
        );
        let argv = words(line);
        let now = 4_000;
        let mine = crate::proc_tree::ancestors();
        assert_eq!(
            claim_any_in(dir.path(), &argv, now, &mine),
            Some(("sess-2".into(), "agent-b".into()))
        );
        assert_eq!(
            claim_any_in(dir.path(), &argv, now, &mine),
            Some(("sess-1".into(), "agent-a".into()))
        );
        assert_eq!(
            claim_any_in(dir.path(), &argv, 2_000 + CALL_TTL_MS + 1, &mine),
            None
        );
        assert_eq!(
            claim_any_in(
                dir.path(),
                &words("recall demo-a"),
                3_000 + CALL_TTL_MS + 1,
                &mine
            ),
            None
        );
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(claim_any_in(empty.path(), &argv, now, &mine), None);
    }

    #[test]
    fn a_line_run_again_binds_what_its_first_run_took() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let shell = shell_dir(dir.path(), "sess-1");
        let line = "vote demo-a --for ship --used none --as reviewer";
        let argv = words(line);
        let mine = crate::proc_tree::ancestors();
        put(
            &shell.join("toolu_a.0.json"),
            &call("sess-1", "agent-a", line, 1_000),
        );
        let first = Some(("sess-1".to_string(), "agent-a".to_string()));
        assert_eq!(claim_any_in(dir.path(), &argv, 2_000, &mine), first);
        forget(dir.path(), "sess-1", "toolu_a");
        assert!(shell.join("toolu_a.0.taken").exists());
        assert_eq!(claim_any_in(dir.path(), &argv, 2_500, &mine), first);
        assert_eq!(
            claim_command_in(dir.path(), "sess-1", &argv, 2_500, &mine).as_deref(),
            Some("agent-a")
        );
        put(
            &shell.join("toolu_b.0.json"),
            &call("sess-1", "", line, 1_500),
        );
        assert_eq!(
            claim_command_in(dir.path(), "sess-1", &argv, 2_500, &mine).as_deref(),
            Some(""),
            "a call still waiting comes before one already taken"
        );
        let mut elsewhere = call("sess-1", "agent-x", line, 1_800);
        elsewhere.tree.clear();
        put(&shell.join("toolu_x.0.taken"), &elsewhere);
        assert_eq!(
            claim_command_in(dir.path(), "sess-1", &argv, 2_500, &mine).as_deref(),
            Some(""),
            "a taken call names no session unless its hook ran above this one"
        );
    }

    #[test]
    fn a_line_whose_environment_names_another_session_still_finds_its_harness() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let line = "vote demo-a --for ship --used none --as reviewer";
        let argv = words(line);
        let mine = crate::proc_tree::ancestors();
        put(
            &shell_dir(dir.path(), "sess-hook").join("toolu_h.0.json"),
            &call("sess-hook", "", line, 1_000),
        );
        let taken = claim_in(dir.path(), Some("sess-env"), &argv, 2_000, &mine).unwrap();
        assert_eq!(taken.session, "sess-hook");
        assert!(taken.harness.same(&mine[0]));
        assert_eq!(
            claim_command_in(dir.path(), "sess-env", &argv, 2_000, &mine),
            None,
            "the hook's session names no agent of the environment's"
        );
    }

    #[test]
    fn a_call_whose_hook_ran_in_another_tree_is_not_taken() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let line = "vote demo-a --for ship --used none --as reviewer";
        let argv = words(line);
        let mine = crate::proc_tree::ancestors();
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut sibling = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let reused = crate::proc_tree::Proc {
            start: mine[0].start + 1,
            ..mine[0].clone()
        };
        let forged = [
            ("toolu_bare", Vec::new()),
            (
                "toolu_sibling",
                vec![crate::proc_tree::of(sibling.id()).unwrap()],
            ),
            ("toolu_gone", vec![reused]),
        ];
        for (id, tree) in forged {
            let mut c = call("sess-1", "agent-forged", line, 1_000);
            c.tree = tree;
            put(
                &shell_dir(dir.path(), "sess-1").join(format!("{id}.0.json")),
                &c,
            );
        }
        assert_eq!(claim_any_in(dir.path(), &argv, 2_000, &mine), None);
        assert_eq!(
            claim_command_in(dir.path(), "sess-1", &argv, 2_000, &mine),
            None
        );
        sibling.kill().unwrap();
        sibling.wait().unwrap();
        put(
            &shell_dir(dir.path(), "sess-1").join("toolu_real.0.json"),
            &call("sess-1", "agent-a", line, 1_500),
        );
        assert_eq!(
            claim_any_in(dir.path(), &argv, 2_000, &mine),
            Some(("sess-1".into(), "agent-a".into()))
        );
    }

    #[test]
    fn a_seatless_write_takes_the_seat_of_the_one_conversation_calling() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let mine = crate::proc_tree::ancestors();
        let named = |session: &str, agent: &str, seat: Option<&str>, tool: &str| Call {
            seat: seat.map(String::from),
            tool: Some(tool.into()),
            ..call(session, agent, "", 1_000)
        };
        let seat_in =
            |dir: &Path| lone_waiting_seat_in(dir, "ljos_note", 2_000, &mine).map(|w| w.seat);
        assert_eq!(seat_in(dir.path()), None);
        put(
            &mcp_path(dir.path(), "toolu_a"),
            &named("sess-1", "", Some("cursor-aaaa"), "ljos_note"),
        );
        put(
            &mcp_path(dir.path(), "toolu_s"),
            &named("sess-2", "", Some("cursor-bbbb"), "ljos_search"),
        );
        assert_eq!(seat_in(dir.path()).as_deref(), Some("cursor-aaaa"));
        assert_eq!(
            lone_waiting_seat_in(dir.path(), "ljos_note", 2_000, &[]),
            None,
            "a call under another runner seats nothing"
        );
        let mut deeper = vec![Proc {
            pid: u32::MAX,
            start: 0,
            comm: "mcp-dispatch".into(),
        }];
        deeper.extend(mine.iter().cloned());
        assert_eq!(
            lone_waiting_seat_in(dir.path(), "ljos_note", 2_000, &deeper),
            None,
            "a server a proxy started under the runner did not get the call"
        );
        let taken = lone_waiting_seat_in(dir.path(), "ljos_note", 2_000, &mine).unwrap();
        taken.take();
        assert_eq!(seat_in(dir.path()), None, "a record seats one write");
        for (i, rival) in [
            named("sess-2", "", Some("cursor-bbbb"), "ljos_note"),
            named("sess-1", "agent-a", Some("cursor-aaaa"), "ljos_note"),
            named("sess-3", "", None, "ljos_note"),
        ]
        .into_iter()
        .enumerate()
        {
            let dir = tempfile::tempdir().unwrap();
            put(
                &mcp_path(dir.path(), "toolu_a"),
                &named("sess-1", "", Some("cursor-aaaa"), "ljos_note"),
            );
            put(&mcp_path(dir.path(), &format!("toolu_r{i}")), &rival);
            assert_eq!(seat_in(dir.path()), None, "rival {i}");
        }
        // A record past its time seats nothing, and the scan drops it.
        let old = tempfile::tempdir().unwrap();
        put(
            &mcp_path(old.path(), "toolu_a"),
            &named("sess-1", "", Some("cursor-aaaa"), "ljos_note"),
        );
        assert_eq!(
            lone_waiting_seat_in(old.path(), "ljos_note", 1_000 + MCP_CALL_TTL_MS + 1, &mine),
            None
        );
        assert_eq!(seat_in(old.path()), None);
        assert_eq!(short_tool("ljos__ljos_note"), "ljos_note");
        assert_eq!(short_tool("mcp__ljos__ljos_note"), "ljos_note");
        assert_eq!(short_tool("MCP:ljos_note"), "ljos_note");
    }

    #[test]
    fn an_mcp_call_names_its_subagent_once() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        put(
            &mcp_path(dir.path(), "toolu_a"),
            &call("sess-1", "agent-a", "", 1_000),
        );
        assert_eq!(
            claim_mcp_in(dir.path(), "toolu_a", 2_000),
            Some(("sess-1".into(), "agent-a".into()))
        );
        assert_eq!(claim_mcp_in(dir.path(), "toolu_a", 2_000), None);
        assert_eq!(claim_mcp_in(dir.path(), "toolu_b", 2_000), None);
        put(
            &mcp_path(dir.path(), "toolu_c"),
            &call("sess-1", "agent-c", "", 1_000),
        );
        assert_eq!(claim_mcp_in(dir.path(), "../toolu_c", 2_000), None);
        assert_eq!(
            claim_mcp_in(dir.path(), "toolu_c", 1_000 + MCP_CALL_TTL_MS + 1),
            None
        );
    }

    #[test]
    fn a_seat_shaped_name_needs_the_configured_server() {
        let _env_read = crate::test_env_read_lock();
        let keys = BTreeSet::from(["ljos".to_string(), "my__seat".to_string()]);
        assert!(seat_call_matches("mcp__ljos__ljos_vote", None, &keys));
        assert!(seat_call_matches("mcp__my__seat__ljos_vote", None, &keys));
        assert!(seat_call_matches(
            "mcp__ljos__ljos_vote",
            Some("ljos"),
            &keys
        ));
        assert!(seat_call_matches("ljos_note", Some("ljos"), &keys));
        assert!(!seat_call_matches(
            "mcp__plugin_ljos_ljos__ljos_vote",
            None,
            &keys
        ));
        assert!(!seat_call_matches("mcp__github__ljos_note", None, &keys));
        assert!(!seat_call_matches("mcp__Ljos__ljos_vote", None, &keys));
        assert!(!seat_call_matches(
            "mcp__ljos__ljos_vote",
            Some("github"),
            &keys
        ));
        assert!(!seat_call_matches("mcp:ljos:ljos_vote", None, &keys));
        assert!(!seat_call_matches("ljos_vote", None, &keys));
        assert!(!seat_call_matches(
            "mcp__github__add_issue_comment",
            None,
            &keys
        ));
        assert!(!seat_call_matches("Bash", None, &keys));
        assert!(!seat_call_matches(
            "mcp__ljos__ljos_vote",
            None,
            &BTreeSet::new()
        ));
    }

    #[test]
    fn non_seat_tools_short_circuit_without_reading_mcp_configs() {
        let _env_read = crate::test_env_read_lock();
        assert_eq!(seat_call_server("Bash", None, false), None);
        assert_eq!(seat_call_server("Shell", None, false), None);
        assert_eq!(seat_call_server("Read", None, false), None);
        assert_eq!(
            seat_call_server("mcp__github__create_issue", None, false),
            None
        );
        assert_eq!(
            seat_call_server("mcp__ljos__ljos_note", Some("other"), false),
            None
        );
        assert_eq!(
            seat_call_server("mcp__ljos__ljos_note", None, false),
            Some("ljos")
        );
        assert_eq!(
            seat_call_server("ljos_note", Some("ljos"), false),
            Some("ljos")
        );
    }
}
