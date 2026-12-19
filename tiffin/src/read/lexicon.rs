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

use crate::notes::{Sense, VerseRef};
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

/// A verse as one integer: the book's number in canon order (GEN 1, MAT 40)
/// × 1,000,000 + chapter × 1,000 + verse. JHN 3:16 → 43003016.
#[cfg(feature = "sqlite")]
pub(crate) fn place(verse: VerseRef) -> i64 {
    (mise::books::canonical_rank(verse.book) as i64 + 1) * 1_000_000
        + i64::from(verse.chapter) * 1_000
        + i64::from(verse.verse)
}

#[cfg(feature = "sqlite")]
pub(crate) fn from_place(place: i64) -> Option<VerseRef> {
    let code = mise::books::BOOK_CODES.get(usize::try_from(place / 1_000_000 - 1).ok()?)?;
    Some(VerseRef {
        book: mise::books::BookKey::new(**code),
        chapter: u16::try_from(place / 1_000 % 1_000).ok()?,
        verse: u16::try_from(place % 1_000).ok()?,
    })
}

/// Refs in canon order, once each.
pub(crate) fn in_order(mut refs: Vec<VerseRef>) -> Vec<VerseRef> {
    refs.sort_by_key(VerseRef::rank);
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
pub(crate) fn places_of(word: &Word, versification: Option<&str>) -> Vec<VerseRef> {
    let at = canon::Verse::new(word.book, word.chapter, word.verse);
    let from = canon::scheme(versification.unwrap_or("eng"));
    let mapped = match (from, canon::scheme("org")) {
        (Some(from), Some(org)) => canon::counterparts(from, org, at),
        _ => Vec::new(),
    };
    if mapped.is_empty() {
        return vec![VerseRef {
            book: word.book,
            chapter: word.chapter,
            verse: word.verse,
        }];
    }
    mapped
        .into_iter()
        .map(|v| VerseRef {
            book: v.book,
            chapter: v.chapter,
            verse: v.verse,
        })
        .collect()
}

/// `["a","b"]` for a list column.
#[cfg(feature = "sqlite")]
pub(crate) fn json_strings(items: &[String]) -> String {
    serde_json::to_string(items).unwrap_or_else(|_| "[]".to_owned())
}

/// A JSON array of strings back; anything else is an empty list.
#[cfg(feature = "sqlite")]
pub(crate) fn strings(json: &str) -> Vec<String> {
    serde_json::from_str(json).unwrap_or_default()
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
        assert!(strings(r#"["\ud83d\u0041"]"#).len() <= 1);
        assert!(strings(r#"["\ud83d"]"#).len() <= 1);
    }

    #[cfg(feature = "sqlite")]
    #[test]
    fn a_place_is_a_verse_and_back_as_the_view_decodes_it() {
        let jhn = VerseRef {
            book: mise::books::BookKey::new(*b"JHN"),
            chapter: 3,
            verse: 16,
        };
        assert_eq!(place(jhn), 43_003_016);
        assert_eq!(from_place(43_003_016), Some(jhn));
        let codes: String = mise::books::BOOK_CODES
            .iter()
            .map(|c| std::str::from_utf8(&c[..]).unwrap())
            .collect();
        assert!(include_str!("../../schema.sql").contains(&format!("substr('{codes}',")));
    }

    #[test]
    fn a_key_is_a_strongs_number_without_suffix_or_a_lemma() {
        assert_eq!(key_of("H1254a"), Key::Strong("H1254".into()));
        assert_eq!(key_of("G23160"), Key::Strong("G2316".into()));
        assert_eq!(key_of("θεὸς"), key_of("θεός"));
    }
}
