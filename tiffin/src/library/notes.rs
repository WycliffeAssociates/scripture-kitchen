//! Notes and articles in the library: installed from [`Parts`], read back by place.
//!
//! ```text
//! library.install_notes("tyndale", &parts, sha)  → 66 books, 16 989 items, 423 articles
//! library.notes("tyndale")?.at_str("GEN 1:5")?   → [Note 1:1-2:3, Note 1:3-13, Note 1:5]   every range touching 1:5
//! notes.contents()?                              → [GEN intro 1, GEN 1 title 0 …, GEN 1:1 4, …]
//! notes.article("AdamAndEve")?                   → Some(Article { title: "Adam and Eve", usfm, refs, further })
//! notes.articles_at_str("GEN 12")?               → [Listing { key: "Abraham", title: "Abraham", kind: Refs }, …]
//! notes.search("Melchizedek", 20)?               → the 20 best notes, heading or body
//! ```

use mise::books::BookKey;
use reference::{Address, Point, Reference};

use super::{Library, SCHEMA_VERSION, offset, small};
use crate::Error;
use crate::notes::{self, Article, Parts, Scope};
use crate::sql::{Driver, Value};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotesInstalled {
    pub books: Vec<BookKey>,
    pub items: usize,
    pub articles: usize,
}

pub struct Notes<'l> {
    db: &'l dyn Driver,
    id: String,
}

/// One item read back: its place, its typed fields, and its body as USFM.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub book: BookKey,
    pub scope: Scope,
    pub chapter: u16,
    /// 0 for an intro, and for a title's note.
    pub verse: u16,
    pub to: Option<(u16, u16)>,
    pub id: Option<String>,
    pub quote: Option<String>,
    pub occurrence: Option<String>,
    pub support: Option<String>,
    pub heading: Option<String>,
    /// A JSON object: what the source had that the vocabulary doesn't.
    pub fields: Option<String>,
    pub usfm: String,
}

impl Note {
    pub fn markdown(&self) -> String {
        notes::markdown(&self.usfm)
    }

    pub fn html(&self) -> String {
        notes::html(&self.usfm)
    }

    pub fn text(&self) -> String {
        notes::text(&self.usfm)
    }
}

/// One line of a resource's contents: a place and how many items it has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub book: BookKey,
    pub scope: Scope,
    pub chapter: u16,
    pub verse: u16,
    pub notes: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefKind {
    /// The article is about the passage.
    Refs,
    /// The article sends a reader there.
    Further,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    pub key: String,
    pub title: String,
    pub kind: RefKind,
}

impl Library {
    /// Adds the notes and articles, or replaces them, in one transaction,
    /// once [`notes::problems`] finds none; else [`Error::Notes`] and nothing
    /// is written. A Bible under the same id is left as it is.
    pub fn install_notes(
        &self,
        id: &str,
        parts: &Parts,
        sha256: &str,
    ) -> Result<NotesInstalled, Error> {
        let problems = notes::problems(parts);
        if !problems.is_empty() {
            return Err(Error::Notes(problems));
        }
        let mut items = 0;
        self.transaction(|db| {
            db.run(
                "INSERT INTO resources (id, title, language, direction, copyright, sha256, schema)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT (id) DO UPDATE SET title = ?2, language = ?3, direction = ?4,
                     copyright = ?5, sha256 = ?6, schema = ?7",
                &[
                    id.into(),
                    parts.title.as_deref().into(),
                    parts.language.as_deref().into(),
                    parts.direction.as_deref().into(),
                    parts.copyright.as_deref().into(),
                    sha256.into(),
                    SCHEMA_VERSION.into(),
                ],
            )?;
            delete(db, id)?;
            for book in &parts.books {
                items += write_book(db, id, book)?;
            }
            for article in &parts.articles {
                write_article(db, id, article)?;
            }
            db.run(
                "INSERT INTO note_text (rowid, heading, text)
                 SELECT item, heading, text FROM items WHERE resource = ?1",
                &[id.into()],
            )?;
            db.run(
                "INSERT INTO article_text (rowid, title, text)
                 SELECT article, title, text FROM articles WHERE resource = ?1",
                &[id.into()],
            )?;
            Ok(())
        })?;
        Ok(NotesInstalled {
            books: parts.books.iter().map(|b| b.book).collect(),
            items,
            articles: parts.articles.len(),
        })
    }

    pub fn notes(&self, id: &str) -> Result<Notes<'_>, Error> {
        if self
            .db
            .rows("SELECT 1 FROM resources WHERE id = ?1", &[id.into()])?
            .is_empty()
        {
            return Err(Error::NoResource(id.to_owned()));
        }
        Ok(Notes {
            db: self.db.as_ref(),
            id: id.to_owned(),
        })
    }
}

pub(super) fn delete(db: &dyn Driver, id: &str) -> Result<(), Error> {
    db.run(
        "INSERT INTO note_text (note_text, rowid, heading, text)
         SELECT 'delete', item, heading, text FROM items WHERE resource = ?1",
        &[id.into()],
    )?;
    db.run(
        "INSERT INTO article_text (article_text, rowid, title, text)
         SELECT 'delete', article, title, text FROM articles WHERE resource = ?1",
        &[id.into()],
    )?;
    for table in ["items", "notes", "article_refs", "articles"] {
        db.run(
            &format!("DELETE FROM {table} WHERE resource = ?1"),
            &[id.into()],
        )?;
    }
    Ok(())
}

fn scope_name(scope: Scope, verse: u16) -> &'static str {
    match scope {
        Scope::BookIntro => "intro",
        Scope::ChapterIntro => "chapter",
        Scope::Verse if verse == 0 => "title",
        Scope::Verse => "verse",
    }
}

fn scope_of(name: &str) -> Scope {
    match name {
        "intro" => Scope::BookIntro,
        "chapter" => Scope::ChapterIntro,
        _ => Scope::Verse,
    }
}

fn write_book(db: &dyn Driver, id: &str, book: &notes::Book) -> Result<usize, Error> {
    let code = book.book.to_string();
    db.run(
        "INSERT INTO notes (resource, book, sort, usfm) VALUES (?1, ?2, ?3, ?4)",
        &[
            id.into(),
            code.as_str().into(),
            (mise::books::canonical_rank(book.book) as i64).into(),
            Value::Blob(book.usfm.as_bytes().to_vec()),
        ],
    )?;
    let items = notes::items(&book.usfm);
    for (i, item) in items.iter().enumerate() {
        let to = item.to.unwrap_or((item.chapter, item.verse));
        let fields = book.fields.get(i).cloned().flatten();
        db.run(
            "INSERT INTO items (resource, book, scope, chapter, verse, to_chapter, to_verse, id, quote,
                 occurrence, support, heading, body_start, body_end, fields, text)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            &[
                id.into(),
                code.as_str().into(),
                scope_name(item.scope, item.verse).into(),
                i64::from(item.chapter).into(),
                i64::from(item.verse).into(),
                i64::from(to.0).into(),
                i64::from(to.1).into(),
                item.id.as_deref().into(),
                item.quote.as_deref().into(),
                item.occurrence.as_deref().into(),
                item.support.as_deref().into(),
                item.heading.as_deref().into(),
                (item.body.start as i64).into(),
                (item.body.end as i64).into(),
                fields.as_deref().into(),
                notes::text(&book.usfm[item.body.clone()]).as_str().into(),
            ],
        )?;
    }
    Ok(items.len())
}

fn write_article(db: &dyn Driver, id: &str, article: &Article) -> Result<(), Error> {
    db.run(
        "INSERT INTO articles (resource, key, title, usfm, fields, text) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        &[
            id.into(),
            article.key.as_str().into(),
            article.title.as_str().into(),
            Value::Blob(article.usfm.as_bytes().to_vec()),
            article.fields.as_deref().into(),
            article.text().as_str().into(),
        ],
    )?;
    for (kind, refs) in [("refs", &article.refs), ("further", &article.further)] {
        for reference in refs {
            let Some((from, to)) = bounds(reference) else {
                continue;
            };
            db.run(
                "INSERT INTO article_refs (resource, article, kind, book, chapter, verse, to_chapter, to_verse)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                &[
                    id.into(),
                    article.key.as_str().into(),
                    kind.into(),
                    reference.book.to_string().as_str().into(),
                    i64::from(from.0).into(),
                    i64::from(from.1).into(),
                    i64::from(to.0).into(),
                    i64::from(to.1).into(),
                ],
            )?;
        }
    }
    Ok(())
}

/// The last verse canon knows for the chapter (eng, then org), else 999.
fn last_verse(book: BookKey, chapter: u16) -> u16 {
    ["eng", "org"]
        .into_iter()
        .find_map(|name| canon::scheme(name)?.last_verse(book, chapter))
        .unwrap_or(999)
}

fn last_chapter(book: BookKey) -> u16 {
    ["eng", "org"]
        .into_iter()
        .find_map(|name| canon::scheme(name)?.chapters(book))
        .unwrap_or(999)
}

/// A reference's first and last (chapter, verse): a chapter runs from its
/// title, verse 0, to its last verse; an intro is (0, 0).
fn bounds(reference: &Reference) -> Option<((u16, u16), (u16, u16))> {
    let book = reference.book;
    Some(match reference.address {
        Address::Intro => ((0, 0), (0, 0)),
        Address::Book => {
            let last = last_chapter(book);
            ((0, 0), (last, last_verse(book, last)))
        }
        Address::Chapters { from, to } => ((from, 0), (to, last_verse(book, to))),
        Address::Verses { from, to } => ((from.chapter, from.verse), (to.chapter, to.verse)),
    })
}

/// [`bounds`] read back: a whole chapter run is `Chapters` again.
fn reference(book: BookKey, from: (u16, u16), to: (u16, u16)) -> Reference {
    let address = if from == (0, 0) && to == (0, 0) {
        Address::Intro
    } else if from.1 == 0 && to.1 == last_verse(book, to.0) {
        Address::Chapters {
            from: from.0,
            to: to.0,
        }
    } else {
        Address::Verses {
            from: Point::verse(from.0, from.1),
            to: Point::verse(to.0, to.1),
        }
    };
    Reference { book, address }
}

const NOTE_COLUMNS: &str =
    "i.book, i.scope, i.chapter, i.verse, i.to_chapter, i.to_verse, i.id, i.quote,
    i.occurrence, i.support, i.heading, i.fields,
    substr(n.usfm, i.body_start + 1, i.body_end - i.body_start)";

fn book_key(value: &Value) -> BookKey {
    value
        .text()
        .and_then(|code| mise::books::upper3(code.as_bytes()))
        .map_or(BookKey::new(*b"XXA"), BookKey::new)
}

fn note(row: Vec<Value>) -> Note {
    let text = |at: usize| row[at].text().map(str::to_owned);
    let (chapter, verse) = (small(&row[2]), small(&row[3]));
    let to = (small(&row[4]), small(&row[5]));
    Note {
        book: book_key(&row[0]),
        scope: scope_of(row[1].text().unwrap_or_default()),
        chapter,
        verse,
        to: (to > (chapter, verse)).then_some(to),
        id: text(6),
        quote: text(7),
        occurrence: text(8),
        support: text(9),
        heading: text(10),
        fields: text(11),
        usfm: row
            .into_iter()
            .nth(12)
            .and_then(Value::into_blob)
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .unwrap_or_default(),
    }
}

impl Notes<'_> {
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Every item touching the reference, in book order: a verse range gets
    /// the notes whose own range overlaps it, a chapter its intro, title and
    /// notes, a book everything, `GEN 0` the book intro.
    pub fn at(&self, reference: &Reference) -> Result<Vec<Note>, Error> {
        let book = reference.book.to_string();
        let mut params: Vec<Value> = vec![self.id.as_str().into(), book.as_str().into()];
        let place = match reference.address {
            Address::Book => "1",
            Address::Intro => "i.scope = 'intro'",
            Address::Chapters { from, to } => {
                params.extend([i64::from(from).into(), i64::from(to).into()]);
                "i.scope <> 'intro' AND i.chapter <= ?4 AND i.to_chapter >= ?3"
            }
            Address::Verses { from, to } => {
                params.extend([
                    i64::from(from.chapter).into(),
                    i64::from(from.verse).into(),
                    i64::from(to.chapter).into(),
                    i64::from(to.verse).into(),
                ]);
                "i.scope IN ('title', 'verse')
                 AND (i.chapter, i.verse) <= (?5, ?6) AND (i.to_chapter, i.to_verse) >= (?3, ?4)"
            }
        };
        let rows = self.db.rows(
            &format!(
                "SELECT {NOTE_COLUMNS} FROM items AS i
                 JOIN notes AS n ON n.resource = i.resource AND n.book = i.book
                 WHERE i.resource = ?1 AND i.book = ?2 AND {place} ORDER BY i.body_start"
            ),
            &params,
        )?;
        Ok(rows.into_iter().map(note).collect())
    }

    /// [`Notes::at`] for each reference `reference::parse` reads.
    pub fn at_str(&self, references: &str) -> Result<Vec<Note>, Error> {
        let mut out = Vec::new();
        for reference in reference::parse(references).map_err(Error::Reference)? {
            out.extend(self.at(&reference)?);
        }
        Ok(out)
    }

    /// Per book, in canon order: its intro, then per chapter its intro, its
    /// title and each verse that has notes, with how many.
    pub fn contents(&self) -> Result<Vec<Entry>, Error> {
        let rows = self.db.rows(
            "SELECT book, scope, chapter, verse, notes FROM v1_contents WHERE resource = ?1
             ORDER BY sort, chapter, scope <> 'intro', scope <> 'chapter', verse",
            &[self.id.as_str().into()],
        )?;
        Ok(rows
            .iter()
            .map(|row| Entry {
                book: book_key(&row[0]),
                scope: scope_of(row[1].text().unwrap_or_default()),
                chapter: small(&row[2]),
                verse: small(&row[3]),
                notes: offset(&row[4]),
            })
            .collect())
    }

    /// FTS5 over each item's heading and body text, best first.
    pub fn search(&self, query: &str, limit: u32) -> Result<Vec<Note>, Error> {
        let rows = self.db.rows(
            &format!(
                "SELECT {NOTE_COLUMNS} FROM note_text AS f
                 JOIN items AS i ON i.item = f.rowid
                 JOIN notes AS n ON n.resource = i.resource AND n.book = i.book
                 WHERE note_text MATCH ?2 AND i.resource = ?1 ORDER BY f.rank LIMIT ?3"
            ),
            &[
                self.id.as_str().into(),
                query.into(),
                i64::from(limit).into(),
            ],
        )?;
        Ok(rows.into_iter().map(note).collect())
    }

    pub fn article(&self, key: &str) -> Result<Option<Article>, Error> {
        let rows = self.db.rows(
            "SELECT key, title, usfm, fields FROM articles WHERE resource = ?1 AND key = ?2",
            &[self.id.as_str().into(), key.into()],
        )?;
        let Some(mut row) = rows.into_iter().next() else {
            return Ok(None);
        };
        let mut article = Article {
            key: row[0].text().unwrap_or_default().to_owned(),
            title: row[1].text().unwrap_or_default().to_owned(),
            fields: row[3].text().map(str::to_owned),
            usfm: core::mem::replace(&mut row[2], Value::Null)
                .into_blob()
                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
                .unwrap_or_default(),
            refs: Vec::new(),
            further: Vec::new(),
        };
        for row in self.db.rows(
            "SELECT kind, book, chapter, verse, to_chapter, to_verse FROM article_refs
             WHERE resource = ?1 AND article = ?2 ORDER BY rowid",
            &[self.id.as_str().into(), key.into()],
        )? {
            let found = reference(
                book_key(&row[1]),
                (small(&row[2]), small(&row[3])),
                (small(&row[4]), small(&row[5])),
            );
            match row[0].text() {
                Some("refs") => article.refs.push(found),
                _ => article.further.push(found),
            }
        }
        Ok(Some(article))
    }

    /// Every article's key and title, by title.
    pub fn articles(&self) -> Result<Vec<(String, String)>, Error> {
        let rows = self.db.rows(
            "SELECT key, title FROM articles WHERE resource = ?1 ORDER BY title, key",
            &[self.id.as_str().into()],
        )?;
        Ok(rows
            .iter()
            .map(|row| {
                (
                    row[0].text().unwrap_or_default().to_owned(),
                    row[1].text().unwrap_or_default().to_owned(),
                )
            })
            .collect())
    }

    /// The articles whose refs or further-study passages touch the reference:
    /// those about it first, then those that send a reader to it, each once.
    pub fn articles_at(&self, reference: &Reference) -> Result<Vec<Listing>, Error> {
        let Some((from, to)) = bounds(reference) else {
            return Ok(Vec::new());
        };
        let rows = self.db.rows(
            "SELECT r.article, a.title, max(r.kind) FROM article_refs AS r
             JOIN articles AS a ON a.resource = r.resource AND a.key = r.article
             WHERE r.resource = ?1 AND r.book = ?2
               AND (r.chapter, r.verse) <= (?5, ?6) AND (r.to_chapter, r.to_verse) >= (?3, ?4)
             GROUP BY r.article ORDER BY max(r.kind) DESC, a.title",
            &[
                self.id.as_str().into(),
                reference.book.to_string().as_str().into(),
                i64::from(from.0).into(),
                i64::from(from.1).into(),
                i64::from(to.0).into(),
                i64::from(to.1).into(),
            ],
        )?;
        Ok(rows
            .iter()
            .map(|row| Listing {
                key: row[0].text().unwrap_or_default().to_owned(),
                title: row[1].text().unwrap_or_default().to_owned(),
                kind: if row[2].text() == Some("refs") {
                    RefKind::Refs
                } else {
                    RefKind::Further
                },
            })
            .collect())
    }

    pub fn articles_at_str(&self, references: &str) -> Result<Vec<Listing>, Error> {
        let mut out: Vec<Listing> = Vec::new();
        for reference in reference::parse(references).map_err(Error::Reference)? {
            for listing in self.articles_at(&reference)? {
                if !out.iter().any(|l| l.key == listing.key) {
                    out.push(listing);
                }
            }
        }
        Ok(out)
    }
}
