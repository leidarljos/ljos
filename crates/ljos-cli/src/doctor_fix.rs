//! Repairs `ljos doctor --fix` may make, and the rows that name them.
//!
//! Each repair stays inside the ljos directories and can be undone.
//! A missing state directory is created. A missing `ljos.toml` is not a
//! warning: the defaults apply when that file is absent. `--fix` still
//! writes the file, and the file sets no keys.
//! A lock or pid file whose recorded process is gone is renamed with a
//! `.bak` suffix. A file that is still in use, a key, a credential, a
//! policy file, a git hook and a runner hook are left where they are.
//! A pack writer that is not answering is started with `packset ensure`.
//! A runner session id with no session seat on record gets that seat written.
//!
//! Without `--fix`, each of these rows ends with `ljos doctor --fix` in backticks.
//! The pack row names that one command, and not `packset ensure` as well.
//! `--fix` prints one line for each repair and one line for each problem
//! it could not repair, and that line names the one command to run.

use std::path::{Path, PathBuf};

use crate::Habitat;

const HINT: &str = "run `ljos doctor --fix`";
const CONFIG_TEXT: &str = "\
# ljos.toml\n\
# A key that is not set here keeps its default.\n\
";

/// The ending of a pack row whose one repair is `packset ensure`.
const ENSURE_TAIL: &str = ", so run `packset ensure`.";

/// How a pack `GET /stats` admission line appears in the doctor memory row.
/// A shedding writer gets the same command tail as other doctor rows.
#[must_use]
pub(crate) fn pack_admission_in_doctor(admission: &str) -> String {
    if admission.contains("busy, retrying") {
        format!("{admission}, so run `ljos doctor`.")
    } else {
        admission.to_string()
    }
}

/// Point a pack row at `ljos doctor --fix` when that command makes the
/// repair. The row names one command: `--fix` runs `packset ensure` itself,
/// so the row does not also name `packset ensure`. A row whose repair needs
/// something else first, such as a free `PACKSET_PORT`, is left as it is.
#[must_use]
pub(crate) fn hint_pack(state: String) -> String {
    if state.contains(HINT) || !pack_may_start() {
        return state;
    }
    match state.strip_suffix(ENSURE_TAIL) {
        Some(head) => format!("{head}, so {HINT}."),
        None => state,
    }
}

/// Whether the session record already names this process's session seat.
/// A later resolution leaves that record in place. Unit tests do not write
/// the record, so this check is only compiled into the seat binary.
#[cfg(not(test))]
#[must_use]
pub(crate) fn session_seat_is_recorded() -> bool {
    let Some(session) = crate::live_harness_session() else {
        return false;
    };
    recorded_seat(&session_path(&session.id)).as_deref() == Some(session.name.as_str())
}

/// The rows `ljos doctor` prints for repairs it can make.
#[must_use]
pub(crate) fn rows() -> Vec<Habitat> {
    let mut out = Vec::new();
    if let Some(row) = home_row() {
        out.push(row);
    }
    if let Some(row) = config_row() {
        out.push(row);
    }
    for stale in stale_files() {
        out.push(problem(
            "stale lock",
            format!(
                "{} names pid {}, which is not running",
                stale.path.display(),
                stale.pid
            ),
        ));
    }
    if let Some(row) = session_row() {
        out.push(row);
    }
    out
}

/// Make the repairs and print one line each. Problems that stay name the
/// one command that would repair them.
pub fn apply() {
    for line in repairs() {
        say!("ljos: {line}");
    }
}

fn repairs() -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(line) = repair_home() {
        lines.push(line);
    }
    if let Some(line) = repair_config() {
        lines.push(line);
    }
    for stale in stale_files() {
        lines.push(repair_stale(&stale));
    }
    if let Some(line) = repair_pack() {
        lines.push(line);
    }
    if let Some(line) = repair_session() {
        lines.push(line);
    }
    lines
}

fn problem(name: &'static str, state: String) -> Habitat {
    Habitat {
        name,
        state: format!("{state}, so {HINT}"),
        ok: false,
    }
}

fn home_dir() -> Option<PathBuf> {
    let path = crate::state_base_dir();
    path.is_absolute().then_some(path)
}

fn config_file() -> Option<PathBuf> {
    Some(crate::config_base()?.join("ljos").join("ljos.toml"))
}

fn home_row() -> Option<Habitat> {
    let path = home_dir()?;
    if dir_ready(&path) {
        return None;
    }
    let why = if path.exists() {
        format!("{} is not a directory", path.display())
    } else {
        format!("{} is missing", path.display())
    };
    Some(problem("ljos home", why))
}

fn config_row() -> Option<Habitat> {
    let path = config_file()?;
    // A missing file is the defaults. Doctor does not warn about it.
    // A regular file, including one reached through a symlink that names a
    // file, is read as it is. A dangling symlink and a directory are not.
    let why = match config_place(&path) {
        Place::Missing | Place::File => return None,
        Place::Symlink => format!("{} is a dangling symlink", path.display()),
        Place::NotFile => format!("{} is not a file", path.display()),
        Place::Unreadable(err) => format!("{} cannot be read ({err})", path.display()),
    };
    Some(problem("ljos config", why))
}

fn session_row() -> Option<Habitat> {
    let session = unrecorded_session()?;
    Some(problem(
        "session seat",
        format!("{} has no seat recorded for {}", session.key, session.name),
    ))
}

fn repair_home() -> Option<String> {
    let path = home_dir()?;
    if dir_ready(&path) {
        return None;
    }
    match create_private_dir(&path) {
        Ok(()) => Some(format!("fixed ljos home: created {}", path.display())),
        Err(err) => Some(format!(
            "left ljos home: {} ({err}), so run `{}`",
            path.display(),
            home_fix(&path)
        )),
    }
}

/// `mkdir -p` when the path is absent. When a file or a symlink already
/// occupies it, `mkdir` cannot create the directory until that name moves.
fn home_fix(path: &Path) -> String {
    if std::fs::symlink_metadata(path).is_ok() {
        format!("mv {} {}", sh_quote(path), sh_quote(&aside(path)))
    } else {
        format!("mkdir -p {}", sh_quote(path))
    }
}

fn aside(path: &Path) -> PathBuf {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("path");
    path.with_file_name(format!("{name}.off"))
}

fn repair_config() -> Option<String> {
    let path = config_file()?;
    match config_place(&path) {
        Place::File => None,
        Place::NotFile | Place::Unreadable(_) => Some(format!(
            "left ljos config: {} is not a file, so run `mv {} {}`",
            path.display(),
            sh_quote(&path),
            sh_quote(&aside(&path))
        )),
        Place::Missing | Place::Symlink => Some(write_config(&path)),
    }
}

/// Write the default config.
/// A dangling symlink is replaced, so the missing target is not created.
fn write_config(path: &Path) -> String {
    if let Some(dir) = path.parent() {
        if !dir_ready(dir) {
            if let Err(err) = create_private_dir(dir) {
                return format!(
                    "left ljos config: {} ({err}), so run `mkdir -p {}`",
                    path.display(),
                    sh_quote(dir)
                );
            }
        }
    }
    match crate::publish(
        path,
        crate::Content::Bytes(CONFIG_TEXT.as_bytes()),
        crate::Mode::Exactly(0o600),
    ) {
        Ok(()) => format!("fixed ljos config: wrote {} with defaults", path.display()),
        Err(err) => format!(
            "left ljos config: {} ({err}), so run `mkdir -p {}`",
            path.display(),
            sh_quote(path.parent().unwrap_or(Path::new(".")))
        ),
    }
}

enum Place {
    Missing,
    File,
    /// A symlink whose target is not a file.
    Symlink,
    NotFile,
    Unreadable(String),
}

fn config_place(path: &Path) -> Place {
    match std::fs::symlink_metadata(path) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Place::Missing,
        Err(err) => Place::Unreadable(err.to_string()),
        Ok(meta) if meta.file_type().is_symlink() => {
            if path.is_file() {
                Place::File
            } else {
                Place::Symlink
            }
        }
        Ok(meta) if meta.is_file() => Place::File,
        Ok(_) => Place::NotFile,
    }
}

fn repair_stale(stale: &Stale) -> String {
    match move_aside(&stale.path) {
        Ok(dest) => format!(
            "fixed stale lock: moved {} aside to {}",
            stale.path.display(),
            dest.display()
        ),
        Err(err) => {
            let dest = stale.path.with_file_name(format!(
                "{}.bak",
                stale
                    .path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("lock")
            ));
            format!(
                "left stale lock: {} ({err}), so run `mv {} {}`",
                stale.path.display(),
                sh_quote(&stale.path),
                sh_quote(&dest)
            )
        }
    }
}

fn repair_pack() -> Option<String> {
    if url_blocks() || crate::bookkeep::ljos_is_off() {
        return None;
    }
    if !writer_down() {
        return None;
    }
    if !crate::on_path("packset") {
        return Some(
            "left pack: packset is not on PATH, so run `cargo install --locked packset`".into(),
        );
    }
    // A sandbox home must not detach a writer. Nothing stops it afterwards.
    if let Some(line) = crate::sandbox_memory_off() {
        return Some(line);
    }
    // A test binary must not detach a writer. The `ljos` binary a test runs
    // is still the seat binary, and that path still runs `packset ensure`.
    if !crate::seat_binary() {
        return Some("a test does not detach a writer".into());
    }
    // The automatic start refuses a temporary home. `--fix` is the person
    // asking, so this runs the same `packset ensure` that start uses.
    match crate::run_captured("packset", &["ensure"]) {
        Ok(_) => Some("fixed pack: ran `packset ensure`".into()),
        Err(err) => {
            let why = err.to_string();
            let why = why.lines().next().unwrap_or("packset ensure failed");
            Some(format!("left pack: {why}, so run `packset ensure`"))
        }
    }
}

fn repair_session() -> Option<String> {
    let session = unrecorded_session()?;
    let path = session_path(&session.id);
    if let Some(err) = crate::no_runtime_dir_for("the session seat", &path) {
        return Some(format!("left session seat: {err:#}"));
    }
    if let Some(dir) = path.parent() {
        if let Err(err) = create_private_dir(dir) {
            return Some(format!(
                "left session seat: {} ({err}), so run `mkdir -p {}`",
                path.display(),
                sh_quote(dir)
            ));
        }
    }
    let seat = crate::Seat {
        holder: crate::holder_for_session(&session.name, &session.id),
        seat: session.name.clone(),
        source: format!("{} in this process", session.key),
    };
    crate::write_record_ids(&path, &seat, std::slice::from_ref(&session.id));
    if recorded_seat(&path).as_deref() == Some(session.name.as_str()) {
        Some(format!(
            "fixed session seat: recorded {} for {}",
            session.name, session.key
        ))
    } else {
        Some(format!(
            "left session seat: {} was not written, so run `mkdir -p {}`",
            path.display(),
            sh_quote(path.parent().unwrap_or(Path::new(".")))
        ))
    }
}

struct Session {
    key: &'static str,
    id: String,
    name: String,
}

fn unrecorded_session() -> Option<Session> {
    if crate::named_var("LJOS_SEAT").is_some() {
        return None;
    }
    let session = crate::live_harness_session()?;
    let path = session_path(&session.id);
    if recorded_seat(&path).as_deref() == Some(session.name.as_str()) {
        return None;
    }
    Some(Session {
        key: session.key,
        id: session.id,
        name: session.name,
    })
}

fn session_path(id: &str) -> PathBuf {
    crate::runtime_dir_path().join(format!("session-{}", crate::session_tag(id)))
}

fn recorded_seat(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let seat = text.lines().next()?.trim();
    (!seat.is_empty()).then(|| seat.to_string())
}

struct Stale {
    path: PathBuf,
    pid: u32,
}

fn stale_files() -> Vec<Stale> {
    let mut found = Vec::new();
    for dir in scan_dirs() {
        walk(&dir, 0, &mut found);
    }
    found.sort_by(|a, b| a.path.cmp(&b.path));
    found
}

fn scan_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(path) = home_dir() {
        if real_dir(&path) {
            dirs.push(path);
        }
    }
    if let Some(path) = crate::config_base() {
        let path = path.join("ljos");
        if path.is_absolute() && real_dir(&path) {
            dirs.push(path);
        }
    }
    let runtime = crate::runtime_dir_path();
    if runtime.is_absolute() && real_dir(&runtime) {
        dirs.push(runtime);
    }
    dirs
}

fn walk(dir: &Path, depth: u32, found: &mut Vec<Stale>) {
    if depth > 4 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            walk(&path, depth + 1, found);
            continue;
        }
        if !meta.is_file() {
            continue;
        }
        if let Some(pid) = stale_pid(&path, meta.len()) {
            found.push(Stale { path, pid });
        }
    }
}

fn stale_pid(path: &Path, len: u64) -> Option<u32> {
    if len > 256 || !lock_name(path) {
        return None;
    }
    let text = std::fs::read_to_string(path).ok()?;
    let pid = text.split_whitespace().next()?.parse::<u32>().ok()?;
    (pid > 0 && process_gone(pid)).then_some(pid)
}

fn lock_name(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if name.contains(".bak") || sensitive_name(name) {
        return false;
    }
    name.ends_with(".pid") || name.ends_with(".lock") || name.starts_with("hookd.flight-")
}

fn sensitive_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.ends_with(".age")
        || name.ends_with(".key")
        || name.contains("token")
        || name.contains("secret")
        || name.contains("credential")
        || name.contains("passwd")
}

/// `ESRCH` is a process that is gone. `EPERM` is a process we must not move.
fn process_gone(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return false;
    };
    if pid <= 0 {
        return false;
    }
    // SAFETY: signal 0 asks whether `pid` exists. It does not deliver a signal.
    if unsafe { libc::kill(pid, 0) } == 0 {
        return false;
    }
    std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
}

fn move_aside(path: &Path) -> std::io::Result<PathBuf> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "unnamed lock"))?;
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    for n in 0..100 {
        let dest = if n == 0 {
            dir.join(format!("{name}.bak"))
        } else {
            dir.join(format!("{name}.bak.{n}"))
        };
        if dest.exists() {
            continue;
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "renames a path that is not a git hook"
        )]
        std::fs::rename(path, &dest)?;
        return Ok(dest);
    }
    Err(std::io::Error::other("no unused .bak name"))
}

fn dir_ready(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|meta| meta.is_dir())
}

fn real_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir())
}

fn create_private_dir(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(path)
    }
    #[cfg(not(unix))]
    {
        std::fs::DirBuilder::new().recursive(true).create(path)
    }
}

fn pack_may_start() -> bool {
    !url_blocks() && !crate::bookkeep::ljos_is_off() && crate::on_path("packset")
}

fn url_blocks() -> bool {
    std::env::var("PACKSET_URL")
        .ok()
        .is_some_and(|url| !url.trim().is_empty())
}

fn writer_down() -> bool {
    if url_blocks() || crate::bookkeep::ljos_is_off() {
        return false;
    }
    match crate::pack() {
        Ok(client) => client.health().is_err(),
        Err(_) => true,
    }
}

fn sh_quote(path: &Path) -> String {
    let text = path.display().to_string();
    if text.chars().any(|c| {
        !(c.is_ascii_alphanumeric() || matches!(c, '/' | '.' | '_' | '-' | '+' | ':' | ','))
    }) {
        format!("'{}'", text.replace('\'', "'\\''"))
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dangling_config_symlink_is_replaced_and_does_not_create_the_target() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("cfg");
        let file = base.join("ljos").join("ljos.toml");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let missing = dir.path().join("missing.toml");
        #[expect(clippy::disallowed_methods, reason = "creates test fixture symlink")]
        std::os::unix::fs::symlink(&missing, &file).unwrap();
        crate::with_config_home(&base, || {
            let row = config_row().expect("a dangling symlink warns");
            assert!(row.state.contains("dangling symlink"), "{}", row.state);
            let fixed = repair_config().expect("repair");
            assert!(fixed.contains("fixed ljos config"), "{fixed}");
        });
        assert!(!missing.exists(), "the symlink target was created");
        assert!(std::fs::symlink_metadata(&file).unwrap().is_file());
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("keeps its default"), "{text}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&file).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "config mode is {mode:04o}");
        }
    }

    #[test]
    fn a_config_directory_names_mv_not_mkdir() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("cfg");
        let file = base.join("ljos").join("ljos.toml");
        std::fs::create_dir_all(&file).unwrap();
        crate::with_config_home(&base, || {
            let row = config_row().expect("a directory warns");
            assert!(row.state.contains("is not a file"), "{}", row.state);
            let left = repair_config().expect("repair");
            assert!(left.contains("mv "), "{left}");
            assert!(!left.contains("mkdir -p"), "{left}");
        });
        assert!(file.is_dir(), "the directory was removed");
    }
}
