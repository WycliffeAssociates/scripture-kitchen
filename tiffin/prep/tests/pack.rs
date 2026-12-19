use std::{ops::Range, path::PathBuf};
use tiffin::{
    Container, Error, Library, Shelf,
    pack::{Builder, Key, Kind, RangeRead, Reader, Scheme, Section},
};

fn fixture(path: &str) -> Container {
    Container::read(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path)).unwrap()
}
fn db() -> Library {
    Library::open(tiffin::rusqlite::Connection::open_in_memory().unwrap()).unwrap()
}
fn ult() -> Container {
    fixture("../tests/fixtures/words/en_ult")
}

#[test]
fn resource_round_trip() {
    let source = db();
    let dest = db();
    let mut shelf = Shelf::new();
    source.install("combined", &ult(), "0").unwrap();
    for (id, path) in [
        ("combined", "tests/read/sources/wa_tn"),
        ("lex", "../tests/fixtures/ubs/greek"),
        ("tw", "tests/read/sources/wa_tw"),
        ("twl", "tests/read/sources/uw_twl"),
    ] {
        let notes = tiffin_prep::prepare(&fixture(path)).unwrap().notes;
        source.install_notes(id, &notes, "0").unwrap();
        let bytes = source.export_pack(id).unwrap();
        dest.install_zip(id, &bytes, &tiffin::sha256(&bytes))
            .unwrap();
        shelf.add_pack(id, &bytes).unwrap();
        assert_eq!(dest.export_pack(id).unwrap(), bytes);
        assert_eq!(dest.resources().unwrap(), shelf.resources());
        assert_eq!(
            dest.notes(id).unwrap().contents().unwrap(),
            shelf.notes(id).unwrap().contents().unwrap()
        );
    }
    let words = source
        .bible("combined")
        .unwrap()
        .words_at_str("JHN 3:16")
        .unwrap();
    assert!(!words.is_empty());
    assert_eq!(
        shelf
            .bible("combined")
            .unwrap()
            .words_at_str("JHN 3:16")
            .unwrap(),
        words
    );
    assert_eq!(
        shelf.notes("lex").unwrap().entries("G2316").unwrap(),
        source.notes("lex").unwrap().entries("G2316").unwrap()
    );
    let mut broken = source.export_pack("lex").unwrap();
    *broken.last_mut().unwrap() ^= 1;
    assert!(
        dest.install_zip("combined", &broken, &tiffin::sha256(&broken))
            .is_err()
    );
    assert!(shelf.add_pack("combined", &broken).is_err());
    assert!(dest.bible("combined").is_ok() && shelf.bible("combined").is_ok());
}

struct Counting<'a> {
    bytes: &'a [u8],
    reads: &'a mut Vec<Range<u64>>,
}
impl RangeRead for Counting<'_> {
    fn read_range(&mut self, r: Range<u64>) -> Result<Vec<u8>, Error> {
        self.reads.push(r.clone());
        self.bytes.read_range(r)
    }
}
#[test]
fn sparse_chapter_takes_one_range_after_open() {
    let db = db();
    db.install("ult", &ult(), "0").unwrap();
    let mut bytes = db.export_pack("ult").unwrap();
    let mut reads = vec![];
    let mut reader = Reader::open(Counting {
        bytes: &bytes,
        reads: &mut reads,
    })
    .unwrap();
    let raw = reader.chapter(Section::Bible, *b"JHN", 3).unwrap();
    assert!(raw.starts_with(b"\\c 3"));
    assert_eq!(reads.len(), 3);
    assert_eq!(reads[0], 0..64);
    let fetched: u64 = reads.iter().map(|r| r.end - r.start).sum();
    assert!(fetched < bytes.len() as u64);
    bytes[reads[2].start as usize] ^= 1;
    assert!(
        Reader::open(bytes.as_slice())
            .unwrap()
            .chapter(Section::Bible, *b"JHN", 3)
            .is_err()
    );
    bytes[64] ^= 1;
    assert!(Reader::open(bytes.as_slice()).is_err());
    assert!(Reader::open(&bytes[..50]).is_err());
}

#[test]
fn split_restores_words_and_rejects_changed_text() {
    let db = db();
    db.install("ult", &ult(), "0").unwrap();
    let split = tiffin::pack::split(ult()).unwrap();
    let mut shelf = Shelf::new();
    shelf.add("clean", &split.clean, "0").unwrap();
    for (code, ch, v) in [(*b"JHN", 3, 16), (*b"GEN", 1, 1), (*b"PSA", 3, 0)] {
        let reference = format!("{} {ch}:{v}", std::str::from_utf8(&code).unwrap());
        let expected = db.bible("ult").unwrap().words_at_str(&reference).unwrap();
        assert!(!expected.is_empty());
        let clean = shelf.bible("clean").unwrap();
        assert!(clean.words_at_str(&reference).unwrap().is_empty());
        let passage = clean.passage_str(&reference).unwrap();
        let usfm = passage.pieces[0].usfm();
        assert!(!usfm.contains("\\zaln") && !usfm.contains("\\w "));
        let text = tiffin::text(usfm, &tiffin::Preset::Reader.with(None, Some(v == 0)));
        for pack in [&split.words, &split.bytes] {
            let mut reader = Reader::open(pack.as_slice()).unwrap();
            reader.verify().unwrap();
            let rows = reader.alignments(code, ch).unwrap();
            let row = rows.iter().find(|r| r.verse == v).unwrap();
            assert_eq!(row.resolve(&text).unwrap(), expected);
            assert!(row.resolve(&format!("added {text}")).is_err());
            let shifted = row.resolve(&format!("…{text}"));
            if reader.kind() == tiffin::pack::Kind::Words {
                assert_eq!(shifted.unwrap(), expected);
            } else {
                assert!(shifted.is_err());
            }
        }
    }
}

#[test]
fn review_chapter_labels_are_not_unique_keys() {
    for label in ["1", "1a"] {
        let data = format!("\\id GEN\n\\c 1\n\\p \\v 1 First\n\\c {label}\n\\p \\v 2 Second");
        let lib = db();
        lib.install(
            "b",
            &Container::new(vec![("GEN.usfm".into(), data.into_bytes())]),
            "0",
        )
        .unwrap();
        let pack = lib.export_pack("b").unwrap();
        let mut reader = Reader::open(pack.as_slice()).unwrap();
        assert_eq!(reader.scheme(), Scheme::Bcv);
        let key = Key::new(Section::Bible, &["GEN", "2"]);
        assert_eq!(reader.label(&key), Some(label));
        assert!(
            String::from_utf8(reader.read(&key).unwrap())
                .unwrap()
                .contains("Second")
        );
        if label == "1" {
            assert!(reader.chapter(Section::Bible, *b"GEN", 1).is_err());
        }
        lib.install_zip("copy", &pack, &tiffin::sha256(&pack))
            .unwrap();
        assert_eq!(lib.export_pack("copy").unwrap(), pack);
    }
}

#[test]
fn review_position_zero_is_distinct_from_absent() {
    let data = r#"\id JHN
\c 1
\p \v 1 \zaln-s |x-content="θεός" x-ognt-sort="0"\*\w God|x-occurrence="1"\w*\zaln-e\*"#;
    let split = tiffin::pack::split(Container::new(vec![(
        "JHN.usfm".into(),
        data.as_bytes().to_vec(),
    )]))
    .unwrap();
    for bytes in [split.words, split.bytes] {
        let mut reader = Reader::open(bytes.as_slice()).unwrap();
        let rows = reader.alignments(*b"JHN", 1).unwrap();
        assert_eq!(rows[0].resolve("God").unwrap()[0].position, Some(0));
    }
}

#[test]
fn citation_paths_preserve_work_book_section_and_line() {
    let mut pack = Builder::new(Scheme::Cts);
    let invalid = Key::new(Section::Text, &["work", &"x".repeat(128)]);
    assert!(pack.add(invalid, b"invalid").is_err());
    for line in ["1", "01", "128", "1a"] {
        let key = Key::new(Section::Text, &["tlg0012.tlg001", "1", "1", line]);
        pack.add(key, line.as_bytes()).unwrap();
    }
    let bytes = pack.finish(Kind::Resource).unwrap();
    let mut reader = Reader::open(bytes.as_slice()).unwrap();
    reader.verify().unwrap();
    assert_eq!(reader.scheme(), Scheme::Cts);
    for line in ["1", "01", "128", "1a"] {
        assert_eq!(
            reader
                .read_path(Section::Text, &["tlg0012.tlg001", "1", "1", line])
                .unwrap(),
            line.as_bytes()
        );
    }
    assert!(reader.chapter(Section::Bible, *b"GEN", 1).is_err());
    assert!(Shelf::new().add_pack("b", &bytes).is_err());
}
