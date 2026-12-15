//! Prose in the docs is wrapped at 72 columns, and a rewrap moves the line
//! breaks.
//! A test that looks for a sentence on a page compares words, so a rewrap
//! cannot break it.
//! A blank line still ends a paragraph.
//! A sentence cut by one is not found.

#![allow(dead_code, reason = "each test file uses only some of these")]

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

/// Whether one paragraph of `text` has `sentence` in it, word for word.
pub fn has_sentence(text: &str, sentence: &str) -> bool {
    let sentence = words(sentence);
    paragraphs(text)
        .iter()
        .any(|paragraph| paragraph.contains(&sentence))
}
