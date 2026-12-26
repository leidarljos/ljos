//! Reap idle claims: a sitting nobody finished goes back to ready, and its
//! seat hears why. A claim is idle when neither its claim time, nor its
//! newest logbook entry, nor a tracker commit that names it falls inside
//! the window.

use anyhow::{bail, Result};
use chrono::{DateTime, Local, NaiveDateTime, TimeZone};
use serde_json::Value;
use std::collections::HashMap;
use std::time::Duration;

/// One claim the reaper looked at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    pub id: String,
    pub holder: String,
    pub title: String,
    /// Newest sign of life: claim time, logbook entry or tracker commit,
    /// Unix seconds.
    pub last: Option<i64>,
}

/// `6h`, `90m`, `2d`, `45s`. A bare number is minutes.
///
/// # Errors
///
/// The text is not a duration, or the length does not fit in an `i64`
/// timestamp.
pub fn parse_idle(s: &str) -> Result<Duration> {
    let s = s.trim();
    let (n, unit) = s.split_at(s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len()));
    let n: u64 = n
        .parse()
        .map_err(|_| anyhow::anyhow!("{}", crate::public_text::idle_line(s)))?;
    let secs = match unit {
        "s" => Some(n),
        "m" | "" => n.checked_mul(60),
        "h" => n.checked_mul(3_600),
        "d" => n.checked_mul(86_400),
        _ => bail!("{}", crate::public_text::idle_line(s)),
    };
    let Some(secs) = secs.filter(|secs| i64::try_from(*secs).is_ok()) else {
        bail!("{}", crate::public_text::idle_unfit_line(s));
    };
    Ok(Duration::from_secs(secs))
}

/// A reap window. Claim times have one-minute resolution.
///
/// # Errors
///
/// [`parse_idle`] fails, or the window is shorter than one minute.
pub fn parse_reap_idle(s: &str) -> Result<Duration> {
    let idle = parse_idle(s)?;
    if idle < Duration::from_secs(60) {
        bail!("{}", crate::public_text::idle_minute_line(s));
    }
    Ok(idle)
}

/// The tracker's `[2026-10-13 Tue 16:01]`, read in this machine's zone.
pub fn org_ts(s: &str) -> Option<i64> {
    let t = s
        .trim()
        .trim_matches(|c| c == '[' || c == '<' || c == ']' || c == '>');
    let mut parts = t.split_whitespace();
    let date = parts.next()?;
    let time = parts.find(|p| p.contains(':')).unwrap_or("00:00");
    let naive = NaiveDateTime::parse_from_str(&format!("{date} {time}"), "%Y-%m-%d %H:%M").ok()?;
    Local
        .from_local_datetime(&naive)
        .earliest()
        .map(|d| d.timestamp())
}

/// The seat a holder names: `eessi@main` is the seat `eessi`, and a legacy
/// holder is the seat it names (`inky-n9o` is `inky`).
#[must_use]
pub fn seat_of(holder: &str) -> String {
    let seat = crate::canonical_seat_name(holder);
    if seat.is_empty() {
        holder
            .split('@')
            .next()
            .unwrap_or(holder)
            .trim()
            .to_string()
    } else {
        seat
    }
}

/// Claims from `vissue claims --json`, `last` set from the claim time.
pub fn held_from_json(json: &str) -> Result<Vec<Held>> {
    let v: Value = serde_json::from_str(json)?;
    Ok(v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            Some(Held {
                id: c["id"].as_str()?.to_string(),
                holder: c["holder"].as_str()?.to_string(),
                title: c["title"].as_str().unwrap_or("").to_string(),
                last: c["claimed_at"].as_str().and_then(org_ts),
            })
        })
        .collect())
}

/// When the window of `idle` before `now` opens, Unix seconds.
/// `None` when `idle` does not fit in a timestamp.
fn window_start(idle: Duration, now: i64) -> Option<i64> {
    let secs = i64::try_from(idle.as_secs()).ok()?;
    now.checked_sub(secs)
}

/// The claims idle past `idle` at `now`. A claim with no time is idle.
/// A duration that does not fit in a timestamp matches nothing. A window
/// that opens before every timestamp matches only a claim with no time.
pub fn idle_claims(held: &[Held], idle: Duration, now: i64) -> Vec<Held> {
    let Some(cut) = window_start(idle, now) else {
        if i64::try_from(idle.as_secs()).is_err() {
            return Vec::new();
        }
        return held.iter().filter(|h| h.last.is_none()).cloned().collect();
    };
    held.iter()
        .filter(|h| h.last.is_none_or(|t| t < cut))
        .cloned()
        .collect()
}

/// The newest logbook entry of each ticket in `vissue export` (one JSON
/// issue a line), Unix seconds.
fn newest_entries(export: &str) -> HashMap<String, i64> {
    export
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter_map(|issue| {
            let newest = issue["logbook"]
                .as_array()?
                .iter()
                .filter_map(|entry| entry["timestamp"].as_str().and_then(org_ts))
                .max()?;
            Some((issue["id"].as_str()?.to_string(), newest))
        })
        .collect()
}

/// The newest commit since `cut` that names each ticket, Unix seconds.
///
/// One walk over the history answers for every claim, and it ends at `cut`:
/// an older commit does not keep a claim. Empty for a tracker that is not
/// a git checkout.
fn newest_commits(cut: i64) -> HashMap<String, i64> {
    let log = vissue_core::Layout::resolve(None, None)
        .ok()
        .and_then(|layout| {
            let since = format!("--since=@{cut}");
            crate::git_ok_stdout(layout.root(), &["log", "-z", &since, "--format=%ct %B"])
        });
    let mut newest = HashMap::new();
    for commit in log.iter().flat_map(|log| log.split('\0')) {
        let Some((at, message)) = commit.split_once(' ') else {
            continue;
        };
        let Ok(at) = at.parse::<i64>() else {
            continue;
        };
        for id in id_words(message) {
            let have = newest.entry(id.to_string()).or_insert(at);
            *have = at.max(*have);
        }
    }
    newest
}

/// The words of a commit message that can be a ticket id. An issue file
/// `Software/demo/issues/demo-1a2b.org` names its ticket too.
fn id_words(message: &str) -> impl Iterator<Item = &str> {
    message
        .split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')))
        .map(|word| word.trim_end_matches('.'))
        .map(|word| word.strip_suffix(".org").unwrap_or(word))
        .filter(|word| {
            word.split_once('-')
                .is_some_and(|(project, tag)| !project.is_empty() && !tag.is_empty())
        })
}

fn when(t: Option<i64>) -> String {
    t.and_then(|t| DateTime::from_timestamp(t, 0))
        .map(|d| d.with_timezone(&Local).format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|| "never".to_string())
}

/// Release every claim idle past `idle` and mail its seat. Without
/// `apply`, print what would happen and write nothing.
pub fn reap(idle: Duration, apply: bool) -> Result<String> {
    if i64::try_from(idle.as_secs()).is_err() {
        bail!("reap: --idle is longer than a timestamp can hold");
    }
    let said = crate::run_captured("vissue", &["claims", "--json"])?;
    let mut held = held_from_json(&said.stdout)?;
    let export = crate::run_captured("vissue", &["export"])?.stdout;
    let now = Local::now().timestamp();
    let entries = newest_entries(&export);
    let commits = newest_commits(window_start(idle, now).unwrap_or(now));
    for h in &mut held {
        h.last = h
            .last
            .max(entries.get(&h.id).copied())
            .max(commits.get(&h.id).copied());
    }
    let idle_ones = idle_claims(&held, idle, now);
    let mut out = String::new();
    let window = crate::takeover::span_words(idle.as_secs());
    for h in &idle_ones {
        let seat = crate::conversation_mailbox(&h.holder).unwrap_or_else(|| seat_of(&h.holder));
        let note = format!(
            "{id} is free again: nothing was written on it since {last}, over {window}. `ljos claim {id}` takes it up again.",
            id = h.id,
            last = when(h.last),
        );
        if !apply {
            out.push_str(&format!(
                "would release {} held by {} (last {}) and mail {seat}\n",
                h.id,
                h.holder,
                when(h.last)
            ));
            continue;
        }
        match crate::release(&h.id, &h.holder) {
            Ok(s) => {
                out.push_str(&s);
                if crate::release_persists_tracker(&s) {
                    out.push_str(&crate::persist_tracker(&h.id, "released"));
                }
            }
            Err(e) => {
                out.push_str(&format!(
                    "reap: {} held by {}: release refused: {e}\n",
                    h.id, h.holder
                ));
                continue;
            }
        }
        let mail = crate::mail::send(&crate::mail::Send {
            seat: Some(&seat),
            group: None,
            text: &note,
            interrupt: false,
            issue: Some(&h.id),
            new_seat: true,
        });
        match mail {
            Ok(s) => out.push_str(&s),
            Err(e) => out.push_str(&mail_failed(&h.id, &seat, &e)),
        }
    }
    out.push_str(&enforce_quorum_deadlines(&export, apply));
    out.push_str(&crate::converge::reap_runaways(&export, apply));
    out.push_str(&format!(
        "reap: {} of {} claims idle over {window}{}\n",
        idle_ones.len(),
        held.len(),
        if apply {
            ""
        } else {
            "; dry run, pass --apply to release"
        }
    ));
    Ok(out)
}

/// The reap line for a mail that failed after its claim was released.
/// The release is written, and a second reap finds nothing idle and sends
/// nothing, so a pack that did not answer names the send to run.
fn mail_failed(id: &str, seat: &str, err: &anyhow::Error) -> String {
    if err.to_string() == crate::mail::MAIL_QUIET {
        format!(
            "reap: {id}: released, but the pack did not answer, so the mail to {seat} was not sent; run `ljos send {seat} --new-seat --issue {id} TEXT`\n"
        )
    } else {
        format!("reap: {id}: mail to {seat} failed: {err}\n")
    }
}

/// The note `ljos file --quorum N --deadline T` leaves on a decision.
pub const QUORUM_NOTE: &str = "quorum: ";

/// Open issues whose vote is due: the latest `quorum: N by RFC3339` note,
/// a deadline before `now`, and no `quorum timed out` note yet. From
/// `vissue export` (one JSON issue a line).
#[must_use]
pub fn due_quorums(export: &str, now: DateTime<chrono::Utc>) -> Vec<(String, usize, String)> {
    let mut due = Vec::new();
    for line in export.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if matches!(v["state"].as_str(), Some("DONE" | "CANCELLED")) {
            continue;
        }
        let notes: Vec<&str> = v["logbook"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|e| e["note"].as_str())
            .collect();
        if notes.iter().any(|n| n.contains("quorum timed out")) {
            continue;
        }
        // The logbook is newest first.
        let Some(rest) = notes
            .iter()
            .find_map(|n| n.trim().strip_prefix(QUORUM_NOTE))
        else {
            continue;
        };
        let Some((n, at)) = rest.split_once(" by ") else {
            continue;
        };
        let (Ok(n), Ok(at_t)) = (
            n.trim().parse::<usize>(),
            DateTime::parse_from_rfc3339(at.trim()),
        ) else {
            continue;
        };
        if at_t < now {
            due.push((
                v["id"].as_str().unwrap_or("").to_string(),
                n,
                at.trim().to_string(),
            ));
        }
    }
    due
}

/// What a quorum count decided. The published tracker has no `--quorum`
/// flag, so the count is the ballots that count: one per voter name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuorumGate {
    /// At least as many ballots as the note asked for.
    Met { have: usize },
    /// Short, and the deadline has not passed.
    Short { have: usize, needed: usize },
    /// Short, and the deadline has passed. The tracker carries one
    /// `quorum timed out` note.
    Lapsed { have: usize, needed: usize },
}

/// Count the ballots on `id` against `needed`. A deadline that has passed
/// while the count is short notes the lapse once. Each voter name is in
/// the count, and a later row of that name replaces the earlier one.
///
/// # Errors
///
/// The tracker did not list the ballots.
pub fn gate_quorum(id: &str, needed: usize, deadline: Option<&str>) -> Result<QuorumGate> {
    let raw = crate::raw_ballot_rows(id)
        .map_err(|e| anyhow::anyhow!("quorum: the tracker did not list ballots on {id}: {e:#}"))?;
    let have = crate::panel_gate::counted_ballots(id, &raw).len();
    if have >= needed {
        return Ok(QuorumGate::Met { have });
    }
    let past = deadline
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|d| DateTime::parse_from_rfc3339(d).ok())
        .is_some_and(|at| at < chrono::Utc::now());
    if !past {
        return Ok(QuorumGate::Short { have, needed });
    }
    if !quorum_already_noted(id) {
        let note = format!("quorum timed out: {have} of {needed}");
        crate::run_captured("vissue", &["note", id, &note])
            .map_err(|e| anyhow::anyhow!("quorum: the lapse on {id} was not noted: {e:#}"))?;
    }
    Ok(QuorumGate::Lapsed { have, needed })
}

fn quorum_already_noted(id: &str) -> bool {
    crate::issue_record(id)
        .ok()
        .into_iter()
        .flat_map(|v| crate::ballot_sig::notes_of(&v))
        .any(|note| note.contains("quorum timed out"))
}

/// Run the quorum count on every vote that is due. A vote short of its
/// quorum lapses (one note); one that met its quorum is left to its settle.
/// A dry run says which would be checked.
fn enforce_quorum_deadlines(export: &str, apply: bool) -> String {
    let mut out = String::new();
    for (id, n, at) in due_quorums(export, chrono::Utc::now()) {
        if !apply {
            out.push_str(&format!("would check {id}: quorum {n} was due {at}\n"));
            continue;
        }
        match gate_quorum(&id, n, Some(&at)) {
            Ok(QuorumGate::Lapsed { .. }) => {
                out.push_str(&format!(
                    "lapsed {id}: fewer than {n} ballots by {at}; noted, nothing decided\n"
                ));
                out.push_str(&crate::persist_tracker(&id, "quorum timed out"));
            }
            Ok(QuorumGate::Met { .. }) => {
                out.push_str(&format!("{id}: quorum {n} met by {at}\n"));
            }
            Ok(QuorumGate::Short { have, needed }) => {
                out.push_str(&format!("{id}: quorum short, {have} of {needed} by {at}\n"))
            }
            Err(e) => out.push_str(&format!("reap: {id}: quorum gate did not run: {e:#}\n")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vote_past_its_deadline_is_due_once() {
        let _env_read = crate::test_env_read_lock();
        let past = r#"{"id":"d-1","state":"TODO","logbook":[{"note":"quorum: 3 by 2000-01-01T00:00:00Z"}]}"#;
        let future = r#"{"id":"d-2","state":"TODO","logbook":[{"note":"quorum: 3 by 2999-01-01T00:00:00Z"}]}"#;
        let lapsed = r#"{"id":"d-3","state":"TODO","logbook":[{"note":"quorum timed out: 1 of 3"},{"note":"quorum: 3 by 2000-01-01T00:00:00Z"}]}"#;
        let closed = r#"{"id":"d-4","state":"DONE","logbook":[{"note":"quorum: 3 by 2000-01-01T00:00:00Z"}]}"#;
        let plain = r#"{"id":"d-5","state":"TODO","logbook":[]}"#;
        let all = [past, future, lapsed, closed, plain].join("\n");
        let due = due_quorums(&all, chrono::Utc::now());
        assert_eq!(
            due,
            vec![("d-1".to_string(), 3, "2000-01-01T00:00:00Z".to_string())]
        );
    }

    #[test]
    fn a_mail_the_pack_did_not_take_names_the_send_not_the_reap() {
        let _env_read = crate::test_env_read_lock();
        let quiet = anyhow::anyhow!("500: the store is down").context(crate::mail::MAIL_QUIET);
        let line = mail_failed("ab-1", "ada", &quiet);
        assert_eq!(
            line,
            "reap: ab-1: released, but the pack did not answer, so the mail to ada was not sent; run `ljos send ada --new-seat --issue ab-1 TEXT`\n"
        );
        assert!(!line.contains("run the command again"), "{line}");
        let posted = anyhow::anyhow!("timed out").context("send: POST /v1/atoms failed");
        assert_eq!(
            mail_failed("ab-1", "ada", &posted),
            "reap: ab-1: mail to ada failed: send: POST /v1/atoms failed\n"
        );
    }

    #[test]
    fn idle_parses_units() {
        let _env_read = crate::test_env_read_lock();
        assert_eq!(parse_idle("6h").unwrap().as_secs(), 21600);
        assert_eq!(parse_idle("90m").unwrap().as_secs(), 5400);
        assert_eq!(parse_idle("2d").unwrap().as_secs(), 172800);
        assert!(parse_idle("6x").is_err());
        assert!(parse_idle("h").is_err());
    }

    #[test]
    fn reap_idle_needs_one_minute() {
        let _env_read = crate::test_env_read_lock();
        for value in ["0", "0s", "59s"] {
            let err = parse_reap_idle(value).unwrap_err().to_string();
            assert!(err.contains("must be at least 1m"), "{value}: {err}");
        }
        assert_eq!(parse_reap_idle("1m").unwrap(), Duration::from_secs(60));
        assert_eq!(parse_reap_idle("60s").unwrap(), Duration::from_secs(60));
    }

    #[test]
    fn a_huge_idle_does_not_fit_in_a_timestamp() {
        let _env_read = crate::test_env_read_lock();
        let err = parse_idle("18446744073709551615h").unwrap_err().to_string();
        assert!(err.contains("does not fit in a timestamp"), "{err}");
        assert!(
            !err.contains("18446744073709551615"),
            "a long span is not repeated: {err}"
        );
        assert!(parse_idle("18446744073709551615s").is_err());
        assert!(parse_idle("18446744073709551615").is_err());
    }

    #[test]
    fn a_huge_idle_does_not_release_a_fresh_claim() {
        let _env_read = crate::test_env_read_lock();
        let now = 1_700_000_000;
        let held = vec![Held {
            id: "fresh".into(),
            holder: "ada".into(),
            title: "new".into(),
            last: Some(now),
        }];
        let ids: Vec<_> = idle_claims(&held, Duration::from_secs(u64::MAX), now)
            .into_iter()
            .map(|h| h.id)
            .collect();
        assert!(
            ids.is_empty(),
            "a duration that does not fit idled a fresh claim: {ids:?}"
        );
    }

    #[test]
    fn holder_names_its_seat() {
        let _env_read = crate::test_env_read_lock();
        assert_eq!(seat_of("eessi@main"), "eessi");
        assert_eq!(seat_of("inky"), "inky");
        assert_eq!(seat_of("inky-n9o"), "inky");
        assert_eq!(seat_of("ljos-bot@q4s23e2cxd"), "ljosbot");
    }

    #[test]
    fn only_old_claims_are_idle() {
        let _env_read = crate::test_env_read_lock();
        let json = r#"[
          {"id":"a-1","holder":"inky","title":"old","claimed_at":"[2026-10-13 Tue 06:00]"},
          {"id":"a-2","holder":"eessi@main","title":"new","claimed_at":"[2026-10-13 Tue 16:00]"},
          {"id":"a-3","holder":"travel","title":"no time"}
        ]"#;
        let held = held_from_json(json).unwrap();
        let now = org_ts("[2026-10-13 Tue 19:00]").unwrap();
        let ids: Vec<_> = idle_claims(&held, parse_idle("6h").unwrap(), now)
            .into_iter()
            .map(|h| h.id)
            .collect();
        assert_eq!(ids, ["a-1", "a-3"]);
    }

    #[test]
    fn a_logbook_entry_is_a_sign_of_life() {
        let _env_read = crate::test_env_read_lock();
        let export = r#"{"id":"a-1","logbook":[{"timestamp":"[2026-10-13 Tue 06:00]"},{"timestamp":"[2026-10-13 Tue 09:00]"}]}
{"id":"a-2","logbook":[]}
not a ticket
{"id":"a-3","logbook":[{"raw":"- a line without a time"}]}"#;
        assert_eq!(
            newest_entries(export),
            HashMap::from([("a-1".to_string(), org_ts("[2026-10-13 Tue 09:00]").unwrap())])
        );
    }

    #[test]
    fn a_commit_names_a_ticket_by_its_id_or_its_file() {
        let _env_read = crate::test_env_read_lock();
        let message = "chore(issues): demo-1a2b with 2 more\n\n- gpr_optim-5gtl noted.\n- my.site.io-dlff filed\n- Software/demo/issues/demo-3c4d.org";
        assert_eq!(
            id_words(message).collect::<Vec<_>>(),
            [
                "demo-1a2b",
                "gpr_optim-5gtl",
                "my.site.io-dlff",
                "demo-3c4d"
            ]
        );
    }

    /// One walk answers for every ticket, with the newest commit of each,
    /// and a commit before the window is not in the answer.
    #[test]
    fn one_walk_finds_the_newest_commit_of_each_ticket() {
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let tracker = dir.path().join("tracker");
        write_text(&tracker.join("vissue.toml"), "prefix = \"Software\"\n");
        let git = |at: i64, args: &[&str]| {
            let out = crate::git_cmd()
                .arg("-C")
                .arg(&tracker)
                .args([
                    "-c",
                    "user.name=seat",
                    "-c",
                    "user.email=seat@example.invalid",
                ])
                .args([
                    "-c",
                    "core.hooksPath=/dev/null",
                    "-c",
                    "commit.gpgSign=false",
                ])
                .args(args)
                .env("GIT_COMMITTER_DATE", format!("@{at} +0000"))
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "git {args:?}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        };
        const DAY: i64 = 24 * 60 * 60;
        let start = 1_700_000_000;
        git(start, &["init", "-q"]);
        for (day, message) in [
            (1, "a-1 and a-2 noted"),
            (5, "a-2 noted"),
            (6, "a-3 filed\n\n- a-2 cited a deed"),
        ] {
            git(
                start + day * DAY,
                &["commit", "-q", "--allow-empty", "-m", message],
            );
        }
        // SAFETY: the test holds the environment lock.
        unsafe {
            std::env::set_var("VISSUE_ROOT", &tracker);
            std::env::set_var("VISSUE_NO_ROUTE", "1");
            std::env::remove_var("ISSUE_ROOT");
            std::env::remove_var("VISSUE_PREFIX");
        }
        let newest = newest_commits(start + 4 * DAY);
        assert_eq!(
            newest,
            HashMap::from([
                ("a-2".to_string(), start + 6 * DAY),
                ("a-3".to_string(), start + 6 * DAY),
            ])
        );
    }

    fn write_text(path: &std::path::Path, body: &str) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(path, body).unwrap();
    }

    /// `reap --apply` on a finished node with a gone older-tag hold.
    /// The tracker names `other-seat`.
    /// The release text is only the naming line for that hold.
    /// `reap` adds the mail line and the idle summary after it.
    /// The tracker file is byte-equal and `HEAD` stays the seed commit.
    #[test]
    fn release_naming_only_reap_leaves_the_tracker_file() {
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        let tracker = dir.path().join("tracker");
        let issues = tracker.join("Software/Software/issues.org");
        write_text(
            &issues,
            "\
#+TITLE: Software issues
#+VISSUE: 1
#+CATEGORY: Software
#+TODO: TODO STARTED BLOCKED | DONE CANCELLED

* STARTED [#C] Hand a heading back
:PROPERTIES:
:ID:         Software-ai7h
:CLAIMED_BY: other-seat
:END:
",
        );
        write_text(&tracker.join("vissue.toml"), "prefix = \"Software\"\n");
        let git = |args: &[&str]| {
            let out = crate::git_cmd()
                .arg("-C")
                .arg(&tracker)
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "git {args:?}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8_lossy(&out.stdout).into_owned()
        };
        git(&["init", "-q"]);
        git(&["config", "user.email", "seat@example.invalid"]);
        git(&["config", "user.name", "seat"]);
        git(&["config", "core.hooksPath", "/dev/null"]);
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "seed"]);
        let seed = git(&["rev-parse", "HEAD"]);
        let seeded = std::fs::read(&issues).unwrap();
        let state = dir.path().join("holder");
        let actor = crate::work_id("disk-saver@qi054obior:Software-ai7h");
        write_text(&state, &actor);
        let claimdag = format!(
            "#!/bin/sh\nstate='{state}'\ncmd=\"$1\"\nid=\"$2\"\ncase \"$cmd\" in\n  get)\n    [ -f \"$state\" ] || {{ echo 'not found' >&2; exit 1; }}\n    h=$(cat \"$state\")\n    echo \"$id done task gen=2 assignee=$h\" ;;\n  release)\n    echo 'release: status done' >&2; exit 1 ;;\n  *) echo \"unexpected $cmd\" >&2; exit 1 ;;\nesac\n",
            state = state.display(),
        );
        crate::install_executable(&bin.join("claimdag"), claimdag).unwrap();
        let claims = concat!(
            "#!/bin/sh\ncase \"$1\" in\n  claims) printf '%s\\n' '",
            r#"[{"id":"Software-ai7h","holder":"disk-saver","title":"Hand a heading back","claimed_at":"[2020-01-01 Wed 00:00]"}]"#,
            "' ;;\n  *) exit 0 ;;\nesac\n",
        );
        crate::install_executable(&bin.join("vissue"), claims).unwrap();
        let run = dir.path().join("run");
        let hold = run.join("ljos").join(format!("hold-{actor}"));
        write_text(
            &hold,
            "disk-saver@qi054obior\ndisk-saver\n999999999\ngone\n2026-12-08T00:00:00Z\nSoftware-ai7h\n-\n",
        );
        let home = dir.path().join("home");
        std::fs::create_dir_all(&home).unwrap();
        unsafe {
            std::env::set_var("XDG_RUNTIME_DIR", &run);
            std::env::set_var("VISSUE_ROOT", &tracker);
            std::env::set_var("VISSUE_NO_ROUTE", "1");
            std::env::set_var("LJOS_SEAT", "disk-saver");
            std::env::set_var("LJOS_TRACKER_GIT", "commit");
            std::env::set_var("LJOS_HOOKD", "off");
            std::env::set_var("PACKSET_URL", "off");
            std::env::set_var("HOME", &home);
            std::env::remove_var("CLAIMDAG_DIR");
            std::env::remove_var("ISSUE_ROOT");
            std::env::remove_var("VISSUE_PREFIX");
        }
        let _path = crate::prepend_path(&bin);
        let said = reap(std::time::Duration::from_secs(1), true).unwrap();
        assert!(
            said.contains(concat!(
                "released Software-ai7h under disk-saver@qi054obior, ",
                "another conversation of seat disk-saver (gone, held since ",
            )),
            "m8b named: {said}"
        );
        assert!(!hold.exists(), "m8b hold: {said}");
        let board = std::fs::read(&issues).unwrap();
        assert_eq!(board, seeded, "m8b tracker:\n{said}");
        let text = String::from_utf8_lossy(&board);
        assert!(
            !text.contains("Released by"),
            "m8b logbook:\n{said}\n{text}"
        );
        assert_eq!(git(&["rev-parse", "HEAD"]), seed, "m8b head:\n{said}");
    }
}

#[cfg(test)]
mod log_tests {
    #[test]
    fn recall_log_appends_one_line_per_call() {
        let _env_read = crate::test_env_read_lock();
        // Its own directory, not XDG_STATE_HOME: other tests set that env
        // in parallel, and a shared env made this flake.
        let dir = tempfile::tempdir().unwrap();
        let logs = dir.path().join("ljos");
        crate::log_recall_in(&logs, "recall", "a-1");
        crate::log_recall_in(&logs, "search", "two\nlines");
        let log = std::fs::read_to_string(logs.join("recall.log")).unwrap();
        let lines: Vec<_> = log.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].ends_with(" recall a-1"));
        assert!(lines[1].ends_with(" search two lines"));
    }
}
