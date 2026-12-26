//! `ljos completions` and `ljos` with no arguments.

#![allow(
    clippy::disallowed_macros,
    reason = "a test writes its notes to the test harness, not to a person"
)]

ljos_test_boot::harness!();

use std::collections::BTreeSet;
use std::path::Path;
use std::process::{Command, Output, Stdio};

fn run(root: &Path, args: &[&str]) -> Output {
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    return Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(args)
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", root)
        .env("XDG_DATA_HOME", root.join("data"))
        .env("XDG_CONFIG_HOME", root.join("config"))
        .env("XDG_STATE_HOME", root.join("state"))
        .env("XDG_RUNTIME_DIR", root)
        .env("VISSUE_ROOT", root.join("tracker"))
        .env("LJOS_OFF", "1")
        .env("LJOS_HOOKD", "off")
        .stdin(Stdio::null())
        .output()
        .unwrap_or_else(|err| panic!("ljos {}: {err}", args.join(" ")));
}

fn text(out: &Output) -> String {
    format!(
        "status {}\n{}{}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn has_name(body: &str, name: &str) -> bool {
    body.match_indices(name).any(|(at, _)| {
        let before = body[..at]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_ascii_alphanumeric());
        let after = body[at + name.len()..]
            .chars()
            .next()
            .is_none_or(|c| !c.is_ascii_alphanumeric());
        before && after
    })
}

fn root_names(help: &str) -> Vec<String> {
    help.lines()
        .filter_map(|line| {
            let rest = line.strip_prefix("  ")?;
            if rest.starts_with('-') || rest.starts_with(' ') {
                return None;
            }
            rest.split_whitespace().next().map(str::to_string)
        })
        .collect()
}

fn subcommands(help: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut in_commands = false;
    for line in help.lines() {
        if line == "Commands:" {
            in_commands = true;
            continue;
        }
        if !in_commands {
            continue;
        }
        if line.is_empty() || (!line.starts_with(' ') && line.ends_with(':')) {
            break;
        }
        let Some(rest) = line.strip_prefix("  ") else {
            continue;
        };
        if rest.starts_with(' ') || rest.starts_with('-') {
            continue;
        }
        let Some(name) = rest.split_whitespace().next() else {
            continue;
        };
        if name == "help" {
            continue;
        }
        names.push(name.to_string());
    }
    names
}

fn command_names(root: &Path) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let listed = run(root, &["help", "--all"]);
    assert!(listed.status.success(), "{}", text(&listed));
    let mut pending: Vec<Vec<String>> = root_names(&String::from_utf8_lossy(&listed.stdout))
        .into_iter()
        .map(|name| vec![name])
        .collect();
    while let Some(prefix) = pending.pop() {
        let name = prefix.last().expect("path").clone();
        names.insert(name);
        let mut args: Vec<&str> = prefix.iter().map(String::as_str).collect();
        args.push("--help");
        let help = run(root, &args);
        assert!(help.status.success(), "{}", text(&help));
        let body = String::from_utf8_lossy(&help.stdout);
        assert!(
            body.contains("Example:"),
            "`ljos {} --help` has no example line\n{body}",
            prefix.join(" ")
        );
        for child in subcommands(&body) {
            let mut next = prefix.clone();
            next.push(child);
            pending.push(next);
        }
    }
    names
}

#[test]
fn bare_ljos_prints_the_first_commands() {
    let dir = tempfile::tempdir().unwrap();
    let out = run(dir.path(), &[]);
    let body = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{}", text(&out));
    for line in [
        "Memory, a work tracker and a command guard for coding runners.",
        "No seat is set. Reads use every seat, so run `export LJOS_SEAT=NAME`.",
        ljos_cli::RELEASE_INSTALL_COMMAND,
        "ljos doctor",
        "ljos remember TEXT",
        "ljos search QUERY",
        "The docs are at https://leidarljos.github.io/ljos/reference-commands.html.",
    ] {
        assert!(body.contains(line), "missing {line}\n{body}");
    }
    assert!(
        !body.contains("ljos recall"),
        "bare ljos listed recall\n{body}"
    );
    assert!(
        !body.contains("Usage:") && !body.contains("Start:"),
        "bare ljos printed the command list\n{body}"
    );
}

#[test]
fn each_shell_script_names_every_subcommand() {
    let dir = tempfile::tempdir().unwrap();
    let names = command_names(dir.path());
    assert!(names.contains("completions"), "{names:?}");
    assert!(names.contains("remember"), "{names:?}");
    assert!(names.len() > 40, "{names:?}");
    for shell in ["bash", "zsh", "fish", "powershell", "elvish"] {
        let out = run(dir.path(), &["completions", shell]);
        assert!(out.status.success(), "{shell}: {}", text(&out));
        let body = String::from_utf8_lossy(&out.stdout);
        assert!(
            body.contains("completions --candidates"),
            "{shell} does not ask for seat or ticket names\n{body}"
        );
        if shell == "powershell" {
            let names_at = body.find("completions --candidates").unwrap();
            let filter_at = body
                .find("$completions.Where")
                .expect("powershell script has no completion filter");
            assert!(
                names_at < filter_at,
                "powershell asks for seat names outside the completer"
            );
        }
        for name in &names {
            assert!(
                has_name(&body, name),
                "{shell} completion script has no subcommand {name}"
            );
        }
    }
}

/// `bash -n`, `zsh -n` and `fish --no-execute` parse the script. A shell
/// that is not installed is skipped. PowerShell and Elvish are generated
/// with the others; those two have no syntax check here.
#[test]
fn each_completion_script_parses() {
    let dir = tempfile::tempdir().unwrap();
    let shells = [
        ("bash", &["-n"][..]),
        ("zsh", &["-n"][..]),
        ("fish", &["--no-execute"][..]),
    ];
    for (shell, flags) in shells {
        let out = run(dir.path(), &["completions", shell]);
        assert!(out.status.success(), "{shell}: {}", text(&out));
        assert!(!out.stdout.is_empty(), "{shell} printed no script");
        let path = dir.path().join(format!("ljos-{shell}"));
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&path, &out.stdout).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let parsed = Command::new(shell)
            .args(flags)
            .arg(&path)
            .stdin(Stdio::null())
            .output();
        let parsed = match parsed {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                eprintln!("skip: {shell} is not installed");
                continue;
            }
            Err(err) => panic!("{shell}: {err}"),
            Ok(parsed) => parsed,
        };
        assert!(
            parsed.status.success(),
            "{shell} rejected the completion script\n{}",
            text(&parsed)
        );
    }
}

/// `status` is a visible alias of `doctor`. A hidden alias still runs, but
/// the shells would no longer offer it.
#[test]
fn each_shell_script_offers_status_as_the_doctor() {
    let dir = tempfile::tempdir().unwrap();
    let doctor = "'Check that ljos is ready, and print the rows that need action'";
    let shells = [
        ("bash", "ljos,status)".to_string()),
        (
            "zsh",
            "'status:Check that ljos is ready, and print the rows that need action'".to_string(),
        ),
        ("fish", format!("-f -a \"status\" -d {doctor}")),
        (
            "powershell",
            format!("[CompletionResult]::new('status', 'status', [CompletionResultType]::ParameterValue, {doctor})"),
        ),
        ("elvish", format!("cand status {doctor}")),
    ];
    for (shell, line) in shells {
        let out = run(dir.path(), &["completions", shell]);
        assert!(out.status.success(), "{shell}: {}", text(&out));
        let body = String::from_utf8_lossy(&out.stdout);
        assert!(
            body.contains(&line),
            "{shell} completion script does not offer status as doctor: {line}"
        );
    }
}

#[test]
fn seat_and_ticket_completion_reads_a_small_tracker() {
    let dir = tempfile::tempdir().unwrap();
    let tracker = dir.path().join("tracker");
    let project = tracker.join("Software/demo");
    std::fs::create_dir_all(&project).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), "[seats.alice]\n[seats.bob]\n").unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        project.join("issues.org"),
        "\
* TODO [#C] Pick a codec
:PROPERTIES:
:ID:         demo-2f5j
:END:
* DONE [#B] Old
:PROPERTIES:
:ID:         demo-old1
:END:
* STARTED Live
:PROPERTIES:
:ID:         demo-live
:END:
",
    )
    .unwrap();

    let seats = run(dir.path(), &["completions", "--candidates", "seats"]);
    assert!(seats.status.success(), "{}", text(&seats));
    assert_eq!(
        String::from_utf8_lossy(&seats.stdout),
        "alice\nbob\n",
        "{}",
        text(&seats)
    );
    let tickets = run(dir.path(), &["completions", "--candidates", "tickets"]);
    assert!(tickets.status.success(), "{}", text(&tickets));
    assert_eq!(
        String::from_utf8_lossy(&tickets.stdout),
        "demo-2f5j\ndemo-live\n",
        "{}",
        text(&tickets)
    );
}

#[test]
fn a_large_tracker_completes_no_seats_or_tickets() {
    let dir = tempfile::tempdir().unwrap();
    let tracker = dir.path().join("tracker");
    std::fs::create_dir_all(&tracker).unwrap();
    let mut roster = String::from("[seats.alice]\n");
    roster.push_str(&"# .\n".repeat(100_000));
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(tracker.join("vissue.toml"), roster).unwrap();
    for n in 0..50 {
        let project = tracker.join(format!("Software/p{n:02}"));
        std::fs::create_dir_all(&project).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            project.join("issues.org"),
            format!("* TODO [#C] Item\n:PROPERTIES:\n:ID:         p{n:02}-aa\n:END:\n"),
        )
        .unwrap();
    }
    let seats = run(dir.path(), &["completions", "--candidates", "seats"]);
    assert!(seats.status.success(), "{}", text(&seats));
    assert!(
        seats.stdout.is_empty(),
        "a large roster was completed:\n{}",
        text(&seats)
    );
    let tickets = run(dir.path(), &["completions", "--candidates", "tickets"]);
    assert!(tickets.status.success(), "{}", text(&tickets));
    assert!(
        tickets.stdout.is_empty(),
        "a wide tracker was completed:\n{}",
        text(&tickets)
    );
}
