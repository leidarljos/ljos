//! The words of a `git` command before its subcommand.
//!
//! `git -C repo -c user.name=Ada commit` runs `commit`. A reader that does
//! not know that `-c` takes the next word takes `user.name=Ada` for the
//! subcommand.

use std::path::PathBuf;

/// The options git reads the next word for. The long ones also come as
/// `--NAME=VALUE`, one word.
const VALUED: [&str; 8] = [
    "-C",
    "-c",
    "--attr-source",
    "--config-env",
    "--git-dir",
    "--namespace",
    "--shallow-file",
    "--work-tree",
];

/// The options that are a subcommand to git: `git --help push` runs `help`.
const COMMANDS: [&str; 4] = ["-h", "--help", "-v", "--version"];

/// One option of git's own. `value` is the next word, or what follows `=`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GitOption<'a> {
    pub(crate) name: &'a str,
    pub(crate) value: Option<&'a str>,
}

/// The options before the subcommand, from [`options`].
pub(crate) struct Options<'a, S> {
    args: &'a [S],
    at: usize,
}

impl<'a, S: AsRef<str>> Options<'a, S> {
    /// The words from the subcommand on. Empty when the line names none.
    pub(crate) fn rest(mut self) -> &'a [S] {
        self.by_ref().for_each(drop);
        &self.args[self.at..]
    }
}

impl<'a, S: AsRef<str>> Iterator for Options<'a, S> {
    type Item = GitOption<'a>;

    fn next(&mut self) -> Option<GitOption<'a>> {
        let args = self.args;
        let word = args.get(self.at)?.as_ref();
        if !word.starts_with('-') || COMMANDS.contains(&word) {
            return None;
        }
        self.at += 1;
        if VALUED.contains(&word) {
            let value = args.get(self.at).map(AsRef::as_ref);
            self.at += usize::from(value.is_some());
            return Some(GitOption { name: word, value });
        }
        let (name, value) = word
            .split_once('=')
            .map_or((word, None), |(name, value)| (name, Some(value)));
        Some(GitOption { name, value })
    }
}

/// git's own options in `args`, the words after `git`.
pub(crate) fn options<S: AsRef<str>>(args: &[S]) -> Options<'_, S> {
    Options { args, at: 0 }
}

/// `args`, the words after `git`, from the subcommand on.
pub(crate) fn from_subcommand<S: AsRef<str>>(args: &[S]) -> &[S] {
    options(args).rest()
}

/// The directory the `-C` options of `args` name. Each is read from the one
/// before it.
pub(crate) fn directory<S: AsRef<str>>(args: &[S]) -> Option<PathBuf> {
    options(args)
        .filter(|option| option.name == "-C")
        .filter_map(|option| option.value)
        .fold(None, |dir: Option<PathBuf>, next| {
            Some(dir.unwrap_or_default().join(next))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    type Read<'a> = (Vec<(&'a str, Option<&'a str>)>, &'a [&'a str]);

    /// The options of `args`, and the words from the subcommand on.
    fn read<'a>(args: &'a [&'a str]) -> Read<'a> {
        let mut options = options(args);
        let seen = options
            .by_ref()
            .map(|option| (option.name, option.value))
            .collect();
        (seen, options.rest())
    }

    #[test]
    fn an_option_with_a_value_is_not_the_subcommand() {
        let _env_read = crate::test_env_read_lock();
        let (seen, rest) = read(&[
            "-C",
            "repo",
            "-c",
            "gc.auto=0",
            "--no-pager",
            "commit",
            "-m",
        ]);
        assert_eq!(
            seen,
            [
                ("-C", Some("repo")),
                ("-c", Some("gc.auto=0")),
                ("--no-pager", None),
            ]
        );
        assert_eq!(rest, ["commit", "-m"]);
        let (seen, rest) = read(&["--git-dir=a.git", "--work-tree", "tree", "push"]);
        assert_eq!(
            seen,
            [("--git-dir", Some("a.git")), ("--work-tree", Some("tree"))]
        );
        assert_eq!(rest, ["push"]);
        for valued in VALUED {
            let args = [valued, "value", "status"];
            assert_eq!(from_subcommand(&args), ["status"], "{valued}");
        }
    }

    #[test]
    fn a_line_without_a_subcommand_reads_to_its_end() {
        let _env_read = crate::test_env_read_lock();
        assert_eq!(read(&[]), (vec![], [].as_slice()));
        let (seen, rest) = read(&["--bare", "-C"]);
        assert_eq!(seen, [("--bare", None), ("-C", None)]);
        assert!(rest.is_empty());
        let (seen, rest) = read(&["--help", "push"]);
        assert!(seen.is_empty());
        assert_eq!(rest, ["--help", "push"]);
    }

    #[test]
    fn each_directory_is_read_from_the_one_before() {
        let _env_read = crate::test_env_read_lock();
        let at = |args: &[&str]| directory(args);
        assert_eq!(at(&["status"]), None);
        assert_eq!(at(&["-C", "a", "-C", "b", "push"]), Some("a/b".into()));
        assert_eq!(at(&["-C", "a", "-C", "/b", "push"]), Some("/b".into()));
        assert_eq!(at(&["commit", "-C", "HEAD"]), None);
    }
}
