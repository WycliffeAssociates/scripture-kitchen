//! Stored USFM: a book deflated per chapter, read back by byte range.
//!
//! ```text
//! write(db, "en_bsb", Part::Bible, "MAT", usfm)   → chunks 0 (before \c 1), 1 (\c 1 …), …, 28
//! read(db, "en_bsb", Part::Bible, "MAT", 9617..11420)
//!                                                 → inflates the chunks covering the range, slices
//! ```
//!
//! Offsets are always the uncompressed book's: toc and items never see a chunk.

use core::ops::Range;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use usfm_onion::{TokenKind, lex};

use crate::Error;
use crate::sql::{Driver, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    Bible,
    Notes,
}

impl Part {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Part::Bible => "bible",
            Part::Notes => "notes",
        }
    }
}

/// zlib level 6, inflated again and compared before it is kept: a mismatch
/// fails the install rather than storing text that reads back wrong.
pub(crate) fn deflate(bytes: &[u8], what: &str) -> Result<Vec<u8>, Error> {
    let deflated = miniz_oxide::deflate::compress_to_vec_zlib(bytes, 6);
    if inflate(&deflated)? != bytes {
        return Err(Error::Stored(what.to_owned()));
    }
    Ok(deflated)
}

pub(crate) fn inflate(bytes: &[u8]) -> Result<Vec<u8>, Error> {
    miniz_oxide::inflate::decompress_to_vec_zlib(bytes)
        .map_err(|_| Error::Sql("a stored chunk does not inflate".into()))
}

/// 0, then where each `\c` starts.
pub(crate) fn chunk_starts(usfm: &str) -> Vec<usize> {
    let mut starts = vec![0];
    for token in lex(usfm) {
        if matches!(token.kind(), TokenKind::Marker { nested: false })
            && usfm[token.start as usize..token.end() as usize].trim() == "\\c"
            && token.start > 0
        {
            starts.push(token.start as usize);
        }
    }
    starts
}

pub(crate) fn delete(db: &dyn Driver, id: &str, part: Part, book: &str) -> Result<(), Error> {
    db.run(
        "DELETE FROM chunks WHERE resource = ?1 AND part = ?2 AND book = ?3",
        &[id.into(), part.name().into(), book.into()],
    )
}

pub(crate) fn write(
    db: &dyn Driver,
    id: &str,
    part: Part,
    book: &str,
    usfm: &[u8],
    starts: &[usize],
) -> Result<(), Error> {
    delete(db, id, part, book)?;
    for (chunk, &start) in starts.iter().enumerate() {
        let end = starts.get(chunk + 1).copied().unwrap_or(usfm.len());
        db.run(
            "INSERT INTO chunks (resource, part, book, chunk, start, end, data)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            &[
                id.into(),
                part.name().into(),
                book.into(),
                (chunk as i64).into(),
                (start as i64).into(),
                (end as i64).into(),
                Value::Blob(deflate(
                    &usfm[start..end],
                    &format!("{book} chunk {chunk}"),
                )?),
            ],
        )?;
    }
    Ok(())
}

/// Inflated chunks kept for the reads of one call: a passage's head and body,
/// a verse's notes, a search's hits. Dropped when the library's write
/// generation moves past the one they were read at.
pub(crate) struct Cache<'l> {
    written: &'l Cell<u64>,
    seen: Cell<u64>,
    chunks: RefCell<Vec<Held>>,
}

type Key = (String, Part, String, i64);
type Held = (Key, Range<usize>, Rc<Vec<u8>>);

impl<'l> Cache<'l> {
    pub(crate) fn new(written: &'l Cell<u64>) -> Cache<'l> {
        Cache {
            written,
            seen: Cell::new(written.get()),
            chunks: RefCell::default(),
        }
    }

    /// The book's bytes in `range`, as UTF-8.
    pub(crate) fn read(
        &self,
        db: &dyn Driver,
        id: &str,
        part: Part,
        book: &str,
        range: Range<usize>,
    ) -> Result<String, Error> {
        let mut out = Vec::with_capacity(range.len());
        let mut at = range.start;
        while at < range.end {
            let (from, bytes) = self.chunk(db, id, part, book, at)?;
            let take = (range.end - from).min(bytes.len());
            if at - from >= take {
                break;
            }
            out.extend_from_slice(&bytes[at - from..take]);
            at = from + take;
        }
        String::from_utf8(out).map_err(|_| Error::NotUtf8(book.to_owned()))
    }

    /// The chunk holding byte `at`: where it starts, and its bytes.
    fn chunk(
        &self,
        db: &dyn Driver,
        id: &str,
        part: Part,
        book: &str,
        at: usize,
    ) -> Result<(usize, Rc<Vec<u8>>), Error> {
        if self.seen.get() != self.written.get() {
            self.chunks.borrow_mut().clear();
            self.seen.set(self.written.get());
        }
        if let Some((_, range, bytes)) = self.chunks.borrow().iter().find(|(key, range, _)| {
            key.0 == id && key.1 == part && key.2 == book && range.contains(&at)
        }) {
            return Ok((range.start, bytes.clone()));
        }
        let rows = db.rows(
            "SELECT chunk, start, end, data FROM chunks
             WHERE resource = ?1 AND part = ?2 AND book = ?3 AND start <= ?4 AND end > ?4",
            &[
                id.into(),
                part.name().into(),
                book.into(),
                (at as i64).into(),
            ],
        )?;
        let Some(mut row) = rows.into_iter().next() else {
            return Ok((at, Rc::new(Vec::new())));
        };
        let chunk = row[0].int().unwrap_or(0);
        let start = row[1].int().unwrap_or(0) as usize;
        let end = row[2].int().unwrap_or(0) as usize;
        let data = core::mem::replace(&mut row[3], Value::Null)
            .into_blob()
            .unwrap_or_default();
        let bytes = Rc::new(inflate(&data)?);
        let mut chunks = self.chunks.borrow_mut();
        if chunks.len() >= 16 {
            chunks.remove(0);
        }
        chunks.push((
            (id.to_owned(), part, book.to_owned(), chunk),
            start..end,
            bytes.clone(),
        ));
        Ok((start, bytes))
    }
}
