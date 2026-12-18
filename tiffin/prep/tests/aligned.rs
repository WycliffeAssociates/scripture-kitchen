//! WA's tagged ULB (2 John, unmodified) converts to `\zaln` USFM that installs
//! as an aligned Bible: clean reader text, words in OpenGNT order, twl quotes
//! found exactly from the Bible alone.

use std::path::PathBuf;

use reference::BookKey;
use tiffin::notes::Link;
use tiffin::{Container, Library};

fn aligned() -> tiffin_prep::Aligned {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/read/sources/wa_ulb_tagged");
    tiffin_prep::aligned(&Container::read(&dir).unwrap())
        .unwrap()
        .unwrap()
}

fn link(verse: u16, quote: &str) -> Link {
    Link {
        book: BookKey::new(*b"2JN"),
        chapter: 1,
        verse,
        id: None,
        tags: None,
        quote: Some(quote.to_owned()),
        occurrence: Some(1),
        article: String::new(),
    }
}

#[test]
fn wa_tagged_ulb_installs_as_an_aligned_bible_in_opengnt_order() {
    let aligned = aligned();
    let names: Vec<&str> = aligned.files.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(names, ["64-2JN.usfm", "manifest.yaml"]);
    assert!(
        aligned.placed * 100 >= aligned.pieces * 98,
        "{} of {}",
        aligned.placed,
        aligned.pieces
    );
    let usfm = String::from_utf8(aligned.files[0].1.clone()).unwrap();
    assert!(usfm.contains(
        r#"\zaln-s |x-strong="G4245" x-lemma="πρεσβύτερος" x-morph="A-NSM" x-occurrence="1" x-occurrences="1" x-content="πρεσβύτερος" x-ognt-sort="127243"\*\w elder\w*\zaln-e\*"#
    ));

    let library = Library::open(tiffin::rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    library
        .install("wa_ulb", &Container::new(aligned.files), "0")
        .unwrap();
    let resource = &library.resources().unwrap()[0];
    assert_eq!(
        resource.title.as_deref(),
        Some("Unlocked Literal Bible, tagged to OpenGNT")
    );
    assert!(
        resource
            .copyright
            .as_deref()
            .unwrap()
            .starts_with("CC BY-SA 4.0. ")
    );

    let bible = library.bible("wa_ulb").unwrap();
    let verse =
        bible.passage_str("2JN 1:1").unwrap().pieces[0].text(&tiffin::Preset::Reader.filter());
    assert!(
        verse.contains("From the elder to the chosen lady and her children, whom I love in truth—and not only I, but also all those who have known the truth—"),
        "{verse}"
    );
    let words = bible.words_at_str("2JN 1:1").unwrap();
    assert!(words.iter().all(|w| w.position.is_some()));
    let elder = words.iter().find(|w| w.content == "πρεσβύτερος").unwrap();
    assert_eq!(
        (elder.text.as_str(), elder.strong.as_deref()),
        ("elder", Some("G4245"))
    );
    let unrendered = words.iter().find(|w| w.content == "τοῖς").unwrap();
    assert!(unrendered.targets.is_empty());

    for (verse, quote, count) in [
        (1, "πρεσβύτερος", 1),
        (3, "Θεοῦ Πατρός", 2),
        (3, "τοῦ Πατρός", 2),
        (3, "χάρις", 1),
    ] {
        let found = bible.link_words(&link(verse, quote), None).unwrap();
        assert_eq!(found.len(), 1, "{quote}");
        assert!(found[0].exact, "{quote}");
        assert_eq!(found[0].words.len(), count, "{quote}");
    }
}
