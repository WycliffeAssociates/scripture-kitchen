//! What tiffin reads without SQLite: a container staged into books and their
//! places, a passage cut from them, and the types both the library and the
//! shelf return.
//!
//! ```text
//! Staged::read(&container)?        → about (manifest, Settings.xml), books: [Book { code, bytes, places }]
//! piece(&source, MAT 4:1-11)?     → Piece: the toc rows the reference needs, the bytes they span
//! words_at(&source, JHN 3:16)?    → [Word]: each verse's aligned or tagged words, parsed from its bytes
//! concordance(&source, "G2316", 100)? → [Word]: the words the index says, in canon order
//! ```

pub(crate) mod apparatus;
pub(crate) mod lexicon;
pub(crate) mod notes;
pub(crate) mod study;
pub(crate) mod words;

use core::ops::Range;

use reference::{Address, BookKey, Point, Reference};
use usfm_onion::{Filter, lex, toc};

use crate::{Container, Error, Found, Piece, Span};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resource {
    pub id: String,
    pub title: Option<String>,
    pub language: Option<String>,
    pub direction: Option<String>,
    pub versification: Option<String>,
    pub copyright: Option<String>,
    /// The Bible's, or the notes' when there is no Bible.
    pub sha256: String,
    /// The notes', when the resource has notes.
    pub notes_sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub books: Vec<BookKey>,
    pub files: Vec<String>,
    /// USFM-named files with no book code tiffin knows in their `\id`.
    pub skipped: Vec<String>,
}

/// A container read into what a Bible install writes.
pub(crate) struct Staged {
    pub(crate) about: About,
    pub(crate) books: Vec<Book>,
    pub(crate) files: Vec<(String, Vec<u8>)>,
    pub(crate) skipped: Vec<String>,
}

impl Staged {
    pub(crate) fn read(container: &Container) -> Result<Staged, Error> {
        let about = About::read(container);
        let mut books: Vec<Book> = Vec::new();
        let mut skipped = Vec::new();
        for (path, bytes) in container.files.iter().filter(|(path, _)| is_usfm(path)) {
            let listed = about
                .listed
                .iter()
                .find(|(listed, _)| listed == path)
                .map(|(_, book)| *book);
            let Some(book) = Book::read(path, bytes, listed)? else {
                skipped.push(path.clone());
                continue;
            };
            if let Some(twin) = books.iter().find(|other| other.code == book.code) {
                return Err(Error::DuplicateBook {
                    book: book.code,
                    paths: [twin.path.clone(), book.path],
                });
            }
            books.push(book);
        }
        if books.is_empty() {
            return Err(Error::NoBooks);
        }
        let files = container
            .files
            .iter()
            .filter(|(path, bytes)| !path.contains('/') && !is_usfm(path) && bytes.len() <= 1 << 20)
            .cloned()
            .collect();
        Ok(Staged {
            about,
            books,
            files,
            skipped,
        })
    }
}

/// Each span's words as verse_text indexes them, the book masked once.
#[cfg(feature = "sqlite")]
pub(crate) fn verse_words(usfm: &str, spans: &[Range<u32>]) -> Vec<String> {
    let tokens = lex(usfm);
    let cst = usfm_onion::cst::build(&tokens);
    let mask = usfm_onion::mask(usfm.as_bytes(), &tokens, &cst, &Filter::verse_text());
    let text = mask.text(usfm.as_bytes());
    spans
        .iter()
        .map(|span| words_at(&mask, &text, span.clone()))
        .collect()
}

pub(crate) fn words_at(mask: &usfm_onion::Mask, text: &str, span: Range<u32>) -> String {
    let at = mask.project_source(span).unwrap_or(0..0);
    text[at.start as usize..at.end as usize]
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn is_usfm(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".usfm") || lower.ends_with(".sfm")
}

pub(crate) struct Book {
    pub(crate) code: BookKey,
    pub(crate) path: String,
    pub(crate) bytes: Vec<u8>,
    pub(crate) places: Vec<Place>,
}

pub(crate) struct Place {
    pub(crate) kind: &'static str,
    pub(crate) chapter: u16,
    pub(crate) verse: Option<u16>,
    pub(crate) verse_end: Option<u16>,
    pub(crate) opening: u32,
    pub(crate) span: Range<u32>,
    pub(crate) para: Option<Range<u32>>,
    pub(crate) text: Option<String>,
    /// What the word index holds for the verse.
    pub(crate) words: Option<String>,
}

impl Book {
    /// The book is its `\id`'s; with none, the manifest's or the file name's.
    pub(crate) fn read(
        path: &str,
        bytes: &[u8],
        listed: Option<BookKey>,
    ) -> Result<Option<Book>, Error> {
        let source = core::str::from_utf8(bytes).map_err(|_| Error::NotUtf8(path.to_owned()))?;
        let tokens = lex(source);
        let toc = toc(bytes, &tokens);
        let code = match toc.book_token {
            Some(_) => mise::books::upper3(&toc.book)
                .filter(|code| mise::books::is_book_code(code))
                .map(BookKey::new),
            None => listed.or_else(|| named(path)),
        };
        let Some(code) = code else {
            return Ok(None);
        };
        let cst = usfm_onion::cst::build(&tokens);
        let mask = usfm_onion::mask(bytes, &tokens, &cst, &Filter::verse_text());
        let text = mask.text(bytes);
        let mut places = Vec::new();
        for place in toc.places(source) {
            let (kind, chapter, verse, verse_end) = match place.address {
                Address::Intro => ("intro", 0, None, None),
                Address::Chapters { from, .. } => ("chapter", from, None, None),
                Address::Verses { from, .. } if from.verse == 0 => {
                    ("title", from.chapter, Some(0), Some(0))
                }
                Address::Verses { from, to } => {
                    ("verse", from.chapter, Some(from.verse), Some(to.verse))
                }
                Address::Book => continue,
            };
            let verse_text =
                (kind == "verse").then(|| words_at(&mask, &text, place.from..place.to));
            places.push(Place {
                kind,
                chapter,
                verse,
                verse_end,
                opening: place.opening,
                span: place.from..place.to,
                para: (kind == "verse")
                    .then(|| toc.open_para(place.from))
                    .flatten(),
                text: verse_text,
                words: None,
            });
        }
        let verses: Vec<usize> = (0..places.len())
            .filter(|&n| matches!(places[n].kind, "title" | "verse"))
            .collect();
        let tiles: Vec<_> = verses
            .iter()
            .map(|&n| {
                let place = &places[n];
                (
                    place.opening..place.span.end,
                    code,
                    place.chapter,
                    place.verse.unwrap_or(0),
                )
            })
            .collect();
        for (n, found) in verses
            .into_iter()
            .zip(words::tiles(source, &tokens, &tiles))
        {
            places[n].words = words::index_text(&found);
        }
        Ok(Some(Book {
            code,
            path: path.to_owned(),
            bytes: bytes.to_vec(),
            places,
        }))
    }

    pub(crate) fn code_str(&self) -> String {
        String::from_utf8_lossy(&self.code.as_bytes()).into_owned()
    }
}

/// What the container says about itself: its manifest first (bento), then a
/// Paratext project's Settings.xml.
#[derive(Default)]
pub(crate) struct About {
    pub(crate) listed: Vec<(String, BookKey)>,
    pub(crate) title: Option<String>,
    pub(crate) language: Option<String>,
    pub(crate) direction: Option<&'static str>,
    pub(crate) versification: Option<&'static str>,
    pub(crate) copyright: Option<String>,
}

impl About {
    pub(crate) fn read(container: &Container) -> About {
        let root: Vec<&str> = container
            .files
            .iter()
            .map(|(path, _)| path.as_str())
            .filter(|path| !path.contains('/'))
            .collect();
        let file = |name: &str| {
            container
                .files
                .iter()
                .find(|(path, _)| path.eq_ignore_ascii_case(name))
                .map(|(_, bytes)| bytes.as_slice())
        };
        let mut about = About::default();
        if let Some((name, _)) = bento::find(&root)
            && let Some(bytes) = file(name)
        {
            let read = bento::read(name, bytes);
            if let Some(manifest) = &read.manifest {
                about.listed = manifest
                    .ingredients()
                    .iter()
                    .filter_map(|entry| {
                        Some((entry.path.trim_start_matches("./").to_owned(), entry.book?))
                    })
                    .collect();
                about.title = manifest
                    .name
                    .get("en")
                    .or_else(|| manifest.name.values().next())
                    .cloned();
                if !manifest.language.tag.is_empty() {
                    about.language = Some(manifest.language.tag.clone());
                    about.direction = Some(match manifest.language.direction {
                        bento::Direction::Ltr => "ltr",
                        bento::Direction::Rtl => "rtl",
                    });
                }
                about.copyright = manifest
                    .rights
                    .as_deref()
                    .filter(|r| !r.trim().is_empty())
                    .map(str::to_owned);
            }
            if let Some(bento::Detail::Burrito(burrito)) = &read.detail
                && let Some(copyright) = &burrito.copyright
                && !copyright.short_statements.is_empty()
            {
                about.copyright = Some(copyright.short_statements.join("\n"));
            }
        }
        if let Some(settings) = file("Settings.xml").map(String::from_utf8_lossy) {
            let tag = |name: &str| {
                let open = format!("<{name}>");
                let start = settings.find(&open)? + open.len();
                let end = start + settings[start..].find("</")?;
                Some(unescape(&settings[start..end])).filter(|value| !value.is_empty())
            };
            about.title = about.title.take().or_else(|| tag("FullName"));
            about.language = about.language.take().or_else(|| {
                tag("LanguageIsoCode").map(|code| code.split(':').next().unwrap_or("").to_owned())
            });
            about.copyright = about.copyright.take().or_else(|| tag("Copyright"));
            about.versification = tag("Versification").and_then(|n| match n.as_str() {
                "1" => Some("org"),
                "2" => Some("lxx"),
                "3" => Some("vul"),
                "4" => Some("eng"),
                "5" => Some("rsc"),
                "6" => Some("rso"),
                _ => None,
            });
        }
        about.copyright = crate::copyright(about.copyright.as_deref(), file("LICENSE.md"));
        about
    }
}

/// `21ECCBSB.usfm`, `21-ECC.usfm`: Paratext's number, then the code.
pub(crate) fn named(path: &str) -> Option<BookKey> {
    let name = path.rsplit('/').next()?;
    let digits = name.bytes().take_while(u8::is_ascii_digit).count();
    let rest = name[digits..].trim_start_matches('-');
    let code = BookKey::new(mise::books::upper3(rest.as_bytes().get(..3)?)?);
    let number = canon::usfm_file_name(code)?;
    (digits > 0 && number.starts_with(&format!("{}-", &name[..digits]))).then_some(code)
}

pub(crate) fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

pub(crate) struct Row {
    pub(crate) kind: String,
    pub(crate) chapter: u16,
    pub(crate) verse: u16,
    pub(crate) verse_end: u16,
    pub(crate) opening: u32,
    pub(crate) end: u32,
    pub(crate) para: Option<Range<u32>>,
}

/// A verse as stored, its USFM and its words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verse {
    pub book: BookKey,
    pub chapter: u16,
    pub verse: u16,
    pub verse_end: u16,
    pub usfm: String,
    pub text: String,
}

impl Verse {
    /// The words around the query's first hit, the hit in `[…]`.
    pub fn snippet(&self, query: &str) -> String {
        crate::snippet(&self.text, query, 12)
    }
}

/// The words of a stretch of USFM as the verse index has them: notes, markers and attributes gone.
pub(crate) fn verse_text(usfm: &str) -> String {
    crate::text(usfm, &Filter::verse_text())
}

pub(crate) fn partial(missing: Vec<Address>) -> Found {
    if missing.is_empty() {
        Found::Whole
    } else {
        Found::Partial { missing }
    }
}

pub(crate) fn runs(
    numbers: impl Iterator<Item = u16>,
    make: impl Fn(u16, u16) -> Address,
) -> Vec<Address> {
    let mut out: Vec<(u16, u16)> = Vec::new();
    for n in numbers {
        match out.last_mut() {
            Some((_, end)) if *end + 1 == n => *end = n,
            _ => out.push((n, n)),
        }
    }
    out.into_iter().map(|(a, b)| make(a, b)).collect()
}

/// Which toc rows of a book a reference needs.
pub(crate) enum Rows {
    Intro,
    Chapters(u16, u16),
    /// Chapter rows only.
    Heads(u16, u16),
    /// Titles and verses from one point to another.
    Verses(Point, Point),
}

impl Rows {
    pub(crate) fn keeps(&self, row: &Row) -> bool {
        let verse_like = matches!(row.kind.as_str(), "title" | "verse");
        match *self {
            Rows::Intro => row.kind == "intro",
            Rows::Chapters(from, to) => (from..=to).contains(&row.chapter),
            Rows::Heads(from, to) => row.kind == "chapter" && (from..=to).contains(&row.chapter),
            Rows::Verses(from, to) => {
                verse_like
                    && (row.chapter > from.chapter
                        || (row.chapter == from.chapter && row.verse_end >= from.verse))
                    && (row.chapter < to.chapter
                        || (row.chapter == to.chapter && row.verse <= to.verse))
            }
        }
    }
}

/// Where a Bible's books, places and bytes come from: the library's tables
/// or the shelf's memory.
pub(crate) trait Shelved {
    fn sha256(&self) -> &str;
    /// The book's path and length.
    fn book(&self, code: &str) -> Result<Option<(String, u32)>, Error>;
    /// The book's toc rows `rows` keeps, in byte order.
    fn rows(&self, code: &str, rows: Rows) -> Result<Vec<Row>, Error>;
    fn last_verse(&self, code: &str, chapter: u16) -> Result<u16, Error>;
    fn slice(&self, code: &str, bytes: Range<u32>) -> Result<String, Error>;
    /// The verses whose word index holds `token`, with their book codes.
    fn word_verses(&self, token: &str) -> Result<Vec<(String, Row)>, Error>;
}

/// The one verse a word link sits at.
pub(crate) fn verse_of(link: &crate::notes::Link) -> Reference {
    let at = Point::verse(link.chapter, link.verse);
    Reference {
        book: link.book,
        address: Address::Verses { from: at, to: at },
    }
}

/// The words of each verse a reference names, in order.
pub(crate) fn aligned_at(
    source: &impl Shelved,
    reference: Reference,
) -> Result<Vec<words::Word>, Error> {
    let code = String::from_utf8_lossy(&reference.book.as_bytes()).into_owned();
    if source.book(&code)?.is_none() {
        return Ok(Vec::new());
    }
    let rows = match reference.address {
        Address::Intro => return Ok(Vec::new()),
        Address::Book => Rows::Chapters(0, u16::MAX),
        Address::Chapters { from, to } => Rows::Chapters(from, to),
        Address::Verses { from, to } => Rows::Verses(from, to),
    };
    let mut out = Vec::new();
    for row in source
        .rows(&code, rows)?
        .iter()
        .filter(|row| matches!(row.kind.as_str(), "title" | "verse"))
    {
        out.extend(verse_words_of(source, &code, reference.book, row)?);
    }
    Ok(out)
}

fn verse_words_of(
    source: &impl Shelved,
    code: &str,
    book: BookKey,
    row: &Row,
) -> Result<Vec<words::Word>, Error> {
    let usfm = source.slice(code, row.opening..row.end)?;
    Ok(words::at(&usfm, book, row.chapter, row.verse))
}

pub(crate) fn variants_at_word(
    source: &impl Shelved,
    book: BookKey,
    chapter: u16,
    verse: u16,
    seq: u16,
) -> Result<Option<crate::Apparatus>, Error> {
    let at = Point::verse(chapter, verse);
    let reference = Reference {
        book,
        address: Address::Verses { from: at, to: at },
    };
    Ok(aligned_at(source, reference)?
        .into_iter()
        .find(|w| w.seq == seq)
        .and_then(|w| w.apparatus)
        .map(|a| *a))
}

/// Where a word's targets sit in its book and its verse's text.
pub(crate) fn targets_of(
    source: &impl Shelved,
    word: &words::Word,
) -> Result<Vec<words::Target>, Error> {
    let code = String::from_utf8_lossy(&word.book.as_bytes()).into_owned();
    let at = Point::verse(word.chapter, word.verse);
    let rows = source.rows(&code, Rows::Verses(at, at))?;
    let kind = if word.verse == 0 { "title" } else { "verse" };
    let Some(row) = rows
        .iter()
        .find(|row| row.kind == kind && row.verse == word.verse)
    else {
        return Ok(Vec::new());
    };
    let usfm = source.slice(&code, row.opening..row.end)?;
    Ok(words::targets(&usfm, row.opening, word))
}

/// Up to `limit` words a Strong's number (`G2316`, `b:H7225`) or a lemma
/// names, in canon order.
pub(crate) fn concordance(
    source: &impl Shelved,
    key: &str,
    limit: u32,
) -> Result<Vec<words::Word>, Error> {
    let mut rows = source.word_verses(&words::key_token(key))?;
    rows.sort_by_key(|(code, row)| {
        let rank = mise::books::upper3(code.as_bytes())
            .map(|c| mise::books::canonical_rank(BookKey::new(c)));
        (rank, row.chapter, row.verse)
    });
    let mut out = Vec::new();
    for (code, row) in rows {
        let Some(book) = mise::books::upper3(code.as_bytes()).map(BookKey::new) else {
            continue;
        };
        for word in verse_words_of(source, &code, book, &row)? {
            if out.len() >= limit as usize {
                return Ok(out);
            }
            if words::answers(&word, key) {
                out.push(word);
            }
        }
    }
    Ok(out)
}

impl Place {
    pub(crate) fn row(&self) -> Row {
        Row {
            kind: self.kind.to_owned(),
            chapter: self.chapter,
            verse: self.verse.unwrap_or(0),
            verse_end: self.verse_end.unwrap_or(0),
            opening: self.opening,
            end: self.span.end,
            para: self.para.clone(),
        }
    }
}

/// The piece of a book a reference names, from wherever its rows and bytes live.
pub(crate) fn piece(source: &impl Shelved, reference: Reference) -> Result<Piece, Error> {
    let code = String::from_utf8_lossy(&reference.book.as_bytes()).into_owned();
    let Some((path, len)) = source.book(&code)? else {
        return Ok(Piece::missing(
            reference,
            Found::NoBook {
                book: reference.book,
            },
        ));
    };
    let (found, found_rows) = match reference.address {
        Address::Book => {
            let whole = Row {
                kind: "book".into(),
                chapter: 0,
                verse: 0,
                verse_end: 0,
                opening: 0,
                end: len,
                para: None,
            };
            (Found::Whole, vec![whole])
        }
        Address::Intro => {
            let intro = source.rows(&code, Rows::Intro)?;
            if intro.is_empty() {
                return Ok(Piece::missing(reference, Found::NoChapter { chapter: 0 }));
            }
            (Found::Whole, intro)
        }
        Address::Chapters { from, to } => {
            let found = source.rows(&code, Rows::Chapters(from, to))?;
            let missing = runs(
                (from..=to).filter(|c| !found.iter().any(|row| row.chapter == *c)),
                |a, b| Address::Chapters { from: a, to: b },
            );
            if found.is_empty() {
                return Ok(Piece::missing(
                    reference,
                    Found::NoChapter { chapter: from },
                ));
            }
            (partial(missing), found)
        }
        Address::Verses { from, to } => {
            let heads = source.rows(&code, Rows::Heads(from.chapter, to.chapter))?;
            if heads.is_empty() {
                return Ok(Piece::missing(
                    reference,
                    Found::NoChapter {
                        chapter: from.chapter,
                    },
                ));
            }
            let found = source.rows(&code, Rows::Verses(from, to))?;
            let mut missing = Vec::new();
            for chapter in from.chapter..=to.chapter {
                if !heads.iter().any(|head| head.chapter == chapter) {
                    missing.push(Address::Chapters {
                        from: chapter,
                        to: chapter,
                    });
                    continue;
                }
                let low = if chapter == from.chapter {
                    from.verse
                } else {
                    1
                };
                let high = if chapter == to.chapter {
                    to.verse
                } else {
                    source.last_verse(&code, chapter)?
                };
                let here: Vec<&Row> = found.iter().filter(|row| row.chapter == chapter).collect();
                missing.extend(runs(
                    (low..=high).filter(|v| {
                        !here
                            .iter()
                            .any(|row| (row.verse..=row.verse_end).contains(v))
                    }),
                    |a, b| Address::Verses {
                        from: Point::verse(chapter, a),
                        to: Point::verse(chapter, b),
                    },
                ));
            }
            if found.is_empty() {
                return Ok(Piece::missing(reference, Found::Partial { missing }));
            }
            (partial(missing), found)
        }
    };
    let first = &found_rows[0];
    let bytes = first.opening
        ..found_rows
            .iter()
            .map(|row| row.end)
            .max()
            .unwrap_or(first.end);
    let mut head = String::new();
    if bytes.start > 0 {
        head.push_str(&format!("\\id {code}\n"));
    }
    if matches!(first.kind.as_str(), "title" | "verse") {
        head.push_str(&format!("\\c {}\n", first.chapter));
    }
    if let Some(para) = &first.para {
        head.push_str(&source.slice(&code, para.clone())?);
        head.push('\n');
    }
    let slice = source.slice(&code, bytes.clone())?;
    let span = Span {
        path,
        bytes,
        sha256: source.sha256().to_owned(),
    };
    Ok(Piece::new(reference, found, span, &head, &slice))
}
