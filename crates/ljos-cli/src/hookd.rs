//! One admission point for `ljos hook`. Every tool call on a host used to
//! start a full hook process at once, so a burst of thirty calls from six
//! seats was thirty processes contending for the same CPUs and memory.
//! `ljos hookd`, one per user, hands out a fixed number of slots over a
//! unix socket, in the order the calls asked. A gate that gets no slot
//! is judged in this process: the queue allows, it does not deny.
//!
//! The judging stays in the calling process. The guard reads that
//! process's parent, session and cgroup to tell the runner's call from a
//! tool's, and a server judging on its behalf would have to take the
//! caller's word for all of them.
//!
//! When no server answers, the first call starts one. A call that still
//! meets no server takes a short lock for its own seat. Another seat's
//! lock is a different file, so a burst of seats does not queue on one
//! holder. A lock whose recorded process has exited is removed and taken
//! again. A missing server costs throughput, never the cap.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::io::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The longest a call waits for a slot. The runner's gate deadline counts
/// from the call's start, so the wait and the work share that budget.
pub const ADMIT_MS: u64 = 3_000;
/// Calls waiting at once before the next one is judged here instead.
pub const QUEUE_CAP: usize = 64;
/// A slot held this long is taken back, so a stopped call cannot keep it.
const HOLD: Duration = Duration::from_secs(10);
/// An idle server exits after this long; the next call starts another.
const IDLE: Duration = Duration::from_secs(900);
/// The timing log is cut back past this size.
const LOG_CAP: u64 = 256 * 1024;
/// The longest socket path a `sockaddr_un` takes everywhere ljos runs:
/// 104 bytes with the NUL on macOS, 108 on Linux.
const SOCKET_PATH_MAX: usize = 103;

static STARTED: OnceLock<Instant> = OnceLock::new();
static STDIN: Mutex<Option<Vec<u8>>> = Mutex::new(None);
static HELD: Mutex<Option<Held>> = Mutex::new(None);
static WAITED_MS: AtomicU64 = AtomicU64::new(0);

/// What keeps this call's turn: a slot from the server, or this seat's
/// flight lock when there was no server. Dropping it gives the turn to
/// the next call of the same seat.
enum Held {
    Slot(#[allow(dead_code)] UnixStream),
    Flight(#[allow(dead_code)] std::fs::File),
}

/// When this process started its hook call. Deadlines count from here,
/// so time spent in the queue is spent from the same budget.
#[must_use]
pub fn started() -> Instant {
    *STARTED.get_or_init(Instant::now)
}

/// What is left of `budget_ms`, counted from [`started`].
#[must_use]
pub fn left_of(budget_ms: u64) -> Duration {
    Duration::from_millis(budget_ms).saturating_sub(started().elapsed())
}

/// The stdin [`admit`] read to learn the call's event, for the hook to
/// judge. `None` when admission did not read it.
#[must_use]
pub fn take_stdin() -> Option<Vec<u8>> {
    STDIN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take()
}

/// Keep `bytes`, a payload already read from stdin, for [`admit`] and
/// the hook to read in its place.
pub(crate) fn keep_stdin(bytes: Vec<u8>) {
    *STDIN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(bytes);
}

/// Wait for this hook call's turn before any heavy start-up. Returns at
/// once for anything but a plain `ljos hook`. A gate that gets no turn
/// within [`ADMIT_MS`], or finds no server, is judged in this process.
/// That path calls policyd directly. It does not deny for the queue.
pub fn admit() {
    let _ = started();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !admitted_command(&args)
        || std::env::var_os("LJOS_IN_HOOK").is_some()
        || std::env::var("LJOS_HOOKD").is_ok_and(|v| v == "off")
    {
        return;
    }
    let bytes = match take_stdin() {
        Some(bytes) => bytes,
        None => {
            let mut bytes = Vec::new();
            if std::io::stdin().read_to_end(&mut bytes).is_err() {
                return;
            }
            bytes
        }
    };
    let event = flag_value(&args, "--event");
    if !args.iter().any(|a| a == "--prompt") {
        if let Some(code) = crate::answer_cursor_read_bytes(&bytes) {
            std::process::exit(code);
        }
    }
    let input = String::from_utf8_lossy(&bytes).into_owned();
    *STDIN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(bytes);
    // These two events are judged on preToolUse. Answer them before a
    // slot, so a slow server cannot turn an allow into exit 2.
    // The direct path has already loaded the seat env. A promoted rule
    // may still ask the pack once. Record the call first: a bare seat
    // binds the conversation from that record after this process exits.
    if !args.iter().any(|a| a == "--prompt") {
        if let Some((output, code)) = crate::cursor_side_answer(&input, event.as_deref()) {
            let mut call = crate::hook_call_as(&input, event.as_deref());
            crate::bind_hook_call(&input, &mut call);
            let _ = crate::subagent::note_hook_call(&input, &call.event);
            std::process::exit(crate::emit_side_answer(
                &input,
                event.as_deref(),
                &output,
                code,
            ));
        }
    }
    let prompt_flag = args.iter().any(|a| a == "--prompt");
    let call_event = if prompt_flag {
        "UserPromptSubmit".to_string()
    } else {
        crate::hook_call_as(&input, event.as_deref()).event
    };
    let gate = !prompt_flag && crate::is_gate_event(&call_event);
    let slow = is_slow_event(&call_event, prompt_flag);
    if crate::runtime_records().is_none() {
        return;
    }
    match wait_turn(slow) {
        Ok((held, waited)) => {
            WAITED_MS.store(waited, Ordering::Relaxed);
            *HELD
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(held);
        }
        Err(why) => {
            note_time("allowed", started().elapsed(), Duration::ZERO);
            say!("ljos hook: hook queue: {why}; the call is judged in this process");
            let _ = (gate, input, event);
        }
    }
}

/// Give this call's turn to the next one and log how long the call took.
/// The gate's answer calls this once it is written.
pub fn release() {
    let held = HELD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take();
    if held.is_some() {
        let waited = Duration::from_millis(WAITED_MS.load(Ordering::Relaxed));
        note_time("hook", started().elapsed(), waited);
    }
}

/// Whether `args` (after the program name) are a hook call that reads a
/// payload and answers it. The git, runner and judge-worker forms,
/// `--text` and the queue's own verbs are not admitted here.
fn admitted_command(args: &[String]) -> bool {
    if args.first().map(String::as_str) != Some("hook") {
        return false;
    }
    !args.iter().skip(1).any(|a| {
        let name = a.split('=').next().unwrap_or(a);
        matches!(
            name,
            "--text"
                | "--git-commit"
                | "--git-hook"
                | "--brief-once"
                | "--runner"
                | "--drain"
                | "--apply-book"
                | "--finish-session"
                | "--judge-worker"
                | "-h"
                | "--help"
        )
    })
}

fn flag_value(args: &[String], flag: &str) -> Option<String> {
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        if arg == flag {
            return it.next().cloned();
        }
        if let Some(value) = arg.strip_prefix(flag).and_then(|r| r.strip_prefix('=')) {
            return Some(value.to_string());
        }
    }
    None
}

/// The runtime directory, made private when missing.
fn run_dir() -> PathBuf {
    let dir = crate::runtime_dir();
    if !dir.exists() {
        use std::os::unix::fs::DirBuilderExt as _;
        let _ = std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir);
    }
    dir
}

fn parse_count(raw: Option<&str>) -> Option<usize> {
    raw.and_then(|text| text.trim().parse::<u64>().ok())
        .and_then(|n| usize::try_from(n).ok())
}

/// `LJOS_HOOK_SLOTS` as a count. Zero and other text stay at the CPU
/// count, from 4 to 16.
#[must_use]
pub(crate) fn slots_counted(raw: Option<&str>) -> crate::Counted {
    match parse_count(raw).filter(|n| *n > 0) {
        Some(n) => crate::Counted::Used(u64::try_from(n).unwrap_or(u64::MAX)),
        None => crate::Counted::Ignored(u64::try_from(slot_fallback()).unwrap_or(4)),
    }
}

fn slot_fallback() -> usize {
    std::thread::available_parallelism()
        .map_or(4, std::num::NonZeroUsize::get)
        .clamp(4, 16)
}

/// `LJOS_HOOK_QUEUE` as a count. Other text stays at [`QUEUE_CAP`].
/// `0` is kept.
#[must_use]
pub(crate) fn queue_counted(raw: Option<&str>) -> crate::Counted {
    match parse_count(raw) {
        Some(n) => crate::Counted::Used(u64::try_from(n).unwrap_or(u64::MAX)),
        None => crate::Counted::Ignored(u64::try_from(QUEUE_CAP).unwrap_or(64)),
    }
}

fn admit_budget() -> Duration {
    Duration::from_millis(admit_from(std::env::var("LJOS_HOOK_ADMIT_MS").ok().as_deref()).value())
}

/// `LJOS_HOOK_ADMIT_MS` as milliseconds. Other text stays at
/// [`ADMIT_MS`] cut by half of [`crate::HOOK_WALL_BUDGET_MS`], leaving room
/// for the guard verdict inside the wall budget. `0` is kept.
#[must_use]
pub(crate) fn admit_from(raw: Option<&str>) -> crate::Counted {
    crate::counted_u64(raw, ADMIT_MS.min(crate::HOOK_WALL_BUDGET_MS / 2))
}

/// Whether a hook event runs long pack/audit work and should use the separate
/// slow lane (`hookd-slow.sock`) so bursts of prompts or stops cannot starve
/// fast `PreToolUse`/`PostToolUse` tool gates on `hookd.sock`.
fn is_slow_event(event: &str, prompt_flag: bool) -> bool {
    prompt_flag
        || matches!(
            event,
            "Stop" | "SubagentStop" | "UserPromptSubmit" | "PostToolUseFailure" | "SessionStart"
        )
}

enum Ask {
    NoServer,
    Refused(String),
}

/// A turn from the server, or with no server, this seat's flight lock.
/// The error says why no turn came within the budget.
fn wait_turn(slow: bool) -> Result<(Held, u64), String> {
    let dir = run_dir();
    let sock = dir.join("hookd.sock");
    let slow_sock = dir.join("hookd-slow.sock");
    let deadline = started() + admit_budget();
    // No server can listen on a path this long; do not wait for one.
    if sock.as_os_str().len() > SOCKET_PATH_MAX {
        return flight(&dir, deadline);
    }
    let use_slow = slow && slow_sock.as_os_str().len() <= SOCKET_PATH_MAX;
    let ask_lane = || -> Result<(Held, u64), Ask> {
        if use_slow {
            match ask(&slow_sock, deadline) {
                Err(Ask::NoServer) => ask(&sock, deadline),
                other => other,
            }
        } else {
            ask(&sock, deadline)
        }
    };
    match ask_lane() {
        Ok(turn) => return Ok(turn),
        Err(Ask::Refused(why)) => return Err(why),
        Err(Ask::NoServer) => {}
    }
    // The start lock is dropped before the flight lock. Holding it for the
    // flight wait kept every other seat from starting a server.
    let from_server = {
        let _starting = start_server(&dir);
        let retry_until = (Instant::now() + Duration::from_millis(200)).min(deadline);
        let mut outcome = None;
        let mut backoff_ms = 1u64;
        while Instant::now() < retry_until {
            std::thread::sleep(Duration::from_millis(backoff_ms));
            backoff_ms = (backoff_ms * 2).min(5);
            match ask_lane() {
                Ok(turn) => {
                    outcome = Some(Ok(turn));
                    break;
                }
                Err(Ask::Refused(why)) => {
                    outcome = Some(Err(why));
                    break;
                }
                Err(Ask::NoServer) => {}
            }
        }
        outcome
    };
    if let Some(done) = from_server {
        return done;
    }
    flight(&dir, deadline)
}

fn hookd_capnp_path(sock: &Path) -> PathBuf {
    sock.with_extension("capnp")
}

fn write_capnp_marker(sock: &Path, ino: u64) {
    let path = hookd_capnp_path(sock);
    if let Some(mut file) = open_lock(&path) {
        let _ = file.set_len(0);
        let _ = file.write_all(format!("{ino}\n").as_bytes());
    }
}

fn server_supports_capnp(sock: &Path) -> bool {
    if let Ok(raw) = std::env::var("LJOS_HOOKD_WIRE") {
        let mode = raw.trim();
        if mode.eq_ignore_ascii_case("text") || mode.eq_ignore_ascii_case("legacy") {
            return false;
        }
        if mode.eq_ignore_ascii_case("capnp") {
            return true;
        }
    }
    let Some(sock_ino) = std::fs::metadata(sock).ok().map(|m| m.ino()) else {
        return false;
    };
    let mut buf = [0u8; 64];
    let Ok(mut f) = std::fs::File::open(hookd_capnp_path(sock)) else {
        return false;
    };
    let Ok(n) = f.read(&mut buf) else {
        return false;
    };
    std::str::from_utf8(&buf[..n])
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .is_some_and(|advertised| advertised == sock_ino)
}

enum ParsedReply {
    Go(u64),
    Refused(String),
    NoServer,
}

fn parse_text_reply(raw: &[u8]) -> ParsedReply {
    let line = String::from_utf8_lossy(raw);
    let mut words = line.split_whitespace();
    match (words.next(), words.next()) {
        (Some("go"), waited) => ParsedReply::Go(waited.and_then(|w| w.parse().ok()).unwrap_or(0)),
        (Some("full"), waiting) => ParsedReply::Refused(format!(
            "{} hook calls are already waiting for a slot",
            waiting.unwrap_or("too many")
        )),
        _ => ParsedReply::Refused(format!(
            "no slot came free within {} ms",
            admit_budget().as_millis()
        )),
    }
}

fn ask(sock: &Path, deadline: Instant) -> Result<(Held, u64), Ask> {
    let mut stream = UnixStream::connect(sock).map_err(|_| Ask::NoServer)?;
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err(Ask::Refused(format!(
            "no slot within {} ms",
            admit_budget().as_millis()
        )));
    }
    // The server answers `late` at the deadline itself; the margin is for
    // a server that stopped answering.
    let _ = stream.set_read_timeout(Some(left + Duration::from_millis(250)));
    let wait_ms = u64::try_from(left.as_millis()).unwrap_or(u64::MAX);
    if server_supports_capnp(sock) {
        let payload = crate::wire::encode_hookd_request(wait_ms).map_err(|_| Ask::NoServer)?;
        crate::wire::write_frame(&mut stream, &payload).map_err(|_| Ask::NoServer)?;
    } else {
        writeln!(stream, "wait {wait_ms}").map_err(|_| Ask::NoServer)?;
    }
    let parsed = {
        let mut reader = BufReader::with_capacity(256, &mut stream);
        let mut first = [0u8; 1];
        match reader.read(&mut first) {
            // A server that went away before it answered: the remaining
            // budget goes to the single-flight lock.
            Ok(0) => ParsedReply::NoServer,
            Ok(_) => {
                if first[0] == crate::wire::FRAME_MAGIC[0] {
                    let mut rest = [0u8; 3];
                    if reader.read_exact(&mut rest).is_err() {
                        ParsedReply::NoServer
                    } else {
                        let magic = [first[0], rest[0], rest[1], rest[2]];
                        if crate::wire::is_frame_magic(&magic) {
                            match crate::wire::read_frame_after_magic(&mut reader) {
                                Err(_) => ParsedReply::NoServer,
                                Ok(payload) => match crate::wire::decode_hookd_response(&payload) {
                                    Ok(crate::wire::HookdReply::Go(waited)) => {
                                        ParsedReply::Go(waited)
                                    }
                                    Ok(crate::wire::HookdReply::Full(waiting)) => {
                                        ParsedReply::Refused(format!(
                                            "{waiting} hook calls are already waiting for a slot"
                                        ))
                                    }
                                    Ok(crate::wire::HookdReply::Late) | Err(_) => {
                                        ParsedReply::Refused(format!(
                                            "no slot came free within {} ms",
                                            admit_budget().as_millis()
                                        ))
                                    }
                                },
                            }
                        } else {
                            let mut raw = magic.to_vec();
                            if reader.read_until(b'\n', &mut raw).is_err() {
                                ParsedReply::Refused(format!(
                                    "the hook server did not answer within {} ms",
                                    admit_budget().as_millis()
                                ))
                            } else {
                                parse_text_reply(&raw)
                            }
                        }
                    }
                } else {
                    let mut raw = vec![first[0]];
                    if reader.read_until(b'\n', &mut raw).is_err() {
                        ParsedReply::Refused(format!(
                            "the hook server did not answer within {} ms",
                            admit_budget().as_millis()
                        ))
                    } else {
                        parse_text_reply(&raw)
                    }
                }
            }
            Err(_) => ParsedReply::Refused(format!(
                "the hook server did not answer within {} ms",
                admit_budget().as_millis()
            )),
        }
    };
    match parsed {
        ParsedReply::Go(waited) => Ok((Held::Slot(stream), waited)),
        ParsedReply::Refused(why) => Err(Ask::Refused(why)),
        ParsedReply::NoServer => Err(Ask::NoServer),
    }
}

/// The inode, size and mtime of the file at `path`; `None` when it is gone.
fn binary_stamp(path: &Path) -> Option<(u64, u64, i64)> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.ino(), meta.len(), meta.mtime()))
}

fn open_lock(path: &Path) -> Option<std::fs::File> {
    #[expect(
        clippy::disallowed_methods,
        reason = "opens a path that is not a git hook"
    )]
    return std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(path)
        .ok();
}

fn try_flock(file: &std::fs::File) -> bool {
    loop {
        // SAFETY: flock on a descriptor `file` owns; the lock goes with it.
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            return true;
        }
        if std::io::Error::last_os_error().raw_os_error() == Some(libc::EINTR) {
            continue;
        }
        return false;
    }
}

/// Start `ljos hookd` unless another call is starting one. The returned
/// lock is held while this call waits for the socket, so a burst starts
/// one server, not one each.
fn start_server(dir: &Path) -> Option<std::fs::File> {
    use std::os::unix::process::CommandExt as _;
    let lock = open_lock(&dir.join("hookd.start"))?;
    if !try_flock(&lock) {
        return None;
    }
    let exe = crate::book_queue::ljos_exe()?;
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("hookd")
        .current_dir(crate::child_work_dir())
        .env_clear()
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    for key in [
        "PATH",
        "HOME",
        "USER",
        "XDG_RUNTIME_DIR",
        "TMPDIR",
        "LJOS_HOOK_SLOTS",
        "LJOS_HOOK_QUEUE",
    ] {
        if let Some(val) = std::env::var_os(key) {
            cmd.env(key, val);
        }
    }
    let limit = crate::open_file_scan_limit(0);
    // SAFETY: `close_inherited_files` runs first after `fork` with a bound
    // computed before `fork`, using only async-signal-safe calls and no
    // allocation. `setsid` is async-signal-safe and touches only the child.
    unsafe {
        cmd.pre_exec(move || {
            crate::close_inherited_files(-1, -1, limit);
            libc::setsid();
            Ok(())
        });
    }
    crate::background::spawn(&mut cmd).ok()?;
    Some(lock)
}

/// The seat this hook runs as, safe as one file name. A short ordinary
/// seat keeps its spelling. A name that needs folding carries a digest,
/// so two long or punctuated names do not collapse onto one flight lock.
fn seat_token() -> String {
    let raw = std::env::var("LJOS_SEAT").unwrap_or_default();
    if !raw.is_empty()
        && raw.len() <= 64
        && raw
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return raw;
    }
    if raw.is_empty() {
        return "default".to_string();
    }
    let mut prefix: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .take(32)
        .collect();
    if prefix.is_empty() {
        prefix.push_str("seat");
    }
    use sha2::Digest as _;
    let digest = hex::encode(sha2::Sha256::digest(raw.as_bytes()));
    format!("{prefix}-{}", &digest[..16])
}

/// The seat name for a one-line diagnostic, with controls kept out.
fn seat_label() -> String {
    let raw = std::env::var("LJOS_SEAT").unwrap_or_default();
    let label: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(80)
        .collect();
    if label.trim().is_empty() {
        "default".to_string()
    } else {
        label
    }
}

fn flight_path(dir: &Path) -> PathBuf {
    dir.join(format!("hookd.flight-{}", seat_token()))
}

/// Whether `pid` is still a process. `EPERM` counts as alive. A pid that
/// does not fit `pid_t`, or that the kernel does not know, is finished.
fn pid_alive(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return false;
    };
    if pid <= 0 {
        return false;
    }
    // SAFETY: signal 0 does not deliver a signal. It only asks if `pid` exists.
    if unsafe { libc::kill(pid, 0) } == 0 {
        return true;
    }
    std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
}

fn recorded_pid(path: &Path) -> Option<u32> {
    let text = std::fs::read_to_string(path).ok()?;
    text.split_whitespace().next()?.parse().ok()
}

/// Take `path` when it is free, or when the process that wrote its pid has
/// exited. A finished holder is unlinked first, so a descriptor left open
/// in some other process does not keep the old inode's lock on this path.
/// `None` when a live holder still has it. The try does not wait.
fn take_flight(path: &Path) -> Option<std::fs::File> {
    if recorded_pid(path).is_some_and(|pid| !pid_alive(pid)) {
        let _ = std::fs::remove_file(path);
    }
    let mut file = open_lock(path)?;
    if !try_flock(&file) {
        return None;
    }
    let _ = file.set_len(0);
    let _ = file.write_all(format!("{}\n", std::process::id()).as_bytes());
    Some(file)
}

fn flight(dir: &Path, deadline: Instant) -> Result<(Held, u64), String> {
    let asked = Instant::now();
    let path = flight_path(dir);
    let mut backoff_ms = 1u64;
    loop {
        if let Some(file) = take_flight(&path) {
            let waited = u64::try_from(asked.elapsed().as_millis()).unwrap_or(u64::MAX);
            return Ok((Held::Flight(file), waited));
        }
        if Instant::now() >= deadline {
            let holder = match recorded_pid(&path) {
                Some(pid) => format!(
                    "process {pid}; wait for it to finish, or run `ljos doctor --fix` after it exits"
                ),
                None => {
                    "an unknown process; run `ljos doctor --fix` to move a stale lock aside"
                        .to_string()
                }
            };
            return Err(format!(
                "no hook server, and the flight lock for seat {} stayed taken for {} ms by {holder}",
                seat_label(),
                admit_budget().as_millis(),
            ));
        }
        std::thread::sleep(Duration::from_millis(backoff_ms));
        backoff_ms = (backoff_ms * 2).min(5);
    }
}

/// How many hook calls may run at once: `LJOS_HOOK_SLOTS`, else the CPU
/// count between 4 and 16.
fn slots() -> usize {
    usize::try_from(slots_counted(std::env::var("LJOS_HOOK_SLOTS").ok().as_deref()).value())
        .unwrap_or_else(|_| slot_fallback())
}

fn queue_cap() -> usize {
    usize::try_from(queue_counted(std::env::var("LJOS_HOOK_QUEUE").ok().as_deref()).value())
        .unwrap_or(QUEUE_CAP)
}

/// Whether another accepted connection may wait for a worker.
///
/// `pending` is the queue length before this connection. At `cap` the
/// caller answers `full` and drops the socket. The gate's own waiter cap
/// is behind this queue; without the check a burst holds a stream for
/// every connection the process can accept.
fn admit_pending(pending: usize, cap: usize) -> bool {
    cap > 0 && pending < cap
}

/// Tell the caller the queue is full, in the text reply both wires parse.
fn reject_full(mut stream: &UnixStream, waiting: usize) {
    let _ = stream.set_write_timeout(Some(Duration::from_millis(200)));
    let _ = writeln!(stream, "full {waiting}");
}

/// Per-waiter wakeup slot for O(1) targeted FIFO handoff (no thundering herd).
/// Lock order: always `Turns` before `Waiter::granted`.
struct Waiter {
    granted: Mutex<bool>,
    ready: Condvar,
}

impl Waiter {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            granted: Mutex::new(false),
            ready: Condvar::new(),
        })
    }
}

struct Turns {
    running: usize,
    queue: std::collections::VecDeque<Arc<Waiter>>,
    last: Instant,
}

struct Gate {
    turns: Mutex<Turns>,
    slots: usize,
    cap: usize,
}

/// Discard the peer's bytes until it closes, errors, or `deadline`.
/// Each read waits only for the time still left, so an interrupted read
/// is tried again against that same deadline and does not start the hold
/// over.
fn drain_held(stream: &UnixStream, deadline: Instant) {
    let mut buf = [0u8; 256];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        let _ = stream.set_read_timeout(Some(left));
        match (&mut &*stream).read(&mut buf) {
            Ok(0) => break,
            Ok(_) => {}
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
}

impl Gate {
    fn new(slots: usize, cap: usize) -> Self {
        Self {
            turns: Mutex::new(Turns {
                running: 0,
                queue: std::collections::VecDeque::new(),
                last: Instant::now(),
            }),
            slots,
            cap,
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Turns> {
        self.turns
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn idle(&self) -> bool {
        let turns = self.lock();
        turns.running == 0 && turns.queue.is_empty() && turns.last.elapsed() > IDLE
    }

    /// No call holds a slot or waits for one.
    fn drained(&self) -> bool {
        let turns = self.lock();
        turns.running == 0 && turns.queue.is_empty()
    }

    /// Hand one freed slot directly to the head waiter in FIFO order.
    fn grant_next(&self, turns: &mut Turns) {
        while turns.running < self.slots {
            let Some(next) = turns.queue.pop_front() else {
                break;
            };
            turns.running += 1;
            let mut g = next
                .granted
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *g = true;
            drop(g);
            next.ready.notify_one();
        }
    }

    /// One call: queue it, hand it a slot in order, and take the slot back
    /// when the caller closes the socket, exits or holds it past [`HOLD`].
    /// Speaks framed Cap'n Proto (`LJCP`) when the client opens with that
    /// magic prefix, and falls back to legacy line text otherwise.
    fn serve(&self, stream: &UnixStream) {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
        let Some((raw_ms, capnp_wire)) = read_hookd_request(stream) else {
            return;
        };
        let ms = raw_ms.min(crate::CURSOR_GATE_DEADLINE_MS);
        let asked = Instant::now();
        let deadline = asked + Duration::from_millis(ms);

        let waiter = {
            let mut turns = self.lock();
            turns.last = asked;
            if turns.running < self.slots && turns.queue.is_empty() {
                turns.running += 1;
                None
            } else if turns.queue.len() >= self.cap {
                let waiting = turns.queue.len();
                drop(turns);
                let _ = write_hookd_reply(
                    stream,
                    capnp_wire,
                    crate::wire::HookdReply::Full(u64::try_from(waiting).unwrap_or(u64::MAX)),
                );
                return;
            } else {
                let w = Waiter::new();
                turns.queue.push_back(Arc::clone(&w));
                Some(w)
            }
        };

        if let Some(waiter) = waiter {
            let mut granted = {
                let mut g = waiter
                    .granted
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                while !*g {
                    let left = deadline.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        break;
                    }
                    g = waiter
                        .ready
                        .wait_timeout(g, left)
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .0;
                }
                *g
            };
            if !granted {
                // Re-acquire in global lock order (`turns` then `waiter.granted`)
                // so a concurrent grant is never leaked.
                let mut turns = self.lock();
                granted = *waiter
                    .granted
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if !granted {
                    turns.queue.retain(|w| !Arc::ptr_eq(w, &waiter));
                    drop(turns);
                    let _ = write_hookd_reply(stream, capnp_wire, crate::wire::HookdReply::Late);
                    return;
                }
                // Granted just as the deadline expired: release it cleanly to
                // the next waiter if already past the deadline.
                if Instant::now() >= deadline {
                    turns.running -= 1;
                    turns.last = Instant::now();
                    self.grant_next(&mut turns);
                    drop(turns);
                    let _ = write_hookd_reply(stream, capnp_wire, crate::wire::HookdReply::Late);
                    return;
                }
            }
        }

        let waited = u64::try_from(asked.elapsed().as_millis()).unwrap_or(u64::MAX);
        if write_hookd_reply(stream, capnp_wire, crate::wire::HookdReply::Go(waited)).is_ok() {
            // One deadline for every read. Interrupted is tried again
            // against the time left. End of file and a real error,
            // including the hold timeout, still release the slot.
            drain_held(stream, Instant::now() + HOLD);
        }
        let mut turns = self.lock();
        turns.running -= 1;
        turns.last = Instant::now();
        self.grant_next(&mut turns);
    }
}

fn read_hookd_request(stream: &UnixStream) -> Option<(u64, bool)> {
    let mut reader = BufReader::new(stream);
    let mut first = [0u8; 1];
    if reader.read_exact(&mut first).is_err() {
        return None;
    }
    if first[0] == crate::wire::FRAME_MAGIC[0] {
        let mut rest = [0u8; 3];
        if reader.read_exact(&mut rest).is_err() {
            return None;
        }
        let magic = [first[0], rest[0], rest[1], rest[2]];
        if crate::wire::is_frame_magic(&magic) {
            let payload = crate::wire::read_frame_after_magic(&mut reader).ok()?;
            let ms = crate::wire::decode_hookd_request(&payload).ok()?;
            return Some((ms, true));
        }
        let mut raw = magic.to_vec();
        let _ = reader.read_until(b'\n', &mut raw);
        let line = String::from_utf8_lossy(&raw);
        let ms = line
            .strip_prefix("wait ")
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(ADMIT_MS);
        return Some((ms, false));
    }
    let mut raw = vec![first[0]];
    if reader.read_until(b'\n', &mut raw).is_err() {
        return None;
    }
    let line = String::from_utf8_lossy(&raw);
    let ms = line
        .strip_prefix("wait ")
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(ADMIT_MS);
    Some((ms, false))
}

fn write_hookd_reply(
    mut stream: &UnixStream,
    capnp_wire: bool,
    reply: crate::wire::HookdReply,
) -> std::io::Result<()> {
    if capnp_wire {
        let payload = crate::wire::encode_hookd_response(reply)
            .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?;
        crate::wire::write_frame(&mut stream, &payload)
    } else {
        match reply {
            crate::wire::HookdReply::Go(waited) => writeln!(stream, "go {waited}"),
            crate::wire::HookdReply::Full(waiting) => writeln!(stream, "full {waiting}"),
            crate::wire::HookdReply::Late => writeln!(stream, "late"),
        }
    }
}

#[cfg(target_os = "linux")]
fn same_user(stream: &UnixStream) -> bool {
    let mut cred = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut len = libc::socklen_t::try_from(std::mem::size_of::<libc::ucred>()).unwrap_or(0);
    // SAFETY: SO_PEERCRED writes one ucred into `cred`, of `len` bytes.
    let rc = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            std::ptr::addr_of_mut!(cred).cast(),
            &mut len,
        )
    };
    // SAFETY: geteuid only reads the process identity.
    rc == 0 && cred.uid == unsafe { libc::geteuid() }
}

#[cfg(target_os = "macos")]
fn same_user(stream: &UnixStream) -> bool {
    let mut uid: libc::uid_t = 0;
    let mut gid: libc::gid_t = 0;
    // SAFETY: getpeereid writes the peer's euid and egid into the two locals.
    let rc = unsafe { libc::getpeereid(stream.as_raw_fd(), &mut uid, &mut gid) };
    // SAFETY: geteuid only reads the process identity.
    rc == 0 && uid == unsafe { libc::geteuid() }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn same_user(_stream: &UnixStream) -> bool {
    true
}

fn bind_socket(sock: &Path) -> std::io::Result<(UnixListener, u64)> {
    let _ = std::fs::remove_file(sock);
    let listener = UnixListener::bind(sock)?;
    #[expect(
        clippy::disallowed_methods,
        reason = "sets the mode of a path that is not a git hook"
    )]
    let _ = std::fs::set_permissions(sock, std::fs::Permissions::from_mode(0o600));
    let ino = std::fs::metadata(sock).map(|m| m.ino()).unwrap_or(0);
    write_capnp_marker(sock, ino);
    Ok((listener, ino))
}

/// Accept loop backed by a reusable bounded worker pool: avoids per-connection
/// OS thread creation under hook bursts while keeping idle workers capped.
fn run_listener(listener: UnixListener, gate: Arc<Gate>, thread_name: &'static str) {
    struct PoolState {
        pending: std::collections::VecDeque<UnixStream>,
        workers: usize,
        idle: usize,
    }
    let max_workers = gate.slots.saturating_add(gate.cap).saturating_add(8);
    let pool = Arc::new((
        Mutex::new(PoolState {
            pending: std::collections::VecDeque::new(),
            workers: 0,
            idle: 0,
        }),
        Condvar::new(),
    ));
    for conn in listener.incoming() {
        let Ok(stream) = conn else { continue };
        if !same_user(&stream) {
            continue;
        }
        let (lock, cv) = &*pool;
        let spawn = {
            let mut st = lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if !admit_pending(st.pending.len(), gate.cap) {
                drop(st);
                reject_full(&stream, gate.cap);
                continue;
            }
            st.pending.push_back(stream);
            if st.idle > 0 {
                cv.notify_one();
                false
            } else if st.workers < max_workers {
                st.workers += 1;
                true
            } else {
                cv.notify_one();
                false
            }
        };
        if spawn {
            let gate = Arc::clone(&gate);
            let pool = Arc::clone(&pool);
            if std::thread::Builder::new()
                .name(thread_name.into())
                .stack_size(128 * 1024)
                .spawn(move || {
                    let (lock, cv) = &*pool;
                    loop {
                        let stream = {
                            let mut st = lock
                                .lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner);
                            let mut task = st.pending.pop_front();
                            if task.is_none() {
                                st.idle += 1;
                                let (mut st2, _) = cv
                                    .wait_timeout(st, Duration::from_secs(30))
                                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                                st2.idle = st2.idle.saturating_sub(1);
                                task = st2.pending.pop_front();
                                if task.is_none() {
                                    st2.workers = st2.workers.saturating_sub(1);
                                    return;
                                }
                            }
                            task
                        };
                        if let Some(stream) = stream {
                            gate.serve(&stream);
                        }
                    }
                })
                .is_err()
            {
                let mut st = lock
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                st.workers = st.workers.saturating_sub(1);
            }
        }
    }
}

/// `ljos hookd`: hand out fast tool-gate hook slots on `hookd.sock` and slow
/// prompt/stop hook slots on `hookd-slow.sock` in the runtime directory until
/// idle (or indefinitely with `--stay`, for a supervised user service). A
/// second server finds the lock taken and exits 0, so starting one is safe at
/// any time. The server also exits when its socket is removed or replaced, or
/// when its installed binary is replaced and both lanes have drained.
#[must_use]
pub fn serve() -> i32 {
    let stay = std::env::args_os().skip(2).any(|a| a == "--stay");
    let dir = match crate::runtime_dir_for("the hook server's socket") {
        Ok(dir) => dir,
        Err(e) => {
            say!("ljos hookd: {e:#}");
            return 1;
        }
    };
    let Some(lock) = open_lock(&dir.join("hookd.lock")) else {
        say!(
            "ljos hookd: cannot open {}",
            dir.join("hookd.lock").display()
        );
        return 1;
    };
    if !try_flock(&lock) {
        return 0;
    }
    let slot_count = slots();
    let cap = queue_cap();
    let gate = Arc::new(Gate::new(slot_count, cap));
    let slow_gate = Arc::new(Gate::new(slot_count, cap));

    // Bind the slow lane before the fast lane so any caller waiting on
    // `hookd.sock` sees both sockets ready.
    let slow_sock = dir.join("hookd-slow.sock");
    let has_slow = if slow_sock.as_os_str().len() <= SOCKET_PATH_MAX {
        match bind_socket(&slow_sock) {
            Ok((slow_listener, _)) => {
                let slow_gate = Arc::clone(&slow_gate);
                let _ = std::thread::Builder::new()
                    .name("hookd-slow-accept".into())
                    .spawn(move || run_listener(slow_listener, slow_gate, "hookd-slow"));
                true
            }
            Err(_) => false,
        }
    } else {
        false
    };

    let sock = dir.join("hookd.sock");
    let (listener, ino) = match bind_socket(&sock) {
        Ok(bound) => bound,
        Err(e) => {
            if has_slow {
                let _ = std::fs::remove_file(&slow_sock);
                let _ = std::fs::remove_file(hookd_capnp_path(&slow_sock));
            }
            say!("ljos hookd: cannot listen on {}: {e}", sock.display());
            return 1;
        }
    };
    // The binary this server runs. An install replaces the file under its
    // path; the server then exits as soon as no call holds or waits for a
    // slot, and the next call starts one from the installed binary.
    let exe = std::env::current_exe().ok();
    let exe_stamp = exe.as_deref().and_then(binary_stamp);
    {
        let gate = Arc::clone(&gate);
        let slow_gate = Arc::clone(&slow_gate);
        let sock = sock.clone();
        let slow_sock = has_slow.then_some(slow_sock);
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(2));
            if !std::fs::metadata(&sock).is_ok_and(|m| m.ino() == ino) {
                if let Some(slow) = &slow_sock {
                    let _ = std::fs::remove_file(slow);
                    let _ = std::fs::remove_file(hookd_capnp_path(slow));
                }
                std::process::exit(0);
            }
            let replaced = exe
                .as_deref()
                .is_some_and(|path| binary_stamp(path) != exe_stamp);
            let idle = !stay && gate.idle() && slow_gate.idle();
            let drained = gate.drained() && slow_gate.drained();
            if idle || (replaced && drained) {
                let _ = std::fs::remove_file(&sock);
                let _ = std::fs::remove_file(hookd_capnp_path(&sock));
                if let Some(slow) = &slow_sock {
                    let _ = std::fs::remove_file(slow);
                    let _ = std::fs::remove_file(hookd_capnp_path(slow));
                }
                std::process::exit(0);
            }
        });
    }
    run_listener(listener, gate, "hookd-call");
    drop(lock);
    0
}

fn times_path() -> PathBuf {
    crate::runtime_dir().join("hook-times.log")
}

/// Append one timing row: `kind`, the unix time, the call's duration and
/// the time it waited on a lock, in milliseconds. `kind` is `hook` for an
/// answered call, `refused` for one the queue turned away and `book` for
/// a bookkeeping job.
pub fn note_time(kind: &str, took: Duration, waited: Duration) {
    let path = times_path();
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > LOG_CAP) {
        #[expect(
            clippy::disallowed_methods,
            reason = "renames a path that is not a git hook"
        )]
        let _ = std::fs::rename(&path, path.with_extension("log.1"));
    }
    let Some(mut file) = open_lock(&path) else {
        return;
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    // One write per line: calls append at once, and a short O_APPEND
    // write is not split by another writer's.
    let line = format!("{kind} {now} {} {}\n", took.as_millis(), waited.as_millis());
    let _ = file.write_all(line.as_bytes());
}

/// The 95th percentile of `values`, or `None` when there are none.
fn p95(values: &mut [u64]) -> Option<u64> {
    if values.is_empty() {
        return None;
    }
    let rank = (values.len() * 95).div_ceil(100).max(1) - 1;
    let (_, nth, _) = values.select_nth_unstable(rank);
    Some(*nth)
}

/// Hook latency and lock waits from the timing log, for `ljos doctor`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Timings {
    pub calls: usize,
    pub p95_ms: Option<u64>,
    pub admit_p95_ms: Option<u64>,
    pub refused: usize,
    pub book_jobs: usize,
    pub book_lock_p95_ms: Option<u64>,
}

/// [`Timings`] from the log text.
#[must_use]
pub fn timings_of(text: &str) -> Timings {
    let mut took = Vec::new();
    let mut admit = Vec::new();
    let mut book = Vec::new();
    let mut refused = 0;
    for line in text.lines() {
        let mut words = line.split_whitespace();
        let kind = words.next();
        let _at = words.next();
        let (Some(ms), Some(wait)) = (
            words.next().and_then(|w| w.parse::<u64>().ok()),
            words.next().and_then(|w| w.parse::<u64>().ok()),
        ) else {
            continue;
        };
        match kind {
            Some("hook") => {
                took.push(ms);
                admit.push(wait);
            }
            Some("refused") => refused += 1,
            Some("book") => book.push(wait),
            _ => {}
        }
    }
    Timings {
        calls: took.len(),
        p95_ms: p95(&mut took),
        admit_p95_ms: p95(&mut admit),
        refused,
        book_jobs: book.len(),
        book_lock_p95_ms: p95(&mut book),
    }
}

/// The doctor's line for hook latency and lock waits.
#[must_use]
pub fn timings_line() -> String {
    let path = times_path();
    let mut text = std::fs::read_to_string(path.with_extension("log.1")).unwrap_or_default();
    text.push_str(&std::fs::read_to_string(&path).unwrap_or_default());
    let t = timings_of(&text);
    let ms = |v: Option<u64>| v.map_or_else(|| "-".to_string(), |v| format!("{v} ms"));
    if t.calls == 0 && t.refused == 0 && t.book_jobs == 0 {
        return "no hook calls timed yet".to_string();
    }
    format!(
        "p95 {} over {} gate calls; queue wait p95 {}; {} refused by the queue; \
         book lock wait p95 {} over {} jobs",
        ms(t.p95_ms),
        t.calls,
        ms(t.admit_p95_ms),
        t.refused,
        ms(t.book_lock_p95_ms),
        t.book_jobs
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hook_accept_queue_stops_at_its_cap() {
        let _env_read = crate::test_env_read_lock();
        assert!(admit_pending(0, 2));
        assert!(admit_pending(1, 2));
        assert!(!admit_pending(2, 2));
        assert!(!admit_pending(8, 1));
        assert!(!admit_pending(0, 0));
    }

    #[test]
    fn a_full_hook_queue_answers_full_and_closes() {
        let _env_read = crate::test_env_read_lock();
        let (client, server) = UnixStream::pair().unwrap();
        // Set the timeout while both ends are connected. A closed peer
        // can make setsockopt return EINVAL on macOS.
        client
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        reject_full(&server, 64);
        drop(server);
        let mut reader = BufReader::new(client);
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert_eq!(line, "full 64\n");
        assert_eq!(reader.read_line(&mut line).unwrap(), 0);
    }

    #[test]
    fn only_a_plain_hook_is_admitted() {
        let _env_read = crate::test_env_read_lock();
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
        assert!(admitted_command(&args(&["hook"])));
        assert!(admitted_command(&args(&["hook", "--event", "PreToolUse"])));
        assert!(admitted_command(&args(&["hook", "--prompt"])));
        assert!(!admitted_command(&args(&["hook", "--git-commit"])));
        assert!(!admitted_command(&args(&["hook", "--runner=gemini"])));
        assert!(!admitted_command(&args(&["hook", "--drain"])));
        assert!(!admitted_command(&args(&[
            "hook",
            "--finish-session",
            "job.json"
        ])));
        assert!(!admitted_command(&args(&["note", "x"])));
        assert!(!admitted_command(&args(&[])));
    }

    #[test]
    fn the_event_flag_reads_both_spellings() {
        let _env_read = crate::test_env_read_lock();
        let args = |v: &[&str]| v.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
        assert_eq!(
            flag_value(&args(&["hook", "--event", "Stop"]), "--event").as_deref(),
            Some("Stop")
        );
        assert_eq!(
            flag_value(&args(&["hook", "--event=Stop"]), "--event").as_deref(),
            Some("Stop")
        );
        assert_eq!(flag_value(&args(&["hook"]), "--event"), None);
    }

    #[test]
    fn timings_read_p95_and_waits_from_the_log() {
        let _env_read = crate::test_env_read_lock();
        let mut text = String::new();
        for ms in 1..=100 {
            text.push_str(&format!("hook 0 {ms} {}\n", ms / 10));
        }
        text.push_str("refused 0 3000 0\nbook 0 40 900\nbook 0 10 5\ngarbage\n");
        let t = timings_of(&text);
        assert_eq!(t.calls, 100);
        assert_eq!(t.p95_ms, Some(95));
        assert_eq!(t.admit_p95_ms, Some(9));
        assert_eq!(t.refused, 1);
        assert_eq!(t.book_jobs, 2);
        assert_eq!(t.book_lock_p95_ms, Some(900));
        assert_eq!(timings_of(""), Timings::default());
    }

    #[test]
    fn a_full_queue_and_a_late_turn_are_refused_in_order() {
        let _env_read = crate::test_env_read_lock();
        let gate = Arc::new(Gate::new(1, 1));
        let pair = || UnixStream::pair().unwrap();
        let call = |gate: &Arc<Gate>, ms: u64| {
            let (mine, theirs) = pair();
            let gate = Arc::clone(gate);
            std::thread::spawn(move || gate.serve(&theirs));
            writeln!(&mut &mine, "wait {ms}").unwrap();
            mine.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            let mut line = String::new();
            BufReader::new(mine.try_clone().unwrap())
                .read_line(&mut line)
                .expect("hook slot hung");
            (mine, line)
        };
        let (first, said) = call(&gate, 1000);
        assert!(said.starts_with("go "), "{said}");
        let (mine, theirs) = pair();
        {
            let gate = Arc::clone(&gate);
            std::thread::spawn(move || gate.serve(&theirs));
        }
        writeln!(&mut &mine, "wait 2000").unwrap();
        std::thread::sleep(Duration::from_millis(100));
        let (_third, said) = call(&gate, 1000);
        assert_eq!(said.trim(), "full 1");
        drop(first);
        mine.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut line = String::new();
        BufReader::new(mine.try_clone().unwrap())
            .read_line(&mut line)
            .expect("queued slot hung");
        assert!(line.starts_with("go "), "{line}");
        let (_late, said) = call(&gate, 50);
        assert_eq!(said.trim(), "late");
    }

    #[test]
    fn a_finished_holder_loses_the_flight_lock() {
        let _env_read = crate::test_env_read_lock();
        let dir = std::env::temp_dir().join(format!("ljos-flight-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("hookd.flight-gone");
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let pid = child.id();
        child.kill().unwrap();
        let _ = child.wait();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&path, format!("{pid}\n")).unwrap();
        let leaked = std::fs::File::open(&path).unwrap();
        assert!(try_flock(&leaked), "the test could not hold the old inode");
        let took = take_flight(&path).expect("a finished holder was not reclaimed");
        assert_ne!(
            recorded_pid(&path),
            Some(pid),
            "the finished pid was left as the holder"
        );
        drop(took);
        drop(leaked);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// No `SA_RESTART`: a hold read returns [`std::io::ErrorKind::Interrupted`].
    #[cfg(target_os = "linux")]
    extern "C" fn hold_signal_wakes(_: libc::c_int) {}

    /// The SIGUSR1 action this test replaced.
    #[cfg(target_os = "linux")]
    struct SavedUsr1(libc::sigaction);

    #[cfg(target_os = "linux")]
    impl Drop for SavedUsr1 {
        fn drop(&mut self) {
            // SAFETY: `0` is the SIGUSR1 disposition saved when the test started.
            unsafe {
                libc::sigaction(libc::SIGUSR1, &self.0, std::ptr::null_mut());
            }
        }
    }

    /// A peer that never closes, and a hold read interrupted over and over,
    /// still gives the slot back at [`HOLD`]. On a drain that starts the
    /// timeout again after each interrupt, this stays taken until `bound`.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_signalled_hold_still_ends_at_the_deadline() {
        let _env_read = crate::test_env_read_lock();
        // SAFETY: SIGUSR1 is installed for this test and restored on drop.
        let saved = unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = hold_signal_wakes as extern "C" fn(libc::c_int) as usize;
            libc::sigemptyset(&mut action.sa_mask);
            action.sa_flags = 0;
            let mut old: libc::sigaction = std::mem::zeroed();
            assert_eq!(
                libc::sigaction(libc::SIGUSR1, &action, &mut old),
                0,
                "SIGUSR1 was not installed"
            );
            SavedUsr1(old)
        };
        let gate = Arc::new(Gate::new(1, 1));
        let (mine, theirs) = UnixStream::pair().unwrap();
        let (tid_tx, tid_rx) = std::sync::mpsc::channel();
        let gate_call = Arc::clone(&gate);
        let server = std::thread::spawn(move || {
            // SAFETY: the id is only passed to pthread_kill for this thread.
            let tid = unsafe { libc::pthread_self() };
            let _ = tid_tx.send(tid);
            gate_call.serve(&theirs);
        });
        let tid = tid_rx.recv().expect("the hold thread did not start");
        writeln!(&mut &mine, "wait 1000").unwrap();
        mine.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut line = String::new();
        BufReader::new(mine.try_clone().unwrap())
            .read_line(&mut line)
            .expect("hook slot hung");
        assert!(line.starts_with("go "), "{line}");
        assert!(!gate.drained(), "the slot was free after go");
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop_signal = std::sync::Arc::clone(&stop);
        let signals = std::thread::spawn(move || {
            while !stop_signal.load(Ordering::Relaxed) {
                // SAFETY: `tid` is the hold thread and SIGUSR1 has a handler.
                let rc = unsafe { libc::pthread_kill(tid, libc::SIGUSR1) };
                if rc != 0 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        });
        let started = Instant::now();
        let bound = HOLD + Duration::from_secs(2);
        let mut released = None;
        while started.elapsed() <= bound {
            if gate.drained() {
                released = Some(started.elapsed());
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        stop.store(true, Ordering::Relaxed);
        let _ = signals.join();
        drop(mine);
        let _ = server.join();
        drop(saved);
        match released {
            Some(took) => assert!(
                took + Duration::from_secs(1) >= HOLD,
                "the slot was released at {} ms, before the hold deadline",
                took.as_millis()
            ),
            None => panic!(
                "the slot stayed held for {} ms, past the deadline",
                started.elapsed().as_millis()
            ),
        }
    }

    #[test]
    fn capnp_framed_gate_serves_go_full_and_late() {
        let _env_read = crate::test_env_read_lock();
        let gate = Arc::new(Gate::new(1, 1));
        let read_capnp_reply = |stream: &UnixStream| -> crate::wire::HookdReply {
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut magic = [0u8; 4];
            reader.read_exact(&mut magic).unwrap();
            assert!(crate::wire::is_frame_magic(&magic));
            let payload = crate::wire::read_frame_after_magic(&mut reader).unwrap();
            crate::wire::decode_hookd_response(&payload).unwrap()
        };
        let send_capnp_wait = |stream: &UnixStream, wait_ms: u64| {
            let mut w = stream;
            let payload = crate::wire::encode_hookd_request(wait_ms).unwrap();
            crate::wire::write_frame(&mut w, &payload).unwrap();
        };

        let (c1, s1) = UnixStream::pair().unwrap();
        let g1 = Arc::clone(&gate);
        let t1 = std::thread::spawn(move || g1.serve(&s1));
        send_capnp_wait(&c1, 500);
        assert!(matches!(
            read_capnp_reply(&c1),
            crate::wire::HookdReply::Go(_)
        ));

        let (c2, s2) = UnixStream::pair().unwrap();
        let g2 = Arc::clone(&gate);
        let t2 = std::thread::spawn(move || g2.serve(&s2));
        send_capnp_wait(&c2, 10);
        assert_eq!(read_capnp_reply(&c2), crate::wire::HookdReply::Late);
        drop(c2);
        let _ = t2.join();

        let (c3, s3) = UnixStream::pair().unwrap();
        let (c4, s4) = UnixStream::pair().unwrap();
        let g3 = Arc::clone(&gate);
        let g4 = Arc::clone(&gate);
        let t3 = std::thread::spawn(move || g3.serve(&s3));
        send_capnp_wait(&c3, 2000);
        // Wait briefly for c3 to enter the single queue slot before sending c4.
        std::thread::sleep(Duration::from_millis(20));
        let t4 = std::thread::spawn(move || g4.serve(&s4));
        send_capnp_wait(&c4, 2000);
        assert!(matches!(
            read_capnp_reply(&c4),
            crate::wire::HookdReply::Full(_)
        ));
        drop(c4);
        let _ = t4.join();
        drop(c1);
        let _ = t1.join();
        assert!(matches!(
            read_capnp_reply(&c3),
            crate::wire::HookdReply::Go(_)
        ));
        drop(c3);
        let _ = t3.join();
    }

    #[test]
    fn ask_uses_text_for_legacy_socket_and_capnp_when_advertised() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("hookd.sock");

        // Legacy/mock text listener without hookd.capnp marker: client must speak UTF-8 text.
        let listener = UnixListener::bind(&sock).unwrap();
        assert!(!server_supports_capnp(&sock));
        let legacy_server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(stream.try_clone().unwrap())
                .read_line(&mut line)
                .unwrap();
            assert!(
                line.starts_with("wait "),
                "expected text wait, got {line:?}"
            );
            writeln!(stream, "full 2").unwrap();
        });
        let res = ask(&sock, Instant::now() + Duration::from_secs(2));
        assert!(
            matches!(res, Err(Ask::Refused(ref why)) if why.contains("2 hook calls")),
            "unexpected legacy reply"
        );
        let _ = legacy_server.join();
        let _ = std::fs::remove_file(&sock);

        // Cap'n Proto-advertising listener with matching inode marker: client must speak LJCP.
        let listener = UnixListener::bind(&sock).unwrap();
        let ino = std::fs::metadata(&sock).unwrap().ino();
        write_capnp_marker(&sock, ino);
        assert!(server_supports_capnp(&sock));
        let capnp_server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let Some((ms, is_capnp)) = read_hookd_request(&stream) else {
                panic!("server failed to decode capnp request");
            };
            assert!(is_capnp, "client did not send Cap'n Proto frame");
            assert!(ms > 0);
            write_hookd_reply(&stream, true, crate::wire::HookdReply::Go(7)).unwrap();
        });
        let res = ask(&sock, Instant::now() + Duration::from_secs(2));
        assert!(matches!(res, Ok((_, 7))), "unexpected capnp reply");
        let _ = capnp_server.join();
    }

    #[test]
    fn slow_events_use_separate_lane_and_default_admit_leaves_guard_budget() {
        let _env_read = crate::test_env_read_lock();
        for fast in [
            "PreToolUse",
            "PostToolUse",
            "PreCompact",
            "TurnEnd",
            "SessionEnd",
            "beforeShellExecution",
            "beforeMCPExecution",
            "beforeReadFile",
        ] {
            assert!(!is_slow_event(fast, false), "{fast} should use fast lane");
        }
        for slow in [
            "Stop",
            "SubagentStop",
            "UserPromptSubmit",
            "PostToolUseFailure",
            "SessionStart",
        ] {
            assert!(is_slow_event(slow, false), "{slow} should use slow lane");
        }
        assert!(is_slow_event("PreToolUse", true));
        assert!((4..=16).contains(&slot_fallback()));
        assert!(
            admit_from(None).value() <= crate::HOOK_WALL_BUDGET_MS / 2,
            "default admit budget {} ms exceeds half of wall budget {} ms",
            admit_from(None).value(),
            crate::HOOK_WALL_BUDGET_MS
        );
    }
}
