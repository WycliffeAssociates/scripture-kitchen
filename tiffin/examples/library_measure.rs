//! What a library costs on disk, table by table, and what reading it costs, cold and warm.
//!
//! ```text
//! cargo run --release -p tiffin --features cli --example library_measure -- \
//!     bible:asv=~/corpora/asv/eng-asv_usfm.zip notes:/tmp/tiffin-notes-en_tn.sqlite=en_tn
//!
//! asv (bible): install 1.52s; 9.37 MB: books 0.01, chunks 4.42, toc 2.30, verse_text 2.66, …
//!   passage MAT 4:1-11; LUK 4:1-13   cold 1.91ms  warm 717µs
//!   search Melchizedek, 20 with snippets  cold …  warm …
//! en_tn (notes): 21.4 MB: chunks 4.5, items 9.8, note_text 6.9, …
//!   notes at JHN 3:16  cold …  warm …
//! ```
//!
//! `prebuilt:FILE=ID` exports ID from FILE and installs the prebuilt into an empty library.
//!
//! Cold is open + the first read; warm is the median of 15 on an open handle.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use tiffin::rusqlite::Connection;
use tiffin::{Container, Library};

const PASSAGES: [&str; 2] = ["MAT 4:1-11; LUK 4:1-13", "PSA 119"];
const VERSE_QUERY: &str = "Melchizedek";
const NOTE_PLACES: [&str; 2] = ["JHN 3:16", "ROM 8"];
const NOTE_QUERY: &str = "Melchizedek";

fn main() {
    for arg in std::env::args().skip(1) {
        let (kind, rest) = arg
            .split_once(':')
            .expect("bible:name=path or notes:file=id");
        let (left, right) = rest
            .split_once('=')
            .expect("bible:name=path or notes:file=id");
        match kind {
            "bible" => bible(left, Path::new(right)),
            "notes" => notes(Path::new(left), right),
            "prebuilt" => prebuilt(Path::new(left), right),
            _ => panic!("bible:, notes: or prebuilt:"),
        }
    }
}

fn bible(name: &str, path: &Path) {
    let container = if path.is_dir() {
        Container::read(path).unwrap()
    } else {
        Container::zip(&std::fs::read(path).unwrap()).unwrap()
    };
    let file = std::env::temp_dir().join(format!("tiffin-measure-{name}.sqlite"));
    let _ = std::fs::remove_file(&file);
    let started = Instant::now();
    {
        let library = Library::open(Connection::open(&file).unwrap()).unwrap();
        library.install(name, &container, "x").unwrap();
    }
    let install = started.elapsed();
    vacuum(&file);
    println!("{name} (bible): install {install:.2?}; {}", sizes(&file));
    let open = || Library::open(Connection::open(&file).unwrap()).unwrap();
    for passage in PASSAGES {
        let cold = once(|| {
            let library = open();
            library.bible(name).unwrap().passage_str(passage).unwrap();
        });
        let library = open();
        let bible = library.bible(name).unwrap();
        let warm = median(|| {
            bible.passage_str(passage).unwrap();
        });
        println!("  passage {passage:<24} cold {cold:>9.2?}  warm {warm:>9.2?}");
    }
    let mut hits = 0;
    let cold = once(|| hits = verse_hits(&open(), name, VERSE_QUERY).len());
    let library = open();
    let warm = median(|| {
        verse_hits(&library, name, VERSE_QUERY);
    });
    println!("  search {VERSE_QUERY}, {hits} with snippets  cold {cold:>9.2?}  warm {warm:>9.2?}");
    println!(
        "    {}",
        verse_hits(&library, name, VERSE_QUERY)
            .first()
            .cloned()
            .unwrap_or_default()
    );
}

fn notes(file: &Path, id: &str) {
    vacuum(file);
    println!("{id} (notes): {}", sizes(file));
    let open = || Library::open(Connection::open(file).unwrap()).unwrap();
    for place in NOTE_PLACES {
        let mut found = 0;
        let cold = once(|| found = open().notes(id).unwrap().at_str(place).unwrap().len());
        let library = open();
        let notes = library.notes(id).unwrap();
        let warm = median(|| {
            notes.at_str(place).unwrap();
        });
        println!("  notes at {place:<10} ({found:>3})  cold {cold:>9.2?}  warm {warm:>9.2?}");
    }
    let library = open();
    let notes = library.notes(id).unwrap();
    let mut entries = 0;
    let cold = once(|| entries = open().notes(id).unwrap().contents().unwrap().len());
    let warm = median(|| {
        notes.contents().unwrap();
    });
    println!("  contents ({entries} entries)  cold {cold:>9.2?}  warm {warm:>9.2?}");
    let mut hits = 0;
    let cold = once(|| hits = note_hits(&open(), id, NOTE_QUERY).len());
    let warm = median(|| {
        note_hits(&library, id, NOTE_QUERY);
    });
    println!("  search {NOTE_QUERY}, {hits} with snippets  cold {cold:>9.2?}  warm {warm:>9.2?}");
    println!(
        "    {}",
        note_hits(&library, id, NOTE_QUERY)
            .first()
            .cloned()
            .unwrap_or_default()
    );
    let articles = notes.articles().unwrap();
    if let Some((key, _)) = articles.get(articles.len() / 2) {
        let cold = once(|| {
            open().notes(id).unwrap().article(key).unwrap().unwrap();
        });
        let warm = median(|| {
            notes.article(key).unwrap().unwrap();
        });
        println!(
            "  article {key} (of {})  cold {cold:>9.2?}  warm {warm:>9.2?}",
            articles.len()
        );
        let warm = median(|| {
            notes.articles_at_str("GEN 12").unwrap();
        });
        println!("  articles at GEN 12  warm {warm:>9.2?}");
    }
    let mut found = 0;
    let cold = once(|| {
        found = open()
            .notes(id)
            .unwrap()
            .links_at_str("JHN 3:16")
            .unwrap()
            .len()
    });
    if found > 0 {
        let warm = median(|| {
            notes.links_at_str("JHN 3:16").unwrap();
        });
        println!("  links at JHN 3:16 ({found})  cold {cold:>9.2?}  warm {warm:>9.2?}");
        let cold = once(|| found = open().notes(id).unwrap().links_to("kt/god").unwrap().len());
        let warm = median(|| {
            notes.links_to("kt/god").unwrap();
        });
        println!("  links to kt/god ({found})  cold {cold:>9.2?}  warm {warm:>9.2?}");
    }
}

/// Export `id` from `file`, install the prebuilt into an empty library, and time its search rebuild.
fn prebuilt(file: &Path, id: &str) {
    let source = Library::open(Connection::open(file).unwrap()).unwrap();
    let out = std::env::temp_dir().join(format!("tiffin-measure-{id}.sqlite.gz"));
    let export = once(|| source.export(id, &out).unwrap());
    let gz = std::fs::read(&out).unwrap();
    let raw = u32::from_le_bytes(gz[gz.len() - 4..].try_into().unwrap());
    let sha = tiffin::sha256(&gz);
    let target = std::env::temp_dir().join(format!("tiffin-measure-{id}-from-prebuilt.sqlite"));
    let _ = std::fs::remove_file(&target);
    let library = Library::open(Connection::open(&target).unwrap()).unwrap();
    let install = once(|| {
        library.install_zip(id, &gz, &sha).unwrap();
    });
    let reindex = once(|| library.reindex(id).unwrap());
    println!(
        "{id} (prebuilt): export {export:.2?}; {:.2} MB raw, {:.2} MB gz; install {install:.2?}, of it search entries ≈ {reindex:.2?}",
        mb(u64::from(raw)),
        mb(gz.len() as u64)
    );
}

fn once(work: impl FnOnce()) -> Duration {
    let started = Instant::now();
    work();
    started.elapsed()
}

fn median(mut work: impl FnMut()) -> Duration {
    let mut runs: Vec<Duration> = (0..15)
        .map(|_| {
            let started = Instant::now();
            work();
            started.elapsed()
        })
        .collect();
    runs.sort();
    runs[runs.len() / 2]
}

fn vacuum(file: &Path) {
    Connection::open(file)
        .unwrap()
        .execute_batch("VACUUM")
        .unwrap();
}

fn mb(bytes: u64) -> f64 {
    bytes as f64 / 1e6
}

/// Bytes per table, an index or an FTS5 shadow table counted with its owner.
fn sizes(file: &Path) -> String {
    let conn = Connection::open(file).unwrap();
    let rows: Vec<(String, i64)> = conn
        .prepare("SELECT name, sum(pgsize) FROM dbstat GROUP BY name")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let owners: BTreeMap<String, String> = conn
        .prepare("SELECT name, tbl_name FROM sqlite_master")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let mut tables: BTreeMap<String, i64> = BTreeMap::new();
    for (name, bytes) in rows {
        let mut owner = owners.get(&name).cloned().unwrap_or(name.clone());
        for fts in ["verse_text", "note_text", "article_text"] {
            if owner.starts_with(&format!("{fts}_")) {
                owner = fts.to_owned();
            }
        }
        *tables.entry(owner).or_default() += bytes;
    }
    let total = std::fs::metadata(file).unwrap().len();
    let parts: Vec<String> = tables
        .iter()
        .filter(|(_, b)| **b > 8192)
        .map(|(t, b)| format!("{t} {:.2}", mb(*b as u64)))
        .collect();
    format!("{:.2} MB: {}", mb(total), parts.join(", "))
}

// Search with snippets, the one part that differs between schema 2 (FTS5's snippet()) and 3.

fn verse_hits(library: &Library, id: &str, query: &str) -> Vec<String> {
    library
        .bible(id)
        .unwrap()
        .search(query, 20)
        .unwrap()
        .iter()
        .map(|verse| {
            format!(
                "{} {}:{} {}",
                verse.book,
                verse.chapter,
                verse.verse,
                verse.snippet(query)
            )
        })
        .collect()
}

fn note_hits(library: &Library, id: &str, query: &str) -> Vec<String> {
    library
        .notes(id)
        .unwrap()
        .search(query, 20)
        .unwrap()
        .iter()
        .map(|note| {
            format!(
                "{} {}:{} {}",
                note.book,
                note.chapter,
                note.verse,
                note.snippet(query)
            )
        })
        .collect()
}
