//! A brand-new seat following the README quickstart and the getting-started
//! page, then a second order that page does not show.
//!
//! The home, the XDG directories and the pack port are empty. No config
//! file, no store and no writer exist until a documented command creates
//! them. `install.sh` and the release download need the network, so those
//! lines are skipped. The Install section says that script still sets up
//! the tracker, the memory writer and the deed store, which is `ljos
//! onboard` when no coding tool is installed. That command runs in the
//! skipped line's place. Every other command is the one the page prints.
//! The version check `ljos doctor` makes asks a sparse-index stand-in on the
//! seat's `PATH`, so no step reads the public network. The check that the
//! index did not answer replaces that stand-in with a curl that fails for it.

#![allow(
    clippy::disallowed_macros,
    reason = "a test writes its notes to the test harness, not to a person"
)]

ljos_test_boot::harness!();

#[path = "common/doc_text.rs"]
mod doc_text;
#[path = "common/pty.rs"]
mod pty;
#[path = "common/registry.rs"]
mod registry;
#[path = "common/tools.rs"]
mod tools;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const README_START: &str = "<!-- ljos-quickstart:start -->";
const README_END: &str = "<!-- ljos-quickstart:end -->";

/// Session variables a parent runner would leak into a first shell.
const SESSION_VARS: &[&str] = &[
    "CLAUDE_CODE_SESSION_ID",
    "CODEX_THREAD_ID",
    "CODEX_SESSION_ID",
    "CURSOR_CONVERSATION_ID",
    "LJOS_SEAT",
];

const NOISE: &[&str] = &[
    "panicked at",
    "stack backtrace",
    "RUST_BACKTRACE",
    "Caused by:",
    "anyhow::",
    "ljos_cli::",
    "packset_client::",
    "called `Result",
    "called `Option",
    "unwrap()",
    "Os {",
    "Error {",
    "Custom {",
    "thread '",
    ".rs:",
    "Box<dyn",
    "internal error",
    "not yet implemented",
];

const LESSON: &str = "The lexical default is BM25+. It beat BM25 by two points on turns.";

const NO_HITS: &str =
    "Nothing matched \"which fusion\". Try a shorter query, such as: ljos search fusion";

struct DocStep {
    place: String,
    command: String,
    /// Ticket ids printed in the sample under this command, in order.
    sample_ids: Vec<String>,
}

struct Seat {
    root: PathBuf,
    /// The home directory. The documented steps run here, and it is not a git checkout.
    work: PathBuf,
    elsewhere: PathBuf,
    env: BTreeMap<String, String>,
}

impl Seat {
    /// The seat's `~/.local/bin`, first on its `PATH`.
    fn bin(&self) -> PathBuf {
        self.root.join("home/.local/bin")
    }

    fn open() -> Self {
        let base = seat_base().unwrap_or_else(|line| panic!("{line}"));
        let root = tempfile::Builder::new()
            .prefix(".ljos-first-run-")
            .tempdir_in(base)
            .unwrap_or_else(|err| panic!("seat root: {err}"))
            .keep();
        let home = root.join("home");
        let bin = home.join(".local/bin");
        let work = home.clone();
        let elsewhere = root.join("elsewhere");
        for dir in [
            &bin,
            &home.join(".config"),
            &home.join(".local/share"),
            &home.join(".local/state"),
            &home.join(".cache"),
            &root.join("tmp"),
            &root.join("run"),
            &elsewhere,
        ] {
            std::fs::create_dir_all(dir)
                .unwrap_or_else(|err| panic!("create {}: {err}", dir.display()));
        }
        ljos_cli::change_mode(root.join("run"), 0o700).unwrap();
        link_programs(&bin);
        registry::stand_in(&bin, Duration::ZERO);
        let port = free_port();
        let mut env = BTreeMap::new();
        env.insert("HOME".into(), home.display().to_string());
        env.insert("PATH".into(), format!("{}:/usr/bin:/bin", bin.display()));
        env.insert(
            "XDG_CONFIG_HOME".into(),
            home.join(".config").display().to_string(),
        );
        env.insert(
            "XDG_DATA_HOME".into(),
            home.join(".local/share").display().to_string(),
        );
        env.insert(
            "XDG_STATE_HOME".into(),
            home.join(".local/state").display().to_string(),
        );
        env.insert(
            "XDG_CACHE_HOME".into(),
            home.join(".cache").display().to_string(),
        );
        env.insert(
            "XDG_RUNTIME_DIR".into(),
            root.join("run").display().to_string(),
        );
        env.insert("TMPDIR".into(), root.join("tmp").display().to_string());
        env.insert("PACKSET_PORT".into(), port.to_string());
        env.insert("NO_COLOR".into(), "1".into());
        env.insert("TERM".into(), "xterm".into());
        env.insert("GIT_TERMINAL_PROMPT".into(), "0".into());
        env.insert("GIT_CONFIG_NOSYSTEM".into(), "1".into());
        // The writer this seat starts finds an encoder installed beside the
        // packsetd it links. The pages below are the no-encoder ones.
        env.insert("INSIDE_EMBED".into(), "off".into());
        env.insert("LANG".into(), "C.UTF-8".into());
        for name in SESSION_VARS {
            assert!(
                !env.contains_key(*name),
                "{name} leaked into a first-run seat"
            );
        }
        Self {
            root,
            work,
            elsewhere,
            env,
        }
    }

    fn run(&mut self, line: &str, cwd: &Path, limit: Duration) -> (i32, String, Duration) {
        if let Some(rest) = line.trim().strip_prefix("export ") {
            return self.export(line, rest);
        }
        let started = Instant::now();
        let term = pty::Pty::open();
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut cmd = Command::new("bash");
        cmd.arg("-c").arg(line);
        cmd.current_dir(cwd);
        cmd.env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling());
        cmd.envs(&self.env);
        cmd.stdin(Stdio::null());
        term.attach_output(&mut cmd);
        let mut child = term.spawn(&mut cmd);
        let pid = child.id();
        let done = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&done);
        std::thread::spawn(move || {
            let deadline = Instant::now() + limit;
            while Instant::now() < deadline {
                if flag.load(Ordering::SeqCst) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            #[expect(
                clippy::disallowed_methods,
                reason = "starts a program outside git hook code"
            )]
            let _ = Command::new("kill")
                .args(["-s", "KILL", "--", &format!("-{pid}")])
                .status();
        });
        let status = child.wait().unwrap_or_else(|err| panic!("{line}: {err}"));
        done.store(true, Ordering::SeqCst);
        let elapsed = started.elapsed();
        (
            status.code().unwrap_or(127),
            plain(&settled(&term)),
            elapsed,
        )
    }

    fn export(&mut self, line: &str, body: &str) -> (i32, String, Duration) {
        let started = Instant::now();
        let name = body.split('=').next().unwrap_or("").trim();
        if name.is_empty() || name.contains(char::is_whitespace) {
            return (2, format!("could not read `{line}`"), started.elapsed());
        }
        let script = format!("{line}\nprintf '%s' \"${{{name}}}\"");
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let out = Command::new("bash")
            .arg("-c")
            .arg(&script)
            .current_dir(&self.work)
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .envs(&self.env)
            .stdin(Stdio::null())
            .output()
            .unwrap_or_else(|err| panic!("{line}: {err}"));
        let code = out.status.code().unwrap_or(1);
        if code == 0 {
            self.env.insert(
                name.to_string(),
                String::from_utf8_lossy(&out.stdout).into_owned(),
            );
        }
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        (code, text, started.elapsed())
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        if let Some(port) = self
            .env
            .get("PACKSET_PORT")
            .and_then(|raw| raw.parse().ok())
        {
            ljos_test_boot::reap_listener(port);
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let _ = Command::new("packset")
            .arg("stop")
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .envs(&self.env)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn link_programs(bin: &Path) {
    use std::os::unix::fs::symlink;
    // A copy, not a link. `ljos uninstall` follows the running binary and
    // would replace the build this test was compiled against.
    for (name, src) in [
        ("ljos", env!("CARGO_BIN_EXE_ljos")),
        ("ljos-mcp", env!("CARGO_BIN_EXE_ljos-mcp")),
    ] {
        ljos_cli::copy_executable(Path::new(src), &bin.join(name))
            .unwrap_or_else(|err| panic!("copy {name}: {err}"));
    }
    for name in [
        "vissue",
        "claimdag",
        "deedar",
        "packset",
        "packsetd",
        "ljos-policyd",
        "ljos-consensus",
        "age",
        "age-keygen",
    ] {
        if let Some(path) = which(name) {
            #[expect(
                clippy::disallowed_methods,
                reason = "links a path that is not a git hook"
            )]
            let _ = symlink(&path, bin.join(name));
        }
    }
}

/// A `curl` that fails for crates.io and runs the real one for anything
/// else. The unreachable-crates.io check installs it over the stand-in, so
/// that row does not depend on whether this host can reach the registry.
///
/// The real `curl` is the one on this test's `PATH`, found before the stub
/// is installed. With none, the stub fails other calls as a missing `curl`.
fn stub_unreachable_crates_io(bin: &Path) {
    let real = which("curl");
    ljos_cli::install_executable(&bin.join("curl"), curl_stub(real.as_deref()))
        .unwrap_or_else(|err| panic!("curl stub: {err}"));
}

fn curl_stub(real: Option<&Path>) -> String {
    let rest = match real {
        Some(real) => format!(
            "exec '{}' \"$@\"\n",
            real.display().to_string().replace('\'', r"'\''")
        ),
        None => "echo 'curl: not found on PATH' >&2\nexit 127\n".to_string(),
    };
    format!(
        "#!/bin/sh\n\
         for arg in \"$@\"; do\n\
         \x20 case \"$arg\" in\n\
         \x20   https://index.crates.io/*|https://crates.io/*) echo 'curl: (6) Could not resolve host: crates.io' >&2; exit 6;;\n\
         \x20 esac\n\
         done\n\
         {rest}"
    )
}

#[test]
fn the_curl_stub_runs_the_curl_on_path_for_other_urls() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("it's curl");
    ljos_cli::install_executable(&real, "#!/bin/sh\necho \"real curl: $*\"\n").unwrap();
    let stub = dir.path().join("stub");
    ljos_cli::install_executable(&stub, curl_stub(Some(&real))).unwrap();
    let run = |url: &str| {
        #[expect(
            clippy::disallowed_methods,
            reason = "runs the curl stub a first-run seat gets"
        )]
        let out = std::process::Command::new(&stub)
            .args(["-fsS", url])
            .output()
            .unwrap();
        out
    };
    let other = run("https://example.invalid/x");
    assert!(other.status.success(), "{other:?}");
    assert_eq!(
        String::from_utf8_lossy(&other.stdout),
        "real curl: -fsS https://example.invalid/x\n"
    );
    let registry = run("https://index.crates.io/lj/os/ljos");
    assert_eq!(registry.status.code(), Some(6), "{registry:?}");
    assert!(registry.stdout.is_empty(), "{registry:?}");

    ljos_cli::install_executable(&stub, curl_stub(None)).unwrap();
    let missing = run("https://example.invalid/x");
    assert_eq!(missing.status.code(), Some(127), "{missing:?}");
}

fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
        let cand = dir.join(name);
        if cand.is_file() {
            return Some(cand);
        }
    }
    None
}

/// Ports already handed to a seat in this process.
/// A port stays in the set for the life of the process.
/// A seat's writer may still hold it, and the binary opens fewer than 20 seats.
static HANDED_OUT: Mutex<BTreeSet<u16>> = Mutex::new(BTreeSet::new());

/// Returns a loopback port this process has not already handed to a seat.
fn free_port() -> u16 {
    unique_port(&HANDED_OUT, loopback_port)
}

/// Binds loopback port 0 and returns the port the kernel picked.
fn loopback_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
}

/// Draws from `draw` and records the first port `handed` does not already hold.
/// A port is free only until the socket drops, so two seats could otherwise get one number.
fn unique_port(handed: &Mutex<BTreeSet<u16>>, mut draw: impl FnMut() -> u16) -> u16 {
    let mut handed = handed.lock().unwrap_or_else(|err| err.into_inner());
    for _ in 0..1000 {
        let port = draw();
        if handed.insert(port) {
            return port;
        }
    }
    panic!("no loopback port is left that no seat has taken");
}

/// Bytes a seat root may take. The deepest socket a seat opens sits about
/// 30 bytes below it, and `sun_path` holds 103 on macOS.
const ROOT_ROOM: usize = 70;

/// Where the seat root goes: a directory with no git checkout above it,
/// because the confused order runs from a directory that is not one, and
/// outside every temporary root, because ljos turns memory off for a home
/// that sits in one. The checkout's parent is the first choice. A checkout
/// under `/tmp` or `/var/tmp` has a parent in a temporary root, and then a
/// cache under `HOME` holds the seat.
fn seat_base() -> Result<PathBuf, String> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let beside = manifest
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .map(Path::to_path_buf);
    let cache =
        std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache/ljos-test-seats"));
    for candidate in [beside, cache].into_iter().flatten() {
        if usable_seat_base(&candidate) {
            return Ok(candidate);
        }
    }
    Err("no directory outside the temporary roots and outside a git checkout holds a first-run seat, so run the tests from a checkout outside /tmp or set HOME to a directory outside it.".to_string())
}

fn usable_seat_base(base: &Path) -> bool {
    if ljos_cli::bookkeep::path_is_temp(Some(base)) || base.as_os_str().len() > ROOT_ROOM {
        return false;
    }
    if std::fs::create_dir_all(base).is_err() {
        return false;
    }
    !base.ancestors().any(|dir| dir.join(".git").exists())
}

fn tools_ready() -> bool {
    if tools::halt(tools::Tool::Vissue) || tools::halt(tools::Tool::Packsetd) {
        return false;
    }
    if let Err(line) = seat_base() {
        if std::env::var(tools::REQUIRE_TOOLS).ok().as_deref() == Some("1") {
            panic!("{line}");
        }
        eprintln!("{line}");
        return false;
    }
    for name in ["claimdag", "deedar", "ljos-policyd", "packset"] {
        if which(name).is_none() {
            let line = format!("{name} is not on PATH, so run `source scripts/sibling-tools.sh`.");
            if std::env::var(tools::REQUIRE_TOOLS).ok().as_deref() == Some("1") {
                panic!("{line}");
            }
            eprintln!("{line}");
            return false;
        }
    }
    true
}

#[test]
fn a_seat_base_sits_outside_the_temporary_roots_and_any_checkout() {
    if let Ok(base) = seat_base() {
        assert!(
            !ljos_cli::bookkeep::path_is_temp(Some(&base)),
            "{} is in a temporary root",
            base.display()
        );
        assert!(
            !base.ancestors().any(|dir| dir.join(".git").exists()),
            "{} is inside a checkout",
            base.display()
        );
    }
    assert!(!usable_seat_base(&std::env::temp_dir()));
    assert!(!usable_seat_base(Path::new("/tmp/ljos-first-run-seats")));
    assert!(!usable_seat_base(Path::new("/var/tmp")));
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    if manifest.ancestors().any(|dir| dir.join(".git").exists()) {
        assert!(!usable_seat_base(manifest), "a checkout holds no seat");
    }
    let long = format!("/{}", "a".repeat(ROOT_ROOM));
    assert!(!usable_seat_base(Path::new(&long)));
}

/// Eight threads draw 250 ports each, and all 2000 ports are different.
#[test]
fn no_two_seats_are_handed_the_same_port() {
    let handed = Mutex::new(BTreeSet::new());
    let drawn = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                for _ in 0..250 {
                    let port = unique_port(&handed, loopback_port);
                    drawn
                        .lock()
                        .unwrap_or_else(|err| err.into_inner())
                        .push(port);
                }
            });
        }
    });
    let drawn = drawn.into_inner().unwrap_or_else(|err| err.into_inner());
    assert_eq!(
        drawn.iter().copied().collect::<BTreeSet<_>>().len(),
        2000,
        "two seats were handed one port"
    );
}

/// The port a seat gets is in the set every seat of the binary shares.
#[test]
fn a_seat_port_is_kept_in_the_shared_set() {
    let port = free_port();
    let handed = HANDED_OUT.lock().unwrap_or_else(|err| err.into_inner());
    assert!(handed.contains(&port), "{port} is not in the shared set");
}

/// A long run of repeats is drawn past, not handed out.
#[test]
fn a_repeated_port_is_drawn_again() {
    let handed: Mutex<BTreeSet<u16>> = Mutex::new(BTreeSet::from([40001]));
    let mut draws = 0;
    let port = unique_port(&handed, || {
        draws += 1;
        if draws <= 100 {
            40001
        } else {
            40003
        }
    });
    assert_eq!(port, 40003);
    assert_eq!(draws, 101);
    let handed = handed.into_inner().unwrap_or_else(|err| err.into_inner());
    assert_eq!(handed, BTreeSet::from([40001, 40003]));
}

/// A draw that only repeats fails, and the set it held stays for the next seat.
#[test]
fn a_draw_that_only_repeats_fails_and_keeps_the_set() {
    let handed: Mutex<BTreeSet<u16>> = Mutex::new(BTreeSet::from([40001]));
    let caught = std::panic::catch_unwind(|| unique_port(&handed, || 40001));
    assert!(caught.is_err(), "a repeated port was handed out");
    assert_eq!(unique_port(&handed, || 40005), 40005);
    let handed = handed.into_inner().unwrap_or_else(|err| err.into_inner());
    assert_eq!(handed, BTreeSet::from([40001, 40005]));
}

#[test]
fn the_remember_sample_uses_a_neutral_host() {
    let runners = [
        "cursor",
        "claude",
        "codex",
        "grok",
        "gemini",
        "opencode",
        "antigravity",
        "agy",
    ];
    for rel in [
        "../../docs/source/getting-started.rst",
        "../../docs/orgmode/getting-started.org",
    ] {
        let text = repo_file(rel);
        assert!(
            text.contains("this write uses ada"),
            "{rel} does not use the sample login"
        );
        for name in runners {
            assert!(
                !text.contains(&format!("unknown-{name}"))
                    && !text.contains(&format!("uses {name}")),
                "{rel} uses the runner name {name} as a seat"
            );
        }
    }
}

fn repo_file(rel: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|err| panic!("read {}: {err}", path.display()))
}

fn readme_steps() -> Vec<DocStep> {
    let text = repo_file("../../README.md");
    let Some((_, rest)) = text.split_once(README_START) else {
        panic!("README has no {README_START}");
    };
    let Some((block, _)) = rest.split_once(README_END) else {
        panic!("README has no {README_END}");
    };
    shell_commands(block)
        .into_iter()
        .map(|command| DocStep {
            place: "README.md (Tutorial)".to_string(),
            command,
            sample_ids: Vec::new(),
        })
        .collect()
}

fn getting_started_steps() -> Vec<DocStep> {
    let text = repo_file("../../docs/source/getting-started.rst");
    let lines: Vec<&str> = text.lines().collect();
    let mut steps = Vec::new();
    let mut section = "Getting started".to_string();
    let mut index = 0;
    while index < lines.len() {
        if index + 1 < lines.len()
            && is_underline(lines[index + 1])
            && !lines[index].trim().is_empty()
        {
            section = lines[index].trim().to_string();
            index += 2;
            continue;
        }
        if lines[index].trim() == ".. code:: console" {
            index += 1;
            let (block, next) = console_block(&lines, index);
            steps.extend(commands_in_block(&block, &section));
            index = next;
            continue;
        }
        index += 1;
    }
    steps
}

fn is_underline(line: &str) -> bool {
    let trim = line.trim();
    trim.len() >= 3
        && (trim.chars().all(|ch| ch == '=')
            || trim.chars().all(|ch| ch == '-')
            || trim.chars().all(|ch| ch == '~'))
}

fn console_block<'a>(lines: &'a [&str], start: usize) -> (Vec<&'a str>, usize) {
    let mut index = start;
    while index < lines.len() && lines[index].trim().is_empty() {
        index += 1;
    }
    if index >= lines.len() {
        return (Vec::new(), index);
    }
    let indent = lines[index]
        .chars()
        .take_while(|ch| ch.is_whitespace())
        .count();
    let mut block = Vec::new();
    while index < lines.len() {
        let line = lines[index];
        if line.trim().is_empty() {
            block.push(line);
            index += 1;
            continue;
        }
        let width = line.chars().take_while(|ch| ch.is_whitespace()).count();
        if width < indent {
            break;
        }
        block.push(line);
        index += 1;
    }
    (block, index)
}

fn commands_in_block(block: &[&str], section: &str) -> Vec<DocStep> {
    let mut steps = Vec::new();
    let mut command: Option<String> = None;
    let mut sample = String::new();
    let flush = |command: &mut Option<String>, sample: &mut String, steps: &mut Vec<DocStep>| {
        let Some(command) = command.take() else {
            return;
        };
        steps.push(DocStep {
            place: format!("docs/source/getting-started.rst ({section})"),
            command,
            sample_ids: sample_ids(sample),
        });
        sample.clear();
    };
    for line in block {
        let trim = line.trim();
        if let Some(cmd) = trim.strip_prefix("$ ") {
            flush(&mut command, &mut sample, &mut steps);
            command = Some(cmd.to_string());
        } else if command.is_some() {
            sample.push_str(trim);
            sample.push('\n');
        }
    }
    flush(&mut command, &mut sample, &mut steps);
    steps
}

fn shell_commands(block: &str) -> Vec<String> {
    let mut cmds = Vec::new();
    let mut fence = false;
    let mut shell = false;
    for line in block.lines() {
        let trim = line.trim();
        if trim.starts_with("```") {
            if fence {
                fence = false;
                shell = false;
            } else {
                fence = true;
                let lang = trim.trim_start_matches('`').trim();
                shell = lang.is_empty() || matches!(lang, "sh" | "bash" | "shell" | "console");
            }
            continue;
        }
        if fence && shell && !trim.is_empty() && !trim.starts_with('#') {
            cmds.push(trim.strip_prefix("$ ").unwrap_or(trim).to_string());
        }
    }
    cmds
}

fn sample_ids(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for token in tokens(text) {
        if is_ticket(&token) && !out.iter().any(|seen| seen == &token) {
            out.push(token);
        }
    }
    out
}

fn tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' {
            cur.push(ch);
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn is_ticket(token: &str) -> bool {
    let Some((project, suffix)) = token.split_once('-') else {
        return false;
    };
    !project.is_empty()
        && project
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_lowercase())
        && project
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit())
        && suffix.len() >= 4
        && suffix.chars().all(|ch| ch.is_ascii_alphanumeric())
        && project != "unknown"
}

fn ids_for_project(text: &str, project: &str) -> Vec<String> {
    let mut out = Vec::new();
    for token in tokens(text) {
        if is_ticket(&token)
            && token
                .split_once('-')
                .is_some_and(|(name, _)| name == project)
            && !out.iter().any(|seen| seen == &token)
        {
            out.push(token);
        }
    }
    out
}

fn learn_ids(sample: &[String], output: &str, map: &mut BTreeMap<String, String>) {
    let mut used = Vec::new();
    for sample_id in sample {
        let Some(project) = sample_id.split_once('-').map(|(name, _)| name) else {
            continue;
        };
        let Some(actual) = ids_for_project(output, project)
            .into_iter()
            .find(|id| !used.contains(id))
        else {
            continue;
        };
        used.push(actual.clone());
        map.insert(sample_id.clone(), actual);
    }
}

fn apply_ids(command: &str, map: &BTreeMap<String, String>) -> String {
    let mut keys: Vec<&String> = map.keys().collect();
    keys.sort_by_key(|key| std::cmp::Reverse(key.len()));
    let mut out = command.to_string();
    for key in keys {
        if let Some(value) = map.get(key) {
            out = out.replace(key, value);
        }
    }
    out
}

fn needs_network(command: &str) -> bool {
    command.contains("curl")
        || command.contains("https://")
        || command.contains("http://")
        || command.contains("cargo binstall")
        || command.contains("install.sh")
}

fn budget(command: &str) -> Duration {
    const SLOW: &[&str] = &[
        "onboard",
        "doctor",
        "sitting",
        "consensus",
        "uninstall",
        "offboard",
        "file",
        "claim",
        "vote",
        "finish",
        "ready",
    ];
    if SLOW.iter().any(|word| command.contains(word)) {
        Duration::from_secs(90)
    } else {
        Duration::from_secs(45)
    }
}

fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\r' {
            continue;
        }
        if ch == '\u{1b}' && chars.peek() == Some(&'[') {
            chars.next();
            for c in chars.by_ref() {
                if c.is_ascii_alphabetic() {
                    break;
                }
            }
            continue;
        }
        out.push(ch);
    }
    out
}

fn settled(term: &pty::Pty) -> String {
    term.finish_reading();
    term.shown()
}

fn logical_lines(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for line in text.lines() {
        let cont = line.starts_with(' ') || line.starts_with('\t');
        if cont && !cur.is_empty() {
            cur.push(' ');
            cur.push_str(line.trim());
        } else {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            cur = line.to_string();
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn backtick_commands(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(start) = rest.find('`') {
        rest = &rest[start + 1..];
        let Some(end) = rest.find('`') else {
            break;
        };
        let body = &rest[..end];
        if body.starts_with("ljos ")
            || body.starts_with("export ")
            || body.starts_with("packset ")
            || body.starts_with("git ")
            || body.starts_with("sh ")
            || body.starts_with("cargo ")
        {
            out.push(body.to_string());
        }
        rest = &rest[end + 1..];
    }
    out
}

fn is_error_line(line: &str) -> bool {
    let trim = line.trim();
    if trim.is_empty() {
        return false;
    }
    let lower = trim.to_ascii_lowercase();
    trim.starts_with("no\t")
        || trim.starts_with("warn\t")
        || lower.starts_with("error:")
        || lower.starts_with("error ")
        || trim.starts_with("ljos is not ready")
        || trim.starts_with("ljos:")
        || trim.starts_with("label ")
        || lower.starts_with("warning:")
        || lower.contains("panicked")
        || lower.contains("commit refused")
        || trim.contains("so run `")
}

fn names_next(line: &str) -> bool {
    let ticks = backtick_commands(line);
    if ticks.len() == 1 {
        return true;
    }
    if ticks.len() > 1 {
        return false;
    }
    let so_run = line.matches("so run ").count();
    if so_run == 1 {
        let rest = line.split("so run ").nth(1).unwrap_or("");
        return !rest.trim().is_empty();
    }
    so_run == 0 && line.contains("run the command again") && line.contains("user.name")
}

fn assert_plain(place: &str, command: &str, output: &str) {
    for noise in NOISE {
        assert!(
            !output.contains(noise),
            "{place}\n{command}\noutput contains {noise:?}:\n{output}"
        );
    }
    assert!(
        !debug_struct(output),
        "{place}\n{command}\noutput has a Debug struct:\n{output}"
    );
    for line in logical_lines(output) {
        if is_error_line(&line) {
            assert!(
                names_next(&line),
                "{place}\n{command}\nan error line does not name the one next command:\n{line}\n---\n{output}"
            );
        }
    }
}

fn debug_struct(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut index = 0;
    while index + 3 < bytes.len() {
        if bytes[index].is_ascii_alphabetic() {
            let start = index;
            while index < bytes.len()
                && (bytes[index].is_ascii_alphanumeric() || bytes[index] == b'_')
            {
                index += 1;
            }
            if index - start >= 2
                && bytes.get(index) == Some(&b' ')
                && bytes.get(index + 1) == Some(&b'{')
            {
                return true;
            }
        }
        index += 1;
    }
    false
}

fn assert_ok(
    place: &str,
    command: &str,
    code: i32,
    output: &str,
    elapsed: Duration,
    limit: Duration,
) {
    assert!(
        elapsed <= limit,
        "{place}\n{command}\ntook {}s, past {}s:\n{output}",
        elapsed.as_secs(),
        limit.as_secs()
    );
    assert_plain(place, command, output);
    assert_eq!(code, 0, "{place}\n{command}\n{output}");
}

fn assert_step(
    place: &str,
    command: &str,
    code: i32,
    output: &str,
    elapsed: Duration,
    limit: Duration,
) {
    if command.contains("LJOS_SEAT=bob ljos claim") {
        assert!(
            elapsed <= limit,
            "{place}\n{command}\ntook {}s, past {}s:\n{output}",
            elapsed.as_secs(),
            limit.as_secs()
        );
        assert_plain(place, command, output);
        assert_eq!(code, 1, "{place}\n{command}\n{output}");
        assert_eq!(output.lines().count(), 1, "{place}\n{command}\n{output}");
        expect_documented(command, output);
        return;
    }
    assert_ok(place, command, code, output, elapsed, limit);
    expect_documented(command, output);
}

fn expect_documented(command: &str, output: &str) {
    if command.contains("ljos doctor") && !command.contains("--all") && !command.contains("--fix") {
        // An info row, including an encoder that is not installed, is printed
        // and is not one of the warn or no rows the summary counts.
        let needs_action = output
            .lines()
            .any(|line| line.starts_with("warn\t") || line.starts_with("no\t"));
        if needs_action {
            assert!(output.contains("ljos needs action"), "{command}\n{output}");
            assert!(!output.contains("ljos is ready"), "{command}\n{output}");
        } else {
            assert!(output.contains("ljos is ready"), "{command}\n{output}");
        }
        let mut keys = vec!["seat source", "sitting gate", "not active here"];
        if !needs_action {
            keys.extend(["memory", "tracker", "command guard"]);
        }
        for key in keys {
            assert!(output.contains(key), "{command}\nmissing {key:?}\n{output}");
        }
        let seat = output.find("seat source").expect("seat source");
        let encoder = output
            .find("encoder")
            .unwrap_or_else(|| panic!("{command}\nno encoder row:\n{output}"));
        let gate = output.find("sitting gate").expect("sitting gate");
        assert!(
            seat < encoder && encoder < gate,
            "{command}\nencoder row is not between the seat and the gate:\n{output}"
        );
        assert!(
            output.contains(&format!(
                "not installed. Search matches words, so run `{}`.",
                ljos_cli::RELEASE_INSTALL_COMMAND
            )),
            "{command}\n{output}"
        );
        assert!(
            !output.contains("cargo binstall"),
            "{command}\ncargo-binstall is not on this PATH:\n{output}"
        );
    }
    if command.contains("ljos remember") && command.contains("lexical default") {
        assert!(
            output.contains(LESSON) || output.contains("already stored"),
            "{command}\n{output}"
        );
        assert!(
            output.contains("id ") || output.contains("already stored"),
            "{command}\n{output}"
        );
    }
    if command.contains("ljos search") && command.contains("lexical default") {
        assert!(output.contains(LESSON), "{command}\n{output}");
        assert!(
            output.contains("matched by words (encoder not installed)"),
            "{command}\n{output}"
        );
    }
    if command.contains("ljos search") && command.contains("which fusion") {
        assert!(output.contains(NO_HITS), "{command}\n{output}");
    }
    if command.contains("ljos file") && command.contains("Pick a codec") {
        for key in ["project:", "Pick a codec"] {
            assert!(output.contains(key), "{command}\nmissing {key}\n{output}");
        }
        assert!(
            !output.contains("tracker git: committed"),
            "{command}\na commit that landed was printed:\n{output}"
        );
    }
    if command.contains("sitting") && command.contains("--plan") {
        assert!(output.contains("next:"), "{command}\n{output}");
        assert_eq!(
            output.matches("next:").count(),
            1,
            "{command}\nprinted next more than once:\n{output}"
        );
        assert!(
            output.contains("matched by words (encoder not installed)"),
            "{command}\n{output}"
        );
    }
    if command.contains("ljos finish") {
        assert!(output.contains("ticked"), "{command}\n{output}");
        assert!(output.contains("next:"), "{command}\n{output}");
    }
    if command.contains("ljos ready") && command.contains("--mine") {
        assert!(output.contains("next:"), "{command}\n{output}");
    }
    if command.contains("--assignee bob") {
        assert!(output.contains("held by another"), "{command}\n{output}");
        assert!(
            !output.contains("label claim-conflict"),
            "{command}\n{output}"
        );
        assert!(output.contains("ljos send"), "{command}\n{output}");
    }
    if command.contains("ljos offboard") {
        assert!(output.contains("offboard"), "{command}\n{output}");
    }
    if command.contains("ljos consensus") {
        assert!(output.contains("verdict:"), "{command}\n{output}");
    }
}

fn documented_commands() -> Vec<DocStep> {
    let mut steps = readme_steps();
    steps.extend(getting_started_steps());
    for needle in [
        "install.sh",
        "ljos doctor",
        "ljos remember",
        "ljos search",
        "ljos file",
        "ljos onboard",
        "ljos prefer",
        "ljos sitting",
        "ljos finish",
        "ljos ready",
        "ljos claim",
        "ljos note",
        "ljos timeline",
        "ljos vote",
        "ljos consensus",
        "ljos offboard",
        "ljos uninstall",
        "git config --global user.name",
        "git config --global user.email",
    ] {
        assert!(
            steps.iter().any(|step| step.command.contains(needle)),
            "the README or the getting-started page dropped {needle}"
        );
    }
    steps
}

#[test]
fn the_getting_started_doctor_sample_names_the_missing_encoder() {
    for rel in [
        "../../docs/source/getting-started.rst",
        "../../docs/orgmode/getting-started.org",
        "../../docs/source/index.rst",
        "../../docs/orgmode/index.org",
    ] {
        let text = repo_file(rel);
        assert!(
            text.contains(
                "info\tencoder\tnot installed. Search matches words, so run `cargo install --locked packset-embed`."
            ),
            "{rel} dropped the encoder row a machine with cargo prints"
        );
    }
    let readme = repo_file("../../README.md");
    assert!(
        doc_text::has_sentence(
            &readme,
            "an `encoder` row follows and names the install command this machine can run"
        ),
        "README dropped the encoder row"
    );
}

fn sample_region(text: &str, key: &str) -> String {
    let begin = format!("ljos-sample tutorial-{key}");
    let start = text
        .find(&begin)
        .unwrap_or_else(|| panic!("{key} sample is missing"))
        + begin.len();
    let rest = &text[start..];
    let end_at = format!("END ljos-sample tutorial-{key}");
    let end = rest
        .find(&end_at)
        .unwrap_or_else(|| panic!("{key} sample has no end"));
    rest[..end].to_string()
}

#[test]
fn the_getting_started_search_sample_is_a_terminal() {
    for rel in [
        "../../docs/source/getting-started.rst",
        "../../docs/orgmode/getting-started.org",
        "../../docs/source/index.rst",
        "../../docs/orgmode/index.org",
    ] {
        let text = repo_file(rel);
        let search = if rel.contains("index") {
            sample_region(&text, "index")
        } else {
            sample_region(&text, "search")
        };
        assert!(
            search.contains("lesson, today"),
            "{rel} search sample is not the terminal row:\n{search}"
        );
        assert!(
            !search.contains("from an agent"),
            "{rel} search sample is a runner transcript:\n{search}"
        );
        assert!(
            search.contains("This seat's rows come first."),
            "{rel} search sample dropped the seat-first legend:\n{search}"
        );
        assert!(
            !search.contains("The first row is the closest match."),
            "{rel} search sample still says the first row is the closest match:\n{search}"
        );
    }
    for rel in [
        "../../docs/source/getting-started.rst",
        "../../docs/orgmode/getting-started.org",
    ] {
        let text = repo_file(rel);
        let prefer = sample_region(&text, "prefer");
        assert!(
            prefer.contains("preference, today"),
            "{rel} preference sample is not the terminal row:\n{prefer}"
        );
        assert!(
            !prefer.contains("from an agent"),
            "{rel} preference sample is a runner transcript:\n{prefer}"
        );
        assert!(
            prefer.contains("This seat's rows come first."),
            "{rel} preference sample dropped the seat-first legend:\n{prefer}"
        );
        assert!(
            !prefer.contains("The first row is the closest match."),
            "{rel} preference sample still says the first row is the closest match:\n{prefer}"
        );
        let script = sample_region(&text, "script");
        assert!(
            script.contains("lesson, from an agent"),
            "{rel} script sample is not the no-terminal row:\n{script}"
        );
        assert!(
            script.contains("This seat's rows come first."),
            "{rel} script sample dropped the seat-first legend:\n{script}"
        );
        assert!(
            !script.contains("The first row is the closest match."),
            "{rel} script sample still says the first row is the closest match:\n{script}"
        );
        assert!(
            text.contains("script or cron"),
            "{rel} does not name a script or cron"
        );
        let timeline = sample_region(&text, "timeline");
        assert!(
            timeline.contains("[end 0123456789abcdef]"),
            "{rel} timeline sample split the fence:\n{timeline}"
        );
        assert!(
            timeline.contains("the codec is one file"),
            "{rel} timeline sample has no note:\n{timeline}"
        );
    }
}

#[test]
fn the_getting_started_page_names_both_preference_rows() {
    for rel in [
        "../../docs/source/getting-started.rst",
        "../../docs/orgmode/getting-started.org",
    ] {
        let text = repo_file(rel);
        assert!(
            text.contains("preference, today"),
            "{rel} does not name the terminal preference row"
        );
        assert!(
            text.contains("preference, from an agent, not checked"),
            "{rel} does not name the runner preference row"
        );
    }
    for rel in [
        "../../docs/source/index.rst",
        "../../docs/orgmode/index.org",
    ] {
        let text = repo_file(rel);
        assert!(
            text.contains("lesson, today"),
            "{rel} does not name the terminal lesson row"
        );
        assert!(
            text.contains("script or cron") && text.contains("lesson, from an agent"),
            "{rel} does not name the no-terminal lesson row"
        );
    }
}

#[test]
fn the_getting_started_plan_sample_prints_next_once() {
    for rel in [
        "../../docs/source/getting-started.rst",
        "../../docs/orgmode/getting-started.org",
    ] {
        let text = repo_file(rel);
        let (_, after) = text
            .split_once("ljos sitting --plan")
            .unwrap_or_else(|| panic!("{rel} missing sitting --plan"));
        let (block, _) = after
            .split_once("ljos finish day-cd34")
            .unwrap_or_else(|| panic!("{rel} missing finish day-cd34"));
        assert_eq!(
            block.matches("next: day-cd34  measure the files").count(),
            1,
            "{rel} printed the plan's next line more than once:\n{block}"
        );
    }
}

#[test]
fn the_getting_started_page_names_both_empty_memory_outcomes() {
    for rel in [
        "../../docs/source/getting-started.rst",
        "../../docs/orgmode/getting-started.org",
    ] {
        let text = repo_file(rel);
        assert!(
            text.contains(ljos_cli::NO_MATCHING_MEMORIES_LINE.trim_end()),
            "{rel} does not name an answering search with no matches"
        );
        assert!(
            text.contains("matched by words (encoder not installed)"),
            "{rel} does not name the no-encoder path"
        );
    }
}

#[test]
fn a_new_seat_follows_the_readme_and_getting_started() {
    if !tools_ready() {
        return;
    }
    let mut seat = Seat::open();
    let mut ids = BTreeMap::new();
    let mut stood_in_for_install = false;
    let mut quoted_miss = false;
    for step in documented_commands() {
        if needs_network(&step.command) {
            eprintln!("skipped: {} ({})", step.command, step.place);
            if !stood_in_for_install && step.command.contains("install.sh") {
                stood_in_for_install = true;
                let place = "README.md (Tutorial) and docs/source/getting-started.rst (Install): install.sh sets up the tracker, the memory writer and the deed store";
                let limit = budget("ljos onboard");
                let cwd = seat.work.clone();
                let (code, output, elapsed) = seat.run("ljos onboard", &cwd, limit);
                assert_step(place, "ljos onboard", code, &output, elapsed, limit);
            }
            continue;
        }
        let command = apply_ids(&step.command, &ids);
        let cwd = seat.work.clone();
        let limit = budget(&command);
        let (code, output, elapsed) = seat.run(&command, &cwd, limit);
        learn_ids(&step.sample_ids, &output, &mut ids);
        assert_step(&step.place, &command, code, &output, elapsed, limit);
        if !quoted_miss && command.contains("ljos search") && command.contains("lexical default") {
            quoted_miss = true;
            let place =
                "README.md (Tutorial) and docs/source/getting-started.rst (A lesson and a search)";
            let extra = "ljos search \"which fusion\"";
            let limit = budget(extra);
            let (code, output, elapsed) = seat.run(extra, &cwd, limit);
            assert_step(place, extra, code, &output, elapsed, limit);
        }
    }
    assert!(
        stood_in_for_install,
        "the docs no longer tell a new seat to run install.sh"
    );
    registry::assert_no_network(&seat.bin(), "the README and getting started");
}

/// Two votes typed in one shell count as two names. The settle this prints
/// is the getting-started sample, and the advice names social power.
#[test]
fn one_shell_counts_two_votes_and_names_the_settle() {
    if !tools_ready() {
        return;
    }
    let mut seat = Seat::open();
    let cwd = seat.work.clone();
    let limit = budget("ljos onboard");
    let (code, output, elapsed) = seat.run("ljos onboard", &cwd, limit);
    assert_step(
        "one shell: onboard",
        "ljos onboard",
        code,
        &output,
        elapsed,
        limit,
    );
    for line in [
        "git config --global user.name \"Your Name\"",
        "git config --global user.email \"you@example.com\"",
    ] {
        let (code, output, _) = seat.run(line, &cwd, Duration::from_secs(20));
        assert_eq!(code, 0, "{line}\n{output}");
    }
    let script = r#"set -e
id=$(LJOS_SEAT=alice ljos file "Pick a codec" -p fold -t decision --options keep,drop)
LJOS_SEAT=alice ljos claim "$id" --assignee alice >/dev/null
LJOS_SEAT=alice ljos vote "$id" --for keep --used none
LJOS_SEAT=bob ljos vote "$id" --for keep --used none
LJOS_SEAT=alice ljos consensus "$id" --no-file
"#;
    let limit = Duration::from_secs(120);
    let (code, output, elapsed) = seat.run(script, &cwd, limit);
    assert!(
        elapsed <= limit,
        "one shell took {}s:\n{output}",
        elapsed.as_secs()
    );
    assert_eq!(code, 0, "{output}");
    assert_plain("one shell", script, &output);
    for key in [
        "claimed session bob, same shell as alice",
        "counted alice for keep, bob for keep",
        "has a settled consensus",
        "social power",
        "holds: keep",
        "trust default (equal weight)",
    ] {
        assert!(output.contains(key), "missing {key:?}\n{output}");
    }
    assert!(
        !output.contains("DeGroot") && !output.contains("influence:"),
        "the settle sample drifted back:\n{output}"
    );
}

/// The seat's `curl` cannot reach crates.io, so doctor prints the skipped
/// version check, and that warn row names the one next command.
#[test]
fn an_unreachable_crates_io_row_names_the_next_command() {
    if !tools_ready() {
        return;
    }
    let mut seat = Seat::open();
    // The open seat answers crates.io. This row is the lookup that does
    // not, so the failing curl replaces that stand-in.
    stub_unreachable_crates_io(&seat.bin());
    let cwd = seat.work.clone();
    let limit = budget("ljos onboard");
    let (code, output, elapsed) = seat.run("ljos onboard", &cwd, limit);
    assert_step(
        "crates.io unreachable: onboard",
        "ljos onboard",
        code,
        &output,
        elapsed,
        limit,
    );
    for line in [
        "git config --global user.name \"Your Name\"",
        "git config --global user.email \"you@example.com\"",
    ] {
        let (code, output, _) = seat.run(line, &cwd, Duration::from_secs(20));
        assert_eq!(code, 0, "{line}\n{output}");
    }
    let limit = budget("ljos doctor");
    let (_, output, elapsed) = seat.run(
        "LJOS_REGISTRY_CHECK=on ljos doctor --check-crates",
        &cwd,
        limit,
    );
    assert!(
        elapsed <= limit,
        "doctor took {}s:\n{output}",
        elapsed.as_secs()
    );
    let row = logical_lines(&output)
        .into_iter()
        .find(|line| line.trim().starts_with("warn\tcrates.io\t"))
        .unwrap_or_else(|| panic!("no crates.io row:\n{output}"));
    assert!(row.contains("version check was skipped"), "{row}");
    assert!(names_next(&row), "{row}");
    assert_plain(
        "crates.io unreachable: doctor --check-crates",
        "ljos doctor --check-crates",
        &output,
    );
}

#[test]
fn a_confused_order_stays_plain() {
    if !tools_ready() {
        return;
    }
    let mut seat = Seat::open();
    let elsewhere = seat.elsewhere.clone();
    // No writer yet. Search is the command a person tries before remember.
    let limit = budget("ljos search");
    let (code, output, elapsed) = seat.run("ljos search \"lexical default\"", &elsewhere, limit);
    assert!(
        elapsed <= limit,
        "search before a writer took {}s:\n{output}",
        elapsed.as_secs()
    );
    assert_plain(
        "confused: search before remember, no writer, not a git directory",
        "ljos search \"lexical default\"",
        &output,
    );
    assert!(
        matches!(code, 0 | 1 | 75),
        "search before a writer exited {code}:\n{output}"
    );
    if code != 0 {
        let lines: Vec<String> = logical_lines(&output)
            .into_iter()
            .filter(|line| !line.trim().is_empty())
            .collect();
        assert!(
            !lines.is_empty(),
            "a failed search printed nothing:\n{output}"
        );
        for line in &lines {
            assert!(
                names_next(line),
                "a failed search did not name the one next command:\n{line}\n---\n{output}"
            );
        }
    }

    let limit = budget("ljos onboard");
    let (code, output, elapsed) = seat.run("ljos onboard", &elsewhere, limit);
    assert_step(
        "confused: onboard from a directory that is not a git checkout",
        "ljos onboard",
        code,
        &output,
        elapsed,
        limit,
    );

    // The store is still empty. A shorter search is not the next step.
    let limit = budget("ljos search");
    let (code, output, elapsed) = seat.run("ljos search \"lexical default\"", &elsewhere, limit);
    assert_ok(
        "confused: search before any remember",
        "ljos search \"lexical default\"",
        code,
        &output,
        elapsed,
        limit,
    );
    assert!(
        output.contains("ljos remember"),
        "an empty search did not name remember:\n{output}"
    );

    let (code, output, elapsed) = seat.run("ljos search \"lexical default\"", &elsewhere, limit);
    assert_ok(
        "confused: the same search a second time",
        "ljos search \"lexical default\"",
        code,
        &output,
        elapsed,
        limit,
    );
    assert!(
        output.contains("ljos remember"),
        "a second empty search did not name remember:\n{output}"
    );

    let remember = format!("ljos remember \"{LESSON}\"");
    let limit = budget("ljos remember");
    let (code, output, elapsed) = seat.run(&remember, &elsewhere, limit);
    assert_step(
        "confused: remember from a directory that is not a git checkout",
        &remember,
        code,
        &output,
        elapsed,
        limit,
    );

    let (code, output, elapsed) = seat.run(&remember, &elsewhere, limit);
    assert_step(
        "confused: the same remember a second time",
        &remember,
        code,
        &output,
        elapsed,
        limit,
    );
    assert!(
        (output.contains("already stored") || output.contains("instead of adding a copy"))
            && output.contains("ljos search"),
        "a second remember was not a plain next step:\n{output}"
    );
    assert!(
        !output.contains("unreviewed"),
        "a second remember called the stored lesson unreviewed:\n{output}"
    );

    let limit = budget("ljos file");
    let (code, output, elapsed) = seat.run("ljos file \"Pick a codec\" -p demo", &elsewhere, limit);
    assert!(
        elapsed <= limit,
        "file took {}s:\n{output}",
        elapsed.as_secs()
    );
    assert_plain(
        "confused: file before git user.name, not a git directory",
        "ljos file \"Pick a codec\" -p demo",
        &output,
    );
    assert!(
        output.contains("user.name") && output.contains("run the command again"),
        "a file with no git name did not say what to set:\n{output}"
    );
    let _ = code;

    let (code, _, _) = seat.run(
        "git config --global user.name \"Your Name\"",
        &elsewhere,
        Duration::from_secs(20),
    );
    assert_eq!(code, 0, "git config user.name");
    let (code, _, _) = seat.run(
        "git config --global user.email \"you@example.com\"",
        &elsewhere,
        Duration::from_secs(20),
    );
    assert_eq!(code, 0, "git config user.email");

    let (code, output, elapsed) = seat.run("ljos file \"Pick a codec\" -p demo", &elsewhere, limit);
    assert_step(
        "confused: file again from a directory that is not a git checkout",
        "ljos file \"Pick a codec\" -p demo",
        code,
        &output,
        elapsed,
        limit,
    );

    let limit = budget("ljos doctor");
    for pass in ["first", "second"] {
        let (code, output, elapsed) = seat.run("ljos doctor", &elsewhere, limit);
        assert_step(
            &format!("confused: ljos doctor a {pass} time, not a git directory"),
            "ljos doctor",
            code,
            &output,
            elapsed,
            limit,
        );
    }
    registry::assert_no_network(&seat.bin(), "a confused order");
}
