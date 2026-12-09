//! The lazy reader. `open` reads the header and index only; `read` fetches
//! the byte range of the chapters an address needs and decodes those rows.
//!
//! The finest fetch is a chapter: the index has no per-verse offsets, and a
//! chapter is a few kilobytes, less than one HTTP round trip costs. A verse
//! or word query fetches its chapter and filters.
//!
//! For an async source (HTTP Range, OPFS from the main thread), the same two
//! steps are exposed without a [`Source`]: [`Index::parse`] over the head,
//! [`Index::range`] to plan the fetch, [`Index::decode`] over the bytes.

use std::io::{Read, Seek, SeekFrom};
use std::ops::Range;

use mise::books::BookKey;
use sha2::{Digest, Sha256};

use crate::address::Address;
use crate::pack::{HEADER_LEN, Lineage, Link, MAGIC, Meta, Row, SCHEMA, decode_row};
use crate::{Error, Result, varint};

/// Somewhere a pack's bytes can be read from at an offset.
pub trait Source {
    /// Exactly `len` bytes at `offset`, or an error.
    fn read_at(&mut self, offset: u64, len: usize) -> Result<Vec<u8>>;
}

/// A pack already in memory.
pub struct MemSource<B: AsRef<[u8]>>(pub B);

impl<B: AsRef<[u8]>> Source for MemSource<B> {
    fn read_at(&mut self, offset: u64, len: usize) -> Result<Vec<u8>> {
        let b = self.0.as_ref();
        let s = usize::try_from(offset).map_err(|_| Error::Truncated("source"))?;
        b.get(s..s + len)
            .map(<[u8]>::to_vec)
            .ok_or(Error::Truncated("source"))
    }
}

/// A pack on disk, read with seek.
pub struct FileSource(pub std::fs::File);

impl Source for FileSource {
    fn read_at(&mut self, offset: u64, len: usize) -> Result<Vec<u8>> {
        self.0.seek(SeekFrom::Start(offset))?;
        let mut b = vec![0; len];
        self.0.read_exact(&mut b)?;
        Ok(b)
    }
}

/// A caller-supplied range fetcher: how a host plugs in a synchronous read
/// (an OPFS sync access handle in a worker, a JS callback in wasm). No
/// network code lives here.
pub struct FnSource<F: FnMut(u64, usize) -> Result<Vec<u8>>>(pub F);

impl<F: FnMut(u64, usize) -> Result<Vec<u8>>> Source for FnSource<F> {
    fn read_at(&mut self, offset: u64, len: usize) -> Result<Vec<u8>> {
        let b = (self.0)(offset, len)?;
        if b.len() != len {
            return Err(Error::Truncated("range fetcher returned the wrong length"));
        }
        Ok(b)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chapter {
    pub number: u16,
    pub verses: u32,
    /// Absolute byte range in the file.
    pub range: Range<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Book {
    pub key: BookKey,
    pub chapters: Vec<Chapter>,
}

/// The header and index: everything `open` reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Index {
    pub schema: u16,
    pub meta: Meta,
    /// Header bytes 6–7 (the generation) and, from generation 1, the parent
    /// pack's id after the books in the index.
    pub lineage: Lineage,
    pub books: Vec<Book>,
    /// Bytes of header plus index: where the body starts.
    pub head_len: u64,
    pub body_len: u64,
    pub index_sha: [u8; 16],
    pub body_sha: [u8; 32],
    /// The pack's identity, [`crate::pack_id`]: SHA-256 of the header, first 16 bytes.
    pub id: [u8; 16],
}

/// The links a query returned and what it cost.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub rows: Vec<Row>,
    /// Bytes fetched from the source for this query (not counting `open`).
    pub bytes_read: u64,
}

impl Index {
    /// The head's total length (header + index), from the fixed 64-byte header.
    pub fn head_len(header: &[u8]) -> Result<usize> {
        let (_, _, index_len, _) = parse_header(header)?;
        Ok(HEADER_LEN + index_len)
    }

    /// Parses the header and index from the file's first [`Index::head_len`] bytes.
    pub fn parse(head: &[u8]) -> Result<Self> {
        let (schema, generation, index_len, body_len) = parse_header(head)?;
        let index = head
            .get(HEADER_LEN..HEADER_LEN + index_len)
            .ok_or(Error::Truncated("index"))?;
        let index_sha: [u8; 16] = head[16..32].try_into().unwrap();
        let body_sha: [u8; 32] = head[32..64].try_into().unwrap();
        if Sha256::digest(index)[..16] != index_sha {
            return Err(Error::Format("index checksum mismatch".into()));
        }
        let mut pos = 0;
        let mut strs = [const { String::new() }; 4];
        for s in &mut strs {
            let n = *index.get(pos).ok_or(Error::Truncated("index string"))? as usize;
            let b = index
                .get(pos + 1..pos + 1 + n)
                .ok_or(Error::Truncated("index string"))?;
            *s = String::from_utf8(b.to_vec())
                .map_err(|_| Error::Format("index string not UTF-8".into()))?;
            pos += 1 + n;
        }
        let [words_source, words_target, model, versification] = strs;
        let head_len = (HEADER_LEN + index_len) as u64;
        let mut at = head_len;
        let nbooks = varint::get(index, &mut pos, "book count")?;
        let mut books = Vec::new();
        for _ in 0..nbooks {
            let key: [u8; 3] = index
                .get(pos..pos + 3)
                .ok_or(Error::Truncated("book code"))?
                .try_into()
                .unwrap();
            pos += 3;
            let nch = varint::get(index, &mut pos, "chapter count")?;
            let mut chapters = Vec::new();
            for _ in 0..nch {
                let number = varint::get(index, &mut pos, "chapter number")?;
                let number =
                    u16::try_from(number).map_err(|_| Error::Format("chapter number".into()))?;
                let verses = varint::get(index, &mut pos, "verse count")? as u32;
                let bytes = varint::get(index, &mut pos, "chapter length")?;
                chapters.push(Chapter {
                    number,
                    verses,
                    range: at..at + bytes,
                });
                at += bytes;
            }
            books.push(Book {
                key: BookKey::new(key),
                chapters,
            });
        }
        let parent = if generation > 0 {
            let p: [u8; 16] = index
                .get(pos..pos + 16)
                .ok_or(Error::Truncated("parent pack id"))?
                .try_into()
                .unwrap();
            pos += 16;
            Some(p)
        } else {
            None
        };
        if pos != index.len() {
            return Err(Error::Format(format!(
                "{} stray bytes after the index",
                index.len() - pos
            )));
        }
        Ok(Index {
            schema,
            meta: Meta {
                words_source,
                words_target,
                model,
                versification,
            },
            lineage: Lineage { generation, parent },
            books,
            head_len,
            body_len: body_len as u64,
            index_sha,
            body_sha,
            id: Sha256::digest(&head[..HEADER_LEN])[..16]
                .try_into()
                .unwrap(),
        })
    }

    fn chapters_of(&self, a: &Address) -> Result<(&Book, &[Chapter])> {
        let book = self
            .books
            .iter()
            .find(|b| b.key == a.book)
            .ok_or_else(|| Error::Address(format!("no book {} in this pack", a.book)))?;
        let chs = match a.chapter {
            None => &book.chapters[..],
            Some(c) => {
                let i = book
                    .chapters
                    .iter()
                    .position(|ch| ch.number == c)
                    .ok_or_else(|| {
                        Error::Address(format!("no chapter {} {c} in this pack", a.book))
                    })?;
                &book.chapters[i..=i]
            }
        };
        Ok((book, chs))
    }

    /// The one contiguous byte range that answers `a` (a book's chapters are adjacent).
    pub fn range(&self, a: &Address) -> Result<Range<u64>> {
        let (_, chs) = self.chapters_of(a)?;
        Ok(chs[0].range.start..chs[chs.len() - 1].range.end)
    }

    /// Decodes the bytes of [`Index::range`] and keeps what `a` asks for:
    /// every row, one verse, or one verse's links touching target word `wN`.
    pub fn decode(&self, a: &Address, bytes: &[u8]) -> Result<Vec<Row>> {
        let (book, chs) = self.chapters_of(a)?;
        let mut rows = Vec::new();
        let mut pos = 0;
        for ch in chs {
            let end = pos + (ch.range.end - ch.range.start) as usize;
            for _ in 0..ch.verses {
                let row = decode_row(bytes, &mut pos, book.key, ch.number, false)?;
                if a.verse.is_none_or(|v| v == row.verse.verse) {
                    rows.push(row);
                }
            }
            if pos != end {
                return Err(Error::Format(format!(
                    "{} {}: rows do not fill the chapter's range",
                    book.key, ch.number
                )));
            }
        }
        if let Some(v) = a.verse
            && rows.is_empty()
        {
            return Err(Error::Address(format!(
                "no verse {} {}:{v} in this pack",
                book.key,
                a.chapter.unwrap_or(0)
            )));
        }
        if let Some(w) = a.word {
            for r in &mut rows {
                r.links.retain(|l: &Link| l.tgt == Some(w));
            }
        }
        Ok(rows)
    }
}

/// (schema, generation, index length, body length).
fn parse_header(h: &[u8]) -> Result<(u16, u16, usize, usize)> {
    if h.len() < HEADER_LEN {
        return Err(Error::Truncated("header"));
    }
    if &h[..4] != MAGIC {
        return Err(Error::Magic);
    }
    let schema = u16::from_le_bytes([h[4], h[5]]);
    if schema != SCHEMA {
        return Err(Error::Schema(schema));
    }
    let generation = u16::from_le_bytes([h[6], h[7]]);
    let index_len = u32::from_le_bytes(h[8..12].try_into().unwrap()) as usize;
    let body_len = u32::from_le_bytes(h[12..16].try_into().unwrap()) as usize;
    Ok((schema, generation, index_len, body_len))
}

/// A pack opened over a [`Source`]: the index in memory, rows on demand.
pub struct Reader<S: Source> {
    pub index: Index,
    source: S,
    /// Bytes `open` read (header + index).
    pub open_bytes: u64,
}

impl<S: Source> Reader<S> {
    /// Reads the header and the index; nothing of the body.
    pub fn open(mut source: S) -> Result<Self> {
        let header = source.read_at(0, HEADER_LEN)?;
        let head_len = Index::head_len(&header)?;
        let mut head = header;
        head.extend(source.read_at(HEADER_LEN as u64, head_len - HEADER_LEN)?);
        let index = Index::parse(&head)?;
        Ok(Reader {
            index,
            source,
            open_bytes: head_len as u64,
        })
    }

    pub(crate) fn source_read(&mut self, offset: u64, len: usize) -> Result<Vec<u8>> {
        self.source.read_at(offset, len)
    }

    /// Links for `MAT`, `MAT 1`, `MAT 1:3` or `MAT 1:3 w4`.
    pub fn read(&mut self, address: &str) -> Result<Answer> {
        let a = Address::parse(address)?;
        let r = self.index.range(&a)?;
        let bytes = self.source.read_at(r.start, (r.end - r.start) as usize)?;
        let rows = self.index.decode(&a, &bytes)?;
        Ok(Answer {
            rows,
            bytes_read: bytes.len() as u64,
        })
    }
}
