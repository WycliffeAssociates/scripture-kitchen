//! Split ULT milestones from the reader's text. A row carries the source
//! word itself, in alignment order, so it needs no external Greek or Hebrew
//! text to resolve. The target address is the only experimental variable.

use super::{Builder, Key, Kind, RangeRead, Reader, Section, bad, short_hash};
use crate::{
    Container, Error, Word,
    read::{Book, is_usfm, words},
};
use mise::books::BookKey;
use std::{collections::BTreeMap, ops::Range};
use usfm_onion::{TokenKind, lex};

pub struct Split {
    pub clean: Container,
    pub words: Vec<u8>,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Address {
    Word(u16),
    Bytes(Range<u32>),
}

pub struct Alignment {
    pub verse: u16,
    source: [u8; 8],
    target: [u8; 8],
    kind: Kind,
    rows: Vec<(Word, Vec<Address>)>,
}

fn spans(text: &str) -> Vec<Range<u32>> {
    let mut out = vec![];
    mise::words::for_each_word(text, |a, b| out.push(a..b));
    out
}
fn slice<'a>(text: &'a str, r: &Range<u32>) -> &'a str {
    &text[r.start as usize..r.end as usize]
}
fn hash<'a>(words: impl Iterator<Item = &'a str>) -> [u8; 8] {
    short_hash(words.collect::<Vec<_>>().join("\u{1f}").as_bytes())
}
fn target_hash(kind: Kind, text: &str, ranges: &[Range<u32>]) -> [u8; 8] {
    // Punctuation alone can move a byte address.
    if kind == Kind::Bytes {
        short_hash(text.as_bytes())
    } else {
        hash(ranges.iter().map(|r| slice(text, r)))
    }
}
impl Alignment {
    pub fn addresses(&self) -> impl Iterator<Item = &Address> {
        self.rows.iter().flat_map(|(_, a)| a)
    }
    /// Resolve against the clean verse's reader text. Refuse stale links.
    pub fn resolve(&self, text: &str) -> Result<Vec<Word>, Error> {
        let ranges = spans(text);
        if target_hash(self.kind, text, &ranges) != self.target
            || hash(self.rows.iter().map(|(w, _)| w.content.as_str())) != self.source
        {
            return Err(bad("alignment verse changed"));
        }
        let mut out = vec![];
        for (word, addresses) in &self.rows {
            let mut word = word.clone();
            for a in addresses {
                let i = match a {
                    Address::Word(n) => usize::from(*n),
                    Address::Bytes(r) => ranges
                        .binary_search_by_key(&r.start, |x| x.start)
                        .ok()
                        .filter(|&i| ranges[i] == *r)
                        .ok_or_else(|| bad("target span"))?,
                };
                if i >= ranges.len() || i > u16::MAX as usize {
                    return Err(bad("target index"));
                }
                word.targets.push(i as u16);
            }
            let mut sorted = word.targets.clone();
            sorted.sort_unstable();
            word.text = sorted
                .iter()
                .map(|&n| slice(text, &ranges[n as usize]))
                .collect::<Vec<_>>()
                .join(" ");
            out.push(word);
        }
        Ok(out)
    }
}

fn put(out: &mut Vec<u8>, mut n: u64) {
    while n >= 128 {
        out.push(n as u8 | 128);
        n >>= 7
    }
    out.push(n as u8);
}
fn encode(
    out: &mut Vec<u8>,
    kind: Kind,
    verse: u16,
    text: &str,
    words: &[Word],
) -> Result<(), Error> {
    let ranges = spans(text);
    put(out, verse.into());
    out.extend(hash(words.iter().map(|w| w.content.as_str())));
    out.extend(target_hash(kind, text, &ranges));
    put(out, words.len() as u64);
    for w in words {
        for value in [
            Some(w.content.as_str()),
            w.strong.as_deref(),
            w.lemma.as_deref(),
            w.morph.as_deref(),
        ] {
            let s = value.unwrap_or_default();
            put(out, s.len() as u64);
            out.extend(s.as_bytes());
        }
        put(out, w.occurrence.into());
        put(out, w.occurrences.into());
        put(out, w.position.map_or(0, |p| u64::from(p) + 1));
        put(out, w.targets.len() as u64);
        for &n in &w.targets {
            let r = ranges
                .get(n as usize)
                .ok_or_else(|| bad("target outside verse"))?;
            if kind == Kind::Words {
                put(out, n.into())
            } else {
                put(out, r.start.into());
                put(out, (r.end - r.start).into())
            }
        }
    }
    Ok(())
}

struct Cursor<'a>(&'a [u8]);
impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        let (v, rest) = self
            .0
            .split_at_checked(n)
            .ok_or_else(|| bad("short alignment"))?;
        self.0 = rest;
        Ok(v)
    }
    fn wide(&mut self) -> Result<u64, Error> {
        let mut n = 0;
        for shift in (0..=28).step_by(7) {
            let b = self.take(1)?[0];
            if shift == 28 && b > 16 {
                return Err(bad("varint overflow"));
            }
            n |= u64::from(b & 127) << shift;
            if b < 128 {
                return Ok(n);
            }
        }
        Err(bad("varint"))
    }
    fn num(&mut self) -> Result<u32, Error> {
        self.wide()?.try_into().map_err(|_| bad("varint overflow"))
    }
    fn small(&mut self) -> Result<u16, Error> {
        self.num()?.try_into().map_err(|_| bad("word number"))
    }
    fn string(&mut self) -> Result<Option<String>, Error> {
        let len = self.num()? as usize;
        if len == 0 {
            return Ok(None);
        }
        Ok(Some(
            std::str::from_utf8(self.take(len)?)
                .map_err(|_| bad("alignment UTF-8"))?
                .to_owned(),
        ))
    }
}
impl<R: RangeRead> Reader<R> {
    /// Decode a chapter once, then resolve its verses independently.
    pub fn alignments(&mut self, book: [u8; 3], chapter: u16) -> Result<Vec<Alignment>, Error> {
        let raw = self.chapter(Section::Alignment, book, chapter)?;
        let mut c = Cursor(&raw);
        let mut out = vec![];
        while !c.0.is_empty() {
            let verse = c.small()?;
            let source = c.take(8)?.try_into().unwrap();
            let target = c.take(8)?.try_into().unwrap();
            let mut rows = vec![];
            for seq in 1..=c.small()? {
                let word = Word {
                    book: BookKey::new(book),
                    chapter,
                    verse,
                    seq,
                    apparatus: None,
                    content: c.string()?.unwrap_or_default(),
                    strong: c.string()?,
                    lemma: c.string()?,
                    morph: c.string()?,
                    occurrence: c.small()?,
                    occurrences: c.small()?,
                    position: c
                        .wide()?
                        .checked_sub(1)
                        .map(u32::try_from)
                        .transpose()
                        .map_err(|_| bad("position overflow"))?,
                    targets: vec![],
                    text: String::new(),
                };
                let mut addresses = vec![];
                for _ in 0..c.small()? {
                    addresses.push(if self.kind == Kind::Words {
                        Address::Word(c.small()?)
                    } else {
                        let start = c.num()?;
                        Address::Bytes(
                            start
                                ..start
                                    .checked_add(c.num()?)
                                    .ok_or_else(|| bad("byte span overflow"))?,
                        )
                    });
                }
                rows.push((word, addresses));
            }
            out.push(Alignment {
                verse,
                source,
                target,
                kind: self.kind,
                rows,
            });
        }
        Ok(out)
    }
}

fn strip(usfm: &str) -> Result<String, Error> {
    let mut clean = String::new();
    let mut milestone = false;
    let mut word = false;
    let mut start = 0;
    for t in lex(usfm) {
        let name = usfm[t.start as usize..t.end() as usize].trim_end();
        let remove = match t.kind() {
            TokenKind::Milestone { .. } if matches!(name, "\\zaln-s" | "\\zaln-e") => {
                milestone = true;
                true
            }
            TokenKind::MilestoneTerminator if milestone => {
                milestone = false;
                true
            }
            TokenKind::Marker { .. } if matches!(name, "\\w" | "\\+w") => {
                word = true;
                true
            }
            TokenKind::ClosingMarker { .. } if matches!(name, "\\w*" | "\\+w*") => {
                word = false;
                true
            }
            TokenKind::AttrList if word || milestone => true,
            _ => milestone,
        };
        if remove {
            clean.push_str(&usfm[start..t.start as usize]);
            start = t.end() as usize;
        }
    }
    if milestone || word {
        return Err(bad("unclosed alignment markup"));
    }
    clean.push_str(&usfm[start..]);
    Ok(clean)
}

/// Consume an aligned translation, retaining its files and non-word markup.
/// Both packs contain the same source annotations and links.
pub fn split(mut clean: Container) -> Result<Split, Error> {
    let mut indexes = Builder::default();
    let mut offsets = Builder::default();
    for (path, data) in &mut clean.files {
        if !is_usfm(path) {
            continue;
        }
        let Some(book) = Book::read(path, data, None)? else {
            continue;
        };
        let usfm = std::str::from_utf8(data).map_err(|_| Error::NotUtf8(path.clone()))?;
        if !usfm.contains("\\zaln-s") {
            continue;
        }
        let mut chapters = BTreeMap::<u16, (Vec<u8>, Vec<u8>)>::new();
        for place in &book.places {
            let Some(verse) = place.verse else { continue };
            let tile = &usfm[place.opening as usize..place.span.end as usize];
            let found = words::at(tile, book.code, place.chapter, verse);
            if found.is_empty() {
                continue;
            }
            let text = crate::text(tile, &crate::Preset::Reader.with(None, Some(verse == 0)));
            let (a, b) = chapters.entry(place.chapter).or_default();
            encode(a, Kind::Words, verse, &text, &found)?;
            encode(b, Kind::Bytes, verse, &text, &found)?;
        }
        for (ch, (a, b)) in chapters {
            let key = Key::bcv(Section::Alignment, book.code.as_bytes(), ch.into());
            indexes.add(key.clone(), &a)?;
            offsets.add(key, &b)?;
        }
        *data = strip(usfm)?.into_bytes();
    }
    Ok(Split {
        clean,
        words: indexes.finish(Kind::Words)?,
        bytes: offsets.finish(Kind::Bytes)?,
    })
}
