//! What this machine has learned about each judge: whether it is failing,
//! and which request shape its endpoint takes.
//!
//! A hook is a process of its own, so this is kept in the state directory.
//! Without it every prompt and every stop would wait on an endpoint that is
//! down, and every call would first try a shape the endpoint turns down.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use super::chat::Shape;
use super::ledger;
use super::transport::Failure;

const FILE: &str = "jev-judges.json";
const LOCK: &str = ".jev-judges.lock";

/// Failures in a row after which a judge is left alone.
const PATIENCE: u32 = 3;
/// How long it is left alone the first time, doubled for each failure after.
const FIRST_REST: Duration = Duration::from_secs(60);
/// The longest it is left alone, whatever a server asks for.
const LONGEST_REST: Duration = Duration::from_secs(600);
/// How long a simpler request shape is kept before the best one is tried
/// again, since an endpoint gets upgraded.
const SHAPE_KEPT: Duration = Duration::from_secs(7 * 86_400);

/// One judge's record.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub(super) struct Health {
    /// Failures in a row that a later try could have survived.
    failures: u32,
    /// Epoch seconds until which the judge is not asked.
    rest_until: u64,
    /// The last of those failures.
    why: String,
    shape: Shape,
    /// Epoch seconds until which `shape` is used without another look.
    shape_until: u64,
}

impl Health {
    /// Why the judge is not asked at `now`, when it is resting.
    pub(super) fn resting(&self, now: u64) -> Option<String> {
        (self.rest_until > now).then(|| {
            let clock = crate::utc_at(self.rest_until);
            format!(
                "left alone until {clock} after {} failures in a row; the last: {}",
                self.failures, self.why
            )
        })
    }

    /// The request shape to start with at `now`.
    pub(super) fn shape(&self, now: u64) -> Shape {
        if self.shape_until > now {
            self.shape
        } else {
            Shape::default()
        }
    }

    /// The record after a call that ended in `failure`, or in an answer.
    fn after(mut self, failure: Option<&Failure>, shape: Shape, now: u64) -> Self {
        match failure {
            None => {
                self.failures = 0;
                self.rest_until = 0;
                self.why.clear();
                if shape == Shape::default() {
                    self.shape_until = 0;
                } else if self.shape(now) != shape {
                    self.shape_until = now + SHAPE_KEPT.as_secs();
                }
                self.shape = shape;
            }
            Some(failure) if *failure == Failure::Timeout || failure.passes() => {
                self.failures = self.failures.saturating_add(1);
                self.why = failure.to_string();
                let asked = match failure {
                    Failure::Status { retry_after, .. } => retry_after.unwrap_or_default(),
                    _ => Duration::ZERO,
                };
                let ours = match self.failures.checked_sub(PATIENCE) {
                    None => Duration::ZERO,
                    Some(more) => FIRST_REST.saturating_mul(2_u32.saturating_pow(more)),
                };
                self.rest_until = now + asked.max(ours).min(LONGEST_REST).as_secs();
            }
            // A refused key or a reply that is not usable is not mended by
            // waiting, and saying so again costs little.
            Some(_) => {}
        }
        self
    }
}

/// The records by judge. A judge is named by a hash: a command's arguments
/// can hold what a state file should not.
fn read(dir: &Path) -> BTreeMap<String, Health> {
    crate::read_state_file(&dir.join(FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn key(judge: &str) -> String {
    ledger::sha256_hex(judge.as_bytes())[..16].to_string()
}

/// What is known about `judge`.
pub(super) fn of(state: Option<&Path>, judge: &str) -> Health {
    state
        .and_then(|dir| read(dir).remove(&key(judge)))
        .unwrap_or_default()
}

/// Keep how a call to `judge` ended. Nothing is written for one that ended
/// as the last did.
pub(super) fn record(state: Option<&Path>, judge: &str, failure: Option<&Failure>, shape: Shape) {
    let Some(dir) = state else { return };
    let now = crate::epoch_s();
    let before = of(state, judge);
    if before.clone().after(failure, shape, now) == before {
        return;
    }
    ledger::locked(dir, LOCK, || {
        let mut judges = read(dir);
        let entry = judges.entry(key(judge)).or_default();
        *entry = std::mem::take(entry).after(failure, shape, now);
        if let Ok(text) = serde_json::to_vec_pretty(&judges) {
            let _ = crate::rewrite_state_file(&dir.join(FILE), &text);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn busy(retry_after: Option<Duration>) -> Failure {
        Failure::Status {
            code: 503,
            said: "busy".into(),
            retry_after,
        }
    }

    #[test]
    fn three_failures_in_a_row_rest_a_judge_and_an_answer_ends_it() {
        let _env_read = crate::test_env_read_lock();
        let state = tempfile::tempdir().unwrap();
        let dir = Some(state.path());
        let now = crate::epoch_s();
        for _ in 0..2 {
            record(dir, "a", Some(&Failure::Timeout), Shape::Tokens);
        }
        assert_eq!(of(dir, "a").resting(now), None, "two can be chance");
        record(dir, "a", Some(&busy(None)), Shape::Tokens);
        let why = of(dir, "a").resting(now).unwrap();
        assert!(
            why.contains("after 3 failures in a row; the last: HTTP 503: busy"),
            "{why}"
        );
        assert_eq!(of(dir, "a").resting(now + 90), None, "the rest ends");
        assert_eq!(of(dir, "b").resting(now), None, "another judge is asked");
        record(dir, "a", None, Shape::Tokens);
        assert_eq!(of(dir, "a"), Health::default());
    }

    #[test]
    fn a_rest_doubles_and_has_a_longest() {
        let _env_read = crate::test_env_read_lock();
        let rest = |failures: u32, asked: Option<Duration>| {
            let mut health = Health::default();
            for _ in 0..failures {
                health = health.after(Some(&busy(asked)), Shape::Tokens, 1_000);
            }
            health.rest_until - 1_000
        };
        assert_eq!(rest(3, None), 60);
        assert_eq!(rest(4, None), 120);
        assert_eq!(rest(60, None), 600);
        let asked = Some(Duration::from_secs(30));
        assert_eq!(rest(1, asked), 30, "a server that names a wait gets it");
        assert_eq!(rest(1, Some(Duration::from_secs(86_400))), 600);
    }

    #[test]
    fn a_failure_that_waiting_does_not_mend_rests_nothing() {
        let _env_read = crate::test_env_read_lock();
        let refused = Failure::Status {
            code: 401,
            said: String::new(),
            retry_after: None,
        };
        let mut health = Health::default();
        for _ in 0..9 {
            health = health.after(Some(&refused), Shape::Tokens, 1_000);
        }
        assert_eq!(health, Health::default());
    }

    #[test]
    fn a_simpler_shape_is_kept_for_a_week_from_when_it_was_found() {
        let _env_read = crate::test_env_read_lock();
        let week = SHAPE_KEPT.as_secs();
        let found = Health::default().after(None, Shape::Words, 1_000);
        assert_eq!(found.shape(1_000 + week - 1), Shape::Words);
        let used = found.clone().after(None, Shape::Words, 2_000);
        assert_eq!(used, found, "a later answer does not put the look off");
        assert_eq!(found.shape(1_000 + week), Shape::Tokens);
    }

    #[test]
    fn the_file_does_not_name_a_judge() {
        let _env_read = crate::test_env_read_lock();
        let state = tempfile::tempdir().unwrap();
        record(
            Some(state.path()),
            "judge --token abc",
            Some(&Failure::Timeout),
            Shape::Tokens,
        );
        let text = std::fs::read_to_string(state.path().join(FILE)).unwrap();
        assert!(!text.contains("abc"), "{text}");
        assert!(text.contains("no answer inside budget_ms"), "{text}");
    }
}
