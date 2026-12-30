//! One issue read from the one project file its id names.
//!
//! The tracker crate's own lookups walk every project of every layout the
//! router knows, to report an id defined twice. On a seat whose routing
//! config names a large vault that walk opens every ledger file in it, and
//! a gate that asks for a few records pays it once per question. The push
//! gate, `ljos vote` and `ljos consensus` ask for one issue at a time, so
//! they read the project the id's prefix names and nothing else.
//!
//! The id's project is the text before its last `-`. The default layout is
//! tried first, then the layout a route sends that project to, then every
//! other routed layout. When that search misses, and neither `VISSUE_NO_ROUTE`
//! nor an in-repo request is set, the seat's configured tracker is tried, so
//! a `VISSUE_ROOT` that names a review packet does not hide a ticket that
//! lives in the configured tracker. `VISSUE_NO_ROUTE`, and `LJOS_IN_REPO` /
//! `VISSUE_IN_REPO`, keep the process on the layout it was pointed at. The
//! first layout whose project file holds the id answers; a second definition
//! of the same id elsewhere is not looked for.
//! Every helper returns `None` when the id is not found that way, and the
//! caller then asks the tracker the slow way.
//!
//! A `vissue` process the seat runs about one issue is pointed at the
//! layout found here, with routing off ([`route_env`]), so it reads that
//! one tracker instead of walking every routed one.

use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use vissue_core::views::IssueRec;
use vissue_core::Layout;

/// The project an id names: the text before its last `-`.
#[must_use]
pub fn project_of(id: &str) -> Option<&str> {
    let (project, suffix) = id.trim().rsplit_once('-')?;
    (!project.is_empty() && !suffix.is_empty()).then_some(project)
}

/// The directory under `layout` that holds `project`, matched exactly and
/// then ignoring case, or `None` when the layout has no such project.
fn project_dir(layout: &Layout, project: &str) -> Option<String> {
    if layout.project_issues_path(project).exists() {
        return Some(project.to_string());
    }
    let lower = project.to_lowercase();
    listed_projects(layout)
        .into_iter()
        .find(|name| name.to_lowercase() == lower)
}

/// Projects under `layout`, without opening a fifo, a socket, or a device.
///
/// [`vissue_core::store::list_projects`] opens every nested `issues.org`
/// to read the `#+VISSUE:` stamp. That open waits on a fifo. When no
/// nested project file would wait, this is that list. When one would, the
/// walk stats it and leaves it closed, and still returns its project name.
pub(crate) fn listed_projects(layout: &Layout) -> Vec<String> {
    if nested_board_waits(layout) {
        projects_without_waiting(layout)
    } else {
        vissue_core::store::list_projects(layout).unwrap_or_default()
    }
}

fn inode_of(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt as _;
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.dev(), meta.ino()))
}

/// Whether a nested `issues.org` would wait if a project list opened it.
fn nested_board_waits(layout: &Layout) -> bool {
    let Ok(entries) = std::fs::read_dir(layout.projects_dir()) else {
        return false;
    };
    for entry in entries.flatten() {
        let name_owned = entry.file_name();
        let Some(name) = name_owned.to_str() else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let has_board = std::fs::metadata(path.join("issues.org")).is_ok();
        let Ok(inner) = std::fs::read_dir(&path) else {
            continue;
        };
        for sub in inner.flatten() {
            let sub_owned = sub.file_name();
            let Some(sub_name) = sub_owned.to_str() else {
                continue;
            };
            if sub_name.starts_with('.') || (has_board && sub_name == "issues") {
                continue;
            }
            let sub_path = sub.path();
            if sub_path.is_dir() && crate::waits_to_read(&sub_path.join("issues.org")) {
                return true;
            }
        }
    }
    false
}

/// [`listed_projects`] when a nested project file would wait.
fn projects_without_waiting(layout: &Layout) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(layout.projects_dir()) else {
        return Vec::new();
    };
    let mut projects = Vec::new();
    let mut held = std::collections::HashSet::new();
    let mut parents = Vec::new();
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let board = path.join("issues.org");
        let has_board = if let Some(key) = inode_of(&board) {
            projects.push(name.clone());
            let _ = held.insert(key);
            true
        } else {
            false
        };
        parents.push((name, path, has_board));
    }
    let mut nested = Vec::new();
    for (name, path, has_board) in parents {
        let Ok(inner) = std::fs::read_dir(&path) else {
            continue;
        };
        for sub in inner.flatten() {
            let sub_owned = sub.file_name();
            let Some(sub_name) = sub_owned.to_str() else {
                continue;
            };
            if sub_name.starts_with('.') || (has_board && sub_name == "issues") {
                continue;
            }
            let sub_path = sub.path();
            if !sub_path.is_dir() {
                continue;
            }
            let file = sub_path.join("issues.org");
            let key = if crate::waits_to_read(&file) {
                inode_of(&file)
            } else {
                stamped_tracker_key(&file)
            };
            if let Some(key) = key {
                if held.insert(key) {
                    nested.push(format!("{name}/{sub_name}"));
                }
            }
        }
    }
    nested.sort();
    projects.extend(nested);
    projects.sort();
    projects
}

/// The inode of a nested `issues.org` that carries `#+VISSUE:` in its header.
///
/// A fifo, a socket, or a device is not opened here. The caller includes
/// those through [`inode_of`].
fn stamped_tracker_key(path: &Path) -> Option<(u64, u64)> {
    use std::io::BufRead as _;
    use std::os::unix::fs::MetadataExt as _;
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let file = std::fs::File::open(path).ok()?;
    let stamped = std::io::BufReader::new(file)
        .lines()
        .take(40)
        .map_while(Result::ok)
        .any(|line| line.trim_start().starts_with("#+VISSUE:"));
    stamped.then_some((meta.dev(), meta.ino()))
}

/// One file's length and modification time.
type Stamp = (PathBuf, u64, std::time::SystemTime);

/// What a project's files look like on disk: the length and modification
/// time of `issues.org`, of a ledger's `issues/` directory beside it, and
/// of each file in that directory. Two reads with the same signature read
/// the same bytes, so a parse is kept while the signature holds.
fn signature(path: &Path) -> Option<Vec<Stamp>> {
    let stamp = |p: &Path| -> Option<Stamp> {
        let meta = std::fs::metadata(p).ok()?;
        Some((p.to_path_buf(), meta.len(), meta.modified().ok()?))
    };
    let mut out = vec![stamp(path)?];
    if let Some(ledger) = path.parent().map(|dir| dir.join("issues")) {
        if let Ok(entries) = std::fs::read_dir(&ledger) {
            let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
            files.sort();
            out.push(stamp(&ledger)?);
            for file in files {
                out.push(stamp(&file)?);
            }
        }
    }
    Some(out)
}

/// Parses kept while the files they came from keep the same signature,
/// keyed by a path and a name.
type IssueCache = Mutex<BTreeMap<(PathBuf, String), (Vec<Stamp>, Arc<Vec<IssueRec>>)>>;

/// Parses this process already made, by project file. A gate asks about
/// an issue, its parent and each child, each several times; one parse
/// answers them all while the files stay as they were.
static PARSED: IssueCache = Mutex::new(BTreeMap::new());

/// Every heading of one project, with the file each one lives in.
fn project_recs(layout: &Layout, dir: &str) -> Option<Arc<Vec<IssueRec>>> {
    let path = layout.project_issues_path(dir);
    let key = (path.clone(), dir.to_string());
    let sig = signature(&path);
    if let Some(sig) = &sig {
        let held = PARSED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((seen, recs)) = held.get(&key) {
            if seen == sig {
                return Some(Arc::clone(recs));
            }
        }
    }
    let recs = Arc::new(parse_recs(&path, dir)?);
    if let Some(sig) = sig {
        PARSED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(key, (sig, Arc::clone(&recs)));
    }
    Some(recs)
}

fn parse_recs(path: &Path, dir: &str) -> Option<Vec<IssueRec>> {
    if crate::waits_to_read(path) {
        return None;
    }
    let doc = vissue_core::IssueDoc::parse_file(dir, path).ok()?;
    let files: Vec<PathBuf> = doc
        .headings
        .iter()
        .map(|heading| doc.heading_path(&heading.id).to_path_buf())
        .collect();
    let tag_settings = doc.tag_settings.clone();
    Some(
        doc.headings
            .into_iter()
            .zip(files)
            .map(|(heading, path)| IssueRec {
                project: dir.to_string(),
                heading,
                path,
                tag_settings: tag_settings.clone(),
            })
            .collect(),
    )
}

/// An issue found in its own project: the layout, and every heading of
/// that project, so a caller can read the issue and its siblings from one
/// parse.
#[derive(Debug, Clone)]
pub struct Spot {
    pub layout: Layout,
    pub recs: Arc<Vec<IssueRec>>,
    id: String,
}

impl Spot {
    /// The record of the issue this spot was found for.
    #[must_use]
    pub fn rec(&self) -> &IssueRec {
        self.recs
            .iter()
            .find(|rec| rec.heading.id == self.id)
            .expect("a spot is only made for an id its recs hold")
    }

    /// The card `vissue show --json` prints for the issue.
    #[must_use]
    pub fn card(&self) -> Option<Value> {
        let svc = vissue_core::catalog::CatalogService::from_recs(&self.recs);
        serde_json::to_value(svc.detail(&self.id).ok()?).ok()
    }
}

/// [`Spot`] for `id` in `layout` alone.
///
/// A ticket filed with a project path such as `Software/hle-mm` sits at
/// `<root>/<prefix>/Software/hle-mm/issues.org` with `:ID:`
/// `Software/hle-mm-yled`. The full id is the heading. The bare id
/// `hle-mm-yled` is that heading with the leading segment removed, and
/// only when the file is in that nested directory.
#[must_use]
pub fn in_layout(layout: &Layout, id: &str) -> Option<Spot> {
    let id = id.trim();
    if let Some(spot) = direct_spot(layout, id) {
        return Some(spot);
    }
    nested_spot(layout, id)
}

fn direct_spot(layout: &Layout, id: &str) -> Option<Spot> {
    let project = project_of(id)?;
    let dir = project_dir(layout, project)?;
    let folded = project_recs(layout, &dir);
    let recs = match folded {
        Some(recs) if recs.iter().any(|rec| rec.heading.id == id) => recs,
        Some(recs) => board_union(layout, &dir, recs)?,
        None => board_union(layout, &dir, Arc::new(Vec::new()))?,
    };
    if !recs.iter().any(|rec| rec.heading.id == id) {
        return None;
    }
    Some(Spot {
        layout: layout.clone(),
        recs,
        id: id.to_string(),
    })
}

/// Headings that still live on `<prefix>/<project>/issues.org` after the
/// project was split. A packet reader folds `issues/<id>.org` and does not
/// see a heading that was appended to the board. The board text is parsed
/// as written: parent links and parent-identity properties are not rewritten.
fn board_union(
    layout: &Layout,
    dir: &str,
    folded: Arc<Vec<IssueRec>>,
) -> Option<Arc<Vec<IssueRec>>> {
    let path = layout.project_issues_path(dir);
    let text = crate::read_plain_file(&path).ok()?;
    let doc = vissue_core::IssueDoc::parse(dir, path.clone(), &text).ok()?;
    let mut extra = Vec::new();
    for heading in doc.headings {
        if heading.id.is_empty() || folded.iter().any(|rec| rec.heading.id == heading.id) {
            continue;
        }
        extra.push(IssueRec {
            project: dir.to_string(),
            path: path.clone(),
            tag_settings: doc.tag_settings.clone(),
            heading,
        });
    }
    if extra.is_empty() {
        return None;
    }
    let mut all = (*folded).clone();
    all.extend(extra);
    Some(Arc::new(all))
}

/// Copy a board-only heading into its per-issue packet so a packet reader
/// and `vissue vote` can open it. The board file is not rewritten, and the
/// copy keeps every property the heading already had.
fn publish_board_heading(id: &str) {
    let Some(project) = project_of(id) else {
        return;
    };
    let Ok(default) = Layout::resolve(None, None) else {
        return;
    };
    let mut layouts = vec![default.clone()];
    if let Ok(router) = vissue_core::Router::load(default) {
        layouts.push(router.route(project).layout.clone());
        for layout in router.unique_layouts() {
            layouts.push(layout.clone());
        }
    }
    let mut seen = Vec::new();
    for layout in layouts {
        let key = (layout.root().to_path_buf(), layout.prefix().to_string());
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        let Some(dir) = project_dir(&layout, project) else {
            continue;
        };
        let path = layout.project_issues_path(&dir);
        if !vissue_core::ledger::is_ledger(&path) {
            continue;
        }
        if project_recs(&layout, &dir)
            .is_some_and(|recs| recs.iter().any(|rec| rec.heading.id == id))
        {
            continue;
        }
        let Ok(text) = crate::read_plain_file(&path) else {
            continue;
        };
        let Ok(doc) = vissue_core::IssueDoc::parse(&dir, path.clone(), &text) else {
            continue;
        };
        if !doc.headings.iter().any(|heading| heading.id == id) {
            continue;
        }
        if vissue_core::ledger::migrate(&layout, false).is_ok() {
            forget_project(&path);
        }
    }
}

fn forget_project(path: &Path) {
    PARSED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .retain(|(key, _), _| key.as_path() != path);
}

/// `(project, last segment)` for `<prefix>/A/B/issues.org`. One level,
/// the same depth the tracker lists. A file that does not parse is
/// skipped, so one broken nested board does not hide another.
fn nested_dirs(layout: &Layout) -> Vec<(String, String)> {
    let dir = layout.projects_dir();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut parents: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    parents.sort();
    let mut out = Vec::new();
    for path in parents {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !path.is_dir() || name.starts_with('.') {
            continue;
        }
        let Ok(inner) = std::fs::read_dir(&path) else {
            continue;
        };
        let mut subs: Vec<PathBuf> = inner.flatten().map(|entry| entry.path()).collect();
        subs.sort();
        for sub in subs {
            let Some(sub_name) = sub.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !sub.is_dir() || sub_name.starts_with('.') || !sub.join("issues.org").is_file() {
                continue;
            }
            out.push((format!("{name}/{sub_name}"), sub_name.to_string()));
        }
    }
    out
}

/// The heading is the asked id, or the asked id is the heading with one
/// leading segment removed and the directory's last segment is the
/// project that bare id names.
fn legacy_hit(heading: &str, asked: &str, dir_name: &str) -> bool {
    if heading == asked {
        return true;
    }
    let Some((_, rest)) = heading.split_once('/') else {
        return false;
    };
    rest == asked && project_of(asked) == Some(dir_name)
}

fn nested_spot(layout: &Layout, asked: &str) -> Option<Spot> {
    let mut found: Option<Spot> = None;
    for (project, dir_name) in nested_dirs(layout) {
        let Some(recs) = project_recs(layout, &project) else {
            continue;
        };
        let hits: Vec<String> = recs
            .iter()
            .filter(|rec| legacy_hit(&rec.heading.id, asked, &dir_name))
            .map(|rec| rec.heading.id.clone())
            .collect();
        match hits.as_slice() {
            [] => continue,
            [one] => {
                if found.is_some() {
                    return None;
                }
                found = Some(Spot {
                    layout: layout.clone(),
                    recs,
                    id: one.clone(),
                });
            }
            _ => return None,
        }
    }
    found
}

/// Whether `VISSUE_NO_ROUTE` keeps this process on the layout it was
/// pointed at.
///
/// vissue's router treats a non-empty value other than `0` or `false` as
/// on. Unset, empty, `0`, and `false` leave routing on.
fn vissue_no_route_active() -> bool {
    match std::env::var("VISSUE_NO_ROUTE") {
        Ok(value) => {
            let value = value.trim();
            !value.is_empty() && value != "0" && !value.eq_ignore_ascii_case("false")
        }
        Err(_) => false,
    }
}

/// [`Spot`] for `id`: the default layout, then the layout a route names
/// for the id's project, then the other routed layouts. A miss there falls
/// back to the seat's configured tracker, which a packet `VISSUE_ROOT`
/// would otherwise hide. An active `VISSUE_NO_ROUTE`, or an in-repo request
/// ([`crate::tracker_place::in_repo_requested`]), skips that fallback.
#[must_use]
pub fn find(id: &str) -> Option<Spot> {
    let id = id.trim();
    project_of(id)?;
    let default = Layout::resolve(None, None).ok()?;
    if let Some(spot) = find_in(default.clone(), id) {
        return Some(spot);
    }
    // Routing is off, or this process asked for the checkout's own tracker.
    // The seat's configured tracker is a different place and is not a fallback.
    if vissue_no_route_active() || crate::tracker_place::in_repo_requested() {
        return None;
    }
    let configured = configured_layout()?;
    if same_layout(&default, &configured) {
        return None;
    }
    find_in(configured, id)
}

/// The seat's configured tracker, using the prefix its own `vissue.toml`
/// names. `VISSUE_PREFIX` belongs to the current root and is not applied.
fn configured_layout() -> Option<Layout> {
    let root = crate::tracker_place::configured()?;
    if !root.is_dir() {
        return None;
    }
    Some(
        vissue_core::config::layout_at(&root)
            .unwrap_or_else(|_| Layout::new(root, vissue_core::DEFAULT_PREFIX)),
    )
}

fn same_layout(left: &Layout, right: &Layout) -> bool {
    let canon = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    canon(left.root()) == canon(right.root()) && left.prefix() == right.prefix()
}

/// [`find`] inside one layout and the routes loaded over it.
fn find_in(default: Layout, id: &str) -> Option<Spot> {
    let project = project_of(id)?;
    if let Some(spot) = in_layout(&default, id) {
        return Some(spot);
    }
    let default_key = (default.root().to_path_buf(), default.prefix().to_string());
    let router = vissue_core::Router::load(default).ok()?;
    let routed = router.route(project);
    let mut tried = vec![
        (default_key.0, default_key.1),
        (
            routed.layout.root().to_path_buf(),
            routed.layout.prefix().to_string(),
        ),
    ];
    if let Some(dir) = project_dir(&routed.layout, &routed.dir) {
        if let Some(recs) = project_recs(&routed.layout, &dir) {
            if recs.iter().any(|rec| rec.heading.id == id) {
                return Some(Spot {
                    layout: routed.layout.clone(),
                    recs,
                    id: id.to_string(),
                });
            }
        }
    }
    for layout in router.unique_layouts() {
        let key = (layout.root().to_path_buf(), layout.prefix().to_string());
        if tried.contains(&key) {
            continue;
        }
        tried.push(key);
        if let Some(spot) = in_layout(layout, id) {
            return Some(spot);
        }
    }
    None
}

/// Verbs whose second word is the issue they read or write.
const ID_VERBS: &[&str] = &["show", "vote", "children", "recall", "note", "append"];

/// The environment that points a `vissue VERB ID ...` process at the
/// layout [`find`] reaches `ID` in, with routing off, so the process
/// reads that tracker alone: `ISSUE_ROOT` and `VISSUE_ROOT` (the tracker
/// reads `ISSUE_ROOT` first), `VISSUE_PREFIX`, and `VISSUE_NO_ROUTE`.
/// Empty for any other command line and for an id [`find`] does not
/// reach, including when the current root and the configured tracker both
/// miss it. `VISSUE_NO_ROUTE` is set only together with the layout that
/// holds the id. `LJOS_SEAT`, `VISSUE_AGENT`, and the harness session are
/// not in this list: the caller keeps them.
#[must_use]
pub fn route_env(args: &[&str]) -> Vec<(&'static str, String)> {
    let [verb, id, ..] = args else {
        return Vec::new();
    };
    if !ID_VERBS.contains(verb) || id.starts_with('-') {
        return Vec::new();
    }
    // A packet reader cannot see a heading that still lives only on the
    // board. Publish that heading into its packet before a write, and leave
    // parent identity properties as they stand.
    if matches!(*verb, "vote" | "note" | "append") {
        publish_board_heading(id);
    }
    let Some(spot) = find(id) else {
        return Vec::new();
    };
    let root = spot.layout.root().display().to_string();
    vec![
        ("ISSUE_ROOT", root.clone()),
        ("VISSUE_ROOT", root),
        ("VISSUE_PREFIX", spot.layout.prefix().to_string()),
        ("VISSUE_NO_ROUTE", "1".to_string()),
    ]
}

/// The reads whose answer is kept: `vissue show|vote|children ID --json`.
const KEPT_READS: &[&str] = &["show", "vote", "children"];

/// A kept read: the command line and the layout it was pointed at, the
/// signature of the issue's project files when it ran, and what it printed.
type KeptRead = (Vec<String>, Vec<Stamp>, String);

/// Reads this process already ran. The gate asks the same question of
/// the same issue several times in one check; each `vissue` process on a
/// large tracker walks every project in it.
static READS: Mutex<Vec<KeptRead>> = Mutex::new(Vec::new());

/// The key a kept read is filed under, and the project signature it holds
/// for: `None` for any command line but a kept read about an issue
/// [`find`] reaches.
#[must_use]
pub fn read_key(args: &[&str]) -> Option<(Vec<String>, Vec<Stamp>)> {
    let [verb, id, "--json"] = args else {
        return None;
    };
    if !KEPT_READS.contains(verb) {
        return None;
    }
    let spot = find(id)?;
    let sig = signature(&spot.layout.project_issues_path(&spot.rec().project))?;
    let mut key: Vec<String> = args.iter().map(|a| (*a).to_string()).collect();
    key.push(spot.layout.root().display().to_string());
    key.push(spot.layout.prefix().to_string());
    Some((key, sig))
}

/// What the read filed under `key` printed, while the project's files
/// still have signature `sig`.
#[must_use]
pub fn kept_read(key: &[String], sig: &[Stamp]) -> Option<String> {
    READS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .find(|(k, s, _)| k == key && s == sig)
        .map(|(_, _, out)| out.clone())
}

/// File what a read printed.
pub fn keep_read(key: Vec<String>, sig: Vec<Stamp>, out: &str) {
    let mut held = READS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    held.retain(|(k, _, _)| *k != key);
    held.push((key, sig, out.to_string()));
}

/// Drop every kept read. Any `vissue` command that is not a kept read may
/// write the tracker, and a tracker that is not a file on this disk (a
/// stand-in in a test) changes no signature when it does.
pub fn forget_reads() {
    READS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clear();
    TRACKERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clear();
}

/// The ballots in a heading's `:VOTES:` drawer, read the way the tracker
/// crate reads them: one ballot per agent, the last line winning, and a
/// line that is not a ballot left out.
#[must_use]
pub fn heading_ballots(heading: &vissue_core::IssueHeading) -> Vec<vissue_core::ops::Ballot> {
    let Some(drawer) = heading
        .extra_drawers
        .iter()
        .find(|d| drawer_name_is(d, "VOTES"))
    else {
        return Vec::new();
    };
    let mut ballots: Vec<vissue_core::ops::Ballot> = Vec::new();
    for line in drawer.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case(":VOTES:")
            || trimmed.eq_ignore_ascii_case(":END:")
        {
            continue;
        }
        if let Some(b) = parse_ballot(trimmed) {
            match ballots
                .iter_mut()
                .find(|x| x.agent == b.agent && x.rev == b.rev)
            {
                Some(existing) => *existing = b,
                None => ballots.push(b),
            }
        }
    }
    ballots
}

fn drawer_name_is(drawer: &str, name: &str) -> bool {
    drawer
        .lines()
        .next()
        .map(str::trim)
        .and_then(|first| first.strip_prefix(':'))
        .and_then(|rest| rest.strip_suffix(':'))
        .is_some_and(|n| n.eq_ignore_ascii_case(name))
}

fn peel_stored_rev(line: &str) -> (&str, Option<String>) {
    let Some(rest) = line.strip_prefix("[rev=") else {
        return (line, None);
    };
    let Some((token, tail)) = rest.split_once("] ") else {
        return (line, None);
    };
    if token.is_empty() || token.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return (line, None);
    }
    (tail, Some(token.to_string()))
}

/// `[date] agent: choice used=X confidence=P` (or `[rev=TOKEN] ...`), the first `": "` ending the
/// agent.
fn parse_ballot(line: &str) -> Option<vissue_core::ops::Ballot> {
    let (line, rev) = peel_stored_rev(line);
    let (stamp, rest) = line.strip_prefix('[')?.split_once("] ")?;
    let (agent, choice) = rest.split_once(": ")?;
    let agent = agent.trim();
    let choice = choice.trim();
    if agent.is_empty() || choice.is_empty() {
        return None;
    }
    let (choice, used, confidence) = split_ballot_tail(choice);
    if choice.is_empty() {
        return None;
    }
    Some(vissue_core::ops::Ballot {
        agent: agent.to_string(),
        choice: choice.to_string(),
        stamp: format!("[{stamp}]"),
        used,
        confidence,
        rev,
    })
}

fn split_ballot_tail(choice: &str) -> (&str, Option<String>, Option<String>) {
    if let Some((choice, tail)) = choice.split_once(" used=") {
        let (used, confidence) = match tail.split_once(" confidence=") {
            Some((used, confidence)) => (used, Some(confidence.to_string())),
            None => (tail, None),
        };
        let used = (!used.is_empty()).then(|| used.to_string());
        return (choice.trim(), used, confidence);
    }
    if let Some((choice, confidence)) = choice.split_once(" confidence=") {
        return (choice.trim(), None, Some(confidence.to_string()));
    }
    (choice, None, None)
}

/// The ballots on `id` in `layout`, from the id's own project, or `None`
/// when that project does not hold it.
#[must_use]
pub fn ballots_in(layout: &Layout, id: &str) -> Option<Vec<vissue_core::ops::Ballot>> {
    in_layout(layout, id.trim()).map(|spot| heading_ballots(&spot.rec().heading))
}

/// Direct children of `id` in the layout `find(id)` reaches, sorted the
/// same way `vissue children` sorts them. Falls back to the issue's own
/// project when a sibling project file fails to parse.
#[must_use]
pub fn children(id: &str) -> Option<Vec<vissue_core::views::WalkHit>> {
    let spot = find(id)?;
    let real = spot.rec().heading.id.clone();
    if let Ok(recs) = vissue_core::catalog::load_recs(&spot.layout) {
        if let Ok(rows) = vissue_core::catalog::children_from(&recs, &real) {
            return Some(rows);
        }
    }
    vissue_core::catalog::children_from(&spot.recs, &real).ok()
}

/// Whole trackers this process parsed, by layout, with the signature of the
/// project whose issue asked. A child may live in another project of the
/// same tracker, so `children` reads them all; one parse answers every
/// `children` question while the asking project keeps its files.
static TRACKERS: IssueCache = Mutex::new(BTreeMap::new());

fn tracker_recs(spot: &Spot) -> Option<Arc<Vec<IssueRec>>> {
    let key = (
        spot.layout.root().to_path_buf(),
        spot.layout.prefix().to_string(),
    );
    let sig = signature(&spot.layout.project_issues_path(&spot.rec().project))?;
    {
        let held = TRACKERS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((seen, recs)) = held.get(&key) {
            if *seen == sig {
                return Some(Arc::clone(recs));
            }
        }
    }
    let recs = Arc::new(vissue_core::catalog::load_recs(&spot.layout).ok()?);
    TRACKERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(key, (sig, Arc::clone(&recs)));
    Some(recs)
}

/// Whether the `vissue` on `PATH` is a compiled executable. Only the
/// tracker's own binary reads the files the way this process does; a
/// script by that name (a wrapper, or a stand-in in a test) answers
/// however it was written to, so it is asked.
pub(crate) fn tracker_is_executable() -> bool {
    use std::io::Read as _;
    let Ok(path) = which::which("vissue") else {
        return false;
    };
    let mut magic = [0u8; 4];
    if std::fs::File::open(&path)
        .and_then(|mut f| f.read_exact(&mut magic))
        .is_err()
    {
        return false;
    }
    matches!(
        magic,
        [0x7f, b'E', b'L', b'F']
            | [0xcf, 0xfa, 0xed, 0xfe]
            | [0xce, 0xfa, 0xed, 0xfe]
            | [0xca, 0xfe, 0xba, 0xbe]
            | [b'M', b'Z', _, _]
    )
}

/// What `vissue vote ID --json` and `vissue children ID --json` print,
/// answered in this process from the layout [`find`] reaches `ID` in. A
/// gate and a consensus ask these about many issues, and each `vissue`
/// process pays its own start and its own walk. `None` for any other
/// command line, for an id [`find`] does not reach, and when the `vissue`
/// on `PATH` is a script rather than the tracker's executable; the caller
/// then asks that `vissue`.
#[must_use]
pub fn answer(args: &[&str]) -> Option<String> {
    let [verb, id, "--json"] = args else {
        return None;
    };
    if !matches!(*verb, "vote" | "children") || !tracker_is_executable() {
        return None;
    }
    match *verb {
        "vote" => {
            let spot = find(id)?;
            let rows: Vec<Value> = heading_ballots(&spot.rec().heading)
                .iter()
                .map(|b| {
                    serde_json::json!({
                        "agent": b.agent,
                        "choice": b.choice,
                        "stamp": b.stamp,
                        "used": b.used,
                        "confidence": b.confidence,
                    })
                })
                .collect();
            Some(Value::Array(rows).to_string())
        }
        "children" => {
            let spot = find(id)?;
            let real = spot.rec().heading.id.clone();
            let recs = tracker_recs(&spot)?;
            let rows = vissue_core::catalog::children_from(&recs, &real).ok()?;
            let mut out = serde_json::to_string_pretty(&rows).ok()?;
            out.push('\n');
            Some(out)
        }
        _ => None,
    }
}

/// Whether `args` is a kept read's command line, whatever the issue.
#[must_use]
pub fn is_kept_read(args: &[&str]) -> bool {
    matches!(args, [verb, _, "--json"] if KEPT_READS.contains(verb))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOARD: &str = "#+TODO: TODO STARTED | DONE CANCELLED\n\n\
* STARTED [#A] Parent :task:\n\
:PROPERTIES:\n\
:ID:         demo-aaaa\n\
:CLAIMED_BY: inky@box\n\
:END:\n\
:VOTES:\n\
[2026-10-30 Fri 09:00] inky@box: land used=none confidence=0.9\n\
:END:\n\
Body.\n\n\
* TODO [#C] Child :task:\n\
:PROPERTIES:\n\
:ID:         demo-bbbb\n\
:PARENT:     demo-aaaa\n\
:END:\n";

    fn layout_with_board(dir: &std::path::Path) -> Layout {
        std::fs::create_dir_all(dir.join("Issues/demo")).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(dir.join("Issues/demo/issues.org"), BOARD).unwrap();
        Layout::new(dir, "Issues")
    }

    #[test]
    fn the_project_is_the_text_before_the_last_dash() {
        let _env_read = crate::test_env_read_lock();
        assert_eq!(project_of("ebstack-vdjv"), Some("ebstack"));
        assert_eq!(project_of("example-project-w3bv"), Some("example-project"));
        assert_eq!(
            project_of("example/code-quality-ffzl"),
            Some("example/code-quality")
        );
        assert_eq!(project_of("nodash"), None);
        assert_eq!(project_of("trailing-"), None);
    }

    /// A ticket filed as project `Software/hle-mm` landed one directory
    /// too deep, with a slash in the id. Both that id and the id with the
    /// leading segment removed name the same heading.
    #[test]
    fn a_nested_project_path_is_found_by_both_ids() {
        let _env_read = crate::test_env_read_lock();
        let tmp = tempfile::tempdir().unwrap();
        let board = tmp.path().join("Software/Software/hle-mm");
        std::fs::create_dir_all(&board).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            board.join("issues.org"),
            "\
#+TITLE: hle-mm
#+VISSUE: 1
#+CATEGORY: hle-mm
#+TODO: TODO STARTED | DONE CANCELLED

* TODO [#A] Nested mill
:PROPERTIES:
:ID:         Software/hle-mm-yled
:END:
",
        )
        .unwrap();
        let layout = Layout::new(tmp.path(), "Software");
        for asked in ["Software/hle-mm-yled", "hle-mm-yled"] {
            let spot = in_layout(&layout, asked).unwrap_or_else(|| panic!("found {asked}"));
            assert_eq!(spot.rec().heading.id, "Software/hle-mm-yled");
            assert_eq!(spot.card().unwrap()["title"], "Nested mill");
        }
        assert!(in_layout(&layout, "Software-yled").is_none());
        assert!(in_layout(&layout, "hle-mm-zzzz").is_none());
    }

    #[test]
    fn the_card_matches_the_tracker_crate() {
        let _env_read = crate::test_env_read_lock();
        let tmp = tempfile::tempdir().unwrap();
        let layout = layout_with_board(tmp.path());
        for id in ["demo-aaaa", "demo-bbbb"] {
            let spot = in_layout(&layout, id).expect("found");
            let full = vissue_core::agent::show_json(&layout, id).unwrap();
            assert_eq!(spot.card().unwrap(), full);
            assert_eq!(spot.rec().heading.id, id);
        }
        assert!(in_layout(&layout, "demo-zzzz").is_none());
        assert!(in_layout(&layout, "other-aaaa").is_none());
    }

    /// A project beside the one asked about is not read: a walk over every
    /// project fails on a file that does not parse, a read of the issue's
    /// own project does not.
    #[test]
    fn a_lookup_reads_one_project_only() {
        let _env_read = crate::test_env_read_lock();
        let tmp = tempfile::tempdir().unwrap();
        let layout = layout_with_board(tmp.path());
        std::fs::create_dir_all(tmp.path().join("Issues/broken")).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            tmp.path().join("Issues/broken/issues.org"),
            "* TODO no id here\n:PROPERTIES:\n:END:\n",
        )
        .unwrap();
        assert!(vissue_core::agent::show_json(&layout, "demo-aaaa").is_err());
        let spot = in_layout(&layout, "demo-aaaa").expect("found");
        assert_eq!(spot.card().unwrap()["id"], "demo-aaaa");
    }

    /// A parse is reused while the file is unchanged and read again once
    /// it changes, so a write between two reads is seen.
    #[test]
    fn a_kept_parse_follows_the_file() {
        let _env_read = crate::test_env_read_lock();
        let tmp = tempfile::tempdir().unwrap();
        let layout = layout_with_board(tmp.path());
        let first = in_layout(&layout, "demo-bbbb").expect("found");
        assert_eq!(first.card().unwrap()["state"], "TODO");
        let again = in_layout(&layout, "demo-bbbb").expect("found");
        assert!(Arc::ptr_eq(&first.recs, &again.recs), "the parse is kept");
        // A longer heading changes the length even inside one clock tick.
        let moved = BOARD.replace("* TODO [#C] Child", "* STARTED [#C] Child");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(tmp.path().join("Issues/demo/issues.org"), moved).unwrap();
        let after = in_layout(&layout, "demo-bbbb").expect("found");
        assert_eq!(after.card().unwrap()["state"], "STARTED");
    }

    /// A kept read answers only while the project's files keep their
    /// signature, and any other tracker command drops every kept read.
    #[test]
    fn a_kept_read_lasts_while_the_files_do() {
        let _env_read = crate::test_env_read_lock();
        let tmp = tempfile::tempdir().unwrap();
        let layout = layout_with_board(tmp.path());
        let file = layout.project_issues_path("demo");
        let before = signature(&file).unwrap();
        let key = vec![
            "vote".to_string(),
            "demo-aaaa".to_string(),
            "--json".to_string(),
            tmp.path().display().to_string(),
        ];
        keep_read(key.clone(), before.clone(), "[]");
        assert_eq!(kept_read(&key, &before).as_deref(), Some("[]"));
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&file, format!("{BOARD}\n")).unwrap();
        let after = signature(&file).unwrap();
        assert_ne!(before, after, "a longer file has another signature");
        assert!(kept_read(&key, &after).is_none());
        assert!(is_kept_read(&["children", "demo-aaaa", "--json"]));
        assert!(!is_kept_read(&["vote", "demo-aaaa", "--for", "x"]));
        keep_read(key.clone(), after.clone(), "[]");
        forget_reads();
        assert!(kept_read(&key, &after).is_none());
    }

    #[test]
    fn only_a_verb_on_an_issue_is_pointed_at_a_layout() {
        let _env_read = crate::test_env_read_lock();
        assert!(route_env(&["q", "-p", "demo", "title"]).is_empty());
        assert!(route_env(&["vote", "--json"]).is_empty());
        assert!(route_env(&["create", "demo-aaaa"]).is_empty());
        assert!(route_env(&["vote"]).is_empty());
    }

    /// The drawer is read as the tracker crate reads it: a recast agent's
    /// last line wins, the `used` and `confidence` tails split off, a
    /// line that is not a ballot is left out, and a heading with no
    /// drawer has no ballots.
    #[test]
    fn ballots_match_the_tracker_crate() {
        let _env_read = crate::test_env_read_lock();
        let tmp = tempfile::tempdir().unwrap();
        let board = BOARD.replace(
            "[2026-10-30 Fri 09:00] inky@box: land used=none confidence=0.9\n",
            "[2026-10-30 Fri 09:00] inky@box: land used=none confidence=0.9\n\
             [2026-10-30 Fri 09:01] pinky: hold: with a colon\n\
             not a ballot line\n\
             [2026-10-30 Fri 09:02] clyde: ship confidence=0.4\n\
             [2026-10-30 Fri 09:03] blinky: wait used=dd-1,dd-2\n\
             [2026-10-30 Fri 09:04] pinky: land used=\n",
        );
        std::fs::create_dir_all(tmp.path().join("Issues/demo")).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(tmp.path().join("Issues/demo/issues.org"), board).unwrap();
        let layout = Layout::new(tmp.path(), "Issues");
        for id in ["demo-aaaa", "demo-bbbb"] {
            let ours = ballots_in(&layout, id).expect("found");
            let theirs = vissue_core::ops::ballots(&layout, id).unwrap();
            assert_eq!(ours, theirs, "{id}");
        }
        assert_eq!(ballots_in(&layout, "demo-aaaa").unwrap().len(), 4);
        assert!(ballots_in(&layout, "demo-zzzz").is_none());
    }

    /// `children` reads the whole tracker: a child filed in another project
    /// of the same layout is listed, as the tracker lists it.
    #[test]
    fn children_match_the_tracker_crate() {
        let _env_read = crate::test_env_read_lock();
        let tmp = tempfile::tempdir().unwrap();
        let layout = layout_with_board(tmp.path());
        std::fs::create_dir_all(tmp.path().join("Issues/other")).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            tmp.path().join("Issues/other/issues.org"),
            "#+TODO: TODO STARTED | DONE CANCELLED\n\n\
             * TODO [#A] Far child :task:\n\
             :PROPERTIES:\n\
             :ID:         other-cccc\n\
             :PARENT:     demo-aaaa\n\
             :END:\n",
        )
        .unwrap();
        let spot = in_layout(&layout, "demo-aaaa").expect("found");
        let recs = tracker_recs(&spot).expect("parsed");
        let ours = vissue_core::catalog::children_from(&recs, "demo-aaaa").unwrap();
        let all = vissue_core::catalog::load_recs(&layout).unwrap();
        let theirs = vissue_core::catalog::CatalogService::from_recs(&all)
            .children("demo-aaaa")
            .unwrap();
        assert_eq!(ours, theirs);
        let ids: Vec<&str> = ours.iter().map(|h| h.id.as_str()).collect();
        assert_eq!(ids, ["other-cccc", "demo-bbbb"]);
        let again = tracker_recs(&spot).expect("parsed");
        assert!(Arc::ptr_eq(&recs, &again), "the parse is kept");
        // A write to the asking project is seen by the next read.
        let moved = BOARD.replace("* TODO [#C] Child", "* STARTED [#C] Child");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(tmp.path().join("Issues/demo/issues.org"), moved).unwrap();
        let spot = in_layout(&layout, "demo-aaaa").expect("found");
        let after = tracker_recs(&spot).expect("parsed");
        assert!(
            !Arc::ptr_eq(&recs, &after),
            "a changed project is read again"
        );
        let kids = vissue_core::catalog::children_from(&after, "demo-aaaa").unwrap();
        assert_eq!(kids[1].state, "STARTED");
    }

    /// A packet `VISSUE_ROOT` does not hold the ticket. With routing on, the
    /// configured tracker answers. `VISSUE_NO_ROUTE=1` stops that fallback.
    /// `0` and `false` are off, the same way vissue's router reads the variable.
    #[test]
    fn no_route_does_not_fall_back_to_the_configured_tracker() {
        let _env_read = crate::test_env_read_lock();
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let tracker = dir.path().join("tracker");
        let packet = dir.path().join("packet");
        let tasks = tracker.join("Software/tasks");
        std::fs::create_dir_all(&tasks).unwrap();
        std::fs::create_dir_all(packet.join("Packet")).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        {
            std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
            std::fs::write(
                tasks.join("issues.org"),
                "#+TODO: TODO | DONE\n\n\
* TODO [#C] Routed\n\
:PROPERTIES:\n\
:ID:         tasks-nr01\n\
:END:\n",
            )
            .unwrap();
            std::fs::write(packet.join("vissue.toml"), "prefix = \"Packet\"\n").unwrap();
        }
        let cfg = dir.path().join("config.toml");
        let tracker_s = tracker.display().to_string();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&cfg, format!("root = \"{tracker_s}\"\n")).unwrap();
        let packet_s = packet.display().to_string();
        let cfg_s = cfg.display().to_string();
        let set = |key: &str, value: &str| {
            crate::with_env_mutation(|| unsafe { std::env::set_var(key, value) });
        };
        set("VISSUE_ROOT", &packet_s);
        set("ISSUE_ROOT", &packet_s);
        set("VISSUE_CONFIG", &cfg_s);
        set("VISSUE_PREFIX", "Packet");
        set("LJOS_IN_REPO", "");
        set("VISSUE_IN_REPO", "");
        set("VISSUE_NO_ROUTE", "");
        let spot = find("tasks-nr01").expect("configured tracker");
        assert_eq!(spot.layout.root(), tracker.as_path());
        assert_eq!(spot.layout.prefix(), "Software");
        for off in ["0", "false", "FALSE"] {
            set("VISSUE_NO_ROUTE", off);
            let spot = find("tasks-nr01").expect(off);
            assert_eq!(spot.layout.root(), tracker.as_path(), "{off}");
        }
        set("VISSUE_NO_ROUTE", "1");
        assert!(
            find("tasks-nr01").is_none(),
            "VISSUE_NO_ROUTE=1 still fell back to the configured tracker"
        );
    }

    /// `LJOS_IN_REPO=1` and `VISSUE_IN_REPO=1` keep a miss in the checkout's
    /// tracker from falling through to the configured tracker. `0` does not.
    #[test]
    fn in_repo_does_not_fall_back_to_the_configured_tracker() {
        let _env_read = crate::test_env_read_lock();
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        let tracker = dir.path().join("tracker");
        let tickets = repo.join(".ljos/tickets");
        let tasks = tracker.join("Software/tasks");
        std::fs::create_dir_all(tickets.join("Software")).unwrap();
        std::fs::create_dir_all(&tasks).unwrap();
        // A `.git` stops the in-repo walk from leaving this fixture.
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        {
            std::fs::write(tickets.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
            std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
            std::fs::write(
                tasks.join("issues.org"),
                "#+TODO: TODO | DONE\n\n\
* TODO [#C] Held outside the checkout\n\
:PROPERTIES:\n\
:ID:         tasks-ir01\n\
:END:\n",
            )
            .unwrap();
        }
        let cfg = dir.path().join("config.toml");
        let tracker_s = tracker.display().to_string();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&cfg, format!("root = \"{tracker_s}\"\n")).unwrap();
        let back = crate::process_cwd().unwrap();
        std::env::set_current_dir(&repo).unwrap();
        struct Back(std::path::PathBuf);
        impl Drop for Back {
            fn drop(&mut self) {
                let _ = std::env::set_current_dir(&self.0);
            }
        }
        let _back = Back(back);
        let cfg_s = cfg.display().to_string();
        let set = |key: &str, value: &str| {
            crate::with_env_mutation(|| unsafe { std::env::set_var(key, value) });
        };
        set("VISSUE_ROOT", "");
        set("ISSUE_ROOT", "");
        set("VISSUE_PREFIX", "");
        set("VISSUE_CONFIG", &cfg_s);
        set("VISSUE_NO_ROUTE", "");
        set("LJOS_IN_REPO", "");
        set("VISSUE_IN_REPO", "");
        let spot = find("tasks-ir01").expect("configured tracker");
        assert_eq!(spot.layout.root(), tracker.as_path());
        for (key, off) in [("LJOS_IN_REPO", "0"), ("VISSUE_IN_REPO", "0")] {
            set("LJOS_IN_REPO", "");
            set("VISSUE_IN_REPO", "");
            set(key, off);
            let spot = find("tasks-ir01").expect(off);
            assert_eq!(spot.layout.root(), tracker.as_path(), "{key}={off}");
        }
        set("VISSUE_IN_REPO", "");
        set("LJOS_IN_REPO", "1");
        assert!(
            find("tasks-ir01").is_none(),
            "LJOS_IN_REPO=1 still fell back to the configured tracker"
        );
        set("LJOS_IN_REPO", "");
        set("VISSUE_IN_REPO", "1");
        assert!(
            find("tasks-ir01").is_none(),
            "VISSUE_IN_REPO=1 still fell back to the configured tracker"
        );
    }

    /// A project that has already been split is read from its per-issue
    /// packets. A scoped review heading that still lives only on
    /// `<prefix>/<project>/issues.org` was invisible, so a ballot could not
    /// be registered and a show said the issue was not found. The heading's
    /// parent and parent-identity property stay on the board and on the
    /// packet the ballot is written to.
    #[test]
    fn a_scoped_review_ballot_keeps_parent_identity_on_an_explicit_prefix() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("tracker");
        let prefix = "Reviews";
        let project = "scoped";
        let parent_id = "scoped-parent";
        let id = "scoped-ab12";
        let marker = "reviewer-parent";
        let board_dir = root.join(prefix).join(project);
        std::fs::create_dir_all(&board_dir).unwrap();
        let seed = format!(
            "\
#+TITLE: scoped
#+VISSUE: 1
#+PARENT_IDENTITY: {marker}
#+TODO: TODO STARTED | DONE CANCELLED

* TODO [#C] Parent seat
:PROPERTIES:
:ID:         {parent_id}
:PARENT_IDENTITY: {marker}
:END:
"
        );
        let board_path = board_dir.join("issues.org");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&board_path, &seed).unwrap();
        let layout = Layout::new(&root, prefix);
        vissue_core::ledger::migrate(&layout, false).expect("split the seed board");
        let review = format!(
            "\n* TODO [#C] Scoped review\n:PROPERTIES:\n:ID:         {id}\n:PARENT:     {parent_id}\n:PARENT_IDENTITY: {marker}\n:END:\nThe parent identity stays on this heading.\n"
        );
        let mut board = std::fs::read_to_string(&board_path).unwrap();
        board.push_str(&review);
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&board_path, &board).unwrap();
        struct EnvBack {
            saved: Vec<(&'static str, Option<std::ffi::OsString>)>,
        }
        impl EnvBack {
            fn capture(keys: &[&'static str]) -> Self {
                Self {
                    saved: keys
                        .iter()
                        .map(|key| (*key, std::env::var_os(key)))
                        .collect(),
                }
            }
        }
        impl Drop for EnvBack {
            fn drop(&mut self) {
                for (key, value) in &mut self.saved {
                    unsafe {
                        match value.take() {
                            Some(value) => std::env::set_var(*key, value),
                            None => std::env::remove_var(*key),
                        }
                    }
                }
            }
        }
        let _back = EnvBack::capture(&[
            "VISSUE_ROOT",
            "ISSUE_ROOT",
            "VISSUE_PREFIX",
            "VISSUE_NO_ROUTE",
            "VISSUE_CONFIG",
            "HOME",
            "XDG_DATA_HOME",
        ]);
        unsafe {
            std::env::set_var("VISSUE_ROOT", &root);
            std::env::set_var("ISSUE_ROOT", &root);
            std::env::set_var("VISSUE_PREFIX", prefix);
            std::env::set_var("VISSUE_NO_ROUTE", "1");
            std::env::remove_var("VISSUE_CONFIG");
            std::env::set_var("HOME", tmp.path().join("home"));
            std::env::set_var("XDG_DATA_HOME", tmp.path().join("share"));
        }

        let spot =
            find(id).unwrap_or_else(|| panic!("{id} is not on {prefix}/{project}/issues.org"));
        assert_eq!(spot.rec().heading.id, id);
        assert_eq!(
            vissue_core::props::get(&spot.rec().heading.properties, "PARENT"),
            Some(parent_id)
        );
        assert_eq!(
            vissue_core::props::get(&spot.rec().heading.properties, "PARENT_IDENTITY"),
            Some(marker)
        );
        let routed = route_env(&["vote", id, "--for", "pass", "--used", "none"]);
        let value = |key: &str| {
            routed
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(value("VISSUE_PREFIX"), Some(prefix));
        assert_eq!(
            value("VISSUE_ROOT").map(std::path::Path::new),
            Some(root.as_path())
        );
        assert_eq!(
            value("ISSUE_ROOT").map(std::path::Path::new),
            Some(root.as_path())
        );
        let resolved = Layout::resolve(None, None).unwrap();
        vissue_core::ops::vote_with(
            &resolved,
            id,
            Some("pass"),
            "reviewer",
            Some("none"),
            None,
            None,
        )
        .unwrap_or_else(|err| panic!("ballot was not registered: {err}"));
        let ballots = vissue_core::ops::ballots(&resolved, id).unwrap();
        assert_eq!(ballots.len(), 1);
        assert_eq!(ballots[0].agent, "reviewer");
        assert_eq!(ballots[0].choice, "pass");
        let board_after = std::fs::read_to_string(&board_path).unwrap();
        assert!(
            board_after.contains(":PARENT:"),
            "parent marker cleared from the board:\n{board_after}"
        );
        assert!(board_after.contains(parent_id), "{board_after}");
        assert!(
            board_after.contains(":PARENT_IDENTITY:"),
            "parent identity cleared from the board:\n{board_after}"
        );
        assert!(board_after.contains(marker), "{board_after}");
        let packet = board_dir.join("issues").join(format!("{id}.org"));
        let packet_text = std::fs::read_to_string(&packet)
            .unwrap_or_else(|err| panic!("packet for {id} was not published: {err}"));
        assert!(packet_text.contains(parent_id), "{packet_text}");
        assert!(
            packet_text.contains("PARENT_IDENTITY:"),
            "parent identity was not copied onto the packet:\n{packet_text}"
        );
        assert!(packet_text.contains(marker), "{packet_text}");
        assert!(packet_text.contains("reviewer: pass"), "{packet_text}");
    }
}
