//! Language-agnostic scripture-content analysis.
//!
//! This crate owns evidence and judgment, not USFM parsing, source mapping,
//! I/O, or resident caches. Producers enter through [`ProjectedBook`].

mod alignment;
mod codec;
mod corpus;
pub mod hygiene;
mod input;
pub mod judge;
pub mod messages;
pub mod names;
mod pass;
pub mod presence;
pub mod project;
pub mod proportionality;
pub mod sites;
pub mod source_copy;
pub mod substrate;
pub mod typos;
pub mod unicode;
pub mod words;

pub use alignment::{AlignedSide, AlignedUnit, Alignment, AlignmentFact, Crosswalk, align};
pub use codec::{
    Anchor, CodecError, ConventionDigest, FindingFlags, FindingKind, HygieneClass, HygieneDigest,
    HygieneSite, PackedFinding, Placement, PresenceDigest, PresenceKind, ProportionalityDigest,
    QuantizedDeviation, RECORD_BOOK_INDEX_OFFSET, RECORD_BOOK_SCOPE_OFFSET, RECORD_CODE_OFFSET,
    RECORD_FLAGS_OFFSET, RECORD_FROM_OFFSET, RECORD_LEN, RECORD_PROJECT_SCOPE_OFFSET,
    RECORD_TO_OFFSET, Reasons, RuleCode, SourceCopyDigest,
};
pub use corpus::layout;
pub use corpus::{
    Check, CoordinateSpace, CorpusBook, CorpusSnapshot, CorpusWireError, DIRECTORY_ENTRY_BYTES,
    DIRECTORY_ID_OFFSET, FLAG_UTF16, FORMAT_VERSION, FindingCode, HEADER_BYTES, ID_PREFIX_BYTES,
    MAGIC, PATTERN_ROW_LEN, PublicationBook, SECTION_ALIGNMENT, SnapshotId,
    encode_to_corpus_buffer, finding_codes, generated_reader_ts,
};
pub use input::{
    BookIndex, BookKey, Chapter, Corpus, InputError, ProjectedBook, TextRange, Verse, VerseKey,
    validate,
};
pub use judge::{
    BandStep, Channel, Channels, Cluster, DoublesPolicy, Explained, JudgingConfig, LetterRoster,
    Pattern, PatternIndex, PatternKey, Side, Staircase, TerminalCount, TerminalTable, Usual,
    books_touched, merged_follows,
};
pub use pass::{
    ChapterInput, ChapterKey, ChapterObs, ChapterPass, CorpusTotals, Findings, PublicationParts,
    SchemaStamp, analyze, analyze_paired, analyze_with, for_each_chapter,
};
pub use presence::PresenceRow;
pub use project::{ProjectFinding, ProjectKey, ProjectMember, QuoteGroup, QuotePlacement};
pub use proportionality::{
    LengthConfig, Paired, PairedBook, ProjectSpread, ProportionalityConfig, SourceCopyConfig,
    SourceLengths, SourceVerse, TargetLengths, judge_lengths, judge_paired, source_lengths,
};
pub use sites::Site;
pub use source_copy::{SourceCopyRow, SourceWords};
pub use substrate::{
    BookAggregate, Case, ChapterRow, Edge, Facing, FollowCounts, FollowKey, OuterClass, PairKey,
    RUN_BUCKETS, RunLengths, ScalarKey, Substrate, VerseLength,
};
pub use words::{
    Before, DoubleCount, DoubleTally, DoubleTotal, Form, Gap, MovedWords, RunTally, WordAggregate,
    WordCount, WordRow, WordTally, WordTotal, WordTotals, WordVerdicts, Words,
};

/// The product pass: hygiene's byte sweeps, the substrate walk, and the word
/// walk over the same chapters, judged into one span-ordered row set per book.
///
/// Its config is `((), JudgingConfig, JudgingConfig)`. `Substrate` and `Words`
/// judge under the same struct, so a host places the same `Copy` value in both
/// slots; sharing one config across passes without the copy is later plumbing.
pub type Brigade = (hygiene::HygieneBytes, substrate::Substrate, words::Words);
