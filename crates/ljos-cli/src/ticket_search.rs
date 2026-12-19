//! Tracker tickets on a `ljos search` page.
//!
//! The pack search ranks memories. A ticket lives in the tracker, so a
//! query that is the ticket's own title used to miss it and print
//! `Nothing relevant was found.` This module reads the tracker after that
//! ranking, on the word path and the encoder path alike.
//!
//! An exact title, or one a word or a typo away, stays first. That lead is
//! ordered by project only, so the equal-coverage keys apply to every other
//! row. When the tracker orders the page, every other row is ordered by
//! coverage, the sum of page-local `word_rank::idf` of the query terms it
//! covers. The printed text is the title. The id is the ticket id, which
//! `ljos recall` accepts.
//!
//! The encoder ranks a stored title, so `sign-in` sits next to every other
//! sign-in title. After the merge, an exact or near title stays first.
//! On equal coverage, this seat's rows come first, then a newer filing,
//! claim, or note from this seat, then a nearer project, then the earlier
//! order. A ticket this
//! seat filed, claimed, or noted, whose title, body or notes cover two
//! query terms, is added to the page by `ensure_matches`, and then it
//! competes on that coverage.
//!
//! A notes match covers every query word in one body, one logbook entry,
//! or one drawer, or in the title plus that unit. Words scattered across
//! separate notes do not. Coverage of that row reads the title plus that
//! one unit. A notes-band ticket from another seat ranks behind this
//! seat's rows and behind a memory or a title match.
//!
//! The seat's own project is the one `LJOS_PROJECT`, the checkout or
//! `vissue identity` names, and the repo it runs in. That project and a
//! project the query names are nearest, then a project the seat's facts
//! name, then any other. Among rows with the same coverage, the same seat
//! group and the same recency, a nearer project stays ahead of a farther
//! one. A ticket that misses a query word moves down in that earlier order.
//!
//! When a meaning search reorders the page, the line is `Closer rows come
//! first. Among equally close rows, this seat's rows come first.` On a
//! word page the CLI prints `The first row is the closest match.` An empty
//! tracker, or one that cannot be read, returns before that order, so
//! this seat's rows come first and the line is `This seat's rows come
//! first.`
//! `--as-of`, `--source-machine`, `--source-seat` and `--import-id`
//! skip this merge, so this seat's rows come first on those pages.
//!
//! A pack row with no `seat:` tag is this seat's memory: the pack stamps
//! another seat when the row is theirs. A ticket is not that store. Who
//! filed it, who holds or held the claim, and who wrote its notes are the
//! tracker facts, and a missing tag does not make another seat's ticket
//! this seat's. The one local case is a tracker whose `seats` roster names
//! only this seat. An empty roster is not that case: any seat may write.

#[cfg(test)]
use crate::word_rank::Have;
use crate::word_rank::{Cover, QueryTerms, TermBag};
use packset_client::Hit;
use std::collections::{BTreeMap, BTreeSet};
use vissue_core::views::IssueRec;

#[cfg(test)]
mod rank_tests;

/// How close a ticket is to the query. Earlier bands are printed first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Band {
    Exact,
    Near,
    Title,
    Notes,
}

struct Found {
    band: Band,
    hit: Hit,
}

/// Claim facts read with one ticket-search corpus.
///
/// A complete load can answer that a missing claim is not held without
/// spawning `vissue claims`. An incomplete load leaves that answer to the
/// existing command fallback.
#[derive(Debug, Default)]
pub struct LoadedClaims {
    by_id: BTreeMap<String, Claim>,
    complete: bool,
    /// The coverage order ran. False when the tracker was empty or could
    /// not be read, and when the query was empty.
    reordered: bool,
}

/// The claim on the heading search kept for one id.
#[derive(Debug)]
struct Claim {
    /// `:CLAIMED_BY:` as the heading writes it.
    holder: String,
    started: bool,
}

/// Who holds one ticket, as a [`LoadedClaims`] read it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LoadedClaim<'a> {
    /// The seat that asked.
    Seat,
    /// A holder that is not that seat, as the heading writes it. `LJOS_HOLD`
    /// or a runner record can still make it this conversation's holder.
    Other { holder: &'a str, started: bool },
    /// No live claim, and every tracker loaded.
    Free,
}

impl LoadedClaims {
    /// Whether [`merge`] ordered the page by coverage.
    #[must_use]
    pub fn reordered(&self) -> bool {
        self.reordered
    }

    pub(crate) fn claim(&self, id: &str, seat: &str) -> Option<LoadedClaim<'_>> {
        let seat = crate::canonical_seat_name(seat);
        match self.by_id.get(id) {
            Some(claim) if crate::canonical_seat_name(&claim.holder) == seat => {
                Some(LoadedClaim::Seat)
            }
            Some(claim) => Some(LoadedClaim::Other {
                holder: &claim.holder,
                started: claim.started,
            }),
            None if self.complete => Some(LoadedClaim::Free),
            None => None,
        }
    }
}

/// Insert tracker tickets that match `query`.
///
/// Exact and near titles go in front of the memories already ranked, so
/// they stay first after the limit cut. That lead is ordered by project
/// only, so the equal-coverage keys apply to every other row. When the
/// tracker orders the page, every other row is ordered by coverage, the
/// sum of page-local `word_rank::idf` of the query terms it covers. On
/// equal coverage this seat's rows come first, then a newer filing, claim,
/// or note from this seat, then a nearer project, then the earlier order.
/// `hits` is unchanged when the tracker has no match, or when it cannot
/// be read.
pub fn merge(hits: &mut Vec<Hit>, query: &str) -> LoadedClaims {
    let (records, mut claims) = tickets();
    claims.reordered = merge_records(hits, query, &records, Here::current);
    claims
}

/// This seat and the tracker it sits in, read only when a page is placed.
struct Here {
    mine: String,
    cwd: Option<std::path::PathBuf>,
    roster: Vec<String>,
    /// The project this seat names and the repo it sits in.
    home: Vec<String>,
}

impl Here {
    fn current() -> Self {
        Self {
            mine: crate::seat_name(),
            cwd: vissue_core::Layout::resolve(None, None)
                .ok()
                .map(|layout| layout.root().to_path_buf()),
            roster: crate::tracker_roster_names(),
            home: home_projects(),
        }
    }
}

/// `LJOS_PROJECT`, the checkout's project, or `vissue identity`, then the
/// name of the git checkout the seat runs in.
fn home_projects() -> Vec<String> {
    let mut home: Vec<String> = crate::seat_tracker_project().into_iter().collect();
    let repo = crate::process_cwd()
        .ok()
        .and_then(|cwd| crate::checkout_root(&cwd))
        .and_then(|top| {
            top.file_name()
                .map(|name| name.to_string_lossy().into_owned())
        });
    home.extend(repo);
    home
}

fn merge_records(
    hits: &mut Vec<Hit>,
    query: &str,
    records: &[IssueRec],
    here: impl FnOnce() -> Here,
) -> bool {
    if query.trim().is_empty() {
        return false;
    }
    let tickets = read_tickets(records, query);
    let mut found = collect_records(&tickets);
    if !found.is_empty() {
        let have: BTreeSet<String> = hits.iter().filter_map(|hit| hit.id.clone()).collect();
        found.retain(|row| row.hit.id.as_ref().is_none_or(|id| !have.contains(id)));
        if !found.is_empty() {
            let (mut front, mut back): (Vec<Found>, Vec<Found>) = found
                .into_iter()
                .partition(|row| matches!(row.band, Band::Exact | Band::Near));
            if hits.is_empty() {
                score_intrinsic(&mut front);
                score_intrinsic(&mut back);
            } else {
                let max = hits.iter().fold(0.0_f64, |top, hit| top.max(hit.score));
                let min = hits.iter().fold(f64::MAX, |low, hit| low.min(hit.score));
                lift(&mut front, max);
                sink(&mut back, min);
            }
            let mut merged = Vec::with_capacity(front.len() + hits.len() + back.len());
            merged.extend(front.into_iter().map(|row| row.hit));
            merged.append(hits);
            merged.extend(back.into_iter().map(|row| row.hit));
            *hits = merged;
        }
    }
    // The pack may already have returned these tickets, ranked by the
    // title embedding. Who filed, claimed, or noted them still has to
    // move them, including a match the title embedding never returned.
    place_rows(hits, &tickets, query, here)
}

fn score_intrinsic(rows: &mut [Found]) {
    for (index, row) in rows.iter_mut().enumerate() {
        let dropped = index as f64 * 0.01;
        row.hit.score = (intrinsic(row.band) - dropped).max(0.01);
    }
}

fn lift(rows: &mut [Found], max: f64) {
    let count = rows.len();
    for (index, row) in rows.iter_mut().enumerate() {
        row.hit.score = max + 0.01 * (count - index) as f64;
    }
}

fn sink(rows: &mut [Found], min: f64) {
    let mut score = (min - 0.01).max(0.01);
    for row in rows {
        row.hit.score = score;
        score = (score - 0.01).max(0.01);
    }
}

fn intrinsic(band: Band) -> f64 {
    match band {
        Band::Exact => 1.0,
        Band::Near => 0.95,
        Band::Title => 0.70,
        Band::Notes => 0.45,
    }
}

/// One query, read once for every ticket on the page.
struct Asked {
    text: String,
    norm: String,
    /// Content words, each with its own terms and whether it is a word
    /// that labels titles rather than naming one.
    words: Vec<String>,
    word_terms: Vec<QueryTerms>,
    common: Vec<bool>,
    /// The terms of the content words joined, which a title one word
    /// shorter than the query must be inside.
    joined: TermBag,
    terms: QueryTerms,
    /// Per entry of `terms`, whether it is a generic word.
    generic: Vec<bool>,
}

impl Asked {
    /// `corpus` is every non-empty title, which is what makes a word
    /// common to all of them.
    fn new(query: &str, corpus: &[&TermBag]) -> Self {
        let text = query.trim().to_string();
        let words = content_words(&text);
        let word_terms: Vec<QueryTerms> = words.iter().map(|word| QueryTerms::of(word)).collect();
        let common = words
            .iter()
            .zip(&word_terms)
            .map(|(word, terms)| {
                listed_common(word)
                    || (corpus.len() >= 2 && corpus.iter().all(|title| terms.any_in(*title)))
            })
            .collect();
        let joined = TermBag::of(&words.join(" "));
        let terms = QueryTerms::of(&text);
        let generic = terms
            .written()
            .map(crate::word_rank::generic_term)
            .collect();
        Self {
            norm: norm(&text),
            text,
            words,
            word_terms,
            common,
            joined,
            terms,
            generic,
        }
    }
}

/// What the page reads about one ticket, worked out once.
struct Ticket<'r> {
    rec: &'r IssueRec,
    facts: Facts,
    band: Option<Band>,
    /// Query terms the title, body and notes cover.
    cover: usize,
    /// Every covered query term is a generic word, and there is one.
    generic: bool,
    /// The title, body and notes cover every query term.
    full: bool,
    /// The query names the ticket's project.
    named: bool,
    /// Title plus the body, logbook entry, or drawer that covers the most
    /// query words. A notes-band row is scored from this text.
    best: String,
}

impl Ticket<'_> {
    /// Two query terms, or a title band. One shared generic word is not a match.
    fn query_match(&self) -> bool {
        self.cover >= 2 || self.band.is_some()
    }

    fn lead_title(&self) -> bool {
        matches!(self.band, Some(Band::Exact | Band::Near))
    }
}

fn read_tickets<'r>(records: &'r [IssueRec], query: &str) -> Vec<Ticket<'r>> {
    let titles: Vec<Option<TermBag>> = records
        .iter()
        .map(|rec| {
            let title = rec.heading.title.trim();
            (!title.is_empty()).then(|| TermBag::of(title))
        })
        .collect();
    let corpus: Vec<&TermBag> = titles.iter().flatten().collect();
    let asked = Asked::new(query, &corpus);
    let total = asked.terms.written().count();
    let query_bag = TermBag::of(&asked.text);
    let queries: Vec<&QueryTerms> = std::iter::once(&asked.terms)
        .chain(&asked.word_terms)
        .collect();
    let mut blob = Cover::of(&queries);
    let mut named: BTreeMap<&str, bool> = BTreeMap::new();
    records
        .iter()
        .zip(&titles)
        .map(|(rec, title_bag)| {
            let project = rec.project.as_str();
            let named = *named
                .entry(project)
                .or_insert_with(|| QueryTerms::of(project).any_in(&query_bag));
            let title = rec.heading.title.trim();
            let (notes_hit, best) = notes_unit(&asked, title, &rec.heading, &mut blob);
            blob.clear();
            blob.read(title);
            each_note(&rec.heading, |text| blob.read(text));
            let band = title_bag
                .as_ref()
                .and_then(|bag| band_title(&asked, title, bag))
                .or_else(|| notes_hit.then_some(Band::Notes));
            let mut cover = 0;
            let mut generic = true;
            for (hit, generic_term) in asked.terms.hits(&blob).zip(&asked.generic) {
                if hit {
                    cover += 1;
                    generic &= *generic_term;
                }
            }
            Ticket {
                rec,
                facts: facts_of(rec),
                band,
                cover,
                generic: cover > 0 && generic,
                full: total > 0 && cover == total,
                named,
                best,
            }
        })
        .collect()
}

fn collect_records(tickets: &[Ticket<'_>]) -> Vec<Found> {
    let mut found = Vec::new();
    for ticket in tickets {
        let title = ticket.rec.heading.title.trim();
        let id = ticket.rec.heading.id.trim();
        if title.is_empty() || id.is_empty() {
            continue;
        }
        let Some(band) = ticket.band else {
            continue;
        };
        found.push(Found {
            band,
            hit: Hit {
                id: Some(id.to_string()),
                text: title.to_string(),
                score: intrinsic(band),
                kind: "ticket".to_string(),
                ts: None,
                entities: vec![format!("issue:{id}")],
                ballots: None,
                of: None,
                rerank_score: None,
                labels: Vec::new(),
            },
        });
    }
    found.sort_by(|a, b| a.band.cmp(&b.band).then_with(|| a.hit.id.cmp(&b.hit.id)));
    found
}

fn tickets() -> (Vec<IssueRec>, LoadedClaims) {
    let Ok(layout) = vissue_core::Layout::resolve(None, None) else {
        return (Vec::new(), LoadedClaims::default());
    };
    if layout.require_tracker().is_err() {
        return (Vec::new(), LoadedClaims::default());
    }
    let (layouts, mut complete) = match vissue_core::Router::load(layout.clone()) {
        Ok(router) => (
            router
                .unique_layouts()
                .into_iter()
                .cloned()
                .collect::<Vec<_>>(),
            true,
        ),
        Err(_) => (vec![layout], false),
    };
    let mut out = Vec::new();
    let mut claims = BTreeMap::new();
    let mut seen = BTreeSet::new();
    for layout in &layouts {
        let records = match vissue_core::catalog::load_recs(layout) {
            Ok(records) => records,
            Err(_) => {
                complete = false;
                continue;
            }
        };
        for rec in records {
            if rec.heading.id.is_empty() {
                continue;
            }
            // A repeated id keeps its first heading, and the claim is that
            // heading's, not another heading's with the same id.
            if seen.insert(rec.heading.id.clone()) {
                if let Some(holder) = rec.heading.claimed_by() {
                    claims.insert(
                        rec.heading.id.clone(),
                        Claim {
                            holder: holder.to_string(),
                            started: rec.heading.state == "STARTED",
                        },
                    );
                }
                out.push(rec);
            }
        }
    }
    (
        out,
        LoadedClaims {
            by_id: claims,
            complete,
            reordered: false,
        },
    )
}

/// The body, each logbook note and each drawer, trimmed. After the title,
/// that is what a lexical match reads, one line each.
fn each_note(heading: &vissue_core::IssueHeading, mut each: impl FnMut(&str)) {
    each(heading.body.trim());
    for entry in &heading.logbook {
        if entry.is_bookkeeping() {
            continue;
        }
        if let Some(text) = crate::logbook_text(entry) {
            each(text.trim());
        }
    }
    for drawer in &heading.extra_drawers {
        each(drawer.trim());
    }
}

fn joined_notes(heading: &vissue_core::IssueHeading) -> String {
    let mut notes = String::new();
    each_note(heading, |text| {
        if text.is_empty() {
            return;
        }
        if !notes.is_empty() {
            notes.push('\n');
        }
        notes.push_str(text);
    });
    notes
}

/// Title, body and logbook notes, which is what a lexical match reads.
fn match_text(rec: &IssueRec) -> String {
    let notes = joined_notes(&rec.heading);
    let title = rec.heading.title.trim();
    if notes.is_empty() {
        title.to_string()
    } else {
        format!("{title}\n{notes}")
    }
}

#[cfg(test)]
fn notes_text(heading: &vissue_core::IssueHeading) -> String {
    joined_notes(heading)
}

#[cfg(test)]
fn search_blob(rec: &IssueRec) -> String {
    match_text(rec)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TouchKind {
    Filed,
    Claim,
    Note,
}

struct Touch {
    seat: String,
    /// Later is larger. A missing stamp is zero.
    when: i64,
    kind: TouchKind,
}

struct Facts {
    touches: Vec<Touch>,
}

impl Facts {
    fn owns(&self, mine: &str) -> bool {
        let mine = crate::canonical_seat_name(mine);
        !mine.is_empty() && self.touches.iter().any(|touch| touch.seat == mine)
    }

    fn recency(&self, mine: &str) -> i64 {
        let mine = crate::canonical_seat_name(mine);
        self.touches
            .iter()
            .filter(|touch| touch.seat == mine)
            .map(|touch| touch.when)
            .max()
            .unwrap_or(0)
    }

    /// The seat to show when this seat has no part in the ticket.
    ///
    /// A note outweighs a claim or a filing when it is the later fact.
    /// Among notes, the newest one weighs the most.
    fn other_seat(&self, mine: &str) -> Option<String> {
        if self.owns(mine) {
            return None;
        }
        let notes = self
            .touches
            .iter()
            .filter(|touch| touch.kind == TouchKind::Note);
        notes
            .max_by_key(|touch| touch.when)
            .or_else(|| self.touches.iter().max_by_key(|touch| touch.when))
            .map(|touch| touch.seat.clone())
    }

    fn names_other(&self, mine: &str) -> bool {
        let mine = crate::canonical_seat_name(mine);
        self.touches.iter().any(|touch| touch.seat != mine)
    }
}

fn named_seat(raw: &str) -> Option<String> {
    let seat = crate::canonical_seat_name(raw);
    (!seat.is_empty()).then_some(seat)
}

fn facts_of(rec: &IssueRec) -> Facts {
    let mut touches = Vec::new();
    if let Some(seat) = rec.heading.claimed_by().and_then(named_seat) {
        touches.push(Touch {
            seat,
            when: stamp_ord(rec.heading.claimed_at().unwrap_or("")),
            kind: TouchKind::Claim,
        });
    }
    for entry in &rec.heading.logbook {
        let Some(text) = crate::logbook_text(entry) else {
            continue;
        };
        let when = stamp_ord(&entry.timestamp);
        if let Some(seat) = released_holder(&text) {
            touches.push(Touch {
                seat,
                when,
                kind: TouchKind::Claim,
            });
            continue;
        }
        let Some((verb, seat)) = crate::parse_logbook_act(&format!("- {text}")) else {
            continue;
        };
        let Some(seat) = named_seat(&seat) else {
            continue;
        };
        let verb = verb.to_ascii_lowercase();
        let kind = if verb.starts_with("noted") {
            TouchKind::Note
        } else if verb.starts_with("filed") {
            TouchKind::Filed
        } else if verb.starts_with("claimed") || verb.starts_with("released") {
            TouchKind::Claim
        } else {
            continue;
        };
        touches.push(Touch { seat, when, kind });
    }
    Facts { touches }
}

/// `claim released: WHO held since ...` names the seat that held the claim.
fn released_holder(text: &str) -> Option<String> {
    let rest = text.trim().strip_prefix("claim released:")?.trim();
    let who = rest.split_whitespace().next().unwrap_or("");
    named_seat(who)
}

/// Digits of an org stamp, date then clock, so a later note sorts higher.
fn stamp_ord(ts: &str) -> i64 {
    let stamp = ts.trim().trim_matches(|ch| ch == '[' || ch == ']');
    let mut date = 0_i64;
    let mut digits = 0_u32;
    for ch in stamp.chars() {
        if digits == 8 {
            break;
        }
        if ch.is_ascii_digit() {
            date = date * 10 + i64::from(ch as u8 - b'0');
            digits += 1;
        }
    }
    if digits < 8 {
        return 0;
    }
    let clock = stamp.split_whitespace().find_map(|token| {
        let (hour, minute) = token.split_once(':')?;
        let hour = hour.parse::<i64>().ok()?;
        let minute = minute.get(..2)?.parse::<i64>().ok()?;
        Some(hour * 100 + minute)
    });
    date * 10_000 + clock.unwrap_or(0)
}

struct Scope {
    cwd: Option<std::path::PathBuf>,
    /// Projects this seat has filed, claimed, or noted, lowercased.
    projects: BTreeSet<String>,
    /// The roster names this seat and nobody else.
    solo: bool,
    /// The project this seat names and the repo it sits in.
    home: Vec<String>,
}

fn in_home(rec: &IssueRec, scope: &Scope) -> bool {
    let name = rec.project.trim();
    !name.is_empty()
        && scope
            .home
            .iter()
            .any(|project| project.trim().eq_ignore_ascii_case(name))
}

/// How far a ticket's project is from this seat. 0 is the seat's own
/// project or repo, or a project the query names. 1 is a project the
/// seat's facts name, and 2 is any other project. `anchored` says some
/// ticket on the tracker is 0; without one, a project the facts name is 0.
fn project_rank(rec: &IssueRec, scope: &Scope, named: bool, anchored: bool) -> u8 {
    if named || in_home(rec, scope) {
        0
    } else if in_working_project(rec, scope) {
        u8::from(anchored)
    } else {
        2
    }
}

/// The ticket rows [`weigh_projects`] moved out of their groups.
struct Weighed {
    /// This seat's own tickets that miss a query word, outside its nearest
    /// project. On equal coverage they stay ahead of another seat's rows.
    owned: Vec<Hit>,
    /// Other tickets that miss a query word, outside the nearest project.
    far: Vec<Hit>,
}

/// Another project weighs less than this seat's own. Within each group a
/// ticket in a nearer project comes first. A ticket outside the nearest
/// project that misses a query word leaves its group. That order is the
/// earlier order an equal-coverage tie keeps. The matching owned bucket
/// comes before this seat's memories, and only the weak owned bucket
/// follows those memories.
///
/// `judge` gives a ticket row its [`project_rank`] and whether it covers
/// every query word. Other rows are left in place.
fn weigh_projects(
    lead: &mut [Hit],
    owned: &mut Vec<Hit>,
    open: &mut Vec<Hit>,
    away: &mut Vec<Hit>,
    judge: impl Fn(&Hit) -> Option<(u8, bool)>,
) -> Weighed {
    let rank = |hit: &Hit| judge(hit).map_or(0, |(rank, _)| rank);
    let strong = |hit: &Hit| judge(hit).is_none_or(|(rank, full)| rank == 0 || full);
    lead.sort_by_key(&rank);
    let split = |rows: &mut Vec<Hit>| {
        let (mut keep, weak): (Vec<Hit>, Vec<Hit>) = rows.drain(..).partition(&strong);
        keep.sort_by_key(&rank);
        *rows = keep;
        weak
    };
    let owned = split(owned);
    let mut far = split(open);
    far.extend(split(away));
    Weighed { owned, far }
}

fn scope_of(tickets: &[Ticket<'_>], here: &Here) -> Scope {
    let mut projects = BTreeSet::new();
    for ticket in tickets {
        if ticket.facts.owns(&here.mine) {
            let name = ticket.rec.project.trim().to_lowercase();
            if !name.is_empty() {
                projects.insert(name);
            }
        }
    }
    let mine = crate::canonical_seat_name(&here.mine);
    let solo = here.roster.len() == 1
        && here
            .roster
            .iter()
            .any(|seat| crate::canonical_seat_name(seat) == mine);
    Scope {
        cwd: here.cwd.clone(),
        projects,
        solo,
        home: here.home.clone(),
    }
}

fn in_cwd(scope: &Scope, path: &std::path::Path) -> bool {
    scope
        .cwd
        .as_ref()
        .is_some_and(|root| path.starts_with(root))
}

fn in_working_project(rec: &IssueRec, scope: &Scope) -> bool {
    let name = rec.project.trim();
    !name.is_empty()
        && scope
            .projects
            .iter()
            .any(|project| project.eq_ignore_ascii_case(name))
}

/// The roster names only this seat, the ticket is in that tracker, and no
/// fact names another seat. That is the untagged ticket that is local.
fn solo_local(rec: &IssueRec, scope: &Scope, facts: &Facts, mine: &str) -> bool {
    scope.solo && in_cwd(scope, &rec.path) && !facts.names_other(mine)
}

fn has_seat_tag(hit: &Hit) -> bool {
    hit.entities.iter().any(|tag| tag.starts_with("seat:"))
}

fn set_seat(hit: &mut Hit, seat: &str) {
    let seat = seat.trim();
    if seat.is_empty() {
        return;
    }
    hit.entities.retain(|tag| !tag.starts_with("seat:"));
    hit.entities.push(format!("seat:{seat}"));
}

fn is_ticket_hit(hit: &Hit) -> bool {
    hit.kind == "ticket"
}

/// The first ticket with each id.
fn by_id<'t, 'r>(tickets: &'t [Ticket<'r>]) -> BTreeMap<&'r str, &'t Ticket<'r>> {
    let mut map = BTreeMap::new();
    for ticket in tickets {
        map.entry(ticket.rec.heading.id.as_str()).or_insert(ticket);
    }
    map
}

/// The facts of the last ticket with each id.
fn facts_by_id<'t>(tickets: &'t [Ticket<'_>]) -> BTreeMap<&'t str, &'t Facts> {
    tickets
        .iter()
        .map(|ticket| (ticket.rec.heading.id.as_str(), &ticket.facts))
        .collect()
}

/// Another project's ticket that only shares words such as docs, release, or video.
fn unrelated_generic(ticket: &Ticket<'_>, scope: &Scope) -> bool {
    if in_working_project(ticket.rec, scope) {
        return false;
    }
    // No project from this seat's own facts: the tracker under the working
    // directory is the repo it is searching, and a ticket there is not an
    // unrelated project.
    if scope.projects.is_empty() && in_cwd(scope, &ticket.rec.path) {
        return false;
    }
    ticket.generic
}

fn hit_for(rec: &IssueRec) -> Hit {
    let id = rec.heading.id.trim();
    Hit {
        id: Some(id.to_string()),
        text: rec.heading.title.trim().to_string(),
        score: intrinsic(Band::Notes),
        kind: "ticket".to_string(),
        ts: None,
        entities: vec![format!("issue:{id}")],
        ballots: None,
        of: None,
        rerank_score: None,
        labels: Vec::new(),
    }
}

/// Pull in a match the encoder did not return: a ticket this seat filed,
/// claimed, or noted, or one in a project those facts name.
fn ensure_matches(hits: &mut Vec<Hit>, tickets: &[Ticket<'_>], mine: &str, scope: &Scope) {
    let have: BTreeSet<String> = hits
        .iter()
        .filter_map(|hit| hit.id.as_deref().map(str::to_string))
        .collect();
    let mut extra = Vec::new();
    for ticket in tickets {
        let id = ticket.rec.heading.id.trim();
        if id.is_empty() || have.contains(id) || !ticket.query_match() {
            continue;
        }
        if ticket.facts.owns(mine) || in_working_project(ticket.rec, scope) {
            extra.push(hit_for(ticket.rec));
        }
    }
    hits.extend(extra);
}

fn stamp_ticket(hit: &mut Hit, rec: &IssueRec, facts: &Facts, scope: &Scope, mine: &str) {
    if !is_ticket_hit(hit) {
        return;
    }
    if facts.owns(mine) || solo_local(rec, scope, facts, mine) {
        set_seat(hit, mine);
        return;
    }
    if has_seat_tag(hit) {
        return;
    }
    if let Some(seat) = facts.other_seat(mine) {
        set_seat(hit, &seat);
    }
}

fn demote_unrelated(rows: &mut Vec<Hit>, index: &BTreeMap<&str, &Ticket<'_>>, scope: &Scope) {
    let mut keep = Vec::new();
    let mut sink = Vec::new();
    for hit in rows.drain(..) {
        let ticket = hit.id.as_deref().and_then(|id| index.get(id).copied());
        let generic =
            ticket.is_some_and(|ticket| is_ticket_hit(&hit) && unrelated_generic(ticket, scope));
        if generic {
            sink.push(hit);
        } else {
            keep.push(hit);
        }
    }
    keep.extend(sink);
    *rows = keep;
}

/// Query terms `text` covers. [`Cover`] skips a token that cannot match,
/// which is how a long log stays cheap.
fn covered_in(query: &QueryTerms, text: &str) -> Vec<String> {
    let one = [query];
    let mut cover = Cover::of(&one);
    cover.read(text);
    query.covered(&cover)
}

/// Query terms one row covers. A memory reads its text. A ticket reads its
/// title, body and notes, except a notes-band ticket, which reads the title
/// plus the one unit that covers the most query words.
fn hit_terms(query: &QueryTerms, hit: &Hit, index: &BTreeMap<&str, &Ticket<'_>>) -> Vec<String> {
    if is_ticket_hit(hit) {
        if let Some(ticket) = hit.id.as_deref().and_then(|id| index.get(id).copied()) {
            if ticket.band == Some(Band::Notes) {
                return covered_in(query, &ticket.best);
            }
            return covered_in(query, &match_text(ticket.rec));
        }
    }
    covered_in(query, &hit.text)
}

/// Sum of IDF for each covered query term. `n` is the number of rows on
/// the page, and document frequency is how many of those rows cover the term.
fn idf_weights(covered: &[Vec<String>]) -> Vec<f64> {
    let n = covered.len() as f64;
    let mut df = BTreeMap::<&str, usize>::new();
    for row in covered {
        let mut seen = BTreeSet::new();
        for term in row {
            if seen.insert(term.as_str()) {
                *df.entry(term.as_str()).or_insert(0) += 1;
            }
        }
    }
    covered
        .iter()
        .map(|row| {
            let mut seen = BTreeSet::new();
            let mut sum = 0.0;
            for term in row {
                if seen.insert(term.as_str()) {
                    sum += crate::word_rank::idf(n, df.get(term.as_str()).copied().unwrap_or(0));
                }
            }
            sum
        })
        .collect()
}

fn coverage_by_id(
    query: &str,
    hits: &[Hit],
    index: &BTreeMap<&str, &Ticket<'_>>,
) -> BTreeMap<String, f64> {
    let asked = QueryTerms::of(query);
    let covered: Vec<Vec<String>> = hits
        .iter()
        .map(|hit| hit_terms(&asked, hit, index))
        .collect();
    let weights = idf_weights(&covered);
    let mut by_id = BTreeMap::new();
    for (hit, weight) in hits.iter().zip(weights) {
        if let Some(id) = hit.id.clone() {
            by_id.insert(id, weight);
        }
    }
    by_id
}

/// Exact and near titles stay first. That lead is ordered by project only,
/// so the equal-coverage keys apply to every other row. When the tracker
/// orders the page, every other row is ordered by coverage, the sum of
/// page-local `word_rank::idf` of the query terms it covers. Foreign notes-band
/// tickets sort behind those rows. On equal
/// coverage this seat's rows come first, then a newer filing, claim, or
/// note from this seat, then a nearer project, then the earlier order.
/// Owned rows are sorted by weight, recency, then id before that stable
/// sort.
///
/// An untagged ticket is not this seat's, unless the tracker roster names
/// only this seat. On equal coverage a strong untagged ticket sits before
/// a row that names another seat. An untagged weak ticket moves into group
/// 2 with the other seats. A nearer project stays ahead of a farther one
/// when the coverage, the seat group and the recency are equal. A ticket
/// that misses a query word moves down in that earlier order; see
/// [`weigh_projects`].
fn place_rows(
    hits: &mut Vec<Hit>,
    tickets: &[Ticket<'_>],
    query: &str,
    here: impl FnOnce() -> Here,
) -> bool {
    if tickets.is_empty() {
        return false;
    }
    let here = here();
    let mine = here.mine.as_str();
    let scope = scope_of(tickets, &here);
    ensure_matches(hits, tickets, mine, &scope);
    if hits.is_empty() {
        return false;
    }
    let index = by_id(tickets);
    let known = facts_by_id(tickets);
    for hit in hits.iter_mut() {
        let Some(id) = hit.id.as_deref() else {
            continue;
        };
        let Some(ticket) = index.get(id).copied() else {
            continue;
        };
        let Some(facts) = known.get(id).copied() else {
            continue;
        };
        stamp_ticket(hit, ticket.rec, facts, &scope, mine);
    }
    let weights = coverage_by_id(query, hits, &index);
    let weight = |hit: &Hit| -> f64 {
        hit.id
            .as_deref()
            .and_then(|id| weights.get(id))
            .copied()
            .unwrap_or(0.0)
    };
    let recency = |hit: &Hit| {
        hit.id
            .as_deref()
            .and_then(|id| known.get(id))
            .map(|facts| facts.recency(mine))
            .unwrap_or(0)
    };
    let mut lead = Vec::new();
    let mut owned = Vec::new();
    let mut home = Vec::new();
    let mut open = Vec::new();
    let mut away = Vec::new();
    for hit in hits.drain(..) {
        let ticket = hit.id.as_deref().and_then(|id| index.get(id).copied());
        let facts = hit.id.as_deref().and_then(|id| known.get(id).copied());
        if ticket.is_some_and(Ticket::lead_title) {
            lead.push(hit);
        } else if ticket.is_some_and(|ticket| {
            facts.is_some_and(|facts| facts.owns(mine)) && ticket.query_match()
        }) {
            owned.push(hit);
        } else if is_ticket_hit(&hit) {
            if crate::other_seat(&hit.entities, mine).is_some() {
                away.push(hit);
            } else if ticket.is_some_and(|ticket| {
                facts.is_some_and(|facts| solo_local(ticket.rec, &scope, facts, mine))
            }) {
                home.push(hit);
            } else {
                open.push(hit);
            }
        } else if crate::other_seat(&hit.entities, mine).is_some() {
            away.push(hit);
        } else {
            home.push(hit);
        }
    }
    owned.sort_by(|left, right| {
        weight(right)
            .total_cmp(&weight(left))
            .then_with(|| recency(right).cmp(&recency(left)))
            .then_with(|| left.id.cmp(&right.id))
    });
    demote_unrelated(&mut open, &index, &scope);
    demote_unrelated(&mut away, &index, &scope);
    let anchored = tickets
        .iter()
        .any(|ticket| ticket.named || in_home(ticket.rec, &scope));
    let weighed = if anchored || !scope.projects.is_empty() {
        weigh_projects(&mut lead, &mut owned, &mut open, &mut away, |hit| {
            let ticket = hit.id.as_deref().and_then(|id| index.get(id).copied())?;
            is_ticket_hit(hit).then(|| {
                (
                    project_rank(ticket.rec, &scope, ticket.named, anchored),
                    ticket.full,
                )
            })
        })
    } else {
        Weighed {
            owned: Vec::new(),
            far: Vec::new(),
        }
    };
    let mut tail = Vec::with_capacity(
        owned.len()
            + home.len()
            + weighed.owned.len()
            + open.len()
            + away.len()
            + weighed.far.len(),
    );
    // 0 is this seat, 1 is open, 2 is another seat. Equal coverage keeps
    // that order, which is the order the buckets already have.
    for hit in owned {
        tail.push((0u8, hit));
    }
    for hit in home {
        tail.push((0, hit));
    }
    for hit in weighed.owned {
        tail.push((0, hit));
    }
    for hit in open {
        tail.push((1, hit));
    }
    for hit in away {
        tail.push((2, hit));
    }
    for hit in weighed.far {
        tail.push((2, hit));
    }
    // A notes-band ticket from another seat stays behind this seat's rows
    // and behind a memory or a title match. Coverage of one note does not
    // put it ahead of those rows.
    let foreign_notes = |hit: &Hit| -> bool {
        let Some(id) = hit.id.as_deref() else {
            return false;
        };
        let Some(ticket) = index.get(id).copied() else {
            return false;
        };
        ticket.band == Some(Band::Notes)
            && is_ticket_hit(hit)
            && crate::other_seat(&hit.entities, mine).is_some()
    };
    tail.sort_by(|left, right| {
        u8::from(foreign_notes(&left.1))
            .cmp(&u8::from(foreign_notes(&right.1)))
            .then_with(|| weight(&right.1).total_cmp(&weight(&left.1)))
            .then_with(|| left.0.cmp(&right.0))
            .then_with(|| recency(&right.1).cmp(&recency(&left.1)))
    });
    let mut ordered = Vec::with_capacity(lead.len() + tail.len());
    ordered.extend(lead);
    ordered.extend(tail.into_iter().map(|(_, hit)| hit));
    *hits = ordered;
    true
}

#[cfg(test)]
fn band(query: &str, title: &str, notes: &str, corpus: &[&str]) -> Option<Band> {
    let bags: Vec<TermBag> = corpus.iter().map(|title| TermBag::of(title)).collect();
    let corpus: Vec<&TermBag> = bags.iter().collect();
    let asked = Asked::new(query, &corpus);
    let title = title.trim();
    let blob = TermBag::of(&format!("{title}\n{notes}"));
    band_with(&asked, title, &TermBag::of(title), &blob)
}

/// `title` is trimmed. `title_bag` is its terms. Exact, near and title
/// bands read the title only.
fn band_title(asked: &Asked, title: &str, title_bag: &TermBag) -> Option<Band> {
    if asked.text.is_empty() || title.is_empty() {
        return None;
    }
    let title_norm = norm(title);
    if asked.norm == title_norm {
        return Some(Band::Exact);
    }
    if near(asked, title, &title_norm) {
        return Some(Band::Near);
    }
    if asked.words.is_empty() {
        return None;
    }
    // One query word is the subject. Two shared words name the ticket.
    // A longer query that shares only one common word does not: `update`
    // is in many titles, and `kiln` is not.
    let shared: Vec<usize> = (0..asked.words.len())
        .filter(|&index| asked.word_terms[index].any_in(title_bag))
        .collect();
    let title_hit = if asked.words.len() == 1 {
        !shared.is_empty()
    } else if shared.len() >= 2 {
        true
    } else if let Some(&index) = shared.first() {
        !asked.common[index]
    } else {
        false
    };
    title_hit.then_some(Band::Title)
}

/// Whether every query word sits in one body, logbook entry, or drawer,
/// or in the title plus that unit. The text is the title plus the unit
/// that covers the most query words.
fn notes_unit(
    asked: &Asked,
    title: &str,
    heading: &vissue_core::IssueHeading,
    cover: &mut Cover,
) -> (bool, String) {
    let mut best_n = 0usize;
    let mut best = title.to_string();
    let mut matched = false;
    if asked.words.is_empty() {
        return (false, best);
    }
    each_note(heading, |unit| {
        if unit.is_empty() {
            return;
        }
        cover.clear();
        if !title.is_empty() {
            cover.read(title);
        }
        cover.read(unit);
        let n = asked
            .word_terms
            .iter()
            .filter(|terms| terms.any_in(cover))
            .count();
        if n > best_n {
            best_n = n;
            best = if title.is_empty() {
                unit.to_string()
            } else {
                format!("{title}\n{unit}")
            };
        }
        matched |= n == asked.words.len();
    });
    (matched, best)
}

/// `title` is trimmed. `title_bag` is its terms, and `blob` is the terms
/// of one text the notes band may read. The joined-note tests use this.
/// A search reads each unit instead.
#[cfg(test)]
fn band_with(asked: &Asked, title: &str, title_bag: &TermBag, blob: &impl Have) -> Option<Band> {
    if let Some(band) = band_title(asked, title, title_bag) {
        return Some(band);
    }
    if asked.text.is_empty() || title.is_empty() || asked.words.is_empty() {
        return None;
    }
    asked
        .word_terms
        .iter()
        .all(|terms| terms.any_in(blob))
        .then_some(Band::Notes)
}

/// Words that label a ticket without naming its subject. One of them,
/// shared with a longer query, is not a title match.
const COMMON_TITLE: &[&str] = &[
    "add", "change", "fix", "make", "new", "note", "set", "update", "use", "work", "issue",
    "ticket", "file", "search", "find", "show", "list", "run", "check", "help", "need", "thing",
    "item", "task", "page", "line", "text", "name", "type", "way", "time", "user", "data", "code",
    "info", "please", "also", "just", "more",
];

/// A word on [`COMMON_TITLE`], or a form of one. A word in every title is
/// common too: [`Asked::new`] checks that against the corpus once.
fn listed_common(word: &str) -> bool {
    COMMON_TITLE
        .iter()
        .any(|item| word.eq_ignore_ascii_case(item) || crate::word_rank::shares_term(word, item))
}

/// Same content words, one content word apart, or a short typo.
/// The two norms are [`norm`] of the query and the title.
///
/// Each title word is read once, so a long query against a long title is
/// one pass over the title and not one per pair of words.
fn near(asked: &Asked, title: &str, title_norm: &str) -> bool {
    let title_words = title_words(title);
    if asked.words.is_empty() || title_words.is_empty() {
        return false;
    }
    if same_words(asked, &title_words) || one_word_apart(asked, &title_words) {
        return true;
    }
    typo_near(&asked.norm, title_norm)
}

/// A content word of a title, with its own terms and the terms it holds.
struct TitleWord<'t> {
    word: &'t str,
    terms: QueryTerms,
    bag: TermBag,
}

/// The [`content_words`] of `title`, each analyzed once.
fn title_words(title: &str) -> Vec<TitleWord<'_>> {
    title
        .split_whitespace()
        .filter_map(|word| {
            let terms = QueryTerms::of(word);
            if terms.is_empty() {
                return None;
            }
            let bag = TermBag::of(word);
            terms.any_in(&bag).then_some(TitleWord { word, terms, bag })
        })
        .collect()
}

/// Every query word is covered by some title word, and the counts match.
fn same_words(asked: &Asked, title: &[TitleWord<'_>]) -> bool {
    asked.words.len() == title.len()
        && asked
            .word_terms
            .iter()
            .all(|terms| title.iter().any(|have| terms.any_in(&have.bag)))
}

/// The shorter side has three or more words, the longer one more, and
/// every shorter word is in the longer side.
fn one_word_apart(asked: &Asked, title: &[TitleWord<'_>]) -> bool {
    let (query, titled) = (asked.words.len(), title.len());
    let (short, long) = if query <= titled {
        (query, titled)
    } else {
        (titled, query)
    };
    if short < 3 || long - short != 1 {
        return false;
    }
    if query <= titled {
        let joined: Vec<&str> = title.iter().map(|word| word.word).collect();
        let blob = TermBag::of(&joined.join(" "));
        asked.word_terms.iter().all(|terms| terms.any_in(&blob))
    } else {
        title.iter().all(|word| word.terms.any_in(&asked.joined))
    }
}

/// Both texts are already [`norm`]ed.
fn typo_near(query: &str, title: &str) -> bool {
    let (n, m) = (query.chars().count(), title.chars().count());
    let short = n.min(m);
    short >= 12 && n.abs_diff(m) <= 2 && edit_within(query, title, 2)
}

fn norm(text: &str) -> String {
    text.split_whitespace()
        .map(|word| {
            word.chars()
                .filter(|ch| ch.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect::<String>()
        })
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn content_words(text: &str) -> Vec<String> {
    text.split_whitespace()
        .filter(|word| crate::word_rank::shares_term(word, word))
        .map(str::to_string)
        .collect()
}

/// The band `read_tickets` stores for each ticket, in tracker order, and
/// the title plus the unit that covers the most query words. One pass
/// builds the title corpus. The current analyzer decides, even inside a
/// test that has selected the older one.
#[cfg(test)]
fn bands_of(records: &[IssueRec], query: &str) -> Vec<(String, Option<Band>, String)> {
    crate::word_rank::without_old_terms(|| {
        let titles: Vec<&str> = records
            .iter()
            .map(|rec| rec.heading.title.trim())
            .filter(|title| !title.is_empty())
            .collect();
        let bags: Vec<TermBag> = titles.iter().map(|title| TermBag::of(title)).collect();
        let corpus: Vec<&TermBag> = bags.iter().collect();
        let asked = Asked::new(query, &corpus);
        let queries: Vec<&QueryTerms> = std::iter::once(&asked.terms)
            .chain(&asked.word_terms)
            .collect();
        let mut cover = Cover::of(&queries);
        records
            .iter()
            .map(|rec| {
                let title = rec.heading.title.trim();
                let title_bag = TermBag::of(title);
                let (notes_hit, best) = notes_unit(&asked, title, &rec.heading, &mut cover);
                let band = band_title(&asked, title, &title_bag)
                    .or_else(|| notes_hit.then_some(Band::Notes));
                (rec.heading.id.clone(), band, best)
            })
            .collect()
    })
}

fn edit_within(left: &str, right: &str, max: usize) -> bool {
    let left: Vec<char> = left.chars().collect();
    let right: Vec<char> = right.chars().collect();
    let n = left.len();
    let m = right.len();
    if n.abs_diff(m) > max || n > 512 || m > 512 {
        return false;
    }
    let mut prev: Vec<usize> = (0..=m).collect();
    let mut curr = vec![0; m + 1];
    for i in 1..=n {
        curr[0] = i;
        let mut row_min = curr[0];
        for j in 1..=m {
            let cost = usize::from(left[i - 1] != right[j - 1]);
            curr[j] = (prev[j] + 1).min(curr[j - 1] + 1).min(prev[j - 1] + cost);
            row_min = row_min.min(curr[j]);
        }
        if row_min > max {
            return false;
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[m] <= max
}

#[cfg(test)]
mod tests {
    use super::{band, stamp_ord, Band};

    const TITLE: &str = "GPRidge narrated video set";
    const NOTES: &str = "Milestone: the ridge walk is filmed.";

    fn at(query: &str, title: &str, notes: &str) -> Option<Band> {
        band(query, title, notes, &[title])
    }

    #[test]
    fn a_title_match_outranks_notes_and_an_unrelated_query_misses() {
        let _env_read = crate::test_env_read_lock();
        assert_eq!(at(TITLE, TITLE, NOTES), Some(Band::Exact));
        assert_eq!(
            at("gpridge narrated video set", TITLE, NOTES),
            Some(Band::Exact)
        );
        assert_eq!(
            at("the GPRidge narrated video set", TITLE, NOTES),
            Some(Band::Near)
        );
        assert_eq!(at("GPRidge narrated video", TITLE, NOTES), Some(Band::Near));
        assert_eq!(at("narrated video", TITLE, NOTES), Some(Band::Title));
        assert_eq!(at("GPRidge", TITLE, NOTES), Some(Band::Title));
        assert_eq!(
            at("GPRidge video narration", TITLE, NOTES),
            Some(Band::Near)
        );
        assert_eq!(
            at("gpridge VIDEO Narration", TITLE, NOTES),
            Some(Band::Near)
        );
        assert_eq!(at("narrate", TITLE, NOTES), Some(Band::Title));
        assert_eq!(at("videos", TITLE, NOTES), Some(Band::Title));
        assert_eq!(at("kiln", "Fire the kiln", ""), Some(Band::Title));
        assert_eq!(at("milestone filmed", TITLE, NOTES), Some(Band::Notes));
        assert_eq!(at("zzzznotaword", TITLE, NOTES), None);
        assert_eq!(at("the", TITLE, NOTES), None);
    }

    /// Titles a person would file. `update`, `note` and `fix` show up on
    /// more than one, and they do not name the work.
    #[test]
    fn a_single_common_word_is_not_a_title_match() {
        let _env_read = crate::test_env_read_lock();
        let corpus = [
            "Update the mailbox index",
            "Update the docs site",
            "Add a note to the readme",
            "Fix the parser timeout",
            "Fire the kiln overnight",
            "GPRidge narrated video set",
        ];
        let hit = |query: &str, title: &str| band(query, title, "", &corpus);
        assert_eq!(hit("update the note about search", corpus[0]), None);
        assert_eq!(hit("update the note about search", corpus[2]), None);
        assert_eq!(hit("please fix the glaze", corpus[3]), None);
        assert_eq!(hit("kiln overnight", corpus[4]), Some(Band::Title));
        assert_eq!(
            hit("update the kiln temperature", corpus[4]),
            Some(Band::Title)
        );
        assert_eq!(hit("update the kiln temperature", corpus[0]), None);
        assert_eq!(hit("parser timeout", corpus[3]), Some(Band::Title));
        assert_eq!(hit("GPRidge", corpus[5]), Some(Band::Title));
        assert_eq!(hit("update", corpus[0]), Some(Band::Title));
    }

    #[test]
    fn a_later_note_stamp_sorts_above_an_older_one() {
        let _env_read = crate::test_env_read_lock();
        assert!(stamp_ord("[2026-11-16 Mon 18:30]") > stamp_ord("[2026-11-01 Sun 09:00]"));
        assert_eq!(stamp_ord("not a stamp"), 0);
        assert_eq!(stamp_ord(""), 0);
    }

    fn filed(id: &str, title: &str, body: &str, notes: &[&str]) -> vissue_core::views::IssueRec {
        use std::path::PathBuf;
        use vissue_core::views::IssueRec;
        use vissue_core::{IssueHeading, LogEntry};
        let logbook = notes
            .iter()
            .enumerate()
            .map(|(index, text)| LogEntry {
                timestamp: format!("[2026-11-0{} Sun 09:00]", index + 1),
                from_state: None,
                to_state: None,
                note: Some((*text).to_string()),
                raw: None,
            })
            .collect();
        IssueRec {
            project: "ljos".to_string(),
            heading: IssueHeading {
                id: id.to_string(),
                title: title.to_string(),
                state: "TODO".to_string(),
                priority: 'B',
                properties: std::collections::BTreeMap::new(),
                org_tags: Vec::new(),
                statistics: None,
                property_order: Vec::new(),
                extra_drawers: Vec::new(),
                body: body.to_string(),
                logbook,
                line_start: 0,
                line_end: 0,
            },
            path: PathBuf::from("/srv/tracker/ljos/issues.org"),
            tag_settings: vissue_core::org::TagSettings::default(),
        }
    }

    fn band_of(records: &[vissue_core::views::IssueRec], query: &str, id: &str) -> Option<Band> {
        super::read_tickets(records, query)
            .into_iter()
            .find(|ticket| ticket.rec.heading.id == id)
            .and_then(|ticket| ticket.band)
    }

    #[test]
    fn notes_band_needs_every_word_in_one_unit() {
        let _env_read = crate::test_env_read_lock();
        let scattered = filed(
            "scattered",
            "Quarterly planning",
            "",
            &[
                "relayed the draft",
                "approval is pending",
                "tag the release",
            ],
        );
        assert_ne!(
            band_of(&[scattered], "relayed approval tag", "scattered"),
            Some(Band::Notes)
        );
        let one_note = filed(
            "one-note",
            "Quarterly planning",
            "",
            &["relayed approval tag for the kiln"],
        );
        assert_eq!(
            band_of(&[one_note], "relayed approval tag", "one-note"),
            Some(Band::Notes)
        );
        let body = filed(
            "in-body",
            "Quarterly planning",
            "relayed approval tag for the kiln",
            &[],
        );
        assert_eq!(
            band_of(&[body], "relayed approval tag", "in-body"),
            Some(Band::Notes)
        );
        let with_title = filed(
            "with-title",
            "Update the checklist",
            "",
            &["relayed approval landed"],
        );
        assert_eq!(
            band_of(&[with_title], "update relayed approval", "with-title"),
            Some(Band::Notes)
        );
        let split = filed(
            "split",
            "Update the checklist",
            "",
            &["relayed the draft", "approval landed"],
        );
        assert_ne!(
            band_of(&[split], "update relayed approval", "split"),
            Some(Band::Notes)
        );
    }

    #[test]
    fn a_foreign_notes_ticket_does_not_outrank_this_seat() {
        let _env_read = crate::test_env_read_lock();
        let own = filed("own-1", "Relayed approval checklist", "", &["filed by ada"]);
        let mut foreign = filed(
            "foreign-1",
            "Quarterly planning",
            "",
            &["relayed approval tag for the kiln", "filed by bao"],
        );
        foreign.project = "kiln".to_string();
        let records = [own, foreign];
        let mut hits = vec![packset_client::Hit {
            id: Some("mem".to_string()),
            text: "relayed approval for the seat".to_string(),
            score: 0.5,
            kind: "lesson".to_string(),
            ts: None,
            entities: Vec::new(),
            ballots: None,
            of: None,
            rerank_score: None,
            labels: Vec::new(),
        }];
        super::merge_records(&mut hits, "relayed approval tag", &records, || {
            super::Here {
                mine: "ada".to_string(),
                cwd: None,
                roster: vec!["ada".to_string(), "bao".to_string()],
                home: Vec::new(),
            }
        });
        let at = |id: &str| {
            hits.iter()
                .position(|hit| hit.id.as_deref() == Some(id))
                .expect(id)
        };
        assert!(at("mem") < at("foreign-1"), "{hits:?}");
        assert!(at("own-1") < at("foreign-1"), "{hits:?}");
        assert_eq!(
            band_of(&records, "relayed approval tag", "foreign-1"),
            Some(Band::Notes)
        );
    }

    /// A notes-band ticket whose logbook names no seat is ordered by weight.
    /// It is not another seat's row. The same words with `filed by bao` are.
    #[test]
    fn a_notes_ticket_with_no_seat_is_not_foreign() {
        let _env_read = crate::test_env_read_lock();
        let seatless = filed(
            "seatless",
            "Quarterly planning",
            "",
            &["relayed approval tag for the kiln"],
        );
        let mut bao = filed(
            "bao-notes",
            "Quarterly planning",
            "",
            &["relayed approval tag for the kiln", "filed by bao"],
        );
        bao.project = "kiln".to_string();
        let records = [seatless, bao];
        let mut hits = vec![packset_client::Hit {
            id: Some("mem".to_string()),
            text: "relayed approval for the seat".to_string(),
            score: 0.5,
            kind: "lesson".to_string(),
            ts: None,
            entities: Vec::new(),
            ballots: None,
            of: None,
            rerank_score: None,
            labels: Vec::new(),
        }];
        super::merge_records(&mut hits, "relayed approval tag", &records, || {
            super::Here {
                mine: "ada".to_string(),
                cwd: None,
                roster: vec!["ada".to_string(), "bao".to_string()],
                home: Vec::new(),
            }
        });
        let at = |id: &str| {
            hits.iter()
                .position(|hit| hit.id.as_deref() == Some(id))
                .expect(id)
        };
        assert_eq!(
            band_of(&records, "relayed approval tag", "seatless"),
            Some(Band::Notes)
        );
        assert_eq!(
            band_of(&records, "relayed approval tag", "bao-notes"),
            Some(Band::Notes)
        );
        assert!(
            at("seatless") < at("mem"),
            "a notes ticket that names no seat was pushed behind the memory: {hits:?}"
        );
        assert!(
            at("mem") < at("bao-notes"),
            "a notes ticket that names bao was not behind the memory: {hits:?}"
        );
        assert!(
            at("seatless") < at("bao-notes"),
            "the seatless notes ticket did not stay ahead of bao: {hits:?}"
        );
    }
}
