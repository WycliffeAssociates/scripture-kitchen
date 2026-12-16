//! A lossless USFM lexer: memchr-driven scan into compact token rows.
//!
//! - [`token`] — the row format: `TokenKind`, its packed-byte mapping, the
//!   8-byte `Token`. What a binary codec or JS twin cares about.
//! - [`designator`] — reads a `Designator` span's interior; nothing else does.
//! - [`attributes`] — reads an `AttrList` span's interior, and matches
//!   attribute NAMES against the marker table.
//! - [`scanner`] — the only code that owns position.
//! - [`chunk`](crate::chunk) — the `\c` pre-scan: chunk starts + the
//!   line-ending census in one memchr pass, ahead of any lexing.
//! - [`toc`](crate::toc) — the first token CONSUMER: indexes the book code, the chapter
//!   table and the verse anchors out of an already-lexed stream, and answers
//!   "what reference is this byte".
//! - [`utf16`](crate::utf16) — the editor-wire translation layer: `byte ↔ utf16`
//!   over any one string, a stride index costing 1.6% of it. Owned by
//!   [`mise`], re-exported here.
//! - [`mask`](crate::mask) — WHICH bytes survive a `Filter`, as a range set that
//!   doubles as the offset map back to the source. Walks the CST, because
//!   "text is not verse text" is a scope fact.
//! - [`vref`](crate::vref) — a line per verse over a `Toc` and a `Mask`: the
//!   ebible-shaped renderer, bridges included. No walk of its own.
//! - [`diff`](mod@crate::diff) — the crate's first TWO-input pass: two sources
//!   cut into blocks at their `Toc` anchors, aligned by Myers, and merged back
//!   as a pure projection over byte ranges.
//! - [`wire`](mod@crate::wire) — the BOUNDARY: one parse plated into one
//!   buffer, written by a serializer generated from the same schema as the
//!   TypeScript reader that parses it. The tree is the product; blocks, lines
//!   and note interiors are projections a consumer makes for itself.
//! - [`format`](mod@crate::format) — the OPT-IN prettifier: lint's formatter-bit
//!   fixes plus the Form-channel rows, merged into one transaction of `Edit`s.
//! - [`writer`] — a new book from words, their attributes and markers by name.
//!
//! The load-bearing contract (see scanner.rs): boundary finding and
//! classification stay strictly apart, and payload interiors belong to
//! interpreters, on demand, later.

pub mod attributes;
#[cfg(feature = "blocks")]
pub mod blocks;
pub mod chunk;
pub mod cst;
pub mod designator;
pub mod diff;
pub mod edit;
#[cfg(any(feature = "usj", feature = "usx", feature = "html"))]
mod export;
pub mod extensions;
pub mod format;
#[cfg(feature = "html")]
pub mod html;
pub mod lint;
pub mod mask;
pub mod resolve;
mod scanner;
pub mod tables;
pub mod toc;
mod token;
#[cfg(feature = "usj")]
pub mod usj;
#[cfg(feature = "usx")]
pub mod usx;
/// Byte ↔ UTF-16 offsets over one string — [`mise::utf16`], re-exported so
/// onion's callers and its public API never name the leaf crate.
pub mod utf16 {
    pub use mise::utf16::{Cursor, RunWalk, Runs, STRIDE, Utf16Index, utf16_index, utf16_len};
}
pub mod vref;
pub mod wire;
pub mod writer;

pub use diff::{DecisionUnit, DiffSkeleton, MergeSide, Slot, TextDiffMode, diff, diff_with_text};
pub use edit::{Edit, SpliceEdit, apply_splices};
pub use extensions::{ExtensionOptions, Extensions, set_extensions, set_extensions_with};
pub use format::{
    CharBreaks, FormatOptions, Newline, VerseBreaks, format, format_edits, format_edits_in,
};
pub use mask::{Action, Filter, Mask, TextRule, mask};
pub use scanner::{lex, lex_general_path_only, lex_with};
pub use toc::{ChapterRow, OpenPara, Sid, Toc, VerseAnchor, VerseMember, toc};
pub use token::{Token, TokenKind};
pub use utf16::{Utf16Index, utf16_index};
// Only the iterator: `keys`/`lines`/`joined` are names a crate root should not
// own, and they read better qualified (`vref::lines(…)`).
pub use vref::{Verses, verses};
pub use writer::{Names, Refused, UnknownAttribute, UsfmWriter};
