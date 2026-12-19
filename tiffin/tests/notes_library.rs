//! Notes and articles in a library: install refuses what fails the check,
//! replaces on reinstall, and reads back by place, contents, search and article.
//! The parts are written by hand here; tiffin-prep's tests install real ones.

use reference::{Address, BookKey, Point, Reference};
use tiffin::notes::{Article, Book, Parts, Scope};
use tiffin::{Container, Entry, Error, Library, RefKind, Value};

const GEN: &str = "\\id GEN Notes\n\\usfm 3.1\n\\h Genesis\n\\imt1 Introduction to Genesis\n\\ip Beginnings.\n\
\\c 1\n\\s1 Genesis 1 notes\n\\p The creation.\n\
\\p \\v 1\n\\zitem-s |x-id=\"a1\" x-to=\"2:3\"\\*\n\\p The whole week. See \\jmp Creation|href=\"article:TheCreation\"\\jmp*.\n\\zitem-e\\*\n\
\\zitem-s |x-id=\"a2\" x-quote=\"בְּרֵאשִׁית\" x-occurrence=\"1\" x-support=\"rc://*/ta/man/translate/figs-abstractnouns\"\\*\n\\zh In the beginning\n\\p A \\bd beginning\\bd*.\n\\zitem-e\\*\n\
\\p \\v 3\n\\zitem-s |x-id=\"a3\" x-to=\"5\"\\*\n\\p Light on the first day.\n\\zitem-e\\*\n\
\\p \\v 5\n\\zitem-s |x-id=\"a4\"\\*\n\\p Evening and morning.\n\\zitem-e\\*\n\
\\c 2\n\\p \\v 4\n\\zitem-s |x-id=\"a5\"\\*\n\\p Generations.\n\\zitem-e\\*\n";

const PSA: &str = "\\id PSA Notes\n\\c 3\n\\zitem-s\\*\n\\p A psalm of David, fleeing Absalom.\n\\zitem-e\\*\n\\p \\v 1\n\\zitem-s\\*\n\\p Foes.\n\\zitem-e\\*\n";

fn key(code: &[u8; 3]) -> BookKey {
    BookKey::new(*code)
}

fn verses(book: &[u8; 3], c: u16, v: u16, c2: u16, v2: u16) -> Reference {
    Reference {
        book: key(book),
        address: Address::Verses {
            from: Point::verse(c, v),
            to: Point::verse(c2, v2),
        },
    }
}

fn parts() -> Parts {
    Parts {
        title: Some("Study Notes".into()),
        language: Some("en".into()),
        direction: Some("ltr".into()),
        copyright: Some("CC BY-SA 4.0".into()),
        books: vec![
            Book {
                book: key(b"GEN"),
                usfm: GEN.into(),
                fields: vec![
                    Some("{\"typename\":\"BookIntro\"}".into()),
                    None,
                    Some("{\"typename\":\"StudyNote\"}".into()),
                    Some("{\"Tags\":\"keyterm\"}".into()),
                    None,
                    None,
                    None,
                ],
            },
            Book {
                book: key(b"PSA"),
                usfm: PSA.into(),
                fields: Vec::new(),
            },
        ],
        articles: vec![
            Article {
                key: "TheCreation".into(),
                title: "The Creation".into(),
                usfm: "\\p God made \\it all\\it* things.\n\\s1 Passages for Further Study\n\\p \\ref Ps 33:6-9|loc=\"PSA 33:6-9\"\\ref*\n".into(),
                refs: vec![Reference {
                    book: key(b"GEN"),
                    address: Address::Chapters { from: 1, to: 2 },
                }],
                further: vec![verses(b"PSA", 33, 6, 33, 9)],
                fields: Some("{\"typename\":\"ThemeNote\"}".into()),
            },
            Article {
                key: "Abraham".into(),
                title: "Abraham".into(),
                usfm: "\\p Father of many. \\jmp The Creation|href=\"article:TheCreation\"\\jmp*\n".into(),
                refs: vec![verses(b"GEN", 11, 26, 25, 11)],
                further: vec![verses(b"GEN", 1, 28, 1, 28)],
                fields: None,
            },
        ],
        ..Parts::default()
    }
}

fn library() -> Library {
    let library = Library::open(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    library.install_notes("study", &parts(), "c0ffee").unwrap();
    library
}

fn rows(library: &Library, sql: &str) -> Vec<Vec<Value>> {
    library.select(sql).unwrap().1
}

fn shape(notes: &[tiffin::Note]) -> Vec<String> {
    notes
        .iter()
        .map(|n| {
            let to = n.to.map_or(String::new(), |(c, v)| format!("-{c}:{v}"));
            format!("{} {}:{}{to} {}", n.book, n.chapter, n.verse, n.text())
        })
        .collect()
}

#[test]
fn notes_for_a_verse_are_every_range_that_touches_it() {
    let library = library();
    let notes = library.notes("study").unwrap();
    assert_eq!(
        shape(&notes.at_str("GEN 1:5").unwrap()),
        [
            "GEN 1:1-2:3 The whole week. See Creation.",
            "GEN 1:3-1:5 Light on the first day.",
            "GEN 1:5 Evening and morning.",
        ]
    );
    assert_eq!(
        shape(&notes.at_str("GEN 2:4").unwrap()),
        ["GEN 2:4 Generations."]
    );
    let first = &notes.at_str("GEN 1:1").unwrap()[1];
    assert_eq!(first.id.as_deref(), Some("a2"));
    assert_eq!(first.heading.as_deref(), Some("In the beginning"));
    assert_eq!(first.quote.as_deref(), Some("בְּרֵאשִׁית"));
    assert_eq!(first.fields.as_deref(), Some("{\"Tags\":\"keyterm\"}"));
    assert_eq!(first.usfm, "\\p A \\bd beginning\\bd*.\n");
    assert_eq!(first.markdown(), "A **beginning**.");
    assert!(
        first.html().contains("<b class=\"usfm-bd\""),
        "{}",
        first.html()
    );
    assert_eq!(
        shape(&notes.at_str("PSA 3:0").unwrap()),
        ["PSA 3:0 A psalm of David, fleeing Absalom."]
    );
    assert_eq!(shape(&notes.at_str("PSA 3:1").unwrap()), ["PSA 3:1 Foes."]);
    assert_eq!(
        shape(&notes.at_str("GEN 0").unwrap()),
        ["GEN 0:0 Introduction to Genesis Beginnings."]
    );
    let chapter: Vec<(Scope, u16)> = notes
        .at_str("GEN 2")
        .unwrap()
        .iter()
        .map(|n| (n.scope, n.verse))
        .collect();
    assert_eq!(chapter, [(Scope::Verse, 1), (Scope::Verse, 4)]);
    assert!(notes.at_str("EXO 1:1").unwrap().is_empty());
}

#[test]
fn contents_lists_intros_titles_and_verses_with_counts() {
    let library = library();
    let contents = library.notes("study").unwrap().contents().unwrap();
    let entry = |book: &[u8; 3], scope, chapter, verse, notes| Entry {
        book: key(book),
        scope,
        chapter,
        verse,
        notes,
    };
    assert_eq!(
        contents,
        [
            entry(b"GEN", Scope::BookIntro, 0, 0, 1),
            entry(b"GEN", Scope::ChapterIntro, 1, 0, 1),
            entry(b"GEN", Scope::Verse, 1, 1, 2),
            entry(b"GEN", Scope::Verse, 1, 3, 1),
            entry(b"GEN", Scope::Verse, 1, 5, 1),
            entry(b"GEN", Scope::Verse, 2, 4, 1),
            entry(b"PSA", Scope::Verse, 3, 0, 1),
            entry(b"PSA", Scope::Verse, 3, 1, 1),
        ]
    );
    assert_eq!(
        rows(
            &library,
            "SELECT book, scope, chapter, verse, notes FROM v1_contents WHERE resource = 'study' AND book = 'PSA' ORDER BY verse"
        ),
        [
            [
                Value::Text("PSA".into()),
                Value::Text("title".into()),
                Value::Int(3),
                Value::Int(0),
                Value::Int(1)
            ],
            [
                Value::Text("PSA".into()),
                Value::Text("verse".into()),
                Value::Int(3),
                Value::Int(1),
                Value::Int(1)
            ],
        ]
    );
}

#[test]
fn search_reaches_headings_and_bodies() {
    let library = library();
    let notes = library.notes("study").unwrap();
    assert_eq!(
        shape(&notes.search("beginning", 10).unwrap()),
        ["GEN 1:1 A beginning."]
    );
    assert_eq!(
        rows(
            &library,
            "SELECT book, chapter, verse, heading FROM v2_note_search WHERE resource = 'study' AND heading_search MATCH 'beginning'"
        ),
        [[
            Value::Text("GEN".into()),
            Value::Int(1),
            Value::Int(1),
            Value::Text("In the beginning".into())
        ]]
    );
    assert_eq!(
        rows(
            &library,
            "SELECT n.usfm, n.markdown FROM v2_note_search AS s JOIN tiffin_notes AS n USING (resource, book, id)
             WHERE s.resource = 'study' AND s.search MATCH 'generations'"
        ),
        [[
            Value::Text("\\p Generations.\n".into()),
            Value::Text("Generations.".into())
        ]]
    );
    assert_eq!(
        shape(&notes.search("generations", 10).unwrap()),
        ["GEN 2:4 Generations."]
    );
    assert_eq!(
        notes.search("week", 10).unwrap()[0].snippet("week"),
        "The whole [week]. See Creation."
    );
}

#[test]
fn an_article_opens_by_key_and_is_found_by_its_passages() {
    let library = library();
    let notes = library.notes("study").unwrap();
    let article = notes.article("TheCreation").unwrap().unwrap();
    assert_eq!(article, parts().articles[0]);
    assert_eq!(
        article.markdown(),
        "God made *all* things.\n\n# Passages for Further Study\n\n[Ps 33:6-9](<PSA 33:6-9>)"
    );
    assert_eq!(notes.article("Nobody").unwrap(), None);
    let at = |r: &str| -> Vec<(String, RefKind)> {
        notes
            .articles_at_str(r)
            .unwrap()
            .into_iter()
            .map(|l| (l.key, l.kind))
            .collect()
    };
    assert_eq!(
        at("GEN 1:28"),
        [
            ("TheCreation".into(), RefKind::Refs),
            ("Abraham".into(), RefKind::Further)
        ]
    );
    assert_eq!(at("GEN 12"), [("Abraham".into(), RefKind::Refs)]);
    assert_eq!(at("PSA 33:9"), [("TheCreation".into(), RefKind::Further)]);
    assert_eq!(at("PSA 33:10"), []);
    assert_eq!(
        rows(
            &library,
            "SELECT DISTINCT a.key FROM v1_article_refs AS r JOIN v2_articles AS a USING (resource)
             WHERE a.key = r.article AND r.book = 'GEN' AND r.chapter <= 12 AND r.to_chapter >= 12"
        ),
        [[Value::Text("Abraham".into())]]
    );
    assert_eq!(
        rows(
            &library,
            "SELECT key FROM v2_article_search WHERE resource = 'study' AND search MATCH 'title: creation'"
        ),
        [[Value::Text("TheCreation".into())]]
    );
    assert_eq!(
        rows(
            &library,
            "SELECT usfm, tiffin_html(usfm) FROM tiffin_articles WHERE key = 'Abraham'"
        ),
        [[
            Value::Text(parts().articles[1].usfm.clone()),
            Value::Text(parts().articles[1].html())
        ]]
    );
}

#[test]
fn install_refuses_parts_that_fail_the_check_and_writes_nothing() {
    let library = Library::open(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    let mut bad = parts();
    bad.books[0].usfm = bad.books[0]
        .usfm
        .replace("\\zitem-e\\*\n\\p \\v 3", "\\p \\v 3");
    bad.books[1].fields = vec![None];
    bad.articles[1].usfm = "\\p \\jmp x|href=\"article:Nobody\"\\jmp*\n".into();
    let Err(Error::Notes(problems)) = library.install_notes("study", &bad, "c0ffee") else {
        panic!("installed");
    };
    let what: Vec<String> = problems
        .iter()
        .map(|p| format!("{}: {}", p.at, p.what))
        .collect();
    assert!(
        what.iter()
            .any(|w| w.starts_with("GEN: unpaired \\zitem-s at byte")),
        "{what:?}"
    );
    assert!(
        what.contains(&"PSA: 1 fields for 2 items".to_owned()),
        "{what:?}"
    );
    assert!(
        what.contains(&"Abraham: article:Nobody names no article".to_owned()),
        "{what:?}"
    );
    assert!(rows(&library, "SELECT * FROM v1_resources").is_empty());
    assert!(rows(&library, "SELECT * FROM items").is_empty());
}

#[test]
fn a_reinstall_replaces_the_notes_and_a_bible_beside_them_is_untouched() {
    let library = library();
    let bsb = format!(
        "{}/../testData/exampleCorpora/examples.bsb/57TITBSB.usfm",
        env!("CARGO_MANIFEST_DIR")
    );
    library
        .install(
            "study",
            &Container::new(vec![("57TITBSB.usfm".into(), std::fs::read(bsb).unwrap())]),
            "beef",
        )
        .unwrap();
    assert_eq!(
        rows(&library, "SELECT parts FROM v1_resources"),
        [[Value::Text("bible notes articles".into())]]
    );
    let verses = rows(&library, "SELECT count(*) FROM v2_verses");
    let mut fewer = parts();
    fewer.books.truncate(1);
    fewer.articles.clear();
    fewer.books[0].usfm = fewer.books[0]
        .usfm
        .replace("article:TheCreation", "https://x");
    let installed = library.install_notes("study", &fewer, "f00d").unwrap();
    assert_eq!((installed.items, installed.articles), (7, 0));
    let count = |sql: &str| rows(&library, sql)[0][0].clone();
    assert_eq!(count("SELECT count(*) FROM items"), Value::Int(7));
    assert_eq!(count("SELECT count(*) FROM tiffin_notes"), Value::Int(7));
    assert_eq!(count("SELECT count(*) FROM article_refs"), Value::Int(0));
    assert_eq!(count("SELECT count(*) FROM note_text"), Value::Int(7));
    assert_eq!(rows(&library, "SELECT count(*) FROM v2_verses"), verses);
    assert_eq!(
        rows(
            &library,
            "SELECT parts, sha256, notes_sha256 FROM v1_resources"
        ),
        [[
            Value::Text("bible notes".into()),
            Value::Text("beef".into()),
            Value::Text("f00d".into())
        ]]
    );
    for kind in ["notes", "articles", "links", "bible"] {
        let mut menu = tiffin::Menu::parse(br#"{"schema":1,"resources":[{"id":"study","kind":"notes","licence":"open","url":"a","sha256":"F00D"}]}"#).unwrap();
        menu.resources[0].kind = kind.into();
        let current = if kind == "bible" {
            tiffin::State::Update
        } else {
            tiffin::State::Current
        };
        assert_eq!(library.status(&menu).unwrap()[0].1, current, "{kind}");
    }
    assert!(library.remove("study").unwrap());
    for table in [
        "items",
        "notes",
        "articles",
        "article_refs",
        "note_text",
        "books",
        "chunks",
    ] {
        assert_eq!(
            count(&format!("SELECT count(*) FROM {table}")),
            Value::Int(0),
            "{table}"
        );
    }
}

#[test]
fn the_notes_views_keep_their_columns() {
    let library = library();
    let columns = |view: &str| library.select(&format!("SELECT * FROM {view}")).unwrap().0;
    assert_eq!(
        columns("v2_notes"),
        [
            "resource",
            "book",
            "scope",
            "chapter",
            "verse",
            "to_chapter",
            "to_verse",
            "id",
            "quote",
            "occurrence",
            "support",
            "heading",
            "fields",
            "body_start",
            "body_end"
        ]
    );
    assert_eq!(
        columns("v2_note_search"),
        [
            "resource",
            "book",
            "scope",
            "chapter",
            "verse",
            "to_chapter",
            "to_verse",
            "id",
            "heading",
            "search",
            "heading_search",
            "rank"
        ]
    );
    assert_eq!(
        columns("tiffin_notes"),
        [
            "resource",
            "book",
            "scope",
            "chapter",
            "verse",
            "to_chapter",
            "to_verse",
            "id",
            "quote",
            "occurrence",
            "support",
            "heading",
            "fields",
            "usfm",
            "markdown",
            "text"
        ]
    );
    assert_eq!(
        columns("v1_contents"),
        [
            "resource", "book", "sort", "scope", "chapter", "verse", "notes"
        ]
    );
    assert_eq!(
        columns("v2_articles"),
        ["resource", "key", "title", "fields", "size"]
    );
    assert_eq!(
        columns("v2_article_search"),
        ["resource", "key", "title", "search", "rank"]
    );
    assert_eq!(
        columns("tiffin_articles"),
        [
            "resource", "key", "title", "fields", "usfm", "markdown", "text"
        ]
    );
    assert_eq!(
        columns("v1_article_refs"),
        [
            "resource",
            "article",
            "kind",
            "book",
            "chapter",
            "verse",
            "to_chapter",
            "to_verse"
        ]
    );
}

#[test]
fn a_schema_1_library_rebuilds_its_bibles_from_their_stored_books() {
    let path = std::env::temp_dir().join(format!(
        "tiffin-v1-{}-{:?}.sqlite",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_file(&path);
    let bsb = |name: &str| {
        std::fs::read(format!(
            "{}/../testData/exampleCorpora/examples.bsb/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    };
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(include_str!("fixtures/schema_v1.sql"))
            .unwrap();
        conn.execute(
            "INSERT INTO resources (id, kind, sha256, schema) VALUES ('en_bsb', 'bible', 'c0ffee', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO books (resource, book, path, usfm) VALUES ('en_bsb', 'TIT', '57TITBSB.usfm', ?1)",
            [bsb("57TITBSB.usfm")],
        )
        .unwrap();
        for name in ["metadata.json", "Settings.xml"] {
            conn.execute(
                "INSERT INTO files (resource, path, bytes) VALUES ('en_bsb', ?1, ?2)",
                rusqlite::params![name, bsb(name)],
            )
            .unwrap();
        }
    }
    let library = Library::open(rusqlite::Connection::open(&path).unwrap()).unwrap();
    assert_eq!(
        rows(
            &library,
            "SELECT id, parts, title, versification, sha256 FROM v1_resources"
        ),
        [[
            Value::Text("en_bsb".into()),
            Value::Text("bible".into()),
            Value::Text("Berean Standard Bible".into()),
            Value::Text("eng".into()),
            Value::Text("c0ffee".into())
        ]]
    );
    assert_eq!(
        rows(&library, "SELECT value FROM tiffin WHERE key = 'schema'"),
        [[Value::Text("3".into())]]
    );
    let piece = &library
        .bible("en_bsb")
        .unwrap()
        .passage_str("TIT 1:1")
        .unwrap()
        .pieces[0];
    assert!(
        piece.usfm().contains("\\v 1 Paul, a servant of God"),
        "{}",
        piece.usfm()
    );
    drop(library);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn a_schema_2_library_rebuilds_its_notes_and_articles_from_what_it_stores() {
    let path = std::env::temp_dir().join(format!(
        "tiffin-v2-{}-{:?}.sqlite",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_file(&path);
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(include_str!("fixtures/schema_v2.sql"))
            .unwrap();
        let p = parts();
        conn.execute(
            "INSERT INTO resources (id, title, language, direction, copyright, sha256, schema)
             VALUES ('study', ?1, ?2, ?3, ?4, 'c0ffee', 2)",
            rusqlite::params![p.title, p.language, p.direction, p.copyright],
        )
        .unwrap();
        for (sort, book) in p.books.iter().enumerate() {
            let code = book.book.to_string();
            conn.execute(
                "INSERT INTO notes (resource, book, sort, usfm) VALUES ('study', ?1, ?2, ?3)",
                rusqlite::params![code, sort as i64, book.usfm.as_bytes()],
            )
            .unwrap();
            for (at, item) in tiffin::notes::items(&book.usfm).iter().enumerate() {
                conn.execute(
                    "INSERT INTO items (resource, book, scope, chapter, verse, to_chapter, to_verse,
                         body_start, body_end, fields, text)
                     VALUES ('study', ?1, 'verse', 0, 0, 0, 0, ?2, ?3, ?4, '')",
                    rusqlite::params![
                        code,
                        item.body.start as i64,
                        item.body.end as i64,
                        book.fields.get(at).cloned().flatten()
                    ],
                )
                .unwrap();
            }
        }
        for article in &p.articles {
            conn.execute(
                "INSERT INTO articles (resource, key, title, usfm, fields, text)
                 VALUES ('study', ?1, ?2, ?3, ?4, '')",
                rusqlite::params![
                    article.key,
                    article.title,
                    article.usfm.as_bytes(),
                    article.fields
                ],
            )
            .unwrap();
        }
        let refs = [
            ("TheCreation", "refs", "GEN", 1, 0, 2, 25),
            ("TheCreation", "further", "PSA", 33, 6, 33, 9),
            ("Abraham", "refs", "GEN", 11, 26, 25, 11),
            ("Abraham", "further", "GEN", 1, 28, 1, 28),
        ];
        for (article, kind, book, c, v, c2, v2) in refs {
            conn.execute(
                "INSERT INTO article_refs (resource, article, kind, book, chapter, verse, to_chapter, to_verse)
                 VALUES ('study', ?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                rusqlite::params![article, kind, book, c, v, c2, v2],
            )
            .unwrap();
        }
    }
    let rebuilt = Library::open(rusqlite::Connection::open(&path).unwrap()).unwrap();
    let fresh = library();
    for sql in [
        "SELECT value FROM tiffin WHERE key = 'schema'",
        "SELECT * FROM v1_resources",
        "SELECT * FROM v2_notes",
        "SELECT * FROM tiffin_notes",
        "SELECT * FROM v1_contents",
        "SELECT * FROM tiffin_articles",
        "SELECT * FROM v1_article_refs ORDER BY article, kind",
        "SELECT id FROM v2_note_search WHERE search MATCH 'light' ORDER BY rank",
    ] {
        assert_eq!(rows(&rebuilt, sql), rows(&fresh, sql), "{sql}");
    }
    let notes = rebuilt.notes("study").unwrap();
    assert_eq!(
        notes.article("TheCreation").unwrap().unwrap(),
        parts().articles[0]
    );
    assert_eq!(
        rows(&rebuilt, "SELECT * FROM pragma_auto_vacuum"),
        [[Value::Int(2)]]
    );
    drop(rebuilt);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn a_prebuilt_installs_to_read_the_same_as_the_install_it_came_from() {
    let bsb = |name: &str| {
        std::fs::read(format!(
            "{}/../testData/exampleCorpora/examples.bsb/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    };
    let source = library();
    source
        .install(
            "study",
            &Container::new(vec![("57TITBSB.usfm".into(), bsb("57TITBSB.usfm"))]),
            "c0ffee",
        )
        .unwrap();
    let out = std::env::temp_dir().join(format!(
        "tiffin-prebuilt-test-{}-{:?}.sqlite.gz",
        std::process::id(),
        std::thread::current().id()
    ));
    source.export("study", &out).unwrap();
    let gz = std::fs::read(&out).unwrap();
    let _ = std::fs::remove_file(&out);
    assert_eq!(gz[..2], [0x1f, 0x8b]);

    let target = Library::open(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    target
        .install(
            "other",
            &Container::new(vec![("66JUDBSB.usfm".into(), bsb("66JUDBSB.usfm"))]),
            "beef",
        )
        .unwrap();
    target.install_notes("other", &parts(), "beef").unwrap();
    assert!(matches!(
        target.install_zip("study", &gz, "0000"),
        Err(Error::Sha256 { .. })
    ));
    let sha = tiffin::sha256(&gz);
    let installed = target.install_zip("study", &gz, &sha).unwrap();
    assert_eq!(installed.books, [key(b"TIT")]);

    for sql in [
        "SELECT id, parts, title, language, direction, versification, copyright FROM v1_resources WHERE id = 'study'",
        "SELECT * FROM tiffin_verses WHERE resource = 'study'",
        "SELECT * FROM tiffin_notes WHERE resource = 'study'",
        "SELECT * FROM v1_contents WHERE resource = 'study'",
        "SELECT * FROM tiffin_articles WHERE resource = 'study'",
        "SELECT * FROM v1_article_refs WHERE resource = 'study' ORDER BY article, kind, book, chapter",
        "SELECT book, chapter, verse FROM v2_verse_search WHERE resource = 'study' AND search MATCH 'grace' ORDER BY rank",
        "SELECT id FROM v2_note_search WHERE resource = 'study' AND search MATCH 'light OR beginning' ORDER BY rank",
        "SELECT key FROM v2_article_search WHERE resource = 'study' AND search MATCH 'creation' ORDER BY rank",
    ] {
        assert_eq!(rows(&target, sql), rows(&source, sql), "{sql}");
    }
    assert_eq!(
        rows(
            &target,
            "SELECT sha256 FROM v1_resources WHERE id = 'study'"
        ),
        [[Value::Text(sha.clone())]]
    );
    let read = |library: &Library| {
        let bible = library.bible("study").unwrap();
        let notes = library.notes("study").unwrap();
        (
            bible.passage_str("TIT 2:11-14").unwrap().pieces[0]
                .usfm()
                .to_owned(),
            bible
                .search("grace", 10)
                .unwrap()
                .iter()
                .map(|v| v.snippet("grace"))
                .collect::<Vec<_>>(),
            shape(&notes.at_str("GEN 1:5").unwrap()),
            shape(&notes.search("light", 10).unwrap()),
            notes.contents().unwrap(),
            notes.article("TheCreation").unwrap(),
        )
    };
    assert_eq!(read(&target), read(&source));
    assert_eq!(
        shape(&target.notes("other").unwrap().at_str("GEN 1:5").unwrap()).len(),
        3
    );
    assert!(!read(&target).1.is_empty());

    let raw = std::env::temp_dir().join(format!(
        "tiffin-prebuilt-test-{}-{:?}.sqlite",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_file(&raw);
    drop(Library::open(rusqlite::Connection::open(&raw).unwrap()).unwrap());
    rusqlite::Connection::open(&raw)
        .unwrap()
        .execute("UPDATE tiffin SET value = '2' WHERE key = 'schema'", [])
        .unwrap();
    let bytes = std::fs::read(&raw).unwrap();
    let _ = std::fs::remove_file(&raw);
    assert!(matches!(
        target.install_zip("x", &bytes, &tiffin::sha256(&bytes)),
        Err(Error::PrebuiltSchema { found: 2 })
    ));
}

#[test]
fn notes_and_a_bible_on_one_id_keep_each_others_details_and_hashes() {
    let library = library();
    let tit = format!(
        "{}/../testData/exampleCorpora/examples.bsb/57TITBSB.usfm",
        env!("CARGO_MANIFEST_DIR")
    );
    let bible = Container::new(vec![("57TITBSB.usfm".into(), std::fs::read(tit).unwrap())]);
    library.install("study", &bible, "beef").unwrap();
    let mut renamed = parts();
    renamed.title = Some("Renamed Notes".into());
    renamed.copyright = None;
    library.install_notes("study", &renamed, "f00d").unwrap();
    let summary = |library: &Library| {
        rows(
            library,
            "SELECT title, copyright, sha256, notes_sha256 FROM resources",
        )
    };
    let kept = [[
        Value::Text("Study Notes".into()),
        Value::Text("CC BY-SA 4.0".into()),
        Value::Text("beef".into()),
        Value::Text("f00d".into()),
    ]];
    assert_eq!(summary(&library), kept);
    library.install("study", &bible, "beef").unwrap();
    assert_eq!(summary(&library), kept);

    let alone = Library::open(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    alone.install_notes("study", &renamed, "f00d").unwrap();
    alone.install_notes("study", &parts(), "c0ffee").unwrap();
    assert_eq!(
        summary(&alone),
        [[
            Value::Text("Study Notes".into()),
            Value::Text("CC BY-SA 4.0".into()),
            Value::Text("c0ffee".into()),
            Value::Text("c0ffee".into()),
        ]]
    );
}

#[test]
fn a_schema_3_library_from_before_notes_sha256_gains_it_on_open() {
    let path = std::env::temp_dir().join(format!(
        "tiffin-v3-{}-{:?}.sqlite",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_file(&path);
    drop(library_at(&path));
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            "DROP VIEW v1_resources;
             ALTER TABLE resources DROP COLUMN notes_sha256;
             CREATE VIEW v1_resources AS SELECT id, sha256 FROM resources;",
        )
        .unwrap();
    }
    let reopened = Library::open(rusqlite::Connection::open(&path).unwrap()).unwrap();
    assert_eq!(
        rows(&reopened, "SELECT sha256, notes_sha256 FROM v1_resources"),
        [[Value::Text("c0ffee".into()), Value::Text("c0ffee".into())]]
    );
    drop(reopened);
    let _ = std::fs::remove_file(&path);
}

fn library_at(path: &std::path::Path) -> Library {
    let library = Library::open(rusqlite::Connection::open(path).unwrap()).unwrap();
    library.install_notes("study", &parts(), "c0ffee").unwrap();
    library
}

#[test]
fn a_handle_opens_only_on_the_part_it_reads() {
    let library = library();
    assert!(matches!(
        library.bible("study"),
        Err(Error::NoPart { ref id, part: "bible" }) if id == "study"
    ));
    let genesis = b"\\id GEN\n\\c 1\n\\p\n\\v 1 In the beginning.\n";
    assert!(matches!(
        library.install_book("study", "01GEN.usfm", genesis),
        Err(Error::NoPart { part: "bible", .. })
    ));
    assert_eq!(
        rows(&library, "SELECT count(*) FROM books"),
        [[Value::Int(0)]]
    );
    let tit = format!(
        "{}/../testData/exampleCorpora/examples.bsb/57TITBSB.usfm",
        env!("CARGO_MANIFEST_DIR")
    );
    library
        .install(
            "bsb",
            &Container::new(vec![("57TITBSB.usfm".into(), std::fs::read(tit).unwrap())]),
            "beef",
        )
        .unwrap();
    assert!(matches!(
        library.notes("bsb"),
        Err(Error::NoPart { part: "notes", .. })
    ));
    assert!(matches!(
        library.notes("nothing"),
        Err(Error::NoResource(_))
    ));
    assert!(library.notes("study").is_ok() && library.bible("bsb").is_ok());
}

#[test]
fn a_whole_book_ref_reads_back_as_the_book() {
    let mut whole = parts();
    whole.articles[0].refs = vec![Reference {
        book: key(b"GEN"),
        address: Address::Book,
    }];
    let library = Library::open(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    library.install_notes("study", &whole, "c0ffee").unwrap();
    let article = library
        .notes("study")
        .unwrap()
        .article("TheCreation")
        .unwrap()
        .unwrap();
    assert_eq!(article.refs, whole.articles[0].refs);
}

#[test]
fn a_hostile_gzip_header_is_an_error_not_a_panic() {
    let library = library();
    let mut seed = 0x2545_f491_u32;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed
    };
    for flags in 0..32u8 {
        for len in 10..40 {
            let mut bytes = vec![0x1f, 0x8b, 8, flags, 0, 0, 0, 0, 2, 0xff];
            while bytes.len() < len {
                let byte = next() as u8;
                bytes.push(if next() % 4 == 0 { 0 } else { byte });
            }
            let sha = tiffin::sha256(&bytes);
            assert!(matches!(
                library.install_zip("x", &bytes, &sha),
                Err(Error::Prebuilt(_) | Error::Zip(_) | Error::NoBooks | Error::TooLarge(_))
            ));
        }
    }
    let mut extra = vec![0x1f, 0x8b, 8, 4 | 8, 0, 0, 0, 0, 2, 0xff, 0xff, 0xff];
    extra.resize(20, 1);
    let sha = tiffin::sha256(&extra);
    assert!(matches!(
        library.install_zip("x", &extra, &sha),
        Err(Error::Prebuilt(_))
    ));
}

#[test]
fn a_v1_reader_still_finds_kind_second_in_v1_resources() {
    let library = library();
    let tit = format!(
        "{}/../testData/exampleCorpora/examples.bsb/57TITBSB.usfm",
        env!("CARGO_MANIFEST_DIR")
    );
    let bible = Container::new(vec![("57TITBSB.usfm".into(), std::fs::read(tit).unwrap())]);
    library.install("bsb", &bible, "beef").unwrap();
    let mut articles = parts();
    articles.books.clear();
    library.install_notes("ta", &articles, "f00d").unwrap();
    let (columns, rows) = library
        .select("SELECT * FROM v1_resources ORDER BY id")
        .unwrap();
    assert_eq!(columns[..2], ["id", "kind"]);
    let kinds: Vec<_> = rows.iter().map(|row| row[1].clone()).collect();
    assert_eq!(
        kinds,
        [
            Value::Text("bible".into()),
            Value::Text("notes".into()),
            Value::Text("articles".into())
        ]
    );
}

fn link(book: &[u8; 3], c: u16, v: u16, quote: Option<&str>, article: &str) -> tiffin::notes::Link {
    tiffin::notes::Link {
        book: key(book),
        chapter: c,
        verse: v,
        id: quote.map(|_| format!("{c}{v}")),
        tags: quote.map(|_| "keyterm".to_owned()),
        quote: quote.map(str::to_owned),
        occurrence: quote.map(|_| 1),
        article: article.to_owned(),
    }
}

#[test]
fn word_links_read_back_by_place_and_by_article() {
    let links = Parts {
        title: Some("Word Links".into()),
        links: vec![
            link(b"JHN", 3, 16, Some("ὁ Θεὸς"), "kt/god"),
            link(b"JHN", 3, 16, Some("ἠγάπησεν"), "kt/love"),
            link(b"GEN", 1, 1, Some("אֱלֹהִ֑ים"), "kt/god"),
            link(b"JHN", 3, 17, None, "kt/god"),
        ],
        ..Parts::default()
    };
    let library = Library::open(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    let installed = library.install_notes("twl", &links, "c0ffee").unwrap();
    assert_eq!(
        (installed.items, installed.articles, installed.links),
        (0, 0, 4)
    );
    let twl = library.notes("twl").unwrap();
    let at = twl.links_at_str("JHN 3:16").unwrap();
    assert_eq!(at, links.links[..2]);
    let to: Vec<String> = twl
        .links_to("kt/god")
        .unwrap()
        .iter()
        .map(|l| {
            format!(
                "{} {}:{} {}",
                l.book,
                l.chapter,
                l.verse,
                l.quote.as_deref().unwrap_or("-")
            )
        })
        .collect();
    assert_eq!(to, ["GEN 1:1 אֱלֹהִ֑ים", "JHN 3:16 ὁ Θεὸς", "JHN 3:17 -"]);
    assert_eq!(
        rows(&library, "SELECT kind, parts FROM v1_resources"),
        [[Value::Text("links".into()), Value::Text("links".into())]]
    );
    assert_eq!(
        rows(
            &library,
            "SELECT count(*) FROM v1_word_links WHERE article = 'kt/god'"
        ),
        [[Value::Int(3)]]
    );
    assert!(library.remove("twl").unwrap());
    assert_eq!(
        rows(&library, "SELECT count(*) FROM word_links"),
        [[Value::Int(0)]]
    );
}

#[test]
fn a_prebuilt_from_before_word_links_still_installs() {
    let path = std::env::temp_dir().join(format!(
        "tiffin-old-prebuilt-{}-{:?}.sqlite",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_file(&path);
    drop(library_at(&path));
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            "DROP VIEW v1_word_links; DROP TABLE word_links;
             DELETE FROM note_text; DELETE FROM article_text; DELETE FROM verse_text; VACUUM;",
        )
        .unwrap();
    }
    let bytes = std::fs::read(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    let target = Library::open(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    target
        .install_zip("study", &bytes, &tiffin::sha256(&bytes))
        .unwrap();
    assert_eq!(
        target
            .notes("study")
            .unwrap()
            .at_str("GEN 1:5")
            .unwrap()
            .len(),
        3
    );
}

#[test]
fn a_bible_beside_word_links_keeps_their_details_and_an_upgrade_their_hash() {
    let links = Parts {
        title: Some("Word Links".into()),
        copyright: Some("CC BY-SA 4.0".into()),
        links: vec![link(b"TIT", 1, 1, Some("Παῦλος"), "names/paul")],
        ..Parts::default()
    };
    let tit = format!(
        "{}/../testData/exampleCorpora/examples.bsb/57TITBSB.usfm",
        env!("CARGO_MANIFEST_DIR")
    );
    let bible = Container::new(vec![("57TITBSB.usfm".into(), std::fs::read(tit).unwrap())]);
    let path = std::env::temp_dir().join(format!(
        "tiffin-links-bible-{}-{:?}.sqlite",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_file(&path);
    let library = Library::open(rusqlite::Connection::open(&path).unwrap()).unwrap();
    library.install_notes("twl", &links, "f00d").unwrap();
    library.install("twl", &bible, "beef").unwrap();
    library.install_notes("words", &links, "c0ffee").unwrap();
    assert_eq!(
        rows(
            &library,
            "SELECT title, copyright, sha256 FROM resources WHERE id = 'twl'"
        ),
        [[
            Value::Text("Word Links".into()),
            Value::Text("CC BY-SA 4.0".into()),
            Value::Text("beef".into()),
        ]]
    );
    drop(library);
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            "DROP VIEW v1_resources;
             ALTER TABLE resources DROP COLUMN notes_sha256;
             CREATE VIEW v1_resources AS SELECT id, sha256 FROM resources;",
        )
        .unwrap();
    }
    let reopened = Library::open(rusqlite::Connection::open(&path).unwrap()).unwrap();
    assert_eq!(
        rows(
            &reopened,
            "SELECT id, notes_sha256 FROM v1_resources ORDER BY id"
        ),
        [
            [Value::Text("twl".into()), Value::Null],
            [Value::Text("words".into()), Value::Text("c0ffee".into())],
        ]
    );
    drop(reopened);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn a_prebuilt_from_before_notes_sha256_installs_with_its_hash() {
    let path = std::env::temp_dir().join(format!(
        "tiffin-old-hash-prebuilt-{}-{:?}.sqlite",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_file(&path);
    drop(library_at(&path));
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            "DROP VIEW v1_resources; ALTER TABLE resources DROP COLUMN notes_sha256;
             DELETE FROM note_text; DELETE FROM article_text; DELETE FROM verse_text; VACUUM;",
        )
        .unwrap();
    }
    let bytes = std::fs::read(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    let target = Library::open(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    let sha256 = tiffin::sha256(&bytes);
    target.install_zip("study", &bytes, &sha256).unwrap();
    assert_eq!(
        rows(&target, "SELECT sha256, notes_sha256 FROM v1_resources"),
        [[Value::Text(sha256.clone()), Value::Text(sha256)]]
    );
}
