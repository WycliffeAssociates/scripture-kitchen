//! Interior runs of two or more spaces, found in the substrate walk's chapter.
//!
//! ```text
//! "the  will"          DoubleSpace 3..5, after None
//! "elders,  your"      DoubleSpace 7..9, after None        // a comma ends no sentence
//! "oil.'  He"          5..7, after '.'                      // the judge decides its class
//! "God.\n  Then"       none: the run touches a line break
//! "a \u{a0} b"         none: NoBreakSpace already speaks
//! verse 2 at 5: "God.  Then"   none: the run touches a verse edge
//! ```
//!
//! A run is interior when a non-space scalar stands on each side and no verse
//! starts or ends inside or beside it: `\v 2  text` and a trailing run before
//! the next `\v` are onion's `trim-text-edges`. Only U+0020 counts; a tab or
//! U+3000 is neither a member nor an interior neighbour.

use crate::judge::{SentenceSpacingConfig, TerminalTable, share_bp};
use crate::substrate::{BookAggregate, ScalarKey, is_run_atom, ride_of};
use crate::{HygieneClass, Verse};
use mise::unicode::class_of;

use super::HygieneFinding;

/// The marks that end a sentence in any corpus; the judge adds the glyphs the
/// corpus's own terminal table forces bare.
pub(crate) const SENTENCE_MARKS: [char; 4] = ['.', '?', '!', ':'];

/// One interior run, provisionally [`HygieneClass::DoubleSpace`], and the
/// mark it follows through any closing quotes or brackets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpaceRun {
    pub(crate) site: HygieneFinding,
    pub(crate) after: Option<ScalarKey>,
}

impl SpaceRun {
    pub const fn site(self) -> HygieneFinding {
        self.site
    }

    /// The nonletter before the run, quotes and closing brackets skipped.
    pub const fn after(self) -> Option<ScalarKey> {
        self.after
    }

    pub(crate) fn rebased(self, start: u32) -> Self {
        Self {
            site: self.site.rebased(start),
            ..self
        }
    }
}

/// Every verse edge in the chapter, ascending.
pub(crate) fn verse_edges(verses: &[Verse]) -> Vec<u32> {
    let mut edges: Vec<u32> = verses
        .iter()
        .flat_map(|verse| [verse.text().from(), verse.text().to()])
        .collect();
    edges.sort_unstable();
    edges.dedup();
    edges
}

/// Whether the space run `from..to` has a non-space scalar either side and
/// no verse edge in `from..=to`.
pub(crate) fn interior(text: &str, from: usize, to: usize, edges: &[u32]) -> bool {
    let beside = |c: Option<char>| c.is_some_and(|c| !c.is_whitespace());
    let edge = edges.partition_point(|edge| (*edge as usize) < from);
    beside(text[..from].chars().next_back())
        && beside(text[to..].chars().next())
        && edges.get(edge).is_none_or(|edge| *edge as usize > to)
}

/// The length of the U+0020 run ending at `at`, when it is interior.
pub(crate) fn gap_before(text: &str, at: usize, edges: &[u32]) -> Option<usize> {
    let bytes = text.as_bytes();
    let from = at - bytes[..at].iter().rev().take_while(|b| **b == b' ').count();
    (from < at && interior(text, from, at, edges)).then_some(at - from)
}

/// Every interior run of two or more spaces in one chapter's text.
pub(crate) fn space_runs(text: &str, edges: &[u32]) -> Vec<SpaceRun> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut end = 0;
    for from in memchr::memmem::find_iter(bytes, b"  ") {
        if from < end {
            continue;
        }
        end = from + bytes[from..].iter().take_while(|b| **b == b' ').count();
        if interior(text, from, end, edges) {
            out.push(SpaceRun {
                site: HygieneFinding::sited(text, HygieneClass::DoubleSpace, from, end),
                after: mark_before(&text[..from]),
            });
        }
    }
    out
}

/// The nonletter `head` ends with, skipping the quotes and brackets that ride
/// a handoff; `None` when a letter, digit, or nothing stands there.
fn mark_before(head: &str) -> Option<ScalarKey> {
    let c = head
        .chars()
        .rev()
        .find(|c| !(is_run_atom(class_of(*c)) && ride_of(*c).rides()))?;
    is_run_atom(class_of(c)).then(|| ScalarKey::of(c))
}

/// The glyphs that end a sentence here: [`SENTENCE_MARKS`] and every glyph
/// the terminal table forces bare, ascending.
pub(crate) fn sentence_marks(terminals: &TerminalTable) -> Vec<ScalarKey> {
    let mut marks: Vec<ScalarKey> = SENTENCE_MARKS
        .iter()
        .map(|c| ScalarKey::of(*c))
        .chain(
            terminals
                .forcing()
                .iter()
                .filter(|key| key.is_bare())
                .map(|key| key.glyph()),
        )
        .collect();
    marks.sort_unstable();
    marks.dedup();
    marks
}

/// Whether this corpus's doubles after a sentence's end are its minority.
///
/// ```text
/// single 2,000  double 15     75 bp < 2,000   → fire
/// single 3      double 900    singles under the floor → silent
/// single 600    double 400    4,000 bp        → silent
/// ```
pub(crate) fn sentence_doubles_fire(
    corpus: &[&BookAggregate],
    marks: &[ScalarKey],
    config: &SentenceSpacingConfig,
) -> bool {
    let (mut single, mut double) = (0u64, 0u64);
    for book in corpus {
        for (key, spacing) in book.spacing() {
            if marks.binary_search(key).is_ok() {
                single += u64::from(spacing.single);
                double += u64::from(spacing.double);
            }
        }
    }
    config.enabled
        && single >= u64::from(config.singles_min)
        && share_bp(double, single + double) < config.max_bp
}

/// The row a run publishes: `DoubleSpace` unless a sentence's end stands
/// before it, and then `DoubleSpaceAfterSentence` only when the vote fired.
pub(crate) fn judged(run: SpaceRun, marks: &[ScalarKey], fire: bool) -> Option<HygieneFinding> {
    match run.after {
        Some(mark) if marks.binary_search(&mark).is_ok() => {
            fire.then(|| run.site.reclassed(HygieneClass::DoubleSpaceAfterSentence))
        }
        _ => Some(run.site),
    }
}
