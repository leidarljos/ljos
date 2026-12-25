//! Preserve append-only ticket records across a concurrent checkout update.

use super::{
    anyhow, bail, sidecar_keys, tiles_keys, BTreeMap, Change, Context, Digest, PackStore, Path,
    PendingWrite, Reader, Result, Sha256, TileStore, TreeState,
};

const MARKER: &str = "\n#+VISSUE_LEDGER_LOG:\n";

/// Whether the log of `later` holds every entry of `earlier`.
///
/// The text above the log is not compared. It is the ticket as somebody last
/// wrote it, and one edited line there must not hold back the entries of every
/// other ticket.
fn keeps_entries(later: &str, earlier: &str) -> bool {
    let (Some((heading, log)), Some((_, entries))) =
        (later.split_once(MARKER), earlier.split_once(MARKER))
    else {
        return later.starts_with(earlier);
    };
    // An ordinary append starts with the entries that were there.
    if log.starts_with(entries) {
        return true;
    }
    // The ledger merger can also have joined independent entries. Merging the
    // earlier ones again then adds no record and no conflict.
    let base = [heading, MARKER].concat();
    vissue_core::ledger::merge_file(&base, later, &[base.as_str(), entries].concat())
        .is_ok_and(|merged| merged.conflicts == 0 && merged.text == later)
}

#[derive(Default)]
pub(super) struct Ledgers(BTreeMap<String, Vec<(u64, String)>>);

impl Ledgers {
    /// The pending texts whose log entries no other pending text of the path
    /// holds. One pack reader serves the batch. An explicit delete ends the
    /// history for that path.
    pub(super) fn capture(store: &PackStore, ops: &[PendingWrite]) -> Result<Self> {
        let mut snapshots = Self::default();
        let records: BTreeMap<_, _> = ops
            .iter()
            .filter(|op| op.path.ends_with(".org"))
            .map(|op| (op.log_index, &op.path))
            .collect();
        if records.is_empty() {
            return Ok(snapshots);
        }
        let tree = TreeState::read(store)
            .map_err(|err| anyhow!("read tracker tree: {err}"))?
            .context("missing tracker tree for pending paths")?;
        let reader = Reader::at(store, tree.size, tree.root, tiles_keys(&sidecar_keys()))
            .map_err(|err| anyhow!("read pending records: {err}"))?;
        for (index, rel) in records {
            let entry = reader
                .get(index)
                .map_err(|err| anyhow!("read pending record {index}: {err}"))?
                .with_context(|| format!("missing pending record {index}"))?;
            let change: Change = serde_json::from_slice(&entry)?;
            if change.path != *rel {
                bail!("pending tracker path disagrees with record {index}");
            }
            let Some(hash) = change.blob else {
                snapshots.0.remove(rel);
                continue;
            };
            let bytes = store
                .get(&format!("blob/{hash}"))
                .map_err(|err| anyhow!("read pending blob at {index}: {err}"))?
                .with_context(|| format!("missing pending blob at {index}"))?;
            let actual: [u8; 32] = Sha256::digest(&bytes).into();
            if rfc9162::hex(&actual) != hash {
                bail!("pending blob differs from record {index}");
            }
            let text = String::from_utf8(bytes)
                .with_context(|| format!("invalid ticket text at record {index}"))?;
            if !vissue_core::ledger::is_ledger_text(&text) {
                continue;
            }
            let versions = snapshots.0.entry(rel.clone()).or_default();
            // A shorter retry must not erase the longer append.
            if versions
                .iter()
                .any(|(_, prior)| keeps_entries(prior, &text))
            {
                continue;
            }
            versions.retain(|(_, prior)| !keeps_entries(&text, prior));
            versions.push((index, text));
        }
        Ok(snapshots)
    }

    /// A checkout must retain all pending log entries, including those of
    /// divergent edits.
    pub(super) fn check(&self, root: &Path) -> Result<()> {
        for (rel, versions) in &self.0 {
            let path = root.join(rel);
            if path.strip_prefix(root).is_err()
                || !path.canonicalize().is_ok_and(|actual| actual == path)
            {
                bail!("cannot verify {rel} against pending tracker records");
            }
            let live = std::fs::read_to_string(&path)?;
            if let Some((index, _)) = versions
                .iter()
                .find(|(_, saved)| !keeps_entries(&live, saved))
            {
                bail!("stale ticket {rel} would discard tracker record {index}; pending changes retained");
            }
        }
        Ok(())
    }

    /// Git diff omits untracked paths, so require index membership as well.
    pub(super) fn confirm(&self, root: &Path) -> Result<()> {
        if self.0.is_empty() {
            return Ok(());
        }
        let mut tracked = vec!["--literal-pathspecs", "ls-files", "--error-unmatch", "--"];
        tracked.extend(self.0.keys().map(String::as_str));
        if !crate::git_in(root, &tracked).is_some_and(|out| out.status.success()) {
            bail!("ticket missing from Git index; pending tracker records retained");
        }
        let mut args = vec!["--literal-pathspecs", "diff", "--quiet", "HEAD", "--"];
        args.extend(self.0.keys().map(String::as_str));
        if !crate::git_in(root, &args).is_some_and(|out| out.status.success()) {
            bail!("ticket changes during commit; pending tracker records retained");
        }
        self.check(root)
    }
}
