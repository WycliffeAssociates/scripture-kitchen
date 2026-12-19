//! A shelf and a library given the same Bible, notes, articles and links read
//! back the same passages, notes, contents, articles and links.

use std::path::PathBuf;

use tiffin::{Container, Library, Shelf};

fn source(name: &str) -> Container {
    Container::read(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/read/sources")
            .join(name),
    )
    .unwrap()
}

fn genesis() -> Container {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../testData/exampleCorpora/examples.bsb/01GENBSB.usfm");
    Container::new(vec![("01GENBSB.usfm".into(), std::fs::read(path).unwrap())])
}

const QUERIES: [&str; 12] = [
    "firmament OR expanse",
    "bread wine",
    "bread AND wine",
    "god NOT earth",
    "light NOT darkness",
    "\"let there be\"",
    "\"be light\"",
    "firm*",
    "\"let there b\"*",
    "bread OR wine",
    "(light OR darkness) NOT evening",
    "Gód let",
];

#[test]
fn a_shelf_reads_what_a_library_reads() {
    let library = Library::open(tiffin::rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    let mut shelf = Shelf::new();
    let bible = genesis();
    assert_eq!(
        shelf.add("bsb", &bible, "beef").unwrap(),
        library.install("bsb", &bible, "beef").unwrap()
    );
    for name in ["wa_tn", "wa_tw", "uw_twl"] {
        let container = source(name);
        let parts = tiffin_prep::prepare(&container).unwrap().notes;
        assert_eq!(
            shelf.add_notes(name, &parts, "f00d").unwrap(),
            library.install_notes(name, &parts, "f00d").unwrap()
        );
    }
    shelf
        .add_notes(
            "bsb",
            &tiffin_prep::prepare(&source("wa_tn")).unwrap().notes,
            "c0ffee",
        )
        .unwrap();
    library
        .install_notes(
            "bsb",
            &tiffin_prep::prepare(&source("wa_tn")).unwrap().notes,
            "c0ffee",
        )
        .unwrap();
    assert_eq!(shelf.resources(), library.resources().unwrap());

    let (s, l) = (shelf.bible("bsb").unwrap(), library.bible("bsb").unwrap());
    for refs in [
        "GEN 1:1-5",
        "GEN 1",
        "GEN 2:4-3:2",
        "GEN",
        "GEN 0",
        "GEN 50:20-52:1",
        "EXO 1",
        "GEN 1:3; GEN 1:1",
    ] {
        assert_eq!(
            s.passage_str(refs).unwrap(),
            l.passage_str(refs).unwrap(),
            "{refs}"
        );
    }
    let hits = |verses: Vec<tiffin::Verse>| -> Vec<String> {
        let mut out: Vec<String> = verses
            .iter()
            .map(|v| format!("{} {}:{} {}", v.book, v.chapter, v.verse, v.usfm))
            .collect();
        out.sort();
        out
    };
    assert!(hits(l.search("firmament OR expanse", 100).unwrap()).len() > 3);
    assert_eq!(
        s.passage_str("GEN 1:1-5").unwrap().pieces[0].usfm().len(),
        l.passage_str("GEN 1:1-5").unwrap().pieces[0].usfm().len()
    );
    assert!(
        s.passage_str("GEN 1:1-5").unwrap().pieces[0]
            .usfm()
            .contains("\\v 5")
    );
    for query in QUERIES {
        let found = hits(l.search(query, 10_000).unwrap());
        assert_eq!(hits(s.search(query, 10_000).unwrap()), found, "{query}");
    }
    assert!(
        hits(l.search("bread wine", 100).unwrap()).len()
            < hits(l.search("bread OR wine", 100).unwrap()).len()
    );
    assert!(
        s.search("firmament", 0).unwrap().is_empty()
            && l.search("firmament", 0).unwrap().is_empty()
    );
    assert!(matches!(
        s.search("NEAR(light darkness)", 10),
        Err(tiffin::Error::Query(_))
    ));
    assert!(matches!(
        s.search("text:light", 10),
        Err(tiffin::Error::Query(_))
    ));

    let (s, l) = (
        shelf.notes("wa_tn").unwrap(),
        library.notes("wa_tn").unwrap(),
    );
    for refs in ["GEN 1:1", "GEN 1:26-28", "GEN 1", "GEN 0", "GEN", "GEN 2"] {
        assert_eq!(s.at_str(refs).unwrap(), l.at_str(refs).unwrap(), "{refs}");
    }
    assert!(l.at_str("GEN 1:26-28").unwrap().len() > 2 && !l.at_str("GEN 0").unwrap().is_empty());
    assert_eq!(s.contents().unwrap(), l.contents().unwrap());
    let notes = |found: Vec<tiffin::Note>| -> Vec<String> {
        let mut out: Vec<String> = found.iter().map(|n| format!("{n:?}")).collect();
        out.sort();
        out
    };
    for query in QUERIES {
        let found = notes(l.search(query, 10_000).unwrap());
        assert_eq!(notes(s.search(query, 10_000).unwrap()), found, "{query}");
    }
    assert!(!l.search("\"let there be\"", 100).unwrap().is_empty());
    assert!(!l.search("\"let there b\"*", 100).unwrap().is_empty());
    assert!(s.search("god", 0).unwrap().is_empty());

    let (s, l) = (
        shelf.notes("wa_tw").unwrap(),
        library.notes("wa_tw").unwrap(),
    );
    assert_eq!(s.articles().unwrap(), l.articles().unwrap());
    for (key, _) in l.articles().unwrap() {
        assert_eq!(s.article(&key).unwrap(), l.article(&key).unwrap(), "{key}");
    }
    for refs in ["GEN 1:2", "ACT 4", "GEN 43:29", "JHN"] {
        assert_eq!(
            s.articles_at_str(refs).unwrap(),
            l.articles_at_str(refs).unwrap(),
            "{refs}"
        );
    }
    assert!(!l.articles_at_str("ACT 4").unwrap().is_empty());
    assert_eq!(
        s.links_to("names/abraham").unwrap(),
        l.links_to("names/abraham").unwrap()
    );

    let (s, l) = (
        shelf.notes("uw_twl").unwrap(),
        library.notes("uw_twl").unwrap(),
    );
    for refs in ["JHN 3:16", "JHN 1", "PSA 3", "PSA 3:0"] {
        assert_eq!(
            s.links_at_str(refs).unwrap(),
            l.links_at_str(refs).unwrap(),
            "{refs}"
        );
    }
    assert!(l.links_to("kt/god").unwrap().len() > 2);
    assert_eq!(s.links_to("kt/god").unwrap(), l.links_to("kt/god").unwrap());

    words_read_the_same(&mut shelf, &library);

    for id in ["nothing", "wa_tw"] {
        assert_eq!(shelf.bible(id).err(), library.bible(id).err(), "{id}");
    }
    assert_eq!(shelf.notes("nothing").err(), library.notes("nothing").err());
    let empty = tiffin::notes::Parts::default();
    shelf.add_notes("empty", &empty, "0").unwrap();
    library.install_notes("empty", &empty, "0").unwrap();
    assert!(matches!(
        library.notes("empty").err(),
        Some(tiffin::Error::NoPart { .. })
    ));
    assert_eq!(shelf.notes("empty").err(), library.notes("empty").err());
}

fn words_read_the_same(shelf: &mut Shelf, library: &Library) {
    for name in ["en_ult", "ugnt", "uhb"] {
        let container = Container::read(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../tests/fixtures/words")
                .join(name),
        )
        .unwrap();
        assert_eq!(
            shelf.add(name, &container, "0").unwrap(),
            library.install(name, &container, "0").unwrap()
        );
    }
    let (s, l) = (
        shelf.bible("en_ult").unwrap(),
        library.bible("en_ult").unwrap(),
    );
    for refs in ["JHN 3:16", "JHN 1-3", "GEN", "PSA 3:0-1", "EXO 1"] {
        let words = l.words_at_str(refs).unwrap();
        assert_eq!(s.words_at_str(refs).unwrap(), words, "{refs}");
        for word in &words {
            assert_eq!(s.targets(word).unwrap(), l.targets(word).unwrap());
        }
    }
    assert!(!l.words_at_str("PSA 3:0").unwrap().is_empty());
    for key in ["G2316", "θεός", "b:H7225", "H1732", "G3588", "G9999"] {
        for limit in [0, 2, 1000] {
            assert_eq!(
                s.concordance(key, limit).unwrap(),
                l.concordance(key, limit).unwrap(),
                "{key} {limit}"
            );
        }
    }
    let parts = tiffin_prep::prepare(&source("uw_twl")).unwrap().notes;
    let mut exact = 0;
    for link in parts.links.iter().filter(|link| link.quote.is_some()) {
        let original_id = if mise::books::canonical_rank(link.book) < 39 {
            "uhb"
        } else {
            "ugnt"
        };
        let at = format!("{} {}:{}", link.book, link.chapter, link.verse);
        let original = library
            .bible(original_id)
            .unwrap()
            .words_at_str(&at)
            .unwrap();
        assert_eq!(
            original,
            shelf.bible(original_id).unwrap().words_at_str(&at).unwrap()
        );
        let found = l.link_words(link, Some(&original)).unwrap();
        assert_eq!(s.link_words(link, Some(&original)).unwrap(), found, "{at}");
        assert_eq!(
            s.link_words(link, None).unwrap(),
            l.link_words(link, None).unwrap()
        );
        exact += found.iter().filter(|m| m.exact).count();
    }
    assert!(exact > 5, "{exact}");
}
