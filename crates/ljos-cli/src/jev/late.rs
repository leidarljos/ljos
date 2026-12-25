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
    crate::hook_timed("correction_left", || settle(call, &noted.1));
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
fn settle(call: &HookCall, ids: &[String]) {
    store_match(call);
    let open = OPEN.take();
    let (Some(judge), Some(slot)) = (open.judge, slot_of(call)) else {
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
/// any id.
fn slot_of(call: &HookCall) -> Option<PathBuf> {
    let session = call.session.as_deref()?.trim();
    if session.is_empty() {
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

/// Put what the answer did into the slot, or remove the slot when it did
/// nothing. A slot that is another prompt's by now stays as it is.
fn close(path: &Path, asked: Asked, said: &Said) {
    locked(path, |_| {
        if read(path).is_none_or(|slot| slot.asked != asked) {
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
    // Most events find no slot, and one look is all that costs them.
    if !path.exists() {
        return None;
    }
    locked(path, |_| {
        let slot = read(path).filter(|slot| !slot.asked.is_old(now));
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
/// the wait. A subagent's events are not the prompt's.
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
    let slot = if subagent { None } else { slot_of(call) };
    let Some(said) = slot.and_then(|slot| take(&slot, ends, now)) else {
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
