//! The vissue, claimdag and deedar commits in `.github/sibling-pin`.
//! A test that runs one of them asks [`require`]. A missing binary, or one
//! whose `--version` line is not the pin, fails the test with one line.
//! Nothing is skipped.

use std::ffi::OsStr;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// One sibling tool: where it comes from, the commit CI builds, and the
/// version its `--version` line carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    pub name: String,
    pub repo: String,
    pub commit: String,
    pub version: String,
}

/// The pin file, next to the workflow that builds it.
pub fn pin_file() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.github/sibling-pin")
}

/// Every pin in `text`, in file order.
///
/// # Errors
///
/// A line is not four fields, a commit is not a full SHA-1, a repository
/// is not a leidarljos git url, or a name is listed twice. The error is
/// one line.
pub fn parse(text: &str) -> Result<Vec<Pin>, String> {
    let mut pins: Vec<Pin> = Vec::new();
    for (idx, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let at = idx + 1;
        let fields: Vec<&str> = line.split_whitespace().collect();
        if fields.len() != 4 {
            return Err(format!(
                ".github/sibling-pin:{at}: want name repository commit version"
            ));
        }
        let name = fields[0];
        let repo = fields[1];
        let commit = fields[2];
        let version = fields[3];
        if !is_sha1(commit) {
            return Err(format!(
                ".github/sibling-pin:{at}: {name} commit {commit} is not a full SHA-1"
            ));
        }
        if !repo.starts_with("https://github.com/leidarljos/") || !repo.ends_with(".git") {
            return Err(format!(
                ".github/sibling-pin:{at}: {name} repository is not a leidarljos git url"
            ));
        }
        if pins.iter().any(|have| have.name == name) {
            return Err(format!(".github/sibling-pin:{at}: {name} is listed twice"));
        }
        pins.push(Pin {
            name: name.to_string(),
            repo: repo.to_string(),
            commit: commit.to_string(),
            version: version.to_string(),
        });
    }
    Ok(pins)
}

/// The pins CI builds.
///
/// # Errors
///
/// The file cannot be read, or [`parse`] rejects it.
pub fn pins() -> Result<Vec<Pin>, String> {
    let path = pin_file();
    let text =
        std::fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
    parse(&text)
}

/// The pin named `name`.
///
/// # Errors
///
/// [`pins`] fails, or the file does not name `name`.
pub fn pin(name: &str) -> Result<Pin, String> {
    pins()?
        .into_iter()
        .find(|pin| pin.name == name)
        .ok_or_else(|| format!("no pin for {name} in .github/sibling-pin"))
}

/// Whether `output` is the version line the pin names.
///
/// clap and deedar print one line, `{name} {version}`. A substring such as
/// `0.20` also matches `0.20.1` and `0.200.0`, so the whole first line has
/// to be that text and nothing more.
#[must_use]
pub fn version_matches(output: &str, name: &str, version: &str) -> bool {
    let want = format!("{name} {version}");
    output
        .lines()
        .next()
        .is_some_and(|line| line.trim() == want)
}

/// `name` on `path`, at the pinned version.
///
/// `path` is a `PATH` value. The first file of that name is the one a shell
/// would run. The error is one line: `{name} {version} is not on PATH`,
/// and, when a binary did answer, ` (found …)` on that same line.
///
/// # Errors
///
/// No pin, no file on `path`, `--version` did not succeed, or its first
/// line is not `{name} {version}`.
pub fn require_on(path: &OsStr, name: &str) -> Result<PathBuf, String> {
    let pin = pin(name)?;
    let found = std::env::split_paths(path).find_map(|dir| {
        let bin = dir.join(name);
        bin.is_file().then_some(bin)
    });
    let Some(bin) = found else {
        return Err(missing(&pin));
    };
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let output = Command::new(&bin)
        .arg("--version")
        .env("PATH", path)
        .stdin(Stdio::null())
        .output();
    let Ok(output) = output else {
        return Err(found_line(&pin, "no version"));
    };
    if !output.status.success() {
        return Err(found_line(&pin, "no version"));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    if version_matches(&text, &pin.name, &pin.version) {
        return Ok(bin);
    }
    let shown = text.lines().next().unwrap_or("").trim();
    if shown.is_empty() {
        Err(found_line(&pin, "no version"))
    } else {
        Err(found_line(&pin, shown))
    }
}

/// [`require_on`] for this process's `PATH`.
///
/// # Errors
///
/// See [`require_on`].
pub fn require(name: &str) -> Result<PathBuf, String> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    require_on(&path, name)
}

fn missing(pin: &Pin) -> String {
    format!("{} {} is not on PATH", pin.name, pin.version)
}

fn found_line(pin: &Pin, found: &str) -> String {
    format!("{} (found {found})", missing(pin))
}

/// git names these objects with SHA-1, which is 40 hexadecimal digits.
/// A tag, or a short hash, is not a commit pin.
fn is_sha1(commit: &str) -> bool {
    commit.len() == 40
        && commit
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// A stand-in binary with mode `755`, published through
/// [`ljos_cli::install_executable`]. A write descriptor in this process
/// would be inherited by a parallel test's fork until that child execs,
/// and exec of the stand-in answers ETXTBSY meanwhile.
#[cfg(test)]
fn stand_in(dir: &std::path::Path, name: &str, body: &str) {
    let path = dir.join(name);
    ljos_cli::install_executable(&path, body)
        .unwrap_or_else(|e| panic!("install {}: {e}", path.display()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pin_names_vissue_claimdag_and_deedar_by_commit() {
        let pins = pins().unwrap_or_else(|e| panic!("{e}"));
        let names: Vec<&str> = pins.iter().map(|pin| pin.name.as_str()).collect();
        assert_eq!(names, ["vissue", "claimdag", "deedar"]);
        for pin in &pins {
            assert!(is_sha1(&pin.commit), "{}", pin.commit);
            assert_eq!(
                pin.repo,
                format!("https://github.com/leidarljos/{}.git", pin.name)
            );
            assert!(!pin.version.is_empty(), "{}", pin.name);
            assert!(
                version_matches(
                    &format!("{} {}\n", pin.name, pin.version),
                    &pin.name,
                    &pin.version
                ),
                "{}",
                pin.version
            );
        }
        let commits: Vec<&str> = pins.iter().map(|pin| pin.commit.as_str()).collect();
        assert_eq!(commits.len(), 3);
        assert_ne!(commits[0], commits[1]);
        assert_ne!(commits[1], commits[2]);
    }

    #[test]
    fn a_tag_is_not_a_commit_pin() {
        let err = parse("claimdag https://github.com/leidarljos/claimdag.git v0.8.0 0.8.0\n")
            .unwrap_err();
        assert_eq!(err.lines().count(), 1, "{err}");
        assert!(err.contains("not a full SHA-1"), "{err}");
        assert!(err.contains("v0.8.0"), "{err}");
    }

    #[test]
    fn a_version_line_is_the_whole_first_line() {
        assert!(version_matches("vissue 0.24.1\n", "vissue", "0.24.1"));
        assert!(version_matches("vissue 0.24.1", "vissue", "0.24.1"));
        // The old check was `contains("0.20")`, which accepts a different
        // release and a longer number that merely holds those digits.
        assert!(!version_matches("vissue 0.20.0\n", "vissue", "0.24.1"));
        assert!(!version_matches("vissue 0.24.10\n", "vissue", "0.24.1"));
        assert!(!version_matches(
            "vissue 0.24.1 extra\n",
            "vissue",
            "0.24.1"
        ));
        assert!(!version_matches("note vissue 0.24.1\n", "vissue", "0.24.1"));
        assert!(!version_matches("claimdag 0.8.0\n", "claimdag", "0.8"));
        assert!(!version_matches("claimdag 0.8\n", "claimdag", "0.8.0"));
        assert!(!version_matches("claimdag 10.8.0\n", "claimdag", "0.8.0"));
    }

    #[test]
    fn a_missing_sibling_fails_with_one_line() {
        let err = require_on(OsStr::new("/no/such/sibling-bin"), "vissue").unwrap_err();
        let want = pin("vissue").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            err,
            format!("{} {} is not on PATH", want.name, want.version)
        );
        assert_eq!(err.lines().count(), 1, "{err}");
    }

    #[test]
    fn a_binary_that_prints_no_version_fails_with_one_line() {
        let rows = [
            (
                "vissue",
                "#!/bin/sh\necho 'vissue 0.20.0'\n",
                "found vissue 0.20.0",
            ),
            ("claimdag", "#!/bin/sh\nexit 1\n", "found no version"),
        ];
        for (name, body, found) in rows {
            let dir = tempfile::tempdir().unwrap();
            stand_in(dir.path(), name, body);
            let err = require_on(dir.path().as_os_str(), name).unwrap_err();
            let want = pin(name).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(
                err,
                format!("{} {} is not on PATH ({found})", want.name, want.version),
                "{name}"
            );
            assert_eq!(err.lines().count(), 1, "{err}");
        }
    }

    #[test]
    fn the_pinned_version_on_path_is_that_binary() {
        let want = pin("deedar").unwrap_or_else(|e| panic!("{e}"));
        let dir = tempfile::tempdir().unwrap();
        stand_in(
            dir.path(),
            "deedar",
            &format!("#!/bin/sh\necho '{} {}'\n", want.name, want.version),
        );
        let got = require_on(dir.path().as_os_str(), "deedar").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(got, dir.path().join("deedar"));
    }

    /// Sourcing the installer must return the installer's status. `if ! cmd`
    /// makes `$?` zero when the installer failed, and the caller would then
    /// put a half-built directory on `PATH`. The installer's status is not
    /// stored in a variable the sourcing shell keeps.
    #[test]
    fn a_failed_sibling_install_returns_its_status_and_leaves_path() {
        let script =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../scripts/sibling-tools.sh");
        let text = std::fs::read_to_string(&script).unwrap_or_else(|e| panic!("{e}"));
        let marker = "\nset -euo pipefail\n";
        let (head, _) = text
            .split_once(marker)
            .unwrap_or_else(|| panic!("sibling-tools.sh has no installer body"));
        let dir = tempfile::tempdir().unwrap();
        stand_in(
            dir.path(),
            "sibling-tools.sh",
            &format!("{head}{marker}exit 23\n"),
        );
        let stub = dir.path().join("sibling-tools.sh");
        let run = |body: &str, dest_name: &str, report: Option<&std::path::Path>| {
            let dest = dir.path().join(dest_name);
            let mut cmd = ljos_cli::program("bash").unwrap_or_else(|e| panic!("{e}"));
            cmd.args(["-c", body, "sibling-fail"])
                .arg(&stub)
                .arg(&dest)
                .env("PATH", "/usr/bin:/bin");
            if let Some(report) = report {
                cmd.arg(report);
            }
            cmd.output().unwrap_or_else(|e| panic!("{e}"))
        };

        let kept = run(
            "set +e\nset -u\nbefore=$PATH\nstatus=77\nsource \"$1\" \"$2\"\n\
             got=$?\nprintf 'status=%s\\n' \"$got\"\nprintf 'kept=%s\\n' \"$status\"\n\
             if [ \"$PATH\" = \"$before\" ]; then printf 'path_same=1\\n'; \
             else printf 'path_same=0\\n'; fi\n",
            "dest-unset-e",
            None,
        );
        let kept_out = String::from_utf8_lossy(&kept.stdout);
        let kept_err = String::from_utf8_lossy(&kept.stderr);
        assert!(kept.status.success(), "set -u: {kept_err}{kept_out}");
        assert!(
            kept_out.contains("status=23\n"),
            "set -u did not keep exit 23: {kept_out}{kept_err}"
        );
        assert!(
            kept_out.contains("kept=77\n"),
            "sourcing assigned status in the caller: {kept_out}{kept_err}"
        );
        assert!(
            kept_out.contains("path_same=1\n"),
            "PATH changed after a failed install: {kept_out}{kept_err}"
        );

        let report = dir.path().join("errexit.txt");
        let errexit = run(
            "set -eu\nbefore=$PATH\n\
             trap 'code=$?; if [ \"$PATH\" = \"$before\" ]; then same=1; else same=0; fi; \
             printf \"status=%s\\npath_same=%s\\n\" \"$code\" \"$same\" > \"$3\"; \
             exit \"$code\"' EXIT\n\
             source \"$1\" \"$2\"\nprintf 'continued\\n'\n",
            "dest-errexit",
            Some(&report),
        );
        let err_out = String::from_utf8_lossy(&errexit.stdout);
        let err_err = String::from_utf8_lossy(&errexit.stderr);
        assert_eq!(
            errexit.status.code(),
            Some(23),
            "set -eu did not exit 23: {err_out}{err_err}"
        );
        assert!(
            !err_out.contains("continued"),
            "set -eu kept going after a failed install: {err_out}{err_err}"
        );
        let recorded = std::fs::read_to_string(&report).unwrap_or_else(|e| panic!("{e}"));
        assert!(
            recorded.contains("status=23\n"),
            "set -eu trap saw {recorded}"
        );
        assert!(
            recorded.contains("path_same=1\n"),
            "PATH changed under set -eu: {recorded}"
        );
    }
}
