//! A lexicon's entries for a Strong's number, a lemma, or a word at its verse.
//!
//! ```text
//! entries("G2316") / ("θεός") / ("G23160")   → [LexiconEntry { article: "002321000000000", title: "θεός",
//!                                                senses: [12.1 God, 12.22 god, 12.25 goddess, 12.15 Son of God],
//!                                                here: [] }]
//! entries_for(Word { strong: "G2316", JHN 3:16, … })   → the same entry, here: [2321001001000]
//! entries_for(Word { H4210 מִזְמוֹר, PSA 3:0 })          → here: the sense UBS cites at PSA 3:1
//! ```
//!
//! A Strong's number is looked up without its letter suffix (`H1254a` →
//! `H1254`), as UBS writes them; when it finds nothing, the lemma is tried.
//! UBS numbers verses as the Hebrew Bible does (`org`: a psalm title is verse
//! 1, MAL 3:19); a word's verse is mapped there from its Bible's numbering,
//! `eng` unless `entries_for_in` names another (canon's schemes).
//! `here` lists the senses whose refs hold the word's verse, so one id there
//! is the sense the word has. Entries that use the word at its verse come
//! first, then by article key. Senses come back without their refs (καί has
//! some 9,000); `sense_refs(id)` lists them, in canon order.

use crate::notes::{Sense, Verse};
use crate::read::words::{Word, lemma_key, strong_key};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexiconEntry {
    pub article: String,
    pub title: String,
    /// In the source's order; `refs` empty.
    pub senses: Vec<Sense>,
    /// The senses that cite the verse asked about.
    pub here: Vec<u64>,
}

impl LexiconEntry {
    /// The sense the word has at the verse, when exactly one cites it.
    pub fn sense(&self) -> Option<&Sense> {
        match self.here.as_slice() {
            [id] => self.senses.iter().find(|s| s.id == *id),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Key {
    Strong(String),
    Lemma(String),
}

/// A Strong's number as a lexeme stores it (no suffix), else the lemma.
pub(crate) fn key_of(text: &str) -> Key {
    match strong_key(text) {
        Some(key) => Key::Strong(
            key.trim_end_matches(|c: char| c.is_ascii_alphabetic())
                .to_owned(),
        ),
        None => Key::Lemma(lemma_key(text)),
    }
}

/// Where a word is looked up, in order.
pub(crate) fn keys_for(word: &Word) -> Vec<Key> {
    let mut out = Vec::new();
    if let Some(Key::Strong(key)) = word.strong.as_deref().map(key_of) {
        out.push(Key::Strong(key));
    }
    if let Some(lemma) = &word.lemma {
        out.push(Key::Lemma(lemma_key(lemma)));
    }
    out
}

/// Refs in canon order, once each.
pub(crate) fn in_order(mut refs: Vec<Verse>) -> Vec<Verse> {
    refs.sort_by_key(Verse::rank);
    refs.dedup();
    refs
}

/// Entries in order: those that cite the verse first, then by article key.
pub(crate) fn finish(mut entries: Vec<LexiconEntry>) -> Vec<LexiconEntry> {
    entries.sort_by(|a, b| (a.here.is_empty(), &a.article).cmp(&(b.here.is_empty(), &b.article)));
    entries.dedup_by(|a, b| a.article == b.article);
    entries
}

/// Where a lexicon, which numbers verses as `org` does (UBS: the Hebrew
/// Bible's numbers, a psalm title verse 1), has the word's verse; the word's
/// Bible numbers by `versification`, `eng` when it names none.
pub(crate) fn places_of(word: &Word, versification: Option<&str>) -> Vec<Verse> {
    let at = canon::Verse::new(word.book, word.chapter, word.verse);
    let from = canon::scheme(versification.unwrap_or("eng"));
    let mapped = match (from, canon::scheme("org")) {
        (Some(from), Some(org)) => canon::counterparts(from, org, at),
        _ => Vec::new(),
    };
    if mapped.is_empty() {
        return vec![Verse {
            book: word.book,
            chapter: word.chapter,
            verse: word.verse,
        }];
    }
    mapped
        .into_iter()
        .map(|v| Verse {
            book: v.book,
            chapter: v.chapter,
            verse: v.verse,
        })
        .collect()
}

/// `["a","b"]` for a list column.
#[cfg(feature = "sqlite")]
pub(crate) fn json_strings(items: &[String]) -> String {
    let quoted: Vec<String> = items.iter().map(|s| super::words::quoted(s)).collect();
    format!("[{}]", quoted.join(","))
}

/// A JSON array of strings back; anything else is an empty list.
#[cfg(feature = "sqlite")]
pub(crate) fn strings(json: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = json.trim().chars().peekable();
    if chars.next() != Some('[') {
        return out;
    }
    loop {
        while chars.peek().is_some_and(|c| c.is_whitespace() || *c == ',') {
            chars.next();
        }
        match chars.next() {
            Some('"') => {}
            _ => return out,
        }
        let mut item = String::new();
        let mut pending: Option<u32> = None;
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' => match chars.next() {
                    Some('u') => {
                        let hex: String = chars.by_ref().take(4).collect();
                        let Ok(unit) = u32::from_str_radix(&hex, 16) else {
                            return out;
                        };
                        if (0xD800..0xDC00).contains(&unit) {
                            pending = Some(unit);
                            continue;
                        }
                        let code = match pending.take() {
                            Some(high) => 0x10000 + ((high - 0xD800) << 10) + (unit - 0xDC00),
                            None => unit,
                        };
                        item.extend(char::from_u32(code));
                    }
                    Some('n') => item.push('\n'),
                    Some('t') => item.push('\t'),
                    Some('r') => item.push('\r'),
                    Some('b') => item.push('\u{8}'),
                    Some('f') => item.push('\u{c}'),
                    Some(other) => item.push(other),
                    None => return out,
                },
                c => item.push(c),
            }
        }
        out.push(item);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "sqlite")]
    #[test]
    fn a_list_column_reads_back() {
        let items = vec![
            "God".to_owned(),
            "say \"no\"\\".to_owned(),
            "tab\there".to_owned(),
            "θεός 😀".to_owned(),
        ];
        assert_eq!(strings(&json_strings(&items)), items);
        assert_eq!(strings(r#"["😀", "é"]"#), ["😀", "é"]);
        assert_eq!(strings("[]"), Vec::<String>::new());
    }

    #[test]
    fn a_key_is_a_strongs_number_without_suffix_or_a_lemma() {
        assert_eq!(key_of("H1254a"), Key::Strong("H1254".into()));
        assert_eq!(key_of("G23160"), Key::Strong("G2316".into()));
        assert_eq!(key_of("θεὸς"), key_of("θεός"));
    }
}
