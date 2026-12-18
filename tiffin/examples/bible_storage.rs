//! What a Bible costs in the library, as built and compacted, and what reading it costs.
//!
//! ```text
//! cargo run --release -p tiffin --features cli --example bible_storage -- \
//!     en_ulb=testData/exampleCorpora/en_ulb bsb=testData/exampleCorpora/examples.bsb asv=~/corpora/asv/eng-asv_usfm.zip
//!
//! asv   built 29.1 MB: books 19.4, toc 7.1 (text 4.3), verse_text 2.5, …
//!       (a) contentless verse_text, no toc.text  24.8 MB
//!       (b) + books.usfm deflated per chapter     9.2 MB
//!       passage MAT 4:1-11; LUK 4:1-13  cold … warm …   inflate its chapters …
//!       search Melchizedek (n hits) with snippets  built … (a) … (b) …
//! ```

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::time::{Duration, Instant};

use tiffin::rusqlite::{Connection, params};
use tiffin::{Container, Filter, Library, Show};

const PASSAGES: [&str; 2] = ["MAT 4:1-11; LUK 4:1-13", "PSA 119"];
const QUERY: &str = "Melchizedek";

fn main() {
    for arg in std::env::args().skip(1) {
        let (name, path) = arg.split_once('=').expect("name=path");
        let path = Path::new(path);
        let container = if path.is_dir() {
            Container::read(path).unwrap()
        } else {
            Container::zip(&std::fs::read(path).unwrap()).unwrap()
        };
        let dir = std::env::temp_dir();
        let built = dir.join(format!("tiffin-bible-{name}.sqlite"));
        let a = dir.join(format!("tiffin-bible-{name}-a.sqlite"));
        let b = dir.join(format!("tiffin-bible-{name}-b.sqlite"));
        for file in [&built, &a, &b] {
            let _ = std::fs::remove_file(file);
        }
        let started = Instant::now();
        {
            let library = Library::open(Connection::open(&built).unwrap()).unwrap();
            library.install(name, &container, "x").unwrap();
        }
        let install = started.elapsed();
        vacuum(&built);
        println!("{name}: install {install:.2?}");
        report("built", &built);
        let text: i64 = Connection::open(&built)
            .unwrap()
            .query_row("SELECT sum(length(text)) FROM toc", [], |r| r.get(0))
            .unwrap();
        println!("    toc.text {:.2} MB", mb(text as u64));

        std::fs::copy(&built, &a).unwrap();
        {
            let conn = Connection::open(&a).unwrap();
            conn.execute_batch(
                "CREATE VIRTUAL TABLE vt USING fts5 (text, content = '', contentless_delete = 1);
                 INSERT INTO vt (rowid, text) SELECT id, text FROM toc WHERE kind = 'verse';
                 DROP VIEW v1_verses; DROP TRIGGER toc_text_insert; DROP TRIGGER toc_text_delete;
                 DROP TABLE verse_text; ALTER TABLE vt RENAME TO verse_text;
                 ALTER TABLE toc DROP COLUMN text;",
            )
            .unwrap();
        }
        vacuum(&a);
        report("(a) contentless verse_text, no toc.text", &a);

        std::fs::copy(&a, &b).unwrap();
        {
            let conn = Connection::open(&b).unwrap();
            conn.execute_batch(
                "CREATE TABLE chunks (resource TEXT, book TEXT, chunk INTEGER, chapter INTEGER, start INTEGER, end INTEGER, data BLOB,
                 PRIMARY KEY (resource, book, chunk)) STRICT;",
            )
            .unwrap();
            let books: Vec<(String, Vec<u8>)> = conn
                .prepare("SELECT book, usfm FROM books")
                .unwrap()
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            for (book, usfm) in books {
                let starts: Vec<(i64, i64)> = conn
                    .prepare("SELECT chapter, span_start FROM toc WHERE book = ?1 AND kind = 'chapter' ORDER BY span_start")
                    .unwrap()
                    .query_map([&book], |r| Ok((r.get(0)?, r.get(1)?)))
                    .unwrap()
                    .map(Result::unwrap)
                    .collect();
                let mut cuts = vec![(0i64, 0i64)];
                cuts.extend(starts);
                for (i, (chapter, start)) in cuts.iter().enumerate() {
                    let end = cuts.get(i + 1).map_or(usfm.len() as i64, |c| c.1);
                    let data = miniz_oxide::deflate::compress_to_vec(
                        &usfm[*start as usize..end as usize],
                        6,
                    );
                    conn.execute(
                        "INSERT INTO chunks VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                        params![name, book, i as i64, chapter, start, end, data],
                    )
                    .unwrap();
                }
            }
            conn.execute("UPDATE books SET usfm = x''", []).unwrap();
        }
        vacuum(&b);
        report("(b) + books.usfm deflated per chapter", &b);

        let library = Library::open(Connection::open(&built).unwrap()).unwrap();
        let bible = library.bible(name).unwrap();
        let chunked = Connection::open(&b).unwrap();
        let plain = Connection::open(&a).unwrap();
        for passage in PASSAGES {
            let render = |bible: &tiffin::Bible<'_>| {
                for piece in bible.passage_str(passage).unwrap().pieces {
                    std::hint::black_box(piece.html(&Show::default()));
                }
            };
            let cold = once(|| {
                let library = Library::open(Connection::open(&built).unwrap()).unwrap();
                render(&library.bible(name).unwrap());
            });
            let warm = median(|| render(&bible));
            let warm_usfm = median(|| {
                std::hint::black_box(bible.passage_str(passage).unwrap());
            });
            let refs = reference::parse(passage).unwrap();
            let inflate = |conn: &Connection| {
                let name = name.to_owned();
                for r in &refs {
                    let chapter = match r.address {
                        reference::Address::Verses { from, .. } => from.chapter,
                        reference::Address::Chapters { from, .. } => from,
                        _ => 0,
                    };
                    let data: Vec<u8> = conn
                        .query_row(
                            "SELECT data FROM chunks WHERE resource = ?3 AND book = ?1 AND chapter = ?2 LIMIT 1",
                            params![r.book.to_string(), chapter, name],
                            |row| row.get(0),
                        )
                        .unwrap();
                    std::hint::black_box(miniz_oxide::inflate::decompress_to_vec(&data).unwrap());
                }
            };
            let inflate_warm = median(|| inflate(&chunked));
            println!(
                "    passage {passage}: usfm+html cold (open + read) {cold:.2?}, warm {warm:.2?} (usfm alone {warm_usfm:.2?}); (b) adds inflating its chapters, warm {inflate_warm:.2?}"
            );
        }

        let fts = |conn: &Connection| {
            let mut statement = conn
                .prepare_cached(
                    "SELECT t.book, t.chapter, t.verse, snippet(verse_text, 0, '[', ']', '…', 12)
                     FROM verse_text JOIN toc AS t ON t.id = verse_text.rowid
                     WHERE verse_text MATCH ?1 ORDER BY rank",
                )
                .unwrap();
            let rows: Vec<String> = statement
                .query_map([QUERY], |r| r.get(3))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            std::hint::black_box(rows);
        };
        let cold = once(|| fts(&Connection::open(&built).unwrap()));
        let built_conn = Connection::open(&built).unwrap();
        let warm = median(|| fts(&built_conn));
        let hits = search(&plain, false).len();
        let a_cold = once(|| {
            std::hint::black_box(search(&Connection::open(&a).unwrap(), false));
        });
        let a_warm = median(|| {
            std::hint::black_box(search(&plain, false));
        });
        let b_cold = once(|| {
            std::hint::black_box(search(&Connection::open(&b).unwrap(), true));
        });
        let b_warm = median(|| {
            std::hint::black_box(search(&chunked, true));
        });
        println!(
            "    search {QUERY} ({hits} hits) with snippets: built (FTS5 snippet) cold {cold:.2?} warm {warm:.2?}; (a) tiffin's snippet from the masked verse cold {a_cold:.2?} warm {a_warm:.2?}; (b) cold {b_cold:.2?} warm {b_warm:.2?}"
        );
        println!(
            "      e.g. {}",
            search(&chunked, true).first().cloned().unwrap_or_default()
        );
    }
}

/// Hits from the contentless index; each verse's text masked from its USFM
/// (substr of the book, or its chapter inflated once) and a window around the word.
fn search(conn: &Connection, chunked: bool) -> Vec<String> {
    let hits: Vec<(String, i64, i64, i64, i64)> = conn
        .prepare_cached(
            "SELECT t.book, t.chapter, t.verse, t.span_start, t.span_end FROM verse_text
             JOIN toc AS t ON t.id = verse_text.rowid WHERE verse_text MATCH ?1 ORDER BY rank",
        )
        .unwrap()
        .query_map([QUERY], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let mut chapters: HashMap<(String, i64), (i64, Vec<u8>)> = HashMap::new();
    hits.into_iter()
        .map(|(book, chapter, verse, start, end)| {
            let usfm = if chunked {
                let (from, bytes) = chapters
                    .entry((book.clone(), chapter))
                    .or_insert_with(|| {
                        let (from, data): (i64, Vec<u8>) = conn
                            .query_row(
                                "SELECT start, data FROM chunks WHERE resource = (SELECT resource FROM books LIMIT 1) AND book = ?1 AND start <= ?2 AND end >= ?3",
                                params![book, start, end],
                                |r| Ok((r.get(0)?, r.get(1)?)),
                            )
                            .unwrap();
                        (from, miniz_oxide::inflate::decompress_to_vec(&data).unwrap())
                    });
                bytes[(start - *from) as usize..(end - *from) as usize].to_vec()
            } else {
                conn.query_row(
                    "SELECT substr(usfm, ?2, ?3) FROM books WHERE book = ?1",
                    params![book, start + 1, end - start],
                    |r| r.get(0),
                )
                .unwrap()
            };
            let usfm = String::from_utf8(usfm).unwrap();
            let tokens = usfm_onion::lex(&usfm);
            let cst = usfm_onion::cst::build(&tokens);
            let text = usfm_onion::mask(usfm.as_bytes(), &tokens, &cst, &Filter::verse_text())
                .text(usfm.as_bytes());
            format!("{book} {chapter}:{verse} {}", snippet(&text, QUERY))
        })
        .collect()
}

fn snippet(text: &str, word: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let lower = word.to_lowercase();
    let at = words
        .iter()
        .position(|w| w.to_lowercase().contains(&lower))
        .unwrap_or(0);
    let from = at.saturating_sub(6);
    let to = (at + 6).min(words.len());
    let mut out: Vec<String> = words[from..to].iter().map(|w| (*w).to_owned()).collect();
    out[at - from] = format!("[{}]", words[at]);
    format!(
        "{}{}{}",
        if from > 0 { "…" } else { "" },
        out.join(" "),
        if to < words.len() { "…" } else { "" }
    )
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
fn report(label: &str, file: &Path) {
    let conn = Connection::open(file).unwrap();
    let rows: Vec<(String, i64)> = conn
        .prepare("SELECT name, sum(pgsize) FROM dbstat GROUP BY name")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let owners: HashMap<String, String> = conn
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
    println!("  {label}: {:.2} MB — {}", mb(total), parts.join(", "));
}
