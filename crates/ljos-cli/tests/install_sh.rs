//! `scripts/install.sh` on a fresh home, from a directory of programs.

#![allow(
    clippy::disallowed_macros,
    reason = "a test writes its notes to the test harness, not to a person"
)]

ljos_test_boot::harness!();
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const PROGRAMS: [&str; 11] = [
    "ljos",
    "ljos-mcp",
    "packset",
    "packsetd",
    "packset-mcp",
    "vissue",
    "vissue-mcp",
    "deedar",
    "claimdag",
    "ljos-policyd",
    "ljos-consensus",
];

const MARK: &str = "# Added by the ljos installer: its programs on PATH.";
const SOURCE_CMD: &str = "cargo install --locked ljos packset vissue-cli vissue-mcp deedar-cli claimdag-cli ljos-policyd ljos-consensus";

fn script(dir: &Path, name: &str, body: &str) {
    let path = dir.join(name);
    ljos_cli::install_executable(&path, body).unwrap();
}

fn install_sh() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../scripts/install.sh")
}

fn checkout_version() -> String {
    let toml =
        std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml"))
            .unwrap();
    toml.lines()
        .find_map(|line| {
            let rest = line.trim().strip_prefix("version = \"")?;
            rest.strip_suffix('"').map(str::to_string)
        })
        .expect("workspace version")
}

fn said(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn posix_word(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', "'\\''"))
}

fn path_line(home: &Path) -> String {
    format!("export PATH={}:$PATH", posix_word(&home.join(".local/bin")))
}

/// Install the stand-ins in `progs` into `home`'s `~/.local/bin`, with
/// `path` as the caller's PATH.
fn install(home: &Path, progs: &Path, path: &str, extra: &[&str]) -> String {
    std::fs::create_dir_all(home).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("sh")
        .arg(install_sh())
        .arg("--from-dir")
        .arg(progs)
        .arg("--bin-dir")
        .arg(home.join(".local/bin"))
        .args(["--no-onboard", "--no-embed"])
        .args(extra)
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", home)
        .env("PATH", path)
        .output()
        .unwrap();
    let text = said(&out);
    assert!(out.status.success(), "{text}");
    text
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// The rows of the release pin, as `(name, version)`.
fn release_pins() -> impl Iterator<Item = (&'static str, &'static str)> {
    include_str!("../../../.github/release-pin")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once(' '))
}

/// The version the release pin names for `tool`.
fn pinned(tool: &str) -> &'static str {
    release_pins()
        .find_map(|(name, version)| (name == tool).then_some(version))
        .unwrap_or_else(|| panic!("the release pin has no row for {tool}"))
}

/// The archive stem of `tool` at its pinned version, as in `deedar-v0.9.0`.
fn pinned_stem(tool: &str) -> String {
    format!("{tool}-v{}", pinned(tool))
}

/// vissue, claimdag and deedar come from `.github/release-pin` unless
/// `--latest` or `--pin` names them.
#[test]
fn print_assets_uses_the_release_pin_unless_latest() {
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("sh")
        .arg(install_sh())
        .args([
            "--print-assets",
            "--target",
            "x86_64-unknown-linux-gnu",
            "--pin",
            "ljos=0.41.11",
            "--pin",
            "packset=0.17.3",
            "--pin",
            "ljos-policyd=0.7.0",
            "--pin",
            "consensus=0.10.1",
        ])
        .output()
        .unwrap();
    let text = said(&out);
    assert!(out.status.success(), "{text}");
    assert!(release_pins().next().is_some());
    for (tool, version) in release_pins() {
        let asset = format!("{tool}-v{version}-x86_64-unknown-linux-gnu.tar.gz");
        assert!(
            text.lines().any(|line| line == asset),
            "{text}\nmissing {asset}"
        );
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let latest = Command::new("sh")
        .arg(install_sh())
        .args([
            "--print-assets",
            "--latest",
            "--target",
            "x86_64-unknown-linux-gnu",
            "--pin",
            "ljos=0.41.11",
            "--pin",
            "packset=0.17.3",
            "--pin",
            "ljos-policyd=0.7.0",
            "--pin",
            "consensus=0.10.1",
            "--pin",
            "vissue=9.9.9",
            "--pin",
            "claimdag=9.9.9",
            "--pin",
            "deedar=9.9.9",
        ])
        .output()
        .unwrap();
    let text = said(&latest);
    assert!(latest.status.success(), "{text}");
    assert!(
        text.lines()
            .any(|line| line == "vissue-v9.9.9-x86_64-unknown-linux-gnu.tar.gz"),
        "{text}"
    );
    let default = format!("{}-", pinned_stem("vissue"));
    assert!(
        text.lines().all(|line| !line.starts_with(&default)),
        "{text}"
    );
}

#[test]
fn install_puts_the_bin_dir_on_path_in_each_profile_once() {
    let dir = tempfile::tempdir().unwrap();
    let progs = dir.path().join("progs");
    std::fs::create_dir_all(&progs).unwrap();
    for name in PROGRAMS {
        script(&progs, name, "#!/bin/sh\nexit 0\n");
    }

    let home = dir.path().join("zsh-user");
    std::fs::create_dir_all(&home).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(home.join(".zshrc"), "# mine\n").unwrap();
    let first = install(&home, &progs, "/usr/bin:/bin", &["--modify-path"]);
    let expected_path = path_line(&home);
    assert!(
        first.contains("to PATH in ~/.profile ~/.bashrc ~/.zshrc"),
        "{first}"
    );
    assert!(first.contains(&expected_path), "{first}");
    let again = install(&home, &progs, "/usr/bin:/bin", &["--modify-path"]);
    assert!(again.contains("already add"), "{again}");
    for rc in [".profile", ".bashrc", ".zshrc"] {
        let text = read(&home.join(rc));
        assert_eq!(text.matches(MARK).count(), 1, "{rc}:\n{text}");
        assert_eq!(text.matches(&expected_path).count(), 1, "{rc}:\n{text}");
    }
    assert!(read(&home.join(".zshrc")).starts_with("# mine\n\n"));
    let bin = home.join(".local/bin");
    assert!(
        first.contains(&format!(
            "Shell completion:\n  bash, zsh, dash: {} completions --help",
            posix_word(&bin.join("ljos"))
        )),
        "{first}"
    );
    assert!(
        !first.contains("source <(ljos completions bash)"),
        "{first}"
    );
    assert!(!first.contains("completions powershell"), "{first}");
    assert!(
        !read(&home.join(".bashrc")).contains("ljos completions"),
        "install wrote a completion line into ~/.bashrc:\n{}",
        read(&home.join(".bashrc"))
    );
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let found = Command::new("sh")
        .args(["-c", ". \"$HOME/.profile\"; command -v ljos"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", &home)
        .env("PATH", "/usr/bin:/bin")
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&found.stdout).trim(),
        home.join(".local/bin/ljos").display().to_string(),
        "{}",
        said(&found)
    );

    let bash_only = dir.path().join("bash-user");
    install(&bash_only, &progs, "/usr/bin:/bin", &["--modify-path"]);
    assert!(read(&bash_only.join(".bashrc")).contains(&path_line(&bash_only)));
    assert!(
        !bash_only.join(".zshrc").exists(),
        "a home without ~/.zshrc got one"
    );

    let opted_out = dir.path().join("opted-out");
    let note = install(&opted_out, &progs, "/usr/bin:/bin", &["--no-modify-path"]);
    assert!(note.contains("not on PATH"), "{note}");
    let opted_out_path = path_line(&opted_out);
    assert!(note.contains(&opted_out_path), "{note}");
    assert!(
        note.contains(&format!(
            "Next:\n  bash, zsh, dash: {opted_out_path} && ljos onboard"
        )),
        "{note}"
    );
    assert!(!note.contains("&& ljos doctor"), "{note}");
    for rc in [".profile", ".bashrc"] {
        assert!(!opted_out.join(rc).exists(), "--no-modify-path wrote {rc}");
    }

    let on_path = dir.path().join("on-path");
    let path = format!("{}:/usr/bin:/bin", on_path.join(".local/bin").display());
    let quiet = install(&on_path, &progs, &path, &[]);
    assert!(!quiet.contains(&path_line(&on_path)), "{quiet}");
    for rc in [".profile", ".bashrc"] {
        assert!(!on_path.join(rc).exists(), "a bin dir on PATH wrote {rc}");
    }
}

/// `vissue ARGS` over vissue-core, for the stand-in below. Not a test: it
/// returns at once unless the stand-in ran it.
#[test]
#[ignore = "run by the vissue stand-in"]
fn vissue_shim() {
    let (Ok(out), Ok(args)) = (
        std::env::var("LJOS_SHIM_OUT"),
        std::env::var("LJOS_SHIM_ARGS"),
    ) else {
        return;
    };
    let args: Vec<&str> = args
        .strip_suffix('\x1f')
        .unwrap_or(&args)
        .split('\x1f')
        .collect();
    let layout = || vissue_core::Layout::resolve(None, None).unwrap();
    let said = match args.as_slice() {
        ["--version"] => "vissue 0.20.0\n".to_string(),
        ["vote", "--help"] => {
            "Usage: vissue vote [OPTIONS] <ID>\n  --used <IDS>\n  --confidence <P>\n".to_string()
        }
        ["identity"] => {
            let layout = layout();
            format!(
                "vissue 0.20.0\nroot={}\nprefix={}\n",
                layout.root().display(),
                layout.prefix()
            )
        }
        ["show", id, "--json"] => vissue_core::agent::show_json(&layout(), id)
            .unwrap()
            .to_string(),
        ["note", id, text @ ..] => vissue_core::ops::note(&layout(), id, &text.join(" ")).unwrap(),
        ["recall", id] => vissue_core::report::recall(&layout(), id, 1, false).unwrap(),
        ["claim", id] => vissue_core::ops::claim(&layout(), id, false).unwrap(),
        _ => panic!("the stand-in does not run vissue {args:?}"),
    };
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(out, said).unwrap();
}

/// The system programs the installer and a sitting run. Nothing else from
/// `/usr/bin` is on PATH, so a coding tool installed on this machine is not
/// found and the install takes the branch a machine with none takes. curl
/// and wget stay out too: nothing is downloaded, and the doctor does not
/// ask crates.io.
const SYSTEM: &[&str] = &[
    "sh", "env", "mktemp", "date", "cp", "chmod", "mkdir", "rm", "mv", "cat", "grep", "sed", "awk",
    "find", "uname", "wc", "tr", "head", "tail", "cut", "sort", "dirname", "basename", "sleep",
    "timeout", "git", "ps", "id", "touch",
];

fn on_path(name: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|path| {
        std::env::split_paths(&path)
            .map(|dir| dir.join(name))
            .find(|p| p.is_file())
    })
}

fn installer_shell(name: &str) -> Option<PathBuf> {
    let found = on_path(name);
    if found.is_none() && std::env::var("LJOS_TEST_REQUIRE_TOOLS").as_deref() == Ok("1") {
        panic!("{name} is required for installer shell tests");
    }
    if found.is_none() {
        eprintln!("skipped installer shell test: {name} is absent");
    }
    found
}

/// A fresh machine: a home with no coding tool in it, a PATH of system
/// programs, and a free port for the writer the install starts. It lives
/// under the build directory, because ljos treats a HOME under `/tmp` as a
/// test sandbox and keeps the guard and the memory writer off there.
struct Machine {
    root: PathBuf,
    port: u16,
}

impl Machine {
    fn new() -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../target")
            .join(format!("ljos-install-{}-{nanos}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for dir in ["home", "sys", "run"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        // git does not stop at a ceiling spelled with `..`, and above this
        // one is the ljos checkout.
        let root = std::fs::canonicalize(&root).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            root.join("home/.gitconfig"),
            "[user]\n\tname = demo\n\temail = demo@example.invalid\n[commit]\n\tgpgsign = false\n",
        )
        .unwrap();
        for name in SYSTEM {
            let found = ["/usr/bin", "/bin"]
                .iter()
                .map(|dir| Path::new(dir).join(name))
                .find(|p| p.is_file());
            if let Some(found) = found {
                #[expect(
                    clippy::disallowed_methods,
                    reason = "links a path that is not a git hook"
                )]
                std::os::unix::fs::symlink(found, root.join("sys").join(name)).unwrap();
            }
        }
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .unwrap()
            .port();
        Self { root, port }
    }

    fn home(&self) -> PathBuf {
        self.root.join("home")
    }

    fn bin(&self) -> PathBuf {
        self.home().join(".local/bin")
    }

    /// `program` run as the person at a terminal in their home, with
    /// `bin` ahead of the system programs when it is given.
    fn run(&self, program: &Path, bin: Option<&Path>) -> Command {
        let sys = self.root.join("sys");
        let path = match bin {
            Some(bin) => format!("{}:{}", bin.display(), sys.display()),
            None => sys.display().to_string(),
        };
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut cmd = Command::new(program);
        cmd.current_dir(self.home())
            .env_clear()
            .env("HOME", self.home())
            .env("PATH", path)
            .env("PACKSET_PORT", self.port.to_string())
            .env("XDG_RUNTIME_DIR", self.root.join("run"))
            .env("GIT_CEILING_DIRECTORIES", &self.root);
        cmd
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        ljos_test_boot::reap_listener(self.port);
        let packset = self.bin().join("packset");
        if packset.is_file() {
            let _ = self.run(&packset, Some(&self.bin())).arg("stop").output();
        }
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// `--no-embed` is the one-command install: the seat programs are copied,
/// the encoder is not, and the script says search matches words.
/// A flagless run still copies the encoder.
#[test]
fn no_embed_leaves_the_encoder_out_and_the_default_still_installs_it() {
    let dir = tempfile::tempdir().unwrap();
    let progs = dir.path().join("progs");
    std::fs::create_dir_all(&progs).unwrap();
    for name in PROGRAMS {
        script(&progs, name, "#!/bin/sh\nexit 0\n");
    }
    script(&progs, "packset-embed", "#!/bin/sh\nexit 0\n");

    let lexical = dir.path().join("lexical");
    let text = install(&lexical, &progs, "/usr/bin:/bin", &[]);
    assert!(
        text.contains("Search matches words. The encoder is not installed."),
        "{text}"
    );
    assert!(lexical.join(".local/bin/ljos").is_file(), "{text}");
    assert!(
        !lexical.join(".local/bin/packset-embed").exists(),
        "the one-command install copied the encoder:\n{text}"
    );

    let full = dir.path().join("full");
    std::fs::create_dir_all(&full).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("sh")
        .arg(install_sh())
        .arg("--from-dir")
        .arg(&progs)
        .arg("--bin-dir")
        .arg(full.join(".local/bin"))
        .args(["--no-onboard", "--no-modify-path"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", &full)
        .env("PATH", "/usr/bin:/bin")
        .output()
        .unwrap();
    let said = said(&out);
    assert!(out.status.success(), "{said}");
    assert!(
        full.join(".local/bin/packset-embed").is_file(),
        "a flagless install left the encoder out:\n{said}"
    );
    assert!(!said.contains("The encoder is not installed."), "{said}");
    assert!(said.contains("Encoder model ready."), "{said}");
}

#[test]
fn command_paths_with_spaces_are_shell_quoted() {
    let dir = tempfile::tempdir().unwrap();
    let progs = dir.path().join("progs");
    let home = dir.path().join("home with a space");
    std::fs::create_dir_all(&progs).unwrap();
    for name in PROGRAMS {
        script(&progs, name, "#!/bin/sh\nexit 0\n");
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("sh")
        .arg(install_sh())
        .arg("--from-dir")
        .arg(&progs)
        .args(["--no-embed", "--no-modify-path"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", &home)
        .env("TMPDIR", dir.path())
        .env("PATH", "/usr/bin:/bin")
        .output()
        .unwrap();
    let text = said(&out);
    assert!(out.status.success(), "{text}");
    assert!(
        text.contains(
            "Setting up the ticket tracker and deed store; memory is off in this temporary home."
        ),
        "{text}"
    );
    assert!(
        !text.contains("Setting up the ticket tracker, memory writer, and deed store."),
        "{text}"
    );
    let binary = home.join(".local/bin/ljos");
    assert!(
        text.contains(&format!(
            "Command guard:\n  bash, zsh, dash: '{}' policy --help",
            binary.display()
        )),
        "{text}"
    );
    assert!(
        text.contains(&format!(
            "Shell completion:\n  bash, zsh, dash: '{}' completions --help",
            binary.display()
        )),
        "{text}"
    );
    for (shell, args, prefix) in [
        (
            "bash",
            &["--noprofile", "--norc", "-c"][..],
            "  bash (~/.bashrc): ",
        ),
        ("zsh", &["-f", "-c"][..], "  zsh (~/.zshrc): "),
        (
            "fish",
            &["--no-config", "-c"][..],
            "  fish (~/.config/fish/config.fish): ",
        ),
    ] {
        let Some(shell_path) = installer_shell(shell) else {
            continue;
        };
        let line = text
            .lines()
            .find_map(|line| line.strip_prefix(prefix))
            .unwrap_or_else(|| panic!("{prefix} missing:\n{text}"));
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let ran = Command::new(&shell_path)
            .args(args)
            .arg(format!("{line}\nljos --version"))
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("HOME", &home)
            .env("PATH", "/usr/bin:/bin")
            .output()
            .unwrap();
        assert!(
            ran.status.success(),
            "{} refused {line:?}\nstdout:\n{}\nstderr:\n{}",
            shell_path.display(),
            String::from_utf8_lossy(&ran.stdout),
            String::from_utf8_lossy(&ran.stderr)
        );
    }

    let absolute = dir.path().join("absolute bin");
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("sh")
        .arg(install_sh())
        .arg("--from-dir")
        .arg(&progs)
        .arg("--bin-dir")
        .arg(&absolute)
        .args(["--no-embed", "--no-modify-path"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", &home)
        .env("PATH", "/usr/bin:/bin")
        .output()
        .unwrap();
    let text = said(&out);
    assert!(out.status.success(), "{text}");
    assert!(
        text.contains(&format!("fish_add_path --path '{}'", absolute.display())),
        "{text}"
    );
}

#[test]
fn printed_path_lines_preserve_shell_metacharacters() {
    let dir = tempfile::tempdir().unwrap();
    let progs = dir.path().join("progs");
    std::fs::create_dir_all(&progs).unwrap();
    for name in PROGRAMS {
        script(&progs, name, "#!/bin/sh\nexit 0\n");
    }

    let plain_home = dir.path().join("home");
    let cases = [
        (
            "space",
            plain_home.clone(),
            Some(dir.path().join("bin dir")),
            true,
        ),
        (
            "double quote",
            plain_home.clone(),
            Some(dir.path().join("bin\"quote")),
            true,
        ),
        (
            "command substitution",
            plain_home.clone(),
            Some(dir.path().join("bin$(printf bad)")),
            true,
        ),
        (
            "backticks",
            plain_home.clone(),
            Some(dir.path().join("bin`printf bad`")),
            true,
        ),
        (
            "unicode",
            plain_home.clone(),
            Some(dir.path().join("bin-λ")),
            true,
        ),
        (
            "leading dash",
            plain_home.clone(),
            Some(dir.path().join("-bin")),
            true,
        ),
        (
            "glob characters",
            plain_home.clone(),
            Some(dir.path().join("bin[*?]")),
            true,
        ),
        (
            "backslash",
            plain_home.clone(),
            Some(dir.path().join("bin\\back\\")),
            true,
        ),
        (
            "apostrophe",
            plain_home.clone(),
            Some(dir.path().join("bin'quote")),
            true,
        ),
        (
            "default dir",
            dir.path().join("home with a ' quote"),
            None,
            true,
        ),
        (
            "colon",
            plain_home.clone(),
            Some(dir.path().join("bin:split")),
            false,
        ),
    ];

    for (case, home, named_bin, allowed) in cases {
        let bin = named_bin.clone().unwrap_or_else(|| home.join(".local/bin"));
        std::fs::create_dir_all(&home).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut install = Command::new("sh");
        install
            .arg(install_sh())
            .arg("--from-dir")
            .arg(&progs)
            .args(["--no-embed", "--no-modify-path"]);
        if let Some(path) = &named_bin {
            install.arg("--bin-dir").arg(path);
        }
        let out = install
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("HOME", &home)
            .env("PATH", "/usr/bin:/bin")
            .output()
            .unwrap();
        let text = said(&out);
        if !allowed {
            assert!(!out.status.success(), "{case}:\n{text}");
            assert_eq!(
                text, "install.sh: bin directory contains ':'\n",
                "{case}:\n{text}"
            );
            continue;
        }
        assert!(out.status.success(), "{case}:\n{text}");

        for (shell, args, profile_prefix, family_prefix) in [
            (
                "bash",
                &["--noprofile", "--norc", "-c"][..],
                "  bash (~/.bashrc): ",
                "  bash, zsh, dash: ",
            ),
            (
                "zsh",
                &["-f", "-c"][..],
                "  zsh (~/.zshrc): ",
                "  bash, zsh, dash: ",
            ),
            (
                "fish",
                &["--no-config", "-c"][..],
                "  fish (~/.config/fish/config.fish): ",
                "  fish: ",
            ),
            (
                "dash",
                &["-c"][..],
                "  dash (~/.profile): ",
                "  bash, zsh, dash: ",
            ),
        ] {
            let Some(shell_path) = installer_shell(shell) else {
                continue;
            };
            let profile = text
                .lines()
                .find_map(|line| line.strip_prefix(profile_prefix))
                .unwrap_or_else(|| panic!("{case}: {profile_prefix} missing:\n{text}"));
            let commands = std::iter::once(profile)
                .chain(
                    text.lines()
                        .filter_map(|line| line.strip_prefix(family_prefix)),
                )
                .collect::<Vec<_>>();
            for line in commands {
                let sets_path = line.contains("export PATH=") || line.contains("fish_add_path");
                let command = if sets_path {
                    format!("{line}\ncommand -v ljos")
                } else {
                    line.to_string()
                };
                #[expect(
                    clippy::disallowed_methods,
                    reason = "starts a program outside git hook code"
                )]
                let ran = Command::new(&shell_path)
                    .args(args)
                    .arg(command)
                    .env_clear()
                    .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
                    .env("HOME", &home)
                    .env("PATH", "/usr/bin:/bin")
                    .output()
                    .unwrap();
                assert!(
                    ran.status.success(),
                    "{case}: {shell} refused {line:?}\n{}",
                    said(&ran)
                );
                if sets_path {
                    assert_eq!(
                        String::from_utf8_lossy(&ran.stdout).trim(),
                        bin.join("ljos").display().to_string(),
                        "{case}: {shell} ran {line:?}\n{}",
                        said(&ran)
                    );
                }
            }
        }
    }
}

#[test]
fn fish_command_hints_preserve_quotes_and_backslashes() {
    let Some(fish) = installer_shell("fish") else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let progs = dir.path().join("progs");
    let home = dir.path().join("home");
    std::fs::create_dir_all(&progs).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    for name in PROGRAMS {
        script(&progs, name, "#!/bin/sh\nexit 0\n");
    }

    for (case, bin) in [
        ("apostrophe", dir.path().join("bin'quote")),
        ("backslash", dir.path().join("bin\\back\\")),
    ] {
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let out = Command::new("sh")
            .arg(install_sh())
            .arg("--from-dir")
            .arg(&progs)
            .arg("--bin-dir")
            .arg(&bin)
            .args(["--no-embed", "--no-modify-path"])
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("HOME", &home)
            .env("PATH", "/usr/bin:/bin")
            .output()
            .unwrap();
        let text = said(&out);
        assert!(out.status.success(), "{case}:\n{text}");

        for heading in ["Command guard:", "Shell completion:"] {
            let line = text
                .lines()
                .skip_while(|line| *line != heading)
                .skip(1)
                .find_map(|line| line.strip_prefix("  fish: "))
                .unwrap_or_else(|| panic!("{case}: {heading} fish line missing:\n{text}"));
            #[expect(
                clippy::disallowed_methods,
                reason = "starts a program outside git hook code"
            )]
            let ran = Command::new(&fish)
                .args(["--no-config", "-c", line])
                .env_clear()
                .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
                .env("HOME", &home)
                .env("PATH", "/usr/bin:/bin")
                .output()
                .unwrap();
            assert!(
                ran.status.success(),
                "{case}: fish refused {line:?}\n{}",
                said(&ran)
            );
        }
    }
}

#[test]
fn ordinary_command_hints_do_not_repeat_a_fish_row() {
    let dir = tempfile::tempdir().unwrap();
    let progs = dir.path().join("progs");
    let home = dir.path().join("home");
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&progs).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    for name in PROGRAMS {
        script(&progs, name, "#!/bin/sh\nexit 0\n");
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("sh")
        .arg(install_sh())
        .arg("--from-dir")
        .arg(&progs)
        .arg("--bin-dir")
        .arg(&bin)
        .args(["--no-embed", "--no-modify-path"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", &home)
        .env("PATH", "/usr/bin:/bin")
        .output()
        .unwrap();
    let text = said(&out);
    assert!(out.status.success(), "{text}");
    for heading in ["Command guard:", "Shell completion:"] {
        let rows = text
            .lines()
            .skip_while(|line| *line != heading)
            .skip(1)
            .take_while(|line| line.starts_with("  "))
            .collect::<Vec<_>>();
        assert_eq!(rows.len(), 1, "{heading}\n{text}");
        assert!(rows[0].starts_with("  bash, zsh, dash:"), "{text}");
    }
}

#[test]
fn required_installer_shells_are_not_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    for shell in ["sh", "bash"] {
        #[expect(
            clippy::disallowed_methods,
            reason = "links a path that is not a git hook"
        )]
        std::os::unix::fs::symlink(
            on_path(shell).unwrap_or_else(|| panic!("{shell} is not on PATH")),
            bin.join(shell),
        )
        .unwrap();
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(std::env::current_exe().unwrap())
        .arg("--exact")
        .arg("printed_path_lines_preserve_shell_metacharacters")
        .arg("--nocapture")
        .env("LJOS_TEST_REQUIRE_TOOLS", "1")
        .env("PATH", &bin)
        .output()
        .unwrap();
    let text = said(&out);
    assert!(!out.status.success(), "{text}");
    assert!(
        text.contains("zsh is required for installer shell tests"),
        "{text}"
    );
}

#[test]
fn a_missing_home_is_created_before_it_is_resolved() {
    let dir = tempfile::tempdir().unwrap();
    let progs = dir.path().join("progs");
    let home = dir.path().join("missing-home");
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&progs).unwrap();
    for name in PROGRAMS {
        script(&progs, name, "#!/bin/sh\nexit 0\n");
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("sh")
        .arg(install_sh())
        .arg("--from-dir")
        .arg(&progs)
        .arg("--bin-dir")
        .arg(&bin)
        .args(["--no-embed", "--no-onboard", "--no-modify-path"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", &home)
        .env("PATH", "/usr/bin:/bin")
        .output()
        .unwrap();
    let text = said(&out);
    assert!(out.status.success(), "{text}");
    assert!(home.join(".local/state/ljos").is_dir(), "{text}");
    assert!(bin.join("ljos").is_file(), "{text}");
}

#[test]
fn a_bad_home_is_refused_before_programs_are_copied() {
    let dir = tempfile::tempdir().unwrap();
    let progs = dir.path().join("progs");
    let home_parent = dir.path().join("not-a-directory");
    let home = home_parent.join("home");
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&progs).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&home_parent, "file").unwrap();
    for name in PROGRAMS {
        script(&progs, name, "#!/bin/sh\nexit 0\n");
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("sh")
        .arg(install_sh())
        .arg("--from-dir")
        .arg(&progs)
        .arg("--bin-dir")
        .arg(&bin)
        .args(["--no-embed", "--no-onboard", "--no-modify-path"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", &home)
        .env("PATH", "/usr/bin:/bin")
        .output()
        .unwrap();
    let text = said(&out);
    assert!(!out.status.success(), "{text}");
    assert_eq!(
        text,
        format!(
            "install.sh: could not create HOME {}. Check that its parent is writable and run `sh install.sh` again.\n",
            home.display()
        ),
        "{text}"
    );
    for name in PROGRAMS {
        assert!(!bin.join(name).exists(), "{name} was copied:\n{text}");
    }
}

#[test]
fn a_symlinked_tmpdir_keeps_temporary_home_memory_off() {
    let target_parent = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target");
    std::fs::create_dir_all(&target_parent).unwrap();
    let target = tempfile::tempdir_in(target_parent).unwrap();
    let links = tempfile::tempdir().unwrap();
    let tmp_link = links.path().join("tmp-link");
    #[expect(
        clippy::disallowed_methods,
        reason = "links a path that is not a git hook"
    )]
    std::os::unix::fs::symlink(target.path(), &tmp_link).unwrap();
    let home = tmp_link.join("home");
    let progs = target.path().join("progs");
    let bin = target.path().join("bin");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&progs).unwrap();
    for name in PROGRAMS {
        script(&progs, name, "#!/bin/sh\nexit 0\n");
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("sh")
        .arg(install_sh())
        .arg("--from-dir")
        .arg(&progs)
        .arg("--bin-dir")
        .arg(&bin)
        .args(["--no-embed", "--no-modify-path"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", &home)
        .env("TMPDIR", &tmp_link)
        .env("PATH", "/usr/bin:/bin")
        .output()
        .unwrap();
    let text = said(&out);
    assert!(out.status.success(), "{text}");
    assert!(
        text.contains(
            "Setting up the ticket tracker and deed store; memory is off in this temporary home."
        ),
        "{text}"
    );
    assert!(
        !text.contains("Setting up the ticket tracker, memory writer, and deed store."),
        "{text}"
    );
}

#[test]
fn a_resolved_bin_dir_is_validated_before_installing() {
    let dir = tempfile::tempdir().unwrap();
    let progs = dir.path().join("progs");
    let home = dir.path().join("home");
    std::fs::create_dir_all(&progs).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    for name in PROGRAMS {
        script(&progs, name, "#!/bin/sh\nexit 0\n");
    }

    for (case, target_name, expected) in [
        (
            "colon",
            "bin:split-target",
            "install.sh: bin directory contains ':'\n",
        ),
        (
            "newline",
            "bin\nsplit-target",
            "install.sh: bin directory contains a newline\n",
        ),
    ] {
        let target = dir.path().join(target_name);
        let link = dir.path().join(format!("safe-{case}"));
        std::fs::create_dir_all(&target).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "links a path that is not a git hook"
        )]
        std::os::unix::fs::symlink(&target, &link).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let out = Command::new("sh")
            .arg(install_sh())
            .arg("--from-dir")
            .arg(&progs)
            .arg("--bin-dir")
            .arg(&link)
            .args(["--no-embed", "--no-onboard", "--no-modify-path"])
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("HOME", &home)
            .env("PATH", "/usr/bin:/bin")
            .output()
            .unwrap();
        let text = said(&out);
        assert!(!out.status.success(), "{case}:\n{text}");
        assert_eq!(text, expected, "{case}:\n{text}");
        for name in PROGRAMS {
            assert!(
                !target.join(name).exists(),
                "{case}: {name} was installed:\n{text}"
            );
        }
    }
}

#[test]
fn a_named_pack_in_a_temporary_home_keeps_its_own_memory_reason() {
    let dir = tempfile::tempdir().unwrap();
    let progs = dir.path().join("progs");
    let home = dir.path().join("home");
    std::fs::create_dir_all(&progs).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    for name in PROGRAMS {
        script(&progs, name, "#!/bin/sh\nexit 0\n");
    }

    for packset_url in ["off", "http://127.0.0.1:9876"] {
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let out = Command::new("sh")
            .arg(install_sh())
            .arg("--from-dir")
            .arg(&progs)
            .args(["--no-embed", "--no-modify-path"])
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("HOME", &home)
            .env("TMPDIR", dir.path())
            .env("PACKSET_URL", packset_url)
            .env("PATH", "/usr/bin:/bin")
            .output()
            .unwrap();
        let text = said(&out);
        assert!(out.status.success(), "{packset_url}:\n{text}");
        if packset_url == "off" {
            assert!(
                text.contains(
                    "Setting up the ticket tracker and deed store; memory is off because \
                     PACKSET_URL is off."
                ),
                "{text}"
            );
        }
        assert!(
            text.contains("the command guard is off because the home is under"),
            "{packset_url}:\n{text}"
        );
    }
}

#[test]
fn a_writer_port_in_a_temporary_home_keeps_memory_on() {
    let dir = tempfile::tempdir().unwrap();
    let progs = dir.path().join("progs");
    let home = dir.path().join("home");
    std::fs::create_dir_all(&progs).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    for name in PROGRAMS {
        script(&progs, name, "#!/bin/sh\nexit 0\n");
    }

    for port_var in ["PACKSET_PORT", "LJOS_MEM_PORT"] {
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let out = Command::new("sh")
            .arg(install_sh())
            .arg("--from-dir")
            .arg(&progs)
            .args(["--no-embed", "--no-modify-path"])
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("HOME", &home)
            .env("TMPDIR", dir.path())
            .env(port_var, "9876")
            .env("PATH", "/usr/bin:/bin")
            .output()
            .unwrap();
        let text = said(&out);
        assert!(out.status.success(), "{port_var}:\n{text}");
        assert!(
            !text.contains("memory and the command guard are off"),
            "{port_var}:\n{text}"
        );
        assert!(
            text.contains("the command guard is off because the home is under"),
            "{port_var}:\n{text}"
        );
    }
}

#[test]
fn a_blank_packset_port_hides_ljos_mem_port_under_a_temporary_home() {
    let dir = tempfile::tempdir().unwrap();
    let progs = dir.path().join("progs");
    let home = dir.path().join("home");
    std::fs::create_dir_all(&progs).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    for name in PROGRAMS {
        script(&progs, name, "#!/bin/sh\nexit 0\n");
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("sh")
        .arg(install_sh())
        .arg("--from-dir")
        .arg(&progs)
        .args(["--no-embed", "--no-modify-path"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", &home)
        .env("TMPDIR", dir.path())
        .env("PACKSET_PORT", " ")
        .env("LJOS_MEM_PORT", "9876")
        .env("PATH", "/usr/bin:/bin")
        .output()
        .unwrap();
    let text = said(&out);
    assert!(out.status.success(), "{text}");
    assert!(
        text.contains("memory and the command guard are off"),
        "{text}"
    );
}

#[test]
fn a_blank_bin_dir_is_refused_before_installing() {
    let dir = tempfile::tempdir().unwrap();
    let progs = dir.path().join("progs");
    let work = dir.path().join("work");
    let home = dir.path().join("home");
    let colon_home = dir.path().join("home:split");
    std::fs::create_dir_all(&progs).unwrap();
    std::fs::create_dir_all(&work).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&colon_home).unwrap();
    for name in PROGRAMS {
        script(&progs, name, "#!/bin/sh\nexit 0\n");
    }

    let run = |home: &std::path::Path, bin: Option<&std::path::Path>| {
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut install = Command::new("sh");
        install
            .arg(install_sh())
            .arg("--from-dir")
            .arg(&progs)
            .args(["--no-embed", "--no-onboard", "--no-modify-path"])
            .current_dir(&work)
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("HOME", home)
            .env("PATH", "/usr/bin:/bin");
        if let Some(path) = bin {
            install.arg("--bin-dir").arg(path);
        }
        let out = install.output().unwrap();
        let text = said(&out);
        assert!(!out.status.success(), "{text}");
        text
    };

    let newline = dir.path().join("line\nbreak");
    let text = run(&home, Some(newline.as_path()));
    assert_eq!(
        text, "install.sh: bin directory contains a newline\n",
        "{text}"
    );
    assert!(!newline.exists(), "{text}");

    let colon = dir.path().join("bin:split");
    let text = run(&home, Some(colon.as_path()));
    assert_eq!(text, "install.sh: bin directory contains ':'\n", "{text}");
    assert!(!colon.exists(), "{text}");

    let text = run(&colon_home, None);
    assert_eq!(
        text, "install.sh: HOME contains ':'. Pass --bin-dir DIR to install outside HOME.\n",
        "{text}"
    );
    assert!(!colon_home.join(".local/bin").exists(), "{text}");

    let text = run(&home, Some(std::path::Path::new("")));
    assert_eq!(text, "install.sh: bin directory is empty\n", "{text}");
    for name in PROGRAMS {
        assert!(!work.join(name).exists(), "{name} was installed:\n{text}");
    }

    let text = run(&home, Some(std::path::Path::new(" ")));
    assert_eq!(text, "install.sh: bin directory is blank\n", "{text}");
    assert!(!work.join(" ").exists(), "{text}");
}

#[test]
fn a_relative_bin_dir_is_normalized_before_the_path_check() {
    let dir = tempfile::tempdir().unwrap();
    let progs = dir.path().join("progs");
    let work = dir.path().join("work");
    let bin = dir.path().join("onp");
    std::fs::create_dir_all(&progs).unwrap();
    std::fs::create_dir_all(&work).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    for name in PROGRAMS {
        script(&progs, name, "#!/bin/sh\nexit 0\n");
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("sh")
        .arg(install_sh())
        .arg("--from-dir")
        .arg(&progs)
        .arg("--bin-dir")
        .arg("../onp")
        .args(["--no-embed", "--no-onboard", "--no-modify-path"])
        .current_dir(&work)
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", dir.path().join("home"))
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .output()
        .unwrap();
    let text = said(&out);
    assert!(out.status.success(), "{text}");
    assert!(!text.contains("is not on PATH"), "{text}");
    assert!(!text.contains("../onp"), "{text}");
    assert!(bin.join("ljos").is_file(), "{text}");
}

/// With no coding tool on the machine, install.sh still runs `ljos onboard`
/// for the seat: it makes the tracker and names it in vissue's config, the
/// deed store and the host key, and starts the memory writer. A sitting on
/// a demo issue then opens and claims it with no variable naming a store.
#[test]
fn install_with_no_coding_tool_leaves_a_seat_a_sitting_opens_on() {
    if !ljos_cli::tool_installed("packsetd") {
        eprintln!("skipped: packsetd is not installed");
        return;
    }
    let packsetd = on_path("packsetd").unwrap_or_else(|| {
        panic!("packsetd is not on PATH; CI builds it with scripts/sibling-tools.sh")
    });
    let packset = on_path("packset").unwrap_or_else(|| {
        panic!("packset is not on PATH; CI builds it with scripts/sibling-tools.sh")
    });
    let machine = Machine::new();
    let progs = machine.root.join("progs");
    std::fs::create_dir_all(&progs).unwrap();
    for (name, real) in [
        ("ljos", PathBuf::from(env!("CARGO_BIN_EXE_ljos"))),
        ("ljos-mcp", PathBuf::from(env!("CARGO_BIN_EXE_ljos-mcp"))),
        ("packset", packset),
        ("packsetd", packsetd),
    ] {
        #[expect(
            clippy::disallowed_methods,
            reason = "links a path that is not a git hook"
        )]
        std::os::unix::fs::symlink(real, progs.join(name)).unwrap();
    }
    let calls = machine.root.join("calls.log");
    let log = calls.display();
    script(
        &progs,
        "vissue",
        &format!(
            "#!/bin/sh\necho \"vissue $*\" >> '{log}'\nout=\"$(mktemp)\"\nLJOS_SHIM_OUT=\"$out\" LJOS_SHIM_ARGS=\"$(printf '%s\\037' \"$@\")\" '{}' --exact vissue_shim --ignored --test-threads=1 --nocapture >\"$out.log\" 2>&1\ncode=$?\ncat \"$out\"\n[ $code -eq 0 ] || cat \"$out.log\" >&2\nrm -f \"$out\" \"$out.log\"\nexit $code\n",
            std::env::current_exe().unwrap().display()
        ),
    );
    script(
        &progs,
        "claimdag",
        &format!(
            "#!/bin/sh\necho \"claimdag $*\" >> '{log}'\ncase \"$1 $2\" in\n  '--version '*) echo 'claimdag 0.8.0' ;;\n  'list --json') echo '[]' ;;\n  'get '*) echo 'not found' >&2; exit 1 ;;\n  'upsert --id') echo \"$3\" ;;\n  'claim '*) echo 'gen=1' ;;\nesac\nexit 0\n"
        ),
    );
    script(
        &progs,
        "deedar",
        &format!(
            "#!/bin/sh\necho \"deedar $*\" >> '{log}'\ncase \"$1 $2\" in\n  '--version '*) echo 'deedar 0.4.0' ;;\n  'host ') echo 'host key: a signer the store lists' ;;\n  'log head') echo 'size=0' ;;\nesac\nexit 0\n"
        ),
    );
    for (name, version) in [
        ("ljos-policyd", "ljos-policyd 0.5.0 (phronesis)"),
        ("ljos-consensus", "ljos-consensus 0.7.0"),
        ("vissue-mcp", "vissue-mcp 0.21.0"),
        ("packset-mcp", "packset-mcp 0.16.0"),
    ] {
        script(
            &progs,
            name,
            &format!("#!/bin/sh\n[ \"$1\" = --version ] && echo '{version}'\nexit 0\n"),
        );
    }

    let out = machine
        .run(Path::new("/bin/sh"), None)
        .arg(install_sh())
        .arg("--from-dir")
        .arg(&progs)
        .arg("--bin-dir")
        .arg(machine.bin())
        .args(["--no-embed", "--no-modify-path"])
        .output()
        .unwrap();
    let installed = said(&out);
    assert!(out.status.success(), "{installed}");
    assert!(
        installed.contains("Setting up the ticket tracker, memory writer, and deed store."),
        "{installed}"
    );
    assert!(
        installed.contains("Then install Claude Code, Cursor or Codex, and run `ljos onboard`."),
        "{installed}"
    );
    assert_eq!(
        installed.matches("No coding tool is installed").count(),
        1,
        "{installed}"
    );
    let bin = machine.bin();
    assert!(
        installed.contains(&format!(
            "Command guard:\n  bash, zsh, dash: {} policy --help",
            posix_word(&bin.join("ljos"))
        )),
        "{installed}"
    );
    assert!(
        installed.contains(&format!(
            "Shell completion:\n  bash, zsh, dash: {} completions --help",
            posix_word(&bin.join("ljos"))
        )),
        "{installed}"
    );
    assert!(!installed.contains("bash: source"), "{installed}");
    assert!(!installed.contains("reported a problem"), "{installed}");

    let home = machine.home();
    let tracker = home.join(".local/share/vissue/tracker");
    let config = read(&home.join(".config/vissue/config.toml"));
    assert!(
        config.contains(&format!("root = \"{}\"", tracker.display())),
        "{config}"
    );
    assert!(tracker.join("Software").is_dir());
    assert!(home.join(".local/share/deedar/store").is_dir());
    let key = std::fs::metadata(home.join(".config/deedar/host.key")).unwrap();
    assert_eq!(key.len(), 32);
    let writer = machine
        .run(&machine.bin().join("packset"), Some(&machine.bin()))
        .arg("url")
        .output()
        .unwrap();
    assert!(writer.status.success(), "{}", said(&writer));

    let board = tracker.join("Software/demo/issues.org");
    std::fs::create_dir_all(board.parent().unwrap()).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        &board,
        "#+TITLE: demo issues\n#+TODO: TODO STARTED BLOCKED | DONE CANCELLED\n\n\
         * TODO [#C] Try the first sitting\n:PROPERTIES:\n:ID:         demo-0001\n:END:\n",
    )
    .unwrap();
    let sat = machine
        .run(&machine.bin().join("ljos"), Some(&machine.bin()))
        .args(["sitting", "demo-0001", "--assignee", "demo"])
        .env("LJOS_SEAT", "demo")
        .output()
        .unwrap();
    let sitting = said(&sat);
    let logged = read(&calls);
    assert!(sat.status.success(), "{sitting}\ncalls:\n{logged}");
    assert!(
        sitting.contains("tracker: demo-0001 STARTED under demo"),
        "{sitting}"
    );
    assert!(sitting.contains("demo-0001 is yours."), "{sitting}");
    assert!(!sitting.contains("uncommitted edit"), "{sitting}");
    assert!(
        !sitting.contains("tracker git:"),
        "a commit that landed was printed:\n{sitting}"
    );
    let top = machine
        .run(&machine.root.join("sys/git"), None)
        .arg("-C")
        .arg(&tracker)
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&top.stdout).trim(),
        tracker.display().to_string(),
        "the claim was committed outside the tracker: {}",
        said(&top)
    );
    let org = read(&board);
    assert!(
        org.contains("* STARTED [#C] Try the first sitting"),
        "{org}"
    );
    assert!(org.contains(":CLAIMED_BY: demo"), "{org}");
    assert!(logged.contains("claimdag claim "), "{logged}");
}

fn run_install(home: &Path, path: &str, extra: &[&str]) -> Output {
    std::fs::create_dir_all(home).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    return Command::new("sh")
        .arg(install_sh())
        .args(extra)
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", home)
        .env("PATH", path)
        .output()
        .unwrap();
}

/// curl exits before any byte arrives. The script names that and the retry.
#[test]
fn a_failed_release_download_names_the_network_and_the_retry() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    script(
        &bin,
        "curl",
        "#!/bin/sh\necho 'curl: (6) Could not resolve host: github.com' >&2\nexit 6\n",
    );
    let home = dir.path().join("home");
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let out = run_install(&home, &path, &["--no-embed", "--no-onboard"]);
    let text = said(&out);
    assert!(!out.status.success(), "{text}");
    assert!(
        text.contains("could not read the latest ljos release"),
        "{text}"
    );
    assert!(text.contains("Could not resolve host"), "{text}");
    assert!(text.contains("sh install.sh"), "{text}");
    assert!(text.contains("--version VER"), "{text}");
    assert!(text.contains("--asset-dir DIR"), "{text}");
}

/// The release answers, and the archive request fails. That is not a source build.
#[test]
fn a_release_that_answers_an_error_names_the_download() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    script(
        &bin,
        "curl",
        r#"#!/bin/sh
url=
for a in "$@"; do
  case $a in
    http*) url=$a ;;
  esac
done
case $url in
  *releases/latest*)
    printf '%s' 'https://github.com/leidarljos/ljos/releases/tag/v9.9.9'
    exit 0
    ;;
esac
echo 'curl: (22) The requested URL returned error: 500' >&2
printf '%s' '500'
exit 0
"#,
    );
    let home = dir.path().join("home");
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let out = run_install(&home, &path, &["--no-embed", "--no-onboard"]);
    let text = said(&out);
    assert!(!out.status.success(), "{text}");
    assert!(text.contains("could not download"), "{text}");
    assert!(text.contains("500"), "{text}");
    assert!(text.contains("finding the latest ljos release"), "{text}");
    assert!(!text.contains("\n  downloading ljos\n"), "{text}");
    assert!(text.contains("sh install.sh"), "{text}");
    assert!(text.contains("--asset-dir DIR"), "{text}");
    assert!(
        !text.contains("building "),
        "a failed download started a source build:\n{text}"
    );
}

/// FreeBSD is not one of the four release archives.
#[test]
fn an_unsupported_os_names_the_machine_and_wsl() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    script(
        &bin,
        "uname",
        "#!/bin/sh\ncase \"$1\" in\n  -s) echo FreeBSD ;;\n  -m) echo amd64 ;;\n  *) echo FreeBSD ;;\nesac\n",
    );
    let home = dir.path().join("home");
    let path = format!("{}:/usr/bin:/bin", bin.display());
    std::fs::create_dir_all(&home).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("dash")
        .arg(install_sh())
        .args(["--no-embed", "--no-onboard"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", &home)
        .env("PATH", &path)
        .output()
        .unwrap();
    let text = said(&out);
    assert!(
        !out.status.success(),
        "status {:?}\n{text}",
        out.status.code()
    );
    let line = text
        .lines()
        .find(|line| line.contains("is not supported"))
        .unwrap_or("");
    assert!(line.contains("FreeBSD amd64 is not supported"), "{text}");
    assert!(
        line.contains("Supported: Linux and macOS on x86_64 and aarch64"),
        "{text}"
    );
    assert!(line.contains(SOURCE_CMD), "{text}");
    assert!(line.contains("WSL"), "{text}");
    assert_eq!(
        text.lines().filter(|line| !line.is_empty()).count(),
        1,
        "unsupported OS printed more than one line:\n{text}"
    );
}

/// tar is how a release archive is unpacked. A missing tar stops before that.
#[test]
fn a_missing_tar_names_the_install_command() {
    let dir = tempfile::tempdir().unwrap();
    let sys = dir.path().join("sys");
    std::fs::create_dir_all(&sys).unwrap();
    for name in [
        "sh",
        "mktemp",
        "date",
        "cp",
        "chmod",
        "mkdir",
        "rm",
        "mv",
        "cat",
        "grep",
        "sed",
        "awk",
        "find",
        "uname",
        "head",
        "sort",
        "dirname",
        "sha256sum",
    ] {
        for root in ["/usr/bin", "/bin"] {
            let found = Path::new(root).join(name);
            if found.is_file() {
                #[expect(
                    clippy::disallowed_methods,
                    reason = "links a path that is not a git hook"
                )]
                std::os::unix::fs::symlink(&found, sys.join(name)).unwrap();
                break;
            }
        }
    }
    let home = dir.path().join("home");
    let out = run_install(
        &home,
        &sys.display().to_string(),
        &[
            "--no-embed",
            "--no-onboard",
            "--asset-dir",
            "/no/such/assets",
        ],
    );
    let text = said(&out);
    assert!(!out.status.success(), "{text}");
    assert!(text.contains("missing tar"), "{text}");
    assert!(text.contains("sh install.sh"), "{text}");
    assert!(text.contains("--from-dir DIR"), "{text}");
}

/// curl and wget are both absent, so nothing can fetch the release.
#[test]
fn a_missing_curl_names_how_to_install_one() {
    let dir = tempfile::tempdir().unwrap();
    let sys = dir.path().join("sys");
    std::fs::create_dir_all(&sys).unwrap();
    for name in ["sh", "uname", "mkdir", "date"] {
        for root in ["/usr/bin", "/bin"] {
            let found = Path::new(root).join(name);
            if found.is_file() {
                #[expect(
                    clippy::disallowed_methods,
                    reason = "links a path that is not a git hook"
                )]
                std::os::unix::fs::symlink(&found, sys.join(name)).unwrap();
                break;
            }
        }
    }
    let home = dir.path().join("home");
    let out = run_install(&home, &sys.display().to_string(), &["--no-embed"]);
    let text = said(&out);
    assert!(!out.status.success(), "{text}");
    assert!(text.contains("curl"), "{text}");
    assert!(text.contains("wget"), "{text}");
    assert!(text.contains("missing curl or wget"), "{text}");
    assert!(text.contains("sh install.sh"), "{text}");
    assert!(text.contains("--from-dir DIR"), "{text}");
    assert!(
        text.contains("not this checkout"),
        "a checkout install did not say it fetches the release:\n{text}"
    );
    assert!(
        text.contains("complete install of ljos and the sibling tools"),
        "{text}"
    );
    assert!(text.contains("--from-checkout --no-embed"), "{text}");
    assert!(
        !text.contains("cargo build --locked --release -p ljos"),
        "{text}"
    );
}

/// `--from-dir` installs the programs it was given. It does not fetch the
/// published release, so a checkout does not print that warning.
#[test]
fn from_dir_in_a_checkout_does_not_say_it_fetches_the_release() {
    let dir = tempfile::tempdir().unwrap();
    let progs = dir.path().join("progs");
    std::fs::create_dir_all(&progs).unwrap();
    for name in PROGRAMS {
        script(&progs, name, "#!/bin/sh\nexit 0\n");
    }
    let home = dir.path().join("home");
    let text = install(&home, &progs, "/usr/bin:/bin", &[]);
    assert!(!text.contains("not this checkout"), "{text}");
}

/// The final screen points to the guard and completion help instead of
/// running a policy sample or printing every shell's setup line.
#[test]
fn the_final_screen_keeps_optional_help_short() {
    let dir = tempfile::tempdir().unwrap();
    let progs = dir.path().join("progs");
    std::fs::create_dir_all(&progs).unwrap();
    for name in PROGRAMS {
        script(&progs, name, "#!/bin/sh\nexit 0\n");
    }
    script(
        &progs,
        "ljos",
        "#!/bin/sh\n\
         case \"$1\" in\n\
           --version) echo ljos-test 0; exit 0 ;;\n\
           policy)\n\
             printf '%s\\n' \"PACKSET_HOME=${PACKSET_HOME-unset}\"\n\
             printf '%s\\n' \"XDG_DATA_HOME=${XDG_DATA_HOME-unset}\"\n\
             printf '%s\\n' \"policy -- git push --force origin topic\"\n\
             exit 0 ;;\n\
         esac\n\
         exit 0\n",
    );
    let home = dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("sh")
        .arg(install_sh())
        .arg("--from-dir")
        .arg(&progs)
        .arg("--bin-dir")
        .arg(home.join(".local/bin"))
        .args(["--no-embed"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", &home)
        .env("PATH", "/usr/bin:/bin")
        .output()
        .unwrap();
    let text = said(&out);
    assert!(out.status.success(), "{text}");
    assert!(
        home.join(".local/state/ljos").is_dir(),
        "the install left the state directory missing"
    );
    let bin = home.join(".local/bin");
    assert!(
        text.contains(&format!(
            "Command guard:\n  bash, zsh, dash: {} policy --help",
            posix_word(&bin.join("ljos"))
        )),
        "{text}"
    );
    assert!(
        text.contains(&format!(
            "Shell completion:\n  bash, zsh, dash: {} completions --help",
            posix_word(&bin.join("ljos"))
        )),
        "{text}"
    );
    assert!(
        !text.contains("run `ljos policy --help`"),
        "the guard hint needs the full path before PATH is set:\n{text}"
    );
    assert!(!text.contains("policy -- git push --force"), "{text}");
    assert!(!text.contains("bash: source"), "{text}");
    assert!(!text.contains("powershell:"), "{text}");

    let skipped = dir.path().join("skipped");
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let quiet = Command::new("sh")
        .arg(install_sh())
        .arg("--from-dir")
        .arg(&progs)
        .arg("--bin-dir")
        .arg(skipped.join(".local/bin"))
        .args(["--no-embed", "--no-onboard", "--no-modify-path"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", &skipped)
        .env("PATH", "/usr/bin:/bin")
        .output()
        .unwrap();
    let quiet_text = said(&quiet);
    assert!(quiet.status.success(), "{quiet_text}");
    assert!(!quiet_text.contains("Command guard:"), "{quiet_text}");
    let skipped_path = path_line(&skipped);
    assert!(
        quiet_text.contains(&format!(
            "Next:\n  bash, zsh, dash: {skipped_path} && ljos onboard"
        )),
        "{quiet_text}"
    );
}

/// An older ljos earlier on PATH is named, and this install is put first.
#[test]
fn an_older_ljos_earlier_on_path_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let progs = dir.path().join("progs");
    std::fs::create_dir_all(&progs).unwrap();
    for name in PROGRAMS {
        script(
            &progs,
            name,
            "#!/bin/sh\nif [ \"$1\" = --version ]; then echo \"$0 0.2.0\"; fi\nexit 0\n",
        );
    }
    let old = dir.path().join("old");
    std::fs::create_dir_all(&old).unwrap();
    script(
        &old,
        "ljos",
        "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 'ljos 0.1.0'; fi\necho \"old-ljos $*\"\nexit 0\n",
    );
    let home = dir.path().join("home");
    let bin = home.join(".local/bin");
    let path = format!("{}:{}:/usr/bin:/bin", old.display(), bin.display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("sh")
        .arg(install_sh())
        .arg("--from-dir")
        .arg(&progs)
        .args(["--no-embed", "--no-onboard", "--no-modify-path"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", &home)
        .env("PATH", &path)
        .output()
        .unwrap();
    let text = said(&out);
    assert!(out.status.success(), "{text}");
    assert!(text.contains("ljos 0.1.0"), "{text}");
    assert!(
        text.contains(&old.join("ljos").display().to_string()),
        "{text}"
    );
    assert!(text.contains("Put the new install first"), "{text}");
    let expected_path = path_line(&home);
    assert!(text.contains(&expected_path), "{text}");
    assert!(
        text.contains(&format!(
            "Next:\n  bash, zsh, dash: {expected_path} && ljos onboard"
        )),
        "{text}"
    );
    assert!(!text.contains("&& ljos doctor"), "{text}");
    assert!(
        !text.contains("old-ljos"),
        "the policy sample ran the older ljos:\n{text}"
    );
}

/// A second run says the programs were already there and replaces them.
#[test]
fn a_second_install_says_it_replaced_the_programs() {
    let dir = tempfile::tempdir().unwrap();
    let progs = dir.path().join("progs");
    std::fs::create_dir_all(&progs).unwrap();
    for name in PROGRAMS {
        script(
            &progs,
            name,
            &format!(
                "#!/bin/sh\nif [ \"$1\" = --version ]; then echo '{name} 0.2.0'; fi\nexit 0\n"
            ),
        );
    }
    let home = dir.path().join("home");
    let bin = home.join(".local/bin");
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let args = [
        "--from-dir",
        progs.to_str().unwrap(),
        "--no-embed",
        "--no-onboard",
    ];
    let first = run_install(&home, &path, &args);
    assert!(first.status.success(), "{}", said(&first));
    let second = run_install(&home, &path, &args);
    let text = said(&second);
    assert!(second.status.success(), "{text}");
    assert!(
        text.contains("ljos 0.2.0 is already installed at"),
        "{text}"
    );
    assert!(text.contains("Reinstalled the same version."), "{text}");
    assert!(text.contains("Next: `ljos onboard`."), "{text}");
    assert!(!text.contains("Next: `ljos doctor`."), "{text}");
}

/// An install without a coding tool names `ljos onboard` next, including the
/// PATH line when this shell does not have the bin dir yet.
#[test]
fn the_next_line_names_onboard_until_a_coding_tool_is_installed() {
    let dir = tempfile::tempdir().unwrap();
    let progs = dir.path().join("progs");
    std::fs::create_dir_all(&progs).unwrap();
    for name in PROGRAMS {
        script(
            &progs,
            name,
            "#!/bin/sh\nif [ \"$1\" = --version ]; then echo ljos-test 0; fi\nexit 0\n",
        );
    }
    let home = dir.path().join("home");
    let bare = install(&home, &progs, "/usr/bin:/bin", &["--no-modify-path"]);
    let expected_path = path_line(&home);
    assert!(
        bare.contains(&format!(
            "Next:\n  bash, zsh, dash: {expected_path} && ljos onboard"
        )),
        "{bare}"
    );
    assert!(!bare.contains("&& ljos doctor"), "{bare}");

    let bin = home.join(".local/bin");
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let again = run_install(
        &home,
        &path,
        &[
            "--from-dir",
            progs.to_str().unwrap(),
            "--no-embed",
            "--no-onboard",
        ],
    );
    let again_text = said(&again);
    assert!(again.status.success(), "{again_text}");
    assert!(again_text.contains("Next: `ljos onboard`."), "{again_text}");

    let with = dir.path().join("with-onboard");
    let with_bin = with.join(".local/bin");
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("sh")
        .arg(install_sh())
        .arg("--from-dir")
        .arg(&progs)
        .arg("--bin-dir")
        .arg(&with_bin)
        .args(["--no-embed", "--no-modify-path"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", &with)
        .env("PATH", format!("{}:/usr/bin:/bin", with_bin.display()))
        .output()
        .unwrap();
    let text = said(&out);
    assert!(out.status.success(), "{text}");
    assert!(
        text.contains("Next: install Claude Code, Cursor or Codex, then run `ljos onboard`."),
        "{text}"
    );
    assert!(!text.contains("`ljos doctor`"), "{text}");
}

/// Replacing ljos-mcp while a process still has the old file mapped.
#[test]
fn upgrading_over_a_running_mcp_server_names_the_pid() {
    let dir = tempfile::tempdir().unwrap();
    let progs = dir.path().join("progs");
    std::fs::create_dir_all(&progs).unwrap();
    for name in PROGRAMS {
        script(
            &progs,
            name,
            "#!/bin/sh\nif [ \"$1\" = --version ]; then echo \"$0 0.2.0\"; fi\nexit 0\n",
        );
    }
    let home = dir.path().join("home");
    let bin = home.join(".local/bin");
    let path = format!("{}:/usr/bin:/bin", bin.display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let first = Command::new("sh")
        .arg(install_sh())
        .arg("--from-dir")
        .arg(&progs)
        .args(["--no-embed", "--no-onboard", "--no-modify-path"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", &home)
        .env("PATH", "/usr/bin:/bin")
        .output()
        .unwrap();
    assert!(first.status.success(), "{}", said(&first));
    let sleep = ["/bin/sleep", "/usr/bin/sleep"]
        .into_iter()
        .map(PathBuf::from)
        .find(|p| p.is_file())
        .unwrap();
    ljos_cli::copy_executable(&sleep, &bin.join("ljos-mcp")).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut child = Command::new(bin.join("ljos-mcp"))
        .arg("60")
        .stdin(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let pid = child.id();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let second = Command::new("sh")
        .arg(install_sh())
        .arg("--from-dir")
        .arg(&progs)
        .args(["--no-embed", "--no-onboard", "--no-modify-path"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", &home)
        .env("PATH", &path)
        .output()
        .unwrap();
    let _ = child.kill();
    let _ = child.wait();
    let text = said(&second);
    assert!(second.status.success(), "{text}");
    assert!(
        text.contains(&format!("ljos-mcp is still running (pid {pid})")),
        "{text}"
    );
    assert!(text.contains(&format!("kill {pid}")), "{text}");
    assert!(text.contains("previous binary"), "{text}");
}

fn link_tools(dir: &Path, names: &[&str]) {
    std::fs::create_dir_all(dir).unwrap();
    for name in names {
        for root in ["/usr/bin", "/bin"] {
            let found = Path::new(root).join(name);
            if found.is_file() {
                #[expect(
                    clippy::disallowed_methods,
                    reason = "links a path that is not a git hook"
                )]
                std::os::unix::fs::symlink(&found, dir.join(name)).unwrap();
                break;
            }
        }
    }
}

fn sha256_file(bytes: &[u8]) -> String {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("body");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&file, bytes).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("sha256sum").arg(&file).output().unwrap();
    assert!(out.status.success(), "{}", said(&out));
    String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .next()
        .unwrap()
        .to_string()
}

/// `sha256sum` is how a download is checked. `shasum` is the macOS name.
#[test]
fn a_missing_checksum_tool_names_sha256sum_and_shasum() {
    let dir = tempfile::tempdir().unwrap();
    let sys = dir.path().join("sys");
    link_tools(
        &sys,
        &[
            "sh", "mktemp", "date", "cp", "chmod", "mkdir", "rm", "mv", "cat", "grep", "sed",
            "awk", "find", "uname", "head", "sort", "dirname", "tar",
        ],
    );
    let home = dir.path().join("home");
    let out = run_install(
        &home,
        &sys.display().to_string(),
        &[
            "--no-embed",
            "--no-onboard",
            "--asset-dir",
            "/no/such/assets",
        ],
    );
    let text = said(&out);
    assert!(!out.status.success(), "{text}");
    assert!(text.contains("sha256sum"), "{text}");
    assert!(text.contains("shasum"), "{text}");
    assert!(text.contains("sh install.sh"), "{text}");
}

/// A bin directory the person cannot write names `--bin-dir`.
#[test]
fn a_bin_dir_that_is_not_writable_names_bin_dir() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let locked = dir.path().join("locked");
    std::fs::create_dir_all(&locked).unwrap();
    ljos_cli::change_mode(&locked, 0o555).unwrap();
    let out = run_install(
        &home,
        "/usr/bin:/bin",
        &[
            "--from-dir",
            "/no/such/progs",
            "--no-embed",
            "--no-onboard",
            "--bin-dir",
            locked.to_str().unwrap(),
        ],
    );
    let text = said(&out);
    assert!(!out.status.success(), "{text}");
    assert!(text.contains("is not writable"), "{text}");
    assert!(text.contains("--bin-dir"), "{text}");
    assert!(text.contains(locked.to_str().unwrap()), "{text}");
}

/// The default install names the bash, zsh and fish lines and writes none of them.
#[test]
fn bin_dir_off_path_names_each_shell_and_does_not_edit_profiles() {
    let dir = tempfile::tempdir().unwrap();
    let progs = dir.path().join("progs");
    std::fs::create_dir_all(&progs).unwrap();
    for name in PROGRAMS {
        script(&progs, name, "#!/bin/sh\nexit 0\n");
    }
    let home = dir.path().join("home");
    let text = install(&home, &progs, "/usr/bin:/bin", &[]);
    assert!(text.contains("bash (~/.bashrc):"), "{text}");
    assert!(text.contains("zsh (~/.zshrc):"), "{text}");
    assert!(text.contains("dash (~/.profile):"), "{text}");
    assert!(
        text.contains("fish (~/.config/fish/config.fish):"),
        "{text}"
    );
    assert!(text.contains(&path_line(&home)), "{text}");
    assert!(
        text.contains(&format!(
            "fish_add_path --path '{}'",
            home.join(".local/bin").display()
        )),
        "{text}"
    );
    assert!(text.contains("does not edit that file"), "{text}");
    for rc in [".profile", ".bashrc", ".zshrc", ".config/fish/config.fish"] {
        assert!(!home.join(rc).exists(), "{rc} was written");
    }
}

/// A second install of an older ljos names both versions.
#[test]
fn an_older_install_names_both_versions() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let bin = home.join(".local/bin");
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let old = dir.path().join("old");
    std::fs::create_dir_all(&old).unwrap();
    for name in PROGRAMS {
        script(
            &old,
            name,
            "#!/bin/sh\nif [ \"$1\" = --version ]; then echo ljos 0.1.0; fi\nexit 0\n",
        );
    }
    let newer = dir.path().join("new");
    std::fs::create_dir_all(&newer).unwrap();
    for name in PROGRAMS {
        script(
            &newer,
            name,
            "#!/bin/sh\nif [ \"$1\" = --version ]; then echo ljos 0.2.0; fi\nexit 0\n",
        );
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let first = Command::new("sh")
        .arg(install_sh())
        .arg("--from-dir")
        .arg(&old)
        .args(["--no-embed", "--no-onboard", "--no-modify-path"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", &home)
        .env("PATH", &path)
        .output()
        .unwrap();
    assert!(first.status.success(), "{}", said(&first));
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let second = Command::new("sh")
        .arg(install_sh())
        .arg("--from-dir")
        .arg(&newer)
        .args(["--no-embed", "--no-onboard", "--no-modify-path"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", &home)
        .env("PATH", &path)
        .output()
        .unwrap();
    let text = said(&second);
    assert!(second.status.success(), "{text}");
    assert!(
        text.contains(&format!(
            "Updated ljos at {} from 0.1.0 to 0.2.0.",
            bin.display()
        )),
        "{text}"
    );
}

const FAKE_CURL: &str = r#"#!/bin/sh
out=
url=
prev=
for a in "$@"; do
  case $prev in
    -o) out=$a ;;
  esac
  case $a in
    http://*|https://*) url=$a ;;
  esac
  prev=$a
done
[ -z "${LJOS_CURL_LOG:-}" ] || printf '%s\n' "$url" >> "$LJOS_CURL_LOG"
case $url in
  */releases/tag/*|*/releases/tags/*)
    case "$LJOS_FAKE_TAG" in
      missing)
        printf '%s' 404
        exit 0
        ;;
    esac
    printf '%s' 200
    exit 0
    ;;
esac
case "$LJOS_FAKE_MODE" in
  truncate)
    printf '%s' partial > "$out"
    echo 'curl: (18) transfer closed with outstanding read data remaining' >&2
    exit 18
    ;;
  missing)
    printf '%s' 404
    exit 0
    ;;
esac
case $url in
  *.sha256)
    printf '%s\n' "$LJOS_FAKE_SHA" > "$out"
    printf '%s' 200
    exit 0
    ;;
esac
printf '%s' "$LJOS_FAKE_BODY" > "$out"
printf '%s' 200
exit 0
"#;

fn logging_rm(dir: &Path) {
    script(
        dir,
        "rm",
        "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"$LJOS_RM_LOG\"\nexec /bin/rm \"$@\"\n",
    );
}

/// A download whose checksum does not match is deleted, and the line says to rerun.
#[test]
fn a_checksum_mismatch_removes_the_partial_file_and_says_to_rerun() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    script(&bin, "curl", FAKE_CURL);
    logging_rm(&bin);
    let log = dir.path().join("rm.log");
    let home = dir.path().join("home");
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let asset = "ljos-v0.0.1-x86_64-unknown-linux-gnu.tar.gz";
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("sh")
        .arg(install_sh())
        .args([
            "--no-embed",
            "--no-onboard",
            "--no-modify-path",
            "--version",
            "0.0.1",
            "--target",
            "x86_64-unknown-linux-gnu",
            "--bin-dir",
        ])
        .arg(home.join(".local/bin"))
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", &home)
        .env("PATH", &path)
        .env("LJOS_FAKE_MODE", "mismatch")
        .env("LJOS_FAKE_BODY", "not-the-archive")
        .env("LJOS_FAKE_SHA", sha256_file(b"the-archive"))
        .env("LJOS_RM_LOG", &log)
        .output()
        .unwrap();
    let text = said(&out);
    assert!(!out.status.success(), "{text}");
    assert!(text.contains("checksum mismatch"), "{text}");
    assert!(text.contains("Removed the partial file"), "{text}");
    assert!(text.contains("sh install.sh"), "{text}");
    assert!(!home.join(".local/bin/ljos").exists(), "{text}");
    let removed = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        removed.contains(asset),
        "the partial archive was not deleted:\n{removed}\n{text}"
    );
}

/// A download that stops early is deleted, and the line says to rerun.
#[test]
fn a_truncated_download_removes_the_partial_file_and_says_to_rerun() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    script(&bin, "curl", FAKE_CURL);
    logging_rm(&bin);
    let log = dir.path().join("rm.log");
    let home = dir.path().join("home");
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let asset = "ljos-v0.0.1-x86_64-unknown-linux-gnu.tar.gz";
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("sh")
        .arg(install_sh())
        .args([
            "--no-embed",
            "--no-onboard",
            "--no-modify-path",
            "--version",
            "0.0.1",
            "--target",
            "x86_64-unknown-linux-gnu",
            "--bin-dir",
        ])
        .arg(home.join(".local/bin"))
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", &home)
        .env("PATH", &path)
        .env("LJOS_FAKE_MODE", "truncate")
        .env("LJOS_RM_LOG", &log)
        .output()
        .unwrap();
    let text = said(&out);
    assert!(!out.status.success(), "{text}");
    assert!(text.contains("truncated"), "{text}");
    assert!(text.contains("Removed the partial file"), "{text}");
    assert!(text.contains("sh install.sh"), "{text}");
    assert!(!home.join(".local/bin/ljos").exists(), "{text}");
    let removed = std::fs::read_to_string(&log).unwrap_or_default();
    assert!(
        removed.contains(asset),
        "the partial archive was not deleted:\n{removed}\n{text}"
    );
}

/// Where no release archive exists, each source build is announced on one
/// line that says it is a build and that it is slow.
#[test]
fn a_source_build_is_announced_on_one_line_per_crate() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    script(&bin, "rustc", "#!/bin/sh\necho rustc 1.99.0 \\(fake\\)\n");
    script(
        &bin,
        "cargo",
        "#!/bin/sh\nprev=\nroot=\nfor a in \"$@\"; do\n  [ \"$prev\" = --root ] && root=$a\n  prev=$a\ndone\necho \"$a\" >> \"$LJOS_CARGO_LOG\"\nmkdir -p \"$root/bin\"\nprintf '#!/bin/sh\\nexit 0\\n' > \"$root/bin/$a\"\nchmod 755 \"$root/bin/$a\"\n",
    );
    let cargo_log = dir.path().join("cargo.log");
    let home = dir.path().join("home");
    let path = format!("{}:/usr/bin:/bin", bin.display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("sh")
        .arg(install_sh())
        .args([
            "--no-embed",
            "--no-onboard",
            "--no-modify-path",
            "--target",
            "riscv64gc-unknown-linux-gnu",
            "--bin-dir",
        ])
        .arg(home.join(".local/bin"))
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", &home)
        .env("PATH", &path)
        .env("LJOS_CARGO_LOG", &cargo_log)
        .output()
        .unwrap();
    let text = said(&out);
    let built: Vec<&str> = text
        .lines()
        .filter(|line| line.contains("from source with cargo, which is slow"))
        .collect();
    assert!(
        built.iter().any(|line| line.contains(&format!(
            "building vissue-cli {} from source",
            pinned("vissue")
        ))),
        "{text}"
    );
    assert!(
        built
            .iter()
            .all(|line| line.starts_with("  no release archive ")),
        "{text}"
    );
    let ran = std::fs::read_to_string(&cargo_log).unwrap_or_default();
    assert_eq!(ran.lines().count(), built.len(), "{text}\n{ran}");
}

/// `--version` for a release GitHub does not have names the releases page.
#[test]
fn a_pinned_version_with_no_release_says_how_to_list_versions() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    script(&bin, "curl", FAKE_CURL);
    script(
        &bin,
        "cargo",
        "#!/bin/sh\necho ran >> \"$LJOS_CARGO_LOG\"\nexit 1\n",
    );
    let cargo_log = dir.path().join("cargo.log");
    let home = dir.path().join("home");
    let path = format!("{}:/usr/bin:/bin", bin.display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("sh")
        .arg(install_sh())
        .args([
            "--no-embed",
            "--no-onboard",
            "--no-modify-path",
            "--version",
            "9.9.9",
            "--target",
            "x86_64-unknown-linux-gnu",
            "--bin-dir",
        ])
        .arg(home.join(".local/bin"))
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", &home)
        .env("PATH", &path)
        .env("LJOS_FAKE_MODE", "missing")
        .env("LJOS_FAKE_TAG", "missing")
        .env("LJOS_CARGO_LOG", &cargo_log)
        .output()
        .unwrap();
    let text = said(&out);
    assert!(!out.status.success(), "{text}");
    assert!(text.contains("ljos 9.9.9 has no release"), "{text}");
    assert!(
        text.contains("https://github.com/leidarljos/ljos/releases"),
        "{text}"
    );
    assert!(text.contains("sh install.sh --version VER"), "{text}");
    assert!(
        !cargo_log.exists(),
        "a missing release started cargo:\n{text}"
    );
}

/// A git tag page can answer 200 when no GitHub release was published.
/// The releases API is the source, so that tag does not start cargo.
#[test]
fn a_bare_tag_without_a_release_does_not_start_a_source_build() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    script(&bin, "curl", FAKE_CURL);
    script(
        &bin,
        "cargo",
        "#!/bin/sh\necho ran >> \"$LJOS_CARGO_LOG\"\nexit 1\n",
    );
    let cargo_log = dir.path().join("cargo.log");
    let curl_log = dir.path().join("curl.log");
    let home = dir.path().join("home");
    let path = format!("{}:/usr/bin:/bin", bin.display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("sh")
        .arg(install_sh())
        .args([
            "--no-embed",
            "--no-onboard",
            "--no-modify-path",
            "--version",
            "9.9.8",
            "--target",
            "x86_64-unknown-linux-gnu",
            "--bin-dir",
        ])
        .arg(home.join(".local/bin"))
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", &home)
        .env("PATH", &path)
        .env("LJOS_FAKE_MODE", "missing")
        .env("LJOS_CARGO_LOG", &cargo_log)
        .env("LJOS_CURL_LOG", &curl_log)
        .output()
        .unwrap();
    let text = said(&out);
    assert!(!out.status.success(), "{text}");
    assert!(text.contains("ljos 9.9.8 has no release"), "{text}");
    assert!(!text.contains("rustc"), "{text}");
    assert!(!cargo_log.exists(), "a bare tag started cargo:\n{text}");
    let calls = read(&curl_log);
    assert!(
        calls.contains("/repos/leidarljos/ljos/releases/tags/v9.9.8"),
        "{calls}"
    );
    assert!(
        !calls.contains("github.com/leidarljos/ljos/releases/tag/v9.9.8"),
        "{calls}"
    );
}

/// The version of vissue that the release pin names has a GitHub release.
/// The script installs that archive. It does not build from source, and it
/// does not fall back to another tag. Cargo is not started.
#[test]
fn a_default_pin_installs_its_release_archive() {
    let dir = tempfile::tempdir().unwrap();
    let assets = dir.path().join("assets");
    std::fs::create_dir_all(&assets).unwrap();
    let target = "x86_64-unknown-linux-gnu";
    let [vissue, deedar, claimdag] = ["vissue", "deedar", "claimdag"].map(pinned_stem);
    let packs = [
        ("ljos-v0.42.1", &["ljos", "ljos-mcp"][..]),
        (
            "packset-v0.17.10",
            &["packset", "packsetd", "packset-mcp"][..],
        ),
        (vissue.as_str(), &["vissue", "vissue-mcp"][..]),
        (deedar.as_str(), &["deedar"][..]),
        (claimdag.as_str(), &["claimdag"][..]),
        ("ljos-policyd-v0.7.0", &["ljos-policyd"][..]),
        ("consensus-v0.10.1", &["ljos-consensus"][..]),
    ];
    for (stem, bins) in packs {
        let top = assets.join(stem);
        std::fs::create_dir_all(&top).unwrap();
        for bin in bins {
            let body = if *bin == "ljos" {
                "#!/bin/sh\nif [ \"$1\" = --version ]; then echo 'ljos 0.1.0'; exit 0; fi\nprintf '%s\\n' from-latest\nexit 0\n"
            } else {
                "#!/bin/sh\nprintf '%s\\n' from-latest\nexit 0\n"
            };
            script(&top, bin, body);
        }
        let archive = assets.join(format!("{stem}-{target}.tar.gz"));
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let packed = Command::new("tar")
            .arg("-czf")
            .arg(&archive)
            .arg("-C")
            .arg(&assets)
            .arg(stem)
            .status()
            .unwrap();
        assert!(packed.success(), "tar {stem}");
        let sum = format!("{}.sha256", archive.display());
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&sum, sha256_of(&archive)).unwrap();
    }
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    script(
        &bin,
        "curl",
        r#"#!/bin/sh
out=
url=
prev=
for a in "$@"; do
  case $prev in
    -o) out=$a ;;
  esac
  case $a in
    http://*|https://*) url=$a ;;
  esac
  prev=$a
done
repo=
case $url in
  *github.com/leidarljos/*/releases/*)
    repo=${url#*github.com/leidarljos/}
    repo=${repo%%/*}
    ;;
esac
case $url in
  */releases/latest)
    ver=0.42.1
    case $repo in
      packset) ver=0.17.10 ;;
      vissue) ver=0.25.0 ;;
      deedar) ver=0.4.0 ;;
      claimdag) ver=0.8.0 ;;
      ljos-policyd) ver=0.7.0 ;;
      consensus) ver=0.10.1 ;;
    esac
    printf '%s' "https://github.com/leidarljos/$repo/releases/tag/v$ver"
    exit 0
    ;;
  */releases/tag/v0.23.1|*/releases/tag/v0.23.1/*)
    printf '%s' 404
    exit 0
    ;;
  */releases/tag/*)
    printf '%s' 200
    exit 0
    ;;
esac
case $url in
  *vissue-v0.23.1-*)
    printf '%s' 404
    exit 0
    ;;
  *.sha256)
    base=$(basename "$url" .sha256)
    cp "$LJOS_FAKE_ASSETS/$base.sha256" "$out"
    printf '%s' 200
    exit 0
    ;;
esac
base=$(basename "$url")
cp "$LJOS_FAKE_ASSETS/$base" "$out"
printf '%s' 200
exit 0
"#,
    );
    script(&bin, "gh", "#!/bin/sh\nexit 1\n");
    script(&bin, "cosign", "#!/bin/sh\nexit 1\n");
    script(
        &bin,
        "cargo",
        "#!/bin/sh\necho ran >> \"$LJOS_CARGO_LOG\"\nexit 1\n",
    );
    let cargo_log = dir.path().join("cargo.log");
    let home = dir.path().join("home");
    let path = format!("{}:/usr/bin:/bin", bin.display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("sh")
        .arg(install_sh())
        .args([
            "--no-embed",
            "--no-onboard",
            "--no-modify-path",
            "--target",
            target,
            "--bin-dir",
        ])
        .arg(home.join(".local/bin"))
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", &home)
        .env("PATH", &path)
        .env("LJOS_FAKE_ASSETS", &assets)
        .env("LJOS_CARGO_LOG", &cargo_log)
        .output()
        .unwrap();
    let text = said(&out);
    assert!(out.status.success(), "{text}");
    assert!(
        text.contains(&format!("vissue v{}", pinned("vissue"))),
        "{text}"
    );
    assert!(!text.contains("has no release archive"), "{text}");
    assert!(!text.contains("from source"), "{text}");
    assert!(!cargo_log.exists(), "cargo was started:\n{text}");
    assert!(
        text.contains("--from-checkout"),
        "the checkout hint did not name the install that puts programs on PATH:\n{text}"
    );
    assert!(
        !text.contains("cargo build --locked --release -p ljos"),
        "{text}"
    );
    let checkout = checkout_version();
    assert!(
        text.contains(&format!(
            "This checkout is {checkout}, newer than the installed release 0.1.0. The installed release is a complete install of ljos and the sibling tools."
        )),
        "{text}"
    );
    let installed = home.join(".local/bin/vissue");
    assert!(installed.is_file(), "{text}");
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let ran = Command::new(&installed).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&ran.stdout).trim(), "from-latest");
}

fn sha256_of(path: &Path) -> String {
    let hex = |out: std::process::Output| -> Option<String> {
        if !out.status.success() {
            return None;
        }
        String::from_utf8_lossy(&out.stdout)
            .split_whitespace()
            .next()
            .map(|word| format!("{word}\n"))
    };
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    if let Some(line) = Command::new("sha256sum")
        .arg(path)
        .output()
        .ok()
        .and_then(hex)
    {
        return line;
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    return Command::new("shasum")
        .args(["-a", "256"])
        .arg(path)
        .output()
        .ok()
        .and_then(hex)
        .expect("sha256sum or shasum");
}

/// The archive name is on stdout before curl is asked for the body, and
/// the size from the headers is on that same line. A pipe stays one line
/// per archive. With no gh and no cosign, the closing line names where
/// to get each. PATH is the stand-in curl and the programs the script
/// runs, so a gh or cosign already installed on the machine is not
/// consulted.
#[test]
fn the_archive_name_is_printed_before_the_download() {
    let dir = tempfile::tempdir().unwrap();
    let target = "x86_64-unknown-linux-gnu";
    let assets = dir.path().join("assets");
    std::fs::create_dir_all(&assets).unwrap();
    let packs = [
        ("ljos-v0.42.1", &["ljos", "ljos-mcp"][..]),
        (
            "packset-v0.17.10",
            &["packset", "packsetd", "packset-mcp"][..],
        ),
        ("vissue-v0.25.0", &["vissue", "vissue-mcp"][..]),
        ("deedar-v0.4.0", &["deedar"][..]),
        ("claimdag-v0.8.0", &["claimdag"][..]),
        ("ljos-policyd-v0.7.0", &["ljos-policyd"][..]),
        ("consensus-v0.10.1", &["ljos-consensus"][..]),
    ];
    for (stem, bins) in packs {
        let top = assets.join(stem);
        std::fs::create_dir_all(&top).unwrap();
        for name in bins {
            script(&top, name, "#!/bin/sh\nexit 0\n");
        }
        let archive = assets.join(format!("{stem}-{target}.tar.gz"));
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let packed = Command::new("tar")
            .arg("-czf")
            .arg(&archive)
            .arg("-C")
            .arg(&assets)
            .arg(stem)
            .status()
            .unwrap();
        assert!(packed.success(), "tar {stem}");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(format!("{}.sha256", archive.display()), sha256_of(&archive)).unwrap();
    }
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let sys = dir.path().join("sys");
    link_tools(
        &sys,
        &[
            "sh",
            "mktemp",
            "date",
            "cp",
            "chmod",
            "mkdir",
            "rm",
            "mv",
            "cat",
            "grep",
            "sed",
            "awk",
            "find",
            "uname",
            "wc",
            "tr",
            "head",
            "cut",
            "sort",
            "dirname",
            "basename",
            "readlink",
            "tar",
            "gzip",
            "sha256sum",
            "shasum",
        ],
    );
    let order = dir.path().join("order");
    let watch = dir.path().join("stdout.txt");
    script(
        &bin,
        "curl",
        r#"#!/bin/sh
url=
head=0
out=
prev=
for a in "$@"; do
  case $prev in
    -o) out=$a ;;
  esac
  case $a in
    -*I*) head=1 ;;
    http://*|https://*) url=$a ;;
  esac
  prev=$a
done
base=$(basename "$url")
shown=$(cat "$LJOS_WATCH" 2>/dev/null || true)
if [ "$head" = 1 ]; then
  printf '%s\n' "head $base" >> "$LJOS_ORDER"
  case $shown in
    *"downloading $base"*) printf '%s\n' "head-saw-name $base" >> "$LJOS_ORDER" ;;
    *) printf '%s\n' "head-missed-name $base" >> "$LJOS_ORDER" ;;
  esac
  printf '%s\r\n%s\r\n\r\n' 'HTTP/1.1 200 OK' 'Content-Length: 4096'
  exit 0
fi
case $url in
  *.sha256)
    cp "$LJOS_FAKE_ASSETS/$base" "$out"
    printf '%s' 200
    exit 0
    ;;
esac
printf '%s\n' "get $base" >> "$LJOS_ORDER"
case $shown in
  *"downloading $base (4.0 KB)"*) printf '%s\n' "get-saw-size $base" >> "$LJOS_ORDER" ;;
  *) printf '%s\n' "get-missed-size $base" >> "$LJOS_ORDER" ;;
esac
cp "$LJOS_FAKE_ASSETS/$base" "$out"
printf '%s' 200
exit 0
"#,
    );
    let home = dir.path().join("home");
    let err = dir.path().join("stderr.txt");
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut cmd = Command::new("sh");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    cmd.arg(install_sh())
        .args([
            "--no-embed",
            "--no-onboard",
            "--no-modify-path",
            "--target",
            target,
            "--pin",
            "ljos=0.42.1",
            "--pin",
            "packset=0.17.10",
            "--pin",
            "vissue=0.25.0",
            "--pin",
            "deedar=0.4.0",
            "--pin",
            "claimdag=0.8.0",
            "--pin",
            "ljos-policyd=0.7.0",
            "--pin",
            "consensus=0.10.1",
            "--bin-dir",
        ])
        .arg(home.join(".local/bin"))
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", &home)
        .env("PATH", format!("{}:{}", bin.display(), sys.display()))
        .env("LJOS_FAKE_ASSETS", &assets)
        .env("LJOS_ORDER", &order)
        .env("LJOS_WATCH", &watch)
        .env("LC_ALL", "C")
        .env("LANG", "C")
        .stdout(std::fs::File::create(&watch).unwrap())
        .stderr(std::fs::File::create(&err).unwrap());
    let status = cmd.status().unwrap();
    let text = format!(
        "{}{}",
        std::fs::read_to_string(&watch).unwrap_or_default(),
        std::fs::read_to_string(&err).unwrap_or_default()
    );
    let log = std::fs::read_to_string(&order).unwrap_or_default();
    assert!(status.success(), "{text}\n{log}");
    let asset = format!("ljos-v0.42.1-{target}.tar.gz");
    assert!(
        log.contains(&format!("head-saw-name {asset}")),
        "the name was not printed before the size lookup:\n{log}\n{text}"
    );
    assert!(
        log.contains(&format!("get-saw-size {asset}")),
        "the sized line was not printed before the body:\n{log}\n{text}"
    );
    assert!(
        !log.contains("head-missed-name") && !log.contains("get-missed-size"),
        "{log}\n{text}"
    );
    let stdout = std::fs::read_to_string(&watch).unwrap();
    assert!(!stdout.contains('\r'), "a pipe redrew a line:\n{stdout}");
    let download_at = stdout
        .find(&format!("downloading {asset}"))
        .unwrap_or_else(|| panic!("{stdout}"));
    let done_at = stdout
        .find("  ljos v0.42.1")
        .unwrap_or_else(|| panic!("{stdout}"));
    assert!(download_at < done_at, "{stdout}");
    assert!(stdout.contains("https://cli.github.com"), "{stdout}");
    assert!(
        stdout.contains("https://docs.sigstore.dev/cosign/system_config/installation/"),
        "{stdout}"
    );
}

/// `--from-checkout` builds ljos and ljos-mcp from this tree and installs
/// the sibling tools beside them. A stand-in cargo writes the two ljos
/// binaries. The sibling archives are on disk, so nothing is downloaded.
#[test]
fn from_checkout_installs_ljos_and_the_sibling_tools() {
    let dir = tempfile::tempdir().unwrap();
    let target = "x86_64-unknown-linux-gnu";
    let assets = dir.path().join("assets");
    std::fs::create_dir_all(&assets).unwrap();
    let [vissue, deedar, claimdag] = ["vissue", "deedar", "claimdag"].map(pinned_stem);
    let packs = [
        (
            "packset-v0.18.2",
            &["packset", "packsetd", "packset-mcp"][..],
        ),
        (vissue.as_str(), &["vissue", "vissue-mcp"][..]),
        (deedar.as_str(), &["deedar"][..]),
        (claimdag.as_str(), &["claimdag"][..]),
        ("ljos-policyd-v0.7.0", &["ljos-policyd"][..]),
        ("consensus-v0.10.1", &["ljos-consensus"][..]),
    ];
    for (stem, bins) in packs {
        let top = assets.join(stem);
        std::fs::create_dir_all(&top).unwrap();
        for name in bins {
            script(&top, name, "#!/bin/sh\nexit 0\n");
        }
        let archive = assets.join(format!("{stem}-{target}.tar.gz"));
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let packed = Command::new("tar")
            .arg("-czf")
            .arg(&archive)
            .arg("-C")
            .arg(&assets)
            .arg(stem)
            .status()
            .unwrap();
        assert!(packed.success(), "tar {stem}");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(format!("{}.sha256", archive.display()), sha256_of(&archive)).unwrap();
    }
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let sys = dir.path().join("sys");
    link_tools(
        &sys,
        &[
            "sh",
            "mktemp",
            "mkfifo",
            "date",
            "cp",
            "chmod",
            "mkdir",
            "rm",
            "mv",
            "cat",
            "grep",
            "sed",
            "awk",
            "find",
            "uname",
            "wc",
            "tr",
            "head",
            "cut",
            "sort",
            "dirname",
            "basename",
            "readlink",
            "tar",
            "gzip",
            "sha256sum",
        ],
    );
    let cargo_log = dir.path().join("cargo.log");
    script(&bin, "rustc", "#!/bin/sh\nprintf '%s\\n' 'rustc 1.89.0'\n");
    script(
        &bin,
        "cargo",
        r#"#!/bin/sh
printf '%s\n' "$*" >> "$LJOS_CARGO_LOG"
root=
prev=
for a in "$@"; do
  case $prev in
    --root) root=$a ;;
  esac
  prev=$a
done
mkdir -p "$root/bin"
printf '%s\n' "  Installing $root/bin/ljos" >&2
printf '%s\n' '   Installed package `ljos v9.9.9` (executables `ljos`, `ljos-mcp`)' >&2
printf '%s\n' '   Compiling visible v1.0.0' >&2
printf '%s\n' '#!/bin/sh' 'if [ "$1" = --version ]; then echo "ljos 9.9.9"; exit 0; fi' 'echo from-checkout' 'exit 0' > "$root/bin/ljos"
printf '%s\n' '#!/bin/sh' 'exit 0' > "$root/bin/ljos-mcp"
chmod 755 "$root/bin/ljos" "$root/bin/ljos-mcp"
exit 0
"#,
    );
    let home = dir.path().join("home");
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("sh")
        .arg(install_sh())
        .args([
            "--from-checkout",
            "--no-embed",
            "--no-onboard",
            "--no-modify-path",
            "--target",
            target,
            "--asset-dir",
        ])
        .arg(&assets)
        .args([
            "--pin",
            "packset=0.18.2",
            "--pin",
            "ljos-policyd=0.7.0",
            "--pin",
            "consensus=0.10.1",
            "--bin-dir",
        ])
        .arg(home.join(".local/bin"))
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", &home)
        .env("PATH", format!("{}:{}", bin.display(), sys.display()))
        .env("LJOS_CARGO_LOG", &cargo_log)
        .output()
        .unwrap();
    let text = said(&out);
    assert!(out.status.success(), "{text}");
    let log = std::fs::read_to_string(&cargo_log).unwrap_or_default();
    assert!(
        log.contains("--path") && log.contains("crates/ljos-cli"),
        "cargo was not pointed at this checkout:\n{log}\n{text}"
    );
    assert!(
        !text.contains("cargo build --locked --release -p ljos"),
        "{text}"
    );
    assert!(!text.contains("Installing /"), "{text}");
    assert!(!text.contains("Installed package"), "{text}");
    assert!(text.contains("Compiling visible v1.0.0"), "{text}");
    assert!(!text.contains("not this checkout"), "{text}");
    for name in PROGRAMS {
        assert!(
            home.join(".local/bin").join(name).is_file(),
            "{name} was not installed:\n{text}"
        );
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let ran = Command::new(home.join(".local/bin/ljos")).output().unwrap();
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout).trim(),
        "from-checkout",
        "{text}"
    );
    let expected_path = path_line(&home);
    assert!(text.contains(&expected_path), "{text}");
    assert!(
        text.contains(&format!(
            "Next:\n  bash, zsh, dash: {expected_path} && ljos onboard"
        )),
        "{text}"
    );
    assert!(!text.contains("&& ljos doctor"), "{text}");
}

/// A signed-in `gh attestation verify` that answers HTTP 404 means the
/// release published no attestation. That is not a signature that failed.
#[test]
fn a_missing_attestation_is_not_a_failed_check() {
    let dir = tempfile::tempdir().unwrap();
    let assets = dir.path().join("assets");
    std::fs::create_dir_all(&assets).unwrap();
    let target = "x86_64-unknown-linux-gnu";
    let [vissue, deedar, claimdag] = ["vissue", "deedar", "claimdag"].map(pinned_stem);
    let packs = [
        ("ljos-v0.42.1", &["ljos", "ljos-mcp"][..]),
        (
            "packset-v0.17.10",
            &["packset", "packsetd", "packset-mcp"][..],
        ),
        (vissue.as_str(), &["vissue", "vissue-mcp"][..]),
        (deedar.as_str(), &["deedar"][..]),
        (claimdag.as_str(), &["claimdag"][..]),
        ("ljos-policyd-v0.7.0", &["ljos-policyd"][..]),
        ("consensus-v0.10.1", &["ljos-consensus"][..]),
    ];
    for (stem, bins) in packs {
        let top = assets.join(stem);
        std::fs::create_dir_all(&top).unwrap();
        for bin in bins {
            script(&top, bin, "#!/bin/sh\nexit 0\n");
        }
        let archive = assets.join(format!("{stem}-{target}.tar.gz"));
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let packed = Command::new("tar")
            .arg("-czf")
            .arg(&archive)
            .arg("-C")
            .arg(&assets)
            .arg(stem)
            .status()
            .unwrap();
        assert!(packed.success(), "tar {stem}");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(format!("{}.sha256", archive.display()), sha256_of(&archive)).unwrap();
    }
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    script(
        &bin,
        "curl",
        r#"#!/bin/sh
out=
url=
prev=
for a in "$@"; do
  case $prev in
    -o) out=$a ;;
  esac
  case $a in
    http://*|https://*) url=$a ;;
  esac
  prev=$a
done
repo=
case $url in
  *github.com/leidarljos/*/releases/*)
    repo=${url#*github.com/leidarljos/}
    repo=${repo%%/*}
    ;;
esac
case $url in
  */releases/latest)
    ver=0.42.1
    case $repo in
      packset) ver=0.17.10 ;;
      vissue) ver=0.25.0 ;;
      deedar) ver=0.4.0 ;;
      claimdag) ver=0.8.0 ;;
      ljos-policyd) ver=0.7.0 ;;
      consensus) ver=0.10.1 ;;
    esac
    printf '%s' "https://github.com/leidarljos/$repo/releases/tag/v$ver"
    exit 0
    ;;
  */releases/tag/*)
    printf '%s' 200
    exit 0
    ;;
esac
case $url in
  *.sha256)
    base=$(basename "$url" .sha256)
    cp "$LJOS_FAKE_ASSETS/$base.sha256" "$out"
    printf '%s' 200
    exit 0
    ;;
esac
base=$(basename "$url")
cp "$LJOS_FAKE_ASSETS/$base" "$out"
printf '%s' 200
exit 0
"#,
    );
    script(
        &bin,
        "gh",
        r#"#!/bin/sh
if [ "$1" = attestation ] && [ "$2" = --help ]; then
  exit 0
fi
if [ "$1" = auth ]; then
  exit 0
fi
if [ "$1" = attestation ]; then
  echo 'Error: HTTP 404: Not Found (https://api.github.com/repos/leidarljos/deedar/attestations/sha256:abc)' >&2
  exit 1
fi
exit 1
"#,
    );
    let home = dir.path().join("home");
    let path = format!("{}:/usr/bin:/bin", bin.display());
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("sh")
        .arg(install_sh())
        .args([
            "--no-embed",
            "--no-onboard",
            "--no-modify-path",
            "--target",
            target,
            "--bin-dir",
        ])
        .arg(home.join(".local/bin"))
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("HOME", &home)
        .env("PATH", &path)
        .env("LJOS_FAKE_ASSETS", &assets)
        .output()
        .unwrap();
    let text = said(&out);
    assert!(out.status.success(), "{text}");
    assert!(
        text.contains("not published"),
        "a 404 was not counted as unpublished:\n{text}"
    );
    assert!(
        text.contains("No build attestation was published for"),
        "{text}"
    );
    assert!(
        text.contains(&format!(
            "{}-x86_64-unknown-linux-gnu.tar.gz",
            pinned_stem("deedar")
        )),
        "{text}"
    );
    assert!(
        !text.contains("does not verify"),
        "a missing attestation was called a failed check:\n{text}"
    );
    assert!(!text.contains("failed (see the warnings"), "{text}");
}

#[test]
fn install_sh_passes_shellcheck() {
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new("shellcheck")
        .args(["-s", "sh"])
        .arg(install_sh())
        .output()
        .expect("shellcheck");
    let text = said(&out);
    assert!(out.status.success(), "{text}");
}
