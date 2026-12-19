//! Notes and articles in the library: installed from [`Parts`], read back by place.
//!
//! ```text
//! library.install_notes("tyndale", &parts, sha)  → 66 books, 16 989 items, 423 articles
//! library.notes("tyndale")?.at_str("GEN 1:5")?   → [Note 1:1-2:3, Note 1:3-13, Note 1:5]   every range touching 1:5
//! notes.contents()?                              → [GEN intro 1, GEN 1 title 0 …, GEN 1:1 4, …]
//! notes.article("AdamAndEve")?                   → Some(Article { title: "Adam and Eve", usfm, refs, further })
//! notes.articles_at_str("GEN 12")?               → [Listing { key: "Abraham", title: "Abraham", kind: Refs }, …]
//! notes.search("Melchizedek", 20)?               → the 20 best notes, heading or body
//! lexicon.entries("G2316")?                      → [LexiconEntry { title: "θεός", senses: [12.1 God, …] }]
//! lexicon.entries_for(&word)?                    → the word's entry, `here` the sense its verse has
//! ```

use mise::books::BookKey;
use reference::{Address, Reference};

use super::store::{self, Cache, Part};
use super::{Library, SCHEMA_VERSION, offset, small};
use crate::Error;
use crate::notes::{self, Article, Link, Parts, Sense, VerseRef};
use crate::read::lexicon::{self, Key, LexiconEntry};
use crate::read::notes::{
    Entry, Listing, Note, NotesInstalled, RefKind, bounds, reference, scope_name, scope_of,
};
use crate::read::words::Word;
use crate::sql::{Driver, Value};

pub struct Notes<'l> {
    db: &'l dyn Driver,
    id: String,
    cache: Cache<'l>,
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
            links: parts.links.len(),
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
        if !["notes", "articles", "word_links", "senses"]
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
    for lexeme in &parts.lexemes {
        db.run(
            "INSERT INTO lexemes (resource, strong, lemma, article) VALUES (?1, ?2, ?3, ?4)",
            &[
                id.into(),
                lexeme.strong.as_deref().into(),
                lexeme.lemma.as_str().into(),
                lexeme.article.as_str().into(),
            ],
        )?;
    }
    for (seq, sense) in parts.senses.iter().enumerate() {
        let sense_id = sense.id as i64;
        let key = next_id(db, "SELECT max(key) + 1 FROM senses")?;
        db.run(
            "INSERT INTO senses (key, resource, sense, article, seq, code, part_of_speech, glosses, definition, domains)
             VALUES (?10, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            &[
                id.into(),
                sense_id.into(),
                sense.article.as_str().into(),
                (seq as i64).into(),
                sense.code.as_deref().into(),
                sense.part_of_speech.as_deref().into(),
                lexicon::json_strings(&sense.glosses).as_str().into(),
                sense.definition.as_deref().into(),
                lexicon::json_strings(&sense.domains).as_str().into(),
                key.into(),
            ],
        )?;
        for verse in &sense.refs {
            db.run(
                "INSERT OR IGNORE INTO sense_refs (key, place) VALUES (?1, ?2)",
                &[key.into(), lexicon::place(*verse).into()],
            )?;
        }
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
    db.run(
        "DELETE FROM sense_refs WHERE key IN (SELECT key FROM senses WHERE resource = ?1)",
        &[id.into()],
    )?;
    for table in [
        "contents",
        "items",
        "notes",
        "senses",
        "lexemes",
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
                    occurrence: row[6].int().and_then(|n| i32::try_from(n).ok()),
                    article: text(7)?,
                })
            })
            .collect())
    }

    /// A lexicon's entries for a Strong's number (any form) or a lemma.
    pub fn entries(&self, key: &str) -> Result<Vec<LexiconEntry>, Error> {
        Ok(lexicon::finish(self.lookup(&lexicon::key_of(key), &[])?))
    }

    /// The entries for a word, by its Strong's number, else its lemma;
    /// `here` the senses that cite its verse.
    pub fn entries_for(&self, word: &Word) -> Result<Vec<LexiconEntry>, Error> {
        self.entries_for_in(word, None)
    }

    /// [`Self::entries_for`] for a word whose Bible numbers verses by
    /// `versification` (a canon scheme: `eng`, `org`, `ulb`, …).
    pub fn entries_for_in(
        &self,
        word: &Word,
        versification: Option<&str>,
    ) -> Result<Vec<LexiconEntry>, Error> {
        let at = lexicon::places_of(word, versification);
        for key in lexicon::keys_for(word) {
            let found = self.lookup(&key, &at)?;
            if !found.is_empty() {
                return Ok(lexicon::finish(found));
            }
        }
        Ok(Vec::new())
    }

    /// The verses that use a sense, in canon order.
    pub fn sense_refs(&self, sense: u64) -> Result<Vec<VerseRef>, Error> {
        let rows = self.db.rows(
            "SELECT r.place FROM senses AS s JOIN sense_refs AS r ON r.key = s.key
             WHERE s.resource = ?1 AND s.sense = ?2",
            &[self.id.as_str().into(), (sense as i64).into()],
        )?;
        Ok(lexicon::in_order(
            rows.iter()
                .filter_map(|r| lexicon::from_place(r[0].int()?))
                .collect(),
        ))
    }

    fn lookup(&self, key: &Key, at: &[VerseRef]) -> Result<Vec<LexiconEntry>, Error> {
        let (column, value) = match key {
            Key::Strong(strong) => ("strong", strong.as_str()),
            Key::Lemma(lemma) => ("lemma", lemma.as_str()),
        };
        let found = self.db.rows(
            &format!(
                "SELECT DISTINCT l.article, a.title FROM lexemes AS l
                 JOIN articles AS a ON a.resource = l.resource AND a.key = l.article
                 WHERE l.resource = ?1 AND l.{column} = ?2"
            ),
            &[self.id.as_str().into(), value.into()],
        )?;
        let mut out = Vec::new();
        for row in found {
            let (Some(article), Some(title)) = (row[0].text(), row[1].text()) else {
                continue;
            };
            let (keys, senses): (Vec<i64>, Vec<Sense>) = self.senses(article)?.into_iter().unzip();
            let mut here = Vec::new();
            if !at.is_empty() && !keys.is_empty() {
                let keys_list: Vec<String> = keys.iter().map(i64::to_string).collect();
                let places: Vec<String> =
                    at.iter().map(|v| lexicon::place(*v).to_string()).collect();
                let cited: Vec<i64> = self
                    .db
                    .rows(
                        &format!(
                            "SELECT DISTINCT key FROM sense_refs
                             WHERE key IN ({}) AND place IN ({})",
                            keys_list.join(", "),
                            places.join(", ")
                        ),
                        &[],
                    )?
                    .iter()
                    .filter_map(|r| r[0].int())
                    .collect();
                here = keys
                    .iter()
                    .zip(&senses)
                    .filter(|(key, _)| cited.contains(key))
                    .map(|(_, sense)| sense.id)
                    .collect();
            }
            out.push(LexiconEntry {
                article: article.to_owned(),
                title: title.to_owned(),
                senses,
                here,
            });
        }
        Ok(out)
    }

    /// An article's senses in order, each with its key in `sense_refs`.
    fn senses(&self, article: &str) -> Result<Vec<(i64, Sense)>, Error> {
        let rows = self.db.rows(
            "SELECT sense, code, part_of_speech, glosses, definition, domains, key FROM senses
             WHERE resource = ?1 AND article = ?2 ORDER BY seq",
            &[self.id.as_str().into(), article.into()],
        )?;
        let mut out = Vec::new();
        for row in rows {
            let (Some(id), Some(key)) = (row[0].int(), row[6].int()) else {
                continue;
            };
            let text = |at: usize| row[at].text().map(str::to_owned);
            out.push((
                key,
                Sense {
                    id: id as u64,
                    article: article.to_owned(),
                    code: text(1),
                    part_of_speech: text(2),
                    glosses: lexicon::strings(row[3].text().unwrap_or_default()),
                    definition: text(4),
                    domains: lexicon::strings(row[5].text().unwrap_or_default()),
                    refs: Vec::new(),
                },
            ));
        }
        Ok(out)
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
