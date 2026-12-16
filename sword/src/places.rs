//! Which verse each slot is.
//!
//! ```text
//! slot 0  ""                               None            the module
//! slot 1  <milestone …/>                   None            the testament
//! slot 2  <div type="book" osisID="Gen"…/> GEN 0:0         a book's heading
//! slot 3  <chapter osisID="Gen.1" sID=…/>  GEN 1:0         a chapter's heading
//! slot 4  <w …>ἐν</w> …                    GEN 1:1
//! ```
//!
//! A slot carries no address. `README.md` says why the headings come first and a scheme second.

use canon::{BookKey, Scheme};

use crate::Error;
use crate::osis::{Piece, pieces};

/// Chapter 0 is a book's heading, verse 0 a chapter's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub book: BookKey,
    pub chapter: u16,
    pub verse: u16,
}

/// Numbers slots by the headings among them; `code` reads an OSIS book id.
pub fn by_headings(
    slots: &[String],
    code: impl Fn(&str) -> Option<BookKey>,
) -> Result<Vec<Option<Place>>, Error> {
    let mut out = Vec::with_capacity(slots.len());
    let mut last: Option<Place> = None;
    let mut open = false;
    let mut headed = false;
    let mut text = false;
    for (slot, fragment) in slots.iter().enumerate() {
        let mut heading = None;
        let mut closes = false;
        let mut has_text = false;
        for piece in pieces(fragment) {
            match &piece {
                Piece::Text(t) => has_text |= !t.trim().is_empty(),
                Piece::Close { name } => closes |= name == "chapter",
                Piece::Open { name, .. } => {
                    let chapter = name == "chapter";
                    if !chapter && !(name == "div" && piece.attr("type") == Some("book")) {
                        continue;
                    }
                    if piece.attr("eID").is_some() {
                        closes |= chapter;
                    } else if let Some(id) = piece.attr("osisID") {
                        heading = Some(heading_place(id, chapter, &code)?);
                        headed |= chapter;
                    }
                }
            }
        }
        let place = match (heading, last) {
            (Some(new), before) => {
                let skips = before
                    .is_some_and(|b| open && b.book == new.book && new.chapter != b.chapter + 1);
                if skips {
                    return Err(Error::Unplaced { slot });
                }
                open = new.chapter > 0;
                Some(new)
            }
            (None, Some(before)) if open => Some(Place {
                verse: before.verse + 1,
                ..before
            }),
            _ => None,
        };
        if has_text && place.is_none() && headed {
            return Err(Error::Unplaced { slot });
        }
        text |= has_text;
        last = place.or(last);
        open &= !closes;
        out.push(place);
    }
    if text && !headed {
        return Err(Error::NoHeadings);
    }
    Ok(out)
}

/// `Gen` or `Gen.1`, with an optional `Bible:` before it.
fn heading_place(
    id: &str,
    chapter: bool,
    code: &impl Fn(&str) -> Option<BookKey>,
) -> Result<Place, Error> {
    let id = id.split_whitespace().next().unwrap_or("");
    let id = id.rsplit_once(':').map_or(id, |(_, id)| id);
    let (book, number) = match id.split_once('.') {
        Some((book, number)) if chapter => (book, number.parse().ok()),
        _ => (id, (!chapter).then_some(0)),
    };
    Ok(Place {
        book: code(book).ok_or_else(|| Error::UnknownBook(book.to_owned()))?,
        chapter: number.ok_or_else(|| Error::Corrupt(format!("chapter osisID {id:?}")))?,
        verse: 0,
    })
}

/// Numbers slots by a scheme's verse counts, one heading slot per book and per chapter.
pub fn by_scheme(scheme: &Scheme, books: &[BookKey]) -> Result<Vec<Option<Place>>, Error> {
    let mut out = vec![None, None];
    for &book in books {
        let counts = scheme
            .verse_counts(book)
            .ok_or_else(|| Error::UnknownBook(format!("{book} in {}", scheme.name())))?;
        out.push(Some(Place {
            book,
            chapter: 0,
            verse: 0,
        }));
        for (chapter, &verses) in (1..).zip(counts) {
            out.extend((0..=verses).map(|verse| {
                Some(Place {
                    book,
                    chapter,
                    verse,
                })
            }));
        }
    }
    Ok(out)
}
