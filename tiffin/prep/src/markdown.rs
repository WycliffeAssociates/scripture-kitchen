//! Notes and questions as a folder of markdown chunks.
//!
//! ```text
//! gen/front/intro.md       the book intro
//! gen/01/intro.md          chapter 1's intro; gen/01/index.md (a tW list) follows it
//! gen/01/28.md             verses 28-29: there is no 29.md, the next file is 30.md
//! gen/01/31.md             verse 31 to the chapter's end (canon's eng, then org)
//!
//! # Be fruitful, and multiply      \p \v 28
//!                                  \zitem-s |x-to="29"\*
//! God told the man …               \zh Be fruitful, and multiply
//!                                  \p God told the man …
//!                                  \zitem-e\*
//! ```
//!
//! For questions each `#` is a `\zquestion` and what follows it `\zanswer`s.
//! In notes, citations in the text become `\ref`s (`reference::find_citations`).

use std::collections::BTreeMap;

use mise::books::BookKey;
use reference::Catalogue;

use super::md::{self, Block, Source};
use super::out::{self, BookOut};
use super::{Error, Finding, Kind, Sink, last_verse};

#[derive(Default)]
struct Chapter<'a> {
    intro: Vec<(&'a str, &'a [u8])>,
    verses: BTreeMap<u16, (&'a str, &'a [u8])>,
}

/// `files` are relative to the book's folder (`01/28.md`), `folder` is that
/// folder inside the container (`gen`).
pub(crate) fn read(
    book: BookKey,
    title: &str,
    kind: Kind,
    folder: &str,
    files: &[(&str, &[u8])],
    sink: &mut Sink,
) -> Result<String, Error> {
    static ENGLISH: std::sync::OnceLock<Catalogue> = std::sync::OnceLock::new();
    let catalogue = (kind == Kind::Notes).then(|| ENGLISH.get_or_init(Catalogue::english));
    let mut out = BookOut::default();
    let mut chapters: BTreeMap<u16, Chapter<'_>> = BTreeMap::new();
    let mut front = Vec::new();
    for &(name, bytes) in files {
        let parts: Vec<&str> = name.split('/').collect();
        let number = |s: &str| s.strip_suffix(".md").unwrap_or("x").parse::<u16>().ok();
        match parts[..] {
            ["front", "intro.md"] => front.push((name, bytes)),
            [chapter, file] if chapter.parse::<u16>().is_ok() => {
                let entry = chapters.entry(chapter.parse().unwrap_or(0)).or_default();
                match file {
                    "intro.md" => entry.intro.insert(0, (name, bytes)),
                    "index.md" => entry.intro.push((name, bytes)),
                    file if number(file).is_some() => {
                        entry
                            .verses
                            .insert(number(file).unwrap_or(0), (name, bytes));
                    }
                    _ => sink.findings.push(Finding::new(
                        "unkept-file",
                        &format!("{folder}/{name}"),
                        "",
                    )),
                }
            }
            _ => sink
                .findings
                .push(Finding::new("unkept-file", &format!("{folder}/{name}"), "")),
        }
    }
    let slug = folder.rsplit('/').next().unwrap_or(folder);
    let blocks = |name: &str, bytes: &[u8], sink: &mut Sink| -> Result<Vec<Block>, Error> {
        let path = format!("{folder}/{name}");
        let text = std::str::from_utf8(bytes).map_err(|_| Error::NotUtf8(path.clone()))?;
        Ok(md::blocks(
            text,
            &Source {
                path: &path,
                base: &format!("{slug}/{name}"),
                cite: catalogue,
            },
            sink,
        ))
    };
    for (name, bytes) in front {
        md::book_intro(&blocks(name, bytes, sink)?, &mut out.intro);
    }
    for (&chapter, files) in &chapters {
        for &(name, bytes) in &files.intro {
            md::chapter_intro(&blocks(name, bytes, sink)?, &mut out.chapter(chapter).intro);
        }
        let verses: Vec<u16> = files.verses.keys().copied().collect();
        let ends = ends(book, chapter, &verses);
        for (&(name, bytes), (verse, to)) in files.verses.values().zip(ends) {
            let to = to.map(|to| (chapter, to));
            for (heading, body) in items(kind, &blocks(name, bytes, sink)?) {
                out.item(chapter, verse, to, Vec::new(), {
                    let mut text = String::new();
                    if let Some(heading) = heading {
                        out::line(&mut text, heading.0, &heading.1);
                    }
                    text.push_str(&body);
                    text
                });
            }
        }
    }
    Ok(out.write(book, title))
}

type Heading = Option<(&'static str, String)>;

/// A chunk's blocks split into items at each top heading.
fn items(kind: Kind, blocks: &[Block]) -> Vec<(Heading, String)> {
    let mut items: Vec<(Heading, Vec<Block>)> = Vec::new();
    for block in blocks {
        match block {
            Block::Heading(1, text) => {
                let marker = match kind {
                    Kind::Notes => "zh",
                    Kind::Questions => "zquestion",
                };
                items.push((Some((marker, text.clone())), Vec::new()));
            }
            other => match items.last_mut() {
                Some((_, body)) => body.push(other.clone()),
                None => items.push((None, vec![other.clone()])),
            },
        }
    }
    items
        .into_iter()
        .map(|(heading, body)| {
            let mut text = String::new();
            match kind {
                Kind::Notes => md::note(&body, &mut text),
                Kind::Questions => {
                    for block in &body {
                        out::line(&mut text, "zanswer", block.content());
                    }
                }
            }
            (heading, text)
        })
        .collect()
}

/// Each chunk's first and last verse: up to the next chunk, the last one to
/// the chapter's end.
pub(crate) fn ends(book: BookKey, chapter: u16, verses: &[u16]) -> Vec<(u16, Option<u16>)> {
    verses
        .iter()
        .enumerate()
        .map(|(i, &verse)| {
            let to = match verses.get(i + 1) {
                Some(next) => Some(next - 1),
                None => last_verse(book, chapter),
            };
            (verse, to)
        })
        .collect()
}
