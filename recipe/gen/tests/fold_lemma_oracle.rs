//! `fold_lemma/1` against an independent reading of its rule: unicode-normalization's NFD and
//! combining-mark test, std's lowercase. Over every scalar UCD 17.0.0 assigns in its blocks
//! (unicode-normalization may know a later version) and every word and lemma of the fixture
//! TSVs.

use recipe::{Fold, fold_lemma};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

const BLOCKS: [(u32, u32); 5] = [
    (0x0300, 0x036F),
    (0x0370, 0x03FF),
    (0x0590, 0x05FF),
    (0x1F00, 0x1FFF),
    (0xFB1D, 0xFB4F),
];
const ASSIGNED: &str = include_str!("../../../sous-chef/core/testdata/ucd/UnicodeData-lemma.txt");
const GREEK: &str = include_str!("../../fixtures/macula-greek.tsv");
const HEBREW: &str = include_str!("../../fixtures/macula-hebrew.tsv");

fn in_blocks(c: char) -> bool {
    BLOCKS
        .iter()
        .any(|&(lo, hi)| (lo..=hi).contains(&u32::from(c)))
}

fn reference_key(text: &str) -> String {
    let mapped: String = text
        .nfd()
        .filter_map(|c| match c {
            '\u{0300}' => Some('\u{0301}'),
            '\u{03C2}' => Some('\u{03C3}'),
            '\'' | '\u{02BC}' | '\u{1FBD}' => Some('\u{2019}'),
            '\u{0591}'..='\u{05AF}' | '\u{05BD}' | '\u{200D}' | '\u{2060}' => None,
            c if c.is_ascii() || in_blocks(c) => {
                let mut lower = c.to_lowercase();
                let first = lower.next().expect("a lowercase");
                assert!(
                    lower.next().is_none(),
                    "U+{:04X} lowercases to one scalar",
                    c as u32
                );
                Some(first)
            }
            c => Some(c),
        })
        .collect();
    mapped.nfd().collect()
}

fn reference_loose(text: &str) -> String {
    reference_key(text)
        .chars()
        .filter(|&c| !is_combining_mark(c) && c != '\u{05BE}')
        .map(|c| match c {
            '\u{05DA}' => '\u{05DB}',
            '\u{05DD}' => '\u{05DE}',
            '\u{05DF}' => '\u{05E0}',
            '\u{05E3}' => '\u{05E4}',
            '\u{05E5}' => '\u{05E6}',
            c => c,
        })
        .collect()
}

fn agree(text: &str) {
    assert_eq!(
        fold_lemma(text, Fold::Key),
        reference_key(text),
        "Key of {text:?} {:04X?}",
        text.chars().map(u32::from).collect::<Vec<_>>()
    );
    assert_eq!(
        fold_lemma(text, Fold::Loose),
        reference_loose(text),
        "Loose of {text:?}"
    );
}

#[test]
fn every_scalar_in_the_blocks_folds_as_nfd_says() {
    let assigned: Vec<char> = ASSIGNED
        .lines()
        .map(|line| u32::from_str_radix(line.split(';').next().unwrap(), 16).unwrap())
        .map(|cp| char::from_u32(cp).unwrap())
        .collect();
    assert!(assigned.iter().all(|&c| in_blocks(c)));
    for &c in &assigned {
        agree(&c.to_string());
        agree(&format!("a{c}\u{301}\u{5B8}\u{314}"));
        agree(&format!("{c}{c}\u{300}"));
    }
    assert_eq!(assigned.len(), 614);
}

#[test]
fn every_word_and_lemma_of_the_fixtures_folds_as_nfd_says() {
    let mut cells = 0;
    for tsv in [GREEK, HEBREW] {
        let mut lines = tsv.lines();
        let head: Vec<&str> = lines.next().unwrap().split('\t').collect();
        let columns: Vec<usize> = ["text", "lemma", "normalized"]
            .iter()
            .filter_map(|name| head.iter().position(|h| h == name))
            .collect();
        for line in lines {
            let fields: Vec<&str> = line.split('\t').collect();
            for &at in &columns {
                if let Some(cell) = fields.get(at) {
                    agree(cell);
                    agree(&cell.nfd().collect::<String>());
                    cells += 1;
                }
            }
        }
    }
    assert_eq!(cells, 734);
}
