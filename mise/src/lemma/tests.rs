use std::borrow::Cow;

use super::{Fold, fold_lemma};

fn key(text: &str) -> String {
    fold_lemma(text, Fold::Key).into_owned()
}

fn loose(text: &str) -> String {
    fold_lemma(text, Fold::Loose).into_owned()
}

#[test]
fn spellings_that_meet_and_spellings_that_do_not() {
    let rows: &[(&str, &str, &str, bool, bool)] = &[
        ("NFC and NFD", "θεός", "θε\u{3BF}\u{301}ς", true, true),
        ("grave for acute", "θεὸς", "θεός", true, true),
        ("oxia and tonos", "\u{1F71}", "\u{3AC}", true, true),
        (
            "oxia and tonos in a word",
            "λ\u{1F73}γω",
            "λ\u{3AD}γω",
            true,
            true,
        ),
        ("capital", "Θεός", "θεός", false, true),
        ("capital with breathing", "Ἰησοῦς", "ἰησοῦς", false, true),
        ("a name and a word", "Στέφανος", "στέφανος", false, true),
        ("final sigma", "θεός", "θεόσ", true, true),
        ("elision U+2019 and U+0027", "δι’", "δι'", true, true),
        ("elision U+02BC", "ἀλλʼ", "ἀλλ’", true, true),
        ("elision koronis", "δι\u{1FBD}", "δι’", true, true),
        (
            "iota subscript precomposed",
            "\u{1FF3}",
            "ω\u{345}",
            true,
            true,
        ),
        (
            "breathing and accent order",
            "\u{1F24}",
            "η\u{313}\u{301}",
            true,
            true,
        ),
        ("rough and smooth", "ἤ", "ἡ", false, true),
        ("diaeresis", "Ἠσαΐας", "Ἠσαιας", false, true),
        ("iota subscript kept", "ᾠδή", "ὠδή", false, true),
        ("cantillation", "אָמַ֣ר", "אָמַר", true, true),
        ("meteg", "הָֽאָרֶץ", "הָאָרֶץ", true, true),
        (
            "word joiner and ZWJ",
            "א\u{2060}ב\u{200D}ג",
            "אבג",
            true,
            true,
        ),
        ("points kept", "אָמַר", "אמר", false, true),
        ("vowels kept", "דָּבָר", "דֶּבֶר", false, true),
        ("dagesh kept", "בַּ", "בַ", false, true),
        ("shin and sin dots kept", "שׁ", "שׂ", false, true),
        (
            "dagesh and shin dot in either order",
            "ש\u{5BC}\u{5C1}",
            "ש\u{5C1}\u{5BC}",
            true,
            true,
        ),
        ("presentation form", "\u{FB2A}", "ש\u{5C1}", true, true),
        ("maqaf", "בֶּן־אָדָם", "בֶּןאָדָם", false, true),
        ("final letters", "מֶלֶךְ", "מלכ", false, true),
        ("all five finals", "ךםןףץ", "כמנפצ", false, true),
        ("different words", "λόγος", "λέγω", false, false),
    ];
    for &(why, a, b, at_key, at_loose) in rows {
        assert_eq!(key(a) == key(b), at_key, "{why} at Key: {a} {b}");
        assert_eq!(loose(a) == loose(b), at_loose, "{why} at Loose: {a} {b}");
    }
}

#[test]
fn keys_are_decomposed_and_loose_is_lowercase() {
    assert_eq!(key("θεὸς"), "θεο\u{301}σ");
    assert_eq!(key("Θεὸς"), "Θεο\u{301}σ");
    assert_eq!(loose("Θεὸς"), "θεοσ");
    assert_eq!(key("\u{1F85}"), "α\u{314}\u{301}\u{345}");
    assert_eq!(key("אָמַ֣ר"), "א\u{5B8}מ\u{5B7}ר");
    assert_eq!(loose("Ἠσαΐας"), "ησαιασ");
    assert_eq!(loose("בֶּן־אָדָם"), "בנאדמ");
}

#[test]
fn none_is_the_bytes_as_given() {
    for text in ["Θεὸς", "אָמַ֣ר", "δι'", ""] {
        assert!(matches!(fold_lemma(text, Fold::None), Cow::Borrowed(t) if t == text));
    }
    assert_eq!(Fold::default(), Fold::Key);
}

#[test]
fn a_spelling_already_folded_is_borrowed() {
    for text in [
        "amen",
        "Amen",
        "",
        "θεο\u{301}σ",
        "Θεο\u{301}σ",
        "א\u{5B8}מ\u{5B7}ר",
    ] {
        assert!(
            matches!(fold_lemma(text, Fold::Key), Cow::Borrowed(_)),
            "{text}"
        );
    }
    for text in ["amen", "ησαιασ", "אמר"] {
        assert!(
            matches!(fold_lemma(text, Fold::Loose), Cow::Borrowed(_)),
            "{text}"
        );
    }
    for text in ["δι'", "θεός", "θεὸς", "ש\u{5C1}\u{5BC}"] {
        assert!(
            matches!(fold_lemma(text, Fold::Key), Cow::Owned(_)),
            "{text}"
        );
    }
}

#[test]
fn folding_twice_changes_nothing() {
    for text in [
        "Θεὸς",
        "\u{1F85}",
        "δι\u{1FBD}",
        "אָמַ֣ר",
        "ש\u{5C1}\u{5BC}",
        "בֶּן־אָדָם",
    ] {
        for fold in [Fold::Key, Fold::Loose] {
            let once = fold_lemma(text, fold).into_owned();
            assert_eq!(fold_lemma(&once, fold), once, "{text} {fold:?}");
        }
    }
}

#[test]
fn outside_the_blocks_loose_lowercases_only_ascii() {
    assert_eq!(key("ÉLAN"), "ÉLAN");
    assert_eq!(loose("ÉLAN"), "Élan");
    assert_eq!(loose("Ж"), "Ж");
}
