//! Converts whole notes resources, installs each into its own SQLite file,
//! and reports what came out.
//!
//! ```text
//! cargo run --release -p tiffin-prep --example notes_corpus -- ~/corpora/en_tn ~/corpora/"Tyndale Open Study Notes"
//!
//! en_tn: 66 books, 1 234 567 source bytes → 1 111 111 USFM bytes (0.90), read 0.8 s, lint+check 0.3 s
//!   items 31 000; lint 0; check 0; lint off: verse-gap 12 000 …
//!   findings: unresolved-link 12, html 3 …
//!   install 1.2 s into /tmp/tiffin-notes-en_tn.sqlite: 25 000 000 bytes; articles 0, article refs 0
//! ```

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use tiffin::Container;
use tiffin::notes;

fn main() {
    for arg in std::env::args().skip(1) {
        let path = Path::new(&arg);
        let container = Container::read(path).expect("read the container");
        let started = Instant::now();
        let read = tiffin_prep::prepare(&container).expect("a notes resource");
        let reading = started.elapsed();
        let started = Instant::now();
        let mut lint: BTreeMap<String, usize> = BTreeMap::new();
        let mut off: BTreeMap<String, usize> = BTreeMap::new();
        let mut checks = Vec::new();
        let mut items = 0;
        let mut usfm_bytes = 0;
        for book in &read.notes.books {
            usfm_bytes += book.usfm.len();
            for o in notes::lint(&book.usfm).observations {
                *lint.entry(o.code.row().name.to_owned()).or_default() += 1;
            }
            let all = usfm_onion::wire::parse_with(
                &book.usfm,
                usfm_onion::wire::ParseOptions {
                    diagnostics: true,
                    ..Default::default()
                },
                notes::vocabulary(),
            );
            for o in all.lint.unwrap_or_default().observations {
                if notes::LINT_OFF.contains(&o.code) {
                    *off.entry(o.code.row().name.to_owned()).or_default() += 1;
                }
            }
            for problem in notes::check::check(&book.usfm) {
                checks.push(format!("{} {}", book.book, problem.what));
            }
            items += notes::items(&book.usfm).len();
            if std::env::var_os("NOTES_DUMP").is_some() {
                let dir = std::env::temp_dir().join("tiffin-notes");
                std::fs::create_dir_all(&dir).unwrap();
                let name = path
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .replace(' ', "_");
                std::fs::write(dir.join(format!("{name}-{}.usfm", book.book)), &book.usfm).unwrap();
            }
        }
        let checking = started.elapsed();
        let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
        for f in &read.findings {
            *kinds.entry(f.kind).or_default() += 1;
        }
        println!(
            "{}: {} books, {} source bytes → {} USFM bytes ({:.3}), read {:.2?}, lint+check+items {:.2?}",
            path.display(),
            read.notes.books.len(),
            read.source_bytes,
            usfm_bytes,
            usfm_bytes as f64 / read.source_bytes as f64,
            reading,
            checking
        );
        println!(
            "  items {items}; lint {lint:?}; check {}; lint off: {off:?}",
            checks.len()
        );
        for c in checks.iter().take(10) {
            println!("    check: {c}");
        }
        println!(
            "  citations {} ; bare references {}",
            read.citations, read.bare_references
        );
        println!("  findings: {kinds:?}");
        println!(
            "  articles {}, refs {}, further {}; link ranges {}; items with fields {}",
            read.notes.articles.len(),
            read.notes
                .articles
                .iter()
                .map(|a| a.refs.len())
                .sum::<usize>(),
            read.notes
                .articles
                .iter()
                .map(|a| a.further.len())
                .sum::<usize>(),
            read.link_ranges,
            read.notes
                .books
                .iter()
                .map(|b| b.fields.iter().filter(|f| f.is_some()).count())
                .sum::<usize>()
        );
        let name = path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .replace(' ', "_");
        let file = std::env::temp_dir().join(format!("tiffin-notes-{name}.sqlite"));
        let _ = std::fs::remove_file(&file);
        let started = Instant::now();
        assert_eq!(tiffin::notes::problems(&read.notes), vec![]);
        let checking = started.elapsed();
        let started = Instant::now();
        let library =
            tiffin::Library::open(tiffin::rusqlite::Connection::open(&file).unwrap()).unwrap();
        let installed = library
            .install_notes(&name, &read.notes, &container.sha256())
            .expect("install");
        let installing = started.elapsed();
        drop(library);
        println!(
            "  install {installing:.2?} (its check alone {checking:.2?}) into {}: {} bytes; {} books, {} items, {} articles",
            file.display(),
            std::fs::metadata(&file).unwrap().len(),
            installed.books.len(),
            installed.items,
            installed.articles
        );
        if std::env::var_os("NOTES_FINDINGS").is_some() {
            for f in &read.findings {
                println!("    {}\t{}\t{}", f.kind, f.path, f.detail);
            }
        }
    }
}
