//! What a literal find promises about coordinates.
//!
//! Two instruments in one file, and the module says which is which per test:
//!
//! - SHAPES — hand-written USFM through the real `lex`/`cst`/`mask` pipeline,
//!   for the claims a corpus cannot state cleanly: a needle inside a footnote
//!   is unreachable, a needle across one is `Split`, `the` is not `then`, and
//!   a case-insensitive hit lands on the source bytes a naive `str::find`
//!   over the raw USFM would have found, and a reference is searched only
//!   when it kept its text.
//! - VOLUME — the whole test tier, `testData/exampleCorpora` (160 books,
//!   12.8 MB): every hit round-trips source → projected → source, every hit's
//!   source pieces re-read to the needle, and the whole-word rule restated in
//!   `galley::find` agrees with `sous_core::words` word for word.
//!
//! Absent corpus bytes are a loud failure, never a silent skip.

use std::path::PathBuf;

use sous_core::words::for_each_word;
use usfm_galley::find::{Find, Hit, Hits, SourceSpan};
use usfm_galley::onion::edit::{Edit, FixStr, apply, check_edits};
use usfm_galley::onion::{Filter, Mask, cst, lex, mask};
use usfm_galley::{Pantry, Retain, Role, SourceLanes};

// ------------------------------------------------------------------ fixtures

/// A book's verse-text mask, built through the real pipeline.
fn project(source: &str) -> Mask {
    let tokens = lex(source);
    let tree = cst::build(&tokens);
    mask(source.as_bytes(), &tokens, &tree, &Filter::verse_text())
}

/// The concatenated source bytes a hit names, markup skipped.
fn reread(source: &str, hit: &Hit) -> String {
    hit.source
        .pieces()
        .map(|piece| &source[piece.start as usize..piece.end as usize])
        .collect()
}

/// Every `.usfm` in the test tier, path and text.
fn tier() -> Vec<(PathBuf, String)> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../testData/exampleCorpora");
    let mut books = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        let entries =
            std::fs::read_dir(&dir).unwrap_or_else(|error| panic!("{}: {error}", dir.display()));
        for entry in entries {
            let path = entry.expect("readable entry").path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|ext| ext == "usfm") {
                let text = std::fs::read_to_string(&path)
                    .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
                books.push((path, text));
            }
        }
    }
    assert!(
        books.len() > 100,
        "the test tier is 160 books; {} found under {}",
        books.len(),
        root.display()
    );
    books.sort();
    books
}

// ------------------------------------------------------------------- SHAPES

const NOTED: &str = "\\id GEN\n\\c 1\n\\v 1 Jesus wept.\\f + \\ft why he wept\\f* Then he rose.\n";

#[test]
fn a_needle_inside_a_footnote_is_not_in_the_projection() {
    let mask = project(NOTED);
    // The words are in the source…
    assert!(NOTED.contains("why he wept"));
    // …and nowhere in the view a proofreader reads.
    assert_eq!(
        Find::literal("why he wept")
            .in_projection(&mask, NOTED.as_bytes())
            .count(),
        0
    );
}

#[test]
fn a_needle_across_a_footnote_gap_comes_back_split() {
    let mask = project(NOTED);
    let hits: Vec<Hit> = Find::literal("wept. Then")
        .in_projection(&mask, NOTED.as_bytes())
        .collect();
    assert_eq!(hits.len(), 1, "the projection joins the two sides");
    let SourceSpan::Split(pieces) = &hits[0].source else {
        panic!("a hit over a masked gap must be Split, got {:?}", hits[0]);
    };
    assert_eq!(pieces.len(), 2, "one piece per contiguous source run");
    // The pieces skip the note; a single range would have swallowed it.
    assert_eq!(reread(NOTED, &hits[0]), "wept. Then");
    assert!(
        NOTED[pieces[0].end as usize..pieces[1].start as usize].starts_with("\\f "),
        "the gap between the pieces is the note itself"
    );
}

/// The needles a message's queries hand a consumer: marks alone, which no
/// word rule touches, and a word whose case is the point.
#[test]
fn a_needle_of_marks_alone_and_a_case_sensitive_word_are_found() {
    const SOURCE: &str = "\\id ISA\n\\c 1\n\\v 1 'Hand them over;' On the way, on it; ';\n";
    let mask = project(SOURCE);
    let count = |find: Find<'_>| find.in_projection(&mask, SOURCE.as_bytes()).count();
    assert_eq!(count(Find::literal(";'")), 1);
    assert_eq!(count(Find::literal("';")), 1);
    assert_eq!(count(Find::literal("On").whole_word(true)), 1);
    assert_eq!(
        count(Find::literal("On").whole_word(true).case_insensitive(true)),
        2
    );
}

/// A reference is searchable exactly when it kept the text its projection
/// indexes — `Retain::Text` here, `keepText` at the wasm door.
#[test]
fn a_reference_is_searched_only_when_it_keeps_its_text() {
    let mut pantry = Pantry::new(1 << 20);
    let register = |pantry: &mut Pantry, id: &str, retain| {
        pantry
            .update_with(id, Role::Reference, retain, SourceLanes::LENGTHS, NOTED)
            .expect("a well-formed book");
    };
    register(&mut pantry, "ref/kept.usfm", Retain::Text);
    register(&mut pantry, "ref/lengths.usfm", Retain::ProductsOnly);

    let found = Find::literal("Jesus").in_pantry(&mut pantry, Role::Reference);
    assert_eq!(found.len(), 1, "only the reference that kept its text");
    assert_eq!(found[0].0.as_str(), "ref/kept.usfm");
    assert_eq!(reread(NOTED, &found[0].1[0]), "Jesus");
    // Text and projection travel together, and the verse lanes come anyway.
    assert!(pantry.searchable(&"ref/kept.usfm".into()));
    assert!(!pantry.searchable(&"ref/lengths.usfm".into()));
    for id in ["ref/kept.usfm", "ref/lengths.usfm"] {
        let entry = pantry.book(&id.into()).expect("a registered id");
        assert!(entry.verse_lengths().is_ok(), "{id} keeps its verse lanes");
    }
    // The projection a search reads is the one a target gets: the footnote is
    // out of the view here too.
    assert!(
        Find::literal("why he wept")
            .in_pantry(&mut pantry, Role::Reference)
            .is_empty()
    );
}

#[test]
fn whole_word_the_is_not_then() {
    let source = "\\id GEN\n\\c 1\n\\v 1 the theme of them, then the end.\n";
    let mask = project(source);
    let projected = mask.text(source.as_bytes());
    let words: Vec<String> = Find::literal("the")
        .whole_word(true)
        .in_projection(&mask, source.as_bytes())
        .map(|hit| reread(source, &hit))
        .collect();
    assert_eq!(words, vec!["the", "the"], "in {projected:?}");
    assert_eq!(
        Find::literal("the")
            .in_projection(&mask, source.as_bytes())
            .count(),
        5,
        "the, theme, them, then, the"
    );
}

#[test]
fn a_case_insensitive_hit_lands_on_the_raw_source_bytes() {
    let source =
        "\\id GEN\n\\c 14\n\\v 18 And MELCHIZEDEK king of Salem\\f + \\ft note\\f* met him.\n";
    let mask = project(source);
    let hits: Vec<Hit> = Find::literal("melchizedek")
        .case_insensitive(true)
        .in_projection(&mask, source.as_bytes())
        .collect();
    assert_eq!(hits.len(), 1);
    // The naive answer over the raw USFM, which is markup-free right there.
    let naive = source.find("MELCHIZEDEK").expect("in the source");
    assert_eq!(
        hits[0].source,
        SourceSpan::Contiguous(naive as u32..(naive + 11) as u32)
    );
    assert_eq!(reread(source, &hits[0]), "MELCHIZEDEK");
}

#[test]
fn a_folded_needle_that_changes_length_still_maps_back() {
    // `İ` is two source bytes and folds to one, so every folded offset after
    // it is short by one; the map is what puts the hit back.
    let source = "\\id GEN\n\\c 1\n\\v 1 İsa and MELCHIZEDEK.\n";
    let mask = project(source);
    let hits: Vec<Hit> = Find::literal("melchizedek")
        .case_insensitive(true)
        .in_projection(&mask, source.as_bytes())
        .collect();
    assert_eq!(hits.len(), 1);
    assert_eq!(reread(source, &hits[0]), "MELCHIZEDEK");
}

/// `source` with every hit of `find` replaced by what `text` gives for it,
/// through `Edit::replace` and `apply`.
fn replaced(find: &Find<'_>, source: &str, text: impl Fn(&Hits<'_>, &Hit) -> String) -> String {
    let mask = project(source);
    let mut hits = find.in_projection(&mask, source.as_bytes());
    let found: Vec<Hit> = hits.by_ref().collect();
    let mut edits = Vec::new();
    for hit in &found {
        let SourceSpan::Contiguous(at) = &hit.source else {
            panic!("{hit:?} crosses no note");
        };
        edits.extend(Edit::replace(at.start, at.end, &text(&hits, hit)));
    }
    check_edits(source.as_bytes(), &edits).expect("sorted, whole-scalar edits");
    String::from_utf8(apply(source.as_bytes(), &edits)).expect("UTF-8")
}

const MELCHIZEDEK: &str =
    "\\id GEN\n\\c 14\n\\p\n\\v 18 Melchizedek\\f + \\ft king\\f* came; Melchizedek blessed.\n";

#[test]
fn a_literal_hit_is_replaced_in_any_script() {
    let find = Find::literal("Melchizedek").whole_word(true);
    for name in ["Μελχισεδέκ", "मलिकिसिदक", "מַלְכִּי־צֶדֶק"]
    {
        assert!(name.len() > FixStr::CAP, "{name} takes several edits");
        assert_eq!(
            replaced(&find, MELCHIZEDEK, |_, _| name.to_owned()),
            MELCHIZEDEK.replace("Melchizedek", name)
        );
    }
}

// ------------------------------------------------------------------- VOLUME

/// A needle common enough to hit in every Latin book of the tier and short
/// enough to cross a masked gap often.
const COMMON: &str = "the";

/// Masked gaps per book the Split claim is proved on, and the scalars taken
/// from either side of one to make a needle out of it.
const SEAMS: usize = 8;
const CONTEXT: usize = 6;

#[test]
fn every_hit_round_trips_source_to_projected_to_source() {
    let mut total = 0u64;
    let mut split = 0u64;
    for (path, source) in tier() {
        let mask = project(&source);
        let projected = mask.text(source.as_bytes());
        for hit in Find::literal(COMMON).in_projection(&mask, source.as_bytes()) {
            total += 1;
            let where_ = || format!("{} at {:?}", path.display(), hit.projected);
            // The projected slice is the needle.
            assert_eq!(
                &projected[hit.projected.start as usize..hit.projected.end as usize],
                COMMON,
                "{}",
                where_()
            );
            // The source pieces re-read to the needle, markup skipped.
            assert_eq!(reread(&source, &hit), COMMON, "{}", where_());
            // projected -> source -> projected, on both edges.
            assert_eq!(
                mask.to_source(hit.projected.start),
                hit.source.start(),
                "{}",
                where_()
            );
            assert_eq!(
                mask.from_source(hit.source.start()),
                Some(hit.projected.start),
                "{}",
                where_()
            );
            let last = hit
                .source
                .pieces()
                .last()
                .expect("a hit has a piece")
                .clone();
            assert_eq!(
                mask.from_source(last.end - 1),
                Some(hit.projected.end - 1),
                "{}",
                where_()
            );
            // Every piece is inside a kept range and holds no markup.
            let bytes: u32 = hit.source.pieces().map(|p| p.end - p.start).sum();
            assert_eq!(bytes as usize, COMMON.len(), "{}", where_());
            if hit.source.is_split() {
                split += 1;
            }
        }

        // `the` never straddles a gap — markup does not fall inside a word —
        // so the Split half of the claim is proved where the gaps actually
        // are: a needle spanning a seam, taken from the projection itself and
        // used only when it is unambiguous there.
        for &start in mask.starts.iter().skip(1).take(SEAMS) {
            let seam = start as usize;
            let mut left = seam;
            for _ in 0..CONTEXT {
                match projected[..left].chars().next_back() {
                    Some(scalar) => left -= scalar.len_utf8(),
                    None => break,
                }
            }
            let mut right = seam;
            for _ in 0..CONTEXT {
                match projected[right..].chars().next() {
                    Some(scalar) => right += scalar.len_utf8(),
                    None => break,
                }
            }
            let needle = &projected[left..right];
            if left == seam || right == seam || projected.find(needle) != Some(left) {
                // The window ran off an end, or these bytes repeat earlier and
                // the leftmost hit is somebody else's. Nothing to prove here.
                continue;
            }
            let hit = Find::literal(needle)
                .in_projection(&mask, source.as_bytes())
                .next()
                .expect("the needle came out of this projection");
            assert!(
                hit.source.is_split(),
                "{}: {needle:?} spans the masked gap at {seam} and came back whole",
                path.display()
            );
            assert_eq!(reread(&source, &hit), needle, "{}", path.display());
            split += 1;
        }
    }
    assert!(total > 100_000, "only {total} hits over the tier");
    assert!(
        split > 200,
        "only {split} seams in 12.8 MB produced a Split hit"
    );
}

/// The one place the two rules are both in scope, so the one place their
/// agreement can be asserted rather than asserted about.
#[test]
fn whole_word_agrees_with_sous_core_words() {
    let mut checked = 0u64;
    for (path, source) in tier() {
        let mask = project(&source);
        let projected = mask.text(source.as_bytes());

        // Sous's answer: every word occurrence whose folded text is the needle.
        let mut theirs: Vec<(u32, u32)> = Vec::new();
        for_each_word(&projected, &[], |word| {
            let text = &projected[word.from as usize..word.to as usize];
            if text.len() == COMMON.len() && text.eq_ignore_ascii_case(COMMON) {
                theirs.push((word.from, word.to));
            }
        });

        // Galley's answer: every whole-word, case-insensitive hit.
        let ours: Vec<(u32, u32)> = Find::literal(COMMON)
            .case_insensitive(true)
            .whole_word(true)
            .in_projection(&mask, source.as_bytes())
            .map(|hit| (hit.projected.start, hit.projected.end))
            .collect();

        assert_eq!(ours, theirs, "{}", path.display());
        checked += theirs.len() as u64;
    }
    assert!(
        checked > 50_000,
        "only {checked} words compared over the tier"
    );
}

// --------------------------------------------------------------------- regex

#[cfg(feature = "regex")]
mod regex {
    use super::*;

    const WEPT: &str =
        "\\id JHN\n\\c 11\n\\p\n\\v 35 Jesus wept.\\f + \\ft why\\f* Then they said.\n";

    fn run(find: &Find<'_>, source: &str, template: &str) -> Vec<(Hit, String)> {
        let mask = project(source);
        let mut hits = find.in_projection(&mask, source.as_bytes());
        let found: Vec<Hit> = hits.by_ref().collect();
        found
            .into_iter()
            .map(|hit| {
                let text = hits.replacement(&hit, template);
                (hit, text)
            })
            .collect()
    }

    fn texts(find: &Find<'_>, source: &str) -> Vec<String> {
        run(find, source, "")
            .iter()
            .map(|(hit, _)| reread(source, hit))
            .collect()
    }

    #[test]
    fn a_pattern_crossing_a_footnote_is_split_and_cannot_see_inside_it() {
        let find = Find::regex(r"w\w+\.\s+T\w+", false).unwrap();
        let found = run(&find, WEPT, "");
        assert_eq!(found.len(), 1);
        let at = WEPT.find("wept.").unwrap() as u32;
        let then = WEPT.find(" Then").unwrap() as u32;
        assert_eq!(
            found[0].0.source,
            SourceSpan::Split(Box::new([at..at + 5, then..then + 5]))
        );
        assert!(texts(&Find::regex("why", false).unwrap(), WEPT).is_empty());
    }

    #[test]
    fn case_insensitive_is_the_builders() {
        assert_eq!(
            texts(&Find::regex(r"\bthe\w", false).unwrap(), WEPT),
            ["they"]
        );
        assert_eq!(
            texts(&Find::regex(r"\bthe\w", true).unwrap(), WEPT),
            ["Then", "they"]
        );
    }

    #[test]
    fn a_replacement_fills_groups_by_number_and_name() {
        let find = Find::regex(r"(\w+) (?<verb>wept|said)\b", false).unwrap();
        let found = run(&find, WEPT, "${verb} $1");
        let filled: Vec<&str> = found.iter().map(|(_, text)| text.as_str()).collect();
        assert_eq!(filled, ["wept Jesus", "said they"]);

        let mut edited = WEPT.to_owned();
        for (hit, text) in found.iter().rev() {
            let SourceSpan::Contiguous(at) = &hit.source else {
                panic!("{hit:?} crosses no note");
            };
            edited.replace_range(at.start as usize..at.end as usize, text);
        }
        assert!(edited.contains("\\v 35 wept Jesus.\\f + \\ft why\\f* Then said they."));

        let literal = run(&Find::literal("wept"), WEPT, "$1");
        assert_eq!(literal[0].1, "$1");
    }

    #[test]
    fn a_pattern_is_replaced_in_any_script() {
        let filled = |find: &Find<'_>, source: &str, template: &str| {
            replaced(find, source, |hits, hit| hits.replacement(hit, template))
        };
        let find = Find::regex(r"\bM(\w+)k\b", false).unwrap();
        for name in ["Μελχισεδέκ", "मलिकिसिदक"] {
            assert_eq!(
                filled(&find, MELCHIZEDEK, &format!("{name} ($1)")),
                MELCHIZEDEK.replace("Melchizedek", &format!("{name} (elchizede)"))
            );
        }
        let greek = filled(&find, MELCHIZEDEK, "Μελχισεδέκ");
        let back = Find::regex(r"Μελ(\p{Greek}+)", false).unwrap();
        assert_eq!(
            filled(&back, &greek, "मलि${1}"),
            MELCHIZEDEK.replace("Melchizedek", "मलिχισεδέκ"),
            "a group's own text is as free"
        );
    }

    #[test]
    fn a_word_edge_breaks_at_a_joiner_and_whole_word_does_not() {
        let source = "\\id RUT\n\\c 1\n\\p\n\\v 14 her mother-in-law\n";
        assert_eq!(
            texts(&Find::regex(r"\blaw\b", false).unwrap(), source),
            ["law"]
        );
        assert!(texts(&Find::literal("law").whole_word(true), source).is_empty());
    }

    #[test]
    fn a_book_with_no_text_to_search_has_no_hits() {
        assert!(texts(&Find::regex("$", false).unwrap(), "\\id GEN\n").is_empty());
    }
}
