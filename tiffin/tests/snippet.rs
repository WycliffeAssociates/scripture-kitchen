//! A snippet brackets the word FTS5's unicode61 tokenizer matched: Latin
//! diacritics are gone, Greek accents stay, final sigma is sigma.

use tiffin::snippet;

#[test]
fn a_hit_is_bracketed_as_unicode61_folds_it() {
    assert_eq!(snippet("Elōhim created", "elohim", 4), "[Elōhim] created");
    assert_eq!(
        snippet("a cafe\u{301} open", "cafe", 4),
        "a [cafe\u{301}] open"
    );
    assert_eq!(snippet("Naïve Øre", "naive", 4), "[Naïve] Øre");
    assert_eq!(snippet("ὁ θεός ἦν", "θεόσ", 4), "ὁ [θεός] ἦν");
    assert_eq!(snippet("ὁ θεός ἦν", "θεος", 4), "ὁ θεός ἦν");
}
