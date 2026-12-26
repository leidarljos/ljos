//! `ljos file` with no `--parent` says where the ticket went.
//! A hold is the parent, and stderr names it. With no hold and no `-p`,
//! the `prefix=` line of `vissue identity` is not a project: the command
//! exits 1 and names `-p NAME`. Nothing is asked.

ljos_test_boot::harness!();
use std::process::Command;

/// `vissue create` when one planted directory differs only in case.
/// The id uses that directory's spelling. There is no `project:` line.
/// A name with no such directory still prints `ljos-new1`.
const CREATE_FOLD: &str = r#"  create)
    proj=
    prev=
    for arg in "$@"; do
      if [ "$prev" = "-p" ]; then
        proj=$arg
      fi
      prev=$arg
    done
    root=${VISSUE_ROOT:-}
    match=
    count=0
    if [ -n "$root" ] && [ -n "$proj" ]; then
      for dir in "$root"/*/*; do
        [ -d "$dir" ] && [ -f "$dir/issues.org" ] || continue
        base=${dir##*/}
        lowb=$(printf '%s' "$base" | tr '[:upper:]' '[:lower:]')
        lowp=$(printf '%s' "$proj" | tr '[:upper:]' '[:lower:]')
        if [ "$lowb" = "$lowp" ]; then
          count=$((count + 1))
          match=$base
        fi
      done
    fi
    if [ "$count" -eq 1 ] && [ "$match" != "$proj" ]; then
      printf '%s\n' "$match-k7m2"
    else
      printf '%s\n' ljos-new1
    fi
    ;;
"#;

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
                "#!/bin/sh\n\
                 echo \"vissue $*\" >> '{log}'\n\
                 case \"$1\" in\n\
                 identity) printf '%s\\n' {identity} ;;\n\
                 {create}esac\n\
                 exit 0\n",
                log = log.display(),
                identity = identity,
                create = CREATE_FOLD,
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
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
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
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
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
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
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
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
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

fn scratch(seat: &Seat) -> std::path::PathBuf {
    let checkout = seat.dir.path().join("obchk");
    std::fs::create_dir_all(&checkout).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let init = Command::new("git")
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .arg("init")
        .arg("-q")
        .current_dir(&checkout)
        .output()
        .unwrap();
    assert!(init.status.success(), "{init:?}");
    checkout
}

/// Lines that name where an unnamed project came from.
/// A refusal starts with `project:` and is not one of these.
fn source_lines(err: &str) -> Vec<&str> {
    err.lines()
        .filter(|line| line.starts_with("project "))
        .collect()
}

#[test]
fn ljos_project_is_named_on_stderr() {
    let seat = Seat::new("'vissue test'");
    let checkout = scratch(&seat);
    let out = seat.file_in(&checkout, &["x"], &[("LJOS_PROJECT", "seatproj")]);
    let said = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    assert_eq!(said, "ljos-new1\n", "{said:?}");
    assert_eq!(
        source_lines(&err),
        vec!["project seatproj: LJOS_PROJECT"],
        "{err}"
    );
    let creates = seat.creates();
    assert_eq!(creates.len(), 1, "{creates:?}");
    assert!(
        creates[0].starts_with("vissue create -p seatproj "),
        "{creates:?}"
    );
}

#[test]
fn ljos_project_with_top_is_named_on_stderr() {
    let seat = Seat::new("'vissue test'");
    let checkout = scratch(&seat);
    let out = seat.file_in(&checkout, &["x", "--top"], &[("LJOS_PROJECT", "seatproj")]);
    let said = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    assert_eq!(said, "ljos-new1\n", "{said:?}");
    assert_eq!(
        source_lines(&err),
        vec!["project seatproj: LJOS_PROJECT"],
        "{err}"
    );
    let creates = seat.creates();
    assert_eq!(creates.len(), 1, "{creates:?}");
    assert!(
        creates[0].starts_with("vissue create -p seatproj "),
        "{creates:?}"
    );
}

#[test]
fn an_explicit_project_prints_no_source_line() {
    let seat = Seat::new("'vissue test'");
    let checkout = scratch(&seat);
    let out = seat.file_in(
        &checkout,
        &["x", "-p", "other"],
        &[("LJOS_PROJECT", "seatproj")],
    );
    let said = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}{err}");
    assert_eq!(said, "ljos-new1\n", "{said:?}");
    assert!(source_lines(&err).is_empty(), "{err}");
    let creates = seat.creates();
    assert_eq!(creates.len(), 1, "{creates:?}");
    assert!(
        creates[0].starts_with("vissue create -p other "),
        "{creates:?}"
    );
}

#[test]
fn a_checkout_project_wins_over_ljos_project() {
    let seat = Seat::new("'vissue test'");
    let checkout = scratch(&seat);
    let mark = checkout.join(".ljos");
    std::fs::create_dir_all(&mark).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(mark.join("project"), "checkproj\n").unwrap();
    let out = seat.file_in(&checkout, &["x"], &[("LJOS_PROJECT", "seatproj")]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    let lines = source_lines(&err);
    assert_eq!(lines.len(), 1, "{err}");
    assert!(lines[0].starts_with("project checkproj: "), "{lines:?}");
    assert!(lines[0].contains(".ljos/project"), "{lines:?}");
    assert!(!err.contains("LJOS_PROJECT"), "{err}");
    let creates = seat.creates();
    assert_eq!(creates.len(), 1, "{creates:?}");
    assert!(
        creates[0].starts_with("vissue create -p checkproj "),
        "{creates:?}"
    );
}

#[test]
fn a_spaced_ljos_project_is_trimmed() {
    let seat = Seat::new("'vissue test'");
    let checkout = scratch(&seat);
    let out = seat.file_in(&checkout, &["x"], &[("LJOS_PROJECT", " seatproj ")]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    assert_eq!(
        source_lines(&err),
        vec!["project seatproj: LJOS_PROJECT"],
        "{err}"
    );
    let creates = seat.creates();
    assert_eq!(creates.len(), 1, "{creates:?}");
    assert!(
        creates[0].starts_with("vissue create -p seatproj "),
        "{creates:?}"
    );
}

/// `--top` with no `-p` takes `prefix=` from `vissue identity` and names it.
#[test]
fn file_top_names_the_identity_default() {
    let seat = Seat::new("prefix=demo");
    let out = seat.file(&["a ticket", "--top"]);
    let said = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    assert_eq!(said, "ljos-new1\n", "{said:?}");
    assert_eq!(
        source_lines(&err),
        vec!["project demo: prefix from vissue identity"],
        "{err}"
    );
    let creates = seat.creates();
    assert_eq!(creates.len(), 1, "{creates:?}");
    assert!(creates[0].contains("-p demo"), "{creates:?}");
}

#[test]
fn a_prefixed_ljos_project_names_the_filed_project() {
    let seat = Seat::new("'vissue test'");
    let checkout = scratch(&seat);
    let out = seat.file_in(&checkout, &["x"], &[("LJOS_PROJECT", "Software/seatproj")]);
    let said = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    assert_eq!(said, "ljos-new1\n", "{said:?}");
    assert_eq!(
        source_lines(&err),
        vec!["project seatproj: LJOS_PROJECT"],
        "{err}"
    );
    let creates = seat.creates();
    assert_eq!(creates.len(), 1, "{creates:?}");
    assert!(
        creates[0].starts_with("vissue create -p seatproj "),
        "{creates:?}"
    );
}

#[test]
fn a_trailing_slash_ljos_project_names_the_filed_project() {
    let seat = Seat::new("'vissue test'");
    let checkout = scratch(&seat);
    let out = seat.file_in(&checkout, &["x"], &[("LJOS_PROJECT", "seatproj/")]);
    let said = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    assert_eq!(said, "ljos-new1\n", "{said:?}");
    assert_eq!(
        source_lines(&err),
        vec!["project seatproj: LJOS_PROJECT"],
        "{err}"
    );
    let creates = seat.creates();
    assert_eq!(creates.len(), 1, "{creates:?}");
    assert!(
        creates[0].starts_with("vissue create -p seatproj "),
        "{creates:?}"
    );
}

#[test]
fn a_prefixed_ljos_project_with_top_names_the_filed_project() {
    let seat = Seat::new("'vissue test'");
    let checkout = scratch(&seat);
    let out = seat.file_in(
        &checkout,
        &["x", "--top"],
        &[("LJOS_PROJECT", "Software/seatproj")],
    );
    let said = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    assert_eq!(said, "ljos-new1\n", "{said:?}");
    assert_eq!(
        source_lines(&err),
        vec!["project seatproj: LJOS_PROJECT"],
        "{err}"
    );
    let creates = seat.creates();
    assert_eq!(creates.len(), 1, "{creates:?}");
    assert!(
        creates[0].starts_with("vissue create -p seatproj "),
        "{creates:?}"
    );
}

#[test]
fn a_trailing_slash_ljos_project_with_top_names_the_filed_project() {
    let seat = Seat::new("'vissue test'");
    let checkout = scratch(&seat);
    let out = seat.file_in(&checkout, &["x", "--top"], &[("LJOS_PROJECT", "seatproj/")]);
    let said = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    assert_eq!(said, "ljos-new1\n", "{said:?}");
    assert_eq!(
        source_lines(&err),
        vec!["project seatproj: LJOS_PROJECT"],
        "{err}"
    );
    let creates = seat.creates();
    assert_eq!(creates.len(), 1, "{creates:?}");
    assert!(
        creates[0].starts_with("vissue create -p seatproj "),
        "{creates:?}"
    );
}

#[test]
fn a_refused_ljos_project_prints_no_source_line() {
    let seat = Seat::new("'vissue test'");
    let checkout = scratch(&seat);
    let out = seat.file_in(&checkout, &["x"], &[("LJOS_PROJECT", "foo/bar")]);
    let said = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert_eq!(said, "", "{said:?}");
    assert!(source_lines(&err).is_empty(), "{err}");
    assert!(
        err.lines()
            .any(|line| line == "project: pass -p bar, not -p foo/bar"),
        "{err}"
    );
    assert!(seat.creates().is_empty(), "{:?}", seat.creates());
}

/// `--top` names `default_project` when the identity root's tracker sets it.
#[test]
fn file_top_names_the_in_repo_default_project() {
    let root = tempfile::tempdir().unwrap();
    let tracker = root.path().join("repo/.ljos/tickets");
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
    let identity = format!("'root={}' 'prefix=other'", tracker.display());
    let seat = Seat::new(&identity);
    let out = seat.file(&["a ticket", "--top"]);
    let said = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    assert_eq!(said, "ljos-new1\n", "{said:?}");
    assert_eq!(
        source_lines(&err),
        vec!["project demo: default_project from vissue identity"],
        "{err}"
    );
    let creates = seat.creates();
    assert_eq!(creates.len(), 1, "{creates:?}");
    assert!(creates[0].contains("-p demo"), "{creates:?}");
}

/// Lines `project: NAME` that the tracker text, or the filler, printed.
fn project_colon_lines(err: &str) -> Vec<&str> {
    err.lines()
        .filter(|line| line.starts_with("project:"))
        .collect()
}

/// A project directory whose name differs in case from the value asked.
fn plant_case(seat: &Seat, name: &str) -> std::path::PathBuf {
    let root = seat.dir.path().join("tracker");
    let dir = root.join("Software").join(name);
    std::fs::create_dir_all(&dir).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        dir.join("issues.org"),
        format!("* TODO [#B] Seat\n:PROPERTIES:\n:ID:         {name}-c3d4\n:END:\n"),
    )
    .unwrap();
    root
}

/// `LJOS_PROJECT=seatproj` with a planted `Seatproj` names `Seatproj`.
#[test]
fn a_case_different_ljos_project_names_the_filed_spelling() {
    let seat = Seat::new("'vissue test'");
    let checkout = scratch(&seat);
    let root = plant_case(&seat, "Seatproj");
    let root = root.to_str().unwrap();
    let env = [("LJOS_PROJECT", "seatproj"), ("VISSUE_ROOT", root)];
    let out = seat.file_in(&checkout, &["x"], &env);
    let said = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    assert!(said.starts_with("Seatproj-"), "{said:?}");
    assert_eq!(
        source_lines(&err),
        vec!["project Seatproj: LJOS_PROJECT"],
        "{err}"
    );
    assert_eq!(
        project_colon_lines(&err),
        vec!["project: Seatproj"],
        "{err}"
    );
    let creates = seat.creates();
    assert_eq!(creates.len(), 1, "{creates:?}");
    assert!(
        creates[0].starts_with("vissue create -p seatproj "),
        "{creates:?}"
    );
}

/// `--top` with the same planted directory names `Seatproj` too.
#[test]
fn a_case_different_ljos_project_with_top_names_the_filed_spelling() {
    let seat = Seat::new("'vissue test'");
    let checkout = scratch(&seat);
    let root = plant_case(&seat, "Seatproj");
    let root = root.to_str().unwrap();
    let env = [("LJOS_PROJECT", "seatproj"), ("VISSUE_ROOT", root)];
    let out = seat.file_in(&checkout, &["x", "--top"], &env);
    let said = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    assert!(said.starts_with("Seatproj-"), "{said:?}");
    assert_eq!(
        source_lines(&err),
        vec!["project Seatproj: LJOS_PROJECT"],
        "{err}"
    );
    assert_eq!(
        project_colon_lines(&err),
        vec!["project: Seatproj"],
        "{err}"
    );
    let creates = seat.creates();
    assert_eq!(creates.len(), 1, "{creates:?}");
    assert!(
        creates[0].starts_with("vissue create -p seatproj "),
        "{creates:?}"
    );
}

/// `--json` keeps that spelling in `text`, and the source line on stderr.
#[test]
fn a_case_different_ljos_project_json_text_names_the_filed_spelling() {
    let seat = Seat::new("'vissue test'");
    let checkout = scratch(&seat);
    let root = plant_case(&seat, "Seatproj");
    let root = root.to_str().unwrap();
    let env = [("LJOS_PROJECT", "seatproj"), ("VISSUE_ROOT", root)];
    let out = seat.file_in(&checkout, &["x", "--json"], &env);
    let said = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}{err}");
    assert_eq!(
        source_lines(&err),
        vec!["project Seatproj: LJOS_PROJECT"],
        "{err}"
    );
    assert!(said.contains("project: Seatproj"), "{said}");
    assert!(!said.contains("project: seatproj"), "{said}");
    let creates = seat.creates();
    assert!(
        creates[0].starts_with("vissue create -p seatproj "),
        "{creates:?}"
    );
}

/// A prefix or a trailing slash still fills `project:` with the filed name.
#[test]
fn a_raw_ljos_project_line_names_the_filed_project() {
    for raw in ["Software/seatproj", "seatproj/"] {
        let seat = Seat::new("'vissue test'");
        let checkout = scratch(&seat);
        let out = seat.file_in(&checkout, &["x"], &[("LJOS_PROJECT", raw)]);
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{raw}: {err}");
        assert_eq!(
            source_lines(&err),
            vec!["project seatproj: LJOS_PROJECT"],
            "{raw}: {err}"
        );
        assert_eq!(
            project_colon_lines(&err),
            vec!["project: seatproj"],
            "{raw}: {err}"
        );
        let creates = seat.creates();
        assert!(
            creates[0].starts_with("vissue create -p seatproj "),
            "{raw}: {creates:?}"
        );
    }
}

/// `--json` `text` carries that same `project:` line, not the raw value.
#[test]
fn a_raw_ljos_project_json_text_names_the_filed_project() {
    for raw in ["Software/seatproj", "seatproj/"] {
        let seat = Seat::new("'vissue test'");
        let checkout = scratch(&seat);
        let out = seat.file_in(&checkout, &["x", "--json"], &[("LJOS_PROJECT", raw)]);
        let said = String::from_utf8_lossy(&out.stdout);
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{raw}: {said}{err}");
        assert_eq!(
            source_lines(&err),
            vec!["project seatproj: LJOS_PROJECT"],
            "{raw}: {err}"
        );
        assert!(said.contains("project: seatproj"), "{raw}: {said}");
        assert!(
            !said.contains("project: Software/seatproj"),
            "{raw}: {said}"
        );
        assert!(!said.contains("project: seatproj/"), "{raw}: {said}");
    }
}

/// A hold the tracker lacks is dropped, and `LJOS_PROJECT` still says so.
#[test]
fn a_dropped_hold_still_names_ljos_project() {
    let seat = Seat::new("'vissue test'");
    let checkout = scratch(&seat);
    let root = plant_case(&seat, "seatproj");
    let root = root.to_str().unwrap();
    seat.hold("seatproj-gone");
    let env = [("LJOS_PROJECT", "Software/seatproj"), ("VISSUE_ROOT", root)];
    let out = seat.file_in(&checkout, &["x"], &env);
    let said = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    assert_eq!(said, "ljos-new1\n", "{said:?}");
    assert!(err.contains("held issue seatproj-gone is gone"), "{err}");
    assert_eq!(
        source_lines(&err),
        vec!["project seatproj: LJOS_PROJECT"],
        "{err}"
    );
    let creates = seat.creates();
    assert_eq!(creates.len(), 1, "{creates:?}");
    assert!(
        creates[0].starts_with("vissue create -p seatproj "),
        "{creates:?}"
    );
    assert!(!creates[0].contains("--parent"), "{creates:?}");
}

/// A hold on another tracker is passed over, and `LJOS_PROJECT` still says so.
#[test]
fn a_hold_on_another_tracker_still_names_ljos_project() {
    let seat = Seat::new("'vissue test'");
    let checkout = scratch(&seat);
    let root = plant_case(&seat, "seatproj");
    seat.hold("seatproj-c3d4");
    let hold = seat.dir.path().join("home/run/ljos/hold-rohit");
    let mut text = std::fs::read_to_string(&hold).unwrap();
    text.push_str(&format!("{}\tSoftware\n", root.join("elsewhere").display()));
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&hold, text).unwrap();
    let root = root.to_str().unwrap();
    let env = [("LJOS_PROJECT", "Software/seatproj"), ("VISSUE_ROOT", root)];
    let out = seat.file_in(&checkout, &["x"], &env);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    assert!(
        err.contains("held issue seatproj-c3d4 is on another tracker"),
        "{err}"
    );
    assert_eq!(
        source_lines(&err),
        vec!["project seatproj: LJOS_PROJECT"],
        "{err}"
    );
    let creates = seat.creates();
    assert_eq!(creates.len(), 1, "{creates:?}");
    assert!(!creates[0].contains("--parent"), "{creates:?}");
}

/// The dropped-hold sentence names the same project as the source line.
#[test]
fn a_dropped_hold_sentence_matches_the_tracker_spelling() {
    let seat = Seat::new("'vissue test'");
    let checkout = scratch(&seat);
    let root = plant_case(&seat, "seatproj");
    seat.hold("seatproj-gone");
    seat.stub_prints("project: Seatproj\nSeatproj-k7m2\n");
    let root = root.to_str().unwrap();
    let env = [("LJOS_PROJECT", "Software/seatproj"), ("VISSUE_ROOT", root)];
    let out = seat.file_in(&checkout, &["x"], &env);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    assert_eq!(
        source_lines(&err),
        vec!["project Seatproj: LJOS_PROJECT"],
        "{err}"
    );
    assert!(
        err.lines()
            .any(|line| line == "held issue seatproj-gone is gone; filed at the top of Seatproj"),
        "{err}"
    );
    assert!(!err.contains("filed at the top of seatproj"), "{err}");
    assert!(
        !err.contains("filed at the top of Software/seatproj"),
        "{err}"
    );
}

/// The other-tracker sentence names the same project as the source line.
#[test]
fn a_hold_on_another_tracker_sentence_matches_the_tracker_spelling() {
    let seat = Seat::new("'vissue test'");
    let checkout = scratch(&seat);
    let root = plant_case(&seat, "seatproj");
    seat.hold("seatproj-c3d4");
    let hold = seat.dir.path().join("home/run/ljos/hold-rohit");
    let mut text = std::fs::read_to_string(&hold).unwrap();
    text.push_str(&format!("{}\tSoftware\n", root.join("elsewhere").display()));
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&hold, text).unwrap();
    seat.stub_prints("project: Seatproj\nSeatproj-k7m2\n");
    let root = root.to_str().unwrap();
    let env = [("LJOS_PROJECT", "Software/seatproj"), ("VISSUE_ROOT", root)];
    let out = seat.file_in(&checkout, &["x"], &env);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    assert_eq!(
        source_lines(&err),
        vec!["project Seatproj: LJOS_PROJECT"],
        "{err}"
    );
    assert!(
        err.lines().any(|line| {
            line == "held issue seatproj-c3d4 is on another tracker; filed at the top of Seatproj"
        }),
        "{err}"
    );
    assert!(!err.contains("filed at the top of seatproj"), "{err}");
    assert!(
        !err.contains("filed at the top of Software/seatproj"),
        "{err}"
    );
}

/// A `project:` line that is not an ASCII-case fold of the fallback names the source.
#[test]
fn a_project_line_beyond_ascii_case_names_the_source() {
    let seat = Seat::new("'vissue test'");
    let checkout = scratch(&seat);
    seat.stub_prints("project: Sitz\nseatproj-k7m2\n");
    let out = seat.file_in(&checkout, &["x"], &[("LJOS_PROJECT", "seatproj")]);
    let said = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    assert_eq!(said, "seatproj-k7m2\n", "{said:?}");
    assert_eq!(
        source_lines(&err),
        vec!["project Sitz: LJOS_PROJECT"],
        "{err}"
    );
    let creates = seat.creates();
    assert_eq!(creates.len(), 1, "{creates:?}");
    assert!(
        creates[0].starts_with("vissue create -p seatproj "),
        "{creates:?}"
    );
}

/// The first `project:` line names the ticket when the tracker prints two.
#[test]
fn the_first_project_line_names_the_source() {
    let seat = Seat::new("'vissue test'");
    let checkout = scratch(&seat);
    seat.stub_prints("project: Firstproj\nproject: Lastproj\nljos-new1\n");
    let out = seat.file_in(&checkout, &["x"], &[("LJOS_PROJECT", "seatproj")]);
    let said = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    assert_eq!(said, "ljos-new1\n", "{said:?}");
    assert_eq!(
        source_lines(&err),
        vec!["project Firstproj: LJOS_PROJECT"],
        "{err}"
    );
    assert!(!err.contains("project Lastproj:"), "{err}");
}

/// Three spaces is no project. Nothing is created.
#[test]
fn a_whitespace_ljos_project_names_no_project() {
    let seat = Seat::new("'vissue test'");
    let checkout = scratch(&seat);
    let out = seat.file_in(&checkout, &["t"], &[("LJOS_PROJECT", "   ")]);
    let said = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert_eq!(said, "", "{said:?}");
    assert!(source_lines(&err).is_empty(), "{err}");
    assert!(
        err.lines().any(|line| {
            line == "no project: name one with -p NAME, so run `ljos file \"TITLE\" -p NAME`."
        }),
        "{err}"
    );
    assert!(seat.creates().is_empty(), "{:?}", seat.creates());
}

/// `ljos file --help` names the `project NAME: SOURCE` line for an unnamed project.
#[test]
fn file_help_names_the_unnamed_project_source_line() {
    let seat = Seat::new("'vissue test'");
    let out = seat.ljos(seat.dir.path(), &["file", "--help"], &[]);
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{text}");
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let line = "`file`, `file --top` and `file --from` print `project NAME: SOURCE` to stderr.";
    assert!(flat.contains(line), "{text}");
    assert!(
        flat.contains("`file --from` prints one such line per project."),
        "{text}"
    );
    assert!(flat.contains("When no `-p` is given"), "{text}");
    assert!(flat.contains("LJOS_PROJECT"), "{text}");
    assert!(flat.contains("vissue identity"), "{text}");
    assert!(
        flat.contains("A `-p` that you typed prints no such line."),
        "{text}"
    );
}

/// `ljos sitting --plan` names a hold the tracker lacks as gone and files
/// the plan at the top of its project. It does not also say to switch to
/// that hold.
#[test]
fn a_plan_names_a_gone_hold_and_not_a_switch_to_it() {
    let seat = Seat::new("'vissue test'");
    let checkout = scratch(&seat);
    let root = plant_case(&seat, "seatproj");
    seat.hold("seatproj-gone");
    let root = root.to_str().unwrap();
    let out = seat.ljos(
        &checkout,
        &[
            "sitting", "--plan", "Ship it", "-p", "seatproj", "--", "one",
        ],
        &[("VISSUE_ROOT", root)],
    );
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        text.contains("held issue seatproj-gone is gone; filed at the top of seatproj"),
        "{text}"
    );
    assert!(!text.contains("still names seatproj-gone"), "{text}");
}

/// A tracker with a `vissue.toml` and no board.
fn boardless_tracker(seat: &Seat) -> std::path::PathBuf {
    let root = seat.dir.path().join("tracker");
    std::fs::create_dir_all(&root).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(root.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
    root
}

/// A tracker with no board has no ticket, so a hold on it is named as
/// gone and the ticket is filed at the top of its project.
#[test]
fn a_hold_on_a_tracker_with_no_board_is_gone() {
    let seat = Seat::new("'vissue test'");
    let checkout = scratch(&seat);
    let root = boardless_tracker(&seat);
    seat.hold("seatproj-gone");
    let env = [("VISSUE_ROOT", root.to_str().unwrap())];
    let out = seat.file_in(&checkout, &["-p", "seatproj", "x"], &env);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    assert!(err.contains("held issue seatproj-gone is gone"), "{err}");
    let creates = seat.creates();
    assert_eq!(creates.len(), 1, "{creates:?}");
    assert!(!creates[0].contains("--parent"), "{creates:?}");
}

/// `ljos sitting --plan` on a tracker with no board files the plan at
/// the top of its project and names the hold as gone.
#[test]
fn a_plan_on_a_tracker_with_no_board_names_the_hold_gone() {
    let seat = Seat::new("'vissue test'");
    let checkout = scratch(&seat);
    let root = boardless_tracker(&seat);
    seat.hold("seatproj-gone");
    let out = seat.ljos(
        &checkout,
        &[
            "sitting", "--plan", "Ship it", "-p", "seatproj", "--", "one",
        ],
        &[("VISSUE_ROOT", root.to_str().unwrap())],
    );
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        text.contains("held issue seatproj-gone is gone; filed at the top of seatproj"),
        "{text}"
    );
    assert!(!text.contains("does not refer to any known id"), "{text}");
}
