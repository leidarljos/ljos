//! One call's own deadline for the start wait and the reads after it.
//!
//! A command is one process, but an MCP server serves many calls from the
//! same threads. A deadline left by an earlier call would give a later one
//! no start room once the server had been up that long. The outermost
//! [`SearchCall`] on a thread starts a fresh deadline when it begins and
//! clears it on drop.
//! A guard inside it shares the outer deadline. A read outside any guard
//! gets a whole [`call_deadline::timeout`] and keeps none of it, unless a
//! tool call's bound is already armed. That bound is shorter, and the
//! search waits have to share it. A blocking worker that only watched
//! [`call_deadline::timeout`] would stay busy after the tool had timed out.

use std::cell::{Cell, RefCell};
use std::marker::PhantomData;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::call_deadline;

type ObservedStamp = Option<(String, String)>;

thread_local! {
    static DEADLINE: Cell<Option<Instant>> = const { Cell::new(None) };
    static DEPTH: Cell<u32> = const { Cell::new(0) };
    /// Status cache stamp observed during the outermost [`SearchCall`] for
    /// one normalized listener base URL: `Some((base, Some((raw, stamp))))`
    /// when `/v1/status` carried `last_write_ts`, or `Some((base, None))`
    /// when a 200 `/v1/status` body omitted `last_write_ts`.
    static STATUS_STAMP: RefCell<Option<(String, ObservedStamp)>> = const { RefCell::new(None) };
    /// The deepest nesting this thread reached since [`forget_deepest`].
    #[cfg(test)]
    static DEEPEST: Cell<u32> = const { Cell::new(0) };
}

/// A call's deadline, held for as long as the guard lives.
///
/// The guard counts on the thread that made it, so it stays on that thread:
/// a guard dropped on another thread would lower that thread's count and
/// leave this one's deadline in place for every later call.
///
/// ```compile_fail,E0277
/// fn needs_send<T: Send>() {}
/// needs_send::<ljos_cli::SearchCall>();
/// ```
///
/// ```compile_fail,E0277
/// fn needs_sync<T: Sync>() {}
/// needs_sync::<ljos_cli::SearchCall>();
/// ```
pub struct SearchCall(PhantomData<Rc<()>>);

impl SearchCall {
    #[must_use]
    pub fn enter() -> Self {
        DEPTH.with(|depth| {
            if depth.get() == 0 {
                DEADLINE.with(|cell| cell.set(Some(Instant::now() + call_deadline::timeout())));
                STATUS_STAMP.with(|cell| *cell.borrow_mut() = None);
            }
            depth.set(depth.get() + 1);
            #[cfg(test)]
            DEEPEST.with(|deepest| deepest.set(deepest.get().max(depth.get())));
        });
        Self(PhantomData)
    }
}

impl Drop for SearchCall {
    fn drop(&mut self) {
        DEPTH.with(|depth| {
            let left = depth.get().saturating_sub(1);
            depth.set(left);
            if left == 0 {
                DEADLINE.with(|cell| cell.set(None));
                STATUS_STAMP.with(|cell| *cell.borrow_mut() = None);
            }
        });
    }
}

/// Record a `/v1/status` cache stamp observed for `base` during an active
/// [`SearchCall`]. Calls outside a [`SearchCall`] store nothing so later
/// calls cannot read a stale stamp.
pub(crate) fn record_status_stamp(base: &str, stamp: ObservedStamp) {
    if DEPTH.with(|depth| depth.get() == 0) {
        return;
    }
    let key = base.trim_end_matches('/').to_string();
    STATUS_STAMP.with(|cell| *cell.borrow_mut() = Some((key, stamp)));
}

/// Return a `/v1/status` cache stamp already observed for `base` in the
/// active [`SearchCall`], or `None` when this call has not read status for
/// `base` yet (or no [`SearchCall`] is active).
pub(crate) fn status_stamp(base: &str) -> Option<ObservedStamp> {
    if DEPTH.with(|depth| depth.get() == 0) {
        return None;
    }
    let key = base.trim_end_matches('/');
    STATUS_STAMP.with(|cell| {
        cell.borrow()
            .as_ref()
            .filter(|(saved, _)| saved == key)
            .map(|(_, stamp)| stamp.clone())
    })
}

/// Time left on this call's deadline, counted from where the outermost
/// [`SearchCall`] began, so the reads before a search spend it too.
///
/// An armed [`crate::tool_bound`] caps the result. The search sleeps and
/// the busy retries read this, so a tool call that has already spent its
/// budget does not keep a blocking worker for the whole call timeout.
pub(crate) fn left() -> Duration {
    let own = match DEADLINE.with(Cell::get) {
        Some(deadline) => deadline.saturating_duration_since(Instant::now()),
        None => call_deadline::timeout(),
    };
    match crate::tool_bound::remaining() {
        Some(bound) => own.min(bound),
        None => own,
    }
}

/// The next busy-retry pause: what [`wait_budget`] still has, and no more
/// than [`left`].
pub(crate) fn retry_slice(wait_budget: Duration, elapsed: Duration) -> Duration {
    wait_budget.saturating_sub(elapsed).min(left())
}

/// How deep the guards nested on this thread since [`forget_deepest`].
#[cfg(test)]
pub(crate) fn deepest() -> u32 {
    DEEPEST.with(Cell::get)
}

#[cfg(test)]
pub(crate) fn forget_deepest() {
    DEEPEST.with(|deepest| deepest.set(0));
}

#[cfg(test)]
fn armed() -> bool {
    DEADLINE.with(|cell| cell.get().is_some())
}

#[cfg(test)]
fn depth() -> u32 {
    DEPTH.with(Cell::get)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arm() {
        let _ = left();
    }

    #[test]
    fn a_nested_guard_shares_the_deadline_and_the_outer_one_clears_it() {
        let _env_read = crate::test_env_read_lock();
        let outer = SearchCall::enter();
        arm();
        assert!(armed());
        {
            let _inner = SearchCall::enter();
            assert_eq!(depth(), 2);
            assert!(armed(), "an inner guard keeps the outer deadline");
        }
        assert_eq!(depth(), 1);
        assert!(armed(), "an inner guard's end keeps the outer deadline");
        drop(outer);
        assert_eq!(depth(), 0);
        assert!(!armed(), "the outermost guard's end clears the deadline");
    }

    #[test]
    fn a_new_call_gets_a_fresh_deadline() {
        let _env_read = crate::test_env_read_lock();
        let first = SearchCall::enter();
        let at = DEADLINE.with(Cell::get).unwrap();
        drop(first);
        assert!(!armed(), "the ended call left no deadline");
        std::thread::sleep(Duration::from_millis(5));
        let _second = SearchCall::enter();
        assert!(
            DEADLINE.with(Cell::get).unwrap() > at,
            "the next call starts its own deadline"
        );
    }

    #[test]
    fn the_time_before_a_read_is_spent_from_the_deadline() {
        let _env_read = crate::test_env_read_lock();
        let _call = SearchCall::enter();
        std::thread::sleep(Duration::from_millis(60));
        assert!(
            left() + Duration::from_millis(50) <= call_deadline::timeout(),
            "{:?} left of {:?}",
            left(),
            call_deadline::timeout()
        );
    }

    #[test]
    fn a_panic_unwinds_the_guard() {
        let _env_read = crate::test_env_read_lock();
        let caught = std::panic::catch_unwind(|| {
            let _call = SearchCall::enter();
            arm();
            panic!("a call that panics");
        });
        assert!(caught.is_err());
        assert_eq!(depth(), 0, "the unwind lowered the count");
        assert!(!armed(), "the unwind cleared the deadline");
    }

    #[test]
    fn an_early_return_ends_the_call() {
        let _env_read = crate::test_env_read_lock();
        fn call(early: bool) -> Option<u32> {
            let _call = SearchCall::enter();
            arm();
            if early {
                return None;
            }
            Some(depth())
        }
        assert_eq!(call(true), None);
        assert_eq!(depth(), 0);
        assert!(!armed());
        assert_eq!(call(false), Some(1));
        assert_eq!(depth(), 0);
    }

    #[test]
    fn a_read_outside_a_call_keeps_no_deadline() {
        let _env_read = crate::test_env_read_lock();
        assert_eq!(depth(), 0);
        let whole = left();
        assert!(!armed(), "a read outside a guard arms nothing");
        assert!(whole >= Duration::from_secs(1));
    }

    #[test]
    fn a_tool_bound_caps_the_search_deadline() {
        let _env_read = crate::test_env_read_lock();
        crate::tool_bound::disarm();
        let _bound = crate::tool_bound::arm(Duration::from_millis(40));
        let _call = SearchCall::enter();
        let left = left();
        assert!(
            left <= Duration::from_millis(40),
            "search deadline {left:?} outlives the tool bound"
        );
        assert!(left < call_deadline::timeout());
        let slice = retry_slice(Duration::from_secs(30), Duration::ZERO);
        assert!(
            slice <= Duration::from_millis(40),
            "busy retry {slice:?} outlives the tool bound"
        );
    }

    #[test]
    fn a_tool_bound_caps_a_read_that_stores_no_search_deadline() {
        let _env_read = crate::test_env_read_lock();
        crate::tool_bound::disarm();
        let _bound = crate::tool_bound::arm(Duration::from_millis(40));
        assert!(!armed(), "the read stores no search deadline");
        let capped = left();
        assert!(
            capped <= Duration::from_millis(40),
            "unscoped read {capped:?} ignored the tool bound"
        );
        drop(_bound);
        assert!(!armed());
        assert!(left() >= Duration::from_secs(1));
    }

    #[test]
    fn a_busy_retry_without_a_tool_bound_keeps_its_budget() {
        let _env_read = crate::test_env_read_lock();
        crate::tool_bound::disarm();
        let budget = Duration::from_millis(250);
        assert_eq!(
            retry_slice(budget, Duration::from_millis(100)),
            Duration::from_millis(150)
        );
        assert_eq!(retry_slice(budget, budget), Duration::ZERO);
    }

    #[test]
    fn a_guard_on_one_thread_leaves_another_thread_alone() {
        let _env_read = crate::test_env_read_lock();
        let _call = SearchCall::enter();
        arm();
        let other = std::thread::spawn(|| {
            let _call = SearchCall::enter();
            arm();
            (depth(), armed())
        })
        .join()
        .unwrap();
        assert_eq!(other, (1, true));
        assert_eq!(depth(), 1);
        assert!(armed());
    }

    #[test]
    fn a_search_call_keeps_observed_status_stamp_for_its_base_and_clears_on_drop() {
        let _env_read = crate::test_env_read_lock();
        let stamp = (
            "2026-12-30T00:00:00Z".to_string(),
            "2026-12-30T00:00:00Z:3:1".to_string(),
        );
        // Outside a SearchCall, stamps are neither stored nor returned.
        record_status_stamp("http://127.0.0.1:8761", Some(stamp.clone()));
        assert_eq!(status_stamp("http://127.0.0.1:8761"), None);

        let outer = SearchCall::enter();
        record_status_stamp("http://127.0.0.1:8761/", Some(stamp.clone()));
        assert_eq!(
            status_stamp("http://127.0.0.1:8761"),
            Some(Some(stamp.clone()))
        );
        assert_eq!(status_stamp("http://127.0.0.1:9999"), None);

        {
            let _inner = SearchCall::enter();
            // A 200 status without last_write_ts still records Some(None) so
            // pack_cache_stamp does not re-poll the listener.
            record_status_stamp("http://127.0.0.1:8761", None);
            assert_eq!(status_stamp("http://127.0.0.1:8761"), Some(None));
        }
        assert_eq!(status_stamp("http://127.0.0.1:8761"), Some(None));

        drop(outer);
        assert_eq!(status_stamp("http://127.0.0.1:8761"), None);

        let _next = SearchCall::enter();
        assert_eq!(status_stamp("http://127.0.0.1:8761"), None);
    }
}
