//! The only speaker that may carry this seat's packsetd token.
//!
//! The token stays in this module. Each request is one byte stream to the
//! socket address resolved for the writer's URL, with no proxy and no
//! redirect. The proof runs before the token is written on that stream. A
//! stream that closes is not remembered: the next call proves again before
//! the token goes out. packsetd answers one request and closes, so the two
//! refusals and the call that carries the token are three sockets in a row;
//! the proof is not kept for a later call.

use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use packset_client::{Error, Hit};
use serde::de::DeserializeOwned;
use serde_json::Value;
use url::Url;

/// The seat's pack writer. The token field is private to this module.
pub struct PacksetClient {
    base: String,
    origin: Url,
    addr: Option<SocketAddr>,
    workspace: Option<String>,
    token: Mutex<Option<String>>,
}

impl Clone for PacksetClient {
    fn clone(&self) -> Self {
        Self {
            base: self.base.clone(),
            origin: self.origin.clone(),
            addr: self.addr,
            workspace: self.workspace.clone(),
            token: Mutex::new(self.token.lock().unwrap_or_else(|p| p.into_inner()).clone()),
        }
    }
}

/// One answer. `trusted` means the token was on this answer, after the
/// proof held.
#[derive(Debug, Clone)]
pub(crate) struct Answer {
    pub status: u16,
    pub body: String,
    pub trusted: bool,
    /// `Retry-After` when the writer sent one, in whole seconds.
    pub retry_after: Option<Duration>,
}

/// Answers a hook process already has for a search or a status read, by
/// request, for [`ANSWER_MEMO`]. A prompt hook asks the same search
/// twice and the status twice; the second asks are answered here. Only a
/// hook keeps one, and any write through the client drops it.
type KeptAnswer = (String, Instant, Answer);
static KEPT_ANSWERS: Mutex<Vec<KeptAnswer>> = Mutex::new(Vec::new());
const ANSWER_MEMO: Duration = Duration::from_secs(2);

fn answer_memo_key(
    method: &str,
    path: &str,
    query: &[(&str, &str)],
    bearer: bool,
) -> Option<String> {
    if method != "GET" || !matches!(path, "/v1/search" | "/v1/status") {
        return None;
    }
    std::env::var_os("LJOS_IN_HOOK")?;
    let mut key = format!("{path}|{bearer}");
    for (k, v) in query {
        key.push('|');
        key.push_str(k);
        key.push('=');
        key.push_str(v);
    }
    Some(key)
}

fn kept_answer(key: &str) -> Option<Answer> {
    let kept = KEPT_ANSWERS.lock().unwrap_or_else(|p| p.into_inner());
    kept.iter()
        .find(|(k, at, _)| k == key && at.elapsed() < ANSWER_MEMO)
        .map(|(_, _, answer)| answer.clone())
}

fn keep_answer(key: String, answer: &Answer) {
    let mut kept = KEPT_ANSWERS.lock().unwrap_or_else(|p| p.into_inner());
    kept.retain(|(k, _, _)| k != &key);
    kept.push((key, Instant::now(), answer.clone()));
}

/// Drop every kept answer. Called on any write through the client.
pub(crate) fn forget_kept_answers() {
    KEPT_ANSWERS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clear();
}

struct Slot {
    stream: Option<TcpStream>,
    /// The proof held on `stream` and the stream is still the one it held on.
    proven: bool,
    token_tag: u64,
}

thread_local! {
    /// Whether the last answer this thread read from each address carried
    /// the token. The socket is shared by every thread of the process; who
    /// a thread's answer came from is not. Another thread's refused probe
    /// on the same writer, between this thread's search and its reading of
    /// the origins, would otherwise make that search read as unproven.
    static CARRIED: std::cell::RefCell<HashMap<SocketAddr, bool>> =
        std::cell::RefCell::new(HashMap::new());
}

fn note_carried(addr: SocketAddr, carried: bool) {
    CARRIED.with(|by_addr| {
        by_addr.borrow_mut().insert(addr, carried);
    });
}

const MAX_IDLE_SLOTS_PER_ADDR: usize = 8;
const PROOF_TTL: Duration = Duration::from_secs(60);
const CIRCUIT_THRESHOLD: u32 = 3;
const CIRCUIT_OPEN_FOR: Duration = Duration::from_secs(2);

fn slot_pool() -> &'static Mutex<HashMap<SocketAddr, VecDeque<Slot>>> {
    static SLOTS: OnceLock<Mutex<HashMap<SocketAddr, VecDeque<Slot>>>> = OnceLock::new();
    SLOTS.get_or_init(|| Mutex::new(HashMap::new()))
}

struct SlotLease {
    addr: SocketAddr,
    slot: Option<Slot>,
}

impl SlotLease {
    fn checkout(addr: SocketAddr) -> Self {
        let slot = slot_pool()
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get_mut(&addr)
            .and_then(VecDeque::pop_front)
            .unwrap_or(Slot {
                stream: None,
                proven: false,
                token_tag: 0,
            });
        Self {
            addr,
            slot: Some(slot),
        }
    }
}

impl std::ops::Deref for SlotLease {
    type Target = Slot;

    fn deref(&self) -> &Self::Target {
        self.slot.as_ref().expect("slot lease held")
    }
}

impl std::ops::DerefMut for SlotLease {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.slot.as_mut().expect("slot lease held")
    }
}

impl Drop for SlotLease {
    fn drop(&mut self) {
        let Some(slot) = self.slot.take() else {
            return;
        };
        if slot.stream.is_none() {
            return;
        }
        let mut pools = slot_pool().lock().unwrap_or_else(|p| p.into_inner());
        let idle = pools.entry(self.addr).or_default();
        if idle.len() < MAX_IDLE_SLOTS_PER_ADDR {
            idle.push_back(slot);
        }
    }
}

type ProvenCache = HashMap<(SocketAddr, u64), (Instant, u64)>;

fn proven_cache() -> &'static Mutex<ProvenCache> {
    static PROVEN: OnceLock<Mutex<ProvenCache>> = OnceLock::new();
    PROVEN.get_or_init(|| Mutex::new(HashMap::new()))
}

#[cfg(target_os = "linux")]
fn listen_inode(addr: SocketAddr) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    if !addr.ip().is_loopback() {
        return None;
    }
    let me = std::fs::metadata("/proc/self").ok()?.uid();
    let port = addr.port();
    let tables = if addr.is_ipv6() {
        ["/proc/net/tcp6", "/proc/net/tcp"]
    } else {
        ["/proc/net/tcp", "/proc/net/tcp6"]
    };
    let mut found: Option<u64> = None;
    for table in tables {
        let Ok(text) = std::fs::read_to_string(table) else {
            continue;
        };
        for line in text.lines().skip(1) {
            let mut fields = line.split_whitespace();
            let Some(local) = fields.nth(1) else {
                continue;
            };
            let Some(state) = fields.nth(1) else {
                continue;
            };
            if state != "0A" {
                continue;
            }
            let Some(hex) = local.rsplit(':').next() else {
                continue;
            };
            if u16::from_str_radix(hex, 16).ok() != Some(port) {
                continue;
            }
            let uid = fields.nth(3).and_then(|v| v.parse::<u32>().ok())?;
            let inode = fields.nth(1).and_then(|v| v.parse::<u64>().ok())?;
            if uid != me || inode == 0 {
                return None;
            }
            if let Some(prev) = found {
                if prev != inode {
                    return None;
                }
            } else {
                found = Some(inode);
            }
        }
    }
    found
}

#[cfg(not(target_os = "linux"))]
fn listen_inode(_addr: SocketAddr) -> Option<u64> {
    None
}

fn proof_cached(addr: SocketAddr, tag: u64) -> bool {
    let cached = {
        let mut map = proven_cache().lock().unwrap_or_else(|p| p.into_inner());
        match map.get(&(addr, tag)).copied() {
            Some((proven_at, inode)) if proven_at.elapsed() < PROOF_TTL => Some(inode),
            Some(_) => {
                map.remove(&(addr, tag));
                None
            }
            None => None,
        }
    };
    let Some(expected_inode) = cached else {
        return false;
    };
    if listen_inode(addr) == Some(expected_inode) {
        true
    } else {
        invalidate_proof(addr);
        false
    }
}

fn record_proof(addr: SocketAddr, tag: u64) {
    let Some(inode) = listen_inode(addr) else {
        return;
    };
    proven_cache()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .insert((addr, tag), (Instant::now(), inode));
}

fn invalidate_proof(addr: SocketAddr) {
    proven_cache()
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .retain(|(key_addr, _), _| *key_addr != addr);
}

struct CircuitState {
    consecutive_failures: u32,
    open_until: Option<Instant>,
    last_kind: std::io::ErrorKind,
}

fn circuits() -> &'static Mutex<HashMap<SocketAddr, CircuitState>> {
    static CIRCUITS: OnceLock<Mutex<HashMap<SocketAddr, CircuitState>>> = OnceLock::new();
    CIRCUITS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn reset_circuits() {
    circuits().lock().unwrap_or_else(|p| p.into_inner()).clear();
}

/// The text a person sees when the circuit is open. The type is how a
/// retry tells this refusal from a connect that has not opened the circuit.
#[derive(Debug)]
struct CircuitOpen(&'static str);

impl std::fmt::Display for CircuitOpen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for CircuitOpen {}

fn is_circuit_open(err: &std::io::Error) -> bool {
    err.get_ref().is_some_and(|inner| inner.is::<CircuitOpen>())
}

fn circuit_open_error(addr: SocketAddr) -> Option<std::io::Error> {
    let mut map = circuits().lock().unwrap_or_else(|p| p.into_inner());
    let state = map.get_mut(&addr)?;
    let until = state.open_until?;
    if Instant::now() < until {
        return Some(match state.last_kind {
            std::io::ErrorKind::ConnectionRefused => std::io::Error::new(
                std::io::ErrorKind::ConnectionRefused,
                CircuitOpen("connection refused (pack circuit open)"),
            ),
            _ => std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                CircuitOpen("connection timed out"),
            ),
        });
    }
    state.open_until = None;
    None
}

fn circuit_record_failure(addr: SocketAddr, err: &std::io::Error) {
    let kind = err.kind();
    if !matches!(
        kind,
        std::io::ErrorKind::ConnectionRefused
            | std::io::ErrorKind::TimedOut
            | std::io::ErrorKind::WouldBlock
    ) {
        return;
    }
    let mut map = circuits().lock().unwrap_or_else(|p| p.into_inner());
    let state = map.entry(addr).or_insert(CircuitState {
        consecutive_failures: 0,
        open_until: None,
        last_kind: kind,
    });
    state.last_kind = kind;
    state.consecutive_failures = state.consecutive_failures.saturating_add(1);
    if state.consecutive_failures >= CIRCUIT_THRESHOLD {
        state.open_until = Some(Instant::now() + CIRCUIT_OPEN_FOR);
    }
}

fn circuit_record_success(addr: SocketAddr) {
    let mut map = circuits().lock().unwrap_or_else(|p| p.into_inner());
    if let Some(state) = map.get_mut(&addr) {
        state.consecutive_failures = 0;
        state.open_until = None;
    }
}

fn load_token() -> Option<String> {
    packset_client::token()
}

fn token_tag(token: Option<&str>) -> u64 {
    let Some(token) = token else {
        return 0;
    };
    let mut hash = 0xcbf29ce484222325u64;
    for byte in token.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn nonce() -> Option<String> {
    use std::io::Read as _;
    let mut raw = [0u8; 32];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut raw))
        .ok()
        .map(|()| hex::encode(raw))
}

fn pin(url: &Url) -> Option<SocketAddr> {
    let port = url.port_or_known_default()?;
    match url.host()? {
        url::Host::Ipv4(ip) => Some(SocketAddr::from((ip, port))),
        url::Host::Ipv6(ip) => Some(SocketAddr::from((ip, port))),
        url::Host::Domain(host) => {
            if let Ok(ip) = host.parse::<std::net::IpAddr>() {
                return Some(SocketAddr::from((ip, port)));
            }
            if !crate::tool_bound::armed() {
                return (host, port).to_socket_addrs().ok()?.next();
            }
            let left = crate::wall_left().unwrap_or(Duration::from_millis(1));
            if left.is_zero() {
                crate::tool_bound::note("packsetd");
                crate::tool_bound::mark_failed("packsetd timed out");
                return None;
            }
            let host = host.to_string();
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let found = (host.as_str(), port)
                    .to_socket_addrs()
                    .ok()
                    .and_then(|mut addrs| addrs.next());
                let _ = tx.send(found);
            });
            match rx.recv_timeout(left) {
                Ok(addr) => addr,
                Err(_) => {
                    crate::tool_bound::note("packsetd");
                    crate::tool_bound::mark_failed("packsetd timed out");
                    None
                }
            }
        }
    }
}

fn host_header(url: &Url) -> String {
    match (url.host_str(), url.port()) {
        (Some(host), Some(port)) if host.contains(':') => format!("[{host}]:{port}"),
        (Some(host), Some(port)) => format!("{host}:{port}"),
        (Some(host), None) => host.to_string(),
        _ => "localhost".to_string(),
    }
}

fn budget() -> Duration {
    let base = crate::pack_budget_ms()
        .or_else(|| {
            std::env::var("PACKSET_TIMEOUT_MS")
                .ok()
                .and_then(|v| v.trim().parse::<u64>().ok())
                .filter(|ms| *ms > 0)
        })
        .map_or(Duration::from_secs(30), Duration::from_millis);
    match crate::wall_left() {
        Some(left) => base.min(left).max(Duration::from_millis(1)),
        None => base,
    }
}

struct Clock {
    deadline: Instant,
    depth: u32,
}

thread_local! {
    /// This thread's pack budget. A nested call keeps the earlier deadline.
    /// Another thread has its own: one search must not spend a read that
    /// is running beside it.
    static CLOCK: std::cell::RefCell<Option<Clock>> = const { std::cell::RefCell::new(None) };
}

/// Bound every pack socket call on this thread until this guard drops.
/// A nested guard on the same thread keeps the earlier deadline, so a
/// hook stays under 2s and an interactive command under 5s across every
/// socket of the call. A call on another thread keeps the budget it armed.
pub struct PackClock {
    /// Drop has to run on the thread that entered, where the clock lives.
    _thread: std::marker::PhantomData<*const ()>,
}

impl PackClock {
    #[must_use]
    pub fn enter(total: Duration) -> Self {
        CLOCK.with(|slot| {
            let mut slot = slot.borrow_mut();
            match slot.as_mut() {
                Some(clock) => clock.depth = clock.depth.saturating_add(1),
                None => {
                    *slot = Some(Clock {
                        deadline: Instant::now() + total,
                        depth: 1,
                    });
                }
            }
        });
        Self {
            _thread: std::marker::PhantomData,
        }
    }
}

impl Drop for PackClock {
    fn drop(&mut self) {
        CLOCK.with(|slot| {
            let mut slot = slot.borrow_mut();
            if let Some(clock) = slot.as_mut() {
                clock.depth = clock.depth.saturating_sub(1);
                if clock.depth == 0 {
                    *slot = None;
                }
            }
        });
    }
}

/// A pack clock and command deadline of their own for one later section
/// of a command, from now. The clock and the deadline in force come back
/// when this guard drops. A pack that an earlier read found silent is
/// still silent here, and a tool or wall bound still caps every call.
pub struct PackSection {
    clock: Option<Clock>,
    command: Option<SystemTime>,
    /// Drop has to run on the thread that entered, where the clock lives.
    _thread: std::marker::PhantomData<*const ()>,
}

impl PackSection {
    #[must_use]
    pub fn enter(total: Duration) -> Self {
        let clock = CLOCK.with(|slot| {
            slot.borrow_mut().replace(Clock {
                deadline: Instant::now() + total,
                depth: 1,
            })
        });
        let command =
            COMMAND_DEADLINE.with(|cell| cell.borrow_mut().replace(SystemTime::now() + total));
        Self {
            clock,
            command,
            _thread: std::marker::PhantomData,
        }
    }
}

impl Drop for PackSection {
    fn drop(&mut self) {
        let clock = self.clock.take();
        CLOCK.with(|slot| *slot.borrow_mut() = clock);
        let command = self.command.take();
        COMMAND_DEADLINE.with(|cell| *cell.borrow_mut() = command);
    }
}

fn clock_deadline() -> Option<Instant> {
    CLOCK.with(|slot| slot.borrow().as_ref().map(|clock| clock.deadline))
}

/// Drop a pack clock a previous test left on this thread.
///
/// [`PackClock`] clears the clock on the thread that drops it. A guard
/// moved elsewhere leaves the deadline set, and a later read on this
/// thread is a timeout rather than an answer.
#[cfg(test)]
pub(crate) fn disarm_clock() {
    CLOCK.with(|slot| *slot.borrow_mut() = None);
}

pub(crate) fn clock_armed() -> bool {
    clock_deadline().is_some()
}

/// Time left on the armed pack clock. `None` when no clock is armed.
pub(crate) fn clock_left() -> Option<Duration> {
    clock_deadline().map(|deadline| deadline.saturating_duration_since(Instant::now()))
}

/// A memory call timed out or went quiet.
///
/// `doctor_seat` spends the sitting pack clock while it probes the seat.
/// `search_stalled` stays false through that time when every pack call answered.
pub(crate) fn search_stalled() -> bool {
    pack_quiet() || pack_timed_out()
}

pub(crate) fn error_is_timeout(err: &Error) -> bool {
    match err {
        Error::Io(io) => {
            io_is_quiet(io)
                || io.to_string().contains("the pack did not answer")
                || io.to_string().contains("packsetd timed out")
        }
        _ => false,
    }
}

/// Whether every socket listening on the loopback port of `url` belongs to
/// another user. Unknown is not foreign.
///
/// A hook keeps its first answer for each url. The socket tables are read
/// in full each time, a hook connects more than once, and it ends within
/// the runner's cut-off. Elsewhere a search keeps its first answer until
/// it ends ([`OwnerOnce`]), and any other call reads them again. A writer
/// that stops leaves its port to whoever binds it next. A long-lived
/// process that kept its first answer would go on carrying the token to
/// another user's listener, or never to its own.
fn foreign(url: &str) -> bool {
    if std::env::var_os("LJOS_IN_HOOK").is_none() {
        return SEARCH_OWNERS.with(|kept| match kept.borrow_mut().as_mut() {
            Some(kept) => match kept.iter().find(|(u, _)| u == url) {
                Some((_, known)) => *known,
                None => {
                    let answer = foreign_read(url);
                    kept.push((url.to_string(), answer));
                    answer
                }
            },
            None => foreign_read(url),
        });
    }
    static KNOWN: std::sync::LazyLock<Mutex<Vec<(String, bool)>>> =
        std::sync::LazyLock::new(|| Mutex::new(Vec::new()));
    if let Some((_, known)) = KNOWN
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .find(|(u, _)| u == url)
    {
        return *known;
    }
    let answer = foreign_read(url);
    KNOWN
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .push((url.to_string(), answer));
    answer
}

thread_local! {
    /// [`foreign`]'s answers for the search on this thread, by url, for
    /// as long as an [`OwnerOnce`] lasts.
    static SEARCH_OWNERS: std::cell::RefCell<Option<Vec<(String, bool)>>> =
        const { std::cell::RefCell::new(None) };
}

/// Read the pack port's owner once for the requests of one search on this
/// thread, until the guard drops. Without it, each request of the search
/// that carries the token reads both tables. A guard inside another keeps
/// the outer one's answers.
pub(crate) struct OwnerOnce {
    outer: bool,
}

impl OwnerOnce {
    #[must_use]
    pub(crate) fn enter() -> Self {
        let outer = SEARCH_OWNERS.with(|kept| {
            let mut kept = kept.borrow_mut();
            let outer = kept.is_none();
            if outer {
                *kept = Some(Vec::new());
            }
            outer
        });
        Self { outer }
    }
}

impl Drop for OwnerOnce {
    fn drop(&mut self) {
        if self.outer {
            SEARCH_OWNERS.with(|kept| *kept.borrow_mut() = None);
        }
    }
}

#[cfg(test)]
thread_local! {
    /// How many times this thread read the socket tables.
    static TABLE_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn foreign_read(url: &str) -> bool {
    #[cfg(test)]
    TABLE_READS.with(|reads| reads.set(reads.get() + 1));
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        let Some(port) = loopback_port(url) else {
            return false;
        };
        let Ok(me) = std::fs::metadata("/proc/self").map(|m| m.uid()) else {
            return false;
        };
        let tables = if url.contains("[::1]") {
            ["/proc/net/tcp6", "/proc/net/tcp"]
        } else {
            ["/proc/net/tcp", "/proc/net/tcp6"]
        };
        let mut saw_other = false;
        for table in tables {
            let Ok(text) = std::fs::read_to_string(table) else {
                continue;
            };
            for uid in listen_uids_iter(&text, port) {
                if uid == me {
                    return false;
                }
                saw_other = true;
            }
        }
        saw_other
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = url;
        false
    }
}

#[cfg(target_os = "linux")]
fn loopback_port(url: &str) -> Option<u16> {
    let rest = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if !port.contains(']') => (host, port.parse().ok()?),
        _ => (authority, 80),
    };
    matches!(host, "127.0.0.1" | "localhost" | "[::1]").then_some(port)
}

#[cfg(target_os = "linux")]
fn listen_uids_iter(table: &str, port: u16) -> impl Iterator<Item = u32> + '_ {
    table.lines().skip(1).filter_map(move |line| {
        let mut fields = line.split_whitespace();
        let local = fields.nth(1)?;
        let state = fields.nth(1)?;
        if state != "0A" {
            return None;
        }
        let hex = local.rsplit(':').next()?;
        if u16::from_str_radix(hex, 16).ok()? != port {
            return None;
        }
        fields.nth(3)?.parse().ok()
    })
}

/// A memory write. Searches stay out of this lock: a seat still reads
/// while a lesson is being stored, and several readers run together.
/// Writes are the calls that start an embed, and a seat does one at a time.
fn memory_flight(method: &str, path: &str) -> Option<crate::MemoryFlight> {
    let path = path.split('?').next().unwrap_or(path);
    if method != "GET" && (path.starts_with("/v1/atoms") || path.starts_with("/v1/embed")) {
        return Some(crate::MemoryFlight);
    }
    None
}

fn target(path: &str, query: &[(&str, &str)]) -> String {
    if query.is_empty() {
        return path.to_string();
    }
    let mut ser = url::form_urlencoded::Serializer::new(String::new());
    for (key, value) in query {
        ser.append_pair(key, value);
    }
    format!("{path}?{}", ser.finish())
}

struct Raw {
    status: u16,
    body: String,
    keep: bool,
    retry_after: Option<Duration>,
}

/// A sitting or MCP pack read. Longer reads keep their own budgets.
const SHORT_READ: Duration = Duration::from_secs(1);

/// The first pause while a writer reports busy, before it triples up to
/// [`SEARCH_BUSY_CAP`]. A `Retry-After` or a JSON `retry_ms` replaces this
/// when it is longer. The sum stays inside [`crate::search_busy_wait`].
/// Tracker writes do not enter this wait.
const SEARCH_BUSY_FIRST: Duration = Duration::from_millis(50);
const SEARCH_BUSY_CAP: Duration = Duration::from_millis(400);

thread_local! {
    static BUSY_RETRY_DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static BUSY_RETRY_START: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
}

/// Ask a busy writer again on a search or a recall listing while this
/// guard is held.
///
/// Search and recall enter it. A sitting, a hook, and a tracker write do
/// not, so those calls keep the one `Retry-After` and do not spend this
/// budget. Nested guards share the outer start, so one command's waits
/// add up to [`crate::search_busy_wait`] rather than that bound per call.
pub struct BusyRetry;

impl BusyRetry {
    #[must_use]
    pub fn enter() -> Self {
        BUSY_RETRY_DEPTH.with(|depth| {
            if depth.get() == 0 {
                BUSY_RETRY_START.with(|start| start.set(Some(Instant::now())));
            }
            depth.set(depth.get().saturating_add(1));
        });
        Self
    }
}

impl Drop for BusyRetry {
    fn drop(&mut self) {
        BUSY_RETRY_DEPTH.with(|depth| {
            let left = depth.get().saturating_sub(1);
            depth.set(left);
            if left == 0 {
                BUSY_RETRY_START.with(|start| start.set(None));
            }
        });
    }
}

fn busy_retry_held() -> bool {
    BUSY_RETRY_DEPTH.with(|depth| depth.get() > 0)
}

thread_local! {
    static REMEMBER_RETRY_DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static REMEMBER_RETRY_START: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
}

/// Ask a busy writer again on `POST /v1/atoms` while this guard is held.
///
/// `ljos remember` enters it. The pauses are the same bound as
/// [`BusyRetry`], and a tracker write does not enter it.
pub struct RememberRetry;

impl RememberRetry {
    #[must_use]
    pub fn enter() -> Self {
        REMEMBER_RETRY_DEPTH.with(|depth| {
            if depth.get() == 0 {
                REMEMBER_RETRY_START.with(|start| start.set(Some(Instant::now())));
            }
            depth.set(depth.get().saturating_add(1));
        });
        Self
    }
}

impl Drop for RememberRetry {
    fn drop(&mut self) {
        REMEMBER_RETRY_DEPTH.with(|depth| {
            let left = depth.get().saturating_sub(1);
            depth.set(left);
            if left == 0 {
                REMEMBER_RETRY_START.with(|start| start.set(None));
            }
        });
    }
}

fn remember_retry_held() -> bool {
    REMEMBER_RETRY_DEPTH.with(|depth| depth.get() > 0)
}

fn request_path(path: &str) -> &str {
    path.split('?').next().unwrap_or(path)
}

/// Search, recall, and remember are the calls that spend the busy bound.
/// A sitting and a tracker write are not.
fn memory_busy_retry(method: &str, path: &str) -> bool {
    let path = request_path(path);
    if busy_retry_held() && method == "GET" && (path == "/v1/search" || path == "/v1/atoms") {
        return true;
    }
    remember_retry_held() && method == "POST" && path == "/v1/atoms"
}

fn busy_started() -> Instant {
    if busy_retry_held() {
        return BUSY_RETRY_START.with(|start| start.get().unwrap_or_else(Instant::now));
    }
    REMEMBER_RETRY_START.with(|start| start.get().unwrap_or_else(Instant::now))
}

/// Time left for another busy pause: the busy bound, the frozen deadline,
/// and the command deadline, whichever ends first.
fn busy_room() -> Duration {
    let left = crate::search_busy_wait().saturating_sub(busy_started().elapsed());
    let held = held_remaining().unwrap_or(left);
    let command = command_remaining().unwrap_or(left);
    left.min(held).min(command)
}

/// How long the pack asked us to wait. `Retry-After` is whole seconds.
/// `retry_ms` is a JSON number on the body or on an `error` object.
/// The prose of `error` is not read.
fn retry_hint(answer: &Answer) -> Option<Duration> {
    let header = answer.retry_after.filter(|wait| !wait.is_zero());
    let body = retry_ms_of(&answer.body);
    match (header, body) {
        (Some(header), Some(body)) => Some(header.max(body)),
        (Some(header), None) => Some(header),
        (None, Some(body)) => Some(body),
        (None, None) => None,
    }
}

fn retry_ms_of(body: &str) -> Option<Duration> {
    let value: Value = serde_json::from_str(body).ok()?;
    let ms = json_u64(value.get("retry_ms")).or_else(|| {
        value
            .get("error")
            .and_then(Value::as_object)
            .and_then(|obj| json_u64(obj.get("retry_ms")))
    })?;
    Some(Duration::from_millis(ms))
}

fn json_u64(value: Option<&Value>) -> Option<u64> {
    value.and_then(|value| {
        value.as_u64().or_else(|| {
            value
                .as_f64()
                .filter(|n| n.is_finite() && *n >= 0.0)
                .map(|n| n as u64)
        })
    })
}

/// How long one MCP pack read may take.
///
/// The usual read is [`SHORT_READ`], so a silent writer cannot spend the
/// whole tool budget. A seat that raises `LJOS_MCP_TIMEOUT` above its
/// thirty-second default and sets `PACKSET_TIMEOUT_MS` is waiting on one
/// long read. That read uses the shorter of the two.
fn mcp_read_cap() -> Duration {
    let tool = crate::tool_bound::budget();
    if tool > crate::tool_bound::DEFAULT {
        if let Some(ms) = std::env::var("PACKSET_TIMEOUT_MS")
            .ok()
            .and_then(|value| value.trim().parse::<u64>().ok())
            .filter(|ms| *ms > 0)
        {
            return Duration::from_millis(ms).min(tool);
        }
    }
    SHORT_READ
}
const HEALTH_BUDGET: Duration = Duration::from_secs(2);
const STATUS_BUDGET: Duration = Duration::from_secs(2);

thread_local! {
    /// The command's admission deadline, as a wall time. A nested guard
    /// keeps the sooner of the two, so a search inside a longer command
    /// stays short. The socket clock is a separate bound.
    static COMMAND_DEADLINE: std::cell::RefCell<Option<SystemTime>> = const { std::cell::RefCell::new(None) };
    /// The `X-Packset-Deadline` for the request in flight, frozen when the
    /// call starts so a retry does not push the deadline out.
    static HELD_DEADLINE: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// How long this command is willing to wait for the pack. Search and
/// recall pass a few seconds. Remember passes twenty. Import passes a minute.
pub struct CommandDeadline {
    prev: Option<SystemTime>,
}

impl CommandDeadline {
    #[must_use]
    pub fn enter(budget: Duration) -> Self {
        let prev = COMMAND_DEADLINE.with(|cell| *cell.borrow());
        // An overflowing `budget` keeps the deadline already in force.
        let next = match SystemTime::now().checked_add(budget) {
            Some(proposed) => match prev {
                Some(existing) if existing <= proposed => Some(existing),
                _ => Some(proposed),
            },
            None => prev,
        };
        COMMAND_DEADLINE.with(|cell| *cell.borrow_mut() = next);
        Self { prev }
    }

    /// Time still left on this thread's command deadline.
    /// `None` when [`Self::enter`] has yet to arm one.
    #[must_use]
    pub fn remaining() -> Option<Duration> {
        command_remaining()
    }
}

impl Drop for CommandDeadline {
    fn drop(&mut self) {
        let prev = self.prev.take();
        COMMAND_DEADLINE.with(|cell| *cell.borrow_mut() = prev);
    }
}

struct HeldDeadline {
    prev: Option<String>,
    active: bool,
}

impl HeldDeadline {
    fn enter(budget: Duration) -> Self {
        let prev = HELD_DEADLINE.with(|cell| cell.borrow().clone());
        if prev.is_some() {
            return Self {
                prev,
                active: false,
            };
        }
        let stamp = deadline_stamp(budget);
        HELD_DEADLINE.with(|cell| *cell.borrow_mut() = Some(stamp));
        Self { prev, active: true }
    }
}

impl Drop for HeldDeadline {
    fn drop(&mut self) {
        if self.active {
            let prev = self.prev.clone();
            HELD_DEADLINE.with(|cell| *cell.borrow_mut() = prev);
        }
    }
}

fn is_write(method: &str) -> bool {
    !matches!(method, "GET" | "HEAD")
}

fn command_remaining() -> Option<Duration> {
    let when = COMMAND_DEADLINE.with(|cell| *cell.borrow())?;
    Some(
        when.duration_since(SystemTime::now())
            .unwrap_or(Duration::ZERO),
    )
}

/// How long this call may run, and the offset on `X-Packset-Deadline`.
/// The caller's budget wins. A thread timeout, `PACKSET_TIMEOUT_MS`, the
/// wall clock, and a command or pack clock shorten it. An MCP read is
/// about a second unless the seat raised the tool bound and the pack
/// timeout. A sitting read is about a second because its clock is.
fn tightened(method: &str, requested: Duration) -> Duration {
    #[cfg(test)]
    if let Some(lesson) = crate::lesson_request_budget() {
        // The finish lesson named this wait. The suite's
        // `PACKSET_TIMEOUT_MS` is shorter, and a stub that answers
        // after that was queued.
        let mut budget = lesson;
        if let Some(left) = clock_left() {
            budget = budget.min(left);
        }
        if let Some(left) = command_remaining() {
            budget = budget.min(left);
        }
        if let Some(left) = crate::wall_left() {
            budget = budget.min(left);
        }
        return budget.max(Duration::from_millis(1));
    }
    let mut budget = requested;
    if let Some(ms) = crate::pack_budget_ms() {
        budget = budget.min(Duration::from_millis(ms.max(1)));
    } else if let Some(ms) = std::env::var("PACKSET_TIMEOUT_MS")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|ms| *ms > 0)
    {
        budget = budget.min(Duration::from_millis(ms));
    }
    if let Some(left) = crate::wall_left() {
        budget = budget.min(left);
    }
    if !is_write(method) && crate::tool_bound::armed() {
        budget = budget.min(mcp_read_cap());
    }
    if let Some(left) = clock_left() {
        budget = budget.min(left);
    }
    if let Some(left) = command_remaining() {
        budget = budget.min(left);
    }
    budget.max(Duration::from_millis(1))
}

/// How long one call may take. [`tightened`].
pub(crate) fn admission_retry_budget(method: &str, per_try: Duration) -> Duration {
    tightened(method, per_try)
}

fn deadline_stamp(budget: Duration) -> String {
    let proposed = SystemTime::now() + budget;
    let when = match COMMAND_DEADLINE.with(|cell| *cell.borrow()) {
        Some(command) if command < proposed => command,
        _ => proposed,
    };
    unix_ms(when).to_string()
}

fn unix_ms(when: SystemTime) -> u64 {
    when.duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

fn current_deadline(method: &str) -> String {
    HELD_DEADLINE
        .with(|cell| cell.borrow().clone())
        .unwrap_or_else(|| deadline_stamp(admission_retry_budget(method, budget())))
}

fn retry_after_of(header: Option<&str>) -> Option<Duration> {
    let raw = header?.trim();
    if raw.is_empty() {
        return None;
    }
    raw.parse::<u64>().ok().map(Duration::from_secs)
}

/// Read or write shed, or a deadline that passed. The line is what the
/// command prints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShedKind {
    Read,
    Write,
    Deadline,
}

thread_local! {
    static SHED: std::cell::RefCell<Vec<(String, ShedKind)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

fn note_shed(line: &str, kind: ShedKind) {
    SHED.with(|cell| {
        let mut cell = cell.borrow_mut();
        cell.retain(|(text, _)| text != line);
        cell.push((line.to_string(), kind));
        if cell.len() > 32 {
            cell.remove(0);
        }
    });
}

pub(crate) fn shed_kind(line: &str) -> Option<ShedKind> {
    SHED.with(|cell| {
        cell.borrow()
            .iter()
            .rev()
            .find(|(text, _)| text == line)
            .map(|(_, kind)| *kind)
    })
}

/// Time left until the frozen `X-Packset-Deadline`. `None` when no call
/// is in flight.
fn held_remaining() -> Option<Duration> {
    let stamp = HELD_DEADLINE.with(|cell| cell.borrow().clone())?;
    let ms: u64 = stamp.parse().ok()?;
    let now = unix_ms(SystemTime::now());
    Some(Duration::from_millis(ms.saturating_sub(now)))
}

fn deadline_passed() -> bool {
    held_remaining().is_some_and(|left| left.is_zero())
}

/// `wait` finishes before the frozen deadline, so the resend still has time.
fn retry_room(wait: Duration) -> bool {
    held_remaining().is_some_and(|left| wait < left)
}

/// The JSON `error` field, as one line. A deadline with no field uses the
/// deadline sentence. Anything else with no field is `degraded`.
fn fault_line(body: &str, deadline: bool) -> String {
    let parsed = serde_json::from_str::<Value>(body).ok().and_then(|value| {
        value
            .get("error")
            .and_then(Value::as_str)
            .map(str::to_string)
    });
    if let Some(text) = parsed {
        let text = text.trim();
        if let Some(line) = text.lines().next().map(str::trim).filter(|s| !s.is_empty()) {
            return line.to_string();
        }
    }
    if deadline {
        return super::PACK_DEADLINE_LINE.to_string();
    }
    let raw = body.trim();
    if !raw.is_empty() && !raw.contains('\n') && raw.len() <= 160 && !raw.starts_with('{') {
        return raw.to_string();
    }
    "degraded".to_string()
}

fn degrade(body: &str, method: &str, deadline: bool) -> Error {
    let line = fault_line(body, deadline);
    let kind = if deadline {
        ShedKind::Deadline
    } else if is_write(method) {
        ShedKind::Write
    } else {
        ShedKind::Read
    };
    note_shed(&line, kind);
    if deadline {
        note_pack_timeout();
    }
    Error::Unavailable(line)
}

// The pack accepted a connection and then stayed silent, or the connect
// itself never finished. While a [`QuietPack`] guard is alive, the first
// such read still waits out its budget and a later read returns before it
// opens another socket. A consensus reading asks several times. Without
// the stop, each ask waited the whole budget and the command sat for the
// sum. Dropping the guard clears it, so a later call can try the pack again.
//
// `PACK_QUIET`, `QUIET_HELD` and `PACK_TIMED_OUT` live on the `tool_bound`
// scope while a call is bound, so one MCP tool call sees its own pack.
// A command binds no scope, and those flags stay on the process for that
// command. A task that resumes after `.await` still sees the call's flags
// through the `CALL` task-local. `Ticket::bind` and `tool_bound::blocking`
// copy that same scope onto a `spawn_blocking` worker.
//
// An unbound helper thread inside an MCP call uses `PROCESS_FLAGS` in the
// `ljos-mcp` binary. `ljos_policy` starts one with `std::thread::spawn` in
// `policy_reading_known`, and `ljos_guard_check` starts that spawn when
// `static_guard_in` returns `None`. On the rerank path that thread starts
// another in `search_within`. On that value `held` is zero and
// `note_timeout` stores `timed_out`. `search_stalled` is the reader of
// `timed_out`, called from `sitting_stream_started` and from `note_stalled`.
// A sitting inside an MCP call reads its own call's flags there, through
// `with_flags`.
//
// Unit tests share one process and run on many threads, and a test that
// binds no scope still needs a flag per thread. A process-wide flag would
// let one test's silent pack silence another test. That unbound test path
// keeps the flag on the thread that saw it. A test that binds a call scope
// uses the same `PackFlags` the server uses.
#[cfg(test)]
thread_local! {
    static THREAD_FLAGS: crate::tool_bound::PackFlags = const { crate::tool_bound::PackFlags::new() };
}

#[cfg(not(test))]
static PROCESS_FLAGS: crate::tool_bound::PackFlags = crate::tool_bound::PackFlags::new();

fn with_flags<R>(f: impl FnOnce(&crate::tool_bound::PackFlags) -> R) -> R {
    if let Some(flags) = crate::tool_bound::pack_flags() {
        return f(&flags);
    }
    #[cfg(test)]
    {
        THREAD_FLAGS.with(|flags| f(flags))
    }
    #[cfg(not(test))]
    {
        f(&PROCESS_FLAGS)
    }
}

/// Remember one quiet pack for the reads this guard covers.
pub struct QuietPack;

impl QuietPack {
    /// Start remembering a silent pack. The first guard of a pile drops a
    /// quiet read already seen, so the pile starts with a fresh try.
    #[must_use]
    pub fn enter() -> Self {
        with_flags(crate::tool_bound::PackFlags::enter);
        Self
    }
}

impl Drop for QuietPack {
    fn drop(&mut self) {
        with_flags(crate::tool_bound::PackFlags::leave);
    }
}

fn pack_quiet() -> bool {
    with_flags(crate::tool_bound::PackFlags::quiet)
}

fn mark_pack_quiet() {
    with_flags(crate::tool_bound::PackFlags::mark_quiet);
}

/// A pack call on this scope timed out. Cleared with [`QuietPack`].
fn pack_timed_out() -> bool {
    with_flags(crate::tool_bound::PackFlags::timed_out)
}

/// Record that a pack call timed out.
fn note_pack_timeout() {
    with_flags(crate::tool_bound::PackFlags::note_timeout);
}

/// An armed pack clock has passed its deadline.
fn clock_already_spent() -> bool {
    clock_deadline().is_some_and(|deadline| Instant::now() >= deadline)
}

/// The tool call's own bound is spent. A shorter read, one atom inside
/// its own budget, times out while the call still has time and the caller
/// carries on. That read is not the call failing.
fn tool_bound_spent() -> bool {
    crate::tool_bound::remaining().is_some_and(|left| left <= Duration::from_millis(50))
}

fn pack_io(err: std::io::Error) -> std::io::Error {
    let quiet = io_is_quiet(&err) || err.to_string().contains("the pack did not answer");
    if quiet && tool_bound_spent() {
        crate::tool_bound::note("packsetd");
        crate::tool_bound::mark_failed("packsetd timed out");
        return std::io::Error::new(std::io::ErrorKind::TimedOut, "packsetd timed out");
    }
    err
}

fn quiet_io() -> std::io::Error {
    pack_io(std::io::Error::new(
        std::io::ErrorKind::TimedOut,
        "the pack did not answer",
    ))
}

/// A read or a connect that ended because the socket stayed silent.
/// A refused connect is not this: the writer may still be starting.
/// On macOS a dropped SYN to a loopback port the tables show as empty
/// is reported as that refusal before this check, so the pack reads as down.
fn io_is_quiet(err: &std::io::Error) -> bool {
    matches!(
        err.kind(),
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock
    )
}

#[cfg(test)]
thread_local! {
    /// When set, a connect fails the way Darwin fails a dropped SYN:
    /// [`std::io::ErrorKind::TimedOut`], no os code, "connection timed out".
    static FAIL_HANDSHAKE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// When set, that timeout is passed through [`held_port_error`], the
    /// rewrite a held-port probe applies on macOS.
    static MAP_HELD_PORT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static CONNECT_TRIES: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static RETRY_JITTER: std::cell::Cell<Option<Duration>> = const { std::cell::Cell::new(None) };
}

/// Make the next connects on this thread fail as a dropped SYN.
#[cfg(test)]
pub(crate) fn fail_handshake_for_test(on: bool) {
    FAIL_HANDSHAKE.with(|cell| cell.set(on));
}

/// Pass a dropped-SYN timeout through [`held_port_error`].
#[cfg(test)]
pub(crate) fn map_held_port_for_test(on: bool) {
    MAP_HELD_PORT.with(|cell| cell.set(on));
}

fn connect(addr: SocketAddr, timeout: Duration) -> std::io::Result<TcpStream> {
    #[cfg(test)]
    if FAIL_HANDSHAKE.with(std::cell::Cell::get) {
        let err = std::io::Error::new(std::io::ErrorKind::TimedOut, "connection timed out");
        // The held-port probe rewrites this on macOS. The flag asks the
        // test double to take that same path.
        if MAP_HELD_PORT.with(std::cell::Cell::get) {
            return Err(held_port_error(addr, err));
        }
        return Err(err);
    }
    if pack_quiet() {
        return Err(quiet_io());
    }
    if side_budget_spent() {
        return Err(budget_spent());
    }
    let was_spent = clock_already_spent();
    if !was_spent {
        if let Some(err) = circuit_open_error(addr) {
            return Err(err);
        }
    }
    let started = Instant::now();
    let result = connect_once(addr, timeout);
    // A connect that returns a socket is the pack accepting. Time spent
    // there is not a quiet wait. A connect that fails spends the budget.
    // A connect that never finishes is remembered, so the next read does
    // not wait the budget out again.
    #[cfg(test)]
    CONNECT_TRIES.with(|cell| cell.set(cell.get().saturating_add(1)));
    if let Err(err) = &result {
        if !was_spent {
            if in_transient_retry() {
                PENDING_CONNECT_FAILURE.with(|cell| cell.set(Some(err.kind())));
            } else {
                circuit_record_failure(addr, err);
            }
        }
        // A short connect cap used to mark the pack quiet while the call
        // still had time, so the write behind a listing never opened a
        // socket. Quiet starts once this clock is spent.
        if io_is_quiet(err) && !was_spent {
            if clock_is_spent() {
                mark_pack_quiet();
            }
            note_pack_timeout();
        }
        super::charge_side_wait(started.elapsed());
    }
    result
}

/// The armed pack clock has no time left. No clock is spent: one timeout
/// is the whole wait, and the next read should not open another socket.
fn clock_is_spent() -> bool {
    clock_left().is_none_or(|left| left.is_zero())
}

/// A side event's pack budget is gone. Opening a socket for a one
/// millisecond timer still blocks, and a prompt makes several of those
/// reads, so the call returns before the connect.
fn side_budget_spent() -> bool {
    super::side_remaining_ms() == Some(0)
}

fn budget_spent() -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::TimedOut,
        "the side event's pack budget is spent",
    )
}

/// How long a loopback connect may wait on a kernel that drops a SYN to
/// a bound port that is not listening. A listener completes the
/// handshake well inside this. `LJOS_PACK_CONNECT_MS` replaces it when
/// a caller sets one. A remote address keeps the budget it was given.
#[cfg(not(target_os = "linux"))]
fn cap_loopback_connect(addr: SocketAddr, wait: Duration) -> Duration {
    if !addr.ip().is_loopback() {
        return wait;
    }
    let cap = if std::env::var_os("LJOS_PACK_CONNECT_MS").is_some() {
        super::pack_connect_budget()
    } else {
        Duration::from_millis(400)
    };
    wait.min(cap)
}

fn connect_once(addr: SocketAddr, timeout: Duration) -> std::io::Result<TcpStream> {
    let wait = bounded_wait(timeout, true)?;
    let stream = open_connect(addr, wait)?;
    let io_wait = bounded_wait(timeout, false)?;
    stream.set_read_timeout(Some(io_wait))?;
    stream.set_write_timeout(Some(io_wait))?;
    let _ = stream.set_nodelay(true);
    Ok(stream)
}

/// How long a loopback connect waits before a silent port is a refusal.
/// Darwin drops a SYN to a bound socket that is not listening, and to a
/// queue that never answers, so the handshake does not return
/// `ECONNREFUSED`. A listener SYN-ACKs in the kernel before `accept`,
/// inside this probe. A shorter caller budget stays a timeout: that
/// clock ran out, and the port was not shown to be held.
#[cfg(target_os = "macos")]
const HELD_PORT_PROBE: Duration = Duration::from_millis(800);

/// The connect budget. On macOS a loopback wait of at least the held-port
/// probe uses that probe, so a dropped SYN fails fast. Every other
/// connect uses `wait`.
fn held_port_cap(addr: SocketAddr, wait: Duration) -> Duration {
    #[cfg(target_os = "macos")]
    if addr.ip().is_loopback() && wait >= HELD_PORT_PROBE {
        return HELD_PORT_PROBE;
    }
    #[cfg(not(target_os = "macos"))]
    let _ = addr;
    wait
}

/// A loopback connect that timed out is a refused connect when the
/// socket tables were read and nothing is listening on that port.
/// The classifiers read "connection refused" as down. When the tables
/// cannot be read, or a listener is up, the timeout stays a timeout,
/// so a live writer is not started again. A timeout to any other
/// address stays a timeout. Production calls this only when the
/// held-port probe shortened the wait, which is macOS. The function
/// itself is what the classifier test checks on every platform.
fn held_port_error(addr: SocketAddr, err: std::io::Error) -> std::io::Error {
    if addr.ip().is_loopback()
        && err.kind() == std::io::ErrorKind::TimedOut
        && super::port_listening(addr.port()) == Some(false)
    {
        std::io::Error::new(std::io::ErrorKind::ConnectionRefused, "connection refused")
    } else {
        err
    }
}

fn open_connect(addr: SocketAddr, wait: Duration) -> std::io::Result<TcpStream> {
    // `LJOS_PACK_CONNECT_MS` is the Darwin bound on its own. The held-port
    // probe is the other copy of that bound, so the two are not both applied.
    #[cfg(not(target_os = "linux"))]
    if std::env::var_os("LJOS_PACK_CONNECT_MS").is_some() {
        let cap = cap_loopback_connect(addr, wait);
        return TcpStream::connect_timeout(&addr, cap);
    }
    let probed = held_port_cap(addr, wait);
    // A wait the probe does not shorten still stops at 400 ms on a kernel
    // that drops a SYN. The probe's wait is the one copy of that bound.
    #[cfg(not(target_os = "linux"))]
    let cap = if probed == wait {
        cap_loopback_connect(addr, probed)
    } else {
        probed
    };
    #[cfg(target_os = "linux")]
    let cap = probed;
    TcpStream::connect_timeout(&addr, cap).map_err(|err| {
        if probed != wait {
            held_port_error(addr, err)
        } else {
            err
        }
    })
}

/// The wait a socket call may use. With a [`PackClock`], every call stops
/// at the clock. A connect uses that same wait unless
/// `LJOS_PACK_CONNECT_MS` is set. Past the clock the call returns before
/// it opens a socket.
fn bounded_wait(requested: Duration, connect: bool) -> std::io::Result<Duration> {
    let mut wait = capped_wait(requested);
    if let Some(deadline) = clock_deadline() {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(pack_io(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "the pack did not answer",
            )));
        }
        wait = wait.min(left);
        // The 300 ms connect cap is opt-in. Left on, a loaded runner's
        // accept looks like a down pack and the call never uses the
        // budget it was given. Unset, connect waits what the call has.
        if connect && std::env::var_os("LJOS_PACK_CONNECT_MS").is_some() {
            wait = wait.min(super::pack_connect_budget());
        }
        if wait.is_zero() {
            return Err(pack_io(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "the pack did not answer",
            )));
        }
    }
    Ok(wait)
}

/// A side-event bound shrinks this wait. A zero bound is one millisecond,
/// so a later read fails at once instead of taking the default.
fn capped_wait(timeout: Duration) -> Duration {
    let wait = super::cap_pack_wait(timeout);
    if wait.is_zero() {
        Duration::from_millis(1)
    } else {
        wait
    }
}

/// A write that stopped. `unsent` is set only when no request byte left
/// this process, which is the only write a retry may send again.
struct SendErr {
    io: std::io::Error,
    unsent: bool,
}

fn write_all(stream: &mut TcpStream, bytes: &[u8]) -> Result<(), SendErr> {
    let mut sent = 0;
    while sent < bytes.len() {
        match stream.write(&bytes[sent..]) {
            Ok(0) => {
                return Err(SendErr {
                    io: std::io::Error::new(
                        std::io::ErrorKind::WriteZero,
                        "the pack closed the socket",
                    ),
                    unsent: sent == 0,
                })
            }
            Ok(n) => sent += n,
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => {}
            Err(err) => {
                return Err(SendErr {
                    io: pack_io(err),
                    unsent: sent == 0,
                })
            }
        }
    }
    match stream.flush() {
        Ok(()) => Ok(()),
        Err(err) => Err(SendErr {
            io: pack_io(err),
            unsent: false,
        }),
    }
}

fn read_response(stream: &mut TcpStream, deadline: Instant) -> std::io::Result<Raw> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    let head_end = loop {
        if buf.len() > 64 * 1024 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "the pack's headers are too long",
            ));
        }
        arm_read(stream, deadline)?;
        let n = read_some(stream, &mut tmp)?;
        buf.extend_from_slice(&tmp[..n]);
        if let Some(at) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break at;
        }
    };
    let header = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let status = header
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok())
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "the pack's status line is not HTTP",
            )
        })?;
    let mut length = None;
    let mut chunked = false;
    let mut close = header.starts_with("HTTP/1.0");
    let mut retry_after = None;
    for line in header.lines().skip(1) {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        if name.eq_ignore_ascii_case("content-length") {
            length = value.trim().parse().ok();
        } else if name.eq_ignore_ascii_case("transfer-encoding") {
            chunked = value
                .split(',')
                .any(|coding| coding.trim().eq_ignore_ascii_case("chunked"));
        } else if name.eq_ignore_ascii_case("retry-after") {
            retry_after = retry_after_of(Some(value));
        } else if name.eq_ignore_ascii_case("connection")
            && value.trim().eq_ignore_ascii_case("close")
        {
            close = true;
        }
    }
    let mut body = buf.split_off(head_end + 4);
    // packsetd 0.17.9 streams a listing in chunks. The chunk sizes are not
    // the body: read as JSON they fail with "trailing characters".
    if chunked {
        let mut chunks = Chunks::default();
        let mut raw = std::mem::take(&mut body);
        while !chunks.feed(&raw, &mut body)? {
            arm_read(stream, deadline)?;
            let n = read_some(stream, &mut tmp)?;
            raw.extend_from_slice(&tmp[..n]);
        }
    } else if let Some(length) = length {
        while body.len() < length {
            arm_read(stream, deadline)?;
            let n = read_some(stream, &mut tmp)?;
            body.extend_from_slice(&tmp[..n]);
            if body.len() > length.saturating_add(64 * 1024) {
                break;
            }
        }
        body.truncate(length);
    } else {
        loop {
            if deadline.saturating_duration_since(Instant::now()).is_zero() {
                break;
            }
            let _ = arm_read(stream, deadline);
            match stream.read(&mut tmp) {
                Ok(0) => break,
                Ok(n) => body.extend_from_slice(&tmp[..n]),
                Err(err) if err.kind() == std::io::ErrorKind::Interrupted => {}
                Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(err) if err.kind() == std::io::ErrorKind::TimedOut => break,
                Err(_) => break,
            }
        }
        close = true;
    }
    // A redirect is the answer. The token must not follow it.
    Ok(Raw {
        status,
        body: String::from_utf8_lossy(&body).into_owned(),
        keep: !close && !(300..400).contains(&status),
        retry_after,
    })
}

/// Where a chunked body has been read up to.
#[derive(Default)]
struct Chunks {
    /// The first byte of `raw` not yet decoded.
    at: usize,
}

impl Chunks {
    /// Decode the whole chunks in `raw` past the last call into `out`.
    /// True once the last chunk and its trailers are in.
    fn feed(&mut self, raw: &[u8], out: &mut Vec<u8>) -> std::io::Result<bool> {
        loop {
            let rest = &raw[self.at..];
            let Some(eol) = rest.windows(2).position(|w| w == b"\r\n") else {
                return Ok(false);
            };
            let line = String::from_utf8_lossy(&rest[..eol]);
            let digits = line.split(';').next().unwrap_or("").trim();
            let size = usize::from_str_radix(digits, 16).map_err(|_| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    format!("the pack's chunk size {digits:?} is not hex"),
                )
            })?;
            let start = eol + 2;
            if size == 0 {
                // Trailers, if any, end with an empty line.
                let tail = &rest[eol..];
                return Ok(tail.windows(4).any(|w| w == b"\r\n\r\n"));
            }
            let Some(end) = start.checked_add(size) else {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "the pack's chunk size is too big",
                ));
            };
            let Some(framed) = end.checked_add(2) else {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "the pack's chunk size is too big",
                ));
            };
            if rest.len() < framed {
                return Ok(false);
            }
            if &rest[end..framed] != b"\r\n" {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "the pack's chunk does not end where its size says",
                ));
            }
            out.extend_from_slice(&rest[start..end]);
            self.at = self.at.checked_add(framed).ok_or_else(|| {
                std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "the pack's chunk size is too big",
                )
            })?;
        }
    }
}

fn arm_read(stream: &TcpStream, deadline: Instant) -> std::io::Result<()> {
    let remain = deadline.saturating_duration_since(Instant::now());
    // The clock can run out while this thread is not in the read, after
    // the pack has already written. One short read still takes those bytes.
    let wait = if remain.is_zero() {
        Duration::from_millis(1)
    } else {
        remain
    };
    stream.set_read_timeout(Some(wait))?;
    Ok(())
}

fn read_some(stream: &mut TcpStream, tmp: &mut [u8]) -> std::io::Result<usize> {
    loop {
        match stream.read(tmp) {
            Ok(0) => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "the pack closed the socket",
                ))
            }
            Ok(n) => return Ok(n),
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => {}
            Err(err) if io_is_quiet(&err) => {
                if let Some(n) = buffered_read(stream, tmp)? {
                    return Ok(n);
                }
                return Err(pack_io(err));
            }
            Err(err) => return Err(pack_io(err)),
        }
    }
}

/// Bytes already queued on `stream`, or `None` when the socket is empty.
/// The timeout can win the race against a write that has already landed.
fn buffered_read(stream: &mut TcpStream, tmp: &mut [u8]) -> std::io::Result<Option<usize>> {
    stream.set_nonblocking(true)?;
    let read = loop {
        match stream.read(tmp) {
            Ok(0) => {
                break Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "the pack closed the socket",
                ))
            }
            Ok(n) => break Ok(Some(n)),
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => {}
            Err(err) if io_is_quiet(&err) => break Ok(None),
            Err(err) => break Err(err),
        }
    };
    let _ = stream.set_nonblocking(false);
    read
}

fn render(
    method: &str,
    host: &str,
    path: &str,
    token: Option<&str>,
    body: Option<&[u8]>,
) -> Vec<u8> {
    let deadline = current_deadline(method);
    let mut head = format!(
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: keep-alive\r\nX-Packset-Deadline: {deadline}\r\n"
    );
    if let Some(token) = token {
        head.push_str("Authorization: Bearer ");
        head.push_str(token);
        head.push_str("\r\n");
    }
    let mut out = Vec::new();
    if let Some(body) = body {
        head.push_str("Content-Type: application/json\r\n");
        head.push_str(&format!("Content-Length: {}\r\n\r\n", body.len()));
        out.extend(head.into_bytes());
        out.extend_from_slice(body);
    } else {
        head.push_str("\r\n");
        out.extend(head.into_bytes());
    }
    out
}

struct Wire<'a> {
    method: &'a str,
    path: &'a str,
    query: &'a [(&'a str, &'a str)],
    body: Option<&'a [u8]>,
    token: Option<&'a str>,
}

enum Gate {
    /// The proof held. The call may carry the token.
    Send,
    /// The listener did not ask for the token.
    Bare,
    /// The writer is busy. The call is not sent.
    Busy(Raw),
}

impl PacksetClient {
    pub fn new(base: impl Into<String>) -> Self {
        let mut base = base.into();
        while base.ends_with('/') {
            base.pop();
        }
        let origin = Url::parse(&base).unwrap_or_else(|_| Url::parse("http://127.0.0.1/").unwrap());
        let addr = Url::parse(&base).ok().as_ref().and_then(pin);
        Self {
            base,
            origin,
            addr,
            workspace: None,
            token: Mutex::new(load_token()),
        }
    }

    /// The writer the seat talks to. `PACKSET_URL=off` is no pack.
    pub fn from_env() -> Result<Self, Error> {
        packset_client::load_seat_env();
        let url = std::env::var("PACKSET_URL")
            .or_else(|_| std::env::var("INSIDE_MEMORY_URL"))
            .ok()
            .filter(|url| !url.is_empty());
        match url {
            Some(url) if url == "off" => Err(Error::NoUrl),
            Some(url) => Ok(Self::new(url)),
            None => Ok(Self::new(format!(
                "http://127.0.0.1:{}",
                packset_client::default_port()
            ))),
        }
    }

    #[must_use]
    pub fn with_workspace(mut self, workspace: impl Into<String>) -> Self {
        let workspace = workspace.into();
        self.workspace = (!workspace.is_empty()).then_some(workspace);
        self
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    /// Whether this seat has a token to show. The token itself stays here.
    #[must_use]
    pub(crate) fn has_token(&self) -> bool {
        load_token().is_some()
    }

    /// Whether a call may carry the token: the seat has one, and another
    /// user does not hold the loopback port.
    #[must_use]
    pub(crate) fn may_carry(&self) -> bool {
        load_token().is_some() && !foreign(&self.base)
    }

    /// Whether the last answer this thread read from this writer carried
    /// the token. A closed socket does not keep this for the next call:
    /// that call proves again.
    #[must_use]
    pub(crate) fn carried(&self) -> bool {
        let Some(addr) = self.addr else {
            return false;
        };
        CARRIED.with(|by_addr| by_addr.borrow().get(&addr).copied().unwrap_or(false))
    }

    pub fn workspace(&self) -> String {
        if let Some(workspace) = &self.workspace {
            return workspace.clone();
        }
        if let Ok(workspace) = std::env::var("PACKSET_WORKSPACE") {
            if !workspace.is_empty() {
                return workspace;
            }
        }
        let cwd = std::env::var("HOSTPACK_WORKSPACE")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(std::path::PathBuf::from)
            .or_else(|| crate::process_cwd().ok())
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        let abs = cwd.canonicalize().unwrap_or(cwd);
        let shown = abs.to_string_lossy().into_owned();
        if let Ok(answer) = self.roundtrip(
            "GET",
            "/v1/identity",
            &[("cwd", shown.as_str())],
            None,
            true,
            STATUS_BUDGET,
        ) {
            if answer.status == 200 {
                if let Ok(val) = serde_json::from_str::<Value>(&answer.body) {
                    if let Some(ws) = val.get("workspace").and_then(|v| v.as_str()) {
                        if !ws.is_empty() {
                            return ws.to_string();
                        }
                    }
                }
            }
        }
        format!("dir:{}", abs.display())
    }

    /// One call. `bearer` asks to carry the token; it is left off when
    /// the proof does not hold or another user owns the port. A 3xx is
    /// returned as the answer and not followed. A 503 waits `Retry-After`
    /// once and is sent again with the same deadline. A second 503, or a
    /// deadline that has passed, is the JSON `error` field and stops.
    /// A search, a recall, or a remember, while [`BusyRetry`] or
    /// [`RememberRetry`] is held, asks again while the answer is busy.
    /// The pause grows, and a `Retry-After` or a JSON `retry_ms` is used
    /// when it is longer. The sum stops at [`crate::search_busy_wait`].
    /// A 503 whose JSON says the pack is starting is returned as that
    /// state, and is not read as a busy queue.
    pub(crate) fn roundtrip(
        &self,
        method: &str,
        path: &str,
        query: &[(&str, &str)],
        body: Option<&[u8]>,
        bearer: bool,
        timeout: Duration,
    ) -> Result<Answer, Error> {
        // A write changes what a listing would say: the memo this process
        // keeps and the gate's freshness mark both go.
        if method != "GET" {
            crate::forget_atom_listings();
            crate::forget_gate_fresh();
            forget_kept_answers();
        }
        let memo_key = answer_memo_key(method, path, query, bearer);
        if let Some(answer) = memo_key.as_deref().and_then(kept_answer) {
            return Ok(answer);
        }
        let Some(addr) = self.addr else {
            return Err(Error::Bad(format!(
                "{} is not a socket this seat can pin",
                self.base
            )));
        };
        let token = load_token();
        *self.token.lock().unwrap_or_else(|p| p.into_inner()) = token.clone();
        let allow = bearer && token.is_some() && !foreign(&self.base);
        if crate::tool_bound::armed() {
            crate::tool_bound::note("packsetd");
        }
        let budget = tightened(method, timeout);
        let _held = HeldDeadline::enter(budget);
        let _clock = PackClock::enter(budget);
        let call = Wire {
            method,
            path,
            query,
            body,
            token: token.as_deref(),
        };
        // One memory call per seat. Another caller queues or falls back
        // instead of opening a second socket.
        let _flight = if let Some(kind) = memory_flight(method, path) {
            match crate::try_memory_flight(kind) {
                Some(guard) => Some(guard),
                None => {
                    return Err(Error::Unavailable(
                        "pack busy, another memory call is in flight".into(),
                    ));
                }
            }
        } else {
            None
        };
        let _retries = CallRetryBudget::enter();
        let answer = self.exchange_resilient(addr, &call, allow, budget)?;
        let answer = match answer.status {
            408 => return Err(degrade(&answer.body, method, true)),
            503 if crate::pack_warming(&answer.body) => answer,
            503 if crate::response_is_starting(Some(503), &answer.body) => {
                return Err(crate::starting_transport_error());
            }
            status
                if memory_busy_retry(method, path)
                    && !crate::response_is_starting(Some(status), &answer.body)
                    && !crate::pack_warming(&answer.body)
                    && crate::response_is_busy(status, &answer.body) =>
            {
                if crate::search_busy_wait().is_zero() {
                    return Err(crate::reported_busy_error());
                }
                self.ask_until_free(addr, &call, allow, budget, answer)?
            }
            503 => match answer
                .retry_after
                .filter(|wait| !deadline_passed() && retry_room(*wait))
            {
                Some(wait) => {
                    let jitter = capped_jitter(wait);
                    std::thread::sleep(wait.saturating_add(jitter));
                    if deadline_passed() {
                        return Err(degrade(&answer.body, method, true));
                    }
                    self.exchange_resilient(addr, &call, allow, budget)?
                }
                None => return Err(degrade(&answer.body, method, deadline_passed())),
            },
            _ => answer,
        };
        if answer.status == 408 {
            return Err(degrade(&answer.body, method, true));
        }
        if answer.status == 503 && !crate::pack_warming(&answer.body) {
            return Err(degrade(&answer.body, method, false));
        }
        if deadline_passed() && !(200..300).contains(&answer.status) {
            return Err(degrade(&answer.body, method, true));
        }
        if let Some(key) = &memo_key {
            if (200..300).contains(&answer.status) {
                keep_answer(key.clone(), &answer);
            }
        }
        Ok(answer)
    }

    /// Ask `call` again while the writer reports busy. The pause grows, and
    /// a `Retry-After` or a JSON `retry_ms` is used when it is longer. It
    /// stops at [`busy_room`]. A later answer that is not busy, including a
    /// load, is returned for the caller to read. Running out of room is a
    /// reported busy error, so search can say it used words.
    fn ask_until_free(
        &self,
        addr: SocketAddr,
        call: &Wire<'_>,
        allow: bool,
        timeout: Duration,
        mut latest: Answer,
    ) -> Result<Answer, Error> {
        let mut wait = SEARCH_BUSY_FIRST;
        loop {
            let hinted = match retry_hint(&latest) {
                Some(hint) if hint > wait => hint,
                _ => wait,
            };
            let room = busy_room();
            if room < Duration::from_millis(20) {
                return Err(crate::reported_busy_error());
            }
            // A hint longer than the bound used to give up at once, so
            // `LJOS_SEARCH_BUSY_WAIT` never elapsed. Remember keeps the
            // growing pause and stays inside the bound. Search still stops,
            // which is the one `Retry-After` a sitting also keeps.
            let pause = if hinted <= room {
                hinted
            } else if remember_retry_held() {
                wait.min(room)
            } else {
                return Err(crate::reported_busy_error());
            };
            std::thread::sleep(pause);
            if deadline_passed() {
                return Err(crate::reported_busy_error());
            }
            let next = self.exchange_resilient(addr, call, allow, timeout)?;
            if crate::response_is_starting(Some(next.status), &next.body) {
                return Err(crate::starting_transport_error());
            }
            if crate::pack_warming(&next.body) || !crate::response_is_busy(next.status, &next.body)
            {
                return Ok(next);
            }
            latest = next;
            wait = wait.saturating_mul(3).min(SEARCH_BUSY_CAP);
        }
    }

    fn exchange(
        &self,
        addr: SocketAddr,
        call: &Wire<'_>,
        allow: bool,
        timeout: Duration,
    ) -> Result<Answer, AttemptErr> {
        // The proof and the call share this budget. A nested guard keeps
        // the command's earlier deadline, so a hook stays under 2s and an
        // interactive command under 5s across every socket of the call.
        // A restart does not start the budget over.
        let _budget = PackClock::enter(timeout);
        let mut live = SlotLease::checkout(addr);
        // One dead socket is not a down writer. packsetd restarts on the
        // same port, and the next bytes on the old socket fail. Open a new
        // one and send the call again, inside the same budget.
        let mut revived = false;
        loop {
            let tag = token_tag(call.token);
            if live.token_tag != tag {
                live.stream = None;
                live.proven = false;
                live.token_tag = tag;
            }
            let carried = if allow {
                match self
                    .gate(&mut live, addr, timeout)
                    .map_err(|err| AttemptErr {
                        err,
                        bytes_sent: false,
                    })? {
                    Gate::Bare => None,
                    Gate::Send => call.token,
                    Gate::Busy(raw) => {
                        note_carried(addr, false);
                        live.proven = false;
                        return Ok(Answer {
                            status: raw.status,
                            body: raw.body,
                            trusted: false,
                            retry_after: raw.retry_after,
                        });
                    }
                }
            } else {
                None
            };
            if live.stream.is_none() {
                match connect(addr, timeout) {
                    Ok(stream) => live.stream = Some(stream),
                    Err(err) => {
                        live.proven = false;
                        invalidate_proof(addr);
                        note_carried(addr, false);
                        return Err(AttemptErr {
                            err: Error::Io(err),
                            bytes_sent: false,
                        });
                    }
                }
                // The probes ran on sockets the writer closed. This socket is
                // the one the token rides, the third step of the same proof,
                // not a later call.
                live.proven = false;
            }
            let had = live.stream.is_some();
            let raw = match send(
                &mut live,
                &self.origin,
                &Wire {
                    token: carried,
                    ..*call
                },
                timeout,
            ) {
                Ok(raw) => raw,
                Err(sent) => {
                    let stale = had && !revived && !io_is_quiet(&sent.io) && sent.unsent;
                    live.stream = None;
                    live.proven = false;
                    invalidate_proof(addr);
                    note_carried(addr, false);
                    if stale {
                        revived = true;
                        continue;
                    }
                    let io = if !sent.unsent && is_write(call.method) {
                        post_wire_io(sent.io)
                    } else {
                        sent.io
                    };
                    return Err(AttemptErr {
                        err: Error::Io(io),
                        bytes_sent: !sent.unsent,
                    });
                }
            };
            circuit_record_success(addr);
            let trusted = carried.is_some();
            if trusted && matches!(raw.status, 401 | 403) {
                invalidate_proof(addr);
            }
            note_carried(addr, trusted);
            if trusted && live.stream.is_some() {
                live.proven = true;
            } else if live.stream.is_none() {
                live.proven = false;
            }
            return Ok(Answer {
                status: raw.status,
                body: raw.body,
                trusted,
                retry_after: raw.retry_after,
            });
        }
    }

    /// [`exchange`] again while a loopback connect is refused or would
    /// block, inside the command's retry budget. A request that has put any
    /// byte on the wire is not sent again. A connect that failed is one
    /// circuit failure, recorded once the retries stop.
    fn exchange_resilient(
        &self,
        addr: SocketAddr,
        call: &Wire<'_>,
        allow: bool,
        timeout: Duration,
    ) -> Result<Answer, Error> {
        let _retry = TransientRetry::enter();
        let outer = clock_deadline();
        let mut pause = TRANSIENT_FIRST;
        loop {
            PENDING_CONNECT_FAILURE.with(|cell| cell.set(None));
            let attempt_started = Instant::now();
            match self.exchange(addr, call, allow, timeout) {
                Ok(answer) => return Ok(answer),
                Err(attempt) => {
                    let room = error_io(&attempt.err).and_then(|io| {
                        if !retry_permitted(addr, attempt.bytes_sent, io) {
                            return None;
                        }
                        charge_retry(attempt_started.elapsed());
                        transient_room(outer)
                    });
                    let Some(room) = room else {
                        return Err(finish_attempt(addr, attempt));
                    };
                    if pause >= room {
                        return Err(finish_attempt(addr, attempt));
                    }
                    let jitter = retry_jitter().min(room.saturating_sub(pause) / 2);
                    let wait = pause.saturating_add(jitter).min(room);
                    std::thread::sleep(wait);
                    charge_retry(wait);
                    pause = pause.saturating_mul(2).min(TRANSIENT_CAP);
                }
            }
        }
    }

    /// Two refusals on this socket, then the call may carry the token.
    /// A busy writer (503) is returned as that answer; the call is not sent.
    fn gate(&self, live: &mut Slot, addr: SocketAddr, timeout: Duration) -> Result<Gate, Error> {
        if live.proven && live.stream.is_some() {
            return Ok(Gate::Send);
        }
        if proof_cached(addr, live.token_tag) {
            return Ok(Gate::Send);
        }
        live.proven = false;
        let (Some(id), Some(bogus)) = (nonce(), nonce()) else {
            return Err(Error::Io(std::io::Error::other(
                "no randomness for the pack proof",
            )));
        };
        let workspace = self.proof_workspace();
        let path = format!("/v1/atoms/{}", &id[..32]);
        let query = [("workspace", workspace.as_str())];
        let mut stage = 0u8;
        let mut restarts = 0u8;
        loop {
            if live.stream.is_none() {
                live.stream = Some(connect(addr, timeout).map_err(|err| {
                    invalidate_proof(addr);
                    Error::Io(err)
                })?);
                live.proven = false;
            }
            let shown = if stage == 0 {
                None
            } else {
                Some(bogus.as_str())
            };
            let raw = match send(
                live,
                &self.origin,
                &Wire {
                    method: "GET",
                    path: &path,
                    query: &query,
                    body: None,
                    token: shown,
                },
                timeout,
            ) {
                Ok(raw) => raw,
                Err(sent) => {
                    live.stream = None;
                    live.proven = false;
                    invalidate_proof(addr);
                    // A silent writer is the answer. Another socket would
                    // wait the budget out again, and three of those is a
                    // minute and a half. A closed socket may be tried
                    // again, inside the same deadline.
                    if io_is_quiet(&sent.io) {
                        return Err(Error::Io(sent.io));
                    }
                    restarts += 1;
                    let spent = clock_deadline().is_some_and(|deadline| Instant::now() >= deadline);
                    if spent || restarts > 2 {
                        return Err(Error::Io(sent.io));
                    }
                    stage = 0;
                    continue;
                }
            };
            circuit_record_success(addr);
            // A shed or a passed deadline is the answer. The call is not sent.
            if raw.status == 503 || raw.status == 408 {
                return Ok(Gate::Busy(raw));
            }
            if raw.status != 401 {
                invalidate_proof(addr);
                return Ok(Gate::Bare);
            }
            if stage == 0 {
                stage = 1;
                continue;
            }
            record_proof(addr, live.token_tag);
            return Ok(Gate::Send);
        }
    }

    fn proof_workspace(&self) -> String {
        if let Some(workspace) = &self.workspace {
            return workspace.clone();
        }
        std::env::var("PACKSET_WORKSPACE")
            .ok()
            .filter(|w| !w.is_empty())
            .unwrap_or_else(|| "seat".to_string())
    }

    /// [`Self::roundtrip`] with the token when the proof holds.
    fn tried(
        &self,
        method: &str,
        path: &str,
        query: &[(&str, &str)],
        body: Option<&[u8]>,
        timeout: Duration,
    ) -> Result<Answer, Error> {
        self.roundtrip(method, path, query, body, true, timeout)
    }

    fn json_ok<T: DeserializeOwned>(&self, path: &str, answer: Answer) -> Result<T, Error> {
        if !(200..300).contains(&answer.status) {
            return Err(refused(
                &format!("{}{path}", self.base),
                answer.status,
                &answer.body,
            ));
        }
        serde_json::from_str(&answer.body).map_err(Error::from)
    }

    /// The `line` field of `GET /stats`: `ok`, or `busy, retrying` when
    /// the writer is shedding. One try, so doctor does not spend the
    /// read budget on a writer that has no `/stats`. `None` when the
    /// writer does not answer, or the body has no line.
    #[must_use]
    pub fn admission_line(&self) -> Option<String> {
        let timeout =
            Duration::from_millis(300).min(clock_left().unwrap_or(Duration::from_secs(1)));
        let answer = self
            .exchange_direct("GET", "/stats", &[], None, true, timeout)
            .ok()?;
        if answer.status == 503 {
            return Some("busy, retrying".to_string());
        }
        if !(200..300).contains(&answer.status) {
            return None;
        }
        let value: Value = serde_json::from_str(&answer.body).ok()?;
        value
            .get("line")
            .and_then(Value::as_str)
            .filter(|line| !line.is_empty())
            .map(str::to_string)
    }

    /// One exchange, with the deadline header and no retry. `/stats` uses
    /// this so a busy writer is one answer, not a wait.
    fn exchange_direct(
        &self,
        method: &str,
        path: &str,
        query: &[(&str, &str)],
        body: Option<&[u8]>,
        bearer: bool,
        timeout: Duration,
    ) -> Result<Answer, Error> {
        let Some(addr) = self.addr else {
            return Err(Error::Bad(format!(
                "{} is not a socket this seat can pin",
                self.base
            )));
        };
        let token = load_token();
        let allow = bearer && token.is_some() && !foreign(&self.base);
        if crate::tool_bound::armed() {
            crate::tool_bound::note("packsetd");
        }
        let budget = admission_retry_budget(method, timeout);
        let _held = HeldDeadline::enter(budget);
        self.exchange(
            addr,
            &Wire {
                method,
                path,
                query,
                body,
                token: token.as_deref(),
            },
            allow,
            timeout,
        )
        .map_err(|attempt| attempt.err)
    }

    pub fn health(&self) -> Result<String, Error> {
        let answer = self.tried("GET", "/health", &[], None, HEALTH_BUDGET)?;
        if !(200..300).contains(&answer.status) && !crate::pack_warming(&answer.body) {
            return Err(refused(
                &format!("{}/health", self.base),
                answer.status,
                &answer.body,
            ));
        }
        Ok(answer.body)
    }

    pub fn status(&self, workspace: Option<&str>) -> Result<Value, Error> {
        let query: Vec<(&str, &str)> = workspace
            .map(|workspace| vec![("workspace", workspace)])
            .unwrap_or_default();
        let answer = self.tried("GET", "/v1/status", &query, None, STATUS_BUDGET)?;
        self.json_ok("/v1/status", answer)
    }

    pub fn post_atom(&self, atom: &Value) -> Result<Value, Error> {
        let bytes = serde_json::to_vec(atom)?;
        // Remember's busy bound is the env, which may be longer than the
        // three-second floor. Other posts keep that floor.
        let timeout = if remember_retry_held() {
            super::remember_post_budget()
        } else {
            super::REMEMBER_BUDGET
        };
        let answer = self.tried("POST", "/v1/atoms", &[], Some(&bytes), timeout)?;
        self.json_ok("/v1/atoms", answer)
    }

    pub fn delete_atom(
        &self,
        workspace: &str,
        id: &str,
        why: Option<&str>,
    ) -> Result<Value, Error> {
        let mut body = serde_json::json!({"workspace": workspace, "id": id});
        if let Some(accession) = why {
            body["why"] = Value::String(accession.to_string());
        }
        let bytes = serde_json::to_vec(&body)?;
        let answer = self.tried(
            "POST",
            "/v1/atoms/delete",
            &[],
            Some(&bytes),
            super::REMEMBER_BUDGET,
        )?;
        if answer.status == 404 {
            return Err(Error::Bad(format!("no atom {id}")));
        }
        self.json_ok("/v1/atoms/delete", answer)
    }

    pub fn atoms_of_kind(&self, workspace: &str, kind: &str) -> Result<Vec<Value>, Error> {
        let answer = self.tried(
            "GET",
            "/v1/atoms",
            &[("workspace", workspace), ("kind", kind)],
            None,
            super::SEARCH_PACK_BUDGET,
        )?;
        let body: Value = self.json_ok("/v1/atoms", answer)?;
        Ok(body
            .get("atoms")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default())
    }

    pub fn atoms_in_set(&self, workspace: &str, set: &str) -> Result<Vec<Value>, Error> {
        let answer = self.tried(
            "GET",
            "/v1/pack",
            &[("workspace", workspace), ("set", set)],
            None,
            super::SEARCH_PACK_BUDGET,
        )?;
        let body: Value = self.json_ok("/v1/pack", answer)?;
        Ok(body
            .get("atoms")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default())
    }

    pub fn sweep(&self, workspace: &str) -> Result<Value, Error> {
        let bytes = serde_json::to_vec(&serde_json::json!({"workspace": workspace}))?;
        let answer = self.tried(
            "POST",
            "/v1/sweep",
            &[],
            Some(&bytes),
            super::REMEMBER_BUDGET,
        )?;
        self.json_ok("/v1/sweep", answer)
    }

    pub fn grade(&self, workspace: &str, id: &str, recalled: bool) -> Result<Value, Error> {
        let bytes = serde_json::to_vec(&serde_json::json!({
            "workspace": workspace,
            "id": id,
            "recalled": recalled,
        }))?;
        let answer = self.tried(
            "POST",
            "/v1/grade",
            &[],
            Some(&bytes),
            super::REMEMBER_BUDGET,
        )?;
        self.json_ok("/v1/grade", answer)
    }

    /// Merge `fields` into one current atom, under its id.
    pub fn update_atom(&self, workspace: &str, id: &str, fields: &Value) -> Result<Value, Error> {
        let bytes = serde_json::to_vec(&serde_json::json!({
            "workspace": workspace,
            "id": id,
            "fields": fields,
        }))?;
        let answer = self.tried(
            "POST",
            "/v1/atoms/update",
            &[],
            Some(&bytes),
            super::REMEMBER_BUDGET,
        )?;
        self.json_ok("/v1/atoms/update", answer)
    }

    pub fn activate_as(
        &self,
        workspace: &str,
        q: &str,
        limit: u32,
        fire: bool,
        lens: Option<&str>,
    ) -> Result<Value, Error> {
        self.activate_as_mode(workspace, q, limit, fire, lens, None)
    }

    pub fn activate_as_mode(
        &self,
        workspace: &str,
        q: &str,
        limit: u32,
        fire: bool,
        lens: Option<&str>,
        mode: Option<&str>,
    ) -> Result<Value, Error> {
        let limit = limit.to_string();
        let fire = if fire { "1" } else { "0" };
        let mut query = vec![
            ("workspace", workspace),
            ("q", q),
            ("limit", limit.as_str()),
            ("fire", fire),
        ];
        if let Some(name) = lens.filter(|n| !n.trim().is_empty()) {
            query.push(("as", name));
        }
        if let Some(m) = mode.filter(|m| !m.trim().is_empty()) {
            query.push(("mode", m));
        }
        let answer = self.tried(
            "GET",
            "/v1/activate",
            &query,
            None,
            super::SEARCH_PACK_BUDGET,
        )?;
        self.json_ok("/v1/activate", answer)
    }

    pub fn hubs(&self, workspace: &str, limit: usize) -> Result<Value, Error> {
        let limit = limit.to_string();
        let answer = self.tried(
            "GET",
            "/v1/hubs",
            &[("workspace", workspace), ("limit", limit.as_str())],
            None,
            super::SEARCH_PACK_BUDGET,
        )?;
        self.json_ok("/v1/hubs", answer)
    }

    pub fn consolidate(&self, workspace: &str, apply: bool) -> Result<Value, Error> {
        let bytes =
            serde_json::to_vec(&serde_json::json!({"workspace": workspace, "apply": apply}))?;
        let answer = self.tried(
            "POST",
            "/v1/consolidate",
            &[],
            Some(&bytes),
            super::REMEMBER_BUDGET,
        )?;
        self.json_ok("/v1/consolidate", answer)
    }

    pub fn search_opts(
        &self,
        workspace: &str,
        q: &str,
        limit: u32,
        as_of: Option<&str>,
        rerank: bool,
    ) -> Result<Vec<Hit>, Error> {
        Ok(self.search_fetched(workspace, q, limit, as_of, rerank)?.0)
    }

    pub(crate) fn search_fetched(
        &self,
        workspace: &str,
        q: &str,
        limit: u32,
        as_of: Option<&str>,
        rerank: bool,
    ) -> Result<(Vec<Hit>, bool), Error> {
        let limit_s = limit.to_string();
        let mut query = vec![
            ("workspace", workspace),
            ("q", q),
            ("limit", limit_s.as_str()),
        ];
        if let Some(at) = as_of {
            query.push(("as_of", at));
        }
        if rerank {
            query.push(("rerank", "1"));
        }
        // A rerank outside a clock, a hook, or an MCP call may load the
        // model, so it gets a minute. A sitting clock and an MCP read stay
        // near one second, unless the seat raised the tool bound and the
        // pack timeout. Any other search is the short search budget.
        let timeout = if rerank
            && !clock_armed()
            && std::env::var_os("LJOS_IN_HOOK").is_none()
            && !crate::tool_bound::armed()
        {
            Duration::from_secs(60)
        } else if crate::tool_bound::armed() {
            mcp_read_cap()
        } else {
            super::SEARCH_PACK_BUDGET
        };
        let answer = self.tried("GET", "/v1/search", &query, None, timeout)?;
        let trusted = answer.trusted;
        let body: Value = self.json_ok("/v1/search", answer)?;
        let hits = body.get("hits").cloned().unwrap_or(Value::Array(vec![]));
        Ok((serde_json::from_value(hits)?, trusted))
    }

    pub fn fire(&self, workspace: &str, ids: &[String]) -> Result<Value, Error> {
        let bytes = serde_json::to_vec(&serde_json::json!({
            "workspace": workspace,
            "ids": ids,
            "as": "",
        }))?;
        let answer = self.tried(
            "POST",
            "/v1/fire",
            &[],
            Some(&bytes),
            super::REMEMBER_BUDGET,
        )?;
        self.json_ok("/v1/fire", answer)
    }
}

fn refused(url: &str, code: u16, body: &str) -> Error {
    let reason = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v.get("error").and_then(|r| r.as_str()).map(str::to_string))
        .unwrap_or_else(|| body.to_string());
    let reason = reason.trim();
    if code == 401 {
        // A token mismatch will not clear on the next send. `packset ensure`
        // leaves a writer that is already listening, so the line names the
        // command that starts this home's writer, or a port of its own.
        return Error::Bad(format!(
            "the writer at {url} refused this seat's token, so {}.",
            crate::WRITER_PORT_FIX
        ));
    }
    if reason.is_empty() {
        Error::Bad(format!("{url}: status code {code}"))
    } else {
        Error::Bad(format!("{url}: {code}: {reason}"))
    }
}

const TRANSIENT_FIRST: Duration = Duration::from_millis(50);
const TRANSIENT_CAP: Duration = Duration::from_millis(400);
const TRANSIENT_WINDOW: Duration = Duration::from_secs(2);
const TRANSIENT_HEADROOM: Duration = Duration::from_millis(220);

thread_local! {
    static CALL_RETRY: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static CALL_RETRY_SPENT: std::cell::Cell<Duration> = const { std::cell::Cell::new(Duration::ZERO) };
    static NO_TRANSIENT: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static TRANSIENT_DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    static PENDING_CONNECT_FAILURE: std::cell::Cell<Option<std::io::ErrorKind>> =
        const { std::cell::Cell::new(None) };
}

/// One retry budget for every pack call of this command. It is spent by
/// failed attempts and the pauses between them, not by calls that
/// answered. A nested enter keeps the budget the outer call started.
pub struct CallRetryBudget {
    _thread: std::marker::PhantomData<*const ()>,
}

pub struct CallRetryGuard {
    _thread: std::marker::PhantomData<*const ()>,
}

impl CallRetryBudget {
    #[must_use]
    pub fn enter() -> CallRetryGuard {
        CALL_RETRY.with(|cell| {
            if cell.get() == 0 {
                CALL_RETRY_SPENT.with(|spent| spent.set(Duration::ZERO));
            }
            cell.set(cell.get().saturating_add(1));
        });
        CallRetryGuard {
            _thread: std::marker::PhantomData,
        }
    }

    fn held() -> bool {
        CALL_RETRY.with(std::cell::Cell::get) > 0
    }
}

impl Drop for CallRetryGuard {
    fn drop(&mut self) {
        CALL_RETRY.with(|cell| {
            let next = cell.get().saturating_sub(1);
            cell.set(next);
            if next == 0 {
                CALL_RETRY_SPENT.with(|spent| spent.set(Duration::ZERO));
            }
        });
    }
}

/// A probe that must not retry a refused loopback connect.
pub struct NoTransientRetry {
    _thread: std::marker::PhantomData<*const ()>,
}

pub struct NoTransientGuard {
    _thread: std::marker::PhantomData<*const ()>,
}

impl NoTransientRetry {
    #[must_use]
    pub fn enter() -> NoTransientGuard {
        NO_TRANSIENT.with(|cell| cell.set(cell.get().saturating_add(1)));
        NoTransientGuard {
            _thread: std::marker::PhantomData,
        }
    }
}

impl Drop for NoTransientGuard {
    fn drop(&mut self) {
        NO_TRANSIENT.with(|cell| cell.set(cell.get().saturating_sub(1)));
    }
}

struct TransientRetry;

struct TransientGuard;

impl TransientRetry {
    fn enter() -> TransientGuard {
        TRANSIENT_DEPTH.with(|cell| cell.set(cell.get().saturating_add(1)));
        TransientGuard
    }
}

impl Drop for TransientGuard {
    fn drop(&mut self) {
        TRANSIENT_DEPTH.with(|cell| cell.set(cell.get().saturating_sub(1)));
    }
}

fn in_transient_retry() -> bool {
    TRANSIENT_DEPTH.with(std::cell::Cell::get) > 0
}

/// One exchange that failed, and whether any request byte left.
struct AttemptErr {
    err: Error,
    bytes_sent: bool,
}

/// Marks an `io::Error` whose write has already left this process.
/// A later `with_writer` must not start the writer and send it again.
#[derive(Debug)]
struct PostWireIo(std::io::Error);

impl std::fmt::Display for PostWireIo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for PostWireIo {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        std::error::Error::source(&self.0)
    }
}

fn post_wire_io(err: std::io::Error) -> std::io::Error {
    let kind = err.kind();
    std::io::Error::new(kind, PostWireIo(err))
}

/// Whether `err` is a write that already left this process.
#[must_use]
pub(crate) fn write_bytes_sent(err: &anyhow::Error) -> bool {
    err.chain().any(|cause| {
        cause.downcast_ref::<PostWireIo>().is_some()
            || cause
                .downcast_ref::<std::io::Error>()
                .is_some_and(|io| io.get_ref().is_some_and(|inner| inner.is::<PostWireIo>()))
    })
}

fn error_io(err: &Error) -> Option<&std::io::Error> {
    match err {
        Error::Io(io) => Some(io),
        _ => None,
    }
}

/// A timeout is not transient: the quiet pack, a spent side budget and a
/// dropped SYN all report one, and each has already waited its wait.
fn is_transient_io(addr: SocketAddr, err: &std::io::Error) -> bool {
    addr.ip().is_loopback()
        && matches!(
            err.kind(),
            std::io::ErrorKind::ConnectionRefused | std::io::ErrorKind::WouldBlock
        )
        && !is_circuit_open(err)
}

fn retry_permitted(addr: SocketAddr, bytes_sent: bool, io: &std::io::Error) -> bool {
    if !CallRetryBudget::held() || NO_TRANSIENT.with(std::cell::Cell::get) > 0 {
        return false;
    }
    if std::env::var_os("LJOS_IN_HOOK").is_some() {
        return false;
    }
    if bytes_sent {
        return false;
    }
    is_transient_io(addr, io)
}

fn charge_retry(spent: Duration) {
    CALL_RETRY_SPENT.with(|cell| cell.set(cell.get().saturating_add(spent)));
}

fn retry_jitter() -> Duration {
    #[cfg(test)]
    if let Some(set) = RETRY_JITTER.with(std::cell::Cell::get) {
        return set;
    }
    Duration::from_millis((std::process::id() as u64).wrapping_mul(17) % 80)
}

/// Jitter kept to half the room left after `wait`, so a `Retry-After`
/// plus jitter still finishes inside the frozen deadline.
fn capped_jitter(wait: Duration) -> Duration {
    let raw = retry_jitter();
    let Some(left) = held_remaining() else {
        return raw;
    };
    raw.min(left.saturating_sub(wait) / 2)
}

fn transient_room(outer: Option<Instant>) -> Option<Duration> {
    let spent = CALL_RETRY_SPENT.with(std::cell::Cell::get);
    if spent >= TRANSIENT_WINDOW {
        return None;
    }
    let mut room = TRANSIENT_WINDOW.saturating_sub(spent);
    if let Some(left) = crate::tool_bound::remaining() {
        room = room.min(left);
    }
    if let Some(left) = crate::wall_left() {
        room = room.min(left.saturating_sub(TRANSIENT_HEADROOM));
    }
    if let Some(ms) = super::side_remaining_ms() {
        room = room.min(Duration::from_millis(ms));
    }
    if let Some(outer) = outer {
        let left = outer
            .saturating_duration_since(Instant::now())
            .saturating_sub(TRANSIENT_HEADROOM);
        if left.is_zero() {
            return None;
        }
        room = room.min(left);
    }
    if let Some(left) = held_remaining() {
        let left = left.saturating_sub(TRANSIENT_HEADROOM);
        if left.is_zero() {
            return None;
        }
        room = room.min(left);
    }
    if let Some(left) = command_remaining() {
        let left = left.saturating_sub(TRANSIENT_HEADROOM);
        if left.is_zero() {
            return None;
        }
        room = room.min(left);
    }
    Some(room).filter(|left| !left.is_zero())
}

/// Only a connect that failed in the last attempt counts toward the
/// circuit. A read the pack accepted and left silent is `WouldBlock` on
/// Linux and `TimedOut` on macOS, and neither is a connect failure.
fn finish_attempt(addr: SocketAddr, attempt: AttemptErr) -> Error {
    if let Some(kind) = PENDING_CONNECT_FAILURE.with(std::cell::Cell::take) {
        circuit_record_failure(addr, &std::io::Error::from(kind));
    }
    attempt.err
}

fn unsent(io: std::io::Error) -> SendErr {
    SendErr { io, unsent: true }
}

fn send(live: &mut Slot, origin: &Url, call: &Wire<'_>, timeout: Duration) -> Result<Raw, SendErr> {
    crate::admit::note_list_pack_call();
    if pack_quiet() {
        return Err(unsent(quiet_io()));
    }
    if side_budget_spent() {
        return Err(unsent(budget_spent()));
    }
    let was_spent = clock_already_spent();
    let started = Instant::now();
    let result = send_once(live, origin, call, timeout);
    // An answer is not charged. A read that ends without one means the
    // pack accepted and stayed silent. This command asks health, status
    // and search. The first silent read spends its request timeout, and
    // the later ones return at once instead of waiting that timeout again.
    if let Err(err) = &result {
        if io_is_quiet(&err.io) && !was_spent {
            mark_pack_quiet();
            note_pack_timeout();
        }
        super::charge_side_wait(started.elapsed());
    }
    result
}

fn send_once(
    live: &mut Slot,
    origin: &Url,
    call: &Wire<'_>,
    timeout: Duration,
) -> Result<Raw, SendErr> {
    let stream = live.stream.as_mut().ok_or_else(|| {
        unsent(std::io::Error::new(
            std::io::ErrorKind::NotConnected,
            "no pack socket",
        ))
    })?;
    let wait = bounded_wait(timeout, false).map_err(unsent)?;
    let deadline = Instant::now() + wait;
    stream.set_read_timeout(Some(wait)).map_err(unsent)?;
    stream.set_write_timeout(Some(wait)).map_err(unsent)?;
    let bytes = render(
        call.method,
        &host_header(origin),
        &target(call.path, call.query),
        call.token,
        call.body,
    );
    if let Err(err) = write_all(stream, &bytes) {
        live.stream = None;
        live.proven = false;
        return Err(err);
    }
    // Mail, the lean listing, search, status, health and the other pack
    // calls all read the answer here.
    match read_response(stream, deadline) {
        Ok(raw) => {
            if !raw.keep {
                live.stream = None;
                live.proven = false;
            }
            Ok(raw)
        }
        Err(err) => {
            live.stream = None;
            live.proven = false;
            Err(SendErr {
                io: err,
                unsent: false,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::{foreign, refused, OwnerOnce, TABLE_READS};

    fn reads() -> usize {
        TABLE_READS.with(std::cell::Cell::get)
    }

    /// A Darwin drop of a SYN to a held loopback port is a refusal, so the
    /// pack reads as down. A timeout to any other address, and a timeout
    /// that was not that drop, stays busy.
    #[test]
    fn a_loopback_timeout_is_a_refused_connect_and_a_remote_one_stays_busy() {
        let _env_read = crate::test_env_read_lock();
        let _g = crate::tests::env_guard();
        // SAFETY: under the lock every environment-reading test takes,
        // which puts the environment back when it drops. Packs off so
        // classifying a timeout does not open a socket.
        unsafe { std::env::set_var("PACKSET_URL", "off") };
        let loopback = std::net::SocketAddr::from(([127, 0, 0, 1], 9));
        let remote = std::net::SocketAddr::from(([203, 0, 113, 1], 9));
        let timed_out = || std::io::Error::new(std::io::ErrorKind::TimedOut, "timed out");
        let held = super::held_port_error(loopback, timed_out());
        assert_eq!(held.kind(), std::io::ErrorKind::ConnectionRefused);
        assert_eq!(
            crate::degraded::of_error(&anyhow::Error::from(held)),
            Some(crate::degraded::State::Down)
        );
        assert_eq!(
            crate::degraded::of_error(&anyhow::Error::from(timed_out())),
            Some(crate::degraded::State::Busy)
        );
        let far = super::held_port_error(remote, timed_out());
        assert_eq!(far.kind(), std::io::ErrorKind::TimedOut);
        assert_eq!(
            crate::degraded::of_error(&anyhow::Error::from(far)),
            Some(crate::degraded::State::Busy)
        );
    }

    /// One thread's silent pack is not the next thread's. The lib tests
    /// share a process, and a finish on the second thread was queueing its
    /// lesson because the first had marked the pack quiet.
    #[test]
    fn a_quiet_pack_on_one_thread_does_not_silence_another() {
        let _env_read = crate::test_env_read_lock();
        let gate = super::QuietPack::enter();
        super::mark_pack_quiet();
        assert!(super::pack_quiet());
        let other = std::thread::spawn(|| {
            let _gate = super::QuietPack::enter();
            super::pack_quiet()
        })
        .join()
        .expect("quiet thread");
        assert!(!other, "another thread's pack was treated as already quiet");
        drop(gate);
        assert!(!super::pack_quiet());
    }

    /// `OVERLAP_GUARD`: call C starts while call A's `QuietPack` is still alive.
    ///
    /// Both calls bind a `tool_bound` scope on one thread. A's quiet mark
    /// and timeout stay on A's scope. C's first guard starts clean.
    #[test]
    fn overlap_guard_a_new_call_starts_clean_while_an_older_quiet_guard_is_alive() {
        let _env_read = crate::test_env_read_lock();
        crate::tool_bound::disarm();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("runtime");
        runtime.block_on(async {
            let (ready_tx, ready_rx) = tokio::sync::oneshot::channel();
            let (release_tx, release_rx) = tokio::sync::oneshot::channel();
            let older = tokio::spawn(crate::tool_bound::scope("older", async move {
                let gate = super::QuietPack::enter();
                super::mark_pack_quiet();
                super::note_pack_timeout();
                assert!(super::pack_quiet());
                assert!(super::search_stalled());
                let _ = ready_tx.send(());
                let _ = release_rx.await;
                drop(gate);
            }));
            ready_rx.await.expect("older call");
            crate::tool_bound::scope("later", async move {
                let _gate = super::QuietPack::enter();
                assert!(
                    !super::pack_quiet(),
                    "call C still sees call A's quiet mark"
                );
                assert!(
                    !super::search_stalled(),
                    "call C still sees call A's pack timeout"
                );
            })
            .await;
            let _ = release_tx.send(());
            older.await.expect("older call finished");
        });
    }

    #[test]
    fn a_token_mismatch_names_the_port_command() {
        let _env_read = crate::test_env_read_lock();
        let err = refused(
            "http://127.0.0.1:8761/v1/atoms",
            401,
            r#"{"error":"packsetd answers its owner only"}"#,
        );
        let text = err.to_string();
        assert_eq!(
            text,
            "bad response: the writer at http://127.0.0.1:8761/v1/atoms refused this seat's token, so run `packset stop && packset ensure` or set PACKSET_PORT to a free port and run `packset ensure`."
        );
        assert!(!crate::note_can_wait(&anyhow::anyhow!("{text}")));
    }

    /// The requests of one search share one read of the socket tables for
    /// each url. A guard inside it keeps that read, and a call after the
    /// search reads them again.
    #[test]
    fn a_search_reads_the_port_owner_once_for_each_url() {
        let _env_read = crate::test_env_read_lock();
        let _g = crate::tests::env_guard();
        // SAFETY: under the lock every environment-reading test takes.
        unsafe { std::env::remove_var("LJOS_IN_HOOK") };
        let (url, other) = ("http://127.0.0.1:9", "http://127.0.0.1:10");
        let start = reads();
        foreign(url);
        foreign(url);
        assert_eq!(reads() - start, 2, "outside a search each call reads");
        {
            let _search = OwnerOnce::enter();
            let first = foreign(url);
            {
                let _inner = OwnerOnce::enter();
                assert_eq!(foreign(url), first);
            }
            assert_eq!(foreign(url), first);
            foreign(other);
            foreign(other);
            assert_eq!(reads() - start, 4, "one search reads once a url");
        }
        foreign(url);
        assert_eq!(reads() - start, 5, "a call after the search reads again");
    }

    /// packsetd 0.17.9 streams `/v1/atoms` in 16 KiB chunks. The client
    /// hands the caller the JSON, not the chunk sizes around it.
    #[test]
    fn a_chunked_listing_reads_as_its_json() {
        let _env_read = crate::test_env_read_lock();
        use std::io::Write;
        let atom = format!(r#"{{"id":"a","text":"{}"}}"#, "x".repeat(20 * 1024));
        let json = format!(r#"{{"atoms":[{atom},{atom}]}}"#);
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let sent = json.clone();
        std::thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let head = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\
                        Transfer-Encoding: chunked\r\nConnection: close\r\n\r\n";
            sock.write_all(head.as_bytes()).unwrap();
            for piece in sent.as_bytes().chunks(16 * 1024) {
                let mut chunk = format!("{:x}\r\n", piece.len()).into_bytes();
                chunk.extend_from_slice(piece);
                chunk.extend_from_slice(b"\r\n");
                // Split each chunk across writes, so a read ends mid-chunk.
                let (one, two) = chunk.split_at(chunk.len() / 3);
                sock.write_all(one).unwrap();
                sock.flush().unwrap();
                sock.write_all(two).unwrap();
            }
            sock.write_all(b"0\r\n\r\n").unwrap();
        });
        let mut stream = std::net::TcpStream::connect(addr).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let raw = super::read_response(&mut stream, deadline).unwrap();
        assert_eq!(raw.status, 200);
        assert_eq!(raw.body, json);
        let parsed: serde_json::Value = serde_json::from_str(&raw.body).unwrap();
        assert_eq!(parsed["atoms"].as_array().map(Vec::len), Some(2));
    }

    #[test]
    fn a_chunk_size_that_is_not_hex_is_refused() {
        let _env_read = crate::test_env_read_lock();
        let mut out = Vec::new();
        let err = super::Chunks::default()
            .feed(b"zz\r\nhello\r\n0\r\n\r\n", &mut out)
            .unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
        let mut out = Vec::new();
        let done = super::Chunks::default()
            .feed(b"5;ext=1\r\nhello\r\n0\r\nX-T: 1\r\n\r\n", &mut out)
            .unwrap();
        assert!(done);
        assert_eq!(out, b"hello");
    }

    /// A chunk may end in the middle of a read. The next read continues
    /// that chunk, and bytes already taken stay taken.
    #[test]
    fn a_chunk_that_arrives_in_pieces_is_one_body() {
        let _env_read = crate::test_env_read_lock();
        let mut chunks = super::Chunks::default();
        let mut out = Vec::new();
        let mut raw = b"3\r\nabc\r\n4\r\n".to_vec();
        assert!(!chunks.feed(&raw, &mut out).unwrap());
        assert_eq!(out, b"abc");
        raw.extend_from_slice(b"defg\r\n0\r\n\r\n");
        assert!(chunks.feed(&raw, &mut out).unwrap());
        assert_eq!(out, b"abcdefg");
    }

    /// The bytes packsetd writes for a streamed body: at most 16 KiB in a
    /// chunk, then a zero chunk. `write_chunked` in packsetd is this.
    fn packsetd_chunks(body: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut buf = Vec::new();
        for piece in body.chunks(4096) {
            buf.extend_from_slice(piece);
            if buf.len() >= 16 * 1024 {
                push_chunk(&mut out, &buf);
                buf.clear();
            }
        }
        if !buf.is_empty() {
            push_chunk(&mut out, &buf);
        }
        out.extend_from_slice(b"0\r\n\r\n");
        out
    }

    fn push_chunk(out: &mut Vec<u8>, buf: &[u8]) {
        out.extend_from_slice(format!("{:x}\r\n", buf.len()).as_bytes());
        out.extend_from_slice(buf);
        out.extend_from_slice(b"\r\n");
    }

    /// Answers each request with a chunked body, split across two writes.
    fn serve_chunked(on: impl Fn(&str) -> String + Send + 'static) -> super::PacksetClient {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut sock) = stream else { break };
                let _ = sock.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                let mut buf = Vec::new();
                let mut tmp = [0u8; 2048];
                loop {
                    match sock.read(&mut tmp) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            buf.extend_from_slice(&tmp[..n]);
                            if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                                break;
                            }
                        }
                    }
                }
                let req = String::from_utf8_lossy(&buf);
                let body = on(&req);
                let head = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\
                            Transfer-Encoding: chunked\r\nConnection: close\r\n\r\n";
                if sock.write_all(head.as_bytes()).is_err() {
                    continue;
                }
                let framed = packsetd_chunks(body.as_bytes());
                let mid = framed.len() / 2;
                if sock.write_all(&framed[..mid]).is_err() {
                    continue;
                }
                let _ = sock.flush();
                let _ = sock.write_all(&framed[mid..]);
            }
        });
        super::PacksetClient::new(format!("http://{addr}"))
    }

    /// Mail, the lean listing, search and status are not separate readers.
    /// A chunked answer has to come back as JSON on each of them.
    #[test]
    fn mail_listing_search_and_status_read_a_chunked_body() {
        let _env_read = crate::test_env_read_lock();
        let _g = crate::tests::env_guard();
        let _home = quiet_pack();
        let text = "x".repeat(20 * 1024);
        let listing = format!(r#"{{"atoms":[{{"id":"a","kind":"lesson","text":"{text}"}}]}}"#);
        let client = serve_chunked(move |req| {
            if req.contains("/v1/status") {
                r#"{"version":"0.17.9"}"#.to_string()
            } else if req.contains("/v1/search") {
                r#"{"hits":[{"text":"kept"}]}"#.to_string()
            } else if req.contains("kind=message") {
                r#"{"atoms":[{"id":"m","kind":"message","text":"a letter for this seat"}]}"#
                    .to_string()
            } else if req.contains("kind=receipt") || req.contains("kind=group") {
                r#"{"atoms":[]}"#.to_string()
            } else if req.contains("/health") {
                "ok".to_string()
            } else if req.contains("/v1/atoms") {
                listing.clone()
            } else {
                r#"{}"#.to_string()
            }
        });
        let client = client.with_workspace("seat");
        let atoms = crate::atoms_lean(&client, "seat").unwrap();
        assert_eq!(atoms.len(), 1);
        assert_eq!(atoms[0]["text"].as_str().map(str::len), Some(text.len()));
        let letters = crate::atoms_mail(&client, "seat").unwrap();
        assert_eq!(letters.len(), 1);
        assert_eq!(letters[0]["kind"], "message");
        let status = client.status(Some("seat")).unwrap();
        assert_eq!(status["version"], "0.17.9");
        let (hits, _) = client
            .search_fetched("seat", "kept", 1, None, false)
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].text, "kept");
        assert_eq!(client.health().unwrap(), "ok");
    }

    /// The whole answer on the socket, headers included.
    fn read_raw(port: u16, path: &str) -> Vec<u8> {
        use std::io::{Read, Write};
        let mut sock = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        sock.set_read_timeout(Some(std::time::Duration::from_secs(5)))
            .unwrap();
        sock.set_write_timeout(Some(std::time::Duration::from_secs(5)))
            .unwrap();
        let req = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
        sock.write_all(req.as_bytes()).unwrap();
        let mut buf = Vec::new();
        let mut tmp = [0u8; 4096];
        loop {
            match sock.read(&mut tmp) {
                Ok(0) => break,
                Ok(n) => buf.extend_from_slice(&tmp[..n]),
                Err(err) if err.kind() == std::io::ErrorKind::Interrupted => {}
                Err(err)
                    if err.kind() == std::io::ErrorKind::WouldBlock
                        || err.kind() == std::io::ErrorKind::TimedOut =>
                {
                    break;
                }
                Err(err) => panic!("reading the pack: {err}"),
            }
        }
        buf
    }

    /// The decoded body when `raw` is a chunked answer, or nothing when
    /// the writer still sends a length.
    fn chunked_json(raw: &[u8]) -> Option<String> {
        let at = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
        let header = String::from_utf8_lossy(&raw[..at]);
        let chunked = header.lines().skip(1).any(|line| {
            line.split_once(':').is_some_and(|(name, value)| {
                name.eq_ignore_ascii_case("transfer-encoding")
                    && value
                        .split(',')
                        .any(|coding| coding.trim().eq_ignore_ascii_case("chunked"))
            })
        });
        if !chunked {
            return None;
        }
        let mut out = Vec::new();
        let done = super::Chunks::default()
            .feed(&raw[at + 4..], &mut out)
            .expect("the writer's chunks");
        assert!(done, "the writer's chunked listing did not finish");
        Some(String::from_utf8(out).expect("the listing is utf-8"))
    }

    /// The packsetd a test starts. A writer that streams `/v1/atoms`
    /// (0.17.9) is checked as chunks. An older writer still has to answer
    /// with JSON through the same reader.
    #[test]
    fn a_live_packsetd_listing_is_json() {
        let _env_read = crate::test_env_read_lock();
        if !ljos_test_boot::Packsetd::on_path() {
            say!("skipped: packsetd is not installed");
            return;
        }
        let _g = crate::tests::env_guard();
        let _home = quiet_pack();
        let daemon = ljos_test_boot::Packsetd::open();
        let raw = read_raw(daemon.port(), "/v1/atoms?workspace=seat&embedding=omit");
        let client = super::PacksetClient::new(daemon.url()).with_workspace("seat");
        let atoms = crate::atoms_lean(&client, "seat")
            .unwrap_or_else(|err| panic!("lean listing: {err}\n{}", daemon.log()));
        let letters = crate::atoms_mail(&client, "seat")
            .unwrap_or_else(|err| panic!("mail listing: {err}\n{}", daemon.log()));
        assert!(letters.iter().all(serde_json::Value::is_object));
        let status = client
            .status(Some("seat"))
            .unwrap_or_else(|err| panic!("status: {err}\n{}", daemon.log()));
        assert!(status.is_object(), "{status}");
        let health = client
            .health()
            .unwrap_or_else(|err| panic!("health: {err}\n{}", daemon.log()));
        assert!(!health.is_empty(), "{health}");
        let search = client
            .roundtrip(
                "GET",
                "/v1/search",
                &[("workspace", "seat"), ("q", "seat"), ("limit", "1")],
                None,
                false,
                std::time::Duration::from_secs(5),
            )
            .unwrap_or_else(|err| panic!("search: {err}\n{}", daemon.log()));
        assert!(
            (200..300).contains(&search.status),
            "search {}\n{}\n{}",
            search.status,
            search.body,
            daemon.log()
        );
        serde_json::from_str::<serde_json::Value>(&search.body).expect("search answer is JSON");
        if let Some(json) = chunked_json(&raw) {
            let parsed: serde_json::Value =
                serde_json::from_str(&json).expect("chunked listing is JSON");
            assert_eq!(
                parsed["atoms"].as_array().map(Vec::len),
                Some(atoms.len()),
                "the client dropped atoms from the chunked listing"
            );
            let body = &raw[raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4..];
            assert!(
                serde_json::from_slice::<serde_json::Value>(body).is_err(),
                "a chunked listing was already bare JSON"
            );
        }
    }

    fn quiet_pack() -> tempfile::TempDir {
        let home = tempfile::tempdir().unwrap();
        unsafe {
            std::env::remove_var("PACKSET_TOKEN");
            std::env::remove_var("PACKSET_TOKEN_FILE");
            std::env::remove_var("PACKSET_TIMEOUT_MS");
            std::env::remove_var("PACKSET_WORKSPACE");
            std::env::remove_var("LJOS_IN_HOOK");
            std::env::set_var("PACKSET_HOME", home.path());
        }
        home
    }

    /// `on` sees the request text and how many requests came before this one.
    /// It answers with a status, a body, and `Retry-After` seconds when set.
    fn serve(
        on: impl Fn(usize, &str) -> (u16, String, Option<u64>) + Send + 'static,
    ) -> (
        super::PacksetClient,
        std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    ) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = std::sync::Arc::clone(&seen);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut sock) = stream else { break };
                let _ = sock.set_read_timeout(Some(std::time::Duration::from_secs(2)));
                let mut buf = Vec::new();
                let mut tmp = [0u8; 2048];
                loop {
                    match sock.read(&mut tmp) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            buf.extend_from_slice(&tmp[..n]);
                            if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                                break;
                            }
                        }
                    }
                }
                let req = String::from_utf8_lossy(&buf).into_owned();
                let n = {
                    let mut log = log.lock().unwrap();
                    log.push(req.clone());
                    log.len() - 1
                };
                let (code, body, retry) = on(n, &req);
                let reason = match code {
                    200 => "OK",
                    408 => "Request Timeout",
                    503 => "Service Unavailable",
                    _ => "Error",
                };
                let retry = retry
                    .map(|secs| format!("Retry-After: {secs}\r\n"))
                    .unwrap_or_default();
                let resp = format!(
                    "HTTP/1.1 {code} {reason}\r\n{retry}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = sock.write_all(resp.as_bytes());
            }
        });
        (super::PacksetClient::new(format!("http://{addr}")), seen)
    }

    fn deadline_of(req: &str) -> u64 {
        req.lines()
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case("x-packset-deadline")
                    .then(|| value.trim().parse().ok())
                    .flatten()
            })
            .unwrap_or(0)
    }

    fn ahead_ms(req: &str) -> u64 {
        let now = super::unix_ms(std::time::SystemTime::now());
        deadline_of(req).saturating_sub(now)
    }

    #[test]
    fn an_mcp_read_deadline_is_about_a_second() {
        let _env_read = crate::test_env_read_lock();
        let _g = crate::tests::env_guard();
        let _home = quiet_pack();
        let _bound = crate::tool_bound::arm(std::time::Duration::from_secs(30));
        let (client, seen) = serve(|_, _| (200, "ok".into(), None));
        client.health().unwrap();
        let ahead = ahead_ms(&seen.lock().unwrap()[0]);
        assert!(
            (200..1_500).contains(&ahead),
            "mcp read deadline is {ahead} ms ahead"
        );
    }

    /// A seat that raises the tool bound and the pack timeout is waiting
    /// on one long read. The deadline is that pack timeout, not a second.
    #[test]
    fn a_raised_mcp_bound_keeps_the_pack_timeout_on_a_read() {
        let _env_read = crate::test_env_read_lock();
        let _g = crate::tests::env_guard();
        let _home = quiet_pack();
        unsafe {
            std::env::set_var("PACKSET_TIMEOUT_MS", "45000");
            std::env::set_var("LJOS_MCP_TIMEOUT", "60");
        }
        let _bound = crate::tool_bound::arm(std::time::Duration::from_secs(60));
        let (client, seen) = serve(|_, _| (200, r#"{"hits":[]}"#.into(), None));
        client
            .search_fetched("seat", "review set", 1, None, false)
            .unwrap();
        let ahead = ahead_ms(&seen.lock().unwrap()[0]);
        assert!(
            (40_000..50_000).contains(&ahead),
            "raised read deadline is {ahead} ms ahead"
        );
    }

    #[test]
    fn a_one_second_clock_caps_the_read_deadline() {
        let _env_read = crate::test_env_read_lock();
        let _g = crate::tests::env_guard();
        let _home = quiet_pack();
        let _clock = super::PackClock::enter(std::time::Duration::from_secs(1));
        let (client, seen) = serve(|_, _| (200, "ok".into(), None));
        client.health().unwrap();
        let ahead = ahead_ms(&seen.lock().unwrap()[0]);
        assert!(
            (200..1_500).contains(&ahead),
            "clocked read deadline is {ahead} ms ahead"
        );
    }

    /// Two threads of one process read the same writer. One reads by id
    /// bare and is refused, as `atom_now` does first. The other's answer,
    /// read with the token just before, still carried it.
    #[test]
    fn a_bare_read_on_another_thread_leaves_this_threads_answer_proven() {
        let _g = crate::tests::env_guard();
        let _home = quiet_pack();
        unsafe { std::env::set_var("PACKSET_TOKEN", "pin-token") };
        let (client, _) = serve(|_, req| {
            let shown = req.lines().any(|line| {
                line.split_once(':').is_some_and(|(name, value)| {
                    name.eq_ignore_ascii_case("authorization") && value.trim() == "Bearer pin-token"
                })
            });
            if shown {
                (200, r#"{"hits":[]}"#.into(), None)
            } else {
                (401, r#"{"error":"token"}"#.into(), None)
            }
        });
        let timeout = std::time::Duration::from_secs(2);
        let mine = client
            .roundtrip("GET", "/v1/search", &[], None, true, timeout)
            .unwrap();
        assert!(mine.trusted, "the proof did not hold: {}", mine.status);
        assert!(client.carried());
        let base = client.base().to_string();
        std::thread::scope(|s| {
            s.spawn(|| {
                let other = super::PacksetClient::new(base);
                let bare = other
                    .roundtrip("GET", "/v1/atoms/row", &[], None, false, timeout)
                    .unwrap();
                assert_eq!(bare.status, 401);
                assert!(!other.carried());
            });
        });
        assert!(
            client.carried(),
            "a refused read on another thread made this thread's answer unproven"
        );
    }

    /// `CommandDeadline::enter` with `Duration::MAX` returns.
    /// With no earlier deadline, the slot stays empty.
    /// An earlier deadline stays in the slot, and each drop puts back the
    /// deadline that was in force before its `enter`.
    #[test]
    fn a_wait_past_the_clock_keeps_an_earlier_deadline() {
        let _env_read = crate::test_env_read_lock();
        use super::CommandDeadline;
        use std::time::{Duration, SystemTime};
        fn slot() -> Option<SystemTime> {
            super::COMMAND_DEADLINE.with(|cell| *cell.borrow())
        }
        std::thread::spawn(|| {
            assert!(CommandDeadline::remaining().is_none());
            let open = CommandDeadline::enter(Duration::MAX);
            assert_eq!(slot(), None);
            drop(open);
            assert_eq!(slot(), None);
            let tight = CommandDeadline::enter(Duration::from_secs(30));
            let kept = slot().expect("tight deadline");
            let left = CommandDeadline::remaining().expect("tight deadline");
            assert!(left <= Duration::from_secs(30), "{left:?}");
            let huge = CommandDeadline::enter(Duration::MAX);
            assert_eq!(slot(), Some(kept));
            let tighter = CommandDeadline::enter(Duration::from_secs(1));
            let close = slot().expect("tighter deadline");
            assert!(close < kept, "{close:?} {kept:?}");
            drop(tighter);
            assert_eq!(slot(), Some(kept));
            drop(huge);
            assert_eq!(slot(), Some(kept));
            drop(tight);
            assert_eq!(slot(), None);
        })
        .join()
        .expect("deadline thread");
    }

    #[test]
    fn a_section_reads_inside_its_own_clock_and_drop_puts_the_spent_one_back() {
        let _g = crate::tests::env_guard();
        let _home = quiet_pack();
        let _clock = super::PackClock::enter(std::time::Duration::from_millis(1));
        let _deadline = super::CommandDeadline::enter(std::time::Duration::from_millis(1));
        std::thread::sleep(std::time::Duration::from_millis(5));
        let (client, seen) = serve(|_, _| (200, "ok".into(), None));
        assert!(client.health().is_err(), "a spent clock still read");
        {
            let _section = super::PackSection::enter(std::time::Duration::from_secs(1));
            assert_eq!(client.health().unwrap(), "ok");
            let ahead = ahead_ms(&seen.lock().unwrap()[0]);
            assert!(
                (200..1_500).contains(&ahead),
                "section read deadline is {ahead} ms ahead"
            );
        }
        assert_eq!(
            super::clock_left(),
            Some(std::time::Duration::ZERO),
            "drop did not put the spent clock back"
        );
        assert_eq!(super::command_remaining(), Some(std::time::Duration::ZERO));
        assert!(client.health().is_err(), "a spent clock still read");
    }

    #[test]
    fn a_read_on_a_spent_clock_does_not_mark_the_pack_quiet_or_stalled() {
        let _g = crate::tests::env_guard();
        let _home = quiet_pack();
        let _quiet = super::QuietPack::enter();
        let (client, seen) = serve(|_, _| (200, "ok".into(), None));
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let stream = std::net::TcpStream::connect(addr).unwrap();
        let origin = url::Url::parse(&format!("http://{addr}")).unwrap();
        let mut slot = super::Slot {
            stream: Some(stream),
            proven: false,
            token_tag: 0,
        };
        let call = super::Wire {
            method: "GET",
            path: "/health",
            query: &[],
            body: None,
            token: None,
        };
        {
            let _clock = super::PackClock::enter(std::time::Duration::from_millis(1));
            let _deadline = super::CommandDeadline::enter(std::time::Duration::from_millis(1));
            std::thread::sleep(std::time::Duration::from_millis(5));
            assert!(
                super::send(&mut slot, &origin, &call, std::time::Duration::from_secs(1)).is_err(),
                "a spent clock still sent"
            );
            assert!(
                !super::pack_quiet(),
                "send rejected by a spent clock marked the pack quiet"
            );
            assert!(
                !super::search_stalled(),
                "send rejected by a spent clock marked search_stalled"
            );
            assert!(client.health().is_err(), "a spent clock still connected");
            assert!(
                !super::pack_quiet(),
                "connect rejected by a spent clock marked the pack quiet"
            );
            assert!(
                !super::search_stalled(),
                "connect rejected by a spent clock marked search_stalled"
            );
            let _section = super::PackSection::enter(std::time::Duration::from_secs(1));
            assert_eq!(client.health().unwrap(), "ok");
        }
        assert_eq!(seen.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_200_carries_the_call_deadline() {
        let _env_read = crate::test_env_read_lock();
        let _g = crate::tests::env_guard();
        let _home = quiet_pack();
        let (client, seen) = serve(|_, req| {
            assert!(deadline_of(req) > 0, "{req}");
            (200, "ok".into(), None)
        });
        let body = client.health().unwrap();
        assert_eq!(body, "ok");
        assert_eq!(seen.lock().unwrap().len(), 1);
        let now = super::unix_ms(std::time::SystemTime::now());
        let stamp = deadline_of(&seen.lock().unwrap()[0]);
        assert!(stamp > now, "deadline {stamp} is not after {now}");
        assert!(
            stamp < now + 3_000,
            "health deadline {stamp} is not about two seconds past {now}"
        );
    }

    #[test]
    fn a_503_waits_retry_after_once_and_then_reads() {
        let _env_read = crate::test_env_read_lock();
        let _g = crate::tests::env_guard();
        let _home = quiet_pack();
        let (client, seen) = serve(|n, req| {
            assert!(deadline_of(req) > 0, "{req}");
            if n == 0 {
                (
                    503,
                    r#"{"error":"packsetd is busy: the read queue is full"}"#.into(),
                    Some(1),
                )
            } else {
                (200, "ok".into(), None)
            }
        });
        let started = std::time::Instant::now();
        let body = client.health().unwrap();
        let took = started.elapsed();
        assert_eq!(body, "ok");
        let got = seen.lock().unwrap().clone();
        assert_eq!(got.len(), 2);
        assert_eq!(deadline_of(&got[0]), deadline_of(&got[1]));
        assert!(
            took >= std::time::Duration::from_millis(900),
            "Retry-After was not waited: {took:?}"
        );
        assert!(took < std::time::Duration::from_secs(3), "{took:?}");
    }

    #[test]
    fn a_second_503_is_the_error_line_and_stops() {
        let _env_read = crate::test_env_read_lock();
        let _g = crate::tests::env_guard();
        let _home = quiet_pack();
        let (client, seen) = serve(|_, _| {
            (
                503,
                r#"{"error":"packsetd is busy: the read queue is full"}"#.into(),
                Some(0),
            )
        });
        let started = std::time::Instant::now();
        let err = client.health().unwrap_err();
        let took = started.elapsed();
        assert_eq!(
            err.to_string(),
            "packsetd is busy: the read queue is full",
            "{err}"
        );
        let got = seen.lock().unwrap().clone();
        assert_eq!(got.len(), 2, "a 503 is resent once");
        assert_eq!(deadline_of(&got[0]), deadline_of(&got[1]));
        assert!(took < std::time::Duration::from_millis(500), "{took:?}");
    }

    #[test]
    fn a_warming_503_is_an_up_health_answer() {
        let _env_read = crate::test_env_read_lock();
        let _g = crate::tests::env_guard();
        let _home = quiet_pack();
        let (client, seen) = serve(|_, _| {
            (
                503,
                "packsetd warming\nloading embedder\neta_s 4.5\n".into(),
                None,
            )
        });
        let body = client.health().unwrap();
        assert!(crate::pack_warming(&body), "{body}");
        assert_eq!(seen.lock().unwrap().len(), 1, "warming was retried");
    }

    #[test]
    fn an_expired_deadline_is_the_error_line_and_is_not_retried() {
        let _env_read = crate::test_env_read_lock();
        let _g = crate::tests::env_guard();
        let _home = quiet_pack();
        let (client, seen) = serve(|_, req| {
            assert!(deadline_of(req) > 0, "{req}");
            (
                408,
                r#"{"error":"the deadline passed before this request ran"}"#.into(),
                None,
            )
        });
        let err = client.health().unwrap_err();
        assert_eq!(
            err.to_string(),
            "the deadline passed before this request ran",
            "{err}"
        );
        assert_eq!(seen.lock().unwrap().len(), 1);
    }

    #[test]
    fn a_retry_after_past_the_deadline_does_not_wait() {
        let _env_read = crate::test_env_read_lock();
        let _g = crate::tests::env_guard();
        let _home = quiet_pack();
        let (client, seen) = serve(|_, _| (503, r#"{"error":"busy"}"#.into(), Some(30)));
        let started = std::time::Instant::now();
        let err = client.health().unwrap_err();
        let took = started.elapsed();
        assert_eq!(err.to_string(), "busy", "{err}");
        assert_eq!(seen.lock().unwrap().len(), 1, "the long wait was taken");
        // This stays under the 2 s health deadline, so a sleep of what is
        // left of that deadline fails, as well as the Retry-After of 30 s.
        assert!(took < std::time::Duration::from_secs(1), "{took:?}");
    }

    /// The daemon's busy answer: 503 and the busy error, with no
    /// `Retry-After`, so the growing pause is what is waited. The first
    /// `busy` searches say that, then the next search answers.
    fn busy_then_hit(
        busy: usize,
    ) -> (
        super::PacksetClient,
        std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    ) {
        serve(move |n, req| {
            let search = req.lines().next().unwrap_or("").contains("GET /v1/search");
            if search && n < busy {
                (
                    503,
                    r#"{"error":"packsetd is busy: every worker is answering and the queue is full; try again"}"#
                        .into(),
                    Some(0),
                )
            } else if search {
                (
                    200,
                    r#"{"hits":[{"id":"seam","kind":"lesson","text":"d-SEAMS migrate video","score":0.9}]}"#
                        .into(),
                    None,
                )
            } else {
                (200, "ok".into(), None)
            }
        })
    }

    #[test]
    fn a_search_asks_a_busy_writer_again_and_then_reads() {
        let _env_read = crate::test_env_read_lock();
        let _g = crate::tests::env_guard();
        let _home = quiet_pack();
        unsafe { std::env::set_var("PACKSET_WORKSPACE", "seat") };
        let _retry = super::BusyRetry::enter();
        let (client, seen) = busy_then_hit(3);
        let started = std::time::Instant::now();
        let (hits, _) = client
            .search_fetched("seat", "d-SEAMS migrate video", 5, None, false)
            .unwrap();
        let took = started.elapsed();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].text, "d-SEAMS migrate video");
        assert_eq!(
            seen.lock().unwrap().len(),
            4,
            "three busy answers, then the hit"
        );
        assert!(
            took < std::time::Duration::from_secs(2),
            "the pauses waited out Retry-After: {took:?}"
        );
        assert!(
            took >= std::time::Duration::from_millis(400),
            "the search did not pause between busy answers: {took:?}"
        );
    }

    #[test]
    fn a_search_that_stays_busy_stops_inside_the_budget() {
        let _env_read = crate::test_env_read_lock();
        let _g = crate::tests::env_guard();
        let _home = quiet_pack();
        unsafe { std::env::set_var("PACKSET_WORKSPACE", "seat") };
        let _retry = super::BusyRetry::enter();
        let (client, seen) = serve(|_, req| {
            if req.lines().next().unwrap_or("").contains("GET /v1/search") {
                (
                    503,
                    r#"{"error":"packsetd is busy: every worker is answering and the queue is full; try again"}"#
                        .into(),
                    Some(0),
                )
            } else {
                (200, "ok".into(), None)
            }
        });
        let started = std::time::Instant::now();
        let err = client
            .search_fetched("seat", "d-SEAMS migrate video", 5, None, false)
            .unwrap_err();
        let took = started.elapsed();
        assert!(
            crate::is_reported_busy(&anyhow::Error::from(err)),
            "a busy search was not classified from its status"
        );
        let asked = seen
            .lock()
            .unwrap()
            .iter()
            .filter(|req| req.lines().next().unwrap_or("").contains("GET /v1/search"))
            .count();
        assert!(asked > 2, "a busy search was asked only {asked} times");
        assert!(
            took < std::time::Duration::from_secs(3),
            "the busy wait ran past a few seconds: {took:?}"
        );
        assert!(
            took >= std::time::Duration::from_millis(1_200),
            "the busy wait ended before the budget: {took:?}"
        );
    }

    /// A tracker write shares the client and must not spend the search wait.
    #[test]
    fn a_write_does_not_wait_out_a_busy_search() {
        let _env_read = crate::test_env_read_lock();
        let _g = crate::tests::env_guard();
        let _home = quiet_pack();
        let _retry = super::BusyRetry::enter();
        let (client, seen) = serve(|_, _| (503, r#"{"error":"packsetd is busy"}"#.into(), Some(0)));
        let started = std::time::Instant::now();
        let err = client
            .roundtrip(
                "POST",
                "/v1/atoms",
                &[],
                Some(b"{}"),
                false,
                std::time::Duration::from_secs(5),
            )
            .unwrap_err();
        let took = started.elapsed();
        assert!(err.to_string().contains("packsetd is busy"), "{err}");
        assert_eq!(seen.lock().unwrap().len(), 2, "a write is sent again once");
        assert!(
            took < std::time::Duration::from_millis(500),
            "the write waited on the search budget: {took:?}"
        );
    }

    #[test]
    fn a_search_waits_out_retry_after() {
        let _env_read = crate::test_env_read_lock();
        let _g = crate::tests::env_guard();
        let _home = quiet_pack();
        unsafe { std::env::set_var("PACKSET_WORKSPACE", "seat") };
        let _retry = super::BusyRetry::enter();
        let (client, seen) = serve(|n, req| {
            let search = req.lines().next().unwrap_or("").contains("GET /v1/search");
            if search && n == 0 {
                (
                    503,
                    r#"{"error":"packsetd is busy: the read queue is full"}"#.into(),
                    Some(1),
                )
            } else if search {
                (200, r#"{"hits":[]}"#.into(), None)
            } else {
                (200, "ok".into(), None)
            }
        });
        let started = std::time::Instant::now();
        client
            .search_fetched("seat", "kiln", 5, None, false)
            .unwrap();
        let took = started.elapsed();
        assert!(
            took >= std::time::Duration::from_millis(900),
            "Retry-After was not waited: {took:?}"
        );
        assert!(took < std::time::Duration::from_secs(3), "{took:?}");
        let searches = seen
            .lock()
            .unwrap()
            .iter()
            .filter(|req| req.contains("GET /v1/search"))
            .count();
        assert_eq!(searches, 2, "one busy answer, then the page");
    }

    #[test]
    fn a_search_waits_out_retry_ms() {
        let _env_read = crate::test_env_read_lock();
        let _g = crate::tests::env_guard();
        let _home = quiet_pack();
        unsafe { std::env::set_var("PACKSET_WORKSPACE", "seat") };
        let _retry = super::BusyRetry::enter();
        let (client, seen) = serve(|n, req| {
            let search = req.lines().next().unwrap_or("").contains("GET /v1/search");
            if search && n == 0 {
                (
                    503,
                    r#"{"code":"busy","retry_ms":200,"error":"packsetd is busy: the read queue is full"}"#
                        .into(),
                    None,
                )
            } else if search {
                (200, r#"{"hits":[]}"#.into(), None)
            } else {
                (200, "ok".into(), None)
            }
        });
        let started = std::time::Instant::now();
        client
            .search_fetched("seat", "kiln", 5, None, false)
            .unwrap();
        let took = started.elapsed();
        assert!(
            took >= std::time::Duration::from_millis(150),
            "retry_ms was not waited: {took:?}"
        );
        assert!(took < std::time::Duration::from_secs(2), "{took:?}");
        let searches = seen
            .lock()
            .unwrap()
            .iter()
            .filter(|req| req.contains("GET /v1/search"))
            .count();
        assert_eq!(searches, 2, "one busy answer, then the page");
    }

    #[test]
    fn a_busy_sentence_on_another_status_is_one_answer() {
        let _env_read = crate::test_env_read_lock();
        let _g = crate::tests::env_guard();
        let _home = quiet_pack();
        let _retry = super::BusyRetry::enter();
        let (client, seen) = serve(|_, _| {
            (
                400,
                r#"{"error":"packsetd is busy: the read queue is full; try again"}"#.into(),
                Some(0),
            )
        });
        let answer = client
            .roundtrip(
                "GET",
                "/v1/search",
                &[("q", "queue")],
                None,
                false,
                std::time::Duration::from_secs(2),
            )
            .unwrap();
        assert_eq!(answer.status, 400);
        assert_eq!(seen.lock().unwrap().len(), 1, "prose was retried");
    }

    #[test]
    fn busy_is_a_status_or_a_field() {
        let _env_read = crate::test_env_read_lock();
        assert!(crate::response_is_busy(503, "not json"));
        assert!(crate::response_is_busy(429, ""));
        assert!(crate::response_is_busy(500, r#"{"code":"lock_timeout"}"#));
        assert!(crate::response_is_busy(500, r#"{"busy":true}"#));
        assert!(crate::response_is_busy(
            500,
            r#"{"error":{"code":"queue_full"}}"#
        ));
        assert!(crate::response_is_busy(423, r#"{"code":"locked"}"#));
        assert!(!crate::response_is_busy(
            200,
            r#"{"hits":[{"text":"packsetd is busy: the queue is full"}]}"#
        ));
        assert!(!crate::response_is_busy(
            400,
            r#"{"error":"packsetd is busy: the read queue is full"}"#
        ));
        assert!(!crate::response_is_busy(
            500,
            r#"{"error":"packsetd is busy: memory pressure"}"#
        ));
        assert!(!crate::response_is_busy(200, "packsetd ok, busy"));
    }

    #[test]
    fn a_busy_wait_of_zero_does_not_pause() {
        let _env_read = crate::test_env_read_lock();
        let _g = crate::tests::env_guard();
        let _home = quiet_pack();
        struct Restore(Option<std::ffi::OsString>);
        impl Drop for Restore {
            fn drop(&mut self) {
                unsafe {
                    match &self.0 {
                        Some(value) => std::env::set_var("LJOS_SEARCH_BUSY_WAIT", value),
                        None => std::env::remove_var("LJOS_SEARCH_BUSY_WAIT"),
                    }
                }
            }
        }
        let _restore = Restore(std::env::var_os("LJOS_SEARCH_BUSY_WAIT"));
        unsafe { std::env::set_var("LJOS_SEARCH_BUSY_WAIT", "0") };
        let _retry = super::BusyRetry::enter();
        let (client, seen) = serve(|_, req| {
            if req.lines().next().unwrap_or("").contains("GET /v1/search") {
                (503, r#"{"error":"packsetd is busy"}"#.into(), Some(1))
            } else {
                (200, "ok".into(), None)
            }
        });
        let started = std::time::Instant::now();
        let err = client
            .search_fetched("seat", "kiln", 5, None, false)
            .unwrap_err();
        assert!(crate::is_reported_busy(&anyhow::Error::from(err)));
        assert!(
            started.elapsed() < std::time::Duration::from_millis(400),
            "a zero busy wait still paused"
        );
        let searches = seen
            .lock()
            .unwrap()
            .iter()
            .filter(|req| req.contains("GET /v1/search"))
            .count();
        assert_eq!(searches, 1, "a zero busy wait asked again");
    }

    #[test]
    fn stats_line_is_the_admission_line() {
        let _env_read = crate::test_env_read_lock();
        let _g = crate::tests::env_guard();
        let _home = quiet_pack();
        let (client, seen) = serve(|_, req| {
            let line = req.lines().next().unwrap_or("");
            if line.contains("GET /stats") {
                (200, r#"{"ok":true,"line":"busy, retrying"}"#.into(), None)
            } else {
                (200, r#"{"line":"ok"}"#.into(), None)
            }
        });
        assert_eq!(client.admission_line().as_deref(), Some("busy, retrying"));
        assert_eq!(seen.lock().unwrap().len(), 1);
        let (client, seen) = serve(|_, _| (503, r#"{"error":"busy"}"#.into(), Some(1)));
        assert_eq!(client.admission_line().as_deref(), Some("busy, retrying"));
        assert_eq!(
            seen.lock().unwrap().len(),
            1,
            "stats does not wait out Retry-After"
        );
    }

    #[test]
    fn retry_after_jitter_stays_inside_the_held_deadline() {
        let _env_read = crate::test_env_read_lock();
        let _held = HeldDeadline::enter(Duration::from_millis(300));
        RETRY_JITTER.with(|cell| cell.set(Some(Duration::from_millis(80))));
        let jitter = capped_jitter(Duration::from_millis(200));
        RETRY_JITTER.with(|cell| cell.set(None));
        let left = held_remaining().unwrap_or_default();
        let room = left.saturating_sub(Duration::from_millis(200));
        assert!(jitter <= room / 2);
        assert!(jitter < Duration::from_millis(80));
    }

    #[test]
    fn a_write_that_left_the_socket_is_not_retried() {
        let _env_read = crate::test_env_read_lock();
        let _budget = CallRetryBudget::enter();
        let refused = std::io::Error::new(std::io::ErrorKind::ConnectionRefused, "refused");
        let local: SocketAddr = "127.0.0.1:9".parse().unwrap();
        assert!(!retry_permitted(local, true, &refused));
        assert!(retry_permitted(local, false, &refused));
        let sent = post_wire_io(std::io::Error::new(std::io::ErrorKind::WriteZero, "closed"));
        let err = anyhow::Error::from(Error::Io(sent));
        assert!(crate::pack_link::write_bytes_sent(&err));
        assert_eq!(crate::deduped_chain(&err), "io: closed");
        assert_eq!(
            err.chain()
                .filter(|cause| cause.to_string() == "closed")
                .count(),
            1
        );
        let plain = anyhow::Error::from(Error::Io(std::io::Error::new(
            std::io::ErrorKind::ConnectionRefused,
            "refused",
        )));
        assert!(!crate::pack_link::write_bytes_sent(&plain));
    }

    #[test]
    fn a_refused_loopback_records_one_circuit_failure() {
        let _env_read = crate::test_env_read_lock();
        reset_circuits();
        CONNECT_TRIES.with(|cell| cell.set(0));
        let client = PacksetClient::new("http://127.0.0.1:1");
        let err = client.health().unwrap_err();
        let shown = err.to_string();
        assert!(!shown.contains("pack circuit open"), "{shown}");
        let tries = CONNECT_TRIES.with(std::cell::Cell::get);
        assert!(tries > 1, "connects: {tries}");
        let addr: SocketAddr = "127.0.0.1:1".parse().unwrap();
        let map = circuits().lock().unwrap();
        let state = map.get(&addr).expect("one failure recorded");
        assert_eq!(state.consecutive_failures, 1);
        assert!(state.open_until.is_none());
    }

    #[test]
    fn only_a_refused_or_blocked_loopback_connect_is_transient() {
        let _env_read = crate::test_env_read_lock();
        let _budget = CallRetryBudget::enter();
        let local: SocketAddr = "127.0.0.1:9".parse().unwrap();
        let remote: SocketAddr = "192.0.2.7:9".parse().unwrap();
        let refused = std::io::Error::new(std::io::ErrorKind::ConnectionRefused, "refused");
        let blocked = std::io::Error::new(std::io::ErrorKind::WouldBlock, "again");
        assert!(retry_permitted(local, false, &refused));
        assert!(retry_permitted(local, false, &blocked));
        assert!(!retry_permitted(remote, false, &refused));
        assert!(!retry_permitted(local, false, &quiet_io()));
        assert!(!retry_permitted(local, false, &budget_spent()));
        let open = std::io::Error::new(
            std::io::ErrorKind::ConnectionRefused,
            CircuitOpen("connection refused (pack circuit open)"),
        );
        assert!(!retry_permitted(local, false, &open));
    }

    #[test]
    fn the_retry_budget_is_spent_by_retries_not_by_answers() {
        let _env_read = crate::test_env_read_lock();
        let outer = CallRetryBudget::enter();
        std::thread::sleep(Duration::from_millis(30));
        assert_eq!(transient_room(None), Some(TRANSIENT_WINDOW));
        charge_retry(Duration::from_millis(1500));
        {
            let _inner = CallRetryBudget::enter();
            let room = transient_room(None).unwrap();
            assert!(room <= Duration::from_millis(500), "{room:?}");
            charge_retry(Duration::from_millis(500));
        }
        assert_eq!(transient_room(None), None);
        drop(outer);
        let _next = CallRetryBudget::enter();
        assert_eq!(transient_room(None), Some(TRANSIENT_WINDOW));
    }

    #[test]
    fn a_silent_read_is_not_a_circuit_failure() {
        let _env_read = crate::test_env_read_lock();
        let addr: SocketAddr = "127.0.0.1:2".parse().unwrap();
        circuits().lock().unwrap().remove(&addr);
        let silent = AttemptErr {
            err: Error::Io(std::io::Error::new(
                std::io::ErrorKind::WouldBlock,
                "Resource temporarily unavailable",
            )),
            bytes_sent: true,
        };
        PENDING_CONNECT_FAILURE.with(|cell| cell.set(None));
        let _ = finish_attempt(addr, silent);
        assert!(!circuits().lock().unwrap().contains_key(&addr));
        let timed_out = AttemptErr {
            err: Error::Io(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "connection timed out",
            )),
            bytes_sent: false,
        };
        PENDING_CONNECT_FAILURE.with(|cell| cell.set(Some(std::io::ErrorKind::TimedOut)));
        let _ = finish_attempt(addr, timed_out);
        let map = circuits().lock().unwrap();
        let state = map.get(&addr).expect("a timed-out connect is recorded");
        assert_eq!(state.consecutive_failures, 1);
        drop(map);
        circuits().lock().unwrap().remove(&addr);
    }
}
