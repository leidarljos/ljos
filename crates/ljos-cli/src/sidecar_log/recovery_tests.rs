//! Exercise checkout rollback and interruption at the durable queue boundary.

use super::*;

const REL: &str = "Software/demo/issues/demo-f00d.org";
const BOARD: &str = "#+VISSUE_LEDGER:\n#+VISSUE_LINES: 3 6\n* TODO [#C] Sample\n:PROPERTIES:\n:ID:         demo-f00d\n:END:\n#+VISSUE_LEDGER_LOG:\n";

fn fixture(dir: &Path) -> PathBuf {
    let root = dir.join("tracker");
    std::fs::create_dir_all(root.join(REL).parent().unwrap()).unwrap();
    std::env::set_var("LJOS_TRACKER_GIT", "log");
    std::env::set_var("LJOS_TRACKER_LOG_KEY", dir.join("test.key"));
    std::env::set_var("LJOS_TRACKER_GIT_NO_SPAWN", "1");
    std::env::set_var("VISSUE_ROOT", &root);
    std::env::set_var("LJOS_SEAT", "tester");
    crate::write_file(root.join(REL), BOARD).unwrap();
    root
}

fn spill(root: &Path) {
    let issue = root.join(REL);
    let paths = LoggedPaths::from([(
        REL.to_owned(),
        (issue, vec![("demo-f00d".to_owned(), "finished".to_owned())]),
    )]);
    queue_pending(root, &paths, "tester", unix_now()).unwrap();
}

fn git(root: &Path, args: &[&str]) -> String {
    let out = crate::program("git")
        .unwrap()
        .current_dir(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?} {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

/// Writers killed between the write and the rename leave their temporaries in
/// the queue. The next queued write takes the old ones, also those of a
/// writer in a process namespace of its own, which names itself process 1.
#[test]
fn a_queued_write_sweeps_what_killed_writers_left() {
    let _env = crate::test_env_lock();
    let dir = tempfile::tempdir().unwrap();
    let root = fixture(dir.path());
    let queue = root.join(PENDING_DIR);
    std::fs::create_dir_all(&queue).unwrap();
    let gone = crate::tracker_tmp::tests::dead_pid();
    let place = |suffix: String| queue.join(format!(".1-1-0000.leaf.tmp.{suffix}"));
    let killed = place(format!("{gone}-1-0"));
    let in_a_namespace = place("1-1-0".into());
    let fresh = place(format!("{gone}-2-0"));
    for path in [&killed, &in_a_namespace, &fresh] {
        crate::write_file(path, "rel half").unwrap();
    }
    for path in [&killed, &in_a_namespace] {
        crate::tracker_tmp::tests::age(path, crate::tracker_tmp::STALE_AFTER * 2);
    }
    spill(&root);
    assert!(!killed.exists() && !in_a_namespace.exists());
    assert!(fresh.exists());
    assert_eq!(pending_files(&root).unwrap().len(), 1);
}

#[test]
fn sync_seals_a_pending_only_write_and_replays_an_interrupted_ack_once() {
    let _env = crate::test_env_lock();
    let dir = tempfile::tempdir().unwrap();
    let root = fixture(dir.path());
    spill(&root);
    let files = pending_files(&root).unwrap();
    let receipt = std::fs::read(&files[0]).unwrap();
    assert!(!root.join(TRACKER_STATE_FILE).exists());
    let lock = root.join(".sidecar/pack.lock");
    crate::write_file(&lock, format!("{}\n", i32::MAX)).unwrap();
    let failed = flush_for_sync(&root).unwrap_err();
    assert!(
        format!("{failed:#}").contains("absent locally"),
        "{failed:#}"
    );
    assert_eq!(std::fs::read(&files[0]).unwrap(), receipt);
    std::fs::remove_file(lock).unwrap();
    assert!(flush_for_sync(&root).unwrap().contains("checkpoint"));
    assert!(!pending_waiting(&root));
    // Restore the identical receipt as if the writer exited before unlink.
    crate::write_file(&files[0], &receipt).unwrap();
    flush_for_sync(&root).unwrap();
    let entries = read_log(&root, Some(REL), 0).unwrap();
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert_eq!(entries[0].meta["verbs"], "finished");
    assert!(verify(&root, None).unwrap().ok);
    assert!(flush_for_sync(&root).unwrap().is_empty());
    // A separate writer with the same bytes is an independent event.
    spill(&root);
    flush_for_sync(&root).unwrap();
    assert_eq!(read_log(&root, Some(REL), 0).unwrap().len(), 2);
}

#[test]
fn stale_checkout_cannot_settle_a_concurrent_completion() {
    let _env = crate::test_env_lock();
    let dir = tempfile::tempdir().unwrap();
    let root = fixture(dir.path());
    git(&root, &["init", "-q"]);
    git(&root, &["config", "user.email", "tester@example.invalid"]);
    git(&root, &["config", "user.name", "Tester"]);
    git(&root, &["add", REL]);
    git(&root, &["commit", "-q", "-m", "fixture"]);
    let issue = root.join(REL);
    let heading = "* DONE [#C] Sample\n:PROPERTIES:\n:ID:         demo-f00d\n:END:\n";
    let closed = format!("{BOARD}%% replace {}\n{heading}\n", heading.len());
    let lock = FileLock::acquire(&root.join(TRACKER_PACK_LOCK), false)
        .unwrap()
        .unwrap();
    std::thread::scope(|scope| {
        let writer = scope.spawn(|| {
            crate::write_file(&issue, &closed).unwrap();
            spill(&root);
        });
        writer.join().unwrap();
        crate::write_file(&issue, BOARD).unwrap();
    });
    drop(lock);
    let err = flush_for_sync(&root).unwrap_err();
    assert!(format!("{err:#}").contains("stale ticket"), "{err:#}");
    assert_eq!(git(&root, &["rev-list", "--count", "HEAD"]).trim(), "1");
    assert_eq!(git(&root, &["diff", "--cached", "--name-only"]), "");
    assert!(try_read_state(&root).unwrap().unflushed_paths.contains(REL));
    let saved = read_log(&root, Some(REL), 1).unwrap().pop().unwrap();
    let store = PackStore::open_read(root.join(TRACKER_PACK_FILE)).unwrap();
    let key = format!("blob/{}", saved.blob.unwrap());
    let recovered = store.get(&key).unwrap().unwrap();
    assert_eq!(recovered, closed.as_bytes());
    drop(store);
    crate::write_file(&issue, recovered).unwrap();
    flush_for_sync(&root).unwrap();
    assert_eq!(git(&root, &["show", &format!("HEAD:{REL}")]), closed);
    assert!(try_read_state(&root).unwrap().unflushed_paths.is_empty());
    assert!(verify(&root, None).unwrap().ok);
    assert!(flush_for_sync(&root).unwrap().is_empty());
    assert_eq!(git(&root, &["rev-list", "--count", "HEAD"]).trim(), "2");
}

#[test]
fn damaged_queue_and_state_remain_available_for_recovery() {
    let _env = crate::test_env_lock();
    let dir = tempfile::tempdir().unwrap();
    let root = fixture(dir.path());
    spill(&root);
    let pending = pending_files(&root).unwrap().pop().unwrap();
    let state = root.join(TRACKER_STATE_FILE);
    crate::write_file(&state, "{").unwrap();
    assert!(flush_for_sync(&root).is_err());
    assert_eq!(std::fs::read_to_string(&state).unwrap(), "{");
    assert!(pending.is_file());
    std::fs::remove_file(&state).unwrap();
    for bytes in [
        "invalid",
        "rel ../outside\nop put\nseat t\nissues x\nverbs noted\nts 1\nbytes 01\n",
    ] {
        crate::write_file(&pending, bytes).unwrap();
        assert!(flush_for_sync(&root).is_err());
        assert_eq!(std::fs::read_to_string(&pending).unwrap(), bytes);
        assert!(!state.exists());
    }
}

#[test]
fn an_unacknowledged_receipt_survives_other_paths_and_newer_writes() {
    let _env = crate::test_env_lock();
    let dir = tempfile::tempdir().unwrap();
    let root = fixture(dir.path());
    spill(&root);
    let path = pending_files(&root).unwrap().pop().unwrap();
    let receipt = std::fs::read(&path).unwrap();
    flush_for_sync(&root).unwrap();
    let other = "Software/demo/issues/demo-f00e.org";
    crate::write_file(root.join(other), BOARD.replace("f00d", "f00e")).unwrap();
    let entries = LoggedPaths::from([(
        other.to_owned(),
        (
            root.join(other),
            vec![("demo-f00e".to_owned(), "noted".to_owned())],
        ),
    )]);
    queue_pending(&root, &entries, "other", unix_now()).unwrap();
    spill(&root);
    flush_for_sync(&root).unwrap();
    let ids = || {
        read_log(&root, Some(REL), 0)
            .unwrap()
            .into_iter()
            .map(|entry| (entry.index, entry.meta["pending_id"].clone()))
            .collect::<Vec<_>>()
    };
    let original = ids();
    assert_eq!(original.len(), 2);
    assert_ne!(original[0].1, original[1].1);
    crate::write_file(&path, receipt).unwrap();
    flush_for_sync(&root).unwrap();
    assert_eq!(ids(), original);
    assert_eq!(read_log(&root, Some(other), 0).unwrap().len(), 1);
    assert!(verify(&root, None).unwrap().ok);
    assert!(!pending_waiting(&root));
}
#[test]
fn a_longer_divergent_ledger_with_an_org_preamble_cannot_erase_a_completion() {
    let _env = crate::test_env_lock();
    let dir = tempfile::tempdir().unwrap();
    let root = fixture(dir.path());
    let issue = root.join(REL);
    let preamble = format!("#+TITLE: Sample board\n#+VISSUE: demo\n#+TODO: TODO | DONE\n\n{BOARD}");
    crate::write_file(&issue, &preamble).unwrap();
    git(&root, &["init", "-q"]);
    git(&root, &["config", "user.email", "tester@example.invalid"]);
    git(&root, &["config", "user.name", "Tester"]);
    git(&root, &["add", REL]);
    git(&root, &["commit", "-q", "-m", "sample"]);
    let closed = format!("{preamble}%% state 4\nDONE\n");
    let separate = "a note from a different writer";
    let note = format!("%% log {}\n{separate}\n", separate.len());
    crate::write_file(&issue, &closed).unwrap();
    spill(&root);
    crate::write_file(&issue, format!("{preamble}{note}")).unwrap();
    let error = flush_for_sync(&root).unwrap_err();
    assert!(format!("{error:#}").contains("stale ticket"), "{error:#}");
    assert!(try_read_state(&root).unwrap().unflushed_paths.contains(REL));
    assert_eq!(git(&root, &["show", &format!("HEAD:{REL}")]), preamble);
    let both = format!("{closed}{note}");
    crate::write_file(&issue, &both).unwrap();
    flush_for_sync(&root).unwrap();
    assert_eq!(git(&root, &["show", &format!("HEAD:{REL}")]), both);
    assert!(try_read_state(&root).unwrap().unflushed_paths.is_empty());
    assert!(verify(&root, None).unwrap().ok);
}

/// The text above the log is edited by hand and put back while the ticket has
/// pending notes, and edited once more after the last of them. No text of the
/// ticket starts with all the others, but its log holds every note, so the
/// flush takes it, and the ticket of another seat goes with it.
#[test]
fn an_edited_body_holds_back_no_ticket() {
    let _env = crate::test_env_lock();
    let dir = tempfile::tempdir().unwrap();
    let root = fixture(dir.path());
    git(&root, &["init", "-q"]);
    git(&root, &["config", "user.email", "tester@example.invalid"]);
    git(&root, &["config", "user.name", "Tester"]);
    git(&root, &["add", REL]);
    git(&root, &["commit", "-q", "-m", "fixture"]);
    let issue = root.join(REL);
    let note = |text: &str| format!("%% log {}\n{text}\n", text.len());
    let (first, second) = (note("the body had a typo"), note("the body is as filed"));
    let edited = BOARD.replace("Sample", "Simple");
    let record = |text: &str| {
        crate::write_file(&issue, text).unwrap();
        spill(&root);
    };
    record(BOARD);
    record(&format!("{edited}{first}"));
    record(&format!("{BOARD}{first}{second}"));
    let other = "Software/demo/issues/demo-f00e.org";
    crate::write_file(root.join(other), BOARD.replace("f00d", "f00e")).unwrap();
    let entries = LoggedPaths::from([(
        other.to_owned(),
        (
            root.join(other),
            vec![("demo-f00e".to_owned(), "filed".to_owned())],
        ),
    )]);
    queue_pending(&root, &entries, "other", unix_now()).unwrap();
    let on_disk = format!("{edited}{first}{second}");
    crate::write_file(&issue, &on_disk).unwrap();
    flush_for_sync(&root).unwrap();
    assert_eq!(git(&root, &["show", &format!("HEAD:{REL}")]), on_disk);
    git(&root, &["cat-file", "-e", &format!("HEAD:{other}")]);
    assert!(try_read_state(&root).unwrap().unflushed_paths.is_empty());
    assert!(verify(&root, None).unwrap().ok);

    // An edit that comes with an older log would lose a note.
    let third = note("a note the edit does not have");
    record(&format!("{on_disk}{third}"));
    record(&format!("{BOARD}{first}{second}"));
    let err = flush_for_sync(&root).unwrap_err();
    assert!(format!("{err:#}").contains("stale ticket"), "{err:#}");
    assert_eq!(git(&root, &["show", &format!("HEAD:{REL}")]), on_disk);
}

/// The edited ticket sorts into the second group of committed blobs.
#[test]
fn a_restored_heading_keeps_three_notes_and_the_other_tickets() {
    let _env = crate::test_env_lock();
    let dir = tempfile::tempdir().unwrap();
    let root = fixture(dir.path());
    git(&root, &["init", "-q"]);
    git(&root, &["config", "user.email", "tester@example.invalid"]);
    git(&root, &["config", "user.name", "Tester"]);
    git(&root, &["add", REL]);
    git(&root, &["commit", "-q", "-m", "fixture"]);

    let note = |text: &str| format!("%% log {}\n{text}\n", text.len());
    let edited = BOARD.replace("Sample", "Simple");
    let mut log = String::new();
    for (heading, text) in [
        (BOARD, "filed"),
        (edited.as_str(), "corrected"),
        (BOARD, "restored"),
    ] {
        log.push_str(&note(text));
        crate::write_file(root.join(REL), format!("{heading}{log}")).unwrap();
        spill(&root);
    }

    let mut others = LoggedPaths::new();
    let entry = note("a note from a second seat");
    for i in 0..64 {
        let id = format!("demo-{i:04x}");
        let rel = format!("Software/demo/issues/{id}.org");
        let path = root.join(&rel);
        let heading = BOARD.replace("demo-f00d", &id);
        crate::write_file(&path, format!("{heading}{entry}")).unwrap();
        others.insert(rel, (path, vec![(id, "noted".to_owned())]));
    }
    queue_pending(&root, &others, "other", unix_now()).unwrap();

    flush_for_sync(&root).unwrap();
    let saved = git(&root, &["show", &format!("HEAD:{REL}")]);
    assert_eq!(saved, format!("{BOARD}{log}"));
    let other = "HEAD:Software/demo/issues/demo-003f.org";
    assert_eq!(
        git(&root, &["show", other]),
        format!("{}{entry}", BOARD.replace("f00d", "003f"))
    );
    let paths = git(&root, &["ls-tree", "-r", "--name-only", "HEAD"]);
    assert_eq!(paths.lines().filter(|p| p.ends_with(".org")).count(), 65);
    assert!(try_read_state(&root).unwrap().unflushed_paths.is_empty());
    assert!(verify(&root, None).unwrap().ok);
}

#[test]
fn large_batch_verifies_the_first_receipt_and_replays_it_once() {
    let _env = crate::test_env_lock();
    let dir = tempfile::tempdir().unwrap();
    let root = fixture(dir.path());
    git(&root, &["init", "-q"]);
    git(&root, &["config", "user.email", "tester@example.invalid"]);
    git(&root, &["config", "user.name", "Tester"]);
    git(&root, &["add", REL]);
    git(&root, &["commit", "-q", "-m", "fixture"]);
    let heading = "* DONE [#C] Sample\n:PROPERTIES:\n:ID:         demo-f00d\n:END:\n";
    let closed = format!("{BOARD}%% replace {}\n{heading}\n", heading.len());
    crate::write_file(root.join(REL), &closed).unwrap();
    spill(&root);
    let path = pending_files(&root).unwrap().pop().unwrap();
    let first = std::fs::read(&path).unwrap();
    let seal = || {
        flush_tracker_log(
            &root,
            FlushOptions {
                no_git: true,
                push: false,
                ..FlushOptions::default()
            },
        )
        .unwrap()
    };
    // Each nonempty batch seals a change and a signed run manifest.
    assert_eq!(seal().log_size, 2);
    let other = "Software/demo/issues/demo-f00e.org";
    crate::write_file(root.join(other), BOARD.replace("f00d", "f00e")).unwrap();
    let entries = LoggedPaths::from([(
        other.to_owned(),
        (
            root.join(other),
            (0..512)
                .map(|n| (format!("demo-{n:04x}"), "noted".to_owned()))
                .collect(),
        ),
    )]);
    queue_pending(&root, &entries, "other", unix_now()).unwrap();
    assert_eq!(seal().log_size, 4);
    crate::write_file(&path, first).unwrap();
    assert_eq!(seal().log_size, 4);
    assert_eq!(read_log(&root, Some(REL), 0).unwrap().len(), 1);
    assert_eq!(read_log(&root, Some(other), 0).unwrap().len(), 1);
    let state = try_read_state(&root).unwrap();
    assert_eq!(state.unflushed_writes, 513);
    assert_eq!(state.unflushed_ops.len(), 513);
    assert_eq!(state.unflushed_ops[0].path, REL);
    crate::write_file(root.join(REL), BOARD).unwrap();
    let err = flush_for_sync(&root).unwrap_err();
    assert!(format!("{err:#}").contains("stale ticket"), "{err:#}");
    assert_eq!(git(&root, &["rev-list", "--count", "HEAD"]).trim(), "1");
    crate::write_file(root.join(REL), &closed).unwrap();
    flush_for_sync(&root).unwrap();
    assert_eq!(git(&root, &["show", &format!("HEAD:{REL}")]), closed);
    let message = git(&root, &["log", "-1", "--format=%B"]);
    assert!(message.contains("513 batched writes"), "{message}");
    assert_eq!(message.matches("(log #").count(), 64);
    assert_eq!(try_read_state(&root).unwrap().unflushed_writes, 0);
    assert!(verify(&root, None).unwrap().ok);
}

// A PID from another host or namespace can be absent locally. Recovery needs
// the identity captured by the serialized writer for this exact file.
#[cfg(target_os = "linux")]
#[test]
fn only_the_dead_local_writers_own_lock_can_be_recovered() {
    use std::os::unix::fs::MetadataExt;

    let _env = crate::test_env_lock();
    let dir = tempfile::tempdir().unwrap();
    let root = fixture(dir.path());
    spill(&root);
    let lock = root.join(".sidecar/pack.lock");
    let guard = root.join(TRACKER_PACK_LOCK);
    let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap();
    let ns = std::fs::metadata("/proc/self/ns/pid").unwrap().ino();
    let stamp = |pid: i32, namespace: u64| {
        let m = std::fs::symlink_metadata(&lock).unwrap();
        format!(
            "ljos-pack-v1 {} {namespace} {pid} {} {} {} {}\n",
            boot.trim(),
            m.dev(),
            m.ino(),
            m.ctime(),
            m.ctime_nsec()
        )
    };
    let opts = FlushOptions {
        no_git: true,
        push: false,
        ..FlushOptions::default()
    };
    let dead = i32::MAX;
    crate::write_file(&lock, format!("{dead}\n")).unwrap();
    let pid_only = stamp(dead, ns);
    let other_boot = pid_only.replace(boot.trim(), "another-boot");
    for mismatch in [other_boot, stamp(dead, ns + 1), stamp(dead - 1, ns)] {
        crate::write_file(&guard, mismatch).unwrap();
        let err = flush_tracker_log(&root, opts).unwrap_err();
        assert!(err.to_string().contains("absent locally"), "{err:#}");
        assert_eq!(std::fs::read_to_string(&lock).unwrap(), format!("{dead}\n"));
        assert!(pending_waiting(&root));
    }
    crate::write_file(&guard, pid_only).unwrap();
    let inode = std::fs::metadata(&lock).unwrap().ino();
    tracker_tmp::replace_file(&lock, &format!("{dead}\n")).unwrap();
    assert_ne!(std::fs::metadata(&lock).unwrap().ino(), inode);
    assert!(flush_tracker_log(&root, opts).is_err());
    assert!(lock.exists());
    assert!(pending_waiting(&root));

    crate::write_file(&guard, stamp(dead, ns)).unwrap();
    let report = flush_tracker_log(&root, opts).unwrap();
    assert!(!report.skipped);
    assert!(!lock.exists());
    assert!(!pending_waiting(&root));
    assert_eq!(read_log(&root, Some(REL), 0).unwrap().len(), 1);
    assert!(verify(&root, None).unwrap().ok);
}

// A writer that was killed, and that its parent never waited for, holds
// nothing. Its pid still answers a signal for as long as the parent lives.
#[cfg(target_os = "linux")]
#[test]
fn a_killed_writer_that_nobody_collected_gives_up_the_pack() {
    use std::os::unix::fs::MetadataExt;

    let _env = crate::test_env_lock();
    let dir = tempfile::tempdir().unwrap();
    let root = fixture(dir.path());
    spill(&root);
    let lock = root.join(".sidecar/pack.lock");
    let guard = root.join(TRACKER_PACK_LOCK);
    let mut writer = crate::program("sleep").unwrap().arg("60").spawn().unwrap();
    let pid = writer.id();
    crate::write_file(&lock, format!("{pid}\n")).unwrap();
    let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap();
    let ns = std::fs::metadata("/proc/self/ns/pid").unwrap().ino();
    let m = std::fs::symlink_metadata(&lock).unwrap();
    let record = format!(
        "ljos-pack-v1 {} {ns} {pid} {} {} {} {}\n",
        boot.trim(),
        m.dev(),
        m.ino(),
        m.ctime(),
        m.ctime_nsec()
    );
    let opts = FlushOptions {
        no_git: true,
        push: false,
        ..FlushOptions::default()
    };
    crate::write_file(&guard, &record).unwrap();
    let held = flush_tracker_log(&root, opts).unwrap_err();
    assert!(held.to_string().contains("live PID"), "{held:#}");
    assert!(lock.exists());
    assert!(pending_waiting(&root));

    writer.kill().unwrap();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while crate::proc_tree::running(pid) {
        assert!(
            std::time::Instant::now() < until,
            "a killed writer still counts as running"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    crate::write_file(&guard, &record).unwrap();
    let report = flush_tracker_log(&root, opts).unwrap();
    assert!(!report.skipped);
    assert!(!lock.exists());
    assert!(!pending_waiting(&root));
    assert_eq!(read_log(&root, Some(REL), 0).unwrap().len(), 1);
    assert!(verify(&root, None).unwrap().ok);
    writer.wait().unwrap();
}

#[test]
fn inner_locks_need_one_unambiguous_dead_writer() {
    let _env = crate::test_env_read_lock();
    let dir = tempfile::tempdir().unwrap();
    let store = PackStore::open(dir.path().join("pack")).unwrap();
    let dead = format!("{}\n", i32::MAX);
    let other = format!("{}\n", i32::MAX - 1);
    let live = format!("{}\n", std::process::id());
    for tree in [
        format!("+{dead}"),
        format!("0{dead}"),
        format!(" {dead}"),
        dead.trim_end().to_owned(),
        live,
        other,
    ] {
        store.put(TREE_STATE_LOCK, tree.as_bytes()).unwrap();
        store.put(PUBLISH_LOCK, dead.as_bytes()).unwrap();
        assert!(open_sidecar_recovering_stale_lock(&store).is_err());
        let held = store.get(TREE_STATE_LOCK).unwrap().unwrap();
        assert_eq!(held, tree.as_bytes());
        assert_eq!(store.get(PUBLISH_LOCK).unwrap().unwrap(), dead.as_bytes());
    }
    store.put(TREE_STATE_LOCK, dead.as_bytes()).unwrap();
    let sidecar = open_sidecar_recovering_stale_lock(&store).unwrap();
    assert!(store.get(PUBLISH_LOCK).unwrap().is_none());
    assert_eq!(
        store.get(TREE_STATE_LOCK).unwrap().unwrap(),
        format!("{}\n", std::process::id()).as_bytes()
    );
    drop(sidecar);
    assert!(store.get(TREE_STATE_LOCK).unwrap().is_none());
}

#[cfg(target_os = "linux")]
const WRITER_DIRECTORY: &str = "LJOS_TEST_WRITER_DIRECTORY";

#[cfg(target_os = "linux")]
fn writer_child(test: &str, root: &Path) -> std::process::Command {
    let mut child = program(std::env::current_exe().unwrap()).unwrap();
    // The child exits without destructors. Keep its temporary files
    // under the directory the parent owns and can remove.
    child
        .arg(test)
        .env(WRITER_DIRECTORY, root)
        .env("TMPDIR", root);
    child
}

#[cfg(target_os = "linux")]
#[test]
fn killed_scan_replays_concurrent_callers_once() {
    use std::{
        io::Read,
        os::unix::{fs::MetadataExt, process::ExitStatusExt},
        time::{Duration, Instant},
    };

    let _env = crate::test_env_lock();
    if let Some(dir) = std::env::var_os(WRITER_DIRECTORY) {
        let root = PathBuf::from(dir);
        let guard = FileLock::acquire(&root.join(TRACKER_PACK_LOCK), false)
            .unwrap()
            .unwrap();
        pack_writer::open_with(&root, &guard, |path| {
            let store = PackStore::open(path)?;
            // The PID file exists, but the store has not returned to the
            // writer. The parent closes the pipe if it stops before kill.
            crate::write_file(root.join("scanning"), b"ready")?;
            std::io::stdin().read_exact(&mut [0; 1])?;
            Ok(store)
        })
        .unwrap();
        panic!("the child returned before the parent killed it");
    }

    let dir = tempfile::tempdir().unwrap();
    let root = fixture(dir.path());
    let mut child = writer_child("killed_scan_replays_concurrent_callers_once", &root)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    while !root.join("scanning").exists() {
        assert!(child.try_wait().unwrap().is_none());
        assert!(Instant::now() < deadline, "child did not open pack");
        std::thread::sleep(Duration::from_millis(5));
    }
    let lock = root.join(".sidecar/pack.lock");
    let inode = std::fs::metadata(&lock).unwrap().ino();
    let expected = PackWriter::Present {
        pid: child.id() as i32,
    };
    assert_eq!(pack_writer::inspect(&root), Some(expected));

    const COUNT: usize = 8;
    let start = std::sync::Barrier::new(COUNT);
    std::thread::scope(|threads| {
        for i in 0..COUNT {
            let id = format!("demo-{i:04x}");
            let file = root.join(REL.replace("demo-f00d", &id));
            crate::write_file(&file, BOARD.replace("demo-f00d", &id)).unwrap();
            let ready = &start;
            threads.spawn(move || {
                ready.wait();
                let line = record_writes(&file, &[(id, format!("write-{i}"))], &[], &[]);
                assert!(line.contains("pack lock busy"), "{line}");
            });
        }
    });
    assert_eq!(pending_files(&root).unwrap().len(), COUNT);
    assert_eq!(std::fs::metadata(&lock).unwrap().ino(), inode);
    assert_eq!(pack_writer::inspect(&root), Some(expected));

    child.kill().unwrap();
    assert_eq!(child.wait().unwrap().signal(), Some(libc::SIGKILL));
    flush_for_sync(&root).unwrap();
    assert!(!pending_waiting(&root));
    assert!(!lock.exists());
    assert!(flush_for_sync(&root).unwrap().is_empty());
    let entries = read_log(&root, None, 0).unwrap();
    assert_eq!(entries.len(), COUNT);
    let verbs: BTreeSet<_> = entries.iter().map(|e| e.meta["verbs"].clone()).collect();
    assert_eq!(verbs, (0..COUNT).map(|i| format!("write-{i}")).collect());
    assert!(verify(&root, None).unwrap().ok);
}

#[cfg(target_os = "linux")]
#[test]
fn interrupted_child_writer_replays_the_receipt_once_on_append() {
    let _env = crate::test_env_lock();
    if let Some(path) = std::env::var_os(WRITER_DIRECTORY) {
        let root = PathBuf::from(path);
        let guard = FileLock::acquire(&root.join(TRACKER_PACK_LOCK), false)
            .unwrap()
            .unwrap();
        let _store = pack_writer::open(&root, &guard).unwrap();
        assert!(pack_writer::check(&root, &guard).is_err());
        // Exit without running the pack store's destructor.
        std::process::exit(87);
    }

    let dir = tempfile::tempdir().unwrap();
    let root = fixture(dir.path());
    spill(&root);
    let output = writer_child(
        "interrupted_child_writer_replays_the_receipt_once_on_append",
        &root,
    )
    .stdin(Stdio::null())
    .output()
    .unwrap();
    assert_eq!(output.status.code(), Some(87), "{output:?}");
    assert!(matches!(
        pack_writer::inspect(&root),
        Some(PackWriter::AbsentLocally { .. })
    ));
    let line = record_writes(
        &root.join(REL),
        &[("demo-f00d".into(), "noted".into())],
        &[],
        &[],
    );
    assert!(line.contains("logged"), "{line}");
    assert!(!pending_waiting(&root));
    assert!(pack_writer::inspect(&root).is_none());
    flush_for_sync(&root).unwrap();
    let entries = read_log(&root, Some(REL), 0).unwrap();
    assert_eq!(entries.len(), 2);
    let verbs: BTreeSet<_> = entries.iter().map(|e| e.meta["verbs"].as_str()).collect();
    assert_eq!(verbs, BTreeSet::from(["finished", "noted"]));
    assert!(verify(&root, None).unwrap().ok);
}

#[test]
fn a_failed_background_check_stays_visible_until_the_entries_are_committed() {
    let _env = crate::test_env_lock();
    let dir = tempfile::tempdir().unwrap();
    let root = fixture(dir.path());
    git(&root, &["init", "-q"]);
    git(&root, &["config", "user.email", "tester@example.invalid"]);
    git(&root, &["config", "user.name", "Tester"]);
    git(&root, &["add", REL]);
    git(&root, &["commit", "-q", "-m", "fixture"]);
    let issue = root.join(REL);
    let saved = format!("{BOARD}%% log 5\nfirst\n");
    crate::write_file(&issue, &saved).unwrap();
    spill(&root);
    crate::write_file(&issue, BOARD).unwrap();
    let opts = FlushOptions {
        background: true,
        push: false,
        ..FlushOptions::default()
    };
    let err = flush_tracker_log(&root, opts).unwrap_err();
    assert!(format!("{err:#}").contains("stale ticket"), "{err:#}");
    let (row, ok) = doctor_note(&root).unwrap();
    assert!(!ok && row.contains("stale ticket"), "{row}");
    assert!(render_status(&status(&root).unwrap()).contains("stale ticket"));
    let seal = FlushOptions {
        no_git: true,
        ..opts
    };
    flush_tracker_log(&root, seal).unwrap();
    assert!(!doctor_note(&root).unwrap().1);
    assert!(try_read_state(&root).unwrap().unflushed_paths.contains(REL));
    assert_eq!(git(&root, &["rev-list", "--count", "HEAD"]).trim(), "1");

    crate::write_file(&issue, &saved).unwrap();
    flush_tracker_log(&root, opts).unwrap();
    assert!(doctor_note(&root).unwrap().1);
    assert!(status(&root).unwrap().last_flush_error.is_none());
    assert_eq!(git(&root, &["show", &format!("HEAD:{REL}")]), saved);
    assert!(try_read_state(&root).unwrap().unflushed_paths.is_empty());
}

#[test]
fn confirmation_reads_the_commit_even_when_the_next_note_is_on_disk() {
    let _env = crate::test_env_lock();
    let dir = tempfile::tempdir().unwrap();
    let root = fixture(dir.path());
    git(&root, &["init", "-q"]);
    git(&root, &["config", "user.email", "tester@example.invalid"]);
    git(&root, &["config", "user.name", "Tester"]);
    git(&root, &["add", REL]);
    git(&root, &["commit", "-q", "-m", "fixture"]);
    let issue = root.join(REL);
    let first = format!("{BOARD}%% log 5\nfirst\n");
    crate::write_file(&issue, &first).unwrap();
    spill(&root);
    let seal = FlushOptions {
        no_git: true,
        push: false,
        ..FlushOptions::default()
    };
    flush_tracker_log(&root, seal).unwrap();
    let ops = try_read_state(&root).unwrap().unflushed_ops;
    let store = PackStore::open_read(root.join(TRACKER_PACK_FILE)).unwrap();
    let saved = ledger::Ledgers::capture(&store, &ops).unwrap();
    drop(store);
    saved.check(&root).unwrap();
    let refused = saved.confirm(&root).unwrap_err();
    assert!(
        format!("{refused:#}").contains("lacks tracker record"),
        "{refused:#}"
    );

    git(&root, &["commit", "-q", "-m", "first", "--", REL]);
    let second = format!("{first}%% log 6\nsecond\n");
    crate::write_file(&issue, &second).unwrap();
    spill(&root);
    saved.confirm(&root).unwrap();
    assert_eq!(git(&root, &["show", &format!("HEAD:{REL}")]), first);
    flush_for_sync(&root).unwrap();
    assert_eq!(git(&root, &["show", &format!("HEAD:{REL}")]), second);
}
