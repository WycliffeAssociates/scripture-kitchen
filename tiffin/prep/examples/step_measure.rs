//! ```text
//! cargo run --release -p tiffin-prep --example step_measure -- DATA
//! DATA/{tagnt,tahot}.db → word counts and twl matches against DATA/demo.db
//! ```

use reference::{Address, Reference};
use std::path::PathBuf;
use tiffin::{Library, rusqlite::Connection};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(std::env::args().nth(1).expect("step_measure DATA"));
    let demo = Library::open(Connection::open(root.join("demo.db"))?)?;
    let ult = demo.bible("en_ult")?;
    let links = demo.notes("en_twl")?;
    for (id, books) in [("tagnt", 39..66), ("tahot", 0..39)] {
        let lib = Library::open(Connection::open(root.join(format!("{id}.db")))?)?;
        let bible = lib.bible(id)?;
        let (mut words, mut sites, mut readings, mut empty, mut strongs) = (0, 0, 0, 0, 0);
        let (mut total, mut exact, mut loose) = (0, 0, 0);
        for code in &mise::books::BOOK_CODES[books] {
            let book = reference::BookKey::new(**code);
            let r = Reference {
                book,
                address: Address::Book,
            };
            let all = bible.words_at(&r)?;
            words += all.len();
            let mut verses = std::collections::BTreeMap::new();
            for verse in all.chunk_by(|a, b| (a.chapter, a.verse) == (b.chapter, b.verse)) {
                verses.insert((verse[0].chapter, verse[0].verse), verse);
            }
            for w in &all {
                strongs += usize::from(w.strong.is_some());
                if let Some(a) = &w.apparatus {
                    sites += 1;
                    readings += a.readings.len();
                    empty += usize::from(w.content.is_empty());
                }
            }
            for link in links.links_at(&r)? {
                let Some(source) = verses.get(&(link.chapter, link.verse)) else {
                    total += 1;
                    continue;
                };
                total += 1;
                let found = ult.link_words(&link, Some(source))?;
                if found.iter().any(|m| m.exact) {
                    exact += 1;
                } else if !found.is_empty() {
                    loose += 1;
                }
            }
        }
        println!(
            "{id}: {words} words ({strongs} with strong), {sites} sites, {readings} readings, {empty} empty. twl {total}, {exact} exact, {loose} loose."
        );
    }
    Ok(())
}
