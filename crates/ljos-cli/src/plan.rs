//! A day's work: one parent and its checklist, filed in one tracker commit.
//!
//! `ljos sitting --plan` and `ljos_start` with an items list use this. The
//! parent is claimed by the sitting. `ljos ready --mine` and the sitting
//! name the next unfinished child. `ljos finish` on a child ticks it off.

use crate::output_wrap::Width;
use anyhow::{bail, Context, Result};

/// One filed plan: the parent, the children in the order they were given,
/// and the text a seat reads.
pub struct Opened {
    pub parent: String,
    pub children: Vec<(String, String)>,
    pub text: String,
}

/// File `title` and `items` in one tracker commit.
///
/// The parent carries the `plan` tag and `:ORDERED: t`. Each item is a
/// `checklist` child, appended in the order given. The text is the
/// checklist, the next item, and the commit line.
///
/// # Errors
///
/// No tracker is set up, so the line names `ljos onboard` and nothing is
/// written. The title or the items are blank, no project is named, or
/// the tracker cannot be written.
pub fn open_plan(
    project: Option<&str>,
    title: &str,
    items: &[String],
    top: bool,
) -> Result<Opened> {
    open_plan_with_mode(project, title, items, top, false)
}

/// File `title` and `items` in one tracker commit, optionally omitting `:ORDERED: t`.
///
/// When `parallel` is `false`, the parent carries `:ORDERED: t` so children
/// run in sequence. When `parallel` is `true`, the parent keeps the `plan`
/// tag without `:ORDERED: t`, so independent items may run in parallel via
/// `ljos schedule`.
///
/// # Errors
///
/// No tracker is set up, so the line names `ljos onboard` and nothing is
/// written. The title or the items are blank, no project is named, or
/// the tracker cannot be written.
pub fn open_plan_with_mode(
    project: Option<&str>,
    title: &str,
    items: &[String],
    top: bool,
    parallel: bool,
) -> Result<Opened> {
    let layout = tracker_layout()?;
    let title = title.trim();
    if title.is_empty() {
        bail!("plan: the title is empty");
    }
    let items = clean_items(items)?;
    let place = plan_place(project, top)?;
    if !top && !place.hold_set_aside {
        if let Some((id, hold)) = crate::live_held_issue() {
            if let Some(line) = stale_hold_plan_line(&id, &hold.since) {
                say!("{line}");
            }
        }
    }
    let project = place.project;
    let tracker_parent = place.parent;
    let preface = place.preface;
    let _held = Batch::enter();
    let parent = create(&layout, &project, title, tracker_parent.as_deref(), "plan")?;
    if !parallel {
        mark_ordered(&parent)?;
    }
    let mut children = Vec::with_capacity(items.len());
    for item in &items {
        let id = create(&layout, &project, item, Some(parent.as_str()), "checklist")?;
        children.push((id, item.clone()));
    }
    let mut ids = vec![parent.clone()];
    ids.extend(children.iter().map(|(id, _)| id.clone()));
    for id in &ids {
        let _ = crate::persist_tracker(id, "filed");
    }
    let committed = crate::flush_tracker_commits();
    let body = render(&parent, title, &children, &committed, parallel);
    let text = if preface.is_empty() {
        body
    } else {
        format!("{preface}{body}")
    };
    Ok(Opened {
        parent,
        children,
        text,
    })
}

/// File `items` under an existing parent, in one tracker commit.
///
/// # Errors
///
/// The parent is not a ticket, the items are blank, or the tracker cannot
/// be written.
pub fn add_items(parent: &str, items: &[String]) -> Result<Opened> {
    add_items_with_mode(parent, items, false)
}

/// File `items` under an existing parent, optionally marking the parent as a
/// parallel plan (omitting `:ORDERED: t` when it is not already a plan).
///
/// # Errors
///
/// The parent is not a ticket, the items are blank, or the tracker cannot
/// be written.
pub fn add_items_with_mode(parent: &str, items: &[String], parallel: bool) -> Result<Opened> {
    add_to_parent(parent, items, parallel, None)
}

/// Claim the parent of a checklist for a sitting. An existing ticket must
/// belong to this caller before its tags or children can change.
///
/// # Errors
///
/// The tracker rejects the plan or the caller cannot claim its parent.
pub fn start_plan(
    parent: Option<&str>,
    title: &str,
    items: &[String],
    parallel: bool,
    assignee: &str,
) -> Result<Opened> {
    if let Some(id) = parent {
        crate::bookkeep::check_start_target(id, assignee)?;
        return add_to_parent(id, items, parallel, Some(assignee));
    }
    crate::bookkeep::check_start_owner(assignee)?;
    let mut plan = open_plan_with_mode(None, title, items, false, parallel)?;
    let claimed = crate::claim(&plan.parent, assignee)
        .with_context(|| format!("could not claim the filed plan {}", plan.parent))?;
    plan.text.push_str(&claimed);
    Ok(plan)
}

fn add_to_parent(
    parent: &str,
    items: &[String],
    parallel: bool,
    assignee: Option<&str>,
) -> Result<Opened> {
    let parent = parent.trim();
    if parent.is_empty() {
        bail!("plan: the parent id is empty");
    }
    let items = clean_items(items)?;
    let layout = vissue_core::Layout::resolve(None, None)?;
    let hit = vissue_core::Router::load(layout.clone())
        .context("plan: the tracker could not be read")?
        .find_by_id(parent)
        .with_context(|| format!("plan: {parent} is not a ticket"))?;
    let project = hit.project.clone();
    let title = issue_title(parent).unwrap_or_else(|| parent.to_string());
    let claimed = assignee.map(|who| crate::claim(parent, who)).transpose()?;
    let _held = Batch::enter();
    if !is_plan(parent) {
        if parallel {
            mark_plan_tag(parent)?;
        } else {
            mark_ordered(parent)?;
        }
    }
    let mut children = Vec::with_capacity(items.len());
    for item in &items {
        let id = create(&layout, &project, item, Some(parent), "checklist")?;
        children.push((id, item.clone()));
    }
    for (id, _) in &children {
        let _ = crate::persist_tracker(id, "filed");
    }
    let committed = crate::flush_tracker_commits();
    let mut text = render(parent, &title, &children, &committed, parallel);
    if let Some(claimed) = claimed {
        text.push_str(&claimed);
    }
    Ok(Opened {
        parent: parent.to_string(),
        children,
        text,
    })
}

/// The next unfinished child of a plan this seat holds.
///
/// `project` limits the list to that project. With no plan, the open
/// sitting's ticket is named when that ticket is claimed and is not a
/// plan. Otherwise one line says there is no unfinished item.
///
/// # Errors
///
/// The tracker cannot be read.
pub fn ready_mine(project: Option<&str>, width: Width) -> Result<String> {
    let layout = vissue_core::Layout::resolve(None, None)?;
    layout.require_tracker()?;
    let recs =
        vissue_core::catalog::load_recs(&layout).context("ready: the tracker could not be read")?;
    let seat = crate::canonical_seat_name(&crate::seat_name());
    let want = project.map(str::trim).filter(|name| !name.is_empty());
    let mut out = String::new();
    for rec in &recs {
        if let Some(want) = want {
            if !rec.project.eq_ignore_ascii_case(want) {
                continue;
            }
        }
        if !held_by(&rec.heading, &seat) || !plan_heading(&rec.heading) {
            continue;
        }
        match next_open(&recs, &rec.heading.id) {
            Some((id, title)) => out.push_str(&titled(&format!("next: {id}  "), &title, width)),
            None => out.push_str(&crate::scan::wrap_on_terminal(
                &format!(
                    "{}  plan complete, so run `ljos finish {} --lesson \"...\"`.\n",
                    rec.heading.id, rec.heading.id
                ),
                width,
            )),
        }
    }
    if out.is_empty() {
        out.push_str(
            &sitting_ticket_line(&recs, &seat, want, width)
                .unwrap_or_else(|| "no unfinished item\n".into()),
        );
    }
    Ok(out)
}

/// The open sitting's ticket, when it is claimed and is not a plan.
///
/// `ready --mine` lists plan items. A sitting on one ticket has none.
/// The line names that ticket. Empty when there is no such sitting.
fn sitting_ticket_line(
    recs: &[vissue_core::views::IssueRec],
    seat: &str,
    want: Option<&str>,
    width: Width,
) -> Option<String> {
    let id = crate::recorded_sitting()?;
    let rec = recs.iter().find(|rec| rec.heading.id == id)?;
    if let Some(want) = want {
        if !rec.project.eq_ignore_ascii_case(want) {
            return None;
        }
    }
    if plan_heading(&rec.heading) || !held_by(&rec.heading, seat) {
        return None;
    }
    let mut out = crate::scan::wrap_on_terminal(
        &format!("the sitting's ticket is {id} and has no plan items\n"),
        width,
    );
    let title = rec.heading.title.trim();
    if !title.is_empty() {
        out.push_str(&titled(&format!("{id}  "), title, width));
    }
    Some(out)
}

/// The next line a sitting prints for `issue`, when it is a plan or one of
/// its items, laid out at `width`. Empty for any other ticket.
#[must_use]
pub fn next_item_line(issue: &str, width: Width) -> String {
    let Ok(recs) = load_recs() else {
        return String::new();
    };
    let Some(parent) = plan_root(&recs, issue) else {
        return String::new();
    };
    match next_open(&recs, &parent) {
        Some((id, title)) => titled(&format!("next: {id}  "), &title, width),
        None => crate::scan::wrap_on_terminal(
            &format!("plan complete, so run `ljos finish {parent} --lesson \"...\"`.\n"),
            width,
        ),
    }
}

/// Mark a checklist item done and name the next one, laid out at `width`.
///
/// `None` when `issue` is not a checklist item, so an ordinary finish
/// proceeds. A checklist item has no claim of its own: the parent is what
/// the sitting holds.
///
/// # Errors
///
/// The item is a checklist child and the tracker cannot record the tick.
pub fn tick_checklist(issue: &str, width: Width) -> Result<Option<String>> {
    let recs = match load_recs() {
        Ok(recs) => recs,
        Err(_) => return Ok(None),
    };
    if !checklist_heading(heading_of(&recs, issue)) {
        return Ok(None);
    }
    let layout = vissue_core::Layout::resolve(None, None)?;
    vissue_core::ops::update(&layout, issue, Some("DONE"), None, None, None)
        .with_context(|| format!("finish: could not tick {issue}"))?;
    let next = next_item_line(issue, width);
    let persisted = crate::persist_tracker(issue, "ticked");
    Ok(Some(format!("ticked {issue}\n{next}{persisted}")))
}

/// The tracker a plan is filed in.
///
/// With nothing naming a tracker, the line is the one `ljos_file` gives and
/// it names `ljos onboard`. The tracker's own refusal names the root, which
/// is the right line for a root the person set.
fn tracker_layout() -> Result<vissue_core::Layout> {
    if let Some(line) = crate::tracker_place::missing_tracker_line() {
        bail!("{line}");
    }
    let layout = vissue_core::Layout::resolve(None, None)?;
    if let Err(err) = layout.require_tracker_to_create() {
        if crate::tracker_place::pinned(&layout.root().display().to_string()) {
            bail!("{err}, so run `ljos onboard`.");
        }
        return Err(err.into());
    }
    Ok(layout)
}

fn clean_items(items: &[String]) -> Result<Vec<String>> {
    let items: Vec<String> = items
        .iter()
        .map(|item| item.trim().to_string())
        .filter(|item| !item.is_empty())
        .collect();
    if items.is_empty() {
        bail!("plan: name at least one item after --");
    }
    Ok(items)
}

fn stale_hold_plan_line(id: &str, since: &str) -> Option<String> {
    let since = since.trim();
    if since.is_empty() {
        return None;
    }
    let Ok(then) = chrono::DateTime::parse_from_rfc3339(since) else {
        return None;
    };
    let now = chrono::Utc::now().with_timezone(then.offset());
    if now.signed_duration_since(then).num_days() <= 1 {
        return None;
    }
    let age = crate::claim_age::between(then, now);
    Some(format!(
        "this conversation still names {id} ({age} ago); `ljos sitting {id}` switches to it.\n"
    ))
}

struct PlanPlace {
    project: String,
    parent: Option<String>,
    preface: String,
    hold_set_aside: bool,
}

const NO_PROJECT: &str = concat!(
    "no project: name one with -p NAME, ",
    "so run `ljos sitting --plan \"TITLE\" -p NAME -- ITEM`."
);

struct PlanHold {
    held: Option<String>,
    dropped: Option<String>,
    other: Option<String>,
}

fn plan_place(project: Option<&str>, top: bool) -> Result<PlanPlace> {
    let explicit = match project.map(str::trim).filter(|name| !name.is_empty()) {
        Some(name) => Some(crate::project_name(name).map_err(anyhow::Error::msg)?),
        None => None,
    };
    let hold = if top {
        PlanHold {
            held: None,
            dropped: None,
            other: None,
        }
    } else {
        plan_hold()?
    };
    let no_hold = hold.held.is_none();
    let (parent, mut placed, passed) =
        crate::file_placement(top, None, explicit.clone(), hold.held.clone());
    if placed.is_none()
        && parent.is_none()
        && passed
            .as_deref()
            .is_some_and(|line| line.starts_with("project: "))
    {
        bail!("{}", passed.unwrap_or_default().trim_end());
    }
    let mut preface = String::new();
    if placed.is_none() && no_hold && !top && explicit.is_none() {
        if let Some(raw) = crate::env_project() {
            let filed = crate::env_project_filed();
            placed = Some(crate::project_name(&raw).map_err(anyhow::Error::msg)?);
            if let Some(filed) = filed {
                preface.push_str(&format!(
                    "project {filed}: {}\n",
                    crate::ProjectSource::LjosProject.label()
                ));
            }
        }
    }
    let project = if let Some(name) = placed {
        name
    } else if top {
        let (name, source) =
            crate::seat_default_project().ok_or_else(|| anyhow::anyhow!(NO_PROJECT))?;
        preface.push_str(&format!("project {name}: {}\n", source.label()));
        name
    } else if let Some((name, source)) = crate::seat_default_project()
        .filter(|(_, source)| *source == crate::ProjectSource::IdentityDefaultProject)
    {
        preface.push_str(&format!("project {name}: {}\n", source.label()));
        name
    } else {
        bail!(NO_PROJECT);
    };
    if let Some(id) = &hold.dropped {
        preface.insert_str(
            0,
            &format!("held issue {id} is gone; filed at the top of {project}\n"),
        );
    } else if let Some(id) = &hold.other {
        preface.insert_str(
            0,
            &format!("held issue {id} is on another tracker; filed at the top of {project}\n"),
        );
    }
    if let Some(line) = passed.filter(|line| !line.starts_with("project: ")) {
        preface.push_str(&line);
    }
    Ok(PlanPlace {
        project,
        parent,
        preface,
        hold_set_aside: hold.dropped.is_some() || hold.other.is_some(),
    })
}

fn plan_hold() -> Result<PlanHold> {
    let mut hold = PlanHold {
        held: crate::held_issue(),
        dropped: None,
        other: None,
    };
    if let Some(id) = hold.held.clone() {
        if crate::hold_names_other_tracker(&id) {
            hold.held = None;
            hold.other = Some(id);
        }
    }
    if let Some(id) = hold.held.clone() {
        match crate::resolve_held_parent(&id)? {
            Some(canonical) => hold.held = Some(canonical),
            None => {
                crate::clear_hold_for(&id);
                hold.held = None;
                hold.dropped = Some(id);
            }
        }
    }
    Ok(hold)
}

fn create(
    layout: &vissue_core::Layout,
    project: &str,
    title: &str,
    parent: Option<&str>,
    tag: &str,
) -> Result<String> {
    let dir = layout.project_issues_path(project);
    if let Some(parent_dir) = dir.parent() {
        std::fs::create_dir_all(parent_dir)
            .with_context(|| format!("plan: could not make {}", parent_dir.display()))?;
    }
    let text = vissue_core::ops::create(
        layout,
        project,
        title,
        vissue_core::ops::CreateOpts {
            issue_type: Some("task"),
            tags: Some(tag),
            parent,
            quiet: true,
            ..vissue_core::ops::CreateOpts::default()
        },
    )
    .with_context(|| format!("plan: could not file {title:?}"))?;
    let id = text.trim().to_string();
    if id.is_empty() || !id.contains('-') {
        bail!("plan: filing {title:?} printed no id");
    }
    Ok(id)
}

fn mark_ordered(id: &str) -> Result<()> {
    let layout = vissue_core::Layout::resolve(None, None)?;
    let hit = vissue_core::Router::load(layout)
        .context("plan: the tracker could not be read")?
        .find_by_id(id)
        .with_context(|| format!("plan: {id} is not a ticket"))?;
    let path = hit.path.clone();
    let project = hit.project.clone();
    vissue_core::store::with_issues_lock(&path, || {
        let mut doc = vissue_core::IssueDoc::parse_file(&project, &path)?;
        let heading = doc
            .headings
            .iter_mut()
            .find(|heading| heading.id == id)
            .ok_or_else(|| vissue_core::Error::IssueNotFound { id: id.to_string() })?;
        vissue_core::props::insert(&mut heading.properties, "ORDERED", "t".to_string());
        if !heading.org_tags.iter().any(|tag| tag == "plan") {
            heading.org_tags.push("plan".to_string());
        }
        doc.write()?;
        Ok(())
    })
    .with_context(|| format!("plan: could not mark {id} ordered"))?;
    Ok(())
}

fn mark_plan_tag(id: &str) -> Result<()> {
    let layout = vissue_core::Layout::resolve(None, None)?;
    let hit = vissue_core::Router::load(layout)
        .context("plan: the tracker could not be read")?
        .find_by_id(id)
        .with_context(|| format!("plan: {id} is not a ticket"))?;
    let path = hit.path.clone();
    let project = hit.project.clone();
    vissue_core::store::with_issues_lock(&path, || {
        let mut doc = vissue_core::IssueDoc::parse_file(&project, &path)?;
        let heading = doc
            .headings
            .iter_mut()
            .find(|heading| heading.id == id)
            .ok_or_else(|| vissue_core::Error::IssueNotFound { id: id.to_string() })?;
        if !heading.org_tags.iter().any(|tag| tag == "plan") {
            heading.org_tags.push("plan".to_string());
        }
        doc.write()?;
        Ok(())
    })
    .with_context(|| format!("plan: could not mark {id} as a plan"))?;
    Ok(())
}

/// The plan at [`Width::FIXED`]. `ljos sitting --plan` drops this `next:`
/// line from the sitting by comparing whole lines, and the sitting is
/// built at that width.
fn render(
    parent: &str,
    title: &str,
    children: &[(String, String)],
    committed: &str,
    parallel: bool,
) -> String {
    let width = Width::FIXED;
    let mut out = titled(&format!("{parent}  "), title, width);
    for (id, item) in children {
        out.push_str(&titled(&format!("  {id}  "), item, width));
    }
    if let Some((id, item)) = children.first() {
        out.push_str(&titled(&format!("next: {id}  "), item, width));
    }
    if parallel {
        out.push_str("mode: parallel (run `ljos schedule` to shard waves)\n");
    }
    out.push_str(committed);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn titled(lead: &str, title: &str, width: Width) -> String {
    format!("{}\n", crate::scan::line_with_title_for(lead, title, width))
}

fn load_recs() -> Result<Vec<vissue_core::views::IssueRec>> {
    let layout = vissue_core::Layout::resolve(None, None)?;
    // Finish asks for this load before it hands a ticket back.
    // `catalog::load_recs` lists through `list_projects`, and that list
    // opens every nested `issues.org`. A fifo or a device on that list
    // would wait, and both copies would stay claimed. `listed_projects`
    // stats those files and leaves them closed. A project file that
    // would wait is left closed before `parse_file`. A ledger whose
    // issue file would wait stays closed before `parse_file`, which
    // would open it. A file that can be read still has to parse, and
    // that error still leaves the checklist unticked.
    let mut recs = Vec::new();
    for project in crate::issue_spot::listed_projects(&layout) {
        let path = layout.project_issues_path(&project);
        if crate::waits_to_read(&path) {
            continue;
        }
        if vissue_core::ledger::is_ledger(&path) && crate::unreadable_ledger_dir(&path).is_some() {
            continue;
        }
        let doc = vissue_core::IssueDoc::parse_file(&project, &path)?;
        let tag_settings = doc.tag_settings.clone();
        let files: Vec<std::path::PathBuf> = doc
            .headings
            .iter()
            .map(|heading| doc.heading_path(&heading.id).to_path_buf())
            .collect();
        recs.extend(doc.headings.into_iter().zip(files).map(|(heading, file)| {
            vissue_core::views::IssueRec {
                project: project.clone(),
                heading,
                path: file,
                tag_settings: tag_settings.clone(),
            }
        }));
    }
    Ok(recs)
}

fn heading_of<'a>(
    recs: &'a [vissue_core::views::IssueRec],
    id: &str,
) -> Option<&'a vissue_core::IssueHeading> {
    recs.iter()
        .find(|rec| rec.heading.id == id)
        .map(|rec| &rec.heading)
}

fn plan_heading(heading: &vissue_core::IssueHeading) -> bool {
    heading.org_tags.iter().any(|tag| tag == "plan")
        || vissue_core::org::org_property_is_set(&heading.properties, "ORDERED")
}

fn checklist_heading(heading: Option<&vissue_core::IssueHeading>) -> bool {
    heading.is_some_and(|heading| heading.org_tags.iter().any(|tag| tag == "checklist"))
}

fn is_plan(id: &str) -> bool {
    load_recs()
        .ok()
        .and_then(|recs| heading_of(&recs, id).map(plan_heading))
        .unwrap_or(false)
}

fn held_by(heading: &vissue_core::IssueHeading, seat: &str) -> bool {
    if seat.is_empty() || heading.state != "STARTED" {
        return false;
    }
    heading
        .claimed_by()
        .is_some_and(|who| crate::canonical_seat_name(who) == seat)
}

/// The plan `issue` belongs to: itself when it is the parent, its parent
/// when it is a checklist item.
fn plan_root(recs: &[vissue_core::views::IssueRec], issue: &str) -> Option<String> {
    let heading = heading_of(recs, issue)?;
    if plan_heading(heading) {
        return Some(issue.to_string());
    }
    if !checklist_heading(Some(heading)) {
        return None;
    }
    let parent = heading.parent()?.to_string();
    plan_heading(heading_of(recs, &parent)?).then_some(parent)
}

fn next_open(recs: &[vissue_core::views::IssueRec], parent: &str) -> Option<(String, String)> {
    let mut children: Vec<&vissue_core::views::IssueRec> = recs
        .iter()
        .filter(|rec| rec.heading.parent() == Some(parent))
        .collect();
    children.sort_by(|a, b| {
        a.heading
            .line_start
            .cmp(&b.heading.line_start)
            .then(a.heading.id.cmp(&b.heading.id))
    });
    children.into_iter().find_map(|rec| {
        if matches!(rec.heading.state.as_str(), "DONE" | "CANCELLED") {
            None
        } else {
            Some((rec.heading.id.clone(), rec.heading.title.clone()))
        }
    })
}

fn issue_title(id: &str) -> Option<String> {
    load_recs()
        .ok()
        .and_then(|recs| heading_of(&recs, id).map(|heading| heading.title.clone()))
}

/// Holds tracker commits until drop, so a plan that fails still commits
/// what it managed to file, and a plan that flushes does not commit twice.
struct Batch;

impl Batch {
    fn enter() -> Self {
        crate::batch_tracker_commits();
        Self
    }
}

impl Drop for Batch {
    fn drop(&mut self) {
        let _ = crate::flush_tracker_commits();
    }
}

/// The issues file of `project`, for tests that read the order back.
#[cfg(test)]
fn issues_file(root: &std::path::Path, project: &str) -> std::path::PathBuf {
    let layout = vissue_core::Layout::new(root, "Software");
    layout.project_issues_path(project)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn git(root: &Path, args: &[&str]) {
        let out = ljos_test_boot::git()
            .arg("-C")
            .arg(root)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn log_subjects(root: &Path) -> Vec<String> {
        let out = ljos_test_boot::git()
            .arg("-C")
            .arg(root)
            .args(["log", "--format=%s"])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn an_old_hold_names_sitting_to_switch_before_a_plan() {
        let _env_read = crate::test_env_read_lock();
        let line =
            stale_hold_plan_line("old-plan-1a2b", "2026-11-10T00:00:00Z").expect("a stale hold");
        assert!(line.contains("old-plan-1a2b"), "{line}");
        assert!(line.contains("ljos sitting old-plan-1a2b"), "{line}");
    }

    #[test]
    fn a_plan_is_one_commit_and_the_next_item_advances() {
        let _env_read = crate::test_env_read_lock();
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("tracker");
        std::fs::create_dir_all(&root).unwrap();
        git(&root, &["init", "-q"]);
        git(&root, &["config", "user.email", "ada@example.invalid"]);
        git(&root, &["config", "user.name", "ada"]);
        let run = dir.path().join("run");
        std::fs::create_dir_all(&run).unwrap();
        unsafe {
            std::env::set_var("VISSUE_ROOT", &root);
            std::env::set_var("LJOS_SEAT", "ada");
            std::env::set_var("XDG_RUNTIME_DIR", &run);
            std::env::remove_var("LJOS_TRACKER_GIT");
            std::env::remove_var("ISSUE_ROOT");
        }
        let items = [
            "measure the files".to_string(),
            "pick a default".to_string(),
            "write the note".to_string(),
        ];
        let opened = open_plan(Some("day"), "Ship the codec", &items, true).unwrap();
        let subjects = log_subjects(&root);
        let filed: Vec<&String> = subjects
            .iter()
            .filter(|line| line.contains("filed"))
            .collect();
        assert_eq!(filed.len(), 1, "{subjects:?}");
        let subject = filed[0];
        assert!(subject.contains(&opened.parent), "{subject}");
        for (id, _) in &opened.children {
            assert!(subject.contains(id), "{subject}");
            let filed_at = subject.find(id).unwrap();
            let parent_at = subject.find(&opened.parent).unwrap();
            assert!(parent_at < filed_at, "{subject}");
        }
        let first = subject.find(&opened.children[0].0).unwrap();
        let second = subject.find(&opened.children[1].0).unwrap();
        let third = subject.find(&opened.children[2].0).unwrap();
        assert!(first < second && second < third, "{subject}");

        let board = std::fs::read_to_string(issues_file(&root, "day")).unwrap();
        let places: Vec<usize> = items
            .iter()
            .map(|item| board.find(item.as_str()).unwrap())
            .collect();
        assert!(places[0] < places[1] && places[1] < places[2], "{board}");
        assert!(board.find("Ship the codec").unwrap() < places[0], "{board}");
        assert!(board.contains(":ORDERED:"), "{board}");

        assert!(opened
            .text
            .contains(&format!("{}  Ship the codec", opened.parent)));
        for (id, item) in &opened.children {
            assert!(
                opened.text.contains(&format!("{id}  {item}")),
                "{}",
                opened.text
            );
        }
        assert!(
            opened.text.contains(&format!(
                "next: {}  {}",
                opened.children[0].0, opened.children[0].1
            )),
            "{}",
            opened.text
        );

        let layout = vissue_core::Layout::new(&root, "Software");
        vissue_core::ops::update(&layout, &opened.parent, Some("STARTED"), None, None, None)
            .unwrap();
        vissue_core::store::with_issues_lock(&issues_file(&root, "day"), || {
            let path = issues_file(&root, "day");
            let mut doc = vissue_core::IssueDoc::parse_file("day", &path)?;
            let heading = doc
                .headings
                .iter_mut()
                .find(|heading| heading.id == opened.parent)
                .unwrap();
            vissue_core::props::insert(&mut heading.properties, "CLAIMED_BY", "ada".to_string());
            doc.write()?;
            Ok::<(), vissue_core::Error>(())
        })
        .unwrap();
        let mine = ready_mine(None, crate::output_wrap::Width::FIXED).unwrap();
        assert_eq!(
            mine,
            format!("next: {}  measure the files\n", opened.children[0].0)
        );
        assert_eq!(
            ready_mine(Some("day"), crate::output_wrap::Width::FIXED).unwrap(),
            mine
        );
        assert_eq!(
            ready_mine(Some("other"), crate::output_wrap::Width::FIXED).unwrap(),
            "no unfinished item\n"
        );

        let ticked = tick_checklist(&opened.children[0].0, Width::FIXED)
            .unwrap()
            .unwrap();
        assert!(ticked.starts_with(&format!("ticked {}", opened.children[0].0)));
        assert!(
            ticked.contains(&format!("next: {}  pick a default", opened.children[1].0)),
            "{ticked}"
        );
        let ticked = tick_checklist(&opened.children[1].0, Width::FIXED)
            .unwrap()
            .unwrap();
        assert!(
            ticked.contains(&format!("next: {}  write the note", opened.children[2].0)),
            "{ticked}"
        );
        let ticked = tick_checklist(&opened.children[2].0, Width::FIXED)
            .unwrap()
            .unwrap();
        assert!(
            ticked.contains(&format!(
                "plan complete, so run `ljos finish {} --lesson \"...\"`.",
                opened.parent
            )),
            "{ticked}"
        );
        assert!(tick_checklist("day-nope", Width::FIXED).unwrap().is_none());
    }

    #[test]
    fn a_long_plan_title_stays_on_the_line() {
        let _env_read = crate::test_env_read_lock();
        let title = "guard: tmux by full path, renamed binary, -L or -S bypasses send-keys checks";
        let text = render(
            "day-1",
            title,
            &[("day-2".into(), title.into())],
            "tracker: committed\n",
            false,
        );
        for line in text.lines().filter(|line| !line.starts_with("tracker:")) {
            assert!(line.chars().count() <= crate::scan::COLS, "{line}");
            assert!(line.contains("guard:") && line.ends_with("..."), "{line}");
        }
        assert!(text.lines().any(|line| line.starts_with("day-1  guard:")));
        assert!(text.lines().any(|line| line.starts_with("next: day-2  ")));
        let blank = titled("day-0  ", "  ", Width::FIXED);
        assert!(
            blank.ends_with(&format!("{}\n", crate::scan::NO_TITLE)),
            "{blank}"
        );
    }

    #[test]
    fn a_parallel_plan_omits_ordered_and_notes_parallel_mode() {
        let _env_read = crate::test_env_read_lock();
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("tracker");
        let run = dir.path().join("run");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&run).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a fixture config outside git hook code"
        )]
        std::fs::write(root.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
        unsafe {
            std::env::set_var("VISSUE_ROOT", &root);
            std::env::set_var("LJOS_SEAT", "ada");
            std::env::set_var("LJOS_TRACKER_GIT", "off");
            std::env::set_var("XDG_RUNTIME_DIR", &run);
            std::env::remove_var("ISSUE_ROOT");
        }
        let items = ["shard alpha".to_string(), "shard beta".to_string()];
        let opened = open_plan_with_mode(Some("day"), "Fan out", &items, true, true).unwrap();
        let board = std::fs::read_to_string(issues_file(&root, "day")).unwrap();
        assert!(!board.contains(":ORDERED:"), "{board}");
        assert!(board.contains(":plan:"), "{board}");
        assert!(
            opened
                .text
                .contains("mode: parallel (run `ljos schedule` to shard waves)"),
            "{}",
            opened.text
        );
    }

    struct Back(std::path::PathBuf);

    impl Drop for Back {
        fn drop(&mut self) {
            let _ = std::env::set_current_dir(&self.0);
        }
    }

    struct Away {
        _back: Back,
        dir: tempfile::TempDir,
    }

    /// A working directory outside any checkout, put back on drop. The
    /// caller holds [`crate::test_env_lock`], which puts the environment back.
    fn away_from_checkout() -> Away {
        let dir = tempfile::tempdir().unwrap();
        let back = Back(std::env::current_dir().unwrap());
        std::env::set_current_dir(dir.path()).unwrap();
        unsafe {
            std::env::remove_var("LJOS_PROJECT");
        }
        Away { _back: back, dir }
    }

    #[test]
    fn a_plan_with_no_project_does_not_use_the_prefix() {
        let _env_read = crate::test_env_read_lock();
        let _env = crate::test_env_lock();
        let away = away_from_checkout();
        let root = away.dir.path().join("tracker");
        let run = away.dir.path().join("run");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&run).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a fixture config outside git hook code"
        )]
        std::fs::write(root.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
        unsafe {
            std::env::set_var("VISSUE_ROOT", &root);
            std::env::set_var("LJOS_SEAT", "ada");
            std::env::set_var("LJOS_TRACKER_GIT", "off");
            std::env::set_var("XDG_RUNTIME_DIR", &run);
            std::env::set_var("HOME", away.dir.path());
            std::env::set_var("XDG_CONFIG_HOME", away.dir.path().join(".config"));
            std::env::remove_var("ISSUE_ROOT");
            std::env::remove_var("VISSUE_CONFIG");
        }
        let err = open_plan(None, "Ship the codec", &["measure the files".into()], false)
            .map(|opened| opened.parent)
            .unwrap_err()
            .to_string();
        assert!(err.contains("no project: name one with -p NAME"), "{err}");
        assert!(!root.join("Software").exists(), "{err}");
    }

    #[test]
    fn a_plan_uses_ljos_project_when_no_flag_names_one() {
        let _env_read = crate::test_env_read_lock();
        let _env = crate::test_env_lock();
        let away = away_from_checkout();
        let root = away.dir.path().join("tracker");
        let run = away.dir.path().join("run");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&run).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a fixture config outside git hook code"
        )]
        std::fs::write(root.join("vissue.toml"), "prefix = \"Software\"\n").unwrap();
        unsafe {
            std::env::set_var("VISSUE_ROOT", &root);
            std::env::set_var("LJOS_SEAT", "ada");
            std::env::set_var("LJOS_TRACKER_GIT", "off");
            std::env::set_var("XDG_RUNTIME_DIR", &run);
            std::env::set_var("LJOS_PROJECT", "day");
            std::env::remove_var("ISSUE_ROOT");
        }
        let opened =
            open_plan(None, "Ship the codec", &["measure the files".into()], false).unwrap();
        assert!(opened.parent.starts_with("day-"), "{}", opened.parent);
        assert!(
            opened.text.contains("project day: LJOS_PROJECT"),
            "{}",
            opened.text
        );
        assert!(issues_file(&root, "day").is_file());
        assert!(!issues_file(&root, "Software").exists());
    }

    #[test]
    fn a_plan_uses_the_checkout_default_project() {
        let _env_read = crate::test_env_read_lock();
        let _env = crate::test_env_lock();
        let away = away_from_checkout();
        let repo = away.dir.path().join("repo");
        let root = repo.join(".ljos/tickets");
        let run = away.dir.path().join("run");
        std::fs::create_dir_all(root.join("projects/day")).unwrap();
        std::fs::create_dir_all(&run).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a fixture config outside git hook code"
        )]
        std::fs::write(
            root.join("vissue.toml"),
            "prefix = \"Software\"\ndefault_project = \"day\"\n",
        )
        .unwrap();
        git(&repo, &["init", "-q"]);
        std::env::set_current_dir(&repo).unwrap();
        unsafe {
            std::env::set_var("VISSUE_ROOT", &root);
            std::env::set_var("LJOS_SEAT", "ada");
            std::env::set_var("LJOS_TRACKER_GIT", "off");
            std::env::set_var("XDG_RUNTIME_DIR", &run);
            std::env::remove_var("ISSUE_ROOT");
            std::env::remove_var("LJOS_PROJECT");
        }
        let opened =
            open_plan(None, "Ship the codec", &["measure the files".into()], false).unwrap();
        assert!(opened.parent.starts_with("day-"), "{}", opened.parent);
        assert!(opened.text.contains("default_project"), "{}", opened.text);
        assert!(issues_file(&root, "day").is_file());
        assert!(!issues_file(&root, "Software").exists());
    }
}
