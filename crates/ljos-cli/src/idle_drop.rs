//! What a long-lived ljos-mcp gives back between calls.
//!
//! A tool call parses whole pack listings, tracker files and transcripts.
//! The parse is freed when the call returns, but glibc keeps freed pages
//! in its arenas, and a server that answered a burst would stay at the
//! burst's size for days. Once every [`drop_after`], while no call runs, the
//! server drops the listing it caches and asks the allocator to return free
//! pages. It does not wait for that long without a call: many conversations
//! can share one server, and it is seldom quiet.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// Tool calls in flight. A call that outlasts the window is not idle.
static IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);

const DEFAULT: Duration = Duration::from_secs(120);
const ORPHAN_DEFAULT: Duration = Duration::from_secs(6 * 60 * 60);

/// The quiet window when `LJOS_MCP_IDLE_DROP` and `[mcp] idle_drop` name nothing.
#[must_use]
pub(crate) fn idle_default() -> Duration {
    DEFAULT
}

/// The quiet window when `LJOS_MCP_ORPHAN_IDLE` and `[mcp] orphan_idle` name nothing.
#[must_use]
pub(crate) fn orphan_default() -> Duration {
    ORPHAN_DEFAULT
}

/// How a duration text or integer was read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Read {
    /// The value named this window. `None` is off.
    Set(Option<Duration>),
    /// The text was not a window. This default is in effect.
    Fallback(Duration),
}

/// An integer `[mcp]` duration. Zero and a negative number are off.
#[must_use]
pub(crate) fn read_int(secs: i64) -> Read {
    Read::Set(u64::try_from(secs).ok().and_then(window))
}

/// A duration string. A bare number is seconds. `orphan_zero` treats `0`
/// as off before the number parse, which is how `orphan_idle` is written.
#[must_use]
pub(crate) fn read_text(raw: &str, default: Duration, orphan_zero: bool) -> Read {
    let raw = raw.trim();
    let off = if orphan_zero {
        matches!(
            raw.to_ascii_lowercase().as_str(),
            "0" | "off" | "false" | "no" | "never"
        )
    } else {
        matches!(
            raw.to_ascii_lowercase().as_str(),
            "off" | "false" | "no" | "never"
        )
    };
    if off {
        return Read::Set(None);
    }
    if let Ok(secs) = raw.parse::<u64>() {
        return Read::Set(window(secs));
    }
    match crate::reap::parse_idle(raw) {
        Ok(found) if found.is_zero() => Read::Set(None),
        Ok(found) => Read::Set(Some(found)),
        Err(_) => Read::Fallback(default),
    }
}

fn as_window(read: Read) -> Option<Duration> {
    match read {
        Read::Set(window) => window,
        Read::Fallback(window) => Some(window),
    }
}

/// How one file named an idle key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IdleShape {
    Int,
    Text,
    Bool,
}

/// A value the idle readers keep.
pub(crate) struct IdleHit {
    pub path: PathBuf,
    pub raw: String,
    pub shape: IdleShape,
    pub read: Read,
}

/// One idle key in a file the readers open.
pub(crate) enum IdleNote {
    /// The reader keeps this value, including a bad string that falls back.
    Hit(IdleHit),
    /// The key is present and is not an integer, a string or a boolean.
    Bad { path: PathBuf, value: toml::Value },
}

/// `[mcp] idle_drop` in each file [`crate::converge::config_paths`] names.
/// Boolean `true` is left out, so an earlier window stays.
/// Nothing is cached.
#[must_use]
pub(crate) fn idle_drop_notes() -> Vec<IdleNote> {
    notes_for("idle_drop", false)
}

/// `[mcp] orphan_idle` in each file [`crate::converge::config_paths`] names.
/// Boolean `true` is left out, so an earlier window stays.
/// Nothing is cached.
#[must_use]
pub(crate) fn orphan_idle_notes() -> Vec<IdleNote> {
    notes_for("orphan_idle", true)
}

fn notes_for(key: &str, orphan: bool) -> Vec<IdleNote> {
    let mut out = Vec::new();
    for path in crate::converge::config_paths(None) {
        if let Some(note) = note_in(&path, key, orphan) {
            out.push(note);
        }
    }
    out
}

/// The key in one file.
/// `None` means the file is missing, does not parse, has no key, or sets
/// boolean `true`.
fn note_in(path: &Path, key: &str, orphan: bool) -> Option<IdleNote> {
    let text = crate::read_plain_file(path).ok()?;
    let value = toml::from_str::<toml::Value>(&text).ok()?;
    let item = value.get("mcp")?.get(key)?.clone();
    let default = if orphan { ORPHAN_DEFAULT } else { DEFAULT };
    let path = path.to_path_buf();
    Some(match item {
        toml::Value::Integer(secs) => IdleNote::Hit(IdleHit {
            path,
            raw: secs.to_string(),
            shape: IdleShape::Int,
            read: read_int(secs),
        }),
        toml::Value::String(raw) => {
            let read = read_text(&raw, default, orphan);
            IdleNote::Hit(IdleHit {
                path,
                raw,
                shape: IdleShape::Text,
                read,
            })
        }
        toml::Value::Boolean(false) => IdleNote::Hit(IdleHit {
            path,
            raw: "false".to_string(),
            shape: IdleShape::Bool,
            read: Read::Set(None),
        }),
        toml::Value::Boolean(true) => return None,
        other => IdleNote::Bad { path, value: other },
    })
}

fn window_of(note: IdleNote) -> Option<Option<Duration>> {
    match note {
        IdleNote::Hit(hit) => Some(as_window(hit.read)),
        IdleNote::Bad { .. } => None,
    }
}

/// How long the server sits without a call before it gives memory back.
/// `LJOS_MCP_IDLE_DROP`, else `[mcp] idle_drop` from
/// [`crate::converge::config_paths`], else 120 s.
/// A bare number is seconds; `90s`, `5m` and `1h` carry their unit.
/// `0` and `off` keep everything until exit.
/// Boolean `true` does not set the key, so an earlier window stays.
#[must_use]
pub fn drop_after() -> Option<Duration> {
    if let Ok(raw) = std::env::var("LJOS_MCP_IDLE_DROP") {
        if !raw.trim().is_empty() {
            return parse(&raw);
        }
    }
    let mut window = Some(DEFAULT);
    for note in idle_drop_notes() {
        if let Some(set) = window_of(note) {
            window = set;
        }
    }
    window
}

/// The `[mcp] idle_drop` of one file, or `None` when the file sets none.
#[cfg(test)]
fn configured(path: &Path) -> Option<Option<Duration>> {
    window_of(note_in(path, "idle_drop", false)?)
}

fn window(secs: u64) -> Option<Duration> {
    (secs > 0).then(|| Duration::from_secs(secs))
}

fn parse(raw: &str) -> Option<Duration> {
    as_window(read_text(raw, DEFAULT, false))
}

/// How long an `ljos-mcp` with no client request may live when no editor
/// or agent is still above it. `LJOS_MCP_ORPHAN_IDLE`, else `[mcp]
/// orphan_idle` from [`crate::converge::config_paths`], else six hours.
/// A bare number is seconds. `0` and `off` leave the server until the
/// client or stdin ends it.
/// Boolean `true` does not set the key, so an earlier window stays.
#[must_use]
pub fn orphan_after() -> Option<Duration> {
    if let Ok(raw) = std::env::var("LJOS_MCP_ORPHAN_IDLE") {
        if !raw.trim().is_empty() {
            return parse_orphan(&raw);
        }
    }
    let mut window = Some(ORPHAN_DEFAULT);
    for note in orphan_idle_notes() {
        if let Some(set) = window_of(note) {
            window = set;
        }
    }
    window
}

#[cfg(test)]
fn configured_orphan(path: &Path) -> Option<Option<Duration>> {
    window_of(note_in(path, "orphan_idle", true)?)
}

/// `raw` as a quiet window. A bare number is seconds, unlike
/// [`crate::reap::parse_idle`], which reads a bare number as minutes.
fn parse_orphan(raw: &str) -> Option<Duration> {
    as_window(read_text(raw, ORPHAN_DEFAULT, true))
}

/// Have glibc return the free end of an arena once it is longer than its
/// documented 128 KiB.
///
/// Without this call glibc raises that limit to twice the largest block it
/// has freed, up to 64 MiB, and a pack listing is such a block. The arena of
/// a thread grows in pieces of 64 MiB, so it would keep all it ever held:
/// `malloc_trim` returns the end of the main arena and no other.
///
/// Call it before the process has a second thread.
pub fn return_free_ends() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        const KEPT: libc::c_int = 128 * 1024;
        // SAFETY: mallopt takes no pointer, and no other thread allocates yet.
        unsafe {
            libc::mallopt(libc::M_TRIM_THRESHOLD, KEPT);
        }
    }
}

/// Drop what the process caches and return free pages to the system.
pub fn release_memory() {
    crate::drop_listing_cache();
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: malloc_trim takes no pointers and is safe from any thread.
    unsafe {
        libc::malloc_trim(0);
    }
}

/// Touches the activity clock now and again when dropped, and counts the
/// call as in flight between the two, so a call that outlasts the window
/// is not trimmed under its feet and is followed by a drop once it ends.
pub struct CallActivity(());

impl Drop for CallActivity {
    fn drop(&mut self) {
        IN_FLIGHT.fetch_sub(1, Ordering::SeqCst);
        crate::bookkeep::touch_activity();
    }
}

/// Hold for the length of one tool call.
#[must_use]
pub fn call_started() -> CallActivity {
    IN_FLIGHT.fetch_add(1, Ordering::SeqCst);
    crate::bookkeep::touch_activity();
    CallActivity(())
}

/// Whether no call is in flight and `since` is at least `limit` ago.
#[must_use]
pub fn idle_now(now: u64, since: u64, limit: Duration) -> bool {
    IN_FLIGHT.load(Ordering::SeqCst) == 0 && crate::bookkeep::idle_due(now, since, limit)
}

/// Start the thread that calls [`release_memory`] every [`drop_after`],
/// between two calls when they keep coming. A server that nobody called
/// since the last release has nothing to give back.
pub fn spawn_idle_drop() {
    let Some(limit) = drop_after() else {
        return;
    };
    crate::bookkeep::touch_activity();
    let tick = (limit / 2).clamp(Duration::from_secs(1), Duration::from_secs(10));
    let _ = std::thread::Builder::new()
        .name("ljos-mcp-drop".into())
        .stack_size(64 * 1024)
        .spawn(move || {
            let mut released = crate::bookkeep::now_secs();
            loop {
                std::thread::sleep(tick);
                let now = crate::bookkeep::now_secs();
                if crate::bookkeep::last_activity() >= released && idle_now(now, released, limit) {
                    release_memory();
                    released = now;
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An idle drop forgets the listing a long-lived server kept.
    #[test]
    fn an_idle_drop_clears_the_atom_cache() {
        // The listing cache is process-global, so this write takes the
        // exclusive test lock.
        let _env = crate::test_env_lock();
        crate::remember_listing_for_test();
        assert!(crate::listing_cached());
        release_memory();
        assert!(!crate::listing_cached());
    }

    /// A call in flight is not idle however old the clock, and once it
    /// ends the clock is fresh.
    #[test]
    fn a_call_in_flight_is_not_idle() {
        let _env_read = crate::test_env_read_lock();
        let limit = Duration::from_secs(1);
        let old = crate::bookkeep::now_secs() - 100;
        assert!(idle_now(crate::bookkeep::now_secs(), old, limit));
        let held = call_started();
        assert!(!idle_now(crate::bookkeep::now_secs() + 100, old, limit));
        let also = call_started();
        drop(held);
        assert!(!idle_now(crate::bookkeep::now_secs() + 100, old, limit));
        drop(also);
        let last = crate::bookkeep::last_activity();
        assert!(!idle_now(crate::bookkeep::now_secs(), last, limit));
        assert!(idle_now(last + 100, last, limit));
    }

    #[test]
    fn a_bare_number_is_seconds_and_off_keeps_everything() {
        let _env_read = crate::test_env_read_lock();
        assert_eq!(parse("120"), Some(Duration::from_secs(120)));
        assert_eq!(parse("5m"), Some(Duration::from_secs(300)));
        assert_eq!(parse("0"), None);
        assert_eq!(parse("off"), None);
        assert_eq!(parse("soon"), Some(DEFAULT));
    }

    #[test]
    fn orphan_idle_is_seconds_and_off_leaves_the_server() {
        let _env_read = crate::test_env_read_lock();
        assert_eq!(parse_orphan("30"), Some(Duration::from_secs(30)));
        assert_eq!(parse_orphan("5m"), Some(Duration::from_secs(300)));
        assert_eq!(parse_orphan("0"), None);
        assert_eq!(parse_orphan("off"), None);
        assert_eq!(parse_orphan("soon"), Some(ORPHAN_DEFAULT));
    }

    #[test]
    fn ljos_toml_sets_orphan_idle_under_mcp() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("ljos.toml");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&file, "[mcp]\norphan_idle = 30\n").unwrap();
        assert_eq!(
            configured_orphan(&file),
            Some(Some(Duration::from_secs(30)))
        );
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&file, "[mcp]\norphan_idle = \"off\"\n").unwrap();
        assert_eq!(configured_orphan(&file), Some(None));
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&file, "[mcp]\nidle_drop = 30\n").unwrap();
        assert_eq!(configured_orphan(&file), None);
    }

    #[test]
    fn ljos_toml_sets_the_window_under_mcp() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("ljos.toml");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&file, "[mcp]\nidle_drop = 30\n").unwrap();
        assert_eq!(configured(&file), Some(Some(Duration::from_secs(30))));
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&file, "[mcp]\nidle_drop = \"off\"\n").unwrap();
        assert_eq!(configured(&file), Some(None));
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&file, "[git_hooks]\nskip = []\n").unwrap();
        assert_eq!(configured(&file), None);
    }
}
