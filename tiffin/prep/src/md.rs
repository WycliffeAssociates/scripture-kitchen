//! Markdown to USFM blocks, the inline markup already written as USFM.
//!
//! ```text
//! # Head                         Heading(1, "Head")
//! A **b** *c* [d](../01/22.md)   Para("A \bd b\bd* \it c\it* \ref d|loc=\"GEN 1:22\"\ref*")
//! * one                          Item(1, "one")
//! 3. three                       Item(1, "3. three")                     the source's number, as text
//!     * two                      Item(2, "two")
//! (See: [[rc://en/ta/man/jit/figs-idiom]])
//!                                Para("(See: \jmp figs-idiom|href=\"rc://en/ta/man/jit/figs-idiom\"\jmp*)")
//! see Exodus 3:14                Para("see \ref Exodus 3:14|loc=\"EXO 3:14\"\ref*")   citations on
//! # Genesis 1 General Notes       Heading(1, "Genesis 1 General Notes")   never in a heading
//! [10:1–32](../10/01.md)          \ref 10:1–32|loc="GEN 10:1-32"\ref*      the text's range, same book
//! ```
//!
//! Each reader lays the blocks out with its own paragraph markers. What has no
//! mapping (tables, images, code, block quotes, raw HTML, rules, hard breaks)
//! keeps its text where it has any and is a [`Finding`].

use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use reference::cite::Finder;
use reference::{Address, Point, Reference};

use super::{Finding, Sink, out};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Block {
    Heading(u8, String),
    Para(String),
    Item(u8, String),
}

impl Block {
    pub(crate) fn content(&self) -> &str {
        match self {
            Block::Heading(_, s) | Block::Para(s) | Block::Item(_, s) => s,
        }
    }
}

/// Where a body came from: `path` names it in findings, `base` is the
/// `book/chapter/verse.md` path its relative links resolve against.
pub(crate) struct Source<'a> {
    pub(crate) path: &'a str,
    pub(crate) base: &'a str,
    pub(crate) cite: Option<&'a Finder<'a>>,
}

pub(crate) fn blocks(markdown: &str, source: &Source<'_>, sink: &mut Sink) -> Vec<Block> {
    let mut walk = Walk {
        source,
        sink,
        blocks: Vec::new(),
        open: None,
        chars: Vec::new(),
        links: Vec::new(),
        pending: String::new(),
        depth: 0,
        numbers: Vec::new(),
        in_item: 0,
    };
    let options = Options::ENABLE_TABLES;
    for event in Parser::new_ext(markdown, options) {
        walk.event(event);
    }
    walk.finish();
    walk.blocks
}

#[derive(Debug)]
enum Open {
    Heading(u8),
    Para,
    Item(u8),
}

struct Walk<'s, 'k> {
    source: &'s Source<'s>,
    sink: &'k mut Sink,
    blocks: Vec<Block>,
    open: Option<(Open, String)>,
    chars: Vec<&'static str>,
    /// Per open link: its marker and attribute, or `None` for a link kept as text.
    links: Vec<Option<(&'static str, String, usize)>>,
    pending: String,
    depth: u8,
    /// Per open list: the next item's number, `None` for a bullet list.
    numbers: Vec<Option<u64>>,
    in_item: u8,
}

impl Walk<'_, '_> {
    fn finding(&mut self, kind: &'static str, detail: &str) {
        self.sink
            .findings
            .push(Finding::new(kind, self.source.path, detail));
    }

    fn event(&mut self, event: Event<'_>) {
        if let Event::Text(text) = &event {
            self.ensure_open();
            self.pending.push_str(text);
            return;
        }
        self.flush();
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Code(code) => {
                self.finding("inline-code", &code);
                self.ensure_open();
                self.pending.push_str(&code);
                self.flush();
            }
            Event::Html(html) | Event::InlineHtml(html) => {
                if !html.trim().is_empty() {
                    self.finding("html", html.trim());
                }
            }
            Event::SoftBreak => self.push(" "),
            Event::HardBreak => {
                self.finding("hard-break", "");
                self.push(" ");
            }
            Event::Rule => self.finding("rule", ""),
            Event::FootnoteReference(name) => self.finding("footnote", &name),
            Event::TaskListMarker(_) => self.finding("task-list", ""),
            Event::InlineMath(m) | Event::DisplayMath(m) => self.finding("math", &m),
            Event::Text(_) => unreachable!(),
        }
    }

    fn start(&mut self, tag: Tag<'_>) {
        match tag {
            Tag::Paragraph => {
                if self.in_item > 0 {
                    if self.open.is_none() {
                        self.begin(Open::Item(self.depth.max(1)));
                    } else {
                        self.push(" ");
                    }
                } else {
                    self.close();
                    self.begin(Open::Para);
                }
            }
            Tag::Heading { level, .. } => {
                self.close();
                self.begin(Open::Heading(level_of(level)));
            }
            Tag::List(start) => {
                self.close();
                self.depth += 1;
                self.numbers.push(start);
            }
            Tag::Item => {
                self.close();
                self.in_item += 1;
                self.begin(Open::Item(self.depth.max(1)));
                if let Some(Some(n)) = self.numbers.last_mut() {
                    let number = format!("{n}. ");
                    *n += 1;
                    self.push(&number);
                }
            }
            Tag::BlockQuote(_) => self.finding("block-quote", ""),
            Tag::CodeBlock(_) => {
                self.finding("code-block", "");
                self.close();
                self.begin(Open::Para);
            }
            Tag::HtmlBlock => {}
            Tag::Table(_) => self.finding("table", ""),
            Tag::TableHead | Tag::TableRow => {
                self.close();
                self.begin(Open::Para);
            }
            Tag::TableCell => {
                if self.open.as_ref().is_some_and(|(_, s)| !s.is_empty()) {
                    self.push("; ");
                }
            }
            Tag::Emphasis => self.open_char("it"),
            Tag::Strong => self.open_char("bd"),
            Tag::Strikethrough | Tag::Superscript | Tag::Subscript => {
                self.finding("unmapped-inline", "")
            }
            Tag::Link { dest_url, .. } => self.open_link(&dest_url),
            Tag::Image { dest_url, .. } => self.finding("image", &dest_url),
            Tag::FootnoteDefinition(name) => self.finding("footnote", &name),
            Tag::DefinitionList
            | Tag::DefinitionListTitle
            | Tag::DefinitionListDefinition
            | Tag::MetadataBlock(_) => self.finding("unmapped-block", ""),
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph => {
                if self.in_item == 0 {
                    self.close();
                }
            }
            TagEnd::Heading(_) | TagEnd::CodeBlock | TagEnd::TableHead | TagEnd::TableRow => {
                self.close()
            }
            TagEnd::List(_) => {
                self.depth = self.depth.saturating_sub(1);
                self.numbers.pop();
            }
            TagEnd::Item => {
                self.close();
                self.in_item = self.in_item.saturating_sub(1);
            }
            TagEnd::Emphasis | TagEnd::Strong => self.close_char(),
            TagEnd::Link => {
                if let Some(Some((marker, mut attr, from))) = self.links.pop() {
                    self.chars.pop();
                    let plus = if self.chars.is_empty() { "" } else { "+" };
                    let text = self
                        .open
                        .as_ref()
                        .map_or(String::new(), |(_, s)| s[from.min(s.len())..].to_owned());
                    if marker == "ref"
                        && let Some(loc) = self.link_range(&text, &attr)
                    {
                        attr = format!("loc=\"{loc}\"");
                    }
                    if self.open.as_ref().is_some_and(|(_, s)| s.len() == from) {
                        let mut text = String::new();
                        out::text(&mut text, attr.split('"').nth(1).unwrap_or(""));
                        self.push(&text);
                    }
                    self.push(&format!("|{attr}\\{plus}{marker}*"));
                }
            }
            _ => {}
        }
    }

    /// A link to a chunk names its first verse; its text may name the range:
    /// `[10:1–32](../10/01.md)` → `GEN 10:1-32`. Taken when the text reads
    /// as one passage of the same book, else `None` and the path stands.
    fn link_range(&mut self, text: &str, attr: &str) -> Option<String> {
        let loc = attr.strip_prefix("loc=\"")?.strip_suffix('"')?;
        let target = *reference::parse(loc).ok()?.first()?;
        let Address::Verses { from: point, .. } = target.address else {
            return None;
        };
        let text = text.replace(['–', '—'], "-");
        let text = text.trim();
        if text.is_empty() || text.contains('\\') {
            return None;
        }
        let hits = self.source.cite.map(|finder| finder.find(text));
        let refs = match hits.as_deref() {
            Some([(_, cited)]) => cited.refs.clone(),
            _ => reference::parse_in(target.book, text).ok()?,
        };
        let [found] = refs[..] else { return None };
        let Address::Verses { from, .. } = found.address else {
            return None;
        };
        if found.book != target.book || found == target {
            return None;
        }
        if from.chapter != point.chapter {
            self.finding("link-text-chapter", &format!("{text} → {loc}"));
        }
        self.sink.link_ranges += 1;
        Some(found.to_string())
    }

    fn open_char(&mut self, marker: &'static str) {
        self.ensure_open();
        let plus = if self.chars.is_empty() { "" } else { "+" };
        self.push(&format!("\\{plus}{marker} "));
        self.chars.push(marker);
    }

    fn close_char(&mut self) {
        if let Some(marker) = self.chars.pop() {
            let plus = if self.chars.is_empty() { "" } else { "+" };
            self.push(&format!("\\{plus}{marker}*"));
        }
    }

    fn open_link(&mut self, dest: &str) {
        let target = if dest.starts_with("rc://")
            || dest.starts_with("http://")
            || dest.starts_with("https://")
        {
            Some(("jmp", format!("href=\"{}\"", href(dest))))
        } else if let Some(loc) = resolve(self.source.base, dest) {
            Some(("ref", format!("loc=\"{loc}\"")))
        } else {
            let kind = if dest.contains(".md") {
                "unresolved-link"
            } else {
                "other-link"
            };
            self.finding(kind, dest);
            None
        };
        let target = target.map(|(marker, attr)| {
            self.open_char(marker);
            let from = self.open.as_ref().map_or(0, |(_, s)| s.len());
            (marker, attr, from)
        });
        self.links.push(target);
    }

    fn ensure_open(&mut self) {
        if self.open.is_none() {
            let open = if self.in_item > 0 {
                Open::Item(self.depth.max(1))
            } else {
                Open::Para
            };
            self.begin(open);
        }
    }

    fn begin(&mut self, open: Open) {
        self.open = Some((open, String::new()));
    }

    fn push(&mut self, s: &str) {
        self.ensure_open();
        if let Some((_, text)) = &mut self.open {
            text.push_str(s);
        }
    }

    fn close(&mut self) {
        self.flush();
        while !self.chars.is_empty() {
            self.close_char();
        }
        self.links.clear();
        if let Some((open, text)) = self.open.take() {
            let text = squeeze(&text);
            if text.is_empty() {
                return;
            }
            self.blocks.push(match open {
                Open::Heading(level) => Block::Heading(level, text),
                Open::Para => Block::Para(text),
                Open::Item(depth) => Block::Item(depth, text),
            });
        }
    }

    fn finish(&mut self) {
        self.close();
    }

    /// Writes buffered text: `[[rc://…]]` links, then citations, then escapes.
    fn flush(&mut self) {
        if self.pending.is_empty() {
            return;
        }
        let text = std::mem::take(&mut self.pending);
        let in_link = !self.links.is_empty();
        let mut out = String::new();
        let mut rest = text.as_str();
        while let Some(at) = rest.find("[[rc://") {
            let Some(len) = rest[at..].find("]]") else {
                break;
            };
            self.plain(&mut out, &rest[..at], in_link);
            let link = &rest[at + 2..at + len];
            let name = link
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap_or(link);
            if in_link {
                out::text(&mut out, name);
            } else {
                let plus = if self.chars.is_empty() { "" } else { "+" };
                out.push_str(&format!("\\{plus}jmp "));
                out::text(&mut out, name);
                out.push_str(&format!("|href=\"{}\"\\{plus}jmp*", href(link)));
            }
            rest = &rest[at + len + 2..];
        }
        self.plain(&mut out, rest, in_link);
        self.push(&out);
    }

    fn plain(&mut self, out: &mut String, text: &str, in_link: bool) {
        let digits = text.bytes().any(|b| b.is_ascii_digit());
        let heading = matches!(self.open, Some((Open::Heading(_), _)));
        let Some(finder) = self.source.cite.filter(|_| !in_link && !heading && digits) else {
            out::text(out, text);
            return;
        };
        let mut at = 0;
        let hits = finder.find(text);
        for (range, cited) in &hits {
            self.bare(&text[at..range.start]);
            out::text(out, &text[at..range.start]);
            let plus = if self.chars.is_empty() { "" } else { "+" };
            out.push_str(&format!("\\{plus}ref "));
            out::text(out, &text[range.clone()]);
            out.push_str(&format!(
                "|loc=\"{}\"\\{plus}ref*",
                reference::format(&cited.refs)
            ));
            at = range.end;
            self.sink.citations += 1;
        }
        self.bare(&text[at..]);
        out::text(out, &text[at..]);
    }

    /// Counts `1:6`-shaped references no citation took: they name no book.
    fn bare(&mut self, text: &str) {
        let bytes = text.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i].is_ascii_digit() && (i == 0 || !bytes[i - 1].is_ascii_alphanumeric()) {
                let mut j = i;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                if j + 1 < bytes.len() && bytes[j] == b':' && bytes[j + 1].is_ascii_digit() {
                    let mut k = j + 1;
                    while k < bytes.len() && (bytes[k].is_ascii_digit() || bytes[k] == b'-') {
                        k += 1;
                    }
                    self.sink.bare_references += 1;
                    i = k;
                    continue;
                }
                i = j;
                continue;
            }
            i += 1;
        }
    }
}

fn level_of(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

fn href(dest: &str) -> String {
    dest.replace(['"', '\\', '|', ' '], "")
}

/// Whitespace runs to one space, trimmed.
fn squeeze(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A relative `.md` link, against the `book/chapter/verse.md` it sits in:
///
/// ```text
/// gen/01/28.md + ../01/22.md         → GEN 1:22
/// gen/01/01.md + ../../psa/033/006.md → PSA 33:6
/// gen/01/intro.md + ../02/intro.md   → GEN 2
/// gen/01/intro.md + ../front/intro.md → GEN 0
/// ```
pub(crate) fn resolve(base: &str, dest: &str) -> Option<String> {
    let dest = dest.split('#').next()?;
    if dest.is_empty() || dest.contains("://") || dest.starts_with('/') {
        return None;
    }
    let mut parts: Vec<&str> = base.split('/').collect();
    parts.pop();
    for segment in dest.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    let [book, chapter, file] = parts[..] else {
        return None;
    };
    let book = mise::books::upper3(book.as_bytes()).filter(|_| book.len() == 3)?;
    let book = canon::book(book.into())?.code;
    let file = file.strip_suffix(".md")?;
    let address = match (chapter, file) {
        ("front", "intro") => Address::Intro,
        (chapter, "intro") => {
            let chapter = chapter.parse().ok().filter(|&c| c > 0)?;
            Address::Chapters {
                from: chapter,
                to: chapter,
            }
        }
        (chapter, verse) => {
            let point = Point::verse(chapter.parse().ok()?, verse.parse().ok()?);
            Address::Verses {
                from: point,
                to: point,
            }
        }
    };
    Some(Reference { book, address }.to_string())
}

/// A book's introduction: `#` → `\imt1`, `##` → `\is1`, deeper → `\is2`,
/// paragraphs → `\ip`, list items → `\ili1`/`\ili2`.
pub(crate) fn book_intro(blocks: &[Block], out: &mut String) {
    for block in blocks {
        let marker = match block {
            Block::Heading(1, _) => "imt1",
            Block::Heading(2, _) => "is1",
            Block::Heading(..) => "is2",
            Block::Para(_) => "ip",
            Block::Item(1, _) => "ili1",
            Block::Item(..) => "ili2",
        };
        out::line(out, marker, block.content());
    }
}

/// A chapter's introduction. onion's lint reads `\is` and `\ili` after `\c`
/// as out of band, so it takes the body's headings and lists:
/// `#` → `\s1`, `##` → `\s2`, deeper → `\s3`, `\p`, `\li1`…`\li4`.
pub(crate) fn chapter_intro(blocks: &[Block], out: &mut String) {
    for block in blocks {
        let marker = match block {
            Block::Heading(level, _) => ["s1", "s2", "s3"][usize::from((*level).clamp(1, 3) - 1)],
            Block::Para(_) => "p",
            Block::Item(depth, _) => list(*depth),
        };
        out::line(out, marker, block.content());
    }
}

/// A note's body: `\p`, `\li1`…`\li4`; a heading inside a note is `\s2`…`\s3`.
pub(crate) fn note(blocks: &[Block], out: &mut String) {
    for block in blocks {
        let marker = match block {
            Block::Heading(level, _) if *level <= 2 => "s2",
            Block::Heading(..) => "s3",
            Block::Para(_) => "p",
            Block::Item(depth, _) => list(*depth),
        };
        out::line(out, marker, block.content());
    }
}

fn list(depth: u8) -> &'static str {
    ["li1", "li2", "li3", "li4"][usize::from(depth.clamp(1, 4) - 1)]
}
