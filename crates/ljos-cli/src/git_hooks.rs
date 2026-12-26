//! Global git hooks that book a commit when the runner has no prompt hook.
//!
//! When `core.hooksPath` is unset, `install` writes a stub for every
//! standard git hook and points the global config at ljos's directory. The
//! stub calls `ljos git-hook <name>`, then runs the repository's
//! `.git/hooks/<name>` or the previous path an older install recorded, with
//! the same arguments. `post-rewrite` copies stdin first, so `ljos git-hook`
//! and the chained hook both see the old and new shas.
//!
//! When `core.hooksPath` already names a directory, install leaves that
//! setting alone and adds a delimited block to each active hook there
//! (`pre-commit`, `post-commit`, `pre-push`, `post-rewrite`), removing any
//! leftover blocks from inactive hooks. `pre-commit`, `pre-push`, and
//! `post-rewrite` run their block before the user's commands; `pre-push` and
//! `post-rewrite` restore stdin and unlink their temporary copy. A missing
//! active hook file is created executable. Text that was already in the file
//! is kept. Uninstall removes only that block, and deletes a file that held
//! nothing else.
//!
//! `post-commit` and `post-rewrite` book the commit.
//! A booking error leaves the hook successful.
//! `pre-commit` returns success.
//! Under a runner, `judge_line` labels a hold-record write.
//! It also labels a protected-branch push while the ticket still awaits a settled consensus.
//! The labeled command runs.
//! `git commit`, `merge`, `rebase`, `cherry-pick`, `revert`, `am`, `pull`, and a topic `push` stay outside that label.
//! One active seat settles a protected push only on a go.
//! `revise`, `reject` and `block` leave that push unsettled.
//! With two or more names, or an empty roster, the push warns until the names reach a settled consensus.
//! The default `quorum` is 2.
//! A user or seat layer can set another number.
//! A repository layer can raise it.
//! `pre-push` returns an error when the ref list or a commit cannot be read.
//! `git push` aborts when that hook exits non-zero.
//! A machine mark on a commit message is printed with `the push runs`, and the push runs.
//! A `Tests` paragraph is a different line.
//! `pre-push` copies stdin like `post-rewrite`.
//!
//! `pre-commit install` follows `core.hooksPath` and would replace stubs
//! ljos owns. Install the framework into the repository, then let the stub
//! chain to it:
//!
//! ```text
//! dir=$(git rev-parse --git-dir)
//! git config --local core.hooksPath "$dir/hooks"
//! pre-commit install
//! git config --local --unset core.hooksPath
//! ```
//!
//! A commit is booked only when a seat resolves from `LJOS_SEAT`, then an
//! agy or opencode conversation id. A conversation id does not name a seat.
//! The process tree is not a seat.
//! The holder is `SEAT@TAG`, the same name `ljos claim` uses. Paths in
//! `[git_hooks] skip` of `ljos.toml`, plus `/tmp`, `/var/tmp`, `/dev/shm`,
//! the tracker, `CLAIMDAG_DIR` and the deedar store, are not booked.
//! Booking writes one `note:` line to the book log; it cites no deed and
//! takes no claim. An amend or a rebase notes the new sha.

use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{anyhow, bail, Context, Result};

/// Every hook git looks up by name. A global `core.hooksPath` hides the
/// repository's copy of each of these, so the stub has to exist for each.
pub(crate) const HOOK_NAMES: &[&str] = &[
    "applypatch-msg",
    "pre-applypatch",
    "post-applypatch",
    "pre-commit",
    "pre-merge-commit",
    "prepare-commit-msg",
    "commit-msg",
    "post-commit",
    "pre-rebase",
    "post-checkout",
    "post-merge",
    "pre-push",
    "pre-receive",
    "update",
    "proc-receive",
    "post-receive",
    "post-update",
    "reference-transaction",
    "push-to-checkout",
    "pre-auto-gc",
    "post-rewrite",
    "sendemail-validate",
    "fsmonitor-watchman",
    "p4-changelist",
    "p4-prepare-changelist",
    "p4-post-changelist",
    "p4-pre-submit",
    "post-index-change",
];

/// Hooks that `ljos git-hook` acts on. When `core.hooksPath` belongs to the
/// user, only these hooks need a chained block.
const ACTIVE_HOOK_NAMES: &[&str] = &["pre-commit", "post-commit", "pre-push", "post-rewrite"];

fn books_commit(name: &str) -> bool {
    matches!(name, "post-commit" | "post-rewrite")
}

fn gates_git(name: &str) -> bool {
    matches!(name, "pre-commit" | "pre-push")
}

fn prepends_block(name: &str) -> bool {
    gates_git(name) || name == "post-rewrite"
}

/// Whether `ljos git-hook NAME` does anything for `name`.
///
/// Install writes a block into every hook of [`HOOK_NAMES`], and git runs
/// several of them more than once for one commit. A name this returns
/// `false` for exits before the seat, the note queue or the pack is read.
#[must_use]
pub fn acts_on(name: &str) -> bool {
    let name = name.trim();
    books_commit(name) || gates_git(name)
}

/// Whether `name` is a hook install writes and ljos does nothing for.
#[must_use]
pub fn idle(name: &str) -> bool {
    HOOK_NAMES.contains(&name.trim()) && !acts_on(name)
}

/// `install`, `uninstall`, or `status`.
///
/// # Errors
///
/// `action` is not one of those, or git cannot record `core.hooksPath`.
pub fn run(action: &str) -> Result<()> {
    match action {
        "install" => {
            let dir = install()?;
            tell!("installed {}", dir.display());
            Ok(())
        }
        "install-repo-push" => {
            let path = install_repo_push()?;
            tell!("installed {}", path.display());
            Ok(())
        }
        "uninstall" => {
            uninstall()?;
            tell!("uninstalled");
            Ok(())
        }
        "status" => {
            tell_raw!("{}", status());
            Ok(())
        }
        other => {
            bail!("git-hooks: {other} is not install, install-repo-push, uninstall, or status")
        }
    }
}

/// Install the hooks `ljos doctor` checks.
///
/// An unset `core.hooksPath` is pointed at ljos's hook directory. A path
/// that already names a directory is left alone, and each hook there gains
/// a block that calls `ljos git-hook`.
///
/// # Errors
///
/// The directory cannot be written, or `git config` fails.
pub fn install() -> Result<PathBuf> {
    install_at(&hooks_dir(), &[])
}

/// [`install`] into `dir`, with `git_env` on the child `git config`.
///
/// An empty `git_env` leaves that child with this process's environment.
/// `GIT_CONFIG_GLOBAL` and `HOME` belong here when the caller is keeping
/// the login config untouched.
///
/// # Errors
///
/// The directory cannot be written, or `git config` fails.
pub(crate) fn install_at(dir: &Path, git_env: &[(&str, &str)]) -> Result<PathBuf> {
    let current = global_hooks_path(git_env);
    if let Some(path) = nonempty(current.as_deref()) {
        if !same_dir(Path::new(path), dir) {
            chain_user_hooks(Path::new(path))?;
            return Ok(PathBuf::from(path));
        }
    }
    write_owned_hooks(dir)?;
    if nonempty(current.as_deref()).is_none() {
        let _ = fs::remove_file(dir.join("previous-hooks-path"));
        set_global_hooks_path(dir, git_env)?;
    }
    Ok(dir.to_path_buf())
}

/// Remove ljos from the hooks git runs.
///
/// A directory ljos does not own loses only the ljos block. A file that
/// held nothing else is deleted. When ljos owns `core.hooksPath`, the
/// previous path is restored and the stubs are removed.
///
/// # Errors
///
/// `git config` cannot restore or unset the path, or a hook file cannot
/// be rewritten.
pub fn uninstall() -> Result<()> {
    let dir = hooks_dir();
    let current = global_hooks_path(&[]);
    match nonempty(current.as_deref()) {
        Some(path) if same_dir(Path::new(path), &dir) => {
            let previous = fs::read_to_string(dir.join("previous-hooks-path"))
                .ok()
                .map(|text| text.trim().to_string())
                .filter(|text| !text.is_empty());
            if let Some(prev) = previous {
                set_global_hooks_path(Path::new(&prev), &[])?;
            } else {
                unset_global_hooks_path(&[])?;
            }
            remove_owned_hooks(&dir)?;
        }
        Some(path) => strip_user_hooks(Path::new(path))?,
        None => remove_owned_hooks(&dir)?,
    }
    Ok(())
}

/// Where the hooks are, and what `core.hooksPath` says.
#[must_use]
pub fn status() -> String {
    let dir = hooks_dir();
    let configured_path = global_hooks_path(&[]);
    let configured = configured_path.clone().unwrap_or_else(|| "(unset)".into());
    let present = nonempty(configured_path.as_deref())
        .is_some_and(|path| hooks_present(Path::new(path), &dir));
    let stale = nonempty(configured_path.as_deref())
        .filter(|_| present)
        .and_then(|path| stale_note(Path::new(path), &dir));
    let hooks = if present {
        configured.clone()
    } else if owned_installed(&dir) {
        dir.display().to_string()
    } else {
        "not installed".into()
    };
    let reach = if present && stale.is_none() {
        "ljos hooks run".to_string()
    } else if let Some(note) = stale {
        format!("ljos hooks run, but {note}; {HOOKS_FIX}")
    } else {
        format!("ljos hooks do not run; {HOOKS_FIX}")
    };
    format!("hooks: {hooks}\ncore.hooksPath: {configured}\n{reach}\n")
}

/// The start of the doctor's `git hooks` state when `core.hooksPath` is
/// unset. That row is `info`: a seat that has not onboarded books no
/// commits, and nothing else is wrong.
pub const HOOKS_UNSET: &str = "core.hooksPath is unset";

/// The one command that installs the hooks doctor checks.
pub const HOOKS_FIX: &str = "ljos git-hooks install";

/// The doctor's `git hooks` row. It passes when `ljos git-hook` runs from
/// the directory `core.hooksPath` names: ljos's own stubs, or a block in
/// each hook of a directory the user already set. The `pre-commit` and
/// `pre-push` there must carry this build's block, so that a refusal
/// fails the hook; the other hooks only book. It does not ask to take
/// that path over. An env file that sets `LJOS_GIT_HOOKS` to another
/// directory fails the row.
#[must_use]
pub fn doctor_row() -> crate::Habitat {
    let dir = hooks_dir();
    let (ok, state) = doctor_state(&dir, global_hooks_path(&[]).as_deref(), &config_ljos_dir());
    crate::Habitat {
        name: "git hooks",
        state,
        ok,
    }
}

/// [`doctor_row`] for a chosen hooks directory, the global `core.hooksPath`,
/// and the config directory that holds env files.
#[must_use]
pub fn doctor_state(dir: &Path, configured: Option<&str>, config_dir: &Path) -> (bool, String) {
    let (mut ok, mut state) = hooks_state(dir, configured);
    if let Some(drift) = env_hooks_drift(config_dir, dir) {
        ok = false;
        // A mismatch is a failed row. The unset-path prefix would keep it `info`.
        state = if state.starts_with(HOOKS_UNSET) {
            drift
        } else {
            format!("{state}; {drift}")
        };
    }
    (ok, state)
}

/// An env file under `config_dir` that sets `LJOS_GIT_HOOKS` to a directory
/// other than `onboard_dir`. The expression [`HOOKS_ENV_LINE`] writes is the
/// same directory and is not a mismatch. `None` when every assignment agrees.
#[must_use]
pub fn env_hooks_drift(config_dir: &Path, onboard_dir: &Path) -> Option<String> {
    let mut files = Vec::new();
    for name in ["env.sh", "env"] {
        let path = config_dir.join(name);
        if path.is_file() {
            files.push(path);
        }
    }
    if let Ok(entries) = fs::read_dir(config_dir) {
        let mut more: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("env"))
            .collect();
        more.sort();
        files.extend(more);
    }
    let ours = onboard_dir.display().to_string();
    for path in files {
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        for line in text.lines() {
            let Some(value) = hooks_assignment(line) else {
                continue;
            };
            if assignment_agrees(&value, onboard_dir) {
                continue;
            }
            return Some(format!(
                "{} sets LJOS_GIT_HOOKS to {value}, not {ours}, the hooks `ljos onboard` installs",
                path.display()
            ));
        }
    }
    None
}

fn hooks_assignment(line: &str) -> Option<String> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let rest = line.strip_prefix("export ").unwrap_or(line).trim();
    let rest = rest.strip_prefix("LJOS_GIT_HOOKS=")?;
    let value = unquote_assignment(rest.trim());
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

fn unquote_assignment(value: &str) -> String {
    let value = value.trim();
    if let Some(inner) = value
        .strip_prefix('"')
        .and_then(|text| text.strip_suffix('"'))
    {
        return inner.to_string();
    }
    if let Some(inner) = value
        .strip_prefix('\'')
        .and_then(|text| text.strip_suffix('\''))
    {
        return inner.to_string();
    }
    value.split_whitespace().next().unwrap_or("").to_string()
}

fn assignment_agrees(value: &str, onboard: &Path) -> bool {
    if value.contains("${XDG_DATA_HOME:-$HOME/.local/share}/ljos/git-hooks") {
        return true;
    }
    if value.contains('$') || value.contains('`') {
        return false;
    }
    same_dir(Path::new(value), onboard)
}

fn config_ljos_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|value| !value.is_empty())
                .map(|home| PathBuf::from(home).join(".config"))
        })
        .unwrap_or_else(|| PathBuf::from(".config"));
    base.join("ljos")
}

/// The `LJOS_GIT_HOOKS` line `ljos onboard` writes into a shell runner's
/// env file. It names the same directory [`install`] writes.
pub const HOOKS_ENV_LINE: &str = "\
# Git hooks directory. `ljos git-hooks install` writes the stubs here.\n\
export LJOS_GIT_HOOKS=\"${LJOS_GIT_HOOKS:-${XDG_DATA_HOME:-$HOME/.local/share}/ljos/git-hooks}\"";

/// [`doctor_row`]'s verdict for the onboard hooks at `ours` and the global
/// `core.hooksPath` git reports.
#[must_use]
pub fn hooks_state(ours: &Path, configured: Option<&str>) -> (bool, String) {
    let Some(path) = nonempty(configured) else {
        return (
            false,
            format!("{HOOKS_UNSET} and a commit is not written on the open ticket, so run `{HOOKS_FIX}`."),
        );
    };
    let dir = Path::new(path);
    if hooks_reachable(dir, ours) {
        let state = if same_dir(dir, ours) {
            format!("core.hooksPath is {path}; commits are booked")
        } else {
            format!("core.hooksPath is {path}; ljos git-hook runs from those hooks")
        };
        return (true, state);
    }
    let stale = if hooks_present(dir, ours) {
        stale_note(dir, ours)
    } else {
        None
    };
    let state = if let Some(note) = stale {
        format!("core.hooksPath is {path}, but {note}, so run `{HOOKS_FIX}`.")
    } else if same_dir(dir, ours) {
        format!("core.hooksPath is {path}, but some hook stubs are missing there, so run `{HOOKS_FIX}`.")
    } else {
        format!("core.hooksPath is {path}, and ljos is not chained there, so run `{HOOKS_FIX}`.")
    };
    (false, state)
}

fn hooks_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("LJOS_GIT_HOOKS").filter(|value| !value.is_empty()) {
        return PathBuf::from(dir);
    }
    data_home().join("ljos").join("git-hooks")
}

pub(crate) fn onboard_hooks_dir() -> PathBuf {
    hooks_dir()
}

pub(crate) fn onboard_hook_paths(dir: &Path) -> Vec<PathBuf> {
    HOOK_NAMES.iter().map(|name| dir.join(name)).collect()
}

pub(crate) fn configured_hooks_path(git_env: &[(&str, &str)]) -> Option<PathBuf> {
    let configured = global_hooks_path(git_env);
    nonempty(configured.as_deref()).map(PathBuf::from)
}

pub(crate) fn onboarding_installed() -> bool {
    let dir = hooks_dir();
    let configured = global_hooks_path(&[]);
    match nonempty(configured.as_deref()) {
        Some(path) if same_dir(Path::new(path), &dir) => owned_installed(&dir),
        Some(path) => hooks_present(Path::new(path), &dir),
        None => owned_installed(&dir),
    }
}

fn data_home() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_DATA_HOME").filter(|value| !value.is_empty()) {
        return PathBuf::from(dir);
    }
    std::env::var_os("HOME")
        .filter(|value| !value.is_empty())
        .map(|home| PathBuf::from(home).join(".local").join("share"))
        .unwrap_or_else(|| PathBuf::from("."))
}

const BLOCK_BEGIN: &str = "# ljos:begin git-hook";
const BLOCK_END: &str = "# ljos:end git-hook";

fn nonempty(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|path| !path.is_empty())
}

fn ljos_executable() -> String {
    std::env::current_exe()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|_| "ljos".to_string())
}

/// The block installed in a hook. `post-commit` and `post-rewrite` book
/// through `ljos git-hook`, and the `pre-commit` and `pre-push` blocks
/// fail the hook when it refuses. The absolute path is the fallback when
/// `ljos` is not on `PATH`; a `pre-commit` or `pre-push` with neither
/// runs nothing. `post-rewrite` and `pre-push` copy stdin when the caller
/// has not, so this block and a chained hook can both read the shas and
/// refs.
fn hook_block(name: &str) -> String {
    hook_block_for(name, &shell_quote(&ljos_executable()))
}

/// [`hook_block`] with `bin`, already quoted, as the fallback binary.
fn hook_block_for(name: &str, bin: &str) -> String {
    let (otherwise, fail) = if gates_git(name) {
        (format!("elif [ -x {bin} ]; then"), "exit 1")
    } else {
        ("else".to_string(), "true")
    };
    if name == "pre-push" {
        // Opening stdin twice gives the guard and the user hook independent offsets.
        return format!(
            r#"{BLOCK_BEGIN}
_ljos_in=$(mktemp) || {{ echo "pre-push: no temporary file can be made; nothing was pushed." >&2; exit 1; }}
trap 'rm -f -- "$_ljos_in"' 0
trap 'exit 1' HUP INT TERM
cat > "$_ljos_in" || exit 1
exec < "$_ljos_in" || exit 1
if command -v ljos >/dev/null 2>&1; then
    ljos git-hook pre-push "$@" < "$_ljos_in" >&2 || exit 1
{otherwise}
    {bin} git-hook pre-push "$@" < "$_ljos_in" >&2 || exit 1
fi
rm -f -- "$_ljos_in" || exit 1
trap - 0 HUP INT TERM
unset _ljos_in
{BLOCK_END}
"#
        );
    }
    if name == "post-rewrite" {
        return format!(
            "{BLOCK_BEGIN}\n\
             _ljos_own=0\n\
             if [ -z \"${{_ljos_in:-}}\" ]; then\n\
             \t_ljos_in=$(mktemp 2>/dev/null || true)\n\
             \tif [ -n \"$_ljos_in\" ]; then\n\
             \t\t_ljos_own=1\n\
             \t\ttrap 'rm -f -- \"$_ljos_in\"' 0\n\
             \t\tcat > \"$_ljos_in\" || true\n\
             \t\texec < \"$_ljos_in\" || true\n\
             \tfi\n\
             fi\n\
             if command -v ljos >/dev/null 2>&1; then\n\
             \tif [ -n \"${{_ljos_in:-}}\" ]; then\n\
             \t\tljos git-hook {name} \"$@\" < \"$_ljos_in\" >&2 || {fail}\n\
             \telse\n\
             \t\tljos git-hook {name} \"$@\" >&2 || {fail}\n\
             \tfi\n\
             {otherwise}\n\
             \tif [ -n \"${{_ljos_in:-}}\" ]; then\n\
             \t\t{bin} git-hook {name} \"$@\" < \"$_ljos_in\" >&2 || {fail}\n\
             \telse\n\
             \t\t{bin} git-hook {name} \"$@\" >&2 || {fail}\n\
             \tfi\n\
             fi\n\
             if [ \"$_ljos_own\" = 1 ]; then\n\
             \trm -f -- \"$_ljos_in\" || true\n\
             \ttrap - 0\n\
             \tunset _ljos_in\n\
             fi\n\
             unset _ljos_own\n\
             {BLOCK_END}\n"
        );
    }
    format!(
        "{BLOCK_BEGIN}\n\
         if command -v ljos >/dev/null 2>&1; then\n\
         \tljos git-hook {name} \"$@\" >&2 || {fail}\n\
         {otherwise}\n\
         \t{bin} git-hook {name} \"$@\" >&2 || {fail}\n\
         fi\n\
         {BLOCK_END}\n"
    )
}

fn has_block(text: &str, name: &str) -> bool {
    text.contains(&hook_block(name))
}

/// Git falls back to sh for executable text without a shebang. When a
/// hook names an interpreter, the inserted block needs shell syntax.
fn shell_hook(text: &str) -> bool {
    if text.contains('\0') {
        return false;
    }
    let Some(line) = text.lines().next().and_then(|line| line.strip_prefix("#!")) else {
        return true;
    };
    let mut args = line.split_ascii_whitespace();
    let mut interpreter = args.next().unwrap_or("").rsplit('/').next();
    if interpreter == Some("env") {
        let mut command = args.next();
        if matches!(command, Some("-S" | "--")) {
            command = args.next();
        }
        interpreter = command.and_then(|word| word.rsplit('/').next());
    }
    matches!(
        interpreter,
        Some("sh" | "bash" | "dash" | "ash" | "ksh" | "mksh" | "zsh")
    )
}

/// Whether `text` holds the block this build writes for `name`, whatever
/// binary it falls back to. Another `ljos` on the box wrote a different
/// path into the same block. A block from an older build, such as one
/// whose gated call ends in `|| true`, does not count.
fn carries_block(text: &str, name: &str) -> bool {
    if gates_git(name) && !shell_hook(text) {
        return false;
    }
    // A path cannot hold NUL, so it marks where the fallback goes.
    let template = hook_block_for(name, "\0");
    let mut parts = template.split('\0');
    let (Some(head), Some(next)) = (parts.next(), parts.next()) else {
        return text.contains(&template);
    };
    text.match_indices(head).any(|(at, _)| {
        if gates_git(name)
            && text[..at].lines().any(|line| {
                let line = line.trim_start();
                !line.is_empty() && !line.starts_with('#')
            })
        {
            return false;
        }
        let rest = &text[at + head.len()..];
        let line = rest.find('\n').unwrap_or(rest.len());
        rest.match_indices(next)
            .take_while(|(end, _)| *end <= line)
            .any(|(end, _)| rest.starts_with(&template.replace('\0', &rest[..end])[head.len()..]))
    })
}

fn strip_block(text: &str) -> String {
    let Some(start) = text.find(BLOCK_BEGIN) else {
        return text.to_string();
    };
    let Some(rel) = text[start..].find(BLOCK_END) else {
        return text.to_string();
    };
    let mut end = start + rel + BLOCK_END.len();
    if text[end..].starts_with('\n') {
        end += 1;
    }
    let mut out = String::new();
    out.push_str(&text[..start]);
    out.push_str(&text[end..]);
    out
}

fn strip_all(text: &str) -> String {
    let mut out = text.to_string();
    loop {
        let next = strip_block(&out);
        if next == out {
            return out;
        }
        out = next;
    }
}

fn merge_block(text: &str, name: &str) -> String {
    if !prepends_block(name) && has_block(text, name) {
        return text.to_string();
    }
    let stripped = strip_all(text);
    let block = hook_block(name);
    if stripped.trim().is_empty() {
        return format!("#!/bin/sh\n{block}");
    }
    if prepends_block(name) {
        if stripped.starts_with("#!") {
            if let Some((shebang, body)) = stripped.split_once('\n') {
                return format!("{shebang}\n{block}{body}");
            }
            return format!("{stripped}\n{block}");
        }
        return format!("{block}{stripped}");
    }
    if stripped.ends_with('\n') {
        format!("{stripped}{block}")
    } else {
        format!("{stripped}\n{block}")
    }
}

fn block_only(text: &str) -> bool {
    matches!(text.trim(), "" | "#!/bin/sh")
}

fn hook_calls_ljos(text: &str, name: &str) -> bool {
    text.contains(&format!("ljos git-hook {name} "))
}

fn is_executable(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path)
            .map(|meta| meta.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        path.is_file()
    }
}

/// The mode a chained hook is published with. Git runs only an executable
/// hook, so one with no execute bit gains one for its owner and for each
/// class that can read it, and nothing else. A hook that has one keeps
/// its mode.
fn chained_mode(mode: u32) -> u32 {
    let mode = mode & 0o777;
    if mode & 0o111 != 0 {
        mode
    } else {
        mode | ((mode & 0o444) >> 2) | 0o100
    }
}

fn owned_installed(dir: &Path) -> bool {
    HOOK_NAMES.iter().all(|name| {
        let path = dir.join(name);
        let Ok(text) = fs::read_to_string(&path) else {
            return false;
        };
        is_executable(&path) && (text.contains("#!/bin/sh") || hook_calls_ljos(&text, name))
    })
}

fn user_chained(dir: &Path) -> bool {
    ACTIVE_HOOK_NAMES.iter().all(|name| {
        let path = dir.join(name);
        let Ok(text) = fs::read_to_string(&path) else {
            return false;
        };
        is_executable(&path) && hook_calls_ljos(&text, name)
    })
}

fn hooks_present(configured: &Path, ours: &Path) -> bool {
    if same_dir(configured, ours) {
        owned_installed(configured)
    } else {
        user_chained(configured)
    }
}

/// The first `pre-commit` or `pre-push` in `dir` without this build's
/// block. Git ignores the gate's refusal when that hook drops its exit
/// status.
fn stale_gate(dir: &Path) -> Option<&'static str> {
    HOOK_NAMES
        .iter()
        .copied()
        .filter(|name| gates_git(name))
        .find(|name| {
            !fs::read_to_string(dir.join(name)).is_ok_and(|text| carries_block(&text, name))
        })
}

/// Why the gated hooks in `configured` let a refusal through, or `None`.
fn stale_note(configured: &Path, ours: &Path) -> Option<String> {
    let name = stale_gate(configured)?;
    let verb = if name == "pre-push" { "push" } else { "commit" };
    let what = if same_dir(configured, ours) {
        "stub"
    } else {
        "hook's ljos block"
    };
    Some(format!(
        "the {name} {what} predates the current gate and lets a refused {verb} through"
    ))
}

fn hooks_reachable(configured: &Path, ours: &Path) -> bool {
    hooks_present(configured, ours) && stale_gate(configured).is_none()
}

fn write_owned_hooks(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir).with_context(|| format!("git-hooks: {}", dir.display()))?;
    let held = crate::exe_publish::HeldDirectory::open(dir)
        .with_context(|| format!("git-hooks: {}", dir.display()))?;
    for &name in HOOK_NAMES {
        held.read(name)
            .with_context(|| format!("git-hooks: {}", dir.join(name).display()))?;
    }
    for &name in HOOK_NAMES {
        held.publish(name, hook_body(name).as_bytes(), 0o755)
            .with_context(|| format!("git-hooks: {}", dir.join(name).display()))?;
    }
    Ok(())
}

/// Install only the pre-push block selected by a working tree. Git resolves
/// relative hooks paths from its working-tree root, including when this
/// command is run from a subdirectory.
fn install_repo_push() -> Result<PathBuf> {
    let root = git_line(&["rev-parse", "--show-toplevel"]).context("git-hooks: no working tree")?;
    let common = git_line(&[
        "-C",
        &root,
        "rev-parse",
        "--path-format=absolute",
        "--git-common-dir",
    ])
    .context("git-hooks: cannot locate the shared Git directory")?;
    let hook = git_line(&[
        "-C",
        &root,
        "rev-parse",
        "--path-format=absolute",
        "--git-path",
        "hooks/pre-push",
    ])
    .context("git-hooks: cannot resolve the selected pre-push hook")?;
    let hook = PathBuf::from(hook);
    let dir = hook.parent().context("git-hooks: no hook directory")?;
    let ancestor = dir
        .ancestors()
        .find(|p| p.symlink_metadata().is_ok())
        .context("git-hooks: no existing hook directory ancestor")?;
    let resolved = ancestor.canonicalize()?;
    if dir
        .components()
        .any(|c| c == std::path::Component::ParentDir)
        || !(resolved.starts_with(Path::new(&root).canonicalize()?)
            || resolved.starts_with(Path::new(&common).canonicalize()?))
    {
        bail!("git-hooks: selected hook directory is outside the checkout and its Git directory");
    }
    chain_selected_hooks(dir, &["pre-push"])?;
    Ok(hook)
}

fn chain_user_hooks(dir: &Path) -> Result<()> {
    let inactive: Vec<&str> = HOOK_NAMES
        .iter()
        .copied()
        .filter(|name| !ACTIVE_HOOK_NAMES.contains(name))
        .collect();
    chain_and_prune_hooks(dir, ACTIVE_HOOK_NAMES, &inactive)
}

fn chain_selected_hooks(dir: &Path, names: &[&str]) -> Result<()> {
    chain_and_prune_hooks(dir, names, &[])
}

fn read_strip_entries<'a>(
    dir: &Path,
    held: &crate::exe_publish::HeldDirectory,
    names: &[&'a str],
) -> Result<Vec<(&'a str, Option<crate::exe_publish::DirectoryEntry>)>> {
    let mut entries = Vec::new();
    for &name in names {
        let path = dir.join(name);
        if held
            .is_symlink(name)
            .with_context(|| format!("git-hooks: {}", path.display()))?
        {
            let text = held
                .followed_text(name)
                .with_context(|| format!("git-hooks: {}", path.display()))?;
            if text.contains(BLOCK_BEGIN) {
                let err = match held.read(name) {
                    Err(err) => err,
                    Ok(_) => std::io::Error::other(format!(
                        "install executable: {} is a symbolic link",
                        path.display()
                    )),
                };
                return Err(err).with_context(|| format!("git-hooks: {}", path.display()));
            }
            entries.push((name, None));
            continue;
        }
        let existing = held
            .read(name)
            .with_context(|| format!("git-hooks: {}", path.display()))?;
        entries.push((name, existing));
    }
    Ok(entries)
}

fn apply_strip_entries(
    dir: &Path,
    held: &crate::exe_publish::HeldDirectory,
    entries: Vec<(&str, Option<crate::exe_publish::DirectoryEntry>)>,
) -> Result<()> {
    for (name, existing) in entries {
        let path = dir.join(name);
        let Some(existing) = existing else {
            continue;
        };
        let Ok(text) = std::str::from_utf8(&existing.bytes) else {
            continue;
        };
        if !text.contains(BLOCK_BEGIN) {
            continue;
        }
        let stripped = strip_all(text);
        if block_only(&stripped) {
            held.remove(name)
                .with_context(|| format!("git-hooks: {}", path.display()))?;
        } else if stripped != text {
            held.publish(name, stripped.as_bytes(), existing.mode)
                .with_context(|| format!("git-hooks: {}", path.display()))?;
        }
    }
    Ok(())
}

fn chain_and_prune_hooks(dir: &Path, names: &[&str], prune: &[&str]) -> Result<()> {
    fs::create_dir_all(dir).with_context(|| format!("git-hooks: {}", dir.display()))?;
    let held = crate::exe_publish::HeldDirectory::open(dir)
        .with_context(|| format!("git-hooks: {}", dir.display()))?;
    let mut entries = Vec::new();
    for &name in names {
        let path = dir.join(name);
        let existing = held
            .read(name)
            .with_context(|| format!("git-hooks: {}", path.display()))?;
        if gates_git(name)
            && existing
                .as_ref()
                .is_some_and(|entry| !std::str::from_utf8(&entry.bytes).is_ok_and(shell_hook))
        {
            bail!(
                "git-hooks: {} cannot be chained as a shell hook; the hooks were left in place",
                path.display()
            );
        }
        entries.push((name, existing));
    }
    let prune_entries = read_strip_entries(dir, &held, prune)?;
    for (name, existing) in entries {
        let path = dir.join(name);
        if let Some(entry) = &existing {
            let bytes = &entry.bytes;
            if bytes.contains(&0) || !std::str::from_utf8(bytes).is_ok_and(shell_hook) {
                say!("ljos: {} is not a shell script; left it", path.display());
                continue;
            }
        }
        let text = existing
            .as_ref()
            .map(|entry| std::str::from_utf8(&entry.bytes).unwrap_or(""))
            .unwrap_or("");
        let next = merge_block(text, name);
        let mode = existing.as_ref().map_or(0o755, |entry| entry.mode);
        let published = if existing.is_none() {
            held.publish(name, next.as_bytes(), 0o755)
        } else if next != text || chained_mode(mode) != mode {
            held.publish(name, next.as_bytes(), chained_mode(mode))
        } else {
            Ok(())
        };
        published.with_context(|| format!("git-hooks: {}", path.display()))?;
    }
    apply_strip_entries(dir, &held, prune_entries)
}

fn strip_user_hooks(dir: &Path) -> Result<()> {
    match fs::symlink_metadata(dir) {
        Ok(_) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err).with_context(|| format!("git-hooks: {}", dir.display())),
    }
    let held = crate::exe_publish::HeldDirectory::open(dir)
        .with_context(|| format!("git-hooks: {}", dir.display()))?;
    let entries = read_strip_entries(dir, &held, HOOK_NAMES)?;
    apply_strip_entries(dir, &held, entries)
}

fn remove_owned_hooks(dir: &Path) -> Result<()> {
    match fs::symlink_metadata(dir) {
        Ok(_) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err).with_context(|| format!("git-hooks: {}", dir.display())),
    }
    let held = crate::exe_publish::HeldDirectory::open(dir)
        .with_context(|| format!("git-hooks: {}", dir.display()))?;
    let mut entries = Vec::new();
    for &name in HOOK_NAMES {
        let existing = held
            .read(name)
            .with_context(|| format!("git-hooks: {}", dir.join(name).display()))?;
        entries.push((name, existing));
    }
    for (name, existing) in entries {
        if existing.is_some() {
            held.remove(name)
                .with_context(|| format!("git-hooks: {}", dir.join(name).display()))?;
        }
    }
    let _ = fs::remove_file(dir.join("previous-hooks-path"));
    Ok(())
}

fn hook_body(name: &str) -> String {
    let block = hook_block(name);
    format!(
        "#!/bin/sh\n\
         # ljos books the commit, then chains to this repository's\n\
         # .git/hooks/{name}, or to the core.hooksPath recorded in\n\
         # previous-hooks-path. Booking cannot fail the hook; a refusal\n\
         # from ljos in pre-commit or pre-push does. The chained hook's\n\
         # exit status is kept. post-rewrite and pre-push keep a copy of\n\
         # stdin for that hook.\n\
         #\n\
         # pre-commit install follows core.hooksPath and would replace this\n\
         # file. Install the framework into the repository, then re-run\n\
         # `ljos git-hooks install` if a stub was overwritten:\n\
         #   dir=$(git rev-parse --git-dir)\n\
         #   git config --local core.hooksPath \"$dir/hooks\"\n\
         #   pre-commit install\n\
         #   git config --local --unset core.hooksPath\n\
         {block}\
         git_dir=$(git rev-parse --git-dir 2>/dev/null || true)\n\
         if [ -n \"$git_dir\" ]; then\n\
         \tcase \"$git_dir\" in\n\
         \t\t/*) ;;\n\
         \t\t*) git_dir=$(pwd)/$git_dir ;;\n\
         \tesac\n\
         \trepo_hook=\"$git_dir/hooks/{name}\"\n\
         \tif [ -x \"$repo_hook\" ] && [ \"$repo_hook\" != \"$0\" ]; then\n\
         \t\tif [ -n \"${{_ljos_in:-}}\" ]; then\n\
         \t\t\texec \"$repo_hook\" \"$@\" < \"$_ljos_in\"\n\
         \t\tfi\n\
         \t\texec \"$repo_hook\" \"$@\"\n\
         \tfi\n\
         fi\n\
         here=$(dirname \"$0\")\n\
         here=$(CDPATH= cd -- \"$here\" && pwd) || exit 0\n\
         prev=$(sed -n '1s/[[:space:]]*$//p' \"$here/previous-hooks-path\" 2>/dev/null || true)\n\
         if [ -n \"$prev\" ] && [ \"$prev\" != \"$here\" ]; then\n\
         \tprev_hook=\"$prev/{name}\"\n\
         \tif [ -x \"$prev_hook\" ] && [ \"$prev_hook\" != \"$0\" ]; then\n\
         \t\tif [ -n \"${{_ljos_in:-}}\" ]; then\n\
         \t\t\texec \"$prev_hook\" \"$@\" < \"$_ljos_in\"\n\
         \t\tfi\n\
         \t\texec \"$prev_hook\" \"$@\"\n\
         \tfi\n\
         fi\n\
         exit 0\n"
    )
}

fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// Book the commit that just landed. Always succeeds: the commit stands.
///
/// # Errors
///
/// None. A habitat that did not answer is a line in the book log.
pub fn run_git_commit(hook: &str) -> Result<()> {
    if let Err(err) = book_commit(hook) {
        crate::bookkeep::log_line(&format!("git-hooks: {err:#}"));
    }
    Ok(())
}

/// Run the ljos part of git hook `name`.
///
/// `post-commit` and `post-rewrite` book the commit.
/// `pre-commit` returns success.
/// `pre-push` reads the ref list.
/// It returns an error when a ref read or a commit read returns `Err`.
/// A message [`line_refused`] names is recorded, and the push runs.
/// Any other name returns success.
/// `std::env::args` at index 3 is the remote `pre-push` received.
/// An empty remote reads as `origin`.
///
/// # Errors
///
/// The ref-list read or a commit read can return `Err`.
/// A booking error is a line in the book log.
pub fn run_named(name: &str) -> Result<()> {
    let name = name.trim();
    if books_commit(name) {
        return run_git_commit(name);
    }
    if name == "pre-push" {
        let refs = std::io::read_to_string(std::io::stdin())
            .map_err(|err| anyhow!("pre-push: cannot read the refs ({err})"))?;
        refuse_push_messages(&refs)?;
        return gate(name, &refs).map_err(|err| dropped(name, err));
    }
    if gates_git(name) {
        return gate(name, "").map_err(|err| dropped(name, err));
    }
    Ok(())
}

fn dropped(name: &str, err: anyhow::Error) -> anyhow::Error {
    match dropped_refusal(name) {
        Some(why) => anyhow!("{err:#}\n{why}"),
        None => err,
    }
}

/// Return `Err` when the ref read or a commit read returns `Err`.
/// A message [`line_refused`] names is recorded, and the push runs.
fn refuse_push_messages(refs: &str) -> Result<()> {
    for line in refs.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() != 4 {
            return Err(crate::policy_label::failed(
                "effect-unavailable",
                anyhow!("pre-push: cannot read `{line}`"),
            ));
        }
        let local_sha = fields[1];
        let remote_sha = fields[3];
        if !is_object_name(local_sha) || !is_object_name(remote_sha) {
            return Err(crate::policy_label::failed(
                "effect-unavailable",
                anyhow!("pre-push: cannot read `{line}`"),
            ));
        }
        if is_zero_name(local_sha) {
            continue;
        }
        let listed = push_commits(local_sha, remote_sha)?;
        for sha in listed {
            let body = commit_body(&sha)?;
            if message_refused(&body) {
                let detail =
                    format!("machine-trailer: {sha} message carries a machine mark; the push runs");
                crate::memory_port::record_label("commit-message-warning", &detail, "labelled");
                say!("ljos: label commit-message-warning: {detail}");
            }
        }
    }
    Ok(())
}

fn is_object_name(text: &str) -> bool {
    matches!(text.len(), 40 | 64) && text.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_zero_name(text: &str) -> bool {
    is_object_name(text) && text.bytes().all(|b| b == b'0')
}

fn commit_exists(sha: &str) -> bool {
    let spec = format!("{sha}^{{commit}}");
    git_command(&["cat-file", "-e", &spec], &[])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn push_commits(local_sha: &str, remote_sha: &str) -> Result<Vec<String>> {
    if is_zero_name(remote_sha) || !commit_exists(remote_sha) {
        listed_commits(&[local_sha, "--not", "--remotes"])
    } else {
        let range = format!("{remote_sha}..{local_sha}");
        listed_commits(&[&range])
    }
}

fn listed_commits(args: &[&str]) -> Result<Vec<String>> {
    let mut git_args = vec!["rev-list"];
    git_args.extend_from_slice(args);
    let shown = args.join(" ");
    let out = git_command(&git_args, &[])
        .stdin(std::process::Stdio::null())
        .output()
        .with_context(|| format!("pre-push: cannot read commits in {shown}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("pre-push: cannot read commits in {shown} ({})", err.trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect())
}

fn commit_body(sha: &str) -> Result<String> {
    let out = git_command(&["log", "-1", "--format=%B", sha], &[])
        .stdin(std::process::Stdio::null())
        .output()
        .with_context(|| format!("pre-push: cannot read {sha}"))?;
    if !out.status.success() {
        bail!("pre-push: cannot read {sha}");
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn message_refused(body: &str) -> bool {
    phrase_refused(&body.to_ascii_lowercase()) || body.lines().any(line_refused)
}

/// A by-trailer, a made-with line, a generated line at the start of
/// the line, or a machine account mark anywhere on the line. A Tests
/// or note paragraph is none of those. A generated phrase
/// mid-sentence is not a generated line.
fn line_refused(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    account_anywhere(&lower) || phrase_refused(&lower) || anchored_mark(&lower)
}

/// `seat alfa` and `seatalfa` match anywhere on the line.
fn account_anywhere(lower: &str) -> bool {
    lower.contains("seat alfa") || lower.contains("seatalfa")
}

/// `generated with` and `made with the editor harness` match only at the start of
/// the line, after optional blanks.
fn phrase_refused(lower: &str) -> bool {
    let rest = lower.trim_start_matches([' ', '\t']);
    rest.starts_with("generated with") || rest.starts_with("made with cursor")
}

fn anchored_mark(lower: &str) -> bool {
    let rest = lower.trim_start_matches([' ', '\t']);
    made_with_mark(rest) || by_mark(rest) || cursor_assign(rest)
}

fn made_with_mark(rest: &str) -> bool {
    let Some(after) = rest.strip_prefix("made-with") else {
        return false;
    };
    after.trim_start_matches([' ', '\t']).starts_with(':')
}

fn by_mark(rest: &str) -> bool {
    let Some(colon) = rest.find(':') else {
        return false;
    };
    let token = rest[..colon].trim_end_matches([' ', '\t']);
    let Some(name) = token.strip_suffix("-by") else {
        return false;
    };
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn cursor_assign(rest: &str) -> bool {
    let Some(after_cursor) = rest.strip_prefix("cursor") else {
        return false;
    };
    let after_sep = after_cursor
        .strip_prefix('_')
        .or_else(|| after_cursor.strip_prefix('-'))
        .unwrap_or(after_cursor);
    let Some(after_agent) = after_sep.strip_prefix("agent") else {
        return false;
    };
    let mut end = 0;
    for c in after_agent.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            end += c.len_utf8();
        } else {
            break;
        }
    }
    let after = after_agent[end..].trim_start_matches([' ', '\t']);
    after.starts_with('=') || after.starts_with(':')
}

/// The hook file git runs for `name`. `core.hooksPath`, when it is set,
/// hides `$GIT_DIR/hooks`, including a managed install. `--type=path`
/// expands a leading `~` to the home directory; without it that value is
/// a relative path and the hook file is missed. `rev-parse --git-path`
/// does not follow that setting, so a stale repository hook must not be
/// read as the one that is running. Only an unset key (exit 1 with empty
/// output) falls back to `$GIT_DIR/hooks`; an explicit empty value or a
/// tilde expansion failure returns `None`.
fn hook_git_runs(name: &str) -> Option<PathBuf> {
    let result = crate::bounded_output(&mut git_command(
        &["config", "--type=path", "--get", "core.hooksPath"],
        &[],
    ))
    .ok()?;
    match (result.status.code(), result.stdout.as_slice()) {
        (Some(1), b"") => {}
        (Some(0), stdout) => {
            let configured = std::str::from_utf8(stdout).ok()?.trim();
            if configured.is_empty() {
                return None;
            }
            let path = PathBuf::from(configured);
            let dir = if path.is_absolute() {
                path
            } else {
                let base = git_line(&["rev-parse", "--show-toplevel"])
                    .or_else(|| git_line(&["rev-parse", "--absolute-git-dir"]))?;
                PathBuf::from(base).join(path)
            };
            return Some(dir.join(name));
        }
        _ => return None,
    }
    let raw = git_line(&["rev-parse", "--git-path", &format!("hooks/{name}")])?;
    let path = PathBuf::from(raw);
    if path.is_absolute() {
        Some(path)
    } else {
        Some(crate::process_cwd().ok()?.join(path))
    }
}

/// Why git goes on after the gate refuses, when the hook file it is
/// running carries an ljos block older than this build's. Such a block
/// can end in `|| true`, and this process cannot change the exit status
/// the hook returns. A hook that calls `ljos git-hook` with no block is
/// the user's own and is not judged. A current managed hook is not this
/// case, even when `$GIT_DIR/hooks` still holds an older block.
fn dropped_refusal(name: &str) -> Option<String> {
    let path = hook_git_runs(name)?;
    let text = fs::read_to_string(&path).ok()?;
    if !text.contains(BLOCK_BEGIN) || carries_block(&text, name) {
        return None;
    }
    let verb = if name == "pre-push" { "push" } else { "commit" };
    Some(format!(
        "sitting-gate: {} predates this gate and drops its refusal, so git will {verb} anyway; {HOOKS_FIX} replaces it",
        path.display()
    ))
}

/// Report an unsettled protected push. A bound checkout requires its ticket's signed decision.
fn gate(name: &str, refs: &str) -> Result<()> {
    if crate::runner_cause().is_none() {
        return Ok(());
    }
    let expected = if name == "pre-push" {
        release_ticket(None)?
    } else {
        None
    };
    let refused = match gate_runner(name, refs, expected.as_deref()) {
        Ok(()) => return Ok(()),
        Err(refused) => refused,
    };
    let blocking = name == "pre-push" && (expected.is_some() || requires_push_consensus()?);
    deliver_refusal(name, refused, blocking)
}

/// What an ordinary checkout adds to a push line.
const RUNS_ANYWAY: &str =
    "the push runs; `git config ljos.requirePushConsensus true` makes this checkout hold one";

/// Hand `refused` back to the hook.
///
/// A release checkout and `ljos.requirePushConsensus` return the error, so
/// a current pre-push block (`|| exit 1`) stops the push. An ordinary
/// checkout prints what the push lacks, says that it runs, and lets it run.
/// The drop note is printed only then, and only when the hook git actually
/// runs predates this gate.
/// A blocking refusal stays an error even if that script ignores the exit;
/// [`dropped`] adds the note to the error instead of turning it into success.
fn deliver_refusal(name: &str, refused: anyhow::Error, blocking: bool) -> Result<()> {
    if blocking {
        return Err(refused);
    }
    say!("ljos: {refused:#}");
    say!("ljos: {RUNS_ANYWAY}");
    if let Some(why) = dropped_refusal(name) {
        say!("ljos: {why}");
    }
    Ok(())
}

/// Git normalizes boolean settings and distinguishes a missing key from an
/// unreadable configuration. A release checkout can enforce the decision
/// while ordinary checkouts retain the advisory behavior.
fn requires_push_consensus() -> Result<bool> {
    let mut command = git_command(
        &[
            "config",
            "--type=bool",
            "--get",
            "ljos.requirePushConsensus",
        ],
        &[],
    );
    let result = crate::bounded_output(&mut command)
        .context("pre-push: cannot read ljos.requirePushConsensus")?;
    match (result.status.code(), result.stdout.as_slice()) {
        (Some(0), b"true\n") => Ok(true),
        (Some(0), b"false\n") | (Some(1), b"") => Ok(false),
        _ => Err(anyhow!(
            "pre-push: ljos.requirePushConsensus must be a readable Git boolean"
        )),
    }
}

fn release_command(cwd: Option<&Path>, args: &[&str]) -> Command {
    match cwd {
        Some(dir) => {
            let mut command = crate::git_at(dir);
            command.args(args);
            command
        }
        None => git_command(args, &[]),
    }
}

/// The diagnostic can also run outside a checkout. Only Git's ordinary
/// outside-repository response denotes the absence of a binding.
pub(crate) fn reading_release_ticket(cwd: &Path) -> Result<Option<String>> {
    let mut probe = release_command(Some(cwd), &["rev-parse", "--git-dir"]);
    probe.env("LC_ALL", "C");
    let out = crate::bounded_output(&mut probe).context("cannot inspect the release checkout")?;
    if out.status.success() {
        return release_ticket(Some(cwd));
    }
    if out.status.code() == Some(128)
        && out
            .stderr
            .starts_with(b"fatal: not a git repository (or any ")
    {
        return Ok(None);
    }
    bail!("cannot read the release checkout's Git configuration")
}

/// A shared repository binding also applies to its linked worktrees.
fn release_ticket(cwd: Option<&Path>) -> Result<Option<String>> {
    let shared = release_ticket_in(cwd, "--local")?;
    let enabled = crate::bounded_output(&mut release_command(
        cwd,
        &[
            "config",
            "--local",
            "--type=bool",
            "--default=false",
            "--get",
            "extensions.worktreeConfig",
        ],
    ))
    .context("pre-push: cannot read extensions.worktreeConfig")?;
    match (enabled.status.success(), enabled.stdout.as_slice()) {
        (true, b"false\n") => return Ok(shared),
        (true, b"true\n") => {}
        _ => return Err(anyhow!("pre-push: cannot read extensions.worktreeConfig")),
    }
    let checkout = release_ticket_in(cwd, "--worktree")?;
    if matches!((&shared, &checkout), (Some(a), Some(b)) if a != b) {
        return Err(anyhow!(
            "pre-push: conflicting repository and worktree ljos.releaseTicket settings"
        ));
    }
    Ok(shared.or(checkout))
}

fn release_ticket_in(cwd: Option<&Path>, scope: &str) -> Result<Option<String>> {
    let result = crate::bounded_output(&mut release_command(
        cwd,
        &["config", scope, "--null", "--get-all", "ljos.releaseTicket"],
    ))
    .context("pre-push: cannot read ljos.releaseTicket")?;
    if result.status.code() == Some(1) && result.stdout.is_empty() {
        return Ok(None);
    }
    let id = result
        .stdout
        .strip_suffix(&[0])
        .and_then(|raw| std::str::from_utf8(raw).ok());
    if let Some(id) = id.filter(|id| {
        result.status.success()
            && !id.is_empty()
            && !id.chars().any(|c| c.is_control() || c.is_whitespace())
    }) {
        return Ok(Some(id.to_owned()));
    }
    Err(anyhow!(
        "pre-push: ljos.releaseTicket must name one release ticket in {scope} config"
    ))
}

/// The ticket this pre-push sits on.
///
/// A conversation id that names nobody, and a Cursor shell whose id was
/// stripped, hold nothing. A tagged conversation, including a subagent,
/// reads [`crate::live_held_issues`]: that list adopts a bare-seat hold
/// only for this conversation and, for a subagent, the parent's ancestry.
/// It does not take a bare-seat hold another conversation left. With no
/// Cursor conversation id, [`crate::own_held_issues`] is this holder's
/// records and no process-ancestry match. A tagged holder does not also
/// take the bare seat. Each candidate is checked newest first.
/// A `DONE`, `CANCELLED`, or reassigned card is skipped. The hold id is
/// kept only when the tracker could not be read or timed out. Otherwise
/// the in-process book is the name, and a concurrent hold is not.
fn sitting_for_push() -> String {
    if crate::call_conversation_unusable() || crate::cursor_agent_without_id() {
        return String::new();
    }
    if let Some(issue) = open_among(&push_hold_candidates()) {
        return issue;
    }
    let named = crate::bookkeep::open_issue().unwrap_or_default();
    note_named_slow(&named);
    named
}

/// Holds this pre-push may sit on, newest first.
///
/// A Cursor conversation, including a subagent, uses
/// [`crate::live_held_issues`]. Every other caller uses
/// [`crate::own_held_issues`]: that holder's records alone, so a bare-seat
/// hold cannot outrank a tagged Codex, OpenCode, Claude, Antigravity, or
/// `LJOS_SESSION_ID` sitting. When the holder is the bare seat, those
/// records are included.
fn push_hold_candidates() -> Vec<(String, crate::Hold)> {
    if crate::call_conversation_unusable() || crate::cursor_agent_without_id() {
        return Vec::new();
    }
    if crate::cursor_conversation().is_some() {
        crate::live_held_issues()
    } else {
        crate::own_held_issues()
    }
}

/// The first open sitting in `candidates`, or the newest hold whose
/// tracker could not be read.
///
/// A closed or reassigned card is not a sitting. A tracker miss keeps
/// that hold only when no later candidate is open, so a newer `DONE`
/// card does not hide an older open one. [`crate::sitting_gate::live_sitting_for`]
/// is not called with one id: that path's release-ticket checks do not
/// apply to an ordinary push, and an id outside this list never reaches
/// the tracker.
fn open_among(candidates: &[(String, crate::Hold)]) -> Option<String> {
    if candidates.is_empty() {
        return None;
    }
    if crate::push_tracker_slow() {
        let id = candidates[0].0.clone();
        note_named_slow(&id);
        return Some(id);
    }
    let mut unread: Option<String> = None;
    for (issue, hold) in candidates {
        let card = match crate::held_issue_record(issue) {
            Ok(card) => card,
            Err(_) => {
                if unread.is_none() {
                    unread = Some(issue.clone());
                }
                if crate::push_tracker_slow() {
                    break;
                }
                continue;
            }
        };
        if hold_card_is_open(&card, hold) {
            note_named_slow(issue);
            return Some(issue.clone());
        }
    }
    let id = unread?;
    note_named_slow(&id);
    Some(id)
}

/// Whether `card` is an open sitting still claimed by `hold`.
///
/// The same states and claimant check as
/// [`crate::sitting_gate::live_sitting`], without the release-ticket
/// checks that apply only when a checkout names one ticket.
fn hold_card_is_open(card: &serde_json::Value, hold: &crate::Hold) -> bool {
    let state = card["state"].as_str().unwrap_or("").trim();
    if state.is_empty() || matches!(state, "DONE" | "CANCELLED") {
        return false;
    }
    let by = card["claimed_by"].as_str().unwrap_or("").trim();
    let bare_hold_against_tagged_card =
        crate::holder_parts(&hold.assignee).1.is_none() && crate::holder_parts(by).1.is_some();
    crate::same_seat_here(by, &hold.assignee)
        && crate::same_conversation_tag(by, &hold.assignee)
        && !bare_hold_against_tagged_card
}

fn note_named_slow(named: &str) {
    if !crate::push_slow() {
        return;
    }
    if named.is_empty() {
        say!("{}", crate::push_slow_line());
    } else {
        say!("{}; sitting {named}", crate::push_slow_line());
    }
}

fn gate_runner(name: &str, refs: &str, expected: Option<&str>) -> Result<()> {
    let repo = git_line(&["rev-parse", "--show-toplevel"])
        .map(PathBuf::from)
        .or_else(git_dir);
    if repo
        .as_deref()
        .is_some_and(|repo| is_store(repo) || crate::tracker_place::is_tracker(repo))
    {
        return Ok(());
    }
    // A commit is not this check. The push below is.
    if name != "pre-push" {
        return Ok(());
    }
    // In a hook the process tree names the hook's own shell. The seat a
    // booking would take is the one the sitting was taken under. The
    // ticket is this conversation's open hold. A subagent with no hold
    // of its own still reads its parent's. A bare-seat hold, a stripped
    // Cursor shell, and a hold matched only by process ancestry do not.
    let seat = crate::git_hook_seat();
    let _actor = seat.as_deref().map(crate::HookActor::enter);
    let _push = crate::PushCheck::enter();
    let cfg = match crate::gates::consensus_push(repo.as_deref()) {
        Ok(cfg) => cfg,
        Err(why) => {
            return Err(anyhow!(
                "sitting-gate: {}",
                crate::sitting_gate::unread_settings(&why)
            ))
        }
    };
    let dest = protected_ref(refs, &cfg.branches);
    let active_seat = crate::seat_name();
    let seat_slug = crate::canonical_seat_name(&active_seat);
    let allowed_by_user_rule = || {
        let protected_rows: Vec<&str> = refs
            .lines()
            .filter(|row| protected_ref(row, &cfg.branches).is_some())
            .collect();
        !protected_rows.is_empty()
            && protected_rows.iter().all(|row| {
                push_lines(row, &cfg.branches)
                    .iter()
                    .any(|line| crate::user_rules::allows(line).is_some())
            })
    };
    let issue = if let Some(id) = expected {
        let Some(ref dest_label) = dest else {
            return Ok(());
        };
        if allowed_by_user_rule() {
            let note = format!("user allow rule cleared this protected push ({dest_label})");
            say!("ljos: sitting-gate: {note}");
            crate::bookkeep::log_line(&note);
            return Ok(());
        }
        if let Some(grant_note) = crate::seat_roster::push_grant_note(&active_seat, id) {
            say!("ljos: sitting-gate: {grant_note}");
            crate::bookkeep::log_line(&grant_note);
            return Ok(());
        }
        crate::sitting_gate::live_sitting_for_holds(Some(id), push_hold_candidates())
            .map_err(|why| {
                anyhow!(
                    "sitting-gate: release ticket {id}: {why}. If the owner approved this push in chat, run `ljos seat grant {seat_slug} push={id} --quote TEXT --at TIME --via {seat_slug}`."
                )
            })?
    } else {
        // This conversation's open sitting. A newer hold another
        // conversation took does not name this push.
        sitting_for_push()
    };
    let Some(dest) = dest else {
        return Ok(());
    };
    if expected.is_none() && allowed_by_user_rule() {
        let note = format!("user allow rule cleared this protected push ({dest})");
        say!("ljos: sitting-gate: {note}");
        crate::bookkeep::log_line(&note);
        return Ok(());
    }
    // An honored standing operator push grant for this sitting's ticket (or
    // for LJOS_CITE when no sitting is active) clears the push gate.
    if expected.is_none() {
        let grant_target = if !issue.is_empty() {
            Some(issue.clone())
        } else {
            std::env::var("LJOS_CITE")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        };
        if let Some(target_issue) = grant_target.as_deref() {
            if let Some(grant_note) =
                crate::seat_roster::push_grant_note(&active_seat, target_issue)
            {
                say!("ljos: sitting-gate: {grant_note}");
                crate::bookkeep::log_line(&grant_note);
                return Ok(());
            }
        }
    }
    // The tracker read already missed its bound. Stop before the
    // consensus checks.
    if crate::push_tracker_slow() {
        return Err(anyhow!("sitting-gate: {}", crate::push_tracker_slow_line()));
    }
    if issue.is_empty() {
        let lacks = crate::sitting_gate::push_without_ticket(&dest, &cfg.branches);
        return Err(anyhow!("sitting-gate: {lacks}"));
    }
    if let Err(reason) =
        crate::protected_push_decision(&issue, &active_seat, cfg.quorum, expected.is_some())
    {
        if expected.is_some() {
            let why = format!("the sitting has no settled consensus: {reason}");
            return Err(anyhow!(
                "sitting-gate: {dest}: {why}. This checkout requires signed ticket consensus on {issue}, or an operator push grant (`ljos seat grant {seat_slug} push={issue} --quote TEXT --at TIME --via {seat_slug}`)."
            ));
        }
        let lacks = crate::sitting_gate::unsettled_push(&dest, &cfg.branches, &issue, &reason);
        return Err(anyhow!("sitting-gate: {lacks}"));
    }
    Ok(())
}

/// The command lines a pre-push onto a protected branch stands for, one
/// per ref that lands on one: `git push REMOTE BRANCH` and
/// `git push REMOTE LOCAL:BRANCH`, with the remote git named the hook
/// (its first argument, `origin` when none), so a person's allow rule
/// written over either form covers it.
fn push_lines(refs: &str, branches: &[String]) -> Vec<String> {
    let remote = std::env::args()
        .nth(3)
        .filter(|a| !a.is_empty() && !a.starts_with('-'))
        .unwrap_or_else(|| "origin".to_string());
    let mut out = Vec::new();
    for line in refs.lines().filter(|l| !l.trim().is_empty()) {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let [local, _, remote_ref, _] = fields[..] else {
            continue;
        };
        let Some(branch) = remote_ref.strip_prefix("refs/heads/") else {
            continue;
        };
        if !branches.iter().any(|b| b.eq_ignore_ascii_case(branch)) {
            continue;
        }
        let short = local.strip_prefix("refs/heads/").unwrap_or(local);
        out.push(format!("git push {remote} {branch}"));
        out.push(format!("git push {remote} {short}:{branch}"));
        out.push(format!("git push {remote} {local}:{remote_ref}"));
    }
    out
}

/// What a push whose pre-push stdin is `refs` sends onto a branch in
/// `branches`, as `sends BRANCH`, or `None` when no ref lands on one.
/// Git runs the hook with no lines when nothing is to be sent. A line
/// not in git's four-field form cannot be read, so it is taken to land
/// on one.
fn protected_ref(refs: &str, branches: &[String]) -> Option<String> {
    for line in refs.lines().filter(|l| !l.trim().is_empty()) {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let [_, _, remote, _] = fields[..] else {
            return Some(format!("lists `{line}`, which is not a ref git would send"));
        };
        let Some(branch) = remote.strip_prefix("refs/heads/") else {
            continue;
        };
        if let Some(b) = branches.iter().find(|b| b.eq_ignore_ascii_case(branch)) {
            return Some(format!("sends `{b}`"));
        }
    }
    None
}

fn book_commit(hook: &str) -> Result<()> {
    if std::env::var_os("LJOS_GIT_HOOK").is_some() || booking_off() {
        return Ok(());
    }
    if foreign_session() {
        return Ok(());
    }
    if hook != "post-rewrite" && mid_rewrite() {
        return Ok(());
    }
    let Some(repo) = git_line(&["rev-parse", "--show-toplevel"]) else {
        return Ok(());
    };
    let repo_path = PathBuf::from(&repo);
    // A commit in the tracker's checkout is a tracker write: never booked,
    // but its seat is checked as any other write's is.
    let tracker = crate::tracker_place::is_tracker(&repo_path);
    if !tracker && (crate::bookkeep::path_is_temp(Some(&repo_path)) || skip_repo(&repo_path)) {
        return Ok(());
    }
    let Some(head) = git_line(&["rev-parse", "HEAD"]) else {
        return Ok(());
    };
    // The process tree is not a seat. Without LJOS_SEAT, or an agy or
    // opencode conversation, the commit stays unbooked; a subagent is told.
    let Some(seat) = crate::git_hook_seat() else {
        if tracker {
            refuse_tracker_commit(
                &head,
                "no seat is named and the tracker write needs a seat, so run `export LJOS_SEAT=<your seat>`.",
            );
        } else if crate::unseated_subagent() {
            // Stdout: the installed hook shows that line and drops stderr.
            tell!(
                "ljos: commit {} not booked, and this subagent has no seat and the parent's seat books it, so run `export LJOS_SEAT=<your seat>`.",
                &head[..head.len().min(12)]
            );
        }
        return Ok(());
    };
    let _actor = crate::HookActor::enter(&seat);
    // A seat that may not write the tracker books nothing.
    if let Err(e) = crate::write_seat("commit") {
        if tracker {
            refuse_tracker_commit(&head, &format!("{e:#}"));
        } else {
            tell!(
                "ljos: commit {} not booked: {e:#}",
                &head[..head.len().min(12)]
            );
        }
        return Ok(());
    }
    if tracker {
        return Ok(());
    }
    let _children = HookChildren::enter();
    // Only HEAD is noted, after an amend or a rebase too, and once:
    // post-commit may have noted it already.
    if already_booked(&repo, &head) {
        return Ok(());
    }
    let subject = git_line(&["log", "-1", "--format=%s"]).unwrap_or_default();
    tell!(
        "{}",
        crate::bookkeep::note_after_commit(&repo, &head, &subject)
    );
    remember_booked(&repo, &head);
    Ok(())
}

fn booking_off() -> bool {
    matches!(
        std::env::var("LJOS_OFF").ok().as_deref(),
        Some("1" | "true" | "TRUE" | "yes" | "YES" | "on" | "ON")
    ) || crate::bookkeep::guard_suspended()
}

fn foreign_session() -> bool {
    // OpenCode's shell sets OPENCODE_SESSION_ID and never calls the plugin's
    // tool.execute.after, so the git hook is the booker. the terminal harness and the command harness
    // book from their own hooks.
    ["CLAUDECODE", "CODEX_THREAD_ID", "CODEX_SESSION_ID"]
        .iter()
        .any(|key| std::env::var_os(key).is_some_and(|value| !value.is_empty()))
}

fn mid_rewrite() -> bool {
    let Some(dir) = git_dir() else {
        return false;
    };
    dir.join("rebase-merge").is_dir()
        || dir.join("rebase-apply").is_dir()
        || dir.join("MERGE_HEAD").is_file()
}

/// A tracker commit no seat that may write the tracker made. It has landed
/// and a post-commit hook cannot take it back, so the refusal is said on
/// stdout, which the installed hook shows, and kept in the book log.
fn refuse_tracker_commit(head: &str, why: &str) {
    let line = format!(
        "ljos: tracker commit {} was not made by a seat that may write the tracker: {why}",
        &head[..head.len().min(12)]
    );
    tell!("{line}");
    crate::bookkeep::log_line(&format!("git-hooks: {line}"));
}

fn skip_repo(repo: &Path) -> bool {
    if is_store(repo) {
        return true;
    }
    skip_roots().iter().any(|root| covered(repo, root))
}

/// Paths a commit under which is not booked. The defaults always apply.
/// `[git_hooks] skip` in `ljos.toml` adds box-specific paths, and a
/// reinstall rewrites the hook scripts without touching that file.
fn skip_roots() -> Vec<PathBuf> {
    let mut roots = vec![
        PathBuf::from("/tmp"),
        PathBuf::from("/var/tmp"),
        PathBuf::from("/dev/shm"),
    ];
    for key in ["VISSUE_ROOT", "ISSUE_ROOT", "CLAIMDAG_DIR"] {
        if let Some(path) = std::env::var_os(key).filter(|value| !value.is_empty()) {
            roots.push(PathBuf::from(path));
        }
    }
    roots.extend(store_dirs());
    for path in config_files() {
        roots.extend(configured_skips(&path));
    }
    roots.retain(|path| useful_root(path));
    roots
}

fn useful_root(path: &Path) -> bool {
    let text = path.to_string_lossy();
    let text = text.trim();
    !text.is_empty() && text != "/" && text != "."
}

fn config_files() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|value| !value.is_empty())
                .map(|home| PathBuf::from(home).join(".config"))
        });
    if let Some(base) = base {
        out.push(base.join("ljos").join("ljos.toml"));
        if let Some(seat) = std::env::var("LJOS_SEAT")
            .ok()
            .map(|name| name.trim().to_string())
            .filter(|name| !name.is_empty() && !name.contains('/') && !name.contains(".."))
        {
            out.push(base.join("ljos").join("seats").join(seat).join("ljos.toml"));
        }
    }
    if let Some(path) = std::env::var_os("LJOS_CONFIG").filter(|value| !value.is_empty()) {
        out.push(PathBuf::from(path));
    }
    if let Ok(cwd) = crate::process_cwd() {
        out.push(cwd.join("ljos.toml"));
    }
    out
}

fn configured_skips(path: &Path) -> Vec<PathBuf> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(value) = toml::from_str::<toml::Value>(&text) else {
        return Vec::new();
    };
    let Some(list) = value
        .get("git_hooks")
        .and_then(|table| table.get("skip"))
        .and_then(toml::Value::as_array)
    else {
        return Vec::new();
    };
    list.iter()
        .filter_map(toml::Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(PathBuf::from)
        .collect()
}

fn covered(repo: &Path, root: &Path) -> bool {
    let repo = canonical_or(repo);
    let root = canonical_or(root);
    repo == root || repo.starts_with(&root)
}

fn canonical_or(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Whether `repo` is a deed or claim store ljos writes itself, read from
/// the store settings; a path that merely contains `claimdag` is not one.
fn is_store(repo: &Path) -> bool {
    store_dirs()
        .iter()
        .any(|root| same_dir(repo, root) || repo_starts(repo, root))
}

fn store_dirs() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(url) = std::env::var("DEEDAR_URL") {
        if let Some(path) = url.strip_prefix("file://") {
            out.push(PathBuf::from(path));
        }
    }
    if let Some(data) = std::env::var_os("XDG_DATA_HOME").filter(|value| !value.is_empty()) {
        out.push(PathBuf::from(data).join("deedar").join("store"));
    } else if let Some(home) = std::env::var_os("HOME").filter(|value| !value.is_empty()) {
        out.push(
            PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("deedar")
                .join("store"),
        );
    }
    out
}

fn same_dir(left: &Path, right: &Path) -> bool {
    let left = fs::canonicalize(left).unwrap_or_else(|_| left.to_path_buf());
    let right = fs::canonicalize(right).unwrap_or_else(|_| right.to_path_buf());
    left == right
}

fn repo_starts(repo: &Path, root: &Path) -> bool {
    if !root.exists() {
        return false;
    }
    let repo = fs::canonicalize(repo).unwrap_or_else(|_| repo.to_path_buf());
    let root = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    repo.starts_with(root)
}

fn already_booked(repo: &str, head: &str) -> bool {
    let key = format!("{repo}\t{head}");
    fs::read_to_string(booked_path())
        .map(|text| text.lines().any(|line| line == key))
        .unwrap_or(false)
}

fn remember_booked(repo: &str, head: &str) {
    let path = booked_path();
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let mut lines: Vec<String> = fs::read_to_string(&path)
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .filter(|line| !line.starts_with(&format!("{repo}\t")))
        .collect();
    lines.push(format!("{repo}\t{head}"));
    if lines.len() > 200 {
        lines.drain(0..lines.len() - 200);
    }
    let _ = crate::write_file(&path, lines.join("\n") + "\n");
}

fn booked_path() -> PathBuf {
    crate::runtime_dir().join("git-hooks-booked")
}

fn git_dir() -> Option<PathBuf> {
    let raw = git_line(&["rev-parse", "--git-dir"])?;
    let path = PathBuf::from(&raw);
    if path.is_absolute() {
        Some(path)
    } else {
        crate::process_cwd().ok().map(|cwd| cwd.join(path))
    }
}

/// `GIT_*` values a hook exports. A later `git -C` follows `GIT_DIR` and
/// ignores `-C`, so a tracker commit would land in the checkout that just
/// finished.
const HOOK_GIT_ENV: &[&str] = &[
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_PREFIX",
    "GIT_OBJECT_DIRECTORY",
    "GIT_COMMON_DIR",
    "GIT_NAMESPACE",
];

thread_local! {
    static HOOK_CHILDREN: Cell<bool> = const { Cell::new(false) };
}

/// While this guard is alive, child processes started through
/// [`hook_child_env`] carry `LJOS_GIT_HOOK=1` and do not inherit the hook's
/// `GIT_DIR`. Dropping it restores the previous flag. The process
/// environment is not changed.
#[must_use]
struct HookChildren {
    previous: bool,
}

impl HookChildren {
    fn enter() -> Self {
        let previous = HOOK_CHILDREN.with(Cell::get);
        HOOK_CHILDREN.with(|flag| flag.set(true));
        Self { previous }
    }
}

impl Drop for HookChildren {
    fn drop(&mut self) {
        HOOK_CHILDREN.with(|flag| flag.set(self.previous));
    }
}

/// Put the re-entry guard on a child `git` or `ljos`, and drop the hook's
/// git directory from that child. No effect unless a git hook is booking
/// a commit on this thread.
pub(crate) fn hook_child_env(cmd: &mut Command) {
    if !HOOK_CHILDREN.with(Cell::get) {
        return;
    }
    cmd.env("LJOS_GIT_HOOK", "1");
    for key in HOOK_GIT_ENV {
        cmd.env_remove(key);
    }
}

/// [`hook_child_env`] for an environment list a follow-up `execve` builds
/// itself. The list is `KEY` / `VALUE` pairs, not `KEY=VALUE` strings.
pub(crate) fn apply_hook_child_pairs(pairs: &mut Vec<(std::ffi::OsString, std::ffi::OsString)>) {
    if !HOOK_CHILDREN.with(Cell::get) {
        return;
    }
    let key = std::ffi::OsString::from("LJOS_GIT_HOOK");
    if let Some(slot) = pairs.iter_mut().find(|(name, _)| name == &key) {
        slot.1 = std::ffi::OsString::from("1");
    } else {
        pairs.push((key, std::ffi::OsString::from("1")));
    }
    for name in HOOK_GIT_ENV {
        let name = std::ffi::OsString::from(*name);
        pairs.retain(|(key, _)| key != &name);
    }
}

#[cfg(test)]
pub(crate) fn with_hook_children_for_test<T>(run: impl FnOnce() -> T) -> T {
    let _guard = HookChildren::enter();
    run()
}

fn git_command(args: &[&str], git_env: &[(&str, &str)]) -> Command {
    let mut cmd = crate::git_cmd();
    cmd.args(args);
    for (key, value) in git_env {
        cmd.env(key, value);
    }
    hook_child_env(&mut cmd);
    cmd
}

fn git_line(args: &[&str]) -> Option<String> {
    let out = crate::bounded_output(&mut git_command(args, &[])).ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    let text = text.trim();
    if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

fn global_hooks_path(git_env: &[(&str, &str)]) -> Option<String> {
    // No global file, or a plain file with no hooksPath and no include:
    // git would print nothing. Skip the process.
    if !global_config_needs_git(git_env) {
        return None;
    }
    // `--includes` follows an include in the global file. `--global` alone
    // does not, so a hooks path that lives in the included file was reported
    // as unset. `--type=path` expands a leading `~`, matching `hook_git_runs`.
    let mut cmd = git_command(
        &[
            "config",
            "--global",
            "--includes",
            "--type=path",
            "--get",
            "core.hooksPath",
        ],
        git_env,
    );
    let out = crate::bounded_output(&mut cmd).ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    let text = text.trim();
    if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

/// Whether `git config --global` might name `core.hooksPath`.
/// A missing file cannot. A symlink, a directory, or a file that mentions
/// `hooksPath` or `include` can, and the caller asks git.
fn global_config_needs_git(git_env: &[(&str, &str)]) -> bool {
    let Some(path) = global_config_path(git_env) else {
        return false;
    };
    match std::fs::symlink_metadata(&path) {
        Err(_) => false,
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > 1_048_576 => {
            true
        }
        Ok(_) => std::fs::read_to_string(&path).is_ok_and(|text| config_mentions_hooks(&text)),
    }
}

fn config_mentions_hooks(text: &str) -> bool {
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower.contains("hookspath") || lower.contains("include") {
            return true;
        }
    }
    false
}

/// The one global file git reads for this environment.
/// `GIT_CONFIG_GLOBAL` replaces `~/.gitconfig`. When `~/.gitconfig` exists,
/// the XDG file is not read.
fn global_config_path(git_env: &[(&str, &str)]) -> Option<PathBuf> {
    if let Some(path) = git_env_value(git_env, "GIT_CONFIG_GLOBAL") {
        return Some(PathBuf::from(path));
    }
    if let Some(home) = git_env_value(git_env, "HOME") {
        let dot = PathBuf::from(&home).join(".gitconfig");
        if dot.is_file() {
            return Some(dot);
        }
    }
    let xdg = git_env_value(git_env, "XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| git_env_value(git_env, "HOME").map(|home| PathBuf::from(home).join(".config")));
    let path = xdg?.join("git").join("config");
    path.is_file().then_some(path)
}

fn git_env_value(git_env: &[(&str, &str)], key: &str) -> Option<String> {
    let listed = git_env
        .iter()
        .find(|(name, _)| *name == key)
        .map(|(_, value)| *value);
    let raw = match listed {
        Some(value) => value.to_string(),
        None => std::env::var(key).unwrap_or_default(),
    };
    let raw = raw.trim();
    (!raw.is_empty()).then(|| raw.to_string())
}

fn git_output(mut cmd: Command) -> Result<std::process::Output> {
    crate::bounded_output(&mut cmd).context("git-hooks: git config")
}

fn set_global_hooks_path(path: &Path, git_env: &[(&str, &str)]) -> Result<()> {
    let value = path.display().to_string();
    let out = git_output(git_command(
        &["config", "--global", "core.hooksPath", &value],
        git_env,
    ))?;
    if !out.status.success() {
        bail!("git-hooks: could not set core.hooksPath");
    }
    Ok(())
}

fn unset_global_hooks_path(git_env: &[(&str, &str)]) -> Result<()> {
    let out = git_output(git_command(
        &["config", "--global", "--unset", "core.hooksPath"],
        git_env,
    ))?;
    if !out.status.success() {
        bail!("git-hooks: could not unset core.hooksPath");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;

    use super::*;

    fn mapped<'a>(cmd: &'a Command, key: &str) -> Option<Option<&'a OsStr>> {
        cmd.get_envs()
            .find(|(name, _)| *name == OsStr::new(key))
            .map(|(_, value)| value)
    }

    #[test]
    fn the_doctor_names_a_hooks_path_that_is_not_the_onboard_one() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let ours = dir.path().join("ljos").join("git-hooks");
        let other = dir.path().join("user-hooks");
        std::fs::create_dir_all(&other).unwrap();
        let prior = "#!/bin/sh\nprintf 'user-hook\\n'\n";
        crate::install_executable(&other.join("post-commit"), prior).unwrap();
        let ours_s = ours.display().to_string();
        let other_s = other.display().to_string();

        let (ok, state) = super::hooks_state(&ours, None);
        assert!(!ok);
        assert!(state.starts_with(super::HOOKS_UNSET), "{state}");
        assert!(
            state.ends_with(&format!(", so run `{}`.", super::HOOKS_FIX)),
            "{state}"
        );
        assert_eq!(state.matches(super::HOOKS_FIX).count(), 1, "{state}");

        let (ok, state) = super::hooks_state(&ours, Some(&other_s));
        assert!(!ok, "{state}");
        assert!(state.contains(&other_s), "{state}");
        assert!(!state.contains(&ours_s), "{state}");
        assert!(
            state.ends_with(&format!(", so run `{}`.", super::HOOKS_FIX)),
            "{state}"
        );
        assert_eq!(state.matches(super::HOOKS_FIX).count(), 1, "{state}");

        super::chain_user_hooks(&other).unwrap();
        let (ok, state) = super::hooks_state(&ours, Some(&other_s));
        assert!(ok, "{state}");
        assert!(state.contains("ljos git-hook runs"), "{state}");
        let hooked = std::fs::read_to_string(other.join("post-commit")).unwrap();
        assert!(hooked.starts_with(prior), "{hooked}");
        assert_eq!(
            hooked.matches("# ljos:begin git-hook").count(),
            1,
            "{hooked}"
        );
        super::chain_user_hooks(&other).unwrap();
        assert_eq!(
            std::fs::read_to_string(other.join("post-commit")).unwrap(),
            hooked
        );
        assert!(other.join("pre-push").is_file());

        crate::install_executable_mode(&other.join("post-commit"), &hooked, 0o750).unwrap();
        super::strip_user_hooks(&other).unwrap();
        assert_eq!(
            std::fs::read_to_string(other.join("post-commit")).unwrap(),
            prior
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(other.join("post-commit"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o7777, 0o750, "the stripped hook lost its mode");
        }
        assert!(!other.join("pre-push").exists());

        let config = dir.path().join("config");
        std::fs::create_dir_all(&config).unwrap();
        crate::write_file(
            config.join("env.sh"),
            format!("export LJOS_GIT_HOOKS={}\n", other.display()),
        )
        .unwrap();
        let drift = super::env_hooks_drift(&config, &ours).expect("a drifted env file");
        assert!(drift.contains(&other_s), "{drift}");
        assert!(drift.contains(&ours_s), "{drift}");
        let (ok, state) = super::doctor_state(&ours, None, &config);
        assert!(!ok, "{state}");
        assert!(
            !state.starts_with(super::HOOKS_UNSET),
            "a mismatch stayed info: {state}"
        );
        assert!(state.contains(&other_s), "{state}");
        assert!(state.contains(&ours_s), "{state}");

        crate::write_file(
            config.join("env.sh"),
            format!("{}\n", super::HOOKS_ENV_LINE),
        )
        .unwrap();
        assert!(super::env_hooks_drift(&config, &ours).is_none());
        let body = super::hook_body("post-rewrite");
        assert!(body.contains("mktemp"), "{body}");
        assert!(body.contains("git-hook post-rewrite"), "{body}");
        assert!(body.contains("< \"$_ljos_in\""), "{body}");
        let commit = super::hook_body("post-commit");
        assert!(!commit.contains("mktemp"), "{commit}");
        assert!(commit.contains("git-hook post-commit"), "{commit}");

        super::write_owned_hooks(&ours).unwrap();
        let (ok, state) = super::hooks_state(&ours, Some(&ours_s));
        assert!(ok, "{state}");
        std::fs::remove_file(ours.join("pre-push")).unwrap();
        let (ok, state) = super::hooks_state(&ours, Some(&ours_s));
        assert!(!ok, "{state}");
        assert!(state.contains(super::HOOKS_FIX), "{state}");
    }

    /// A hook with an execute bit keeps its mode. One without gains an
    /// execute bit for its owner and each class that can read it: a 0640
    /// hook came back 0751, executable by users who cannot read it.
    #[cfg(unix)]
    #[test]
    fn chaining_a_user_hook_keeps_its_mode() {
        let _env_read = crate::test_env_read_lock();
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let prior = "#!/bin/sh\nprintf 'user-hook\\n'\n";
        for (from, want) in [
            (0o750, 0o750),
            (0o700, 0o700),
            (0o640, 0o750),
            (0o600, 0o700),
            (0o604, 0o705),
        ] {
            let hook = dir.path().join("post-commit");
            crate::install_executable_mode(&hook, prior, from).unwrap();
            super::chain_user_hooks(dir.path()).unwrap();
            let text = std::fs::read_to_string(&hook).unwrap();
            assert!(text.contains("# ljos:begin git-hook"), "{text}");
            let mode = std::fs::metadata(&hook).unwrap().permissions().mode() & 0o7777;
            assert_eq!(mode, want, "a {from:o} hook came back {mode:o}");
            let fresh = std::fs::metadata(dir.path().join("pre-push"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(fresh & 0o7777, 0o755);
        }
    }

    /// A hooks directory the user configured may itself be a symlink.
    /// Install writes into the directory it names, and uninstall removes
    /// those hooks. A dangling link is not a directory.
    #[cfg(unix)]
    #[test]
    fn a_symlinked_hooks_directory_is_followed() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        std::fs::create_dir(&target).unwrap();
        let linked = dir.path().join("hooks");
        #[expect(
            clippy::disallowed_methods,
            reason = "plants the hooks directory link this test follows"
        )]
        std::os::unix::fs::symlink(&target, &linked).unwrap();
        super::write_owned_hooks(&linked).unwrap();
        let hook = target.join("pre-commit");
        let text = std::fs::read_to_string(&hook).unwrap();
        assert!(text.contains("# ljos:begin git-hook"), "{text}");
        assert_eq!(std::fs::read_link(&linked).unwrap(), target);
        super::remove_owned_hooks(&linked).unwrap();
        assert!(std::fs::read_dir(&target).unwrap().next().is_none());
        std::fs::remove_dir(&target).unwrap();
        assert!(super::remove_owned_hooks(&linked).is_err());
    }

    /// `path`'s permission bits, setuid, setgid and sticky included.
    #[cfg(unix)]
    fn mode_of(path: &std::path::Path) -> u32 {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).unwrap().permissions().mode() & 0o7777
    }

    /// Write `text` at `path` and give it exactly `mode`. A publish drops
    /// setuid, setgid and sticky, so the fixture mode puts them back.
    #[cfg(unix)]
    fn hook_at(path: &std::path::Path, text: &str, mode: u32) {
        crate::install_executable_mode(path, text, mode).unwrap();
        crate::exe_publish::fixture_mode(path, mode);
        assert_eq!(mode_of(path), mode, "{}", path.display());
    }

    #[cfg(unix)]
    #[test]
    fn chaining_or_stripping_a_hook_drops_setuid_and_setgid() {
        let _env_read = crate::test_env_read_lock();
        let prior = "#!/bin/sh\nprintf 'user-hook\\n'\n";
        for (from, want) in [
            (0o4644, 0o755),
            (0o2640, 0o750),
            (0o4755, 0o755),
            (0o2750, 0o750),
            (0o6750, 0o750),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let hook = dir.path().join("post-commit");
            hook_at(&hook, prior, from);
            super::chain_user_hooks(dir.path()).unwrap();
            assert_eq!(mode_of(&hook), want, "chaining a {from:o} hook");
            let chained = std::fs::read_to_string(&hook).unwrap();
            hook_at(&hook, &chained, from);
            super::strip_user_hooks(dir.path()).unwrap();
            assert_eq!(std::fs::read_to_string(&hook).unwrap(), prior);
            assert_eq!(mode_of(&hook), from & 0o777, "stripping a {from:o} hook");
        }
    }

    const PRIOR: &str = "#!/bin/sh\nprintf 'user-hook\\n'\n";

    /// A hooks directory whose `pre-push` is a regular 0750 file holding
    /// `pre_push`, and whose `post-commit` links to `shared-hook`, a file
    /// holding `text` with `mode`. Returns the temp directory, the hooks
    /// directory and the link's target.
    #[cfg(unix)]
    fn linked_hooks(
        pre_push: &str,
        text: &str,
        mode: u32,
    ) -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let hooks = dir.path().join("hooks");
        std::fs::create_dir(&hooks).unwrap();
        crate::install_executable_mode(&hooks.join("pre-push"), pre_push, 0o750).unwrap();
        let target = dir.path().join("shared-hook");
        hook_at(&target, text, mode);
        #[expect(
            clippy::disallowed_methods,
            reason = "the symlinked hook these tests install and uninstall around; hook_at published its target"
        )]
        std::os::unix::fs::symlink(&target, hooks.join("post-commit")).unwrap();
        (dir, hooks, target)
    }

    /// The link still names `target`, which still holds `text` with
    /// `mode`, and `pre-push` still holds `pre_push` with 0750. No other
    /// hook was made.
    #[cfg(unix)]
    fn left_as_it_was(
        hooks: &std::path::Path,
        target: &std::path::Path,
        text: &str,
        mode: u32,
        pre_push: &str,
    ) {
        let link = hooks.join("post-commit");
        assert_eq!(std::fs::read_link(&link).unwrap(), target);
        assert_eq!(std::fs::read_to_string(target).unwrap(), text);
        assert_eq!(mode_of(target), mode, "the link's target changed mode");
        let push = hooks.join("pre-push");
        assert_eq!(std::fs::read_to_string(&push).unwrap(), pre_push);
        assert_eq!(mode_of(&push), 0o750);
        for name in HOOK_NAMES {
            if !matches!(*name, "pre-push" | "post-commit") {
                assert!(!hooks.join(name).exists(), "{name} was made");
            }
        }
    }

    /// Chaining a symlinked hook used to replace the link with a file and,
    /// when the target already held the block, leave it as it was, so
    /// uninstall then stripped a file the user never had or missed the
    /// target's block. Install now refuses any linked hook before it
    /// writes a hook, whatever the target holds or its mode.
    #[cfg(unix)]
    #[test]
    fn install_refuses_a_symlinked_hook_before_writing_any() {
        let _env_read = crate::test_env_read_lock();
        let chained = super::merge_block(PRIOR, "post-commit");
        for (text, mode) in [(PRIOR, 0o755), (PRIOR, 0o4644), (chained.as_str(), 0o4755)] {
            let (_dir, hooks, target) = linked_hooks(PRIOR, text, mode);
            let err = format!(
                "{:#}",
                super::chain_user_hooks(&hooks).expect_err("chained through a link")
            );
            assert!(err.contains("post-commit"), "{err}");
            assert!(err.contains(&target.display().to_string()), "{err}");
            assert!(
                err.contains("replace the link with a regular file"),
                "{err}"
            );
            left_as_it_was(&hooks, &target, text, mode, PRIOR);
        }
    }

    /// Uninstall rewrote a symlinked hook as a file of its own and left the
    /// block in the link's target. It now refuses a linked hook whose
    /// target contains the block before it strips any hook.
    #[cfg(unix)]
    #[test]
    fn uninstall_refuses_a_symlinked_hook_with_the_block() {
        let _env_read = crate::test_env_read_lock();
        let push = super::merge_block(PRIOR, "pre-push");
        let chained = super::merge_block(PRIOR, "post-commit");
        let (_dir, hooks, target) = linked_hooks(&push, &chained, 0o755);
        let err = format!(
            "{:#}",
            super::strip_user_hooks(&hooks).expect_err("stripped through a link")
        );
        assert!(err.contains("post-commit"), "{err}");
        assert!(err.contains(&target.display().to_string()), "{err}");
        assert!(
            err.contains("replace the link with a regular file"),
            "{err}"
        );
        left_as_it_was(&hooks, &target, &chained, 0o755, &push);
    }

    /// A linked hook without the block contains nothing from ljos, so uninstall
    /// strips the other hooks and leaves the link and its target.
    #[cfg(unix)]
    #[test]
    fn uninstall_leaves_a_symlinked_hook_without_the_block() {
        let _env_read = crate::test_env_read_lock();
        let push = super::merge_block(PRIOR, "pre-push");
        let (_dir, hooks, target) = linked_hooks(&push, PRIOR, 0o755);
        super::strip_user_hooks(&hooks).unwrap();
        let link = hooks.join("post-commit");
        assert_eq!(std::fs::read_link(&link).unwrap(), target);
        assert_eq!(std::fs::read_to_string(&target).unwrap(), PRIOR);
        assert_eq!(mode_of(&target), 0o755, "the link's target changed mode");
        let stripped = std::fs::read_to_string(hooks.join("pre-push")).unwrap();
        assert_eq!(stripped, PRIOR);
        assert!(!stripped.contains("# ljos:begin"));
        for name in HOOK_NAMES {
            if !matches!(*name, "pre-push" | "post-commit") {
                assert!(!hooks.join(name).exists(), "{name} was made");
            }
        }
    }

    /// Two ljos edits of one hook at once. Uninstall reads `post-commit`,
    /// and before it writes the stripped hook another edit appends a line
    /// through the same directory. Without the directory lock that edit
    /// finished in between and uninstall's write dropped it. With the lock
    /// it waits, reads the stripped hook, and the hook keeps both edits.
    #[cfg(unix)]
    #[test]
    fn two_concurrent_hook_edits_lose_neither() {
        let _env_read = crate::test_env_read_lock();
        struct Unhook;
        impl Drop for Unhook {
            fn drop(&mut self) {
                crate::exe_publish::set_entry_hook(None);
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let hooks = dir.path().join("hooks");
        std::fs::create_dir(&hooks).unwrap();
        let hook = hooks.join("post-commit");
        crate::install_executable(&hook, super::merge_block(PRIOR, "post-commit")).unwrap();
        let other = std::rc::Rc::new(std::cell::RefCell::new(None));
        let slot = std::rc::Rc::clone(&other);
        let expected = hook.clone();
        let shared = hooks.clone();
        crate::exe_publish::set_entry_hook(Some(Box::new(move |path| {
            if path != expected || slot.borrow().is_some() {
                return;
            }
            let hooks = shared.clone();
            let (done, finished) = std::sync::mpsc::channel();
            let edit = std::thread::spawn(move || {
                let held = crate::exe_publish::HeldDirectory::open(&hooks).unwrap();
                let entry = held.read("post-commit").unwrap().unwrap();
                let mut body = entry.bytes;
                body.extend_from_slice(b"echo other\n");
                held.publish("post-commit", &body, entry.mode).unwrap();
                let _ = done.send(());
            });
            let _ = finished.recv_timeout(std::time::Duration::from_millis(500));
            *slot.borrow_mut() = Some(edit);
        })));
        let _unhook = Unhook;
        super::strip_user_hooks(&hooks).unwrap();
        let edit = other.borrow_mut().take().expect("the other edit started");
        edit.join().unwrap();
        let text = std::fs::read_to_string(&hook).unwrap();
        assert!(
            !text.contains("# ljos:begin"),
            "uninstall's edit was lost: {text}"
        );
        assert!(
            text.contains("echo other"),
            "the other edit was lost: {text}"
        );
        assert!(text.starts_with(PRIOR), "{text}");
    }

    /// Exercise the installed script against a stand-in guard, with a real pipe
    /// supplying both hooks and a private directory for the stdin copy.
    #[cfg(unix)]
    #[test]
    fn installed_pre_push_runs_the_guard_first_and_replays_stdin() {
        let _env_read = crate::test_env_read_lock();
        use std::io::Write;
        use std::process::Stdio;
        let dir = tempfile::tempdir().unwrap();
        let hooks = dir.path().join("hooks");
        let spool = dir.path().join("spool");
        fs::create_dir(&hooks).unwrap();
        fs::create_dir(&spool).unwrap();
        let path = hooks.join("pre-push");
        let original = "#!/bin/sh\nprintf '%s\\n' \"$@\" > user.args\ncat > user.in\nexit 17";
        crate::install_executable(&path, original).unwrap();
        crate::install_executable(
            &dir.path().join("ljos"),
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > guard.args\ncat > guard.in\nexit \"$VERDICT\"\n",
        )
        .unwrap();
        chain_user_hooks(&hooks).unwrap();
        let installed = fs::read_to_string(&path).unwrap();
        chain_user_hooks(&hooks).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), installed);
        let refs = b"first ref line\nsecond ref line\n";
        for (verdict, status) in [("1", 1), ("0", 17)] {
            let mut script = crate::program("sh").unwrap();
            let mut child = script
                .arg(&path)
                .args(["origin", "remote with spaces"])
                .env("PATH", format!("{}:/usr/bin:/bin", dir.path().display()))
                .env("TMPDIR", &spool)
                .env("VERDICT", verdict)
                .current_dir(dir.path())
                .stdin(Stdio::piped())
                .spawn()
                .unwrap();
            child.stdin.take().unwrap().write_all(refs).unwrap();
            assert_eq!(child.wait().unwrap().code(), Some(status));
            assert_eq!(fs::read(dir.path().join("guard.in")).unwrap(), refs);
            assert_eq!(
                fs::read_to_string(dir.path().join("guard.args")).unwrap(),
                "git-hook\npre-push\norigin\nremote with spaces\n"
            );
            assert!(fs::read_dir(&spool).unwrap().next().is_none());
            if verdict == "1" {
                assert!(!dir.path().join("user.in").exists());
            } else {
                assert_eq!(fs::read(dir.path().join("user.in")).unwrap(), refs);
                assert_eq!(
                    fs::read_to_string(dir.path().join("user.args")).unwrap(),
                    "origin\nremote with spaces\n"
                );
            }
        }
        strip_user_hooks(&hooks).unwrap();
        strip_user_hooks(&hooks).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
    }

    #[cfg(unix)]
    #[test]
    fn installed_pre_commit_prepends_gate_and_rejects_appended_block() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let ours = dir.path().join("ours");
        let hooks = dir.path().join("hooks");
        fs::create_dir(&hooks).unwrap();
        let path = hooks.join("pre-commit");
        let original = "#!/bin/sh\nprintf 'user\\n' > user.ran\nexit 17\n";
        crate::install_executable(&path, original).unwrap();
        crate::install_executable(
            &dir.path().join("ljos"),
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > guard.args\nexit \"$VERDICT\"\n",
        )
        .unwrap();
        chain_user_hooks(&hooks).unwrap();
        let installed = fs::read_to_string(&path).unwrap();
        assert!(
            installed.starts_with("#!/bin/sh\n# ljos:begin"),
            "{installed}"
        );
        assert!(installed.ends_with("exit 17\n"), "{installed}");
        chain_user_hooks(&hooks).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), installed);

        for (verdict, status) in [("1", 1), ("0", 17)] {
            let _ = fs::remove_file(dir.path().join("user.ran"));
            let out = crate::program("sh")
                .unwrap()
                .arg(&path)
                .env("PATH", format!("{}:/usr/bin:/bin", dir.path().display()))
                .env("VERDICT", verdict)
                .current_dir(dir.path())
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(status), "{out:?}");
            assert_eq!(
                fs::read_to_string(dir.path().join("guard.args")).unwrap(),
                "git-hook\npre-commit\n"
            );
            assert_eq!(dir.path().join("user.ran").exists(), verdict == "0");
        }

        let hooks_s = hooks.display().to_string();
        let appended = format!("#!/bin/sh\nexit 17\n{}", super::hook_block("pre-commit"));
        crate::install_executable(&path, &appended).unwrap();
        assert!(!carries_block(&appended, "pre-commit"));
        assert!(!super::hooks_state(&ours, Some(&hooks_s)).0);
        chain_user_hooks(&hooks).unwrap();
        assert!(super::hooks_state(&ours, Some(&hooks_s)).0);
        let repaired = fs::read_to_string(&path).unwrap();
        assert!(
            repaired.starts_with("#!/bin/sh\n# ljos:begin"),
            "{repaired}"
        );
        assert!(repaired.ends_with("exit 17\n"), "{repaired}");

        let py = "#!/usr/bin/python3\nprint(1)\n";
        crate::install_executable(&path, py).unwrap();
        let err = format!("{:#}", chain_user_hooks(&hooks).unwrap_err());
        assert!(err.contains("pre-commit") && err.contains("shell"), "{err}");
        assert_eq!(fs::read_to_string(&path).unwrap(), py);
    }

    #[cfg(unix)]
    #[test]
    fn installed_post_rewrite_replays_stdin_and_cleans_up_temp_file() {
        let _env_read = crate::test_env_read_lock();
        use std::io::Write;
        use std::process::Stdio;
        let dir = tempfile::tempdir().unwrap();
        let hooks = dir.path().join("hooks");
        let spool = dir.path().join("spool");
        fs::create_dir(&hooks).unwrap();
        fs::create_dir(&spool).unwrap();
        let path = hooks.join("post-rewrite");
        let original = "#!/bin/sh\nprintf '%s\\n' \"$@\" > user.args\ncat > user.in\n";
        crate::install_executable(&path, original).unwrap();
        crate::install_executable(
            &dir.path().join("ljos"),
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > guard.args\ncat > guard.in\n",
        )
        .unwrap();
        chain_user_hooks(&hooks).unwrap();
        let pairs =
            b"1111111111111111111111111111111111111111 2222222222222222222222222222222222222222\n";
        let mut script = crate::program("sh").unwrap();
        let mut child = script
            .arg(&path)
            .arg("amend")
            .env("PATH", format!("{}:/usr/bin:/bin", dir.path().display()))
            .env("TMPDIR", &spool)
            .current_dir(dir.path())
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(pairs).unwrap();
        assert!(child.wait().unwrap().success());
        assert_eq!(fs::read(dir.path().join("guard.in")).unwrap(), pairs);
        assert_eq!(fs::read(dir.path().join("user.in")).unwrap(), pairs);
        assert_eq!(
            fs::read_to_string(dir.path().join("user.args")).unwrap(),
            "amend\n"
        );
        assert!(
            fs::read_dir(&spool).unwrap().next().is_none(),
            "post-rewrite leaked a temp file in TMPDIR"
        );
    }

    #[cfg(unix)]
    #[test]
    fn chain_user_hooks_only_chains_active_hooks_and_prunes_stale_noops() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let ours = dir.path().join("ours");
        let hooks = dir.path().join("hooks");
        fs::create_dir(&hooks).unwrap();
        let lfs_user = "#!/bin/sh\necho lfs\n";
        crate::install_executable(
            &hooks.join("post-checkout"),
            format!("{lfs_user}{}", super::hook_block("post-checkout")),
        )
        .unwrap();
        crate::install_executable(
            &hooks.join("fsmonitor-watchman"),
            format!("#!/bin/sh\n{}", super::hook_block("fsmonitor-watchman")),
        )
        .unwrap();
        chain_user_hooks(&hooks).unwrap();
        let hooks_s = hooks.display().to_string();
        assert!(super::hooks_state(&ours, Some(&hooks_s)).0);
        for &name in ACTIVE_HOOK_NAMES {
            assert!(hooks.join(name).is_file(), "missing active hook {name}");
        }
        assert!(
            !hooks.join("fsmonitor-watchman").exists(),
            "stale no-op stub was not pruned"
        );
        assert!(!hooks.join("p4-changelist").exists());
        assert!(!hooks.join("reference-transaction").exists());
        assert_eq!(
            fs::read_to_string(hooks.join("post-checkout")).unwrap(),
            lfs_user
        );
    }

    #[cfg(unix)]
    #[test]
    fn pre_push_reports_why_when_mktemp_fails() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let hooks = dir.path().join("hooks");
        let fake = dir.path().join("fake");
        fs::create_dir(&hooks).unwrap();
        fs::create_dir(&fake).unwrap();
        crate::install_executable(&fake.join("mktemp"), "#!/bin/sh\nexit 1\n").unwrap();
        chain_user_hooks(&hooks).unwrap();
        let out = crate::program("sh")
            .unwrap()
            .arg(hooks.join("pre-push"))
            .arg("origin")
            .env("PATH", format!("{}:/usr/bin:/bin", fake.display()))
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("nothing was pushed"), "{err}");
    }

    #[cfg(unix)]
    #[test]
    fn install_preserves_pre_push_hooks_with_other_interpreters() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pre-push");
        for shebang in [
            "#!/usr/bin/python3",
            "#!/usr/bin/env python3",
            "#!/usr/bin/env -S python3 -B",
            "#!/usr/bin/fish",
        ] {
            let source = format!("{shebang}\nprint(123)\n");
            crate::install_executable_mode(&path, source.as_bytes(), 0o750).unwrap();
            let err = format!("{:#}", chain_user_hooks(dir.path()).unwrap_err());
            assert!(err.contains("pre-push") && err.contains("shell"), "{err}");
            assert_eq!(fs::read(&path).unwrap(), source.as_bytes());
            assert_eq!(mode_of(&path), 0o750);
            assert!(!dir.path().join("pre-commit").exists());
            assert!(!carries_block(
                &format!("{shebang}\n{}", hook_block("pre-push")),
                "pre-push"
            ));
        }
        for shebang in [
            "#!/bin/sh -e",
            "#!/usr/bin/env bash",
            "#!/usr/bin/env -S dash -e",
        ] {
            let source = format!("{shebang}\nexit 0\n");
            crate::install_executable(&path, source.as_bytes()).unwrap();
            chain_user_hooks(dir.path()).unwrap();
            strip_user_hooks(dir.path()).unwrap();
            assert_eq!(fs::read(&path).unwrap(), source.as_bytes());
        }
    }

    /// The `pre-push` block a build before 64e489f5 wrote. `|| true`
    /// drops the gate's refusal, so git pushes anyway.
    const OLD_PRE_PUSH: &str = "# ljos:begin git-hook\n\
        if command -v ljos >/dev/null 2>&1; then\n\
        \tljos git-hook pre-push \"$@\" >&2 || true\n\
        else\n\
        \t'/usr/local/bin/ljos' git-hook pre-push \"$@\" >&2 || true\n\
        fi\n\
        # ljos:end git-hook\n";

    #[test]
    fn the_doctor_fails_a_pre_push_stub_that_drops_a_refusal() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let ours = dir.path().join("git-hooks");
        let ours_s = ours.display().to_string();
        let config = dir.path().join("config");
        super::write_owned_hooks(&ours).unwrap();
        let (ok, state) = super::doctor_state(&ours, Some(&ours_s), &config);
        assert!(ok, "{state}");

        let fresh = super::hook_body("pre-push");
        let stale = fresh.replace(&super::hook_block("pre-push"), OLD_PRE_PUSH);
        assert_ne!(stale, fresh);
        crate::install_executable(&ours.join("pre-push"), &stale).unwrap();
        let (ok, state) = super::doctor_state(&ours, Some(&ours_s), &config);
        assert!(!ok, "a stale pre-push stub passed: {state}");
        assert!(state.contains("pre-push stub predates"), "{state}");
        assert_eq!(state.matches(super::HOOKS_FIX).count(), 1, "{state}");

        let moved = fresh.replace(
            &super::shell_quote(&super::ljos_executable()),
            "'/opt/other/ljos'",
        );
        assert_ne!(moved, fresh);
        crate::install_executable(&ours.join("pre-push"), moved).unwrap();
        let (ok, state) = super::doctor_state(&ours, Some(&ours_s), &config);
        assert!(ok, "another fallback path failed the row: {state}");

        let user = dir.path().join("user-hooks");
        super::chain_user_hooks(&user).unwrap();
        let user_s = user.display().to_string();
        let prior = format!("#!/bin/sh\necho mine\n{OLD_PRE_PUSH}");
        crate::install_executable(&user.join("pre-push"), &prior).unwrap();
        let (ok, state) = super::hooks_state(&ours, Some(&user_s));
        assert!(!ok, "a stale user block passed: {state}");
        assert!(state.contains("pre-push hook's ljos block"), "{state}");
        super::chain_user_hooks(&user).unwrap();
        let (ok, state) = super::hooks_state(&ours, Some(&user_s));
        assert!(ok, "install left the stale block: {state}");
        let hooked = std::fs::read_to_string(user.join("pre-push")).unwrap();
        assert!(hooked.starts_with("#!/bin/sh\n# ljos:begin"), "{hooked}");
        assert!(hooked.ends_with("echo mine\n"), "{hooked}");
        assert_eq!(hooked.matches("# ljos:begin git-hook").count(), 1);
        assert!(!hooked.contains("\"$@\" >&2 || true"), "{hooked}");
        let appended = format!("#!/bin/sh\nexit 17\n{}", super::hook_block("pre-push"));
        crate::install_executable(&user.join("pre-push"), &appended).unwrap();
        assert!(!super::hooks_state(&ours, Some(&user_s)).0);
        super::chain_user_hooks(&user).unwrap();
        assert!(super::hooks_state(&ours, Some(&user_s)).0);
        let upgraded = fs::read_to_string(user.join("pre-push")).unwrap();
        assert_eq!(upgraded.matches(BLOCK_BEGIN).count(), 1);
        assert!(upgraded.ends_with("exit 17\n"));
    }

    const STALE_PRE_PUSH: &str = "# ljos:begin git-hook\n\
        if command -v ljos >/dev/null 2>&1; then\n\
        \tljos git-hook pre-push \"$@\" >&2 || true\n\
        else\n\
        \t'/usr/local/bin/ljos' git-hook pre-push \"$@\" >&2 || true\n\
        fi\n\
        # ljos:end git-hook\n";

    struct Cwd(std::path::PathBuf);

    impl Drop for Cwd {
        fn drop(&mut self) {
            let _ = std::env::set_current_dir(&self.0);
        }
    }

    fn git_ok(repo: &std::path::Path, args: &[&str]) {
        let out = crate::program("git")
            .unwrap()
            .args(args)
            .current_dir(repo)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// `core.hooksPath` is the hook git runs. A stale `$GIT_DIR/hooks`
    /// file does not make a current managed pre-push drop the refusal, and
    /// a blocking refusal stays an error either way.
    #[test]
    fn a_managed_hook_propagates_a_refusal_a_stale_repo_hook_does_not_drop() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        git_ok(&repo, &["init", "-q"]);
        let managed = repo.join("managed-hooks");
        std::fs::create_dir_all(&managed).unwrap();
        let current = super::hook_block("pre-push");
        crate::install_executable(&managed.join("pre-push"), current).unwrap();
        let repo_hook = repo.join(".git/hooks/pre-push");
        crate::install_executable(&repo_hook, STALE_PRE_PUSH).unwrap();
        git_ok(
            &repo,
            &["config", "--local", "core.hooksPath", "managed-hooks"],
        );
        let _cwd = Cwd(std::env::current_dir().unwrap());
        std::env::set_current_dir(&repo).unwrap();

        assert!(
            super::dropped_refusal("pre-push").is_none(),
            "a current managed hook was judged by the stale repository file"
        );
        let refused = anyhow!("sitting-gate: protected push has no settled consensus");
        let blocked = super::deliver_refusal("pre-push", anyhow!("{refused:#}"), true);
        let err = blocked.expect_err("a blocking refusal must stop the push");
        assert!(!format!("{err:#}").contains("drops its refusal"), "{err:#}");
        let wrapped = super::dropped("pre-push", anyhow!("{refused:#}"));
        assert!(
            !format!("{wrapped:#}").contains("drops its refusal"),
            "{wrapped:#}"
        );

        crate::install_executable(&managed.join("pre-push"), STALE_PRE_PUSH).unwrap();
        let why = super::dropped_refusal("pre-push").expect("the managed hook drops the exit");
        assert!(why.contains("drops its refusal"), "{why}");
        assert!(why.contains("managed-hooks/pre-push"), "{why}");
        let advisory = super::deliver_refusal("pre-push", anyhow!("{refused:#}"), false);
        assert!(
            advisory.is_ok(),
            "an ordinary checkout still labels the refusal"
        );
        let blocked = super::deliver_refusal("pre-push", anyhow!("{refused:#}"), true);
        assert!(
            blocked.is_err(),
            "a stale script does not turn a blocking refusal into success"
        );
        let wrapped = format!("{:#}", super::dropped("pre-push", anyhow!("{refused:#}")));
        assert!(wrapped.contains("drops its refusal"), "{wrapped}");
        assert!(wrapped.contains("settled consensus"), "{wrapped}");
    }

    fn git_text(repo: &std::path::Path, args: &[&str]) -> String {
        let out = crate::program("git")
            .unwrap()
            .args(args)
            .current_dir(repo)
            .env("GIT_AUTHOR_NAME", "Tester")
            .env("GIT_AUTHOR_EMAIL", "tester@example.com")
            .env("GIT_COMMITTER_NAME", "Tester")
            .env("GIT_COMMITTER_EMAIL", "tester@example.com")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }

    /// A tilde `core.hooksPath` is the hook git runs, from a subdirectory
    /// of a linked worktree. A relative value is joined to the work tree,
    /// not the cwd. With the setting unset, the shared git dir's hook is
    /// the one that runs.
    #[test]
    fn a_tilde_hooks_path_is_the_hook_from_a_worktree_subdirectory() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let hooks = home.join("managed-hooks");
        std::fs::create_dir_all(&hooks).unwrap();
        crate::with_env_mutation(|| unsafe {
            std::env::set_var("HOME", &home);
        });
        crate::install_executable(&hooks.join("pre-push"), super::hook_block("pre-push")).unwrap();

        let main = dir.path().join("main");
        std::fs::create_dir_all(&main).unwrap();
        git_text(&main, &["init", "-q", "-b", "main"]);
        crate::write_file(main.join("README"), b"hi\n").unwrap();
        git_text(&main, &["add", "README"]);
        git_text(&main, &["commit", "-q", "-m", "init"]);
        let linked = dir.path().join("linked");
        git_text(
            &main,
            &["worktree", "add", "-q", linked.to_str().unwrap(), "HEAD"],
        );
        let sub = linked.join("sub").join("deep");
        std::fs::create_dir_all(&sub).unwrap();
        let common = std::path::PathBuf::from(git_text(
            &linked,
            &["rev-parse", "--git-path", "hooks/pre-push"],
        ));
        assert!(common.is_absolute(), "{}", common.display());
        crate::install_executable(&common, STALE_PRE_PUSH).unwrap();
        git_text(
            &linked,
            &["config", "--local", "core.hooksPath", "~/managed-hooks"],
        );

        let _cwd = Cwd(std::env::current_dir().unwrap());
        std::env::set_current_dir(&sub).unwrap();
        let ran = super::hook_git_runs("pre-push").unwrap();
        assert!(ran.is_absolute(), "{}", ran.display());
        assert!(
            !ran.components()
                .any(|part| part.as_os_str().to_string_lossy().starts_with('~')),
            "{}",
            ran.display()
        );
        assert_eq!(
            std::fs::canonicalize(&ran).unwrap(),
            std::fs::canonicalize(hooks.join("pre-push")).unwrap()
        );
        assert!(
            super::dropped_refusal("pre-push").is_none(),
            "a current tilde hook was missed and the stale common hook was read"
        );

        crate::install_executable(&hooks.join("pre-push"), STALE_PRE_PUSH).unwrap();
        let why = super::dropped_refusal("pre-push").expect("the expanded hook drops the exit");
        assert!(why.contains("drops its refusal"), "{why}");
        assert!(why.contains(&ran.display().to_string()), "{why}");
        let blocked = super::deliver_refusal(
            "pre-push",
            anyhow!("sitting-gate: protected push has no settled consensus"),
            true,
        );
        assert!(
            blocked.is_err(),
            "a stale tilde hook does not turn a blocking refusal into success"
        );

        git_text(&sub, &["config", "--local", "--unset", "core.hooksPath"]);
        let shared = super::hook_git_runs("pre-push").unwrap();
        assert_eq!(
            std::fs::canonicalize(&shared).unwrap(),
            std::fs::canonicalize(&common).unwrap()
        );
        let why = super::dropped_refusal("pre-push").expect("the common hook drops the exit");
        assert!(why.contains("drops its refusal"), "{why}");

        let top_hooks = linked.join("repo-hooks");
        std::fs::create_dir_all(&top_hooks).unwrap();
        crate::install_executable(&top_hooks.join("pre-push"), super::hook_block("pre-push"))
            .unwrap();
        let wrong = sub.join("repo-hooks");
        std::fs::create_dir_all(&wrong).unwrap();
        crate::install_executable(&wrong.join("pre-push"), STALE_PRE_PUSH).unwrap();
        git_text(&sub, &["config", "--local", "core.hooksPath", "repo-hooks"]);
        let relative = super::hook_git_runs("pre-push").unwrap();
        assert_eq!(
            std::fs::canonicalize(&relative).unwrap(),
            std::fs::canonicalize(top_hooks.join("pre-push")).unwrap()
        );
        assert!(
            super::dropped_refusal("pre-push").is_none(),
            "a relative core.hooksPath was joined to the cwd"
        );
    }

    struct RestoreCall(Option<crate::CallConversation>);

    impl Drop for RestoreCall {
        fn drop(&mut self) {
            if let Some(bound) = self.0.take() {
                crate::rebind_call_conversation(bound);
            }
        }
    }

    fn seat_for_holds(conversation: Option<&str>) -> crate::PathGuard {
        let tracker = std::env::var_os("XDG_RUNTIME_DIR")
            .map(std::path::PathBuf::from)
            .unwrap()
            .join("empty-tracker");
        std::fs::create_dir_all(&tracker).unwrap();
        let bin = tracker.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        crate::install_executable(&bin.join("vissue"), "#!/bin/sh\nexit 1\n").unwrap();
        crate::with_env_mutation(|| unsafe {
            std::env::set_var("LJOS_SEAT", "inky");
            std::env::set_var("VISSUE_ROOT", &tracker);
            std::env::set_var("ISSUE_ROOT", &tracker);
            std::env::set_var("VISSUE_NO_ROUTE", "1");
            match conversation {
                Some(id) => {
                    std::env::set_var("CURSOR_AGENT", "1");
                    std::env::set_var("CURSOR_CONVERSATION_ID", id);
                }
                None => {
                    std::env::remove_var("CURSOR_AGENT");
                    std::env::remove_var("CURSOR_CONVERSATION_ID");
                }
            }
        });
        crate::seat_resolve::reset_for_test();
        crate::prepend_path(&bin)
    }

    fn write_rival(assignee: &str, issue: &str, conversation: &str) {
        let holder = crate::holder_name();
        crate::write_hold(&holder, &holder, "nimtasks-q8t7");
        let ours = crate::runtime_dir().join(format!("hold-{holder}"));
        let text = fs::read_to_string(&ours).unwrap();
        let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
        assert!(lines.len() >= 9, "{text}");
        lines[0] = assignee.to_string();
        lines[4] = "2099-01-01T00:00:00Z".to_string();
        lines[5] = issue.to_string();
        lines[8] = conversation.to_string();
        crate::write_file(
            crate::runtime_dir().join("hold-rival"),
            format!("{}\n", lines.join("\n")),
        )
        .unwrap();
    }

    fn stamp_hold(file: &str, assignee: &str, issue: &str, conversation: &str, since: &str) {
        let holder = crate::holder_name();
        crate::write_hold(&holder, &holder, issue);
        let ours = crate::runtime_dir().join(format!("hold-{holder}"));
        let text = fs::read_to_string(&ours).unwrap();
        let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
        assert!(lines.len() >= 9, "{text}");
        lines[0] = assignee.to_string();
        lines[4] = since.to_string();
        lines[5] = issue.to_string();
        lines[8] = conversation.to_string();
        std::fs::remove_file(&ours).unwrap();
        crate::write_file(
            crate::runtime_dir().join(file),
            format!("{}\n", lines.join("\n")),
        )
        .unwrap();
    }

    fn retarget_hold(file: &str, pid: u32, comm: &str) {
        let path = crate::runtime_dir().join(file);
        let text = fs::read_to_string(&path).unwrap();
        let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
        lines[2] = pid.to_string();
        lines[3] = comm.to_string();
        crate::write_file(&path, format!("{}\n", lines.join("\n"))).unwrap();
    }

    fn install_vissue_cards(rows: &[(&str, &str, &str)]) {
        let root = std::path::PathBuf::from(std::env::var_os("VISSUE_ROOT").unwrap());
        let mut body = String::from("#!/bin/sh\ncase \"$2\" in\n");
        for (id, state, by) in rows {
            body.push_str("  ");
            body.push_str(id);
            body.push_str(")\n    printf '%s\\n' '");
            body.push_str(&format!(
                "{{\"id\":\"{id}\",\"state\":\"{state}\",\"claimed_by\":\"{by}\"}}"
            ));
            body.push_str("'\n    ;;\n");
        }
        body.push_str("  *) exit 1 ;;\nesac\n");
        crate::install_executable(&root.join("bin").join("vissue"), body).unwrap();
    }

    /// Drop a booked issue when the test ends, including on a panic.
    struct Book(String);

    impl Book {
        fn remember(id: &str) -> Self {
            crate::bookkeep::remember_issue(id);
            Self(id.to_string())
        }
    }

    impl Drop for Book {
        fn drop(&mut self) {
            crate::bookkeep::note_finished(&self.0);
        }
    }

    struct RestoreAncestry;

    impl Drop for RestoreAncestry {
        fn drop(&mut self) {
            crate::act_for_ancestry(None);
        }
    }

    /// The nearest live ancestor that is not a session process.
    fn live_ancestor() -> Option<(u32, String)> {
        let mut pid = std::process::id();
        for _ in 0..16 {
            let (parent, _) = crate::parent_and_comm(pid)?;
            if parent <= 1 {
                return None;
            }
            let (_, comm) = crate::parent_and_comm(parent)?;
            if !crate::is_session(&comm) && crate::proc_tree::environ(parent).is_some() {
                return Some((parent, comm));
            }
            pid = parent;
        }
        None
    }

    /// Two live holds. The newer one belongs to another project. Without a
    /// conversation id the process match would name that project; the
    /// pre-push check stays on this seat's hold.
    #[test]
    fn a_concurrent_holder_does_not_name_the_pre_push_ticket() {
        let _env = crate::test_env_lock();
        let _bound = RestoreCall(Some(crate::call_conversation()));
        crate::rebind_call_conversation(crate::CallConversation::Unbound);
        let _path = seat_for_holds(None);
        write_rival("rival-holder", "other-proj-1", "conv-rival-m2id");
        assert_eq!(
            crate::live_held_issue()
                .as_ref()
                .map(|(issue, _)| issue.as_str()),
            Some("other-proj-1"),
            "the setup must reproduce the ancestry hijack"
        );
        assert_eq!(
            crate::seat_held_issue().as_deref(),
            Some("nimtasks-q8t7"),
            "the local guard names this seat's hold"
        );
        let _push = crate::PushCheck::enter();
        assert_eq!(super::sitting_for_push(), "nimtasks-q8t7");
    }

    /// The calling conversation's hold wins over a newer hold of the same
    /// seat that another conversation took.
    #[test]
    fn the_pre_push_ticket_follows_the_calling_conversation() {
        let _env = crate::test_env_lock();
        let _bound = RestoreCall(Some(crate::call_conversation()));
        crate::rebind_call_conversation(crate::CallConversation::Unbound);
        let id = "conv-ours-m2id-aaaa";
        let _path = seat_for_holds(Some(id));
        let holder = crate::holder_name();
        write_rival(&holder, "other-proj-1", "conv-rival-m2id-bbbb");
        assert_eq!(crate::seat_held_issue().as_deref(), Some("nimtasks-q8t7"));
        assert_eq!(
            crate::live_held_issue()
                .as_ref()
                .map(|(issue, _)| issue.as_str()),
            Some("nimtasks-q8t7")
        );
        let _push = crate::PushCheck::enter();
        assert_eq!(super::sitting_for_push(), "nimtasks-q8t7");
    }

    /// A newer bare-seat hold does not name a tagged conversation's push,
    /// whether or not this conversation holds a ticket of its own.
    #[test]
    fn a_bare_seat_hold_does_not_name_a_tagged_conversations_push() {
        let _env = crate::test_env_lock();
        let _bound = RestoreCall(Some(crate::call_conversation()));
        crate::rebind_call_conversation(crate::CallConversation::Unbound);
        let id = "conv-ours-m2id-bare";
        let _path = seat_for_holds(Some(id));
        let holder = crate::holder_name();
        let seat = crate::seat_name();
        assert_ne!(
            holder, seat,
            "a tagged conversation holds as SEAT@TAG, not the bare seat"
        );
        stamp_hold(
            "hold-ours",
            &holder,
            "nimtasks-q8t7",
            id,
            "2099-01-01T00:00:00Z",
        );
        stamp_hold(
            "hold-bare",
            &seat,
            "other-proj-bare",
            "",
            "2099-06-01T00:00:00Z",
        );
        assert_eq!(crate::seat_held_issue().as_deref(), Some("other-proj-bare"));
        let _push = crate::PushCheck::enter();
        assert_eq!(super::sitting_for_push(), "nimtasks-q8t7");
        std::fs::remove_file(crate::runtime_dir().join("hold-ours")).unwrap();
        assert_eq!(crate::seat_held_issue().as_deref(), Some("other-proj-bare"));
        if let Some(stale) = crate::bookkeep::open_issue() {
            crate::bookkeep::note_finished(&stale);
        }
        assert_eq!(super::sitting_for_push(), "");
        let _book = Book::remember("nimtasks-booked");
        assert_eq!(super::sitting_for_push(), "nimtasks-booked");
    }

    /// A Codex thread holds as `SEAT@TAG` with no Cursor conversation id.
    /// The seat-wide list still sees a newer bare-seat hold. The pre-push
    /// check stays on this thread's hold, and on the book when it holds none.
    #[test]
    fn a_codex_thread_does_not_take_a_bare_seat_hold() {
        let _env = crate::test_env_lock();
        let _bound = RestoreCall(Some(crate::call_conversation()));
        crate::rebind_call_conversation(crate::CallConversation::Unbound);
        let _path = seat_for_holds(None);
        let thread = "0199a1b2-codex-m2id";
        crate::with_env_mutation(|| unsafe {
            std::env::set_var("CODEX_THREAD_ID", thread);
            std::env::remove_var("CURSOR_AGENT");
            std::env::remove_var("CURSOR_CONVERSATION_ID");
        });
        crate::seat_resolve::reset_for_test();
        assert!(crate::cursor_conversation().is_none());
        let holder = crate::holder_name();
        let seat = crate::seat_name();
        assert_ne!(
            holder, seat,
            "a Codex thread holds as SEAT@TAG, not the bare seat"
        );
        stamp_hold(
            "hold-ours",
            &holder,
            "nimtasks-q8t7",
            "",
            "2099-01-01T00:00:00Z",
        );
        stamp_hold(
            "hold-bare",
            &seat,
            "other-proj-bare",
            "",
            "2099-06-01T00:00:00Z",
        );
        assert_eq!(crate::seat_held_issue().as_deref(), Some("other-proj-bare"));
        let _push = crate::PushCheck::enter();
        assert_eq!(super::sitting_for_push(), "nimtasks-q8t7");
        std::fs::remove_file(crate::runtime_dir().join("hold-ours")).unwrap();
        assert_eq!(crate::seat_held_issue().as_deref(), Some("other-proj-bare"));
        if let Some(stale) = crate::bookkeep::open_issue() {
            crate::bookkeep::note_finished(&stale);
        }
        assert_eq!(super::sitting_for_push(), "");
        let _book = Book::remember("nimtasks-booked");
        assert_eq!(super::sitting_for_push(), "nimtasks-booked");
    }

    /// `CURSOR_AGENT` with no conversation id is not a seat hold, and the
    /// in-process book does not fill that gap.
    #[test]
    fn an_unattributed_cursor_agent_holds_no_pre_push_ticket() {
        let _env = crate::test_env_lock();
        let _bound = RestoreCall(Some(crate::call_conversation()));
        crate::rebind_call_conversation(crate::CallConversation::Unbound);
        let _path = seat_for_holds(None);
        crate::with_env_mutation(|| unsafe {
            std::env::set_var("CURSOR_AGENT", "1");
            std::env::remove_var("CURSOR_CONVERSATION_ID");
        });
        crate::seat_resolve::reset_for_test();
        assert!(crate::cursor_agent_without_id());
        let holder = crate::holder_name();
        crate::write_hold(&holder, &holder, "nimtasks-q8t7");
        assert_eq!(crate::seat_held_issue().as_deref(), Some("nimtasks-q8t7"));
        let _book = Book::remember("nimtasks-booked");
        let _push = crate::PushCheck::enter();
        assert_eq!(super::sitting_for_push(), "");
    }

    /// An unusable call id is not repaired by a live seat hold or by the book.
    #[test]
    fn an_unusable_conversation_holds_no_pre_push_ticket() {
        let _env = crate::test_env_lock();
        let _bound = RestoreCall(Some(crate::call_conversation()));
        crate::rebind_call_conversation(crate::CallConversation::Unusable);
        let _path = seat_for_holds(Some("conv-unusable-m2id"));
        let holder = crate::holder_name();
        crate::write_hold(&holder, &holder, "nimtasks-q8t7");
        assert_eq!(crate::seat_held_issue().as_deref(), Some("nimtasks-q8t7"));
        let _book = Book::remember("nimtasks-booked");
        let _push = crate::PushCheck::enter();
        assert_eq!(super::sitting_for_push(), "");
        crate::rebind_call_conversation(crate::CallConversation::UnusableOther);
        assert_eq!(super::sitting_for_push(), "");
    }

    /// A subagent keeps the sitting on its parent's process. A newer
    /// bare-seat hold of this process is not that sitting.
    #[test]
    fn a_subagent_inherits_its_parent_sitting_not_a_bare_seat_hold() {
        let _env = crate::test_env_lock();
        let _bound = RestoreCall(Some(crate::call_conversation()));
        crate::rebind_call_conversation(crate::CallConversation::Unbound);
        let id = "sand-subagent-m2id0001";
        let _path = seat_for_holds(Some(id));
        assert!(crate::subagent_id(id));
        let holder = crate::holder_name();
        let seat = crate::seat_name();
        assert_ne!(holder, seat, "a subagent holds as SEAT@TAG");
        let _ancestry = RestoreAncestry;
        let parent = live_ancestor();
        #[cfg(target_os = "linux")]
        assert!(parent.is_some(), "a linux process has a live ancestor");
        if let Some((pid, comm)) = parent.as_ref() {
            crate::act_for_ancestry(Some(vec![(*pid, "cursor-agent".to_string())]));
            stamp_hold(
                "hold-parent",
                "inky@parent",
                "nimtasks-parent",
                "conv-parent-m2id-aaaa",
                "2099-01-01T00:00:00Z",
            );
            retarget_hold("hold-parent", *pid, comm);
        }
        stamp_hold(
            "hold-bare",
            &seat,
            "other-proj-bare",
            "",
            "2099-06-01T00:00:00Z",
        );
        let (_, self_comm) = crate::parent_and_comm(std::process::id()).expect("this process");
        retarget_hold("hold-bare", std::process::id(), &self_comm);
        assert_eq!(crate::seat_held_issue().as_deref(), Some("other-proj-bare"));
        let _push = crate::PushCheck::enter();
        let ticket = super::sitting_for_push();
        assert_ne!(ticket, "other-proj-bare");
        if parent.is_some() {
            assert_eq!(ticket, "nimtasks-parent");
        }
    }

    /// A newer `DONE` or reassigned hold does not hide an older open sitting.
    #[test]
    fn a_newer_closed_hold_does_not_shadow_an_open_sitting() {
        let _env = crate::test_env_lock();
        let _bound = RestoreCall(Some(crate::call_conversation()));
        crate::rebind_call_conversation(crate::CallConversation::Unbound);
        let id = "conv-ours-m2id-open";
        let _path = seat_for_holds(Some(id));
        let holder = crate::holder_name();
        install_vissue_cards(&[
            ("nimtasks-m2id-moved", "STARTED", "rival"),
            ("nimtasks-m2id-done", "DONE", &holder),
            ("nimtasks-m2id-open", "STARTED", &holder),
        ]);
        stamp_hold(
            "hold-open",
            &holder,
            "nimtasks-m2id-open",
            id,
            "2099-01-01T00:00:00Z",
        );
        stamp_hold(
            "hold-done",
            &holder,
            "nimtasks-m2id-done",
            id,
            "2099-02-01T00:00:00Z",
        );
        stamp_hold(
            "hold-moved",
            &holder,
            "nimtasks-m2id-moved",
            id,
            "2099-03-01T00:00:00Z",
        );
        assert_eq!(
            crate::seat_held_issue().as_deref(),
            Some("nimtasks-m2id-moved")
        );
        assert_eq!(
            crate::live_held_issues()
                .first()
                .map(|(issue, _)| issue.as_str()),
            Some("nimtasks-m2id-moved")
        );
        let _push = crate::PushCheck::enter();
        assert_eq!(super::sitting_for_push(), "nimtasks-m2id-open");
    }

    /// A release-bound pre-push (`expected = Some(id)`) uses the same
    /// conversation-bound hold candidates as an ordinary push. A non-Cursor
    /// caller sharing a process ancestor with another conversation's live
    /// hold is refused, and a bare hold does not match a tagged tracker claim.
    #[test]
    fn a_release_ticket_push_refuses_an_ancestry_only_hold_for_non_cursor_callers() {
        let _env = crate::test_env_lock();
        let _bound = RestoreCall(Some(crate::call_conversation()));
        crate::rebind_call_conversation(crate::CallConversation::Unbound);
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&repo).unwrap();
        git_text(&repo, &["init", "-q", "-b", "develop"]);
        crate::write_file(repo.join("README"), b"hi\n").unwrap();
        git_text(&repo, &["add", "README"]);
        git_text(&repo, &["commit", "-q", "-m", "init"]);
        let sha = git_text(&repo, &["rev-parse", "HEAD"]);
        let refs = format!("refs/heads/develop {sha} refs/heads/develop {sha}\n");
        let _path = seat_for_holds(None);
        crate::with_env_mutation(|| unsafe {
            std::env::set_var("HOME", &home);
            std::env::set_var("XDG_CONFIG_HOME", home.join(".config"));
            std::env::remove_var("CODEX_THREAD_ID");
        });
        crate::seat_resolve::reset_for_test();
        let _cwd = Cwd(std::env::current_dir().unwrap());
        std::env::set_current_dir(&repo).unwrap();

        let issue = "proj-rel-m2id";
        install_vissue_cards(&[(issue, "STARTED", "inky@rival")]);
        stamp_hold(
            "hold-rival",
            "inky@rival",
            issue,
            "conv-rival-m2id",
            "2099-01-01T00:00:00Z",
        );
        let _ancestry = RestoreAncestry;
        let (_, self_comm) = crate::parent_and_comm(std::process::id()).expect("this process");
        crate::act_for_ancestry(Some(vec![(std::process::id(), self_comm.clone())]));
        retarget_hold("hold-rival", std::process::id(), &self_comm);
        assert_eq!(
            crate::live_held_issue()
                .as_ref()
                .map(|(held, _)| held.as_str()),
            Some(issue),
            "the setup must reproduce the ancestry hijack"
        );
        let err = super::gate_runner("pre-push", &refs, Some(issue))
            .expect_err("ancestry-only hold must not clear a release-ticket push");
        let msg = format!("{err:#}");
        assert!(msg.contains("release ticket proj-rel-m2id"), "{msg}");
        assert!(msg.contains("holds no live sitting"), "{msg}");

        // A bare hold on this seat still must not clear a release ticket
        // whose tracker card names a tagged conversation.
        stamp_hold("hold-bare", "inky", issue, "", "2099-02-01T00:00:00Z");
        retarget_hold("hold-bare", std::process::id(), &self_comm);
        let err = super::gate_runner("pre-push", &refs, Some(issue))
            .expect_err("bare hold must not clear a tagged tracker claim on a release ticket");
        let msg = format!("{err:#}");
        assert!(msg.contains("claimed by inky@rival"), "{msg}");

        // A tagged non-Cursor caller (Codex) sharing the ancestor also stays
        // refused against both the rival hold and the bare hold.
        crate::with_env_mutation(|| unsafe {
            std::env::set_var("CODEX_THREAD_ID", "0199a1b2-codex-rel");
        });
        crate::seat_resolve::reset_for_test();
        let err = super::gate_runner("pre-push", &refs, Some(issue))
            .expect_err("codex caller must not clear a release-ticket push via ancestry");
        let msg = format!("{err:#}");
        assert!(msg.contains("release ticket proj-rel-m2id"), "{msg}");
        assert!(msg.contains("holds no live sitting"), "{msg}");
    }

    /// A non-ljos hook at `core.hooksPath` (no `BLOCK_BEGIN`) is the hook git
    /// runs; a stale `$GIT_DIR/hooks/pre-push` is ignored.
    #[test]
    fn a_non_ljos_hook_at_core_hooks_path_is_not_judged_by_a_stale_repo_hook() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        git_ok(&repo, &["init", "-q"]);
        let managed = repo.join("managed-hooks");
        std::fs::create_dir_all(&managed).unwrap();
        crate::install_executable(&managed.join("pre-push"), "#!/bin/sh\nexit 0\n").unwrap();
        crate::install_executable(&repo.join(".git/hooks/pre-push"), STALE_PRE_PUSH).unwrap();
        git_ok(
            &repo,
            &["config", "--local", "core.hooksPath", "managed-hooks"],
        );
        let _cwd = Cwd(std::env::current_dir().unwrap());
        std::env::set_current_dir(&repo).unwrap();

        let ran = super::hook_git_runs("pre-push").unwrap();
        assert_eq!(
            std::fs::canonicalize(&ran).unwrap(),
            std::fs::canonicalize(managed.join("pre-push")).unwrap()
        );
        assert!(
            super::dropped_refusal("pre-push").is_none(),
            "a non-ljos hook at core.hooksPath must not be judged by a stale repo hook"
        );
    }

    /// A bare repository resolves a relative `core.hooksPath` against its
    /// git directory rather than failing on `--show-toplevel`.
    #[test]
    fn a_bare_repo_resolves_a_relative_core_hooks_path() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let bare = dir.path().join("bare.git");
        std::fs::create_dir_all(&bare).unwrap();
        git_ok(&bare, &["init", "--bare", "-q"]);
        let hooks = bare.join("bare-hooks");
        std::fs::create_dir_all(&hooks).unwrap();
        crate::install_executable(&hooks.join("pre-push"), super::hook_block("pre-push")).unwrap();
        crate::install_executable(&bare.join("hooks/pre-push"), STALE_PRE_PUSH).unwrap();
        git_ok(
            &bare,
            &["config", "--local", "core.hooksPath", "bare-hooks"],
        );
        let _cwd = Cwd(std::env::current_dir().unwrap());
        std::env::set_current_dir(&bare).unwrap();

        let ran = super::hook_git_runs("pre-push").unwrap();
        assert_eq!(
            std::fs::canonicalize(&ran).unwrap(),
            std::fs::canonicalize(hooks.join("pre-push")).unwrap()
        );
        assert!(
            super::dropped_refusal("pre-push").is_none(),
            "a current hook in a bare repo's relative core.hooksPath was missed"
        );

        crate::install_executable(&hooks.join("pre-push"), STALE_PRE_PUSH).unwrap();
        let why = super::dropped_refusal("pre-push").expect("stale bare-repo hook drops the exit");
        assert!(why.contains("bare-hooks/pre-push"), "{why}");
    }

    /// An explicit empty `core.hooksPath = ""` or an unexpandable tilde path
    /// returns `None` instead of falling back to `$GIT_DIR/hooks`.
    #[test]
    fn empty_and_unexpandable_core_hooks_path_do_not_fall_back_to_git_dir_hooks() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        git_ok(&repo, &["init", "-q"]);
        crate::install_executable(&repo.join(".git/hooks/pre-push"), STALE_PRE_PUSH).unwrap();
        let _cwd = Cwd(std::env::current_dir().unwrap());
        std::env::set_current_dir(&repo).unwrap();

        git_ok(&repo, &["config", "--local", "core.hooksPath", ""]);
        assert_eq!(super::hook_git_runs("pre-push"), None);
        assert_eq!(super::dropped_refusal("pre-push"), None);

        git_ok(
            &repo,
            &[
                "config",
                "--local",
                "core.hooksPath",
                "~no_such_ljos_user_99999/hooks",
            ],
        );
        assert_eq!(super::hook_git_runs("pre-push"), None);
        assert_eq!(super::dropped_refusal("pre-push"), None);
    }

    /// `global_hooks_path` expands a leading `~` via `--type=path`, matching
    /// `hook_git_runs`.
    #[test]
    fn global_hooks_path_expands_tilde() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        let cfg = dir.path().join("gitconfig");
        crate::write_file(&cfg, "[core]\n\thooksPath = ~/managed-hooks\n").unwrap();
        let home_s = home.to_str().unwrap();
        let cfg_s = cfg.to_str().unwrap();
        let got = super::global_hooks_path(&[("HOME", home_s), ("GIT_CONFIG_GLOBAL", cfg_s)])
            .expect("global_hooks_path should expand ~/managed-hooks");
        assert_eq!(got, home.join("managed-hooks").display().to_string());
    }

    /// A 400ms adopt-lock timeout (`push_slow()` without `push_tracker_slow()`)
    /// does not skip `hold_card_is_open` and return a newer `DONE` ticket.
    #[test]
    fn open_among_does_not_skip_closed_cards_when_only_adopt_lock_was_slow() {
        let _env = crate::test_env_lock();
        let _bound = RestoreCall(Some(crate::call_conversation()));
        crate::rebind_call_conversation(crate::CallConversation::Unbound);
        let id = "conv-ours-m2id-lock-slow";
        let _path = seat_for_holds(Some(id));
        let holder = crate::holder_name();
        install_vissue_cards(&[
            ("nimtasks-m2id-done", "DONE", &holder),
            ("nimtasks-m2id-open", "STARTED", &holder),
        ]);
        stamp_hold(
            "hold-open",
            &holder,
            "nimtasks-m2id-open",
            id,
            "2099-01-01T00:00:00Z",
        );
        stamp_hold(
            "hold-done",
            &holder,
            "nimtasks-m2id-done",
            id,
            "2099-02-01T00:00:00Z",
        );
        let candidates = super::push_hold_candidates();
        assert_eq!(
            candidates.first().map(|(issue, _)| issue.as_str()),
            Some("nimtasks-m2id-done")
        );
        let _push = crate::PushCheck::enter();
        crate::note_push_slow_for_test();
        assert!(crate::push_slow());
        assert!(!crate::push_tracker_slow());
        assert_eq!(
            super::open_among(&candidates).as_deref(),
            Some("nimtasks-m2id-open")
        );
    }

    #[test]
    fn a_hook_that_does_not_book_succeeds() {
        let _env_read = crate::test_env_read_lock();
        super::run_named("post-checkout").unwrap();
    }

    #[test]
    fn a_pre_push_ref_list_names_the_protected_branch_it_sends() {
        let _env_read = crate::test_env_read_lock();
        let branches = vec!["develop".to_string(), "main".to_string()];
        let line = |dst: &str| format!("refs/heads/x 1111 {dst} 0000\n");
        assert_eq!(protected_ref("", &branches), None);
        assert_eq!(protected_ref(&line("refs/heads/topic"), &branches), None);
        assert_eq!(protected_ref(&line("refs/tags/main"), &branches), None);
        let both = line("refs/heads/topic") + &line("refs/heads/Main");
        assert_eq!(
            protected_ref(&both, &branches).as_deref(),
            Some("sends `main`")
        );
        let odd = protected_ref("refs/heads/x main\n", &branches).unwrap();
        assert!(odd.contains("not a ref git would send"), "{odd}");
    }

    #[test]
    fn hook_children_carry_the_guard_without_touching_the_process() {
        let _env_read = crate::test_env_read_lock();
        let before_hook = std::env::var_os("LJOS_GIT_HOOK");
        let before_dir = std::env::var_os("GIT_DIR");
        let mut plain = crate::program("true").unwrap();
        plain.env("GIT_DIR", "keep");
        hook_child_env(&mut plain);
        assert_eq!(mapped(&plain, "GIT_DIR"), Some(Some(OsStr::new("keep"))));
        assert_eq!(mapped(&plain, "LJOS_GIT_HOOK"), None);

        let _guard = HookChildren::enter();
        let mut cmd = crate::program("true").unwrap();
        cmd.env("GIT_DIR", "from-the-hook");
        cmd.env("PATH", "/usr/bin");
        hook_child_env(&mut cmd);
        assert_eq!(mapped(&cmd, "LJOS_GIT_HOOK"), Some(Some(OsStr::new("1"))));
        for key in HOOK_GIT_ENV {
            assert_eq!(mapped(&cmd, key), Some(None), "{key}");
        }
        assert_eq!(mapped(&cmd, "PATH"), Some(Some(OsStr::new("/usr/bin"))));
        assert_eq!(std::env::var_os("LJOS_GIT_HOOK"), before_hook);
        assert_eq!(std::env::var_os("GIT_DIR"), before_dir);
    }

    #[test]
    fn a_tests_paragraph_is_kept_and_a_by_line_is_refused() {
        let _env_read = crate::test_env_read_lock();
        assert!(!super::line_refused("Tests: cargo test"));
        assert!(!super::message_refused("note\n\nTests: cargo test\n"));
        assert!(super::line_refused("Co-authored-by: Ada <ada@example.com>"));
        assert!(super::line_refused("Signed-off-by: Ada <ada@example.com>"));
        assert!(super::message_refused(
            "note\nCo-authored-by: Ada <ada@example.com>\n"
        ));
        assert!(super::line_refused("Made-with: a tool"));
        assert!(super::line_refused("Generated with a tool"));
        assert!(super::line_refused("made with cursor"));
        assert!(!super::line_refused(
            "See Co-authored-by: Ada <ada@example.com>"
        ));
        assert!(super::line_refused("Seat alfa wrote this"));
        assert!(super::line_refused("seatalfa"));
        assert!(super::line_refused("see seatalfa in the note"));
        assert!(super::line_refused("see a seat alfa in the note"));
        assert!(!super::line_refused("the plot was made with cursor tools"));
        assert!(super::line_refused("CURSOR_AGENT=1"));
        assert!(super::line_refused("  CURSOR_AGENT=1"));
        assert!(super::line_refused("CURSOR_AGENT: 1"));
        assert!(super::line_refused("Co-authored-by : x"));
        assert!(super::line_refused("  Co-authored-by: x"));
        assert!(super::line_refused("Made-with : x"));
        assert!(super::line_refused(" Made-with: x"));
        assert!(!super::line_refused("Note: kept"));
        assert!(!super::line_refused("The Signed-off-by line is gone."));
        assert!(!super::line_refused("see CURSOR_AGENT in the prose"));
        assert!(super::line_refused("\tCo-authored-by: A"));
        assert!(super::line_refused("Co-authored-by\t: A"));
        assert!(super::line_refused("\tCURSOR_AGENT=1"));
        assert!(super::line_refused("CURSOR_AGENT\t=1"));
        assert!(!super::line_refused(
            "The figures are generated with matplotlib."
        ));
        assert!(!super::line_refused("Tests: ran cargo test"));
        assert!(!super::line_refused("Ask the author by mail."));
        assert!(!super::line_refused("Signed-off-by"));
    }

    #[test]
    fn refuse_push_messages_handles_unfetched_remote_sha() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        fs::create_dir_all(&repo).unwrap();
        let git = |args: &[&str]| {
            let out = crate::program("git")
                .unwrap()
                .args(args)
                .current_dir(&repo)
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_AUTHOR_NAME", "Tester")
                .env("GIT_AUTHOR_EMAIL", "tester@example.com")
                .env("GIT_COMMITTER_NAME", "Tester")
                .env("GIT_COMMITTER_EMAIL", "tester@example.com")
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{args:?}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        git(&["init", "-b", "main"]);
        crate::write_file(repo.join("a.txt"), b"hello\n").unwrap();
        git(&["add", "a.txt"]);
        git(&["commit", "-m", "feat: clean commit"]);
        let clean_sha = git(&["rev-parse", "HEAD"]);

        let cwd = std::env::current_dir().unwrap();
        std::env::set_current_dir(&repo).unwrap();
        let missing_remote = "1111111111111111111111111111111111111111";
        let clean_refs = format!("refs/heads/main {clean_sha} refs/heads/main {missing_remote}\n");
        let clean_res = super::refuse_push_messages(&clean_refs);
        let fallback_commits = super::push_commits(&clean_sha, missing_remote);

        crate::write_file(repo.join("b.txt"), b"second\n").unwrap();
        git(&["add", "b.txt"]);
        git(&["commit", "-m", "feat: second commit"]);
        let second_sha = git(&["rev-parse", "HEAD"]);
        let present_commits = super::push_commits(&second_sha, &clean_sha);
        let fallback_two = super::push_commits(&second_sha, missing_remote);
        let bad_local = super::push_commits(missing_remote, missing_remote);
        std::env::set_current_dir(cwd).unwrap();

        assert!(
            clean_res.is_ok(),
            "unfetched remote sha should fall back cleanly: {clean_res:?}"
        );
        assert_eq!(fallback_commits.unwrap(), vec![clean_sha.clone()]);
        assert_eq!(present_commits.unwrap(), vec![second_sha.clone()]);
        assert_eq!(fallback_two.unwrap(), vec![second_sha, clean_sha]);
        assert!(bad_local.is_err(), "missing local sha must still error");
    }

    #[test]
    fn an_empty_global_config_does_not_run_git() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        let mark = dir.path().join("ran");
        crate::install_executable(
            &bin.join("git"),
            format!("#!/bin/sh\necho ran >> {}\nexit 1\n", mark.display()),
        )
        .unwrap();
        let path = std::env::var("PATH").unwrap_or_default();
        crate::with_env_mutation(|| unsafe {
            std::env::set_var("HOME", dir.path());
            std::env::set_var("XDG_CONFIG_HOME", dir.path().join("xdg"));
            std::env::set_var("XDG_DATA_HOME", dir.path().join("data"));
            std::env::set_var("PATH", format!("{}:{path}", bin.display()));
        });
        let row = doctor_row();
        assert!(row.state.starts_with(HOOKS_UNSET), "{}", row.state);
        assert!(!mark.exists(), "git ran for an empty global config");
    }

    #[test]
    fn an_included_hooks_path_is_the_one_git_uses() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let hooks = dir.path().join("hooks");
        std::fs::create_dir_all(&hooks).unwrap();
        let inc = dir.path().join("inc");
        #[expect(clippy::disallowed_methods, reason = "writes test fixture gitconfig")]
        std::fs::write(&inc, format!("[core]\n\thooksPath = {}\n", hooks.display())).unwrap();
        let global = dir.path().join("gitconfig");
        #[expect(clippy::disallowed_methods, reason = "writes test fixture gitconfig")]
        std::fs::write(&global, format!("[include]\n\tpath = {}\n", inc.display())).unwrap();
        crate::with_env_mutation(|| unsafe {
            std::env::set_var("GIT_CONFIG_GLOBAL", &global);
            std::env::set_var("HOME", dir.path());
            std::env::set_var("XDG_CONFIG_HOME", dir.path().join("xdg"));
            std::env::set_var("XDG_DATA_HOME", dir.path().join("data"));
        });
        let row = doctor_row();
        assert!(
            row.state.contains(&hooks.display().to_string()),
            "{}",
            row.state
        );
        assert!(!row.state.starts_with(HOOKS_UNSET), "{}", row.state);
    }
}
