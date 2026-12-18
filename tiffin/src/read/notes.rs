//! Notes read back without SQL: the types the library and the shelf return,
//! and the rules for which items a reference touches.
//!
//! ```text
//! bounds(GEN 1)            → ((1, 0), (1, 31))     a chapter runs from its title to its last verse
//! reference(GEN, (0,0), (50,26)) → GEN              bounds read back
//! touches(GEN 1:5, item 1:1-2:3) → true
//! ```

use mise::books::BookKey;
use reference::{Address, Point, Reference};

use crate::notes::{self, Scope};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotesInstalled {
    pub books: Vec<BookKey>,
    pub items: usize,
    pub articles: usize,
    pub links: usize,
}

/// One item read back: its place, its typed fields, and its body as USFM.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub book: BookKey,
    pub scope: Scope,
    pub chapter: u16,
    /// 0 for an intro, and for a title's note.
    pub verse: u16,
    pub to: Option<(u16, u16)>,
    pub id: Option<String>,
    pub quote: Option<String>,
    pub occurrence: Option<String>,
    pub support: Option<String>,
    pub heading: Option<String>,
    /// A JSON object: what the source had that the vocabulary doesn't.
    pub fields: Option<String>,
    pub usfm: String,
}

impl Note {
    pub fn markdown(&self) -> String {
        notes::markdown(&self.usfm)
    }

    pub fn html(&self) -> String {
        notes::html(&self.usfm)
    }

    pub fn text(&self) -> String {
        notes::text(&self.usfm)
    }

    /// The words around the query's first hit in the body (heading if none),
    /// the hit in `[…]`.
    pub fn snippet(&self, query: &str) -> String {
        let text = self.text();
        crate::snippet_hit(&text, query, 12)
            .or_else(|| crate::snippet_hit(self.heading.as_deref()?, query, 12))
            .unwrap_or_else(|| crate::snippet(&text, query, 12))
    }
}

/// One line of a resource's contents: a place and how many items it has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub book: BookKey,
    pub scope: Scope,
    pub chapter: u16,
    pub verse: u16,
    pub notes: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefKind {
    /// The article is about the passage.
    Refs,
    /// The article sends a reader there.
    Further,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    pub key: String,
    pub title: String,
    pub kind: RefKind,
}

pub(crate) fn scope_name(scope: Scope, verse: u16) -> &'static str {
    match scope {
        Scope::BookIntro => "intro",
        Scope::ChapterIntro => "chapter",
        Scope::Verse if verse == 0 => "title",
        Scope::Verse => "verse",
    }
}

pub(crate) fn scope_of(name: &str) -> Scope {
    match name {
        "intro" => Scope::BookIntro,
        "chapter" => Scope::ChapterIntro,
        _ => Scope::Verse,
    }
}

/// The last verse canon knows for the chapter (eng, then org), else 999.
pub(crate) fn last_verse(book: BookKey, chapter: u16) -> u16 {
    ["eng", "org"]
        .into_iter()
        .find_map(|name| canon::scheme(name)?.last_verse(book, chapter))
        .unwrap_or(999)
}

pub(crate) fn last_chapter(book: BookKey) -> u16 {
    ["eng", "org"]
        .into_iter()
        .find_map(|name| canon::scheme(name)?.chapters(book))
        .unwrap_or(999)
}

/// A reference's first and last (chapter, verse): a chapter runs from its
/// title, verse 0, to its last verse; an intro is (0, 0).
pub(crate) fn bounds(reference: &Reference) -> Option<((u16, u16), (u16, u16))> {
    let book = reference.book;
    Some(match reference.address {
        Address::Intro => ((0, 0), (0, 0)),
        Address::Book => {
            let last = last_chapter(book);
            ((0, 0), (last, last_verse(book, last)))
        }
        Address::Chapters { from, to } => ((from, 0), (to, last_verse(book, to))),
        Address::Verses { from, to } => ((from.chapter, from.verse), (to.chapter, to.verse)),
    })
}

/// [`bounds`] read back: the whole book is `Book` again, a whole chapter run
/// `Chapters`.
pub(crate) fn reference(book: BookKey, from: (u16, u16), to: (u16, u16)) -> Reference {
    let last = last_chapter(book);
    let address = if from == (0, 0) && to == (0, 0) {
        Address::Intro
    } else if from == (0, 0) && to == (last, last_verse(book, last)) {
        Address::Book
    } else if from.1 == 0 && to.1 == last_verse(book, to.0) {
        Address::Chapters {
            from: from.0,
            to: to.0,
        }
    } else {
        Address::Verses {
            from: Point::verse(from.0, from.1),
            to: Point::verse(to.0, to.1),
        }
    };
    Reference { book, address }
}

/// Whether an item at `scope`, `from` to `to`, is one [`Notes::at`] returns
/// for the reference: a verse range the items overlapping it, a chapter its
/// intro, title and notes, a book everything, an intro the book intro.
///
/// [`Notes::at`]: crate::Notes::at
pub(crate) fn touches(
    reference: &Reference,
    scope: &str,
    from: (u16, u16),
    to: (u16, u16),
) -> bool {
    match reference.address {
        Address::Book => true,
        Address::Intro => scope == "intro",
        Address::Chapters {
            from: low,
            to: high,
        } => scope != "intro" && from.0 <= high && to.0 >= low,
        Address::Verses {
            from: low,
            to: high,
        } => {
            matches!(scope, "title" | "verse")
                && from <= (high.chapter, high.verse)
                && to >= (low.chapter, low.verse)
        }
    }
}
