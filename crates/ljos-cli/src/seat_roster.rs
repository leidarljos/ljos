//! The tracker's `vissue.toml` seat list, and a close grant recorded there.
//!
//! `ljos seat add` writes a seat into that list. `ljos seat grant` records
//! the owner's quoted yes that a seat may close tickets it filed or holds,
//! or a named list of tickets. A grant written into the file by hand does
//! not count: the commit named in the row has to be the one this command
//! made, and the quote, the time and the recording seat have to match that
//! commit. The ids of a named list are the `close` value, so that same
//! check covers them.

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use crate::PathCommit;

/// What `vissue.toml` says about who may write.
pub(crate) enum SeatList {
    /// No tracker, or a tracker whose file names no `seats` key.
    Absent,
    /// The file names a list. It may be empty.
    Listed {
        path: PathBuf,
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
        Ok(Some(seats)) => SeatList::Listed { path, seats },
        Err(why) => SeatList::Broken { why },
    }
}

/// Add `name` to the tracker's seat list and commit that row when the
/// tracker is a git checkout.
///
/// # Errors
///
/// No seat is named, this seat may not write, `name` is not a seat, or
/// the tracker file cannot be written.
pub fn add(name: &str) -> Result<String> {
    let slug = seat_slug_of(name).context("seat add")?;
    crate::tracker_place::aim_tracker().map_err(anyhow::Error::msg)?;
    refuse_guessed_tracker()?;
    let caller = crate::resolve_seat();
    let caller_slug = crate::canonical_seat_name(&caller.seat);
    let path = config_path().context("seat add: no tracker; set VISSUE_ROOT")?;
    let listed = match seat_list() {
        SeatList::Listed { seats, .. } => seats,
        SeatList::Absent => std::collections::BTreeSet::new(),
        SeatList::Broken { why } => bail!("seat add: {why}"),
    };
    // A list that does not name this seat still accepts a row for this seat.
    // That is how a seat that added someone else first gets back on the list.
    // Adding a different name is the same roster refusal as any other write.
    if caller_slug != slug && !listed.contains(&caller_slug) && !listed.is_empty() {
        return Err(crate::policy_label::labelled(
            "seat-unlisted",
            format!(
                "seat add: this seat is {caller_slug}, and it is not on the list in {}. \
                 `ljos seat add {caller_slug}` lists it, then add {slug}. Nothing was written",
                path.display()
            ),
        ));
    }
    let mut doc = load_doc(&path).context("seat add")?;
    let fresh = insert_seat(&mut doc, &slug);
    write_doc(&path, &doc).context("seat add")?;
    if let Err(why) = commit_if_repo(&path, &commit_subject("add", &slug)) {
        bail!("seat add: {why}");
    }
    let mut said = if fresh {
        format!("added {slug} to {}\n", path.display())
    } else {
        format!("{slug} is already in {}\n", path.display())
    };
    if fresh && caller_slug != slug && !listed.contains(&caller_slug) {
        said.push_str(&format!(
            "only listed seats can write now. This seat is {caller_slug}. \
             `ljos seat add {caller_slug}` lists it.\n"
        ));
    }
    Ok(said)
}

/// Record a close grant for `seat`.
///
/// `spec` is `close=own` or `close=ID[,ID...]`. `ids_file`, when set, lists
/// more ids, one per line. `quote` is the owner's words, `at` is when they
/// were said, and `via` is the seat writing them down. `via` is this
/// process. For `close=ID[,ID...]`, `via` may be `seat`. For `close=own`,
/// `via` is a different seat. An honored row stays when a new grant would
/// replace `close=own` with a named list. It stays when a new named list would
/// omit an open ticket the old list names. It stays when `close=own` would
/// leave an open ticket the seat neither filed nor claimed.
///
/// # Errors
///
/// The arguments do not name that grant, this seat grants itself
/// `close=own`, the tracker is not a git checkout, or the file cannot be
/// written.
/// `close=own` is refused when an honored named row lists an open ticket
/// the seat neither filed nor claimed.
/// A named grant is refused when the honored row is `close=own`: no
/// `close=` value combines `close=own` with a ticket the seat neither
/// filed nor claimed.
/// A grant that would drop a ticket is refused when a directory `list_projects` reads cannot be stated, or a present `issues.org` cannot be opened, and nothing is written.
/// A named grant is refused when it would drop an open ticket, and the
/// line names that ticket and the merged `close=` list.
pub fn grant(
    seat: &str,
    spec: &str,
    quote: &str,
    at: &str,
    via: &str,
    ids_file: Option<&Path>,
) -> Result<String> {
    let close = close_value(spec, ids_file)?;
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
    if close == "own" && (via == target || caller_slug == target) {
        let detail = if caller_slug == target {
            format!(
                "seat grant: a seat cannot grant itself `close=own`, so name the tickets with \
                 `ljos seat grant {target} close=ID[,ID...] --quote TEXT --at TIME --via {target}`. \
                 Nothing was written"
            )
        } else {
            format!(
                "seat grant: `--via` names {target}, and a `close=own` grant is recorded by another seat, so run \
                 `ljos seat grant {target} close=own --quote TEXT --at TIME --via {caller_slug}`. \
                 Nothing was written"
            )
        };
        return Err(crate::policy_label::labelled("grant-unverified", detail));
    }
    if caller_slug != via {
        bail!("seat grant: --via names {via}, and this seat is {caller_slug}. Nothing was written");
    }
    refuse_guessed_tracker()?;
    let path = config_path().context("seat grant: no tracker; set VISSUE_ROOT")?;
    let mut doc = load_doc(&path).context("seat grant")?;
    if !seat_known(&doc, &target) {
        bail!(
            "seat grant: no seat named {target} in {}. Add it with `ljos seat add {target}`. Nothing was written",
            path.display()
        );
    }
    let root = path.parent().unwrap_or(Path::new("."));
    if !is_repo(root) {
        bail!(
            "seat grant: the tracker is not a git checkout, so the grant has no commit. Nothing was written"
        );
    }
    refuse_dropped_coverage(&target, &close, &via)?;
    let verb = if close == "own" {
        "grant close own"
    } else {
        "grant close named"
    };
    set_grant(&mut doc, &target, &close, quote, at.trim(), &via, None);
    write_doc(&path, &doc).context("seat grant")?;
    commit_if_repo(&path, &commit_subject(verb, &target))?;
    let sha = head_sha(root).context("seat grant")?;
    set_grant(
        &mut doc,
        &target,
        &close,
        quote,
        at.trim(),
        &via,
        Some(&sha),
    );
    write_doc(&path, &doc).context("seat grant")?;
    commit_if_repo(&path, "seat: record grant commit")?;
    if close == "own" {
        Ok(format!(
            "granted {target} close of its own tickets, commit {sha}, recorded by {via}\n"
        ))
    } else {
        Ok(format!(
            "granted {target} close of {close}, commit {sha}, recorded by {via}\n"
        ))
    }
}

/// An honored grant stays when the new row would replace `close=own` with a named list.
/// It stays when a new named list would omit an open ticket the old list names.
/// It stays when `close=own` would leave an open ticket the seat neither
/// filed nor claimed.
fn refuse_dropped_coverage(target: &str, close: &str, via: &str) -> Result<()> {
    let Some(old) = honored_grant(target) else {
        return Ok(());
    };
    if old.close == "own" && close != "own" {
        let old_via = old.via;
        let named = listed_ids(close)
            .map(|ids| english_ids(&ids))
            .unwrap_or_else(|| format!("`{close}`"));
        return Err(crate::policy_label::labelled(
            "grant-unverified",
            format!(
                "seat grant: {target} has `close=own` recorded by {old_via}, and this grant would replace it. No `close=` value combines `close=own` with a ticket the seat neither filed nor claimed. A person at a login terminal closes {named} with `ljos finish ID --close`. Nothing was written"
            ),
        ));
    }
    if old.close == "own" {
        return Ok(());
    }
    let Some(old_ids) = listed_ids(&old.close) else {
        return Ok(());
    };
    if close == "own" {
        return refuse_own_over_named(target, old_ids);
    }
    let Some(new_ids) = listed_ids(close) else {
        return Ok(());
    };
    let mut missing = Vec::new();
    for id in old_ids {
        if new_ids.iter().any(|have| have == &id) {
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
    let mut merged = missing;
    merged.extend(new_ids);
    let merged = merged.join(",");
    Err(crate::policy_label::labelled(
        "grant-unverified",
        format!(
            "seat grant: {dropped} {be} open and this grant would drop {it}, so run \
             `ljos seat grant {target} close={merged} --quote TEXT --at TIME --via {via}`. \
             The quote must be the owner's words for every id. Nothing was written"
        ),
    ))
}

/// Refuse `close=own` when a named row still lists an open id `owns_issue` rejects.
fn refuse_own_over_named(target: &str, old_ids: Vec<String>) -> Result<()> {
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
            "seat grant: {names} {is} open and would lose coverage, because the new grant covers only tickets the seat filed or claimed. A person closes {them} from their own login terminal with `ljos finish ID --close`, then `close=own` can be recorded. Nothing was written"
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

/// The note a granted close should write, or `None` when a person is here
/// and no grant is required.
///
/// # Errors
///
/// No person is here and no standing grant covers this seat, or the grant
/// does not cover `issue`.
pub fn close_note(issue: &str) -> Result<Option<String>> {
    if crate::person_present() {
        return Ok(None);
    }
    let seat = crate::seat_name();
    let slug = crate::canonical_seat_name(&seat);
    let Some(grant) = honored_grant(&seat) else {
        return Err(crate::policy_label::labelled(
            "close-unverified",
            format!(
                "finish: no terminal was found or a runner was detected, so a person closes a ticket from their own login terminal, or this seat records the owner's yes with \
                 `ljos seat grant {slug} close={issue} --quote TEXT --at TIME --via {slug}` and runs `ljos finish {issue} --close` again. \
                 Nothing was written."
            ),
        ));
    };
    if !covers(&grant, issue, &seat)? {
        return Err(crate::policy_label::labelled(
            "close-unverified",
            format!(
                "finish: {issue} is not {slug}'s to close, so record the owner's yes with \
                 `ljos seat grant {slug} close={issue} --quote TEXT --at TIME --via {slug}` and run `ljos finish {issue} --close` again. \
                 Nothing was written."
            ),
        ));
    }
    Ok(Some(grant.note()))
}

struct Grant {
    quote: String,
    at: String,
    via: String,
    commit: String,
    close: String,
}

impl Grant {
    fn note(&self) -> String {
        format!(
            "standing grant allowed this close. quote: {}. at: {}. via: {}. commit: {}.",
            self.quote, self.at, self.via, self.commit
        )
    }
}

fn honored_grant(seat: &str) -> Option<Grant> {
    let path = config_path()?;
    let doc = load_doc(&path).ok()?;
    let slug = crate::canonical_seat_name(seat);
    let row = grant_row(&doc, &slug)?;
    if !grant_close_ok(&row.close)
        || row.quote.is_empty()
        || row.at.is_empty()
        || row.via.is_empty()
    {
        return None;
    }
    // A named-ticket row may name this seat in `via`. `close=own` counts
    // when `via` is a different seat.
    if row.commit.is_empty() || (row.close == "own" && row.via == slug) {
        return None;
    }
    let root = path.parent()?;
    if !commit_is_ancestor(root, &row.commit) {
        return None;
    }
    let then = toml_at(root, &row.commit).ok()?;
    let then_doc = toml::from_str::<toml::Value>(&then).ok()?;
    let then_row = grant_row(&then_doc, &slug)?;
    if !seat_known(&then_doc, &row.via) {
        return None;
    }
    if then_row.close != row.close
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
        close: row.close,
    })
}

/// `own`, or a comma separated list of ticket ids. Anything else was not
/// written by this command.
fn grant_close_ok(close: &str) -> bool {
    close == "own" || listed_ids(close).is_some()
}

fn listed_ids(close: &str) -> Option<Vec<String>> {
    if close.is_empty() || close == "own" {
        return None;
    }
    let mut ids = Vec::new();
    for part in close.split(',') {
        let id = part.trim();
        if !ticket_id(id) || ids.iter().any(|have| have == id) {
            return None;
        }
        ids.push(id.to_string());
    }
    if ids.is_empty() {
        None
    } else {
        Some(ids)
    }
}

fn covers(grant: &Grant, issue: &str, seat: &str) -> Result<bool> {
    if grant.close == "own" {
        return owns_issue(issue, seat);
    }
    let issue = issue.trim();
    Ok(listed_ids(&grant.close).is_some_and(|ids| ids.iter().any(|id| id == issue)))
}

/// The `close` value to store: `own`, or the ids joined by commas.
fn close_value(spec: &str, ids_file: Option<&Path>) -> Result<String> {
    let spec = spec.trim();
    if spec == "close=own" {
        if ids_file.is_some() {
            bail!("seat grant: close=own names no ticket list. Nothing was written");
        }
        return Ok("own".to_string());
    }
    let mut ids = Vec::new();
    if spec.is_empty() || spec == "close" {
        if ids_file.is_none() {
            bail!("seat grant: the grant is close=own or close=ID[,ID...]. Nothing was written");
        }
    } else if let Some(rest) = spec.strip_prefix("close=") {
        add_spec_ids(&mut ids, rest)?;
    } else {
        bail!("seat grant: the grant is close=own or close=ID[,ID...]. Nothing was written");
    }
    if let Some(path) = ids_file {
        add_file_ids(&mut ids, path)?;
    }
    if ids.is_empty() {
        bail!("seat grant: name at least one ticket. Nothing was written");
    }
    Ok(ids.join(","))
}

fn add_spec_ids(ids: &mut Vec<String>, rest: &str) -> Result<()> {
    if rest.trim().is_empty() {
        return Ok(());
    }
    for part in rest.split(',') {
        add_id(ids, part)?;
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

/// A tracker id: a letter, then letters or digits, with at least one hyphen.
fn ticket_id(id: &str) -> bool {
    if id.len() > 80 || !id.contains('-') {
        return false;
    }
    let mut chars = id.chars();
    if !chars.next().is_some_and(|c| c.is_ascii_alphabetic()) {
        return false;
    }
    let mut prev_hyphen = false;
    for c in chars {
        if c == '-' {
            if prev_hyphen {
                return false;
            }
            prev_hyphen = true;
        } else if c.is_ascii_alphanumeric() {
            prev_hyphen = false;
        } else {
            return false;
        }
    }
    !prev_hyphen
}

struct GrantRow {
    close: String,
    quote: String,
    at: String,
    via: String,
    commit: String,
}

fn grant_row(doc: &toml::Value, slug: &str) -> Option<GrantRow> {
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
        close: field("close"),
        quote: field("quote"),
        at: field("at"),
        via: crate::canonical_seat_name(&field("via")),
        commit: field("commit"),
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
    let held = crate::claim_holder(name)?;
    let slug = crate::canonical_seat_name(&held);
    if slug.is_empty() || slug == "runner" {
        bail!("pass a seat name, not {name:?}");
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

fn set_grant(
    doc: &mut toml::Value,
    slug: &str,
    close: &str,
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
    row.insert("close".into(), toml::Value::String(close.to_string()));
    row.insert("quote".into(), toml::Value::String(quote.to_string()));
    row.insert("at".into(), toml::Value::String(at.to_string()));
    row.insert("via".into(), toml::Value::String(via.to_string()));
    if let Some(commit) = commit {
        row.insert("commit".into(), toml::Value::String(commit.to_string()));
    } else {
        row.remove("commit");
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

fn commit_if_repo(path: &Path, message: &str) -> Result<()> {
    let Some(root) = path.parent() else {
        return Ok(());
    };
    if !is_repo(root) {
        return Ok(());
    }
    let _held = crate::tracker_commit_lock(root);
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

    /// The first `seat add` of another name starts the list and names this
    /// seat. Adding this seat then works, even though the list omitted it.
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
        assert!(said.contains("`ljos seat add alice`"), "{said}");
        let back = super::add("alice").unwrap();
        assert!(back.contains("added alice"), "{back}");
        assert!(!back.contains("only listed seats"), "{back}");
        let err = crate::registered_seat("bob").unwrap_err().to_string();
        assert!(err.contains("`ljos seat add bob`"), "{err}");
        assert!(err.contains("nothing was written"), "{err}");
    }

    /// Adding another name while this seat is off the list is `seat-unlisted`.
    /// The line names the file and still says to add this seat first.
    #[test]
    fn an_unlisted_seat_that_adds_another_name_is_seat_unlisted() {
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
        let err = super::add("dave").unwrap_err();
        let label = crate::policy_label::as_policy(&err).expect("a roster refusal is a label");
        assert_eq!(label.label, "seat-unlisted");
        let said = &label.detail;
        assert!(said.contains("vissue.toml"), "{said}");
        assert!(said.contains("`ljos seat add bob`"), "{said}");
        assert!(said.contains("then add dave"), "{said}");
        assert!(said.contains("Nothing was written"), "{said}");
        let roster = std::fs::read_to_string(root.join("vissue.toml")).unwrap();
        assert!(!roster.contains("dave"), "{roster}");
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
}
