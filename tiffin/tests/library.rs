//! A library over BSB books (`testData/exampleCorpora/examples.bsb`, public
//! domain): install, replace, remove, passages, the ladder, and the `v1_` views.

use reference::{Address, BookKey, Point};
use tiffin::{Block, Container, Error, Filter, Found, Library, Show, Value};

const SHA: &str = "c0ffee";

fn bsb(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/../testData/exampleCorpora/examples.bsb/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(&path).expect(&path)
}

fn container(books: &[&str]) -> Container {
    let mut files: Vec<(String, Vec<u8>)> = books
        .iter()
        .map(|name| (name.to_string(), bsb(name)))
        .collect();
    for name in ["metadata.json", "Settings.xml"] {
        files.push((name.into(), bsb(name)));
    }
    Container::new(files)
}

fn library(books: &[&str]) -> Library {
    let library = Library::open(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    library.install("en_bsb", &container(books), SHA).unwrap();
    library
}

const GOSPELS: &[&str] = &["41MATBSB.usfm", "42MRKBSB.usfm", "43LUKBSB.usfm"];

fn rows(library: &Library, sql: &str) -> Vec<Vec<Value>> {
    library.select(sql).unwrap().1
}

fn int(library: &Library, sql: &str) -> i64 {
    match rows(library, sql)[0][0] {
        Value::Int(n) => n,
        ref other => panic!("{other:?}"),
    }
}

fn counts(library: &Library) -> [i64; 4] {
    ["books", "toc", "files", "resources"]
        .map(|table| int(library, &format!("SELECT count(*) FROM {table}")))
}

fn verses(chapter: u16, from: u16, to: u16) -> Address {
    Address::Verses {
        from: Point::verse(chapter, from),
        to: Point::verse(chapter, to),
    }
}

fn key(code: &[u8; 3]) -> BookKey {
    BookKey::new(*code)
}

#[test]
fn reinstalling_the_same_resource_changes_nothing() {
    let library = library(GOSPELS);
    let before = counts(&library);
    let verse_rows = int(&library, "SELECT count(*) FROM v2_verses");
    library.install("en_bsb", &container(GOSPELS), SHA).unwrap();
    assert_eq!(counts(&library), before);
    assert_eq!(int(&library, "SELECT count(*) FROM v2_verses"), verse_rows);
    assert_eq!(before[0], 3);
    assert_eq!(before[3], 1);
}

#[test]
fn reinstalling_without_a_book_deletes_it() {
    let library = library(GOSPELS);
    library
        .install("en_bsb", &container(&["41MATBSB.usfm"]), SHA)
        .unwrap();
    let bible = library.bible("en_bsb").unwrap();
    let found: Vec<Found> = bible
        .passage_str("MAT 1:1; MRK 1:1")
        .unwrap()
        .pieces
        .into_iter()
        .map(|piece| piece.found)
        .collect();
    assert_eq!(found, [Found::Whole, Found::NoBook { book: key(b"MRK") }]);
    assert_eq!(
        int(&library, "SELECT count(*) FROM toc WHERE book = 'MRK'"),
        0
    );
}

#[test]
fn one_book_is_replaced_and_the_others_are_untouched() {
    let library = library(GOSPELS);
    let mark = int(&library, "SELECT count(*) FROM toc WHERE book = 'MRK'");
    let edited = String::from_utf8(bsb("41MATBSB.usfm")).unwrap().replace(
        "Then Jesus was led by the Spirit",
        "Then Jesus was led out by the Spirit",
    );
    assert_eq!(
        library
            .install_book("en_bsb", "41MATBSB.usfm", edited.as_bytes())
            .unwrap(),
        key(b"MAT")
    );
    let text = rows(
        &library,
        "SELECT text FROM tiffin_verses WHERE book = 'MAT' AND chapter = 4 AND verse = 1",
    );
    assert_eq!(
        text,
        [[Value::Text(
            "Then Jesus was led out by the Spirit into the wilderness to be tempted by the devil."
                .into()
        )]]
    );
    assert_eq!(
        int(&library, "SELECT count(*) FROM toc WHERE book = 'MRK'"),
        mark
    );
    assert_eq!(int(&library, "SELECT count(*) FROM books"), 3);
}

#[test]
fn removing_deletes_every_row_of_the_resource() {
    let library = library(GOSPELS);
    assert!(library.remove("en_bsb").unwrap());
    assert_eq!(counts(&library), [0, 0, 0, 0]);
    assert_eq!(int(&library, "SELECT count(*) FROM v2_verses"), 0);
    assert_eq!(int(&library, "SELECT count(*) FROM chunks"), 0);
    assert_eq!(
        int(
            &library,
            "SELECT count(*) FROM verse_text WHERE verse_text MATCH 'Jesus'"
        ),
        0
    );
    assert!(matches!(library.bible("en_bsb"), Err(Error::NoResource(_))));
    assert!(!library.remove("en_bsb").unwrap());
}

#[test]
fn a_harmony_is_one_whole_piece_per_reference_from_each_book_file() {
    let library = library(GOSPELS);
    let harmony = library
        .bible("en_bsb")
        .unwrap()
        .passage_str("MAT 4:1-11; MRK 1:12-13; LUK 4:1-13")
        .unwrap();
    let pieces: Vec<(Found, &str)> = harmony
        .pieces
        .iter()
        .map(|piece| (piece.found.clone(), piece.span().unwrap().path.as_str()))
        .collect();
    assert_eq!(
        pieces,
        [
            (Found::Whole, "41MATBSB.usfm"),
            (Found::Whole, "42MRKBSB.usfm"),
            (Found::Whole, "43LUKBSB.usfm"),
        ]
    );
}

#[test]
fn found_says_what_the_text_lacks_as_data() {
    let library = library(GOSPELS);
    let bible = library.bible("en_bsb").unwrap();
    let cases = [
        ("MAT 4:1-11", Found::Whole),
        (
            "MAT 4:20-30",
            Found::Partial {
                missing: vec![verses(4, 26, 30)],
            },
        ),
        (
            "MAT 28-29",
            Found::Partial {
                missing: vec![Address::Chapters { from: 29, to: 29 }],
            },
        ),
        (
            "MAT 28:20-29:2",
            Found::Partial {
                missing: vec![Address::Chapters { from: 29, to: 29 }],
            },
        ),
        ("MRK 99:1", Found::NoChapter { chapter: 99 }),
        ("MRK 99", Found::NoChapter { chapter: 99 }),
        ("TOB 1:1", Found::NoBook { book: key(b"TOB") }),
    ];
    for (asked, want) in cases {
        let piece = bible.passage_str(asked).unwrap().pieces.remove(0);
        assert_eq!(piece.found, want, "{asked}");
        let found_some = !matches!(want, Found::NoBook { .. } | Found::NoChapter { .. });
        assert_eq!(piece.span().is_some(), found_some, "{asked}");
    }
    assert!(matches!(
        bible.passage_str("Mt 4"),
        Err(Error::Reference(_))
    ));
}

#[test]
fn a_span_is_the_original_files_bytes() {
    let library = library(GOSPELS);
    let harmony = library
        .bible("en_bsb")
        .unwrap()
        .passage_str("MAT 4:1-11; MRK 1:12-13; LUK 4:1-13; MAT 1")
        .unwrap();
    for piece in &harmony.pieces {
        let span = piece.span().unwrap();
        let original = bsb(&span.path);
        let bytes = &original[span.bytes.start as usize..span.bytes.end as usize];
        assert!(piece.usfm().as_bytes().ends_with(bytes));
        assert_eq!(span.sha256, SHA);
    }
    let matthew_4 = harmony.pieces[0].span().unwrap();
    let source = String::from_utf8(bsb("41MATBSB.usfm")).unwrap();
    assert!(source[matthew_4.bytes.start as usize..].starts_with("\\s1 The Temptation of Jesus"));
    assert!(source[matthew_4.bytes.end as usize..].starts_with("\\s1 Jesus Begins His Ministry"));
}

#[test]
fn a_verse_inside_a_poetry_line_reopens_it() {
    let library = library(&["19PSABSB.usfm"]);
    let piece = library
        .bible("en_bsb")
        .unwrap()
        .passage_str("PSA 80:2")
        .unwrap()
        .pieces
        .remove(0);
    assert_eq!(
        piece.usfm(),
        "\\id PSA\n\\c 80\n\\q2\n\\v 2 before Ephraim, Benjamin, and Manasseh.\n\\q1 Rally Your mighty power\n\\q2 and come to save us.\n"
    );
    let blocks = piece.blocks(&Show::default());
    assert!(
        matches!(&blocks.blocks[0], Block::Para { style, continued: true, .. } if style == "q2")
    );
}

#[test]
fn text_is_the_mask_without_verse_numbers_notes_or_headings() {
    let library = library(GOSPELS);
    let bible = library.bible("en_bsb").unwrap();
    let piece = bible.passage_str("MRK 1:12-13").unwrap().pieces.remove(0);
    assert_eq!(
        piece
            .text(&Filter::verse_text())
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" "),
        "At once the Spirit drove Jesus into the wilderness, and He was there for forty days, \
         being tempted by Satan. He was with the wild animals, and the angels ministered to Him."
    );
    let noted = bible.passage_str("MAT 1:25").unwrap().pieces.remove(0);
    assert!(noted.usfm().contains("\\f + "));
    assert!(!noted.text(&Filter::verse_text()).contains("Literally"));
}

#[test]
fn every_rung_renders() {
    let library = library(GOSPELS);
    let bible = library.bible("en_bsb").unwrap();
    let piece = bible.passage_str("MAT 1:25").unwrap().pieces.remove(0);
    let html = piece.html(&Show::default());
    assert!(html.contains("data-sid=\"MAT 1:25\""));
    assert!(html.contains("data-note-kind=\"footnote\""));
    let bare = piece.html(&Show {
        notes: false,
        verses: false,
        ..Show::default()
    });
    assert!(!bare.contains("data-note-kind") && !bare.contains("data-sid=\"MAT 1:25\""));
    assert!(bare.contains("until she gave birth to a Son"));
    let headed = bible.passage_str("LUK 4:1").unwrap().pieces.remove(0);
    assert!(
        headed
            .html(&Show::default())
            .contains("The Temptation of Jesus")
    );
    assert!(
        !headed
            .html(&Show {
                headings: false,
                ..Show::default()
            })
            .contains("The Temptation of Jesus")
    );
    assert!(!piece.blocks(&Show::default()).blocks.is_empty());
    assert!(piece.usj().contains("\"type\":\"USJ\""));
}

#[test]
fn verses_are_searchable_through_v2_verse_search() {
    let library = library(&["19PSABSB.usfm", "59HEBBSB.usfm"]);
    let hits = rows(
        &library,
        "SELECT book, chapter, verse FROM v2_verse_search WHERE search MATCH 'Melchizedek' ORDER BY book, chapter, verse",
    );
    let hits: Vec<String> = hits
        .iter()
        .map(|row| match row.as_slice() {
            [Value::Text(book), Value::Int(chapter), Value::Int(verse)] => {
                format!("{book} {chapter}:{verse}")
            }
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        hits,
        [
            "HEB 5:6",
            "HEB 5:10",
            "HEB 6:20",
            "HEB 7:1",
            "HEB 7:4",
            "HEB 7:6",
            "HEB 7:8",
            "HEB 7:10",
            "HEB 7:11",
            "HEB 7:15",
            "HEB 7:17",
            "PSA 110:4"
        ]
    );
}

#[test]
fn a_verse_search_is_best_first_with_its_words_around_the_hit() {
    let library = library(&["19PSABSB.usfm", "59HEBBSB.usfm"]);
    let bible = library.bible("en_bsb").unwrap();
    let hits = bible.search("\"order of melchizedek\"", 20).unwrap();
    assert_eq!(hits.len(), 6);
    let psalm = hits
        .iter()
        .find(|hit| hit.book == key(b"PSA"))
        .expect("PSA 110:4");
    assert_eq!((psalm.chapter, psalm.verse), (110, 4));
    assert!(psalm.usfm.starts_with("\\v 4"), "{}", psalm.usfm);
    assert!(
        psalm
            .snippet("\"order of melchizedek\"")
            .contains("[order of Melchizedek]"),
        "{}",
        psalm.snippet("\"order of melchizedek\"")
    );
    assert_eq!(
        rows(
            &library,
            "SELECT text FROM tiffin_verses WHERE book = 'PSA' AND chapter = 110 AND verse = 4"
        ),
        [[Value::Text(psalm.text.clone())]]
    );
}

#[test]
fn bare_sqlite_reads_every_plain_view_and_only_the_tiffin_views_need_tiffin() {
    let path = std::env::temp_dir().join(format!("tiffin-bare-{}.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&path);
    {
        let library = Library::open(rusqlite::Connection::open(&path).unwrap()).unwrap();
        library
            .install("en_bsb", &container(&["57TITBSB.usfm"]), SHA)
            .unwrap();
    }
    let bare = rusqlite::Connection::open(&path).unwrap();
    let count = |sql: &str| bare.query_row(sql, [], |row| row.get::<_, i64>(0));
    let plain: Vec<String> = bare
        .prepare("SELECT name FROM sqlite_master WHERE type = 'view' AND name NOT LIKE 'tiffin_%'")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(plain.len() >= 10, "{plain:?}");
    for view in &plain {
        count(&format!("SELECT count(*) FROM {view}")).unwrap();
    }
    assert!(count("SELECT count(*) FROM v2_verse_search WHERE search MATCH 'grace'").unwrap() > 0);
    let readme: String = bare
        .query_row("SELECT value FROM tiffin WHERE key = 'readme'", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert!(
        readme.contains("use the tiffin CLI, not sqlite3"),
        "{readme}"
    );
    let error = count("SELECT count(*) FROM tiffin_verses").unwrap_err();
    assert!(error.to_string().contains("no such function"), "{error}");
    bare.execute(
        "UPDATE tiffin SET value = 'an older readme' WHERE key = 'readme'",
        [],
    )
    .unwrap();
    drop(bare);
    drop(Library::open(rusqlite::Connection::open(&path).unwrap()).unwrap());
    let refreshed: String = rusqlite::Connection::open(&path)
        .unwrap()
        .query_row("SELECT readme FROM readme", [], |row| row.get(0))
        .unwrap();
    assert_eq!(refreshed, readme);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn the_views_keep_their_columns() {
    let library = library(&["57TITBSB.usfm"]);
    let columns = |view: &str| library.select(&format!("SELECT * FROM {view}")).unwrap().0;
    assert_eq!(
        columns("v1_resources"),
        [
            "id",
            "kind",
            "parts",
            "title",
            "language",
            "direction",
            "versification",
            "copyright",
            "sha256",
            "notes_sha256"
        ]
    );
    assert_eq!(
        columns("v2_verses"),
        [
            "resource",
            "book",
            "chapter",
            "verse",
            "verse_end",
            "span_start",
            "span_end"
        ]
    );
    assert_eq!(
        columns("v2_verse_search"),
        [
            "resource",
            "book",
            "chapter",
            "verse",
            "verse_end",
            "search",
            "rank"
        ]
    );
    assert_eq!(
        columns("tiffin_verses"),
        [
            "resource",
            "book",
            "chapter",
            "verse",
            "verse_end",
            "usfm",
            "text"
        ]
    );
    assert_eq!(columns("v1_files"), ["resource", "path", "bytes"]);
    assert_eq!(
        rows(&library, "SELECT value FROM tiffin WHERE key = 'schema'"),
        [[Value::Text("3".into())]]
    );
    assert_eq!(
        rows(&library, "SELECT parts FROM v1_resources"),
        [[Value::Text("bible".into())]]
    );
    assert!(library.select("DELETE FROM resources").is_err());
}

#[test]
fn the_resource_row_is_read_from_its_manifest_and_settings() {
    let library = library(&["57TITBSB.usfm", "21ECCBSB.usfm"]);
    let resource = library.bible("en_bsb").unwrap().resource().clone();
    assert_eq!(resource.title.as_deref(), Some("Berean Standard Bible"));
    assert_eq!(resource.language.as_deref(), Some("en"));
    assert_eq!(resource.versification.as_deref(), Some("eng"));
    assert!(
        resource
            .copyright
            .unwrap()
            .contains("dedicated to the public domain")
    );
    assert_eq!(
        rows(&library, "SELECT path FROM v1_files ORDER BY path"),
        [
            [Value::Text("Settings.xml".into())],
            [Value::Text("metadata.json".into())]
        ]
    );
    let books = rows(&library, "SELECT book, path FROM books ORDER BY book");
    assert_eq!(
        books,
        [
            [
                Value::Text("ECC".into()),
                Value::Text("21ECCBSB.usfm".into())
            ],
            [
                Value::Text("TIT".into()),
                Value::Text("57TITBSB.usfm".into())
            ],
        ]
    );
}

fn zip(entries: &[(&str, &[u8], bool)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, bytes, deflate) in entries {
        let data = if *deflate {
            miniz_oxide::deflate::compress_to_vec(bytes, 6)
        } else {
            bytes.to_vec()
        };
        let method: u16 = if *deflate { 8 } else { 0 };
        let local = out.len() as u32;
        let fixed = |sig: &[u8]| {
            let mut head = sig.to_vec();
            head.extend([20, 0, 0, 0]);
            head.extend(method.to_le_bytes());
            head.extend([0; 8]);
            head.extend((data.len() as u32).to_le_bytes());
            head.extend((bytes.len() as u32).to_le_bytes());
            head.extend((name.len() as u16).to_le_bytes());
            head.extend([0, 0]);
            head
        };
        out.extend(fixed(b"PK\x03\x04"));
        out.extend(name.as_bytes());
        out.extend(&data);
        central.extend(b"PK\x01\x02");
        central.extend([20, 0]);
        central.extend(fixed(b""));
        central.extend([0; 10]);
        central.extend(local.to_le_bytes());
        central.extend(name.as_bytes());
    }
    let at = out.len() as u32;
    out.extend(&central);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend((entries.len() as u16).to_le_bytes());
    out.extend((entries.len() as u16).to_le_bytes());
    out.extend((central.len() as u32).to_le_bytes());
    out.extend(at.to_le_bytes());
    out.extend([0, 0]);
    out
}

#[test]
fn a_zip_is_read_without_its_top_folder() {
    let titus = bsb("57TITBSB.usfm");
    let bytes = zip(&[
        ("asv/57-TIT.usfm", &titus, true),
        ("asv/copr.htm", b"<p>Public domain</p>", false),
        ("asv/", b"", false),
        ("__MACOSX/asv/._copr.htm", b"x", false),
    ]);
    let container = Container::zip(&bytes).unwrap();
    let names: Vec<&str> = container
        .files
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(names, ["57-TIT.usfm", "copr.htm"]);
    assert_eq!(container.files[0].1, titus);
}

#[test]
fn a_zip_installs_only_with_the_sha256_its_listing_gave() {
    let bytes = zip(&[("asv/57-TIT.usfm", &bsb("57TITBSB.usfm"), true)]);
    let good = tiffin::sha256(&bytes);
    let library = Library::open(rusqlite::Connection::open_in_memory().unwrap()).unwrap();

    let wrong = "0".repeat(64);
    assert_eq!(
        library.install_zip("en_bsb", &bytes, &wrong),
        Err(Error::Sha256 {
            expected: wrong,
            found: good.clone()
        })
    );
    assert!(library.resources().unwrap().is_empty());

    library
        .install_zip("en_bsb", &bytes, &good.to_ascii_uppercase())
        .unwrap();
    assert_eq!(library.resources().unwrap()[0].sha256, good);
}

#[test]
fn a_folder_hashes_as_path_nul_length_bytes() {
    let files = Container::new(vec![("a.usfm".into(), b"x".to_vec())]);
    let mut expected = b"a.usfm\0".to_vec();
    expected.extend(1u64.to_le_bytes());
    expected.push(b'x');
    assert_eq!(files.sha256(), tiffin::sha256(&expected));
}

#[test]
fn a_text_preset_reads_the_same_in_rust_and_sql() {
    let library = library(&["41MATBSB.usfm"]);
    let usfm = library
        .bible("en_bsb")
        .unwrap()
        .passage_str("MAT 1:3")
        .unwrap()
        .pieces[0]
        .usfm()
        .to_owned();
    let reader = tiffin::text(&usfm, &tiffin::Preset::Reader.filter());
    assert_eq!(
        reader,
        "Judah was the father of Perez and Zerah by Tamar, Perez the father of Hezron, and Hezron the father of Ram."
    );
    let with_notes = tiffin::text(&usfm, &tiffin::Preset::Reader.with(Some(true), None));
    assert!(
        with_notes.starts_with(&reader) && with_notes.contains("Greek Aram"),
        "{with_notes}"
    );
    assert_eq!(
        tiffin::text(&usfm, &tiffin::Preset::All.with(Some(false), None)),
        reader
    );
    let skeleton = tiffin::text(&usfm, &tiffin::Preset::Structure.filter());
    assert!(
        skeleton.contains("\\v 3") && !skeleton.contains("Judah"),
        "{skeleton}"
    );
    let sql = rows(
        &library,
        "SELECT tiffin_text(usfm, 'reader'), text, tiffin_text(usfm) FROM tiffin_verses
         WHERE book = 'MAT' AND chapter = 1 AND verse = 3",
    );
    assert_eq!(sql[0][0], Value::Text(reader.clone()));
    assert_eq!(sql[0][1], Value::Text(reader));
    assert!(matches!(&sql[0][2], Value::Text(all) if all.contains("Greek Aram")));
    assert!(library.select("SELECT tiffin_text('x', 'bogus')").is_err());
    assert_eq!("structure".parse(), Ok(tiffin::Preset::Structure));
}

#[test]
fn a_new_library_vacuums_incrementally_and_a_remove_gives_its_pages_back() {
    let path = std::env::temp_dir().join(format!("tiffin-vacuum-{}.sqlite", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let library = Library::open(rusqlite::Connection::open(&path).unwrap()).unwrap();
    let pragma = |name: &str| int(&library, &format!("SELECT * FROM pragma_{name}"));
    let empty = pragma("page_count");
    library.install("en_bsb", &container(GOSPELS), SHA).unwrap();
    assert_eq!(pragma("auto_vacuum"), 2);
    let full = pragma("page_count");
    library
        .install("en_bsb", &container(&["57TITBSB.usfm"]), SHA)
        .unwrap();
    assert_eq!(pragma("freelist_count"), 0);
    assert!(
        pragma("page_count") - empty < (full - empty) / 4,
        "{empty} + {} → {empty} + {}",
        full - empty,
        pragma("page_count") - empty
    );
    library.remove("en_bsb").unwrap();
    assert_eq!(pragma("freelist_count"), 0);
    drop(library);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn a_handle_reads_what_a_later_install_wrote() {
    let library = library(GOSPELS);
    let bible = library.bible("en_bsb").unwrap();
    let before = bible.passage_str("MAT 4:1").unwrap().pieces[0]
        .usfm()
        .to_owned();
    assert!(before.contains("led by the Spirit"), "{before}");
    let edited = String::from_utf8(bsb("41MATBSB.usfm")).unwrap().replace(
        "Then Jesus was led by the Spirit",
        "Then Jesus was led out by the Spirit",
    );
    library
        .install_book("en_bsb", "41MATBSB.usfm", edited.as_bytes())
        .unwrap();
    let after = bible.passage_str("MAT 4:1").unwrap().pieces[0]
        .usfm()
        .to_owned();
    assert!(after.contains("led out by the Spirit"), "{after}");
}

#[test]
fn zip_refuses_inflation_beyond_declared_size() {
    for deflated in [true, false] {
        let mut bytes = zip(&[("file", &[42; 1024], deflated)]);
        let at = bytes.windows(4).position(|b| b == b"PK\x01\x02").unwrap() + 24;
        bytes[at..at + 4].copy_from_slice(&8u32.to_le_bytes());
        assert!(matches!(Container::zip(&bytes), Err(Error::TooLarge(_))));
    }
}

#[test]
fn zip_checks_claims_before_inflating() {
    let mut bytes = zip(&[("first", b"x", true), ("second", b"y", true)]);
    bytes[0] = 0; // A later oversized claim is rejected before the first local header.
    let last = bytes.windows(4).rposition(|b| b == b"PK\x01\x02").unwrap();
    bytes[last + 24..last + 28].copy_from_slice(&(65u32 << 20).to_le_bytes());
    assert!(matches!(Container::zip(&bytes), Err(Error::TooLarge(_))));
}

#[test]
fn zip_custom_limits_are_inclusive_and_cover_every_entry() {
    let bytes = zip(&[
        ("a", b"abc", true),
        ("b", b"de", false),
        ("empty", b"", true),
    ]);
    let limits = tiffin::Limits {
        per_entry: 3,
        total: 5,
        entries: 3,
        input: bytes.len(),
        names: 7,
    };
    assert_eq!(
        Container::zip_within(&bytes, limits).unwrap().files.len(),
        3
    );
    for l in [
        tiffin::Limits {
            per_entry: 2,
            ..limits
        },
        tiffin::Limits { total: 4, ..limits },
        tiffin::Limits {
            input: bytes.len() - 1,
            ..limits
        },
        tiffin::Limits { names: 6, ..limits },
        tiffin::Limits {
            entries: 2,
            ..limits
        },
    ] {
        assert!(matches!(
            Container::zip_within(&bytes, l),
            Err(Error::TooLarge(_))
        ));
    }
}
#[test]
fn book_views_have_canonical_paths_and_whole_text() {
    let lib = library(&["57TITBSB.usfm"]);
    let data = lib
        .select("SELECT book,path,canonical_path,sort FROM v1_books WHERE resource='en_bsb'")
        .unwrap()
        .1;
    assert_eq!(
        data,
        vec![vec![
            "TIT".into(),
            "57TITBSB.usfm".into(),
            "57-TIT.usfm".into(),
            (mise::books::canonical_rank(BookKey::new(*b"TIT")) as i64).into()
        ]]
    );
    assert_eq!(
        rows(&lib, "SELECT usfm FROM tiffin_books"),
        vec![vec![Value::Text(
            String::from_utf8(bsb("57TITBSB.usfm")).unwrap()
        )]]
    );
}

#[test]
fn books_round_trip_in_canon_order_and_upgrade_in_place() {
    let path = std::env::temp_dir().join(format!("tiffin-book-{}.sqlite", std::process::id()));
    let tit = BookKey::new(*b"TIT");
    let old = Library::open(rusqlite::Connection::open(&path).unwrap()).unwrap();
    old.install("b", &container(&["57TITBSB.usfm", "41MATBSB.usfm"]), SHA)
        .unwrap();
    drop(old);
    let bare = rusqlite::Connection::open(&path).unwrap();
    let name: String = bare
        .query_row(
            "SELECT canonical_path FROM v1_books WHERE book='TIT'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(name, "57-TIT.usfm");
    assert!(bare.prepare("SELECT usfm FROM tiffin_books").is_err());
    bare.execute_batch("DROP VIEW tiffin_books; DROP VIEW v1_books; DROP TABLE book_names;")
        .unwrap();
    let lib = Library::open(bare).unwrap();
    let bible = lib.bible("b").unwrap();
    let books = bible.books().unwrap();
    assert_eq!(books.len(), 2);
    assert_eq!(books[0].book, BookKey::new(*b"MAT"));
    assert_eq!(books[1].book, tit);
    assert_eq!(books[1].path, "57TITBSB.usfm");
    assert_eq!(books[1].canonical_path, "57-TIT.usfm");
    assert_eq!(books[1].usfm.as_bytes(), bsb("57TITBSB.usfm"));
    assert_eq!(bible.book_usfm(tit).unwrap().as_ref(), Some(&books[1].usfm));
    assert_eq!(bible.book_usfm(BookKey::new(*b"GEN")).unwrap(), None);
    drop(lib);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn failed_reinstall_rolls_back_and_removal_is_exact() {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    conn.execute_batch(include_str!("../schema.sql")).unwrap();
    conn.execute_batch(
        "CREATE TRIGGER fail_insert BEFORE INSERT ON chunks WHEN NEW.book='GEN'
        BEGIN SELECT RAISE(ABORT, 'stop after deleting the old book'); END;",
    )
    .unwrap();
    let lib = Library::open(conn).unwrap();
    let original = container(&["57TITBSB.usfm"]);
    lib.install("ESV", &original, "old").unwrap();
    let next = Container::new(vec![(
        "gen.usfm".into(),
        b"\\id GEN\n\\c 1\n\\p \\v 1 New.".to_vec(),
    )]);
    assert!(
        matches!(lib.install("ESV",&next,"new"),Err(Error::Sql(msg)) if msg.contains("stop after deleting"))
    );
    assert!(!lib.remove("esv").unwrap());
    lib.install("esv", &original, "other").unwrap();
    assert!(lib.remove("esv").unwrap());
    assert_eq!(lib.resources().unwrap().len(), 1);
    let bible = lib.bible("ESV").unwrap();
    assert_eq!(bible.resource().sha256, "old");
    assert_eq!(
        bible.books().unwrap()[0].usfm.as_bytes(),
        bsb("57TITBSB.usfm")
    );
    assert!(!bible.search("grace", 1).unwrap().is_empty());
}

#[test]
fn menu_status_preserves_order_and_matches_exact_ids_and_hex_digests() {
    use tiffin::{Menu, State};
    let menu = Menu::parse(
        r#"{"schema":1,"resources":[
        {"id":"EN_BSB","kind":"bible","licence":"open","url":"a","sha256":"c0ffee"},
        {"id":"en_bsb","kind":"bible","licence":"open","url":"b","sha256":"C0FFEE",
         "versification":"eng","direction":"rtl","language":"ar",
         "language_name":"Arabic","language_autonym":"العربية"}
    ]}"#
        .as_bytes(),
    )
    .unwrap();
    let old = &menu.resources[0];
    assert_eq!(
        (
            &old.versification,
            &old.direction,
            &old.language_name,
            &old.language_autonym
        ),
        (&None, &None, &None, &None)
    );
    let new = &menu.resources[1];
    assert_eq!(new.versification.as_deref(), Some("eng"));
    assert_eq!(new.direction.as_deref(), Some("rtl"));
    assert_eq!(new.language_name.as_deref(), Some("Arabic"));
    assert_eq!(new.language_autonym.as_deref(), Some("العربية"));
    let lib = library(&["57TITBSB.usfm"]);
    assert_eq!(
        lib.status(&menu).unwrap(),
        [(old, State::New), (new, State::Current)]
    );
    lib.install("en_bsb", &container(&["57TITBSB.usfm"]), "abcd")
        .unwrap();
    assert_eq!(lib.status(&menu).unwrap()[1], (new, State::Update));
    assert!(Menu::parse(br#"{"schema":2,"resources":[]}"#).is_err());
    assert!(Menu::parse(b"bad json").is_err());
}

fn edited_books(test: &str, sql: &str) -> (std::path::PathBuf, rusqlite::Connection) {
    let path = std::env::temp_dir().join(format!("tiffin-{test}-{}.sqlite", std::process::id()));
    let lib = Library::open(rusqlite::Connection::open(&path).unwrap()).unwrap();
    lib.install("b", &container(&["41MATBSB.usfm", "57TITBSB.usfm"]), SHA)
        .unwrap();
    drop(lib);
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch(sql).unwrap();
    (path, db)
}

#[test]
fn missing_name_has_fallback_and_reopens_with_canonical_name() {
    let (path, db) = edited_books("names", "DELETE FROM book_names WHERE book='TIT'");
    let name = db
        .query_row(
            "SELECT canonical_path,sort FROM v1_books WHERE book='TIT'",
            [],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
        )
        .ok();
    let lib = Library::open(db).unwrap();
    let books = lib.bible("b").unwrap().books().unwrap();
    assert_eq!(books.len(), 2);
    assert_eq!(books[1].canonical_path, "57-TIT.usfm");
    assert_eq!(name, Some(("TIT.usfm".to_string(), 999)));
    drop(lib);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn missing_chunks_leave_other_books_readable() {
    let (path, db) = edited_books("chunks", "DELETE FROM chunks WHERE book='TIT'");
    let lib = Library::open(db).unwrap();
    let bible = lib.bible("b").unwrap();
    assert_eq!(bible.book_usfm(BookKey::new(*b"TIT")).unwrap(), None);
    let books = bible.books().unwrap();
    assert_eq!(books.len(), 1);
    assert_eq!(books[0].book, BookKey::new(*b"MAT"));
    drop(lib);
    std::fs::remove_file(path).unwrap();
}
