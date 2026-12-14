//! ```text
//! $========== PERSON(s)
//! Noah@Gen.5.29-2Pe=H5146 …                             → Entity { ustrong: "H5146", name: "Noah" }
//! – Named  Noah@Gen.5.29-2Pe  H5146«H5146=נֹחַ  Noah  Gen.5.29; Gen.5.32a; Gen.5.32b
//!                                                       → (GEN 5:29, "H5146") Any, (GEN 5:32, "H5146") 1st and 2nd
//! – Greek  Noah@Gen.5.29-2Pe  G3575«G3575=Νῶε  Noah  Luk.3.36
//! – Total  …                                            (skipped)
//! ```
//!
//! References are English versification and land in `org` through canon.

use std::collections::BTreeMap;

use canon::BookKey;
use canon::{Mapped, Verse, map, scheme};
use recipe::VerseId;

use crate::tsv::strong_key;

pub struct Entity {
    pub ustrong: String,
    pub name: String,
    pub dstrongs: Vec<String>,
}

/// `None` is a reference with no letter: any occurrence in the verse.
pub type Ordinal = Option<u8>;

#[derive(Default)]
pub struct Tipnr {
    pub entities: Vec<Entity>,
    pub refs: BTreeMap<(VerseId, String), Vec<(Ordinal, u16)>>,
    pub references: usize,
    pub unmapped: Vec<String>,
}

pub fn read(text: &str) -> Result<Tipnr, String> {
    let (eng, org) = (
        scheme("eng").ok_or("no eng")?,
        scheme("org").ok_or("no org")?,
    );
    let mut out = Tipnr::default();
    let mut open = false;
    let mut in_section = false;
    for line in text.lines() {
        if line.starts_with('$') {
            in_section = true;
            open = false;
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        if in_section
            && !open
            && let Some((name, ustrong)) = head(fields[0])
        {
            out.entities.push(Entity {
                ustrong: ustrong.to_owned(),
                name: name.to_owned(),
                dstrongs: Vec::new(),
            });
            open = true;
            continue;
        }
        if !open || !line.starts_with('–') || line.starts_with("– Total") || fields.len() < 5 {
            continue;
        }
        let Some((dstrong, rest)) = fields[2].split_once('«') else {
            continue;
        };
        let estrong = rest.split('=').next().unwrap_or("");
        let Some(prefix) = estrong.chars().next().filter(|c| matches!(c, 'H' | 'G')) else {
            continue;
        };
        let key = strong_key(prefix, &estrong[1..]);
        let id = u16::try_from(out.entities.len() - 1).map_err(|_| "over 65,535 entities")?;
        let entity = out.entities.last_mut().expect("open");
        if !entity.dstrongs.iter().any(|d| d == dstrong) {
            entity.dstrongs.push(dstrong.to_owned());
        }
        for (english, ordinal) in references(fields[4]) {
            out.references += 1;
            // A letter counts occurrences in the English verse, so it survives only a one-to-one move.
            let (targets, ordinal): (Vec<Verse>, Ordinal) = match map(eng, org, english) {
                Mapped::Same => (vec![english], ordinal),
                Mapped::Moved(v) if v.part.is_none() => (vec![v], ordinal),
                Mapped::Moved(v) | Mapped::Merged(v) => (vec![v.whole()], None),
                Mapped::Split(vs) => (vs.into_iter().map(Verse::whole).collect(), None),
                Mapped::Absent => {
                    out.unmapped.push(format!("{english}"));
                    continue;
                }
            };
            for v in targets {
                if let Ok(verse) = VerseId::try_from(v) {
                    let rows = out.refs.entry((verse, key.clone())).or_default();
                    if !rows.contains(&(ordinal, id)) {
                        rows.push((ordinal, id));
                    }
                }
            }
        }
    }
    Ok(out)
}

/// `"Noah@Gen.5.29-2Pe=H5146"` → `("Noah", "H5146")`.
fn head(field: &str) -> Option<(&str, &str)> {
    let (left, ustrong) = field.rsplit_once('=')?;
    let mut chars = ustrong.chars();
    let ok = matches!(chars.next(), Some('H' | 'G'))
        && ustrong.len() >= 5
        && ustrong[1..5].bytes().all(|b| b.is_ascii_digit())
        && ustrong.len() <= 6
        && ustrong[5..].bytes().all(|b| b.is_ascii_alphabetic());
    let (name, _) = left.split_once('@')?;
    (ok && !name.is_empty()).then_some((name, ustrong))
}

/// `"Gen.5.29; Gen.5.32a; Num.13.8,16; LXX.Exo.3.8"` → GEN 5:29 any, GEN 5:32 1st,
/// NUM 13:8 and 13:16 any; the Septuagint-only reference is dropped.
fn references(field: &str) -> Vec<(Verse, Ordinal)> {
    let mut out = Vec::new();
    let mut last: Option<(BookKey, u16)> = None;
    for piece in field.split([';', ',']) {
        let piece = piece.trim();
        let (body, ordinal) = match piece.strip_suffix(|c: char| c.is_ascii_lowercase()) {
            Some(body) => (body, Some(piece.as_bytes()[piece.len() - 1] - b'a' + 1)),
            None => (piece, None),
        };
        let parts: Vec<&str> = body.split('.').collect();
        let parsed = match parts[..] {
            [book, chapter, verse] => book_key(book)
                .zip(chapter.parse().ok())
                .zip(verse.parse().ok())
                .map(|((b, c), v)| (b, c, v)),
            [verse] => last.zip(verse.parse().ok()).map(|((b, c), v)| (b, c, v)),
            _ => None,
        };
        if let Some((book, chapter, verse)) = parsed {
            last = Some((book, chapter));
            out.push((Verse::new(book, chapter, verse), ordinal));
        }
    }
    out
}

/// STEPBible's `Gen`, `1Sa`, `Sng` → the USFM code, when canon knows it.
fn book_key(abbreviation: &str) -> Option<BookKey> {
    let code: [u8; 3] = abbreviation
        .to_ascii_uppercase()
        .as_bytes()
        .try_into()
        .ok()?;
    canon::book(BookKey::new(code)).map(|_| BookKey::new(code))
}
