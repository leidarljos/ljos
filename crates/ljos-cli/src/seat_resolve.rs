//! One seat resolver.
//!
//! A command used to stop when no seat was exported. The seat is now the
//! first match in a fixed order, and a miss still runs the command.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;

/// The seat name a read uses when no rule matched. Search, recall, status
/// and doctor then read every seat.
pub const EVERY_SEAT: &str = "every-seat";

/// Entity added to a memory written with no seat resolved.
pub const UNRESOLVED_LABEL: &str = "seat:unresolved";

/// What a command should do when the six rules miss.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Keep the older resolution, including the login user.
    Keep,
    /// Read every seat.
    Read,
    /// Write as the login name, or a short stable name when that login is missing.
    Write,
}

thread_local! {
    static FLAG: RefCell<Option<String>> = const { RefCell::new(None) };
    static RAW_FLAG: RefCell<Option<String>> = const { RefCell::new(None) };
    static KIND: Cell<Kind> = const { Cell::new(Kind::Keep) };
    static NOTICED: Cell<bool> = const { Cell::new(false) };
}

/// The `--seat` flag for this command, when one was passed.
pub(crate) fn cli_seat_flag() -> Option<String> {
    FLAG.with(|slot| slot.borrow().clone())
}

/// The raw `--seat` flag for this command, before usability filtering.
pub(crate) fn raw_cli_seat_flag() -> Option<String> {
    RAW_FLAG.with(|slot| slot.borrow().clone())
}

/// Remember `--seat` and whether this command reads or writes.
/// The unknown-host line is printed later, from the seat the write
/// actually uses, so a conversation record is not described as unknown.
pub fn prepare(flag: Option<String>, kind: Kind) {
    let raw = flag.clone();
    let flag = flag.and_then(|name| usable(&name));
    RAW_FLAG.with(|slot| *slot.borrow_mut() = raw);
    FLAG.with(|slot| *slot.borrow_mut() = flag);
    KIND.with(|cell| cell.set(kind));
}

/// A reused test thread starts with no flag, no write kind and no notice.
#[cfg(test)]
pub(crate) fn reset_for_test() {
    FLAG.with(|slot| *slot.borrow_mut() = None);
    RAW_FLAG.with(|slot| *slot.borrow_mut() = None);
    KIND.with(|cell| cell.set(Kind::Keep));
    NOTICED.with(|cell| cell.set(false));
}

/// The rest of this command writes, so a missing seat is the login name,
/// or a short stable name, and [`announce_unknown`] can name it. The
/// `--seat` flag already stored by [`prepare`] stays.
pub fn mark_write() {
    KIND.with(|cell| cell.set(Kind::Write));
}

/// Print the unknown-host line once, when `seat` is that fallback on a write.
pub(crate) fn announce_unknown(seat: &crate::Seat) {
    if KIND.with(|cell| cell.get()) != Kind::Write {
        return;
    }
    if !seat.source.contains("unknown seat") {
        return;
    }
    say_unknown(&seat.seat);
}

/// The same line when this write's seat is the fallback, including a seat
/// taken from the most recent write that is still `unknown-<host>`.
/// A named seat stays quiet. The line is printed once for this state directory.
pub fn announce_named_unknown(seat: &crate::Seat) {
    if seat.source.contains("unknown seat") || seat.seat.starts_with("unknown-") {
        say_unknown(&seat.seat);
    }
}

fn say_unknown(seat: &str) {
    if NOTICED.with(|cell| cell.replace(true)) {
        return;
    }
    if hint_recorded() {
        return;
    }
    say!("{}", notice(seat));
    record_hint();
}

fn hint_recorded() -> bool {
    hint_path().is_some_and(|path| path.is_file())
}

fn record_hint() {
    let Some(path) = hint_path() else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    let _ = std::fs::write(path, "1\n");
}

fn hint_path() -> Option<PathBuf> {
    #[cfg(test)]
    std::env::var_os("XDG_STATE_HOME")?;
    Some(crate::state_base_dir().join("seat-hint"))
}

/// The seat and the rule phrase, when one of the six rules matches.
/// Each rule is evaluated only when earlier rules miss, so an explicit
/// seat, env file, map or parent record never reads the write log, and
/// `--seat`, `LJOS_SEAT`, env file or map hits never walk the process tree.
pub(crate) fn named_from_env() -> Option<(String, &'static str)> {
    if let Some(name) = FLAG
        .with(|slot| slot.borrow().clone())
        .as_deref()
        .and_then(usable)
    {
        return Some((name, "--seat"));
    }
    if let Some(name) = std::env::var("LJOS_SEAT").ok().as_deref().and_then(usable) {
        return Some((name, "LJOS_SEAT"));
    }
    if let Some(name) = seat_line(&read_files("env")) {
        return Some((name, "seat= line in the env file"));
    }
    if let Some((name, rule)) = resolved_map() {
        if let Some(name) = usable(&name) {
            return Some((name, rule));
        }
    }
    if let Some(name) = parent_record().as_deref().and_then(usable) {
        return Some((name, "parent process seat record"));
    }
    let path = writes_path()?;
    let session_ids = lookup_ids();
    let host = crate::sync::host();
    read_recent_seat(&path, &host, &session_ids)
        .map(|name| (name, "most recent write from this machine"))
}

/// Tail window read first from `seat-writes.log` before falling back to a full
/// scan when no matching entry lies near the end of an append-only log.
const WRITES_TAIL_BYTES: u64 = 64 * 1024;

fn read_recent_seat(path: &std::path::Path, host: &str, session_ids: &[String]) -> Option<String> {
    use std::io::{Read as _, Seek as _, SeekFrom};
    let mut file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    if len == 0 {
        return None;
    }
    if len > WRITES_TAIL_BYTES {
        if file.seek(SeekFrom::Start(len - WRITES_TAIL_BYTES)).is_ok() {
            let mut tail = Vec::with_capacity(usize::try_from(WRITES_TAIL_BYTES).unwrap_or(65_536));
            if file.read_to_end(&mut tail).is_ok() {
                if let Some(nl) = tail.iter().position(|&b| b == b'\n') {
                    let text = String::from_utf8_lossy(&tail[nl + 1..]);
                    if let Some(name) = recent_line(&text, host, session_ids) {
                        return Some(name);
                    }
                }
            }
        }
        let write_log = std::fs::read_to_string(path).ok()?;
        return recent_line(&write_log, host, session_ids);
    }
    let mut write_log = String::with_capacity(usize::try_from(len).unwrap_or(0));
    file.read_to_string(&mut write_log).ok()?;
    recent_line(&write_log, host, session_ids)
}

/// The seat a read or a write uses when [`named_from_env`] missed.
/// `None` for [`Kind::Keep`].
pub(crate) fn command_fallback() -> Option<crate::Seat> {
    let kind = KIND.with(|cell| cell.get());
    fallback_from(kind, &crate::sync::host(), login_name().as_deref())
}

/// A seat for a call that used to return `seat-unresolved`.
pub(crate) fn unresolved_seat() -> crate::Seat {
    command_fallback()
        .unwrap_or_else(|| write_seat_fallback(&crate::sync::host(), login_name().as_deref()))
}

/// True when `mine` is the read-every-seat sentinel.
#[must_use]
pub fn reads_every(mine: &str) -> bool {
    mine == EVERY_SEAT
}

/// One plain line for a write that had to pick a seat.
#[must_use]
pub fn notice(seat: &str) -> String {
    format!("ljos: no seat was named and this write uses {seat}, so run `export LJOS_SEAT=NAME`.")
}

/// Append one write so a later command can see the most recent seat.
pub fn note_seat_write(seat: &str) {
    let Ok(seat) = crate::validate_seat_name(seat) else {
        return;
    };
    let seat = seat.as_str();
    if usable(seat).is_none() || reads_every(seat) {
        return;
    }
    let Some(path) = writes_path() else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let sessions: Vec<String> = lookup_ids()
        .into_iter()
        .map(|id| id.replace(['\t', '\r', '\n'], ""))
        .filter(|id| !id.is_empty())
        .collect();
    // A per-conversation session seat (for example `cursor-kp9o1rltq2`,
    // written via MCP without a session env var) must never append a
    // sessionless row that later hijacks unrelated shells or a login terminal.
    if sessions.is_empty() && crate::split_session_seat(seat).is_some() {
        return;
    }
    let suffix = sessions
        .iter()
        .map(|id| format!("\t{id}"))
        .collect::<String>();
    let line = format!(
        "{}\t{seat}\t{}{suffix}\n",
        write_stamp(),
        crate::sync::host()
    );
    crate::row_file::append(&path, line.as_bytes(), 0o666);
    crate::row_file::cut(&path, WRITES_CAP as u64, |text| {
        Some(newest_writes(text, WRITES_CAP / 2))
    });
}

/// A write log longer than this is cut to its [`newest_writes`]. Every
/// command that no earlier rule names a seat for reads the whole log.
const WRITES_CAP: usize = 1024 * 1024;

/// The newest row of each seat, host and conversation in the write log
/// `text`, the only one of them [`recent_line`] can pick. When they do not
/// fit in `room` bytes, the oldest go.
fn newest_writes(text: &str, room: usize) -> String {
    let mut newest = std::collections::HashMap::new();
    for row in text.lines() {
        let Some((ts, writer)) = row.split_once('\t') else {
            continue;
        };
        let found = (stamp_key(ts), row);
        let kept = newest.entry(writer).or_insert_with(|| found.clone());
        if found.0 > kept.0 {
            *kept = found;
        }
    }
    let mut rows: Vec<(String, &str)> = newest.into_values().collect();
    rows.sort_unstable();
    let mut left = room;
    let fits = rows
        .iter()
        .rev()
        .take_while(|(_, row)| {
            let next = left.checked_sub(row.len() + 1);
            left = next.unwrap_or(0);
            next.is_some()
        })
        .count();
    rows[rows.len() - fits..]
        .iter()
        .map(|(_, row)| format!("{row}\n"))
        .collect()
}

/// Inputs the six rules read. Tests build this directly.
#[cfg(test)]
pub(crate) struct Inputs<'a> {
    pub flag: Option<&'a str>,
    pub ljos_seat: Option<&'a str>,
    pub env_file: &'a str,
    /// A seats.map or seats.toml hit, already keyed by the agent or
    /// conversation id.
    pub map_seat: Option<(&'a str, &'static str)>,
    pub parent_seat: Option<&'a str>,
    pub write_log: &'a str,
    /// Session ids carried by this invocation.
    pub session_ids: &'a [String],
    pub host: &'a str,
    /// `USER` or `LOGNAME`, when one is a usable seat. Tests set this
    /// directly. Production reads the login in [`login_name`].
    #[cfg_attr(not(test), allow(dead_code))]
    pub user: Option<&'a str>,
}

/// The first matching rule: the seat and the phrase doctor prints.
#[cfg(test)]
pub(crate) fn pick(inputs: &Inputs<'_>) -> Option<(String, &'static str)> {
    if let Some(name) = inputs.flag.and_then(usable) {
        return Some((name, "--seat"));
    }
    if let Some(name) = inputs.ljos_seat.and_then(usable) {
        return Some((name, "LJOS_SEAT"));
    }
    if let Some(name) = seat_line(inputs.env_file) {
        return Some((name, "seat= line in the env file"));
    }
    if let Some((name, rule)) = inputs.map_seat {
        if let Some(name) = usable(name) {
            return Some((name, rule));
        }
    }
    if let Some(name) = inputs.parent_seat.and_then(usable) {
        return Some((name, "parent process seat record"));
    }
    if let Some(name) = recent_line(inputs.write_log, inputs.host, inputs.session_ids) {
        return Some((name, "most recent write from this machine"));
    }
    None
}

/// The six rules plus the read and write fallbacks. `None` when `kind`
/// is [`Kind::Keep`] and no rule matched.
#[cfg(test)]
pub(crate) fn choose(inputs: &Inputs<'_>, kind: Kind) -> Option<(String, &'static str)> {
    if let Some(found) = pick(inputs) {
        return Some(found);
    }
    fallback_from(kind, inputs.host, inputs.user).map(|seat| {
        let rule = if seat.seat == EVERY_SEAT {
            "no seat rule matched; reading every seat"
        } else {
            "no seat rule matched; using an unknown seat"
        };
        (seat.seat, rule)
    })
}

fn fallback_from(kind: Kind, host: &str, user: Option<&str>) -> Option<crate::Seat> {
    match kind {
        Kind::Keep => None,
        Kind::Read => Some(whole(
            EVERY_SEAT,
            "no seat rule matched; reading every seat",
        )),
        Kind::Write => Some(write_seat_fallback(host, user)),
    }
}

fn write_seat_fallback(host: &str, user: Option<&str>) -> crate::Seat {
    let name = write_fallback_name(user, host);
    whole(&name, "no seat rule matched; using an unknown seat")
}

fn whole(name: &str, source: &str) -> crate::Seat {
    crate::Seat {
        seat: name.to_string(),
        holder: name.to_string(),
        source: source.to_string(),
    }
}

/// The seat a write uses when no rule matched.
///
/// A usable login name is that name. Without one, the name is `seat-`
/// plus seven hex digits of the host, so a runner hostname is not the
/// seat. Six digits are an old pid tag: `seat-7acf43` folds to `seat`,
/// which is not a seat, and a claim or a later export then misses it.
/// The same host always yields the same name. An explicit seat is not
/// passed here.
#[must_use]
pub fn write_fallback_name(user: Option<&str>, host: &str) -> String {
    if let Some(name) = user.and_then(usable) {
        return name;
    }
    let host = host.trim();
    let host = if host.is_empty() { "host" } else { host };
    let mut hash = 0x811c_9dc5_u32;
    for byte in host.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("seat-{:07x}", hash & 0x0fff_ffff)
}

fn login_name() -> Option<String> {
    for key in ["USER", "LOGNAME"] {
        if let Ok(value) = std::env::var(key) {
            if let Some(name) = usable(&value) {
                return Some(name);
            }
        }
    }
    // A shell that cleared `USER` still has an account. Unit tests keep
    // the name they passed in [`Inputs::user`] and do not read this.
    #[cfg(not(test))]
    if let Some(name) = crate::process_account().and_then(|name| usable(&name)) {
        return Some(name);
    }
    None
}

/// A name that can be a seat. A subagent id, a pronoun and an empty
/// string are not.
pub(crate) fn usable(name: &str) -> Option<String> {
    if name.bytes().any(|b| b.is_ascii_control()) {
        return None;
    }
    let name = name.trim();
    if name.is_empty() || crate::omitted_actor_name(name) || crate::is_raw_subagent_name(name) {
        return None;
    }
    let mapped = crate::seat_for_env(name);
    if mapped.is_empty()
        || mapped == "runner"
        || mapped == EVERY_SEAT
        || crate::omitted_actor_name(&mapped)
        || crate::is_raw_subagent_name(&mapped)
    {
        return None;
    }
    Some(mapped)
}

fn read_files(name: &str) -> String {
    let mut out = String::new();
    for path in config_files(name) {
        if let Ok(text) = std::fs::read_to_string(&path) {
            out.push_str(&text);
            if !text.ends_with('\n') {
                out.push('\n');
            }
        }
    }
    out
}

fn config_files(name: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(base) = crate::config_base() {
        out.push(base.join("ljos").join(name));
    }
    // `~/.config/ljos` is the file `load_seat_env` reads. Unit tests keep
    // the isolated config directory and do not read the login's files.
    #[cfg(not(test))]
    if let Some(home) = std::env::var_os("HOME") {
        let path = PathBuf::from(home).join(".config/ljos").join(name);
        if !out.iter().any(|have| have == &path) {
            out.push(path);
        }
    }
    out
}

fn resolved_map() -> Option<(String, &'static str)> {
    let text = read_files("seats.map");
    let ids = lookup_ids();
    if let Some(name) = map_hit(&text, &ids) {
        return Some((name, "seats.map"));
    }
    crate::mapped_box_seat()
        .and_then(|name| usable(&name))
        .map(|name| (name, "seats.toml"))
}

fn parent_record() -> Option<String> {
    for (pid, _) in crate::ancestry() {
        let path = crate::runtime_dir_path().join(format!("seat-{pid}"));
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Some(line) = text.lines().next() else {
            continue;
        };
        if let Some(name) = usable(line) {
            return Some(name);
        }
    }
    None
}

fn writes_path() -> Option<PathBuf> {
    #[cfg(test)]
    std::env::var_os("XDG_STATE_HOME")?;
    Some(crate::state_base_dir().join("seat-writes.log"))
}

fn seat_line(text: &str) -> Option<String> {
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() != "seat" {
            continue;
        }
        if let Some(name) = usable(value) {
            return Some(name);
        }
    }
    None
}

pub(crate) fn map_hit(text: &str, ids: &[String]) -> Option<String> {
    if text.is_empty() || ids.is_empty() {
        return None;
    }
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = if let Some((key, value)) = line.split_once('=') {
            (key.trim(), value.trim())
        } else {
            let mut parts = line.split_whitespace();
            let key = parts.next().unwrap_or("");
            let value = parts.next().unwrap_or("");
            (key, value)
        };
        if key.is_empty() || !ids.iter().any(|id| id == key) {
            continue;
        }
        if let Some(name) = usable(value) {
            return Some(name);
        }
    }
    None
}

fn lookup_ids() -> Vec<String> {
    let mut ids = Vec::new();
    let mut push = |value: String| {
        let value = value.trim().to_string();
        if value.len() >= 8 && !ids.iter().any(|have| have == &value) {
            ids.push(value);
        }
    };
    for (_, id) in crate::own_stamped_sessions() {
        push(id);
    }
    for key in [
        "CURSOR_AGENT_ID",
        "CLOUD_AGENT_ID",
        "AGENT_ID",
        "CURSOR_CONVERSATION_ID",
        "CODESPACE_NAME",
        "GITHUB_RUN_ID",
    ] {
        let own = std::env::var(key).ok();
        if let Some(value) = own.and_then(|own| crate::call_line::id_under(key, own)) {
            push(value);
        }
    }
    ids
}

/// RFC 3339 UTC with milliseconds. Older lines are whole seconds, with or
/// without `.000`, and still sort as that second.
fn write_stamp() -> String {
    let dur = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let coarse = crate::utc_at(dur.as_secs());
    match coarse.strip_suffix(".000Z") {
        Some(prefix) => format!("{prefix}.{:03}Z", dur.subsec_millis()),
        None => coarse,
    }
}

/// `ts` as a string that sorts by time. A stamp with no fraction is the
/// start of that second, the same as `.000Z`.
fn stamp_key(ts: &str) -> String {
    let ts = ts.trim();
    let Some(body) = ts.strip_suffix('Z') else {
        return ts.to_string();
    };
    if body.contains('.') {
        ts.to_string()
    } else {
        format!("{body}.000Z")
    }
}

fn recent_line(text: &str, host: &str, session_ids: &[String]) -> Option<String> {
    let host = host.trim();
    if host.is_empty() || text.is_empty() {
        return None;
    }
    let mut best: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    for line in text.lines() {
        let mut parts = line.split('\t');
        let Some(ts) = parts.next() else {
            continue;
        };
        let Some(seat) = parts.next() else {
            continue;
        };
        let Some(line_host) = parts.next() else {
            continue;
        };
        if line_host.trim() != host {
            continue;
        }
        let written_sessions: Vec<&str> =
            parts.map(str::trim).filter(|id| !id.is_empty()).collect();
        let same_session = if session_ids.is_empty() {
            written_sessions.is_empty()
        } else {
            written_sessions
                .iter()
                .any(|written| session_ids.iter().any(|current| current == written))
        };
        if !same_session {
            continue;
        }
        let Some(seat) = usable(seat) else {
            continue;
        };
        // A per-conversation session seat belongs only to its own session id,
        // never to an unrelated sessionless shell. And a person at their own
        // login terminal is never hijacked by an agent/harness seat from the
        // shared write log.
        if session_ids.is_empty() {
            if crate::split_session_seat(&seat).is_some() {
                continue;
            }
            if crate::person_present() && crate::family_key(&seat).is_some() {
                continue;
            }
        }
        let ts = stamp_key(ts);
        match best.get(&seat) {
            Some(have) if have.as_str() >= ts.as_str() => {}
            _ => {
                best.insert(seat, ts);
            }
        }
    }
    let max = best.values().max().cloned()?;
    let mut seats: Vec<String> = best
        .into_iter()
        .filter(|(_, ts)| ts == &max)
        .map(|(seat, _)| seat)
        .collect();
    if seats.len() == 1 {
        seats.pop()
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank() -> Inputs<'static> {
        Inputs {
            flag: None,
            ljos_seat: None,
            env_file: "",
            map_seat: None,
            parent_seat: None,
            write_log: "",
            session_ids: &[],
            host: "box",
            user: None,
        }
    }

    #[test]
    fn each_rule_stops_at_the_first_match_and_the_flag_wins() {
        let _env_read = crate::test_env_read_lock();
        let mut inputs = blank();
        inputs.flag = Some("saddle");
        inputs.ljos_seat = Some("envy");
        inputs.env_file = "seat=filed\n";
        inputs.map_seat = Some(("saddle-map", "seats.map"));
        inputs.parent_seat = Some("parent-seat");
        inputs.write_log = "2026-11-11T00:00:00Z\trecent\tbox\n";
        assert_eq!(pick(&inputs).unwrap(), ("saddle".into(), "--seat"));

        inputs.flag = None;
        assert_eq!(pick(&inputs).unwrap(), ("envy".into(), "LJOS_SEAT"));

        inputs.ljos_seat = None;
        assert_eq!(
            pick(&inputs).unwrap(),
            ("filed".into(), "seat= line in the env file")
        );

        inputs.env_file = "";
        assert_eq!(pick(&inputs).unwrap(), ("saddle-map".into(), "seats.map"));

        inputs.map_seat = Some(("toml-seat", "seats.toml"));
        assert_eq!(pick(&inputs).unwrap(), ("toml-seat".into(), "seats.toml"));

        inputs.map_seat = None;
        assert_eq!(
            pick(&inputs).unwrap(),
            ("parent-seat".into(), "parent process seat record")
        );

        inputs.parent_seat = None;
        assert_eq!(
            pick(&inputs).unwrap(),
            ("recent".into(), "most recent write from this machine")
        );
    }

    #[test]
    fn a_map_line_needs_the_agent_or_conversation_id() {
        let _env_read = crate::test_env_read_lock();
        let text = "# note\nbc-1234abcd = saddle\nother-id other\n";
        assert_eq!(
            map_hit(text, &["bc-1234abcd".into()]).as_deref(),
            Some("saddle")
        );
        assert!(map_hit(text, &["missing-id".into()]).is_none());
        assert!(map_hit("bc-1234abcd = sand-subagent-001\n", &["bc-1234abcd".into()]).is_none());
    }

    #[test]
    fn two_recent_seats_are_not_one_candidate() {
        let _env_read = crate::test_env_read_lock();
        let log = "\
2026-11-11T00:00:00Z\talice\tbox
2026-11-11T00:00:01Z\tbob\tbox
2026-11-11T00:00:01Z\talice\tbox
";
        assert!(recent_line(log, "box", &[]).is_none());
        let one = "\
2026-11-10T00:00:00Z\talice\tbox
2026-11-11T00:00:00Z\tbob\tbox
2026-11-11T00:00:00Z\tbob\tother
";
        assert_eq!(recent_line(one, "box", &[]).as_deref(), Some("bob"));
        assert!(recent_line(one, "elsewhere", &[]).is_none());
    }

    /// Two writes in one second used to read as every seat. The fraction
    /// names the later one. A line with no fraction is that second's start.
    #[test]
    fn a_later_fraction_in_the_same_second_is_the_recent_seat() {
        let _env_read = crate::test_env_read_lock();
        let log = "\
2026-11-11T00:00:01.100Z\talice\tbox
2026-11-11T00:00:01Z\tcarol\tbox
2026-11-11T00:00:01.250Z\tbob\tbox
";
        assert_eq!(recent_line(log, "box", &[]).as_deref(), Some("bob"));
        let tied = "\
2026-11-11T00:00:01.000Z\talice\tbox
2026-11-11T00:00:01Z\tbob\tbox
";
        assert!(
            recent_line(tied, "box", &[]).is_none(),
            "equal stamps stay a tie"
        );
        let stamp = write_stamp();
        let frac = stamp
            .trim_end_matches('Z')
            .rsplit_once('.')
            .map(|(_, frac)| frac)
            .unwrap_or("");
        assert_eq!(frac.len(), 3, "{stamp}");
        assert!(frac.chars().all(|c| c.is_ascii_digit()), "{stamp}");
    }

    #[test]
    fn a_write_only_names_sessions_recorded_with_it() {
        let _env_read = crate::test_env_read_lock();
        let one = "session-one-0001".to_string();
        let two = "session-two-0002".to_string();
        let log = "\
2026-11-11T00:00:00Z\talice\tbox\tsession-one-0001
2026-11-11T00:00:01Z\tbob\tbox\tsession-two-0002
";
        assert_eq!(
            recent_line(log, "box", std::slice::from_ref(&one)).as_deref(),
            Some("alice")
        );
        assert_eq!(
            recent_line(log, "box", std::slice::from_ref(&two)).as_deref(),
            Some("bob")
        );
        assert!(recent_line(log, "box", &["session-three-0003".into()]).is_none());
    }

    /// Random logs, with stamps that tie: every caller gets the same seat
    /// from the cut log as from the whole one.
    #[test]
    fn a_cut_write_log_names_the_same_seats() {
        let _env_read = crate::test_env_read_lock();
        let mut state = 1_u64;
        let mut roll = |sides: usize| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 33) as usize % sides
        };
        let seats = ["alice", "bob", "carol", "cursor-kp9o1rltq2"];
        let hosts = ["box", "other"];
        let stamps = ["01Z", "01.000Z", "01.250Z", "02Z", "02.000Z", "03.100Z"];
        let written = [
            "",
            "\tsession-one-0001",
            "\tsession-two-0002",
            "\tsession-one-0001\tsession-two-0002",
        ];
        let one = "session-one-0001".to_string();
        let two = "session-two-0002".to_string();
        let callers = [
            vec![],
            vec![one.clone()],
            vec![two.clone()],
            vec![one, two],
            vec!["session-three-0003".into()],
        ];
        let mut named = 0;
        for _ in 0..500 {
            let log: String = (0..1 + roll(30))
                .map(|_| {
                    format!(
                        "2026-11-11T00:00:{}\t{}\t{}{}\n",
                        stamps[roll(stamps.len())],
                        seats[roll(seats.len())],
                        hosts[roll(hosts.len())],
                        written[roll(written.len())],
                    )
                })
                .collect();
            let cut = newest_writes(&log, usize::MAX);
            for host in hosts {
                for ids in &callers {
                    let whole = recent_line(&log, host, ids);
                    named += usize::from(whole.is_some());
                    assert_eq!(recent_line(&cut, host, ids), whole, "{host} {ids:?}\n{log}");
                }
            }
        }
        assert!(named > 500, "{named} of 5000 questions had an answer");
    }

    #[test]
    fn a_write_log_past_its_room_loses_the_oldest_conversations() {
        let _env_read = crate::test_env_read_lock();
        let row = |second: u32, id: u32| {
            format!("2026-11-11T00:00:0{second}Z\talice\tbox\tsession-{id:04}\n")
        };
        let log = [row(1, 1), row(3, 3), row(2, 2), row(4, 1)].concat();
        let room = row(1, 1).len() * 2;
        assert_eq!(newest_writes(&log, room), [row(3, 3), row(4, 1)].concat());
        assert_eq!(newest_writes(&log, room - 1), row(4, 1));
        assert_eq!(newest_writes(&log, 0), "");
    }

    #[test]
    fn a_seat_write_cuts_a_long_log() {
        let _env_read = crate::test_env_read_lock();
        let _guard = crate::test_env_lock();
        let state = tempfile::tempdir().unwrap();
        // SAFETY: `test_env_lock` puts the variable back when it drops.
        unsafe { std::env::set_var("XDG_STATE_HOME", state.path()) };
        let path = writes_path().unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let old = "2026-11-11T00:00:00Z\talice\tbox\tsession-one-0001\n";
        crate::write_file(&path, old.repeat(WRITES_CAP / old.len())).unwrap();
        note_seat_write("bob");
        let log = std::fs::read_to_string(&path).unwrap();
        let rows: Vec<&str> = log.lines().collect();
        assert_eq!(rows.len(), 2, "the log was not cut");
        assert_eq!(rows[0], old.trim_end());
        assert!(rows[1].contains("\tbob\t"), "{}", rows[1]);
    }

    #[test]
    fn session_seat_never_matches_sessionless_caller() {
        let _env_read = crate::test_env_read_lock();
        let only_session = "2026-12-06T06:36:19.104Z\tcursor-kp9o1rltq2\tbox\n";
        assert!(
            recent_line(only_session, "box", &[]).is_none(),
            "session seat matched a sessionless caller"
        );
        let mixed = "\
2026-12-06T06:00:00.000Z\trgoswami\tbox
2026-12-06T06:36:19.104Z\tcursor-kp9o1rltq2\tbox
";
        assert_eq!(recent_line(mixed, "box", &[]).as_deref(), Some("rgoswami"));
    }

    #[test]
    fn person_at_terminal_ignores_harness_seats_in_write_log() {
        let _env_read = crate::test_env_read_lock();
        let log = "\
2026-12-06T06:00:00.000Z\trgoswami\tbox
2026-12-06T07:41:17.775Z\tcodex\tbox
2026-12-06T07:46:29.884Z\tcursor-8wvbejef6s\tbox
";
        crate::PERSON_AT_TERMINAL.with(|p| p.set(true));
        let person = crate::person_present();
        let at_term = recent_line(log, "box", &[]);
        crate::PERSON_AT_TERMINAL.with(|p| p.set(false));
        if person {
            assert_eq!(at_term.as_deref(), Some("rgoswami"));
        }
    }

    #[test]
    fn a_subagent_name_is_not_a_seat_and_the_next_rule_runs() {
        let _env_read = crate::test_env_read_lock();
        let mut inputs = blank();
        inputs.flag = Some("sand-subagent-001");
        inputs.ljos_seat = Some("example-host-sand-sub");
        inputs.env_file = "seat=saddle\n";
        assert_eq!(
            pick(&inputs).unwrap(),
            ("saddle".into(), "seat= line in the env file")
        );
    }

    #[test]
    fn reads_fall_back_to_every_seat_and_writes_to_unknown() {
        let _env_read = crate::test_env_read_lock();
        let mut inputs = blank();
        assert!(pick(&inputs).is_none());
        assert_eq!(
            choose(&inputs, Kind::Read).unwrap(),
            (
                EVERY_SEAT.into(),
                "no seat rule matched; reading every seat"
            )
        );
        let (seat, rule) = choose(&inputs, Kind::Write).unwrap();
        let fallback = write_fallback_name(None, "box");
        assert_eq!(seat, fallback);
        assert!(seat.starts_with("seat-"), "{seat}");
        assert!(!seat.contains("box"), "{seat}");
        assert!(!seat.starts_with("unknown-"), "{seat}");
        assert_eq!(rule, "no seat rule matched; using an unknown seat");
        assert!(choose(&inputs, Kind::Keep).is_none());
        let line = notice(&seat);
        assert_eq!(
            line,
            format!(
                "ljos: no seat was named and this write uses {seat}, so run `export LJOS_SEAT=NAME`."
            )
        );
        assert!(!line.contains('\n'), "{line}");
        inputs.user = Some("ada");
        assert_eq!(choose(&inputs, Kind::Write).unwrap().0, "ada");
        inputs.user = Some("seat");
        assert_eq!(choose(&inputs, Kind::Write).unwrap().0, fallback);
    }

    #[test]
    fn a_missing_login_stays_the_same_short_name() {
        let _env_read = crate::test_env_read_lock();
        let host = "runnervm-abc123";
        let once = write_fallback_name(None, host);
        assert_eq!(once, write_fallback_name(None, host));
        assert!(once.starts_with("seat-"));
        assert_eq!(once, write_fallback_name(Some("runner"), host));
        let suffix = once.strip_prefix("seat-").expect("seat- prefix");
        assert_eq!(suffix.len(), 7, "{once}");
        assert!(suffix.bytes().all(|b| b.is_ascii_hexdigit()), "{once}");
        assert!(!once.contains("runner"), "{once}");
        assert!(!once.contains(host), "{once}");
        assert_eq!(write_fallback_name(Some("ada"), host), "ada");
        // `runner` is not a seat, so a GitHub-hosted runner uses this name.
        // Seven hex digits stay whole. Six are an old pid tag and fold to
        // `seat`, which a claim refuses and an export does not repeat.
        for sample in ["box", "runnervm-abc123", "ip-10-0-140-140", ""] {
            let name = write_fallback_name(None, sample);
            assert_eq!(
                crate::canonical_seat_name(&name),
                name,
                "{sample} -> {name}"
            );
            assert_eq!(usable(&name).as_deref(), Some(name.as_str()), "{name}");
            assert_eq!(crate::claim_holder(&name).unwrap(), name, "{name}");
        }
    }

    #[test]
    fn an_explicit_seat_wins_over_a_later_rule() {
        let _env_read = crate::test_env_read_lock();
        let mut inputs = blank();
        inputs.flag = Some("saddle");
        inputs.ljos_seat = Some("other");
        let found = choose(&inputs, Kind::Write).unwrap();
        assert_eq!(found.0, "saddle");
        assert_eq!(found.1, "--seat");
    }

    #[test]
    fn usable_rejects_malformed_and_reserved_seat_names() {
        let _env_read = crate::test_env_read_lock();
        let too_long = "a".repeat(65);
        for bad in [
            "",
            "../evil",
            "a/b",
            "a\\b",
            "--flag",
            "-lead",
            "trail-",
            "a--b",
            "alice\nbob",
            "alice\tfoo",
            "alice\n",
            "caf\u{00e9}",
            "..",
            "---",
            "/",
            "\u{1f980}",
            "runner",
            "agent",
            "seat",
            "you",
            "every-seat",
            "sand-subagent-1",
            "example-host-sand-sub",
            too_long.as_str(),
        ] {
            assert!(
                usable(bad).is_none(),
                "usable unexpectedly accepted {bad:?}: {:?}",
                usable(bad)
            );
        }
        for good in [
            "cursor",
            "cursor-nrfrlk4f2u",
            "claude",
            "rgoswami",
            "impl-a",
            "ttech-rev-a",
            "rgplot-review-01",
            "seat-7acf430",
        ] {
            assert_eq!(usable(good).as_deref(), Some(good), "{good}");
        }
    }

    #[test]
    fn resolve_call_seat_rejects_malformed_explicit_seat_even_with_ljos_seat_set() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let saved = std::env::var_os("LJOS_SEAT");
        let saved_vissue_root = std::env::var_os("VISSUE_ROOT");
        let saved_issue_root = std::env::var_os("ISSUE_ROOT");
        let saved_vissue_config = std::env::var_os("VISSUE_CONFIG");
        let saved_home = std::env::var_os("HOME");
        let iso = tempfile::tempdir().unwrap();
        crate::with_env_mutation(|| unsafe {
            std::env::set_var("VISSUE_ROOT", iso.path());
            std::env::set_var("ISSUE_ROOT", iso.path());
            std::env::set_var("VISSUE_CONFIG", iso.path().join("no-config.toml"));
            std::env::set_var("HOME", iso.path());
        });
        let too_long = "a".repeat(65);
        let malformed = [
            "",
            "../evil",
            "a/b",
            "a\\b",
            "--flag",
            "alice\nbob",
            "alice\tfoo",
            "alice  bob",
            " Anneal Paper",
            "alice\n",
            "caf\u{00e9}",
            "..",
            "---",
            "/",
            "\u{1f980}",
            "runner",
            "agent",
            "seat",
            "you",
            "every-seat",
            "sand-subagent-1",
            "example-host-sand-sub",
            too_long.as_str(),
        ];

        for with_env in [false, true] {
            crate::with_env_mutation(|| unsafe {
                if with_env {
                    std::env::set_var("LJOS_SEAT", "saddle");
                } else {
                    std::env::remove_var("LJOS_SEAT");
                }
            });
            for bad in malformed {
                let res = crate::resolve_call_seat(Some(bad));
                assert!(
                    res.is_err(),
                    "resolve_call_seat(Some({bad:?})) with LJOS_SEAT={with_env} unexpectedly succeeded: {res:?}"
                );
            }
            assert!(
                crate::resolve_call_seat(Some("cursor")).is_ok(),
                "resolve_call_seat(Some(\"cursor\")) failed with LJOS_SEAT={with_env}"
            );
            for good in [
                "cursor-nrfrlk4f2u",
                "impl-a",
                "ttech-rev-a",
                "rgplot-review-01",
                "seat-7acf430",
            ] {
                let seat = crate::resolve_call_seat(Some(good)).unwrap_or_else(|err| {
                    panic!("resolve_call_seat(Some({good:?})) failed: {err:#}")
                });
                assert_eq!(seat.seat, good);
            }
            for (display, expected) in [
                ("Anneal Paper", "anneal-paper"),
                ("Disk Saver", "disk-saver"),
            ] {
                let seat = crate::resolve_call_seat(Some(display)).unwrap_or_else(|err| {
                    panic!("resolve_call_seat(Some({display:?})) failed: {err:#}")
                });
                assert_eq!(seat.seat, expected);
            }
        }

        crate::with_env_mutation(|| unsafe {
            for (key, prev) in [
                ("LJOS_SEAT", saved),
                ("VISSUE_ROOT", saved_vissue_root),
                ("ISSUE_ROOT", saved_issue_root),
                ("VISSUE_CONFIG", saved_vissue_config),
                ("HOME", saved_home),
            ] {
                match prev {
                    Some(v) => std::env::set_var(key, v),
                    None => std::env::remove_var(key),
                }
            }
        });
    }

    #[test]
    fn read_recent_seat_uses_tail_and_falls_back_on_tail_miss() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("seat-writes.log");
        let early = "2026-11-11T00:00:01.000Z\talice\tbox\tsession-early-0001\n";
        let filler = "2026-11-11T00:00:02.000Z\tbob\tother-host\tsession-noise-0002\n";
        let tail = "2026-11-11T00:00:03.000Z\tcarol\tbox\tsession-tail-0003\n";
        let repeats = (usize::try_from(WRITES_TAIL_BYTES).unwrap() / filler.len()) + 64;
        let mut body = String::with_capacity(early.len() + filler.len() * repeats + tail.len());
        body.push_str(early);
        for _ in 0..repeats {
            body.push_str(filler);
        }
        body.push_str(tail);
        crate::write_file(&path, body.as_bytes()).unwrap();

        assert_eq!(
            read_recent_seat(&path, "box", &["session-tail-0003".into()]).as_deref(),
            Some("carol")
        );
        assert_eq!(
            read_recent_seat(&path, "box", &["session-early-0001".into()]).as_deref(),
            Some("alice")
        );
        assert!(read_recent_seat(&path, "box", &["session-missing-0009".into()]).is_none());
    }
}
