//! cargo run --release -p tiffin-prep --example pack -- <dir with demo.db and en_ult/>
use std::{fs::File, ops::Range, path::PathBuf};
use tiffin::{
    Error, Library, Shelf,
    pack::{RangeRead, Reader, Section},
    rusqlite::Connection,
};

struct Meter<'a>(File, &'a mut Vec<usize>);
impl RangeRead for Meter<'_> {
    fn read_range(&mut self, r: Range<u64>) -> Result<Vec<u8>, Error> {
        let data = self.0.read_range(r)?;
        self.1.push(data.len());
        Ok(data)
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = PathBuf::from(std::env::args_os().nth(1).unwrap());
    let source = Library::open(Connection::open(dir.join("demo.db"))?)?;
    if std::env::args().nth(2).as_deref() == Some("check") {
        return check(&dir, &source);
    }
    if std::env::args().nth(2).as_deref() == Some("split") {
        return measure_split(&dir, &source);
    }
    for (id, section) in [
        ("en_ult", Section::Bible),
        ("en_tn", Section::Notes),
        ("ubs_gnt", Section::Metadata),
    ] {
        let file = dir.join(format!("{id}.pack"));
        source.export(id, &file)?;
        let mut reads = vec![];
        let mut reader = Reader::open(Meter(File::open(&file)?, &mut reads))?;
        if section != Section::Metadata {
            reader.chapter(section, *b"JHN", 3)?;
        }
        let data = std::fs::read(file)?;
        println!(
            "{id} {} bytes, reads {reads:?} = {}",
            data.len(),
            reads.iter().sum::<usize>()
        );
        let db = Library::open(Connection::open_in_memory()?)?;
        db.install_zip(id, &data, &tiffin::sha256(&data))?;
        let mut shelf = Shelf::new();
        shelf.add_pack(id, &data)?;
        assert_eq!(db.resources()?, shelf.resources());
        assert_eq!(db.export_pack(id)?, data);
    }
    measure_split(&dir, &source)?;
    Ok(())
}

fn spans(s: &str) -> Vec<Range<usize>> {
    let mut out = vec![];
    mise::words::for_each_word(s, |a, b| out.push(a as usize..b as usize));
    out
}

fn measure_split(
    dir: &std::path::Path,
    source: &Library,
) -> Result<(), Box<dyn std::error::Error>> {
    let split = tiffin::pack::split(tiffin::Container::read(&dir.join("en_ult"))?)?;
    let db = Library::open(Connection::open_in_memory()?)?;
    db.install("clean", &split.clean, "0")?;
    for (name, data) in [
        ("clean", db.export_pack("clean")?.as_slice()),
        ("words", split.words.as_slice()),
        ("bytes", split.bytes.as_slice()),
    ] {
        let file = dir.join(format!("{name}.pack"));
        std::fs::write(&file, data)?;
        let mut reads = vec![];
        let mut reader = Reader::open(Meter(File::open(file)?, &mut reads))?;
        reader.chapter(
            if name == "clean" {
                Section::Bible
            } else {
                Section::Alignment
            },
            *b"JHN",
            3,
        )?;
        println!(
            "{name} {} bytes, reads {reads:?} = {}",
            data.len(),
            reads.iter().sum::<usize>()
        );
    }
    check(dir, source)
}

fn check(dir: &std::path::Path, source: &Library) -> Result<(), Box<dyn std::error::Error>> {
    use tiffin::pack::Address;
    let words = std::fs::read(dir.join("words.pack"))?;
    let bytes = std::fs::read(dir.join("bytes.pack"))?;
    let mut indexes = Reader::open(words.as_slice())?;
    let mut offsets = Reader::open(bytes.as_slice())?;
    indexes.verify()?;
    offsets.verify()?;
    let mut clean = Reader::open(std::fs::File::open(dir.join("clean.pack"))?)?;
    let bible = source.bible("en_ult")?;
    let (mut verses, mut words, mut links, mut markup, mut indexed, mut bytes, mut edits) =
        (0, 0, 0, 0, 0, 0, 0);
    for key in indexes.keys().cloned().collect::<Vec<_>>() {
        let book: [u8; 3] = key.path[0].as_bytes().try_into()?;
        let ch = key.path[1].parse::<u16>()?;
        let code = std::str::from_utf8(&book)?;
        let usfm = String::from_utf8(clean.chapter(Section::Bible, book, ch)?)?;
        let toc = usfm_onion::toc(usfm.as_bytes(), &usfm_onion::lex(&usfm));
        let places = toc.places(&usfm);
        let original = bible.words_at(&reference::Reference {
            book: reference::BookKey::new(book),
            address: reference::Address::Chapters { from: ch, to: ch },
        })?;
        let a = indexes.alignments(book, ch)?;
        let b = offsets.alignments(book, ch)?;
        assert_eq!(a.len(), b.len());
        let mut chapter_words = 0;
        for (a, b) in a.iter().zip(&b) {
            assert_eq!(a.verse, b.verse);
            let v = a.verse;
            let p = places
                .iter()
                .find(|p| matches!(p.address,reference::Address::Verses{from,..} if from.verse==v))
                .unwrap_or_else(|| panic!("{code} {ch}:{v}"));
            let tile = &usfm[p.opening as usize..p.to as usize];
            let filter = tiffin::Preset::Reader.with(None, Some(v == 0));
            let text = tiffin::text(tile, &filter);
            let resolved = a
                .resolve(&text)
                .unwrap_or_else(|e| panic!("{code} {ch}:{v} {e}"));
            assert_eq!(resolved, b.resolve(&text)?);
            let expected = original.iter().filter(|w| w.verse == v).collect::<Vec<_>>();
            assert_eq!(
                resolved.iter().collect::<Vec<_>>(),
                expected,
                "{code} {ch}:{v}"
            );
            verses += 1;
            chapter_words += resolved.len();
            links += a.addresses().count();
            let marked = tiffin::text(&format!("{tile} \\f + \\ft example\\f*"), &filter);
            assert_eq!(marked, text);
            assert_eq!(a.resolve(&marked)?, b.resolve(&marked)?);
            markup += a.addresses().count();

            let before = spans(&text);
            if before.is_empty() {
                continue;
            }
            let mid = before.len() / 2;
            let mut edited = text.clone();
            edited.replace_range(
                before[mid].clone(),
                &format!("{}x", &text[before[mid].clone()]),
            );
            let after = spans(&edited);
            assert_eq!(before.len(), after.len());
            assert!(a.resolve(&edited).is_err() && b.resolve(&edited).is_err());
            edits += 1;
            for (i, r) in a.addresses().zip(b.addresses()) {
                let (Address::Word(i), Address::Bytes(r)) = (i, r) else {
                    unreachable!()
                };
                let n = usize::from(*i);
                assert_eq!(before[n], r.start as usize..r.end as usize);
                if text[before[n].clone()] == edited[after[n].clone()] {
                    indexed += 1;
                    bytes += usize::from(before[n] == after[n]);
                }
            }
        }
        assert_eq!(chapter_words, original.len(), "{code} {ch}");
        words += chapter_words;
    }
    println!(
        "{verses} verses {words} source words {links} links, markup {markup} both, {edits} replacements: indexes {indexed}, bytes {bytes}"
    );
    Ok(())
}
