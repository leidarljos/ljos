//! `deedar host` and `deedar evidence` inside a sitting.
//!
//! HOST_STALL, EVIDENCE_STALL, and EVIDENCE_PARTIAL. A stall names itself
//! on the row. `tool_bound::failure` stays empty while the bound has time.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::call_deadline;
use super::tool_bound;

/// Host stall ceiling for a loaded runner.
/// It covers `DEEDAR_SITTING_WAIT` (2 s) plus `doctor_seat`'s other probes.
/// Those probes include `deedar --version`, macOS `ps` and `deedar log head`.
/// Child teardown is included, and the ceiling stays under the 10 s stub sleep.
const HOST_STALL_CEILING: Duration = Duration::from_secs(7);

/// Evidence stall ceiling for a loaded runner.
/// It covers `DEEDAR_SITTING_WAIT` (2 s) plus child stop, reap and pipe-join teardown.
/// The ceiling stays under the 10 s stub sleep and under three unshared 2 s waits (6 s).
const EVIDENCE_STALL_CEILING: Duration = Duration::from_secs(5);

// A ceiling at or past these bounds would let a 10 s stub sleep or three unshared waits pass.
const _: () = assert!(HOST_STALL_CEILING.as_millis() < 10_000);
const _: () =
    assert!(EVIDENCE_STALL_CEILING.as_millis() < 3 * super::DEEDAR_SITTING_WAIT.as_millis());

fn script(dir: &Path, name: &str, body: &str) {
    crate::install_executable(&dir.join(name), body).unwrap();
}

struct ListingGuard;

impl Drop for ListingGuard {
    fn drop(&mut self) {
        super::clear_sitting_listing();
        tool_bound::disarm();
    }
}

fn arm(dir: &Path, guard: &super::EnvLock) -> (tool_bound::ThreadGuard, ListingGuard) {
    arm_for(dir, guard, Duration::from_secs(30))
}

fn arm_for(
    dir: &Path,
    _guard: &super::EnvLock,
    total: Duration,
) -> (tool_bound::ThreadGuard, ListingGuard) {
    crate::disarm_wall();
    tool_bound::disarm();
    super::clear_sitting_listing();
    super::fail_sitting_listing();
    let path = format!("{}:/usr/bin:/bin", dir.display());
    // SAFETY: the caller keeps `env_guard` for this test.
    unsafe {
        std::env::set_var("PATH", &path);
        std::env::set_var("PACKSET_URL", "off");
        std::env::set_var("PACKSET_AUTH", "off");
        std::env::set_var("LJOS_TRACKER_GIT", "off");
        std::env::set_var("VISSUE_NO_ROUTE", "1");
        std::env::remove_var("LJOS_CALL_TIMEOUT");
        std::env::remove_var("LJOS_IN_HOOK");
        std::env::remove_var("LJOS_SEAT");
        std::env::remove_var("DEEDAR_URL");
        std::env::remove_var("DEEDAR_HOST_SIGNING_KEY");
        std::env::remove_var("VISSUE_ROOT");
        std::env::remove_var("ISSUE_ROOT");
    }
    let bound = tool_bound::arm(total);
    (bound, ListingGuard)
}

fn host_key(dir: &Path) -> PathBuf {
    let key = dir.join("host.key");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&key, [7u8; 32]).unwrap();
    key
}

/// HOST_STALL. `deedar host` sleeps.
/// `doctor_seat` returns inside `HOST_STALL_CEILING`.
/// The ceiling stays under the 10 s stub sleep, so that sleep still fails the test.
/// The host key row names the stall, and `tool_bound::failure` stays unset.
#[test]
fn deedar_host_stall() {
    let _env_read = crate::test_env_read_lock();
    let guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let log = root.path().join("calls.log");
    script(
        root.path(),
        "deedar",
        &format!(
            "#!/bin/sh\n\
             printf '%s\\n' \"deedar $*\" >> '{}'\n\
             if [ \"$1\" = host ]; then sleep 10; fi\n\
             echo deedar\n\
             exit 0\n",
            log.display()
        ),
    );
    let key = host_key(root.path());
    let (_bound, _listing) = arm(root.path(), &guard);
    // SAFETY: `guard` keeps the environment lock.
    unsafe {
        std::env::set_var("DEEDAR_HOST_SIGNING_KEY", &key);
        std::env::set_var("HOME", root.path());
    }
    let started = Instant::now();
    let rows = super::doctor_seat();
    let elapsed = started.elapsed();
    let row = rows
        .iter()
        .find(|row| row.name == "host key")
        .unwrap_or_else(|| panic!("no host key row: {rows:?}"));
    assert!(
        elapsed < HOST_STALL_CEILING,
        "doctor_seat held for {elapsed:?}: {}",
        row.state
    );
    assert!(
        call_deadline::stalled(&row.state) && row.state.contains("did not answer in 2s"),
        "host key row: {}",
        row.state
    );
    assert!(!row.ok, "host key row: {}", row.state);
    assert!(
        !row.state.contains("is not a signer"),
        "stall read as unsigned: {}",
        row.state
    );
    assert!(
        tool_bound::failure().is_none(),
        "{:?}",
        tool_bound::failure()
    );
}

fn issue(dir: &Path, id: &str, deeds: &str) -> PathBuf {
    let project = dir.join("Software/sample");
    std::fs::create_dir_all(&project).unwrap();
    let path = project.join("issues.org");
    let body = format!(
        "\
#+TITLE: sample issues
#+VISSUE: 1
#+CATEGORY: sample
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED

* TODO [#B] Deed rail
:PROPERTIES:
:ID:         {id}
:CREATED:    [2026-09-20 Sat]
:DEEDS:      {deeds}
:END:
"
    );
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&path, body).unwrap();
    path
}

fn evidence_script(dir: &Path, log: &Path, partial: bool) {
    let partial_arm = if partial {
        "if [ \"$2\" = deed-a ]; then printf '%s\\n' \
         'time=1700000000' 'producedBy=ada'; exit 0; fi\n"
    } else {
        ""
    };
    script(
        dir,
        "deedar",
        &format!(
            "#!/bin/sh\n\
             printf '%s\\n' \"deedar $*\" >> '{}'\n\
             if [ \"$1\" = evidence ]; then\n\
             {partial_arm}  sleep 10\n\
             fi\necho head\n\
             exit 0\n",
            log.display()
        ),
    );
}

fn read_timeline(root: &Path, id: &str) -> (std::time::Duration, Vec<super::Event>) {
    // SAFETY: the caller keeps `env_guard`.
    unsafe {
        std::env::set_var("VISSUE_ROOT", root);
        std::env::set_var("ISSUE_ROOT", root);
        std::env::set_var("HOME", root);
    }
    let started = Instant::now();
    let events = super::timeline_of(id, 20).unwrap_or_else(|err| panic!("{err:#}"));
    (started.elapsed(), events.1)
}

/// EVIDENCE_STALL. Three deeds, `deedar evidence` sleeps.
/// `timeline_of` returns inside `EVIDENCE_STALL_CEILING`.
/// The ceiling stays under the 10 s stub sleep.
/// The tracker rows stay, and one line says three deeds were left out.
#[test]
fn deedar_evidence_stall() {
    let _env_read = crate::test_env_read_lock();
    let guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let log = root.path().join("calls.log");
    evidence_script(root.path(), &log, false);
    issue(root.path(), "sample-stall", "deed-a deed-b deed-c");
    let (_bound, _listing) = arm(root.path(), &guard);
    let (elapsed, events) = read_timeline(root.path(), "sample-stall");
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    let evidence = calls
        .lines()
        .filter(|line| line.starts_with("deedar evidence"))
        .count();
    assert!(
        elapsed < EVIDENCE_STALL_CEILING,
        "timeline_of held for {elapsed:?}\n{events:?}\n{calls}"
    );
    assert!(
        events.iter().any(|event| event.source == "tracker"),
        "tracker rows missing: {events:?}"
    );
    let stalls: Vec<_> = events
        .iter()
        .filter(|event| event.text.contains("left out"))
        .collect();
    assert_eq!(stalls.len(), 1, "{events:?}");
    assert!(
        stalls[0].text.contains("did not answer in 2s")
            && stalls[0].text.contains("3 deeds were left out"),
        "stall line: {}",
        stalls[0].text
    );
    assert_eq!(evidence, 1, "one deadline for the loop:\n{calls}");
    assert!(
        tool_bound::failure().is_none(),
        "{:?}",
        tool_bound::failure()
    );
}

/// EVIDENCE_PARTIAL. The first deed answers and the second sleeps. The
/// first deed's event stays, and the stall line says two were left out.
#[test]
fn deedar_evidence_partial() {
    let _env_read = crate::test_env_read_lock();
    let guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let log = root.path().join("calls.log");
    evidence_script(root.path(), &log, true);
    issue(root.path(), "sample-part", "deed-a deed-b deed-c");
    let (_bound, _listing) = arm(root.path(), &guard);
    let (elapsed, events) = read_timeline(root.path(), "sample-part");
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        elapsed < EVIDENCE_STALL_CEILING,
        "timeline_of held for {elapsed:?}\n{events:?}\n{calls}"
    );
    assert!(
        events
            .iter()
            .any(|event| event.source == "deed" && event.text.contains("deed-a produced by ada")),
        "first deed dropped: {events:?}"
    );
    assert!(
        events.iter().any(|event| {
            event.text.contains("did not answer in 2s")
                && event.text.contains("2 deeds were left out")
        }),
        "stall line missing: {events:?}"
    );
    let evidence = calls
        .lines()
        .filter(|line| line.starts_with("deedar evidence"))
        .count();
    assert_eq!(evidence, 2, "asked past the stall:\n{calls}");
    assert!(
        !calls.contains("deed-c"),
        "the third deed was asked:\n{calls}"
    );
    assert!(
        tool_bound::failure().is_none(),
        "{:?}",
        tool_bound::failure()
    );
}

fn stall_text(events: &[super::Event]) -> String {
    events
        .iter()
        .find(|event| event.text.contains("left out"))
        .map(|event| event.text.clone())
        .unwrap_or_else(|| panic!("stall line missing: {events:?}"))
}

/// EVIDENCE_SHORT. The tool bound has 400 ms left, so `attempt_limit`
/// cuts the evidence wait. The stall line stays what `capture_child`
/// wrote, and it matches `tool_bound::failure`.
#[test]
fn deedar_evidence_short_bound() {
    let _env_read = crate::test_env_read_lock();
    let guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let log = root.path().join("calls.log");
    evidence_script(root.path(), &log, false);
    issue(root.path(), "sample-bound", "deed-a deed-b deed-c");
    let (_bound, _listing) = arm_for(root.path(), &guard, Duration::from_millis(400));
    let (elapsed, events) = read_timeline(root.path(), "sample-bound");
    let text = stall_text(&events);
    assert!(
        elapsed < Duration::from_millis(1500),
        "timeline_of held for {elapsed:?}: {text}"
    );
    assert!(
        !text.contains("did not answer in 2s"),
        "short bound labeled 2s: {text}"
    );
    assert!(
        text.contains("deedar timed out") && text.contains("3 deeds were left out"),
        "stall line: {text}"
    );
    let saved = tool_bound::failure().unwrap_or_else(|| panic!("failure empty: {text}"));
    assert!(
        text.contains(saved.lines().next().unwrap_or(&saved).trim()),
        "timeline {text} disagrees with {saved}"
    );
}

/// EVIDENCE_WALL. A thread wall under `DEEDAR_SITTING_WAIT` cuts the
/// evidence wait. `capture_child` writes `did not answer in time`,
/// and the timeline keeps that line.
#[test]
fn deedar_evidence_short_wall() {
    let _env_read = crate::test_env_read_lock();
    let guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let log = root.path().join("calls.log");
    evidence_script(root.path(), &log, false);
    issue(root.path(), "sample-wall", "deed-a deed-b deed-c");
    let (_bound, _listing) = arm(root.path(), &guard);
    let _wall = super::arm_wall_budget_for(Duration::from_millis(400), "evidence wall");
    let (elapsed, events) = read_timeline(root.path(), "sample-wall");
    let text = stall_text(&events);
    assert!(
        elapsed < Duration::from_millis(1500),
        "timeline_of held for {elapsed:?}: {text}"
    );
    assert!(
        text.contains("did not answer in time") && text.contains("3 deeds were left out"),
        "stall line: {text}"
    );
    assert!(
        !text.contains("did not answer in 2s"),
        "short wall labeled 2s: {text}"
    );
    assert!(
        tool_bound::failure().is_none(),
        "{:?}",
        tool_bound::failure()
    );
}

fn slow_then_hang(dir: &Path, log: &Path) {
    script(
        dir,
        "deedar",
        &format!(
            "#!/bin/sh\n\
             printf '%s\\n' \"deedar $*\" >> '{}'\n\
             if [ \"$1\" = evidence ] && [ \"$2\" = deed-a ]; then\n\
               sleep 1\n\
               printf '%s\\n' 'time=1700000000' 'producedBy=ada'\n\
               exit 0\n\
             fi\n\
             if [ \"$1\" = evidence ]; then\n\
               sleep 10\n\
             fi\n\
             echo head\n\
             exit 0\n",
            log.display()
        ),
    );
}

/// EVIDENCE_SHARED. The first deed sleeps one second and answers.
/// The second sleeps.
/// One `DEEDAR_SITTING_WAIT` covers both.
/// The stall line must name `time` or `1s`, proving the second deed got the shared remainder.
/// A fresh 2 s or 3 s wait on that deed would name `2s` or `3s` and fail the check.
/// `timeline_of` returns inside `EVIDENCE_STALL_CEILING`.
/// That ceiling stays under the 10 s stub sleep.
/// The stall line keeps the remainder `capture_child` wrote.
#[test]
fn deedar_evidence_shared_budget() {
    let _env_read = crate::test_env_read_lock();
    let guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let log = root.path().join("calls.log");
    slow_then_hang(root.path(), &log);
    issue(root.path(), "sample-shared", "deed-a deed-b deed-c");
    let (_bound, _listing) = arm(root.path(), &guard);
    let (elapsed, events) = read_timeline(root.path(), "sample-shared");
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        elapsed < EVIDENCE_STALL_CEILING,
        "timeline_of held for {elapsed:?}\n{events:?}\n{calls}"
    );
    assert!(
        events
            .iter()
            .any(|event| event.source == "deed" && event.text.contains("deed-a produced by ada")),
        "first deed dropped: {events:?}"
    );
    let stall = events
        .iter()
        .find(|event| event.text.contains("left out"))
        .map(|event| event.text.clone())
        .unwrap_or_else(|| panic!("stall line missing: {events:?}"));
    let remainder_wait =
        stall.contains("did not answer in time") || stall.contains("did not answer in 1s");
    assert!(
        remainder_wait && stall.contains("2 deeds were left out"),
        "stall line: {stall}"
    );
    let evidence = calls
        .lines()
        .filter(|line| line.starts_with("deedar evidence"))
        .count();
    assert_eq!(evidence, 2, "shared budget:\n{calls}");
    assert!(
        !calls.contains("deed-c"),
        "the third deed was asked:\n{calls}"
    );
    assert!(
        tool_bound::failure().is_none(),
        "{:?}",
        tool_bound::failure()
    );
}

fn real_rows(events: &[super::Event]) -> usize {
    events
        .iter()
        .filter(|event| !event.text.contains("left out"))
        .count()
}

fn shown_pair(page: &str) -> (usize, usize) {
    let line = page
        .lines()
        .find(|line| line.contains(" shown "))
        .unwrap_or_else(|| panic!("no count line:\n{page}"));
    let after = line
        .split(" shown ")
        .nth(1)
        .unwrap_or_else(|| panic!("count line: {line}"));
    let mut words = after.split_whitespace();
    let shown: usize = words
        .next()
        .unwrap_or_else(|| panic!("count line: {line}"))
        .parse()
        .unwrap_or_else(|_| panic!("count line: {line}"));
    let of = words.next().unwrap_or_else(|| panic!("count line: {line}"));
    assert_eq!(of, "of", "count line: {line}");
    let total: usize = words
        .next()
        .unwrap_or_else(|| panic!("count line: {line}"))
        .trim_end_matches(',')
        .parse()
        .unwrap_or_else(|_| panic!("count line: {line}"));
    (shown, total)
}

fn open_tracker(root: &Path) {
    // SAFETY: the caller keeps `env_guard`.
    unsafe {
        std::env::set_var("VISSUE_ROOT", root);
        std::env::set_var("ISSUE_ROOT", root);
        std::env::set_var("HOME", root);
    }
}

fn timeline_page(root: &Path, id: &str, limit: usize) -> String {
    open_tracker(root);
    super::timeline(id, limit, crate::output_wrap::Width::FIXED)
        .unwrap_or_else(|err| panic!("{err:#}"))
}

fn timeline_body(root: &Path, id: &str, limit: usize) -> serde_json::Value {
    open_tracker(root);
    let raw = super::timeline_json(id, limit).unwrap_or_else(|err| panic!("{err:#}"));
    serde_json::from_str(raw.trim()).unwrap_or_else(|err| panic!("{err}: {raw}"))
}

/// The page names one deed left out, and it does not say `1 deeds`.
#[test]
fn one_deed_left_out_is_singular() {
    let _env_read = crate::test_env_read_lock();
    let guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let log = root.path().join("calls.log");
    script(
        root.path(),
        "deedar",
        &format!(
            "#!/bin/sh\n\
             printf '%s\\n' \"deedar $*\" >> '{}'\n\
             if [ \"$1\" = evidence ] && [ \"$2\" = deed-a ]; then\n\
               printf '%s\\n' 'time=1700000000' 'producedBy=ada'\n\
               exit 0\n\
             fi\n\
             if [ \"$1\" = evidence ]; then sleep 10; fi\n\
             echo head\n\
             exit 0\n",
            log.display()
        ),
    );
    issue(root.path(), "sample-one", "deed-a deed-b");
    let (_bound, _listing) = arm(root.path(), &guard);
    let (elapsed, _events) = read_timeline(root.path(), "sample-one");
    let page = timeline_page(root.path(), "sample-one", 20);
    assert!(
        elapsed < EVIDENCE_STALL_CEILING,
        "timeline held for {elapsed:?}\n{page}"
    );
    assert!(
        page.contains("deed-a produced by ada"),
        "first deed missing:\n{page}"
    );
    assert!(
        page.contains("1 deed was left out"),
        "singular line missing:\n{page}"
    );
    assert!(!page.contains("1 deeds"), "plural for one deed:\n{page}");
}

/// A refused evidence call is skipped.
/// The next deed is on the page, with no stall and no deed left out.
#[test]
fn refused_evidence_keeps_the_next_deed() {
    let _env_read = crate::test_env_read_lock();
    let guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let log = root.path().join("calls.log");
    script(
        root.path(),
        "deedar",
        &format!(
            "#!/bin/sh\n\
             printf '%s\\n' \"deedar $*\" >> '{}'\n\
             if [ \"$1\" = evidence ] && [ \"$2\" = deed-a ]; then\n\
               echo 'refused' >&2\n\
               exit 1\n\
             fi\n\
             if [ \"$1\" = evidence ] && [ \"$2\" = deed-b ]; then\n\
               printf '%s\\n' 'time=1700000000' 'producedBy=ada'\n\
               exit 0\n\
             fi\n\
             exit 0\n",
            log.display()
        ),
    );
    issue(root.path(), "sample-refuse", "deed-a deed-b");
    let (_bound, _listing) = arm(root.path(), &guard);
    let page = timeline_page(root.path(), "sample-refuse", 20);
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        page.contains("deed-b produced by ada"),
        "second deed missing:\n{page}\n{calls}"
    );
    assert!(!page.contains("left out"), "a deed was left out:\n{page}");
    assert!(
        !page.contains("did not answer"),
        "stall line on a refusal:\n{page}"
    );
    assert!(
        calls.contains("deedar evidence deed-a") && calls.contains("deedar evidence deed-b"),
        "the loop did not ask both deeds:\n{calls}"
    );
}

/// `deedar host` says the key is not a signer.
/// The host key row names the key path, ends with that line, and is not ok.
#[test]
fn host_row_ends_with_not_a_signer() {
    let _env_read = crate::test_env_read_lock();
    let guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let why = "configured host is not a signer";
    script(
        root.path(),
        "deedar",
        &format!(
            "#!/bin/sh\n\
             if [ \"$1\" = host ]; then\n\
               echo '{why}' >&2\n\
               exit 1\n\
             fi\n\
             echo deedar\n\
             exit 0\n"
        ),
    );
    let key = host_key(root.path());
    let (_bound, _listing) = arm(root.path(), &guard);
    // SAFETY: `guard` keeps the environment lock.
    unsafe {
        std::env::set_var("DEEDAR_HOST_SIGNING_KEY", &key);
        std::env::set_var("HOME", root.path());
    }
    let rows = super::doctor_seat();
    let row = rows
        .iter()
        .find(|row| row.name == "host key")
        .unwrap_or_else(|| panic!("no host key row: {rows:?}"));
    assert!(!row.ok, "host key row: {}", row.state);
    assert!(
        row.state.contains(&key.display().to_string()),
        "key path missing: {}",
        row.state
    );
    assert!(
        row.state.ends_with(why),
        "row does not end with the refusal: {}",
        row.state
    );
}

/// A different `deedar host` refusal stays off the host key row.
/// The row stays ok.
#[test]
fn host_row_omits_a_different_refusal() {
    let _env_read = crate::test_env_read_lock();
    let guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    script(
        root.path(),
        "deedar",
        "#!/bin/sh\n\
         if [ \"$1\" = host ]; then\n\
           echo 'refused by policy' >&2\n\
           exit 1\n\
         fi\n\
         echo deedar\n\
         exit 0\n",
    );
    let key = host_key(root.path());
    let (_bound, _listing) = arm(root.path(), &guard);
    // SAFETY: `guard` keeps the environment lock.
    unsafe {
        std::env::set_var("DEEDAR_HOST_SIGNING_KEY", &key);
        std::env::set_var("HOME", root.path());
    }
    let rows = super::doctor_seat();
    let row = rows
        .iter()
        .find(|row| row.name == "host key")
        .unwrap_or_else(|| panic!("no host key row: {rows:?}"));
    assert!(row.ok, "host key row: {}", row.state);
    assert!(
        !row.state.contains("refused by policy"),
        "refusal landed on the row: {}",
        row.state
    );
    assert!(
        row.state.contains(&key.display().to_string()),
        "key path missing: {}",
        row.state
    );
}

/// A stall is printed and left out of `shown N of M`.
/// `older events remain` stays absent when no real event was cut.
#[test]
fn stall_row_is_outside_the_shown_count() {
    let _env_read = crate::test_env_read_lock();
    let guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let log = root.path().join("calls.log");
    evidence_script(root.path(), &log, false);
    issue(root.path(), "sample-count", "deed-a deed-b deed-c");
    let (_bound, _listing) = arm(root.path(), &guard);
    let (elapsed, events) = read_timeline(root.path(), "sample-count");
    let real = real_rows(&events);
    assert!(
        events.iter().any(|event| event.text.contains("left out")),
        "stall missing: {events:?}"
    );
    assert!(real > 0, "no real events: {events:?}");
    let page = timeline_page(root.path(), "sample-count", 20);
    let (shown, total) = shown_pair(&page);
    assert!(
        elapsed < EVIDENCE_STALL_CEILING,
        "timeline held for {elapsed:?}\n{page}"
    );
    assert_eq!((shown, total), (real, real), "{page}");
    assert!(!page.contains("older events remain"), "{page}");
    let json = timeline_body(root.path(), "sample-count", 20);
    assert_eq!(json["shown"].as_u64(), Some(real as u64), "{json}");
    assert_eq!(json["matched"].as_u64(), Some(real as u64), "{json}");
    let texts = json["events"].as_array().cloned().unwrap_or_default();
    assert!(
        texts
            .iter()
            .any(|event| event["text"].as_str().unwrap_or("").contains("left out")),
        "json dropped the stall: {json}"
    );
}

/// A short limit cuts real events and still prints the stall.
/// The count stays on the real events.
#[test]
fn short_limit_counts_real_events_and_keeps_the_stall() {
    let _env_read = crate::test_env_read_lock();
    let guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let log = root.path().join("calls.log");
    evidence_script(root.path(), &log, true);
    issue(root.path(), "sample-cut", "deed-a deed-b deed-c");
    let (_bound, _listing) = arm(root.path(), &guard);
    let (_elapsed, events) = read_timeline(root.path(), "sample-cut");
    let real = real_rows(&events);
    assert!(real > 1, "need a cut: {events:?}");
    let page = timeline_page(root.path(), "sample-cut", 1);
    let (shown, total) = shown_pair(&page);
    assert_eq!((shown, total), (1, real), "{page}");
    assert!(page.contains("older events remain"), "{page}");
    assert!(page.contains("left out"), "stall missing:\n{page}");
    let json = timeline_body(root.path(), "sample-cut", 1);
    assert_eq!(json["shown"].as_u64(), Some(1), "{json}");
    assert_eq!(json["matched"].as_u64(), Some(real as u64), "{json}");
}

/// The first evidence call spends 1850 ms in setup, answers, and keeps its pipe open.
/// The join then runs past the 2 s wait, so the loop stops before the next deed.
#[test]
fn evidence_loop_stops_before_the_next_call() {
    let _env_read = crate::test_env_read_lock();
    let guard = crate::tests::env_guard();
    let root = tempfile::tempdir().unwrap();
    let log = root.path().join("calls.log");
    script(
        root.path(),
        "deedar",
        &format!(
            "#!/bin/sh\n\
             printf '%s\\n' \"deedar $*\" >> '{}'\n\
             if [ \"$1\" = evidence ] && [ \"$2\" = deed-a ]; then\n\
               printf '%s\\n' 'time=1700000000' 'producedBy=ada'\n\
               sleep 5 &\n\
               exit 0\n\
             fi\n\
             exit 0\n",
            log.display()
        ),
    );
    issue(root.path(), "sample-stop", "deed-a deed-b");
    let (_bound, _listing) = arm(root.path(), &guard);
    let _delay = super::delay_setup_for_test(Duration::from_millis(1850));
    let started = Instant::now();
    let page = timeline_page(root.path(), "sample-stop", 20);
    let elapsed = started.elapsed();
    let calls = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        elapsed < Duration::from_millis(5000),
        "timeline held for {elapsed:?}\n{page}\n{calls}"
    );
    assert!(
        page.contains("deed-a produced by ada"),
        "first deed did not return after {elapsed:?}:\n{page}\n{calls}"
    );
    assert!(
        !calls.contains("deed-b"),
        "the next deed was asked after {elapsed:?}:\n{calls}\n{page}"
    );
    assert!(
        page.contains("did not answer in 2s") && page.contains("1 deed was left out"),
        "full-wait line missing after {elapsed:?}:\n{page}\n{calls}"
    );
    assert!(!page.contains("1 deeds"), "plural for one deed:\n{page}");
}
