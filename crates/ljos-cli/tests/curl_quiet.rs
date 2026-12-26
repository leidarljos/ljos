//! The crates.io stand-in and doctor's `curl -q` lookup.
//!
//! The stand-in answers one sparse-index file and refuses a call that
//! could hide a URL. The curlrc test asks the curl on this machine which
//! files that release reads, then checks doctor's flags skip them.

#![allow(
    clippy::disallowed_macros,
    reason = "a test writes its notes to the test harness, not to a person"
)]

#[path = "common/registry.rs"]
mod registry;
#[path = "common/tools.rs"]
mod tools;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// The stand-in passes doctor's lookup, and fails a call that names
/// another URL beside it or a path that is not the sparse-index file.
#[test]
fn the_curl_stand_in_reads_every_url_a_call_names() {
    let lookup = "https://index.crates.io/lj/os/ljos";
    let doctor: Vec<&str> = ljos_cli::CRATE_CURL_FLAGS
        .iter()
        .copied()
        .chain([lookup])
        .collect();
    assert!(
        matches!(doctor.first().copied(), Some("-q" | "--disable")),
        "doctor's curl must skip config files"
    );
    let cases: Vec<(Vec<&str>, bool)> = vec![
        (doctor, true),
        (vec!["-q", "-sSm", "3", "-Aljos-doctor", lookup], true),
        (
            vec!["-q", "-sSm3", "--user-agent", "ljos-doctor", lookup],
            true,
        ),
        (
            vec![
                "-q",
                "-sS",
                "https://github.com/leidarljos/ljos/releases/latest",
                lookup,
            ],
            false,
        ),
        (
            vec!["-q", "-sS", "https://index.crates.io/lj/os/ljos/owners"],
            false,
        ),
        (
            vec!["-q", "-sS", "https://index.crates.io/lj/os/ljos?page=2"],
            false,
        ),
        (
            vec!["-q", "--url", "https://github.com/leidarljos/ljos", lookup],
            false,
        ),
        (vec!["-q", "-sS", "-A", "ljos-doctor"], false),
    ];
    for (args, passes) in cases {
        let (answered, held) = stand_in_call(&args, false, CurlSeat::Clean);
        assert_eq!(answered, passes, "{args:?}");
        assert_eq!(held, passes, "{args:?}");
    }
}

/// A URL a config file names that the arguments do not.
const HIDDEN: &str = "https://github.com/leidarljos/ljos/releases/latest";

/// Where a call to the stand-in finds a default `.curlrc`.
#[derive(Debug, Clone, Copy)]
enum CurlSeat {
    /// An empty home, with no `.curlrc` planted in it.
    Clean,
    Home,
    CurlHome,
    Xdg,
    XdgNoDot,
    NoHome,
}

/// Runs the crates.io stand-in once with `args` in an empty home, and says
/// whether it answered and whether `assert_only_registry` held after it.
/// `curl.conf` in the working directory names [`HIDDEN`], and so does
/// stdin when `stdin_conf` is set and any `.curlrc` `seat` puts down.
fn stand_in_call(args: &[&str], stdin_conf: bool, seat: CurlSeat) -> (bool, bool) {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    let home = dir.path().join("home");
    let curl_home = dir.path().join("curl-home");
    let xdg = home.join(".config");
    for dir in [&home, &curl_home, &xdg] {
        std::fs::create_dir_all(dir).unwrap();
    }
    registry::stand_in(&bin, Duration::ZERO);
    let conf = format!("url = \"{HIDDEN}\"\n");
    let write = |path: PathBuf| {
        ljos_cli::write_file(&path, &conf)
            .unwrap_or_else(|err| panic!("write {}: {err}", path.display()))
    };
    write(dir.path().join("curl.conf"));
    match seat {
        CurlSeat::Clean | CurlSeat::NoHome => {}
        CurlSeat::Home => write(home.join(".curlrc")),
        CurlSeat::CurlHome => write(curl_home.join(".curlrc")),
        CurlSeat::Xdg => write(xdg.join(".curlrc")),
        CurlSeat::XdgNoDot => write(xdg.join("curlrc")),
    }
    let mut call =
        ljos_cli::program(bin.join("curl")).unwrap_or_else(|err| panic!("the stand-in: {err}"));
    call.args(args)
        .current_dir(dir.path())
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("XDG_CONFIG_HOME", &xdg)
        .env("CURL_HOME", &curl_home);
    if !matches!(seat, CurlSeat::NoHome) {
        call.env("HOME", &home);
    }
    if stdin_conf {
        call.stdin(std::fs::File::open(dir.path().join("curl.conf")).unwrap());
    } else {
        call.stdin(Stdio::null());
    }
    let said = call
        .output()
        .unwrap_or_else(|err| panic!("run the stand-in: {err}"));
    let held = std::panic::catch_unwind(|| registry::assert_only_registry(&bin, "a stand-in call"))
        .is_ok();
    (said.status.success(), held)
}

/// A config file can name a URL the arguments do not. curl reads one
/// unless `-q` or `--disable` is the first argument, so the stand-in
/// refuses a call that does not start that way. It also refuses every
/// way to pass `-K` or `--config`, and every option it does not know.
#[test]
fn the_curl_stand_in_refuses_what_could_hide_a_url() {
    use CurlSeat::{Clean, CurlHome, Home, NoHome, Xdg, XdgNoDot};
    let lookup = "https://index.crates.io/lj/os/ljos";
    let doctor = ["-sS", "-A", "ljos-doctor", "--max-time", "3", lookup];
    let quiet: Vec<&str> = ljos_cli::CRATE_CURL_FLAGS
        .iter()
        .copied()
        .chain([lookup])
        .collect();
    let cases: &[(&[&str], bool, CurlSeat, bool)] = &[
        (&doctor, false, Clean, false),
        (quiet.as_slice(), false, Home, true),
        (quiet.as_slice(), false, CurlHome, true),
        (quiet.as_slice(), false, NoHome, true),
        (
            &[
                "-q",
                "--silent",
                "--show-error",
                "--fail",
                "--connect-timeout",
                "2",
                lookup,
            ],
            false,
            Clean,
            true,
        ),
        (&["-q", "-K", "curl.conf", lookup], false, Clean, false),
        (&["-q", "-sK", "curl.conf", lookup], false, Clean, false),
        (&["-q", "-sSKcurl.conf", lookup], false, Clean, false),
        (
            &["-q", "--config", "curl.conf", lookup],
            false,
            Clean,
            false,
        ),
        (&["-q", "--config=curl.conf", lookup], false, Clean, false),
        (&["-q", "--conf", "curl.conf", lookup], false, Clean, false),
        (&["-q", "-K", "-", lookup], true, Clean, false),
        (&["-q", "-sK-", lookup], true, Clean, false),
        (&["-q", "--config", "-", lookup], true, Clean, false),
        (&doctor, false, Home, false),
        (&doctor, false, CurlHome, false),
        (&doctor, false, Xdg, false),
        (&doctor, false, XdgNoDot, false),
        (&doctor, false, NoHome, false),
        (&["-sS", "-q", lookup], false, Home, false),
        (&["-qs", lookup], false, Home, false),
        (&["-q", lookup, "--next", HIDDEN], false, Clean, false),
        (&["-q", lookup, "-:", HIDDEN], false, Clean, false),
        (&["-q", "--next", lookup], false, Clean, false),
        (&["-q", "@curl.conf"], false, Clean, false),
        (&["-q", lookup, "@curl.conf"], false, Clean, false),
        (
            &["-q", "https://index.crates.io/{ljos,serde}"],
            false,
            Clean,
            false,
        ),
        (
            &["-q", "https://index.crates.io/ljo[r-s]"],
            false,
            Clean,
            false,
        ),
        (
            &["-q", "--user-agent=ljos-doctor", lookup],
            false,
            Clean,
            false,
        ),
        (
            &["-q", "--url=https://example.org/", lookup],
            false,
            Clean,
            false,
        ),
        (
            &["-q", "-x", "http://127.0.0.1:9", lookup],
            false,
            Clean,
            false,
        ),
        (
            &["-q", "--resolve", "crates.io:443:127.0.0.1", lookup],
            false,
            Clean,
            false,
        ),
        (&["-q", "-sSv", lookup], false, Clean, false),
        (&["-q", "", lookup], false, Clean, false),
        (&["-q", lookup, "--max-time"], false, Clean, false),
    ];
    for (args, stdin_conf, seat, passes) in cases {
        let (answered, held) = stand_in_call(args, *stdin_conf, *seat);
        assert_eq!(answered, *passes, "{args:?} with {seat:?}");
        assert_eq!(held, *passes, "{args:?} with {seat:?}");
    }
}

/// Body a curlrc names with `url=`, and the body the arguments name.
const CURLRC_BODY: &str = "HIDDEN-CURLRC-BODY\n";
const ASKED_BODY: &str = "ASKED-BODY\n";

/// One file curl reads when `-q` is not the first argument.
struct CurlrcFile {
    label: &'static str,
    file: PathBuf,
    env: Vec<(&'static str, PathBuf)>,
    /// Run curl with this directory as uid 0's passwd home. The host
    /// account's `~/.curlrc` is left alone.
    passwd_home: Option<PathBuf>,
}

fn make_dir(root: &Path, name: &str) -> PathBuf {
    let path = root.join(name);
    std::fs::create_dir_all(&path).unwrap_or_else(|err| panic!("create {}: {err}", path.display()));
    path
}

fn curlrc_files(root: &Path) -> Vec<CurlrcFile> {
    let blank = make_dir(root, "blank");
    let mut files = Vec::new();
    let curl_home = make_dir(root, "curl-home");
    files.push(CurlrcFile {
        label: "CURL_HOME/.curlrc",
        file: curl_home.join(".curlrc"),
        env: vec![("CURL_HOME", curl_home), ("HOME", blank.clone())],
        passwd_home: None,
    });
    let xdg = make_dir(root, "xdg");
    files.push(CurlrcFile {
        label: "XDG_CONFIG_HOME/.curlrc",
        file: xdg.join(".curlrc"),
        env: vec![("XDG_CONFIG_HOME", xdg), ("HOME", blank.clone())],
        passwd_home: None,
    });
    let xdg_no_dot = make_dir(root, "xdg-no-dot");
    files.push(CurlrcFile {
        label: "XDG_CONFIG_HOME/curlrc",
        file: xdg_no_dot.join("curlrc"),
        env: vec![("XDG_CONFIG_HOME", xdg_no_dot), ("HOME", blank.clone())],
        passwd_home: None,
    });
    let home = make_dir(root, "home");
    files.push(CurlrcFile {
        label: "HOME/.curlrc",
        file: home.join(".curlrc"),
        env: vec![("HOME", home)],
        passwd_home: None,
    });
    let curl_home_config = make_dir(root, "curl-home-config");
    files.push(CurlrcFile {
        label: "CURL_HOME/.config/curlrc",
        file: curl_home_config.join(".config/curlrc"),
        env: vec![("CURL_HOME", curl_home_config), ("HOME", blank.clone())],
        passwd_home: None,
    });
    let home_config = make_dir(root, "home-config");
    files.push(CurlrcFile {
        label: "HOME/.config/curlrc",
        file: home_config.join(".config/curlrc"),
        env: vec![("HOME", home_config)],
        passwd_home: None,
    });
    let home_config_empty = make_dir(root, "home-config-empty-xdg");
    files.push(CurlrcFile {
        label: "HOME/.config/curlrc with XDG_CONFIG_HOME empty",
        file: home_config_empty.join(".config/curlrc"),
        env: vec![
            ("HOME", home_config_empty),
            ("XDG_CONFIG_HOME", PathBuf::new()),
        ],
        passwd_home: None,
    });
    let curl_home_config_empty = make_dir(root, "curl-home-config-empty-xdg");
    files.push(CurlrcFile {
        label: "CURL_HOME/.config/curlrc with XDG_CONFIG_HOME empty",
        file: curl_home_config_empty.join(".config/curlrc"),
        env: vec![
            ("CURL_HOME", curl_home_config_empty),
            ("HOME", blank.clone()),
            ("XDG_CONFIG_HOME", PathBuf::new()),
        ],
        passwd_home: None,
    });
    let passwd_home = make_dir(root, "passwd-home");
    files.push(CurlrcFile {
        label: "passwd home .curlrc",
        file: passwd_home.join(".curlrc"),
        env: vec![("HOME", blank)],
        passwd_home: Some(passwd_home),
    });
    let passwd_home_no_home = make_dir(root, "passwd-home-no-home");
    files.push(CurlrcFile {
        label: "passwd home .curlrc with HOME unset",
        file: passwd_home_no_home.join(".curlrc"),
        env: Vec::new(),
        passwd_home: Some(passwd_home_no_home),
    });
    files
}

/// A curl release as `major.minor.patch`.
type CurlVersion = (u32, u32, u32);

/// The curl releases that read each place [`curlrc_files`] plants, as
/// `(label, first release, first release that no longer reads it)`. From
/// `findfile` in curl's `src/tool_findfile.c`, and `homedir` in
/// `src/tool_homedir.c` before 7.81.0:
///
/// - 7.73.0 reads `XDG_CONFIG_HOME/.curlrc` (curl commit 4be1f8dc0, #5837).
/// - 7.81.0 tries the directory of each variable in turn, then the passwd
///   home. Before it, the first of `CURL_HOME`, `XDG_CONFIG_HOME` holding a
///   `.curlrc`, `HOME` and the passwd home was the only place read, so a
///   set `HOME` hid the passwd home (2be1aa619, #8035).
/// - 7.82.0 reads `.config/curlrc` under `CURL_HOME` and `HOME` when
///   `XDG_CONFIG_HOME` is unset or empty (764e4f066, #8213).
/// - 8.10.0 reads `XDG_CONFIG_HOME/curlrc`, without the dot, in place of
///   `XDG_CONFIG_HOME/.curlrc` (26e9d3a89, #14600).
///
/// `CURL_HOME/.curlrc`, `HOME/.curlrc` and the passwd home with `HOME`
/// unset are read by every release.
const CURLRC_READ_BY: &[(&str, CurlVersion, Option<CurlVersion>)] = &[
    ("CURL_HOME/.curlrc", (0, 0, 0), None),
    ("XDG_CONFIG_HOME/.curlrc", (7, 73, 0), Some((8, 10, 0))),
    ("XDG_CONFIG_HOME/curlrc", (8, 10, 0), None),
    ("HOME/.curlrc", (0, 0, 0), None),
    ("CURL_HOME/.config/curlrc", (7, 82, 0), None),
    ("HOME/.config/curlrc", (7, 82, 0), None),
    (
        "HOME/.config/curlrc with XDG_CONFIG_HOME empty",
        (7, 82, 0),
        None,
    ),
    (
        "CURL_HOME/.config/curlrc with XDG_CONFIG_HOME empty",
        (7, 82, 0),
        None,
    ),
    ("passwd home .curlrc", (7, 81, 0), None),
    ("passwd home .curlrc with HOME unset", (0, 0, 0), None),
];

fn curl_reads(label: &str, version: CurlVersion) -> bool {
    let Some((_, since, until)) = CURLRC_READ_BY.iter().find(|(name, ..)| *name == label) else {
        panic!("{label} is not in CURLRC_READ_BY");
    };
    version >= *since && until.is_none_or(|until| version < until)
}

/// The release `curl --version` names on its first line, such as
/// `curl 8.5.0 (x86_64-pc-linux-gnu) libcurl/8.5.0 …`.
fn curl_version(curl: &str) -> CurlVersion {
    let said = ljos_cli::program(curl)
        .unwrap_or_else(|err| panic!("{curl}: {err}"))
        .arg("--version")
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::null())
        .output()
        .unwrap_or_else(|err| panic!("{curl} --version: {err}"));
    let text = String::from_utf8_lossy(&said.stdout);
    let first = text.lines().next().unwrap_or("");
    let number = |part: Option<&str>| -> Option<u32> {
        let digits: String = part?.chars().take_while(char::is_ascii_digit).collect();
        digits.parse().ok()
    };
    let mut parts = first.split_whitespace().nth(1).unwrap_or("").split('.');
    match (
        number(parts.next()),
        number(parts.next()),
        number(parts.next()),
    ) {
        (Some(major), Some(minor), Some(patch)) => (major, minor, patch),
        _ => panic!("{curl} --version names no release: {first:?}"),
    }
}

/// Why the passwd home places cannot run here, or `None` when they can.
/// They bind a copy of `/etc/passwd` inside
/// `unshare --user --mount --map-root-user`, which a kernel or AppArmor can
/// refuse to an unprivileged user. That refusal is a skip whatever
/// [`tools::REQUIRE_TOOLS`] says; a missing `unshare` fails under it.
fn no_user_namespace() -> Option<String> {
    let said = ljos_cli::program("unshare")
        .unwrap_or_else(|err| panic!("unshare: {err}"))
        .args([
            "--user",
            "--mount",
            "--map-root-user",
            "--",
            "mount",
            "--bind",
            "/etc/passwd",
            "/etc/passwd",
        ])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .output();
    let why = match said {
        Ok(said) if said.status.success() => return None,
        Ok(said) => String::from_utf8_lossy(&said.stderr)
            .lines()
            .next()
            .unwrap_or("no message")
            .trim()
            .to_string(),
        Err(err)
            if err.kind() == std::io::ErrorKind::NotFound
                && std::env::var(tools::REQUIRE_TOOLS).as_deref() == Ok("1") =>
        {
            panic!("unshare is not in /usr/bin or /bin ({err}); apt-get install util-linux")
        }
        Err(err) => err.to_string(),
    };
    Some(format!(
        "unshare --user --mount --map-root-user is unavailable ({why}), so the passwd home curlrc places were skipped."
    ))
}

fn passwd_naming_root(home: &Path) -> String {
    let text =
        std::fs::read_to_string("/etc/passwd").unwrap_or_else(|err| panic!("read passwd: {err}"));
    let home = home.display().to_string();
    let mut out = String::new();
    let mut found = false;
    for line in text.lines() {
        let mut parts: Vec<String> = line.split(':').map(str::to_string).collect();
        if parts.len() >= 6 && parts[2] == "0" {
            parts[5] = home.clone();
            found = true;
        }
        out.push_str(&parts.join(":"));
        out.push('\n');
    }
    assert!(found, "passwd has no uid 0");
    out
}

fn curl_env(cmd: &mut Command, place: &CurlrcFile) {
    cmd.env_clear();
    cmd.env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling());
    cmd.env("PATH", "/usr/bin:/bin");
    for (key, value) in &place.env {
        cmd.env(key, value);
    }
}

fn flags_for(url: &str, quiet: bool) -> Vec<String> {
    let mut flags: Vec<String> = ljos_cli::CRATE_CURL_FLAGS
        .iter()
        .map(|flag| (*flag).to_string())
        .collect();
    if !quiet && matches!(flags.first().map(String::as_str), Some("-q" | "--disable")) {
        flags.remove(0);
    }
    flags.push(url.to_string());
    flags
}

fn run_curl(args: &[String], place: &CurlrcFile) -> std::process::Output {
    let curl = "/usr/bin/curl";
    if let Some(home) = &place.passwd_home {
        let dir = tempfile::tempdir().unwrap_or_else(|err| panic!("passwd dir: {err}"));
        let passwd = dir.path().join("passwd");
        ljos_cli::write_file(&passwd, passwd_naming_root(home))
            .unwrap_or_else(|err| panic!("write {}: {err}", passwd.display()));
        let mut cmd = ljos_cli::program("unshare").unwrap_or_else(|err| panic!("unshare: {err}"));
        cmd.args([
            "--user",
            "--mount",
            "--map-root-user",
            "--",
            "bash",
            "-c",
            "mount --bind \"$1\" /etc/passwd && shift && exec \"$@\"",
            "bash",
        ])
        .arg(&passwd)
        .arg(curl)
        .args(args);
        curl_env(&mut cmd, place);
        // The passwd file has to outlive the child.
        let said = cmd
            .output()
            .unwrap_or_else(|err| panic!("{}: {err}", place.label));
        drop(dir);
        said
    } else {
        let mut cmd = ljos_cli::program(curl).unwrap_or_else(|err| panic!("curl: {err}"));
        cmd.args(args);
        curl_env(&mut cmd, place);
        cmd.output()
            .unwrap_or_else(|err| panic!("{}: {err}", place.label))
    }
}

fn curl_body(said: &std::process::Output) -> Result<String, String> {
    if !said.status.success() {
        return Err(format!(
            "curl exited {}\n{}",
            said.status,
            String::from_utf8_lossy(&said.stderr)
        ));
    }
    String::from_utf8(said.stdout.clone()).map_err(|err| err.to_string())
}

/// Doctor's crates.io curl starts with the flags in [`ljos_cli::CRATE_CURL_FLAGS`].
/// A curlrc `url=` in every file curl reads is absent from that run, and
/// the same arguments without a leading `-q` or `--disable` do fetch it
/// from each place [`CURLRC_READ_BY`] says this curl reads.
#[test]
fn a_curlrc_url_in_every_file_curl_reads_is_not_fetched() {
    let version = curl_version("/usr/bin/curl");
    let no_userns = no_user_namespace();
    if let Some(line) = &no_userns {
        eprintln!("{line}");
    }
    let root = tempfile::tempdir().unwrap_or_else(|err| panic!("root: {err}"));
    let asked = root.path().join("asked");
    let hidden = root.path().join("hidden");
    ljos_cli::write_file(&asked, ASKED_BODY)
        .unwrap_or_else(|err| panic!("write {}: {err}", asked.display()));
    ljos_cli::write_file(&hidden, CURLRC_BODY)
        .unwrap_or_else(|err| panic!("write {}: {err}", hidden.display()));
    let asked_url = format!("file://{}", asked.display());
    let conf = format!("url = \"file://{}\"\n", hidden.display());
    let lookup = "https://index.crates.io/lj/os/ljos";
    let mut failures = Vec::new();
    for place in curlrc_files(root.path()) {
        if place.passwd_home.is_some() && no_userns.is_some() {
            continue;
        }
        if let Some(parent) = place.file.parent() {
            std::fs::create_dir_all(parent)
                .unwrap_or_else(|err| panic!("create {}: {err}", parent.display()));
        }
        ljos_cli::write_file(&place.file, &conf)
            .unwrap_or_else(|err| panic!("write {}: {err}", place.file.display()));
        let loud = if curl_reads(place.label, version) {
            match curl_body(&run_curl(&flags_for(&asked_url, false), &place)) {
                Ok(text) if text.contains(CURLRC_BODY) && text.contains(ASKED_BODY) => None,
                Ok(text) => Some(format!(
                    "{}: without -q, curl {}.{}.{} did not read {}\n{text}",
                    place.label,
                    version.0,
                    version.1,
                    version.2,
                    place.file.display()
                )),
                Err(err) => Some(format!("{}: control curl failed: {err}", place.label)),
            }
        } else {
            None
        };
        if let Some(err) = loud {
            failures.push(err);
            continue;
        }
        match curl_body(&run_curl(&flags_for(&asked_url, true), &place)) {
            Ok(text) if text.contains(ASKED_BODY) && !text.contains("HIDDEN-CURLRC-BODY") => {}
            Ok(text) => failures.push(format!(
                "{}: doctor's curl fetched the curlrc url\n{text}",
                place.label
            )),
            Err(err) => failures.push(format!("{}: doctor's curl failed: {err}", place.label)),
        }
        let dir = tempfile::tempdir().unwrap_or_else(|err| panic!("stand-in dir: {err}"));
        let bin = dir.path().join("bin");
        registry::stand_in(&bin, Duration::ZERO);
        let mut call =
            ljos_cli::program(bin.join("curl")).unwrap_or_else(|err| panic!("stand-in: {err}"));
        call.args(flags_for(lookup, true));
        curl_env(&mut call, &place);
        let said = call
            .output()
            .unwrap_or_else(|err| panic!("{} stand-in: {err}", place.label));
        let held =
            std::panic::catch_unwind(|| registry::assert_only_registry(&bin, place.label)).is_ok();
        if !said.status.success() || !held {
            failures.push(format!(
                "{}: stand-in did not answer with only the crates URL\n{}",
                place.label,
                String::from_utf8_lossy(&said.stderr)
            ));
        } else if String::from_utf8_lossy(&said.stdout).contains("HIDDEN-CURLRC-BODY") {
            failures.push(format!("{}: stand-in printed the curlrc body", place.label));
        }
    }
    assert!(
        failures.is_empty(),
        "a curlrc url was fetched:\n{}",
        failures.join("\n")
    );
}
