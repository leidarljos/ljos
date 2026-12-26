//! A harness config written under one home has to start under another.
//!
//! the editor harness syncs `mcp.json` onto a cloud VM. An absolute path from the
//! machine that wrote it (`/home/box/.cargo/bin/ljos-mcp`) is not there,
//! so the client discovers no tools.

ljos_test_boot::harness!();
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn exe(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_ljos")).with_file_name(name)
}

fn install_pair(dir: &Path) {
    fs::create_dir_all(dir).unwrap();
    for name in ["ljos", "ljos-mcp"] {
        let dest = dir.join(name);
        ljos_cli::copy_executable(&exe(name), &dest).unwrap();
    }
}

fn stub(path: &Path) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    ljos_cli::install_executable(path, "#!/bin/sh\nprintf ran > \"$1\"\n").unwrap();
}

fn onboard_with_path(ljos: &Path, home: &Path, path: &str, args: &[&str]) -> std::process::Output {
    let tracker = home.join("tracker");
    fs::create_dir_all(tracker.join("Software")).unwrap();
    fs::create_dir_all(home.join(".local/share")).unwrap();
    fs::create_dir_all(home.join("run")).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    return Command::new(ljos)
        .args(args)
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", home)
        .env("PATH", path)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("XDG_CACHE_HOME", home.join(".cache"))
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .env("XDG_RUNTIME_DIR", home.join("run"))
        .env("PACKSET_URL", "off")
        .env("DEEDAR_HOST_SIGNING_KEY", "off")
        .env(
            "DEEDAR_URL",
            format!("file://{}", home.join("deeds").display()),
        )
        .env("VISSUE_ROOT", &tracker)
        .env("ISSUE_ROOT", &tracker)
        .env("GIT_CONFIG_GLOBAL", home.join("gitconfig"))
        .env("GIT_CONFIG_SYSTEM", home.join("gitconfig"))
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .unwrap();
}

fn onboard(ljos: &Path, home: &Path, args: &[&str]) -> std::process::Output {
    onboard_with_path(
        ljos,
        home,
        &format!("{}:/usr/bin:/bin", ljos.parent().unwrap().display()),
        args,
    )
}

fn said(out: &std::process::Output) -> String {
    format!(
        "status {}\n{}{}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn json_command(path: &Path) -> (String, Vec<String>) {
    let doc: serde_json::Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    let entry = &doc["mcpServers"]["ljos"];
    let command = entry["command"].as_str().unwrap_or("").to_string();
    let args = entry
        .get("args")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    (command, args)
}

fn toml_command(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find_map(|line| {
            let rest = line.strip_prefix("command")?.trim_start();
            let rest = rest.strip_prefix('=')?.trim();
            let quote = rest.chars().next()?;
            if quote != '"' && quote != '\'' {
                return None;
            }
            rest[1..].split(quote).next().map(str::to_string)
        })
        .unwrap_or_default()
}

/// Run `command` as a harness would, under `home`, with only `bin` on PATH
/// ahead of the system directories. The config bytes are not rewritten.
fn launch(command: &str, args: &[String], home: &Path, bin: &Path) -> std::process::Output {
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    return Command::new(command)
        .args(args)
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", home)
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .output()
        .unwrap();
}

#[test]
fn a_config_written_under_one_home_runs_under_another() {
    let root = tempfile::tempdir().unwrap();
    let home_a = root.path().join("home-a");
    let bin_a = home_a.join(".cargo/bin");
    install_pair(&bin_a);
    let ljos = bin_a.join("ljos");

    let out = onboard(&ljos, &home_a, &["onboard", "--harness", "cursor"]);
    assert!(out.status.success(), "{}", said(&out));
    let cursor = home_a.join(".cursor/mcp.json");
    let written = fs::read(cursor).unwrap();
    let (command, args) = json_command(&home_a.join(".cursor/mcp.json"));
    assert!(
        !command.contains(home_a.to_str().unwrap()),
        "command names the home that wrote it: {command}"
    );
    assert!(
        !Path::new(&command).is_absolute(),
        "command is an absolute path: {command}"
    );

    let out = onboard(&ljos, &home_a, &["onboard", "--harness", "codex"]);
    assert!(out.status.success(), "{}", said(&out));
    let codex = fs::read_to_string(home_a.join(".codex/config.toml")).unwrap();
    let codex_command = toml_command(&codex);
    assert_eq!(codex_command, command, "{codex}");

    let out = onboard(&ljos, &home_a, &["onboard", "--harness", "claude"]);
    assert!(out.status.success(), "{}", said(&out));
    let (claude_command, _) = json_command(&home_a.join(".claude.json"));
    assert_eq!(claude_command, command);
    assert!(
        !claude_command.contains(home_a.to_str().unwrap()),
        "{claude_command}"
    );

    let out = onboard(&ljos, &home_a, &["onboard", "--harness", "json"]);
    assert!(out.status.success(), "{}", said(&out));
    let pasted: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(pasted["mcpServers"]["ljos"]["command"], command);

    // The file is used as written. The binary from home A is gone, which
    // is the cloud VM: that directory does not exist there.
    fs::remove_dir_all(&bin_a).unwrap();
    let home_b = root.path().join("home-b");
    let bin_b = home_b.join("bin");
    let marker = home_b.join("ran");
    stub(&bin_b.join("ljos-mcp"));
    fs::create_dir_all(home_b.join(".cursor")).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    fs::write(home_b.join(".cursor/mcp.json"), &written).unwrap();
    assert_eq!(fs::read(home_b.join(".cursor/mcp.json")).unwrap(), written);

    let mut args = args;
    args.push(marker.display().to_string());
    let ran = launch(&command, &args, &home_b, &bin_b);
    assert!(ran.status.success(), "{}", said(&ran));
    assert_eq!(fs::read_to_string(&marker).unwrap(), "ran");
}

#[test]
fn onboard_replaces_an_absolute_server_path() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let bin = home.join(".cargo/bin");
    install_pair(&bin);
    fs::create_dir_all(home.join(".cursor")).unwrap();
    #[expect(clippy::disallowed_methods, reason = "writes a file that is not a git hook")] fs::write(
        home.join(".cursor/mcp.json"),
        "{\n  \"mcpServers\": {\n    \"ljos\": {\n      \"command\": \"/home/box/.cargo/bin/ljos-mcp\",\n      \"args\": []\n    }\n  }\n}\n",
    )
    .unwrap();
    let out = onboard(
        &bin.join("ljos"),
        &home,
        &["onboard", "--harness", "cursor"],
    );
    assert!(out.status.success(), "{}", said(&out));
    let (command, _) = json_command(&home.join(".cursor/mcp.json"));
    assert_eq!(command, "ljos-mcp");
    assert!(!command.contains("/home/box"), "{command}");
}

/// A stale `ljos-mcp` left in another directory still exists, but it is
/// not this install, so it is replaced like a missing one.
#[test]
fn onboard_replaces_an_absolute_server_path_from_another_install() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let bin = home.join(".local/bin");
    install_pair(&bin);
    let old = home.join("old/bin/ljos-mcp");
    stub(&old);
    fs::create_dir_all(home.join(".cursor")).unwrap();
    let doc = serde_json::json!({ "mcpServers": { "ljos": { "command": old, "args": [] } } });
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    fs::write(home.join(".cursor/mcp.json"), doc.to_string()).unwrap();
    let out = onboard(
        &bin.join("ljos"),
        &home,
        &["onboard", "--harness", "cursor"],
    );
    assert!(out.status.success(), "{}", said(&out));
    let (command, _) = json_command(&home.join(".cursor/mcp.json"));
    assert_eq!(command, "ljos-mcp", "{}", said(&out));
}

#[test]
fn onboard_keeps_an_absolute_server_path_that_exists_here() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let bin = home.join(".cargo/bin");
    install_pair(&bin);
    fs::create_dir_all(home.join(".codex")).unwrap();
    let installed = bin.join("ljos-mcp");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    fs::write(
        home.join(".codex/config.toml"),
        format!(
            "[mcp_servers.ljos]\ncommand = \"{}\"\nargs = []\n",
            installed.display()
        ),
    )
    .unwrap();
    let out = onboard_with_path(
        &bin.join("ljos"),
        &home,
        "/usr/bin:/bin",
        &["onboard", "--harness", "codex"],
    );
    assert!(out.status.success(), "{}", said(&out));
    let text = fs::read_to_string(home.join(".codex/config.toml")).unwrap();
    assert!(
        text.contains(&format!("command = \"{}\"", installed.display())),
        "{text}"
    );
}

#[test]
fn onboard_writes_an_absolute_command_when_path_cannot_find_ljos_mcp() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let bin = home.join(".cargo/bin");
    install_pair(&bin);
    let out = onboard_with_path(
        &bin.join("ljos"),
        &home,
        "/usr/bin:/bin",
        &["onboard", "--harness", "cursor"],
    );
    assert!(out.status.success(), "{}", said(&out));
    let (command, _) = json_command(&home.join(".cursor/mcp.json"));
    assert_eq!(command, bin.join("ljos-mcp").display().to_string());
    let output = said(&out);
    assert!(
        output.contains("PATH does not resolve ljos-mcp"),
        "{output}"
    );

    let out = onboard_with_path(
        &bin.join("ljos"),
        &home,
        "/usr/bin:/bin",
        &["onboard", "--harness", "json"],
    );
    assert!(out.status.success(), "{}", said(&out));
    let pasted: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        pasted["mcpServers"]["ljos"]["command"],
        bin.join("ljos-mcp").display().to_string()
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("PATH does not resolve ljos-mcp"),
        "stderr: {err}\nstdout: {}",
        String::from_utf8_lossy(&out.stdout)
    );
}

#[test]
fn onboard_writes_an_absolute_command_when_path_points_to_another_install() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let bin = home.join(".cargo/bin");
    install_pair(&bin);
    let stale = root.path().join("stale/bin");
    stub(&stale.join("ljos-mcp"));
    let path = format!("{}:{}:/usr/bin:/bin", stale.display(), bin.display());
    let out = onboard_with_path(
        &bin.join("ljos"),
        &home,
        &path,
        &["onboard", "--harness", "cursor"],
    );
    assert!(out.status.success(), "{}", said(&out));
    let (command, _) = json_command(&home.join(".cursor/mcp.json"));
    assert_eq!(
        command,
        bin.join("ljos-mcp").display().to_string(),
        "{command}"
    );
    let said = said(&out);
    assert!(
        said.contains(&format!(
            "PATH resolves ljos-mcp to {}/ljos-mcp",
            stale.display()
        )),
        "{said}"
    );
}

/// Doctor warns when a bare `ljos-mcp` resolves to a stale copy earlier on
/// PATH and says to run onboard. Onboard has to change the command, or
/// the next doctor warns again.
#[test]
fn onboard_replaces_a_bare_command_that_runs_another_binary() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let bin = home.join(".cargo/bin");
    install_pair(&bin);
    let stale = root.path().join("stale/bin");
    stub(&stale.join("ljos-mcp"));
    let config = home.join(".codex/config.toml");
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    let bare = "[mcp_servers.ljos]\ncommand = \"ljos-mcp\"\nargs = []\n";
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    fs::write(&config, bare).unwrap();
    let path = format!("{}:{}:/usr/bin:/bin", stale.display(), bin.display());
    let out = onboard_with_path(
        &bin.join("ljos"),
        &home,
        &path,
        &["onboard", "--harness", "codex"],
    );
    assert!(out.status.success(), "{}", said(&out));
    let text = fs::read_to_string(&config).unwrap();
    assert_eq!(
        toml_command(&text),
        bin.join("ljos-mcp").display().to_string(),
        "{text}\n{}",
        said(&out)
    );

    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    fs::write(&config, bare).unwrap();
    let out = onboard(&bin.join("ljos"), &home, &["onboard", "--harness", "codex"]);
    assert!(out.status.success(), "{}", said(&out));
    let text = fs::read_to_string(&config).unwrap();
    assert_eq!(toml_command(&text), "ljos-mcp", "{text}");
}

#[test]
fn onboard_rewrites_only_the_ljos_entry_in_toml() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let bin = home.join(".cargo/bin");
    install_pair(&bin);
    fs::create_dir_all(home.join(".codex")).unwrap();
    #[expect(clippy::disallowed_methods, reason = "writes a file that is not a git hook")] fs::write(
        home.join(".codex/config.toml"),
        "[mcp_servers.ljos]\ncommand = \"/home/box/.cargo/bin/ljos-mcp\"\nargs = []\n\n[mcp_servers.ljos-dev]\ncommand = \"/opt/pinned/ljos-mcp\"\nargs = []\n# keep /home/box/.cargo/bin/ljos-mcp in this comment\n",
    )
    .unwrap();
    let out = onboard(&bin.join("ljos"), &home, &["onboard", "--harness", "codex"]);
    assert!(out.status.success(), "{}", said(&out));
    let text = fs::read_to_string(home.join(".codex/config.toml")).unwrap();
    assert!(
        text.contains("[mcp_servers.ljos]\ncommand = \"ljos-mcp\""),
        "{text}"
    );
    assert!(
        text.contains("[mcp_servers.ljos-dev]\ncommand = \"/opt/pinned/ljos-mcp\""),
        "{text}"
    );
    assert!(
        text.contains("# keep /home/box/.cargo/bin/ljos-mcp in this comment"),
        "{text}"
    );
}

#[test]
fn onboard_does_not_rewrite_a_sibling_hermes_command() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let bin = home.join(".cargo/bin");
    install_pair(&bin);
    fs::create_dir_all(home.join(".hermes")).unwrap();
    #[expect(clippy::disallowed_methods, reason = "writes a file that is not a git hook")] fs::write(
        home.join(".hermes/config.yaml"),
        "mcp_servers:\n  ljos-dev:\n    command: /opt/pinned/ljos-mcp\n  ljos:\n    command: /home/box/.cargo/bin/ljos-mcp\n",
    )
    .unwrap();
    let out = onboard(
        &bin.join("ljos"),
        &home,
        &["onboard", "--harness", "hermes"],
    );
    assert!(out.status.success(), "{}", said(&out));
    let text = fs::read_to_string(home.join(".hermes/config.yaml")).unwrap();
    assert!(
        text.contains("  ljos-dev:\n    command: /opt/pinned/ljos-mcp"),
        "{text}"
    );
    assert!(text.contains("  ljos:\n    command: ljos-mcp"), "{text}");
}

/// The goose marker opens the `ljos:` extension. A sibling listed after
/// it is not part of that entry, however close it sits.
#[test]
fn onboard_does_not_rewrite_a_sibling_goose_command() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let bin = home.join(".cargo/bin");
    install_pair(&bin);
    fs::create_dir_all(home.join(".config/goose")).unwrap();
    let config = "extensions:\n  ljos:\n    enabled: true\n    type: stdio\n  developer:\n    enabled: true\n    cmd: /home/otherbox/.cargo/bin/ljos-mcp\n";
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    fs::write(home.join(".config/goose/config.yaml"), config).unwrap();
    let out = onboard(&bin.join("ljos"), &home, &["onboard", "--harness", "goose"]);
    assert!(out.status.success(), "{}", said(&out));
    let text = fs::read_to_string(home.join(".config/goose/config.yaml")).unwrap();
    assert_eq!(text, config);

    let stale = config.replace(
        "    type: stdio\n",
        "    type: stdio\n    cmd: /home/otherbox/.cargo/bin/ljos-mcp\n",
    );
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    fs::write(home.join(".config/goose/config.yaml"), &stale).unwrap();
    let out = onboard(&bin.join("ljos"), &home, &["onboard", "--harness", "goose"]);
    assert!(out.status.success(), "{}", said(&out));
    let text = fs::read_to_string(home.join(".config/goose/config.yaml")).unwrap();
    assert_eq!(
        text,
        stale.replacen("/home/otherbox/.cargo/bin/ljos-mcp", "ljos-mcp", 1)
    );
}

fn tree(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    fn walk(dir: &Path, root: &Path, out: &mut Vec<String>) {
        let Ok(read) = fs::read_dir(dir) else {
            return;
        };
        for entry in read.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, root, out);
            } else if let Ok(rel) = path.strip_prefix(root) {
                out.push(rel.display().to_string());
            }
        }
    }
    walk(root, root, &mut out);
    out.sort();
    out
}

/// A dry run names each path it would write and leaves the tree as it was.
#[test]
fn onboard_dry_run_says_would_write_and_writes_nothing() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().join("home");
    let bin = home.join(".cargo/bin");
    install_pair(&bin);
    let ljos = bin.join("ljos");
    let server = bin.join("ljos-mcp");

    let before = tree(&home);
    let out = onboard_with_path(
        &ljos,
        &home,
        "/usr/bin:/bin",
        &["onboard", "--harness", "json", "--dry-run"],
    );
    assert!(out.status.success(), "{}", said(&out));
    let err = String::from_utf8_lossy(&out.stderr);
    let note = format!("would write {}", server.display());
    assert!(err.contains(&note), "stderr: {err}");
    assert!(!err.contains("wrote"), "stderr: {err}");
    let pasted: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        pasted["mcpServers"]["ljos"]["command"],
        server.display().to_string()
    );
    assert_eq!(tree(&home), before, "json dry run wrote a file");

    let out = onboard_with_path(
        &ljos,
        &home,
        "/usr/bin:/bin",
        &["onboard", "--harness", "cursor", "--dry-run"],
    );
    assert!(out.status.success(), "{}", said(&out));
    let text = said(&out);
    assert!(text.contains("would write"), "{text}");
    assert!(!text.contains("wrote"), "{text}");
    assert_eq!(tree(&home), before, "cursor dry run wrote a file");
    assert!(!home.join(".cursor/mcp.json").exists());
}
