//! Read a projected issue on a machine that has only the board files.
//! Real tracker records and routing errors take priority over a projection.

use std::path::Path;

use serde_json::{json, Value};
use vissue_core::{org, projection, IssueDoc};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Mirror,
    Inbox,
}

pub(super) fn card(root: &Path, id: &str) -> Option<Value> {
    let boards = projection::boards(root).ok()?;
    // A mirror on a second board can supersede a local inbox copy.
    for source in [Source::Mirror, Source::Inbox] {
        for board in &boards {
            let file = match source {
                Source::Mirror => &board.mirror,
                Source::Inbox => match &board.inbox {
                    Some(path) => path,
                    None => continue,
                },
            };
            let path = root.join(file);
            let Some(text) = crate::private_file::read_slot_text(root, &path) else {
                continue;
            };
            let Some((title, heading)) = entry(source, &board.project, &path, &text, id) else {
                continue;
            };
            return Some(json!({
                "id": id,
                "title": title,
                "projected": true,
                "project": board.project,
                "source": board.source,
                "mirror": board.mirror,
                "inbox": board.inbox,
                "org": heading,
            }));
        }
    }
    None
}

fn entry(
    source: Source,
    project: &str,
    path: &Path,
    text: &str,
    id: &str,
) -> Option<(String, String)> {
    if id.is_empty() || !text.contains(id) {
        return None;
    }
    let lines: Vec<_> = text.lines().collect();
    let mut scan = org::OrgScan::new();
    let mut bounds = (0..lines.len())
        .filter(|&i| {
            !scan.observe(lines[i])
                && (lines[i].starts_with("* ")
                    || (source == Source::Mirror && lines[i].starts_with("** ")))
        })
        .peekable();
    while let Some(start) = bounds.next() {
        let end = bounds.peek().copied().unwrap_or(lines.len());
        let block = &lines[start..end];
        match source {
            Source::Mirror if !block[0].starts_with("** ") => continue,
            Source::Inbox if !pending(block) => continue,
            _ => {}
        }
        // A mention or a link can contain the ID. Only a property on
        // the issue itself counts. Let the tracker parse that drawer.
        if !block.iter().any(|line| {
            line.trim()
                .strip_prefix(":ID:")
                .is_some_and(|value| value.trim() == id)
        }) {
            continue;
        }
        let heading = render(source, block);
        let Ok(doc) = IssueDoc::parse(project, path.to_path_buf(), &heading) else {
            continue;
        };
        if let Some(issue) = doc.headings.into_iter().find(|h| h.id == id) {
            return Some((issue.title, heading));
        }
    }
    None
}

fn pending(block: &[&str]) -> bool {
    block[0].starts_with("* TODO ")
        && block.iter().any(|line| line.trim() == ":END:")
        && !block
            .iter()
            .any(|line| line.trim_start().starts_with(":VISSUE_ID:"))
        && block[1..]
            .iter()
            .find(|line| !line.trim().is_empty())
            .is_some_and(|line| line.trim() == ":PROPERTIES:")
}

fn render(source: Source, block: &[&str]) -> String {
    if source == Source::Inbox {
        return block.join("\n") + "\n";
    }
    // Raise the mirror's issue and nested headings one level without
    // touching a literal star in emphasis, an example or a code block.
    let mut scan = org::OrgScan::new();
    let mut out = String::new();
    for &line in block {
        if scan.observe(line) || !org::is_headline(line) {
            out.push_str(line);
        } else {
            out.push_str(&line[1..]);
        }
        out.push('\n');
    }
    out.truncate(out.trim_end().len());
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{routed_card, write_file, TrackerReading};
    use std::fs;
    use vissue_core::{Layout, Router};

    fn board(root: &Path) -> Router {
        fs::create_dir_all(root.join("Issues/alpha")).unwrap();
        write_file(
            root.join("vissue.toml"),
            r#"prefix = "Issues"
[[projection.board]]
project = "alpha"
source = "upstream"
mirror = "missing.org"
inbox = "inbox.org"
[[projection.board]]
project = "alpha"
source = "upstream"
mirror = "mirror.org"
"#,
        )
        .unwrap();
        Router::unrouted(Layout::new(root, "Issues"))
    }

    #[test]
    fn both_readers_prefer_the_tracker_then_every_mirror_then_pending_work() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let router = board(root);
        let inbox =
            "* TODO [#B] API review at 10:30 :bug:\n:PROPERTIES:\n:ID: alpha-card\n:END:\nBody.\n";
        let path = root.join("inbox.org");
        write_file(&path, inbox).unwrap();
        let read = || {
            let direct = routed_card(&router, "alpha-card").unwrap();
            let _reading = TrackerReading::enter();
            let cached = routed_card(&router, "alpha-card").unwrap();
            assert_eq!(direct, cached);
            direct
        };
        let pending = read();
        assert_eq!(pending["title"], "API review at 10:30");
        assert_eq!(pending["projected"], true);
        assert_eq!(pending["project"], "alpha");
        assert_eq!(pending["source"], "upstream");
        assert_eq!(pending["mirror"], "missing.org");
        assert_eq!(pending["inbox"], "inbox.org");
        assert_eq!(pending["org"], inbox);

        let mirror = "* alpha\n** DONE [#A] Mirrored work [1/2] :task:\n\
                      :PROPERTIES:\n:ID: alpha-card\n:END:\n*emphasis*\n*** Steps\n\
                      #+begin_src text\n** Example\n#+end_src\n** TODO Next\n";
        write_file(root.join("mirror.org"), mirror).unwrap();
        let projected = read();
        assert_eq!(projected["title"], "Mirrored work");
        assert_eq!(projected["mirror"], "mirror.org");
        assert_eq!(projected["inbox"], Value::Null);
        assert_eq!(
            projected["org"],
            "* DONE [#A] Mirrored work [1/2] :task:\n\
                   :PROPERTIES:\n:ID: alpha-card\n:END:\n*emphasis*\n** Steps\n\
                   #+begin_src text\n** Example\n#+end_src\n"
        );

        write_file(
            root.join("Issues/alpha/issues.org"),
            "* TODO Source\n:PROPERTIES:\n:ID: alpha-card\n:END:\n",
        )
        .unwrap();
        let original = read();
        assert_eq!(original["title"], "Source");
        assert!(original.get("projected").is_none());
        assert_eq!(fs::read_to_string(path).unwrap(), inbox);
        assert_eq!(fs::read_to_string(root.join("mirror.org")).unwrap(), mirror);
    }

    #[test]
    fn examples_receipts_and_body_mentions_are_not_issue_ids() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let router = board(root);
        write_file(
            root.join("inbox.org"),
            "#+begin_src text\n* TODO Example\n:PROPERTIES:\n:ID: alpha-fake\n:END:\n#+end_src\n\
             * TODO Filed\n:PROPERTIES:\n:ID: alpha-file\n:END:\n:VISSUE_ID: alpha-file\n\
             * DONE Old\n:PROPERTIES:\n:ID: alpha-done\n:END:\n\
             * TODO Body\n:ID: alpha-body\n",
        )
        .unwrap();
        let mirror = "* alpha\n** TODO Visible\n:PROPERTIES:\n:ID: alpha-real\n:END:\n\
                      #+begin_src text\n** TODO Code\n:PROPERTIES:\n:ID: alpha-code\n:END:\n\
                      #+end_src\n";
        write_file(root.join("mirror.org"), mirror).unwrap();
        for suffix in ["fake", "file", "done", "body", "code", "none"] {
            let id = format!("alpha-{suffix}");
            let missed = routed_card(&router, &id).unwrap_err();
            assert!(matches!(
                missed.downcast_ref(),
                Some(vissue_core::Error::IssueNotFound { .. })
            ));
            let _reading = TrackerReading::enter();
            assert!(routed_card(&router, &id).is_err());
        }
    }
}
