//! `validate(pack)`: everything a pack can be checked for without trusting it.

use rustc_hash::FxHashMap;

use mise::books::canonical_rank;
use sha2::{Digest, Sha256};

use recipe::{MaculaId, Recipe, VerseId};

use crate::address::{Address, VerseRef};
use crate::hash::verse_hash;
use crate::read::Index;

/// The word lists a pack was built over, by verse: (source words, target
/// words). Given these, `validate` also checks every verse hash and that
/// every link index is inside its verse.
pub type Texts = FxHashMap<VerseRef, (Vec<String>, Vec<String>)>;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Report {
    pub errors: Vec<String>,
    pub verses: usize,
    pub links: usize,
}

impl Report {
    pub fn ok(&self) -> bool {
        self.errors.is_empty()
    }
}

/// Checks magic and schema, the index checksum, index ranges (in bounds,
/// ordered, tiling the body), the body checksum, every row's encoding; when
/// `texts` is given, hashes and target indices against the texts; and when
/// `sources` are given (the recipe packs, in `org` verses), that every link's
/// source word is a token of its verse ([`Recipe::find`]).
pub fn validate(pack: &[u8], texts: Option<&Texts>, sources: &[Recipe]) -> Report {
    let mut r = Report::default();
    let index = match Index::parse(pack) {
        Ok(i) => i,
        Err(e) => {
            r.errors.push(e.to_string());
            return r;
        }
    };
    let body_end = index.head_len + index.body_len;
    if pack.len() as u64 != body_end {
        r.errors.push(format!(
            "file is {} bytes; header says {body_end}",
            pack.len()
        ));
        return r;
    }
    let body = &pack[index.head_len as usize..];
    if Sha256::digest(body)[..] != index.body_sha {
        r.errors.push("body checksum mismatch".into());
    }
    // Ranges are cumulative by construction, so "ordered and tiling" reduces
    // to: books in canonical order, chapters ascending, and the last end is
    // the body's end.
    let mut at = index.head_len;
    for w in index.books.windows(2) {
        if (canonical_rank(w[0].key), w[0].key.as_bytes())
            >= (canonical_rank(w[1].key), w[1].key.as_bytes())
        {
            r.errors.push(format!(
                "books out of order: {} before {}",
                w[0].key, w[1].key
            ));
        }
    }
    for b in &index.books {
        for w in b.chapters.windows(2) {
            if w[0].number >= w[1].number {
                r.errors.push(format!(
                    "{}: chapter {} before {}",
                    b.key, w[0].number, w[1].number
                ));
            }
        }
        for c in &b.chapters {
            debug_assert_eq!(c.range.start, at);
            at = c.range.end;
        }
    }
    if at != body_end {
        r.errors
            .push(format!("index ranges end at {at}, body at {body_end}"));
        return r;
    }
    for b in &index.books {
        for c in &b.chapters {
            let a = Address {
                book: b.key,
                chapter: Some(c.number),
                verse: None,
                word: None,
            };
            let bytes = &pack[c.range.start as usize..c.range.end as usize];
            let rows = match index.decode(&a, bytes) {
                Ok(rows) => rows,
                Err(e) => {
                    r.errors.push(format!("{} {}: {e}", b.key, c.number));
                    continue;
                }
            };
            for w in rows.windows(2) {
                if w[0].verse.verse >= w[1].verse.verse {
                    r.errors.push(format!(
                        "{}: verse out of order after {}",
                        w[1].verse, w[0].verse
                    ));
                }
            }
            for row in &rows {
                r.verses += 1;
                r.links += row.links.len();
                if row
                    .links
                    .windows(2)
                    .any(|w| w[0].src == w[1].src && w[0].tgt == w[1].tgt)
                {
                    r.errors
                        .push(format!("{}: a link appears twice", row.verse));
                }
                if !sources.is_empty() {
                    check_sources(&mut r, row, sources);
                }
                let Some(texts) = texts else { continue };
                let Some((src, tgt)) = texts.get(&row.verse) else {
                    r.errors
                        .push(format!("{}: no text to check against", row.verse));
                    continue;
                };
                if verse_hash(src) != row.src_hash {
                    r.errors.push(format!(
                        "{}: source hash does not match the text",
                        row.verse
                    ));
                }
                if verse_hash(tgt) != row.tgt_hash {
                    r.errors.push(format!(
                        "{}: target hash does not match the text",
                        row.verse
                    ));
                }
                for l in &row.links {
                    if l.tgt.is_some_and(|t| usize::from(t) >= tgt.len()) {
                        r.errors.push(format!(
                            "{}: link {}-{:?} outside the target's {} words",
                            row.verse,
                            l.src,
                            l.tgt,
                            tgt.len()
                        ));
                    }
                }
            }
        }
    }
    r
}

/// Every link's source word must be a token of its verse in one of `sources`.
fn check_sources(r: &mut Report, row: &crate::pack::Row, sources: &[Recipe]) {
    let Some(verse) = VerseId::parse(&row.verse.to_string()) else {
        r.errors.push(format!(
            "{}: not a verse the source packs address",
            row.verse
        ));
        return;
    };
    let Some(recipe) = sources.iter().find(|s| s.verse(verse).is_some()) else {
        r.errors
            .push(format!("{}: no source pack has this verse", row.verse));
        return;
    };
    for l in &row.links {
        let id = MaculaId {
            word: l.src.word,
            morpheme: l.src.morpheme,
            implied: l.src.implied,
        };
        if recipe.find(verse, id).is_none() {
            r.errors.push(format!(
                "{}: source word {} is not in the verse",
                row.verse, l.src
            ));
        }
    }
}
