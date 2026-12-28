//! An ordinary push sends the branch to every push URL. A fetch by
//! remote name sees only the first fetch URL. Pin the other branch
//! tips before touching the index and merge them by object name.

use super::{deadline_line, git, output_stalled, output_text, unreached, NOT_REACHED};
use std::path::Path;
use std::process::Output;
use std::time::Duration;

pub(super) fn extra(dir: &Path, remote: &str) -> Result<Vec<String>, String> {
    let push = git(dir, &["remote", "get-url", "--push", "--all", remote]);
    if !push.status.success() {
        if output_stalled(&push) {
            return Err(deadline_line(&["remote"], Duration::ZERO));
        }
        // A new checkout without a named remote gets its normal push error.
        if push.status.code() == Some(2) {
            return Ok(Vec::new());
        }
        return Err("cannot list the tracker push destinations".into());
    }
    let fetch = git(dir, &["remote", "get-url", remote]);
    if !fetch.status.success() {
        return Err(failure(&fetch, "remote"));
    }
    let fetch_url = std::str::from_utf8(&fetch.stdout)
        .map_err(|_| "cannot read the tracker fetch destination")?
        .trim_end_matches('\n');
    let mut extra = Vec::new();
    let push_urls = std::str::from_utf8(&push.stdout)
        .map_err(|_| "cannot read the tracker push destinations")?;
    for url in push_urls.lines() {
        if !url.is_empty() && url != fetch_url && !extra.iter().any(|known| known == url) {
            extra.push(url.to_string());
        }
    }
    Ok(extra)
}

/// An unavailable destination is different from an absent branch.
/// Keep URLs out of diagnostics, including deadline messages.
fn failure(out: &Output, command: &str) -> String {
    if output_stalled(out) {
        return deadline_line(&[command], Duration::ZERO);
    }
    let kind = if unreached(out.status, &output_text(out)) {
        NOT_REACHED
    } else {
        "fetch failed: "
    };
    format!("{kind}git {command} could not read a tracker push destination")
}

pub(super) fn tips(dir: &Path, urls: &[String], branch: &str) -> Result<Vec<String>, String> {
    let name = format!("refs/heads/{branch}");
    let mut tips = Vec::new();
    for url in urls {
        let listed = git(
            dir,
            &["ls-remote", "--exit-code", "--refs", "--", url, &name],
        );
        if listed.status.code() == Some(2) {
            continue;
        }
        if !listed.status.success() {
            return Err(failure(&listed, "ls-remote"));
        }
        let tip = std::str::from_utf8(&listed.stdout)
            .ok()
            .and_then(|rows| {
                rows.lines()
                    .filter_map(|line| line.split_once('\t'))
                    .find(|(_, reference)| *reference == name)
                    .map(|(id, _)| id)
            })
            .filter(|id| matches!(id.len(), 40 | 64) && id.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or("a tracker push destination returned no exact branch tip")?;
        if tips.iter().any(|known| known == tip) {
            continue;
        }
        // An object name survives an unrelated fetch in the same checkout.
        let commit = format!("{tip}^{{commit}}");
        let present = git(dir, &["cat-file", "-e", &commit]);
        if !present.status.success() {
            let fetched = git(
                dir,
                &[
                    "fetch",
                    "-q",
                    "--no-tags",
                    "--no-recurse-submodules",
                    "--no-write-fetch-head",
                    "--",
                    url,
                    tip,
                ],
            );
            if !fetched.status.success() {
                return Err(failure(&fetched, "fetch"));
            }
        }
        tips.push(tip.to_string());
    }
    Ok(tips)
}
