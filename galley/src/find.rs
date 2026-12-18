//! Search over a book's projection, with the hits placed back in the source —
//! markup gaps and all.
//!
//! ```text
//! source   \v 1 Jesus wept.\f + \ft why\f* Then…
//! mask     ·····Jesus wept.················ Then…      · = dropped
//!
//! Find::literal("wept. Then").in_projection(&mask, source)
//!   → Hit { projected: 6..16, source: Split([11..16, 31..36]) }
//!
//! Find::literal("why").in_projection(&mask, source)
//!   → nothing: the footnote is not in this view
//!
//! Find::regex(r"(\w+)\. Then", false)?        feature `regex`
//!   → Hit { projected: 6..16, source: Split([11..16, 31..36]) }
//!     hits.replacement(&hit, "$1; then")  → "wept; then"
//! ```
//!
//! Replacement stays with the caller, because a hit is already source ranges
//! and source ranges are what `onion::Edit` takes:
//!
//! ```text
//! SourceSpan::Contiguous(at) => Edit::replace(at.start, at.end, text)
//! SourceSpan::Split(pieces)  => the caller's call, and only the caller's:
//!                              keep the markup between the pieces, or not
//! ```
//!
//! `find.md` beside this file is the contract: what `Split` means, why the
//! whole-word rule is `mise::words` rather than `sous_core`, and what the fold
//! costs.

use std::ops::Range;

use memchr::memmem;
use mise::words::{class_of, is_core, is_joiner, is_letter};

use crate::onion::Mask;
use crate::pantry::{BookId, Entry, Pantry, Role};

// ------------------------------------------------------------------ the hit

/// Where one hit sits in the source, once the mask has had its say.
///
/// A hit that never leaves one kept range is `Contiguous`. A hit that crosses
/// a masked gap is `Split`, one range per contiguous source piece: the offset
/// map knows the markup is there, so nothing here hands back a single range
/// that would swallow it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceSpan {
    Contiguous(Range<u32>),
    Split(Box<[Range<u32>]>),
}

impl SourceSpan {
    /// The pieces in source order, one for `Contiguous`.
    pub fn pieces(&self) -> impl Iterator<Item = &Range<u32>> {
        match self {
            Self::Contiguous(range) => std::slice::from_ref(range).iter(),
            Self::Split(pieces) => pieces.iter(),
        }
    }

    /// The first kept byte.
    pub fn start(&self) -> u32 {
        match self {
            Self::Contiguous(range) => range.start,
            Self::Split(pieces) => pieces[0].start,
        }
    }

    /// One past the last kept byte. NOT `start() + needle.len()`: the dropped
    /// bytes between the pieces sit inside this interval.
    pub fn end(&self) -> u32 {
        match self {
            Self::Contiguous(range) => range.end,
            Self::Split(pieces) => pieces[pieces.len() - 1].end,
        }
    }

    /// Whether the hit crosses at least one masked gap.
    pub fn is_split(&self) -> bool {
        matches!(self, Self::Split(_))
    }
}

/// One match: where it sits in the projection, and where its bytes are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    /// Half-open, in the mask's byte space — what a second search or a
    /// projected-coordinate consumer wants.
    pub projected: Range<u32>,
    pub source: SourceSpan,
}

// ----------------------------------------------------------------- the query

/// A needle plus its options, prepared once and run over many books.
pub struct Find<'n> {
    needle: &'n str,
    /// Over `needle`, or over its simple fold under `case_insensitive`.
    /// `'static` because a folded needle is owned here.
    finder: memmem::Finder<'static>,
    /// Byte length of whatever `finder` searches for.
    finder_len: usize,
    case_insensitive: bool,
    whole_word: bool,
    #[cfg(feature = "regex")]
    regex: Option<regex::Regex>,
}

impl<'n> Find<'n> {
    /// A case-sensitive, any-position search for `needle`.
    ///
    /// An empty needle matches nothing rather than matching everywhere.
    pub fn literal(needle: &'n str) -> Self {
        Self {
            needle,
            finder: memmem::Finder::new(needle.as_bytes()).into_owned(),
            finder_len: needle.len(),
            case_insensitive: false,
            whole_word: false,
            #[cfg(feature = "regex")]
            regex: None,
        }
    }

    /// A search for the `regex` crate's `pattern` over the projected text.
    ///
    /// `case_insensitive` is an argument because it is compiled in: the
    /// methods [`case_insensitive`](Self::case_insensitive) and
    /// [`whole_word`](Self::whole_word) change nothing here. Write `\b` for a
    /// word edge. An empty pattern matches nothing.
    #[cfg(feature = "regex")]
    pub fn regex(pattern: &'n str, case_insensitive: bool) -> Result<Self, regex::Error> {
        let regex = regex::RegexBuilder::new(pattern)
            .case_insensitive(case_insensitive)
            .build()?;
        Ok(Self {
            regex: Some(regex),
            ..Self::literal(pattern)
        })
    }

    /// Fold both sides with the simple lowercase fold before comparing.
    ///
    /// The fold is one scalar per scalar — the first of `char::to_lowercase`
    /// — so `ß` stays itself and `İ` loses its dot, exactly as
    /// `sous_core::words` folds. It is a convention check, not a collator.
    pub fn case_insensitive(mut self, on: bool) -> Self {
        if on == self.case_insensitive {
            return self;
        }
        self.case_insensitive = on;
        let folded = on.then(|| fold(self.needle));
        let searched = folded.as_deref().unwrap_or(self.needle);
        self.finder_len = searched.len();
        self.finder = memmem::Finder::new(searched.as_bytes()).into_owned();
        self
    }

    /// Require a word boundary on both sides under `mise::words`: letters plus
    /// glue, extended through one joiner with a letter either side.
    pub fn whole_word(mut self, on: bool) -> Self {
        self.whole_word = on;
        self
    }

    /// Every hit in one projection, leftmost-first.
    ///
    /// `source` must be the bytes `mask` was built from. The projection is
    /// materialized here and dropped with the iterator; the Pantry retains the
    /// mask, not the projected text.
    pub fn in_projection<'a>(&'a self, mask: &'a Mask, source: &[u8]) -> Hits<'a> {
        let projected = mask.text(source);
        let folded = self.case_insensitive.then(|| Folded::of(&projected));
        Hits {
            finder: &self.finder,
            finder_len: self.finder_len,
            whole_word: self.whole_word,
            empty: self.needle.is_empty(),
            mask,
            projected,
            folded,
            at: 0,
            #[cfg(feature = "regex")]
            regex: self.regex.as_ref(),
            #[cfg(feature = "regex")]
            last_end: None,
        }
    }

    /// Every hit in one registered book's verse-text projection.
    ///
    /// A book that retains no text and no projection — a reference registered
    /// without its text — has nothing to search and yields nothing.
    pub fn in_book<'a>(&'a self, book: &'a Entry<'_>) -> Hits<'a> {
        match (book.text(), book.mask()) {
            (Ok(text), Ok(mask)) => self.in_projection(mask, text.as_bytes()),
            _ => self.in_projection(&EMPTY_MASK, b""),
        }
    }

    /// Every hit in every book registered under `role`, in the Pantry's
    /// canonical book order. Books with no hit are left out.
    pub fn in_pantry(&self, pantry: &mut Pantry, role: Role) -> Vec<(BookId, Vec<Hit>)> {
        let ids: Vec<BookId> = pantry
            .books(role)
            .iter()
            .map(|(id, _)| id.clone())
            .collect();
        let mut out = Vec::new();
        for id in ids {
            let Some(entry) = pantry.book(&id) else {
                continue;
            };
            let hits: Vec<Hit> = self.in_book(&entry).collect();
            if !hits.is_empty() {
                out.push((id, hits));
            }
        }
        out
    }
}

/// The projection a text-less book searches: no ranges, so no hits.
static EMPTY_MASK: Mask = Mask {
    ranges: Vec::new(),
    starts: Vec::new(),
    notes: Vec::new(),
};

// ---------------------------------------------------------------- the search

/// The hits of one [`Find`] over one projection.
///
/// Owns the projected text, so the mask and the source it was built from need
/// not outlive the search.
pub struct Hits<'a> {
    finder: &'a memmem::Finder<'static>,
    finder_len: usize,
    whole_word: bool,
    empty: bool,
    mask: &'a Mask,
    projected: String,
    folded: Option<Folded>,
    /// Cursor into the haystack the finder reads.
    at: usize,
    #[cfg(feature = "regex")]
    regex: Option<&'a regex::Regex>,
    #[cfg(feature = "regex")]
    last_end: Option<usize>,
}

impl Hits<'_> {
    /// The projection these hits are placed in, borrowed rather than copied
    /// again.
    ///
    /// `Hit.projected` indexes THIS string, so a consumer that has to convert
    /// those offsets — to UTF-16 for an editor, or to a preview for a result
    /// card — reads them off here instead of masking the source a second time.
    /// The projection is materialized once per search and dropped with the
    /// iterator, so borrow it after collecting the hits and before letting the
    /// iterator go.
    pub fn projection(&self) -> &str {
        &self.projected
    }

    /// The text that replaces `hit`, one of these hits: `template` with `$1`
    /// and `${name}` filled from its captures, or `template` itself for a
    /// literal find.
    #[cfg(feature = "regex")]
    pub fn replacement(&self, hit: &Hit, template: &str) -> String {
        let Some(regex) = self.regex else {
            return template.to_owned();
        };
        let mut out = String::new();
        if let Some(captures) = regex.captures_at(&self.projected, hit.projected.start as usize) {
            captures.expand(template, &mut out);
        }
        out
    }

    /// `Regex::find_iter`'s walk: an empty match never touches the match
    /// before it.
    #[cfg(feature = "regex")]
    fn next_regex(&mut self, regex: &regex::Regex) -> Option<Hit> {
        let text = self.projected.as_str();
        if text.is_empty() {
            return None;
        }
        let mut found = regex.find_at(text, self.at)?;
        if found.is_empty() && self.last_end == Some(found.end()) {
            let next = text[found.end()..].chars().next()?;
            found = regex.find_at(text, found.end() + next.len_utf8())?;
        }
        self.at = found.end();
        self.last_end = Some(found.end());
        let (from, to) = (found.start() as u32, found.end() as u32);
        Some(Hit {
            projected: from..to,
            source: locate(self.mask, from, to),
        })
    }
}

impl Iterator for Hits<'_> {
    type Item = Hit;

    fn next(&mut self) -> Option<Hit> {
        if self.empty {
            return None;
        }
        #[cfg(feature = "regex")]
        if let Some(regex) = self.regex {
            return self.next_regex(regex);
        }
        let hay = self
            .folded
            .as_ref()
            .map_or(self.projected.as_bytes(), |f| f.text.as_bytes());
        loop {
            let found = self.at + self.finder.find(hay.get(self.at..)?)?;
            let end = found + self.finder_len;
            let (from, to) = match &self.folded {
                None => (found as u32, end as u32),
                Some(f) => (f.to_projected(found as u32), f.to_projected(end as u32)),
            };
            if self.whole_word && !is_whole_word(&self.projected, from as usize, to as usize) {
                // One byte, not one match: a rejected hit must not hide a
                // legal one that overlaps it.
                self.at = found + 1;
                continue;
            }
            self.at = end.max(found + 1);
            return Some(Hit {
                projected: from..to,
                source: locate(self.mask, from, to),
            });
        }
    }
}

/// The source pieces a projected interval covers, one per kept range it
/// touches.
fn locate(mask: &Mask, from: u32, to: u32) -> SourceSpan {
    let row = mask
        .starts
        .partition_point(|start| *start <= from)
        .saturating_sub(1);
    let range = &mask.ranges[row];
    let row_start = mask.starts[row];
    let row_end = row_start + (range.end - range.start);
    let first = range.start + (from - row_start)..range.start + (to.min(row_end) - row_start);
    // The overwhelmingly common shape, and the one that must not allocate:
    // a hit that never leaves the kept range it started in.
    if to <= row_end {
        return SourceSpan::Contiguous(first);
    }
    let mut pieces = vec![first];
    let mut cursor = row_end;
    let mut row = row + 1;
    while cursor < to {
        let range = &mask.ranges[row];
        let row_start = mask.starts[row];
        let row_end = row_start + (range.end - range.start);
        let stop = to.min(row_end);
        pieces.push(range.start..range.start + (stop - row_start));
        cursor = stop;
        row += 1;
    }
    SourceSpan::Split(pieces.into_boxed_slice())
}

// ------------------------------------------------------------------ the fold

/// A simple-folded copy of a projection, plus the offset map back.
///
/// The fold changes byte offsets — `İ` is two bytes and folds to one — but it
/// changes them at very few scalars, so the map records only the points where
/// the running difference moves. Pure-ASCII text records nothing and the
/// lookup is a length check.
struct Folded {
    text: String,
    /// `(folded offset, projected offset)` at every scalar where the running
    /// difference changes, ascending, plus a terminal entry when the text ends
    /// on a difference the last change did not already state.
    marks: Vec<(u32, u32)>,
}

impl Folded {
    fn of(projected: &str) -> Self {
        let mut text = String::with_capacity(projected.len());
        let mut marks = Vec::new();
        let mut delta = 0i64;
        for (at, scalar) in projected.char_indices() {
            let here = at as i64 - text.len() as i64;
            if here != delta {
                marks.push((text.len() as u32, at as u32));
                delta = here;
            }
            text.push(simple_fold(scalar));
        }
        if projected.len() as i64 - text.len() as i64 != delta {
            marks.push((text.len() as u32, projected.len() as u32));
        }
        Self { text, marks }
    }

    /// The projected offset of a folded SCALAR BOUNDARY. UTF-8 is
    /// self-synchronizing, so a match of valid UTF-8 is always on one.
    fn to_projected(&self, folded: u32) -> u32 {
        match self.marks.partition_point(|(at, _)| *at <= folded) {
            0 => folded,
            row => {
                let (at, projected) = self.marks[row - 1];
                projected + (folded - at)
            }
        }
    }
}

/// The simple lowercase fold of one scalar: the first of `char::to_lowercase`.
///
/// The ASCII arm is not an optimization of a different rule — `A`..`Z` lower to
/// `a`..`z` and nothing else moves — and it is what keeps the fold near memcpy
/// speed on Latin scripture, where the general path is a table lookup per
/// scalar (`find.md`, the fold row).
#[inline]
fn simple_fold(scalar: char) -> char {
    if scalar.is_ascii() {
        scalar.to_ascii_lowercase()
    } else {
        mise::words::fold(scalar)
    }
}

/// The simple lowercase fold, one scalar per scalar.
fn fold(text: &str) -> String {
    text.chars().map(simple_fold).collect()
}

// ------------------------------------------------------------- the word rule

/// Whether `hay[from..to]` is a whole word under `mise::words`: at each edge,
/// whether the scalar outside continues the run, or is a joiner with a letter
/// on both sides.
fn is_whole_word(hay: &str, from: usize, to: usize) -> bool {
    let first = hay[from..to].chars().next();
    let last = hay[from..to].chars().next_back();

    let mut back = hay[..from].chars().rev();
    let left = match back.next() {
        None => true,
        Some(prev) => {
            let class = class_of(prev);
            if is_core(class) {
                false
            } else if !is_joiner(prev) {
                true
            } else {
                let outer = back.next().is_some_and(|c| is_letter(class_of(c)));
                !(outer && first.is_some_and(|c| is_letter(class_of(c))))
            }
        }
    };
    if !left {
        return false;
    }

    let mut ahead = hay[to..].chars();
    match ahead.next() {
        None => true,
        Some(next) => {
            let class = class_of(next);
            if is_core(class) {
                false
            } else if !is_joiner(next) {
                true
            } else {
                let outer = ahead.next().is_some_and(|c| is_letter(class_of(c)));
                !(outer && last.is_some_and(|c| is_letter(class_of(c))))
            }
        }
    }
}

// ------------------------------------------------------------------ the wire

/// The buffer every `find` and `findAll` answers with: the rows declared and
/// generated, the envelope hand-written. See `find/wire/mod.rs`.
pub mod wire;

#[cfg(test)]
mod tests {
    use super::*;

    /// A whole-text identity projection: every byte kept, offsets unchanged.
    fn identity(text: &str) -> Mask {
        Mask {
            ranges: std::iter::once(0..text.len() as u32).collect(),
            starts: vec![0],
            notes: Vec::new(),
        }
    }

    fn hits(find: &Find<'_>, text: &str) -> Vec<Hit> {
        find.in_projection(&identity(text), text.as_bytes())
            .collect()
    }

    #[test]
    fn a_hit_inside_one_kept_range_is_contiguous() {
        let mask = Mask {
            ranges: vec![5..16, 31..39],
            starts: vec![0, 11],
            notes: Vec::new(),
        };
        let source = b"\\v 1 Jesus wept.\\f + \\ft why\\f* Then\xE2\x80\xA6";
        let found: Vec<Hit> = Find::literal("wept").in_projection(&mask, source).collect();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].projected, 6..10);
        assert_eq!(found[0].source, SourceSpan::Contiguous(11..15));
    }

    #[test]
    fn a_hit_across_a_gap_is_split_per_piece() {
        let mask = Mask {
            ranges: vec![5..16, 31..39],
            starts: vec![0, 11],
            notes: Vec::new(),
        };
        let source = b"\\v 1 Jesus wept.\\f + \\ft why\\f* Then\xE2\x80\xA6";
        let found: Vec<Hit> = Find::literal("wept. Then")
            .in_projection(&mask, source)
            .collect();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].projected, 6..16);
        assert_eq!(
            found[0].source,
            SourceSpan::Split(Box::new([11..16, 31..36]))
        );
        assert_eq!(found[0].source.start(), 11);
        assert_eq!(found[0].source.end(), 36);
    }

    #[test]
    fn an_empty_needle_matches_nothing() {
        assert!(hits(&Find::literal(""), "anything").is_empty());
    }

    #[test]
    fn whole_word_the_is_not_then() {
        let text = "the then other the";
        // `then` and the `the` inside `other` both match, and neither is a word.
        let all = hits(&Find::literal("the"), text);
        assert_eq!(all.len(), 4);
        let whole = hits(&Find::literal("the").whole_word(true), text);
        assert_eq!(
            whole
                .iter()
                .map(|h| h.projected.clone())
                .collect::<Vec<_>>(),
            vec![0..3, 15..18]
        );
    }

    #[test]
    fn one_medial_nonletter_joins_and_two_do_not() {
        // `mother-in-law` is one word, so its `in` is not whole; `a--b` is two
        // words, so the `b` is.
        let joined = hits(&Find::literal("in").whole_word(true), "mother-in-law");
        assert!(joined.is_empty());
        let split = hits(&Find::literal("b").whole_word(true), "a--b");
        assert_eq!(split.len(), 1);
        // A digit confirms nothing: `the-3` ends the word at the dash.
        let digit = hits(&Find::literal("the").whole_word(true), "the-3");
        assert_eq!(digit.len(), 1);
        // …but a digit beside a letter joins: `3rd` is one word.
        let riding = hits(&Find::literal("rd").whole_word(true), "3rd");
        assert!(riding.is_empty());
    }

    #[test]
    fn the_fold_maps_a_shortened_scalar_back() {
        // `İ` is two bytes and folds to one, so every offset after it moves.
        let text = "İ Melchizedek";
        let found = hits(&Find::literal("melchizedek").case_insensitive(true), text);
        assert_eq!(found.len(), 1);
        assert_eq!(&text[found[0].projected.start as usize..], "Melchizedek");
    }

    #[test]
    fn a_rejected_hit_does_not_hide_an_overlapping_one() {
        // `aa` at 0 is not a whole word; the one at 1 is.
        let found = hits(&Find::literal("aa").whole_word(true), "aaa aa");
        assert_eq!(
            found
                .iter()
                .map(|h| h.projected.clone())
                .collect::<Vec<_>>(),
            vec![4..6]
        );
    }

    #[cfg(feature = "regex")]
    #[test]
    fn regex_hits_are_find_iters() {
        for text in ["", "aab é b", "é", "xaé\nxa"] {
            for pattern in ["a*", "$", "(?m)^", r"\b", "x?", "é|", "a+"] {
                let want: Vec<Range<u32>> = regex::Regex::new(pattern)
                    .unwrap()
                    .find_iter(text)
                    .filter(|_| !text.is_empty())
                    .map(|m| m.start() as u32..m.end() as u32)
                    .collect();
                let got: Vec<Range<u32>> = hits(&Find::regex(pattern, false).unwrap(), text)
                    .into_iter()
                    .map(|hit| hit.projected)
                    .collect();
                assert_eq!(got, want, "{pattern:?} over {text:?}");
            }
        }
        assert!(hits(&Find::regex("", false).unwrap(), "anything").is_empty());
        assert!(Find::regex("(", false).is_err());
    }
}
