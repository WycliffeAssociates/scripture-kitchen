//! A Gospel harmony from a shelf: no SQLite, every resource in memory.
//!
//! ```text
//! cargo run --release -p tiffin-prep --example harmony -- BIBLE NOTES [WORDS]
//!     BIBLE  a folder or zip of USFM (WA en_ulb)
//!     NOTES  a notes source tiffin-prep converts (WA en_tn markdown)
//!     WORDS  optional: a Translation Words source (WA en_tw)
//!
//! shelf: en_ulb 66 books 0.41s, en_tn 1189 chapters … 1.9s
//! The feeding of the five thousand
//!   MAT 14:13-21  Now when Jesus heard this, he withdrew …
//!     MAT 14:13  withdrew from there … (note text)
//! ```
//!
//! tiffin-prep converts the notes; the shelf takes them as `Parts`, as
//! `Library::install_notes` would.

use std::time::Instant;

use tiffin::{Container, Preset, Shelf};

const HARMONY: [(&str, [&str; 4]); 3] = [
    (
        "The feeding of the five thousand",
        ["MAT 14:13-21", "MRK 6:30-44", "LUK 9:10-17", "JHN 6:1-14"],
    ),
    (
        "Peter's confession",
        ["MAT 16:13-20", "MRK 8:27-30", "LUK 9:18-21", "JHN 6:66-69"],
    ),
    (
        "The triumphal entry",
        ["MAT 21:1-11", "MRK 11:1-11", "LUK 19:28-40", "JHN 12:12-19"],
    ),
];

fn container(path: &str) -> Container {
    let path = std::path::Path::new(path);
    if path.is_dir() {
        Container::read(path).unwrap()
    } else {
        Container::zip(&std::fs::read(path).unwrap()).unwrap()
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [bible, notes, rest @ ..] = &args[..] else {
        eprintln!("harmony BIBLE NOTES [WORDS]");
        std::process::exit(2);
    };
    let mut shelf = Shelf::new();
    let started = Instant::now();
    let bible = container(bible);
    let installed = shelf.add("bible", &bible, &bible.sha256()).unwrap();
    let bible_time = started.elapsed();
    let started = Instant::now();
    let source = container(notes);
    let prepared = tiffin_prep::prepare(&source).unwrap();
    let prepared_time = started.elapsed();
    let added = shelf
        .add_notes("notes", &prepared.notes, &source.sha256())
        .unwrap();
    let notes_time = started.elapsed();
    println!(
        "shelf: bible {} books in {bible_time:.2?}; notes {} books, {} items: converted in {prepared_time:.2?}, shelved by {notes_time:.2?}",
        installed.books.len(),
        added.books.len(),
        added.items
    );
    if let Some(words) = rest.first() {
        let source = container(words);
        let prepared = tiffin_prep::prepare(&source).unwrap();
        let added = shelf
            .add_notes("words", &prepared.notes, &source.sha256())
            .unwrap();
        println!(
            "        words {} articles, {} links",
            added.articles,
            prepared.notes.links.len()
        );
    }
    drop((source, prepared, bible));
    println!(
        "        resident after the sources are dropped: {}",
        resident()
    );
    let bible = shelf.bible("bible").unwrap();
    let notes = shelf.notes("notes").unwrap();
    let words = shelf.notes("words").ok();
    for (title, refs) in HARMONY {
        println!("\n{title}");
        for reference in refs {
            let passage = bible.passage_str(reference).unwrap();
            let text = passage.pieces[0].text(&Preset::Reader.filter());
            println!("  {reference:<13} {}", clip(&text, 110));
            for note in notes.at_str(reference).unwrap() {
                let heading = note.heading.as_deref().unwrap_or("");
                println!(
                    "    {}:{:<6} {heading}: {}",
                    note.chapter,
                    note.verse,
                    clip(&note.text(), 80)
                );
            }
            if let Some(words) = &words {
                let keys: Vec<String> = words
                    .articles_at_str(reference)
                    .unwrap()
                    .into_iter()
                    .chain(words.links_at_str(reference).unwrap().into_iter().map(|l| {
                        tiffin::Listing {
                            title: l.article.clone(),
                            key: l.article,
                            kind: tiffin::RefKind::Refs,
                        }
                    }))
                    .map(|l| l.key)
                    .fold(Vec::new(), |mut out, key| {
                        if !out.contains(&key) {
                            out.push(key);
                        }
                        out
                    });
                if !keys.is_empty() {
                    println!("    words: {}", keys.join(", "));
                }
            }
        }
    }
}

/// This process's resident memory, from /proc (Linux); "?" elsewhere.
fn resident() -> String {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmRSS:"))
                .map(|l| l[6..].trim().to_owned())
        })
        .unwrap_or_else(|| "?".to_owned())
}

fn clip(text: &str, chars: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= chars {
        return text;
    }
    format!("{}…", text.chars().take(chars).collect::<String>())
}
