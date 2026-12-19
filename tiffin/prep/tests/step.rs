//! TAGNT and TAHOT word rows → a tagged Bible with readings on its words.

use std::path::Path;
use tiffin::{Container, Library, ReadingKind, Shelf, rusqlite::Connection};

fn sources() -> Container {
    Container::read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/step")).unwrap()
}

#[test]
fn readings_are_stored_with_the_text_and_agree_on_both_readers() {
    let source = sources();
    let step = tiffin_prep::amalgamated(&source).unwrap().unwrap();
    assert_eq!(step.findings, []);
    assert_eq!(step.words, 83);
    let lib = Library::open(Connection::open_in_memory().unwrap()).unwrap();
    let mut shelf = Shelf::new();
    lib.install("step", &step.bible, &source.sha256()).unwrap();
    shelf.add("step", &step.bible, &source.sha256()).unwrap();
    let bible = lib.bible("step").unwrap();
    let other = shelf.bible("step").unwrap();
    let copyright = bible.resource().copyright.as_deref().unwrap();
    for part in [
        "CC BY 4.0",
        "Tyndale House",
        "STEPBible.org",
        "https://STEPBible.github.io/STEPBible-Data/",
    ] {
        assert!(copyright.contains(part));
    }
    let mut total = 0;
    for r in reference::parse("MAT; JHN; GEN; RUT; PSA").unwrap() {
        let sites = bible.variants_at(&r).unwrap();
        assert_eq!(sites, other.variants_at(&r).unwrap());
        total += sites.len();
        for w in sites {
            let a = bible
                .variants_at_word(w.book, w.chapter, w.verse, w.seq)
                .unwrap();
            assert_eq!(a.as_ref(), w.apparatus.as_deref());
            assert_eq!(
                other
                    .variants_at_word(w.book, w.chapter, w.verse, w.seq)
                    .unwrap(),
                a
            );
        }
    }
    assert_eq!(total, step.variants);
    let john = reference::parse("JHN 1:18").unwrap()[0];
    let sites = bible.variants_at(&john).unwrap();
    assert_eq!(sites.iter().map(|w| w.seq).collect::<Vec<_>>(), [5, 7]);
    assert_eq!(
        sites[0].apparatus.as_ref().unwrap().readings[0].editions,
        ["Tyn", "TR", "Byz"]
    );
    assert_eq!(sites[1].strong.as_deref(), Some("G2316"));
    assert_eq!(sites[1].lemma.as_deref(), Some("θεός"));
    assert_eq!(sites[1].morph.as_deref(), Some("N-NSM-T"));
    let a = bible
        .variants_at_word(john.book, 1, 18, 7)
        .unwrap()
        .unwrap();
    assert_eq!(a.source, "Jhn.1.18#07=N(K)O");
    assert_eq!(a.readings[0].text, "θεὸς");
    assert_eq!(
        a.readings[0].editions,
        ["NA28", "NA27", "SBL", "WH", "Treg"]
    );
    assert_eq!(a.readings[1].text, "υἱός");
    assert_eq!(a.readings[1].editions, ["Tyn", "TR", "Byz"]);
    assert!(
        bible
            .variants_at_word(john.book, 1, 18, 6)
            .unwrap()
            .is_none()
    );
    let (_,rows)=lib.select("SELECT json_extract(words, '$[6].apparatus.readings[1].text') FROM tiffin_verse_words WHERE resource='step' AND book='JHN' AND chapter=1 AND verse=18").unwrap();
    assert_eq!(rows, [[tiffin::Value::Text("υἱός".into())]]);
    let verse = bible.passage_str("JHN 1:18").unwrap();
    assert!(verse.pieces[0].usfm().contains("x-apparatus="));
    let text = tiffin::text(verse.pieces[0].usfm(), &tiffin::Preset::Reader.filter());
    assert!(text.contains("θεὸς") && !text.contains("υἱός") && !text.contains("NA28"));
    let mat = reference::parse("MAT").unwrap()[0].book;
    let david = bible.variants_at_word(mat, 1, 1, 6).unwrap().unwrap();
    assert_eq!(david.readings.len(), 3);
    assert!(!david.readings[0].editions.iter().any(|e| e == "TR"));
    assert_eq!(david.readings[2].kind, ReadingKind::Spelling);
    assert_eq!(david.readings[2].editions, ["TR"]);
    let three = bible.variants_at_word(mat, 13, 4, 13).unwrap().unwrap();
    assert_eq!(three.readings.len(), 3);
    assert_eq!(three.readings[2].editions, ["Treg"]);
}

#[test]
fn hebrew_omissions_and_insertions_keep_their_slots() {
    let step = tiffin_prep::amalgamated(&sources()).unwrap().unwrap();
    let mut shelf = Shelf::new();
    shelf.add("step", &step.bible, "0").unwrap();
    let bible = shelf.bible("step").unwrap();
    let words = bible.words_at_str("GEN 9:21").unwrap();
    let tent = &words[6];
    assert_eq!(tent.strong.as_deref(), Some("H0168g"));
    let a = tent.apparatus.as_ref().unwrap();
    assert_eq!(a.readings[0].editions, ["Q"]);
    assert_eq!(a.readings[1].editions, ["K"]);
    assert_eq!(a.readings[1].text, "אָהֳלֹה");
    assert_eq!(a.readings[2].editions, ["L"]);
    let ruth = bible.words_at_str("RUT 3:12").unwrap();
    assert_eq!(ruth.len(), 12);
    assert!(ruth[4].content.is_empty());
    assert_eq!(ruth[4].apparatus.as_ref().unwrap().readings[1].text, "אִם");
    assert_eq!(ruth[5].seq, 6);
    let gen4 = bible.words_at_str("GEN 4:8").unwrap();
    assert_eq!(gen4[5].apparatus.as_ref().unwrap().source, "Gen.4.8#0501=X");
    let title = bible.words_at_str("PSA 3:0").unwrap();
    assert_eq!(title.len(), 6);
    assert!(title[1].content.contains('\u{2060}'));
}
