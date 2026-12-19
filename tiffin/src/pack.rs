//! Chapter-addressed resource and alignment packs. Open reads the fixed
//! header and directory. A chapter costs one further range, including its
//! integrity check. Whole-file installs also verify the body digest.

mod alignment;
pub use alignment::{Address, Alignment, Split, split};
mod resource;
use crate::Error;
pub(crate) use resource::*;
use sha2::{Digest, Sha256};
use std::{
    io::{Read, Seek, SeekFrom},
    ops::Range,
};

pub(crate) const MAGIC: &[u8; 5] = b"TFPK\x01";
const HEADER: usize = 64;
const ENTRY: usize = 22;
const LIMIT: usize = 128 << 20;

pub(crate) fn bad(what: &str) -> Error {
    Error::Prebuilt(format!("pack: {what}"))
}

pub trait RangeRead {
    /// Return exactly these bytes or an error. The end is exclusive.
    fn read_range(&mut self, range: Range<u64>) -> Result<Vec<u8>, Error>;
}
impl RangeRead for std::fs::File {
    fn read_range(&mut self, range: Range<u64>) -> Result<Vec<u8>, Error> {
        let len = range
            .end
            .checked_sub(range.start)
            .filter(|n| *n <= LIMIT as u64)
            .ok_or_else(|| bad("invalid range"))?;
        let mut bytes = vec![0; len as usize];
        self.seek(SeekFrom::Start(range.start))
            .and_then(|_| self.read_exact(&mut bytes))
            .map_err(|e| Error::Io(e.to_string()))?;
        Ok(bytes)
    }
}
impl RangeRead for &[u8] {
    fn read_range(&mut self, r: Range<u64>) -> Result<Vec<u8>, Error> {
        let at = |n| usize::try_from(n).map_err(|_| bad("range overflow"));
        self.get(at(r.start)?..at(r.end)?)
            .map(Vec::from)
            .ok_or_else(|| bad("short read"))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    Resource = 0,
    Words = 1,
    Bytes = 2,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Section {
    Metadata = 0,
    Bible = 1,
    Notes = 2,
    Alignment = 3,
}
type Key = (Section, [u8; 3], u16);
pub(crate) const META: Key = (Section::Metadata, *b"---", 0);
struct Block {
    key: Key,
    range: Range<u64>,
    size: usize,
    hash: [u8; 8],
}
pub struct Reader<R> {
    source: R,
    kind: Kind,
    blocks: Vec<Block>,
    lookup: std::collections::BTreeMap<Key, usize>,
    body: Range<u64>,
    digest: [u8; 32],
}
fn short_hash(bytes: &[u8]) -> [u8; 8] {
    Sha256::digest(bytes)[..8].try_into().unwrap()
}
fn number(bytes: &[u8]) -> usize {
    u32::from_le_bytes(bytes.try_into().unwrap()) as usize
}

impl<R: RangeRead> Reader<R> {
    pub fn open(mut source: R) -> Result<Self, Error> {
        let h = source.read_range(0..HEADER as u64)?;
        if h.len() != HEADER || !h.starts_with(MAGIC) {
            return Err(bad("unknown header"));
        }
        let kind = match &h[5..8] {
            [0, 0, 0] => Kind::Resource,
            [1, 1, 1] => Kind::Words,
            [2, 1, 1] => Kind::Bytes,
            _ => return Err(bad("unknown kind or word rules")),
        };
        if kind != Kind::Resource && mise::words::VERSION != "words/1" {
            return Err(bad("incompatible word rules"));
        }
        let len = number(&h[8..12]);
        if !len.is_multiple_of(ENTRY) || len > 4 << 20 {
            return Err(bad("index length"));
        }
        let start = (HEADER + len) as u64;
        let index = source.read_range(HEADER as u64..start)?;
        if index.len() != len || Sha256::digest(&index)[..16] != h[16..32] {
            return Err(bad("index checksum"));
        }
        let body = start..start + number(&h[12..16]) as u64;
        let mut offset = start;
        let mut blocks = Vec::new();
        let mut lookup = std::collections::BTreeMap::new();
        let mut total = 0u64;
        for e in index.chunks_exact(ENTRY) {
            let section = match (kind, e[0]) {
                (Kind::Resource, 0) => Section::Metadata,
                (Kind::Resource, 1) => Section::Bible,
                (Kind::Resource, 2) => Section::Notes,
                (Kind::Words | Kind::Bytes, 3) => Section::Alignment,
                _ => return Err(bad("section")),
            };
            let key: Key = (
                section,
                e[1..4].try_into().unwrap(),
                u16::from_le_bytes([e[4], e[5]]),
            );
            let len = number(&e[6..10]);
            let size = number(&e[10..14]);
            total += size as u64;
            if len > LIMIT
                || size > LIMIT
                || total > 1 << 30
                || lookup.insert(key, blocks.len()).is_some()
                || (section != Section::Metadata && !mise::books::is_book_code(&key.1))
                || (section == Section::Metadata && key != META)
            {
                return Err(bad("invalid or duplicate block"));
            }
            blocks.push(Block {
                key,
                range: offset..offset + len as u64,
                size,
                hash: e[14..].try_into().unwrap(),
            });
            offset += len as u64;
        }
        if offset != body.end {
            return Err(bad("body length"));
        }
        Ok(Self {
            source,
            kind,
            blocks,
            lookup,
            body,
            digest: h[32..].try_into().unwrap(),
        })
    }
    pub fn kind(&self) -> Kind {
        self.kind
    }
    pub fn keys(&self) -> impl Iterator<Item = Key> + '_ {
        self.blocks.iter().map(|b| b.key)
    }
    pub fn chapter(
        &mut self,
        section: Section,
        book: [u8; 3],
        chapter: u16,
    ) -> Result<Vec<u8>, Error> {
        let block = self
            .lookup
            .get(&(section, book, chapter))
            .map(|&index| &self.blocks[index])
            .ok_or_else(|| bad("missing block"))?;
        let bytes = self.source.read_range(block.range.clone())?;
        if bytes.len() as u64 != block.range.end - block.range.start
            || short_hash(&bytes) != block.hash
        {
            return Err(bad("chapter checksum"));
        }
        miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&bytes, block.size)
            .ok()
            .filter(|v| v.len() == block.size)
            .ok_or_else(|| bad("invalid chapter"))
    }
}
impl Reader<&[u8]> {
    pub fn verify(&self) -> Result<(), Error> {
        if self.source.len() as u64 != self.body.end
            || Sha256::digest(&self.source[self.body.start as usize..])[..] != self.digest
        {
            return Err(bad("body checksum"));
        }
        Ok(())
    }
}

#[derive(Default)]
pub(crate) struct Builder {
    index: Vec<u8>,
    body: Vec<u8>,
}
impl Builder {
    pub(crate) fn add(&mut self, key: Key, raw: &[u8]) -> Result<(), Error> {
        let compressed = miniz_oxide::deflate::compress_to_vec_zlib(raw, 6);
        self.push(key, raw.len(), &compressed)
    }
    pub(crate) fn push(
        &mut self,
        (section, book, ch): Key,
        size: usize,
        bytes: &[u8],
    ) -> Result<(), Error> {
        if size > LIMIT || bytes.len() > LIMIT {
            return Err(bad("block too large"));
        }
        self.index.push(section as u8);
        self.index.extend(book);
        self.index.extend(ch.to_le_bytes());
        self.index.extend((bytes.len() as u32).to_le_bytes());
        self.index.extend((size as u32).to_le_bytes());
        self.index.extend(short_hash(bytes));
        self.body.extend(bytes);
        Ok(())
    }
    pub(crate) fn finish(self, kind: Kind) -> Result<Vec<u8>, Error> {
        let mut out = MAGIC.to_vec();
        let version = u8::from(kind != Kind::Resource);
        out.extend([kind as u8, version, version]);
        for len in [self.index.len(), self.body.len()] {
            out.extend(
                u32::try_from(len)
                    .map_err(|_| bad("pack too large"))?
                    .to_le_bytes(),
            )
        }
        out.extend(&Sha256::digest(&self.index)[..16]);
        out.extend(Sha256::digest(&self.body));
        out.extend(self.index);
        out.extend(self.body);
        Reader::open(out.as_slice())?;
        Ok(out)
    }
}
