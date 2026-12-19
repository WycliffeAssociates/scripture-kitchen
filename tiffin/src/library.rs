//! The library: resources installed into an app's SQLite file, read back as passages.
//!
//! ```text
//! library.install_zip("en_bsb", &zip_bytes, sha)        → checks the sha256, then as install
//! library.install("en_bsb", &Container::read(dir)?, sha)  → books, toc rows, verse text, files
//! library.bible("en_bsb")?.passage_str("MAT 4:1-11")      → SQL finds the toc rows,
//!                                                           substr reads the tile, onion renders it
//! library.remove("en_bsb")                                → every row with that id
//! ```

mod functions;
mod notes;
mod prebuilt;
mod rebuild;
mod store;

use core::ops::Range;
use std::cell::Cell;

use reference::{Address, BookKey, Point, Reference};
use usfm_onion::{Filter, lex, toc};

use crate::sql::{Driver, Value};
use crate::{Container, Error, Found, Passage, Piece, Span};

pub use notes::{Entry, Listing, Note, Notes, NotesInstalled, RefKind};

use store::{Cache, Part};

const SCHEMA: &str = include_str!("../schema.sql");
use crate::SCHEMA_VERSION;

pub struct Library {
    db: Box<dyn Driver>,
    written: Cell<u64>,
}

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

/// One stored USFM file. The canonical path is a flat file name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookFile {
    pub book: BookKey,
    pub path: String,
    pub canonical_path: String,
    pub usfm: String,
}

pub struct Bible<'l> {
    db: &'l dyn Driver,
    resource: Resource,
    cache: Cache<'l>,
}

impl Library {
    #[cfg(feature = "sqlite")]
    pub fn open(conn: rusqlite::Connection) -> Result<Library, Error> {
        functions::register(&conn).map_err(|error| Error::Sql(error.to_string()))?;
        Library::on(Box::new(conn))
    }

    fn on(db: Box<dyn Driver>) -> Result<Library, Error> {
        let existing = db.rows(
            "SELECT value FROM sqlite_master JOIN tiffin ON key = 'schema' WHERE name = 'tiffin'",
            &[],
        );
        let found: Option<i64> = existing.ok().and_then(|rows| {
            rows.first()
                .and_then(|row| row[0].text())
                .and_then(|v| v.parse().ok())
        });
        let library = Library {
            db,
            written: Cell::new(0),
        };
        match found {
            Some(found @ (1 | 2)) => {
                library.transaction(|db| rebuild::rebuild(db, found))?;
                library
                    .db
                    .script("PRAGMA auto_vacuum = INCREMENTAL; VACUUM")?;
            }
            Some(SCHEMA_VERSION) => library.upgrade()?,
            Some(found) => return Err(Error::Schema { found }),
            None => library
                .db
                .script(&format!("PRAGMA auto_vacuum = INCREMENTAL;\n{SCHEMA}"))?,
        }
        library.transaction(|db| {
            for (sort, code) in mise::books::BOOK_CODES.iter().enumerate() {
                let key = BookKey::new(**code);
                let name = canon::usfm_file_name(key).unwrap_or_else(|| format!("{key}.usfm"));
                db.run(
                    "INSERT OR IGNORE INTO book_names (book, canonical_path, sort)
                     VALUES (?1, ?2, ?3)",
                    &[
                        key.to_string().as_str().into(),
                        name.as_str().into(),
                        (sort as i64).into(),
                    ],
                )?;
            }
            Ok(())
        })?;
        Ok(library)
    }

    /// Adds missing columns and views to an earlier schema 3 library.
    fn upgrade(&self) -> Result<(), Error> {
        if self
            .db
            .rows("SELECT kind, notes_sha256 FROM v1_resources LIMIT 0", &[])
            .is_ok()
            && self
                .db
                .rows("SELECT canonical_path, usfm FROM tiffin_books LIMIT 0", &[])
                .is_ok()
            && !self
                .db
                .rows(
                    "SELECT 1 FROM sqlite_master
                 WHERE name = 'v1_books' AND sql LIKE '%LEFT JOIN book_names%'",
                    &[],
                )?
                .is_empty()
        {
            return Ok(());
        }
        self.transaction(|db| {
            if db
                .rows("SELECT notes_sha256 FROM resources LIMIT 0", &[])
                .is_err()
            {
                db.script(
                    "ALTER TABLE resources ADD COLUMN notes_sha256 TEXT;
                     UPDATE resources SET notes_sha256 = sha256
                     WHERE id IN (SELECT resource FROM notes UNION SELECT resource FROM articles)
                       AND id NOT IN (SELECT resource FROM books);",
                )?;
            }
            db.script(&format!(
                "DROP VIEW IF EXISTS v1_resources;
                 DROP VIEW IF EXISTS tiffin_books;
                 DROP VIEW IF EXISTS v1_books;
                 {SCHEMA}"
            ))
        })
    }

    pub fn resources(&self) -> Result<Vec<Resource>, Error> {
        let rows = self.db.rows(
            "SELECT id, title, language, direction, versification, copyright, sha256, notes_sha256 FROM resources ORDER BY id",
            &[],
        )?;
        Ok(rows.iter().map(|row| resource(row)).collect())
    }

    pub fn bible(&self, id: &str) -> Result<Bible<'_>, Error> {
        let rows = self.db.rows(
            "SELECT id, title, language, direction, versification, copyright, sha256, notes_sha256 FROM resources WHERE id = ?1",
            &[id.into()],
        )?;
        let row = rows
            .first()
            .ok_or_else(|| Error::NoResource(id.to_owned()))?;
        if !has(self.db.as_ref(), "books", id)? {
            return Err(Error::NoPart {
                id: id.to_owned(),
                part: "bible",
            });
        }
        Ok(Bible {
            db: self.db.as_ref(),
            resource: resource(row),
            cache: Cache::new(&self.written),
        })
    }

    /// A statement that reads, for the `v1_` views; one that writes is refused.
    pub fn select(&self, sql: &str) -> Result<(Vec<String>, Vec<Vec<Value>>), Error> {
        self.db.select(sql)
    }

    /// A downloaded zip, checked against the sha256 its listing gave before
    /// anything is read; a mismatch is [`Error::Sha256`] and the library is
    /// left as it was. Then as [`Library::install`].
    ///
    /// A prebuilt (`<id>.sqlite.gz`, or a bare SQLite file) is recognised by
    /// its header and copied in instead; its search indexes are built here. One
    /// of another schema is [`Error::PrebuiltSchema`]: install the zip.
    pub fn install_zip(&self, id: &str, bytes: &[u8], sha256: &str) -> Result<Installed, Error> {
        self.install_zip_within(id, bytes, sha256, crate::Limits::default())
    }

    /// Like [`Library::install_zip`], with caller-supplied download and expansion limits.
    /// Prebuilts use the input and total budgets for the download and database.
    pub fn install_zip_within(
        &self,
        id: &str,
        bytes: &[u8],
        sha256: &str,
        limits: crate::Limits,
    ) -> Result<Installed, Error> {
        if bytes.len() > limits.input {
            return Err(Error::TooLarge("download"));
        }
        let found = crate::sha256(bytes);
        if !found.eq_ignore_ascii_case(sha256.trim()) {
            return Err(Error::Sha256 {
                expected: sha256.to_owned(),
                found,
            });
        }
        if prebuilt::is_prebuilt(bytes) {
            return prebuilt::install(self, id, bytes, &found, limits);
        }
        self.install(id, &Container::zip_within(bytes, limits)?, &found)
    }

    /// One resource as a prebuilt: its rows in a schema 3 library of its own,
    /// search indexes empty (install fills them), gzipped into `out`.
    pub fn export(&self, id: &str, out: &std::path::Path) -> Result<(), Error> {
        prebuilt::export(self.db.as_ref(), id, out)
    }

    /// Empties and refills a resource's search entries from its stored text.
    pub fn reindex(&self, id: &str) -> Result<(), Error> {
        self.transaction(|db| {
            for (fts, sql) in [
                ("verse_text", "SELECT id FROM toc WHERE resource = ?1"),
                ("note_text", "SELECT item FROM items WHERE resource = ?1"),
                (
                    "article_text",
                    "SELECT article FROM articles WHERE resource = ?1",
                ),
            ] {
                db.run(
                    &format!("DELETE FROM {fts} WHERE rowid IN ({sql})"),
                    &[id.into()],
                )?;
            }
            prebuilt::index(db, id)
        })
    }

    /// Adds the resource, or replaces it, in one transaction;
    /// books it no longer has are deleted. `sha256` is recorded as given:
    /// [`Library::install_zip`] checks it.
    pub fn install(
        &self,
        id: &str,
        container: &Container,
        sha256: &str,
    ) -> Result<Installed, Error> {
        let staged = Staged::read(container)?;
        self.transaction(|db| staged.write(db, id, sha256))?;
        Ok(Installed {
            books: staged.books.iter().map(|book| book.code).collect(),
            files: staged.files.iter().map(|(path, _)| path.clone()).collect(),
            skipped: staged.skipped,
        })
    }

    /// Replaces one book of an installed resource, in one transaction.
    pub fn install_book(&self, id: &str, path: &str, bytes: &[u8]) -> Result<BookKey, Error> {
        self.bible(id)?;
        let book = Book::read(path, bytes, None)?.ok_or(Error::NoBooks)?;
        self.transaction(|db| book.write(db, id))?;
        Ok(book.code)
    }

    /// False when nothing had the id.
    pub fn remove(&self, id: &str) -> Result<bool, Error> {
        let had = !self
            .db
            .rows("SELECT 1 FROM resources WHERE id = ?1", &[id.into()])?
            .is_empty();
        self.transaction(|db| delete_resource(db, id))?;
        Ok(had)
    }

    fn transaction(
        &self,
        work: impl FnOnce(&dyn Driver) -> Result<(), Error>,
    ) -> Result<(), Error> {
        self.db.script("BEGIN IMMEDIATE")?;
        self.written.set(self.written.get() + 1);
        let done = work(self.db.as_ref()).and_then(|()| self.db.script("COMMIT"));
        if done.is_err() {
            let _ = self.db.script("ROLLBACK");
            return done;
        }
        let _ = self.db.rows("PRAGMA incremental_vacuum", &[]);
        Ok(())
    }
}

/// A container read into what a Bible install writes.
struct Staged {
    about: About,
    books: Vec<Book>,
    files: Vec<(String, Vec<u8>)>,
    skipped: Vec<String>,
}

impl Staged {
    fn read(container: &Container) -> Result<Staged, Error> {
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

    fn write(&self, db: &dyn Driver, id: &str, sha256: &str) -> Result<(), Error> {
        let about = &self.about;
        db.run(
            "INSERT INTO resources (id, title, language, direction, versification, copyright, sha256, schema)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT (id) DO UPDATE SET
                 title = iif(?9, coalesce(title, ?2), ?2),
                 language = iif(?9, coalesce(language, ?3), ?3),
                 direction = iif(?9, coalesce(direction, ?4), ?4),
                 versification = ?5,
                 copyright = iif(?9, coalesce(copyright, ?6), ?6),
                 sha256 = ?7, schema = ?8",
            &[
                id.into(),
                about.title.as_deref().into(),
                about.language.as_deref().into(),
                about.direction.into(),
                about.versification.into(),
                about.copyright.as_deref().into(),
                sha256.into(),
                SCHEMA_VERSION.into(),
                i64::from(has(db, "notes", id)? || has(db, "articles", id)?).into(),
            ],
        )?;
        db.run("DELETE FROM files WHERE resource = ?1", &[id.into()])?;
        for (path, bytes) in &self.files {
            db.run(
                "INSERT INTO files (resource, path, bytes) VALUES (?1, ?2, ?3)",
                &[id.into(), path.as_str().into(), Value::Blob(bytes.clone())],
            )?;
        }
        let installed: Vec<String> = db
            .rows("SELECT book FROM books WHERE resource = ?1", &[id.into()])?
            .iter()
            .filter_map(|row| row[0].text().map(str::to_owned))
            .collect();
        for gone in installed
            .iter()
            .filter(|code| !self.books.iter().any(|book| book.code_str() == **code))
        {
            delete_book(db, id, gone)?;
        }
        for book in &self.books {
            book.write(db, id)?;
        }
        Ok(())
    }
}

/// Whether `table` holds rows of `id`.
fn has(db: &dyn Driver, table: &str, id: &str) -> Result<bool, Error> {
    Ok(!db
        .rows(
            &format!("SELECT 1 FROM {table} WHERE resource = ?1 LIMIT 1"),
            &[id.into()],
        )?
        .is_empty())
}

fn delete_resource(db: &dyn Driver, id: &str) -> Result<(), Error> {
    notes::delete(db, id)?;
    db.run(
        "DELETE FROM verse_text WHERE rowid IN (SELECT id FROM toc WHERE resource = ?1)",
        &[id.into()],
    )?;
    db.run("DELETE FROM toc WHERE resource = ?1", &[id.into()])?;
    for table in ["books", "files", "chunks"] {
        db.run(
            &format!("DELETE FROM {table} WHERE resource = ?1"),
            &[id.into()],
        )?;
    }
    db.run("DELETE FROM resources WHERE id = ?1", &[id.into()])
}

/// Each span's words as verse_text indexes them, the book masked once.
fn verse_words(usfm: &str, spans: &[Range<u32>]) -> Vec<String> {
    let tokens = lex(usfm);
    let cst = usfm_onion::cst::build(&tokens);
    let mask = usfm_onion::mask(usfm.as_bytes(), &tokens, &cst, &Filter::verse_text());
    let text = mask.text(usfm.as_bytes());
    spans
        .iter()
        .map(|span| words_at(&mask, &text, span.clone()))
        .collect()
}

fn words_at(mask: &usfm_onion::Mask, text: &str, span: Range<u32>) -> String {
    let at = mask.project_source(span).unwrap_or(0..0);
    text[at.start as usize..at.end as usize]
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn resource(row: &[Value]) -> Resource {
    let text = |at: usize| row[at].text().map(str::to_owned);
    Resource {
        id: text(0).unwrap_or_default(),
        title: text(1),
        language: text(2),
        direction: text(3),
        versification: text(4),
        copyright: text(5),
        sha256: text(6).unwrap_or_default(),
        notes_sha256: text(7),
    }
}

fn is_usfm(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".usfm") || lower.ends_with(".sfm")
}

fn delete_book(db: &dyn Driver, id: &str, code: &str) -> Result<(), Error> {
    db.run(
        "DELETE FROM verse_text WHERE rowid IN (SELECT id FROM toc WHERE resource = ?1 AND book = ?2)",
        &[id.into(), code.into()],
    )?;
    store::delete(db, id, Part::Bible, code)?;
    db.run(
        "DELETE FROM toc WHERE resource = ?1 AND book = ?2",
        &[id.into(), code.into()],
    )?;
    db.run(
        "DELETE FROM books WHERE resource = ?1 AND book = ?2",
        &[id.into(), code.into()],
    )
}

struct Book {
    code: BookKey,
    path: String,
    bytes: Vec<u8>,
    places: Vec<Place>,
}

struct Place {
    kind: &'static str,
    chapter: u16,
    verse: Option<u16>,
    verse_end: Option<u16>,
    opening: u32,
    span: Range<u32>,
    para: Option<Range<u32>>,
    text: Option<String>,
}

impl Book {
    /// The book is its `\id`'s; with none, the manifest's or the file name's.
    fn read(path: &str, bytes: &[u8], listed: Option<BookKey>) -> Result<Option<Book>, Error> {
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
            });
        }
        Ok(Some(Book {
            code,
            path: path.to_owned(),
            bytes: bytes.to_vec(),
            places,
        }))
    }

    fn code_str(&self) -> String {
        String::from_utf8_lossy(&self.code.as_bytes()).into_owned()
    }

    fn write(&self, db: &dyn Driver, id: &str) -> Result<(), Error> {
        let code = self.code_str();
        delete_book(db, id, &code)?;
        db.run(
            "INSERT INTO books (resource, book, path, size) VALUES (?1, ?2, ?3, ?4)",
            &[
                id.into(),
                code.as_str().into(),
                self.path.as_str().into(),
                (self.bytes.len() as i64).into(),
            ],
        )?;
        let source = core::str::from_utf8(&self.bytes).unwrap_or_default();
        store::write(
            db,
            id,
            Part::Bible,
            &code,
            &self.bytes,
            &store::chunk_starts(source),
        )?;
        let next = db
            .rows("SELECT coalesce(max(id), 0) + 1 FROM toc", &[])?
            .first()
            .and_then(|row| row[0].int())
            .unwrap_or(1);
        for (n, place) in self.places.iter().enumerate() {
            let row = next + n as i64;
            db.run(
                "INSERT INTO toc (id, resource, book, kind, chapter, verse, verse_end, opening, span_start,
                     span_end, para_start, para_end)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                &[
                    row.into(),
                    id.into(),
                    code.as_str().into(),
                    place.kind.into(),
                    i64::from(place.chapter).into(),
                    place.verse.map(i64::from).into(),
                    place.verse_end.map(i64::from).into(),
                    i64::from(place.opening).into(),
                    i64::from(place.span.start).into(),
                    i64::from(place.span.end).into(),
                    place.para.as_ref().map(|para| i64::from(para.start)).into(),
                    place.para.as_ref().map(|para| i64::from(para.end)).into(),
                ],
            )?;
            if let Some(text) = &place.text {
                db.run(
                    "INSERT INTO verse_text (rowid, text) VALUES (?1, ?2)",
                    &[row.into(), text.as_str().into()],
                )?;
            }
        }
        Ok(())
    }
}

/// What the container says about itself: its manifest first (bento), then a
/// Paratext project's Settings.xml.
#[derive(Default)]
struct About {
    listed: Vec<(String, BookKey)>,
    title: Option<String>,
    language: Option<String>,
    direction: Option<&'static str>,
    versification: Option<&'static str>,
    copyright: Option<String>,
}

impl About {
    fn read(container: &Container) -> About {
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
                about.copyright = manifest.rights.clone();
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
        about
    }
}

/// `21ECCBSB.usfm`, `21-ECC.usfm`: Paratext's number, then the code.
fn named(path: &str) -> Option<BookKey> {
    let name = path.rsplit('/').next()?;
    let digits = name.bytes().take_while(u8::is_ascii_digit).count();
    let rest = name[digits..].trim_start_matches('-');
    let code = BookKey::new(mise::books::upper3(rest.as_bytes().get(..3)?)?);
    let number = canon::usfm_file_name(code)?;
    (digits > 0 && number.starts_with(&format!("{}-", &name[..digits]))).then_some(code)
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

struct Row {
    kind: String,
    chapter: u16,
    verse: u16,
    verse_end: u16,
    opening: u32,
    end: u32,
    para: Option<Range<u32>>,
}

fn small(value: &Value) -> u16 {
    value.int().and_then(|n| u16::try_from(n).ok()).unwrap_or(0)
}

fn offset(value: &Value) -> u32 {
    value.int().and_then(|n| u32::try_from(n).ok()).unwrap_or(0)
}

impl Bible<'_> {
    pub fn resource(&self) -> &Resource {
        &self.resource
    }

    /// Full books in canonical order, with the original path and a portable file name.
    pub fn books(&self) -> Result<Vec<BookFile>, Error> {
        let rows = self.db.rows(
            "SELECT book, path, canonical_path, usfm FROM tiffin_books
             WHERE resource = ?1 ORDER BY sort",
            &[self.resource.id.as_str().into()],
        )?;
        rows.into_iter()
            .map(|mut row| {
                let Some(Value::Text(usfm)) = row.pop() else {
                    return Err(Error::Sql("missing book text".into()));
                };
                let code = row[0]
                    .text()
                    .and_then(|s| mise::books::upper3(s.as_bytes()))
                    .ok_or_else(|| Error::Sql("invalid book code".into()))?;
                Ok(BookFile {
                    book: BookKey::new(code),
                    path: row[1].text().unwrap_or_default().to_owned(),
                    canonical_path: row[2].text().unwrap_or_default().to_owned(),
                    usfm,
                })
            })
            .collect()
    }

    /// The whole book, including the preamble, or None when absent.
    pub fn book_usfm(&self, book: BookKey) -> Result<Option<String>, Error> {
        let rows = self.db.rows(
            "SELECT usfm FROM tiffin_books WHERE resource = ?1 AND book = ?2",
            &[
                self.resource.id.as_str().into(),
                book.to_string().as_str().into(),
            ],
        )?;
        match rows.into_iter().next().and_then(|mut row| row.pop()) {
            Some(Value::Text(usfm)) => Ok(Some(usfm)),
            Some(_) => Err(Error::Sql("missing book text".into())),
            None => Ok(None),
        }
    }

    pub fn passage_str(&self, references: &str) -> Result<Passage, Error> {
        self.passage(&reference::parse(references).map_err(Error::Reference)?)
    }

    pub fn passage(&self, references: &[Reference]) -> Result<Passage, Error> {
        let pieces = references
            .iter()
            .map(|reference| self.piece(*reference))
            .collect::<Result<_, _>>()?;
        Ok(Passage { pieces })
    }

    /// Verses whose text FTS5 matches, best first; [`Verse::snippet`] shows where.
    pub fn search(&self, query: &str, limit: u32) -> Result<Vec<Verse>, Error> {
        let rows = self.db.rows(
            "SELECT t.book, t.chapter, t.verse, t.verse_end, t.span_start, t.span_end
             FROM verse_text AS f JOIN toc AS t ON t.id = f.rowid
             WHERE verse_text MATCH ?2 AND t.resource = ?1 ORDER BY f.rank LIMIT ?3",
            &[
                self.resource.id.as_str().into(),
                query.into(),
                i64::from(limit).into(),
            ],
        )?;
        rows.iter()
            .map(|row| {
                let code = row[0].text().unwrap_or_default();
                let usfm = self.slice(code, offset(&row[4])..offset(&row[5]))?;
                Ok(Verse {
                    book: notes::book_key(&row[0]),
                    chapter: small(&row[1]),
                    verse: small(&row[2]),
                    verse_end: small(&row[3]),
                    text: verse_text(&usfm),
                    usfm,
                })
            })
            .collect()
    }

    fn piece(&self, reference: Reference) -> Result<Piece, Error> {
        let id = self.resource.id.as_str();
        let code = String::from_utf8_lossy(&reference.book.as_bytes()).into_owned();
        let book = self.db.rows(
            "SELECT path, size FROM books WHERE resource = ?1 AND book = ?2",
            &[id.into(), code.as_str().into()],
        )?;
        let Some([path, len]) = book.first().map(|row| [&row[0], &row[1]]) else {
            return Ok(Piece::missing(
                reference,
                Found::NoBook {
                    book: reference.book,
                },
            ));
        };
        let path = path.text().unwrap_or_default().to_owned();
        let rows = |sql: &str, params: &[Value]| -> Result<Vec<Row>, Error> {
            let mut all = vec![id.into(), code.as_str().into()];
            all.extend_from_slice(params);
            let rows = self.db.rows(
                &format!(
                    "SELECT kind, chapter, verse, verse_end, opening, span_end, para_start, para_end
                     FROM toc WHERE resource = ?1 AND book = ?2 AND {sql} ORDER BY opening"
                ),
                &all,
            )?;
            Ok(rows
                .iter()
                .map(|row| Row {
                    kind: row[0].text().unwrap_or_default().to_owned(),
                    chapter: small(&row[1]),
                    verse: small(&row[2]),
                    verse_end: small(&row[3]),
                    opening: offset(&row[4]),
                    end: offset(&row[5]),
                    para: row[6]
                        .int()
                        .zip(row[7].int())
                        .map(|(s, e)| s as u32..e as u32),
                })
                .collect())
        };
        let (found, found_rows) = match reference.address {
            Address::Book => {
                let whole = Row {
                    kind: "book".into(),
                    chapter: 0,
                    verse: 0,
                    verse_end: 0,
                    opening: 0,
                    end: offset(len),
                    para: None,
                };
                (Found::Whole, vec![whole])
            }
            Address::Intro => {
                let intro = rows("kind = 'intro'", &[])?;
                if intro.is_empty() {
                    return Ok(Piece::missing(reference, Found::NoChapter { chapter: 0 }));
                }
                (Found::Whole, intro)
            }
            Address::Chapters { from, to } => {
                let found = rows(
                    "chapter BETWEEN ?3 AND ?4",
                    &[i64::from(from).into(), i64::from(to).into()],
                )?;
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
                let heads = rows(
                    "kind = 'chapter' AND chapter BETWEEN ?3 AND ?4",
                    &[i64::from(from.chapter).into(), i64::from(to.chapter).into()],
                )?;
                if heads.is_empty() {
                    return Ok(Piece::missing(
                        reference,
                        Found::NoChapter {
                            chapter: from.chapter,
                        },
                    ));
                }
                let found = rows(
                    "kind IN ('title', 'verse')
                     AND (chapter > ?3 OR (chapter = ?3 AND verse_end >= ?4))
                     AND (chapter < ?5 OR (chapter = ?5 AND verse <= ?6))",
                    &[
                        i64::from(from.chapter).into(),
                        i64::from(from.verse).into(),
                        i64::from(to.chapter).into(),
                        i64::from(to.verse).into(),
                    ],
                )?;
                let last = |chapter: u16| {
                    self.db
                        .rows(
                            "SELECT max(verse_end) FROM toc WHERE resource = ?1 AND book = ?2 AND chapter = ?3",
                            &[id.into(), code.as_str().into(), i64::from(chapter).into()],
                        )
                        .map(|rows| rows.first().map_or(0, |row| small(&row[0])))
                };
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
                        last(chapter)?
                    };
                    let here: Vec<&Row> =
                        found.iter().filter(|row| row.chapter == chapter).collect();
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
            head.push_str(&self.slice(&code, para.clone())?);
            head.push('\n');
        }
        let slice = self.slice(&code, bytes.clone())?;
        let span = Span {
            path,
            bytes,
            sha256: self.resource.sha256.clone(),
        };
        Ok(Piece::new(reference, found, span, &head, &slice))
    }

    fn slice(&self, code: &str, bytes: Range<u32>) -> Result<String, Error> {
        self.cache.read(
            self.db,
            &self.resource.id,
            Part::Bible,
            code,
            bytes.start as usize..bytes.end as usize,
        )
    }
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

fn partial(missing: Vec<Address>) -> Found {
    if missing.is_empty() {
        Found::Whole
    } else {
        Found::Partial { missing }
    }
}

fn runs(numbers: impl Iterator<Item = u16>, make: impl Fn(u16, u16) -> Address) -> Vec<Address> {
    let mut out: Vec<(u16, u16)> = Vec::new();
    for n in numbers {
        match out.last_mut() {
            Some((_, end)) if *end + 1 == n => *end = n,
            _ => out.push((n, n)),
        }
    }
    out.into_iter().map(|(a, b)| make(a, b)).collect()
}

#[cfg(all(test, feature = "sqlite"))]
mod tests {
    use super::*;

    struct NoVacuum(rusqlite::Connection);

    impl Driver for NoVacuum {
        fn script(&self, sql: &str) -> Result<(), Error> {
            self.0.script(sql)
        }
        fn run(&self, sql: &str, params: &[Value]) -> Result<(), Error> {
            self.0.run(sql, params)
        }
        fn rows(&self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, Error> {
            if sql.contains("incremental_vacuum") {
                return Err(Error::Sql("database is locked".into()));
            }
            self.0.rows(sql, params)
        }
        fn select(&self, sql: &str) -> Result<(Vec<String>, Vec<Vec<Value>>), Error> {
            self.0.select(sql)
        }
    }

    #[test]
    fn a_committed_install_is_ok_when_the_vacuum_after_it_fails() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        functions::register(&conn).unwrap();
        let library = Library::on(Box::new(NoVacuum(conn))).unwrap();
        let usfm = b"\\id TIT\n\\c 1\n\\p\n\\v 1 Paul.\n".to_vec();
        let container = Container::new(vec![("57TIT.usfm".into(), usfm)]);
        assert!(library.install("t", &container, "beef").is_ok());
        assert!(library.bible("t").is_ok());
    }
}
