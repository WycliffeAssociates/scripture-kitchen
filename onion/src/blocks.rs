//! One span of a text as typed blocks a renderer draws without knowing USFM.
//!
//! ```text
//! \p \v 1 a\f + \ft b\f* c    → Para p [Verse 1:1, "a", Note footnote auto ["b"], " c"]
//! ```
//!
//! The cases, and how blocks differ from USJ: `blocks.md`.

use core::ops::Range;

use rustc_hash::FxHashMap;

use crate::attributes::{AttrEvent, attrs};
use crate::cst::{Cst, NODE_ID_BIT, ROOT_TOKEN};
use crate::tables::generated;
use crate::tables::schema::{Category, MarkerKind};
use crate::{Token, TokenKind};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Blocks {
    pub blocks: Vec<Block>,
    /// One per outermost `\zaln-s`, in source order; a word's `group` indexes it.
    pub groups: Vec<Group>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(tag = "type", rename_all = "camelCase")
)]
pub enum Block {
    Book {
        code: String,
        name: String,
    },
    Chapter {
        number: String,
        /// The chapter's `\cl`, else the book's `\cl` and the number.
        label: Option<String>,
    },
    Para {
        style: String,
        /// The paragraph opened before this block: before the span, or before
        /// a figure that cut it.
        continued: bool,
        body: Vec<Inline>,
    },
    Heading {
        style: String,
        body: Vec<Inline>,
    },
    /// Every row padded to `columns`.
    Table {
        columns: u8,
        rows: Vec<Vec<Cell>>,
    },
    Sidebar {
        body: Vec<Block>,
    },
    Figure {
        src: String,
        caption: Vec<Inline>,
        reference: String,
        alt: String,
        copy: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Cell {
    pub head: bool,
    pub align: Align,
    /// How many columns it spans.
    pub span: u8,
    pub body: Vec<Inline>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
pub enum Align {
    Start,
    Center,
    End,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(tag = "type", rename_all = "camelCase")
)]
pub enum Inline {
    Text {
        text: String,
    },
    Char {
        style: String,
        body: Vec<Inline>,
    },
    /// `verse` as written: `3a`, `1-2`.
    Verse {
        chapter: String,
        verse: String,
    },
    Note {
        kind: NoteKind,
        caller: Caller,
        body: Vec<Inline>,
    },
    /// An optional line break (`//`).
    Break,
    Word(Word),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
pub enum NoteKind {
    Footnote,
    Xref,
    Endnote,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "camelCase")
)]
pub enum Caller {
    /// `+`: the renderer numbers it.
    Auto,
    /// `-`: nothing marks the note in the text.
    Hidden,
    Given(String),
}

/// A `\w` word, its attributes read.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Word {
    pub surface: String,
    pub lemma: Option<String>,
    pub strong: Option<String>,
    pub morph: Option<String>,
    /// The other attributes, in written order.
    pub attrs: Vec<(String, String)>,
    /// Its alignment's index in [`Blocks::groups`].
    pub group: Option<u32>,
}

/// One alignment: the source words of a `\zaln-s` (nested ones included) and
/// the target words inside it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Group {
    pub id: u32,
    /// One attribute list per `\zaln-s`, outermost first.
    pub source: Vec<Vec<(String, String)>>,
    /// The aligned words, as their order among the span's words.
    pub words: Vec<u32>,
}

/// Which parts of the text to keep; all by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Show {
    pub verses: bool,
    pub headings: bool,
    pub notes: bool,
    pub xrefs: bool,
    /// Off, words are plain text and there are no groups.
    pub words: bool,
}

impl Default for Show {
    fn default() -> Self {
        Self {
            verses: true,
            headings: true,
            notes: true,
            xrefs: true,
            words: true,
        }
    }
}

/// The blocks for `span` of `source`. `para` is the paragraph marker open at
/// the span's start ([`crate::resolve::Resolution::Found`]'s), for text the
/// tree holds in no paragraph.
pub fn blocks(
    source: &str,
    tokens: &[Token],
    cst: &Cst,
    span: Range<u32>,
    para: Option<Range<u32>>,
    show: &Show,
) -> Blocks {
    let lead = para.map(|para| {
        source[para.start as usize..para.end as usize]
            .trim()
            .trim_start_matches('\\')
            .to_string()
    });
    let mut walk = Walk {
        source,
        tokens,
        cst,
        span,
        show,
        code: String::new(),
        name: String::new(),
        book_label: None,
        chapter_labels: FxHashMap::default(),
        chapter: String::new(),
        lead,
        pending: Vec::new(),
        loose: false,
        space: false,
        soft: false,
        cutting: false,
        figs: Vec::new(),
        stray: Vec::new(),
        out: Blocks::default(),
        words: 0,
        open: 0,
    };
    walk.scan_root();
    walk.block_children(0);
    walk.out
}

const CUT: &str = "\u{1}fig";

#[derive(Clone, Copy)]
enum Child {
    Token(u32),
    Node(u32),
}

struct Walk<'a> {
    source: &'a str,
    tokens: &'a [Token],
    cst: &'a Cst,
    span: Range<u32>,
    show: &'a Show,
    code: String,
    name: String,
    book_label: Option<String>,
    chapter_labels: FxHashMap<String, String>,
    chapter: String,
    lead: Option<String>,
    pending: Vec<Inline>,
    loose: bool,
    space: bool,
    /// The pending space is a line end, which closing punctuation drops.
    soft: bool,
    /// A `\fig` at a paragraph's top level cuts the paragraph there and waits
    /// in `figs`; one deeper waits in `stray` for the block's end.
    cutting: bool,
    figs: Vec<Block>,
    stray: Vec<Block>,
    out: Blocks,
    words: u32,
    /// How many `\zaln-s` are open.
    open: u32,
}

impl<'a> Walk<'a> {
    fn children(&self, node: u32) -> impl Iterator<Item = Child> + 'a {
        let cst = self.cst;
        cst.nodes[node as usize].children.clone().map(move |slot| {
            let id = cst.child_ids[slot as usize];
            if id & NODE_ID_BIT == 0 {
                Child::Token(id)
            } else {
                Child::Node(id & !NODE_ID_BIT)
            }
        })
    }

    fn text_at(&self, t: u32) -> &'a str {
        let t = self.tokens[t as usize];
        &self.source[t.start as usize..t.end() as usize]
    }

    fn marker_name(&self, t: u32) -> &'a str {
        self.text_at(t)
            .trim_end()
            .trim_start_matches('\\')
            .trim_start_matches('+')
            .trim_end_matches('*')
    }

    fn node_token(&self, node: u32) -> u32 {
        self.cst.nodes[node as usize].token
    }

    fn in_span(&self, t: u32) -> bool {
        self.span.contains(&self.tokens[t as usize].start)
    }

    fn overlaps(&self, node: u32) -> bool {
        let extent = self.cst.extent(node, self.tokens);
        extent.start < self.span.end && extent.end > self.span.start
    }

    fn text_of(&self, node: u32) -> String {
        let mut s = String::new();
        self.collect_text(node, &mut s);
        s.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    fn collect_text(&self, node: u32, s: &mut String) {
        for child in self.children(node) {
            match child {
                Child::Token(t) if self.tokens[t as usize].kind() == TokenKind::Text => {
                    s.push_str(self.text_at(t));
                }
                Child::Token(t) if self.tokens[t as usize].kind() == TokenKind::Newline => {
                    s.push(' ');
                }
                Child::Node(n) => self.collect_text(n, s),
                Child::Token(_) => {}
            }
        }
    }

    fn designator_after(&self, kids: &[Child], i: usize) -> String {
        match kids.get(i + 1) {
            Some(Child::Token(d)) if self.tokens[*d as usize].kind() == TokenKind::Designator => {
                self.text_at(*d).trim().to_string()
            }
            _ => String::new(),
        }
    }

    /// The book's code and name, and every `\cl`, wherever the span is.
    fn scan_root(&mut self) {
        let (mut h, mut toc2, mut toc1) = (None, None, None);
        let mut chapter: Option<String> = None;
        let kids: Vec<Child> = self.children(0).collect();
        for (i, child) in kids.iter().enumerate() {
            match *child {
                Child::Token(t) => {
                    let tok = self.tokens[t as usize];
                    if tok.kind() == (TokenKind::Marker { nested: false })
                        && generated::kind(tok.marker_idx) == MarkerKind::Chapter
                    {
                        chapter = Some(self.designator_after(&kids, i));
                    }
                }
                Child::Node(n) => {
                    let t = self.node_token(n);
                    if t == ROOT_TOKEN {
                        continue;
                    }
                    match self.marker_name(t) {
                        "id" => {
                            for c in self.children(n) {
                                if let Child::Token(ct) = c
                                    && self.tokens[ct as usize].kind() == TokenKind::BookCode
                                {
                                    self.code = self.text_at(ct).trim().to_string();
                                }
                            }
                        }
                        "h" => h = Some(self.text_of(n)),
                        "toc2" => toc2 = Some(self.text_of(n)),
                        "toc1" => toc1 = Some(self.text_of(n)),
                        "cl" => {
                            let text = self.text_of(n);
                            match &chapter {
                                None => self.book_label = Some(text),
                                Some(c) => {
                                    self.chapter_labels.insert(c.clone(), text);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        self.name = h
            .or(toc2)
            .or(toc1)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| self.code.clone());
    }

    fn label(&self, number: &str) -> Option<String> {
        self.chapter_labels.get(number).cloned().or_else(|| {
            self.book_label
                .as_ref()
                .map(|book| format!("{book} {number}"))
        })
    }

    fn push(&mut self, block: Block) {
        self.lead = None;
        self.out.blocks.push(block);
    }

    fn block_children(&mut self, node: u32) {
        let kids: Vec<Child> = self.children(node).collect();
        for (i, child) in kids.iter().enumerate() {
            match *child {
                Child::Node(n) => {
                    if !self.overlaps(n) {
                        continue;
                    }
                    // A bare verse opens the paragraph after it; loose text
                    // keeps a block of its own.
                    let words = self
                        .pending
                        .iter()
                        .any(|i| !blank(i) && !matches!(i, Inline::Verse { .. }));
                    if words || !self.is_prose(n) {
                        self.flush_loose();
                    }
                    self.block_node(n);
                }
                Child::Token(t) => {
                    let tok = self.tokens[t as usize];
                    let inside = self.in_span(t);
                    match tok.kind() {
                        TokenKind::Text if inside && self.loose => {
                            let mut pending = std::mem::take(&mut self.pending);
                            self.text(self.text_at(t), &mut pending);
                            self.pending = pending;
                        }
                        TokenKind::Newline | TokenKind::Pad if inside && self.loose => {
                            self.soft_space(spaced(self.pending.last()));
                        }
                        TokenKind::OptBreak if inside && self.loose => {
                            self.space = false;
                            self.pending.push(Inline::Break);
                        }
                        TokenKind::Marker { nested: false } => {
                            match generated::kind(tok.marker_idx) {
                                MarkerKind::Chapter => {
                                    let number = self.designator_after(&kids, i);
                                    if inside {
                                        self.flush_loose();
                                        let label = self.label(&number);
                                        self.push(Block::Chapter {
                                            number: number.clone(),
                                            label,
                                        });
                                    }
                                    self.chapter = number;
                                }
                                MarkerKind::Verse if inside => {
                                    let number = self.designator_after(&kids, i);
                                    let mut pending = std::mem::take(&mut self.pending);
                                    self.verse(&number, &mut pending);
                                    self.pending = pending;
                                    self.loose = true;
                                }
                                _ => {}
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        if node == 0 {
            self.flush_loose();
        }
    }

    fn is_prose(&self, n: u32) -> bool {
        let t = self.node_token(n);
        t != ROOT_TOKEN
            && matches!(
                generated::category(self.tokens[t as usize].marker_idx),
                Category::ParaBody | Category::ParaPoetry | Category::ParaLists
            )
    }

    fn flush_loose(&mut self) {
        let mut body = std::mem::take(&mut self.pending);
        self.space = false;
        self.loose = false;
        trim_trailing(&mut body);
        if body.iter().any(|i| !blank(i)) {
            let (style, continued) = match self.lead.take() {
                Some(style) => (style, true),
                None => ("m".to_string(), false),
            };
            self.push(Block::Para {
                style,
                continued,
                body,
            });
        }
    }

    fn block_node(&mut self, n: u32) {
        let t = self.node_token(n);
        if t == ROOT_TOKEN {
            return;
        }
        if self.marker_name(t) == "id" {
            if self.in_span(t) {
                self.push(Block::Book {
                    code: self.code.clone(),
                    name: self.name.clone(),
                });
            }
            return;
        }
        let idx = self.tokens[t as usize].marker_idx;
        let category = generated::category(idx);
        match generated::kind(idx) {
            MarkerKind::Header | MarkerKind::Meta => {}
            MarkerKind::Paragraph if category == Category::ParaIdentification => {}
            MarkerKind::Paragraph if self.marker_name(t) == "cl" => {}
            MarkerKind::TableRow => self.table_row(n),
            MarkerKind::Sidebar => {
                let start = self.out.blocks.len();
                self.block_children(n);
                self.flush_loose();
                let body = self.out.blocks.split_off(start);
                if !body.is_empty() {
                    self.push(Block::Sidebar { body });
                }
            }
            MarkerKind::Periph => self.block_children(n),
            MarkerKind::Figure => {
                if self.in_span(t) {
                    let figure = self.figure(n);
                    self.out.blocks.push(figure);
                }
            }
            MarkerKind::Paragraph
            | MarkerKind::Unknown
            | MarkerKind::Character
            | MarkerKind::Note
            | MarkerKind::Milestone
            | MarkerKind::TableCell
            | MarkerKind::Chapter
            | MarkerKind::Verse => self.paragraph(n, t, category),
        }
        let stray = std::mem::take(&mut self.stray);
        self.out.blocks.extend(stray);
    }

    fn holds_verse(&self, n: u32) -> bool {
        self.children(n).any(|c| match c {
            Child::Token(t) => {
                let tok = self.tokens[t as usize];
                matches!(tok.kind(), TokenKind::Marker { .. })
                    && generated::kind(tok.marker_idx) == MarkerKind::Verse
            }
            Child::Node(_) => false,
        })
    }

    fn paragraph(&mut self, n: u32, t: u32, category: Category) {
        let style = self.marker_name(t).to_string();
        let heading = is_heading(category, &style) && !self.holds_verse(n);
        if heading && !self.show.headings {
            return;
        }
        let continued = self.tokens[t as usize].start < self.span.start;
        let mut body = std::mem::take(&mut self.pending);
        self.loose = false;
        self.space = false;
        self.cutting = true;
        self.inline_children(n, &mut body);
        self.cutting = false;
        self.space = false;
        trim_trailing(&mut body);
        let figs = std::mem::take(&mut self.figs);
        if !figs.is_empty() {
            self.cut(&style, continued, body, figs);
            return;
        }
        if body.is_empty() && !(style == "b" && self.in_span(t)) {
            return;
        }
        self.push(if heading {
            Block::Heading { style, body }
        } else {
            Block::Para {
                style,
                continued,
                body,
            }
        });
    }

    /// `\p a \fig …\fig* b` → `p[a]`, the figure, `p[b]` continued.
    fn cut(&mut self, style: &str, continued: bool, body: Vec<Inline>, figs: Vec<Block>) {
        let mut pieces: Vec<Vec<Inline>> = vec![Vec::new()];
        for i in body {
            if matches!(&i, Inline::Char { style, .. } if style == CUT) {
                pieces.push(Vec::new());
            } else if let Some(last) = pieces.last_mut() {
                last.push(i);
            }
        }
        let mut figs = figs.into_iter();
        for (k, mut piece) in pieces.into_iter().enumerate() {
            if k > 0 {
                if let Some(Inline::Text { text }) = piece.first_mut() {
                    *text = text.trim_start().to_string();
                }
                if matches!(piece.first(), Some(Inline::Text { text }) if text.is_empty()) {
                    piece.remove(0);
                }
                self.out.blocks.extend(figs.next());
            }
            trim_trailing(&mut piece);
            if piece.iter().all(blank) {
                continue;
            }
            self.push(Block::Para {
                style: style.to_string(),
                continued: continued || k > 0,
                body: piece,
            });
        }
    }

    /// One `\tr`: its cells join the table the last row started, or start one.
    fn table_row(&mut self, n: u32) {
        let mut row: Vec<(u8, Cell)> = Vec::new();
        for child in self.children(n).collect::<Vec<_>>() {
            let Child::Node(c) = child else { continue };
            let ct = self.node_token(c);
            if ct == ROOT_TOKEN || !self.overlaps(c) {
                continue;
            }
            let mut body = Vec::new();
            self.space = false;
            self.inline_children(c, &mut body);
            self.space = false;
            trim_trailing(&mut body);
            if generated::kind(self.tokens[ct as usize].marker_idx) == MarkerKind::TableCell {
                let mut name = self.marker_name(ct).to_string();
                if let Some(Inline::Text { text }) = body.first_mut()
                    && let Some(rest) = text.strip_prefix('-')
                    && let Some(end) = rest
                        .find(|c: char| !c.is_ascii_digit())
                        .or(Some(rest.len()))
                        .filter(|&e| e > 0)
                {
                    name.push('-');
                    name.push_str(&rest[..end]);
                    *text = rest[end..].trim_start().to_string();
                }
                row.push(table_cell(&name, body));
            } else if let Some((_, last)) = row.last_mut() {
                last.body.extend(body);
            } else if !body.is_empty() {
                row.push((1, empty_cell(body)));
            }
        }
        if row.is_empty() {
            return;
        }
        let mut cells = Vec::new();
        let mut at = 1u8;
        for (column, cell) in row {
            while at < column {
                cells.push(empty_cell(Vec::new()));
                at += 1;
            }
            at += cell.span;
            cells.push(cell);
        }
        let width = at - 1;
        match self.out.blocks.last_mut() {
            Some(Block::Table { columns, rows }) => {
                *columns = (*columns).max(width);
                rows.push(cells);
            }
            _ => self.push(Block::Table {
                columns: width,
                rows: vec![cells],
            }),
        }
        if let Some(Block::Table { columns, rows }) = self.out.blocks.last_mut() {
            for r in rows.iter_mut() {
                let used: u8 = r.iter().map(|c| c.span).sum();
                for _ in used..*columns {
                    r.push(empty_cell(Vec::new()));
                }
            }
        }
    }

    /// `\fig A garden|src="garden.png" ref="3:2"\fig*`, or USFM 2's
    /// `\fig DESC|FILE|SIZE|LOC|COPY|CAP|REF\fig*`.
    fn figure(&mut self, n: u32) -> Block {
        let (space, cutting) = (self.space, self.cutting);
        self.space = false;
        self.cutting = false;
        let mut caption = Vec::new();
        self.inline_children(n, &mut caption);
        trim_trailing(&mut caption);
        self.space = space;
        self.cutting = cutting;
        let mut get: FxHashMap<&str, String> = FxHashMap::default();
        if let Some(t) = self.attr_list(n) {
            let events: Vec<_> = attrs(self.source.as_bytes(), &self.tokens[t as usize]).collect();
            let named = events
                .iter()
                .any(|e| matches!(e, AttrEvent::Attr(a) if !a.name.is_empty()));
            if named {
                for e in events {
                    if let AttrEvent::Attr(a) = e {
                        get.insert(
                            std::str::from_utf8(a.name).unwrap_or(""),
                            String::from_utf8_lossy(a.value).trim().to_string(),
                        );
                    }
                }
            } else {
                let raw = self.text_at(t).trim_start_matches('|');
                let fields: Vec<&str> = raw.split('|').map(str::trim).collect();
                if fields.len() > 1 {
                    get.insert("alt", plain(&caption));
                    caption = fields
                        .get(4)
                        .filter(|c| !c.is_empty())
                        .map(|c| vec![text(c)])
                        .unwrap_or_default();
                    for (k, name) in ["src", "size", "loc", "copy", "", "ref"].iter().enumerate() {
                        if let Some(v) = fields.get(k).filter(|v| !v.is_empty() && !name.is_empty())
                        {
                            get.insert(name, (*v).to_string());
                        }
                    }
                } else {
                    get.insert("src", raw.trim().to_string());
                }
            }
        }
        let mut take = |k: &str| get.remove(k).unwrap_or_default();
        Block::Figure {
            src: take("src"),
            reference: take("ref"),
            alt: take("alt"),
            copy: take("copy"),
            caption,
        }
    }

    fn attr_list(&self, n: u32) -> Option<u32> {
        self.children(n).find_map(|c| match c {
            Child::Token(t) if self.tokens[t as usize].kind() == TokenKind::AttrList => Some(t),
            _ => None,
        })
    }

    /// A node's attributes in written order; the bare form is `lemma`.
    fn attr_pairs(&self, n: u32) -> Vec<(String, String)> {
        let Some(t) = self.attr_list(n) else {
            return Vec::new();
        };
        attrs(self.source.as_bytes(), &self.tokens[t as usize])
            .filter_map(|e| match e {
                AttrEvent::Attr(a) => Some((
                    if a.name.is_empty() {
                        "lemma".to_string()
                    } else {
                        String::from_utf8_lossy(a.name).into_owned()
                    },
                    String::from_utf8_lossy(a.value).into_owned(),
                )),
                AttrEvent::Malformed { .. } => None,
            })
            .collect()
    }

    fn verse(&mut self, number: &str, out: &mut Vec<Inline>) {
        if self.show.verses {
            self.flush_space(out);
            out.push(Inline::Verse {
                chapter: self.chapter.clone(),
                verse: number.to_string(),
            });
        }
    }

    fn inline_children(&mut self, node: u32, out: &mut Vec<Inline>) {
        let kids: Vec<Child> = self.children(node).collect();
        for (i, child) in kids.iter().enumerate() {
            match *child {
                Child::Node(n) => {
                    if self.overlaps(n) {
                        self.inline_node(n, out);
                    }
                }
                Child::Token(t) => {
                    if !self.in_span(t) {
                        continue;
                    }
                    let tok = self.tokens[t as usize];
                    match tok.kind() {
                        TokenKind::Text => self.text(self.text_at(t), out),
                        TokenKind::Newline | TokenKind::Pad => self.soft_space(spaced(out.last())),
                        TokenKind::OptBreak => {
                            self.space = false;
                            trim_trailing(out);
                            out.push(Inline::Break);
                        }
                        TokenKind::Marker { .. }
                            if generated::kind(tok.marker_idx) == MarkerKind::Verse =>
                        {
                            let number = self.designator_after(&kids, i);
                            self.verse(&number, out);
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    fn inline_node(&mut self, n: u32, out: &mut Vec<Inline>) {
        let t = self.node_token(n);
        if t == ROOT_TOKEN {
            return;
        }
        let tok = self.tokens[t as usize];
        if let TokenKind::Milestone { end } = tok.kind() {
            self.milestone(n, t, end);
            return;
        }
        match generated::kind(tok.marker_idx) {
            MarkerKind::Note => self.note(n, t, out),
            MarkerKind::Figure => {
                let figure = self.figure(n);
                if self.cutting {
                    out.push(Inline::Char {
                        style: CUT.into(),
                        body: Vec::new(),
                    });
                    self.figs.push(figure);
                } else {
                    self.stray.push(figure);
                }
            }
            MarkerKind::Milestone | MarkerKind::Chapter | MarkerKind::Verse => {}
            _ if generated::category(tok.marker_idx) == Category::ChapterVerse => {}
            _ if self.marker_name(t) == "w" => self.word(n, out),
            _ => {
                self.flush_space(out);
                let mut body = Vec::new();
                let cutting = std::mem::replace(&mut self.cutting, false);
                self.inline_children(n, &mut body);
                self.cutting = cutting;
                out.push(Inline::Char {
                    style: self.marker_name(t).to_string(),
                    body,
                });
            }
        }
    }

    fn milestone(&mut self, n: u32, t: u32, end: bool) {
        if !self.show.words || !self.marker_name(t).starts_with("zaln") {
            return;
        }
        if end {
            self.open = self.open.saturating_sub(1);
            return;
        }
        let source = self.attr_pairs(n);
        match self.out.groups.last_mut() {
            Some(group) if self.open > 0 => group.source.push(source),
            _ => {
                let id = self.out.groups.len() as u32;
                self.out.groups.push(Group {
                    id,
                    source: vec![source],
                    words: Vec::new(),
                });
            }
        }
        self.open += 1;
    }

    fn word(&mut self, n: u32, out: &mut Vec<Inline>) {
        let surface = self.text_of(n);
        self.flush_space(out);
        if !self.show.words {
            push_text(out, &surface);
            return;
        }
        let mut word = Word {
            surface,
            ..Word::default()
        };
        for (name, value) in self.attr_pairs(n) {
            let slot = match name.as_str() {
                "lemma" | "x-lemma" => &mut word.lemma,
                "strong" | "x-strong" => &mut word.strong,
                "morph" | "x-morph" => &mut word.morph,
                _ => {
                    word.attrs.push((name, value));
                    continue;
                }
            };
            if slot.is_none() {
                *slot = Some(value);
            } else {
                word.attrs.push((name, value));
            }
        }
        if self.open > 0
            && let Some(group) = self.out.groups.last_mut()
        {
            group.words.push(self.words);
            word.group = Some(group.id);
        }
        self.words += 1;
        out.push(Inline::Word(word));
    }

    fn note(&mut self, n: u32, t: u32, out: &mut Vec<Inline>) {
        let kind = match self.marker_name(t) {
            "x" | "ex" => NoteKind::Xref,
            "fe" => NoteKind::Endnote,
            _ => NoteKind::Footnote,
        };
        let shown = if kind == NoteKind::Xref {
            self.show.xrefs
        } else {
            self.show.notes
        };
        if !shown {
            return;
        }
        let caller = self
            .children(n)
            .find_map(|c| match c {
                Child::Token(ct) if self.tokens[ct as usize].kind() == TokenKind::NoteCaller => {
                    Some(self.text_at(ct).trim())
                }
                _ => None,
            })
            .map_or(Caller::Auto, |caller| match caller {
                "+" | "" => Caller::Auto,
                "-" => Caller::Hidden,
                given => Caller::Given(given.to_string()),
            });
        let mut body = Vec::new();
        self.space = false;
        let cutting = std::mem::replace(&mut self.cutting, false);
        self.inline_children(n, &mut body);
        self.cutting = cutting;
        self.space = false;
        trim_trailing(&mut body);
        out.push(Inline::Note { kind, caller, body });
    }

    fn soft_space(&mut self, spaced: bool) {
        if !self.space && spaced {
            self.space = true;
            self.soft = true;
        }
    }

    fn flush_space(&mut self, out: &mut Vec<Inline>) {
        if self.space {
            push_text(out, " ");
            self.space = false;
        }
        self.soft = false;
    }

    fn text(&mut self, text: &str, out: &mut Vec<Inline>) {
        if text.starts_with(char::is_whitespace) && spaced(out.last()) {
            self.space = true;
            self.soft = false;
        }
        let mut first = true;
        for word in text.split(char::is_whitespace) {
            if word.is_empty() {
                continue;
            }
            if first && self.soft && word.starts_with(closes) {
                self.space = false;
            }
            if !first {
                self.space = true;
            }
            first = false;
            self.flush_space(out);
            push_text(out, word);
        }
        if text.ends_with(char::is_whitespace) {
            self.space = true;
        }
    }
}

/// Whitespace after `last` is a space: not at the start, after a verse
/// number, or after a break.
fn spaced(last: Option<&Inline>) -> bool {
    !matches!(last, None | Some(Inline::Verse { .. } | Inline::Break))
}

fn closes(c: char) -> bool {
    matches!(
        c,
        ',' | '.' | ';' | ':' | '!' | '?' | ')' | ']' | '”' | '’' | '»' | '›'
    )
}

fn is_heading(category: Category, style: &str) -> bool {
    let base = style.trim_end_matches(|c: char| c.is_ascii_digit());
    match category {
        Category::ParaTitlesSections => base != "d",
        Category::ParaIntroductions => matches!(base, "imt" | "imte" | "is" | "iot"),
        _ => false,
    }
}

fn text(s: &str) -> Inline {
    Inline::Text {
        text: s.to_string(),
    }
}

fn plain(inlines: &[Inline]) -> String {
    let mut out = String::new();
    for i in inlines {
        match i {
            Inline::Text { text } => out.push_str(text),
            Inline::Char { body, .. } => out.push_str(&plain(body)),
            Inline::Word(word) => out.push_str(&word.surface),
            _ => {}
        }
    }
    out
}

fn push_text(out: &mut Vec<Inline>, s: &str) {
    if let Some(Inline::Text { text }) = out.last_mut() {
        text.push_str(s);
    } else {
        out.push(text(s));
    }
}

fn trim_trailing(out: &mut Vec<Inline>) {
    if let Some(Inline::Text { text }) = out.last_mut() {
        let trimmed = text.trim_end().len();
        text.truncate(trimmed);
        if text.is_empty() {
            out.pop();
        }
    }
}

fn blank(i: &Inline) -> bool {
    matches!(i, Inline::Text { text } if text.trim().is_empty())
}

fn empty_cell(body: Vec<Inline>) -> Cell {
    Cell {
        head: false,
        align: Align::Start,
        span: 1,
        body,
    }
}

/// `thr3` → a right-aligned head cell in column 3; `tc1-2` → a cell spanning
/// columns 1 and 2.
fn table_cell(name: &str, body: Vec<Inline>) -> (u8, Cell) {
    let split = name
        .find(|c: char| c.is_ascii_digit())
        .unwrap_or(name.len());
    let (kind, cols) = name.split_at(split);
    let (from, to) = if let Some((a, b)) = cols.split_once('-') {
        (a.parse().unwrap_or(1), b.parse().unwrap_or(1))
    } else {
        let n = cols.parse().unwrap_or(1);
        (n, n)
    };
    let align = match kind.chars().nth(2) {
        Some('r') => Align::End,
        Some('c') => Align::Center,
        _ => Align::Start,
    };
    (
        from.max(1),
        Cell {
            head: kind.starts_with("th"),
            align,
            span: to.max(from).saturating_sub(from).saturating_add(1),
            body,
        },
    )
}
