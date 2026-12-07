//! Cap'n Proto wire codecs and framed transport helpers for `ljos`.
//!
//! Covers:
//! - `hookd` Unix socket admission frames (`HookdRequest` / `HookdResponse`)
//! - `ljos-hud` summon socket frames (`HudSummonRequest`)
//! - `ljos doctor --capnp` and `ljos policy --capnp` binary reports
//! - Wire-compatible codecs for `ljos-policyd` (`PolicyShellCheck` / `PolicyDecision`)
//!   and `ljos-consensus` (`Outcome`, `Correlation`, `ReputationResult`, `Surprise`)

use std::io::{Cursor, Read, Write};

use capnp::message::{Builder, ReaderOptions};
use capnp::serialize;
use serde_json::{Map, Value};

use crate::ljos_capnp;

/// Four-byte magic prefix marking a length-prefixed Cap'n Proto frame on
/// Unix sockets (`hookd.sock`, `hud.sock`). Distinct from legacy ASCII text
/// commands (`wait `, `go `, `full `, `late`, `show`, `hide`, `toggle`).
pub const FRAME_MAGIC: &[u8; 4] = b"LJCP";

/// Hard upper bound on a single framed IPC message (1 MiB).
pub const MAX_FRAME_BYTES: usize = 1024 * 1024;

/// Reader options with conservative traversal limits for untrusted IPC bytes.
#[must_use]
pub fn reader_options() -> ReaderOptions {
    let mut opts = ReaderOptions::new();
    opts.traversal_limit_in_words(Some(8 * 1024 * 1024));
    opts.nesting_limit(64);
    opts
}

/// True when `prefix` starts with [`FRAME_MAGIC`].
#[must_use]
pub fn is_frame_magic(prefix: &[u8]) -> bool {
    prefix.len() >= FRAME_MAGIC.len() && &prefix[..FRAME_MAGIC.len()] == FRAME_MAGIC
}

/// Write a `LJCP` + big-endian `u32` length + `payload` frame to `writer`.
///
/// # Errors
///
/// Returns an I/O error when `payload` exceeds [`MAX_FRAME_BYTES`] or writing fails.
pub fn write_frame<W: Write>(writer: &mut W, payload: &[u8]) -> std::io::Result<()> {
    if payload.len() > MAX_FRAME_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("capnp frame too large: {} bytes", payload.len()),
        ));
    }
    let len = u32::try_from(payload.len()).map_err(|_| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "capnp frame length overflow",
        )
    })?;
    let mut header = [0u8; 8];
    header[..4].copy_from_slice(FRAME_MAGIC);
    header[4..8].copy_from_slice(&len.to_be_bytes());
    writer.write_all(&header)?;
    writer.write_all(payload)?;
    writer.flush()
}

/// Read the length prefix and payload of a frame after [`FRAME_MAGIC`] has
/// already been consumed from `reader`.
///
/// # Errors
///
/// Returns an I/O error on truncated reads or oversized frames.
pub fn read_frame_after_magic<R: Read>(reader: &mut R) -> std::io::Result<Vec<u8>> {
    let mut len_buf = [0u8; 4];
    reader.read_exact(&mut len_buf)?;
    let len = u32::from_be_bytes(len_buf) as usize;
    if len == 0 || len > MAX_FRAME_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("invalid capnp frame length: {len}"),
        ));
    }
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf)?;
    Ok(buf)
}

/// Response variant returned by `ljos hookd`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookdReply {
    Go(u64),
    Full(u64),
    Late,
}

/// Encode a `HookdRequest` Cap'n Proto message.
///
/// # Errors
///
/// Returns a Cap'n Proto serialization error on failure.
pub fn encode_hookd_request(wait_ms: u64) -> capnp::Result<Vec<u8>> {
    let mut msg = Builder::new_default();
    let mut root = msg.init_root::<ljos_capnp::hookd_request::Builder<'_>>();
    root.set_wait_ms(wait_ms);
    let mut out = Vec::new();
    serialize::write_message(&mut out, &msg)?;
    Ok(out)
}

/// Decode a `HookdRequest` Cap'n Proto message into `wait_ms`.
///
/// # Errors
///
/// Returns a Cap'n Proto error if the payload is malformed.
pub fn decode_hookd_request(bytes: &[u8]) -> capnp::Result<u64> {
    let mut cursor = Cursor::new(bytes);
    let reader = serialize::read_message(&mut cursor, reader_options())?;
    let root = reader.get_root::<ljos_capnp::hookd_request::Reader<'_>>()?;
    Ok(root.get_wait_ms())
}

/// Encode a `HookdResponse` Cap'n Proto message.
///
/// # Errors
///
/// Returns a Cap'n Proto serialization error on failure.
pub fn encode_hookd_response(reply: HookdReply) -> capnp::Result<Vec<u8>> {
    let mut msg = Builder::new_default();
    let mut root = msg.init_root::<ljos_capnp::hookd_response::Builder<'_>>();
    match reply {
        HookdReply::Go(waited) => root.set_go(waited),
        HookdReply::Full(waiting) => root.set_full(waiting),
        HookdReply::Late => root.set_late(()),
    }
    let mut out = Vec::new();
    serialize::write_message(&mut out, &msg)?;
    Ok(out)
}

/// Decode a `HookdResponse` Cap'n Proto message.
///
/// # Errors
///
/// Returns a Cap'n Proto error if the payload is malformed.
pub fn decode_hookd_response(bytes: &[u8]) -> capnp::Result<HookdReply> {
    let mut cursor = Cursor::new(bytes);
    let reader = serialize::read_message(&mut cursor, reader_options())?;
    let root = reader.get_root::<ljos_capnp::hookd_response::Reader<'_>>()?;
    match root.which()? {
        ljos_capnp::hookd_response::Which::Go(waited) => Ok(HookdReply::Go(waited)),
        ljos_capnp::hookd_response::Which::Full(waiting) => Ok(HookdReply::Full(waiting)),
        ljos_capnp::hookd_response::Which::Late(()) => Ok(HookdReply::Late),
    }
}

/// Action carried in a `HudSummonRequest`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HudSummonKind {
    Show,
    Hide,
    Toggle,
}

/// Encode a `HudSummonRequest` Cap'n Proto message.
///
/// # Errors
///
/// Returns a Cap'n Proto serialization error on failure.
pub fn encode_hud_summon(action: HudSummonKind, token: Option<&str>) -> capnp::Result<Vec<u8>> {
    let mut msg = Builder::new_default();
    let mut root = msg.init_root::<ljos_capnp::hud_summon_request::Builder<'_>>();
    let wire_action = match action {
        HudSummonKind::Show => ljos_capnp::HudSummonAction::Show,
        HudSummonKind::Hide => ljos_capnp::HudSummonAction::Hide,
        HudSummonKind::Toggle => ljos_capnp::HudSummonAction::Toggle,
    };
    root.set_action(wire_action);
    let tok = match action {
        HudSummonKind::Hide => "",
        _ => token.unwrap_or(""),
    };
    root.set_token(tok);
    let mut out = Vec::new();
    serialize::write_message(&mut out, &msg)?;
    Ok(out)
}

/// Decode a `HudSummonRequest` Cap'n Proto message.
///
/// # Errors
///
/// Returns a Cap'n Proto error if the payload is malformed.
pub fn decode_hud_summon(bytes: &[u8]) -> capnp::Result<(HudSummonKind, Option<String>)> {
    let mut cursor = Cursor::new(bytes);
    let reader = serialize::read_message(&mut cursor, reader_options())?;
    let root = reader.get_root::<ljos_capnp::hud_summon_request::Reader<'_>>()?;
    let action = match root.get_action()? {
        ljos_capnp::HudSummonAction::Show => HudSummonKind::Show,
        ljos_capnp::HudSummonAction::Hide => HudSummonKind::Hide,
        ljos_capnp::HudSummonAction::Toggle => HudSummonKind::Toggle,
    };
    let raw_token = root.get_token()?.to_str()?;
    let token = if matches!(action, HudSummonKind::Hide) || raw_token.is_empty() {
        None
    } else {
        Some(raw_token.to_string())
    };
    Ok((action, token))
}

/// Encode a `DoctorReport` Cap'n Proto message.
///
/// # Errors
///
/// Returns a Cap'n Proto serialization error on failure.
pub fn encode_doctor_report(
    healthy: bool,
    summary: &str,
    rows: &[crate::Habitat],
) -> capnp::Result<Vec<u8>> {
    let mut msg = Builder::new_default();
    let mut root = msg.init_root::<ljos_capnp::doctor_report::Builder<'_>>();
    root.set_healthy(healthy);
    root.set_summary(summary);
    let mut list = root.init_habitats(u32::try_from(rows.len()).unwrap_or(u32::MAX));
    for (idx, row) in rows.iter().enumerate() {
        let Ok(i) = u32::try_from(idx) else {
            break;
        };
        let mut item = list.reborrow().get(i);
        item.set_name(row.name);
        item.set_state(&row.state);
        item.set_ok(row.ok);
    }
    let mut out = Vec::new();
    serialize::write_message(&mut out, &msg)?;
    Ok(out)
}

/// Decoded habitat status tuple `(name, state, ok)`.
pub type DecodedHabitat = (String, String, bool);

/// Decoded `DoctorReport` tuple `(healthy, summary, habitats)`.
pub type DecodedDoctorReport = (bool, String, Vec<DecodedHabitat>);

/// Decode a `DoctorReport` Cap'n Proto message.
///
/// # Errors
///
/// Returns a Cap'n Proto error if the payload is malformed.
pub fn decode_doctor_report(bytes: &[u8]) -> capnp::Result<DecodedDoctorReport> {
    let mut cursor = Cursor::new(bytes);
    let reader = serialize::read_message(&mut cursor, reader_options())?;
    let root = reader.get_root::<ljos_capnp::doctor_report::Reader<'_>>()?;
    let healthy = root.get_healthy();
    let summary = root.get_summary()?.to_str()?.to_string();
    let list = root.get_habitats()?;
    let mut rows = Vec::with_capacity(list.len() as usize);
    for i in 0..list.len() {
        let item = list.get(i);
        rows.push((
            item.get_name()?.to_str()?.to_string(),
            item.get_state()?.to_str()?.to_string(),
            item.get_ok(),
        ));
    }
    Ok((healthy, summary, rows))
}

/// Encode a `PolicyOutput` Cap'n Proto message for `ljos policy --capnp`.
///
/// # Errors
///
/// Returns a Cap'n Proto serialization error on failure.
pub fn encode_policy_output(denied: bool, verdict: &str, text: &str) -> capnp::Result<Vec<u8>> {
    let mut msg = Builder::new_default();
    let mut root = msg.init_root::<ljos_capnp::policy_output::Builder<'_>>();
    root.set_denied(denied);
    root.set_verdict(verdict);
    root.set_text(text);
    let mut out = Vec::new();
    serialize::write_message(&mut out, &msg)?;
    Ok(out)
}

/// Decode a `PolicyOutput` Cap'n Proto message.
///
/// # Errors
///
/// Returns a Cap'n Proto error if the payload is malformed.
pub fn decode_policy_output(bytes: &[u8]) -> capnp::Result<(bool, String, String)> {
    let mut cursor = Cursor::new(bytes);
    let reader = serialize::read_message(&mut cursor, reader_options())?;
    let root = reader.get_root::<ljos_capnp::policy_output::Reader<'_>>()?;
    Ok((
        root.get_denied(),
        root.get_verdict()?.to_str()?.to_string(),
        root.get_text()?.to_str()?.to_string(),
    ))
}

/// Wire-compatible decision kind matching `ljos-policyd` `Decision`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyVerdictKind {
    Deny,
    Allow,
    Prompt,
}

/// Encode a `ShellCheck` request compatible with `ljos-policyd capnp --stdin`.
///
/// # Errors
///
/// Returns a Cap'n Proto serialization error on failure.
pub fn encode_policy_shell_check(argv: &[String], cwd: &str) -> capnp::Result<Vec<u8>> {
    let mut msg = Builder::new_default();
    let mut root = msg.init_root::<ljos_capnp::policy_shell_check::Builder<'_>>();
    {
        let mut id = root.reborrow().init_agent_id();
        id.set_hi(0);
        id.set_lo(1);
    }
    root.set_cwd(cwd);
    {
        let mut list = root
            .reborrow()
            .init_argv(u32::try_from(argv.len()).unwrap_or(u32::MAX));
        for (idx, arg) in argv.iter().enumerate() {
            if let Ok(i) = u32::try_from(idx) {
                list.set(i, arg);
            }
        }
    }
    let mut out = Vec::new();
    serialize::write_message(&mut out, &msg)?;
    Ok(out)
}

/// Decode a `ShellCheck` request into `(argv, cwd)`.
///
/// # Errors
///
/// Returns a Cap'n Proto error if the payload is malformed.
pub fn decode_policy_shell_check(bytes: &[u8]) -> capnp::Result<(Vec<String>, String)> {
    let mut cursor = Cursor::new(bytes);
    let reader = serialize::read_message(&mut cursor, reader_options())?;
    let root = reader.get_root::<ljos_capnp::policy_shell_check::Reader<'_>>()?;
    let cwd = root.get_cwd()?.to_str()?.to_string();
    let list = root.get_argv()?;
    let mut argv = Vec::with_capacity(list.len() as usize);
    for i in 0..list.len() {
        argv.push(list.get(i)?.to_str()?.to_string());
    }
    Ok((argv, cwd))
}

/// Encode a `PolicyDecision` message wire-compatible with `ljos-policyd`.
///
/// # Errors
///
/// Returns a Cap'n Proto serialization error on failure.
pub fn encode_policy_decision(
    kind: PolicyVerdictKind,
    code: u16,
    reason: &str,
) -> capnp::Result<Vec<u8>> {
    let mut msg = Builder::new_default();
    let mut root = msg.init_root::<ljos_capnp::policy_decision::Builder<'_>>();
    let decision = match kind {
        PolicyVerdictKind::Deny => ljos_capnp::PolicyDecisionKind::Deny,
        PolicyVerdictKind::Allow => ljos_capnp::PolicyDecisionKind::Allow,
        PolicyVerdictKind::Prompt => ljos_capnp::PolicyDecisionKind::Prompt,
    };
    root.set_decision(decision);
    root.set_code(code);
    root.set_reason(reason);
    let mut out = Vec::new();
    serialize::write_message(&mut out, &msg)?;
    Ok(out)
}

/// Decode a `PolicyDecision` emitted by `ljos-policyd capnp`.
///
/// # Errors
///
/// Returns a Cap'n Proto error if the payload is malformed.
pub fn decode_policy_decision(bytes: &[u8]) -> capnp::Result<(PolicyVerdictKind, u16, String)> {
    let mut cursor = Cursor::new(bytes);
    let reader = serialize::read_message(&mut cursor, reader_options())?;
    let root = reader.get_root::<ljos_capnp::policy_decision::Reader<'_>>()?;
    let kind = match root.get_decision()? {
        ljos_capnp::PolicyDecisionKind::Deny => PolicyVerdictKind::Deny,
        ljos_capnp::PolicyDecisionKind::Allow => PolicyVerdictKind::Allow,
        ljos_capnp::PolicyDecisionKind::Prompt => PolicyVerdictKind::Prompt,
    };
    let code = root.get_code();
    let reason = root.get_reason()?.to_str()?.to_string();
    Ok((kind, code, reason))
}

/// Convert a decoded `ljos-policyd` Cap'n Proto `PolicyDecision` into the
/// canonical single-line TSV verdict used internally by `tcb_answer_in_with_env`.
#[must_use]
pub fn policy_decision_to_verdict_line(kind: PolicyVerdictKind, reason: &str) -> String {
    let reason = reason.trim();
    match kind {
        PolicyVerdictKind::Allow => {
            if reason.is_empty() || reason == "allow" {
                "allow".to_string()
            } else if reason.starts_with("allow\t") {
                reason.to_string()
            } else {
                format!("allow\t{reason}")
            }
        }
        PolicyVerdictKind::Deny => {
            if let Some(hit) = reason.strip_prefix("warn\t") {
                format!("deny\t{hit}")
            } else if reason.starts_with("deny\t") {
                reason.to_string()
            } else if reason.is_empty() {
                "deny".to_string()
            } else {
                format!("deny\t{reason}")
            }
        }
        PolicyVerdictKind::Prompt => {
            if reason.starts_with("prompt\t") {
                reason.to_string()
            } else if reason.is_empty() {
                "prompt".to_string()
            } else {
                format!("prompt\t{reason}")
            }
        }
    }
}

fn f64_json(v: f64) -> Value {
    serde_json::Number::from_f64(v).map_or(Value::Null, Value::Number)
}

/// Decode a `ljos-consensus settle --capnp` `Outcome` message into JSON matching
/// `ljos-consensus settle` JSON output.
///
/// # Errors
///
/// Returns a Cap'n Proto error if the payload is malformed.
pub fn decode_consensus_outcome_json(bytes: &[u8]) -> capnp::Result<Value> {
    let mut cursor = Cursor::new(bytes);
    let reader = serialize::read_message(&mut cursor, reader_options())?;
    let root = reader.get_root::<ljos_capnp::consensus_outcome::Reader<'_>>()?;

    let opts = root.get_options()?;
    let mut options = Vec::with_capacity(opts.len() as usize);
    for i in 0..opts.len() {
        options.push(Value::String(opts.get(i)?.to_str()?.to_string()));
    }

    let sh = root.get_shares()?;
    let mut shares = Vec::with_capacity(sh.len() as usize);
    for i in 0..sh.len() {
        shares.push(f64_json(sh.get(i)));
    }

    let ag = root.get_agents()?;
    let mut agents = Vec::with_capacity(ag.len() as usize);
    for i in 0..ag.len() {
        agents.push(Value::String(ag.get(i)?.to_str()?.to_string()));
    }

    let inf = root.get_influence()?;
    let mut influence = Vec::with_capacity(inf.len() as usize);
    for i in 0..inf.len() {
        influence.push(f64_json(inf.get(i)));
    }

    let cl = root.get_clusters()?;
    let mut clusters = Vec::with_capacity(cl.len() as usize);
    for i in 0..cl.len() {
        let item = cl.get(i);
        let c_agents = item.get_agents()?;
        let mut ca = Vec::with_capacity(c_agents.len() as usize);
        for j in 0..c_agents.len() {
            ca.push(Value::String(c_agents.get(j)?.to_str()?.to_string()));
        }
        let c_pos = item.get_position()?;
        let mut cp = Vec::with_capacity(c_pos.len() as usize);
        for j in 0..c_pos.len() {
            cp.push(f64_json(c_pos.get(j)));
        }
        let mut obj = Map::new();
        obj.insert("agents".into(), Value::Array(ca));
        obj.insert("position".into(), Value::Array(cp));
        clusters.push(Value::Object(obj));
    }

    let mut out = Map::new();
    out.insert("options".into(), Value::Array(options));
    out.insert("shares".into(), Value::Array(shares));
    out.insert("rounds".into(), Value::from(root.get_rounds()));
    out.insert("settled".into(), Value::Bool(root.get_settled()));
    out.insert("converged".into(), Value::Bool(root.get_converged()));
    out.insert("residual".into(), f64_json(root.get_residual()));
    out.insert(
        "engine".into(),
        Value::String(root.get_engine()?.to_str()?.to_string()),
    );
    out.insert("polarization".into(), f64_json(root.get_polarization()));
    out.insert("disagreement".into(), f64_json(root.get_disagreement()));
    out.insert("agents".into(), Value::Array(agents));
    out.insert("influence".into(), Value::Array(influence));
    out.insert(
        "effective_voters".into(),
        f64_json(root.get_effective_voters()),
    );
    out.insert("margin".into(), f64_json(root.get_margin()));
    out.insert("tie".into(), Value::Bool(root.get_tie()));
    if !clusters.is_empty() {
        out.insert("clusters".into(), Value::Array(clusters));
    }
    if root.get_has_note() {
        out.insert(
            "note".into(),
            Value::String(root.get_note()?.to_str()?.to_string()),
        );
    }
    Ok(Value::Object(out))
}

/// Decode a `ljos-consensus correlation --capnp` `Correlation` message into JSON.
///
/// # Errors
///
/// Returns a Cap'n Proto error if the payload is malformed.
pub fn decode_consensus_correlation_json(bytes: &[u8]) -> capnp::Result<Value> {
    let mut cursor = Cursor::new(bytes);
    let reader = serialize::read_message(&mut cursor, reader_options())?;
    let root = reader.get_root::<ljos_capnp::consensus_correlation::Reader<'_>>()?;

    let ag = root.get_agents()?;
    let mut agents = Vec::with_capacity(ag.len() as usize);
    for i in 0..ag.len() {
        agents.push(Value::String(ag.get(i)?.to_str()?.to_string()));
    }

    let rho_rows = root.get_rho()?;
    let mut rho = Vec::with_capacity(rho_rows.len() as usize);
    for i in 0..rho_rows.len() {
        let vals = rho_rows.get(i).get_values()?;
        let mut row = Vec::with_capacity(vals.len() as usize);
        for j in 0..vals.len() {
            row.push(f64_json(vals.get(j)));
        }
        rho.push(Value::Array(row));
    }

    let sh_rows = root.get_shared()?;
    let mut shared = Vec::with_capacity(sh_rows.len() as usize);
    for i in 0..sh_rows.len() {
        let vals = sh_rows.get(i).get_values()?;
        let mut row = Vec::with_capacity(vals.len() as usize);
        for j in 0..vals.len() {
            row.push(Value::from(vals.get(j)));
        }
        shared.push(Value::Array(row));
    }

    let disc = root.get_discount()?;
    let mut discount = Map::new();
    for i in 0..disc.len() {
        let item = disc.get(i);
        discount.insert(
            item.get_name()?.to_str()?.to_string(),
            f64_json(item.get_value()),
        );
    }

    let mut out = Map::new();
    out.insert("agents".into(), Value::Array(agents));
    out.insert("rho".into(), Value::Array(rho));
    out.insert("shared".into(), Value::Array(shared));
    out.insert("gate".into(), f64_json(root.get_gate()));
    out.insert("discount".into(), Value::Object(discount));
    out.insert(
        "effective_voters".into(),
        f64_json(root.get_effective_voters()),
    );
    out.insert(
        "independent_voters".into(),
        f64_json(root.get_independent_voters()),
    );
    out.insert("items".into(), Value::from(root.get_items()));
    out.insert("named".into(), Value::from(root.get_named()));
    Ok(Value::Object(out))
}

/// Decode a `ljos-consensus reputation --capnp` `ReputationResult` message into JSON.
///
/// # Errors
///
/// Returns a Cap'n Proto error if the payload is malformed.
pub fn decode_consensus_reputation_json(bytes: &[u8]) -> capnp::Result<Value> {
    let mut cursor = Cursor::new(bytes);
    let reader = serialize::read_message(&mut cursor, reader_options())?;
    let root = reader.get_root::<ljos_capnp::consensus_reputation::Reader<'_>>()?;

    let st = root.get_standing()?;
    let mut standing = Map::new();
    for i in 0..st.len() {
        let item = st.get(i);
        standing.insert(
            item.get_name()?.to_str()?.to_string(),
            f64_json(item.get_value()),
        );
    }

    let ur = root.get_unrated()?;
    let mut unrated = Vec::with_capacity(ur.len() as usize);
    for i in 0..ur.len() {
        unrated.push(Value::String(ur.get(i)?.to_str()?.to_string()));
    }

    let mut out = Map::new();
    out.insert("alpha".into(), f64_json(root.get_alpha()));
    out.insert("converged".into(), Value::Bool(root.get_converged()));
    out.insert("rounds".into(), Value::from(root.get_rounds()));
    out.insert("standing".into(), Value::Object(standing));
    out.insert("unrated".into(), Value::Array(unrated));
    Ok(Value::Object(out))
}

/// Decode a `ljos-consensus surprise --capnp` `Surprise` message into JSON.
///
/// # Errors
///
/// Returns a Cap'n Proto error if the payload is malformed.
pub fn decode_consensus_surprise_json(bytes: &[u8]) -> capnp::Result<Value> {
    let mut cursor = Cursor::new(bytes);
    let reader = serialize::read_message(&mut cursor, reader_options())?;
    let root = reader.get_root::<ljos_capnp::consensus_surprise::Reader<'_>>()?;

    let opts = root.get_options()?;
    let mut options = Vec::with_capacity(opts.len() as usize);
    for i in 0..opts.len() {
        options.push(Value::String(opts.get(i)?.to_str()?.to_string()));
    }

    let read_f64s = |list: capnp::primitive_list::Reader<'_, f64>| {
        let mut out = Vec::with_capacity(list.len() as usize);
        for i in 0..list.len() {
            out.push(f64_json(list.get(i)));
        }
        out
    };

    let ig = root.get_ignored()?;
    let mut ignored = Vec::with_capacity(ig.len() as usize);
    for i in 0..ig.len() {
        ignored.push(Value::String(ig.get(i)?.to_str()?.to_string()));
    }

    let mut out = Map::new();
    out.insert("options".into(), Value::Array(options));
    out.insert("actual".into(), Value::Array(read_f64s(root.get_actual()?)));
    out.insert(
        "predicted".into(),
        Value::Array(read_f64s(root.get_predicted()?)),
    );
    out.insert(
        "surprise".into(),
        Value::Array(read_f64s(root.get_surprise()?)),
    );
    out.insert("margin".into(), f64_json(root.get_margin()));
    out.insert("tie".into(), Value::Bool(root.get_tie()));
    if root.get_has_answer() {
        out.insert(
            "answer".into(),
            Value::String(root.get_answer()?.to_str()?.to_string()),
        );
    } else {
        out.insert("answer".into(), Value::Null);
    }
    out.insert("predictors".into(), Value::from(root.get_predictors()));
    out.insert("ignored".into(), Value::Array(ignored));
    Ok(Value::Object(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hookd_capnp_round_trip() {
        let _env_read = crate::test_env_read_lock();
        let req = encode_hookd_request(2500).unwrap();
        assert_eq!(decode_hookd_request(&req).unwrap(), 2500);

        for reply in [HookdReply::Go(17), HookdReply::Full(64), HookdReply::Late] {
            let bytes = encode_hookd_response(reply).unwrap();
            assert_eq!(decode_hookd_response(&bytes).unwrap(), reply);
        }
    }

    #[test]
    fn frame_magic_round_trip_and_bounds() {
        let _env_read = crate::test_env_read_lock();
        let payload = encode_hookd_request(42).unwrap();
        let mut wire = Vec::new();
        write_frame(&mut wire, &payload).unwrap();
        assert!(is_frame_magic(&wire));
        let mut cur = Cursor::new(&wire[4..]);
        let got = read_frame_after_magic(&mut cur).unwrap();
        assert_eq!(got, payload);

        let mut zero_len = Cursor::new([0u8, 0, 0, 0]);
        assert!(read_frame_after_magic(&mut zero_len).is_err());

        let too_big = ((MAX_FRAME_BYTES as u32) + 1).to_be_bytes();
        let mut big = Cursor::new(too_big);
        assert!(read_frame_after_magic(&mut big).is_err());
    }

    #[test]
    fn hud_summon_capnp_round_trip() {
        let _env_read = crate::test_env_read_lock();
        let show = encode_hud_summon(HudSummonKind::Show, Some("tok-1")).unwrap();
        assert_eq!(
            decode_hud_summon(&show).unwrap(),
            (HudSummonKind::Show, Some("tok-1".into()))
        );
        let hide = encode_hud_summon(HudSummonKind::Hide, Some("ignored")).unwrap();
        assert_eq!(
            decode_hud_summon(&hide).unwrap(),
            (HudSummonKind::Hide, None)
        );
        let toggle = encode_hud_summon(HudSummonKind::Toggle, None).unwrap();
        assert_eq!(
            decode_hud_summon(&toggle).unwrap(),
            (HudSummonKind::Toggle, None)
        );
    }

    #[test]
    fn doctor_and_policy_output_round_trip() {
        let _env_read = crate::test_env_read_lock();
        let rows = vec![
            crate::Habitat {
                name: "memory",
                state: "answers".into(),
                ok: true,
            },
            crate::Habitat {
                name: "tickets",
                state: "offline".into(),
                ok: false,
            },
        ];
        let encoded = encode_doctor_report(false, "1 issue", &rows).unwrap();
        let (healthy, summary, decoded) = decode_doctor_report(&encoded).unwrap();
        assert!(!healthy);
        assert_eq!(summary, "1 issue");
        assert_eq!(
            decoded,
            vec![
                ("memory".into(), "answers".into(), true),
                ("tickets".into(), "offline".into(), false),
            ]
        );

        let pout = encode_policy_output(true, "deny", "blocked\n").unwrap();
        assert_eq!(
            decode_policy_output(&pout).unwrap(),
            (true, "deny".into(), "blocked\n".into())
        );
    }

    #[test]
    fn policyd_capnp_round_trip_and_verdict_mapping() {
        let _env_read = crate::test_env_read_lock();
        let req = encode_policy_shell_check(&["git".into(), "status".into()], "/tmp").unwrap();
        let (argv, cwd) = decode_policy_shell_check(&req).unwrap();
        assert_eq!(argv, vec!["git", "status"]);
        assert_eq!(cwd, "/tmp");

        let allow = encode_policy_decision(PolicyVerdictKind::Allow, 0, "allow").unwrap();
        let (k, c, r) = decode_policy_decision(&allow).unwrap();
        assert_eq!((k, c, r.as_str()), (PolicyVerdictKind::Allow, 0, "allow"));
        assert_eq!(policy_decision_to_verdict_line(k, &r), "allow");

        let warn = encode_policy_decision(
            PolicyVerdictKind::Allow,
            26,
            "warn\tgit-force-push\tforce push",
        )
        .unwrap();
        let (k, c, r) = decode_policy_decision(&warn).unwrap();
        assert_eq!(c, 26);
        assert_eq!(
            policy_decision_to_verdict_line(k, &r),
            "allow\twarn\tgit-force-push\tforce push"
        );

        let deny =
            encode_policy_decision(PolicyVerdictKind::Deny, 25, "warn\tsudo\tprivilege runner")
                .unwrap();
        let (k, _, r) = decode_policy_decision(&deny).unwrap();
        assert_eq!(
            policy_decision_to_verdict_line(k, &r),
            "deny\tsudo\tprivilege runner"
        );
    }

    #[test]
    fn consensus_capnp_decoders_produce_canonical_json() {
        let _env_read = crate::test_env_read_lock();
        let mut msg = Builder::new_default();
        {
            let mut root = msg.init_root::<ljos_capnp::consensus_outcome::Builder<'_>>();
            let mut opts = root.reborrow().init_options(2);
            opts.set(0, "ship");
            opts.set(1, "hold");
            let mut sh = root.reborrow().init_shares(2);
            sh.set(0, 0.75);
            sh.set(1, 0.25);
            root.set_rounds(4);
            root.set_settled(true);
            root.set_converged(true);
            root.set_residual(1e-9);
            root.set_engine("degroot");
            root.set_polarization(0.0);
            root.set_disagreement(0.0);
            let mut ag = root.reborrow().init_agents(2);
            ag.set(0, "alice");
            ag.set(1, "bob");
            let mut inf = root.reborrow().init_influence(2);
            inf.set(0, 0.5);
            inf.set(1, 0.5);
            root.set_effective_voters(2.0);
            root.set_margin(0.5);
            root.set_tie(false);
        }
        let mut bytes = Vec::new();
        serialize::write_message(&mut bytes, &msg).unwrap();
        let val = decode_consensus_outcome_json(&bytes).unwrap();
        assert_eq!(val["engine"], "degroot");
        assert_eq!(val["settled"], true);
        assert_eq!(val["options"][0], "ship");
        assert_eq!(val["agents"][1], "bob");

        let mut cmsg = Builder::new_default();
        {
            let mut root = cmsg.init_root::<ljos_capnp::consensus_correlation::Builder<'_>>();
            let mut ag = root.reborrow().init_agents(2);
            ag.set(0, "alice");
            ag.set(1, "bob");
            let mut disc = root.reborrow().init_discount(2);
            disc.reborrow().get(0).set_name("alice");
            disc.reborrow().get(0).set_value(0.5);
            disc.reborrow().get(1).set_name("bob");
            disc.reborrow().get(1).set_value(0.5);
            root.set_gate(0.05);
            root.set_effective_voters(1.0);
            root.set_independent_voters(1.0);
            root.set_items(6);
            root.set_named(6);
        }
        let mut cbytes = Vec::new();
        serialize::write_message(&mut cbytes, &cmsg).unwrap();
        let cval = decode_consensus_correlation_json(&cbytes).unwrap();
        assert_eq!(cval["named"], 6);
        assert_eq!(cval["discount"]["alice"], 0.5);
        assert!(crate::discount_from(&cval).is_some());
    }
}
