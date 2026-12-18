//! A notes book back out: its items, and each body as markdown, HTML or text.
//!
//! ```text
//! \c 1
//! \s1 Genesis 1 General Notes              Item { scope: ChapterIntro, chapter: 1, .. }
//! \p \v 3
//! \zitem-s |x-id="d7qw" x-to="5"\*         Item { scope: Verse, chapter: 1, verse: 3, to: Some((1, 5)),
//! \zh Let there be light                          id: "d7qw", heading: "Let there be light",
//! \p This is a command. (See:                     body: "\p This is a command. …" }
//! \jmp figs-imperative|href="rc://…"\jmp*)
//! \zitem-e\*
//!
//!
//! \c 3
//! \zitem-s\*                               Item { scope: Verse, chapter: 3, verse: 0, .. }
//! \p A psalm of David …                       the title's item: before the first \v
//! \zitem-e\*
//! \p \v 1
//!
//! markdown(body)   This is a command. (See: [figs-imperative](rc://…))
//! html(body)       <div class="usfm-p" data-marker="p" …>This is a command. (See: <a …
//! text(body)       This is a command. (See: figs-imperative)
//! ```
//!
//! Markdown: `\zh`, `\zquestion`, `\s1`, `\imt1` → `#`; `\s2`, `\is1` → `##`;
//! `\s3`, `\is2` → `###`; `\li1`, `\ili1` → `- `, or `N. ` when its text
//! starts with a number (`\li1 2. Abram` → `2. Abram`), deeper lists indent; `\zq`
//! and `\it` → `*…*`; `\bd` → `**…**`; `\tl` → `_…_`; `\ref` and `\jmp` →
//! `[text](<loc>)` or `[text](href)`. Every other marker leaves its text.

pub mod check;
mod parts;

pub use parts::{Article, Book, Parts, Problem, article_links, problems};

use std::ops::Range;
use std::sync::OnceLock;

use mise::extensions::{CustomMarker, parse_markers_ext};
use usfm_onion::attributes::{AttrEvent, attrs};
use usfm_onion::extensions::Extensions;
use usfm_onion::lint::{Code, LintReport};
use usfm_onion::tables::generated;
use usfm_onion::tables::schema::MarkerKind;
use usfm_onion::wire::{ParseOptions, Parsed, parse_with};
use usfm_onion::{Filter, Token, TokenKind};

/// The `\z` markers and `x-` attributes a notes book may use, as `markers.ext`.
pub const VOCABULARY: &str = include_str!("../../vocabulary.ext");
pub const VOCABULARY_VERSION: u32 = 1;

pub fn markers() -> &'static [CustomMarker] {
    static MARKERS: OnceLock<Vec<CustomMarker>> = OnceLock::new();
    MARKERS.get_or_init(|| parse_markers_ext(VOCABULARY).markers)
}

/// The vocabulary as onion's registry, for [`parse_with`]. Never installed
/// process-wide: Bibles parse beside notes.
pub fn vocabulary() -> &'static Extensions {
    static EXTENSIONS: OnceLock<Extensions> = OnceLock::new();
    EXTENSIONS.get_or_init(|| Extensions::new(markers()).0)
}

pub fn parse(usfm: &str) -> Parsed<'_> {
    parse_with(usfm, ParseOptions::default(), vocabulary())
}

/// Rules a notes book turns off: its chapters and verses are the ones that
/// have notes, so gaps and a first verse past 1 are the shape, not a fault.
pub const LINT_OFF: [Code; 3] = [Code::VerseGap, Code::MissingVerseOne, Code::ChapterGap];

/// onion's lint, the vocabulary registered and [`LINT_OFF`] dropped.
pub fn lint(usfm: &str) -> LintReport {
    let mut report = parse_with(
        usfm,
        ParseOptions {
            diagnostics: true,
            ..ParseOptions::default()
        },
        vocabulary(),
    )
    .lint
    .unwrap_or_default();
    let keep: Vec<bool> = report
        .observations
        .iter()
        .map(|o| !LINT_OFF.contains(&o.code))
        .collect();
    let mut i = 0;
    report.observations.retain(|_| {
        i += 1;
        keep[i - 1]
    });
    let mut i = 0;
    report.fix_of.retain(|_| {
        i += 1;
        keep[i - 1]
    });
    report
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    BookIntro,
    ChapterIntro,
    Verse,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub scope: Scope,
    pub chapter: u16,
    pub verse: u16,
    /// Where the range ends, when past `verse`: `x-to="8"` is `(chapter, 8)`.
    pub to: Option<(u16, u16)>,
    pub id: Option<String>,
    pub quote: Option<String>,
    pub occurrence: Option<String>,
    pub support: Option<String>,
    pub heading: Option<String>,
    /// The body's bytes in the book, the heading's line excluded.
    pub body: Range<usize>,
}

/// `\+nd ` → `nd`, `\zitem-s` → `zitem-s`, `\bd*` → `bd`.
pub fn marker_name(span: &str) -> &str {
    span.trim()
        .trim_start_matches('\\')
        .trim_start_matches('+')
        .trim_end_matches('*')
}

/// Every item of a converted book, in order: the book intro, then per chapter
/// its intro and its items.
pub fn items(usfm: &str) -> Vec<Item> {
    let parsed = parse(usfm);
    let tokens = &parsed.tokens;
    let mut out = Vec::new();
    let mut chapter = 0u16;
    let mut verse = 0u16;
    let mut intro_from: Option<(Scope, usize)> = None;
    let mut last_para = 0usize;
    let mut open: Option<Item> = None;
    let mut header = true;
    let push_intro = |out: &mut Vec<Item>, from: Option<(Scope, usize)>, to: usize, chapter| {
        if let Some((scope, from)) = from
            && !usfm[from..to].trim().is_empty()
        {
            out.push(Item {
                scope,
                chapter,
                verse: 0,
                to: None,
                id: None,
                quote: None,
                occurrence: None,
                support: None,
                heading: None,
                body: from..to,
            });
        }
    };
    for (i, token) in tokens.iter().enumerate() {
        let span = &usfm[token.start as usize..token.end() as usize];
        let start = token.start as usize;
        match token.kind() {
            TokenKind::Marker { nested: false } => {
                let name = marker_name(span);
                match name {
                    "id" | "usfm" | "h" if header => {}
                    "c" => {
                        header = false;
                        push_intro(&mut out, intro_from.take(), start, chapter);
                        chapter = number(tokens, i, usfm);
                        verse = 0;
                        let after = line_end(usfm, designator_end(tokens, i));
                        intro_from = Some((Scope::ChapterIntro, after));
                    }
                    "v" => {
                        push_intro(&mut out, intro_from.take(), last_para, chapter);
                        verse = number(tokens, i, usfm);
                    }
                    _ => {
                        if header {
                            header = false;
                            intro_from = Some((Scope::BookIntro, start));
                        }
                        last_para = start;
                    }
                }
            }
            TokenKind::Milestone { end } if marker_name(span).starts_with("zitem") => {
                if !end && chapter > 0 && verse == 0 {
                    push_intro(&mut out, intro_from.take(), start, chapter);
                }
                if end {
                    if let Some(mut item) = open.take() {
                        item.body.end = start;
                        out.push(item);
                    }
                    continue;
                }
                let mut item = Item {
                    scope: Scope::Verse,
                    chapter,
                    verse,
                    to: None,
                    id: None,
                    quote: None,
                    occurrence: None,
                    support: None,
                    heading: None,
                    body: 0..0,
                };
                let mut after = token.end() as usize;
                for next in &tokens[i + 1..] {
                    match next.kind() {
                        TokenKind::AttrList => {
                            for event in attrs(usfm.as_bytes(), next) {
                                let AttrEvent::Attr(attr) = event else {
                                    continue;
                                };
                                let value = String::from_utf8_lossy(attr.value).into_owned();
                                match attr.name {
                                    b"x-id" => item.id = Some(value),
                                    b"x-quote" => item.quote = Some(value),
                                    b"x-occurrence" => item.occurrence = Some(value),
                                    b"x-support" => item.support = Some(value),
                                    b"x-to" => item.to = to(chapter, &value),
                                    _ => {}
                                }
                            }
                        }
                        TokenKind::MilestoneTerminator => {
                            after = next.end() as usize;
                            break;
                        }
                        _ => {}
                    }
                }
                let mut from = line_end(usfm, after);
                if let Some(rest) = usfm[from..].strip_prefix("\\zh ") {
                    let end = rest.find('\n').map_or(usfm.len(), |n| from + 4 + n);
                    item.heading = Some(text(&usfm[from..end]).trim().to_owned());
                    from = line_end(usfm, end);
                }
                item.body = from..from;
                open = Some(item);
            }
            _ => {}
        }
    }
    push_intro(&mut out, intro_from.take(), usfm.len(), chapter);
    out
}

fn designator_end(tokens: &[Token], i: usize) -> usize {
    tokens[i + 1..]
        .iter()
        .find(|t| t.kind() == TokenKind::Designator)
        .map_or(tokens[i].end(), Token::end) as usize
}

fn number(tokens: &[Token], i: usize, usfm: &str) -> u16 {
    tokens[i + 1..]
        .iter()
        .find(|t| t.kind() == TokenKind::Designator)
        .and_then(|t| usfm[t.start as usize..t.end() as usize].trim().parse().ok())
        .unwrap_or(0)
}

fn line_end(usfm: &str, at: usize) -> usize {
    match usfm[at..].find(|c: char| !c.is_whitespace()) {
        Some(n) => at + n,
        None => usfm.len(),
    }
}

fn to(chapter: u16, value: &str) -> Option<(u16, u16)> {
    match value.split_once(':') {
        Some((c, v)) => Some((c.parse().ok()?, v.parse().ok()?)),
        None => Some((chapter, value.parse().ok()?)),
    }
}

/// USFM's text escapes undone: `\\` `\~` `\/` `\|`.
pub fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some(next @ ('\\' | '~' | '/' | '|')) => out.push(next),
                Some(next) => {
                    out.push(c);
                    out.push(next);
                }
                None => out.push(c),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// A body's words, as search indexes them.
pub fn text(body: &str) -> String {
    let parsed = parse(body);
    let mask = usfm_onion::mask(
        body.as_bytes(),
        &parsed.tokens,
        &parsed.cst,
        &Filter::text(),
    );
    let text = mask.text(body.as_bytes());
    unescape(&text.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// onion's HTML for a body.
pub fn html(body: &str) -> String {
    let parsed = parse(body);
    usfm_onion::html::html(body.as_bytes(), &parsed.tokens, &parsed.cst)
}

/// A body as markdown.
pub fn markdown(body: &str) -> String {
    let parsed = parse(body);
    let tokens = &parsed.tokens;
    let mut md = Markdown::default();
    let mut skip = 0usize;
    for (i, token) in tokens.iter().enumerate() {
        let span = &body[token.start as usize..token.end() as usize];
        match token.kind() {
            TokenKind::Marker { .. } => {
                let name = marker_name(span);
                match generated::kind(token.marker_idx) {
                    MarkerKind::Paragraph => match list_depth(name) {
                        Some(depth) => md.item(depth),
                        None => md.block(block(name), false),
                    },
                    MarkerKind::Meta if name == "cat" => skip += 1,
                    MarkerKind::Character => {
                        let target = match name {
                            "ref" | "jmp" => link_target(body, tokens, i),
                            _ => String::new(),
                        };
                        md.open(inline(name), target);
                    }
                    _ => {}
                }
            }
            TokenKind::ClosingMarker { .. } => {
                let name = marker_name(span);
                match generated::kind(token.marker_idx) {
                    MarkerKind::Meta if name == "cat" => skip = skip.saturating_sub(1),
                    MarkerKind::Character => md.close(),
                    _ => {}
                }
            }
            TokenKind::Text if skip == 0 => md.text(span),
            _ => {}
        }
    }
    md.finish()
}

fn block(name: &str) -> &'static str {
    match name {
        "zh" | "zquestion" | "s1" | "imt1" | "imt" | "mt1" => "# ",
        "s2" | "is1" | "is" => "## ",
        "s3" | "is2" => "### ",
        "ipq" | "pi1" | "pi" => "> ",
        _ => "",
    }
}

fn list_depth(name: &str) -> Option<usize> {
    match name {
        "li1" | "ili1" | "li" | "ili" => Some(1),
        "li2" | "ili2" => Some(2),
        "li3" | "ili3" => Some(3),
        "li4" | "ili4" => Some(4),
        _ => None,
    }
}

fn inline(name: &str) -> &'static str {
    match name {
        "bd" => "**",
        "it" | "zq" | "em" => "*",
        "bdit" => "***",
        "tl" => "_",
        "ref" | "jmp" => "[",
        _ => "",
    }
}

fn link_target(body: &str, tokens: &[Token], i: usize) -> String {
    let Some(list) = tokens[i + 1..]
        .iter()
        .take_while(|t| !matches!(t.kind(), TokenKind::ClosingMarker { .. }))
        .find(|t| t.kind() == TokenKind::AttrList)
    else {
        return String::new();
    };
    for event in attrs(body.as_bytes(), list) {
        if let AttrEvent::Attr(attr) = event
            && matches!(attr.name, b"loc" | b"href" | b"link-href")
        {
            let value = String::from_utf8_lossy(attr.value);
            return if value.contains(' ') {
                format!("<{value}>")
            } else {
                value.into_owned()
            };
        }
    }
    String::new()
}

#[derive(Default)]
struct Markdown {
    out: String,
    line: String,
    list: bool,
    open: Vec<(&'static str, String)>,
    /// Per list depth, the column its items' text starts at.
    columns: Vec<usize>,
    /// A list item whose text hasn't started: its depth and indent.
    item: Option<(usize, usize)>,
}

impl Markdown {
    fn block(&mut self, prefix: &str, list: bool) {
        self.end_line();
        self.item = None;
        if !self.out.is_empty() {
            self.out
                .push_str(if list && self.list { "\n" } else { "\n\n" });
        }
        self.list = list;
        self.line.push_str(prefix);
    }

    /// `- ` at the parent item's text column; `N. ` instead when the item's
    /// text starts with its number.
    fn item(&mut self, depth: usize) {
        self.block("", true);
        self.columns.truncate(depth - 1);
        let indent = self.columns.last().copied().unwrap_or(0);
        self.line.push_str(&" ".repeat(indent));
        self.line.push_str("- ");
        self.item = Some((depth, indent));
    }

    fn end_line(&mut self) {
        while !self.open.is_empty() {
            self.close();
        }
        let line = self.line.trim_end();
        self.out.push_str(line);
        self.line.clear();
    }

    fn open(&mut self, mark: &'static str, target: String) {
        self.line.push_str(mark);
        self.open.push((mark, target));
    }

    fn close(&mut self) {
        let Some((mark, target)) = self.open.pop() else {
            return;
        };
        let trailing = self.line.len() - self.line.trim_end().len();
        let space = self.line.split_off(self.line.len() - trailing);
        match mark {
            "[" => self.line.push_str(&format!("]({target})")),
            mark => self.line.push_str(mark),
        }
        self.line.push_str(&space);
    }

    fn text(&mut self, span: &str) {
        let text = unescape(span);
        if let Some((depth, indent)) = self.item
            && !text.trim().is_empty()
        {
            self.item = None;
            let digits = text
                .trim_start()
                .bytes()
                .take_while(u8::is_ascii_digit)
                .count();
            let numbered = digits > 0 && text.trim_start()[digits..].starts_with(". ");
            if numbered && self.line.len() == indent + 2 {
                self.line.truncate(indent);
            }
            let width = if numbered { digits + 2 } else { 2 };
            self.columns.truncate(depth - 1);
            self.columns.push(indent + width);
        }
        let mut last_space = self.line.ends_with(' ') || self.line.is_empty();
        for c in text.chars() {
            if c.is_whitespace() {
                if !last_space {
                    self.line.push(' ');
                }
                last_space = true;
                continue;
            }
            last_space = false;
            if matches!(c, '*' | '_' | '`') {
                self.line.push('\\');
            }
            self.line.push(c);
        }
    }

    fn finish(mut self) -> String {
        self.end_line();
        self.out.trim().to_owned()
    }
}
