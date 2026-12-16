//! CrossWire SWORD Bible modules as USFM.
//!
//! ```text
//! let ot = Module::open(root, "LXX")?.testament(Side::Ot)?;
//! ot.verse(GEN, 1, 1)   ->  \v 1 \w ἐν|strong="G1722" x-morph="P"\w* \w ἀρχῇ|…
//! ot.books("LXX", |_, _| None)
//!                       ->  [Book { code: GEN, text: 1, usfm: "\id GEN LXX\n\usfm 3.1\n…" }, …]
//! ```
//!
//! What is read, dropped and refused: `README.md`.

pub mod conf;
pub mod osis;
pub mod places;
mod slot;
mod usfm;
pub mod ztext;

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use canon::{BookKey, Scheme};

pub use conf::Conf;
pub use places::Place;
use slot::{Reader, Slot};
pub use usfm::Book;

#[derive(Debug)]
pub enum Error {
    Io(PathBuf, io::Error),
    /// No `.conf` under `mods.d` names this module.
    NoModule(String),
    /// A module kind this crate doesn't read: `("ModDrv", "RawText")`.
    Unsupported(&'static str, String),
    /// Files that contradict themselves.
    Corrupt(String),
    /// An OSIS book id canon doesn't know.
    UnknownBook(String),
    /// Text with no chapter headings to number it by.
    NoHeadings,
    /// A slot the headings leave without an address.
    Unplaced {
        slot: usize,
    },
    /// A scheme that counts a different number of slots than the module has.
    SlotCount {
        scheme: usize,
        module: usize,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(path, e) => write!(f, "{}: {e}", path.display()),
            Error::NoModule(name) => write!(f, "no module {name} in mods.d"),
            Error::Unsupported(key, value) => write!(f, "{key}={value} is not supported"),
            Error::Corrupt(what) => f.write_str(what),
            Error::UnknownBook(id) => write!(f, "unknown OSIS book {id:?}"),
            Error::NoHeadings => {
                f.write_str("no chapter headings; number the slots by a scheme instead")
            }
            Error::Unplaced { slot } => write!(f, "slot {slot} follows no chapter heading"),
            Error::SlotCount { scheme, module } => {
                write!(
                    f,
                    "the scheme counts {scheme} slots, the module has {module}"
                )
            }
        }
    }
}

impl std::error::Error for Error {}

/// Which of a module's two file sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Ot,
    Nt,
}

/// An installed zText module: its `.conf`, and where its data is.
#[derive(Debug)]
pub struct Module {
    pub conf: Conf,
    data: PathBuf,
}

impl Module {
    /// `root` holds `mods.d/` and `modules/`; `name` is the `.conf`'s `[section]`, in any case.
    pub fn open(root: &Path, name: &str) -> Result<Module, Error> {
        let mods = root.join("mods.d");
        let io = |e| Error::Io(mods.clone(), e);
        for entry in std::fs::read_dir(&mods).map_err(io)? {
            let path = entry.map_err(io)?.path();
            if path.extension().is_none_or(|ext| ext != "conf") {
                continue;
            }
            let bytes = std::fs::read(&path).map_err(|e| Error::Io(path.clone(), e))?;
            let conf = Conf::parse(&String::from_utf8_lossy(&bytes));
            if conf.name.eq_ignore_ascii_case(name) {
                let data = root.join(conf.data_path()?);
                return Ok(Module { conf, data });
            }
        }
        Err(Error::NoModule(name.to_owned()))
    }

    /// One testament, its slots numbered by the module's own chapter headings.
    pub fn testament(&self, side: Side) -> Result<Testament, Error> {
        let texts = self.texts(side)?;
        let places = places::by_headings(&texts, |id| self.book(id))?;
        Ok(Testament::new(texts, &places))
    }

    /// One testament, its slots numbered by `scheme`'s counts for `books`, in that order.
    pub fn testament_by(
        &self,
        side: Side,
        scheme: &Scheme,
        books: &[BookKey],
    ) -> Result<Testament, Error> {
        let texts = self.texts(side)?;
        let places = places::by_scheme(scheme, books)?;
        if places.len() != texts.len() {
            return Err(Error::SlotCount {
                scheme: places.len(),
                module: texts.len(),
            });
        }
        Ok(Testament::new(texts, &places))
    }

    fn texts(&self, side: Side) -> Result<Vec<String>, Error> {
        self.conf.check()?;
        ztext::read(
            &self.data,
            match side {
                Side::Ot => "ot",
                Side::Nt => "nt",
            },
        )
    }

    /// A Septuagint's `Esth` and `Dan` are the Greek books.
    fn book(&self, osis: &str) -> Option<BookKey> {
        let greek = match osis {
            "Esth" => "EsthGr",
            "Dan" => "DanGr",
            other => other,
        };
        let lxx = self.conf.get("Versification") == Some("LXX");
        canon::book_from_osis(if lxx { greek } else { osis })
    }
}

/// One testament's text, every slot with its place.
#[derive(Debug)]
pub struct Testament {
    slots: Vec<(Place, Slot)>,
}

impl Testament {
    fn new(texts: Vec<String>, places: &[Option<Place>]) -> Testament {
        let mut reader = Reader::default();
        let mut book = None;
        let slots = texts
            .iter()
            .zip(places)
            .filter_map(|(text, place)| {
                let place = (*place)?;
                if book.replace(place.book) != Some(place.book) {
                    reader.reset();
                }
                Some((place, reader.slot(place, text)))
            })
            .filter(|(_, slot)| !slot.is_empty())
            .collect();
        Testament { slots }
    }

    /// One verse's `\v` line from the main text; a joined verse is several lines.
    pub fn verse(&self, book: BookKey, chapter: u16, verse: u16) -> Option<String> {
        let at = Place {
            book,
            chapter,
            verse,
        };
        let (_, slot) = self.slots.iter().find(|(place, _)| *place == at)?;
        usfm::verse(verse, slot, 1)
    }

    /// Every book with text, in the module's order, a second text after its first.
    ///
    /// `id` follows the code on every `\id` line. `label(book, text)` follows it and the title in
    /// parentheses: `Some("Theodotion")` for the second text of Daniel.
    pub fn books(&self, id: &str, label: impl Fn(BookKey, u8) -> Option<String>) -> Vec<Book> {
        self.slots
            .chunk_by(|(a, _), (b, _)| a.book == b.book)
            .filter(|slots| slots.iter().any(|(_, slot)| slot.has_text()))
            .flat_map(|slots| {
                let code = slots[0].0.book;
                let two = slots.iter().any(|(_, slot)| slot.has_variant(2));
                let texts: &[u8] = if two { &[1, 2] } else { &[1] };
                texts.iter().map(move |&text| (code, text, slots))
            })
            .map(|(code, text, slots)| Book {
                code,
                text,
                usfm: usfm::book(code, text, id, label(code, text).as_deref(), slots),
            })
            .collect()
    }
}
