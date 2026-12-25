//! One JSON request to a judge's endpoint, inside a deadline.
//!
//! The deadline holds for everything: the connect, each try, and the
//! waits between tries. A failure says what happened, so the log and the
//! doctor can.

use std::collections::BTreeMap;
use std::io::Read as _;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::Value;

/// Tries of one request, the first included.
const TRIES: u32 = 3;
/// The wait before the second try, doubled for the third.
const FIRST_WAIT: Duration = Duration::from_millis(200);
/// With less than this left there is no point in another try.
const SHORTEST_TRY: Duration = Duration::from_millis(100);
/// Budgets a process keeps connections for.
const KEPT_AGENTS: usize = 8;
/// The most of a reply that is read.
const REPLY_BYTES: u64 = 4 * 1024 * 1024;
/// The most of an error's own words that is kept.
const SAID_CHARS: usize = 160;
/// A run of this many words shared with the request is a quotation of it.
const QUOTED_WORDS: usize = 5;

/// Why a judge gave no usable answer.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Failure {
    /// Its settings rule the call out, and nothing was sent.
    Settings(String),
    /// It failed often enough to be left alone until a time.
    Resting(String),
    /// No answer inside the budget.
    Timeout,
    /// No connection, or one that broke.
    Unreachable(String),
    /// An HTTP status other than success, with the server's own words.
    Status {
        code: u16,
        said: String,
        retry_after: Option<Duration>,
    },
    /// The endpoint does not give what this request shape needs.
    Unsupported(String),
    /// A reply that cannot be used: cut off, withheld or not JSON.
    Unusable(String),
    /// Some of the questions stayed open.
    Partial(Vec<String>),
}

impl Failure {
    /// The word the log row carries.
    pub(super) fn status(&self) -> &'static str {
        match self {
            Self::Timeout => "timeout",
            Self::Resting(_) => "resting",
            Self::Partial(_) => "partial",
            _ => "error",
        }
    }

    /// Whether the same request can succeed a little later.
    pub(super) fn passes(&self) -> bool {
        match self {
            Self::Unreachable(_) => true,
            Self::Status { code, .. } => matches!(code, 408 | 425 | 429 | 500 | 502..=504 | 529),
            _ => false,
        }
    }

    /// Whether the endpoint turned the key down.
    pub(super) fn refuses_key(&self) -> bool {
        matches!(
            self,
            Self::Status {
                code: 401 | 403,
                ..
            }
        )
    }

    /// The same failure without a server's words when those repeat `text`,
    /// since the log keeps no prompt.
    pub(super) fn less(mut self, text: &str) -> Self {
        if let Self::Status { said, .. } = &mut self {
            let words: Vec<&str> = said.split_whitespace().collect();
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            let quotes = words
                .windows(QUOTED_WORDS)
                .any(|run| text.contains(&run.join(" ")));
            if quotes {
                said.clear();
            }
        }
        self
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Settings(why)
            | Self::Resting(why)
            | Self::Unsupported(why)
            | Self::Unusable(why) => f.write_str(why),
            Self::Timeout => f.write_str("no answer inside budget_ms"),
            Self::Unreachable(why) => write!(f, "not reached: {why}"),
            Self::Status { code, said, .. } if said.is_empty() => write!(f, "HTTP {code}"),
            Self::Status { code, said, .. } => write!(f, "HTTP {code}: {said}"),
            Self::Partial(open) => write!(f, "no answer for {}", open.join(", ")),
        }
    }
}

/// A reply and how many tries it took.
pub(super) struct Sent {
    pub result: Result<Value, Failure>,
    pub tries: u32,
}

/// Post `body` to `url`, trying again on a failure that can pass, until
/// `until`.
///
/// A server that names a wait longer than the time left is not asked
/// again: the answer would come too late for whoever waits on it.
pub(super) fn post(url: &str, key: &str, body: &Value, until: Instant) -> Sent {
    let mut tries = 0;
    loop {
        tries += 1;
        let failure = match post_once(url, key, body, until) {
            Ok(reply) => {
                return Sent {
                    result: Ok(reply),
                    tries,
                }
            }
            Err(failure) => failure,
        };
        let wait = wait_before(tries, &failure);
        let left = until.saturating_duration_since(Instant::now());
        if tries == TRIES || !failure.passes() || wait + SHORTEST_TRY > left {
            return Sent {
                result: Err(failure),
                tries,
            };
        }
        std::thread::sleep(wait);
    }
}

/// The wait after try number `tried`: what the server asked for, else a
/// doubling step of which a random half is taken off, so seats that failed
/// together do not come back together.
fn wait_before(tried: u32, failure: &Failure) -> Duration {
    if let Failure::Status {
        retry_after: Some(wait),
        ..
    } = failure
    {
        return *wait;
    }
    let step = FIRST_WAIT * 2_u32.pow(tried.saturating_sub(1));
    let mut byte = [0_u8; 1];
    let share = match getrandom::fill(&mut byte) {
        Ok(()) => f64::from(byte[0]) / 255.0,
        Err(_) => 1.0,
    };
    step.mul_f64(0.5 + share / 2.0)
}

fn post_once(url: &str, key: &str, body: &Value, until: Instant) -> Result<Value, Failure> {
    let left = until.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err(Failure::Timeout);
    }
    let mut request = agent(left).post(url).timeout(left);
    if !key.is_empty() {
        request = request.set("Authorization", &format!("Bearer {key}"));
    }
    match request.send_json(body) {
        Ok(reply) if reply.status() < 300 => read(reply),
        // No redirect is followed: the request holds the person's text, and
        // it goes to the host they named.
        Ok(reply) | Err(ureq::Error::Status(_, reply)) => Err(refusal(reply, key)),
        Err(ureq::Error::Transport(broken)) => Err(unreached(&broken)),
    }
}

/// An agent that gives up on a connect after `left`.
///
/// The client's own connect timeout is 30 seconds and holds against the
/// request's: a host that drops packets would keep a stop waiting for that
/// long. An agent keeps its connections, so a process that makes several
/// calls uses the same one for each call with the same budget.
fn agent(left: Duration) -> ureq::Agent {
    static AGENTS: Mutex<BTreeMap<u128, ureq::Agent>> = Mutex::new(BTreeMap::new());

    // Two calls with one budget differ by the microseconds spent on the way
    // here, so the key is the time left in tenths of a second, rounded up.
    let tenths = left.as_millis().div_ceil(100);
    let mut agents = AGENTS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(agent) = agents.get(&tenths) {
        return agent.clone();
    }
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(left)
        .redirects(0)
        .build();
    if agents.len() < KEPT_AGENTS {
        agents.insert(tenths, agent.clone());
    }
    agent
}

fn read(reply: ureq::Response) -> Result<Value, Failure> {
    serde_json::from_reader(reply.into_reader().take(REPLY_BYTES)).map_err(|err| {
        match err.io_error_kind() {
            Some(std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock) => Failure::Timeout,
            Some(_) => Failure::Unreachable("the connection broke in the reply".into()),
            None => Failure::Unusable("the reply is not JSON".into()),
        }
    })
}

/// What a status other than success says.
fn refusal(reply: ureq::Response, key: &str) -> Failure {
    let code = reply.status();
    let retry_after = reply
        .header("retry-after")
        .and_then(|wait| retry_after(wait, crate::epoch_s()));
    let elsewhere = reply
        .header("location")
        .filter(|_| (300..400).contains(&code))
        .map(|to| format!("it redirects to {to}; name that endpoint"));
    let mut text = Vec::new();
    let _ = reply.into_reader().take(64 * 1024).read_to_end(&mut text);
    let said = elsewhere.unwrap_or_else(|| error_text(&String::from_utf8_lossy(&text)));
    let said = if key.is_empty() {
        said
    } else {
        said.replace(key, "[key]")
    };
    let said = super::secrets::withheld(&said)
        .chars()
        .take(SAID_CHARS)
        .collect();
    Failure::Status {
        code,
        said,
        retry_after,
    }
}

/// The words of an error body on one line: the message of the usual JSON
/// envelopes, else nothing. A page of HTML says less than the status does.
fn error_text(body: &str) -> String {
    let Ok(parsed) = serde_json::from_str::<Value>(body) else {
        return String::new();
    };
    let said = [
        &parsed["error"]["message"],
        &parsed["error"],
        &parsed["message"],
        &parsed["detail"],
    ]
    .into_iter()
    .find_map(Value::as_str)
    .unwrap_or("");
    said.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A `Retry-After` header as a wait from `now`: seconds, or an HTTP date.
fn retry_after(value: &str, now: u64) -> Option<Duration> {
    let value = value.trim();
    if let Ok(seconds) = value.parse::<f64>() {
        return Duration::try_from_secs_f64(seconds).ok();
    }
    let at = chrono::DateTime::parse_from_rfc2822(value).ok()?;
    let at = u64::try_from(at.timestamp()).ok()?;
    Some(Duration::from_secs(at.saturating_sub(now)))
}

/// What kept a request from an answer, without the endpoint, which the
/// settings hold.
fn unreached(broken: &ureq::Transport) -> Failure {
    use std::error::Error as _;
    let mut source = broken.source();
    while let Some(cause) = source {
        if let Some(io) = cause.downcast_ref::<std::io::Error>() {
            return match io.kind() {
                std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => Failure::Timeout,
                _ => Failure::Unreachable(io.to_string()),
            };
        }
        source = cause.source();
    }
    match broken.kind() {
        ureq::ErrorKind::InvalidUrl | ureq::ErrorKind::UnknownScheme => {
            Failure::Settings("endpoint is not an http or https URL".into())
        }
        kind => Failure::Unreachable(kind.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::super::stub::{Reply, Stub};
    use super::*;
    use serde_json::json;

    fn within(budget: Duration, stub: &Stub) -> (Sent, Duration) {
        let started = Instant::now();
        let sent = post(
            &stub.url,
            "the-key",
            &json!({"state": "s"}),
            started + budget,
        );
        (sent, started.elapsed())
    }

    #[test]
    fn a_busy_server_is_asked_again() {
        let _env_read = crate::test_env_read_lock();
        let stub = Stub::serve([Reply::status(503, ""), Reply::json(json!({"ok": 1}))]);
        let (sent, _) = within(Duration::from_secs(20), &stub);
        assert_eq!(sent.result, Ok(json!({"ok": 1})));
        assert_eq!(sent.tries, 2);
        let seen = stub.seen();
        assert_eq!(seen.len(), 2);
        assert!(seen[0].head.contains("Bearer the-key"), "{}", seen[0].head);
        assert_eq!(seen[1].body, json!({"state": "s"}));
    }

    #[test]
    fn a_wait_past_the_budget_ends_the_call_with_the_servers_words() {
        let _env_read = crate::test_env_read_lock();
        let stub = Stub::serve([
            Reply::status(503, r#"{"error":{"message":"paused\n for a job"}}"#)
                .header("Retry-After", "120"),
            Reply::json(json!({})),
        ]);
        let (sent, took) = within(Duration::from_secs(20), &stub);
        let failure = sent.result.unwrap_err();
        assert_eq!(failure.to_string(), "HTTP 503: paused for a job");
        assert_eq!(sent.tries, 1);
        assert!(took < Duration::from_secs(10), "waited {took:?}");
    }

    #[test]
    fn a_refused_request_is_not_repeated() {
        let _env_read = crate::test_env_read_lock();
        let stub = Stub::serve([
            Reply::status(400, r#"{"error":"the-key is not known, token=abcdefgh"}"#),
            Reply::json(json!({})),
        ]);
        let (sent, _) = within(Duration::from_secs(20), &stub);
        let said = sent.result.unwrap_err().to_string();
        assert_eq!(said, "HTTP 400: [key] is not known, token=[redacted]");
        assert_eq!(stub.seen().len(), 1);
    }

    #[test]
    fn a_silent_server_costs_no_more_than_the_budget() {
        let _env_read = crate::test_env_read_lock();
        let stub = Stub::serve([Reply::json(json!({})).after(Duration::from_secs(30))]);
        let (sent, took) = within(Duration::from_millis(300), &stub);
        assert_eq!(sent.result, Err(Failure::Timeout));
        assert!(took < Duration::from_secs(5), "waited {took:?}");
    }

    /// The listener's queue is full, so the kernel drops the connect as a
    /// host behind a firewall does. The client's own bound is 30 seconds.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_connect_that_never_completes_costs_no_more_than_the_budget() {
        use std::os::fd::AsRawFd as _;
        let _env_read = crate::test_env_read_lock();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        // SAFETY: `listener` owns the descriptor; `listen` only shortens
        // the queue of a socket that already listens.
        assert_eq!(unsafe { libc::listen(listener.as_raw_fd(), 0) }, 0);
        let addr = listener.local_addr().unwrap();
        let _queued: Vec<_> = (0..4)
            .map_while(|_| {
                std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(100)).ok()
            })
            .collect();
        let started = Instant::now();
        let sent = post(
            &format!("http://{addr}/"),
            "",
            &json!({}),
            started + Duration::from_millis(400),
        );
        assert_eq!(sent.result, Err(Failure::Timeout));
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "waited {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn a_redirect_does_not_take_the_text_elsewhere() {
        let _env_read = crate::test_env_read_lock();
        let other = Stub::serve([Reply::json(json!({}))]);
        let stub = Stub::serve([Reply::status(307, "").header("Location", &other.url)]);
        let (sent, _) = within(Duration::from_secs(20), &stub);
        let said = sent.result.unwrap_err().to_string();
        assert!(said.starts_with("HTTP 307: it redirects to "), "{said}");
        assert!(other.seen().is_empty());
    }

    #[test]
    fn a_closed_port_says_so() {
        let _env_read = crate::test_env_read_lock();
        let port = {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            listener.local_addr().unwrap().port()
        };
        let until = Instant::now() + Duration::from_secs(20);
        let sent = post(&format!("http://127.0.0.1:{port}/"), "", &json!({}), until);
        let failure = sent.result.unwrap_err();
        assert!(matches!(failure, Failure::Unreachable(_)), "{failure:?}");
        assert_eq!(sent.tries, TRIES);
        let bad = post("ftp://x/", "", &json!({}), until).result.unwrap_err();
        assert!(matches!(bad, Failure::Settings(_)), "{bad:?}");
    }

    #[test]
    fn a_retry_after_is_seconds_or_a_date() {
        let _env_read = crate::test_env_read_lock();
        assert_eq!(retry_after("2", 0), Some(Duration::from_secs(2)));
        assert_eq!(retry_after("0.5", 0), Some(Duration::from_millis(500)));
        let date = "Wed, 21 Oct 2015 07:28:00 GMT";
        assert_eq!(
            retry_after(date, 1_445_412_470),
            Some(Duration::from_secs(10))
        );
        assert_eq!(retry_after(date, 1_445_412_490), Some(Duration::ZERO));
        assert_eq!(retry_after("soon", 0), None);
        assert_eq!(retry_after("-1", 0), None);
    }

    #[test]
    fn an_error_that_quotes_the_request_is_kept_without_its_words() {
        let _env_read = crate::test_env_read_lock();
        let failure = |said: &str| Failure::Status {
            code: 400,
            said: said.into(),
            retry_after: None,
        };
        let state = "Prompt: please move the old backups to the new disk";
        assert_eq!(
            failure("bad input: please move the old backups to")
                .less(state)
                .to_string(),
            "HTTP 400"
        );
        assert_eq!(
            failure("the model is not known here at all")
                .less(state)
                .to_string(),
            "HTTP 400: the model is not known here at all"
        );
    }
}
