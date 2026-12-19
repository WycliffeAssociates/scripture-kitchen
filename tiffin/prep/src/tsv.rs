//! unfoldingWord's TSVs, picked by the header row.
//!
//! ```text
//! Reference ID Tags SupportReference Quote Occurrence Note         7-column notes, `\n` breaks
//! Reference ID Tags Quote Occurrence Question Response              7-column questions
//! Book Chapter Verse ID SupportReference OrigQuote Occurrence GLQuote OccurrenceNote
//!                                                                    9-column notes, `<br>` breaks
//!
//! 1:3-5  kxuq  …  rc://*/ta/man/translate/writing-quotations  וַ⁠יֹּ֥אמֶר  1  What God says…
//!   → \p \v 3
//!     \zitem-s |x-id="kxuq" x-quote="וַ⁠יֹּ֥אמֶר" x-occurrence="1" x-support="rc://…" x-to="5"\*
//!     \p What God says…
//!     \zitem-e\*
//! GEN 1 3 d7qw figs-imperative … Let there be light  This is a command.
//!   → x-support="rc://*/ta/man/translate/figs-imperative", \zh Let there be light
//! 1:1 i4zd … What did God create?  God created the heavens and the earth.
//!   → \zquestion What did God create? \zanswer God created the heavens and the earth.
//! front:intro, 1:intro → the book's and chapter 1's introductions
//! Tags keyterm         → fields {"Tags":"keyterm"}, beside the item
//! … Note MaculaIds Status  columns past a known header → fields {"Tags":…,"MaculaIds":…,"Status":…}
//! ```

use mise::books::BookKey;
use reference::Address;

use super::md::{self, Block, Source};
use super::out::{self, BookOut};
use super::{Error, Finding, Sink};
use tiffin::notes::Book;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Variant {
    Notes7,
    Questions7,
    Notes9,
}

const NOTES7: &str = "Reference\tID\tTags\tSupportReference\tQuote\tOccurrence\tNote";
const QUESTIONS7: &str = "Reference\tID\tTags\tQuote\tOccurrence\tQuestion\tResponse";
const NOTES9: &str =
    "Book\tChapter\tVerse\tID\tSupportReference\tOrigQuote\tOccurrence\tGLQuote\tOccurrenceNote";

#[cfg(test)]
pub(crate) fn variant(header: &str) -> Option<Variant> {
    columns(header).map(|(variant, _)| variant)
}

/// The variant, and the names of the columns after its own, in file order.
/// An extra column without a name, or a name the header already has, refuses it.
fn columns(header: &str) -> Option<(Variant, Vec<String>)> {
    let header = header.trim_start_matches('\u{feff}').trim_end();
    let names: Vec<&str> = header.split('\t').collect();
    let (variant, width) = [
        (Variant::Notes7, NOTES7),
        (Variant::Questions7, QUESTIONS7),
        (Variant::Notes9, NOTES9),
    ]
    .into_iter()
    .map(|(variant, known)| (variant, known.split('\t').collect::<Vec<_>>()))
    .find(|(_, known)| names.starts_with(known))
    .map(|(variant, known)| (variant, known.len()))?;
    let mut extra: Vec<String> = Vec::new();
    for (i, name) in names.iter().enumerate().skip(width) {
        let name = name.trim();
        if name.is_empty() || names[..i].iter().any(|n| n.trim() == name) {
            return None;
        }
        extra.push(name.to_owned());
    }
    Some((variant, extra))
}

fn width(variant: Variant) -> usize {
    match variant {
        Variant::Notes9 => 9,
        Variant::Notes7 | Variant::Questions7 => 7,
    }
}

#[derive(Default)]
struct Row<'a> {
    reference: String,
    id: &'a str,
    tags: &'a str,
    support: String,
    quote: &'a str,
    occurrence: &'a str,
    heading: &'a str,
    note: &'a str,
    question: &'a str,
    response: &'a str,
}

pub(crate) fn read(
    book: BookKey,
    title: &str,
    path: &str,
    text: &str,
    sink: &mut Sink,
) -> Result<Book, Error> {
    let mut lines = text.lines();
    let header = lines.next().unwrap_or("");
    let (variant, extra) = columns(header).ok_or_else(|| Error::Header {
        path: path.to_owned(),
        header: header.to_owned(),
    })?;
    let mut out = BookOut::default();
    let slug = book.to_string().to_lowercase();
    for (n, line) in lines.enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let at = format!("{path}:{}", n + 2);
        let cells: Vec<&str> = line.split('\t').collect();
        let cell = |i: usize| cells.get(i).copied().unwrap_or("").trim();
        let extras: Vec<(&str, &str)> = extra
            .iter()
            .enumerate()
            .map(|(i, name)| (name.as_str(), cell(width(variant) + i)))
            .collect();
        let row = match variant {
            Variant::Notes7 => Row {
                reference: cell(0).to_owned(),
                id: cell(1),
                tags: cell(2),
                support: cell(3).to_owned(),
                quote: cell(4),
                occurrence: cell(5),
                note: cell(6),
                ..Row::default()
            },
            Variant::Questions7 => Row {
                reference: cell(0).to_owned(),
                id: cell(1),
                tags: cell(2),
                quote: cell(3),
                occurrence: cell(4),
                question: cell(5),
                response: cell(6),
                ..Row::default()
            },
            Variant::Notes9 => Row {
                reference: format!("{}:{}", cell(1), cell(2)),
                id: cell(3),
                support: match cell(4) {
                    "" => String::new(),
                    slug if slug.contains("://") => slug.to_owned(),
                    slug => format!("rc://*/ta/man/translate/{slug}"),
                },
                quote: cell(5),
                occurrence: cell(6),
                heading: cell(7),
                note: cell(8),
                ..Row::default()
            },
        };
        let refs = match reference::parse_helps(book, &row.reference) {
            Ok(refs) => refs,
            Err(error) => {
                sink.findings.push(Finding::new(
                    "bad-reference",
                    &at,
                    &format!("{} ({})", row.reference, error.kind.as_str()),
                ));
                continue;
            }
        };
        if refs.len() > 1 {
            sink.findings
                .push(Finding::new("reference-list", &at, &row.reference));
        }
        let first = refs[0].address;
        let last = refs[refs.len() - 1].address;
        let intro = row.reference.ends_with("intro");
        match (first, last) {
            (Address::Intro, _) => {
                let blocks = blocks(row.note, &at, &format!("{slug}/front/intro.md"), sink);
                md::book_intro(&blocks, &mut out.intro);
            }
            (Address::Verses { from, .. }, _) if intro => {
                let base = format!("{slug}/{:02}/intro.md", from.chapter);
                let blocks = blocks(row.note, &at, &base, sink);
                md::chapter_intro(&blocks, &mut out.chapter(from.chapter).intro);
            }
            (Address::Verses { from, .. }, Address::Verses { to, .. }) => {
                let base = format!("{slug}/{:02}/{:02}.md", from.chapter, from.verse);
                if from.segment.is_some() || to.segment.is_some() {
                    sink.findings
                        .push(Finding::new("verse-part", &at, &row.reference));
                }
                let mut body = String::new();
                if !row.heading.is_empty() {
                    out::line(&mut body, "zh", &inline(row.heading, &at, &base, sink));
                }
                match variant {
                    Variant::Questions7 => {
                        out::line(
                            &mut body,
                            "zquestion",
                            &inline(row.question, &at, &base, sink),
                        );
                        for block in blocks(row.response, &at, &base, sink) {
                            out::line(&mut body, "zanswer", block.content());
                        }
                    }
                    _ => md::note(&blocks(row.note, &at, &base, sink), &mut body),
                }
                let quote = out::attr_value(row.quote, &at, &mut sink.findings);
                let occurrence = if quote.is_empty() {
                    String::new()
                } else {
                    out::attr_value(row.occurrence, &at, &mut sink.findings)
                };
                let attrs = vec![
                    ("x-id", out::attr_value(row.id, &at, &mut sink.findings)),
                    ("x-quote", quote),
                    ("x-occurrence", occurrence),
                    (
                        "x-support",
                        out::attr_value(&row.support, &at, &mut sink.findings),
                    ),
                ];
                out.item(
                    from.chapter,
                    from.verse,
                    Some((to.chapter, to.verse)),
                    attrs,
                    body,
                    out::json(&[&[("Tags", row.tags)][..], &extras].concat()),
                );
            }
            _ => sink
                .findings
                .push(Finding::new("chapter-reference", &at, &row.reference)),
        }
    }
    Ok(out.finish(book, title))
}

fn blocks(cell: &str, path: &str, base: &str, sink: &mut Sink) -> Vec<Block> {
    let markdown = cell.replace("\\n", "\n\n").replace("<br>", "\n\n");
    md::blocks(
        &markdown,
        &Source {
            path,
            base,
            cite: None,
        },
        sink,
    )
}

fn inline(cell: &str, path: &str, base: &str, sink: &mut Sink) -> String {
    blocks(cell, path, base, sink)
        .iter()
        .map(Block::content)
        .collect::<Vec<_>>()
        .join(" ")
}
