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
    Ok(())
}
