//! Several texts side by side, each under its own scheme.
//!
//! ```text
//! let shelf = Shelf::new([("mine", eng), ("ohb", org), ("lxx", lxx)])?;
//!
//! shelf.at("mine", GEN 31:55)  -> ohb [GEN 32:1]   lxx [GEN 32:1]
//! shelf.at("lxx", EXO 36:30)   -> mine [EXO 39:23] ohb [EXO 39:23]
//! shelf.at("ohb", NUM 25:19)   -> mine []          lxx [NUM 26:1]
//! shelf.at("nope", GEN 1:1)    -> None             no such text on the shelf
//!
//! shelf.verses(GEN)            -> mine [GEN 31:54] ohb [GEN 31:54] lxx [GEN 31:54]
//!                                 mine [GEN 31:55] ohb [GEN 32:1]  lxx [GEN 32:1]
//!                                 mine [GEN 32:1]  ohb [GEN 32:2]  lxx [GEN 32:2]
//! ```
//!
//! A shelf knows schemes, not texts: "has a verse" means the text's scheme
//! numbers it. Which scheme a text follows is the caller's to say: its own
//! metadata, or a person's choice.

use core::fmt;
use std::collections::BTreeMap;

use mise::books::BookKey;

use crate::map::{Verse, book_verses, counterparts, sort_canonical};
use crate::scheme::Scheme;

/// Named texts, each with the scheme it is numbered by.
#[derive(Debug, Clone)]
pub struct Shelf<'a> {
    /// Each text's name, and its scheme's place in `schemes`.
    texts: Vec<(&'a str, usize)>,
    /// Each scheme once, in the order the texts first use it.
    schemes: Vec<&'a Scheme>,
}

/// One passage across a shelf: each text's verses for it, in shelf order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passage<'a> {
    /// A text's name and its verses, whole and in canonical order. Empty
    /// where the text doesn't have the passage.
    pub texts: Vec<(&'a str, Vec<Verse>)>,
}

impl Passage<'_> {
    /// One text's verses. `None` when the passage doesn't list the text.
    pub fn verses(&self, text: &str) -> Option<&[Verse]> {
        self.texts
            .iter()
            .find(|(name, _)| *name == text)
            .map(|(_, verses)| verses.as_slice())
    }
}

/// Why a shelf was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShelfError {
    /// Two texts have this name.
    RepeatedText(String),
    /// Two different schemes have this name. Mapping tells schemes apart by
    /// name, so it would take them for one.
    AmbiguousScheme(String),
}

impl fmt::Display for ShelfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ShelfError::RepeatedText(name) => write!(f, "two texts are named {name:?}"),
            ShelfError::AmbiguousScheme(name) => {
                write!(f, "two different schemes are named {name:?}")
            }
        }
    }
}

impl std::error::Error for ShelfError {}

impl<'a> Shelf<'a> {
    /// A shelf of `(name, scheme)` texts. Several may share a scheme.
    pub fn new(
        texts: impl IntoIterator<Item = (&'a str, &'a Scheme)>,
    ) -> Result<Shelf<'a>, ShelfError> {
        let mut shelf = Shelf {
            texts: Vec::new(),
            schemes: Vec::new(),
        };
        for (name, scheme) in texts {
            if shelf.texts.iter().any(|(seen, _)| *seen == name) {
                return Err(ShelfError::RepeatedText(name.to_owned()));
            }
            let known = shelf.schemes.iter().position(|s| s.name() == scheme.name());
            let at = match known {
                Some(at) if std::ptr::eq(shelf.schemes[at], scheme) => at,
                Some(_) => return Err(ShelfError::AmbiguousScheme(scheme.name().to_owned())),
                None => {
                    shelf.schemes.push(scheme);
                    shelf.schemes.len() - 1
                }
            };
            shelf.texts.push((name, at));
        }
        Ok(shelf)
    }

    /// Where `text`'s verse `v` is in every other text. `None` when no text
    /// has that name. A verse `text` itself doesn't have is nowhere else
    /// either, as with [`map`](crate::map()).
    pub fn at(&self, text: &str, v: Verse) -> Option<Passage<'a>> {
        let (_, from) = self.texts.iter().find(|(name, _)| *name == text)?;
        let from = self.schemes[*from];
        let known = from.has_verse(v);
        let texts = self
            .texts
            .iter()
            .filter(|(name, _)| *name != text)
            .map(|&(name, to)| {
                let there = if known {
                    counterparts(from, self.schemes[to], v)
                } else {
                    Vec::new()
                };
                (name, there)
            })
            .collect();
        Some(Passage { texts })
    }

    /// Every passage with a verse of `book` in any text, each once: what a
    /// reader can step through. A passage is the smallest set of verses that
    /// map only to each other, as in [`pairs`](crate::pairs), so a verse one
    /// text merges and another splits is one row.
    ///
    /// Rows come in the first text's order. A passage the first text lacks
    /// follows the verse before it in the first text that has it. A row can
    /// reach into another book: `lxx`'s EZR holds `org`'s NEH, so those rows
    /// are in both books' lists.
    pub fn verses(&self, book: BookKey) -> Vec<Passage<'a>> {
        // Row 0 is a placeholder before the first; `next` links the rows in
        // reading order and ends at 0.
        let mut rows: Vec<Vec<Vec<Verse>>> = vec![Vec::new()];
        let mut next = vec![0];
        let key = |at: usize, v: &Verse| (at, v.book.as_bytes(), v.chapter, v.verse);
        let mut row_of = BTreeMap::new();
        for (at, scheme) in self.schemes.iter().enumerate() {
            let mut before = 0;
            for v in book_verses(scheme, book) {
                before = match row_of.get(&key(at, &v)) {
                    Some(&row) => row,
                    None => {
                        let row = rows.len();
                        let verses = self.passage(at, v);
                        for (at, verses) in verses.iter().enumerate() {
                            row_of.extend(verses.iter().map(|v| (key(at, v), row)));
                        }
                        rows.push(verses);
                        next.push(next[before]);
                        next[before] = row;
                        row
                    }
                };
            }
        }
        let mut out = Vec::with_capacity(rows.len() - 1);
        let mut row = next[0];
        while row != 0 {
            out.push(Passage {
                texts: self
                    .texts
                    .iter()
                    .map(|&(name, at)| (name, rows[row][at].clone()))
                    .collect(),
            });
            row = next[row];
        }
        out
    }

    /// The passage holding scheme `at`'s verse `v`: every scheme's verses,
    /// followed back and forth until no more turn up.
    fn passage(&self, at: usize, v: Verse) -> Vec<Vec<Verse>> {
        let mut found = vec![Vec::new(); self.schemes.len()];
        found[at].push(v);
        let mut unread = vec![(at, v)];
        while let Some((from, v)) = unread.pop() {
            for (to, scheme) in self.schemes.iter().enumerate() {
                for t in counterparts(self.schemes[from], scheme, v) {
                    if !found[to].contains(&t) {
                        found[to].push(t);
                        unread.push((to, t));
                    }
                }
            }
        }
        for verses in &mut found {
            sort_canonical(verses);
        }
        found
    }
}
