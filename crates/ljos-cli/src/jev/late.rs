//! Who decides about a correction when the phrase list and the judge
//! differ, and what becomes of an answer that comes after the prompt hook
//! went on without it.
//!
//! With a judge on, a phrase match waits for the answer. An answer in time
//! decides: a yes stores the prompt, a clear no leaves it alone. Without one
//! the phrase list decides.
//!
//! A judge outlives the hook that asked it, and it still holds the prompt.
//! So it carries a late answer out itself: it stores the correction, or it
//! takes back what the phrase list stored. The agent hears of it at the next
//! hook event of the session. Between the two stands the session's slot, a
//! small private file with no word of the prompt in it. The hook writes it
//! when it goes on, the judge adds what its answer did, and the event that
//! tells the agent removes it. The stop that ends the turn and the next
//! prompt remove it too, and an answer that finds no slot of its own is
//! dropped.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};

use super::{ledger, Judgment};
use crate::subagent::now_ms;
use crate::{HookCall, HookShape};

/// The cue of a correction that only the judge found.
pub(crate) const JUDGED: &str = "judged";

/// How long a prompt waits for a late answer, in milliseconds. A judge that
/// has to load its model first answers within seconds. A turn that is still
/// at work after five minutes has left its prompt behind.
const KEPT_MS: u64 = 5 * 60 * 1000;

/// How long a prompt waits for the pack to take its correction. No call of a
/// prompt hook waits longer.
const STORE: Duration = Duration::from_millis(crate::SIDE_READ_CAP_MS);

/// The same for a judge that carries a late answer out, in milliseconds. No
/// prompt waits for it.
const LATE_STORE_MS: u64 = 3_000;

const LOCK: &str = ".lock";

/// What the prompt hook leaves open while the judge is asked.
#[derive(Default)]
struct Open {
    /// A phrase matched, and the judge may still say no.
    match_waits: bool,
    /// What the phrase list stored: the memory as sent, and as the pack
    /// answered it.
    posted: Option<(Value, Value)>,
    /// The judge that the hook went on without.
    judge: Option<Judge>,
}

thread_local! {
    static OPEN: RefCell<Open> = const {
        RefCell::new(Open {
            match_waits: false,
            posted: None,
            judge: None,
        })
    };
}

/// Make the note of a prompt, which asks the judge, and store the prompt
/// when it is a correction. `note` returns the note and its keys.
///
/// With a judge on, a match of the phrase list waits for [`decide`].
pub fn prompt(
    call: &HookCall,
    subagent: bool,
    note: impl FnOnce() -> (String, Vec<String>),
) -> (String, Vec<String>) {
    if call.event != "UserPromptSubmit" {
        return note();
    }
    let match_waits = crate::correction_cue(&call.cue).is_some() && super::enabled();
    OPEN.set(Open {
        match_waits,
        ..Open::default()
    });
    if !match_waits {
        crate::hook_timed("correction", || crate::store_correction(call));
    }
    let noted = note();
    crate::hook_timed("correction_left", || settle(call, subagent, &noted.1));
    noted
}

/// How long the hook waits for the judge. A match that waits has to be
/// stored before the hook's wall, so the wait leaves time for that.
pub(crate) fn wait(budget: Duration) -> Duration {
    let match_waits = OPEN.with_borrow(|open| open.match_waits);
    match crate::wall_left() {
        Some(left) if match_waits => budget.min(left.saturating_sub(STORE)),
        _ => budget,
    }
}

/// Decide about a correction once the judge has had its time. `judged` is
/// its answer, if one came. Returns its verdict, or `None` where the phrase
/// list decides.
pub(crate) fn decide(call: &HookCall, judged: Option<&Judgment>) -> Option<bool> {
    let Some((judged, correction)) = judged.and_then(|j| Some((j, j.corrects()?))) else {
        store_match(call);
        return None;
    };
    let matched = take_match();
    if correction {
        in_its_own_time(|| crate::store_judged_correction(call));
    } else if matched {
        let state = ledger::state_dir();
        let phrase = crate::correction_cue(&call.cue);
        log(state.as_deref(), phrase, judged, false, "not stored");
    }
    Some(correction)
}

/// Whether a match waited. It does not wait any longer.
fn take_match() -> bool {
    OPEN.with_borrow_mut(|open| std::mem::take(&mut open.match_waits))
}

/// Store a match that still waits: no judge decided about it.
fn store_match(call: &HookCall) {
    if !take_match() {
        return;
    }
    let posted = crate::correction_cue(&call.cue)
        .and_then(|cue| in_its_own_time(|| crate::file_correction(call, cue)));
    OPEN.with_borrow_mut(|open| open.posted = posted);
}

/// Run `store` with pack time of its own. It comes after the search, which
/// may have used up the hook's. The hook's wall still ends it.
fn in_its_own_time<T>(store: impl FnOnce() -> T) -> T {
    let _section = crate::pack_link::PackSection::enter(STORE);
    crate::with_whole_side_budget(store)
}

/// The hook goes on without the answer of `judge`.
pub(crate) fn went_on(judge: Judge) {
    OPEN.with_borrow_mut(|open| open.judge = Some(judge));
}

/// Store a match whose judge was never asked, and tell a judge that is still
/// at work what was done, so that it can carry its answer out. `ids` are the
/// keys of the note this prompt gets.
fn settle(call: &HookCall, subagent: bool, ids: &[String]) {
    store_match(call);
    let open = OPEN.take();
    let (Some(judge), Some(slot)) = (open.judge, slot_of(call, subagent)) else {
        return;
    };
    let cue = cue_of(call);
    let told = WentOn {
        slot,
        asked: Asked {
            at: now_ms(),
            by: std::process::id(),
        },
        phrase: crate::correction_cue(&call.cue).map(str::to_string),
        correction: if open.posted.is_none() {
            crate::correction_atom(call, cue)
        } else {
            None
        },
        stored: open.posted.map(|(atom, answer)| Stored::of(&atom, &answer)),
        cue: cue.to_string(),
        choice_told: ids.iter().any(|id| id == crate::CHOICE_KEY),
    };
    if wait_for(&told.slot, told.asked) {
        judge.tell(told);
    }
}

/// The cue a judged correction is stored under: its own phrase while the
/// session has stored none under it. That leaves [`JUDGED`] for a correction
/// that no phrase names.
pub(crate) fn cue_of(call: &HookCall) -> &'static str {
    let seen = crate::seen_ids(call.session.as_deref());
    crate::correction_cue(&call.cue)
        .filter(|cue| !seen.contains(&crate::correction_stored_key(cue)))
        .unwrap_or(JUDGED)
}

/// The line from the hook to a judge that is still at work. Dropped without
/// a word, it says that the answer came in time or that the hook is gone.
pub(crate) enum Judge {
    /// The worker's stdin.
    Worker(std::process::ChildStdin),
    /// A judge on a thread of this process.
    Thread(std::sync::mpsc::Sender<WentOn>),
}

impl Judge {
    fn tell(self, told: WentOn) {
        match self {
            Self::Worker(mut stdin) => {
                let Ok(line) = serde_json::to_string(&told) else {
                    return;
                };
                // A worker that is gone must not end the hook with it.
                let task = std::thread::spawn(move || {
                    use std::io::Write as _;
                    crate::block_sigpipe();
                    let _ = stdin.write_all(format!("{line}\n").as_bytes());
                });
                let _ = crate::join_soon(task);
            }
            Self::Thread(line) => {
                let _ = line.send(told);
            }
        }
    }
}

/// What the hook tells a judge that it goes on without. It holds the
/// prompt's words, so it goes to the judge directly and never to a file.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct WentOn {
    /// The session's slot, and the prompt that waits in it.
    slot: PathBuf,
    asked: Asked,
    /// The phrase that matched, one of the list ljos ships.
    phrase: Option<String>,
    /// What the phrase list stored.
    stored: Option<Stored>,
    /// What a yes stores when the phrase list stored nothing, and its cue.
    correction: Option<Value>,
    cue: String,
    /// The prompt's own note speaks of a choice already.
    choice_told: bool,
}

/// Carry out an answer that came late. `told` waits for the hook's word that
/// it went on. It gives none when the answer came in time or when the hook
/// is gone, and then there is nothing to do.
pub(crate) fn finish(
    judged: Option<&Judgment>,
    state: Option<&Path>,
    told: impl FnOnce() -> Option<WentOn>,
) {
    let Some(told) = told() else {
        return;
    };
    let said = judged.map(|judged| told.carry_out(judged, state, now_ms()));
    close(&told.slot, told.asked, &said.unwrap_or_default());
}

impl WentOn {
    /// Do what `judged` says about the correction, and log it.
    fn carry_out(&self, judged: &Judgment, state: Option<&Path>, now: u64) -> Said {
        let mut said = Said::default();
        let waits = !self.asked.is_old(now)
            && read(&self.slot).is_some_and(|slot| slot.asked == self.asked);
        let did = match (judged.corrects(), &self.correction, &self.stored) {
            (Some(true), Some(_), _) | (Some(false), _, Some(_)) if !waits => {
                Some("dropped: the prompt no longer waits")
            }
            (Some(true), Some(atom), _) => Some(if store(atom) {
                said.stored = Some(self.cue.clone());
                "stored"
            } else {
                "not stored: the pack did not take it"
            }),
            (Some(false), _, Some(stored)) => Some(match stored.take_back() {
                Ok(()) => {
                    said.taken_back.clone_from(&self.phrase);
                    "taken back"
                }
                Err(why) => why,
            }),
            _ => None,
        };
        if let Some(did) = did {
            log(state, self.phrase.as_deref(), judged, true, did);
        }
        said.choice = waits && !self.choice_told && judged.puts_a_choice() == Some(true);
        said
    }
}

/// Store the correction for the seat whose hook wrote `atom`. The judge has
/// no runner above it that would name one.
fn store(atom: &Value) -> bool {
    let source = |field: &str| atom["source"][field].as_str().unwrap_or("").to_string();
    let _seated = crate::Seated::enter(&crate::Seat {
        seat: source("seat"),
        holder: source("session"),
        source: "the prompt's hook".to_string(),
    });
    crate::with_pack_timeout(LATE_STORE_MS, || {
        crate::pack()
            .is_ok_and(|client| crate::admit::store_labelled(&client, atom.clone()).is_ok())
    })
}

/// What the phrase list stored, as far as taking it back needs it.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct Stored {
    id: String,
    /// This hook made the memory, and it closed no older one. The pack
    /// answers a text it already holds with the memory it has, and one it
    /// closed does not come back with a delete.
    own: bool,
    /// The pack refused the prose, and this machine keeps the memory.
    local: bool,
    /// The local copy of prose that the gate refuses: the directory it is
    /// kept in, and its id.
    copy: Option<(PathBuf, String)>,
}

impl Stored {
    /// What the pack's `answer` to the post of `atom` says.
    fn of(atom: &Value, answer: &Value) -> Self {
        let same = |field: &str| {
            let sent = &atom["source"][field];
            sent.is_string() && *sent == answer["source"][field]
        };
        let closed = answer["supersedes"].as_array().map_or(0, Vec::len);
        let refused = answer["prose"]["warning"]
            .as_str()
            .is_some_and(|why| !why.is_empty());
        let text = atom["text"].as_str().unwrap_or("");
        Self {
            id: answer["id"].as_str().unwrap_or("").to_string(),
            own: same("at") && same("session") && closed == 0,
            local: answer["kept"] == "local",
            copy: refused.then(|| {
                (
                    crate::memory_port::Place::current().home,
                    format!("local:{}", crate::verbatim::content_hash(text)),
                )
            }),
        }
    }

    /// Take the memory back, or say why it stays.
    fn take_back(&self) -> Result<(), &'static str> {
        if !self.own {
            return Err("kept: the pack held it before");
        }
        let gone = if self.local {
            crate::verbatim::remove(&self.id)
        } else {
            crate::with_pack_timeout(LATE_STORE_MS, || {
                crate::pack().is_ok_and(|client| {
                    client
                        .delete_atom(&client.workspace(), &self.id, None)
                        .is_ok()
                })
            })
        };
        if !gone {
            return Err("kept: the pack did not delete it");
        }
        if let Some((home, id)) = &self.copy {
            let _ = crate::memory_port::retire_copy(home, id);
        }
        Ok(())
    }
}

/// Say in the judge log what became of a correction. The row names the
/// phrase, one of the list ljos ships, and nothing else of the prompt.
fn log(state: Option<&Path>, phrase: Option<&str>, judged: &Judgment, late: bool, did: &str) {
    ledger::log_in(
        state,
        &json!({
            "ts": crate::now_utc(),
            "kind": ledger::CORRECTION,
            "phrase": phrase,
            "score": judged.correction,
            "cue_at": judged.cue_at,
            "late": late,
            "did": did,
        }),
    );
}

/// One session's slot.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Slot {
    asked: Asked,
    /// What the answer did, once it is there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    said: Option<Said>,
}

/// A prompt that waits, told from every other without its words: when its
/// hook went on, in milliseconds since the epoch, and that hook's process id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Asked {
    at: u64,
    by: u32,
}

impl Asked {
    fn is_old(self, now: u64) -> bool {
        now.saturating_sub(self.at) > KEPT_MS
    }
}

/// What a late answer did.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Said {
    /// The cue a correction was stored under.
    stored: Option<String>,
    /// The phrase whose match was taken back.
    taken_back: Option<String>,
    /// The prompt puts a choice that its note did not speak of.
    choice: bool,
}

/// Where the slot of this call's session lies. A hash makes a file name of
/// any id. A subagent has no slot: its runner may give it the session of the
/// agent that started it.
fn slot_of(call: &HookCall, subagent: bool) -> Option<PathBuf> {
    let session = call.session.as_deref()?.trim();
    if subagent || session.is_empty() {
        return None;
    }
    let name = &ledger::sha256_hex(session.as_bytes())[..32];
    let dir = crate::runtime_dir().join("late");
    Some(dir.join(format!("{name}.json")))
}

fn read(path: &Path) -> Option<Slot> {
    serde_json::from_slice(&crate::read_state_file(path).ok()?).ok()
}

fn write(path: &Path, slot: &Slot) -> bool {
    serde_json::to_vec(slot).is_ok_and(|bytes| crate::rewrite_state_file(path, &bytes).is_ok())
}

/// Run `work` while no other hook and no judge changes a slot.
fn locked<T>(slot: &Path, work: impl FnOnce(&Path) -> T) -> Option<T> {
    let dir = slot.parent()?;
    ledger::locked(dir, LOCK, || work(dir))
}

/// Let a prompt wait in its session's slot. The slots that other sessions
/// left behind go first.
fn wait_for(slot: &Path, asked: Asked) -> bool {
    locked(slot, |dir| {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let left = entry.file_name() != LOCK
                && read(&path).is_none_or(|slot| slot.asked.is_old(asked.at));
            if left {
                let _ = std::fs::remove_file(path);
            }
        }
        write(slot, &Slot { asked, said: None })
    })
    .unwrap_or(false)
}

/// Run `work` on the slot at `path`, while no other hook and no judge changes
/// it. Most events find none, and one look is all that costs them.
fn on_slot<T>(path: &Path, work: impl FnOnce(Option<Slot>) -> T) -> Option<T> {
    if !path.exists() {
        return None;
    }
    locked(path, |_| work(read(path)))
}

/// Put what the answer did into the slot, or remove the slot when it did
/// nothing. A slot that is another prompt's by now stays as it is.
fn close(path: &Path, asked: Asked, said: &Said) {
    on_slot(path, |slot| {
        if slot.is_none_or(|slot| slot.asked != asked) {
            return;
        }
        if *said == Said::default() {
            let _ = std::fs::remove_file(path);
        } else {
            let said = Some(said.clone());
            write(path, &Slot { asked, said });
        }
    });
}

/// Take what a late answer did, once. `ends` also ends the wait for one that
/// is not there yet.
fn take(path: &Path, ends: bool, now: u64) -> Option<Said> {
    on_slot(path, |slot| {
        let slot = slot.filter(|slot| !slot.asked.is_old(now));
        if ends || slot.as_ref().is_none_or(|slot| slot.said.is_some()) {
            let _ = std::fs::remove_file(path);
        }
        slot?.said
    })?
}

/// What a late answer did in this session, told at its next hook event, and
/// the keys that the seen list gains when the agent has it.
///
/// A tool result and the stop tell it in the prompt's own turn, and the next
/// prompt tells it when neither came. The stop and the next prompt also end
/// the wait.
#[must_use]
pub fn next_event(call: &HookCall, subagent: bool, stop_active: bool) -> (String, Vec<String>) {
    next_event_at(call, subagent, stop_active, now_ms())
}

fn next_event_at(
    call: &HookCall,
    subagent: bool,
    stop_active: bool,
    now: u64,
) -> (String, Vec<String>) {
    // `heard`: the runner hands the agent what this event prints. At a stop
    // that starts another round, which a round started so does not repeat.
    let (ends, heard) = match call.event.as_str() {
        "PostToolUse" | "PostToolUseFailure" => (false, true),
        "UserPromptSubmit" => (true, true),
        "Stop" => (
            true,
            !stop_active && !matches!(call.shape, HookShape::CamelCase | HookShape::Steps),
        ),
        "TurnEnd" => (true, false),
        _ => return Default::default(),
    };
    let Some(said) = slot_of(call, subagent).and_then(|slot| take(&slot, ends, now)) else {
        return Default::default();
    };
    let which = if call.event == "UserPromptSubmit" {
        "The prompt before this one"
    } else {
        "The prompt of this turn"
    };
    let session = call.session.as_deref();
    let seen = crate::seen_ids(session);
    let mut lines = Vec::new();
    let mut keys = Vec::new();
    if let Some(cue) = &said.stored {
        keys.push(crate::correction_stored_key(cue));
        let key = crate::correction_key(cue);
        if heard && !seen.contains(&key) {
            lines.push(crate::correction_line(which));
            keys.push(key);
        }
    }
    if let Some(phrase) = &said.taken_back {
        // The phrase counts again: this match was none.
        forget(
            session,
            &[
                crate::correction_key(phrase),
                crate::correction_stored_key(phrase),
            ],
        );
        // It leaves the agent nothing to do, so a stop is not held for it.
        if heard && call.event != "Stop" {
            lines.push(format!(
                "{which} is no correction after all: the judge said so late, and the hook took \
                 back what it had stored of it. There is nothing to write for it."
            ));
        }
    }
    if said.choice && heard && !seen.contains(crate::CHOICE_KEY) {
        lines.push(crate::choice_line(which));
        keys.push(crate::CHOICE_KEY.to_string());
    }
    (lines.join("\n"), keys)
}

/// Take `keys` off the session's seen list.
fn forget(session: Option<&str>, keys: &[String]) {
    let Some(path) = session.and_then(crate::seen_path) else {
        return;
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    let kept: String = text
        .lines()
        .filter(|line| !keys.iter().any(|key| key == line))
        .flat_map(|line| [line, "\n"])
        .collect();
    let _ = crate::write_file(&path, kept);
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{channel, Sender};
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    use super::super::stub::{Reply, Seen, Stub};
    use super::*;

    /// A correction that a phrase names.
    const FORGOT: &str = "You forgot to run the formatter. Run it before every commit.";
    /// A phrase names this one too, and it asks how the work stands.
    const PROGRESS: &str = "Why haven't you finished the review of the parser yet?";
    /// A correction that no phrase names.
    const UNNAMED: &str = "The tests belong on the build host. Do not run them here.";
    /// A choice that no phrase names.
    const CHOICE: &str = "Keep the parser in one crate, or split it in two?";

    /// A wait that a judge which may speak never uses up, and one that a
    /// judge which may not speak always does.
    const IN_TIME: u64 = 15_000;
    const TOO_SHORT: u64 = 50;

    /// How likely a judge finds a prompt a correction, and a choice.
    type Opinion = fn(&str) -> (f64, f64);

    /// A pack that finds the same two lessons for every prompt.
    #[derive(Default)]
    struct Pack {
        held: Mutex<Vec<Value>>,
        /// It answers a search too late for a hook.
        slow_search: AtomicBool,
        /// It turns away prose its gate refuses, as a writer does for a hook.
        strict: AtomicBool,
    }

    impl Pack {
        fn answer(&self, asked: &Seen) -> Reply {
            let line = asked.head.lines().next().unwrap_or("");
            if line.contains("/v1/search") {
                let hit = |id: &str, text: &str| {
                    json!({"id": id, "text": text, "score": 2.0, "kind": "lesson",
                           "ts": "2026-10-20T09:00:00.000Z", "entities": ["horizon:standing"],
                           "ballots": 2, "of": 3, "dense_rank": 1, "cosine": 0.7})
                };
                let reply = Reply::json(json!({"hits": [
                    hit("a", "The deploy script reads its token from the vault"),
                    hit("b", "The mirror syncs every night at two"),
                ]}));
                return if self.slow_search.load(Ordering::SeqCst) {
                    reply.after(Duration::from_secs(2))
                } else {
                    reply
                };
            }
            let mut held = self.held.lock().unwrap();
            if line.starts_with("POST /v1/atoms/delete ") {
                let before = held.len();
                held.retain(|atom| atom["id"] != asked.body["id"]);
                return if held.len() < before {
                    Reply::json(json!({"deleted": asked.body["id"]}))
                } else {
                    Reply::status(404, r#"{"error":"no such atom"}"#)
                };
            }
            if line.starts_with("POST /v1/atoms ") {
                let text = asked.body["text"].as_str().unwrap();
                if self.strict.load(Ordering::SeqCst)
                    && crate::pack_copy::gate_refusal(text).is_some()
                {
                    return Reply::status(400, r#"{"error":"atom sentence is very hard to read"}"#);
                }
                if let Some(old) = held.iter().find(|atom| atom["text"] == asked.body["text"]) {
                    return Reply::json(old.clone());
                }
                let mut atom = asked.body.clone();
                atom["id"] = Value::from(format!("{:032x}", held.len() + 1));
                held.push(atom.clone());
                return Reply::json(atom);
            }
            Reply::status(404, r#"{"error":"missing"}"#)
        }
    }

    /// A seat of its own: its judge, its pack and the directories its hooks
    /// write to.
    struct Seat {
        _env: crate::EnvLock,
        home: tempfile::TempDir,
        pack: Arc<Pack>,
        /// Lets the judge give one answer.
        speak: Sender<()>,
    }

    impl Seat {
        fn without_judge() -> Self {
            Self::with(None)
        }

        /// The judge answers when the test lets it, so late is not a
        /// question of how fast this machine is.
        fn new(opinion: Opinion) -> Self {
            Self::with(Some(opinion))
        }

        fn with(opinion: Option<Opinion>) -> Self {
            let env = crate::tests::env_guard();
            let home = tempfile::tempdir().unwrap();
            let (speak, may_speak) = channel();
            if let Some(opinion) = opinion {
                let may_speak = Mutex::new(may_speak);
                let judge = Stub::answering(move |asked| {
                    let _ = may_speak.lock().unwrap().recv();
                    let (correction, choice) = opinion(asked.body["state"].as_str().unwrap());
                    let noul = |p: f64| json!({ "noul": p });
                    Reply::json(json!({"answers": {
                        "bears_0": noul(0.0), "bears_1": noul(0.0),
                        "correction": noul(correction), "choice": noul(choice),
                    }}))
                });
                let config = home.path().join("config/ljos");
                std::fs::create_dir_all(&config).unwrap();
                let text = format!(
                    "enabled = true\nbackend = \"jev\"\nendpoint = \"{}\"\n\
                     key_env = \"LJOS_TEST_JUDGE_KEY\"\ncache_days = 0\nmin_words = 1\n\
                     min_candidates = 2\nbudget_ms = 20000\n",
                    judge.url
                );
                crate::write_file(config.join("jev.toml"), text).unwrap();
            }
            let pack = Arc::new(Pack::default());
            let served = {
                let pack = Arc::clone(&pack);
                Stub::answering(move |asked| pack.answer(asked))
            };
            crate::with_env_mutation(|| unsafe {
                for (key, dir) in [
                    ("HOME", "home"),
                    ("XDG_CONFIG_HOME", "config"),
                    ("XDG_STATE_HOME", "state"),
                    ("XDG_CACHE_HOME", "cache"),
                    ("XDG_DATA_HOME", "data"),
                    ("XDG_RUNTIME_DIR", "run"),
                    ("VISSUE_ROOT", "tracker"),
                ] {
                    let dir = home.path().join(dir);
                    std::fs::create_dir_all(&dir).unwrap();
                    std::env::set_var(key, dir);
                }
                std::env::set_var("PACKSET_URL", &served.url);
                std::env::set_var("PACKSET_TOKEN", "stub-pack-token");
                std::env::set_var("PACKSET_TIMEOUT_MS", "5000");
                std::env::set_var("LJOS_SEAT", "inky");
                std::env::set_var("LJOS_TEST_JUDGE_KEY", "stub-judge-key");
            });
            Self {
                _env: env,
                home,
                pack,
                speak,
            }
        }

        /// One prompt as the hook takes it. Returns what the agent hears.
        fn prompt(&self, session: &str, text: &str) -> String {
            let call = call("UserPromptSubmit", session, text);
            let (late, mut keys) = next_event(&call, false, false);
            let (note, mut ids) = prompt(&call, false, || crate::hook_note(&call, 5));
            ids.append(&mut keys);
            crate::mark_seen(Some(session), &ids);
            format!("{late}\n{note}")
        }

        /// What another event of the session tells the agent.
        fn event(&self, name: &str, session: &str) -> String {
            let (told, keys) = next_event(&call(name, session, ""), false, false);
            crate::mark_seen(Some(session), &keys);
            told
        }

        /// Let the judge speak after the hook went on, and wait until it has
        /// carried its answer out.
        fn late_answer(&self, session: &str) {
            let slot = slot(session);
            assert!(
                read(&slot).is_some_and(|slot| slot.said.is_none()),
                "the prompt waits for its answer"
            );
            self.speak.send(()).unwrap();
            until("the judge carried its answer out", || {
                read(&slot).is_none_or(|slot| slot.said.is_some())
            });
        }

        /// The texts the pack holds.
        fn held(&self) -> Vec<String> {
            let held = self.pack.held.lock().unwrap();
            held.iter()
                .map(|atom| atom["text"].as_str().unwrap().to_string())
                .collect()
        }

        /// The files under `dir` of this seat, with what they hold.
        fn files(&self, dir: &str) -> Vec<(String, String)> {
            let mut files = Vec::new();
            let mut dirs = vec![self.home.path().join(dir)];
            while let Some(dir) = dirs.pop() {
                for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                    if entry.path().is_dir() {
                        dirs.push(entry.path());
                        continue;
                    }
                    files.push((
                        entry.file_name().into_string().unwrap(),
                        String::from_utf8_lossy(&std::fs::read(entry.path()).unwrap()).into(),
                    ));
                }
            }
            files
        }
    }

    fn call(event: &str, session: &str, cue: &str) -> HookCall {
        HookCall {
            event: event.into(),
            cue: cue.into(),
            session: Some(session.into()),
            shape: HookShape::Asks,
        }
    }

    fn until(what: &str, done: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(30);
        while !done() {
            assert!(Instant::now() < end, "never: {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// What the judge log says became of the corrections.
    fn logged() -> Vec<Value> {
        ledger::read_log()
            .into_iter()
            .filter(|row| !ledger::is_call(row))
            .collect()
    }

    fn judged(correction: f64, choice: f64) -> Judgment {
        Judgment {
            correction,
            choice,
            cue_at: 0.5,
            ..Judgment::default()
        }
    }

    fn slot(session: &str) -> PathBuf {
        slot_of(&call("Stop", session, ""), false).unwrap()
    }

    /// A slot that waits since `at`, as the hook leaves it.
    fn waiting(session: &str, at: u64) -> (PathBuf, Asked) {
        let slot = slot(session);
        let asked = Asked {
            at,
            by: std::process::id(),
        };
        assert!(wait_for(&slot, asked));
        (slot, asked)
    }

    #[test]
    fn a_clear_no_in_time_keeps_a_phrase_match_out_and_the_log_says_so() {
        let _env_read = crate::test_env_read_lock();
        let seat = Seat::new(|_| (0.0, 0.0));
        let _wait = crate::JudgeBudget::hold(IN_TIME);
        seat.speak.send(()).unwrap();
        let heard = seat.prompt("one", PROGRESS);
        assert!(!heard.contains("correction"), "{heard}");
        assert_eq!(seat.held(), [""; 0]);
        let rows = logged();
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0]["phrase"], "why haven't you");
        assert_eq!(rows[0]["score"], 0.0);
        assert_eq!(rows[0]["late"], false);
        assert_eq!(rows[0]["did"], "not stored");
        assert!(!rows[0].to_string().contains("parser"), "{rows:?}");
        assert!(!crate::runtime_dir().join("late").exists());
    }

    #[test]
    fn a_yes_in_time_stores_the_prompt_once() {
        let _env_read = crate::test_env_read_lock();
        let seat = Seat::new(|_| (0.9, 0.0));
        let _wait = crate::JudgeBudget::hold(IN_TIME);
        for (session, text) in [("one", FORGOT), ("two", UNNAMED)] {
            seat.speak.send(()).unwrap();
            let heard = seat.prompt(session, text);
            assert!(
                heard.contains("This prompt reads as a correction."),
                "{heard}"
            );
        }
        assert_eq!(seat.held(), [FORGOT, UNNAMED]);
        assert_eq!(
            logged(),
            [Value::Null; 0],
            "a phrase match was not overruled"
        );
    }

    #[test]
    fn a_judge_that_is_not_sure_leaves_a_match_to_the_phrase_list() {
        let _env_read = crate::test_env_read_lock();
        let seat = Seat::new(|_| (0.5, 0.5));
        let _wait = crate::JudgeBudget::hold(IN_TIME);
        seat.speak.send(()).unwrap();
        let heard = seat.prompt("one", FORGOT);
        assert!(
            heard.contains("This prompt reads as a correction."),
            "{heard}"
        );
        assert_eq!(seat.held(), [FORGOT]);
    }

    /// The order of a hook with no judge: the correction first, then the
    /// note, and nothing kept for later.
    #[test]
    fn without_a_judge_a_match_is_stored_before_the_note() {
        let _env_read = crate::test_env_read_lock();
        let seat = Seat::without_judge();
        let call = call("UserPromptSubmit", "one", PROGRESS);
        let noted = prompt(&call, false, || {
            assert_eq!(seat.held(), [PROGRESS]);
            crate::hook_note(&call, 5)
        });
        assert!(
            noted.0.contains("This prompt reads as a correction."),
            "{noted:?}"
        );
        assert_eq!(seat.held(), [PROGRESS]);
        assert!(!crate::runtime_dir().join("late").exists());
    }

    #[test]
    fn a_late_yes_stores_the_correction_and_the_next_event_tells_it() {
        let _env_read = crate::test_env_read_lock();
        let seat = Seat::new(|_| (0.9, 0.0));
        let _wait = crate::JudgeBudget::hold(TOO_SHORT);
        let heard = seat.prompt("one", UNNAMED);
        assert!(!heard.contains("correction"), "{heard}");
        assert_eq!(seat.held(), [""; 0]);
        assert_eq!(seat.event("PostToolUse", "one"), "", "no answer yet");
        seat.late_answer("one");
        assert_eq!(seat.held(), [UNNAMED]);
        {
            let held = seat.pack.held.lock().unwrap();
            assert_eq!(held[0]["source"]["seat"], "inky", "{held:?}");
            assert_eq!(held[0]["hook"], true, "{held:?}");
        }
        let told = seat.event("PostToolUse", "one");
        assert!(
            told.starts_with("The prompt of this turn reads as a correction."),
            "{told}"
        );
        assert_eq!(seat.event("PostToolUse", "one"), "", "once");
        assert_eq!(logged()[0]["did"], "stored");
        assert_eq!(logged()[0]["late"], true);
        // The session has its judged correction now.
        assert!(crate::seen_ids(Some("one")).contains("correction-stored:judged"));
    }

    #[test]
    fn a_late_no_takes_a_phrase_match_back() {
        let _env_read = crate::test_env_read_lock();
        let seat = Seat::new(|_| (0.0, 0.0));
        let _wait = crate::JudgeBudget::hold(TOO_SHORT);
        let heard = seat.prompt("one", PROGRESS);
        assert!(
            heard.contains("This prompt reads as a correction."),
            "{heard}"
        );
        assert_eq!(seat.held(), [PROGRESS]);
        seat.late_answer("one");
        assert_eq!(seat.held(), [""; 0]);
        assert_eq!(logged()[0]["did"], "taken back");
        assert_eq!(logged()[0]["phrase"], "why haven't you");
        // The next prompt tells it when the turn had no other event.
        let _wait = crate::JudgeBudget::hold(IN_TIME);
        seat.speak.send(()).unwrap();
        let heard = seat.prompt("one", "Show me the open tickets.");
        assert!(
            heard.starts_with("The prompt before this one is no correction after all"),
            "{heard}"
        );
        let seen = crate::seen_ids(Some("one"));
        assert!(
            !seen.iter().any(|key| key.contains("why haven't you")),
            "the phrase counts again: {seen:?}"
        );
    }

    /// The pack answers a text it holds with the memory it has. That one was
    /// not this prompt's to take back.
    #[test]
    fn a_late_no_leaves_a_memory_that_was_there_before() {
        let _env_read = crate::test_env_read_lock();
        let seat = Seat::new(|_| (0.0, 0.0));
        let _wait = crate::JudgeBudget::hold(TOO_SHORT);
        seat.pack.held.lock().unwrap().push(json!({
            "id": "old", "text": PROGRESS,
            "source": {"at": "2026-10-20T09:00:00Z", "session": "another"},
        }));
        seat.prompt("one", PROGRESS);
        seat.late_answer("one");
        assert_eq!(seat.held(), [PROGRESS]);
        assert_eq!(logged()[0]["did"], "kept: the pack held it before");
        assert_eq!(seat.event("PostToolUse", "one"), "");
    }

    #[test]
    fn only_a_memory_this_hook_made_is_its_own() {
        let _env_read = crate::test_env_read_lock();
        let _env = crate::tests::env_guard();
        let sent = json!({"text": PROGRESS, "source": {"at": "t1", "session": "one"}});
        let answered = |change: fn(&mut Value)| {
            let mut answer = sent.clone();
            answer["id"] = "a".into();
            change(&mut answer);
            Stored::of(&sent, &answer)
        };
        assert!(answered(|_| ()).own);
        assert!(answered(|a| a["supersedes"] = json!([])).own);
        assert!(!answered(|a| a["source"]["at"] = "t0".into()).own);
        assert!(!answered(|a| a["source"]["session"] = "two".into()).own);
        assert!(!answered(|a| a["supersedes"] = json!(["b"])).own);
        assert!(!answered(|a| a["source"] = Value::Null).own);
    }

    /// Prose the gate refuses is kept on this machine, as a copy beside the
    /// pack's memory or in place of it. Neither is left behind.
    #[test]
    fn a_late_no_takes_back_prose_that_this_machine_keeps() {
        let _env_read = crate::test_env_read_lock();
        let seat = Seat::new(|_| (0.0, 0.0));
        let _wait = crate::JudgeBudget::hold(TOO_SHORT);
        for (session, strict) in [("one", false), ("two", true)] {
            seat.pack.strict.store(strict, Ordering::SeqCst);
            let text = format!(
                "Why haven't you finished part {session}? The parser is old. The lexer is new. \
                 Both need tests. The tests are slow. Say how far you are. Then go on."
            );
            assert!(crate::pack_copy::gate_refusal(&text).is_some());
            seat.prompt(session, &text);
            assert_eq!(seat.held().len(), usize::from(!strict));
            assert_eq!(seat.files("state/ljos/verbatim").len(), usize::from(strict));
            seat.late_answer(session);
            assert_eq!(seat.held(), [""; 0], "strict {strict}");
            assert_eq!(
                seat.files("state/ljos/verbatim").len(),
                0,
                "strict {strict}"
            );
        }
        assert_eq!(logged().len(), 2);
        assert!(logged().iter().all(|row| row["did"] == "taken back"));
        let mut copies = seat.files("tracker");
        copies.append(&mut seat.files("state"));
        copies.retain(|(_, text)| text.contains("Why haven't you") && text.contains("\"retired\""));
        assert_eq!(copies.len(), 2, "{copies:?}");
        for (name, text) in copies {
            assert!(text.contains("\"retired\": true"), "{name}: {text}");
        }
    }

    #[test]
    fn a_late_choice_is_told_once_a_session() {
        let _env_read = crate::test_env_read_lock();
        let seat = Seat::new(|_| (0.0, 0.9));
        let _wait = crate::JudgeBudget::hold(TOO_SHORT);
        let heard = seat.prompt("one", CHOICE);
        assert!(!heard.contains("puts a choice"), "{heard}");
        seat.late_answer("one");
        let told = seat.event("Stop", "one");
        assert!(
            told.starts_with("The prompt of this turn puts a choice."),
            "{told}"
        );
        // The session has heard it, and does not hear it of another prompt.
        let (slot, asked) = waiting("one", now_ms());
        let said = Said {
            choice: true,
            ..Said::default()
        };
        close(&slot, asked, &said);
        assert_eq!(seat.event("PostToolUse", "one"), "", "once a session");
        // A phrase named this choice, and the prompt's own note spoke of it.
        let heard = seat.prompt("two", "Which is better, one crate or two of them?");
        assert!(heard.contains("This prompt puts a choice."), "{heard}");
        seat.late_answer("two");
        assert_eq!(seat.event("Stop", "two"), "");
        assert_eq!(logged(), [Value::Null; 0], "no correction was at stake");
    }

    /// A stop that some runners do not hand on, or that was held already,
    /// ends the wait and says nothing.
    #[test]
    fn a_late_answer_is_told_where_the_agent_hears_it() {
        let _env_read = crate::test_env_read_lock();
        let _env = crate::tests::env_guard();
        for (event, shape, stop_active, heard) in [
            ("PostToolUse", HookShape::Asks, false, true),
            ("PostToolUse", HookShape::CamelCase, false, true),
            ("PostToolUseFailure", HookShape::Asks, false, true),
            ("Stop", HookShape::Asks, false, true),
            ("Stop", HookShape::Cursor, false, true),
            ("Stop", HookShape::Asks, true, false),
            ("Stop", HookShape::CamelCase, false, false),
            ("Stop", HookShape::Steps, false, false),
            ("TurnEnd", HookShape::Steps, false, false),
        ] {
            let what = format!("{event} {shape:?} {stop_active}");
            let (slot, asked) = waiting("one", now_ms());
            let said = Said {
                stored: Some(JUDGED.into()),
                ..Said::default()
            };
            close(&slot, asked, &said);
            let call = HookCall {
                shape,
                ..call(event, "one", "")
            };
            let (told, keys) = next_event(&call, false, stop_active);
            assert_eq!(told.contains("reads as a correction"), heard, "{what}");
            assert_eq!(keys.len(), 1 + usize::from(heard), "{what}: {keys:?}");
            assert!(!slot.exists(), "{what}");
        }
    }

    /// It leaves the agent nothing to do, so a stop is not held for it.
    #[test]
    fn a_stop_is_not_held_for_a_match_that_was_taken_back() {
        let _env_read = crate::test_env_read_lock();
        let _env = crate::tests::env_guard();
        let (slot, asked) = waiting("one", now_ms());
        let said = Said {
            taken_back: Some("why haven't you".into()),
            ..Said::default()
        };
        close(&slot, asked, &said);
        let told = next_event(&call("Stop", "one", ""), false, false);
        assert_eq!(told, (String::new(), Vec::new()));
        assert!(!slot.exists());
    }

    #[test]
    fn an_answer_after_the_turn_ended_is_dropped() {
        let _env_read = crate::test_env_read_lock();
        let seat = Seat::new(|state| (f64::from(u8::from(state.contains("build host"))), 0.9));
        let _wait = crate::JudgeBudget::hold(TOO_SHORT);
        for (session, text, left) in [("one", PROGRESS, 1), ("two", UNNAMED, 1)] {
            seat.prompt(session, text);
            assert_eq!(seat.event("Stop", session), "");
            seat.speak.send(()).unwrap();
            let rows = if session == "one" { 1 } else { 2 };
            until("the answer is logged", || logged().len() == rows);
            assert_eq!(
                logged()[rows - 1]["did"],
                "dropped: the prompt no longer waits"
            );
            assert_eq!(seat.held().len(), left, "{session}");
            assert_eq!(seat.event("PostToolUse", session), "");
        }
        assert_eq!(
            seat.held(),
            [PROGRESS],
            "stored in time, and not taken back"
        );
    }

    #[test]
    fn an_answer_that_is_minutes_old_is_dropped() {
        let _env_read = crate::test_env_read_lock();
        let seat = Seat::without_judge();
        let (slot, asked) = waiting("one", 1_000);
        // It comes too late for its prompt.
        let told = WentOn {
            slot: slot.clone(),
            asked,
            phrase: None,
            stored: None,
            correction: crate::correction_atom(&call("UserPromptSubmit", "one", UNNAMED), JUDGED),
            cue: JUDGED.into(),
            choice_told: false,
        };
        assert!(told.correction.is_some());
        let state = ledger::state_dir();
        let yes = judged(0.9, 0.9);
        let late = asked.at + KEPT_MS + 1;
        assert_eq!(
            told.carry_out(&yes, state.as_deref(), late),
            Said::default()
        );
        assert_eq!(logged()[0]["did"], "dropped: the prompt no longer waits");
        assert_eq!(seat.held(), [""; 0]);
        // It came in time, and nobody asked for it.
        let said = told.carry_out(&yes, state.as_deref(), late - 1);
        assert_eq!(said.stored.as_deref(), Some(JUDGED));
        assert!(said.choice);
        close(&slot, asked, &said);
        let event = call("PostToolUse", "one", "");
        let nothing = (String::new(), Vec::new());
        assert_eq!(next_event_at(&event, false, false, late), nothing);
        assert!(!slot.exists());
    }

    #[test]
    fn an_answer_reaches_its_own_session_and_not_a_subagent() {
        let _env_read = crate::test_env_read_lock();
        let _env = crate::tests::env_guard();
        let (slot, asked) = waiting("one", now_ms());
        let said = Said {
            stored: Some(JUDGED.into()),
            ..Said::default()
        };
        close(&slot, asked, &said);
        let nothing = (String::new(), Vec::new());
        for other in ["two", "", " "] {
            for event in ["PostToolUse", "Stop", "UserPromptSubmit"] {
                assert_eq!(next_event(&call(event, other, ""), false, false), nothing);
            }
        }
        for event in ["PostToolUse", "Stop", "UserPromptSubmit"] {
            assert_eq!(next_event(&call(event, "one", ""), true, false), nothing);
        }
        for event in ["PreToolUse", "SessionStart", "PreCompact"] {
            assert_eq!(next_event(&call(event, "one", ""), false, false), nothing);
        }
        let (told, _) = next_event(&call("PostToolUse", "one", ""), false, false);
        assert!(told.contains("reads as a correction"), "{told}");
    }

    #[test]
    fn a_subagent_s_brief_leaves_the_slot_of_its_parent_alone() {
        let _env_read = crate::test_env_read_lock();
        let seat = Seat::new(|_| (0.0, 0.0));
        let _wait = crate::JudgeBudget::hold(TOO_SHORT);
        let (slot, asked) = waiting("one", now_ms());
        let brief = call("UserPromptSubmit", "one", PROGRESS);
        prompt(&brief, true, || crate::hook_note(&brief, 5));
        assert_eq!(seat.held(), [PROGRESS], "the phrase list decides");
        assert_eq!(read(&slot).map(|slot| slot.asked), Some(asked));
        // No judge outlives its test.
        seat.speak.send(()).unwrap();
        until("the judge is done", || {
            ledger::read_log().iter().any(ledger::is_call)
        });
    }

    #[test]
    fn two_windows_at_once_each_get_their_own_answer() {
        let _env_read = crate::test_env_read_lock();
        let seat = Seat::new(|state| (f64::from(u8::from(state.contains("build host"))), 0.0));
        let _wait = crate::JudgeBudget::hold(TOO_SHORT);
        seat.prompt("one", PROGRESS);
        seat.prompt("two", UNNAMED);
        assert_eq!(seat.held(), [PROGRESS]);
        let slots = ["one", "two"].map(slot);
        assert!(slots.iter().all(|slot| read(slot).is_some()));
        seat.speak.send(()).unwrap();
        seat.speak.send(()).unwrap();
        until("both windows have their answer", || {
            slots
                .iter()
                .all(|slot| read(slot).is_some_and(|slot| slot.said.is_some()))
        });
        assert_eq!(seat.held(), [UNNAMED]);
        let one = seat.event("PostToolUse", "one");
        assert!(one.contains("is no correction after all"), "{one}");
        let two = seat.event("PostToolUse", "two");
        assert!(two.contains("reads as a correction"), "{two}");
    }

    /// The next prompt of a session takes the slot over, and the answer to
    /// the one before it finds no slot of its own.
    #[test]
    fn the_next_prompt_ends_the_wait_for_the_one_before() {
        let _env_read = crate::test_env_read_lock();
        let _env = crate::tests::env_guard();
        let (slot, first) = waiting("one", 1_000);
        let (_, second) = waiting("one", 2_000);
        let said = Said {
            choice: true,
            ..Said::default()
        };
        close(&slot, first, &said);
        let waits = Slot {
            asked: second,
            said: None,
        };
        assert_eq!(read(&slot), Some(waits), "the second prompt still waits");
        close(&slot, second, &said);
        assert_eq!(read(&slot).unwrap().said, Some(said));
    }

    #[test]
    fn a_slot_is_private_and_holds_no_word_of_the_prompt() {
        let _env_read = crate::test_env_read_lock();
        use std::os::unix::fs::PermissionsExt as _;
        let seat = Seat::new(|_| (0.0, 0.0));
        let _wait = crate::JudgeBudget::hold(TOO_SHORT);
        // One slot of a session that never came back, and one that is none.
        let (stale, _) = waiting("gone", 1_000);
        let broken = stale.with_file_name("broken.json");
        crate::write_file(&broken, "{").unwrap();
        seat.prompt("one", PROGRESS);
        assert!(!stale.exists() && !broken.exists(), "they go with the next");
        let slot = slot("one");
        let mode = std::fs::metadata(&slot).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        for _ in 0..2 {
            let kept = seat.files("run/ljos/late");
            assert_eq!(kept.len(), 2, "one slot and the lock: {kept:?}");
            for (name, text) in kept {
                for word in ["finished", "review", "parser", "one"] {
                    assert!(!text.contains(word), "{name}: {text}");
                }
                let hash = ledger::sha256_hex(PROGRESS.as_bytes());
                assert!(!text.contains(&hash), "{name}: {text}");
            }
            if read(&slot).unwrap().said.is_none() {
                seat.late_answer("one");
            }
        }
    }

    /// A search that never answers uses up the pack time of the hook. The
    /// correction behind it still has its own.
    #[test]
    fn a_search_that_times_out_does_not_cost_the_correction() {
        let _env_read = crate::test_env_read_lock();
        let seat = Seat::new(|_| (0.5, 0.5));
        seat.pack.slow_search.store(true, Ordering::SeqCst);
        let _wait = crate::JudgeBudget::hold(IN_TIME);
        seat.speak.send(()).unwrap();
        let _side = crate::arm_side_bound(&call("UserPromptSubmit", "one", FORGOT));
        seat.prompt("one", FORGOT);
        assert_eq!(crate::side_remaining_ms(), Some(0), "the search used it up");
        assert_eq!(seat.held(), [FORGOT]);
    }

    #[test]
    fn a_match_that_waits_leaves_time_to_store_it_before_the_wall() {
        let _env_read = crate::test_env_read_lock();
        let budget = Duration::from_millis(700);
        let waits = |match_waits| {
            OPEN.set(Open {
                match_waits,
                ..Open::default()
            });
            wait(budget)
        };
        assert_eq!(waits(true), budget, "a hook with no wall");
        let _wall = crate::arm_wall_budget_for(Duration::from_millis(900), "test wall");
        assert_eq!(waits(false), budget);
        assert!(waits(true) <= Duration::from_millis(500));
        OPEN.take();
    }

    /// The rows about corrections are none of a judge's calls.
    #[test]
    fn a_logged_correction_is_not_counted_as_a_call() {
        let _env_read = crate::test_env_read_lock();
        let _env = crate::tests::env_guard();
        let state = tempfile::tempdir().unwrap();
        log(
            Some(state.path()),
            Some("you forgot"),
            &judged(0.0, 0.0),
            false,
            "not stored",
        );
        let text = std::fs::read_to_string(state.path().join("jev-log.jsonl")).unwrap();
        let row: Value = serde_json::from_str(&text).unwrap();
        assert!(!ledger::is_call(&row), "{row}");
        let scored = ledger::score_log(&[row], &std::collections::BTreeMap::new());
        assert_eq!(scored, "no judge log\n");
    }
}
