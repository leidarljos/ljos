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
    let (items, mut claims) = tickets();
    claims.reordered = merge_items(hits, query, &items, Here::current);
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

#[cfg(test)]
fn merge_records(
    hits: &mut Vec<Hit>,
    query: &str,
    records: &[IssueRec],
    here: impl FnOnce() -> Here,
) -> bool {
    let items: Vec<TicketItem> = records.iter().map(TicketItem::from_rec).collect();
    merge_items(hits, query, &items, here)
}

fn merge_items(
    hits: &mut Vec<Hit>,
    query: &str,
    records: &[TicketItem],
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
    norm_chars: usize,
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
    #[cfg(test)]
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
        let normed = norm(&text);
        let norm_chars = normed.chars().count();
        Self {
            norm: normed,
            norm_chars,
            text,
            words,
            word_terms,
            common,
            joined,
            terms,
            generic,
        }
    }

    /// Build [`Asked`] directly from title strings, checking every query word
    /// in one short-circuiting pass over the titles instead of indexing each
    /// title into a [`TermBag`].
    fn new_from_titles(query: &str, records: &[TicketItem]) -> Self {
        let text = query.trim().to_string();
        let (words, word_terms): (Vec<String>, Vec<QueryTerms>) = text
            .split_whitespace()
            .filter_map(|word| {
                let terms = QueryTerms::of(word);
                word_has_own_term(word, &terms).then(|| (word.to_string(), terms))
            })
            .unzip();
        let non_empty = records.iter().filter(|rec| !rec.title.is_empty()).count();
        let mut common: Vec<bool> = words
            .iter()
            .zip(&word_terms)
            .map(|(word, terms)| listed_common_terms(word, terms))
            .collect();
        if non_empty >= 2 {
            let mut candidates: Vec<usize> = common
                .iter()
                .enumerate()
                .filter_map(|(idx, &is_common)| (!is_common).then_some(idx))
                .collect();
            if !candidates.is_empty() {
                let refs: Vec<&QueryTerms> =
                    candidates.iter().map(|&idx| &word_terms[idx]).collect();
                let mut cover = Cover::of(&refs);
                for rec in records.iter().filter(|rec| !rec.title.is_empty()) {
                    cover.clear();
                    cover.read(&rec.title);
                    candidates.retain(|&idx| word_terms[idx].any_in(&cover));
                    if candidates.is_empty() {
                        break;
                    }
                }
                for idx in candidates {
                    common[idx] = true;
                }
            }
        }
        let joined = TermBag::of(&words.join(" "));
        let terms = QueryTerms::of(&text);
        let generic = terms
            .written()
            .map(crate::word_rank::generic_term)
            .collect();
        let normed = norm(&text);
        let norm_chars = normed.chars().count();
        Self {
            norm: normed,
            norm_chars,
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

/// Compact pre-extracted tracker ticket fields used by search and cached per
/// project on disk so unchanged projects are never re-parsed from org files.
#[derive(Clone)]
struct TicketItem {
    id: String,
    project: String,
    path: std::path::PathBuf,
    title: String,
    claimed_by: Option<String>,
    started: bool,
    facts: Facts,
    units: Vec<String>,
}

impl TicketItem {
    fn from_rec(rec: &IssueRec) -> Self {
        let mut units = Vec::new();
        each_note(&rec.heading, |text| {
            if !text.is_empty() {
                units.push(text.to_string());
            }
        });
        Self {
            id: rec.heading.id.clone(),
            project: rec.project.clone(),
            path: rec.path.clone(),
            title: rec.heading.title.trim().to_string(),
            claimed_by: rec.heading.claimed_by().map(str::to_string),
            started: rec.heading.state == "STARTED",
            facts: facts_of(rec),
            units,
        }
    }

    fn match_text(&self) -> String {
        if self.units.is_empty() {
            return self.title.clone();
        }
        let mut out = String::with_capacity(
            self.title.len() + self.units.iter().map(|u| u.len() + 1).sum::<usize>(),
        );
        out.push_str(&self.title);
        for unit in &self.units {
            out.push('\n');
            out.push_str(unit);
        }
        out
    }
}

/// What the page reads about one ticket, worked out once.
struct Ticket<'r> {
    rec: &'r TicketItem,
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

fn read_tickets<'r>(records: &'r [TicketItem], query: &str) -> Vec<Ticket<'r>> {
    let asked = Asked::new_from_titles(query, records);
    let total = asked.terms.written().count();
    let query_bag = TermBag::of(&asked.text);
    let queries: Vec<&QueryTerms> = std::iter::once(&asked.terms)
        .chain(&asked.word_terms)
        .collect();
    let mut blob = Cover::of(&queries);
    let mut unit_cover = Cover::of(&queries);
    let mut named: BTreeMap<&str, bool> = BTreeMap::new();
    records
        .iter()
        .map(|rec| {
            let project = rec.project.as_str();
            let named = *named
                .entry(project)
                .or_insert_with(|| QueryTerms::of(project).any_in(&query_bag));
            let title = rec.title.as_str();
            blob.clear();
            if !title.is_empty() {
                blob.read(title);
            }
            let title_band = band_title_cover(&asked, title, &blob);
            for unit in &rec.units {
                blob.read(unit);
            }
            let (band, best) = if let Some(b) = title_band {
                (Some(b), String::new())
            } else if !rec.units.is_empty()
                && !asked.words.is_empty()
                && asked.word_terms.iter().all(|terms| terms.any_in(&blob))
            {
                let (notes_hit, best) =
                    notes_unit_slices(&asked, title, &rec.units, &mut unit_cover);
                (
                    notes_hit.then_some(Band::Notes),
                    if notes_hit { best } else { String::new() },
                )
            } else {
                (None, String::new())
            };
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
        let title = ticket.rec.title.as_str();
        let id = ticket.rec.id.trim();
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

const TICKET_CACHE_MAGIC: &[u8; 8] = b"LJTKT001";

struct CachedProject {
    stamp: [u8; 32],
    tickets: Vec<TicketItem>,
}

fn ticket_cache_path(layout: &vissue_core::Layout) -> std::path::PathBuf {
    use sha2::{Digest, Sha256};
    let root = std::fs::canonicalize(layout.root()).unwrap_or_else(|_| layout.root().to_path_buf());
    let mut h = Sha256::new();
    h.update(root.as_os_str().as_encoded_bytes());
    h.update([0]);
    h.update(layout.prefix().as_bytes());
    h.update([0]);
    h.update(env!("CARGO_PKG_VERSION").as_bytes());
    let digest = hex::encode(&h.finalize()[..12]);
    crate::state_base_dir()
        .join("cache")
        .join(format!("tickets-{digest}.bin"))
}

fn hash_file_meta(
    h: &mut sha2::Sha256,
    label: &[u8],
    meta: &std::fs::Metadata,
    now_sec: i64,
    fresh: &mut bool,
) {
    use sha2::Digest;
    use std::os::unix::fs::MetadataExt as _;
    h.update(label);
    h.update([0]);
    h.update(meta.ino().to_le_bytes());
    h.update(meta.len().to_le_bytes());
    h.update(meta.mtime().to_le_bytes());
    h.update(meta.mtime_nsec().to_le_bytes());
    h.update(meta.ctime().to_le_bytes());
    h.update(meta.ctime_nsec().to_le_bytes());
    if (now_sec - meta.mtime()).abs() <= 1 || (now_sec - meta.ctime()).abs() <= 1 {
        *fresh = true;
    }
}

fn layout_setup_stamp(layout: &vissue_core::Layout, now_sec: i64) -> ([u8; 32], bool) {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    let mut fresh = false;
    for path in [
        layout.root().join("setup.org"),
        layout.root().join(layout.prefix()).join("setup.org"),
    ] {
        if let Ok(meta) = std::fs::metadata(&path) {
            if meta.is_file() {
                hash_file_meta(
                    &mut h,
                    path.as_os_str().as_encoded_bytes(),
                    &meta,
                    now_sec,
                    &mut fresh,
                );
            }
        }
    }
    (h.finalize().into(), fresh)
}

fn project_fingerprint(
    layout: &vissue_core::Layout,
    project: &str,
    shared_stamp: &[u8; 32],
    shared_fresh: bool,
    now_sec: i64,
) -> ([u8; 32], bool) {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(shared_stamp);
    let mut fresh = shared_fresh;
    let issues_path = layout.project_issues_path(project);
    if let Some(proj_dir) = issues_path.parent() {
        if let Ok(entries) = std::fs::read_dir(proj_dir) {
            let mut orgs: Vec<(std::ffi::OsString, std::fs::Metadata)> = entries
                .filter_map(|e| e.ok())
                .filter(|e| e.file_name().to_str().is_some_and(|n| n.ends_with(".org")))
                .filter_map(|e| {
                    let meta = std::fs::metadata(e.path()).ok()?;
                    meta.is_file().then_some((e.file_name(), meta))
                })
                .collect();
            orgs.sort_by(|a, b| a.0.cmp(&b.0));
            for (name, meta) in orgs {
                hash_file_meta(&mut h, name.as_encoded_bytes(), &meta, now_sec, &mut fresh);
            }
        }
        let ledger_dir = proj_dir.join("issues");
        if let Ok(entries) = std::fs::read_dir(&ledger_dir) {
            h.update(b"|issues|");
            let mut orgs: Vec<(std::ffi::OsString, std::fs::Metadata)> = entries
                .filter_map(|e| e.ok())
                .filter(|e| e.file_name().to_str().is_some_and(|n| n.ends_with(".org")))
                .filter_map(|e| {
                    let meta = std::fs::metadata(e.path()).ok()?;
                    meta.is_file().then_some((e.file_name(), meta))
                })
                .collect();
            orgs.sort_by(|a, b| a.0.cmp(&b.0));
            for (name, meta) in orgs {
                hash_file_meta(&mut h, name.as_encoded_bytes(), &meta, now_sec, &mut fresh);
            }
        }
    }
    (h.finalize().into(), fresh)
}

fn enc_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn enc_i64(out: &mut Vec<u8>, v: i64) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn enc_str(out: &mut Vec<u8>, s: &str) {
    enc_u32(out, u32::try_from(s.len()).unwrap_or(u32::MAX));
    out.extend_from_slice(s.as_bytes());
}

fn dec_u32(cur: &mut &[u8]) -> Option<u32> {
    if cur.len() < 4 {
        return None;
    }
    let (head, rest) = cur.split_at(4);
    *cur = rest;
    Some(u32::from_le_bytes(head.try_into().ok()?))
}

fn dec_i64(cur: &mut &[u8]) -> Option<i64> {
    if cur.len() < 8 {
        return None;
    }
    let (head, rest) = cur.split_at(8);
    *cur = rest;
    Some(i64::from_le_bytes(head.try_into().ok()?))
}

fn dec_str(cur: &mut &[u8]) -> Option<String> {
    let len = usize::try_from(dec_u32(cur)?).ok()?;
    if cur.len() < len {
        return None;
    }
    let (head, rest) = cur.split_at(len);
    *cur = rest;
    std::str::from_utf8(head).ok().map(str::to_string)
}

fn encode_ticket_cache(projects: &BTreeMap<String, CachedProject>) -> Vec<u8> {
    let mut out = Vec::with_capacity(65536);
    out.extend_from_slice(TICKET_CACHE_MAGIC);
    enc_u32(&mut out, u32::try_from(projects.len()).unwrap_or(u32::MAX));
    for (name, proj) in projects {
        enc_str(&mut out, name);
        out.extend_from_slice(&proj.stamp);
        enc_u32(
            &mut out,
            u32::try_from(proj.tickets.len()).unwrap_or(u32::MAX),
        );
        for item in &proj.tickets {
            enc_str(&mut out, &item.id);
            enc_str(&mut out, &item.project);
            enc_str(&mut out, &item.path.to_string_lossy());
            enc_str(&mut out, &item.title);
            let mut flags = u8::from(item.started);
            if item.claimed_by.is_some() {
                flags |= 2;
            }
            out.push(flags);
            if let Some(holder) = &item.claimed_by {
                enc_str(&mut out, holder);
            }
            enc_u32(
                &mut out,
                u32::try_from(item.facts.touches.len()).unwrap_or(u32::MAX),
            );
            for touch in &item.facts.touches {
                enc_str(&mut out, &touch.seat);
                enc_i64(&mut out, touch.when);
                let kind = match touch.kind {
                    TouchKind::Filed => 0u8,
                    TouchKind::Claim => 1u8,
                    TouchKind::Note => 2u8,
                };
                out.push(kind);
            }
            enc_u32(
                &mut out,
                u32::try_from(item.units.len()).unwrap_or(u32::MAX),
            );
            for unit in &item.units {
                enc_str(&mut out, unit);
            }
        }
    }
    out
}

fn decode_ticket_cache(bytes: &[u8]) -> Option<BTreeMap<String, CachedProject>> {
    if bytes.len() < 12 || &bytes[..8] != TICKET_CACHE_MAGIC {
        return None;
    }
    let mut cur = &bytes[8..];
    let proj_count = usize::try_from(dec_u32(&mut cur)?).ok()?;
    let mut out = BTreeMap::new();
    for _ in 0..proj_count {
        let name = dec_str(&mut cur)?;
        if cur.len() < 32 {
            return None;
        }
        let mut stamp = [0u8; 32];
        stamp.copy_from_slice(&cur[..32]);
        cur = &cur[32..];
        let ticket_count = usize::try_from(dec_u32(&mut cur)?).ok()?;
        let mut tickets = Vec::with_capacity(ticket_count);
        for _ in 0..ticket_count {
            let id = dec_str(&mut cur)?;
            let project = dec_str(&mut cur)?;
            let path = std::path::PathBuf::from(dec_str(&mut cur)?);
            let title = dec_str(&mut cur)?;
            let flags = *cur.first()?;
            cur = &cur[1..];
            let started = (flags & 1) != 0;
            let claimed_by = if (flags & 2) != 0 {
                Some(dec_str(&mut cur)?)
            } else {
                None
            };
            let touch_count = usize::try_from(dec_u32(&mut cur)?).ok()?;
            let mut touches = Vec::with_capacity(touch_count);
            for _ in 0..touch_count {
                let seat = dec_str(&mut cur)?;
                let when = dec_i64(&mut cur)?;
                let kind_byte = *cur.first()?;
                cur = &cur[1..];
                let kind = match kind_byte {
                    0 => TouchKind::Filed,
                    1 => TouchKind::Claim,
                    2 => TouchKind::Note,
                    _ => return None,
                };
                touches.push(Touch { seat, when, kind });
            }
            let unit_count = usize::try_from(dec_u32(&mut cur)?).ok()?;
            let mut units = Vec::with_capacity(unit_count);
            for _ in 0..unit_count {
                units.push(dec_str(&mut cur)?);
            }
            tickets.push(TicketItem {
                id,
                project,
                path,
                title,
                claimed_by,
                started,
                facts: Facts { touches },
                units,
            });
        }
        out.insert(name, CachedProject { stamp, tickets });
    }
    cur.is_empty().then_some(out)
}

fn load_layout_items(layout: &vissue_core::Layout) -> Result<Vec<TicketItem>, vissue_core::Error> {
    let projects = vissue_core::store::list_projects(layout)?;
    if projects.is_empty() {
        return Ok(Vec::new());
    }
    let now_sec = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0);
    let cache_path = ticket_cache_path(layout);
    let mut cached = crate::private_file::read_private_bytes(&cache_path)
        .and_then(|bytes| decode_ticket_cache(&bytes))
        .unwrap_or_default();
    let had_cache = !cached.is_empty();
    let (shared_stamp, shared_fresh) = layout_setup_stamp(layout, now_sec);

    let mut stamps: Vec<(String, [u8; 32], bool)> = Vec::with_capacity(projects.len());
    let mut stale: Vec<usize> = Vec::new();
    for (idx, project) in projects.iter().enumerate() {
        let (stamp, fresh) =
            project_fingerprint(layout, project, &shared_stamp, shared_fresh, now_sec);
        let hit = !fresh
            && cached
                .get(project)
                .is_some_and(|entry| entry.stamp == stamp);
        if !hit {
            stale.push(idx);
        }
        stamps.push((project.clone(), stamp, fresh));
    }

    let live_set: BTreeSet<&str> = projects.iter().map(String::as_str).collect();
    let removed_any = cached.keys().any(|k| !live_set.contains(k.as_str()));
    if removed_any {
        cached.retain(|k, _| live_set.contains(k.as_str()));
    }

    if stale.len() > 8 {
        let all = vissue_core::catalog::load_recs(layout)?;
        let mut by_proj: BTreeMap<String, Vec<TicketItem>> = BTreeMap::new();
        for rec in &all {
            by_proj
                .entry(rec.project.clone())
                .or_default()
                .push(TicketItem::from_rec(rec));
        }
        cached.clear();
        for (project, stamp, _) in &stamps {
            let tickets = by_proj.remove(project).unwrap_or_default();
            cached.insert(
                project.clone(),
                CachedProject {
                    stamp: *stamp,
                    tickets,
                },
            );
        }
        crate::write_private_cache(&cache_path, &encode_ticket_cache(&cached));
    } else if !stale.is_empty() {
        for idx in stale {
            let (project, stamp, _) = &stamps[idx];
            let recs = vissue_core::catalog::load_recs_for_project(layout, project)?;
            let tickets: Vec<TicketItem> = recs
                .iter()
                .filter(|rec| rec.project == *project)
                .map(TicketItem::from_rec)
                .collect();
            cached.insert(
                project.clone(),
                CachedProject {
                    stamp: *stamp,
                    tickets,
                },
            );
        }
        crate::write_private_cache(&cache_path, &encode_ticket_cache(&cached));
    } else if removed_any || !had_cache {
        crate::write_private_cache(&cache_path, &encode_ticket_cache(&cached));
    }

    let mut out = Vec::new();
    for (project, _, _) in &stamps {
        if let Some(entry) = cached.remove(project) {
            out.extend(entry.tickets);
        }
    }
    Ok(out)
}

fn tickets() -> (Vec<TicketItem>, LoadedClaims) {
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
        let records = match load_layout_items(layout) {
            Ok(records) => records,
            Err(_) => {
                complete = false;
                continue;
            }
        };
        for rec in records {
            if rec.id.is_empty() {
                continue;
            }
            // A repeated id keeps its first heading, and the claim is that
            // heading's, not another heading's with the same id.
            if seen.insert(rec.id.clone()) {
                if let Some(holder) = &rec.claimed_by {
                    claims.insert(
                        rec.id.clone(),
                        Claim {
                            holder: holder.clone(),
                            started: rec.started,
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

#[cfg(test)]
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
#[cfg(test)]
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

#[derive(Clone)]
struct Touch {
    seat: String,
    /// Later is larger. A missing stamp is zero.
    when: i64,
    kind: TouchKind,
}

#[derive(Clone)]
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

fn in_home_name(project: &str, scope: &Scope) -> bool {
    let name = project.trim();
    !name.is_empty()
        && scope
            .home
            .iter()
            .any(|project| project.trim().eq_ignore_ascii_case(name))
}

#[cfg(test)]
fn in_home(rec: &IssueRec, scope: &Scope) -> bool {
    in_home_name(&rec.project, scope)
}

/// How far a ticket's project is from this seat. 0 is the seat's own
/// project or repo, or a project the query names. 1 is a project the
/// seat's facts name, and 2 is any other project. `anchored` says some
/// ticket on the tracker is 0; without one, a project the facts name is 0.
fn project_rank_name(project: &str, scope: &Scope, named: bool, anchored: bool) -> u8 {
    if named || in_home_name(project, scope) {
        0
    } else if in_working_project_name(project, scope) {
        u8::from(anchored)
    } else {
        2
    }
}

#[cfg(test)]
fn project_rank(rec: &IssueRec, scope: &Scope, named: bool, anchored: bool) -> u8 {
    project_rank_name(&rec.project, scope, named, anchored)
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
        if ticket.rec.facts.owns(&here.mine) {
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

fn in_working_project_name(project: &str, scope: &Scope) -> bool {
    let name = project.trim();
    !name.is_empty()
        && scope
            .projects
            .iter()
            .any(|project| project.eq_ignore_ascii_case(name))
}

#[cfg(test)]
fn in_working_project(rec: &IssueRec, scope: &Scope) -> bool {
    in_working_project_name(&rec.project, scope)
}

/// The roster names only this seat, the ticket is in that tracker, and no
/// fact names another seat. That is the untagged ticket that is local.
fn solo_local_path(path: &std::path::Path, scope: &Scope, facts: &Facts, mine: &str) -> bool {
    scope.solo && in_cwd(scope, path) && !facts.names_other(mine)
}

#[cfg(test)]
fn solo_local(rec: &IssueRec, scope: &Scope, facts: &Facts, mine: &str) -> bool {
    solo_local_path(&rec.path, scope, facts, mine)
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
        map.entry(ticket.rec.id.as_str()).or_insert(ticket);
    }
    map
}

/// The facts of the last ticket with each id.
fn facts_by_id<'t>(tickets: &'t [Ticket<'_>]) -> BTreeMap<&'t str, &'t Facts> {
    tickets
        .iter()
        .map(|ticket| (ticket.rec.id.as_str(), &ticket.rec.facts))
        .collect()
}

/// Another project's ticket that only shares words such as docs, release, or video.
fn unrelated_generic(ticket: &Ticket<'_>, scope: &Scope) -> bool {
    if in_working_project_name(&ticket.rec.project, scope) {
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

fn hit_for_fields(id: &str, title: &str) -> Hit {
    let id = id.trim();
    Hit {
        id: Some(id.to_string()),
        text: title.trim().to_string(),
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

#[cfg(test)]
fn hit_for(rec: &IssueRec) -> Hit {
    hit_for_fields(&rec.heading.id, &rec.heading.title)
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
        let id = ticket.rec.id.trim();
        if id.is_empty() || have.contains(id) || !ticket.query_match() {
            continue;
        }
        if ticket.rec.facts.owns(mine) || in_working_project_name(&ticket.rec.project, scope) {
            extra.push(hit_for_fields(&ticket.rec.id, &ticket.rec.title));
        }
    }
    hits.extend(extra);
}

fn stamp_ticket_path(
    hit: &mut Hit,
    path: &std::path::Path,
    facts: &Facts,
    scope: &Scope,
    mine: &str,
) {
    if !is_ticket_hit(hit) {
        return;
    }
    if facts.owns(mine) || solo_local_path(path, scope, facts, mine) {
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

#[cfg(test)]
fn stamp_ticket(hit: &mut Hit, rec: &IssueRec, facts: &Facts, scope: &Scope, mine: &str) {
    stamp_ticket_path(hit, &rec.path, facts, scope, mine);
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
            return covered_in(query, &ticket.rec.match_text());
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
        stamp_ticket_path(hit, &ticket.rec.path, facts, &scope, mine);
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
                facts.is_some_and(|facts| solo_local_path(&ticket.rec.path, &scope, facts, mine))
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
        .any(|ticket| ticket.named || in_home_name(&ticket.rec.project, &scope));
    let weighed = if anchored || !scope.projects.is_empty() {
        weigh_projects(&mut lead, &mut owned, &mut open, &mut away, |hit| {
            let ticket = hit.id.as_deref().and_then(|id| index.get(id).copied())?;
            is_ticket_hit(hit).then(|| {
                (
                    project_rank_name(&ticket.rec.project, &scope, ticket.named, anchored),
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

/// Allocation-free check equivalent to `asked_norm == norm(title)`.
fn norm_eq(asked_norm: &str, title: &str) -> bool {
    let mut expected = asked_norm.chars();
    let mut emitted_word = false;
    for word in title.split_whitespace() {
        let mut word_started = false;
        for ch in word
            .chars()
            .filter(|ch| ch.is_alphanumeric())
            .flat_map(char::to_lowercase)
        {
            if !word_started {
                if emitted_word && expected.next() != Some(' ') {
                    return false;
                }
                word_started = true;
                emitted_word = true;
            }
            if expected.next() != Some(ch) {
                return false;
            }
        }
    }
    expected.next().is_none()
}

/// Allocation-free count equivalent to `norm(title).chars().count()`.
fn norm_char_count(title: &str) -> usize {
    let mut total = 0usize;
    let mut emitted_word = false;
    for word in title.split_whitespace() {
        let mut word_chars = 0usize;
        for ch in word.chars().filter(|ch| ch.is_alphanumeric()) {
            word_chars += ch.to_lowercase().count();
        }
        if word_chars > 0 {
            if emitted_word {
                total += 1;
            }
            total += word_chars;
            emitted_word = true;
        }
    }
    total
}

/// `title` is trimmed. `title_cover` already read `title`. Exact, near and
/// title bands read the title only, skipping normalization and per-word
/// analysis unless exact match, shared words, or edit-distance bounds allow one.
fn band_title_cover(asked: &Asked, title: &str, title_cover: &Cover) -> Option<Band> {
    if asked.text.is_empty() || title.is_empty() {
        return None;
    }
    if norm_eq(&asked.norm, title) {
        return Some(Band::Exact);
    }
    let mut shared_count = 0usize;
    let mut first_shared = 0usize;
    for (index, terms) in asked.word_terms.iter().enumerate() {
        if terms.any_in(title_cover) {
            if shared_count == 0 {
                first_shared = index;
            }
            shared_count += 1;
        }
    }
    let all_shared = shared_count == asked.words.len();
    if near_words_cover(asked, title, all_shared) {
        return Some(Band::Near);
    }
    if !asked.words.is_empty()
        && asked.norm_chars >= 12
        && title.len() >= asked.norm_chars.saturating_sub(2)
    {
        let m = norm_char_count(title);
        if m >= 12 && asked.norm_chars.abs_diff(m) <= 2 {
            let title_norm = norm(title);
            if typo_near(&asked.norm, &title_norm) && !title_content_words(title).is_empty() {
                return Some(Band::Near);
            }
        }
    }
    if asked.words.is_empty() {
        return None;
    }
    // One query word is the subject. Two shared words name the ticket.
    // A longer query that shares only one common word does not: `update`
    // is in many titles, and `kiln` is not.
    let title_hit = if asked.words.len() == 1 {
        shared_count > 0
    } else if shared_count >= 2 {
        true
    } else if shared_count == 1 {
        !asked.common[first_shared]
    } else {
        false
    };
    title_hit.then_some(Band::Title)
}

/// `title` is trimmed. `title_bag` is its terms. Exact, near and title
/// bands read the title only.
#[cfg(test)]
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
fn notes_unit_slices(
    asked: &Asked,
    title: &str,
    units: &[String],
    cover: &mut Cover,
) -> (bool, String) {
    let mut best_n = 0usize;
    let mut best_idx: Option<usize> = None;
    let mut matched = false;
    if asked.words.is_empty() {
        return (false, title.to_string());
    }
    for (idx, unit) in units.iter().enumerate() {
        if unit.is_empty() {
            continue;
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
            best_idx = Some(idx);
        }
        matched |= n == asked.words.len();
    }
    let best = match best_idx {
        Some(idx) if title.is_empty() => units[idx].clone(),
        Some(idx) => format!("{title}\n{}", units[idx]),
        None => title.to_string(),
    };
    (matched, best)
}

#[cfg(test)]
fn notes_unit(
    asked: &Asked,
    title: &str,
    heading: &vissue_core::IssueHeading,
    cover: &mut Cover,
) -> (bool, String) {
    let mut units = Vec::new();
    each_note(heading, |unit| {
        if !unit.is_empty() {
            units.push(unit.to_string());
        }
    });
    notes_unit_slices(asked, title, &units, cover)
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
#[cfg(test)]
fn listed_common(word: &str) -> bool {
    COMMON_TITLE
        .iter()
        .any(|item| word.eq_ignore_ascii_case(item) || crate::word_rank::shares_term(word, item))
}

fn word_has_own_term(word: &str, terms: &QueryTerms) -> bool {
    if terms.is_empty() {
        return false;
    }
    let one = [terms];
    let mut cover = Cover::of(&one);
    cover.read(word);
    terms.any_in(&cover)
}

fn listed_common_terms(word: &str, terms: &QueryTerms) -> bool {
    if COMMON_TITLE
        .iter()
        .any(|item| word.eq_ignore_ascii_case(item))
    {
        return true;
    }
    if terms.is_empty() {
        return false;
    }
    let one = [terms];
    let mut cover = Cover::of(&one);
    COMMON_TITLE.iter().any(|item| {
        cover.clear();
        cover.read(item);
        terms.any_in(&cover)
    })
}

fn title_content_words(title: &str) -> Vec<(&str, QueryTerms)> {
    title
        .split_whitespace()
        .filter_map(|word| {
            let terms = QueryTerms::of(word);
            word_has_own_term(word, &terms).then_some((word, terms))
        })
        .collect()
}

/// [`Cover`]-based equivalent of `same_words(asked, &tw) || one_word_apart(asked, &tw)`.
fn near_words_cover(asked: &Asked, title: &str, all_shared: bool) -> bool {
    let q = asked.words.len();
    if q == 0 {
        return false;
    }
    let raw_words = title.split_whitespace().count();
    let can_same = all_shared && raw_words >= q;
    let can_longer = q >= 3 && raw_words > q;
    let can_shorter = q >= 4 && raw_words >= q - 1;
    if !can_same && !can_longer && !can_shorter {
        return false;
    }
    if !can_same && !can_longer {
        let mut titled = 0usize;
        for word in title.split_whitespace() {
            let terms = QueryTerms::of(word);
            if !word_has_own_term(word, &terms) {
                continue;
            }
            if !terms.any_in(&asked.joined) {
                return false;
            }
            titled += 1;
        }
        return titled >= 3 && q == titled + 1;
    }
    let tw = title_content_words(title);
    let titled = tw.len();
    if titled == 0 {
        return false;
    }
    if titled == q && all_shared {
        let refs: Vec<&QueryTerms> = asked.word_terms.iter().collect();
        let mut cover = Cover::of(&refs);
        let mut matched = vec![false; q];
        for (word, _) in &tw {
            cover.clear();
            cover.read(word);
            for (terms, hit) in asked.word_terms.iter().zip(&mut matched) {
                if !*hit && terms.any_in(&cover) {
                    *hit = true;
                }
            }
        }
        if matched.iter().all(|&hit| hit) {
            return true;
        }
    }
    if q >= 3 && titled == q + 1 {
        let joined = tw
            .iter()
            .map(|(word, _)| *word)
            .collect::<Vec<_>>()
            .join(" ");
        let refs: Vec<&QueryTerms> = asked.word_terms.iter().collect();
        let mut cover = Cover::of(&refs);
        cover.read(&joined);
        if asked.word_terms.iter().all(|terms| terms.any_in(&cover)) {
            return true;
        }
    } else if titled >= 3
        && q == titled + 1
        && tw.iter().all(|(_, terms)| terms.any_in(&asked.joined))
    {
        return true;
    }
    false
}

/// Same content words, one content word apart, or a short typo.
/// The two norms are [`norm`] of the query and the title.
///
/// Each title word is read once, so a long query against a long title is
/// one pass over the title and not one per pair of words.
#[cfg(test)]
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
#[cfg(test)]
struct TitleWord<'t> {
    word: &'t str,
    terms: QueryTerms,
    bag: TermBag,
}

/// The [`content_words`] of `title`, each analyzed once.
#[cfg(test)]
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
#[cfg(test)]
fn same_words(asked: &Asked, title: &[TitleWord<'_>]) -> bool {
    asked.words.len() == title.len()
        && asked
            .word_terms
            .iter()
            .all(|terms| title.iter().any(|have| terms.any_in(&have.bag)))
}

/// The shorter side has three or more words, the longer one more, and
/// every shorter word is in the longer side.
#[cfg(test)]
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

#[cfg(test)]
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
        let items: Vec<super::TicketItem> =
            records.iter().map(super::TicketItem::from_rec).collect();
        super::read_tickets(&items, query)
            .into_iter()
            .find(|ticket| ticket.rec.id == id)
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

    #[test]
    fn band_title_cover_matches_band_title_including_punctuation_exact() {
        let _env_read = crate::test_env_read_lock();
        let records = [
            filed("t-1", "ab", "", &[]),
            filed("t-2", "GPRidge narrated video set", "", &[]),
            filed("t-3", "Update the docs site", "", &[]),
            filed("t-4", "Quarterly planning", "relayed approval tag", &[]),
        ];
        for query in [
            "a-b",
            "gpridge narrated video set",
            "gpridge narated video set",
            "GPRidge narrated video",
            "update docs",
            "relayed approval tag",
            "zzzznotaword",
        ] {
            let expected = super::bands_of(&records, query);
            let items: Vec<super::TicketItem> =
                records.iter().map(super::TicketItem::from_rec).collect();
            let got: Vec<(String, Option<Band>)> = super::read_tickets(&items, query)
                .into_iter()
                .map(|t| (t.rec.id.clone(), t.band))
                .collect();
            let want: Vec<(String, Option<Band>)> =
                expected.into_iter().map(|(id, b, _)| (id, b)).collect();
            assert_eq!(got, want, "mismatch for query {query:?}");
        }
    }

    #[test]
    fn ticket_cache_serves_hits_and_invalidates_on_edit() {
        let _env = crate::test_env_lock();
        let root = tempfile::tempdir().unwrap();
        let home = root.path().join("home");
        let tracker = root.path().join("tracker");
        let alpha = tracker.join("Software/alpha");
        let beta = tracker.join("Software/beta");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&alpha).unwrap();
        std::fs::create_dir_all(&beta).unwrap();
        crate::change_mode(root.path(), 0o700).unwrap();
        crate::change_mode(&home, 0o700).unwrap();
        let saved_home = std::env::var_os("HOME");
        let saved_xdg = std::env::var_os("XDG_DATA_HOME");
        unsafe {
            std::env::set_var("HOME", &home);
            std::env::set_var("XDG_DATA_HOME", home.join(".local/share"));
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
        let board = |cat: &str, id: &str, title: &str| {
            format!(
                "#+TITLE: {cat} issues\n#+VISSUE: 1\n#+CATEGORY: {cat}\n#+TODO: TODO STARTED | DONE\n\n* TODO {title}\n:PROPERTIES:\n:ID: {id}\n:END:\n"
            )
        };
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            alpha.join("issues.org"),
            board("alpha", "alpha-1", "Original kiln title"),
        )
        .unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            beta.join("issues.org"),
            board("beta", "beta-1", "Beta glaze title"),
        )
        .unwrap();

        let layout = vissue_core::Layout::new(&tracker, "Software");
        let first = super::load_layout_items(&layout).unwrap();
        assert_eq!(first.len(), 2);
        assert!(super::ticket_cache_path(&layout).is_file());
        let second = super::load_layout_items(&layout).unwrap();
        assert_eq!(second.len(), 2);
        assert_eq!(
            second
                .iter()
                .find(|t| t.id == "alpha-1")
                .map(|t| t.title.as_str()),
            Some("Original kiln title")
        );

        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(
            alpha.join("issues.org"),
            board("alpha", "alpha-1", "Updated kiln title"),
        )
        .unwrap();
        let third = super::load_layout_items(&layout).unwrap();
        assert_eq!(
            third
                .iter()
                .find(|t| t.id == "alpha-1")
                .map(|t| t.title.as_str()),
            Some("Updated kiln title")
        );
        assert_eq!(
            third
                .iter()
                .find(|t| t.id == "beta-1")
                .map(|t| t.title.as_str()),
            Some("Beta glaze title")
        );

        unsafe {
            match saved_home {
                Some(v) => std::env::set_var("HOME", v),
                None => std::env::remove_var("HOME"),
            }
            match saved_xdg {
                Some(v) => std::env::set_var("XDG_DATA_HOME", v),
                None => std::env::remove_var("XDG_DATA_HOME"),
            }
        }
    }
}
