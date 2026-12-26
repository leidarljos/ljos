//! End-to-end tests for project-local in-repo tickets, selective encryption,
//! append-only `.srec` secrets, and `ljos audit` sealed verification.

ljos_test_boot::harness!();

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn vissue_supports_in_repo() -> bool {
    #[expect(
        clippy::disallowed_methods,
        reason = "probes whether vissue on PATH supports in-repo sealed tickets"
    )]
    let out = Command::new("vissue")
        .args(["init", "--help"])
        .stdin(Stdio::null())
        .output();
    match out {
        Ok(o) if o.status.success() => true,
        _ => {
            if std::env::var_os("LJOS_REQUIRE_IN_REPO_VISSUE").is_some() {
                panic!("vissue on PATH does not support `init --help`");
            }
            false
        }
    }
}

struct Env {
    dir: tempfile::TempDir,
    repo: PathBuf,
    home: PathBuf,
    gitconfig: PathBuf,
}

impl Env {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("project");
        let home = dir.path().join("home");
        let gitconfig = dir.path().join("gitconfig");
        std::fs::create_dir_all(&repo).unwrap();
        std::fs::create_dir_all(home.join(".config/ljos")).unwrap();
        std::fs::create_dir_all(home.join(".local/share")).unwrap();
        std::fs::create_dir_all(home.join(".local/state")).unwrap();
        std::fs::create_dir_all(dir.path().join("run")).unwrap();

        #[expect(
            clippy::disallowed_methods,
            reason = "writes git config for isolated test repository"
        )]
        std::fs::write(
            &gitconfig,
            "[user]\n\tname = Ada\n\temail = ada@example.test\n\
             [core]\n\thooksPath = /dev/null\n[commit]\n\tgpgsign = false\n\
             [init]\n\tdefaultBranch = main\n",
        )
        .unwrap();

        let env = Self {
            dir,
            repo,
            home,
            gitconfig,
        };
        env.git(&["init", "-q"]);
        #[expect(clippy::disallowed_methods, reason = "writes initial repository file")]
        std::fs::write(env.repo.join("README.md"), "# demo\n").unwrap();
        env.git(&["add", "README.md"]);
        env.git(&["commit", "-q", "-m", "initial commit"]);
        env
    }

    fn git(&self, args: &[&str]) -> Output {
        #[expect(
            clippy::disallowed_methods,
            reason = "runs git in isolated test repository"
        )]
        let out = Command::new("git")
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .args(args)
            .current_dir(&self.repo)
            .env("GIT_CONFIG_GLOBAL", &self.gitconfig)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?} failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        out
    }

    fn ljos_in(
        &self,
        cwd: &Path,
        args: &[&str],
        extra: &[(&str, &str)],
        stdin: Option<&[u8]>,
    ) -> Output {
        #[expect(clippy::disallowed_methods, reason = "runs ljos binary under test")]
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ljos"));
        cmd.args(args)
            .current_dir(cwd)
            .env_clear()
            .env(ljos_test_boot::GIT_CEILING, ljos_test_boot::git_ceiling())
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", self.home.join(".config"))
            .env("XDG_DATA_HOME", self.home.join(".local/share"))
            .env("XDG_STATE_HOME", self.home.join(".local/state"))
            .env("XDG_RUNTIME_DIR", self.dir.path().join("run"))
            .env("GIT_CONFIG_GLOBAL", &self.gitconfig)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("PACKSET_URL", "off")
            .env("LJOS_SEAT", "ada")
            .env("LJOS_HOOKD", "off")
            .env("LJOS_TRACKER_GIT", "commit")
            .env("LJOS_USER_RULES_SYNC", "off")
            .env("VISSUE_NO_ROUTE", "1")
            .env("NO_COLOR", "1");
        for (k, v) in extra {
            cmd.env(k, v);
        }
        if let Some(bytes) = stdin {
            cmd.stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            let mut child = cmd.spawn().unwrap();
            child.stdin.take().unwrap().write_all(bytes).unwrap();
            child.wait_with_output().unwrap()
        } else {
            cmd.stdin(Stdio::null()).output().unwrap()
        }
    }

    fn ljos(&self, args: &[&str]) -> Output {
        self.ljos_in(&self.repo, args, &[], None)
    }
}

fn dump(out: &Output) -> String {
    format!(
        "status={:?}\nstdout:\n{}\nstderr:\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[test]
fn in_repo_init_file_encrypt_secrets_audit_and_tamper() {
    if !vissue_supports_in_repo() {
        return;
    }
    let env = Env::new();

    // 1. Initialize an in-repo ticket store with automatic age keygen.
    let init = env.ljos(&["init", "--project", "demo", "--json"]);
    assert!(init.status.success(), "init failed:\n{}", dump(&init));
    assert!(env.repo.join(".ljos/tickets/vissue.toml").is_file());
    assert!(env.repo.join(".ljos/tickets/.gitattributes").is_file());
    let cfg = std::fs::read_to_string(env.repo.join(".ljos/tickets/vissue.toml")).unwrap();
    assert!(cfg.contains("default_project = \"demo\""), "{cfg}");
    assert!(cfg.contains("age1"), "{cfg}");
    let attrs = std::fs::read_to_string(env.repo.join(".ljos/tickets/.gitattributes")).unwrap();
    assert!(attrs.contains("*.srec -diff -merge"), "{attrs}");
    assert!(env.home.join(".config/vissue/age.key").is_file());

    // Commit tracker initialization into the repo so git status is clean.
    env.git(&["add", ".ljos"]);
    env.git(&["commit", "-q", "-m", "chore: initialize in-repo tracker"]);

    // 2. File a plaintext ticket using default_project (no -p required).
    let plain = env.ljos(&["file", "Public roadmap item", "--top"]);
    assert!(
        plain.status.success(),
        "plain file failed:\n{}",
        dump(&plain)
    );
    let plain_id = String::from_utf8_lossy(&plain.stdout).trim().to_string();
    assert!(plain_id.starts_with("demo-"), "plain_id={plain_id}");
    assert!(env
        .repo
        .join(format!(".ljos/tickets/projects/demo/issues/{plain_id}.org"))
        .is_file());

    // 3. File an encrypted ticket directly with `--encrypt`.
    let enc = env.ljos(&[
        "file",
        "Encrypted incident ticket",
        "--top",
        "--encrypt",
        "--body",
        "Sensitive rotation plan",
    ]);
    assert!(enc.status.success(), "encrypt file failed:\n{}", dump(&enc));
    let enc_id = String::from_utf8_lossy(&enc.stdout).trim().to_string();
    assert!(enc_id.starts_with("demo-"), "enc_id={enc_id}");
    let sealed_dir = env.repo.join(format!(
        ".ljos/tickets/projects/demo/issues/{enc_id}.sealed"
    ));
    assert!(
        sealed_dir.is_dir(),
        "expected sealed dir {}",
        sealed_dir.display()
    );
    assert!(!env
        .repo
        .join(format!(".ljos/tickets/projects/demo/issues/{enc_id}.org"))
        .exists());

    // 4. Append text and binary secrets without rewriting prior `.srec` files.
    let initial_chunks: Vec<PathBuf> = std::fs::read_dir(&sealed_dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    assert_eq!(initial_chunks.len(), 1);
    let initial_bytes = std::fs::read(&initial_chunks[0]).unwrap();

    let add_text = env.ljos(&[
        "secret",
        "add",
        &enc_id,
        "api-token",
        "--value",
        "tok-alpha-98765",
    ]);
    assert!(
        add_text.status.success(),
        "secret add text failed:\n{}",
        dump(&add_text)
    );

    let bin_payload: &[u8] = &[0x00, 0x01, 0xff, 0xfe, 0x42, 0x0a, 0x7f];
    let add_bin = env.ljos_in(
        &env.repo,
        &["secret", "add", &enc_id, "cert-bin", "--stdin"],
        &[],
        Some(bin_payload),
    );
    assert!(
        add_bin.status.success(),
        "secret add binary failed:\n{}",
        dump(&add_bin)
    );

    // Original chunk must be byte-for-byte untouched (append-only).
    assert_eq!(std::fs::read(&initial_chunks[0]).unwrap(), initial_bytes);
    let chunk_count = std::fs::read_dir(&sealed_dir)
        .unwrap()
        .flatten()
        .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("srec"))
        .count();
    assert_eq!(chunk_count, 3, "expected 1 snapshot + 2 secret chunks");

    // 5. `ljos secret list` shows metadata only; `ljos show` never leaks secret values.
    let listed = env.ljos(&["secret", "list", &enc_id, "--json"]);
    assert!(
        listed.status.success(),
        "secret list failed:\n{}",
        dump(&listed)
    );
    let listed_txt = String::from_utf8_lossy(&listed.stdout);
    assert!(listed_txt.contains("api-token"), "{listed_txt}");
    assert!(listed_txt.contains("cert-bin"), "{listed_txt}");
    assert!(!listed_txt.contains("tok-alpha-98765"), "{listed_txt}");

    let shown = env.ljos(&["show", &enc_id]);
    assert!(shown.status.success(), "show failed:\n{}", dump(&shown));
    let shown_txt = String::from_utf8_lossy(&shown.stdout);
    assert!(
        shown_txt.contains("Encrypted incident ticket"),
        "{shown_txt}"
    );
    assert!(shown_txt.contains("sealed:"), "{shown_txt}");
    assert!(!shown_txt.contains("tok-alpha-98765"), "{shown_txt}");

    let shown_sec = env.ljos(&["show", &enc_id, "--secrets"]);
    assert!(
        shown_sec.status.success(),
        "show --secrets failed:\n{}",
        dump(&shown_sec)
    );
    let shown_sec_txt = String::from_utf8_lossy(&shown_sec.stdout);
    assert!(shown_sec_txt.contains("tok-alpha-98765"), "{shown_sec_txt}");

    // 6. `ljos secret get` returns exact text (`--raw`) and exact binary bytes.
    let got_text = env.ljos(&["secret", "get", &enc_id, "api-token", "--raw"]);
    assert!(
        got_text.status.success(),
        "secret get text failed:\n{}",
        dump(&got_text)
    );
    assert_eq!(got_text.stdout, b"tok-alpha-98765");

    let got_text_nl = env.ljos(&["secret", "get", &enc_id, "api-token"]);
    assert!(
        got_text_nl.status.success(),
        "secret get text nl failed:\n{}",
        dump(&got_text_nl)
    );
    assert_eq!(got_text_nl.stdout, b"tok-alpha-98765\n");

    let got_bin = env.ljos(&["secret", "get", &enc_id, "cert-bin"]);
    assert!(
        got_bin.status.success(),
        "secret get bin failed:\n{}",
        dump(&got_bin)
    );
    assert_eq!(got_bin.stdout, bin_payload);

    // 7. Revoke one secret and verify `secret list --all` and `ljos audit` pass.
    let revoked = env.ljos(&[
        "secret",
        "revoke",
        &enc_id,
        "api-token",
        "--reason",
        "rotated",
    ]);
    assert!(
        revoked.status.success(),
        "secret revoke failed:\n{}",
        dump(&revoked)
    );

    let listed_all = env.ljos(&["secret", "list", &enc_id, "--all", "--json"]);
    assert!(
        listed_all.status.success(),
        "secret list --all failed:\n{}",
        dump(&listed_all)
    );
    let listed_all_txt = String::from_utf8_lossy(&listed_all.stdout);
    assert!(listed_all_txt.contains("rotated"), "{listed_all_txt}");

    let audit_ok = env.ljos(&["audit", &enc_id, "--json"]);
    assert!(
        audit_ok.status.success(),
        "audit clean failed:\n{}",
        dump(&audit_ok)
    );
    let audit_json: serde_json::Value = serde_json::from_slice(&audit_ok.stdout).unwrap();
    assert_eq!(audit_json["verdict"], "pass", "{audit_json}");
    assert_eq!(audit_json["ok"], true, "{audit_json}");
    assert_eq!(audit_json["sealed"]["ok"], true, "{audit_json}");
    assert_eq!(audit_json["sealed"]["records_checked"], 4, "{audit_json}");
    assert_eq!(audit_json["sealed"]["active_secrets"], 1, "{audit_json}");
    assert_eq!(audit_json["sealed"]["revoked_secrets"], 1, "{audit_json}");

    // 8. Seal and unseal an existing plaintext ticket.
    let sealed_plain = env.ljos(&["seal", &plain_id]);
    assert!(
        sealed_plain.status.success(),
        "seal failed:\n{}",
        dump(&sealed_plain)
    );
    assert!(env
        .repo
        .join(format!(
            ".ljos/tickets/projects/demo/issues/{plain_id}.sealed"
        ))
        .is_dir());
    assert!(!env
        .repo
        .join(format!(".ljos/tickets/projects/demo/issues/{plain_id}.org"))
        .exists());

    let unsealed_plain = env.ljos(&["unseal", &plain_id]);
    assert!(
        unsealed_plain.status.success(),
        "unseal failed:\n{}",
        dump(&unsealed_plain)
    );
    assert!(env
        .repo
        .join(format!(".ljos/tickets/projects/demo/issues/{plain_id}.org"))
        .is_file());

    // 9. Tampering with a `.srec` file causes `ljos audit` to FAIL (exit 1).
    let mut env_json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&initial_chunks[0]).unwrap()).unwrap();
    let ct = env_json["ct"].as_str().unwrap();
    let mut ct_bytes = ct.as_bytes().to_vec();
    let mid = ct_bytes.len() / 2;
    ct_bytes[mid] = if ct_bytes[mid] == b'A' { b'B' } else { b'A' };
    env_json["ct"] = serde_json::Value::String(String::from_utf8(ct_bytes).unwrap());
    #[expect(
        clippy::disallowed_methods,
        reason = "tampers with sealed chunk to test integrity verification"
    )]
    std::fs::write(
        &initial_chunks[0],
        serde_json::to_string(&env_json).unwrap(),
    )
    .unwrap();

    let audit_bad = env.ljos(&["audit", &enc_id, "--json"]);
    assert_eq!(
        audit_bad.status.code(),
        Some(1),
        "tampered audit should exit 1:\n{}",
        dump(&audit_bad)
    );
    let audit_bad_json: serde_json::Value = serde_json::from_slice(&audit_bad.stdout).unwrap();
    assert_eq!(audit_bad_json["verdict"], "fail", "{audit_bad_json}");
    assert_eq!(audit_bad_json["ok"], false, "{audit_bad_json}");
    assert_eq!(audit_bad_json["sealed"]["ok"], false, "{audit_bad_json}");
    assert!(
        !audit_bad_json["sealed"]["errors"]
            .as_array()
            .unwrap()
            .is_empty(),
        "{audit_bad_json}"
    );
}

#[test]
fn in_repo_flag_overrides_external_vissue_root_and_errors_without_opt_in() {
    if !vissue_supports_in_repo() {
        return;
    }
    let env = Env::new();
    let ext_root = env.dir.path().join("external-tracker");
    std::fs::create_dir_all(ext_root.join("Software/ext")).unwrap();
    #[expect(
        clippy::disallowed_methods,
        reason = "writes external tracker config for precedence test"
    )]
    std::fs::write(ext_root.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();

    // Without `.ljos/tickets`, `--in-repo` errors clearly and names `ljos init`.
    let missing = env.ljos_in(
        &env.repo,
        &["--in-repo", "ready"],
        &[("VISSUE_ROOT", ext_root.to_str().unwrap())],
        None,
    );
    assert!(
        !missing.status.success(),
        "expected failure without in-repo tracker:\n{}",
        dump(&missing)
    );
    let err = String::from_utf8_lossy(&missing.stderr);
    assert!(err.contains("ljos init"), "expected hint in stderr: {err}");

    // Initialize in-repo store EVEN WITH external VISSUE_ROOT set (`init --project` must not park cwd),
    // then `--in-repo file` and `--in-repo show` must land in `.ljos/tickets`, not `ext_root`.
    let init = env.ljos_in(
        &env.repo,
        &["init", "--project", "local"],
        &[("VISSUE_ROOT", ext_root.to_str().unwrap())],
        None,
    );
    assert!(init.status.success(), "init failed:\n{}", dump(&init));
    assert!(
        env.repo.join(".ljos/tickets/vissue.toml").is_file(),
        "init with VISSUE_ROOT set must initialize repo checkout, not parked cwd:\n{}",
        dump(&init)
    );

    let filed = env.ljos_in(
        &env.repo,
        &["--in-repo", "file", "Local repo ticket", "--top"],
        &[("VISSUE_ROOT", ext_root.to_str().unwrap())],
        None,
    );
    assert!(
        filed.status.success(),
        "in-repo file failed:\n{}",
        dump(&filed)
    );
    let id = String::from_utf8_lossy(&filed.stdout).trim().to_string();
    assert!(id.starts_with("local-"), "expected local- id, got {id}");
    assert!(env
        .repo
        .join(format!(".ljos/tickets/projects/local/issues/{id}.org"))
        .is_file());
    assert!(!ext_root
        .join(format!("Software/local/issues/{id}.org"))
        .exists());

    // `--in-repo show <id>` with external VISSUE_ROOT set must also stay in repo cwd and read the in-repo ticket.
    let shown = env.ljos_in(
        &env.repo,
        &["--in-repo", "show", &id],
        &[("VISSUE_ROOT", ext_root.to_str().unwrap())],
        None,
    );
    assert!(
        shown.status.success(),
        "in-repo show failed:\n{}",
        dump(&shown)
    );
    assert!(
        String::from_utf8_lossy(&shown.stdout).contains("Local repo ticket"),
        "{}",
        dump(&shown)
    );
}
