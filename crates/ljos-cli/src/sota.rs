//! Cross-habitat SOTA workflows:
//!
//! - [`audit_issue`]: end-to-end cryptographic provenance, lineage, ballot, and
//!   consensus verification over a single issue (`ljos audit`).
//! - [`collect_flow`]: unified engineering flow dashboard fusing `vissue`
//!   Kanban/Little's Law metrics and dependency-graph bottlenecks with
//!   `claimdag` CPM schedules and lease diagnostics (`ljos flow`).
//! - [`calibrate_dmi`]: ground-truth-free Determinant Mutual Information (DMI)
//!   peer prediction calibration (Kong, STOC 2020 / JACM 2024) via
//!   `ljos-consensus peer-score`.
//! - [`policy_explain`]: explainable argv policy inspection and SARIF 2.1.0
//!   export via `ljos-policyd explain`.
//! - [`doctor_json`]: structured JSON serialization of habitat health rows.
//! - [`pack_context_budget`] / [`trim_hook_context_to_budget`]: budgeted
//!   monotone submodular context packing (Leskovec et al. KDD 2007 CELF
//!   two-pass `(1 - 1/e)/2` approximation) for token-bounded hook injection.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    policyd_bin, raw_ballot_rows, run_captured, tracker_show_json, write_trust, Habitat, Trust,
    TRUST_FLOOR,
};

/// Verification outcome for one cited stored file on an issue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeedAuditRow {
    pub accession: String,
    pub evidence_ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lineage_ok: Option<bool>,
    pub ancestors: usize,
    pub missing_ancestors: usize,
    pub detail: String,
}

/// Cryptographic verification summary for a ticket's sealed `.srec` record store.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SealedAuditSummary {
    pub scope: String,
    pub ok: bool,
    pub encrypted_ticket: bool,
    pub locked: bool,
    pub records_checked: usize,
    pub active_secrets: usize,
    pub revoked_secrets: usize,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

/// End-to-end integrity, lineage, ballot, consensus, and sealed-record audit for one ticket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditReport {
    pub issue: String,
    pub title: String,
    pub state: String,
    pub deeds: Vec<DeedAuditRow>,
    pub ballots: usize,
    pub signed_ballots: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub consensus_winner: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub consensus_ok: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sealed: Option<SealedAuditSummary>,
    pub verdict: String,
    pub ok: bool,
    pub notes: Vec<String>,
}

/// Attach sealed `.srec` verification results onto an assembled [`AuditReport`],
/// updating the verdict and diagnostic notes.
pub fn attach_sealed_audit(report: &mut AuditReport, sealed: SealedAuditSummary) {
    for warn in &sealed.warnings {
        report.notes.push(format!("sealed: {warn}"));
    }
    for err in &sealed.errors {
        report.notes.push(format!("sealed: {err}"));
    }
    let failed = !sealed.ok || !sealed.errors.is_empty();
    if failed {
        report.verdict = "fail".to_string();
        report.ok = false;
    } else if sealed.locked || !sealed.warnings.is_empty() {
        if report.verdict == "pass" {
            report.verdict = "warn".to_string();
        }
    } else if sealed.records_checked > 0
        && report.verdict == "warn"
        && report.deeds.is_empty()
        && report.ballots == 0
    {
        report
            .notes
            .retain(|n| n != "No cited stored files or ballots recorded on this ticket.");
        report.verdict = "pass".to_string();
    }
    report.sealed = Some(sealed);
}

/// Assemble an [`AuditReport`] from already-collected habitat evidence.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn assemble_audit_report(
    issue: &str,
    title: &str,
    state: &str,
    deeds: Vec<DeedAuditRow>,
    ballots: usize,
    signed_ballots: usize,
    consensus_winner: Option<String>,
    consensus_ok: Option<bool>,
    mut notes: Vec<String>,
) -> AuditReport {
    let any_deed_failed = deeds
        .iter()
        .any(|row| !row.evidence_ok || row.lineage_ok == Some(false) || row.missing_ancestors > 0);
    let consensus_failed = consensus_ok == Some(false);
    let any_lineage_skipped = deeds.iter().any(|row| row.lineage_ok.is_none());

    if deeds.is_empty() && ballots == 0 && !consensus_failed {
        notes.push("No cited stored files or ballots recorded on this ticket.".to_string());
    }
    let unverified = signed_ballots < ballots;
    if unverified {
        notes.push(format!(
            "{} of {} ballot(s) lack a verified signature under a unique tracker pin.",
            ballots - signed_ballots,
            ballots
        ));
    }
    if any_lineage_skipped {
        notes.push(
            "Transitive lineage verification was unavailable for one or more cited files."
                .to_string(),
        );
    }

    let verdict = if any_deed_failed || consensus_failed {
        "fail"
    } else if (deeds.is_empty() && ballots == 0) || any_lineage_skipped || unverified {
        "warn"
    } else {
        "pass"
    };

    AuditReport {
        issue: issue.to_string(),
        title: title.to_string(),
        state: state.to_string(),
        deeds,
        ballots,
        signed_ballots,
        consensus_winner,
        consensus_ok,
        sealed: None,
        verdict: verdict.to_string(),
        ok: verdict != "fail",
        notes,
    }
}

fn verify_sealed_audit(
    issue: &str,
    sealed_meta: Option<&Value>,
    read_error: Option<String>,
) -> SealedAuditSummary {
    let scope = sealed_meta
        .and_then(|s| s["scope"].as_str())
        .unwrap_or("default")
        .to_string();
    let encrypted_ticket = sealed_meta
        .and_then(|s| s["encrypted_ticket"].as_bool())
        .unwrap_or(read_error.is_some());
    let locked = sealed_meta
        .and_then(|s| s["locked"].as_bool())
        .unwrap_or(false);
    let active_secrets = sealed_meta
        .and_then(|s| s["active_secrets"].as_u64())
        .unwrap_or(0) as usize;
    let revoked_secrets = sealed_meta
        .and_then(|s| s["revoked_secrets"].as_u64())
        .unwrap_or(0) as usize;

    let mut summary = match crate::run_vissue_raw(&["secret", "verify", issue, "--json"], None) {
        Ok(out) => match serde_json::from_slice::<Value>(&out.stdout) {
            Ok(v) => {
                let errors: Vec<String> = v["errors"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|e| e.as_str().map(str::to_string))
                    .collect();
                let warnings: Vec<String> = v["warnings"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|w| w.as_str().map(str::to_string))
                    .collect();
                let records_checked = v["records_checked"].as_u64().unwrap_or(0) as usize;
                let locked_records = v["locked_records"].as_u64().unwrap_or(0) as usize;
                let ok = out.status.success() && errors.is_empty();
                SealedAuditSummary {
                    scope,
                    ok,
                    encrypted_ticket,
                    locked: locked || locked_records > 0,
                    records_checked,
                    active_secrets,
                    revoked_secrets,
                    errors,
                    warnings,
                }
            }
            Err(err) => {
                let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                let detail = if stderr.is_empty() {
                    format!("secret verify output not JSON: {err}")
                } else {
                    format!("secret verify failed: {stderr}")
                };
                SealedAuditSummary {
                    scope,
                    ok: false,
                    encrypted_ticket,
                    locked,
                    records_checked: 0,
                    active_secrets,
                    revoked_secrets,
                    errors: vec![detail],
                    warnings: Vec::new(),
                }
            }
        },
        Err(err) => SealedAuditSummary {
            scope,
            ok: false,
            encrypted_ticket,
            locked,
            records_checked: 0,
            active_secrets,
            revoked_secrets,
            errors: vec![format!("secret verify could not run: {err:#}")],
            warnings: Vec::new(),
        },
    };
    if let Some(err) = read_error {
        summary.ok = false;
        if summary.errors.is_empty() {
            summary.errors.push(err);
        }
    }
    summary
}

/// Ask the tracker for a settled distribution and report its unique leader.
/// The gate checks the vote. A successful command alone does not describe it.
fn audit_choice(issue: &str, card: &Value, rows: &[Value]) -> Result<String> {
    let mut args = vec!["consensus", issue, "--gate", "--json"];
    let quorum = crate::card_quorum(card).map(|n| n.to_string());
    if let Some(n) = quorum.as_deref() {
        args.extend(["--quorum", n]);
    }
    let said = run_captured("vissue", &args)?;
    let value: Value = serde_json::from_str(&said.stdout).context("consensus output not JSON")?;
    let choices = value["choices"].as_array().context("missing choices")?;
    let weights = value["consensus"].as_array().context("no consensus")?;
    if value["settling"] != "agreed" || choices.is_empty() || choices.len() != weights.len() {
        bail!("no settled distribution");
    }
    let mut seen = BTreeSet::new();
    let mut high = 0.0;
    let mut total = 0.0;
    let mut winner = None;
    for (choice, weight) in choices.iter().zip(weights) {
        let name = choice.as_str().context("invalid choice")?;
        if name.trim().is_empty() || !seen.insert(name) || !rows.iter().any(|v| v["choice"] == name)
        {
            bail!("missing, repeated or unknown choice");
        }
        let score = weight.as_f64().context("invalid score")?;
        if !(0.0..=1.0).contains(&score) {
            bail!("invalid score");
        }
        total += score;
        if score > high {
            high = score;
            winner = Some(name);
        } else if (score - high).abs() <= f64::EPSILON {
            winner = None;
        }
    }
    if (total - 1.0).abs() > 1e-6 {
        bail!("invalid distribution");
    }
    winner
        .map(str::to_string)
        .context("no single leading choice")
}

/// A settled distribution need not satisfy the ticket's close rules.
/// Reuse the distinct-voter and objection checks for completed work.
/// A tagged solo close can have evidence without having a winning vote.
fn completed_choice(issue: &str, card: &Value, rows: &[Value]) -> Result<Option<String>> {
    use crate::CloseClass;

    let solo = crate::card_has_tag(card, crate::DOUBLE_CHECK_TAG)
        && !crate::is_decision(card)
        && crate::card_quorum(card).is_none_or(|n| n < 2);
    // A completed ticket need not record the closer. The identity of
    // the reader plays no part in the audit.
    let expected = match crate::classify_close_ballots(card, "", rows, &BTreeSet::new()) {
        CloseClass::UnderCount { .. } | CloseClass::OnlyCloser { .. } if solo => return Ok(None),
        class => crate::close_from_class(issue, class)?.choice,
    };
    let winner = audit_choice(issue, card, rows)?;
    if !expected.eq_ignore_ascii_case(&winner) {
        bail!("the reported choice differs from the counted ballots");
    }
    Ok(Some(winner))
}

fn select_sample(
    raw: &str,
    project: &str,
    round: std::num::NonZeroUsize,
) -> Result<Option<(String, usize)>> {
    #[derive(Deserialize)]
    struct Candidate {
        id: String,
        project: String,
        state: String,
    }

    let rows: Vec<Candidate> = serde_json::from_str(raw).context("audit: invalid sample list")?;
    let mut ids = BTreeSet::new();
    for row in rows {
        if row.project != project || row.state != "DONE" {
            bail!("audit: sample contains a ticket outside the requested project or state");
        }
        if row.id.is_empty()
            || row.id.starts_with('-')
            || row.id.chars().any(char::is_whitespace)
            || row.id.chars().any(char::is_control)
            || crate::project_name(&row.id).as_deref() != Ok(row.id.as_str())
            || !ids.insert(row.id)
        {
            bail!("audit: invalid or duplicate sample id");
        }
    }
    let count = ids.len();
    if count == 0 {
        return Ok(None);
    }
    let offset = (round.get() - 1) % count;
    Ok(ids.into_iter().nth(offset).map(|id| (id, count)))
}

/// Audit one completed, tagged ticket without claiming it or writing a ballot.
/// Rounds start at one. An unchanged set visits each id once before wrapping.
///
/// # Errors
///
/// An unknown project, an unreadable listing or a changed ticket stops the sample.
pub fn audit_sample(project: &str, round: std::num::NonZeroUsize) -> Result<Option<AuditReport>> {
    let project = crate::require_known_project(project)?;
    let raw = crate::tracker_listing(&[
        "list",
        "--project",
        &project,
        "--state",
        "DONE",
        "--tag",
        crate::DOUBLE_CHECK_TAG,
        "--json",
    ])?;
    let Some((issue, count)) = select_sample(&raw, &project, round)? else {
        return Ok(None);
    };
    let card = tracker_show_json(&issue)?;
    if card["id"] != issue
        || card["project"] != project
        || card["state"] != "DONE"
        || !crate::card_has_tag(&card, crate::DOUBLE_CHECK_TAG)
    {
        bail!("audit: the selected ticket changed or no longer qualifies. Read the list again.");
    }
    let mut report = audit_card(&issue, &card);
    report.notes.push(format!(
        "Sample round {round} from {count} double_check ticket(s) in {project}. Review the evidence independently."
    ));
    if report.deeds.is_empty() {
        report.notes.push("A solo close needs a cited deed.".into());
        report.verdict = "fail".into();
        report.ok = false;
    }
    Ok(Some(report))
}

/// Audit one issue across tracker metadata, `deedar` evidence & transitive
/// lineage, ballot signatures, and `vissue consensus`.
///
/// # Errors
///
/// The tracker cannot load `issue`.
pub fn audit_issue(issue: &str) -> Result<AuditReport> {
    let card = match tracker_show_json(issue) {
        Ok(card) => card,
        Err(err) => {
            if crate::sealed_dir_for(issue).is_some() {
                let mut report = assemble_audit_report(
                    issue,
                    "(unreadable sealed ticket)",
                    "SEALED",
                    Vec::new(),
                    0,
                    0,
                    None,
                    None,
                    vec![format!("sealed ticket failed to load: {err:#}")],
                );
                let summary = verify_sealed_audit(issue, None, Some(format!("{err:#}")));
                attach_sealed_audit(&mut report, summary);
                return Ok(report);
            }
            return Err(err).with_context(|| format!("audit: cannot read {issue}"));
        }
    };
    Ok(audit_card(issue, &card))
}

fn audit_card(issue: &str, card: &Value) -> AuditReport {
    let title = card["title"].as_str().unwrap_or("").to_string();
    let state = card["state"].as_str().unwrap_or("UNKNOWN").to_string();
    let accessions = crate::card_deed_ids(card);

    let mut deed_rows = Vec::with_capacity(accessions.len());
    for acc in accessions {
        let (evidence_ok, mut detail) = match run_captured("deedar", &["evidence", acc.as_str()]) {
            Ok(said) => {
                let summary = said
                    .stdout
                    .lines()
                    .next()
                    .unwrap_or("evidence intact")
                    .trim()
                    .to_string();
                (true, summary)
            }
            Err(err) => (false, format!("evidence failed: {err:#}")),
        };

        let (lineage_ok, ancestors, missing_ancestors) =
            match run_captured("deedar", &["lineage", acc.as_str(), "--verify", "--json"]) {
                Ok(said) => match serde_json::from_str::<Value>(&said.stdout) {
                    Ok(v) => {
                        let all_ok = v["all_verified"].as_bool().unwrap_or(false);
                        let nodes = v["nodes"].as_array().map_or(0, Vec::len);
                        let missing = v["missing_ancestors"].as_array().map_or(0, Vec::len);
                        let anc = nodes.saturating_sub(1);
                        if !all_ok || missing > 0 {
                            detail = format!(
                                "{detail}; lineage failed (ancestors={anc}, missing={missing})"
                            );
                        }
                        (Some(all_ok && missing == 0), anc, missing)
                    }
                    Err(_) => (None, 0, 0),
                },
                Err(_) => (None, 0, 0),
            };

        deed_rows.push(DeedAuditRow {
            accession: acc,
            evidence_ok,
            lineage_ok,
            ancestors,
            missing_ancestors,
            detail,
        });
    }

    let mut notes = Vec::new();
    let ballot_read = raw_ballot_rows(issue);
    let unreadable = ballot_read.is_err();
    let ballots_vec = match ballot_read {
        Ok(rows) => crate::panel_gate::counted_ballots(issue, &rows),
        Err(err) => {
            notes.push(format!("ballots unreadable: {err:#}"));
            Vec::new()
        }
    };
    let ballots = ballots_vec.len();
    let signed_ballots = if ballots == 0 {
        0
    } else {
        match crate::ballot_sig::pins_for_check_of(issue) {
            Ok((pins, _)) => crate::panel_gate::verified_signatures(
                issue,
                &ballots_vec,
                &crate::ballot_sig::notes_of(card),
                &pins,
            ),
            Err(err) => {
                notes.push(format!("Could not read the ticket's signing pins: {err:#}"));
                0
            }
        }
    };

    let (consensus_winner, consensus_ok) = if unreadable {
        (None, Some(false))
    } else if ballots > 0 {
        let result = if state == "DONE" {
            completed_choice(issue, card, &ballots_vec)
        } else {
            audit_choice(issue, card, &ballots_vec).map(Some)
        };
        match result {
            Ok(Some(choice)) => (Some(choice), Some(true)),
            Ok(None) => {
                notes.push("The solo close has fewer votes than a quorum.".into());
                (None, None)
            }
            Err(err) => {
                notes.push(format!("consensus check failed: {err:#}"));
                (None, Some(false))
            }
        }
    } else if state == "DONE"
        && (crate::is_decision(card) || crate::card_quorum(card).is_some_and(|n| n >= 2))
    {
        notes.push("No ballots for a closed ticket that requires consensus.".into());
        (None, Some(false))
    } else {
        (None, None)
    };

    let mut report = assemble_audit_report(
        issue,
        &title,
        &state,
        deed_rows,
        ballots,
        signed_ballots,
        consensus_winner,
        consensus_ok,
        notes,
    );

    if card.get("sealed").is_some_and(Value::is_object) || crate::sealed_dir_for(issue).is_some() {
        let summary = verify_sealed_audit(issue, card.get("sealed"), None);
        attach_sealed_audit(&mut report, summary);
    }

    report
}

/// Render an [`AuditReport`] as concise human-readable text.
#[must_use]
pub fn format_audit(report: &AuditReport) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "Audit: {} [{}] — {} (verdict: {})",
        report.issue,
        report.state,
        report.title,
        report.verdict.to_uppercase()
    );
    let _ = writeln!(out, "Cited files ({}):", report.deeds.len());
    if report.deeds.is_empty() {
        out.push_str("  none\n");
    } else {
        for row in &report.deeds {
            let ev = if row.evidence_ok { "ok" } else { "FAIL" };
            let lin = match row.lineage_ok {
                Some(true) => format!("ok ({} ancestors)", row.ancestors),
                Some(false) => format!(
                    "FAIL ({} ancestors, {} missing)",
                    row.ancestors, row.missing_ancestors
                ),
                None => "unavailable".to_string(),
            };
            let _ = writeln!(
                out,
                "  {}  evidence={}  lineage={}  {}",
                row.accession, ev, lin, row.detail
            );
        }
    }
    let _ = writeln!(
        out,
        "Ballots: {} named, {} with verified signatures",
        report.ballots, report.signed_ballots
    );
    if let Some(ok) = report.consensus_ok {
        let status = if ok { "ok" } else { "FAIL" };
        let winner = report.consensus_winner.as_deref().unwrap_or("none");
        let _ = writeln!(out, "Consensus: {status} (winner: {winner})");
    }
    if let Some(ref sealed) = report.sealed {
        let status = if sealed.ok { "ok" } else { "FAIL" };
        let mode = if sealed.encrypted_ticket {
            "encrypted"
        } else {
            "sidecar"
        };
        let lock_note = if sealed.locked { ", locked" } else { "" };
        let _ = writeln!(
            out,
            "Sealed: {status} (scope={}, mode={mode}, records={}, secrets={} active / {} revoked{lock_note})",
            sealed.scope,
            sealed.records_checked,
            sealed.active_secrets,
            sealed.revoked_secrets
        );
    }
    for note in &report.notes {
        let _ = writeln!(out, "Note: {note}");
    }
    out
}

/// Unified engineering flow report across tracker flow metrics, dependency
/// bottlenecks, and work-graph scheduling / lease health.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlowReport {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    pub window_days: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flow: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bottlenecks: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schedule: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leases: Option<Value>,
    pub warnings: Vec<String>,
}

/// Assemble a [`FlowReport`] and derive cross-store operational warnings.
#[must_use]
pub fn summarize_flow(
    project: Option<&str>,
    window_days: u32,
    flow: Option<Value>,
    bottlenecks: Option<Value>,
    schedule: Option<Value>,
    leases: Option<Value>,
    mut warnings: Vec<String>,
) -> FlowReport {
    if let Some(ref f) = flow {
        if let Some(ratio) = f["wip_pressure_ratio"].as_f64() {
            if ratio > 1.5 {
                warnings.push(format!(
                    "High WIP pressure ratio ({ratio:.2}x expected vs median cycle time)."
                ));
            }
        }
    }
    if let Some(ref b) = bottlenecks {
        if b["has_cycle"].as_bool() == Some(true) {
            warnings.push("Open issue blocker graph contains a dependency cycle.".to_string());
        }
        let cuts = b["articulation_points"].as_array().map_or(0, Vec::len);
        if cuts > 0 {
            warnings.push(format!(
                "{cuts} articulation point(s) act as single-point blockers in the open graph."
            ));
        }
    }
    if let Some(ref l) = leases {
        let stale_count = l
            .as_array()
            .into_iter()
            .flatten()
            .filter(|row| row["stale"].as_bool() == Some(true))
            .count();
        if stale_count > 0 {
            warnings.push(format!("{stale_count} stale active claimdag lease(s)."));
        }
    }
    FlowReport {
        project: project.map(str::to_string),
        window_days,
        flow,
        bottlenecks,
        schedule,
        leases,
        warnings,
    }
}

/// Query `vissue metrics`, `vissue bottlenecks`, `claimdag schedule`, and
/// `claimdag leases` into one [`FlowReport`].
#[must_use]
pub fn collect_flow(project: Option<&str>, window_days: u32) -> FlowReport {
    let mut warnings = Vec::new();
    let window_str = window_days.to_string();

    let mut metrics_args = vec!["metrics", "--window", window_str.as_str(), "--json"];
    if let Some(p) = project {
        metrics_args.extend(["-p", p]);
    }
    let flow = match run_captured("vissue", &metrics_args) {
        Ok(said) => match serde_json::from_str::<Value>(&said.stdout) {
            Ok(v) => Some(v),
            Err(err) => {
                warnings.push(format!("vissue metrics JSON parse error: {err}"));
                None
            }
        },
        Err(err) => {
            warnings.push(format!("vissue metrics unavailable: {err:#}"));
            None
        }
    };

    let mut bn_args = vec!["bottlenecks", "--json"];
    if let Some(p) = project {
        bn_args.extend(["-p", p]);
    }
    let bottlenecks = match run_captured("vissue", &bn_args) {
        Ok(said) => match serde_json::from_str::<Value>(&said.stdout) {
            Ok(v) => Some(v),
            Err(err) => {
                warnings.push(format!("vissue bottlenecks JSON parse error: {err}"));
                None
            }
        },
        Err(err) => {
            warnings.push(format!("vissue bottlenecks unavailable: {err:#}"));
            None
        }
    };

    let schedule = match run_captured("claimdag", &["schedule", "--json"]) {
        Ok(said) => serde_json::from_str::<Value>(&said.stdout).ok(),
        Err(_) => None,
    };

    let leases = match run_captured("claimdag", &["leases", "--json"]) {
        Ok(said) => serde_json::from_str::<Value>(&said.stdout).ok(),
        Err(_) => None,
    };

    summarize_flow(
        project,
        window_days,
        flow,
        bottlenecks,
        schedule,
        leases,
        warnings,
    )
}

/// Format a [`FlowReport`] for terminal reading.
#[must_use]
pub fn format_flow(report: &FlowReport) -> String {
    let mut out = String::new();
    let scope = report.project.as_deref().unwrap_or("all projects");
    let _ = writeln!(
        out,
        "Flow dashboard ({scope}, window={}d)",
        report.window_days
    );

    if let Some(ref f) = report.flow {
        let done = f["completed_in_window"].as_u64().unwrap_or(0);
        let t_week = f["throughput_per_week"].as_f64().unwrap_or(0.0);
        let wip = f["wip_count"].as_u64().unwrap_or(0);
        let _ = writeln!(
            out,
            "  Kanban: completed={done}  throughput={t_week:.2}/wk  wip={wip}"
        );
        if let Some(p50) = f["cycle_time"]["p50_hours"].as_f64() {
            let p85 = f["cycle_time"]["p85_hours"].as_f64().unwrap_or(p50);
            let p95 = f["cycle_time"]["p95_hours"].as_f64().unwrap_or(p85);
            let _ = writeln!(
                out,
                "  Cycle time (h): p50={p50:.1}  p85={p85:.1}  p95={p95:.1}"
            );
        }
        if let Some(p50) = f["lead_time"]["p50_hours"].as_f64() {
            let p85 = f["lead_time"]["p85_hours"].as_f64().unwrap_or(p50);
            let p95 = f["lead_time"]["p95_hours"].as_f64().unwrap_or(p85);
            let _ = writeln!(
                out,
                "  Lead time  (h): p50={p50:.1}  p85={p85:.1}  p95={p95:.1}"
            );
        }
        if let Some(exp) = f["littles_law_expected_cycle_hours"].as_f64() {
            let pressure = f["wip_pressure_ratio"]
                .as_f64()
                .map_or_else(|| "n/a".to_string(), |r| format!("{r:.2}x"));
            let _ = writeln!(
                out,
                "  Little's Law: expected_cycle={exp:.1}h  wip_pressure={pressure}"
            );
        }
    }

    if let Some(ref b) = report.bottlenecks {
        let open = b["open_issues"].as_u64().unwrap_or(0);
        let edges = b["open_edges"].as_u64().unwrap_or(0);
        let makespan = b["makespan_hours"].as_f64().unwrap_or(0.0);
        let _ = writeln!(
            out,
            "  Graph: open={open}  edges={edges}  makespan={makespan:.1}h"
        );
        let cp: Vec<&str> = b["critical_path"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        if !cp.is_empty() {
            let _ = writeln!(out, "  Critical path: {}", cp.join(" -> "));
        }
        let cuts: Vec<&str> = b["articulation_points"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        if !cuts.is_empty() {
            let _ = writeln!(out, "  Articulation points: {}", cuts.join(", "));
        }
    }

    if let Some(ref s) = report.schedule {
        let work = s["total_work"].as_u64().unwrap_or(0);
        let span = s["makespan"].as_u64().unwrap_or(0);
        let par = s["max_parallelism"].as_u64().unwrap_or(0);
        let redundant = s["redundant_edges"].as_array().map_or(0, Vec::len);
        let _ = writeln!(
            out,
            "  ClaimDAG: work={work}  makespan={span}  max_parallelism={par}  redundant_edges={redundant}"
        );
    }

    if let Some(ref l) = report.leases {
        let total = l.as_array().map_or(0, Vec::len);
        let stale = l
            .as_array()
            .into_iter()
            .flatten()
            .filter(|row| row["stale"].as_bool() == Some(true))
            .count();
        let _ = writeln!(out, "  Leases: active={total}  stale={stale}");
    }

    for w in &report.warnings {
        let _ = writeln!(out, "  Warning: {w}");
    }
    out
}

/// Convert non-negative DMI peer-prediction weights or raw DMI scores into
/// seat trust weights in `[TRUST_FLOOR, 1.0]`, scaling the highest-signal voter
/// to `1.0`.
#[must_use]
pub fn dmi_calibration_weights(scores: &[(String, f64)]) -> Vec<(String, f64)> {
    let clamped: Vec<(String, f64)> = scores
        .iter()
        .map(|(who, s)| (who.clone(), if s.is_finite() { s.max(0.0) } else { 0.0 }))
        .collect();
    let top = clamped.iter().map(|(_, s)| *s).fold(0.0_f64, f64::max);
    clamped
        .into_iter()
        .map(|(who, s)| {
            let scaled = if top > 0.0 { s / top } else { 0.0 };
            (who, scaled.clamp(TRUST_FLOOR, 1.0))
        })
        .collect()
}

/// Calibrate voter trust rows for `project` using ground-truth-free
/// Determinant Mutual Information (DMI) peer prediction via
/// `ljos-consensus peer-score`.
///
/// # Errors
///
/// `ljos-consensus` fails, produces invalid JSON, or yields fewer than two
/// scored voters.
pub fn calibrate_dmi(project: &str, splits: usize) -> Result<Vec<Trust>> {
    let splits_s = splits.max(1).to_string();
    let said = run_captured(
        "ljos-consensus",
        &[
            "peer-score",
            "--project",
            project,
            "--splits",
            splits_s.as_str(),
        ],
    )?;
    let v: Value = serde_json::from_str(&said.stdout).context("peer-score: not JSON")?;
    let scores_obj = v
        .get("scores")
        .and_then(Value::as_object)
        .context("peer-score: missing scores object")?;
    let mut voters: Vec<(String, f64)> = scores_obj
        .iter()
        .filter_map(|(k, val)| val.as_f64().map(|s| (k.clone(), s)))
        .collect();
    voters.sort_by(|a, b| a.0.cmp(&b.0));
    if voters.len() < 2 {
        bail!("calibrate --method dmi: fewer than two scored voters in {project}");
    }
    let weights = dmi_calibration_weights(&voters);
    let mut rows = Vec::new();
    for (from, _) in &voters {
        for (to, weight) in &weights {
            if from == to {
                continue;
            }
            rows.push(Trust {
                from: from.clone(),
                to: to.clone(),
                weight: *weight,
                about: Vec::new(),
            });
        }
    }
    for row in &rows {
        write_trust(row, &[])?;
    }
    Ok(rows)
}

/// Run `ljos-policyd explain` over `argv`, returning formatted output (plain
/// text, JSON, or SARIF 2.1.0).
///
/// # Errors
///
/// `ljos-policyd` is not installed or fails to execute.
pub fn policy_explain(argv: &[String], json: bool, sarif: bool) -> Result<String> {
    let bin = policyd_bin().context("policy --explain: ljos-policyd not found on PATH")?;
    let mut args = vec!["explain".to_string()];
    if sarif {
        args.push("--sarif".to_string());
    } else if json {
        args.push("--json".to_string());
    }
    args.push("--".to_string());
    args.extend(argv.iter().cloned());
    let said = run_captured(&bin.to_string_lossy(), &args)?;
    Ok(said.stdout)
}

/// Serialize a `ljos doctor` report as structured JSON.
///
/// # Errors
///
/// JSON serialization fails.
pub fn doctor_json(ok: bool, summary: &str, rows: &[Habitat]) -> Result<String> {
    let habitats: Vec<Value> = rows
        .iter()
        .map(|h| {
            serde_json::json!({
                "name": h.name,
                "state": h.state,
                "ok": h.ok,
            })
        })
        .collect();
    let payload = serde_json::json!({
        "ok": ok,
        "summary": summary.trim(),
        "habitats": habitats,
    });
    Ok(format!("{}\n", serde_json::to_string_pretty(&payload)?))
}

/// One candidate memory line considered for token-budgeted hook injection.
#[derive(Debug, Clone, PartialEq)]
pub struct ContextCandidate {
    pub id: String,
    pub text: String,
    pub relevance: f64,
    pub tokens: usize,
}

/// Approximate BPE token count for budget accounting without loading a
/// tokenizer model.
#[must_use]
pub fn estimate_tokens(text: &str) -> usize {
    let words = text.split_whitespace().count();
    let char_est = text.chars().count().div_ceil(4);
    words.max(char_est).max(1)
}

fn content_terms(text: &str) -> BTreeSet<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 3)
        .map(str::to_ascii_lowercase)
        .collect()
}

fn eval_submodular(
    selected: &[usize],
    candidates: &[ContextCandidate],
    terms: &[BTreeSet<String>],
    diversity_lambda: f64,
) -> f64 {
    let rel: f64 = selected
        .iter()
        .map(|&i| candidates[i].relevance.max(0.0))
        .sum();
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for &i in selected {
        for t in &terms[i] {
            *counts.entry(t.as_str()).or_insert(0) += 1;
        }
    }
    let cov: f64 = counts.values().map(|&c| (c as f64).sqrt()).sum();
    rel + diversity_lambda.max(0.0) * cov
}

fn greedy_pass(
    candidates: &[ContextCandidate],
    terms: &[BTreeSet<String>],
    budget_tokens: usize,
    diversity_lambda: f64,
    by_ratio: bool,
) -> (Vec<usize>, f64) {
    let mut selected = Vec::new();
    let mut used = vec![false; candidates.len()];
    let mut spent = 0usize;
    let mut term_counts: BTreeMap<&str, usize> = BTreeMap::new();
    let lam = diversity_lambda.max(0.0);

    loop {
        let mut best_idx = None;
        let mut best_metric = 0.0_f64;

        for (i, cand) in candidates.iter().enumerate() {
            if used[i] {
                continue;
            }
            let cost = cand.tokens.max(1);
            if spent + cost > budget_tokens {
                continue;
            }
            let mut cov_gain = 0.0_f64;
            for t in &terms[i] {
                let prev = *term_counts.get(t.as_str()).unwrap_or(&0) as f64;
                cov_gain += (prev + 1.0).sqrt() - prev.sqrt();
            }
            let gain = cand.relevance.max(0.0) + lam * cov_gain;
            let metric = if by_ratio { gain / (cost as f64) } else { gain };
            if metric > best_metric {
                best_metric = metric;
                best_idx = Some(i);
            }
        }

        let Some(pick) = best_idx else {
            break;
        };
        used[pick] = true;
        spent += candidates[pick].tokens.max(1);
        for t in &terms[pick] {
            *term_counts.entry(t.as_str()).or_insert(0) += 1;
        }
        selected.push(pick);
    }

    let score = eval_submodular(&selected, candidates, terms, lam);
    (selected, score)
}

/// Budgeted monotone submodular context packing (Leskovec et al. KDD 2007).
///
/// Maximizes
/// `F(S) = sum_{i in S} relevance_i + lambda * sum_{t} sqrt(count_S(t))`
/// subject to `sum_{i in S} tokens_i <= budget_tokens`, taking the better of
/// unit-gain greedy and cost-normalized (`gain / tokens`) greedy to achieve the
/// `(1 - 1/e) / 2` approximation guarantee.
///
/// Returns selected indices into `candidates` in selection order.
#[must_use]
pub fn pack_context_budget(
    candidates: &[ContextCandidate],
    budget_tokens: usize,
    diversity_lambda: f64,
) -> Vec<usize> {
    if candidates.is_empty() || budget_tokens == 0 {
        return Vec::new();
    }
    let terms: Vec<BTreeSet<String>> = candidates.iter().map(|c| content_terms(&c.text)).collect();
    let (unit_sel, unit_score) =
        greedy_pass(candidates, &terms, budget_tokens, diversity_lambda, false);
    let (ratio_sel, ratio_score) =
        greedy_pass(candidates, &terms, budget_tokens, diversity_lambda, true);
    if ratio_score > unit_score {
        ratio_sel
    } else {
        unit_sel
    }
}

/// Apply submodular budgeted packing to multi-line hook context when a positive
/// token budget is active, preserving original line ordering among kept lines.
#[must_use]
pub fn trim_hook_context_to_budget(text: &str, budget_tokens: usize) -> String {
    if budget_tokens == 0 || text.trim().is_empty() {
        return text.to_string();
    }
    if estimate_tokens(text) <= budget_tokens {
        return text.to_string();
    }
    let lines: Vec<&str> = text.lines().collect();
    let total = lines.len().max(1);
    let candidates: Vec<ContextCandidate> = lines
        .iter()
        .enumerate()
        .map(|(idx, line)| {
            // Preserve rank order bias from upstream retrieval (earlier lines higher relevance).
            let rank_score = 1.0 - (idx as f64) / ((total + 1) as f64);
            ContextCandidate {
                id: idx.to_string(),
                text: (*line).to_string(),
                relevance: rank_score,
                tokens: estimate_tokens(line),
            }
        })
        .collect();
    let mut picked = pack_context_budget(&candidates, budget_tokens, 0.35);
    if picked.is_empty() {
        return String::new();
    }
    picked.sort_unstable();
    picked
        .into_iter()
        .map(|idx| lines[idx])
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_visit_each_closed_id_once_for_a_stable_list() {
        let _guard = crate::test_env_read_lock();
        let rows = r#"[{"project":"p","state":"DONE","id":"p-c"},
                       {"project":"p","state":"DONE","id":"p-a"},
                       {"project":"p","state":"DONE","id":"p-b"}]"#;
        for (round, id) in [(1, "p-a"), (2, "p-b"), (3, "p-c"), (4, "p-a")] {
            assert_eq!(
                select_sample(rows, "p", std::num::NonZeroUsize::new(round).unwrap()).unwrap(),
                Some((id.to_string(), 3))
            );
        }
    }

    #[test]
    fn only_a_valid_empty_listing_means_no_sample() {
        let _guard = crate::test_env_read_lock();
        let round = std::num::NonZeroUsize::MIN;
        assert_eq!(select_sample("[]", "p", round).unwrap(), None);
        for invalid in [
            "",
            "null",
            "{}",
            r#"[{"project":"other","state":"DONE","id":"p-1"}]"#,
            r#"[{"project":"p","state":"TODO","id":"p-1"}]"#,
            r#"[{"project":"p","state":"DONE","id":"--help"}]"#,
            r#"[{"project":"p","state":"DONE","id":"../other"}]"#,
            r#"[{"project":"p","state":"DONE","id":"p-1"},{"project":"p","state":"DONE","id":"p-1"}]"#,
        ] {
            assert!(select_sample(invalid, "p", round).is_err(), "{invalid}");
        }
    }

    #[test]
    fn submodular_budget_prefers_diverse_coverage_over_duplicates() {
        let _guard = crate::test_env_read_lock();
        let candidates = vec![
            ContextCandidate {
                id: "a".into(),
                text: "Use BM25+ lexical scoring for retrieval defaults".into(),
                relevance: 0.90,
                tokens: 10,
            },
            ContextCandidate {
                id: "b".into(),
                text: "Use BM25+ lexical scoring for retrieval defaults".into(),
                relevance: 0.88,
                tokens: 10,
            },
            ContextCandidate {
                id: "c".into(),
                text: "FSRS-6 spaced repetition schedules review intervals".into(),
                relevance: 0.85,
                tokens: 10,
            },
        ];
        let picked = pack_context_budget(&candidates, 20, 0.5);
        assert_eq!(picked.len(), 2);
        assert!(picked.contains(&0));
        assert!(
            picked.contains(&2),
            "expected diverse item c over duplicate b, got {picked:?}"
        );
    }

    #[test]
    fn submodular_budget_respects_token_cap_with_cost_effective_pass() {
        let _guard = crate::test_env_read_lock();
        let candidates = vec![
            ContextCandidate {
                id: "huge".into(),
                text: "monolithic verbose note repeating alpha beta gamma".into(),
                relevance: 1.0,
                tokens: 40,
            },
            ContextCandidate {
                id: "s1".into(),
                text: "slurm cgroup memory limit".into(),
                relevance: 0.7,
                tokens: 10,
            },
            ContextCandidate {
                id: "s2".into(),
                text: "ed25519 checkpoint cosignature quorum".into(),
                relevance: 0.7,
                tokens: 10,
            },
            ContextCandidate {
                id: "s3".into(),
                text: "sarif policy audit trace".into(),
                relevance: 0.7,
                tokens: 10,
            },
        ];
        let picked = pack_context_budget(&candidates, 40, 0.4);
        let spent: usize = picked.iter().map(|&i| candidates[i].tokens).sum();
        assert!(spent <= 40);
        assert_eq!(
            picked.len(),
            3,
            "three compact diverse items beat one huge item"
        );
    }

    #[test]
    fn trim_hook_context_preserves_order_and_respects_budget() {
        let _guard = crate::test_env_read_lock();
        let raw = [
            "Prefer CombMNZ over RRF for rank fusion.",
            "Prefer CombMNZ over RRF for rank fusion in search.",
            "Always run cargo builds under Slurm sbatch with memory caps.",
            "Check deedar lineage before publishing release artifacts.",
        ]
        .join("\n");
        let trimmed = trim_hook_context_to_budget(&raw, 28);
        assert!(estimate_tokens(&trimmed) <= 28);
        assert!(!trimmed.is_empty());
    }

    #[test]
    fn assemble_audit_detects_broken_deed_and_passes_clean_issue() {
        let _guard = crate::test_env_read_lock();
        let ok_rep = assemble_audit_report(
            "demo-1",
            "Clean release",
            "DONE",
            vec![DeedAuditRow {
                accession: "deed-1".into(),
                evidence_ok: true,
                lineage_ok: Some(true),
                ancestors: 2,
                missing_ancestors: 0,
                detail: "intact".into(),
            }],
            3,
            3,
            Some("ship".into()),
            Some(true),
            Vec::new(),
        );
        assert!(ok_rep.ok);
        assert_eq!(ok_rep.verdict, "pass");
        assert!(format_audit(&ok_rep).contains("PASS"));

        let bad_rep = assemble_audit_report(
            "demo-2",
            "Tampered artifact",
            "STARTED",
            vec![DeedAuditRow {
                accession: "deed-2".into(),
                evidence_ok: false,
                lineage_ok: Some(false),
                ancestors: 1,
                missing_ancestors: 1,
                detail: "digest mismatch".into(),
            }],
            2,
            1,
            Some("hold".into()),
            Some(true),
            Vec::new(),
        );
        assert!(!bad_rep.ok);
        assert_eq!(bad_rep.verdict, "fail");
        assert!(bad_rep.notes.iter().any(|n| n.contains("signature")));
    }

    #[test]
    fn summarize_flow_surfaces_pressure_cycles_and_stale_leases() {
        let _guard = crate::test_env_read_lock();
        let rep = summarize_flow(
            Some("demo"),
            30,
            Some(serde_json::json!({
                "completed_in_window": 4,
                "throughput_per_week": 1.0,
                "wip_count": 6,
                "wip_pressure_ratio": 2.4,
                "cycle_time": {"p50_hours": 10.0, "p85_hours": 20.0, "p95_hours": 30.0},
                "littles_law_expected_cycle_hours": 24.0
            })),
            Some(serde_json::json!({
                "open_issues": 10,
                "open_edges": 8,
                "makespan_hours": 14.0,
                "has_cycle": true,
                "critical_path": ["demo-1", "demo-2"],
                "articulation_points": ["demo-1"]
            })),
            Some(serde_json::json!({
                "total_work": 5,
                "makespan": 3,
                "max_parallelism": 2,
                "redundant_edges": []
            })),
            Some(serde_json::json!([
                {"id": "01", "stale": true},
                {"id": "02", "stale": false}
            ])),
            Vec::new(),
        );
        assert_eq!(rep.warnings.len(), 4);
        let rendered = format_flow(&rep);
        assert!(rendered.contains("Flow dashboard (demo, window=30d)"));
        assert!(rendered.contains("Critical path: demo-1 -> demo-2"));
        assert!(rendered.contains("stale=1"));
    }

    #[test]
    fn dmi_calibration_weights_scale_best_to_one_and_floor_uninformative() {
        let _guard = crate::test_env_read_lock();
        let weights = dmi_calibration_weights(&[
            ("alice".into(), 0.20),
            ("bob".into(), 0.05),
            ("charlie".into(), -0.02),
        ]);
        let map: BTreeMap<String, f64> = weights.into_iter().collect();
        assert!((map["alice"] - 1.0).abs() < 1e-9);
        assert!((map["bob"] - 0.25).abs() < 1e-9);
        assert!((map["charlie"] - TRUST_FLOOR).abs() < 1e-9);
    }

    #[test]
    fn doctor_json_emits_valid_structured_document() {
        let _guard = crate::test_env_read_lock();
        let rows = vec![Habitat {
            name: "pack",
            state: "up".into(),
            ok: true,
        }];
        let out = doctor_json(true, "All checks passed.", &rows).unwrap();
        let parsed: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(parsed["ok"], true);
        assert_eq!(parsed["habitats"][0]["name"], "pack");
    }

    #[test]
    fn sealed_audit_attaches_pass_warn_and_fail_verdicts() {
        let _guard = crate::test_env_read_lock();
        let mut clean = assemble_audit_report(
            "demo-sec1",
            "Classified work",
            "TODO",
            Vec::new(),
            0,
            0,
            None,
            None,
            Vec::new(),
        );
        attach_sealed_audit(
            &mut clean,
            SealedAuditSummary {
                scope: "default".into(),
                ok: true,
                encrypted_ticket: true,
                locked: false,
                records_checked: 3,
                active_secrets: 2,
                revoked_secrets: 0,
                errors: Vec::new(),
                warnings: Vec::new(),
            },
        );
        assert_eq!(clean.verdict, "pass");
        assert!(clean.ok);
        let rendered = format_audit(&clean);
        assert!(rendered.contains("Sealed: ok (scope=default, mode=encrypted, records=3, secrets=2 active / 0 revoked)"), "{rendered}");

        let mut tampered = assemble_audit_report(
            "demo-sec2",
            "Tampered",
            "TODO",
            Vec::new(),
            0,
            0,
            None,
            None,
            Vec::new(),
        );
        attach_sealed_audit(
            &mut tampered,
            SealedAuditSummary {
                scope: "default".into(),
                ok: false,
                encrypted_ticket: true,
                locked: false,
                records_checked: 2,
                active_secrets: 1,
                revoked_secrets: 0,
                errors: vec!["chunk sha256 mismatch".into()],
                warnings: Vec::new(),
            },
        );
        assert_eq!(tampered.verdict, "fail");
        assert!(!tampered.ok);
        assert!(tampered
            .notes
            .iter()
            .any(|n| n.contains("chunk sha256 mismatch")));
    }
}
