//! `ljos file` with no `--parent` says where the ticket went.
//! A hold is the parent, and stderr names it. With no hold and no `-p`,
//! the project is the `prefix=` line of `vissue identity`. With no prefix
//! either, the ticket goes in Software. Nothing is asked.

ljos_test_boot::harness!();
use std::process::Command;

struct Seat {
    dir: tempfile::TempDir,
}

impl Seat {
    fn new(identity: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("calls.log");
        let stub = dir.path().join("vissue");
        ljos_cli::install_executable(
            &stub,
            format!(
                "#!/bin/sh\necho \"vissue $*\" >> '{log}'\ncase \"$1\" in\n  identity) printf '%s\\n' {identity} ;;\n  create) echo ljos-new1 ;;\nesac\nexit 0\n",
                log = log.display(),
                identity = identity,
            ),
        )
        .unwrap();
        let home = dir.path().join("home");
        std::fs::create_dir_all(home.join("run")).unwrap();
        Self { dir }
    }

    /// A hold record this command's parent process matches: the seat is
    /// `rohit` and the pid is this test, which is the parent of `ljos`.
    fn hold(&self, issue: &str) {
        let comm = std::fs::read_to_string("/proc/self/comm").unwrap();
        let runtime = self.dir.path().join("home/run/ljos");
        std::fs::create_dir_all(&runtime).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            runtime.join("hold-rohit"),
            format!(
                "rohit\nrohit\n{}\n{}\n2026-11-03T00:00:00Z\n{issue}\n-\n",
                std::process::id(),
                comm.trim()
            ),
        )
        .unwrap();
    }

    fn file(&self, args: &[&str]) -> std::process::Output {
        self.file_in(self.dir.path(), args, &[])
    }

    fn file_in(
        &self,
        cwd: &std::path::Path,
        args: &[&str],
        extra_env: &[(&str, &str)],
    ) -> std::process::Output {
        let mut argv = vec!["file"];
        argv.extend_from_slice(args);
        self.ljos(cwd, &argv, extra_env)
    }

    fn ljos(
        &self,
        cwd: &std::path::Path,
        args: &[&str],
        extra_env: &[(&str, &str)],
    ) -> std::process::Output {
        let home = self.dir.path().join("home");
        let path = format!(
            "{}:{}",
            self.dir.path().display(),
            std::env::var("PATH").unwrap_or_default()
        );
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ljos"));
        cmd.args(args)
            .env_clear()
            .env("PATH", &path)
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_STATE_HOME", home.join(".state"))
            .env("XDG_RUNTIME_DIR", home.join("run"))
            .env("LJOS_SEAT", "rohit")
            .env("LJOS_HOLD", "rohit")
            .env("LJOS_TRACKER_GIT", "off")
            .env("PACKSET_URL", "off")
            .current_dir(cwd);
        for (k, v) in extra_env {
            cmd.env(k, v);
        }
        cmd.output().unwrap()
    }

    /// The stub's `create` prints `text` instead of the id alone.
    fn stub_prints(&self, text: &str) {
        let out = self.dir.path().join("create-out.txt");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&out, text).unwrap();
        let log = self.dir.path().join("calls.log");
        let stub = self.dir.path().join("vissue");
        let script = format!(
            "#!/bin/sh\necho \"vissue $*\" >> '{log}'\n",
            log = log.display()
        );
        let script =
            format!("{script}case \"$1\" in\n  identity) printf '%s\\n' 'vissue test' ;;\n");
        let script = format!(
            "{script}  create) cat '{out}' ;;\nesac\nexit 0\n",
            out = out.display()
        );
        ljos_cli::install_executable(&stub, script).unwrap();
    }

    /// `create` writes `prefix = "Other"` into `$VISSUE_ROOT/vissue.toml`,
    /// then prints the id.
    fn stub_changes_prefix(&self) {
        let log = self.dir.path().join("calls.log");
        let stub = self.dir.path().join("vissue");
        let script = format!(
            "#!/bin/sh\necho \"vissue $*\" >> '{log}'\n",
            log = log.display()
        );
        let script =
            format!("{script}case \"$1\" in\n  identity) printf '%s\\n' 'vissue test' ;;\n");
        let script = format!("{script}  create)\n    printf '%s\\n' 'prefix = \"Other\"' \\\n");
        let script = format!("{script}      > \"$VISSUE_ROOT/vissue.toml\"\n");
        let script = format!("{script}    printf '%s\\n' ljos-new1 ;;\nesac\nexit 0\n");
        ljos_cli::install_executable(&stub, script).unwrap();
    }

    fn creates(&self) -> Vec<String> {
        std::fs::read_to_string(self.dir.path().join("calls.log"))
            .unwrap()
            .lines()
            .filter(|line| line.starts_with("vissue create"))
            .map(str::to_string)
            .collect()
    }
}

#[test]
fn a_held_issue_is_named_when_the_file_lands_under_it() {
    let seat = Seat::new("'vissue test'");
    seat.hold("eb-stack-hqqx");
    let out = seat.file(&["a tool bug"]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    let creates = seat.creates();
    assert_eq!(creates.len(), 1, "{creates:?}");
    assert!(
        creates[0].starts_with("vissue create -p eb-stack --parent=eb-stack-hqqx"),
        "{creates:?}"
    );
    assert!(err.contains("eb-stack-hqqx"), "{err}");
    assert!(err.contains("--top -p"), "{err}");
}

#[test]
fn file_prints_only_the_id_on_stdout() {
    let seat = Seat::new("'vissue test'");
    seat.hold("eb-stack-hqqx");
    let out = seat.file(&["a tool bug"]);
    let said = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}{err}");
    assert_eq!(said, "ljos-new1\n", "{said:?}");
    assert_eq!(said.lines().count(), 1, "{said:?}");
    assert!(err.contains("eb-stack-hqqx"), "{err}");
}

#[test]
fn porcelain_file_under_a_hold_prints_only_the_id() {
    let seat = Seat::new("'vissue test'");
    seat.hold("eb-stack-hqqx");
    let out = seat.file(&["a tool bug", "--porcelain"]);
    let said = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}{err}");
    assert_eq!(said, "ljos-new1\n", "{said:?}");
    assert!(err.contains("eb-stack-hqqx"), "{err}");
    assert!(err.contains("--top -p"), "{err}");
}

/// A `vissue identity` prefix alone does not pick a project.
#[test]
fn a_prefix_outside_a_checkout_names_p() {
    let seat = Seat::new("'vissue test' 'root=/tmp/tracker' 'prefix=ljos'");
    let out = seat.file(&["x"]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(err.contains("name one with -p NAME"), "{err}");
    assert!(seat.creates().is_empty(), "{:?}", seat.creates());
}

#[test]
fn a_checkout_with_no_prefix_names_p() {
    let seat = Seat::new("'vissue test' 'root=/tmp/tracker'");
    let out = seat.file(&["x"]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(err.contains("name one with -p NAME"), "{err}");
    assert!(seat.creates().is_empty(), "{:?}", seat.creates());
}

#[test]
fn a_scratch_checkout_without_a_project_names_p() {
    let seat = Seat::new("'vissue test'");
    let checkout = seat.dir.path().join("obchk");
    std::fs::create_dir_all(&checkout).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let init = Command::new("git")
        .arg("init")
        .arg("-q")
        .current_dir(&checkout)
        .output()
        .unwrap();
    assert!(init.status.success(), "{init:?}");
    let out = seat.file_in(&checkout, &["x"], &[]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(err.contains("name one with -p NAME"), "{err}");
    assert!(seat.creates().is_empty(), "{:?}", seat.creates());
}

fn fresh_checkout(seat: &Seat) -> std::path::PathBuf {
    let checkout = seat.dir.path().join("obchk");
    std::fs::create_dir_all(&checkout).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let init = Command::new("git")
        .arg("init")
        .arg("-q")
        .current_dir(&checkout)
        .output()
        .unwrap();
    assert!(init.status.success(), "{init:?}");
    checkout
}

fn assert_filed_in(out: &std::process::Output, seat: &Seat, project: &str) {
    let said = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}{err}");
    assert_eq!(said, "ljos-new1\n", "{said:?}");
    let lines: Vec<&str> = err
        .lines()
        .filter(|line| line.starts_with("project:"))
        .collect();
    let want = format!("project: {project}");
    assert_eq!(lines, vec![want.as_str()], "{err}");
    let creates = seat.creates();
    assert_eq!(creates.len(), 1, "{creates:?}");
    assert!(
        creates[0].starts_with(&format!("vissue create -p {project} ")),
        "{creates:?}"
    );
}

#[test]
fn ljos_project_software_prefix_prints_the_filed_project() {
    let seat = Seat::new("'vissue test'");
    let checkout = fresh_checkout(&seat);
    let out = seat.file_in(&checkout, &["t"], &[("LJOS_PROJECT", "Software/seatproj")]);
    assert_filed_in(&out, &seat, "seatproj");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!err.contains("Software/seatproj"), "{err}");
}

#[test]
fn a_prefix_change_during_create_prints_the_filed_project() {
    let seat = Seat::new("'vissue test'");
    seat.stub_changes_prefix();
    let checkout = fresh_checkout(&seat);
    let root = seat.dir.path().join("empty-tracker");
    std::fs::create_dir_all(&root).unwrap();
    let out = seat.file_in(
        &checkout,
        &["t"],
        &[
            ("LJOS_PROJECT", "Software/seatproj"),
            ("VISSUE_ROOT", root.to_str().unwrap()),
        ],
    );
    let said = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}{err}");
    assert_eq!(said, "ljos-new1\n", "{said:?}");
    assert_filed_in(&out, &seat, "seatproj");
    let written = std::fs::read_to_string(root.join("vissue.toml")).unwrap_or_default();
    assert_eq!(written, "prefix = \"Other\"\n", "{written:?}");
}

#[test]
fn ljos_project_trailing_slash_prints_the_filed_project() {
    let seat = Seat::new("'vissue test'");
    let checkout = fresh_checkout(&seat);
    let out = seat.file_in(&checkout, &["t"], &[("LJOS_PROJECT", "seatproj/")]);
    assert_filed_in(&out, &seat, "seatproj");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!err.contains("project: seatproj/"), "{err}");
}

#[test]
fn dash_p_software_prefix_prints_the_filed_project() {
    let seat = Seat::new("'vissue test'");
    let checkout = fresh_checkout(&seat);
    let out = seat.file_in(&checkout, &["t", "-p", "Software/seatproj"], &[]);
    assert_filed_in(&out, &seat, "seatproj");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!err.contains("Software/seatproj"), "{err}");
}

#[test]
fn dash_p_trailing_slash_prints_the_filed_project() {
    let seat = Seat::new("'vissue test'");
    let checkout = fresh_checkout(&seat);
    let out = seat.file_in(&checkout, &["t", "-p", "seatproj/"], &[]);
    assert_filed_in(&out, &seat, "seatproj");
}

#[test]
fn dash_p_seatproj_prints_that_project() {
    let seat = Seat::new("'vissue test'");
    let checkout = fresh_checkout(&seat);
    let out = seat.file_in(&checkout, &["t", "-p", "seatproj"], &[]);
    assert_filed_in(&out, &seat, "seatproj");
}

#[test]
fn a_mixed_case_project_keeps_its_case() {
    let seat = Seat::new("'vissue test'");
    let checkout = fresh_checkout(&seat);
    let out = seat.file_in(&checkout, &["t"], &[("LJOS_PROJECT", "SeatProj")]);
    assert_filed_in(&out, &seat, "SeatProj");
}

#[test]
fn a_slashed_name_keeps_its_one_line_refusal() {
    let seat = Seat::new("'vissue test'");
    let checkout = fresh_checkout(&seat);
    let want = "project: pass -p bar, not -p foo/bar\n";
    for args in [vec!["t"], vec!["t", "-p", "foo/bar"]] {
        let extra: &[(&str, &str)] = if args.len() == 1 {
            &[("LJOS_PROJECT", "foo/bar")]
        } else {
            &[]
        };
        let out = seat.file_in(&checkout, &args, extra);
        let err = String::from_utf8_lossy(&out.stderr);
        let said = String::from_utf8_lossy(&out.stdout);
        assert_eq!(out.status.code(), Some(1), "{args:?} {err}");
        assert!(said.is_empty(), "{args:?} {said:?}");
        assert_eq!(err, want, "{args:?}");
    }
    assert!(seat.creates().is_empty(), "{:?}", seat.creates());
}

#[test]
fn a_dot_project_keeps_its_one_line_refusal() {
    let seat = Seat::new("'vissue test'");
    let checkout = fresh_checkout(&seat);
    let out = seat.file_in(&checkout, &["t", "-p", "."], &[]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(out.stdout.is_empty(), "{:?}", out.stdout);
    assert_eq!(err, "project: pass -p NAME, not -p .\n");
    assert!(seat.creates().is_empty(), "{:?}", seat.creates());
}

#[test]
fn a_dotdot_project_keeps_its_one_line_refusal() {
    let seat = Seat::new("'vissue test'");
    let checkout = fresh_checkout(&seat);
    let out = seat.file_in(&checkout, &["t", "-p", ".."], &[]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(out.stdout.is_empty(), "{:?}", out.stdout);
    assert_eq!(err, "project: pass -p NAME, not -p ..\n");
    assert!(seat.creates().is_empty(), "{:?}", seat.creates());
}

#[test]
fn a_tracker_project_line_is_left_alone() {
    let seat = Seat::new("'vissue test'");
    seat.stub_prints("project: from-tracker\nljos-new1\n");
    let checkout = fresh_checkout(&seat);
    let out = seat.file_in(&checkout, &["t"], &[("LJOS_PROJECT", "Software/seatproj")]);
    let err = String::from_utf8_lossy(&out.stderr);
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{said}{err}");
    assert_eq!(said, "ljos-new1\n", "{said:?}");
    let lines: Vec<&str> = err
        .lines()
        .filter(|line| line.starts_with("project:"))
        .collect();
    assert_eq!(lines, vec!["project: from-tracker"], "{err}");
    assert!(!err.contains("Software/seatproj"), "{err}");
    let creates = seat.creates();
    assert_eq!(creates.len(), 1, "{creates:?}");
    assert!(
        creates[0].starts_with("vissue create -p seatproj "),
        "{creates:?}"
    );
}

#[test]
fn json_for_a_plain_project_names_that_project() {
    let seat = Seat::new("'vissue test'");
    let checkout = fresh_checkout(&seat);
    let out = seat.file_in(&checkout, &["t", "-p", "seatproj", "--json"], &[]);
    let said = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}{err}");
    assert!(err.is_empty(), "{err}");
    assert!(said.contains("\"id\": \"ljos-new1\""), "{said}");
    assert!(said.contains("project: seatproj"), "{said}");
    assert!(!said.contains("Software/"), "{said}");
}

#[test]
fn json_names_the_filed_project_when_the_env_has_a_prefix() {
    let seat = Seat::new("'vissue test'");
    let checkout = fresh_checkout(&seat);
    let out = seat.file_in(
        &checkout,
        &["t", "--json"],
        &[("LJOS_PROJECT", "Software/seatproj")],
    );
    let said = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}{err}");
    let project_lines: Vec<&str> = err
        .lines()
        .filter(|line| line.starts_with("project:"))
        .collect();
    assert!(project_lines.is_empty(), "{err}");
    assert!(!err.contains("Software/seatproj"), "{err}");
    assert!(said.contains("\"id\": \"ljos-new1\""), "{said}");
    assert!(said.contains("project: seatproj"), "{said}");
    assert!(!said.contains("Software/seatproj"), "{said}");
    let creates = seat.creates();
    assert!(
        creates[0].starts_with("vissue create -p seatproj "),
        "{creates:?}"
    );
}

fn decision(seat: &Seat, project: Option<&str>) -> std::process::Output {
    let prompt = seat.dir.path().join("prompt.txt");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&prompt, "Should the seat file this?\n").unwrap();
    let log = seat.dir.path().join("panel.log");
    let prompt = prompt.to_str().unwrap();
    let log = log.to_str().unwrap();
    let args = ["open-panel", "--prompt-file", prompt, "--log", log];
    match project {
        Some(project) => seat.ljos(seat.dir.path(), &args, &[("LJOS_PROJECT", project)]),
        None => seat.ljos(seat.dir.path(), &args, &[]),
    }
}

#[test]
fn a_blank_ljos_project_files_no_decision() {
    let seat = Seat::new("'vissue test'");
    let out = decision(&seat, Some("  "));
    let err = String::from_utf8_lossy(&out.stderr);
    let said = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(said.is_empty(), "{said:?}");
    assert_eq!(
        err,
        "no held issue and LJOS_PROJECT is unset, so no decision was filed\n"
    );
    assert!(seat.creates().is_empty(), "{:?}", seat.creates());
}

#[test]
fn an_unset_ljos_project_files_no_decision() {
    let seat = Seat::new("'vissue test'");
    let out = decision(&seat, None);
    let err = String::from_utf8_lossy(&out.stderr);
    let said = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(said.is_empty(), "{said:?}");
    assert_eq!(
        err,
        "no held issue and LJOS_PROJECT is unset, so no decision was filed\n"
    );
    assert!(seat.creates().is_empty(), "{:?}", seat.creates());
}

#[test]
fn a_scratch_checkout_uses_ljos_project_when_set() {
    let seat = Seat::new("'vissue test'");
    let checkout = seat.dir.path().join("obchk");
    std::fs::create_dir_all(&checkout).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let init = Command::new("git")
        .arg("init")
        .arg("-q")
        .current_dir(&checkout)
        .output()
        .unwrap();
    assert!(init.status.success(), "{init:?}");
    let out = seat.file_in(&checkout, &["x"], &[("LJOS_PROJECT", "seatproj")]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    let creates = seat.creates();
    assert_eq!(creates.len(), 1, "{creates:?}");
    assert!(
        creates[0].starts_with("vissue create -p seatproj "),
        "{creates:?}"
    );
}
