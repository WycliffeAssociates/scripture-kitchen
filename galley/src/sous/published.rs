//! A publication as Rust structs: what [`Expediter::refresh`] holds and lends,
//! and what [`Expediter::publish`] encodes for a wasm host.
//!
//! ```text
//! let published = sous.refresh()?;
//! published.book_by_id("books/mrk.usfm")?.findings()   -> rows, spans in raw-book bytes
//! published.pattern(digest.pattern())                 -> the convention row a finding names
//! published.projects()                                -> project-level findings
//! ```
//!
//! The same rows, tables and order as the buffer: `publish` rebases each span
//! through the book's UTF-16 table and nothing else (`tests/published.rs`).
//!
//! [`Expediter::refresh`]: super::Expediter::refresh
//! [`Expediter::publish`]: super::Expediter::publish

use sous_core::{
    BookKey, Cluster, PackedFinding, Pattern, PatternIndex, ProjectFinding, SnapshotId,
    TerminalCount,
};

use crate::pantry::BookId;

/// Every Target book's findings and the corpus tables they name.
#[derive(Debug, Clone, PartialEq)]
pub struct Published {
    pub(super) snapshot: SnapshotId,
    pub(super) books: Vec<PublishedBook>,
    pub(super) patterns: Vec<Pattern>,
    pub(super) clusters: Vec<Cluster>,
    pub(super) terminals: Vec<TerminalCount>,
    pub(super) projects: Vec<ProjectFinding>,
}

impl Published {
    /// The identity a wasm host's buffer carries for the same publication.
    pub fn snapshot(&self) -> SnapshotId {
        self.snapshot
    }

    /// In `BookIndex` order: a finding's `book_idx` indexes this.
    pub fn books(&self) -> &[PublishedBook] {
        &self.books
    }

    pub fn book_by_id(&self, id: &str) -> Option<&PublishedBook> {
        self.books.iter().find(|book| book.id.as_str() == id)
    }

    pub fn patterns(&self) -> &[Pattern] {
        &self.patterns
    }

    /// The row a convention finding names.
    pub fn pattern(&self, index: PatternIndex) -> Option<&Pattern> {
        self.patterns.get(usize::from(index.get()))
    }

    pub fn clusters(&self) -> &[Cluster] {
        &self.clusters
    }

    pub fn terminals(&self) -> &[TerminalCount] {
        &self.terminals
    }

    pub fn projects(&self) -> &[ProjectFinding] {
        &self.projects
    }
}

/// One Target book's findings, spans in its raw text's bytes.
#[derive(Debug, Clone, PartialEq)]
pub struct PublishedBook {
    pub(super) id: BookId,
    pub(super) key: BookKey,
    pub(super) len: u32,
    pub(super) findings: Vec<PackedFinding>,
}

impl PublishedBook {
    pub fn id(&self) -> &BookId {
        &self.id
    }

    pub fn key(&self) -> BookKey {
        self.key
    }

    /// The raw text's length in bytes, the bound every span lies within.
    pub fn len(&self) -> u32 {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Ordered by `(from, to)`.
    pub fn findings(&self) -> &[PackedFinding] {
        &self.findings
    }
}
