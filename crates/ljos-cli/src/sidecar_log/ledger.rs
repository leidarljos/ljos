//! Preserve append-only ticket records across a concurrent checkout update.

use super::{
    anyhow, bail, sidecar_keys, tiles_keys, BTreeMap, Change, Context, Digest, PackStore, Path,
    PendingWrite, Reader, Result, Sha256, TileStore, TreeState,
};

const MARKER: &[u8] = b"\n#+VISSUE_LEDGER_LOG:\n";

#[derive(Default)]
pub(super) struct Ledgers(BTreeMap<String, (u64, Vec<u8>)>);

impl Ledgers {
    /// One pack reader serves the batch. A shorter retry must not erase the
    /// longer append. An explicit delete ends the history for that path.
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
            if !bytes.starts_with(b"#+VISSUE_LEDGER:")
                || !bytes.windows(MARKER.len()).any(|line| line == MARKER)
            {
                continue;
            }
            if snapshots
                .0
                .get(rel)
                .is_some_and(|(_, prior)| prior.starts_with(&bytes))
            {
                continue;
            }
            snapshots.0.insert(rel.clone(), (index, bytes));
        }
        Ok(snapshots)
    }

    /// Refuse a truncated checkout. The signed log retains the recovery bytes.
    pub(super) fn check(&self, root: &Path) -> Result<()> {
        for (rel, (index, saved)) in &self.0 {
            let path = root.join(rel);
            if path.strip_prefix(root).is_err()
                || !path.canonicalize().is_ok_and(|actual| actual == path)
            {
                bail!("cannot verify {rel} against tracker record {index}");
            }
            let live = std::fs::read(&path)?;
            if live.len() < saved.len() && saved.starts_with(&live) {
                bail!("stale ticket {rel} would discard tracker record {index}; pending changes retained");
            }
        }
        Ok(())
    }

    /// One comparison per batch confirms that Git sees each checked path.
    pub(super) fn confirm(&self, root: &Path) -> Result<()> {
        if self.0.is_empty() {
            return Ok(());
        }
        let mut args = vec!["--literal-pathspecs", "diff", "--quiet", "HEAD", "--"];
        args.extend(self.0.keys().map(String::as_str));
        if !crate::git_in(root, &args).is_some_and(|out| out.status.success()) {
            bail!("ticket changes during commit; pending tracker records retained");
        }
        self.check(root)
    }
}
