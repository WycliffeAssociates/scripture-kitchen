//! Each source slice under `tests/read/sources/` through its reader, against
//! the goldens in `tests/read/expected/`:
//!
//! ```text
//! sources/uw_tn/   → expected/uw_tn.usfm       the book, as converted
//!                    expected/uw_tn.md         every item's body through notes::markdown
//!                    expected/uw_tn.findings   what the reader could not carry
//! sources/tyndale/ → expected/tyndale.articles.md   each article: key, title, refs, body
//! ```
//!
//! Every book lints with 0 findings (the vocabulary registered), passes
//! `notes::check` and installs into a library, where each item reads back.
//! `UPDATE_GOLDENS=1` rewrites the goldens.

use std::fmt::Write as _;
use std::path::PathBuf;

use tiffin::notes::{self, Scope};
use tiffin::{Container, Library};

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

fn markdown(usfm: &str, fields: &[Option<String>]) -> String {
    let mut out = String::new();
    for (i, item) in notes::items(usfm).into_iter().enumerate() {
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
            ("fields", &fields.get(i).cloned().flatten()),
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

fn source(name: &str) -> (Library, tiffin_prep::Prepared) {
    let container = Container::read(&dir("sources").join(name)).unwrap();
    let read = tiffin_prep::prepare(&container).unwrap();
    assert_eq!(read.notes.books.len(), 1, "{name}: one book, GEN");
    let book = &read.notes.books[0];
    assert_eq!(book.book.to_string(), "GEN");
    let lint = notes::lint(&book.usfm);
    assert!(
        lint.observations.is_empty(),
        "{name}: {:?}",
        lint.observations
    );
    assert_eq!(notes::check::check(&book.usfm), vec![], "{name}");
    golden(&format!("{name}.usfm"), &book.usfm);
    golden(&format!("{name}.md"), &markdown(&book.usfm, &book.fields));
    let mut findings = format!(
        "citations: {}\nbare references: {}\n",
        read.citations, read.bare_references
    );
    for f in &read.findings {
        writeln!(findings, "{}\t{}\t{}", f.kind, f.path, f.detail).unwrap();
    }
    golden(&format!("{name}.findings"), &findings);
    let library = Library::open(tiffin::rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    let installed = library
        .install_notes(name, &read.notes, &container.sha256())
        .unwrap();
    let items = notes::items(&book.usfm);
    assert_eq!(installed.items, items.len());
    let back = library.notes(name).unwrap().at_str("GEN").unwrap();
    assert_eq!(back.len(), items.len());
    for (note, item) in back.iter().zip(&items) {
        assert_eq!(note.usfm, book.usfm[item.body.clone()]);
    }
    (library, read)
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
    let (library, read) = source("tyndale");
    let mut out = String::new();
    for article in &read.notes.articles {
        writeln!(
            out,
            "<!-- {} refs={} further={} fields={} -->\n\n# {}\n\n{}\n",
            article.key,
            reference::format(&article.refs),
            reference::format(&article.further),
            article.fields.as_deref().unwrap_or(""),
            article.title,
            article.markdown()
        )
        .unwrap();
    }
    golden("tyndale.articles.md", &out);
    let notes = library.notes("tyndale").unwrap();
    for article in &read.notes.articles {
        assert_eq!(notes.article(&article.key).unwrap().as_ref(), Some(article));
    }
    let keys = |r: &str| -> Vec<String> {
        notes
            .articles_at_str(r)
            .unwrap()
            .into_iter()
            .map(|l| l.key)
            .collect()
    };
    assert_eq!(keys("GEN 1:28"), ["Blessing", "TheCreation", "AdamAndEve"]);
    assert_eq!(keys("GEN 3:20"), ["AdamAndEve"]);
    assert_eq!(notes.at_str("GEN 1:22").unwrap()[0].id, None);
    let blessing = notes.at_str("GEN 1:22").unwrap();
    assert!(
        blessing
            .iter()
            .any(|n| n.usfm.contains("href=\"article:Blessing\"")),
        "{blessing:?}"
    );
}

fn articles_golden(name: &str, read: &tiffin_prep::Prepared) {
    let mut out = String::new();
    for article in &read.notes.articles {
        writeln!(
            out,
            "<!-- {} refs={} further={} fields={} -->\n\n# {}\n\n{}\n",
            article.key,
            reference::format(&article.refs),
            reference::format(&article.further),
            article.fields.as_deref().unwrap_or(""),
            article.title,
            article.markdown()
        )
        .unwrap();
    }
    for link in &read.notes.links {
        writeln!(
            out,
            "link {} {}:{} {} {} {} → {}",
            link.book,
            link.chapter,
            link.verse,
            link.id.as_deref().unwrap_or("-"),
            link.quote.as_deref().unwrap_or("-"),
            link.occurrence.map_or("-".to_owned(), |o| o.to_string()),
            link.article
        )
        .unwrap();
    }
    let mut findings = String::new();
    for f in &read.findings {
        writeln!(findings, "{}\t{}\t{}", f.kind, f.path, f.detail).unwrap();
    }
    golden(&format!("{name}.articles.md"), &out);
    golden(&format!("{name}.findings"), &findings);
}

#[test]
fn wa_tw_and_uw_twl() {
    let library = Library::open(tiffin::rusqlite::Connection::open_in_memory().unwrap()).unwrap();
    let mut prepared = Vec::new();
    for name in ["wa_tw", "uw_twl"] {
        let container = Container::read(&dir("sources").join(name)).unwrap();
        let read = tiffin_prep::prepare(&container).unwrap();
        assert_eq!(notes::problems(&read.notes), vec![], "{name}");
        articles_golden(name, &read);
        library
            .install_notes(name, &read.notes, &container.sha256())
            .unwrap();
        prepared.push(read);
    }
    let tw = library.notes("wa_tw").unwrap();
    let grace = tw.article("kt/grace").unwrap().unwrap();
    assert_eq!(
        Some(&grace),
        prepared[0]
            .notes
            .articles
            .iter()
            .find(|a| a.key == "kt/grace")
    );
    assert_eq!(
        grace.fields.as_deref(),
        Some(
            r#"{"strongs":["H2580","H2587","H2589","H2603","G5485","G5543"],"forms":["act of grace","generous","grace","gracious","graciously","graciously given"],"related":["generous","gracious","graciously"]}"#
        )
    );
    let abraham = tw.article("names/abraham").unwrap().unwrap();
    assert!(
        abraham
            .usfm
            .contains("href=\"rc://*/tw/dict/bible/names/canaan\"")
    );
    assert_eq!(
        prepared[0].notes.copyright.as_deref(),
        Some("CC BY-SA 4.0. Original work available at https://door43.org/.")
    );
    assert!(
        prepared[1]
            .notes
            .copyright
            .as_deref()
            .unwrap()
            .contains("original work by unfoldingWord")
    );
    let twl = library.notes("uw_twl").unwrap();
    let at: Vec<(String, String)> = twl
        .links_at_str("JHN 3:16")
        .unwrap()
        .into_iter()
        .map(|l| (l.quote.unwrap_or_default(), l.article))
        .collect();
    assert_eq!(at[0], ("ὁ Θεὸς".to_owned(), "kt/god".to_owned()));
    assert!(tw.article(&at[0].1).unwrap().is_some());
    assert_eq!(twl.links_at_str("PSA 3:0").unwrap().len(), 3);
    assert_eq!(tw.links_to("names/abraham").unwrap().len(), 2);
}
