//! Several texts side by side: one verse looked up in all of them, and a
//! book's rows in one order.

use std::collections::BTreeMap;

use canon::{BookKey, Passage, Scheme, SchemeBuilder, Shelf, ShelfError, Verse, scheme, schemes};

const GEN: BookKey = BookKey::new(*b"GEN");
const NUM: BookKey = BookKey::new(*b"NUM");
const KI1: BookKey = BookKey::new(*b"1KI");

fn v(text: &str) -> Verse {
    text.parse().unwrap()
}

fn named(name: &str) -> &'static Scheme {
    scheme(name).unwrap()
}

/// `"mine GEN 31:55 | ohb GEN 32:1"`; a text without the passage shows `-`.
fn show(passage: &Passage) -> String {
    let texts: Vec<String> = passage
        .texts
        .iter()
        .map(|(name, verses)| {
            let verses: Vec<String> = verses.iter().map(Verse::to_string).collect();
            match verses.is_empty() {
                true => format!("{name} -"),
                false => format!("{name} {}", verses.join(", ")),
            }
        })
        .collect();
    texts.join(" | ")
}

fn three() -> Shelf<'static> {
    Shelf::new([
        ("mine", named("eng")),
        ("ohb", named("org")),
        ("lxx", named("lxx")),
    ])
    .unwrap()
}

fn at(text: &str, verse: &str) -> String {
    show(&three().at(text, v(verse)).unwrap())
}

#[test]
fn a_verse_is_found_under_each_texts_own_number() {
    assert_eq!(at("mine", "GEN 31:3"), "ohb GEN 31:3 | lxx GEN 31:3");
    assert_eq!(at("mine", "GEN 31:55"), "ohb GEN 32:1 | lxx GEN 32:1");
    assert_eq!(at("ohb", "GEN 32:1"), "mine GEN 31:55 | lxx GEN 32:1");
}

#[test]
fn the_septuagints_reorderings_are_followed() {
    // The robe's collar.
    assert_eq!(at("lxx", "EXO 36:30"), "mine EXO 39:23 | ohb EXO 39:23");
    assert_eq!(at("ohb", "EXO 39:23"), "mine EXO 39:23 | lxx EXO 36:30");
    // Naboth's vineyard and Ben-Hadad's war change places.
    assert_eq!(at("lxx", "1KI 20:5"), "mine 1KI 21:5 | ohb 1KI 21:5");
    assert_eq!(at("mine", "1KI 20:5"), "ohb 1KI 20:5 | lxx 1KI 21:5");
}

#[test]
fn a_verse_a_text_lacks_comes_back_empty() {
    assert_eq!(at("ohb", "NUM 25:19"), "mine - | lxx NUM 26:1");
    // Not a verse of the text it is asked of.
    assert_eq!(at("ohb", "GEN 31:55"), "mine - | lxx -");
    assert_eq!(at("mine", "GEN 51:1"), "ohb - | lxx -");
}

#[test]
fn a_name_not_on_the_shelf_is_none() {
    assert_eq!(three().at("nope", v("GEN 1:1")), None);
    let passage = three().at("mine", v("GEN 31:55")).unwrap();
    assert_eq!(passage.verses("ohb"), Some(&[v("GEN 32:1")][..]));
    assert_eq!(passage.verses("mine"), None, "only the other texts");
}

#[test]
fn texts_may_share_a_scheme_but_not_a_name() {
    let eng = named("eng");
    let shelf = Shelf::new([("mine", eng), ("bsb", eng)]).unwrap();
    assert_eq!(
        show(&shelf.at("mine", v("PSA 13:5")).unwrap()),
        "bsb PSA 13:5"
    );
    // No merge shows between two texts that number alike.
    assert!(
        shelf
            .verses(BookKey::new(*b"PSA"))
            .iter()
            .all(|row| row.texts.iter().all(|(_, verses)| verses.len() == 1))
    );
    assert_eq!(
        Shelf::new([("mine", eng), ("mine", named("org"))]).unwrap_err(),
        ShelfError::RepeatedText("mine".into())
    );
}

#[test]
fn a_reviewed_scheme_stands_beside_the_built_in_ones() {
    let reviewed = |last| {
        let mut b = SchemeBuilder::new("reviewed").unwrap();
        b.book(GEN, vec![last, 25]).unwrap();
        b.map("GEN 1:31", "GEN 2:1").unwrap();
        b.build().unwrap()
    };
    let (one, other) = (reviewed(31), reviewed(32));
    let shelf = Shelf::new([("mine", &one), ("ohb", named("org"))]).unwrap();
    assert_eq!(
        show(&shelf.at("mine", v("GEN 1:31")).unwrap()),
        "ohb GEN 2:1"
    );
    assert_eq!(
        Shelf::new([("a", &one), ("b", &other)]).unwrap_err(),
        ShelfError::AmbiguousScheme("reviewed".into())
    );
}

/// The rows from the one holding `first` to the one holding `last`, both in
/// the shelf's first text.
fn rows(shelf: &Shelf, book: BookKey, first: &str, last: &str) -> Vec<String> {
    let rows = shelf.verses(book);
    let find = |verse: &str| {
        rows.iter()
            .position(|row| row.texts[0].1.contains(&v(verse)))
            .unwrap()
    };
    rows[find(first)..=find(last)].iter().map(show).collect()
}

#[test]
fn rows_step_through_a_chapter_the_schemes_split_differently() {
    assert_eq!(
        rows(&three(), GEN, "GEN 31:54", "GEN 32:1"),
        [
            "mine GEN 31:54 | ohb GEN 31:54 | lxx GEN 31:54",
            "mine GEN 31:55 | ohb GEN 32:1 | lxx GEN 32:1",
            "mine GEN 32:1 | ohb GEN 32:2 | lxx GEN 32:2",
        ]
    );
}

#[test]
fn a_verse_only_one_text_has_is_a_row_in_its_place() {
    let shelf = Shelf::new([("mine", named("eng")), ("ohb", named("org"))]).unwrap();
    assert_eq!(
        rows(&shelf, NUM, "NUM 25:18", "NUM 26:1"),
        [
            "mine NUM 25:18 | ohb NUM 25:18",
            "mine - | ohb NUM 25:19",
            "mine NUM 26:1 | ohb NUM 26:1",
        ]
    );
}

#[test]
fn rows_follow_the_first_text() {
    let greek_first = Shelf::new([("lxx", named("lxx")), ("ohb", named("org"))]).unwrap();
    assert_eq!(
        rows(&greek_first, KI1, "1KI 20:1", "1KI 20:2"),
        ["lxx 1KI 20:1 | ohb 1KI 21:1", "lxx 1KI 20:2 | ohb 1KI 21:2"]
    );
    let hebrew_first = Shelf::new([("ohb", named("org")), ("lxx", named("lxx"))]).unwrap();
    assert_eq!(
        rows(&hebrew_first, KI1, "1KI 20:1", "1KI 20:2"),
        ["ohb 1KI 20:1 | lxx 1KI 21:1", "ohb 1KI 20:2 | lxx 1KI 21:2"]
    );
}

#[test]
fn a_book_one_text_folds_into_another_still_has_rows() {
    let shelf = Shelf::new([("lxx", named("lxx")), ("ohb", named("org"))]).unwrap();
    let rows = shelf.verses(BookKey::new(*b"NEH"));
    assert_eq!(show(&rows[0]), "lxx EZR 11:1 | ohb NEH 1:1");
    assert!(shelf.verses(BookKey::new(*b"FRT")).is_empty());
}

/// Every built-in scheme on one shelf: no verse is in two rows or in none,
/// and what `at` answers for a verse is in that verse's row.
#[test]
fn every_verse_is_in_exactly_one_row() {
    let shelf = Shelf::new(schemes().iter().map(|s| (s.name(), s))).unwrap();
    for book in canon::books(canon::Canon::Protestant66) {
        let rows = shelf.verses(book.code);
        let mut row_of = BTreeMap::new();
        for (at, row) in rows.iter().enumerate() {
            for (name, verses) in &row.texts {
                for verse in verses {
                    let seen = row_of.insert((*name, verse.to_string()), at);
                    assert_eq!(seen, None, "{name} {verse} is in two rows");
                }
            }
        }
        for scheme in schemes() {
            let counts = scheme.verse_counts(book.code).unwrap_or_default();
            for (chapter, &last) in (1u16..).zip(counts) {
                for verse in 1..=last {
                    let v = Verse::new(book.code, chapter, verse);
                    let Some(&at) = row_of.get(&(scheme.name(), v.to_string())) else {
                        panic!("{} {v} is in no row", scheme.name());
                    };
                    for (name, there) in shelf.at(scheme.name(), v).unwrap().texts {
                        let row = rows[at].verses(name).unwrap();
                        assert!(
                            there.iter().all(|t| row.contains(t)),
                            "{} {v} reaches {name} outside its row",
                            scheme.name()
                        );
                    }
                }
            }
        }
    }
}
