//! What an aligned Bible's words cost and how well twl quotes find them.
//!
//! ```text
//! cargo run --release -p tiffin-prep --example words_measure -- \
//!     LIB.sqlite ~/en_ult ~/el-x-koine_ugnt ~/hbo_uhb ~/en_twl
//!
//! en_ult: install 5.1s; 18.6 MB, word_text 1.6 MB (9%)
//! words at JHN 3:16  warm 210µs   concordance G2316 (1316)  warm 48ms
//! twl 114916: exact 114201 (99.4%), approximate …; multi-word 8849: agree 8540 (96.5%)
//! ```

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use tiffin::notes::Link;
use tiffin::rusqlite::Connection;
use tiffin::{Container, Library, Word};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some([lib, ult, ugnt, uhb, twl]), tagged) = (args.get(..5), args.get(5)) else {
        eprintln!("words_measure LIB.sqlite ULT UGNT UHB TWL [WA_ULB_TAGGED]");
        std::process::exit(2);
    };
    let _ = std::fs::remove_file(lib);
    let library = Library::open(Connection::open(lib).unwrap()).unwrap();
    for (id, dir) in [("en_ult", ult), ("ugnt", ugnt), ("uhb", uhb)] {
        let container = Container::read(Path::new(dir)).unwrap();
        let start = Instant::now();
        library.install(id, &container, "0").unwrap();
        println!("{id}: install {:.2?}", start.elapsed());
    }
    if let Some(dir) = tagged {
        let start = Instant::now();
        let aligned = tiffin_prep::aligned(&Container::read(Path::new(dir)).unwrap())
            .unwrap()
            .unwrap();
        let converted = start.elapsed();
        let start = Instant::now();
        library
            .install("wa_ulb", &Container::new(aligned.files), "0")
            .unwrap();
        println!(
            "wa_ulb: converted {converted:.2?}, {} of {} English pieces placed ({:.1}%), {} findings; install {:.2?}",
            aligned.placed,
            aligned.pieces,
            100.0 * aligned.placed as f64 / aligned.pieces.max(1) as f64,
            aligned.findings.len(),
            start.elapsed()
        );
    }
    drop(library);
    let conn = Connection::open(lib).unwrap();
    conn.execute_batch("VACUUM").unwrap();
    let mut sizes: BTreeMap<String, i64> = BTreeMap::new();
    let mut stmt = conn
        .prepare("SELECT name, sum(pgsize) FROM dbstat GROUP BY name")
        .unwrap();
    for row in stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
        .unwrap()
    {
        let (name, size) = row.unwrap();
        *sizes.entry(name).or_default() += size;
    }
    drop(stmt);
    drop(conn);
    let total: i64 = sizes.values().sum();
    let words: i64 = sizes
        .iter()
        .filter(|(name, _)| name.starts_with("word_text"))
        .map(|(_, size)| size)
        .sum();
    let mb = |n: i64| n as f64 / 1e6;
    println!(
        "three Bibles: {:.1} MB, word_text {:.2} MB ({:.1}%)",
        mb(total),
        mb(words),
        100.0 * words as f64 / total as f64
    );

    let library = Library::open(Connection::open(lib).unwrap()).unwrap();
    let ult = library.bible("en_ult").unwrap();
    let warm = |f: &mut dyn FnMut() -> usize| -> (usize, Duration) {
        let n = f();
        let mut times: Vec<Duration> = (0..9)
            .map(|_| {
                let start = Instant::now();
                f();
                start.elapsed()
            })
            .collect();
        times.sort();
        (n, times[4])
    };
    let (n, t) = warm(&mut || ult.words_at_str("JHN 3:16").unwrap().len());
    println!("words at JHN 3:16: {n} words, warm {t:.2?}");
    for key in ["G2316", "H0430", "θεός", "b:H7225"] {
        let (n, t) = warm(&mut || ult.concordance(key, 100_000).unwrap().len());
        println!("concordance {key}: {n} words, warm {t:.2?}");
    }

    let parts = tiffin_prep::prepare(&Container::read(Path::new(twl)).unwrap())
        .unwrap()
        .notes;
    let (ugnt, uhb) = (
        library.bible("ugnt").unwrap(),
        library.bible("uhb").unwrap(),
    );
    let mut originals: BTreeMap<(String, u16, u16), Vec<Word>> = BTreeMap::new();
    let (mut quoted, mut exact, mut near, mut multi, mut agree, mut multi_exact) =
        (0, 0, 0, 0, 0, 0);
    let mut missed: BTreeMap<String, usize> = BTreeMap::new();
    let mut examples: Vec<String> = Vec::new();
    let start = Instant::now();
    for link in parts.links.iter().filter(|l| l.quote.is_some()) {
        quoted += 1;
        let code = link.book.to_string();
        let original = originals
            .entry((code.clone(), link.chapter, link.verse))
            .or_insert_with(|| {
                let source = if mise::books::canonical_rank(link.book) < 39 {
                    &uhb
                } else {
                    &ugnt
                };
                source.words_at(&verse(link)).unwrap_or_default()
            });
        let found = ult.link_words(link, Some(original)).unwrap();
        let guessed = ult.link_words(link, None).unwrap();
        let is_multi = link
            .quote
            .as_deref()
            .unwrap()
            .contains([' ', '&', '\u{5be}']);
        if !found.is_empty() {
            exact += 1;
        } else {
            *missed.entry(code.clone()).or_default() += 1;
            if examples.len() < 12 && (code == "PSA" || std::env::var_os("ALL").is_some()) {
                examples.push(format!(
                    "{code} {}:{} {:?} {:?} ult {} orig {}",
                    link.chapter,
                    link.verse,
                    link.quote.as_deref().unwrap_or(""),
                    link.occurrence,
                    ult.words_at(&verse(link)).unwrap().len(),
                    original.len()
                ));
            }
        }
        if !guessed.is_empty() {
            near += 1;
        }
        if is_multi {
            multi += 1;
            if !found.is_empty() {
                multi_exact += 1;
                if guessed.first().map(|m| ids(&m.words)) == found.first().map(|m| ids(&m.words)) {
                    agree += 1;
                }
            }
        }
    }
    let pct = |a: usize, b: usize| 100.0 * a as f64 / b.max(1) as f64;
    println!(
        "twl {quoted} quotes in {:.2?}: exact {exact} ({:.1}%), approximate {near} ({:.1}%)",
        start.elapsed(),
        pct(exact, quoted),
        pct(near, quoted)
    );
    println!(
        "multi-word {multi}: exact found {multi_exact}; approximate agrees with exact on {agree} ({:.1}%)",
        pct(agree, multi_exact)
    );
    if tagged.is_some() {
        let wa = library.bible("wa_ulb").unwrap();
        let (mut nt, mut found, mut exact) = (0, 0, 0);
        for link in parts.links.iter().filter(|l| l.quote.is_some()) {
            if mise::books::canonical_rank(link.book) < 39 {
                continue;
            }
            nt += 1;
            let matches = wa.link_words(link, None).unwrap();
            if !matches.is_empty() {
                found += 1;
            } else if std::env::var_os("WA_MISSES").is_some() && nt % 97 == 0 {
                let at = verse(link);
                let words: Vec<String> = wa
                    .words_at(&at)
                    .unwrap()
                    .iter()
                    .map(|w| w.content.clone())
                    .collect();
                println!(
                    "  miss {} {}:{} {:?} in {:?}",
                    link.book,
                    link.chapter,
                    link.verse,
                    link.quote.as_deref().unwrap_or(""),
                    words.join(" ")
                );
            }
            if matches.iter().all(|m| m.exact) && !matches.is_empty() {
                exact += 1;
            }
        }
        println!(
            "wa_ulb twl NT {nt}: found {found} ({:.1}%), exact by x-ognt-sort {exact} ({:.1}%)",
            pct(found, nt),
            pct(exact, nt)
        );
    }
    let mut missed: Vec<(String, usize)> = missed.into_iter().collect();
    missed.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    println!("not found by book: {:?}", &missed[..missed.len().min(10)]);
    for example in examples {
        println!("  {example}");
    }
}

fn verse(link: &Link) -> reference::Reference {
    let at = reference::Point::verse(link.chapter, link.verse);
    reference::Reference {
        book: link.book,
        address: reference::Address::Verses { from: at, to: at },
    }
}

fn ids(words: &[Word]) -> Vec<(String, u16)> {
    let mut out: Vec<(String, u16)> = words
        .iter()
        .map(|w| (w.content.clone(), w.occurrence))
        .collect();
    out.sort();
    out
}
