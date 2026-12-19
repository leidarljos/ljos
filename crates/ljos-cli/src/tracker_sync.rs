//! Whether the tracker checkout still has work the other hosts cannot see.
//!
//! Unpushed commits and uncommitted issue edits are one line, with the
//! command that publishes them. Finish pushes the commits when the tracker
//! config allows a push. Stray edits are left for that command.

use std::path::Path;

/// What parts [`tracker_sync_line`]'s counts from its fix.
pub(crate) const FIX: &str = "; fix: ";

/// The line a digest and a sitting print when the tracker has drifted.
/// `None` when it is caught up, or when it is not a checkout.
#[must_use]
pub fn tracker_sync_line() -> Option<String> {
    let layout = vissue_core::Layout::resolve(None, None).ok()?;
    let root = layout.root();
    let unpushed = unpushed_count(root).unwrap_or(0);
    let edits = org_edits(root);
    if unpushed == 0 && edits.count == 0 {
        return None;
    }
    let phrase = counts_phrase(unpushed, edits.count);
    let fix = fix_command(root, unpushed, &edits);
    Some(format!("tracker: {phrase}{FIX}{fix}\n"))
}

/// Push tracker commits a finish did not already push.
///
/// Empty when the config does not push, nothing is waiting, a push is
/// already running, or the checkout has no remote. Edits are not committed.
#[must_use]
pub fn push_leftover() -> String {
    if !allows_push() {
        return String::new();
    }
    let Ok(layout) = vissue_core::Layout::resolve(None, None) else {
        return String::new();
    };
    let root = layout.root().to_path_buf();
    if crate::tracker_push_logs().0 || !has_remote(&root) {
        return String::new();
    }
    let Some(waiting) = unpushed_count(&root).filter(|n| *n > 0) else {
        return String::new();
    };
    // Resolve what an implicit push would update before doing any network
    // write. Only the primary remote's default branch is published, and only
    // when every unpushed commit touches tracker-managed paths (never piggyback
    // unpushed private notes onto an implicit tracker write).
    let Some(destination) = safe_push_destination(&root) else {
        return String::new();
    };
    if !non_tracker_unpushed_paths(&root, &destination).is_empty() {
        return String::new();
    }
    match crate::tracker_push::publish_explicit(&root, &destination.remote, &destination.branch) {
        Ok(()) => {
            crate::clear_push_refusal();
            format!("tracker git: pushed {waiting}\n")
        }
        Err(why) if crate::call_deadline::stalled(&why) => String::new(),
        Err(why) => match crate::tracker_push::not_reached(&why) {
            Some(said) => format!(
                "tracker git: {}\n",
                crate::tracker_push::not_reached_clause(said)
            ),
            None => {
                crate::record_push_refusal(&why);
                format!("tracker git: push refused: {why}\n")
            }
        },
    }
}

fn allows_push() -> bool {
    let mode = crate::sidecar_log::effective_tracker_git_mode();
    !matches!(mode.as_str(), "off" | "0" | "false" | "commit")
        && !crate::sidecar_log::is_log_mode_value(Some(&mode))
}

fn git_leaves_edits() -> bool {
    matches!(
        crate::sidecar_log::effective_tracker_git_mode().as_str(),
        "off" | "0" | "false"
    )
}

fn unpushed_count(root: &Path) -> Option<u64> {
    let up = crate::tracker_upstream(root)?;
    let range = format!("{up}..HEAD");
    crate::git_ok_stdout(root, &["rev-list", "--count", &range])?
        .trim()
        .parse()
        .ok()
}

fn has_remote(root: &Path) -> bool {
    crate::git_ok_stdout(root, &["remote"])
        .is_some_and(|text| text.lines().any(|line| !line.trim().is_empty()))
}

pub(crate) struct PushDestination {
    pub(crate) remote: String,
    pub(crate) branch: String,
}

/// The destination Git's configured implicit push would use, but only
/// when it is exactly `origin`'s default branch.
pub(crate) fn safe_push_destination(root: &Path) -> Option<PushDestination> {
    let push = push_ref(root)?;
    let default = remote_default_branch(root, "origin")?;
    destination_if_default(&push, default)
}

/// What [`safe_push_destination`] answers from local refs alone.
pub(crate) enum LocalPushDestination {
    Found(PushDestination),
    NotOriginDefault,
    /// `refs/remotes/origin/HEAD` is not recorded, so only the remote knows.
    Unrecorded,
}

/// [`safe_push_destination`] without asking the remote for its default
/// branch.
pub(crate) fn local_push_destination(root: &Path) -> LocalPushDestination {
    let Some(push) = push_ref(root).filter(|push| push.starts_with("refs/remotes/origin/")) else {
        return LocalPushDestination::NotOriginDefault;
    };
    let Some(default) = recorded_default_branch(root, "origin") else {
        return LocalPushDestination::Unrecorded;
    };
    match destination_if_default(&push, default) {
        Some(destination) => LocalPushDestination::Found(destination),
        None => LocalPushDestination::NotOriginDefault,
    }
}

fn push_ref(root: &Path) -> Option<String> {
    let push = crate::git_ok_stdout(root, &["rev-parse", "--symbolic-full-name", "@{push}"])?;
    Some(push.trim().to_string())
}

fn destination_if_default(push: &str, default: String) -> Option<PushDestination> {
    let expected = format!("refs/remotes/origin/{default}");
    if push != expected {
        return None;
    }
    Some(PushDestination {
        remote: "origin".to_string(),
        branch: default,
    })
}

/// Whether `path` (repository-relative, slash-separated) belongs to the
/// issue/seat/memory tracker rather than user notes or project source.
pub(crate) fn is_tracker_managed_path(path: &str) -> bool {
    let trimmed = path.trim().trim_start_matches("./");
    if trimmed.is_empty() {
        return true;
    }
    if matches!(
        trimmed,
        "vissue.toml"
            | ".ljos-seat-keys"
            | ".ljos-seats.toml"
            | ".gitattributes"
            | ".gitignore"
            | ".vault-events"
            | ".vault-events.jsonl"
            | ".vault-events.lock"
            | "issues.org"
            | "issues-archive.org"
    ) {
        return true;
    }
    if trimmed.starts_with(".ljos/")
        || trimmed.starts_with(".deedar/")
        || trimmed.starts_with(".vissue/")
        || trimmed.starts_with("Issues/")
        || trimmed.starts_with("deeds/")
    {
        return true;
    }
    if trimmed.ends_with("/vissue.toml")
        || trimmed.ends_with("/issues.org")
        || trimmed.ends_with("/issues-archive.org")
        || trimmed.ends_with("/.vault-events")
        || trimmed.ends_with("/.vault-events.jsonl")
    {
        return true;
    }
    if (trimmed.ends_with(".org") || trimmed.ends_with(".srec"))
        && (trimmed.starts_with("issues/") || trimmed.contains("/issues/"))
    {
        return true;
    }
    false
}

/// Repository-relative paths touched by unpushed commits ahead of `destination`
/// that are outside tracker-managed files. Empty when every unpushed commit
/// touches only tracker files (or is empty).
pub(crate) fn non_tracker_unpushed_paths(
    root: &Path,
    destination: &PushDestination,
) -> Vec<String> {
    let remote_ref = format!("refs/remotes/{}/{}", destination.remote, destination.branch);
    let range = format!("{remote_ref}..HEAD");
    let Some(out) = crate::git_ok_stdout(
        root,
        &[
            "-c",
            "core.quotePath=false",
            "log",
            "--format=",
            "--name-only",
            &range,
        ],
    ) else {
        return Vec::new();
    };
    let mut foreign = Vec::new();
    for line in out.lines() {
        let p = line.trim();
        if p.is_empty() || is_tracker_managed_path(p) {
            continue;
        }
        if !foreign.iter().any(|existing| existing == p) {
            foreign.push(p.to_string());
        }
    }
    foreign
}

fn recorded_default_branch(root: &Path, remote: &str) -> Option<String> {
    let remote_head = format!("refs/remotes/{remote}/HEAD");
    let target = crate::git_ok_stdout(root, &["symbolic-ref", "--quiet", &remote_head])?;
    let prefix = format!("refs/remotes/{remote}/");
    let branch = target.trim().strip_prefix(&prefix)?;
    (!branch.is_empty()).then(|| branch.to_string())
}

fn remote_default_branch(root: &Path, remote: &str) -> Option<String> {
    if let Some(branch) = recorded_default_branch(root, remote) {
        return Some(branch);
    }
    // Commit mode (and sidecar log mode with push disabled) publishes nothing.
    // The fallback asks the remote which branch HEAD names. A private remote
    // with no credential fails at once: git does not prompt.
    let mode = crate::sidecar_log::effective_tracker_git_mode();
    if mode == "commit"
        || (crate::sidecar_log::is_log_mode_value(Some(&mode))
            && !crate::sidecar_log::push_enabled())
    {
        return None;
    }
    let out = crate::git_ok_stdout(root, &["ls-remote", "--symref", remote, "HEAD"])?;
    out.lines().find_map(|line| {
        let target = line.strip_prefix("ref: refs/heads/")?;
        let (branch, name) = target.split_once('\t')?;
        (name == "HEAD" && !branch.is_empty()).then(|| branch.to_string())
    })
}

struct OrgEdits {
    count: usize,
    untracked: Vec<String>,
}

fn org_edits(root: &Path) -> OrgEdits {
    if git_leaves_edits() {
        return OrgEdits {
            count: 0,
            untracked: Vec::new(),
        };
    }
    let Some(status) = crate::git_ok_stdout(
        root,
        &["status", "--porcelain", "--untracked-files=all", "--", "."],
    ) else {
        return OrgEdits {
            count: 0,
            untracked: Vec::new(),
        };
    };
    let tracked_sidecar = crate::sidecar_log::tracked_unflushed_paths(root);
    let mut edits = OrgEdits {
        count: 0,
        untracked: Vec::new(),
    };
    for line in status.lines() {
        let Some(path) = line.get(3..) else {
            continue;
        };
        let path = path.rsplit(" -> ").next().unwrap_or(path).trim_matches('"');
        if (!path.ends_with(".org") && !path.ends_with(".srec")) || tracked_sidecar.contains(path) {
            continue;
        }
        edits.count += 1;
        if line.starts_with("??") {
            edits.untracked.push(path.to_string());
        }
    }
    edits
}

fn counts_phrase(unpushed: u64, edits: usize) -> String {
    let mut parts = Vec::new();
    if unpushed == 1 {
        parts.push("1 unpushed".to_string());
    } else if unpushed > 1 {
        parts.push(format!("{unpushed} unpushed"));
    }
    if edits == 1 {
        parts.push("1 uncommitted edit".to_string());
    } else if edits > 1 {
        parts.push(format!("{edits} uncommitted edits"));
    }
    parts.join(", ")
}

fn fix_command(root: &Path, unpushed: u64, edits: &OrgEdits) -> String {
    let quoted = crate::tools::sh_quote(&root.display().to_string());
    let mut parts = Vec::new();
    if edits.count > 0 {
        let message = crate::tools::sh_quote("tracker: commit issue edits");
        parts.push(format!("git -C {quoted} add -u -- ."));
        if !edits.untracked.is_empty() {
            let paths = edits
                .untracked
                .iter()
                .map(|path| crate::tools::sh_quote(path))
                .collect::<Vec<_>>()
                .join(" ");
            parts.push(format!("git -C {quoted} add -- {paths}"));
        }
        parts.push(format!("git -C {quoted} commit -m {message}"));
    }
    // A commit of the edits is itself unpushed, so the fix publishes
    // only when the configured destination is the permitted default.
    if unpushed > 0 || (edits.count > 0 && has_remote(root)) {
        if let Some(destination) = safe_push_destination(root) {
            let remote = crate::tools::sh_quote(&destination.remote);
            let spec = crate::tools::sh_quote(&format!("HEAD:refs/heads/{}", destination.branch));
            parts.push(format!("git -C {quoted} push {remote} {spec}"));
        }
    }
    parts.join(" && ")
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    fn git(dir: &Path, args: &[&str]) {
        let out = crate::git_cmd()
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn checkout(dir: &Path) -> (std::path::PathBuf, std::path::PathBuf) {
        let origin = dir.join("origin.git");
        let root = dir.join("tracker");
        git(
            dir,
            &[
                "init",
                "-q",
                "--bare",
                "-b",
                "main",
                origin.to_str().unwrap(),
            ],
        );
        std::fs::create_dir_all(root.join("Software/probe")).unwrap();
        git(&root, &["init", "-q", "-b", "main"]);
        for (key, value) in [
            ("user.email", "seat@example.invalid"),
            ("user.name", "seat"),
            ("commit.gpgsign", "false"),
            ("core.hooksPath", "/dev/null"),
        ] {
            git(&root, &["config", key, value]);
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            root.join("Software/probe/issues.org"),
            "* TODO [#C] a\n:PROPERTIES:\n:ID:         probe-a\n:END:\n",
        )
        .unwrap();
        git(&root, &["add", "."]);
        git(&root, &["commit", "-q", "-m", "seed"]);
        git(
            &root,
            &["remote", "add", "origin", origin.to_str().unwrap()],
        );
        git(&root, &["push", "-q", "-u", "origin", "HEAD"]);
        (root, origin)
    }

    fn isolate(root: &Path) {
        unsafe {
            std::env::set_var("VISSUE_ROOT", root);
            std::env::remove_var("ISSUE_ROOT");
            std::env::remove_var("LJOS_TRACKER_GIT");
            std::env::set_var("PACKSET_URL", "off");
        }
    }

    #[test]
    fn the_sync_line_names_the_count_and_the_fix() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let (root, _) = checkout(dir.path());
        isolate(&root);
        assert!(super::tracker_sync_line().is_none());

        git(&root, &["commit", "-q", "--allow-empty", "-m", "again"]);
        let line = super::tracker_sync_line().unwrap();
        assert!(line.starts_with("tracker: 1 unpushed; fix: "), "{line}");
        assert!(line.contains("git -C "), "{line}");
        assert!(
            line.contains("push 'origin' 'HEAD:refs/heads/main'"),
            "{line}"
        );
        assert!(!line.contains("uncommitted"), "{line}");

        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(root.join("Software/probe/issues.org"), "* DONE [#C] a\n").unwrap();
        std::fs::create_dir_all(root.join("Software/probe/issues")).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(root.join("Software/probe/issues/extra.org"), "* TODO b\n").unwrap();
        let both = super::tracker_sync_line().unwrap();
        assert!(both.contains("1 unpushed, 2 uncommitted edits"), "{both}");
        assert!(both.contains("add -u -- ."), "{both}");
        assert!(
            both.contains("add -- 'Software/probe/issues/extra.org'"),
            "{both}"
        );
        assert!(!both.contains("add -- ."), "{both}");
        assert!(both.contains("commit -m "), "{both}");
        assert!(
            both.contains("push 'origin' 'HEAD:refs/heads/main'"),
            "{both}"
        );

        unsafe { std::env::set_var("LJOS_TRACKER_GIT", "off") };
        let off = super::tracker_sync_line().unwrap();
        assert!(off.contains("1 unpushed"), "{off}");
        assert!(!off.contains("uncommitted"), "{off}");

        unsafe { std::env::remove_var("LJOS_TRACKER_GIT") };
        git(&root, &["add", "."]);
        git(&root, &["commit", "-q", "-m", "edits"]);
        git(&root, &["push", "-q"]);
        assert!(super::tracker_sync_line().is_none());

        let full = "tracker: 1 unpushed, 2 uncommitted edits; fix: git -C 'x' add -u -- . && git -C 'x' add -- 'Software/other/issues.org' && git -C 'x' commit -m 'tracker: commit issue edits'\n\
== doctor\nok\tmemory\tanswers\n\
warn\ttickets\tvissue 0.22.0 root=x prefix=Software; 1 unpushed; uncommitted issue edits in Software/other/issues.org and 1 more; commit them in x or no other host sees them\n";
        let short = crate::compact_sitting(full, "probe-a");
        assert!(
            !short.contains("unpushed") && !short.contains("uncommitted"),
            "{short}"
        );
        assert!(!short.contains("git -C"), "{short}");
        assert!(!short.contains("Software/other"), "{short}");
    }

    #[test]
    fn finish_pushes_when_the_config_allows_it() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let (root, origin) = checkout(dir.path());
        isolate(&root);
        git(
            &root,
            &["commit", "-q", "--allow-empty", "-m", "local only"],
        );
        let said = super::push_leftover();
        assert!(said.contains("pushed 1"), "{said}");
        let ahead = crate::git_cmd()
            .arg("-C")
            .arg(&root)
            .args(["rev-list", "--count", "origin/main..HEAD"])
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&ahead.stdout).trim(), "0");
        let _ = origin;

        git(&root, &["commit", "-q", "--allow-empty", "-m", "held"]);
        unsafe { std::env::set_var("LJOS_TRACKER_GIT", "commit") };
        assert!(super::push_leftover().is_empty());
        let still = crate::git_cmd()
            .arg("-C")
            .arg(&root)
            .args(["rev-list", "--count", "origin/main..HEAD"])
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&still.stdout).trim(), "1");
    }

    fn review_heads(origin: &Path) -> String {
        let out = crate::git_cmd()
            .arg("--git-dir")
            .arg(origin)
            .args([
                "for-each-ref",
                "--format=%(refname) %(objectname:short)",
                "refs/heads",
            ])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    #[test]
    fn review_repro_finish_pushes_a_new_branch_that_is_not_the_default() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let (root, origin) = checkout(dir.path());
        isolate(&root);
        git(&root, &["remote", "set-head", "origin", "main"]);
        git(&root, &["checkout", "-q", "-b", "wip"]);
        git(&root, &["commit", "-q", "--allow-empty", "-m", "on wip"]);
        let said = super::push_leftover();
        let heads = review_heads(&origin);
        assert!(!heads.contains("refs/heads/wip"), "said={said:?}\n{heads}");
        assert!(said.is_empty(), "{said}");
    }

    #[test]
    fn review_repro_finish_pushes_a_tracked_feature_branch() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let (root, origin) = checkout(dir.path());
        isolate(&root);
        git(&root, &["checkout", "-q", "-b", "feature"]);
        git(&root, &["push", "-q", "-u", "origin", "feature"]);
        let before = review_heads(&origin);
        git(
            &root,
            &["commit", "-q", "--allow-empty", "-m", "feature work"],
        );
        let said = super::push_leftover();
        let after = review_heads(&origin);
        assert_eq!(before, after, "said={said:?}");
        assert!(said.is_empty(), "{said}");
    }

    #[test]
    fn review_repro_the_suggested_fix_leaves_a_new_issue_file() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let (root, _) = checkout(dir.path());
        isolate(&root);
        std::fs::create_dir_all(root.join("Software/probe/issues")).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(root.join("Software/probe/issues/extra.org"), "* TODO b\n").unwrap();
        let line = super::tracker_sync_line().unwrap();
        let fix = line.split_once("fix: ").unwrap().1.trim().to_string();
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let ran = std::process::Command::new("sh")
            .arg("-c")
            .arg(&fix)
            .output()
            .unwrap();
        let again = super::tracker_sync_line();
        assert!(
            again.is_none(),
            "fix={fix}\nexit={:?} {}\nstill: {again:?}",
            ran.status.code(),
            String::from_utf8_lossy(&ran.stderr)
        );
    }

    #[test]
    fn review_repro_a_feature_branch_with_no_upstream_counts_as_unpushed() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let (root, origin) = checkout(dir.path());
        isolate(&root);
        git(&root, &["remote", "set-head", "origin", "main"]);
        git(&root, &["checkout", "-q", "-b", "feature"]);
        git(
            &root,
            &["commit", "-q", "--allow-empty", "-m", "local only"],
        );
        let line = super::tracker_sync_line().unwrap();
        assert!(line.contains("1 unpushed"), "{line}");
        let said = super::push_leftover();
        assert!(said.is_empty(), "{said}");
        let heads = review_heads(&origin);
        assert!(!heads.contains("refs/heads/feature"), "{heads}");
    }

    #[test]
    fn review2_main_tracking_a_feature_branch_pushes_the_feature() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let (root, origin) = checkout(dir.path());
        isolate(&root);
        git(&root, &["remote", "set-head", "origin", "main"]);
        git(&root, &["push", "-q", "origin", "main:feature"]);
        git(&root, &["fetch", "-q", "origin"]);
        git(&root, &["branch", "-q", "-u", "origin/feature"]);
        git(&root, &["config", "push.default", "upstream"]);
        let before = review_heads(&origin);
        git(&root, &["commit", "-q", "--allow-empty", "-m", "on main"]);
        let said = super::push_leftover();
        let after = review_heads(&origin);
        say!("REVIEW2 said={said:?}\nbefore={before}\nafter={after}");
        assert_eq!(before, after, "said={said:?}");
    }

    #[test]
    fn review2_main_tracking_a_feature_branch_default_push_config() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let (root, origin) = checkout(dir.path());
        isolate(&root);
        git(&root, &["remote", "set-head", "origin", "main"]);
        git(&root, &["push", "-q", "origin", "main:feature"]);
        git(&root, &["fetch", "-q", "origin"]);
        git(&root, &["branch", "-q", "-u", "origin/feature"]);
        let before = review_heads(&origin);
        git(&root, &["commit", "-q", "--allow-empty", "-m", "on main"]);
        let said = super::push_leftover();
        let after = review_heads(&origin);
        say!("REVIEW2 said={said:?}\nbefore={before}\nafter={after}");
        assert_eq!(before, after, "said={said:?}");
        assert!(said.is_empty(), "{said}");
    }

    #[test]
    fn review2_main_tracking_another_remote_pushes_there() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let (root, origin) = checkout(dir.path());
        isolate(&root);
        let fork = dir.path().join("fork.git");
        git(
            dir.path(),
            &["init", "-q", "--bare", "-b", "main", fork.to_str().unwrap()],
        );
        git(&root, &["remote", "add", "fork", fork.to_str().unwrap()]);
        git(&root, &["remote", "set-head", "origin", "main"]);
        git(&root, &["push", "-q", "-u", "fork", "main"]);
        let before_fork = review_heads(&fork);
        git(&root, &["commit", "-q", "--allow-empty", "-m", "on main"]);
        let said = super::push_leftover();
        let after_fork = review_heads(&fork);
        let after_origin = review_heads(&origin);
        say!("REVIEW2 said={said:?}\nfork before={before_fork}\nfork after={after_fork}\norigin={after_origin}");
        assert_eq!(before_fork, after_fork, "said={said:?}");
    }

    #[test]
    fn review2_the_fix_commits_and_pushes_a_stray_file() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let (root, origin) = checkout(dir.path());
        isolate(&root);
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(root.join("Software/probe/issues.org"), "* DONE [#C] a\n").unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(root.join("scratch.env"), "GITHUB_TOKEN=ghp_notreal\n").unwrap();
        let line = super::tracker_sync_line().unwrap();
        say!("REVIEW2 line={line}");
        let fix = line.split_once("fix: ").unwrap().1.trim().to_string();
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let ran = std::process::Command::new("sh")
            .arg("-c")
            .arg(&fix)
            .output()
            .unwrap();
        let tree = crate::git_cmd()
            .arg("--git-dir")
            .arg(&origin)
            .args(["ls-tree", "-r", "--name-only", "main"])
            .output()
            .unwrap();
        let tree = String::from_utf8_lossy(&tree.stdout).into_owned();
        say!(
            "REVIEW2 exit={:?} origin main tree:\n{tree}",
            ran.status.code()
        );
        assert!(!tree.contains("scratch.env"), "{tree}");
    }

    #[test]
    fn auto_push_keeps_local_when_non_tracker_commit_is_ahead() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let (root, origin) = checkout(dir.path());
        isolate(&root);

        std::fs::create_dir_all(root.join("Software/notes")).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(root.join("Software/notes/private.org"), "* Private draft\n").unwrap();
        git(&root, &["add", "Software/notes/private.org"]);
        git(&root, &["commit", "-q", "-m", "notes: local draft"]);

        let before = review_heads(&origin);
        let said = super::push_leftover();
        let after = review_heads(&origin);
        assert!(said.is_empty(), "expected local-only hold, got: {said:?}");
        assert_eq!(before, after, "non-tracker commit must not be auto-pushed");

        let dest = super::safe_push_destination(&root).unwrap();
        let foreign = super::non_tracker_unpushed_paths(&root, &dest);
        assert_eq!(foreign, vec!["Software/notes/private.org".to_string()]);
    }

    #[test]
    fn the_local_push_destination_never_asks_the_remote() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let (root, _) = checkout(dir.path());
        let asked = dir.path().join("asked");
        let upload_pack = format!("touch '{}'; git-upload-pack", asked.display());
        git(&root, &["config", "remote.origin.uploadpack", &upload_pack]);

        assert!(matches!(
            super::local_push_destination(&root),
            super::LocalPushDestination::Unrecorded
        ));
        assert!(!asked.exists(), "the local lookup ran ls-remote");

        git(&root, &["remote", "set-head", "origin", "main"]);
        match super::local_push_destination(&root) {
            super::LocalPushDestination::Found(dest) => {
                assert_eq!(
                    (dest.remote.as_str(), dest.branch.as_str()),
                    ("origin", "main")
                );
            }
            _ => panic!("origin/main with origin/HEAD recorded is the default"),
        }

        git(&root, &["push", "-q", "origin", "main:feature"]);
        git(&root, &["branch", "-q", "-u", "origin/feature"]);
        git(&root, &["config", "push.default", "upstream"]);
        assert!(matches!(
            super::local_push_destination(&root),
            super::LocalPushDestination::NotOriginDefault
        ));
        assert!(!asked.exists(), "the local lookup ran ls-remote");
    }

    #[test]
    fn auto_push_still_pushes_tracker_only_commits() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let (root, origin) = checkout(dir.path());
        isolate(&root);

        std::fs::create_dir_all(root.join("Software/probe/issues")).unwrap();
        std::fs::create_dir_all(root.join(".ljos/atoms")).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            root.join("Software/probe/issues/probe-b.org"),
            "* TODO [#B] b\n",
        )
        .unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(root.join(".ljos/atoms/host.digest"), "abc\n").unwrap();
        git(
            &root,
            &[
                "add",
                "Software/probe/issues/probe-b.org",
                ".ljos/atoms/host.digest",
            ],
        );
        git(
            &root,
            &["commit", "-q", "-m", "chore(issues): tracker update"],
        );

        let said = super::push_leftover();
        assert!(said.contains("pushed 1"), "{said}");
        let tree = crate::git_cmd()
            .arg("--git-dir")
            .arg(&origin)
            .args(["ls-tree", "-r", "--name-only", "main"])
            .output()
            .unwrap();
        let tree = String::from_utf8_lossy(&tree.stdout);
        assert!(tree.contains("Software/probe/issues/probe-b.org"), "{tree}");
    }

    #[test]
    fn sealed_srec_chunks_are_tracker_managed_and_counted_as_edits() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        assert!(super::is_tracker_managed_path(
            "Software/probe/issues/probe-a.sealed/1700000000000-abcdef123456.srec"
        ));
        assert!(super::is_tracker_managed_path(
            ".ljos/tickets/projects/demo/issues/demo-1.sealed/1700000000000-abcdef123456.srec"
        ));
        assert!(super::is_tracker_managed_path(
            ".vissue/projects/demo/issues/demo-1.sealed/1700000000000-abcdef123456.srec"
        ));
        let dir = tempfile::tempdir().unwrap();
        let (root, _) = checkout(dir.path());
        isolate(&root);
        let sealed = root.join("Software/probe/issues/probe-a.sealed");
        std::fs::create_dir_all(&sealed).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(sealed.join("1700000000000-abcdef123456.srec"), "{}\n").unwrap();
        let line = super::tracker_sync_line().unwrap();
        assert!(line.contains("1 uncommitted edit"), "{line}");
    }
}
