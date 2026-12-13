//! Hardware ceilings the hygiene scan is measured against, single core.
//!
//!     cargo bench -p sous-core                     # all corpora, all passes
//!     cargo bench -p sous-core -- hygiene          # one pass
//!
//!     roofline            fastest │ median │ bytes/s
//!     ├─ scalar   ...     x ms    │        │  ~1 GiB/s   dependent byte chain
//!     ├─ vectorized ...   x ms    │        │ ~30 GiB/s   autovectorized compare
//!     ├─ memchr3 ...      x ms    │        │ ~10 GiB/s   three fixed needles
//!     ╰─ hygiene ...      x ms    │        │             the real pass
//!
//! Every pass below is an intentional subtraction from the ceiling above it,
//! not a profile-guided guess. Numbers are recorded in evidence.md;
//! nothing here asserts on them.
//!
//! Byte source: the committed test-tier corpora only. A missing file is a
//! loud failure, never a silent skip.
//!
//! Allocation counts are off by default:
//!
//!     cargo bench -p sous-core --features alloc-counts -- substrate
//!
//! Observation bytes per chapter are NOT reported here — mapping the whole
//! tier to print one table would tax every other row in the file. They come
//! from `examples/observation_size.rs` and from the ignored size oracle in
//! `tests/substrate_reference.rs`.

use std::sync::LazyLock;

use divan::{
    Bencher,
    counter::{BytesCount, ItemsCount},
};
use mise::unicode::lookup::{walk, walk_trie, walk_trie_swar};
use sous_core::judge::{Explained, Pattern, PatternIndex};
use sous_core::sites;
use sous_core::substrate::{ChapterRow, Edge, Substrate, fold_book};
use sous_core::{
    BookKey, Chapter, ChapterInput, ChapterKey, ChapterObs, ChapterPass, Corpus, JudgingConfig,
    ProjectedBook, TextRange, Verse, VerseKey, Words, analyze_with,
};

/// See the note in `onion/benches/pipeline.rs`: measured overhead is under
/// the noise floor, so this is safe to leave on when the counts are wanted.
#[cfg(feature = "alloc-counts")]
#[global_allocator]
static ALLOC: divan::AllocProfiler = divan::AllocProfiler::system();

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../corpora/");
const FILES: [&str; 8] = [
    "WA-en-ulb.txt",
    "amh.txt",
    "francl.txt",
    "grcsr.txt",
    "hin2017.txt",
    "nya.txt",
    "spaRV1909.txt",
    "swhulb.txt",
];

static CORPORA: LazyLock<Vec<(&'static str, String)>> = LazyLock::new(|| {
    FILES
        .iter()
        .map(|name| {
            let path = format!("{ROOT}{name}");
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("test-tier corpus {path} must be present: {error}"));
            (*name, text)
        })
        .collect()
});

fn corpus(name: &str) -> &'static str {
    &CORPORA
        .iter()
        .find(|(file, _)| *file == name)
        .expect("bench arg names a listed corpus")
        .1
}

fn main() {
    divan::main()
}

/// A dependent multiply chain: one byte per step, no SIMD possible.
#[divan::bench(args = FILES)]
fn scalar(bencher: Bencher, name: &str) {
    let bytes = corpus(name).as_bytes();
    bencher.counter(BytesCount::of_slice(bytes)).bench(|| {
        bytes.iter().fold(0u64, |acc, &b| {
            acc.wrapping_mul(0x100_0000_01b3).wrapping_add(u64::from(b))
        })
    });
}

/// An autovectorized compare-and-count: the memory/SIMD ceiling.
#[divan::bench(args = FILES)]
fn vectorized(bencher: Bencher, name: &str) {
    let bytes = corpus(name).as_bytes();
    bencher.counter(BytesCount::of_slice(bytes)).bench(|| {
        bytes
            .iter()
            .fold(0u32, |acc, &b| acc + u32::from(b < 0x20 || b == 0x7f))
    });
}

/// The three lead bytes hygiene's needle filter looks for.
#[divan::bench(args = FILES)]
fn memchr3(bencher: Bencher, name: &str) {
    let bytes = corpus(name).as_bytes();
    bencher
        .counter(BytesCount::of_slice(bytes))
        .bench(|| memchr::memchr3_iter(0x5c, 0xc2, 0xef, bytes).count());
}

/// The real pass: both fast filters plus marker search over clean text.
#[divan::bench(args = FILES)]
fn hygiene(bencher: Bencher, name: &str) {
    let text = corpus(name);
    bencher
        .counter(BytesCount::of_str(text))
        .bench(|| sous_core::hygiene::scan(text).len());
}

// ── The classifier walk (Stage 1) ───────────────────────────────────────
//
// One `Class` per scalar over the whole corpus. Read against the ceilings
// above: the walk is a dependent load chain, so the scalar row is its real
// neighbour, not `memchr3`. Rejected candidates live in
// `sous-chef/experiments/`.

fn classified(bencher: Bencher, name: &str, walk: impl Fn(&str) -> u64 + Sync) {
    let text = corpus(name);
    bencher
        .counter(BytesCount::of_str(text))
        .counter(ItemsCount::new(text.chars().count()))
        .bench(|| walk(text));
}

/// The plain per-scalar walk: decode, then one two-level lookup.
#[divan::bench(args = FILES)]
fn class_two_level(bencher: Bencher, name: &str) {
    classified(bencher, name, walk);
}

/// The byte trie walking raw UTF-8, no scalar decode.
#[divan::bench(args = FILES)]
fn lane_trie_bytes(bencher: Bencher, name: &str) {
    classified(bencher, name, walk_trie);
}

/// The shipped lane: an eight-byte SWAR ASCII chunk over the byte trie.
#[divan::bench(args = FILES)]
fn lane_trie_swar(bencher: Bencher, name: &str) {
    classified(bencher, name, walk_trie_swar);
}

// ── The Level 1b substrate (Stage 3) ────────────────────────────────────
//
// The classifier walk above is this walk's floor: `substrate_map` adds an
// inventory count, a pair triple, a run atom, and a word transition to every
// scalar the trie already classified. `substrate_reduce` is the other half of
// a publication — the sorted merges and the seam fixes over one whole book.

/// One corpus as books of chapter strings, grouped from its vref lines the
/// way `examples/observation_size.rs` groups them.
type Books = Vec<Vec<String>>;
/// The same shape, already mapped: one row per chapter, books in order.
type Mapped = Vec<Vec<ChapterRow>>;

static CHAPTERS: LazyLock<Vec<(&'static str, Books)>> = LazyLock::new(|| {
    CORPORA
        .iter()
        .map(|(name, text)| (*name, group(text)))
        .collect()
});

static ROWS: LazyLock<Vec<(&'static str, Mapped)>> = LazyLock::new(|| {
    CHAPTERS
        .iter()
        .map(|(name, books)| {
            let mapped = books
                .iter()
                .map(|book| book.iter().map(|text| map(text)).collect())
                .collect();
            (*name, mapped)
        })
        .collect()
});

fn group(raw: &str) -> Books {
    let mut books: Vec<Vec<String>> = Vec::new();
    let mut seen: Option<(&str, u32)> = None;
    for line in raw.lines() {
        let Some((refpart, text)) = line.split_once('\t') else {
            continue;
        };
        let mut parts = refpart.split_whitespace();
        let (Some(book), Some(cv)) = (parts.next(), parts.next()) else {
            continue;
        };
        let Some(chapter) = cv.split_once(':').and_then(|(c, _)| c.parse::<u32>().ok()) else {
            continue;
        };
        match seen {
            Some((held, _)) if held == book => {}
            _ => books.push(Vec::new()),
        }
        let chapters = books.last_mut().expect("just pushed");
        if seen != Some((book, chapter)) {
            chapters.push(String::new());
        }
        let held = chapters.last_mut().expect("just pushed");
        if !held.is_empty() {
            held.push(' ');
        }
        held.push_str(text);
        seen = Some((book, chapter));
    }
    assert!(!books.is_empty(), "a tier corpus has books");
    books
}

fn map(text: &str) -> ChapterRow {
    Substrate.map(ChapterInput {
        text,
        verses: &[],
        key: ChapterKey::new(BookKey::new(*b"MRK"), 1),
    })
}

fn books(name: &str) -> &'static Books {
    &CHAPTERS
        .iter()
        .find(|(file, _)| *file == name)
        .expect("bench arg names a listed corpus")
        .1
}

fn rows(name: &str) -> &'static Mapped {
    &ROWS
        .iter()
        .find(|(file, _)| *file == name)
        .expect("bench arg names a listed corpus")
        .1
}

/// One walk per chapter over the whole corpus; ns/scalar reads against
/// `lane_trie_swar`, which is the same walk with the counting removed.
#[divan::bench(args = FILES)]
fn substrate_map(bencher: Bencher, name: &str) {
    let books = books(name);
    let bytes: usize = books.iter().flatten().map(|text| text.len()).sum();
    let scalars: usize = books
        .iter()
        .flatten()
        .map(|text| text.chars().count())
        .sum();
    bencher
        .counter(BytesCount::new(bytes))
        .counter(ItemsCount::new(scalars))
        .bench(|| {
            let mut total = 0u64;
            for book in books {
                for text in book {
                    total += u64::from(map(text).scalar_count());
                }
            }
            total
        });
}

/// The Stage 4 word walk over the same chapters, so its ns/scalar reads
/// directly against `substrate_map` above. An uncased chapter hashes nothing,
/// which is what the Ethiopic and Hebrew rows show.
#[divan::bench(args = FILES)]
fn word_map(bencher: Bencher, name: &str) {
    let books = books(name);
    let bytes: usize = books.iter().flatten().map(|text| text.len()).sum();
    let scalars: usize = books
        .iter()
        .flatten()
        .map(|text| text.chars().count())
        .sum();
    bencher
        .counter(BytesCount::new(bytes))
        .counter(ItemsCount::new(scalars))
        .bench(|| {
            let mut total = 0u64;
            for book in books {
                for text in book {
                    total += Words
                        .map(ChapterInput {
                            text,
                            verses: &[],
                            key: ChapterKey::new(BookKey::new(*b"MRK"), 1),
                        })
                        .words()
                        .len() as u64;
                }
            }
            total
        });
}

/// The book fold: sorted merges of every lane, then one seam fix per chapter.
/// Counted per chapter, since a reduce reads rows and never the text.
#[divan::bench(args = FILES)]
fn substrate_reduce(bencher: Bencher, name: &str) {
    let rows = rows(name);
    let chapters: usize = rows.iter().map(Vec::len).sum();
    bencher.counter(ItemsCount::new(chapters)).bench(|| {
        let mut total = 0u64;
        for book in rows {
            let view: Vec<ChapterObs<&ChapterRow>> = book
                .iter()
                .map(|obs| ChapterObs { start: 0, obs })
                .collect();
            total += fold_book(&view, &mut Edge::default()).scalar_count();
        }
        total
    });
}

// ── The site rescan (Stage 3, D2b) ──────────────────────────────────────
//
// `substrate_map` above is the ceiling this must stay under: the rescan reads
// text only to PLACE what the counts already decided, so a full-corpus locate
// that approached the walk would mean the second walk the roadmap forbids.
// One `memmem::Finder` per distinct firing glyph, plus one classifier pass per
// chapter when the pooled digit key fires.

/// One book prepared for the rescan: its joined projected text, chapter rows,
/// and its own firing set out of the corpus's judged table.
type Prepared = (
    Explained,
    Vec<(String, Vec<Chapter>, Vec<(PatternIndex, Pattern)>)>,
);

/// A corpus's books as `sous-core` inputs; the bench owns the text.
struct BenchBook {
    key: BookKey,
    text: String,
    chapters: Vec<Chapter>,
    verses: Vec<Verse>,
}

impl ProjectedBook for BenchBook {
    fn key(&self) -> BookKey {
        self.key
    }

    fn text(&self) -> &str {
        &self.text
    }

    fn chapters(&self) -> impl Iterator<Item = Chapter> {
        self.chapters.iter().copied()
    }

    fn verses(&self) -> impl Iterator<Item = Verse> {
        self.verses.iter().copied()
    }
}

fn bench_book(index: usize, texts: &[String]) -> BenchBook {
    let mut text = String::new();
    let mut chapters = Vec::new();
    let mut verses = Vec::new();
    for (at, chapter) in texts.iter().enumerate() {
        let number = at as u16 + 1;
        let from = text.len() as u32;
        text.push_str(chapter);
        let span = TextRange::new(from, text.len() as u32).expect("a chapter grows forward");
        chapters.push(Chapter::new(number, span).expect("chapters number from one"));
        verses.push(Verse::new(
            VerseKey::new(number, 1, 1).expect("a well-formed key"),
            span,
        ));
    }
    BenchBook {
        key: BookKey::new([
            b'A' + (index / 26) as u8 % 26,
            b'A' + index as u8 % 26,
            b'A',
        ]),
        text,
        chapters,
        verses,
    }
}

static SITES: LazyLock<Vec<(&'static str, Prepared)>> = LazyLock::new(|| {
    CHAPTERS
        .iter()
        .map(|(name, books)| {
            let inputs: Vec<BenchBook> = books
                .iter()
                .enumerate()
                .map(|(index, texts)| bench_book(index, texts))
                .collect();
            let corpus = Corpus::try_new(&inputs).expect("a tier corpus is a valid input");
            let judged = analyze_with(&corpus, &Substrate, &JudgingConfig::default());
            let patterns = judged.patterns().to_vec();
            let explained = judged.explained().clone();

            let mut prepared = Vec::new();
            let (mut needles, mut hits, mut found) = (Vec::new(), Vec::new(), Vec::new());
            for (at, book) in inputs.iter().enumerate() {
                let at = sous_core::BookIndex::new(at).expect("a tier corpus indexes every book");
                let counts = fold_book(
                    &mapped(book)
                        .iter()
                        .map(|(start, obs)| ChapterObs { start: *start, obs })
                        .collect::<Vec<_>>(),
                    &mut Edge::default(),
                );
                let mut set = Vec::new();
                sites::firing(at, &counts, &patterns, &explained, &mut set);
                let table: Vec<(PatternIndex, Pattern)> = set
                    .iter()
                    .map(|&at| (at, patterns[usize::from(at.get())]))
                    .collect();

                let mut glyphs: Vec<_> = table.iter().map(|(_, row)| row.glyph).collect();
                glyphs.sort_unstable();
                glyphs.dedup();
                needles.push(glyphs.len());
                hits.push(
                    glyphs
                        .iter()
                        .map(|glyph| {
                            counts
                                .scalars()
                                .iter()
                                .find(|(key, _)| key == glyph)
                                .map_or(0u64, |(_, count)| u64::from(*count))
                        })
                        .sum::<u64>(),
                );
                let mut out = Vec::new();
                sites::locate(&book.text, &book.chapters, &table, &explained, &mut out);
                found.push(out.len());
                prepared.push((book.text.clone(), book.chapters.clone(), table));
            }
            eprintln!(
                "sites shape {name}: {} books, {} patterns; needles/book {}, hits/book {}, sites/book {}",
                inputs.len(),
                patterns.len(),
                spread(&mut needles),
                spread64(&mut hits),
                spread(&mut found),
            );
            (*name, (explained, prepared))
        })
        .collect()
});

/// `median/p90/max`, the shape the evidence ledger records.
fn spread(values: &mut [usize]) -> String {
    values.sort_unstable();
    let at = |q: f64| values[((values.len() as f64 * q) as usize).min(values.len() - 1)];
    format!("{}/{}/{}", at(0.5), at(0.9), values[values.len() - 1])
}

fn spread64(values: &mut [u64]) -> String {
    values.sort_unstable();
    let at = |q: f64| values[((values.len() as f64 * q) as usize).min(values.len() - 1)];
    format!("{}/{}/{}", at(0.5), at(0.9), values[values.len() - 1])
}

fn mapped(book: &BenchBook) -> Vec<(u32, ChapterRow)> {
    let mut rows = Vec::new();
    sous_core::for_each_chapter(book, |start, input| {
        rows.push((start, Substrate.map(input)))
    });
    rows
}

fn prepared(name: &str) -> &'static Prepared {
    &SITES
        .iter()
        .find(|(file, _)| *file == name)
        .expect("bench arg names a listed corpus")
        .1
}

/// One whole-corpus rescan: every book's firing set located in its own text.
/// Counted per book, since what a keystroke pays is one book's locate.
#[divan::bench(args = FILES)]
fn sites_locate(bencher: Bencher, name: &str) {
    let (explained, books) = prepared(name);
    let bytes: usize = books.iter().map(|(text, _, _)| text.len()).sum();
    bencher
        .counter(BytesCount::new(bytes))
        .counter(ItemsCount::new(books.len()))
        .bench(|| {
            let mut out = Vec::new();
            let mut total = 0;
            for (text, chapters, table) in books {
                out.clear();
                sites::locate(text, chapters, table, explained, &mut out);
                total += out.len();
            }
            total
        });
}
