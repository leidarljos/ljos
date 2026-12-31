//! The git `ljos prefer --user --sync` runs to share user rules, under a
//! caller's exported repository. Runs the built `ljos` binary with a
//! temporary home and global git config.
#![cfg(unix)]

ljos_test_boot::harness!();

#[path = "common/git.rs"]
mod isolated_git;

#[path = "common/tools.rs"]
mod tools;

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const HOST: &str = "probe-host";
const SUBJECT: &str = "chore(sync): probe-host user rules";

const RULE: &str = r#"{"rules":[{"id":"ur-probe","text":"probe rule","author":"rohit","reason":"probe","written_at":"2026-10-25T00:00:00Z","updated_at":"2026-10-25T00:00:00Z","basis":"person"}]}"#;

struct Scratch {
    dir: tempfile::TempDir,
    gitconfig: PathBuf,
}

impl Scratch {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let gitconfig = dir.path().join("gitconfig");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&gitconfig, "").unwrap();
        for sub in ["home", "run"] {
            std::fs::create_dir_all(dir.path().join(sub)).unwrap();
        }
        {
            ljos_cli::change_mode(dir.path().join("run"), 0o700).unwrap();
        }
        Self { dir, gitconfig }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.dir.path().join(rel)
    }

    /// git for the test's own setup and reads. No hook runs, whatever the
    /// global file names.
    fn git(&self, cwd: &Path, args: &[&str]) -> Output {
        isolated_git::command()
            .arg("-c")
            .arg("core.hooksPath=/dev/null")
            .arg("-C")
            .arg(cwd)
            .args(args)
            .env("PATH", path_var())
            .env("HOME", self.path("home"))
            .env("GIT_CONFIG_GLOBAL", &self.gitconfig)
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn must(&self, cwd: &Path, args: &[&str]) -> String {
        let out = self.git(cwd, args);
        assert!(
            out.status.success(),
            "git {args:?} in {}: {}",
            cwd.display(),
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn clone(&self, remote: &Path, rel: &str, name: &str) -> PathBuf {
        let dest = self.path(rel);
        self.must(
            self.dir.path(),
            &[
                "clone",
                "-q",
                remote.to_str().unwrap(),
                dest.to_str().unwrap(),
            ],
        );
        self.must(&dest, &["config", "user.name", name]);
        self.must(
            &dest,
            &["config", "user.email", &format!("{name}@example.invalid")],
        );
        self.must(&dest, &["config", "commit.gpgsign", "false"]);
        dest
    }

    fn commit_all(&self, cwd: &Path, message: &str) {
        self.must(cwd, &["add", "-A"]);
        self.must(cwd, &["commit", "-q", "-m", message]);
        self.must(cwd, &["push", "-q", "origin", "HEAD:main"]);
    }

    fn bare(&self, rel: &str) -> PathBuf {
        let dest = self.path(rel);
        self.must(
            self.dir.path(),
            &["init", "-q", "--bare", "-b", "main", dest.to_str().unwrap()],
        );
        // A push runs the remote's own hooks, which belong to the server
        // and not to the login whose global file this test writes.
        self.must(&dest, &["config", "core.hooksPath", "/dev/null"]);
        dest
    }

    /// A tracker clone whose remote is one commit ahead of it. The other
    /// machine's clone names a scope and holds that machine's rule.
    fn tracker(&self) -> (PathBuf, PathBuf) {
        let remote = self.bare("tracker.git");
        let other = self.clone(&remote, "other", "other");
        std::fs::create_dir_all(other.join(".ljos/user-rules")).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            other.join(".ljos/sync.toml"),
            format!(
                "name = \"probe\"\nrecipients = [\"{}\"]\n",
                age_recipient(self.dir.path())
            ),
        )
        .unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(other.join(".ljos/user-rules/other.json"), RULE).unwrap();
        self.commit_all(&other, "scope");
        let tracker = self.clone(&remote, "tracker", "seat");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(other.join("ahead"), "ahead\n").unwrap();
        self.commit_all(&other, "upstream ahead");
        (remote, tracker)
    }

    /// A repository of the caller's own, pushed to its own remote.
    fn caller(&self) -> (PathBuf, PathBuf) {
        let remote = self.bare("caller.git");
        let caller = self.clone(&remote, "caller", "caller");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(caller.join("README"), "caller\n").unwrap();
        self.must(&caller, &["add", "README"]);
        self.must(&caller, &["commit", "-q", "-m", "caller"]);
        self.must(&caller, &["push", "-q", "-u", "origin", "HEAD:main"]);
        (remote, caller)
    }

    /// `ljos prefer --user --sync` against `tracker`, pushing.
    fn exchange(&self, tracker: &Path, env: &[(&str, &Path)]) -> Output {
        let home = self.path("home");
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ljos"));
        cmd.args(["prefer", "--user", "--sync"])
            .current_dir(&home)
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("PATH", path_var())
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_DATA_HOME", home.join(".local/share"))
            .env("XDG_CACHE_HOME", home.join(".cache"))
            .env("XDG_STATE_HOME", home.join(".local/state"))
            .env("XDG_RUNTIME_DIR", self.path("run"))
            .env("GIT_CONFIG_GLOBAL", &self.gitconfig)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("PACKSET_URL", "off")
            .env("LJOS_HOOKD", "off")
            .env("LJOS_TEST_HOSTNAME", HOST)
            .env("LJOS_USER_RULES_TRACKER", tracker)
            .env("LJOS_USER_RULES_SYNC", "on")
            .env("LJOS_TRACKER_GIT", "push")
            .stdin(Stdio::null());
        for (key, value) in env {
            cmd.env(key, value);
        }
        cmd.output().unwrap()
    }
}

fn path_var() -> String {
    std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin".into())
}

fn said(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn age_recipient(dir: &Path) -> String {
    let key = dir.join("age.key");
    let _ = std::fs::remove_file(&key);
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let made = Command::new("age-keygen")
        .arg("-o")
        .arg(&key)
        .output()
        .expect("age-keygen is on PATH");
    assert!(made.status.success(), "age-keygen");
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let public = Command::new("age-keygen")
        .arg("-y")
        .arg(&key)
        .output()
        .expect("age-keygen -y");
    assert!(public.status.success(), "age-keygen -y");
    String::from_utf8_lossy(&public.stdout).trim().to_string()
}

/// What a write to the caller's repository would change: its HEAD, its
/// index, its work tree, its exclude file and its remote.
fn caller_state(s: &Scratch, caller: &Path, remote: &Path) -> Vec<String> {
    vec![
        s.must(caller, &["rev-parse", "HEAD"]),
        s.must(caller, &["ls-files", "--stage"]),
        s.must(caller, &["status", "--porcelain", "--ignored"]),
        std::fs::read_to_string(caller.join(".git/info/exclude")).unwrap_or_default(),
        s.must(remote, &["rev-parse", "main"]),
    ]
}

fn assert_tracker_shared(s: &Scratch, tracker: &Path, remote: &Path, text: &str) {
    let subjects = s.must(tracker, &["log", "--format=%s"]);
    assert_eq!(subjects.lines().next(), Some(SUBJECT), "{subjects}\n{text}");
    assert!(
        subjects.lines().any(|line| line == "upstream ahead"),
        "the tracker did not merge its upstream: {subjects}\n{text}"
    );
    assert_eq!(
        s.must(remote, &["rev-parse", "main"]),
        s.must(tracker, &["rev-parse", "HEAD"]),
        "the user rules were not pushed\n{text}"
    );
}

/// Hooks a fetch, a merge, a commit or a push would run.
const HOOKS: &[&str] = &[
    "pre-commit",
    "prepare-commit-msg",
    "commit-msg",
    "post-commit",
    "pre-merge-commit",
    "post-merge",
    "pre-push",
    "reference-transaction",
    "post-index-change",
];

/// Hooks in `dir` that append `who NAME` to `marks` and exit with `code`.
fn recording_hooks(dir: &Path, marks: &Path, who: &str, names: &[&str], code: i32) {
    std::fs::create_dir_all(dir).unwrap();
    for name in names {
        let hook = dir.join(name);
        ljos_cli::install_executable(
            &hook,
            format!(
                "#!/bin/sh\necho '{who} {name}' >> '{}'\nexit {code}\n",
                marks.display()
            ),
        )
        .unwrap();
    }
}

fn find_real_git() -> PathBuf {
    for dir in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()) {
        let candidate = dir.join("git");
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from("git")
}

/// Sharing user rules never passes `-c core.hooksPath=...` (which a git
/// shim refuses) and runs the login's configured global `core.hooksPath`.
#[test]
fn the_login_hooks_run_on_user_rules_git() {
    if tools::halt(tools::Tool::AgeKeygen) {
        return;
    }
    let s = Scratch::new();
    let (remote, tracker) = s.tracker();
    let marks = s.path("marks");
    let hooks = s.path("login-hooks");
    recording_hooks(&hooks, &marks, "login", HOOKS, 0);
    s.must(
        s.dir.path(),
        &[
            "config",
            "--global",
            "core.hooksPath",
            hooks.to_str().unwrap(),
        ],
    );
    let shim_dir = s.path("shim-bin");
    std::fs::create_dir_all(&shim_dir).unwrap();
    let real_git = find_real_git();
    ljos_cli::install_executable(
        &shim_dir.join("git"),
        format!(
            "#!/bin/sh\nfor arg in \"$@\"; do\n  case \"$arg\" in\n    *core.hooksPath*|*core.hookspath*)\n      echo 'git-shim: core.hooksPath must not be overridden' >&2\n      exit 1\n      ;;\n  esac\ndone\nexec '{}' \"$@\"\n",
            real_git.display()
        ),
    )
    .unwrap();
    let shim_path = PathBuf::from(format!("{}:{}", shim_dir.display(), path_var()));
    let out = s.exchange(&tracker, &[("PATH", shim_path.as_path())]);
    let text = said(&out);
    assert!(out.status.success(), "{text}");
    assert_tracker_shared(&s, &tracker, &remote, &text);
    let ran = std::fs::read_to_string(&marks).unwrap_or_default();
    assert!(
        ran.lines().any(|line| line == "login pre-commit"),
        "expected login pre-commit hook to run:\n{ran}{text}"
    );
    assert!(
        ran.lines().any(|line| line == "login pre-push"),
        "expected login pre-push hook to run:\n{ran}{text}"
    );
}

/// A refusing hook in the login's global `core.hooksPath` is honored and
/// stops the user-rules exchange rather than being bypassed.
#[test]
fn a_refusing_login_hook_stops_user_rules_git() {
    if tools::halt(tools::Tool::AgeKeygen) {
        return;
    }
    let s = Scratch::new();
    let (_remote, tracker) = s.tracker();
    let marks = s.path("marks");
    let hooks = s.path("login-hooks");
    recording_hooks(&hooks, &marks, "login", HOOKS, 1);
    s.must(
        s.dir.path(),
        &[
            "config",
            "--global",
            "core.hooksPath",
            hooks.to_str().unwrap(),
        ],
    );
    let out = s.exchange(&tracker, &[]);
    let text = said(&out);
    let ran = std::fs::read_to_string(&marks).unwrap_or_default();
    assert!(
        !out.status.success(),
        "expected refusing login hook to stop exchange:\n{ran}{text}"
    );
    assert!(!ran.is_empty(), "expected a login hook to run:\n{text}");
}

/// A caller that exports an author, a committer or `EMAIL` does not sign
/// the user-rules commit. It names the tracker checkout's `user.name` and
/// `user.email`.
#[test]
fn the_user_rules_commit_takes_no_identity_from_the_environment() {
    if tools::halt(tools::Tool::AgeKeygen) {
        return;
    }
    let s = Scratch::new();
    let (remote, tracker) = s.tracker();
    let name = Path::new("caller");
    let email = Path::new("caller@example.invalid");
    let out = s.exchange(
        &tracker,
        &[
            ("GIT_AUTHOR_NAME", name),
            ("GIT_AUTHOR_EMAIL", email),
            ("GIT_COMMITTER_NAME", name),
            ("GIT_COMMITTER_EMAIL", email),
            ("EMAIL", email),
        ],
    );
    let text = said(&out);
    assert!(out.status.success(), "{text}");
    assert_tracker_shared(&s, &tracker, &remote, &text);
    assert_eq!(
        s.must(&tracker, &["log", "-1", "--format=%an <%ae> | %cn <%ce>"]),
        "seat <seat@example.invalid> | seat <seat@example.invalid>",
        "{text}"
    );
}

/// A hook exports `GIT_DIR`, and a worktree script may also export
/// `GIT_WORK_TREE`. Either way the caller's repository gains no commit,
/// no staged file, no lock line and no push, and the tracker gets the
/// user-rules commit.
#[test]
fn an_exported_git_dir_does_not_take_the_user_rules_commit() {
    if tools::halt(tools::Tool::AgeKeygen) {
        return;
    }
    let s = Scratch::new();
    let (caller_remote, caller) = s.caller();
    let git_dir = caller.join(".git");
    let exports: [&[(&str, &Path)]; 2] = [
        &[("GIT_DIR", &git_dir)],
        &[("GIT_DIR", &git_dir), ("GIT_WORK_TREE", &caller)],
    ];
    for (round, export) in exports.into_iter().enumerate() {
        let (remote, tracker) = s.tracker();
        let before = caller_state(&s, &caller, &caller_remote);
        let out = s.exchange(&tracker, export);
        let text = said(&out);
        assert!(out.status.success(), "round {round}: {text}");
        assert_eq!(
            caller_state(&s, &caller, &caller_remote),
            before,
            "round {round}: the caller's repository changed\n{text}"
        );
        assert!(!caller.join(".ljos-commit.lock").exists(), "{text}");
        assert!(!caller.join(".ljos").exists(), "{text}");
        assert_tracker_shared(&s, &tracker, &remote, &text);
        for dir in ["tracker", "tracker.git", "other"] {
            std::fs::remove_dir_all(s.path(dir)).unwrap();
        }
    }
}
