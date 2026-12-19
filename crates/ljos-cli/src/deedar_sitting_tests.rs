//! `deedar host` and `deedar evidence` inside a sitting.
//!
//! HOST_STALL, EVIDENCE_STALL, and EVIDENCE_PARTIAL. A stall names itself
//! on the row. `tool_bound::failure` stays empty while the bound has time.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::call_deadline;
use super::tool_bound;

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

/// HOST_STALL. `deedar host` sleeps. `doctor_seat` returns inside two
/// seconds plus 500 ms, the host key row names the stall, and
/// `tool_bound::failure` stays unset.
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
        elapsed < Duration::from_millis(2500),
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

/// EVIDENCE_STALL. Three deeds, `deedar evidence` sleeps. `timeline_of`
/// returns inside two seconds plus 500 ms, with the tracker rows and one
/// line that says three deeds were left out.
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
        elapsed < Duration::from_millis(2500),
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
        elapsed < Duration::from_millis(2500),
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
/// The second sleeps. One `DEEDAR_SITTING_WAIT` covers both, so
/// `timeline_of` returns inside two seconds plus 500 ms. The stall
/// line keeps the remainder `capture_child` wrote.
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
        elapsed < Duration::from_millis(2500),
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
    assert!(
        stall.contains("did not answer in ")
            && !stall.contains("did not answer in 2s")
            && stall.contains("2 deeds were left out"),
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
