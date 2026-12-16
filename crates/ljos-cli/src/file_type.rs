//! The type a new ticket carries.
//!
//! The tracker's house `#+TAGS:` group names the built-in types, and ljos
//! files a vote as `decision`. A type a ticket on the tracker already
//! carries is known too. `ljos file -t` and the `ljos_file` and
//! `ljos_file_from` tools refuse any other word before anything is written.
//! Case is ignored, and the type is filed in lowercase.

use std::collections::BTreeSet;

/// The built-in types a new ticket takes: the house type group, then
/// `decision`.
#[must_use]
pub fn known() -> Vec<String> {
    let house = vissue_core::org::HOUSE_TAGS_LINES.join("\n");
    let mut types: Vec<String> = vissue_core::org::tag_settings_from_preamble(&house)
        .exclusive
        .into_iter()
        .flatten()
        .collect();
    types.push("decision".to_string());
    types
}

/// A type ljos will not file, and the types it takes instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// The word as it was typed.
    pub kind: String,
    /// The accepted type nearest to it, when one is near.
    pub closest: Option<String>,
    /// Every accepted type: the built-in ones, then the others in use.
    pub types: Vec<String>,
}

impl Refusal {
    /// The typed word, in quotes, when [`crate::public_text::shown_word`] takes
    /// it.
    /// Any other word is `that word`, so a token is never printed back.
    fn named(&self) -> String {
        crate::public_text::shown_word(&self.kind)
            .map_or_else(|| "that word".to_string(), |word| format!("{word:?}"))
    }

    /// The line `ljos file` prints.
    #[must_use]
    pub fn cli_line(&self) -> String {
        let kind = self.named();
        let types = self.listed();
        match &self.closest {
            Some(near) => format!(
                "file: {kind} is not a type, and the closest is {near}, so run `ljos file -t {near} \"TITLE\"`. The types are {types}."
            ),
            None => format!(
                "file: {kind} is not a type, so run `ljos file -t task \"TITLE\"`. The types are {types}."
            ),
        }
    }

    /// The line an MCP tool returns, naming its `issue_kind` field.
    #[must_use]
    pub fn tool_line(&self, tool: &str) -> String {
        let kind = self.named();
        let types = self.listed();
        match &self.closest {
            Some(near) => format!(
                "{tool}: {kind} is not a type, and the closest is {near}, so pass issue_kind {near:?}. The types are {types}."
            ),
            None => format!(
                "{tool}: {kind} is not a type, so pass issue_kind \"task\". The types are {types}."
            ),
        }
    }

    /// The line `ljos file --from` prints for row `row` of its file.
    #[must_use]
    pub fn row_line(&self, row: usize) -> String {
        let kind = self.named();
        let types = self.listed();
        match &self.closest {
            Some(near) => format!(
                "file --from: row {row}: {kind} is not a type, and the closest is {near}. The types are {types}."
            ),
            None => format!(
                "file --from: row {row}: {kind} is not a type. The types are {types}."
            ),
        }
    }

    fn listed(&self) -> String {
        match self.types.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
            Some((last, _)) => last.clone(),
            None => String::new(),
        }
    }
}

/// The spelling `kind` is filed under: its lowercase form, when it names a
/// built-in type or a type a ticket on this tracker already carries, case
/// ignored. The tracker is read only for a word that is not built in, and
/// a tracker that cannot be read adds no types.
///
/// # Errors
///
/// The word is neither a built-in type nor one in use.
pub fn settle(kind: &str) -> Result<String, Refusal> {
    let wanted = kind.trim().to_lowercase();
    if !wanted.is_empty() && known().contains(&wanted) {
        return Ok(wanted);
    }
    judge(kind, &in_use())
}

/// The `TYPE` of every ticket on the tracker this command files in,
/// trimmed and lowercased. That tracker is the one the environment names,
/// else the working directory when it is a tracker with a `vissue.toml`,
/// else the seat's configured root when it is a directory, else vissue's
/// default. `VISSUE_PREFIX` is honoured as vissue honours it.
fn in_use() -> BTreeSet<String> {
    let here = crate::process_cwd().unwrap_or_default();
    let standing = here.join("vissue.toml").is_file() && crate::tracker_place::is_tracker(&here);
    let root = if crate::tracker_place::named_in_env() || standing {
        None
    } else {
        crate::tracker_place::configured().filter(|root| root.is_dir())
    };
    let Ok(layout) = vissue_core::Layout::resolve(root.as_deref(), None) else {
        return BTreeSet::new();
    };
    let Ok(issues) = vissue_core::store::load_all(&layout) else {
        return BTreeSet::new();
    };
    issues
        .iter()
        .filter_map(|(_, heading)| {
            vissue_core::props::get(&heading.properties, vissue_core::props::TYPE)
        })
        .map(|kind| kind.trim().to_lowercase())
        .filter(|kind| !kind.is_empty())
        .collect()
}

/// [`settle`] against the types in use given here.
fn judge(kind: &str, in_use: &BTreeSet<String>) -> Result<String, Refusal> {
    let wanted = kind.trim().to_lowercase();
    let mut types = known();
    let extra: Vec<String> = in_use
        .iter()
        .filter(|name| !types.contains(*name))
        .cloned()
        .collect();
    types.extend(extra);
    if !wanted.is_empty() && types.contains(&wanted) {
        return Ok(wanted);
    }
    let set: BTreeSet<String> = types.iter().cloned().collect();
    let closest = crate::mail::closest_seat(&wanted, &set).map(str::to_string);
    Err(Refusal {
        kind: kind.to_string(),
        closest,
        types,
    })
}

/// Types settled against one read of the tracker. The first word that is
/// not built in reads it, and every later word reuses that read, so
/// `ljos file -t` and the types of its `--from` rows read it once.
#[derive(Debug, Default)]
pub struct Settler {
    in_use: Option<BTreeSet<String>>,
}

impl Settler {
    /// [`settle`], with the tracker read at most once for this settler.
    ///
    /// # Errors
    ///
    /// The word is neither a built-in type nor one in use.
    pub fn settle(&mut self, kind: &str) -> Result<String, Refusal> {
        self.settle_with(kind, in_use)
    }

    fn settle_with(
        &mut self,
        kind: &str,
        read: impl FnOnce() -> BTreeSet<String>,
    ) -> Result<String, Refusal> {
        let wanted = kind.trim().to_lowercase();
        if !wanted.is_empty() && known().contains(&wanted) {
            return Ok(wanted);
        }
        judge(kind, self.in_use.get_or_insert_with(read))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TYPES: &str = "bug, feature, task, chore, plan and decision";

    fn none() -> BTreeSet<String> {
        BTreeSet::new()
    }

    #[test]
    fn the_types_are_the_house_group_and_decision_in_any_case() {
        let _env_read = crate::test_env_read_lock();
        assert_eq!(
            known(),
            ["bug", "feature", "task", "chore", "plan", "decision"]
        );
        for kind in known() {
            assert_eq!(judge(&kind, &none()), Ok(kind.clone()), "{kind}");
            assert_eq!(
                judge(&kind.to_uppercase(), &none()),
                Ok(kind.clone()),
                "{kind}"
            );
        }
        assert_eq!(judge("Bug", &none()), Ok("bug".to_string()));
        assert_eq!(judge(" Task ", &none()), Ok("task".to_string()));
    }

    #[test]
    fn a_type_the_tracker_already_carries_is_known() {
        let _env_read = crate::test_env_read_lock();
        let used = BTreeSet::from(["epic", "docs", "ljos-bug", "bug"].map(String::from));
        assert_eq!(judge("epic", &used), Ok("epic".to_string()));
        assert_eq!(judge("Docs", &used), Ok("docs".to_string()));
        assert_eq!(judge("ljos-bug", &used), Ok("ljos-bug".to_string()));
        assert_eq!(
            judge("nonsense", &used).unwrap_err().cli_line(),
            "file: \"nonsense\" is not a type, so run `ljos file -t task \"TITLE\"`. The types are bug, feature, task, chore, plan, decision, docs, epic and ljos-bug."
        );
    }

    #[test]
    fn an_unknown_type_names_the_types_and_the_closest() {
        let _env_read = crate::test_env_read_lock();
        let refused = |kind: &str| judge(kind, &none()).unwrap_err();
        assert_eq!(
            refused("nonsense").cli_line(),
            format!(
                "file: \"nonsense\" is not a type, so run `ljos file -t task \"TITLE\"`. The types are {TYPES}."
            )
        );
        assert_eq!(
            refused("feat").cli_line(),
            format!(
                "file: \"feat\" is not a type, and the closest is feature, so run `ljos file -t feature \"TITLE\"`. The types are {TYPES}."
            )
        );
        assert_eq!(
            refused("ljos-bug").tool_line("ljos_file"),
            format!(
                "ljos_file: \"ljos-bug\" is not a type, and the closest is bug, so pass issue_kind \"bug\". The types are {TYPES}."
            )
        );
        assert_eq!(
            refused("nonsense").tool_line("ljos_file_from"),
            format!(
                "ljos_file_from: \"nonsense\" is not a type, so pass issue_kind \"task\". The types are {TYPES}."
            )
        );
        assert!(judge("", &none()).is_err());
        assert!(judge("  ", &none()).is_err());
        assert_eq!(
            refused("nonsense").row_line(2),
            format!("file --from: row 2: \"nonsense\" is not a type. The types are {TYPES}.")
        );
        assert_eq!(
            refused("feat").row_line(1),
            format!(
                "file --from: row 1: \"feat\" is not a type, and the closest is feature. The types are {TYPES}."
            )
        );
    }

    /// A word that is not a plain word is never printed back.
    /// Each of the three lines says `that word` in its place.
    #[test]
    fn a_type_that_is_not_a_plain_word_is_not_printed_back() {
        let _env_read = crate::test_env_read_lock();
        for kind in [
            "tok_live_secret",
            "ghp-AbCdEfGhIjKlMnOpQrSt",
            "FeAt",
            "search-search-search-abcd",
        ] {
            let refused = judge(kind, &none()).unwrap_err();
            for (line, start) in [
                (refused.cli_line(), "file: that word is not a type"),
                (
                    refused.tool_line("ljos_file"),
                    "ljos_file: that word is not a type",
                ),
                (
                    refused.row_line(3),
                    "file --from: row 3: that word is not a type",
                ),
            ] {
                assert!(line.starts_with(start), "{kind}: {line}");
                assert!(!line.contains(kind), "{kind}: {line}");
            }
        }
    }

    #[test]
    fn a_settler_reads_the_tracker_once() {
        let _env_read = crate::test_env_read_lock();
        let reads = std::cell::Cell::new(0);
        let read = || {
            reads.set(reads.get() + 1);
            BTreeSet::from(["epic", "docs"].map(String::from))
        };
        let mut types = Settler::default();
        assert_eq!(types.settle_with("Bug", read), Ok("bug".to_string()));
        assert_eq!(reads.get(), 0, "a built-in type read the tracker");
        assert_eq!(types.settle_with("Epic", read), Ok("epic".to_string()));
        assert_eq!(types.settle_with("docs", read), Ok("docs".to_string()));
        assert!(types.settle_with("nonsense", read).is_err());
        assert_eq!(reads.get(), 1, "the tracker was read more than once");
    }
}
