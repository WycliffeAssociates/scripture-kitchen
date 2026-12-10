//! The pack's types and its writer. The byte layout is in `README.md`; the
//! row codec here is the one the reader decodes with.

use mise::books::BookKey;
use sha2::{Digest, Sha256};

use crate::address::VerseRef;
use crate::{Error, Result, varint};

pub const MAGIC: &[u8; 4] = b"ALPK";
/// 1: a link's source is MACULA's word (and Hebrew morpheme) in the verse;
/// 0 was the lab's PSRC0001 position.
pub const SCHEMA: u16 = 1;
/// The `words_source` of a schema-1 pack: sources keyed by MACULA `xml:id`.
pub const SOURCE_SCHEME: &str = "macula/1";
/// Fixed header in front of the index.
pub const HEADER_LEN: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Status {
    /// `p`: proposed by the aligner.
    Proposed = 0,
    /// `v`: vetted by a person.
    Vetted = 1,
    /// `x`: the source word was vetted as linking to nothing.
    VettedNone = 2,
    /// `-`: overlays only. The source word's links were all removed and it is
    /// not vetted (the editor's "cleared"). Never stored in a pack.
    Cleared = 3,
}

impl Status {
    pub fn letter(self) -> char {
        match self {
            Status::Proposed => 'p',
            Status::Vetted => 'v',
            Status::VettedNone => 'x',
            Status::Cleared => '-',
        }
    }
    pub fn from_letter(c: char) -> Option<Self> {
        Some(match c {
            'p' => Status::Proposed,
            'v' => Status::Vetted,
            'x' => Status::VettedNone,
            '-' => Status::Cleared,
            _ => return None,
        })
    }
    /// `x` and `-` name a source word with no target.
    pub fn has_target(self) -> bool {
        matches!(self, Status::Proposed | Status::Vetted)
    }
    fn from_bits(b: u8) -> Self {
        match b & 0b11 {
            0 => Status::Proposed,
            1 => Status::Vetted,
            2 => Status::VettedNone,
            _ => Status::Cleared,
        }
    }
}

/// A source word: its MACULA `xml:id` within the verse. `n40001001003` is
/// word 3; `o010010050031` is word 3, morpheme 1, and `o010010050031ה`
/// the article that morpheme implies. Greek words have morpheme 0. Orders as
/// MACULA does, so links sort in text order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SourceId {
    /// From 1.
    pub word: u16,
    /// Hebrew: from 1. Greek: 0.
    pub morpheme: u8,
    pub implied: bool,
}

impl SourceId {
    /// A Greek word.
    pub const fn word(word: u16) -> Self {
        Self {
            word,
            morpheme: 0,
            implied: false,
        }
    }
    /// A Hebrew morpheme.
    pub const fn morpheme(word: u16, morpheme: u8) -> Self {
        Self {
            word,
            morpheme,
            implied: false,
        }
    }
    /// One number per source word, the same in every book:
    /// `word << 8 | morpheme << 1 | implied`. What the fast loop's
    /// `SourceWord::id` and `Pin::source` carry.
    pub const fn to_u32(self) -> u32 {
        (self.word as u32) << 8 | (self.morpheme as u32) << 1 | self.implied as u32
    }

    /// The inverse of [`Self::to_u32`]; `None` for a number it cannot make.
    pub fn from_u32(n: u32) -> Option<Self> {
        let s = Self {
            word: u16::try_from(n >> 8).ok()?,
            morpheme: (n >> 1 & 0x7f) as u8,
            implied: n & 1 == 1,
        };
        (s.word > 0 && s.to_u32() == n).then_some(s)
    }

    /// Reads the verse-local part of a MACULA `xml:id` (`n40001001003`,
    /// `o010010050031`, `o010010050031ה`).
    pub fn from_xml_id(id: &str) -> Option<Self> {
        let (core, implied) = match id.strip_suffix('ה') {
            Some(c) => (c, true),
            None => (id, false),
        };
        let digits = |r: core::ops::Range<usize>| core.get(r)?.parse::<u16>().ok();
        match core.as_bytes().first()? {
            b'n' if core.len() == 12 && !implied => Some(Self::word(digits(9..12)?)),
            b'o' if core.len() == 13 => Some(Self {
                word: digits(9..12)?,
                morpheme: u8::try_from(digits(12..13)?).ok()?,
                implied,
            }),
            _ => None,
        }
        .filter(|s| s.word > 0)
    }
}

impl core::fmt::Display for SourceId {
    /// `3` (Greek), `3.1` (Hebrew), `3.1h` (an implied article).
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}", self.word)?;
        if self.morpheme > 0 || self.implied {
            write!(f, ".{}", self.morpheme)?;
        }
        if self.implied {
            f.write_str("h")?;
        }
        Ok(())
    }
}

impl core::str::FromStr for SourceId {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self> {
        let bad = || Error::Format(format!("{s:?} is not a source word (3, 3.1 or 3.1h)"));
        let (rest, implied) = match s.strip_suffix('h') {
            Some(r) => (r, true),
            None => (s, false),
        };
        let (w, m) = match rest.split_once('.') {
            Some((w, m)) => (w, Some(m)),
            None => (rest, None),
        };
        let word: u16 = w.parse().map_err(|_| bad())?;
        let morpheme: u8 = match m {
            Some(m) => m.parse().map_err(|_| bad())?,
            None if implied => return Err(bad()),
            None => 0,
        };
        if word == 0 {
            return Err(bad());
        }
        Ok(Self {
            word,
            morpheme,
            implied,
        })
    }
}

/// MACULA Hebrew covers the books before Matthew in the spec's order: their
/// sources have morphemes ([`source_key`]); every other book's are words.
pub(crate) fn has_morphemes(book: BookKey) -> bool {
    mise::books::canonical_rank(book) < mise::books::canonical_rank(BookKey::new(*b"MAT"))
}

/// The number a row delta-codes a source by: the word in a Greek book; in a
/// Hebrew book `word << 4 | morpheme << 1 | implied`, so the morphemes of one
/// word sit 2 apart and the next word's first about 16 on, and most deltas
/// fit the tag.
fn source_key(s: SourceId, hebrew: bool) -> u16 {
    if hebrew {
        s.word << 4 | u16::from(s.morpheme) << 1 | u16::from(s.implied)
    } else {
        s.word
    }
}

fn source_of(key: u16, hebrew: bool) -> SourceId {
    if hebrew {
        SourceId {
            word: key >> 4,
            morpheme: ((key >> 1) & 0b111) as u8,
            implied: key & 1 != 0,
        }
    } else {
        SourceId::word(key)
    }
}

/// One entry of a verse row. `tgt` is `None` exactly when `status` is `x`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Link {
    pub src: SourceId,
    pub tgt: Option<u16>,
    pub status: Status,
    /// Quantised confidence ([`quantise`]); `None` when the aligner gave none.
    pub conf: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub verse: VerseRef,
    pub src_hash: [u8; 8],
    pub tgt_hash: [u8; 8],
    pub links: Vec<Link>,
}

/// Where a pack came from: `generation` 0 is a fresh write (the aligner's
/// output); each `compact` or `replace_chapter` adds one and records the pack
/// it was built from as `parent` ([`crate::pack_id`] of that pack).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Lineage {
    pub generation: u16,
    pub parent: Option<[u8; 16]>,
}

/// What a pack says about itself in its index.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Meta {
    /// The splitter the source hashes and source indices assume.
    pub words_source: String,
    /// The splitter the target hashes and target indices assume (`words/1`).
    pub words_target: String,
    pub model: String,
    pub versification: String,
}

/// Probability to the stored byte: `round(p * 255)`, so the error is at most 1/510.
pub fn quantise(p: f32) -> u8 {
    (p.clamp(0.0, 1.0) * 255.0).round() as u8
}

pub fn dequantise(q: u8) -> f32 {
    f32::from(q) / 255.0
}

// The tag byte in front of each link: bits 0–1 status, bit 2 confidence
// present, bits 3–7 the source word number minus the previous link's (31 =
// escape, a varint of the remainder follows). In a Hebrew book the number
// delta-coded is `word << 4 | morpheme << 1 | implied` ([`source_key`]).
const CONF_BIT: u8 = 0b100;
const DELTA_ESCAPE: u16 = 31;

/// The row codec, shared by packs (`cleared: false`) and overlays
/// (`cleared: true`, where status 3 `-` is allowed).
pub(crate) fn encode_row(out: &mut Vec<u8>, row: &Row, cleared: bool) -> Result<()> {
    varint::put(out, row.verse.verse.into());
    out.extend_from_slice(&row.src_hash);
    out.extend_from_slice(&row.tgt_hash);
    let mut links = row.links.clone();
    links.sort_unstable();
    varint::put(out, links.len() as u64);
    let mut prev = 0u16;
    for l in &links {
        if l.status == Status::Cleared && !cleared {
            return Err(Error::Format(format!(
                "{}: status - (cleared) belongs to overlays, not packs",
                row.verse
            )));
        }
        if l.status.has_target() == l.tgt.is_none() {
            return Err(Error::Format(format!(
                "{}: statuses x and - go with no target, and only they do",
                row.verse
            )));
        }
        if !l.status.has_target() && l.conf.is_some() {
            return Err(Error::Format(format!(
                "{}: an x or - entry has no confidence",
                row.verse
            )));
        }
        let hebrew = has_morphemes(row.verse.book);
        if l.src.word == 0
            || l.src.word > 4095
            || l.src.morpheme > 7
            || (!hebrew && (l.src.morpheme != 0 || l.src.implied))
        {
            return Err(Error::Format(format!(
                "{}: source {} is not a {} MACULA word",
                row.verse,
                l.src,
                if hebrew { "Hebrew" } else { "Greek" }
            )));
        }
        let key = source_key(l.src, hebrew);
        let delta = key - prev;
        prev = key;
        let mut tag = l.status as u8;
        if l.conf.is_some() {
            tag |= CONF_BIT;
        }
        tag |= (delta.min(DELTA_ESCAPE) as u8) << 3;
        out.push(tag);
        if delta >= DELTA_ESCAPE {
            varint::put(out, (delta - DELTA_ESCAPE).into());
        }
        if let Some(t) = l.tgt {
            varint::put(out, t.into());
        }
        if let Some(q) = l.conf {
            out.push(q);
        }
    }
    Ok(())
}

pub(crate) fn decode_row(
    buf: &[u8],
    pos: &mut usize,
    book: BookKey,
    chapter: u16,
    cleared: bool,
) -> Result<Row> {
    let small = |v: u64, what: &str| {
        u16::try_from(v).map_err(|_| Error::Format(format!("{what} {v} out of range")))
    };
    let verse = small(varint::get(buf, pos, "verse number")?, "verse")?;
    let hashes = buf
        .get(*pos..*pos + 16)
        .ok_or(Error::Truncated("verse hashes"))?;
    let src_hash = hashes[..8].try_into().unwrap();
    let tgt_hash = hashes[8..].try_into().unwrap();
    *pos += 16;
    let n = varint::get(buf, pos, "link count")? as usize;
    let mut links = Vec::with_capacity(n.min(4096));
    let hebrew = has_morphemes(book);
    let mut key = 0u16;
    for _ in 0..n {
        let tag = *buf.get(*pos).ok_or(Error::Truncated("link tag"))?;
        *pos += 1;
        let status = Status::from_bits(tag);
        if status == Status::Cleared && !cleared {
            return Err(Error::Format("reserved status 3 in a pack".into()));
        }
        let mut delta = u16::from(tag >> 3);
        if delta == DELTA_ESCAPE {
            delta += small(varint::get(buf, pos, "source delta")?, "source delta")?;
        }
        key = key
            .checked_add(delta)
            .ok_or_else(|| Error::Format("source word overflow".into()))?;
        let src = source_of(key, hebrew);
        if src.word == 0 || (!hebrew && key > 4095) {
            return Err(Error::Format("source word out of range".into()));
        }
        let tgt = match status {
            Status::VettedNone | Status::Cleared => None,
            Status::Proposed | Status::Vetted => Some(small(
                varint::get(buf, pos, "target index")?,
                "target index",
            )?),
        };
        let conf = if tag & CONF_BIT != 0 {
            let q = *buf.get(*pos).ok_or(Error::Truncated("confidence"))?;
            *pos += 1;
            Some(q)
        } else {
            None
        };
        links.push(Link {
            src,
            tgt,
            status,
            conf,
        });
    }
    Ok(Row {
        verse: VerseRef {
            book,
            chapter,
            verse,
        },
        src_hash,
        tgt_hash,
        links,
    })
}

fn put_str(out: &mut Vec<u8>, s: &str) -> Result<()> {
    let len = u8::try_from(s.len())
        .map_err(|_| Error::Format(format!("index string over 255 bytes: {s:?}")))?;
    out.push(len);
    out.extend_from_slice(s.as_bytes());
    Ok(())
}

/// One chapter's encoded rows, the unit the writer assembles a pack from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChapterBytes {
    pub book: BookKey,
    pub number: u16,
    pub verses: u64,
    pub bytes: Vec<u8>,
}

impl ChapterBytes {
    pub fn sort_key(&self) -> (usize, [u8; 3], u16) {
        (
            mise::books::canonical_rank(self.book),
            self.book.as_bytes(),
            self.number,
        )
    }
}

/// BCV order of rows (one sort for every caller, so wasm carries one copy).
pub(crate) fn by_verse(a: &Row, b: &Row) -> std::cmp::Ordering {
    a.verse.cmp(&b.verse)
}

/// Encodes rows (all in BCV order, one per verse) into chapters.
pub(crate) fn encode_chapters(rows: &[Row]) -> Result<Vec<ChapterBytes>> {
    if let Some(w) = rows.windows(2).find(|w| w[0].verse == w[1].verse) {
        return Err(Error::Format(format!("two rows for {}", w[0].verse)));
    }
    let mut out: Vec<ChapterBytes> = Vec::new();
    for row in rows {
        let ch = match out.last_mut() {
            Some(c) if c.book == row.verse.book && c.number == row.verse.chapter => c,
            _ => {
                out.push(ChapterBytes {
                    book: row.verse.book,
                    number: row.verse.chapter,
                    verses: 0,
                    bytes: Vec::new(),
                });
                out.last_mut().unwrap()
            }
        };
        encode_row(&mut ch.bytes, row, false)?;
        ch.verses += 1;
    }
    Ok(out)
}

/// Builds a pack: rows sorted into BCV order (one row per verse), the index
/// in front, both checksummed in the header. Generation 0, no parent.
pub fn write(meta: &Meta, mut rows: Vec<Row>) -> Result<Vec<u8>> {
    rows.sort_unstable_by(by_verse);
    assemble(meta, Lineage::default(), &encode_chapters(&rows)?)
}

/// Header, index and body from chapters already in BCV order: what `write`,
/// `compact` and `replace_chapter` share. The index and both checksums are
/// regenerated whole every time (the NT takes milliseconds).
pub(crate) fn assemble(
    meta: &Meta,
    lineage: Lineage,
    chapters: &[ChapterBytes],
) -> Result<Vec<u8>> {
    if let Some(w) = chapters
        .windows(2)
        .find(|w| w[0].sort_key() >= w[1].sort_key())
    {
        return Err(Error::Format(format!(
            "chapters out of order: {} {} before {} {}",
            w[0].book, w[0].number, w[1].book, w[1].number
        )));
    }
    if (lineage.generation == 0) != lineage.parent.is_none() {
        return Err(Error::Format(
            "a parent goes with generation 1 and up, and only there".into(),
        ));
    }
    let mut books: Vec<(BookKey, Vec<&ChapterBytes>)> = Vec::new();
    for c in chapters {
        match books.last_mut() {
            Some((b, chs)) if *b == c.book => chs.push(c),
            _ => books.push((c.book, vec![c])),
        }
    }
    let mut index = Vec::new();
    for s in [
        &meta.words_source,
        &meta.words_target,
        &meta.model,
        &meta.versification,
    ] {
        put_str(&mut index, s)?;
    }
    varint::put(&mut index, books.len() as u64);
    for (book, chapters) in &books {
        index.extend_from_slice(&book.as_bytes());
        varint::put(&mut index, chapters.len() as u64);
        for c in chapters {
            varint::put(&mut index, c.number.into());
            varint::put(&mut index, c.verses);
            varint::put(&mut index, c.bytes.len() as u64);
        }
    }
    if let Some(p) = lineage.parent {
        index.extend_from_slice(&p);
    }
    let body: Vec<u8> = chapters
        .iter()
        .flat_map(|c| c.bytes.iter().copied())
        .collect();
    let mut out = Vec::with_capacity(HEADER_LEN + index.len() + body.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&SCHEMA.to_le_bytes());
    out.extend_from_slice(&lineage.generation.to_le_bytes());
    let len32 = |n: usize| u32::try_from(n).map_err(|_| Error::Format("section over 4 GiB".into()));
    out.extend_from_slice(&len32(index.len())?.to_le_bytes());
    out.extend_from_slice(&len32(body.len())?.to_le_bytes());
    out.extend_from_slice(&Sha256::digest(&index)[..16]);
    out.extend_from_slice(&Sha256::digest(&body));
    debug_assert_eq!(out.len(), HEADER_LEN);
    out.extend_from_slice(&index);
    out.extend_from_slice(&body);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantisation_error_is_half_a_step() {
        for i in 0..=1000 {
            let p = i as f32 / 1000.0;
            assert!((dequantise(quantise(p)) - p).abs() <= 0.5 / 255.0 + 1e-6);
        }
    }

    #[test]
    fn row_codec_round_trips_every_shape() {
        let verse = VerseRef::parse("MAT 1:3").unwrap();
        let links = vec![
            Link {
                src: SourceId::word(1),
                tgt: Some(0),
                status: Status::Proposed,
                conf: Some(254),
            },
            Link {
                src: SourceId::word(1),
                tgt: Some(200),
                status: Status::Vetted,
                conf: None,
            },
            Link {
                src: SourceId::word(3),
                tgt: None,
                status: Status::VettedNone,
                conf: None,
            },
            Link {
                src: SourceId::word(41),
                tgt: Some(3),
                status: Status::Proposed,
                conf: Some(0),
            },
            Link {
                src: SourceId::word(901),
                tgt: Some(1),
                status: Status::Proposed,
                conf: Some(128),
            },
        ];
        let row = Row {
            verse,
            src_hash: [1; 8],
            tgt_hash: [2; 8],
            links,
        };
        let mut b = Vec::new();
        encode_row(&mut b, &row, false).unwrap();
        let mut p = 0;
        let back = decode_row(&b, &mut p, verse.book, 1, false).unwrap();
        assert_eq!(back, row);
        assert_eq!(p, b.len());
    }

    #[test]
    fn hebrew_rows_carry_morphemes_and_greek_rows_refuse_them() {
        let genesis = VerseRef::parse("GEN 1:5").unwrap();
        let link = |src| Link {
            src,
            tgt: Some(0),
            status: Status::Proposed,
            conf: None,
        };
        let implied = SourceId {
            word: 3,
            morpheme: 1,
            implied: true,
        };
        let row = Row {
            verse: genesis,
            src_hash: [0; 8],
            tgt_hash: [0; 8],
            links: vec![
                link(SourceId::morpheme(3, 1)),
                link(implied),
                link(SourceId::morpheme(3, 2)),
                link(SourceId::morpheme(40, 1)),
            ],
        };
        let mut b = Vec::new();
        encode_row(&mut b, &row, false).unwrap();
        let mut p = 0;
        assert_eq!(decode_row(&b, &mut p, genesis.book, 1, false).unwrap(), row);
        let mat = Row {
            verse: VerseRef::parse("MAT 1:1").unwrap(),
            links: vec![link(SourceId::morpheme(3, 1))],
            ..row
        };
        assert!(encode_row(&mut Vec::new(), &mat, false).is_err());
    }

    #[test]
    fn source_ids_read_macula_and_print_short() {
        assert_eq!(
            SourceId::from_xml_id("n40001001003"),
            Some(SourceId::word(3))
        );
        let art = SourceId::from_xml_id("o010010050031ה").unwrap();
        assert_eq!((art.word, art.morpheme, art.implied), (3, 1, true));
        for s in ["3", "3.1", "3.1h"] {
            assert_eq!(s.parse::<SourceId>().unwrap().to_string(), s);
        }
        assert!("0".parse::<SourceId>().is_err());
        assert!("3h".parse::<SourceId>().is_err());
        assert_eq!(SourceId::from_xml_id("n40001001000"), None);
    }

    #[test]
    fn source_ids_round_trip_as_one_number() {
        for s in ["3", "3.1", "3.1h", "4095.9", "65535.9h"] {
            let id: SourceId = s.parse().unwrap();
            assert_eq!(SourceId::from_u32(id.to_u32()), Some(id), "{s}");
        }
        assert_eq!(SourceId::word(3).to_u32(), 3 << 8);
        assert_eq!(SourceId::from_u32(0), None);
        assert_eq!(SourceId::from_u32(1 << 24), None);
    }

    #[test]
    fn rejects_x_with_a_target() {
        let verse = VerseRef::parse("MAT 1:3").unwrap();
        let row = Row {
            verse,
            src_hash: [0; 8],
            tgt_hash: [0; 8],
            links: vec![Link {
                src: SourceId::word(1),
                tgt: Some(1),
                status: Status::VettedNone,
                conf: None,
            }],
        };
        assert!(encode_row(&mut Vec::new(), &row, false).is_err());
    }
}
