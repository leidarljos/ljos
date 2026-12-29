//! Runner skills ljos installed, refreshed when shipped bytes change.
//!
//! `onboard` writes `<skills>/ljos/SKILL.md` and records the sha256 of those
//! bytes in `<skills>/ljos/.ljos-skill-sha256`. The first run whose shipped
//! skill bytes differ from the recorded stamp, including `ljos-mcp` as a
//! session starts, rewrites a file whose bytes still match that hash.
//! `ljos doctor` only reports; `ljos doctor --fix` rewrites too. A file
//! whose bytes differ from the recorded hash was edited by hand: it is left
//! in place and the doctor warns, which does not fail the command.
//!
//! A skill installed before hashes were recorded has no sidecar. It is
//! refreshed once when it still starts as an ljos skill, and the hash is
//! recorded then. A file that does not, with no hash, is left alone.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

const STALE_MARK: &str = " is stale; ljos doctor --fix";
const EDITED_MARK: &str = " was edited by hand; ljos left it";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SkillKind {
    Missing,
    Current,
    StaleOwned,
    HandEdited,
}

/// Sha256 of the bytes ljos wrote, or of the file as it stands.
#[must_use]
pub(crate) fn skill_hash(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn sidecar(path: &Path) -> PathBuf {
    path.with_file_name(".ljos-skill-sha256")
}

fn recorded(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(sidecar(path)).ok()?;
    let hash = text.trim();
    (hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| hash.to_ascii_lowercase())
}

fn record(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let stamp = format!("{}\n", skill_hash(bytes));
    crate::bookkeep::replace_whole(&sidecar(path), stamp.as_bytes())
}

fn looks_like_ljos_skill(bytes: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    text.starts_with("---\nname: ljos\n") && text.contains("\n# The seat protocol\n")
}

pub(crate) fn classify(path: &Path, want: &str) -> SkillKind {
    // Only a missing path is safe to create. Leave links, non-files and
    // unreadable entries to whoever manages them.
    let stamp = sidecar(path);
    for entry in [path, stamp.as_path()] {
        match entry.symlink_metadata() {
            Ok(meta) if meta.is_file() => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            _ => return SkillKind::HandEdited,
        }
    }
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return SkillKind::Missing,
        Err(_) => return SkillKind::HandEdited,
    };
    if bytes == want.as_bytes() {
        return SkillKind::Current;
    }
    let have = skill_hash(&bytes);
    match recorded(path) {
        Some(saved) if saved == have => SkillKind::StaleOwned,
        Some(_) => SkillKind::HandEdited,
        None if matches!(stamp.try_exists(), Ok(false)) && looks_like_ljos_skill(&bytes) => {
            SkillKind::StaleOwned
        }
        None => SkillKind::HandEdited,
    }
}

fn write_skill_file(path: &Path, text: &str) -> std::io::Result<()> {
    // Readers may start while a different process refreshes its copy.
    crate::bookkeep::replace_whole(path, text.as_bytes())?;
    record(path, text.as_bytes())
}

/// Write the skill, or leave a hand edit. A dry run writes nothing.
pub(crate) fn install_skill(path: &Path, dry: bool) -> crate::Step {
    let want = crate::skill_text();
    let step = |detail: String, ok: bool| crate::Step {
        what: "skill".into(),
        detail,
        ok,
    };
    match classify(path, &want) {
        SkillKind::Current => {
            if !dry {
                let _ = record(path, want.as_bytes());
            }
            step(format!("{} is current", path.display()), true)
        }
        SkillKind::HandEdited => step(
            format!(
                "{} {}; it was edited by hand",
                if dry { "would leave" } else { "left" },
                path.display()
            ),
            true,
        ),
        SkillKind::Missing | SkillKind::StaleOwned => {
            if dry {
                step(format!("would write {}", path.display()), true)
            } else {
                match write_skill_file(path, &want) {
                    Ok(()) => step(format!("wrote {}", path.display()), true),
                    Err(err) => step(format!("{}: {err}", path.display()), false),
                }
            }
        }
    }
}

/// The doctor's `runner skill` row. A stale file ljos wrote, and a hand
/// edit, are warnings ([`is_skill_warning`]). An absent skill is not.
#[must_use]
pub(crate) fn doctor_skill(name: &str, path: Option<&Path>) -> (bool, String) {
    let Some(path) = path else {
        return (false, format!("{name}: no skills directory named"));
    };
    match classify(path, &crate::skill_text()) {
        SkillKind::Missing => (
            false,
            format!("{name}: absent; ljos onboard --harness {name}"),
        ),
        SkillKind::Current => (true, format!("{name}: {}", path.display())),
        SkillKind::StaleOwned => (false, format!("{name}: {}{STALE_MARK}", path.display())),
        SkillKind::HandEdited => (false, format!("{name}: {}{EDITED_MARK}", path.display())),
    }
}

/// Whether a `runner skill` row is a warning rather than a failure.
#[must_use]
pub(crate) fn is_skill_warning(state: &str) -> bool {
    state.contains(STALE_MARK) || state.contains(EDITED_MARK)
}

fn hash_matches(path: &Path, bytes: &[u8]) -> bool {
    recorded(path).is_some_and(|saved| saved == skill_hash(bytes))
}

/// Rewrite installed skills whose bytes are still what ljos wrote.
///
/// Returns false when a rewrite could not be recorded, so the caller tries
/// again on the next run. A hand edit is reported and is not a failure.
pub fn refresh_installed() -> bool {
    let all = match crate::harnesses_with_shipped(&crate::harnesses_path()) {
        Ok(all) => all,
        Err(err) => {
            say!("ljos: runner skills were not refreshed: {err:#}");
            return true;
        }
    };
    let want = crate::skill_text();
    let mut held = true;
    let mut seen = std::collections::BTreeSet::new();
    for harness in &all.harness {
        let Some(dir) = harness.skills.as_deref() else {
            continue;
        };
        let skill = crate::expand(dir).join("ljos").join("SKILL.md");
        if !seen.insert(skill.clone()) {
            continue;
        }
        match classify(&skill, &want) {
            SkillKind::Missing => {}
            SkillKind::Current => {
                if !hash_matches(&skill, want.as_bytes())
                    && record(&skill, want.as_bytes()).is_err()
                {
                    held = false;
                }
            }
            SkillKind::StaleOwned => match write_skill_file(&skill, &want) {
                Ok(()) => {
                    say!("ljos: refreshed {}: {}", harness.name, skill.display());
                }
                Err(err) => {
                    say!("ljos: {}: {err}", skill.display());
                    held = false;
                }
            },
            SkillKind::HandEdited => {
                say!("ljos: {}: {}{EDITED_MARK}", harness.name, skill.display());
            }
        }
    }
    held
}

fn refresh_identity() -> String {
    skill_hash(crate::skill_text().as_bytes())
}

fn stamp_path() -> Option<PathBuf> {
    let path = crate::data_base()?
        .join("ljos")
        .join("skill-refresh-version");
    path.is_absolute().then_some(path)
}

fn stamp_is_current(path: &Path, want: &str) -> bool {
    crate::read_plain_file(path).is_ok_and(|text| text.trim() == want)
}

fn write_stamp(path: &Path, identity: &str) {
    // A missing or incomplete stamp only repeats the scan. The skill
    // and the checksum that establishes ownership both use replace_whole.
    let stamp = format!("{identity}\n");
    let _ = crate::bookkeep::replace_hint(path, stamp.as_bytes());
}

fn refresh(force: bool) {
    let Some(path) = stamp_path() else {
        refresh_installed();
        return;
    };
    let want = refresh_identity();
    if !force && stamp_is_current(&path, &want) {
        return;
    }
    if refresh_installed() {
        write_stamp(&path, &want);
    }
}

/// Refresh on the first run whose shipped skill bytes differ from the
/// bytes this ljos already stamped. `ljos doctor` does not call this.
pub fn refresh_on_new_version() {
    refresh(false);
}

/// `ljos doctor --fix`: refresh even when this version already ran.
pub fn refresh_for_fix() {
    refresh(true);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn old_skill() -> &'static str {
        "---\nname: ljos\ndescription: old\n---\n\n# The seat protocol\n\nold\n"
    }

    #[test]
    fn a_partial_refresh_hint_is_replaced_without_changing_an_open_reader() {
        use std::io::Read;

        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("skill-refresh-version");
        let want = refresh_identity();
        assert!(!stamp_is_current(&path, &want));
        let partial = &want[..8];
        crate::bookkeep::replace_whole(&path, partial.as_bytes()).unwrap();
        assert!(!stamp_is_current(&path, &want));
        let mut reader = std::fs::File::open(&path).unwrap();

        write_stamp(&path, &want);
        assert!(stamp_is_current(&path, &want));
        let mut old = String::new();
        reader.read_to_string(&mut old).unwrap();
        assert_eq!(old, partial);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), format!("{want}\n"));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_matching_hash_is_owned_and_a_different_file_is_a_hand_edit() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("SKILL.md");
        let old = old_skill();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&path, old).unwrap();
        record(&path, old.as_bytes()).unwrap();
        let want = "---\nname: ljos\ndescription: new\n---\n\n# The seat protocol\n\nnew\n";
        assert_eq!(classify(&path, want), SkillKind::StaleOwned);

        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&path, format!("{old}hand\n")).unwrap();
        assert_eq!(classify(&path, want), SkillKind::HandEdited);

        std::fs::remove_file(sidecar(&path)).unwrap();
        assert_eq!(
            classify(&path, want),
            SkillKind::StaleOwned,
            "a skill with no hash that still starts as ljos is refreshed once"
        );
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&path, b"not a skill\n").unwrap();
        assert_eq!(classify(&path, want), SkillKind::HandEdited);
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&path, want).unwrap();
        assert_eq!(classify(&path, want), SkillKind::Current);
    }

    #[test]
    fn unreadable_content_and_invalid_stamps_do_not_grant_ownership() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("SKILL.md");
        assert_eq!(classify(dir.path(), "new"), SkillKind::HandEdited);
        write_skill_file(&path, old_skill()).unwrap();
        crate::bookkeep::replace_whole(&sidecar(&path), b"partial").unwrap();
        assert_eq!(classify(&path, "new"), SkillKind::HandEdited);
    }

    #[cfg(unix)]
    #[test]
    fn linked_skills_and_stamps_remain_under_external_management() {
        fn skill_link(target: &Path, link: &Path) {
            #[expect(
                clippy::disallowed_methods,
                reason = "the fixture links a skill or its checksum, outside any hook directory"
            )]
            std::os::unix::fs::symlink(target, link).unwrap();
        }

        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("external");
        crate::bookkeep::replace_whole(&target, old_skill().as_bytes()).unwrap();
        let link = dir.path().join("SKILL.md");
        skill_link(&target, &link);
        assert!(install_skill(&link, false).ok);
        assert!(link.is_symlink());
        assert_eq!(std::fs::read_to_string(&target).unwrap(), old_skill());

        let missing = dir.path().join("other/SKILL.md");
        std::fs::create_dir_all(missing.parent().unwrap()).unwrap();
        skill_link(&target, &sidecar(&missing));
        assert!(install_skill(&missing, false).ok);
        assert!(!missing.exists());
        assert!(sidecar(&missing).is_symlink());
    }

    #[test]
    fn open_readers_keep_the_whole_skill_and_hash_during_refresh() {
        use std::io::Read;

        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("SKILL.md");
        let old = old_skill();
        write_skill_file(&path, old).unwrap();
        let mut prior = std::fs::File::open(&path).unwrap();
        let mut stamp = std::fs::File::open(sidecar(&path)).unwrap();

        let step = install_skill(&path, false);
        assert!(step.ok && step.detail.contains("wrote"), "{step:?}");
        let mut contents = String::new();
        prior.read_to_string(&mut contents).unwrap();
        assert_eq!(contents, old);
        contents.clear();
        stamp.read_to_string(&mut contents).unwrap();
        assert_eq!(contents.trim(), skill_hash(old.as_bytes()));
        let current = crate::skill_text();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), current);
        assert_eq!(recorded(&path), Some(skill_hash(current.as_bytes())));

        crate::bookkeep::replace_whole(&path, b"").unwrap();
        let step = install_skill(&path, false);
        assert!(
            step.ok && step.detail.contains("edited by hand"),
            "{step:?}"
        );
        assert!(std::fs::read(&path).unwrap().is_empty());
    }

    #[test]
    fn install_refreshes_a_stale_copy_and_leaves_a_hand_edit() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("SKILL.md");
        let old = old_skill();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&path, old).unwrap();
        record(&path, old.as_bytes()).unwrap();
        let step = install_skill(&path, false);
        assert!(step.ok && step.detail.contains("wrote"), "{step:?}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), crate::skill_text());
        assert_eq!(
            recorded(&path).as_deref(),
            Some(skill_hash(crate::skill_text().as_bytes()).as_str())
        );

        let edited = format!("{}hand\n", crate::skill_text());
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&path, &edited).unwrap();
        let step = install_skill(&path, false);
        assert!(step.ok, "{step:?}");
        assert!(step.detail.contains("edited by hand"), "{step:?}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), edited);
    }
}
