//! UBS's dictionaries as lexicons: entries by Strong's number or lemma, and
//! a Bible's word at its verse led to its entry and the sense it has there.

use std::path::PathBuf;

use tiffin::{Container, Library, Shelf, Value};

fn fixture(path: &str) -> Container {
    Container::read(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/fixtures")
            .join(path),
    )
    .unwrap()
}

fn library() -> Library {
    let library = Library::open(tiffin::rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    for (id, path) in [
        ("en_ult", "words/en_ult"),
        ("ugnt", "words/ugnt"),
        ("uhb", "words/uhb"),
    ] {
        library.install(id, &fixture(path), "0").unwrap();
    }
    for (id, path) in [("ubs_gnt", "ubs/greek"), ("ubs_hb", "ubs/hebrew")] {
        let prepared = tiffin_prep::prepare(&fixture(path)).unwrap();
        assert_eq!(prepared.findings, []);
        library.install_notes(id, &prepared.notes, "0").unwrap();
    }
    library
}

#[test]
fn a_ubs_dictionary_is_a_lexicon_with_its_licence() {
    let prepared = tiffin_prep::prepare(&fixture("ubs/greek")).unwrap();
    let parts = &prepared.notes;
    assert_eq!(
        parts.title.as_deref(),
        Some("UBS Dictionary of the Greek New Testament")
    );
    assert_eq!(parts.language.as_deref(), Some("en"));
    let copyright = parts.copyright.as_deref().unwrap();
    assert!(copyright.starts_with(
        "CC BY-SA 4.0. UBS Dictionary of New Testament Greek, © United Bible Societies, 2023."
    ));
    assert_eq!(parts.articles.len(), 7);
    let god = parts.articles.iter().find(|a| a.title == "θεός").unwrap();
    assert_eq!(god.key, "002321000000000");
    assert!(
        god.usfm
            .starts_with("\\m θεός, noun, m.\n\\s1 1. God (12.1)\n\\p the one supreme")
    );
    assert!(god.usfm.contains("|href=\"article:005098000000000\"\\jmp*"));
    assert_eq!(god.fields.as_deref(), Some("{\"strongs\":[\"G2316\"]}"));
    assert!(tiffin::notes::problems(parts).is_empty());

    let hebrew = tiffin_prep::prepare(&fixture("ubs/hebrew")).unwrap().notes;
    assert!(
        hebrew
            .lexemes
            .iter()
            .any(|l| l.strong.as_deref() == Some("H0430"))
    );
}

#[test]
fn a_strongs_number_or_a_lemma_finds_its_entry_and_senses() {
    let library = library();
    let lexicon = library.notes("ubs_gnt").unwrap();
    let entries = lexicon.entries("G23160").unwrap();
    assert_eq!(entries.len(), 1);
    let god = &entries[0];
    assert_eq!(god.title, "θεός");
    let codes: Vec<_> = god
        .senses
        .iter()
        .map(|s| s.code.as_deref().unwrap())
        .collect();
    assert_eq!(codes, ["12.1", "12.22", "12.25", "12.15"]);
    assert_eq!(god.senses[0].glosses, ["God"]);
    assert_eq!(
        god.senses[0].domains,
        ["Supernatural Beings and Powers", "Supernatural Beings"]
    );
    assert!(god.here.is_empty());
    assert!(god.senses.iter().all(|s| s.refs.is_empty()));
    let refs = lexicon.sense_refs(god.senses[0].id).unwrap();
    let shown: Vec<String> = refs
        .iter()
        .take(2)
        .map(|v| format!("{} {}:{}", v.book, v.chapter, v.verse))
        .collect();
    assert_eq!(shown, ["JHN 1:1", "JHN 1:2"]);
    assert_eq!(lexicon.entries("θεὸς").unwrap(), entries);
    assert_eq!(lexicon.entries("θεός").unwrap(), entries);
    assert_eq!(lexicon.entries("G9999").unwrap(), []);
}

#[test]
fn a_word_at_its_verse_leads_to_its_entry_and_the_sense_it_has_there() {
    let library = library();
    let lexicon = library.notes("ubs_gnt").unwrap();
    let words = library
        .bible("en_ult")
        .unwrap()
        .words_at_str("JHN 3:16")
        .unwrap();
    let god = words.iter().find(|w| w.content == "Θεὸς").unwrap();
    let entries = lexicon.entries_for(god).unwrap();
    assert_eq!(entries[0].here, [2321001001000]);
    assert_eq!(entries[0].sense().unwrap().glosses, ["God"]);

    let hebrew = library.notes("ubs_hb").unwrap();
    let words = library
        .bible("uhb")
        .unwrap()
        .words_at_str("GEN 1:1")
        .unwrap();
    let elohim = words
        .iter()
        .find(|w| w.strong.as_deref() == Some("H0430"))
        .unwrap();
    let entries = hebrew.entries_for(elohim).unwrap();
    assert_eq!(entries[0].title, "אֱלֹהִים");
    assert_eq!(entries[0].sense().unwrap().glosses, ["God"]);
    let created = words
        .iter()
        .find(|w| w.strong.as_deref() == Some("H1254a"))
        .unwrap();
    assert_eq!(hebrew.entries_for(created).unwrap()[0].title, "ברא");

    let title = library
        .bible("uhb")
        .unwrap()
        .words_at_str("PSA 3:0")
        .unwrap();
    let psalm = title
        .iter()
        .find(|w| w.strong.as_deref() == Some("H4210"))
        .unwrap();
    let entries = hebrew.entries_for(psalm).unwrap();
    assert_eq!(entries[0].title, "מִזְמוֹר");
    assert_eq!(entries[0].here.len(), 1);
    let verse = hebrew.sense_refs(entries[0].here[0]).unwrap()[0];
    assert_eq!((verse.chapter, verse.verse), (3, 1));
    assert_eq!(
        hebrew.entries_for_in(psalm, Some("org")).unwrap()[0].here,
        Vec::<u64>::new()
    );
}

#[test]
fn a_lexicon_is_plain_sql_and_reads_the_same_on_a_shelf() {
    let library = library();
    let (_, rows) = library
        .select(
            "SELECT s.code, g.value FROM v1_lexemes AS l
             JOIN v1_senses AS s ON s.resource = l.resource AND s.article = l.article
             JOIN json_each(s.glosses) AS g
             WHERE l.resource = 'ubs_gnt' AND l.strong = 'G2316' ORDER BY s.seq LIMIT 1",
        )
        .unwrap();
    assert_eq!(
        rows[0],
        [Value::Text("12.1".into()), Value::Text("God".into())]
    );
    let (_, rows) = library
        .select("SELECT count(*) FROM v1_sense_refs WHERE resource = 'ubs_gnt' AND book = 'JHN' AND chapter = 3 AND verse = 16")
        .unwrap();
    assert!(matches!(rows[0][0], Value::Int(n) if n >= 4));
    let (_, by_place) = library
        .select(
            "SELECT count(*) FROM v1_sense_refs WHERE resource = 'ubs_gnt' AND place = 43003016",
        )
        .unwrap();
    assert_eq!(by_place, rows);
    let (_, lemma) = library
        .select("SELECT article FROM v1_lexemes WHERE resource = 'ubs_gnt' AND lemma = tiffin_lemma_key('θεὸς')")
        .unwrap();
    assert_eq!(lemma, [[Value::Text("002321000000000".into())]]);
    let (_, rows) = library
        .select("SELECT parts FROM v1_resources WHERE id = 'ubs_hb'")
        .unwrap();
    assert_eq!(rows[0][0], Value::Text("articles lexicon".into()));

    let mut shelf = Shelf::new();
    for (id, path) in [("en_ult", "words/en_ult"), ("uhb", "words/uhb")] {
        shelf.add(id, &fixture(path), "0").unwrap();
    }
    for (id, path) in [("ubs_gnt", "ubs/greek"), ("ubs_hb", "ubs/hebrew")] {
        let prepared = tiffin_prep::prepare(&fixture(path)).unwrap();
        shelf.add_notes(id, &prepared.notes, "0").unwrap();
    }
    for id in ["ubs_gnt", "ubs_hb"] {
        let (on_shelf, in_library) = (shelf.notes(id).unwrap(), library.notes(id).unwrap());
        for key in [
            "G2316",
            "θεὸς",
            "G0025",
            "H0430",
            "H1254",
            "בָּרָא",
            "ברא",
            "nothing",
        ] {
            assert_eq!(
                on_shelf.entries(key).unwrap(),
                in_library.entries(key).unwrap(),
                "{id} {key}"
            );
        }
        for entry in in_library
            .entries("G2316")
            .unwrap()
            .iter()
            .chain(&in_library.entries("H0430").unwrap())
        {
            for sense in &entry.senses {
                assert_eq!(
                    on_shelf.sense_refs(sense.id).unwrap(),
                    in_library.sense_refs(sense.id).unwrap()
                );
            }
        }
        for (bible, at) in [
            ("en_ult", "JHN 3:16"),
            ("en_ult", "GEN 1:1"),
            ("uhb", "GEN 1:1"),
            ("uhb", "PSA 3:1"),
        ] {
            for word in library.bible(bible).unwrap().words_at_str(at).unwrap() {
                assert_eq!(
                    on_shelf.entries_for(&word).unwrap(),
                    in_library.entries_for(&word).unwrap(),
                    "{id} {bible} {at} {}",
                    word.content
                );
            }
        }
    }
}

#[test]
fn a_lexicon_removes_and_travels_as_a_prebuilt() {
    let library = library();
    let path =
        std::env::temp_dir().join(format!("tiffin-lexicon-{}.tiffin.gz", std::process::id()));
    library.export("ubs_gnt", &path).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    let fresh = Library::open(tiffin::rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    let hebrew = tiffin_prep::prepare(&fixture("ubs/hebrew")).unwrap();
    fresh.install_notes("ubs_hb", &hebrew.notes, "0").unwrap();
    fresh
        .install_zip("ubs_gnt", &bytes, &tiffin::sha256(&bytes))
        .unwrap();
    for (id, key) in [("ubs_gnt", "G2316"), ("ubs_hb", "H0430")] {
        let (there, here) = (fresh.notes(id).unwrap(), library.notes(id).unwrap());
        let entries = here.entries(key).unwrap();
        assert_eq!(there.entries(key).unwrap(), entries);
        for sense in &entries[0].senses {
            assert_eq!(
                there.sense_refs(sense.id).unwrap(),
                here.sense_refs(sense.id).unwrap()
            );
        }
    }
    assert!(library.remove("ubs_gnt").unwrap());
    for sql in [
        "SELECT count(*) FROM lexemes WHERE resource = 'ubs_gnt'",
        "SELECT count(*) FROM senses WHERE resource = 'ubs_gnt'",
        "SELECT count(*) FROM sense_refs WHERE key NOT IN (SELECT key FROM senses)",
    ] {
        let (_, rows) = library.select(sql).unwrap();
        assert_eq!(rows[0][0], Value::Int(0), "{sql}");
    }
}

#[test]
fn reopening_retires_the_place_index_but_keeps_the_refs() {
    let db = tiffin::rusqlite::Connection::open_in_memory().unwrap();
    db.execute_batch(include_str!("../../schema.sql")).unwrap();
    db.execute_batch(
        "CREATE INDEX IF NOT EXISTS sense_refs_place ON sense_refs(place, key);
                      INSERT INTO sense_refs VALUES (1, 19003001);",
    )
    .unwrap();
    let library = Library::open(db).unwrap();
    assert!(
        library
            .select("SELECT name FROM sqlite_master WHERE name='sense_refs_place'")
            .unwrap()
            .1
            .is_empty()
    );
    assert_eq!(
        library
            .select("SELECT place FROM sense_refs WHERE key=1")
            .unwrap()
            .1,
        [[Value::Int(19003001)]]
    );
}

#[test]
fn studies_keep_split_spans_and_join_each_quote_in_its_own_verse() {
    let lib = library();
    let mut shelf = Shelf::new();
    for id in ["en_ult", "ugnt", "uhb"] {
        shelf
            .add(id, &fixture(&format!("words/{id}")), "0")
            .unwrap();
    }
    assert!(
        shelf
            .bible("en_ult")
            .unwrap()
            .resource()
            .copyright
            .as_deref()
            .unwrap()
            .contains("original work by unfoldingWord")
    );
    for (id, path) in [
        ("ubs_gnt", "ubs/greek"),
        ("ubs_hb", "ubs/hebrew"),
        ("tw", "../../prep/tests/read/sources/wa_tw"),
        ("twl", "../../prep/tests/read/sources/uw_twl"),
    ] {
        let parts = tiffin_prep::prepare(&fixture(path)).unwrap().notes;
        shelf.add_notes(id, &parts, "0").unwrap();
        if matches!(id, "tw" | "twl") {
            lib.install_notes(id, &parts, "0").unwrap();
        }
    }
    for (refs, source, lexicon) in [
        ("JHN 1:1-3:16", "ugnt", "ubs_gnt"),
        ("GEN 1:1", "uhb", "ubs_hb"),
    ] {
        let r = reference::parse(refs).unwrap()[0];
        let rows = lib
            .bible("en_ult")
            .unwrap()
            .study_at(
                &r,
                &lib.bible(source).unwrap(),
                &lib.notes(lexicon).unwrap(),
                &lib.notes("twl").unwrap(),
                &lib.notes("tw").unwrap(),
            )
            .unwrap();
        assert_eq!(
            rows,
            shelf
                .bible("en_ult")
                .unwrap()
                .study_at(
                    &r,
                    &shelf.bible(source).unwrap(),
                    &shelf.notes(lexicon).unwrap(),
                    &shelf.notes("twl").unwrap(),
                    &shelf.notes("tw").unwrap()
                )
                .unwrap()
        );
        if source == "uhb" {
            assert_eq!(rows[0].text, "In the beginning");
            assert_eq!(rows[0].span, 0..3);
            assert_eq!(
                rows.iter().find(|r| r.text == "God").unwrap().glosses,
                ["God"]
            );
            continue;
        }
        assert!(
            rows.iter()
                .any(|r| r.word.chapter == 1 && r.articles.iter().any(|a| a.key == "kt/wordofgod"))
        );
        let john: Vec<_> = rows.iter().filter(|r| r.word.chapter == 3).collect();
        assert_eq!(john.len(), 26);
        for row in &john[1..3] {
            assert_eq!(row.span, 1..2);
            assert_eq!(row.articles[0].key, "kt/god");
            assert!(row.articles[0].exact && row.articles[0].title.is_some());
        }
        assert_eq!(john[2].cited, [2321001001000]);
        assert_eq!(john[2].glosses, ["God"]);
        let split: Vec<_> = john
            .iter()
            .filter(|r| r.word.content == "ἀπόληται")
            .collect();
        assert_eq!(
            (split[0].text.as_str(), split[1].text.as_str()),
            ("would", "perish")
        );
        assert_eq!(split[0].span.end + 1, split[1].span.start);
        assert_eq!(split[0].articles, split[1].articles);
        assert_eq!(split[0].articles[0].key, "kt/perish");
        assert!(split[0].articles[0].title.is_none());
    }
}

#[test]
fn uncited_glosses_come_from_the_first_sense_only() {
    let lib = library();
    let mut parts = tiffin_prep::prepare(&fixture("ubs/greek")).unwrap().notes;
    for s in &mut parts.senses {
        s.refs.clear();
    }
    let r = reference::parse("JHN 3:16").unwrap()[0];
    let study = |parts: &tiffin::notes::Parts| {
        lib.install_notes("test", parts, "0").unwrap();
        let notes = lib.notes("test").unwrap();
        lib.bible("en_ult")
            .unwrap()
            .study_at(&r, &lib.bible("ugnt").unwrap(), &notes, &notes, &notes)
            .unwrap()
    };
    let rows = study(&parts);
    assert!(rows[2].cited.is_empty());
    assert_eq!(rows[2].glosses, ["God"]);
    assert!(rows[2].to_string().contains("\t*God\t"));
    for sense in parts
        .senses
        .iter_mut()
        .filter(|s| s.article == "002321000000000")
        .skip(1)
        .take(2)
    {
        sense.refs.push(tiffin::notes::VerseRef {
            book: r.book,
            chapter: 3,
            verse: 16,
        });
    }
    let rows = study(&parts);
    assert_eq!(rows[2].cited.len(), 2);
    assert_eq!(rows[2].glosses, ["god", "goddess"]);
}

fn word_links() -> tiffin::notes::Parts {
    tiffin_prep::prepare(&fixture("../../prep/tests/read/sources/uw_twl"))
        .unwrap()
        .notes
}

#[test]
fn study_renumbers_the_original_but_keeps_translation_links() {
    let mut ult = fixture("words/en_ult");
    let mut uhb = fixture("words/uhb");
    let mut links = word_links();
    links.links.clear();
    let psa = uhb
        .files
        .iter_mut()
        .find(|(p, _)| p.ends_with("PSA.usfm"))
        .unwrap();
    let text = String::from_utf8_lossy(&psa.1)
        .replace("\\d\n\\va 1\\va*", "\\p\n\\v 1")
        .replace("\\v 1\n\\va 2\\va*", "\\v 2");
    psa.1 = text.into_bytes();
    uhb.files.push((
        "Settings.xml".into(),
        b"<Settings><Versification>1</Versification></Settings>".to_vec(),
    ));
    let title = "מִזְמ֥וֹר לְ\u{2060}דָוִ֑ד";
    let first = "יְ֭הוָה מָֽה";
    let mal = "הִנֵּה יוֹם";
    ult.files.push(("39-MAL.usfm".into(), r#"\id MAL
\c 4
\p \v 1 \zaln-s |x-content="הִנֵּה" x-strong="H2009" x-occurrence="1"\*\w behold|x-occurrence="1"\w*\zaln-e\* \zaln-s |x-content="יוֹם" x-strong="H3117" x-occurrence="1"\*\w day|x-occurrence="1"\w*\zaln-e\*
"#.as_bytes().to_vec()));
    uhb.files.push((
        "39-MAL.usfm".into(),
        r#"\id MAL
\c 3
\p \v 19 \w הִנֵּה|strong="H2009"\w* \w יוֹם|strong="H3117"\w*
"#
        .as_bytes()
        .to_vec(),
    ));
    for (place, quote) in [("PSA 3:0", title), ("PSA 3:1", first), ("MAL 4:1", mal)] {
        let r = reference::parse(place).unwrap()[0];
        let reference::Address::Verses { from, .. } = r.address else {
            unreachable!()
        };
        links.links.push(tiffin::notes::Link {
            book: r.book,
            chapter: from.chapter,
            verse: from.verse,
            quote: Some(quote.into()),
            occurrence: Some(1),
            article: "kt/test".into(),
            id: None,
            tags: None,
        });
    }
    let lib = library();
    let mut shelf = Shelf::new();
    for (id, c) in [("ult", ult), ("org", uhb)] {
        lib.install(id, &c, "0").unwrap();
        shelf.add(id, &c, "0").unwrap();
    }
    lib.install_notes("links", &links, "0").unwrap();
    shelf.add_notes("links", &links, "0").unwrap();
    for place in ["PSA 3:0", "PSA 3:1", "MAL 4:1"] {
        let r = reference::parse(place).unwrap()[0];
        let l = lib.notes("links").unwrap();
        let s = shelf.notes("links").unwrap();
        let rows = lib
            .bible("ult")
            .unwrap()
            .study_at(&r, &lib.bible("org").unwrap(), &l, &l, &l)
            .unwrap();
        assert_eq!(
            rows,
            shelf
                .bible("ult")
                .unwrap()
                .study_at(&r, &shelf.bible("org").unwrap(), &s, &s, &s)
                .unwrap()
        );
        assert_eq!(
            rows.iter()
                .filter(|r| r.articles.iter().any(|a| a.exact))
                .count(),
            2,
            "{place}"
        );
    }
}

#[test]
fn exact_article_wins_in_either_order() {
    let lib = library();
    let mut links = word_links();
    links.links.retain(|l| l.id.as_deref() == Some("az74"));
    let mut approximate = links.links[0].clone();
    approximate.id = Some("abcd".into());
    approximate.quote = Some("ὁ θεὸς".into());
    links.links.push(approximate);
    for _ in 0..2 {
        lib.install_notes("links", &links, "0").unwrap();
        let l = lib.notes("links").unwrap();
        let rows = lib
            .bible("en_ult")
            .unwrap()
            .study_at(
                &reference::parse("JHN 3:16").unwrap()[0],
                &lib.bible("ugnt").unwrap(),
                &l,
                &l,
                &l,
            )
            .unwrap();
        assert_eq!(rows[2].articles.len(), 1);
        assert!(rows[2].articles[0].exact);
        links.links.reverse();
    }
}

#[test]
fn settings_copyright_survives_an_attribution() {
    let mut c = fixture("words/en_ult");
    let manifest = c
        .files
        .iter_mut()
        .find(|(p, _)| p == "manifest.yaml")
        .unwrap();
    manifest.1 = String::from_utf8_lossy(&manifest.1)
        .replace("  rights: CC BY-SA 4.0", "")
        .into_bytes();
    c.files.push((
        "Settings.xml".into(),
        b"<Settings><Copyright>Publisher</Copyright></Settings>".to_vec(),
    ));
    let mut shelf = Shelf::new();
    shelf.add("ult", &c, "0").unwrap();
    assert!(
        shelf
            .bible("ult")
            .unwrap()
            .resource()
            .copyright
            .as_deref()
            .unwrap()
            .contains("Publisher")
    );
}

#[test]
fn mixed_and_missing_closing_quotes() {
    for quoted in ["“Credit\".", "\"Credit”.", "“Credit  \nNext line"] {
        let file = format!("attribute the work as follows: {quoted}");
        assert_eq!(
            tiffin::copyright(Some("Licence"), Some(file.as_bytes())).as_deref(),
            Some("Licence. Credit")
        );
    }
}

#[test]
fn licence_precedence_is_shared() {
    for (rights, settings, expected) in [
        (false, true, "Publisher. Credit"),
        (false, false, "Credit"),
        (true, true, "CC BY-SA 4.0. Credit"),
    ] {
        let mut c = fixture("../../prep/tests/read/sources/uw_twl");
        for (name, data) in &mut c.files {
            if name == "manifest.yaml" && !rights {
                *data = String::from_utf8_lossy(data)
                    .lines()
                    .filter(|l| !l.contains("rights:"))
                    .collect::<Vec<_>>()
                    .join("\n")
                    .into_bytes();
            }
            if name == "LICENSE.md" {
                *data = b"attribute the work as follows: \"Credit\"".to_vec();
            }
        }
        if settings {
            c.files.push((
                "Settings.xml".into(),
                b"<Settings><Copyright>Publisher</Copyright></Settings>".to_vec(),
            ));
        }
        let notes = tiffin_prep::prepare(&c).unwrap().notes;
        c.files.push((
            "JHN.usfm".into(),
            b"\\id JHN\n\\c 1\n\\p \\v 1 Text".to_vec(),
        ));
        let mut shelf = Shelf::new();
        shelf.add("b", &c, "0").unwrap();
        assert_eq!(
            shelf.bible("b").unwrap().resource().copyright.as_deref(),
            Some(expected)
        );
        assert_eq!(notes.copyright.as_deref(), Some(expected));
    }
}

#[test]
fn attribution_keeps_inner_quotes() {
    let licence = r#"attribute the work as follows: “The "Open" Bible, by X”."#;
    assert_eq!(
        tiffin::copyright(None, Some(licence.as_bytes())).as_deref(),
        Some(r#"The "Open" Bible, by X"#)
    );
}

#[test]
fn counterpart_occurrences_restart_at_each_verse() {
    let mut shelf = Shelf::new();
    let translated = r#"\id PSA
\c 13
\p \v 6 \zaln-s |x-content="אב" x-occurrence="1"\*\w father|x-occurrence="1"\w*\zaln-e\* \zaln-s |x-content="בן" x-occurrence="1"\*\w son|x-occurrence="1"\w*\zaln-e\*"#;
    let original = r#"\id PSA
\c 13
\p \v 5 \w אב|lemma="אב"\w*
\v 6 \w אב|lemma="אב"\w* \w בן|lemma="בן"\w*"#;
    for (id, text, n) in [("org", translated, 1), ("eng", original, 4)] {
        shelf
            .add(
                id,
                &Container::new(vec![
                    ("PSA.usfm".into(), text.as_bytes().to_vec()),
                    (
                        "Settings.xml".into(),
                        format!("<Versification>{n}</Versification>").into_bytes(),
                    ),
                ]),
                "0",
            )
            .unwrap();
    }
    let mut links = word_links();
    links.links.retain(|l| l.id.as_deref() == Some("gynx"));
    let link = &mut links.links[0];
    link.chapter = 13;
    link.verse = 6;
    link.quote = Some("אב בן".into());
    shelf.add_notes("links", &links, "0").unwrap();
    let l = shelf.notes("links").unwrap();
    let rows = shelf
        .bible("org")
        .unwrap()
        .study_at(
            &reference::parse("PSA 13:6").unwrap()[0],
            &shelf.bible("eng").unwrap(),
            &l,
            &l,
            &l,
        )
        .unwrap();
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .all(|row| row.articles.len() == 1 && row.articles[0].exact)
    );
}

#[test]
fn review_embedded_credit_is_not_repeated() {
    let c = Container::new(vec![
        (
            "Settings.xml".into(),
            b"<Copyright>CC BY. Original   WORK\nby X. Extra.</Copyright>".to_vec(),
        ),
        (
            "LICENSE.md".into(),
            br#"attribute the work as follows: "Original work by X.""#.to_vec(),
        ),
    ]);
    assert_eq!(
        c.copyright().as_deref(),
        Some("CC BY. Original   WORK\nby X. Extra.")
    );
}
