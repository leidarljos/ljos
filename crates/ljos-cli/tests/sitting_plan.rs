//! A plan is one tracker commit, and a busy pack is one short read.
//!
//! The sitting used to ask the pack once per section, then sweep after
//! the read clock was gone. A writer that answered 503 held each of those
//! calls. The sitting now searches once, skips on 503, and may also probe
//! status. A status line is not a second memory read.

ljos_test_boot::harness!();

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn script(dir: &Path, name: &str, body: &str) {
    let path = dir.join(name);
    ljos_cli::install_executable(&path, body).unwrap();
}

/// Every request is 503, with no Retry-After, so a caller that retries
/// on its own long budget waits. The paths are what the sitting asked.
fn busy_pack(paths: Arc<Mutex<Vec<String>>>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut sock) = stream else { break };
            let _ = sock.set_read_timeout(Some(Duration::from_secs(2)));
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
            if let Some(line) = req.lines().next() {
                paths.lock().unwrap().push(line.to_string());
            }
            let body = b"busy";
            let resp = format!(
                "HTTP/1.1 503 Service Unavailable\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = sock.write_all(resp.as_bytes());
            let _ = sock.write_all(body);
        }
    });
    format!("http://{addr}")
}

#[test]
fn a_busy_pack_costs_one_read_and_the_sitting_stays_quiet() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("calls.log");
    let tracker = dir.path().join("tracker");
    let home = dir.path().join("home");
    std::fs::create_dir_all(tracker.join("Software")).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    let log_s = log.display();
    let tracker_s = tracker.display();
    script(
        dir.path(),
        "vissue",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"vissue $*\" >> '{log_s}'\ncase \"$1\" in\n  show) printf '%s\\n' '{{\"id\":\"day-0001\",\"title\":\"Ship the codec\",\"state\":\"TODO\",\"org_tags\":[]}}' ;;\n  recall) echo noted ;;\n  identity) printf '%s\\n' 'vissue test' 'root={tracker_s}' 'prefix=Software' ;;\n  note|claim|update) echo ok ;;\n  children) echo '[]' ;;\nesac\nexit 0\n"
        ),
    );
    script(
        dir.path(),
        "claimdag",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"claimdag $*\" >> '{log_s}'\ncase \"$1\" in\n  list) echo '[]' ;;\n  get) echo 'not found' >&2; exit 1 ;;\n  upsert|claim) echo gen=2 ;;\nesac\nexit 0\n"
        ),
    );
    script(dir.path(), "deedar", "#!/bin/sh\necho head\nexit 0\n");
    let layout = vissue_core::Layout::new(&tracker, "Software");
    vissue_core::ops::create(&layout, "day", "Ship the codec", Default::default()).unwrap();
    let issue = vissue_core::IssueDoc::parse_file("day", &layout.project_issues_path("day"))
        .unwrap()
        .headings[0]
        .id
        .clone();
    let paths = Arc::new(Mutex::new(Vec::new()));
    let pack = busy_pack(Arc::clone(&paths));
    let path = format!("{}:/usr/bin:/bin", dir.path().display());
    let started = Instant::now();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["sitting", &issue])
        .current_dir(dir.path())
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", path)
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join(".state"))
        .env("XDG_RUNTIME_DIR", dir.path().join("run"))
        .env("VISSUE_ROOT", &tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_SEAT", "ada")
        .env("LJOS_TRACKER_GIT", "off")
        .env("LJOS_HOOKD", "off")
        .env("PACKSET_AUTH", "off")
        .env("PACKSET_URL", &pack)
        .env("PACKSET_WORKSPACE", "seat")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    let took = started.elapsed();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        took < Duration::from_secs(3),
        "sitting waited {took:?}\n{said}"
    );
    assert!(out.status.success(), "{said}");
    assert!(
        said.contains("Memory is busy, so these results are ranked by words. If this persists, run `ljos doctor`."),
        "a 503 is one skipped line, and the sitting goes on:\n{said}"
    );
    assert!(!said.contains("GET /v1/atoms failed"), "{said}");
    assert!(!said.contains("packsetd busy, retrying"), "{said}");
    let asked = paths.lock().unwrap().clone();
    let pack_reads: Vec<_> = asked
        .iter()
        .filter(|line| !line.contains("/v1/status") && !line.contains("/health"))
        .cloned()
        .collect();
    assert!(
        pack_reads.iter().any(|line| line.contains("/v1/search")),
        "the sitting did not search: {asked:?}\n{said}"
    );
    assert!(
        pack_reads.len() <= 2,
        "the sitting asked the pack more than the search and its listing fallback: {asked:?}\n{said}"
    );
    assert!(
        !pack_reads.is_empty(),
        "the sitting never read the pack\n{said}"
    );
}

/// A plan with one open item, in a tracker, home and runtime directory of
/// its own.
struct Plan {
    dir: tempfile::TempDir,
    layout: vissue_core::Layout,
    parent: String,
    item: String,
}

impl Plan {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let tracker = dir.path().join("tracker");
        std::fs::create_dir_all(tracker.join("Software/day")).unwrap();
        std::fs::create_dir_all(dir.path().join("home")).unwrap();
        std::fs::create_dir_all(dir.path().join("claims")).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
        let layout = vissue_core::Layout::new(&tracker, "Software");
        let file = |title: &str, tag: &str, parent: Option<&str>| {
            vissue_core::ops::create(
                &layout,
                "day",
                title,
                vissue_core::ops::CreateOpts {
                    issue_type: Some("task"),
                    tags: Some(tag),
                    parent,
                    quiet: true,
                    ..Default::default()
                },
            )
            .unwrap()
            .trim()
            .to_string()
        };
        let parent = file("Ship the codec", "plan", None);
        let item = file("measure the files", "checklist", Some(&parent));
        script(
            dir.path(),
            "vissue",
            &format!(
                "#!/bin/sh\ncase \"$1\" in\n  identity) printf '%s\\n' 'vissue test' 'root={}' 'prefix=Software' ;;\n  *) exit 0 ;;\nesac\n",
                tracker.display()
            ),
        );
        // A claim graph of one file per node: `get` prints it, a claim and a
        // completion write it.
        script(
            dir.path(),
            "claimdag",
            &format!(
                "#!/bin/sh\nnode='{}/'\"$2\"\ncase \"$1\" in\n  get) cat \"$node\" 2>/dev/null || {{ echo 'not found' >&2; exit 1; }} ;;\n  claim) echo \"$2  claimed  gen=2  assignee=$4\" > \"$node\"; cat \"$node\" ;;\n  complete) echo \"$2  done  gen=3\" > \"$node\"; cat \"$node\" ;;\nesac\n",
                dir.path().join("claims").display()
            ),
        );
        script(dir.path(), "deedar", "#!/bin/sh\necho head\nexit 0\n");
        Self {
            dir,
            layout,
            parent,
            item,
        }
    }

    /// What `ljos` with `args` prints. It has to succeed.
    fn ljos(&self, args: &[&str]) -> String {
        let home = self.dir.path().join("home");
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
            .args(args)
            .current_dir(self.dir.path())
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", self.dir.path().display()),
            )
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_STATE_HOME", home.join(".state"))
            .env("XDG_RUNTIME_DIR", self.dir.path().join("run"))
            .env("VISSUE_ROOT", self.layout.root())
            .env("VISSUE_NO_ROUTE", "1")
            .env("LJOS_SEAT", "ada")
            .env("LJOS_TRACKER_GIT", "off")
            .env("LJOS_HOOKD", "off")
            .env("PACKSET_URL", "off")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.status.success(), "{args:?}\n{said}");
        said
    }

    fn state_of(&self, id: &str) -> String {
        let board = self.layout.project_issues_path("day");
        vissue_core::IssueDoc::parse_file("day", &board)
            .unwrap()
            .headings
            .into_iter()
            .find(|heading| heading.id == id)
            .unwrap()
            .state
    }

    /// The tickets that hold records name.
    fn held(&self) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(self.dir.path().join("run/ljos")) else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().starts_with("hold-"))
            .map(|entry| std::fs::read_to_string(entry.path()).unwrap())
            .filter_map(|record| record.lines().nth(5).map(str::to_string))
            .collect()
    }
}

#[test]
fn finishing_the_last_plan_item_names_the_parent_finish_command() {
    let plan = Plan::new();
    let said = plan.ljos(&["finish", &plan.item]);
    assert!(
        said.contains(&format!(
            "plan complete, so run `ljos finish {} --lesson \"...\"`.",
            plan.parent
        )),
        "last item did not name parent finish:\n{said}"
    );
    assert!(
        !said.contains("the sitting on"),
        "nobody sat on it:\n{said}"
    );
}

/// A checklist heading with a `kind: signoff` note and no skeleton run
/// is ticked, and the heading is `DONE`.
#[test]
fn a_checklist_heading_with_a_signoff_note_and_no_run_is_ticked() {
    let plan = Plan::new();
    vissue_core::ops::note(&plan.layout, &plan.item, "kind: signoff").unwrap();
    let said = plan.ljos(&["finish", &plan.item]);
    assert!(said.contains(&format!("ticked {}", plan.item)), "{said}");
    assert_eq!(plan.state_of(&plan.item), "DONE", "{said}");
}

/// A window that sat on a plan item holds the item. The tick ends that
/// sitting: no hold names the done item, and its node in the claim graph is
/// complete.
#[test]
fn a_ticked_item_is_no_longer_an_open_sitting() {
    let plan = Plan::new();
    let claimed = plan.ljos(&["claim", &plan.item]);
    assert_eq!(plan.held(), [plan.item.as_str()], "{claimed}");

    let said = plan.ljos(&["finish", &plan.item]);
    assert!(said.contains(&format!("ticked {}", plan.item)), "{said}");
    assert!(
        said.contains(&format!("the sitting on {} ended", plan.item)),
        "{said}"
    );
    assert_eq!(plan.state_of(&plan.item), "DONE", "{said}");
    assert_eq!(plan.held(), Vec::<String>::new(), "{said}");
    let nodes: Vec<String> = std::fs::read_dir(plan.dir.path().join("claims"))
        .unwrap()
        .map(|node| std::fs::read_to_string(node.unwrap().path()).unwrap())
        .collect();
    assert!(
        matches!(&nodes[..], [node] if node.contains("  done  ")),
        "{nodes:?}\n{said}"
    );
}
