//! `ljos <command> --help` against the command reference.
//!
//! The flag list under `ljos-help-flags` in the command reference is the
//! long flags and aliases help prints. A flag help names that the command
//! does not have fails here, and so does a flag the synopsis names that
//! help does not print.

ljos_test_boot::harness!();

#[path = "common/doc_text.rs"]
mod doc_text;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::process::Command;

fn ljos(args: &[&str]) -> String {
    #[expect(
        clippy::disallowed_methods,
        reason = "starts a program outside git hook code"
    )]
    let out = Command::new(env!("CARGO_BIN_EXE_ljos"))
        .args(args)
        .env("LJOS_OFF", "1")
        .env("LJOS_HOOKD", "off")
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap_or_else(|err| panic!("ljos {}: {err}", args.join(" ")));
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        out.status.success(),
        "ljos {}\n{text}{}",
        args.join(" "),
        String::from_utf8_lossy(&out.stderr)
    );
    text
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Long flags and visible aliases on an option line. `--help` and
/// `--version` are clap's, not the command's.
fn flags_of(help: &str) -> BTreeSet<String> {
    let mut flags = BTreeSet::new();
    let mut options = false;
    for line in help.lines() {
        if line == "Options:" {
            options = true;
            continue;
        }
        if !options {
            continue;
        }
        if !line.is_empty() && !line.starts_with(' ') {
            break;
        }
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        if trimmed.starts_with("[alias") {
            flags.extend(long_names(trimmed));
            continue;
        }
        if indent > 8 || !is_option_line(trimmed) {
            continue;
        }
        for name in long_names(trimmed) {
            if name != "help" && name != "version" {
                flags.insert(name);
            }
        }
    }
    flags
}

fn is_option_line(trimmed: &str) -> bool {
    let rest = match trimmed.strip_prefix('-') {
        Some(rest) => rest,
        None => return false,
    };
    if let Some(rest) = rest.strip_prefix(|c: char| c.is_ascii_alphanumeric()) {
        if let Some(rest) = rest.strip_prefix(", ") {
            return rest.starts_with("--");
        }
    }
    trimmed.starts_with("--")
}

fn long_names(line: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut rest = line;
    while let Some(at) = rest.find("--") {
        let after = &rest[at + 2..];
        let end = after
            .find(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'))
            .unwrap_or(after.len());
        let name = &after[..end];
        if !name.is_empty()
            && !name.ends_with('-')
            && name.chars().next().is_some_and(|c| c.is_ascii_lowercase())
            && !names.iter().any(|have| have == name)
        {
            names.push(name.to_string());
        }
        rest = &after[end..];
    }
    names
}

fn root_names(help: &str) -> Vec<String> {
    help.lines()
        .filter_map(|line| {
            let rest = line.strip_prefix("  ")?;
            if rest.starts_with('-') || rest.starts_with(' ') {
                return None;
            }
            rest.split_whitespace().next().map(str::to_string)
        })
        .collect()
}

fn subcommands(help: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut in_commands = false;
    for line in help.lines() {
        if line == "Commands:" {
            in_commands = true;
            continue;
        }
        if !in_commands {
            continue;
        }
        if line.is_empty() || (!line.starts_with(' ') && line.ends_with(':')) {
            break;
        }
        let Some(rest) = line.strip_prefix("  ") else {
            continue;
        };
        if rest.starts_with(' ') || rest.starts_with('-') {
            continue;
        }
        let Some(name) = rest.split_whitespace().next() else {
            continue;
        };
        if name == "help" {
            continue;
        }
        names.push(name.to_string());
    }
    names
}

fn walk(prefix: &[String], tree: &mut BTreeMap<String, (String, BTreeSet<String>)>) {
    let mut args: Vec<&str> = prefix.iter().map(String::as_str).collect();
    args.push("--help");
    let help = ljos(&args);
    let path = prefix.join(" ");
    let flags = flags_of(&help);
    tree.insert(path, (help, flags));
    for name in subcommands(&tree[prefix.join(" ").as_str()].0) {
        let mut next = prefix.to_vec();
        next.push(name);
        walk(&next, tree);
    }
}

fn index_lines(tree: &BTreeMap<String, (String, BTreeSet<String>)>) -> String {
    let mut out = String::new();
    for (path, (_, flags)) in tree {
        out.push_str(path);
        for flag in flags {
            out.push(' ');
            out.push_str("--");
            out.push_str(flag);
        }
        out.push('\n');
    }
    out
}

fn marked(text: &str, begin: &str, end: &str) -> String {
    let start = text
        .find(begin)
        .unwrap_or_else(|| panic!("missing {begin}"))
        + begin.len();
    let stop = text[start..]
        .find(end)
        .unwrap_or_else(|| panic!("missing {end}"))
        + start;
    text[start..stop]
        .lines()
        .filter(|line| {
            let line = line.trim();
            !line.is_empty() && !line.starts_with('#') && !line.starts_with(".. ")
        })
        .map(|line| line.trim())
        .collect::<Vec<_>>()
        .join("\n")
}

fn write_marked(path: &std::path::Path, begin: &str, end: &str, body: &str) {
    let text = std::fs::read_to_string(path).unwrap();
    let next = splice_marked(&text, begin, end, body);
    #[expect(
        clippy::disallowed_methods,
        reason = "writes a file that is not a git hook"
    )]
    std::fs::write(path, next).unwrap();
}

/// `text` with the lines between `begin` and `end` replaced by `body`.
fn splice_marked(text: &str, begin: &str, end: &str, body: &str) -> String {
    let start = text.find(begin).unwrap() + begin.len();
    let stop = text[start..].find(end).unwrap() + start;
    // docutils needs a blank line between a reStructuredText comment and the
    // text next to it.
    // It warns when the begin marker lacks one.
    // An end marker that lacks one joins the last flag line as page text.
    let rst = begin.starts_with("..");
    let mut next = String::new();
    next.push_str(&text[..start]);
    next.push('\n');
    if rst {
        next.push('\n');
    }
    next.push_str(body);
    if !body.ends_with('\n') {
        next.push('\n');
    }
    if rst {
        next.push('\n');
    }
    next.push_str(&text[stop..]);
    next
}

/// A refresh keeps the Org list as is.
/// It puts a blank line on each side of the reStructuredText flag list.
#[test]
fn a_refresh_keeps_the_rst_markers_off_the_flag_list() {
    let page = "Flags.\n\n.. BEGIN ljos-help-flags\nold\n.. END ljos-help-flags\n\nMore.\n";
    assert_eq!(
        splice_marked(
            page,
            ".. BEGIN ljos-help-flags",
            ".. END ljos-help-flags",
            "ask\nwake --clear",
        ),
        "Flags.\n\n.. BEGIN ljos-help-flags\n\nask\nwake --clear\n\n.. END ljos-help-flags\n\nMore.\n"
    );
    let org = "# BEGIN ljos-help-flags\nold\n# END ljos-help-flags\n";
    assert_eq!(
        splice_marked(
            org,
            "# BEGIN ljos-help-flags",
            "# END ljos-help-flags",
            "ask"
        ),
        "# BEGIN ljos-help-flags\nask\n# END ljos-help-flags\n"
    );
}

fn mentioned_flags(
    help: &str,
    own: &BTreeSet<String>,
    tree: &BTreeMap<String, (String, BTreeSet<String>)>,
) -> BTreeSet<String> {
    let mut allow = own.clone();
    for (path, (_, flags)) in tree {
        let name = path.split(' ').next_back().unwrap_or(path);
        if help.contains(&format!("ljos {path}")) || help.contains(&format!("ljos {name}")) {
            allow.extend(flags.iter().cloned());
        }
    }
    allow
}

/// Flags named in the arguments section are accepted and passed on.
fn passed_through(help: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut args = false;
    for line in help.lines() {
        if line == "Arguments:" {
            args = true;
            continue;
        }
        if args && (line == "Options:" || (!line.is_empty() && !line.starts_with(' '))) {
            break;
        }
        if args {
            names.extend(long_names(line));
        }
    }
    names
}

fn stray_flags(help: &str, allowed: &BTreeSet<String>) -> Vec<String> {
    let mut stray = Vec::new();
    for line in help.lines() {
        // Flags after ` -- ` belong to the command being shown, not to ljos.
        let head = line.split(" -- ").next().unwrap_or(line);
        for name in long_names(head) {
            if name == "help" || name == "version" {
                continue;
            }
            if !allowed.contains(&name) && !stray.contains(&name) {
                stray.push(name);
            }
        }
    }
    stray
}

fn command_paths_in(synopsis: &str, known: &BTreeSet<String>) -> Vec<(String, BTreeSet<String>)> {
    let synopsis = synopsis.replace("\\vert", "|");
    let mut found = Vec::new();
    for segment in synopsis.split(" / ") {
        let mut path = Vec::new();
        let head = segment.split('[').next().unwrap_or(segment);
        for token in head.split_whitespace() {
            if token.starts_with('-') || token.chars().any(|c| c.is_ascii_uppercase()) {
                break;
            }
            if token.chars().next().is_some_and(|c| c.is_ascii_lowercase()) {
                path.push(token.to_string());
                let joined = path.join(" ");
                if !known.contains(&joined) {
                    path.pop();
                    break;
                }
            } else {
                break;
            }
        }
        if path.is_empty() {
            continue;
        }
        let mut flags = BTreeSet::new();
        for name in long_names(segment) {
            flags.insert(name);
        }
        found.push((path.join(" "), flags));
    }
    found
}

/// A synopsis flag may belong to the command or to one of its subcommands.
fn flag_is_on(tree: &BTreeMap<String, (String, BTreeSet<String>)>, path: &str, flag: &str) -> bool {
    if tree
        .get(path)
        .is_some_and(|(_, flags)| flags.contains(flag))
    {
        return true;
    }
    let prefix = format!("{path} ");
    tree.iter()
        .any(|(name, (_, flags))| name.starts_with(&prefix) && flags.contains(flag))
}

fn word_is(text: &str, word: &str) -> bool {
    text.split(|c: char| !c.is_ascii_alphanumeric() && c != '-')
        .any(|token| token == word)
}

fn prose_names(prose: &str, path: &str) -> bool {
    let words: Vec<&str> = path.split(' ').collect();
    prose
        .lines()
        .any(|line| words.iter().all(|word| word_is(line, word)))
}

fn synopses(org: &str) -> Vec<String> {
    org.lines()
        .filter_map(|line| {
            let rest = line.strip_prefix("- =")?;
            Some(rest.split("= ::").next()?.to_string())
        })
        .collect()
}

#[test]
fn help_and_the_reference_list_the_same_flags() {
    let mut tree = BTreeMap::new();
    let root = ljos(&["help", "--all"]);
    for name in root_names(&root) {
        walk(&[name], &mut tree);
    }
    let rendered = index_lines(&tree).trim_end().to_string();
    let root_dir = repo_root();
    let org_path = root_dir.join("docs/orgmode/reference-commands.org");
    let rst_path = root_dir.join("docs/source/reference-commands.rst");
    if std::env::var_os("LJOS_WRITE_HELP_FLAGS").is_some() {
        write_marked(
            &org_path,
            "# BEGIN ljos-help-flags",
            "# END ljos-help-flags",
            &rendered,
        );
        write_marked(
            &rst_path,
            ".. BEGIN ljos-help-flags",
            ".. END ljos-help-flags",
            &rendered,
        );
        return;
    }
    let org = std::fs::read_to_string(&org_path).unwrap();
    let rst = std::fs::read_to_string(&rst_path).unwrap();
    let org_index = marked(&org, "# BEGIN ljos-help-flags", "# END ljos-help-flags");
    let rst_index = marked(&rst, ".. BEGIN ljos-help-flags", ".. END ljos-help-flags");
    for marker in [".. BEGIN ljos-help-flags\n\n", "\n\n.. END ljos-help-flags"] {
        assert!(
            rst.contains(marker),
            "docs/source/reference-commands.rst needs a blank line between {:?} and the flag list",
            marker.trim()
        );
    }
    assert_eq!(
        org_index, rendered,
        "docs/orgmode/reference-commands.org drifted from ljos --help"
    );
    assert_eq!(
        rst_index, rendered,
        "docs/source/reference-commands.rst drifted from ljos --help"
    );

    let known: BTreeSet<String> = tree.keys().cloned().collect();
    let prose = org.split("# BEGIN ljos-help-flags").next().unwrap_or(&org);
    for path in &known {
        assert!(
            prose_names(prose, path),
            "the command reference never names `{path}`"
        );
    }

    for synopsis in synopses(&org) {
        for (path, flags) in command_paths_in(&synopsis, &known) {
            for flag in &flags {
                assert!(
                    flag_is_on(&tree, &path, flag),
                    "`{path}` documents --{flag}, which `ljos {path} --help` does not have\n{synopsis}"
                );
            }
        }
    }

    let all_flags: BTreeSet<String> = tree
        .values()
        .flat_map(|(_, flags)| flags.iter().cloned())
        .collect();
    let mut invented = Vec::new();
    for name in long_names(prose) {
        // `--help` is clap's.
        // `--by` is a flag `ljos claims` passes to `vissue claims`.
        if name == "help" || name == "version" || name == "by" {
            continue;
        }
        if !all_flags.contains(&name) && !invented.contains(&name) {
            invented.push(name);
        }
    }
    assert!(
        invented.is_empty(),
        "the command reference names flags help does not have: {invented:?}"
    );

    for (path, (help, flags)) in &tree {
        let mut allowed = mentioned_flags(help, flags, &tree);
        allowed.extend(passed_through(help));
        for name in subcommands(help) {
            let child = if path.is_empty() {
                name
            } else {
                format!("{path} {name}")
            };
            if let Some((_, child_flags)) = tree.get(&child) {
                allowed.extend(child_flags.iter().cloned());
            }
        }
        let stray = stray_flags(help, &allowed);
        assert!(
            stray.is_empty(),
            "`ljos {path} --help` names flags the command does not have: {stray:?}\n{help}"
        );
    }

    let exits = [
        ("doctor", "Exit 1"),
        ("doctor", "has not been created yet"),
        ("inbox", "exits 75"),
        ("search", "fell back"),
        ("search", "exits 0"),
        ("remember", "exits 0"),
        ("remember", "Turned off on purpose, the command exits 1"),
        ("remember", "An empty text exits 2"),
        ("remember", "A text past 1000 characters exits 2"),
        ("show", "An unknown id exits 1"),
        ("send", "An empty message exits 2"),
        ("reply", "An empty reply exits 2"),
        ("recall", "exits 75 when the line names `packset ensure`"),
        ("recall", "exits 1 when packset is not on PATH"),
        ("memory export", "exits 1"),
        ("memory import", "exits 1"),
        ("memory integrate", "exits 1"),
        ("mesh pull", "exits 1"),
        ("policy", "cloud seat push rule"),
        ("hook", "cloud seat push rule"),
        ("hook", "exits 0"),
        ("consensus", "exits 1"),
        ("consensus", "exits 3"),
        ("hud", "exits 127"),
        ("mesh up", "non-zero"),
        ("record check", "Exits 1"),
    ];
    for (path, needle) in exits {
        let help = &tree[path].0;
        assert!(
            help.contains(needle),
            "`ljos {path} --help` does not say {needle:?}"
        );
        assert!(
            org.contains(needle)
                || org
                    .to_ascii_lowercase()
                    .contains(&needle.to_ascii_lowercase()),
            "the command reference does not say {needle:?} for {path}"
        );
    }
}

fn reference_texts() -> (String, String) {
    let root_dir = repo_root();
    let org =
        std::fs::read_to_string(root_dir.join("docs/orgmode/reference-commands.org")).unwrap();
    let rst = std::fs::read_to_string(root_dir.join("docs/source/reference-commands.rst")).unwrap();
    (org, rst)
}

/// The Org entry line and the RST definition line for one synopsis.
fn reference_entry<'a>(org: &'a str, rst: &'a str, synopsis: &str) -> (&'a str, &'a str) {
    let org_entry = org
        .lines()
        .find(|line| line.starts_with(&format!("- ={synopsis}")))
        .unwrap_or_else(|| panic!("no Org entry for {synopsis}"));
    let mut lines = rst.lines();
    let rst_entry = lines
        .by_ref()
        .find(|line| line.starts_with(&format!("``{synopsis}")))
        .and_then(|_| lines.next())
        .unwrap_or_else(|| panic!("no RST entry for {synopsis}"));
    (org_entry, rst_entry)
}

/// The Org and RST `memory export` entries keep the port,
/// `LJOS_EXPORT_WAIT=0` and limit sentences. The port and
/// `LJOS_EXPORT_WAIT=0` sentences are also in
/// `ljos memory export --help`.
#[test]
fn the_memory_export_entry_keeps_its_merged_sentences() {
    let port = "A pack port refused because another user listens on it counts as a missed probe.";
    let one_pass = "is one pass, a 200 ms status probe, and a listing on the pack's own budget";
    let (org, rst) = reference_texts();
    let (org_entry, rst_entry) = reference_entry(&org, &rst, "memory export --out ");
    for needle in [
        port,
        one_pass,
        "When an earlier command deadline ends sooner than ",
        ", the line names that limit. A whole number of seconds prints as ",
        "for a deadline that has already passed, and any other limit prints as ",
    ] {
        assert!(
            org_entry.contains(needle),
            "Org `memory export` lacks {needle:?}"
        );
        assert!(
            rst_entry.contains(needle),
            "RST `memory export` lacks {needle:?}"
        );
    }
    let help = ljos(&["memory", "export", "--help"]);
    let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
    for needle in [port, one_pass] {
        assert!(
            help.contains(needle),
            "`ljos memory export --help` lacks {needle:?}\n{help}"
        );
    }
}

/// The Org and RST `memory export` entries and `LJOS_EXPORT_WAIT` rows
/// name every value that gives the 10 s default, and say a padded or
/// `+` value is read as that number.
#[test]
fn the_export_wait_default_names_whole_seconds() {
    let default = "10 when unset, not a whole number of seconds, \
                   or above 18446744073709551615";
    let org_plus = "whitespace around the number and one leading =+= \
                    are ignored, so =+7= gives 7 s";
    let rst_plus = "whitespace around the number and one leading ``+`` \
                    are ignored, so ``+7`` gives 7 s";
    let (org, rst) = reference_texts();
    let synopsis = "memory export --out ";
    let (org_entry, rst_entry) = reference_entry(&org, &rst, synopsis);
    let docs = repo_root().join("docs");
    let org_path = docs.join("orgmode/reference-environment.org");
    let rst_path = docs.join("source/reference-environment.rst");
    let env_org = std::fs::read_to_string(org_path).unwrap();
    let env_rst = std::fs::read_to_string(rst_path).unwrap();
    let org_row = env_org
        .lines()
        .find(|line| line.starts_with("| =LJOS_EXPORT_WAIT= |"))
        .expect("Org LJOS_EXPORT_WAIT row");
    let rst_row = env_rst
        .lines()
        .find(|line| line.starts_with("``LJOS_EXPORT_WAIT``"))
        .expect("RST LJOS_EXPORT_WAIT row");
    for (what, text, plus) in [
        ("Org `memory export`", org_entry, org_plus),
        ("RST `memory export`", rst_entry, rst_plus),
        ("Org LJOS_EXPORT_WAIT row", org_row, org_plus),
        ("RST LJOS_EXPORT_WAIT row", rst_row, rst_plus),
    ] {
        assert!(text.contains(default), "{what} lacks {default:?}");
        assert!(text.contains(plus), "{what} lacks {plus:?}");
    }
}

fn howto_texts() -> (String, String) {
    let root_dir = repo_root();
    let org = std::fs::read_to_string(root_dir.join("docs/orgmode/howto-mesh.org")).unwrap();
    let rst = std::fs::read_to_string(root_dir.join("docs/source/howto-mesh.rst")).unwrap();
    (org, rst)
}

/// The two limit sentences of `mesh push`, Org form first and RST second.
const PUSH_LIMIT: [(&str, &str); 2] = [
    (
        "When an earlier command deadline ends sooner than =LJOS_EXPORT_WAIT=, STATE names that limit.",
        "When an earlier command deadline ends sooner than ``LJOS_EXPORT_WAIT``, STATE names that limit.",
    ),
    (
        "A whole number of seconds prints as =in N s=, including =in 0 s= for a deadline that has already passed, and any other limit prints as =in N ms=, rounded up.",
        "A whole number of seconds prints as ``in N s``, including ``in 0 s`` for a deadline that has already passed, and any other limit prints as ``in N ms``, rounded up.",
    ),
];

/// Both `mesh push` entries keep the two limit sentences whole, and so does
/// the mesh how-to, however it is wrapped.
#[test]
fn the_mesh_push_entry_names_the_millisecond_limit() {
    let (org, rst) = reference_texts();
    let (org_entry, rst_entry) = reference_entry(&org, &rst, "mesh push --seat ");
    let (org_howto, rst_howto) = howto_texts();
    for (org_sentence, rst_sentence) in PUSH_LIMIT {
        assert!(
            org_entry.contains(org_sentence),
            "Org `mesh push` lacks {org_sentence:?}"
        );
        assert!(
            rst_entry.contains(rst_sentence),
            "RST `mesh push` lacks {rst_sentence:?}"
        );
        assert!(
            doc_text::has_whole_sentence(&org_howto, org_sentence),
            "Org mesh how-to lacks {org_sentence:?}"
        );
        assert!(
            doc_text::has_whole_sentence(&rst_howto, rst_sentence),
            "RST mesh how-to lacks {rst_sentence:?}"
        );
    }
}

/// The sentence on how the `mesh pull` stop command quotes a seat or a
/// directory, Org form first and RST second.
const PULL_QUOTE: (&str, &str) = (
    "The command in the line puts a seat or directory in single quotes when it is empty, starts with =-=, or has a character other than an ASCII letter, a digit, an equals sign, or one of =_ @ % + : , . / -=.",
    "The command in the line puts a seat or directory in single quotes when it is empty, starts with ``-``, or has a character other than an ASCII letter, a digit, an equals sign, or one of ``_ @ % + : , . / -``.",
);

/// Both `mesh pull` entries and the mesh how-to keep the quote sentence.
#[test]
fn the_mesh_pull_entry_names_the_quoted_stop_command() {
    let (org, rst) = reference_texts();
    let (org_entry, rst_entry) = reference_entry(&org, &rst, "mesh pull --seat ");
    let (org_howto, rst_howto) = howto_texts();
    let (org_sentence, rst_sentence) = PULL_QUOTE;
    assert!(
        org_entry.contains(org_sentence),
        "Org `mesh pull` lacks {org_sentence:?}"
    );
    assert!(
        rst_entry.contains(rst_sentence),
        "RST `mesh pull` lacks {rst_sentence:?}"
    );
    assert!(
        doc_text::has_whole_sentence(&org_howto, org_sentence),
        "Org mesh how-to lacks {org_sentence:?}"
    );
    assert!(
        doc_text::has_whole_sentence(&rst_howto, rst_sentence),
        "RST mesh how-to lacks {rst_sentence:?}"
    );
}

/// The lane-file sentences of the mesh how-to, Org form first and RST
/// second, and the same rule in `docs/mesh.md`.
const PULL_LANES: [(&str, &str, &str); 4] = [
    (
        "Each regular =*.jsonl= file is one lane, and the lane name is the file name with =.jsonl= removed and whitespace at either end trimmed.",
        "Each regular ``*.jsonl`` file is one lane, and the lane name is the file name with ``.jsonl`` removed and whitespace at either end trimmed.",
        "The lane is the file name without `.jsonl`, with whitespace at either end trimmed.",
    ),
    (
        "=pull= skips a name that starts with a dot, and a name that ends in =.seed.jsonl=, a seed already written for a seat.",
        "``pull`` skips a name that starts with a dot, and a name that ends in ``.seed.jsonl``, a seed already written for a seat.",
        "A pull skips a name that starts with a dot or ends in `.seed.jsonl`.",
    ),
    (
        "It reads only regular files and skips a symlink, a directory such as =folder.jsonl=, or any other entry.",
        "It reads only regular files and skips a symlink, a directory such as ``folder.jsonl``, or any other entry.",
        "It reads only regular files and skips a symlink, a directory such as `folder.jsonl`, or any other entry.",
    ),
    (
        "It also skips a name that is not valid UTF-8, and a lane name that is empty, =.= or =..=, or has a slash, a backslash or a control character.",
        "It also skips a name that is not valid UTF-8, and a lane name that is empty, ``.`` or ``..``, or has a slash, a backslash or a control character.",
        "It also skips a name that is not UTF-8, and a lane name that is empty, `.` or `..`, or has a slash, a backslash or a control character.",
    ),
];

/// The mesh how-to and `docs/mesh.md` name the handoff files a pull
/// reads as lanes, each sentence whole however the page is wrapped.
#[test]
fn the_mesh_howto_names_the_lane_files_a_pull_reads() {
    let (org_howto, rst_howto) = howto_texts();
    let md_path = repo_root().join("docs/mesh.md");
    let mesh_md = std::fs::read_to_string(md_path).unwrap();
    for (org, rst, md) in PULL_LANES {
        for (what, text, line) in [
            ("Org mesh how-to", &org_howto, org),
            ("RST mesh how-to", &rst_howto, rst),
            ("docs/mesh.md", &mesh_md, md),
        ] {
            assert!(
                doc_text::has_whole_sentence(text, line),
                "{what} lacks {line:?}"
            );
        }
    }
}
