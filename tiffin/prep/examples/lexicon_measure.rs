//! What UBS's dictionaries cost as lexicons and how often a Bible's word
//! reaches its entry and the one sense it has at its verse.
//!
//! ```text
//! cargo run --release -p tiffin-prep --example lexicon_measure -- \
//!     LIB.sqlite ~/ubs/greek ~/ubs/hebrew ~/en_ult ~/el-x-koine_ugnt ~/hbo_uhb
//! ```

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use tiffin::rusqlite::Connection;
use tiffin::{Container, Library};

const BOOKS: [&str; 66] = [
    "GEN", "EXO", "LEV", "NUM", "DEU", "JOS", "JDG", "RUT", "1SA", "2SA", "1KI", "2KI", "1CH",
    "2CH", "EZR", "NEH", "EST", "JOB", "PSA", "PRO", "ECC", "SNG", "ISA", "JER", "LAM", "EZK",
    "DAN", "HOS", "JOL", "AMO", "OBA", "JON", "MIC", "NAM", "HAB", "ZEP", "HAG", "ZEC", "MAL",
    "MAT", "MRK", "LUK", "JHN", "ACT", "ROM", "1CO", "2CO", "GAL", "EPH", "PHP", "COL", "1TH",
    "2TH", "1TI", "2TI", "TIT", "PHM", "HEB", "JAS", "1PE", "2PE", "1JN", "2JN", "3JN", "JUD",
    "REV",
];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some([lib, greek, hebrew, ult, ugnt, uhb]) = args.get(..6) else {
        eprintln!("lexicon_measure LIB.sqlite UBS_GREEK UBS_HEBREW ULT UGNT UHB");
        std::process::exit(2);
    };
    let alone = format!("{lib}.lexicons");
    for path in [lib.as_str(), alone.as_str()] {
        let _ = std::fs::remove_file(path);
    }
    let library = Library::open(Connection::open(lib).unwrap()).unwrap();
    let only = Library::open(Connection::open(&alone).unwrap()).unwrap();
    for (id, dir) in [("ubs_gnt", greek), ("ubs_hb", hebrew)] {
        let container = Container::read(Path::new(dir)).unwrap();
        let start = Instant::now();
        let prepared = tiffin_prep::prepare(&container).unwrap();
        let read = start.elapsed();
        let start = Instant::now();
        library.install_notes(id, &prepared.notes, "0").unwrap();
        let installed = start.elapsed();
        only.install_notes(id, &prepared.notes, "0").unwrap();
        let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
        for f in &prepared.findings {
            *kinds.entry(f.kind).or_default() += 1;
        }
        let parts = &prepared.notes;
        println!(
            "{id}: read {read:.2?}, install {installed:.2?}; {} articles, {} lexemes, {} senses, {} refs; findings {kinds:?}",
            parts.articles.len(),
            parts.lexemes.len(),
            parts.senses.len(),
            parts.senses.iter().map(|s| s.refs.len()).sum::<usize>()
        );
        if std::env::var_os("FINDINGS").is_some() {
            for f in prepared.findings.iter().take(20) {
                println!("  {}\t{}", f.kind, f.detail);
            }
        }
    }
    drop(only);
    let size = |p: &str| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0) as f64 / 1e6;
    println!("both lexicons alone: {:.1} MB", size(&alone));
    for (id, dir) in [("en_ult", ult), ("ugnt", ugnt), ("uhb", uhb)] {
        library
            .install(id, &Container::read(Path::new(dir)).unwrap(), "0")
            .unwrap();
    }
    let start = Instant::now();
    let god = library.notes("ubs_gnt").unwrap().entries("G2316").unwrap();
    println!(
        "entries G2316: {} entries, {} senses, {:.2?}",
        god.len(),
        god[0].senses.len(),
        start.elapsed()
    );
    for bible in ["en_ult", "ugnt", "uhb"] {
        let handle = library.bible(bible).unwrap();
        let mut count: BTreeMap<&str, usize> = BTreeMap::new();
        let mut by_book: BTreeMap<String, (usize, usize)> = BTreeMap::new();
        let mut spent = Duration::ZERO;
        let mut asked = 0usize;
        for book in BOOKS {
            let Ok(words) = handle.words_at_str(book) else {
                continue;
            };
            for word in words {
                if word.strong.is_none() && word.lemma.is_none() {
                    continue;
                }
                let greek = word.strong.as_deref().is_some_and(|s| s.starts_with('G'));
                let lexicon = library
                    .notes(if greek { "ubs_gnt" } else { "ubs_hb" })
                    .unwrap();
                let start = Instant::now();
                let entries = lexicon.entries_for(&word).unwrap();
                spent += start.elapsed();
                asked += 1;
                *count.entry("words").or_default() += 1;
                let row = by_book.entry(book.to_owned()).or_default();
                row.0 += 1;
                let Some(first) = entries.first() else {
                    *count.entry("no entry").or_default() += 1;
                    continue;
                };
                *count.entry("entry").or_default() += 1;
                match first.here.len() {
                    0 => *count.entry("verse not cited").or_default() += 1,
                    1 => {
                        *count.entry("one sense").or_default() += 1;
                        row.1 += 1;
                    }
                    _ => *count.entry("several senses").or_default() += 1,
                }
            }
        }
        println!(
            "{bible}: {count:?}; entries_for {:.1?} each",
            spent / asked.max(1) as u32
        );
        if std::env::var_os("BY_BOOK").is_some() {
            for (book, (words, one)) in &by_book {
                println!(
                    "  {book} {one}/{words} ({:.1}%)",
                    100.0 * *one as f64 / (*words).max(1) as f64
                );
            }
        }
    }
}
