//! Credentials taken out of a text before it leaves the machine.
//!
//! A prompt can hold a pasted token, and a turn's commands and output can
//! hold a login. No question put to a judge needs either. The name of a
//! credential stays, since a judge may have to read which one was meant.

use crate::public_text::{secret_word, DIGEST_HEX_LENS};

/// What stands in the place of a credential.
const WITHHELD: &str = "[redacted]";

/// How the name of a credential ends, in lower case and without the
/// punctuation in it: `API_KEY`, `x-api-key` and `apiKey` all end in
/// `apikey`.
const NAMES: &[&str] = &[
    "password",
    "passwd",
    "passphrase",
    "secret",
    "token",
    "apikey",
    "accesskey",
    "privatekey",
    "credential",
    "credentials",
    "authorization",
];

/// The word between a header's name and its value.
const SCHEMES: &[&str] = &["bearer", "basic", "token"];

/// What stands around a word and is not part of it.
const WRAPS: [char; 6] = ['"', '\'', '`', '(', ')', ','];

/// What the words so far say about the next one.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Next {
    Plain,
    /// A credential was named, so `=`, `:` or `is` introduces its value.
    Named,
    /// `is` came after the name: its value, or a word about it.
    Told,
    /// It is the value of a credential.
    Value,
    /// It is a login, `name:password`.
    Login,
}

/// `text` without the values of its credentials. The white space stays as
/// it is, since a judge reads the layout of a state too.
pub(super) fn withheld(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut next = Next::Plain;
    for piece in text.split_inclusive(char::is_whitespace) {
        let word = piece.trim_end();
        if !word.is_empty() {
            let (shown, after) = read(word, next);
            out.push_str(&word[..shown]);
            if shown < word.len() {
                out.push_str(WITHHELD);
            }
            next = after;
        }
        out.push_str(&piece[word.len()..]);
    }
    out
}

/// How many bytes of `word` can be shown where `next` says it stands, and
/// what it says about the word after it.
fn read(word: &str, next: Next) -> (usize, Next) {
    let all = word.len();
    let lower = word.to_ascii_lowercase();
    let bare = lower.trim_matches(WRAPS);
    match bare {
        "=" | ":" | ":=" | "=>" if next != Next::Plain => return (all, Next::Value),
        "is" if next != Next::Plain => return (all, Next::Told),
        "bearer" => return (all, Next::Value),
        scheme if next == Next::Value && SCHEMES.contains(&scheme) => return (all, Next::Value),
        "-u" | "--user" => return (all, Next::Login),
        _ => {}
    }
    // `-u` also goes before a remote, whose colon is that of its scheme.
    if next == Next::Login && !word.contains("://") {
        if let Some(colon) = word.find(':') {
            return (colon + 1, Next::Plain);
        }
    }
    let name = bare.trim_end_matches([':', '=']);
    let marked = name.len() < bare.len();
    let named = credential(last_name(name));
    let hidden = match next {
        // One name after another means that the first had no value.
        Next::Value => !(named && marked),
        Next::Told => !ordinary(word),
        _ => false,
    };
    if hidden {
        return (0, Next::Plain);
    }
    if let Some(at) = assigned(&lower) {
        // `Authorization:Bearer` names the scheme, and the value follows.
        return if SCHEMES.contains(&lower[at..].trim_matches(WRAPS)) {
            (all, Next::Value)
        } else {
            (at, Next::Plain)
        };
    }
    if named {
        let value = marked || name.starts_with("--");
        return (all, if value { Next::Value } else { Next::Named });
    }
    let shown = digest(bare) || type_path(bare) || !secret_word(word.trim_end_matches([':', '=']));
    (if shown { all } else { 0 }, Next::Plain)
}

/// Where the value starts in a word such as `token=abc` or
/// `{"password":"abc"}`.
fn assigned(lower: &str) -> Option<usize> {
    lower.match_indices(['=', ':']).find_map(|(at, _)| {
        let (before, value) = (&lower[..at], &lower[at + 1..]);
        let given = value.contains(|c: char| c.is_ascii_alphanumeric());
        let path = before.ends_with(':') || value.starts_with(':');
        let name = last_name(before);
        (given && !path && (credential(name) || name.ends_with("key"))).then_some(at + 1)
    })
}

/// The name that `text` ends with, without the quotes around it.
fn last_name(text: &str) -> &str {
    text.trim_end_matches(WRAPS)
        .rsplit(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-')))
        .next()
        .unwrap_or_default()
}

/// Whether a credential goes by `name`. A `key` alone names the entry of a
/// map as often as a secret.
fn credential(name: &str) -> bool {
    let letters: String = name.chars().filter(char::is_ascii_alphanumeric).collect();
    NAMES.iter().any(|end| letters.ends_with(end))
        || name.ends_with("_key")
        || name.ends_with("-key")
}

/// Whether `word` is one of the language and not a value: `the token is
/// expired` tells something about the token.
fn ordinary(word: &str) -> bool {
    word.trim_end_matches(|c: char| c.is_ascii_punctuation())
        .chars()
        .all(char::is_lowercase)
}

/// Whether `word` names a commit or the contents of a file. A judge has to
/// tell one from another, and such a name opens nothing.
fn digest(word: &str) -> bool {
    let id = word.trim_end_matches(['.', ';', ':']);
    DIGEST_HEX_LENS.contains(&id.len()) && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Whether `word` is a path in a program, as `Token::Eof` is.
fn type_path(word: &str) -> bool {
    word.contains("::") && !word.contains(|c: char| c == '=' || c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_credential_is_withheld_however_it_is_written() {
        let _env_read = crate::test_env_read_lock();
        for (text, shown) in [
            (
                "use password: hunter2 there",
                "use password: [redacted] there",
            ),
            ("password = \"hunter2\"", "password = [redacted]"),
            ("the password is hunter2.", "the password is [redacted]"),
            (
                "{\"apiKey\": \"abc\", \"n\": 1}",
                "{\"apiKey\": [redacted] \"n\": 1}",
            ),
            (
                "{\"user\":\"me\",\"password\":\"abc\"}",
                "{\"user\":\"me\",\"password\":[redacted]",
            ),
            ("tool --token abc run", "tool --token [redacted] run"),
            ("PGPASSWORD=hunter2 psql", "PGPASSWORD=[redacted] psql"),
            ("--password=mysecret x", "--password=[redacted] x"),
            (
                "-H 'Authorization: Bearer abc' url",
                "-H 'Authorization: Bearer [redacted] url",
            ),
            (
                "-H Authorization:Bearer abc",
                "-H Authorization:Bearer [redacted]",
            ),
            ("Bearer abc", "Bearer [redacted]"),
            (
                "curl -u me:abc https://host",
                "curl -u me:[redacted] https://host",
            ),
            ("git clone https://me:abc@host/x", "git clone [redacted]"),
            (
                "get https://host/x?token=abc&n=1",
                "get https://host/x?token=[redacted]",
            ),
            (
                concat!("push with gh", "p_abc now"),
                "push with [redacted] now",
            ),
        ] {
            assert_eq!(withheld(text), shown, "{text}");
        }
    }

    /// What a judge is asked about is told by these words.
    #[test]
    fn what_a_turn_did_stays_readable() {
        let _env_read = crate::test_env_read_lock();
        for text in [
            "test result: FAILED. 12 passed; 1 failed; 0 ignored",
            "Prompt from the person:\n  fix the parser\n\n[0] use bun, never yarn\n",
            "The commit is 6fac806b5ab91106bdbbdf24429a191d5371f349.",
            "cargo test -p thing --lib -- --nocapture",
            "the lock is held by 1234",
            "The token is expired, so ask for a new one.",
            "key: value",
            "match next { Token::Eof => 1 }",
            "git push -u origin topic",
            "git push -u https://host/x.git topic",
        ] {
            assert_eq!(withheld(text), text);
        }
    }
}
