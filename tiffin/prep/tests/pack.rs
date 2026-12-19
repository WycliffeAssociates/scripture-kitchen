use std::{ops::Range, path::PathBuf};
use tiffin::{
    Container, Error, Library, Shelf,
    pack::{RangeRead, Reader, Section},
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
