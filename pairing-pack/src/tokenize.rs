//! The splitter the pack's target hashes are computed over: `mise`'s
//! `words/1`, the one rule every kitchen crate splits by, each scalar folded
//! with [`mise::words::fold`]. A pack records [`WORDS_VERSION`], and a
//! reader refuses a tag it doesn't split by: another splitter changes every
//! verse hash.

use crate::{Error, Result};

/// The tag a pack stores for this splitter.
pub const WORDS_VERSION: &str = mise::words::VERSION;

/// One verse's words: where to slice, and the folded forms for hashing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tokens {
    /// Flat pairs `(gap, len)` in UTF-16 code units: `gap` counts from the
    /// end of the previous word (from 0 for the first), `len` is the word.
    pub spans: Vec<u16>,
    /// The folded words, in order; what [`crate::verse_hash`] takes.
    pub words: Vec<String>,
}

/// Byte spans of the words of `text` under [`WORDS_VERSION`].
pub fn word_bytes(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    mise::words::for_each_word(text, |s, e| out.push((s as usize, e as usize)));
    out
}

/// A verse's word spans as UTF-16 `(gap, len)` pairs, and its folded words.
pub fn tokenize(text: &str) -> Result<Tokens> {
    let bytes = word_bytes(text);
    let mut cursor = mise::utf16::Cursor::new(text.as_bytes());
    let mut spans = Vec::with_capacity(bytes.len() * 2);
    let mut words = Vec::with_capacity(bytes.len());
    let mut prev = 0u32;
    for &(s, e) in &bytes {
        let s16 = cursor.to_utf16(s as u32);
        let e16 = cursor.to_utf16(e as u32);
        let gap = u16::try_from(s16 - prev).map_err(|_| Error::TooLong)?;
        let len = u16::try_from(e16 - s16).map_err(|_| Error::TooLong)?;
        spans.extend([gap, len]);
        words.push(text[s..e].chars().map(mise::words::fold).collect());
        prev = e16;
    }
    Ok(Tokens { spans, words })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a page does with the spans: `text.slice()` in UTF-16 units.
    fn slices(text: &str, spans: &[u16]) -> Vec<String> {
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut at = 0usize;
        spans
            .chunks(2)
            .map(|p| {
                at += p[0] as usize;
                let w = String::from_utf16(&units[at..at + p[1] as usize]).unwrap();
                at += p[1] as usize;
                w
            })
            .collect()
    }

    #[test]
    fn follows_words_1() {
        // numbers hold no letter, so they are no word under words/1
        let t = "God's chosen people, \"yes\" — 1:1.";
        let k = tokenize(t).unwrap();
        assert_eq!(k.words, ["god's", "chosen", "people", "yes"]);
        assert_eq!(slices(t, &k.spans), ["God's", "chosen", "people", "yes"]);
    }

    #[test]
    fn spans_count_utf16_not_bytes() {
        // Greek is two bytes a letter in UTF-8, one unit in UTF-16; 𝔄 is a surrogate pair.
        let t = "Βίβλος γενέσεως 𝔄bc Ἰησοῦ";
        let k = tokenize(t).unwrap();
        assert_eq!(k.spans, [0, 6, 1, 8, 1, 4, 1, 5]);
        assert_eq!(slices(t, &k.spans), ["Βίβλος", "γενέσεως", "𝔄bc", "Ἰησοῦ"]);
    }

    #[test]
    fn hyphens_join_under_words_1() {
        assert_eq!(
            tokenize("mwana-wa ng'ombe").unwrap().words,
            ["mwana-wa", "ng'ombe"]
        );
    }
}
