//! What ljos reads from `ljos.toml` and from the environment, and the
//! mistakes in that config.
//!
//! A mistake is a warning. It names the file, the key or the variable,
//! and the nearest valid name or the type that was expected. A hook and
//! the MCP server print the warning and keep going.

use std::path::{Path, PathBuf};

use crate::Habitat;

/// A value a key may hold.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Bool,
    Int,
    Str,
    StrList,
    Path,
    PathList,
    /// A number, a duration string, or true or false.
    Scalar,
    /// One string, or a list of strings.
    Command,
}

struct Key {
    section: &'static str,
    name: &'static str,
    kind: Kind,
    default: &'static str,
}

struct Var {
    name: &'static str,
    default: &'static str,
    group: &'static str,
}

const KEYS: &[Key] = &[
    Key {
        section: "",
        name: "quorum",
        kind: Kind::Int,
        default: "2",
    },
    Key {
        section: "gates",
        name: "quorum",
        kind: Kind::Int,
        default: "2",
    },
    Key {
        section: "",
        name: "consensus_branches",
        kind: Kind::StrList,
        default: "develop, main",
    },
    Key {
        section: "gates",
        name: "consensus_branches",
        kind: Kind::StrList,
        default: "develop, main",
    },
    Key {
        section: "",
        name: "protected_branches",
        kind: Kind::StrList,
        default: "main, master, develop",
    },
    Key {
        section: "gates",
        name: "protected_branches",
        kind: Kind::StrList,
        default: "main, master, develop",
    },
    Key {
        section: "",
        name: "rewrite",
        kind: Kind::Bool,
        default: "true",
    },
    Key {
        section: "gates",
        name: "rewrite",
        kind: Kind::Bool,
        default: "true",
    },
    Key {
        section: "",
        name: "policyd_config",
        kind: Kind::Path,
        default: "unset",
    },
    Key {
        section: "gates",
        name: "policyd_config",
        kind: Kind::Path,
        default: "unset",
    },
    Key {
        section: "",
        name: "graphify",
        kind: Kind::Path,
        default: "graphify-out/graph.json",
    },
    Key {
        section: "",
        name: "project",
        kind: Kind::Str,
        default: "the git checkout directory name",
    },
    Key {
        section: "",
        name: "owners",
        kind: Kind::StrList,
        default: "unset",
    },
    Key {
        section: "",
        name: "branches",
        kind: Kind::StrList,
        default: "develop",
    },
    Key {
        section: "",
        name: "tracker_git",
        kind: Kind::Str,
        default: "push",
    },
    Key {
        section: "cloud",
        name: "branches",
        kind: Kind::StrList,
        default: "develop",
    },
    Key {
        section: "git_hooks",
        name: "skip",
        kind: Kind::PathList,
        default: "/tmp, /var/tmp, /dev/shm",
    },
    Key {
        section: "mail",
        name: "notmuch_config",
        kind: Kind::Path,
        default: "unset",
    },
    Key {
        section: "mail",
        name: "notmuch",
        kind: Kind::Path,
        default: "unset",
    },
    Key {
        section: "mail",
        name: "identity",
        kind: Kind::Str,
        default: "unset",
    },
    Key {
        section: "mail",
        name: "deny_file",
        kind: Kind::Path,
        default: "unset",
    },
    Key {
        section: "mail",
        name: "attribution",
        kind: Kind::StrList,
        default: "unset",
    },
    Key {
        section: "identity",
        name: "name",
        kind: Kind::Str,
        default: "unset",
    },
    Key {
        section: "identity",
        name: "email",
        kind: Kind::Str,
        default: "unset",
    },
    Key {
        section: "panel",
        name: "command",
        kind: Kind::Command,
        default: "unset",
    },
    Key {
        section: "panel",
        name: "headless",
        kind: Kind::Command,
        default: "unset",
    },
    Key {
        section: "panel",
        name: "template",
        kind: Kind::Command,
        default: "unset",
    },
    Key {
        section: "panel",
        name: "runner",
        kind: Kind::Str,
        default: "unset",
    },
    Key {
        section: "panel",
        name: "harness",
        kind: Kind::Str,
        default: "unset",
    },
    Key {
        section: "panel",
        name: "max_children",
        kind: Kind::Int,
        default: "8",
    },
    Key {
        section: "panel",
        name: "max_descendants",
        kind: Kind::Int,
        default: "12",
    },
    Key {
        section: "panel",
        name: "max_wall_secs",
        kind: Kind::Int,
        default: "unset",
    },
    Key {
        section: "panel",
        name: "max_tokens",
        kind: Kind::Int,
        default: "unset",
    },
    Key {
        section: "workflow",
        name: "max_children",
        kind: Kind::Int,
        default: "24",
    },
    Key {
        section: "workflow",
        name: "max_descendants",
        kind: Kind::Int,
        default: "48",
    },
    Key {
        section: "workflow",
        name: "max_wall_secs",
        kind: Kind::Int,
        default: "unset",
    },
    Key {
        section: "workflow",
        name: "max_tokens",
        kind: Kind::Int,
        default: "unset",
    },
    Key {
        section: "mcp",
        name: "idle_drop",
        kind: Kind::Scalar,
        default: "120s",
    },
    Key {
        section: "mcp",
        name: "orphan_idle",
        kind: Kind::Scalar,
        default: "6h",
    },
    Key {
        section: "mcp",
        name: "row_cap",
        kind: Kind::Int,
        default: crate::row_cap::DEFAULT_TEXT,
    },
];

const SECTIONS: &[&str] = &[
    "gates",
    "cloud",
    "git_hooks",
    "mail",
    "identity",
    "panel",
    "workflow",
    "mcp",
];

/// `LJOS_*` variables, then the packset and vissue settings ljos passes on.
const VARS: &[Var] = &[
    Var {
        name: "LJOS_ASK_PACK",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_ATOMS_DRIVER",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_ATOM_NOW_MS",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_BIN",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_BIN_DIR",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_CALL_TIMEOUT",
        default: "60 seconds",
        group: "ljos",
    },
    Var {
        name: "LJOS_CAPTURE",
        default: "on",
        group: "ljos",
    },
    Var {
        name: "LJOS_CARDS_DIR",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_CITE",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_CLAIM_GRAPH_WAIT",
        default: "3 seconds",
        group: "ljos",
    },
    Var {
        name: "LJOS_CLAIM_NOW",
        default: "unset, the clock",
        group: "ljos",
    },
    Var {
        name: "LJOS_CLOUD_AGE_SECRET",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_CONFIG",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_CONSENSUS_WIRE",
        default: "unset; capnp for native binary",
        group: "ljos",
    },
    Var {
        name: "LJOS_DEBUG",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_EXPORT_WAIT",
        default: "10 seconds",
        group: "ljos",
    },
    Var {
        name: "LJOS_EXTRACT",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_EXTRACT_DEBUG",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_GIT_HOOK",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_GIT_HOOKS",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_GRAPHIFY",
        default: "unset; then the graphify key, else graphify-out/graph.json",
        group: "ljos",
    },
    Var {
        name: "LJOS_GUARD",
        default: "on outside a temporary home",
        group: "ljos",
    },
    Var {
        name: "LJOS_GUARD_FAIL_OPEN",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_GUARD_TIMEOUT",
        default: "5 seconds",
        group: "ljos",
    },
    Var {
        name: "LJOS_HANDOFF_DIR",
        default: "unset; the brief rules print a placeholder",
        group: "ljos",
    },
    Var {
        name: "LJOS_HARNESS_SESSION",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_HOLD",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_HOOKD",
        default: "on",
        group: "ljos",
    },
    Var {
        name: "LJOS_HOOKD_WIRE",
        default: "capnp",
        group: "ljos",
    },
    Var {
        name: "LJOS_HOOK_ADMIT_MS",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_HOOK_PACK_TIMEOUT_MS",
        default: "1500, at most 2000",
        group: "ljos",
    },
    Var {
        name: "LJOS_HOOK_QUEUE",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_HOOK_RELAY",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_HOOK_SLOTS",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_HOOK_TIMING",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_HOOK_TRACE",
        default: "unset; an empty value is ignored, and when =ljos hook= runs without =-h=, =--help=, =--git-hook=, =--text=, =--drain=, =--apply-book=, =--finish-session=, =--brief-once=, =--judge-worker= or =--git-commit= (including that flag with ===), the process appends stdin, stdout and stderr to the named file when that file is private to this user; a symlink is not written",
        group: "ljos",
    },
    Var {
        name: "LJOS_HUD_BIN",
        default: "unset; sibling of ljos, then PATH",
        group: "ljos",
    },
    Var {
        name: "LJOS_HUD_LOG",
        default: "unset; beside the summon socket",
        group: "ljos",
    },
    Var {
        name: "LJOS_HUD_SIZE",
        default: "1100x720; a blank value counts as unset; each side from 320 to 8192",
        group: "ljos",
    },
    Var {
        name: "LJOS_HUD_SOCKET",
        default: "$XDG_RUNTIME_DIR/ljos/hud.sock",
        group: "ljos",
    },
    Var {
        name: "LJOS_HUD_TRAY",
        default: "on",
        group: "ljos",
    },
    Var {
        name: "LJOS_HUD_WATCH_SECS",
        default: "2; a blank value counts as unset; a whole number from 1 to 3600",
        group: "ljos",
    },
    Var {
        name: "LJOS_INBOX_SYNC_WAIT",
        default: "30 seconds",
        group: "ljos",
    },
    Var {
        name: "LJOS_INSTALL_SH",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_INSTALL_URL",
        default: "the published install script",
        group: "ljos",
    },
    Var {
        name: "LJOS_IN_HOOK",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_IN_REPO",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_JUDGE",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_LEASE_SECS",
        default: "900",
        group: "ljos",
    },
    Var {
        name: "LJOS_MAX_PARALLEL",
        default: "the machine's parallelism, clamped to 4",
        group: "ljos",
    },
    Var {
        name: "LJOS_MCP_BIN",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_MCP_CALL_TTL_MS",
        default: "30000",
        group: "ljos",
    },
    Var {
        name: "LJOS_MCP_CONFIG",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_MCP_FORWARDED",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_MCP_GENERATION",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_MCP_IDLE",
        default: "30 minutes",
        group: "ljos",
    },
    Var {
        name: "LJOS_MCP_IDLE_DROP",
        default: "120s",
        group: "ljos",
    },
    Var {
        name: "LJOS_MCP_ORPHAN_IDLE",
        default: "6h",
        group: "ljos",
    },
    Var {
        name: "LJOS_MCP_ROW_CAP",
        default: crate::row_cap::DEFAULT_TEXT,
        group: "ljos",
    },
    Var {
        name: "LJOS_MCP_TIMEOUT",
        default: "30 seconds",
        group: "ljos",
    },
    Var {
        name: "LJOS_MCP_TIMEOUT_MS",
        default: "unset; LJOS_MCP_TIMEOUT applies",
        group: "ljos",
    },
    Var {
        name: "LJOS_MCP_TOOLS",
        default: "the core set",
        group: "ljos",
    },
    Var {
        name: "LJOS_MEMBER_BIN",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_MEMLOCK_TEST_CHILD",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_MEMORY_WHY",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_MEM_PORT",
        default: "8761",
        group: "ljos",
    },
    Var {
        name: "LJOS_MESH_KEY_FILE",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_MESH_LOGIN_SERVER",
        default: "https://hs.grund.rgoswami.me",
        group: "ljos",
    },
    Var {
        name: "LJOS_MESH_SHIELDS_UP",
        default: "unset; trimmed and lowercased 1, true, yes or on are true, any other non-empty value is false, and an unset or blank value reads =shields_up= in mesh.toml and is false when that file does not load",
        group: "ljos",
    },
    Var {
        name: "LJOS_MESH_SOCKET",
        default: "unset; an empty value is ignored, then tailscaled.sock under the mesh state directory when that file is present, else leidarljos-mesh/tailscaled.sock under =XDG_RUNTIME_DIR=, or the per-user runtime directory on Linux when that is unset or empty and the directory exists, when that file is present, else the mesh state socket",
        group: "ljos",
    },
    Var {
        name: "LJOS_MESH_SOCKS_PORT",
        default: concat!(
            "unset; a trimmed port above 0, else a positive ports.socks in ",
            "mesh.toml, else 1055"
        ),
        group: "ljos",
    },
    Var {
        name: "LJOS_MESH_TUN",
        default: "/dev/net/tun",
        group: "ljos",
    },
    Var {
        name: "LJOS_MESH_WAIT",
        default: "30 seconds",
        group: "ljos",
    },
    Var {
        name: "LJOS_OFF",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_ORG_DRIVER",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_PACKSETD_SIGINT_CHILD",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_PACK_CONNECT_MS",
        default: "300, at most 1000",
        group: "ljos",
    },
    Var {
        name: "LJOS_PACK_TIMEOUT_MS",
        default: "4000, at most 5000",
        group: "ljos",
    },
    Var {
        name: "LJOS_PANDOC",
        default: "pandoc on PATH",
        group: "ljos",
    },
    Var {
        name: "LJOS_PANEL_BIN",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_PANEL_CHILD",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_PANEL_COMMAND",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_PANEL_CONCURRENCY",
        default: "the machine's parallelism, clamped to 4",
        group: "ljos",
    },
    Var {
        name: "LJOS_PANEL_HARNESS",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_PANEL_PERSONAS",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_PANEL_RUNNER",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_PANEL_TEMPLATE",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_PANE_TOOL",
        default: "the first tool that answers",
        group: "ljos",
    },
    Var {
        name: "LJOS_POLICYD_WIRE",
        default: "unset; capnp for native binary",
        group: "ljos",
    },
    Var {
        name: "LJOS_POLICY_RECALL_WAIT",
        default: "3 seconds",
        group: "ljos",
    },
    Var {
        name: "LJOS_PROBE_WAIT",
        default: "unset; 0.4 seconds for a --version probe, 2 seconds for the others",
        group: "ljos",
    },
    Var {
        name: "LJOS_PROCESS_NONCE",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_PROC_TREE_PROBE",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_PROGRAMS",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_PROJECT",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_REGISTRY_CHECK",
        default: "unset; --check-crates skips CI, cloud automation and temporary cache directories unless set to on, and off blocks all registry lookups",
        group: "ljos",
    },
    Var {
        name: "LJOS_REMEMBER_SPLIT",
        default: "split; split cuts a long lesson into pieces on a later call, \
                  and refuse prints the pack refusal and queues nothing when \
                  the lesson would be split into pieces",
        group: "ljos",
    },
    Var {
        name: "LJOS_RELEASE_DIR",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_SEARCH_BUSY_WAIT",
        default: "2 seconds",
        group: "ljos",
    },
    Var {
        name: "LJOS_SEARCH_WAIT",
        default: "3 seconds",
        group: "ljos",
    },
    Var {
        name: "LJOS_SEARCH_WARMUP_WAIT",
        default: "5 seconds",
        group: "ljos",
    },
    Var {
        name: "LJOS_SEAT",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_SEAT_KEY",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_SESSION_ID",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_SHARE_FAULT",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_SHARE_WAIT",
        default: "60 seconds",
        group: "ljos",
    },
    Var {
        name: "LJOS_SHELL_SESSION",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_SITTING_CLAIM_RESERVE",
        default: "4 seconds",
        group: "ljos",
    },
    Var {
        name: "LJOS_SITTING_CLAIM_WAIT",
        default: "10 seconds",
        group: "ljos",
    },
    Var {
        name: "LJOS_STALE_DAYS",
        default: "7",
        group: "ljos",
    },
    Var {
        name: "LJOS_SYNC_HOST",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_TEST_ARGV",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_TEST_CANON",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_TEST_CANON_TMP",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_TEST_HARNESS",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_TEST_HISTORY_ROOT",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_TEST_HOSTNAME",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_TEST_REQUIRE_TOOLS",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_TEST_SESSION",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_TEST_SHARD_SLOW",
        default: "ljos:release_runner",
        group: "ljos",
    },
    Var {
        name: "LJOS_TEST_WRITER_DIRECTORY",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_TRACKER_BATCH_SECS",
        default: "60 seconds",
        group: "ljos",
    },
    Var {
        name: "LJOS_TRACKER_DIR",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_TRACKER_GC_BYTES",
        default: "33554432 bytes",
        group: "ljos",
    },
    Var {
        name: "LJOS_TRACKER_GIT",
        default: "push",
        group: "ljos",
    },
    Var {
        name: "LJOS_TRACKER_GIT_INTERVAL_SECS",
        default: "300 seconds",
        group: "ljos",
    },
    Var {
        name: "LJOS_TRACKER_GIT_MAX_WRITES",
        default: "25 writes",
        group: "ljos",
    },
    Var {
        name: "LJOS_TRACKER_GIT_NO_SPAWN",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_TRACKER_GIT_PUSH",
        default: "1",
        group: "ljos",
    },
    Var {
        name: "LJOS_TRACKER_LOCK_WAIT",
        default: "20 seconds",
        group: "ljos",
    },
    Var {
        name: "LJOS_TRACKER_LOG_KEY",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_TRACKER_PUSH_WAIT",
        default: "5 seconds",
        group: "ljos",
    },
    Var {
        name: "LJOS_TRACKER_REMOTE",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_TRACKER_SEARCH",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_TRACKER_SPLIT_BYTES",
        default: "1048576 bytes",
        group: "ljos",
    },
    Var {
        name: "LJOS_TRACKER_TOKEN",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_TRACKER_VERB_WAIT",
        default: "15 seconds",
        group: "ljos",
    },
    Var {
        name: "LJOS_TRACK_WORK",
        default: "off",
        group: "ljos",
    },
    Var {
        name: "LJOS_UNATTENDED",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_USER_RULES_SYNC",
        default: "on",
        group: "ljos",
    },
    Var {
        name: "LJOS_USER_RULES_SYNC_MS",
        default: "4000 after a write, 1500 at session start, 8000 for --sync",
        group: "ljos",
    },
    Var {
        name: "LJOS_USER_RULES_TRACKER",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_WAKE_BIN",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_WAKE_COMMIT",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_WAKE_FROM",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_WAKE_INTERRUPT",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_WAKE_ISSUE",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_WAKE_LAUNCHER_KEY",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_WAKE_MSG",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_WAKE_SEAT",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_WORKFLOW_LOCK_WAIT",
        default: "30",
        group: "ljos",
    },
    Var {
        name: "LJOS_WRITER_PIDFILE",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_WRITER_STANDIN",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "LJOS_WRITE_SCOPE",
        default: "unset",
        group: "ljos",
    },
    Var {
        name: "PACKSET_AUTH",
        default: "unset",
        group: "packset",
    },
    Var {
        name: "PACKSET_HOME",
        default: "$HOME/.local/share/packset",
        group: "packset",
    },
    Var {
        name: "PACKSET_PORT",
        default: "8761",
        group: "packset",
    },
    Var {
        name: "PACKSET_TIMEOUT_MS",
        default: "unset; a hook uses 1500 and a command uses 4000",
        group: "packset",
    },
    Var {
        name: "PACKSET_TOKEN",
        default: "unset",
        group: "packset",
    },
    Var {
        name: "PACKSET_TOKEN_FILE",
        default: "unset",
        group: "packset",
    },
    Var {
        name: "PACKSET_URL",
        default: "http://127.0.0.1:8761",
        group: "packset",
    },
    Var {
        name: "PACKSET_WORKSPACE",
        default: "seat",
        group: "packset",
    },
    Var {
        name: "ISSUE_ROOT",
        default: "unset",
        group: "vissue",
    },
    Var {
        name: "VISSUE_AGENT",
        default: "unset",
        group: "vissue",
    },
    Var {
        name: "VISSUE_CONFIG",
        default: "$XDG_CONFIG_HOME/vissue/config.toml",
        group: "vissue",
    },
    Var {
        name: "VISSUE_IN_REPO",
        default: "unset",
        group: "vissue",
    },
    Var {
        name: "VISSUE_NO_ROUTE",
        default: "unset",
        group: "vissue",
    },
    Var {
        name: "VISSUE_PREFIX",
        default: "Software, when ljos creates the tracker",
        group: "vissue",
    },
    Var {
        name: "VISSUE_ROOT",
        default: "unset; then root in the vissue config, else $XDG_DATA_HOME/vissue/tracker",
        group: "vissue",
    },
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    User,
    Seat,
    Project,
    Named,
    Gates,
    Mail,
}

struct Layer {
    role: Role,
    path: PathBuf,
}

struct Found {
    key: String,
    value: String,
    path: PathBuf,
    role: Role,
    order: usize,
    kind: RawKind,
}

/// The toml kind a found value had, so a check can use the reader's arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RawKind {
    Text,
    Int,
    Bool,
    Other,
}

fn raw_kind(value: &toml::Value) -> RawKind {
    match value {
        toml::Value::String(_) => RawKind::Text,
        toml::Value::Integer(_) => RawKind::Int,
        toml::Value::Boolean(_) => RawKind::Bool,
        _ => RawKind::Other,
    }
}

/// The line and column toml reports for `err`, both starting at 1.
pub(crate) fn toml_line_column(err: &toml::de::Error) -> (usize, usize) {
    let shown = err.to_string();
    let number = |label: &str| -> Option<usize> {
        let rest = shown.split_once(label)?.1;
        let digits: String = rest
            .chars()
            .skip_while(|ch| !ch.is_ascii_digit())
            .take_while(|ch| ch.is_ascii_digit())
            .collect();
        digits.parse().ok()
    };
    (number("line ").unwrap_or(1), number("column ").unwrap_or(1))
}

fn expected(kind: Kind) -> &'static str {
    match kind {
        Kind::Bool => "true or false",
        Kind::Int => "a whole number",
        Kind::Str => "a string",
        Kind::StrList => "a list of strings",
        Kind::Path => "a path",
        Kind::PathList => "a list of paths",
        Kind::Scalar => "a whole number, a duration or true or false",
        Kind::Command => "a string or a list of strings",
    }
}

fn got(value: &toml::Value) -> &'static str {
    match value {
        toml::Value::String(_) => "a string",
        toml::Value::Integer(_) => "a whole number",
        toml::Value::Float(_) => "a number",
        toml::Value::Boolean(_) => "true or false",
        toml::Value::Array(_) => "a list",
        toml::Value::Table(_) => "a table",
        toml::Value::Datetime(_) => "a date",
    }
}

fn type_ok(kind: Kind, value: &toml::Value) -> bool {
    match kind {
        Kind::Bool => value.as_bool().is_some(),
        Kind::Int => value.as_integer().is_some(),
        Kind::Str | Kind::Path => value.as_str().is_some(),
        Kind::StrList | Kind::PathList => value
            .as_array()
            .is_some_and(|items| items.iter().all(|item| item.as_str().is_some())),
        Kind::Scalar => matches!(
            value,
            toml::Value::String(_) | toml::Value::Integer(_) | toml::Value::Boolean(_)
        ),
        Kind::Command => {
            value.as_str().is_some()
                || value
                    .as_array()
                    .is_some_and(|items| items.iter().all(|item| item.as_str().is_some()))
        }
    }
}

fn edit_distance(left: &str, right: &str) -> usize {
    let left: Vec<char> = left.chars().collect();
    let right: Vec<char> = right.chars().collect();
    let mut prev: Vec<usize> = (0..=right.len()).collect();
    let mut next = vec![0; right.len() + 1];
    for (i, ca) in left.iter().enumerate() {
        next[0] = i + 1;
        for (j, cb) in right.iter().enumerate() {
            let cost = usize::from(ca != cb);
            next[j + 1] = (prev[j + 1] + 1).min(next[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut next);
    }
    prev[right.len()]
}

fn nearest<'a>(name: &str, pool: impl IntoIterator<Item = &'a str>) -> &'a str {
    let mut best = "";
    let mut best_distance = usize::MAX;
    for candidate in pool {
        if candidate == name {
            continue;
        }
        let distance = edit_distance(&name.to_ascii_lowercase(), &candidate.to_ascii_lowercase());
        if distance < best_distance
            || (distance == best_distance && (best.is_empty() || candidate < best))
        {
            best = candidate;
            best_distance = distance;
        }
    }
    best
}

fn key_names() -> Vec<&'static str> {
    let mut names: Vec<&str> = KEYS.iter().map(|key| key.name).collect();
    names.sort_unstable();
    names.dedup();
    names
}

fn known_var(name: &str) -> bool {
    VARS.iter().any(|var| var.name == name) || name.starts_with("LJOS_WAKE_")
}

fn key_for(section: &str, name: &str) -> Option<&'static Key> {
    KEYS.iter()
        .find(|key| key.section == section && key.name == name)
}

fn homes_of(name: &str) -> String {
    let mut homes: Vec<&str> = KEYS
        .iter()
        .filter(|key| key.name == name)
        .map(|key| {
            if key.section.is_empty() {
                "the top of the file"
            } else {
                key.section
            }
        })
        .collect();
    homes.sort_unstable();
    homes.dedup();
    match homes.as_slice() {
        [] => "no section".to_string(),
        [one] if *one == "the top of the file" => (*one).to_string(),
        [one] => format!("[{one}]"),
        many => {
            let last = many[many.len() - 1];
            let last = if last == "the top of the file" {
                last.to_string()
            } else {
                format!("[{last}]")
            };
            let rest: Vec<String> = many[..many.len() - 1]
                .iter()
                .map(|place| {
                    if *place == "the top of the file" {
                        (*place).to_string()
                    } else {
                        format!("[{place}]")
                    }
                })
                .collect();
            format!("{} or {last}", rest.join(", "))
        }
    }
}

fn show_value(value: &toml::Value) -> String {
    match value {
        toml::Value::String(text) => text.clone(),
        toml::Value::Integer(n) => n.to_string(),
        toml::Value::Boolean(on) => on.to_string(),
        toml::Value::Float(n) => n.to_string(),
        toml::Value::Array(items) => items
            .iter()
            .filter_map(|item| {
                item.as_str()
                    .map(str::to_string)
                    .or_else(|| Some(show_value(item)))
            })
            .collect::<Vec<_>>()
            .join(", "),
        toml::Value::Datetime(dt) => dt.to_string(),
        toml::Value::Table(_) => "a table".to_string(),
    }
}

/// A variable whose value is a secret reads `set`. `LJOS_SEAT_KEY` names a
/// key file, so its value shows only when it is a path.
fn redact(name: &str, value: &str) -> String {
    let secret = name.contains("TOKEN")
        || name.contains("SECRET")
        || name.contains("PASSPHRASE")
        || name.ends_with("_KEY");
    let path_only = name == "LJOS_SEAT_KEY" && crate::names_a_path(value);
    if secret && !path_only {
        "set".to_string()
    } else {
        value.to_string()
    }
}

fn off_word(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "off" | "0" | "false" | "no"
    )
}

fn seat_name() -> Option<String> {
    let name = std::env::var("LJOS_SEAT").ok()?;
    let name = name.trim();
    if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains("..") {
        None
    } else {
        Some(name.to_string())
    }
}

fn git_root(start: &Path) -> Option<PathBuf> {
    let mut dir = start.to_path_buf();
    loop {
        if dir.join(".git").exists() {
            return Some(dir);
        }
        if !dir.pop() {
            return None;
        }
    }
}

fn layers(cwd: Option<&Path>) -> Vec<Layer> {
    let mut out = Vec::new();
    if let Some(base) = crate::config_base() {
        out.push(Layer {
            role: Role::User,
            path: base.join("ljos").join("ljos.toml"),
        });
        if let Some(seat) = seat_name() {
            out.push(Layer {
                role: Role::Seat,
                path: base.join("ljos").join("seats").join(seat).join("ljos.toml"),
            });
        }
        out.push(Layer {
            role: Role::Mail,
            path: base.join("ljos").join("mail.toml"),
        });
    }
    if let Some(cwd) = cwd {
        out.push(Layer {
            role: Role::Project,
            path: cwd.join("ljos.toml"),
        });
        if let Some(root) = git_root(cwd) {
            let at_root = root.join("ljos.toml");
            if at_root != cwd.join("ljos.toml") {
                out.push(Layer {
                    role: Role::Project,
                    path: at_root,
                });
            }
            out.push(Layer {
                role: Role::Gates,
                path: root.join(".ljos").join("gates.toml"),
            });
        }
    }
    if let Some(path) = std::env::var_os("LJOS_CONFIG").filter(|path| !path.is_empty()) {
        out.push(Layer {
            role: Role::Named,
            path: PathBuf::from(path),
        });
    }
    out
}

struct Report {
    warnings: Vec<String>,
    rows: Vec<String>,
}

fn parse_file(layer: &Layer, warnings: &mut Vec<String>, found: &mut Vec<Found>) {
    if layer.role == Role::Named {
        match std::fs::metadata(&layer.path) {
            Ok(_) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                warnings.push(format!(
                    "LJOS_CONFIG names {}, which {}",
                    layer.path.display(),
                    missing_why(&layer.path)
                ));
                return;
            }
            // Permission and other errors fall through to the read, which
            // says the file cannot be read. `exists` would call them missing.
            Err(_) => {}
        }
    }
    let text = match crate::read_plain_file(&layer.path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return,
        Err(err) => {
            warnings.push(format!("{}: cannot be read ({err})", layer.path.display()));
            return;
        }
    };
    if text.trim().is_empty() {
        return;
    }
    let value: toml::Value = match toml::from_str(&text) {
        Ok(value) => value,
        Err(err) => {
            let (line, column) = toml_line_column(&err);
            let message = err.message().lines().next().unwrap_or("invalid TOML");
            warnings.push(format!(
                "{}:{line}:{column}: invalid TOML: {message}, so run `ljos doctor`.",
                layer.path.display()
            ));
            return;
        }
    };
    let Some(root) = value.as_table() else {
        warnings.push(format!(
            "{}:1:1: invalid TOML: the file is not a table",
            layer.path.display()
        ));
        return;
    };
    walk(layer, "", root, warnings, found);
}

fn walk(
    layer: &Layer,
    section: &str,
    table: &toml::map::Map<String, toml::Value>,
    warnings: &mut Vec<String>,
    found: &mut Vec<Found>,
) {
    if section == "mail" && !matches!(layer.role, Role::User | Role::Mail) {
        warnings.push(format!(
            "[mail] in {} is read only from the user's ljos.toml or mail.toml",
            layer.path.display()
        ));
    }
    if section == "cloud" && layer.role != Role::Seat {
        warnings.push(format!(
            "[cloud] in {} is read only from the seat ljos.toml",
            layer.path.display()
        ));
    }
    for (name, value) in table {
        // `row_cap`, `idle_drop` and `orphan_idle` come from the readers'
        // own file list, not from this walk.
        if section == "mcp" && matches!(name.as_str(), "row_cap" | "idle_drop" | "orphan_idle") {
            continue;
        }
        if section.is_empty() && SECTIONS.contains(&name.as_str()) {
            if let Some(inner) = value.as_table() {
                walk(layer, name, inner, warnings, found);
            } else {
                warnings.push(format!(
                    "key `{name}` in {} is {}, expected a table",
                    layer.path.display(),
                    got(value)
                ));
            }
            continue;
        }
        let Some(spec) = key_for(section, name) else {
            if section.is_empty() && value.as_table().is_some() {
                warnings.push(format!(
                    "unknown key `{name}` in {}; nearest is `{}`",
                    layer.path.display(),
                    nearest(name, key_names())
                ));
                continue;
            }
            if KEYS.iter().any(|key| key.name == name) {
                let place = if section.is_empty() {
                    "the top of the file".to_string()
                } else {
                    format!("[{section}]")
                };
                warnings.push(format!(
                    "key `{name}` under {place} in {} is not read there; it belongs {}",
                    layer.path.display(),
                    homes_of(name)
                ));
            } else {
                let where_ = if section.is_empty() {
                    format!("in {}", layer.path.display())
                } else {
                    format!("under [{section}] in {}", layer.path.display())
                };
                warnings.push(format!(
                    "unknown key `{name}` {where_}; nearest is `{}`",
                    nearest(name, key_names())
                ));
            }
            continue;
        };
        if !type_ok(spec.kind, value) {
            warnings.push(format!(
                "key `{name}` in {} is {}, expected {}",
                layer.path.display(),
                got(value),
                expected(spec.kind)
            ));
            continue;
        }
        if spec.kind == Kind::Int {
            if let Some(n) = value.as_integer() {
                if name == "quorum" && n < 1 {
                    warnings.push(format!(
                        "key `quorum` in {} is {n}, expected a whole number of names, 1 or more",
                        layer.path.display()
                    ));
                    continue;
                }
            }
        }
        if spec.kind == Kind::Path {
            if let Some(raw) = value.as_str() {
                if !raw.is_empty() && !off_word(raw) {
                    let target = resolve_path(raw, &layer.path);
                    if let Some(why) = absent_path(&target) {
                        warnings.push(format!(
                            "key `{name}` in {} names {}, which {why}",
                            layer.path.display(),
                            target.display()
                        ));
                    }
                }
            }
        }
        let key = if section.is_empty() || section == "gates" {
            (*name).clone()
        } else {
            format!("{section}.{name}")
        };
        let order = found.len();
        found.push(Found {
            key,
            value: show_value(value),
            path: layer.path.clone(),
            role: layer.role,
            order,
            kind: raw_kind(value),
        });
    }
}

fn resolve_path(raw: &str, file: &Path) -> PathBuf {
    let path = crate::expand(raw);
    if path.is_absolute() {
        path
    } else {
        file.parent().unwrap_or(Path::new(".")).join(path)
    }
}

/// Why `path` is not a usable file, or `None` when it can be stat'd.
/// A dangling symlink and a permission error are not "does not exist".
fn absent_path(path: &Path) -> Option<String> {
    match std::fs::metadata(path) {
        Ok(_) => None,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Some(missing_why(path)),
        Err(err) => Some(format!("cannot be read ({err})")),
    }
}

fn missing_why(path: &Path) -> String {
    if std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink()) {
        "is a dangling symlink".to_string()
    } else {
        "does not exist".to_string()
    }
}

fn env_nonempty(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// The raw text of `name` when it is set and not only whitespace.
/// The text is not trimmed.
/// A reader that trims does that inside its own parse.
fn env_raw(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
}

/// What the reader did with one value `ljos doctor` prints.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Verdict {
    /// The reader kept the value. The row stays as it was.
    Used,
    /// The reader left this value and kept `in_effect`.
    Ignored { in_effect: String },
    /// The reader stopped at a ceiling. `to` is what it kept.
    Clamped { to: String },
    /// A variable won, so this file is not what the reader kept.
    Overridden { by: String, in_effect: String },
}

enum Unit {
    Secs,
    Millis,
    Count,
}

fn span_text(span: std::time::Duration) -> String {
    if span.subsec_nanos() == 0 {
        format!("{}s", span.as_secs())
    } else {
        let ms = u64::try_from(span.as_millis()).unwrap_or(u64::MAX);
        format!("{ms}ms")
    }
}

fn show_counted(counted: crate::Counted, unit: Unit) -> Verdict {
    let text = match unit {
        Unit::Secs => format!("{}s", counted.value()),
        Unit::Millis => format!("{}ms", counted.value()),
        Unit::Count => counted.value().to_string(),
    };
    match counted {
        crate::Counted::Used(_) => Verdict::Used,
        crate::Counted::Ignored(_) => Verdict::Ignored { in_effect: text },
        crate::Counted::Clamped(_) => Verdict::Clamped { to: text },
    }
}

fn show_span(counted: crate::Counted, span: std::time::Duration) -> Verdict {
    let text = span_text(span);
    match counted {
        crate::Counted::Used(_) => Verdict::Used,
        crate::Counted::Ignored(_) => Verdict::Ignored { in_effect: text },
        crate::Counted::Clamped(_) => Verdict::Clamped { to: text },
    }
}

fn secs(counted: crate::Counted) -> Verdict {
    show_counted(counted, Unit::Secs)
}

fn millis(counted: crate::Counted) -> Verdict {
    show_counted(counted, Unit::Millis)
}

fn count(counted: crate::Counted) -> Verdict {
    show_counted(counted, Unit::Count)
}

fn judge_export(raw: &str) -> Verdict {
    secs(crate::memory_port::export_counted(Some(raw)))
}

fn judge_search(raw: &str) -> Verdict {
    secs(crate::search_wait_counted(Some(raw)))
}

fn judge_warmup(raw: &str) -> Verdict {
    secs(crate::search_warmup_counted(Some(raw)))
}

fn judge_busy(raw: &str) -> Verdict {
    secs(crate::search_busy_counted(Some(raw)))
}

fn judge_inbox(raw: &str) -> Verdict {
    secs(crate::sync::inbox_sync_counted(Some(raw)))
}

fn judge_lease(raw: &str) -> Verdict {
    secs(crate::lease_counted(Some(raw)))
}

fn judge_gc(raw: &str) -> Verdict {
    count(crate::gc_bytes_counted(Some(raw)))
}

fn judge_split(raw: &str) -> Verdict {
    count(crate::split_bytes_counted(Some(raw)))
}

fn judge_lock_wait(raw: &str) -> Verdict {
    secs(crate::lock_wait_counted(Some(raw)))
}

fn judge_batch(raw: &str) -> Verdict {
    secs(crate::batch_counted(Some(raw)))
}

fn judge_push(raw: &str) -> Verdict {
    secs(crate::push_wait_counted(Some(raw)))
}

fn judge_policy(raw: &str) -> Verdict {
    secs(crate::policy_recall_counted(Some(raw)))
}

fn judge_flush_interval(raw: &str) -> Verdict {
    secs(crate::sidecar_log::flush_interval_counted(Some(raw)))
}

fn judge_flush_writes(raw: &str) -> Verdict {
    count(crate::sidecar_log::flush_writes_counted(Some(raw)))
}

fn judge_reserve(raw: &str) -> Verdict {
    let (counted, span) = crate::claim_reserve_for(raw);
    show_span(counted, span)
}

fn judge_admit(raw: &str) -> Verdict {
    millis(crate::hookd::admit_from(Some(raw)))
}

fn judge_slots(raw: &str) -> Verdict {
    count(crate::hookd::slots_counted(Some(raw)))
}

fn judge_queue(raw: &str) -> Verdict {
    count(crate::hookd::queue_counted(Some(raw)))
}

fn judge_ttl(raw: &str) -> Verdict {
    millis(crate::subagent::call_ttl_counted(Some(raw)))
}

fn judge_claim_wait(raw: &str) -> Verdict {
    secs(crate::claim_wait_counted(Some(raw)))
}

fn judge_graph_wait(raw: &str) -> Verdict {
    secs(crate::graph_wait_counted(Some(raw)))
}

fn judge_verb(raw: &str) -> Verdict {
    let (counted, span) = crate::verb_wait_span(Some(raw));
    show_span(counted, span)
}

fn judge_mesh_wait(raw: &str) -> Verdict {
    secs(crate::mesh::mesh_wait_counted(Some(raw)))
}

fn judge_run_lock(raw: &str) -> Verdict {
    secs(crate::workflow_skel::run_lock_counted(Some(raw)))
}

fn judge_call_timeout(raw: &str) -> Verdict {
    secs(crate::call_deadline::call_timeout_counted(Some(raw)))
}

fn judge_guard(raw: &str) -> Verdict {
    let (counted, span) = crate::guard_span(Some(raw));
    show_span(counted, span)
}

fn judge_share(raw: &str) -> Verdict {
    let (counted, span) = crate::share_io::share_wait_read(raw);
    show_span(counted, span)
}

fn judge_stale(raw: &str) -> Verdict {
    count(crate::quiet_claims::stale_days_counted(Some(raw)))
}

fn judge_panel(raw: &str) -> Verdict {
    count(crate::panel_counted(raw))
}

fn judge_parallel(raw: &str) -> Verdict {
    count(crate::parallel_counted(raw))
}

fn judge_hook_pack(raw: &str) -> Verdict {
    millis(crate::hook_pack_from(Some(raw)))
}

fn judge_cmd_pack(raw: &str) -> Verdict {
    millis(crate::cmd_pack_from(Some(raw)))
}

fn judge_connect(raw: &str) -> Verdict {
    millis(crate::connect_from(Some(raw)))
}

fn judge_timeout_ms(raw: &str) -> Verdict {
    let (counted, span) = crate::tool_bound::timeout_ms_read(raw);
    show_span(counted, span)
}

fn judge_timeout_secs(raw: &str) -> Verdict {
    let (counted, span) = crate::tool_bound::timeout_secs_read(raw);
    show_span(counted, span)
}

fn judge_socks(raw: &str) -> Verdict {
    count(crate::mesh::socks_counted(raw))
}

fn judge_mcp_idle(raw: &str) -> Verdict {
    match crate::bookkeep::idle_limit_read(Some(raw)) {
        crate::bookkeep::IdleRead::Off | crate::bookkeep::IdleRead::Window(_) => Verdict::Used,
        crate::bookkeep::IdleRead::Fallback(span) => Verdict::Ignored {
            in_effect: span_text(span),
        },
    }
}

fn idle_text(raw: &str, default: std::time::Duration, orphan_zero: bool) -> Verdict {
    match crate::idle_drop::read_text(raw, default, orphan_zero) {
        crate::idle_drop::Read::Set(_) => Verdict::Used,
        crate::idle_drop::Read::Fallback(span) => Verdict::Ignored {
            in_effect: span_text(span),
        },
    }
}

fn judge_idle_drop(raw: &str) -> Verdict {
    idle_text(raw, crate::idle_drop::idle_default(), false)
}

fn judge_orphan(raw: &str) -> Verdict {
    idle_text(raw, crate::idle_drop::orphan_default(), true)
}

fn judge_row(raw: &str) -> Verdict {
    count(crate::row_cap::counted(Some(raw)))
}

fn judge_registry(raw: &str) -> Verdict {
    match crate::registry_check_read(raw) {
        crate::RegistryRead::Set(_) => Verdict::Used,
        crate::RegistryRead::Fallback => Verdict::Ignored {
            in_effect: "auto".to_string(),
        },
    }
}

fn judge_atom_now(raw: &str) -> Verdict {
    millis(crate::atom_now_counted(Some(raw)))
}

fn judge_probe_wait(raw: &str) -> Verdict {
    if crate::probe_wait_secs(raw).is_some() {
        Verdict::Used
    } else {
        Verdict::Ignored {
            in_effect: crate::probe_wait_in_effect(),
        }
    }
}

fn judge_sync_ms(raw: &str) -> Verdict {
    if crate::user_rules::sync_budget_millis(raw).is_some() {
        Verdict::Used
    } else {
        Verdict::Ignored {
            in_effect: crate::user_rules::sync_budgets_in_effect(),
        }
    }
}

fn judge_claim_now(raw: &str) -> Verdict {
    if crate::claim_age::claim_now_parsed(raw).is_some() {
        Verdict::Used
    } else {
        Verdict::Ignored {
            in_effect: "the clock".to_string(),
        }
    }
}

type CheckFn = fn(&str) -> Verdict;

/// A variable or a key whose reader falls back, clamps, or skips a value
/// of the right type. Each check calls that reader.
const CHECKS: &[(&str, CheckFn)] = &[
    ("LJOS_ATOM_NOW_MS", judge_atom_now),
    ("LJOS_CALL_TIMEOUT", judge_call_timeout),
    ("LJOS_CLAIM_GRAPH_WAIT", judge_graph_wait),
    ("LJOS_CLAIM_NOW", judge_claim_now),
    ("LJOS_EXPORT_WAIT", judge_export),
    ("LJOS_GUARD_TIMEOUT", judge_guard),
    ("LJOS_HOOK_ADMIT_MS", judge_admit),
    ("LJOS_HOOK_PACK_TIMEOUT_MS", judge_hook_pack),
    ("LJOS_HOOK_QUEUE", judge_queue),
    ("LJOS_HOOK_SLOTS", judge_slots),
    ("LJOS_INBOX_SYNC_WAIT", judge_inbox),
    ("LJOS_LEASE_SECS", judge_lease),
    ("LJOS_MAX_PARALLEL", judge_parallel),
    ("LJOS_MCP_CALL_TTL_MS", judge_ttl),
    ("LJOS_MCP_IDLE", judge_mcp_idle),
    ("LJOS_MCP_IDLE_DROP", judge_idle_drop),
    ("LJOS_MCP_ORPHAN_IDLE", judge_orphan),
    ("LJOS_MCP_ROW_CAP", judge_row),
    ("LJOS_MCP_TIMEOUT", judge_timeout_secs),
    ("LJOS_MCP_TIMEOUT_MS", judge_timeout_ms),
    ("LJOS_MESH_SOCKS_PORT", judge_socks),
    ("LJOS_MESH_WAIT", judge_mesh_wait),
    ("LJOS_PACK_CONNECT_MS", judge_connect),
    ("LJOS_PACK_TIMEOUT_MS", judge_cmd_pack),
    ("LJOS_PANEL_CONCURRENCY", judge_panel),
    ("LJOS_POLICY_RECALL_WAIT", judge_policy),
    ("LJOS_PROBE_WAIT", judge_probe_wait),
    ("LJOS_REGISTRY_CHECK", judge_registry),
    ("LJOS_SEARCH_BUSY_WAIT", judge_busy),
    ("LJOS_SEARCH_WAIT", judge_search),
    ("LJOS_SEARCH_WARMUP_WAIT", judge_warmup),
    ("LJOS_SHARE_WAIT", judge_share),
    ("LJOS_SITTING_CLAIM_RESERVE", judge_reserve),
    ("LJOS_SITTING_CLAIM_WAIT", judge_claim_wait),
    ("LJOS_STALE_DAYS", judge_stale),
    ("LJOS_TRACKER_BATCH_SECS", judge_batch),
    ("LJOS_TRACKER_GC_BYTES", judge_gc),
    ("LJOS_TRACKER_GIT_INTERVAL_SECS", judge_flush_interval),
    ("LJOS_TRACKER_GIT_MAX_WRITES", judge_flush_writes),
    ("LJOS_TRACKER_LOCK_WAIT", judge_lock_wait),
    ("LJOS_TRACKER_PUSH_WAIT", judge_push),
    ("LJOS_TRACKER_SPLIT_BYTES", judge_split),
    ("LJOS_TRACKER_VERB_WAIT", judge_verb),
    ("LJOS_USER_RULES_SYNC_MS", judge_sync_ms),
    ("LJOS_WORKFLOW_LOCK_WAIT", judge_run_lock),
    ("idle_drop", judge_idle_drop),
    ("orphan_idle", judge_orphan),
    ("row_cap", judge_row),
];

fn short_name(name: &str) -> &str {
    name.rsplit_once('.')
        .map(|(_, short)| short)
        .unwrap_or(name)
}

fn check_of(name: &str) -> Option<CheckFn> {
    let short = short_name(name);
    CHECKS
        .iter()
        .find(|(known, _)| *known == name || *known == short)
        .map(|(_, check)| *check)
}

fn idle_kind(name: &str, raw: &str, kind: RawKind) -> Option<Verdict> {
    let (default, orphan) = match short_name(name) {
        "idle_drop" => (crate::idle_drop::idle_default(), false),
        "orphan_idle" => (crate::idle_drop::orphan_default(), true),
        _ => return None,
    };
    let read = match kind {
        RawKind::Int => {
            let Ok(n) = raw.parse::<i64>() else {
                return Some(Verdict::Used);
            };
            crate::idle_drop::read_int(n)
        }
        RawKind::Bool => {
            // Boolean `false` is off.
            // Boolean `true` is not a setting: the shared reader omits that
            // file, so an earlier window stays.
            return Some(Verdict::Used);
        }
        _ => crate::idle_drop::read_text(raw, default, orphan),
    };
    Some(match read {
        crate::idle_drop::Read::Set(_) => Verdict::Used,
        crate::idle_drop::Read::Fallback(span) => Verdict::Ignored {
            in_effect: span_text(span),
        },
    })
}

fn verdict_for(name: &str, raw: &str, kind: RawKind) -> Verdict {
    if kind != RawKind::Text {
        if let Some(verdict) = idle_kind(name, raw, kind) {
            return verdict;
        }
    }
    match check_of(name) {
        Some(check) => check(raw),
        None => Verdict::Used,
    }
}

fn finish_row(base: &str, verdict: Verdict) -> String {
    match verdict {
        Verdict::Used => base.to_string(),
        Verdict::Ignored { in_effect } => format!("{base}; ignored, {in_effect} is in effect"),
        Verdict::Clamped { to } => format!("{base}; clamped to {to}"),
        Verdict::Overridden { by, in_effect } => {
            format!("{base}; overridden by {by}, {in_effect} is in effect")
        }
    }
}

fn push_mcp(found: &mut Vec<Found>, key: &str, value: String, path: PathBuf, kind: RawKind) {
    let order = found.len();
    found.push(Found {
        key: key.to_string(),
        value,
        path,
        role: Role::Named,
        order,
        kind,
    });
}

fn warn_type(warnings: &mut Vec<String>, name: &str, path: &Path, value: &toml::Value, kind: Kind) {
    warnings.push(format!(
        "key `{name}` in {} is {}, expected {}",
        path.display(),
        got(value),
        expected(kind)
    ));
}

/// `mcp.row_cap` from [`crate::row_cap::cap_files`], the reader's own list.
fn append_row_cap(found: &mut Vec<Found>, warnings: &mut Vec<String>) {
    for note in crate::row_cap::cap_files() {
        match note {
            crate::row_cap::CapFile::Set { path, raw } => {
                push_mcp(found, "mcp.row_cap", raw, path, RawKind::Int);
            }
            crate::row_cap::CapFile::Bad { path, value } => {
                warn_type(warnings, "row_cap", &path, &value, Kind::Int);
            }
        }
    }
}

fn append_idle(found: &mut Vec<Found>, warnings: &mut Vec<String>, orphan: bool) {
    let (key, name, notes) = if orphan {
        (
            "mcp.orphan_idle",
            "orphan_idle",
            crate::idle_drop::orphan_idle_notes(),
        )
    } else {
        (
            "mcp.idle_drop",
            "idle_drop",
            crate::idle_drop::idle_drop_notes(),
        )
    };
    for note in notes {
        match note {
            crate::idle_drop::IdleNote::Hit(hit) => {
                let kind = match hit.shape {
                    crate::idle_drop::IdleShape::Int => RawKind::Int,
                    crate::idle_drop::IdleShape::Text => RawKind::Text,
                    crate::idle_drop::IdleShape::Bool => RawKind::Bool,
                };
                push_mcp(found, key, hit.raw, hit.path, kind);
            }
            crate::idle_drop::IdleNote::Bad { path, value } => {
                warn_type(warnings, name, &path, &value, Kind::Scalar);
            }
        }
    }
}

fn append_shared_mcp(found: &mut Vec<Found>, warnings: &mut Vec<String>) {
    append_row_cap(found, warnings);
    append_idle(found, warnings, false);
    append_idle(found, warnings, true);
}

/// The variable that wins over `key` when that variable is set.
fn overriding_var(key: &str) -> Option<&'static str> {
    match key {
        "mcp.row_cap" => Some("LJOS_MCP_ROW_CAP"),
        "mcp.idle_drop" => Some("LJOS_MCP_IDLE_DROP"),
        "mcp.orphan_idle" => Some("LJOS_MCP_ORPHAN_IDLE"),
        _ => None,
    }
}

fn var_overrides_files(name: &str) -> bool {
    matches!(
        name,
        "LJOS_MCP_ROW_CAP" | "LJOS_MCP_IDLE_DROP" | "LJOS_MCP_ORPHAN_IDLE"
    ) && env_raw(name).is_some()
}

/// The text the reader keeps for a value it accepted, or the fallback.
fn in_effect_text(name: &str, raw: &str) -> String {
    match verdict_for(name, raw, RawKind::Text) {
        Verdict::Ignored { in_effect } | Verdict::Clamped { to: in_effect } => in_effect,
        Verdict::Used => used_text(name, raw),
        Verdict::Overridden { in_effect, .. } => in_effect,
    }
}

fn used_text(name: &str, raw: &str) -> String {
    match (name, short_name(name)) {
        ("LJOS_MCP_ROW_CAP", _) | (_, "row_cap") => {
            crate::row_cap::counted(Some(raw)).value().to_string()
        }
        ("LJOS_MCP_IDLE_DROP", _) | (_, "idle_drop") => idle_effect(raw, false),
        ("LJOS_MCP_ORPHAN_IDLE", _) | (_, "orphan_idle") => idle_effect(raw, true),
        _ => raw.trim().to_string(),
    }
}

fn idle_effect(raw: &str, orphan: bool) -> String {
    let default = if orphan {
        crate::idle_drop::orphan_default()
    } else {
        crate::idle_drop::idle_default()
    };
    match crate::idle_drop::read_text(raw, default, orphan) {
        crate::idle_drop::Read::Set(Some(span)) | crate::idle_drop::Read::Fallback(span) => {
            span_text(span)
        }
        crate::idle_drop::Read::Set(None) => "off".to_string(),
    }
}

/// What the row shows.
/// A reader that trims agrees on the trimmed text, so the spaces stay off
/// the row.
/// A reader that does not trim disagrees, and the raw text stays.
fn shown_env(name: &str, raw: &str) -> String {
    let trimmed = raw.trim();
    let as_set = verdict_for(name, raw, RawKind::Text);
    let text = if as_set == verdict_for(name, trimmed, RawKind::Text) {
        trimmed
    } else {
        raw
    };
    redact(name, text)
}

fn file_verdict(item: &Found) -> Verdict {
    if let Some(var) = overriding_var(&item.key) {
        if var_overrides_files(var) {
            let raw = env_raw(var).unwrap_or_default();
            return Verdict::Overridden {
                by: var.to_string(),
                in_effect: in_effect_text(var, &raw),
            };
        }
    }
    verdict_for(&item.key, &item.value, item.kind)
}

fn report(cwd: Option<&Path>) -> Report {
    let mut warnings = Vec::new();
    let mut found = Vec::new();
    let files = layers(cwd);
    for layer in &files {
        parse_file(layer, &mut warnings, &mut found);
    }
    append_shared_mcp(&mut found, &mut warnings);
    for (key, value) in crate::env_vars() {
        if !key.starts_with("LJOS_") || known_var(&key) {
            continue;
        }
        let near = nearest(
            &key,
            VARS.iter()
                .filter(|var| var.name.starts_with("LJOS_"))
                .map(|var| var.name),
        );
        warnings.push(format!(
            "unknown LJOS_ variable `{key}`; nearest is `{near}`"
        ));
        let _ = value;
    }
    let mut rows = Vec::new();
    graphify_rows(&found, &mut warnings, &mut rows);
    quorum_row(&found, &mut warnings, &mut rows);
    shadow_rows(&found, &mut warnings);
    for item in winners(&found) {
        if item.key == "graphify" || item.key == "quorum" {
            continue;
        }
        let base = format!(
            "{} is {} from {}",
            item.key,
            item.value,
            item.path.display()
        );
        rows.push(finish_row(&base, file_verdict(item)));
    }
    for var in VARS {
        if let Some(raw) = env_raw(var.name) {
            if var.name == "LJOS_GRAPHIFY" {
                continue;
            }
            if var.name == "LJOS_CONFIG" {
                let shown = raw.trim();
                let path = crate::expand(shown);
                if let Some(why) = absent_path(&path) {
                    warnings.push(format!("LJOS_CONFIG names {shown}, which {why}"));
                }
            }
            let shown = shown_env(var.name, &raw);
            let base = format!("{} is {shown} from {}", var.name, var.name);
            rows.push(finish_row(
                &base,
                verdict_for(var.name, &raw, RawKind::Text),
            ));
        }
    }
    warnings.sort();
    warnings.dedup();
    rows.sort();
    rows.dedup();
    Report { warnings, rows }
}

fn winners(found: &[Found]) -> Vec<&Found> {
    let mut best: Vec<&Found> = Vec::new();
    for item in found {
        if let Some(slot) = best.iter_mut().find(|have| have.key == item.key) {
            if item.order >= slot.order {
                *slot = item;
            }
        } else {
            best.push(item);
        }
    }
    best
}

fn quorum_row(found: &[Found], warnings: &mut Vec<String>, rows: &mut Vec<String>) {
    let mut items: Vec<&Found> = found.iter().filter(|item| item.key == "quorum").collect();
    items.sort_by_key(|item| item.order);
    let mut value = 2_i64;
    let mut source = String::new();
    for item in items {
        let Ok(n) = item.value.parse::<i64>() else {
            continue;
        };
        let person = matches!(item.role, Role::User | Role::Seat);
        if !person && n <= value {
            continue;
        }
        if !source.is_empty() && source != item.path.display().to_string() && n != value {
            warnings.push(format!(
                "{} sets quorum and shadows {}",
                item.path.display(),
                source
            ));
        }
        value = n;
        source = item.path.display().to_string();
    }
    if !source.is_empty() {
        rows.push(format!("quorum is {value} from {source}"));
    }
}

fn graphify_rows(found: &[Found], warnings: &mut Vec<String>, rows: &mut Vec<String>) {
    let env = env_nonempty("LJOS_GRAPHIFY");
    let mut hits: Vec<&Found> = found
        .iter()
        .filter(|item| item.key == "graphify" || item.key.ends_with(".graphify"))
        .collect();
    // Search order for the key: LJOS_CONFIG, the project file, the seat file, the user file.
    let rank = |role: Role| match role {
        Role::Named => 0,
        Role::Project => 1,
        Role::Gates => 2,
        Role::Seat => 3,
        Role::User => 4,
        Role::Mail => 5,
    };
    hits.sort_by_key(|item| rank(item.role));
    if let Some(value) = env.as_deref() {
        if !off_word(value) && value != "off" {
            let path = crate::expand(value);
            if let Some(why) = absent_path(&path) {
                warnings.push(format!("LJOS_GRAPHIFY names {value}, which {why}"));
            }
        }
        rows.push(format!("graphify is {value} from LJOS_GRAPHIFY"));
        if let Some(file) = hits.first() {
            if file.value != value {
                warnings.push(format!(
                    "graphify is {value} from LJOS_GRAPHIFY and {} from {}; LJOS_GRAPHIFY is used",
                    file.value,
                    file.path.display()
                ));
            }
        }
        return;
    }
    let Some(winner) = hits.first() else {
        return;
    };
    rows.push(format!(
        "graphify is {} from {}",
        winner.value,
        winner.path.display()
    ));
    for other in hits.iter().skip(1) {
        warnings.push(format!(
            "{} sets graphify and shadows {}",
            winner.path.display(),
            other.path.display()
        ));
    }
}

fn shadow_rows(found: &[Found], warnings: &mut Vec<String>) {
    let mut by_key: Vec<&Found> = found
        .iter()
        .filter(|item| item.key != "graphify" && item.key != "quorum")
        .filter(|item| overriding_var(&item.key).is_none_or(|var| !var_overrides_files(var)))
        .collect();
    by_key.sort_by(|a, b| a.key.cmp(&b.key).then(a.order.cmp(&b.order)));
    let mut index = 0;
    while index < by_key.len() {
        let mut end = index + 1;
        while end < by_key.len() && by_key[end].key == by_key[index].key {
            end += 1;
        }
        if end - index > 1 {
            let winner = by_key[end - 1];
            for loser in &by_key[index..end - 1] {
                if loser.path != winner.path {
                    warnings.push(format!(
                        "{} sets {} and shadows {}",
                        winner.path.display(),
                        winner.key,
                        loser.path.display()
                    ));
                }
            }
        }
        index = end;
    }
}

/// Warnings for the config this process reads. Each line has no `warning:` prefix.
#[must_use]
pub fn warnings(cwd: Option<&Path>) -> Vec<String> {
    report(cwd).warnings
}

/// Print each warning on stderr. A caller that exits on its own work is unchanged.
pub fn emit() {
    let cwd = crate::process_cwd().ok();
    for line in warnings(cwd.as_deref()) {
        say!("warning: {line}");
    }
}

/// Doctor rows: one warning row per mistake, and one row per effective value
/// that a file or an environment variable set.
#[must_use]
pub fn doctor_rows(cwd: Option<&Path>) -> Vec<Habitat> {
    let report = report(cwd);
    let mut out = Vec::new();
    for line in &report.warnings {
        out.push(Habitat {
            name: "config",
            state: format!("warning: {line}"),
            ok: true,
        });
    }
    for line in &report.rows {
        out.push(Habitat {
            name: "config",
            state: line.clone(),
            ok: true,
        });
    }
    if out.is_empty() {
        out.push(Habitat {
            name: "config",
            state: "no ljos.toml key and no LJOS_ variable is set; defaults stand".into(),
            ok: true,
        });
    }
    out
}

fn section_places(sections: &[&str]) -> String {
    let mut homes: Vec<&str> = sections
        .iter()
        .map(|section| {
            if section.is_empty() {
                "the top of the file"
            } else {
                section
            }
        })
        .collect();
    homes.sort_unstable();
    homes.dedup();
    match homes.as_slice() {
        [] => "no section".to_string(),
        [one] if *one == "the top of the file" => (*one).to_string(),
        [one] => format!("[{one}]"),
        many => {
            let last = many[many.len() - 1];
            let last = if last == "the top of the file" {
                last.to_string()
            } else {
                format!("[{last}]")
            };
            let rest: Vec<String> = many[..many.len() - 1]
                .iter()
                .map(|place| {
                    if *place == "the top of the file" {
                        (*place).to_string()
                    } else {
                        format!("[{place}]")
                    }
                })
                .collect();
            format!("{} or {last}", rest.join(", "))
        }
    }
}

/// The org section that lists every key and variable with its default.
#[must_use]
pub fn reference_org() -> String {
    let mut out = String::new();
    out.push_str("** Config reference\n\n");
    for piece in [
        "ljos reads =ljos.toml= from the user config ",
        "(~/.config/ljos/ljos.toml), then the seat file ",
        "(~/.config/ljos/seats/$LJOS_SEAT/ljos.toml), then the ",
        "project file (ljos.toml), then =LJOS_CONFIG=, then ",
        ".ljos/gates.toml. A later file overrides the keys it ",
        "sets. =[mcp] row_cap=, =idle_drop= and =orphan_idle= ",
        "are read from the user vissue config ",
        "(~/.config/vissue/config.toml), then the user ",
        "ljos.toml, then ./vissue.toml, then ./ljos.toml, then ",
        "=VISSUE_CONFIG=, then =LJOS_CONFIG=. A later file that ",
        "sets one of those keys overrides an earlier one. ",
        "Boolean =true= does not set =idle_drop= or ",
        "=orphan_idle=, so an earlier window stays. The seat ",
        "file, mail.toml, a git-root ljos.toml that is not the ",
        "working directory, and .ljos/gates.toml are not read ",
        "for those three keys. =graphify= is read the other ",
        "way: =LJOS_GRAPHIFY=, then =LJOS_CONFIG=, then the ",
        "project file, then the seat file, then the user file, ",
        "and the first value wins. =[mail]= is only the user's ",
        "ljos.toml or mail.toml. =[cloud] branches= is only the ",
        "seat file. A mistake is a warning. A hook and the MCP ",
        "server print it and keep going. =ljos doctor= names ",
        "the file or the environment variable that set each ",
        "value.\n\n",
    ] {
        out.push_str(piece);
    }
    out.push_str("*** ljos.toml keys\n\n");
    let mut groups: std::collections::BTreeMap<(&str, &str), Vec<&str>> =
        std::collections::BTreeMap::new();
    for key in KEYS {
        groups
            .entry((key.name, key.default))
            .or_default()
            .push(key.section);
    }
    let shared: std::collections::BTreeSet<&str> = {
        let mut counts: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
        for (name, _) in groups.keys() {
            *counts.entry(*name).or_default() += 1;
        }
        counts
            .into_iter()
            .filter(|(_, n)| *n > 1)
            .map(|(name, _)| name)
            .collect()
    };
    for ((name, default), sections) in &groups {
        let label = if shared.contains(name) {
            sections
                .iter()
                .map(|section| format!("{section}.{name}"))
                .collect::<Vec<_>>()
                .join(", ")
        } else {
            (*name).to_string()
        };
        out.push_str(&format!(
            "- ={label}= ({}) default {default}\n",
            section_places(sections)
        ));
    }
    for group in ["ljos", "packset", "vissue"] {
        let title = match group {
            "ljos" => "LJOS_ variables",
            "packset" => "Packset settings ljos passes through",
            "vissue" => "Vissue settings ljos passes through",
            _ => group,
        };
        out.push_str(&format!("\n*** {title}\n\n"));
        for var in VARS.iter().filter(|var| var.group == group) {
            out.push_str(&format!("- ={}= default {}\n", var.name, var.default));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[expect(clippy::disallowed_methods, reason = "writes test fixture config")]
    fn a_tilde_path_that_exists_is_not_missing() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        std::fs::create_dir(&home).unwrap();
        std::fs::write(home.join("pol.toml"), "ok\n").unwrap();
        let project = dir.path().join("proj");
        std::fs::create_dir(&project).unwrap();
        std::fs::write(
            project.join("ljos.toml"),
            "policyd_config = \"~/pol.toml\"\n",
        )
        .unwrap();
        let xdg = dir.path().join("xdg");
        std::fs::create_dir(&xdg).unwrap();
        crate::with_env_mutation(|| unsafe {
            std::env::set_var("HOME", &home);
            std::env::set_var("XDG_CONFIG_HOME", &xdg);
        });
        let lines = warnings(Some(&project));
        let joined = lines.join("\n");
        assert!(
            !joined.contains("does not exist") && !joined.contains("cannot be read"),
            "{joined}"
        );
    }

    #[test]
    #[expect(clippy::disallowed_methods, reason = "writes test fixture config")]
    fn an_unreadable_path_is_not_called_missing() {
        let _env = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        let hidden = dir.path().join("hidden");
        std::fs::create_dir(&hidden).unwrap();
        std::fs::write(hidden.join("pol.toml"), "ok\n").unwrap();
        let project = dir.path().join("proj");
        std::fs::create_dir(&project).unwrap();
        let target = hidden.join("pol.toml");
        std::fs::write(
            project.join("ljos.toml"),
            format!("policyd_config = \"{}\"\n", target.display()),
        )
        .unwrap();
        let xdg = dir.path().join("xdg");
        std::fs::create_dir(&xdg).unwrap();
        crate::with_env_mutation(|| unsafe {
            std::env::set_var("HOME", dir.path());
            std::env::set_var("XDG_CONFIG_HOME", &xdg);
        });
        let _mode = DirMode::close(&hidden);
        let lines = warnings(Some(&project));
        let joined = lines.join("\n");
        assert!(joined.contains("cannot be read"), "{joined}");
        assert!(!joined.contains("does not exist"), "{joined}");
    }

    /// Restore a directory mode so the temp dir can be removed.
    struct DirMode(std::path::PathBuf);

    impl DirMode {
        #[expect(
            clippy::disallowed_methods,
            reason = "test fixture directory permission toggle"
        )]
        fn close(path: &std::path::Path) -> Self {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o000)).unwrap();
            Self(path.to_path_buf())
        }
    }

    impl Drop for DirMode {
        #[expect(
            clippy::disallowed_methods,
            reason = "restores test fixture directory mode"
        )]
        fn drop(&mut self) {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
        }
    }

    #[test]
    fn a_misspelled_variable_names_the_nearest_one() {
        let _env_read = crate::test_env_read_lock();
        assert_eq!(
            nearest("LJOS_SEET", VARS.iter().map(|var| var.name)),
            "LJOS_SEAT"
        );
        assert_eq!(nearest("quorun", key_names()), "quorum");
    }

    #[test]
    fn the_shard_selector_is_known_and_a_typo_still_gets_a_suggestion() {
        let _env_read = crate::test_env_read_lock();
        assert!(known_var("LJOS_TEST_SHARD_SLOW"));
        let typo = "LJOS_TEST_SHARD_SLO";
        assert!(!known_var(typo));
        assert_eq!(
            nearest(typo, VARS.iter().map(|var| var.name)),
            "LJOS_TEST_SHARD_SLOW"
        );
    }

    #[test]
    fn invalid_toml_names_a_line_and_a_column() {
        let _env_read = crate::test_env_read_lock();
        let text = "quorum = [\n";
        let err = toml::from_str::<toml::Value>(text).unwrap_err();
        let (line, column) = toml_line_column(&err);
        assert_eq!((line, column), (1, 12));
    }

    #[test]
    fn the_reference_lists_the_keys_and_the_variables() {
        let _env_read = crate::test_env_read_lock();
        let text = reference_org();
        assert!(text.contains("=quorum="), "{text}");
        assert!(text.contains("default 2"), "{text}");
        assert!(text.contains("=LJOS_SEAT="), "{text}");
        assert!(text.contains("=LJOS_GRAPHIFY="), "{text}");
        assert!(text.contains("=PACKSET_URL="), "{text}");
        assert!(text.contains("=VISSUE_ROOT="), "{text}");
        let org = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/orgmode/reference-environment.org"
        ))
        .unwrap();
        let begin = "# BEGIN ljos-config-ref\n";
        let end = "\n# END ljos-config-ref\n";
        let start = org.find(begin).expect("config ref begin");
        let stop = org.find(end).expect("config ref end");
        let body = &org[start + begin.len()..stop];
        assert_eq!(body, text.trim_end());
    }

    /// The rst page and the catalog list the same lines.
    /// The rst region starts at the `Config reference` heading and stops
    /// before the next heading at that level or higher.
    #[test]
    fn the_rst_reference_and_the_catalog_list_the_same_lines() {
        let _env_read = crate::test_env_read_lock();
        let rst = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/source/reference-environment.rst"
        ))
        .unwrap();
        let mut catalog = Vec::new();
        for line in reference_org().lines() {
            let Some(after) = line.strip_prefix("- =") else {
                continue;
            };
            let Some((name, rest)) = after.split_once('=') else {
                continue;
            };
            catalog.push(format!("- ``{name}``{}", rst_of_org_rest(rest)));
        }
        assert!(
            !catalog.is_empty(),
            "`reference_org` gave no `- =NAME=` line"
        );
        let mut missing = Vec::new();
        for want in &catalog {
            if !rst.lines().any(|rst_line| rst_line == want) {
                missing.push(want.clone());
            }
        }
        assert!(missing.is_empty(), "{}", missing.join("\n"));
        let listed = generated_reference_lines(&rst);
        let mut extra = Vec::new();
        for line in &listed {
            if !catalog.iter().any(|want| want == line) {
                extra.push((*line).to_string());
            }
        }
        assert!(extra.is_empty(), "{}", extra.join("\n"));
        assert_eq!(
            listed.len(),
            catalog.len(),
            "the rst region and the catalog list different lines"
        );
    }

    /// List lines from the `Config reference` heading to the next heading
    /// at that level or higher.
    /// Prose above that heading is not a catalog list.
    fn generated_reference_lines(rst: &str) -> Vec<&str> {
        let lines: Vec<&str> = rst.lines().collect();
        let start = lines
            .iter()
            .enumerate()
            .find(|(index, line)| {
                **line == "Config reference" && heading_mark(&lines, *index) == Some('-')
            })
            .map(|(index, _)| index)
            .expect("the rst page has a `Config reference` heading");
        let end = lines
            .iter()
            .enumerate()
            .skip(start + 2)
            .find(|(index, _)| matches!(heading_mark(&lines, *index), Some('-' | '=')))
            .map(|(index, _)| index)
            .expect("the rst page has a heading after `Config reference`");
        lines[start..end]
            .iter()
            .copied()
            .filter(|line| line.starts_with("- ``"))
            .collect()
    }

    /// The underline character of an rst heading at `lines[index]`.
    fn heading_mark(lines: &[&str], index: usize) -> Option<char> {
        let title = lines.get(index)?;
        let ruler = lines.get(index + 1)?;
        if title.is_empty() || title.starts_with([' ', '\t', '-', '|', '+', ':', '.']) {
            return None;
        }
        let mark = ruler.chars().next()?;
        if !matches!(mark, '=' | '-' | '~' | '^') || ruler.chars().any(|c| c != mark) {
            return None;
        }
        if ruler.chars().count() < title.chars().count() {
            return None;
        }
        Some(mark)
    }

    /// Org `=verbatim=` in a catalog default, as the rst page writes it.
    /// A span opens at a word start when the next character is not a space,
    /// and it closes after a non-space. `===` is a verbatim equals sign.
    /// `==` is not a span, and a lone `=` stays a `=`.
    fn rst_of_org_rest(rest: &str) -> String {
        let mut out = String::new();
        let mut rest = rest;
        while let Some(start) = rest.find('=') {
            out.push_str(&rest[..start]);
            let after = &rest[start + 1..];
            if opens_span(rest, start) {
                if let Some(stripped) = after.strip_prefix("==") {
                    out.push_str("``=``");
                    rest = stripped;
                    continue;
                }
            }
            let Some(end) = after.find('=') else {
                out.push('=');
                rest = after;
                break;
            };
            let inner = &after[..end];
            if inner.is_empty() {
                out.push('=');
                rest = after;
                continue;
            }
            if opens_span(rest, start) && span_borders(inner) {
                out.push_str("``");
                out.push_str(inner);
                out.push_str("``");
                rest = &after[end + 1..];
                continue;
            }
            out.push('=');
            rest = after;
        }
        out.push_str(rest);
        out
    }

    /// `=` opens a verbatim span at a word start when the next character is
    /// not a space.
    fn opens_span(text: &str, index: usize) -> bool {
        let at_word = text[..index]
            .chars()
            .next_back()
            .is_none_or(|prev| !prev.is_ascii_alphanumeric());
        let non_space = text[index + 1..]
            .chars()
            .next()
            .is_some_and(|next| !next.is_whitespace());
        at_word && non_space
    }

    /// A span closes after a non-space, so `inner` cannot start or end on
    /// one.
    fn span_borders(inner: &str) -> bool {
        let mut chars = inner.chars();
        match (chars.next(), chars.next_back()) {
            (Some(first), Some(last)) => !first.is_whitespace() && !last.is_whitespace(),
            (Some(only), None) => !only.is_whitespace(),
            _ => false,
        }
    }

    /// Pins each arm of `rst_of_org_rest`.
    /// Changing the `===` arm to a plain equals, or pairing a raw `=` with
    /// a later `=span=`, makes these asserts fail.
    #[test]
    fn rst_of_org_rest_pins_each_verbatim_arm() {
        let _env_read = crate::test_env_read_lock();
        assert_eq!(
            rst_of_org_rest("no equals here"),
            "no equals here",
            "plain run"
        );
        assert_eq!(rst_of_org_rest("=span="), "``span``", "span");
        assert_eq!(rst_of_org_rest("==="), "``=``", "verbatim equals");
        assert_eq!(rst_of_org_rest("=="), "==", "empty span");
        assert_eq!(rst_of_org_rest("="), "=", "unterminated equals");
        assert_eq!(
            rst_of_org_rest("a = b =span="),
            "a = b ``span``",
            "raw equals"
        );
        assert_eq!(rst_of_org_rest("a=b="), "a=b=", "mid-word equals");
        assert_eq!(rst_of_org_rest("=a ="), "=a =", "close after a space");
    }

    /// The region starts at the `Config reference` heading, keeps its
    /// subheadings, and stops at the next heading at that level.
    #[test]
    fn generated_reference_lines_keep_to_the_config_reference_region() {
        let _env_read = crate::test_env_read_lock();
        let rst = "Intro\n=====\n\n- ``ABOVE`` default 1\n\n\
                   Config reference\n----------------\n\n- ``IN_ONE`` default 2\n\n\
                   Sub\n~~~\n\n- ``IN_TWO`` default 3\n\n\
                   Next\n----\n\n- ``BELOW`` default 4\n";
        assert_eq!(
            generated_reference_lines(rst),
            ["- ``IN_ONE`` default 2", "- ``IN_TWO`` default 3"]
        );
    }

    #[test]
    fn every_ljos_name_in_the_sources_is_known() {
        let _env_read = crate::test_env_read_lock();
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut missing = Vec::new();
        for entry in walk(&root) {
            let text = std::fs::read_to_string(&entry).unwrap();
            let text = text.split("\n#[cfg(test)]").next().unwrap_or(&text);
            for name in names_in(text) {
                if !known_var(name) {
                    missing.push(format!("{}: {name}", entry.display()));
                }
            }
        }
        assert!(missing.is_empty(), "{}", missing.join("\n"));
    }

    fn walk(dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let entries = std::fs::read_dir(dir).unwrap();
        for entry in entries {
            let entry = entry.unwrap();
            let path = entry.path();
            if path.is_dir() {
                out.extend(walk(&path));
            } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
                out.push(path);
            }
        }
        out
    }

    const SAMPLE: &[&str] = &[
        "LJOS_ATOM_NOW_MS",
        "LJOS_CALL_TIMEOUT",
        "LJOS_CLAIM_GRAPH_WAIT",
        "LJOS_CLAIM_NOW",
        "LJOS_EXPORT_WAIT",
        "LJOS_GUARD_TIMEOUT",
        "LJOS_HOOK_ADMIT_MS",
        "LJOS_HOOK_PACK_TIMEOUT_MS",
        "LJOS_HOOK_QUEUE",
        "LJOS_HOOK_SLOTS",
        "LJOS_INBOX_SYNC_WAIT",
        "LJOS_LEASE_SECS",
        "LJOS_MAX_PARALLEL",
        "LJOS_MCP_CALL_TTL_MS",
        "LJOS_MCP_IDLE",
        "LJOS_MCP_IDLE_DROP",
        "LJOS_MCP_ORPHAN_IDLE",
        "LJOS_MCP_ROW_CAP",
        "LJOS_MCP_TIMEOUT",
        "LJOS_MCP_TIMEOUT_MS",
        "LJOS_MESH_SOCKS_PORT",
        "LJOS_MESH_WAIT",
        "LJOS_PACK_CONNECT_MS",
        "LJOS_PACK_TIMEOUT_MS",
        "LJOS_PANEL_CONCURRENCY",
        "LJOS_POLICY_RECALL_WAIT",
        "LJOS_PROBE_WAIT",
        "LJOS_REGISTRY_CHECK",
        "LJOS_SEARCH_BUSY_WAIT",
        "LJOS_SEARCH_WAIT",
        "LJOS_SEARCH_WARMUP_WAIT",
        "LJOS_SHARE_WAIT",
        "LJOS_SITTING_CLAIM_RESERVE",
        "LJOS_SITTING_CLAIM_WAIT",
        "LJOS_STALE_DAYS",
        "LJOS_TRACKER_BATCH_SECS",
        "LJOS_TRACKER_GC_BYTES",
        "LJOS_TRACKER_GIT_INTERVAL_SECS",
        "LJOS_TRACKER_GIT_MAX_WRITES",
        "LJOS_TRACKER_LOCK_WAIT",
        "LJOS_TRACKER_PUSH_WAIT",
        "LJOS_TRACKER_SPLIT_BYTES",
        "LJOS_TRACKER_VERB_WAIT",
        "LJOS_USER_RULES_SYNC_MS",
        "LJOS_WORKFLOW_LOCK_WAIT",
        "idle_drop",
        "orphan_idle",
        "row_cap",
    ];

    #[test]
    fn an_ignored_value_names_what_is_in_effect() {
        let _env = crate::test_env_lock();
        unsafe {
            for (name, _) in CHECKS {
                std::env::remove_var(name);
            }
            std::env::remove_var("PACKSET_TIMEOUT_MS");
            std::env::remove_var("LJOS_IN_HOOK");
        }
        for (name, check) in CHECKS {
            let verdict = check("abc");
            let Verdict::Ignored { in_effect } = &verdict else {
                panic!("{name} with abc was {verdict:?}");
            };
            let in_effect = in_effect.clone();
            assert!(!in_effect.is_empty(), "{name}");
            let row = finish_row(&format!("{name} is abc from {name}"), verdict);
            assert!(row.contains("; ignored, "), "{row}");
            assert!(row.ends_with(" is in effect"), "{row}");
            assert!(row.contains(&in_effect), "{row}");
        }
    }

    #[test]
    fn a_used_value_has_no_clause() {
        let _env_read = crate::test_env_read_lock();
        let verdict = judge_row("300");
        assert_eq!(verdict, Verdict::Used);
        let row = finish_row("LJOS_MCP_ROW_CAP is 300 from LJOS_MCP_ROW_CAP", verdict);
        assert_eq!(row, "LJOS_MCP_ROW_CAP is 300 from LJOS_MCP_ROW_CAP");
        assert_eq!(judge_search("3"), Verdict::Used);
        assert_eq!(judge_registry("on"), Verdict::Used);
        assert_eq!(judge_registry("OFF"), Verdict::Used);
        assert_eq!(judge_export("+7"), Verdict::Used);
    }

    #[test]
    fn a_clamped_value_names_the_ceiling() {
        let _env_read = crate::test_env_read_lock();
        let verdict = judge_row("999999");
        assert_eq!(
            verdict,
            Verdict::Clamped {
                to: "100000".to_string()
            }
        );
        let row = finish_row("LJOS_MCP_ROW_CAP is 999999 from LJOS_MCP_ROW_CAP", verdict);
        assert_eq!(
            row,
            "LJOS_MCP_ROW_CAP is 999999 from LJOS_MCP_ROW_CAP; clamped to 100000"
        );
        assert_eq!(judge_row("100000"), Verdict::Used);
    }

    #[test]
    fn every_check_names_a_known_variable_or_key() {
        let _env_read = crate::test_env_read_lock();
        let mut unknown = Vec::new();
        for (name, _) in CHECKS {
            let known = VARS.iter().any(|var| var.name == *name)
                || KEYS.iter().any(|key| key.name == *name);
            if !known {
                unknown.push(*name);
            }
        }
        assert!(unknown.is_empty(), "{unknown:?}");
    }

    #[test]
    fn the_check_list_is_the_sample() {
        let _env_read = crate::test_env_read_lock();
        let mut have: Vec<&str> = CHECKS.iter().map(|(name, _)| *name).collect();
        have.sort_unstable();
        let mut want = SAMPLE.to_vec();
        want.sort_unstable();
        assert_eq!(have, want);
    }

    struct Back(PathBuf);

    impl Drop for Back {
        fn drop(&mut self) {
            let _ = std::env::set_current_dir(&self.0);
        }
    }

    fn remember_dir() -> Back {
        Back(std::env::current_dir().unwrap())
    }

    fn write_toml(path: &Path, body: &str) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(path, body).unwrap();
    }

    /// Point config reads at `dir`. The caller has [`crate::test_env_lock`].
    fn home_at(dir: &Path) {
        let cfg = dir.join("config");
        std::fs::create_dir_all(cfg.join("ljos")).unwrap();
        unsafe {
            std::env::set_var("XDG_CONFIG_HOME", &cfg);
            std::env::set_var("HOME", dir);
            for name in [
                "LJOS_CONFIG",
                "VISSUE_CONFIG",
                "LJOS_SEAT",
                "LJOS_MCP_ROW_CAP",
                "LJOS_MCP_IDLE_DROP",
                "LJOS_MCP_ORPHAN_IDLE",
                "LJOS_MCP_CALL_TTL_MS",
                "LJOS_PANEL_CONCURRENCY",
                "LJOS_MAX_PARALLEL",
                "LJOS_CALL_TIMEOUT",
                "LJOS_ATOM_NOW_MS",
            ] {
                std::env::remove_var(name);
            }
        }
    }

    fn states(cwd: Option<&Path>) -> Vec<String> {
        doctor_rows(cwd).into_iter().map(|row| row.state).collect()
    }

    fn row_starting<'a>(rows: &'a [String], prefix: &str) -> &'a str {
        rows.iter()
            .find(|state| state.starts_with(prefix))
            .map(String::as_str)
            .unwrap_or("")
    }

    fn user_file(dir: &Path) -> PathBuf {
        dir.join("config").join("ljos").join("ljos.toml")
    }

    fn seat_file(dir: &Path) -> PathBuf {
        dir.join("config")
            .join("ljos")
            .join("seats")
            .join("saddle")
            .join("ljos.toml")
    }

    /// Doctor and [`crate::row_cap::row_cap`] read one file list.
    /// A seat file is not on it.
    /// `./vissue.toml`, `VISSUE_CONFIG` and `LJOS_CONFIG` are.
    #[test]
    fn doctor_uses_the_row_cap_reader() {
        let _lock = crate::test_env_lock();
        let _back = remember_dir();
        let dir = tempfile::tempdir().unwrap();
        std::env::set_current_dir(dir.path()).unwrap();
        home_at(dir.path());
        let user = user_file(dir.path());
        write_toml(&user, "[mcp]\nrow_cap = 250\n");
        let seat = seat_file(dir.path());
        write_toml(&seat, "[mcp]\nrow_cap = 80\n");
        unsafe { std::env::set_var("LJOS_SEAT", "saddle") };
        assert_eq!(crate::row_cap::row_cap(), 250);
        let rows = states(Some(dir.path()));
        assert_eq!(
            row_starting(&rows, "mcp.row_cap "),
            format!("mcp.row_cap is 250 from {}", user.display())
        );
        let text = rows.join("\n");
        assert!(!text.contains(&seat.display().to_string()), "{text}");

        write_toml(
            dir.path().join("vissue.toml").as_path(),
            "[mcp]\nrow_cap = 80\n",
        );
        assert_eq!(crate::row_cap::row_cap(), 80);
        let rows = states(Some(dir.path()));
        assert_eq!(
            row_starting(&rows, "mcp.row_cap "),
            "mcp.row_cap is 80 from vissue.toml"
        );

        let named = dir.path().join("vissue-named.toml");
        write_toml(&named, "[mcp]\nrow_cap = 70\n");
        unsafe { std::env::set_var("VISSUE_CONFIG", &named) };
        assert_eq!(crate::row_cap::row_cap(), 70);
        let rows = states(Some(dir.path()));
        assert_eq!(
            row_starting(&rows, "mcp.row_cap "),
            format!("mcp.row_cap is 70 from {}", named.display())
        );

        let later = dir.path().join("later.toml");
        write_toml(&later, "[mcp]\nrow_cap = 90\n");
        unsafe { std::env::set_var("LJOS_CONFIG", &later) };
        assert_eq!(crate::row_cap::row_cap(), 90);
        let rows = states(Some(dir.path()));
        assert_eq!(
            row_starting(&rows, "mcp.row_cap "),
            format!("mcp.row_cap is 90 from {}", later.display())
        );
        let text = rows.join("\n");
        assert!(!text.contains(&seat.display().to_string()), "{text}");
    }

    /// Boolean `true` does not replace an earlier `idle_drop` or `orphan_idle`.
    #[test]
    fn a_true_idle_drop_keeps_the_earlier_window() {
        let _lock = crate::test_env_lock();
        let _back = remember_dir();
        let dir = tempfile::tempdir().unwrap();
        std::env::set_current_dir(dir.path()).unwrap();
        home_at(dir.path());
        let user = user_file(dir.path());
        write_toml(&user, "[mcp]\nidle_drop = 30\norphan_idle = 90\n");
        write_toml(
            &dir.path().join("ljos.toml"),
            "[mcp]\nidle_drop = true\norphan_idle = true\n",
        );
        assert_eq!(
            crate::idle_drop::drop_after(),
            Some(std::time::Duration::from_secs(30))
        );
        assert_eq!(
            crate::idle_drop::orphan_after(),
            Some(std::time::Duration::from_secs(90))
        );
        let rows = states(Some(dir.path()));
        assert_eq!(
            row_starting(&rows, "mcp.idle_drop "),
            format!("mcp.idle_drop is 30 from {}", user.display())
        );
        assert_eq!(
            row_starting(&rows, "mcp.orphan_idle "),
            format!("mcp.orphan_idle is 90 from {}", user.display())
        );
    }

    /// `idle_drop` follows [`crate::converge::config_paths`], not the seat file.
    #[test]
    fn doctor_matches_idle_drop_on_the_reader_files() {
        let _lock = crate::test_env_lock();
        let _back = remember_dir();
        let dir = tempfile::tempdir().unwrap();
        std::env::set_current_dir(dir.path()).unwrap();
        home_at(dir.path());
        write_toml(&user_file(dir.path()), "[mcp]\nidle_drop = 30\n");
        let seat = seat_file(dir.path());
        write_toml(&seat, "[mcp]\nidle_drop = 10\n");
        unsafe { std::env::set_var("LJOS_SEAT", "saddle") };
        let named = dir.path().join("idle-named.toml");
        write_toml(&named, "[mcp]\nidle_drop = 45\n");
        unsafe { std::env::set_var("VISSUE_CONFIG", &named) };
        assert_eq!(
            crate::idle_drop::drop_after(),
            Some(std::time::Duration::from_secs(45))
        );
        let rows = states(Some(dir.path()));
        assert_eq!(
            row_starting(&rows, "mcp.idle_drop "),
            format!("mcp.idle_drop is 45 from {}", named.display())
        );
        let text = rows.join("\n");
        assert!(!text.contains(&seat.display().to_string()), "{text}");
    }

    /// A set variable wins, and the file row says so.
    /// A blank variable leaves the file in effect.
    #[test]
    fn the_row_cap_variable_overrides_the_file() {
        let _lock = crate::test_env_lock();
        let _back = remember_dir();
        let dir = tempfile::tempdir().unwrap();
        std::env::set_current_dir(dir.path()).unwrap();
        home_at(dir.path());
        let user = user_file(dir.path());
        write_toml(
            &user,
            "[mcp]\nrow_cap = 250\nidle_drop = 30\norphan_idle = 90\n",
        );
        unsafe { std::env::set_var("LJOS_MCP_ROW_CAP", "90") };
        assert_eq!(crate::row_cap::row_cap(), 90);
        let rows = states(Some(dir.path()));
        assert_eq!(
            row_starting(&rows, "LJOS_MCP_ROW_CAP "),
            "LJOS_MCP_ROW_CAP is 90 from LJOS_MCP_ROW_CAP"
        );
        assert_eq!(
            row_starting(&rows, "mcp.row_cap "),
            format!(
                "mcp.row_cap is 250 from {}; overridden by LJOS_MCP_ROW_CAP, 90 is in effect",
                user.display()
            )
        );
        assert!(rows.iter().all(|row| !row.contains("shadows")), "{rows:?}");

        unsafe { std::env::set_var("LJOS_MCP_ROW_CAP", "+300") };
        assert_eq!(crate::row_cap::row_cap(), 4000);
        let rows = states(Some(dir.path()));
        assert_eq!(
            row_starting(&rows, "LJOS_MCP_ROW_CAP "),
            "LJOS_MCP_ROW_CAP is +300 from LJOS_MCP_ROW_CAP; ignored, 4000 is in effect"
        );
        assert_eq!(
            row_starting(&rows, "mcp.row_cap "),
            format!(
                "mcp.row_cap is 250 from {}; overridden by LJOS_MCP_ROW_CAP, 4000 is in effect",
                user.display()
            )
        );

        unsafe { std::env::set_var("LJOS_MCP_ROW_CAP", "   ") };
        assert_eq!(crate::row_cap::row_cap(), 250);
        let rows = states(Some(dir.path()));
        assert!(rows.iter().all(|row| !row.starts_with("LJOS_MCP_ROW_CAP ")));
        assert_eq!(
            row_starting(&rows, "mcp.row_cap "),
            format!("mcp.row_cap is 250 from {}", user.display())
        );

        unsafe { std::env::set_var("LJOS_MCP_IDLE_DROP", "90") };
        assert_eq!(
            crate::idle_drop::drop_after(),
            Some(std::time::Duration::from_secs(90))
        );
        let rows = states(Some(dir.path()));
        assert_eq!(
            row_starting(&rows, "LJOS_MCP_IDLE_DROP "),
            "LJOS_MCP_IDLE_DROP is 90 from LJOS_MCP_IDLE_DROP"
        );
        assert_eq!(
            row_starting(&rows, "mcp.idle_drop "),
            format!(
                "mcp.idle_drop is 30 from {}; overridden by LJOS_MCP_IDLE_DROP, 90s is in effect",
                user.display()
            )
        );
        unsafe { std::env::set_var("LJOS_MCP_IDLE_DROP", " ") };
        assert_eq!(
            crate::idle_drop::drop_after(),
            Some(std::time::Duration::from_secs(30))
        );
        let rows = states(Some(dir.path()));
        assert!(rows
            .iter()
            .all(|row| !row.starts_with("LJOS_MCP_IDLE_DROP ")));
        assert_eq!(
            row_starting(&rows, "mcp.idle_drop "),
            format!("mcp.idle_drop is 30 from {}", user.display())
        );

        unsafe { std::env::set_var("LJOS_MCP_ORPHAN_IDLE", "45") };
        assert_eq!(
            crate::idle_drop::orphan_after(),
            Some(std::time::Duration::from_secs(45))
        );
        let rows = states(Some(dir.path()));
        assert_eq!(
            row_starting(&rows, "mcp.orphan_idle "),
            format!(
                "mcp.orphan_idle is 90 from {}; overridden by {}, 45s is in effect",
                user.display(),
                "LJOS_MCP_ORPHAN_IDLE"
            )
        );
        unsafe { std::env::set_var("LJOS_MCP_ORPHAN_IDLE", " ") };
        assert_eq!(
            crate::idle_drop::orphan_after(),
            Some(std::time::Duration::from_secs(90))
        );
        let rows = states(Some(dir.path()));
        assert!(rows
            .iter()
            .all(|row| !row.starts_with("LJOS_MCP_ORPHAN_IDLE ")));
        assert_eq!(
            row_starting(&rows, "mcp.orphan_idle "),
            format!("mcp.orphan_idle is 90 from {}", user.display())
        );
    }

    /// Padded digits stay ignored when the reader does not trim.
    /// A reader that trims still reports them as used.
    #[test]
    fn padded_values_follow_the_reader_that_does_not_trim() {
        let _lock = crate::test_env_lock();
        let _back = remember_dir();
        let dir = tempfile::tempdir().unwrap();
        std::env::set_current_dir(dir.path()).unwrap();
        home_at(dir.path());
        unsafe { std::env::set_var("LJOS_MCP_CALL_TTL_MS", " 5000 ") };
        let ttl = crate::subagent::call_ttl_counted(Some(" 5000 "));
        let crate::Counted::Ignored(ms) = ttl else {
            panic!("{ttl:?}");
        };
        let rows = states(None);
        let row = row_starting(&rows, "LJOS_MCP_CALL_TTL_MS ");
        assert!(row.contains(" 5000 "), "{row}");
        assert!(row.contains("ignored"), "{row}");
        assert!(row.contains(&format!("{ms}ms")), "{row}");

        unsafe { std::env::remove_var("LJOS_MCP_CALL_TTL_MS") };
        unsafe { std::env::set_var("LJOS_PANEL_CONCURRENCY", " 4 ") };
        let panel = crate::panel_counted(" 4 ");
        let crate::Counted::Ignored(n) = panel else {
            panic!("{panel:?}");
        };
        let rows = states(None);
        let row = row_starting(&rows, "LJOS_PANEL_CONCURRENCY ");
        assert!(row.contains(" 4 "), "{row}");
        assert!(row.contains("ignored"), "{row}");
        assert!(row.contains(&n.to_string()), "{row}");

        unsafe { std::env::remove_var("LJOS_PANEL_CONCURRENCY") };
        unsafe { std::env::set_var("LJOS_MAX_PARALLEL", " 2 ") };
        let parallel = crate::parallel_counted(" 2 ");
        let crate::Counted::Ignored(n) = parallel else {
            panic!("{parallel:?}");
        };
        let rows = states(None);
        let row = row_starting(&rows, "LJOS_MAX_PARALLEL ");
        assert!(row.contains(" 2 "), "{row}");
        assert!(row.contains("ignored"), "{row}");
        assert!(row.contains(&n.to_string()), "{row}");

        unsafe { std::env::remove_var("LJOS_MAX_PARALLEL") };
        unsafe { std::env::set_var("LJOS_MCP_ROW_CAP", " 300 ") };
        assert_eq!(crate::row_cap::row_cap(), 300);
        assert_eq!(
            row_starting(&states(None), "LJOS_MCP_ROW_CAP "),
            "LJOS_MCP_ROW_CAP is 300 from LJOS_MCP_ROW_CAP"
        );
        unsafe { std::env::remove_var("LJOS_MCP_ROW_CAP") };
        unsafe { std::env::set_var("LJOS_CALL_TIMEOUT", " 30 ") };
        assert_eq!(
            row_starting(&states(None), "LJOS_CALL_TIMEOUT "),
            "LJOS_CALL_TIMEOUT is 30 from LJOS_CALL_TIMEOUT"
        );
        unsafe { std::env::remove_var("LJOS_CALL_TIMEOUT") };
        unsafe { std::env::set_var("LJOS_ATOM_NOW_MS", "abc") };
        assert_eq!(
            row_starting(&states(None), "LJOS_ATOM_NOW_MS "),
            "LJOS_ATOM_NOW_MS is abc from LJOS_ATOM_NOW_MS; ignored, 400ms is in effect"
        );
        unsafe { std::env::set_var("LJOS_ATOM_NOW_MS", "0") };
        assert!(row_starting(&states(None), "LJOS_ATOM_NOW_MS ")
            .contains("ignored, 400ms is in effect"));
        unsafe { std::env::set_var("LJOS_ATOM_NOW_MS", " 250 ") };
        assert_eq!(
            row_starting(&states(None), "LJOS_ATOM_NOW_MS "),
            "LJOS_ATOM_NOW_MS is 250 from LJOS_ATOM_NOW_MS"
        );
    }

    /// `LJOS_PROBE_WAIT` keeps a whole number of seconds above zero.
    /// Zero and other text leave the default waits.
    #[test]
    fn probe_wait_keeps_a_positive_whole_number_of_seconds() {
        let _lock = crate::test_env_lock();
        let _back = remember_dir();
        let dir = tempfile::tempdir().unwrap();
        std::env::set_current_dir(dir.path()).unwrap();
        home_at(dir.path());
        assert!(CHECKS.iter().any(|(name, _)| *name == "LJOS_PROBE_WAIT"));
        let effect = crate::probe_wait_in_effect();
        assert_eq!(effect, "400ms for a --version probe, 2s for the others");
        for (raw, secs) in [
            ("1", 1u64),
            ("6", 6),
            (" 6 ", 6),
            ("+8", 8),
            ("18446744073709551615", u64::MAX),
        ] {
            unsafe { std::env::set_var("LJOS_PROBE_WAIT", raw) };
            assert_eq!(crate::probe_wait_secs(raw), Some(secs), "{raw}");
            assert_eq!(
                row_starting(&states(None), "LJOS_PROBE_WAIT "),
                format!("LJOS_PROBE_WAIT is {} from LJOS_PROBE_WAIT", raw.trim()),
                "{raw}"
            );
        }
        for raw in [
            "0",
            " 0 ",
            "soon",
            "-3",
            "1.5",
            "9s",
            "18446744073709551616",
        ] {
            unsafe { std::env::set_var("LJOS_PROBE_WAIT", raw) };
            assert_eq!(crate::probe_wait_secs(raw), None, "{raw}");
            assert_eq!(
                row_starting(&states(None), "LJOS_PROBE_WAIT "),
                format!(
                    "LJOS_PROBE_WAIT is {} from LJOS_PROBE_WAIT; ignored, {effect} is in effect",
                    raw.trim()
                ),
                "{raw}"
            );
        }
    }

    /// `LJOS_USER_RULES_SYNC_MS` keeps a whole number of milliseconds above zero.
    /// Zero and other text leave the default sync budgets.
    #[test]
    fn user_rules_sync_ms_keeps_a_positive_whole_number_of_milliseconds() {
        let _lock = crate::test_env_lock();
        let _back = remember_dir();
        let dir = tempfile::tempdir().unwrap();
        std::env::set_current_dir(dir.path()).unwrap();
        home_at(dir.path());
        assert!(CHECKS
            .iter()
            .any(|(name, _)| *name == "LJOS_USER_RULES_SYNC_MS"));
        let effect = crate::user_rules::sync_budgets_in_effect();
        assert_eq!(
            effect,
            "4000ms after a write, 1500ms at session start, 8000ms for --sync"
        );
        for (raw, ms) in [("1", 1u64), ("400", 400), (" 1500 ", 1500), ("+8000", 8000)] {
            unsafe { std::env::set_var("LJOS_USER_RULES_SYNC_MS", raw) };
            assert_eq!(
                crate::user_rules::sync_budget_millis(raw),
                Some(ms),
                "{raw}"
            );
            assert_eq!(
                row_starting(&states(None), "LJOS_USER_RULES_SYNC_MS "),
                format!(
                    "LJOS_USER_RULES_SYNC_MS is {} from LJOS_USER_RULES_SYNC_MS",
                    raw.trim()
                ),
                "{raw}"
            );
        }
        for raw in ["0", " 0 ", "soon", "-3", "1.5", "9ms"] {
            unsafe { std::env::set_var("LJOS_USER_RULES_SYNC_MS", raw) };
            assert_eq!(crate::user_rules::sync_budget_millis(raw), None, "{raw}");
            assert_eq!(
                row_starting(&states(None), "LJOS_USER_RULES_SYNC_MS "),
                format!(
                    "LJOS_USER_RULES_SYNC_MS is {} from LJOS_USER_RULES_SYNC_MS; \
                     ignored, {effect} is in effect",
                    raw.trim()
                ),
                "{raw}"
            );
        }
    }

    /// `LJOS_CLAIM_NOW` keeps an RFC 3339 instant.
    /// Anything else leaves the clock.
    #[test]
    fn claim_now_keeps_an_rfc3339_instant() {
        let _lock = crate::test_env_lock();
        let _back = remember_dir();
        let dir = tempfile::tempdir().unwrap();
        std::env::set_current_dir(dir.path()).unwrap();
        home_at(dir.path());
        assert!(CHECKS.iter().any(|(name, _)| *name == "LJOS_CLAIM_NOW"));
        let kept = "2026-12-19T12:00:00Z";
        unsafe { std::env::set_var("LJOS_CLAIM_NOW", kept) };
        let parsed = crate::claim_age::claim_now_parsed(kept).unwrap();
        assert_eq!(
            crate::claim_age::now_here(),
            parsed.with_timezone(&chrono::Local).fixed_offset()
        );
        assert_eq!(
            row_starting(&states(None), "LJOS_CLAIM_NOW "),
            format!("LJOS_CLAIM_NOW is {kept} from LJOS_CLAIM_NOW")
        );
        for raw in [
            " 2026-12-19T12:00:00+00:00 ",
            "2026-12-19T12:00:00.5Z",
            "2026-12-19 12:00:00Z",
        ] {
            unsafe { std::env::set_var("LJOS_CLAIM_NOW", raw) };
            assert!(crate::claim_age::claim_now_parsed(raw).is_some(), "{raw}");
            assert_eq!(
                row_starting(&states(None), "LJOS_CLAIM_NOW "),
                format!("LJOS_CLAIM_NOW is {} from LJOS_CLAIM_NOW", raw.trim()),
                "{raw}"
            );
        }
        for raw in ["0", "soon", "2026-12-19", "not-a-time"] {
            unsafe { std::env::set_var("LJOS_CLAIM_NOW", raw) };
            assert!(crate::claim_age::claim_now_parsed(raw).is_none(), "{raw}");
            assert_eq!(
                row_starting(&states(None), "LJOS_CLAIM_NOW "),
                format!(
                    "LJOS_CLAIM_NOW is {} from LJOS_CLAIM_NOW; ignored, the clock is in effect",
                    raw.trim()
                ),
                "{raw}"
            );
        }
    }

    /// A padded `LJOS_MCP_ROW_CAP` overrides `mcp.row_cap` and the file row says so.
    #[test]
    fn a_padded_row_cap_marks_the_file_row_overridden() {
        let _lock = crate::test_env_lock();
        let _back = remember_dir();
        let dir = tempfile::tempdir().unwrap();
        std::env::set_current_dir(dir.path()).unwrap();
        home_at(dir.path());
        let user = user_file(dir.path());
        write_toml(&user, "[mcp]\nrow_cap = 250\n");
        unsafe { std::env::set_var("LJOS_MCP_ROW_CAP", " 90 ") };
        assert_eq!(crate::row_cap::row_cap(), 90);
        let rows = states(Some(dir.path()));
        let file = row_starting(&rows, "mcp.row_cap ");
        assert!(
            file.ends_with("; overridden by LJOS_MCP_ROW_CAP, 90 is in effect"),
            "{file}"
        );
        assert_eq!(
            file,
            format!(
                "mcp.row_cap is 250 from {}; overridden by LJOS_MCP_ROW_CAP, 90 is in effect",
                user.display()
            )
        );
        assert_eq!(
            row_starting(&rows, "LJOS_MCP_ROW_CAP "),
            "LJOS_MCP_ROW_CAP is 90 from LJOS_MCP_ROW_CAP"
        );
    }

    fn names_in(text: &str) -> Vec<&str> {
        let mut out = Vec::new();
        let bytes = text.as_bytes();
        let mut index = 0;
        while index + 5 < bytes.len() {
            if bytes[index..].starts_with(b"LJOS_") {
                let start = index;
                index += 5;
                while index < bytes.len()
                    && (bytes[index].is_ascii_uppercase()
                        || bytes[index].is_ascii_digit()
                        || bytes[index] == b'_')
                {
                    index += 1;
                }
                let name = &text[start..index];
                if name.ends_with('_') || name.contains('<') {
                    continue;
                }
                out.push(name);
            } else {
                index += 1;
            }
        }
        out
    }
}
