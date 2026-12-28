//! Keep unpublished text on the machine that wrote it.
//!
//! A tracker with a sync configuration shares sealed records. A draft
//! may contain the full input that produced such a record.

use super::{row_retired, sha256_hex, write_if_absent, Row};
use anyhow::{bail, Context, Result};
use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

/// The state directory also serves seats without a tracker. Give each
/// scoped checkout a separate directory, even when the seat name and
/// sync scope coincide. Two spellings of the same checkout share it.
pub(super) fn slot(home: &Path) -> Result<PathBuf> {
    let Some(dir) = home.parent().filter(|d| d.ends_with(".ljos")) else {
        return Ok(home.to_owned());
    };
    match fs::symlink_metadata(dir.join("sync.toml")) {
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(home.to_owned()),
        Err(err) => return Err(err.into()),
        Ok(_) => {}
    }
    let tracker = std::path::absolute(dir)?
        .parent()
        .context("memory: missing tracker")?
        .canonicalize()?;
    let key = sha256_hex(tracker.as_os_str().as_encoded_bytes());
    let root = crate::note_queue::state_dir().join("drafts").join(key);
    // A read must leave an absent state directory absent. Check its
    // nearest existing ancestor, including a redirected state home.
    if root.components().any(|part| part == Component::ParentDir) {
        bail!("memory: parent component in the state path");
    }
    for ancestor in root.ancestors() {
        if ancestor.try_exists()? {
            if ancestor.canonicalize()?.starts_with(&tracker) {
                bail!("memory: choose a state directory outside the scoped tracker");
            }
            break;
        }
    }
    Ok(root)
}

pub(super) fn present(home: &Path) -> bool {
    home.exists() || slot(home).is_ok_and(|path| path.exists())
}

pub(super) fn store(home: &Path, folder: &str, row: &Row) -> Result<()> {
    let root = slot(home)?;
    let name = format!("{}.json", row.content_sha256);
    if root != home {
        let path = home.join(folder).join(&name);
        // Repeating the same input must not bring a retired copy back.
        if read(home, &path).is_some_and(|old| old.id == row.id && row_retired(&old)) {
            return Ok(());
        }
    }
    write_if_absent(
        &root.join(folder).join(name),
        &serde_json::to_vec_pretty(row)?,
    )?;
    Ok(())
}

fn read(root: &Path, path: &Path) -> Option<Row> {
    let bytes = crate::private_file::read_slot_file(root, path)?;
    serde_json::from_slice(&bytes).ok()
}

fn entries<'a>(root: &'a Path, folder: &str) -> impl Iterator<Item = (PathBuf, Row)> + 'a {
    let mut files: Vec<_> = fs::read_dir(root.join(folder))
        .into_iter()
        .flatten()
        .filter_map(std::result::Result::ok)
        .map(|file| file.path())
        .collect();
    files.sort();
    files
        .into_iter()
        .filter_map(move |path| read(root, &path).map(|row| (path, row)))
}

/// Prefer local copies, including local retirement marks. Keep reading
/// drafts written in the tracker before a sync scope was configured.
pub(super) fn rows(home: &Path, folder: &str) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut local = BTreeSet::new();
    if let Some(root) = slot(home).ok().filter(|dir| dir != home) {
        for (_, row) in entries(&root, folder) {
            local.insert(row.id.clone());
            rows.push(row);
        }
    }
    rows.extend(
        entries(home, folder)
            .map(|(_, row)| row)
            .filter(|row| !local.contains(&row.id)),
    );
    rows
}

pub(super) fn retire(
    home: &Path,
    id: &str,
    why: Option<&str>,
) -> Result<Option<super::RetiredImport>> {
    let root = slot(home)?;
    if !root.join("kept").exists() && !home.join("kept").exists() {
        return Ok(None);
    }
    let _held = super::lock_home(&root);
    for dir in std::iter::once(root.as_path()).chain((root != home).then_some(home)) {
        let Some((path, mut row)) = entries(dir, "kept").find(|(_, row)| row.id == id) else {
            continue;
        };
        if !row_retired(&row) {
            let dest = root.join(path.strip_prefix(dir)?);
            if dest != path && dest.try_exists()? {
                bail!("memory: local draft already occupies {}", dest.display());
            }
            super::mark_retired(&mut row, why);
            super::write_private(&dest, &serde_json::to_vec_pretty(&row)?)?;
        }
        return Ok(Some(super::retired_of(&row, None)));
    }
    Ok(None)
}
