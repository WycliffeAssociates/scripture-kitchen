//! Coverage for the walk (walk.rs) and fold (fold.rs) behind the public
//! `ChapterRow`/`BookAggregate` surface, plus the hygiene sites the walk fills.

use super::*;
use crate::pass::{ChapterKey, analyze};
use crate::{BookKey, Chapter, Corpus, ProjectedBook, TextRange, Verse, VerseKey};

fn row(text: &str) -> ChapterRow {
    Substrate.map(ChapterInput {
        text,
        verses: &[],
        key: ChapterKey::new(BookKey::new(*b"MRK"), 1),
    })
}

fn aggregate(chapters: &[&str]) -> BookAggregate {
    let rows: Vec<ChapterRow> = chapters.iter().map(|text| row(text)).collect();
    let view: Vec<ChapterObs<&ChapterRow>> = rows
        .iter()
        .map(|obs| ChapterObs { start: 0, obs })
        .collect();
    fold_book(&view, &mut Edge::default())
}

fn count(row: &ChapterRow, c: char) -> u32 {
    row.scalars()
        .iter()
        .find(|entry| entry.0 == ScalarKey::of(c))
        .map_or(0, |entry| entry.1)
}

fn pair(row: &ChapterRow, c: char, prev: OuterClass, next: OuterClass) -> u32 {
    row.pairs()
        .iter()
        .find(|entry| entry.0 == PairKey::new(ScalarKey::of(c), prev, next))
        .map_or(0, |entry| entry.1)
}

#[test]
fn every_lane_is_sorted_by_key() {
    let row = row("He said, \u{201C}Go.\u{201D} 12,345 \u{967}\u{968}");
    assert!(row.scalars().windows(2).all(|w| w[0].0 < w[1].0));
    assert!(row.pairs().windows(2).all(|w| w[0].0 < w[1].0));
    assert!(row.follows().windows(2).all(|w| w[0].0 < w[1].0));
    let runs: Vec<(Vec<ScalarKey>, Option<Facing>)> = row
        .faced_runs()
        .map(|(atoms, facing, _)| (atoms.to_vec(), facing))
        .collect();
    assert!(runs.windows(2).all(|w| w[0] < w[1]));
}

/// The run's outer context decides which way a directionless quote faces.
#[test]
fn facing_is_read_off_the_classes_either_side_of_the_run() {
    use OuterClass::{Digit, Edge, Letter, Nonletter, Space};
    for (prev, next, facing) in [
        (Letter, Space, Facing::Closing),
        (Letter, Edge, Facing::Closing),
        (Digit, Space, Facing::Closing),
        (Space, Letter, Facing::Opening),
        (Edge, Digit, Facing::Opening),
        (Letter, Letter, Facing::Inside),
        (Edge, Space, Facing::Unknown),
        (Space, Space, Facing::Unknown),
        (Digit, Letter, Facing::Unknown),
        (Letter, Digit, Facing::Unknown),
        (Nonletter, Letter, Facing::Unknown),
    ] {
        assert_eq!(Facing::of(prev, next), facing, "{prev:?} {next:?}");
    }
}

/// A run holding `"` or `'` records its facing, one entry per facing; a run
/// holding neither records none.
#[test]
fn a_run_holding_a_directionless_quote_records_its_facing() {
    let one = row("said, \"go.\" who'. \"...x don't a \u{201C}b.\u{201D} 5\".\n.'");
    let faced: Vec<(String, Option<Facing>, u32)> = one
        .faced_runs()
        .map(|(atoms, facing, count)| {
            (
                atoms.iter().filter_map(|atom| atom.scalar()).collect(),
                facing,
                count,
            )
        })
        .collect();
    let has = |text: &str, facing| {
        faced
            .iter()
            .any(|(atoms, held, _)| atoms == text && *held == facing)
    };
    assert!(has("\"", Some(Facing::Opening)), "{faced:?}");
    assert!(has(".\"", Some(Facing::Closing)), "{faced:?}");
    assert!(has("'.", Some(Facing::Closing)), "{faced:?}");
    assert!(has("\"...", Some(Facing::Opening)), "{faced:?}");
    assert!(has("'", Some(Facing::Inside)), "{faced:?}");
    assert!(
        has("\".", Some(Facing::Closing)),
        "a digit before is Closing: {faced:?}"
    );
    assert!(
        has(".'", Some(Facing::Unknown)),
        "an edge both sides: {faced:?}"
    );
    assert!(has(",", None), "no quote, no facing: {faced:?}");
    assert!(
        has(".\u{201D}", None),
        "a curly quote says its own direction: {faced:?}"
    );

    let two = row("a.' b .'c");
    let entries: Vec<(Option<Facing>, u32)> = two
        .faced_runs()
        .map(|(_, facing, count)| (facing, count))
        .collect();
    assert_eq!(
        entries,
        vec![(Some(Facing::Opening), 1), (Some(Facing::Closing), 1)],
        "one sequence, two facings, two entries"
    );
    let folded = aggregate(&["a.' b", " c.' d .'e"]);
    let entries: Vec<(Option<Facing>, u32)> = folded
        .faced_runs()
        .map(|(_, facing, count)| (facing, count))
        .collect();
    assert_eq!(
        entries,
        vec![(Some(Facing::Opening), 1), (Some(Facing::Closing), 2)],
        "the fold merges by sequence and facing"
    );
}

/// Charter invariant 7: one lane, whatever the number system.
#[test]
fn every_decimal_digit_pools_under_one_key() {
    let row = row("7 \u{967}");
    assert_eq!(count(&row, '7'), 0);
    assert_eq!(count(&row, '\u{967}'), 0);
    assert_eq!(
        row.scalars()
            .iter()
            .find(|entry| entry.0 == ScalarKey::DIGITS)
            .map(|entry| entry.1),
        Some(2)
    );
}

/// Charter invariant 8: glue rides its base and never enters the inventory.
#[test]
fn glue_never_appears_as_a_scalar_a_pair_member_or_a_run_member() {
    let row = row("e\u{301} \u{915}\u{94d}\u{937} \u{915}\u{200d}\u{915}");
    for glue in ['\u{301}', '\u{94d}', '\u{200d}'] {
        assert_eq!(count(&row, glue), 0, "{glue:?} is in the inventory");
        assert!(
            row.pairs()
                .iter()
                .all(|entry| entry.0.scalar() != ScalarKey::of(glue)),
            "{glue:?} is a pair member"
        );
        assert!(
            row.runs()
                .all(|(atoms, _)| !atoms.contains(&ScalarKey::of(glue))),
            "{glue:?} is a run member"
        );
    }
}

/// The Swahili convention: an apostrophe wholly inside a word.
#[test]
fn a_word_medial_apostrophe_reads_letter_to_letter() {
    let row = row("ng'ombe ng'ombe");
    assert_eq!(pair(&row, '\'', OuterClass::Letter, OuterClass::Letter), 2);
    // A word is letters, glue, and digits, so the apostrophe splits one.
    assert_eq!(row.word_count(), 4);
}

/// A digit breaks a run and is never a member, so `600,000` is a lone comma
/// between two digits rather than a mixed run of six.
#[test]
fn a_digit_breaks_a_run() {
    let row = row("600,000");
    let runs: Vec<(Vec<ScalarKey>, u32)> = row
        .runs()
        .map(|(atoms, count)| (atoms.to_vec(), count))
        .collect();
    assert_eq!(runs, vec![(vec![ScalarKey::of(',')], 1)]);
    assert_eq!(pair(&row, ',', OuterClass::Digit, OuterClass::Digit), 1);
    assert_eq!(
        row.scalars()
            .iter()
            .find(|entry| entry.0 == ScalarKey::DIGITS)
            .map(|entry| entry.1),
        Some(6),
        "the digits still pool into the census"
    );
}

/// `130.` is a pure run of one, not a mixed run of four.
#[test]
fn a_digit_bearing_run_has_no_digit_atoms() {
    let row = row("130.");
    let runs: Vec<(Vec<ScalarKey>, u32)> = row
        .runs()
        .map(|(atoms, count)| (atoms.to_vec(), count))
        .collect();
    assert_eq!(runs, vec![(vec![ScalarKey::of('.')], 1)]);
    assert_eq!(
        row.run_lengths(),
        vec![(ScalarKey::of('.'), [1, 0, 0, 0, 0, 0])]
    );
}

#[test]
fn a_run_of_the_same_glyph_lands_in_its_own_length_bucket() {
    let lengths = row("a,b,,c,,,d,,,,,,,e").run_lengths();
    let commas = lengths
        .iter()
        .find(|entry| entry.0 == ScalarKey::of(','))
        .expect("commas");
    assert_eq!(commas.1, [1, 1, 1, 0, 0, 1]);
}

#[test]
fn a_terminal_records_the_casing_of_the_letter_it_hands_off_to() {
    let row = row("one. Two. three. \u{5d0}");
    let follows = row.follows();
    let dot = follows
        .iter()
        .find(|entry| entry.0 == FollowKey::new(ScalarKey::of('.'), false))
        .expect("the terminal");
    assert_eq!(dot.1.get(Case::Upper), 1);
    assert_eq!(dot.1.get(Case::Lower), 1);
    assert_eq!(dot.1.get(Case::Uncased), 1);
}

#[test]
fn an_empty_chapter_is_all_default_edges() {
    let row = row("");
    assert_eq!(row.lead(), Edge::default());
    assert_eq!(row.trail(), Edge::default());
    assert_eq!(row.scalar_count(), 0);
    assert_eq!(row.word_count(), 0);
}

#[test]
fn mapping_the_same_chapter_twice_gives_identical_rows() {
    let text = "He said, \u{201C}Go.\u{201D} 12,345 \u{915}\u{94d}\u{937}a";
    assert_eq!(row(text), row(text));
}

#[test]
fn a_crlf_variant_differs_only_where_the_cr_is() {
    let lf = row("one.\ntwo,\nthree");
    let crlf = row("one.\r\ntwo,\r\nthree");
    assert_eq!(count(&crlf, '\r'), 2);
    assert_eq!(count(&lf, '\r'), 0);
    let without_cr = |row: &ChapterRow| -> Vec<(ScalarKey, u32)> {
        row.scalars()
            .iter()
            .filter(|entry| entry.0 != ScalarKey::of('\r'))
            .copied()
            .collect()
    };
    assert_eq!(without_cr(&lf), without_cr(&crlf));
    assert_eq!(lf.pairs(), crlf.pairs());
    assert_eq!(lf.follows(), crlf.follows());
    assert_eq!(lf.word_count(), crlf.word_count());
    assert_eq!(lf.scalar_count() + 2, crlf.scalar_count());
}

fn assert_seam_agrees(whole: &str, split: &[&str]) {
    let one = aggregate(&[whole]);
    let many = aggregate(split);
    assert_eq!(one.pairs(), many.pairs(), "pairs across {split:?}");
    assert_eq!(one.follows(), many.follows(), "follows across {split:?}");
    assert_eq!(one.scalars(), many.scalars(), "scalars across {split:?}");
    assert_eq!(
        one.word_count(),
        many.word_count(),
        "words across {split:?}"
    );
}

#[test]
fn a_seam_resolves_to_the_counts_of_the_unsplit_text() {
    assert_seam_agrees("one. Two, three", &["one. ", "Two, three"]);
    assert_seam_agrees("one. Two, three", &["one.", " Two, three"]);
    assert_seam_agrees("one.Two", &["one.", "Two"]);
    assert_seam_agrees("a,b", &["a", ",", "b"]);
    assert_seam_agrees("one. \u{201C}Two", &["one. ", "\u{201C}Two"]);
    assert_seam_agrees("word", &["wo", "rd"]);
    assert_seam_agrees("one.  Two", &["one. ", " ", "Two"]);
    assert_seam_agrees("one. Two", &["one.", "", " Two"]);
    // A chapter ending in a digit: the pair reads across, the follow does not.
    assert_seam_agrees("one 12,345 two", &["one 12", ",345 two"]);
    assert_seam_agrees("one. 42 Two", &["one. 42", " Two"]);
    // A quote at a chapter's lead, or a chapter of nothing but one, still
    // marks the follow it passes on.
    assert_seam_agrees("one, \u{201C}Two", &["one,", " \u{201C}Two"]);
    assert_seam_agrees("one, \u{201C}Two", &["one, ", "\u{201C}", "Two"]);
    assert_seam_agrees("one, (Two", &["one, ", "(", "Two"]);
    assert_seam_agrees("one,\u{201D} two", &["one,\u{201D}", " two"]);
    // So does a closing bracket, on either side of the seam or alone.
    assert_seam_agrees("one.) two", &["one.)", " two"]);
    assert_seam_agrees("one.) two", &["one.", ") two"]);
    assert_seam_agrees("one. ) two", &["one. ", ")", " two"]);
    assert_seam_agrees("one.\u{201D}) two", &["one.\u{201D}", ") two"]);
    // A line break is an edge on either side of a seam, and the follow
    // still crosses it.
    assert_seam_agrees("one.\nTwo", &["one.\n", "Two"]);
    assert_seam_agrees("one.\nTwo", &["one.", "\nTwo"]);
    assert_seam_agrees("a ,\n,b", &["a ,", "\n", ",b"]);
    assert_seam_agrees("a\n,\nb", &["a\n", ",", "\nb"]);
}

/// A line break is structure: the projection writes `\q2` as a newline, so
/// the dash that opens JER's poetry line is not "after a space".
#[test]
fn a_line_break_neighbour_is_an_edge_and_a_space_is_a_space() {
    let row = row("a\n\u{2014}b c \u{2014}d e\u{2014}\r\nf\u{2028},");
    assert_eq!(
        pair(&row, '\u{2014}', OuterClass::Edge, OuterClass::Letter),
        1
    );
    assert_eq!(
        pair(&row, '\u{2014}', OuterClass::Space, OuterClass::Letter),
        1
    );
    assert_eq!(
        pair(&row, '\u{2014}', OuterClass::Letter, OuterClass::Edge),
        1
    );
    assert_eq!(pair(&row, ',', OuterClass::Edge, OuterClass::Edge), 1);
    let one = aggregate(&["one.\n", "Two"]);
    let dot = one
        .follows()
        .iter()
        .find(|entry| entry.0 == FollowKey::new(ScalarKey::of('.'), false))
        .expect("the follow crosses the seam");
    assert_eq!(dot.1.get(Case::Upper), 1);
}

/// A handoff is keyed by the last glyph that does not ride and by whether a
/// quote stood between: `,` and `, "` count apart, an opening bracket marks
/// nothing, and a word closes the chain.
#[test]
fn a_quote_between_glyph_and_letter_is_its_own_context() {
    let row = row("a, B, c, \u{201C}D, (e \u{201C}f g\u{2019}h");
    let key = |glyph: char, quoted: bool| FollowKey::new(ScalarKey::of(glyph), quoted);
    let upper_lower = |key: FollowKey| {
        row.follows()
            .iter()
            .find(|entry| entry.0 == key)
            .map(|entry| (entry.1.get(Case::Upper), entry.1.get(Case::Lower)))
    };
    assert_eq!(upper_lower(key(',', false)), Some((1, 2)));
    assert_eq!(upper_lower(key(',', true)), Some((1, 0)));
    assert_eq!(row.follows().len(), 2, "{:?}", row.follows());
}

/// A closing bracket marks the handoff it rides, so `forever.) to him` is the
/// period's bracketed context and not its bare one.
#[test]
fn a_closing_bracket_between_glyph_and_letter_is_its_own_context() {
    let row = row("a.) b. (C.) \u{201C}d, (e");
    let dot = FollowKey::new(ScalarKey::of('.'), false);
    let context = |key: FollowKey| {
        row.follows()
            .iter()
            .find(|entry| entry.0 == key)
            .map(|entry| (entry.1.get(Case::Upper), entry.1.get(Case::Lower)))
    };
    assert_eq!(context(dot.through_bracket()), Some((0, 1)));
    assert_eq!(context(dot), Some((1, 0)), "`. (C`: an opening bracket");
    assert_eq!(context(dot.through_quote().through_bracket()), Some((0, 1)));
    assert_eq!(
        context(FollowKey::new(ScalarKey::of(','), false)),
        Some((0, 1))
    );
    assert_eq!(row.follows().len(), 4, "{:?}", row.follows());
    assert!(dot < dot.through_quote() && dot.through_quote() < dot.through_bracket());
    assert_eq!(dot.through_bracket().glyph(), ScalarKey::of('.'));
    assert!(dot.is_bare() && !dot.through_bracket().is_bare());
}

/// The hygiene ruling, kept: a run abutting a masked `\c` is two runs.
#[test]
fn a_run_straddling_a_seam_stays_two_runs() {
    let one = aggregate(&["a,,b"]);
    let split = aggregate(&["a,", ",b"]);
    let shapes = |book: &BookAggregate| -> Vec<(Vec<ScalarKey>, u32)> {
        book.runs()
            .map(|(atoms, count)| (atoms.to_vec(), count))
            .collect()
    };
    assert_eq!(shapes(&one), vec![(vec![ScalarKey::of(','); 2], 1)]);
    assert_eq!(shapes(&split), vec![(vec![ScalarKey::of(',')], 2)]);
    // Everything else still reads as one string.
    assert_eq!(one.pairs(), split.pairs());
}

struct Book {
    key: BookKey,
    text: &'static str,
    chapters: Vec<Chapter>,
    verses: Vec<Verse>,
}

impl ProjectedBook for Book {
    fn key(&self) -> BookKey {
        self.key
    }

    fn text(&self) -> &str {
        self.text
    }

    fn chapters(&self) -> impl Iterator<Item = Chapter> {
        self.chapters.iter().copied()
    }

    fn verses(&self) -> impl Iterator<Item = Verse> {
        self.verses.iter().copied()
    }
}

fn book(key: &[u8; 3], text: &'static str, len: u32) -> Book {
    Book {
        key: BookKey::new(*key),
        text,
        chapters: vec![Chapter::new(1, TextRange::new(0, len).unwrap()).unwrap()],
        verses: vec![Verse::new(
            VerseKey::new(1, 1, 1).unwrap(),
            TextRange::new(0, len).unwrap(),
        )],
    }
}

/// Charter invariant 2: no state crosses a book, so the second book's
/// first chapter sees `Edge` on its left, not the first book's last scalar.
#[test]
fn every_book_folds_from_a_fresh_edge() {
    let books = vec![book(b"GEN", "a,", 2), book(b"MRK", ",b", 2)];
    let corpus = Corpus::try_new(&books).unwrap();
    // These books hold no hygiene site; the comma is under the rarity floor,
    // so what judging emits is its one site per book. The seam claim is the
    // three folds below.
    let rows = analyze(&corpus, &Substrate);
    assert_eq!(
        rows.rows()
            .iter()
            .map(|row| (row.book_idx().get(), row.from(), row.to()))
            .collect::<Vec<_>>(),
        vec![(0, 1, 2), (1, 0, 1)]
    );

    // The same two chapters inside one book resolve their seam; in two
    // books each keeps the `Edge` its own end saw.
    assert_eq!(
        aggregate(&["a,", ",b"]).pairs().to_vec(),
        vec![
            (
                PairKey::new(
                    ScalarKey::of(','),
                    OuterClass::Letter,
                    OuterClass::Nonletter
                ),
                1
            ),
            (
                PairKey::new(
                    ScalarKey::of(','),
                    OuterClass::Nonletter,
                    OuterClass::Letter
                ),
                1
            )
        ]
    );
    assert_eq!(
        aggregate(&["a,"]).pairs().to_vec(),
        vec![(
            PairKey::new(ScalarKey::of(','), OuterClass::Letter, OuterClass::Edge),
            1
        )]
    );
    assert_eq!(
        aggregate(&[",b"]).pairs().to_vec(),
        vec![(
            PairKey::new(ScalarKey::of(','), OuterClass::Edge, OuterClass::Letter),
            1
        )]
    );
}

/// The lanes are what a resident cache pays per chapter, so the inline
/// size is a fact worth pinning: it is 20% of the tier's median row. The
/// hygiene lane is 16 of these bytes and is almost always empty; the verse
/// lane is 16 more and is empty only for a chapter with no verse rows.
#[test]
fn the_row_and_its_edges_are_the_size_the_budget_assumes() {
    assert_eq!(size_of::<ChapterRow>(), 192);
    assert_eq!(size_of::<Edge>(), 20);
    assert_eq!(size_of::<VerseLength>(), 20);
    assert_eq!(size_of::<SpaceRun>(), 24);
}

/// Hygiene's four scalar classes, read off the lane the walk fills.
mod hygiene_sites {
    use crate::HygieneClass;

    fn rows(text: &str) -> Vec<(HygieneClass, u32, u32, u32)> {
        super::row(text)
            .hygiene()
            .iter()
            .map(|f| (f.class(), f.span().from(), f.span().to(), f.run()))
            .collect()
    }

    #[test]
    fn scalar_doc_example_is_exact() {
        let text = "a \u{301} \u{feff}b\u{a0}\u{a0}c\u{fdd0}";
        assert_eq!(
            rows(text),
            vec![
                (HygieneClass::FreeCombiningMark, 1, 4, 1),
                (HygieneClass::MisplacedFormat, 5, 8, 1),
                (HygieneClass::NoBreakSpace, 9, 13, 2),
                (HygieneClass::Noncharacter, 14, 17, 1),
            ]
        );
    }

    #[test]
    fn a_decomposed_graphemes_combining_mark_is_not_a_free_mark() {
        // rules/hygiene.md, required examples.
        assert!(rows("e\u{301}tait").is_empty());
        assert!(rows("\u{3b1}\u{314}\u{301}").is_empty());
        // Marks stacked on a real base stay silent however deep.
        assert!(rows("a\u{301}\u{308}\u{327}").is_empty());
    }

    #[test]
    fn a_bare_combining_mark_after_a_space_or_at_the_start_is_reported() {
        assert_eq!(
            rows("word \u{301}\u{308} next"),
            vec![(HygieneClass::FreeCombiningMark, 4, 9, 2)]
        );
        assert_eq!(
            rows("\u{301}word"),
            vec![(HygieneClass::FreeCombiningMark, 0, 2, 1)]
        );
        // A mark behind a control has no base either; the control run is
        // `HygieneBytes`' own row, not the walk's.
        assert_eq!(
            rows("a\0\u{301}b"),
            vec![(HygieneClass::FreeCombiningMark, 2, 4, 1)]
        );
    }

    #[test]
    fn zwj_and_zwnj_between_letters_are_silent() {
        // ZWJ/ZWNJ in Indic text never enters the inventory.
        assert!(rows("\u{915}\u{94d}\u{200d}\u{937}").is_empty());
        assert!(rows("\u{915}\u{94d}\u{200c}\u{937}").is_empty());
        assert!(rows("\u{62a}\u{200c}\u{62a}").is_empty());
        // The same joiner with nothing to join is reportable.
        assert_eq!(
            rows("\u{200d} a"),
            vec![(HygieneClass::MisplacedFormat, 0, 3, 1)]
        );
    }

    #[test]
    fn a_zero_width_space_between_letters_is_a_word_break() {
        assert!(rows("\u{1780}\u{17b6}\u{200b}\u{1793}").is_empty());
        assert!(rows("\u{e01}\u{200b}\u{e02}").is_empty());
        assert!(rows("a\u{200b}b").is_empty());
        assert_eq!(
            rows("a\u{200b} b"),
            vec![(HygieneClass::MisplacedFormat, 1, 4, 1)]
        );
    }

    #[test]
    fn a_stray_byte_order_mark_mid_text_is_reported() {
        assert_eq!(
            rows("in the\u{feff} beginning"),
            vec![(HygieneClass::MisplacedFormat, 6, 9, 1)]
        );
        // An Arabic number sign is Prepend: introducing a digit is its job.
        assert!(rows("\u{600}7").is_empty());
        // The span takes the space with it: a Prepend owns what follows.
        assert_eq!(
            rows("\u{600} "),
            vec![(HygieneClass::MisplacedFormat, 0, 3, 1)]
        );
    }

    #[test]
    fn noncharacters_are_reported_as_runs() {
        assert_eq!(
            rows("a\u{fdd0}\u{fdd1}b"),
            vec![(HygieneClass::Noncharacter, 1, 7, 2)]
        );
        assert_eq!(
            rows("a\u{ffff}b"),
            vec![(HygieneClass::Noncharacter, 1, 4, 1)]
        );
        assert_eq!(
            rows("a\u{10fffe}b"),
            vec![(HygieneClass::Noncharacter, 1, 5, 1)]
        );
        // U+FFFD keeps its own class and is a byte sweep's row, not one here.
        assert!(rows("a\u{fffd}b").is_empty());
    }

    #[test]
    fn nbsp_speaks_only_where_the_claim_is_deterministic() {
        // French spacing around punctuation is convention, not damage.
        assert!(rows("J\u{e9}sus\u{a0}: parle").is_empty());
        assert!(rows("\u{ab}\u{a0}mot\u{a0}\u{bb}").is_empty());
        assert_eq!(
            rows("word \u{a0}next"),
            vec![(HygieneClass::NoBreakSpace, 5, 7, 1)]
        );
        assert_eq!(
            rows("word\u{a0} next"),
            vec![(HygieneClass::NoBreakSpace, 4, 6, 1)]
        );
        assert_eq!(
            rows("\u{a0}word"),
            vec![(HygieneClass::NoBreakSpace, 0, 2, 1)]
        );
        assert_eq!(
            rows("word\u{a0}"),
            vec![(HygieneClass::NoBreakSpace, 4, 6, 1)]
        );
    }

    #[test]
    fn every_emitted_span_lies_on_atom_boundaries() {
        let text = "a\u{301}\0\u{301} \u{a0}\u{a0}\u{fdd0}\\\u{feff}\r\n\u{915}\u{94d}\u{937}";
        for finding in super::row(text).hygiene() {
            let span = finding.span();
            assert_eq!(
                crate::unicode::atoms::widen_to_atoms(text, span),
                span,
                "{:?} at {}..{} is not atom-aligned",
                finding.class(),
                span.from(),
                span.to()
            );
        }
    }

    type Site = (HygieneClass, u32, u32, u32, Placement, Anchor, bool, bool);

    /// Each row with its placement, anchor, one-unit bit, and lone-is-silent bit.
    fn sites(text: &str) -> Vec<Site> {
        super::row(text)
            .hygiene()
            .iter()
            .map(|f| {
                let site = f.site();
                (
                    f.class(),
                    f.span().from(),
                    f.span().to(),
                    f.run(),
                    site.placement(),
                    site.anchor(),
                    site.one_unit(),
                    site.lone_is_silent(),
                )
            })
            .collect()
    }

    use crate::{Anchor, Placement};
    use HygieneClass::{FreeCombiningMark, MisplacedFormat, NoBreakSpace, Noncharacter};
    use Placement::{Alone, AtEdge, BesideSpace, BetweenLetters, Other};

    #[test]
    fn a_no_break_space_is_placed_beside_a_space_at_an_edge_or_between_letters() {
        assert_eq!(
            sites("word \u{a0}next"),
            [(
                NoBreakSpace,
                5,
                7,
                1,
                BesideSpace,
                Anchor::Exact,
                true,
                false
            )]
        );
        assert_eq!(
            sites("\u{a0}word"),
            [(NoBreakSpace, 0, 2, 1, AtEdge, Anchor::Exact, true, false)]
        );
        assert_eq!(
            sites("word\u{a0}"),
            [(NoBreakSpace, 4, 6, 1, AtEdge, Anchor::Exact, true, false)]
        );
        // One NBSP between the letters would be silent, so keeping one fixes it.
        assert_eq!(
            sites("a\u{a0}\u{a0}b"),
            [(
                NoBreakSpace,
                1,
                5,
                2,
                BetweenLetters,
                Anchor::Exact,
                true,
                true
            )]
        );
    }

    #[test]
    fn a_no_break_space_before_a_mark_starts_a_span_the_mark_widens() {
        assert_eq!(
            sites(" \u{a0}\u{301}x"),
            [
                (
                    NoBreakSpace,
                    1,
                    5,
                    1,
                    BesideSpace,
                    Anchor::AtStart,
                    true,
                    false
                ),
                (
                    FreeCombiningMark,
                    1,
                    5,
                    1,
                    BesideSpace,
                    Anchor::AtEnd,
                    true,
                    false
                ),
            ]
        );
    }

    #[test]
    fn a_zero_width_non_joiner_before_a_space_ends_a_span_its_letter_starts() {
        assert_eq!(
            sites("\u{62a}\u{200c} \u{62a}"),
            [(
                MisplacedFormat,
                0,
                5,
                1,
                BesideSpace,
                Anchor::AtEnd,
                true,
                false
            )]
        );
        // The virama behind it seals the edge after it too, so the span takes
        // the conjunct on the left and the space on the right.
        assert_eq!(
            sites("\u{915}\u{94d}\u{200c} x"),
            [(
                MisplacedFormat,
                0,
                10,
                1,
                BesideSpace,
                Anchor::Neither,
                true,
                false
            )]
        );
        // Two between letters: one is the joiner's job.
        assert_eq!(
            sites("\u{62a}\u{200c}\u{200c}\u{62a}"),
            [(
                MisplacedFormat,
                0,
                8,
                2,
                BetweenLetters,
                Anchor::AtEnd,
                true,
                true
            )]
        );
    }

    #[test]
    fn zero_width_spaces_beside_a_space_or_doubled_between_letters() {
        assert_eq!(
            sites("\u{1780}\u{200b} \u{1781}"),
            [(
                MisplacedFormat,
                3,
                6,
                1,
                BesideSpace,
                Anchor::Exact,
                true,
                false
            )]
        );
        assert_eq!(
            sites("a\u{200b}\u{200b}b"),
            [(
                MisplacedFormat,
                1,
                7,
                2,
                BetweenLetters,
                Anchor::Exact,
                true,
                true
            )]
        );
        // A mixed run is not one scalar repeated, so no single one is kept.
        assert_eq!(
            sites("a\u{200b}\u{feff}b"),
            [(
                MisplacedFormat,
                1,
                7,
                2,
                BetweenLetters,
                Anchor::Exact,
                true,
                false
            )]
        );
    }

    #[test]
    fn a_byte_order_mark_mid_text_or_alone() {
        assert_eq!(
            sites("in the\u{feff} beginning"),
            [(
                MisplacedFormat,
                6,
                9,
                1,
                BesideSpace,
                Anchor::Exact,
                true,
                false
            )]
        );
        // A BOM between letters does no job a lone one would do either.
        assert_eq!(
            sites("a\u{feff}b"),
            [(
                MisplacedFormat,
                1,
                4,
                1,
                BetweenLetters,
                Anchor::Exact,
                true,
                false
            )]
        );
        assert_eq!(
            sites("\u{feff}"),
            [(MisplacedFormat, 0, 3, 1, Alone, Anchor::Exact, true, false)]
        );
        assert_eq!(
            sites("7\u{feff}8"),
            [(MisplacedFormat, 1, 4, 1, Other, Anchor::Exact, true, false)]
        );
    }

    #[test]
    fn an_astral_format_or_noncharacter_is_two_units() {
        assert_eq!(
            sites("a \u{e0001} b"),
            [(
                MisplacedFormat,
                2,
                6,
                1,
                BesideSpace,
                Anchor::Exact,
                false,
                false
            )]
        );
        assert_eq!(
            sites("a\u{1fffe}b"),
            [(
                Noncharacter,
                1,
                5,
                1,
                BetweenLetters,
                Anchor::Exact,
                false,
                false
            )]
        );
    }

    /// A chapter end is an edge of text, so a run abutting a masked `\c`
    /// is one finding per chapter — the hygiene ruling, kept.
    #[test]
    fn a_site_run_stops_at_the_chapter_edge() {
        assert_eq!(
            rows("a \u{301}\u{301}"),
            vec![(HygieneClass::FreeCombiningMark, 1, 6, 2)]
        );
        assert_eq!(
            rows("a \u{301}"),
            vec![(HygieneClass::FreeCombiningMark, 1, 4, 1)]
        );
        assert_eq!(
            rows("\u{301}"),
            vec![(HygieneClass::FreeCombiningMark, 0, 2, 1)]
        );
    }
}

const fn detached<O: Send + 'static>() {}

#[test]
fn a_substrate_observation_is_send_and_borrow_free() {
    detached::<<Substrate as ChapterPass>::Observation>();
}

/// Interior runs of two or more spaces: always named mid-sentence, named
/// after a sentence's end only where the corpus mostly puts one space there.
mod double_spaces {
    use super::*;
    use crate::{FindingKind, HygieneClass};

    /// One book, one chapter; each verse starts at the given offset.
    fn spaced(text: &str, starts: &[u32]) -> Vec<(HygieneClass, u32, u32, u32)> {
        let text: &'static str = Box::leak(text.to_string().into_boxed_str());
        let len = text.len() as u32;
        let ends = starts.iter().skip(1).copied().chain([len]);
        let verses = starts
            .iter()
            .zip(ends)
            .enumerate()
            .map(|(at, (from, to))| {
                let number = at as u16 + 1;
                Verse::new(
                    VerseKey::new(1, number, number).unwrap(),
                    TextRange::new(*from, to).unwrap(),
                )
            })
            .collect();
        let books = vec![Book {
            key: BookKey::new(*b"MRK"),
            text,
            chapters: vec![Chapter::new(1, TextRange::new(0, len).unwrap()).unwrap()],
            verses,
        }];
        let corpus = Corpus::try_new(&books).unwrap();
        analyze(&corpus, &Substrate)
            .rows()
            .iter()
            .filter_map(|row| match row.kind() {
                FindingKind::Hygiene(digest) => {
                    Some((digest.class(), row.from(), row.to(), digest.run()))
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_double_space_mid_sentence_fires_and_keeps_one() {
        let text = "according to the  will of God, and elders,  your brothers.";
        assert_eq!(
            spaced(text, &[0]),
            vec![
                (HygieneClass::DoubleSpace, 16, 18, 2),
                (HygieneClass::DoubleSpace, 42, 44, 2),
            ]
        );
        let site = super::row(text).spaces()[0].site().site();
        assert!(site.lone_is_silent());
    }

    #[test]
    fn a_run_touching_a_verse_edge_or_a_line_break_is_not_interior() {
        // `\v 2  Then`: verse 2 starts at the second space.
        assert!(spaced("God.  Then he went.", &[0, 5]).is_empty());
        // A trailing run before the next verse.
        assert!(spaced("God said so  Then he went.", &[0, 13]).is_empty());
        assert!(spaced("God said so\n  then he went.", &[0]).is_empty());
        assert!(spaced("  God said so.", &[0]).is_empty());
    }

    #[test]
    fn a_double_space_after_a_sentence_fires_where_one_is_the_habit() {
        let text = format!(
            "{}He said.  Then he went. Oil.'  He wrote.",
            "Go now. Then come! Why? So it is: Amen. ".repeat(10)
        );
        let fired = spaced(&text, &[0]);
        assert_eq!(fired.len(), 2);
        assert!(
            fired
                .iter()
                .all(|row| row.0 == HygieneClass::DoubleSpaceAfterSentence && row.3 == 2)
        );
    }

    #[test]
    fn a_corpus_that_types_two_spaces_after_every_sentence_is_silent() {
        let text = format!(
            "{}He said.  Then the  will.",
            "Go now.  Then come!  Why?  So it is.  ".repeat(10)
        );
        assert_eq!(
            spaced(&text, &[0]),
            vec![(HygieneClass::DoubleSpace, 398, 400, 2)]
        );
    }

    #[test]
    fn spaces_beside_a_no_break_space_are_left_to_no_break_space() {
        assert_eq!(
            spaced("a\u{a0}  b and c  \u{a0}d", &[0]),
            vec![
                (HygieneClass::NoBreakSpace, 1, 3, 1),
                (HygieneClass::NoBreakSpace, 14, 16, 1),
            ]
        );
    }
}
