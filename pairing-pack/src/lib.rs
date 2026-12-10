//! The pairing pack (`.word-alignment`): one binary file per text pair and model
//! version, the word links between them in BCV order behind a small index,
//! read lazily by address (`MAT 1:3`, `MAT 1`, `MAT 1:3 w4`), and the overlay
//! a host writes its vetting into. The server's aligner job writes packs
//! (`pairing-pack-build`); the device reads them and edits on top. See
//! `README.md` for the byte layout.

pub mod address;
pub mod edit;
pub mod hash;
pub mod pack;
#[cfg(feature = "pairing-align")]
mod pairing_align;
pub mod read;
pub mod tokenize;
pub mod validate;
mod varint;

pub use address::{Address, VerseRef};
pub use edit::{
    Compacted, Overlaid, Overlay, OverlayMeta, apply, compact, fresh, merge, pack_id,
    replace_chapter,
};
pub use hash::{hex, unhex, verse_hash};
pub use pack::{
    Lineage, Link, Meta, Row, SOURCE_SCHEME, SourceId, Status, dequantise, quantise, write,
};
pub use read::{Answer, FileSource, FnSource, Index, MemSource, Reader, Source};
pub use tokenize::{Tokens, WORDS_VERSION, tokenize};
pub use validate::{Report, Texts, validate};

/// Everything that can go wrong opening, reading or writing a pack.
#[derive(Debug)]
pub enum Error {
    /// The file does not start with `ALPK`.
    Magic,
    /// A schema version this reader does not know.
    Schema(u16),
    /// The bytes end before a field does.
    Truncated(&'static str),
    /// A field holds a value the format does not allow.
    Format(String),
    /// An address that does not parse, or names nothing in the pack.
    Address(String),
    /// A verse is longer than a u16 span can say (65,535 UTF-16 code units).
    TooLong,
    Io(std::io::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Magic => f.write_str("not an alignment pack (no ALPK magic)"),
            Error::Schema(v) => write!(f, "unknown schema version {v}"),
            Error::Truncated(what) => write!(f, "truncated in {what}"),
            Error::Format(m) => f.write_str(m),
            Error::Address(m) => write!(f, "address: {m}"),
            Error::TooLong => f.write_str("verse longer than 65,535 UTF-16 code units"),
            Error::Io(e) => write!(f, "io: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;
