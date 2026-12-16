//! USFM from words and their attributes.
//!
//! ```text
//! chapter(1) paragraph() verse("1") word("In", &[("lemma", "in")]) text(" a|b")
//!   →  \c 1
//!      \p
//!      \v 1 \w In|lemma="in"\w* a\|b
//! ```
//!
//! The escapes and the attribute names allowed: `writer.md`.

use std::borrow::Cow;
use std::fmt::{self, Write as _};

use mise::books::BookKey;

use crate::attributes::{AttrResolution, resolve};
use crate::tables::generated;
use crate::tables::schema::{SpellingShape, USV_ESCAPE_LETTERS};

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

/// Writes one book.
#[derive(Debug, Clone)]
pub struct UsfmWriter {
    out: String,
}

impl UsfmWriter {
    /// Starts a book with `\id`, `\usfm` and a line for each name that isn't empty.
    pub fn new(book: BookKey, names: &Names) -> Self {
        let mut writer = Self {
            out: format!("\\id {book}\n\\usfm 3.1\n"),
        };
        for (marker, name) in [
            ("h", names.h),
            ("toc1", names.toc1),
            ("toc2", names.toc2),
            ("toc3", names.toc3),
            ("mt1", names.mt1),
        ] {
            if !name.is_empty() {
                writer.line(marker);
                writer.out.push(' ');
                writer.text(name);
            }
        }
        writer
    }

    /// Starts a chapter.
    pub fn chapter(&mut self, number: u32) {
        self.line("c");
        let _ = writeln!(self.out, " {number}");
    }

    /// Starts a `\p`.
    pub fn paragraph(&mut self) {
        self.line("p");
        self.out.push('\n');
    }

    /// Starts a verse: `1`, `4a`, `12-14`.
    pub fn verse(&mut self, designator: &str) {
        self.line("v");
        self.out.push(' ');
        self.out.push_str(designator);
        self.out.push(' ');
    }

    /// Writes a `\w`, or nothing when an attribute name is refused.
    pub fn word(
        &mut self,
        word: &str,
        attributes: &[(&str, &str)],
    ) -> Result<(), UnknownAttribute> {
        if let Some((name, _)) = attributes.iter().find(|(name, _)| !allowed(name)) {
            return Err(UnknownAttribute((*name).to_owned()));
        }
        self.out.push_str("\\w ");
        self.text(word);
        for (at, (name, value)) in attributes.iter().enumerate() {
            self.out.push(if at == 0 { '|' } else { ' ' });
            self.out.push_str(name);
            self.out.push_str("=\"");
            self.value(value);
            self.out.push('"');
        }
        self.out.push_str("\\w*");
        Ok(())
    }

    /// Writes text between words.
    pub fn text(&mut self, text: &str) {
        for c in text.chars() {
            match c {
                '\\' | '|' | '~' => self.out.extend(['\\', c]),
                '/' if self.out.ends_with('/') => self.out.push_str("\\/"),
                '\r' | '\n' => self.out.push(' '),
                _ => self.out.push(c),
            }
        }
    }

    /// The book.
    pub fn finish(mut self) -> String {
        self.end_line();
        self.out
    }

    fn value(&mut self, value: &str) {
        for c in value.chars() {
            match c {
                '\\' | '|' => self.out.extend(['\\', c]),
                '"' | '\r' | '\n' => {
                    let _ = write!(self.out, "\\u{:04X}", u32::from(c));
                }
                _ => self.out.push(c),
            }
        }
    }

    fn line(&mut self, marker: &str) {
        self.end_line();
        self.out.push('\\');
        self.out.push_str(marker);
    }

    fn end_line(&mut self) {
        self.out.truncate(self.out.trim_end_matches(' ').len());
        if !self.out.ends_with('\n') {
            self.out.push('\n');
        }
    }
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
fn escaped(after: &str) -> Option<(char, usize)> {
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
}
