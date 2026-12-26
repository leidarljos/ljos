//! `ljos file --from` files every row of a JSONL or CSV file in one
//! tracker commit, or none of them.

ljos_test_boot::harness!();

#[path = "common/deed_world.rs"]
mod deed_world;

use deed_world::{answer, mcp, said, stderr, stdout, World, ISSUE};

fn jsonl(rows: usize) -> String {
    (1..=rows)
        .map(|n| {
            serde_json::json!({"title": format!("Row {n}"), "body": format!("score {n}"), "tags": ["score"]})
                .to_string()
                + "\n"
        })
        .collect()
}

/// The tracker files without vissue's change log, which records the rows
/// written and the undo as writes and is never rewound, and without the
/// lock files, which are never removed.
fn tracked(world: &World) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    world
        .tracker_files()
        .into_iter()
        .filter(|(path, _)| {
            !path.file_name().is_some_and(|name| {
                let name = name.to_string_lossy();
                name.starts_with(".vault-events") || name.ends_with(".lock")
            })
        })
        .collect()
}

fn headings(world: &World) -> usize {
    std::fs::read_to_string(world.tracker().join("Software/demo/issues.org"))
        .unwrap()
        .lines()
        .filter(|line| line.starts_with("* ") || line.starts_with("** "))
        .count()
}

#[test]
fn a_hundred_and_fifty_rows_make_one_tracker_commit() {
    let world = World::new();
    let before = world.commits();
    let headed = headings(&world);
    let file = world.write("rows.jsonl", jsonl(150));
    let filed = world.ljos(&["file", "--from", &file, "-p", "demo", "--priority", "C"]);
    assert!(filed.status.success(), "{}", said(&filed));
    let ids: Vec<String> = stdout(&filed).lines().map(str::to_string).collect();
    assert_eq!(ids.len(), 150, "{}", said(&filed));
    assert!(ids.iter().all(|id| id.starts_with("demo-")), "{ids:?}");
    assert!(
        stderr(&filed).contains("filed 150 tickets in demo"),
        "{}",
        said(&filed)
    );
    assert_eq!(world.commits(), before + 1, "{}", said(&filed));
    assert_eq!(headings(&world), headed + 150);
    let subject = world.git(&["log", "-1", "--format=%s"]);
    assert_eq!(
        subject.trim(),
        format!("chore(issues): {} filed with 149 more by alice", ids[0])
    );
    let body = world.git(&["log", "-1", "--format=%b"]);
    assert!(ids.iter().all(|id| body.contains(id.as_str())), "{body}");
    let org = std::fs::read_to_string(world.tracker().join("Software/demo/issues.org")).unwrap();
    assert!(org.contains("* TODO [#C] Row 150"), "{org}");
}

#[test]
fn a_csv_with_parents_files_children_in_one_commit() {
    let world = World::new();
    let before = world.commits();
    let file = world.write(
        "rows.csv",
        format!("title,parent,priority\nFirst,{ISSUE},A\n\"Second, quoted\",{ISSUE},\n"),
    );
    let filed = world.ljos(&["file", "--from", &file]);
    assert!(filed.status.success(), "{}", said(&filed));
    assert_eq!(stdout(&filed).lines().count(), 2, "{}", said(&filed));
    assert_eq!(world.commits(), before + 1);
    let org = std::fs::read_to_string(world.tracker().join("Software/demo/issues.org")).unwrap();
    assert!(org.contains("* TODO [#A] First\n"), "{org}");
    assert!(org.contains("* TODO [#C] Second, quoted\n"), "{org}");
    assert_eq!(
        org.matches(&format!(":PARENT:     {ISSUE}")).count(),
        2,
        "{org}"
    );
}

#[test]
fn a_bad_row_leaves_the_tracker_unchanged() {
    let world = World::new();
    let before = world.commits();
    let files = tracked(&world);

    let mut rows = jsonl(149);
    rows.push_str("{\"title\": \"Row 150\", \"priority\": \"Z\"}\n");
    let file = world.write("bad-priority.jsonl", rows);
    let filed = world.ljos(&["file", "--from", &file, "-p", "demo"]);
    assert_eq!(filed.status.code(), Some(1), "{}", said(&filed));
    assert!(stdout(&filed).is_empty(), "{}", said(&filed));
    assert!(
        stderr(&filed).contains("row 150: priority \"Z\" is not A, B or C"),
        "{}",
        said(&filed)
    );
    assert_eq!(tracked(&world), files);
    assert_eq!(world.commits(), before);

    let mut rows = jsonl(149);
    rows.push_str("{\"title\": \"Row 150\", \"parent\": \"demo-0000\"}\n");
    let file = world.write("bad-parent.jsonl", rows);
    let filed = world.ljos(&["file", "--from", &file, "-p", "demo"]);
    assert_eq!(filed.status.code(), Some(1), "{}", said(&filed));
    assert!(stdout(&filed).is_empty(), "{}", said(&filed));
    assert!(
        stderr(&filed).contains("row 150: --parent demo-0000"),
        "{}",
        said(&filed)
    );
    assert!(
        stderr(&filed)
            .contains("nothing was filed: the 149 tickets written before it were taken back"),
        "{}",
        said(&filed)
    );
    assert_eq!(tracked(&world), files);
    assert_eq!(world.commits(), before);
    assert_eq!(world.git(&["diff", "--stat", "HEAD"]), "");
}

#[test]
fn the_mcp_tool_files_rows_in_one_commit() {
    let world = World::new();
    let before = world.commits();
    let call = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {
    "name": "ljos_file_from", "arguments": {
        "seat": "alice",
        "project": "demo",
        "rows": [{"title": "From MCP one"}, {"title": "From MCP two", "tags": "x,y"}],
    }}});
    let (failed, text) = answer(&mcp(&world, &[call]), 1);
    assert!(!failed, "{text}");
    assert_eq!(text.matches("demo-").count(), 2, "{text}");
    assert_eq!(world.commits(), before + 1, "{text}");
    let org = std::fs::read_to_string(world.tracker().join("Software/demo/issues.org")).unwrap();
    assert!(
        org.contains("From MCP one") && org.contains("From MCP two"),
        "{org}"
    );
}

/// A second project with one ticket, committed.
fn other_project(world: &World) {
    let dir = world.tracker().join("Software/other");
    std::fs::create_dir_all(&dir).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        dir.join("issues.org"),
        "* TODO [#B] Other plan\n:PROPERTIES:\n:ID:         other-c3d4\n:END:\n",
    )
    .unwrap();
    world.git(&["add", "."]);
    world.git(&["commit", "-q", "-m", "other"]);
}

#[test]
fn each_row_is_filed_in_its_parents_project() {
    let world = World::new();
    other_project(&world);
    let before = world.commits();
    let file = world.write(
        "rows.jsonl",
        format!(
            "{{\"title\": \"Under demo\", \"parent\": \"{ISSUE}\"}}\n{{\"title\": \"Under other\", \"parent\": \"other-c3d4\"}}\n"
        ),
    );
    let filed = world.ljos(&["file", "--from", &file]);
    assert!(filed.status.success(), "{}", said(&filed));
    let ids: Vec<String> = stdout(&filed).lines().map(str::to_string).collect();
    assert_eq!(ids.len(), 2, "{}", said(&filed));
    assert!(ids[0].starts_with("demo-"), "{ids:?}");
    assert!(ids[1].starts_with("other-"), "{ids:?}");
    assert!(
        stderr(&filed).contains("filed 2 tickets in demo, other"),
        "{}",
        said(&filed)
    );
    assert_eq!(world.commits(), before + 1);
    let demo = std::fs::read_to_string(world.tracker().join("Software/demo/issues.org")).unwrap();
    let other = std::fs::read_to_string(world.tracker().join("Software/other/issues.org")).unwrap();
    assert!(
        demo.contains("Under demo") && !demo.contains("Under other"),
        "{demo}"
    );
    assert!(other.contains("Under other"), "{other}");
    assert!(other.contains(":PARENT:     other-c3d4"), "{other}");
    let changed = world.git(&["show", "--name-only", "--format=", "HEAD"]);
    assert!(
        changed.contains("Software/demo/issues.org")
            && changed.contains("Software/other/issues.org"),
        "{changed}"
    );

    // `-p` does not move a row away from its parent's project, as with a
    // single `ljos file --parent`.
    let file = world.write(
        "pinned.jsonl",
        "{\"title\": \"Still under other\", \"parent\": \"other-c3d4\"}\n",
    );
    let filed = world.ljos(&["file", "--from", &file, "-p", "demo"]);
    assert!(filed.status.success(), "{}", said(&filed));
    assert!(stdout(&filed).starts_with("other-"), "{}", said(&filed));
    assert!(
        stderr(&filed).contains("filed in other, the project of its parent other-c3d4"),
        "{}",
        said(&filed)
    );
}

#[test]
fn a_refused_row_takes_back_every_project_it_wrote() {
    let world = World::new();
    other_project(&world);
    let before = world.commits();
    let files = tracked(&world);
    let file = world.write(
        "rows.jsonl",
        format!(
            "{{\"title\": \"Under demo\", \"parent\": \"{ISSUE}\"}}\n{{\"title\": \"Under other\", \"parent\": \"other-c3d4\"}}\n{{\"title\": \"Lost\", \"parent\": \"other-zzzz\"}}\n"
        ),
    );
    let filed = world.ljos(&["file", "--from", &file]);
    assert_eq!(filed.status.code(), Some(1), "{}", said(&filed));
    assert!(
        stderr(&filed).contains("row 3: --parent other-zzzz"),
        "{}",
        said(&filed)
    );
    assert_eq!(tracked(&world), files);
    assert_eq!(world.commits(), before);
}

#[test]
fn a_taken_back_batch_leaves_the_issues_lock_file() {
    let world = World::new();
    let lock = world.tracker().join("Software/demo/issues.org.lock");
    assert!(!lock.exists(), "{}", lock.display());
    let mut rows = jsonl(3);
    rows.push_str("{\"title\": \"Row 4\", \"parent\": \"demo-0000\"}\n");
    let file = world.write("bad-parent.jsonl", rows);
    let filed = world.ljos(&["file", "--from", &file, "-p", "demo"]);
    assert_eq!(filed.status.code(), Some(1), "{}", said(&filed));
    assert!(
        stderr(&filed)
            .contains("nothing was filed: the 3 tickets written before it were taken back"),
        "{}",
        said(&filed)
    );
    assert!(
        lock.is_file(),
        "a writer waiting on {} would lock a different file",
        lock.display()
    );
}

#[test]
fn a_refused_first_row_says_nothing_was_written_and_logs_no_write() {
    let world = World::new();
    let events = world.tracker().join("Software/.vault-events.jsonl");
    let log = || std::fs::read(&events).unwrap_or_default();
    let before = log();
    let files = tracked(&world);
    let file = world.write(
        "bad-first.jsonl",
        "{\"title\": \"Row 1\", \"parent\": \"demo-0000\"}\n{\"title\": \"Row 2\"}\n",
    );
    let filed = world.ljos(&["file", "--from", &file, "-p", "demo"]);
    assert_eq!(filed.status.code(), Some(1), "{}", said(&filed));
    assert!(
        stderr(&filed).contains("row 1: --parent demo-0000")
            && stderr(&filed).contains("; nothing was written"),
        "{}",
        said(&filed)
    );
    assert!(!stderr(&filed).contains("0 tickets"), "{}", said(&filed));
    assert_eq!(log(), before, "{}", String::from_utf8_lossy(&log()));
    assert_eq!(tracked(&world), files);
}

/// `mode` on `path`. [`ljos_cli::change_mode`] opens the file, so a
/// fixture at mode `0` cannot be restored that way. `chmod` on the path
/// still can.
fn set_fixture_mode(path: &std::path::Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    #[expect(
        clippy::disallowed_methods,
        reason = "a test fixture's mode, which change_mode cannot open once the bits are gone"
    )]
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
        .unwrap_or_else(|err| panic!("{}: {err}", path.display()));
}

#[test]
fn a_row_whose_id_scan_fails_takes_back_the_rows_before_it() {
    let world = World::new();
    let before = world.commits();
    let files = tracked(&world);
    let issues = world.tracker().join("Software/demo/issues.org");
    let notes = world.tracker().join("Software/demo/notes.org");
    let watch_issues = issues.clone();
    let watch_notes = notes.clone();
    // A create reads notes.org when that file is there. It is written
    // only after the first row's heading is on the board, so the second
    // row is the one that cannot read it.
    let watcher = std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            let text = std::fs::read_to_string(&watch_issues).unwrap_or_default();
            if text.contains("First") {
                let _ = ljos_cli::write_file(&watch_notes, b"* Notes\n");
                set_fixture_mode(&watch_notes, 0o000);
                return true;
            }
            std::thread::yield_now();
        }
        false
    });
    let file = world.write(
        "rows.jsonl",
        format!(
            "{{\"title\": \"First\"}}\n{{\"title\": \"Second\", \"body\": \"see [[id:{ISSUE}]]\"}}\n"
        ),
    );
    let filed = world.ljos(&["file", "--from", &file, "-p", "demo"]);
    let saw = watcher.join().unwrap();
    if notes.exists() {
        set_fixture_mode(&notes, 0o644);
        std::fs::remove_file(&notes).unwrap();
    }
    assert!(saw, "the first row never reached the board");
    assert_eq!(filed.status.code(), Some(1), "{}", said(&filed));
    assert!(
        stderr(&filed).contains("row 2: ")
            && stderr(&filed)
                .contains("nothing was filed: the 1 tickets written before it were taken back"),
        "{}",
        said(&filed)
    );
    assert_eq!(tracked(&world), files, "{}", said(&filed));
    assert_eq!(world.commits(), before);
}

#[test]
fn a_commit_another_writer_holds_off_stamps_no_project() {
    use std::os::unix::io::AsRawFd as _;
    let world = World::new();
    other_project(&world);
    #[expect(
        clippy::disallowed_methods,
        reason = "opens a path that is not a git hook"
    )]
    let held = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(world.tracker().join(".ljos-commit.lock"))
        .unwrap();
    // SAFETY: flock on a descriptor this test owns until it returns.
    assert_eq!(
        unsafe { libc::flock(held.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) },
        0
    );
    let before = world.commits();
    let file = world.write(
        "rows.jsonl",
        format!(
            "{{\"title\": \"Under demo\", \"parent\": \"{ISSUE}\"}}\n{{\"title\": \"Under other\", \"parent\": \"other-c3d4\"}}\n"
        ),
    );
    let filed = world
        .command(env!("CARGO_BIN_EXE_ljos"))
        .env("LJOS_TRACKER_LOCK_WAIT", "0")
        .args(["file", "--from", &file])
        .output()
        .unwrap();
    assert!(filed.status.success(), "{}", said(&filed));
    assert!(
        stderr(&filed).contains("so this write is on disk and not committed"),
        "{}",
        said(&filed)
    );
    assert_eq!(world.commits(), before);
    for project in ["demo", "other"] {
        let org = std::fs::read_to_string(
            world
                .tracker()
                .join(format!("Software/{project}/issues.org")),
        )
        .unwrap();
        assert!(!org.contains("Filed by"), "{project} was stamped: {org}");
    }
    drop(held);
}

const UNDER_DEMO: &str = "Under demo";
const UNDER_OTHER: &str = "Under other";

/// Makes the checkout ignore a new `Software/other` project, and returns
/// the path of its `issues.org`.
fn ignored_other(world: &World) -> std::path::PathBuf {
    untracked_other(world, "Software/other/\n")
}

/// Commits `rules` as the checkout's `.gitignore`, then writes a new,
/// untracked `Software/other` project and returns its `issues.org`.
fn untracked_other(world: &World, rules: &str) -> std::path::PathBuf {
    ljos_cli::write_file(world.tracker().join(".gitignore"), rules).unwrap();
    world.git(&["add", ".gitignore"]);
    world.git(&["commit", "-q", "-m", "ignore other"]);
    let dir = world.tracker().join("Software/other");
    std::fs::create_dir_all(&dir).unwrap();
    ljos_cli::write_file(
        dir.join("issues.org"),
        "* TODO [#B] Other plan\n:PROPERTIES:\n:ID:         other-c3d4\n:END:\n",
    )
    .unwrap();
    dir.join("issues.org")
}

fn row(title: &str) -> String {
    let parent = if title == UNDER_DEMO {
        ISSUE
    } else {
        "other-c3d4"
    };
    format!("{{\"title\": \"{title}\", \"parent\": \"{parent}\"}}\n")
}

fn an_ignored_project_gets_no_filed_by_line(order: [&str; 2]) {
    let world = World::new();
    let other = ignored_other(&world);
    let before = world.commits();
    let file = world.write("rows.jsonl", order.map(row).concat());
    let filed = world.ljos(&["file", "--from", &file]);
    assert!(filed.status.success(), "{}", said(&filed));
    assert!(stderr(&filed).contains("is ignored"), "{}", said(&filed));
    assert_eq!(world.commits(), before + 1, "{}", said(&filed));
    let other = std::fs::read_to_string(other).unwrap();
    assert!(other.contains(UNDER_OTHER), "{other}");
    assert!(!other.contains("Filed by"), "{other}");
    let demo = std::fs::read_to_string(world.tracker().join("Software/demo/issues.org")).unwrap();
    assert!(demo.contains("Filed by"), "{demo}");
}

#[test]
fn an_ignored_project_on_the_first_row_gets_no_filed_by_line() {
    an_ignored_project_gets_no_filed_by_line([UNDER_OTHER, UNDER_DEMO]);
}

#[test]
fn an_ignored_project_on_the_second_row_gets_no_filed_by_line() {
    an_ignored_project_gets_no_filed_by_line([UNDER_DEMO, UNDER_OTHER]);
}

#[test]
fn a_batch_in_only_ignored_projects_writes_no_filed_by_line() {
    let world = World::new();
    let other = ignored_other(&world);
    let demo = world.tracker().join("Software/demo/issues.org");
    ljos_cli::write_file(world.tracker().join(".gitignore"), "Software/\n").unwrap();
    world.git(&["rm", "-q", "--cached", "Software/demo/issues.org"]);
    world.git(&["add", ".gitignore"]);
    world.git(&["commit", "-q", "-m", "ignore every project"]);
    let before = world.commits();
    let file = world.write("rows.jsonl", [UNDER_OTHER, UNDER_DEMO].map(row).concat());
    let filed = world.ljos(&["file", "--from", &file]);
    assert!(filed.status.success(), "{}", said(&filed));
    assert!(stderr(&filed).contains("is ignored"), "{}", said(&filed));
    assert_eq!(world.commits(), before, "{}", said(&filed));
    for (path, title) in [(other, UNDER_OTHER), (demo, UNDER_DEMO)] {
        let text = std::fs::read_to_string(path).unwrap();
        assert!(text.contains(title), "{text}");
        assert!(!text.contains("Filed by"), "{text}");
    }
}

/// Files `titles` and checks that `Software/other/issues.org`, which git
/// takes, is stamped and in the one new commit, with nothing left over.
fn other_is_filed_and_committed(world: &World, titles: &[&str]) {
    let before = world.commits();
    let rows: String = titles.iter().map(|title| row(title)).collect();
    let file = world.write("rows.jsonl", rows);
    let filed = world.ljos(&["file", "--from", &file]);
    assert!(filed.status.success(), "{}", said(&filed));
    assert!(!stderr(&filed).contains("is ignored"), "{}", said(&filed));
    assert!(!stderr(&filed).contains("refused"), "{}", said(&filed));
    assert_eq!(world.commits(), before + 1, "{}", said(&filed));
    let other = std::fs::read_to_string(world.tracker().join("Software/other/issues.org")).unwrap();
    assert!(other.contains(UNDER_OTHER), "{other}");
    assert!(other.contains("Filed by"), "{other}");
    let changed = world.git(&["show", "--name-only", "--format=", "HEAD"]);
    assert!(changed.contains("Software/other/issues.org"), "{changed}");
    if titles.contains(&UNDER_DEMO) {
        assert!(changed.contains("Software/demo/issues.org"), "{changed}");
    }
    let left = world.git(&[
        "status",
        "--porcelain",
        "--",
        "Software/other/issues.org",
        "Software/demo/issues.org",
    ]);
    assert_eq!(left, "", "{}", said(&filed));
}

/// Commits `Software/other`, then has `exclude` name its directory: the
/// committed `.gitignore`, or `.git/info/exclude`.
fn tracked_other_under_an_ignored_dir(world: &World, exclude: &str) {
    other_project(world);
    let rules = world.tracker().join(exclude);
    std::fs::create_dir_all(rules.parent().unwrap()).unwrap();
    ljos_cli::write_file(&rules, "Software/other/\n").unwrap();
    if exclude == ".gitignore" {
        world.git(&["add", ".gitignore"]);
        world.git(&["commit", "-q", "-m", "ignore other"]);
    }
}

#[test]
fn a_tracked_project_under_an_ignored_dir_is_stamped_and_committed() {
    let world = World::new();
    tracked_other_under_an_ignored_dir(&world, ".gitignore");
    other_is_filed_and_committed(&world, &[UNDER_OTHER]);
}

#[test]
fn a_batch_with_a_tracked_project_under_an_ignored_dir_commits_it() {
    let world = World::new();
    tracked_other_under_an_ignored_dir(&world, ".git/info/exclude");
    other_is_filed_and_committed(&world, &[UNDER_OTHER, UNDER_DEMO]);
}

const RE_INCLUDE_OTHER: &str = "Software/*\n!Software/other/\n!Software/other/**\n";

#[test]
fn a_project_a_negation_re_includes_is_stamped_and_committed() {
    let world = World::new();
    untracked_other(&world, RE_INCLUDE_OTHER);
    other_is_filed_and_committed(&world, &[UNDER_OTHER]);
}

#[test]
fn a_batch_with_a_project_a_negation_re_includes_commits_it() {
    let world = World::new();
    untracked_other(&world, RE_INCLUDE_OTHER);
    other_is_filed_and_committed(&world, &[UNDER_DEMO, UNDER_OTHER]);
}

#[test]
fn a_csv_header_named_twice_is_refused_and_nothing_is_filed() {
    let world = World::new();
    let before = world.commits();
    let files = tracked(&world);
    let file = world.write("rows.csv", "title,title \nkept,dropped\n");
    let filed = world.ljos(&["file", "--from", &file, "-p", "demo"]);
    assert_eq!(filed.status.code(), Some(1), "{}", said(&filed));
    assert!(stdout(&filed).is_empty(), "{}", said(&filed));
    assert!(
        stderr(&filed).contains("header columns 1 (\"title\") and 2 (\"title \") are both title"),
        "{}",
        said(&filed)
    );
    assert_eq!(tracked(&world), files);
    assert_eq!(world.commits(), before);
}

/// A hold record for alice that this test process, the parent of `ljos`,
/// matches.
fn hold(world: &World, issue: &str) {
    let comm = std::fs::read_to_string("/proc/self/comm").unwrap();
    let runtime = world.dir().join("run/ljos");
    std::fs::create_dir_all(&runtime).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        runtime.join("hold-alice"),
        format!(
            "alice\nalice\n{}\n{}\n2026-11-03T00:00:00Z\n{issue}\n-\n",
            std::process::id(),
            comm.trim()
        ),
    )
    .unwrap();
}

fn held_ljos(world: &World, args: &[&str]) -> std::process::Output {
    world
        .command(env!("CARGO_BIN_EXE_ljos"))
        .env("LJOS_HOLD", "alice")
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn rows_with_no_parent_go_under_the_held_issue_as_ljos_file_does() {
    let world = World::new();
    other_project(&world);
    hold(&world, ISSUE);
    let rows = world.write(
        "rows.jsonl",
        "{\"title\": \"Held child\"}\n{\"title\": \"Own parent\", \"parent\": \"other-c3d4\"}\n",
    );

    let single = held_ljos(&world, &["file", "Single child"]);
    assert!(single.status.success(), "{}", said(&single));
    let filed = held_ljos(&world, &["file", "--from", &rows]);
    assert!(filed.status.success(), "{}", said(&filed));
    let ids: Vec<String> = stdout(&filed).lines().map(str::to_string).collect();
    assert!(
        ids[0].starts_with("demo-") && ids[1].starts_with("other-"),
        "{ids:?}"
    );
    assert!(
        stderr(&filed).contains(&format!(
            "filed under {ISSUE} in demo, the issue this conversation holds"
        )),
        "{}",
        said(&filed)
    );
    let demo = std::fs::read_to_string(world.tracker().join("Software/demo/issues.org")).unwrap();
    assert_eq!(
        demo.matches(&format!(":PARENT:     {ISSUE}")).count(),
        2,
        "the single child and the held row: {demo}"
    );

    let top = world.write("top.jsonl", "{\"title\": \"At the top\"}\n");
    let filed = held_ljos(&world, &["file", "--from", &top, "--top", "-p", "demo"]);
    assert!(filed.status.success(), "{}", said(&filed));
    let id = stdout(&filed).trim().to_string();
    let demo = std::fs::read_to_string(world.tracker().join("Software/demo/issues.org")).unwrap();
    let block = &demo[demo.find(&format!(":ID:         {id}")).unwrap()..];
    let block = &block[..block.find(":END:").unwrap()];
    assert!(!block.contains(":PARENT:"), "{demo}");

    let elsewhere = world.write("elsewhere.jsonl", "{\"title\": \"Tool bug\"}\n");
    let filed = held_ljos(&world, &["file", "--from", &elsewhere, "-p", "other"]);
    assert!(filed.status.success(), "{}", said(&filed));
    assert!(stdout(&filed).starts_with("other-"), "{}", said(&filed));
    assert!(
        stderr(&filed).contains(&format!("filed at the top of other, not under {ISSUE}")),
        "{}",
        said(&filed)
    );
}

/// A row the tracker refuses is named by its line, as the parser's own row
/// errors name it: the CSV header is row 1, and a blank JSON Lines line is
/// counted.
#[test]
fn a_refused_row_is_named_by_its_line() {
    let world = World::new();
    let before = world.commits();
    let files = tracked(&world);
    for (name, rows) in [
        (
            "rows.csv",
            "title,parent\nRow 2,\nRow 3,demo-0000\n".to_string(),
        ),
        (
            "rows.jsonl",
            "{\"title\": \"Row 1\"}\n\n{\"title\": \"Row 3\", \"parent\": \"demo-0000\"}\n"
                .to_string(),
        ),
    ] {
        let file = world.write(name, rows);
        let filed = world.ljos(&["file", "--from", &file, "-p", "demo"]);
        assert_eq!(filed.status.code(), Some(1), "{name}: {}", said(&filed));
        assert!(
            stderr(&filed).contains("row 3: --parent demo-0000"),
            "{name}: {}",
            said(&filed)
        );
        assert!(
            stderr(&filed)
                .contains("nothing was filed: the 1 tickets written before it were taken back"),
            "{name}: {}",
            said(&filed)
        );
        assert_eq!(tracked(&world), files, "{name}");
    }
    assert_eq!(world.commits(), before);
}

/// A row whose parent names a project the tracker does not have is refused
/// as an unknown parent while filing, and named by its line too.
#[test]
fn a_row_in_no_project_is_named_by_its_line() {
    let world = World::new();
    let before = world.commits();
    let files = tracked(&world);
    for (name, rows) in [
        (
            "rows.csv",
            format!("title,parent\nUnder demo,{ISSUE}\nLost,ghost-zzzz\n"),
        ),
        (
            "rows.jsonl",
            format!(
                "{{\"title\": \"Under demo\", \"parent\": \"{ISSUE}\"}}\n\n{{\"title\": \"Lost\", \"parent\": \"ghost-zzzz\"}}\n"
            ),
        ),
    ] {
        let file = world.write(name, rows);
        let filed = world.ljos(&["file", "--from", &file]);
        assert_eq!(filed.status.code(), Some(1), "{name}: {}", said(&filed));
        assert!(
            stderr(&filed).contains(
                "row 3: --parent ghost-zzzz does not refer to any known id",
            ),
            "{name}: {}",
            said(&filed)
        );
        assert_eq!(tracked(&world), files, "{name}");
    }
    assert_eq!(world.commits(), before);
}

/// A row whose parent is in a project that `vissue.toml` projects from another
/// tracker is refused before anything is filed, and named by its line.
#[test]
fn a_row_in_a_projected_project_is_named_by_its_line() {
    let world = World::new();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        world.tracker().join("vissue.toml"),
        "prefix = \"Software\"\n\n[[projection.board]]\nproject = \"mirror\"\nsource = \"/nonexistent/tracker\"\nmirror = \"share/mirror.org\"\n",
    )
    .unwrap();
    world.git(&["add", "vissue.toml"]);
    world.git(&["commit", "-q", "-m", "mirror"]);
    let before = world.commits();
    let files = tracked(&world);
    for (name, rows) in [
        (
            "rows.csv",
            format!("title,parent\nUnder demo,{ISSUE}\nMirrored,mirror-zzzz\n"),
        ),
        (
            "rows.jsonl",
            format!(
                "{{\"title\": \"Under demo\", \"parent\": \"{ISSUE}\"}}\n\n{{\"title\": \"Mirrored\", \"parent\": \"mirror-zzzz\"}}\n"
            ),
        ),
    ] {
        let file = world.write(name, rows);
        let filed = world.ljos(&["file", "--from", &file]);
        assert_eq!(filed.status.code(), Some(1), "{name}: {}", said(&filed));
        assert!(
            stderr(&filed).contains("row 3: mirror is projected from another tracker"),
            "{name}: {}",
            said(&filed)
        );
        assert_eq!(tracked(&world), files, "{name}");
    }
    assert_eq!(world.commits(), before);
}

/// A title after `--` that reads like `--from` is a title when no `--from`
/// comes before it.
#[test]
fn a_title_after_the_separator_that_reads_like_from_is_filed() {
    let world = World::new();
    let before = world.commits();
    let headed = headings(&world);
    let filed = world.ljos(&["file", "-p", "demo", "--", "--from"]);
    assert!(filed.status.success(), "{}", said(&filed));
    assert_eq!(world.commits(), before + 1, "{}", said(&filed));
    assert_eq!(headings(&world), headed + 1, "{}", said(&filed));
    let org = std::fs::read_to_string(world.tracker().join("Software/demo/issues.org")).unwrap();
    assert!(org.contains("] --from\n"), "{org}");
}

/// A decision prompt that starts with a dash is filed with that title.
#[test]
fn a_decision_prompt_that_starts_with_a_dash_is_filed_with_that_title() {
    let world = World::new();
    let prompt = world.write("prompt.txt", "--force the deploy now?\n");
    let log = world.dir().join("panel.log");
    let log = log.display().to_string();
    let filed = world
        .command(env!("CARGO_BIN_EXE_ljos"))
        .args([
            "open-panel",
            "--prompt-file",
            prompt.as_str(),
            "--log",
            log.as_str(),
        ])
        .env("LJOS_PROJECT", "demo")
        .output()
        .unwrap();
    let org = std::fs::read_to_string(world.tracker().join("Software/demo/issues.org")).unwrap();
    assert!(
        org.contains("--force the deploy now?"),
        "{}\n{org}",
        said(&filed)
    );
}

/// A body joined to its flag can start with a dash.
#[test]
fn a_body_joined_to_its_flag_can_start_with_a_dash() {
    let world = World::new();
    let before = world.commits();
    let filed = world.ljos(&["file", "-p", "demo", "--body=--hello", "--", "Dash body"]);
    assert!(filed.status.success(), "{}", said(&filed));
    assert_eq!(world.commits(), before + 1, "{}", said(&filed));
    let org = std::fs::read_to_string(world.tracker().join("Software/demo/issues.org")).unwrap();
    assert!(org.contains("] Dash body\n"), "{org}\n{}", said(&filed));
    assert!(
        org.lines().any(|line| line == "--hello"),
        "{org}\n{}",
        said(&filed)
    );
}

/// Rows that name no project, filed from `LJOS_PROJECT`, say so once.
#[test]
fn rows_from_ljos_project_name_that_source_once() {
    let world = World::new();
    let dir = world.tracker().join("Software/seatproj");
    std::fs::create_dir_all(&dir).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        dir.join("issues.org"),
        "* TODO [#B] Seat plan\n:PROPERTIES:\n:ID:         seatproj-c3d4\n:END:\n",
    )
    .unwrap();
    world.git(&["add", "."]);
    world.git(&["commit", "-q", "-m", "seatproj"]);
    let scratch = world.dir().join("scratch");
    std::fs::create_dir_all(&scratch).unwrap();
    let init = world
        .command("git")
        .current_dir(&scratch)
        .args(["init", "-q"])
        .output()
        .unwrap();
    assert!(init.status.success(), "{}", said(&init));
    let file = world.write("rows.jsonl", "{\"title\": \"One\"}\n{\"title\": \"Two\"}\n");
    let filed = world
        .command(env!("CARGO_BIN_EXE_ljos"))
        .args(["file", "--from", &file])
        .env("LJOS_PROJECT", "seatproj")
        .current_dir(&scratch)
        .output()
        .unwrap();
    assert!(filed.status.success(), "{}", said(&filed));
    let err = stderr(&filed);
    assert_eq!(
        err.matches("project seatproj: LJOS_PROJECT").count(),
        1,
        "{err}"
    );
    let out = stdout(&filed);
    let ids: Vec<&str> = out.lines().collect();
    assert_eq!(ids.len(), 2, "{}", said(&filed));
    assert!(ids.iter().all(|id| id.starts_with("seatproj-")), "{ids:?}");
    assert!(!out.contains("project "), "{}", said(&filed));
}

/// A prefix-qualified `LJOS_PROJECT` files in the project name, and says so once.
#[test]
fn rows_from_a_prefixed_ljos_project_name_the_filed_project_once() {
    let world = World::new();
    let dir = world.tracker().join("Software/seatproj");
    std::fs::create_dir_all(&dir).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        dir.join("issues.org"),
        "* TODO [#B] Seat plan\n:PROPERTIES:\n:ID:         seatproj-c3d4\n:END:\n",
    )
    .unwrap();
    world.git(&["add", "."]);
    world.git(&["commit", "-q", "-m", "seatproj"]);
    let scratch = world.dir().join("scratch");
    std::fs::create_dir_all(&scratch).unwrap();
    let init = world
        .command("git")
        .current_dir(&scratch)
        .args(["init", "-q"])
        .output()
        .unwrap();
    assert!(init.status.success(), "{}", said(&init));
    let file = world.write("rows.jsonl", "{\"title\": \"One\"}\n{\"title\": \"Two\"}\n");
    let filed = world
        .command(env!("CARGO_BIN_EXE_ljos"))
        .args(["file", "--from", &file])
        .env("LJOS_PROJECT", "Software/seatproj")
        .current_dir(&scratch)
        .output()
        .unwrap();
    assert!(filed.status.success(), "{}", said(&filed));
    let err = stderr(&filed);
    assert_eq!(
        err.matches("project seatproj: LJOS_PROJECT").count(),
        1,
        "{err}"
    );
    assert!(!err.contains("project Software/"), "{err}");
    assert!(err.contains("filed 2 tickets in seatproj"), "{err}");
    let out = stdout(&filed);
    let ids: Vec<&str> = out.lines().collect();
    assert_eq!(ids.len(), 2, "{}", said(&filed));
    assert!(ids.iter().all(|id| id.starts_with("seatproj-")), "{ids:?}");
}

/// `LJOS_PROJECT=foo/bar` is refused, with no source line and no ticket.
#[test]
fn rows_from_a_refused_ljos_project_print_no_source_line() {
    let world = World::new();
    let before = tracked(&world);
    let scratch = world.dir().join("scratch");
    std::fs::create_dir_all(&scratch).unwrap();
    let init = world
        .command("git")
        .current_dir(&scratch)
        .args(["init", "-q"])
        .output()
        .unwrap();
    assert!(init.status.success(), "{}", said(&init));
    let file = world.write("rows.jsonl", "{\"title\": \"One\"}\n");
    let filed = world
        .command(env!("CARGO_BIN_EXE_ljos"))
        .args(["file", "--from", &file])
        .env("LJOS_PROJECT", "foo/bar")
        .current_dir(&scratch)
        .output()
        .unwrap();
    let err = stderr(&filed);
    assert_eq!(filed.status.code(), Some(1), "{}", said(&filed));
    assert_eq!(stdout(&filed), "", "{}", said(&filed));
    assert!(
        !err.lines().any(|line| line.starts_with("project ")),
        "{err}"
    );
    assert!(
        err.lines()
            .any(|line| line == "file --from: row 1: project: pass -p bar, not -p foo/bar"),
        "{err}"
    );
    assert_eq!(tracked(&world), before);
}

/// Plant `name` under `Software/` and commit it, the way the seat tests do.
fn plant_project(world: &World, name: &str) {
    let dir = world.tracker().join("Software").join(name);
    std::fs::create_dir_all(&dir).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        dir.join("issues.org"),
        format!("* TODO [#B] Seat plan\n:PROPERTIES:\n:ID:         {name}-c3d4\n:END:\n"),
    )
    .unwrap();
    world.git(&["add", "."]);
    world.git(&["commit", "-q", "-m", "plant"]);
}

/// File two untitled rows from `env_project` in a checkout that names none.
fn file_two(world: &World, env_project: &str) -> std::process::Output {
    let scratch = world.dir().join("scratch");
    std::fs::create_dir_all(&scratch).unwrap();
    let init = world
        .command("git")
        .current_dir(&scratch)
        .args(["init", "-q"])
        .output()
        .unwrap();
    assert!(init.status.success(), "{}", said(&init));
    let file = world.write("rows.jsonl", "{\"title\": \"One\"}\n{\"title\": \"Two\"}\n");
    world
        .command(env!("CARGO_BIN_EXE_ljos"))
        .args(["file", "--from", &file])
        .env("LJOS_PROJECT", env_project)
        .current_dir(&scratch)
        .output()
        .unwrap()
}

/// A planted `Seatproj` is the spelling the source line and the ids use.
fn assert_filed_in_seatproj(world: &World, filed: &std::process::Output) {
    assert!(filed.status.success(), "{}", said(filed));
    let err = stderr(filed);
    assert_eq!(
        err.matches("project Seatproj: LJOS_PROJECT").count(),
        1,
        "{err}"
    );
    assert!(!err.contains("project seatproj:"), "{err}");
    assert!(err.contains("filed 2 tickets in Seatproj"), "{err}");
    let out = stdout(filed);
    let ids: Vec<&str> = out.lines().collect();
    assert_eq!(ids.len(), 2, "{}", said(filed));
    assert!(ids.iter().all(|id| id.starts_with("Seatproj-")), "{ids:?}");
    let org =
        std::fs::read_to_string(world.tracker().join("Software/Seatproj/issues.org")).unwrap();
    assert!(ids.iter().all(|id| org.contains(id)), "{org}");
    assert!(!world.tracker().join("Software/seatproj").exists());
}

/// `LJOS_PROJECT=seatproj` with a planted `Seatproj` names `Seatproj`.
#[test]
fn rows_from_a_case_different_ljos_project_name_the_filed_spelling() {
    let world = World::new();
    plant_project(&world, "Seatproj");
    let filed = file_two(&world, "seatproj");
    assert_filed_in_seatproj(&world, &filed);
}

/// The same fold when the value still carries the `Software/` prefix.
#[test]
fn rows_from_a_prefixed_case_different_ljos_project_name_the_filed_spelling() {
    let world = World::new();
    plant_project(&world, "Seatproj");
    let filed = file_two(&world, "Software/seatproj");
    assert_filed_in_seatproj(&world, &filed);
}

/// Three spaces is no project. Nothing is filed.
#[test]
fn rows_from_a_whitespace_ljos_project_name_no_project() {
    let world = World::new();
    let before = tracked(&world);
    let scratch = world.dir().join("scratch");
    std::fs::create_dir_all(&scratch).unwrap();
    let init = world
        .command("git")
        .current_dir(&scratch)
        .args(["init", "-q"])
        .output()
        .unwrap();
    assert!(init.status.success(), "{}", said(&init));
    let file = world.write("rows.jsonl", "{\"title\": \"One\"}\n");
    let filed = world
        .command(env!("CARGO_BIN_EXE_ljos"))
        .args(["file", "--from", &file])
        .env("LJOS_PROJECT", "   ")
        .current_dir(&scratch)
        .output()
        .unwrap();
    let err = stderr(&filed);
    assert_eq!(filed.status.code(), Some(1), "{}", said(&filed));
    assert_eq!(stdout(&filed), "", "{}", said(&filed));
    assert!(
        !err.lines().any(|line| line.starts_with("project ")),
        "{err}"
    );
    assert!(
        err.lines().any(|line| {
            line == "file --from: row 1: no project, so pass `-p NAME` or give the row a parent"
        }),
        "{err}"
    );
    assert_eq!(tracked(&world), before);
}

/// A git checkout under the world that names no project.
fn bare_checkout(world: &World) -> std::path::PathBuf {
    let scratch = world.dir().join("scratch");
    std::fs::create_dir_all(&scratch).unwrap();
    let init = world
        .command("git")
        .current_dir(&scratch)
        .args(["init", "-q"])
        .output()
        .unwrap();
    assert!(init.status.success(), "{}", said(&init));
    scratch
}

/// Lines that name where an unnamed project came from.
fn source_lines(err: &str) -> Vec<&str> {
    err.lines()
        .filter(|line| line.starts_with("project ") && !line.starts_with("project:"))
        .collect()
}

/// `--top` with no `-p` and no `LJOS_PROJECT` takes the in-repo
/// `default_project` that `vissue identity` names, and says so once.
#[test]
fn rows_at_the_top_name_the_identity_default_once() {
    let world = World::new();
    let repo = world.dir().join("repo");
    let tracker = repo.join(".ljos/tickets");
    std::fs::create_dir_all(tracker.join("projects/demo")).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        tracker.join("vissue.toml"),
        "prefix = \"projects\"\ndefault_project = \"demo\"\n",
    )
    .unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        tracker.join("projects/demo/issues.org"),
        format!("* TODO [#B] Scoreboard\n:PROPERTIES:\n:ID:         {ISSUE}\n:END:\n"),
    )
    .unwrap();
    for args in [
        &["init", "-q"][..],
        &["add", "."][..],
        &["commit", "-q", "-m", "seed"][..],
    ] {
        let git = world
            .command("git")
            .current_dir(&repo)
            .args(args)
            .output()
            .unwrap();
        assert!(git.status.success(), "{}", said(&git));
    }
    let scratch = bare_checkout(&world);
    let file = world.write("rows.jsonl", "{\"title\": \"One\"}\n{\"title\": \"Two\"}\n");
    let filed = world
        .command(env!("CARGO_BIN_EXE_ljos"))
        .args(["file", "--from", &file, "--top"])
        .env("VISSUE_ROOT", &tracker)
        .current_dir(&scratch)
        .output()
        .unwrap();
    assert!(filed.status.success(), "{}", said(&filed));
    let err = stderr(&filed);
    assert_eq!(
        source_lines(&err),
        vec!["project demo: default_project from vissue identity"],
        "{err}"
    );
    let out = stdout(&filed);
    let ids: Vec<&str> = out.lines().collect();
    assert_eq!(ids.len(), 2, "{}", said(&filed));
    assert!(ids.iter().all(|id| id.starts_with("demo-")), "{ids:?}");
    let org = std::fs::read_to_string(tracker.join("projects/demo/issues.org")).unwrap();
    assert!(ids.iter().all(|id| org.contains(id)), "{org}");
}

/// With `LJOS_PROJECT` set, a typed `-p`, a parent or a checkout project
/// names the project, and no `LJOS_PROJECT` line is printed.
#[test]
fn rows_a_project_parent_or_checkout_names_print_no_ljos_project_line() {
    let world = World::new();
    plant_project(&world, "seatproj");
    let scratch = bare_checkout(&world);
    let run = |dir: &std::path::Path, args: &[&str]| {
        world
            .command(env!("CARGO_BIN_EXE_ljos"))
            .args(args)
            .env("LJOS_PROJECT", "seatproj")
            .current_dir(dir)
            .output()
            .unwrap()
    };

    let plain = world.write("plain.jsonl", "{\"title\": \"Typed\"}\n");
    let filed = run(&scratch, &["file", "--from", &plain, "-p", "demo"]);
    assert!(filed.status.success(), "{}", said(&filed));
    assert!(stdout(&filed).starts_with("demo-"), "{}", said(&filed));
    assert!(source_lines(&stderr(&filed)).is_empty(), "{}", said(&filed));

    let child = world.write(
        "child.jsonl",
        format!("{{\"title\": \"Child\", \"parent\": \"{ISSUE}\"}}\n"),
    );
    let filed = run(&scratch, &["file", "--from", &child]);
    assert!(filed.status.success(), "{}", said(&filed));
    assert!(stdout(&filed).starts_with("demo-"), "{}", said(&filed));
    assert!(source_lines(&stderr(&filed)).is_empty(), "{}", said(&filed));

    let mark = scratch.join(".ljos");
    std::fs::create_dir_all(&mark).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(mark.join("project"), "demo\n").unwrap();
    let filed = run(&scratch, &["file", "--from", &plain]);
    assert!(filed.status.success(), "{}", said(&filed));
    assert!(stdout(&filed).starts_with("demo-"), "{}", said(&filed));
    let err = stderr(&filed);
    let lines = source_lines(&err);
    assert_eq!(lines.len(), 1, "{err}");
    assert!(lines[0].starts_with("project demo: "), "{lines:?}");
    assert!(lines[0].contains(".ljos/project"), "{lines:?}");
    assert!(!err.contains("LJOS_PROJECT"), "{err}");
}
