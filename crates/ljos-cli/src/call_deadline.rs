//! One deadline for an external call.
//!
//! A child of vissue, git, packset, deedar, claimdag, or consensus, and a
//! lock taken the same way, stops when this runs out. `LJOS_CALL_TIMEOUT`
//! is whole seconds. Unset is 60. A few seconds in, one line names the
//! part still running. When the time is up the child and its process group
//! are killed, one line names the part and what was not written, and the
//! process exits non-zero. A guarded `vissue vote ID --json` read in
//! `ljos finish` returns the stall, and this deadline does not exit the
//! process. After [`mark_finish`], [`stop`] prints
//! [`crate::FINISH_TIMEOUT_NEXT_CLI`] on the following line. A stall that
//! `finish` returns prints that same line on its own line after the stall line,
//! unless the returned error says `Nothing was written`.
//!
//! A hook, a sitting, and a tool call keep the shorter budget they already
//! armed. Pack sockets keep theirs too.
//!
//! The tracker push wait is `push_wait().min(...)` with `wall_left()` when
//! that is armed, and with the time left from [`mark_finish`] after the
//! CLI calls it. A push still running when the wait ends stays in the
//! background, on the CLI and on MCP. After [`mark_finish`], a rejected
//! push in that wait runs its fetch, rebase, push, and commit lock on
//! that deadline. A stall there says the follow-up stopped and the
//! checkout was left clean. MCP `ljos_finish` leaves that persist
//! deadline unset. The leftover push in `finish` arms the deadline on
//! the CLI and on MCP, and a stall there is an empty string.
//! `git rebase --abort` and `git merge --abort` keep a separate allowance.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// Set for the life of an `ljos finish` process.
static FINISH: AtomicBool = AtomicBool::new(false);

/// When [`mark_finish`] ran. The first call wins.
static FINISH_AT: OnceLock<Instant> = OnceLock::new();

/// Remember that the CLI `ljos finish` is running.
///
/// The flag is set once and stays set. The start instant is recorded
/// once, and [`finish_left`] reads it. [`stop`] then prints
/// [`crate::FINISH_TIMEOUT_NEXT_CLI`] on its own line after the stall line.
pub fn mark_finish() {
    let _ = FINISH_AT.set(Instant::now());
    FINISH.store(true, Ordering::Release);
}

/// Time still left in `LJOS_CALL_TIMEOUT` since [`mark_finish`].
///
/// `None` until [`mark_finish`]. The CLI calls that from `ljos finish`.
/// MCP `ljos_finish` leaves this `None`. A spent budget is zero. The
/// tracker push wait is `push_wait().min(...)` with this leftover when
/// it is `Some`.
#[must_use]
pub fn finish_left() -> Option<Duration> {
    if !finishing() {
        return None;
    }
    let started = FINISH_AT.get()?;
    Some(timeout().saturating_sub(started.elapsed()))
}

/// Whether the CLI has called [`mark_finish`].
///
/// The CLI `ljos finish` sets the flag. MCP `ljos_finish` leaves it unset.
/// A stall that `finish` returns then prints
/// [`crate::FINISH_TIMEOUT_NEXT_CLI`] on its own line after the stall line,
/// unless the returned error says `Nothing was written`.
#[must_use]
pub fn finishing() -> bool {
    FINISH.load(Ordering::Acquire)
}

/// The bound when `LJOS_CALL_TIMEOUT` is unset.
pub const DEFAULT_SECS: u64 = 60;

/// How long a quiet call runs before one `waiting on <part>...` line.
pub const NOTICE: Duration = Duration::from_secs(3);

/// How long one external call may run.
#[must_use]
pub fn timeout() -> Duration {
    Duration::from_secs(
        call_timeout_counted(std::env::var("LJOS_CALL_TIMEOUT").ok().as_deref()).value(),
    )
}

/// `LJOS_CALL_TIMEOUT` as seconds. Zero and other text stay at [`DEFAULT_SECS`].
#[must_use]
pub(crate) fn call_timeout_counted(raw: Option<&str>) -> crate::Counted {
    crate::positive_u64(raw, DEFAULT_SECS)
}

/// The program name, without a directory.
#[must_use]
pub fn base(program: &str) -> &str {
    std::path::Path::new(program)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(program)
}

/// What the `waiting on` line names. A known part, or the program itself.
#[must_use]
pub fn waiting_label(program: &str) -> String {
    let named = part(program);
    if named == "command" {
        base(program).to_string()
    } else {
        named.to_string()
    }
}

/// The part a person waits on.
#[must_use]
pub fn part(program: &str) -> &'static str {
    match base(program) {
        "vissue" => "tracker",
        "git" => "git",
        "packset" | "packsetd" => "pack",
        "deedar" => "deed store",
        "claimdag" => "claim graph",
        "ljos-consensus" => "consensus",
        "lock" => "lock",
        "age" | "age-keygen" | "rage" | "rage-keygen" => "age",
        _ => "command",
    }
}

fn arg(args: &[impl AsRef<str>], index: usize) -> &str {
    args.get(index).map(AsRef::as_ref).unwrap_or("")
}

/// What this call did not finish.
#[must_use]
pub fn unfinished(program: &str, args: &[impl AsRef<str>]) -> &'static str {
    let verb = match base(program) {
        "git" => arg(crate::git_args::from_subcommand(args), 0),
        _ => arg(args, 0),
    };
    match (base(program), verb) {
        ("vissue", "note") => "the note was not written, so run it again",
        ("vissue", "update" | "create" | "append" | "edit") => {
            "the tracker was not written, so run it again"
        }
        ("vissue", _) => "nothing was written",
        ("git", "commit" | "add" | "merge" | "rebase" | "cherry-pick" | "am") => {
            "the commit was not written, so run it again"
        }
        ("git", "push") => "the push was not finished, so run it again",
        ("git", _) => "nothing was written",
        ("claimdag", "get" | "list" | "ready" | "") => "nothing was written",
        ("claimdag", _) => "the claim was not written, so run it again",
        ("deedar", "current" | "log" | "evidence" | "show" | "") => "nothing was written",
        ("deedar", "host") if arg(args, 1) == "accept" => {
            "the deed was not written, so run it again"
        }
        ("deedar", "host") => "nothing was written",
        ("deedar", _) => "the deed was not written, so run it again",
        ("packset" | "packsetd", "ensure" | "start" | "serve") => {
            "the pack was not started, so run it again"
        }
        ("packset" | "packsetd", _) => "nothing was written",
        ("ljos-consensus", _) => "nothing was written",
        ("age" | "age-keygen" | "rage" | "rage-keygen", _) => {
            "the seal was not written, so run it again"
        }
        ("lock", _) => "nothing was written, so run it again",
        _ => "nothing was written, so run it again",
    }
}

/// One line for a call that ran out of time.
#[must_use]
pub fn stall_line(program: &str, args: &[impl AsRef<str>], limit: Duration) -> String {
    let when = match limit.as_secs() {
        0 => "time".to_string(),
        secs => format!("{secs}s"),
    };
    format!(
        "{} did not answer in {when}; {}",
        part(program),
        unfinished(program, args)
    )
}

/// A deadline or call-cap stop, carried as the error's type.
///
/// `Display` is the stall line. A missing binary, and a refusal whose
/// text quotes `did not answer in `, are not this error.
#[derive(Debug)]
pub struct CallStall {
    line: String,
}

impl CallStall {
    /// Wrap a stall line as a typed stall error.
    #[must_use]
    pub fn new(line: String) -> Self {
        Self { line }
    }
}

impl std::fmt::Display for CallStall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.line)
    }
}

impl std::error::Error for CallStall {}

/// Payload of a timed-out [`std::io::Error`] whose source is [`CallStall`].
///
/// [`std::io::Error::source`] returns the custom error's source, not the
/// custom error. This payload's source is the stall, so
/// [`anyhow::Error::chain`] sees [`CallStall`].
#[derive(Debug)]
struct IoStall {
    stall: CallStall,
}

impl std::fmt::Display for IoStall {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.stall, f)
    }
}

impl std::error::Error for IoStall {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.stall)
    }
}

/// Build an [`anyhow::Error`] carrying [`CallStall`].
#[must_use]
pub fn stall_error(line: String) -> anyhow::Error {
    anyhow::Error::new(CallStall::new(line))
}

/// Build an [`std::io::Error`] of kind `TimedOut` carrying [`CallStall`].
///
/// [`std::io::Error::source`] is the stall, so [`is_stall`] sees it.
#[must_use]
pub fn stall_io_error(line: String) -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::TimedOut,
        IoStall {
            stall: CallStall::new(line),
        },
    )
}

/// Whether `err` carries a [`CallStall`] anywhere in its cause chain.
#[must_use]
pub fn is_stall(err: &anyhow::Error) -> bool {
    err.chain().any(|cause| cause.is::<CallStall>())
}

/// Whether `ljos finish` should print [`crate::FINISH_TIMEOUT_NEXT_CLI`]
/// after returning `err`.
#[must_use]
pub fn finish_timeout_next(err: &anyhow::Error) -> bool {
    finish_timeout_next_when(finishing(), err)
}

fn finish_timeout_next_when(is_finishing: bool, err: &anyhow::Error) -> bool {
    is_finishing && is_stall(err) && !format!("{err:#}").contains("Nothing was written")
}

/// Whether `text` is a call that ran out of time.
///
/// The old phrase `did not answer in time` and `did not answer in 60s`
/// are the same failure. A sitting and a finish tell them apart from a
/// missing program by this.
#[must_use]
pub fn stalled(text: &str) -> bool {
    text.contains("did not answer in ")
}

/// Print `waiting on <part>...` once, after [`NOTICE`].
pub fn note_waiting(part: &str, started: Instant, noted: &mut bool) {
    if *noted || started.elapsed() < NOTICE {
        return;
    }
    say!("waiting on {part}...");
    *noted = true;
}

/// Print `line` and exit 1. The child is already dead.
///
/// When [`mark_finish`] has run, [`crate::FINISH_TIMEOUT_NEXT_CLI`] follows
/// `line` on its own line.
pub fn stop(line: &str) -> ! {
    say!("{line}");
    if finishing() {
        say!("{}", crate::FINISH_TIMEOUT_NEXT_CLI);
    }
    std::process::exit(1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_names_the_tracker_and_the_unwritten_note() {
        let _env_read = crate::test_env_read_lock();
        let line = stall_line(
            "vissue",
            &["note", "demo", "hello"],
            Duration::from_secs(60),
        );
        assert_eq!(
            line,
            "tracker did not answer in 60s; the note was not written, so run it again"
        );
    }

    #[test]
    fn each_part_names_what_it_did_not_write() {
        let _env_read = crate::test_env_read_lock();
        let secs = Duration::from_secs(60);
        assert_eq!(
            stall_line("git", &["-C", "/tmp/x", "commit", "-m", "n"], secs),
            "git did not answer in 60s; the commit was not written, so run it again"
        );
        assert_eq!(
            stall_line("git", &["-C", "x", "-c", "gc.auto=0", "commit"], secs),
            "git did not answer in 60s; the commit was not written, so run it again"
        );
        assert_eq!(
            stall_line(
                "git",
                &[
                    "-C",
                    "x",
                    "-c",
                    "core.fsmonitor=false",
                    "-c",
                    "maintenance.auto=false",
                    "commit",
                ],
                secs,
            ),
            "git did not answer in 60s; the commit was not written, so run it again"
        );
        assert_eq!(
            stall_line("git", &["rev-parse", "--is-inside-work-tree"], secs),
            "git did not answer in 60s; nothing was written"
        );
        assert_eq!(
            stall_line("claimdag", &["claim", "abc"], secs),
            "claim graph did not answer in 60s; the claim was not written, so run it again"
        );
        assert_eq!(
            stall_line("claimdag", &["list"], secs),
            "claim graph did not answer in 60s; nothing was written"
        );
        assert_eq!(
            stall_line("deedar", &["current", "deed"], secs),
            "deed store did not answer in 60s; nothing was written"
        );
        assert_eq!(
            stall_line("packsetd", &["ensure"], secs),
            "pack did not answer in 60s; the pack was not started, so run it again"
        );
        assert_eq!(
            stall_line("ljos-consensus", &["settle"], secs),
            "consensus did not answer in 60s; nothing was written"
        );
        assert_eq!(
            stall_line("lock", &[] as &[&str], secs),
            "lock did not answer in 60s; nothing was written, so run it again"
        );
        assert!(stalled(&stall_line(
            "sh",
            &["-c", "sleep"],
            Duration::from_millis(400)
        )));
        assert!(stalled("sh did not answer in time"));
    }

    #[test]
    fn is_stall_matches_typed_stall_errors_through_the_chain() {
        let _env_read = crate::test_env_read_lock();
        let line = stall_line("claimdag", &["get", "demo"], Duration::from_secs(3));
        let direct = stall_error(line.clone());
        assert!(is_stall(&direct));
        assert!(is_stall(&direct.context("while finishing demo")));
        let io_err: anyhow::Error = stall_io_error(line).into();
        assert!(is_stall(&io_err));
        assert!(is_stall(&io_err.context("outer context")));

        let refusal = anyhow::anyhow!("refused: ticket says tracker did not answer in 60s");
        assert!(stalled(&format!("{refusal:#}")));
        assert!(!is_stall(&refusal));
    }

    #[test]
    fn finish_timeout_next_requires_a_typed_stall() {
        let _env_read = crate::test_env_read_lock();
        let line = stall_line("claimdag", &["get", "demo"], Duration::from_secs(3));
        let stall = stall_error(line.clone());
        assert!(finish_timeout_next_when(true, &stall));
        assert!(!finish_timeout_next_when(false, &stall));

        let nothing_written = stall_error(line).context("Nothing was written");
        assert!(!finish_timeout_next_when(true, &nothing_written));

        let refusal = anyhow::anyhow!("refused: ticket says tracker did not answer in 60s");
        assert!(!finish_timeout_next_when(true, &refusal));
    }
}
