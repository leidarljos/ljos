//! What `ljos doctor` prints for the breaks a new seat hits, and that each
//! line names the cause and the command that fixes it.

ljos_test_boot::harness!();

#[path = "common/doc_text.rs"]
mod doc_text;
#[path = "common/seat_root.rs"]
mod seat_root;

use std::path::{Path, PathBuf};
use std::process::Stdio;

fn root() -> PathBuf {
    tempfile::tempdir().unwrap().keep()
}

fn write_exe(path: &Path, body: &str) {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).unwrap();
    }
    ljos_cli::install_executable(path, body).unwrap();
}

/// Habitat stubs. `vissue identity` prints `VISSUE_ROOT` when it is set.
fn stubs(bin: &Path) {
    write_exe(
        &bin.join("habitat"),
        "#!/bin/sh\n\
name=$(basename \"$0\")\n\
case \"$name\" in\n\
  curl) echo 'curl: network is unreachable' >&2; exit 6;;\n\
  ljos-policyd)\n\
    if [ \"$1\" = version ]; then echo 'ljos-policyd 0.7.0 (phronesis)'; exit 0; fi\n\
    echo allow; exit 0;;\n\
  vissue)\n\
    if [ \"$1\" = --version ]; then echo 'vissue 0.24.1'; exit 0; fi\n\
    if [ \"$1\" = vote ]; then echo '--used --confidence'; exit 0; fi\n\
    if [ \"$1\" = identity ]; then\n\
      if [ -z \"${VISSUE_ROOT:-}${ISSUE_ROOT:-}\" ]; then echo 'vissue: not inside a tracker' >&2; exit 1; fi\n\
      root=${VISSUE_ROOT:-$ISSUE_ROOT}\n\
      echo 'vissue 0.24.1'\n\
      echo \"root=$root\"\n\
      echo 'prefix=Software'\n\
      exit 0\n\
    fi\n\
    echo 'vissue: unexpected' >&2; exit 1;;\n\
  *) echo \"$name 0.1.0\"; exit 0;;\n\
esac\n",
    );
    for name in [
        "curl",
        "ljos-policyd",
        "vissue",
        "deedar",
        "claimdag",
        "packset",
        "packsetd",
    ] {
        let link = bin.join(name);
        let _ = std::fs::remove_file(&link);
        #[expect(
            clippy::disallowed_methods,
            reason = "links a path that is not a git hook"
        )]
        std::os::unix::fs::symlink("habitat", &link).unwrap();
    }
}

fn doctor(home: &Path, path: &str) -> (i32, String) {
    doctor_args(home, path, &["doctor"])
}

fn doctor_args(home: &Path, path: &str, args: &[&str]) -> (i32, String) {
    doctor_args_env(home, path, args, &[])
}

fn doctor_args_env(
    home: &Path,
    path: &str,
    args: &[&str],
    extra: &[(&str, &str)],
) -> (i32, String) {
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_ljos"));
    cmd.args(args)
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", path)
        .env("HOME", home)
        .env("USER", "ada")
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .env("XDG_CACHE_HOME", home.join(".cache"))
        .env("XDG_RUNTIME_DIR", home.join("run"))
        .env("TMPDIR", home.join("tmp"))
        .env("PACKSET_TIMEOUT_MS", "200")
        .env("LJOS_HOOKD", "off")
        .stdin(Stdio::null());
    for (k, v) in extra {
        cmd.env(k, v);
    }
    let out = cmd.output().unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code().unwrap_or(1), text)
}

fn layout(name: &str) -> (PathBuf, PathBuf) {
    let home = root().join(name);
    for dir in [
        ".config",
        ".local/share",
        ".local/state",
        ".cache",
        "run",
        "tmp",
        "bin",
    ] {
        std::fs::create_dir_all(home.join(dir)).unwrap();
    }
    let bin = home.join("bin");
    stubs(&bin);
    (home, bin)
}

#[test]
fn doctor_warns_when_no_seat_was_named_and_names_the_export() {
    let (home, bin) = layout("seat");
    let (code, text) = doctor(&home, &format!("{}:/usr/bin:/bin", bin.display()));
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains(
            "warn\tseat source\tno seat is set; reads use every seat, so run `export LJOS_SEAT=NAME`.\n"
        ),
        "{text}"
    );
}

#[test]
fn doctor_all_names_landscape_and_its_source() {
    let (home, bin) = layout("landscape");
    let (_, text) = doctor_args(
        &home,
        &format!("{}:/usr/bin:/bin", bin.display()),
        &["doctor", "--all"],
    );
    assert!(
        text.contains(
            "info\tlandscape\tnot on PATH; install it from https://github.com/leidarljos/landscape."
        ),
        "{text}"
    );
}

#[test]
fn doctor_names_a_seat_someone_exported() {
    let (home, bin) = layout("named-seat");
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_ljos"))
        .arg("doctor")
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("HOME", &home)
        .env("USER", "ada")
        .env("LJOS_SEAT", "ada")
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .env("XDG_CACHE_HOME", home.join(".cache"))
        .env("XDG_RUNTIME_DIR", home.join("run"))
        .env("TMPDIR", home.join("tmp"))
        .env("PACKSET_TIMEOUT_MS", "200")
        .env("LJOS_HOOKD", "off")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        text.contains("seat source") && text.contains("ada named by LJOS_SEAT"),
        "{text}"
    );
}

#[test]
fn doctor_names_an_unknown_host_left_by_the_last_write() {
    let (home, bin) = layout("unknown-write");
    let host = ljos_cli::sync::host();
    assert!(!host.is_empty(), "this machine has no host name");
    let seat = format!("unknown-{host}");
    let dir = home.join(".local/state/ljos");
    std::fs::create_dir_all(&dir).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        dir.join("seat-writes.log"),
        format!("2026-11-13T00:00:00Z\t{seat}\t{host}\n"),
    )
    .unwrap();
    let (code, text) = doctor(&home, &format!("{}:/usr/bin:/bin", bin.display()));
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains("seat source") && text.contains(&seat),
        "{text}"
    );
}

#[test]
fn doctor_fails_an_unwritable_tracker_and_names_chmod() {
    let (home, bin) = layout("ro");
    let tracker = home.join("tracker");
    std::fs::create_dir_all(tracker.join("Software")).unwrap();
    #[cfg(unix)]
    {
        ljos_cli::change_mode(&tracker, 0o555).unwrap();
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_ljos"))
        .arg("doctor")
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("HOME", &home)
        .env("USER", "ada")
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .env("XDG_CACHE_HOME", home.join(".cache"))
        .env("XDG_RUNTIME_DIR", home.join("run"))
        .env("TMPDIR", home.join("tmp"))
        .env("PACKSET_TIMEOUT_MS", "200")
        .env("LJOS_HOOKD", "off")
        .env("VISSUE_ROOT", &tracker)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.status.code(), Some(1), "{text}");
    let line = format!(
        "{} is not writable. `chmod u+w {}` lets this account file tickets",
        tracker.display(),
        tracker.display()
    );
    assert!(text.contains(&line), "{text}");
    assert!(text.contains("ljos is not ready:"), "{text}");
    assert!(
        text.contains("tracker does not answer") || text.contains("tracker do not answer"),
        "{text}"
    );
    #[cfg(unix)]
    {
        let _ = ljos_cli::change_mode(&tracker, 0o755);
    }
}

#[test]
fn doctor_names_a_stale_tracker_config_and_mkdir() {
    let (home, bin) = layout("stale");
    let root = home.join("old-tracker");
    let cfg = home.join(".config/vissue");
    std::fs::create_dir_all(&cfg).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(
        cfg.join("config.toml"),
        format!("root = \"{}\"\n", root.display()),
    )
    .unwrap();
    let (code, text) = doctor(&home, &format!("{}:/usr/bin:/bin", bin.display()));
    assert_eq!(code, 1, "{text}");
    let line = format!(
        "{} names {}, which is not a directory. `mkdir -p {}` creates it",
        cfg.join("config.toml").display(),
        root.display(),
        root.join("Software").display()
    );
    assert!(text.contains(&line), "{text}");
}

#[test]
fn doctor_names_the_install_when_a_habitat_binary_is_missing() {
    let (home, bin) = layout("habitat");
    let _ = std::fs::remove_file(bin.join("deedar"));
    let tracker = home.join("tracker");
    std::fs::create_dir_all(tracker.join("Software")).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["doctor", "--all"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("HOME", &home)
        .env("USER", "ada")
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .env("XDG_CACHE_HOME", home.join(".cache"))
        .env("XDG_RUNTIME_DIR", home.join("run"))
        .env("TMPDIR", home.join("tmp"))
        .env("PACKSET_TIMEOUT_MS", "200")
        .env("LJOS_HOOKD", "off")
        .env("VISSUE_ROOT", &tracker)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(
        text.contains(&format!(
            "no\tdeedar\tnot on PATH, so run `{}`.\n",
            ljos_cli::RELEASE_INSTALL_COMMAND
        )),
        "{text}"
    );
    assert!(
        text.contains(&format!(
            "info\tdeeds\tdeedar not on PATH, so run `{}`.\n",
            ljos_cli::RELEASE_INSTALL_COMMAND
        )),
        "{text}"
    );
}

/// The troubleshooting page copies the missing-sibling rows doctor prints,
/// so each names the release install. The memory row keeps its own line.
#[test]
fn the_troubleshooting_page_names_the_release_install_for_a_missing_sibling() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let install = format!("so run `{}`.", ljos_cli::RELEASE_INSTALL_COMMAND);
    for rel in [
        "docs/orgmode/howto-troubleshoot.org",
        "docs/source/howto-troubleshoot.rst",
    ] {
        let body = std::fs::read_to_string(root.join(rel)).unwrap();
        let rows: Vec<String> = body
            .lines()
            .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|line| line.contains(" not on PATH, "))
            .filter(|line| {
                [
                    "packset",
                    "packsetd",
                    "deedar",
                    "tickets",
                    "claim graph",
                    "deeds",
                ]
                .iter()
                .any(|name| {
                    line.starts_with(&format!("no {name} "))
                        || line.starts_with(&format!("info {name} "))
                })
            })
            .collect();
        assert_eq!(rows.len(), 6, "{rel}: {rows:#?}");
        for row in rows {
            assert!(row.ends_with(&install), "{rel}: {row}");
        }
        let flat = doc_text::words(&body);
        for crate_name in ["deedar-cli", "vissue-cli", "claimdag-cli"] {
            assert!(
                !flat.contains(&format!("cargo install --locked {crate_name}")),
                "{rel} still names {crate_name}"
            );
        }
        assert!(
            body.contains("packset is not on PATH, so run `cargo install --locked packset`."),
            "{rel}: the memory row"
        );
    }
}

/// The registry section names the install doctor prints for a missing
/// packset while crates.io does not answer, not a crate install of it.
#[test]
fn the_troubleshooting_registry_section_names_the_release_install() {
    let (home, bin) = layout("registry-packset");
    let _ = std::fs::remove_file(bin.join("packset"));
    let (_, text) = doctor_args_env(
        &home,
        &format!("{}:/usr/bin:/bin", bin.display()),
        &["doctor", "--check-crates"],
        &[("LJOS_REGISTRY_CHECK", "on")],
    );
    assert!(
        text.contains("warn\tcrates.io\tdid not answer, so the version check was skipped; run `ljos doctor --check-crates` again once it answers.\n"),
        "{text}"
    );
    let printed = text
        .lines()
        .find_map(|line| line.strip_prefix("no\tpackset\t"))
        .unwrap_or_else(|| panic!("no packset row:\n{text}"));
    assert_eq!(
        printed,
        format!(
            "not on PATH, so run `{}`.",
            ljos_cli::RELEASE_INSTALL_COMMAND
        ),
        "{text}"
    );
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (rel, quote) in [
        ("docs/orgmode/howto-troubleshoot.org", "="),
        ("docs/source/howto-troubleshoot.rst", "``"),
    ] {
        let body = std::fs::read_to_string(root.join(rel)).unwrap();
        // The page wraps this sentence over two lines, so the test reads its
        // paragraph.
        let paragraph = doc_text::paragraphs(&body)
            .into_iter()
            .find(|text| text.starts_with("A missing binary then has no version in parentheses"))
            .unwrap_or_else(|| panic!("{rel}: no registry row"));
        let row = format!(
            "A missing binary then has no version in parentheses: not on PATH, so run \
             {quote}{}{quote}.",
            ljos_cli::RELEASE_INSTALL_COMMAND
        );
        assert_eq!(
            paragraph.get(..row.len()),
            Some(row.as_str()),
            "{rel}: {paragraph}"
        );
        let rest = &paragraph[row.len()..];
        assert!(
            rest.is_empty() || rest.starts_with(' '),
            "{rel}: {paragraph}"
        );
    }
}

/// A sentence that a rewrap splits over two lines is still found, and a
/// blank line still ends its paragraph.
#[test]
fn a_rewrapped_sentence_is_found_in_its_paragraph() {
    let page = "one two\nthree  four\n\nfive six\n";
    assert_eq!(
        doc_text::paragraphs(page),
        ["one two three four", "five six"]
    );
    assert!(doc_text::has_sentence(page, "two\nthree four"));
    assert!(!doc_text::has_sentence(page, "four five"));
    assert!(!doc_text::has_sentence(page, " \n"));
}

/// A whole sentence starts its paragraph or follows the end of another
/// sentence, and ends at a space or at the end of the paragraph.
#[test]
fn a_whole_sentence_is_not_found_inside_another() {
    let page = "Run =a=.\nIt reads\nfiles. It skips =b=.\n\n- It reads files.\n";
    assert!(doc_text::has_whole_sentence(page, "Run =a=."));
    assert!(doc_text::has_whole_sentence(page, "It reads files."));
    assert!(doc_text::has_whole_sentence(page, "It skips =b=."));
    assert!(!doc_text::has_whole_sentence(page, "Run =a"));
    assert!(!doc_text::has_whole_sentence(page, "reads files."));
    assert!(!doc_text::has_whole_sentence(page, "It skips"));
    assert!(!doc_text::has_whole_sentence(page, "files. It"));
    assert!(!doc_text::has_whole_sentence(page, ""));
}

/// A fresh `ljos doctor --check-crates` reads each seat crate from the sparse index once.
/// `1.10.0+githash` is kept as `1.10.0`, ahead of `1.9.0`.
/// Yanked `1.11.0` and prerelease `2.0.0-rc.1` are higher and left out.
/// A second fetch of one crate fails this test.
#[test]
fn doctor_reads_the_sparse_index_for_each_seat_crate() {
    let (home, bin) = layout("sparse");
    let log = home.join("curl-asked");
    let link = bin.join("curl");
    std::fs::remove_file(&link).unwrap();
    write_exe(
        &link,
        &format!(
            r#"#!/bin/sh
for arg; do url=$arg; done
printf '%s\n' "$url" >> '{log}'
printf '%s\n' '{{"vers":"1.2.3","yanked":false}}'
printf '%s\n' '{{"vers":"1.9.0","yanked":false}}'
printf '%s\n' '{{"vers":"1.11.0","yanked":true}}'
printf '%s\n' '{{"vers":"2.0.0-rc.1","yanked":false}}'
printf '%s\n' '{{"vers":"1.10.0+githash","yanked":false}}'
printf '%s\n' '{{"vers":"2.0.0.1","yanked":false}}'
printf '%s\n' '{{"vers":"02.0.0","yanked":false}}'
"#,
            log = log.display(),
        ),
    );
    let (_, text) = doctor_args_env(
        &home,
        &format!("{}:/usr/bin:/bin", bin.display()),
        &["doctor", "--check-crates"],
        &[("LJOS_REGISTRY_CHECK", "on")],
    );
    let mut urls: Vec<String> = std::fs::read_to_string(&log)
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect();
    urls.sort();
    let mut want: Vec<String> = [
        "https://index.crates.io/cl/ai/claimdag-cli",
        "https://index.crates.io/de/ed/deedar-cli",
        "https://index.crates.io/la/nd/landscape",
        "https://index.crates.io/lj/os/ljos",
        "https://index.crates.io/lj/os/ljos-consensus",
        "https://index.crates.io/lj/os/ljos-hud",
        "https://index.crates.io/lj/os/ljos-policyd",
        "https://index.crates.io/pa/ck/packset",
        "https://index.crates.io/pa/ck/packset-embed",
        "https://index.crates.io/vi/ss/vissue-cli",
        "https://index.crates.io/vi/ss/vissue-mcp",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    want.sort();
    assert_eq!(urls, want, "{text}");
    assert!(
        text.contains(
            "not on PATH, and crates.io lists 1.10.0, so run `cargo install --locked ljos`."
        ),
        "{text}"
    );
    assert!(
        text.contains(
            "warn\tcrates.io\tread https://index.crates.io/ with a non-persistent cache; do not run `ljos doctor --check-crates` indiscriminately"
        ),
        "{text}"
    );
}

#[test]
fn doctor_warns_when_crates_io_does_not_answer() {
    let (home, bin) = layout("net");
    let tracker = home.join("tracker");
    std::fs::create_dir_all(tracker.join("Software")).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(["doctor", "--check-crates"])
        .env_clear()
        .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("HOME", &home)
        .env("USER", "ada")
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .env("XDG_CACHE_HOME", home.join(".cache"))
        .env("XDG_RUNTIME_DIR", home.join("run"))
        .env("TMPDIR", home.join("tmp"))
        .env("PACKSET_TIMEOUT_MS", "200")
        .env("LJOS_HOOKD", "off")
        .env("LJOS_REGISTRY_CHECK", "on")
        .env("VISSUE_ROOT", &tracker)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        text.contains("warn\tcrates.io\tdid not answer, so the version check was skipped; run `ljos doctor --check-crates` again once it answers.\n"),
        "{text}"
    );
    // `landscape` stays uncached, so one fresh read misses beside the day-cache hits.
    // The cached text is the shape an older `max_version` file can hold.
    let cache = home.join(".cache/ljos");
    std::fs::create_dir_all(&cache).unwrap();
    for name in [
        "ljos",
        "ljos-policyd",
        "ljos-consensus",
        "vissue-cli",
        "vissue-mcp",
        "deedar-cli",
        "claimdag-cli",
        "packset",
        "packset-embed",
        "ljos-hud",
    ] {
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(cache.join(format!("crate-{name}")), "1.10.0+githash\n").unwrap();
    }
    let (_, again) = doctor_args_env(
        &home,
        &format!("{}:/usr/bin:/bin", bin.display()),
        &["doctor", "--check-crates"],
        &[("LJOS_REGISTRY_CHECK", "on")],
    );
    assert!(!again.contains("version check was skipped"), "{again}");
    assert!(
        again.contains(
            "not on PATH, and crates.io lists 1.10.0, so run `cargo install --locked ljos`."
        ),
        "{again}"
    );
}

#[test]
fn doctor_is_offline_by_default_even_with_persistent_cache() {
    let base = seat_root::seat_root(ljos_cli::bookkeep::path_is_temp);
    std::fs::create_dir_all(&base).unwrap();
    let holder = tempfile::Builder::new()
        .prefix(".ljos-offline-reg-")
        .tempdir_in(&base)
        .unwrap();
    let home = holder.path();
    for dir in [
        ".config",
        ".local/share",
        ".local/state",
        ".cache/ljos",
        "run",
        "tmp",
        "bin",
    ] {
        std::fs::create_dir_all(home.join(dir)).unwrap();
    }
    let bin = home.join("bin");
    stubs(&bin);
    let log = home.join("curl-asked");
    let link = bin.join("curl");
    std::fs::remove_file(&link).unwrap();
    write_exe(
        &link,
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\nexit 0\n",
            log.display()
        ),
    );
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(home.join(".cache/ljos/crate-ljos"), "1.9.0\n").unwrap();
    let path = format!("{}:/usr/bin:/bin", bin.display());

    for (args, extra) in [
        (&["doctor"][..], &[][..]),
        (&["doctor", "--offline"][..], &[][..]),
        (&["doctor"][..], &[("LJOS_REGISTRY_CHECK", "on")][..]),
    ] {
        let (_, text) = doctor_args_env(home, &path, args, extra);
        assert!(
            !log.exists(),
            "{args:?} {extra:?}: default/offline doctor called curl:\n{}",
            std::fs::read_to_string(&log).unwrap_or_default()
        );
        assert!(!text.contains("\tcrates.io\t"), "{args:?}:\n{text}");
        // Fresh day-cache files are still read locally with zero network calls.
        assert!(
            text.contains(
                "not on PATH, and crates.io lists 1.9.0, so run `cargo install --locked ljos`."
            ),
            "{args:?}:\n{text}"
        );
    }

    let (code, conflict) = doctor_args(home, &path, &["doctor", "--offline", "--check-crates"]);
    assert_ne!(
        code, 0,
        "--offline and --check-crates must conflict:\n{conflict}"
    );
}

#[test]
fn doctor_skips_live_registry_lookup_in_temp_cache_and_warns() {
    let (home, bin) = layout("temp-cache");
    let log = home.join("curl-asked");
    let link = bin.join("curl");
    std::fs::remove_file(&link).unwrap();
    write_exe(
        &link,
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\nexit 0\n",
            log.display()
        ),
    );
    let (_, text) = doctor_args(
        &home,
        &format!("{}:/usr/bin:/bin", bin.display()),
        &["doctor", "--check-crates"],
    );
    assert!(
        !log.exists(),
        "doctor --check-crates called curl under a temporary cache directory:\n{}",
        std::fs::read_to_string(&log).unwrap_or_default()
    );
    assert!(
        text.contains(
            "warn\tcrates.io\tlive lookup skipped because the cache directory is temporary; do not run `ljos doctor --check-crates` indiscriminately"
        ),
        "{text}"
    );
}

#[test]
fn doctor_skips_registry_when_ljos_registry_check_is_off() {
    let (home, bin) = layout("registry-off");
    let log = home.join("curl-asked");
    let link = bin.join("curl");
    std::fs::remove_file(&link).unwrap();
    write_exe(
        &link,
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\nexit 0\n",
            log.display()
        ),
    );
    let (_, text) = doctor_args_env(
        &home,
        &format!("{}:/usr/bin:/bin", bin.display()),
        &["doctor", "--check-crates"],
        &[("LJOS_REGISTRY_CHECK", "off")],
    );
    assert!(
        !log.exists(),
        "doctor --check-crates called curl with LJOS_REGISTRY_CHECK=off"
    );
    assert!(
        text.contains("warn\tcrates.io\tlive lookup skipped because `LJOS_REGISTRY_CHECK=off`"),
        "{text}"
    );
}

#[test]
fn doctor_skips_live_registry_under_ci_and_aws_and_warns() {
    let base = seat_root::seat_root(ljos_cli::bookkeep::path_is_temp);
    std::fs::create_dir_all(&base).unwrap();
    let holder = tempfile::Builder::new()
        .prefix(".ljos-ci-reg-")
        .tempdir_in(&base)
        .unwrap();
    let home = holder.path();
    for dir in [
        ".config",
        ".local/share",
        ".local/state",
        ".cache/ljos",
        "run",
        "tmp",
        "bin",
    ] {
        std::fs::create_dir_all(home.join(dir)).unwrap();
    }
    let bin = home.join("bin");
    stubs(&bin);
    let log = home.join("curl-asked");
    let link = bin.join("curl");
    std::fs::remove_file(&link).unwrap();
    write_exe(
        &link,
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\nexit 0\n",
            log.display()
        ),
    );
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(home.join(".cache/ljos/crate-ljos"), "1.9.0\n").unwrap();

    for (var, val) in [("CI", "true"), ("AWS_EXECUTION_ENV", "AWS_ECS_FARGATE")] {
        let (_, text) = doctor_args_env(
            home,
            &format!("{}:/usr/bin:/bin", bin.display()),
            &["doctor", "--check-crates"],
            &[(var, val)],
        );
        assert!(
            !log.exists(),
            "{var}={val}: doctor --check-crates called curl:\n{}",
            std::fs::read_to_string(&log).unwrap_or_default()
        );
        assert!(
            text.contains(&format!(
                "warn\tcrates.io\tlive lookup skipped under automation ({var}); do not run `ljos doctor --check-crates` indiscriminately"
            )),
            "{var}={val}:\n{text}"
        );
        // Existing day-cache entries are still read without touching the network.
        assert!(
            text.contains(
                "not on PATH, and crates.io lists 1.9.0, so run `cargo install --locked ljos`."
            ),
            "{var}={val}:\n{text}"
        );
    }
}

#[test]
fn doctor_sends_curl_q_and_user_agent_and_caches_for_a_day() {
    let base = seat_root::seat_root(ljos_cli::bookkeep::path_is_temp);
    std::fs::create_dir_all(&base).unwrap();
    let holder = tempfile::Builder::new()
        .prefix(".ljos-persist-reg-")
        .tempdir_in(&base)
        .unwrap();
    let home = holder.path();
    for dir in [
        ".config",
        ".local/share",
        ".local/state",
        ".cache",
        "run",
        "tmp",
        "bin",
    ] {
        std::fs::create_dir_all(home.join(dir)).unwrap();
    }
    let bin = home.join("bin");
    stubs(&bin);
    let log = home.join("curl-argv");
    let link = bin.join("curl");
    std::fs::remove_file(&link).unwrap();
    write_exe(
        &link,
        &format!(
            r#"#!/bin/sh
printf '%s\n' "$*" >> '{log}'
printf '%s\n' '{{"vers":"1.2.3","yanked":false}}'
"#,
            log = log.display(),
        ),
    );
    let path = format!("{}:/usr/bin:/bin", bin.display());
    // Also exercise the visible alias `--do-cargo-check`.
    let (_, first) = doctor_args(home, &path, &["doctor", "--do-cargo-check"]);
    let argv_log = std::fs::read_to_string(&log).unwrap_or_default();
    let calls: Vec<&str> = argv_log.lines().collect();
    assert_eq!(calls.len(), 11, "{argv_log}\n{first}");
    let want_ua = format!(
        "ljos-doctor/{} (+https://github.com/leidarljos/ljos)",
        env!("CARGO_PKG_VERSION")
    );
    for line in &calls {
        assert!(
            line.starts_with("-q -fsS -A "),
            "curl must pass -q first and send -A:\n{line}"
        );
        assert!(
            line.contains(&want_ua),
            "missing User-Agent {want_ua:?}:\n{line}"
        );
        assert!(
            line.contains("https://index.crates.io/"),
            "must query sparse index:\n{line}"
        );
    }
    assert!(
        first.contains(
            "info\tcrates.io\tread https://index.crates.io/ (cached for 24h); do not run `ljos doctor --check-crates` indiscriminately"
        ),
        "{first}"
    );
    // A second run within 24h uses the persistent cache and makes zero curl calls.
    std::fs::remove_file(&log).unwrap();
    let (_, second) = doctor_args(home, &path, &["doctor", "--check-crates"]);
    assert!(
        !log.exists(),
        "second run hit curl despite 24h cache:\n{}",
        std::fs::read_to_string(&log).unwrap_or_default()
    );
    assert!(!second.contains("\tcrates.io\t"), "{second}");
}

#[test]
fn doctor_names_onboard_when_no_tracker_exists() {
    let (home, bin) = layout("none");
    let _ = std::fs::remove_file(bin.join("vissue"));
    // vissue is gone, so the row is the missing binary, which already
    // names the install. Put vissue back and leave the root unset so
    // identity says the seat is not inside a tracker.
    #[expect(
        clippy::disallowed_methods,
        reason = "links a path that is not a git hook"
    )]
    std::os::unix::fs::symlink("habitat", bin.join("vissue")).unwrap();
    let (code, text) = doctor(&home, &format!("{}:/usr/bin:/bin", bin.display()));
    assert_eq!(code, 1, "{text}");
    let row = format!(
        "info\ttickets\tno tracker at {}/.local/share/vissue/tracker, so run `ljos onboard`.\n",
        home.display()
    );
    assert!(text.contains(&row), "{text}");
    assert!(
        !text
            .lines()
            .any(|line| line.contains("tracker does not answer")),
        "{text}"
    );
}

/// A seat that has not onboarded has no tracker yet. The row says so and
/// names where onboard puts one, as the deed store row does. It does not
/// print vissue's refusal, which names a directory nobody chose as the
/// tracker and tells the person to pass `--root`.
#[test]
fn doctor_says_no_tracker_yet_without_vissues_refusal() {
    let (home, bin) = layout("none-yet");
    let _ = std::fs::remove_file(bin.join("vissue"));
    #[expect(
        clippy::disallowed_methods,
        reason = "links a path that is not a git hook"
    )]
    std::os::unix::fs::symlink("habitat", bin.join("vissue")).unwrap();
    let (_, text) = doctor(&home, &format!("{}:/usr/bin:/bin", bin.display()));
    let row = text
        .lines()
        .find(|line| line.contains("\ttickets\t"))
        .unwrap_or_else(|| panic!("no tickets row:\n{text}"));
    assert!(!row.contains("vissue failed"), "{row}");
    assert!(!row.contains("--root"), "{row}");
    assert!(!row.contains("VISSUE_ROOT"), "{row}");
    assert_eq!(
        row,
        format!(
            "info\ttickets\tno tracker at {}/.local/share/vissue/tracker, so run `ljos onboard`.",
            home.display()
        )
    );
}
