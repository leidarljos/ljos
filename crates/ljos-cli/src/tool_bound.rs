//! The bound on one MCP tool call.
//!
//! A pack socket, a git command, a habitat child and an advisory lock stop
//! when this runs out, and the line names the one that did. The default is
//! 30 seconds. `LJOS_MCP_TIMEOUT_MS` is milliseconds. `LJOS_MCP_TIMEOUT` is
//! whole seconds and is used when the millisecond form is unset.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The bound when neither environment variable is set.
pub const DEFAULT: Duration = Duration::from_secs(30);

/// `PACK_QUIET`, `QUIET_HELD` and `PACK_TIMED_OUT` for one call.
///
/// `enter` is the first guard of a pile: it clears a quiet read and a
/// timeout already seen. `leave` clears them when the last guard drops.
pub(crate) struct PackFlags {
    quiet: AtomicBool,
    held: AtomicUsize,
    timed_out: AtomicBool,
}

impl PackFlags {
    pub(crate) const fn new() -> Self {
        Self {
            quiet: AtomicBool::new(false),
            held: AtomicUsize::new(0),
            timed_out: AtomicBool::new(false),
        }
    }

    pub(crate) fn enter(&self) {
        if self.held.fetch_add(1, Ordering::AcqRel) == 0 {
            self.quiet.store(false, Ordering::Relaxed);
            self.timed_out.store(false, Ordering::Relaxed);
        }
    }

    pub(crate) fn leave(&self) {
        if self.held.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.quiet.store(false, Ordering::Relaxed);
            self.timed_out.store(false, Ordering::Relaxed);
        }
    }

    pub(crate) fn holding(&self) -> bool {
        self.held.load(Ordering::Relaxed) > 0
    }

    pub(crate) fn quiet(&self) -> bool {
        self.holding() && self.quiet.load(Ordering::Relaxed)
    }

    pub(crate) fn mark_quiet(&self) {
        if self.holding() {
            self.quiet.store(true, Ordering::Relaxed);
        }
    }

    pub(crate) fn timed_out(&self) -> bool {
        self.timed_out.load(Ordering::Relaxed)
    }

    pub(crate) fn note_timeout(&self) {
        self.timed_out.store(true, Ordering::Relaxed);
    }
}

struct State {
    deadline: Instant,
    stage: Mutex<String>,
    failed: Mutex<Option<String>>,
    pack: Arc<PackFlags>,
    degraded_said: AtomicBool,
    degraded_line: Mutex<Option<String>>,
    /// Set by [`Ticket::expire`].
    /// `remaining` reads zero once this is set.
    #[cfg(test)]
    expired: AtomicBool,
    /// Counts `remaining` calls made before `expire` since `arm`.
    #[cfg(test)]
    reads: AtomicUsize,
    /// `0` keeps the clock.
    /// Every counted `remaining` read from read number `hold_after` on waits until `expire` fires, or once `HOLD_LIMIT` has passed.
    /// The read returns zero when `expire` fires.
    /// When `HOLD_LIMIT` ends first, the read falls through to the clock.
    #[cfg(test)]
    hold_after: AtomicUsize,
    /// Set by [`Ticket::expire_once_file`].
    /// Once this file exists, a `remaining` read expires the bound and
    /// reads zero. Reads before it exists keep the clock.
    #[cfg(test)]
    expire_file: Mutex<Option<std::path::PathBuf>>,
}

fn fresh(deadline: Instant, stage: String) -> Arc<State> {
    Arc::new(State {
        deadline,
        stage: Mutex::new(stage),
        failed: Mutex::new(None),
        pack: Arc::new(PackFlags::new()),
        degraded_said: AtomicBool::new(false),
        degraded_line: Mutex::new(None),
        #[cfg(test)]
        expired: AtomicBool::new(false),
        #[cfg(test)]
        reads: AtomicUsize::new(0),
        #[cfg(test)]
        hold_after: AtomicUsize::new(0),
        #[cfg(test)]
        expire_file: Mutex::new(None),
    })
}

tokio::task_local! {
    static CALL: Arc<State>;
}

thread_local! {
    static THREAD: std::cell::RefCell<Option<Arc<State>>> =
        const { std::cell::RefCell::new(None) };
}

/// Restores the bound the thread had before [`Ticket::bind`].
pub struct ThreadGuard {
    previous: Option<Arc<State>>,
}

impl Drop for ThreadGuard {
    fn drop(&mut self) {
        let previous = self.previous.take();
        THREAD.with(|slot| *slot.borrow_mut() = previous);
    }
}

/// The bound captured on the calling task, for a `spawn_blocking` thread.
pub struct Ticket(Arc<State>);

impl Ticket {
    /// Make this thread see the call's bound until the guard drops.
    #[must_use]
    pub fn bind(self) -> ThreadGuard {
        bind_thread(self.0)
    }
}

#[cfg(test)]
impl Ticket {
    /// `remaining` reads zero after this.
    pub(crate) fn expire(&self) {
        self.0.expired.store(true, Ordering::Release);
    }

    /// An `nth` of `0` keeps the clock.
    /// Every counted `remaining` read from the `nth` on waits until `expire` fires, or once `HOLD_LIMIT` has passed.
    /// The read returns zero when `expire` fires.
    /// When `HOLD_LIMIT` ends first, the read falls through to the clock.
    /// Earlier reads keep the clock.
    pub(crate) fn hold_after(&self, nth: usize) {
        self.0.hold_after.store(nth, Ordering::Release);
    }

    /// Once `path` exists, the next `remaining` read expires the bound, so
    /// it and every later read return zero.
    /// A read before then keeps the clock, however many reads came first.
    /// A child can write `path` as it starts.
    /// The bound then expires after the spawn.
    /// No count of earlier reads matters, and no thread has to see the file
    /// in time.
    pub(crate) fn expire_once_file(&self, path: &std::path::Path) {
        *locked(&self.0.expire_file) = Some(path.to_path_buf());
    }
}

fn bind_thread(state: Arc<State>) -> ThreadGuard {
    let previous = THREAD.with(|slot| slot.replace(Some(state)));
    ThreadGuard { previous }
}

fn current() -> Option<Arc<State>> {
    if let Some(state) = THREAD.with(|slot| slot.borrow().clone()) {
        return Some(state);
    }
    CALL.try_with(Arc::clone).ok()
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// How long a tool call may run.
#[must_use]
pub fn budget() -> Duration {
    timeout_span(
        std::env::var("LJOS_MCP_TIMEOUT_MS").ok().as_deref(),
        std::env::var("LJOS_MCP_TIMEOUT").ok().as_deref(),
    )
    .1
}

/// `LJOS_MCP_TIMEOUT_MS`, else `LJOS_MCP_TIMEOUT`, else [`DEFAULT`].
/// Zero and other text are skipped. A positive millisecond value wins.
#[must_use]
pub(crate) fn timeout_span(
    raw_ms: Option<&str>,
    raw_secs: Option<&str>,
) -> (crate::Counted, Duration) {
    if let Some(ms) = raw_ms.and_then(crate::positive_text) {
        return (crate::Counted::Used(ms), Duration::from_millis(ms));
    }
    if let Some(secs) = raw_secs.and_then(crate::positive_text) {
        return (crate::Counted::Used(secs), Duration::from_secs(secs));
    }
    (crate::Counted::Ignored(0), DEFAULT)
}

/// How `LJOS_MCP_TIMEOUT_MS` was read, given the seconds variable in the
/// process environment.
#[must_use]
pub(crate) fn timeout_ms_read(raw: &str) -> (crate::Counted, Duration) {
    let secs = std::env::var("LJOS_MCP_TIMEOUT").ok();
    let (_, span) = timeout_span(Some(raw), secs.as_deref());
    if crate::positive_text(raw).is_some() {
        (crate::Counted::Used(0), span)
    } else {
        (crate::Counted::Ignored(0), span)
    }
}

/// How `LJOS_MCP_TIMEOUT` was read, given the millisecond variable in the
/// process environment. A positive millisecond value wins, so this text
/// is ignored even when it is a positive number of seconds.
#[must_use]
pub(crate) fn timeout_secs_read(raw: &str) -> (crate::Counted, Duration) {
    let ms = std::env::var("LJOS_MCP_TIMEOUT_MS").ok();
    let ms_wins = ms.as_deref().and_then(crate::positive_text).is_some();
    let (_, span) = timeout_span(ms.as_deref(), Some(raw));
    if crate::positive_text(raw).is_some() && !ms_wins {
        (crate::Counted::Used(0), span)
    } else {
        (crate::Counted::Ignored(0), span)
    }
}

/// Whether this task or thread is inside a tool call's bound.
#[must_use]
pub fn armed() -> bool {
    current().is_some()
}

/// When the call must be done. `None` outside a tool call.
#[must_use]
pub fn deadline_instant() -> Option<Instant> {
    current().map(|state| state.deadline)
}

/// Time left in the call. `None` outside a tool call.
#[must_use]
pub fn remaining() -> Option<Duration> {
    #[cfg(test)]
    if let Some(zero) = forced_remaining() {
        return Some(zero);
    }
    deadline_instant().map(|deadline| deadline.saturating_duration_since(Instant::now()))
}

/// The held `remaining` read returns when `expire` fires, or once `HOLD_LIMIT` has passed.
#[cfg(test)]
pub(crate) const HOLD_LIMIT: Duration = Duration::from_secs(2);

/// The fake clock panics after this many reads or recorded steps.
#[cfg(test)]
const HOLD_STEP_CAP: usize = 16;

/// Clock and steps a test records in place of `Instant::now` and `std::thread::sleep`.
#[cfg(test)]
struct HoldClock {
    start: Instant,
    offset: Duration,
    reads: usize,
    steps: Vec<Duration>,
    /// `HOLD_CLOCK` expires the bound of `ticket` after this many steps.
    expire: Option<(usize, Ticket)>,
}

#[cfg(test)]
thread_local! {
    static HOLD_CLOCK: std::cell::RefCell<Option<HoldClock>> =
        const { std::cell::RefCell::new(None) };
}

/// `hold_poll` reads the clock once per step.
/// It returns when `expired` returns true, or when that read is at or after `until`.
/// The step is the smaller of 1 ms and the time left before `until`.
#[cfg(test)]
fn hold_poll(
    until: Instant,
    expired: impl Fn() -> bool,
    now: impl Fn() -> Instant,
    mut sleep: impl FnMut(Duration),
) {
    loop {
        if expired() {
            return;
        }
        let at = now();
        if at >= until {
            return;
        }
        sleep(Duration::from_millis(1).min(until.saturating_duration_since(at)));
    }
}

/// Counts one fake clock read and panics past `HOLD_STEP_CAP`.
#[cfg(test)]
fn count_read(reads: &mut usize) {
    *reads += 1;
    if *reads > HOLD_STEP_CAP {
        panic!("clock cap {reads}");
    }
}

/// Records one fake sleep step.
/// It panics on a zero step and past `HOLD_STEP_CAP` steps.
#[cfg(test)]
fn record_step(steps: &mut Vec<Duration>, step: Duration) {
    assert!(step > Duration::ZERO, "zero step {step:?}");
    steps.push(step);
    if steps.len() > HOLD_STEP_CAP {
        panic!("step cap {}", steps.len());
    }
}

/// Reads the clock for `hold_until`.
/// A set `HOLD_CLOCK` counts the read and returns `start + offset`.
/// An empty slot returns `Instant::now()`.
#[cfg(test)]
fn poll_now() -> Instant {
    HOLD_CLOCK.with(|slot| {
        let mut guard = slot.borrow_mut();
        if let Some(clock) = guard.as_mut() {
            count_read(&mut clock.reads);
            clock.start + clock.offset
        } else {
            Instant::now()
        }
    })
}

/// Handles one sleep step for `hold_until`.
/// A set `HOLD_CLOCK` records the step and moves its offset.
/// An empty slot passes the whole step to `real`.
#[cfg(test)]
fn poll_sleep_with(step: Duration, real: impl FnOnce(Duration)) {
    let recorded = HOLD_CLOCK.with(|slot| {
        let mut guard = slot.borrow_mut();
        let Some(clock) = guard.as_mut() else {
            return false;
        };
        record_step(&mut clock.steps, step);
        clock.offset += step;
        if let Some((after, ticket)) = clock.expire.as_ref() {
            if clock.steps.len() == *after {
                ticket.expire();
            }
        }
        true
    });
    if !recorded {
        real(step);
    }
}

/// Calls `poll_sleep_with` with `std::thread::sleep` as the real sleeper.
#[cfg(test)]
fn poll_sleep(step: Duration) {
    poll_sleep_with(step, std::thread::sleep);
}

/// Runs `hold_poll` for a held `remaining` read.
/// It passes `poll_now` as the clock and `poll_sleep` as the sleeper.
#[cfg(test)]
fn hold_until(until: Instant, expired: impl Fn() -> bool) {
    hold_poll(until, expired, poll_now, poll_sleep);
}

/// Clears `HOLD_CLOCK` when the test drive drops.
/// Drop has to run on the thread that armed it, where `HOLD_CLOCK` lives.
#[cfg(test)]
#[must_use]
struct HoldDrive(std::marker::PhantomData<*const ()>);

#[cfg(test)]
impl HoldDrive {
    fn arm(start: Instant) -> Self {
        HOLD_CLOCK.with(|slot| {
            *slot.borrow_mut() = Some(HoldClock {
                start,
                offset: Duration::ZERO,
                reads: 0,
                steps: Vec::new(),
                expire: None,
            });
        });
        Self(std::marker::PhantomData)
    }

    /// Arms a deferred expiry of the bound of `ticket`.
    /// `poll_sleep_with` expires that bound when the count of steps
    /// recorded since `arm` reaches `steps`.
    /// The check runs after each recorded step, so `steps` of 0 never fires.
    fn expire_after(&self, steps: usize, ticket: Ticket) {
        HOLD_CLOCK.with(|slot| {
            let mut guard = slot.borrow_mut();
            let clock = guard.as_mut().expect("hold clock");
            clock.expire = Some((steps, ticket));
        });
    }

    /// Returns the fake clock read count and the steps recorded so far.
    fn seen(&self) -> (usize, Vec<Duration>) {
        HOLD_CLOCK.with(|slot| {
            let guard = slot.borrow();
            let clock = guard.as_ref().expect("hold clock");
            (clock.reads, clock.steps.clone())
        })
    }
}

#[cfg(test)]
impl Drop for HoldDrive {
    fn drop(&mut self) {
        HOLD_CLOCK.with(|slot| *slot.borrow_mut() = None);
    }
}

/// Returns `Some(Duration::ZERO)` when a test has expired this bound.
/// Once the `expire_once_file` file exists, a read expires it first.
/// A `hold_after` of `0` keeps the clock.
/// A counted read from `hold_after` on waits in `hold_until` first.
/// Returns `None` to keep the clock.
#[cfg(test)]
fn forced_remaining() -> Option<Duration> {
    let state = current()?;
    let file_spent = locked(&state.expire_file)
        .as_deref()
        .is_some_and(std::path::Path::is_file);
    if file_spent {
        state.expired.store(true, Ordering::Release);
    }
    if state.expired.load(Ordering::Acquire) {
        return Some(Duration::ZERO);
    }
    let read = state.reads.fetch_add(1, Ordering::Relaxed) + 1;
    let hold_after = state.hold_after.load(Ordering::Acquire);
    if hold_after > 0 && read >= hold_after {
        let until = Instant::now() + HOLD_LIMIT;
        hold_until(until, || state.expired.load(Ordering::Acquire));
        if state.expired.load(Ordering::Acquire) {
            return Some(Duration::ZERO);
        }
    }
    None
}

/// The bound on this task, so a blocking thread can take it with it.
#[must_use]
pub fn ticket() -> Option<Ticket> {
    current().map(Ticket)
}

/// Name the wait in progress. A timeout line uses the latest name.
pub fn note(what: &str) {
    if let Some(state) = current() {
        *locked(&state.stage) = what.to_string();
    }
}

/// Name `what` until the guard drops, unless the bound has already run out.
pub fn stage(what: &str) -> StageGuard {
    let previous = current().map(|state| locked(&state.stage).clone());
    note(what);
    StageGuard { previous }
}

/// Puts the previous stage back. A spent bound keeps the name it timed out on.
pub struct StageGuard {
    previous: Option<String>,
}

impl Drop for StageGuard {
    fn drop(&mut self) {
        if remaining().is_some_and(|left| left.is_zero()) {
            return;
        }
        if let Some(previous) = self.previous.take() {
            note(&previous);
        }
    }
}

/// Remember the first timeout line for this call.
pub fn mark_failed(line: impl Into<String>) {
    let line = line.into();
    if let Some(state) = current() {
        let mut slot = locked(&state.failed);
        if slot.is_none() {
            *slot = Some(line);
        }
    }
}

/// The timeout line a wait already recorded, if one has.
#[must_use]
pub fn failure() -> Option<String> {
    current().and_then(|state| locked(&state.failed).clone())
}

/// Clear the timeout line recorded for this call.
///
/// A quiet-graph finish accepts the graph timeout and continues.
/// A `raw_ballot_json` timeout appends the `ljos learn` line on a close
/// and when the ticket stays open, and the finish continues. A later child
/// that reads `wall_left()` uses that leftover as its limit. `bounded_output`
/// returns at once when the leftover is zero. A captured child floors that
/// limit at one millisecond. A new timeout can be recorded. The tracker push
/// wait is at most
/// `LJOS_TRACKER_PUSH_WAIT`, and it stops sooner at `wall_left()` or
/// the time left in `LJOS_CALL_TIMEOUT` after `mark_finish`. A spent
/// budget ends the wait. After `mark_finish`, a rejected push in that
/// wait runs its fetch, rebase, push and commit lock on that deadline.
/// A stall there says the follow-up stopped and the checkout was left
/// clean. MCP `ljos_finish` leaves that persist deadline unset.
/// `finish` arms the deadline for the leftover push on the CLI and on
/// MCP, and a stall there is an empty string. A push still running
/// when the wait ends keeps going in the background, in and out of
/// `ljos finish`. `git gc` keeps going after `maybe_gc_tracker`
/// starts it.
pub(crate) fn clear_failure() {
    if let Some(state) = current() {
        *locked(&state.failed) = None;
    }
}

/// The recorded failure, cleared until this guard drops.
///
/// Dropping puts the saved line back through [`mark_failed`]. A line
/// recorded while the slot is clear stays.
#[must_use = "the failure line stays clear until this guard drops"]
pub(crate) struct SuspendedFailure {
    saved: Option<String>,
}

impl SuspendedFailure {
    /// Clear the recorded failure and hold the line that was there.
    pub(crate) fn suspend() -> Self {
        let saved = failure();
        clear_failure();
        Self { saved }
    }
}

impl Drop for SuspendedFailure {
    fn drop(&mut self) {
        if let Some(line) = self.saved.take() {
            mark_failed(line);
        }
    }
}

/// One line naming the wait that was in progress.
#[must_use]
pub fn timeout_line() -> String {
    let what = current()
        .map(|state| locked(&state.stage).clone())
        .filter(|what| !what.is_empty())
        .unwrap_or_else(|| "tool".to_string());
    format!("{what} timed out")
}

/// The pack flags for this call. `None` outside a tool call.
pub(crate) fn pack_flags() -> Option<Arc<PackFlags>> {
    current().map(|state| Arc::clone(&state.pack))
}

/// Record `line` for this call. False when no call is bound, or this call
/// already recorded one.
pub(crate) fn note_degraded(line: &str) -> bool {
    let Some(state) = current() else {
        return false;
    };
    let mut slot = locked(&state.degraded_line);
    if slot.is_some() {
        return false;
    }
    *slot = Some(line.to_string());
    state.degraded_said.store(true, Ordering::Release);
    true
}

/// Whether this call already recorded a degraded line.
pub(crate) fn degraded_said() -> bool {
    current().is_some_and(|state| state.degraded_said.load(Ordering::Acquire))
}

/// The degraded line this call recorded.
#[must_use]
pub fn degraded_line() -> Option<String> {
    current().and_then(|state| locked(&state.degraded_line).clone())
}

/// Run `fut` inside a fresh bound named `tool`.
pub async fn scope<F: std::future::Future>(tool: &str, fut: F) -> F::Output {
    let state = fresh(Instant::now() + budget(), tool.to_string());
    CALL.scope(state, fut).await
}

/// `spawn_blocking` that keeps this call's bound on the worker.
pub async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> T + Send + 'static,
) -> Result<T, tokio::task::JoinError> {
    tokio::task::spawn_blocking(worker(f)).await
}

/// Carry the caller's seat, conversation and deadline to a blocking worker.
pub(crate) fn worker<T: Send + 'static>(
    f: impl FnOnce() -> T + Send + 'static,
) -> impl FnOnce() -> T + Send + 'static {
    let ticket = ticket();
    let seat = crate::call_seat_now();
    let conversation = crate::call_conversation_now();
    let (session, agent) = crate::ballot_sig::call_session_snapshot();
    move || {
        let _guard = ticket.map(Ticket::bind);
        let _seat = seat.map(crate::BoundCallSeat::enter);
        let _conversation = conversation.map(crate::BoundCallConversation::enter);
        let _session = crate::ballot_sig::bind_call_session(session, agent);
        let _retry = crate::pack_link::CallRetryBudget::enter();
        f()
    }
}

/// Drop a bound a previous test left on this thread.
///
/// The guard clears the bound on the thread that drops it. A guard moved
/// to another thread leaves the bound behind, and the next test on this
/// thread would treat every child as timed out.
#[cfg(test)]
pub(crate) fn disarm() {
    THREAD.with(|slot| *slot.borrow_mut() = None);
}

/// Arm a bound on this thread. Tests use this. The guard clears it.
#[cfg(test)]
#[must_use]
pub(crate) fn arm(total: Duration) -> ThreadGuard {
    bind_thread(fresh(Instant::now() + total, String::new()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tool_budget_is_thirty_seconds_unless_configured() {
        let _env_read = crate::test_env_read_lock();
        let _g = crate::tests::env_guard();
        unsafe {
            std::env::remove_var("LJOS_MCP_TIMEOUT");
            std::env::remove_var("LJOS_MCP_TIMEOUT_MS");
        }
        assert_eq!(budget(), Duration::from_secs(30));
        unsafe { std::env::set_var("LJOS_MCP_TIMEOUT", "12") };
        assert_eq!(budget(), Duration::from_secs(12));
        unsafe { std::env::set_var("LJOS_MCP_TIMEOUT_MS", "250") };
        assert_eq!(budget(), Duration::from_millis(250));
    }

    /// A writer that accepts and then says nothing used to hold the call.
    #[test]
    fn a_silent_packsetd_stops_inside_the_tool_budget() {
        let _env_read = crate::test_env_read_lock();
        let _g = crate::tests::env_guard();
        let home = tempfile::tempdir().unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let mut buf = [0u8; 1024];
                let _ = std::io::Read::read(&mut stream, &mut buf);
                std::thread::sleep(Duration::from_secs(30));
            }
        });
        unsafe {
            std::env::set_var("HOME", home.path());
            std::env::set_var("PACKSET_URL", format!("http://{addr}"));
            std::env::remove_var("PACKSET_TOKEN");
            std::env::remove_var("PACKSET_TOKEN_FILE");
            std::env::remove_var("PACKSET_TIMEOUT_MS");
            std::env::remove_var("LJOS_IN_HOOK");
        }
        let _bound = arm(Duration::from_millis(400));
        let started = Instant::now();
        let err = crate::pack_link::PacksetClient::from_env()
            .expect("url")
            .status(None)
            .expect_err("a silent writer answers");
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "waited {:?}",
            started.elapsed()
        );
        let text = err.to_string();
        assert!(text.contains("packsetd timed out"), "{text}");
    }

    /// A habitat child that never exits, and a git-shaped child, both stop.
    #[test]
    fn a_hung_subprocess_stops_inside_the_tool_budget() {
        let _env_read = crate::test_env_read_lock();
        let _g = crate::tests::env_guard();
        let _bound = arm(Duration::from_millis(400));
        let started = Instant::now();
        let err = crate::run_captured("sh", &["-c", "exec sleep 30"]).unwrap_err();
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "habitat child waited {:?}",
            started.elapsed()
        );
        assert!(err.to_string().contains("sh timed out"), "{err}");

        let _bound = arm(Duration::from_millis(400));
        let started = Instant::now();
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut cmd = std::process::Command::new("sh");
        cmd.args(["-c", "exec sleep 30"]);
        let err = crate::bounded_output(&mut cmd).unwrap_err();
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "git-shaped child waited {:?}",
            started.elapsed()
        );
        assert!(err.to_string().contains("sh timed out"), "{err}");
    }

    /// An exclusive lock another holder keeps is given up at the bound.
    #[test]
    fn a_held_lock_stops_inside_the_tool_budget() {
        let _env_read = crate::test_env_read_lock();
        let _g = crate::tests::env_guard();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("held.lock");
        #[expect(
            clippy::disallowed_methods,
            reason = "opens a path that is not a git hook"
        )]
        let held = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .unwrap();
        {
            use std::os::unix::io::AsRawFd;
            assert_eq!(unsafe { libc::flock(held.as_raw_fd(), libc::LOCK_EX) }, 0);
        }
        let _bound = arm(Duration::from_millis(300));
        let started = Instant::now();
        let _lock = crate::CommitLock::acquire(&path);
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "lock waited {:?}",
            started.elapsed()
        );
        assert_eq!(failure().as_deref(), Some("lock timed out"));
    }

    /// A kernel wake can land after the duration passed to `sleep`, and 100 ms covers that wake.
    /// `the_hold_poll_steps_a_fake_clock_to_the_deadline` is the clamp check for `hold_poll`.
    const HOLD_WAKE_MARGIN: Duration = Duration::from_millis(100);

    #[test]
    fn a_held_read_returns_the_clock_once_hold_limit_passes() {
        let _env_read = crate::test_env_read_lock();
        let _bound = arm(Duration::from_secs(30));
        let ticket = ticket().expect("armed");
        ticket.hold_after(1);
        let started = Instant::now();
        let left = remaining().expect("clock");
        let elapsed = started.elapsed();
        assert!(left > Duration::from_secs(20), "clock {left:?}");
        assert!(
            elapsed >= HOLD_LIMIT && elapsed < HOLD_LIMIT + HOLD_WAKE_MARGIN,
            "elapsed {elapsed:?}"
        );
    }

    /// A fake clock reaches `until` after steps of 1 ms, 1 ms and 500 microseconds.
    /// When `expired` returns true the helper returns while the fake clock `start + offset` stays before `until`.
    /// An `expired` that is already true sleeps zero times and reads the clock zero times.
    /// An `until` equal to `start` sleeps zero times and reads the clock once.
    #[test]
    fn the_hold_poll_steps_a_fake_clock_to_the_deadline() {
        let _env_read = crate::test_env_read_lock();
        let start = Instant::now();
        let until = start + Duration::from_micros(2500);
        let offset = std::cell::Cell::new(Duration::ZERO);
        let recorded = std::cell::RefCell::new(Vec::new());
        let reads = std::cell::Cell::new(0usize);
        let mut sleep = |step: Duration| {
            record_step(&mut recorded.borrow_mut(), step);
            offset.set(offset.get() + step);
        };
        let now = || {
            let mut n = reads.get();
            count_read(&mut n);
            reads.set(n);
            start + offset.get()
        };

        hold_poll(until, || false, now, &mut sleep);
        let steps = recorded.borrow().clone();
        assert_eq!(reads.get(), 4, "clock reads {}", reads.get());
        assert_eq!(start + offset.get(), until);
        assert!(
            steps.iter().all(|step| *step <= Duration::from_millis(1)),
            "{steps:?}"
        );
        assert_eq!(
            steps.as_slice(),
            &[
                Duration::from_millis(1),
                Duration::from_millis(1),
                Duration::from_micros(500),
            ]
        );

        offset.set(Duration::ZERO);
        recorded.borrow_mut().clear();
        reads.set(0);
        let expire_after = 2;
        hold_poll(
            until,
            || recorded.borrow().len() >= expire_after,
            now,
            &mut sleep,
        );
        let clock = start + offset.get();
        assert!(clock < until, "clock {clock:?}");
        assert_eq!(reads.get(), 2, "expire reads {}", reads.get());
        assert_eq!(
            recorded.borrow().as_slice(),
            &[Duration::from_millis(1), Duration::from_millis(1)]
        );

        offset.set(Duration::ZERO);
        recorded.borrow_mut().clear();
        reads.set(0);
        hold_poll(until, || true, now, &mut sleep);
        let slept = recorded.borrow().clone();
        assert!(slept.is_empty(), "expired on entry slept {slept:?}");
        assert_eq!(reads.get(), 0, "expired on entry reads {}", reads.get());

        offset.set(Duration::ZERO);
        recorded.borrow_mut().clear();
        reads.set(0);
        hold_poll(start, || false, now, &mut sleep);
        let slept = recorded.borrow().clone();
        assert!(slept.is_empty(), "until at the clock slept {slept:?}");
        assert_eq!(reads.get(), 1, "until at the clock reads {}", reads.get());
    }

    /// `hold_until` records each step the sleeper receives, including the short last step.
    #[test]
    fn the_hold_until_drive_records_each_step() {
        let _env_read = crate::test_env_read_lock();
        let start = Instant::now();
        let drive = HoldDrive::arm(start);
        hold_until(start + Duration::from_micros(2500), || false);
        let (reads, steps) = drive.seen();
        assert_eq!(reads, 4, "clock reads {reads}");
        assert_eq!(
            steps.as_slice(),
            &[
                Duration::from_millis(1),
                Duration::from_millis(1),
                Duration::from_micros(500),
            ]
        );
    }

    /// A held `remaining` read sleeps through `hold_until` on the fake clock.
    /// The drive expires the bound after 3 steps, and the read returns zero.
    #[test]
    fn a_held_read_steps_the_hold_drive_until_expire() {
        let _env_read = crate::test_env_read_lock();
        let _bound = arm(Duration::from_secs(30));
        ticket().expect("armed").hold_after(1);
        let drive = HoldDrive::arm(Instant::now());
        drive.expire_after(3, ticket().expect("armed"));
        let started = Instant::now();
        assert_eq!(remaining(), Some(Duration::ZERO));
        let elapsed = started.elapsed();
        let (reads, steps) = drive.seen();
        assert_eq!(reads, 3, "clock reads {reads}");
        assert_eq!(steps.as_slice(), &[Duration::from_millis(1); 3]);
        assert!(elapsed < HOLD_LIMIT, "elapsed {elapsed:?}");
    }

    /// Reads before the file exists keep the clock, however many there are.
    /// The `attempt_limit` read before a spawn is one of them.
    /// Once the file exists, each read returns zero with no hold.
    #[test]
    fn a_file_expiry_reads_zero_only_once_the_file_exists() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("started");
        let _bound = arm(Duration::from_secs(30));
        ticket().expect("armed").expire_once_file(&marker);
        for _ in 0..8 {
            let left = remaining().expect("clock");
            assert!(left > Duration::from_secs(20), "clock {left:?}");
        }
        crate::write_file(&marker, b"").unwrap();
        let drive = HoldDrive::arm(Instant::now());
        assert_eq!(remaining(), Some(Duration::ZERO));
        assert_eq!(remaining(), Some(Duration::ZERO));
        let (reads, steps) = drive.seen();
        assert_eq!(reads, 0, "clock reads {reads}");
        assert!(steps.is_empty(), "hold steps {steps:?}");
    }

    /// `poll_sleep_with` fires `expire_after` only on an equal step count.
    /// A count of 0, a passed count and a count still ahead leave it live.
    #[test]
    fn an_expiry_count_fires_only_on_an_equal_step() {
        let _env_read = crate::test_env_read_lock();
        fn no_sleep(_: Duration) {
            panic!("an armed slot slept for real");
        }
        fn assert_live(what: &str) {
            let left = remaining();
            let live =
                left.is_some_and(|left| left > Duration::ZERO && left <= Duration::from_secs(30));
            assert!(live, "{what} is not live: {left:?}");
        }
        let _bound = arm(Duration::from_secs(30));
        let drive = HoldDrive::arm(Instant::now());
        let step = Duration::from_millis(1);

        drive.expire_after(0, ticket().expect("armed"));
        poll_sleep_with(step, no_sleep);
        assert_live("a count of 0");

        poll_sleep_with(step, no_sleep);
        drive.expire_after(1, ticket().expect("armed"));
        poll_sleep_with(step, no_sleep);
        assert_live("a passed count");

        drive.expire_after(5, ticket().expect("armed"));
        poll_sleep_with(step, no_sleep);
        assert_live("a count still ahead");
        poll_sleep_with(step, no_sleep);
        assert_eq!(remaining(), Some(Duration::ZERO));
        assert_eq!(drive.seen().1, vec![step; 5]);
    }

    /// An empty slot gives the real sleeper the whole step.
    /// An armed slot records the step instead.
    #[test]
    fn an_empty_hold_slot_sleeps_the_whole_step() {
        let _env_read = crate::test_env_read_lock();
        let got = std::cell::Cell::new(None);
        poll_sleep_with(Duration::from_micros(250), |step| got.set(Some(step)));
        assert_eq!(got.get(), Some(Duration::from_micros(250)));
        let drive = HoldDrive::arm(Instant::now());
        let slept = std::cell::Cell::new(false);
        poll_sleep_with(Duration::from_micros(250), |_| slept.set(true));
        assert!(!slept.get(), "an armed slot slept for real");
        assert_eq!(drive.seen().1, vec![Duration::from_micros(250)]);
    }

    /// `HoldDrive` is not `Send`, so it drops on the thread that armed it.
    /// That drop clears the slot of that thread.
    #[test]
    fn the_hold_drive_stays_on_its_thread() {
        let _env_read = crate::test_env_read_lock();
        trait AmbiguousIfSend<A> {
            fn some_item() {}
        }
        impl<T: ?Sized> AmbiguousIfSend<()> for T {}
        impl<T: ?Sized + Send> AmbiguousIfSend<u8> for T {}
        let _ = <HoldDrive as AmbiguousIfSend<_>>::some_item;
    }

    /// The fake clock passes `HOLD_STEP_CAP` reads and panics on the next.
    #[test]
    fn the_clock_cap_passes_hold_step_cap_reads_and_stops_the_next() {
        let _env_read = crate::test_env_read_lock();
        let mut reads = 0;
        for _ in 0..HOLD_STEP_CAP {
            count_read(&mut reads);
        }
        assert_eq!(reads, HOLD_STEP_CAP);
        let over = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            count_read(&mut reads);
        }));
        let payload = over.expect_err("a read past the cap");
        assert_eq!(
            payload.downcast_ref::<String>().map(String::as_str),
            Some(format!("clock cap {}", HOLD_STEP_CAP + 1).as_str())
        );
    }

    /// `record_step` passes `HOLD_STEP_CAP` steps and panics on the next.
    #[test]
    fn the_step_cap_passes_hold_step_cap_steps_and_stops_the_next() {
        let _env_read = crate::test_env_read_lock();
        let mut steps = Vec::new();
        for _ in 0..HOLD_STEP_CAP {
            record_step(&mut steps, Duration::from_millis(1));
        }
        assert_eq!(steps.len(), HOLD_STEP_CAP);
        let over = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            record_step(&mut steps, Duration::from_millis(1));
        }));
        let payload = over.expect_err("a step past the cap");
        assert_eq!(
            payload.downcast_ref::<String>().map(String::as_str),
            Some(format!("step cap {}", HOLD_STEP_CAP + 1).as_str())
        );
    }
}
