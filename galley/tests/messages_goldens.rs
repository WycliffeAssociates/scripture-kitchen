//! `sous_core::messages` says what the TypeScript says: every line the
//! TypeScript wrote over the same publications, rebuilt here from
//! `Expediter::refresh`, byte for byte.
//!
//! ```text
//! goldens/messages/fixtures-cold.jsonl   GEN RUT JON + ref/RUT ref/JON, as sous_goldens.rs
//! goldens/messages/fixtures-edit.jsonl   GEN replaced by GEN-edited
//! goldens/messages/fixtures-knobs.jsonl  casing off, the two dials moved, source copy on
//! goldens/messages/shapes.jsonl          fixtures/messages/SHP.usfm, a hygiene oddity per verse
//! goldens/messages/en_ulb.jsonl          testData/exampleCorpora/en_ulb, 66 books
//! goldens/messages/amh.jsonl             corpora/amh.txt as USFM, Ethiopic script
//! goldens/messages/cases.jsonl           fixed inputs, every onion diagnostic, every number
//!
//! {"kind":"finding","book":"books/GEN.usfm","row":0,"from":842,"to":843,
//!  "message":{…describe…},"group":{…classify…},"identity":"v1:f:…","site":"v1:s:…",
//!  "pattern":null,"subject":null,"bare":{…}}
//! {"kind":"project","index":0,"message":{…},"group":{…},"identity":"v1:pq:Single:inside"}
//! {"kind":"hygieneGroup","scope":"book","book":0,"class":"NoBreakSpace",
//!  "placement":"BesideSpace","rows":[[0,0]],"fix":[{"bookIdx":0,"from":842,"to":843}]}
//! ```
//!
//! A finding's `message` is `describe` with every context field: the book
//! keys as names, `booksByPattern`, `markBefore` over the book's text at the
//! span, and the terminal table. `bare` is `describe` with the site text and
//! book count alone, written only where it differs. Its verse is `KEY c:v`
//! from the last `\c ` and `\v ` before the span (each read up to a space, a
//! line end, a tab or a backslash, `0` when absent), and its ordinal counts
//! from the later of the two. Spans are UTF-16, as the TypeScript read them;
//! the lent rows are raw-text bytes, rebased through each book's `utf16()`
//! table for the comparison only.
//!
//! The English renderer has no TypeScript column: the repo carries no
//! `intl-messageformat`. Every golden message renders with no parameter
//! missing, and every number a message carries formats as the `cases` line
//! the runtime's `Intl.NumberFormat` wrote.
//!
//! Instrument: SHAPES and VOLUME. The five sous fixtures and SHP.usfm, then
//! en_ulb and the Amharic NT of sous's test tier.
//!
//! Regenerate with `node galley/tests/messages_goldens.mjs` over a fresh
//! `pkg-node`; `UPDATE_GOLDENS=1` here only says so and fails: the goldens
//! are the TypeScript's, never this file's.

use std::collections::BTreeMap;
use std::path::PathBuf;

use mise::utf16::Utf16Table;
use sous_core::hygiene::groups::{Scope, group_rows};
use sous_core::messages::{
    Catalog, Classified, Message, MessageContext, NumberStyle, SiteContext, Tags, books_by_pattern,
    classify, classify_diagnostic, describe, describe_project, diagnostic_identity_of,
    diagnostic_subject_identity, english_plural, format_number, hygiene_subject_identity,
    identity_of, json_number, json_string, mark_before, ordinal_of, pattern_identity,
    project_identity, render, site_identity_of,
};
use sous_core::{
    Brigade, CoordinateSpace, FindingKind, JudgingConfig, PackedFinding, ProjectFinding,
};
use usfm_galley::sous::{EN_CATALOG, Expediter, Published};
use usfm_galley::{Retain, Role};

fn manifest() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn golden(name: &str) -> String {
    let path = manifest().join(format!("tests/goldens/messages/{name}.jsonl"));
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn fixture(name: &str) -> String {
    let path = manifest().join("tests/fixtures").join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// One book as the lines need it: its text, UTF-16 table and key.
struct Book {
    id: String,
    key: String,
    text: String,
    utf16: Utf16Table,
}

fn books(sous: &mut Expediter<Brigade>, published: &Published) -> Vec<Book> {
    published
        .books()
        .iter()
        .map(|book| {
            let entry = sous
                .book(book.id())
                .expect("a published book is registered");
            Book {
                id: book.id().as_str().to_owned(),
                key: book.key().to_string(),
                text: entry.text().unwrap().to_owned(),
                utf16: entry.utf16().unwrap().clone(),
            }
        })
        .collect()
}

fn opt(value: Option<String>) -> String {
    value.map_or_else(|| "null".to_owned(), |text| json_string(&text))
}

fn group(classified: Option<Classified>) -> String {
    let classified = classified.expect("every message id has a group");
    format!(
        "{{\"group\":{},\"scope\":{}}}",
        json_string(classified.group),
        json_string(classified.scope)
    )
}

fn run_after(text: &str, at: usize) -> &str {
    let rest = &text[at..];
    &rest[..rest.find([' ', '\n', '\t', '\\']).unwrap_or(rest.len())]
}

/// The verse, its start, and the site's ordinal from there.
fn site_of(key: &str, text: &str, at: usize, site_text: &str) -> (String, usize) {
    let head = &text[..at];
    let c = head.rfind("\\c ");
    let v = head.rfind("\\v ");
    let chapter = c.map_or("0", |c| run_after(text, c + 3));
    let verse = match (v, c) {
        (Some(v), c) if c.is_none_or(|c| v > c) => run_after(text, v + 3),
        _ => "0",
    };
    let start = c.max(v).unwrap_or(0);
    let ordinal = ordinal_of(&text[start..], site_text, at - start);
    (format!("{key} {chapter}:{verse}"), ordinal)
}

/// Every line of one publication, as the TypeScript writes them, and every
/// message built, for the renderer.
fn lines(published: &Published, books: &[Book], messages: &mut Vec<Message>) -> Vec<String> {
    let pattern_books = books_by_pattern(published.books().iter().map(|book| book.findings()));
    let name = |index: usize| books[index].key.clone();
    let mut out = Vec::new();
    for (book, lent) in books.iter().zip(published.books()) {
        for (row, finding) in lent.findings().iter().enumerate() {
            let (from, to) = (finding.from() as usize, finding.to() as usize);
            let site_text = &book.text[from..to];
            let pattern = match finding.kind() {
                FindingKind::Convention(digest) => published.pattern(digest.pattern()),
                _ => None,
            };
            let full = MessageContext {
                site_text: Some(site_text),
                book_count: published.books().len(),
                book_name: Some(&name),
                pattern_books: Some(&pattern_books),
                before: mark_before(&book.text, from),
                terminals: Some(published.terminals()),
                clusters: published.clusters(),
            };
            let bare = MessageContext {
                site_text: Some(site_text),
                book_count: published.books().len(),
                clusters: published.clusters(),
                ..MessageContext::default()
            };
            let message = describe(finding, pattern, &full).unwrap();
            let bare = describe(finding, pattern, &bare).unwrap();
            let (verse_ref, ordinal) = site_of(&book.key, &book.text, from, site_text);
            let site = SiteContext {
                verse_ref: &verse_ref,
                site_text,
                ordinal,
            };
            let mut line = format!(
                "{{\"kind\":\"finding\",\"book\":{},\"row\":{row},\"from\":{},\"to\":{},\"message\":{},\"group\":{},\"identity\":{},\"site\":{},\"pattern\":{},\"subject\":{}",
                json_string(&book.id),
                book.utf16.to_utf16(finding.from()),
                book.utf16.to_utf16(finding.to()),
                message.to_json(),
                group(classify(&message)),
                json_string(&identity_of(finding, pattern, &site, Some(&name)).unwrap()),
                json_string(&site_identity_of(&site)),
                opt(pattern.map(|pattern| pattern_identity(pattern, Some(&name)).unwrap())),
                opt(hygiene_subject_identity(finding, site_text)),
            );
            if bare != message {
                line.push_str(&format!(",\"bare\":{}", bare.to_json()));
            }
            line.push('}');
            out.push(line);
            messages.extend([message, bare]);
        }
    }
    for (index, project) in published.projects().iter().enumerate() {
        out.push(project_line(index, project, published, &name, messages));
    }
    let lengths: Vec<u32> = books
        .iter()
        .map(|book| book.utf16.to_utf16(book.text.len() as u32))
        .collect();
    let rebased: Vec<Vec<PackedFinding>> = books
        .iter()
        .zip(published.books())
        .map(|(book, lent)| {
            lent.findings()
                .iter()
                .map(|finding| {
                    PackedFinding::new(
                        book.utf16.to_utf16(finding.from()),
                        book.utf16.to_utf16(finding.to()),
                        finding.book_idx(),
                        finding.kind(),
                        &lengths,
                    )
                    .unwrap()
                })
                .collect()
        })
        .collect();
    for (scope, scope_name) in [(Scope::Book, "book"), (Scope::Project, "project")] {
        for group in group_rows(
            rebased.iter().map(Vec::as_slice),
            CoordinateSpace::Utf16,
            scope,
        ) {
            let key = group.key();
            let rows: Vec<String> = group
                .rows()
                .iter()
                .map(|row| format!("[{},{}]", row.book.get(), row.row))
                .collect();
            let fix = group.fix().map_or_else(
                || "null".to_owned(),
                |deletions| {
                    let each: Vec<String> = deletions
                        .iter()
                        .map(|d| {
                            format!(
                                "{{\"bookIdx\":{},\"from\":{},\"to\":{}}}",
                                d.book.get(),
                                d.from,
                                d.to
                            )
                        })
                        .collect();
                    format!("[{}]", each.join(","))
                },
            );
            out.push(format!(
                "{{\"kind\":\"hygieneGroup\",\"scope\":\"{scope_name}\",\"book\":{},\"class\":\"{}\",\"placement\":\"{}\",\"rows\":[{}],\"fix\":{fix}}}",
                key.book.map_or_else(|| "null".to_owned(), |book| book.get().to_string()),
                key.class.name(),
                key.placement.name(),
                rows.join(","),
            ));
        }
    }
    out
}

fn project_line(
    index: usize,
    project: &ProjectFinding,
    published: &Published,
    name: &dyn Fn(usize) -> String,
    messages: &mut Vec<Message>,
) -> String {
    let full = MessageContext {
        book_count: published.books().len(),
        book_name: Some(name),
        ..MessageContext::default()
    };
    let bare = MessageContext {
        book_count: published.books().len(),
        ..MessageContext::default()
    };
    let message = describe_project(project, &full);
    let bare = describe_project(project, &bare);
    let mut line = format!(
        "{{\"kind\":\"project\",\"index\":{index},\"message\":{},\"group\":{},\"identity\":{}",
        message.to_json(),
        group(classify(&message)),
        json_string(&project_identity(project)),
    );
    if bare != message {
        line.push_str(&format!(",\"bare\":{}", bare.to_json()));
    }
    line.push('}');
    messages.extend([message, bare]);
    line
}

fn assert_lines(name: &str, built: &[String]) {
    let golden = golden(name);
    let held: Vec<&str> = golden.lines().collect();
    for (at, (built, held)) in built.iter().zip(&held).enumerate() {
        assert_eq!(built, held, "{name}.jsonl line {}", at + 1);
    }
    assert_eq!(built.len(), held.len(), "{name}.jsonl line count");
}

fn publish(sous: &mut Expediter<Brigade>, name: &str, messages: &mut Vec<Message>) -> usize {
    let published = sous.refresh().unwrap().clone();
    let books = books(sous, &published);
    let built = lines(&published, &books, messages);
    assert_lines(name, &built);
    built.len()
}

fn moved_knobs() -> JudgingConfig {
    let mut config = JudgingConfig::default();
    config.channels.casing = false;
    config.sentence_start.upper_bp = 9_990;
    config.lengths.proportionality.z_short = 2.0;
    config.lengths.source_copy.enabled = true;
    config
}

fn corpus(messages: &mut Vec<Message>) -> BTreeMap<&'static str, usize> {
    if std::env::var_os("UPDATE_GOLDENS").is_some() {
        panic!(
            "the message goldens are the TypeScript's: run `node galley/tests/messages_goldens.mjs`"
        );
    }
    let mut counts = BTreeMap::new();

    let mut sous = Expediter::new(Brigade::default(), 1 << 20);
    for name in ["GEN", "RUT", "JON"] {
        sous.update(
            format!("books/{name}.usfm").as_str(),
            Role::Target,
            &fixture(&format!("sous/{name}.usfm")),
        )
        .unwrap();
    }
    let references = ["RUT", "JON"].map(|name| {
        (
            format!("ref/{name}.usfm"),
            fixture(&format!("sous/ref/{name}.usfm")),
        )
    });
    for (id, text) in &references {
        sous.update_with(id.as_str(), Role::Reference, Retain::ProductsOnly, text)
            .unwrap();
    }
    counts.insert(
        "fixtures-cold",
        publish(&mut sous, "fixtures-cold", messages),
    );
    sous.update(
        "books/GEN.usfm",
        Role::Target,
        &fixture("sous/GEN-edited.usfm"),
    )
    .unwrap();
    counts.insert(
        "fixtures-edit",
        publish(&mut sous, "fixtures-edit", messages),
    );
    let moved = moved_knobs();
    sous.set_config(((), moved, moved));
    sous.refresh().unwrap();
    for (id, text) in &references {
        sous.update_with(id.as_str(), Role::Reference, Retain::ProductsOnly, text)
            .unwrap();
    }
    counts.insert(
        "fixtures-knobs",
        publish(&mut sous, "fixtures-knobs", messages),
    );

    let mut sous = Expediter::new(Brigade::default(), 1 << 20);
    sous.update("SHP.usfm", Role::Target, &fixture("messages/SHP.usfm"))
        .unwrap();
    counts.insert("shapes", publish(&mut sous, "shapes", messages));

    let dir = manifest().join("../testData/exampleCorpora/en_ulb");
    let mut paths: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|error| panic!("{}: {error}", dir.display()))
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "usfm")
        })
        .collect();
    paths.sort();
    assert_eq!(paths.len(), 66, "{} is a whole-Bible corpus", dir.display());
    let mut sous = Expediter::new(Brigade::default(), 64 << 20);
    for path in &paths {
        let id = path.file_name().unwrap().to_string_lossy().into_owned();
        sous.update(
            id.as_str(),
            Role::Target,
            &std::fs::read_to_string(path).unwrap(),
        )
        .unwrap();
    }
    counts.insert("en_ulb", publish(&mut sous, "en_ulb", messages));

    let path = manifest().join("../corpora/amh.txt");
    let vref = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let mut amh: Vec<(String, String, String)> = Vec::new();
    for line in vref.lines().filter(|line| !line.is_empty()) {
        let (reference, text) = line.split_once('\t').expect("BOOK C:V<TAB>text");
        let (key, cv) = reference.split_once(' ').expect("BOOK C:V");
        let (chapter, verse) = cv.split_once(':').expect("C:V");
        if amh.last().is_none_or(|book| book.0 != key) {
            amh.push((key.to_owned(), format!("\\id {key}\n"), String::new()));
        }
        let book = amh.last_mut().unwrap();
        if book.2 != chapter {
            book.1.push_str(&format!("\\c {chapter}\n\\p\n"));
            book.2 = chapter.to_owned();
        }
        book.1.push_str(&format!("\\v {verse} {text}\n"));
    }
    assert_eq!(amh.len(), 27, "amh.txt is the New Testament");
    let mut sous = Expediter::new(Brigade::default(), 64 << 20);
    for (key, text, _) in &amh {
        sous.update(format!("{key}.usfm").as_str(), Role::Target, text)
            .unwrap();
    }
    counts.insert("amh", publish(&mut sous, "amh", messages));
    counts
}

#[test]
fn every_message_identity_and_group_equals_the_typescripts() {
    let mut messages = Vec::new();
    let counts = corpus(&mut messages);
    assert!(counts.values().all(|count| *count > 0), "{counts:?}");

    let catalog = Catalog::parse(EN_CATALOG).expect("the English catalog parses");
    for message in &messages {
        for tags in [Tags::Keep, Tags::Strip] {
            let (headline, details) = render(message, &catalog, tags)
                .unwrap_or_else(|why| panic!("{}: {why}", message.to_json()));
            assert!(
                !headline.is_empty() && !details.is_empty(),
                "{}",
                message.id
            );
            assert_eq!(
                headline.contains("<g>"),
                tags == Tags::Keep && headline.contains("</g>")
            );
        }
    }
}

fn json_args(args: &[&str]) -> String {
    let each: Vec<String> = args.iter().map(|arg| json_string(arg)).collect();
    format!("[{}]", each.join(","))
}

fn call(name: &str, args: String, value: String) -> String {
    format!("{{\"kind\":\"call\",\"fn\":\"{name}\",\"args\":{args},\"value\":{value}}}")
}

fn site_json(site: &SiteContext<'_>) -> String {
    format!(
        "{{\"verseRef\":{},\"siteText\":{},\"ordinal\":{}}}",
        json_string(site.verse_ref),
        json_string(site.site_text),
        site.ordinal
    )
}

/// Byte offset of UTF-16 unit `at` in `text`.
fn byte_at(text: &str, at: usize) -> usize {
    let mut units = 0;
    for (byte, c) in text.char_indices() {
        if units >= at {
            return byte;
        }
        units += c.len_utf16();
    }
    text.len()
}

#[test]
fn every_fixed_call_and_number_equals_the_typescripts() {
    let golden = golden("cases");
    let mut built = Vec::new();
    for (text, at) in [
        ("them; He", 6),
        ("said, \"Name", 7),
        ("forever.) to", 10),
        ("one. (Two", 6),
        ("said \"Go", 6),
        ("he said,\u{a0}«\u{2003}Go", 12),
        ("\u{1F600}; x", 4),
        ("e\u{301} x", 3),
        ("፣ ቃል", 2),
        ("", 0),
    ] {
        let value = mark_before(text, byte_at(text, at)).map_or_else(
            || "null".to_owned(),
            |mark| {
                format!(
                    "{{\"glyph\":{},\"quoted\":{},\"bracketed\":{}}}",
                    mark.glyph as u32, mark.quoted, mark.bracketed
                )
            },
        );
        built.push(call(
            "markBefore",
            format!("[{},{at}]", json_string(text)),
            value,
        ));
    }
    for (verse, site, at) in [
        ("a a, a", "a", 0),
        ("a a, a", "a", 5),
        ("aaa", "aa", 1),
        ("\u{1F600}x\u{1F600}x", "\u{1F600}x", 3),
        ("abc", "", 2),
    ] {
        built.push(call(
            "ordinalOf",
            format!("[{},{},{at}]", json_string(verse), json_string(site)),
            ordinal_of(verse, site, byte_at(verse, at)).to_string(),
        ));
    }
    for (name, verse_ref, site_text, ordinal) in [
        ("unknown-marker", "GEN 1:1", "\\zqq", 1),
        ("attr-unknown-name", "GEN 1:2", "|nope=\"a:b\"", 0),
        ("verse-gap", "MAT 5:3%", "\\v 5\u{1}", 2),
    ] {
        let site = SiteContext {
            verse_ref,
            site_text,
            ordinal,
        };
        built.push(call(
            "diagnosticIdentityOf",
            format!("[{},{}]", json_string(name), site_json(&site)),
            json_string(&diagnostic_identity_of(name, &site)),
        ));
    }
    for args in [
        &["unknown-marker", "\\zqq"][..],
        &["unknown-marker", "\\+zqq*"],
        &["unknown-marker", "\\+"],
        &["unknown-marker", "\\ x"],
        &["deprecated-marker", "\\pro "],
        &["attr-unknown-name", "|nope=\"x\"", "\\w"],
        &["attr-unknown-name", "|lemma=\"x\" gloss=\"y\"", "\\w"],
        &["attr-unknown-name", "| bare", "\\add"],
        &["attr-unknown-name", "|x-a=\"1\" b = \"a:b\"", "\\w"],
        &["attr-unknown-name", "|a=\"unclosed b=", "\\w"],
        &["attr-unknown-name", "|nope=\"x\""],
        &["verse-gap", "\\v 3"],
    ] {
        built.push(call(
            "diagnosticSubjectIdentity",
            json_args(args),
            opt(diagnostic_subject_identity(
                args[0],
                args[1],
                args.get(2).copied(),
            )),
        ));
    }
    let mut diagnostics = 0;
    for line in golden.lines() {
        if let Some(rest) =
            line.strip_prefix("{\"kind\":\"call\",\"fn\":\"classifyDiagnostic\",\"args\":[\"")
        {
            let name = &rest[..rest.find('"').unwrap()];
            built.push(call(
                "classifyDiagnostic",
                json_args(&[name]),
                group(classify_diagnostic(name)),
            ));
            diagnostics += 1;
        }
    }
    assert!(diagnostics > 50, "every onion diagnostic was read");
    let styles: [(&str, NumberStyle); 4] = [
        ("number", NumberStyle::DECIMAL),
        ("percent", NumberStyle::parse(Some("percent")).unwrap()),
        (
            "::percent .#",
            NumberStyle::parse(Some("::percent .#")).unwrap(),
        ),
        ("::.#", NumberStyle::parse(Some("::.#")).unwrap()),
    ];
    let mut numbers = 0;
    for line in golden.lines() {
        let Some(rest) = line.strip_prefix("{\"kind\":\"number\",\"value\":") else {
            continue;
        };
        let value: f64 = rest[..rest.find(',').unwrap()].parse().unwrap();
        let formatted: Vec<String> = styles
            .iter()
            .map(|(name, style)| {
                format!(
                    "{}:{}",
                    json_string(name),
                    json_string(&format_number(value, style))
                )
            })
            .collect();
        built.push(format!(
            "{{\"kind\":\"number\",\"value\":{},\"string\":{},\"plural\":\"{}\",\"formatted\":{{{}}}}}",
            json_number(value),
            json_string(&json_number(value)),
            english_plural(value),
            formatted.join(",")
        ));
        numbers += 1;
    }
    assert!(numbers > 20, "the number table was read");
    assert_lines("cases", &built);
}

#[test]
fn the_catalog_is_embedded_whole() {
    let catalog = Catalog::parse(EN_CATALOG).unwrap();
    assert!(
        catalog
            .entries()
            .any(|(id, _)| id == "convention.sentenceStart")
    );
    assert!(catalog.entries().any(|(id, _)| id == "group.verses"));
}
