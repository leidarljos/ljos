//! Integration tests for `ljos schedule`, `ljos sitting --plan --parallel`, and MCP `ljos_schedule`.

ljos_test_boot::harness!();

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};

fn script(dir: &Path, name: &str, body: &str) {
    let path = dir.join(name);
    ljos_cli::install_executable(&path, body).unwrap();
}

fn git(root: &Path, args: &[&str]) {
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("git")
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .arg("-C")
        .arg(root)
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn run_ljos(
    dir: &Path,
    tracker: &Path,
    home: &Path,
    bin_dir: Option<&Path>,
    args: &[&str],
) -> Output {
    let path = match bin_dir {
        Some(bin) => format!("{}:/usr/bin:/bin", bin.display()),
        None => "/usr/bin:/bin".to_string(),
    };
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(args)
        .current_dir(dir)
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", path)
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join(".state"))
        .env("XDG_RUNTIME_DIR", dir.join("run"))
        .env("VISSUE_ROOT", tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_SEAT", "ada")
        .env("LJOS_TRACKER_GIT", "off")
        .env("LJOS_HOOKD", "off")
        .env("PACKSET_URL", "off")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap()
}

fn call_mcp_schedule(
    dir: &Path,
    tracker: &Path,
    home: &Path,
    arguments: serde_json::Value,
) -> serde_json::Value {
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut child = Command::new(env!("CARGO_BIN_EXE_ljos-mcp"))
        .current_dir(dir)
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_STATE_HOME", home.join(".state"))
        .env("XDG_RUNTIME_DIR", dir.join("run"))
        .env("VISSUE_ROOT", tracker)
        .env("VISSUE_NO_ROUTE", "1")
        .env("LJOS_SEAT", "")
        .env("LJOS_MCP_TOOLS", "core,schedule")
        .env("LJOS_MCP_ORPHAN_IDLE", "off")
        .env("LJOS_TRACKER_GIT", "off")
        .env("LJOS_HOOKD", "off")
        .env("PACKSET_URL", "off")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for line in [
        serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "probe", "version": "0"}
            }
        }),
        serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        serde_json::json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {"name": "ljos_schedule", "arguments": arguments}
        }),
    ] {
        writeln!(stdin, "{line}").unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "ljos-mcp failed: {stdout}\n{stderr}");
    stdout
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .find(|v| v["id"] == 2)
        .unwrap_or_else(|| panic!("no id=2 response in {stdout}"))
}

#[test]
fn ljos_schedule_json_infer_paths_and_scope_audit() {
    let dir = tempfile::tempdir().unwrap();
    let tracker = dir.path().join("tracker");
    let home = dir.path().join("home");
    let repo = dir.path().join("repo");
    std::fs::create_dir_all(tracker.join("Software/demo")).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(dir.path().join("run")).unwrap();
    std::fs::create_dir_all(repo.join("src")).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes fixture files outside git hook code"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes fixture files outside git hook code"
    )]
    std::fs::write(repo.join("src/alpha.rs"), "pub fn alpha() {}\n").unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes fixture files outside git hook code"
    )]
    std::fs::write(repo.join("src/beta.rs"), "pub fn beta() {}\n").unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes fixture files outside git hook code"
    )]
    std::fs::write(repo.join("Cargo.toml"), "[package]\nname = \"demo\"\n").unwrap();

    git(&repo, &["init", "-q"]);
    git(&repo, &["config", "user.email", "ada@example.invalid"]);
    git(&repo, &["config", "user.name", "ada"]);
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-q", "-m", "seed"]);

    let layout = vissue_core::Layout::new(&tracker, "Software");
    let alpha_files = vec!["src/alpha.rs".to_string()];
    let t1 = vissue_core::ops::create(
        &layout,
        "demo",
        "Update alpha module",
        vissue_core::ops::CreateOpts {
            quiet: true,
            files: &alpha_files,
            effort: Some("2h"),
            ..Default::default()
        },
    )
    .unwrap()
    .trim()
    .to_string();
    let t2 = vissue_core::ops::create(
        &layout,
        "demo",
        "Refactor `src/beta.rs` helpers",
        vissue_core::ops::CreateOpts {
            quiet: true,
            effort: Some("2h"),
            ..Default::default()
        },
    )
    .unwrap()
    .trim()
    .to_string();
    let cargo_files = vec!["Cargo.toml".to_string()];
    let t3 = vissue_core::ops::create(
        &layout,
        "demo",
        "Bump workspace manifest",
        vissue_core::ops::CreateOpts {
            quiet: true,
            files: &cargo_files,
            effort: Some("1h"),
            ..Default::default()
        },
    )
    .unwrap()
    .trim()
    .to_string();
    vissue_core::ops::update(&layout, &t3, None, None, Some(&t1), None).unwrap();

    let repo_s = repo.to_string_lossy().into_owned();
    let out = run_ljos(
        dir.path(),
        &tracker,
        &home,
        None,
        &[
            "schedule",
            "--project",
            "demo",
            "--workers",
            "4",
            "--infer-paths",
            "--repo-root",
            &repo_s,
            "--json",
        ],
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stdout}\n{stderr}");
    let doc: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(doc["waves"].as_array().unwrap().len(), 2, "{doc}");
    assert_eq!(
        doc["waves"][0]["shards"].as_array().unwrap().len(),
        2,
        "{doc}"
    );
    assert_eq!(doc["inferred_issues"], serde_json::json!([t2]), "{doc}");
    assert_eq!(doc["cpm"]["total_work"], 5, "{doc}");
    assert_eq!(doc["cpm"]["makespan"], 3, "{doc}");

    // Clean in-scope edit passes audit with exit 0.
    #[expect(
        clippy::disallowed_methods,
        reason = "writes fixture files outside git hook code"
    )]
    std::fs::write(repo.join("src/alpha.rs"), "pub fn alpha() -> u8 { 1 }\n").unwrap();
    let clean = run_ljos(
        dir.path(),
        &tracker,
        &home,
        None,
        &["schedule", "--audit", &t1, "--repo-root", &repo_s, "--json"],
    );
    assert!(
        clean.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&clean.stdout),
        String::from_utf8_lossy(&clean.stderr)
    );
    let clean_doc: serde_json::Value = serde_json::from_slice(&clean.stdout).unwrap();
    assert_eq!(clean_doc["clean"], true, "{clean_doc}");

    // Out-of-scope edit fails audit with exit 1 and reports Cargo.toml.
    #[expect(
        clippy::disallowed_methods,
        reason = "writes fixture files outside git hook code"
    )]
    std::fs::write(repo.join("Cargo.toml"), "[package]\nname = \"changed\"\n").unwrap();
    let dirty = run_ljos(
        dir.path(),
        &tracker,
        &home,
        None,
        &["schedule", "--audit", &t1, "--repo-root", &repo_s, "--json"],
    );
    assert_eq!(dirty.status.code(), Some(1));
    let dirty_doc: serde_json::Value = serde_json::from_slice(&dirty.stdout).unwrap();
    assert_eq!(dirty_doc["clean"], false, "{dirty_doc}");
    assert_eq!(
        dirty_doc["out_of_scope"],
        serde_json::json!(["Cargo.toml"]),
        "{dirty_doc}"
    );

    // MCP ljos_schedule works read-only with no seat for both wave planning and scope audit.
    let mcp_plan = call_mcp_schedule(
        dir.path(),
        &tracker,
        &home,
        serde_json::json!({
            "project": "demo",
            "workers": 4,
            "infer_paths": true,
            "repo_root": repo_s,
            "json": true,
        }),
    );
    assert_ne!(mcp_plan["result"]["isError"], true, "{mcp_plan}");
    let plan_text = mcp_plan["result"]["structuredContent"]["text"]
        .as_str()
        .expect("structured text");
    let mcp_doc: serde_json::Value = serde_json::from_str(plan_text).unwrap();
    assert_eq!(mcp_doc["waves"].as_array().unwrap().len(), 2, "{mcp_doc}");
    assert_eq!(
        mcp_doc["inferred_issues"],
        serde_json::json!([t2]),
        "{mcp_doc}"
    );

    let mcp_audit = call_mcp_schedule(
        dir.path(),
        &tracker,
        &home,
        serde_json::json!({
            "audit": t1,
            "repo_root": repo_s,
            "json": true,
        }),
    );
    assert_ne!(mcp_audit["result"]["isError"], true, "{mcp_audit}");
    let audit_text = mcp_audit["result"]["structuredContent"]["text"]
        .as_str()
        .expect("structured text");
    let mcp_audit_doc: serde_json::Value = serde_json::from_str(audit_text).unwrap();
    assert_eq!(mcp_audit_doc["clean"], false, "{mcp_audit_doc}");
    assert_eq!(
        mcp_audit_doc["out_of_scope"],
        serde_json::json!(["Cargo.toml"]),
        "{mcp_audit_doc}"
    );
}

#[test]
fn sitting_plan_parallel_omits_ordered_and_allows_wave_zero_parallelism() {
    let dir = tempfile::tempdir().unwrap();
    let tracker = dir.path().join("tracker");
    let home = dir.path().join("home");
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(tracker.join("Software/day")).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(dir.path().join("run")).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes fixture files outside git hook code"
    )]
    std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();

    script(
        &bin,
        "vissue",
        &format!(
            "#!/bin/sh\ncase \"$1\" in\n  show) printf '%s\\n' '{{\"id\":\"'\"$2\"'\",\"title\":\"Parallel work\",\"state\":\"TODO\",\"org_tags\":[\"plan\"]}}' ;;\n  recall) echo noted ;;\n  identity) printf '%s\\n' 'vissue test' 'root={}' 'prefix=Software' ;;\n  note|claim|update) echo ok ;;\n  children) echo '[]' ;;\nesac\nexit 0\n",
            tracker.display()
        ),
    );
    script(
        &bin,
        "claimdag",
        "#!/bin/sh\ncase \"$1\" in\n  list) echo '[]' ;;\n  get) echo 'not found' >&2; exit 1 ;;\n  upsert|claim) echo gen=2 ;;\nesac\nexit 0\n",
    );
    script(&bin, "deedar", "#!/bin/sh\necho head\nexit 0\n");

    let out = run_ljos(
        dir.path(),
        &tracker,
        &home,
        Some(&bin),
        &[
            "sitting",
            "--plan",
            "Parallel work",
            "-p",
            "day",
            "--top",
            "--parallel",
            "--",
            "shard one",
            "shard two",
        ],
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{stdout}\n{stderr}");
    assert!(
        stdout.contains("mode: parallel (run `ljos schedule` to shard waves)"),
        "{stdout}"
    );

    let board = std::fs::read_to_string(tracker.join("Software/day/issues.org")).unwrap();
    assert!(!board.contains(":ORDERED:"), "{board}");
    assert!(board.contains(":plan:"), "{board}");

    let sched = run_ljos(
        dir.path(),
        &tracker,
        &home,
        Some(&bin),
        &[
            "schedule",
            "--project",
            "day",
            "--no-group-subtrees",
            "--no-fence-active",
            "--json",
        ],
    );
    let s_out = String::from_utf8_lossy(&sched.stdout);
    let s_err = String::from_utf8_lossy(&sched.stderr);
    assert!(sched.status.success(), "{s_out}\n{s_err}");
    let doc: serde_json::Value = serde_json::from_str(&s_out).unwrap();
    assert_eq!(doc["waves"].as_array().unwrap().len(), 1, "{doc}");
    assert_eq!(
        doc["waves"][0]["shards"].as_array().unwrap().len(),
        3,
        "{doc}"
    );
}
