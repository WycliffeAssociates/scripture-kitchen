//! Onion → Sous findings publication: the coordinate seam galley owns.
//!
//! ```text
//! publish_onion_findings(
//!     vec![OnionInputBook::new("books/mrk.usfm", "\\id MRK\n\\c 1\n\\p\n\\v 1 Jesus \\f + \\ft note\\f* wept.\n".into())],
//!     &[finding],            // projected-book UTF-8: 0..13 over "Jesus  wept.\n"
//!     &[],                   // no pattern fired
//!     &[],                   // so no cluster is listed
//!     &[],                   // and no terminal counts
//!     &[],                   // nor project findings
//!     snapshot,
//! )
//!   → SOUS corpus buffer, CoordinateSpace::Utf16
//!       directory  MRK  books/mrk.usfm  published_len 50  count 1
//!       record     from 21  to 50                        // raw-book UTF-16
//! ```
//!
//! [`publish_onion_findings`] is the COLD path, deriving mask, TOC, and UTF-16
//! index per invocation and keeping nothing; [`Expediter`] is the resident one,
//! publishing the same bytes from a Pantry's retained products. Both rebase
//! through the same core, so a projected range crossing removed markup
//! publishes the BOUNDING raw range either way. Envelope layout and coordinate
//! contract: `sous-chef/core/src/codec/README.md`.

mod expediter;
pub mod layout;
mod onion_book;
mod published;
pub mod settings;

use core::fmt;
use core::ops::Range;

use rustc_hash::FxHashSet;
use sous_core::{
    BookKey, Cluster, CodecError, CoordinateSpace, CorpusWireError, FindingKind, HygieneClass,
    InputError, PackedFinding, Pattern, ProjectFinding, PublicationBook, SnapshotId, TerminalCount,
    encode_to_corpus_buffer,
};

use crate::onion::{Filter, Mask, Utf16Index, cst, lex, mask, toc, utf16_index};
use crate::pantry::{BookId, PantryError};

pub use expediter::{Expediter, NameReport, ObservationKey};
pub use onion_book::{LocatedRange, OnionBook, SourceSpans};
pub use published::{Published, PublishedBook};
pub use settings::SousSettings;

/// `sous-messages.en.json`, the English catalog
/// `sous_core::messages::Catalog::parse` reads.
pub const EN_CATALOG: &str = include_str!("../../sous-messages.en.json");

/// One complete raw USFM book under its host id, owned for the duration of the
/// invocation.
pub struct OnionInputBook {
    id: BookId,
    source: String,
}

impl OnionInputBook {
    pub fn new(id: impl Into<BookId>, source: String) -> Self {
        Self {
            id: id.into(),
            source,
        }
    }
}

/// A projected-book span as its BOUNDING raw span, converted by `to_published`.
///
/// First retained byte through last: a span crossing removed markup stays one
/// navigation row rather than pretending the raw bytes were contiguous.
fn rebase_span(mask: &Mask, to_published: impl Fn(u32) -> u32, span: Range<u32>) -> (u32, u32) {
    if span.start == span.end {
        let at = to_published(mask.to_source(span.start));
        return (at, at);
    }
    // `end` is exclusive and char-aligned, so `end - 1` names a byte of the
    // last retained character and `+ 1` lands back on a char boundary.
    (
        to_published(mask.to_source(span.start)),
        to_published(mask.to_source(span.end - 1) + 1),
    )
}

/// The kind as the published span can honestly carry it, or `None` when it
/// cannot carry it at all. A hygiene anchor says where the run sits in one
/// contiguous piece of text, so across removed markup it becomes `Neither`
/// and no fix reads a marker as part of the run. A space run across removed
/// markup is two marker edges, onion's `trim-text-edges`, and is dropped, as
/// is a held Shift whose two capitals markup splits:
///
/// ```text
/// Jesus \f + \ft note\f* wept   projected "Jesus  wept"   no row
/// Y\f + \ft note\f*Awe          projected "YAwe"          no row
/// ```
fn restate(mask: &Mask, span: Range<u32>, kind: FindingKind) -> Option<FindingKind> {
    let split = span.start < span.end
        && mask.to_source(span.end - 1) + 1 - mask.to_source(span.start) != span.end - span.start;
    match kind {
        FindingKind::Hygiene(digest) if split => match digest.class() {
            HygieneClass::DoubleSpace
            | HygieneClass::DoubleSpaceAfterSentence
            | HygieneClass::HeldShift => None,
            _ => Some(FindingKind::Hygiene(digest.unanchored())),
        },
        kind => Some(kind),
    }
}

/// Refuses a span [`rebase_span`] cannot carry: past the projection, or
/// splitting one of its characters.
fn check_projected(projected: &str, mask: &Mask, span: Range<u32>) -> Result<(), SpanError> {
    if span.end > mask.len() {
        return Err(SpanError::OutOfBounds {
            projected_len: mask.len(),
        });
    }
    for offset in [span.start, span.end] {
        if !projected.is_char_boundary(offset as usize) {
            return Err(SpanError::NotCharBoundary { offset });
        }
    }
    Ok(())
}

/// Why one projected span is not publishable, before it names its row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SpanError {
    OutOfBounds { projected_len: u32 },
    NotCharBoundary { offset: u32 },
}

/// Rebase projected-book UTF-8 findings to raw-book UTF-16 and encode one
/// complete corpus publication in caller book order.
pub fn publish_onion_findings(
    books: Vec<OnionInputBook>,
    findings: &[PackedFinding],
    patterns: &[Pattern],
    clusters: &[Cluster],
    terminals: &[TerminalCount],
    projects: &[ProjectFinding],
    snapshot: SnapshotId,
) -> Result<Vec<u8>, PublishError> {
    struct Derived<'s> {
        key: BookKey,
        mask: Mask,
        projected: String,
        utf16: Utf16Index<'s>,
    }

    let mut derived = Vec::with_capacity(books.len());
    let mut ids = FxHashSet::with_capacity_and_hasher(books.len(), rustc_hash::FxBuildHasher);
    for (index, book) in books.iter().enumerate() {
        let bytes = book.source.as_bytes();
        let tokens = lex(&book.source);
        let tree = cst::build(&tokens);
        let toc = toc(bytes, &tokens);
        if toc.book_token.is_none() {
            return Err(PublishError::MissingBookKey { book: index });
        }
        if !ids.insert(book.id.clone()) {
            return Err(PublishError::DuplicateBookId {
                id: book.id.clone(),
            });
        }
        let mask = mask(bytes, &tokens, &tree, &Filter::verse_text());
        let projected = mask.text(bytes);
        derived.push(Derived {
            key: BookKey::new(toc.book),
            mask,
            projected,
            utf16: utf16_index(bytes),
        });
    }
    let published_lens: Vec<u32> = derived.iter().map(|book| book.utf16.len_utf16()).collect();

    let mut per_book: Vec<Vec<PackedFinding>> = (0..books.len()).map(|_| Vec::new()).collect();
    for (row, finding) in findings.iter().enumerate() {
        let index = usize::from(finding.book_idx().get());
        let Some(book) = derived.get(index) else {
            return Err(PublishError::BookIndexOutOfRange {
                row,
                index: finding.book_idx().get(),
                book_count: books.len(),
            });
        };
        let (from, to) = (finding.from(), finding.to());
        check_projected(&book.projected, &book.mask, from..to)
            .map_err(|error| PublishError::span(row, from, to, error))?;
        let Some(kind) = restate(&book.mask, from..to, finding.kind()) else {
            continue;
        };
        let (published_from, published_to) =
            rebase_span(&book.mask, |byte| book.utf16.to_utf16(byte), from..to);
        let rebased = PackedFinding::new(
            published_from,
            published_to,
            finding.book_idx(),
            kind,
            &published_lens,
        )
        .map_err(|error| PublishError::Rebase { row, error })?;
        per_book[index].push(rebased);
    }

    let sections: Vec<PublicationBook<'_>> = derived
        .iter()
        .zip(&books)
        .zip(&per_book)
        .zip(&published_lens)
        .map(|(((book, input), findings), &published_len)| {
            PublicationBook::new(book.key, input.id.as_str(), published_len, findings)
        })
        .collect();
    encode_to_corpus_buffer(
        snapshot,
        CoordinateSpace::Utf16,
        &sections,
        patterns,
        clusters,
        terminals,
        projects,
    )
    .map_err(PublishError::Wire)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublishError {
    /// The book at this caller position has no `\id` line to key it.
    MissingBookKey {
        book: usize,
    },
    /// Two input books under one host id; `\id` may repeat, an id may not.
    DuplicateBookId {
        id: BookId,
    },
    /// The Pantry refused the update behind this publication.
    Pantry(PantryError),
    /// A registered book keeps no text, so the Expediter cannot project it to
    /// map or locate. A `Target` is refused at
    /// [`Expediter::update_with`](Expediter::update_with) rather than reaching
    /// here; this is the refusal a text-less role answers with.
    NoText {
        id: BookId,
    },
    /// The book's projection is not a valid `sous-core` input.
    InvalidBook {
        id: BookId,
        error: InputError,
    },
    BookIndexOutOfRange {
        row: usize,
        index: u16,
        book_count: usize,
    },
    /// The finding's projected range does not fit its book's projection.
    SpanOutOfBounds {
        row: usize,
        from: u32,
        to: u32,
        projected_len: u32,
    },
    /// A range endpoint splits a character of the projected text.
    NotCharBoundary {
        row: usize,
        offset: u32,
    },
    Rebase {
        row: usize,
        error: CodecError,
    },
    Wire(CorpusWireError),
}

impl fmt::Display for PublishError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingBookKey { book } => {
                write!(f, "book {book} has no \\id line to key it")
            }
            Self::DuplicateBookId { id } => write!(f, "duplicate input book id {id}"),
            Self::Pantry(error) => write!(f, "{error}"),
            Self::NoText { id } => write!(f, "book {id} retains no text to project"),
            Self::InvalidBook { id, error } => write!(f, "book {id} is not analyzable: {error}"),
            Self::BookIndexOutOfRange {
                row,
                index,
                book_count,
            } => write!(
                f,
                "finding {row} names book {index}; the invocation has {book_count} books"
            ),
            Self::SpanOutOfBounds {
                row,
                from,
                to,
                projected_len,
            } => write!(
                f,
                "finding {row} span {from}..{to} exceeds projected length {projected_len}"
            ),
            Self::NotCharBoundary { row, offset } => {
                write!(
                    f,
                    "finding {row} offset {offset} splits a projected character"
                )
            }
            Self::Rebase { row, error } => write!(f, "finding {row} failed to rebase: {error}"),
            Self::Wire(error) => write!(f, "corpus encoding failed: {error}"),
        }
    }
}

impl PublishError {
    fn span(row: usize, from: u32, to: u32, error: SpanError) -> Self {
        match error {
            SpanError::OutOfBounds { projected_len } => Self::SpanOutOfBounds {
                row,
                from,
                to,
                projected_len,
            },
            SpanError::NotCharBoundary { offset } => Self::NotCharBoundary { row, offset },
        }
    }
}

impl std::error::Error for PublishError {}

#[cfg(test)]
mod tests {
    use super::*;
    use sous_core::{
        BookIndex, CorpusSnapshot, FindingKind, ProportionalityDigest, QuantizedDeviation,
    };

    const MRK: &str = concat!(
        "\\id MRK\n",
        "\\c 1\n\\p\n",
        "\\v 1 Jesus \\f + \\ft note\\f* wept.\n",
        "\\v 2-3 Two and three.\n",
        "\\c 2\n\\p\n",
        "\\v 1 An 🧅.\n",
    );
    const GEN: &str = concat!("\\id GEN\n", "\\c 1\n\\p\n", "\\v 1 In the beginning.\n",);

    fn projected(source: &str) -> String {
        let tokens = lex(source);
        let tree = cst::build(&tokens);
        mask(source.as_bytes(), &tokens, &tree, &Filter::verse_text()).text(source.as_bytes())
    }

    fn kind(book_raw: Option<i16>, project_raw: Option<i16>, saturated: bool) -> FindingKind {
        FindingKind::LengthProportionality(ProportionalityDigest::new(
            book_raw.map(|raw| QuantizedDeviation::from_raw(raw).unwrap()),
            project_raw.map(|raw| QuantizedDeviation::from_raw(raw).unwrap()),
            saturated,
        ))
    }

    fn finding(from: u32, to: u32, book: usize, kind: FindingKind) -> PackedFinding {
        // A generous fake book table keeps these tests about publish's own
        // validation, not the caller's.
        PackedFinding::new(
            from,
            to,
            BookIndex::new(book).unwrap(),
            kind,
            &[u32::MAX; 4],
        )
        .unwrap()
    }

    fn range_of(projected: &str, needle: &str) -> (u32, u32) {
        let from = projected.find(needle).unwrap();
        (from as u32, (from + needle.len()) as u32)
    }

    fn books() -> Vec<OnionInputBook> {
        vec![
            OnionInputBook::new("books/mrk.usfm", MRK.to_string()),
            OnionInputBook::new("books/gen.usfm", GEN.to_string()),
        ]
    }

    /// Caller order MRK before GEN (non-canonical), with one split-mask, one
    /// astral, and one plain finding.
    fn fixture_publication() -> Vec<u8> {
        let mrk = projected(MRK);
        let genesis = projected(GEN);
        let (split_from, split_to) = range_of(&mrk, "Jesus  wept.\n");
        let (astral_from, astral_to) = range_of(&mrk, "🧅.");
        let (plain_from, plain_to) = range_of(&genesis, "beginning");
        let findings = [
            finding(
                split_from,
                split_to,
                0,
                kind(Some(0x0180), Some(-0x0180), true),
            ),
            finding(astral_from, astral_to, 0, kind(None, Some(0x0080), false)),
            finding(plain_from, plain_to, 1, kind(Some(-0x0040), None, false)),
        ];
        publish_onion_findings(
            books(),
            &findings,
            &[],
            &[],
            &[],
            &[],
            SnapshotId::new(core::array::from_fn(|index| index as u8)),
        )
        .unwrap()
    }

    #[test]
    fn split_mask_finding_publishes_the_bounding_utf16_range() {
        // "Jesus " is raw 21..27 and " wept.\n" is raw 43..50, with the
        // removed footnote between. The span bounds both, all ASCII.
        let buffer = fixture_publication();
        let snapshot = CorpusSnapshot::open(&buffer).unwrap();
        assert_eq!(snapshot.coordinate_space(), CoordinateSpace::Utf16);
        let mark = snapshot.book_by_key(BookKey::new(*b"MRK")).unwrap();
        let row = mark.at(0).unwrap();
        assert_eq!((row.from(), row.to()), (21, 50));
    }

    #[test]
    fn astral_finding_publishes_surrogate_pair_correct_utf16() {
        // The onion is 4 UTF-8 bytes but 2 UTF-16 units, so raw 88..93
        // publishes as 88..91 and MRK's published length is 92.
        let buffer = fixture_publication();
        let snapshot = CorpusSnapshot::open(&buffer).unwrap();
        let mark = snapshot.book_by_key(BookKey::new(*b"MRK")).unwrap();
        assert_eq!(mark.published_len(), 92);
        let row = mark.at(1).unwrap();
        assert_eq!((row.from(), row.to()), (88, 91));
    }

    #[test]
    fn caller_book_order_and_plain_ascii_rebase_are_preserved() {
        let buffer = fixture_publication();
        let snapshot = CorpusSnapshot::open(&buffer).unwrap();
        assert_eq!(
            snapshot.book(BookIndex::new(0).unwrap()).unwrap().key(),
            BookKey::new(*b"MRK"),
            "caller order wins over canonical order"
        );
        let genesis = snapshot.book(BookIndex::new(1).unwrap()).unwrap();
        assert_eq!(genesis.key(), BookKey::new(*b"GEN"));
        assert_eq!(genesis.published_len(), 39);
        let row = genesis.at(0).unwrap();
        assert_eq!((row.from(), row.to()), (28, 37));
    }

    #[test]
    fn publication_matches_the_shared_golden_buffer() {
        // Regenerating is never a passing test, exactly as `UPDATE_GOLDENS` is.
        if std::env::var_os("UPDATE_HEX").is_some() {
            let hex: Vec<String> = fixture_publication()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            let path = concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../sous-chef/testdata/corpus_v4_utf16.hex"
            );
            std::fs::write(path, format!("{}\n", hex.join(" "))).unwrap();
            panic!("UPDATE_HEX rewrote corpus_v4_utf16.hex; rerun without it to test it");
        }
        let golden: Vec<u8> = include_str!("../../../sous-chef/testdata/corpus_v4_utf16.hex")
            .split_whitespace()
            .map(|byte| u8::from_str_radix(byte, 16).unwrap())
            .collect();
        assert_eq!(fixture_publication(), golden);
    }

    #[test]
    fn empty_span_rebases_to_an_empty_utf16_span() {
        let mrk = projected(MRK);
        let (at, _) = range_of(&mrk, "Two");
        let buffer = publish_onion_findings(
            books(),
            &[finding(at, at, 0, kind(None, None, false))],
            &[],
            &[],
            &[],
            &[],
            SnapshotId::new([0; 16]),
        )
        .unwrap();
        let snapshot = CorpusSnapshot::open(&buffer).unwrap();
        let row = snapshot
            .book(BookIndex::new(0).unwrap())
            .unwrap()
            .at(0)
            .unwrap();
        assert_eq!((row.from(), row.to()), (57, 57), "raw 'T' of Two");
    }

    /// Two files of one `\id`: the string table, not the key, tells them apart.
    #[test]
    fn one_id_line_under_two_ids_publishes_two_rows() {
        let buffer = publish_onion_findings(
            vec![
                OnionInputBook::new("a/gen-copy.usfm", GEN.to_string()),
                OnionInputBook::new("a/gen.usfm", GEN.to_string()),
            ],
            &[],
            &[],
            &[],
            &[],
            &[],
            SnapshotId::new([0; 16]),
        )
        .unwrap();
        let snapshot = CorpusSnapshot::open(&buffer).unwrap();
        assert_eq!(snapshot.len(), 2);
        assert_eq!(
            snapshot.book_by_id("a/gen.usfm").unwrap().index().get(),
            1,
            "the second row is reachable only by id"
        );
        assert_eq!(
            snapshot.book_by_key(BookKey::new(*b"GEN")).unwrap().id(),
            "a/gen-copy.usfm"
        );
    }

    #[test]
    fn empty_findings_still_publish_every_book_directory_row() {
        let buffer =
            publish_onion_findings(books(), &[], &[], &[], &[], &[], SnapshotId::new([7; 16]))
                .unwrap();
        let snapshot = CorpusSnapshot::open(&buffer).unwrap();
        assert_eq!(snapshot.len(), 2);
        assert_eq!(snapshot.book(BookIndex::new(0).unwrap()).unwrap().len(), 0);
    }

    #[test]
    fn validation_failures_are_typed() {
        assert_eq!(
            publish_onion_findings(
                vec![OnionInputBook::new(
                    "scratch.usfm",
                    "\\c 1\n\\p\n\\v 1 keyless\n".to_string()
                )],
                &[],
                &[],
                &[],
                &[],
                &[],
                SnapshotId::new([0; 16]),
            ),
            Err(PublishError::MissingBookKey { book: 0 })
        );

        assert_eq!(
            publish_onion_findings(
                vec![
                    OnionInputBook::new("a/gen.usfm", GEN.to_string()),
                    OnionInputBook::new("a/gen.usfm", GEN.to_string()),
                ],
                &[],
                &[],
                &[],
                &[],
                &[],
                SnapshotId::new([0; 16]),
            ),
            Err(PublishError::DuplicateBookId {
                id: BookId::from("a/gen.usfm")
            })
        );

        assert_eq!(
            publish_onion_findings(
                books(),
                &[finding(0, 0, 3, kind(None, None, false))],
                &[],
                &[],
                &[],
                &[],
                SnapshotId::new([0; 16]),
            ),
            Err(PublishError::BookIndexOutOfRange {
                row: 0,
                index: 3,
                book_count: 2,
            })
        );

        let projected_len = projected(GEN).len() as u32;
        assert_eq!(
            publish_onion_findings(
                books(),
                &[finding(0, projected_len + 1, 1, kind(None, None, false))],
                &[],
                &[],
                &[],
                &[],
                SnapshotId::new([0; 16]),
            ),
            Err(PublishError::SpanOutOfBounds {
                row: 0,
                from: 0,
                to: projected_len + 1,
                projected_len,
            })
        );

        let mrk = projected(MRK);
        let (onion_at, _) = range_of(&mrk, "🧅");
        assert_eq!(
            publish_onion_findings(
                books(),
                &[finding(
                    onion_at + 2,
                    onion_at + 4,
                    0,
                    kind(None, None, false)
                )],
                &[],
                &[],
                &[],
                &[],
                SnapshotId::new([0; 16]),
            ),
            Err(PublishError::NotCharBoundary {
                row: 0,
                offset: onion_at + 2,
            })
        );
    }
}

#[cfg(test)]
mod split_runs {
    use super::*;
    use crate::Role;
    use sous_core::{Anchor, Brigade, CorpusSnapshot, HygieneClass, Placement};

    /// Two NBSPs with a footnote between them are one run in the projection
    /// and two pieces of the raw text; a ZWNJ after a letter is one piece.
    const SPLIT: &str = concat!(
        "\\id MRK\n\\c 1\n\\p\n",
        "\\v 1 word\u{a0}\\f + \\ft note\\f*\u{a0} next \u{62a}\u{200c} \u{62a}.\n",
    );

    fn hygiene_rows(buffer: &[u8]) -> Vec<(HygieneClass, Placement, Anchor, u32, u32)> {
        let snapshot = CorpusSnapshot::open(buffer).unwrap();
        let book = snapshot.book_by_key(BookKey::new(*b"MRK")).unwrap();
        (0..book.len())
            .filter_map(|row| {
                let row = book.at(row).unwrap();
                let FindingKind::Hygiene(digest) = row.kind() else {
                    return None;
                };
                let site = digest.site();
                Some((
                    digest.class(),
                    site.placement(),
                    site.anchor(),
                    row.from(),
                    row.to(),
                ))
            })
            .collect()
    }

    #[test]
    fn a_run_split_by_removed_markup_publishes_no_anchor() {
        let mut sous = Expediter::new(Brigade::default(), 1 << 20);
        sous.update("mrk.usfm", Role::Target, SPLIT).unwrap();
        let resident = sous.publish().unwrap();
        let utf16 = |c: char| SPLIT[..SPLIT.find(c).unwrap()].encode_utf16().count() as u32;
        let (nbsp, letter) = (utf16('\u{a0}'), utf16('\u{62a}'));
        assert_eq!(
            hygiene_rows(&resident),
            [
                (
                    HygieneClass::NoBreakSpace,
                    Placement::BesideSpace,
                    Anchor::Neither,
                    nbsp,
                    nbsp + 1 + "\\f + \\ft note\\f*".len() as u32 + 1,
                ),
                (
                    HygieneClass::MisplacedFormat,
                    Placement::BesideSpace,
                    Anchor::AtEnd,
                    letter,
                    letter + 2,
                ),
            ]
        );
    }

    /// A space run is named only where it is one piece of the raw text and
    /// no verse edge touches it.
    #[test]
    fn a_space_run_across_a_marker_publishes_nothing() {
        const SPACES: &str = concat!(
            "\\id MRK\n\\c 1\n\\p\n",
            "\\v 1 Jesus \\f + \\ft note\\f* wept, and \\v 2  the  will of God.\n",
        );
        let mut sous = Expediter::new(Brigade::default(), 1 << 20);
        sous.update("mrk.usfm", Role::Target, SPACES).unwrap();
        let resident = sous.publish().unwrap();
        let at = SPACES.find("  will").unwrap() as u32;
        assert_eq!(
            hygiene_rows(&resident),
            [(
                HygieneClass::DoubleSpace,
                Placement::BetweenLetters,
                Anchor::Exact,
                at,
                at + 2
            )]
        );
        let cold = cold_publication(SPACES);
        assert_eq!(hygiene_rows(&cold), hygiene_rows(&resident));
    }

    #[test]
    fn word_shapes_fire_in_verse_text_and_never_in_a_note_a_cross_reference_or_a_heading() {
        const SHAPES: &str = concat!(
            "\\id MRK\n\\c 1\n\\s 1Sam MOse 12 5\n\\p\n",
            "\\v 1 7Kwali \\f + \\fr 1:1 \\ft 1Sam 3:4 MOse 12 5 te3le\\f* na\n",
            "\\v 2 te3le \\x - \\xt 1Sam 3:4\\x* 12 5 MOse Y\\f + \\ft n\\f*Awe.\n",
        );
        let mut sous = Expediter::new(Brigade::default(), 1 << 20);
        sous.update("mrk.usfm", Role::Target, SHAPES).unwrap();
        let resident = sous.publish().unwrap();
        let rows: Vec<(HygieneClass, &str)> = hygiene_rows(&resident)
            .into_iter()
            .map(|(class, _, _, from, to)| (class, &SHAPES[from as usize..to as usize]))
            .collect();
        assert_eq!(
            rows,
            [
                (HygieneClass::DigitBeforeCapital, "7"),
                (HygieneClass::DigitInWord, "3"),
                (HygieneClass::SpaceInNumber, " "),
                (HygieneClass::HeldShift, "MO"),
            ]
        );
        let cold = cold_publication(SHAPES);
        assert_eq!(hygiene_rows(&cold), hygiene_rows(&resident));
    }

    fn bracket_rows(buffer: &[u8], source: &str) -> Vec<(HygieneClass, String)> {
        hygiene_rows(buffer)
            .into_iter()
            .filter(|row| {
                matches!(
                    row.0,
                    HygieneClass::UnclosedBracket | HygieneClass::UnopenedBracket
                )
            })
            .map(|(class, _, _, from, to)| (class, source[from as usize..to as usize].to_string()))
            .collect()
    }

    #[test]
    fn a_bracket_pairs_across_a_chapter_and_never_in_a_note_or_a_heading() {
        const BRACKETS: &str = concat!(
            "\\id MRK\n\\c 1\n\\s (Heading\n\\p\n",
            "\\v 1 One \\f + \\ft (see 2:1\\f* text.\n",
            "\\v 2 [Then they went \\x - \\xt Jn 8:1]\\x* home.\n",
            "\\c 2\n\\p\n\\v 1 Sin no more.] And ati],\n",
        );
        let mut sous = Expediter::new(Brigade::default(), 1 << 20);
        sous.update("mrk.usfm", Role::Target, BRACKETS).unwrap();
        let resident = sous.publish().unwrap();
        assert_eq!(
            bracket_rows(&resident, BRACKETS),
            [(HygieneClass::UnopenedBracket, "]".to_string())]
        );
        let at = BRACKETS.rfind(']').unwrap() as u32;
        assert_eq!(hygiene_rows(&resident)[0].3, at);
        assert_eq!(
            hygiene_rows(&cold_publication(BRACKETS)),
            hygiene_rows(&resident)
        );
    }

    #[test]
    fn editing_one_chapter_names_the_brackets_a_cold_run_names() {
        let before = concat!(
            "\\id MRK\n\\c 1\n\\p\n\\v 1 One (two.\n\\v 2 Three.\n",
            "\\c 2\n\\p\n\\v 1 Four) five.\n\\v 2 Six [seven.\n",
            "\\c 3\n\\p\n\\v 1 Eight] nine.\n",
        );
        let after = before.replace("Four) five", "Four five");
        let mut sous = Expediter::new(Brigade::default(), 1 << 20);
        sous.update("mrk.usfm", Role::Target, before).unwrap();
        let first = sous.publish().unwrap();
        assert!(bracket_rows(&first, before).is_empty());
        sous.update("mrk.usfm", Role::Target, &after).unwrap();
        let edited = sous.publish().unwrap();
        assert_eq!(
            bracket_rows(&edited, &after),
            [(HygieneClass::UnclosedBracket, "(".to_string())]
        );
        assert_eq!(
            hygiene_rows(&cold_publication(&after)),
            hygiene_rows(&edited)
        );
    }

    fn cold_publication(source: &str) -> Vec<u8> {
        let book = OnionBook::parse(source).unwrap();
        let corpus = sous_core::Corpus::try_new(std::slice::from_ref(&book)).unwrap();
        let findings = sous_core::analyze(&corpus, &Brigade::default());
        let hygiene: Vec<PackedFinding> = findings
            .rows()
            .iter()
            .filter(|row| matches!(row.kind(), FindingKind::Hygiene(_)))
            .copied()
            .collect();
        publish_onion_findings(
            vec![OnionInputBook::new("mrk.usfm", source.to_string())],
            &hygiene,
            &[],
            &[],
            &[],
            &[],
            SnapshotId::new([0; 16]),
        )
        .unwrap()
    }

    #[test]
    fn the_cold_path_restates_the_same_anchor() {
        let mut sous = Expediter::new(Brigade::default(), 1 << 20);
        sous.update("mrk.usfm", Role::Target, SPLIT).unwrap();
        let resident = sous.publish().unwrap();
        let projected = {
            let tokens = lex(SPLIT);
            let tree = cst::build(&tokens);
            mask(SPLIT.as_bytes(), &tokens, &tree, &Filter::verse_text()).text(SPLIT.as_bytes())
        };
        let from = projected.find('\u{a0}').unwrap() as u32;
        let site = sous_core::HygieneSite::new(Placement::BesideSpace, Anchor::Exact, true, false);
        let digest = sous_core::HygieneDigest::new(HygieneClass::NoBreakSpace, 2, site).unwrap();
        let finding = PackedFinding::new(
            from,
            from + 4,
            sous_core::BookIndex::new(0).unwrap(),
            FindingKind::Hygiene(digest),
            &[u32::MAX],
        )
        .unwrap();
        let cold = publish_onion_findings(
            vec![OnionInputBook::new("mrk.usfm", SPLIT.to_string())],
            &[finding],
            &[],
            &[],
            &[],
            &[],
            SnapshotId::new([0; 16]),
        )
        .unwrap();
        assert_eq!(hygiene_rows(&cold)[0], hygiene_rows(&resident)[0]);
    }
}
