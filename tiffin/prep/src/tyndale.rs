//! Tyndale Open Study Notes: StudyNotes.xml and BookIntros.xml.
//!
//! ```text
//! <item name="Gen.1.3-13" typename="StudyNote">        \p \v 3
//!   <p class="sn-text">                                \zitem-s |x-to="13"\*
//!     <span class="sn-ref">1:3-13</span>               \p In the first three days, God formed …
//!     In the first three days, God formed …            \zitem-e\*
//! <item name="Gen.1.1-2.3">                            \zitem-s |x-to="2:3"\*
//! <item name="Ps.7.title">                             \c 7  \zitem-s\* …  \zitem-e\*  \p \v 1   verse 0, the title
//! <span class="sn-excerpt">The <span                   \zq The \+nd Lord\+nd*\zq*
//!   class="sn-excerpt-divine-name">Lord</span></span>
//! <span class="hebrew">’elohim</span>                  \tl ’elohim\tl*
//! <a href="?bref=Gen.1.22-25">1:22-25</a>              \ref 1:22-25|loc="GEN 1:22-25"\ref*
//! <a href="?bref=Pr.8.22-31">Prov 8:22-31</a>          \ref Prov 8:22-31|loc="PRO 8:22-31"\ref*
//! <a href="?item=Blessing_ThemeNote_Filament">         \jmp …|href="article:Blessing"\jmp*    an article of the resource
//! <a href="?item=Gen.1.2_StudyNote_Filament">          \ref …|loc="GEN 1:2"\ref*               the notes at that verse
//! <a href="?item=Gen_BookIntro_Filament">              \ref …|loc="GEN 0"\ref*                 the book's intro
//! <p class="intro-h1">Setting</p>                      \is1 Setting
//! <p class="intro-body-fl-sp"><span                    \is2 Myth.
//!   class="intro-h2">Myth.</span> Mythological …      \im Mythological …
//! ```
//!
//! An item's typename (`StudyNote`, `BookIntro`, `Profile`, `ThemeNote`) is
//! its fields: `{"typename":"StudyNote"}`. Articles, from Profiles.xml and
//! ThemeNotes.xml:
//!
//! ```text
//! <item name="TheCreation" typename="ThemeNote">        Article { key: "TheCreation", title: "The Creation",
//!   <title>The Creation</title> <refs>Gen.1.1-2.25</refs>        refs: [GEN 1:1-2:25],
//!   <p class="theme-title">The Creation</p>                     (the title is the column, not the body)
//!   <p class="theme-body-fl">The creation …</p>                 \m The creation …
//!   <p class="theme-h2">…</p>  <p class="theme-list">…</p>      \s2 …  \li1 …
//!   <p class="theme-refs-title">Passages for Further Study</p>  \s1 Passages for Further Study
//!   <p class="theme-refs"><a href="?bref=Ps.33.6-9">…           \p \ref …\ref*   and further: [PSA 33:6-9, …]
//! ```
//!
//! Book ids are canon's OSIS ids plus Tyndale's own spellings ([`ALIASES`]),
//! for item names and links alike.

use mise::books::BookKey;
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use reference::{Address, Point, Reference};

use super::out::{self, BookOut};
use super::{Error, Finding, Sink};
use tiffin::Container;
use tiffin::notes::{Article, Parts};

pub(crate) const TITLE: &str = "Tyndale Open Study Notes";

pub(crate) fn is_tyndale(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(512)];
    let head = String::from_utf8_lossy(head);
    head.contains("<items release=") && head.contains("product=\"TyndaleOpenStudyNotes\"")
}

const ARTICLES: [&str; 2] = ["Profiles.xml", "ThemeNotes.xml"];

pub(crate) fn read(container: &Container, sink: &mut Sink) -> Result<Parts, Error> {
    let source = |name: &str| -> Result<Option<&str>, Error> {
        container
            .files
            .iter()
            .find(|(p, _)| p == name)
            .map(|(_, bytes)| {
                std::str::from_utf8(bytes).map_err(|_| Error::NotUtf8(name.to_owned()))
            })
            .transpose()
    };
    let mut keys = Vec::new();
    for name in ARTICLES {
        if let Some(text) = source(name)? {
            keys.extend(
                text.split("<item name=\"")
                    .skip(1)
                    .filter_map(|rest| rest.split_once('"').map(|(key, _)| key.to_owned())),
            );
        }
    }
    let mut articles = Vec::new();
    let mut books: Vec<(BookKey, BookOut)> = Vec::new();
    for name in ARTICLES
        .into_iter()
        .chain(["BookIntros.xml", "StudyNotes.xml"])
    {
        let Some(text) = source(name)? else { continue };
        sink.source_bytes += text.len();
        file(name, text, &keys, sink, &mut |it, title, sink| {
            if it.kind == Kind::Article {
                articles.push(article(it, title, name, sink));
            } else {
                place(it, title, name, &mut books, sink);
            }
        })?;
    }
    books.sort_by_key(|(book, _)| mise::books::canonical_rank(*book));
    let copyright = source("_README.txt")?.and_then(|readme| {
        let line = readme.lines().find(|line| line.starts_with("Copyright"))?;
        let licence = if readme.contains("Attribution-ShareAlike 4.0") {
            " CC BY-SA 4.0."
        } else {
            ""
        };
        Some(format!("{}{licence}", line.trim()))
    });
    Ok(Parts {
        title: Some(TITLE.to_owned()),
        language: Some("en".to_owned()),
        direction: Some("ltr".to_owned()),
        copyright,
        books: books
            .into_iter()
            .map(|(book, out)| out.finish(book, TITLE))
            .collect(),
        articles,
        links: Vec::new(),
    })
}

fn article(it: Item, title: &str, path: &str, sink: &mut Sink) -> Article {
    let mut refs = Vec::new();
    for osis_ref in it.refs.split([';', ' ']).filter(|r| !r.is_empty()) {
        match osis(osis_ref, false).and_then(|r| r.reference()) {
            Some(loc) => refs.extend(reference::parse(&loc).unwrap_or_default()),
            None => sink.findings.push(Finding::new(
                "bad-refs",
                &format!("{path} {}", it.name),
                osis_ref,
            )),
        }
    }
    Article {
        key: it.name,
        title: squeeze(title),
        usfm: it.body,
        refs,
        further: it.further,
        fields: out::json(&[("typename", &it.typename)]),
    }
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Note,
    Intro,
    Article,
}

struct Item {
    name: String,
    typename: String,
    refs: String,
    kind: Kind,
    /// The open paragraph's class.
    class: String,
    /// `?bref=` links in a `-refs` paragraph: passages for further study.
    further: Vec<Reference>,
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
    keys: &[String],
    sink: &mut Sink,
    done: &mut dyn FnMut(Item, &str, &mut Sink),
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
                        let typename = attr("typename").unwrap_or_default();
                        item = Some(Item {
                            kind: match typename.as_str() {
                                "BookIntro" => Kind::Intro,
                                "Profile" | "ThemeNote" => Kind::Article,
                                _ => Kind::Note,
                            },
                            typename,
                            name,
                            class: String::new(),
                            further: Vec::new(),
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
                    (_, Some(it)) => it.open(&name, &start, path, keys, sink),
                    (_, None) => sink
                        .findings
                        .push(Finding::new("unknown-element", path, &name)),
                }
            }
            Event::Empty(start) => {
                if let Some(it) = item.as_mut() {
                    let name = start.name().as_ref().to_owned();
                    it.open(&name, &start, path, keys, sink);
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
                    done(it, &title, sink);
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
    let intro = it.kind == Kind::Intro;
    let name = if intro {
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
    let fields = out::json(&[("typename", &it.typename)]);
    if intro {
        let mut title_line = String::new();
        out::text(&mut title_line, title.trim());
        out::line(&mut out.intro, "imt1", &title_line);
        out.intro.push_str(&it.body);
        out.intro_fields = fields;
        return;
    }
    match range.from {
        (chapter, Some(verse)) => {
            let to = match range.to {
                Some((c, Some(v))) => Some((c, v)),
                _ => None,
            };
            out.item(chapter, verse, to, Vec::new(), it.body, fields);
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

    fn open(
        &mut self,
        name: &str,
        start: &BytesStart<'_>,
        path: &str,
        keys: &[String],
        sink: &mut Sink,
    ) {
        let class = attribute(start, "class").unwrap_or_default();
        let mut found: Option<(&'static str, String)> = None;
        if self.frames.iter().any(|(f, _)| *f == Frame::Skip) {
            self.frames.push((Frame::Skip, String::new()));
            return;
        }
        let frame = match name {
            "p" if self.kind == Kind::Article
                && class.ends_with("-title")
                && !class.ends_with("refs-title") =>
            {
                Frame::Skip
            }
            "p" => {
                let (marker, sidebar) = paragraph(&class);
                if marker.is_none() {
                    found = Some(("unknown-class", format!("p.{class}")));
                }
                self.para_start(
                    marker.unwrap_or(if self.kind == Kind::Intro { "ip" } else { "p" }),
                    sidebar,
                );
                self.class = class.clone();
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
                let link = if let Some(target) = href.strip_prefix("?item=") {
                    let link = item_link(target, keys);
                    if link.is_none() {
                        found = Some(("unresolved-item-link", href.to_owned()));
                    }
                    link
                } else if let Some(loc) = osis(bref, false).and_then(|r| r.reference()) {
                    if self.class.ends_with("-refs") {
                        self.further
                            .extend(reference::parse(&loc).unwrap_or_default());
                    }
                    Some(("ref", format!("loc=\"{loc}\"")))
                } else {
                    found = Some(("bad-bref", bref.to_owned()));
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
            Frame::Para => {
                self.end_para();
                self.class.clear();
            }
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
        "profile-body" | "theme-body" | "theme-body-sp" | "profile-refs" | "theme-refs" => "p",
        "profile-body-fl" | "profile-body-fl-sp" | "theme-body-fl" | "theme-body-fl-sp" => "m",
        "profile-h1" | "profile-refs-title" | "theme-refs-title" => "s1",
        "theme-h2" => "s2",
        "theme-list" | "theme-list-sp" => "li1",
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

/// `Gen.1.3-13`, `Gen.1.1-2.3`, `Gen.15`, `Gen.1.1-Gen.2.3`, `Pr.8.22`,
/// `IJn.1.5`; with `item`, `Ps.7.title` (verse 0) and `Gen.1.10a` too.
/// An en dash, `--` or a `:` slipped in reads as `-` and `.`: `Exod.3.1-4:17`.
fn osis(text: &str, item: bool) -> Option<Range> {
    let text = text
        .trim()
        .replace(['–', '—'], "-")
        .replace("--", "-")
        .replace(':', ".");
    let (start, end) = match text.split_once('-') {
        Some((s, e)) => (s, Some(e)),
        None => (text.as_str(), None),
    };
    let mut parts = start.split('.');
    let book = book(parts.next()?)?;
    let number = |s: Option<&str>| s.and_then(|s| s.trim().parse::<u16>().ok());
    let mut part = false;
    let mut verse_of = |s: &str| -> Option<u16> {
        let s = s.trim();
        if item && s == "title" {
            return Some(0);
        }
        if item && let Some(digits) = s.strip_suffix(|c: char| c.is_ascii_lowercase()) {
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
                (_, [b, c, v]) if self::book(b) == Some(book) => (n(c)?, Some(verse_of(v)?)),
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

/// `?item=Name_Type_Edition` as a link inside the resource: an article by
/// its key, a study note by its verse, a book intro as the book's `0`.
fn item_link(target: &str, keys: &[String]) -> Option<(&'static str, String)> {
    let mut parts = target.split('_');
    let name = parts.next()?;
    match parts.next()? {
        "Profile" | "ThemeNote" => keys
            .iter()
            .any(|key| key == name)
            .then(|| ("jmp", format!("href=\"article:{name}\""))),
        "StudyNote" => {
            let loc = osis(name, true)?.reference()?;
            Some(("ref", format!("loc=\"{loc}\"")))
        }
        "BookIntro" => {
            let book = book(name.strip_suffix("Intro").unwrap_or(name))?;
            Some(("ref", format!("loc=\"{book} 0\"")))
        }
        _ => None,
    }
}

/// Tyndale's book ids that canon's OSIS ids don't take, from every item name,
/// `<refs>` and `?bref=` in StudyNotes.xml and BookIntros.xml.
pub(crate) const ALIASES: [(&str, &str); 25] = [
    ("Pr", "Prov"),
    ("Jon", "Jonah"),
    ("Hagg", "Hag"),
    ("1Thes", "1Thess"),
    ("2Thes", "2Thess"),
    ("1Jn", "1John"),
    ("2Jn", "2John"),
    ("3Jn", "3John"),
    ("ISam", "1Sam"),
    ("IISam", "2Sam"),
    ("IKgs", "1Kgs"),
    ("IIKgs", "2Kgs"),
    ("IChr", "1Chr"),
    ("IIChr", "2Chr"),
    ("ICor", "1Cor"),
    ("IICor", "2Cor"),
    ("IThes", "1Thess"),
    ("IIThes", "2Thess"),
    ("ITim", "1Tim"),
    ("IITim", "2Tim"),
    ("IPet", "1Pet"),
    ("IIPet", "2Pet"),
    ("IJn", "1John"),
    ("IIJn", "2John"),
    ("IIIJn", "3John"),
];

pub(crate) fn book(id: &str) -> Option<BookKey> {
    let id = ALIASES
        .iter()
        .find(|(alias, _)| *alias == id)
        .map_or(id, |(_, osis)| osis);
    canon::book_from_osis(id)
}

#[cfg(test)]
pub(crate) fn osis_for_test(text: &str, item: bool) -> Option<String> {
    osis(text, item).and_then(|r| r.reference())
}
