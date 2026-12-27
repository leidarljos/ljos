//! Match each shell call to the conversation that started it. Keep word
//! fingerprints while the call runs, even when its shell replaces itself.
//!
//! A runner names the conversation in the environment of the shell it
//! starts, and a process below that shell is traced to it whatever its own
//! environment says. A command that replaces its shell can change its
//! own session id at the same time. The runner's hook sees the line
//! before the shell starts. It records the command fingerprints and the
//! hook's ancestors for a process below that same runner to match.
//!
//! A record is read and left in place, so every process of a call finds it
//! and a ballot still takes the record [`crate::subagent`] keeps for it.
//! When no record fits, or the records of two conversations do, the
//! environment decides. The files are not signed: they correct a mistake
//! and stop nobody who writes one.

use crate::proc_tree::{self, Proc};
use crate::subagent;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The longest line kept. A longer one carries the text of a file, and
/// every `ljos` under the runner would read it.
const LONGEST: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Line {
    session: String,
    /// The variable that names the conversation in the runner's shells.
    variable: String,
    /// The other session variables in the line, which it may set itself.
    named: BTreeSet<String>,
    /// Program first. A hook can see credentials in these words.
    commands: Vec<Vec<Word>>,
    /// When the hook started, as [`Proc::start`] counts. Nothing the call
    /// starts is older.
    since: u64,
    /// The hook's ancestors, nearest first, up to the runner.
    tree: Vec<Proc>,
}

fn dir() -> PathBuf {
    subagent::root().join("line")
}

fn path(dir: &Path, session: &str, call: &str) -> PathBuf {
    let session = subagent::token(session);
    dir.join(format!("{session}.{call}.json"))
}

/// The variable that names the conversation of `seen` in the shells of the
/// runner that calls this hook. The editor and the build harness stamp the
/// id the payload carries. The terminal harness gives a hook the variable
/// it gives a shell. The command harness stamps a thread and names the root
/// session in the payload, so nothing here says which thread a line is.
fn shell_variable(seen: &crate::HookCall) -> Option<&'static str> {
    const TERMINAL: &str = "CLAUDE_CODE_SESSION_ID";
    if seen.shape.is_cursor() || crate::build_harness_hook() {
        return Some("CURSOR_CONVERSATION_ID");
    }
    let stamped = std::env::var(TERMINAL).ok()?;
    (seen.session.as_deref() == Some(stamped.trim())).then_some(TERMINAL)
}

/// Keep the commands of `line`, which the conversation of `seen` is about
/// to run as the tool call `call`.
pub(crate) fn keep(seen: &crate::HookCall, call: &str, line: &str) {
    let (Some(session), Some(variable), Some(hook)) = (
        seen.session.as_deref(),
        shell_variable(seen),
        proc_tree::of(std::process::id()),
    ) else {
        return;
    };
    let dir = dir();
    // This drops the records of calls no hook has ended.
    recent(&dir);
    if line.len() > LONGEST {
        return;
    }
    let commands = fingerprints(line);
    if commands.is_empty() {
        return;
    }
    let named = line
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        // Any value does: only its length counts.
        .filter(|word| *word != variable && crate::runner_session_var(word, word))
        .map(str::to_string)
        .collect();
    let mut tree = proc_tree::ancestors();
    // Once the runner is gone, the terminal it ran in does not speak for
    // it: that started other runners too.
    if let Some(runner) = tree.iter().position(proc_tree::is_harness) {
        tree.truncate(runner + 1);
    }
    subagent::put(
        &path(&dir, session, call),
        &Line {
            session: session.to_string(),
            variable: variable.to_string(),
            named,
            commands,
            since: hook.start,
            tree,
        },
    );
}

/// Drop what [`keep`] left for the tool call `call`, which is over.
pub(crate) fn forget(session: &str, call: &str) {
    let _ = std::fs::remove_file(path(&dir(), session, call));
}

/// Read only records left for a call. Ignore links, temporary files and
/// future timestamps, and never remove an unrelated entry in this directory.
fn recent(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let file = path.file_name()?.to_str()?;
            let (session, call) = file.strip_suffix(".json")?.split_once('.')?;
            if session.is_empty()
                || call.is_empty()
                || subagent::token(session) != session
                || subagent::token(call) != call
                || !entry.file_type().ok()?.is_file()
            {
                return None;
            }
            let age = entry.metadata().ok()?.modified().ok()?.elapsed().ok()?;
            if age.as_millis() > u128::from(subagent::CALL_TTL_MS) {
                if crate::private_file::open_private_file(&path).is_some() {
                    let _ = std::fs::remove_file(path);
                }
                return None;
            }
            Some(path)
        })
        .collect()
}

fn kept(dir: &Path) -> Vec<Line> {
    recent(dir)
        .iter()
        .filter_map(|path| subagent::read_record(path))
        .collect()
}

/// The ids that stand in for those of this process's own environment, by
/// variable. No id stands for a variable the line set for itself.
type Ids = BTreeMap<String, Option<String>>;

/// The id under `key` for the conversation that ran this process, whose own
/// environment has `id` there.
pub(crate) fn id_under(key: &str, id: String) -> Option<String> {
    match ids().and_then(|ids| ids.get(key)) {
        Some(theirs) => theirs.clone(),
        None => Some(id),
    }
}

/// `env`, which names the conversation this process counts for, with the
/// ids of the conversation that ran it. A line can also take the id off.
pub(crate) fn speaking_in(mut env: Vec<(String, String)>) -> Vec<(String, String)> {
    if let Some(ids) = ids() {
        env.retain(|(key, _)| !ids.contains_key(key));
        env.extend(
            ids.iter()
                .filter_map(|(key, id)| Some((key.clone(), id.clone()?))),
        );
    }
    env
}

/// The ids of the conversation whose call runs this process, when a kept
/// line says so. Read once per process. Only the `ljos` program asks, and
/// not as the hook of a runner, whose payload names the conversation.
fn ids() -> Option<&'static Ids> {
    static FOUND: std::sync::OnceLock<Option<Ids>> = std::sync::OnceLock::new();
    FOUND
        .get_or_init(|| {
            let args = subagent::this_line()?;
            let reads_payload = args.first().is_some_and(|verb| verb == "hook")
                && !args.iter().any(|arg| arg.starts_with("--git-"));
            if reads_payload || !crate::runner_mark_set() {
                return None;
            }
            let kept = kept(&dir());
            if kept.is_empty() {
                return None;
            }
            let mut chain = vec![proc_tree::of(std::process::id())?];
            chain.extend(proc_tree::ancestors());
            named_by(&kept, &chain)
        })
        .as_ref()
}

/// The ids that `kept` gives the first process of `chain`, whose ancestors
/// follow it, nearest first.
fn named_by(kept: &[Line], chain: &[Proc]) -> Option<Ids> {
    let above = chain.get(1..)?;
    let kept: Vec<(&Line, &Proc)> = kept
        .iter()
        .filter_map(|line| Some((line, subagent::shared_runner(&line.tree, above)?)))
        .collect();
    // The nearest runner speaks for what it started, whether or not a hook
    // of its own left a record.
    let top = 1 + above.iter().position(|p| {
        kept.iter().any(|(_, runner)| runner.same(p))
            || p.comm == "node"
            || proc_tree::is_harness(p)
    })?;
    let runner = &chain[top];
    // git gives the shell of a hook its own environment.
    let git = chain[..top].iter().rposition(|p| p.comm == "git");
    let shell = (git.unwrap_or(0) + 1..top).find_map(|at| {
        let ids = proc_tree::is_shell(&chain[at]).then(|| ids_of(&chain[at]))?;
        (!ids.is_empty()).then_some((at, ids))
    });
    // The nearest shell that carries an id speaks for the command it runs.
    // Without one, the runner's shell has replaced itself, and what the
    // runner started is that command.
    let ran = &chain[shell.as_ref().map_or(top, |(at, _)| *at) - 1];
    let argv = proc_tree::argv(ran.pid)?;
    let waiting: Vec<&Line> = kept
        .iter()
        .filter(|(line, asked)| {
            asked.same(runner)
                && line.since <= ran.start
                && shell
                    .as_ref()
                    .is_none_or(|(_, ids)| ids.get(&line.variable) == Some(&line.session))
        })
        .map(|(line, _)| *line)
        .collect();
    let fit = fitting(&waiting, &argv);
    let line = fit.first()?;
    if fit
        .iter()
        .any(|other| other.session != line.session || other.variable != line.variable)
    {
        return None;
    }
    let mut ids = Ids::from([(line.variable.clone(), Some(line.session.clone()))]);
    let named: BTreeSet<&String> = fit.iter().flat_map(|line| &line.named).collect();
    if !named.is_empty() {
        // What the runner itself carries was there before the line.
        let carried = ids_of(runner);
        for key in named {
            ids.entry(key.clone())
                .or_insert_with(|| carried.get(key).cloned());
        }
    }
    Some(ids)
}

/// The conversation ids `p` was started with, by variable.
fn ids_of(p: &Proc) -> BTreeMap<String, String> {
    proc_tree::environ(p.pid)
        .unwrap_or_default()
        .into_iter()
        .filter(|(key, id)| {
            crate::runner_session_var(key, id) && crate::usable_session_id(id).is_some()
        })
        .map(|(key, id)| (key, id.trim().to_string()))
        .collect()
}

/// The lines of `waiting` with a command that runs as `argv`, by the
/// closest reading any of them allows: the same words, then words the shell
/// expands, then a program text that quotes the words for the call that
/// replaces it.
fn fitting<'a>(waiting: &[&'a Line], argv: &[String]) -> Vec<&'a Line> {
    type Reading<'cmd> = &'cmd dyn Fn(&[Word]) -> bool;

    let argv = &argv[crate::prefix_end(argv).0..];
    let as_script = |command: &[Word], word: fn(&Word, &str) -> bool| {
        // The kernel puts a script's interpreter before it, with one flag
        // at most.
        (0..3)
            .filter_map(|skip| argv.get(skip..))
            .any(|argv| runs_as(command, argv, word))
    };
    let readings: [Reading<'_>; 3] = [
        &|command| as_script(command, same_word),
        &|command| as_script(command, expands_to),
        &|command| command.iter().any(|text| quotes(text, argv)),
    ];
    readings
        .iter()
        .map(|reads| {
            let runs = |line: &&&Line| line.commands.iter().any(|command| reads(command));
            waiting.iter().filter(runs).copied().collect::<Vec<_>>()
        })
        .find(|fit| !fit.is_empty())
        .unwrap_or_default()
}

/// Whether `command` runs as `argv`, by `word` for each word. The program
/// is compared by its file name.
fn runs_as(command: &[Word], argv: &[String], word: fn(&Word, &str) -> bool) -> bool {
    let ([program, args @ ..], [ran, given @ ..]) = (command, argv) else {
        return false;
    };
    args.len() == given.len()
        && word(program, crate::base_name(ran))
        && args.iter().zip(given).all(|(w, a)| word(w, a))
}

/// `text` without its backslashes: whether one stays in double quotes
/// depends on the letter after it.
fn plain(text: &str) -> impl Iterator<Item = char> + '_ {
    text.chars().filter(|c| *c != '\\')
}

/// A shell may expand a suffix. For quoted program text, any string in
/// it may be the program name, so keep its basename fingerprint too.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Word {
    exact: String,
    prefix: Option<(usize, String)>,
    literals: Vec<(String, String)>,
}

fn digest(text: &str) -> String {
    subagent::fingerprint(&plain(text).collect::<String>())
}

fn fingerprints(line: &str) -> Vec<Vec<Word>> {
    crate::line_commands(line)
        .into_iter()
        .map(|command| {
            // The process table omits empty words.
            command
                .iter()
                .filter(|text| !text.is_empty())
                .enumerate()
                .map(|(index, text)| recorded_word(text, index == 0))
                .collect::<Vec<_>>()
        })
        .filter(|command| !command.is_empty())
        .collect()
}

fn recorded_word(text: &str, program: bool) -> Word {
    let written = if program {
        crate::base_name(text)
    } else {
        text
    };
    let opens: &[char] = if written.contains(char::is_whitespace) {
        &['$', '`']
    } else {
        &subagent::EXPANDS
    };
    let prefix = written.find(opens).map(|at| {
        let fixed = plain(&written[..at]).collect::<String>();
        (fixed.len(), subagent::fingerprint(&fixed))
    });
    let literals = strings_in(text)
        .iter()
        .map(|s| (digest(crate::base_name(s)), digest(s)))
        .collect();
    Word {
        exact: digest(written),
        prefix,
        literals,
    }
}

fn same_word(written: &Word, word: &str) -> bool {
    written.exact == digest(word)
}

fn expands_to(written: &Word, word: &str) -> bool {
    let Some((len, expected)) = &written.prefix else {
        return same_word(written, word);
    };
    plain(word)
        .collect::<String>()
        .get(..*len)
        .is_some_and(|prefix| subagent::fingerprint(prefix) == *expected)
}

/// A program alone is too common a string to identify a call.
fn quotes(text: &Word, argv: &[String]) -> bool {
    if argv.len() < 2 || text.literals.len() < argv.len() {
        return false;
    }
    let program = digest(crate::base_name(&argv[0]));
    let args: Vec<_> = argv[1..].iter().map(|arg| digest(arg)).collect();
    text.literals
        .windows(argv.len())
        .any(|group| group[0].0 == program && group[1..].iter().map(|(_, arg)| arg).eq(&args))
}

/// The strings `text` quotes, in order.
fn strings_in(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut open: Option<(char, String)> = None;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match &mut open {
            None if matches!(c, '"' | '\'') => open = Some((c, String::new())),
            None => {}
            Some((quote, string)) if c == *quote => {
                found.push(std::mem::take(string));
                open = None;
            }
            Some((_, string)) if c == '\\' => string.extend(chars.next()),
            Some((_, string)) => string.push(c),
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept_line(session: &str, line: &str) -> Line {
        Line {
            session: session.into(),
            variable: "CURSOR_CONVERSATION_ID".into(),
            named: BTreeSet::new(),
            commands: fingerprints(line),
            since: 0,
            tree: proc_tree::ancestors(),
        }
    }

    fn sessions<'a>(lines: &'a [Line], argv: &[&str]) -> Vec<&'a str> {
        let argv: Vec<String> = argv.iter().map(|word| (*word).to_string()).collect();
        let lines: Vec<&Line> = lines.iter().collect();
        fitting(&lines, &argv)
            .iter()
            .map(|line| line.session.as_str())
            .collect()
    }

    #[test]
    fn a_line_fits_the_process_that_runs_one_of_its_commands() {
        let _env_read = crate::test_env_read_lock();
        let python = "import os; os.execvpe(\"ljos\", [\"ljos\", \"seat\"], dict(os.environ))";
        let fit: &[(&str, &[&str])] = &[
            ("exec env ID=other ljos seat", &["ljos", "seat"]),
            ("ID=other /opt/bin/ljos seat", &["/opt/bin/ljos", "seat"]),
            (
                "cd x && exec env ID=other timeout 60 ljos seat",
                &["timeout", "60", "ljos", "seat"],
            ),
            ("exec ljos seat > out 2>&1 < in", &["ljos", "seat"]),
            ("exec sh -c 'ID=other ljos seat'", &["ljos", "seat"]),
            (
                "exec git commit -q -m \"a \\d b\"",
                &["git", "commit", "-q", "-m", "a \\d b"],
            ),
            (
                "ljos note $ID \"see $(date)\"",
                &["ljos", "note", "x-1", "see now"],
            ),
            (
                "exec ask-seat now",
                &["/bin/sh", "/opt/bin/ask-seat", "now"],
            ),
            (
                "exec ./ask.py now",
                &["/usr/bin/python3", "-u", "./ask.py", "now"],
            ),
            (
                &format!("exec python3 -c '{python}'"),
                &["python3", "-c", python],
            ),
            (&format!("exec python3 -c '{python}'"), &["ljos", "seat"]),
        ];
        for (line, argv) in fit {
            let lines = [kept_line("sess-aaaa", line)];
            assert_eq!(sessions(&lines, argv), ["sess-aaaa"], "{line}: {argv:?}");
        }
        let other: &[(&str, &[&str])] = &[
            ("ljos seat --json", &["ljos", "seat"]),
            ("ljos doctor", &["ljos", "seat"]),
            ("ljos note see-$ID", &["ljos", "note", "x-1"]),
            ("echo 'ljos seat'", &["ljos", "seat"]),
            (
                "python3 -c 'print({\"seat\": \"ljos\"})'",
                &["ljos", "seat"],
            ),
            ("python3 -c 'print([\"make\"])'", &["make"]),
            (
                "python3 -c 'e[1] = 2; ask(e)'",
                &["python3", "-c", "e[1] = 3; ask(e)"],
            ),
            ("exec python3 ask.py", &["ljos", "seat"]),
        ];
        for (line, argv) in other {
            let lines = [kept_line("sess-aaaa", line)];
            assert!(sessions(&lines, argv).is_empty(), "{line}: {argv:?}");
        }
    }

    #[test]
    fn the_closest_reading_decides_between_two_lines() {
        let _env_read = crate::test_env_read_lock();
        let lines = [
            kept_line("sess-aaaa", "python3 -c 'ask([1])'"),
            kept_line("sess-bbbb", "python3 -c 'ask([2])'"),
            kept_line("sess-cccc", "ljos note $ISSUE"),
            kept_line("sess-dddd", "ljos note x-1"),
        ];
        assert_eq!(
            sessions(&lines, &["python3", "-c", "ask([2])"]),
            ["sess-bbbb"]
        );
        assert_eq!(sessions(&lines, &["ljos", "note", "x-1"]), ["sess-dddd"]);
        assert_eq!(sessions(&lines, &["ljos", "note", "x-2"]), ["sess-cccc"]);
        let same = [
            kept_line("sess-aaaa", "ljos seat"),
            kept_line("sess-bbbb", "ljos seat"),
        ];
        assert_eq!(sessions(&same, &["ljos", "seat"]).len(), 2);
    }

    #[test]
    fn a_kept_line_omits_the_argument_text_and_ignores_unrelated_files() {
        use std::os::unix::fs::MetadataExt as _;

        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let line = kept_line("sess-aaaa", "ljos note demo-a private-sample");
        let file = path(dir.path(), "sess-aaaa", "call");
        subagent::put(&file, &line);
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(!text.contains("private-sample"));
        assert_eq!(std::fs::metadata(&file).unwrap().mode() & 0o777, 0o600);
        let other = dir.path().join("other.txt");
        crate::write_file(&other, &text).unwrap();
        let age = std::time::Duration::from_millis(subagent::CALL_TTL_MS + 60_000);
        std::fs::File::open(&other)
            .unwrap()
            .set_modified(std::time::SystemTime::now() - age)
            .unwrap();
        let large = path(dir.path(), "sess-aaaa", "large");
        crate::write_file(&large, format!("{text}{}", " ".repeat(1024 * 1024))).unwrap();
        assert_eq!(kept(dir.path()), [line]);
        assert_eq!(std::fs::read_to_string(&other).unwrap(), text);
        assert!(large.exists());
    }

    #[test]
    fn a_kept_line_stays_until_its_call_is_over_or_too_old() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let line = kept_line("sess-aaaa", "ljos seat");
        let file = path(dir.path(), "sess-aaaa", "toolu_a");
        subagent::put(&file, &line);
        crate::write_file(dir.path().join("sess-aaaa.toolu_b.json"), "{").unwrap();
        for _ in 0..2 {
            assert_eq!(kept(dir.path()), std::slice::from_ref(&line));
        }
        let old = std::time::Duration::from_millis(subagent::CALL_TTL_MS + 60_000);
        #[expect(clippy::disallowed_methods, reason = "sets a time on a scratch file")]
        std::fs::OpenOptions::new()
            .write(true)
            .open(&file)
            .and_then(|f| f.set_modified(std::time::SystemTime::now() - old))
            .unwrap();
        assert!(kept(dir.path()).is_empty());
        assert!(!file.exists());
        assert!(kept(&dir.path().join("none")).is_empty());
    }

    #[test]
    fn a_payload_names_its_conversation_under_the_variable_its_shells_carry() {
        let _env_read = crate::test_env_read_lock();
        let editor = r#"{"cursor_version":"1","hook_event_name":"preToolUse","conversation_id":"sess-aaaa"}"#;
        let command = r#"{"turn_id":"t","hook_event_name":"PreToolUse","session_id":"sess-aaaa"}"#;
        let variable = |payload| shell_variable(&crate::hook_call_as(payload, None));
        assert_eq!(variable(editor), Some("CURSOR_CONVERSATION_ID"));
        assert_eq!(variable(command), None);
    }
}
