//! A home with a real `vissue` and `deedar`, and a git tracker in commit
//! mode, for the tests that store deeds and file tickets.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

#[path = "sibling.rs"]
mod sibling;

pub const ISSUE: &str = "demo-a1b2";

/// A second issue on the board, so a note that lands on the wrong one shows.
pub const OTHER: &str = "demo-c3d4";

pub struct World {
    root: tempfile::TempDir,
    path: String,
}

impl World {
    pub fn new() -> Self {
        let vissue = sibling::require("vissue").unwrap_or_else(|line| panic!("{line}"));
        Self::from_vissue(vissue)
    }

    /// The `vissue` on `PATH`, without the pin's version check.
    ///
    /// The encrypt test uses this so a vissue that takes `--encrypt` can
    /// run. `deedar` is still the pin.
    pub fn with_vissue_on_path() -> Self {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let vissue = std::env::split_paths(&path).find_map(|dir| {
            let bin = dir.join("vissue");
            bin.is_file().then_some(bin)
        });
        let Some(vissue) = vissue else {
            panic!("vissue is not on PATH");
        };
        Self::from_vissue(vissue)
    }

    fn from_vissue(vissue: PathBuf) -> Self {
        let deedar = sibling::require("deedar").unwrap_or_else(|line| panic!("{line}"));
        let root = tempfile::tempdir().unwrap();
        for dir in [
            "home/.config/deedar",
            "home/.local/share/deedar/store",
            "home/.local/state",
            "run",
            "tracker/Software/demo",
        ] {
            std::fs::create_dir_all(root.path().join(dir)).unwrap();
        }
        #[expect(clippy::disallowed_methods, reason = "writes a file that is not a git hook")] std::fs::write(
            root.path().join("gitconfig"),
            "[core]\n\thooksPath = /dev/null\n[user]\n\tname = Ada Example\n\temail = ada@example.invalid\n",
        )
        .unwrap();
        let mut dirs = vec![
            vissue.parent().unwrap().to_path_buf(),
            deedar.parent().unwrap().to_path_buf(),
        ];
        dirs.extend([PathBuf::from("/usr/bin"), PathBuf::from("/bin")]);
        let path = std::env::join_paths(dirs)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let world = Self { root, path };
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            world.tracker().join("Software/demo/issues.org"),
            format!("* TODO [#B] Scoreboard\n:PROPERTIES:\n:ID:         {ISSUE}\n:END:\n"),
        )
        .unwrap();
        world.git(&["init", "-q"]);
        world.git(&["add", "."]);
        world.git(&["commit", "-q", "-m", "seed"]);
        world
    }

    /// Append a second heading and commit it, the way [`World::new`] writes
    /// the first, so the board and the commit count agree.
    pub fn second_issue(&self) {
        let path = self.tracker().join("Software/demo/issues.org");
        let mut org = std::fs::read_to_string(&path).unwrap();
        if !org.ends_with('\n') {
            org.push('\n');
        }
        org.push_str(&format!(
            "* TODO [#B] Other\n:PROPERTIES:\n:ID:         {OTHER}\n:END:\n"
        ));
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&path, org).unwrap();
        self.git(&["add", "Software/demo/issues.org"]);
        self.git(&["commit", "-q", "-m", "second issue"]);
    }

    pub fn dir(&self) -> &Path {
        self.root.path()
    }

    pub fn tracker(&self) -> PathBuf {
        self.root.path().join("tracker")
    }

    pub fn store(&self) -> PathBuf {
        self.root.path().join("home/.local/share/deedar/store")
    }

    pub fn command(&self, program: &str) -> Command {
        let home = self.root.path().join("home");
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut cmd = Command::new(program);
        cmd.env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("PATH", &self.path)
            .env("HOME", &home)
            .env("USER", "ada")
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_DATA_HOME", home.join(".local/share"))
            .env("XDG_STATE_HOME", home.join(".local/state"))
            .env("XDG_RUNTIME_DIR", self.root.path().join("run"))
            .env("DEEDAR_URL", format!("file://{}", self.store().display()))
            .env("GIT_CONFIG_GLOBAL", self.root.path().join("gitconfig"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("VISSUE_ROOT", self.tracker())
            .env("VISSUE_NO_ROUTE", "1")
            .env("LJOS_SEAT", "alice")
            .env("LJOS_TRACKER_GIT", "commit")
            .env("LJOS_HOOKD", "off")
            .env("LJOS_USER_RULES_SYNC", "off")
            .env("LJOS_NO_AUTOSTART", "1")
            .env("LJOS_SYNC_HOST", "runner")
            .env("PACKSET_URL", "off")
            .current_dir(self.root.path())
            .stdin(Stdio::null());
        cmd
    }

    pub fn git(&self, args: &[&str]) -> String {
        let out = self
            .command("git")
            .arg("-C")
            .arg(self.tracker())
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {}", said(&out));
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    pub fn commits(&self) -> usize {
        self.git(&["rev-list", "--count", "HEAD"])
            .trim()
            .parse()
            .unwrap()
    }

    /// A hold record this process's child can read. The seat is `alice`,
    /// and the pid is this test, which is the parent of `ljos`.
    pub fn hold(&self, issue: &str) {
        let run = self.dir().join("run/ljos");
        std::fs::create_dir_all(&run).unwrap();
        let comm = std::fs::read_to_string("/proc/self/comm").unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            run.join("hold-sitting"),
            format!(
                "alice\nalice\n{}\n{}\n2026-01-01T00:00:00Z\n{issue}\n-\n",
                std::process::id(),
                comm.trim()
            ),
        )
        .unwrap();
    }

    pub fn ljos(&self, args: &[&str]) -> Output {
        self.command(env!("CARGO_BIN_EXE_ljos"))
            .args(args)
            .output()
            .unwrap()
    }

    pub fn write(&self, name: &str, text: impl AsRef<[u8]>) -> String {
        let path = self.root.path().join(name);
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&path, text).unwrap();
        path.display().to_string()
    }

    /// The tracker's files and their bytes, to compare before and after.
    pub fn tracker_files(&self) -> Vec<(PathBuf, Vec<u8>)> {
        let mut out = Vec::new();
        let mut stack = vec![self.tracker()];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap().flatten() {
                let path = entry.path();
                if path.file_name().is_some_and(|n| n == ".git") {
                    continue;
                }
                if path.is_dir() {
                    stack.push(path);
                } else {
                    out.push((path.clone(), std::fs::read(&path).unwrap()));
                }
            }
        }
        out.sort();
        out
    }
}

pub fn said(out: &Output) -> String {
    format!(
        "status {:?}\nstdout:\n{}\nstderr:\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

pub fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

pub fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// Send `calls` to `ljos-mcp` with every tool listed, and return the
/// answers by id.
pub fn mcp(world: &World, calls: &[serde_json::Value]) -> Vec<serde_json::Value> {
    mcp_with_path(world, calls, None)
}

/// [`mcp`] with `front` ahead of the `ljos` directory on `PATH`.
///
/// A `vissue` shim placed there reads `VISSUE_RAN_MARKER` and writes
/// `vissue-ran` in the world directory.
pub fn mcp_with_path(
    world: &World,
    calls: &[serde_json::Value],
    front: Option<&Path>,
) -> Vec<serde_json::Value> {
    use std::io::Write as _;
    let mut lines = vec![
        serde_json::json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "probe", "version": "0"}}}),
        serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    ];
    lines.extend(calls.iter().cloned());
    let bin = PathBuf::from(env!("CARGO_BIN_EXE_ljos"));
    let path = match front {
        Some(dir) => format!(
            "{}:{}:{}",
            dir.display(),
            bin.parent().unwrap().display(),
            world.path
        ),
        None => format!("{}:{}", bin.parent().unwrap().display(), world.path),
    };
    let mut cmd = world.command(env!("CARGO_BIN_EXE_ljos-mcp"));
    cmd.env("PATH", &path)
        .env("LJOS_MCP_TOOLS", "all")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if front.is_some() {
        cmd.env("VISSUE_RAN_MARKER", world.dir().join("vissue-ran"));
    }
    let mut child = cmd.spawn().unwrap();
    let pid = child.id();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(120));
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let _ = Command::new("kill").arg(pid.to_string()).status();
    });
    let mut stdin = child.stdin.take().unwrap();
    for line in &lines {
        writeln!(stdin, "{line}").unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(!stderr(&out).contains("panicked"), "{}", said(&out));
    text.lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

/// The text blocks of the answer to call `id`.
pub fn answer(answers: &[serde_json::Value], id: u64) -> (bool, String) {
    let call = answers
        .iter()
        .find(|a| a["id"] == id)
        .unwrap_or_else(|| panic!("no answer {id}: {answers:?}"));
    assert!(call.get("error").is_none(), "{call}");
    let text = call["result"]["content"]
        .as_array()
        .map(|blocks| {
            blocks
                .iter()
                .filter_map(|b| b["text"].as_str())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    (call["result"]["isError"] == true, text)
}
