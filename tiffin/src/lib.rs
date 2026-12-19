//! tiffin — one read API over scripture resources. SQL finds, tiffin and onion shape.
//!
//! ```text
//! Library::open(conn)?.install("en_bsb", &Container::read(dir)?, sha)?
//! library.bible("en_bsb")?.passage_str("MAT 4:1-11; MRK 1:12-13; LUK 4:1-13")?
//!     → 3 pieces: Whole, Whole, Whole; each span(), usfm(), text(), blocks(), html(), usj()
//! library.install_notes("tyndale", &parts, sha)?            parts: tiffin-prep's output
//! library.notes("tyndale")?.at_str("GEN 1:5")?             → every note touching 1:5; markdown(), html(), text()
//! library.notes("tyndale")?.article("AdamAndEve")?         → Some(Article { title, usfm, refs, further })
//! ```
//!
//! The library format, the views and the CLI: `README.md`.

mod container;
#[cfg(feature = "sqlite")]
mod library;
#[cfg(feature = "menu")]
pub mod menu;
pub mod notes;
pub mod pack;
mod piece;
mod query;
mod read;
pub mod shelf;
mod snippet;
mod sql;
mod text;

pub use container::{Container, Limits, copyright, sha256};
pub use read::apparatus::{Apparatus, Reading, ReadingKind};
pub use read::lexicon::LexiconEntry;
pub use read::notes::{Entry, Listing, Note, NotesInstalled, RefKind};
pub use read::study::{WordArticle, WordStudy};
pub use read::words::{Match, Target, Word, json as words_json, strong_key};
pub use read::{Installed, Resource, Verse};
pub use shelf::Shelf;

/// The library format's version; `tiffin` table, key `schema`.
pub const SCHEMA_VERSION: i64 = 3;
#[cfg(feature = "sqlite")]
pub use library::{Bible, BookFile, Library, Notes};
#[cfg(feature = "menu")]
pub use menu::{Entry as MenuEntry, Menu, State};
pub use piece::{Found, Passage, Piece, Span};
#[cfg(feature = "sqlite")]
pub use rusqlite;
pub use snippet::{snippet, snippet_hit};
pub use sql::Value;
pub use text::{Preset, text};
pub use usfm_onion::blocks::{Block, Blocks, Show};
pub use usfm_onion::{Action, Filter};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Sql(String),
    Reference(reference::Error),
    NoResource(String),
    /// The resource is installed but lacks the part asked for: "bible" or "notes".
    NoPart {
        id: String,
        part: &'static str,
    },
    NoBooks,
    DuplicateBook {
        book: mise::books::BookKey,
        paths: [String; 2],
    },
    NotUtf8(String),
    Schema {
        found: i64,
    },
    /// A prebuilt of another schema: install the resource's zip instead.
    PrebuiltSchema {
        found: i64,
    },
    Prebuilt(String),
    /// Text deflated for storage did not inflate back to the same bytes; nothing was installed.
    Stored(String),
    Io(String),
    TooLarge(&'static str),
    Zip(&'static str),
    /// What [`notes::problems`] found; nothing was installed.
    Notes(Vec<notes::Problem>),
    /// The bytes aren't the ones the listing promised.
    Sha256 {
        expected: String,
        found: String,
    },
    /// A search query a shelf can't match (`NEAR`, a column filter, `^`) or can't parse.
    Query(String),
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Error::Sql(message) => write!(f, "sqlite: {message}"),
            Error::Reference(error) => {
                write!(f, "reference: {:?} at byte {}", error.kind, error.at)
            }
            Error::NoResource(id) => write!(f, "no resource is installed as {id}"),
            Error::NoPart { id, part } => write!(f, "{id} is installed without {part}"),
            Error::NoBooks => write!(f, "no USFM file has a book's \\id"),
            Error::DuplicateBook { book, paths } => write!(
                f,
                "{} is in both {} and {}",
                String::from_utf8_lossy(&book.as_bytes()),
                paths[0],
                paths[1]
            ),
            Error::NotUtf8(path) => write!(f, "{path} is not UTF-8"),
            Error::Schema { found } => {
                write!(
                    f,
                    "the library is schema {found}; this tiffin reads up to {}",
                    SCHEMA_VERSION
                )
            }
            Error::PrebuiltSchema { found } => write!(
                f,
                "the prebuilt is schema {found}; this tiffin installs schema {} prebuilts: install the zip",
                SCHEMA_VERSION
            ),
            Error::Prebuilt(message) => write!(f, "prebuilt: {message}"),
            Error::Stored(what) => {
                write!(f, "{what} did not read back as written; nothing installed")
            }
            Error::Notes(problems) => {
                write!(f, "{} problems, nothing installed", problems.len())?;
                for p in problems.iter().take(10) {
                    write!(f, "\n  {}: {}", p.at, p.what)?;
                }
                Ok(())
            }
            Error::Io(message) => write!(f, "{message}"),
            Error::TooLarge(what) => write!(f, "too large: {what}"),
            Error::Zip(message) => write!(f, "zip: {message}"),
            Error::Query(message) => write!(f, "query: {message}"),
            Error::Sha256 { expected, found } => {
                write!(f, "sha256 is {found}, not the expected {expected}")
            }
        }
    }
}

impl std::error::Error for Error {}
