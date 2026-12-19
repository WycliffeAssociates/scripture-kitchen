//! The `tiffin` binary over a library file: BSB John, Romans and Jude (`en_bsb`)
//! and a notes-only commentary on John 1:1 (`jhn_commentary`).

use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use tiffin::notes::{Book, Parts};
use tiffin::{Container, Library};

const JHN_NOTES: &str = "\\id JHN Notes\n\\c 1\n\\p \\v 1\n\
\\zitem-s |x-id=\"kq7m\" x-quote=\"Ἐν ἀρχῇ\" x-occurrence=\"1\"\\*\n\\p Where Scripture begins.\n\\zitem-e\\*\n\
\\zitem-s |x-id=\"b8tx\" x-quote=\"ὁ λόγος\" x-occurrence=\"2\"\\*\n\\p θεὸς comes first and has no article: it says what the Word is (ὁ λόγος, with the article, is the subject).\n\\zitem-e\\*\n";

/// A library file for one test, removed when the test ends.
struct Lib(PathBuf);

impl Drop for Lib {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn library() -> Lib {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "tiffin-cli-{}-{}.sqlite",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_file(&path);
    let library = Library::open(tiffin::rusqlite::Connection::open(&path).unwrap()).unwrap();
    let dir = format!(
        "{}/../testData/exampleCorpora/examples.bsb",
        env!("CARGO_MANIFEST_DIR")
    );
    let files = [
        "44JHNBSB.usfm",
        "46ROMBSB.usfm",
        "66JUDBSB.usfm",
        "metadata.json",
        "Settings.xml",
    ]
    .map(|name| {
        (
            name.to_owned(),
            std::fs::read(format!("{dir}/{name}")).unwrap(),
        )
    });
    library
        .install("en_bsb", &Container::new(files.to_vec()), "c0ffee")
        .unwrap();
    let parts = Parts {
        title: Some("Commentary".into()),
        language: Some("en".into()),
        books: vec![Book {
            book: reference::BookKey::new(*b"JHN"),
            usfm: JHN_NOTES.into(),
            fields: vec![Some("{\"Status\":\"draft\"}".into()), None],
        }],
        ..Parts::default()
    };
    library
        .install_notes("jhn_commentary", &parts, "c0ffee")
        .unwrap();
    Lib(path)
}

struct Run {
    out: String,
    err: String,
    ok: bool,
}

fn tiffin(lib: &Lib, args: &[&str]) -> Run {
    let lib = lib.0.to_str().unwrap();
    let args: Vec<&str> = args
        .iter()
        .map(|a| if *a == "LIB" { lib } else { a })
        .collect();
    let output = Command::new(env!("CARGO_BIN_EXE_tiffin"))
        .args(&args)
        .output()
        .unwrap();
    Run {
        out: String::from_utf8(output.stdout).unwrap(),
        err: String::from_utf8(output.stderr).unwrap(),
        ok: output.status.success(),
    }
}

fn ok(lib: &Lib, args: &[&str]) -> String {
    let run = tiffin(lib, args);
    assert!(run.ok, "{args:?}: {}", run.err);
    run.out
}

fn fails(lib: &Lib, args: &[&str]) -> String {
    let run = tiffin(lib, args);
    assert!(!run.ok, "{args:?} should fail: {}", run.out);
    run.err
}

#[test]
fn a_notes_header_shows_the_quote_and_an_occurrence_other_than_1() {
    let lib = library();
    let out = ok(&lib, &["notes", "LIB", "jhn_commentary", "JHN 1:1"]);
    let heads: Vec<&str> = out.lines().filter(|l| l.starts_with("## ")).collect();
    assert_eq!(
        heads,
        [
            "## JHN 1:1  kq7m  “Ἐν ἀρχῇ”  {\"Status\":\"draft\"}",
            "## JHN 1:1  b8tx  “ὁ λόγος” occurrence 2",
        ]
    );
}

#[test]
fn errors_are_sentences_and_exit_non_zero() {
    let lib = library();
    let run = tiffin(&lib, &["passage", "LIB", "en_bsb", "JHN 3:99", "--text"]);
    assert!(!run.ok);
    assert_eq!(
        run.err,
        "tiffin: en_bsb has no verse JHN 3:99 (JHN 3 ends at 36)\n"
    );
    let run = tiffin(&lib, &["passage", "LIB", "en_bsb", "JHN 3:36-40", "--text"]);
    assert!(!run.ok);
    assert!(
        run.out.starts_with("Whoever believes in the Son"),
        "{}",
        run.out
    );
    assert_eq!(
        run.err,
        "tiffin: en_bsb has no verses JHN 3:37-40 (JHN 3 ends at 36)\n"
    );
    assert_eq!(
        fails(&lib, &["passage", "LIB", "en_bsb", "JHN 22", "--text"]),
        "tiffin: en_bsb has no JHN 22 (JHN has 21 chapters)\n"
    );
    assert_eq!(
        fails(&lib, &["passage", "LIB", "en_bsb", "TOB 1:1", "--text"]),
        "tiffin: en_bsb has no TOB\n"
    );
    assert_eq!(
        fails(&lib, &["passage", "LIB", "en_bsb", "xyz 1:1"]),
        "tiffin: can't read reference 'xyz 1:1'\n"
    );
    assert_eq!(
        fails(&lib, &["passage", "LIB", "asv", "JHN 3:16"]),
        "tiffin: no resource is installed as asv\n"
    );
}

#[test]
fn references_read_as_a_person_writes_them() {
    let lib = library();
    let want = ok(&lib, &["passage", "LIB", "en_bsb", "JHN 3:16", "--text"]);
    assert!(want.starts_with("For God so loved the world"), "{want}");
    for spelling in [
        &["John 3:16"][..],
        &["Jn 3.16"],
        &["jhn 3:16"],
        &["JHN", "3:16"],
        &["John", "3:16"],
    ] {
        let args = [&["passage", "LIB", "en_bsb"][..], spelling, &["--text"]].concat();
        assert_eq!(ok(&lib, &args), want, "{spelling:?}");
    }
}

#[test]
fn text_takes_its_preset_with_or_without_equals() {
    let lib = library();
    let equals = ok(
        &lib,
        &["passage", "LIB", "en_bsb", "JHN 3:16", "--text=reader"],
    );
    assert_eq!(
        ok(
            &lib,
            &["passage", "LIB", "en_bsb", "JHN 3:16", "--text", "reader"]
        ),
        equals
    );
    assert_eq!(
        ok(
            &lib,
            &["passage", "LIB", "en_bsb", "--text", "reader", "JHN 3:16"]
        ),
        equals
    );
    assert_ne!(
        ok(
            &lib,
            &["passage", "LIB", "en_bsb", "JHN 3:16", "--text", "all"]
        ),
        equals
    );
}

#[test]
fn verses_prints_one_line_per_verse() {
    let lib = library();
    assert_eq!(
        ok(
            &lib,
            &["passage", "LIB", "en_bsb", "JHN 3:16-17", "--verses"]
        ),
        "JHN 3:16\tFor God so loved the world that He gave His one and only Son, that everyone who believes in Him shall not perish but have eternal life.\n\
         JHN 3:17\tFor God did not send His Son into the world to condemn the world, but to save the world through Him.\n"
    );
    let jude = ok(&lib, &["passage", "LIB", "en_bsb", "JUD", "--verses"]);
    assert_eq!(jude.lines().count(), 25);
    assert!(jude.starts_with("JUD 1:1\tJude, a servant"), "{jude}");
}

#[test]
fn search_takes_plain_words_unless_fts_is_asked_for() {
    let lib = library();
    let out = ok(&lib, &["search", "LIB", "en_bsb", "born-again"]);
    assert!(
        out.contains("JHN 3:3\t") && out.contains("[born again]"),
        "{out}"
    );
    let words = ok(&lib, &["search", "LIB", "en_bsb", "born", "again"]);
    assert!(words.contains("JHN 3:3\t"), "{words}");
    let run = tiffin(&lib, &["search", "LIB", "en_bsb", "don't"]);
    assert!(run.ok, "{}", run.err);
    let run = tiffin(&lib, &["search", "LIB", "en_bsb", "Melchizedek"]);
    assert!(run.ok && run.out.is_empty());
    assert_eq!(run.err, "no matches\n");
    let fts = ok(
        &lib,
        &["search", "LIB", "en_bsb", "born NOT again", "--fts"],
    );
    assert!(!fts.contains("JHN 3:3\t"), "{fts}");
    assert!(fails(&lib, &["search", "LIB", "en_bsb", "born NOT", "--fts"]).starts_with("tiffin: "));
    assert_eq!(
        fails(&lib, &["search", "LIB", "en_bsb", "grace", "--limit", "x"]),
        "tiffin: --limit wants a number, not 'x'\n"
    );
}

#[test]
fn search_on_notes_searches_the_notes() {
    let lib = library();
    let out = ok(&lib, &["search", "LIB", "jhn_commentary", "article"]);
    assert_eq!(
        out,
        "## JHN 1:1  b8tx  “ὁ λόγος” occurrence 2\n…comes first and has no [article]: it says what the Word is…\n\n"
    );
    assert_eq!(
        ok(
            &lib,
            &[
                "notes",
                "LIB",
                "jhn_commentary",
                "--search",
                "article",
                "--limit",
                "1"
            ]
        ),
        out
    );
}

#[test]
fn list_and_book() {
    let lib = library();
    assert_eq!(
        ok(&lib, &["list", "LIB"]),
        "id\tkind\ttitle\tlanguage\tbooks\n\
         en_bsb\tbible\tBerean Standard Bible\ten\t3\n\
         jhn_commentary\tnotes\tCommentary\ten\t1\n"
    );
    let jude = ok(&lib, &["book", "LIB", "en_bsb", "Jude"]);
    assert!(jude.starts_with("\\id JUD"), "{jude}");
    assert!(jude.contains("\\v 25 "), "{jude}");
    assert_eq!(
        fails(&lib, &["book", "LIB", "en_bsb", "GEN"]),
        "tiffin: en_bsb has no GEN\n"
    );
}

#[test]
fn sql_json_has_real_nulls_and_newlines() {
    let lib = library();
    let out = ok(
        &lib,
        &[
            "sql",
            "LIB",
            "SELECT id, versification, 'a\nb' AS two, 3 AS n FROM v1_resources ORDER BY id",
            "--json",
        ],
    );
    assert!(
        out.starts_with("[\n  {\"id\": \"en_bsb\", \"versification\""),
        "{out}"
    );
    let rows: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(
        rows,
        serde_json::json!([
            {"id": "en_bsb", "versification": "eng", "two": "a\nb", "n": 3},
            {"id": "jhn_commentary", "versification": null, "two": "a\nb", "n": 3},
        ])
    );
    let tsv = ok(&lib, &["sql", "LIB", "SELECT 'a\nb' AS two, NULL AS none"]);
    assert_eq!(tsv, "two\tnone\na\\nb\tNULL\n");
}

#[test]
fn version_and_help() {
    let lib = library();
    assert_eq!(
        ok(&lib, &["--version"]),
        format!("tiffin {}\n", env!("CARGO_PKG_VERSION"))
    );
    assert!(ok(&lib, &["--help"]).contains("tiffin sql lib.sqlite \"SELECT * FROM readme\""));
}
