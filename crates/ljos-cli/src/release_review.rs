//! A digest connects an exact proposed ref update to a standing rule's reason.
//! These records describe local decisions and are never used by the push gate.

use anyhow::{ensure, Context, Result};
use ljos_cli::user_rules::UserRule;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

const MAX_BYTES: usize = 32 * 1024;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Request {
    version: u8,
    ticket: String,
    repository: String,
    pattern: String,
    reason: String,
    updates: Vec<Update>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Update {
    destination: String,
    expected: String,
    proposed: String,
}

fn plain(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 512
        && value.trim() == value
        && value.bytes().all(|b| b == b' ' || b.is_ascii_graphic())
}

fn oid(value: &str) -> bool {
    matches!(value.len(), 40 | 64)
        && value
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        && value.bytes().any(|b| b != b'0')
}

impl Request {
    pub(crate) fn read(path: &Path) -> Result<Self> {
        #[expect(
            clippy::disallowed_methods,
            reason = "opens an operator-supplied request for reading"
        )]
        let file = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(path)
            .context("open release review request")?;
        ensure!(
            file.metadata()?.is_file(),
            "release review needs a regular file"
        );
        let mut bytes = Vec::new();
        file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes)?;
        ensure!(
            bytes.len() <= MAX_BYTES,
            "release review request exceeds 32 KiB"
        );
        Self::parse(&bytes)
    }

    fn parse(bytes: &[u8]) -> Result<Self> {
        let mut request: Self =
            serde_json::from_slice(bytes).context("read release review JSON")?;
        ensure!(
            request.version == 1,
            "unsupported release review version {}",
            request.version
        );
        ensure!(
            plain(&request.ticket)
                && request.ticket.contains('-')
                && request
                    .ticket
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')),
            "invalid release ticket"
        );
        let repo = request
            .repository
            .strip_prefix("https://")
            .context("repository must be an HTTPS repository URL")?;
        let (host, path) = repo
            .split_once('/')
            .context("repository URL needs its full path")?;
        ensure!(
            plain(&request.repository)
                && host
                    .split('.')
                    .all(|s| !s.is_empty()
                        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
                && path.split('/').all(|s| !matches!(s, "" | "." | "..")
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))),
            "invalid repository URL"
        );
        ensure!(
            plain(&request.pattern) && plain(&request.reason),
            "provide the exact command pattern and review reason"
        );
        ensure!(
            !request.updates.is_empty() && request.updates.len() <= 32,
            "provide 1 to 32 destination refs"
        );
        let mut destinations = BTreeSet::new();
        for update in &request.updates {
            let name = update
                .destination
                .strip_prefix("refs/heads/")
                .context("destination must be a full branch ref")?;
            ensure!(
                plain(name)
                    && !name.ends_with('.')
                    && !name.contains("..")
                    && name.split('/').all(|part| !part.is_empty()
                        && !part.starts_with('.')
                        && !part.ends_with(".lock")
                        && part
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))),
                "invalid destination branch ref"
            );
            ensure!(
                destinations.insert(&update.destination),
                "duplicate destination ref"
            );
            ensure!(oid(&update.expected) && oid(&update.proposed) && update.expected.len() == update.proposed.len() &&
                update.expected != update.proposed, "expected and proposed must be distinct full commit IDs with the same hash algorithm");
        }
        request
            .updates
            .sort_by(|a, b| a.destination.cmp(&b.destination));
        Ok(request)
    }

    fn digest(&self) -> Result<String> {
        let mut hash = Sha256::new();
        hash.update(b"ljos/release-review/v1\0");
        hash.update(serde_json::to_vec(self)?);
        Ok(format!("{:x}", hash.finalize()))
    }

    pub(crate) fn bound_reason(&self, digest: &str) -> String {
        format!("{} [release-review sha256:{digest}]", self.reason)
    }

    pub(crate) fn confirm(&self, digest: &str, pattern: &str, why: &str) -> Result<String> {
        ensure!(
            self.digest()? == digest && self.pattern == pattern && self.reason == why,
            "release review digest, rule pattern or reason differs from the inspected request"
        );
        Ok(self.bound_reason(digest))
    }

    // Serialize repeat submissions from separate owner terminals. The directory inode
    // survives the atomic rename used to update the local user rules file.
    pub(crate) fn lock_writes() -> Result<std::fs::File> {
        let path = ljos_cli::user_rules::rules_path().context("no local user rules path")?;
        let directory = path.parent().context("missing user rules directory")?;
        std::fs::create_dir_all(directory)?;
        let lock = std::fs::File::open(directory)?;
        lock.lock()?;
        Ok(lock)
    }

    pub(crate) fn existing<'a>(
        &self,
        reason: &str,
        rows: &'a [UserRule],
    ) -> Result<Option<&'a UserRule>> {
        let mut found = rows.iter().filter(|r| {
            !r.deleted
                && r.from.is_none()
                && r.basis.as_deref() == Some("person")
                && r.verdict.as_deref() == Some("allow")
                && r.pattern.as_deref() == Some(self.pattern.as_str())
                && r.reason == reason
        });
        let row = found.next();
        ensure!(
            found.next().is_none(),
            "multiple active decisions match this request"
        );
        Ok(row)
    }

    pub(crate) fn report(&self, rule_id: Option<&str>, rules: &[UserRule]) -> Result<Value> {
        let digest = self.digest()?;
        let reason = self.bound_reason(&digest);
        let mut out = json!({"kind":"release_review","request":self,"sha256":digest,
            "scope":"Local audit of a standing rule. A ticket-bound push requires signed ticket consensus."});
        if let Some(id) = rule_id {
            let mut found = rules.iter().filter(|r| r.id == id);
            let rule = found.next().context("no active user rule with this ID")?;
            ensure!(found.next().is_none(), "duplicate user rule ID");
            ensure!(
                rule.basis.as_deref() == Some("person")
                    && rule.from.is_none()
                    && !rule.deleted
                    && rule.verdict.as_deref() == Some("allow")
                    && rule.pattern.as_deref() == Some(self.pattern.as_str())
                    && rule.reason == reason,
                "the stored owner rule does not acknowledge this request"
            );
            out["kind"] = json!("local_release_review_receipt");
            out["rule"] = ljos_cli::user_rules::to_value(rule);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Value {
        json!({"version":1, "ticket":"demo-123", "repository":"https://example.test/prints/app",
            "pattern":"git status", "reason":"Review the printed revision",
            "updates":[{"destination":"refs/heads/main","expected":"a".repeat(40),"proposed":"b".repeat(40)}]})
    }

    fn parsed(doc: &Value) -> Request {
        Request::parse(&serde_json::to_vec(doc).unwrap()).unwrap()
    }

    fn stored(r: &Request) -> UserRule {
        serde_json::from_value(
            json!({"id":"ur-example","author":"fixture-owner","text":"review",
            "written_at":"2026-01-01T00:00:00Z","reason":r.bound_reason(&r.digest().unwrap()),
            "pattern":r.pattern,"verdict":"allow","basis":"person"}),
        )
        .unwrap()
    }

    #[test]
    fn inspection_correlates_one_owner_decision_without_issuing_a_rule() {
        let _env_read = crate::test_env_read_lock();
        let r = parsed(&fixture());
        let rows = [stored(&r)];
        let preview = r.report(None, &[]).unwrap();
        let digest = preview["sha256"].as_str().unwrap();
        let reason = r.confirm(digest, &r.pattern, &r.reason).unwrap();
        let rule = r.existing(&reason, &rows).unwrap().unwrap();
        let receipt = r.report(Some(&rule.id), &rows).unwrap();
        assert_eq!(receipt["rule"]["id"], "ur-example");
        assert_eq!(receipt["request"], fixture());
        assert_eq!(receipt["sha256"], digest);
        assert_eq!(receipt, r.report(Some(&rule.id), &rows).unwrap());
        assert_eq!(rows.len(), 1);
    }

    #[test]
    fn changed_version_or_duplicate_destinations_are_rejected() {
        let _env_read = crate::test_env_read_lock();
        let mut v = fixture();
        v["version"] = 2.into();
        assert!(Request::parse(&serde_json::to_vec(&v).unwrap()).is_err());
        let mut v = fixture();
        let again = v["updates"][0].clone();
        v["updates"].as_array_mut().unwrap().push(again);
        assert!(Request::parse(&serde_json::to_vec(&v).unwrap()).is_err());
    }

    #[test]
    fn another_ticket_repository_destination_or_revision_cannot_share_the_receipt() {
        let _env_read = crate::test_env_read_lock();
        let request = parsed(&fixture());
        let rows = [stored(&request)];
        for (path, value) in [
            ("/ticket", "demo-456".to_string()),
            (
                "/repository",
                "https://example.test/prints/other".to_string(),
            ),
            ("/updates/0/destination", "refs/heads/other".to_string()),
            ("/updates/0/expected", "c".repeat(40)),
            ("/updates/0/proposed", "d".repeat(40)),
        ] {
            let mut doc = fixture();
            *doc.pointer_mut(path).unwrap() = value.into();
            let changed = parsed(&doc);
            assert!(changed.report(Some("ur-example"), &rows).is_err());
            assert!(changed
                .confirm(
                    &request.digest().unwrap(),
                    &changed.pattern,
                    &changed.reason
                )
                .is_err());
        }
    }

    #[test]
    fn ambiguous_or_non_owner_decisions_do_not_yield_a_receipt() {
        let _env_read = crate::test_env_read_lock();
        let r = parsed(&fixture());
        let row = stored(&r);
        let duplicate = [row.clone(), row.clone()];
        assert!(r.existing(&row.reason, &duplicate).is_err());
        assert!(r.report(Some(&row.id), &duplicate).is_err());
        for change in ["basis", "deleted", "verdict", "pattern", "from"] {
            let mut bad = row.clone();
            match change {
                "basis" => bad.basis = Some("agent".into()),
                "deleted" => bad.deleted = true,
                "verdict" => bad.verdict = Some("ask".into()),
                "pattern" => bad.pattern = Some("git log".into()),
                _ => bad.from = Some("lesson".into()),
            }
            assert!(r.report(Some(&row.id), &[bad]).is_err());
        }
    }
}
