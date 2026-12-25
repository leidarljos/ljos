//! The commands of each shell call a runner makes, kept while the call
//! runs, so a command counts for the conversation that ran it also when it
//! carries another conversation's id.
//!
//! A runner names the conversation in the environment of the shell it
//! starts, and a process below that shell is traced to it whatever its own
//! environment says. After `exec env CURSOR_CONVERSATION_ID=other ljos
//! seat` that shell is gone, and the process tree shows the other id alone.
//! The runner's hook saw the line before the shell started. It leaves the
//! commands of the line here with its own ancestors, and a `ljos` below the
//! same runner looks for the one it runs under.
//!
//! A record is read and left in place, so every process of a call finds it
//! and a ballot still takes the record [`crate::subagent`] keeps for it.
//! When no record fits, or the records of two conversations do, the
//! environment decides. The files are not signed: they correct a mistake
//! and stop nobody who writes one.

use crate::proc_tree::{self, Proc};
use crate::subagent;
use std::path::{Path, PathBuf};

/// The longest line kept. A longer one carries the text of a file, and
/// every `ljos` under the runner would read it.
const LONGEST: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Line {
    session: String,
    /// The variable that names the conversation in the runner's shells.
    variable: String,
    /// The words of each command, program first.
    commands: Vec<Vec<String>>,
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
    let mut commands = crate::line_commands(line);
    for command in &mut commands {
        // [`proc_tree::argv`] has no empty words either.
        command.retain(|word| !word.is_empty());
    }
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

/// The records under `dir` no older than a shell call can run. An older
/// one is dropped.
fn recent(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| {
            let written = entry.metadata().and_then(|m| m.modified());
            let age = written.map(|at| at.elapsed().unwrap_or_default());
            let old = age.is_ok_and(|age| age.as_millis() > u128::from(subagent::CALL_TTL_MS));
            if old {
                let _ = std::fs::remove_file(entry.path());
            }
            !old
        })
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "json"))
        .collect()
}

fn kept(dir: &Path) -> Vec<Line> {
    recent(dir)
        .iter()
        .filter_map(|path| serde_json::from_slice(&std::fs::read(path).ok()?).ok())
        .collect()
}

/// `id`, which this process's environment has under `key`, or the id of the
/// conversation that ran it when a kept line names that one under `key`.
pub(crate) fn id_under(key: &str, id: String) -> String {
    match conversation() {
        Some((variable, session)) if variable == key => session.clone(),
        _ => id,
    }
}

/// `env`, which names the conversation this process counts for, with the
/// one a kept line names in its place. A line can also take the id off.
pub(crate) fn speaking_in(mut env: Vec<(String, String)>) -> Vec<(String, String)> {
    if let Some((variable, session)) = conversation() {
        env.retain(|(key, _)| key != variable);
        env.push((variable.clone(), session.clone()));
    }
    env
}

/// The variable and the id of the conversation whose call runs this
/// process, when a kept line says so. Read once per process. Only the
/// `ljos` program asks, and not as the hook of a runner, whose payload
/// names the conversation.
fn conversation() -> Option<&'static (String, String)> {
    static FOUND: std::sync::OnceLock<Option<(String, String)>> = std::sync::OnceLock::new();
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

/// The conversation that `kept` names for the first process of `chain`,
/// whose ancestors follow it, nearest first.
fn named_by(kept: &[Line], chain: &[Proc]) -> Option<(String, String)> {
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
        .filter(|(line, runner)| {
            runner.same(&chain[top])
                && line.since <= ran.start
                && shell.as_ref().is_none_or(|(_, ids)| {
                    ids.iter()
                        .any(|(key, id)| *key == line.variable && *id == line.session)
                })
        })
        .map(|(line, _)| *line)
        .collect();
    let fit = fitting(&waiting, &argv);
    let line = fit.first()?;
    fit.iter()
        .all(|other| other.session == line.session)
        .then(|| (line.variable.clone(), line.session.clone()))
}

/// The conversation ids a shell was started with.
fn ids_of(shell: &Proc) -> Vec<(String, String)> {
    proc_tree::environ(shell.pid)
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
    let argv = &argv[crate::prefix_end(argv).0..];
    let as_script = |command: &[String], word: fn(&str, &str) -> bool| {
        // The kernel puts a script's interpreter before it, with one flag
        // at most.
        (0..3)
            .filter_map(|skip| argv.get(skip..))
            .any(|argv| runs_as(command, argv, word))
    };
    let readings: [&dyn Fn(&[String]) -> bool; 3] = [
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
fn runs_as(command: &[String], argv: &[String], word: fn(&str, &str) -> bool) -> bool {
    let ([program, args @ ..], [ran, given @ ..]) = (command, argv) else {
        return false;
    };
    args.len() == given.len()
        && word(crate::base_name(program), crate::base_name(ran))
        && args.iter().zip(given).all(|(w, a)| word(w, a))
}

/// `text` without its backslashes: whether one stays in double quotes
/// depends on the letter after it.
fn plain(text: &str) -> impl Iterator<Item = char> + '_ {
    text.chars().filter(|c| *c != '\\')
}

fn same_word(written: &str, word: &str) -> bool {
    plain(written).eq(plain(word))
}

/// Whether the shell can expand `written` to `word`. What stands before
/// the first expansion stays as it is.
fn expands_to(written: &str, word: &str) -> bool {
    // Quotes keep a blank inside a word, and no glob or tilde opens there.
    let opens: &[char] = if written.contains(char::is_whitespace) {
        &['$', '`']
    } else {
        &subagent::EXPANDS
    };
    let Some(at) = written.find(opens) else {
        return same_word(written, word);
    };
    let mut word = plain(word);
    plain(&written[..at]).all(|c| word.next() == Some(c))
}

/// Whether the program `text` has the words of `argv` as strings in a row,
/// as `os.execvp("ljos", ["ljos", "seat"])` does. A program alone is too
/// common a string to tell.
fn quotes(text: &str, argv: &[String]) -> bool {
    argv.len() > 1
        && strings_in(text)
            .windows(argv.len())
            .any(|strings| runs_as(strings, argv, same_word))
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
            commands: crate::line_commands(line),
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
    fn a_kept_line_stays_until_its_call_is_over_or_too_old() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let line = kept_line("sess-aaaa", "ljos seat");
        let file = path(dir.path(), "sess-aaaa", "toolu_a");
        subagent::put(&file, &line);
        crate::write_file(dir.path().join("sess-aaaa.toolu_b.json"), "{").unwrap();
        for _ in 0..2 {
            assert_eq!(kept(dir.path()), [line.clone()]);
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
