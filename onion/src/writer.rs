//! USFM from words, their attributes, and markers by name.
//!
//! ```text
//! chapter(1) paragraph() verse("1") word("In", &[("lemma", "in")]) text(" a|b")
//!   →  \c 1
//!      \p
//!      \v 1 \w In|lemma="in"\w* a\|b
//!
//! open("wj") word("I", &[]) text(" say") close() note("f", "+", "ft") text("Or, ") open("nd") …
//!   →  \wj \+w I\+w* say\wj*\f + \ft Or, \+nd Lord\+nd*\f*
//! ```
//!
//! The escapes, the attribute names allowed and the nesting: `writer.md`.

use std::borrow::Cow;
use std::fmt::{self, Write as _};

use mise::books::BookKey;

use crate::attributes::{AttrResolution, resolve};
use crate::tables::generated::{self, MarkerIdx};
use crate::tables::schema::{
    AttrStatus, ClosingBehavior, MarkerKind, Payload, ScopeKind, SpecContext, SpellingShape,
    USV_ESCAPE_LETTERS,
};

/// A book's names, one per header line.
#[derive(Debug, Clone, Copy, Default)]
pub struct Names<'a> {
    pub h: &'a str,
    pub toc1: &'a str,
    pub toc2: &'a str,
    pub toc3: &'a str,
    pub mt1: &'a str,
}

/// An attribute name `\w` does not define and that is not `x-`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownAttribute(pub String);

impl fmt::Display for UnknownAttribute {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` is not a \\w attribute or an x- name", self.0)
    }
}

impl std::error::Error for UnknownAttribute {}

/// Why a marker was not written. Each carries the marker as given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// The marker table has no such paragraph marker.
    NotAParagraph(String),
    /// The marker table has no such character marker, or it carries a number (`\va`).
    NotACharacter(String),
    /// The marker table has no such note marker.
    NotANote(String),
    /// The marker does not start a part of the open note, or no note is open.
    NotAPart(String),
    /// USFM has deprecated the marker.
    Deprecated(String),
    /// USFM requires attributes on the marker, and `open` takes none.
    NeedsAttributes(String),
    /// The marker is not allowed at this point in the book.
    Misplaced(String),
    /// The caller is empty, over three bytes, or holds a space, `\` or `|`.
    Caller(String),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (name, why) = match self {
            Self::NotAParagraph(name) => (name, "is not a paragraph marker"),
            Self::NotACharacter(name) => (name, "is not a character marker"),
            Self::NotANote(name) => (name, "is not a note marker"),
            Self::NotAPart(name) => (name, "is not a part of the open note"),
            Self::Deprecated(name) => (name, "is deprecated"),
            Self::NeedsAttributes(name) => (name, "needs attributes"),
            Self::Misplaced(name) => (name, "is not allowed here"),
            Self::Caller(name) => (name, "is not a note caller"),
        };
        write!(f, "`{name}` {why}")
    }
}

impl std::error::Error for Refused {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Char,
    Note,
    Part,
}

/// An open marker, written when its first content arrives.
#[derive(Debug, Clone)]
struct Span {
    role: Role,
    name: String,
    /// A note's caller, or a word's attribute list with its `|`.
    extra: String,
    written: bool,
}

/// Writes one book.
#[derive(Debug, Clone)]
pub struct UsfmWriter {
    out: String,
    spans: Vec<Span>,
    /// The open paragraph's context; `None` outside one.
    block: Option<SpecContext>,
    /// How far into the book's positional contexts the paragraphs have got.
    band: SpecContext,
    /// `out`'s length just after a marker's delimiter, where a space would be surplus.
    fresh: usize,
}

impl UsfmWriter {
    /// Starts a book with `\id`, `\usfm` and a line for each name that isn't empty.
    pub fn new(book: BookKey, names: &Names) -> Self {
        Self::new_with_id(book, "", names)
    }

    /// [`new`](Self::new), with text after the code on the `\id` line.
    pub fn new_with_id(book: BookKey, id: &str, names: &Names) -> Self {
        let mut writer = Self::empty(None, SpecContext::BookIdentification);
        writer.line("id");
        writer.text(&book.to_string());
        writer.text(" ");
        writer.text(id);
        writer.line("usfm");
        writer.text("3.1");
        for (marker, name) in [
            ("h", names.h),
            ("toc1", names.toc1),
            ("toc2", names.toc2),
            ("toc3", names.toc3),
            ("mt1", names.mt1),
        ] {
            if !name.is_empty() {
                let placed = writer.paragraph_as(marker);
                debug_assert_eq!(placed, Ok(()));
                writer.text(name);
            }
        }
        writer
    }

    /// Starts inside a chapter's paragraph with nothing written, for verses on their own.
    pub fn fragment() -> Self {
        Self::empty(Some(SpecContext::Para), SpecContext::ChapterContent)
    }

    fn empty(block: Option<SpecContext>, band: SpecContext) -> Self {
        Self {
            out: String::new(),
            spans: Vec::new(),
            block,
            band,
            fresh: 0,
        }
    }

    /// Starts a chapter.
    pub fn chapter(&mut self, number: u32) {
        self.line("c");
        let _ = write!(self.out, "{number}");
        self.block = None;
        self.band = SpecContext::ChapterContent;
    }

    /// Starts a `\p`.
    pub fn paragraph(&mut self) {
        self.line("p");
        self.block = Some(SpecContext::Para);
    }

    /// Starts a paragraph by its marker: `q1`, `d`, `s1`, `ip`.
    pub fn paragraph_as(&mut self, marker: &str) -> Result<(), Refused> {
        let idx = find(marker)
            .filter(|&idx| {
                generated::kind(idx) == MarkerKind::Paragraph
                    && generated::opens_scope(idx) == Some(ScopeKind::Para)
            })
            .ok_or_else(|| Refused::NotAParagraph(marker.to_owned()))?;
        current(idx, marker)?;
        let next = SpecContext::ALL
            .into_iter()
            .filter(|ctx| ctx.is_positional() && generated::allowed_in(idx, *ctx))
            .find(|ctx| *ctx >= self.band)
            .filter(|ctx| *ctx == self.band || *ctx != SpecContext::ChapterContent)
            .ok_or_else(|| Refused::Misplaced(marker.to_owned()))?;
        self.band = next;
        self.line(marker);
        self.block = generated::contributes_context(idx);
        Ok(())
    }

    /// Starts a verse: `1`, `4a`, `12-14`.
    pub fn verse(&mut self, designator: &str) {
        self.line("v");
        self.out.push_str(designator);
        self.out.push(' ');
        self.fresh = self.out.len();
    }

    /// Opens a character marker by name: `add`, `wj`, `nd`. Inside another it is `\+nd`.
    pub fn open(&mut self, marker: &str) -> Result<(), Refused> {
        let idx = find(marker)
            .filter(|&idx| {
                generated::kind(idx) == MarkerKind::Character
                    && generated::opens_scope(idx) == Some(ScopeKind::Character)
                    && generated::payload(idx) == Payload::None
            })
            .ok_or_else(|| Refused::NotACharacter(marker.to_owned()))?;
        current(idx, marker)?;
        if generated::defined_attributes(idx)
            .iter()
            .any(|(_, status)| *status == AttrStatus::Required)
        {
            return Err(Refused::NeedsAttributes(marker.to_owned()));
        }
        let peer = self.note_at().is_some() && is_part(idx);
        if peer
            || !self
                .context()
                .is_some_and(|c| generated::allowed_in(idx, c))
        {
            return Err(Refused::Misplaced(marker.to_owned()));
        }
        self.push(Role::Char, marker, String::new());
        Ok(())
    }

    /// Opens a `\w`, for a word with markers inside it; [`close`](Self::close) ends it.
    pub fn open_word(&mut self, attributes: &[(&str, &str)]) -> Result<(), UnknownAttribute> {
        if let Some((name, _)) = attributes.iter().find(|(name, _)| !allowed(name)) {
            return Err(UnknownAttribute((*name).to_owned()));
        }
        let mut list = String::new();
        for (at, (name, value)) in attributes.iter().enumerate() {
            list.push(if at == 0 { '|' } else { ' ' });
            list.push_str(name);
            list.push_str("=\"");
            push_value(&mut list, value);
            list.push('"');
        }
        self.push(Role::Char, "w", list);
        Ok(())
    }

    /// Closes the innermost open character marker, if the current note part or verse has one.
    pub fn close(&mut self) {
        if self.spans.last().is_some_and(|s| s.role == Role::Char) {
            self.close_to(self.spans.len() - 1);
        }
    }

    /// Opens a note at its first part: `note("f", "+", "ft")`, `note("x", "-", "xt")`.
    pub fn note(&mut self, marker: &str, caller: &str, part: &str) -> Result<(), Refused> {
        let idx = find(marker)
            .filter(|&idx| generated::kind(idx) == MarkerKind::Note)
            .ok_or_else(|| Refused::NotANote(marker.to_owned()))?;
        current(idx, marker)?;
        if self.note_at().is_some()
            || !self
                .context()
                .is_some_and(|c| generated::allowed_in(idx, c))
        {
            return Err(Refused::Misplaced(marker.to_owned()));
        }
        if caller.is_empty()
            || caller.len() > 3
            || caller.contains(|c: char| c.is_whitespace() || c == '\\' || c == '|')
        {
            return Err(Refused::Caller(caller.to_owned()));
        }
        part_of(idx, part)?;
        self.push(Role::Note, marker, caller.to_owned());
        self.push(Role::Part, part, String::new());
        Ok(())
    }

    /// Starts the open note's next part (`\fq`, `\ft`, `\xo`), ending the one before.
    pub fn part(&mut self, marker: &str) -> Result<(), Refused> {
        let at = self
            .note_at()
            .ok_or_else(|| Refused::NotAPart(marker.to_owned()))?;
        let note = find(&self.spans[at].name).unwrap_or(generated::UNRESOLVED);
        part_of(note, marker)?;
        self.close_to(at + 1);
        self.push(Role::Part, marker, String::new());
        Ok(())
    }

    /// Closes the open note, if there is one.
    pub fn end_note(&mut self) {
        if let Some(at) = self.note_at() {
            self.close_to(at);
        }
    }

    /// Writes a `\w`, or nothing when an attribute name is refused.
    pub fn word(
        &mut self,
        word: &str,
        attributes: &[(&str, &str)],
    ) -> Result<(), UnknownAttribute> {
        self.open_word(attributes)?;
        self.text(word);
        self.close();
        Ok(())
    }

    /// Writes text. A space at the start of a marker's text goes before the marker.
    pub fn text(&mut self, text: &str) {
        for c in text.chars() {
            match c {
                ' ' | '\t' | '\r' | '\n' => self.space(if c == '\t' { c } else { ' ' }),
                _ => {
                    self.write_openers();
                    match c {
                        '\\' | '|' | '~' => self.out.extend(['\\', c]),
                        '/' if self.out.ends_with('/') => self.out.push_str("\\/"),
                        _ => self.out.push(c),
                    }
                }
            }
        }
    }

    /// The book.
    pub fn finish(mut self) -> String {
        self.end_line();
        self.out
    }

    fn space(&mut self, c: char) {
        let waiting = |role: Role| self.spans.iter().any(|s| !s.written && s.role == role);
        if self.out.len() != self.fresh && !waiting(Role::Note) {
            self.out.push(c);
        }
    }

    fn push(&mut self, role: Role, name: &str, extra: String) {
        self.spans.push(Span {
            role,
            name: name.to_owned(),
            extra,
            written: false,
        });
    }

    fn write_openers(&mut self) {
        let Some(from) = self.spans.iter().position(|s| !s.written) else {
            return;
        };
        for at in from..self.spans.len() {
            let plus = if self.nested(at) { "+" } else { "" };
            let span = &mut self.spans[at];
            span.written = true;
            let _ = write!(self.out, "\\{plus}{} ", span.name);
            if span.role == Role::Note {
                let _ = write!(self.out, "{} ", span.extra);
            }
        }
        self.fresh = self.out.len();
    }

    /// Whether a span is a character marker with another, or a note's part, around it.
    fn nested(&self, at: usize) -> bool {
        self.spans[at].role == Role::Char && at > 0
    }

    fn close_to(&mut self, depth: usize) {
        while self.spans.len() > depth {
            let plus = if self.nested(self.spans.len() - 1) {
                "+"
            } else {
                ""
            };
            let Some(span) = self.spans.pop().filter(|s| s.written) else {
                continue;
            };
            let name = &span.name;
            let _ = match span.role {
                Role::Char => write!(self.out, "{}\\{plus}{name}*", span.extra),
                Role::Note => write!(self.out, "\\{name}*"),
                Role::Part => Ok(()),
            };
        }
    }

    fn note_at(&self) -> Option<usize> {
        self.spans.iter().position(|s| s.role == Role::Note)
    }

    /// What the next marker is inside of: the open note, else the paragraph.
    fn context(&self) -> Option<SpecContext> {
        match self.note_at() {
            Some(at) => generated::contributes_context(find(&self.spans[at].name)?),
            None => self.block,
        }
    }

    fn line(&mut self, marker: &str) {
        self.end_line();
        let _ = write!(self.out, "\\{marker} ");
        self.fresh = self.out.len();
    }

    fn end_line(&mut self) {
        self.close_to(0);
        self.out.truncate(self.out.trim_end_matches(' ').len());
        if !self.out.is_empty() && !self.out.ends_with('\n') {
            self.out.push('\n');
        }
    }
}

fn push_value(out: &mut String, value: &str) {
    for c in value.chars() {
        match c {
            '\\' | '|' => out.extend(['\\', c]),
            '"' | '\r' | '\n' => {
                let _ = write!(out, "\\u{:04X}", u32::from(c));
            }
            _ => out.push(c),
        }
    }
}

/// The marker table's row for a name written without `\`, `+`, `*` or `-s`.
fn find(marker: &str) -> Option<MarkerIdx> {
    let plain = marker
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
    let idx = generated::marker_idx(marker.as_bytes(), SpellingShape::PlainOnly);
    (plain && idx != generated::UNRESOLVED).then_some(idx)
}

fn current(idx: MarkerIdx, marker: &str) -> Result<(), Refused> {
    if generated::deprecated(idx) {
        return Err(Refused::Deprecated(marker.to_owned()));
    }
    Ok(())
}

/// A marker that starts a part of a note, ended by the next part.
fn is_part(idx: MarkerIdx) -> bool {
    generated::closing(idx) == ClosingBehavior::OptionalExplicitUntilNoteEnd
}

fn part_of(note: MarkerIdx, part: &str) -> Result<(), Refused> {
    let inside = generated::contributes_context(note);
    let idx = find(part)
        .filter(|&idx| is_part(idx) && inside.is_some_and(|c| generated::allowed_in(idx, c)))
        .ok_or_else(|| Refused::NotAPart(part.to_owned()))?;
    current(idx, part)
}

fn allowed(name: &str) -> bool {
    if let Some(own) = name.strip_prefix("x-") {
        return !own.is_empty()
            && own
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    }
    let w = generated::marker_idx(b"w", SpellingShape::PlainOnly);
    !name.is_empty() && matches!(resolve(name.as_bytes(), w), AttrResolution::Defined { .. })
}

/// The string a span of text or an attribute value stands for (`a\|b` → `a|b`).
pub fn unescape(span: &str) -> Cow<'_, str> {
    if !span.contains('\\') {
        return Cow::Borrowed(span);
    }
    let mut out = String::with_capacity(span.len());
    let mut rest = span;
    while let Some(at) = rest.find('\\') {
        out.push_str(&rest[..at]);
        let (c, len) = escaped(&rest[at + 1..]).unwrap_or(('\\', 0));
        out.push(c);
        rest = &rest[at + 1 + len..];
    }
    out.push_str(rest);
    Cow::Owned(out)
}

/// The character an escape names, and its length after the backslash.
pub(crate) fn escaped(after: &str) -> Option<(char, usize)> {
    let first = after.chars().next()?;
    if matches!(first, '\\' | '|' | '~' | '/' | '"' | '=') {
        return Some((first, 1));
    }
    let &(_, width) = USV_ESCAPE_LETTERS
        .iter()
        .find(|(letter, _)| *letter == first)?;
    let digits = after.get(1..1 + width)?;
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let c = char::from_u32(u32::from_str_radix(digits, 16).ok()?)?;
    Some((c, 1 + width))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TokenKind;
    use crate::attributes::{AttrEvent, attrs};

    const NAMES: Names = Names {
        h: "Genesis",
        toc1: "Genesis",
        toc2: "Genesis",
        toc3: "Gen",
        mt1: "Genesis",
    };

    fn verse_one() -> UsfmWriter {
        let mut book = UsfmWriter::new(BookKey::new(*b"GEN"), &NAMES);
        book.chapter(1);
        book.paragraph();
        book.verse("1");
        book
    }

    /// Each `\w` as onion reads it, unescaped: the word, then its attributes.
    type Read = Vec<(String, Vec<(String, String)>)>;

    fn words(usfm: &str) -> Read {
        let tokens = crate::lex(usfm);
        let cst = crate::cst::build(&tokens);
        let report = crate::lint::lint(usfm.as_bytes(), &tokens, &cst);
        assert_eq!(report.observations, vec![], "{usfm}");

        let mut words: Read = Vec::new();
        let mut open = false;
        for token in &tokens {
            let span = &usfm[token.start as usize..token.end() as usize];
            match token.kind() {
                TokenKind::Marker { .. } => {
                    open = span == "\\w ";
                    if open {
                        words.push(Default::default());
                    }
                }
                TokenKind::ClosingMarker { .. } => open = false,
                TokenKind::Text if open => {
                    words.last_mut().unwrap().0 += &unescape(span);
                }
                TokenKind::AttrList => {
                    let list = &mut words.last_mut().unwrap().1;
                    for event in attrs(usfm.as_bytes(), token) {
                        let AttrEvent::Attr(attr) = event else {
                            panic!("{event:?} in {span}");
                        };
                        let text = |bytes| std::str::from_utf8(bytes).unwrap();
                        list.push((
                            text(attr.name).to_owned(),
                            unescape(text(attr.value)).into_owned(),
                        ));
                    }
                }
                _ => {}
            }
        }
        words
    }

    #[test]
    fn a_small_book_is_written_as_the_doc_shows_and_lints_clean() {
        let mut book = verse_one();
        let attributes = [
            ("lemma", "בְּ"),
            ("strong", "H9003"),
            ("srcloc", "o010010010011"),
        ];
        book.word("בְּ", &attributes).unwrap();
        book.text(" ");
        book.word("רֵאשִׁית", &[]).unwrap();
        book.text(" ");
        book.verse("2");
        book.text("a|b");
        book.verse("2a");
        book.text("c");
        book.chapter(2);
        book.paragraph();
        book.verse("1-2");
        book.word("x", &[("x-morph", "N"), ("lemma", "y")]).unwrap();
        let usfm = book.finish();
        assert_eq!(
            usfm,
            "\\id GEN\n\\usfm 3.1\n\\h Genesis\n\\toc1 Genesis\n\\toc2 Genesis\n\\toc3 Gen\n\
             \\mt1 Genesis\n\\c 1\n\\p\n\
             \\v 1 \\w בְּ|lemma=\"בְּ\" strong=\"H9003\" srcloc=\"o010010010011\"\\w* \\w רֵאשִׁית\\w*\n\
             \\v 2 a\\|b\n\\v 2a c\n\\c 2\n\\p\n\\v 1-2 \\w x|x-morph=\"N\" lemma=\"y\"\\w*\n"
        );
        let read = words(&usfm);
        assert_eq!(read.len(), 3);
        assert_eq!(
            read[0].1,
            attributes.map(|(name, value)| (name.to_owned(), value.to_owned()))
        );
        assert_eq!(read[1], ("רֵאשִׁית".to_owned(), vec![]));
    }

    #[test]
    fn markup_characters_round_trip_in_words_and_values() {
        for text in [
            "a|b",
            "|",
            "a\\b",
            "\\",
            "\\w*",
            "\\u0041",
            "a~b",
            "a//b",
            "///",
            "a/",
            "say \"hi\"",
            "x=\"y\"",
        ] {
            let mut book = verse_one();
            book.word(text, &[("lemma", text), ("x-own", text)])
                .unwrap();
            book.word(text, &[]).unwrap();
            let usfm = book.finish();
            let own = |name: &str| (name.to_owned(), text.to_owned());
            assert_eq!(
                words(&usfm),
                vec![
                    (text.to_owned(), vec![own("lemma"), own("x-own")]),
                    (text.to_owned(), vec![]),
                ],
                "{usfm}"
            );
        }
    }

    #[test]
    fn text_never_becomes_markup() {
        let mut book = verse_one();
        book.text("\\p a~b /");
        book.text("/ c\n\\c 2");
        let usfm = book.finish();
        assert!(
            usfm.ends_with("\\v 1 \\\\p a\\~b /\\/ c \\\\c 2\n"),
            "{usfm}"
        );
        assert!(words(&usfm).is_empty());
    }

    #[test]
    fn a_line_break_in_a_value_round_trips() {
        let mut book = verse_one();
        book.word("a\nb", &[("x-own", "a\r\nb")]).unwrap();
        let read = words(&book.finish());
        assert_eq!(
            read,
            vec![("a b".into(), vec![("x-own".into(), "a\r\nb".into())])]
        );
    }

    #[test]
    fn a_name_w_does_not_define_is_refused_and_writes_nothing() {
        for name in ["morph", "Lemma", "", "x-", "x-a b", "x-a\"", "z-own", "src"] {
            let mut book = verse_one();
            let before = book.out.clone();
            assert_eq!(
                book.word("a", &[("lemma", "a"), (name, "b")]),
                Err(UnknownAttribute(name.to_owned()))
            );
            assert_eq!(book.out, before);
        }
    }

    #[test]
    fn an_empty_name_gets_no_line() {
        let book = UsfmWriter::new(BookKey::new(*b"GEN"), &Names::default());
        assert_eq!(book.finish(), "\\id GEN\n\\usfm 3.1\n");
    }

    #[test]
    fn unescape_leaves_what_is_not_an_escape() {
        assert_eq!(unescape("a\\\"b"), "a\"b");
        assert_eq!(unescape("\\U0001F600"), "😀");
        for span in ["plain ~", "\\", "\\u12", "\\q", "\\uD800"] {
            assert_eq!(unescape(span), span);
        }
    }

    #[track_caller]
    fn clean(usfm: &str) {
        let tokens = crate::lex(usfm);
        let cst = crate::cst::build(&tokens);
        let report = crate::lint::lint(usfm.as_bytes(), &tokens, &cst);
        assert_eq!(report.observations, vec![], "{usfm}");
    }

    /// The writer's lines after `\\p`, once the book they end is known to lint clean.
    #[track_caller]
    fn body(book: UsfmWriter) -> String {
        let usfm = book.finish();
        clean(&usfm);
        usfm.split_once("\\p\n").unwrap().1.to_owned()
    }

    #[test]
    fn words_of_jesus_hold_words_and_a_footnote() {
        let mut book = verse_one();
        book.word("He", &[]).unwrap();
        book.text(" said, ");
        book.open("wj").unwrap();
        book.word("Suffer", &[("strong", "G863")]).unwrap();
        book.text(" ");
        book.open("add").unwrap();
        book.text("it to ");
        book.word("be", &[("strong", "G1")]).unwrap();
        book.close();
        book.note("f", "+", "fr").unwrap();
        book.text("1:1 ");
        book.part("fq").unwrap();
        book.text("be: ");
        book.part("ft").unwrap();
        book.text("Or, ");
        book.open("nd").unwrap();
        book.word("Lord", &[("strong", "G2962")]).unwrap();
        book.end_note();
        book.text(" so");
        book.close();
        book.text(" now.");
        assert_eq!(
            body(book),
            "\\v 1 \\w He\\w* said, \\wj \\+w Suffer|strong=\"G863\"\\+w* \\+add it to \
             \\+w be|strong=\"G1\"\\+w*\\+add*\\f + \\fr 1:1 \\fq be: \\ft Or, \\+nd \
             \\+w Lord|strong=\"G2962\"\\+w*\\+nd*\\f* so\\wj* now.\n"
        );
    }

    #[test]
    fn a_word_holds_a_marker_and_keeps_its_attributes() {
        let mut book = verse_one();
        book.open_word(&[("strong", "H3068")]).unwrap();
        book.text("the ");
        book.open("nd").unwrap();
        book.text("Lord");
        book.close();
        book.close();
        assert_eq!(
            body(book),
            "\\v 1 \\w the \\+nd Lord\\+nd*|strong=\"H3068\"\\w*\n"
        );
    }

    #[test]
    fn a_cross_reference_takes_its_own_parts() {
        let mut book = verse_one();
        book.text("a");
        book.note("x", "-", "xo").unwrap();
        book.text("1:1 ");
        assert_eq!(book.part("nd"), Err(Refused::NotAPart("nd".into())));
        book.part("xt").unwrap();
        book.text("Jhn 1:1");
        book.end_note();
        assert_eq!(body(book), "\\v 1 a\\x - \\xo 1:1 \\xt Jhn 1:1\\x*\n");
    }

    #[test]
    fn every_character_marker_of_the_table_is_written_clean_or_refused() {
        let mut written = 0;
        for row in crate::tables::rows::ROWS {
            let mut book = verse_one();
            if book.open(row.marker).is_err() {
                continue;
            }
            book.text("a");
            book.open("add").unwrap();
            book.text("b");
            book.close();
            book.close();
            body(book);
            written += 1;
        }
        assert!(written > 25, "{written}");
    }

    #[test]
    fn every_paragraph_marker_of_the_table_is_written_clean_or_refused() {
        let mut written = 0;
        for row in crate::tables::rows::ROWS {
            for chaptered in [false, true] {
                let mut book = UsfmWriter::new(BookKey::new(*b"GEN"), &Names::default());
                if chaptered {
                    book.chapter(1);
                }
                if book.paragraph_as(row.marker).is_err() {
                    continue;
                }
                if row.marker != "b" {
                    book.text("a");
                }
                if !chaptered {
                    book.chapter(1);
                }
                book.paragraph();
                book.verse("1");
                book.text("b");
                clean(&book.finish());
                written += 1;
            }
        }
        assert!(written > 40, "{written}");
    }

    #[test]
    fn paragraphs_by_name_and_verses_end_what_is_open() {
        let mut book = UsfmWriter::new_with_id(BookKey::new(*b"PSA"), "Tiny", &NAMES);
        book.paragraph_as("ip").unwrap();
        book.text("On psalms");
        book.chapter(1);
        book.paragraph_as("s1").unwrap();
        book.text("Two ways");
        book.paragraph_as("d").unwrap();
        book.text("A psalm");
        book.paragraph_as("q1").unwrap();
        book.verse("1");
        book.open("wj").unwrap();
        book.text("a ");
        book.paragraph_as("q2").unwrap();
        book.open("wj").unwrap();
        book.text("b");
        book.note("f", "+", "ft").unwrap();
        book.text("n");
        book.verse("2");
        book.text("c");
        let usfm = book.finish();
        clean(&usfm);
        assert!(usfm.starts_with("\\id PSA Tiny\n\\usfm 3.1\n"), "{usfm}");
        assert!(
            usfm.ends_with(
                "\\ip On psalms\n\\c 1\n\\s1 Two ways\n\\d A psalm\n\\q1\n\\v 1 \\wj a \\wj*\n\
                 \\q2 \\wj b\\f + \\ft n\\f*\\wj*\n\\v 2 c\n"
            ),
            "{usfm}"
        );
    }

    #[test]
    fn an_edge_space_stays_outside_and_an_empty_span_is_not_written() {
        let mut book = verse_one();
        book.text(" a");
        book.open("add").unwrap();
        book.text(" b");
        book.close();
        book.open("add").unwrap();
        book.text(" ");
        book.close();
        book.text("c");
        book.note("f", "+", "ft").unwrap();
        book.end_note();
        book.note("f", "+", "ft").unwrap();
        book.text(" n");
        book.end_note();
        assert_eq!(body(book), "\\v 1 a \\add b\\add* c\\f + \\ft n\\f*\n");
    }

    #[test]
    fn a_marker_of_another_kind_is_refused_and_writes_nothing() {
        let mut book = verse_one();
        let before = book.out.clone();
        for name in [
            "add", "f", "v", "c", "cp", "id", "q9", "zz", "", "\\p", "p p", "ts",
        ] {
            assert_eq!(
                book.paragraph_as(name),
                Err(Refused::NotAParagraph(name.into()))
            );
        }
        for name in ["p", "f", "v", "va", "pb", "qt1-s", "+nd", "nd*", "fig"] {
            assert_eq!(book.open(name), Err(Refused::NotACharacter(name.into())));
        }
        assert_eq!(book.open("addpn"), Err(Refused::Deprecated("addpn".into())));
        assert_eq!(book.open("ior"), Err(Refused::Misplaced("ior".into())));
        assert_eq!(
            book.paragraph_as("is1"),
            Err(Refused::Misplaced("is1".into()))
        );
        assert_eq!(
            book.note("ft", "+", "ft"),
            Err(Refused::NotANote("ft".into()))
        );
        assert_eq!(book.part("ft"), Err(Refused::NotAPart("ft".into())));
        for caller in ["", "a b", "\\", "|", "note"] {
            assert_eq!(
                book.note("f", caller, "ft"),
                Err(Refused::Caller(caller.into()))
            );
        }
        assert_eq!(
            book.note("f", "+", "nd"),
            Err(Refused::NotAPart("nd".into()))
        );
        book.note("f", "+", "ft").unwrap();
        assert_eq!(
            book.note("f", "+", "ft"),
            Err(Refused::Misplaced("f".into()))
        );
        assert_eq!(book.open("fq"), Err(Refused::Misplaced("fq".into())));
        book.end_note();
        book.close();
        assert_eq!(book.out, before);

        let mut front = UsfmWriter::new(BookKey::new(*b"GEN"), &NAMES);
        for name in ["q1", "d", "h"] {
            assert_eq!(
                front.paragraph_as(name),
                Err(Refused::Misplaced(name.into()))
            );
        }
    }

    #[test]
    fn a_fragment_has_no_header() {
        let mut verses = UsfmWriter::fragment();
        verses.verse("3");
        verses.open("nd").unwrap();
        verses.text("Lord");
        assert_eq!(verses.finish(), "\\v 3 \\nd Lord\\nd*\n");
    }
}
