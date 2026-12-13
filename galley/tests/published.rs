//! `Expediter::refresh` lends what `publish` encodes: the same books, rows,
//! tables and snapshot, each span in raw-book bytes where the buffer has
//! UTF-16.
//!
//! Instrument: SHAPES and VOLUME. The five sous fixtures, chosen so a
//! publication holds a row of every wire code, then the 66-book en_ulb,
//! whose curly quotes put bytes and UTF-16 units apart.

use sous_core::{Brigade, CorpusSnapshot};
use usfm_galley::sous::Expediter;
use usfm_galley::{Retain, Role};

const FIXTURES: [(&str, &str); 3] = [
    ("books/GEN.usfm", include_str!("fixtures/sous/GEN.usfm")),
    ("books/RUT.usfm", include_str!("fixtures/sous/RUT.usfm")),
    ("books/JON.usfm", include_str!("fixtures/sous/JON.usfm")),
];
const REFERENCES: [(&str, &str); 2] = [
    ("ref/RUT.usfm", include_str!("fixtures/sous/ref/RUT.usfm")),
    ("ref/JON.usfm", include_str!("fixtures/sous/ref/JON.usfm")),
];

/// Every row the buffer holds is the lent row with its span through the
/// book's UTF-16 table; returns how many rows were compared.
fn lent_matches_the_buffer(sous: &mut Expediter<Brigade>) -> usize {
    let buffer = sous.publish().unwrap();
    let snapshot = CorpusSnapshot::open(&buffer).unwrap();
    let published = sous.published().expect("publish refreshed").clone();
    assert_eq!(published.snapshot(), snapshot.snapshot_id());
    assert_eq!(published.patterns(), snapshot.patterns().unwrap());
    assert_eq!(published.clusters(), snapshot.clusters().unwrap());
    assert_eq!(published.terminals(), snapshot.terminals().unwrap());
    assert_eq!(published.projects(), snapshot.projects().unwrap());
    assert_eq!(published.books().len(), snapshot.len());
    let mut rows = 0;
    for book in published.books() {
        let entry = sous
            .book(book.id())
            .expect("a published book is registered");
        let text = entry.text().unwrap().to_owned();
        let utf16 = entry.utf16().unwrap().clone();
        assert_eq!(
            book.text_len() as usize,
            text.len(),
            "{}",
            book.id().as_str()
        );
        let wire = snapshot
            .book_by_id(book.id().as_str())
            .expect("the buffer lists it");
        assert_eq!(wire.len(), book.findings().len(), "{}", book.id().as_str());
        for (at, lent) in book.findings().iter().enumerate() {
            let row = wire.at(at).unwrap();
            assert!(
                text.is_char_boundary(lent.from() as usize)
                    && text.is_char_boundary(lent.to() as usize)
            );
            assert_eq!(
                (
                    utf16.to_utf16(lent.from()),
                    utf16.to_utf16(lent.to()),
                    lent.kind()
                ),
                (row.from(), row.to(), row.kind()),
                "{} row {at}",
                book.id().as_str()
            );
            rows += 1;
        }
    }
    rows
}

#[test]
fn refresh_lends_what_publish_encodes_over_the_fixtures() {
    let mut sous = Expediter::new(Brigade::default(), 1 << 20);
    for (id, text) in FIXTURES {
        sous.update(id, Role::Target, text).unwrap();
    }
    for (id, text) in REFERENCES {
        sous.update_with(id, Role::Reference, Retain::ProductsOnly, text)
            .unwrap();
    }
    assert!(
        lent_matches_the_buffer(&mut sous) > 0,
        "the fixtures publish rows"
    );
}

#[test]
fn refresh_lends_what_publish_encodes_over_en_ulb() {
    let dir = format!(
        "{}/../testData/exampleCorpora/en_ulb",
        env!("CARGO_MANIFEST_DIR")
    );
    let mut paths: Vec<_> = std::fs::read_dir(&dir)
        .unwrap_or_else(|error| panic!("{dir}: {error}"))
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "usfm")
        })
        .collect();
    paths.sort();
    assert_eq!(paths.len(), 66, "{dir} is a whole-Bible corpus");
    let mut sous = Expediter::new(Brigade::default(), 64 << 20);
    for path in &paths {
        let id = path.file_name().unwrap().to_string_lossy().into_owned();
        sous.update(
            id.as_str(),
            Role::Target,
            &std::fs::read_to_string(path).unwrap(),
        )
        .unwrap();
    }
    assert!(
        lent_matches_the_buffer(&mut sous) > 100,
        "a Bible publishes rows"
    );
}
