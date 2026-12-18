//! Each source slice under `tests/read/sources/` through its reader, against
//! the goldens in `tests/read/expected/`:
//!
//! ```text
//! sources/uw_tn/   → expected/uw_tn.usfm       the book, as converted
//!                    expected/uw_tn.md         every item's body through notes::markdown
//!                    expected/uw_tn.findings   what the reader could not carry
//! ```
//!
//! Every book lints with 0 findings (the vocabulary registered) and passes
//! `read::check`. `UPDATE_GOLDENS=1` rewrites the goldens.

use std::fmt::Write as _;
use std::path::PathBuf;

use tiffin::Container;
use tiffin::notes::{self, Scope};
use tiffin::read;

fn dir(rest: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/read")
        .join(rest)
}

fn golden(name: &str, actual: &str) {
    let path = dir("expected").join(name);
    if std::env::var_os("UPDATE_GOLDENS").is_some() {
        std::fs::write(&path, actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e}; run with UPDATE_GOLDENS=1", path.display()));
    assert!(
        expected == actual,
        "{name} differs from its golden; run with UPDATE_GOLDENS=1 and diff"
    );
}

fn markdown(usfm: &str) -> String {
    let mut out = String::new();
    for item in notes::items(usfm) {
        let at = match item.scope {
            Scope::BookIntro => "book intro".to_owned(),
            Scope::ChapterIntro => format!("{} intro", item.chapter),
            Scope::Verse => match item.to {
                Some((c, v)) if c == item.chapter => format!("{}:{}-{v}", item.chapter, item.verse),
                Some((c, v)) => format!("{}:{}-{c}:{v}", item.chapter, item.verse),
                None => format!("{}:{}", item.chapter, item.verse),
            },
        };
        let mut head = format!("<!-- {at}");
        for (key, value) in [
            ("id", &item.id),
            ("quote", &item.quote),
            ("occurrence", &item.occurrence),
            ("support", &item.support),
        ] {
            if let Some(value) = value {
                write!(head, " {key}={value}").unwrap();
            }
        }
        writeln!(out, "{head} -->\n").unwrap();
        if let Some(heading) = &item.heading {
            writeln!(out, "# {heading}\n").unwrap();
        }
        let body = notes::markdown(&usfm[item.body.clone()]);
        if !body.is_empty() {
            writeln!(out, "{body}\n").unwrap();
        }
    }
    out
}

fn source(name: &str) {
    let container = Container::read(&dir("sources").join(name)).unwrap();
    let read = read::read(&container).unwrap();
    assert_eq!(read.books.len(), 1, "{name}: one book, GEN");
    let book = &read.books[0];
    assert_eq!(book.book.to_string(), "GEN");
    let lint = notes::lint(&book.usfm);
    assert!(
        lint.observations.is_empty(),
        "{name}: {:?}",
        lint.observations
    );
    assert_eq!(read::check::check(&book.usfm), vec![], "{name}");
    golden(&format!("{name}.usfm"), &book.usfm);
    golden(&format!("{name}.md"), &markdown(&book.usfm));
    let mut findings = format!(
        "citations: {}\nbare references: {}\n",
        read.citations, read.bare_references
    );
    for f in &read.findings {
        writeln!(findings, "{}\t{}\t{}", f.kind, f.path, f.detail).unwrap();
    }
    golden(&format!("{name}.findings"), &findings);
}

#[test]
fn uw_tn() {
    source("uw_tn");
}

#[test]
fn uw_tn_9col() {
    source("uw_tn_9col");
}

#[test]
fn uw_tq() {
    source("uw_tq");
}

#[test]
fn md_tq() {
    source("md_tq");
}

#[test]
fn wa_tn() {
    source("wa_tn");
}

#[test]
fn tyndale() {
    source("tyndale");
}
