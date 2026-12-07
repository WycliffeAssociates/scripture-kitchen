//! Instrument: SHAPES — synthetic books, one verse per string.

use super::*;
use crate::{Chapter, TextRange};

struct Book {
    key: BookKey,
    text: String,
    verses: Vec<Verse>,
}

impl ProjectedBook for Book {
    fn key(&self) -> BookKey {
        self.key
    }

    fn text(&self) -> &str {
        &self.text
    }

    fn chapters(&self) -> impl Iterator<Item = Chapter> {
        let whole = TextRange::new(0, self.text.len() as u32).unwrap();
        std::iter::once(Chapter::new(1, whole).unwrap())
    }

    fn verses(&self) -> impl Iterator<Item = Verse> {
        self.verses.iter().copied()
    }
}

/// Chapter 1, verse n+1 for the n-th string.
fn book(key: &[u8; 3], verses: &[&str]) -> Book {
    let mut text = String::new();
    let mut rows = Vec::new();
    for (n, verse) in verses.iter().enumerate() {
        if n > 0 {
            text.push(' ');
        }
        let from = text.len() as u32;
        text.push_str(verse);
        let number = n as u16 + 1;
        rows.push(Verse::new(
            VerseKey::new(1, number, number).unwrap(),
            TextRange::new(from, text.len() as u32).unwrap(),
        ));
    }
    Book {
        key: BookKey::new(*key),
        text,
        verses: rows,
    }
}

/// `n` verses of `na <name> aile`, so the name stands where its capital is free.
fn said(name: &str, n: usize) -> Vec<String> {
    vec![format!("na {name} aile"); n]
}

fn verses(parts: &[(&str, usize)]) -> Vec<String> {
    parts.iter().flat_map(|(name, n)| said(name, *n)).collect()
}

fn target(parts: &[(&str, usize)]) -> TargetNames {
    let texts = verses(parts);
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    TargetNames::of(&[book(b"GEN", &refs)], &NameConfig::default())
}

type Shown = Vec<(String, u32, Vec<(String, u32, Verdict)>)>;

fn shown(groups: &[NameGroup]) -> Shown {
    groups
        .iter()
        .map(|group| {
            (
                group.head.shown.clone(),
                group.head.count,
                group
                    .variants
                    .iter()
                    .map(|variant| {
                        (
                            variant.spelling.shown.clone(),
                            variant.spelling.count,
                            variant.verdict,
                        )
                    })
                    .collect(),
            )
        })
        .collect()
}

fn groups(parts: &[(&str, usize)]) -> Shown {
    shown(&name_groups(&target(parts), &[], &NameConfig::default()))
}

const U: Verdict = Verdict::Unconfirmed;

fn row(
    head: &str,
    count: u32,
    variants: &[(&str, u32, Verdict)],
) -> (String, u32, Vec<(String, u32, Verdict)>) {
    (
        head.to_string(),
        count,
        variants
            .iter()
            .map(|(text, count, verdict)| (text.to_string(), *count, *verdict))
            .collect(),
    )
}

#[test]
fn rare_and_common_spellings_group_under_the_commonest() {
    assert_eq!(
        groups(&[
            ("Aaroni", 7),
            ("Aroni", 5),
            ("Aarone", 2),
            ("Aaron", 1),
            ("Egypto", 6),
            ("Egupto", 4),
            ("Yerusalemu", 3),
            ("Yerusaemu", 1),
        ]),
        [
            row(
                "Aaroni",
                7,
                &[("Aroni", 5, U), ("Aarone", 2, U), ("Aaron", 1, U)]
            ),
            row("Egypto", 6, &[("Egupto", 4, U)]),
            row("Yerusalemu", 3, &[("Yerusaemu", 1, U)]),
        ]
    );
}

#[test]
fn a_word_written_lowercase_where_its_capital_is_free_is_no_name() {
    let mut texts = verses(&[("Kuli", 2), ("Kulu", 2)]);
    texts.extend(vec!["bamo kuli aile".to_string(); 3]);
    texts.extend(vec!["Kula aile".to_string(); 3]);
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    let names = TargetNames::of(&[book(b"GEN", &refs)], &NameConfig::default());
    let found: Vec<&str> = names
        .spellings
        .iter()
        .map(|spelling| spelling.text.as_str())
        .collect();
    assert_eq!(
        found,
        ["kulu"],
        "kuli is lowercase 3 of 5 free times; Kula only opens verses"
    );
}

#[test]
fn two_edits_join_only_spellings_both_eight_long() {
    assert_eq!(
        groups(&[
            ("Pelishiti", 4),
            ("Filishiti", 2),
            ("Manasse", 4),
            ("Manaseh", 2),
            ("Yakobo", 4),
            ("Yokobe", 2)
        ]),
        [row("Pelishiti", 4, &[("Filishiti", 2, U)])]
    );
    let chars = |text: &str| text.chars().collect::<Vec<char>>();
    assert_eq!(
        osa_within(&chars("Egypto"), &chars("Egytpo"), 1),
        Some(1),
        "a swap is one edit"
    );
    assert_eq!(
        osa_within(&chars("Abcdefgh"), &chars("Abcdefxy"), 2),
        Some(2)
    );
    assert_eq!(osa_within(&chars("Abcdefg"), &chars("Abcdexy"), 1), None);
}

#[test]
fn symmetric_deletes_find_exactly_what_every_pair_compared_finds() {
    let texts = [
        "aaroni",
        "aroni",
        "aarone",
        "aaron",
        "egypto",
        "egupto",
        "egytpo",
        "yerusalemu",
        "yelusalemi",
        "yerusaemu",
        "muyerusalemu",
        "pelishiti",
        "filishiti",
        "philishiti",
        "manasse",
        "manaseh",
        "sioni",
        "simoni",
        "sidoni",
        "ab",
        "ba",
        "abc",
        "δαυιδ",
        "δαβιδ",
    ];
    let config = NameConfig::default();
    let chars: Vec<Vec<char>> = texts.iter().map(|text| text.chars().collect()).collect();
    let reach = |word: &[char]| if word.len() >= config.long_at { 2 } else { 1 };
    let mut every = Vec::new();
    for a in 0..texts.len() {
        for b in a + 1..texts.len() {
            if let Some(distance) =
                osa_within(&chars[a], &chars[b], reach(&chars[a]).min(reach(&chars[b])))
            {
                every.push((a, b, distance));
            }
        }
    }
    assert_eq!(neighbours(&texts, &config), every);
    assert!(every.contains(&(7, 8, 2)) && every.contains(&(19, 20, 1)));
}

#[test]
fn equal_counts_order_by_text_and_two_runs_agree() {
    let parts = [
        ("Simoni", 3),
        ("Sidoni", 3),
        ("Sioni", 3),
        ("Kenani", 3),
        ("Kenaani", 3),
    ];
    let first = groups(&parts);
    assert_eq!(
        first,
        [
            row("Kenaani", 3, &[("Kenani", 3, U)]),
            row("Sidoni", 3, &[("Simoni", 3, U), ("Sioni", 3, U)])
        ]
    );
    assert_eq!(groups(&parts), first);
}

/// The target, and an English source whose verse n pairs with the target's.
fn judged(target_verses: &[String], source_verses: &[String]) -> Shown {
    let target_refs: Vec<&str> = target_verses.iter().map(String::as_str).collect();
    let source_refs: Vec<&str> = source_verses.iter().map(String::as_str).collect();
    let config = NameConfig::default();
    let names = TargetNames::of(&[book(b"EXO", &target_refs)], &config);
    let source = book(b"EXO", &source_refs);
    let lane = SourceNames::of(&source);
    let keys: Vec<VerseKey> = source.verses().map(|verse| verse.key()).collect();
    let sources = [NameSource {
        book: BookKey::new(*b"EXO"),
        verses: &keys,
        names: &lane,
        crosswalk: None,
    }];
    shown(&name_groups(&names, &sources, &config))
}

fn english(name: &str, n: usize) -> Vec<String> {
    vec![format!("and {name} went"); n]
}

#[test]
fn the_source_confirms_one_name_and_drops_two_people() {
    let target = verses(&[("Aaroni", 3), ("Aroni", 2), ("Aramu", 3), ("Adamu", 2)]);
    let mut source = english("Aaron", 5);
    source.extend(english("Aram", 3));
    source.extend(english("Adam", 2));
    assert_eq!(
        judged(&target, &source),
        [
            row("Aaroni", 3, &[("Aroni", 2, Verdict::Confirmed)]),
            row("Aramu", 3, &[("Adamu", 2, Verdict::Dropped)]),
        ]
    );
}

#[test]
fn a_name_never_paired_to_a_source_verse_is_unconfirmed() {
    let target = verses(&[("Egypto", 3), ("Egupto", 2)]);
    assert_eq!(
        judged(&target, &english("Egypt", 3)),
        [row("Egypto", 3, &[("Egupto", 2, U)])],
        "the source stops before Egupto's verses"
    );
}

#[test]
fn an_uncased_source_confirms_nothing() {
    let target = verses(&[("Aaroni", 3), ("Aroni", 2)]);
    let source = vec!["ויבא אהרן".to_string(); 5];
    assert_eq!(
        judged(&target, &source),
        [row("Aaroni", 3, &[("Aroni", 2, U)])]
    );
}

#[test]
fn the_source_lane_keeps_a_name_that_opens_a_verse_and_drops_the() {
    let source = book(
        b"EXO",
        &[
            "Aaron went",
            "The man and the woman",
            "the end",
            "and Moses went",
            "The day of the man",
        ],
    );
    let lane = SourceNames::of(&source);
    assert_eq!(lane.len(), 5);
    let hashes = |text: &str| vec![word_hash(text)];
    assert_eq!(lane.verse(0), hashes("aaron"));
    assert_eq!(lane.verse(1), [] as [u32; 0]);
    assert_eq!(lane.verse(3), hashes("moses"));
    assert_eq!(lane.verse(4), [] as [u32; 0]);
}
