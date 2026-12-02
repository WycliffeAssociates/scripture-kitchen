//! `Substrate::map` against a naive per-scalar reference, lane by lane.
//!
//! The reference below is written to be obviously right, not fast: plain
//! `chars()`, `BTreeMap`s, and one pass per lane. The production walk is one
//! SWAR-chunked pass with dense chapter-local ids, so the two agreeing over
//! the committed tier is what makes the interning trustworthy.
//!
//! Chapters come from `corpora/*.txt` (vref: `BOOK C:V<TAB>text`), grouped by
//! book and chapter exactly as `examples/observation_size.rs` groups them, so
//! the byte figures printed here compare with the ledger's sizing row.
//!
//! Instrument: the sous 8-corpus tier, `corpora/*.txt` (35 MB).
//! Absent bytes are a loud failure, never a silent skip.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use mise::unicode::{class_of, is_glue};
use sous_core::substrate::{
    Case, ChapterRow, Edge, Facing, FollowKey, OuterClass, PairKey, RUN_BUCKETS, RunLengths,
    ScalarKey, Substrate,
};
use sous_core::unicode::{Pool, closes, is_directionless_quote, pool_of};
use sous_core::{BookKey, ChapterInput, ChapterKey, ChapterPass};

const CORPORA: &[&str] = &[
    "WA-en-ulb",
    "amh",
    "francl",
    "grcsr",
    "hin2017",
    "nya",
    "spaRV1909",
    "swhulb",
];

// ── The reference ───────────────────────────────────────────────────────

#[derive(Debug, Default, PartialEq, Eq)]
struct Reference {
    scalars: BTreeMap<ScalarKey, u32>,
    pairs: BTreeMap<PairKey, u32>,
    runs: BTreeMap<(Vec<ScalarKey>, Option<Facing>), u32>,
    run_lengths: BTreeMap<ScalarKey, RunLengths>,
    follows: BTreeMap<FollowKey, [u32; 3]>,
    lead: RefEdge,
    trail: RefEdge,
    scalar_count: u32,
    word_count: u32,
}

/// One edge spelled out field by field, so the reference builds it without a
/// constructor the library does not otherwise need.
#[derive(Debug, Default, PartialEq, Eq)]
struct RefEdge {
    outer: OuterClass,
    open_pair: Option<(ScalarKey, OuterClass)>,
    open_follow: Option<FollowKey>,
    edge_case: Option<Case>,
    edge_quoted: bool,
    edge_bracketed: bool,
    blank: bool,
}

impl RefEdge {
    fn of(edge: Edge) -> Self {
        Self {
            outer: edge.outer(),
            open_pair: edge.open_pair(),
            open_follow: edge.open_follow(),
            edge_case: edge.edge_case(),
            edge_quoted: edge.edge_quoted(),
            edge_bracketed: edge.edge_bracketed(),
            blank: edge.blank(),
        }
    }
}

fn key_of(c: char) -> ScalarKey {
    if class_of(c).is_decimal_digit() {
        ScalarKey::DIGITS
    } else {
        ScalarKey::of(c)
    }
}

fn is_nonletter(c: char) -> bool {
    let class = class_of(c);
    !class.is_alphabetic() && !is_glue(c) && !class.is_whitespace()
}

/// A digit breaks a run and joins none, so run membership is narrower than
/// the nonletter inventory the pairs lane counts.
fn is_run_atom(c: char) -> bool {
    is_nonletter(c) && !class_of(c).is_decimal_digit()
}

/// A quote or bracket: whitespace-like to a handoff.
fn rides(c: char) -> bool {
    is_run_atom(c) && matches!(pool_of(c), Pool::Quote | Pool::Bracket)
}

/// Walking back from just before `end` through whitespace and riding atoms:
/// the handoff context standing there, if a run atom that does not ride ends
/// the walk.
fn context_before(chars: &[char], end: usize) -> Option<FollowKey> {
    let (mut quoted, mut bracketed) = (false, false);
    for &c in chars[..end].iter().rev() {
        if class_of(c).is_whitespace() {
            continue;
        }
        if rides(c) {
            quoted |= pool_of(c) == Pool::Quote;
            bracketed |= closes(c);
            continue;
        }
        return is_run_atom(c).then(|| {
            let key = FollowKey::new(key_of(c), quoted);
            if bracketed {
                key.through_bracket()
            } else {
                key
            }
        });
    }
    None
}

/// The scalars before the first one that is neither whitespace nor riding.
fn transparent_prefix(chars: &[char]) -> &[char] {
    let end = chars
        .iter()
        .position(|c| !class_of(*c).is_whitespace() && !rides(*c))
        .unwrap_or(chars.len());
    &chars[..end]
}

fn outer(c: Option<char>) -> OuterClass {
    match c {
        None => OuterClass::Edge,
        Some(c) => {
            let class = class_of(c);
            if matches!(
                c,
                '\n' | '\u{b}' | '\u{c}' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}'
            ) {
                OuterClass::Edge
            } else if class.is_whitespace() {
                OuterClass::Space
            } else if class.is_decimal_digit() {
                OuterClass::Digit
            } else if class.is_alphabetic() || is_glue(c) {
                OuterClass::Letter
            } else {
                OuterClass::Nonletter
            }
        }
    }
}

fn case_of(c: char) -> Case {
    let class = class_of(c);
    if class.is_uppercase() {
        Case::Upper
    } else if class.is_lowercase() {
        Case::Lower
    } else {
        Case::Uncased
    }
}

fn word_member(c: char) -> bool {
    let class = class_of(c);
    class.is_alphabetic() || is_glue(c) || class.is_decimal_digit()
}

/// Which way a run holding `"` or `'` faces, from what stands either side;
/// any other run of two or more distinct scalars only when it is `Inside`.
fn facing(chars: &[char], start: usize, end: usize) -> Option<Facing> {
    let before = outer(start.checked_sub(1).map(|at| chars[at]));
    let after = outer(chars.get(end).copied());
    if !chars[start..end].iter().any(|c| is_directionless_quote(*c)) {
        let mixed = chars[start..end].iter().any(|c| *c != chars[start]);
        let inside = before == OuterClass::Letter && after == OuterClass::Letter;
        return (mixed && inside).then_some(Facing::Inside);
    }
    let word = |class| matches!(class, OuterClass::Letter | OuterClass::Digit);
    let gap = |class| matches!(class, OuterClass::Space | OuterClass::Edge);
    Some(
        if before == OuterClass::Letter && after == OuterClass::Letter {
            Facing::Inside
        } else if word(before) && gap(after) {
            Facing::Closing
        } else if gap(before) && word(after) {
            Facing::Opening
        } else {
            Facing::Unknown
        },
    )
}

/// Every maximal run of run atoms as `(start index, scalars)`.
fn runs_of(chars: &[char]) -> Vec<(usize, Vec<ScalarKey>)> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        if !is_run_atom(chars[at]) {
            at += 1;
            continue;
        }
        let start = at;
        let mut run = Vec::new();
        while at < chars.len() && is_run_atom(chars[at]) {
            run.push(key_of(chars[at]));
            at += 1;
        }
        out.push((start, run));
    }
    out
}

fn reference(text: &str) -> Reference {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Reference {
        scalar_count: chars.len() as u32,
        ..Reference::default()
    };

    for &c in &chars {
        if !is_glue(c) {
            *out.scalars.entry(key_of(c)).or_default() += 1;
        }
    }

    for (index, &c) in chars.iter().enumerate() {
        if !is_nonletter(c) {
            continue;
        }
        let key = PairKey::new(
            key_of(c),
            outer(index.checked_sub(1).map(|at| chars[at])),
            outer(chars.get(index + 1).copied()),
        );
        *out.pairs.entry(key).or_default() += 1;
    }

    let runs = runs_of(&chars);
    for (start, run) in &runs {
        let facing = facing(&chars, *start, start + run.len());
        *out.runs.entry((run.clone(), facing)).or_default() += 1;
        let mut at = 0;
        while at < run.len() {
            let mut end = at + 1;
            while end < run.len() && run[end] == run[at] {
                end += 1;
            }
            out.run_lengths.entry(run[at]).or_default()[(end - at).min(RUN_BUCKETS) - 1] += 1;
            at = end;
        }
    }

    // Every letter is handed off from whatever context stands behind it.
    for (index, &c) in chars.iter().enumerate() {
        if class_of(c).is_alphabetic()
            && let Some(key) = context_before(&chars, index)
        {
            out.follows.entry(key).or_default()[case_of(c) as usize] += 1;
        }
    }
    let mut in_word = false;
    for &c in &chars {
        if word_member(c) {
            if !in_word {
                out.word_count += 1;
                in_word = true;
            }
        } else {
            in_word = false;
        }
    }

    out.lead = lead_edge(&chars);
    out.trail = trail_edge(&chars);
    out
}

fn lead_edge(chars: &[char]) -> RefEdge {
    let Some(&first) = chars.first() else {
        return RefEdge::default();
    };
    RefEdge {
        outer: outer(Some(first)),
        open_pair: is_nonletter(first).then(|| (key_of(first), outer(chars.get(1).copied()))),
        open_follow: None,
        edge_case: chars
            .get(transparent_prefix(chars).len())
            .filter(|c| class_of(**c).is_alphabetic())
            .map(|c| case_of(*c)),
        edge_quoted: transparent_prefix(chars)
            .iter()
            .any(|c| rides(*c) && pool_of(*c) == Pool::Quote),
        edge_bracketed: transparent_prefix(chars).iter().any(|c| closes(*c)),
        blank: false,
    }
}

fn trail_edge(chars: &[char]) -> RefEdge {
    let Some(&last) = chars.last() else {
        return RefEdge::default();
    };
    RefEdge {
        outer: outer(Some(last)),
        open_pair: is_nonletter(last).then(|| {
            (
                key_of(last),
                outer(chars.len().checked_sub(2).map(|at| chars[at])),
            )
        }),
        // The letter that resolves this follow is the next chapter's business.
        open_follow: context_before(chars, chars.len()),
        edge_case: None,
        edge_quoted: false,
        edge_bracketed: false,
        blank: transparent_prefix(chars).len() == chars.len(),
    }
}

fn observed(row: &ChapterRow) -> Reference {
    Reference {
        scalars: row.scalars().iter().copied().collect(),
        pairs: row.pairs().iter().copied().collect(),
        runs: row
            .faced_runs()
            .map(|(atoms, facing, count)| ((atoms.to_vec(), facing), count))
            .collect(),
        run_lengths: row.run_lengths().into_iter().collect(),
        follows: row
            .follows()
            .iter()
            .map(|(key, counts)| {
                (
                    *key,
                    [
                        counts.get(Case::Upper),
                        counts.get(Case::Lower),
                        counts.get(Case::Uncased),
                    ],
                )
            })
            .collect(),
        lead: RefEdge::of(row.lead()),
        trail: RefEdge::of(row.trail()),
        scalar_count: row.scalar_count(),
        word_count: row.word_count(),
    }
}

fn map(text: &str) -> ChapterRow {
    Substrate.map(ChapterInput {
        text,
        verses: &[],
        key: ChapterKey::new(BookKey::new(*b"MRK"), 1),
    })
}

fn assert_agrees(text: &str) {
    let row = map(text);
    let observed = observed(&row);
    let expected = reference(text);
    assert_eq!(observed.scalars, expected.scalars, "scalars for {text:?}");
    assert_eq!(observed.pairs, expected.pairs, "pairs for {text:?}");
    assert_eq!(observed.runs, expected.runs, "runs for {text:?}");
    assert_eq!(
        observed.run_lengths, expected.run_lengths,
        "run lengths for {text:?}"
    );
    assert_eq!(observed.follows, expected.follows, "follows for {text:?}");
    assert_eq!(observed.lead, expected.lead, "lead edge for {text:?}");
    assert_eq!(observed.trail, expected.trail, "trail edge for {text:?}");
    assert_eq!(observed.scalar_count, expected.scalar_count);
    assert_eq!(observed.word_count, expected.word_count);
}

// ── The in-loop sample ──────────────────────────────────────────────────

/// One string per shape the walk branches on, so a break shows up here before
/// the ignored corpus oracle is worth running.
const SAMPLE: &[&str] = &[
    "",
    " ",
    "   \n\t ",
    ",",
    "a",
    "a,",
    ",a",
    ",,",
    "He said, \u{201C}Go.\u{201D}",
    "12,345.67 and \u{967}\u{968}\u{969}",
    "600,000",
    "130.",
    "one. 42 Two",
    "a,1b \u{966},\u{967}",
    "ng'ombe na ng'ombe",
    "e\u{301}te\u{301} \u{915}\u{94d}\u{937} \u{915}\u{200d}\u{915}",
    "\u{5d0}\u{5d1}. \u{5d2}\u{5d3}",
    "Amharic\u{1362}\u{1362} \u{1200}\u{1208}",
    "one,..,two ... three",
    "\u{a0}\u{a0}word\u{feff}",
    "\u{fdd0}\u{0}\u{7f}x",
    "trailing run ...   ",
    "\u{1F9C5}\u{1F9C5}! ok",
    "\u{ab} guillemets \u{bb} \u{202f}!",
    " \u{201C}(Lead, \u{201C} (b",
    "\u{201D} \u{29}",
    "a, \u{201C}B.\u{201D} c",
    "said, \"go.\" who'. \"...x don't 5\".\n.' 'a' \u{ff02}b\u{ff02}",
];

#[test]
fn map_equals_the_reference_over_a_synthetic_sample() {
    for text in SAMPLE {
        assert_agrees(text);
    }
}

// ── The corpus oracle ───────────────────────────────────────────────────

fn corpora_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpora")
}

/// `None` for a front-matter row (chapter `?`); anything else that does not
/// fit `BOOK C:V<TAB>text` is a hard failure.
fn parse_ref(line: &str) -> Option<(&str, u32, &str)> {
    let (refpart, text) = line
        .split_once('\t')
        .unwrap_or_else(|| panic!("no tab in vref line: {line:?}"));
    let mut parts = refpart.split_whitespace();
    let book = parts
        .next()
        .unwrap_or_else(|| panic!("no book code in vref line: {line:?}"));
    let cv = parts
        .next()
        .unwrap_or_else(|| panic!("no chapter:verse in vref line: {line:?}"));
    let (chapter, _verse) = cv
        .split_once(':')
        .unwrap_or_else(|| panic!("no ':' in chapter:verse: {line:?}"));
    Some((book, chapter.parse().ok()?, text))
}

fn chapters_of(path: &Path) -> Vec<String> {
    let raw = std::fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("{} must be readable: {error}", path.display()));
    let mut chapters: BTreeMap<(String, u32), String> = BTreeMap::new();
    for line in raw.lines() {
        if line.is_empty() {
            continue;
        }
        let Some((book, chapter, text)) = parse_ref(line) else {
            continue;
        };
        let entry = chapters.entry((book.to_string(), chapter)).or_default();
        if !entry.is_empty() {
            entry.push(' ');
        }
        entry.push_str(text);
    }
    assert!(!chapters.is_empty(), "{} has no chapters", path.display());
    chapters.into_values().collect()
}

fn percentile(sorted: &[usize], p: f64) -> usize {
    let at = ((p * (sorted.len() as f64 - 1.0)).round() as usize).min(sorted.len() - 1);
    sorted[at]
}

#[test]
#[ignore = "only proof that the scalar map equals the reference walk on every chapter of the 8-corpus tier"]
fn map_equals_the_reference_over_the_whole_tier() {
    let dir = corpora_dir();
    let mut sizes = Vec::new();
    for name in CORPORA {
        let path = dir.join(format!("{name}.txt"));
        assert!(
            path.is_file(),
            "test-tier corpus {name} must be present at {}",
            path.display()
        );
        let chapters = chapters_of(&path);
        let mut corpus_sizes = Vec::with_capacity(chapters.len());
        for text in &chapters {
            assert_agrees(text);
            corpus_sizes.push(map(text).resident_bytes());
        }
        corpus_sizes.sort_unstable();
        println!(
            "{name:<12}{:>6} chapters  median {:>6} B  p90 {:>6} B  max {:>6} B",
            corpus_sizes.len(),
            percentile(&corpus_sizes, 0.5),
            percentile(&corpus_sizes, 0.9),
            corpus_sizes[corpus_sizes.len() - 1],
        );
        sizes.extend(corpus_sizes);
    }

    sizes.sort_unstable();
    let (median, p90) = (percentile(&sizes, 0.5), percentile(&sizes, 0.9));
    println!(
        "tier         {:>6} chapters  median {median:>6} B  p90 {p90:>6} B",
        sizes.len()
    );
    assert!(median <= 1536, "median observation is {median} B");
    assert!(p90 <= 2048, "p90 observation is {p90} B");
}
