//! The write side: an overlay of edits over an immutable pack, reading a pack
//! through one, and building new packs from old ones (`compact`,
//! `replace_chapter`). Layout and rules in `README.md`, "The write path".
//!
//! An edit is a [`Row`] for one verse: the verse's source and target hashes
//! when the edit was made, and entries for the source words it touches. Every
//! entry for a source word replaces that word's pack links whole (the editor's
//! per-word override): `v` and `p` links, `x` (vetted as linking to nothing),
//! or `-` (cleared: its links removed, not vetted). Removing one link of a word
//! is an edit listing the word's other links. Words the edit does not name
//! keep the pack's links.

use std::collections::{BTreeMap, BTreeSet};

use rustc_hash::{FxHashMap, FxHashSet};

use mise::books::BookKey;
use sha2::{Digest, Sha256};

use crate::address::{Address, VerseRef};
use crate::pack::{
    ChapterBytes, HEADER_LEN, Lineage, Row, SourceId, Status, assemble, decode_row,
    encode_chapters, encode_row,
};
use crate::read::{Index, Reader, Source};
use crate::{Error, Result, varint};

/// A pack's identity: the first 16 bytes of SHA-256 over its 64-byte header,
/// which holds both checksums and both lengths. Takes the pack or just its header.
pub fn pack_id(pack: &[u8]) -> Result<[u8; 16]> {
    let h = pack.get(..HEADER_LEN).ok_or(Error::Truncated("header"))?;
    Ok(Sha256::digest(h)[..16].try_into().unwrap())
}

pub const OVERLAY_MAGIC: &[u8; 4] = b"ALOV";
/// 1: entries name sources by MACULA id, as pack schema 1 does.
pub const OVERLAY_SCHEMA: u16 = 1;
const HAS_BASE: u16 = 1;

/// What an overlay says about itself: the pack it was made over (a hint; the
/// verse hashes are what decide), and the `pairing-align/1` header fields.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OverlayMeta {
    pub base: Option<[u8; 16]>,
    pub corpus: String,
    pub source: String,
    pub target: String,
}

/// An append-only log of verse edits; the last record for a verse wins, and
/// a record with no entries withdraws the verse's edits.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Overlay {
    pub meta: OverlayMeta,
    log: Vec<Row>,
}

fn put_str(out: &mut Vec<u8>, s: &str) -> Result<()> {
    let n = u8::try_from(s.len())
        .map_err(|_| Error::Format(format!("overlay string over 255 bytes: {s:?}")))?;
    out.push(n);
    out.extend_from_slice(s.as_bytes());
    Ok(())
}

fn get_str(b: &[u8], pos: &mut usize) -> Result<String> {
    let n = *b.get(*pos).ok_or(Error::Truncated("overlay string"))? as usize;
    let s = b
        .get(*pos + 1..*pos + 1 + n)
        .ok_or(Error::Truncated("overlay string"))?;
    *pos += 1 + n;
    String::from_utf8(s.to_vec()).map_err(|_| Error::Format("overlay string not UTF-8".into()))
}

/// Entries sorted, and the rules an edit keeps: no link twice, and a word
/// with `x` or `-` has no other entry.
fn check_edit(edit: &mut Row) -> Result<()> {
    edit.links.sort_unstable();
    let mut seen = BTreeSet::new();
    for l in &edit.links {
        if l.status.has_target() == l.tgt.is_none() {
            return Err(Error::Format(format!(
                "{}: statuses x and - go with no target, and only they do",
                edit.verse
            )));
        }
        if !seen.insert((l.src, l.tgt)) {
            return Err(Error::Format(format!(
                "{}: source word {} named twice",
                edit.verse, l.src
            )));
        }
    }
    for l in &edit.links {
        if !l.status.has_target() && edit.links.iter().filter(|m| m.src == l.src).count() > 1 {
            return Err(Error::Format(format!(
                "{}: source word {} is {} and has links too",
                edit.verse,
                l.src,
                l.status.letter()
            )));
        }
    }
    Ok(())
}

impl Overlay {
    pub fn new(meta: OverlayMeta) -> Self {
        Overlay {
            meta,
            log: Vec::new(),
        }
    }

    /// The overlay's header: `ALOV`, schema, flags, the base pack id when
    /// flagged, then corpus, source and target.
    pub fn header_bytes(&self) -> Result<Vec<u8>> {
        let mut out = OVERLAY_MAGIC.to_vec();
        out.extend_from_slice(&OVERLAY_SCHEMA.to_le_bytes());
        let flags = if self.meta.base.is_some() {
            HAS_BASE
        } else {
            0
        };
        out.extend_from_slice(&flags.to_le_bytes());
        if let Some(b) = self.meta.base {
            out.extend_from_slice(&b);
        }
        for s in [&self.meta.corpus, &self.meta.source, &self.meta.target] {
            put_str(&mut out, s)?;
        }
        Ok(out)
    }

    /// One record, the bytes a device appends to its overlay file: a varint
    /// length, the book code, a varint chapter, then the pack's row encoding.
    pub fn record_bytes(edit: &Row) -> Result<Vec<u8>> {
        let mut edit = edit.clone();
        check_edit(&mut edit)?;
        let mut body = edit.verse.book.as_bytes().to_vec();
        varint::put(&mut body, edit.verse.chapter.into());
        encode_row(&mut body, &edit, true)?;
        let mut out = Vec::with_capacity(body.len() + 3);
        varint::put(&mut out, body.len() as u64);
        out.extend(body);
        Ok(out)
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        let mut out = self.header_bytes()?;
        for e in &self.log {
            out.extend(Self::record_bytes(e)?);
        }
        Ok(out)
    }

    pub fn parse(b: &[u8]) -> Result<Self> {
        if b.get(..4) != Some(&OVERLAY_MAGIC[..]) {
            return Err(Error::Format("not an overlay (no ALOV magic)".into()));
        }
        let word = |at: usize| -> Result<u16> {
            let x = b
                .get(at..at + 2)
                .ok_or(Error::Truncated("overlay header"))?;
            Ok(u16::from_le_bytes([x[0], x[1]]))
        };
        let schema = word(4)?;
        if schema != OVERLAY_SCHEMA {
            return Err(Error::Schema(schema));
        }
        let flags = word(6)?;
        let mut pos = 8;
        let base = if flags & HAS_BASE != 0 {
            let id: [u8; 16] = b
                .get(pos..pos + 16)
                .ok_or(Error::Truncated("overlay base"))?
                .try_into()
                .unwrap();
            pos += 16;
            Some(id)
        } else {
            None
        };
        let corpus = get_str(b, &mut pos)?;
        let source = get_str(b, &mut pos)?;
        let target = get_str(b, &mut pos)?;
        let mut log = Vec::new();
        while pos < b.len() {
            let n = varint::get(b, &mut pos, "record length")? as usize;
            let rec = b
                .get(pos..pos + n)
                .ok_or(Error::Truncated("overlay record"))?;
            pos += n;
            let book: [u8; 3] = rec
                .get(..3)
                .ok_or(Error::Truncated("record book"))?
                .try_into()
                .unwrap();
            let mut p = 3;
            let chapter = u16::try_from(varint::get(rec, &mut p, "record chapter")?)
                .map_err(|_| Error::Format("record chapter out of range".into()))?;
            let mut row = decode_row(rec, &mut p, BookKey::new(book), chapter, true)?;
            if p != rec.len() {
                return Err(Error::Format(format!(
                    "{}: stray bytes in its record",
                    row.verse
                )));
            }
            check_edit(&mut row)?;
            log.push(row);
        }
        Ok(Overlay {
            meta: OverlayMeta {
                base,
                corpus,
                source,
                target,
            },
            log,
        })
    }

    /// Appends an edit (checked first). The last edit for a verse wins.
    pub fn push(&mut self, mut edit: Row) -> Result<()> {
        check_edit(&mut edit)?;
        self.log.push(edit);
        Ok(())
    }

    /// Every record, in the order written.
    pub fn log(&self) -> &[Row] {
        &self.log
    }

    /// The edit in force per verse, in BCV order; withdrawn verses left out.
    pub fn latest(&self) -> Vec<&Row> {
        // A BTreeMap, not a sort: wasm then carries no sort code for this.
        let mut last: BTreeMap<VerseRef, usize> = BTreeMap::new();
        for (i, e) in self.log.iter().enumerate() {
            last.insert(e.verse, i);
        }
        last.into_values()
            .map(|i| &self.log[i])
            .filter(|e| !e.links.is_empty())
            .collect()
    }

    /// The edit in force for one verse.
    pub fn get(&self, v: VerseRef) -> Option<&Row> {
        self.log
            .iter()
            .rev()
            .find(|e| e.verse == v)
            .filter(|e| !e.links.is_empty())
    }

    /// A copy holding only the edit in force per verse (what `compact` folds in).
    pub fn folded(&self) -> Overlay {
        Overlay {
            meta: self.meta.clone(),
            log: self.latest().into_iter().cloned().collect(),
        }
    }
}

/// A pack row with an edit applied: every source word the edit names takes
/// the edit's entries (a cleared word, none); the rest keep the pack's.
/// The row keeps the pack row's hashes.
pub fn merge(row: &Row, edit: &Row) -> Row {
    let named: BTreeSet<SourceId> = edit.links.iter().map(|l| l.src).collect();
    let mut links: Vec<_> = row
        .links
        .iter()
        .filter(|l| !named.contains(&l.src))
        .chain(edit.links.iter().filter(|l| l.status != Status::Cleared))
        .copied()
        .collect();
    links.sort_unstable();
    Row {
        links,
        ..row.clone()
    }
}

/// An edit is fresh for a pack row when both hashes match it.
pub fn fresh(row: &Row, edit: &Row) -> bool {
    row.src_hash == edit.src_hash && row.tgt_hash == edit.tgt_hash
}

/// Rows read through an overlay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overlaid {
    pub rows: Vec<Row>,
    /// Verses whose edit was applied.
    pub edited: Vec<VerseRef>,
    /// Verses with an edit made over other words (the hashes differ): the
    /// pack's row is returned unchanged.
    pub stale: Vec<VerseRef>,
    pub bytes_read: u64,
}

/// Applies the overlay's edits to rows read from a pack.
pub fn apply(rows: Vec<Row>, overlay: &Overlay) -> (Vec<Row>, Vec<VerseRef>, Vec<VerseRef>) {
    let (mut edited, mut stale) = (Vec::new(), Vec::new());
    let rows = rows
        .into_iter()
        .map(|r| match overlay.get(r.verse) {
            Some(e) if fresh(&r, e) => {
                edited.push(r.verse);
                merge(&r, e)
            }
            Some(_) => {
                stale.push(r.verse);
                r
            }
            None => r,
        })
        .collect();
    (rows, edited, stale)
}

impl Index {
    /// [`Index::decode`] through an overlay. A `wN` address filters after the
    /// merge, so an edit that moves a link onto word N shows.
    pub fn decode_overlaid(
        &self,
        a: &Address,
        bytes: &[u8],
        overlay: &Overlay,
    ) -> Result<Overlaid> {
        let whole = Address { word: None, ..*a };
        let (mut rows, edited, stale) = apply(self.decode(&whole, bytes)?, overlay);
        if let Some(w) = a.word {
            for r in &mut rows {
                r.links.retain(|l| l.tgt == Some(w));
            }
        }
        Ok(Overlaid {
            rows,
            edited,
            stale,
            bytes_read: bytes.len() as u64,
        })
    }
}

impl<S: Source> Reader<S> {
    /// [`Reader::read`] through an overlay.
    pub fn read_overlaid(&mut self, address: &str, overlay: &Overlay) -> Result<Overlaid> {
        let a = Address::parse(address)?;
        let r = self.index.range(&a)?;
        let bytes = self.source_read(r.start, (r.end - r.start) as usize)?;
        self.index.decode_overlaid(&a, &bytes, overlay)
    }
}

/// A whole pack's index and chapters, checked (both checksums, the length).
fn open_whole(pack: &[u8]) -> Result<(Index, Vec<ChapterBytes>)> {
    let index = Index::parse(pack)?;
    if pack.len() as u64 != index.head_len + index.body_len {
        return Err(Error::Format(format!(
            "pack is {} bytes; its header says {}",
            pack.len(),
            index.head_len + index.body_len
        )));
    }
    if Sha256::digest(&pack[index.head_len as usize..])[..] != index.body_sha {
        return Err(Error::Format("body checksum mismatch".into()));
    }
    let chapters = index
        .books
        .iter()
        .flat_map(|b| {
            b.chapters.iter().map(|c| ChapterBytes {
                book: b.key,
                number: c.number,
                verses: c.verses.into(),
                bytes: pack[c.range.start as usize..c.range.end as usize].to_vec(),
            })
        })
        .collect();
    Ok((index, chapters))
}

fn next_lineage(index: &Index, pack: &[u8]) -> Result<Lineage> {
    Ok(Lineage {
        generation: index
            .lineage
            .generation
            .checked_add(1)
            .ok_or_else(|| Error::Format("generation counter full".into()))?,
        parent: Some(pack_id(pack)?),
    })
}

fn decode_chapter(c: &ChapterBytes) -> Result<Vec<Row>> {
    let mut pos = 0;
    let rows = (0..c.verses)
        .map(|_| decode_row(&c.bytes, &mut pos, c.book, c.number, false))
        .collect::<Result<Vec<_>>>()?;
    if pos != c.bytes.len() {
        return Err(Error::Format(format!(
            "{} {}: rows do not fill the chapter",
            c.book, c.number
        )));
    }
    Ok(rows)
}

/// What `compact` built and what it left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Compacted {
    pub pack: Vec<u8>,
    pub merged: Vec<VerseRef>,
    /// Edits over other words than the pack's: not merged.
    pub stale: Vec<VerseRef>,
    /// Edits for verses the pack has no row for: not merged.
    pub orphans: Vec<VerseRef>,
}

/// A new pack with the overlay's fresh edits merged in: the same model and
/// words versions, the generation one up, the old pack's id as parent.
/// Chapters without edits are copied byte for byte; the index and both
/// checksums are regenerated.
pub fn compact(pack: &[u8], overlay: &Overlay) -> Result<Compacted> {
    let (index, mut chapters) = open_whole(pack)?;
    let mut by_chapter: FxHashMap<(BookKey, u16), Vec<&Row>> = FxHashMap::default();
    for e in overlay.latest() {
        by_chapter
            .entry((e.verse.book, e.verse.chapter))
            .or_default()
            .push(e);
    }
    // Chapters in order, edits in BCV order within each: merged and stale
    // come out in BCV order without a sort.
    let (mut merged, mut stale) = (Vec::new(), Vec::new());
    for c in &mut chapters {
        let Some(edits) = by_chapter.remove(&(c.book, c.number)) else {
            continue;
        };
        let mut rows = decode_chapter(c)?;
        for e in edits {
            match rows.iter_mut().find(|r| r.verse == e.verse) {
                Some(r) if fresh(r, e) => {
                    *r = merge(r, e);
                    merged.push(e.verse);
                }
                Some(_) => stale.push(e.verse),
                None => {}
            }
        }
        *c = encode_chapters(&rows)?.pop().expect("a chapter has rows");
    }
    let done: FxHashSet<VerseRef> = merged.iter().chain(&stale).copied().collect();
    let orphans = overlay
        .latest()
        .into_iter()
        .map(|e| e.verse)
        .filter(|v| !done.contains(v))
        .collect();
    let pack = assemble(&index.meta, next_lineage(&index, pack)?, &chapters)?;
    Ok(Compacted {
        pack,
        merged,
        stale,
        orphans,
    })
}

/// A new pack with one chapter's rows replaced whole (Sefer saves whole
/// chapters): `chapter` is `MAT 5`; every row must be in it. A chapter the
/// pack lacks is inserted in BCV order; no rows removes the chapter. Every
/// other chapter's bytes are copied unchanged; only offsets move.
pub fn replace_chapter(pack: &[u8], chapter: &str, rows: Vec<Row>) -> Result<Vec<u8>> {
    let a = Address::parse(chapter)?;
    let (Some(number), None) = (a.chapter, a.verse) else {
        return Err(Error::Address(format!("{chapter:?} is not a chapter")));
    };
    if let Some(r) = rows
        .iter()
        .find(|r| r.verse.book != a.book || r.verse.chapter != number)
    {
        return Err(Error::Address(format!("{} is not in {chapter}", r.verse)));
    }
    let mut by_number = BTreeMap::new();
    for r in rows {
        if let Some(r) = by_number.insert(r.verse.verse, r) {
            return Err(Error::Format(format!("two rows for {}", r.verse)));
        }
    }
    let rows: Vec<Row> = by_number.into_values().collect();
    let (index, mut chapters) = open_whole(pack)?;
    let new = encode_chapters(&rows)?;
    let key = (
        mise::books::canonical_rank(a.book),
        a.book.as_bytes(),
        number,
    );
    match chapters.binary_search_by_key(&key, ChapterBytes::sort_key) {
        Ok(i) if new.is_empty() => {
            chapters.remove(i);
        }
        Ok(i) => chapters[i] = new.into_iter().next().unwrap(),
        Err(i) => chapters.splice(i..i, new).for_each(drop),
    }
    assemble(&index.meta, next_lineage(&index, pack)?, &chapters)
}
