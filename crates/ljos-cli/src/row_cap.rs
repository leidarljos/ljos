//! How many characters of one search row `ljos-mcp` keeps.
//!
//! `LJOS_MCP_ROW_CAP` wins when it is set and not empty.
//! Otherwise `[mcp] row_cap` is read from [`crate::converge::config_paths`],
//! a later file overriding an earlier one.
//! The default stands when neither names a usable number.

use std::path::{Path, PathBuf};

/// The environment variable that sets the cap.
pub const ENV_NAME: &str = "LJOS_MCP_ROW_CAP";

/// The `[mcp]` key that sets the cap when [`ENV_NAME`] is unset or empty.
pub const KEY_NAME: &str = "row_cap";

/// Catalog text for the variable and the key.
pub const DEFAULT_TEXT: &str =
    "4000, at most 100000; nothing else bounds the characters of a search row";

/// How many characters of one search row `ljos-mcp` keeps when
/// [`ENV_NAME`] is unset or empty and [`KEY_NAME`] names nothing the
/// reader can use.
/// A longer row ends in `...`, and the reading names `ljos search`.
pub const DEFAULT_ROW_CAP: usize = 4_000;

/// The most characters one search row may keep.
/// A larger [`ENV_NAME`] or [`KEY_NAME`] stops here.
pub const MAX_ROW_CAP: usize = 100_000;

/// The cap `raw` names.
///
/// Unset, empty, zero, or anything other than digits `0` through `9`
/// is [`crate::Counted::Ignored`] and the default stands. A leading `+`
/// is not one of those digits, so `+300` stays at the default, and a
/// negative number does too. A number above [`MAX_ROW_CAP`], including
/// one that does not fit in `u64`, is [`crate::Counted::Clamped`].
/// Whitespace around a number is ignored.
#[must_use]
pub(crate) fn counted(raw: Option<&str>) -> crate::Counted {
    let Some(text) = raw.map(str::trim).filter(|text| !text.is_empty()) else {
        return crate::Counted::Ignored(DEFAULT_ROW_CAP as u64);
    };
    if text.starts_with('-') || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return crate::Counted::Ignored(DEFAULT_ROW_CAP as u64);
    }
    match text.parse::<u64>() {
        Ok(0) => crate::Counted::Ignored(DEFAULT_ROW_CAP as u64),
        Ok(n) => {
            let wide = usize::try_from(n).unwrap_or(MAX_ROW_CAP);
            if wide > MAX_ROW_CAP {
                crate::Counted::Clamped(MAX_ROW_CAP as u64)
            } else {
                crate::Counted::Used(wide as u64)
            }
        }
        // A whole number that does not fit is past the ceiling.
        Err(_) => crate::Counted::Clamped(MAX_ROW_CAP as u64),
    }
}

/// The cap `raw` names, in characters.
#[must_use]
pub fn row_cap_from(raw: Option<&str>) -> usize {
    usize::try_from(counted(raw).value()).unwrap_or(MAX_ROW_CAP)
}

/// One `[mcp] row_cap` from the files [`row_cap`] reads.
pub(crate) enum CapFile {
    /// An integer. `raw` is that integer in decimal.
    Set { path: PathBuf, raw: String },
    /// The key is present and is not an integer.
    Bad { path: PathBuf, value: toml::Value },
}

/// `[mcp] row_cap` in each file [`crate::converge::config_paths`] names,
/// in that order.
/// A missing file, a file that does not parse, and a file with no key are
/// left out.
/// Boolean, string, float and table values are [`CapFile::Bad`].
/// Nothing is cached: the next call reads the files again.
#[must_use]
pub(crate) fn cap_files() -> Vec<CapFile> {
    let mut out = Vec::new();
    for path in crate::converge::config_paths(None) {
        if let Some(hit) = cap_in(&path) {
            out.push(hit);
        }
    }
    out
}

fn cap_in(path: &Path) -> Option<CapFile> {
    let text = crate::read_plain_file(path).ok()?;
    let value = toml::from_str::<toml::Value>(&text).ok()?;
    let item = value.get("mcp")?.get(KEY_NAME)?.clone();
    let path = path.to_path_buf();
    Some(match item {
        toml::Value::Integer(n) => CapFile::Set {
            path,
            raw: n.to_string(),
        },
        other => CapFile::Bad { path, value: other },
    })
}

/// The cap for this call.
///
/// [`ENV_NAME`] wins when its value is not empty after trimming.
/// Otherwise each file from [`cap_files`] is read, and a later integer
/// overrides an earlier one.
/// Nothing is cached: a call that reaches the key reads the files again.
#[must_use]
pub fn row_cap() -> usize {
    if let Ok(raw) = std::env::var(ENV_NAME) {
        if !raw.trim().is_empty() {
            return row_cap_from(Some(&raw));
        }
    }
    let mut cap = DEFAULT_ROW_CAP;
    for hit in cap_files() {
        if let CapFile::Set { raw, .. } = hit {
            cap = row_cap_from(Some(&raw));
        }
    }
    cap
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_row_cap_stays_at_four_thousand_unless_it_is_ascii_digits() {
        let _env_read = crate::test_env_read_lock();
        let cases = [
            (None, DEFAULT_ROW_CAP),
            (Some(""), DEFAULT_ROW_CAP),
            (Some("0"), DEFAULT_ROW_CAP),
            (Some("-5"), DEFAULT_ROW_CAP),
            (Some("abc"), DEFAULT_ROW_CAP),
            (Some("12x"), DEFAULT_ROW_CAP),
            (Some("+300"), DEFAULT_ROW_CAP),
            (Some(" 300 "), 300),
            (Some("300"), 300),
            (Some("100000"), 100_000),
            (Some("100001"), 100_000),
            (Some("999999999999999999999"), 100_000),
        ];
        for (raw, want) in cases {
            assert_eq!(row_cap_from(raw), want, "{raw:?}");
        }
    }

    fn write_toml(path: &std::path::Path, body: &str) {
        #[expect(
            clippy::disallowed_methods,
            reason = "writes a file that is not a git hook"
        )]
        std::fs::write(path, body).unwrap();
    }

    /// Point config reads at `dir` and set or clear the variable.
    /// The caller already has [`crate::test_env_lock`].
    fn prepare(dir: &std::path::Path, var: Option<&str>) {
        let cfg = dir.join("config");
        std::fs::create_dir_all(cfg.join("ljos")).unwrap();
        unsafe {
            std::env::set_var("XDG_CONFIG_HOME", &cfg);
            std::env::set_var("HOME", dir);
            std::env::remove_var("LJOS_CONFIG");
            std::env::remove_var("VISSUE_CONFIG");
            std::env::remove_var("LJOS_SEAT");
            match var {
                Some(value) => std::env::set_var(ENV_NAME, value),
                None => std::env::remove_var(ENV_NAME),
            }
        }
    }

    fn user_toml(dir: &std::path::Path) -> std::path::PathBuf {
        dir.join("config").join("ljos").join("ljos.toml")
    }

    #[test]
    fn the_key_sets_the_cap_when_the_variable_is_unset_or_empty() {
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        prepare(dir.path(), None);
        write_toml(&user_toml(dir.path()), "[mcp]\nrow_cap = 250\n");
        assert_eq!(row_cap(), 250);
        unsafe { std::env::set_var(ENV_NAME, "   ") };
        assert_eq!(row_cap(), 250);
        unsafe { std::env::set_var(ENV_NAME, "") };
        assert_eq!(row_cap(), 250);
    }

    #[test]
    fn a_non_empty_variable_beats_the_key_even_when_it_is_not_digits() {
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        prepare(dir.path(), Some("90"));
        write_toml(&user_toml(dir.path()), "[mcp]\nrow_cap = 250\n");
        assert_eq!(row_cap(), 90);
        unsafe { std::env::set_var(ENV_NAME, "+300") };
        assert_eq!(row_cap(), DEFAULT_ROW_CAP);
        unsafe { std::env::set_var(ENV_NAME, "0") };
        assert_eq!(row_cap(), DEFAULT_ROW_CAP);
    }

    #[test]
    fn a_later_file_overrides_an_earlier_row_cap() {
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        prepare(dir.path(), None);
        write_toml(&user_toml(dir.path()), "[mcp]\nrow_cap = 250\n");
        let named = dir.path().join("named.toml");
        write_toml(&named, "[mcp]\nrow_cap = 80\n");
        unsafe { std::env::set_var("LJOS_CONFIG", &named) };
        assert_eq!(row_cap(), 80);
        write_toml(&named, "[mcp]\nrow_cap = 0\n");
        assert_eq!(row_cap(), DEFAULT_ROW_CAP);
        write_toml(&named, "[mcp]\nrow_cap = -1\n");
        assert_eq!(row_cap(), DEFAULT_ROW_CAP);
        write_toml(&named, "[mcp]\nrow_cap = 100001\n");
        assert_eq!(row_cap(), 100_000);
        write_toml(&named, "[mcp]\nrow_cap = \"soon\"\n");
        assert_eq!(row_cap(), 250);
    }

    #[test]
    fn the_key_is_read_again_on_the_next_call() {
        let _lock = crate::test_env_lock();
        let dir = tempfile::tempdir().unwrap();
        prepare(dir.path(), None);
        let path = user_toml(dir.path());
        write_toml(&path, "[mcp]\nrow_cap = 250\n");
        assert_eq!(row_cap(), 250);
        write_toml(&path, "[mcp]\nrow_cap = 80\n");
        assert_eq!(row_cap(), 80);
    }
}
