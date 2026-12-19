//! The tracker's `vissue.toml` seat list, and standing operator grants recorded there.
//!
//! `ljos seat add` writes a seat into that list. `ljos seat grant` records
//! the owner's quoted yes for standing operator grants (such as `push=own` or
//! `push=ID[,ID...]`). Legacy `close=` rows remain parseable so existing
//! tracker configs keep loading, while ticket close is gated by evidence and
//! consensus rather than an owner grant. A grant written into the file by hand
//! does not count: the commit named in the row has to be the one this command
//! made, and the quote, the time and the recording seat have to match that
//! commit.

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use crate::PathCommit;

/// What `vissue.toml` says about who may write.
pub(crate) enum SeatList {
    /// No tracker, or a tracker whose file names no `seats` key.
    Absent,
    /// The file names a list. It may be empty.
    Listed {
        seats: std::collections::BTreeSet<String>,
    },
    /// The file is there and does not read.
    Broken { why: String },
}

/// The roster [`crate::registered_seat`] checks.
pub(crate) fn seat_list() -> SeatList {
    let Some(path) = config_path() else {
        return SeatList::Absent;
    };
    match read_list(&path) {
        Ok(None) => SeatList::Absent,
        Ok(Some(seats)) => SeatList::Listed { seats },
        Err(why) => SeatList::Broken { why },
    }
}

/// Add `name` to the tracker's seat list and commit that row when the
/// tracker is a git checkout.
///
/// # Errors
///
/// `name` is not a seat, `vissue.toml` does not read, or the tracker file
/// cannot be written.
pub fn add(name: &str) -> Result<String> {
    let slug = seat_slug_of(name).context("seat add")?;
    crate::validate_explicit_cli_seat().context("seat add")?;
    crate::tracker_place::aim_tracker().map_err(anyhow::Error::msg)?;
    refuse_guessed_tracker()?;
    let caller = crate::resolve_seat();
    let caller_slug = crate::canonical_seat_name(&caller.seat);
    let path = config_path().context("seat add: no tracker; set VISSUE_ROOT")?;
    let root = path.parent().unwrap_or(Path::new("."));
    let _held = crate::tracker_commit_lock(root);
    let listed = match seat_list() {
        SeatList::Listed { seats } => seats,
        SeatList::Absent => std::collections::BTreeSet::new(),
        SeatList::Broken { why } => bail!("seat add: {why}"),
    };
    // Any valid seat may add a name. An empty list also records the caller,
    // so the first add of another name does not leave that seat unlisted.
    let prior = std::fs::read(&path).ok();
    let mut doc = load_doc(&path).context("seat add")?;
    let fresh = insert_seat(&mut doc, &slug);
    // Bootstrapping a roster from an empty `[seats]` table must not lock out
    // the calling seat that ran `ljos seat add <other>`.
    let bootstrapped_caller =
        if listed.is_empty() && caller_slug != slug && seat_slug_of(&caller_slug).is_ok() {
            insert_seat(&mut doc, &caller_slug)
        } else {
            false
        };
    write_doc(&path, &doc).context("seat add")?;
    if let Err(why) = commit_if_repo_under_lock(root, &commit_subject("add", &slug)) {
        rollback_vissue_toml(root, &path, prior.as_deref());
        bail!("seat add: {why}");
    }
    let said = if fresh && bootstrapped_caller {
        format!(
            "added {slug} (and calling seat {caller_slug}) to {}\n",
            path.display()
        )
    } else if fresh {
        format!("added {slug} to {}\n", path.display())
    } else {
        format!("{slug} is already in {}\n", path.display())
    };
    Ok(said)
}

/// Which standing operator grant a `vissue.toml` seat row records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrantKind {
    Close,
    Push,
}

impl GrantKind {
    fn label(self) -> &'static str {
        match self {
            Self::Close => "close",
            Self::Push => "push",
        }
    }

    fn value_key(self) -> &'static str {
        match self {
            Self::Close => "close",
            Self::Push => "push",
        }
    }

    fn quote_key(self) -> &'static str {
        match self {
            Self::Close => "quote",
            Self::Push => "push_quote",
        }
    }

    fn at_key(self) -> &'static str {
        match self {
            Self::Close => "at",
            Self::Push => "push_at",
        }
    }

    fn via_key(self) -> &'static str {
        match self {
            Self::Close => "via",
            Self::Push => "push_via",
        }
    }

    fn commit_key(self) -> &'static str {
        match self {
            Self::Close => "commit",
            Self::Push => "push_commit",
        }
    }
}

/// Record a close or push grant for `seat`.
///
/// `spec` is `close=own`, `close=ID[,ID...]`, `close+=ID[,ID...]`, `push=own`,
/// `push=ID[,ID...]`, or `push+=ID[,ID...]`. `ids_file`, when set, lists more
/// ids, one per line. `quote` is the owner's words, `at` is when they were
/// said, and `via` is the seat writing them down. `via` is this process. For a
/// named list, `via` may be `seat`. For `own` (alone or combined with named
/// ids), `via` is a different seat.
///
/// # Errors
///
/// The arguments do not name a valid grant, this seat grants itself `own`, the
/// tracker is not a git checkout, coverage of open tickets would be dropped
/// without `--add`/`+=`, or the file cannot be written or committed.
pub fn grant(
    seat: &str,
    spec: &str,
    quote: &str,
    at: &str,
    via: &str,
    ids_file: Option<&Path>,
) -> Result<String> {
    grant_with_options(seat, spec, quote, at, via, ids_file, false)
}

/// [`grant`], with `add` merging new ticket ids into any still-open ids (and
/// `own` when `via != seat`) from the seat's current honored grant of the same
/// kind.
///
/// # Errors
///
/// Same error conditions as [`grant`].
pub fn grant_with_options(
    seat: &str,
    spec: &str,
    quote: &str,
    at: &str,
    via: &str,
    ids_file: Option<&Path>,
    add: bool,
) -> Result<String> {
    let parsed = parse_grant_spec(spec, ids_file, add)?;
    let kind = parsed.kind;
    let kind_name = kind.label();
    let quote = quote.trim();
    if quote.is_empty() {
        return Err(crate::policy_label::labelled(
            "grant-unverified",
            "seat grant: pass the owner's words with --quote. Nothing was written",
        ));
    }
    if chrono::DateTime::parse_from_rfc3339(at.trim()).is_err() {
        return Err(crate::policy_label::labelled(
            "grant-unverified",
            format!("seat grant: --at {at:?} is not RFC 3339. Nothing was written"),
        ));
    }
    let target = seat_slug_of(seat).context("seat grant")?;
    let via = seat_slug_of(via).context("seat grant")?;
    let caller = crate::write_seat("seat grant")?;
    let caller_slug = crate::canonical_seat_name(&caller.seat);
    let check_self_own = |val: &str| -> Result<()> {
        if includes_own(val) && (via == target || caller_slug == target) {
            let detail = if caller_slug == target {
                format!(
                    "seat grant: a seat cannot grant itself `{kind_name}=own`, so name the tickets with \
                     `ljos seat grant {target} {kind_name}=ID[,ID...] --quote TEXT --at TIME --via {target}`. \
                     Nothing was written"
                )
            } else {
                format!(
                    "seat grant: `--via` names {target}, and a `{kind_name}=own` grant is recorded by another seat, so run \
                     `ljos seat grant {target} {kind_name}=own --quote TEXT --at TIME --via {caller_slug}`. \
                     Nothing was written"
                )
            };
            return Err(crate::policy_label::labelled("grant-unverified", detail));
        }
        Ok(())
    };
    check_self_own(&parsed.value)?;
    if caller_slug != via {
        bail!("seat grant: --via names {via}, and this seat is {caller_slug}. Nothing was written");
    }
    refuse_guessed_tracker()?;
    let path = config_path().context("seat grant: no tracker; set VISSUE_ROOT")?;
    let root = path.parent().unwrap_or(Path::new("."));
    if !is_repo(root) {
        bail!(
            "seat grant: the tracker is not a git checkout, so the grant has no commit. Nothing was written"
        );
    }
    // Hold one tracker commit lock across additive merge and both grant commits
    // so concurrent additive grants serialize cleanly without lost updates.
    let _held = crate::tracker_commit_lock(root);
    let mut value = parsed.value;
    if parsed.additive {
        value = merge_additive_grant(kind, &target, &value, &via, &caller_slug)?;
    }
    check_self_own(&value)?;
    let mut doc = load_doc(&path).context("seat grant")?;
    if !seat_known(&doc, &target) {
        bail!(
            "seat grant: no seat named {target} in {}. Add it with `ljos seat add {target}`. Nothing was written",
            path.display()
        );
    }
    if !parsed.additive {
        refuse_dropped_coverage(kind, &target, &value, &via)?;
    }
    let verb = match (kind, value == "own") {
        (GrantKind::Close, true) => "grant close own",
        (GrantKind::Close, false) => "grant close named",
        (GrantKind::Push, true) => "grant push own",
        (GrantKind::Push, false) => "grant push named",
    };
    let before_first = std::fs::read(&path).ok();
    set_grant_of(
        &mut doc,
        kind,
        &target,
        &value,
        quote,
        at.trim(),
        &via,
        None,
    );
    write_doc(&path, &doc).context("seat grant")?;
    if let Err(err) = commit_vissue_toml_strict(root, &commit_subject(verb, &target)) {
        rollback_vissue_toml(root, &path, before_first.as_deref());
        return Err(err);
    }
    let sha = match head_sha(root).context("seat grant") {
        Ok(sha) => sha,
        Err(err) => {
            rollback_vissue_toml(root, &path, before_first.as_deref());
            return Err(err);
        }
    };
    // Verify the committed vissue.toml actually carries this grant before
    // stamping `commit = sha`; a deferred commit must never pin a stale HEAD.
    let committed = toml_at(root, &sha)
        .ok()
        .and_then(|text| toml::from_str::<toml::Value>(&text).ok())
        .and_then(|d| grant_row_of(&d, kind, &target))
        .is_some_and(|row| {
            row.value == value && row.quote == quote && row.at == at.trim() && row.via == via
        });
    if !committed {
        rollback_vissue_toml(root, &path, before_first.as_deref());
        bail!(
            "seat grant: commit {sha} did not record the grant in {}; retry once git is idle",
            path.display()
        );
    }
    let before_second = std::fs::read(&path).ok();
    set_grant_of(
        &mut doc,
        kind,
        &target,
        &value,
        quote,
        at.trim(),
        &via,
        Some(&sha),
    );
    write_doc(&path, &doc).context("seat grant")?;
    if let Err(err) = commit_vissue_toml_strict(root, "seat: record grant commit") {
        rollback_vissue_toml(root, &path, before_second.as_deref());
        return Err(err);
    }
    if value == "own" {
        Ok(format!(
            "granted {target} {kind_name} of its own tickets, commit {sha}, recorded by {via}\n"
        ))
    } else {
        Ok(format!(
            "granted {target} {kind_name} of {value}, commit {sha}, recorded by {via}\n"
        ))
    }
}

/// Merge new grant coverage into the seat's existing honored grant of `kind`
/// when `--add` or `+=` is used, retaining any still-open ids (and `own` when
/// `via != target`).
fn merge_additive_grant(
    kind: GrantKind,
    target: &str,
    incoming: &str,
    via: &str,
    caller_slug: &str,
) -> Result<String> {
    let Some(old) = honored_grant_of(target, kind) else {
        return Ok(incoming.to_string());
    };
    let kind_name = kind.label();
    let old_has_own = includes_own(&old.value);
    let new_has_own = includes_own(incoming);
    if old_has_own && !new_has_own && (via == target || caller_slug == target) {
        let old_via = old.via;
        let named = english_ids(&named_ids(incoming));
        return Err(crate::policy_label::labelled(
            "grant-unverified",
            format!(
                "seat grant: {target} has `{kind_name}=own` recorded by {old_via}, and a seat cannot record `own` for itself; have another seat run `ljos seat grant {target} {kind_name}+={incoming} --quote TEXT --at TIME --via OTHER` to add {named}. Nothing was written"
            ),
        ));
    }
    let keep_own = old_has_own || new_has_own;
    let mut ids: Vec<String> = Vec::new();
    for id in named_ids(&old.value) {
        if issue_still_open(&id)? && !ids.iter().any(|have| have == &id) {
            ids.push(id);
        }
    }
    for id in named_ids(incoming) {
        if !ids.iter().any(|have| have == &id) {
            ids.push(id);
        }
    }
    if keep_own {
        if ids.is_empty() {
            Ok("own".to_string())
        } else {
            let mut all = vec!["own".to_string()];
            all.extend(ids);
            Ok(all.join(","))
        }
    } else {
        Ok(ids.join(","))
    }
}

/// An honored grant stays when the new row would replace `own` with a named
/// list. It stays when a new named list would omit an open ticket the old list
/// names. It stays when `own` would leave an open ticket the seat neither
/// filed nor claimed.
fn refuse_dropped_coverage(kind: GrantKind, target: &str, next: &str, via: &str) -> Result<()> {
    let Some(old) = honored_grant_of(target, kind) else {
        return Ok(());
    };
    let kind_name = kind.label();
    let old_has_own = includes_own(&old.value);
    let next_has_own = includes_own(next);
    if old_has_own && !next_has_own {
        let old_via = old.via;
        let named = english_ids(&named_ids(next));
        let named = if named.is_empty() {
            format!("`{next}`")
        } else {
            named
        };
        return Err(crate::policy_label::labelled(
            "grant-unverified",
            format!(
                "seat grant: {target} has `{kind_name}=own` recorded by {old_via}, and this grant would replace it. Use `{kind_name}=own,ID[,ID...]` (via another seat) or `{kind_name}+=ID` with `--add`, or a person at a login terminal handles {named}. Nothing was written"
            ),
        ));
    }
    let old_ids = named_ids(&old.value);
    if old_ids.is_empty() {
        return Ok(());
    }
    let new_ids = named_ids(next);
    if next == "own" {
        return refuse_own_over_named(kind, target, old_ids);
    }
    let mut missing = Vec::new();
    for id in old_ids {
        if new_ids.iter().any(|have| have == &id) {
            continue;
        }
        if next_has_own && owns_issue(&id, target).unwrap_or(false) {
            continue;
        }
        if issue_still_open(&id)? {
            missing.push(id);
        }
    }
    if missing.is_empty() {
        return Ok(());
    }
    let dropped = english_ids(&missing);
    let (be, it) = if missing.len() == 1 {
        ("is", "it")
    } else {
        ("are", "them")
    };
    let mut merged = Vec::new();
    if next_has_own {
        merged.push("own".to_string());
    }
    merged.extend(missing);
    merged.extend(new_ids);
    let merged = merged.join(",");
    Err(crate::policy_label::labelled(
        "grant-unverified",
        format!(
            "seat grant: {dropped} {be} open and this grant would drop {it}, so run \
             `ljos seat grant {target} {kind_name}={merged} --quote TEXT --at TIME --via {via}` \
             (or pass `--add` / `{kind_name}+=...`). \
             The quote must be the owner's words for every id. Nothing was written"
        ),
    ))
}

/// Refuse `own` when a named row still lists an open id `owns_issue` rejects.
fn refuse_own_over_named(kind: GrantKind, target: &str, old_ids: Vec<String>) -> Result<()> {
    let kind_name = kind.label();
    let mut lost = Vec::new();
    for id in old_ids {
        if !issue_still_open(&id)? {
            continue;
        }
        match owns_issue(&id, target) {
            Ok(true) => {}
            Ok(false) => lost.push(id),
            Err(err) if record_missing(&err, &id) => {
                if let Some(blocked) = board_unreadable() {
                    return Err(unreadable(&id, &blocked));
                }
            }
            Err(err) => return Err(unreadable(&id, &err)),
        }
    }
    if lost.is_empty() {
        return Ok(());
    }
    let names = english_ids(&lost);
    let (is, them) = if lost.len() == 1 {
        ("is", "it")
    } else {
        ("are", "them")
    };
    Err(crate::policy_label::labelled(
        "grant-unverified",
        format!(
            "seat grant: {names} {is} open and would lose coverage, because the new grant covers only tickets the seat filed or claimed. Pass `--add` (or `{kind_name}=own,{}`) to keep them covered, or finish {them} first. Nothing was written",
            lost.join(",")
        ),
    ))
}

fn english_ids(ids: &[String]) -> String {
    let tagged: Vec<String> = ids.iter().map(|id| format!("`{id}`")).collect();
    match tagged.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [one, two] => format!("{one} and {two}"),
        [head @ .., last] => format!("{} and {last}", head.join(", ")),
    }
}

/// `Ok(true)` when the ticket is open.
/// `DONE` and `CANCELLED` are closed. An empty state is open, and so is every other state.
/// A deleted id is `Ok(false)`. Its error names `issue {id} not found`.
///
/// # Errors
///
/// The record cannot be read, a directory `list_projects` reads cannot be stated, or a present `issues.org` cannot be opened.
/// The stored label is `grant-unverified`, and the process exits non-zero.
fn issue_still_open(id: &str) -> Result<bool> {
    let card = match crate::issue_record(id) {
        Ok(card) => card,
        Err(err) if record_missing(&err, id) => {
            if let Some(blocked) = board_unreadable() {
                return Err(unreadable(id, &blocked));
            }
            return Ok(false);
        }
        Err(err) => return Err(unreadable(id, &err)),
    };
    let state = card
        .get("state")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .trim();
    Ok(state != "DONE" && state != "CANCELLED")
}

/// `vissue-core` says a missing id as `Error::IssueNotFound` and as `issue {id} not found`.
/// `issue_record` keeps that error when `vissue show` also fails.
/// A read error names the failure instead.
fn record_missing(err: &anyhow::Error, id: &str) -> bool {
    let matches_id = |typed: &vissue_core::Error| {
        matches!(
            typed,
            vissue_core::Error::IssueNotFound { id: found } if found == id
        )
    };
    if err.chain().any(|cause| {
        cause
            .downcast_ref::<vissue_core::Error>()
            .is_some_and(matches_id)
    }) {
        return true;
    }
    let missing = format!("issue {id} not found");
    err.chain()
        .any(|cause| cause.to_string().contains(&missing))
}

/// `Ok(true)` when `path` is present. `Ok(false)` when it is absent.
/// Any other `std::fs::metadata` error is returned.
fn stated(path: &std::path::Path) -> std::io::Result<bool> {
    match std::fs::metadata(path) {
        Ok(_) => Ok(true),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(err) => Err(err),
    }
}

/// State each directory `list_projects` reads, and open a present `issues.org`.
/// `depth` 1 is the one nested directory level that function reads.
///
/// A nested `issues.org` is opened by the tracker. A `NotFound` from that
/// open is an absent board. Any other open error refuses.
fn walk_boards(dir: &std::path::Path, depth: u8) -> std::io::Result<()> {
    if !stated(dir)? {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let meta = match std::fs::metadata(&path) {
            Ok(meta) => meta,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(err) => return Err(err),
        };
        if !meta.is_dir() {
            continue;
        }
        let tracker = path.join("issues.org");
        if stated(&tracker)? {
            open_tracker(&tracker)?;
        }
        if depth > 0 {
            walk_boards(&path, depth - 1)?;
        }
    }
    Ok(())
}

/// `Ok` when `path` opens.
/// `NotFound` from `File::open` is absent.
/// Any other open error is returned.
fn open_tracker(path: &std::path::Path) -> std::io::Result<()> {
    match std::fs::File::open(path) {
        Ok(_) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

/// A directory that cannot be stated, or a present `issues.org` that cannot be opened.
/// `None` when every such path is absent or readable.
/// `Layout::resolve` failing is an error here.
/// `find_by_id` scans every board under `projects_dir`, so an unreadable
/// directory is refused even when the id is filed on another board.
/// A nested `issues.org` that cannot be opened is omitted from that scan,
/// so an open error here refuses the grant.
fn board_unreadable() -> Option<anyhow::Error> {
    let layout = match vissue_core::Layout::resolve(None, None) {
        Ok(layout) => layout,
        Err(err) => return Some(anyhow::Error::from(err)),
    };
    let layouts = vissue_core::Router::load(layout.clone())
        .map(|router| {
            router
                .unique_layouts()
                .into_iter()
                .cloned()
                .collect::<Vec<_>>()
        })
        .unwrap_or_else(|_| vec![layout]);
    for layout in &layouts {
        if let Err(err) = walk_boards(&layout.projects_dir(), 1) {
            return Some(err.into());
        }
    }
    None
}

fn unreadable(id: &str, err: &anyhow::Error) -> anyhow::Error {
    crate::policy_label::failed(
        "grant-unverified",
        anyhow::anyhow!("seat grant: `{id}` could not be read ({err:#}). Nothing was written"),
    )
}

/// Whether an honored close grant recorded by a different seat names `issue`.
///
/// A `close=own` row does not count.
/// A grant this seat recorded for itself does not count.
#[must_use]
pub fn has_cross_seat_close_grant(seat: &str, issue: &str) -> bool {
    let issue = issue.trim();
    if issue.is_empty() {
        return false;
    }
    let slug = crate::canonical_seat_name(seat);
    honored_grant_of(seat, GrantKind::Close).is_some_and(|grant| {
        grant.via != slug && named_ids(&grant.value).iter().any(|id| id == issue)
    })
}

/// The audited note for an honored operator push grant covering `seat` and
/// `issue`, or `None` when no standing push grant covers that pair.
#[must_use]
pub fn push_grant_note(seat: &str, issue: &str) -> Option<String> {
    let issue = issue.trim();
    if issue.is_empty() {
        return None;
    }
    let grant = honored_grant_of(seat, GrantKind::Push)?;
    covers(&grant, issue, seat)
        .ok()
        .filter(|covered| *covered)
        .map(|_| grant.push_note(issue))
}

struct Grant {
    quote: String,
    at: String,
    via: String,
    commit: String,
    value: String,
}

impl Grant {
    fn push_note(&self, issue: &str) -> String {
        format!(
            "standing grant allowed this push on {issue}. quote: {}. at: {}. via: {}. commit: {}.",
            self.quote, self.at, self.via, self.commit
        )
    }
}

#[cfg(test)]
fn honored_grant(seat: &str) -> Option<Grant> {
    honored_grant_of(seat, GrantKind::Close)
}

fn honored_grant_of(seat: &str, kind: GrantKind) -> Option<Grant> {
    let path = config_path()?;
    let doc = load_doc(&path).ok()?;
    let slug = crate::canonical_seat_name(seat);
    let row = grant_row_of(&doc, kind, &slug)?;
    if !grant_value_ok(&row.value)
        || row.quote.is_empty()
        || row.at.is_empty()
        || row.via.is_empty()
    {
        return None;
    }
    // A named-ticket row may name this seat in `via`. Any row carrying `own`
    // counts only when `via` is a different seat.
    if row.commit.is_empty() || (includes_own(&row.value) && row.via == slug) {
        return None;
    }
    let root = path.parent()?;
    if !commit_is_ancestor(root, &row.commit) {
        return None;
    }
    let then = toml_at(root, &row.commit).ok()?;
    let then_doc = toml::from_str::<toml::Value>(&then).ok()?;
    let then_row = grant_row_of(&then_doc, kind, &slug)?;
    if !seat_known(&then_doc, &row.via) {
        return None;
    }
    if then_row.value != row.value
        || then_row.quote != row.quote
        || then_row.at != row.at
        || then_row.via != row.via
    {
        return None;
    }
    Some(Grant {
        quote: row.quote,
        at: row.at,
        via: row.via,
        commit: row.commit,
        value: row.value,
    })
}

fn includes_own(value: &str) -> bool {
    value.split(',').any(|part| part.trim() == "own")
}

fn named_ids(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty() && *part != "own")
        .map(str::to_string)
        .collect()
}

/// `own`, a comma-separated list of distinct ticket ids, or `own,ID[,ID...]`.
/// Anything else was not written by this command.
fn grant_value_ok(value: &str) -> bool {
    if value.is_empty() {
        return false;
    }
    let mut saw_own = false;
    let mut ids = Vec::new();
    for part in value.split(',') {
        let token = part.trim();
        if token == "own" {
            if saw_own {
                return false;
            }
            saw_own = true;
            continue;
        }
        if !ticket_id(token) || ids.iter().any(|have| have == token) {
            return false;
        }
        ids.push(token.to_string());
    }
    saw_own || !ids.is_empty()
}

fn covers(grant: &Grant, issue: &str, seat: &str) -> Result<bool> {
    let issue = issue.trim();
    if named_ids(&grant.value).iter().any(|id| id == issue) {
        return Ok(true);
    }
    if includes_own(&grant.value) {
        return owns_issue(issue, seat);
    }
    Ok(false)
}

struct ParsedSpec {
    kind: GrantKind,
    value: String,
    additive: bool,
}

/// Parse `close=own`, `close=ID[,ID...]`, `close+=ID[,ID...]`, `push=own`,
/// `push=ID[,ID...]`, or `push+=ID[,ID...]`.
fn parse_grant_spec(spec: &str, ids_file: Option<&Path>, add_flag: bool) -> Result<ParsedSpec> {
    let spec = spec.trim();
    let (kind, rest, plus) = if spec.is_empty() || spec == "close" {
        (GrantKind::Close, None, false)
    } else if spec == "push" {
        (GrantKind::Push, None, false)
    } else if let Some(rest) = spec.strip_prefix("close+=") {
        (GrantKind::Close, Some(rest), true)
    } else if let Some(rest) = spec.strip_prefix("close=") {
        (GrantKind::Close, Some(rest), false)
    } else if let Some(rest) = spec.strip_prefix("push+=") {
        (GrantKind::Push, Some(rest), true)
    } else if let Some(rest) = spec.strip_prefix("push=") {
        (GrantKind::Push, Some(rest), false)
    } else {
        bail!(
            "seat grant: the grant is close=own, close=ID[,ID...], close+=ID[,ID...], push=own, push=ID[,ID...], or push+=ID[,ID...]. Nothing was written"
        );
    };
    let additive = add_flag || plus;
    let kind_name = kind.label();
    if rest.is_none() && ids_file.is_none() {
        bail!(
            "seat grant: the grant is {kind_name}=own, {kind_name}=ID[,ID...], or {kind_name}+=ID[,ID...]. Nothing was written"
        );
    }
    let mut saw_own = false;
    let mut ids = Vec::new();
    if let Some(rest) = rest {
        if rest.trim() == "own" {
            if ids_file.is_some() {
                bail!("seat grant: {kind_name}=own names no ticket list. Nothing was written");
            }
            saw_own = true;
        } else {
            add_spec_tokens(&mut saw_own, &mut ids, rest)?;
        }
    }
    if let Some(path) = ids_file {
        add_file_ids(&mut ids, path)?;
    }
    if !saw_own && ids.is_empty() {
        bail!("seat grant: name at least one ticket. Nothing was written");
    }
    let value = if saw_own {
        if ids.is_empty() {
            "own".to_string()
        } else {
            let mut all = vec!["own".to_string()];
            all.extend(ids);
            all.join(",")
        }
    } else {
        ids.join(",")
    };
    Ok(ParsedSpec {
        kind,
        value,
        additive,
    })
}

fn add_spec_tokens(saw_own: &mut bool, ids: &mut Vec<String>, rest: &str) -> Result<()> {
    if rest.trim().is_empty() {
        return Ok(());
    }
    for part in rest.split(',') {
        let token = part.trim();
        if token == "own" {
            if *saw_own {
                bail!("seat grant: own is listed twice. Nothing was written");
            }
            *saw_own = true;
            continue;
        }
        add_id(ids, token)?;
    }
    Ok(())
}

fn add_file_ids(ids: &mut Vec<String>, path: &Path) -> Result<()> {
    let text = std::fs::read_to_string(path).with_context(|| {
        format!(
            "seat grant: cannot read {}. Nothing was written",
            path.display()
        )
    })?;
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if line.contains(',') || line.contains(char::is_whitespace) {
            bail!(
                "seat grant: line {} of {} must be one ticket id. Nothing was written",
                n + 1,
                path.display()
            );
        }
        add_id(ids, line)?;
    }
    Ok(())
}

fn add_id(ids: &mut Vec<String>, raw: &str) -> Result<()> {
    let id = raw.trim();
    if !ticket_id(id) {
        bail!("seat grant: {id:?} is not a ticket id. Nothing was written");
    }
    if ids.iter().any(|have| have == id) {
        bail!("seat grant: {id} is listed twice. Nothing was written");
    }
    ids.push(id.to_string());
    Ok(())
}

/// A tracker id: a letter, then letters or digits with single `-` or `_`
/// separators, containing at least one hyphen.
fn ticket_id(id: &str) -> bool {
    if id.len() > 80 || !id.contains('-') {
        return false;
    }
    let mut chars = id.chars();
    if !chars.next().is_some_and(|c| c.is_ascii_alphabetic()) {
        return false;
    }
    let mut prev_sep = false;
    for c in chars {
        if c == '-' || c == '_' {
            if prev_sep {
                return false;
            }
            prev_sep = true;
        } else if c.is_ascii_alphanumeric() {
            prev_sep = false;
        } else {
            return false;
        }
    }
    !prev_sep
}

struct GrantRow {
    value: String,
    quote: String,
    at: String,
    via: String,
    commit: String,
}

fn grant_row_of(doc: &toml::Value, kind: GrantKind, slug: &str) -> Option<GrantRow> {
    let table = doc.get("seats")?.as_table()?;
    let (_, row) = table
        .iter()
        .find(|(key, _)| crate::canonical_seat_name(key) == slug)?;
    let row = row.as_table()?;
    let field = |name: &str| {
        row.get(name)
            .and_then(toml::Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string()
    };
    Some(GrantRow {
        value: field(kind.value_key()),
        quote: field(kind.quote_key()),
        at: field(kind.at_key()),
        via: crate::canonical_seat_name(&field(kind.via_key())),
        commit: field(kind.commit_key()),
    })
}

fn owns_issue(issue: &str, seat: &str) -> Result<bool> {
    let card = crate::issue_record(issue)?;
    let slug = crate::canonical_seat_name(seat);
    if let Some(by) = card.get("claimed_by").and_then(toml_str) {
        if crate::canonical_seat_name(by) == slug {
            return Ok(true);
        }
    }
    let Some(notes) = card.get("logbook").and_then(serde_json::Value::as_array) else {
        return Ok(false);
    };
    for entry in notes {
        let Some(note) = crate::logbook_json_text(entry) else {
            continue;
        };
        let Some(who) = note.strip_prefix("Filed by ") else {
            continue;
        };
        let who = who.split_whitespace().next().unwrap_or("");
        if !who.is_empty() && crate::canonical_seat_name(who) == slug {
            return Ok(true);
        }
    }
    Ok(false)
}

fn toml_str(value: &serde_json::Value) -> Option<&str> {
    value.as_str()
}

fn seat_slug_of(name: &str) -> Result<String> {
    let valid = crate::validate_seat_name(name).map_err(anyhow::Error::msg)?;
    let mut slug = crate::canonical_seat_name(&valid);
    if slug.is_empty() || slug == "runner" || crate::omitted_actor_name(&slug) {
        bail!("pass a seat name, not {name:?}");
    }
    // `cursor-<hash>` grants and notes the roster seat `cursor`. A seat
    // configured under the whole name keeps that name.
    if let Some(path) = config_path() {
        if let Ok(Some(names)) = read_list(&path) {
            if !names.contains(&slug) {
                if let Some(base) = crate::session_hash_base(&slug, &names) {
                    slug = base;
                }
            }
        }
    }
    Ok(slug)
}

/// A roster write needs a tracker something named. The working directory
/// alone is not one, and `vissue.toml` is not made there.
fn refuse_guessed_tracker() -> Result<()> {
    if crate::tracker_place::no_tracker_to_write() {
        bail!("{}", crate::tracker_place::MISSING_TRACKER);
    }
    Ok(())
}

fn config_path() -> Option<PathBuf> {
    if let Ok(layout) = vissue_core::Layout::resolve(None, None) {
        return Some(layout.root().join("vissue.toml"));
    }
    let root = std::env::var_os("VISSUE_ROOT")
        .filter(|v| !v.is_empty())
        .or_else(|| std::env::var_os("ISSUE_ROOT").filter(|v| !v.is_empty()))?;
    Some(PathBuf::from(root).join("vissue.toml"))
}

/// `None` when the file is missing or has no `seats` key.
fn read_list(
    path: &Path,
) -> std::result::Result<Option<std::collections::BTreeSet<String>>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => {
            if text.trim().is_empty() {
                return Ok(None);
            }
            let value: toml::Value = toml::from_str(&text)
                .map_err(|e| format!("{} is not TOML: {e}", path.display()))?;
            Ok(names_of(&value))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if std::fs::symlink_metadata(path).is_ok() {
                return Err(format!(
                    "{} links to a file that is not there",
                    path.display()
                ));
            }
            Ok(None)
        }
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}

fn names_of(value: &toml::Value) -> Option<std::collections::BTreeSet<String>> {
    let seats = value.get("seats")?;
    let mut names = std::collections::BTreeSet::new();
    match seats {
        toml::Value::Array(list) => {
            for item in list {
                if let Some(name) = item.as_str() {
                    insert_name(&mut names, name);
                }
            }
        }
        toml::Value::Table(table) => {
            for key in table.keys() {
                insert_name(&mut names, key);
            }
        }
        _ => return Some(names),
    }
    Some(names)
}

fn insert_name(names: &mut std::collections::BTreeSet<String>, raw: &str) {
    if crate::is_raw_subagent_name(raw) {
        return;
    }
    let slug = crate::canonical_seat_name(raw);
    if slug.is_empty() || slug == "runner" {
        return;
    }
    names.insert(slug);
}

fn load_doc(path: &Path) -> Result<toml::Value> {
    match std::fs::read_to_string(path) {
        Ok(text) if text.trim().is_empty() => Ok(empty_doc()),
        Ok(text) => {
            toml::from_str(&text).with_context(|| format!("{} is not TOML", path.display()))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if std::fs::symlink_metadata(path).is_ok() {
                bail!("{} links to a file that is not there", path.display());
            }
            Ok(empty_doc())
        }
        Err(e) => Err(e).with_context(|| format!("cannot read {}", path.display())),
    }
}

fn empty_doc() -> toml::Value {
    toml::Value::Table(toml::Table::new())
}

fn write_doc(path: &Path, doc: &toml::Value) -> Result<()> {
    let mut text = toml::to_string_pretty(doc).context("vissue.toml")?;
    if !text.ends_with('\n') {
        text.push('\n');
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("toml.new");
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(&tmp, &text).with_context(|| format!("write {}", tmp.display()))?;
    #[expect(
        clippy::disallowed_methods,
        reason = "renames a path that is not a git hook"
    )]
    std::fs::rename(&tmp, path).with_context(|| format!("replace {}", path.display()))?;
    Ok(())
}

/// `true` when `slug` was not already a seat.
fn insert_seat(doc: &mut toml::Value, slug: &str) -> bool {
    let table = seats_mut(doc);
    let fresh = !table
        .keys()
        .any(|key| crate::canonical_seat_name(key) == slug);
    table
        .entry(slug.to_string())
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    fresh
}

fn seat_known(doc: &toml::Value, slug: &str) -> bool {
    names_of(doc).is_some_and(|names| names.contains(slug))
}

#[expect(
    clippy::too_many_arguments,
    reason = "grant row carries kind, seat, value, quote, timestamp, carrier, and optional commit"
)]
fn set_grant_of(
    doc: &mut toml::Value,
    kind: GrantKind,
    slug: &str,
    value: &str,
    quote: &str,
    at: &str,
    via: &str,
    commit: Option<&str>,
) {
    let table = seats_mut(doc);
    let row = table
        .entry(slug.to_string())
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    if !row.is_table() {
        *row = toml::Value::Table(toml::Table::new());
    }
    let Some(row) = row.as_table_mut() else {
        return;
    };
    row.insert(
        kind.value_key().into(),
        toml::Value::String(value.to_string()),
    );
    row.insert(
        kind.quote_key().into(),
        toml::Value::String(quote.to_string()),
    );
    row.insert(kind.at_key().into(), toml::Value::String(at.to_string()));
    row.insert(kind.via_key().into(), toml::Value::String(via.to_string()));
    if let Some(commit) = commit {
        row.insert(
            kind.commit_key().into(),
            toml::Value::String(commit.to_string()),
        );
    } else {
        row.remove(kind.commit_key());
    }
}

fn seats_mut(doc: &mut toml::Value) -> &mut toml::Table {
    if !doc.is_table() {
        *doc = empty_doc();
    }
    let root = doc.as_table_mut().expect("doc is a table");
    let next = match root.remove("seats") {
        Some(toml::Value::Table(table)) => table,
        Some(toml::Value::Array(list)) => {
            let mut table = toml::Table::new();
            for item in list {
                if let Some(name) = item.as_str() {
                    let slug = crate::canonical_seat_name(name);
                    if !slug.is_empty() && slug != "runner" && !crate::is_raw_subagent_name(name) {
                        table
                            .entry(slug)
                            .or_insert_with(|| toml::Value::Table(toml::Table::new()));
                    }
                }
            }
            table
        }
        _ => toml::Table::new(),
    };
    root.insert("seats".into(), toml::Value::Table(next));
    root.get_mut("seats")
        .and_then(toml::Value::as_table_mut)
        .expect("seats is a table")
}

fn commit_subject(verb: &str, seat: &str) -> String {
    let full = format!("seat: {verb} {seat}");
    if full.chars().count() <= 50 {
        full
    } else {
        let bare = format!("seat: {verb}");
        if bare.chars().count() <= 50 {
            bare
        } else {
            "seat: update roster".to_string()
        }
    }
}

/// Commit `vissue.toml` strictly while the caller already holds the tracker
/// commit lock. Unlike `commit_if_repo` (used by `seat add`), a grant must
/// never proceed past a deferred commit and pin a stale `HEAD` sha.
fn commit_vissue_toml_strict(root: &Path, message: &str) -> Result<()> {
    for pause_ms in [0u64, 150, 300, 600] {
        if pause_ms > 0 {
            std::thread::sleep(std::time::Duration::from_millis(pause_ms));
        }
        match crate::commit_paths(root, &["vissue.toml"], message) {
            PathCommit::Made | PathCommit::AlreadyIn => return Ok(()),
            PathCommit::Deferred(_) if pause_ms < 600 => continue,
            PathCommit::Deferred(why) => {
                bail!("seat grant: could not commit vissue.toml ({why}); retry once git is idle")
            }
            PathCommit::Refused(why) => bail!("{why}"),
        }
    }
    bail!("seat grant: could not commit vissue.toml")
}

/// Restore `vissue.toml` and clear it from `.ljos-commit.pending` when a grant
/// commit fails, so a failed `seat grant` leaves no dirty file that a later
/// `ljos sync` could accidentally commit.
fn rollback_vissue_toml(root: &Path, path: &Path, prior: Option<&[u8]>) {
    crate::unpend_tracker_path(root, "vissue.toml");
    let _ = crate::git_at(root)
        .args(["reset", "-q", "HEAD", "--", "vissue.toml"])
        .stdin(std::process::Stdio::null())
        .output();
    let Some(bytes) = prior else {
        return;
    };
    let tmp = path.with_extension("toml.rollback");
    #[expect(
        clippy::disallowed_methods,
        reason = "restores vissue.toml on failed grant commit"
    )]
    if std::fs::write(&tmp, bytes).is_ok() {
        #[expect(
            clippy::disallowed_methods,
            reason = "atomically restores vissue.toml on failed grant commit"
        )]
        if std::fs::rename(&tmp, path).is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

fn commit_if_repo_under_lock(root: &Path, message: &str) -> Result<()> {
    if !is_repo(root) {
        return Ok(());
    }
    match crate::commit_paths(root, &["vissue.toml"], message) {
        PathCommit::Made | PathCommit::AlreadyIn | PathCommit::Deferred(_) => Ok(()),
        PathCommit::Refused(why) => bail!("{why}"),
    }
}

fn is_repo(root: &Path) -> bool {
    crate::git_at(root)
        .args(["rev-parse", "--is-inside-work-tree"])
        .output()
        .ok()
        .is_some_and(|out| out.status.success() && out.stdout.starts_with(b"true"))
}

fn head_sha(root: &Path) -> Result<String> {
    let out = crate::git_at(root)
        .args(["rev-parse", "HEAD"])
        .output()
        .context("git rev-parse")?;
    if !out.status.success() {
        bail!("{}", String::from_utf8_lossy(&out.stderr).trim());
    }
    let sha = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if sha.is_empty() {
        bail!("git rev-parse printed nothing");
    }
    Ok(sha)
}

fn commit_is_ancestor(root: &Path, sha: &str) -> bool {
    crate::git_at(root)
        .args(["merge-base", "--is-ancestor", sha, "HEAD"])
        .status()
        .is_ok_and(|status| status.success())
}

fn toml_at(root: &Path, sha: &str) -> Result<String> {
    let spec = format!("{sha}:vissue.toml");
    let out = crate::git_at(root)
        .args(["show", &spec])
        .output()
        .context("git show")?;
    if !out.status.success() {
        bail!("{}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(test)]
mod grant_tests {
    use super::honored_grant;

    fn git(dir: &std::path::Path, args: &[&str]) -> String {
        let out = crate::git_cmd()
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{args:?} {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// A grant commit that is not an ancestor of HEAD, or whose `via` was
    /// not a listed seat, is not a standing grant.
    #[test]
    fn a_grant_must_be_on_head_and_via_a_listed_seat() {
        let _env_read = crate::test_env_read_lock();
        // The environment is process-global. Writing the tracker root
        // here without the suite lock let a ledger read in the same run
        // resolve this checkout instead of its own.
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        git(root, &["init", "-q", "-b", "main"]);
        git(root, &["config", "user.email", "ada@example.invalid"]);
        git(root, &["config", "user.name", "ada"]);
        git(root, &["config", "commit.gpgsign", "false"]);
        let listed = "\
[seats.ada]
close = \"own\"
quote = \"yes ada may close its own\"
at = \"2026-10-29T00:00:00Z\"
via = \"bea\"

[seats.bea]
";
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(root.join("vissue.toml"), listed).unwrap();
        git(root, &["add", "vissue.toml"]);
        git(root, &["commit", "-q", "-m", "roster"]);
        let good = git(root, &["rev-parse", "HEAD"]);
        let on_head = listed.replace(
            "via = \"bea\"\n",
            &format!("via = \"bea\"\ncommit = \"{good}\"\n"),
        );
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(root.join("vissue.toml"), &on_head).unwrap();
        git(root, &["add", "vissue.toml"]);
        git(root, &["commit", "-q", "-m", "record grant"]);
        std::env::set_var("VISSUE_ROOT", root);
        std::env::set_var("ISSUE_ROOT", root);
        std::env::set_var("VISSUE_NO_ROUTE", "1");
        assert!(honored_grant("ada").is_some());

        let orphan = git(
            root,
            &[
                "commit-tree",
                &git(root, &["rev-parse", "HEAD^{tree}"]),
                "-m",
                "off to the side",
            ],
        );
        let side = on_head.replace(&good, &orphan);
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(root.join("vissue.toml"), side).unwrap();
        assert!(
            honored_grant("ada").is_none(),
            "a commit that is not an ancestor of HEAD is not a grant"
        );

        let ghost = on_head.replace("via = \"bea\"", "via = \"ghost\"");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(root.join("vissue.toml"), ghost).unwrap();
        assert!(
            honored_grant("ada").is_none(),
            "via must be a seat listed in the grant commit"
        );
    }

    /// Bootstrapping a roster by adding another seat keeps the calling seat
    /// listed too so the caller does not lock itself out (ljos-8q25). A
    /// name that is not on the list may still write. A file that does not
    /// read is `seat-unlisted`.
    #[test]
    fn adding_another_seat_first_names_this_one() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        git(root, &["init", "-q", "-b", "main"]);
        git(root, &["config", "user.email", "ada@example.invalid"]);
        git(root, &["config", "user.name", "ada"]);
        git(root, &["config", "commit.gpgsign", "false"]);
        std::env::set_var("VISSUE_ROOT", root);
        std::env::set_var("ISSUE_ROOT", root);
        std::env::set_var("VISSUE_NO_ROUTE", "1");
        std::env::set_var("LJOS_SEAT", "alice");
        let said = super::add("carol").unwrap();
        assert!(said.contains("added carol"), "{said}");
        assert!(said.contains("alice"), "{said}");
        assert!(crate::registered_seat("alice").is_ok());
        assert!(crate::registered_seat("carol").is_ok());
        let again = super::add("alice").unwrap();
        assert!(again.contains("already"), "{again}");
        assert!(crate::registered_seat("bob").is_ok());
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(root.join("vissue.toml"), "seats = [\"alice\"\n").unwrap();
        let err = crate::registered_seat("bob").unwrap_err();
        let label = crate::policy_label::as_policy(&err).expect("a broken roster is a label");
        assert_eq!(label.label, "seat-unlisted");
        assert!(label.detail.contains("is not TOML"), "{}", label.detail);
        assert!(label.detail.contains("ljos doctor"), "{}", label.detail);
    }

    /// A failed git commit during `seat add` rolls back `vissue.toml` so no
    /// half-written roster lingers on disk (ljos-8q25).
    #[test]
    fn failed_commit_rolls_back_vissue_toml_on_seat_add() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        git(root, &["init", "-q", "-b", "main"]);
        git(root, &["config", "user.email", "ada@example.invalid"]);
        git(root, &["config", "user.name", "ada"]);
        git(root, &["config", "commit.gpgsign", "false"]);
        let hooks = root.join(".fail-hooks");
        std::fs::create_dir_all(&hooks).unwrap();
        crate::install_executable(
            &hooks.join("pre-commit"),
            "#!/bin/sh\necho blocked >&2\nexit 1\n",
        )
        .unwrap();
        git(root, &["config", "core.hooksPath", hooks.to_str().unwrap()]);
        let prior = "prefix = \"Software\"\n";
        #[expect(clippy::disallowed_methods, reason = "writes test fixture vissue.toml")]
        std::fs::write(root.join("vissue.toml"), prior).unwrap();
        std::env::set_var("VISSUE_ROOT", root);
        std::env::set_var("ISSUE_ROOT", root);
        std::env::set_var("VISSUE_NO_ROUTE", "1");
        std::env::set_var("LJOS_SEAT", "alice");
        let err = super::add("carol").unwrap_err().to_string();
        assert!(err.contains("seat add:"), "{err}");
        let after = std::fs::read_to_string(root.join("vissue.toml")).unwrap();
        assert_eq!(
            after, prior,
            "vissue.toml was not rolled back after failed commit"
        );
    }

    /// An unlisted seat can add another name. A corrupt file still fails
    /// closed, and a write against that file is `seat-unlisted`.
    #[test]
    fn an_unlisted_seat_can_add_another_name() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        git(root, &["init", "-q", "-b", "main"]);
        git(root, &["config", "user.email", "ada@example.invalid"]);
        git(root, &["config", "user.name", "ada"]);
        git(root, &["config", "commit.gpgsign", "false"]);
        std::env::set_var("VISSUE_ROOT", root);
        std::env::set_var("ISSUE_ROOT", root);
        std::env::set_var("VISSUE_NO_ROUTE", "1");
        std::env::set_var("LJOS_SEAT", "alice");
        super::add("alice").unwrap();
        std::env::set_var("LJOS_SEAT", "bob");
        let said = super::add("dave").unwrap();
        assert!(said.contains("added dave"), "{said}");
        let roster = std::fs::read_to_string(root.join("vissue.toml")).unwrap();
        assert!(roster.contains("dave"), "{roster}");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(root.join("vissue.toml"), "seats = [\"alice\"\n").unwrap();
        let err = super::add("erin").unwrap_err().to_string();
        assert!(err.contains("seat add:"), "{err}");
        assert!(err.contains("is not TOML"), "{err}");
        let err = crate::registered_seat("bob").unwrap_err();
        let label = crate::policy_label::as_policy(&err).expect("a broken roster is a label");
        assert_eq!(label.label, "seat-unlisted");
    }

    /// `vissue show` fails without the missing-id sentence. The crate's
    /// `IssueNotFound` stays on the error, and `record_missing` matches it.
    #[test]
    fn a_missing_id_keeps_issue_not_found_when_vissue_show_fails() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let bin = root.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        crate::install_executable(
            &bin.join("vissue"),
            "#!/bin/sh\necho stub-refused >&2\nexit 1\n",
        )
        .unwrap();
        std::env::set_var("VISSUE_ROOT", root);
        std::env::set_var("ISSUE_ROOT", root);
        std::env::set_var("VISSUE_NO_ROUTE", "1");
        std::env::set_var("VISSUE_PREFIX", "Software");
        std::env::set_var("PATH", format!("{}:/usr/bin:/bin", bin.display()));
        std::env::set_var("HOME", root);
        std::env::set_var("XDG_CONFIG_HOME", root.join("config"));
        let err = crate::issue_record("gone-zzzz").unwrap_err();
        assert!(super::record_missing(&err, "gone-zzzz"), "{err:#}");
        let typed = |cause: &(dyn std::error::Error + 'static)| {
            matches!(
                cause.downcast_ref::<vissue_core::Error>(),
                Some(vissue_core::Error::IssueNotFound { id }) if id == "gone-zzzz"
            )
        };
        assert!(
            err.downcast_ref::<vissue_core::Error>()
                .is_some_and(|found| {
                    matches!(found, vissue_core::Error::IssueNotFound { id } if id == "gone-zzzz")
                })
                || err.chain().any(typed),
            "{err:#}"
        );
    }

    #[test]
    fn ticket_id_accepts_underscored_project_prefixes() {
        let _env_read = crate::test_env_read_lock();
        assert!(super::ticket_id("my_proj-ab12"));
        assert!(super::ticket_id("a_b-c1"));
        assert!(!super::ticket_id("my__proj-ab12"));
        assert!(!super::ticket_id("my_-ab12"));
        assert!(!super::ticket_id("_proj-ab12"));
        assert!(!super::ticket_id("proj-ab_"));
    }

    #[test]
    fn seat_add_and_registered_seat_reject_malformed_names() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        git(root, &["init", "-q", "-b", "main"]);
        git(root, &["config", "user.email", "ada@example.invalid"]);
        git(root, &["config", "user.name", "ada"]);
        git(root, &["config", "commit.gpgsign", "false"]);
        std::env::set_var("VISSUE_ROOT", root);
        std::env::set_var("ISSUE_ROOT", root);
        std::env::set_var("VISSUE_NO_ROUTE", "1");
        std::env::set_var("LJOS_SEAT", "alice");

        let too_long = "a".repeat(65);
        let malformed = [
            "",
            "../evil",
            "a/b",
            "a\\b",
            "--flag",
            "-lead",
            "trail-",
            "a--b",
            "alice\nbob",
            "alice\tfoo",
            "alice  bob",
            "caf\u{00e9}",
            "..",
            ".",
            "---",
            "/",
            "\u{1f980}",
            "runner",
            "agent",
            "seat",
            "you",
            "every-seat",
            "sand-subagent-1",
            "example-host-sand-sub",
            "alice@tag",
            "alice:proj-aaaa",
            too_long.as_str(),
        ];
        for bad in malformed {
            assert!(
                super::add(bad).is_err(),
                "seat add accepted malformed name {bad:?}"
            );
            assert!(
                crate::registered_seat(bad).is_err(),
                "registered_seat accepted malformed name {bad:?}"
            );
        }
        assert!(
            !root.join("vissue.toml").exists(),
            "malformed seat add wrote vissue.toml"
        );

        assert!(crate::registered_seat("Anneal Paper").is_ok());
        assert_eq!(super::seat_slug_of("Anneal Paper").unwrap(), "anneal-paper");
        for good in [
            "cursor",
            "cursor-nrfrlk4f2u",
            "impl-a",
            "ttech-rev-a",
            "rgplot-review-01",
            "seat-7acf430",
        ] {
            assert!(
                crate::registered_seat(good).is_ok(),
                "registered_seat rejected valid name {good:?}"
            );
        }
        let added = super::add("cursor-nrfrlk4f2u").unwrap();
        assert!(added.contains("cursor-nrfrlk4f2u"), "{added}");
    }
}
