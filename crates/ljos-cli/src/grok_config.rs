//! The build harness's `ljos` server environment and skills paths in its
//! `config.toml`. Its agent host starts a server with `HOME`, `PATH` and
//! little else, so every value the seat resolves through the environment
//! has to be written into the server's entry, and the vault's skills
//! directory has to be one of the paths it reads skills from. An entry
//! that names a `url` reaches a server that already runs, with an
//! environment of its own, so nothing is written for it.
//!
//! The file is edited as text so the person's comments and order stay;
//! every edit is parsed again before it is kept.

use std::path::{Path, PathBuf};

use crate::Step;

/// Keys the server needs in its environment, when this process has them.
const ENV_KEYS: &[&str] = &[
    "XDG_RUNTIME_DIR",
    "VISSUE_ROOT",
    "PACKSET_URL",
    "PACKSET_WORKSPACE",
    "LJOS_MCP_TOOLS",
];

const ENV_TABLE: &str = "[mcp_servers.ljos.env]";
const SERVER_TABLE: &str = "[mcp_servers.ljos]";

/// Each of [`ENV_KEYS`] this process resolves, as the value to write: the
/// variable itself with the resolved value as its fallback, so a session
/// started with a different value keeps it.
#[must_use]
pub(crate) fn wanted_env() -> Vec<(&'static str, String)> {
    crate::load_seat_env();
    wanted_env_from(|key| std::env::var(key).ok())
}

fn wanted_env_from(get: impl Fn(&str) -> Option<String>) -> Vec<(&'static str, String)> {
    ENV_KEYS
        .iter()
        .filter_map(|&key| {
            let value = get(key)?.trim().to_string();
            if value.is_empty() || value.contains(['"', '\\', '}']) {
                return None;
            }
            Some((key, format!("${{{key}:-{value}}}")))
        })
        .collect()
}

/// The vault's `skills` directory, when the tracker root has one.
#[must_use]
pub(crate) fn wanted_skills() -> Option<PathBuf> {
    crate::load_seat_env();
    let root = std::env::var("VISSUE_ROOT")
        .ok()
        .filter(|r| !r.trim().is_empty())?;
    let dir = crate::expand(root.trim()).join("skills");
    dir.is_dir().then_some(dir)
}

fn parsed(text: &str) -> Option<toml::Table> {
    text.parse::<toml::Table>().ok()
}

fn server(table: &toml::Table) -> Option<&toml::Table> {
    table.get("mcp_servers")?.get("ljos")?.as_table()
}

fn server_env(table: &toml::Table) -> Option<&toml::Table> {
    server(table)?.get("env")?.as_table()
}

/// The address of the `ljos` server in `text` when its entry names a `url`
/// and no `command`. A runner starts no process for such an entry.
#[must_use]
pub(crate) fn http_url(text: &str) -> Option<String> {
    let table = parsed(text)?;
    let entry = server(&table)?;
    let given = |key: &str| {
        entry
            .get(key)
            .and_then(toml::Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
    };
    if given("command").is_some() {
        return None;
    }
    given("url").map(str::to_string)
}

/// Each key in `wanted` the `ljos` server's environment in `text` lacks.
/// A server reached by its address lacks none.
#[must_use]
pub(crate) fn missing_env<'a>(text: &str, wanted: &'a [(&'static str, String)]) -> Vec<&'a str> {
    if http_url(text).is_some() {
        return Vec::new();
    }
    let table = parsed(text).unwrap_or_default();
    let env = server_env(&table);
    wanted
        .iter()
        .map(|(key, _)| *key)
        .filter(|key| !env.is_some_and(|env| env.contains_key(*key)))
        .collect()
}

/// What the doctor says about the environment of the `ljos` server in
/// `text`, and whether it is in order. `None` when there is nothing to
/// give it.
#[must_use]
pub(crate) fn env_state(harness: &str, config: &Path, text: &str) -> Option<(String, bool)> {
    let file = config.display();
    if let Some(url) = http_url(text) {
        let url = crate::tracker_attach::redact(&url);
        return Some((
            format!(
                "{harness}: {file} names the ljos server at {url}, which has its own environment"
            ),
            true,
        ));
    }
    let wanted = wanted_env();
    if wanted.is_empty() {
        return None;
    }
    let missing = missing_env(text, &wanted).join(", ");
    Some(if missing.is_empty() {
        let given: Vec<&str> = wanted.iter().map(|(key, _)| *key).collect();
        (
            format!(
                "{harness}: the ljos server in {file} is given {}",
                given.join(", ")
            ),
            true,
        )
    } else {
        (
            format!(
                "{harness}: the ljos server in {file} is not given {missing}, and its agent host passes no other environment, so it reads another seat, tracker or pack; run `ljos onboard --harness {harness}`."
            ),
            false,
        )
    })
}

/// Whether `text` names the `ljos` server at all.
#[must_use]
pub(crate) fn names_server(text: &str) -> bool {
    parsed(text)
        .and_then(|t| t.get("mcp_servers")?.get("ljos").cloned())
        .is_some()
}

/// The table a header line names, with the spaces, quotes and trailing
/// comment TOML allows around it left out: `[ mcp_servers."ljos" ] # x`
/// names `[mcp_servers.ljos]`. Not a header, or an array of tables: None.
fn header_of(line: &str) -> Option<String> {
    let line = line.trim();
    if !line.starts_with('[') || line.starts_with("[[") {
        return None;
    }
    let close = line.find(']')?;
    let rest = line[close + 1..].trim();
    if !(rest.is_empty() || rest.starts_with('#')) {
        return None;
    }
    let inner = &line[1..close];
    // A quoted part holding a dot is one key, not a path, so it keeps its
    // quotes and names no table this edit looks for.
    let mut quote = None;
    let mut dotted = false;
    for c in inner.chars() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), c) if c == q => quote = None,
            (Some(_), '.') => dotted = true,
            _ => {}
        }
    }
    let name: String = inner
        .chars()
        .filter(|c| !c.is_whitespace() && (dotted || (*c != '"' && *c != '\'')))
        .collect();
    Some(format!("[{name}]"))
}

/// The line range `[start, end)` of the table whose header line is
/// `header`: the header itself up to the next header.
fn section(lines: &[&str], header: &str) -> Option<(usize, usize)> {
    let start = lines
        .iter()
        .position(|l| header_of(l).as_deref() == Some(header))?;
    let end = lines[start + 1..]
        .iter()
        .position(|l| l.trim_start().starts_with('['))
        .map_or(lines.len(), |i| start + 1 + i);
    Some((start, end))
}

/// `lines` joined with the line ending `like` uses.
fn joined(lines: &[String], like: &str) -> String {
    let eol = if like.contains("\r\n") { "\r\n" } else { "\n" };
    let mut text = lines.join(eol);
    if like.ends_with('\n') || like.is_empty() {
        text.push_str(eol);
    }
    text
}

/// `key` as TOML writes it: bare when it can be, quoted otherwise.
fn toml_key(key: &str) -> String {
    let bare = !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if bare {
        key.to_string()
    } else {
        toml::Value::String(key.to_string()).to_string()
    }
}

/// Whether every key `before` holds is in `after` unchanged. An array may
/// grow at its end.
fn kept(before: &toml::Table, after: &toml::Table) -> bool {
    fn walk(before: &toml::Value, after: &toml::Value) -> bool {
        match (before, after) {
            (toml::Value::Table(b), toml::Value::Table(a)) => {
                b.iter().all(|(k, v)| a.get(k).is_some_and(|w| walk(v, w)))
            }
            (toml::Value::Array(b), toml::Value::Array(a)) => {
                b.len() <= a.len() && b.iter().zip(a).all(|(v, w)| v == w)
            }
            (b, a) => b == a,
        }
    }
    walk(
        &toml::Value::Table(before.clone()),
        &toml::Value::Table(after.clone()),
    )
}

/// `text` with every key in `wanted` the server's environment lacks, or
/// `None` when it lacks none, names no server, or the edit would not parse.
/// An inline `env = { .. }` becomes an `[mcp_servers.ljos.env]` table that
/// keeps its keys.
#[must_use]
pub(crate) fn with_env(text: &str, wanted: &[(&'static str, String)]) -> Option<String> {
    let table = parsed(text)?;
    table.get("mcp_servers")?.get("ljos")?;
    let missing = missing_env(text, wanted);
    if missing.is_empty() {
        return None;
    }
    let add: Vec<String> = wanted
        .iter()
        .filter(|(key, _)| missing.contains(key))
        .map(|(key, value)| format!("{} = {}", toml_key(key), toml::Value::String(value.clone())))
        .collect();
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<String> = lines.iter().map(|l| (*l).to_string()).collect();
    if let Some((start, _)) = section(&lines, ENV_TABLE) {
        out.splice(start + 1..start + 1, add);
    } else {
        let (start, end) = section(&lines, SERVER_TABLE)?;
        let inline = (start + 1..end).find(|&i| {
            lines[i]
                .split_once('=')
                .is_some_and(|(k, _)| k.trim() == "env")
        });
        let mut body: Vec<String> = server_env(&table)
            .into_iter()
            .flat_map(|env| env.iter())
            .map(|(key, value)| format!("{} = {value}", toml_key(key)))
            .collect();
        body.extend(add);
        let mut block = vec![ENV_TABLE.to_string()];
        block.extend(body);
        let mut at = end;
        while at > start + 1 && lines[at - 1].trim().is_empty() {
            at -= 1;
        }
        if at == end && end < lines.len() {
            block.push(String::new());
        }
        out.splice(at..at, std::iter::once(String::new()).chain(block));
        if let Some(i) = inline {
            out.remove(i);
        }
    }
    let edited = joined(&out, text);
    let after = parsed(&edited)?;
    (missing_env(&edited, wanted).is_empty() && kept(&table, &after)).then_some(edited)
}

fn skill_paths(table: &toml::Table) -> Vec<String> {
    table
        .get("skills")
        .and_then(|s| s.get("paths"))
        .and_then(toml::Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

/// Whether the skills paths in `text` include `dir`, written either way.
#[must_use]
pub(crate) fn has_skill_path(text: &str, dir: &Path) -> bool {
    skill_paths(&parsed(text).unwrap_or_default())
        .iter()
        .any(|p| crate::expand(p) == dir)
}

/// `text` with `dir` among its skills paths, or `None` when it is there
/// already or the edit would not parse.
#[must_use]
pub(crate) fn with_skill_path(text: &str, dir: &Path) -> Option<String> {
    let table = parsed(text)?;
    if has_skill_path(text, dir) {
        return None;
    }
    if table
        .get("skills")
        .and_then(|s| s.get("paths"))
        .is_some_and(|p| !p.is_array())
    {
        return None;
    }
    let mut paths: Vec<toml::Value> = skill_paths(&table)
        .into_iter()
        .map(toml::Value::String)
        .collect();
    paths.push(toml::Value::String(dir.display().to_string()));
    let line = format!("paths = {}", toml::Value::Array(paths));
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<String> = lines.iter().map(|l| (*l).to_string()).collect();
    if let Some((start, end)) = section(&lines, "[skills]") {
        let at = (start + 1..end).find(|&i| {
            lines[i]
                .split_once('=')
                .is_some_and(|(k, _)| k.trim() == "paths")
        });
        match at {
            Some(i) if !lines[i].contains('[') || lines[i].trim_end().ends_with(']') => {
                out[i] = line;
            }
            Some(_) => return None,
            None => out.insert(start + 1, line),
        }
    } else if table.contains_key("skills") {
        return None;
    } else {
        if out.last().is_some_and(|l| !l.trim().is_empty()) {
            out.push(String::new());
        }
        out.push("[skills]".into());
        out.push(line);
    }
    let edited = joined(&out, text);
    let after = parsed(&edited)?;
    (has_skill_path(&edited, dir) && kept(&table, &after)).then_some(edited)
}

/// The onboard step that fills the server's environment and the skills
/// paths in the build harness's config at `config`.
#[must_use]
pub(crate) fn onboard_step(config: &Path, dry: bool) -> Step {
    let what = "grok config".to_string();
    let text = std::fs::read_to_string(config).unwrap_or_default();
    if !names_server(&text) {
        return Step {
            what,
            detail: format!("{} names no ljos server yet", config.display()),
            ok: true,
        };
    }
    let wanted = wanted_env();
    let missing: Vec<String> = missing_env(&text, &wanted)
        .into_iter()
        .map(String::from)
        .collect();
    let mut edited = with_env(&text, &wanted).unwrap_or_else(|| text.clone());
    let skills = wanted_skills();
    let add_skills = skills
        .as_deref()
        .filter(|dir| !has_skill_path(&edited, dir));
    if let Some(dir) = add_skills {
        if let Some(next) = with_skill_path(&edited, dir) {
            edited = next;
        }
    }
    // An edit the file's layout did not allow is said, not passed over.
    let mut refused = missing_env(&edited, &wanted);
    if skills
        .as_deref()
        .is_some_and(|dir| !has_skill_path(&edited, dir))
    {
        refused.push("[skills] paths");
    }
    if !refused.is_empty() {
        return Step {
            what,
            detail: format!(
                "{} is laid out in a way this edit does not handle, so add {} by hand",
                config.display(),
                refused.join(", ")
            ),
            ok: false,
        };
    }
    if edited == text {
        let file = config.display();
        let detail = match http_url(&text) {
            Some(url) => format!(
                "{file} names the ljos server at {}, and its skills paths are set",
                crate::tracker_attach::redact(&url)
            ),
            None => format!("the ljos server environment and skills paths in {file} are set"),
        };
        return Step {
            what,
            detail,
            ok: true,
        };
    }
    let mut said = Vec::new();
    if !missing.is_empty() {
        said.push(format!("server env {}", missing.join(", ")));
    }
    if let Some(dir) = add_skills {
        said.push(format!("skills path {}", dir.display()));
    }
    let said = said.join(" and ");
    if dry {
        return Step {
            what,
            detail: format!("would add {said} to {}", config.display()),
            ok: true,
        };
    }
    match crate::write_file(config, &edited) {
        Ok(()) => Step {
            what,
            detail: format!("added {said} to {}", config.display()),
            ok: true,
        },
        Err(e) => Step {
            what,
            detail: format!("{}: {e}", config.display()),
            ok: false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wanted() -> Vec<(&'static str, String)> {
        wanted_env_from(|key| match key {
            "XDG_RUNTIME_DIR" => Some("/run/user/7".into()),
            "VISSUE_ROOT" => Some("/v".into()),
            "PACKSET_URL" => Some(String::new()),
            _ => None,
        })
    }

    #[test]
    fn only_the_values_this_process_resolves_are_wanted() {
        let _env_read = crate::test_env_read_lock();
        assert_eq!(
            wanted(),
            [
                (
                    "XDG_RUNTIME_DIR",
                    "${XDG_RUNTIME_DIR:-/run/user/7}".to_string()
                ),
                ("VISSUE_ROOT", "${VISSUE_ROOT:-/v}".to_string()),
            ]
        );
    }

    #[test]
    fn the_shipped_inline_env_becomes_a_table_that_keeps_its_keys() {
        let _env_read = crate::test_env_read_lock();
        let text = "model = \"x\"\n\n[mcp_servers.ljos]\ncommand = \"ljos-mcp\"\nargs = []\nenabled = true\nenv = { XDG_RUNTIME_DIR = \"${XDG_RUNTIME_DIR}\" }\n\n[mcp_servers.other]\ncommand = \"o\"\n";
        let edited = with_env(text, &wanted()).unwrap();
        let table = parsed(&edited).unwrap();
        let env = server_env(&table).unwrap();
        assert_eq!(env["XDG_RUNTIME_DIR"].as_str(), Some("${XDG_RUNTIME_DIR}"));
        assert_eq!(env["VISSUE_ROOT"].as_str(), Some("${VISSUE_ROOT:-/v}"));
        assert_eq!(table["mcp_servers"]["other"]["command"].as_str(), Some("o"));
        assert_eq!(
            table["mcp_servers"]["ljos"]["enabled"].as_bool(),
            Some(true)
        );
        assert!(!edited.contains("env = {"), "{edited}");
        assert_eq!(with_env(&edited, &wanted()), None);
    }

    #[test]
    fn a_missing_key_joins_an_env_table_and_a_server_without_env_gets_one() {
        let _env_read = crate::test_env_read_lock();
        let text = "[mcp_servers.ljos]\ncommand = \"c\"\n\n[mcp_servers.ljos.env]\nVISSUE_ROOT = \"/mine\"\n";
        let edited = with_env(text, &wanted()).unwrap();
        let table = parsed(&edited).unwrap();
        let env = server_env(&table).unwrap();
        assert_eq!(env["VISSUE_ROOT"].as_str(), Some("/mine"));
        assert!(env.contains_key("XDG_RUNTIME_DIR"));
        let bare = "[mcp_servers.ljos]\ncommand = \"c\"\n";
        let edited = with_env(bare, &wanted()).unwrap();
        assert!(missing_env(&edited, &wanted()).is_empty(), "{edited}");
        assert_eq!(with_env("model = 1\n", &wanted()), None);
    }

    #[test]
    fn a_header_toml_allows_is_found_and_a_key_that_needs_quotes_keeps_them() {
        let _env_read = crate::test_env_read_lock();
        let text =
            "[ mcp_servers.\"ljos\" ] # mine\r\ncommand = \"c\"\r\nenv = { \"A.B\" = \"x\" }\r\n";
        let edited = with_env(text, &wanted()).unwrap();
        let table = parsed(&edited).unwrap();
        let env = server_env(&table).unwrap();
        assert_eq!(env["A.B"].as_str(), Some("x"), "{edited}");
        assert!(env.contains_key("VISSUE_ROOT"));
        assert!(!edited.replace("\r\n", "").contains('\n'), "{edited:?}");
        assert_eq!(
            header_of("[mcp_servers.\"ljos.env\"]").as_deref(),
            Some("[mcp_servers.\"ljos.env\"]")
        );
        assert_eq!(header_of("[[mcp_servers.ljos]]"), None);
    }

    #[test]
    fn a_layout_the_edit_cannot_follow_is_refused_not_rewritten() {
        let _env_read = crate::test_env_read_lock();
        let dotted = "mcp_servers.ljos.command = \"c\"\n";
        assert_eq!(with_env(dotted, &wanted()), None);
        assert!(!missing_env(dotted, &wanted()).is_empty());
        let scalar = "[skills]\npaths = \"/a\"\n";
        assert_eq!(with_skill_path(scalar, Path::new("/v/skills")), None);
        let spread = "[skills]\npaths = [\n  \"/a\",\n]\n";
        assert_eq!(with_skill_path(spread, Path::new("/v/skills")), None);
    }

    #[test]
    fn the_vault_skills_path_is_added_once() {
        let _env_read = crate::test_env_read_lock();
        let dir = Path::new("/v/skills");
        let text = "[mcp_servers.ljos]\ncommand = \"c\"\n";
        let edited = with_skill_path(text, dir).unwrap();
        assert!(has_skill_path(&edited, dir), "{edited}");
        assert_eq!(with_skill_path(&edited, dir), None);
        let listed = "[skills]\npaths = [\"/a\"]\n\n[x]\ny = 1\n";
        let edited = with_skill_path(listed, dir).unwrap();
        assert_eq!(
            skill_paths(&parsed(&edited).unwrap()),
            ["/a".to_string(), "/v/skills".to_string()]
        );
        assert_eq!(parsed(&edited).unwrap()["x"]["y"].as_integer(), Some(1));
    }

    #[test]
    fn a_server_reached_by_its_address_gets_no_environment() {
        let _env_read = crate::test_env_read_lock();
        let address = "http://127.0.0.1:8762/mcp";
        for text in [
            format!("[mcp_servers.ljos]\nurl = \"{address}\"\nenabled = true\n"),
            format!("mcp_servers.ljos.url = \"{address}\"\n"),
            format!("[mcp_servers.ljos]\ncommand = \"\"\nurl = \" {address} \"\n"),
        ] {
            assert_eq!(http_url(&text).as_deref(), Some(address), "{text}");
            assert!(missing_env(&text, &wanted()).is_empty(), "{text}");
            assert_eq!(with_env(&text, &wanted()), None, "{text}");
        }
        for text in [
            "[mcp_servers.ljos]\nurl = \"  \"\n".to_string(),
            "[mcp_servers.ljos]\ncommand = \"ljos-mcp\"\n".to_string(),
            format!("[mcp_servers.ljos]\ncommand = \"ljos-mcp\"\nurl = \"{address}\"\n"),
        ] {
            assert_eq!(http_url(&text), None, "{text}");
            assert_eq!(missing_env(&text, &wanted()).len(), 2, "{text}");
        }
    }

    #[test]
    fn the_doctor_names_the_address_without_a_password() {
        let _env_read = crate::test_env_read_lock();
        let text = "[mcp_servers.ljos]\nurl = \"http://me:pw@127.0.0.1:8762/mcp\"\n";
        let (said, ok) = env_state("grok", Path::new("/c/config.toml"), text).unwrap();
        assert!(ok);
        assert_eq!(
            said,
            "grok: /c/config.toml names the ljos server at http://127.0.0.1:8762/mcp, which has its own environment"
        );
    }
}
