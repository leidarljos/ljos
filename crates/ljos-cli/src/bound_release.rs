//! Authorization for a checkout bound to a signed release ticket.
use super::*;

/// What the signature check made of an issue's seat ballots: the legacy
/// unsigned ones it let count, and the ones it left out, each with why.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeatSignatures {
    pub legacy: Vec<String>,
    pub left_out: Vec<(String, String)>,
}

impl SeatSignatures {
    /// `ballots` without the ones left out.
    #[must_use]
    pub fn counted(&self, ballots: &[Value]) -> Vec<Value> {
        ballots
            .iter()
            .filter(|b| {
                let agent = b["agent"].as_str().map(str::trim);
                !self.left_out.iter().any(|(v, _)| Some(v.as_str()) == agent)
            })
            .cloned()
            .collect()
    }

    /// What a cite says after its count: the legacy and the left-out
    /// ballots, by name.
    #[must_use]
    pub fn said(&self) -> String {
        let mut out = String::new();
        if !self.legacy.is_empty() {
            out.push_str(&format!("; legacy unsigned: {}", self.legacy.join(", ")));
        }
        if !self.left_out.is_empty() {
            let why: Vec<&str> = self.left_out.iter().map(|(_, w)| w.as_str()).collect();
            out.push_str(&format!("; left out: {}", why.join("; ")));
        }
        out
    }
}

/// The seat ballots on `issue` that fail their signature check, said as
/// one refusal. A seat that does not stand ([`slot::stands`]) and is not
/// under a slot this issue already held when its pin was introduced
/// ([`slot::problems`]) is left out and named, and the rest still decide.
/// `Ok` when every other seat ballot is signed under its pinned key or is
/// legacy unsigned (in its issue's entry before the tracker's first pin,
/// by commit order: [`ballot_sig::recorded_before_signing`]).
///
/// # Errors
///
/// The refusal naming each ballot that does not count, or the pin file
/// when it names a seat twice or has lost a pin the tracker committed:
/// either would re-pin that seat or drop its ballots.
pub fn check_seat_signatures(
    issue: &str,
    ballots: &[Value],
    personas: &std::collections::BTreeSet<String>,
) -> std::result::Result<SeatSignatures, String> {
    const LEGACY_DATING_UNAVAILABLE: &str =
        "not a git checkout: pre-signing ballots cannot be dated, reported as unsigned";
    let seats = seat_ballots(ballots, personas);
    if seats.is_empty() {
        return Ok(SeatSignatures::default());
    }
    let tracker_root = ballot_sig::pin_root_for(issue);
    let tracker_is_git = tracker_root
        .as_deref()
        .map(ballot_sig::tracker_is_git_checkout_in);
    let can_date_legacy = tracker_is_git == Some(true);
    let v = issue_record(issue).map_err(|e| format!("{issue}: not readable: {e:#}"))?;
    let legacy_cache: std::cell::RefCell<std::collections::HashMap<(String, String), bool>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    let legacy = |voter: &str, choice: &str| {
        if !can_date_legacy {
            return false;
        }
        let key = (voter.to_string(), choice.to_string());
        if let Some(&cached) = legacy_cache.borrow().get(&key) {
            return cached;
        }
        let res = tracker_root.as_deref().is_some_and(|root| {
            ballot_sig::recorded_before_signing_in(root, issue, voter, choice).unwrap_or(false)
        });
        legacy_cache.borrow_mut().insert(key, res);
        res
    };
    let notes = ballot_sig::notes_of(&v);
    let pins = match tracker_root.as_deref() {
        Some(root) => ballot_sig::pins_for_check_in(root)
            .map(|(pins, _)| pins)
            .map_err(|e| {
                format!(
                    "{issue}: the seat pins are not one key per seat, so it decides nothing for a push: {e:#}"
                )
            })?,
        None => std::collections::BTreeMap::new(),
    };
    if can_date_legacy {
        if let Some(root) = tracker_root.as_deref() {
            slot::require_tracker_history(root)?;
        }
    }
    let dropped = match tracker_root.as_deref() {
        Some(root) => slot::dropped_pins_in(root, &pins),
        None => Vec::new(),
    };
    if !dropped.is_empty() {
        return Err(format!(
            "{issue}: the tracker committed the pin {} and the pin file no longer holds it, so it decides nothing for a push; a pin once committed stays",
            dropped.join(", ")
        ));
    }
    let starts = match tracker_root.as_deref() {
        Some(root) => slot::starts_in(root)?,
        None => None,
    };
    let stands_cache: std::cell::RefCell<std::collections::HashMap<String, bool>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
    let stands = |seat: &str| {
        if let Some(&cached) = stands_cache.borrow().get(seat) {
            return cached;
        }
        let res = match tracker_root.as_deref() {
            Some(root) => slot::stands_in(
                root,
                seat,
                pins.get(seat).map(String::as_str),
                starts.as_deref(),
            )
            .unwrap_or(false),
            None => match starts.as_deref() {
                None => slot::standing(seat),
                Some(_) => false,
            },
        };
        stands_cache.borrow_mut().insert(seat.to_string(), res);
        res
    };
    let before_pin = |note: &str, voter: &str| match pins.get(voter) {
        Some(key) => match tracker_root.as_deref() {
            Some(root) => match slot::recorded_before_pin_in(root, issue, note, voter, key) {
                Ok(Some(before)) => before,
                // Not a git checkout: there is no commit order to refuse on.
                Ok(None) => true,
                // Incomplete history must not count the slot.
                Err(_) => false,
            },
            None => true,
        },
        None => false,
    };
    let signed = |voter: &str| {
        notes
            .iter()
            .filter_map(|n| ballot_sig::parse_note(n))
            .any(|n| n.voter == voter)
    };
    let tracker = tracker_root
        .as_deref()
        .map(slot::tracker_id_in)
        .unwrap_or_else(|| "-".to_string());
    let mut left_out = Vec::new();
    let mut kept = Vec::new();
    for (voter, choice) in seats {
        let old = !signed(voter) && legacy(voter, choice);
        let why = if old || stands(voter) {
            None
        } else {
            slot::problems(
                &tracker,
                issue,
                &[(voter, choice)],
                &notes,
                &pins,
                &stands,
                &before_pin,
            )
            .into_iter()
            .next()
        };
        match why {
            Some(why) => left_out.push((voter.to_string(), why)),
            None => kept.push((voter, choice)),
        }
    }
    let (mut problems, old) = ballot_sig::seat_check(issue, &kept, &notes, &pins, &legacy);
    if tracker_is_git == Some(false)
        && problems
            .iter()
            .any(|problem| problem.ends_with("ballot is unsigned"))
    {
        problems.push(LEGACY_DATING_UNAVAILABLE.to_string());
    }
    if !problems.is_empty() {
        return Err(format!(
            "the seat ballots on {issue} are not all signed, so it decides nothing for a push: {}",
            problems.join("; ")
        ));
    }
    Ok(SeatSignatures {
        legacy: old,
        left_out,
    })
}

#[cfg(test)]
mod seat_signature_tests {
    use super::*;

    #[test]
    fn a_non_git_tracker_root_is_named_when_legacy_dating_is_unavailable() {
        let _env_read = crate::test_env_read_lock();
        let _lock = crate::test_env_lock();
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("tracker");
        let bin = temp.path().join("bin");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        let vissue = bin.join("vissue");
        crate::install_executable(
            &vissue,
            "#!/bin/sh\ncase \"$1\" in\n  show) printf '{\"id\":\"%s\",\"logbook\":[]}' \"$2\" ;;\n  *) exit 1 ;;\nesac\n",
        )
        .unwrap();
        let path = std::env::var_os("PATH").unwrap_or_default();
        let joined =
            std::env::join_paths(std::iter::once(bin.clone()).chain(std::env::split_paths(&path)))
                .unwrap();
        crate::with_env_mutation(|| {
            std::env::set_var("PATH", &joined);
            std::env::set_var("VISSUE_ROOT", &root);
        });
        let ballots: Vec<Value> =
            serde_json::from_str(r#"[{"agent":"ljosbot","choice":"rail"}]"#).unwrap();
        let err = check_seat_signatures("probe-old", &ballots, &std::collections::BTreeSet::new())
            .unwrap_err();
        assert!(
            err.contains(
                "not a git checkout: pre-signing ballots cannot be dated, reported as unsigned"
            ),
            "{err}"
        );
    }
}

fn protected_push_outcome(
    label: &str,
    roster: &[String],
    rows: &[Value],
    personas: &std::collections::BTreeSet<String>,
    pusher: &str,
    quorum: usize,
    family: &dyn Fn(&str) -> Option<String>,
) -> std::result::Result<(), String> {
    if roster.len() == 1 {
        return if solo_vote_settles(&roster[0], rows) {
            Ok(())
        } else {
            Err(format!(
                "the only active seat {} has no settled vote on {label}",
                roster[0]
            ))
        };
    }
    let named: std::collections::BTreeSet<String> = roster
        .iter()
        .map(|seat| canonical_seat_name(seat))
        .filter(|seat| !seat.is_empty())
        .collect();
    let rows: Vec<Value> = if named.is_empty() {
        rows.to_vec()
    } else {
        rows.iter()
            .filter(|row| {
                let Some(agent) = row["agent"].as_str() else {
                    return false;
                };
                let (name, _) = holder_parts(agent);
                named.contains(&canonical_seat_name(&name))
                    || named.contains(&canonical_seat_name(agent))
            })
            .cloned()
            .collect()
    };
    protected_decision(label, &rows, personas, pusher, quorum, family).map(|_| ())
}

pub(super) fn decision(
    issue: &str,
    pusher: &str,
    quorum: usize,
) -> std::result::Result<(), String> {
    let tracker_root = ballot_sig::pin_root_for(issue);
    let roster = hook_timed("cleared_roster", || {
        tracker_root
            .as_deref()
            .map(crate::tracker_roster_names_in)
            .unwrap_or_else(crate::tracker_roster_names)
    });
    let (rows, personas) = hook_timed("cleared_cite", || cite_ballots(issue))?;
    let rows = {
        if roster.len() != 1 {
            // Verification can only remove candidates from this upper bound.
            let possible: std::collections::BTreeSet<_> = seat_ballots(&rows, &personas)
                .into_iter()
                .map(|(agent, _)| holder_parts(agent).0)
                .collect();
            let own = holder_parts(pusher).0;
            if possible.len() < quorum || possible.iter().all(|seat| seat == &own) {
                return Err(format!(
                    "{issue} cannot reach the independent quorum of {quorum}: ballots from {} distinct seats",
                    possible.len()
                ));
            }
        }
        let signatures = check_seat_signatures(issue, &rows, &personas)?;
        if !signatures.legacy.is_empty() {
            return Err(format!(
                "{issue} requires signed ballots; {}",
                signatures.said()
            ));
        }
        let counted = signatures.counted(&rows);
        if let [seat] = roster.as_slice() {
            let choice = solo_choice(seat, seat_ballots(&counted, &personas))
                .ok_or_else(|| format!("{seat} has no settled signed ballot on {issue}"))?;
            return if NOT_A_GO.contains(&choice.to_ascii_lowercase().as_str()) {
                Err(format!("{seat} voted {choice} on {issue}"))
            } else {
                Ok(())
            };
        }
        counted
    };
    let card = hook_timed("cleared_card", || issue_record(issue).ok());
    let notes = card.as_ref().map(ballot_sig::notes_of).unwrap_or_default();
    let pins = hook_timed("cleared_pins", || match tracker_root.as_deref() {
        Some(root) => ballot_sig::pins_for_check_in(root)
            .map(|(pins, _)| pins)
            .unwrap_or_default(),
        None => std::collections::BTreeMap::new(),
    });
    let tracker = hook_timed("cleared_tracker", || {
        tracker_root
            .as_deref()
            .map(slot::tracker_id_in)
            .unwrap_or_else(|| "-".to_string())
    });
    let family = |voter: &str| slot::family_of(&tracker, issue, voter, &notes, &pins);
    hook_timed("cleared_settle", || {
        protected_push_outcome(issue, &roster, &rows, &personas, pusher, quorum, &family)
    })
}

/// Whether `counted` seat ballots let a protected push on `issue` go on.
///
/// They must agree on an option that does not send the work back, `quorum`
/// seats must have voted, not all of them `pusher`, and they must run
/// `min(quorum, 2)` model families. Two conversations of one seat are one
/// seat. A seat's family is what `family` returns. A seat it does not name
/// is a family of its own.
///
/// # Errors
///
/// Why the push waits, naming the ballots counted.
fn protected_decision(
    issue: &str,
    counted: &[Value],
    personas: &std::collections::BTreeSet<String>,
    pusher: &str,
    quorum: usize,
    family: &dyn Fn(&str) -> Option<String>,
) -> std::result::Result<String, String> {
    let d = seats_decide(issue, counted, personas, pusher)?;
    if NOT_A_GO.contains(&d.choice.trim().to_ascii_lowercase().as_str()) {
        return Err(format!(
            "the seats on {issue} decide {}, which sends the work back rather than on; counted {}",
            d.choice, d.counted
        ));
    }
    let mut seats = std::collections::BTreeMap::new();
    for (agent, _) in seat_ballots(counted, personas) {
        seats.entry(holder_parts(agent).0).or_insert(agent);
    }
    if seats.len() < quorum {
        return Err(format!(
            "{} of the {quorum} seats a protected push needs voted on {issue}; counted {}",
            seats.len(),
            d.counted
        ));
    }
    let own = holder_parts(pusher).0;
    if seats.keys().all(|seat| *seat == own) {
        return Err(format!(
            "the only seat that voted on {issue} is {own}, the seat pushing; counted {}",
            d.counted
        ));
    }
    let families: std::collections::BTreeSet<String> = seats
        .iter()
        .map(|(seat, agent)| family(agent).unwrap_or_else(|| format!("{seat}'s own")))
        .collect();
    let need = quorum.min(2);
    if families.len() < need {
        let one = families.iter().next().cloned().unwrap_or_default();
        return Err(format!(
            "every seat on {issue} runs {one}, and a protected push needs {need} model families; counted {}",
            d.counted
        ));
    }
    Ok(format!(
        "{issue} decides {} with {} seats from {} model families; counted {}",
        d.choice,
        seats.len(),
        families.len(),
        d.counted
    ))
}

/// The ballots that count toward a push cite, as `(agent, choice)`. A
/// persona's ballot, a Jev ballot (`judge:MODEL`), or a caster's persona
/// ballot of a standing seat or the person, is left out: a seat can write
/// personas and have them vote with it.
fn seat_ballots<'a>(
    ballots: &'a [Value],
    personas: &std::collections::BTreeSet<String>,
) -> Vec<(&'a str, &'a str)> {
    ballots
        .iter()
        .filter_map(|b| Some((b["agent"].as_str()?.trim(), b["choice"].as_str()?)))
        .filter(|(agent, _)| {
            !personas.contains(*agent)
                && !agent.starts_with("judge:")
                && ballot_sig::parse_caster_persona_voter(agent).is_none()
        })
        .collect()
}

/// The option an issue's seat ballots decide for a push cite. Only seat
/// ballots count: persona ballots and Jev ballots (`judge:MODEL`) are
/// left out before anything is weighed, so they can neither pass a push
/// nor block one. The seats that voted have to agree, and at least one of
/// them has to be a seat other than `pusher`, the seat asking to push: a
/// seat that votes alone on its own issue has not been checked by anyone.
/// Every answer names the seat ballots counted and how many were left out.
///
/// # Errors
///
/// The refusal, naming the seat ballots it counted.
pub fn seats_decide(
    cite: &str,
    ballots: &[Value],
    personas: &std::collections::BTreeSet<String>,
    pusher: &str,
) -> std::result::Result<SeatDecision, String> {
    let seats = seat_ballots(ballots, personas);
    let advice = ballots
        .iter()
        .filter(|b| b["agent"].as_str().is_some() && b["choice"].as_str().is_some())
        .count()
        - seats.len();
    let left_out = match advice {
        0 => String::new(),
        1 => "; 1 persona or judge ballot left out".to_string(),
        n => format!("; {n} persona and judge ballots left out"),
    };
    let counted = if seats.is_empty() {
        "no seat ballot".to_string()
    } else {
        seats
            .iter()
            .map(|(a, c)| format!("{a} for {c}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let Some(&(_, choice)) = seats.first() else {
        return Err(format!(
            "no seat voted on {cite}, so it decides nothing for a push{left_out}; \
             a seat votes, or the person approves this push"
        ));
    };
    if seats.iter().any(|(_, c)| *c != choice) {
        return Err(format!(
            "the seats on {cite} split, so it decides nothing for a push: counted {counted}{left_out}"
        ));
    }
    if seats.iter().all(|(a, _)| *a == pusher) {
        return Err(format!(
            "the only seat ballot on {cite} is from {pusher}, the seat pushing: counted {counted}{left_out}; \
             another seat votes {choice}, or the person approves this push"
        ));
    }
    Ok(SeatDecision {
        choice: choice.to_string(),
        counted: format!("{counted}{left_out}"),
    })
}

/// An issue's ballots and the persona names to leave out of them. The
/// rows are what [`panel_gate::signed_release::counted_ballots`] keeps of `vissue vote
/// --json`, the same rows [`ballot_rows`] hands to consensus.
fn cite_ballots(
    cite: &str,
) -> std::result::Result<(Vec<Value>, std::collections::BTreeSet<String>), String> {
    let ballots = raw_ballot_rows(cite)
        .map_err(|e| format!("{cite}: the ballots are not readable: {e:#}"))?;
    let ballots = panel_gate::signed_release::counted_ballots(cite, &ballots);
    Ok((ballots, cite_roster(cite)?))
}

/// The persona names a push cite leaves out: the pack's roster. An empty
/// roster is an answer from the pack. `PACKSET_URL=off` is not an answer.
///
/// # Errors
///
/// The roster cannot be read, including when the pack is off. A persona's
/// ballot cannot be told from a seat's, so no cite stands until the pack
/// answers.
pub fn cite_roster(cite: &str) -> std::result::Result<std::collections::BTreeSet<String>, String> {
    match personas_from_pack() {
        Ok(personas) => Ok(personas
            .into_iter()
            .map(|p| p.name.trim().to_string())
            .collect()),
        Err(e) => Err(format!(
            "{cite}: the roster is not readable, so persona ballots cannot be left out: {e:#}"
        )),
    }
}

#[cfg(test)]
mod signed_quorum_tests {
    use super::*;

    #[test]
    fn bound_quorum_keeps_roster_persona_family_and_hold_rules() {
        let _env_read = crate::test_env_read_lock();
        let rows = |names: &[&str], choice: &str| {
            names
                .iter()
                .map(|name| serde_json::json!({"agent":name,"choice":choice}))
                .collect::<Vec<_>>()
        };
        let roster = vec!["alpha".to_string(), "beta".to_string(), "gamma".to_string()];
        let personas = ["adviser".to_string()].into_iter().collect();
        let family = |agent: &str| Some(if agent == "gamma" { "two" } else { "one" }.to_owned());
        let decide = |names: &[&str], choice: &str| {
            protected_push_outcome(
                "fixture",
                &roster,
                &rows(names, choice),
                &personas,
                "alpha",
                2,
                &family,
            )
        };
        assert!(decide(&["alpha", "gamma"], "approve").is_ok());
        assert!(decide(&["alpha", "gamma"], "hold").is_err());
        assert!(decide(&["alpha", "beta"], "approve").is_err());
        assert!(decide(&["alpha", "adviser", "judge:third", "other"], "approve").is_err());
    }
}

#[cfg(test)]
mod packet_root_tests {
    use super::*;
    use std::path::Path;

    fn write_text(path: &Path, body: &str) {
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(path, body).unwrap();
    }

    fn git(dir: &Path, args: &[&str]) {
        let mut cmd = crate::git_cmd();
        let out = cmd.arg("-C").arg(dir).args(args).output().unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn git_stdout(dir: &Path, args: &[&str]) -> String {
        let mut cmd = crate::git_cmd();
        let out = cmd.arg("-C").arg(dir).args(args).output().unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    fn set_env(key: &str, value: &str) {
        crate::with_env_mutation(|| unsafe { std::env::set_var(key, value) });
    }

    fn unset_env(key: &str) {
        crate::with_env_mutation(|| unsafe { std::env::remove_var(key) });
    }

    fn note_line(text: &str) -> String {
        format!("- Note: \"{text}\" [2026-12-18 Fri 09:00]\n")
    }

    fn board(notes: &str) -> String {
        format!(
            "\
#+TODO: TODO STARTED | DONE CANCELLED\n\
\n\
* TODO [#C] Rooted\n\
:PROPERTIES:\n\
:ID:         tasks-root1\n\
:END:\n\
:LOGBOOK:\n\
{notes}\
:END:\n\
:VOTES:\n\
[2026-12-18 Fri 09:00] ada: ship used=none confidence=0.9\n\
[2026-12-18 Fri 09:01] bea: ship used=none confidence=0.9\n\
:END:\n\
Body.\n"
        )
    }

    fn empty_pack() -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { break };
                let mut buf = [0u8; 4096];
                let _ = std::io::Read::read(&mut stream, &mut buf);
                let body = r#"{"version":"0.13.0","atoms":[]}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = std::io::Write::write_all(&mut stream, resp.as_bytes());
            }
        });
        format!("http://{addr}")
    }

    /// A review packet is `VISSUE_ROOT` and is not a git checkout. The issue
    /// lives in the configured git tracker. Pin order, the tracker id, the
    /// seat pins, and the seat roster are read there. A packet `seats` list
    /// does not replace that roster. A missing issue does not plant
    /// `.ljos-seat-keys` in the packet, and a guessed working directory is
    /// not a tracker root. A script `vissue` that prints the issue counts;
    /// an executable `vissue` still fails before a key is pinned when the
    /// files do not hold the id.
    #[test]
    fn a_packet_root_reads_the_configured_git_tracker() {
        let _env_read = crate::test_env_read_lock();
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let tracker = dir.path().join("tracker");
        let packet = dir.path().join("packet");
        let tasks = tracker.join("Software/tasks");
        let reviews = packet.join("Packet/reviews");
        let home = dir.path().join("home");
        let bin = dir.path().join("bin");
        std::fs::create_dir_all(&tasks).unwrap();
        std::fs::create_dir_all(&reviews).unwrap();
        std::fs::create_dir_all(home.join(".config")).unwrap();
        std::fs::create_dir_all(&bin).unwrap();

        let launcher = ed25519_dalek::SigningKey::from_bytes(&[4u8; 32]);
        let ada = ed25519_dalek::SigningKey::from_bytes(&[5u8; 32]);
        let bea = ed25519_dalek::SigningKey::from_bytes(&[6u8; 32]);
        let launcher_hex = hex::encode(launcher.verifying_key().to_bytes());
        let ada_hex = hex::encode(ada.verifying_key().to_bytes());
        let bea_hex = hex::encode(bea.verifying_key().to_bytes());
        let ada_sig = ballot_sig::sign_with(&ada, "tasks-root1", "ada", "ship");
        let bea_sig = ballot_sig::sign_with(&bea, "tasks-root1", "bea", "ship");
        let signed = format!("{}{}", note_line(&ada_sig), note_line(&bea_sig));
        let issues = tasks.join("issues.org");
        write_text(
            &tracker.join("vissue.toml"),
            "prefix = \"Software\"\nseats = [\"ada\", \"bea\"]\n",
        );
        write_text(&issues, &board(&signed));
        write_text(
            &tracker.join(ballot_sig::PIN_FILE),
            &format!("ljosbot {launcher_hex}\nada {ada_hex}\nbea {bea_hex}\n"),
        );
        write_text(
            &packet.join("vissue.toml"),
            "prefix = \"Packet\"\nseats = [\"solo\"]\n",
        );
        write_text(
            &reviews.join("issues.org"),
            "\
#+TODO: TODO | DONE\n\
\n\
* TODO [#C] Packet\n\
:PROPERTIES:\n\
:ID:         reviews-aaaa\n\
:END:\n",
        );
        git(&tracker, &["init"]);
        git(&tracker, &["config", "user.name", "Ada Tester"]);
        git(&tracker, &["config", "user.email", "ada@example.com"]);
        git(&tracker, &["add", "."]);
        git(&tracker, &["commit", "-m", "pins and ballots"]);
        let root_sha = git_stdout(&tracker, &["rev-list", "--max-parents=0", "HEAD"]);
        assert_ne!(root_sha, "-");
        let ada_slot = slot::sign(
            &launcher,
            &root_sha,
            "tasks-root1",
            "ada",
            "grok",
            "run-ada",
            &ada_hex,
            "ljosbot",
        );
        let bea_slot = slot::sign(
            &launcher,
            &root_sha,
            "tasks-root1",
            "bea",
            "grok",
            "run-bea",
            &bea_hex,
            "ljosbot",
        );
        let with_slots = format!("{}{}{}", signed, note_line(&ada_slot), note_line(&bea_slot));
        write_text(&issues, &board(&with_slots));
        git(&tracker, &["add", "."]);
        git(&tracker, &["commit", "-m", "slots"]);

        let seat_key = dir.path().join("ada.key");
        write_text(&seat_key, core::str::from_utf8(&[7u8; 32]).unwrap());
        crate::install_executable(
            &bin.join("vissue"),
            "#!/bin/sh\ncase \"$1\" in\n  vote) printf '%s\\n' '[{\"agent\":\"ada\",\"choice\":\"ship\"},{\"agent\":\"bea\",\"choice\":\"ship\"}]' ;;\n  children) printf '%s\\n' '[]' ;;\n  show)\n    if [ \"$2\" = \"tasks-stub1\" ]; then printf '%s\\n' '{\"id\":\"tasks-stub1\",\"title\":\"Stub\"}'; else exit 1; fi\n    ;;\n  *) exit 1 ;;\nesac\n",
        )
        .unwrap();
        let elf_bin = dir.path().join("elf-bin");
        std::fs::create_dir_all(&elf_bin).unwrap();
        crate::install_executable(&elf_bin.join("vissue"), "\x7fELF").unwrap();
        let pack = empty_pack();
        let tracker_s = tracker.display().to_string();
        let packet_s = packet.display().to_string();
        let cfg = dir.path().join("config.toml");
        write_text(&cfg, &format!("root = \"{tracker_s}\"\n"));
        let path = std::env::var_os("PATH").unwrap_or_default();
        let joined =
            std::env::join_paths(std::iter::once(bin.clone()).chain(std::env::split_paths(&path)))
                .unwrap();
        let cfg_s = cfg.display().to_string();
        let key_s = seat_key.display().to_string();
        let home_s = home.display().to_string();
        let joined_s = joined.to_string_lossy().into_owned();
        set_env("VISSUE_ROOT", &packet_s);
        set_env("ISSUE_ROOT", &packet_s);
        set_env("VISSUE_CONFIG", &cfg_s);
        set_env("VISSUE_PREFIX", "Packet");
        set_env("VISSUE_NO_ROUTE", "");
        set_env("LJOS_IN_REPO", "");
        set_env("VISSUE_IN_REPO", "");
        set_env("LJOS_SEAT", "ada");
        set_env("VISSUE_AGENT", "ada");
        set_env("LJOS_SEAT_KEY", &key_s);
        set_env("HOME", &home_s);
        set_env("XDG_CONFIG_HOME", home.join(".config").to_str().unwrap());
        set_env("XDG_DATA_HOME", home.join(".local/share").to_str().unwrap());
        set_env("PATH", &joined_s);
        set_env("PACKSET_URL", &pack);

        assert_eq!(slot::tracker_id(), "-");
        assert_eq!(slot::tracker_id_for("tasks-root1"), root_sha);
        assert_eq!(
            ballot_sig::pin_root_for("tasks-root1").as_deref(),
            Some(tracker.as_path())
        );
        let card = issue_record("tasks-root1").expect("issue in the configured tracker");
        let notes = ballot_sig::notes_of(&card);
        assert!(
            notes.iter().any(|note| note.starts_with("slot: ada")),
            "{notes:?}"
        );
        let rows = vec![
            serde_json::json!({"agent": "ada", "choice": "ship"}),
            serde_json::json!({"agent": "bea", "choice": "ship"}),
        ];
        let families = slot::ballot_families("tasks-root1", &rows, &[]);
        let grok: std::collections::BTreeSet<_> = families
            .get("grok")
            .map(|names| names.iter().cloned().collect())
            .unwrap_or_default();
        assert_eq!(
            grok,
            ["ada".to_string(), "bea".to_string()].into(),
            "{families:?}"
        );
        let signatures =
            check_seat_signatures("tasks-root1", &rows, &std::collections::BTreeSet::new())
                .unwrap_or_else(|err| panic!("{err}"));
        assert!(signatures.legacy.is_empty(), "{signatures:?}");
        assert!(signatures.left_out.is_empty(), "{signatures:?}");
        let err = decision("tasks-root1", "ada", 2).unwrap_err();
        assert!(err.contains("runs grok"), "{err}");
        assert!(
            !err.contains("solo"),
            "packet seats overrode the configured tracker roster: {err}"
        );
        assert!(!packet.join(ballot_sig::PIN_FILE).exists());

        let missing = ballot_sig::sign_ballot("tasks-missing", "ada", "ship").unwrap_err();
        let missing = format!("{missing:#}");
        assert!(missing.contains("not in the tracker"), "{missing}");
        assert!(
            !packet.join(ballot_sig::PIN_FILE).exists(),
            "a missing issue planted a pin file in the packet"
        );

        let elf_joined =
            std::env::join_paths(std::iter::once(elf_bin).chain(std::env::split_paths(&path)))
                .unwrap();
        let pins_before = std::fs::read(tracker.join(ballot_sig::PIN_FILE)).unwrap();
        set_env("PATH", &elf_joined.to_string_lossy());
        let executable = ballot_sig::sign_ballot("tasks-stub1", "ada", "ship").unwrap_err();
        let executable = format!("{executable:#}");
        assert!(executable.contains("not in the tracker"), "{executable}");
        assert!(
            !packet.join(ballot_sig::PIN_FILE).exists(),
            "an executable vissue pinned a key for an issue the files do not hold"
        );
        assert_eq!(
            std::fs::read(tracker.join(ballot_sig::PIN_FILE)).unwrap(),
            pins_before
        );
        set_env("PATH", &joined_s);
        let stubbed = ballot_sig::sign_ballot("tasks-stub1", "ada", "ship");
        let stubbed = stubbed
            .as_ref()
            .err()
            .map(|err| format!("{err:#}"))
            .unwrap_or_default();
        assert!(
            !stubbed.contains("not in the tracker"),
            "a stub that prints the issue was refused before signing: {stubbed}"
        );

        let bare = dir.path().join("bare.toml");
        write_text(&bare, "prefix = \"Nope\"\n");
        let empty = dir.path().join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        let back = crate::process_cwd().unwrap();
        std::env::set_current_dir(&empty).unwrap();
        struct Back(std::path::PathBuf);
        impl Drop for Back {
            fn drop(&mut self) {
                let _ = std::env::set_current_dir(&self.0);
            }
        }
        let _back = Back(back);
        set_env("VISSUE_CONFIG", bare.to_str().unwrap());
        unset_env("VISSUE_ROOT");
        unset_env("ISSUE_ROOT");
        unset_env("VISSUE_PREFIX");
        unset_env("LJOS_IN_REPO");
        unset_env("VISSUE_IN_REPO");
        assert_eq!(ballot_sig::pin_root_for("tasks-guess1"), None);
    }
}
