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
    if let Some(ms) = positive("LJOS_MCP_TIMEOUT_MS") {
        return Duration::from_millis(ms);
    }
    if let Some(secs) = positive("LJOS_MCP_TIMEOUT") {
        return Duration::from_secs(secs);
    }
    DEFAULT
}

fn positive(key: &str) -> Option<u64> {
    std::env::var(key)
        .ok()
        .and_then(|value| value.trim().parse().ok())
        .filter(|n| *n > 0)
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

/// `hold_poll` sleeps until `expired` returns true or `now` reaches `until`.
/// Each step is the smaller of 1 ms and the time left before `until`.
#[cfg(test)]
fn hold_poll(
    until: Instant,
    expired: impl Fn() -> bool,
    now: impl Fn() -> Instant,
    mut sleep: impl FnMut(Duration),
) {
    while !expired() && now() < until {
        sleep(Duration::from_millis(1).min(until.saturating_duration_since(now())));
    }
}

/// `Some` when a test has expired this bound.
/// `None` keeps the clock.
#[cfg(test)]
fn forced_remaining() -> Option<Duration> {
    let state = current()?;
    if state.expired.load(Ordering::Acquire) {
        return Some(Duration::ZERO);
    }
    let read = state.reads.fetch_add(1, Ordering::Relaxed) + 1;
    let hold_after = state.hold_after.load(Ordering::Acquire);
    if hold_after > 0 && read >= hold_after {
        let until = Instant::now() + HOLD_LIMIT;
        hold_poll(
            until,
            || state.expired.load(Ordering::Acquire),
            Instant::now,
            std::thread::sleep,
        );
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
    let ticket = ticket();
    let seat = crate::call_seat_now();
    tokio::task::spawn_blocking(move || {
        let _guard = ticket.map(Ticket::bind);
        let _seat = seat.map(crate::BoundCallSeat::enter);
        f()
    })
    .await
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
    /// When `expired` returns true the same helper returns with the offset still before `until`.
    #[test]
    fn the_hold_poll_steps_a_fake_clock_to_the_deadline() {
        let _env_read = crate::test_env_read_lock();
        let start = Instant::now();
        let until = start + Duration::from_micros(2500);
        let offset = std::cell::Cell::new(Duration::ZERO);
        let recorded = std::cell::RefCell::new(Vec::new());
        let mut sleep = |step: Duration| {
            recorded.borrow_mut().push(step);
            offset.set(offset.get() + step);
        };

        hold_poll(until, || false, || start + offset.get(), &mut sleep);
        let steps = recorded.borrow().clone();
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
        let expire_after = 2;
        hold_poll(
            until,
            || recorded.borrow().len() >= expire_after,
            || start + offset.get(),
            &mut sleep,
        );
        let left = start + offset.get();
        assert!(left < until, "offset {left:?}");
        assert_eq!(
            recorded.borrow().as_slice(),
            &[Duration::from_millis(1), Duration::from_millis(1)]
        );
    }
}
