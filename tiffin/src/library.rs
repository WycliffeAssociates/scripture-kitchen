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
mod packed;
mod prebuilt;
mod rebuild;
mod store;

use core::ops::Range;
use std::cell::Cell;

use reference::{BookKey, Reference};

use crate::read::words::{Match, Target, Word};
use crate::read::{
    self, Book, Installed, Resource, Row, Rows, Shelved, Staged, Verse, verse_text, verse_words,
};
use crate::sql::{Driver, Value};
use crate::{Container, Error, Passage, Piece};

pub use notes::Notes;

use store::{Cache, Part};

const SCHEMA: &str = include_str!("../schema.sql");

/// The readme schema.sql writes, so an up-to-date library that holds an older one gets this one.
fn readme() -> String {
    let start = SCHEMA
        .find("VALUES ('readme',\n'")
        .expect("schema.sql writes a readme")
        + "VALUES ('readme',\n'".len();
    let end = start
        + SCHEMA[start..]
            .find("')\nON CONFLICT")
            .expect("the readme ends");
    SCHEMA[start..end].replace("''", "'")
}
pub use crate::SCHEMA_VERSION;

pub struct Library {
    db: Box<dyn Driver>,
    written: Cell<u64>,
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
        library.refold()?;
        Ok(library)
    }

    /// Brings a schema 3 file from before `notes_sha256`, `kind`, `word_links`,
    /// `word_text` or the lexicon tables up to date: every table and view it lacks, `v1_resources`
    /// anew; [`Library::refold`] then indexes the words.
    fn upgrade(&self) -> Result<(), Error> {
        self.db.script("DROP INDEX IF EXISTS sense_refs_place")?;
        let probes = [
            "SELECT kind, notes_sha256 FROM v1_resources LIMIT 0",
            "SELECT article FROM v1_word_links LIMIT 0",
            "SELECT search FROM v2_word_search LIMIT 0",
            "SELECT place FROM v1_sense_refs LIMIT 0",
        ];
        if probes.iter().all(|sql| self.db.rows(sql, &[]).is_ok())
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
            let stored = self
                .db
                .rows("SELECT value FROM tiffin WHERE key = 'readme'", &[])?;
            if stored.first().and_then(|row| row.first()) != Some(&Value::Text(readme())) {
                self.db.run(
                    "INSERT INTO tiffin (key, value) VALUES ('readme', ?1)
                     ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                    &[Value::Text(readme())],
                )?;
            }
            return Ok(());
        }
        let words = self.db.rows("SELECT 1 FROM word_text LIMIT 0", &[]).is_ok();
        self.transaction(|db| {
            if db
                .rows("SELECT notes_sha256 FROM resources LIMIT 0", &[])
                .is_err()
            {
                let links = if db.rows("SELECT 1 FROM word_links LIMIT 0", &[]).is_ok() {
                    " UNION SELECT resource FROM word_links"
                } else {
                    ""
                };
                db.script(&format!(
                    "ALTER TABLE resources ADD COLUMN notes_sha256 TEXT;
                     UPDATE resources SET notes_sha256 = sha256
                     WHERE id IN (SELECT resource FROM notes UNION SELECT resource FROM articles{links})
                       AND id NOT IN (SELECT resource FROM books);"
                ))?;
            }
            if db.rows("SELECT book FROM sense_refs LIMIT 0", &[]).is_ok() {
                db.script(
                    "DROP VIEW IF EXISTS v1_sense_refs; DROP VIEW IF EXISTS v1_senses;
                     DROP TABLE sense_refs; DROP TABLE senses;",
                )?;
            }
            db.script(&format!(
                "DROP VIEW IF EXISTS v1_resources;
                 DROP VIEW IF EXISTS tiffin_books;
                 DROP VIEW IF EXISTS v1_books;
                 {SCHEMA}"
            ))?;
            if !words {
                db.run("DELETE FROM tiffin WHERE key = 'words'", &[])?;
            }
            Ok(())
        })
    }

    /// Reindexes every Bible's words when the library's were split or folded
    /// by other rules than today's (`tiffin.words`: `words/1 fold_lemma/1`).
    fn refold(&self) -> Result<(), Error> {
        let rules = crate::read::words::rules();
        let current = self.db.rows(
            "SELECT 1 FROM tiffin WHERE key = 'words' AND value = ?1",
            &[rules.as_str().into()],
        )?;
        if !current.is_empty() {
            return Ok(());
        }
        self.transaction(|db| {
            db.run(
                "DELETE FROM word_text WHERE rowid IN (SELECT id FROM toc)",
                &[],
            )?;
            for row in db.rows("SELECT DISTINCT resource FROM books", &[])? {
                prebuilt::index_words(db, row[0].text().unwrap_or_default())?;
            }
            db.run(
                "INSERT OR REPLACE INTO tiffin (key, value) VALUES ('words', ?1)",
                &[rules.as_str().into()],
            )?;
            Ok(())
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
    /// A chapter pack restores both parts and rebuilds their indexes.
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
        if bytes.starts_with(crate::pack::MAGIC) {
            return self.install_pack(id, bytes, &found);
        }
        if prebuilt::is_prebuilt(bytes) {
            return prebuilt::install(self, id, bytes, &found, limits);
        }
        self.install(id, &Container::zip_within(bytes, limits)?, &found)
    }

    /// Write a chapter pack for `.pack`, otherwise a gzipped SQLite prebuilt.
    /// Both omit search indexes. Install builds them locally.
    pub fn export(&self, id: &str, out: &std::path::Path) -> Result<(), Error> {
        if out.extension().is_some_and(|s| s == "pack") {
            return std::fs::write(out, self.export_pack(id)?)
                .map_err(|e| Error::Io(e.to_string()));
        }
        prebuilt::export(self.db.as_ref(), id, out)
    }

    /// Empties and refills a resource's search entries from its stored text.
    pub fn reindex(&self, id: &str) -> Result<(), Error> {
        self.transaction(|db| {
            for (fts, sql) in [
                ("verse_text", "SELECT id FROM toc WHERE resource = ?1"),
                ("word_text", "SELECT id FROM toc WHERE resource = ?1"),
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

impl Staged {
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
                i64::from(
                    has(db, "notes", id)? || has(db, "articles", id)? || has(db, "word_links", id)?,
                )
                .into(),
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
    for fts in ["verse_text", "word_text"] {
        db.run(
            &format!("DELETE FROM {fts} WHERE rowid IN (SELECT id FROM toc WHERE resource = ?1)"),
            &[id.into()],
        )?;
    }
    db.run("DELETE FROM toc WHERE resource = ?1", &[id.into()])?;
    for table in ["books", "files", "chunks"] {
        db.run(
            &format!("DELETE FROM {table} WHERE resource = ?1"),
            &[id.into()],
        )?;
    }
    db.run("DELETE FROM resources WHERE id = ?1", &[id.into()])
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

fn delete_book(db: &dyn Driver, id: &str, code: &str) -> Result<(), Error> {
    for fts in ["verse_text", "word_text"] {
        db.run(
            &format!(
                "DELETE FROM {fts} WHERE rowid IN (SELECT id FROM toc WHERE resource = ?1 AND book = ?2)"
            ),
            &[id.into(), code.into()],
        )?;
    }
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

impl Book {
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
            if let Some(words) = &place.words {
                db.run(
                    "INSERT INTO word_text (rowid, words) VALUES (?1, ?2)",
                    &[row.into(), words.as_str().into()],
                )?;
            }
        }
        Ok(())
    }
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
        read::piece(self, reference)
    }

    /// The original-language words each verse of the reference aligns or tags,
    /// parsed from its stored USFM.
    pub fn words_at(&self, reference: &Reference) -> Result<Vec<Word>, Error> {
        read::aligned_at(self, *reference)
    }

    pub fn words_at_str(&self, references: &str) -> Result<Vec<Word>, Error> {
        let mut out = Vec::new();
        for reference in reference::parse(references).map_err(Error::Reference)? {
            out.extend(self.words_at(&reference)?);
        }
        Ok(out)
    }

    /// Words with recorded readings, in verse and word order.
    pub fn variants_at(&self, reference: &Reference) -> Result<Vec<Word>, Error> {
        let mut words = self.words_at(reference)?;
        words.retain(|w| w.apparatus.is_some());
        Ok(words)
    }

    /// Readings at a one-based Word::seq within the verse.
    pub fn variants_at_word(
        &self,
        book: reference::BookKey,
        chapter: u16,
        verse: u16,
        seq: u16,
    ) -> Result<Option<crate::Apparatus>, Error> {
        read::variants_at_word(self, book, chapter, verse, seq)
    }

    /// Translation spans with the original text's word order, lexicon glosses
    /// and translation word links resolved against the supplied articles.
    pub fn study_at(
        &self,
        reference: &Reference,
        original: &Bible<'_>,
        lexicon: &Notes<'_>,
        links: &Notes<'_>,
        articles: &Notes<'_>,
    ) -> Result<Vec<crate::WordStudy>, Error> {
        let words = self.words_at(reference)?;
        let source = read::study::original_words(
            reference,
            &words,
            self.resource().versification.as_deref(),
            original.resource().versification.as_deref(),
            |r| original.words_at(r),
        )?;
        read::study::study(
            &words,
            &source,
            &links.links_at(reference)?,
            |w| lexicon.entries_for_in(w, self.resource().versification.as_deref()),
            |key| articles.article(key),
        )
    }

    /// Where a word's targets sit: bytes in the book, UTF-16 in the verse text.
    pub fn targets(&self, word: &Word) -> Result<Vec<Target>, Error> {
        read::targets_of(self, word)
    }

    /// Up to `limit` words a Strong's number (`G2316`, `b:H7225`) or a lemma
    /// names, in canon order: word_text finds the verses, their USFM the words.
    pub fn concordance(&self, key: &str, limit: u32) -> Result<Vec<Word>, Error> {
        read::concordance(self, key, limit)
    }

    /// The words a twl link's quote names at its verse; `original` the
    /// original-language Bible's words there, when there is one.
    pub fn link_words(
        &self,
        link: &crate::notes::Link,
        original: Option<&[Word]>,
    ) -> Result<Vec<Match>, Error> {
        let aligned = self.words_at(&read::verse_of(link))?;
        Ok(read::words::link_words(link, &aligned, original))
    }
}

impl Shelved for Bible<'_> {
    fn sha256(&self) -> &str {
        &self.resource.sha256
    }

    fn book(&self, code: &str) -> Result<Option<(String, u32)>, Error> {
        let rows = self.db.rows(
            "SELECT path, size FROM books WHERE resource = ?1 AND book = ?2",
            &[self.resource.id.as_str().into(), code.into()],
        )?;
        Ok(rows.first().map(|row| {
            (
                row[0].text().unwrap_or_default().to_owned(),
                offset(&row[1]),
            )
        }))
    }

    fn rows(&self, code: &str, rows: Rows) -> Result<Vec<Row>, Error> {
        let mut params: Vec<Value> = vec![self.resource.id.as_str().into(), code.into()];
        let filter = match rows {
            Rows::Intro => "kind = 'intro'",
            Rows::Chapters(from, to) | Rows::Heads(from, to) => {
                params.extend([i64::from(from).into(), i64::from(to).into()]);
                if matches!(rows, Rows::Heads(..)) {
                    "kind = 'chapter' AND chapter BETWEEN ?3 AND ?4"
                } else {
                    "chapter BETWEEN ?3 AND ?4"
                }
            }
            Rows::Verses(from, to) => {
                params.extend([
                    i64::from(from.chapter).into(),
                    i64::from(from.verse).into(),
                    i64::from(to.chapter).into(),
                    i64::from(to.verse).into(),
                ]);
                "kind IN ('title', 'verse')
                 AND (chapter > ?3 OR (chapter = ?3 AND verse_end >= ?4))
                 AND (chapter < ?5 OR (chapter = ?5 AND verse <= ?6))"
            }
        };
        let found = self.db.rows(
            &format!(
                "SELECT kind, chapter, verse, verse_end, opening, span_end, para_start, para_end
                 FROM toc WHERE resource = ?1 AND book = ?2 AND {filter} ORDER BY opening"
            ),
            &params,
        )?;
        Ok(found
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
    }

    fn word_verses(&self, token: &str) -> Result<Vec<(String, Row)>, Error> {
        let found = self.db.rows(
            "SELECT t.book, t.kind, t.chapter, t.verse, t.verse_end, t.opening, t.span_end
             FROM word_text AS f JOIN toc AS t ON t.id = f.rowid
             WHERE word_text MATCH ?2 AND t.resource = ?1",
            &[
                self.resource.id.as_str().into(),
                Value::Text(format!("\"{token}\"")),
            ],
        )?;
        Ok(found
            .iter()
            .map(|row| {
                (
                    row[0].text().unwrap_or_default().to_owned(),
                    Row {
                        kind: row[1].text().unwrap_or_default().to_owned(),
                        chapter: small(&row[2]),
                        verse: small(&row[3]),
                        verse_end: small(&row[4]),
                        opening: offset(&row[5]),
                        end: offset(&row[6]),
                        para: None,
                    },
                )
            })
            .collect())
    }

    fn last_verse(&self, code: &str, chapter: u16) -> Result<u16, Error> {
        Ok(self
            .db
            .rows(
                "SELECT max(verse_end) FROM toc WHERE resource = ?1 AND book = ?2 AND chapter = ?3",
                &[
                    self.resource.id.as_str().into(),
                    code.into(),
                    i64::from(chapter).into(),
                ],
            )?
            .first()
            .map_or(0, |row| small(&row[0])))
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
