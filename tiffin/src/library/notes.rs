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

use super::store::{self, Cache, Part};
use super::{Library, SCHEMA_VERSION, offset, small};
use crate::Error;
use crate::notes::{self, Article, Link, Parts, Scope};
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
    cache: Cache<'l>,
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

    /// The words around the query's first hit in the body (heading if none),
    /// the hit in `[…]`.
    pub fn snippet(&self, query: &str) -> String {
        let text = self.text();
        crate::snippet_hit(&text, query, 12)
            .or_else(|| crate::snippet_hit(self.heading.as_deref()?, query, 12))
            .unwrap_or_else(|| crate::snippet(&text, query, 12))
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
            items = write(db, id, parts, sha256)?;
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
        let db = self.db.as_ref();
        if !["notes", "articles", "word_links"]
            .iter()
            .try_fold(false, |any, table| {
                Ok::<_, Error>(any || super::has(db, table, id)?)
            })?
        {
            return Err(Error::NoPart {
                id: id.to_owned(),
                part: "notes",
            });
        }
        Ok(Notes {
            db: self.db.as_ref(),
            id: id.to_owned(),
            cache: Cache::new(&self.written),
        })
    }
}

/// Writes the parts in the caller's transaction; how many items.
pub(super) fn write(
    db: &dyn Driver,
    id: &str,
    parts: &Parts,
    sha256: &str,
) -> Result<usize, Error> {
    db.run(
        "INSERT INTO resources (id, title, language, direction, copyright, sha256, schema, notes_sha256)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?6)
         ON CONFLICT (id) DO UPDATE SET
             title = iif(?8, coalesce(title, ?2), ?2),
             language = iif(?8, coalesce(language, ?3), ?3),
             direction = iif(?8, coalesce(direction, ?4), ?4),
             copyright = iif(?8, coalesce(copyright, ?5), ?5),
             sha256 = iif(?8, sha256, ?6),
             schema = ?7, notes_sha256 = ?6",
        &[
            id.into(),
            parts.title.as_deref().into(),
            parts.language.as_deref().into(),
            parts.direction.as_deref().into(),
            parts.copyright.as_deref().into(),
            sha256.into(),
            SCHEMA_VERSION.into(),
            i64::from(super::has(db, "books", id)?).into(),
        ],
    )?;
    delete(db, id)?;
    let mut items = 0;
    for book in &parts.books {
        items += write_book(db, id, book)?;
    }
    db.run(
        "INSERT INTO contents (resource, sort, chapter, place, verse, notes)
         SELECT i.resource, n.sort, i.chapter,
                CASE i.scope WHEN 'intro' THEN 0 WHEN 'chapter' THEN 1 ELSE 2 END, i.verse, count(*)
         FROM items AS i JOIN notes AS n ON n.resource = i.resource AND n.book = i.book
         WHERE i.resource = ?1
         GROUP BY i.book, i.scope, i.chapter, i.verse",
        &[id.into()],
    )?;
    for article in &parts.articles {
        write_article(db, id, article)?;
    }
    for (seq, link) in parts.links.iter().enumerate() {
        db.run(
            "INSERT INTO word_links (resource, book, chapter, verse, seq, id, tags, quote, occurrence, article)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            &[
                id.into(),
                link.book.to_string().as_str().into(),
                i64::from(link.chapter).into(),
                i64::from(link.verse).into(),
                (seq as i64).into(),
                link.id.as_deref().into(),
                link.tags.as_deref().into(),
                link.quote.as_deref().into(),
                link.occurrence.map(i64::from).into(),
                link.article.as_str().into(),
            ],
        )?;
    }
    Ok(items)
}

pub(super) fn delete(db: &dyn Driver, id: &str) -> Result<(), Error> {
    db.run(
        "DELETE FROM note_text WHERE rowid IN (SELECT item FROM items WHERE resource = ?1)",
        &[id.into()],
    )?;
    db.run(
        "DELETE FROM article_text WHERE rowid IN (SELECT article FROM articles WHERE resource = ?1)",
        &[id.into()],
    )?;
    db.run(
        "DELETE FROM chunks WHERE resource = ?1 AND part = 'notes'",
        &[id.into()],
    )?;
    for table in [
        "contents",
        "items",
        "notes",
        "article_refs",
        "articles",
        "word_links",
    ] {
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

fn next_id(db: &dyn Driver, sql: &str) -> Result<i64, Error> {
    Ok(db
        .rows(sql, &[])?
        .first()
        .and_then(|row| row[0].int())
        .unwrap_or(1))
}

fn write_book(db: &dyn Driver, id: &str, book: &notes::Book) -> Result<usize, Error> {
    let code = book.book.to_string();
    db.run(
        "INSERT INTO notes (resource, book, sort, size) VALUES (?1, ?2, ?3, ?4)",
        &[
            id.into(),
            code.as_str().into(),
            (mise::books::canonical_rank(book.book) as i64).into(),
            (book.usfm.len() as i64).into(),
        ],
    )?;
    store::write(
        db,
        id,
        Part::Notes,
        &code,
        book.usfm.as_bytes(),
        &store::chunk_starts(&book.usfm),
    )?;
    let next = next_id(db, "SELECT coalesce(max(item), 0) + 1 FROM items")?;
    let items = notes::items(&book.usfm);
    for (i, item) in items.iter().enumerate() {
        let row = next + i as i64;
        let to = item.to.unwrap_or((item.chapter, item.verse));
        let fields = book.fields.get(i).cloned().flatten();
        db.run(
            "INSERT INTO items (item, resource, book, scope, chapter, verse, to_chapter, to_verse, id,
                 quote, occurrence, support, heading, body_start, body_end, fields)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            &[
                row.into(),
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
            ],
        )?;
        db.run(
            "INSERT INTO note_text (rowid, heading, text) VALUES (?1, ?2, ?3)",
            &[
                row.into(),
                item.heading.as_deref().into(),
                notes::text(&book.usfm[item.body.clone()]).as_str().into(),
            ],
        )?;
    }
    Ok(items.len())
}

fn write_article(db: &dyn Driver, id: &str, article: &Article) -> Result<(), Error> {
    let row = next_id(db, "SELECT coalesce(max(article), 0) + 1 FROM articles")?;
    db.run(
        "INSERT INTO articles (article, resource, key, title, size, body, fields)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        &[
            row.into(),
            id.into(),
            article.key.as_str().into(),
            article.title.as_str().into(),
            (article.usfm.len() as i64).into(),
            Value::Blob(store::deflate(article.usfm.as_bytes(), &article.key)?),
            article.fields.as_deref().into(),
        ],
    )?;
    db.run(
        "INSERT INTO article_text (rowid, title, text) VALUES (?1, ?2, ?3)",
        &[
            row.into(),
            article.title.as_str().into(),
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

/// [`bounds`] read back: the whole book is `Book` again, a whole chapter run
/// `Chapters`.
pub(super) fn reference(book: BookKey, from: (u16, u16), to: (u16, u16)) -> Reference {
    let last = last_chapter(book);
    let address = if from == (0, 0) && to == (0, 0) {
        Address::Intro
    } else if from == (0, 0) && to == (last, last_verse(book, last)) {
        Address::Book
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
    i.occurrence, i.support, i.heading, i.fields, i.body_start, i.body_end";

pub(super) fn book_key(value: &Value) -> BookKey {
    value
        .text()
        .and_then(|code| mise::books::upper3(code.as_bytes()))
        .map_or(BookKey::new(*b"XXA"), BookKey::new)
}

fn note(row: &[Value]) -> Note {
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
        usfm: String::new(),
    }
}

impl Notes<'_> {
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Notes from [`NOTE_COLUMNS`] rows, each body read from its book's chunks.
    fn notes(&self, rows: Vec<Vec<Value>>) -> Result<Vec<Note>, Error> {
        rows.iter()
            .map(|row| {
                let mut found = note(row);
                let range = offset(&row[12]) as usize..offset(&row[13]) as usize;
                found.usfm = self.cache.read(
                    self.db,
                    &self.id,
                    Part::Notes,
                    &found.book.to_string(),
                    range,
                )?;
                Ok(found)
            })
            .collect()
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
                 WHERE i.resource = ?1 AND i.book = ?2 AND {place} ORDER BY i.body_start"
            ),
            &params,
        )?;
        self.notes(rows)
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
            "SELECT n.book, CASE c.place WHEN 0 THEN 'intro' WHEN 1 THEN 'chapter' ELSE 'verse' END,
                    c.chapter, c.verse, c.notes
             FROM contents AS c JOIN notes AS n ON n.resource = c.resource AND n.sort = c.sort
             WHERE c.resource = ?1 ORDER BY c.sort, c.chapter, c.place, c.verse",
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

    /// FTS5 over each item's heading and body text, best first;
    /// [`Note::snippet`] shows where.
    pub fn search(&self, query: &str, limit: u32) -> Result<Vec<Note>, Error> {
        let rows = self.db.rows(
            &format!(
                "SELECT {NOTE_COLUMNS} FROM note_text AS f
                 JOIN items AS i ON i.item = f.rowid
                 WHERE note_text MATCH ?2 AND i.resource = ?1 ORDER BY f.rank LIMIT ?3"
            ),
            &[
                self.id.as_str().into(),
                query.into(),
                i64::from(limit).into(),
            ],
        )?;
        self.notes(rows)
    }

    pub fn article(&self, key: &str) -> Result<Option<Article>, Error> {
        let rows = self.db.rows(
            "SELECT key, title, body, fields FROM articles WHERE resource = ?1 AND key = ?2",
            &[self.id.as_str().into(), key.into()],
        )?;
        let Some(mut row) = rows.into_iter().next() else {
            return Ok(None);
        };
        let mut article = Article {
            key: row[0].text().unwrap_or_default().to_owned(),
            title: row[1].text().unwrap_or_default().to_owned(),
            fields: row[3].text().map(str::to_owned),
            usfm: String::from_utf8(store::inflate(
                &core::mem::replace(&mut row[2], Value::Null)
                    .into_blob()
                    .unwrap_or_default(),
            )?)
            .map_err(|_| Error::NotUtf8(key.to_owned()))?,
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

    /// The words and verses inside the reference sent to an article, in
    /// source order.
    pub fn links_at(&self, reference: &Reference) -> Result<Vec<Link>, Error> {
        let Some((from, to)) = bounds(reference) else {
            return Ok(Vec::new());
        };
        self.links(
            "WHERE resource = ?1 AND book = ?2 AND (chapter, verse) BETWEEN (?3, ?4) AND (?5, ?6)
             ORDER BY chapter, verse, seq",
            &[
                self.id.as_str().into(),
                reference.book.to_string().as_str().into(),
                i64::from(from.0).into(),
                i64::from(from.1).into(),
                i64::from(to.0).into(),
                i64::from(to.1).into(),
            ],
        )
    }

    pub fn links_at_str(&self, references: &str) -> Result<Vec<Link>, Error> {
        let mut out = Vec::new();
        for reference in reference::parse(references).map_err(Error::Reference)? {
            out.extend(self.links_at(&reference)?);
        }
        Ok(out)
    }

    /// Where an article is linked from, in canon order.
    pub fn links_to(&self, article: &str) -> Result<Vec<Link>, Error> {
        let mut out = self.links(
            "WHERE resource = ?1 AND article = ?2",
            &[self.id.as_str().into(), article.into()],
        )?;
        out.sort_by_key(|link| {
            (
                mise::books::canonical_rank(link.book),
                link.chapter,
                link.verse,
            )
        });
        Ok(out)
    }

    fn links(&self, filter: &str, params: &[Value]) -> Result<Vec<Link>, Error> {
        let rows = self.db.rows(
            &format!(
                "SELECT book, chapter, verse, id, tags, quote, occurrence, article FROM word_links {filter}"
            ),
            params,
        )?;
        Ok(rows
            .iter()
            .filter_map(|row| {
                let text = |at: usize| row[at].text().map(str::to_owned);
                Some(Link {
                    book: book_key(&row[0]),
                    chapter: u16::try_from(row[1].int()?).ok()?,
                    verse: u16::try_from(row[2].int()?).ok()?,
                    id: text(3),
                    tags: text(4),
                    quote: text(5),
                    occurrence: row[6].int().and_then(|n| u16::try_from(n).ok()),
                    article: text(7)?,
                })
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
