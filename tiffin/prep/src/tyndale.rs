//! Tyndale Open Study Notes: StudyNotes.xml and BookIntros.xml.
//!
//! ```text
//! <item name="Gen.1.3-13" typename="StudyNote">        \p \v 3
//!   <p class="sn-text">                                \zitem-s |x-to="13"\*
//!     <span class="sn-ref">1:3-13</span>               \p In the first three days, God formed …
//!     In the first three days, God formed …            \zitem-e\*
//! <item name="Gen.1.1-2.3">                            \zitem-s |x-to="2:3"\*
//! <span class="sn-excerpt">The <span                   \zq The \+nd Lord\+nd*\zq*
//!   class="sn-excerpt-divine-name">Lord</span></span>
//! <span class="hebrew">’elohim</span>                  \tl ’elohim\tl*
//! <a href="?bref=Gen.1.22-25">1:22-25</a>              \ref 1:22-25|loc="GEN 1:22-25"\ref*
//! <a href="?bref=Pr.8.22-31">Prov 8:22-31</a>          Prov 8:22-31, and a bref finding
//! <p class="intro-h1">Setting</p>                      \is1 Setting
//! <p class="intro-body-fl-sp"><span                    \is2 Myth.
//!   class="intro-h2">Myth.</span> Mythological …      \im Mythological …
//! ```
//!
//! An item's book comes from its name through canon's OSIS ids plus Tyndale's
//! own spellings (`Pr`, `ISam`, `IJn`, `Hagg`); a link's `bref` takes canon's
//! ids only, and one that needs Tyndale's is a `bref-tyndale-alias` finding.

use mise::books::BookKey;
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use reference::{Address, Point, Reference};

use super::out::{self, BookOut};
use super::{Book, Error, Finding, Sink};
use tiffin::Container;

pub(crate) const TITLE: &str = "Tyndale Open Study Notes";

pub(crate) fn is_tyndale(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(512)];
    let head = String::from_utf8_lossy(head);
    head.contains("<items release=") && head.contains("product=\"TyndaleOpenStudyNotes\"")
}

pub(crate) fn read(container: &Container, sink: &mut Sink) -> Result<Vec<Book>, Error> {
    let mut books: Vec<(BookKey, BookOut)> = Vec::new();
    for name in ["BookIntros.xml", "StudyNotes.xml"] {
        if let Some((_, bytes)) = container.files.iter().find(|(p, _)| p == name) {
            let text = std::str::from_utf8(bytes).map_err(|_| Error::NotUtf8(name.to_owned()))?;
            sink.source_bytes += bytes.len();
            file(name, text, &mut books, sink)?;
        }
    }
    books.sort_by_key(|(book, _)| mise::books::canonical_rank(*book));
    Ok(books
        .into_iter()
        .map(|(book, out)| Book {
            book,
            usfm: out.write(book, TITLE),
        })
        .collect())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Frame {
    Char(&'static str),
    Link(&'static str),
    Skip,
    Plain,
    Para,
    Heading,
}

struct Item {
    name: String,
    refs: String,
    intro: bool,
    /// The item's USFM so far.
    body: String,
    /// The open paragraph's marker, and buffers: the paragraph, then a run-in heading.
    para: Option<&'static str>,
    bufs: Vec<String>,
    frames: Vec<(Frame, String)>,
    sidebar: bool,
}

fn file(
    path: &str,
    text: &str,
    books: &mut Vec<(BookKey, BookOut)>,
    sink: &mut Sink,
) -> Result<(), Error> {
    let fail = |message: String| Error::Xml {
        path: path.to_owned(),
        message,
    };
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(false);
    let mut item: Option<Item> = None;
    let mut field: Option<&'static str> = None;
    let mut title = String::new();
    loop {
        let event = reader.read_event().map_err(|e| fail(e.to_string()))?;
        match event {
            Event::Start(start) => {
                let name = start.name().as_ref().to_owned();
                let attr = |key: &str| attribute(&start, key);
                match (name.as_str(), item.as_mut()) {
                    ("items", None) => {}
                    ("item", None) => {
                        title.clear();
                        let name = attr("name").unwrap_or_default();
                        item = Some(Item {
                            intro: attr("typename").as_deref() == Some("BookIntro"),
                            name,
                            refs: String::new(),
                            body: String::new(),
                            para: None,
                            bufs: Vec::new(),
                            frames: Vec::new(),
                            sidebar: false,
                        });
                    }
                    ("refs", Some(_)) => field = Some("refs"),
                    ("title", Some(_)) => field = Some("title"),
                    ("body", Some(_)) => {}
                    (_, Some(it)) => it.open(&name, &start, path, sink),
                    (_, None) => sink
                        .findings
                        .push(Finding::new("unknown-element", path, &name)),
                }
            }
            Event::Empty(start) => {
                if let Some(it) = item.as_mut() {
                    let name = start.name().as_ref().to_owned();
                    it.open(&name, &start, path, sink);
                    it.close();
                }
            }
            Event::End(end) => match (end.name().as_ref(), item.as_mut()) {
                ("item", Some(_)) => {
                    let Some(mut it) = item.take() else { continue };
                    it.end_para();
                    if it.sidebar {
                        out::line(&mut it.body, "esbe", "");
                    }
                    place(it, &title, path, books, sink);
                }
                ("refs" | "title", _) => field = None,
                ("body" | "items", _) => {}
                (_, Some(it)) => it.close(),
                _ => {}
            },
            Event::Text(t) => {
                let s = t.xml10_content();
                push_text(&mut item, field, &mut title, &s);
            }
            Event::CData(c) => {
                let s = c.into_inner().into_owned();
                push_text(&mut item, field, &mut title, &s);
            }
            Event::GeneralRef(r) => {
                let c = match r.resolve_char_ref().map_err(|e| fail(e.to_string()))? {
                    Some(c) => c,
                    None => match r.as_ref() {
                        "amp" => '&',
                        "lt" => '<',
                        "gt" => '>',
                        "quot" => '"',
                        "apos" => '\'',
                        _ => '\u{fffd}',
                    },
                };
                push_text(&mut item, field, &mut title, c.encode_utf8(&mut [0; 4]));
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(())
}

fn push_text(item: &mut Option<Item>, field: Option<&str>, title: &mut String, s: &str) {
    let Some(it) = item.as_mut() else { return };
    match field {
        Some("refs") => it.refs.push_str(s),
        Some(_) => title.push_str(s),
        None => it.text(s),
    }
}

fn attribute(start: &BytesStart<'_>, key: &str) -> Option<String> {
    start
        .attributes()
        .with_checks(false)
        .flatten()
        .find(|a| a.key.as_ref() == key)
        .and_then(|a| {
            a.normalized_value(XmlVersion::Implicit1_0)
                .ok()
                .map(|v| v.into_owned())
        })
}

fn place(it: Item, title: &str, path: &str, books: &mut Vec<(BookKey, BookOut)>, sink: &mut Sink) {
    let name = if it.intro {
        it.refs.trim()
    } else {
        it.name.as_str()
    };
    let Some(range) = osis(name, true) else {
        sink.findings
            .push(Finding::new("bad-item-name", path, name));
        return;
    };
    let at = match books.iter().position(|(b, _)| *b == range.book) {
        Some(at) => at,
        None => {
            books.push((range.book, BookOut::default()));
            books.len() - 1
        }
    };
    if range.part {
        sink.findings.push(Finding::new("verse-part", path, name));
    }
    let out = &mut books[at].1;
    if it.intro {
        let mut title_line = String::new();
        out::text(&mut title_line, title.trim());
        out::line(&mut out.intro, "imt1", &title_line);
        out.intro.push_str(&it.body);
        return;
    }
    match range.from {
        (chapter, Some(0)) => {
            sink.findings.push(Finding::new("title-note", path, name));
            out.chapter(chapter).intro.push_str(&it.body);
        }
        (chapter, Some(verse)) => {
            let to = match range.to {
                Some((c, Some(v))) => Some((c, v)),
                _ => None,
            };
            out.item(chapter, verse, to, Vec::new(), it.body);
        }
        (chapter, None) => {
            sink.findings.push(Finding::new("chapter-item", path, name));
            out.chapter(chapter).intro.push_str(&it.body);
        }
    }
}

impl Item {
    fn buf(&mut self) -> &mut String {
        if self.bufs.is_empty() {
            self.bufs.push(String::new());
        }
        self.bufs.last_mut().unwrap_or_else(|| unreachable!())
    }

    fn text(&mut self, s: &str) {
        if self.frames.iter().any(|(f, _)| *f == Frame::Skip) {
            return;
        }
        if self.para.is_none() && s.trim().is_empty() {
            return;
        }
        let mut escaped = String::new();
        out::text(&mut escaped, s);
        self.buf().push_str(&escaped);
    }

    fn chars_open(&self) -> bool {
        self.frames
            .iter()
            .any(|(f, _)| matches!(f, Frame::Char(_) | Frame::Link(_)))
    }

    fn open(&mut self, name: &str, start: &BytesStart<'_>, path: &str, sink: &mut Sink) {
        let class = attribute(start, "class").unwrap_or_default();
        let mut found: Option<(&'static str, String)> = None;
        if self.frames.iter().any(|(f, _)| *f == Frame::Skip) {
            self.frames.push((Frame::Skip, String::new()));
            return;
        }
        let frame = match name {
            "p" => {
                let (marker, sidebar) = paragraph(&class);
                if marker.is_none() {
                    found = Some(("unknown-class", format!("p.{class}")));
                }
                self.para_start(
                    marker.unwrap_or(if self.intro { "ip" } else { "p" }),
                    sidebar,
                );
                Frame::Para
            }
            "span" if class == "sn-ref" => Frame::Skip,
            "span" if class == "intro-h2" => {
                if self.bufs.last().is_some_and(|b| b.trim().is_empty()) {
                    self.bufs.push(String::new());
                    Frame::Heading
                } else {
                    found = Some(("inline-heading", class.clone()));
                    self.open_char("bd")
                }
            }
            "span" => match span(&class) {
                Some(marker) => self.open_char(marker),
                None => {
                    found = Some(("unknown-class", format!("span.{class}")));
                    Frame::Plain
                }
            },
            "a" => {
                let href = attribute(start, "href").unwrap_or_default();
                let href = href.trim().trim_start_matches('\\');
                let bref = href.strip_prefix("?bref=").unwrap_or(href);
                let link = if href.starts_with("?item=") {
                    found = Some(("item-link", href.to_owned()));
                    Some(("jmp", format!("href=\"{}\"", href.replace('"', ""))))
                } else if let Some(loc) = osis(bref, false).and_then(|r| r.reference()) {
                    Some(("ref", format!("loc=\"{loc}\"")))
                } else {
                    let alias = osis(bref, true).and_then(|r| r.reference()).is_some();
                    let kind = if alias {
                        "bref-tyndale-alias"
                    } else {
                        "bad-bref"
                    };
                    found = Some((kind, bref.to_owned()));
                    None
                };
                match link {
                    Some((marker, attr)) => {
                        let plus = if self.chars_open() { "+" } else { "" };
                        self.buf().push_str(&format!("\\{plus}{marker} "));
                        self.frames.push((Frame::Link(marker), attr));
                        self.report(found, path, sink);
                        return;
                    }
                    None => Frame::Plain,
                }
            }
            other => {
                found = Some(("unknown-element", other.to_owned()));
                Frame::Plain
            }
        };
        self.report(found, path, sink);
        self.frames.push((frame, String::new()));
    }

    fn report(&self, found: Option<(&'static str, String)>, path: &str, sink: &mut Sink) {
        if let Some((kind, detail)) = found {
            sink.findings.push(Finding::new(
                kind,
                &format!("{path} {}", self.name),
                &detail,
            ));
        }
    }

    fn open_char(&mut self, marker: &'static str) -> Frame {
        let plus = if self.chars_open() { "+" } else { "" };
        self.buf().push_str(&format!("\\{plus}{marker} "));
        Frame::Char(marker)
    }

    fn close(&mut self) {
        let Some((frame, attr)) = self.frames.pop() else {
            return;
        };
        let plus = if self.chars_open() { "+" } else { "" };
        match frame {
            Frame::Char(marker) => self.buf().push_str(&format!("\\{plus}{marker}*")),
            Frame::Link(marker) => self.buf().push_str(&format!("|{attr}\\{plus}{marker}*")),
            Frame::Heading => {
                let heading = self.bufs.pop().unwrap_or_default();
                out::line(&mut self.body, "is2", &squeeze(&heading));
            }
            Frame::Para => self.end_para(),
            Frame::Skip | Frame::Plain => {}
        }
    }

    fn para_start(&mut self, marker: &'static str, sidebar: bool) {
        if sidebar && !self.sidebar {
            out::line(&mut self.body, "esb", "\\cat sidebar\\cat*");
        } else if !sidebar && self.sidebar {
            out::line(&mut self.body, "esbe", "");
        }
        self.sidebar = sidebar;
        self.para = Some(marker);
        self.bufs = vec![String::new()];
    }

    fn end_para(&mut self) {
        if let Some(marker) = self.para.take() {
            let text = squeeze(&self.bufs.concat());
            out::line(&mut self.body, marker, &text);
            self.bufs.clear();
        }
    }
}

fn squeeze(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A `<p>`'s marker, and whether it sits in a sidebar.
fn paragraph(class: &str) -> (Option<&'static str>, bool) {
    let marker = match class {
        "sn-text" => "p",
        "sn-list-1" => "li1",
        "sn-list-2" => "li2",
        "sn-list-3" => "li3",
        "intro-overview" | "intro-body" | "intro-body-sp" => "ip",
        "intro-body-fl" | "intro-body-fl-sp" => "im",
        "intro-h1" => "is1",
        "intro-list" | "intro-list-sp" => "ili1",
        "intro-extract" => "ipq",
        "intro-poetry-1" | "intro-poetry-1-sp" => "iq1",
        "intro-poetry-2" | "intro-poetry-2-sp" => "iq2",
        "intro-poetry-3" | "intro-poetry-3-sp" => "iq3",
        "intro-title" => "imt1",
        "intro-sidebar-body" | "intro-sidebar-body-fl" => return (Some("ip"), true),
        "intro-sidebar-h1" => return (Some("is1"), true),
        _ => return (None, false),
    };
    (Some(marker), false)
}

fn span(class: &str) -> Option<&'static str> {
    Some(match class {
        "sn-excerpt" => "zq",
        "sn-excerpt-divine-name" | "divine-name" | "divine-name-ital" => "nd",
        "sn-sc" | "sn-excerpt-sc" | "sn-ref-sc" | "sc" | "sc-ital" | "bold-sc" | "intro-h2-sc" => {
            "sc"
        }
        "era" | "bold-era" | "intro-h2-era" => "sc",
        "hebrew" | "sn-hebrew-chars" | "greek" | "aramaic" | "latin" => "tl",
        "ital" => "it",
        "bold" => "bd",
        "ital-bold" => "bdit",
        "sup" => "sup",
        "sn-excerpt-roman" => "no",
        _ => return None,
    })
}

struct Range {
    book: BookKey,
    from: (u16, Option<u16>),
    to: Option<(u16, Option<u16>)>,
    /// A verse part (`10a`) was read as its verse.
    part: bool,
}

impl Range {
    /// The `loc` spelling, if `reference` reads it back: `Gen.1.3-2` doesn't.
    fn reference(&self) -> Option<String> {
        let address = match (self.from, self.to) {
            ((c, Some(v)), None) => Address::Verses {
                from: Point::verse(c, v),
                to: Point::verse(c, v),
            },
            ((c, Some(v)), Some((c2, Some(v2)))) => Address::Verses {
                from: Point::verse(c, v),
                to: Point::verse(c2, v2),
            },
            ((c, None), None) => Address::Chapters { from: c, to: c },
            ((c, None), Some((c2, None))) => Address::Chapters { from: c, to: c2 },
            _ => return None,
        };
        let text = Reference {
            book: self.book,
            address,
        }
        .to_string();
        reference::parse(&text).ok().map(|_| text)
    }
}

/// `Gen.1.3-13`, `Gen.1.1-2.3`, `Gen.15`, `Gen.1.1-Gen.2.3`; with `tyndale`,
/// `Pr.8.22`, `ISam.3.1` and `IJn.1.5` too.
fn osis(text: &str, tyndale: bool) -> Option<Range> {
    let (start, end) = match text.split_once('-') {
        Some((s, e)) => (s, Some(e)),
        None => (text, None),
    };
    let mut parts = start.split('.');
    let book = book(parts.next()?, tyndale)?;
    let number = |s: Option<&str>| s.and_then(|s| s.trim().parse::<u16>().ok());
    let mut part = false;
    let mut verse_of = |s: &str| -> Option<u16> {
        let s = s.trim();
        if tyndale && s == "title" {
            return Some(0);
        }
        if tyndale && let Some(digits) = s.strip_suffix(|c: char| c.is_ascii_lowercase()) {
            part = true;
            return digits.parse().ok();
        }
        s.parse().ok()
    };
    let chapter = number(parts.next())?;
    let verse = parts.next().map(&mut verse_of);
    let verse = match verse {
        Some(None) => return None,
        Some(Some(v)) => Some(v),
        None => None,
    };
    if parts.next().is_some() {
        return None;
    }
    let to = match end {
        None => None,
        Some(end) => {
            let parts: Vec<&str> = end.split('.').collect();
            let n = |s: &str| s.parse::<u16>().ok();
            Some(match (verse, &parts[..]) {
                (Some(_), [v]) => (chapter, Some(verse_of(v)?)),
                (Some(_), [c, v]) => (n(c)?, Some(verse_of(v)?)),
                (None, [c]) => (n(c)?, None),
                (_, [b, c, v]) if self::book(b, tyndale) == Some(book) => {
                    (n(c)?, Some(verse_of(v)?))
                }
                _ => return None,
            })
        }
    };
    Some(Range {
        book,
        from: (chapter, verse),
        to,
        part,
    })
}

fn book(id: &str, tyndale: bool) -> Option<BookKey> {
    if let Some(book) = canon::book_from_osis(id) {
        return Some(book);
    }
    if !tyndale {
        return None;
    }
    let (number, rest) = if let Some(rest) = id.strip_prefix("III") {
        ("3", rest)
    } else if let Some(rest) = id.strip_prefix("II") {
        ("2", rest)
    } else if let Some(rest) = id
        .strip_prefix('I')
        .filter(|r| r.starts_with(char::is_uppercase))
    {
        ("1", rest)
    } else if let Some(rest) = id.strip_prefix(['1', '2', '3']) {
        (&id[..1], rest)
    } else {
        ("", id)
    };
    let rest = match rest {
        "Pr" => "Prov",
        "Jon" => "Jonah",
        "Hagg" => "Hag",
        "Thes" => "Thess",
        "Jn" if !number.is_empty() => "John",
        other => other,
    };
    canon::book_from_osis(&format!("{number}{rest}"))
}

#[cfg(test)]
pub(crate) fn osis_for_test(text: &str, tyndale: bool) -> Option<String> {
    osis(text, tyndale).and_then(|r| r.reference())
}
