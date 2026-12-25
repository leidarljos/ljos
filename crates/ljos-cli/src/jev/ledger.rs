//! What is kept about the calls: the answers for an identical request, the
//! month's spend, and one log row per decision.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

const LOG: &str = "jev-log.jsonl";
const COST: &str = "jev-cost.toml";
const COST_LOCK: &str = ".jev-cost.lock";

/// The kind of a row that says what became of a correction. Every other row
/// is a call to a judge.
pub(super) const CORRECTION: &str = "correction";

/// Whether a row of the log is a call to a judge.
pub(super) fn is_call(row: &Value) -> bool {
    row["kind"] != CORRECTION
}

/// SHA-256 of `data`, hex. The cache and the log store this, not the text.
#[must_use]
pub fn sha256_hex(data: &[u8]) -> String {
    use sha2::Digest as _;
    hex::encode(sha2::Sha256::digest(data))
}

/// Run `work` while this process holds the lock file `name` in `dir`.
///
/// Another ljos holds it only for as long as it takes to rewrite a small
/// file. One that keeps it longer is stopped or stuck, and the caller's row
/// is given up rather than the person's prompt: `None`, and `work` does not
/// run.
pub(super) fn locked<T>(dir: &Path, name: &str, work: impl FnOnce() -> T) -> Option<T> {
    use std::os::fd::AsRawFd as _;
    std::fs::create_dir_all(dir).ok()?;
    let path = dir.join(name);
    let (dir, name) = crate::open_state_dir(&path).ok()?;
    let flags = libc::O_RDWR | libc::O_CREAT;
    let file = crate::open_regular_at(&dir, &name, &path, flags, 0o600).ok()?;
    let until = Instant::now() + crate::ROW_LOCK_WAIT_TOTAL;
    // SAFETY: `file` owns the descriptor until this function returns, which
    // is also what lets the lock go.
    while unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return None;
        }
        std::thread::sleep(crate::flock_pause(Duration::from_millis(2), left));
    }
    Some(work())
}

/// `$XDG_CACHE_HOME/ljos/jev` without creating it yet.
pub(super) fn cache_dir_path() -> Option<PathBuf> {
    Some(
        std::env::var_os("XDG_CACHE_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?
            .join("ljos")
            .join("jev"),
    )
}

/// The answer to an identical request made within `days`.
pub(super) fn cached_in(cache: Option<&Path>, request: &str, days: u64) -> Option<Value> {
    if days == 0 {
        return None;
    }
    let hash = sha256_hex(request.as_bytes());
    let path = cache?.join(&hash);
    if !fresh(&path, days) {
        return None;
    }
    let entry: Value = serde_json::from_slice(&std::fs::read(&path).ok()?).ok()?;
    (entry["hash"].as_str() == Some(hash.as_str())).then(|| entry["reply"].clone())
}

/// Whether `path` was written within `days`.
fn fresh(path: &Path, days: u64) -> bool {
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .is_ok_and(|written| {
            written
                .elapsed()
                .map_or(true, |age| age <= Duration::from_secs(days * 86_400))
        })
}

/// Keep `reply` for an identical request, in a file named for the
/// request's hash. The file holds the hash and the reply, not the request.
/// Replies older than `days` are dropped on the way.
pub(super) fn keep_in(cache: Option<&Path>, request: &str, reply: &Value, days: u64) {
    let Some(dir) = cache else { return };
    if std::fs::create_dir_all(dir).is_err() || crate::change_mode(dir, 0o700).is_err() {
        return;
    }
    let hash = sha256_hex(request.as_bytes());
    let entry = json!({"hash": hash, "reply": reply});
    let _ = crate::rewrite_state_file(&dir.join(&hash), entry.to_string().as_bytes());
    sweep(dir, days);
}

/// Drop the kept replies that are too old to be given again.
fn sweep(dir: &Path, days: u64) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for path in entries.filter_map(|entry| Some(entry.ok()?.path())) {
        let ours = path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.bytes().take(64).all(|b| b.is_ascii_hexdigit()));
        if ours && !fresh(&path, days) {
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// Add one to this month's tally named `what` (`calls`, `cached`).
pub(super) fn count_in(state: Option<&Path>, what: &str) {
    let key = format!("{}-{what}", this_month());
    update_cost_in(state, |totals| {
        *totals.entry(key).or_default() += 1.0;
    });
}

/// Add a call's cost to this month's running total in the state directory,
/// so `ljos doctor` can say what the judges have cost.
pub(super) fn record_cost_in(state: Option<&Path>, cost: f64) {
    let month = this_month();
    update_cost_in(state, |totals| {
        *totals.entry(format!("{month}-calls")).or_default() += 1.0;
        *totals.entry(month).or_default() += cost;
    });
}

fn update_cost_in(state: Option<&Path>, change: impl FnOnce(&mut BTreeMap<String, f64>)) {
    let Some(dir) = state else { return };
    locked(dir, COST_LOCK, || {
        let mut totals = totals_in(dir).unwrap_or_default();
        change(&mut totals);
        if let Ok(text) = toml::to_string(&totals) {
            let _ = crate::rewrite_state_file(&dir.join(COST), text.as_bytes());
        }
    });
}

fn totals_in(dir: &Path) -> Option<BTreeMap<String, f64>> {
    let bytes = crate::read_state_file(&dir.join(COST)).ok()?;
    toml::from_str(std::str::from_utf8(&bytes).ok()?).ok()
}

fn this_month() -> String {
    crate::now_utc().chars().take(7).collect()
}

/// This month's recorded spend, in US dollars.
#[must_use]
pub fn month_cost() -> Option<f64> {
    totals_in(&state_dir()?)?.get(&this_month()).copied()
}

/// This month's tally named `what`: `calls` made, `cached` answered from
/// the cache.
#[must_use]
pub fn month_count(what: &str) -> u64 {
    state_dir()
        .and_then(|dir| totals_in(&dir))
        .and_then(|totals| totals.get(&format!("{}-{what}", this_month())).copied())
        .unwrap_or(0.0) as u64
}

/// How many calls this month made.
#[must_use]
pub fn month_calls() -> u64 {
    month_count("calls")
}

pub(super) fn state_dir() -> Option<PathBuf> {
    Some(crate::absolute_state_base()?.join("ljos"))
}

/// Every decision a judge was asked for, one JSON line each in the state
/// directory, so its probabilities can be scored once the outcomes are
/// known. What became of a correction has a row of its own ([`CORRECTION`]).
pub(super) fn log_in(state: Option<&Path>, entry: &Value) {
    let Some(dir) = state else { return };
    let _ = std::fs::create_dir_all(dir);
    let _ = crate::append_locked_row(
        &dir.join(LOG),
        format!("{entry}\n").as_bytes(),
        crate::Durability::BestEffort,
    );
}

/// The judge log, one JSON object per line. Missing file is an empty log.
#[must_use]
pub fn read_log() -> Vec<Value> {
    state_dir()
        .map(|dir| crate::read_state_file(&dir.join(LOG)).unwrap_or_default())
        .map(|bytes| crate::complete_rows(&bytes))
        .unwrap_or_default()
}

/// How a kind's calls ended, for its line in the score: the timeouts and
/// errors always, and what else there was.
fn endings(rows: &[&Value]) -> String {
    let count = |status: &str| rows.iter().filter(|e| e["status"] == status).count();
    let mut line = format!("{} timeout  {} error", count("timeout"), count("error"));
    for status in ["partial", "resting"] {
        match count(status) {
            0 => {}
            n => line.push_str(&format!("  {n} {status}")),
        }
    }
    if let Some(ms) = median_latency(rows) {
        line.push_str(&format!("  median {ms} ms"));
    }
    line
}

/// The middle latency of the calls that were answered over the wire.
pub(super) fn median_latency(rows: &[&Value]) -> Option<u64> {
    let mut took: Vec<u64> = rows
        .iter()
        .filter(|e| e["status"] == "ok")
        .filter_map(|e| e["latency_ms"].as_u64())
        .collect();
    took.sort_unstable();
    took.get(took.len() / 2).copied()
}

/// Per-decision accuracy and calibration. A ballot joins `about.issue` to
/// an outcome's choice. A decision with no outcome is counted and not
/// scored. Brier is the mean squared error of confidence against a hit.
/// ECE is the weighted gap between mean confidence and hit rate in ten bins.
#[must_use]
pub fn score_log(entries: &[Value], outcomes: &BTreeMap<String, String>) -> String {
    let mut kinds: BTreeMap<&str, Vec<&Value>> = BTreeMap::new();
    for entry in entries.iter().filter(|entry| is_call(entry)) {
        let kind = entry["kind"].as_str().unwrap_or("unknown");
        kinds.entry(kind).or_default().push(entry);
    }
    if kinds.is_empty() {
        return "no judge log\n".to_string();
    }
    kinds
        .iter()
        .map(|(kind, rows)| {
            let judged = rows.len();
            let ends = endings(rows);
            match (*kind == "ballot")
                .then(|| ballot_score(rows, outcomes))
                .flatten()
            {
                Some(score) => format!("{kind}  {judged} judged  {score}  {ends}\n"),
                None => format!("{kind}  {judged} judged  {ends}  no outcome to score\n"),
            }
        })
        .collect()
}

/// How the ballots with a known outcome did. `None` when none has one.
fn ballot_score(rows: &[&Value], outcomes: &BTreeMap<String, String>) -> Option<String> {
    /// The width of a calibration bin is one over this.
    const BINS: usize = 10;
    let scored: Vec<(f64, bool)> = rows
        .iter()
        .filter(|e| matches!(e["status"].as_str().unwrap_or("ok"), "ok" | "cache"))
        .filter_map(|e| {
            let outcome = outcomes.get(e["about"]["issue"].as_str()?)?;
            let ballot = &e["answers"]["ballot"];
            let sure = ballot["confidence"].as_f64().unwrap_or(0.0).clamp(0.0, 1.0);
            Some((sure, ballot["choice"].as_str()? == outcome))
        })
        .collect();
    if scored.is_empty() {
        return None;
    }
    let n = scored.len() as f64;
    let hit = |right: bool| f64::from(u8::from(right));
    let accuracy = scored.iter().map(|(_, right)| hit(*right)).sum::<f64>() / n;
    let brier = scored
        .iter()
        .map(|(sure, right)| (sure - hit(*right)).powi(2))
        .sum::<f64>()
        / n;
    // A bin's gap is weighted by its share of the ballots, so its count
    // cancels and the sums are enough.
    let mut gaps = [0.0_f64; BINS];
    for (sure, right) in &scored {
        gaps[((sure * BINS as f64) as usize).min(BINS - 1)] += sure - hit(*right);
    }
    let ece = gaps.iter().map(|gap| gap.abs()).sum::<f64>() / n;
    Some(format!(
        "{} with an outcome  accuracy {accuracy:.2}  brier {brier:.2}  ece {ece:.2}",
        scored.len()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_expired_reply_is_dropped_when_another_is_kept() {
        let _env_read = crate::test_env_read_lock();
        let cache = tempfile::tempdir().unwrap();
        let dir = cache.path().join("jev");
        let reply = json!({"answers": {}});
        keep_in(Some(&dir), "old", &reply, 7);
        let old = dir.join(sha256_hex(b"old"));
        let eight_days = Duration::from_secs(8 * 86_400);
        #[expect(
            clippy::disallowed_methods,
            reason = "opens a file that is not a git hook"
        )]
        let file = std::fs::File::options().write(true).open(&old).unwrap();
        file.set_modified(std::time::SystemTime::now() - eight_days)
            .unwrap();
        assert_eq!(cached_in(Some(&dir), "old", 7), None);
        assert_eq!(cached_in(Some(&dir), "old", 30), Some(reply.clone()));
        keep_in(Some(&dir), "new", &reply, 7);
        assert!(!old.exists(), "the old reply is gone");
        assert_eq!(cached_in(Some(&dir), "new", 7), Some(reply));
    }

    /// A stopped process that holds the lock costs the tally its row, not
    /// the person their prompt.
    #[test]
    fn a_lock_that_is_never_let_go_is_given_up() {
        let _env_read = crate::test_env_read_lock();
        let state = tempfile::tempdir().unwrap();
        let inner = locked(state.path(), COST_LOCK, || {
            let started = Instant::now();
            assert!(locked(state.path(), COST_LOCK, || ()).is_none());
            started.elapsed()
        });
        let waited = inner.expect("the first holder gets it");
        assert!(
            waited >= crate::ROW_LOCK_WAIT_TOTAL,
            "gave up at {waited:?}"
        );
        assert!(waited < Duration::from_secs(10), "waited {waited:?}");
        assert!(locked(state.path(), COST_LOCK, || ()).is_some());
    }

    #[test]
    fn a_months_calls_add_up() {
        let _env_read = crate::test_env_read_lock();
        let state = tempfile::tempdir().unwrap();
        let dir = Some(state.path());
        record_cost_in(dir, 0.25);
        record_cost_in(dir, 0.5);
        count_in(dir, "cached");
        let totals = totals_in(state.path()).unwrap();
        let month = this_month();
        assert_eq!(totals[&month], 0.75);
        assert_eq!(totals[&format!("{month}-calls")], 2.0);
        assert_eq!(totals[&format!("{month}-cached")], 1.0);
    }

    #[test]
    fn a_score_names_the_partial_answers_and_the_median_wait() {
        let _env_read = crate::test_env_read_lock();
        let row =
            |status: &str, ms: u64| json!({"kind": "hook", "status": status, "latency_ms": ms});
        let rows = [
            row("ok", 400),
            row("ok", 900),
            row("ok", 500),
            row("partial", 3000),
            row("cache", 1),
        ];
        assert_eq!(
            score_log(&rows, &BTreeMap::new()),
            "hook  5 judged  0 timeout  0 error  1 partial  median 500 ms  no outcome to score\n"
        );
    }
}
