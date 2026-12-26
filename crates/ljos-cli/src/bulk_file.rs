//! `ljos file --from FILE`: many tickets in one tracker commit.
//!
//! Every row is read and checked before anything is written. The writes go
//! through `vissue_core::ops::create`, as a plan's checklist does. Each
//! row goes where a single `ljos file` would put it. Each file the batch
//! writes is kept as it was before the batch first wrote it, and a row the
//! tracker refuses puts those files back, and no others, so the tracker is
//! left as it was. The commit names the first id and how many more.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

/// The most rows one `ljos file --from` takes.
pub const MAX_ROWS: usize = 10_000;

const COLUMNS: &[&str] = &["title", "body", "tags", "parent", "priority", "type"];

/// One ticket to file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Row {
    pub title: String,
    pub body: Option<String>,
    pub tags: Option<String>,
    pub parent: Option<String>,
    pub priority: Option<char>,
    pub kind: Option<String>,
    /// The row number the parser's errors give this row: its line in JSON
    /// Lines, blank lines counted, or its CSV record with the header as 1.
    pub line: usize,
}

/// Values a row leaves out: the `ljos file` flags given with `--from`.
#[derive(Debug, Clone, Default)]
pub struct Defaults {
    pub project: Option<String>,
    pub parent: Option<String>,
    pub kind: Option<String>,
    pub tags: Option<String>,
    pub priority: Option<String>,
}

fn unknown_column(line: usize, name: &str) -> anyhow::Error {
    anyhow::anyhow!(
        "file --from: row {line}: unknown column {name:?}; the columns are {}",
        COLUMNS.join(", ")
    )
}

fn priority(line: usize, raw: &str) -> Result<Option<char>> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(None);
    }
    match raw {
        "A" | "B" | "C" | "a" | "b" | "c" => Ok(raw.chars().next().map(|c| c.to_ascii_uppercase())),
        other => bail!("file --from: row {line}: priority {other:?} is not A, B or C"),
    }
}

fn set(row: &mut Row, line: usize, column: &str, value: &str) -> Result<()> {
    let some = || {
        let value = value.trim();
        (!value.is_empty()).then(|| value.to_string())
    };
    match column {
        "title" => row.title = value.trim().to_string(),
        "body" => row.body = (!value.trim().is_empty()).then(|| value.trim_end().to_string()),
        "tags" => row.tags = some(),
        "parent" => row.parent = some(),
        "priority" => row.priority = priority(line, value)?,
        "type" => row.kind = some(),
        other => return Err(unknown_column(line, other)),
    }
    Ok(())
}

fn check_title(line: usize, row: &Row) -> Result<()> {
    if row.title.is_empty() {
        bail!("file --from: row {line}: the title is empty");
    }
    if row.title.contains(['\n', '\r']) {
        bail!("file --from: row {line}: the title has a line break");
    }
    Ok(())
}

/// Rows out of JSON Lines: one object per line, blank lines skipped. `tags`
/// may be a string or a list of strings.
///
/// # Errors
///
/// A line is not a JSON object, names an unknown column, or a row fails
/// its check.
pub fn parse_jsonl(text: &str) -> Result<Vec<Row>> {
    let mut rows = Vec::new();
    for (at, raw) in text.lines().enumerate() {
        let line = at + 1;
        if raw.trim().is_empty() {
            continue;
        }
        let value: serde_json::Value = serde_json::from_str(raw)
            .map_err(|e| anyhow::anyhow!("file --from: row {line} is not JSON: {e}"))?;
        let Some(object) = value.as_object() else {
            bail!("file --from: row {line} is not a JSON object");
        };
        let mut row = Row {
            line,
            ..Row::default()
        };
        for (key, value) in object {
            let text = match value {
                serde_json::Value::Null => String::new(),
                serde_json::Value::String(s) => s.clone(),
                serde_json::Value::Array(items) if key == "tags" => items
                    .iter()
                    .map(|item| {
                        item.as_str().map(str::to_string).ok_or_else(|| {
                            anyhow::anyhow!("file --from: row {line}: a tag is not a string")
                        })
                    })
                    .collect::<Result<Vec<_>>>()?
                    .join(","),
                other => bail!("file --from: row {line}: {key} is {other}, not a string"),
            };
            set(&mut row, line, key, &text)?;
        }
        check_title(line, &row)?;
        rows.push(row);
    }
    Ok(rows)
}

/// Rows out of CSV with a header that names the columns.
///
/// # Errors
///
/// The CSV is refused, names an unknown column or no `title`, or a row
/// fails its check.
pub fn parse_csv_rows(what: &str, bytes: &[u8]) -> Result<Vec<Row>> {
    let csv = crate::table::parse_csv(what, bytes).map_err(|e| {
        anyhow::anyhow!(
            "file --from: {}",
            e.to_string().trim_start_matches("table: ")
        )
    })?;
    for (at, name) in csv.header.iter().enumerate() {
        if !COLUMNS.contains(&name.trim()) {
            return Err(unknown_column(1, name));
        }
        if let Some(first) = csv.header[..at]
            .iter()
            .position(|h| h.trim() == name.trim())
        {
            bail!(
                "file --from: {what}: header columns {} ({:?}) and {} ({name:?}) are both {}",
                first + 1,
                csv.header[first],
                at + 1,
                name.trim()
            );
        }
    }
    if !csv.header.iter().any(|h| h.trim() == "title") {
        bail!("file --from: {what} has no title column");
    }
    let mut rows = Vec::new();
    for (at, cells) in csv.rows.iter().enumerate() {
        let line = at + 2;
        let mut row = Row {
            line,
            ..Row::default()
        };
        for (name, cell) in csv.header.iter().zip(cells) {
            set(&mut row, line, name.trim(), cell)?;
        }
        check_title(line, &row)?;
        rows.push(row);
    }
    Ok(rows)
}

/// The rows of `path`: JSON Lines for `.jsonl` or `.ndjson`, CSV for
/// `.csv`, and otherwise JSON Lines when the first character is `{`.
/// `-` reads stdin.
///
/// # Errors
///
/// The file cannot be read, has no rows or more than [`MAX_ROWS`], or a
/// row is refused.
pub fn read_rows(path: &Path) -> Result<Vec<Row>> {
    let what = path.display().to_string();
    let bytes = if what == "-" {
        let mut buf = Vec::new();
        std::io::Read::read_to_end(&mut std::io::stdin(), &mut buf)
            .context("file --from: stdin")?;
        buf
    } else {
        std::fs::read(path).with_context(|| format!("file --from: could not read {what}"))?
    };
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let jsonl = match ext.as_str() {
        "jsonl" | "ndjson" => true,
        "csv" => false,
        _ => bytes
            .iter()
            .find(|b| !b.is_ascii_whitespace())
            .is_some_and(|b| *b == b'{'),
    };
    let rows = if jsonl {
        let text = std::str::from_utf8(&bytes).map_err(|e| {
            anyhow::anyhow!(
                "file --from: {what} is not UTF-8 (byte {})",
                e.valid_up_to()
            )
        })?;
        parse_jsonl(text)?
    } else {
        parse_csv_rows(&what, &bytes)?
    };
    if rows.is_empty() {
        bail!("file --from: {what} has no rows");
    }
    if rows.len() > MAX_ROWS {
        bail!(
            "file --from: {what} has {} rows, over the {MAX_ROWS} row cap",
            rows.len()
        );
    }
    Ok(rows)
}

/// A lock file is never removed or rewritten. A writer may hold it or wait
/// on it, and a new file under its name lets a second writer in beside the
/// first.
fn is_lock(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "lock")
}

/// What a snapshot saw at a path.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Entry {
    /// A regular file, with its bytes.
    File(Vec<u8>),
    /// A symbolic link, with its target. It is never followed, removed or
    /// written.
    Link(PathBuf),
}

/// Paths, with what was there.
type Files = BTreeMap<PathBuf, Entry>;

/// What is at `path` without following a link: `None` when there is
/// nothing, or something that is neither a file nor a link.
fn entry(path: &Path) -> Result<Option<Entry>> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    };
    let read = || format!("reading {}", path.display());
    Ok(if meta.file_type().is_symlink() {
        Some(Entry::Link(std::fs::read_link(path).with_context(read)?))
    } else if meta.is_file() {
        Some(Entry::File(std::fs::read(path).with_context(read)?))
    } else {
        None
    })
}

/// Whether `path` is a regular file and not a link to one.
fn is_plain_file(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file())
}

/// The files of the project directory `dir` that a create writes:
/// `issues.org` and each entry of `issues/` but the lock files. A link is
/// recorded with its target and not followed, the project directory and
/// `issues/` included. Nothing else there is read.
fn snapshot(dir: &Path) -> Result<Files> {
    let mut out = BTreeMap::new();
    if let Some(link @ Entry::Link(_)) = entry(dir)? {
        out.insert(dir.to_path_buf(), link);
    }
    let board = dir.join("issues.org");
    if let Some(found) = entry(&board)? {
        out.insert(board, found);
    }
    let ledger = dir.join("issues");
    if let Some(link @ Entry::Link(_)) = entry(&ledger)? {
        out.insert(ledger, link);
        return Ok(out);
    }
    if !ledger.is_dir() {
        return Ok(out);
    }
    for item in
        std::fs::read_dir(&ledger).with_context(|| format!("reading {}", ledger.display()))?
    {
        let path = item?.path();
        if is_lock(&path) {
            continue;
        }
        if let Some(found) = entry(&path)? {
            out.insert(path, found);
        }
    }
    Ok(out)
}

/// A batch writes a board only through `issues.org` and `issues/` that are
/// not links: a create replaces a linked `issues.org` with a plain file,
/// and a link under either name points the batch at files it never read.
fn refuse_links(issues: &Path) -> Result<()> {
    let ledger = issues.with_file_name("issues");
    for path in [issues, ledger.as_path()] {
        if std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink()) {
            bail!(
                "file --from: {} is a symbolic link, so the batch writes nothing; file its tickets with `ljos file` one at a time",
                path.display()
            );
        }
    }
    Ok(())
}

/// A file a batch wrote.
#[derive(Debug, Clone, Default)]
struct Touch {
    /// Its bytes before the batch first wrote it; `None` for a file the
    /// batch made.
    was: Option<Vec<u8>>,
    /// The ids the batch filed in it.
    ids: Vec<String>,
}

/// Each file a batch wrote.
type Touched = BTreeMap<PathBuf, Touch>;

/// Put back each file in `touched`: one the batch made is removed, one it
/// rewrote gets its bytes back as they were. No other file is read or
/// written. A file that cannot be put back does not stop the rest; each is
/// returned with why. The caller has the project's issues lock and has
/// checked that each file is as the batch left it.
fn restore(touched: &Touched) -> Vec<(&Path, anyhow::Error)> {
    let mut failed = Vec::new();
    for (path, touch) in touched {
        let put = if !is_plain_file(path) {
            Err(anyhow::anyhow!("it is no longer a plain file"))
        } else {
            match &touch.was {
                None => std::fs::remove_file(path).map_err(anyhow::Error::from),
                Some(bytes) => {
                    crate::tracker_tmp::replace_bytes(path, bytes).map_err(anyhow::Error::from)
                }
            }
        };
        if let Err(e) = put {
            failed.push((path.as_path(), e));
        }
    }
    failed
}

/// A row with the project and parent it is filed under.
#[derive(Debug, Clone)]
pub struct Placed {
    pub row: Row,
    pub project: String,
    pub parent: Option<String>,
    /// Set when the row took `LJOS_PROJECT` or `vissue identity`.
    pub source: Option<crate::ProjectSource>,
}

/// Where each row goes, by the rules a single `ljos file` follows: a row
/// with a parent, its own or `--parent`, is filed in that parent's project,
/// whatever `-p` names; one without is a child of `held`, the held issue,
/// unless `-p` or the checkout names another project,
/// and is otherwise filed in `-p`, else the checkout's project, else
/// `LJOS_PROJECT`. `--top` keeps a row with no parent at the top of its
/// project. The second value is each distinct line about a placement.
/// [`crate::file_placement`] supplies its line.
/// A row placed from `LJOS_PROJECT` or `vissue identity` records that source.
/// The source line is built once the rows exist, and it names the spelling
/// each of those rows was filed under.
///
/// # Errors
///
/// A row has no project, or a project name is refused.
pub fn place_rows(
    rows: &[Row],
    defaults: &Defaults,
    top: bool,
    held: Option<String>,
) -> Result<(Vec<Placed>, Vec<String>)> {
    let no_hold = held.is_none();
    let mut placed = Vec::with_capacity(rows.len());
    let mut notes: Vec<String> = Vec::new();
    for row in rows {
        let line = row.line;
        let parent = row.parent.clone().or_else(|| defaults.parent.clone());
        let named_parent = parent.is_some();
        let top_row = top && !named_parent;
        let (parent, project, note) =
            crate::file_placement(top_row, parent, defaults.project.clone(), held.clone());
        if project.is_none() && parent.is_none() {
            if let Some(note) = note.as_deref().filter(|n| n.starts_with("project: ")) {
                bail!("file --from: row {line}: {}", note.trim_end());
            }
        }
        let mut source = None;
        let project = project.or_else(|| {
            if !no_hold || top_row || named_parent || defaults.project.is_some() {
                return None;
            }
            let raw = crate::env_project()?;
            if crate::env_project_filed().is_some() {
                source = Some(crate::ProjectSource::LjosProject);
            }
            Some(raw)
        });
        let project = match project {
            Some(project) => project,
            None if top_row => {
                let (name, src) = crate::seat_default_project().with_context(|| {
                    format!("file --from: row {line}: no project, so pass `-p NAME`")
                })?;
                source = Some(src);
                name
            }
            None => bail!(
                "file --from: row {line}: no project, so pass `-p NAME` or give the row a parent"
            ),
        };
        if let Some(note) = note {
            if !notes.contains(&note) {
                notes.push(note);
            }
        }
        placed.push(Placed {
            row: row.clone(),
            project,
            parent,
            source,
        });
    }
    Ok((placed, notes))
}

/// What `ljos file --from` filed.
pub struct Filed {
    pub ids: Vec<String>,
    /// Each project a row went to, in the order first used.
    pub projects: Vec<String>,
    /// The project each placed row was filed in, in row order.
    pub row_projects: Vec<String>,
    pub persisted: String,
}

/// One project directory the batch writes, as this batch last left it,
/// and the files the batch wrote there.
struct Board {
    project: String,
    issues: PathBuf,
    dir: PathBuf,
    ours: Files,
    /// The board in `ours`, rendered as `vissue` writes it.
    board: String,
    touched: Touched,
}

/// A row's create that [`Board::only_filed`] found to be the batch's own:
/// the directory and board after it, and the one file it wrote.
struct Own {
    now: Files,
    board: String,
    path: PathBuf,
    id: String,
}

/// Run `f` under the issues lock of `issues`.
fn locked<R>(issues: &Path, f: impl FnOnce() -> Result<R>) -> Result<R> {
    crate::with_wall_bounded_issues_lock(issues, || f().map_err(vissue_core::Error::from))
        .map_err(anyhow::Error::from)
}

fn parsed(project: &str, issues: &Path) -> Result<vissue_core::IssueDoc> {
    vissue_core::IssueDoc::parse_file(project, issues)
        .with_context(|| format!("reading {}", issues.display()))
}

/// The board at `issues`, a single file or a ledger, rendered with its
/// cookies filled.
fn rendered(project: &str, issues: &Path) -> Result<String> {
    let mut doc = parsed(project, issues)?;
    doc.refresh_statistics();
    Ok(doc.render_string())
}

/// The whole of the file `vissue` writes for a new issue whose heading
/// renders as `heading`, under a ledger whose preamble is `preamble`.
fn ledger_header(preamble: &str, heading: &str) -> String {
    let preamble = preamble.trim_end();
    let mut out = String::new();
    let mut start = 3;
    if !preamble.is_empty() {
        out.push_str(preamble);
        out.push_str("\n\n");
        start += preamble.lines().count() + 1;
    }
    let end = start + heading.lines().count().max(1) - 1;
    out.push_str(&format!(
        "#+VISSUE_LEDGER:\n#+VISSUE_LINES: {start} {end}\n{heading}"
    ));
    if !heading.ends_with('\n') {
        out.push('\n');
    }
    out.push_str("#+VISSUE_LEDGER_LOG:\n");
    out
}

/// The first `[[id:ID]]` or `[[id:ID][label]]` in `body` whose id is in
/// `known`, read as `vissue_core::ops::create` reads it for
/// `DISCOVERED_FROM`. A trailing `*weight` is the edge weight, not part
/// of the id.
fn first_existing_id_link(body: &str, known: &HashSet<String>) -> Option<String> {
    let mut rest = body;
    while let Some(start) = rest.find("[[") {
        let after_start = &rest[start + 2..];
        let end = after_start.find("]]")?;
        let raw = &after_start[..end];
        let target = raw.split_once("][").map_or(raw, |(target, _)| target);
        if let Some(raw_id) = target.trim().strip_prefix("id:") {
            let (id, _) = vissue_core::org::split_edge_token(raw_id);
            if known.contains(id) {
                return Some(id.to_string());
            }
        }
        rest = &after_start[end + 2..];
    }
    None
}

/// The ids `vissue_core::ops::create` would treat as known for this row:
/// its parent and the id links in its body, and only those that exist.
fn known_for(
    layout: &vissue_core::Layout,
    parent: Option<&str>,
    body: Option<&str>,
) -> Result<HashSet<String>> {
    let mut wanted = HashSet::new();
    if let Some(parent) = parent {
        wanted.insert(parent.to_string());
    }
    if let Some(body) = body {
        let mut rest = body;
        while let Some(start) = rest.find("[[") {
            let after_start = &rest[start + 2..];
            let Some(end) = after_start.find("]]") else {
                break;
            };
            let raw = &after_start[..end];
            let target = raw.split_once("][").map_or(raw, |(target, _)| target);
            if let Some(raw_id) = target.trim().strip_prefix("id:") {
                let (id, _) = vissue_core::org::split_edge_token(raw_id);
                if !id.is_empty() {
                    wanted.insert(id.to_string());
                }
            }
            rest = &after_start[end + 2..];
        }
    }
    if wanted.is_empty() {
        return Ok(wanted);
    }
    vissue_core::store::find_org_ids(layout, &wanted).map_err(anyhow::Error::from)
}

/// One row as it was handed to `vissue_core::ops::create`, with the id it
/// came back with.
struct Want<'a> {
    id: &'a str,
    title: &'a str,
    priority: Option<char>,
    kind: Option<&'a str>,
    tags: Option<&'a str>,
    parent: Option<&'a str>,
    body: Option<&'a str>,
    /// The tracker's configured default priority.
    cfg_priority: char,
    /// [`known_for`] this row, read just before the create.
    known: HashSet<String>,
    /// Today as an inactive Org date, read before and after the create.
    days: [String; 2],
}

impl Want<'_> {
    /// The heading `ops::create` writes for this row at `priority`.
    /// `CREATED` is the day it ran, so it is read from `found`; `None` when
    /// `found` has no `CREATED` or it is not one of `days`.
    fn heading(
        &self,
        found: &vissue_core::IssueHeading,
        priority: char,
    ) -> Option<vissue_core::IssueHeading> {
        use vissue_core::{org::is_org_tag_char, props};
        let mut properties = BTreeMap::new();
        properties.insert("ID".to_string(), self.id.to_string());
        let created = found.properties.get("CREATED")?;
        if !self.days.contains(created) {
            return None;
        }
        properties.insert("CREATED".to_string(), created.clone());
        if let Some(from) = self
            .body
            .and_then(|body| first_existing_id_link(body, &self.known))
        {
            props::insert(&mut properties, props::DISCOVERED_FROM, from);
        }
        let mut org_tags: Vec<String> = Vec::new();
        if let Some(kind) = self.kind {
            props::insert(&mut properties, props::TYPE, kind.to_string());
            if !kind.is_empty() && kind.chars().all(is_org_tag_char) {
                org_tags.push(kind.to_string());
            }
        }
        if let Some(tags) = self.tags {
            let mut property_tags: Vec<String> = Vec::new();
            for tag in tags.split([',', ':']).map(str::trim) {
                if tag.is_empty() {
                    continue;
                }
                let list = if tag.chars().all(is_org_tag_char) {
                    &mut org_tags
                } else {
                    &mut property_tags
                };
                if !list.iter().any(|seen| seen == tag) {
                    list.push(tag.to_string());
                }
            }
            if !property_tags.is_empty() {
                properties.insert(
                    vissue_core::model::TAGS_PROPERTY.to_string(),
                    property_tags.join(","),
                );
            }
        }
        if let Some(parent) = self.parent {
            props::insert(&mut properties, props::PARENT, parent.to_string());
        }
        Some(vissue_core::IssueHeading {
            id: self.id.to_string(),
            title: self.title.to_string(),
            state: "TODO".into(),
            priority,
            properties,
            org_tags,
            statistics: None,
            property_order: Vec::new(),
            extra_drawers: Vec::new(),
            body: match self.body {
                Some(body) if !body.trim().is_empty() => format!("{}\n", body.trim_end()),
                _ => String::new(),
            },
            logbook: Vec::new(),
            line_start: 0,
            line_end: 0,
        })
    }
}

impl Board {
    /// After `want` was filed here, and under the issues lock: the create
    /// if it is the only change since `ours`, else `None`. A create changes
    /// one file: `issues.org`, rewritten as vissue renders it, or on a
    /// ledger a new file for the id that is byte for byte the header vissue
    /// writes for it. The new heading is the one this row asked for, with
    /// nothing on it, and the board without it is the board the batch last
    /// left. Anything else may be another writer's, and a roll back would
    /// lose it.
    fn only_filed(&self, want: &Want) -> Result<Option<Own>> {
        let now = snapshot(&self.dir)?;
        let mut changed = now
            .iter()
            .filter(|(path, bytes)| self.ours.get(*path) != Some(*bytes))
            .map(|(path, _)| path)
            .chain(self.ours.keys().filter(|path| !now.contains_key(*path)));
        let (Some(changed), None) = (changed.next(), changed.next()) else {
            return Ok(None);
        };
        let Some(Entry::File(text)) = now.get(changed) else {
            return Ok(None);
        };
        if matches!(self.ours.get(changed), Some(Entry::Link(_))) {
            return Ok(None);
        }
        let mut doc = parsed(&self.project, &self.issues)?;
        let Some(found) = doc.headings.iter().find(|h| h.id == want.id) else {
            return Ok(None);
        };
        let house_new = !self.ours.contains_key(&self.issues);
        let priority = want
            .priority
            .unwrap_or(if doc.priorities_are_named() || house_new {
                doc.priority_spec().default
            } else {
                want.cfg_priority
            });
        let Some(heading) = want.heading(found, priority).map(|h| h.render()) else {
            return Ok(None);
        };
        let clean = if vissue_core::ledger::is_ledger(&self.issues) {
            changed == doc.heading_path(want.id)
                && !self.ours.contains_key(changed)
                && *text == ledger_header(&doc.preamble, &heading).into_bytes()
        } else {
            let mut whole = doc.clone();
            whole.refresh_statistics();
            *changed == self.issues && *text == whole.render_string().into_bytes()
        };
        if !clean || heading != found.render() {
            return Ok(None);
        }
        doc.refresh_statistics();
        let board = doc.render_string();
        doc.remove(want.id);
        doc.refresh_statistics();
        if doc.render_string() != self.board {
            return Ok(None);
        }
        let path = changed.clone();
        Ok(Some(Own {
            now,
            board,
            path,
            id: want.id.to_string(),
        }))
    }

    /// Take `own` as this batch's: the file it wrote is put back on a roll
    /// back, to the bytes it had before the batch first wrote it.
    fn accept(&mut self, own: Own) {
        let was = match self.ours.get(&own.path) {
            Some(Entry::File(bytes)) => Some(bytes.clone()),
            _ => None,
        };
        self.touched
            .entry(own.path)
            .or_insert(Touch {
                was,
                ids: Vec::new(),
            })
            .ids
            .push(own.id);
        self.ours = own.now;
        self.board = own.board;
    }

    /// Check under the issues lock that a row's create, `want`, is this
    /// batch's own, and take it. The error says why it is not: its write
    /// could not be checked, or another writer changed the directory
    /// meanwhile, whose change is never put back over.
    fn take(&mut self, want: &Want) -> Result<()> {
        let checked = locked(&self.issues, || self.only_filed(want))
            .map_err(|e| anyhow::anyhow!("its write could not be checked ({e:#})"))?;
        let Some(own) = checked else {
            bail!(
                "another writer changed {} while it was filed",
                self.dir.display()
            );
        };
        self.accept(own);
        Ok(())
    }

    /// Every id the batch filed here.
    fn ids(&self) -> impl Iterator<Item = &String> {
        self.touched.values().flat_map(|touch| &touch.ids)
    }
}

/// What a roll back did.
#[derive(Debug, Default)]
struct Undo {
    /// The boards, by index, it wrote a file back to.
    wrote: Vec<usize>,
    /// What it could not put back, and why.
    failed: Vec<String>,
    /// The ids still on the tracker.
    kept: Vec<String>,
}

/// Put back each board the batch wrote, holding all their issues locks
/// from the check to the last write. A board another writer changed since
/// this batch last wrote it is left as it is. A board or file that cannot
/// be put back does not stop the rest; the result names it and the ids it
/// keeps on the tracker.
fn roll_back(boards: &[Board]) -> Undo {
    let written: Vec<(usize, &Board)> = boards
        .iter()
        .enumerate()
        .filter(|(_, b)| !b.touched.is_empty())
        .collect();
    if written.is_empty() {
        return Undo::default();
    }
    let paths: Vec<&Path> = written.iter().map(|(_, b)| b.issues.as_path()).collect();
    let under_lock = || {
        let mut undo = Undo::default();
        for &(at, b) in &written {
            let changed = match snapshot(&b.dir) {
                Ok(now) if now == b.ours => None,
                Ok(_) => Some(format!("another writer changed {}", b.dir.display())),
                Err(e) => Some(format!("{e:#}")),
            };
            if let Some(why) = changed {
                undo.failed.push(why);
                undo.kept.extend(b.ids().cloned());
                continue;
            }
            let failed = restore(&b.touched);
            if failed.len() < b.touched.len() {
                undo.wrote.push(at);
            }
            for (path, e) in failed {
                undo.failed.push(format!("{}: {e:#}", path.display()));
                undo.kept.extend(b.touched[path].ids.iter().cloned());
            }
        }
        undo
    };
    crate::with_wall_bounded_issues_locks(&paths, || Ok(under_lock())).unwrap_or_else(|e| Undo {
        failed: vec![format!("{e:#}")],
        kept: written.iter().flat_map(|(_, b)| b.ids().cloned()).collect(),
        ..Undo::default()
    })
}

/// What a refused row's error says once `undo` has run over the batch
/// that filed `ids`.
fn undone(ids: &[String], undo: &Undo) -> String {
    if undo.failed.is_empty() {
        return format!(
            "nothing was filed: the {} tickets written before it were taken back",
            ids.len()
        );
    }
    let kept: Vec<&str> = ids
        .iter()
        .filter(|id| undo.kept.contains(id))
        .map(String::as_str)
        .collect();
    let mut out = format!(
        "the batch could not put back {}, so {} of the {} tickets filed are on the tracker and not committed: {}",
        undo.failed.join("; "),
        kept.len(),
        ids.len(),
        kept.join(" ")
    );
    if kept.len() < ids.len() {
        out.push_str("; the others were taken back");
    }
    out
}

/// Why a row stopped the batch.
enum Stop {
    /// Row `line` wrote nothing.
    Refused { line: usize, error: anyhow::Error },
    /// Row `line` filed `id`, but the batch could not take that write as its
    /// own, so it stays.
    Kept {
        line: usize,
        id: String,
        why: anyhow::Error,
    },
}

/// The error for a batch that `stop` ended after it filed `ids`. Every
/// such end goes through here, so the tickets in `ids` are taken back
/// wherever `roll_back` can put them back.
fn stopped(
    layout: &vissue_core::Layout,
    boards: &[Board],
    ids: &[String],
    stop: Stop,
) -> anyhow::Error {
    let lead = match &stop {
        Stop::Refused { line, error } => format!("file --from: row {line}: {error}"),
        Stop::Kept { line, id, why } => format!(
            "file --from: row {line} was filed as {id}, but {why:#}, so the batch stopped and {id} is on the tracker and not committed"
        ),
    };
    if ids.is_empty() {
        return match stop {
            Stop::Refused { .. } => anyhow::anyhow!("{lead}; nothing was written"),
            Stop::Kept { .. } => anyhow::anyhow!("{lead}"),
        };
    }
    let undo = roll_back(boards);
    for &at in &undo.wrote {
        // A poller may have read the rows written so far. The log is
        // append-only, so the undo is one more write.
        let _ = vissue_core::events::emit_issues_write(
            &vissue_core::events::events_dir(layout),
            &boards[at].project,
            &boards[at].issues,
        );
    }
    let rest = match stop {
        Stop::Kept { .. } if undo.failed.is_empty() => format!(
            "the {} tickets written before it were taken back",
            ids.len()
        ),
        _ => undone(ids, &undo),
    };
    anyhow::anyhow!("{lead}; {rest}")
}

/// File every placed row and commit the tracker once.
///
/// # Errors
///
/// A project is not in the tracker or is projected from another tracker,
/// or the tracker refuses a row. A refused row leaves the tracker as it
/// was, but for a project another writer changed meanwhile or a file that
/// could not be put back; the error names those and the tickets they keep.
pub fn file_rows(placed: &[Placed], defaults: &Defaults) -> Result<Filed> {
    let layout = vissue_core::Layout::resolve(None, None)?;
    file_batch(&layout, placed, defaults, vissue_core::ops::create)
}

/// [`file_rows`] in `layout`, with `create` writing each row's ticket.
fn file_batch(
    layout: &vissue_core::Layout,
    placed: &[Placed],
    defaults: &Defaults,
    mut create: impl FnMut(
        &vissue_core::Layout,
        &str,
        &str,
        vissue_core::ops::CreateOpts<'_>,
    ) -> vissue_core::Result<String>,
) -> Result<Filed> {
    layout
        .require_tracker_to_create()
        .context("file --from: no tracker to file in, so run `ljos onboard`")?;
    let default_priority = match defaults.priority.as_deref() {
        Some(p) => priority(0, p)
            .map_err(|_| anyhow::anyhow!("file --from: --priority {p:?} is not A, B or C"))?,
        None => None,
    };
    let cfg_priority = vissue_core::VissueConfig::load(layout)?
        .issues
        .default_priority;
    let projected = vissue_core::projection::boards(layout.root()).unwrap_or_default();
    let mut boards: Vec<Board> = Vec::new();
    let mut at_board = Vec::with_capacity(placed.len());
    let mut row_projects = Vec::with_capacity(placed.len());
    for place in placed {
        let line = place.row.line;
        let named = crate::project_name(&place.project)
            .map_err(|e| anyhow::anyhow!("file --from: row {line}: {e}"))?;
        let project = vissue_core::store::resolve_existing_project_case(layout, &named)
            .with_context(|| {
                format!("file --from: row {line}: no project {named:?} in the tracker")
            })?;
        row_projects.push(project.clone());
        if let Some(i) = boards.iter().position(|b| b.project == project) {
            at_board.push(i);
            continue;
        }
        if projected
            .iter()
            .any(|b| b.source != "self" && b.project.eq_ignore_ascii_case(&project))
        {
            bail!("file --from: row {line}: {project} is projected from another tracker; file its tickets with `ljos file` one at a time");
        }
        let issues = layout.project_issues_path(&project);
        let dir = issues
            .parent()
            .map(Path::to_path_buf)
            .context("file --from: the project file has no directory")?;
        refuse_links(&issues)?;
        let (ours, board) = locked(&issues, || {
            Ok((snapshot(&dir)?, rendered(&project, &issues)?))
        })?;
        at_board.push(boards.len());
        boards.push(Board {
            project,
            issues,
            dir,
            ours,
            board,
            touched: Touched::new(),
        });
    }
    let mut ids: Vec<String> = Vec::with_capacity(placed.len());
    // Nothing in here returns but through `Stop`, so a row that fails
    // after an earlier row wrote is always rolled back.
    let mut file_each = || -> std::result::Result<(), Stop> {
        for (at, place) in placed.iter().enumerate() {
            let line = place.row.line;
            let refused = |error: anyhow::Error| Stop::Refused { line, error };
            let board = at_board[at];
            let row = &place.row;
            let kind = row.kind.clone().or_else(|| defaults.kind.clone());
            let tags = row.tags.clone().or_else(|| defaults.tags.clone());
            let known =
                known_for(layout, place.parent.as_deref(), row.body.as_deref()).map_err(refused)?;
            let first_day = vissue_core::model::today_inactive_bracket();
            let text = create(
                layout,
                &boards[board].project,
                &row.title,
                vissue_core::ops::CreateOpts {
                    priority: row.priority.or(default_priority),
                    issue_type: kind.as_deref(),
                    tags: tags.as_deref(),
                    parent: place.parent.as_deref(),
                    body: row.body.as_deref(),
                    quiet: true,
                    ..vissue_core::ops::CreateOpts::default()
                },
            )
            .map_err(|e| refused(e.into()))?;
            let days = [first_day, vissue_core::model::today_inactive_bracket()];
            let id = text.trim().to_string();
            let want = Want {
                id: &id,
                title: &row.title,
                priority: row.priority.or(default_priority),
                kind: kind.as_deref(),
                tags: tags.as_deref(),
                parent: place.parent.as_deref(),
                body: row.body.as_deref(),
                cfg_priority,
                known,
                days,
            };
            if let Err(why) = boards[board].take(&want) {
                return Err(Stop::Kept { line, id, why });
            }
            ids.push(id);
        }
        Ok(())
    };
    if let Err(stop) = file_each() {
        return Err(stopped(layout, &boards, &ids, stop));
    }
    let persisted = crate::persist_tracker_many(&ids, "filed");
    Ok(Filed {
        ids,
        projects: boards.into_iter().map(|b| b.project).collect(),
        row_projects,
        persisted,
    })
}

/// One `project NAME: SOURCE` line for each distinct project the unnamed
/// rows were filed in.
///
/// `row_projects` is the spelling [`file_rows`] resolved for each row.
/// Rows with no source are skipped.
/// The same project is named once.
#[must_use]
pub fn unnamed_source_lines(placed: &[Placed], row_projects: &[String]) -> Vec<String> {
    let mut lines = Vec::new();
    for (place, project) in placed.iter().zip(row_projects) {
        let Some(source) = place.source else {
            continue;
        };
        let line = format!("project {project}: {}\n", source.label());
        if !lines.contains(&line) {
            lines.push(line);
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(path: &Path, body: impl AsRef<[u8]>) {
        crate::write_file(path, body).unwrap();
    }

    #[test]
    fn jsonl_takes_a_tag_list_and_refuses_an_unknown_column() {
        let _env_read = crate::test_env_read_lock();
        let rows =
            parse_jsonl("{\"title\":\"a\",\"tags\":[\"x\",\"y\"],\"priority\":\"b\"}\n\n").unwrap();
        assert_eq!(rows[0].tags.as_deref(), Some("x,y"));
        assert_eq!(rows[0].priority, Some('B'));
        let e = parse_jsonl("{\"title\":\"a\",\"owner\":\"z\"}")
            .unwrap_err()
            .to_string();
        assert!(e.contains("row 1: unknown column \"owner\""), "{e}");
    }

    #[test]
    fn a_row_keeps_the_number_its_errors_name() {
        let _env_read = crate::test_env_read_lock();
        let rows = parse_jsonl("{\"title\":\"a\"}\n\n{\"title\":\"b\"}\n").unwrap();
        assert_eq!(rows.iter().map(|r| r.line).collect::<Vec<_>>(), [1, 3]);
        let rows = parse_csv_rows("s.csv", b"title,type\na,bug\nb,epic\n").unwrap();
        assert_eq!(rows.iter().map(|r| r.line).collect::<Vec<_>>(), [2, 3]);
    }

    #[test]
    fn a_header_named_twice_once_with_spaces_is_refused() {
        let _env_read = crate::test_env_read_lock();
        let e = parse_csv_rows("s.csv", b"title,title \nkept,dropped\n")
            .unwrap_err()
            .to_string();
        assert_eq!(
            e,
            "file --from: s.csv: header columns 1 (\"title\") and 2 (\"title \") are both title"
        );
        let e = parse_csv_rows("s.csv", b"title, body,body\na,b,c\n")
            .unwrap_err()
            .to_string();
        assert!(
            e.contains("header columns 2 (\" body\") and 3 (\"body\")"),
            "{e}"
        );
    }

    #[test]
    fn a_roll_back_keeps_the_lock_file_and_never_puts_back_over_another_writer() {
        let _env_read = crate::test_env_read_lock();
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("demo");
        std::fs::create_dir_all(&dir).unwrap();
        let issues = dir.join("issues.org");
        let read = || std::fs::read_to_string(&issues).unwrap();
        put(&issues, "before\n");
        put(&issues, "ours\n");
        put(&dir.join("issues.org.lock"), "");
        let board = Board {
            project: "demo".into(),
            issues: issues.clone(),
            dir: dir.clone(),
            ours: snapshot(&dir).unwrap(),
            board: String::new(),
            touched: Touched::from([(
                issues.clone(),
                Touch {
                    was: Some(b"before\n".to_vec()),
                    ids: vec!["demo-a1".into()],
                },
            )]),
        };
        put(&issues, "theirs\n");
        let boards = std::slice::from_ref(&board);
        let undo = roll_back(boards);
        assert_eq!(
            undo.failed,
            [format!("another writer changed {}", dir.display())]
        );
        assert_eq!(undo.kept, ["demo-a1"]);
        assert!(undo.wrote.is_empty());
        assert_eq!(read(), "theirs\n");
        put(&issues, "ours\n");
        let undo = roll_back(boards);
        assert!(undo.failed.is_empty() && undo.kept.is_empty());
        assert_eq!(undo.wrote, [0]);
        assert_eq!(read(), "before\n");
        assert!(dir.join("issues.org.lock").is_file());
    }

    #[test]
    fn a_symlinked_board_is_never_taken_as_the_batch_s_and_never_removed() {
        let _env_read = crate::test_env_read_lock();
        let (root, layout, mut board) = demo(false);
        let real = root.path().join("real.org");
        #[expect(
            clippy::disallowed_methods,
            reason = "a test moves a board aside so a symlink can take its name"
        )]
        std::fs::rename(&board.issues, &real).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "a test plants a symlink the batch must refuse to follow"
        )]
        std::os::unix::fs::symlink(&real, &board.issues).unwrap();
        board.ours = snapshot(&board.dir).unwrap();
        let id = file(&layout, "new");
        assert_eq!(refuse_next(&mut board, &want(&layout, &id)), None);
        assert!(board.issues.is_file());
        assert!(real.is_file());
    }

    /// What the batch puts back once the check under the lock has passed.
    fn put_back(board: &Board) {
        assert!(restore(&board.touched).is_empty());
    }

    #[test]
    fn a_roll_back_touches_only_the_files_the_batch_wrote() {
        let _env_read = crate::test_env_read_lock();
        for ledger in [false, true] {
            let (_root, layout, mut board) = demo(ledger);
            let blob = board.dir.join("issues/blob.bin");
            put(&blob, [0xff, 0x00, 0xfe]);
            board.ours = snapshot(&board.dir).unwrap();
            let kept = snapshot(&board.dir).unwrap();
            let id = file(&layout, "new");
            let own = board.only_filed(&want(&layout, &id)).unwrap().unwrap();
            board.accept(own);
            put(&blob, [0xfe, 0xff]);
            let late = board.dir.join("issues/late.txt");
            put(&late, "late\n");
            put_back(&board);
            assert_eq!(
                std::fs::read(&blob).unwrap(),
                [0xfe, 0xff],
                "ledger {ledger}"
            );
            assert_eq!(std::fs::read(&late).unwrap(), b"late\n", "ledger {ledger}");
            let mut now = snapshot(&board.dir).unwrap();
            now.remove(&blob);
            now.remove(&late);
            let mut was = kept;
            was.remove(&blob);
            assert_eq!(now, was, "ledger {ledger}");
        }
    }

    #[test]
    fn a_batch_refuses_a_linked_board_or_ledger_directory_before_it_writes() {
        let _env_read = crate::test_env_read_lock();
        for name in ["issues.org", "issues"] {
            let (root, _layout, board) = demo(false);
            assert!(refuse_links(&board.issues).is_ok());
            let at = board.dir.join(name);
            let real = root.path().join(format!("real-{name}"));
            #[expect(
                clippy::disallowed_methods,
                reason = "a test moves a board aside so a symlink can take its name"
            )]
            std::fs::rename(&at, &real).unwrap();
            #[expect(
                clippy::disallowed_methods,
                reason = "a test plants a symlink the batch must refuse"
            )]
            std::os::unix::fs::symlink(&real, &at).unwrap();
            let e = refuse_links(&board.issues).unwrap_err().to_string();
            assert!(e.contains("is a symbolic link"), "{e}");
            assert!(std::fs::symlink_metadata(&at)
                .unwrap()
                .file_type()
                .is_symlink());
        }
    }

    #[test]
    fn a_symlink_another_writer_put_in_issues_stops_the_batch() {
        let _env_read = crate::test_env_read_lock();
        for ledger in [false, true] {
            let (root, layout, mut board) = demo(ledger);
            let id = file(&layout, "new");
            let link = board.dir.join("issues/theirs.org");
            #[expect(
                clippy::disallowed_methods,
                reason = "a test plants a symlink the batch must not follow or remove"
            )]
            std::os::unix::fs::symlink(root.path(), &link).unwrap();
            assert_eq!(
                refuse_next(&mut board, &want(&layout, &id)),
                None,
                "ledger {ledger}"
            );
            assert!(std::fs::symlink_metadata(&link).is_ok());
        }
    }

    #[test]
    fn a_snapshot_reads_only_the_files_a_create_writes() {
        let _env_read = crate::test_env_read_lock();
        let (_root, _layout, board) = demo(true);
        put(&board.dir.join("notes.txt"), "not the board\n");
        std::fs::create_dir_all(board.dir.join("issues/deeper")).unwrap();
        put(&board.dir.join("issues/deeper/x.org"), "deeper\n");
        let mut names: Vec<String> = snapshot(&board.dir)
            .unwrap()
            .keys()
            .map(|path| path.strip_prefix(&board.dir).unwrap().display().to_string())
            .collect();
        names.retain(|name| !name.starts_with("issues/demo-"));
        assert_eq!(names, ["issues/.ledger"]);
    }

    /// A tracker with project `demo` holding one issue, and the batch's
    /// board for it as `file_rows` first reads it.
    fn demo(ledger: bool) -> (tempfile::TempDir, vissue_core::Layout, Board) {
        let root = tempfile::tempdir().unwrap();
        let layout = vissue_core::Layout::new(root.path(), "tracker");
        let issues = layout.project_issues_path("demo");
        let dir = issues.parent().unwrap().to_path_buf();
        std::fs::create_dir_all(dir.join("issues")).unwrap();
        if ledger {
            put(&dir.join("issues/.ledger"), "");
        }
        file(&layout, "old");
        let board = Board {
            project: "demo".into(),
            board: rendered("demo", &issues).unwrap(),
            ours: snapshot(&dir).unwrap(),
            issues,
            dir,
            touched: Touched::new(),
        };
        (root, layout, board)
    }

    /// A second project, `project`, holding one issue, and the batch's board
    /// for it.
    fn open(layout: &vissue_core::Layout, project: &str) -> Board {
        let issues = layout.project_issues_path(project);
        let dir = issues.parent().unwrap().to_path_buf();
        std::fs::create_dir_all(&dir).unwrap();
        file_in(layout, project, "old");
        Board {
            project: project.into(),
            board: rendered(project, &issues).unwrap(),
            ours: snapshot(&dir).unwrap(),
            issues,
            dir,
            touched: Touched::new(),
        }
    }

    #[test]
    fn a_board_the_batch_never_wrote_does_not_hold_back_the_roll_back() {
        let _env_read = crate::test_env_read_lock();
        let (_root, layout, mut board) = demo(false);
        let before = board.ours.clone();
        let other = open(&layout, "other");
        let id = file(&layout, "new");
        let own = board.only_filed(&want(&layout, &id)).unwrap().unwrap();
        board.accept(own);
        put(&other.issues, "theirs\n");
        let dir = board.dir.clone();
        let undo = roll_back(&[board, other]);
        assert!(undo.failed.is_empty(), "{:?}", undo.failed);
        assert_eq!(undo.wrote, [0]);
        assert_eq!(snapshot(&dir).unwrap(), before);
        assert_eq!(
            std::fs::read_to_string(layout.project_issues_path("other")).unwrap(),
            "theirs\n"
        );
    }

    #[test]
    fn a_roll_back_puts_back_every_board_it_can() {
        let _env_read = crate::test_env_read_lock();
        let (_root, layout, mut board) = demo(true);
        let mut other = open(&layout, "other");
        let before = other.ours.clone();
        let id = file(&layout, "new");
        let own = board.only_filed(&want(&layout, &id)).unwrap().unwrap();
        board.accept(own);
        let other_id = file_in(&layout, "other", "new");
        let own = other
            .only_filed(&want(&layout, &other_id))
            .unwrap()
            .unwrap();
        other.accept(own);
        let ledger = board.dir.join("issues");
        crate::change_mode(&ledger, 0o555).unwrap();
        let path = board.touched.keys().next().unwrap().clone();
        let dir = other.dir.clone();
        let undo = roll_back(&[board, other]);
        crate::change_mode(&ledger, 0o755).unwrap();
        assert_eq!(snapshot(&dir).unwrap(), before);
        assert_eq!(undo.wrote, [1]);
        assert_eq!(undo.kept, std::slice::from_ref(&id));
        let said = undone(&[id.clone(), other_id.clone()], &undo);
        assert!(
            said.contains(&format!("could not put back {}: ", path.display()))
                && said.contains(&format!(
                    "1 of the 2 tickets filed are on the tracker and not committed: {id}; the others were taken back"
                )),
            "{said}"
        );
        assert!(!said.contains(&other_id), "{said}");
    }

    /// Hold the issues lock of `board` as another writer would, until the
    /// file is dropped.
    fn hold_lock(board: &Board) -> std::fs::File {
        use std::os::unix::io::AsRawFd as _;
        #[expect(
            clippy::disallowed_methods,
            reason = "opens a path that is not a git hook"
        )]
        let held = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(board.dir.join("issues.org.lock"))
            .unwrap();
        // SAFETY: flock on a descriptor this test owns until it drops it.
        let locked = unsafe { libc::flock(held.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        assert_eq!(locked, 0);
        held
    }

    #[test]
    fn a_roll_back_waits_on_a_held_lock_no_longer_than_the_wall_budget() {
        let _env_read = crate::test_env_read_lock();
        let (_root, layout, mut board) = demo(false);
        let id = file(&layout, "new");
        let own = board.only_filed(&want(&layout, &id)).unwrap().unwrap();
        board.accept(own);
        let held = hold_lock(&board);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _wall = crate::arm_wall_budget_for(
                std::time::Duration::from_millis(200),
                "sitting wall budget",
            );
            let undo = roll_back(std::slice::from_ref(&board));
            let _ = tx.send((undo.failed, undo.kept));
        });
        let (failed, kept) = rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("the roll back waited past its wall budget");
        drop(held);
        assert!(
            failed.len() == 1 && failed[0].contains("past the active wall budget"),
            "{failed:?}"
        );
        assert_eq!(kept, [id]);
    }

    /// Two rows, the first in `other` and the second in `demo`, filed by
    /// `file_batch`; `meanwhile` runs on `demo`'s directory right after
    /// the second row's create. The error, `other` as it was before the
    /// batch, and the ids `demo` holds after it.
    fn second_row_meanwhile(
        meanwhile: impl Fn(&Path),
    ) -> (String, bool, HashSet<String>, HashSet<String>) {
        let (_root, layout, board) = demo(false);
        let other = open(&layout, "other");
        let before = demo_ids(&layout);
        let placed: Vec<Placed> = ["other", "demo"]
            .into_iter()
            .enumerate()
            .map(|(at, project)| Placed {
                row: Row {
                    title: format!("in {project}"),
                    line: at + 1,
                    ..Row::default()
                },
                project: project.into(),
                parent: None,
                source: None,
            })
            .collect();
        let e = file_batch(
            &layout,
            &placed,
            &Defaults::default(),
            |layout, project, title, opts| {
                let made = vissue_core::ops::create(layout, project, title, opts);
                if project == "demo" {
                    meanwhile(&board.dir);
                }
                made
            },
        )
        .err()
        .expect("the second row stops the batch");
        let other_as_it_was = snapshot(&other.dir).unwrap() == other.ours;
        (format!("{e:#}"), other_as_it_was, before, demo_ids(&layout))
    }

    fn demo_ids(layout: &vissue_core::Layout) -> HashSet<String> {
        vissue_core::IssueDoc::parse_file("demo", &layout.project_issues_path("demo"))
            .unwrap()
            .known_ids()
            .into_iter()
            .collect()
    }

    #[test]
    fn a_row_another_writer_changed_stops_the_batch_and_takes_back_the_rows_before_it() {
        let _env_read = crate::test_env_read_lock();
        let (e, other_as_it_was, before, after) = second_row_meanwhile(|dir| {
            put(&dir.join("issues/side.txt"), "other writer\n");
        });
        let [id] = after.difference(&before).collect::<Vec<_>>()[..] else {
            panic!("demo holds {after:?}")
        };
        assert!(
            e.contains("another writer changed")
                && e.contains(&format!(
                    "row 2 was filed as {id}, but another writer changed"
                ))
                && e.contains(&format!(
                    "{id} is on the tracker and not committed; the 1 tickets written before it were taken back"
                )),
            "{e}"
        );
        assert!(other_as_it_was, "{e}");
    }

    #[test]
    fn a_row_whose_write_cannot_be_checked_takes_back_the_rows_before_it() {
        let _env_read = crate::test_env_read_lock();
        let (e, other_as_it_was, before, after) = second_row_meanwhile(|dir| {
            let path = dir.join("issues/unreadable.txt");
            put(&path, "other writer\n");
            crate::change_mode(&path, 0o000).unwrap();
        });
        let [id] = after.difference(&before).collect::<Vec<_>>()[..] else {
            panic!("demo holds {after:?}")
        };
        assert!(
            e.contains(&format!(
                "row 2 was filed as {id}, but its write could not be checked ("
            )) && e.contains(&format!(
                "{id} is on the tracker and not committed; the 1 tickets written before it were taken back"
            )),
            "{e}"
        );
        assert!(other_as_it_was, "{e}");
    }

    #[test]
    fn a_row_whose_id_scan_fails_takes_back_the_rows_before_it() {
        let _env_read = crate::test_env_read_lock();
        let (_root, layout, board) = demo(false);
        let other = open(&layout, "other");
        let before = demo_ids(&layout);
        let placed: Vec<Placed> = [("other", None), ("demo", Some("see [[id:demo-nope]]"))]
            .into_iter()
            .enumerate()
            .map(|(at, (project, body))| Placed {
                row: Row {
                    title: format!("in {project}"),
                    line: at + 1,
                    body: body.map(str::to_string),
                    ..Row::default()
                },
                project: project.into(),
                parent: None,
                source: None,
            })
            .collect();
        let notes = board.dir.join("notes.org");
        let e = file_batch(
            &layout,
            &placed,
            &Defaults::default(),
            |layout, project, title, opts| {
                let made = vissue_core::ops::create(layout, project, title, opts);
                if project == "other" {
                    put(&notes, "* Notes\n");
                    crate::change_mode(&notes, 0o000).unwrap();
                }
                made
            },
        )
        .err()
        .expect("the second row's id scan stops the batch");
        let e = format!("{e:#}");
        assert!(
            e.contains("row 2: ")
                && e.contains("nothing was filed: the 1 tickets written before it were taken back"),
            "{e}"
        );
        assert_eq!(snapshot(&other.dir).unwrap(), other.ours, "{e}");
        assert_eq!(demo_ids(&layout), before, "{e}");
    }

    const BODY: &str = "why, see [[id:nowhere]]";
    const TAGS: &str = "x,needs-review";

    fn file(layout: &vissue_core::Layout, title: &str) -> String {
        file_in(layout, "demo", title)
    }

    fn file_in(layout: &vissue_core::Layout, project: &str, title: &str) -> String {
        let made = vissue_core::ops::create(
            layout,
            project,
            title,
            vissue_core::ops::CreateOpts {
                issue_type: Some("task"),
                tags: Some(TAGS),
                body: Some(BODY),
                quiet: true,
                ..vissue_core::ops::CreateOpts::default()
            },
        );
        made.unwrap().trim().to_string()
    }

    fn want<'a>(layout: &vissue_core::Layout, id: &'a str) -> Want<'a> {
        Want {
            id,
            title: "new",
            priority: None,
            kind: Some("task"),
            tags: Some(TAGS),
            parent: None,
            body: Some(BODY),
            cfg_priority: vissue_core::VissueConfig::load(layout)
                .unwrap()
                .issues
                .default_priority,
            known: vissue_core::store::collect_org_ids(layout).unwrap(),
            days: [
                chrono::Local::now() - chrono::Duration::minutes(1),
                chrono::Local::now(),
            ]
            .map(|at| at.format("[%Y-%m-%d %a]").to_string()),
        }
    }

    /// What `file_rows` does with a filed row and then a refused one:
    /// `None` when the filed row stopped the batch, else what `roll_back`
    /// could not put back.
    fn refuse_next(board: &mut Board, want: &Want) -> Option<Vec<String>> {
        let own = board.only_filed(want).unwrap()?;
        board.accept(own);
        Some(roll_back(std::slice::from_ref(board)).failed)
    }

    #[test]
    fn a_batch_takes_back_a_create_that_is_its_own() {
        let _env_read = crate::test_env_read_lock();
        for ledger in [false, true] {
            let (_root, layout, mut board) = demo(ledger);
            let before = board.ours.clone();
            let id = file(&layout, "new");
            assert_eq!(
                refuse_next(&mut board, &want(&layout, &id)),
                Some(Vec::new())
            );
            assert_eq!(snapshot(&board.dir).unwrap(), before, "ledger {ledger}");
        }
    }

    #[test]
    fn a_batch_never_takes_back_a_file_another_writer_made_beside_the_board() {
        let _env_read = crate::test_env_read_lock();
        for ledger in [false, true] {
            let (_root, layout, mut board) = demo(ledger);
            let id = file(&layout, "new");
            let side = board.dir.join("issues/side.txt");
            put(&side, "other writer\n");
            assert_eq!(refuse_next(&mut board, &want(&layout, &id)), None);
            assert_eq!(std::fs::read_to_string(&side).unwrap(), "other writer\n");
            let doc = vissue_core::IssueDoc::parse_file("demo", &board.issues).unwrap();
            assert!(doc.known_ids().contains(&id), "ledger {ledger}");
        }
    }

    #[test]
    fn a_batch_never_takes_back_a_logbook_line_another_writer_put_on_the_new_heading() {
        let _env_read = crate::test_env_read_lock();
        let (_root, layout, mut board) = demo(false);
        let id = file(&layout, "new");
        let text = std::fs::read_to_string(&board.issues).unwrap();
        let at = text.find(id.as_str()).unwrap();
        let end = at + text[at..].find(":END:\n").unwrap() + ":END:\n".len();
        let line = "- Noted by other [2026-11-21 Sat 12:00]";
        let theirs = format!("{}:LOGBOOK:\n{line}\n:END:\n{}", &text[..end], &text[end..]);
        put(&board.issues, &theirs);
        assert_eq!(refuse_next(&mut board, &want(&layout, &id)), None);
        assert_eq!(std::fs::read_to_string(&board.issues).unwrap(), theirs);
    }

    #[test]
    fn a_batch_never_takes_back_a_ledger_record_another_writer_appended() {
        let _env_read = crate::test_env_read_lock();
        let (_root, layout, mut board) = demo(true);
        let id = file(&layout, "new");
        let doc = vissue_core::IssueDoc::parse_file("demo", &board.issues).unwrap();
        let path = doc.heading_path(&id).to_path_buf();
        let mut theirs = std::fs::read_to_string(&path).unwrap();
        theirs.push_str("%% later-op 3\nabc\n");
        put(&path, &theirs);
        assert_eq!(refuse_next(&mut board, &want(&layout, &id)), None);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), theirs);
    }

    #[test]
    fn a_batch_never_takes_back_a_ledger_file_another_writer_added_to_above_its_log() {
        let _env_read = crate::test_env_read_lock();
        let (_root, layout, board) = demo(true);
        let id = file(&layout, "new");
        let doc = vissue_core::IssueDoc::parse_file("demo", &board.issues).unwrap();
        let path = doc.heading_path(&id).to_path_buf();
        let text = std::fs::read_to_string(&path).unwrap();
        let theirs = text.replace(
            "\n#+VISSUE_LEDGER_LOG:\n",
            "\n* TODO Theirs\n:PROPERTIES:\n:ID:         demo-zzzz\n:END:\n#+VISSUE_LEDGER_LOG:\n",
        );
        assert_ne!(theirs, text);
        put(&path, &theirs);
        assert!(board.only_filed(&want(&layout, &id)).unwrap().is_none());
        put(&path, format!("# theirs\n{text}"));
        assert!(board.only_filed(&want(&layout, &id)).unwrap().is_none());
        put(&path, &text);
        assert!(board.only_filed(&want(&layout, &id)).unwrap().is_some());
    }

    #[test]
    fn a_batch_stops_on_a_new_heading_that_is_not_the_row() {
        let _env_read = crate::test_env_read_lock();
        let (_root, layout, board) = demo(false);
        let id = file(&layout, "new");
        let mut other = want(&layout, &id);
        other.title = "renamed";
        assert!(board.only_filed(&other).unwrap().is_none());
        other = want(&layout, &id);
        other.priority = Some('A');
        assert!(board.only_filed(&other).unwrap().is_none());
        assert!(board.only_filed(&want(&layout, &id)).unwrap().is_some());
    }

    #[test]
    fn a_link_with_a_space_after_id_is_the_row_s_own_discovered_from() {
        let _env_read = crate::test_env_read_lock();
        let (_root, layout, board) = demo(false);
        let old = vissue_core::IssueDoc::parse_file("demo", &board.issues).unwrap();
        let body = format!("found in [[id: {} ]]", old.headings[0].id);
        let made = vissue_core::ops::create(
            &layout,
            "demo",
            "new",
            vissue_core::ops::CreateOpts {
                issue_type: Some("task"),
                tags: Some(TAGS),
                body: Some(&body),
                quiet: true,
                ..vissue_core::ops::CreateOpts::default()
            },
        );
        let id = made.unwrap().trim().to_string();
        let mut row = want(&layout, &id);
        row.body = Some(&body);
        assert!(board.only_filed(&row).unwrap().is_some());
    }

    /// Set `key` on the heading `id` as another writer would, and write the
    /// board back as vissue renders it.
    fn forge(board: &Board, id: &str, key: &str, value: &str) {
        let mut doc = vissue_core::IssueDoc::parse_file("demo", &board.issues).unwrap();
        let at = doc.headings.iter().position(|h| h.id == id).unwrap();
        doc.headings[at]
            .properties
            .insert(key.to_string(), value.to_string());
        doc.write().unwrap();
    }

    #[test]
    fn a_forged_created_or_discovered_from_is_not_the_row_s_create() {
        let _env_read = crate::test_env_read_lock();
        let (_root, layout, board) = demo(false);
        let id = file(&layout, "new");
        forge(&board, &id, "CREATED", "[2001-01-01 Mon]");
        assert!(board.only_filed(&want(&layout, &id)).unwrap().is_none());

        let (_root, layout, board) = demo(false);
        let id = file(&layout, "new");
        forge(&board, &id, "DISCOVERED_FROM", "nowhere");
        assert!(board.only_filed(&want(&layout, &id)).unwrap().is_none());
    }

    #[test]
    fn csv_rows_name_the_line_of_a_bad_priority() {
        let _env_read = crate::test_env_read_lock();
        let e = parse_csv_rows("s.csv", b"title,priority\na,A\nb,Z\n")
            .unwrap_err()
            .to_string();
        assert_eq!(e, "file --from: row 3: priority \"Z\" is not A, B or C");
    }

    #[test]
    fn a_placement_error_names_the_row_its_parser_gave() {
        let _env_read = crate::test_env_read_lock();
        let defaults = Defaults {
            project: Some("../demo".to_string()),
            ..Defaults::default()
        };
        for rows in [
            parse_csv_rows("s.csv", b"title\nGlaze the pots\n").unwrap(),
            parse_jsonl("\n{\"title\":\"Glaze the pots\"}\n").unwrap(),
        ] {
            let e = place_rows(&rows, &defaults, false, None)
                .unwrap_err()
                .to_string();
            assert_eq!(
                e,
                "file --from: row 2: project: pass -p demo, not -p ../demo"
            );
        }
    }
}
