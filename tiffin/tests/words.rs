//! Aligned and original-language Bibles read back as words: at a verse, by
//! Strong's number or lemma, and by a twl quote. Fixtures are verses cut from
//! unfoldingWord's en_ult, UGNT and UHB (CC BY-SA 4.0).

use std::path::PathBuf;

use reference::BookKey;
use tiffin::notes::Link;
use tiffin::{Container, Library, Value, Word};

fn fixture(name: &str) -> Container {
    Container::read(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/words")
            .join(name),
    )
    .unwrap()
}

fn library() -> Library {
    let library = Library::open(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    for name in ["en_ult", "ugnt", "uhb"] {
        library.install(name, &fixture(name), "0").unwrap();
    }
    library
}

fn link(book: &[u8; 3], chapter: u16, verse: u16, quote: &str, occurrence: i32) -> Link {
    Link {
        book: BookKey::new(*book),
        chapter,
        verse,
        id: None,
        tags: None,
        quote: Some(quote.to_owned()),
        occurrence: Some(occurrence),
        article: String::new(),
    }
}

fn shown(words: &[Word]) -> Vec<String> {
    words
        .iter()
        .map(|w| {
            format!(
                "{} {}:{} {} {}/{} {} {:?}",
                w.book,
                w.chapter,
                w.verse,
                w.content,
                w.occurrence,
                w.occurrences,
                w.strong.as_deref().unwrap_or("-"),
                w.text
            )
        })
        .collect()
}

#[test]
fn an_aligned_verse_reads_as_its_original_words_and_their_english() {
    let library = library();
    let ult = library.bible("en_ult").unwrap();
    let words = ult.words_at_str("JHN 3:16").unwrap();
    assert_eq!(
        shown(&words[..4]),
        [
            "JHN 3:16 γὰρ 1/1 G1063 \"For\"",
            "JHN 3:16 ὁ 1/2 G3588 \"God\"",
            "JHN 3:16 Θεὸς 1/1 G2316 \"God\"",
            "JHN 3:16 οὕτως 1/1 G3779 \"so\"",
        ]
    );
    assert_eq!(words[1].targets, words[2].targets);
    let perish = words.iter().find(|w| w.content == "ἀπόληται").unwrap();
    assert_eq!(
        (perish.targets.len(), perish.text.as_str()),
        (2, "would perish")
    );
    let only = words.iter().find(|w| w.content == "μονογενῆ").unwrap();
    assert_eq!(
        (only.targets.len(), only.text.as_str()),
        (3, "One and Only")
    );
    assert_eq!(words[2].targets, [1]);
    let book = ult.passage_str("JHN 3").unwrap().pieces[0]
        .usfm()
        .to_owned();
    let usfm = ult.passage_str("JHN").unwrap().pieces[0].usfm().to_owned();
    let targets = ult.targets(&words[2]).unwrap();
    assert_eq!(targets.len(), 1);
    let target = &targets[0];
    assert_eq!(
        (target.word, target.text.as_str(), target.utf16.clone()),
        (1, "God", 4..7)
    );
    assert_eq!(
        &usfm[target.bytes.start as usize..target.bytes.end as usize],
        "God"
    );
    let perished = ult.targets(perish).unwrap();
    assert_eq!(
        perished.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(),
        ["would", "perish"]
    );
    assert_eq!(words[2].lemma.as_deref(), Some("θεός"));
    assert_eq!(words[2].morph.as_deref(), Some("Gr,N,,,,,NMS,"));
    assert!(words.iter().all(|w| w.position.is_none()));
    let text = tiffin::text(&book, &tiffin::Preset::Reader.filter());
    assert!(
        text.contains("For God so loved the world") && !text.contains("θεός"),
        "{text}"
    );
}

#[test]
fn an_original_language_bible_is_its_own_words_in_order() {
    let library = library();
    let words = library
        .bible("ugnt")
        .unwrap()
        .words_at_str("JHN 3:16")
        .unwrap();
    assert_eq!(
        shown(&words[..5]),
        [
            "JHN 3:16 οὕτως 1/1 G3779 \"οὕτως\"",
            "JHN 3:16 γὰρ 1/1 G1063 \"γὰρ\"",
            "JHN 3:16 ἠγάπησεν 1/1 G0025 \"ἠγάπησεν\"",
            "JHN 3:16 ὁ 1/2 G3588 \"ὁ\"",
            "JHN 3:16 Θεὸς 1/1 G2316 \"Θεὸς\"",
        ]
    );
    assert_eq!(words[4].position, Some(5));
    let hebrew = library
        .bible("uhb")
        .unwrap()
        .words_at_str("GEN 1:1")
        .unwrap();
    assert_eq!(hebrew[0].strong.as_deref(), Some("H7225"));
    let title = library
        .bible("uhb")
        .unwrap()
        .words_at_str("PSA 3:0")
        .unwrap();
    assert_eq!(title[0].strong.as_deref(), Some("H4210"));
}

#[test]
fn a_concordance_finds_a_strongs_number_or_a_lemma_in_canon_order() {
    let library = library();
    let ult = library.bible("en_ult").unwrap();
    let god = shown(&ult.concordance("G2316", 100).unwrap());
    assert_eq!(god, shown(&ult.concordance("G23160", 100).unwrap()));
    assert_eq!(god, shown(&ult.concordance("θεός", 100).unwrap()));
    assert_eq!(
        god.iter()
            .map(|w| w.split(' ').take(3).collect::<Vec<_>>().join(" "))
            .collect::<Vec<_>>(),
        ["JHN 1:1 Θεόν", "JHN 1:1 Θεὸς", "JHN 3:16 Θεὸς"]
    );
    assert_eq!(ult.concordance("G2316", 2).unwrap().len(), 2);
    assert!(ult.concordance("G2316", 0).unwrap().is_empty());
    let beginning = ult.concordance("b:H7225", 100).unwrap();
    assert_eq!(beginning.len(), 1);
    assert_eq!(
        (beginning[0].strong.as_deref(), beginning[0].text.as_str()),
        (Some("H7225"), "In the beginning")
    );
    assert_eq!(
        library
            .bible("uhb")
            .unwrap()
            .concordance("H7225", 100)
            .unwrap()
            .len(),
        1
    );
    assert!(ult.concordance("G9999", 100).unwrap().is_empty());
}

#[test]
fn a_twl_quote_finds_its_words_exactly_with_the_original_and_approximately_without() {
    let library = library();
    let ult = library.bible("en_ult").unwrap();
    let ugnt = library.bible("ugnt").unwrap();
    let original = ugnt.words_at_str("JHN 3:16").unwrap();
    let god = link(b"JHN", 3, 16, "ὁ Θεὸς", 1);
    let exact = ult.link_words(&god, Some(&original)).unwrap();
    assert_eq!(exact.len(), 1);
    assert!(exact[0].exact);
    assert_eq!(
        shown(&exact[0].words),
        [
            "JHN 3:16 ὁ 1/2 G3588 \"God\"",
            "JHN 3:16 Θεὸς 1/1 G2316 \"God\""
        ]
    );
    let near = ult.link_words(&god, None).unwrap();
    assert_eq!((near.len(), near[0].exact), (1, false));
    assert_eq!(near[0].words, exact[0].words);
    let world = ult
        .link_words(&link(b"JHN", 3, 16, "κόσμον", 1), None)
        .unwrap();
    assert!(world[0].exact);
    let both = link(b"JHN", 3, 16, "ὁ", -1);
    assert_eq!(ult.link_words(&both, Some(&original)).unwrap().len(), 2);
    let apart = link(b"JHN", 3, 16, "ἠγάπησεν & κόσμον", 1);
    let found = ult.link_words(&apart, Some(&original)).unwrap();
    assert_eq!(found[0].words.len(), 2);
    assert!(
        ult.link_words(&link(b"JHN", 3, 16, "κόσμον ἠγάπησεν", 1), Some(&original))
            .unwrap()
            .is_empty()
    );
    assert!(
        ult.link_words(&link(b"JHN", 3, 16, "ὁ Θεὸς", 2), Some(&original))
            .unwrap()
            .is_empty()
    );
    let uhb = library.bible("uhb").unwrap();
    let title = link(b"PSA", 3, 0, "לְ\u{2060}דָוִ֑ד", 1);
    let found = ult
        .link_words(&title, Some(&uhb.words_at_str("PSA 3:0").unwrap()))
        .unwrap();
    assert_eq!(found[0].words[0].text, "of David");
}

#[test]
fn the_word_index_is_plain_sql_and_the_words_come_through_a_tiffin_view() {
    let library = library();
    let (_, rows) = library
        .select(
            "SELECT resource, book, chapter, verse FROM v2_word_search
             WHERE search MATCH 'g2316' ORDER BY resource, book, chapter, verse",
        )
        .unwrap();
    let text = |v: &Value| match v {
        Value::Text(t) => t.clone(),
        Value::Int(n) => n.to_string(),
        other => format!("{other:?}"),
    };
    let found: Vec<String> = rows
        .iter()
        .map(|r| r.iter().map(text).collect::<Vec<_>>().join(" "))
        .collect();
    assert_eq!(
        found,
        [
            "en_ult JHN 1 1",
            "en_ult JHN 3 16",
            "ugnt JHN 1 1",
            "ugnt JHN 3 16"
        ]
    );
    let (_, rows) = library
        .select(
            "SELECT words FROM tiffin_verse_words
             WHERE resource = 'en_ult' AND book = 'JHN' AND chapter = 3 AND verse = 16",
        )
        .unwrap();
    let json = text(&rows[0][0]);
    assert!(
        json.starts_with(r#"[{"seq":1,"strong":"G1063","lemma":"γάρ","morph":"Gr,CC,,,,,,,,","content":"γὰρ","occurrence":1,"occurrences":1,"text":"For","targets":[0]},{"seq":2,"#),
        "{json}"
    );
    let (_, rows) = library.select("SELECT tiffin_lemma_token('θεός')").unwrap();
    let token = text(&rows[0][0]);
    let (_, rows) = library
        .select(&format!(
            "SELECT count(*) FROM v2_word_search WHERE search MATCH '{token}'"
        ))
        .unwrap();
    assert_eq!(rows[0][0], Value::Int(4));
}

#[test]
fn the_word_index_follows_removes_reindexes_prebuilts_and_upgrades() {
    let path = std::env::temp_dir().join(format!(
        "tiffin-words-{}-{:?}.sqlite",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_file(&path);
    let count = |library: &Library| match &library
        .select("SELECT count(*) FROM word_text")
        .unwrap()
        .1[0][0]
    {
        Value::Int(n) => *n,
        other => panic!("{other:?}"),
    };
    {
        let library = Library::open(rusqlite::Connection::open(&path).unwrap()).unwrap();
        library.install("en_ult", &fixture("en_ult"), "0").unwrap();
        let indexed = count(&library);
        assert!(indexed > 0);
        library.reindex("en_ult").unwrap();
        assert_eq!(count(&library), indexed);
        library.install("ugnt", &fixture("ugnt"), "0").unwrap();
        assert!(library.remove("ugnt").unwrap());
        assert_eq!(count(&library), indexed);
    }
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            "DROP VIEW v2_word_search; DROP VIEW tiffin_verse_words; DROP TABLE word_text;",
        )
        .unwrap();
    }
    let reopened = Library::open(rusqlite::Connection::open(&path).unwrap()).unwrap();
    assert_eq!(
        reopened
            .bible("en_ult")
            .unwrap()
            .concordance("G2316", 10)
            .unwrap()
            .len(),
        3
    );
    let out = path.with_extension("tiffin.gz");
    reopened.export("en_ult", &out).unwrap();
    let bytes = std::fs::read(&out).unwrap();
    let fresh = Library::open(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    fresh
        .install_zip("en_ult", &bytes, &tiffin::sha256(&bytes))
        .unwrap();
    assert_eq!(
        fresh
            .bible("en_ult")
            .unwrap()
            .concordance("θεός", 10)
            .unwrap()
            .len(),
        3
    );
    drop(reopened);
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(&out);
}

fn inline(id: &str, usfm: &str) -> Library {
    let library = Library::open(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    library
        .install(
            id,
            &Container::new(vec![("TIT.usfm".into(), usfm.as_bytes().to_vec())]),
            "0",
        )
        .unwrap();
    library
}

#[test]
fn targets_count_and_measure_over_the_verse_text_as_verse_text_gives_it() {
    let library = library();
    let ult = library.bible("en_ult").unwrap();
    let words = ult.words_at_str("JHN 3:16").unwrap();
    let god = ult.targets(&words[2]).unwrap();
    assert_eq!(god[0].utf16, 4..7);

    let usfm = "\\id TIT\n\\c 1\n\\p \\v 1 a\\/b  c\n   \\zaln-s |x-strong=\"G2316\" x-lemma=\"θεός\" x-occurrence=\"1\" x-occurrences=\"1\" x-content=\"Θεὸς\"\\*\\w God|x-occurrence=\"1\" x-occurrences=\"1\"\\w*\\zaln-e\\* \\w x\\|y\\w*.\n";
    let library = inline("t", usfm);
    let bible = library.bible("t").unwrap();
    let text = tiffin::text(
        bible.passage_str("TIT 1:1").unwrap().pieces[0].usfm(),
        &tiffin::Preset::Reader.filter(),
    );
    assert_eq!(text, "a/b c God x|y.");
    let words = bible.words_at_str("TIT 1:1").unwrap();
    let mut split = Vec::new();
    mise::words::for_each_word(&text, |s, e| split.push(&text[s as usize..e as usize]));
    assert_eq!(split[usize::from(words[0].targets[0])], "God");
    let target = &bible.targets(&words[0]).unwrap()[0];
    assert_eq!((target.text.as_str(), target.utf16.clone()), ("God", 6..9));
    assert_eq!(
        &usfm[target.bytes.start as usize..target.bytes.end as usize],
        "God"
    );
}

#[test]
fn a_quote_matches_the_surface_form_case_and_all() {
    let usfm = "\\id TIT\n\\c 1\n\\p \\v 1 \
        \\zaln-s |x-strong=\"G2532\" x-lemma=\"καί\" x-occurrence=\"1\" x-occurrences=\"1\" x-content=\"Καὶ\"\\*\\w And\\w*\\zaln-e\\* \
        \\zaln-s |x-strong=\"G2532\" x-lemma=\"καί\" x-occurrence=\"1\" x-occurrences=\"1\" x-content=\"καὶ\"\\*\\w also\\w*\\zaln-e\\*\n";
    let original = "\\id TIT\n\\c 1\n\\p \\v 1 \\w Καὶ|lemma=\"καί\" strong=\"G2532\"\\w* \\w καὶ|lemma=\"καί\" strong=\"G2532\"\\w*\n";
    let library = inline("t", usfm);
    library
        .install(
            "o",
            &Container::new(vec![("TIT.usfm".into(), original.as_bytes().to_vec())]),
            "0",
        )
        .unwrap();
    let bible = library.bible("t").unwrap();
    let orig = library.bible("o").unwrap().words_at_str("TIT 1:1").unwrap();
    let mut quote = link(b"TIT", 1, 1, "καὶ", 1);
    for original in [Some(orig.as_slice()), None] {
        let found = bible.link_words(&quote, original).unwrap();
        assert_eq!(found.len(), 1, "{original:?}");
        assert!(found[0].exact);
        assert_eq!(found[0].words[0].text, "also");
    }
    quote.occurrence = Some(2);
    assert!(bible.link_words(&quote, Some(&orig)).unwrap().is_empty());
}

#[test]
fn an_english_bible_tagged_with_strongs_is_no_original() {
    let usfm = "\\id JHN\n\\c 3\n\\p \\v 16 For \\w God|strong=\"G2316\"\\w* so \\w loved|lemma=\"ἀγαπάω\" strong=\"G25\"\\w* the world.\n";
    let library = inline("kjv", usfm);
    let kjv = library.bible("kjv").unwrap();
    let words = kjv.words_at_str("JHN 3:16").unwrap();
    assert_eq!(words.len(), 2);
    assert!(words.iter().all(|w| w.position.is_none()));
    assert_eq!(kjv.concordance("G2316", 10).unwrap().len(), 1);
    assert!(
        kjv.link_words(&link(b"JHN", 3, 16, "God", 1), None)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_strongs_letter_suffix_is_one_key_in_either_case() {
    let library = library();
    let uhb = library.bible("uhb").unwrap();
    let created = uhb.concordance("H1254a", 10).unwrap();
    assert_eq!(created.len(), 1);
    assert_eq!(uhb.concordance("H1254A", 10).unwrap(), created);
}

#[test]
fn a_lemma_is_one_key_however_it_is_accented_or_cantillated() {
    let usfm = "\\id TIT\n\\c 1\n\\p \\v 1 \\w θεὸς|lemma=\"θεὸς\" strong=\"G2316\"\\w*\n\\v 2 \\w θεός|lemma=\"θεός\" strong=\"G2316\"\\w*\n\\v 3 \\w אָמַ֣ר|lemma=\"אָמַ֣ר\" strong=\"H0559\"\\w*\n";
    let library = inline("t", usfm);
    let bible = library.bible("t").unwrap();
    let grave = bible.concordance("θεὸς", 10).unwrap();
    assert_eq!(grave.len(), 2);
    assert_eq!(grave, bible.concordance("θεός", 10).unwrap());
    let plain = bible.concordance("אָמַר", 10).unwrap();
    assert_eq!(plain.len(), 1);
    assert_eq!(plain[0].verse, 3);
    let (_, rows) = library
        .select("SELECT value FROM tiffin WHERE key = 'words'")
        .unwrap();
    assert_eq!(rows[0][0], Value::Text("words/1 fold_lemma/1".into()));
}

#[test]
fn a_library_indexed_by_other_rules_reindexes_its_words_on_open() {
    let path = std::env::temp_dir().join(format!("tiffin-refold-{}.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&path);
    {
        let library = Library::open(rusqlite::Connection::open(&path).unwrap()).unwrap();
        library.install("ugnt", &fixture("ugnt"), "0").unwrap();
    }
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            "DELETE FROM word_text; UPDATE tiffin SET value = 'words/1' WHERE key = 'words';",
        )
        .unwrap();
    }
    let reopened = Library::open(rusqlite::Connection::open(&path).unwrap()).unwrap();
    let found = reopened
        .bible("ugnt")
        .unwrap()
        .concordance("θεὸς", 10)
        .unwrap();
    assert_eq!(found.len(), 3);
    drop(reopened);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn a_library_with_the_first_lexicon_tables_gets_todays_on_open() {
    let path = std::env::temp_dir().join(format!("tiffin-senses-{}.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&path);
    drop(Library::open(rusqlite::Connection::open(&path).unwrap()).unwrap());
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            "DROP VIEW v1_sense_refs; DROP VIEW v1_senses; DROP TABLE sense_refs; DROP TABLE senses;
             CREATE TABLE senses (resource TEXT NOT NULL, sense INTEGER NOT NULL, article TEXT NOT NULL,
                 seq INTEGER NOT NULL, code TEXT, part_of_speech TEXT, glosses TEXT NOT NULL,
                 definition TEXT, domains TEXT NOT NULL, PRIMARY KEY (resource, sense)) STRICT, WITHOUT ROWID;
             CREATE TABLE sense_refs (resource TEXT NOT NULL, sense INTEGER NOT NULL, book TEXT NOT NULL,
                 chapter INTEGER NOT NULL, verse INTEGER NOT NULL,
                 PRIMARY KEY (resource, sense, book, chapter, verse)) STRICT, WITHOUT ROWID;
             CREATE VIEW v1_sense_refs AS SELECT resource, sense, book, chapter, verse FROM sense_refs;",
        )
        .unwrap();
    }
    let reopened = Library::open(rusqlite::Connection::open(&path).unwrap()).unwrap();
    assert!(
        reopened
            .select("SELECT resource, sense, book, chapter, verse, place FROM v1_sense_refs")
            .is_ok()
    );
    drop(reopened);
    let _ = std::fs::remove_file(&path);
}
