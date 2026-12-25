//! The `jev` row of `ljos doctor`.
//!
//! A hook stays silent when a judge does not answer, so this row is where a
//! person learns that a setting does nothing or that answers come too late.
//! A mistake in the settings fails the row. What passes by itself, such as
//! a judge that is resting, is told and does not.

use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

use serde_json::Value;

use super::{health, judge_name, ledger, usable, Backend, Config, Judge, DECISIONS};

/// How many of the last calls the row judges by.
const RECENT: usize = 20;

/// What the settings are held against.
struct Seen<'a> {
    spent: f64,
    calls: u64,
    cached: u64,
    state: Option<&'a Path>,
    log: &'a [Value],
    now: u64,
}

/// The `jev` row in `ljos doctor`, only on a machine with a Jev file: off,
/// on without a judge that can be asked, or on with this month's spend,
/// followed by what is wrong with the settings and how the calls went.
#[must_use]
pub fn doctor_row() -> Option<crate::Habitat> {
    let path = super::config_path();
    let text = std::fs::read_to_string(&path).ok()?;
    let state = ledger::state_dir();
    let (state, ok) = row(
        &text,
        &Seen {
            spent: ledger::month_cost().unwrap_or(0.0),
            calls: ledger::month_calls(),
            cached: ledger::month_count("cached"),
            state: state.as_deref(),
            log: &ledger::read_log(),
            now: crate::epoch_s(),
        },
    )
    .unwrap_or_else(|e| (format!("{}: {e}", path.display()), false));
    Some(crate::Habitat {
        name: "jev",
        state,
        ok,
    })
}

fn row(text: &str, seen: &Seen<'_>) -> Result<(String, bool), toml::de::Error> {
    let cfg: Config = toml::from_str(text)?;
    if !cfg.enabled {
        return Ok(("off".to_string(), true));
    }
    let judges = asked(&cfg);
    let unusable: Vec<String> = judges
        .iter()
        .filter_map(|(name, j)| Some(format!("judge {name}: {}", cannot_ask(name, j)?)))
        .collect();
    let mode = if seen.spent >= cfg.monthly_usd {
        "capped"
    } else if unusable.len() == judges.len() {
        "on, but no judge can be asked"
    } else {
        "on"
    };
    let mut wrong = unread(text, &cfg);
    wrong.extend(misrouted(&cfg));
    wrong.extend(unusable);
    wrong.extend(judges.values().filter_map(open_key));
    let ok = wrong.is_empty();
    let told = [format!("{mode}  {}", summary(&cfg, seen))]
        .into_iter()
        .chain(wrong)
        .chain(judges.iter().flat_map(|(name, j)| notes(name, j, seen)))
        .chain(recent(seen.log))
        .chain(late(seen.log));
    Ok((told.collect::<Vec<_>>().join("; "), ok))
}

fn summary(cfg: &Config, seen: &Seen<'_>) -> String {
    let mut line = format!("{} {}", cfg.backend.name(), cfg.model);
    for (decision, _) in DECISIONS {
        if cfg.route.contains_key(*decision) {
            line.push_str(&format!(
                "  {decision}={}",
                cfg.route_of(decision).join("+")
            ));
        }
    }
    line.push_str(&format!(
        "  {} calls, {} cached  ${:.4} of ${:.2} this month",
        seen.calls, seen.cached, seen.spent, cfg.monthly_usd
    ));
    line
}

/// The judges that some decision goes to, by name.
fn asked(cfg: &Config) -> BTreeMap<String, Judge> {
    DECISIONS
        .iter()
        .flat_map(|(decision, _)| cfg.route_of(decision))
        .filter_map(|name| Some((name.clone(), cfg.judge(&name)?)))
        .collect()
}

/// The keys of the file that no setting reads.
fn unread(text: &str, cfg: &Config) -> Vec<String> {
    fn walk(file: &toml::Table, read: &toml::Table, under: &str, found: &mut Vec<String>) {
        for (key, value) in file {
            match (value, read.get(key)) {
                (_, None) => found.push(format!("{under}{key} is not a setting")),
                (toml::Value::Table(file), Some(toml::Value::Table(read))) => {
                    walk(file, read, &format!("{under}{key}."), found);
                }
                _ => {}
            }
        }
    }
    let mut found = Vec::new();
    if let (Ok(file), Ok(read)) = (text.parse::<toml::Table>(), toml::Table::try_from(cfg)) {
        walk(&file, &read, "", &mut found);
    }
    found
}

/// Routes for a decision or to a judge that does not exist.
fn misrouted(cfg: &Config) -> Vec<String> {
    let mut found = Vec::new();
    for (decision, names) in &cfg.route {
        if !DECISIONS.iter().any(|(d, _)| d == decision) {
            let known: Vec<&str> = DECISIONS.iter().map(|(d, _)| *d).collect();
            found.push(format!(
                "route.{decision} is not a decision ({})",
                known.join(", ")
            ));
        }
        let unknown: BTreeSet<&String> = names
            .iter()
            .filter(|name| cfg.judge(name).is_none())
            .collect();
        found.extend(
            unknown
                .iter()
                .map(|name| format!("route.{decision} names no judge: {name}")),
        );
    }
    found
}

/// Why a judge cannot be asked, when it cannot.
fn cannot_ask(name: &str, j: &Judge) -> Option<String> {
    if let Err(why) = j.price_in() {
        return Some(why.to_string());
    }
    if usable(name, j).is_some() {
        return None;
    }
    Some(if j.backend == Backend::Command {
        "no command is set, or its key source gave no key".to_string()
    } else if j.key_cmd.is_some() {
        "the key command gave no key".to_string()
    } else if let Some(file) = &j.key_file {
        format!("the key file {file} gave no key")
    } else if let Some(var) = &j.key_env {
        format!("{var} is not set")
    } else {
        "no key_file, key_cmd or key_env is set".to_string()
    })
}

/// A key file that other users of the machine can read.
fn open_key(j: &Judge) -> Option<String> {
    let file = j.key_file.as_ref()?;
    let mode = std::fs::metadata(super::expand(file))
        .ok()?
        .permissions()
        .mode();
    (mode & 0o077 != 0).then(|| format!("other users can read the key: chmod 600 {file}"))
}

/// What to know about a judge that can be asked.
fn notes(name: &str, j: &Judge, seen: &Seen<'_>) -> Vec<String> {
    let mut found = Vec::new();
    if j.backend != Backend::Command {
        if let Some(host) = open_host(&j.endpoint) {
            found.push(format!("judge {name}: {host} is asked over plain http"));
        }
    }
    let priced = j.usd_per_mtok_in.is_some_and(|usd| usd > 0.0);
    if j.backend == Backend::Chat && priced && j.usd_per_mtok_out.is_none() {
        found.push(format!(
            "judge {name}: no usd_per_mtok_out, so its output counts as free"
        ));
    }
    if let Some(why) = health::of(seen.state, &judge_name(j)).resting(seen.now) {
        found.push(format!("judge {name}: {why}"));
    }
    found
}

/// The host that a plain `http` endpoint sends to, unless it is this
/// machine.
fn open_host(endpoint: &str) -> Option<&str> {
    let authority = endpoint.strip_prefix("http://")?.split(['/', '?']).next()?;
    let at = authority.rfind('@').map_or(0, |i| i + 1);
    let host = match authority[at..].strip_prefix('[') {
        Some(v6) => v6.split(']').next()?,
        None => authority[at..].split(':').next()?,
    };
    let local = host == "localhost"
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback());
    (!local).then_some(host)
}

/// How the last calls ended, when some of them did not end in an answer,
/// with what the last of those said.
fn recent(log: &[Value]) -> Option<String> {
    let last: Vec<&Value> = log
        .iter()
        .rev()
        .filter(|row| ledger::is_call(row) && row["status"] != "cache")
        .take(RECENT)
        .collect();
    let mut ends: BTreeMap<&str, usize> = BTreeMap::new();
    for row in &last {
        *ends
            .entry(row["status"].as_str().unwrap_or("ok"))
            .or_default() += 1;
    }
    let answered = ends.remove("ok").unwrap_or(0);
    if ends.is_empty() {
        return None;
    }
    let mut line = format!("last {} calls: {answered} ok", last.len());
    for (status, n) in &ends {
        line.push_str(&format!(", {n} {status}"));
    }
    let why = last
        .iter()
        .flat_map(|row| row["attempts"].as_array().into_iter().flatten())
        .find_map(|a| Some((a["judge"].as_str()?, a["failure"].as_str()?)));
    if let Some((judge, failure)) = why {
        line.push_str(&format!(" (last: {judge}: {failure})"));
    }
    Some(line)
}

/// Whether the prompt's judge usually answers after the hook went on
/// without it.
fn late(log: &[Value]) -> Option<String> {
    let prompts: Vec<&Value> = log
        .iter()
        .rev()
        .filter(|row| row["kind"] == "hook" && row["status"] == "ok")
        .take(RECENT)
        .collect();
    let ms = ledger::median_latency(&prompts)?;
    let wait = crate::JEV_HOOK_BUDGET_MS;
    (ms > wait).then(|| {
        format!(
            "a prompt's answer takes {ms} ms and the hook waits {wait} ms, so most are not used \
             to pick memories"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::super::chat::Shape;
    use super::super::transport::Failure;
    use super::*;
    use serde_json::json;

    fn seen(log: &[Value]) -> Seen<'_> {
        Seen {
            spent: 0.5,
            calls: 7,
            cached: 2,
            state: None,
            log,
            now: 1_000,
        }
    }

    fn told(text: &str) -> (String, bool) {
        row(text, &seen(&[])).unwrap()
    }

    const LOCAL: &str = "enabled = true\nbackend = \"chat\"\nmodel = \"m\"\n\
        endpoint = \"http://127.0.0.1:9/v1\"\nusd_per_mtok_in = 0.0\n";

    #[test]
    fn a_working_judge_is_one_line() {
        let _env_read = crate::test_env_read_lock();
        assert_eq!(
            told(LOCAL),
            (
                "on  chat m  7 calls, 2 cached  $0.5000 of $4.00 this month".to_string(),
                true
            )
        );
        assert_eq!(told("enabled = false"), ("off".to_string(), true));
        assert!(row("enabled = 3", &seen(&[])).is_err());
    }

    #[test]
    fn a_setting_that_does_nothing_is_named() {
        let _env_read = crate::test_env_read_lock();
        let text = format!(
            "{LOCAL}budget = 5\n[params]\nseed = 1\n[judges.fast]\nbackend = \"chat\"\n\
             usd_per_mtok_in = 0.0\nmodle = \"x\"\n[route]\npromt = [\"fast\"]\n\
             audit = [\"fast\", \"slow\"]\n"
        );
        let (state, ok) = told(&text);
        assert!(!ok);
        for part in [
            "; budget is not a setting",
            "; judges.fast.modle is not a setting",
            "; route.promt is not a decision (prompt, ballot, audit, review)",
            "; route.audit names no judge: slow",
        ] {
            assert!(state.contains(part), "{part}: {state}");
        }
        assert!(!state.contains("seed"), "a parameter is passed on: {state}");
    }

    #[test]
    fn a_judge_that_cannot_be_asked_says_why() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("key");
        let file = missing.display();
        for (text, why) in [
            (
                format!("key_file = \"{file}\""),
                format!("judge default: the key file {file} gave no key"),
            ),
            (
                "backend = \"chat\"".to_string(),
                "judge default: chat backend needs usd_per_mtok_in".to_string(),
            ),
            (
                "backend = \"command\"".to_string(),
                "judge default: no command is set".to_string(),
            ),
            (
                String::new(),
                "judge default: no key_file, key_cmd or key_env is set".to_string(),
            ),
        ] {
            let (state, ok) = told(&format!("enabled = true\n{text}\n"));
            assert!(
                state.starts_with("on, but no judge can be asked  "),
                "{state}"
            );
            assert!(state.contains(&why), "{why}: {state}");
            assert!(!ok, "{state}");
        }
    }

    #[test]
    fn a_key_that_others_can_read_fails_the_row() {
        let _env_read = crate::test_env_read_lock();
        let dir = tempfile::tempdir().unwrap();
        let key = dir.path().join("key");
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(&key, "abc\n").unwrap();
        let text = format!("enabled = true\nkey_file = \"{}\"\n", key.display());
        crate::change_mode(&key, 0o600).unwrap();
        assert!(told(&text).1, "{}", told(&text).0);
        crate::change_mode(&key, 0o644).unwrap();
        let (state, ok) = told(&text);
        assert!(
            state.contains("other users can read the key: chmod 600 "),
            "{state}"
        );
        assert!(!ok);
    }

    #[test]
    fn what_passes_by_itself_is_told_and_does_not_fail_the_row() {
        let _env_read = crate::test_env_read_lock();
        let state = tempfile::tempdir().unwrap();
        let text = "enabled = true\nbackend = \"chat\"\nmodel = \"m\"\n\
             endpoint = \"http://me@judge.example:80/v1\"\nusd_per_mtok_in = 1.0\n";
        let who = judge_name(&toml::from_str::<Config>(text).unwrap().default_judge());
        for _ in 0..3 {
            health::record(
                Some(state.path()),
                &who,
                Some(&Failure::Timeout),
                Shape::Tokens,
            );
        }
        let failed = json!({"kind": "hook", "status": "timeout", "attempts": [
            {"judge": "default", "failure": "no answer inside budget_ms"}
        ]});
        let slow = json!({"kind": "hook", "status": "ok", "latency_ms": 3000});
        let kept = json!({"kind": "hook", "status": "cache", "latency_ms": 1});
        let log = [slow.clone(), failed, slow, kept];
        let (told, ok) = row(
            text,
            &Seen {
                state: Some(state.path()),
                now: crate::epoch_s(),
                ..seen(&log)
            },
        )
        .unwrap();
        for part in [
            "judge default: judge.example is asked over plain http",
            "judge default: no usd_per_mtok_out, so its output counts as free",
            "judge default: left alone until ",
            "last 3 calls: 2 ok, 1 timeout (last: default: no answer inside budget_ms)",
            "a prompt's answer takes 3000 ms and the hook waits 700 ms, so most are not used",
        ] {
            assert!(told.contains(part), "{part}: {told}");
        }
        assert!(ok, "{told}");
    }

    #[test]
    fn plain_http_to_this_machine_is_not_told() {
        let _env_read = crate::test_env_read_lock();
        for endpoint in [
            "http://localhost/v1",
            "http://127.0.0.1:8080/v1",
            "http://[::1]:8080/v1",
            "https://judge.example/v1",
        ] {
            assert_eq!(open_host(endpoint), None, "{endpoint}");
        }
        assert_eq!(open_host("http://10.0.0.2:80/v1"), Some("10.0.0.2"));
    }
}
