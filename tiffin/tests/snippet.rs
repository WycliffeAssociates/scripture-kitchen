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

#[test]
fn a_note_hit_only_in_its_heading_shows_the_heading() {
    let note = tiffin::Note {
        book: reference::BookKey::new(*b"GEN"),
        scope: tiffin::notes::Scope::Verse,
        chapter: 1,
        verse: 1,
        to: None,
        id: None,
        quote: None,
        occurrence: None,
        support: None,
        heading: Some("In the beginning".into()),
        fields: None,
        usfm: "\\p Read as [a] summary.\n".into(),
    };
    assert_eq!(note.snippet("beginning"), "In the [beginning]");
    assert_eq!(note.snippet("summary"), "Read as [a] [summary].");
    assert_eq!(
        tiffin::snippet_hit("Read as [a] summary", "beginning", 4),
        None
    );
}

#[test]
fn a_cut_snippet_keeps_the_last_words_punctuation_but_not_the_next_word() {
    let text = "θεὸς comes first and has no article: it says what the Word is (ὁ λόγος, with the article, is the subject).";
    assert_eq!(
        snippet(text, "article", 12),
        "…comes first and has no [article]: it says what the Word is…"
    );
    assert_eq!(snippet("grace, and peace", "grace", 1), "[grace],…");
    assert_eq!(snippet("grace (and peace", "grace", 1), "[grace]…");
}

#[test]
fn a_plain_query_quotes_each_piece_as_the_words_fts5_sees() {
    assert_eq!(
        tiffin::plain_query("born-again  can't"),
        "\"born again\" \"can t\""
    );
    assert_eq!(
        tiffin::plain_query("NOT (x OR y*"),
        "\"NOT\" \"x\" \"OR\" \"y\""
    );
    assert_eq!(
        tiffin::plain_query("cafe\u{301} ὁ"),
        "\"cafe\u{301}\" \"ὁ\""
    );
    assert_eq!(tiffin::plain_query(" -- "), "");
    assert_eq!(
        snippet(
            "Ye must be born again.",
            &tiffin::plain_query("born-again"),
            12
        ),
        "Ye must be [born again]."
    );
}
