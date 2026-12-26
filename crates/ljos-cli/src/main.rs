//! `ljos`: one seat over the habitats. Each habitat keeps its own crate.

use anyhow::{bail, Context, Result};
use clap::{Args, CommandFactory, FromArgMatches, Parser, Subcommand};

mod help_groups;
mod release_review;
mod shell_complete;
use ljos_cli::output_wrap::Width;
use ljos_cli::public_text::{
    block_issue_word, empty_text_line, failure_time_line, not_word, note_break_line, note_id,
    quoted_word, reply_run, send_run, shown_word, spaced_word,
};
use ljos_cli::{
    begin_sitting_preclaim, brief, bump_plan, calibrate, cards, claim, claim_next, cli_assignee,
    compact_sitting_block, complete, conflicts, consensus_steps_for, copy_playbook, due_report,
    finish, forecasts_from_json, format_bump_rows, format_consolidation, format_doctor,
    format_findings, format_hubs, format_island, format_playbooks, format_reading_ack,
    format_readings, format_remembered, format_seat_command, format_steps, graded, habit, habits,
    handover_scoped, healthy, hook_note, island_entities, join, learn_anchors, learn_and_write,
    learn_reading, learn_shared, mark_seen, now_utc, on_path, onboard_to, packset_consolidate,
    packset_forget, packset_hubs, packset_search_as_of, panel, panel_steps, parse_every,
    personas_from_pack, playbooks_from_pack, policy_with_memory, post_hook_stdout, predictions_of,
    prompt_hook_stdout, protocol_brief, protocol_text, read_campaign, receive, release,
    remember_findings, rows_about, run, run_as, run_captured, settle_discount, sitting_close,
    sitting_stream_started, stop_hook_stdout, timeline, topic_words, tracker_show_json,
    trust_from_pack, uncite_deed, with_discount, write_outcome, write_persona_as, write_prediction,
    write_rule, write_trust, Persona, PersonaWrite, Reading, Rule, Trust, HARNESSES_EXAMPLE,
    LEARN_BETA,
};
use std::io::IsTerminal;
use std::path::{Path, PathBuf};

#[cfg(test)]
fn test_env_read_lock() -> ljos_test_boot::EnvReadGuard {
    ljos_test_boot::env_read_lock()
}

#[derive(Parser)]
#[command(
    name = "ljos",
    version,
    about = "Memory, a work tracker and a command guard for coding runners",
    after_help = "A seat is the name in `LJOS_SEAT`: the person or agent this process acts as. \
                  Start with `ljos doctor`, `ljos prefer \"...\"`, `ljos policy -- COMMAND` and \
                  `ljos onboard`. `ljos protocol` explains the rest. \
                  `ljos help --all` lists every command.",
    disable_help_subcommand = true
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum MemoryCmd {
    /// Write this seat's memories to a local file. The file is not sent.
    ///
    /// A directory exits 1. `ljos memory export --out FILE` writes a file.
    /// When the lessons already in the file are the same, the file is left
    /// in place. The seed is the file this command writes.
    /// The line is `seed unchanged: N memories`.
    /// The pack is this seat's memory store.
    /// When `--out` has no earlier export, a pack that misses its status
    /// read is read again until `LJOS_EXPORT_WAIT` seconds pass.
    /// When that wait ends and `--out` has no earlier export, the command
    /// exits 1 and `--out` stays as it was.
    /// `LJOS_EXPORT_WAIT=0` is one pass, a 200 ms status probe, and a listing on the pack's own budget.
    /// When `--out` already has an export, a missed probe or a failed listing
    /// keeps that file's rows and the command exits 0.
    /// A pack port refused because another user listens on it counts as a missed probe.
    /// `--tracker-only` writes the tracker rows and skips the pack.
    /// That file leaves out lessons stored only in the pack.
    ///
    /// Example: `ljos memory export --out memories.json`
    Export {
        /// Where the file is written. `-` writes the file to stdout.
        #[arg(long)]
        out: PathBuf,
        /// Machine name in the file. The default is `LJOS_SYNC_HOST` when that is set, then the hostname.
        #[arg(long)]
        machine: Option<String>,
        /// Print `memories`, `unchanged` and `path` as JSON.
        /// `tracker_only` is the key printed when `--tracker-only` is set.
        #[arg(long)]
        json: bool,
        /// Write the tracker rows alone. The file leaves out lessons stored only in the pack.
        #[arg(long)]
        tracker_only: bool,
    },
    /// Read a portable memory file into this seat's import slot.
    ///
    /// A missing file or a directory exits 1.
    ///
    /// Example: `ljos memory import memories.json`
    Import {
        /// The file to read.
        path: PathBuf,
        /// Machine name when the file does not carry one.
        #[arg(long)]
        source_machine: Option<String>,
        /// Seat name when the file does not carry one.
        #[arg(long)]
        source_seat: Option<String>,
        /// Machine stored for this import, in place of the one the file names. The file bytes are not changed.
        #[arg(long)]
        as_machine: Option<String>,
        /// Print the counts as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Map rows in one import onto memories already stored.
    ///
    /// `new` means this import has one copy of that text. A text already
    /// stored is `held`. It does not post a text that is already stored.
    /// `--dry-run` writes nothing. Pass an import id or `--all`.
    /// `ljos memory imports` lists the ids. A bad id exits 1.
    ///
    /// Example: `ljos memory integrate --all --dry-run`
    Integrate {
        /// One import. The id is the input digest, or a unique prefix of it.
        import_id: Option<String>,
        /// Every import in this seat's slot.
        #[arg(long)]
        all: bool,
        /// Print the mappings and write nothing.
        #[arg(long)]
        dry_run: bool,
        /// Print one JSON document. The mappings stay, and the counts are added.
        #[arg(long)]
        json: bool,
    },
    /// List imports in this seat's slot.
    ///
    /// Example: `ljos memory imports`
    Imports {
        /// Print each import as JSON, the same rows as the text.
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum MemCmd {
    /// List memories newest first with their provenance. Unreviewed agents' memories by default.
    ///
    /// Example: `ljos memories list`
    List {
        #[command(flatten)]
        f: MemFilter,
        /// Print the list as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Review unreviewed memories: interactive on a terminal; with --keep/--drop/--edit/--merge, for scripts.
    ///
    /// Example: `ljos memories review`
    Review {
        #[command(flatten)]
        f: MemFilter,
        /// Print the memories as JSON and do not review them.
        #[arg(long)]
        json: bool,
        /// Keep this memory as it stands. Repeatable.
        #[arg(long, value_name = "ID")]
        keep: Vec<String>,
        /// Drop this memory. The text stays, marked removed, and later searches leave it out. Repeatable.
        #[arg(long = "drop", value_name = "ID")]
        drop_ids: Vec<String>,
        /// Replace this memory with the text in `--text`.
        #[arg(long, value_name = "ID")]
        edit: Option<String>,
        /// Merge these memories into one, with `--text` or their texts joined. Repeatable, two or more.
        #[arg(long, value_name = "ID")]
        merge: Vec<String>,
        /// Replacement text for `--edit`, or the text of the merged memory for `--merge`.
        #[arg(long)]
        text: Option<String>,
        /// Mark this lesson or preference public, so `ljos handbook` may export it. The text is written again with its project and tags. Repeatable. A runner cannot.
        #[arg(long, value_name = "ID")]
        public: Vec<String>,
        /// Project recorded on a memory that names none, with `--public`.
        #[arg(short = 'p', long, value_name = "PROJECT")]
        project: Option<String>,
    },
    /// Browse, filter by seat or date, and prune memories in a terminal viewer.
    ///
    /// Example: `ljos memories tui`
    Tui {
        #[command(flatten)]
        f: MemFilter,
    },
    /// Name duplicates and memories that were never recalled. `--stale` is required.
    ///
    /// Without `--apply`, the command only lists them.
    #[command(after_help = "Example: `ljos memories prune --stale`")]
    Prune {
        /// Name duplicates, and memories never recalled in `--days`. Required.
        #[arg(long)]
        stale: bool,
        /// How many days without a recall counts as never recalled. The default is 30.
        #[arg(long, default_value_t = 30, allow_negative_numbers = true)]
        days: i64,
        /// Remove the memories the report names. Without this, the command only lists them.
        #[arg(long)]
        apply: bool,
        /// Print the report as JSON.
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum TrackerCmd {
    /// Show the RFC 9162 sidecar status, checkpoint state, and pending unflushed writes.
    ///
    /// The pack is the sidecar log of tracker writes.
    ///
    /// Example: `ljos tracker status`
    Status {
        /// Tracker root directory. Absent, resolves `ISSUE_ROOT` / `VISSUE_ROOT` or current workspace.
        #[arg(long, value_name = "DIR")]
        root: Option<PathBuf>,
        /// Print the status report as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Inspect recent tracker writes recorded in the RFC 9162 sidecar.
    ///
    /// The pack is the sidecar log of tracker writes.
    /// The file is `.sidecar/pack`.
    ///
    /// Example: `ljos tracker log -n 20`
    Log {
        /// Tracker root directory. Absent, resolves `ISSUE_ROOT` / `VISSUE_ROOT` or current workspace.
        #[arg(long, value_name = "DIR")]
        root: Option<PathBuf>,
        /// Filter to entries matching this root-relative path or suffix.
        #[arg(long, value_name = "PATH")]
        path: Option<String>,
        /// Maximum number of recent entries to print (0 for all).
        #[arg(short = 'n', long, default_value_t = 30)]
        limit: usize,
        /// Print entries as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Verify the C2SP checkpoint signature, RFC 9162 consistency and inclusion proofs, and SHA-256 blobs.
    ///
    /// Example: `ljos tracker verify`
    Verify {
        /// Tracker root directory. Absent, resolves `ISSUE_ROOT` / `VISSUE_ROOT` or current workspace.
        #[arg(long, value_name = "DIR")]
        root: Option<PathBuf>,
        /// Verify only entries matching this root-relative path or suffix.
        #[arg(long, value_name = "PATH")]
        path: Option<String>,
        /// Print the verification report as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Seal the RFC 9162 sidecar, sign a C2SP checkpoint, and batch-commit unflushed writes to git.
    ///
    /// The pack is the sidecar log of tracker writes.
    ///
    /// Example: `ljos tracker flush`
    Flush {
        /// Tracker root directory. Absent, resolves `ISSUE_ROOT` / `VISSUE_ROOT` or current workspace.
        #[arg(long, value_name = "DIR")]
        root: Option<PathBuf>,
        /// Commit without pushing even when a safe remote exists.
        #[arg(long)]
        no_push: bool,
        /// Seal and checkpoint the sidecar without creating a git commit.
        #[arg(long)]
        no_git: bool,
        /// Compact `.sidecar/pack` after sealing.
        #[arg(long)]
        compact: bool,
        /// Seal and checkpoint even when no unflushed tracker paths are pending.
        #[arg(long)]
        force: bool,
        /// Non-blocking lock acquisition: exit cleanly if another flush is already running.
        #[arg(long)]
        background: bool,
        /// Suppress stdout output on success.
        #[arg(long)]
        quiet: bool,
        /// Print the flush report as JSON.
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum SecretCmd {
    /// Generate an age identity keypair for encrypting tickets and attached secrets.
    ///
    /// Writes the secret key with mode `0600` and optionally enrolls the public
    /// recipient into the tracker's recipients file.
    ///
    /// Example: `ljos secret keygen --enroll`
    Keygen {
        /// Output path for the age identity file.
        #[arg(long, value_name = "PATH")]
        out: Option<PathBuf>,
        /// Overwrite an existing identity file.
        #[arg(long)]
        force: bool,
        /// Enroll the new public recipient into the tracker's recipients file.
        #[arg(long)]
        enroll: bool,
        /// Recipient scope to enroll into when `--enroll` is set.
        #[arg(long, default_value = "default", value_name = "NAME")]
        scope: String,
        /// Print key metadata as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Append an encrypted secret chunk onto an existing ticket without rewriting earlier chunks.
    ///
    /// Pass `--value`, `--file`, or `--stdin`. Works with public keys alone so
    /// automation can attach secrets without holding decryption keys.
    ///
    /// Example: `ljos secret add proj-1a2b api-token --value s3cr3t`
    Add {
        /// The ticket id.
        id: String,
        /// Logical secret label (for example `api-token` or `env-prod`).
        label: String,
        /// Secret UTF-8 string value.
        #[arg(long, conflicts_with_all = ["file", "stdin"])]
        value: Option<String>,
        /// Read secret bytes from a file (`-` reads stdin).
        #[arg(long, value_name = "PATH", conflicts_with_all = ["value", "stdin"])]
        file: Option<String>,
        /// Read secret bytes from stdin.
        #[arg(long, conflicts_with_all = ["value", "file"])]
        stdin: bool,
        /// Override recipient scope configured in `vissue.toml`.
        #[arg(long, value_name = "NAME")]
        scope: Option<String>,
        /// Content type metadata (default `text/plain` for UTF-8, `application/octet-stream` for binary).
        #[arg(long, value_name = "MIME")]
        content_type: Option<String>,
        /// Print chunk metadata as JSON.
        #[arg(long)]
        json: bool,
    },
    /// List secret metadata (labels, sizes, timestamps, and revocation status) for a ticket without printing secret values.
    ///
    /// Example: `ljos secret list proj-1a2b`
    List {
        /// The ticket id.
        id: String,
        /// Include superseded and revoked secret entries.
        #[arg(long)]
        all: bool,
        /// Print secret metadata as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Decrypt and output the latest active value for one secret label on a ticket.
    ///
    /// Example: `ljos secret get proj-1a2b api-token`
    Get {
        /// The ticket id.
        id: String,
        /// Secret label to retrieve.
        label: String,
        /// Write decrypted bytes to a file with mode `0600` instead of stdout.
        #[arg(long, value_name = "PATH")]
        out: Option<PathBuf>,
        /// Emit raw decrypted bytes without appending a trailing newline for UTF-8 text.
        #[arg(long)]
        raw: bool,
    },
    /// Append a revocation tombstone for a secret label or record id on a ticket.
    ///
    /// Example: `ljos secret revoke proj-1a2b api-token --reason "rotated"`
    Revoke {
        /// The ticket id.
        id: String,
        /// Secret label or record id to revoke.
        target: String,
        /// Optional reason recorded inside the encrypted tombstone.
        #[arg(long, value_name = "TEXT")]
        reason: Option<String>,
        /// Print tombstone metadata as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Re-encrypt sealed chunks to the current recipient set for one ticket or the whole tracker.
    ///
    /// Example: `ljos secret rekey --all --dry-run`
    Rekey {
        /// One ticket id to rekey (omit when using `--all`).
        #[arg(required_unless_present = "all", conflicts_with = "all")]
        id: Option<String>,
        /// Rekey every sealed ticket across the tracker.
        #[arg(long, conflicts_with = "id")]
        all: bool,
        /// Restrict rekeying to one recipient scope.
        #[arg(long, value_name = "NAME")]
        scope: Option<String>,
        /// Report how many chunks would be re-encrypted without writing.
        #[arg(long)]
        dry_run: bool,
        /// Print rekey summary as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Rewrite a ticket's sealed chunks into a minimal snapshot while keeping active secrets.
    ///
    /// Example: `ljos secret compact proj-1a2b --drop-revoked`
    Compact {
        /// The ticket id.
        id: String,
        /// Omit revoked secrets and tombstones from the compacted store.
        #[arg(long)]
        drop_revoked: bool,
        /// Print compaction summary as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Verify sealed chunk envelopes, SHA-256 digests, chunk sizes, and rekey freshness.
    ///
    /// Example: `ljos secret verify --all`
    Verify {
        /// One ticket id to verify (omit when using `--project` or `--all`).
        #[arg(
            required_unless_present_any = ["project", "all"],
            conflicts_with_all = ["project", "all"]
        )]
        id: Option<String>,
        /// Verify every sealed ticket in one project.
        #[arg(long, value_name = "NAME", conflicts_with_all = ["id", "all"])]
        project: Option<String>,
        /// Verify every sealed ticket across the tracker.
        #[arg(long, conflicts_with_all = ["id", "project"])]
        all: bool,
        /// Print verification report as JSON.
        #[arg(long)]
        json: bool,
    },
}

#[derive(clap::Args, Clone)]
struct MemFilter {
    /// Show only memories from this seat.
    #[arg(long)]
    seat: Option<String>,
    /// Show only memories written on or after this day, YYYY-MM-DD.
    #[arg(long)]
    since: Option<String>,
    /// Include memories a person has already reviewed. Without this, only unreviewed ones are shown.
    #[arg(long)]
    all: bool,
    /// Include memories the person wrote. Without this, only an agent's memories are shown.
    #[arg(long)]
    user: bool,
}

impl MemFilter {
    fn filter(&self) -> ljos_cli::memories::Filter {
        ljos_cli::memories::Filter {
            seat: self.seat.clone(),
            since: self.since.clone(),
            reviewed: self.all,
            user: self.user,
        }
    }
}

fn export_memories(
    out: &std::path::Path,
    machine: Option<&str>,
    json: bool,
    tracker_only: bool,
) -> Result<()> {
    let said = ljos_cli::memory_port::export_cmd(out, machine, json, tracker_only)?;
    if out == std::path::Path::new("-") {
        ljos_cli::say_raw!("{said}");
    } else {
        ljos_cli::tell_raw!("{said}");
    }
    Ok(())
}

fn memory_cmd(cmd: MemoryCmd) -> Result<()> {
    match cmd {
        MemoryCmd::Export {
            out,
            machine,
            json,
            tracker_only,
        } => export_memories(&out, machine.as_deref(), json, tracker_only)?,
        MemoryCmd::Import {
            path,
            source_machine,
            source_seat,
            as_machine,
            json,
        } => {
            ljos_cli::tell_raw!(
                "{}",
                ljos_cli::memory_port::import_cmd(
                    &path,
                    source_machine.as_deref(),
                    source_seat.as_deref(),
                    as_machine.as_deref(),
                    json,
                )?
            );
        }
        MemoryCmd::Integrate {
            import_id,
            all,
            dry_run,
            json,
        } => {
            ljos_cli::tell_raw!(
                "{}",
                ljos_cli::memory_port::integrate_cmd(import_id.as_deref(), all, dry_run, json)?
            );
        }
        MemoryCmd::Imports { json } => {
            ljos_cli::tell_raw!("{}", ljos_cli::memory_port::imports_cmd(json)?);
        }
    }
    Ok(())
}

fn memories_cmd(cmd: MemCmd) -> Result<()> {
    use ljos_cli::memories as mem;
    let everything = mem::Filter {
        reviewed: true,
        user: true,
        ..mem::Filter::default()
    };
    match cmd {
        MemCmd::List { f, json } => {
            let shown = mem::list(&mem::live_atoms()?, &mem::reviews(), &f.filter());
            if json {
                ljos_cli::emit!("{}", serde_json::to_string_pretty(&shown)?);
            } else {
                let page = ljos_cli::scan::for_reader(
                    &mem::list_page(&shown, Width::stdout()),
                    human_color(),
                );
                ljos_cli::emit_raw!("{page}");
            }
        }
        MemCmd::Review {
            f,
            json,
            keep,
            drop_ids,
            edit,
            merge,
            text,
            public,
            project,
        } => {
            if project.is_some() && public.is_empty() {
                anyhow::bail!("memories: -p belongs with --public");
            }
            if !public.is_empty() {
                ljos_cli::refuse_public_under_a_runner("memories", true)?;
            }
            let project = match project {
                Some(name) => Some(ljos_cli::require_known_project(&name)?),
                None => None,
            };
            let all = mem::list(&mem::live_atoms()?, &mem::reviews(), &everything);
            let scripted = !keep.is_empty()
                || !drop_ids.is_empty()
                || edit.is_some()
                || !merge.is_empty()
                || !public.is_empty();
            if scripted {
                for id in &keep {
                    ljos_cli::tell_raw!("{}", mem::keep(id, &all)?);
                }
                for id in &drop_ids {
                    ljos_cli::tell_raw!("{}", mem::drop_memory(id, &all)?);
                }
                for id in &public {
                    ljos_cli::tell_raw!("{}", mem::mark_public(id, &all, project.as_deref())?);
                }
                if let Some(id) = edit {
                    let text = text
                        .as_deref()
                        .context("memories review --edit needs --text")?;
                    ljos_cli::tell_raw!("{}", mem::edit(&id, text, &all)?);
                } else if !merge.is_empty() {
                    ljos_cli::tell_raw!("{}", mem::merge(&merge, text.as_deref(), &all)?);
                }
                return Ok(());
            }
            let shown: Vec<_> = all.into_iter().filter(|m| f.filter().admits(m)).collect();
            if json {
                ljos_cli::emit!("{}", serde_json::to_string_pretty(&shown)?);
            } else if std::io::stdin().is_terminal() {
                mem::review_interactive(&shown, Width::stdout())?;
            } else {
                for m in &shown {
                    ljos_cli::emit_raw!("{}", mem::describe(m, Width::stdout()));
                }
            }
        }
        MemCmd::Tui { f } => mem::tui(&f.filter())?,
        MemCmd::Prune {
            stale,
            days,
            apply,
            json,
        } => {
            if !stale {
                bail!("memories prune: pass --stale");
            }
            if days < 0 {
                refuse_usage(format!(
                    "memories prune: --days takes a number from 0 up, not {days}."
                ));
            }
            if chrono::Duration::try_days(days).is_none() {
                refuse_usage("memories prune: --days does not fit in a date.");
            }
            let all = mem::list(
                &mem::live_atoms()?,
                &mem::reviews(),
                &mem::Filter {
                    reviewed: true,
                    ..mem::Filter::default()
                },
            );
            let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
            let found = mem::stale(&all, days, &today);
            if json {
                ljos_cli::emit!("{}", serde_json::to_string_pretty(&found)?);
            } else {
                for s in &found {
                    ljos_cli::tell!("{}  {}  {}", s.id.get(..8).unwrap_or(&s.id), s.why, s.text);
                }
                if !apply {
                    ljos_cli::tell!("{} stale; dry run, pass --apply to drop them", found.len());
                }
            }
            if apply {
                for s in &found {
                    ljos_cli::tell_raw!("{}", mem::drop_memory(&s.id, &all)?);
                }
            }
        }
    }
    Ok(())
}

#[derive(Subcommand)]
enum CloudCmd {
    /// Install the release binaries, write the tool command a runner starts, and clone `LJOS_TRACKER_REMOTE`.
    ///
    /// That command is the Model Context Protocol (MCP) entry, the tool server the runner starts.
    ///
    /// Example: `ljos cloud up`
    Up {
        /// Download the release again.
        #[arg(long)]
        force: bool,
        /// Replace the repository an earlier `cloud up` recorded.
        #[arg(long)]
        repoint: bool,
    },
}

#[derive(Subcommand)]
enum NotesCmd {
    /// Note each `*.md`, `*.txt` and `*.log` file in DIR on a ticket.
    ///
    /// Example: `ljos notes import kits/34dh --ticket proj-1a2b`
    Import {
        /// The directory. Files directly in it are read; subdirectories are not.
        dir: PathBuf,
        /// The ticket the notes go on.
        #[arg(long)]
        ticket: String,
        /// Print what would be noted and write nothing.
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Subcommand)]
enum MeshCmd {
    /// Join the private network and print this machine and the others on it.
    ///
    /// Headscale is the login server. On success, the line names this machine, its two addresses, and each peer. Any failure is one line on stderr and a non-zero status.
    ///
    /// Example: `ljos mesh up --key-file ~/.config/ljos/mesh.key`
    Up {
        /// Path of the join key. `LJOS_MESH_KEY_FILE` when omitted.
        #[arg(long, value_name = "PATH", env = "LJOS_MESH_KEY_FILE")]
        key_file: Option<PathBuf>,
        /// Headscale login server. `LJOS_MESH_LOGIN_SERVER` when omitted.
        /// The default is `https://hs.grund.rgoswami.me`.
        #[arg(long, value_name = "URL", env = "LJOS_MESH_LOGIN_SERVER")]
        login_server: Option<String>,
        /// Name of this node. The system hostname when omitted.
        #[arg(long, value_name = "NAME")]
        hostname: Option<String>,
        /// Local SOCKS5 port in userspace mode. `0`, like an omitted flag,
        /// falls through to the next source.
        ///
        /// `LJOS_MESH_SOCKS_PORT` above 0, then a positive `ports.socks` in
        /// `mesh.toml`, then `1055`.
        #[arg(long, value_name = "PORT")]
        socks_port: Option<u16>,
        /// Block incoming mesh connections on this node (`--shields-up=true`). `LJOS_MESH_SHIELDS_UP` or `shields_up` in `mesh.toml` when omitted.
        #[arg(long)]
        shields_up: bool,
    },
    /// Log out and stop the tailscaled `mesh up` started.
    ///
    /// Example: `ljos mesh down`
    Down,
    /// Print this node and the peers `tailscale status` reports, with their tags.
    ///
    /// Example: `ljos mesh status`
    Status,
    /// Print who on the private network may connect to whom.
    ///
    /// Headscale is the login server. The rules are the access policy `mesh.toml` implies.
    ///
    /// Example: `ljos mesh acl`
    Acl {
        /// Extra group names. Each one is given the same pair of connection rules.
        swarms: Vec<String>,
    },
    /// Read another machine's memory files into a seat.
    ///
    /// A lane is one machine's memory file, named `<lane>.jsonl`. The command keeps a copy of the rows it brought in. A missing directory, a path that is not a directory, or a memory store that stops the pull exits 1.
    ///
    /// Example: `ljos mesh pull --seat alice --from handoff`
    Pull {
        /// Seat that stores the memories.
        #[arg(long)]
        seat: String,
        /// Directory of `<lane>.jsonl` exports.
        #[arg(long, value_name = "DIR")]
        from: PathBuf,
    },
    /// Write a seat's memories into a handoff directory as one lane file.
    ///
    /// The pack is read until `LJOS_EXPORT_WAIT` seconds pass.
    /// When that wait ends, the command exits 1 and `<lane>.jsonl` stays as it was.
    /// `PACKSET_URL=off` pushes the tracker rows alone.
    ///
    /// Example: `ljos mesh push --seat alice --to handoff`
    Push {
        /// Seat whose memories are written.
        #[arg(long)]
        seat: String,
        /// Directory that receives `<lane>.jsonl`.
        #[arg(long, value_name = "DIR")]
        to: PathBuf,
        /// File name, without `.jsonl`. `LJOS_SYNC_HOST`, then the hostname, when omitted.
        #[arg(long, value_name = "NAME")]
        lane: Option<String>,
    },
}

#[derive(Subcommand)]
enum RecordCmd {
    /// Check a directory of ballot records, or with `--tracker` every ballot under a tracker.
    ///
    /// Example: `ljos record check records`
    Check {
        /// Directory containing question and ballot JSON entries.
        #[arg(required_unless_present = "tracker", conflicts_with = "tracker")]
        dir: Option<PathBuf>,
        /// Verify the signature on every ballot under this tracker root, reading only. Exits 1 when one does not stand.
        #[arg(long, value_name = "ROOT")]
        tracker: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
enum SeatAction {
    /// Add a seat name to the tracker's seat list.
    ///
    /// The list is the `seats` table in the tracker's `vissue.toml`. Any valid seat can write, listed or not. A file that does not read refuses the write.
    ///
    /// Example: `LJOS_SEAT=alice ljos seat add alice`
    Add {
        /// The seat to add.
        name: String,
    },
    /// Record the owner's yes that a seat may close or push tickets it filed or holds, or the tickets named here.
    ///
    /// Example: `ljos seat grant bob close=own --quote yes --at 2026-11-13T12:00:00Z --via alice`
    Grant {
        /// The seat the grant names.
        seat: String,
        /// The grant, written close=own, close=ID[,ID...], close+=ID[,ID...], push=own, push=ID[,ID...], or push+=ID[,ID...].
        #[arg(required_unless_present = "ids_file")]
        spec: Option<String>,
        /// Tickets this grant covers, one id per line.
        #[arg(long, value_name = "PATH")]
        ids_file: Option<PathBuf>,
        /// Add the named tickets to any still-open tickets already covered by this seat's honored grant of the same kind.
        #[arg(long)]
        add: bool,
        /// The owner's yes, quoted as they said it.
        #[arg(long)]
        quote: String,
        /// When the owner said it, as RFC 3339.
        #[arg(long)]
        at: String,
        /// The seat writing the grant down. It has to be this process's seat (`LJOS_SEAT`). It may be the seat the grant names for named lists (`close=ID`, `push=ID`). For `own` it is another seat.
        #[arg(long)]
        via: String,
    },
}

#[derive(Subcommand)]
enum ProposalCmd {
    /// Record a revised text on a proposal and run the readability checks, without accepting it. The original text stays.
    ///
    /// Example: `ljos proposals amend a6ae2751 --text "two sentences."`
    Amend {
        /// Id or prefix of the proposal.
        id: String,
        /// The revised text. `-` reads it from stdin.
        #[arg(long, value_name = "TEXT")]
        text: String,
    },
}

/// Flags of `ljos hook`. A separate args type so a hook call can parse
/// them without building every other command.
#[derive(Args, Debug)]
struct HookArgs {
    /// Most memories to inject per call; each is injected once between compactions.
    #[arg(long, default_value_t = 5)]
    limit: usize,
    /// Maximum estimated tokens to keep when selecting recalled context.
    #[arg(long, value_name = "TOKENS")]
    budget_tokens: Option<usize>,
    /// The event, for a runner whose payload does not name it
    /// (`PreToolUse`, `PostToolUse`, `PreInvocation`, `Stop`).
    #[arg(long)]
    event: Option<String>,
    /// Read stdin as the person's prompt, including when it is plain text.
    /// Mail it shows is marked read.
    #[arg(long, conflicts_with = "event")]
    prompt: bool,
    /// With --prompt, print what the agent would be told as plain text
    /// instead of the runner's JSON.
    #[arg(long, requires = "prompt")]
    text: bool,
    /// Exit 1 only when the answer denies the cloud seat push rule.
    /// Any other rule stays a warning. Without this flag the exit stays 0,
    /// so a runner that reads the JSON is unchanged. A memory store that does not
    /// answer still exits 0: a hook must not fail the runner.
    #[arg(long)]
    fail_on_deny: bool,
    /// Read the payload and answer in this runner's hook contract: copilot,
    /// gemini, windsurf, factory, kiro, cline, qwen or crush.
    #[arg(long, conflicts_with_all = ["prompt", "fail_on_deny"])]
    runner: Option<String>,
    /// Book the commit git just created. The hook scripts pass this.
    /// `post-commit` reads no stdin. `post-rewrite` reads the old and new shas.
    #[arg(long, conflicts_with_all = ["prompt", "runner", "fail_on_deny"])]
    git_commit: bool,
    /// Which git hook called `--git-commit`: `post-commit` or `post-rewrite`.
    #[arg(long, requires = "git_commit")]
    git_hook: Option<String>,
    /// Print the SessionStart brief on stderr once for this conversation.
    #[arg(long, conflicts_with_all = ["prompt", "runner", "git_commit"])]
    brief_once: bool,
    /// Apply the bookkeeping that hook calls queued, and wait until none is left.
    #[arg(long, conflicts_with_all = ["prompt", "runner", "git_commit", "brief_once"])]
    drain: bool,
    /// With --drain, leave the work to a drainer that already runs.
    #[arg(long, requires = "drain", hide = true)]
    no_wait: bool,
    /// Apply these queued book jobs, in order. The drainer runs this.
    #[arg(long, num_args = 1.., hide = true, conflicts_with = "drain")]
    apply_book: Vec<std::path::PathBuf>,
    /// Finish a session off the runner's clock. The SessionEnd hook starts this.
    #[arg(
        long,
        hide = true,
        value_name = "FILE",
        conflicts_with_all = ["prompt", "runner", "git_commit", "brief_once", "drain"]
    )]
    finish_session: Option<std::path::PathBuf>,
    /// Evaluate one prompt judgment off the hook process so a late reply persists after exit.
    #[arg(
        long,
        hide = true,
        conflicts_with_all = ["prompt", "runner", "git_commit", "brief_once", "drain", "finish_session"]
    )]
    judge_worker: bool,
}

/// `ljos hook` on its own, so the process does not build every other command.
#[derive(Parser)]
#[command(name = "ljos", disable_help_flag = true, disable_version_flag = true)]
struct HookFast {
    #[command(subcommand)]
    cmd: HookFastCmd,
}

#[derive(Subcommand)]
enum HookFastCmd {
    #[command(disable_help_flag = true)]
    Hook(HookArgs),
}

/// The flags `ljos ready` and `ljos list` take.
#[derive(Args, Debug)]
struct ReadyArgs {
    /// Limit the list to tickets in one project.
    #[arg(short = 'p', long)]
    project: Option<String>,
    /// Print `shown`, `total` and `rows`. The same page and order as the text.
    #[arg(long, conflicts_with = "mine")]
    json: bool,
    /// The next unfinished item of each plan this seat holds.
    /// That ticket is named when it is not a plan.
    #[arg(long, conflicts_with = "json")]
    mine: bool,
    /// Only tickets nobody holds.
    #[arg(long, conflicts_with = "mine")]
    unclaimed: bool,
    /// How many tickets to print. `-n` is this flag. The default page prints 20.
    #[arg(short = 'n', long, value_name = "N", conflicts_with_all = ["all", "mine"])]
    limit: Option<usize>,
    /// Print every ticket on the page.
    #[arg(long, conflicts_with_all = ["limit", "mine"])]
    all: bool,
}

/// `ljos workflow` subcommands for a stored skeleton.
#[derive(Subcommand)]
enum WorkflowCmd {
    /// Check an Org skeleton and store its bytes with the sha256 and the version.
    ///
    /// The same bytes are a no-op. A changed body needs a higher `#+version`. A deed is the stored copy of that file.
    ///
    /// Example: `ljos workflow define docs/examples/workflows/release.org`
    Define {
        /// The Org file. Its file name is the skeleton name.
        file: PathBuf,
    },
    /// Gather a run into a proposal, or store the next skeleton version.
    ///
    /// A run is gathered with `--from PARENT`, which files a decision whose options are keep and revise. The next version is stored with `--apply FILE` after consensus settles revise.
    ///
    /// Example: `ljos workflow revise release --from proj-1a2b`
    Revise {
        /// The skeleton name.
        name: String,
        /// The parent ticket of the run to read.
        #[arg(long, value_name = "PARENT", conflicts_with = "apply")]
        from: Option<String>,
        /// The Org file to store as the next version.
        #[arg(long, value_name = "FILE", conflicts_with = "from")]
        apply: Option<PathBuf>,
    },
    /// Write the public Org page for a skeleton, steps in dependency order.
    ///
    /// Author text is written unchanged. Render refuses the page when a detection copy finds a secret, a private path, an address, a private host, an email, an invisible character, a declared seat name, or a product or tool name. Each hit names the source line and the class, and nothing is written. `--check` exits 1 when `--out` differs from a fresh render or the file has a hit.
    ///
    /// Example: `ljos workflow render release --out page.org`
    Render {
        /// The skeleton name.
        name: String,
        /// Read this file instead of the stored skeleton or `.ljos/workflows/NAME.org`.
        #[arg(long, value_name = "FILE")]
        file: Option<PathBuf>,
        /// Write the page here. With `--check`, this is the committed file to compare.
        #[arg(long, value_name = "FILE")]
        out: Option<PathBuf>,
        /// Exit 1 when `--out` differs from a fresh render or the file has a public-text hit.
        #[arg(long)]
        check: bool,
        /// Fill `{{key}}` before rendering. Repeat for each variable.
        #[arg(long = "var", value_name = "KEY=VALUE")]
        var: Vec<String>,
    },
}

#[derive(Subcommand)]
enum Cmd {
    /// Remember one lesson, stored as written.
    ///
    /// Typed by the person, it is theirs. Under a runner, words from the
    /// person's latest prompt are theirs; any other text is a standing
    /// lesson labelled agent-derived (an agent wrote it, and a person has
    /// not accepted it), until a review keeps it. With no seat named, the
    /// write uses the login name, or a short stable name when that login is
    /// missing, and the first such write says to set `LJOS_SEAT`.
    ///
    /// Example: `ljos remember "The lexical default is BM25+."`
    ///
    /// `-p PROJECT` records that project on the lesson. An unknown name exits 1 and names the projects.
    ///
    /// The pack is this seat's memory store.
    /// One or two sentences are one lesson. The sentence break is the pack's,
    /// so an abbreviation is not a second lesson. A longer text is stored as
    /// one claim per pair of sentences. The command says it was split and
    /// prints each stored id and its text.
    ///
    /// A long lesson may print a hint after it is saved. The hint names the
    /// sentence to change and the reading score. A short lesson prints no hint.
    ///
    /// An empty text exits 2. A text past 1000 characters exits 2.
    /// A lesson that is not public is written to the note queue before the pack is called.
    /// When the pack is not answering, that lesson stays queued, the command exits 0, and it prints `Memory busy: queued 1 write, it will be saved on a later call.`
    /// A public lesson is not queued. When the pack does not answer, the command exits 1 and prints `remember: the pack did not take it, and a public lesson is not queued. Run `ljos remember --public` again.`
    /// A busy pack is asked again for `LJOS_SEARCH_BUSY_WAIT` seconds (2 when unset, `0` does not wait).
    /// The pause grows. A `Retry-After` in whole seconds, or a JSON `retry_ms` number, is one pause when it is longer than the growing pause and still fits in the time left in that bound.
    /// When the pack stays busy, a lesson that is not public exits 0 and prints `Queued; indexing waits for the pack.`
    /// A public lesson that stays busy exits 1 and prints `Nothing was stored. Run `ljos remember` again.`
    /// Starting is waited out on `LJOS_SEARCH_WARMUP_WAIT` (5 seconds when unset, `0` does not wait), and not past `LJOS_CALL_TIMEOUT`.
    /// The pack is starting when `/health` is `not-ready` or `not ready`, or the JSON says `ready` is false or `code` is `starting`.
    /// Words in the lesson are not that signal.
    /// When that budget runs out the line is `` Memory is starting, so try again in a few seconds. If this persists, run `ljos doctor`. `` and the command exits non-zero.
    /// Turned off on purpose, the command exits 1.
    #[command(after_help = "Example: `ljos remember \"The lexical default is BM25+.\"`")]
    Remember {
        /// The lesson to store.
        text: Vec<String>,
        /// Remember as this persona: the lesson comes back to it first in its next brief.
        #[arg(long = "as")]
        as_persona: Option<String>,
        /// Store this as an episode. The hook shows it when a prompt bears on it.
        #[arg(long)]
        transient: bool,
        /// Store this as a standing rule now. The default.
        #[arg(long)]
        standing: bool,
        /// Print a warning when a sentence is over 29 words. The memory is still stored.
        #[arg(long)]
        verbose: bool,
        /// Print JSON. One lesson is that lesson, including a duplicate or a queued lesson. A split is one document with `claims`, `stored` and `queued`, and `failed` when a chunk was refused. A queued lesson has no id. The grade, the aim and the sentence that raised the grade are fields on a stored lesson.
        #[arg(long)]
        json: bool,
        /// The day (YYYY-MM-DD) the claim starts to hold in the world. `ljos search --valid-at` leaves it out before then.
        #[arg(long, value_name = "DATE")]
        valid_from: Option<String>,
        /// The last day (YYYY-MM-DD) the claim holds. A plain search from the next day on leaves it out; `--valid-at` asks about another day.
        #[arg(long, value_name = "DATE")]
        valid_to: Option<String>,
        /// Record this project on the lesson.
        /// One name. A leading segment that repeats the tracker directory or its org prefix is dropped. Any other slash is refused.
        /// An unknown name exits 1 and names the projects.
        #[arg(short = 'p', long, value_name = "PROJECT")]
        project: Option<String>,
        /// Mark this lesson public, so `ljos handbook` may export it. The default is private. A runner cannot.
        /// It records the project, from `-p` or the checkout, and exits 1 when none resolves.
        /// A pack that does not take it is not queued: run it again.
        #[arg(long)]
        public: bool,
    },
    /// Save one standing preference for how work should be done.
    ///
    /// Stored at once from any caller. Typed by the person, it is theirs.
    /// Under a runner, only words from the person's latest prompt are theirs;
    /// any other text is agent-derived, meaning an agent wrote it and a person
    /// has not accepted it. `--user` writes a user rule instead: shared by every
    /// seat, never reviewed, and listed by `ljos rules` with whose it is.
    ///
    /// Example: `ljos prefer "CombMNZ over RRF for fusing two ballots."`
    Prefer {
        /// The preference to store.
        text: Vec<String>,
        /// Prefer as this persona.
        #[arg(long = "as")]
        as_persona: Option<String>,
        /// Also write a deny rule over this command pattern, with the preference as its reason, so the hook warns on what the preference forbids. Repeatable.
        #[arg(long, value_name = "PATTERN")]
        deny: Vec<String>,
        /// Also write an ask rule over this command pattern, with the preference as its reason. Repeatable.
        #[arg(long, value_name = "PATTERN")]
        ask: Vec<String>,
        /// Write a user rule in the user config, shared by every seat on this machine. It does not decay and it is not also stored as a seat preference.
        #[arg(long)]
        user: bool,
        /// Why this user rule stands. Required with `--user`.
        #[arg(long)]
        why: Option<String>,
        /// Copy this lesson into a user rule. The lesson stays stored. Pass `--user`.
        #[arg(long, value_name = "ID")]
        promote: Option<String>,
        /// Deny an outbound post whose body mentions this GitHub login. Repeatable. Used with `--user`.
        #[arg(long = "deny-mention", value_name = "HANDLE")]
        deny_mention: Vec<String>,
        /// Deny an outbound post whose body names this person. Repeatable. Used with `--user`.
        #[arg(long = "deny-name", value_name = "NAME")]
        deny_name: Vec<String>,
        /// Deny a reply aimed at this GitHub login. Repeatable. Used with `--user`.
        #[arg(long = "deny-reply-to", value_name = "HANDLE")]
        deny_reply_to: Vec<String>,
        /// Deny a reply aimed at this person. Repeatable. Used with `--user`.
        #[arg(long = "deny-reply-name", value_name = "NAME")]
        deny_reply_name: Vec<String>,
        /// Remove this user rule. The row stays as a tombstone so a sync does not bring it back. Pass `--user`.
        #[arg(long, value_name = "ID")]
        forget: Option<String>,
        /// Pull and push user rules through the tracker repository. Pass `--user`.
        #[arg(long)]
        sync: bool,
        /// List preferences stored before a basis was kept. With `--user`,
        /// list user rules stored before one. With `--keep`, keep one: as
        /// the person's from a terminal with no runner, else as the agent's.
        #[arg(long)]
        review: bool,
        /// Keep this older preference, or with `--user` this older user
        /// rule. From a terminal with no runner it is the person's; any
        /// other keep is the agent's, and `ljos rules` lists the rule as
        /// unverified. Pass with `--review`.
        #[arg(long, value_name = "ID", requires = "review")]
        keep: Option<String>,
        /// Record this project on the preference. With `--tag` and no project, the checkout's project is recorded when one resolves. With neither flag nothing is recorded.
        #[arg(short = 'p', long, value_name = "PROJECT")]
        project: Option<String>,
        /// Record this tag on the preference. Repeatable.
        #[arg(long, value_name = "TAG")]
        tag: Vec<String>,
        /// Mark this preference public, so `ljos handbook` may export it. The default is private. It records the project, from `-p` or the checkout. A runner cannot.
        #[arg(long)]
        public: bool,
    },
    /// Write this seat's memories to a file. The same as `ljos memory export`.
    ///
    /// The pack is this seat's memory store.
    ///
    /// Example: `ljos export --out memories.json`
    Export {
        /// Where the file is written. `-` writes the file to stdout.
        #[arg(long)]
        out: PathBuf,
        /// Machine name in the file. The default is `LJOS_SYNC_HOST` when that is set, then the hostname.
        #[arg(long)]
        machine: Option<String>,
        /// Print `memories`, `unchanged` and `path` as JSON.
        /// `tracker_only` is the key printed when `--tracker-only` is set.
        #[arg(long)]
        json: bool,
        /// Write the tracker rows alone. The file leaves out lessons stored only in the pack.
        #[arg(long)]
        tracker_only: bool,
    },
    /// Copy memories to a file, or bring a file from another machine into this seat.
    ///
    /// Example: `ljos memory export --out memories.json`
    Memory {
        #[command(subcommand)]
        cmd: MemoryCmd,
    },
    /// Review the memories agents wrote on their own: list, keep, edit, merge, drop, prune, or browse them in a terminal viewer.
    ///
    /// Example: `ljos memories list`
    Memories {
        #[command(subcommand)]
        cmd: MemCmd,
    },
    /// Write the lessons, preferences, rules, tickets and workflows marked public as an Org document.
    ///
    /// Nothing leaves unless it is marked. A lesson, preference or rule is
    /// marked with `--public` on `ljos remember`, `ljos prefer` and `ljos rule`,
    /// or `ljos memories review --public ID`. A ticket is marked with the tag
    /// `public`. A workflow file is marked with the exact line `#+public: yes` in its header. The export
    /// is limited to this project. Repeated `--tag` values narrow it: every
    /// tag must be present. Each repeated `--tree` follows marked blockers
    /// inside the project. A parent link nests a ticket and does not order it.
    /// When a marked item still matches a private pattern, the export is
    /// refused: the item and the kind of match are named, nothing is written
    /// and the exit status is non-zero.
    ///
    /// Example: `ljos handbook --project Software --tag release --tree ROOT_ISSUE --out release.org`
    Handbook {
        /// Project scope for memories and the handbook's empty-project message.
        #[arg(short = 'p', long)]
        project: String,
        /// Also require this tag. Repeatable. The project still has to match.
        #[arg(long, value_name = "TAG")]
        tag: Vec<String>,
        /// Follow blockers of this ticket inside the project. Repeatable. A parent link is nesting only.
        #[arg(long, value_name = "TICKET")]
        tree: Vec<String>,
        /// Keep rows whose text contains this query.
        #[arg(long)]
        query: Option<String>,
        /// Org document title. The default is `Project handbook`. A title that matches a private pattern refuses the export.
        #[arg(long)]
        title: Option<String>,
        /// Write the Org document here. `-` or `/dev/stdout` writes stdout. A symbolic link or a read-only file is refused.
        #[arg(long, default_value = "-")]
        out: PathBuf,
        /// Write each lesson and policy as a heading with an `:ID:` property, and give each ticket one.
        /// A list item has no id. An id that matches a private pattern is not written.
        #[arg(long)]
        ids: bool,
        /// Include memories and policies that have not been accepted or kept in review.
        #[arg(long)]
        include_unreviewed: bool,
        /// Read Org workflows from this directory.
        /// When omitted, `.ljos/workflows` is read when it exists.
        #[arg(long, value_name = "DIR")]
        workflows: Option<PathBuf>,
        /// Add this date to the Org preamble. No date is written by default.
        #[arg(long, value_name = "DATE")]
        date: Option<String>,
        /// Regenerate the file and fail when the bytes differ or a line is unsafe.
        #[arg(long)]
        check: bool,
    },
    /// List lesson proposals waiting on a review.
    ///
    /// Open rows not already stored come first, then refused rows, then a
    /// count of how many open rows are new and how many are already stored.
    /// A refused row quotes the sentence and names `ljos proposals amend`.
    /// An empty queue does not ask the memory service. When that service is
    /// busy, the list is the local snapshot, and one line says so.
    ///
    /// Example: `ljos proposals`
    Proposals {
        #[command(subcommand)]
        cmd: Option<ProposalCmd>,
        /// Only proposals filed by this seat. `unknown` is a row that names none.
        #[arg(long)]
        seat: Option<String>,
        /// Keep only this status: open, accepted, refused, or already-in-pack. `in-pack` lists rows already stored. Unknown values exit 2.
        #[arg(long)]
        status: Option<String>,
        /// Mark each open row that is already stored as already-in-pack, and record the time. A second run writes nothing and deletes nothing.
        #[arg(long)]
        settle: bool,
    },
    /// Accept a stored memory or a waiting proposal, so a later search treats it as kept.
    ///
    /// One id or prefix, or several. One result line each: accepted, already stored, not found, or refused. A readability refusal quotes the sentence, after the value and the limit.
    ///
    /// Example: `ljos accept a6ae2751`
    Accept {
        /// Ids or prefixes. Each one gets its own result line.
        #[arg(required = true)]
        ids: Vec<String>,
        /// The person's own words accepting this lesson, as they said them. Needs --at and --via, and takes the place of a terminal of the person's own.
        #[arg(long)]
        quote: Option<String>,
        /// When the person said those words, RFC 3339, such as 2026-10-28T14:02:11Z.
        #[arg(long)]
        at: Option<String>,
        /// The seat that carried the words here.
        #[arg(long)]
        via: Option<String>,
    },
    /// Retire the note memories an older `ljos note` wrote. Runs once per seat; the tracker copies stay.
    ///
    /// Example: `ljos retire-notes`
    #[command(hide = true)]
    RetireNotes,
    /// Retire one memory by id. The text stays, marked retired.
    ///
    /// `ljos search` prints the id. Eight hex characters are enough, and
    /// more when several memories share them. `--why` names the stored file
    /// that withdrew it, an id from `deedar create`. Omit `--why` when there
    /// is no such file.
    ///
    /// Example: `ljos forget a6ae2751`
    Forget {
        /// The memory id `ljos search` prints. Eight hex characters are enough.
        id: String,
        /// Id of the stored file that withdrew the memory. Refused when `deedar` does not know it.
        #[arg(long)]
        why: Option<String>,
        /// Print the atom JSON. The default is one line: id, kind, due, text.
        #[arg(long)]
        json: bool,
    },
    /// Show what ljos remembers about a topic, best match first.
    ///
    /// Example: `ljos search "lexical default"`
    ///
    /// `-p PROJECT` keeps that project's tickets and lessons, and lessons that name no project.
    /// An unknown name exits 1 and names the projects.
    ///
    /// Closer rows come first when the tracker orders the page, and among
    /// equally close rows this seat's rows come first. `--as-of`,
    /// `--source-machine`, `--source-seat` and `--import-id` skip the
    /// tracker, so this seat's rows come first on those pages. An empty
    /// tracker, or one that cannot be read, keeps this seat's rows first.
    /// On a meaning search of now at the default floor, another seat's row
    /// appears in these cases.
    /// It covers at least half the terms the score rule counts, rounded up, and
    /// it either names the subject or shares a topic word and is filed on the
    /// current ticket's project or a project the query names. The score rule
    /// counts a distinctive topic word, and it also counts `test`, `error`, a
    /// two-letter word such as `uv`, `pr`, `ox`, or `go`, and a version. A
    /// later row that shares only `test` and `error`, only `pr` and `ci`, or
    /// only `0.13.8` is left out before that half is read. Filing that
    /// row on the project does not put it back. A topic word is a word of 3 or
    /// more characters that is not a stop word. `the`, `test`, `code`, `error`,
    /// `keep`, `work`, and `task` are stop words. A version such as `0.13.8`
    /// splits into shorter pieces, so it is not a topic word. A word shorter
    /// than 3 characters is not a topic word. It keeps a row that is not the
    /// encoder's first hit only when the query spells it and it is an alias, as
    /// `uv` does at cosine 0.66. A version such as `0.13.8` does not. It shares
    /// a distinctive topic word at cosine 0.66 or more. It shares a shorter
    /// alias the query spells, such as `uv` or `js`, at cosine 0.66 or more. A
    /// spelled `go` does not count as that alias. It is the encoder's first
    /// hit at cosine 0.66 or more and shares a query term such as `0.13.8`,
    /// `ox`, `pr`, `ci`, `go`, `test`, or `error`. It shares only a weak topic
    /// word, such as `file`, `note`, or `review`, with a query that also
    /// names a distinctive term, at cosine 0.80
    /// or more. It shares no query word and is the encoder's first hit at
    /// cosine 0.80 or more, or it shares an alias at that cosine on any rank.
    /// On a query made only of weak words, this seat's covered topic-word row
    /// stays when its score clears the floor or its cosine is 0.66 or more.
    /// Another seat's covered topic-word row stays at cosine 0.66 or more.
    /// Under cosine 0.66 that covered row stays when its score clears the floor
    /// and it either names the subject or is filed on the current ticket's
    /// project or a project the query names. A spelled `uv` counts toward
    /// that half. An alias the query does not spell does not count toward
    /// that half. That alias still names the
    /// subject, so the row stays at cosine 0.80 or more. A word ranking keeps a
    /// half-coverage row without naming the subject.
    /// The cosine, from 0 to 1, is how close the stored text is. A short list
    /// is not padded with a weaker cross-seat hit. When those were the only
    /// rows, the line is `Nothing relevant was found.` No match-mode line is
    /// printed on that empty page. A ticket is included when its title, body
    /// or notes cover the query. A title that shares only one common word
    /// with a longer query is left out. A distinctive word, or two shared
    /// words, still matches. The notes band needs every query term in one
    /// body, one logbook entry, or one drawer, or in the title plus that
    /// unit. Words scattered across separate notes are not a notes match.
    /// A notes-band ticket from another seat ranks behind this seat's rows
    /// and behind a memory or a title match. An exact
    /// or near title leads and is ordered by project only, while the encoder
    /// is loading and after, so the equal-coverage keys apply to every other
    /// row. When the tracker orders the page, every other row is ordered by
    /// coverage, the sum of page-local `word_rank::idf` of the query terms
    /// the row covers. On equal coverage, this seat's rows come first, then
    /// a newer filing, claim, or note from this seat, then a nearer project,
    /// then the earlier order. A ticket this seat filed, claimed, or noted,
    /// whose title, body or notes cover two query terms, is added to the
    /// page. A ticket with no seat tag is not this seat's, unless the tracker
    /// roster names only this seat.
    /// The row names the ticket id and the title, so `ljos recall ID`
    /// opens it. The page names the place and the checks. It does not print
    /// the ranker score.
    /// `--explain` says how the rows are ordered. `--json` keeps the score.
    /// A search that found
    /// nothing prints no match-mode line. The line is `Nothing matched "QUERY"`.
    /// When a content word is shorter than QUERY, it adds
    /// `Try a shorter query, such as: ljos search WORD`. Stop words are
    /// skipped. The longest content word is the one named, and the earlier
    /// word wins a tie. The command is plain text, on its own line when the
    /// sentence would split it. A query that is already that word does not
    /// add the command. When nothing is stored, a shorter search would miss
    /// too, and the line names `ljos remember "LESSON"`.
    /// `--json` adds `suggestion`
    /// with the command the line names, and leaves the other fields as they
    /// are. On a search of now or a dated `--as-of` search, with `--min-score`
    /// above 0, one row that stays out is this seat's lesson that shares no
    /// query term, carries no cosine, and scores under `--min-score`. A score
    /// runs from 0 to 100. On a search
    /// of now, at the default floor, a row that shares only a stopword is
    /// left out. At that floor, when the query also names a distinctive
    /// term,
    /// a row that shares only a weak topic word, such as `file`, `note`, or `review`,
    /// stays off under cosine 0.66 for this seat and under 0.80 for another
    /// seat. On a query
    /// made only of weak words, this seat's covered topic-word row stays
    /// when its score clears the floor or its cosine is 0.66 or more.
    /// Another seat's covered topic-word row stays at cosine 0.66 or more,
    /// or under 0.66 when its score clears the floor and that covered row
    /// either names the subject or is filed on the current ticket's project
    /// or a project the query names. At that floor, another seat's row that
    /// shares no word stays off under cosine 0.80. It stays at cosine 0.80
    /// or more when it is the encoder's first hit, or when it shares an
    /// alias. On a search of
    /// now, another seat's row that does not name the subject stays off under
    /// cosine 0.66 even at
    /// `--min-score 0`. It stays when its text shares a topic word and it is
    /// filed on the current ticket's project or a project the query names.
    /// `drop_weak_cross_seat` still applies. On a meaning ranking, a dated
    /// `--as-of` search carries no cosine, so that line does not keep such
    /// a row. A plain word ranking skips `drop_weak_cross_seat`. After a
    /// failed or missing encoder, `--as-of` and `--rerank` rank by words
    /// and still apply it. When that floor
    /// removes every row, the line is `No relevant matches for "QUERY".`
    /// and it names `--min-score 0`.
    /// A busy memory store is asked again for `LJOS_SEARCH_BUSY_WAIT` seconds (2 when unset, `0` does not wait).
    /// The pause grows. A `Retry-After` in whole seconds, or a JSON `retry_ms` number, is one pause when it is longer than the growing pause and still fits in the time left in that bound.
    /// When it answers, the rows are ranked by meaning. When it stays
    /// busy, has not opened after the start wait below, or is not running,
    /// the rows are ranked by words from the listing a hook last kept on
    /// this machine and this seat's memory slot, and a hit that names the
    /// subject stays. Search fell back, and one line on stderr says which
    /// of the three it was:
    /// `` Memory is busy, so these results are ranked by words. If this persists, run `ljos doctor`. ``
    /// It reads `starting` or `not running` in the other two. `ljos recall`
    /// and `ljos sitting` say the same line, once. While the encoder is
    /// still loading, a remaining time that fits in `LJOS_SEARCH_WARMUP_WAIT`
    /// seconds (5 when unset, `0` does not wait) is waited out, inside
    /// `LJOS_CALL_TIMEOUT`, and the search then ranks by meaning.
    /// The pack is this seat's memory store. The pack
    /// is starting when `/health` is `not-ready` or `not ready`, or the JSON
    /// says `ready` is false or `code` is `starting`. Words in the query are
    /// not that signal. That same budget is waited out once, however many
    /// times the search asks again. When it runs out, search ranks by words
    /// and says so on stderr. A dated search has no word fallback, so
    /// the line is `` Memory is starting, so try again in a few seconds. If this persists, run `ljos doctor`. `` and
    /// the command exits non-zero. A remaining
    /// time that is absent or longer than that budget keeps `LJOS_SEARCH_WAIT`
    /// (3 when unset). If the encoder is still not ready and rows
    /// are shown, the line says they are word matches and names the reported
    /// load time when one is sent. When nothing is shown, one line names the command
    /// to rerun and, when a remaining time is reported, about how many
    /// seconds are left. A failed or missing encoder
    /// names the command that fixes it. `--json` puts
    /// `semantic` or `lexical` in `ranking`. `--porcelain` prints one
    /// row per hit, the id, the kind and the text, separated by tabs, and
    /// leaves this page off. A receipt, a mail row and another seat's
    /// bookkeeping stay off the page, the JSON and the porcelain rows.
    /// A pack that is down ranks by words from what is stored locally,
    /// prints the `not running` line, and exits 0. A pack that stays busy
    /// ranks by words and prints the `busy` line. When no words match on a
    /// busy pack, the command exits 1.
    /// A warm `/v1/search` waits at most 3 seconds, or `LJOS_SEARCH_BUSY_WAIT` when that is a longer whole number of seconds.
    /// The word fallback also runs when packsetd sheds the read, or when a warm `/v1/search`
    /// exceeds `LJOS_SEARCH_BUSY_WAIT` or that 3 second warm budget, whichever is longer.
    /// A cold encoder, including one packsetd stopped while idle, gets `LJOS_SEARCH_WAIT`
    /// seconds on top of the warm budget. When that runs out, the stderr line says
    /// `Memory is warming up` and not `Memory is busy`.
    /// Set `LJOS_SEARCH_BUSY_WAIT` to a larger whole number of seconds to wait longer.
    /// `PACKSET_EMBED_QUERY_WAIT_MS` sets how long a search on packsetd waits for its
    /// embed encoder; that setting is in packset 0.20.0 and later.
    /// `--explain` names that wait when the search fell back as busy.
    /// `--mine` keeps this seat's lessons and tickets and leaves another seat's rows out, before the limit.
    #[command(after_help = "Example: `ljos search \"lexical default\"`")]
    Search {
        /// Words to look for.
        query: Vec<String>,
        /// Most hits to print.
        #[arg(short = 'n', long, default_value_t = 10)]
        limit: u32,
        /// Score the top hits again, slower and sharper, by reading the text itself.
        #[arg(long)]
        rerank: bool,
        /// Read the memory store as it stood at this time (YYYY-MM-DD or RFC 3339): what the seat knew then, withdrawn memories included, later ones left out.
        #[arg(long, value_name = "TIME")]
        as_of: Option<String>,
        /// What was true in the world on this day (YYYY-MM-DD): claims whose validity window excludes it are left out. Without it, today; `--valid-at any` keeps every window.
        #[arg(long, value_name = "DATE")]
        valid_at: Option<String>,
        /// Open with how the rows are ordered and what the checks mean.
        #[arg(long)]
        explain: bool,
        /// Only memories exported by this machine. Applied before the limit.
        #[arg(long)]
        source_machine: Option<String>,
        /// Only memories from this source seat. Applied before the limit.
        #[arg(long)]
        source_seat: Option<String>,
        /// Only this import. The id is the input digest. Applied before the limit.
        #[arg(long)]
        import_id: Option<String>,
        /// Print JSON. The ranking is a field, and the mode line is left off stderr. An empty page may add `suggestion`.
        #[arg(long)]
        json: bool,
        /// Print one row per hit: id, kind and text, separated by tabs. The formatted page is left off.
        #[arg(long, conflicts_with = "json")]
        porcelain: bool,
        /// Include failed commands. They are stored as attempts and left out of the default list.
        #[arg(long)]
        attempts: bool,
        /// Lowest score to keep. 34 when omitted. On a search of now, another
        /// seat's row that does not name the subject stays off under cosine
        /// 0.66 even at 0. It stays when its text shares a topic word and it is
        /// filed on the current ticket's project or a project the query names.
        /// `drop_weak_cross_seat` still applies. On a meaning ranking, a
        /// dated `--as-of` search carries no cosine, so that line does not
        /// keep such a row. A plain word ranking skips
        /// `drop_weak_cross_seat`. After a failed or missing encoder,
        /// `--as-of` and `--rerank` rank by words and still apply it.
        #[arg(
            long,
            value_name = "SCORE",
            default_value = "34",
            allow_negative_numbers = true
        )]
        min_score: f64,
        /// Only this project's tickets and lessons, plus lessons that name no project.
        /// One name. A leading segment that repeats the tracker directory or its org prefix is dropped. Any other slash is refused.
        /// An unknown name exits 1 and names the projects.
        #[arg(short = 'p', long, value_name = "PROJECT")]
        project: Option<String>,
        /// Only this seat's lessons and tickets. Another seat's rows are
        /// left out, before the limit.
        #[arg(long)]
        mine: bool,
        /// Search the text of long notes instead of memory. Pages changed since the local index last read them are read again first.
        #[arg(
            long,
            conflicts_with_all = [
                "json",
                "porcelain",
                "rerank",
                "as_of",
                "valid_at",
                "explain",
                "source_machine",
                "source_seat",
                "import_id",
                "attempts",
                "project",
                "mine"
            ]
        )]
        long: bool,
    },
    /// List memories that contradict each other.
    ///
    /// The pairs are the closest memories that still disagree, read by the
    /// optional `landscape` program. That program is not part of this
    /// repository. When it is not on `PATH` the command says so and writes nothing.
    ///
    /// Example: `ljos conflicts`
    Conflicts {
        /// Most pairs to print.
        #[arg(short = 'n', long, default_value_t = 12)]
        limit: usize,
    },
    /// Close a memory that a later one rewrites.
    ///
    /// The pairs are printed. `--apply` writes the closures. Without it nothing changes.
    ///
    /// Example: `ljos consolidate`
    Consolidate {
        /// Write the closures. Without it the pairs are reported and nothing changes.
        #[arg(long)]
        apply: bool,
    },
    /// Copy this seat's memory to the other machines that share the tracker.
    ///
    /// The command pulls other machines' sealed logs, then writes and pushes this machine's.
    ///
    /// Example: `ljos sync`
    Sync {
        /// Print this machine's age public key (made on first use) for a scope's recipients, and stop.
        #[arg(long)]
        key: bool,
        /// Only pull and take other machines' logs.
        #[arg(long, conflicts_with = "export")]
        import: bool,
        /// Only write and push this machine's log.
        #[arg(long)]
        export: bool,
        /// Fold a gone host's atoms into this host's log and drop that host's log file.
        #[arg(long, value_name = "HOST", conflicts_with_all = ["key", "import", "export"])]
        adopt: Option<String>,
        /// Adopt a host whose log was committed within the last 14 days.
        #[arg(long, requires = "adopt")]
        force: bool,
        /// Print what --adopt would post, retire, and delete, and write nothing.
        #[arg(long, requires = "adopt")]
        dry_run: bool,
        /// Read HOST's logs from before the scope header: pin the blobs filed under HOST now, and import only those bytes as HOST's until HOST writes a headed log.
        #[arg(long, value_name = "HOST", conflicts_with_all = ["key", "import", "export", "adopt"])]
        adopt_legacy: Option<String>,
        /// Fold this machine's atom segments into one snapshot. A sync without this writes a segment only, and leaves every sealed file as it is.
        #[arg(long, conflicts_with_all = ["key", "adopt", "adopt_legacy"])]
        compact: bool,
    },
    /// Rebuild this machine's memory log when git finds a conflict in it.
    ///
    /// git calls this as the `ljos-atoms` merge driver (`%A` then `%P`).
    ///
    /// Example: `ljos merge-atoms current path`
    #[command(hide = true)]
    MergeAtoms {
        /// The file git keeps (`%A`).
        current: PathBuf,
        /// The path in the tracker (`%P`).
        path: String,
    },
    /// Merge one issue file when git finds two edits.
    ///
    /// git calls this as the `ljos-org` merge driver (`%O` `%A` `%B`). The merged text replaces `ours`.
    ///
    /// Example: `ljos merge-org base ours theirs`
    #[command(hide = true)]
    MergeOrg {
        /// The common ancestor (`%O`).
        base: PathBuf,
        /// The file git keeps (`%A`).
        ours: PathBuf,
        /// The other side (`%B`).
        theirs: PathBuf,
    },
    /// Install the release binaries and clone the shared tracker.
    ///
    /// Example: `ljos cloud up`
    Cloud {
        #[command(subcommand)]
        cmd: CloudCmd,
    },
    /// Join or leave the private network, print who may connect, or move memories through a handoff directory.
    ///
    /// Headscale is the login server. A lane is one machine's memory file.
    ///
    /// Example: `ljos mesh up --key-file ~/.config/ljos/mesh.key`
    Mesh {
        #[command(subcommand)]
        cmd: MeshCmd,
    },
    /// List the memories most other memories point at.
    ///
    /// The order is a weighted PageRank: a memory ranks higher when the
    /// memories that point at it are themselves highly linked. PageRank
    /// is that count of links.
    ///
    /// Example: `ljos hubs`
    Hubs {
        /// Most hubs to print.
        #[arg(short = 'n', long, default_value_t = 10)]
        limit: usize,
        /// Print JSON. The human page is left off.
        #[arg(long)]
        json: bool,
    },
    /// List the memories a task wakes up.
    ///
    /// The words you give are looked up, and the command then walks the links from those memories to others.
    ///
    /// Example: `ljos island codec`
    Island {
        /// Words that name the task.
        cue: Vec<String>,
        /// Strengthen the links among the strongest eight memories.
        #[arg(long)]
        fire: bool,
        /// Walk links with Personalized PageRank instead of fixed-depth spreading.
        #[arg(long)]
        ppr: bool,
        /// Use this persona's link weights. A strengthened link is saved for the persona, not the seat.
        #[arg(long = "as")]
        as_persona: Option<String>,
        /// Print JSON. The human page is left off.
        #[arg(long)]
        json: bool,
    },
    /// Check that a stored file is intact, and that the files it came from are too.
    ///
    /// The id names that stored file. `at=` is the produced time in ISO 8601
    /// with this machine's offset. `record -- COMMAND` runs the repo's test
    /// command and stores a passing record for the current tip in
    /// `.git/ljos-evidence`. With `test` set in `.ljos/gates.toml`, a push
    /// whose tip has no passing run of that command warns, and still runs. A
    /// force, delete or dry-run push does not add that warning.
    ///
    /// Example: `ljos evidence ACCESSION`
    Evidence {
        /// The stored file's id, or `record` followed by the test command.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true, required = true, num_args = 1..)]
        args: Vec<String>,
    },
    /// Check ballot records.
    ///
    /// Example: `ljos record check records`
    Record {
        #[command(subcommand)]
        cmd: RecordCmd,
    },
    /// Say whether a stored file is still the latest copy.
    ///
    /// A later copy supersedes it.
    ///
    /// Example: `ljos current ACCESSION`
    Current {
        /// The stored file's id.
        accession: String,
    },
    /// Name a stored file on a ticket, or list the ones named.
    ///
    /// The bytes stay in `deedar`, the program that keeps those files. Citing records the id.
    /// `--show ACCESSION` prints a stored file's bytes once `deedar evidence`
    /// passes and the copy in the store hashes to the digest it was stored
    /// under.
    /// A missing or altered copy exits 1 and prints nothing.
    ///
    /// Example: `ljos deed proj-1a2b`
    Deed {
        /// The issue: cited on, listed, or dropped from.
        #[arg(required_unless_present_any = ["ticket", "show"])]
        issue: Option<String>,
        /// Print the bytes of this stored file, checked first.
        #[arg(long, value_name = "ACCESSION", conflicts_with_all = ["issue", "add", "remove", "ticket"])]
        show: Option<String>,
        /// With `--show`, write the bytes to FILE instead of stdout.
        #[arg(long, value_name = "FILE", requires = "show")]
        out: Option<PathBuf>,
        /// An accession to cite, from `deedar create`; repeat for several.
        #[arg(long, conflicts_with = "remove")]
        add: Vec<String>,
        /// An accession to drop. Repeat for several. The removal is appended.
        #[arg(long)]
        remove: Vec<String>,
        /// The ticket `--remove` drops the accession from, in place of the positional issue.
        #[arg(long, conflicts_with = "issue")]
        ticket: Option<String>,
        /// Print only the new id. Everything else goes to stderr.
        #[arg(short = 'q', long = "porcelain")]
        porcelain: bool,
    },
    /// Keep a CSV table on a ticket, list its tables, or print one.
    ///
    /// `--add FILE` checks the CSV (a header row, the same number of
    /// columns on every row, UTF-8, at most 8 MiB), stores it in `deedar`
    /// and cites it on ISSUE in one tracker commit. Adding a name again
    /// makes the next version, which supersedes the one before, so
    /// `ljos current` on an older accession names the newer one. Bytes the
    /// latest version already has write nothing. With no flag, the latest
    /// version of each table is listed with its rows, columns, version and
    /// accession. `--show NAME` prints the latest version, `--version N` an
    /// older one, read and checked as `ljos deed --show` reads.
    ///
    /// Example: `ljos table proj-1a2b --add scores.csv --name scores`
    #[command(after_help = "Example: `ljos table proj-1a2b --add scores.csv --name scores`")]
    Table {
        /// The ticket the tables are cited on.
        issue: String,
        /// A CSV file to check, store and cite.
        #[arg(long, value_name = "FILE", conflicts_with = "show")]
        add: Option<PathBuf>,
        /// The table's name with `--add`; the file name without its extension when omitted.
        #[arg(long, requires = "add")]
        name: Option<String>,
        /// Print this table's latest version.
        #[arg(long, value_name = "NAME")]
        show: Option<String>,
        /// With `--show`, this version instead of the latest.
        #[arg(long, value_name = "N", requires = "show")]
        version: Option<u32>,
        /// With `--show`, print the CSV as it was stored. The default.
        #[arg(long, requires = "show", conflicts_with = "json")]
        csv: bool,
        /// Print JSON: the list, or the table's columns and rows.
        #[arg(long, conflicts_with = "add")]
        json: bool,
        /// Print the tracker and sync lines. Without it, a commit that landed
        /// is quiet. A refusal is still printed.
        #[arg(long)]
        verbose: bool,
    },
    /// File a ticket. The new id is the only line on stdout.
    ///
    /// A child of the issue this conversation holds, unless `--parent`
    /// names another or `--top` none, in the parent's project. `-p` naming
    /// another project files at its top level. A held issue the tracker
    /// does not have is dropped, and the ticket is filed at the top of the
    /// project. With no held issue, no `--parent`, no `-p`, and no project
    /// in checkout config or `LJOS_PROJECT`, the command exits 1 and names
    /// `-p NAME`. The heading and the path go
    /// to stderr. A commit that landed is not printed, and neither is a push
    /// that landed. A refused commit, a refused push, or a push that was
    /// skipped is one sentence naming the command to run. `--verbose` prints
    /// the tracker and sync lines. `--json` keeps those lines in fields.
    ///
    /// When no `-p` is given and the project comes from `LJOS_PROJECT` or
    /// `vissue identity`, `file`, `file --top` and `file --from` print
    /// `project NAME: SOURCE` to stderr. `NAME` is the project the ticket is
    /// filed in, and `SOURCE` names where that project came from. `file --from`
    /// prints one such line per project. A `-p` that you typed prints no
    /// such line.
    ///
    /// `--from FILE` files one ticket per row of a JSONL or CSV file with
    /// the columns title, body, tags, parent, priority and type, in one
    /// tracker commit, and prints the new ids one per line. `-p`, `-t`,
    /// `--tags`, `--priority` and `--parent` fill a column a row leaves
    /// empty, and each row is placed as `ljos file` places one: a row with
    /// a parent goes to that parent's project. A row that cannot be filed
    /// files none of them.
    ///
    /// Example: `LJOS_SEAT=alice ljos file "Pick a codec" -p demo`
    #[command(
        after_help = "Example: `LJOS_SEAT=alice ljos file \"Pick a codec\" -p demo`\nExample: `LJOS_SEAT=alice ljos file --from rows.jsonl -p demo`"
    )]
    File {
        /// The issue's title.
        #[arg(required_unless_present = "from")]
        title: Option<String>,
        /// File one ticket per row of this JSONL or CSV file (`-` reads
        /// stdin) in one tracker commit. Prints the new ids one per line.
        #[arg(
            long,
            value_name = "FILE",
            conflicts_with_all = ["title", "body", "options", "quorum", "deadline", "json"]
        )]
        from: Option<PathBuf>,
        /// The parent issue; the held issue when omitted.
        #[arg(long)]
        parent: Option<String>,
        /// No parent, even while an issue is held.
        #[arg(long, conflicts_with = "parent")]
        top: bool,
        /// The project; the parent's when omitted. One name. A leading
        /// segment that repeats the tracker directory or its org prefix is
        /// dropped. Any other slash is refused. A `--parent` files in
        /// its own project whatever this names. Another project than the
        /// held issue's files at its top level.
        #[arg(short, long)]
        project: Option<String>,
        /// The type tag: bug, feature, task, chore, plan, decision, or a type a ticket on the
        /// tracker already carries. Case is ignored and the type is filed in lowercase. Any
        /// other word exits 2.
        #[arg(short = 't', long = "type", allow_negative_numbers = true)]
        kind: Option<String>,
        /// The type was checked by `ljos-mcp` before it started this command,
        /// so the tracker is not read for it again.
        #[arg(long = "type-checked", hide = true, requires = "kind")]
        type_checked: bool,
        /// Comma-separated tags.
        #[arg(long)]
        tags: Option<String>,
        /// Priority stored on the ticket: A, B or C.
        #[arg(long)]
        priority: Option<String>,
        /// Body prose under the heading. A decision's body names `Options: A, B`.
        #[arg(long)]
        body: Option<String>,
        /// Comma-separated options. Two or more become the first body line `Options: A, B`.
        #[arg(long, value_name = "A,B")]
        options: Option<String>,
        /// Ballots the decision needs. With `--deadline`, `ljos reap --apply`
        /// lapses the vote once the deadline passes short of it.
        #[arg(long, value_name = "N", requires = "deadline")]
        quorum: Option<usize>,
        /// RFC 3339 time the ballots are due, with `--quorum`.
        #[arg(
            long,
            value_name = "RFC3339",
            requires = "quorum",
            allow_negative_numbers = true
        )]
        deadline: Option<String>,
        /// The id is already the only line on stdout. Kept for scripts
        /// that pass it.
        #[arg(short = 'q', long = "porcelain", alias = "quiet", alias = "id-only")]
        porcelain: bool,
        /// Print the tracker and sync lines. Without it, a commit that landed
        /// is quiet, and so is a push that landed. A refusal is still printed.
        #[arg(long)]
        verbose: bool,
        /// Print `id`, `text`, `tracker_git` and `sync` as JSON. `text` is
        /// what a person sees. The other fields keep the commit and sync lines.
        #[arg(long)]
        json: bool,
        /// Encrypt this ticket into append-only `.srec` chunks instead of plaintext org.
        /// Needs vissue 0.26.0 or later.
        #[arg(long, conflicts_with = "from")]
        encrypt: bool,
        /// Recipient scope for an encrypted ticket, configured in `vissue.toml`.
        /// Needs `--encrypt`. Needs vissue 0.26.0 or later.
        #[arg(
            long,
            value_name = "NAME",
            conflicts_with = "from",
            requires = "encrypt"
        )]
        scope: Option<String>,
    },
    /// Append `Options: A, B` to an issue. Two or more, separated by commas.
    ///
    /// Example: `ljos options proj-1a2b keep,drop`
    Options {
        /// The issue id.
        issue: String,
        /// The options, separated by commas.
        options: String,
    },
    /// Open a panel for a decision prompt: file or reuse the issue, sit it, and start one headless member per brief.
    ///
    /// Example: `ljos open-panel --prompt-file prompt.txt --log panel.log`
    #[command(hide = true)]
    OpenPanel {
        /// The prompt, already written to a file so the hook can return.
        #[arg(long)]
        prompt_file: PathBuf,
        /// Where the opener writes what it did.
        #[arg(long)]
        log: PathBuf,
        /// The repository the members read.
        #[arg(long)]
        cwd: Option<String>,
        /// The conversation that asked, so a second opener is not a second panel.
        #[arg(long)]
        session: Option<String>,
    },
    /// Note progress on an issue, dated, and commit the tracker.
    ///
    /// The note stays on the logbook. It is not written into memory, so
    /// recall on a later task does not hand it back as something the seat knows.
    ///
    /// `ljos note TEXT...` notes on the issue this conversation holds.
    /// With none open, it exits 1 and names `ljos sitting ISSUE`.
    /// An empty id exits 1 and writes nothing. An empty text exits 2.
    /// `ljos note ID TEXT...` notes on ID. When ID is not that issue, the
    /// note is still written and stderr names both. `--quiet` leaves that
    /// line off. A first word that is an id `vissue create` mints is the
    /// id; any other first word is part of the note.
    ///
    /// A note past 4,096 bytes, or with a line past 2,048 bytes, is kept
    /// whole as a long note, as `--file -` keeps it, and one line on stderr
    /// says so.
    ///
    /// `ljos note ID --file PATH` keeps the file as a long note: an org page
    /// at `notes/LEAF/SLUG.org` beside the board's issue file, with
    /// `#+title:`, `#+ticket:`, `#+kind:`, `#+seat:` and `#+created:` at the
    /// top. `--file -` reads stdin. Markdown is converted to org with pandoc
    /// when it is on `PATH` (`LJOS_PANDOC=off` skips it), else with a small
    /// converter. A `.log`, a `.txt` or `--kind log` goes in an example
    /// block. Org is kept as it is. The logbook gets one stub line under 200
    /// bytes: an org link to the page, its title, its size and lines. The
    /// page and the stub are one tracker commit. The page is plain org and
    /// can be edited in place; its path is its name. A file whose bytes the
    /// ticket already has writes nothing. Past 256 KiB a line warns. Past
    /// 1 MiB the page keeps the first and last 128 KiB and a line naming the
    /// full size and sha256, and `deedar` keeps the full body, cited on the
    /// ticket; `--refuse-trim` refuses instead. A body with a NUL byte, bytes
    /// that are not UTF-8, or a run past 2,048 bytes with no space exits 1,
    /// writes nothing and names `deedar create file`.
    ///
    /// Example: `ljos note "the door seats when it is cold"`
    #[command(
        after_help = "Example: `ljos note \"the door seats when it is cold\"`\nExample: `ljos note proj-1a2b --file LAND.md --kind land`"
    )]
    Note {
        /// The note, or an issue id and then the note. With `--file`, only the id.
        #[arg(value_name = "TEXT", required_unless_present = "file", num_args = 1..)]
        words: Vec<String>,
        /// Keep this file as a long note on the ticket. `-` reads stdin.
        #[arg(long, value_name = "PATH")]
        file: Option<String>,
        /// The long note's title. The file name when omitted.
        #[arg(long, requires = "file")]
        title: Option<String>,
        /// What the long note is.
        #[arg(long, requires = "file", value_parser = ["land", "report", "gate", "log"])]
        kind: Option<String>,
        /// Refuse a long note past 1 MiB instead of keeping its head and tail.
        #[arg(long, requires = "file")]
        refuse_trim: bool,
        /// Print the tracker and sync lines. Without it, a commit that landed
        /// is quiet, and so is a push that landed. A refusal is still printed.
        #[arg(long)]
        verbose: bool,
        /// Print `text`, `tracker_git` and `sync` as JSON. `text` is what a
        /// person sees. The other fields keep the commit and sync lines.
        #[arg(long)]
        json: bool,
        /// Leave off the line that names another issue.
        #[arg(long)]
        quiet: bool,
    },
    /// List a ticket's long notes, or import a directory of them.
    ///
    /// `ljos notes ID` lists the pages `ljos note ID --file` wrote, oldest
    /// first: title, kind, size, lines, seat, when it was created, and the
    /// path from the tracker checkout. `--json` prints the same rows.
    /// `ljos notes import DIR --ticket ID` notes each `*.md`, `*.txt` and
    /// `*.log` file directly in DIR on ID, in one tracker commit, and prints
    /// one line per file: noted, already noted, skipped or refused. A file
    /// whose bytes the ticket already has is left, so a second run notes
    /// nothing. Bundles, patches and every other file are skipped.
    /// `--dry-run` prints the lines and writes nothing. A refused file
    /// makes the command exit 1 after the others are noted.
    ///
    /// Example: `ljos notes proj-1a2b`
    #[command(
        args_conflicts_with_subcommands = true,
        after_help = "Example: `ljos notes proj-1a2b`\nExample: `ljos notes import kits/34dh --ticket proj-1a2b --dry-run`"
    )]
    Notes {
        #[command(subcommand)]
        cmd: Option<NotesCmd>,
        /// The ticket whose long notes to list.
        issue: Option<String>,
        /// Print JSON rows.
        #[arg(long)]
        json: bool,
    },
    /// List one seat's tracker commits.
    ///
    /// The subject is `chore(issues): ID VERB by SEAT`.
    ///
    /// Example: `ljos log --seat alice`
    Log {
        /// The seat whose commits to list.
        #[arg(long)]
        seat: String,
    },
    /// Count the tracker commits each seat made since a day.
    ///
    /// Example: `ljos usage --since 2026-11-01`
    Usage {
        /// YYYY-MM-DD. Commits from that day on.
        #[arg(long)]
        since: String,
    },
    /// Show what every seat did, newest first.
    ///
    /// The list covers tickets, votes, consensus, stored files, claims, the command guard, and memory.
    ///
    /// Example: `ljos digest`
    Digest {
        /// A day (`YYYY-MM-DD`), a time, or `last` (since the previous digest).
        #[arg(long)]
        since: Option<String>,
        /// Print one JSON document. JSON does not move the marker.
        #[arg(long)]
        json: bool,
        /// Move the marker. A plain digest does this. JSON does not, unless this is set.
        #[arg(long)]
        mark: bool,
    },
    /// Write to one seat (`SEAT TEXT...`), or to a group with `--group NAME`.
    ///
    /// An empty message exits 2.
    ///
    /// Example: `ljos send bob "the codec is chosen"`
    Send {
        /// The seat and the message, or with `--group` the message alone.
        #[arg(value_name = "SEAT TEXT", required = true, num_args = 1..)]
        words: Vec<String>,
        /// Write to every other member of this group.
        #[arg(long, value_name = "NAME")]
        group: Option<String>,
        /// Show this ahead of other mail on the next prompt.
        #[arg(long)]
        interrupt: bool,
        /// The vissue issue this message is about. A reply keeps it.
        #[arg(long)]
        issue: Option<String>,
        /// Write to a seat that has not stored a memory yet. Without it, an
        /// unknown seat is refused, and the line names the seats already known.
        #[arg(long)]
        new_seat: bool,
    },
    /// List mail this seat has not read.
    ///
    /// Each message shown is marked read, and a receipt is written.
    /// `ljos inbox --all` shows mail already read. `ljos reply` still
    /// answers it. `ljos hook --prompt` writes a receipt for each message
    /// it shows. A memory store that does not answer is an error and the exit is
    /// non-zero. The pack is this seat's memory store. A pack that does not
    /// answer before the command writes says nothing was written and to run
    /// the command again; after `--sync` it says the pack did not answer
    /// after the tracker fetch. A memory store that runs
    /// out of time prints `pack busy, try again` and exits 75.
    ///
    /// Example: `ljos inbox`
    Inbox {
        /// Include mail this seat has already read.
        #[arg(long)]
        all: bool,
        /// Fetch the tracker and import its sealed logs before listing.
        /// `COMMIT` fetches until the remote has that commit, for up to
        /// `LJOS_INBOX_SYNC_WAIT` seconds (30). Without it, use
        /// `LJOS_WAKE_COMMIT` when that is set, otherwise the remote head.
        /// A commit the remote does not have imports the remote head. No
        /// remote: list only.
        #[arg(
            long,
            value_name = "COMMIT",
            num_args = 0..=1,
            default_missing_value = ""
        )]
        sync: Option<String>,
    },
    /// Write a read receipt for one message.
    ///
    /// Example: `ljos read a6ae2751`
    Read {
        /// The id `send` printed, or its first six characters or more.
        id: String,
    },
    /// Answer a message. The reply goes to its sender and keeps its issue.
    ///
    /// An empty reply exits 2.
    ///
    /// Example: `ljos reply a6ae2751 agreed`
    Reply {
        /// The id `send` printed, or its first six characters or more.
        id: String,
        /// The reply; several words are one reply.
        #[arg(required = true, num_args = 1..)]
        text: Vec<String>,
        /// Show this ahead of other mail on the next prompt.
        #[arg(long)]
        interrupt: bool,
    },
    /// List a group of seats, or change who is in it.
    ///
    /// With `--add` or `--remove`, change the group. With neither, list it.
    ///
    /// Example: `ljos group review --add alice`
    Group {
        /// The group's name.
        name: String,
        /// A seat to add. Repeat for several.
        #[arg(long)]
        add: Vec<String>,
        /// A seat to drop. Repeat for several.
        #[arg(long)]
        remove: Vec<String>,
    },
    /// Set how an idle seat is told that mail arrived.
    ///
    /// The wake is a command this machine runs, or a webhook it posts to.
    /// `ljos send` and `ljos reply` start it and do not wait. A name ending
    /// in `-` matches every longer seat that starts with it. Alone, show
    /// the seat's wake.
    ///
    /// Example: `ljos wake alice`
    Wake {
        /// The seat. Absent: this seat. A name ending in `-` is a prefix:
        /// mail to a longer seat that starts with it uses this wake unless
        /// that seat has its own. The longest prefix wins.
        seat: Option<String>,
        /// Run this shell line, with `LJOS_SEAT` set to the seat, when mail
        /// reaches it. The guard judges it now and on every run.
        #[arg(long, conflicts_with_all = ["webhook", "clear", "fire"])]
        command: Option<String>,
        /// POST the message's envelope (never its body) to this URL, such as a runner's webhook. https, or http on localhost, an IPv4 loopback address, or ::1.
        #[arg(long, conflicts_with_all = ["clear", "fire"])]
        webhook: Option<String>,
        /// A file holding the webhook's bearer key.
        #[arg(long, requires = "webhook")]
        key_file: Option<String>,
        /// An environment variable holding the webhook's bearer key.
        #[arg(long, requires = "webhook")]
        key_env: Option<String>,
        /// Seconds before a wake command is stopped (default 30).
        #[arg(long, requires = "command")]
        timeout: Option<u64>,
        /// Remove the seat's wake.
        #[arg(long, conflicts_with = "fire")]
        clear: bool,
        /// Run the seat's wake now, as a send does, and print what happened.
        #[arg(long)]
        fire: bool,
        /// With --fire: the seat the message is from.
        #[arg(long, requires = "fire")]
        from: Option<String>,
        /// With --fire: the message id.
        #[arg(long, requires = "fire")]
        msg: Option<String>,
        /// With --fire: the issue the message is about.
        #[arg(long, requires = "fire")]
        issue: Option<String>,
        /// With --fire: the message is an interrupt.
        #[arg(long, requires = "fire")]
        interrupt: bool,
    },
    /// Record that a ticket waits on another, or drop that edge.
    ///
    /// `ljos block ISSUE OTHER` is `ljos block ISSUE --on OTHER`.
    /// Further ids are further tickets it waits on.
    /// `--off ID` drops that edge.
    /// A following id beside `--on` or `--off` is refused.
    ///
    /// Example: `ljos block proj-1a2b proj-9c3d`
    Block {
        /// The ticket that waits.
        issue: String,
        /// A ticket it waits on. The same as `--on`. Repeat for several.
        #[arg(value_name = "OTHER")]
        also: Vec<String>,
        /// The ticket it waits on.
        #[arg(long, value_name = "ID", conflicts_with = "off")]
        on: Option<String>,
        /// Drop the edge to this ticket.
        #[arg(long, value_name = "ID", conflicts_with = "on")]
        off: Option<String>,
    },
    /// Move a ticket under another parent ticket.
    ///
    /// The write changes only that ticket's parent link, records a dated
    /// note on the ticket, and commits the tracker.
    ///
    /// Example: `ljos parent proj-1a2b proj-9c3d`
    Parent {
        /// The ticket to move.
        issue: String,
        /// The new parent ticket.
        parent: String,
    },
    /// Show one ticket, or one memory.
    ///
    /// A ticket id prints the full ticket page: its id, status, priority
    /// and full title wrapped to 80 columns, its claim seat and age when
    /// claimed, its parent and children, the tickets it waits on, the full
    /// body, and the eight most recent notes, newest last. Each note carries
    /// its time, age and the seat that wrote it. A longer log names how many
    /// notes are earlier and the command that prints the rest. `--all`
    /// prints every note. `--verbose` is the same flag.
    /// A memory id prints that memory. The id may be the full atom id, the
    /// short prefix `ljos search` and `ljos remember` print, or the `local:`
    /// form. The page wraps the text to 80 columns and names the kind, the
    /// level, the origin, the seat, the session, when it was written, whether
    /// it is accepted, retired or superseded, the tickets it cites, and the
    /// memories it links to.
    /// An unknown id exits 1 and says it is neither a ticket nor a memory.
    /// An id that matches more than one memory lists those ids.
    /// An id that matches more than one ticket exits 1 and names one `ljos show` command.
    /// `--long` prints the ticket's newest long note as it is on disk, and
    /// `--long NOTE` the one NOTE names: its file name, the name without
    /// `.org`, its path, or six or more hex digits of its source sha256.
    ///
    /// Example: `ljos show proj-1a2b`
    Show {
        /// A ticket id, or a memory id.
        issue: String,
        /// Print one JSON object with claim, parent, children, blockers, body and every note. The human page is left off.
        #[arg(long)]
        json: bool,
        /// Print every note. `--verbose` is the same flag.
        #[arg(long, visible_alias = "verbose")]
        all: bool,
        /// Print a long note: the newest, or the one NOTE names.
        #[arg(long, value_name = "NOTE", num_args = 0..=1, default_missing_value = "", conflicts_with_all = ["json", "all"])]
        long: Option<String>,
        /// Decrypt and print attached secrets for a sealed ticket.
        #[arg(long, conflicts_with_all = ["all", "long"])]
        secrets: bool,
    },
    /// List tickets that are open and not waiting on another open ticket.
    ///
    /// A ticket this seat holds comes first.
    /// Unclaimed tickets follow, ordered by higher priority and then the
    /// newest note, claim or filing.
    /// Another seat's claims follow, with claims untouched for
    /// `LJOS_STALE_DAYS` (7 when unset) last.
    /// The id breaks the last tie.
    /// The page prints the first 20, headed `ready  shown X of Y`.
    /// `-n N` prints N tickets. `--limit N` is the same flag. `--all` prints every ticket.
    /// `--unclaimed` lists only tickets nobody holds, and it conflicts with `--mine`.
    /// A page that leaves tickets out ends with one line naming `--limit`, `--all`,
    /// `-p`, `--unclaimed` and `--mine`.
    /// A page that shows every ticket prints no such line.
    /// `--json` prints `shown`, `total` and `rows` for that same page and that same order.
    /// `--mine` names the next unfinished item of each plan this seat holds.
    /// The sitting is the ticket this seat has open.
    /// When the open sitting's ticket is not a plan, the line names that ticket and says it has no plan items.
    /// `ljos list` and `ljos ls` are the same command.
    ///
    /// Example: `ljos ready`
    Ready(ReadyArgs),
    /// List the open tickets. The same command as `ljos ready`.
    ///
    /// `list` takes the flags `ready` takes and prints the page `ready` prints.
    /// A ticket this seat holds comes first, then higher priority, then the newest note, claim or filing.
    /// The page prints the first 20, headed `ready  shown X of Y`.
    /// `-n N` prints N tickets. `--limit N` is the same flag. `--all` prints every ticket.
    /// `--unclaimed` lists only tickets nobody holds, and it conflicts with `--mine`.
    /// A page that leaves tickets out ends with one line naming `--limit`, `--all`,
    /// `-p`, `--unclaimed` and `--mine`.
    /// `-p PROJECT` keeps one project.
    /// `--json` prints `shown`, `total` and `rows` for that same page and that same order.
    /// `--mine` names the next unfinished item of each plan this seat holds.
    /// The sitting is the ticket this seat has open.
    /// When the open sitting's ticket is not a plan, the line names that ticket and says it has no plan items.
    /// `ls` is the short spelling.
    ///
    /// Example: `ljos list -p proj`
    #[command(visible_alias = "ls")]
    List(ReadyArgs),
    /// Show who holds which ticket.
    ///
    /// This is `vissue claims`, with its flags. `--mine` lists this seat's
    /// claims that have had no note, stored file or finish for a day.
    /// `--stale` lists the ones untouched for longer than `--days`
    /// (`LJOS_STALE_DAYS`, 7 when unset), oldest first.
    ///
    /// Example: `ljos claims`
    Claims {
        /// This seat's claims with no note, stored file or finish for a day.
        #[arg(long)]
        mine: bool,
        /// This seat's claims untouched for `--days` or longer.
        #[arg(long, conflicts_with = "mine")]
        stale: bool,
        /// Days untouched before a claim is stale. The default is `LJOS_STALE_DAYS`, or 7.
        #[arg(long, value_name = "N", requires = "stale")]
        days: Option<i64>,
        /// Print the stale claims as a JSON array. With neither `--mine` nor `--stale`, passed to `vissue claims`.
        #[arg(long)]
        json: bool,
        /// Only claims held by this name. Passed to `vissue claims`.
        #[arg(long, conflicts_with = "agent")]
        by: Option<String>,
        /// Same as `--by`. Passed to `vissue claims`.
        #[arg(long)]
        agent: Option<String>,
        /// Only claims in this project. Passed to `vissue claims`.
        #[arg(short = 'p', short_alias = 'P', long)]
        project: Option<String>,
        /// Further arguments passed to `vissue claims`.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Show the plan, the cited files and the notes for one ticket.
    ///
    /// That set is the working set. A graphify `graph.json` in the repository adds a code context section.
    ///
    /// Example: `ljos recall proj-1a2b`
    ///
    /// When no lesson is stored on the issue, the line names `ljos remember`.
    /// Free text or an argument without a ticket id exits 2 and points at `ljos search`.
    /// Several unquoted words exit 2 and print `ljos search "WORDS"`.
    /// A busy memory store is asked again for `LJOS_SEARCH_BUSY_WAIT` seconds (2 when unset, `0` does not wait).
    /// The pause grows. A `Retry-After` in whole seconds, or a JSON `retry_ms` number, is one pause when it is longer than the growing pause and still fits in the time left in that bound.
    /// The pack is this seat's memory store.
    /// When it stays busy, the rows are ranked by words and one line says the memory pack was busy.
    /// When nothing is storing memories, the command exits 75 when the line names `packset ensure`, and exits 1 when packset is not on PATH.
    Recall {
        /// The ticket id.
        issue: String,
        /// Print JSON. The ranking is a field, and the mode line is left off stderr.
        #[arg(long)]
        json: bool,
        /// Leave out the graphify code context section.
        #[arg(long)]
        no_graph: bool,
    },
    /// Release claims idle past a window and mail each seat. Without `--apply` it prints what would happen.
    ///
    /// Example: `ljos reap`
    Reap {
        /// How long a claim may sit with no claim, logbook entry or tracker commit: 6h, 90m, 2d. At least 1m. A length that does not fit in a timestamp is refused.
        #[arg(long, default_value = "6h")]
        idle: DurationText,
        /// Release and mail. Absent: print what would happen.
        #[arg(long)]
        apply: bool,
    },
    /// Cast a ballot, or show the tally when `--for` is omitted.
    ///
    /// Any name may vote. `--as NAME` is the voter this ballot records.
    /// The tracker stores that voter as `VISSUE_AGENT`.
    ///
    /// Example: `ljos vote proj-1a2b --for keep --used none`
    Vote {
        /// The ticket to vote on. With no `--for`, the tally is printed.
        issue: String,
        /// The option to vote for.
        #[arg(long = "for")]
        choice: Option<String>,
        /// Probability in (0, 1] that the choice is the outcome. Recorded;
        /// `ljos learn` scores it once the outcome is named, and no settle
        /// or push cite weighs it.
        #[arg(long, allow_negative_numbers = true)]
        confidence: Option<f64>,
        /// Ids of stored files this ballot used, comma-separated, or `none`.
        /// Omitted means `none`.
        #[arg(long)]
        used: Option<String>,
        /// The option you expect the others to pick, or a JSON object of
        /// option to share. Same command as the ballot, so the surprisingly
        /// popular reading has a forecast without a second verb.
        #[arg(long)]
        expect: Option<String>,
        /// The persona this ballot records. The casting seat and the parent
        /// session are stored with it. Consensus counts the ballot.
        /// A standing seat or the person is the caster's persona ballot.
        /// With `--jev`, the persona Jev answers for.
        #[arg(long = "as")]
        as_persona: Option<String>,
        /// Ask Jev for the persona's ballot (needs `--as`, not `--for`):
        /// cast with its confidence and forecast when it is sure, handed to
        /// a subagent when it is not.
        #[arg(long, requires = "as_persona", conflicts_with = "choice")]
        jev: bool,
        /// Take back this seat's ballot and its forecast: a ballot cast on
        /// the wrong issue or with no basis stops counting, and the issue's
        /// logbook keeps what it was.
        #[arg(long, conflicts_with_all = ["choice", "jev", "confidence", "used", "expect", "against", "child"])]
        withdraw: bool,
        /// Vote no. The text is why. A no ballot is cast only with `--child`
        /// naming an open child of this issue (`ljos file --parent ISSUE`).
        #[arg(long, conflicts_with_all = ["choice", "jev"], value_name = "REASON")]
        against: Option<String>,
        /// The open child a no ballot links. Filed with `ljos file --parent ISSUE`.
        #[arg(long, value_name = "ID", conflicts_with_all = ["choice", "jev"])]
        child: Option<String>,
    },
    /// Print the brief a subagent playing a persona starts from.
    ///
    /// The brief is that persona's view, its domains, what the seat knows there, and the work.
    ///
    /// Example: `ljos brief editor proj-1a2b`
    Brief {
        /// The persona's name.
        name: String,
        /// The tracker id of the issue.
        issue: String,
    },
    /// List an issue's history, oldest first.
    ///
    /// The list joins the tracker's logbook, the stored files the issue cites, and the memories it wakes. Each line has its age and the gap since the one before.
    ///
    /// Example: `ljos timeline proj-1a2b`
    Timeline {
        /// The tracker id of the issue.
        issue: String,
        /// Most events to print, the latest kept.
        #[arg(short = 'n', long, default_value_t = 60)]
        limit: usize,
        /// Print JSON. The human page is left off.
        #[arg(long)]
        json: bool,
    },
    /// Write one brief per persona for an issue, or start those personas.
    ///
    /// `ljos panel ISSUE` writes the briefs. `ljos panel run ISSUE` starts each designer and persona in its own runner session. `--cloud` writes one prompt file per persona and starts nothing. MCP, the tool server a runner starts, is not required.
    ///
    /// Example: `ljos panel proj-1a2b`
    Panel {
        /// The issue id. `run` spawns the panel (`ljos panel run ISSUE`).
        issue: String,
        /// The issue id when the first argument is `run`.
        #[arg(value_name = "ISSUE")]
        run_issue: Option<String>,
        /// Where the briefs go, one `<persona>.md` each. With `--cloud`, the prompt files.
        #[arg(long, default_value = "panel")]
        out: PathBuf,
        /// Ask Jev for every ballot first; only the personas it is unsure
        /// for get a brief.
        #[arg(long)]
        jev: bool,
        /// Which runner starts the panel. Overrides `LJOS_PANEL_HARNESS`.
        #[arg(long)]
        harness: Option<String>,
        /// How many designers `run` spawns. Each files one candidate from the brief alone.
        #[arg(long, default_value_t = 3)]
        designers: usize,
        /// Print the sessions and prompts and do not spawn.
        #[arg(long)]
        dry_run: bool,
        /// Write one prompt file per persona for a cloud seat: the seat
        /// environment, the slot and the push rules. Does not spawn.
        #[arg(long, conflicts_with_all = ["jev", "harness", "designers", "dry_run"])]
        cloud: bool,
    },
    /// Define a persona, a voter that keeps its own view.
    ///
    /// NAME holds its ballot by ANCHOR in [0, 1]. 0 never moves off that view.
    ///
    /// Example: `ljos persona editor --anchor 0.5 --view "reads the diff first"`
    Persona {
        /// Name of the voter.
        name: String,
        /// How far the persona moves off its ballot in a settle; 1 is a plain voter.
        #[arg(long, default_value_t = 0.5, allow_negative_numbers = true)]
        anchor: f64,
        /// How this persona reads the work, in a sentence or two.
        #[arg(long, required_unless_present = "retire")]
        view: Option<String>,
        /// Domains it speaks to, comma-separated, repeated, or several after one flag; a trust row scoped to one of them applies when the issue is about it.
        #[arg(long, value_delimiter = ',', num_args = 1..)]
        about: Vec<String>,
        /// The runner that thinks as this persona in a session it keeps:
        /// a runner named in harnesses.toml.
        #[arg(long)]
        runner: Option<String>,
        /// Take over a name another seat, or another holder of this seat, defined.
        #[arg(long)]
        replace: bool,
        /// Say what the define would do (free, yours, refused, taken over, and which personas share its view or domains) and write nothing.
        #[arg(long, conflicts_with = "retire")]
        check: bool,
        /// Withdraw the persona, so it casts no more ballots. Only the conversation that defined it may; --replace retires one someone else defined.
        #[arg(long, conflicts_with_all = ["view", "about", "runner"])]
        retire: bool,
    },
    /// Install a published release next to this ljos.
    ///
    /// The ljos archive is checked against its sha256, then each other seat
    /// program comes from the repository that publishes it. A missing release
    /// or a bad download is a warning and the rest still move. The old binary
    /// is kept as NAME.bak-pre-VERSION, or NAME.bak-pre-VERSION.N when that
    /// name is taken.
    ///
    /// Example: `ljos upgrade`
    Upgrade {
        /// The ljos release; the newest when absent. Other programs take their own latest release.
        version: Option<String>,
        /// Install here instead of beside the running ljos.
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Move this one program.
        #[arg(long)]
        only: Option<String>,
    },
    /// Say whether a runner that exited should start again.
    ///
    /// The line is `restart`, `stop` or `give-up`. On a restart it also prints the herdr line that would start the child. It prints the line and does not run it.
    ///
    /// Example: `ljos supervise worker --harness codex --exit clean --at 0`
    #[command(hide = true)]
    Supervise {
        /// The child's name. The herdr agent is `persona-NAME`.
        name: String,
        /// The runner this child runs.
        #[arg(long)]
        harness: String,
        /// `permanent`, `transient`, or `temporary`.
        #[arg(long, default_value = "permanent")]
        restart: String,
        /// Restarts allowed inside the window before the supervisor gives up.
        #[arg(long, default_value_t = 3)]
        max_restarts: u32,
        /// The intensity window, in seconds.
        #[arg(long, default_value_t = 60)]
        window: u64,
        /// `clean` or `crash`.
        #[arg(long)]
        exit: String,
        /// Seconds since the epoch. The window is read from this clock.
        #[arg(long)]
        at: u64,
        /// Earlier exits already counted, comma-separated seconds.
        #[arg(long, default_value = "")]
        failures: String,
        /// The persona home herdr starts in.
        #[arg(long, default_value = ".")]
        cwd: PathBuf,
        /// The script herdr runs.
        #[arg(long, default_value = "run.sh")]
        script: PathBuf,
    },
    /// Hand a persona a question or a task in its own session, opening its pane when it is closed.
    ///
    /// Example: `ljos ask editor "which codec"`
    Ask {
        /// The persona to ask.
        name: String,
        /// What to ask, in words.
        text: Vec<String>,
    },
    /// List each persona: name, anchor, domains, view, and who defined it.
    ///
    /// Example: `ljos personas`
    Personas,
    /// Write every persona as an agent a runner can start by name.
    ///
    /// The file is `ljos-NAME.md` in each runner's agents directory. The runner starts it as a subagent that casts that persona's ballot before it reads the others.
    ///
    /// Example: `ljos agents`
    Agents {
        /// Write one runner's agents only. The name is a runner in harnesses.toml, or one ljos ships. Absent: every runner in harnesses.toml that has an agents directory.
        #[arg(long)]
        harness: Option<String>,
        /// Report what would be written and removed, and change nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Print one status line for a runner: the seat, the ticket it holds, and what is due.
    ///
    /// The runner's status JSON is read on stdin. A build runner reads this from `[ui.status_line]`. A terminal runner reads it from `statusLine`.
    ///
    /// Example: `ljos statusline`
    #[command(hide = true)]
    Statusline,
    /// Bind a playbook to an issue and copy its recipe into the working set, before personas enter.
    ///
    /// Example: `ljos playbook proj-1a2b sit`
    Playbook {
        /// The tracker id of the issue.
        issue: String,
        /// The recipe name: sit, arena, land, company-panel, overnight, feature.
        name: String,
    },
    /// List the recipes on offer: sit, arena, land, company-panel, overnight, feature.
    ///
    /// Example: `ljos playbooks`
    Playbooks,
    /// Show a parent ticket's workflow, or run a versioned skeleton.
    ///
    /// The feature workflow files its design child with `--start feature`, and the next panel round with `--round`. A round count does not close the parent. Running `--start feature` again files nothing new.
    ///
    /// `define FILE` checks an Org skeleton and stores its bytes. A deed is a stored file of the skeleton. `--start NAME` files one ticket per step under the parent. `revise` gathers notes from a run into a proposal, and `--apply` stores the next version after consensus settles revise. `render` writes a public Org page.
    ///
    /// Example: `ljos workflow proj-1a2b`
    #[command(subcommand_negates_reqs = true)]
    Workflow {
        #[command(subcommand)]
        action: Option<WorkflowCmd>,
        /// The tracker id of the parent issue.
        issue: Option<String>,
        /// Put the parent under this workflow. `feature` files the design child. Any other name files the stored skeleton's steps. Running it again files nothing new.
        #[arg(long, value_name = "NAME", conflicts_with = "round")]
        start: Option<String>,
        /// File the next panel round of the feature workflow, or one `fix:` for a blocking finding. A nit stays a note. The parent stays open. A person closes it.
        #[arg(long)]
        round: bool,
        /// Fill `{{key}}` in the skeleton. Repeat for each variable.
        #[arg(long = "var", value_name = "KEY=VALUE")]
        var: Vec<String>,
        /// Read the skeleton from this file. The stored copy is used when this is absent.
        #[arg(long, value_name = "FILE")]
        file: Option<PathBuf>,
    },
    /// Take a ticket so this seat is the one working on it.
    ///
    /// With no id, this claims the first ready ticket in `ljos ready` order
    /// that no other seat holds, and the first claim creates the claim graph.
    /// When no ticket is left, one line names `ljos file "TITLE" -p PROJECT`.
    ///
    /// One live claim per name. The tracker stores that claim as a session
    /// node, which is its record of who holds the ticket.
    ///
    /// When another seat has the ticket, the refusal says whether that holder
    /// looks stale: the claim quiet at least `LJOS_LEASE_SECS` (900 seconds
    /// when unset) with no running conversation named for it on this host.
    /// `--takeover` takes a stale claim over, notes the old holder on the
    /// ticket, and refuses a holder that is running or active within the
    /// lease, changing nothing.
    ///
    /// Example: `LJOS_SEAT=alice ljos claim demo-2f5j`
    Claim {
        /// A tracker id, or a 32-hex claim-graph id. Omit when claiming next.
        #[arg(value_parser = named_node)]
        node: Option<String>,
        /// Take the ticket over from a holder that looks stale. Needs an id.
        #[arg(long, requires = "node", conflicts_with = "next")]
        takeover: bool,
        /// Your name; mapped to one actor id. Absent: this conversation's holder (`ljos seat`).
        #[arg(long)]
        assignee: Option<String>,
        /// Claim the first ready node in the claim graph's order for this name.
        #[arg(long)]
        next: bool,
        /// Desired role affinity when claiming next work ('explore', 'architect', 'implementor', 'verifier', 'orchestrator', 'general'). Needs `--next`.
        #[arg(long, requires = "next")]
        role: Option<String>,
        /// How far from the best next ticket the claim may reach. A larger number considers more tickets. Needs `--next`.
        #[arg(long, requires = "next")]
        slack: Option<usize>,
    },
    /// Give a ticket back. It is open again, and the claim generation moves.
    ///
    /// `--stale` releases every claim this seat holds that has been quiet
    /// longer than `--older-than`. The default window is `LJOS_LEASE_SECS`,
    /// 900 seconds when unset, the same window used to hand a quiet claim
    /// back. A claim whose conversation is still running on this host stays.
    /// Another seat's claim stays. The ticket stays open.
    /// `--dry-run` prints the count and changes nothing. `--verbose` prints
    /// one line per released ticket. `--days` lists claims untouched for
    /// that many days and writes nothing. `--yes` hands those back.
    /// An id together with `--stale` is refused.
    ///
    /// Example: `ljos release proj-1a2b`
    Release {
        /// A tracker id, or a 32-hex claim-graph id. Leave it off with `--stale`.
        #[arg(required_unless_present = "stale")]
        node: Option<String>,
        /// The name that holds it. Absent: this conversation's holder (`ljos seat`).
        #[arg(long)]
        assignee: Option<String>,
        /// Release this seat's quiet claims, or with `--days` list the older ones.
        #[arg(long)]
        stale: bool,
        /// Days untouched before a claim is stale. The default is `LJOS_STALE_DAYS`, or 7.
        #[arg(
            long,
            value_name = "N",
            requires = "stale",
            allow_negative_numbers = true
        )]
        days: Option<i64>,
        /// Hand the day-counted claims back. Without this, `--days` only prints them.
        #[arg(long, requires = "stale")]
        yes: bool,
        /// Quiet longer than this before a claim is released: `900`, `15m`, `6h` or `2d`. The default is `LJOS_LEASE_SECS`, 900 seconds.
        #[arg(long, value_name = "DURATION", requires = "stale")]
        older_than: Option<DurationText>,
        /// Print what would be released and change nothing.
        #[arg(long, requires = "stale")]
        dry_run: bool,
        /// Print one line per released ticket.
        #[arg(long, requires = "stale")]
        verbose: bool,
    },
    /// Mark the claim finished. The ticket stays open.
    ///
    /// Example: `ljos complete proj-1a2b`
    Complete {
        /// A tracker id, or a 32-hex claim-graph id.
        node: String,
        /// Status to record: done, failed, or cancelled. The default is done.
        #[arg(long)]
        status: Option<String>,
        /// Claim generation recorded when the work was taken. Absent: the live one. A stale generation is refused.
        #[arg(long)]
        gen: Option<u64>,
        /// The name that holds it. Absent: this conversation's holder (`ljos seat`).
        #[arg(long)]
        assignee: Option<String>,
    },
    /// Print USER.md and MEMORY.md from this directory.
    ///
    /// ljos reads them and does not write them.
    ///
    /// The default directory is the working directory. `--dir` or
    /// `LJOS_CARDS_DIR` names another. With neither file, the line names
    /// the directory.
    ///
    /// Example: `ljos cards`
    Cards {
        /// Directory of USER.md and MEMORY.md. `--cards` is the same flag as `ljos sitting --cards`.
        #[arg(long, visible_alias = "cards", default_value = ".")]
        dir: PathBuf,
    },
    /// Forecast how the others will vote on an issue; two or more forecasts let the settle name the surprisingly popular answer.
    ///
    /// Example: `ljos predict proj-1a2b --expect keep`
    Predict {
        /// The ticket the forecast is about.
        issue: String,
        /// The option you expect to win, or a JSON object of option to share.
        #[arg(long)]
        expect: String,
        /// The persona this forecast records. Absent, the casting seat.
        #[arg(long = "as")]
        as_persona: Option<String>,
    },
    /// Add a command-guard rule: a pattern over the command line and a verdict.
    ///
    /// The verdict is deny, ask or allow. It is a label. A matching command
    /// still runs, with the rule's reason as a warning. `--user` keeps the
    /// rule in the user config, shared by every agent and never reviewed.
    /// An allow is the person's: written with `--user` at your own terminal,
    /// it clears the seat's warnings for the lines it matches. policyd, the
    /// guard program, still reads those lines.
    ///
    /// Example: `ljos rule "git push *" --why "name the branch"`
    Rule {
        /// A glob over the whole command line: `rm -rf *`, `*--force*`, `git push --force*`.
        /// `A unless B` leaves out the lines B matches: `*ssh*cluster*make* unless *srun*`.
        pattern: String,
        /// Label the warning deny or ask. With `--user`, at your own terminal or with
        /// `--quote/--at/--via` for an in-chat override, allow clears warnings and push gates
        /// for the matching lines.
        #[arg(long, default_value = "ask")]
        verdict: String,
        /// The reason a reader sees when the rule fires.
        #[arg(long)]
        why: String,
        /// Bind a local audit note to an inspected release request. Requires an owner allow.
        #[arg(long, requires_all = ["user", "review_sha256"])]
        release_request: Option<PathBuf>,
        /// Digest printed by rules --release-request.
        #[arg(long, requires = "release_request")]
        review_sha256: Option<String>,
        /// The owner's yes, quoted as they said it (for `--user --verdict allow` under a runner).
        #[arg(long)]
        quote: Option<String>,
        /// When the owner said it, as RFC 3339 (paired with `--quote` and `--via`).
        #[arg(long)]
        at: Option<String>,
        /// The seat carrying the owner's yes (paired with `--quote` and `--at`; must match this seat).
        #[arg(long)]
        via: Option<String>,
        /// Print the atom JSON. The default is one line: id, kind, due, text.
        #[arg(long)]
        json: bool,
        /// Write the rule into the user config, shared by every seat, instead of this seat's memories.
        #[arg(long)]
        user: bool,
        /// Record this project on the rule. With `--tag` and no project, the checkout's project is recorded when one resolves. With neither flag nothing is recorded.
        #[arg(short = 'p', long, value_name = "PROJECT")]
        project: Option<String>,
        /// Record this tag on the rule. Repeatable.
        #[arg(long, value_name = "TAG")]
        tag: Vec<String>,
        /// Mark this rule public, so `ljos handbook` may export it. The default is private. It records the project, from `-p` or the checkout. A runner cannot.
        #[arg(long)]
        public: bool,
    },
    /// List the command guard's rules: verdict, pattern and reason, one a line.
    ///
    /// Example: `ljos rules`
    Rules {
        /// Inspect a versioned release request as JSON, without updating any store.
        #[arg(long)]
        release_request: Option<PathBuf>,
        /// Check this active local rule ID against the supplied release request.
        #[arg(long, requires = "release_request")]
        receipt: Option<String>,
        /// Print pattern, verdict and reason as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Show what the command guard says about a command. It runs nothing.
    ///
    /// Put `--` before the command when that command has its own flags.
    /// The line after the command is what ljos remembers about it.
    #[command(after_help = "Example: `ljos policy -- git push --force`")]
    Policy {
        /// Exit 1 only when the answer denies the cloud seat push rule
        /// (a push outside the allowlist, a force push, or a branch delete).
        /// Any other rule stays a warning, and without this flag the exit stays 0.
        #[arg(long)]
        fail_on_deny: bool,
        /// Write the verdict as a binary Cap'n Proto PolicyOutput message on stdout.
        #[arg(long, conflicts_with = "explain")]
        capnp: bool,
        /// Print an explainable rule trace from ljos-policyd instead of the short line.
        #[arg(long, conflicts_with = "capnp")]
        explain: bool,
        /// With --explain, print the rule trace as JSON.
        #[arg(long, requires = "explain", conflicts_with = "sarif")]
        json: bool,
        /// With --explain, print the rule trace as SARIF 2.1.0 JSON.
        #[arg(long, requires = "explain", conflicts_with = "json")]
        sarif: bool,
        /// The command to judge. Put `--` before it when the command has flags of its own.
        argv: Vec<String>,
    },
    /// Answer the hook a coding runner calls before it acts.
    ///
    /// Hook JSON or plain text goes on stdin. The memories it bears on, and
    /// the guard's verdict, come out. Nothing matched is empty output.
    /// `--prompt --text` prints them plainly.
    ///
    /// Example: `echo "cargo test" | ljos hook --prompt --text`
    #[command(hide = true)]
    Hook(HookArgs),
    /// Run the ljos part of one git hook. The block `ljos git-hooks install` appends calls this.
    ///
    /// Example: `ljos git-hook post-commit`
    #[command(hide = true)]
    GitHook {
        /// Hook name, for example `post-commit`.
        name: String,
        /// Remote and URL git passed the hook.
        /// `push_lines` reads the remote from the process arguments.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<std::ffi::OsString>,
    },
    /// Install, remove, or show the global git hooks that book commits.
    ///
    /// Example: `ljos git-hooks status`
    GitHooks {
        /// `install`, `install-repo-push`, `uninstall`, or `status`.
        action: String,
    },
    /// Set, clear, or show the passphrase that unlocks this person's key.
    ///
    /// `set` and `clear` read the terminal. They are refused when a runner variable is set.
    ///
    /// Example: `ljos person-key status`
    PersonKey {
        /// `set`, `clear`, or `status`.
        action: String,
    },
    /// Show what the votes decide, and whether a push may proceed.
    ///
    /// First every named ballot, which is what the push check uses. A
    /// persona ballot and a `judge:` ballot count. Then the settle, as
    /// advice: the count, each voter's social power, and the option with
    /// its share of the group's weight. The push check is the named-ballot
    /// reading printed first. The model crate's reading, with shares and
    /// influence, is `--json`.
    /// An anchor is how far a persona keeps its own view, from 0 to 1.
    /// The page a person reads is the tracker's weighted settle when that
    /// command answers. `vissue` is a step when it is on `PATH` and either
    /// `--compare` is given or no model crate is on `PATH`. Its stdout is
    /// printed, and a failing `vissue` ends the command. With `--compare`,
    /// `ljos-consensus` on `PATH` and `vissue` absent, the step list is the
    /// model settle only and the model reading is printed. With neither
    /// binary the command errors. When the model crate is on `PATH`,
    /// `vissue` is on `PATH` and `--compare` is absent, the settle loop runs
    /// the model settle and a second tracker settle, and that page is
    /// printed when it contains `social power`.
    ///
    /// The model crate's settle weighs each model family as one voter.
    /// That weighing is advice. A ballot's family is the model its verified
    /// slot records, else the model a judge ballot (`judge:MODEL`) names,
    /// else the runner its persona runs on. Ballots that name none share
    /// one `unknown` family, so ten of them weigh as much as one labelled
    /// ballot. The tracker's settle weighs no family. The push check counts
    /// every named ballot.
    ///
    /// Example: `ljos consensus proj-1a2b`
    Consensus {
        /// The ticket whose votes to read.
        id: String,
        /// Print one JSON document and nothing else. The push cite stays at
        /// the top level under `push_cite`. The model crate's settle is under
        /// `settle`. The tracker's settle is under `tracker` when `--compare`
        /// ran. `surprising` and `reputation` are present when those readings ran.
        #[arg(long)]
        json: bool,
        /// Also run the tracker's own settle (`vissue consensus`), whose
        /// numbers can differ from the model crate's once trust rows exist.
        #[arg(long)]
        compare: bool,
        /// Read only: do not note an objection, file a child, or sit a
        /// round. By default a blocking objection with a reason is filed
        /// once (`Dissent holds TEXT`), and so is a minority a voter still
        /// holds after a settled majority (`Dissent holds OPTION`, once). A
        /// tie files nothing. A nit, a wording note or a style note is
        /// written on the issue. The same objection is not filed again.
        /// Each filing reading is one panel round, noted as `panel-round:
        /// N` (a `panel rN` title is round N). A round count does not
        /// change the ticket. When the seats still split, the reading
        /// names the open objection children.
        #[arg(long)]
        no_file: bool,
        /// Ballots the decision needs. Short of it the reading says so and
        /// exits 1: nothing is decided yet.
        #[arg(long, value_name = "N")]
        quorum: Option<usize>,
        /// With `--quorum`, the RFC 3339 time the ballots were due. Past it
        /// and still short, the vote has lapsed: the tracker notes `quorum
        /// timed out` once and this exits 3.
        #[arg(
            long,
            value_name = "RFC3339",
            requires = "quorum",
            allow_negative_numbers = true
        )]
        deadline: Option<String>,
    },
    /// Sign the record of a cloud run on a ticket.
    ///
    /// The record names the run's seat, the model, the run id and the run's public key, under this seat's pinned key. It is written before the run's first ballot.
    ///
    /// Example: `ljos slot proj-1a2b alice --model composer --run run-1 --key aa`
    #[command(hide = true)]
    Slot {
        /// The issue the run is launched for.
        issue: String,
        /// The `LJOS_SEAT` the run boots with. The run id is appended the
        /// way `ljos cloud up` appends it.
        seat: String,
        /// The model the run was launched on.
        #[arg(long)]
        model: String,
        /// The run id, the run's `CURSOR_AGENT_ID` or `GITHUB_RUN_ID`.
        #[arg(long)]
        run: String,
        /// The run's public seat key, the hex `ljos cloud up` printed on
        /// the run. The slot records this key. The count reads the drawer
        /// row.
        #[arg(long, value_name = "HEX")]
        key: String,
    },
    /// Record how much one voter counts another's view.
    ///
    /// FROM weighs TO at WEIGHT, a number from just above 0 up to 1. The row is stored with this seat's memories.
    ///
    /// Example: `ljos trust alice bob 0.5`
    Trust {
        /// Who is weighing. A seat or a persona name.
        from: String,
        /// Who is being weighed. A seat or a persona name.
        to: String,
        /// How much FROM counts TO, from just above 0 up to 1.
        #[arg(allow_negative_numbers = true)]
        weight: f64,
        /// Ids of stored files this row stands on. Repeat for several.
        #[arg(long)]
        why: Vec<String>,
        /// Domains this row is scoped to; none means it applies everywhere.
        #[arg(long, value_delimiter = ',')]
        about: Vec<String>,
    },
    /// Check that ljos is ready, and print the rows that need action.
    ///
    /// Exit 1 when a required program, the memory store or its token does not
    /// answer, the tool server a runner starts or the cloud signing key does
    /// not, the note queue is damaged, or the tracker directory is not
    /// writable. A tracker that has not been created yet does not fail this
    /// command.
    ///
    /// Offline by default (`--offline`): no network calls to crates.io are
    /// made, and fresh 24-hour day-cache entries under `$XDG_CACHE_HOME/ljos`
    /// are read locally. Pass `--check-crates` (alias `--do-cargo-check`) only
    /// interactively when you want to check published versions on
    /// `https://index.crates.io/`; do not pass it indiscriminately in scripts,
    /// loops, CI, or ephemeral hosts.
    ///
    /// `ljos status` runs this same check.
    ///
    /// For `LJOS_REGISTRY_CHECK`, `LJOS_PROBE_WAIT`,
    /// `LJOS_USER_RULES_SYNC_MS`, `LJOS_CLAIM_NOW`, and the single-default
    /// numeric settings this command checks, a value the reader does not
    /// keep ends with `; ignored, ... is in effect`.
    ///
    /// A value of those settings stopped at a ceiling ends with
    /// `; clamped to ...`.
    ///
    /// When an environment variable overrides `mcp.row_cap`, `mcp.idle_drop`,
    /// or `mcp.orphan_idle`, that file row ends with `; overridden by` that
    /// variable and the value in effect.
    #[command(visible_alias = "status", after_help = "Example: `ljos doctor`")]
    Doctor {
        /// Print every row, the ones that answer included.
        #[arg(long, visible_alias = "verbose")]
        all: bool,
        /// Refresh runner skills and runner env files this ljos wrote, and replace a stale cloud guard rule file. Also create a missing ljos home and config file, move a stale lock or pid file aside, start packsetd with `packset ensure`, and record a runner session seat. A skill edited by hand, an env file ljos did not write, a cloud guard file that is missing or not a known older version, git hooks, runner hooks, policy, credentials and keys are left in place. A stale file is moved aside with a `.bak` suffix.
        #[arg(long)]
        fix: bool,
        /// Skip live crates.io lookups (the default).
        #[arg(long, conflicts_with = "check_crates")]
        offline: bool,
        /// Query https://index.crates.io/ for published versions of seat crates (cached for 24h under $XDG_CACHE_HOME/ljos). Do not pass this in scripts, loops, CI, or ephemeral hosts.
        #[arg(long = "check-crates", visible_alias = "do-cargo-check")]
        check_crates: bool,
        /// Write the report as a binary Cap'n Proto DoctorReport message on stdout.
        #[arg(long, conflicts_with = "json")]
        capnp: bool,
        /// Print the health report and habitat rows as JSON.
        #[arg(long, conflicts_with = "capnp")]
        json: bool,
    },
    /// Open the due, claims and trust window.
    ///
    /// Needs the `ljos-hud` program. A missing program exits 127. `--hide`
    /// when that program is not installed exits 0. `ljos statusline` prints
    /// the same seat in one line without that program.
    /// `--size` is width x height, from 320 to 8192, and `--watch-secs` is
    /// a whole number of seconds from 1 to 3600.
    /// A flag wins over `LJOS_HUD_SIZE` or `LJOS_HUD_WATCH_SECS`.
    /// Those win over 1100x720 and 2 seconds. A bad value exits 2.
    ///
    /// Example: `ljos hud`
    Hud {
        /// Stay on the terminal. Default detaches.
        #[arg(long)]
        foreground: bool,
        /// Show or hide a running HUD.
        #[arg(long, group = "summon")]
        toggle: bool,
        /// Show a running HUD.
        #[arg(long, group = "summon")]
        show: bool,
        /// Hide a running HUD.
        #[arg(long, group = "summon")]
        hide: bool,
        /// Write a user-local .desktop launcher and Sway overlay include.
        #[arg(long)]
        install_desktop: bool,
        /// Window size as width x height, from 320 to 8192.
        ///
        /// Default is `LJOS_HUD_SIZE`, or 1100x720. This flag wins.
        // `allow_hyphen_values` keeps a leading dash as the `--size` value.
        #[arg(long, value_name = "WxH", allow_hyphen_values = true)]
        size: Option<String>,
        /// Watch period in whole seconds, from 1 to 3600.
        ///
        /// Default is `LJOS_HUD_WATCH_SECS`, or 2. This flag wins.
        // `allow_hyphen_values` keeps a leading dash as the `--watch-secs` value.
        #[arg(long, value_name = "N", allow_hyphen_values = true)]
        watch_secs: Option<String>,
    },
    /// Print how work on one ticket is meant to run.
    ///
    /// `--full` prints every store and every reason that work is refused.
    ///
    /// Example: `ljos protocol`
    Protocol {
        /// Print the whole protocol instead of the short form.
        #[arg(long)]
        full: bool,
    },
    /// Show the seat in use, or add one to the tracker.
    ///
    /// With `LJOS_SEAT` unset, a session id in this process names the seat.
    /// Claude Code, Codex and Cursor each sit as the runner plus a short id,
    /// and the source line names that variable. An exported `LJOS_SEAT` is
    /// the seat as written. With no seat and no session id, `ljos seat` prints
    /// `none` (reads use every seat) and a write uses the login name, or a short stable name
    /// when that login is missing. A session with no id that would share the
    /// bare runner name says so.
    /// `add` writes a row in the tracker's vissue.toml. The first `add`
    /// starts the list. A seat that is not on it can still write.
    /// A file that does not read refuses the write.
    /// `grant` records a quoted yes to close. `--via` has to be this
    /// process's seat.
    ///
    /// Example: `ljos seat`
    ///
    /// Add one with `LJOS_SEAT=alice ljos seat add alice`.
    #[command(after_help = "Example: `ljos seat`")]
    Seat {
        #[command(subcommand)]
        action: Option<SeatAction>,
    },
    /// Start the tool server a runner connects to.
    ///
    /// This runs the `ljos-mcp` installed beside this `ljos` and passes the arguments through. MCP is that tool server. A client that starts a server by its crate's name uses this command.
    ///
    /// Example: `ljos mcp`
    Mcp {
        /// Arguments passed to `ljos-mcp` as they stand.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<std::ffi::OsString>,
    },
    /// Connect ljos to a coding runner, or print the MCP entry to paste into one.
    ///
    /// With no `--harness`, ljos onboards every runner it finds.
    /// A pipe prints the MCP entry on stdout and the setup lines on stderr.
    /// MCP is the tool server the runner starts.
    /// `--example` prints harnesses.toml. A step that does not land exits 1.
    ///
    /// Example: `ljos onboard`
    Onboard {
        /// A runner named in ~/.config/ljos/harnesses.toml or shipped with ljos; `all` onboards every runner found on this machine, and `json` prints the entry to paste anywhere. Absent: `all`. A pipe prints the entry on stdout and the setup lines on stderr. `json` sets nothing up.
        #[arg(long)]
        harness: Option<String>,
        /// Report what would be written and write nothing.
        #[arg(long)]
        dry_run: bool,
        /// Print an example harnesses.toml and stop.
        #[arg(long)]
        example: bool,
        /// Skills directory. A shell runner that names none needs one.
        /// On any runner the skill is written here for this run.
        #[arg(long)]
        skills: Option<PathBuf>,
    },
    /// Remove runner configuration written by onboard.
    ///
    /// Example: `ljos offboard`
    Offboard {
        /// Remove one runner only. Without this, remove every recorded runner.
        /// `--harness` is the same flag `ljos onboard` uses.
        #[arg(long, visible_alias = "harness")]
        runner: Option<String>,
        /// Report what would be restored or removed and write nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Remove ljos from this machine.
    ///
    /// Offboard every runner, put the global git hooks back, remove the
    /// ljos programs, and leave a stub named ljos that answers a cached hook
    /// with an allow. packset, vissue, deedar and claimdag stay unless --all
    /// is set. Stop packsetd with `packset stop`. State, data and configuration
    /// stay unless --purge is set.
    ///
    /// Example: `ljos uninstall --dry-run`
    Uninstall {
        /// Report every step and write nothing.
        #[arg(long)]
        dry_run: bool,
        /// Leave the programs in place; runner files and git hooks still go.
        #[arg(long)]
        keep_programs: bool,
        /// Remove the other seat programs too: packset, vissue, deedar, claimdag.
        #[arg(long)]
        all: bool,
        /// Remove the seat's state, data, cache and configuration directories.
        #[arg(long)]
        purge: bool,
        /// Leave nothing where ljos was. A runner that cached the hook path
        /// then gets "not found", which every onboarded runner lets through.
        #[arg(long)]
        no_stub: bool,
        /// The directory the programs are in; the running ljos's own by default.
        #[arg(long)]
        bin_dir: Option<PathBuf>,
    },
    /// Write a signed directory another seat can receive.
    ///
    /// The directory holds this seat's memories, the stored files they cite, and
    /// a signed manifest. The other seat runs `ljos receive` on it.
    ///
    /// Example: `ljos handover --out /tmp/bag --issue proj-1a2b`
    Handover {
        /// Where to write the satchel.
        #[arg(long)]
        out: PathBuf,
        /// Projects to take whole.
        #[arg(long)]
        project: Vec<String>,
        /// Issues to take, with what they stand on.
        #[arg(long)]
        issue: Vec<String>,
        /// Copy the sealed satchel to another seat over ssh, as `user@host:path`; the receiver runs `ljos receive`.
        #[arg(long)]
        to: Option<String>,
        /// The log size the receiver kept last time (`size=` in its kept head): the bag then carries the bridge from it.
        #[arg(long)]
        since_size: Option<u64>,
        /// Carry only the atoms tagged `scope:NAME`, sealed with age to that scope's recipients in `.ljos/sync.toml`.
        #[arg(long, value_name = "NAME")]
        scope: Option<String>,
    },
    /// Check a handover directory. `--import` stores its memories here.
    ///
    /// Example: `ljos receive /tmp/bag --keep ~/.local/share/ljos/peer.head`
    Receive {
        /// The handover directory to check.
        dir: PathBuf,
        /// The head file `--keep` wrote at the last receive from the same sender.
        #[arg(long)]
        since: Option<PathBuf>,
        /// Write this bag's log head here, for `--since` next time.
        #[arg(long)]
        keep: Option<PathBuf>,
        /// Store the directory's memories here. Without this, the directory is only checked.
        #[arg(long)]
        import: bool,
    },
    /// List the memories due for review soonest.
    ///
    /// Eight of them, then one line on the review clock.
    ///
    /// Example: `ljos due`
    Due {
        /// List every due atom to read; none of them is put up for grading.
        #[arg(long)]
        all: bool,
        /// Put the page to the review judges. A claim they find holds is
        /// named for `ljos graded`. A contradicted one is named. The rest stay due.
        #[arg(long, conflicts_with = "all")]
        judge: bool,
        /// Print JSON. The human page is left off. The ids are the full ones `ljos graded` takes.
        #[arg(long, conflicts_with = "judge")]
        json: bool,
    },
    /// Score the judge log against outcomes: accuracy and calibration per decision.
    ///
    /// Example: `ljos judge-score`
    #[command(hide = true)]
    JudgeScore,
    /// File one ticket per module in a bundle, under a parent ticket.
    ///
    /// The same ids come back on every run. Each module waits on the modules it depends on. `vissue ready` then lists what can be built now.
    ///
    /// Example: `ljos bump-plan bundle --project demo --parent proj-1a2b`
    #[command(hide = true)]
    BumpPlan {
        /// The bundle directory: `locks/default.lock.json` and `package.sbom.cdx.json` inside it.
        bundle: PathBuf,
        /// The tracker project the issues go in.
        #[arg(long)]
        project: String,
        /// The bump ticket every module issue is a child of.
        #[arg(long)]
        parent: String,
        /// The generation named in titles and ids; default the lock's toolchain (`foss/2026.1`).
        #[arg(long)]
        generation: Option<String>,
        /// Print the rows and write nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// List the findings in a campaign file, one per line.
    ///
    /// `--remember` stores one lesson per finding a person or a seat resolved. `--issue` records the file on that ticket.
    ///
    /// Example: `ljos findings campaign.json`
    #[command(hide = true)]
    Findings {
        /// The campaign state file (`campaign.json`).
        state: PathBuf,
        /// Store one lesson per resolved finding with this seat's memories.
        #[arg(long)]
        remember: bool,
        /// With --remember, every finding, the ones a later attempt superseded too.
        #[arg(long)]
        all: bool,
        /// Record the state file as a stored file on this ticket.
        #[arg(long)]
        issue: Option<String>,
    },
    /// Record a number you measure again later, or list the ones you keep.
    ///
    /// A habit is that number. `ljos habit NAME VALUE` stores a reading; the one before is kept as what it was. `ljos habit NAME` shows one. `ljos habit` lists them, the change since the last reading, and when the next is due.
    ///
    /// Example: `ljos habit`
    Habit {
        /// The habit's name; absent, list every habit.
        name: Option<String>,
        /// The reading; absent, show the habit.
        #[arg(allow_negative_numbers = true)]
        value: Option<f64>,
        /// The unit the reading is in, for the reader.
        #[arg(long, default_value = "")]
        unit: String,
        /// How often a reading is taken: 7d, 24h, 2w, 30m. The next is due one cadence on.
        #[arg(long, default_value = "7d")]
        every: DurationText,
        /// Where the reading came from: a job id, a run, a file.
        #[arg(long, default_value = "")]
        source: String,
    },
    /// Start work on a ticket, or file a plan and sit it.
    ///
    /// `ljos sitting ISSUE` claims that ticket. `ljos sitting --plan TITLE -- ITEM...`
    /// files the parent and the items in one tracker commit, claims the parent,
    /// and prints the checklist. `ljos ready --mine` names the next unfinished
    /// item. `ljos finish ITEM` ticks that item off. Once the tracker lists
    /// seats, this seat has to be one of them.
    ///
    /// Example: `ljos sitting proj-1a2b`
    ///
    /// `ljos sitting --plan` files a checklist. Example: `LJOS_SEAT=alice ljos sitting --plan "Ship the codec" -p day -- "measure the files"`
    #[command(alias = "start", after_help = "Example: `ljos sitting proj-1a2b`")]
    Sitting {
        /// The tracker id of the issue. Absent when `--plan` files a new one.
        #[arg(
            value_name = "ISSUE",
            required_unless_present = "plan",
            conflicts_with = "plan"
        )]
        issue: Option<String>,
        /// File this parent and the items after `--`, then sit the parent.
        #[arg(long, value_name = "TITLE")]
        plan: Option<String>,
        /// No parent for the plan, even while an issue is held.
        #[arg(long, requires = "plan")]
        top: bool,
        /// File the plan without `:ORDERED: t` so independent items may run in parallel via `ljos schedule`.
        #[arg(long, requires = "plan")]
        parallel: bool,
        /// The project the plan is filed in. Pass it with `--plan`. Absent: this checkout's prefix, else Software.
        /// One name. A leading segment that repeats the tracker directory or its org prefix is dropped. Any other slash is refused.
        #[arg(short = 'p', long)]
        project: Option<String>,
        /// Checklist items, after `--`.
        #[arg(
            last = true,
            value_name = "ITEM",
            requires = "plan",
            allow_hyphen_values = true
        )]
        items: Vec<String>,
        /// Occupancy name, taken as given, the seat's own name too. Absent: this conversation's holder (`ljos seat`). Always scoped to the issue.
        #[arg(long)]
        assignee: Option<String>,
        /// Where USER.md and MEMORY.md are read from. `--dir` is the same flag as `ljos cards --dir`.
        #[arg(long, visible_alias = "dir", default_value = ".")]
        cards: PathBuf,
        /// Accepted and ignored. A blocked issue is sat and labelled `blocked-by`.
        #[arg(long)]
        anyway: bool,
        /// The recipe copied in before the ticket is recalled. Absent, a word from the closed set in the title, else sit. Kept until finish or release.
        #[arg(long)]
        playbook: Option<String>,
        /// Print every section in full, including the tracker and sync lines.
        /// Without it the command prints the claim, one line for claims still
        /// held, what the seat remembers, and the close. A commit that landed
        /// is quiet, and so is a push that landed. A refusal is one sentence.
        #[arg(long)]
        verbose: bool,
        /// Print `text`, `tracker_git` and `sync` as JSON. `text` is what a
        /// person sees. The other fields keep the commit and sync lines.
        #[arg(long)]
        json: bool,
    },
    /// Finish work on a ticket: remember the lesson. A `checklist` heading with no recorded signoff step is ticked done, and the claim on its parent stays. Otherwise, a ticket that is not a checklist heading and that this conversation claimed hands the claim back. A recorded signoff step with missing checks is refused and the claim stays. A decision `--close` with no panel is refused and the claim stays. A recorded signoff step stays TODO until its checks pass. A ticket that is not a checklist heading closes via `ljos finish ID --close` after its checks pass. Regular work needs a verified record of the result. A single holder may close when consensus falls short. That close gets `double_check`. Decisions and explicit quorums of two or more require consensus. Split, blocking or unreadable ballots stop the close.
    ///
    /// The deed is the stored record of finished work.
    ///
    /// A sitting is one conversation's claim on an issue.
    /// On a ticket this sitting claimed that is not a `checklist` heading, the claim is handed back.
    /// With no id, this finishes that issue.
    /// With none open, it exits 1 and names `ljos sitting ISSUE`.
    /// An empty id exits 1 and writes nothing.
    /// A named id that is not that issue is still finished. stderr names
    /// that id and the issue this conversation holds.
    /// `--quiet` leaves that line off.
    /// Another conversation of this seat is not that issue.
    /// Without `--close` and with no lesson, a ticket that is still TODO and that nobody has claimed is left as it is.
    /// The line names `ljos sitting ISSUE`.
    ///
    /// Example: `ljos finish --lesson "Cold metal seats."`
    #[command(after_help = "Example: `ljos finish --lesson \"Cold metal seats.\"`")]
    Finish {
        /// The tracker id of the issue. Absent: the issue this conversation holds.
        issue: Option<String>,
        /// Status: done, failed, or cancelled. Only `--close` with done or cancelled records it. Any other finish checks it and records nothing.
        #[arg(long, default_value = "done")]
        status: String,
        /// The lesson this work taught, two sentences at most.
        #[arg(long)]
        lesson: Option<String>,
        /// The lesson given after the issue without `--lesson`, as agents often write it.
        #[arg(value_name = "LESSON", conflicts_with = "lesson")]
        lesson_text: Option<String>,
        /// The option that turned out right, when the ballots are in and the world has said.
        #[arg(long)]
        outcome: Option<String>,
        /// The outcome is none of the ballot's options: the person answered with a new one.
        #[arg(long, requires = "outcome")]
        new_option: bool,
        /// The factor a refuted voter shrinks by when an outcome is named.
        #[arg(long, default_value_t = LEARN_BETA, allow_negative_numbers = true)]
        beta: f64,
        /// Claim generation recorded when the work was taken. Absent: the live one. A stale generation is refused.
        #[arg(long)]
        gen: Option<u64>,
        /// The name that holds it. Absent: this conversation's holder (`ljos seat`).
        #[arg(long)]
        assignee: Option<String>,
        /// Complete the claim and close the tracker ticket. For `--status done`, finish open children first. Regular work needs a verified deed. One holder may close with `double_check` when consensus falls short, unless quorum is set to two or more. Split, blocking or unreadable ballots stop the close. Decisions need consensus. Workflow and signoff checks still apply. CANCELLED with `--status cancelled` when no child is open and ballots are not split. With `--status failed` the claim is handed back and the ticket stays open.
        #[arg(long)]
        close: bool,
        /// Link the memories the ticket's title activates, say whether they
        /// were linked, and print the tracker and sync lines. Without it,
        /// finish links nothing and says the ticket and the next
        /// command. A commit that landed is quiet, and so is a push that
        /// landed or a sealed log. A refusal is one sentence.
        #[arg(long)]
        verbose: bool,
        /// Print `text`, `tracker_git` and `sync` as JSON. `text` is what a
        /// person sees. The other fields keep the commit and sync lines.
        #[arg(long)]
        json: bool,
        /// Leave off the line that names another issue.
        #[arg(long)]
        quiet: bool,
    },
    /// Put a finished or cancelled issue back to the state it had before it was closed.
    ///
    /// A person at their own terminal reopens directly; under a runner, pass `--quote`, `--at`, and `--via` carrying the owner's in-chat approval. The close stays on the logbook, with the reopen under it. The caller does not take the claim.
    ///
    /// Example: `ljos reopen proj-1a2b`
    Reopen {
        /// The tracker id of the issue.
        issue: String,
        /// The owner's yes, quoted as they said it (for reopening under a runner).
        #[arg(long)]
        quote: Option<String>,
        /// When the owner said it, as RFC 3339 (paired with `--quote` and `--via`).
        #[arg(long)]
        at: Option<String>,
        /// The seat carrying the owner's yes (paired with `--quote` and `--at`; must match this seat).
        #[arg(long)]
        via: Option<String>,
    },
    /// Take back this seat's own ballot or note on an issue. Nothing is deleted: the withdrawal is a dated note beside it.
    ///
    /// Example: `ljos withdraw proj-1a2b`
    Withdraw {
        /// The tracker id of the issue.
        issue: String,
        /// The note to take back, whole or the part of it that names one note. Without this, the ballot is taken back.
        #[arg(long, value_name = "TEXT")]
        note: Option<String>,
        /// The name a ballot was cast under, for a persona's ballot.
        #[arg(long = "as", value_name = "NAME")]
        as_persona: Option<String>,
    },
    /// Estimate how often each voter has been right, from the project's past votes.
    ///
    /// The default estimate is Dawid-Skene: it uses the ballots and no separate answer key.
    /// Pass `--method dmi` for Determinant Mutual Information peer prediction.
    ///
    /// Example: `ljos calibrate --project demo`
    Calibrate {
        /// The tracker project whose settled issues to read.
        #[arg(short, long)]
        project: String,
        /// Expectation-maximisation rounds for Dawid-Skene.
        #[arg(long, default_value_t = 20)]
        rounds: usize,
        /// Calibration algorithm to run: ds for Dawid-Skene or dmi for Determinant Mutual Information.
        #[arg(long, default_value = "ds")]
        method: String,
        /// Disjoint half-splits averaged per voter pair when using dmi.
        #[arg(long, default_value_t = 32)]
        splits: usize,
    },
    /// Verify cited files, transitive provenance lineage, ballots and consensus for one ticket.
    ///
    /// Checks each cited file's integrity and transitive lineage, counts signed ballots, verifies consensus, and checks sealed chunks when present.
    /// Exits 1 when a cited file fails integrity or lineage verification, sealed chunk verification fails, or consensus fails.
    ///
    /// Example: `ljos audit proj-1a2b`
    /// At a release checkpoint run `ljos audit --sample proj --round 1`.
    Audit {
        /// The ticket id to audit.
        #[arg(required_unless_present = "sample", conflicts_with_all = ["sample", "round"])]
        id: Option<String>,
        /// Check one completed double_check ticket without claiming it or casting a vote.
        #[arg(long, value_name = "PROJECT", requires = "round")]
        sample: Option<String>,
        /// One-based review round. Visit sorted ticket ids in turn. An empty JSON sample is null.
        #[arg(long, value_name = "N", requires = "sample")]
        round: Option<std::num::NonZeroUsize>,
        /// Print the audit report as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Initialize a project-local ticket store inside the current git repository.
    ///
    /// Creates `.ljos/tickets/vissue.toml` (or `--dir DIR`), sets a default
    /// project, generates an age keypair at `$XDG_CONFIG_HOME/vissue/age.key`
    /// unless `--no-keygen` or `--recipient` is given, and writes `.gitattributes`
    /// rules for append-only `.srec` chunks.
    ///
    /// Example: `ljos init --project demo`
    Init {
        /// Tracker directory relative to the repository top (default `.ljos/tickets`).
        #[arg(long, value_name = "DIR")]
        dir: Option<PathBuf>,
        /// Default project name for tickets filed inside this repository.
        #[arg(long = "project", value_name = "NAME")]
        project: Option<String>,
        /// Age public recipient key (`age1...`) to enroll. Repeatable.
        #[arg(long = "recipient", value_name = "AGE_PUBKEY")]
        recipients: Vec<String>,
        /// Recipient scope name to initialize (default `default`).
        #[arg(long, default_value = "default", value_name = "NAME")]
        scope: String,
        /// Register this repository tracker as a named route in the user config.
        #[arg(long)]
        register: bool,
        /// Skip automatic age keypair generation when no `--recipient` is given.
        #[arg(long)]
        no_keygen: bool,
        /// Overwrite existing `vissue.toml` or recipients files if present.
        #[arg(long)]
        force: bool,
        /// Print initialization details as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Encrypt an existing plaintext ticket into append-only chunks and remove its plaintext org file.
    ///
    /// Example: `ljos seal proj-1a2b`
    Seal {
        /// The ticket id to encrypt.
        id: String,
        /// Recipient scope configured in `vissue.toml`.
        #[arg(long, value_name = "NAME")]
        scope: Option<String>,
    },
    /// Decrypt a sealed ticket back into plaintext org.
    ///
    /// Keeps attached encrypted secrets in a sidecar directory unless
    /// `--drop-secrets` is set.
    ///
    /// Example: `ljos unseal proj-1a2b`
    Unseal {
        /// The ticket id to decrypt.
        id: String,
        /// Also remove attached secrets and the `.sealed` directory.
        #[arg(long)]
        drop_secrets: bool,
    },
    /// Manage encryption keys and append-only encrypted secrets attached to tickets.
    ///
    /// Example: `ljos secret list proj-1a2b`
    Secret {
        #[command(subcommand)]
        cmd: SecretCmd,
    },
    /// Show flow metrics, dependency bottlenecks, work-graph schedule and active lease health.
    ///
    /// Combines Kanban cycle and lead time quantiles, Little's Law pressure, critical paths, articulation points and active work leases.
    ///
    /// Example: `ljos flow`
    Flow {
        /// Limit the report to tickets in one project.
        #[arg(short = 'p', long)]
        project: Option<String>,
        /// Lookback window in days for throughput and completion quantiles.
        #[arg(long, default_value_t = 30)]
        window: u32,
        /// Print the flow dashboard as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Plan conflict-free parallel execution waves over open tickets, or audit one ticket's touched file scope.
    ///
    /// Combines open tracker tickets, `:BLOCKED_BY:` and `:ORDERED:` dependencies, `:FILES:` and `:TARGET:` scopes, and active tracker and claim-graph holds into parallel worker shards. With `--audit ISSUE`, checks git-touched paths under `--repo-root` against the ticket's declared `:FILES:` scopes and exits 1 when any touched path falls outside scope.
    ///
    /// Example: `ljos schedule --workers 4 --json`
    Schedule {
        /// Limit the schedule to tickets in one project.
        #[arg(short = 'p', long)]
        project: Option<String>,
        /// Maximum concurrent shards per wave.
        #[arg(long, default_value_t = 4, value_name = "K")]
        workers: usize,
        /// Do not cluster siblings and parents with the same `:PARENT:` into one shard.
        #[arg(long)]
        no_group_subtrees: bool,
        /// Policy for unscoped open tickets: warn, serialize, or project-lock.
        #[arg(long, default_value = "warn", value_name = "POLICY")]
        unscoped: String,
        /// Ignore active tracker claims and claim-graph holds instead of fencing conflicting tickets.
        #[arg(long)]
        no_fence_active: bool,
        /// Infer file scopes from title and body path tokens that exist under `--repo-root` when `:FILES:` is empty.
        #[arg(long)]
        infer_paths: bool,
        /// Repository directory used for `--infer-paths` and `--audit`. Defaults to the current directory.
        #[arg(long, value_name = "DIR")]
        repo_root: Option<PathBuf>,
        /// Audit git-touched paths under `--repo-root` against one ticket's declared `:FILES:` scopes.
        #[arg(long, value_name = "ISSUE")]
        audit: Option<String>,
        /// Print the wave schedule or scope audit report as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Inspect, verify, or flush the RFC 9162 tracker sidecar log and batched git commits.
    ///
    /// The pack is the sidecar log of tracker writes.
    /// When `LJOS_TRACKER_GIT=log` (or `async`, `rfc9162`, `sidecar`), tracker
    /// mutations append to `.sidecar/pack` (readable by `rfc9162-sidecar`) with
    /// zero hot-path git subprocesses, and periodically seal a C2SP checkpoint
    /// and batch-commit unflushed paths into one git commit with `RFC9162-*`
    /// trailers.
    ///
    /// Example: `ljos tracker status`
    Tracker {
        #[command(subcommand)]
        cmd: TrackerCmd,
    },
    /// Record that one due review was graded.
    ///
    /// The memory counts as recalled, unless `--lapsed` says the review was missed.
    ///
    /// Example: `ljos graded a6ae2751`
    Graded {
        /// The memory id from `ljos due`.
        id: String,
        /// Count the review as missed. Without this, the memory counts as recalled.
        #[arg(long)]
        lapsed: bool,
    },
    /// Update how much each voter's ballot counts, from the option that was right.
    ///
    /// Example: `ljos learn proj-1a2b --outcome keep`
    Learn {
        /// The ticket whose ballots to reweigh.
        id: String,
        /// The option that turned out right.
        #[arg(long)]
        outcome: String,
        /// The outcome is none of the ballot's options: the person answered with a new one.
        #[arg(long)]
        new_option: bool,
        /// The factor a refuted voter shrinks by.
        #[arg(long, default_value_t = LEARN_BETA, allow_negative_numbers = true)]
        beta: f64,
        /// How far a voter who was wrong for a long time moves back toward a full vote after this step. 0 leaves the new weight as the step set it.
        #[arg(long, default_value_t = 0.0, allow_negative_numbers = true)]
        share: f64,
        /// `record` (the default) counts each voter's hits and misses so far. `hedge` shrinks a voter who was wrong by `--beta`, then moves `--share` of the way back.
        #[arg(long, default_value = "record")]
        rule: String,
    },
    /// Print a shell completion script for bash, zsh, fish, powershell or elvish.
    ///
    /// The script completes subcommands and flags. Seat names and open ticket
    /// ids are filled in when the tracker on this machine is small enough to
    /// read while the shell waits. A larger tracker completes commands and
    /// flags only. The script does not edit a shell startup file. Bash reads
    /// ~/.bashrc, zsh reads ~/.zshrc, fish reads config.fish, PowerShell reads
    /// $PROFILE and Elvish reads rc.elv. The command reference gives the line.
    ///
    /// Example: `ljos completions bash`
    Completions {
        /// `bash`, `zsh`, `fish`, `powershell` or `elvish`.
        #[arg(required_unless_present = "candidates")]
        shell: Option<shell_complete::ShellName>,
        /// `seats` or `tickets`. The completion scripts ask for these.
        #[arg(long, hide = true, conflicts_with = "shell")]
        candidates: Option<shell_complete::Candidates>,
    },
    /// Print this message, or the help of one command.
    ///
    /// `--all` lists every command, including the ones left off the short list.
    ///
    /// Example: `ljos help search`
    Help {
        /// List every command, including those left off the short list.
        #[arg(long)]
        all: bool,
        /// The command to explain. Further words name a nested command.
        #[arg(value_name = "COMMAND")]
        command: Vec<String>,
    },
}

/// The status clap uses when the arguments could not be read.
const USAGE_STATUS: i32 = 2;

/// Print `line` and exit [`USAGE_STATUS`].
fn refuse_usage(line: impl std::fmt::Display) -> ! {
    ljos_cli::say!("{line}");
    std::process::exit(USAGE_STATUS);
}

/// `value` must be finite and in `(0, 1]`.
fn unit_interval(cmd: &str, flag: &str, value: f64) {
    if !(value.is_finite() && value > 0.0 && value <= 1.0) {
        refuse_usage(format!(
            "{cmd}: {flag} takes a number in (0, 1], not {value}."
        ));
    }
}

/// `value` must be finite and in `(0, 1)`.
fn open_unit(cmd: &str, flag: &str, value: f64) {
    if !(value.is_finite() && value > 0.0 && value < 1.0) {
        refuse_usage(format!(
            "{cmd}: {flag} takes a number in (0, 1), not {value}."
        ));
    }
}

/// `value` must be finite and in `[0, 1]`.
fn closed_unit(cmd: &str, flag: &str, value: f64) {
    if !(value.is_finite() && (0.0..=1.0).contains(&value)) {
        refuse_usage(format!(
            "{cmd}: {flag} takes a number in [0, 1], not {value}."
        ));
    }
}

/// `value` must be finite and in `[0, 1)`.
fn share_gap(cmd: &str, flag: &str, value: f64) {
    if !(value.is_finite() && (0.0..1.0).contains(&value)) {
        refuse_usage(format!(
            "{cmd}: {flag} takes a number in [0, 1), not {value}."
        ));
    }
}

/// A duration parse error that is a bad invocation, not a missing program.
fn duration_usage(err: &anyhow::Error) -> bool {
    let line = err.to_string();
    line.contains("does not fit in a timestamp") || line.contains("must be at least 1m")
}

/// What `ljos statusline` prints at a terminal. The runner pipes JSON.
fn statusline_tty_hint() -> &'static str {
    "ljos: statusline reads the runner's status JSON on stdin, so pipe that JSON to it."
}

/// One sentence for a mistyped command or flag. Other parse errors stay
/// with clap. Exit [`USAGE_STATUS`].
///
/// The command tree is built on a fresh thread. `run_command`'s frame is
/// already the whole command match, and building the tree again on that
/// stack is the cost a hook call is kept away from. A typo is not a hook
/// call. The thread is the 8 MiB a normal process gets.
fn usage_sentence(err: &clap::Error) -> Option<String> {
    use clap::error::{ContextKind, ErrorKind};
    let args: Vec<String> = std::env::args().skip(1).collect();
    if matches!(
        err.kind(),
        ErrorKind::InvalidSubcommand | ErrorKind::UnknownArgument
    ) {
        if let Some(line) = separator_sentence(&args) {
            return Some(line);
        }
    }
    match err.kind() {
        ErrorKind::InvalidSubcommand => {
            let Some(typed) = context_one(err, ContextKind::InvalidSubcommand) else {
                return blank_word_sentence(err, &args);
            };
            // clap calls a dash word on `mesh -- -x` a subcommand.
            if typed.starts_with('-') && after_separator(&typed, &args) {
                Some(separator_word_sentence(&typed, &args))
            } else {
                Some(command_sentence(&typed, &args))
            }
        }
        ErrorKind::UnknownArgument => {
            let Some(typed) = context_one(err, ContextKind::InvalidArg) else {
                return blank_word_sentence(err, &args);
            };
            if typed.starts_with('-') && after_separator(&typed, &args) {
                Some(separator_word_sentence(&typed, &args))
            } else if typed.starts_with('-') {
                Some(flag_sentence(&typed, &args))
            } else {
                Some(command_sentence(&typed, &args))
            }
        }
        // clap calls a dash word after the issue of `notes` a subcommand that
        // conflicts with the issue, as in `ljos notes proj-1 -- --`.
        // A verb that takes a title reads a word after the `--` as a value that
        // conflicts with a flag before it, as in
        // `ljos file --from rows.jsonl -- --from`.
        ErrorKind::ArgumentConflict => {
            let Some(typed) = context_one(err, ContextKind::InvalidSubcommand) else {
                return blank_word_sentence(err, &args).or_else(|| conflict_word_sentence(&args));
            };
            if typed.starts_with('-') && after_separator(&typed, &args) {
                Some(separator_word_sentence(&typed, &args))
            } else {
                conflict_extra_word_sentence(&typed, &args)
            }
        }
        ErrorKind::InvalidValue | ErrorKind::ValueValidation => {
            let empty = match err.get(ContextKind::InvalidValue) {
                Some(clap::error::ContextValue::String(text)) => text.is_empty(),
                _ => false,
            };
            let dashed = if empty {
                dash_after_value_flag(err, &args)
            } else {
                None
            };
            dashed
                .or_else(|| value_sentence(err, &args))
                .or_else(|| bad_value(err, &args))
        }
        ErrorKind::MissingRequiredArgument => missing_shell(&args)
            .or_else(|| missing_send_group(&args))
            .or_else(|| missing_argument(err, &args)),
        _ => None,
    }
}

/// The line for a command typed after a leading `--`, or `None` when a
/// command comes before it.
///
/// `--` ends the ljos flags, so clap reads the first word after it as the
/// command, and a flag there names no command.
/// A word right after a flag before `--` is that flag's value, unless it
/// names a command.
/// The run line moves the first word that names a command in front of the
/// `--`.
/// The search skips the word right after `--seat` or after a flag that
/// takes a value in every command.
/// It also skips the word after a `vissue claims` flag that takes a value,
/// such as `--root`, which no ljos command names.
/// The command may forward the other words.
/// A word ljos does not keep stays after the `--` when the line runs, as
/// `ljos claims -- --root <value>` does.
/// `--seat` and `--in-repo` go in front of the command.
/// A flag of the command, such as `--mine` or `--json`, goes right after
/// it.
/// The tracker rejects those words after `--`.
/// When neither line runs, the line names the help for that command.
/// A claims forward that vissue refuses is not named.
/// Values print as `<value>`, and the check reads the words as typed.
fn separator_sentence(args: &[String]) -> Option<String> {
    let at = args.iter().position(|arg| arg == "--")?;
    let commands = words_at(&[]).commands;
    let is_command = |word: &str| commands.iter().any(|name| name == word);
    let mut seat_name = false;
    let mut after_flag = false;
    for word in &args[..at] {
        if seat_name {
            seat_name = false;
        } else if word == "--seat" {
            seat_name = true;
        } else if !word.starts_with('-') && (!after_flag || is_command(word)) {
            return None;
        }
        after_flag = word.starts_with('-') && !word.contains('=');
    }
    let say = |line: &[String]| {
        format!(
            "ljos: a command goes before --, so run `{}`.",
            line.join(" ")
        )
    };
    let rest = &args[at + 1..];
    let value_flags = value_flags_everywhere();
    let found = (0..rest.len()).find(|&index| {
        is_command(&rest[index])
            && (index == 0
                || !(value_flags.contains(&rest[index - 1])
                    || claims_flag_takes_value(&rest[index - 1])))
    });
    let Some(found) = found else {
        return Some("ljos: a command goes before --, so run `ljos help`.".to_string());
    };
    let facts = separator_facts(rest[found..].to_vec());
    let pre = &args[..at];
    let others: Vec<String> = rest[..found]
        .iter()
        .chain(&rest[found + facts.path.len()..])
        .cloned()
        .collect();
    let mut first = RunLine::start();
    first.extend(pre);
    first.path(&facts.path);
    if !others.is_empty() {
        first.push("--".to_string(), "--");
        first.extend(&others);
    }
    // clap accepts a forwarded `--seat`, `--mine` or `--json`.
    // vissue rejects the first two after `--`, and ljos reads `--json`.
    // Those words stay off the trailing `--`.
    let claim = facts.path.len() == 1 && facts.path[0] == "claims";
    let kept = others
        .iter()
        .any(|word| ljos_keeps(word) || facts.takes(word).is_some() || facts.glued(word).is_some());
    if !kept && (others.is_empty() || facts.forwards) && run_line_runs(&first.typed) {
        return Some(say(&first.shown));
    }
    let mut front = RunLine::start();
    let mut moved = RunLine::default();
    let mut tail = RunLine::default();
    // `--in-repo` takes no value, so the bare switch stands in only for a
    // value that turns it on.
    // `--in-repo=false` or `--in-repo=0` names no run line.
    let mut in_repo_off = false;
    let mut words = pre.iter().chain(&others);
    while let Some(word) = words.next() {
        let name = word.split('=').next().unwrap_or(word);
        let bare = name.len() == word.len();
        if name == "--seat" {
            front.push(separator_word(word), word);
            if let Some(value) = bare.then(|| words.next()).flatten() {
                front.push("<value>".to_string(), value);
            }
        } else if name == "--in-repo" {
            if bare || matches!(&word[name.len() + 1..], "1" | "true") {
                front.push(name.to_string(), name);
            } else {
                in_repo_off = true;
            }
        } else if let Some(short) = facts.glued(word) {
            moved.push(format!("{short}<value>"), word);
        } else if let Some(takes) = facts.takes(word) {
            moved.push(separator_word(word), word);
            if let Some(value) = (takes && bare).then(|| words.next()).flatten() {
                moved.push("<value>".to_string(), value);
            }
        } else {
            tail.push(separator_word(word), word);
        }
    }
    let forwarded = !tail.typed.is_empty();
    let mut second = front;
    second.path(&facts.path);
    second.append(moved);
    if forwarded {
        second.push("--".to_string(), "--");
        second.append(tail);
    }
    if !in_repo_off && (!forwarded || facts.forwards) && run_line_runs(&second.typed) {
        return Some(say(&second.shown));
    }
    // vissue refuses this forward, and no claims flag of ljos explains it.
    // The hint names nothing when a flag comes first after `--`.
    // With `claims` first, clap reports `claims` itself, and the next line
    // would offer the neighbor `claim`, so that order names the help.
    if claim
        && found != 0
        && claims_forward_refused(&others)
        && !claims_words_own(pre)
        && !claims_words_own(&others)
    {
        return None;
    }
    let mut help = vec!["ljos".to_string(), "help".to_string()];
    help.extend(facts.path.iter().cloned());
    Some(say(&help))
}

/// A run line as it prints, beside the same line as typed.
/// The check parses the typed words, so `--days=3` is a day count there.
#[derive(Default)]
struct RunLine {
    shown: Vec<String>,
    typed: Vec<String>,
}

impl RunLine {
    fn start() -> Self {
        RunLine {
            shown: vec!["ljos".to_string()],
            typed: vec!["ljos".to_string()],
        }
    }

    /// One word that prints as `shown`.
    fn push(&mut self, shown: String, typed: &str) {
        self.shown.push(shown);
        self.typed.push(typed.to_string());
    }

    /// Words that print as [`separator_words`] shows them.
    fn extend(&mut self, words: &[String]) {
        self.shown.extend(separator_words(words));
        self.typed.extend_from_slice(words);
    }

    /// The command path, which prints as typed.
    fn path(&mut self, words: &[String]) {
        self.shown.extend_from_slice(words);
        self.typed.extend_from_slice(words);
    }

    fn append(&mut self, other: RunLine) {
        self.shown.extend(other.shown);
        self.typed.extend(other.typed);
    }
}

/// The flag spellings that take a value in every command that has them, and
/// `--seat`.
/// The separator line skips the word after one of them when it looks for
/// the command, so `ljos -- --seat file claims` names `claims`.
/// A flag that takes no value somewhere, as `--json` does, is left out.
fn value_flags_everywhere() -> Vec<String> {
    std::thread::Builder::new()
        .name("ljos-usage".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            let mut cmd = Cli::command();
            cmd.build();
            let mut takes = std::collections::BTreeMap::<String, bool>::new();
            let mut stack = vec![cmd];
            while let Some(cmd) = stack.pop() {
                let values = value_flag_spellings(&cmd);
                for name in flag_spellings(&cmd) {
                    let value = values.contains(&name);
                    *takes.entry(name).or_insert(value) &= value;
                }
                stack.extend(cmd.get_subcommands().cloned());
            }
            let mut names: Vec<String> = takes
                .into_iter()
                .filter_map(|(name, value)| value.then_some(name))
                .collect();
            names.push("--seat".to_string());
            names
        })
        .expect("usage hint thread")
        .join()
        .expect("usage hint")
}

/// Whether ljos keeps `word`, so the hint must not place it after `--`.
///
/// `--seat` and `--in-repo` are process flags.
/// `--mine`, `--stale` and `--days` stay in ljos and never go to vissue.
/// vissue rejects them.
fn ljos_keeps(word: &str) -> bool {
    let name = word.split('=').next().unwrap_or(word);
    name == "--seat" || name == "--in-repo" || CLAIMS_OWN_FLAGS.contains(&name)
}

/// The words of a run line as the line prints them.
/// The word after `--seat` is a seat name, so it prints as `<value>`.
fn separator_words(words: &[String]) -> Vec<String> {
    let mut seat_name = false;
    words
        .iter()
        .map(|word| {
            if std::mem::take(&mut seat_name) {
                return "<value>".to_string();
            }
            seat_name = word == "--seat";
            separator_word(word)
        })
        .collect()
}

/// One word of a run line as the line prints it.
///
/// A flag prints when its name is at most 24 letters, digits and dashes, as
/// `--mine` and `-hunter2` are.
/// The value after its `=` prints as `<value>`, and so does every other
/// word.
/// The line never repeats a path, a long token or a word with a quote.
fn separator_word(word: &str) -> String {
    let name = word.split('=').next().unwrap_or(word);
    let plain = name.starts_with('-')
        && name.len() <= 24
        && name
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || letter == '-');
    if !plain {
        "<value>".to_string()
    } else if name.len() < word.len() {
        format!("{name}=<value>")
    } else {
        name.to_string()
    }
}

/// What the separator line reads from the command tree.
struct SeparatorFacts {
    /// The command and the subcommand names right after it.
    path: Vec<String>,
    /// That command's flag spellings, each with whether it takes a value.
    flags: Vec<(String, bool)>,
    /// Whether that command takes dash-led words after `--`, as `claims` does
    /// for `vissue claims`.
    forwards: bool,
}

impl SeparatorFacts {
    /// Whether the flag of the command that `word` names takes a value.
    /// `None` when the command has no such flag.
    fn takes(&self, word: &str) -> Option<bool> {
        let name = word.split('=').next().unwrap_or(word);
        self.flags
            .iter()
            .find(|(flag, _)| flag.as_str() == name)
            .map(|&(_, takes)| takes)
    }

    /// The short flag of the command that `word` names with its value glued
    /// on, as `-pdemo` names `-p`.
    /// `None` unless that flag takes a value, so `-hunter2` stays one word.
    fn glued<'a>(&self, word: &'a str) -> Option<&'a str> {
        let name = flag_name(word);
        let glued = !word.starts_with("--") && !word.contains('=') && name.len() < word.len();
        (glued && self.takes(name) == Some(true)).then_some(name)
    }
}

/// The facts for the command `words` start with.
/// The tree is built on the 8 MiB thread [`words_at`] uses.
fn separator_facts(words: Vec<String>) -> SeparatorFacts {
    std::thread::Builder::new()
        .name("ljos-usage".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(move || separator_facts_inner(&words))
        .expect("usage hint thread")
        .join()
        .expect("usage hint")
}

fn separator_facts_inner(words: &[String]) -> SeparatorFacts {
    let mut cmd = Cli::command();
    cmd.build();
    let mut path = Vec::new();
    for word in words {
        let Some(sub) = cmd.find_subcommand(word).cloned() else {
            break;
        };
        path.push(word.clone());
        cmd = sub;
    }
    let mut flags = Vec::new();
    for arg in cmd.get_arguments() {
        let takes = arg.get_action().takes_values();
        let longs = arg
            .get_long()
            .into_iter()
            .chain(arg.get_all_aliases().unwrap_or_default());
        flags.extend(longs.map(|long| (format!("--{long}"), takes)));
        let shorts = arg
            .get_short()
            .into_iter()
            .chain(arg.get_all_short_aliases().unwrap_or_default());
        flags.extend(shorts.map(|short| (format!("-{short}"), takes)));
    }
    let forwards = cmd
        .get_arguments()
        .any(|arg| arg.is_positional() && arg.is_allow_hyphen_values_set());
    SeparatorFacts {
        path,
        flags,
        forwards,
    }
}

/// Whether `line` runs as a command.
/// The process flags come off first, as they do in `run_command`.
/// Help and version count, since neither is a usage error.
/// A `claims` line runs only when [`claims_line_runs`] says so, and not
/// with both `--mine` and `--json`, which `run_command` refuses.
fn run_line_runs(line: &[String]) -> bool {
    let raw: Vec<std::ffi::OsString> = line.iter().map(Into::into).collect();
    std::thread::Builder::new()
        .name("ljos-usage".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(move || {
            let (_, _, args) = take_process_flags(&raw);
            match Cli::command()
                .try_get_matches_from(args)
                .and_then(|matches| Cli::from_arg_matches(&matches))
            {
                Ok(Cli {
                    cmd:
                        Cmd::Claims {
                            mine,
                            stale,
                            json,
                            by,
                            agent,
                            project,
                            args,
                            ..
                        },
                }) => {
                    !(mine && json) && claims_line_runs(mine, stale, &by, &agent, &project, &args)
                }
                Ok(_) => true,
                Err(err) => matches!(
                    err.kind(),
                    clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
                ),
            }
        })
        .expect("usage hint thread")
        .join()
        .expect("usage hint")
}

/// Whether a parsed `ljos claims` runs.
/// Each forwarded word is a `vissue claims` flag or the value of one, since
/// vissue takes no other word, and [`claims_forward_refused`] passes it.
/// Every flag that takes a value has one.
/// The line mixes no `--mine` or `--stale` with a forward, as
/// [`claims_usage_line`] requires.
fn claims_line_runs(
    mine: bool,
    stale: bool,
    by: &Option<String>,
    agent: &Option<String>,
    project: &Option<String>,
    args: &[String],
) -> bool {
    if claims_forward_refused(args) {
        return false;
    }
    let mut words = args.iter();
    while let Some(word) = words.next() {
        if claims_flag_takes_value(word) && words.next().is_none() {
            return false;
        }
    }
    !claims_mixed(mine, stale, by, agent, project, args)
}

/// Whether `words` are a claims forward that vissue 0.25.0 refuses.
///
/// A bare value is refused, and so is a flag vissue does not take.
/// So is `=` on a flag that takes no value, as `--json=true` does.
/// `--in-repo=1` is refused here; the line parks the name in front.
fn claims_forward_refused(words: &[String]) -> bool {
    let mut words = words.iter();
    while let Some(word) = words.next() {
        if word == "--" || !word.starts_with('-') || !vissue_claims_flag(word) {
            return true;
        }
        let takes = matches!(
            flag_name(word),
            "--by" | "--agent" | "-p" | "-P" | "--project" | "--root" | "--prefix"
        );
        if word.contains('=') {
            if !takes {
                return true;
            }
        } else if claims_flag_takes_value(word) {
            match words.next() {
                Some(value) if value != "--" && !value.starts_with('-') => {}
                Some(_) => return true,
                None => {}
            }
        }
    }
    false
}

/// Whether `words` name `--mine`, `--stale` or `--days`.
fn claims_words_own(words: &[String]) -> bool {
    words
        .iter()
        .any(|word| CLAIMS_OWN_FLAGS.contains(&flag_name(word)))
}

/// Whether a claims line mixes `--mine` or `--stale` with a forward.
fn claims_mixed(
    mine: bool,
    stale: bool,
    by: &Option<String>,
    agent: &Option<String>,
    project: &Option<String>,
    args: &[String],
) -> bool {
    let forwarded = by.is_some() || agent.is_some() || project.is_some() || !args.is_empty();
    (mine || stale) && forwarded
}

/// The page `ljos ready` and `ljos list` print.
fn print_ready(args: ReadyArgs) -> Result<()> {
    let ReadyArgs {
        project,
        json,
        mine,
        unclaimed,
        limit,
        all,
    } = args;
    if mine {
        ljos_cli::emit_raw!(
            "{}",
            ljos_cli::plan::ready_mine(project.as_deref(), Width::stdout())?
        );
    } else {
        let page = ljos_cli::scan::for_reader(
            &ljos_cli::ready_view(
                project.as_deref(),
                json,
                limit,
                all,
                unclaimed,
                Width::stdout(),
            )?,
            human_color(),
        );
        ljos_cli::emit_raw!("{page}");
    }
    Ok(())
}

/// A word a person types at the root instead of the command.
///
/// The command is not run. `find` is the verb beside `ljos search` on the
/// bare screen. `add`, `save` and `store` are `remember`. `note-add` is
/// `note`. A real command spelled this way still runs, because this is
/// only asked after the word missed every command.
fn root_synonym(typed: &str) -> Option<&'static str> {
    match typed.to_ascii_lowercase().as_str() {
        "find" | "query" | "lookup" => Some("search"),
        "add" | "save" | "store" => Some("remember"),
        "note-add" | "add-note" => Some("note"),
        "close" => Some("finish"),
        "create" | "new" => Some("file"),
        "delete" | "rm" | "remove" => Some("forget"),
        "stat" | "status" => Some("doctor"),
        "stats" => Some("digest"),
        "edit" => Some("memories"),
        "memorize" | "memorise" => Some("remember"),
        "review" => Some("proposals"),
        "view" | "info" | "get" | "details" | "describe" | "children" => Some("show"),
        "unclaim" | "unassign" => Some("release"),
        _ => None,
    }
}

/// `lessons` is what a person calls the thing ljos keeps. It is not a
/// command, and no one verb is the right answer: finding one is `search`,
/// saving one is `remember`, and the ones waiting on a yes are `proposals`.
fn lessons_topic(typed: &str) -> bool {
    matches!(
        typed.to_ascii_lowercase().replace('_', "-").as_str(),
        "lessons" | "lesson" | "learnings" | "learning" | "learned" | "lore"
    )
}

/// More than one word after `recall`. It takes one ticket id, so the
/// words are a search the person forgot to quote.
///
/// A first word that is a ticket id is the ticket, and the line names
/// the one-id form. Otherwise the line prints the search that runs.
fn recall_words_sentence(args: &[String]) -> String {
    let split = args.iter().position(|arg| arg == "--");
    let before = command_words_rest(&args[..split.unwrap_or(args.len())]);
    let after = split.map_or(&[][..], |at| &args[at + 1..]);
    let first = before.iter().skip(1).chain(after).next();
    match first {
        Some(first) if !first.starts_with('-') && looks_like_ticket_id(first) => {
            "ljos: recall takes one ticket id, so run `ljos recall <id>`.".to_string()
        }
        _ => "ljos: recall takes one ticket id, so run `ljos search \"<words>\"` to look up words."
            .to_string(),
    }
}

/// The three verbs for a lessons word.
///
/// The words after it are not repeated, since they may be private.
fn lessons_sentence(typed: &str) -> String {
    let word = spaced_word(typed);
    format!(
        "ljos: no command{word}. To find lessons run `ljos search \"<words>\"`, to save one run `ljos remember \"The lexical default is BM25+.\"`, and to review the ones waiting run `ljos proposals`."
    )
}

/// The verb a word that is not a command was reaching for.
///
/// The start of exactly one verb wins first, so `prop` is `proposals`
/// and not the nearest short spelling. Then the nearest spelling, then
/// [`near_verb`].
fn pick_verb(typed: &str, names: &[String]) -> Option<String> {
    let folded = typed.trim().to_ascii_lowercase().replace('_', "-");
    start_of_verb(&folded, names)
        .or_else(|| closest(typed, names))
        .or_else(|| near_verb(typed, names))
        .map(str::to_string)
}

/// A word that is not a command but names one by its stem or a part.
///
/// `remembering` and `searches` are the verb with an ending on it, and
/// `search-lessons` carries one verb as a part. Aliases count as verbs.
fn near_verb<'a>(typed: &str, names: &'a [String]) -> Option<&'a str> {
    let folded = typed.trim().to_ascii_lowercase().replace('_', "-");
    if folded.is_empty() {
        return None;
    }
    let mut words = vec![folded.as_str()];
    words.extend(
        folded
            .split('-')
            .filter(|part| !part.is_empty() && *part != folded),
    );
    words.into_iter().find_map(|word| {
        names
            .iter()
            .map(String::as_str)
            .find(|name| *name == word && word.chars().count() >= 3)
            .or_else(|| stem_verb(word, names))
            .filter(|name| !name.eq_ignore_ascii_case(typed))
    })
}

fn stem_verb<'a>(word: &str, names: &'a [String]) -> Option<&'a str> {
    for ending in ["ing", "ed", "es", "er", "s"] {
        let Some(stem) = word.strip_suffix(ending) else {
            continue;
        };
        if stem.chars().count() < 3 {
            continue;
        }
        let with_e = format!("{stem}e");
        if let Some(name) = names
            .iter()
            .find(|name| name.as_str() == stem || name.as_str() == with_e)
        {
            return Some(name);
        }
    }
    None
}

fn start_of_verb<'a>(word: &str, names: &'a [String]) -> Option<&'a str> {
    if word.chars().count() < 3 {
        return None;
    }
    let mut found = names
        .iter()
        .filter(|name| name.len() > word.len() && name.starts_with(word));
    let first = found.next()?;
    found.next().is_none().then_some(first.as_str())
}

/// `issues`, `tickets`, `todo` and `board` are not commands.
///
/// A person reaching for a board means the ready list. Claims is where a
/// ticket already in hand shows up. The word is not run. `list` and `ls`
/// are commands, and run.
///
/// `mail`, `mailbox`, `message` and `messages` are not commands either.
/// Reading mail is `inbox` and writing it is `send`, so the line names both.
fn listing_sentence(typed: &str) -> Option<String> {
    match typed.to_ascii_lowercase().as_str() {
        "issues" | "tickets" | "todo" | "board" => Some(format!(
            "ljos: no command{}, and the closest is ready, so run `ljos ready`. `ljos claims` lists what is held.",
            spaced_word(typed)
        )),
        "mail" | "mailbox" | "message" | "messages" => Some(format!(
            "ljos: no command{}. To read mail run `ljos inbox`, and to send a message \
             run `ljos send SEAT TEXT`, or `ljos send --group NAME TEXT` to write to a group.",
            spaced_word(typed)
        )),
        _ => None,
    }
}

/// Whether `vissue claims` takes this flag. `ljos claims` forwards the
/// words after its own flags, and maps `--agent` to `--by` on the way.
/// The list is the pinned vissue's, with `-P`, the hidden short alias of
/// `--project`: vissue takes it, and its help does not print it. A
/// `bare_ljos` test checks that the pinned vissue takes `-P`.
fn vissue_claims_flag(arg: &str) -> bool {
    matches!(
        flag_name(arg),
        "--" | "--by"
            | "--agent"
            | "-p"
            | "-P"
            | "--project"
            | "--root"
            | "--prefix"
            | "--json"
            | "--no-route"
            | "-h"
            | "--help"
    )
}

/// Whether this `vissue claims` flag takes the next word as its value.
/// A value joined to it, as in `--root=/x` or `-pdemo`, is not the next word.
fn claims_flag_takes_value(arg: &str) -> bool {
    let name = flag_name(arg);
    name.len() == arg.len()
        && matches!(
            name,
            "--by" | "--agent" | "-p" | "-P" | "--project" | "--root" | "--prefix"
        )
}

/// The first word of `args` that `vissue claims` would refuse as a flag.
/// The words after `--` are not flags, and neither is the value after a
/// flag that takes one, so the check lets `--prefix -x` through. A `--`
/// in the place of that value still ends the scan, as vissue's parser
/// reads it as the separator and not as the value.
fn unknown_claims_flag(args: &[String]) -> Option<&String> {
    let mut words = args.iter();
    while let Some(arg) = words.next() {
        if arg == "--" {
            return None;
        }
        if !arg.starts_with('-') {
            continue;
        }
        if !vissue_claims_flag(arg) {
            return Some(arg);
        }
        if claims_flag_takes_value(arg) && words.next().is_some_and(|value| value == "--") {
            return None;
        }
    }
    None
}

/// The words the `ljos claims` flag check reads: the forwarded words, with
/// the `--` clap drops put back. clap keeps a `--` once the trailing words
/// have started, but drops one that comes before them, as in
/// `ljos claims -- --bogus`. When the command line `typed` ends with `args`
/// and the word before them is `--`, that `--` goes back in front. Only the
/// check reads it: `vissue claims` takes options only and refuses any word
/// after a leading `--`, so the forward sends clap's words.
fn claims_words(args: &[String], typed: &[String]) -> Vec<String> {
    let mut words = Vec::with_capacity(args.len() + 1);
    let before = typed.len().checked_sub(args.len() + 1);
    if let Some(at) = before {
        if !args.is_empty() && typed[at] == "--" && typed[at + 1..] == *args {
            words.push("--".to_string());
        }
    }
    words.extend_from_slice(args);
    words
}

/// The flags of `ljos claims` that stay in ljos and never go to vissue.
const CLAIMS_OWN_FLAGS: [&str; 3] = ["--mine", "--stale", "--days"];

/// The flags `vissue claims` takes that `ljos claims` does not name itself.
const VISSUE_CLAIMS_ONLY: [&str; 3] = ["--root", "--prefix", "--no-route"];

/// The flags of [`VISSUE_CLAIMS_ONLY`] that take no value.
const VISSUE_CLAIMS_BARE: [&str; 1] = ["--no-route"];

/// The line for a word of `words` that `vissue claims` would refuse.
///
/// clap passes every word from the first one it does not know on to
/// vissue, so `--mine`, `--stale` or `--days` after a vissue flag lands
/// there. That flag is ljos's own, so the line says it does not go with
/// the vissue flag rather than that claims has no such flag. It skips
/// `--agent` and the value after it, as the forward sends `--agent` to
/// vissue as `--by`, and it stops at `--`, even a `--` in the place of
/// that value, as vissue reads it as the separator. Any other word gets
/// the mistyped-flag line, which picks the closest from the flags of
/// claims and the ones only vissue takes.
fn claims_flag_sentence(typed: &str, words: &[String], typed_args: &[String]) -> String {
    if CLAIMS_OWN_FLAGS.contains(&flag_name(typed)) {
        let own = flag_shown(typed);
        let mut rest = words.iter();
        let mut passed = None;
        while let Some(word) = rest.next() {
            if word == "--" {
                break;
            }
            if !word.starts_with('-') || !vissue_claims_flag(word) {
                continue;
            }
            if flag_name(word) != "--agent" {
                passed = Some(word);
                break;
            }
            if claims_flag_takes_value(word) {
                match rest.next() {
                    Some(value) if value != "--" => {}
                    _ => break,
                }
            }
        }
        return match passed {
            Some(word) => format!(
                "ljos: claims {own} does not go with {}, which is passed to vissue claims, so drop one of them.",
                flag_shown(word)
            ),
            None => format!(
                "ljos: claims {own} does not go with the words passed to vissue claims, so drop one of them."
            ),
        };
    }
    flag_sentence_with(typed, typed_args, &VISSUE_CLAIMS_ONLY, &VISSUE_CLAIMS_BARE)
}

/// Where the words after the `claims` command start in `typed`, the
/// command line after the program name. The command is the first word
/// that is not a flag or the name after `--seat`, so a seat named
/// `claims` does not move the scan.
fn claims_command_end(typed: &[String]) -> usize {
    let mut seat_name = false;
    for (at, word) in typed.iter().enumerate() {
        if seat_name {
            seat_name = false;
        } else if word == "--seat" {
            seat_name = true;
        } else if !word.starts_with('-') {
            return at + 1;
        }
    }
    0
}

/// The line for `--mine` or `--stale` given with a word that goes to
/// `vissue claims`. It names the first word of `typed` after the `claims`
/// command that is not a flag of ljos's own: `--agent` as typed, a flag
/// vissue takes as one passed to vissue, and anything else as the words passed.
/// A `--` in the place of the value of `--days` ends the scan, as it
/// does in the scan of `claims_flag_sentence`.
fn claims_mix_sentence(own: &str, typed: &[String]) -> String {
    let mut words = typed[claims_command_end(typed)..].iter();
    let mut first = None;
    while let Some(word) = words.next() {
        let name = flag_name(word);
        if name == "--days" && name.len() == word.len() {
            match words.next() {
                Some(value) if value != "--" => continue,
                _ => break,
            }
        }
        if CLAIMS_OWN_FLAGS.contains(&name) || name == "--json" {
            continue;
        }
        first = Some(word);
        break;
    }
    match first {
        Some(word) if flag_name(word) == "--agent" => {
            format!("ljos: claims {own} does not go with --agent, so drop one of them.")
        }
        Some(word) if word != "--" && word.starts_with('-') && vissue_claims_flag(word) => {
            format!(
                "ljos: claims {own} does not go with {}, which is passed to vissue claims, so drop one of them.",
                flag_shown(word)
            )
        }
        _ => format!(
            "ljos: claims {own} does not go with the words passed to vissue claims, so drop one of them."
        ),
    }
}

/// The usage line for a `claims` mix, or `None` when the command may run.
///
/// The missing-tracker line comes later, so in a checkout that has no
/// tracker, `claims --mine --in-repo --root` names `--root`.
/// The run line for a mistyped flag reads the line as typed, so it keeps
/// `--seat NAME` and `--in-repo` in their places.
fn claims_usage_line(
    mine: bool,
    stale: bool,
    by: &Option<String>,
    agent: &Option<String>,
    project: &Option<String>,
    args: &[String],
) -> Option<String> {
    let typed_args = parsed_command_line();
    let words = claims_words(args, &typed_args);
    if let Some(typed) = unknown_claims_flag(&words) {
        return Some(claims_flag_sentence(typed, &words, &typed_command_line()));
    }
    if claims_mixed(mine, stale, by, agent, project, args) {
        let own = if mine { "--mine" } else { "--stale" };
        return Some(claims_mix_sentence(own, &typed_args));
    }
    None
}

/// The words `ljos claims` sends to `vissue claims`, with ljos's `--agent`
/// spelled `--by`. A flag's value and every word after `--` go as typed.
fn claims_forward_words(args: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(args.len());
    let mut value = false;
    let mut literal = false;
    for arg in args {
        if literal {
            out.push(arg.clone());
        } else if arg == "--" {
            literal = true;
            value = false;
            out.push(arg.clone());
        } else if value {
            value = false;
            out.push(arg.clone());
        } else {
            value = arg.starts_with('-') && claims_flag_takes_value(arg);
            out.push(match arg.as_str() {
                "--agent" => "--by".to_string(),
                a => a
                    .strip_prefix("--agent=")
                    .map_or_else(|| a.to_string(), |v| format!("--by={v}")),
            });
        }
    }
    out
}

fn command_sentence(typed: &str, args: &[String]) -> String {
    // An earlier copy of the word can be the verb, as in
    // `ljos file title file` or `ljos mesh " mesh"`, so the path ends at
    // the last copy. `context_one` trims `typed`, so the match trims too.
    let end = args
        .iter()
        .rposition(|arg| arg.trim() == typed)
        .unwrap_or(args.len());
    let path = command_words_before_positional_subcommand(&args[..end]);
    let here = words_at(&path);
    if here.at == ["recall"] && here.commands.is_empty() {
        return recall_words_sentence(args);
    }
    if let Some(line) = ticket_id_sentence(typed, &here.at, here.form.as_ref()) {
        return line;
    }
    if !here.at.is_empty() && slots_full(args, end, &here) {
        return extra_word_sentence(typed, args, &here);
    }
    if let Some(line) = listing_sentence(typed).filter(|_| here.at.is_empty()) {
        return line;
    }
    if here.at.is_empty() && lessons_topic(typed) {
        return lessons_sentence(typed);
    }
    let picked = if here.at.is_empty() {
        root_synonym(typed).map(str::to_string)
    } else {
        None
    };
    // A word already in the path is not a mistyped command.
    // Matching it would rewrite the verb, as in `ljos mesh mesh`.
    // `pick_verb` ignores case, so this check does too.
    let in_path = here.at.iter().any(|word| word.eq_ignore_ascii_case(typed));
    let picked = picked.or_else(|| {
        if in_path {
            None
        } else {
            pick_verb(typed, &here.commands)
        }
    });
    match picked {
        Some(name) => {
            let rewritten = rewrite_arg(args, typed, &name, &here);
            let word = spaced_word(typed);
            if rewritten.split(' ').any(|word| word == "--") && !line_parses(&rewritten) {
                // A `--` before the command makes clap read it as a value.
                if args[..end].iter().any(|arg| arg == "--") {
                    return separator_help_sentence(typed, &name, &here);
                }
                // The command came before the `--`, but its words after it do not run.
                let help = std::iter::once("ljos help")
                    .chain(here.at.iter().map(String::as_str))
                    .chain([name.as_str()])
                    .collect::<Vec<_>>()
                    .join(" ");
                return format!(
                    "ljos: no command{word}, and the closest is {name}, so run `{help}`."
                );
            }
            format!("ljos: no command{word}, and the closest is {name}, so run `{rewritten}`.")
        }
        // A verb with no subcommands under it has no command to mistype.
        // The word is one past the last one the verb takes.
        None if !here.at.is_empty() && here.commands.is_empty() => {
            extra_word_sentence(typed, args, &here)
        }
        // `pick_verb` skips a word that is already a command.
        // A command typed exactly after a `--` is named here.
        // No command before that `--` keeps the separator line.
        // A command before the `--` still names the help.
        None if args.iter().any(|arg| arg == "--")
            && here.commands.iter().any(|command| command == typed) =>
        {
            separator_sentence(args).unwrap_or_else(|| separator_help_sentence(typed, typed, &here))
        }
        None => {
            let help = if here.at.is_empty() {
                "ljos help".to_string()
            } else {
                format!("ljos {} --help", here.at.join(" "))
            };
            format!("ljos: that is not a command, so run `{help}`.")
        }
    }
}

/// The words a usage line uses for an extra word.
/// It names the word itself only when [`shown_word`] takes it.
fn extra_word_phrase(typed: &str) -> String {
    shown_word(typed).map_or_else(
        || "an extra word".to_string(),
        |word| format!("the extra word {word}"),
    )
}

/// The line for a word past the last one a verb takes.
///
/// clap reports that word as an unknown argument.
/// A mistyped command is a different kind, and both reach
/// [`command_sentence`].
/// Here the verb is right and the word is extra.
/// A word after the title of `file` is most often the body, so that line
/// moves it to `--body`.
fn extra_word_sentence(typed: &str, args: &[String], here: &UsageWords) -> String {
    let verb = here.at.join(" ");
    let help = format!("ljos {verb} --help");
    let phrase = match typed.trim() {
        "" => "an empty word".to_string(),
        "--" => "a second --".to_string(),
        _ => extra_word_phrase(typed),
    };
    if verb == "file" && !args.iter().any(|arg| flag_name(arg) == "--body") {
        let line = body_line(args, typed, here);
        if let Some(line) = line.filter(|line| line_parses(line)) {
            return format!(
                "ljos: file got {phrase} after its title, so run `{line}` to make it the body, or see `{help}`."
            );
        }
    }
    format!("ljos: {verb} got {phrase}, so run `{help}`.")
}

/// The command, with the extra word `typed` moved to `--body`.
/// It is `None` when the line cannot be read well enough to print a command
/// that runs.
///
/// The extra word is found by its place: the first word past the command
/// words and the ones the verb takes.
/// A flag value equal to it stays where it is.
/// A command word stays at its own place and nowhere else.
/// Flag names stay too.
/// Every other word is `<value>`, so no typed text is repeated.
/// `--body` goes before a `--`, where it is still a flag.
/// A word past the extra one is dropped, since `--body` takes one value.
fn body_line(args: &[String], typed: &str, here: &UsageWords) -> Option<String> {
    let mut words = vec!["ljos".to_string()];
    let mut taken = 0;
    let mut value_next = false;
    let mut separator = None;
    let mut body_at = None;
    for arg in args {
        if value_next {
            value_next = false;
            words.push("<value>".to_string());
        } else if separator.is_none() && arg == "--" {
            separator = Some(words.len());
            words.push(arg.clone());
        } else if separator.is_none() && arg.len() > 1 && arg.starts_with('-') {
            let (shown, takes_next) = flag_word(arg, here)?;
            value_next = takes_next;
            words.push(shown);
        } else {
            taken += 1;
            if taken <= here.at.len() {
                if *arg != here.at[taken - 1] {
                    return None;
                }
                words.push(arg.clone());
            } else if taken == here.at.len() + here.slots + 1 {
                // `context_one` trims the failing word. An empty word of
                // spaces is the raw argument, so trim both sides.
                if arg.trim() != typed.trim() {
                    return None;
                }
                body_at = Some(separator.unwrap_or(words.len()));
            } else if taken <= here.at.len() + here.slots {
                words.push("<value>".to_string());
            }
        }
    }
    words.insert(body_at?, "--body <value>".to_string());
    Some(words.join(" "))
}

/// Whether clap takes `line`, a whole command, with each `<value>` filled
/// in.
/// `--from` conflicts with the title and `--body`.
/// A line that keeps it would not run, so it is not printed.
///
/// Each value is filled with a word.
/// A number would pass `--quorum`, so a line with it would be printed and
/// then refused once a word went in.
fn line_parses(line: &str) -> bool {
    let words: Vec<String> = line
        .replace("<value>", "V")
        .split_whitespace()
        .map(str::to_string)
        .collect();
    words_parse(words)
}

/// Whether clap takes `words`, with `ljos` first.
fn words_parse(words: Vec<String>) -> bool {
    std::thread::Builder::new()
        .name("ljos-usage".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(move || Cli::try_parse_from(words).is_ok())
        .expect("usage hint thread")
        .join()
        .expect("usage hint")
}

/// Whether `typed` comes after a `--` that follows a command word.
/// clap reads every word there as a value.
/// So a word there that starts with a dash is an extra word.
/// A `--` with no command before it is a different mistake.
/// The words are the ones clap sees, with `--seat` and its name taken off.
/// clap names the first copy of a word.
/// So a copy before the `--` is the word it names.
/// A joined copy, as in `--bogus=foo`, is a copy of `--bogus`.
/// A flag the verb takes is no copy, since clap accepts it.
/// Then the word after the `--` is the extra one.
fn after_separator(typed: &str, args: &[String]) -> bool {
    let kept = clap_words(args);
    let Some(at) = kept.iter().position(|arg| arg == "--") else {
        return false;
    };
    let words = command_words_rest(&kept[..at]);
    if words.is_empty() || !kept[at + 1..].iter().any(|arg| arg == typed) {
        return false;
    }
    let copy = kept[..at]
        .iter()
        .any(|arg| flag_name(arg) == flag_name(typed));
    !copy
        || words_at(&words)
            .flags
            .iter()
            .any(|flag| flag == flag_name(typed))
}

/// The command line as clap reads it, with `--seat` and its name taken off
/// the way `take_seat_flag` does before parsing.
fn clap_words(args: &[String]) -> Vec<String> {
    let raw: Vec<std::ffi::OsString> = std::iter::once("ljos".to_string())
        .chain(args.iter().cloned())
        .map(std::ffi::OsString::from)
        .collect();
    take_seat_flag(&raw)
        .1
        .iter()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
}

/// The line for a dash word that comes first after a `--` and conflicts with
/// a flag before it, as in `ljos file --from rows.jsonl -- --from`.
/// clap reads the word as the title, and `--from` conflicts with the title.
/// The words before the `--` must run alone, so that word is the whole
/// conflict. Any other conflict keeps clap's error.
/// Words before the `--` that run alone hold a command, so the word after
/// it is past that command, and no copy test is needed here.
fn conflict_word_sentence(args: &[String]) -> Option<String> {
    let kept = clap_words(args);
    let at = kept.iter().position(|arg| arg == "--")?;
    let typed = kept.get(at + 1)?;
    if !typed.starts_with('-') {
        return None;
    }
    let before: Vec<String> = std::iter::once("ljos".to_string())
        .chain(kept[..at].iter().cloned())
        .collect();
    words_parse(before).then(|| separator_word_sentence(typed, args))
}

/// The line for a dash word after a `--` that follows a command.
/// clap reads it as a value, so the verb got an extra word.
/// The verb is the command words before the `--`.
/// A verb with commands under it gets this line too.
fn separator_word_sentence(typed: &str, args: &[String]) -> String {
    let at = args
        .iter()
        .position(|arg| arg == "--")
        .unwrap_or(args.len());
    let here = words_at(&command_words_rest(&args[..at]));
    extra_word_sentence(typed, args, &here)
}

/// The line for a mistyped command after a `--`.
/// It is used when the swapped line keeps that `--` and does not parse.
/// clap reads every word after the `--` as a value.
/// So the line names the help for the command.
/// A typed word that is itself a command names that command.
fn separator_help_sentence(typed: &str, name: &str, here: &UsageWords) -> String {
    let name = if here.commands.iter().any(|command| command == typed) {
        typed
    } else {
        name
    };
    let mut help = vec!["ljos".to_string(), "help".to_string()];
    help.extend(here.at.iter().cloned());
    help.push(name.to_string());
    format!(
        "ljos: a command goes before --, so run `{}`.",
        help.join(" ")
    )
}

fn slots_full(args: &[String], end: usize, here: &UsageWords) -> bool {
    here.slots > 0 && positionals_before(args, end, here) >= here.slots
}

fn positionals_before(args: &[String], end: usize, here: &UsageWords) -> usize {
    let mut path_seen = 0;
    let mut positionals = 0;
    let mut skip_seat = false;
    let mut value_next = false;
    let mut literal = false;
    let own_seat = here.flags.iter().any(|flag| flag == "--seat");
    for arg in &args[..end] {
        if skip_seat {
            skip_seat = false;
            continue;
        }
        if !literal && !own_seat && arg == "--seat" {
            skip_seat = true;
            continue;
        }
        if !literal && ((!own_seat && arg.starts_with("--seat=")) || arg == "--in-repo") {
            continue;
        }
        if value_next {
            value_next = false;
            continue;
        }
        if !literal && arg == "--" {
            literal = true;
            continue;
        }
        if !literal && arg.len() > 1 && arg.starts_with('-') {
            if let Some((_, takes_next)) = flag_word(arg, here) {
                value_next = takes_next;
            }
            continue;
        }
        if path_seen < here.at.len() && *arg == here.at[path_seen] {
            path_seen += 1;
        } else {
            positionals += 1;
        }
    }
    positionals
}

fn conflict_extra_word_sentence(typed: &str, args: &[String]) -> Option<String> {
    let end = args
        .iter()
        .rposition(|arg| arg.trim() == typed)
        .unwrap_or(args.len());
    let here = words_at(&command_words_before_positional_subcommand(&args[..end]));
    if here.at.is_empty() || !slots_full(args, end, &here) {
        return None;
    }
    Some(
        ticket_id_sentence(typed, &here.at, here.form.as_ref())
            .unwrap_or_else(|| extra_word_sentence(typed, args, &here)),
    )
}

/// The line for an empty word past the last one a verb takes, as in
/// `ljos file title ""` or `ljos notes proj-1 ""`.
/// [`context_one`] drops a word that is empty or only spaces.
/// Without this line, clap's own error would print.
/// A verb with commands under it keeps clap's error unless its positional
/// slots are already full.
fn blank_word_sentence(err: &clap::Error, args: &[String]) -> Option<String> {
    let value = err
        .get(clap::error::ContextKind::InvalidArg)
        .or_else(|| err.get(clap::error::ContextKind::InvalidSubcommand))?;
    let clap::error::ContextValue::String(typed) = value else {
        return None;
    };
    if !typed.trim().is_empty() {
        return None;
    }
    let end = args.iter().rposition(|arg| arg == typed)?;
    let here = words_at(&command_words_before_positional_subcommand(&args[..end]));
    (!here.at.is_empty() && (here.commands.is_empty() || slots_full(args, end, &here)))
        .then(|| extra_word_sentence(typed, args, &here))
}

/// Repeats a flag word for a usage line.
/// The bool is true when the next word is the flag's value.
/// A flag the verb does not take gives `None`.
///
/// A value in the same word prints as `<value>`: `--parent=<value>`, and
/// `-p<value>` for a short flag with its value joined on.
/// One short word can hold more than one flag, as in `-qp`.
fn flag_word(arg: &str, here: &UsageWords) -> Option<(String, bool)> {
    let known = |name: &str| here.flags.iter().any(|flag| flag.as_str() == name);
    let takes = |name: &str| here.value_flags.iter().any(|flag| flag.as_str() == name);
    if arg.starts_with("--") {
        let name = flag_name(arg);
        if !known(name) {
            return None;
        }
        if arg.len() > name.len() {
            return Some((format!("{name}=<value>"), false));
        }
        return Some((name.to_string(), takes(name)));
    }
    let mut shown = "-".to_string();
    for (at, letter) in arg.char_indices().skip(1) {
        let name = format!("-{letter}");
        if !known(name.as_str()) {
            return None;
        }
        shown.push(letter);
        if takes(name.as_str()) {
            let rest = &arg[at + letter.len_utf8()..];
            if rest.is_empty() {
                return Some((shown, true));
            }
            let joined = if rest.starts_with('=') {
                "=<value>"
            } else {
                "<value>"
            };
            return Some((format!("{shown}{joined}"), false));
        }
    }
    Some((shown, false))
}

fn flag_sentence(typed: &str, args: &[String]) -> String {
    flag_sentence_with(typed, args, &[], &[])
}

/// [`flag_sentence`], with `more` added to the flags the closest one is
/// picked from. `ljos claims` adds the flags only `vissue claims` takes.
/// A closest flag in `bare` takes no value, so the line drops a `=value`
/// typed with the mistyped flag.
fn flag_sentence_with(typed: &str, args: &[String], more: &[&str], bare: &[&str]) -> String {
    let path = command_words(args, typed);
    let here = words_at(&path);
    let stem = flag_name(typed).trim_start_matches('-').to_string();
    let mut flags = here.flags.clone();
    flags.extend(more.iter().map(|flag| (*flag).to_string()));
    let names = flag_names(&flags);
    let where_ = if here.at.is_empty() {
        "ljos".to_string()
    } else {
        here.at.join(" ")
    };
    if let Some(flag) = negative_number_flag(typed, args, &here)
        .or_else(|| negative_duration_flag(typed, args, &here))
    {
        return bad_value_line(&flag, args);
    }
    if project_flag_typed(typed) {
        if matches!(where_.as_str(), "sitting" | "start") && !args.iter().any(|arg| arg == "--plan")
        {
            return sitting_project_line();
        }
        if !here.flags.iter().any(|flag| flag == "-p") {
            let shown = project_flag_shown(typed);
            return format!(
                "ljos: {where_} has no flag {shown}. The verbs that take -p are {}.",
                english_and(&here.project_verbs, CommaBeforeAnd::Omit)
            );
        }
    }
    let shown = flag_shown(typed);
    // After a flag that takes no dash word, a word that starts with two
    // dashes and is no flag of the verb gets the unknown-flag line, even
    // one close to a real flag. The closest arm would repeat the command
    // without the value, so `near` is none.
    let near =
        if args.iter().position(|arg| arg == typed).is_some_and(|at| {
            value_flag_before(at, args, &here).is_some_and(|(_, no_dash)| no_dash)
        }) {
            None
        } else {
            closest(&stem, &names)
        };
    // `--hello` is two edits from `--help`, so that closest line would hide this one.
    // A flag closer than `help` keeps the closest line.
    if matches!(near, None | Some("help")) {
        if let Some(line) = dash_value_line(typed, args, &here) {
            return line;
        }
    }
    match near {
        Some(name) => {
            let flag = flag_text(typed, name, &flags);
            let rewritten = if bare.contains(&flag) {
                let plain: Vec<String> = args
                    .iter()
                    .map(|arg| {
                        if arg == typed {
                            flag_name(arg).to_string()
                        } else {
                            arg.clone()
                        }
                    })
                    .collect();
                rewrite_arg(&plain, flag_name(typed), flag, &here)
            } else {
                rewrite_arg(args, typed, flag, &here)
            };
            format!(
                "ljos: {where_} has no flag {shown}, and the closest is {flag}, so run `{rewritten}`."
            )
        }
        None => {
            let help = if here.at.is_empty() {
                "ljos --help".to_string()
            } else {
                format!("ljos {} --help", here.at.join(" "))
            };
            format!("ljos: {where_} has no flag {shown}, so run `{help}`.")
        }
    }
}

/// The line for a dash word right after a flag that takes a value, as in
/// `ljos file -p demo --body --hello title`.
/// clap reads `--hello` as a flag, so `--body` got no value.
/// `--body=--hello` gives the flag that value.
/// A short word, as in `ljos log --seat -x`, keeps the flag line.
fn dash_value_line(typed: &str, args: &[String], here: &UsageWords) -> Option<String> {
    let at = args.iter().position(|arg| arg == typed)?;
    dash_value_line_at(at, args, here)
}

/// The value flag just before the word at `at`, when that flag takes the
/// next word and no earlier word is `--`.
/// The bool is true when the flag takes no dash word.
/// A short flag that does take a dash word returns `None`, so the joined
/// form stays a long-flag hint.
/// `None` when the word at `at` does not follow such a flag.
fn value_flag_before(at: usize, args: &[String], here: &UsageWords) -> Option<(String, bool)> {
    let typed = args.get(at)?;
    if !typed.starts_with("--") {
        return None;
    }
    if args[..at].iter().any(|arg| arg == "--") {
        return None;
    }
    let own_seat = here.flags.iter().any(|flag| flag == "--seat");
    let mut flag = None;
    let mut index = 0;
    while index < at {
        let arg = args[index].as_str();
        if !own_seat && arg == "--seat" {
            index += 1;
            if index < at && !args[index].starts_with('-') {
                index += 1;
            }
            continue;
        }
        if (!own_seat && arg.starts_with("--seat=")) || arg == "--in-repo" {
            index += 1;
            continue;
        }
        flag = Some(arg);
        index += 1;
    }
    let flag = flag?;
    let (shown, takes_next) = flag_word(flag, here)?;
    if !takes_next {
        return None;
    }
    // A cluster's last letter is the one that takes the next word.
    let spelling = if flag.starts_with("--") {
        flag_name(flag).to_string()
    } else {
        let letter = shown.chars().last()?;
        format!("-{letter}")
    };
    let no_dash = here.no_dash_flags.iter().any(|name| name == &spelling);
    if !flag.starts_with("--") && !no_dash {
        return None;
    }
    Some((shown, no_dash))
}

/// [`dash_value_line`] for the word at `at`, which can repeat an earlier word.
/// A flag that takes no dash word gets no line. After it, a word that starts
/// with two dashes and is no flag of the verb gets the unknown-flag line,
/// even a word close to a real flag.
/// A switch after it keeps clap's missing-value error.
fn dash_value_line_at(at: usize, args: &[String], here: &UsageWords) -> Option<String> {
    let (shown, no_dash) = value_flag_before(at, args, here)?;
    if no_dash {
        return None;
    }
    let typed = args.get(at)?;
    Some(format!(
        "ljos: {} read {typed} as a flag, so write `{shown}={typed}` to give {shown} that value.",
        here.at.join(" ")
    ))
}

/// clap's empty invalid value: the next word was a flag, as in
/// `ljos file -p demo --body --json title`.
/// The flag is the one clap names, so a switch before it, as in
/// `ljos file --top --body --json title`, is passed over.
/// A bare `--`, as in `ljos file --body -- title`, is no value, so clap's
/// error stays.
/// So does a flag with a value of its own, as in
/// `ljos file --priority --body text title`: the value was left out.
/// A switch after a flag that takes no dash word, as in
/// `ljos file --priority --json title` or `ljos list --limit --json`, keeps
/// clap's error: [`dash_value_line_at`] builds no joined form.
/// A word that starts with two dashes and is no flag of the verb is not this
/// case. [`flag_sentence_with`] prints the unknown-flag line for it, even
/// when the word is close to a real flag.
fn dash_after_value_flag(err: &clap::Error, args: &[String]) -> Option<String> {
    let named = context_one(err, clap::error::ContextKind::InvalidArg)?;
    let named = named.split_whitespace().next()?;
    let named_at = args
        .windows(2)
        .position(|pair| pair[0] == named && pair[1].starts_with("--") && pair[1] != "--")?;
    let here = words_at(&command_words_rest(&args[..named_at]));
    let own_seat = here.flags.iter().any(|flag| flag == "--seat");
    let mut at = named_at + 1;
    // Process flags are gone before clap parses, so a `--seat` or
    // `--in-repo` between the value flag and the next word is not the
    // word clap read as a dash value.
    while at < args.len() {
        let arg = args[at].as_str();
        if !own_seat && arg == "--seat" {
            at += 1;
            if at < args.len() && !args[at].starts_with('-') {
                at += 1;
            }
            continue;
        }
        if (!own_seat && arg.starts_with("--seat=")) || arg == "--in-repo" {
            at += 1;
            continue;
        }
        break;
    }
    let typed = args.get(at)?;
    if !typed.starts_with("--") || typed == "--" {
        return None;
    }
    let takes_value = flag_word(typed, &here).is_some_and(|(_, takes_next)| takes_next);
    if typed.contains('=') || takes_value {
        return None;
    }
    dash_value_line_at(at, args, &here)
}

fn value_sentence(err: &clap::Error, args: &[String]) -> Option<String> {
    use clap::error::ContextKind;
    let typed = context_one(err, ContextKind::InvalidValue)?;
    if typed.starts_with('-') || args.iter().any(|arg| arg == "--candidates") {
        return None;
    }
    let path = command_words(args, &typed);
    if path != ["completions"] {
        return None;
    }
    let mut options = context_list(err, ContextKind::ValidValue);
    if options.is_empty() {
        options = context_list(err, ContextKind::SuggestedValue);
    }
    if options.is_empty() {
        return None;
    }
    // `pwsh` is the program PowerShell installs. It is not an alias: the
    // line names `powershell`, and that is the script the person runs.
    let picked = (typed.eq_ignore_ascii_case("pwsh"))
        .then_some("powershell")
        .filter(|name| options.iter().any(|have| have == *name))
        .map(str::to_string)
        .or_else(|| closest(&typed, &options).map(str::to_string));
    let here = words_at(&path);
    let line = match picked {
        Some(name) => {
            let rewritten = rewrite_arg(args, &typed, &name, &here);
            let word = spaced_word(&typed);
            format!("ljos: no shell{word}, and the closest is {name}, so run `{rewritten}`.")
        }
        None => {
            let rewritten = rewrite_arg(args, &typed, "bash", &here);
            format!("ljos: that is not a shell, so run `{rewritten}`.")
        }
    };
    Some(line)
}

fn bad_value(err: &clap::Error, args: &[String]) -> Option<String> {
    use clap::error::ContextKind;
    context_one(err, ContextKind::InvalidValue)?;
    let flag = context_one(err, ContextKind::InvalidArg).unwrap_or_default();
    let flag = flag.split_whitespace().next().unwrap_or(flag.as_str());
    let flag = if flag.is_empty() {
        "value".to_string()
    } else if flag.starts_with('-') {
        flag.to_string()
    } else {
        format!("--{flag}")
    };
    Some(bad_value_line(&flag, args))
}

/// The line for a flag that does not accept the value it was given.
fn bad_value_line(flag: &str, args: &[String]) -> String {
    let cmd = command_path_head(args);
    let help = help_of(&cmd);
    format!("{cmd}: {flag} does not accept that value. The values it takes are in `{help}`.")
}

/// The flag a whole negative number was typed after, named as it was typed.
///
/// `typed` is the word clap names, and it may be only the first letters of
/// the number.
/// The number is the first word that starts with `typed` and that clap did
/// not already take as the value of a flag that takes a negative number.
/// A whole number is a dash, then digits, and at most one dot followed by
/// digits.
/// The word before it starts with a dash, takes the next word, and refuses
/// a negative number.
/// A `--` before that word leaves the no-flag line in place.
fn negative_number_flag(typed: &str, args: &[String], here: &UsageWords) -> Option<String> {
    let mut at = 0;
    loop {
        at += args[at..].iter().position(|arg| arg.starts_with(typed))?;
        if !taken_as_negative_value(args, at, here) {
            break;
        }
        at += 1;
    }
    if !whole_negative_number(&args[at]) {
        return None;
    }
    if args[..at].iter().any(|arg| arg == "--") {
        return None;
    }
    let (shown, spelling) = flag_taking_word_at(args, at, here)?;
    if !here
        .refused_negative_flags
        .iter()
        .any(|name| name == &spelling)
    {
        return None;
    }
    Some(shown)
}

/// True when clap reads the word at `at` as the value of the flag before it.
/// That flag takes a negative number, and the word passes clap's own number
/// test, so clap did not report this word.
fn taken_as_negative_value(args: &[String], at: usize, here: &UsageWords) -> bool {
    if args[..at].iter().any(|arg| arg == "--") {
        return false;
    }
    let Some((_, spelling)) = flag_taking_word_at(args, at, here) else {
        return false;
    };
    here.negative_value_flags
        .iter()
        .any(|name| name == &spelling)
        && args[at].strip_prefix('-').is_some_and(clap_number)
}

/// The flag word before `at` as shown, and its spelling, when it takes the
/// next word as its value.
/// A short flag is spelled by the last letter of the word.
fn flag_taking_word_at(args: &[String], at: usize, here: &UsageWords) -> Option<(String, String)> {
    let before = at.checked_sub(1).and_then(|index| args.get(index))?;
    if !before.starts_with('-') {
        return None;
    }
    let (shown, takes_next) = flag_word(before, here)?;
    if !takes_next {
        return None;
    }
    let spelling = if before.starts_with("--") {
        flag_name(before).to_string()
    } else {
        let letter = shown.chars().last()?;
        format!("-{letter}")
    };
    Some((shown, spelling))
}

/// The number test clap uses for a word after a flag that takes a negative
/// number: digits, at most one dot after the first digit, and at most one
/// exponent after the first character that is not the last character.
fn clap_number(text: &str) -> bool {
    let mut seen_dot = false;
    let mut exponent = None;
    for (index, byte) in text.bytes().enumerate() {
        match byte {
            b'0'..=b'9' => {}
            b'.' if !seen_dot && exponent.is_none() && index > 0 => seen_dot = true,
            b'e' | b'E' if exponent.is_none() && index > 0 => exponent = Some(index),
            _ => return false,
        }
    }
    exponent.is_none_or(|index| index + 1 != text.len())
}

/// A dash, then digits, with at most one dot that is followed by digits.
fn whole_negative_number(word: &str) -> bool {
    let Some(body) = word.strip_prefix('-') else {
        return false;
    };
    let Some((lead, rest)) = one_dot(body) else {
        return false;
    };
    all_digits(lead) && rest.is_none_or(all_digits)
}

/// The flag a negative duration word was typed after, as it was typed.
///
/// A duration word is a dash, then digits, then ASCII letters.
/// The flag before that word takes the next word, and its parser is a duration.
/// An earlier word that only shares clap's prefix is passed over.
/// A `--` before the word leaves the flag unnamed.
fn negative_duration_flag(typed: &str, args: &[String], here: &UsageWords) -> Option<String> {
    for (at, word) in args.iter().enumerate().skip(1) {
        if word == "--" {
            return None;
        }
        if !word.starts_with(typed) || !whole_negative_duration(word) {
            continue;
        }
        let Some((shown, spelling)) = flag_taking_word_at(args, at, here) else {
            continue;
        };
        if here.duration_flags.iter().any(|name| name == &spelling) {
            return Some(shown);
        }
    }
    None
}

/// A dash, then digits, then ASCII letters.
///
/// The letters may be empty, so a bare `-2` counts.
/// A dot, or a digit after a letter, does not.
fn whole_negative_duration(word: &str) -> bool {
    let Some(body) = word.strip_prefix('-') else {
        return false;
    };
    let split = body
        .find(|ch: char| !ch.is_ascii_digit())
        .unwrap_or(body.len());
    let (digits, letters) = body.split_at(split);
    !digits.is_empty() && letters.bytes().all(|byte| byte.is_ascii_alphabetic())
}

/// The text before a single dot, and the text after it when a dot is there.
fn one_dot(body: &str) -> Option<(&str, Option<&str>)> {
    match body.split_once('.') {
        None => Some((body, None)),
        Some((lead, rest)) if !rest.contains('.') => Some((lead, Some(rest))),
        Some(_) => None,
    }
}

/// True when every byte is an ASCII digit, and the text is not empty.
fn all_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// The empty-text line when `send` names a group and no text was typed.
///
/// Clap stops before `Cmd::Send` on the missing text, and the
/// missing-argument line would ask for a seat. The group form takes no
/// seat, so the line is the one an empty group message already prints.
/// `--group NAME` and `--group=NAME` count only before a bare `--`.
/// No `--group`, or a `--group` with an empty value, is left for the
/// seat form. A name that is not plain prints `NAME`.
fn missing_send_group(args: &[String]) -> Option<String> {
    if command_path_head(args) != "send" {
        return None;
    }
    let name = match group_flag_before_separator(args) {
        None => return None,
        Some(name) if name.is_empty() => return None,
        Some(name) => name,
    };
    Some(empty_text_line("send", &send_run(Some(&name), None)))
}

/// The group typed before a bare `--`, or `Some("")` when `--group` has
/// no value. `None` when no `--group` was typed.
fn group_flag_before_separator(args: &[String]) -> Option<String> {
    let mut rest = args.iter().map(String::as_str);
    while let Some(arg) = rest.next() {
        if arg == "--" {
            return None;
        }
        if let Some(value) = arg.strip_prefix("--group=") {
            return Some(value.to_string());
        }
        if arg == "--group" {
            let Some(value) = rest.next() else {
                return Some(String::new());
            };
            if value.starts_with('-') {
                return Some(String::new());
            }
            return Some(value.to_string());
        }
    }
    None
}

/// `--scope` on `file` before a bare `--`.
///
/// clap's missing list names `--encrypt`, not the flag that required it.
/// A word after `--` is a title, not a flag.
fn file_saw_scope(args: &[String]) -> bool {
    if command_path_head(args) != "file" {
        return false;
    }
    for arg in args {
        if arg == "--" {
            return false;
        }
        let name = arg.split('=').next().unwrap_or(arg.as_str());
        if name == "--scope" {
            return true;
        }
    }
    false
}

/// The first word of a clap missing-argument name, such as `--deadline`.
fn flag_token(name: &str) -> &str {
    name.split_whitespace().next().unwrap_or(name)
}

/// The clause for a missing name other than `--encrypt`.
///
/// `--deadline` and `--quorum` name the flag that required them. Any other
/// name is printed as clap spelled it, so the value name is kept, and the
/// repeat marker after a closing `>` is dropped.
fn other_need(name: &str) -> String {
    match flag_token(name) {
        "--deadline" => "--quorum needs --deadline".to_string(),
        "--quorum" => "--deadline needs --quorum".to_string(),
        _ => drop_repeat_marker(name),
    }
}

/// One line when `file` was given `--scope` and `--encrypt` is missing.
///
/// `--encrypt` alone stays `ljos file: --scope needs --encrypt.`.
/// Each other missing name is named on that same line.
fn scope_gap_line(args: &[String], names: &[String]) -> Option<String> {
    if !file_saw_scope(args) {
        return None;
    }
    let mut saw_encrypt = false;
    let mut others = Vec::new();
    for name in names {
        if flag_token(name) == "--encrypt" {
            saw_encrypt = true;
        } else {
            others.push(other_need(name));
        }
    }
    if !saw_encrypt {
        return None;
    }
    if others.is_empty() {
        return Some("ljos file: --scope needs --encrypt.".to_string());
    }
    let mut clauses = Vec::with_capacity(others.len() + 1);
    clauses.push("--scope needs --encrypt".to_string());
    clauses.extend(others);
    Some(format!(
        "ljos file: {}.",
        english_and(&clauses, CommaBeforeAnd::Keep)
    ))
}

fn missing_argument(err: &clap::Error, args: &[String]) -> Option<String> {
    use clap::error::ContextKind;
    let names = context_list(err, ContextKind::InvalidArg);
    if let Some(line) = scope_gap_line(args, &names) {
        return Some(line);
    }
    let missing = context_one(err, ContextKind::InvalidArg)
        .or_else(|| {
            context_list(err, ContextKind::InvalidArg)
                .into_iter()
                .next()
        })
        .unwrap_or_else(|| "an argument".to_string());
    let cmd = command_path_head(args);
    let help = help_of(&cmd);
    if cmd == "usage" {
        return Some(
            "usage needs a start day. Pass it as `ljos usage --since YYYY-MM-DD`.".to_string(),
        );
    }
    if matches!(cmd.as_str(), "sitting" | "start")
        && args_name_project(args)
        && !args.iter().any(|arg| arg == "--plan")
    {
        return Some(sitting_project_line());
    }
    let missing = drop_repeat_marker(&missing);
    Some(format!(
        "{cmd} needs {missing}. `{help}` lists what to pass."
    ))
}

/// clap marks a repeated value as `<TEXT>...`. The missing-argument line
/// ends in a period, so the marker would print four dots. Only the marker
/// right after a closing `>` goes, wherever it sits in the list; `...`
/// inside a name stays.
fn drop_repeat_marker(missing: &str) -> String {
    missing.replace(">...", ">")
}

/// `-p` on `sitting` files a plan. Without `--plan` the line says so and
/// names every verb that takes `-p`.
fn sitting_project_line() -> String {
    format!(
        "ljos: sitting takes -p with --plan. The verbs that take -p are {}.",
        project_verbs_sentence()
    )
}

fn project_verbs_sentence() -> String {
    english_and(&words_at(&[]).project_verbs, CommaBeforeAnd::Omit)
}

fn project_flag_typed(typed: &str) -> bool {
    matches!(project_flag_shown(typed), "-p" | "-P" | "--project")
}

fn project_flag_shown(typed: &str) -> &str {
    typed.split('=').next().unwrap_or(typed)
}

fn args_name_project(args: &[String]) -> bool {
    args.iter().any(|arg| {
        arg == "-p" || arg == "-P" || arg == "--project" || arg.starts_with("--project=")
    })
}

/// Whether a list joined by `and` keeps the comma before `and`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CommaBeforeAnd {
    /// `A and B`, and `A, B and C`.
    Omit,
    /// `A, and B`, and `A, B, and C`.
    Keep,
}

/// Join `items` with `and`.
///
/// `comma` picks the layout, as [`CommaBeforeAnd`] shows.
/// A single item is returned as it is.
/// An empty list is `none`.
fn english_and(items: &[String], comma: CommaBeforeAnd) -> String {
    let before_and = match comma {
        CommaBeforeAnd::Omit => "",
        CommaBeforeAnd::Keep => ",",
    };
    match items {
        [] => "none".to_string(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{}{before_and} and {last}", rest.join(", ")),
    }
}

fn project_verb_names(root: &clap::Command) -> Vec<String> {
    let mut names = Vec::new();
    for sub in root.get_subcommands() {
        if sub.is_hide_set() {
            continue;
        }
        let takes = sub.get_arguments().any(|arg| arg.get_short() == Some('p'));
        if takes {
            names.push(sub.get_name().to_string());
        }
    }
    names.sort();
    names.dedup();
    names
}

fn command_path_head(args: &[String]) -> String {
    let path = words_at(&command_words_rest(args)).at;
    if path.is_empty() {
        "ljos".to_string()
    } else {
        path.join(" ")
    }
}

fn help_of(cmd: &str) -> String {
    if cmd == "ljos" {
        "ljos --help".to_string()
    } else {
        format!("ljos {cmd} --help")
    }
}

fn missing_shell(args: &[String]) -> Option<String> {
    if command_words_rest(args) != ["completions"] {
        return None;
    }
    let mut line = vec!["ljos".to_string()];
    for arg in args {
        if arg == "completions" {
            line.push(arg.clone());
        } else if arg.starts_with('-') {
            let name = flag_shown(arg);
            line.push(if arg.contains('=') {
                format!("{name}=<value>")
            } else {
                name
            });
        } else {
            push_value(&mut line);
        }
    }
    line.push("bash".to_string());
    Some(format!(
        "ljos: completions needs a shell, so run `{}`.",
        line.join(" ")
    ))
}

struct UsageWords {
    at: Vec<String>,
    commands: Vec<String>,
    flags: Vec<String>,
    /// The flag spellings that take a value, as `--parent` or `-p`.
    value_flags: Vec<String>,
    /// The flag spellings that take no joined form: those whose parser reads
    /// a number, and the four in [`LEFT_OUT_FLAGS`], where a value left out
    /// is likelier than a value that starts with two dashes.
    no_dash_flags: Vec<String>,
    /// Spellings whose parser refuses a negative number.
    /// An unsigned count, a closed set, a duration, and [`PRIORITY_FLAG`].
    refused_negative_flags: Vec<String>,
    /// Spellings whose next word may be a negative number, through
    /// `allow_negative_numbers` or `allow_hyphen_values`.
    negative_value_flags: Vec<String>,
    /// Spellings whose parser is [`DurationText`].
    /// A letter-suffix duration word is refused only on these flags.
    /// A bare number such as `-2` is also refused on an unsigned flag.
    duration_flags: Vec<String>,
    /// How many words the verb takes by place.
    slots: usize,
    /// What an id-taking verb expected, and the command from its example line.
    form: Option<(String, String)>,
    /// Verbs whose short flag `-p` names a project, in name order.
    project_verbs: Vec<String>,
}

fn words_at(path: &[String]) -> UsageWords {
    let path = path.to_vec();
    std::thread::Builder::new()
        .name("ljos-usage".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(move || words_at_inner(&path))
        .expect("usage hint thread")
        .join()
        .expect("usage hint")
}

fn words_at_inner(path: &[String]) -> UsageWords {
    let mut cmd = Cli::command();
    cmd.build();
    let project_verbs = project_verb_names(&cmd);
    let mut at = Vec::new();
    for name in path {
        let Some(sub) = cmd.find_subcommand(name).cloned() else {
            break;
        };
        at.push(name.clone());
        cmd = sub;
    }
    UsageWords {
        at,
        commands: child_names(&cmd),
        flags: flag_spellings(&cmd),
        value_flags: value_flag_spellings(&cmd),
        no_dash_flags: no_dash_flag_spellings(&cmd),
        refused_negative_flags: refused_negative_spellings(&cmd),
        negative_value_flags: negative_value_spellings(&cmd),
        duration_flags: duration_flag_spellings(&cmd),
        slots: cmd.get_positionals().count(),
        form: ticket_form(&cmd),
        project_verbs,
    }
}

/// An extra word that is a ticket id, on a verb that takes one.
///
/// The line names what that verb's id argument says, and the command from
/// its example. A word that is not an id stays a missing command.
fn ticket_id_sentence(
    typed: &str,
    at: &[String],
    form: Option<&(String, String)>,
) -> Option<String> {
    if at.is_empty() || !vissue_id(typed) {
        return None;
    }
    let (expected, example) = form?;
    let verb = at.join(" ");
    Some(format!(
        "ljos: {verb} expected {expected}, so run `{example}`."
    ))
}

fn ticket_form(cmd: &clap::Command) -> Option<(String, String)> {
    let mut expected = None;
    for arg in cmd.get_arguments() {
        if arg.get_index().is_none() || !arg_takes_ticket(arg) {
            continue;
        }
        let help = arg.get_help().map(plain_styled).unwrap_or_default();
        let phrase = expected_phrase(&help);
        if !phrase.is_empty() {
            expected = Some(phrase);
            break;
        }
    }
    let expected = expected?;
    let example = example_form(cmd)?;
    Some((expected, example))
}

fn arg_takes_ticket(arg: &clap::Arg) -> bool {
    if let Some(names) = arg.get_value_names() {
        for name in names {
            if name.eq_ignore_ascii_case("issue") || name.eq_ignore_ascii_case("node") {
                return true;
            }
        }
    }
    let Some(help) = arg.get_help() else {
        return false;
    };
    let help = plain_styled(help).to_ascii_lowercase();
    help.contains("tracker id")
        || help.contains("ticket id")
        || help.contains("issue id")
        || help.contains("the ticket")
}

fn expected_phrase(help: &str) -> String {
    let sentence = help.split(['.', '\n']).next().unwrap_or(help).trim();
    let mut chars = sentence.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };
    let rest: String = chars.collect();
    let lower = match rest.chars().next() {
        Some(next)
            if first.is_ascii_uppercase() && (next.is_lowercase() || next.is_whitespace()) =>
        {
            first.to_ascii_lowercase()
        }
        None if first.is_ascii_uppercase() => first.to_ascii_lowercase(),
        _ => first,
    };
    format!("{lower}{rest}")
}

fn example_form(cmd: &clap::Command) -> Option<String> {
    let blobs = [cmd.get_long_about(), cmd.get_about()];
    for blob in blobs.into_iter().flatten() {
        if let Some(form) = example_in(&plain_styled(blob)) {
            return Some(form);
        }
    }
    None
}

fn example_in(text: &str) -> Option<String> {
    let at = text.find("Example:")?;
    let rest = text[at + "Example:".len()..].trim_start();
    let start = rest.find('`')?;
    let tail = &rest[start + 1..];
    let end = tail.find('`')?;
    let form = &tail[..end];
    (!form.is_empty()).then(|| form.to_string())
}

fn plain_styled(text: &clap::builder::StyledStr) -> String {
    text.to_string()
}

fn child_names(cmd: &clap::Command) -> Vec<String> {
    let mut names = Vec::new();
    for sub in cmd.get_subcommands() {
        names.push(sub.get_name().to_string());
        names.extend(sub.get_all_aliases().map(str::to_string));
    }
    names.sort();
    names.dedup();
    names
}

fn flag_spellings(cmd: &clap::Command) -> Vec<String> {
    spellings_where(cmd, |_| true)
}

/// The spellings of the flags that take a value.
fn value_flag_spellings(cmd: &clap::Command) -> Vec<String> {
    spellings_where(cmd, |arg| arg.get_action().takes_values())
}

/// Text flags kept with the numeric parsers.
/// A value left out is likelier than a value that starts with two dashes.
/// `--priority` is a letter. `--type` and `--kind` are text, and so is
/// `--deadline`.
const LEFT_OUT_FLAGS: &[&str] = &["--priority", "--type", "--kind", "--deadline"];

/// A spaced number after `--priority` gets the refusal line.
/// The parser takes any text, so `--priority=-1` is read and not refused here.
const PRIORITY_FLAG: &str = "--priority";

/// Spellings of the flags that take a value and take no dash word.
/// A numeric parser is one of those flags. [`LEFT_OUT_FLAGS`] names the rest.
fn no_dash_flag_spellings(cmd: &clap::Command) -> Vec<String> {
    spellings_where(cmd, |arg| {
        arg.get_action().takes_values() && (parser_reads_a_number(arg) || left_out_flag(arg))
    })
}

/// Spellings of the value flags that refuse a negative number.
fn refused_negative_spellings(cmd: &clap::Command) -> Vec<String> {
    spellings_where(cmd, |arg| {
        arg.get_action().takes_values() && refuses_a_negative_number(arg)
    })
}

/// Spellings of the value flags whose next word may start with a dash and
/// a number.
fn negative_value_spellings(cmd: &clap::Command) -> Vec<String> {
    spellings_where(cmd, |arg| {
        arg.get_action().takes_values()
            && (arg.is_allow_negative_numbers_set() || arg.is_allow_hyphen_values_set())
    })
}

/// An unsigned parser, a closed set, a duration, or [`PRIORITY_FLAG`].
fn refuses_a_negative_number(arg: &clap::Arg) -> bool {
    parser_is_unsigned(arg)
        || closed_value_set(arg)
        || priority_flag(arg)
        || parser_is_duration(arg)
}

fn left_out_flag(arg: &clap::Arg) -> bool {
    if let Some(long) = arg.get_long() {
        let spelling = format!("--{long}");
        if LEFT_OUT_FLAGS.contains(&spelling.as_str()) {
            return true;
        }
    }
    if let Some(aliases) = arg.get_all_aliases() {
        for alias in aliases {
            let spelling = format!("--{alias}");
            if LEFT_OUT_FLAGS.contains(&spelling.as_str()) {
                return true;
            }
        }
    }
    false
}

/// True when the value parser's type is a number.
fn parser_reads_a_number(arg: &clap::Arg) -> bool {
    let id = arg.get_value_parser().type_id();
    numeric_type_ids().iter().any(|want| id == *want)
}

/// True when the value parser's type is an unsigned integer.
fn parser_is_unsigned(arg: &clap::Arg) -> bool {
    let id = arg.get_value_parser().type_id();
    unsigned_type_ids().iter().any(|want| id == *want)
}

/// Text a duration flag carries.
/// Parsing accepts every word, so the joined form still reaches the handler.
#[derive(Clone, Debug)]
struct DurationText(String);

impl std::str::FromStr for DurationText {
    type Err = std::convert::Infallible;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Ok(Self(text.to_string()))
    }
}

impl std::ops::Deref for DurationText {
    type Target = str;

    fn deref(&self) -> &str {
        &self.0
    }
}

/// True when the value parser's type is [`DurationText`].
fn parser_is_duration(arg: &clap::Arg) -> bool {
    arg.get_value_parser().type_id() == std::any::TypeId::of::<DurationText>()
}

/// Spellings of the flags whose parser is [`DurationText`].
fn duration_flag_spellings(cmd: &clap::Command) -> Vec<String> {
    spellings_where(cmd, |arg| {
        arg.get_action().takes_values() && parser_is_duration(arg)
    })
}

/// True when clap lists every value the flag accepts.
fn closed_value_set(arg: &clap::Arg) -> bool {
    !arg.get_possible_values().is_empty()
}

/// True when the long name is [`PRIORITY_FLAG`].
fn priority_flag(arg: &clap::Arg) -> bool {
    if let Some(long) = arg.get_long() {
        if format!("--{long}") == PRIORITY_FLAG {
            return true;
        }
    }
    if let Some(aliases) = arg.get_all_aliases() {
        for alias in aliases {
            if format!("--{alias}") == PRIORITY_FLAG {
                return true;
            }
        }
    }
    false
}

/// The five unsigned integer parser ids.
fn unsigned_type_ids() -> [std::any::TypeId; 5] {
    use std::any::TypeId;
    [
        TypeId::of::<u8>(),
        TypeId::of::<u16>(),
        TypeId::of::<u32>(),
        TypeId::of::<u64>(),
        TypeId::of::<usize>(),
    ]
}

fn numeric_type_ids() -> [std::any::TypeId; 12] {
    use std::any::TypeId;
    let unsigned = unsigned_type_ids();
    [
        unsigned[0],
        unsigned[1],
        unsigned[2],
        unsigned[3],
        unsigned[4],
        TypeId::of::<i8>(),
        TypeId::of::<i16>(),
        TypeId::of::<i32>(),
        TypeId::of::<i64>(),
        TypeId::of::<isize>(),
        TypeId::of::<f32>(),
        TypeId::of::<f64>(),
    ]
}

/// Long names, aliases and short names of one flag.
fn arg_spellings(arg: &clap::Arg) -> Vec<String> {
    let mut names = Vec::new();
    if let Some(long) = arg.get_long() {
        names.push(format!("--{long}"));
    }
    if let Some(aliases) = arg.get_all_aliases() {
        for alias in aliases {
            names.push(format!("--{alias}"));
        }
    }
    if let Some(short) = arg.get_short() {
        names.push(format!("-{short}"));
    }
    if let Some(shorts) = arg.get_all_short_aliases() {
        for short in shorts {
            names.push(format!("-{short}"));
        }
    }
    names
}

fn spellings_where(cmd: &clap::Command, keep: impl Fn(&clap::Arg) -> bool) -> Vec<String> {
    let mut names = Vec::new();
    for arg in cmd.get_arguments().filter(|arg| keep(arg)) {
        names.extend(arg_spellings(arg));
    }
    names.sort();
    names.dedup();
    names
}

fn flag_text<'a>(typed: &str, bare: &'a str, flags: &'a [String]) -> &'a str {
    let long = typed.starts_with("--");
    if let Some(flag) = flags
        .iter()
        .find(|flag| flag.trim_start_matches('-') == bare && flag.starts_with("--") == long)
    {
        return flag;
    }
    flags
        .iter()
        .find(|flag| flag.trim_start_matches('-') == bare)
        .map(String::as_str)
        .unwrap_or(bare)
}

fn context_one(err: &clap::Error, kind: clap::error::ContextKind) -> Option<String> {
    let value = err.get(kind)?;
    let text = match value {
        clap::error::ContextValue::String(text) => text.clone(),
        other => other.to_string(),
    };
    let text = text.trim().to_string();
    (!text.is_empty()).then_some(text)
}

fn context_list(err: &clap::Error, kind: clap::error::ContextKind) -> Vec<String> {
    let Some(value) = err.get(kind) else {
        return Vec::new();
    };
    match value {
        clap::error::ContextValue::Strings(list) => list.clone(),
        clap::error::ContextValue::String(text) => vec![text.clone()],
        other => {
            let text = other.to_string();
            if text.is_empty() {
                Vec::new()
            } else {
                vec![text]
            }
        }
    }
}

fn flag_names(options: &[String]) -> Vec<String> {
    options
        .iter()
        .map(|option| option.trim_start_matches('-').to_string())
        .collect()
}

/// How many edits still count as one mistype.
///
/// One letter is every other short flag, so a one-letter flag is not
/// guessed. Two or three letters can miss one. A longer word can be off
/// by two, and a long one by three.
fn max_edits(typed: &str) -> usize {
    match typed.chars().count() {
        0 | 1 => 0,
        2 | 3 => 1,
        4..=7 => 2,
        _ => 3,
    }
}

fn closest<'a>(typed: &str, options: &'a [String]) -> Option<&'a str> {
    let typed = typed.trim();
    if typed.is_empty() {
        return None;
    }
    for option in options {
        let name = option.trim();
        if name.eq_ignore_ascii_case(typed) && name != typed {
            return Some(name);
        }
    }
    let limit = max_edits(typed);
    if limit == 0 {
        return None;
    }
    let folded = typed.to_ascii_lowercase();
    let mut best: Option<(&str, usize)> = None;
    for option in options {
        let name = option.trim();
        if name.is_empty() || name.eq_ignore_ascii_case(typed) {
            continue;
        }
        let distance = edits(&folded, &name.to_ascii_lowercase());
        if distance == 0 || distance > limit {
            continue;
        }
        match best {
            Some((prev, have)) if distance > have || (distance == have && name > prev) => {}
            _ => best = Some((name, distance)),
        }
    }
    best.map(|(name, _)| name)
}

fn edits(left: &str, right: &str) -> usize {
    let a: Vec<char> = left.chars().collect();
    let b: Vec<char> = right.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut next = vec![0; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        next[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != cb);
            next[j + 1] = (prev[j + 1] + 1).min(next[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut next);
    }
    prev[b.len()]
}

/// `--seat` and the name after it belong to
/// this process. The walk passes over every other flag and over the
/// separate value of a flag that takes one.
fn command_words(args: &[String], stop: &str) -> Vec<String> {
    command_words_until(args, Some(stop))
}

fn command_words_rest(args: &[String]) -> Vec<String> {
    command_words_until(args, None)
}

/// A word clap reads as a positional ends the path, even when it is spelled
/// like a subcommand.
///
/// `notes` and `workflow` take a positional issue and define subcommands.
/// After `--`, and after a flag of a command whose arguments conflict with
/// its subcommands (`notes --json`), clap reads a word such as `import`
/// or `define` as the issue. The command path then stops at the parent,
/// so an extra word after that issue is measured against the parent's
/// slots.
///
/// The tree is built on the 8 MiB thread [`words_at`] uses. A test
/// thread's stack is 2 MiB, which is short of that tree.
fn command_words_before_positional_subcommand(args: &[String]) -> Vec<String> {
    let args = args.to_vec();
    std::thread::Builder::new()
        .name("ljos-usage".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(move || command_words_before_positional_subcommand_inner(&args))
        .expect("usage hint thread")
        .join()
        .expect("usage hint")
}

fn command_words_before_positional_subcommand_inner(args: &[String]) -> Vec<String> {
    let mut cmd = Cli::command();
    cmd.build();
    let mut words = Vec::new();
    let mut skip_seat = false;
    let mut skip_value = false;
    let mut separator = false;
    let mut flag_blocks = false;
    for arg in args {
        if skip_seat {
            skip_seat = false;
            continue;
        }
        if skip_value {
            // `--seat`, `--seat=NAME`, and `--in-repo` are removed before
            // clap parses. The hint walks the raw line, so they sit between
            // a value flag and its value. Leave the pending value open.
            let process =
                !separator && (arg == "--seat" || arg.starts_with("--seat=") || arg == "--in-repo");
            if !process {
                skip_value = false;
                if !separator && !arg.starts_with('-') {
                    continue;
                }
            }
        }
        if arg == "--" {
            separator = true;
            continue;
        }
        if !separator && arg == "--seat" {
            skip_seat = true;
            continue;
        }
        if !separator && (arg.starts_with("--seat=") || arg.starts_with('-')) {
            if cmd.is_args_conflicts_with_subcommands_set() && flag_on_command(arg, &cmd) {
                flag_blocks = true;
            }
            if value_flag_takes_separate_word(arg, &cmd) {
                skip_value = true;
            }
            continue;
        }
        let Some(sub) = cmd.find_subcommand(arg).cloned() else {
            break;
        };
        if cmd.get_positionals().next().is_some() && (separator || flag_blocks) {
            break;
        }
        words.push(arg.clone());
        cmd = sub;
        separator = false;
        flag_blocks = false;
    }
    words
}

/// A joined `=value` already carries the value, so the next word is not it.
fn value_flag_takes_separate_word(arg: &str, cmd: &clap::Command) -> bool {
    if arg.contains('=') {
        return false;
    }
    let spelling = if arg.starts_with("--") {
        flag_name(arg)
    } else if arg.len() == 2 && arg.starts_with('-') {
        arg
    } else {
        // A short flag with an attached value, as in `-sNAME`, has no
        // separate value word.
        return false;
    };
    value_flag_spellings(cmd)
        .iter()
        .any(|flag| flag == spelling)
}

fn flag_on_command(arg: &str, cmd: &clap::Command) -> bool {
    let spelling = if arg.starts_with("--") {
        flag_name(arg)
    } else if arg.len() >= 2 {
        &arg[..2]
    } else {
        return false;
    };
    flag_spellings(cmd).iter().any(|flag| flag == spelling)
}

fn command_words_until(args: &[String], stop: Option<&str>) -> Vec<String> {
    let args = args.to_vec();
    let stop = stop.map(str::to_string);
    std::thread::Builder::new()
        .name("ljos-usage".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(move || command_words_until_inner(&args, stop.as_deref()))
        .expect("usage hint thread")
        .join()
        .expect("usage hint")
}

fn command_words_until_inner(args: &[String], stop: Option<&str>) -> Vec<String> {
    let mut cmd = Cli::command();
    cmd.build();
    let mut words = Vec::new();
    let mut skip_seat = false;
    let mut skip_value = false;
    let mut separator = false;
    for arg in args {
        if skip_seat {
            skip_seat = false;
            continue;
        }
        if stop.is_some_and(|stop| arg == stop) {
            break;
        }
        if skip_value {
            let process =
                !separator && (arg == "--seat" || arg.starts_with("--seat=") || arg == "--in-repo");
            if !process {
                skip_value = false;
                if !arg.starts_with('-') {
                    continue;
                }
            }
        }
        if arg == "--" {
            separator = true;
            continue;
        }
        if arg == "--seat" {
            skip_seat = true;
            continue;
        }
        if arg.starts_with("--seat=") || arg.starts_with('-') {
            if !separator && value_flag_takes_separate_word(arg, &cmd) {
                skip_value = true;
            }
            continue;
        }
        if !separator {
            if let Some(sub) = cmd.find_subcommand(arg).cloned() {
                cmd = sub;
            }
        }
        words.push(arg.clone());
    }
    words
}

/// The command with `from` swapped for `to`. Every other word the person
/// typed is kept only when it is a command word or a flag name. A value
/// stays out of the line, since it may be private.
/// A short word with more than one letter is shown as [`flag_word`] shows
/// it, so `-n5` stays `-n<value>` and `-qp` keeps its `p`.
fn rewrite_arg(args: &[String], from: &str, to: &str, here: &UsageWords) -> String {
    let known = &here.at;
    let mut words = vec!["ljos".to_string()];
    let mut replaced = false;
    let mut literal = false;
    for arg in args {
        let same = arg == from || (from.starts_with('-') && flag_name(arg) == from);
        if !replaced && same {
            let value = arg.starts_with('-') && arg.contains('=');
            words.push(shell_word(to) + if value { "=<value>" } else { "" });
            replaced = true;
        } else if literal {
            push_value(&mut words);
        } else if arg == "--" {
            literal = true;
            words.push(arg.clone());
        } else if arg.starts_with('-') {
            let short = (!arg.starts_with("--") && arg.chars().count() > 2)
                .then(|| flag_word(arg, here))
                .flatten();
            words.push(short.map_or_else(
                || {
                    let name = flag_shown(arg);
                    if arg.contains('=') {
                        format!("{name}=<value>")
                    } else {
                        name
                    }
                },
                |(shown, _)| shown,
            ));
        } else if known.contains(arg) || arg == to {
            words.push(shell_word(arg));
        } else {
            push_value(&mut words);
        }
    }
    if !replaced {
        words.push(shell_word(to));
    }
    words.join(" ")
}

fn push_value(words: &mut Vec<String>) {
    if words.last().map(String::as_str) != Some("<value>") {
        words.push("<value>".to_string());
    }
}

/// The line for a `--runner` of `ljos hook` that names no runner.
fn no_runner_line(runner: &str) -> String {
    format!(
        "hook: no runner{}; --runner takes {}",
        quoted_word(runner),
        ljos_cli::runner_hooks::RUNNERS.join(", ")
    )
}

/// The flag without any `=value` or glued short value.
fn flag_name(typed: &str) -> &str {
    let name = typed.split('=').next().unwrap_or(typed);
    if name.starts_with("--") {
        name
    } else if name.starts_with('-') {
        let end = name
            .char_indices()
            .nth(2)
            .map_or(name.len(), |(index, _)| index);
        &name[..end]
    } else {
        name
    }
}

/// A flag name to repeat. The name only, never its value.
/// The body after the dashes is shown when [`shown_word`] takes it.
/// Otherwise the line prints `<flag>`.
fn flag_shown(typed: &str) -> String {
    let name = flag_name(typed);
    let body = name.trim_start_matches('-');
    if shown_word(body).is_some() {
        name.to_string()
    } else {
        "<flag>".to_string()
    }
}

fn shell_word(word: &str) -> String {
    if word.is_empty()
        || word
            .chars()
            .any(|ch| ch.is_whitespace() || matches!(ch, '"' | '\'' | '`' | '\\'))
    {
        format!("\"{}\"", word.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        word.to_string()
    }
}

/// Print a show lookup failure and exit 1. Any other error stays a fault.
fn show_error(err: anyhow::Error) -> anyhow::Error {
    if ljos_cli::show_memory::is_show_fault(&err) {
        ljos_cli::say!("{err}");
        std::process::exit(1);
    }
    ticket_error(err)
}

/// The held issue, as the parent `ljos file` uses.
struct FileHold {
    held: Option<String>,
    /// A hold the tracker does not have. It was cleared.
    dropped: Option<String>,
    /// A hold recorded for another tracker. It is kept for that tracker.
    other_tracker: Option<String>,
}

/// The hold, resolved before any line says a ticket was filed. A hold the
/// tracker does not have is cleared, and an alias becomes the id on disk,
/// so the parent vissue is asked for exists. `skip` is a parent the seat
/// chose, or `--top`.
fn file_hold(skip: bool) -> Result<FileHold> {
    let mut hold = FileHold {
        held: if skip { None } else { ljos_cli::held_issue() },
        dropped: None,
        other_tracker: None,
    };
    if let Some(id) = hold.held.clone() {
        if ljos_cli::hold_names_other_tracker(&id) {
            hold.held = None;
            hold.other_tracker = Some(id);
        }
    }
    if let Some(id) = hold.held.clone() {
        match ljos_cli::resolve_held_parent(&id)? {
            Some(canonical) => hold.held = Some(canonical),
            None => {
                ljos_cli::clear_hold_for(&id);
                hold.held = None;
                hold.dropped = Some(id);
            }
        }
    }
    Ok(hold)
}

/// Print a ticket lookup failure and exit 1.
fn stop_ticket(id: &str) {
    if let Some(line) = ljos_cli::ticket_refusal(id) {
        ljos_cli::say!("{line}");
        std::process::exit(1);
    }
}

fn stop_ticket_node(id: &str) {
    let trimmed = id.trim();
    let is_claim_graph = trimmed.len() == 32 && trimmed.bytes().all(|b| b.is_ascii_hexdigit());
    if !trimmed.is_empty() && !is_claim_graph {
        stop_ticket(trimmed);
    }
}

fn ticket_error(err: anyhow::Error) -> anyhow::Error {
    if ljos_cli::is_ticket_fault(&err) {
        ljos_cli::say!("{err}");
        std::process::exit(1);
    }
    err
}

/// Where a `ljos note` line goes, and whether the issue was inferred.
///
/// A default mint is the issue. Any other vissue id is the issue when
/// this seat holds nothing, so `ljos note demo-n hello` still reaches the
/// tracker without asking vissue who holds what. While a hold record is
/// present, a word that is not a default mint is text: `ljos-hud` is not
/// taken for an id. A first word that is not an id at all is text on the
/// issue [`ljos_cli::held_issue`] names. An empty or whitespace first word
/// is a blank id, not a missing one.
fn note_target(words: &[String]) -> Result<(String, String, bool)> {
    let Some((first, rest)) = words.split_first() else {
        bail!("{}", ljos_cli::NO_OPEN_SITTING);
    };
    if first.trim().is_empty() {
        bail!("{}", ljos_cli::EMPTY_TICKET_ID);
    }
    if rest.is_empty() && first.contains('\n') {
        bail!("{}", note_break_line(first));
    }
    if !rest.is_empty() && first.trim().contains(char::is_whitespace) {
        bail!(
            "note: {first:?} is not a ticket id, so nothing was noted; run `ljos note ID TEXT`, or quote the whole note as one argument."
        );
    }
    if minted_issue_id(first) {
        return explicit_note(first, rest);
    }
    // The hold record is a file. Asking vissue whether a claim is open
    // is the wait a note must not do before it knows which issue it has.
    if vissue_id(first) {
        if let Some(issue) = ljos_cli::seat_held_issue() {
            return Ok((issue, words.join(" "), true));
        }
        return explicit_note(first, rest);
    }
    let Some(issue) = ljos_cli::held_issue() else {
        bail!("{}", ljos_cli::NO_OPEN_SITTING);
    };
    Ok((issue, words.join(" "), true))
}

/// Write one long note and its stub, then do what a short note does after
/// it lands: retry a claim the graph did not take, name an assist, and
/// mark the seat's write.
fn note_long(
    req: &ljos_cli::long_note::Request<'_>,
    inferred: bool,
    (verbose, json, quiet): (bool, bool, bool),
) -> Result<()> {
    ljos_cli::refuse_product_init(req.issue)?;
    stop_ticket(req.issue);
    let mut said = ljos_cli::long_note::note_file(req)?;
    warn_other_sitting(req.issue, quiet, inferred, false);
    said.push_str(&ljos_cli::retry_pending_claim(req.issue));
    if let Some(line) = ljos_cli::assist_note_line(req.issue) {
        said.push_str(&line);
    }
    ljos_cli::stamp_note_seat(req.issue);
    ljos_cli::seat_resolve::note_seat_write(&ljos_cli::seat_name());
    ljos_cli::tell_raw!("{}", render_write(&said, git_detail(verbose), json, None));
    Ok(())
}

/// The ticket a long note goes on: the one id given, else the open sitting.
fn long_note_target(words: &[String]) -> Result<(String, bool)> {
    match words {
        [] => ljos_cli::held_issue()
            .map(|issue| (issue, true))
            .ok_or_else(|| anyhow::anyhow!("{}", ljos_cli::NO_OPEN_SITTING)),
        [id] if id.trim().is_empty() => bail!("{}", ljos_cli::EMPTY_TICKET_ID),
        [id] => Ok((id.trim().to_string(), false)),
        _ => bail!("note: with --file the note is the file, so pass only the ticket id"),
    }
}

/// One stderr line when `wrote` is not the open sitting. An inferred id
/// is that sitting. `--quiet` leaves the line off, and does not ask.
/// `finish` names the finished id. `note` says a note was written.
fn warn_other_sitting(wrote: &str, quiet: bool, inferred: bool, finish: bool) {
    if quiet || inferred {
        return;
    }
    let Some(open) = ljos_cli::recorded_sitting() else {
        return;
    };
    if open != wrote {
        let line = if finish {
            ljos_cli::other_finish_line(wrote, &open)
        } else {
            ljos_cli::other_sitting_line(wrote, &open)
        };
        ljos_cli::say!("{line}");
    }
}

/// A `block` line that names no other ticket, names the edge twice, or
/// names a word that is not an id.
///
/// A bare issue names the command that adds the edge and the one that
/// drops it. A blank issue is left for the later empty-id check.
/// Following ids are `--on`.
/// `--on` or `--off` on the same line is the other way to name that edge.
/// A word that is not an id and does not look like one is named as extra.
fn block_usage_line(cmd: &Cmd) -> Option<String> {
    let Cmd::Block {
        issue,
        also,
        on,
        off,
    } = cmd
    else {
        return None;
    };
    if !also.is_empty() && (on.is_some() || off.is_some()) {
        return Some(
            "block: a following id stands in for --on, so drop --on and --off.".to_string(),
        );
    }
    if also.is_empty() && on.is_none() && off.is_none() && !issue.trim().is_empty() {
        let word = block_issue_word(issue);
        return Some(format!(
            "block: name the ticket {word} waits on, so run `ljos block {word} OTHER`, \
             or `ljos block {word} --off OTHER` to drop an edge."
        ));
    }
    // A dash word is not taken as an id, though vissue keeps `--x` as one.
    let word = also
        .iter()
        .find(|word| word.starts_with('-') || !vissue_id(word))?;
    if ticket_like(word) {
        return Some(
            "block: that looks like a ticket id, so run `ljos block ISSUE --on ID`.".to_string(),
        );
    }
    Some(format!(
        "ljos: block got {}, which is not a ticket id, so run `ljos block --help`.",
        extra_word_phrase(word)
    ))
}

/// `ljos sitting TITLE` without `--plan`, when TITLE is not a ticket id.
///
/// The line names `--plan` and a command that files the title. An id
/// vissue will keep is left for the tracker, including an id it does not
/// have.
fn sitting_plan_line(cmd: &Cmd) -> Option<String> {
    let Cmd::Sitting {
        issue: Some(issue),
        plan: None,
        ..
    } = cmd
    else {
        return None;
    };
    let issue = issue.trim();
    if issue.is_empty() || vissue_id(issue) {
        return None;
    }
    Some(
        "ljos: that is not a ticket id, so run `ljos sitting --plan \"<title>\" -- \"measure the files\"`."
            .to_string(),
    )
}

/// An empty or whitespace id on `note` or `finish`.
///
/// This is the id a script captured from `ljos file` when filing timed
/// out. It is not "no id", which means the open sitting.
fn blank_ticket_line(cmd: &Cmd) -> Option<&'static str> {
    let blank = match cmd {
        Cmd::Note { words, .. } => words.first().is_some_and(|word| word.trim().is_empty()),
        Cmd::Finish {
            issue: Some(issue), ..
        } => issue.trim().is_empty(),
        _ => false,
    };
    blank.then_some(ljos_cli::EMPTY_TICKET_ID)
}

/// An empty `send` or `reply` text is a usage error, as an empty note is:
/// print the command to run and exit [`USAGE_STATUS`]. `run` is that command
/// without `ljos` and the text.
fn exit_on_empty_text(verb: &str, run: &str, text: &str) {
    if text.trim().is_empty() {
        ljos_cli::say!("{}", empty_text_line(verb, run));
        std::process::exit(USAGE_STATUS);
    }
}

/// For `ljos file -t WORD`: a known type is put in the spelling it is filed
/// under, and a word that is neither built in nor in use on the tracker gets
/// the refusal line. `None` when this command is not `file`, the type is
/// absent or known, or `ljos-mcp` checked it already (`--type-checked`).
/// A checked type is still filed in lowercase, since the flag can be typed.
fn settle_file_type(cmd: &mut Cmd, types: &mut ljos_cli::file_type::Settler) -> Option<String> {
    let Cmd::File {
        kind: Some(kind),
        type_checked,
        ..
    } = cmd
    else {
        return None;
    };
    if *type_checked {
        *kind = kind.trim().to_lowercase();
        return None;
    }
    match types.settle(kind) {
        Ok(spelling) => {
            *kind = spelling;
            None
        }
        Err(refusal) => Some(refusal.cli_line()),
    }
}

/// Settle every `--from` row type before the seat notice or any write.
///
/// A known type is replaced by the spelling it is filed under. Any other
/// type prints the row line and exits [`USAGE_STATUS`].
fn settle_from_rows(
    rows: &mut [ljos_cli::bulk_file::Row],
    types: &mut ljos_cli::file_type::Settler,
) {
    for row in rows.iter_mut() {
        let Some(kind) = row.kind.as_mut() else {
            continue;
        };
        match types.settle(kind) {
            Ok(spelling) => *kind = spelling,
            Err(refusal) => {
                ljos_cli::say!("{}", refusal.row_line(row.line));
                std::process::exit(USAGE_STATUS);
            }
        }
    }
}

fn explicit_note(id: &str, rest: &[String]) -> Result<(String, String, bool)> {
    // clap took the `--` that opened the text. A `--` after it is text.
    let text = rest.join(" ");
    if text.trim().is_empty() {
        // A usage error, as an empty `remember`, `prefer` or `search` is.
        let shown = note_id(id);
        ljos_cli::say!("note: the text is empty, so run `ljos note {shown} \"TEXT\"`.");
        std::process::exit(USAGE_STATUS);
    }
    Ok((id.to_string(), text, false))
}

/// Whether `word` is an id `vissue create` mints by default.
///
/// In the vissue release that `.github/sibling-pin` names, `generate_id` in
/// `crates/vissue-core/src/store.rs` builds `{project}-` plus `id_length`
/// characters from `0123456789abcdefghijklmnopqrstuvwxyz`, and
/// `IssuesSection` in `config.rs` defaults `id_length` to 4. A shorter
/// hyphenated word such as `ljos-hud` is not that shape.
fn minted_issue_id(word: &str) -> bool {
    let Some((project, suffix)) = vissue_id_parts(word) else {
        return false;
    };
    // Default `IssuesSection.id_length` at the pinned vissue commit, not a
    // length chosen to fit one fixture. `generate_id` clamps a configured
    // length to at least 2, and the unset value is 4.
    const MINTED_SUFFIX_LEN: usize = 4;
    !project.is_empty() && suffix.len() == MINTED_SUFFIX_LEN
}

/// Whether `word` is an id vissue will keep.
///
/// `is_vissue_id` in `crates/vissue-core/src/org.rs` at the same pinned
/// commit, and `validate_explicit_id` in `ops.rs`: `{project}-` plus one
/// or more `0-9a-z`. `ljos note demo-n hello` is this form. It is shorter
/// than the default mint, and it is still the issue when nothing is held.
fn vissue_id(word: &str) -> bool {
    vissue_id_parts(word).is_some()
}

fn ticket_like(word: &str) -> bool {
    let Some((project, suffix)) = word.trim().split_once('-') else {
        return false;
    };
    !project.trim().is_empty()
        && !suffix.trim().is_empty()
        && project.chars().all(|c| c.is_ascii_alphanumeric())
        && suffix
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn vissue_id_parts(word: &str) -> Option<(&str, &str)> {
    let (project, suffix) = word.rsplit_once('-')?;
    (!project.is_empty()
        && !suffix.is_empty()
        && suffix
            .bytes()
            .all(|b| b.is_ascii_digit() || b.is_ascii_lowercase()))
    .then_some((project, suffix))
}

fn looks_like_ticket_id(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
        return false;
    }
    // A claim-graph node is 32 hex, the same form `ljos release` accepts.
    if trimmed.len() == 32 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        return true;
    }
    if let Some((project, suffix)) = vissue_id_parts(trimmed) {
        return project.split('/').all(|seg| {
            !seg.is_empty()
                && seg
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
        }) && !suffix.is_empty();
    }
    ticket_like(trimmed)
}

/// A node named on the command line. A blank one is an error at once,
/// not the next ready node: only an omitted id claims next.
fn named_node(raw: &str) -> Result<String, String> {
    let node = raw.trim();
    if node.is_empty() {
        return Err(ljos_cli::EMPTY_CLAIM_ID.to_string());
    }
    Ok(node.to_string())
}

/// The write acknowledgement: the plain sentence for a person at a
/// terminal, the tab-separated row for a pipe.
/// Color on a terminal, unless `NO_COLOR` is set. A pipe stays plain.
fn human_color() -> bool {
    ljos_cli::scan::color_allowed(ljos_cli::output::stdout_is_terminal())
}

/// The width of a page printed to stdout. `--json` carries the page in a
/// JSON string, which is laid out at [`Width::FIXED`].
fn page_width(json: bool) -> Width {
    if json {
        Width::FIXED
    } else {
        Width::stdout()
    }
}

/// `--verbose`, or `LJOS_DEBUG`, prints the tracker and sync lines.
fn git_detail(verbose: bool) -> bool {
    verbose || ljos_cli::fault_detail()
}

/// The lines a write shows. `--json` is one object whose `text` is that
/// view and whose `tracker_git` and `sync` fields keep every original line.
fn render_write(full: &str, detail: bool, json: bool, id: Option<&str>) -> String {
    if json {
        let text = if detail {
            full.to_string()
        } else {
            ljos_cli::without_routine_git(full)
        };
        ljos_cli::format_rendered_json(&text, full, id)
    } else if detail {
        full.to_string()
    } else {
        ljos_cli::without_routine_git(full)
    }
}

/// [`render_write`] for a note. A pin mismatch adds `unsigned` and `signing`
/// to the JSON object. The text form already carries the sentence.
fn render_note_write(
    full: &str,
    detail: bool,
    json: bool,
    mismatch: Option<&ljos_cli::ballot_sig::SigningMismatch>,
) -> String {
    let rendered = render_write(full, detail, json, None);
    match (json, mismatch) {
        (true, Some(mismatch)) => ljos_cli::ballot_sig::attach_signing_json(&rendered, mismatch),
        _ => rendered,
    }
}

/// The id `ljos search` prints, and the text that was stored.
fn stored_claim(body: &serde_json::Value, fallback: &str) -> (String, String) {
    let id = body["id"].as_str().unwrap_or("");
    let mut short: String = id.chars().take(8).collect();
    if short.is_empty() {
        short = "?".to_string();
    }
    let text = body["text"]
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .unwrap_or(fallback.trim());
    (short, text.to_string())
}

/// Stdout when one remember stored several claims. The first line says it
/// was split. Each claim then names its id and its text, so the first
/// sentence is not dropped from the page.
fn split_claims_page(n: usize, rows: &[(String, String)]) -> String {
    let mut out = ljos_cli::remember_split_line(n);
    out.push('\n');
    for (id, text) in rows {
        out.push_str("id ");
        out.push_str(id);
        out.push('\n');
        out.push_str(text);
        out.push('\n');
    }
    out
}

fn write_ack(body: &serde_json::Value, verbose: bool) -> String {
    // The pack keeps a person's hard sentence and says why it would have
    // refused it; that goes to stderr, so the one line a script reads
    // stays one line. A sentence past 29 words is printed only with
    // `--verbose`.
    if let Some(note) = ljos_cli::prose_warning_shown(body, verbose) {
        ljos_cli::say!("{note}");
    }
    // A pipe prints the same lines as a terminal. `--json` is the stored row.
    ljos_cli::format_write_ack_plain(body, &ljos_cli::local_when)
}

/// The hook's note `ctx` with `line` in front of it.
fn ahead_of(ctx: &str, line: &str) -> String {
    if ctx.is_empty() {
        line.to_string()
    } else {
        format!("{line}\n{ctx}")
    }
}

/// Print a relay fault in the runner's field names, an allow with a
/// note, and exit 0.
fn exit_relay_fault(runner: &str, event: &str, what: &str) -> ! {
    ljos_cli::say!("ljos: the guard could not judge ({what}); the call is allowed");
    let (out, err) = ljos_cli::runner_hooks::relay_fault_answer(runner, event, what);
    ljos_cli::emit_raw!("{out}");
    ljos_cli::say_raw!("{err}");
    let _ = ljos_cli::output::flush_stdout();
    std::process::exit(0);
}

fn main() {
    let argv: Vec<std::ffi::OsString> = std::env::args_os().collect();
    ljos_cli::output::set_output_kind(output_kind(&argv));
    ljos_cli::output::install_panic_hook();
    let _ = ljos_cli::raise_open_file_limit();
    ljos_cli::hook_trace::start();
    // A dash `--seat` value names no seat, so it stops the run before `hookd`,
    // the tool server or any command reads the line.
    if let Some(line) = dash_seat_line(&argv) {
        ljos_cli::say!("{line}");
        std::process::exit(USAGE_STATUS);
    }
    // Both run before the seat's environment, the tracker or the pack is
    // read: the server stays small, and a hook call waits its turn before
    // it costs anything.
    if std::env::args_os().nth(1).is_some_and(|a| a == "hookd") {
        std::process::exit(ljos_cli::hookd::serve());
    }
    if idle_git_hook(&argv) {
        return;
    }
    ljos_cli::hookd::admit();
    let ran = run_command();
    if let Err(e) = &ran {
        if e.to_string().contains(ljos_cli::MEMORY_STARTING_LINE) {
            ljos_cli::say!("{}", ljos_cli::MEMORY_STARTING_LINE);
            std::process::exit(1);
        }
        let args: Vec<String> = std::env::args().skip(1).collect();
        ljos_cli::memory_port::record_memory_error(&args, &format!("{e:#}"));
        if let Some(label) = ljos_cli::policy_label::as_policy(e) {
            if label.label == "close-unverified" {
                ljos_cli::say!("{}", label.detail);
            } else {
                ljos_cli::emit!("label {}: {}", label.label, label.detail);
            }
            // A seat that was not resolved, a roster file that does not
            // read, and an unseen mail recipient, are failed commands. 2
            // is the status a bad invocation already uses, so a script
            // that checks the status sees the failure. Every workflow
            // warning, a passed round and a Hold included, wrote nothing
            // and exits 1. The `ballots-unread` label, a decision `--close`
            // whose ballot read timed out, wrote nothing and exits 1. Other
            // labels are notes and still exit 0.
            if matches!(
                label.label,
                "seat-unresolved" | "seat-unlisted" | "recipient-unseen"
            ) || (label.label == "reopen-warning"
                && label.detail.contains("name different seats"))
            {
                std::process::exit(USAGE_STATUS);
            }
            if label.label == "workflow-warning" || label.label == "ballots-unread" {
                std::process::exit(1);
            }
            return;
        }
        if ljos_cli::is_read_shed(e) || ljos_cli::is_deadline_miss(e) {
            // A hook must not fail the runner. A read that was shed, or a
            // request the writer dropped because its deadline passed, is
            // one line and is not exit 75.
            let hook_cmd = std::env::args_os().nth(1).is_some_and(|arg| arg == "hook");
            if hook_cmd {
                std::process::exit(0);
            }
            ljos_cli::say!(
                "{}",
                ljos_cli::shed_queue_line(&ljos_cli::pack_fault_line(e))
            );
            std::process::exit(1);
        }
        if ljos_cli::is_pack_busy(e) || ljos_cli::is_write_shed(e) {
            // `ljos hook` answers the runner and must not fail it: a
            // silent pack is not a refused command. Every other command,
            // including remember with `LJOS_IN_HOOK` still set, exits 75
            // so a script can see the pack did not take the write.
            let hook_cmd = std::env::args_os().nth(1).is_some_and(|arg| arg == "hook");
            if hook_cmd {
                std::process::exit(0);
            }
            let line = if ljos_cli::is_write_shed(e) {
                ljos_cli::shed_queue_line(&ljos_cli::pack_fault_line(e))
            } else if let Some(line) = ljos_cli::busy_queue_line() {
                line
            } else {
                ljos_cli::PACK_BUSY_LINE.to_string()
            };
            ljos_cli::say!("{line}");
            std::process::exit(ljos_cli::PACK_BUSY_EXIT);
        }
        if let Some(line) = ljos_cli::plain_server_fault(e) {
            ljos_cli::say_fault(&line);
            std::process::exit(
                if ljos_cli::writer_retries(&line) || ljos_cli::quiet_mail_retries(e) {
                    ljos_cli::PACK_BUSY_EXIT
                } else {
                    1
                },
            );
        }
        // A gate whose hook fails answers allow in the runner's JSON with
        // the note that says why, and exits 0: a broken ljos blocks nothing.
        ljos_cli::answer_failed_gate(&format!("{e:#}"));
        let line = ljos_cli::user_fault_line(e);
        ljos_cli::say!("{line}");
        // A stall on `ljos finish` prints `FINISH_TIMEOUT_NEXT_CLI`
        // on the line after the stall line. A refusal that says
        // `Nothing was written` has nothing to check on the ticket.
        if ljos_cli::call_deadline::finish_timeout_next(e) {
            ljos_cli::say!("{}", ljos_cli::FINISH_TIMEOUT_NEXT_CLI);
        }
        if ljos_cli::fault_detail() {
            let detail = ljos_cli::deduped_chain(e);
            if ljos_cli::fault_detail_worth_showing(&detail, &line) {
                ljos_cli::say!("{detail}");
            }
        }
        std::process::exit(ljos_cli::user_fault_exit(e, &line));
    }
}

/// Writes a deed's bytes to stdout as they are.
#[allow(
    clippy::disallowed_methods,
    reason = "writes the deed bytes to stdout as they are"
)]
fn write_deed_bytes(bytes: &[u8]) -> Result<()> {
    std::io::Write::write_all(&mut std::io::stdout(), bytes)?;
    Ok(())
}

/// What ljos is. The same words as the command's about line.
const ABOUT_LINE: &str = "Memory, a work tracker and a command guard for coding runners";

/// The command reference a bare `ljos` names.
const DOCS_URL: &str = "https://leidarljos.github.io/ljos/reference-commands.html";

/// The first commands, in the order the getting-started page runs them.
const FIRST_COMMANDS: &[(&str, &str)] = &[
    (ljos_cli::RELEASE_INSTALL_COMMAND, "install ljos"),
    ("ljos doctor", "check that ljos is ready"),
    ("ljos remember TEXT", "store one lesson"),
    ("ljos search QUERY", "find what is stored"),
];

fn installed_ljos() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let path = std::fs::canonicalize(&exe).unwrap_or(exe);
    !ljos_cli::exe_from_cargo_build(&path)
}

/// What `ljos` with no arguments prints.
///
/// One line for what ljos is, the seat a read would use and where that
/// came from, the first commands, and where the docs are. Load the env
/// file and prepare a read before calling this, so the seat line is the
/// one [`ljos_cli::doctor_seat_source`] prints. A read that matched no
/// seat says that in plain words, not the doctor's rule phrase.
fn opening_screen() -> String {
    let seat = seat_screen_line(&ljos_cli::doctor_seat_source().state);
    let commands_src: Vec<(&str, &str)> = FIRST_COMMANDS
        .iter()
        .copied()
        .filter(|(cmd, _)| *cmd != ljos_cli::RELEASE_INSTALL_COMMAND || !installed_ljos())
        .collect();
    let width = commands_src
        .iter()
        .map(|(cmd, _)| cmd.len())
        .max()
        .unwrap_or(0);
    let mut commands = String::new();
    for (cmd, about) in commands_src {
        let pad = width + 2 - cmd.len();
        commands.push_str("  ");
        commands.push_str(cmd);
        commands.push_str(&" ".repeat(pad));
        commands.push_str(about);
        commands.push('\n');
    }
    format!("{ABOUT_LINE}.\n\n{seat}\n\n{commands}\nThe docs are at {DOCS_URL}.\n")
}

/// The seat line on the bare screen.
///
/// A named seat keeps the doctor's `named by` phrase. A read that matched
/// no seat says which seat it uses and why, and names the next command.
fn seat_screen_line(state: &str) -> String {
    if state.starts_with("no seat rule matched; reading every seat")
        || state.starts_with("no seat is set; reads use every seat")
    {
        return "No seat is set. Reads use every seat, so run `export LJOS_SEAT=NAME`.".to_string();
    }
    if let Some((name, source)) = state.split_once(" named by ") {
        if !name.is_empty() && !name.contains(' ') && !source.is_empty() {
            return format!("This seat is {name}, named by {source}.");
        }
    }
    if state.ends_with('.') {
        state.to_string()
    } else {
        format!("{state}.")
    }
}

/// The kind of this run's output, decided from the command-line arguments
/// before anything can dispatch or write. Help is human output even for
/// `hook` and `mcp`.
fn output_kind(args: &[std::ffi::OsString]) -> ljos_cli::output::Kind {
    let mut command = None;
    let mut machine_flag = false;
    let mut help = false;
    let mut index = 1;
    while index < args.len() {
        let arg = args[index].to_string_lossy();
        if arg == "--" {
            break;
        }
        if arg == "--seat" {
            index += 2;
            continue;
        }
        if arg.starts_with("--seat=") {
            index += 1;
            continue;
        }
        if command.is_none() && !arg.starts_with('-') {
            command = Some(arg.to_string());
        }
        help |= arg == "--help" || arg == "-h";
        machine_flag |= arg == "--json"
            || matches!(arg.as_ref(), "--porcelain" | "-q" | "--quiet" | "--id-only")
            || arg == "--out=-"
            || (arg == "--out"
                && args
                    .get(index + 1)
                    .is_some_and(|value| value.as_os_str() == "-"));
        index += 1;
    }
    let machine_command = match command.as_deref() {
        Some("hookd") => true,
        Some("hook" | "mcp") => !help,
        _ => false,
    };
    if machine_flag || machine_command {
        ljos_cli::output::Kind::Machine
    } else {
        ljos_cli::output::Kind::Prose
    }
}

/// True when the only argument is the help flag. A subcommand's own
/// `--help`, and `ljos help`, are left for clap.
fn root_help_only() -> bool {
    let mut args = std::env::args_os().skip(1);
    let Some(first) = args.next() else {
        return false;
    };
    (first == "--help" || first == "-h") && args.next().is_none()
}

/// `ljos help`, and `ljos help --all`. A named command prints that
/// command's own help, hidden or not. A word that is not a command
/// names the closest one and exits 2.
fn show_help(all: bool, topic: &[String]) -> Result<()> {
    let mut cmd = Cli::command();
    cmd.build();
    if topic.is_empty() {
        ljos_cli::tell_raw!("{}", help_groups::render(&cmd, all));
        return Ok(());
    }
    let mut current = &cmd;
    for (i, name) in topic.iter().enumerate() {
        if let Some(sub) = current.find_subcommand(name) {
            current = sub;
            continue;
        }
        if let Some(line) = listing_sentence(name).filter(|_| current.get_name() == "ljos") {
            ljos_cli::say!("{line}");
            std::process::exit(USAGE_STATUS);
        }
        if current.get_name() == "ljos" && lessons_topic(name) {
            ljos_cli::say!("{}", lessons_sentence(name));
            std::process::exit(USAGE_STATUS);
        }
        let verb: Vec<String> = topic[..i].to_vec();
        if let Some(line) = ticket_id_sentence(name, &verb, ticket_form(current).as_ref()) {
            ljos_cli::say!("{line}");
            std::process::exit(USAGE_STATUS);
        }
        let names = child_names(current);
        let picked = if current.get_name() == "ljos" {
            root_synonym(name).map(str::to_string)
        } else {
            None
        };
        let picked = picked.or_else(|| pick_verb(name, &names));
        let line = match picked {
            Some(real) => {
                let mut fixed: Vec<&str> = topic[..i].iter().map(String::as_str).collect();
                fixed.push(&real);
                let word = spaced_word(name);
                format!(
                    "ljos: no command{word}, and the closest is {real}, so run `ljos help {}`.",
                    fixed.join(" ")
                )
            }
            None => "ljos: that is not a command, so run `ljos help`.".to_string(),
        };
        ljos_cli::say!("{line}");
        std::process::exit(USAGE_STATUS);
    }
    ljos_cli::tell_raw!("{}", current.clone().render_help());
    ljos_cli::tell!();
    Ok(())
}

/// Whether the arguments are `git-hook NAME` for a name ljos does nothing for.
fn idle_git_hook(argv: &[std::ffi::OsString]) -> bool {
    argv.get(1).is_some_and(|arg| arg == "git-hook")
        && argv
            .get(2)
            .and_then(|name| name.to_str())
            .is_some_and(ljos_cli::git_hooks::idle)
}

/// A queued lesson may go out on this command. Reads, dry runs, onboard,
/// offboard, uninstall and doctor do not create the queue or its lock,
/// and they do not rewrite a queue that is already there.
fn queued_lesson_may_go(cmd: &Cmd) -> bool {
    // A git hook runs inside someone's commit or push. It does not spend
    // their time sending the queue, nor print what the queue still holds.
    if let Cmd::GitHook { .. } = cmd {
        return false;
    }
    // A search of long notes reads the local note index, not the pack.
    if let Cmd::Search { long: true, .. } = cmd {
        return false;
    }
    // A search with no query and no filters exits as usage. Keep that one
    // line clean and skip queue drain noise.
    if let Cmd::Search {
        query,
        source_machine,
        source_seat,
        import_id,
        ..
    } = cmd
    {
        if join(query).trim().is_empty()
            && source_machine.is_none()
            && source_seat.is_none()
            && import_id.is_none()
        {
            return false;
        }
    }
    // A read-only proposal list must not drain the note queue. That drain
    // takes the queue lock and waits on the writer.
    if let Cmd::Proposals {
        cmd: None,
        settle: false,
        ..
    } = cmd
    {
        return false;
    }
    // A stale release writes only after it has found a claim to hand
    // back. The check is a tracker read. An empty list does not open
    // the pack, so the lesson queue stays where it is.
    if let Cmd::Release { stale: true, .. } = cmd {
        return false;
    }
    // An unchanged import, integrate, export or mesh pull must not wait
    // on a lesson queued for a busy pack. The queue still drains on the
    // next search, remember or session start.
    if matches!(
        cmd,
        Cmd::Memory { .. }
            | Cmd::Export { .. }
            | Cmd::Handbook { .. }
            | Cmd::Mesh {
                cmd: MeshCmd::Pull { .. },
            }
    ) {
        return false;
    }
    !matches!(
        cmd,
        Cmd::Remember { .. }
            | Cmd::Note { .. }
            | Cmd::Notes { .. }
            | Cmd::File { .. }
            | Cmd::Parent { .. }
            | Cmd::Sitting { .. }
            | Cmd::Finish { .. }
            | Cmd::Hook(_)
            | Cmd::Help { .. }
            | Cmd::Mcp { .. }
            | Cmd::Completions { .. }
            | Cmd::Doctor { .. }
            | Cmd::Seat { .. }
            | Cmd::Ready(_)
            | Cmd::List(_)
            | Cmd::Audit { .. }
            | Cmd::Flow { .. }
            | Cmd::Schedule { .. }
            | Cmd::Tracker { .. }
            | Cmd::Init { .. }
            | Cmd::Seal { .. }
            | Cmd::Unseal { .. }
            | Cmd::Secret { .. }
            | Cmd::Record { .. }
            | Cmd::Onboard { .. }
            | Cmd::Offboard { .. }
            | Cmd::Uninstall { .. }
            | Cmd::Sync { dry_run: true, .. }
            | Cmd::Panel { dry_run: true, .. }
            | Cmd::Agents { dry_run: true, .. }
            | Cmd::BumpPlan { dry_run: true, .. }
            | Cmd::Memory {
                cmd: MemoryCmd::Integrate { dry_run: true, .. },
            }
    )
}

/// Arguments for `ljos-mcp` when this process is `ljos mcp` and should
/// serve. `None` for every other command, and for `ljos mcp --help`, which
/// keeps the command page.
fn mcp_serve_args() -> Option<Vec<std::ffi::OsString>> {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let mut index = 0;
    while index < args.len() {
        let word = args[index].to_string_lossy();
        if word == "--" {
            return None;
        }
        if word == "--seat" {
            index += 2;
            continue;
        }
        if let Some(value) = word.strip_prefix("--seat=") {
            if value.is_empty() {
                return None;
            }
            index += 1;
            continue;
        }
        if word.starts_with('-') {
            return None;
        }
        break;
    }
    match args.get(index) {
        Some(arg) if arg == "mcp" => {}
        _ => return None,
    }
    let rest = &args[index + 1..];
    if rest.iter().any(|arg| arg == "--help" || arg == "-h") {
        return None;
    }
    Some(rest.to_vec())
}

/// Pull `--seat NAME` off the command line. It names this process, and
/// it wins over `LJOS_SEAT`. `log`, `memories` and `proposals` keep a
/// `--seat` that comes after the command, because there it filters.
/// The command is the first word that is not a flag or the name after
/// `--seat`, so `ljos --seat ada log --seat bob` keeps `--seat bob`.
/// Flags end at `--`, so a `--seat` after it stays.
fn take_seat_flag(args: &[std::ffi::OsString]) -> (Option<String>, Vec<std::ffi::OsString>) {
    let mut command_at = None;
    let mut seat_name = false;
    for (index, arg) in args.iter().enumerate().skip(1) {
        if seat_name {
            seat_name = false;
        } else if arg == "--seat" {
            seat_name = true;
        } else if !arg.to_string_lossy().starts_with('-') {
            command_at = Some(index);
            break;
        }
    }
    let command = command_at
        .and_then(|index| args.get(index))
        .map(|arg| arg.to_string_lossy().into_owned());
    // These commands already use `--seat` for their own argument, after the command name.
    let keep_later = matches!(
        command.as_deref(),
        Some("log" | "memories" | "proposals" | "mesh")
    );
    let mut seat = None;
    let mut kept = Vec::with_capacity(args.len());
    if let Some(first) = args.first() {
        kept.push(first.clone());
    }
    let mut index = 1;
    while index < args.len() {
        let arg = args[index].to_string_lossy();
        if arg == "--" {
            kept.extend_from_slice(&args[index..]);
            break;
        }
        let after = command_at.is_some_and(|at| index > at);
        let steal = !(keep_later && after) && (arg == "--seat" || arg.starts_with("--seat="));
        if steal {
            if let Some(value) = arg.strip_prefix("--seat=") {
                seat = Some(value.to_string());
            } else if let Some(value) = args.get(index + 1) {
                seat = Some(value.to_string_lossy().into_owned());
                index += 1;
            } else {
                seat = Some(String::new());
            }
            index += 1;
            continue;
        }
        kept.push(args[index].clone());
        index += 1;
    }
    (seat, kept)
}

/// The line for a `--seat` whose value starts with a dash, or `None` for a
/// seat name.
///
/// A flag or a `--` after `--seat` is not a seat name.
/// Taking it would drop that word from the command and set a seat no one
/// meant.
/// The value is repeated only when it is short and plain, as a flag is.
fn seat_value_line(value: &str) -> Option<String> {
    if value.is_empty() {
        return Some("ljos: --seat needs a value".to_string());
    }
    if !value.starts_with('-') {
        return None;
    }
    let plain = value.len() <= 24
        && value
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || letter == '-');
    let shown = if plain { value } else { "a word" };
    Some(format!(
        "ljos: --seat got {shown}, which starts with a dash, so put a seat name right after --seat."
    ))
}

/// The line for a `--seat` value that starts with a dash on `argv`.
/// `main` reads it before `ljos hookd` and `ljos mcp` start, since neither
/// reads the seat later.
fn dash_seat_line(argv: &[std::ffi::OsString]) -> Option<String> {
    let (seat, _, _) = take_process_flags(argv);
    seat.as_deref().and_then(seat_value_line)
}

/// Take `--seat NAME` and then `--in-repo` off the command line.
/// `main` parses what this leaves, and the claims scan reads the same.
fn take_process_flags(
    args: &[std::ffi::OsString],
) -> (Option<String>, bool, Vec<std::ffi::OsString>) {
    let (seat, args) = take_seat_flag(args);
    let (in_repo, args) = take_in_repo_flag(&args);
    (seat, in_repo, args)
}

/// The words after the program name as the parser reads them.
/// The flags [`take_process_flags`] takes are already gone.
fn parsed_command_line() -> Vec<String> {
    let raw: Vec<std::ffi::OsString> = std::env::args_os().collect();
    let (_, _, args) = take_process_flags(&raw);
    args.iter()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
}

/// The words after the program name as typed, with `--seat NAME` and
/// `--in-repo` still in them.
fn typed_command_line() -> Vec<String> {
    std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
}

/// Pull `--in-repo` off the command line so any tracker verb can explicitly
/// select the enclosing git repository's `.ljos/tickets` or `.vissue` store.
fn take_in_repo_flag(args: &[std::ffi::OsString]) -> (bool, Vec<std::ffi::OsString>) {
    let mut found = false;
    let mut after_double_dash = false;
    let mut kept = Vec::with_capacity(args.len());
    if let Some(first) = args.first() {
        kept.push(first.clone());
    }
    for arg in args.iter().skip(1) {
        if after_double_dash {
            kept.push(arg.clone());
            continue;
        }
        if arg == "--" {
            after_double_dash = true;
            kept.push(arg.clone());
            continue;
        }
        if arg == "--in-repo" {
            found = true;
            continue;
        }
        kept.push(arg.clone());
    }
    (found, kept)
}

/// Reads look at every seat when none of the rules match. The writes
/// that used to stop, and remember, note and file, use the login name,
/// or a short stable name when that login is missing.
fn seat_kind(cmd: &Cmd) -> ljos_cli::seat_resolve::Kind {
    use ljos_cli::seat_resolve::Kind;
    match cmd {
        Cmd::Search { .. }
        | Cmd::Recall { .. }
        | Cmd::Doctor { .. }
        | Cmd::Audit { .. }
        | Cmd::Flow { .. }
        | Cmd::Schedule { .. }
        | Cmd::Tracker {
            cmd: TrackerCmd::Status { .. } | TrackerCmd::Log { .. } | TrackerCmd::Verify { .. },
        }
        | Cmd::Secret {
            cmd: SecretCmd::List { .. } | SecretCmd::Get { .. } | SecretCmd::Verify { .. },
        }
        | Cmd::Statusline
        | Cmd::Seat { action: None }
        | Cmd::Mesh {
            cmd: MeshCmd::Status,
        } => Kind::Read,
        Cmd::Note { .. }
        | Cmd::File { .. }
        | Cmd::Seal { .. }
        | Cmd::Unseal { .. }
        | Cmd::Secret {
            cmd:
                SecretCmd::Add { .. }
                | SecretCmd::Revoke { .. }
                | SecretCmd::Rekey { .. }
                | SecretCmd::Compact { .. },
        }
        | Cmd::Parent { .. }
        | Cmd::Sitting { .. }
        | Cmd::Claim { .. }
        | Cmd::Slot { .. }
        | Cmd::Finish { .. }
        | Cmd::Release { .. }
        | Cmd::Complete { .. }
        | Cmd::Options { .. }
        | Cmd::Deed { .. }
        | Cmd::Table { .. }
        | Cmd::Notes { cmd: Some(_), .. }
        | Cmd::OpenPanel { .. }
        | Cmd::Seat { action: Some(_) } => Kind::Write,
        Cmd::Workflow {
            action,
            start,
            round,
            ..
        } if workflow_writes(action, start, *round) => Kind::Write,
        _ => Kind::Keep,
    }
}

fn run_hook(hook: HookArgs) -> Result<()> {
    let HookArgs {
        limit,
        budget_tokens,
        event,
        prompt,
        text,
        fail_on_deny,
        runner,
        git_commit,
        git_hook,
        brief_once,
        drain,
        no_wait,
        apply_book,
        finish_session,
        judge_worker,
    } = hook;
    let effective_budget = budget_tokens.or_else(|| {
        std::env::var("LJOS_HOOK_BUDGET")
            .ok()
            .and_then(|raw| raw.trim().parse::<usize>().ok())
            .filter(|&n| n > 0)
    });
    if judge_worker {
        return ljos_cli::run_jev_judge_worker();
    }
    if !brief_once {
        ljos_cli::config_diag::emit();
    }
    if text {
        return prompt_as_text(limit, effective_budget);
    }
    if drain {
        std::process::exit(ljos_cli::book_queue::drain(!no_wait));
    }
    if !apply_book.is_empty() {
        std::process::exit(ljos_cli::book_queue::apply(&apply_book));
    }
    if git_commit {
        let _wall = ljos_cli::arm_hook_wall_budget();
        return ljos_cli::git_hooks::run_git_commit(git_hook.as_deref().unwrap_or("post-commit"));
    }
    if let Some(path) = finish_session {
        return ljos_cli::extract::run_finish_job(&path);
    }
    if brief_once {
        ljos_cli::bookkeep::print_brief_once();
        return Ok(());
    }
    use std::io::Read;
    let bytes = match ljos_cli::hookd::take_stdin() {
        Some(bytes) => bytes,
        None => {
            let mut bytes = Vec::new();
            std::io::stdin().read_to_end(&mut bytes)?;
            bytes
        }
    };
    if !prompt {
        if let Some(code) = ljos_cli::answer_cursor_read_bytes(&bytes) {
            std::process::exit(code);
        }
    }
    let input = match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(err) => {
            // The queue path judges a side event from a lossy copy.
            // Do the same here, so invalid UTF-8 still prints an
            // answer instead of exiting with an empty stdout.
            let raw = err.into_bytes();
            let lossy = String::from_utf8_lossy(&raw);
            if !prompt {
                if let Some(code) = ljos_cli::emit_cursor_side_answer(&lossy, event.as_deref()) {
                    std::process::exit(code);
                }
            }
            // The relay reads stdin before the gate's panic hook is
            // armed. Invalid text used to exit 1 with no output,
            // which nine runners read as an allow.
            if let Some(name) = runner.as_deref() {
                if ljos_cli::runner_hooks::is_runner(name) {
                    exit_relay_fault(name, event.as_deref().unwrap_or(""), "stdin is not utf-8");
                }
            }
            anyhow::bail!("hook: stdin is not utf-8");
        }
    };
    let _wall = ljos_cli::arm_hook_wall_budget();
    let _seat_memo = ljos_cli::HookSeatMemo::enter();
    if let Some(runner) = runner.as_deref() {
        ljos_cli::log_recall("hook", event.as_deref().unwrap_or("-"));
        if !ljos_cli::runner_hooks::is_runner(runner) {
            anyhow::bail!("{}", no_runner_line(runner));
        }
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            ljos_cli::runner_hooks::relay(runner, &input, limit, event.as_deref())
        }));
        match caught {
            Ok(code) => std::process::exit(code),
            Err(_) => exit_relay_fault(runner, event.as_deref().unwrap_or(""), "panicked"),
        }
    }
    let mut call = if prompt {
        ljos_cli::prompt_call(&input)
    } else {
        ljos_cli::hook_call_as(&input, event.as_deref())
    };
    // Arm before bind or the spawn note. Both can take
    // tmux-sock.lock, and a blocking take runs past the cut-off.
    if !prompt {
        ljos_cli::hook_timed("arm_gate", || ljos_cli::arm_gate(&input, event.as_deref()));
    }
    let before_bind = (
        ljos_cli::call_cursor_conversation(),
        std::env::var_os("LJOS_HARNESS_SESSION"),
        std::env::var_os("LJOS_SESSION_ID"),
    );
    ljos_cli::bind_hook_call(&input, &mut call);
    ljos_cli::ballot_sig::export_hook_session(call.session.as_deref());
    let after_bind = (
        ljos_cli::call_cursor_conversation(),
        std::env::var_os("LJOS_HARNESS_SESSION"),
        std::env::var_os("LJOS_SESSION_ID"),
    );
    if after_bind != before_bind {
        ljos_cli::HookSeatMemo::invalidate();
    }
    ljos_cli::log_recall("hook", event.as_deref().unwrap_or("-"));
    if ljos_cli::subagent::note_hook_call(&input, &call.event) {
        // the editor harness blocks a permission hook that prints nothing.
        // A seat tool named mcp__SERVER__ljos_NAME is that hook
        // when SERVER is a key in the seat's MCP config.
        if call.shape.is_cursor() {
            ljos_cli::emit_raw!("{}", ljos_cli::hook_output_ruled(&call, "", None));
        }
        return Ok(());
    }
    // The queue is off, or this process was already inside a hook.
    // Answer before the pack search. The deadline is already armed.
    // The seat env was loaded above. A promoted rule may ask the
    // pack once from inside that answer. The call is recorded
    // first, so a bare seat can still bind the conversation.
    if !prompt {
        if let Some(code) = ljos_cli::emit_cursor_side_answer(&input, event.as_deref()) {
            std::process::exit(code);
        }
    }
    // A runner the seat asked for a judgment hears nothing from the
    // seat, so the judgment cannot open sittings or judge again;
    // the law on its tool calls still holds.
    if std::env::var_os("LJOS_JUDGE").is_some() && call.event != "PreToolUse" {
        ljos_cli::emit_raw!("{}", ljos_cli::hook_output_ruled(&call, "", None));
        return Ok(());
    }
    // A context event (a prompt, a tool result) says what the seat
    // knows, and saying nothing is a correct answer; a runner that
    // cuts the hook off throws the answer away and says it failed.
    // So those events answer inside a deadline, whatever the pack
    // does, and a call a second registration of the same hook makes
    // at the same moment is answered once. A tool gate is exempt
    // from both: its verdict must not be lost to a clock. Exiting
    // at the deadline writes no deny, and the runner then allows
    // the command; a shell hook's deadline, armed above, writes one.
    // The same holds for an event said once, such as a stop or the
    // end of a session: its twin is answered with nothing.
    if ljos_cli::hook_twin(&call, &input) {
        return Ok(());
    }
    if matches!(call.event.as_str(), "UserPromptSubmit" | "PostToolUse")
        && ljos_cli::hook_already_running(&call, &input)
    {
        if ljos_cli::replays_its_copy(&call) {
            let wait = std::time::Duration::from_millis(ljos_cli::HOOK_DEADLINE_MS);
            if let Some(answer) = ljos_cli::replay_hook_answer(&call, &input, wait) {
                ljos_cli::emit_raw!("{answer}");
            }
        }
        return Ok(());
    }
    // A hook answers within the runner's timeout: lookups that walk
    // the whole tracker are skipped from here on.
    // SAFETY: single-threaded here, before spawning the deadline thread.
    unsafe { std::env::set_var("LJOS_IN_HOOK", "1") };
    if matches!(
        call.event.as_str(),
        "UserPromptSubmit" | "PostToolUse" | "PostToolUseFailure"
    ) {
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(ljos_cli::HOOK_DEADLINE_MS));
            // Taking the lock waits out an answer being written.
            #[allow(
                clippy::disallowed_methods,
                reason = "takes the stdout lock to wait out a hook answer; writes nothing"
            )]
            let _held = std::io::stdout().lock();
            std::process::exit(0);
        });
    }
    let _pack_clock = ljos_cli::arm_hook_pack();
    let _side_bound = ljos_cli::arm_side_bound(&call);
    let (subagent, stop_active, agent) = ljos_cli::hook_subagent(&input);
    ljos_cli::hook_trace(&input, &call, subagent.as_deref());
    // A subagent about to stop is held once while its parent holds
    // an issue, so its result reaches the issue as a ballot or a
    // lesson instead of ending in the parent's context.
    if call.event == "SubagentStop" {
        let kind = subagent.as_deref().unwrap_or("subagent");
        let key = format!("subagent-gate:{agent}");
        let seen = ljos_cli::seen_ids(call.session.as_deref());
        if !seen.contains(&key) {
            let issue = ljos_cli::held_issue();
            let decision = issue.as_deref().is_some_and(|i| {
                ljos_cli::tracker_show_json(i).is_ok_and(|v| ljos_cli::is_decision(&v))
            });
            if let Some(reason) =
                ljos_cli::subagent_stop_reason(kind, issue.as_deref(), decision, stop_active)
            {
                ljos_cli::emit!("{}", ljos_cli::block_output(call.shape, &reason));
                let _ = ljos_cli::output::flush_stdout();
                ljos_cli::mark_seen(call.session.as_deref(), &[key]);
                return Ok(());
            }
        }
        if let Some(reason) = ljos_cli::stop_audit(&input, stop_active) {
            ljos_cli::emit!("{}", ljos_cli::block_output(call.shape, &reason));
        }
        return Ok(());
    }
    // An agent about to end its turn is audited once: a done claim
    // beside a red test run, or asked work put off, holds it for
    // one more round. An agy stop with `fullyIdle` has ended its loop
    // and skips that audit. It finishes no claim: the session finish is
    // the SessionEnd branch below.
    let agy_idle = call.shape == ljos_cli::HookShape::Steps
        && call.event == "Stop"
        && ljos_cli::stop_is_idle(&input);
    if call.event == "Stop" && call.shape != ljos_cli::HookShape::Context && !agy_idle {
        // At a usage limit the stores hear what the conversation
        // knows before the runner cuts it off.
        if let Some(reason) = ljos_cli::limit_stop(&input, call.session.as_deref()) {
            ljos_cli::emit!("{}", ljos_cli::block_output(call.shape, &reason));
            return Ok(());
        }
        if let Some(reason) = ljos_cli::seat_stop_reason(&input, stop_active, subagent.is_some()) {
            ljos_cli::emit!("{}", ljos_cli::block_output(call.shape, &reason));
            return Ok(());
        }
        if let Some(reason) = ljos_cli::stop_audit(&input, stop_active) {
            ljos_cli::emit!("{}", ljos_cli::block_output(call.shape, &reason));
            return Ok(());
        }
        // Interrupt mail that came in during the turn holds the
        // stop once, so a running session reads it before it goes
        // idle. Each letter is receipted once delivered, so the
        // next stop is not held for it again.
        if subagent.is_none() {
            let (mail, ids) = ljos_cli::mail::stop_note();
            if !mail.is_empty() {
                ljos_cli::emit!("{}", ljos_cli::block_output(call.shape, &mail));
                let _ = ljos_cli::output::flush_stdout();
                ljos_cli::mail::ack_delivered(&ids);
                return Ok(());
            }
        }
    }
    // At the end of a session the memories it used fire together,
    // and the transcript is read, in a detached process. This
    // process does not wait on the pack. It waits on the tracker
    // only to commit writes the batch window still holds.
    if call.event == "SessionEnd" {
        let _ = ljos_cli::flush_held_tracker_writes();
        ljos_cli::extract::at_session_end(&input, call.session.as_deref());
        return Ok(());
    }
    // On a tool call the pack's rules give a verdict; on a prompt
    // there is nothing to stop, only something to know. A force
    // push, a seat deny, and an `rm -rf` are judged in this
    // process first, so a slow pack or a slow guard is not what
    // the runner waits on.
    let on_tool = call.event == "PreToolUse" || call.event == "argv";
    if on_tool {
        let _ = ljos_cli::take_guard_note();
    }
    // The tool shell does not exist yet. Record the session, cgroup
    // and this hook's start time while the runner that spawned the
    // guard is still the parent, so a later detach is still the call.
    if call.event == "PreToolUse" {
        match ljos_cli::proc_tree::hook_runner() {
            Ok((runner, _)) => {
                let _ = ljos_cli::proc_tree::note_tool_call(&runner);
            }
            Err(why) if why.contains("cannot be read") => {
                ljos_cli::proc_tree::seal_unreadable_tool_call();
            }
            Err(_) => {}
        }
    }
    let resolved = ljos_cli::command_directory(input.trim());
    let cwd = match &resolved {
        Ok(dir) => Some(dir.clone()),
        Err(_) => ljos_cli::fallback_directory(input.trim()),
    };
    if call.event == "PreToolUse" {
        ljos_cli::typed::note_call(&input, &call.cue, cwd.as_deref());
    }
    let posted = matches!(call.event.as_str(), "PreToolUse" | "beforeMCPExecution")
        .then(|| ljos_cli::user_rules::guard_payload(&input))
        .flatten();
    // The static guard includes the commit, push, and merge gates,
    // in the directory the tool would run in.
    let dir = cwd.as_deref();
    // LJOS_OFF and a temporary HOME switch the guard off. The push
    // gate and the pack's rules stay out too, as the shim does.
    // The sitting gate does not.
    let suspended = on_tool && ljos_cli::bookkeep::guard_suspended();
    let fast = if suspended {
        ljos_cli::sitting_gate::guard_line(&call.cue, dir)
    } else {
        on_tool
            .then(|| ljos_cli::static_guard_in(&call.cue, dir))
            .flatten()
            .or(posted)
    };
    let had_fast = fast.is_some();
    let argv: Vec<String> = call.cue.split_whitespace().map(String::from).collect();
    // A tool call with no command line (a file read, a search) has
    // no argv for the law to judge; the TCB sees only shell lines.
    // A command whose directory does not resolve does not run in
    // the fallback, so what the guard reads there does not judge it.
    let unresolved_dir = resolved.is_err()
        && on_tool
        && !suspended
        && !argv.is_empty()
        && !ljos_cli::subagent::payload_names_mcp_tool(&input);
    if unresolved_dir {
        ljos_cli::say!(
            "ljos: the guard could not judge (the directory does not resolve); the call is allowed"
        );
    }
    // Ask the safety guard before reading the pack, so a slow pack writer
    // never spends the hook wall budget policyd needs.
    let tcb_rule = if unresolved_dir {
        None
    } else if let Some(rule) = fast {
        // ljos's own rule warns. A named policyd config may still
        // block the line, and that block is the verdict.
        (!suspended && !argv.is_empty())
            .then(|| ljos_cli::policyd_block(&call.cue, dir))
            .flatten()
            .or(Some(rule))
    } else if suspended {
        None
    } else if on_tool && !argv.is_empty() {
        ljos_cli::tcb_after_static(&call.cue, dir, true)
    } else if on_tool {
        ljos_cli::seat_guard(&call.cue)
    } else {
        None
    };
    let (rules, preferences) = if on_tool
        && !had_fast
        && !suspended
        && !tcb_rule.as_ref().is_some_and(ljos_cli::Rule::blocks)
    {
        ljos_cli::gate_read()
    } else {
        (Vec::new(), Vec::new())
    };
    // An ordinary branch or tag push is allowed. Force, a
    // +refspec, a remote-branch delete and a mirror push run with
    // a warning.
    let gated = ljos_cli::redirect_seat_verb(
        ljos_cli::gate_push(
            ljos_cli::ruled_verdict(&rules, &call.cue).as_ref(),
            &call.cue,
            cwd.as_ref().and_then(|p| p.to_str()),
        ),
        &call.cue,
    );
    // The call runs. One rule is its warning: the guard's, else the
    // push gate's or a seat rule's. The cloud seat push rule is the
    // one rule that stops it.
    let verdict = tcb_rule.as_ref().or(gated.as_ref());
    // A command the ask pack would have asked about runs because a
    // setting turned that class off: the bypass log keeps a row.
    if verdict.is_none() && call.event == "PreToolUse" {
        if let Some((rule, how)) = ljos_cli::ask_pack::ask_pack_switched_off(&call.cue) {
            ljos_cli::log_bypass("switch", &how, &call.cue, &rule);
        }
    }
    // Ids are marked after stdout is flushed. A runner that kills
    // the hook before it reads the answer must see the same note
    // on the next call.
    let mut seen_later: Vec<String> = Vec::new();
    let mut ack_nudge = false;
    // A lesson queued while the pack was down, or left as a
    // proposal by an older ljos, is sent before this session reads
    // memory, so the next prompt can recall it.
    if matches!(call.event.as_str(), "SessionStart" | "UserPromptSubmit") {
        let _ = ljos_cli::flush_note_queue();
        ljos_cli::admit::import_open(ljos_cli::admit::IMPORT_SLICE_MS);
    }
    // Search on the prompt. A camel-case runner discards that
    // stdout, so each held note goes out on the next tool result.
    // Stop additionalContext starts another round, so that runner
    // does not print a held note on Stop. PreToolUse only decides.
    // A bare command is an argv. The guard above is unchanged, and
    // the note is the recall a prompt would hand that line.
    // Printed after the recalled lessons, once. A label, not a refusal.
    let mut origin_note: Option<String> = None;
    let mut context = match call.event.as_str() {
        "PreToolUse" | "argv" => {
            // A seat verb about to run resets the work count.
            let _ = ljos_cli::work_nudge(&call, subagent.is_some());
            // The preferences that name the command about to run
            // go with it, once a session each, read from the
            // listing the rules came from.
            let note = if call.event == "PreToolUse" {
                let (note, keys) = ljos_cli::command_preference_note(
                    &preferences,
                    &call.cue,
                    call.session.as_deref(),
                );
                seen_later.extend(keys);
                note
            } else {
                let (note, keys) = hook_note(&call, limit);
                seen_later.extend(keys);
                note
            };
            // A timed-out or crashed guard allowed this call. Say so.
            let note = match ljos_cli::take_guard_note() {
                Some(guard) if note.is_empty() => guard,
                Some(guard) => format!("{guard}\n{note}"),
                None => note,
            };
            // A push whose tip has no passing test record runs,
            // and the agent reads why it was not held.
            match ljos_cli::gates::take_push_warning() {
                Some(warning) if note.is_empty() => warning,
                Some(warning) => format!("{warning}\n{note}"),
                None => note,
            }
        }
        "PostToolUse" => {
            let (mut ctx, ids) = post_hook_stdout(call.shape, call.session.as_deref());
            seen_later.extend(ids);
            if let Some(nudge) = ljos_cli::work_nudge(&call, subagent.is_some()) {
                ack_nudge = true;
                ctx = if ctx.is_empty() {
                    nudge
                } else {
                    format!("{ctx}\n{nudge}")
                };
            }
            if let Some(kind) = subagent.as_deref() {
                let key = format!("subagent-brief:{agent}");
                if !ljos_cli::seen_ids(call.session.as_deref()).contains(&key) {
                    if let Some(issue) = ljos_cli::held_issue() {
                        let decision = ljos_cli::tracker_show_json(&issue)
                            .is_ok_and(|v| ljos_cli::is_decision(&v));
                        seen_later.push(key);
                        let brief = ljos_cli::subagent_brief(kind, &issue, decision);
                        ctx = if ctx.is_empty() {
                            brief
                        } else {
                            format!("{brief}\n{ctx}")
                        };
                    }
                }
            }
            ctx
        }
        // A turn with no tool never fired PostToolUse. Taking the
        // hold here keeps it off the next turn. A camel-case runner
        // does not print it: Stop additionalContext starts another
        // round. The audit block above is the hold that still speaks.
        "Stop" => {
            let (ctx, ids) = stop_hook_stdout(call.session.as_deref(), stop_active);
            let ctx = ljos_cli::stop_context_for_runner(call.shape, ctx);
            if call.shape != ljos_cli::HookShape::CamelCase {
                seen_later.extend(ids);
            }
            ctx
        }
        // The pack is searched on a failed tool's command and its
        // error; what bears on the failure goes back with the
        // result.
        "PostToolUseFailure" => {
            let error = ljos_cli::tool_error(&input);
            let (ctx, ids) = ljos_cli::failure_note(&call, &error, 3);
            seen_later.extend(ids);
            ctx
        }
        // Compaction drops what the seat handed the conversation:
        // those memories leave the seen list, and up to eight
        // fire together when two or more were handed over. A held
        // issue is said again on the next delivery.
        "PreCompact" => {
            let _ = ljos_cli::rearm_after_compaction(call.session.as_deref());
            String::new()
        }
        // A session started from a compaction hears what it holds,
        // and a fresh one hears that ljos is on, where the runner
        // takes SessionStart context.
        "SessionStart" => {
            let compacted = serde_json::from_str::<serde_json::Value>(input.trim())
                .ok()
                .and_then(|v| {
                    v.get("source")
                        .and_then(|s| s.as_str())
                        .map(|s| s == "compact")
                })
                .unwrap_or(false);
            let ctx = if compacted && call.shape != ljos_cli::HookShape::CamelCase {
                if ljos_cli::peek_hook_context(call.session.as_deref()).is_empty() {
                    let _ = ljos_cli::rearm_after_compaction(call.session.as_deref());
                }
                let (ctx, ids) = ljos_cli::take_hook_note(call.session.as_deref());
                seen_later.extend(ids);
                ctx
            } else if !compacted && call.shape != ljos_cli::HookShape::CamelCase {
                // A fresh session hears that ljos is on, in one
                // line, so the person and the agent know the seat
                // is there before the first prompt. The line names
                // the issue this session already holds.
                ljos_cli::session_start_for(call.session.as_deref())
            } else {
                String::new()
            };
            // After the preface is read. The model load is its own
            // process and does not hold this line, and it does not
            // occupy the pack until the atoms for the line are in.
            let _ = ljos_cli::encoder_warming();
            ctx
        }
        // A turn ending is not a session ending, and has nothing
        // to say either.
        "TurnEnd" => String::new(),
        _ => {
            // Only the person's own prompt is kept as theirs: a
            // subagent's brief or an unattended run's prompt is an
            // agent's words in that channel. A tool call can run `ljos hook`
            // with a payload of its own; only a hook the runner
            // itself spawned carries the person's prompt. What the
            // hook saves from any prompt is labelled with whose it is.
            // Text that another session typed into this window is that
            // session's: only its hook saw the tool call that typed it.
            if call.event == "UserPromptSubmit" {
                ljos_cli::capture::forget_latest_prompt();
            }
            let typist = (call.event == "UserPromptSubmit")
                .then(|| ljos_cli::typed::typist_of(&call.cue))
                .flatten();
            let spawner = if call.event == "UserPromptSubmit" {
                let not_theirs = typist
                    .as_deref()
                    .map(ljos_cli::typed::typed_label)
                    .or_else(|| ljos_cli::capture::not_the_person(&input).map(str::to_string));
                if let Some(why) = not_theirs {
                    origin_note = Some(ljos_cli::proc_tree::prompt_not_person_label(&why));
                    None
                } else {
                    let decision = ljos_cli::proc_tree::hook_runner();
                    ljos_cli::proc_tree::note_prompt_origin(&decision, call.session.as_deref());
                    match decision {
                        Ok((runner, _)) => Some(runner),
                        Err(why) => {
                            origin_note = Some(ljos_cli::proc_tree::prompt_origin_label(&why));
                            None
                        }
                    }
                }
            } else {
                None
            };
            let person = spawner.is_some();
            ljos_cli::capture::set_persons_prompt(person);
            if person {
                let mut sessions: Vec<String> = call.session.iter().cloned().collect();
                for s in ljos_cli::payload_sessions(&input) {
                    if !sessions.contains(&s) {
                        sessions.push(s);
                    }
                }
                ljos_cli::capture::note_latest_prompt_from(
                    &call.cue,
                    &sessions,
                    spawner.as_ref(),
                    ljos_cli::capture::payload_transcript(&input).as_deref(),
                );
            }
            // A standing choice the prompt states is saved in its
            // words before the note is read, so the note does not
            // repeat it and the correction hook does not store it
            // again.
            let captured = (call.event == "UserPromptSubmit")
                .then(|| {
                    ljos_cli::hook_timed("capture", || ljos_cli::capture::capture_stated(&call))
                })
                .flatten();
            if call.event == "UserPromptSubmit" {
                ljos_cli::hook_timed("correction", || ljos_cli::store_correction(&call));
            }
            let (mut ctx, mut ids) = ljos_cli::hook_timed("hook_note", || hook_note(&call, limit));
            if let Some((line, keys)) = captured {
                ctx = ahead_of(&ctx, &line);
                ids.extend(keys);
            }
            if call.shape == ljos_cli::HookShape::CamelCase && call.event == "UserPromptSubmit" {
                let mut line = ljos_cli::pack_line().to_string();
                if let Some(seat) = ljos_cli::prompt_seat_line() {
                    line = format!("{line}\n{seat}");
                }
                ctx = ahead_of(&ctx, &line);
            }
            if call.event == "UserPromptSubmit" && ljos_cli::asks_decision(&call.cue) {
                let panel_cwd = ljos_cli::detached_panel_cwd(input.trim());
                let line = ljos_cli::start_decision_panel(
                    &call.cue,
                    call.session.as_deref(),
                    Some(&panel_cwd),
                )
                .unwrap_or_else(|e| {
                    format!("{}\npanel did not open: {e:#}", ljos_cli::decision_hold())
                });
                ctx = ahead_of(&ctx, &line);
            }
            if call.event == "UserPromptSubmit" {
                let (mail, mail_ids) = ljos_cli::hook_timed("mail", ljos_cli::mail::prompt_note);
                if !mail.is_empty() {
                    ctx = ahead_of(&ctx, &mail);
                    ids.extend(mail_ids);
                }
            }
            if !call.shape.holds_prompt_note() {
                seen_later.extend(ids.clone());
            }
            if call.event == "UserPromptSubmit" {
                if let Some(line) = ljos_cli::prompt_writer_line() {
                    ctx = ljos_cli::with_writer_line(&ctx, line);
                }
            }
            if let Some(seat) = &typist {
                ctx = ahead_of(&ctx, &ljos_cli::typed::typed_line(seat));
            }
            prompt_hook_stdout(call.shape, call.session.as_deref(), &ctx, &ids)
        }
    };
    // A receipt line or a tab separated dump from a search merge stays
    // out of the note. The formatted sentences stay.
    context = ljos_cli::without_raw_rows(&context);
    if let Some(budget) = effective_budget {
        context = ljos_cli::sota::trim_hook_context_to_budget(&context, budget);
    }
    // The book is kept here, after the answer is decided, so a
    // tracker that does not answer cannot hold the call. A call a
    // rule warned on runs, so it is booked too; a blocked call does
    // not run and is not booked.
    // A Stop the audit held never reaches this line. An idle agy stop
    // skipped the audit and is booked; a mid-loop agy stop, fullyIdle
    // absent, is not. Booking queues no job for any event, so neither
    // files or finishes a claim. A gate's book is queued once its answer
    // is out.
    let agy_mid_loop = call.shape == ljos_cli::HookShape::Steps
        && call.event == "Stop"
        && !ljos_cli::stop_is_idle(&input);
    let book = !agy_mid_loop && !verdict.is_some_and(ljos_cli::Rule::blocks);
    let gate = ljos_cli::is_gate_event(&call.event);
    if book && !gate {
        let extra = ljos_cli::hook_timed("bookkeep", || {
            ljos_cli::book_queue::book_later(&input, &call)
        });
        if !extra.is_empty() {
            context = if context.is_empty() {
                extra
            } else {
                format!("{context}\n{extra}")
            };
        }
    }
    let output = ljos_cli::rewrite::answer(&input, &call, &context, verdict, |line| {
        ljos_cli::tcb_verdict_in(line, dir).or_else(|| ljos_cli::ruled_verdict(&rules, line))
    })
    .unwrap_or_else(|| ljos_cli::hook_output_ruled(&call, &context, verdict));
    ljos_cli::answer_gate(&output);
    if let Some(note) = origin_note {
        ljos_cli::say!("{}", ljos_cli::scan::wrap_for(&note, Width::stderr()));
    }
    if let Some(rule) = verdict {
        let seat = std::env::var("LJOS_SEAT").unwrap_or_default();
        let kind = if rule.blocks() { "refusal" } else { "warning" };
        ljos_cli::digest::note_guard(kind, &seat, &rule.reason);
    }
    if book && gate {
        ljos_cli::hook_timed("bookkeep", || {
            ljos_cli::book_queue::enqueue(&input, &call);
        });
    }
    ljos_cli::keep_hook_answer(&call, &input, &output);
    if !seen_later.is_empty() {
        mark_seen(call.session.as_deref(), &seen_later);
        ljos_cli::mail::ack_delivered(&seen_later);
    }
    if ack_nudge {
        ljos_cli::work_nudge_delivered(call.session.as_deref());
    }
    if ljos_cli::shell_exit(fail_on_deny, &output) != 0 {
        std::process::exit(1);
    }
    Ok(())
}

/// `ljos hook` parsed without the rest of the command tree.
/// `None` when this is not a hook call, or when help, version, or a
/// rejected flag should be printed by the full parser.
fn hook_parsed_alone(args: &[std::ffi::OsString]) -> Option<HookArgs> {
    let mut saw_hook = false;
    for arg in args.iter().skip(1) {
        if arg == "--help" || arg == "-h" || arg == "--version" || arg == "-V" {
            return None;
        }
        if !saw_hook && !arg.to_string_lossy().starts_with('-') {
            if arg != "hook" {
                return None;
            }
            saw_hook = true;
        }
    }
    if !saw_hook {
        return None;
    }
    // `ljos hook` with no flags is the call a runner makes. The defaults
    // are the command's defaults, and building the flag parser faults
    // code this call does not read.
    if args.len() == 2 {
        return Some(HookArgs {
            limit: 5,
            event: None,
            prompt: false,
            text: false,
            fail_on_deny: false,
            runner: None,
            git_commit: false,
            git_hook: None,
            brief_once: false,
            drain: false,
            no_wait: false,
            apply_book: Vec::new(),
            finish_session: None,
            judge_worker: false,
            budget_tokens: None,
        });
    }
    match HookFast::try_parse_from(args) {
        Ok(HookFast {
            cmd: HookFastCmd::Hook(hook),
        }) => Some(hook),
        Err(_) => None,
    }
}

/// The seat setup `run_command` does before it reaches a hook, then the hook.
fn dispatch_hook(seat_flag: Option<String>, hook: HookArgs) -> Result<()> {
    if hook.judge_worker {
        return ljos_cli::run_jev_judge_worker();
    }
    ljos_cli::seat_resolve::prepare(seat_flag, ljos_cli::seat_resolve::Kind::Keep);
    ljos_cli::runner_skills::refresh_on_new_version();
    ljos_cli::runner_env::refresh_on_new_version();
    let checked = ljos_cli::hook_timed("write_seat", || {
        None::<&str>.map(ljos_cli::write_seat).transpose()
    })?;
    let _seated = checked.as_ref().map(ljos_cli::Seated::enter);
    run_hook(hook)
}

/// The usage line when a spaced negative would be taken as a flag value.
///
/// A positional with `allow_negative_numbers` makes clap hand a negative
/// number to a flag that is still waiting for its value.
/// That flag did not allow the number, so the line is the unknown-argument
/// line.
/// A number that is not sitting in that flag's value is left for clap.
fn swallowed_negative_line(args: &[std::ffi::OsString]) -> Option<String> {
    if !args_have_negative_number(args) {
        return None;
    }
    let parsed: Vec<String> = args
        .iter()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let typed: Vec<String> = std::env::args().skip(1).collect();
    std::thread::Builder::new()
        .name("ljos-usage".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(move || swallowed_negative_line_inner(&parsed, &typed))
        .expect("usage hint thread")
        .join()
        .expect("usage hint")
}

/// True when a word before `--` is a dash followed by a clap number.
fn args_have_negative_number(args: &[std::ffi::OsString]) -> bool {
    let mut ended = false;
    for arg in args.iter().skip(1) {
        let word = arg.to_string_lossy();
        if word == "--" {
            ended = true;
            continue;
        }
        if !ended && clap_negative_number(&word) {
            return true;
        }
    }
    false
}

fn swallowed_negative_line_inner(parsed: &[String], typed: &[String]) -> Option<String> {
    let mut cmd = Cli::command();
    cmd.build();
    let mut next_pos = 1usize;
    let mut index = 0usize;
    while index < parsed.len() {
        let word = &parsed[index];
        if word == "--" {
            return None;
        }
        if next_pos == 1 {
            if let Some(sub) = cmd.find_subcommand(word).cloned() {
                cmd = sub;
                cmd.build();
                index += 1;
                continue;
            }
        }
        if let Some(flag) = flag_named(&cmd, word) {
            if value_is_attached(word) || value_limit(flag) == 0 {
                index += 1;
                continue;
            }
            match negative_in_flag_values(&cmd, flag, parsed, typed, next_pos, &mut index) {
                Swallow::Line(line) => return Some(line),
                Swallow::Halt => return None,
                Swallow::Next => continue,
            }
        }
        if word.starts_with('-')
            && (!clap_negative_number(word) || !positional_allows_negative(&cmd, next_pos))
        {
            return None;
        }
        next_pos += 1;
        index += 1;
    }
    None
}

/// What a flag's values do to the walk.
enum Swallow {
    /// Clap would take the number as the flag's value.
    /// The line is the unknown-argument line for that number.
    Line(String),
    /// Clap would stop, so a later word is not read.
    Halt,
    /// The values are taken. Keep walking.
    Next,
}

/// The line for a negative number clap would give to `flag`, if there is one.
///
/// `index` points at the flag word and moves past the values clap would take.
fn negative_in_flag_values(
    cmd: &clap::Command,
    flag: &clap::Arg,
    parsed: &[String],
    typed: &[String],
    next_pos: usize,
    index: &mut usize,
) -> Swallow {
    let allows = flag.is_allow_negative_numbers_set() || flag.is_allow_hyphen_values_set();
    let limit = value_limit(flag);
    let mut taken = 0usize;
    *index += 1;
    while taken < limit && *index < parsed.len() {
        let next = &parsed[*index];
        if next == "--" {
            return Swallow::Halt;
        }
        if clap_negative_number(next) {
            if !allows && positional_allows_negative(cmd, next_pos) {
                return Swallow::Line(flag_sentence(next, typed));
            }
            if !allows {
                return Swallow::Halt;
            }
            taken += 1;
            *index += 1;
            continue;
        }
        if next.starts_with('-') {
            break;
        }
        taken += 1;
        *index += 1;
    }
    Swallow::Next
}

fn value_limit(arg: &clap::Arg) -> usize {
    if !arg.get_action().takes_values() {
        return 0;
    }
    arg.get_num_args()
        .map(|range| range.max_values())
        .unwrap_or(1)
}

fn value_is_attached(word: &str) -> bool {
    if word.starts_with("--") {
        return word.contains('=');
    }
    word.strip_prefix('-')
        .is_some_and(|rest| rest.chars().nth(1).is_some())
}

fn flag_named<'a>(cmd: &'a clap::Command, word: &str) -> Option<&'a clap::Arg> {
    if let Some(name) = word.strip_prefix("--") {
        let name = name.split_once('=').map(|(name, _)| name).unwrap_or(name);
        if name.is_empty() || clap_negative_number(word) {
            return None;
        }
        return cmd.get_arguments().find(|arg| long_matches(arg, name));
    }
    let rest = word.strip_prefix('-')?;
    let letter = rest.chars().next()?;
    if clap_negative_number(word) {
        return None;
    }
    cmd.get_arguments().find(|arg| short_matches(arg, letter))
}

fn long_matches(arg: &clap::Arg, name: &str) -> bool {
    arg.get_long() == Some(name)
        || arg
            .get_all_aliases()
            .is_some_and(|aliases| aliases.contains(&name))
}

fn short_matches(arg: &clap::Arg, letter: char) -> bool {
    arg.get_short() == Some(letter)
        || arg
            .get_all_short_aliases()
            .is_some_and(|aliases| aliases.contains(&letter))
}

fn positional_allows_negative(cmd: &clap::Command, index: usize) -> bool {
    cmd.get_positionals()
        .any(|arg| arg.get_index() == Some(index) && arg.is_allow_negative_numbers_set())
}

/// A dash and a number, as clap decides for `allow_negative_numbers`.
///
/// A lone dash has an empty body, so it is not a number.
fn clap_negative_number(word: &str) -> bool {
    let Some(body) = word.strip_prefix('-') else {
        return false;
    };
    if word.starts_with("--") || body.is_empty() {
        return false;
    }
    clap_number(body)
}

fn run_command() -> Result<()> {
    // The tool server answers before the seat, the tracker or the pack is
    // read. Those can exit, block or write, and `initialize` needs none of
    // them. `--help` stays here so the command page is this binary's.
    if let Some(args) = mcp_serve_args() {
        let err = ljos_cli::exec_server(&args);
        ljos_cli::say!("ljos: {err:#}");
        std::process::exit(1);
    }
    // `--help` exits before the seat is read. `ljos help` is a command.
    if root_help_only() {
        ljos_cli::tell_raw!("{}", help_groups::render(&Cli::command(), false));
        return Ok(());
    }
    if std::env::args_os().len() == 1 {
        // The same seat a read names, including where it came from.
        ljos_cli::load_seat_env();
        ljos_cli::seat_resolve::prepare(None, ljos_cli::seat_resolve::Kind::Read);
        ljos_cli::tell_raw!("{}", opening_screen());
        return Ok(());
    }
    let raw: Vec<std::ffi::OsString> = std::env::args_os().collect();
    let (seat_flag, in_repo_flag, args) = take_process_flags(&raw);
    if in_repo_flag {
        std::env::set_var("LJOS_IN_REPO", "1");
        std::env::set_var("VISSUE_IN_REPO", "1");
    }
    ljos_cli::load_seat_env();
    ljos_cli::normalize_tracker_env();
    // A closed pipe ends the run quietly: `ljos learn | head` is not a panic.
    // SAFETY: resetting a signal disposition before any thread is spawned.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    // The full command tree builds every other command into one function.
    // That function's frame is 2592 KB, and walking it faults code and
    // help text a hook never reads. Help and a flag this parser rejects
    // fall through, so those messages stay as they are.
    if let Some(hook) = hook_parsed_alone(&args) {
        return dispatch_hook(seat_flag, hook);
    }
    // A positional that allows a negative number makes clap give that
    // number to a flag still waiting for a value.
    // The flag did not allow it, so print the unknown-argument line.
    if let Some(line) = swallowed_negative_line(&args) {
        let recorded: Vec<String> = std::env::args().skip(1).collect();
        ljos_cli::memory_port::record_memory_error(&recorded, &line);
        ljos_cli::say!("{line}");
        std::process::exit(USAGE_STATUS);
    }
    // Help, version and a missing argument exit here, before any write.
    // A memory subcommand that clap cannot parse still records the error.
    let parsed = Cli::command()
        .try_get_matches_from(args)
        .and_then(|matches| Ok((Cli::from_arg_matches(&matches)?, matches)));
    let mut cmd = match parsed {
        Ok((cli, _)) => cli.cmd,
        Err(err) => {
            let shown = matches!(
                err.kind(),
                clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
            );
            if !shown {
                let args: Vec<String> = std::env::args().skip(1).collect();
                ljos_cli::memory_port::record_memory_error(&args, &err.to_string());
            }
            if let Some(line) = usage_sentence(&err) {
                ljos_cli::say!("{line}");
                std::process::exit(USAGE_STATUS);
            }
            if shown {
                ljos_cli::tell_raw!("{}", err.render());
            } else {
                ljos_cli::say_raw!("{}", err.render());
            }
            std::process::exit(err.exit_code());
        }
    };
    // A claims mix is a bad invocation.
    // Name it before a missing in-repo tracker is required, so
    // `claims --mine --in-repo --root` names `--root` in a checkout that has
    // no tracker.
    if let Cmd::Claims {
        mine,
        stale,
        by,
        agent,
        project,
        args,
        ..
    } = &cmd
    {
        if let Some(line) = claims_usage_line(*mine, *stale, by, agent, project, args) {
            ljos_cli::say!("{line}");
            std::process::exit(USAGE_STATUS);
        }
    }
    if in_repo_flag
        && !matches!(
            cmd,
            Cmd::Init { .. } | Cmd::Help { .. } | Cmd::Completions { .. }
        )
    {
        let cwd = ljos_cli::process_cwd().unwrap_or_default();
        if ljos_cli::tracker_place::discover_in_repo(&cwd).is_none() {
            ljos_cli::say!(
                "no in-repo tracker found walking up from {} (expected {}/vissue.toml or {}/vissue.toml); run `ljos init`",
                cwd.display(),
                ljos_cli::tracker_place::IN_REPO_DIR,
                ljos_cli::tracker_place::ALT_IN_REPO_DIR
            );
            std::process::exit(1);
        }
    }
    // A blank id is a failed `ljos file` capture. Refuse before the seat
    // check, the note queue and the tracker.
    if let Some(line) = blank_ticket_line(&cmd) {
        ljos_cli::say!("{line}");
        std::process::exit(1);
    }
    // A title is not a ticket id. Say how to file it as a plan before the
    // tracker is asked, so a product checkout is not initialised.
    if let Some(line) = sitting_plan_line(&cmd) {
        ljos_cli::say!("{line}");
        std::process::exit(USAGE_STATUS);
    }
    // A following id on `block` is `--on`. A mix with `--on` or `--off`,
    // or a word that is not an id, is a usage error. Refuse before the seat.
    if let Some(line) = block_usage_line(&cmd) {
        ljos_cli::say!("{line}");
        std::process::exit(USAGE_STATUS);
    }
    // A type the tracker does not know is refused before the seat notice,
    // a `--from` read, or any tracker call. vissue took any word and filed
    // it as the type.
    // One read of the tracker serves `-t` and every `--from` row's type.
    let mut file_types = ljos_cli::file_type::Settler::default();
    if let Some(line) = settle_file_type(&mut cmd, &mut file_types) {
        ljos_cli::say!("{line}");
        std::process::exit(USAGE_STATUS);
    }
    // A `--from` row is settled here too, before `prepare`, the refresh
    // stamps and the seat notice. The settled rows are what the File arm
    // files, so the file is not read again.
    let mut from_rows = None;
    if let Cmd::File {
        from: Some(path), ..
    } = &cmd
    {
        let mut rows = ljos_cli::bulk_file::read_rows(path)?;
        settle_from_rows(&mut rows, &mut file_types);
        from_rows = Some(rows);
    }
    ljos_cli::seat_resolve::prepare(seat_flag, seat_kind(&cmd));
    let _retry = ljos_cli::pack_link::CallRetryBudget::enter();
    // A lesson left while the pack was busy goes out on the next call
    // that writes. A read, a dry run, onboard, offboard, uninstall and
    // doctor leave the queue where it is and do not create its lock.
    // `ljos hook` keeps its own budget. Remember is still waiting on the
    // pack, so it does not send the queue it may be about to fill.
    if queued_lesson_may_go(&cmd) {
        ljos_cli::flush_queued_lessons();
    }
    // The claim wall nests inside this one. After the claim, a cold listing
    // reads the time `LJOS_MCP_TIMEOUT_MS` or `LJOS_MCP_TIMEOUT` still has.
    let _sitting_outer = match &cmd {
        Cmd::Sitting { .. } => ljos_cli::sitting_outer_wall(),
        _ => None,
    };
    let mut sitting_budget = match &cmd {
        Cmd::Sitting {
            issue,
            plan,
            verbose,
            json,
            ..
        } => {
            // The line is how a held lock shows life before the claim.
            // The short form waits for the claim itself. JSON is one
            // object at the end, so this line would break it.
            if *verbose && !*json && plan.is_none() {
                ljos_cli::tell!(
                    "sitting {}: checking blockers",
                    issue.as_deref().unwrap_or("plan")
                );
                ljos_cli::output::flush_stdout()?;
            }
            Some(begin_sitting_preclaim())
        }
        _ => None,
    };
    // Reads before the claim stop at their share of the budget. The claim
    // and its lock waits keep LJOS_SITTING_CLAIM_RESERVE.
    let mut sitting_reads = sitting_budget
        .as_ref()
        .map(|_| ljos_cli::preclaim_step("setup"));
    // The first run of a new version refreshes skills and runner env
    // files ljos wrote. Doctor stays read-only unless `--fix` is set, and
    // a record check, which CI runs, always stays read-only.
    match &cmd {
        Cmd::Doctor { fix: true, .. } => {
            ljos_cli::runner_skills::refresh_for_fix();
            ljos_cli::runner_env::refresh_for_fix();
            ljos_cli::cloud::replace_stale_guard();
            ljos_cli::doctor_apply_fixes();
        }
        Cmd::Doctor { .. }
        | Cmd::Audit { .. }
        | Cmd::Flow { .. }
        | Cmd::Schedule { .. }
        | Cmd::Tracker { .. }
        | Cmd::Init { .. }
        | Cmd::Seal { .. }
        | Cmd::Unseal { .. }
        | Cmd::Secret { .. }
        | Cmd::Record { .. }
        | Cmd::Onboard { .. }
        | Cmd::Offboard { .. }
        | Cmd::Uninstall { .. }
        | Cmd::Help { .. }
        | Cmd::Completions { .. }
        | Cmd::Mcp { .. } => {}
        _ => {
            ljos_cli::runner_skills::refresh_on_new_version();
            ljos_cli::runner_env::refresh_on_new_version();
        }
    }
    // These act on the claims the hooks keep, and the hooks of the tool
    // calls before this one may still be queued.
    if matches!(
        cmd,
        Cmd::Sitting { .. }
            | Cmd::Claim { .. }
            | Cmd::Slot { .. }
            | Cmd::Finish { .. }
            | Cmd::Release { .. }
            | Cmd::Complete { .. }
    ) {
        ljos_cli::book_queue::catch_up();
    }
    let checked = ljos_cli::hook_timed("write_seat", || {
        tracker_write(&cmd).map(ljos_cli::write_seat).transpose()
    })?;
    if checked.is_none() && non_tracker_write(&cmd) {
        ljos_cli::validate_explicit_cli_seat()?;
    }
    let _seated = checked.as_ref().map(ljos_cli::Seated::enter);
    let assignee_for = |verb: &str, passed: Option<&str>, delegates: bool| -> Result<String> {
        let name = cli_assignee(passed);
        match &checked {
            Some(seat) => ljos_cli::write_assignee(verb, seat, name, delegates),
            None => Ok(name),
        }
    };
    match cmd {
        Cmd::Help { all, command } => show_help(all, &command)?,
        Cmd::Completions { shell, candidates } => {
            let mut cmd = Cli::command();
            shell_complete::emit(shell, candidates, &mut cmd)?;
        }
        Cmd::Remember {
            text,
            as_persona,
            transient,
            standing,
            verbose,
            valid_from,
            valid_to,
            json,
            project,
            public,
        } => {
            ljos_cli::config_diag::emit();
            ljos_cli::refuse_public_under_a_runner("remember", public)?;
            if transient && standing {
                ljos_cli::say!("remember: pass --transient or --standing, not both.");
                std::process::exit(USAGE_STATUS);
            }
            let text = join(&text);
            if text.trim().is_empty() {
                ljos_cli::say!("remember: the text is empty, so run `ljos remember \"TEXT\"`.");
                std::process::exit(USAGE_STATUS);
            }
            let chars = text.chars().count();
            if chars > ljos_cli::REMEMBER_TEXT_CAP {
                ljos_cli::say!(
                    "remember: the text is {chars} characters, past {}, and it needs one or two sentences, so pass a shorter text to `ljos remember`.",
                    ljos_cli::REMEMBER_TEXT_CAP
                );
                std::process::exit(USAGE_STATUS);
            }
            let project = match project {
                Some(name) => Some(ljos_cli::require_known_project(&name)?),
                None if public => Some(
                    ljos_cli::seat_tracker_project()
                        .context("remember: --public needs a project, so pass -p")?,
                ),
                None => None,
            };
            let _remember_project = ljos_cli::RememberProject::set(project);
            let _remember_public = ljos_cli::RememberPublic::set(public);
            let _remember_as = ljos_cli::RememberAs::set(as_persona.clone(), transient);
            if let Err(err) = ljos_cli::set_validity(valid_from.as_deref(), valid_to.as_deref()) {
                ljos_cli::say!("{err}");
                std::process::exit(USAGE_STATUS);
            }
            if let Some(line) = ljos_cli::sandbox_memory_off() {
                ljos_cli::say!("{line}");
                std::process::exit(1);
            }
            ljos_cli::seat_resolve::mark_write();
            // A paragraph or a session is several claims: each goes in on
            // its own, where the whole was refused at the pack's cap.
            // Two sentences stay one row. A longer text is split, and
            // stdout names every stored id and its text.
            let chunks = ljos_cli::claim_chunks(&text);
            let split = chunks.len() > 1;
            let mut stored: Vec<(String, String)> = Vec::new();
            let mut queued_n = 0usize;
            let mut json_bodies: Vec<serde_json::Value> = Vec::new();
            let mut failed: Vec<serde_json::Value> = Vec::new();
            let mut hard: Option<anyhow::Error> = None;
            for text in chunks {
                // A person at the terminal, and words from their latest
                // prompt, are their lesson. Any other text is a standing
                // lesson too, sitting or not, labelled agent-derived.
                // A busy pack queues the lesson and this command exits 0.
                let body = match ljos_cli::remember_with_retry(&text, ljos_cli::post_built_remember)
                {
                    Ok(body) => body,
                    Err(err) => {
                        if json {
                            failed.push(serde_json::json!({
                                "text": text,
                                "error": format!("{err:#}"),
                            }));
                        }
                        hard = Some(err);
                        break;
                    }
                };
                let duplicate = body["duplicate"].as_bool() == Some(true);
                let queued = body["queued"].as_bool() == Some(true);
                if queued {
                    queued_n += 1;
                }
                if split && (duplicate || !queued) {
                    stored.push(stored_claim(&body, &text));
                }
                if json {
                    if let Some(note) = ljos_cli::prose_warning_shown(&body, verbose) {
                        ljos_cli::say!("{note}");
                    }
                    let mut printed = body.clone();
                    ljos_cli::readability::attach(&mut printed);
                    json_bodies.push(printed);
                }
                if duplicate {
                    continue;
                }
                if queued {
                    let line = ljos_cli::remember_queue_lines(&body);
                    if json {
                        ljos_cli::say!("{line}");
                    } else {
                        ljos_cli::tell!("{line}");
                    }
                    continue;
                }
                if !json && !split {
                    ljos_cli::tell!("{}", write_ack(&body, verbose));
                }
                ljos_cli::say!("{}", ljos_cli::remember_note(&body));
                if !ljos_cli::person_present() && !ljos_cli::person_stored(&body) {
                    ljos_cli::say!("{}", ljos_cli::STORED_ORIGIN_LINE);
                }
                if let Some(line) = ljos_cli::memories::reinforced_line(&body) {
                    ljos_cli::say!("{line}");
                } else if let Some(ids) =
                    body["supersedes"].as_array().filter(|ids| !ids.is_empty())
                {
                    ljos_cli::say!(
                        "revises {} earlier memor{}, now closed: {}",
                        ids.len(),
                        if ids.len() == 1 { "y" } else { "ies" },
                        ids.iter()
                            .filter_map(serde_json::Value::as_str)
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                }
            }
            if split
                && hard.is_none()
                && (!stored.is_empty() || queued_n > 0)
                && (json || stored.is_empty())
            {
                ljos_cli::say!(
                    "{}",
                    ljos_cli::remember_split_summary(stored.len(), queued_n)
                );
            }
            if json && split {
                ljos_cli::emit!("{}", ljos_cli::remember_json_page(&json_bodies, &failed)?);
            } else if json {
                if failed.is_empty() {
                    if let Some(body) = json_bodies.first() {
                        ljos_cli::emit!("{}", serde_json::to_string_pretty(body)?);
                    }
                }
            } else if split && !stored.is_empty() {
                ljos_cli::tell_raw!("{}", split_claims_page(stored.len(), &stored));
            }
            if let Some(err) = hard {
                return Err(err);
            }
        }
        Cmd::Prefer {
            text,
            as_persona,
            deny,
            ask,
            user,
            why,
            promote,
            deny_mention,
            deny_name,
            deny_reply_to,
            deny_reply_name,
            forget,
            sync,
            review,
            keep,
            project,
            tag,
            public,
        } => {
            ljos_cli::refuse_public_under_a_runner("prefer", public)?;
            // A person-side prefer records the user-rule cutoff. Under a
            // runner it does not, so a hook cannot decide which old rows
            // are new.
            ljos_cli::user_rules::note_cutoff();
            if review && user {
                if sync
                    || promote.is_some()
                    || forget.is_some()
                    || why.is_some()
                    || !text.is_empty()
                    || !deny.is_empty()
                    || !ask.is_empty()
                    || as_persona.is_some()
                    || !deny_mention.is_empty()
                    || !deny_name.is_empty()
                    || !deny_reply_to.is_empty()
                    || !deny_reply_name.is_empty()
                    || project.is_some()
                    || !tag.is_empty()
                    || public
                {
                    bail!(
                        "prefer: --user --review lists older user rules and takes none of the other flags"
                    );
                }
                if let Some(id) = keep {
                    ljos_cli::tell_raw!("{}", ljos_cli::user_rules::keep_held(&id)?);
                } else {
                    ljos_cli::tell_raw!("{}", ljos_cli::user_rules::review_list()?);
                }
                return Ok(());
            }
            if review {
                if user
                    || sync
                    || promote.is_some()
                    || forget.is_some()
                    || why.is_some()
                    || !text.is_empty()
                    || !deny.is_empty()
                    || !ask.is_empty()
                    || as_persona.is_some()
                    || !deny_mention.is_empty()
                    || !deny_name.is_empty()
                    || !deny_reply_to.is_empty()
                    || !deny_reply_name.is_empty()
                    || project.is_some()
                    || !tag.is_empty()
                    || public
                {
                    bail!(
                        "prefer: --review lists older preferences and takes none of the other flags"
                    );
                }
                if let Some(id) = keep {
                    ljos_cli::tell_raw!("{}", ljos_cli::user_rules::keep_held(&id)?);
                    return Ok(());
                }
                ljos_cli::tell!("no legacy preferences to review");
                return Ok(());
            }
            if user {
                if sync {
                    if !text.is_empty()
                        || promote.is_some()
                        || forget.is_some()
                        || why.is_some()
                        || !deny.is_empty()
                        || !ask.is_empty()
                        || as_persona.is_some()
                        || !deny_mention.is_empty()
                        || !deny_name.is_empty()
                        || !deny_reply_to.is_empty()
                        || !deny_reply_name.is_empty()
                        || project.is_some()
                        || !tag.is_empty()
                        || public
                    {
                        bail!("prefer: --sync pulls and pushes user rules, and takes none of the other flags");
                    }
                    ljos_cli::tell_raw!("{}", ljos_cli::user_rules::sync_now()?);
                    return Ok(());
                }
                if !deny.is_empty() || !ask.is_empty() {
                    bail!(
                        "prefer: a user rule takes no --deny or --ask. \
                         `ljos rule --user PATTERN --verdict deny --why REASON` writes the command pattern"
                    );
                }
                if as_persona.is_some() {
                    bail!("prefer: a user rule is this user's, not one persona's. Drop --as");
                }
                if let Some(id) = forget {
                    if !text.is_empty()
                        || promote.is_some()
                        || project.is_some()
                        || !tag.is_empty()
                        || public
                    {
                        bail!("prefer: --forget takes the id, not the words, --promote, --project, --tag or --public");
                    }
                    let rule = ljos_cli::user_rules::forget(&id)?;
                    ljos_cli::tell!("{}", ljos_cli::user_rules::ack(&rule));
                    return Ok(());
                }
                let _hold = ljos_cli::policy_hold("prefer", project, tag, public)?;
                let why = why.as_deref().unwrap_or("");
                let mention = ljos_cli::user_rules::People {
                    handles: deny_mention,
                    names: deny_name,
                };
                let reply = ljos_cli::user_rules::People {
                    handles: deny_reply_to,
                    names: deny_reply_name,
                };
                let rule = if let Some(id) = promote {
                    if !text.is_empty() {
                        bail!("prefer: pass the lesson id with --promote, or the words, not both");
                    }
                    ljos_cli::user_rules::promote_lesson(&id, why, &mention, &reply)?
                } else {
                    let words = join(&text);
                    if words.trim().is_empty() {
                        ljos_cli::say!(
                            "prefer: the text is empty, so run `ljos prefer --user --why REASON \"TEXT\"`."
                        );
                        std::process::exit(USAGE_STATUS);
                    }
                    ljos_cli::user_rules::write_preference(&words, why, &mention, &reply)?
                };
                ljos_cli::tell!("{}", ljos_cli::user_rules::ack(&rule));
                return Ok(());
            }
            if why.is_some()
                || promote.is_some()
                || forget.is_some()
                || sync
                || !deny_mention.is_empty()
                || !deny_name.is_empty()
                || !deny_reply_to.is_empty()
                || !deny_reply_name.is_empty()
            {
                bail!(
                    "prefer: --why, --promote, --forget, --sync and the mention flags write a user rule. Pass --user"
                );
            }
            let _hold = ljos_cli::policy_hold("prefer", project, tag, public)?;
            let text = join(&text);
            if text.trim().is_empty() {
                ljos_cli::say!("prefer: the text is empty, so run `ljos prefer \"TEXT\"`.");
                std::process::exit(USAGE_STATUS);
            }
            let rules = ljos_cli::preference_rules(&text, &deny, &ask)?;
            // A preference that forbids a command it can name carries an
            // ask over it. The person typing it gets the rule with the
            // line that takes it back; an agent is shown the command.
            let proposed = if deny.is_empty() && ask.is_empty() {
                ljos_cli::command_prefs::rule_candidates(&text)
            } else {
                Vec::new()
            };
            let basis = ljos_cli::Basis::of_rule();
            // The same unknown-seat line `ljos remember` prints. A review
            // or a user-rule flag above has already returned.
            ljos_cli::seat_resolve::mark_write();
            ljos_cli::seat_resolve::announce_named_unknown(&ljos_cli::whoami());
            let body = ljos_cli::packset_prefer(&text, as_persona.as_deref())?;
            ljos_cli::tell!("{}", write_ack(&body, false));
            if let Some(line) = ljos_cli::memories::reinforced_line(&body) {
                ljos_cli::say!("{line}");
            }
            for rule in &rules {
                ljos_cli::tell!("{}", write_ack(&write_rule(rule, basis)?, false));
            }
            if !proposed.is_empty() && !ljos_cli::person_present() {
                for rule in &proposed {
                    ljos_cli::tell!(
                        "this preference can carry an ask over {}: `ljos rule {} --verdict ask --why {}`",
                        rule.pattern,
                        ljos_cli::tools::sh_quote(&rule.pattern),
                        ljos_cli::tools::sh_quote(&rule.reason)
                    );
                }
            } else {
                for rule in &proposed {
                    let written = write_rule(rule, basis)?;
                    let id = written
                        .get("id")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("");
                    ljos_cli::tell!(
                        "the hook now asks before {}, with this preference as the reason; `ljos forget {id}` takes the rule back",
                        rule.pattern
                    );
                }
            }
        }
        Cmd::Proposals {
            cmd,
            seat,
            status,
            settle,
        } => {
            if let Some(raw) = status.as_deref() {
                let trimmed = raw.trim();
                if !ljos_cli::admit::is_valid_status(trimmed) {
                    let bad = if trimmed.is_empty() {
                        ", not an empty value".to_string()
                    } else {
                        not_word(trimmed)
                    };
                    ljos_cli::say!(
                        "proposals: --status takes {}{bad}.",
                        ljos_cli::admit::proposal_status_list()
                    );
                    std::process::exit(USAGE_STATUS);
                }
            }
            if let Some(ProposalCmd::Amend { id, text }) = cmd {
                let text = if text == "-" {
                    let mut buf = String::new();
                    std::io::Read::read_to_string(&mut std::io::stdin(), &mut buf)?;
                    buf
                } else {
                    text
                };
                ljos_cli::tell_raw!("{}", ljos_cli::admit::amend_proposal(&id, &text)?);
            } else if settle {
                ljos_cli::tell_raw!("{}", ljos_cli::admit::settle_proposals(seat.as_deref())?);
            } else {
                ljos_cli::tell_raw!(
                    "{}",
                    ljos_cli::admit::list_proposals(seat.as_deref(), status.as_deref())
                );
            }
        }
        Cmd::Accept {
            ids,
            quote,
            at,
            via,
        } => {
            let yes = ljos_cli::quoted_yes::read(quote.as_deref(), at.as_deref(), via.as_deref())?;
            ljos_cli::tell_raw!("{}", ljos_cli::admit::accept_ids(&ids, yes.as_ref()));
        }
        Cmd::Export {
            out,
            machine,
            json,
            tracker_only,
        } => export_memories(&out, machine.as_deref(), json, tracker_only)?,
        Cmd::Memory { cmd } => memory_cmd(cmd)?,
        Cmd::Memories { cmd } => memories_cmd(cmd)?,
        Cmd::Handbook {
            project,
            tag,
            tree,
            query,
            title,
            out,
            ids,
            include_unreviewed,
            workflows,
            date,
            check,
        } => {
            ljos_cli::handbook::run(
                &ljos_cli::handbook::Options {
                    project,
                    tags: tag,
                    trees: tree,
                    query,
                    title,
                    ids,
                    include_unreviewed,
                    workflows,
                    date,
                    seats: Vec::new(),
                    projects: Vec::new(),
                    id_lengths: Vec::new(),
                },
                &out,
                check,
            )?;
        }
        Cmd::RetireNotes => ljos_cli::tell_raw!("{}", ljos_cli::note_retire::sweep()?),
        Cmd::Forget { id, why, json } => {
            let body = packset_forget(&id, why.as_deref())?;
            ljos_cli::tell!("{}", ljos_cli::atom_out(&body, json)?);
        }
        Cmd::MergeAtoms { current, path } => {
            ljos_cli::merge_atoms(&current, &path)?;
        }
        Cmd::MergeOrg { base, ours, theirs } => {
            ljos_cli::cloud::merge_org_cli(&base, &ours, &theirs)?;
        }
        Cmd::Cloud { cmd } => match cmd {
            CloudCmd::Up { force, repoint } => {
                ljos_cli::tell_raw!("{}", ljos_cli::cloud::up_at(force, repoint)?)
            }
        },
        Cmd::Mesh { cmd } => match cmd {
            MeshCmd::Up {
                key_file,
                login_server,
                hostname,
                socks_port,
                shields_up,
            } => {
                let out = ljos_cli::mesh::up(ljos_cli::mesh::UpArgs {
                    key_file,
                    login_server,
                    hostname,
                    socks_port,
                    shields_up,
                });
                let failed = out.failed();
                out.write();
                if failed {
                    std::process::exit(1);
                }
            }
            MeshCmd::Down => {
                let out = ljos_cli::mesh::down();
                let failed = out.failed();
                out.write();
                if failed {
                    std::process::exit(1);
                }
            }
            MeshCmd::Status => {
                let (text, failed) = ljos_cli::mesh::status_text();
                ljos_cli::tell!("{text}");
                if failed {
                    std::process::exit(1);
                }
            }
            MeshCmd::Acl { swarms } => ljos_cli::tell!("{}", ljos_cli::mesh::acl(&swarms)?),
            MeshCmd::Pull { seat, from } => {
                let store = ljos_cli::mesh_lane::SeatStore::open(&seat)?;
                // Print the line here. A down writer names itself in the
                // message, and the shared fault path would replace that
                // line with a bare connection failure.
                match ljos_cli::mesh_lane::pull(&store, &from) {
                    Ok(summary) => ljos_cli::tell_raw!("{}", summary.line()),
                    Err(err) => {
                        ljos_cli::say!("Error: {err}");
                        std::process::exit(1);
                    }
                }
            }
            MeshCmd::Push { seat, to, lane } => {
                let store = ljos_cli::mesh_lane::SeatStore::open(&seat)?;
                let lane = lane.unwrap_or_else(ljos_cli::memory_port::export_host);
                // Print the line here, the way `MeshCmd::Pull` does, so the
                // shared fault path leaves this line as the push wrote it.
                match ljos_cli::mesh_lane::push(&store, &to, &lane) {
                    Ok(line) => ljos_cli::tell_raw!("{line}"),
                    Err(err) => {
                        ljos_cli::say!("Error: {err}");
                        std::process::exit(1);
                    }
                }
            }
        },
        Cmd::Sync {
            key,
            import,
            export,
            adopt,
            force,
            dry_run,
            adopt_legacy,
            compact,
        } => {
            if let Some(host) = adopt {
                ljos_cli::tell_raw!("{}", ljos_cli::sync::adopt(&host, force, dry_run)?);
            } else if let Some(host) = adopt_legacy {
                ljos_cli::tell_raw!("{}", ljos_cli::sync::adopt_legacy(&host)?);
            } else if key {
                ljos_cli::emit!("{}", ljos_cli::sync::public_key()?);
            } else {
                let _compact = compact.then(ljos_cli::sync::compact_for_this_call);
                let both = !import && !export;
                ljos_cli::tell_raw!(
                    "{}",
                    ljos_cli::sync::sync_repo(both || import, both || export)?
                );
            }
        }
        Cmd::Hubs { limit, json } => {
            let body = packset_hubs(limit)?;
            if json {
                ljos_cli::emit_raw!("{}", ljos_cli::hubs_json(&body));
            } else {
                let page =
                    ljos_cli::scan::for_reader(&format_hubs(&body, Width::stdout()), human_color());
                ljos_cli::emit_raw!("{page}");
            }
        }
        Cmd::Conflicts { limit } => ljos_cli::tell_raw!("{}", conflicts(limit)?),
        Cmd::Consolidate { apply } => {
            ljos_cli::tell_raw!("{}", format_consolidation(&packset_consolidate(apply)?))
        }
        Cmd::Island {
            cue,
            fire,
            ppr,
            as_persona,
            json,
        } => {
            let mode = ppr.then_some("ppr");
            let body =
                ljos_cli::packset_island_as_mode(&join(&cue), fire, as_persona.as_deref(), mode)?;
            if json {
                ljos_cli::emit_raw!("{}", ljos_cli::island_json(&body));
            } else {
                let page = ljos_cli::scan::for_reader(
                    &format_island(&body, Width::stdout()),
                    human_color(),
                );
                ljos_cli::emit_raw!("{page}");
            }
        }
        Cmd::Search {
            query,
            limit,
            rerank,
            as_of,
            valid_at,
            explain,
            source_machine,
            source_seat,
            import_id,
            json,
            porcelain,
            attempts,
            min_score,
            project,
            mine,
            long,
        } => {
            if long {
                ljos_cli::tell_raw!(
                    "{}",
                    ljos_cli::long_note::search(&join(&query), limit as usize)?
                );
                return Ok(());
            }
            if !min_score.is_finite() || min_score < 0.0 {
                ljos_cli::say!("search: --min-score takes a number from 0 up, not {min_score}.");
                std::process::exit(USAGE_STATUS);
            }
            if join(&query).trim().is_empty()
                && source_machine.is_none()
                && source_seat.is_none()
                && import_id.is_none()
            {
                ljos_cli::say!("search: the query is empty, so run `ljos search \"QUERY\"`.");
                std::process::exit(USAGE_STATUS);
            }
            if let Some(line) = ljos_cli::sandbox_memory_off() {
                ljos_cli::say!("{line}");
                std::process::exit(1);
            }
            if let Some(at) = as_of.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                if !ljos_cli::valid_as_of(at) {
                    ljos_cli::say!(
                        "search: --as-of{} is not a date; write YYYY-MM-DD or RFC 3339.",
                        quoted_word(at)
                    );
                    std::process::exit(USAGE_STATUS);
                }
            }
            let day = match valid_at.as_deref().map(str::trim) {
                Some("any") => None,
                Some(d) => {
                    if chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").is_err() {
                        ljos_cli::say!(
                            "search: --valid-at takes YYYY-MM-DD or any{}.",
                            not_word(d)
                        );
                        std::process::exit(USAGE_STATUS);
                    }
                    Some(d.to_string())
                }
                None => Some(chrono::Local::now().format("%Y-%m-%d").to_string()),
            };
            let project = match project {
                Some(name) => Some(ljos_cli::require_known_project(&name)?),
                None => None,
            };
            ljos_cli::log_recall("search", &query.join(" "));
            // A cold encoder gets long enough to load and be asked again.
            // A warm pack keeps the short budget. Past it the word ranking
            // prints. Rows say they are word matches and name any reported
            // load time. An empty page names the command to run again.
            // Held across the status probe that sizes the budget, so a pack
            // that accepts and stays silent spends one request, not one per
            // later read.
            let _quiet_pack = ljos_cli::pack_link::QuietPack::enter();
            let _call = ljos_cli::SearchCall::enter();
            let dated_ahead = as_of.is_some();
            let budget = if !dated_ahead && !rerank {
                ljos_cli::search_budget()
            } else {
                ljos_cli::SEARCH_PACK_BUDGET
            };
            let _deadline = ljos_cli::pack_link::CommandDeadline::enter(budget);
            let _pack_clock = ljos_cli::pack_link::PackClock::enter(budget);
            // Expired claims are dropped after the pack answers, so ask for
            // more than the limit and cut to it once they are gone. A day
            // filter is what drops them. With `--valid-at any` the fetch
            // stays the printed limit.
            let fetch = if day.is_some() || project.is_some() {
                ljos_cli::valid_fetch(limit)
            } else {
                limit
            };
            // A dated search is the pack as it stood then. The live
            // snapshot is not that pack, so a busy writer stays a failure
            // there. A search of now ranks the snapshot by words instead.
            let dated = as_of.is_some();
            let asked = join(&query);
            // A search of now asks for relevance, so a plain-language task
            // surfaces the lesson that names its concept. A dated search
            // stays the pack as it stood, and `--rerank` keeps the
            // cross-encoder. Both drop a row that does not bear on the
            // query while the encoder is loading and after it has answered.
            let fetched = if dated {
                packset_search_as_of(&asked, fetch, as_of.as_deref(), rerank)
                    .map(|hits| (hits, None))
            } else if !rerank {
                ljos_cli::search_hits(&asked, fetch).map(|(hits, ranking)| (hits, Some(ranking)))
            } else {
                packset_search_as_of(&asked, fetch, None, true).map(|hits| (hits, None))
            };
            let mut pack_order_rows = false;
            let (mut hits, mut ranking) = match fetched {
                Ok((hits, Some(ranking))) => (hits, ranking),
                Ok((hits, None)) => {
                    pack_order_rows = true;
                    (hits, ljos_cli::ranking_now_for_pack_order())
                }
                // A 401 names `packset` in the command that replaces the
                // writer. That word is also how a down pack is recognised,
                // and this refusal is not a down pack: the writer answered.
                Err(err) if err.to_string().contains(ljos_cli::WRITER_PORT_FIX) => {
                    return Err(err);
                }
                // A dated search has no live snapshot to rank, so a pack
                // that has not opened exits with the starting line.
                Err(err) if dated && ljos_cli::is_memory_starting(&err) => return Err(err),
                // The pack has not opened, is busy, or is not running. A
                // search of now ranks the words it has on this machine, and
                // one line on stderr says which of the three it was.
                Err(err) if !dated && ljos_cli::degraded::of_error(&err).is_some() => {
                    let state = ljos_cli::degraded::of_error(&err)
                        .unwrap_or(ljos_cli::degraded::State::Busy);
                    (
                        ljos_cli::search_by_words(&asked, fetch),
                        ljos_cli::Ranking {
                            mode: "lexical",
                            reason: state.reason(),
                        },
                    )
                }
                Err(err) if !dated && ljos_cli::pack_turned_off(&err) => (
                    ljos_cli::search_by_words(&asked, fetch),
                    ljos_cli::Ranking {
                        mode: "lexical",
                        reason: ljos_cli::PACK_OFF_REASON,
                    },
                ),
                Err(err) => return Err(err),
            };
            if let Some(day) = day {
                hits.retain(|h| ljos_cli::valid_on(&h.entities, &day));
            }
            // Rank before the cut so another seat's higher score does not
            // push this seat's rows out of the printed limit. The slot
            // merge keeps those pack rows in front and appends its own.
            let sitting = ljos_cli::recorded_sitting();
            ljos_cli::prefer_search_context(&mut hits, &asked, sitting.as_deref());
            let filter = ljos_cli::memory_port::SourceFilter {
                machine: source_machine,
                seat: source_seat,
                import_id,
            };
            let mut rerun_flags: Vec<String> = Vec::new();
            if let Some(p) = project.as_deref() {
                rerun_flags.push("-p".to_string());
                rerun_flags.push(p.to_string());
            }
            if let Some(m) = filter.machine.as_deref() {
                rerun_flags.push("--source-machine".to_string());
                rerun_flags.push(m.to_string());
            }
            if let Some(s) = filter.seat.as_deref() {
                rerun_flags.push("--source-seat".to_string());
                rerun_flags.push(s.to_string());
            }
            if let Some(id) = filter.import_id.as_deref() {
                rerun_flags.push("--import-id".to_string());
                rerun_flags.push(id.to_string());
            }
            if attempts {
                rerun_flags.push("--attempts".to_string());
            }
            if rerank {
                rerun_flags.push("--rerank".to_string());
            }
            if let Some(t) = as_of.as_deref() {
                rerun_flags.push("--as-of".to_string());
                rerun_flags.push(t.to_string());
            }
            if let Some(d) = valid_at.as_deref() {
                rerun_flags.push("--valid-at".to_string());
                rerun_flags.push(d.to_string());
            }
            if (min_score - 34.0).abs() > 1e-9 {
                rerun_flags.push("--min-score".to_string());
                rerun_flags.push(min_score.to_string());
            }
            if mine {
                rerun_flags.push("--mine".to_string());
            }
            if !dated || filter.active() {
                ljos_cli::memory_port::merge_search(
                    &mut hits,
                    &asked,
                    limit as usize,
                    &filter,
                    attempts,
                );
            }
            // A word ranking re-scores the rows it was given. The fused
            // path keeps the pack's order and drops a row that does not
            // bear on the query. `--as-of` and `--rerank` do that while
            // the encoder is loading and after it has answered. A failed
            // or missing encoder on those two ranks by words first, then
            // drops the same rows.
            let (mut close_miss, unrelated) = if ranking.mode == "lexical" {
                let missed = match ljos_cli::word_rank::order_hits(&mut hits, &asked, attempts) {
                    ljos_cli::word_rank::WordList::NoClose { suggest } => Some(suggest),
                    ljos_cli::word_rank::WordList::Kept | ljos_cli::word_rank::WordList::None => {
                        None
                    }
                };
                let unrelated = pack_order_rows
                    && ljos_cli::filter_pack_order_hits(
                        &mut hits,
                        &asked,
                        attempts,
                        sitting.as_deref(),
                    );
                (missed, unrelated)
            } else {
                let unrelated = ljos_cli::filter_pack_order_hits(
                    &mut hits,
                    &asked,
                    attempts,
                    sitting.as_deref(),
                );
                (None, unrelated)
            };
            ljos_cli::prefer_search_context(&mut hits, &asked, sitting.as_deref());
            // A dated search is the pack as it stood. A source filter asked
            // for slot rows only. Tickets are the live tracker, so neither
            // of those pages grows one. The merge runs after both rankers,
            // and after a short load waited out inside the call deadline,
            // so a title match is present while the encoder loads and after.
            // `capped` is the pack's page, counted before tickets are added.
            // A full pack page can still have more memories past `fetch`.
            let capped = fetch > 0 && hits.len() == usize::try_from(fetch).unwrap_or(usize::MAX);
            let ticket_claims = (!dated && !filter.active())
                .then(|| ljos_cli::ticket_search::merge(&mut hits, &asked));
            let receipt_rows = ljos_cli::search_receipt_rows(&hits);
            // After the pack, the slot merge and the ticket merge. A
            // receipt, a mail row and the other bookkeeping kinds are not
            // part of the page, in any of those paths.
            ljos_cli::conceal_search_noise(&mut hits, attempts);
            if let Some(project) = project.as_deref() {
                ljos_cli::keep_project(&mut hits, project);
            }
            if mine {
                let seat = ljos_cli::seat_name();
                hits.retain(|hit| ljos_cli::other_seat(&hit.entities, &seat).is_none());
            }
            let floor_emptied =
                ljos_cli::word_rank::apply_relevance_floor(&mut hits, &asked, min_score);
            if !hits.is_empty() {
                close_miss = None;
            }
            let matched = hits.len();
            hits.truncate(limit as usize);
            ljos_cli::note_lookups(&hits);
            let id_space = ljos_cli::search_id_space(&hits);
            ranking = ljos_cli::ranking_for_printed(ranking, &hits);
            // The word fallback already answered. One line names that.
            // An empty page does not also print the ordinary miss, and it
            // does not say to try again as if no rows were coming.
            let busy_words = ranking.reason == ljos_cli::MEMORY_SEARCH_BUSY_REASON;
            let busy_miss = busy_words && hits.is_empty();
            let close_line = if busy_miss {
                None
            } else {
                close_miss.as_ref().map(|suggest| {
                    ljos_cli::word_rank::no_close_line_with(&asked, suggest.as_deref())
                })
            };
            // A shorter search would miss too when the store is empty, so
            // that page names remember. A store that already holds a lesson
            // names a shorter query instead.
            let empty_store = !busy_miss
                && hits.is_empty()
                && close_line.is_none()
                && !unrelated
                && ljos_cli::nothing_stored();
            if porcelain {
                ljos_cli::emit_raw!("{}", ljos_cli::search_porcelain(&hits, &id_space));
            } else if json {
                let relevant = (!busy_miss && floor_emptied)
                    .then(|| ljos_cli::word_rank::no_relevant_line(&asked));
                let empty = if busy_miss {
                    None
                } else {
                    relevant
                        .as_deref()
                        .or(close_line.as_deref())
                        .or(unrelated.then_some(ljos_cli::NOTHING_RELEVANT))
                };
                let suggestion = if busy_miss {
                    None
                } else if empty_store {
                    Some(ljos_cli::scan::store_lesson_command(&asked))
                } else if floor_emptied {
                    Some(ljos_cli::word_rank::min_score_off_command(&asked))
                } else if hits.is_empty() {
                    close_miss
                        .clone()
                        .unwrap_or_else(|| ljos_cli::word_rank::shorter_search(&asked))
                } else {
                    None
                };
                ljos_cli::tell_raw!(
                    "{}",
                    ljos_cli::search_json_receipts_stored(
                        &hits,
                        Some(&ranking),
                        empty,
                        suggestion.as_deref(),
                        &id_space,
                        &receipt_rows,
                    )
                );
            } else if busy_miss {
                ljos_cli::say_search_rank(&ranking, &hits);
            } else {
                ljos_cli::say_search_rank(&ranking, &hits);
                if floor_emptied {
                    let page = ljos_cli::scan::for_reader(
                        &ljos_cli::scan::no_relevant_page(&asked, Width::stdout()),
                        human_color(),
                    );
                    ljos_cli::emit_raw!("{page}");
                } else if let Some(line) = close_line {
                    let mut page = ljos_cli::scan::wrap_for(&line, Width::stdout());
                    if !page.ends_with('\n') {
                        page.push('\n');
                    }
                    ljos_cli::emit_raw!("{}", ljos_cli::scan::for_reader(&page, human_color()));
                } else if empty_store {
                    let page = ljos_cli::scan::for_reader(
                        &ljos_cli::scan::empty_store_page(&asked, Width::stdout()),
                        human_color(),
                    );
                    ljos_cli::emit_raw!("{page}");
                } else if hits.is_empty() && unrelated {
                    ljos_cli::tell_raw!("{}", ljos_cli::NOTHING_RELEVANT);
                } else {
                    let page = ljos_cli::without_raw_rows(&ljos_cli::scan::for_reader(
                        &ljos_cli::format_search_stored_with_flags_and_claims(
                            &hits,
                            matched,
                            capped,
                            explain,
                            &asked,
                            ranking.mode != "lexical",
                            &id_space,
                            &rerun_flags,
                            ticket_claims.as_ref(),
                            Width::stdout(),
                        ),
                        human_color(),
                    ));
                    ljos_cli::emit_raw!("{page}");
                }
            }
            if explain && busy_words && !json && !porcelain {
                let wait = ljos_cli::search_busy_wait().as_secs();
                let mut page = ljos_cli::scan::wrap_for(
                    &ljos_cli::busy_fallback_reading(wait),
                    Width::stdout(),
                );
                if !page.ends_with('\n') {
                    page.push('\n');
                }
                ljos_cli::emit_raw!("{}", ljos_cli::scan::for_reader(&page, human_color()));
            }
            if busy_miss {
                std::process::exit(1);
            }
        }
        Cmd::Evidence { args } => match args.split_first() {
            Some((verb, rest)) if verb == "record" => {
                // The `--` in front of the command can reach this list.
                let argv = match rest {
                    [dash, command @ ..] if dash == "--" => command,
                    _ => rest,
                };
                let cwd = ljos_cli::process_cwd()
                    .context("evidence record: the working directory is not readable")?;
                let run =
                    ljos_cli::gates::record_evidence(argv, &cwd).map_err(anyhow::Error::msg)?;
                match &run.path {
                    Some(path) => ljos_cli::tell!(
                        "evidence: recorded a passing run on {} in {}",
                        run.sha,
                        path.display()
                    ),
                    None => {
                        ljos_cli::say!(
                            "evidence: the command exited {}, so no run was recorded on {}",
                            run.exit,
                            run.sha
                        );
                        std::process::exit(if run.exit > 0 { run.exit } else { 1 });
                    }
                }
            }
            Some((accession, [])) => {
                let said = run_captured("deedar", &["evidence", accession])
                    .map_err(|err| ljos_cli::deed_id_refusal("evidence", accession, err))?;
                ljos_cli::tell_raw!("{}", ljos_cli::evidence_here(&said.stdout));
            }
            _ => bail!("evidence: pass one deed accession, or `record -- COMMAND`"),
        },
        Cmd::Record { cmd } => match cmd {
            RecordCmd::Check {
                tracker: Some(root),
                ..
            } => {
                let report = ljos_cli::record::check_tracker(&root)?;
                ljos_cli::tell_raw!("{}", ljos_cli::record::format_tracker_report(&report));
                if !report.bad.is_empty() {
                    std::process::exit(1);
                }
            }
            RecordCmd::Check { dir, tracker: None } => {
                let dir = dir.context("record check: name a directory, or --tracker ROOT")?;
                let report = ljos_cli::record::check_dir(&dir)?;
                ljos_cli::tell_raw!("{}", ljos_cli::record::format_check_report(&report));
            }
        },
        Cmd::Current { accession } => {
            let said = run_captured("deedar", &["current", &accession])
                .map_err(|err| ljos_cli::deed_id_refusal("current", &accession, err))?;
            ljos_cli::tell_raw!("{}", said.stdout);
            ljos_cli::say_raw!("{}", said.stderr);
        }
        Cmd::Deed {
            issue,
            show,
            out,
            add,
            remove,
            ticket,
            porcelain,
        } => {
            if let Some(accession) = show {
                let read = ljos_cli::deed_bytes::read_deed(&accession)?;
                match out {
                    Some(path) => {
                        #[expect(
                            clippy::disallowed_methods,
                            reason = "writes a file that is not a git hook"
                        )]
                        std::fs::write(&path, &read.bytes)
                            .with_context(|| format!("deed: could not write {}", path.display()))?;
                        ljos_cli::tell!(
                            "wrote {} bytes of {} to {} (sha256:{})",
                            read.bytes.len(),
                            read.accession,
                            path.display(),
                            read.sha256
                        );
                    }
                    None => write_deed_bytes(&read.bytes)?,
                }
            } else if !remove.is_empty() {
                let ticket = ticket
                    .as_deref()
                    .or(issue.as_deref())
                    .context("deed: name the issue to drop it from")?;
                stop_ticket(ticket);
                for a in &remove {
                    let said = uncite_deed(ticket, a)?;
                    if porcelain {
                        ljos_cli::emit!("{a}");
                        ljos_cli::say_raw!("{said}");
                    } else {
                        ljos_cli::tell_raw!("{said}");
                    }
                }
                let persisted = ljos_cli::persist_tracker(ticket, "removed a deed citation");
                if porcelain {
                    ljos_cli::say_raw!("{persisted}");
                } else {
                    ljos_cli::tell_raw!("{persisted}");
                }
            } else if add.is_empty() {
                let issue = issue.as_deref().context("deed: an issue is required")?;
                stop_ticket(issue);
                if porcelain {
                    let said = run_captured("vissue", &["deed", issue])?;
                    for line in said.stdout.lines() {
                        if let Some(id) = line.strip_prefix("  ") {
                            let id = id.trim();
                            if !id.is_empty() {
                                ljos_cli::emit!("{id}");
                            }
                        }
                    }
                    ljos_cli::say_raw!("{}", said.stdout);
                    ljos_cli::say_raw!("{}", said.stderr);
                } else {
                    run("vissue", &["deed", issue])?;
                }
            } else {
                let issue = issue.as_deref().context("deed: an issue is required")?;
                stop_ticket(issue);
                let mut cited = Vec::with_capacity(add.len());
                for a in &add {
                    cited.push(ljos_cli::resolve_deed(a)?);
                }
                let mut argv = vec!["deed".to_string(), issue.to_string()];
                for id in &cited {
                    argv.push("--add".into());
                    argv.push(id.clone());
                }
                let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
                if porcelain {
                    let said = run_captured("vissue", &refs)?;
                    for id in &cited {
                        ljos_cli::emit!("{id}");
                    }
                    ljos_cli::say_raw!("{}", said.stdout);
                    ljos_cli::say_raw!("{}", said.stderr);
                    ljos_cli::say_raw!("{}", ljos_cli::persist_tracker(issue, "cited a deed"));
                } else {
                    run("vissue", &refs)?;
                    ljos_cli::tell_raw!("{}", ljos_cli::persist_tracker(issue, "cited a deed"));
                }
            }
        }
        Cmd::Table {
            issue,
            add,
            name,
            show,
            version,
            csv: _,
            json,
            verbose,
        } => {
            stop_ticket(&issue);
            if let Some(file) = add {
                let added = ljos_cli::table::add(&issue, &file, name.as_deref())?;
                let mut said = added.text;
                if added.wrote {
                    said.push_str(&ljos_cli::persist_tracker(&issue, &added.verb));
                }
                ljos_cli::tell_raw!("{}", render_write(&said, git_detail(verbose), false, None));
            } else if let Some(name) = show {
                let (version, read) = ljos_cli::table::show(&issue, &name, version)?;
                if json {
                    ljos_cli::emit_raw!(
                        "{}",
                        ljos_cli::table::as_json(&issue, &version, &read.bytes)?
                    );
                } else {
                    write_deed_bytes(&read.bytes)?;
                }
            } else {
                ljos_cli::tell_raw!("{}", ljos_cli::table::list(&issue, json)?);
            }
        }
        Cmd::OpenPanel {
            prompt_file,
            log,
            cwd,
            session: _,
        } => {
            let prompt = std::fs::read_to_string(&prompt_file)
                .with_context(|| format!("read {}", prompt_file.display()))?;
            ljos_cli::tell_raw!(
                "{}",
                ljos_cli::open_decision_panel(&prompt, cwd.as_deref(), &log)?
            );
        }
        Cmd::File {
            title,
            from,
            parent,
            top,
            project,
            kind,
            type_checked: _,
            tags,
            priority,
            body,
            options,
            quorum,
            deadline,
            porcelain: _,
            verbose,
            json,
            encrypt,
            scope,
        } => {
            // The same seat line `ljos remember` prints. A seat taken from
            // the most recent write that is still the fallback, and the
            // commit line alone does not say to name one. Row types were
            // settled before this, so a refusal never reaches it.
            ljos_cli::seat_resolve::announce_named_unknown(&ljos_cli::whoami());
            if let Some(_from) = from {
                let rows = from_rows
                    .take()
                    .expect("file --from rows are read before the seat notice");
                if let Some(parent) = parent.as_deref() {
                    stop_ticket(parent);
                }
                let defaults = ljos_cli::bulk_file::Defaults {
                    project,
                    parent,
                    kind,
                    tags,
                    priority,
                };
                // A row with no parent of its own is placed as `ljos file`
                // places one, under the held issue.
                let skip =
                    top || defaults.parent.is_some() || rows.iter().all(|row| row.parent.is_some());
                let hold = file_hold(skip)?;
                let (placed, mut notes) =
                    ljos_cli::bulk_file::place_rows(&rows, &defaults, top, hold.held)?;
                if let Some(id) = hold.dropped {
                    notes.insert(
                        0,
                        format!("held issue {id} is gone; rows with no parent are filed at the top of their project\n"),
                    );
                } else if let Some(id) = hold.other_tracker {
                    notes.insert(
                        0,
                        format!("held issue {id} is on another tracker; rows with no parent are filed at the top of their project\n"),
                    );
                }
                let filed = ljos_cli::bulk_file::file_rows(&placed, &defaults)?;
                notes.extend(ljos_cli::bulk_file::unnamed_source_lines(
                    &placed,
                    &filed.row_projects,
                ));
                ljos_cli::seat_resolve::note_seat_write(&ljos_cli::seat_name());
                for id in &filed.ids {
                    ljos_cli::emit!("{id}");
                }
                let mut rest = notes.concat();
                let _ = std::fmt::Write::write_fmt(
                    &mut rest,
                    format_args!(
                        "filed {} tickets in {}\n",
                        filed.ids.len(),
                        filed.projects.join(", ")
                    ),
                );
                rest.push_str(&filed.persisted);
                if !git_detail(verbose) {
                    rest = ljos_cli::without_routine_git(&rest);
                }
                ljos_cli::say_raw!("{rest}");
                return Ok(());
            }
            let title = title.unwrap_or_default();
            if let Some(parent) = parent.as_deref() {
                stop_ticket(parent);
            }
            if let Some(d) = &deadline {
                chrono::DateTime::parse_from_rfc3339(d.trim())
                    .map_err(|e| anyhow::anyhow!("--deadline {d:?} is not RFC 3339: {e}"))?;
            }
            let body = ljos_cli::body_with_options(body, &options.into_iter().collect::<Vec<_>>())?;
            let named_parent = parent.is_some();
            let named_project = project.is_some();
            // `--top` and `--parent` are a parent the seat chose. Only the
            // plain command asks what this conversation holds.
            let FileHold {
                held,
                dropped,
                other_tracker,
            } = file_hold(top || named_parent)?;
            let no_hold = held.is_none();
            let (parent, mut project, mut passed_over) =
                ljos_cli::file_placement(top, parent, project, held);
            if project.is_none()
                && parent.is_none()
                && passed_over
                    .as_deref()
                    .is_some_and(|line| line.starts_with("project: "))
            {
                anyhow::bail!("{}", passed_over.unwrap_or_default().trim_end());
            }
            // A plain file with no hold and no `-p` may still name one
            // project through `LJOS_PROJECT`. The source line is printed
            // once the ticket exists.
            if project.is_none() && no_hold && !top && !named_parent && !named_project {
                if let Some(raw) = ljos_cli::env_project() {
                    if passed_over.is_none() {
                        if let Some(filed) = ljos_cli::env_project_filed() {
                            passed_over = Some(format!(
                                "project {filed}: {}\n",
                                ljos_cli::ProjectSource::LjosProject.label()
                            ));
                        }
                    }
                    project = Some(raw);
                }
            }
            let project = match project {
                Some(project) => project,
                // `--top` uses the seat default when nothing else named one.
                // The source line is stored in `passed_over` and printed once
                // the ticket exists, so a missing tracker stays one error line.
                None if top => {
                    let (name, source) = ljos_cli::seat_default_project().ok_or_else(|| {
                        anyhow::anyhow!(concat!(
                            "no project: name one with -p, or a parent with --parent, ",
                            "so run `ljos file \"TITLE\" -p NAME`."
                        ))
                    })?;
                    if passed_over.is_none() {
                        passed_over = Some(format!("project {name}: {}\n", source.label()));
                    }
                    name
                }
                // A plain file still needs a known project from the sitting,
                // config, or `LJOS_PROJECT`.
                None => anyhow::bail!(
                    "no project: name one with -p NAME, so run `ljos file \"TITLE\" -p NAME`."
                ),
            };
            let qd = match (quorum, deadline.as_deref()) {
                (Some(n), Some(d)) => Some((n, d)),
                _ => None,
            };
            let created = ljos_cli::file_issue_with_encryption(
                &project,
                parent.as_deref(),
                kind.as_deref(),
                tags.as_deref(),
                priority.as_deref(),
                body.as_deref(),
                &title,
                &ljos_cli::seat_name(),
                false,
                qd,
                encrypt,
                scope.as_deref(),
            );
            let (id, text, persisted, candidate, filed) = match created {
                Ok(parts) => parts,
                Err(err) => {
                    // A tracker that did not answer has written nothing.
                    // The id must not appear on stdout, and the status is
                    // a failure. `call_deadline::stop` already exits for
                    // the line it prints; this is the same for a line that
                    // came back as an error.
                    let raw = err.to_string();
                    if ljos_cli::call_deadline::stalled(&raw) {
                        ljos_cli::say!("{}", ljos_cli::user_fault_line(&err));
                        std::process::exit(1);
                    }
                    return Err(ticket_error(err));
                }
            };
            // `filed` is the name `vissue create` already received.
            // The gone and other-tracker lines print `ensure_at`.
            // The source line names the spelling the tracker filed.
            // `ensure_project_line` receives that same spelling.
            // A route with no source line keeps `filed`.
            let filed_spelling = if id.is_empty() {
                None
            } else {
                let fallback = passed_over
                    .as_deref()
                    .and_then(ljos_cli::source_line_project)
                    .map(str::to_string);
                if let Some(fallback) = fallback {
                    let spelled = ljos_cli::filed_project_spelling(&text, &id, &fallback);
                    if let Some(line) = passed_over.clone() {
                        passed_over = Some(ljos_cli::source_line_with_project(&line, &spelled));
                    }
                    Some(spelled)
                } else {
                    None
                }
            };
            let ensure_at = filed_spelling.as_deref().unwrap_or(filed.as_str());
            // A failure above printed nothing that says the ticket was filed.
            if !id.is_empty() {
                let source_line = passed_over
                    .as_deref()
                    .filter(|line| ljos_cli::source_line_project(line).is_some());
                if let Some(gone) = &dropped {
                    ljos_cli::say!("held issue {gone} is gone; filed at the top of {ensure_at}");
                    if let Some(line) = source_line {
                        ljos_cli::say_raw!("{line}");
                    }
                } else if let Some(id) = &other_tracker {
                    ljos_cli::say!(
                        "held issue {id} is on another tracker; filed at the top of {ensure_at}"
                    );
                    if let Some(line) = source_line {
                        ljos_cli::say_raw!("{line}");
                    }
                } else if let Some(line) = &passed_over {
                    ljos_cli::say_raw!("{line}");
                }
            }
            let mut rest = ljos_cli::ensure_project_line(&text, ensure_at);
            if let (Some((n, d)), false) = (qd, id.is_empty()) {
                let note = format!("{}{n} by {}", ljos_cli::reap::QUORUM_NOTE, d.trim());
                let _ = std::fmt::Write::write_fmt(
                    &mut rest,
                    format_args!("{id}: {note}; `ljos reap --apply` lapses it past the deadline\n"),
                );
            }
            rest.push_str(&persisted);
            match candidate {
                Ok(said) => rest.push_str(&said),
                Err(e) => ljos_cli::say!("ljos file: {e:#}"),
            }
            if !id.is_empty() && parent.is_none() {
                let _ = std::fmt::Write::write_fmt(
                    &mut rest,
                    format_args!("next: `ljos sitting {id}` starts work.\n"),
                );
            }
            let detail = git_detail(verbose);
            // The id is the only line on stdout, so `ID=$(ljos file ...)`
            // captures the id the docs name. The heading and the path go
            // to stderr. A commit that landed is printed with `--verbose`.
            // A refusal is still one sentence. `--json` keeps the commit
            // and sync lines in fields. `--porcelain` is the same as the
            // plain id.
            if !id.is_empty() {
                ljos_cli::seat_resolve::note_seat_write(&ljos_cli::seat_name());
            }
            if json {
                let text = if detail {
                    rest.clone()
                } else {
                    ljos_cli::without_routine_git(&rest)
                };
                ljos_cli::emit_raw!(
                    "{}",
                    ljos_cli::format_rendered_json(
                        &text,
                        &rest,
                        (!id.is_empty()).then_some(id.as_str())
                    )
                );
            } else {
                if !detail {
                    rest = ljos_cli::without_routine_git(&rest);
                }
                if !id.is_empty() {
                    ljos_cli::emit!("{id}");
                }
                ljos_cli::say_raw!("{rest}");
            }
        }
        Cmd::Options { issue, options } => {
            stop_ticket(&issue);
            ljos_cli::tell_raw!("{}", ljos_cli::append_issue_options(&issue, &[options])?);
        }
        Cmd::Note {
            words,
            file: Some(file),
            title,
            kind,
            refuse_trim,
            verbose,
            json,
            quiet,
        } => {
            let (issue, inferred) = long_note_target(&words)?;
            note_long(
                &ljos_cli::long_note::Request {
                    issue: &issue,
                    file: &file,
                    body: None,
                    title: title.as_deref(),
                    kind: kind.as_deref(),
                    refuse_trim,
                },
                inferred,
                (verbose, json, quiet),
            )?;
        }
        Cmd::Note {
            words,
            verbose,
            json,
            quiet,
            ..
        } => {
            let (issue, text, inferred) = note_target(&words)?;
            // Text past a tracker note's caps is kept whole as a long note
            // with a stub on the logbook, never refused or dropped.
            if let Some(why) = ljos_cli::note_overflow(&text) {
                note_long(
                    &ljos_cli::long_note::Request {
                        issue: &issue,
                        file: "-",
                        body: Some(&text),
                        title: None,
                        kind: None,
                        refuse_trim: false,
                    },
                    inferred,
                    (verbose, json, quiet),
                )?;
                // An encoded run is refused inside note_long. The line is
                // printed only once the page and the stub are stored.
                ljos_cli::say!("note: {why}, so it is kept as a long note beside the ticket");
            } else {
                // A product checkout is not a tracker. `vissue note` would
                // create one there when the id is missing.
                ljos_cli::refuse_product_init(&issue)?;
                stop_ticket(&issue);
                // The note is the tracker write. Reconciling a claim the
                // graph did not take waits until that write has landed, and
                // only for a short bound. The tracker prints `{id}: noted`.
                // A pin that refuses the signature is part of that
                // confirmation: the note was stored unsigned. The mismatch
                // names the machine, the seat and the pin row, and the pin
                // is not replaced. A second `noted on` line used to follow
                // the confirmation.
                // Text that starts with a dash goes after `--`, so vissue
                // does not read it as a flag.
                let guard: &[&str] = if text.starts_with('-') { &["--"] } else { &[] };
                let mut argv = vec!["note", issue.as_str()];
                argv.extend(guard);
                argv.push(text.as_str());
                let captured = ljos_cli::run_for("vissue", &argv, ljos_cli::tracker_verb_wait())?;
                ljos_cli::say_raw!("{}", captured.stderr);
                warn_other_sitting(&issue, quiet, inferred, false);
                let mut said = format!("{issue}: noted\n");
                said.push_str(&ljos_cli::retry_pending_claim(&issue));
                if let Some(line) = ljos_cli::assist_note_line(&issue) {
                    said.push_str(&line);
                }
                // The note is already stored. A signing-key mismatch stays
                // in this success text, including `--json` and the MCP
                // tool text, and does not replace the pin. The same text
                // says the note was stored unsigned.
                let signed = ljos_cli::ballot_sig::note_sign_report(&issue);
                said.push_str(&signed.text);
                said.push_str(&ljos_cli::persist_tracker(&issue, "noted"));
                ljos_cli::stamp_note_seat(&issue);
                ljos_cli::seat_resolve::note_seat_write(&ljos_cli::seat_name());
                ljos_cli::tell_raw!(
                    "{}",
                    render_note_write(&said, git_detail(verbose), json, signed.mismatch.as_ref())
                );
            }
        }
        Cmd::Slot {
            issue,
            seat,
            model,
            run,
            key,
        } => {
            ljos_cli::tell_raw!(
                "{}",
                ljos_cli::slot::write(&issue, &seat, &model, &run, &key)?
            );
            ljos_cli::tell_raw!("{}", ljos_cli::persist_tracker(&issue, "slotted"));
        }
        Cmd::Log { seat } => ljos_cli::tell_raw!("{}", ljos_cli::tracker_log(Some(&seat))?),
        Cmd::Usage { since } => ljos_cli::tell_raw!("{}", ljos_cli::tracker_usage(&since)?),
        Cmd::Digest { since, json, mark } => {
            // A value the digest cannot read is a usage error: one line, exit 2.
            if since
                .as_deref()
                .is_some_and(|raw| !ljos_cli::digest::since_reads(raw))
            {
                ljos_cli::say!("{}", ljos_cli::digest::SINCE_LINE);
                std::process::exit(USAGE_STATUS);
            }
            ljos_cli::emit_raw!(
                "{}",
                ljos_cli::digest::digest_cli(since.as_deref(), json, mark, Width::stdout())?
            );
        }
        Cmd::Send {
            words,
            group,
            interrupt,
            issue,
            new_seat,
        } => {
            let (seat, text) = if group.is_some() {
                (None, words.join(" "))
            } else {
                let mut words = words;
                if words.is_empty() {
                    bail!("send: name a seat and the message");
                }
                let seat = words.remove(0);
                (Some(seat), words.join(" "))
            };
            let run = send_run(group.as_deref(), seat.as_deref());
            exit_on_empty_text("send", &run, &text);
            ljos_cli::tell_raw!(
                "{}",
                ljos_cli::mail::send(&ljos_cli::mail::Send {
                    seat: seat.as_deref(),
                    group: group.as_deref(),
                    text: &text,
                    interrupt,
                    issue: issue.as_deref(),
                    new_seat,
                })?
            );
        }
        Cmd::Inbox { all, sync } => {
            ljos_cli::tell_raw!("{}", ljos_cli::mail::inbox_sync(all, sync.as_deref())?)
        }
        Cmd::Read { id } => ljos_cli::tell_raw!("{}", ljos_cli::mail::read(&id)?),
        Cmd::Reply {
            id,
            text,
            interrupt,
        } => {
            let text = text.join(" ");
            if !id.trim().is_empty() {
                exit_on_empty_text("reply", &reply_run(id.trim()), &text);
            }
            ljos_cli::tell_raw!("{}", ljos_cli::mail::reply(&id, &text, interrupt)?)
        }
        Cmd::Group { name, add, remove } => {
            ljos_cli::tell_raw!("{}", ljos_cli::mail::group(&name, &add, &remove)?)
        }
        Cmd::Wake {
            seat,
            command,
            webhook,
            key_file,
            key_env,
            timeout,
            clear,
            fire,
            from,
            msg,
            issue,
            interrupt,
        } => {
            let seat = seat.unwrap_or_else(ljos_cli::seat_name);
            let said = if let Some(command) = command {
                match ljos_cli::wake::set_command(&seat, &command, timeout) {
                    Err(err) if err.to_string().contains("no larger than") => {
                        refuse_usage(err);
                    }
                    other => other?,
                }
            } else if let Some(url) = webhook {
                ljos_cli::wake::set_webhook(&seat, &url, key_file.as_deref(), key_env.as_deref())?
            } else if clear {
                ljos_cli::wake::clear(&seat)?
            } else if fire {
                ljos_cli::wake::fire(&ljos_cli::wake::Event {
                    seat,
                    from: from.unwrap_or_else(ljos_cli::seat_name),
                    msg: msg.unwrap_or_default(),
                    issue,
                    interrupt,
                    // Push mode fills this after the sealed log is committed.
                    commit: None,
                })?
            } else {
                ljos_cli::wake::show(&seat)
            };
            ljos_cli::tell_raw!("{said}");
        }
        Cmd::Block {
            issue,
            also,
            on,
            off,
        } => {
            stop_ticket(&issue);
            for id in &also {
                stop_ticket(id);
            }
            if let Some(id) = &on {
                stop_ticket(id);
            }
            let said = if !also.is_empty() {
                let mut out = String::new();
                for id in &also {
                    out.push_str(&ljos_cli::block_edge(&issue, id, false)?);
                }
                out
            } else {
                match (on, off) {
                    (Some(on), None) => ljos_cli::block_edge(&issue, &on, false)?,
                    (None, Some(off)) => ljos_cli::block_edge(&issue, &off, true)?,
                    _ => bail!("block: pass --on ID to add an edge, or --off ID to drop one"),
                }
            };
            ljos_cli::tell_raw!("{said}");
        }
        Cmd::Parent { issue, parent } => {
            stop_ticket(&issue);
            stop_ticket(&parent);
            ljos_cli::tell_raw!("{}", ljos_cli::reparent_issue(&issue, &parent)?);
        }
        Cmd::Show {
            issue,
            long: Some(which),
            ..
        } => {
            ljos_cli::emit_raw!(
                "{}",
                ljos_cli::long_note::show(&issue, Some(which.as_str()).filter(|w| !w.is_empty()))?
            );
        }
        Cmd::Notes {
            cmd:
                Some(NotesCmd::Import {
                    dir,
                    ticket,
                    dry_run,
                }),
            ..
        } => {
            stop_ticket(&ticket);
            let done = ljos_cli::long_note::import(&dir, &ticket, dry_run)?;
            ljos_cli::tell_raw!("{}", done.text);
            if done.refused > 0 {
                std::process::exit(1);
            }
        }
        Cmd::Notes {
            cmd: None,
            issue,
            json,
        } => {
            let issue = match issue {
                Some(issue) => issue,
                None => ljos_cli::held_issue()
                    .ok_or_else(|| anyhow::anyhow!("{}", ljos_cli::NO_OPEN_SITTING))?,
            };
            ljos_cli::tell_raw!("{}", ljos_cli::long_note::list(&issue, json)?);
        }
        Cmd::Show {
            issue,
            json,
            all,
            secrets,
            ..
        } => {
            if secrets {
                stop_ticket(&issue);
                let said = ljos_cli::show_with_secrets(&issue, json).map_err(show_error)?;
                ljos_cli::tell_raw!("{said}");
                return Ok(());
            }
            let said = ljos_cli::show_memory::show_any(&issue, json, all, Width::stdout())
                .map_err(show_error)?;
            if json {
                ljos_cli::tell_raw!("{said}");
            } else {
                ljos_cli::tell_raw!("{}", ljos_cli::scan::for_reader(&said, human_color()));
            }
        }
        Cmd::Ready(args) | Cmd::List(args) => print_ready(args)?,
        Cmd::Claims {
            mine,
            stale,
            days,
            json,
            by,
            agent,
            project,
            args,
        } => {
            // The words after the known flags go to `vissue claims`.
            // `claims_usage_line` checked them before this match, ahead of the
            // missing-tracker exit.
            // The forward below sends `args`.
            if mine {
                if json {
                    bail!("claims: --json is for --stale");
                }
                ljos_cli::tell_raw!("{}", ljos_cli::quiet_claims::list_mine()?);
                return Ok(());
            }
            if stale {
                ljos_cli::tell_raw!("{}", ljos_cli::quiet_claims::list_stale(days, json)?);
                return Ok(());
            }
            if days.is_some() {
                bail!("claims: --days is for --stale");
            }
            // Extra words stay on the vissue binary, which has flags this
            // command forwards. With none, the age is counted here from the
            // claim instant. The binary subtracts calendar dates.
            if args.is_empty() {
                ljos_cli::tell_raw!(
                    "{}",
                    ljos_cli::claims_view(by.or(agent).as_deref(), project.as_deref(), json)?
                );
                return Ok(());
            }
            // vissue names the holder filter `--by`; `--agent` is ljos's word.
            let mapped = claims_forward_words(&args);
            let mut argv = vec!["claims".to_string()];
            if json {
                argv.push("--json".to_string());
            }
            if let Some(name) = by.or(agent) {
                argv.push("--by".to_string());
                argv.push(name);
            }
            if let Some(project) = project {
                argv.push("--project".to_string());
                argv.push(project);
            }
            argv.extend(mapped);
            let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
            run("vissue", &refs)?;
        }
        Cmd::Recall {
            issue,
            json,
            no_graph,
        } => {
            ljos_cli::config_diag::emit();
            let trimmed = issue.trim();
            if trimmed.is_empty() {
                ljos_cli::say!("recall: the issue id is empty, so run `ljos recall proj-1a2b`.");
                std::process::exit(USAGE_STATUS);
            }
            if !looks_like_ticket_id(trimmed) {
                ljos_cli::say!(
                    "recall: that text is not a ticket id, so run `ljos search \"<words>\"`."
                );
                std::process::exit(USAGE_STATUS);
            }
            stop_ticket(&issue);
            ljos_cli::log_recall("recall", &issue);
            let width = page_width(json);
            let said = ljos_cli::tracker_recall(&issue, width).map_err(ticket_error)?;
            ljos_cli::say_raw!("{}", ljos_cli::without_raw_rows(&said.stderr));
            let memories = ljos_cli::recall_for_command(&issue, width)?;
            let code = if no_graph {
                String::new()
            } else {
                ljos_cli::graphify::recall_section(&issue, width)
            };
            let ranking = ljos_cli::ranking_now();
            if json {
                ljos_cli::emit_raw!(
                    "{}",
                    ljos_cli::recall_json(&format!("{memories}{code}"), ranking.as_ref())
                );
            } else {
                if let Some(ranking) = ranking.as_ref() {
                    ljos_cli::say_ranking(ranking);
                }
                let page = format!("{}{memories}{code}", said.stdout);
                let page =
                    ljos_cli::without_raw_rows(&ljos_cli::scan::for_reader(&page, human_color()));
                ljos_cli::emit_raw!("{page}");
            }
        }
        Cmd::Reap { idle, apply } => {
            let window = match ljos_cli::reap::parse_reap_idle(&idle) {
                Ok(window) => window,
                Err(err) if duration_usage(&err) => refuse_usage(err),
                Err(err) => return Err(err),
            };
            ljos_cli::tell_raw!("{}", ljos_cli::reap::reap(window, apply)?)
        }
        Cmd::Vote {
            issue,
            choice,
            confidence,
            used,
            expect,
            as_persona,
            jev,
            withdraw,
            against,
            child,
        } => {
            if let Some(confidence) = confidence {
                unit_interval("vote", "--confidence", confidence);
            }
            stop_ticket(&issue);
            let against_note = if let Some(reason) =
                against.as_deref().map(str::trim).filter(|s| !s.is_empty())
            {
                let id = ljos_cli::against_child(&issue, child.as_deref())?;
                Some((reason.to_string(), id))
            } else if child.is_some() {
                bail!(
                    "vote: `--child` belongs to a no ballot. Pass `--against REASON --child ID`. Nothing was cast"
                );
            } else {
                None
            };
            let choice = if against_note.is_some() {
                Some("no".to_string())
            } else {
                choice
            };
            match choice {
                None if withdraw => {
                    let who = ljos_cli::ballot_voter_on(&issue, as_persona.as_deref())?;
                    ljos_cli::tell_raw!("{}", ljos_cli::undo::withdraw_ballot(&issue, &who)?);
                }
                None if jev => {
                    let name = as_persona.as_deref().unwrap_or_default();
                    let cast = ljos_cli::panel_gate::claim_session_ballot(&issue, name)?;
                    match ljos_cli::jev_vote(name, &issue)? {
                        ljos_cli::JevVote::Cast(b) => {
                            cast.keep();
                            let voter = if b.model.is_empty() {
                                name.to_string()
                            } else {
                                ljos_cli::judge_voter(&b.model)
                            };
                            ljos_cli::tell!(
                                "{voter}: cast {} for {name} at confidence {:.2}",
                                b.choice,
                                b.confidence
                            );
                            ljos_cli::tell_raw!(
                                "{}",
                                ljos_cli::hook_timed("vote_persist", || {
                                    ljos_cli::persist_tracker(&issue, "ballot cast")
                                })
                            );
                        }
                        ljos_cli::JevVote::Escalated(b) => {
                            drop(cast);
                            ljos_cli::tell!(
                            "{name}: Jev leaned {} at confidence {:.2}, under the {:.2} cut; not cast.",
                            b.choice, b.confidence, b.escalate_below
                        );
                            let persona = ljos_cli::personas_from_pack()
                                .unwrap_or_default()
                                .into_iter()
                                .find(|p| p.name == name);
                            match persona.as_ref().and_then(|p| ljos_cli::hand_ballot(p, &issue)) {
                            Some(pane) => ljos_cli::tell!(
                                "  {name} reasons in its own session in {pane}; then `ljos consensus {issue}`"
                            ),
                            None => ljos_cli::tell!("Start a subagent from `ljos brief {name} {issue}`"),
                        }
                            ljos_cli::tell_raw!(
                                "{}",
                                ljos_cli::persist_tracker(&issue, "escalated a ballot")
                            );
                        }
                    }
                }
                Some(raw) => {
                    let choice = ljos_cli::ballot_choice(&raw);
                    ljos_cli::choice_is_storable(&raw, &choice)?;
                    let who = ljos_cli::ballot_voter_on(&issue, as_persona.as_deref())?;
                    let cast = ljos_cli::hook_timed("vote_claim", || {
                        ljos_cli::panel_gate::claim_session_ballot(&issue, &who)
                    })?;
                    let used = used
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or("none");
                    let mut args = vec![
                        "vote".to_string(),
                        issue.clone(),
                        "--for".into(),
                        choice,
                        "--used".into(),
                        used.to_string(),
                    ];
                    if let Some(p) = confidence {
                        args.push("--confidence".into());
                        args.push(format!("{p}"));
                    }
                    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
                    ljos_cli::hook_timed("vote_cast", || run_as("vissue", &refs, Some(&who)))?;
                    // Read the ballot back: only the tracker is proof it exists.
                    let rows: Vec<serde_json::Value> =
                        ljos_cli::hook_timed("vote_readback", || {
                            ljos_cli::raw_ballot_rows(&issue).unwrap_or_default()
                        });
                    if !ljos_cli::tracker_holds_ballot(&rows, &who, &args[3]) {
                        bail!(
                        "the tracker does not hold a ballot from {who} for {} on {issue}: nothing was cast",
                        args[3]
                    );
                    }
                    ljos_cli::tell!("recorded on the tracker: {who} for {} on {issue}", args[3]);
                    cast.keep();
                    // Every ballot, a persona's included, is signed and bound to
                    // this connection. The count reads the drawer: each voter
                    // name once, and that name's newest ballot.
                    match ljos_cli::hook_timed("vote_sign", || {
                        ljos_cli::ballot_sig::sign_ballot(&issue, &who, &args[3])
                    }) {
                        Ok(said) => ljos_cli::tell_raw!("{said}"),
                        Err(e) => ljos_cli::say!("ljos vote: {e:#}"),
                    }
                    if let Some(expect) = expect.as_deref().map(str::trim).filter(|e| !e.is_empty())
                    {
                        write_prediction(&issue, &who, expect).with_context(|| {
                            format!("ballot cast; forecast for {who} was not recorded")
                        })?;
                        ljos_cli::tell!("forecast recorded for {who}");
                    }
                    ljos_cli::tell_raw!("{}", ljos_cli::persist_tracker(&issue, "ballot cast"));
                    if let Some((reason, child_id)) = &against_note {
                        let note = format!("{who}: against: {reason} (child {child_id})");
                        run_as("vissue", &["note", &issue, &note], Some(&who))?;
                        ljos_cli::tell!(
                        "no ballot linked to child {child_id}. {issue} stays open while {child_id} is open. After `ljos finish {child_id} --close`, a later `ljos vote {issue} --for OPTION --used none --as {who}` replaces this ballot, then `ljos consensus {issue}`."
                    );
                    }
                }
                None => ljos_cli::tell_raw!("{}", ljos_cli::panel_gate::tally_report(&issue)?),
            }
        }
        Cmd::Brief { name, issue } => {
            ljos_cli::panel_gate::note_tracker_read(&issue);
            ljos_cli::emit_raw!("{}", brief(&name, &issue)?);
        }
        Cmd::Timeline { issue, limit, json } => {
            ljos_cli::panel_gate::note_tracker_read(&issue);
            if json {
                ljos_cli::emit_raw!("{}", ljos_cli::timeline_json(&issue, limit)?);
            } else {
                let page = ljos_cli::scan::for_reader(
                    &timeline(&issue, limit, Width::stdout())?,
                    human_color(),
                );
                ljos_cli::emit_raw!("{page}");
            }
        }
        Cmd::Panel {
            issue,
            run_issue,
            out,
            jev,
            harness,
            designers,
            dry_run,
            cloud,
        } => {
            if cloud {
                if issue == "run" || run_issue.is_some() {
                    bail!(
                        "panel --cloud writes one prompt file per persona for one issue; it does not spawn"
                    );
                }
                ljos_cli::tell_raw!("{}", ljos_cli::panel_cloud::panel_cloud(&issue, &out)?);
            } else if issue == "run" {
                let issue = run_issue.context("`ljos panel run` needs an issue")?;
                ljos_cli::tell_raw!(
                    "{}",
                    ljos_cli::panel_gate::panel_run(
                        &issue,
                        harness.as_deref(),
                        designers,
                        dry_run
                    )?
                );
            } else if run_issue.is_some() {
                bail!("panel: one issue, or `ljos panel run ISSUE`");
            } else if jev {
                ljos_cli::tell_raw!("{}", ljos_cli::panel_jev(&issue, &out)?);
                ljos_cli::tell_raw!("{}", ljos_cli::persist_tracker(&issue, "panel through Jev"));
            } else {
                ljos_cli::tell_raw!("{}", panel(&issue, &out)?);
            }
        }
        Cmd::Persona {
            name,
            anchor,
            view,
            about,
            runner,
            replace,
            check,
            retire,
        } => {
            closed_unit("persona", "--anchor", anchor);
            if retire {
                ljos_cli::tell_raw!("{}", ljos_cli::retire_persona(&name, replace)?);
                ljos_cli::refresh_agents();
                return Ok(());
            }
            let persona = Persona {
                name,
                anchor,
                view: view.unwrap_or_default(),
                entities: about,
                runner,
            };
            let how = if replace {
                PersonaWrite::Replace
            } else {
                PersonaWrite::Define
            };
            if check {
                ljos_cli::tell_raw!("{}", ljos_cli::check_persona(&persona, how)?);
                return Ok(());
            }
            let body = write_persona_as(&persona, how)?;
            ljos_cli::tell!("{}", write_ack(&body, false));
            ljos_cli::refresh_agents();
        }
        Cmd::Upgrade { version, dir, only } => {
            ljos_cli::tell_raw!(
                "{}",
                ljos_cli::upgrade::upgrade(version.as_deref(), dir.as_deref(), only.as_deref())?
            );
        }
        Cmd::Supervise {
            name,
            harness,
            restart,
            max_restarts,
            window,
            exit,
            at,
            failures,
            cwd,
            script,
        } => {
            let restart = ljos_cli::plugin::Restart::parse(&restart).with_context(|| {
                format!(
                    "restart{}: permanent, transient, or temporary",
                    spaced_word(restart.trim())
                )
            })?;
            let exit = ljos_cli::plugin::ExitKind::parse(&exit).ok_or_else(|| {
                anyhow::anyhow!(
                    "supervise: --exit takes clean or crash{}.",
                    not_word(exit.trim())
                )
            })?;
            let failures = failures
                .split(',')
                .filter(|s| !s.trim().is_empty())
                .map(|s| {
                    s.trim()
                        .parse::<u64>()
                        .with_context(|| failure_time_line(s.trim()))
                })
                .collect::<Result<Vec<_>>>()?;
            let mut sup = ljos_cli::plugin::Supervisor {
                child: ljos_cli::plugin::Child {
                    name: name.clone(),
                    harness: harness.clone(),
                    restart,
                    max_restarts,
                    window_secs: window,
                },
                failures,
            };
            let action = sup.on_exit(exit, at);
            let herdr = if action == ljos_cli::plugin::Action::Restart {
                ljos_cli::plugin::herdr_argv(&name, &cwd, &script)
            } else {
                Vec::new()
            };
            let decision = ljos_cli::plugin::Decision {
                action,
                harness,
                herdr,
                failures: sup.failures,
            };
            ljos_cli::emit!("{}", serde_json::to_string_pretty(&decision)?);
        }
        Cmd::Ask { name, text } => {
            ljos_cli::tell!("{}", ljos_cli::ask_persona(&name, &text.join(" "))?);
        }
        Cmd::Personas => {
            ljos_cli::tell_raw!("{}", ljos_cli::personas_listing()?);
        }
        Cmd::Agents { harness, dry_run } => {
            ljos_cli::tell_raw!(
                "{}",
                ljos_cli::format_steps(&ljos_cli::export_agents(harness.as_deref(), dry_run)?)
            );
        }
        Cmd::Statusline => {
            // A runner pipes its status JSON. At a terminal, with nothing
            // piped, reading stdin waits forever.
            if std::io::stdin().is_terminal() {
                ljos_cli::say!("{}", statusline_tty_hint());
                std::process::exit(USAGE_STATUS);
            }
            let mut input = String::new();
            let _ = std::io::Read::read_to_string(&mut std::io::stdin(), &mut input);
            ljos_cli::emit!("{}", ljos_cli::statusline(&input));
        }
        Cmd::Playbook { issue, name } => {
            stop_ticket(&issue);
            ljos_cli::tell_raw!("{}", copy_playbook(&issue, &name)?);
            ljos_cli::tell_raw!("{}", ljos_cli::persist_tracker(&issue, "bound a playbook"));
        }
        Cmd::Playbooks => {
            ljos_cli::tell_raw!("{}", format_playbooks(&playbooks_from_pack()?));
        }
        Cmd::Workflow {
            action,
            issue,
            start,
            round,
            var,
            file,
        } => run_workflow(action, issue, start, round, var, file)?,
        Cmd::Claim {
            node,
            takeover,
            assignee,
            next,
            role,
            slack,
        } => {
            let assignee = assignee_for("claim", assignee.as_deref(), false)?;
            match node.filter(|_| !next) {
                Some(node) => {
                    let node = ljos_cli::on_disk(&node);
                    stop_ticket_node(&node);
                    ljos_cli::require_ticket_to_claim(&node)?;
                    let said = if takeover {
                        ljos_cli::takeover::claim_takeover(&node, &assignee)
                    } else {
                        claim(&node, &assignee)
                    };
                    let said = match said {
                        Ok(said) => said,
                        Err(err) => {
                            ljos_cli::say!("{}", ljos_cli::user_fault_line(&err));
                            std::process::exit(1);
                        }
                    };
                    ljos_cli::tell_raw!("{said}");
                    if !takeover {
                        ljos_cli::tell_raw!("{}", ljos_cli::persist_tracker(&node, "claimed"));
                    }
                }
                None => {
                    let said = if next {
                        claim_next(&assignee, role.as_deref(), slack)?
                    } else {
                        ljos_cli::claim_first_ready(&assignee)?
                    };
                    let taken = said.split_whitespace().next().unwrap_or("").to_string();
                    ljos_cli::tell_raw!("{said}");
                    if !taken.is_empty() {
                        ljos_cli::tell_raw!("{}", ljos_cli::persist_tracker(&taken, "claimed"));
                    }
                }
            }
        }
        Cmd::Release {
            node,
            assignee,
            stale,
            days,
            yes,
            older_than,
            dry_run,
            verbose,
        } => {
            // `release HEX --assignee NAME` hands back a claim another
            // name still holds. `--stale` with an id is refused here, in
            // one line, rather than as a flag conflict.
            if stale && node.is_some() {
                bail!("release: pass an id or --stale, not both");
            }
            if stale && (older_than.is_some() || dry_run || verbose) && (days.is_some() || yes) {
                bail!("release: pass --days and --yes, or --older-than and --dry-run, not both");
            }
            if let Some(days) = days.filter(|n| *n < 0) {
                refuse_usage(format!(
                    "release: --days takes a number from 0 up, not {days}."
                ));
            }
            let quiet = (stale && older_than.is_some())
                || dry_run
                || verbose
                || (stale && days.is_none() && !yes);
            if quiet {
                if let Some(name) = assignee.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                    let seat = ljos_cli::seat_name();
                    if ljos_cli::seat_slug(name) != ljos_cli::seat_slug(&seat)
                        && !ljos_cli::same_holder(name, &seat)
                    {
                        bail!(
                            "release: --stale releases this seat's claims, and {name} is another seat"
                        );
                    }
                }
                let window = match older_than.as_deref() {
                    Some(raw) => match ljos_cli::quiet_claims::parse_older_than(raw) {
                        Ok(secs) => Some(secs),
                        Err(err) if duration_usage(&err) => refuse_usage(err),
                        Err(err) => return Err(err),
                    },
                    None => None,
                };
                ljos_cli::tell_raw!(
                    "{}",
                    ljos_cli::quiet_claims::release_quiet(
                        &ljos_cli::seat_name(),
                        window,
                        dry_run,
                        verbose,
                    )?
                );
            } else if stale {
                let assignee = assignee_for("release", assignee.as_deref(), true)?;
                ljos_cli::tell_raw!(
                    "{}",
                    ljos_cli::quiet_claims::release_stale(&assignee, days, yes)?
                );
            } else if let Some(node) = node {
                let assignee = assignee_for("release", assignee.as_deref(), true)?;
                stop_ticket_node(&node);
                let said = release(&node, &assignee)?;
                ljos_cli::tell_raw!("{said}");
                if ljos_cli::release_persists_tracker(&said) {
                    ljos_cli::tell_raw!("{}", ljos_cli::persist_tracker(&node, "released"));
                }
            } else {
                bail!("release: pass an id, or --stale");
            }
        }
        Cmd::Complete {
            node,
            status,
            gen,
            assignee,
        } => {
            let assignee = assignee_for("complete", assignee.as_deref(), false)?;
            stop_ticket_node(&node);
            ljos_cli::tell_raw!("{}", complete(&node, status.as_deref(), &assignee, gen)?)
        }
        Cmd::Cards { dir } => {
            let out = cards(&dir)?;
            if out.is_empty() {
                // `.` plus the sentence period read as the parent directory.
                let joined = if dir.is_absolute() {
                    dir.clone()
                } else {
                    ljos_cli::process_cwd()
                        .map(|cwd| cwd.join(&dir))
                        .unwrap_or_else(|_| dir.clone())
                };
                let shown = joined.canonicalize().unwrap_or(joined);
                ljos_cli::tell!(
                    "no USER.md or MEMORY.md in {}. Write them there, or pass --dir. ljos reads them and does not write them.",
                    shown.display()
                );
            } else {
                ljos_cli::tell_raw!("{out}");
            }
        }
        Cmd::Predict {
            issue,
            expect,
            as_persona,
        } => {
            stop_ticket(&issue);
            let who = ljos_cli::ballot_voter("predict", as_persona.as_deref())?;
            let body = write_prediction(&issue, &who, &expect)?;
            ljos_cli::emit!("{}", serde_json::to_string_pretty(&body)?);
        }
        Cmd::Rule {
            pattern,
            release_request,
            review_sha256,
            quote,
            at,
            via,
            verdict,
            why,
            json,
            user,
            project,
            tag,
            public,
        } => {
            let _hold = ljos_cli::policy_hold("rule", project, tag, public)?;
            let yes = ljos_cli::quoted_yes::read(quote.as_deref(), at.as_deref(), via.as_deref())?;
            if yes.is_some() && (!user || verdict != "allow" || release_request.is_some()) {
                anyhow::bail!(
                    "rule: --quote/--at/--via applies only to `ljos rule --user PATTERN --verdict allow --why REASON`"
                );
            }
            let review = release_request
                .as_deref()
                .map(release_review::Request::read)
                .transpose()?;
            let why = if let Some(request) = &review {
                if !user || verdict != "allow" || !ljos_cli::person_present() {
                    anyhow::bail!("release review requires the owner at their own terminal and a user allow rule");
                }
                request.confirm(review_sha256.as_deref().unwrap_or_default(), &pattern, &why)?
            } else {
                why
            };
            if user {
                let _review_lock = review
                    .as_ref()
                    .map(|_| release_review::Request::lock_writes())
                    .transpose()?;
                let saved = if let Some(request) = &review {
                    let rows = ljos_cli::user_rules::inspect_active()?;
                    request.existing(&why, &rows)?.cloned()
                } else {
                    None
                };
                let rule = match saved {
                    Some(rule) => rule,
                    None if verdict == "allow" && yes.is_some() => {
                        let yes = yes.expect("checked is_some");
                        ljos_cli::user_rules::write_argv_granted(
                            &Rule {
                                pattern,
                                verdict,
                                reason: why,
                            },
                            yes,
                        )?
                    }
                    None => {
                        let basis = if verdict == "allow" {
                            ljos_cli::allow_basis()?
                        } else {
                            ljos_cli::Basis::of_rule()
                        };
                        ljos_cli::user_rules::write_argv(
                            &Rule {
                                pattern,
                                verdict,
                                reason: why,
                            },
                            basis,
                        )?
                    }
                };
                if let Some(request) = &review {
                    let receipt = request.report(Some(&rule.id), std::slice::from_ref(&rule))?;
                    ljos_cli::emit!("{}", serde_json::to_string_pretty(&receipt)?);
                } else if json {
                    ljos_cli::emit!(
                        "{}",
                        serde_json::to_string_pretty(&ljos_cli::user_rules::to_value(&rule))?
                    );
                } else {
                    ljos_cli::tell!("{}", ljos_cli::user_rules::ack(&rule));
                }
            } else {
                let basis = ljos_cli::Basis::of_rule();
                let body = write_rule(
                    &Rule {
                        pattern,
                        verdict,
                        reason: why,
                    },
                    basis,
                )?;
                ljos_cli::tell!(
                    "{}",
                    if json {
                        ljos_cli::atom_out(&body, true)?
                    } else {
                        write_ack(&body, false)
                    }
                );
            }
        }
        Cmd::Rules {
            release_request: Some(path),
            receipt,
            ..
        } => {
            let request = release_review::Request::read(&path)?;
            let rules = if receipt.is_some() {
                ljos_cli::user_rules::inspect_active()?
            } else {
                Vec::new()
            };
            ljos_cli::emit!(
                "{}",
                serde_json::to_string_pretty(&request.report(receipt.as_deref(), &rules)?)?
            );
        }
        Cmd::Rules { json, .. } => {
            match ljos_cli::rules_from_pack() {
                Ok(rules) => ljos_cli::tell_raw!("{}", ljos_cli::format_rules(&rules, json)),
                Err(err) => {
                    if ljos_cli::user_rules::load().unwrap_or_default().is_empty() {
                        return Err(err);
                    }
                    ljos_cli::say!("ljos: seat rules: {err:#}");
                }
            }
            if !json {
                ljos_cli::user_rules::note_cutoff();
                ljos_cli::tell_raw!("{}", ljos_cli::user_rules::format_list());
            }
        }
        Cmd::Policy {
            argv,
            fail_on_deny,
            capnp,
            explain,
            json,
            sarif,
        } => {
            if argv.is_empty() {
                ljos_cli::say!(
                    "policy: pass the command to check, so run `ljos policy -- git push --force`."
                );
                std::process::exit(USAGE_STATUS);
            }
            if explain {
                let out = ljos_cli::sota::policy_explain(&argv, json, sarif)?;
                ljos_cli::emit_raw!("{out}");
                return Ok(());
            }
            let text = policy_with_memory(&argv)?;
            if capnp {
                let verdict = ljos_cli::policy_verdict(&text);
                let bytes =
                    ljos_cli::wire::encode_policy_output(verdict == "deny", verdict, &text)?;
                ljos_cli::output::emit_bytes(&bytes)?;
            } else {
                ljos_cli::emit_raw!("{text}");
            }
            if ljos_cli::shell_exit(fail_on_deny, &text) != 0 {
                std::process::exit(1);
            }
        }
        Cmd::GitHook { name, .. } => {
            ljos_cli::config_diag::emit();
            ljos_cli::git_hooks::run_named(&name)?;
        }
        Cmd::GitHooks { action } => ljos_cli::git_hooks::run(&action)?,
        Cmd::PersonKey { action } => ljos_cli::person_key::run(&action)?,
        Cmd::Hook(hook) => return run_hook(hook),
        Cmd::Consensus {
            id,
            json,
            compare,
            no_file,
            quorum,
            deadline,
        } => {
            if let Some(line) = ljos_cli::sandbox_memory_off() {
                ljos_cli::say!("{line}");
                std::process::exit(1);
            }
            stop_ticket(&id);
            // One silent pack is waited out once, inside the command budget.
            // Trust, the roster and the listing each ask, and a second wait
            // on the thirty-second default would hold the reading past it.
            let _pack_clock = ljos_cli::arm_cmd_pack();
            let _quiet = ljos_cli::pack_link::QuietPack::enter();
            // Each ticket of the family is read once for the whole reading.
            // A dissent filed below is a write, and is read afresh.
            let reading = ljos_cli::TrackerReading::enter();
            // Rows scoped to a domain apply when the issue is about it; the
            // personas' anchors go to both settles; the issue's tags pick
            // the model.
            let (topic, tags) =
                ljos_cli::hook_timed("consensus_issue", || issue_topic_and_tags(&id));
            // One read of the kinds the reading uses: trust rows, outcomes
            // and forecasts, not the whole pack twice.
            let atoms =
                ljos_cli::hook_timed("consensus_trust", || match ljos_cli::consensus_atoms() {
                    Ok(atoms) => atoms,
                    Err(e) => {
                        ljos_cli::say!("ljos: no trust rows ({e:#}); settling with equal weights");
                        Vec::new()
                    }
                });
            let trust = rows_about(&ljos_cli::trust_rows(&atoms), &topic);
            let personas = ljos_cli::hook_timed("consensus_personas", || {
                personas_from_pack().unwrap_or_default()
            });
            // A persona on the ballot settles under its anchor, and every
            // other voter, the seat too, under the default one; a ballot
            // of seats alone stays plain DeGroot.
            let ballots = ljos_cli::hook_timed("consensus_ballots", || ljos_cli::ballot_rows(&id));
            if ballots.is_empty() && quorum.is_none() {
                let (protected, protected_json) =
                    ljos_cli::hook_timed("consensus_protected", || {
                        ljos_cli::protected_push_reading(
                            &id,
                            ljos_cli::process_cwd().ok().as_deref(),
                        )
                    });
                if protected_json.get("operator_grant").is_some() {
                    let (_, gate_json) = ljos_cli::push_cite_reading_on_roster(
                        &id,
                        &ballots,
                        &ljos_cli::seat_name(),
                    );
                    if json {
                        let mut doc = ljos_cli::consensus_document(&gate_json, &[]);
                        doc["protected_push"] = protected_json;
                        ljos_cli::emit!("{}", serde_json::to_string_pretty(&doc)?);
                    } else {
                        let verdict = ljos_cli::consensus_verdict(&gate_json, &protected_json);
                        ljos_cli::tell_raw!("{verdict}{protected}");
                    }
                    drop(reading);
                    return Ok(());
                }
            }
            ljos_cli::require_ballots(&id, &ballots)?;
            let provenance = ljos_cli::panel_gate::panel_provenance(&id);
            if let Some(n) = quorum {
                quorum_or_exit(&id, n, deadline.as_deref(), json)?;
            }
            let anchors = ljos_cli::settle_anchors(&personas, &ljos_cli::voters_of(&ballots));
            // `vissue` is a step when it is on `PATH` and either `--compare`
            // is given or no model crate is on `PATH`. Its stdout is printed,
            // and a failing `vissue` ends the command. With neither binary
            // the command errors.
            let have_model = on_path("ljos-consensus");
            let mut steps = consensus_steps_for(
                &id,
                have_model,
                on_path("vissue") && (compare || !have_model),
                &trust,
                &anchors,
                &tags,
            )?;
            // The model crate's `--issue` re-reads the drawer, where a
            // session's later personas still sit. The counted ballots are
            // the tally.
            ljos_cli::bind_settle_ballots(&mut steps, &ballots);
            // First what the push cite decides: every named ballot counts.
            let (gate, gate_json) = ljos_cli::hook_timed("consensus_cite", || {
                ljos_cli::push_cite_reading_on_roster(&id, &ballots, &ljos_cli::seat_name())
            });
            let (protected, protected_json) = ljos_cli::hook_timed("consensus_protected", || {
                ljos_cli::protected_push_reading(&id, ljos_cli::process_cwd().ok().as_deref())
            });
            // The named outcomes show which voters err together, and
            // those voters are discounted. Each model family weighs as one
            // voter too. That weighing is advice. The push check counts
            // every named ballot.
            let families = ljos_cli::hook_timed("consensus_families", || {
                ljos_cli::slot::ballot_families(&id, &ballots, &personas)
            });
            let correlation = settle_discount(&atoms);
            let mut weights = ljos_cli::slot::family_weights(&families);
            if let Some((discount, _)) = &correlation {
                for (voter, d) in discount {
                    *weights.entry(voter.clone()).or_insert(1.0) *= d;
                }
            }
            if !weights.is_empty() {
                with_discount(&mut steps, &weights);
            }
            let discount = correlation.map(|(_, line)| line);
            // Beside the settle: the surprisingly popular answer when two
            // or more voters forecast, and the voters' standing when rows
            // exist.
            let predictions = predictions_of(&atoms, &id);
            let panel = panel_steps(&id, on_path("ljos-consensus"), &trust, &predictions);
            // A blocking objection with a reason is filed once, as
            // `Dissent holds TEXT`. A nit, a wording note or a style note
            // is written on the issue. A minority a voter still holds after
            // a settled majority is filed once, as `Dissent holds OPTION`.
            // A tie files nothing. Each filing reading sits one panel round.
            // `--no-file` keeps this a pure read. Filing never fails the
            // reading.
            drop(reading);
            let dissent = if no_file || !on_path("vissue") {
                Vec::new()
            } else {
                ljos_cli::hook_timed("consensus_dissent", || {
                    ljos_cli::converge::record_dissents(&id)
                })
            };
            if json {
                // One document on stdout. The push cite stays at the top
                // level; each reading is under its own key. A human tally
                // stays off stdout.
                let mut said = Vec::new();
                for step in steps.iter().chain(&panel) {
                    let captured = ljos_cli::run_consensus_step(step)?;
                    if !captured.stderr.is_empty() {
                        ljos_cli::say_raw!("{}", captured.stderr);
                    }
                    said.push((ljos_cli::consensus_step_label(step), captured.stdout));
                }
                let mut doc = ljos_cli::consensus_document(&gate_json, &said);
                doc["protected_push"] = protected_json;
                doc["families"] = serde_json::json!({"voices": families.len(), "of": families});
                if !provenance.is_empty() {
                    doc["provenance"] = serde_json::json!(provenance);
                }
                if !dissent.is_empty() {
                    doc["dissent"] = serde_json::json!(dissent);
                }
                ljos_cli::emit!("{}", serde_json::to_string_pretty(&doc)?);
                return Ok(());
            }
            ljos_cli::tell_raw!(
                "{}",
                ljos_cli::consensus_verdict(&gate_json, &protected_json)
            );
            ljos_cli::tell_raw!("{gate}");
            ljos_cli::tell_raw!("{protected}");
            ljos_cli::tell_raw!("{provenance}");
            for line in &dissent {
                ljos_cli::tell!("dissent: {line}");
            }
            ljos_cli::tell!(
                "advice, which does not decide a push: the weighted settle over every ballot"
            );
            if let Some(line) = discount {
                ljos_cli::tell!("{line}");
            }
            if let Some(line) = ljos_cli::slot::families_in_words(&families, have_model) {
                ljos_cli::tell_raw!("{line}");
            }
            // The settle loop runs each step. On the model settle, when
            // `vissue` is on `PATH` and the step list omitted it, a second
            // tracker settle runs, and its page is printed when that page
            // contains `social power`.
            // The model crate's shares and influence stay on `--json`.
            // `vissue` is a step when it is on `PATH` and either `--compare`
            // is given or no model crate is on `PATH`. Its stdout is printed,
            // and a failing `vissue` ends the command. With `--compare`,
            // `ljos-consensus` on `PATH` and `vissue` absent, the step list
            // is the model settle only and the model reading is printed.
            // With neither binary the command errors.
            let tracker_in_steps = steps.iter().any(|step| step.bin == "vissue");
            let mut printed_tracker = false;
            for step in steps {
                let settle = step.bin == "ljos-consensus"
                    && step.args.first().map(String::as_str) == Some("settle");
                if step.bin == "vissue" {
                    // The tracker's settle text stays. A dissent it filed is
                    // named, rather than left as the create line on stderr.
                    let said = run_captured(step.bin, &step.args)?;
                    ljos_cli::tell_raw!("{}", said.stdout);
                    for line in
                        ljos_cli::dissent_lines(&format!("{}\n{}", said.stdout, said.stderr))
                    {
                        ljos_cli::tell!("dissent: {line}");
                    }
                    printed_tracker = true;
                    continue;
                }
                if !settle {
                    run(step.bin, &step.args)?;
                    continue;
                }
                // The model settle still runs, so a stall is the same wait
                // the call deadline already names. The page a person reads
                // is the tracker's weighted settle when that command answers.
                let said = ljos_cli::run_consensus_step(&step)?;
                if on_path("vissue") && !tracker_in_steps && !printed_tracker {
                    if let Ok(tracker) =
                        ljos_cli::consensus_steps_anchored(&id, false, true, &trust, &personas)
                    {
                        let mut page = String::new();
                        let mut answered = true;
                        for tracker_step in tracker {
                            match run_captured(tracker_step.bin, &tracker_step.args) {
                                Ok(tracker_said) => {
                                    page.push_str(&tracker_said.stdout);
                                    for line in ljos_cli::dissent_lines(&format!(
                                        "{}\n{}",
                                        tracker_said.stdout, tracker_said.stderr
                                    )) {
                                        page.push_str(&format!("dissent: {line}\n"));
                                    }
                                }
                                Err(_) => {
                                    answered = false;
                                    break;
                                }
                            }
                        }
                        // The tracker's own settle is the page a person reads
                        // when this text contains `social power`.
                        if answered && page.contains("social power") {
                            ljos_cli::tell_raw!("{page}");
                            printed_tracker = true;
                            continue;
                        }
                    }
                }
                if printed_tracker || tracker_in_steps {
                    continue;
                }
                match ljos_cli::settle_in_words(&said.stdout, &anchors) {
                    Some(words) => ljos_cli::tell_raw!("{}", words),
                    None => ljos_cli::tell_raw!("{}", said.stdout),
                }
            }
            for step in panel {
                if step.args.first().map(String::as_str) != Some("reputation") {
                    run(step.bin, &step.args)?;
                    continue;
                }
                // The rows name every voter on the topic; beside this
                // settle only the issue's voters are read.
                let said = ljos_cli::run_consensus_step(&step)?;
                let voters = ljos_cli::voters_of(&ballots);
                match ljos_cli::standing_in_words(&said.stdout, &voters) {
                    Some(words) => ljos_cli::tell_raw!("{}", words),
                    None => ljos_cli::tell_raw!("{}", said.stdout),
                }
            }
        }
        Cmd::Trust {
            from,
            to,
            weight,
            why,
            about,
        } => {
            unit_interval("trust", "weight", weight);
            let row = Trust {
                from,
                to,
                weight,
                about,
            };
            let v = write_trust(&row, &why)?;
            ljos_cli::tell!("{}", ljos_cli::atom_out(&v, false)?);
        }
        Cmd::Doctor {
            all,
            check_crates,
            capnp,
            json,
            ..
        } => {
            if capnp {
                let rows = ljos_cli::doctor_stream_with_registry(check_crates, |_| {});
                let ok = healthy(&rows);
                let summary = ljos_cli::doctor_summary(&rows);
                let bytes = ljos_cli::wire::encode_doctor_report(ok, &summary, &rows)?;
                ljos_cli::output::emit_bytes(&bytes)?;
                if !ok {
                    std::process::exit(1);
                }
                return Ok(());
            }
            if json {
                let rows = ljos_cli::doctor_stream_with_registry(check_crates, |_| {});
                let ok = healthy(&rows);
                let summary = ljos_cli::doctor_summary(&rows);
                let out = ljos_cli::sota::doctor_json(ok, &summary, &rows)?;
                ljos_cli::emit_raw!("{out}");
                if !ok {
                    std::process::exit(1);
                }
                return Ok(());
            }
            // Rows go out as each check finishes. `--all` prints every row.
            // `--verbose` is that flag. Plain `ljos doctor` (`--offline` by
            // default) and `ljos_doctor` over MCP never call crates.io; pass
            // `--check-crates` (`--do-cargo-check`) to opt into sparse-index
            // lookups. The short report prints the rows that need action as
            // they are known, then the ready line, which needs every row.
            let rows = ljos_cli::doctor_stream_with_registry(check_crates, move |row| {
                if all || ljos_cli::doctor_shows_in_short(row) {
                    let row_text = format_doctor(std::slice::from_ref(row));
                    ljos_cli::tell_raw!("{}", row_text);
                    let _ = ljos_cli::output::flush_stdout();
                }
            });
            if !all {
                let summary = ljos_cli::doctor_summary(&rows);
                ljos_cli::tell_raw!("{}", summary);
                let _ = ljos_cli::output::flush_stdout();
            }
            if !healthy(&rows) {
                std::process::exit(1);
            }
        }
        Cmd::Hud {
            foreground,
            toggle,
            show,
            hide,
            install_desktop,
            size,
            watch_secs,
        } => {
            std::process::exit(ljos_cli::hud::run(ljos_cli::hud::HudLaunch {
                foreground,
                toggle,
                show,
                hide,
                install_desktop,
                size,
                watch_secs,
            }));
        }
        Cmd::Protocol { full } => {
            if full {
                ljos_cli::emit_raw!("{}", protocol_text());
            } else {
                ljos_cli::emit_raw!("{}", protocol_brief());
            }
        }
        Cmd::Seat { action } => match action {
            None => ljos_cli::tell_raw!("{}", format_seat_command()),
            Some(SeatAction::Add { name }) => {
                ljos_cli::tell_raw!("{}", ljos_cli::seat_roster::add(&name)?)
            }
            Some(SeatAction::Grant {
                seat,
                spec,
                ids_file,
                add,
                quote,
                at,
                via,
            }) => ljos_cli::tell_raw!(
                "{}",
                ljos_cli::seat_roster::grant_with_options(
                    &seat,
                    spec.as_deref().unwrap_or(""),
                    &quote,
                    &at,
                    &via,
                    ids_file.as_deref(),
                    add,
                )?
            ),
        },
        Cmd::Mcp { args } => return Err(ljos_cli::exec_server(&args)),
        Cmd::Onboard {
            harness,
            dry_run,
            example,
            skills,
        } => {
            if example {
                ljos_cli::emit_raw!("{HARNESSES_EXAMPLE}");
                return Ok(());
            }
            // A pipe used to print the entry and skip the stores, so the
            // next `ljos file` had no tracker. The stores are set up
            // either way. The entry stays the only text on stdout.
            let piped = harness.is_none() && !ljos_cli::output::stdout_is_terminal();
            let harness = harness.unwrap_or_else(|| "all".to_string());
            let steps = if harness == "all" {
                ljos_cli::onboard_detected(dry_run, skills.as_deref())?
            } else {
                onboard_to(&harness, dry_run, skills.as_deref())?
            };
            // `--harness json` prints the entry alone, so it parses as it stands.
            if harness == "json" {
                for s in &steps {
                    ljos_cli::tell!("{}", s.detail);
                }
                return Ok(());
            }
            let lines = format_steps(&steps);
            if piped {
                let entry = ljos_cli::server_entry()?;
                ljos_cli::emit!("{}", serde_json::to_string_pretty(&entry)?);
                ljos_cli::say_raw!("{lines}");
            } else {
                ljos_cli::tell_raw!("{lines}");
            }
            if steps.iter().any(|s| !s.ok) {
                std::process::exit(1);
            }
        }
        Cmd::Offboard { runner, dry_run } => {
            let steps = ljos_cli::offboard::offboard(runner.as_deref(), dry_run)?;
            ljos_cli::tell_raw!("{}", format_steps(&steps));
            if steps.iter().any(|step| !step.ok) {
                std::process::exit(1);
            }
        }
        Cmd::Uninstall {
            dry_run,
            keep_programs,
            all,
            purge,
            no_stub,
            bin_dir,
        } => {
            let steps = ljos_cli::uninstall::uninstall(&ljos_cli::uninstall::Options {
                dry: dry_run,
                keep_programs,
                all,
                purge,
                stub: !no_stub,
                bin_dir,
            })?;
            ljos_cli::tell_raw!("{}", format_steps(&steps));
            if steps.iter().any(|step| !step.ok) {
                std::process::exit(1);
            }
        }
        Cmd::Handover {
            out,
            project,
            issue,
            to,
            since_size,
            scope,
        } => {
            for id in &issue {
                stop_ticket(id);
            }
            for line in handover_scoped(&out, &project, &issue, since_size, scope.as_deref())? {
                ljos_cli::tell!("{line}");
            }
            if let Some(dest) = to {
                // The bag is sealed and signed before it moves; the copy is
                // the runner's scp, so the receiving seat's keys and hosts
                // apply as they would by hand.
                run_captured("scp", &["-rq", &out.display().to_string(), &dest])?;
                ljos_cli::tell!(
                    "copied to {dest}; there, `ljos receive {}`",
                    out.file_name()
                        .map_or_else(|| "DIR".into(), |n| n.to_string_lossy().into_owned())
                );
            }
        }
        Cmd::Receive {
            dir,
            since,
            keep,
            import,
        } => {
            for line in receive(&dir, since.as_deref(), keep.as_deref(), import)? {
                ljos_cli::tell!("{line}");
            }
        }
        Cmd::Due { all, judge, json } => {
            if judge {
                ljos_cli::tell_raw!("{}", ljos_cli::judge_due_page()?);
            } else if json {
                ljos_cli::emit_raw!("{}", ljos_cli::due_json(all)?);
            } else {
                let page =
                    ljos_cli::scan::for_reader(&due_report(all, Width::stdout())?, human_color());
                ljos_cli::emit_raw!("{page}");
            }
        }
        Cmd::JudgeScore => {
            ljos_cli::tell_raw!("{}", ljos_cli::judge_score_report());
        }
        Cmd::BumpPlan {
            bundle,
            project,
            parent,
            generation,
            dry_run,
        } => {
            let (generation, rows) =
                bump_plan(&bundle, &project, &parent, generation.as_deref(), dry_run)?;
            ljos_cli::tell_raw!("{}", format_bump_rows(&generation, &rows));
        }
        Cmd::Findings {
            state,
            remember,
            all,
            issue,
        } => {
            if remember || issue.is_some() {
                ljos_cli::tell_raw!(
                    "{}",
                    format_remembered(&remember_findings(&state, issue.as_deref(), all)?)
                );
            } else {
                ljos_cli::tell_raw!("{}", format_findings(&read_campaign(&state)?));
            }
        }
        Cmd::Habit {
            name,
            value,
            unit,
            every,
            source,
        } => match (name, value) {
            (Some(name), Some(value)) => {
                let every_s = parse_every(&every)?;
                let (body, prev) = habit(&name, value, &unit, every_s, &source)?;
                ljos_cli::tell!("{}", write_ack(&body, false));
                ljos_cli::say!(
                    "{}",
                    format_reading_ack(&name, value, &unit, prev.as_ref(), &now_utc())
                );
            }
            (None, Some(_)) => {
                anyhow::bail!("habit: a reading needs a name; `ljos habit NAME VALUE`")
            }
            (name, None) => {
                let now = now_utc();
                let rows: Vec<Reading> = habits()?
                    .into_iter()
                    .filter(|r| name.as_deref().is_none_or(|n| r.name == n.trim()))
                    .collect();
                if rows.is_empty() {
                    ljos_cli::tell!(
                        "no readings{}; `ljos habit NAME VALUE` takes the first",
                        name.map(|n| format!(" of {n}")).unwrap_or_default()
                    );
                } else {
                    ljos_cli::tell_raw!("{}", format_readings(&rows, &now));
                }
            }
        },
        Cmd::Sitting {
            issue,
            plan,
            top,
            parallel,
            project,
            items,
            assignee,
            cards: cards_dir,
            anyway,
            playbook,
            verbose,
            json,
        } => {
            if plan.is_none() && project.is_some() {
                ljos_cli::say!("{}", sitting_project_line());
                std::process::exit(USAGE_STATUS);
            }
            // A sitting on an unknown id names that id. Onboard would hide it.
            let mut memories = Vec::new();
            let mut full = String::new();
            let mut shown = String::new();
            let mut opened_next = None;
            let detail = git_detail(verbose);
            let planned = plan.as_deref().map(|title| {
                let mut task = title.to_string();
                for item in &items {
                    task.push(' ');
                    task.push_str(item);
                }
                task
            });
            let issue = if let Some(title) = plan {
                let opened = ljos_cli::plan::open_plan_with_mode(
                    project.as_deref(),
                    &title,
                    &items,
                    top,
                    parallel,
                )?;
                let quiet_plan = ljos_cli::without_routine_git(&opened.text);
                opened_next = quiet_plan
                    .lines()
                    .find(|line| line.starts_with("next:"))
                    .map(str::to_string);
                if json {
                    full.push_str(&opened.text);
                    if !detail {
                        shown.push_str(&quiet_plan);
                    }
                } else {
                    ljos_cli::emit_raw!("{}", if detail { &opened.text } else { &quiet_plan });
                    let _ = ljos_cli::output::flush_stdout();
                    if detail {
                        ljos_cli::tell!("sitting {}: checking blockers", opened.parent);
                        let _ = ljos_cli::output::flush_stdout();
                    }
                }
                opened.parent
            } else {
                let issue = issue.context("sitting: pass an issue, or --plan TITLE -- ITEM...")?;
                ljos_cli::on_disk(&issue)
            };
            ljos_cli::begin_quiet_sitting();
            let assignee = assignee_for("sitting", assignee.as_deref(), false)?;
            // The stream times its own reads. Setup ends here, before the claim.
            drop(sitting_reads.take());
            let printed = sitting_stream_started(
                &issue,
                &assignee,
                &cards_dir,
                anyway,
                playbook.as_deref(),
                sitting_budget
                    .take()
                    .expect("a sitting starts its claim budget before setup"),
                |piece| {
                    let piece = if let Some(next) = opened_next.as_deref() {
                        piece
                            .split_inclusive('\n')
                            .filter(|line| line.trim_end_matches('\n') != next)
                            .collect::<String>()
                    } else {
                        piece.to_string()
                    };
                    if json {
                        full.push_str(&piece);
                        if !detail {
                            shown.push_str(&compact_sitting_block(&piece, &mut memories));
                        }
                    } else if detail {
                        ljos_cli::emit_raw!("{piece}");
                    } else {
                        ljos_cli::emit_raw!("{}", compact_sitting_block(&piece, &mut memories));
                    }
                    let _ = ljos_cli::output::flush_stdout();
                },
            );
            // A refused sitting used to fall through a gate path that
            // exits 0. The refusal is the answer, and it is not success.
            if let Err(e) = printed {
                let line = ljos_cli::user_fault_line(&e);
                ljos_cli::say!("{line}");
                if ljos_cli::fault_detail() {
                    let detail = ljos_cli::deduped_chain(&e);
                    if ljos_cli::fault_detail_worth_showing(&detail, &line) {
                        ljos_cli::say!("{detail}");
                    }
                }
                std::process::exit(ljos_cli::user_fault_exit(&e, &line));
            }
            let task = planned.unwrap_or_else(|| ljos_cli::brief_rules::issue_task(&issue));
            let rules = ljos_cli::brief_rules::for_task(&task).unwrap_or_default();
            if !detail {
                let mut tail = String::new();
                if !memories.is_empty() {
                    tail.push_str("What the seat remembers for this task:\n");
                    for memory in &memories {
                        tail.push_str(&format!("- {memory}\n"));
                    }
                }
                tail.push_str(&sitting_close(&issue));
                tail.push_str(&rules);
                if json {
                    shown.push_str(&tail);
                } else {
                    ljos_cli::emit_raw!("{tail}");
                    let _ = ljos_cli::output::flush_stdout();
                }
            } else if !rules.is_empty() {
                if json {
                    full.push_str(&rules);
                } else {
                    ljos_cli::emit_raw!("{rules}");
                    let _ = ljos_cli::output::flush_stdout();
                }
            }
            if json {
                let text = if detail { &full } else { &shown };
                ljos_cli::emit_raw!("{}", ljos_cli::format_rendered_json(text, &full, None));
            }
        }
        Cmd::Finish {
            issue,
            status,
            lesson,
            lesson_text,
            outcome,
            new_option,
            beta,
            gen,
            assignee,
            close,
            verbose,
            json,
            quiet,
        } => {
            open_unit("finish", "--beta", beta);
            ljos_cli::call_deadline::mark_finish();
            let (issue, inferred) = match issue {
                Some(raw) => (raw, false),
                None => {
                    let Some(open) = ljos_cli::held_issue() else {
                        if close {
                            bail!("{}", ljos_cli::NO_OPEN_SITTING_TO_CLOSE);
                        }
                        bail!("{}", ljos_cli::NO_OPEN_SITTING);
                    };
                    (open, true)
                }
            };
            stop_ticket(&issue);
            {
                let _deadline =
                    ljos_cli::pack_link::CommandDeadline::enter(std::time::Duration::from_secs(2));
                let _clock =
                    ljos_cli::pack_link::PackClock::enter(std::time::Duration::from_secs(2));
                let _quiet = ljos_cli::pack_link::QuietPack::enter();
                match ljos_cli::flush_note_queue() {
                    Ok(done) => {
                        ljos_cli::tell_raw!("{}", ljos_cli::note_queue::drained_lines(&done))
                    }
                    Err(e) => ljos_cli::say!("ljos finish: note queue: {e:#}"),
                }
            }
            let said = finish(
                &issue,
                &status,
                lesson.or(lesson_text).as_deref(),
                outcome.as_deref(),
                new_option,
                beta,
                &assignee_for("finish", assignee.as_deref(), false)?,
                gen,
                close,
                verbose,
                page_width(json),
            )
            .map_err(|err| {
                let text = format!("{err:#}");
                if ljos_cli::call_deadline::stalled(&text) {
                    err
                } else {
                    ticket_error(err)
                }
            })?;
            warn_other_sitting(&issue, quiet, inferred, true);
            let shown = render_write(&said, git_detail(verbose), json, None);
            ljos_cli::tell_raw!("{shown}");
        }
        Cmd::Reopen {
            issue,
            quote,
            at,
            via,
        } => {
            let yes = ljos_cli::quoted_yes::read(quote.as_deref(), at.as_deref(), via.as_deref())?;
            ljos_cli::tell_raw!("{}", ljos_cli::reopen_with_grant(&issue, yes.as_ref())?);
        }
        Cmd::Withdraw {
            issue,
            note,
            as_persona,
        } => {
            stop_ticket(&issue);
            match note {
                Some(text) => {
                    let seat = ljos_cli::seat_name();
                    ljos_cli::tell_raw!("{}", ljos_cli::undo::withdraw_note(&issue, &seat, &text)?);
                }
                None => {
                    let who = ljos_cli::ballot_voter_on(&issue, as_persona.as_deref())?;
                    ljos_cli::tell_raw!("{}", ljos_cli::undo::withdraw_ballot(&issue, &who)?);
                }
            }
        }
        Cmd::Calibrate {
            project,
            rounds,
            method,
            splits,
        } => {
            let rows = match method.trim().to_ascii_lowercase().as_str() {
                "ds" | "dawid-skene" => calibrate(&project, rounds)?,
                "dmi" => ljos_cli::sota::calibrate_dmi(&project, splits)?,
                _ => {
                    ljos_cli::say!(
                        "calibrate: --method takes ds or dmi{}.",
                        not_word(method.trim())
                    );
                    std::process::exit(USAGE_STATUS);
                }
            };
            for row in &rows {
                ljos_cli::tell!("{} weighs {} at {:.3}", row.from, row.to, row.weight);
            }
        }
        Cmd::Audit {
            id,
            sample,
            round,
            json,
        } => {
            let report = match (id, sample, round) {
                (Some(id), None, None) => {
                    stop_ticket(&id);
                    ljos_cli::sota::audit_issue(&id)?
                }
                (None, Some(project), Some(round)) => {
                    let Some(report) = ljos_cli::sota::audit_sample(&project, round)? else {
                        if json {
                            ljos_cli::emit!("null");
                        } else {
                            ljos_cli::emit!("No completed double_check tickets in {project}.");
                        }
                        return Ok(());
                    };
                    report
                }
                _ => bail!("pass an issue id or --sample PROJECT --round N"),
            };
            if json {
                ljos_cli::emit!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                ljos_cli::emit_raw!("{}", ljos_cli::sota::format_audit(&report));
            }
            if !report.ok {
                std::process::exit(1);
            }
        }
        Cmd::Init {
            dir,
            project,
            recipients,
            scope,
            register,
            no_keygen,
            force,
            json,
        } => {
            let mut argv = vec!["init".to_string(), "--in-repo".to_string()];
            if let Some(d) = dir {
                argv.push("--dir".into());
                argv.push(ljos_cli::from_start(&d).display().to_string());
            }
            if let Some(p) = project {
                argv.push("--project".into());
                argv.push(p);
            }
            for r in recipients {
                argv.push("--recipient".into());
                argv.push(r);
            }
            argv.push("--scope".into());
            argv.push(scope);
            if register {
                argv.push("--register".into());
            }
            if no_keygen {
                argv.push("--no-keygen".into());
            }
            if force {
                argv.push("--force".into());
            }
            if json {
                argv.push("--json".into());
            }
            forward_vissue(&argv, None, false)?;
        }
        Cmd::Seal { id, scope } => {
            stop_ticket(&id);
            let old_path = ljos_cli::tracker_issue_path_for(&id);
            let mut argv = vec!["seal".to_string(), id.clone()];
            if let Some(s) = scope {
                argv.push("--scope".into());
                argv.push(s);
            }
            forward_vissue(&argv, None, false)?;
            let extra: Vec<PathBuf> = old_path.into_iter().filter(|p| !p.is_dir()).collect();
            let persisted = ljos_cli::persist_sealed_issue(&id, "sealed", &extra);
            let notice = ljos_cli::without_routine_git(&persisted);
            if !notice.is_empty() {
                ljos_cli::say_raw!("{notice}");
            }
        }
        Cmd::Unseal { id, drop_secrets } => {
            stop_ticket(&id);
            let old_sealed = ljos_cli::sealed_dir_for(&id);
            let mut argv = vec!["unseal".to_string(), id.clone()];
            if drop_secrets {
                argv.push("--drop-secrets".into());
            }
            forward_vissue(&argv, None, false)?;
            let extra: Vec<PathBuf> = if drop_secrets {
                old_sealed.into_iter().collect()
            } else {
                Vec::new()
            };
            let persisted = ljos_cli::persist_sealed_issue(&id, "unsealed", &extra);
            let notice = ljos_cli::without_routine_git(&persisted);
            if !notice.is_empty() {
                ljos_cli::say_raw!("{notice}");
            }
        }
        Cmd::Secret { cmd } => run_secret_cmd(cmd)?,
        Cmd::Flow {
            project,
            window,
            json,
        } => {
            let report = ljos_cli::sota::collect_flow(project.as_deref(), window);
            if json {
                ljos_cli::emit!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                ljos_cli::emit_raw!("{}", ljos_cli::sota::format_flow(&report));
            }
        }
        Cmd::Schedule {
            project,
            workers,
            no_group_subtrees,
            unscoped,
            no_fence_active,
            infer_paths,
            repo_root,
            audit,
            json,
        } => {
            let resolved_root = repo_root.as_deref().map(ljos_cli::from_start);
            if let Some(issue) = audit {
                stop_ticket(&issue);
                let root = resolved_root
                    .unwrap_or_else(|| ljos_cli::from_start(std::path::Path::new(".")));
                let report = ljos_cli::schedule::audit_scope(&issue, &root)?;
                if json {
                    ljos_cli::emit!("{}", serde_json::to_string_pretty(&report)?);
                } else {
                    ljos_cli::emit_raw!("{}", ljos_cli::schedule::render_audit(&report));
                }
                if !report.clean {
                    std::process::exit(1);
                }
            } else {
                let policy = ljos_cli::schedule::parse_unscoped_policy(&unscoped)?;
                let req = ljos_cli::schedule::ScheduleRequest {
                    project,
                    workers,
                    group_subtrees: !no_group_subtrees,
                    unscoped: policy,
                    fence_active: !no_fence_active,
                    infer_paths,
                    repo_root: resolved_root.or_else(|| {
                        infer_paths.then(|| ljos_cli::from_start(std::path::Path::new(".")))
                    }),
                };
                let report = ljos_cli::schedule::plan(&req)?;
                if json {
                    ljos_cli::emit!("{}", serde_json::to_string_pretty(&report)?);
                } else {
                    ljos_cli::emit_raw!("{}", ljos_cli::schedule::render(&report));
                }
            }
        }
        Cmd::Tracker { cmd } => match cmd {
            TrackerCmd::Status { root, json } => {
                let resolved = ljos_cli::sidecar_log::active_tracker_root(
                    root.as_deref().map(ljos_cli::from_start).as_deref(),
                )?;
                let st = ljos_cli::sidecar_log::status(&resolved)?;
                if json {
                    ljos_cli::emit!("{}", serde_json::to_string_pretty(&st)?);
                } else {
                    ljos_cli::emit_raw!("{}", ljos_cli::sidecar_log::render_status(&st));
                }
            }
            TrackerCmd::Log {
                root,
                path,
                limit,
                json,
            } => {
                let resolved = ljos_cli::sidecar_log::active_tracker_root(
                    root.as_deref().map(ljos_cli::from_start).as_deref(),
                )?;
                let entries = ljos_cli::sidecar_log::read_log(&resolved, path.as_deref(), limit)?;
                if json {
                    ljos_cli::emit!("{}", serde_json::to_string_pretty(&entries)?);
                } else {
                    ljos_cli::emit_raw!("{}", ljos_cli::sidecar_log::render_log(&entries));
                }
            }
            TrackerCmd::Verify { root, path, json } => {
                let resolved = ljos_cli::sidecar_log::active_tracker_root(
                    root.as_deref().map(ljos_cli::from_start).as_deref(),
                )?;
                let report = ljos_cli::sidecar_log::verify(&resolved, path.as_deref())?;
                if json {
                    ljos_cli::emit!("{}", serde_json::to_string_pretty(&report)?);
                } else {
                    ljos_cli::emit_raw!("{}", ljos_cli::sidecar_log::render_verify(&report));
                }
                if !report.ok {
                    std::process::exit(1);
                }
            }
            TrackerCmd::Flush {
                root,
                no_push,
                no_git,
                compact,
                force,
                background,
                quiet,
                json,
            } => {
                let resolved = ljos_cli::sidecar_log::active_tracker_root(
                    root.as_deref().map(ljos_cli::from_start).as_deref(),
                )?;
                let opts = ljos_cli::sidecar_log::FlushOptions {
                    push: !no_push && ljos_cli::sidecar_log::push_enabled(),
                    compact,
                    force,
                    background,
                    no_git,
                };
                let report = ljos_cli::sidecar_log::flush_tracker_log(&resolved, opts)?;
                if json {
                    ljos_cli::emit!("{}", serde_json::to_string_pretty(&report)?);
                } else if !quiet {
                    ljos_cli::emit!("{}", report.message);
                }
            }
        },

        Cmd::Graded { id, lapsed } => {
            let v = graded(&id, !lapsed)?;
            let due = v["due_at"].as_str().unwrap_or("graded");
            if ljos_cli::output::stdout_is_terminal() {
                ljos_cli::tell!("graded; next review {}", ljos_cli::local_when(due));
            } else {
                ljos_cli::tell!("{due}");
            }
        }
        Cmd::Learn {
            id,
            outcome,
            new_option,
            beta,
            share,
            rule,
        } => {
            open_unit("learn", "--beta", beta);
            share_gap("learn", "--share", share);
            stop_ticket(&id);
            let forecasts = forecasts_from_json(&ljos_cli::raw_ballot_json(&id)?)?;
            let (outcome, off) = ljos_cli::named_outcome(
                &id,
                &outcome,
                &forecasts,
                &ljos_cli::options_of_issue(&id),
                new_option,
            )?;
            if let Some(line) = off {
                ljos_cli::tell_raw!("{line}");
            }
            let ballots: Vec<(String, String)> = forecasts
                .iter()
                .map(|f| (f.agent.clone(), f.choice.clone()))
                .collect();
            // The rows written are scoped to what the issue's island is
            // about, so a voter wrong here keeps its standing elsewhere.
            let about = island_entities(&id).unwrap_or_default();
            let (rows, moved, calibration) = if rule == "hedge" {
                let rows =
                    learn_shared(&ballots, &outcome, &trust_from_pack()?, beta, &about, share)?;
                let moved = learn_anchors(&personas_from_pack()?, &ballots, &outcome, beta);
                for row in &rows {
                    write_trust(row, &[])?;
                }
                for p in &moved {
                    write_persona_as(p, PersonaWrite::Learned)?;
                }
                write_outcome(&id, &outcome)?;
                (rows, moved, std::collections::BTreeMap::new())
            } else {
                learn_and_write(&id, &ballots, &outcome, beta, &about, &forecasts)?
            };
            ljos_cli::tell!(
                "{}",
                learn_reading(rows.len(), moved.len(), &forecasts, &outcome, &calibration)
            );
            for row in &rows {
                ljos_cli::tell!("{} weighs {} at {:.3}", row.from, row.to, row.weight);
            }
            for p in &moved {
                ljos_cli::tell!("{} now holds its ballot at anchor {:.3}", p.name, p.anchor);
            }
        }
    }
    Ok(())
}

/// The words an issue is about, from its title, and its tags; none of
/// either when the tracker does not answer, which scopes nothing out.
fn issue_topic_and_tags(id: &str) -> (Vec<String>, Vec<String>) {
    let Ok(v) = tracker_show_json(id) else {
        return (Vec::new(), Vec::new());
    };
    let topic = v
        .get("title")
        .and_then(|t| t.as_str())
        .map(topic_words)
        .unwrap_or_default();
    let tags = v
        .get("org_tags")
        .and_then(|t| t.as_array())
        .into_iter()
        .flatten()
        .filter_map(|t| t.as_str())
        .map(str::to_lowercase)
        .collect();
    (topic, tags)
}

/// Whether a workflow command writes the tracker under this seat.
fn workflow_writes(action: &Option<WorkflowCmd>, start: &Option<String>, round: bool) -> bool {
    match action {
        Some(WorkflowCmd::Define { .. } | WorkflowCmd::Revise { .. }) => true,
        Some(WorkflowCmd::Render { .. }) => false,
        None => start.is_some() || round,
    }
}

fn run_workflow(
    action: Option<WorkflowCmd>,
    issue: Option<String>,
    start: Option<String>,
    round: bool,
    var: Vec<String>,
    file: Option<PathBuf>,
) -> Result<()> {
    if let Some(action) = action {
        return run_workflow_cmd(action);
    }
    let Some(issue) = issue.filter(|id| !id.trim().is_empty()) else {
        bail!("workflow: pass a parent ticket, or one of `define`, `revise` and `render`");
    };
    if let Some(name) = start {
        if name == "feature" {
            if !var.is_empty() {
                bail!(
                    "workflow: `--var` fills a skeleton; the feature workflow has no placeholders"
                );
            }
            ljos_cli::emit_raw!(
                "{}",
                ljos_cli::workflow_start(&issue, &name, Width::stdout())?
            );
            return Ok(());
        }
        let vars = ljos_cli::workflow_skel::parse_vars(&var)?;
        ljos_cli::emit_raw!(
            "{}",
            ljos_cli::workflow_skel::start_run(&issue, &name, &vars, file.as_deref())?
        );
        return Ok(());
    }
    if round {
        let skeleton = ljos_cli::workflow_status(&issue, Width::stdout())?.is_none()
            && ljos_cli::workflow_skel::status_report(&issue)
                .ok()
                .flatten()
                .is_some();
        if skeleton {
            bail!(
                "workflow: {issue} runs a skeleton, and `--round` is only for the feature workflow"
            );
        }
        ljos_cli::emit_raw!("{}", ljos_cli::workflow_round(&issue, Width::stdout())?);
        return Ok(());
    }
    if !var.is_empty() || file.is_some() {
        bail!("workflow: `--var` and `--file` belong with `--start` or with `render`");
    }
    match ljos_cli::workflow_status(&issue, Width::stdout())? {
        Some(status) => ljos_cli::emit_raw!(
            "{}",
            ljos_cli::format_workflow_status(&status, Width::stdout())
        ),
        None => match ljos_cli::workflow_skel::status_report(&issue)? {
            Some(text) => ljos_cli::emit_raw!("{text}"),
            None => bail!(
                "workflow: {issue} carries no workflow; `ljos workflow {issue} --start feature` starts one"
            ),
        },
    }
    Ok(())
}

fn run_workflow_cmd(action: WorkflowCmd) -> Result<()> {
    match action {
        WorkflowCmd::Define { file } => {
            ljos_cli::tell_raw!("{}", ljos_cli::workflow_skel::define_file(&file)?);
        }
        WorkflowCmd::Revise { name, from, apply } => match (from, apply) {
            (Some(parent), None) => {
                ljos_cli::tell_raw!("{}", ljos_cli::workflow_skel::revise_from(&name, &parent)?);
            }
            (None, Some(file)) => {
                ljos_cli::tell_raw!("{}", ljos_cli::workflow_skel::revise_apply(&name, &file)?);
            }
            _ => bail!("workflow: `revise` takes `--from PARENT` or `--apply FILE`"),
        },
        WorkflowCmd::Render {
            name,
            file,
            out,
            check,
            var,
        } => render_workflow(&name, file.as_deref(), out.as_deref(), check, &var)?,
    }
    Ok(())
}

/// A failed read or write of the `--out` file, naming that file. The line
/// carries no I/O error, so it is not read as the store being unwritable.
fn out_error(verb: &str, path: &Path, err: &std::io::Error) -> anyhow::Error {
    let words = err.to_string();
    let words = words.split(" (os error ").next().unwrap_or(&words);
    anyhow::anyhow!("workflow: cannot {verb} --out {}: {words}", path.display())
}

fn render_workflow(
    name: &str,
    file: Option<&Path>,
    out: Option<&Path>,
    check: bool,
    var: &[String],
) -> Result<()> {
    let vars = ljos_cli::workflow_skel::parse_vars(var)?;
    let mut skel = ljos_cli::workflow_skel::load_skeleton(name, file)?;
    if !vars.is_empty() {
        skel = ljos_cli::workflow_skel::fill_vars(&skel, &vars)?;
    }
    let page = ljos_cli::workflow_skel::render_skeleton(&skel)?;
    if check {
        let Some(path) = out else {
            bail!("workflow: `--check` compares the file named with `--out`");
        };
        let have = std::fs::read_to_string(path).map_err(|err| out_error("read", path, &err))?;
        let mut why = Vec::new();
        if have != page {
            why.push("the file differs from a fresh render".to_string());
        }
        let have_hits = ljos_cli::scrub::scan_public(&have);
        if !have_hits.is_empty() {
            why.push(format!(
                "the file failed public scan ({})",
                have_hits.join("; ")
            ));
        }
        if !why.is_empty() {
            bail!("workflow: {}: {}", path.display(), why.join("; "));
        }
        ljos_cli::tell!("{name} matches {}", path.display());
        return Ok(());
    }
    match out {
        Some(path) => {
            if let Some(dir) = path.parent() {
                if !dir.as_os_str().is_empty() {
                    std::fs::create_dir_all(dir).map_err(|err| out_error("write", path, &err))?;
                }
            }
            match std::fs::symlink_metadata(path) {
                Ok(meta) if !meta.file_type().is_file() => {
                    bail!(
                        "workflow: cannot write --out {}: it is not a regular file",
                        path.display()
                    );
                }
                Err(err) if err.kind() != std::io::ErrorKind::NotFound => {
                    return Err(out_error("write", path, &err));
                }
                _ => {}
            }
            ljos_cli::publish(
                path,
                ljos_cli::Content::Bytes(page.as_bytes()),
                ljos_cli::Mode::Exactly(0o644),
            )
            .map_err(|err| out_error("write", path, &err))?;
            ljos_cli::tell!("wrote {}", path.display());
        }
        None => ljos_cli::emit_raw!("{page}"),
    }
    Ok(())
}

/// a deed's citations, a workflow's status, a consensus read with
/// `--no-file`, a dry-run reap and a dry-run bump plan are reads; a slot
/// names its seat on the line.
fn tracker_write(cmd: &Cmd) -> Option<&'static str> {
    Some(match cmd {
        Cmd::Sitting { .. } => "sitting",
        Cmd::Claim { .. } => "claim",
        Cmd::Note { .. } => "note",
        Cmd::Finish { .. } => "finish",
        Cmd::Reopen { .. } => "reopen",
        Cmd::Withdraw { .. } => "withdraw",
        Cmd::Release { stale: true, .. } => return None,
        Cmd::Release { .. } => "release",
        Cmd::Complete { .. } => "complete",
        Cmd::File { .. } => "file",
        Cmd::Options { .. } => "options",
        Cmd::Deed { add, remove, .. } if !add.is_empty() || !remove.is_empty() => "deed",
        Cmd::Table { add: Some(_), .. } => "table",
        Cmd::Notes {
            cmd: Some(NotesCmd::Import { dry_run: false, .. }),
            ..
        } => "notes import",
        Cmd::Workflow {
            action,
            start,
            round,
            ..
        } if workflow_writes(action, start, *round) => "workflow",
        Cmd::Consensus {
            no_file, deadline, ..
        } if !no_file || deadline.is_some() => "consensus",
        Cmd::Playbook { .. } => "playbook",
        Cmd::Reap { apply: true, .. } => "reap",
        Cmd::Vote {
            choice,
            jev,
            withdraw,
            ..
        } if choice.is_some() || *jev || *withdraw => "vote",
        Cmd::Predict { .. } => "predict",
        Cmd::Slot { .. } => "slot",
        Cmd::Findings {
            remember, issue, ..
        } if *remember || issue.is_some() => "findings",
        Cmd::Panel { jev: true, .. } => "panel",
        Cmd::OpenPanel { .. } => "open-panel",
        Cmd::BumpPlan { dry_run: false, .. } => "bump-plan",
        Cmd::Block { .. } => "block",
        Cmd::Parent { .. } => "parent",
        Cmd::Seal { .. } => "seal",
        Cmd::Unseal { .. } => "unseal",
        Cmd::Secret {
            cmd: SecretCmd::Add { .. },
        } => "secret add",
        Cmd::Secret {
            cmd: SecretCmd::Revoke { .. },
        } => "secret revoke",
        Cmd::Secret {
            cmd: SecretCmd::Rekey { dry_run: false, .. },
        } => "secret rekey",
        Cmd::Secret {
            cmd: SecretCmd::Compact { .. },
        } => "secret compact",
        _ => return None,
    })
}

fn non_tracker_write(cmd: &Cmd) -> bool {
    matches!(
        cmd,
        Cmd::Remember { .. }
            | Cmd::Prefer { .. }
            | Cmd::Send { .. }
            | Cmd::Reply { .. }
            | Cmd::Rule { .. }
            | Cmd::Habit { value: Some(_), .. }
            | Cmd::Seat {
                action: Some(SeatAction::Grant { .. }),
            }
    )
}

fn forward_vissue(argv: &[String], stdin: Option<&[u8]>, binary_stdout: bool) -> Result<()> {
    let out = ljos_cli::run_vissue_raw(argv, stdin)?;
    if !out.stderr.is_empty() {
        ljos_cli::say_raw!("{}", String::from_utf8_lossy(&out.stderr));
    }
    if binary_stdout {
        #[expect(
            clippy::disallowed_methods,
            reason = "binary secret payload must be written verbatim to stdout"
        )]
        {
            use std::io::Write as _;
            let mut handle = std::io::stdout().lock();
            handle.write_all(&out.stdout)?;
            handle.flush()?;
        }
    } else if !out.stdout.is_empty() {
        ljos_cli::emit_raw!("{}", String::from_utf8_lossy(&out.stdout));
    }
    if !out.status.success() {
        std::process::exit(out.status.code().unwrap_or(1));
    }
    Ok(())
}

fn run_secret_cmd(cmd: SecretCmd) -> Result<()> {
    match cmd {
        SecretCmd::Keygen {
            out,
            force,
            enroll,
            scope,
            json,
        } => {
            let mut argv = vec!["secret".to_string(), "keygen".to_string()];
            if let Some(p) = out {
                argv.push("--out".into());
                argv.push(ljos_cli::from_start(&p).display().to_string());
            }
            if force {
                argv.push("--force".into());
            }
            if enroll {
                argv.push("--enroll".into());
            }
            argv.push("--scope".into());
            argv.push(scope);
            if json {
                argv.push("--json".into());
            }
            forward_vissue(&argv, None, false)?;
        }
        SecretCmd::Add {
            id,
            label,
            value,
            file,
            stdin,
            scope,
            content_type,
            json,
        } => {
            stop_ticket(&id);
            let mut argv = vec!["secret".to_string(), "add".to_string(), id.clone(), label];
            let mut stdin_bytes = None;
            if let Some(v) = value {
                argv.push("--value".into());
                argv.push(v);
            }
            if let Some(f) = file {
                if f == "-" {
                    let mut buf = Vec::new();
                    std::io::Read::read_to_end(&mut std::io::stdin(), &mut buf)
                        .context("read secret bytes from stdin")?;
                    stdin_bytes = Some(buf);
                    argv.push("--file".into());
                    argv.push(f);
                } else {
                    argv.push("--file".into());
                    argv.push(
                        ljos_cli::from_start(std::path::Path::new(&f))
                            .display()
                            .to_string(),
                    );
                }
            }
            if stdin {
                let mut buf = Vec::new();
                std::io::Read::read_to_end(&mut std::io::stdin(), &mut buf)
                    .context("read secret bytes from stdin")?;
                stdin_bytes = Some(buf);
                argv.push("--stdin".into());
            }
            if let Some(s) = scope {
                argv.push("--scope".into());
                argv.push(s);
            }
            if let Some(ct) = content_type {
                argv.push("--content-type".into());
                argv.push(ct);
            }
            if json {
                argv.push("--json".into());
            }
            forward_vissue(&argv, stdin_bytes.as_deref(), false)?;
            let persisted = ljos_cli::persist_sealed_issue(&id, "secret-add", &[]);
            let notice = ljos_cli::without_routine_git(&persisted);
            if !notice.is_empty() {
                ljos_cli::say_raw!("{notice}");
            }
        }
        SecretCmd::List { id, all, json } => {
            stop_ticket(&id);
            let mut argv = vec!["secret".to_string(), "list".to_string(), id];
            if all {
                argv.push("--all".into());
            }
            if json {
                argv.push("--json".into());
            }
            forward_vissue(&argv, None, false)?;
        }
        SecretCmd::Get {
            id,
            label,
            out,
            raw,
        } => {
            stop_ticket(&id);
            let mut argv = vec!["secret".to_string(), "get".to_string(), id, label];
            let binary_stdout = out.is_none();
            if let Some(p) = out {
                argv.push("--out".into());
                argv.push(ljos_cli::from_start(&p).display().to_string());
            }
            if raw {
                argv.push("--raw".into());
            }
            forward_vissue(&argv, None, binary_stdout)?;
        }
        SecretCmd::Revoke {
            id,
            target,
            reason,
            json,
        } => {
            stop_ticket(&id);
            let mut argv = vec![
                "secret".to_string(),
                "revoke".to_string(),
                id.clone(),
                target,
            ];
            if let Some(r) = reason {
                argv.push("--reason".into());
                argv.push(r);
            }
            if json {
                argv.push("--json".into());
            }
            forward_vissue(&argv, None, false)?;
            let persisted = ljos_cli::persist_sealed_issue(&id, "secret-revoke", &[]);
            let notice = ljos_cli::without_routine_git(&persisted);
            if !notice.is_empty() {
                ljos_cli::say_raw!("{notice}");
            }
        }
        SecretCmd::Rekey {
            id,
            all,
            scope,
            dry_run,
            json,
        } => {
            if let Some(ref ticket) = id {
                stop_ticket(ticket);
            }
            let mut argv = vec!["secret".to_string(), "rekey".to_string()];
            if let Some(ref ticket) = id {
                argv.push(ticket.clone());
            }
            if all {
                argv.push("--all".into());
            }
            if let Some(s) = scope {
                argv.push("--scope".into());
                argv.push(s);
            }
            if dry_run {
                argv.push("--dry-run".into());
            }
            if json {
                argv.push("--json".into());
            }
            forward_vissue(&argv, None, false)?;
            if !dry_run {
                if let Some(ref ticket) = id {
                    let persisted = ljos_cli::persist_sealed_issue(ticket, "secret-rekey", &[]);
                    let notice = ljos_cli::without_routine_git(&persisted);
                    if !notice.is_empty() {
                        ljos_cli::say_raw!("{notice}");
                    }
                }
            }
        }
        SecretCmd::Compact {
            id,
            drop_revoked,
            json,
        } => {
            stop_ticket(&id);
            let mut argv = vec!["secret".to_string(), "compact".to_string(), id.clone()];
            if drop_revoked {
                argv.push("--drop-revoked".into());
            }
            if json {
                argv.push("--json".into());
            }
            forward_vissue(&argv, None, false)?;
            let persisted = ljos_cli::persist_sealed_issue(&id, "secret-compact", &[]);
            let notice = ljos_cli::without_routine_git(&persisted);
            if !notice.is_empty() {
                ljos_cli::say_raw!("{notice}");
            }
        }
        SecretCmd::Verify {
            id,
            project,
            all,
            json,
        } => {
            if let Some(ref ticket) = id {
                stop_ticket(ticket);
            }
            let mut argv = vec!["secret".to_string(), "verify".to_string()];
            if let Some(ticket) = id {
                argv.push(ticket);
            }
            if let Some(p) = project {
                argv.push("--project".into());
                argv.push(p);
            }
            if all {
                argv.push("--all".into());
            }
            if json {
                argv.push("--json".into());
            }
            forward_vissue(&argv, None, false)?;
        }
    }
    Ok(())
}

/// The quorum gate on `id`. Met, the reading goes on. Short, it says so
/// and exits 1; short past the deadline, the tracker notes the lapse once
/// and this exits 3. The count is the ballots on the tracker. The published
/// `vissue consensus` has no `--quorum` flag, so this does not ask it for one.
fn quorum_or_exit(id: &str, n: usize, deadline: Option<&str>, json: bool) -> Result<()> {
    let gate = ljos_cli::reap::gate_quorum(id, n, deadline)?;
    match gate {
        ljos_cli::reap::QuorumGate::Met { .. } => Ok(()),
        ljos_cli::reap::QuorumGate::Short { have, needed } => {
            let line = format!("{have} of {needed} needed for a quorum");
            if json {
                ljos_cli::emit!(
                    "{}",
                    serde_json::json!({"quorum": {"issue": id, "needed": n, "lapsed": false, "said": line}})
                );
            } else {
                ljos_cli::tell!("quorum: short, nothing is decided yet: {line}");
            }
            std::process::exit(1);
        }
        ljos_cli::reap::QuorumGate::Lapsed { have, needed } => {
            let line = format!("quorum timed out: {have} of {needed}");
            if json {
                ljos_cli::emit!(
                    "{}",
                    serde_json::json!({"quorum": {"issue": id, "needed": n, "lapsed": true, "said": line}})
                );
            } else {
                ljos_cli::tell!("quorum: lapsed, nothing was decided: {line}");
            }
            std::process::exit(3);
        }
    }
}

/// `ljos hook --prompt --text`: the same prompt hook, run as its own
/// process so it books and marks mail exactly as a runner's call does,
/// then its answer as the plain text the agent would read.
fn prompt_as_text(limit: usize, budget_tokens: Option<usize>) -> Result<()> {
    use std::io::{Read, Write};
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input)?;
    let mut args = vec![
        "hook".to_string(),
        "--prompt".to_string(),
        "--limit".to_string(),
        limit.to_string(),
    ];
    if let Some(budget) = budget_tokens {
        args.push("--budget-tokens".to_string());
        args.push(budget.to_string());
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let mut child = std::process::Command::new(std::env::current_exe()?)
        .args(&args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(input.as_bytes())?;
    }
    let out = child.wait_with_output()?;
    let said = ljos_cli::hook_text(&String::from_utf8_lossy(&out.stdout));
    if said.is_empty() {
        ljos_cli::tell!("Nothing remembered bears on this.");
    } else {
        ljos_cli::tell_raw!("{}", ljos_cli::scan::for_reader(&said, human_color()));
    }
    if !out.status.success() {
        std::process::exit(out.status.code().unwrap_or(1));
    }
    Ok(())
}

#[cfg(test)]
mod seat_flag {
    use super::*;

    fn take(args: &[&str]) -> (Option<String>, Vec<String>) {
        let raw: Vec<std::ffi::OsString> = args.iter().map(Into::into).collect();
        let (seat, kept) = take_seat_flag(&raw);
        let kept = kept
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        (seat, kept)
    }

    #[test]
    fn the_name_after_seat_is_not_the_command() {
        let _env_read = crate::test_env_read_lock();
        // `log` filters by its own `--seat`, so that one stays.
        assert_eq!(
            take(&["ljos", "--seat", "ada", "log", "--seat", "bob"]),
            (
                Some("ada".to_string()),
                vec!["ljos", "log", "--seat", "bob"]
                    .into_iter()
                    .map(String::from)
                    .collect()
            )
        );
        assert_eq!(
            take(&["ljos", "--seat=ada", "log", "--seat", "bob"]),
            take(&["ljos", "--seat", "ada", "log", "--seat", "bob"])
        );
        // A seat named `log` does not keep a later `--seat` for `claims`.
        assert_eq!(
            take(&["ljos", "--seat", "log", "claims", "--seat", "ada"]),
            (
                Some("ada".to_string()),
                vec!["ljos".to_string(), "claims".to_string()]
            )
        );
    }

    fn words(list: &[&str]) -> Vec<String> {
        list.iter().map(|word| word.to_string()).collect()
    }

    #[test]
    fn a_seat_after_the_separator_stays() {
        let _env_read = crate::test_env_read_lock();
        assert_eq!(
            take(&["ljos", "claims", "--", "--seat", "ada"]),
            (None, words(&["ljos", "claims", "--", "--seat", "ada"]))
        );
        assert_eq!(
            take(&["ljos", "--seat", "ada", "claims", "--", "--seat=bob"]),
            (
                Some("ada".to_string()),
                words(&["ljos", "claims", "--", "--seat=bob"])
            )
        );
    }

    #[test]
    fn a_seat_value_that_starts_with_a_dash_is_refused() {
        let _env_read = crate::test_env_read_lock();
        let line = |shown: &str| {
            format!(
                "ljos: --seat got {shown}, which starts with a dash, so put a seat name right after --seat."
            )
        };
        assert_eq!(seat_value_line("--").as_deref(), Some(line("--").as_str()));
        assert_eq!(
            seat_value_line("--no-rote").as_deref(),
            Some(line("--no-rote").as_str())
        );
        assert_eq!(
            seat_value_line("-x=/srv/secret").as_deref(),
            Some(line("a word").as_str())
        );
        assert_eq!(seat_value_line("ada"), None);
        assert_eq!(seat_value_line("ada-2"), None);
        assert_eq!(
            seat_value_line("").as_deref(),
            Some("ljos: --seat needs a value")
        );
        assert_eq!(
            take(&["ljos", "--seat"]),
            (Some(String::new()), words(&["ljos"]))
        );
        assert_eq!(
            take(&["ljos", "--seat="]),
            (Some(String::new()), words(&["ljos"]))
        );
        // The value is still taken off the line, so nothing else reads it.
        assert_eq!(
            take(&["ljos", "claims", "--seat", "--no-rote", "--no-rote"]),
            (
                Some("--no-rote".to_string()),
                words(&["ljos", "claims", "--no-rote"])
            )
        );
    }

    #[test]
    fn a_command_after_a_leading_separator_moves_in_front() {
        let _env_read = crate::test_env_read_lock();
        assert_eq!(
            separator_sentence(&words(&["--", "--seat", "ada", "claims"])).as_deref(),
            Some("ljos: a command goes before --, so run `ljos --seat <value> claims`.")
        );
        assert_eq!(
            separator_sentence(&words(&["--seat", "ada", "--", "claims", "--mine"])).as_deref(),
            Some("ljos: a command goes before --, so run `ljos --seat <value> claims --mine`.")
        );
        assert_eq!(
            separator_sentence(&words(&["--", "--seat=ada", "nonsense"])).as_deref(),
            Some("ljos: a command goes before --, so run `ljos help`.")
        );
        assert_eq!(
            separator_sentence(&words(&["claims", "--", "--seat", "ada"])),
            None
        );
        assert_eq!(separator_sentence(&words(&["claims", "--mine"])), None);
    }

    /// A dash word after the separator prints only as a short plain flag name.
    /// A path, a long token, a space or a quote prints as `<value>`.
    /// So does a seat name that starts with a dash.
    /// `evidence` forwards any word, so its rows show what prints.
    #[test]
    fn the_separator_line_repeats_no_value() {
        let _env_read = crate::test_env_read_lock();
        let line = |shown: &str| format!("ljos: a command goes before --, so run `{shown}`.");
        for (typed, shown) in [
            (
                &["--", "--foo;id", "evidence"][..],
                "ljos evidence -- <value>",
            ),
            (
                &["--", "--token-abcdefghijklmnopqrstuvwxyzX", "evidence"],
                "ljos evidence -- <value>",
            ),
            (
                &["--", "--seat", "--file/srv/secret", "claims"],
                "ljos --seat <value> claims",
            ),
            (
                &["--", "--token secret", "evidence"],
                "ljos evidence -- <value>",
            ),
            (&["--", "--tok'en", "evidence"], "ljos evidence -- <value>"),
            (
                &["--", "--seat", "-hunter2", "claims"],
                "ljos --seat <value> claims",
            ),
            (
                &["--seat", "-hunter2", "--", "claims"],
                "ljos --seat <value> claims",
            ),
            (&["--", "-hunter2", "evidence"], "ljos evidence -- -hunter2"),
            (&["--", "-pdemo", "claims"], "ljos claims -p<value>"),
            (&["--", "claims", "-Pdemo"], "ljos claims -P<value>"),
            (&["-pdemo", "--", "claims"], "ljos claims -p<value>"),
            (
                &["--", "--root", "/srv/secret", "claims"],
                "ljos claims -- --root <value>",
            ),
            (
                &["--", "--root=/srv/secret", "claims"],
                "ljos claims -- --root=<value>",
            ),
            (&["--", "--seat", "ada", "mcp"], "ljos --seat <value> mcp"),
            (&["--", "x", "help"], "ljos help help"),
        ] {
            assert_eq!(
                separator_sentence(&words(typed)),
                Some(line(shown)),
                "{typed:?}"
            );
        }
    }

    /// The command the separator line names parses.
    /// A flag of that command moves after it, and a command that forwards
    /// nothing after `--` gets no `--`.
    /// When no line parses, the line names the help for that command.
    #[test]
    fn the_separator_line_names_a_command_that_parses() {
        let _env_read = crate::test_env_read_lock();
        let line = |shown: &str| format!("ljos: a command goes before --, so run `{shown}`.");
        for (typed, shown) in [
            (&["--mine", "--", "claims"][..], "ljos claims --mine"),
            (
                &["--project=demo", "--", "claims"],
                "ljos claims --project=<value>",
            ),
            (&["--", "help", "--all"], "ljos help --all"),
            (
                &["--seat", "ada", "--mine", "--", "claims"],
                "ljos --seat <value> claims --mine",
            ),
            (
                &["--seat", "ada", "--", "claims", "--mine"],
                "ljos --seat <value> claims --mine",
            ),
            (&["--", "--stale", "claims"], "ljos claims --stale"),
            (&["--days=3", "--", "claims"], "ljos help claims"),
            (&["--", "--mine", "--json", "claims"], "ljos help claims"),
            (&["--mine", "--", "claims", "--json"], "ljos help claims"),
            (
                &["--", "--stale", "--json", "claims"],
                "ljos claims --stale --json",
            ),
        ] {
            assert_eq!(
                separator_sentence(&words(typed)),
                Some(line(shown)),
                "{typed:?}"
            );
        }
    }

    /// A `--` with no command before it still ends the flags, so the `--seat`
    /// after it stays.
    /// `--in-repo` after a `--` stays too, and `--seat` comes off before
    /// `--in-repo` is looked for.
    #[test]
    fn the_separator_holds_with_no_command_before_it() {
        let _env_read = crate::test_env_read_lock();
        assert_eq!(
            take(&["ljos", "--", "--seat", "ada"]),
            (None, words(&["ljos", "--", "--seat", "ada"]))
        );
        let raw: Vec<std::ffi::OsString> = ["ljos", "claims", "--", "--in-repo"]
            .iter()
            .map(Into::into)
            .collect();
        let (in_repo, kept) = take_in_repo_flag(&raw);
        assert!(!in_repo);
        assert_eq!(kept.len(), 4);
        let raw: Vec<std::ffi::OsString> = ["ljos", "--seat", "--in-repo", "claims"]
            .iter()
            .map(Into::into)
            .collect();
        let (seat, in_repo, kept) = take_process_flags(&raw);
        assert_eq!(seat.as_deref(), Some("--in-repo"));
        assert!(!in_repo);
        assert_eq!(
            kept,
            vec![std::ffi::OsString::from("ljos"), "claims".into()]
        );
    }

    /// A claims flag ljos reads goes before `--`, and `--in-repo` goes in
    /// front.
    /// Every other word after `--` is a `vissue claims` flag or its value, or
    /// the line names the help.
    /// So does a forward mixed with `--mine` or `--stale`.
    /// A word vissue refuses names nothing.
    #[test]
    fn claims_words_after_the_separator_are_ones_vissue_takes() {
        let _env_read = crate::test_env_read_lock();
        let line = |shown: &str| format!("ljos: a command goes before --, so run `{shown}`.");
        for (typed, shown) in [
            (&["--", "claims", "--json"][..], "ljos claims --json"),
            (&["--", "--json", "claims"], "ljos claims --json"),
            (&["--", "claims", "-p", "demo"], "ljos claims -p <value>"),
            (&["--", "--in-repo=1", "claims"], "ljos --in-repo claims"),
            (&["--", "claims", "--root"], "ljos help claims"),
            (
                &["--", "claims", "--prefix", "x", "--no-route"],
                "ljos claims -- --prefix <value> --no-route",
            ),
            (&["--mine", "--", "claims", "--root"], "ljos help claims"),
            (
                &["--mine", "--", "claims", "--no-route"],
                "ljos help claims",
            ),
            (
                &["--", "--stale", "claims", "--prefix=x"],
                "ljos help claims",
            ),
        ] {
            assert_eq!(
                separator_sentence(&words(typed)),
                Some(line(shown)),
                "{typed:?}"
            );
        }
        // vissue refuses this word, so the hint names nothing.
        assert_eq!(
            separator_sentence(&words(&["--", "--not-a-flag", "claims"])),
            None
        );
        // A `--days` beside it, in either spelling, is a claims flag of ljos,
        // so the line names the help.
        for typed in [
            &["--", "--not-a-flag", "--days", "3", "claims"][..],
            &["--", "--not-a-flag", "--days=3", "claims"],
        ] {
            assert_eq!(
                separator_sentence(&words(typed)),
                Some(line("ljos help claims")),
                "{typed:?}"
            );
        }
    }

    /// Shape 4: a dash value after `--` is not a claims line.
    #[test]
    fn claims_hint_vissue_refuses_a_dash_value() {
        let _env_read = crate::test_env_read_lock();
        for typed in [
            &["--", "--foo;id", "claims"][..],
            &["--", "--/srv/secret", "claims"],
        ] {
            assert_eq!(separator_sentence(&words(typed)), None, "{typed:?}");
        }
    }

    /// Shape 5: a long token after `--` is not a claims line.
    #[test]
    fn claims_hint_vissue_refuses_a_long_token() {
        let _env_read = crate::test_env_read_lock();
        assert_eq!(
            separator_sentence(&words(&[
                "--",
                "--token-abcdefghijklmnopqrstuvwxyz",
                "claims"
            ])),
            None
        );
    }

    /// `--json=true` is a value on a flag that takes none.
    #[test]
    fn claims_hint_vissue_refuses_a_json_value() {
        let _env_read = crate::test_env_read_lock();
        for typed in [
            &["--", "--json=true", "claims"][..],
            &["--", "--json=<value>", "claims"],
        ] {
            assert_eq!(separator_sentence(&words(typed)), None, "{typed:?}");
        }
    }

    /// An unknown flag, and a bare value, are not claims lines.
    #[test]
    fn claims_hint_vissue_refuses_an_unknown_flag() {
        let _env_read = crate::test_env_read_lock();
        for typed in [
            &["--", "--not-a-flag", "claims"][..],
            &["--", "--foo", "claims"],
        ] {
            assert_eq!(separator_sentence(&words(typed)), None, "{typed:?}");
        }
    }

    /// With `claims` first after `--`, a word vissue refuses names the help
    /// for `claims`.
    /// clap reports `claims` itself there, and the closest command to it is
    /// `claim`, so no line would otherwise name a command that parses.
    #[test]
    fn claims_first_after_the_separator_names_its_help() {
        let _env_read = crate::test_env_read_lock();
        let help = "ljos: a command goes before --, so run `ljos help claims`.";
        for typed in [
            &["--", "claims", "x"][..],
            &["--", "claims", "--json=true"],
            &["--", "claims", "--not-a-flag"],
            &["--", "claims", "--foo;id"],
            &["--", "claims", "--root", "-hunter2"],
            &["--", "claims", "--no-route=true"],
        ] {
            assert_eq!(
                separator_sentence(&words(typed)).as_deref(),
                Some(help),
                "{typed:?}"
            );
        }
    }

    /// vissue reads a dash word after `--root` or `--prefix` as a flag, and
    /// refuses `=` on `--no-route`.
    /// Neither line is named, so the dash word is not repeated.
    #[test]
    fn claims_hint_vissue_refuses_a_dash_flag_value() {
        let _env_read = crate::test_env_read_lock();
        for typed in [
            &["--", "--root", "--foo", "claims"][..],
            &["--", "--prefix", "--x", "claims"],
            &["--", "--root", "-hunter2", "claims"],
            &["--", "--root", "--no-route", "claims"],
            &["--", "--prefix", "--", "claims"],
            &["--", "--no-route=true", "claims"],
            &["--", "--no-route=1", "claims"],
        ] {
            assert_eq!(separator_sentence(&words(typed)), None, "{typed:?}");
        }
        assert_eq!(
            separator_sentence(&words(&["--no-route=true", "--", "claims"])).as_deref(),
            Some("ljos: a command goes before --, so run `ljos help claims`.")
        );
    }

    /// `--in-repo=1` and `--in-repo=true` go in front as `--in-repo`.
    #[test]
    fn claims_hint_vissue_refuses_in_repo_equals() {
        let _env_read = crate::test_env_read_lock();
        let line = |shown: &str| format!("ljos: a command goes before --, so run `{shown}`.");
        for typed in [
            &["--", "--in-repo=1", "claims"][..],
            &["--", "--in-repo=true", "claims"],
        ] {
            assert_eq!(
                separator_sentence(&words(typed)),
                Some(line("ljos --in-repo claims")),
                "{typed:?}"
            );
        }
    }

    /// `--in-repo=0` and `--in-repo=false` mean the switch is off, so no line
    /// names the bare `--in-repo`.
    #[test]
    fn an_in_repo_value_that_turns_it_off_names_no_run_line() {
        let _env_read = crate::test_env_read_lock();
        let line = |shown: &str| format!("ljos: a command goes before --, so run `{shown}`.");
        for (typed, shown) in [
            (&["--", "--in-repo=0", "claims"][..], None),
            (&["--", "--in-repo=false", "claims"], None),
            (
                &["--in-repo=false", "--", "claims"],
                Some("ljos help claims"),
            ),
            (&["--", "claims", "--in-repo=0"], Some("ljos help claims")),
            (
                &["--", "--in-repo=false", "evidence"],
                Some("ljos help evidence"),
            ),
        ] {
            assert_eq!(
                separator_sentence(&words(typed)),
                shown.map(line),
                "{typed:?}"
            );
        }
    }

    /// A word right after a flag before `--` is that flag's value, unless it
    /// names a command.
    /// After `--`, a word right after `--seat` or a flag that always takes a
    /// value names no command, and neither does one after `--root` or
    /// `--prefix`.
    #[test]
    fn a_flag_value_names_no_command() {
        let _env_read = crate::test_env_read_lock();
        let line = |shown: &str| format!("ljos: a command goes before --, so run `{shown}`.");
        for (typed, shown) in [
            (
                &["--project", "demo", "--", "claims"][..],
                Some("ljos claims --project <value>"),
            ),
            (
                &["-p", "demo", "--", "claims"],
                Some("ljos claims -p <value>"),
            ),
            (
                &["--by", "ada", "--", "claims"],
                Some("ljos claims --by <value>"),
            ),
            (
                &["--agent", "ada", "--", "claims"],
                Some("ljos claims --agent <value>"),
            ),
            (
                &["--stale", "--days", "3", "--", "claims"],
                Some("ljos claims --stale --days <value>"),
            ),
            (
                &["--", "--seat", "file", "claims"],
                Some("ljos --seat <value> claims"),
            ),
            (
                &["--", "--project", "file", "claims"],
                Some("ljos claims --project <value>"),
            ),
            (
                &["--", "--root", "file", "claims"],
                Some("ljos claims -- --root <value>"),
            ),
            (
                &["--", "--prefix", "list", "claims"],
                Some("ljos claims -- --prefix <value>"),
            ),
            (
                &["--", "--prefix", "help", "claims"],
                Some("ljos claims -- --prefix <value>"),
            ),
            (&["--by", "list", "--", "claims"], None),
            (&["demo", "--", "claims"], None),
        ] {
            assert_eq!(
                separator_sentence(&words(typed)),
                shown.map(line),
                "{typed:?}"
            );
        }
    }

    /// The check parses the words as typed, so a day count parses.
    /// The line still prints `<value>` for it.
    #[test]
    fn the_separator_check_reads_the_typed_values() {
        let _env_read = crate::test_env_read_lock();
        let line = |shown: &str| format!("ljos: a command goes before --, so run `{shown}`.");
        for (typed, shown) in [
            (
                &["--stale", "--days=3", "--", "claims"][..],
                "ljos claims --stale --days=<value>",
            ),
            (
                &["--", "claims", "--stale", "--days=3"],
                "ljos claims --stale --days=<value>",
            ),
            (
                &["--stale", "--days=soon", "--", "claims"],
                "ljos help claims",
            ),
        ] {
            assert_eq!(
                separator_sentence(&words(typed)),
                Some(line(shown)),
                "{typed:?}"
            );
        }
    }

    /// `main` reads a dash seat value off the whole line, so `hookd` and `mcp`
    /// never start with one.
    #[test]
    fn a_dash_seat_value_is_read_before_any_command() {
        let _env_read = crate::test_env_read_lock();
        let line =
            "ljos: --seat got --, which starts with a dash, so put a seat name right after --seat.";
        let raw =
            |typed: &[&str]| -> Vec<std::ffi::OsString> { typed.iter().map(Into::into).collect() };
        for typed in [
            &["ljos", "hookd", "--seat", "--"][..],
            &["ljos", "--seat", "--", "mcp"],
            &["ljos", "mcp", "--seat", "--"],
        ] {
            assert_eq!(
                dash_seat_line(&raw(typed)).as_deref(),
                Some(line),
                "{typed:?}"
            );
        }
        assert_eq!(
            dash_seat_line(&raw(&["ljos", "mcp", "--seat", "ada"])),
            None
        );
        assert_eq!(dash_seat_line(&raw(&["ljos", "hookd"])), None);
    }

    #[test]
    fn the_process_flags_come_off_after_the_command_too() {
        let _env_read = crate::test_env_read_lock();
        let typed = [
            "ljos",
            "claims",
            "--mine",
            "--seat",
            "ada",
            "--in-repo",
            "--root",
        ];
        let raw: Vec<std::ffi::OsString> = typed.iter().map(Into::into).collect();
        let (seat, in_repo, kept) = take_process_flags(&raw);
        let kept: Vec<String> = kept
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            (seat, in_repo, kept),
            (
                Some("ada".to_string()),
                true,
                words(&["ljos", "claims", "--mine", "--root"])
            )
        );
    }
}

#[cfg(test)]
mod help_list {
    use super::*;

    fn command_lines(help: &str) -> Vec<&str> {
        help.lines()
            .filter_map(|line| {
                let rest = line.strip_prefix("  ")?;
                if rest.starts_with('-') || rest.starts_with(' ') {
                    return None;
                }
                rest.split_whitespace().next()
            })
            .collect()
    }

    #[test]
    fn every_command_is_in_one_group() {
        let _env_read = crate::test_env_read_lock();
        // A test thread's stack is 2 MiB. Building this command tree needs
        // the 8 MiB a normal `ljos` process gets.
        let ran = std::thread::Builder::new()
            .stack_size(8 * 1024 * 1024)
            .spawn(every_command_is_in_one_group_inner)
            .expect("spawn");
        ran.join().expect("the help check panicked");
    }

    fn every_command_is_in_one_group_inner() {
        let cmd = Cli::command();
        help_groups::groups_match(&cmd).unwrap_or_else(|err| panic!("{err}"));
        let short = help_groups::render(&cmd, false);
        let all = help_groups::render(&cmd, true);
        for heading in [
            "Start:",
            "Daily:",
            "Tracker:",
            "Memory:",
            "Coordination:",
            "Admin:",
        ] {
            assert!(short.contains(heading), "{heading} missing\n{short}");
        }
        let start = short.find("Start:").expect("Start");
        let daily = short.find("Daily:").expect("Daily");
        assert!(start < daily);
        let first = command_lines(&short[start..daily]);
        assert_eq!(
            first,
            [
                "doctor", "onboard", "protocol", "prefer", "remember", "search", "sitting",
                "finish", "due", "help",
            ]
        );
        let admin = short.find("Admin:").expect("Admin");
        assert_eq!(
            command_lines(&short[admin..]).first().copied(),
            Some("policy")
        );
        for name in ["merge-org", "hook", "bump-plan", "retire-notes", "slot"] {
            assert!(
                !command_lines(&short).contains(&name),
                "{name} is on the short list"
            );
            assert!(
                command_lines(&all).contains(&name),
                "{name} is missing from help --all"
            );
        }
        assert!(short.contains("`ljos help --all` lists every command."));
        // A command's other names are on its row, and only on its row, on
        // the short list and under `help --all` alike.
        for page in [&short, &all] {
            let row = |name: &str| {
                page.lines()
                    .find(|line| line.split_whitespace().next() == Some(name))
                    .unwrap_or_else(|| panic!("{name} has no row\n{page}"))
                    .to_string()
            };
            assert!(row("doctor").ends_with(" [alias: status]"), "{page}");
            assert!(row("list").ends_with(" [alias: ls]"), "{page}");
            assert!(!row("ready").contains("[alias"), "{page}");
            assert_eq!(page.matches("[alias").count(), 2, "{page}");
        }
        assert_eq!(
            cmd.get_about().map(|text| text.to_string()).as_deref(),
            Some(ABOUT_LINE)
        );
    }
}

#[cfg(test)]
mod file_type_flag {
    use super::*;

    #[test]
    fn a_known_type_is_filed_in_lowercase() {
        let _env_read = crate::test_env_read_lock();
        // Parsing builds the whole command tree, which needs more than a
        // test thread's 2 MiB stack.
        let ran = std::thread::Builder::new()
            .stack_size(8 * 1024 * 1024)
            .spawn(|| {
                let mut cmd = Cli::try_parse_from(["ljos", "file", "-t", "Bug", "Pick a codec"])
                    .expect("parse")
                    .cmd;
                let mut types = ljos_cli::file_type::Settler::default();
                assert_eq!(settle_file_type(&mut cmd, &mut types), None);
                let Cmd::File { kind, .. } = cmd else {
                    panic!("not file");
                };
                assert_eq!(kind.as_deref(), Some("bug"));
            })
            .expect("spawn");
        ran.join().expect("the type check panicked");
    }

    #[test]
    fn a_checked_type_is_filed_in_lowercase() {
        let _env_read = crate::test_env_read_lock();
        let ran = std::thread::Builder::new()
            .stack_size(8 * 1024 * 1024)
            .spawn(|| {
                let mut cmd = Cli::try_parse_from([
                    "ljos",
                    "file",
                    "-t",
                    "Relic",
                    "--type-checked",
                    "Pick a codec",
                ])
                .expect("parse")
                .cmd;
                let mut types = ljos_cli::file_type::Settler::default();
                assert_eq!(settle_file_type(&mut cmd, &mut types), None);
                let Cmd::File { kind, .. } = cmd else {
                    panic!("not file");
                };
                assert_eq!(kind.as_deref(), Some("relic"));
            })
            .expect("spawn");
        ran.join().expect("the type check panicked");
    }
}

#[cfg(test)]
mod usage_hint {
    use super::*;

    /// The run line in the extra-word line for `args`, the words after `ljos`,
    /// when clap names `typed` as the extra word.
    fn file_body_run(args: &[&str], typed: &str) -> String {
        let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
        let line = command_sentence(typed, &args);
        let run = line
            .split_once("so run `")
            .and_then(|(_, rest)| rest.split_once('`'))
            .map(|(run, _)| run.to_string());
        run.unwrap_or_else(|| panic!("no run line: {line}"))
    }

    /// The run line, with each `<value>` filled in, parses as `file`.
    /// `--body` gets `BODY` and every other value gets `V`, so the title must
    /// be `V`.
    fn file_body_parses(run: &str) {
        let filled = run
            .replace("--body <value>", "--body BODY")
            .replace("<value>", "V");
        let words: Vec<String> = filled.split_whitespace().map(str::to_string).collect();
        // Parsing builds the whole command tree, which needs more than a test
        // thread's 2 MiB stack.
        let ran = std::thread::Builder::new()
            .stack_size(8 * 1024 * 1024)
            .spawn(move || {
                let cli =
                    Cli::try_parse_from(words).unwrap_or_else(|err| panic!("{filled}: {err}"));
                let Cmd::File { title, body, .. } = cli.cmd else {
                    panic!("{filled}: not file");
                };
                assert_eq!(title.as_deref(), Some("V"), "{filled}");
                assert_eq!(body.as_deref(), Some("BODY"), "{filled}");
            })
            .expect("spawn");
        ran.join().expect("the run line did not parse");
    }

    #[test]
    fn a_body_line_after_the_separator_runs() {
        let _env_read = crate::test_env_read_lock();
        let run = file_body_run(&["file", "--", "a title", "extra"], "extra");
        assert_eq!(run, "ljos file --body <value> -- <value>");
        file_body_parses(&run);
    }

    /// A second `--` after the title of `file` is an extra word, and so is an
    /// empty one.
    /// Each line names it and moves it to `--body`.
    #[test]
    fn a_second_separator_or_an_empty_word_after_the_title_is_extra() {
        let _env_read = crate::test_env_read_lock();
        let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        assert_eq!(
            command_sentence("--", &words(&["file", "--", "t", "--", "x"])),
            "ljos: file got a second -- after its title, so run \
             `ljos file --body <value> -- <value>` to make it the body, or see \
             `ljos file --help`."
        );
        assert_eq!(
            command_sentence("", &words(&["file", "t", ""])),
            "ljos: file got an empty word after its title, so run \
             `ljos file <value> --body <value>` to make it the body, or see \
             `ljos file --help`."
        );
        file_body_parses(&file_body_run(&["file", "--", "t", "--", "x"], "--"));
        file_body_parses(&file_body_run(&["file", "t", ""], ""));
    }

    /// A dash word is a value only after a `--` that follows a command.
    #[test]
    fn a_dash_word_after_the_separator_of_a_command_is_a_value() {
        let _env_read = crate::test_env_read_lock();
        let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        assert!(after_separator(
            "--",
            &words(&["file", "--", "t", "--", "x"])
        ));
        assert!(after_separator(
            "-x",
            &words(&["show", "demo-1", "--", "-x"])
        ));
        assert!(!after_separator(
            "--bogus",
            &words(&["file", "--bogus", "--", "t"])
        ));
        assert!(!after_separator(
            "--seat",
            &words(&["--", "--seat", "ada", "claims"])
        ));
        assert!(!after_separator(
            "--bogus",
            &words(&["file", "t", "--bogus"])
        ));
        // clap names the first copy, which comes before the `--`.
        assert!(!after_separator(
            "--bogus",
            &words(&["file", "--bogus", "--", "--bogus"])
        ));
        assert!(!after_separator("-x", &words(&["file", "-x", "--", "-x"])));
        // A seat name is not a copy.
        assert!(after_separator(
            "-x",
            &words(&["--seat", "-x", "show", "demo-1", "--", "-x"])
        ));
        // A seat name equal to the word is not the word after the `--`.
        assert!(!after_separator(
            "-x",
            &words(&["--seat", "-x", "file", "--", "t"])
        ));
    }

    /// A flag the verb takes is accepted before the `--`, so the same word
    /// after it is the extra one.
    /// Every spelling of `file` is covered, short and long.
    /// A joined copy of an unknown flag is still the copy clap names.
    /// A seat value that `log` or `mesh pull` keeps is still that copy.
    #[test]
    fn a_flag_the_verb_takes_before_the_separator_is_not_the_copy() {
        let _env_read = crate::test_env_read_lock();
        let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        for (typed, args) in [
            ("--top", &["file", "--top", "t", "--", "--top"][..]),
            ("--json", &["file", "--json", "t", "--", "--json"]),
            ("-q", &["file", "-q", "t", "--", "-q"]),
            ("-p", &["file", "-p", "demo", "t", "--", "-p"]),
            (
                "--parent",
                &["file", "--parent", "demo", "t", "--", "--parent"],
            ),
            (
                "--parent",
                &["file", "--parent=demo", "t", "--", "--parent"],
            ),
            ("--json", &["show", "demo-1", "--json", "--", "--json"]),
            ("--all", &["show", "demo-1", "--all", "--", "--all"]),
            ("--verbose", &["file", "--verbose", "t", "--", "--verbose"]),
            ("-t", &["file", "-t", "bug", "t", "--", "-t"]),
            ("--type", &["file", "--type", "bug", "t", "--", "--type"]),
            ("--body", &["file", "t", "--body", "hello", "--", "--body"]),
            (
                "--project",
                &["file", "--project", "demo", "t", "--", "--project"],
            ),
            (
                "--parent",
                &["file", "t", "--parent", "x", "--", "--parent"],
            ),
            ("--seat", &["log", "--seat", "bob", "--", "--seat"]),
            // `--seat` and its name are taken off before clap reads the line.
            ("--seat", &["--seat", "ada", "file", "t", "--", "--seat"]),
            ("--seat", &["file", "--seat", "ada", "t", "--", "--seat"]),
            // A process `--seat` before `log` is taken off, so its name is not a copy.
            ("-x", &["--seat", "-x", "log", "--", "-x"]),
        ] {
            assert!(after_separator(typed, &words(args)), "{args:?}");
        }
        // The same holds for every other spelling `file` accepts.
        let file_flags = words_at(&words(&["file"]));
        for flag in &file_flags.flags {
            let args = vec![
                "file".to_string(),
                flag.clone(),
                "t".to_string(),
                "--".to_string(),
                flag.clone(),
            ];
            assert!(after_separator(flag, &args), "{flag}");
        }
        for (typed, args) in [
            ("--bogus", &["file", "--bogus=foo", "--", "--bogus"][..]),
            ("-x", &["file", "-xfoo", "--", "-x"]),
            ("--bogus", &["file", "t", "--bogus=foo", "--", "--bogus"]),
            // A command that keeps its own `--seat` leaves the word to clap.
            ("-x", &["log", "--seat", "-x", "--", "extra"]),
            ("-x", &["mesh", "pull", "--seat", "-x", "--", "/tmp"]),
            // That kept value is the copy when the same flag is repeated after `--`.
            ("-x", &["log", "--seat", "-x", "--", "-x"]),
            ("-x", &["mesh", "pull", "--seat", "-x", "--", "-x"]),
        ] {
            assert!(!after_separator(typed, &words(args)), "{args:?}");
        }
    }

    /// The name after `--seat` is not a word of the command line, even when it
    /// is spelled like the stop word.
    #[test]
    fn a_seat_name_spelled_like_the_flag_does_not_end_the_path() {
        let _env_read = crate::test_env_read_lock();
        let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        assert_eq!(
            command_words(&words(&["--seat", "-x", "file", "-x"]), "-x"),
            ["file"]
        );
        assert_eq!(
            flag_sentence("-x", &words(&["--seat", "-x", "file", "-x"])),
            "ljos: file has no flag -x, so run `ljos file --help`."
        );
    }

    /// An exact command after a leading `--` keeps the separator line.
    /// A command before the `--` names the help for the one after it.
    /// A line that does not run names the help too.
    #[test]
    fn a_command_after_a_leading_separator_names_its_help() {
        let _env_read = crate::test_env_read_lock();
        let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        for (typed, args, help) in [
            ("--seat", &["--", "--seat", "ada", "claims"][..], "seat"),
            ("seat", &["--", "seat", "word"], "seat"),
            // A command typed exactly is named too.
            ("up", &["mesh", "--", "up"], "mesh up"),
            ("add", &["seat", "--", "add", "ada"], "seat add"),
        ] {
            assert_eq!(
                command_sentence(typed, &words(args)),
                format!("ljos: a command goes before --, so run `ljos help {help}`."),
                "{args:?}"
            );
            assert!(line_parses(&format!("ljos help {help}")), "{help}");
        }
        // `pick_verb` returns none for these exact commands.
        // The line is the one a leading `--` shows.
        for (typed, args, shown) in [
            ("mesh", &["--", "mesh", "up"][..], "ljos mesh up"),
            // `doctor` has no nearby spelling.
            ("doctor", &["--", "doctor"], "ljos doctor"),
        ] {
            let line = format!("ljos: a command goes before --, so run `{shown}`.");
            assert_eq!(command_sentence(typed, &words(args)), line, "{args:?}");
            assert_eq!(
                separator_sentence(&words(args)).as_deref(),
                Some(line.as_str()),
                "{args:?}"
            );
            assert!(line_parses(shown), "{shown}");
        }
        assert!(!line_parses("ljos -- seat <value>"));
    }

    /// A mistyped command before a `--` is not told to go before it.
    /// When the swapped line does not run, the line names the help.
    /// A swapped line that runs is still named.
    #[test]
    fn a_mistyped_command_before_the_separator_names_its_help() {
        let _env_read = crate::test_env_read_lock();
        let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        assert_eq!(
            command_sentence("upp", &words(&["mesh", "upp", "--", "x"])),
            "ljos: no command upp, and the closest is up, so run `ljos help mesh up`."
        );
        assert!(line_parses("ljos help mesh up"));
        assert_eq!(
            command_sentence("upp", &words(&["mesh", "--", "upp"])),
            "ljos: a command goes before --, so run `ljos help mesh up`."
        );
        assert_eq!(
            command_sentence("ad", &words(&["seat", "ad", "--", "x"])),
            "ljos: no command ad, and the closest is add, so run `ljos seat add -- <value>`."
        );
        assert!(line_parses("ljos seat add -- <value>"));
    }

    #[test]
    fn a_body_line_keeps_a_joined_short_value() {
        let _env_read = crate::test_env_read_lock();
        for (flag, shown) in [
            ("-pdemo", "-p<value>"),
            ("-tbug", "-t<value>"),
            ("-p=demo", "-p=<value>"),
        ] {
            let run = file_body_run(&["file", flag, "a title", "extra"], "extra");
            assert_eq!(run, format!("ljos file {shown} <value> --body <value>"));
            file_body_parses(&run);
        }
    }

    /// Each case runs the extra-word line and parses the run line it prints.
    fn file_body_cases(cases: &[(&[&str], &str, &str)]) {
        for (args, typed, want) in cases {
            let run = file_body_run(args, typed);
            assert_eq!(run, *want, "{args:?}");
            file_body_parses(&run);
        }
    }

    #[test]
    fn a_body_line_moves_the_extra_word_by_place() {
        let _env_read = crate::test_env_read_lock();
        // A flag value equal to the extra word is a value, wherever it is.
        file_body_cases(&[
            (
                &["file", "a title", "notes", "--parent", "notes"][..],
                "notes",
                "ljos file <value> --body <value> --parent <value>",
            ),
            (
                &["file", "a title", "extra", "--project", "extra"][..],
                "extra",
                "ljos file <value> --body <value> --project <value>",
            ),
        ]);
    }

    #[test]
    fn a_value_spelled_like_the_verb_is_a_value() {
        let _env_read = crate::test_env_read_lock();
        file_body_cases(&[
            (
                &["file", "--parent", "file", "a title", "extra"][..],
                "extra",
                "ljos file --parent <value> <value> --body <value>",
            ),
            (
                &["file", "file", "extra"][..],
                "extra",
                "ljos file <value> --body <value>",
            ),
        ]);
    }

    #[test]
    fn every_value_flag_of_file_skips_its_value() {
        let _env_read = crate::test_env_read_lock();
        let plain = "ljos: file got the extra word extra, so run `ljos file --help`.";
        // Each of these conflicts with the title or needs another flag.
        // The body line would not run with it. `--scope` needs `--encrypt`.
        let refused = ["--from", "--quorum", "--deadline", "--scope"];
        let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        // A number is a valid quorum, and `--deadline` needs `--quorum`.
        // A word in place of the quorum would not run.
        let pair = [
            "file",
            "--quorum",
            "2",
            "--deadline",
            "2026-01-01T00:00:00Z",
            "a title",
            "extra",
        ];
        assert_eq!(command_sentence("extra", &words(&pair)), plain);
        let here = words_at(&["file".to_string()]);
        for flag in here.value_flags.iter().filter(|flag| *flag != "--body") {
            let typed = ["file", flag.as_str(), "1", "a title", "extra"];
            let args: Vec<String> = typed.iter().map(|arg| arg.to_string()).collect();
            if refused.contains(&flag.as_str()) {
                assert_eq!(command_sentence("extra", &args), plain, "{flag}");
                continue;
            }
            let run = file_body_run(&typed, "extra");
            let want = format!("ljos file {flag} <value> <value> --body <value>");
            assert_eq!(run, want, "{flag}");
            file_body_parses(&run);
        }
    }

    #[test]
    fn a_body_line_keeps_long_values_and_short_clusters() {
        let _env_read = crate::test_env_read_lock();
        file_body_cases(&[
            (
                &["file", "--parent=demo", "a title", "extra"][..],
                "extra",
                "ljos file --parent=<value> <value> --body <value>",
            ),
            (
                &["file", "--project=demo", "a title", "extra"][..],
                "extra",
                "ljos file --project=<value> <value> --body <value>",
            ),
            (
                &["file", "-qpdemo", "a title", "extra"][..],
                "extra",
                "ljos file -qp<value> <value> --body <value>",
            ),
        ]);
    }

    /// The word at the extra place must be the word clap named.
    /// Any other word gives the plain line.
    #[test]
    fn a_body_line_needs_the_named_word_at_the_extra_place() {
        let _env_read = crate::test_env_read_lock();
        let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        assert_eq!(
            command_sentence("other", &words(&["file", "a title", "extra"])),
            "ljos: file got the extra word other, so run `ljos file --help`."
        );
    }

    /// Each suggested command parses, or asks for help, so following it cannot
    /// lead back to the line that printed it.
    #[test]
    fn a_suggested_line_parses_so_it_cannot_loop() {
        let _env_read = crate::test_env_read_lock();
        for (args, typed) in [
            (&["mesh", "mesh"][..], "mesh"),
            (&["mesh", "xyzzy"][..], "xyzzy"),
            (&["mesh", "pull", "pull"][..], "pull"),
            (&["shwo", "demo-kiln"][..], "shwo"),
            (&["file", "a title", "file"][..], "file"),
            (&["show", "demo-kiln", "show"][..], "show"),
        ] {
            let list: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
            let line = command_sentence(typed, &list);
            let run = file_body_run(args, typed);
            let words: Vec<String> = run
                .replace("<value>", "V")
                .split_whitespace()
                .map(str::to_string)
                .collect();
            let ran = std::thread::Builder::new()
                .stack_size(8 * 1024 * 1024)
                .spawn(move || match Cli::try_parse_from(words) {
                    Ok(_) => Ok(()),
                    Err(err)
                        if matches!(
                            err.kind(),
                            clap::error::ErrorKind::DisplayHelp
                                | clap::error::ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
                        ) =>
                    {
                        Ok(())
                    }
                    Err(err) => Err(err.to_string()),
                })
                .expect("spawn")
                .join()
                .expect("the parse panicked");
            assert!(ran.is_ok(), "{args:?}: {line}\n{ran:?}");
        }
        let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        assert_eq!(
            command_sentence("mesh", &words(&["mesh", "mesh"])),
            "ljos: that is not a command, so run `ljos mesh --help`."
        );
    }

    /// A repeated verb in another case is still the verb, not a command
    /// near it.
    #[test]
    fn a_repeated_verb_in_another_case_is_not_matched() {
        let _env_read = crate::test_env_read_lock();
        let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        for typed in ["MESH", "Mesh"] {
            assert_eq!(
                command_sentence(typed, &words(&["mesh", typed])),
                "ljos: that is not a command, so run `ljos mesh --help`.",
                "{typed}"
            );
        }
        assert_eq!(
            command_sentence("FILE", &words(&["file", "a title", "FILE"])),
            "ljos: file got the extra word FILE after its title, so run `ljos file <value> --body <value>` to make it the body, or see `ljos file --help`."
        );
    }

    #[test]
    fn a_body_line_drops_a_second_extra_word() {
        let _env_read = crate::test_env_read_lock();
        let run = file_body_run(&["file", "a title", "one", "two"], "one");
        assert_eq!(run, "ljos file <value> --body <value>");
        file_body_parses(&run);
    }

    #[test]
    fn an_extra_word_equal_to_the_verb_is_named_as_extra() {
        let _env_read = crate::test_env_read_lock();
        let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        assert_eq!(
            command_sentence("file", &words(&["file", "a title", "file"])),
            "ljos: file got the extra word file after its title, so run `ljos file <value> --body <value>` to make it the body, or see `ljos file --help`."
        );
        assert_eq!(
            command_sentence("show", &words(&["show", "demo-kiln", "show"])),
            "ljos: show got the extra word show, so run `ljos show --help`."
        );
        file_body_parses(&file_body_run(&["file", "a title", "file"], "file"));
    }

    /// The extra word is named only when it is short and plain.
    /// Tokens, paths, long words and quoted words print as `an extra word`.
    #[test]
    fn an_extra_word_is_named_only_when_it_is_plain() {
        let _env_read = crate::test_env_read_lock();
        for (typed, phrase) in [
            ("hello", "the extra word hello"),
            ("re-run", "the extra word re-run"),
            ("Re-Run", "an extra word"),
            ("RE-run", "an extra word"),
            ("Hello", "the extra word Hello"),
            ("FILE", "the extra word FILE"),
            ("tok_live_secret", "an extra word"),
            ("ghp-AbCdEfGhIjKlMnOpQrSt", "an extra word"),
            ("pk-live-Abcdefghi", "an extra word"),
            ("QwErTyUiOpAsDfGhJkLzXcVb", "an extra word"),
            ("hELLO", "an extra word"),
            ("/srv/secret", "an extra word"),
            ("/", "an extra word"),
            ("a/b", "an extra word"),
            ("docs/notes", "an extra word"),
            ("abcdefghijklmnopqrstuvwxyz", "an extra word"),
            ("it's", "an extra word"),
            ("\"body\"", "an extra word"),
        ] {
            assert_eq!(extra_word_phrase(typed), phrase, "{typed}");
        }
        let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        assert_eq!(
            command_sentence(
                "tok_live_secret",
                &words(&["show", "demo-kiln", "tok_live_secret"])
            ),
            "ljos: show got an extra word, so run `ljos show --help`."
        );
    }

    /// Every line that names a typed word back takes it from [`shown_word`].
    /// A word is named only when it is short, plain and in one case.
    #[test]
    fn a_typed_word_is_named_only_when_short_plain_and_in_one_case() {
        let _env_read = crate::test_env_read_lock();
        for word in [
            "hello",
            "re-run",
            "Hello",
            "FILE",
            "search-search-search-abc",
            "ba-sh",
            "Re-run",
            "RE-RUN",
        ] {
            assert_eq!(shown_word(word), Some(word), "{word}");
        }
        for word in [
            "tok_live_secret",
            "note_add",
            "ba_sh",
            "ghp-AbCdEfGhIjKlMnOpQrSt",
            "ShoW",
            "BaSh",
            "hELLO",
            "RE-run",
            "Re-Run",
            "search-search-search-abcd",
            "abcdefghijklmnopqrstuvwxyz",
            "",
            "hello.",
            "re.run",
            "end.of",
            "a.b",
            "hello world",
            "hello1",
        ] {
            assert_eq!(shown_word(word), None, "{word}");
        }
        let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        for (typed, args, start) in [
            (
                "ShoW",
                &["ShoW", "demo-1"][..],
                "ljos: no command, and the closest is show,",
            ),
            (
                "note_add",
                &["note_add", "x"],
                "ljos: no command, and the closest is note,",
            ),
        ] {
            let line = command_sentence(typed, &words(args));
            assert!(line.starts_with(start), "{line}");
            assert!(!line.contains(typed), "{line}");
        }
    }

    /// `lessons_sentence` and `listing_sentence` fold the case of a word to
    /// find it in a list, and then name the word as typed only through
    /// [`shown_word`].
    #[test]
    fn a_lessons_or_listing_word_is_named_only_through_shown_word() {
        let _env_read = crate::test_env_read_lock();
        let lessons = "To find lessons run `ljos search \"<words>\"`, to save one run `ljos remember \"The lexical default is BM25+.\"`, and to review the ones waiting run `ljos proposals`.";
        let listing =
            "and the closest is ready, so run `ljos ready`. `ljos claims` lists what is held.";
        for (typed, named) in [
            ("lessons", " lessons"),
            ("Lessons", " Lessons"),
            ("LESSONS", " LESSONS"),
            ("lore", " lore"),
            ("LeSsOnS", ""),
            ("lEsSoNs", ""),
            ("leSSOns", ""),
            ("LeArNiNgS", ""),
            ("LoRe", ""),
        ] {
            assert_eq!(
                lessons_sentence(typed),
                format!("ljos: no command{named}. {lessons}"),
                "{typed}"
            );
        }
        for (typed, named) in [
            ("issues", " issues"),
            ("ISSUES", " ISSUES"),
            ("Todo", " Todo"),
            ("IsSuEs", ""),
            ("iSsues", ""),
            ("ToDo", ""),
            ("bOaRd", ""),
        ] {
            assert_eq!(
                listing_sentence(typed),
                Some(format!("ljos: no command{named}, {listing}")),
                "{typed}"
            );
        }
        assert_eq!(listing_sentence("show"), None);
    }

    /// A line for a flag value names the word only through [`shown_word`].
    #[test]
    fn a_value_line_names_a_word_only_through_shown_word() {
        let _env_read = crate::test_env_read_lock();
        assert_eq!(spaced_word("show"), " show");
        assert_eq!(spaced_word("ShoW"), "");
        assert_eq!(quoted_word("bogus"), " \"bogus\"");
        assert_eq!(quoted_word("tok_live_secret"), "");
        assert_eq!(quoted_word("ghp-AbCdEfGhIjKlMnOpQrSt"), "");
        assert_eq!(not_word("bogus"), ", not bogus");
        assert_eq!(not_word("tok_live_secret"), "");
        assert_eq!(not_word("2026-02-31"), "");
        let runners = ljos_cli::runner_hooks::RUNNERS.join(", ");
        assert_eq!(
            no_runner_line("bogus"),
            format!("hook: no runner \"bogus\"; --runner takes {runners}")
        );
        for typed in ["tok_live_secret", "ghp-AbCdEfGhIjKlMnOpQrSt", "ShoW"] {
            assert_eq!(
                no_runner_line(typed),
                format!("hook: no runner; --runner takes {runners}"),
                "{typed}"
            );
        }
    }

    #[test]
    fn only_the_repeat_marker_after_a_name_is_dropped() {
        let _env_read = crate::test_env_read_lock();
        assert_eq!(drop_repeat_marker("<TEXT>..."), "<TEXT>");
        assert_eq!(drop_repeat_marker("<ID>, <TEXT>..."), "<ID>, <TEXT>");
        assert_eq!(
            drop_repeat_marker("<IDS>..., --out <OUT>"),
            "<IDS>, --out <OUT>"
        );
        assert_eq!(
            drop_repeat_marker("<IDS>..., --tag <TAG>..."),
            "<IDS>, --tag <TAG>"
        );
        assert_eq!(drop_repeat_marker("--range <A...B>"), "--range <A...B>");
        assert_eq!(drop_repeat_marker("<NAME>"), "<NAME>");
    }

    #[test]
    fn english_and_joins_zero_to_four_items_in_both_comma_modes() {
        let _env_read = crate::test_env_read_lock();
        let list = |words: &[&str]| {
            words
                .iter()
                .map(|word| word.to_string())
                .collect::<Vec<_>>()
        };
        let rows: &[(CommaBeforeAnd, &[&str], &str)] = &[
            (CommaBeforeAnd::Omit, &[], "none"),
            (CommaBeforeAnd::Omit, &["A"], "A"),
            (CommaBeforeAnd::Omit, &["A", "B"], "A and B"),
            (CommaBeforeAnd::Omit, &["A", "B", "C"], "A, B and C"),
            (CommaBeforeAnd::Omit, &["A", "B", "C", "D"], "A, B, C and D"),
            (CommaBeforeAnd::Keep, &[], "none"),
            (CommaBeforeAnd::Keep, &["A"], "A"),
            (CommaBeforeAnd::Keep, &["A", "B"], "A, and B"),
            (CommaBeforeAnd::Keep, &["A", "B", "C"], "A, B, and C"),
            (
                CommaBeforeAnd::Keep,
                &["A", "B", "C", "D"],
                "A, B, C, and D",
            ),
        ];
        for &(comma, words, want) in rows {
            assert_eq!(english_and(&list(words), comma), want, "{words:?}");
        }
    }

    #[test]
    fn scope_gap_line_drops_the_repeat_marker_and_keeps_the_value_name() {
        let _env_read = crate::test_env_read_lock();
        let args = ["file", "--scope", "team"]
            .into_iter()
            .map(str::to_string)
            .collect::<Vec<_>>();
        let names = |list: &[&str]| list.iter().map(|name| name.to_string()).collect::<Vec<_>>();
        assert_eq!(
            scope_gap_line(&args, &names(&["--encrypt", "<TEXT>..."])).as_deref(),
            Some("ljos file: --scope needs --encrypt, and <TEXT>.")
        );
        assert_eq!(
            scope_gap_line(&args, &names(&["--encrypt", "--type <KIND>"])).as_deref(),
            Some("ljos file: --scope needs --encrypt, and --type <KIND>.")
        );
    }

    #[test]
    fn claims_forwards_only_the_flags_vissue_claims_takes() {
        let _env_read = crate::test_env_read_lock();
        for arg in [
            "--root",
            "--root=/srv/tracker",
            "--prefix",
            "--no-route",
            "--json",
            "--by=ada",
            "--agent",
            "-p",
            "-pdemo",
            "-P",
            "-Pdemo",
            "--project=demo",
            "--",
            "-h",
            "--help",
        ] {
            assert!(vissue_claims_flag(arg), "{arg}");
        }
        for arg in ["--bogus", "--stal", "--roots", "--mine", "-x"] {
            assert!(!vissue_claims_flag(arg), "{arg}");
        }
    }

    #[test]
    fn claims_skips_option_values_and_the_words_after_the_separator() {
        let _env_read = crate::test_env_read_lock();
        let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        let first = |list: &[&str]| unknown_claims_flag(&words(list)).cloned();
        for passes in [
            &["--prefix", "-x"][..],
            &["--root", "-r", "--by", "-ada", "--json"],
            &["-P", "demo"],
            &["-p", "-q"],
            &["--", "--bogus"],
            &["--json", "--", "-x"],
            &["--prefix", "--", "--bogus"],
            &["--agent", "-x"],
            &["-P", "-q"],
            &["--project", "-q"],
        ] {
            assert_eq!(first(passes), None, "{passes:?}");
        }
        assert_eq!(first(&["-", "--bogus"]).as_deref(), Some("-"));
        assert_eq!(first(&["--prefix=-x", "-x"]).as_deref(), Some("-x"));
        assert_eq!(first(&["-pdemo", "--bogus"]).as_deref(), Some("--bogus"));
        assert_eq!(
            first(&["--prefix", "-x", "--bogus"]).as_deref(),
            Some("--bogus")
        );
        assert_eq!(
            first(&["--no-route", "--bogus"]).as_deref(),
            Some("--bogus")
        );
        assert_eq!(
            first(&["--json", "--bogus", "--", "-y"]).as_deref(),
            Some("--bogus")
        );
    }

    #[test]
    fn claims_names_its_own_flags_and_the_closest_vissue_flag() {
        let _env_read = crate::test_env_read_lock();
        let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        let line = |typed: &str, forwarded: &[&str]| {
            let mut all = vec!["claims"];
            all.extend_from_slice(forwarded);
            claims_flag_sentence(typed, &words(forwarded), &words(&all))
        };
        assert_eq!(
            line("--mine", &["--root", "/x", "--mine"]),
            "ljos: claims --mine does not go with --root, which is passed to vissue claims, so drop one of them."
        );
        assert_eq!(
            line("--stale", &["--prefix", "p-", "--stale"]),
            "ljos: claims --stale does not go with --prefix, which is passed to vissue claims, so drop one of them."
        );
        assert_eq!(
            line("--days", &["--no-route", "--days", "3"]),
            "ljos: claims --days does not go with --no-route, which is passed to vissue claims, so drop one of them."
        );
        assert_eq!(
            line("--mine", &["demo", "--mine"]),
            "ljos: claims --mine does not go with the words passed to vissue claims, so drop one of them."
        );
        // The forward sends `--agent` as `--by`, so the line never names it.
        assert_eq!(
            line("--mine", &["demo", "--agent", "ada", "--mine"]),
            "ljos: claims --mine does not go with the words passed to vissue claims, so drop one of them."
        );
        assert_eq!(
            line("--stale", &["demo", "--agent=ada", "--root", "/x", "--stale"]),
            "ljos: claims --stale does not go with --root, which is passed to vissue claims, so drop one of them."
        );
        for (typed, flag) in [
            ("--rot", "--root"),
            ("--prefx", "--prefix"),
            ("--no-rote", "--no-route"),
        ] {
            let said = line(typed, &[typed, "x"]);
            assert!(
                said.contains(&format!(
                    "the closest is {flag}, so run `ljos claims {flag}"
                )),
                "{typed}: {said}"
            );
        }
        assert_eq!(
            line("--bogus", &["--bogus"]),
            "ljos: claims has no flag --bogus, so run `ljos claims --help`."
        );
        // Only claims picks from the vissue flags.
        let ready = flag_sentence("--rot", &words(&["ready", "--rot"]));
        assert!(!ready.contains("--root"), "{ready}");
    }

    #[test]
    fn claims_lines_skip_values_and_name_what_was_typed() {
        let _env_read = crate::test_env_read_lock();
        let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        let line = |typed: &str, forwarded: &[&str]| {
            let mut all = vec!["claims"];
            all.extend_from_slice(forwarded);
            claims_flag_sentence(typed, &words(forwarded), &words(&all))
        };
        let passed =
            "ljos: claims --mine does not go with the words passed to vissue claims, so drop one of them.";
        // The word after `--agent` is its value.
        assert_eq!(
            line("--mine", &["demo", "--agent", "--json", "--mine"]),
            passed
        );
        assert_eq!(line("--mine", &["demo", "--agent=ada", "--mine"]), passed);
        // `--by` goes to vissue as typed, so the line names it.
        assert_eq!(
            line("--mine", &["demo", "--by", "ada", "--mine"]),
            "ljos: claims --mine does not go with --by, which is passed to vissue claims, so drop one of them."
        );
        // The scan stops at `--`.
        assert_eq!(line("--mine", &["demo", "--mine", "--", "--root"]), passed);
        // A `--` where the value of `--agent` goes is the separator, not
        // the value, so the scan stops there too.
        assert_eq!(
            line("--mine", &["demo", "--mine", "--agent", "--", "--root"]),
            passed
        );
        assert_eq!(
            line(
                "--mine",
                &["demo", "--mine", "--agent", "ada", "--", "--root"]
            ),
            passed
        );

        let mix = |own: &str, typed: &[&str]| claims_mix_sentence(own, &words(typed));
        assert_eq!(
            mix("--mine", &["claims", "--mine", "--root"]),
            "ljos: claims --mine does not go with --root, which is passed to vissue claims, so drop one of them."
        );
        assert_eq!(
            mix("--mine", &["claims", "--agent", "ada", "--mine"]),
            "ljos: claims --mine does not go with --agent, so drop one of them."
        );
        assert_eq!(
            mix("--stale", &["claims", "--stale", "--days", "3", "-p", "demo"]),
            "ljos: claims --stale does not go with -p, which is passed to vissue claims, so drop one of them."
        );
        assert_eq!(
            mix("--stale", &["claims", "--stale", "--days", "--", "--root"]),
            "ljos: claims --stale does not go with the words passed to vissue claims, so drop one of them."
        );
        assert_eq!(
            mix("--mine", &["claims", "--mine", "demo"]),
            "ljos: claims --mine does not go with the words passed to vissue claims, so drop one of them."
        );
        // The command is found by its place, so a seat named claims does
        // not move the scan.
        assert_eq!(
            mix("--mine", &["--seat", "claims", "claims", "--mine", "--root"]),
            "ljos: claims --mine does not go with --root, which is passed to vissue claims, so drop one of them."
        );
        // `--seat=NAME` and `--in-repo` take no next word.
        // `--json` is ljos's own, in either spelling, so each line names `--root`.
        for typed in [
            &["claims", "--mine", "--json=true", "--root"][..],
            &["--seat=claims", "claims", "--mine", "--root"],
            &["--in-repo", "claims", "--mine", "--root"],
            &["claims", "--mine", "--json", "--root"],
        ] {
            assert_eq!(
                mix("--mine", typed),
                "ljos: claims --mine does not go with --root, which is passed to vissue claims, so drop one of them.",
                "{typed:?}"
            );
        }

        let sent = |args: &[&str]| claims_forward_words(&words(args));
        assert_eq!(sent(&["--agent", "ada"]), words(&["--by", "ada"]));
        assert_eq!(
            sent(&["--agent=ada", "--json"]),
            words(&["--by=ada", "--json"])
        );
        assert_eq!(
            sent(&["--prefix", "--agent"]),
            words(&["--prefix", "--agent"])
        );
        assert_eq!(
            sent(&["--root", "/x", "--", "--agent"]),
            words(&["--root", "/x", "--", "--agent"])
        );

        assert_eq!(
            line("--no-rote=/x", &["--no-rote=/x"]),
            "ljos: claims has no flag --no-rote, and the closest is --no-route, so run `ljos claims --no-route`."
        );
    }

    #[test]
    fn claims_puts_back_the_separator_clap_drops() {
        let _env_read = crate::test_env_read_lock();
        let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        let back = |args: &[&str], typed: &[&str]| claims_words(&words(args), &words(typed));
        assert_eq!(
            back(&["--bogus"], &["claims", "--", "--bogus"]),
            words(&["--", "--bogus"])
        );
        assert_eq!(
            back(&["-x"], &["claims", "--json", "--", "-x"]),
            words(&["--", "-x"])
        );
        assert_eq!(
            back(
                &["--prefix", "--", "--bogus"],
                &["claims", "--prefix", "--", "--bogus"]
            ),
            words(&["--prefix", "--", "--bogus"])
        );
        assert_eq!(
            back(&["--root", "/x"], &["claims", "--json", "--root", "/x"]),
            words(&["--root", "/x"])
        );
        assert!(back(&[], &["claims", "--"]).is_empty());
        // Only the word right before the forwarded words is clap's dropped
        // `--`, and only when the command line ends with those words.
        assert_eq!(
            back(&["-x"], &["claims", "--", "--json", "-x"]),
            words(&["-x"])
        );
        assert_eq!(back(&["-x"], &["claims", "--", "-y"]), words(&["-x"]));
    }

    #[test]
    fn statusline_at_a_terminal_names_the_pipe() {
        let _env_read = crate::test_env_read_lock();
        assert_eq!(
            statusline_tty_hint(),
            "ljos: statusline reads the runner's status JSON on stdin, so pipe that JSON to it."
        );
    }

    #[test]
    fn edits_count_a_missing_letter_and_a_swap() {
        let _env_read = crate::test_env_read_lock();
        assert_eq!(edits("serch", "search"), 1);
        assert_eq!(edits("serach", "search"), 2);
        assert_eq!(edits("finsh", "finish"), 1);
        // Two neighbouring letters swapped is two edits, and a four-letter
        // flag still accepts that.
        assert_eq!(edits("josn", "json"), 2);
        assert_eq!(edits("lesons", "lesson"), 2);
        assert_eq!(edits("limt", "limit"), 1);
        assert_eq!(edits("find", "file"), 2);
    }

    #[test]
    fn a_one_letter_flag_is_not_guessed() {
        let _env_read = crate::test_env_read_lock();
        let flags = vec!["json".into(), "limit".into(), "n".into(), "h".into()];
        assert_eq!(closest("josn", &flags), Some("json"));
        assert_eq!(closest("limt", &flags), Some("limit"));
        assert_eq!(closest("x", &flags), None);
        assert_eq!(closest("n", &flags), None);
    }

    #[test]
    fn every_synonym_names_its_own_real_command() {
        let _env_read = crate::test_env_read_lock();
        assert!(root_synonym("serch").is_none());
        assert!(root_synonym("finsh").is_none());
        let here = words_at(&[]);
        // Each word names the one command it stands for, so a row moved onto
        // another real command fails here and not only in the hint text.
        for (word, want) in [
            ("find", "search"),
            ("query", "search"),
            ("lookup", "search"),
            ("add", "remember"),
            ("save", "remember"),
            ("store", "remember"),
            ("note-add", "note"),
            ("add-note", "note"),
            ("close", "finish"),
            ("create", "file"),
            ("new", "file"),
            ("delete", "forget"),
            ("rm", "forget"),
            ("remove", "forget"),
            ("stat", "doctor"),
            ("status", "doctor"),
            ("stats", "digest"),
            ("edit", "memories"),
            ("memorize", "remember"),
            ("memorise", "remember"),
            ("review", "proposals"),
            ("view", "show"),
            ("info", "show"),
            ("get", "show"),
            ("details", "show"),
            ("describe", "show"),
            ("children", "show"),
            ("unclaim", "release"),
            ("unassign", "release"),
        ] {
            let Some(real) = root_synonym(word) else {
                panic!("{word} is no longer a synonym, and it should name {want}");
            };
            assert_eq!(real, want, "{word} names {real}, not {want}");
            assert!(
                here.commands.iter().any(|name| name == real),
                "{word} -> {real} is not a command"
            );
        }
        // After the loop, so a dropped find fails there with its name.
        assert_eq!(root_synonym("FIND"), Some("search"));
        assert_eq!(closest("finsh", &here.commands), Some("finish"));
        assert_eq!(closest("serch", &here.commands), Some("search"));
        let search = words_at(&["search".to_string()]);
        let bare = flag_names(&search.flags);
        assert_eq!(closest("josn", &bare), Some("json"));
        assert_eq!(closest("x", &bare), None);
    }

    #[test]
    fn a_verb_with_an_ending_or_a_start_is_picked() {
        let _env_read = crate::test_env_read_lock();
        let here = words_at(&[]);
        let pick = |word: &str| pick_verb(word, &here.commands);
        assert_eq!(pick("prop").as_deref(), Some("proposals"));
        assert_eq!(pick("sear").as_deref(), Some("search"));
        assert_eq!(pick("remembering").as_deref(), Some("remember"));
        assert_eq!(pick("searches").as_deref(), Some("search"));
        assert_eq!(pick("search-lessons").as_deref(), Some("search"));
        assert_eq!(pick("note_add").as_deref(), Some("note"));
        assert_eq!(pick("serch").as_deref(), Some("search"));
        assert_eq!(pick("mem"), None);
        assert_eq!(pick("zzzzzz"), None);
    }

    #[test]
    fn lessons_words_are_a_topic_and_other_words_are_not() {
        let _env_read = crate::test_env_read_lock();
        for word in ["lessons", "Lesson", "learnings", "LORE"] {
            assert!(lessons_topic(word), "{word}");
        }
        for word in ["learn", "search", "remember", "lessen"] {
            assert!(!lessons_topic(word), "{word}");
        }
        let line = lessons_sentence("lessons");
        assert!(line.contains("`ljos search \"<words>\"`"), "{line}");
        assert!(line.contains("`ljos remember "), "{line}");
        assert!(line.contains("`ljos proposals`"), "{line}");
    }

    /// The mail words are not commands, and the line names inbox and send.
    /// `MaIl` is the same line with no word after `no command`. A word that
    /// only starts with mail, and inbox and send in any case, get no line.
    #[test]
    fn mail_words_name_inbox_and_send_and_both_are_commands() {
        let _env_read = crate::test_env_read_lock();
        let here = words_at(&[]);
        for name in ["inbox", "send"] {
            assert!(
                here.commands.iter().any(|command| command == name),
                "{name} is not a command"
            );
        }
        for name in ["mail", "mailbox", "message", "messages"] {
            assert!(
                !here.commands.iter().any(|command| command == name),
                "{name} is a command"
            );
        }
        let tail = "To read mail run `ljos inbox`, \
                    and to send a message run `ljos send SEAT TEXT`, \
                    or `ljos send --group NAME TEXT` to write to a group.";
        for word in ["mail", "mailbox", "message", "messages", "MAIL", "Mail"] {
            let line = listing_sentence(word).unwrap_or_else(|| panic!("{word} has no line"));
            assert!(line.contains("`ljos inbox`"), "{word}: {line}");
            assert_eq!(line, format!("ljos: no command {word}. {tail}"), "{word}");
            assert!(line.contains("`ljos send SEAT TEXT`"), "{word}: {line}");
            assert!(
                line.contains("`ljos send --group NAME TEXT`"),
                "{word}: {line}"
            );
        }
        let mixed = listing_sentence("MaIl").unwrap_or_else(|| panic!("MaIl has no line"));
        assert!(mixed.contains("`ljos inbox`"), "{mixed}");
        assert_eq!(mixed, format!("ljos: no command. {tail}"));
        assert!(mixed.contains("`ljos send SEAT TEXT`"), "{mixed}");
        assert!(mixed.contains("`ljos send --group NAME TEXT`"), "{mixed}");
        assert!(!mixed.contains("MaIl"), "{mixed}");
        for word in [
            "mails", "mailer", "mailing", "inbox", "send", "INBOX", "Send",
        ] {
            assert_eq!(listing_sentence(word), None, "{word}");
        }
    }

    /// Each numeric parser, and the text flags a value is likelier left out
    /// of, is read from the clap command.
    /// Short spellings of those flags are in the list too.
    /// `--tags`, `--parent`, `--body` and `--seat` are not in that list.
    #[test]
    fn the_no_dash_list_is_read_from_the_clap_parsers() {
        let _env_read = crate::test_env_read_lock();
        let has: &[(&[&str], &[&str])] = &[
            (&["list"], &["--limit", "-n"]),
            (&["ready"], &["--limit", "-n"]),
            (&["search"], &["--limit", "-n", "--min-score"]),
            (&["wake"], &["--timeout"]),
            (&["mesh", "up"], &["--socks-port"]),
            (&["memories", "prune"], &["--days"]),
            (&["claims"], &["--days"]),
            (&["release"], &["--days"]),
            (&["flow"], &["--window"]),
            (&["schedule"], &["--workers"]),
            (&["hook"], &["--limit", "--budget-tokens"]),
            (&["tracker", "log"], &["--limit", "-n"]),
            (&["timeline"], &["--limit", "-n"]),
            (&["conflicts"], &["--limit", "-n"]),
            (&["hubs"], &["--limit", "-n"]),
            (
                &["file"],
                &["--quorum", "--priority", "--type", "-t", "--deadline"],
            ),
            (&["consensus"], &["--quorum", "--deadline"]),
            (&["note"], &["--kind"]),
            (&["vote"], &["--confidence"]),
            (&["finish"], &["--beta", "--gen"]),
            (&["learn"], &["--beta", "--share"]),
            (&["calibrate"], &["--rounds", "--splits"]),
            (&["complete"], &["--gen"]),
            (&["claim"], &["--slack"]),
            (&["persona"], &["--anchor"]),
            (&["panel"], &["--designers"]),
            (&["handover"], &["--since-size"]),
            (&["table"], &["--version"]),
            (&["supervise"], &["--max-restarts", "--window", "--at"]),
        ];
        let absent: &[(&[&str], &[&str])] = &[
            (&["file"], &["--tags", "--parent", "--body", "-p"]),
            (&["log"], &["--seat"]),
            (&["mesh", "pull"], &["--seat"]),
            (&["mesh", "push"], &["--seat"]),
            (&["proposals"], &["--seat"]),
            (&["memories", "list"], &["--seat"]),
            (&["memories", "review"], &["--seat"]),
            (&["memories", "tui"], &["--seat"]),
            (&["bump-plan"], &["--parent"]),
        ];
        let words = |path: &[&str]| {
            path.iter()
                .map(|word| (*word).to_string())
                .collect::<Vec<_>>()
        };
        for (path, flags) in has {
            let here = words_at(&words(path));
            for flag in *flags {
                assert!(
                    here.no_dash_flags.iter().any(|name| name == *flag),
                    "{path:?} missing {flag}: {:?}",
                    here.no_dash_flags
                );
            }
        }
        for (path, flags) in absent {
            let here = words_at(&words(path));
            for flag in *flags {
                assert!(
                    here.flags.iter().any(|name| name == *flag),
                    "{path:?} has no {flag}"
                );
                assert!(
                    !here.no_dash_flags.iter().any(|name| name == *flag),
                    "{path:?} includes {flag}: {:?}",
                    here.no_dash_flags
                );
            }
        }
    }

    fn words(list: &[&str]) -> Vec<String> {
        list.iter().map(|word| (*word).to_string()).collect()
    }

    /// A negative number after a count flag names that flag.
    /// The first word that starts with the typed prefix has to be a whole
    /// number.
    /// A `--` before the number leaves it unnamed, and so does a short flag
    /// whose value is joined on.
    #[test]
    fn a_negative_number_after_a_count_flag_names_that_flag() {
        let _env_read = crate::test_env_read_lock();
        let here = words_at(&["list".to_string()]);
        let named = |typed: &str, args: &[&str]| negative_number_flag(typed, &words(args), &here);
        assert_eq!(
            named("-1", &["list", "--limit", "-1"]).as_deref(),
            Some("--limit")
        );
        assert_eq!(
            named("-1", &["list", "--limit", "-15"]).as_deref(),
            Some("--limit")
        );
        assert_eq!(
            named("-0", &["list", "--limit", "-0.5"]).as_deref(),
            Some("--limit")
        );
        assert_eq!(named("-5", &["list", "-n", "-5"]).as_deref(), Some("-n"));
        assert_eq!(named("-x", &["list", "--limit", "-x"]), None);
        assert_eq!(named("-1", &["list", "--limit", "-1x"]), None);
        assert_eq!(named("-1", &["list", "--limit", "-1."]), None);
        assert_eq!(named("-.5", &["list", "--limit", "-.5"]), None);
        assert_eq!(named("-1", &["list", "--limit", "-1e2"]), None);
        assert_eq!(named("-1", &["list", "-n5", "-1"]), None);
        assert_eq!(named("-1", &["list", "--limit=5", "-1"]), None);
        assert_eq!(named("-1", &["list", "--json", "-1"]), None);
        assert_eq!(named("-1", &["list", "-1"]), None);
        assert_eq!(named("-1", &["list", "-1", "--limit", "-1"]), None);
        assert_eq!(named("-1", &["list", "--", "--limit", "-1"]), None);
        let args = words(&["list", "--limit", "-1"]);
        assert_eq!(flag_sentence("-1", &args), bad_value_line("--limit", &args));
        let file = words_at(&["file".to_string()]);
        assert_eq!(
            negative_number_flag("-5", &words(&["file", "--body", "-5"]), &file),
            None
        );
        assert_eq!(
            negative_number_flag("-1", &words(&["file", "--priority", "-1"]), &file).as_deref(),
            Some("--priority")
        );
    }

    /// Clap names `-15` as `-1`, so an earlier word with that prefix can be
    /// a value clap took.
    /// A number a signed flag took is passed over, and the refused number
    /// after it is named.
    /// A word clap did not take as that value stops the search.
    #[test]
    fn a_number_a_signed_flag_took_does_not_hide_a_later_refused_one() {
        let _env_read = crate::test_env_read_lock();
        let search = words_at(&["search".to_string()]);
        let named = |typed: &str, args: &[&str]| negative_number_flag(typed, &words(args), &search);
        let rows: &[(&str, &[&str], Option<&str>)] = &[
            (
                "-1",
                &["search", "x", "--min-score", "-1", "--limit", "-1"],
                Some("--limit"),
            ),
            (
                "-1",
                &["search", "x", "--min-score", "-15", "--limit", "-1"],
                Some("--limit"),
            ),
            (
                "-1",
                &["search", "x", "--min-score", "-10", "--limit", "-12"],
                Some("--limit"),
            ),
            (
                "-1",
                &["search", "x", "--min-score", "-1.", "--limit", "-1"],
                Some("--limit"),
            ),
            (
                "-1",
                &["search", "x", "--min-score", "-1e3", "--limit", "-1"],
                Some("--limit"),
            ),
            (
                "-1",
                &["search", "x", "--min-score", "-1", "-n", "-1"],
                Some("-n"),
            ),
            (
                "-1",
                &["search", "x", "--min-score", "-1x", "--limit", "-1"],
                None,
            ),
            (
                "-1",
                &["search", "x", "--min-score", "-1e", "--limit", "-1"],
                None,
            ),
            (
                "-1",
                &["search", "x", "--min-score=-1", "-1", "--limit", "-1"],
                None,
            ),
            (
                "-1",
                &["search", "x", "--", "--min-score", "-1", "--limit", "-1"],
                None,
            ),
        ];
        for (typed, args, want) in rows {
            assert_eq!(named(typed, args).as_deref(), *want, "{args:?}");
        }
        let file = words_at(&["file".to_string()]);
        let filed = |args: &[&str]| negative_number_flag("-1", &words(args), &file);
        assert_eq!(
            filed(&["file", "--type", "-1", "--priority", "-1"]).as_deref(),
            Some("--priority")
        );
        assert_eq!(
            filed(&["file", "-t", "-1", "--priority", "-1"]).as_deref(),
            Some("--priority")
        );
        assert_eq!(filed(&["file", "--body", "-1", "--priority", "-1"]), None);
        let list = words_at(&["list".to_string()]);
        assert_eq!(
            negative_number_flag("-1", &words(&["list", "-1", "--limit", "-1"]), &list),
            None
        );
        assert!(clap_number("1"));
        assert!(clap_number("1."));
        assert!(clap_number("1.5e3"));
        assert!(!clap_number(".5"));
        assert!(!clap_number("1e"));
        assert!(!clap_number("1x"));
        assert!(!clap_number("1.2.3"));
    }

    /// `--limit` and `-n` refuse a negative number, and a spaced number after
    /// `--priority` is named the same way.
    /// `--min-score`, `--days` and `--deadline` take the number.
    #[test]
    fn the_refusing_list_keeps_unsigned_flags_and_priority() {
        let _env_read = crate::test_env_read_lock();
        let list = words_at(&["list".to_string()]);
        assert!(list
            .refused_negative_flags
            .iter()
            .any(|name| name == "--limit"));
        assert!(list.refused_negative_flags.iter().any(|name| name == "-n"));
        let file = words_at(&["file".to_string()]);
        assert!(file
            .refused_negative_flags
            .iter()
            .any(|name| name == "--priority"));
        assert!(!file
            .refused_negative_flags
            .iter()
            .any(|name| name == "--deadline"));
        let search = words_at(&["search".to_string()]);
        assert!(!search
            .refused_negative_flags
            .iter()
            .any(|name| name == "--min-score"));
        let prune = words_at(&["memories".to_string(), "prune".to_string()]);
        assert!(!prune
            .refused_negative_flags
            .iter()
            .any(|name| name == "--days"));
        let release = words_at(&["release".to_string()]);
        assert!(!release
            .refused_negative_flags
            .iter()
            .any(|name| name == "--days"));
        let consensus = words_at(&["consensus".to_string()]);
        assert!(!consensus
            .refused_negative_flags
            .iter()
            .any(|name| name == "--deadline"));
        let note = words_at(&["note".to_string()]);
        assert!(note
            .refused_negative_flags
            .iter()
            .any(|name| name == "--kind"));
    }

    /// A no-dash flag either refuses a negative number or lets clap read one.
    /// `claims --days` is on a command whose positional already takes a dash word.
    /// A new signed flag that forgets `allow_negative_numbers` fails here.
    #[test]
    fn a_no_dash_flag_refuses_a_negative_or_lets_clap_read_one() {
        let _env_read = crate::test_env_read_lock();
        let ran = std::thread::Builder::new()
            .name("ljos-usage".into())
            .stack_size(8 * 1024 * 1024)
            .spawn(|| {
                let mut cmd = Cli::command();
                cmd.build();
                pin_negative_numbers(&cmd, &[]);
            })
            .expect("usage hint thread");
        if let Err(payload) = ran.join() {
            std::panic::resume_unwind(payload);
        }
    }

    fn pin_negative_numbers(cmd: &clap::Command, path: &[String]) {
        let here = words_at(path);
        let verb = if path.is_empty() {
            "ljos".to_string()
        } else {
            path.join(" ")
        };
        let hyphen_positional = cmd
            .get_arguments()
            .any(|arg| arg.is_positional() && arg.is_allow_hyphen_values_set());
        for arg in cmd.get_arguments() {
            let kept = arg.get_action().takes_values()
                && (parser_reads_a_number(arg) || left_out_flag(arg));
            if !kept {
                continue;
            }
            let spellings = arg_spellings(arg);
            if spellings.is_empty() {
                continue;
            }
            let hits = spellings
                .iter()
                .filter(|name| here.refused_negative_flags.iter().any(|have| have == *name))
                .count();
            let flag = spellings
                .iter()
                .find(|name| name.starts_with("--"))
                .unwrap_or(&spellings[0]);
            assert!(
                hits == 0 || hits == spellings.len(),
                "{verb} {flag} is split across the refusing list"
            );
            let refuses = hits == spellings.len();
            let allows = arg.is_allow_negative_numbers_set();
            let signed_behind = !refuses
                && !allows
                && hyphen_positional
                && parser_reads_a_number(arg)
                && !parser_is_unsigned(arg);
            assert!(
                refuses != allows || signed_behind,
                "{verb} {flag} refuses={refuses} allow_negative_numbers={allows}"
            );
        }
        for sub in cmd.get_subcommands() {
            let mut next = path.to_vec();
            next.push(sub.get_name().to_string());
            pin_negative_numbers(sub, &next);
        }
    }

    /// A duration flag refuses a negative number.
    /// A plain string flag does not.
    /// The habit reading and the trust weight let clap read a negative number.
    #[test]
    fn duration_flags_refuse_a_negative_and_a_plain_string_flag_does_not() {
        let _env_read = crate::test_env_read_lock();
        let ran = std::thread::Builder::new()
            .name("ljos-usage".into())
            .stack_size(8 * 1024 * 1024)
            .spawn(|| {
                let mut cmd = Cli::command();
                cmd.build();
                pin_duration_flags(&cmd, &[]);
                let habit = cmd.find_subcommand("habit").expect("habit");
                assert!(
                    habit.get_arguments().any(|arg| {
                        value_name_is(arg, "VALUE") && arg.is_allow_negative_numbers_set()
                    }),
                    "habit VALUE"
                );
                assert!(
                    habit.get_arguments().any(|arg| {
                        value_name_is(arg, "NAME") && !arg.is_allow_negative_numbers_set()
                    }),
                    "habit NAME"
                );
                let trust = cmd.find_subcommand("trust").expect("trust");
                assert!(
                    trust.get_arguments().any(|arg| {
                        value_name_is(arg, "WEIGHT") && arg.is_allow_negative_numbers_set()
                    }),
                    "trust WEIGHT"
                );
                assert!(
                    trust.get_arguments().any(|arg| {
                        value_name_is(arg, "FROM") && !arg.is_allow_negative_numbers_set()
                    }),
                    "trust FROM"
                );
                for (verb, flag) in [
                    ("reap", "idle"),
                    ("release", "older-than"),
                    ("habit", "every"),
                ] {
                    let sub = cmd.find_subcommand(verb).expect(verb);
                    let arg = sub
                        .get_arguments()
                        .find(|arg| arg.get_long() == Some(flag))
                        .expect(flag);
                    assert!(parser_is_duration(arg), "{verb} --{flag}");
                    let words = words_at(&[verb.to_string()]);
                    let spelling = format!("--{flag}");
                    assert!(
                        words
                            .refused_negative_flags
                            .iter()
                            .any(|name| name == &spelling),
                        "{verb} {spelling} {:?}",
                        words.refused_negative_flags
                    );
                }
            })
            .expect("usage hint thread");
        if let Err(payload) = ran.join() {
            std::panic::resume_unwind(payload);
        }
    }

    fn value_name_is(arg: &clap::Arg, want: &str) -> bool {
        arg.get_value_names()
            .is_some_and(|names| names.iter().any(|name| name.eq_ignore_ascii_case(want)))
    }

    fn pin_duration_flags(cmd: &clap::Command, path: &[String]) {
        let here = words_at(path);
        let verb = if path.is_empty() {
            "ljos".to_string()
        } else {
            path.join(" ")
        };
        for arg in cmd.get_arguments() {
            if !arg.get_action().takes_values() {
                continue;
            }
            let spellings = arg_spellings(arg);
            if spellings.is_empty() && !arg.is_positional() {
                continue;
            }
            let duration = parser_is_duration(arg);
            let string_parser =
                arg.get_value_parser().type_id() == std::any::TypeId::of::<String>();
            let hits = spellings
                .iter()
                .filter(|name| here.refused_negative_flags.iter().any(|have| have == *name))
                .count();
            let long = arg.get_long().unwrap_or("");
            let want_duration = matches!(
                (verb.as_str(), long),
                ("reap", "idle") | ("release", "older-than") | ("habit", "every")
            );
            assert_eq!(
                duration, want_duration,
                "{verb} --{long} duration={duration}"
            );
            if duration {
                assert_eq!(
                    hits,
                    spellings.len(),
                    "{verb} {spellings:?} is a duration and is not refused: {:?}",
                    here.refused_negative_flags
                );
            }
            if string_parser && !spellings.is_empty() {
                let already = priority_flag(arg) || closed_value_set(arg);
                if already {
                    assert_eq!(hits, spellings.len(), "{verb} {spellings:?}");
                } else {
                    assert_eq!(
                        hits, 0,
                        "{verb} {spellings:?} is a plain string flag in {:?}",
                        here.refused_negative_flags
                    );
                }
                assert!(
                    !duration,
                    "{verb} {spellings:?} is both a string and a duration"
                );
            }
            if verb == "habit" && value_name_is(arg, "VALUE") {
                assert!(
                    arg.is_allow_negative_numbers_set(),
                    "habit VALUE refuses a negative number"
                );
            }
            if verb == "habit" && value_name_is(arg, "NAME") {
                assert!(
                    !arg.is_allow_negative_numbers_set(),
                    "habit NAME takes a negative number"
                );
            }
            if verb == "trust" && value_name_is(arg, "WEIGHT") {
                assert!(
                    arg.is_allow_negative_numbers_set(),
                    "trust WEIGHT refuses a negative number"
                );
            }
            if verb == "trust" && value_name_is(arg, "FROM") {
                assert!(
                    !arg.is_allow_negative_numbers_set(),
                    "trust FROM takes a negative number"
                );
            }
        }
        for sub in cmd.get_subcommands() {
            let mut next = path.to_vec();
            next.push(sub.get_name().to_string());
            pin_duration_flags(sub, &next);
        }
    }

    /// A duration word is a dash, then digits, then ASCII letters.
    #[test]
    fn a_whole_negative_duration_is_a_dash_then_digits_then_letters() {
        let _env_read = crate::test_env_read_lock();
        assert!(whole_negative_duration("-5m"));
        assert!(whole_negative_duration("-1d"));
        assert!(whole_negative_duration("-2"));
        assert!(whole_negative_duration("-30m"));
        assert!(whole_negative_duration("-5x"));
        assert!(whole_negative_duration("-1x"));
        assert!(!whole_negative_duration("-x"));
        assert!(!whole_negative_duration("-5.5"));
        assert!(!whole_negative_duration("-1e2"));
        assert!(!whole_negative_duration("--5"));
        assert!(!whole_negative_duration("5m"));
        assert!(!whole_negative_duration("-"));
        assert!(!whole_negative_duration("-5m2"));
        assert!(!whole_negative_duration("-m"));
    }

    /// A lone dash is not a number the swallowed walk reads.
    /// The number test clap uses still accepts an empty body.
    /// A signed flag that was given that dash is passed over.
    #[test]
    fn a_lone_dash_is_not_a_swallowed_number() {
        let _env_read = crate::test_env_read_lock();
        assert!(!clap_negative_number("-"));
        assert!(clap_negative_number("-2"));
        assert!(!clap_negative_number("-2d"));
        assert!(clap_number(""));
        let release = words_at(&["release".to_string()]);
        let days = words(&["release", "--stale", "--days", "-"]);
        assert!(taken_as_negative_value(&days, 3, &release));
        let habit = words_at(&["habit".to_string()]);
        let reading = words(&["habit", "steps", "-"]);
        assert!(!taken_as_negative_value(&reading, 2, &habit));
    }

    /// A leading negative number on a positional that does not allow one
    /// stops the swallowed walk so clap prints the no-flag line.
    #[test]
    fn an_illegal_leading_negative_stops_the_swallowed_walk() {
        let _env_read = crate::test_env_read_lock();
        let ran = std::thread::Builder::new()
            .name("ljos-usage".into())
            .stack_size(8 * 1024 * 1024)
            .spawn(|| {
                let bad_num = words(&["habit", "-3", "--every", "-2"]);
                assert_eq!(swallowed_negative_line_inner(&bad_num, &bad_num), None);
                let bad_dur = words(&["habit", "-3", "--every", "-2d"]);
                assert_eq!(swallowed_negative_line_inner(&bad_dur, &bad_dur), None);
                let ok_name = words(&["habit", "steps", "--every", "-2"]);
                assert_eq!(
                    swallowed_negative_line_inner(&ok_name, &ok_name),
                    Some(bad_value_line("--every", &ok_name))
                );
            })
            .expect("usage hint thread");
        if let Err(payload) = ran.join() {
            std::panic::resume_unwind(payload);
        }
    }

    /// An earlier number that shares clap's prefix does not hide a duration flag.
    /// The match is the duration flag's own value, not the first prefix.
    /// A `--` before that value leaves the flag unnamed.
    #[test]
    fn an_earlier_number_does_not_hide_a_later_duration_flag() {
        let _env_read = crate::test_env_read_lock();
        let habit = words_at(&["habit".to_string()]);
        let named =
            |typed: &str, args: &[&str]| negative_duration_flag(typed, &words(args), &habit);
        let rows: &[(&str, &[&str], Option<&str>)] = &[
            (
                "-2",
                &["habit", "steps", "-2", "--every", "-2d"],
                Some("--every"),
            ),
            (
                "-2",
                &["habit", "steps", "-2", "--every", "-2"],
                Some("--every"),
            ),
            (
                "-2",
                &["habit", "steps", "-20", "--every", "-2"],
                Some("--every"),
            ),
            ("-2", &["habit", "steps", "--every", "-2d"], Some("--every")),
            ("-2", &["habit", "steps", "-2"], None),
            ("-2", &["habit", "steps", "--", "--every", "-2d"], None),
            ("-5", &["habit", "steps", "--unit", "-5m"], None),
        ];
        for (typed, args, want) in rows {
            assert_eq!(named(typed, args).as_deref(), *want, "{args:?}");
        }
        let release = words_at(&["release".to_string()]);
        let aged =
            |typed: &str, args: &[&str]| negative_duration_flag(typed, &words(args), &release);
        let release_rows: &[(&str, &[&str], Option<&str>)] = &[
            (
                "-1",
                &["release", "--stale", "--days", "-1", "--older-than", "-1d"],
                Some("--older-than"),
            ),
            (
                "-1",
                &["release", "--stale", "--days", "-15", "--older-than", "-1d"],
                Some("--older-than"),
            ),
            (
                "-1",
                &["release", "--stale", "--days", "-1", "--older-than", "-15d"],
                Some("--older-than"),
            ),
            (
                "-5",
                &["release", "--stale", "--days", "-5", "--older-than", "-5m"],
                Some("--older-than"),
            ),
            (
                "-1",
                &["release", "--stale", "--days", "-1", "--older-than", "-1x"],
                Some("--older-than"),
            ),
            (
                "-1",
                &["release", "--stale", "--older-than", "-1d"],
                Some("--older-than"),
            ),
            ("-1", &["release", "--stale", "--days", "-1"], None),
        ];
        for (typed, args, want) in release_rows {
            assert_eq!(aged(typed, args).as_deref(), *want, "{args:?}");
        }
        let habit_line = words(&["habit", "steps", "-2", "--every", "-2d"]);
        assert_eq!(
            flag_sentence("-2", &habit_line),
            bad_value_line("--every", &habit_line)
        );
        let release_line = words(&["release", "--stale", "--days", "-1", "--older-than", "-1d"]);
        assert_eq!(
            flag_sentence("-1", &release_line),
            bad_value_line("--older-than", &release_line)
        );
    }

    #[test]
    fn a_sentence_is_not_a_ticket_id() {
        let _env_read = crate::test_env_read_lock();
        let err = super::note_target(&[
            "the claim path rereads the file".into(),
            "more words".into(),
        ])
        .unwrap_err();
        let shown = format!("{err}");
        assert!(
            shown.contains("\"the claim path rereads the file\" is not a ticket id"),
            "{shown}"
        );
    }
}
