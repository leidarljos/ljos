//! Prose in the docs is wrapped at 72 columns, and a rewrap moves the line
//! breaks.
//! A test that looks for a sentence on a page compares words, so a rewrap
//! cannot break it.
//! A blank line still ends a paragraph, so a sentence that a blank line
//! cuts in two is not found.

#![allow(dead_code, reason = "not every test file uses every helper")]

/// `text` with each run of whitespace, line breaks included, as one space.
pub fn words(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The paragraphs of `text`, split at blank lines, each with its words
/// joined by one space.
pub fn paragraphs(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            if !current.is_empty() {
                found.push(current.join(" "));
                current.clear();
            }
        } else {
            current.extend(line.split_whitespace());
        }
    }
    if !current.is_empty() {
        found.push(current.join(" "));
    }
    found
}

/// Whether one paragraph of `text` has the words of `sentence` in it, in
/// order.
/// Like `str::contains`, the match may start or end inside a word.
pub fn has_sentence(text: &str, sentence: &str) -> bool {
    let sentence = words(sentence);
    !sentence.is_empty()
        && paragraphs(text)
            .iter()
            .any(|paragraph| paragraph.contains(&sentence))
}

/// Whether one paragraph of `text` has `sentence` as a whole sentence.
/// The match starts the paragraph or follows a word that ends a sentence.
/// It ends the paragraph, or it ends a sentence and a space follows.
pub fn has_whole_sentence(text: &str, sentence: &str) -> bool {
    let sentence = words(sentence);
    let closed = ends_sentence(&sentence);
    !sentence.is_empty()
        && paragraphs(text).iter().any(|paragraph| {
            paragraph.match_indices(&sentence).any(|(start, _)| {
                let starts = start == 0
                    || paragraph[..start]
                        .strip_suffix(' ')
                        .is_some_and(ends_sentence);
                let rest = &paragraph[start + sentence.len()..];
                starts && (rest.is_empty() || (closed && rest.starts_with(' ')))
            })
        })
}

/// Whether `text` ends with `.`, `!`, `?` or `:`, before any closing
/// markup or quote.
fn ends_sentence(text: &str) -> bool {
    text.trim_end_matches(['=', '`', '*', ')', '"', '\''])
        .ends_with(['.', '!', '?', ':'])
}
