//! mise — the prep both engines share, and nothing else.
//!
//! ```text
//! mise::address Address::Verses { from, to }      a place no text owns
//!
//! mise::books   BOOK_CODES[0] == b"GEN"          the spec's 116 identifiers
//!               BookKey::new(*b"MRK")            three bytes of book identity
//!               canonical_rank(key) == 40        its place in spec order
//!
//! mise::utf16   utf16_index(bytes).to_byte(11)   byte ↔ utf16, string present
//!               utf16_table(bytes).to_utf16(16)  byte → utf16, string gone
//!
//! mise::unicode class_of('\u{0301}').is_glue()   one u16 of bits per scalar
//!
//! mise::extensions parse_markers_ext(text)     markers.ext → CustomMarker list
//!
//! mise::lemma   fold_lemma("Θεὸς", Fold::Key)  "θεο\u{301}σ": fold_lemma/1
//!
//! mise::words   for_each_word("don't, go", f)  f(0, 5), f(7, 9): words/1
//! ```
//!
//! Zero dependencies, in or out of the workspace: this is the leaf
//! `usfm_onion` and `sous-core` may both reach for without reaching for each
//! other. Only three kinds of thing belong — standard-derived data tables,
//! borrow-free data structures, and a versioned text rule crates must agree on
//! bit for bit — and only when more than one crate needs them.
//! The scope rule and what it excludes: `mise/README.md`.

pub mod address;
pub mod books;
pub mod extensions;
pub mod lemma;
pub mod unicode;
pub mod utf16;
pub mod words;
