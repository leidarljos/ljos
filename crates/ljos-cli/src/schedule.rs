//! Conflict-free wave scheduling and post-shard scope auditing over tracker tickets.
//!
//! Combines open `vissue` tickets (`:BLOCKED_BY:`, `:BLOCKER:`, `:ORDERED:`,
//! `:FILES:`, `:TARGET:`, `:Effort:`, priority) with live tracker and `claimdag`
//! holds through [`wavesched::plan_waves`], plus optional deterministic disk-path
//! scope inference and git working-tree scope auditing.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Component, Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use wavesched::scope::ResourceScope;
use wavesched::{LiveHold, UnscopedPolicy, WaveConfig, WorkItem};

/// Input parameters for [`plan`] and [`plan_recs`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleRequest {
    /// Optional project name filter (case-insensitive).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// Maximum concurrent worker shards per wave (`0` is clamped to `1`).
    pub workers: usize,
    /// When `true`, cluster siblings sharing `:PARENT:` and children with their parent.
    pub group_subtrees: bool,
    /// Policy controlling how open tickets without scopes are clustered.
    pub unscoped: UnscopedPolicy,
    /// When `true`, fence open tickets against active tracker claims and live `claimdag` holds.
    pub fence_active: bool,
    /// When `true`, infer scopes from existing disk paths under `repo_root` when `:FILES:` is empty.
    pub infer_paths: bool,
    /// Repository directory used for deterministic path inference when `infer_paths` is enabled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo_root: Option<PathBuf>,
}

impl Default for ScheduleRequest {
    fn default() -> Self {
        Self {
            project: None,
            workers: 4,
            group_subtrees: true,
            unscoped: UnscopedPolicy::Warn,
            fence_active: true,
            infer_paths: false,
            repo_root: None,
        }
    }
}

/// Result of auditing git-touched paths against one ticket's declared `:FILES:` scopes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScopeAuditReport {
    /// Ticket identifier audited.
    pub issue: String,
    /// Repository directory audited.
    pub repo_root: String,
    /// Declared `:FILES:` scopes on the ticket, sorted and deduplicated.
    pub declared: Vec<String>,
    /// Git-touched paths found in `repo_root`, sorted and deduplicated.
    pub touched: Vec<String>,
    /// Touched paths not covered by any declared scope, sorted and deduplicated.
    pub out_of_scope: Vec<String>,
    /// `true` when `out_of_scope` is empty.
    pub clean: bool,
}

/// Compact Critical Path Method summary carried inside [`LjosScheduleReport`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CpmSummary {
    /// Sum of effort weights across acyclic free tickets.
    pub total_work: u64,
    /// Critical path span (longest chain weight).
    pub makespan: u64,
    /// Average parallelism ratio (`total_work / makespan`, `0.0` when `makespan == 0`).
    pub work_span_ratio: f64,
    /// Maximum number of tickets in any single topological wave.
    pub max_parallelism: usize,
    /// Canonical longest critical path from root to sink.
    pub critical_path: Vec<String>,
    /// Whether a dependency cycle was detected.
    pub has_cycle: bool,
    /// Sorted identifiers of tickets participating in or blocked by a cycle.
    pub cycle_nodes: Vec<String>,
}

/// Complete deterministic wave schedule report returned by [`plan`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LjosScheduleReport {
    /// Ordered execution waves of conflict-free shards.
    pub waves: Vec<wavesched::PlannedWave>,
    /// Open tickets fenced by active tracker or `claimdag` holds.
    pub waits: Vec<wavesched::fence::Wait>,
    /// Free tickets with no declared or inferred scopes.
    pub unscoped: Vec<String>,
    /// Critical Path Method metrics over free tickets.
    pub cpm: CpmSummary,
    /// Sorted identifiers of tickets whose scopes were inferred from disk paths.
    pub inferred_issues: Vec<String>,
}

/// One live held node read from `claimdag list --json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimdagHold {
    /// Node identifier (32-hex hash or explicit id).
    pub id: String,
    /// Holder / assignee name or id.
    pub holder: String,
    /// Optional tracker ticket identifier stored on the node.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vissue_id: Option<String>,
    /// Optional node summary (often the tracker id for nodes minted by `ljos`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// Optional node title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Optional explicit resource scopes carried on the claim node.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scopes: Vec<String>,
}

/// Parse an unscoped clustering policy string (`warn`, `serialize`, or `project-lock`).
///
/// # Errors
///
/// Returns an error if `raw` is not a recognised policy name.
pub fn parse_unscoped_policy(raw: &str) -> Result<UnscopedPolicy> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "warn" => Ok(UnscopedPolicy::Warn),
        "serialize" => Ok(UnscopedPolicy::Serialize),
        "project-lock" | "project_lock" => Ok(UnscopedPolicy::ProjectLock),
        other => bail!(
            "schedule: unknown --unscoped policy {other:?}; allowed: warn, serialize, project-lock"
        ),
    }
}

/// Load open tracker tickets and live `claimdag` holds and build a deterministic wave schedule.
///
/// # Errors
///
/// Returns an error when no tracker is configured or the tracker corpus cannot be read.
pub fn plan(req: &ScheduleRequest) -> Result<LjosScheduleReport> {
    let layout = vissue_core::Layout::resolve(None, None)?;
    layout.require_tracker()?;
    let recs = vissue_core::catalog::load_recs(&layout)
        .context("schedule: the tracker could not be read")?;
    let claimdag_holds = if req.fence_active {
        load_claimdag_holds()
    } else {
        Vec::new()
    };
    Ok(plan_recs(&recs, &claimdag_holds, req))
}

/// Pure wave-schedule planner over an already-loaded tracker corpus and `claimdag` hold list.
#[must_use]
pub fn plan_recs(
    recs: &[vissue_core::views::IssueRec],
    claimdag_holds: &[ClaimdagHold],
    req: &ScheduleRequest,
) -> LjosScheduleReport {
    let project_filter = req
        .project
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let infer_root = req
        .infer_paths
        .then(|| {
            req.repo_root
                .clone()
                .or_else(|| std::env::current_dir().ok())
        })
        .flatten()
        .filter(|dir| dir.is_dir());

    let ordered_parents = collect_ordered_parents(recs);
    let all_open: Vec<&vissue_core::views::IssueRec> =
        recs.iter().filter(|rec| is_open(rec)).collect();
    let open: Vec<&vissue_core::views::IssueRec> = all_open
        .iter()
        .copied()
        .filter(|rec| vissue_core::store::project_selected(&rec.project, project_filter))
        .collect();

    let open_ids: HashSet<&str> = open.iter().map(|rec| rec.heading.id.as_str()).collect();
    let ordered_prev = build_ordered_predecessors(&open, &ordered_parents);

    // Map live claimdag holds onto open tracker tickets (within project or cross-project).
    let mut claimdag_by_issue: BTreeMap<String, (String, Vec<ResourceScope>)> = BTreeMap::new();
    let mut extra_holds: Vec<LiveHold> = Vec::new();
    if req.fence_active {
        for hold in claimdag_holds {
            let hold_scopes: Vec<ResourceScope> = hold
                .scopes
                .iter()
                .map(|s| ResourceScope::parse(s))
                .filter(|s| !s.as_str().is_empty())
                .collect();
            if let Some(matched) = match_claimdag_hold(hold, &all_open) {
                let entry = claimdag_by_issue
                    .entry(matched.heading.id.clone())
                    .or_insert_with(|| (hold.holder.clone(), Vec::new()));
                entry.1.extend(hold_scopes);
                if !open_ids.contains(matched.heading.id.as_str()) {
                    let (mut scopes, _) = resolve_scopes(matched, infer_root.as_deref());
                    scopes.extend(entry.1.iter().cloned());
                    extra_holds.push(LiveHold {
                        id: matched.heading.id.clone(),
                        holder: hold.holder.clone(),
                        scopes,
                    });
                }
            } else if !hold_scopes.is_empty() {
                extra_holds.push(LiveHold {
                    id: hold.id.clone(),
                    holder: hold.holder.clone(),
                    scopes: hold_scopes,
                });
            }
        }
    }

    let mut items = Vec::with_capacity(open.len());
    let mut live_holds = extra_holds;
    let mut inferred_issues = BTreeSet::new();

    for rec in &open {
        let (mut scopes, inferred) = resolve_scopes(rec, infer_root.as_deref());
        if inferred {
            inferred_issues.insert(rec.heading.id.clone());
        }

        let claimdag_match = claimdag_by_issue.get(rec.heading.id.as_str());
        let tracker_held = is_tracker_hold(rec);
        if req.fence_active && (tracker_held || claimdag_match.is_some()) {
            let holder = if tracker_held {
                tracker_hold_owner(rec)
            } else {
                claimdag_match
                    .map(|(h, _)| h.clone())
                    .unwrap_or_else(|| "active".to_string())
            };
            if let Some((_, extra)) = claimdag_match {
                scopes.extend(extra.iter().cloned());
            }
            live_holds.push(LiveHold {
                id: rec.heading.id.clone(),
                holder,
                scopes,
            });
            continue;
        }

        let deps = collect_deps(
            rec,
            &open_ids,
            ordered_prev.get(rec.heading.id.as_str()).copied(),
        );
        items.push(WorkItem {
            id: rec.heading.id.clone(),
            title: rec.heading.title.clone(),
            project: Some(rec.project.clone()),
            parent: rec.heading.parent().map(str::to_string),
            priority: priority_rank(rec.heading.priority),
            weight: effort_weight(rec.heading.effort()),
            deps,
            scopes,
            inferred_scopes: inferred,
        });
    }

    let cfg = WaveConfig {
        workers: req.workers.max(1),
        group_subtrees: req.group_subtrees,
        unscoped: req.unscoped,
    };
    let plan = wavesched::plan_waves(&items, &live_holds, &cfg);
    LjosScheduleReport {
        waves: plan.waves,
        waits: plan.waits,
        unscoped: plan.unscoped,
        cpm: CpmSummary {
            total_work: plan.cpm.total_work,
            makespan: plan.cpm.makespan,
            work_span_ratio: plan.cpm.work_span_ratio,
            max_parallelism: plan.cpm.max_parallelism,
            critical_path: plan.cpm.critical_path,
            has_cycle: plan.cpm.has_cycle,
            cycle_nodes: plan.cpm.cycle_nodes,
        },
        inferred_issues: inferred_issues.into_iter().collect(),
    }
}

/// Audit git-touched paths under `repo_root` against `issue`'s declared `:FILES:` scopes.
///
/// # Errors
///
/// Returns an error if `issue` is blank or unknown, no tracker is configured,
/// `repo_root` is not a directory, or `git status` fails.
pub fn audit_scope(issue: &str, repo_root: &Path) -> Result<ScopeAuditReport> {
    let issue = issue.trim();
    if issue.is_empty() {
        bail!("schedule --audit: pass a ticket id");
    }
    if !repo_root.is_dir() {
        bail!(
            "schedule --audit: {} is not a directory",
            repo_root.display()
        );
    }
    let layout = vissue_core::Layout::resolve(None, None)?;
    layout.require_tracker()?;
    let hit = vissue_core::Router::load(layout)
        .context("schedule --audit: the tracker could not be read")?
        .find_by_id(issue)
        .with_context(|| format!("schedule --audit: {issue} is not a ticket"))?;

    let declared: Vec<ResourceScope> = vissue_core::props::files_from(&hit.heading.properties)
        .iter()
        .map(|s| ResourceScope::parse(s))
        .collect();

    let root_str = repo_root.to_string_lossy().into_owned();
    let said = crate::run_captured(
        "git",
        &[
            "-C",
            root_str.as_str(),
            "status",
            "--porcelain=v1",
            "-z",
            "-uall",
        ],
    )
    .with_context(|| {
        format!(
            "schedule --audit: git status failed in {}",
            repo_root.display()
        )
    })?;
    let touched_raw = parse_porcelain_z(&said.stdout);
    let touched: Vec<ResourceScope> = touched_raw
        .iter()
        .map(|p| ResourceScope::parse(p))
        .collect();
    let audit = wavesched::scope::audit_touched(&declared, &touched);
    let clean = audit.is_clean();

    Ok(ScopeAuditReport {
        issue: hit.heading.id,
        repo_root: root_str,
        declared: audit.declared,
        touched: audit.touched,
        out_of_scope: audit.out_of_scope,
        clean,
    })
}

/// Render a [`LjosScheduleReport`] as concise aligned plain text.
#[must_use]
pub fn render(report: &LjosScheduleReport) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "Schedule: total_work={} makespan={} work/span={:.2} max_parallelism={}",
        report.cpm.total_work,
        report.cpm.makespan,
        report.cpm.work_span_ratio,
        report.cpm.max_parallelism
    );
    if report.cpm.has_cycle {
        let _ = writeln!(
            out,
            "  warning: dependency cycle detected: {}",
            report.cpm.cycle_nodes.join(", ")
        );
    }
    if !report.cpm.critical_path.is_empty() {
        let _ = writeln!(
            out,
            "  critical path: {}",
            report.cpm.critical_path.join(" -> ")
        );
    }
    if !report.inferred_issues.is_empty() {
        let _ = writeln!(
            out,
            "  inferred scopes ({}): {}",
            report.inferred_issues.len(),
            report.inferred_issues.join(", ")
        );
    }
    if !report.waits.is_empty() {
        let _ = writeln!(
            out,
            "  fenced ({} waiting on live holds):",
            report.waits.len()
        );
        for wait in &report.waits {
            let _ = writeln!(
                out,
                "    {:<20} holders=[{}] shared=[{}]",
                wait.item,
                wait.holders.join(", "),
                wait.shared.join(", ")
            );
        }
    }
    if !report.unscoped.is_empty() {
        let _ = writeln!(
            out,
            "  unscoped ({}): {}",
            report.unscoped.len(),
            report.unscoped.join(", ")
        );
    }
    if report.waves.is_empty() {
        let _ = writeln!(out, "  (no schedulable open issues)");
        return out;
    }
    for wave in &report.waves {
        let _ = writeln!(
            out,
            "  Wave {} (shards={}, weight={}, max_shard={}):",
            wave.index,
            wave.shards.len(),
            wave.total_weight,
            wave.max_shard_weight
        );
        for shard in &wave.shards {
            let mut badges = Vec::new();
            if shard.critical {
                badges.push("CRIT");
            }
            if shard.has_inferred_scopes {
                badges.push("INFERRED");
            }
            if shard.has_unscoped {
                badges.push("UNSCOPED");
            }
            let badge_str = if badges.is_empty() {
                String::new()
            } else {
                format!(" [{}]", badges.join(","))
            };
            let scopes_str = if shard.scopes.is_empty() {
                "-".to_string()
            } else {
                shard.scopes.join(", ")
            };
            let _ = writeln!(
                out,
                "    shard {:<2} weight={:<4}{}  issues=[{}]  scopes=[{}]",
                shard.index,
                shard.weight,
                badge_str,
                shard.items.join(", "),
                scopes_str
            );
        }
    }
    out
}

/// Render a [`ScopeAuditReport`] as concise plain text.
#[must_use]
pub fn render_audit(report: &ScopeAuditReport) -> String {
    let mut out = String::new();
    let verdict = if report.clean {
        "clean"
    } else {
        "out of scope"
    };
    let _ = writeln!(
        out,
        "Scope audit: {} ({}) - {}",
        report.issue, report.repo_root, verdict
    );
    let _ = writeln!(
        out,
        "  declared ({}): {}",
        report.declared.len(),
        if report.declared.is_empty() {
            "-".to_string()
        } else {
            report.declared.join(", ")
        }
    );
    let _ = writeln!(
        out,
        "  touched ({}): {}",
        report.touched.len(),
        if report.touched.is_empty() {
            "-".to_string()
        } else {
            report.touched.join(", ")
        }
    );
    if !report.out_of_scope.is_empty() {
        let _ = writeln!(
            out,
            "  out_of_scope ({}): {}",
            report.out_of_scope.len(),
            report.out_of_scope.join(", ")
        );
    }
    out
}

/// Read live claimed or running nodes from `claimdag list --json`.
///
/// Gracefully returns an empty vector when `claimdag` is unavailable or has no graph yet.
fn load_claimdag_holds() -> Vec<ClaimdagHold> {
    let Ok(said) = crate::run_captured("claimdag", &["list", "--json"]) else {
        return Vec::new();
    };
    parse_claimdag_holds_json(&said.stdout)
}

/// Parse `claimdag list --json` output into live [`ClaimdagHold`] entries.
#[must_use]
pub fn parse_claimdag_holds_json(raw: &str) -> Vec<ClaimdagHold> {
    let Ok(rows) = serde_json::from_str::<Vec<Value>>(raw.trim()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for row in rows {
        let status = row["status"].as_str().unwrap_or("");
        if !status.eq_ignore_ascii_case("claimed") && !status.eq_ignore_ascii_case("running") {
            continue;
        }
        let Some(id) = row["id"].as_str().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let assignee = row["assignee"]
            .as_str()
            .or_else(|| row["holder"].as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .filter(|s| !(s.len() == 32 && s.bytes().all(|b| b == b'0')));
        let Some(holder) = assignee else {
            continue;
        };
        let vissue_id = row["vissue_id"]
            .as_str()
            .or_else(|| row["issue"].as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let summary = row["summary"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let title = row["title"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let scopes = row["scopes"]
            .as_array()
            .or_else(|| row["files"].as_array())
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::trim))
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        out.push(ClaimdagHold {
            id: id.to_string(),
            holder: holder.to_string(),
            vissue_id,
            summary,
            title,
            scopes,
        });
    }
    out
}

fn match_claimdag_hold<'a>(
    hold: &ClaimdagHold,
    open: &[&'a vissue_core::views::IssueRec],
) -> Option<&'a vissue_core::views::IssueRec> {
    if let Some(vid) = hold.vissue_id.as_deref() {
        if let Some(rec) = open.iter().find(|rec| rec.heading.id == vid) {
            return Some(*rec);
        }
    }
    if let Some(rec) = open.iter().find(|rec| {
        rec.heading.id == hold.id
            || hold
                .id
                .eq_ignore_ascii_case(&crate::work_id(&rec.heading.id))
    }) {
        return Some(*rec);
    }
    if let Some(summary) = hold.summary.as_deref() {
        let first = summary.split_whitespace().next().unwrap_or("");
        if let Some(rec) = open
            .iter()
            .find(|rec| rec.heading.id == summary || rec.heading.id == first)
        {
            return Some(*rec);
        }
    }
    if let Some(title) = hold.title.as_deref() {
        if let Some(rec) = open.iter().find(|rec| rec.heading.id == title) {
            return Some(*rec);
        }
        let mut by_title = open
            .iter()
            .filter(|rec| !rec.heading.title.is_empty() && rec.heading.title == title);
        if let Some(first) = by_title.next() {
            if by_title.next().is_none() {
                return Some(*first);
            }
        }
    }
    None
}

/// Deterministically scan `title` and `body` for path-like tokens that exist on disk under `repo_root`.
#[must_use]
pub fn infer_repo_paths(title: &str, body: &str, repo_root: &Path) -> Vec<String> {
    if !repo_root.is_dir() {
        return Vec::new();
    }
    let mut found = BTreeSet::new();
    for text in [title, body] {
        for raw in text.split(|c: char| {
            c.is_whitespace()
                || matches!(c, '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | ',' | ';')
        }) {
            if let Some(rel) = normalize_candidate_path(raw) {
                if repo_root.join(&rel).exists() {
                    found.insert(rel);
                }
            }
        }
    }
    found.into_iter().collect()
}

fn normalize_candidate_path(raw: &str) -> Option<String> {
    let mut tok = raw.trim_matches(|c: char| {
        matches!(
            c,
            '`' | '\''
                | '"'
                | '('
                | ')'
                | '['
                | ']'
                | '{'
                | '}'
                | '<'
                | '>'
                | ','
                | ';'
                | '!'
                | '?'
        )
    });
    tok = tok.trim_end_matches('.');
    if tok.is_empty() {
        return None;
    }
    if let Some(rest) = tok.strip_prefix("file:") {
        tok = rest;
    }
    if tok.is_empty()
        || tok.contains("://")
        || tok.starts_with("http:")
        || tok.starts_with("https:")
        || tok.starts_with("mailto:")
        || tok.starts_with('/')
        || tok.starts_with('\\')
        || tok.starts_with('~')
    {
        return None;
    }
    tok = strip_line_col_suffix(tok);
    tok = tok.trim_end_matches(':');
    if tok.is_empty() || tok.contains(':') {
        return None;
    }
    let replaced = tok.replace('\\', "/");
    let mut s = replaced.as_str();
    while let Some(rest) = s.strip_prefix("./") {
        s = rest;
    }
    s = s.trim_end_matches('/');
    if s.is_empty() || s == "." || s == ".." {
        return None;
    }
    if !s.contains('/') && !s.contains('.') {
        return None;
    }
    let path = Path::new(s);
    if path.is_absolute() {
        return None;
    }
    for comp in path.components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    let scope = ResourceScope::parse(s);
    let normalized = scope.as_str();
    if normalized.is_empty() || normalized == "." || normalized == ".." {
        return None;
    }
    Some(normalized.to_string())
}

fn strip_line_col_suffix(token: &str) -> &str {
    let mut base = token;
    for _ in 0..2 {
        if let Some((head, tail)) = base.rsplit_once(':') {
            if !head.is_empty() && !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit()) {
                base = head;
                continue;
            }
        }
        break;
    }
    base
}

fn resolve_scopes(
    rec: &vissue_core::views::IssueRec,
    infer_root: Option<&Path>,
) -> (Vec<ResourceScope>, bool) {
    let mut tokens = vissue_core::props::files_from(&rec.heading.properties);
    let mut inferred = false;
    if tokens.is_empty() {
        if let Some(root) = infer_root {
            let discovered = infer_repo_paths(&rec.heading.title, &rec.heading.body, root);
            if !discovered.is_empty() {
                inferred = true;
                tokens.extend(discovered);
            }
        }
    }
    if let Some(target) =
        vissue_core::props::get(&rec.heading.properties, vissue_core::props::LAND_TARGET)
    {
        for raw in target.split(|c: char| c.is_ascii_whitespace() || c == ',') {
            let tok = raw.trim();
            if tok.is_empty() {
                continue;
            }
            let scoped = if tok.starts_with("target:") {
                tok.to_string()
            } else {
                format!("target:{tok}")
            };
            if !tokens.iter().any(|seen| seen == &scoped) {
                tokens.push(scoped);
            }
        }
    }
    let scopes = tokens.iter().map(|s| ResourceScope::parse(s)).collect();
    (scopes, inferred)
}

fn parse_porcelain_z(raw: &str) -> Vec<String> {
    let mut touched = BTreeSet::new();
    let mut iter = raw.split('\0');
    while let Some(entry) = iter.next() {
        if entry.len() < 4 {
            continue;
        }
        let bytes = entry.as_bytes();
        let x = bytes[0];
        let y = bytes[1];
        if bytes[2] != b' ' {
            continue;
        }
        let path = &entry[3..];
        if !path.is_empty() {
            touched.insert(path.to_string());
        }
        if matches!(x, b'R' | b'C') || matches!(y, b'R' | b'C') {
            if let Some(orig) = iter.next() {
                if !orig.is_empty() {
                    touched.insert(orig.to_string());
                }
            }
        }
    }
    touched.into_iter().collect()
}

fn is_open(rec: &vissue_core::views::IssueRec) -> bool {
    !matches!(rec.heading.state.as_str(), "DONE" | "CANCELLED")
}

fn is_ordered_parent(rec: &vissue_core::views::IssueRec) -> bool {
    vissue_core::org::org_property_is_set(&rec.heading.properties, "ORDERED")
}

fn steps_out_of_order(rec: &vissue_core::views::IssueRec) -> bool {
    vissue_core::org::org_property_is_set(&rec.heading.properties, "NOBLOCKING")
}

fn collect_ordered_parents(recs: &[vissue_core::views::IssueRec]) -> HashSet<&str> {
    recs.iter()
        .filter(|rec| is_ordered_parent(rec))
        .map(|rec| rec.heading.id.as_str())
        .collect()
}

fn build_ordered_predecessors<'a>(
    open: &[&'a vissue_core::views::IssueRec],
    ordered_parents: &HashSet<&str>,
) -> HashMap<&'a str, &'a str> {
    if ordered_parents.is_empty() {
        return HashMap::new();
    }
    let mut by_parent: HashMap<&'a str, Vec<(usize, &'a vissue_core::views::IssueRec)>> =
        HashMap::new();
    for (idx, rec) in open.iter().enumerate() {
        if steps_out_of_order(rec) {
            continue;
        }
        if let Some(parent) = rec.heading.parent() {
            if ordered_parents.contains(parent) {
                by_parent.entry(parent).or_default().push((idx, *rec));
            }
        }
    }
    let mut prev_map = HashMap::new();
    for mut kids in by_parent.into_values() {
        kids.sort_by(|(ia, a), (ib, b)| {
            a.path
                .cmp(&b.path)
                .then_with(|| a.heading.line_start.cmp(&b.heading.line_start))
                .then_with(|| ia.cmp(ib))
        });
        for pair in kids.windows(2) {
            let prev_id = pair[0].1.heading.id.as_str();
            let cur_id = pair[1].1.heading.id.as_str();
            if prev_id != cur_id {
                prev_map.insert(cur_id, prev_id);
            }
        }
    }
    prev_map
}

fn collect_deps(
    rec: &vissue_core::views::IssueRec,
    open_ids: &HashSet<&str>,
    ordered_prev: Option<&str>,
) -> Vec<String> {
    let mut deps = Vec::new();
    for blocker in rec.heading.blocked_by() {
        if open_ids.contains(blocker.as_str()) && !deps.iter().any(|seen| seen == &blocker) {
            deps.push(blocker);
        }
    }
    if let Some(prev) = ordered_prev {
        if open_ids.contains(prev) && !deps.iter().any(|seen| seen == prev) {
            deps.push(prev.to_string());
        }
    }
    deps
}

fn effort_weight(raw: Option<&str>) -> u64 {
    let Some(hours) = raw.and_then(vissue_core::analytics::parse_effort_hours) else {
        return 1;
    };
    let rounded = hours.round();
    if !rounded.is_finite() || rounded < 1.0 {
        1
    } else if rounded >= u64::MAX as f64 {
        u64::MAX
    } else {
        rounded as u64
    }
}

fn priority_rank(priority: char) -> u8 {
    match priority.to_ascii_uppercase() {
        'A' => 0,
        'B' => 1,
        'C' => 2,
        _ => 3,
    }
}

fn is_tracker_hold(rec: &vissue_core::views::IssueRec) -> bool {
    rec.heading.state == "STARTED"
        || rec
            .heading
            .claimed_by()
            .is_some_and(|who| !who.trim().is_empty())
}

fn tracker_hold_owner(rec: &vissue_core::views::IssueRec) -> String {
    rec.heading
        .claimed_by()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("active")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct RecSpec<'a> {
        id: &'a str,
        project: &'a str,
        title: &'a str,
        body: &'a str,
        state: &'a str,
        priority: char,
        parent: Option<&'a str>,
        blocked_by: Option<&'a str>,
        files: Option<&'a str>,
        target: Option<&'a str>,
        effort: Option<&'a str>,
        claimed_by: Option<&'a str>,
        ordered: bool,
        line_start: usize,
    }

    impl<'a> RecSpec<'a> {
        fn new(id: &'a str) -> Self {
            Self {
                id,
                project: "demo",
                title: "Work item",
                body: "",
                state: "TODO",
                priority: 'B',
                parent: None,
                blocked_by: None,
                files: None,
                target: None,
                effort: None,
                claimed_by: None,
                ordered: false,
                line_start: 1,
            }
        }
    }

    fn make_rec(spec: RecSpec<'_>) -> vissue_core::views::IssueRec {
        let mut properties = BTreeMap::new();
        properties.insert("ID".into(), spec.id.into());
        if let Some(parent) = spec.parent {
            properties.insert(vissue_core::props::PARENT.into(), parent.into());
        }
        if let Some(blocked) = spec.blocked_by {
            properties.insert(vissue_core::props::BLOCKED_BY.into(), blocked.into());
        }
        if let Some(files) = spec.files {
            properties.insert(vissue_core::props::FILES.into(), files.into());
        }
        if let Some(target) = spec.target {
            properties.insert(vissue_core::props::LAND_TARGET.into(), target.into());
        }
        if let Some(effort) = spec.effort {
            properties.insert(vissue_core::props::EFFORT.into(), effort.into());
        }
        if let Some(holder) = spec.claimed_by {
            properties.insert(vissue_core::props::CLAIMED_BY.into(), holder.into());
        }
        if spec.ordered {
            properties.insert("ORDERED".into(), "t".into());
        }
        vissue_core::views::IssueRec {
            project: spec.project.into(),
            heading: vissue_core::IssueHeading {
                id: spec.id.into(),
                title: spec.title.into(),
                state: spec.state.into(),
                priority: spec.priority,
                properties,
                org_tags: Vec::new(),
                statistics: None,
                property_order: vec!["ID".into()],
                extra_drawers: Vec::new(),
                body: spec.body.into(),
                logbook: Vec::new(),
                line_start: spec.line_start,
                line_end: spec.line_start + 5,
            },
            path: PathBuf::from(format!("{}/issues.org", spec.project)),
            tag_settings: vissue_core::org::TagSettings::default(),
        }
    }

    fn git(root: &Path, args: &[&str]) {
        #[expect(
            clippy::disallowed_methods,
            reason = "starts a program outside git hook code"
        )]
        let out = std::process::Command::new("git")
            .env("GIT_CEILING_DIRECTORIES", crate::git_ceilings())
            .arg("-C")
            .arg(root)
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(args)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_TERMINAL_PROMPT", "0")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[test]
    fn wave_sharding_separates_disjoint_scopes_and_clusters_conflicts() {
        let _env_read = crate::test_env_read_lock();
        let mut a = RecSpec::new("demo-a");
        a.files = Some("crates/core/src/**");
        a.effort = Some("3h");
        let mut b = RecSpec::new("demo-b");
        b.files = Some("crates/core/src/lib.rs");
        b.effort = Some("2h");
        let mut c = RecSpec::new("demo-c");
        c.files = Some("crates/cli/src/main.rs");
        c.effort = Some("4h");
        let mut d = RecSpec::new("demo-d");
        d.blocked_by = Some("demo-a");
        d.files = Some("docs/guide.org");
        d.effort = Some("1h");

        let recs = vec![make_rec(a), make_rec(b), make_rec(c), make_rec(d)];
        let report = plan_recs(&recs, &[], &ScheduleRequest::default());
        assert!(!report.cpm.has_cycle);
        assert_eq!(report.cpm.total_work, 10);
        assert_eq!(report.cpm.makespan, 4);
        assert_eq!(report.waves.len(), 2);
        assert_eq!(report.waves[0].shards.len(), 2);
        assert!(report.waves[0]
            .shards
            .iter()
            .any(|s| s.items == vec!["demo-a".to_string(), "demo-b".to_string()]));
        assert!(report.waves[0]
            .shards
            .iter()
            .any(|s| s.items == vec!["demo-c".to_string()]));
        assert_eq!(report.waves[1].shards.len(), 1);
        assert_eq!(report.waves[1].shards[0].items, vec!["demo-d".to_string()]);

        let rendered = render(&report);
        assert!(
            rendered.contains("Schedule: total_work=10 makespan=4"),
            "{rendered}"
        );
        assert!(rendered.contains("Wave 0"), "{rendered}");
        assert!(rendered.contains("Wave 1"), "{rendered}");
    }

    #[test]
    fn infer_paths_matches_existing_repo_files_and_rejects_urls_and_traversal() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("src")).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a fixture file outside git hook code"
        )]
        std::fs::write(dir.path().join("src/plan.rs"), "pub fn ok() {}\n").unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a fixture file outside git hook code"
        )]
        std::fs::write(dir.path().join("Cargo.toml"), "[package]\n").unwrap();

        let mut inferred = RecSpec::new("demo-inf");
        inferred.title = "Fix `src/plan.rs:42` and Cargo.toml.";
        inferred.body = "Ignore https://example.com/src/plan.rs, ../etc/passwd, /etc/hosts, and src/missing.rs.";
        let mut collides = RecSpec::new("demo-col");
        collides.files = Some("src/plan.rs");

        let recs = vec![make_rec(inferred), make_rec(collides)];
        let req = ScheduleRequest {
            infer_paths: true,
            repo_root: Some(dir.path().to_path_buf()),
            ..ScheduleRequest::default()
        };
        let report = plan_recs(&recs, &[], &req);
        assert_eq!(report.inferred_issues, vec!["demo-inf".to_string()]);
        assert_eq!(report.waves.len(), 1);
        assert_eq!(report.waves[0].shards.len(), 1);
        assert!(report.waves[0].shards[0].has_inferred_scopes);
        assert_eq!(
            report.waves[0].shards[0].items,
            vec!["demo-col".to_string(), "demo-inf".to_string()]
        );
        assert_eq!(
            report.waves[0].shards[0].scopes,
            vec!["Cargo.toml".to_string(), "src/plan.rs".to_string()]
        );
    }

    #[test]
    fn live_holds_from_tracker_and_claimdag_fence_colliding_and_dependent_work() {
        let _env_read = crate::test_env_read_lock();
        let mut held = RecSpec::new("demo-held");
        held.files = Some("crates/core/src/**");

        let mut scope_hit = RecSpec::new("demo-hit");
        scope_hit.files = Some("crates/core/src/a.rs");

        let mut dep_hit = RecSpec::new("demo-dep");
        dep_hit.blocked_by = Some("demo-held");
        dep_hit.files = Some("crates/other/src/x.rs");

        let mut free = RecSpec::new("demo-free");
        free.files = Some("crates/free/src/z.rs");

        let recs = vec![
            make_rec(held),
            make_rec(scope_hit),
            make_rec(dep_hit),
            make_rec(free),
        ];

        // Match via claimdag work_id hash even when tracker state is still TODO.
        let holds = vec![ClaimdagHold {
            id: crate::work_id("demo-held"),
            holder: "seat-alpha".into(),
            vissue_id: None,
            summary: Some("demo-held".into()),
            title: None,
            scopes: Vec::new(),
        }];

        let report = plan_recs(&recs, &holds, &ScheduleRequest::default());
        let wait_ids: Vec<&str> = report.waits.iter().map(|w| w.item.as_str()).collect();
        assert_eq!(wait_ids, vec!["demo-dep", "demo-hit"]);
        assert!(report
            .waits
            .iter()
            .all(|w| w.holders == vec!["seat-alpha".to_string()]));
        assert_eq!(report.waves.len(), 1);
        assert_eq!(report.waves[0].shards.len(), 1);
        assert_eq!(
            report.waves[0].shards[0].items,
            vec!["demo-free".to_string()]
        );
    }

    #[test]
    fn audit_scope_detects_out_of_scope_touched_files() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let tracker = dir.path().join("tracker");
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(tracker.join("Software/demo")).unwrap();
        std::fs::create_dir_all(repo.join("src")).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes fixture config outside git hook code"
        )]
        std::fs::write(tracker.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();

        let layout = vissue_core::Layout::new(&tracker, "Software");
        let files = vec!["src/**".to_string()];
        let id = vissue_core::ops::create(
            &layout,
            "demo",
            "Edit src only",
            vissue_core::ops::CreateOpts {
                quiet: true,
                files: &files,
                ..Default::default()
            },
        )
        .unwrap()
        .trim()
        .to_string();

        git(&repo, &["init", "-q"]);
        git(&repo, &["config", "user.email", "ada@example.invalid"]);
        git(&repo, &["config", "user.name", "ada"]);
        #[expect(
            clippy::disallowed_methods,
            reason = "writes fixture files outside git hook code"
        )]
        std::fs::write(repo.join("src/lib.rs"), "pub fn a() {}\n").unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes fixture files outside git hook code"
        )]
        std::fs::write(repo.join("README.md"), "seed\n").unwrap();
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-q", "-m", "seed"]);

        // Clean edit inside src/**
        #[expect(
            clippy::disallowed_methods,
            reason = "writes fixture files outside git hook code"
        )]
        std::fs::write(repo.join("src/lib.rs"), "pub fn b() {}\n").unwrap();

        unsafe {
            std::env::set_var("VISSUE_ROOT", &tracker);
            std::env::set_var("VISSUE_NO_ROUTE", "1");
            std::env::remove_var("ISSUE_ROOT");
        }
        let clean = audit_scope(&id, &repo).unwrap();
        assert!(clean.clean, "{clean:?}");
        assert_eq!(clean.touched, vec!["src/lib.rs".to_string()]);
        assert!(clean.out_of_scope.is_empty());

        // Dirty edit outside src/**
        #[expect(
            clippy::disallowed_methods,
            reason = "writes fixture files outside git hook code"
        )]
        std::fs::write(repo.join("README.md"), "changed outside scope\n").unwrap();
        let dirty = audit_scope(&id, &repo).unwrap();
        assert!(!dirty.clean, "{dirty:?}");
        assert_eq!(dirty.out_of_scope, vec!["README.md".to_string()]);
        let text = render_audit(&dirty);
        assert!(text.contains("out of scope"), "{text}");
        assert!(text.contains("README.md"), "{text}");
    }

    #[test]
    fn parallel_plan_omits_ordered_so_independent_children_share_wave_zero() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("tracker");
        let run = dir.path().join("run");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&run).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes fixture config outside git hook code"
        )]
        std::fs::write(root.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
        unsafe {
            std::env::set_var("VISSUE_ROOT", &root);
            std::env::set_var("VISSUE_NO_ROUTE", "1");
            std::env::set_var("LJOS_SEAT", "ada");
            std::env::set_var("LJOS_TRACKER_GIT", "off");
            std::env::set_var("XDG_RUNTIME_DIR", &run);
            std::env::remove_var("ISSUE_ROOT");
        }
        let items = vec!["first task".to_string(), "second task".to_string()];
        let opened =
            crate::plan::open_plan_with_mode(Some("day"), "Parallel batch", &items, true, true)
                .unwrap();
        let layout = vissue_core::Layout::new(&root, "Software");
        let recs = vissue_core::catalog::load_recs(&layout).unwrap();
        let parent_rec = recs
            .iter()
            .find(|r| r.heading.id == opened.parent)
            .expect("parent rec");
        assert!(
            !vissue_core::org::org_property_is_set(&parent_rec.heading.properties, "ORDERED"),
            "parallel plan must not set :ORDERED:"
        );

        let report = plan_recs(
            &recs,
            &[],
            &ScheduleRequest {
                project: Some("day".into()),
                group_subtrees: false,
                ..ScheduleRequest::default()
            },
        );
        assert_eq!(report.waves.len(), 1, "{report:?}");
        let wave0: BTreeSet<&str> = report.waves[0]
            .shards
            .iter()
            .flat_map(|s| s.items.iter().map(String::as_str))
            .collect();
        assert!(wave0.contains(opened.children[0].0.as_str()), "{wave0:?}");
        assert!(wave0.contains(opened.children[1].0.as_str()), "{wave0:?}");
    }
}
