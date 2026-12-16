//! `words/1` against UAX #29, over Unicode 17's `WordBreakTest.txt`.
//!
//! ```text
//! ÷ 0061 × 003A × 0061 ÷     a:a     UAX #29 [a:a]   words/1 [a][a]    Colon
//! ÷ 0300 ÷ 0061 ÷            ◌̀a      UAX #29 [a]     words/1 [◌̀a]      LeadingGlue
//! ```
//!
//! A span counts when it holds a letter or digit, so `for_each_unit`'s numbers
//! are compared too. Each gap between two scalars that one rule joins and the
//! other cuts must fall in a [`Category`]; a gap in none fails. The file holds
//! no hyphen, maqaf or `’`: `sous-chef/core/examples/word_breaks.rs` measures
//! those over the corpora.

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::PathBuf;

use mise::words::{class_of, for_each_unit, is_joiner};

/// Why the two rules differ at a gap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Category {
    // words/1 joins, UAX #29 cuts.
    /// A mark with no letter before it opens the word it stands against.
    LeadingGlue,
    /// A mark, or the word joiner, after a joiner or digit separator confirms it
    /// as a letter would.
    GlueAfterJoiner,
    /// Kana run on into any other letter: `words/1` has no script property.
    Kana,
    // UAX #29 joins, words/1 cuts.
    /// Underscores are punctuation, not word glue.
    Underscore,
    /// A colon between letters is punctuation; UAX #29 joins it for Swedish.
    Colon,
    /// A format character that is no glue closes a word: the Arabic end of ayah
    /// and the Syriac abbreviation mark.
    Format,
    /// A quote after or between Hebrew letters is a quote, not a gershayim.
    HebrewQuote,
    /// A ZWJ joins an emoji sequence, which holds no letter of its own.
    EmojiZwj,
}

/// Lines of the file each category shows in.
const EXPECTED: &[(Category, usize)] = &[
    (Category::LeadingGlue, 322),
    (Category::GlueAfterJoiner, 246),
    (Category::Kana, 37),
    (Category::Underscore, 114),
    (Category::Colon, 17),
    (Category::Format, 3),
    (Category::HebrewQuote, 4),
    (Category::EmojiZwj, 1),
];

fn cases() -> Vec<(String, Vec<usize>)> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../sous-chef/core/testdata/ucd/WordBreakTest.txt");
    let file = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{} must be present: {error}", path.display()));
    file.lines()
        .map(|line| line.split('#').next().unwrap_or("").trim())
        .filter(|body| !body.is_empty())
        .map(|body| {
            let mut text = String::new();
            let mut breaks = Vec::new();
            for token in body.split_whitespace() {
                match token {
                    "÷" => breaks.push(text.len()),
                    "×" => {}
                    hex => text.push(
                        u32::from_str_radix(hex, 16)
                            .ok()
                            .and_then(char::from_u32)
                            .expect("a hex scalar"),
                    ),
                }
            }
            (text, breaks)
        })
        .collect()
}

fn is_core(scalar: char) -> bool {
    class_of(scalar).is_alphabetic() || class_of(scalar).is_decimal_digit()
}

fn joins(spans: &[Range<usize>], at: usize) -> Option<&Range<usize>> {
    spans.iter().find(|span| span.start < at && at < span.end)
}

fn categorize(text: &str, at: usize, ours: Option<&Range<usize>>) -> Option<Category> {
    let is_glue = |scalar: char| class_of(scalar).is_glue();
    let before = text[..at].chars().rev().find(|c| is_core(*c));
    let after = text[at..].chars().find(|c| is_core(*c));
    // What stands between them.
    let between = || {
        let left = text[..at].chars().rev().take_while(|c| !is_core(*c));
        let right = text[at..].chars().take_while(|c| !is_core(*c));
        left.chain(right)
    };
    let has = |scalar: char| between().any(|c| c == scalar);

    if let Some(span) = ours {
        let is_kana = |c: Option<char>| c.is_some_and(|c| ('\u{3031}'..='\u{30FF}').contains(&c));
        if text[span.start..at].chars().all(is_glue) {
            Some(Category::LeadingGlue)
        } else if between().any(|c| is_joiner(c) || c == ',' || c == '.') && between().any(is_glue)
        {
            Some(Category::GlueAfterJoiner)
        } else if is_kana(before) != is_kana(after) {
            Some(Category::Kana)
        } else {
            None
        }
    } else if has('_') {
        Some(Category::Underscore)
    } else if between().any(|c| class_of(c).is_format() && !is_glue(c)) {
        Some(Category::Format)
    } else if has(':') {
        Some(Category::Colon)
    } else if (has('\'') || has('"'))
        && before.is_some_and(is_hebrew) | after.is_some_and(is_hebrew)
    {
        Some(Category::HebrewQuote)
    } else if has('\u{200D}') && between().any(|c| class_of(c).is_complex()) {
        Some(Category::EmojiZwj)
    } else {
        None
    }
}

fn is_hebrew(scalar: char) -> bool {
    ('\u{5D0}'..='\u{5F2}').contains(&scalar)
}

#[test]
fn every_difference_from_uax_29_is_a_named_one() {
    let cases = cases();
    assert_eq!(cases.len(), 1944, "the pristine 17.0.0 file's count");
    let mut seen: BTreeMap<Category, usize> = BTreeMap::new();
    let mut unnamed = Vec::new();
    for (text, breaks) in &cases {
        let uax: Vec<Range<usize>> = breaks
            .windows(2)
            .map(|pair| pair[0]..pair[1])
            .filter(|span| text[span.clone()].contains(is_core))
            .collect();
        let mut ours = Vec::new();
        for_each_unit(text, |from, to, _| {
            let span = from as usize..to as usize;
            if text[span.clone()].contains(is_core) {
                ours.push(span);
            }
        });

        let mut on_line = Vec::new();
        let mut differs = false;
        for (at, _) in text.char_indices().skip(1) {
            let our_span = joins(&ours, at);
            if our_span.is_some() == joins(&uax, at).is_some() {
                continue;
            }
            differs = true;
            match categorize(text, at, our_span) {
                Some(category) => on_line.push(category),
                None => unnamed.push(format!("{} at byte {at}", text.escape_unicode())),
            }
        }
        assert_eq!(ours != uax, differs, "{text:?}");
        on_line.sort();
        on_line.dedup();
        for category in on_line {
            *seen.entry(category).or_default() += 1;
        }
    }
    assert!(
        unnamed.is_empty(),
        "{} unnamed: {unnamed:#?}",
        unnamed.len()
    );
    assert_eq!(seen.into_iter().collect::<Vec<_>>(), EXPECTED);
}
