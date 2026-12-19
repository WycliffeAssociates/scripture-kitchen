//! An older library rebuilt on open from what it stores: everything derived
//! (toc, items, the indexes, the chunks) is made again by today's install.
//!
//! ```text
//! schema 1   books.usfm, files                          → each Bible reinstalled
//! schema 2   + notes.usfm, items.fields, articles.usfm,   → each notes resource reinstalled
//!              article_refs                                 from its checked books and articles
//! ```

use mise::books::BookKey;

use super::{SCHEMA, Staged, notes, small};
use crate::notes::{Article, Book, Parts};
use crate::sql::{Driver, Value};
use crate::{Container, Error};

fn text(value: &Value) -> Option<String> {
    value.text().map(str::to_owned)
}

fn blob(value: Value) -> Vec<u8> {
    value.into_blob().unwrap_or_default()
}

fn key(value: &Value) -> Option<BookKey> {
    value
        .text()
        .and_then(|code| mise::books::upper3(code.as_bytes()))
        .map(BookKey::new)
}

pub(super) fn rebuild(db: &dyn Driver, found: i64) -> Result<(), Error> {
    let resources: Vec<Vec<Value>> = db.rows(
        "SELECT id, sha256, title, language, direction, copyright FROM resources ORDER BY id",
        &[],
    )?;
    let mut bibles = Vec::new();
    let mut notes_parts = Vec::new();
    for row in &resources {
        let id = text(&row[0]).unwrap_or_default();
        let sha = text(&row[1]).unwrap_or_default();
        let mut files = Vec::new();
        for table in ["books", "files"] {
            let column = if table == "books" { "usfm" } else { "bytes" };
            for file in db.rows(
                &format!("SELECT path, {column} FROM {table} WHERE resource = ?1"),
                &[id.as_str().into()],
            )? {
                let mut file = file.into_iter();
                let path = file.next().as_ref().and_then(text);
                files.extend(path.zip(file.next().map(blob)));
            }
        }
        if files.iter().any(|(path, _)| crate::read::is_usfm(path)) {
            bibles.push((
                id.clone(),
                sha.clone(),
                Staged::read(&Container::new(files))?,
            ));
        }
        if found >= 2 {
            let parts = parts(db, &id, row)?;
            if !parts.books.is_empty() || !parts.articles.is_empty() {
                notes_parts.push((id, sha, parts));
            }
        }
    }
    drop_all(db)?;
    db.script(SCHEMA)?;
    for (id, sha, staged) in &bibles {
        staged.write(db, id, sha)?;
    }
    for (id, sha, parts) in &notes_parts {
        notes::write(db, id, parts, sha)?;
    }
    Ok(())
}

/// A schema 2 resource's notes books, each item's fields, and its articles.
fn parts(db: &dyn Driver, id: &str, row: &[Value]) -> Result<Parts, Error> {
    let mut books = Vec::new();
    for book in db.rows(
        "SELECT book, usfm FROM notes WHERE resource = ?1 ORDER BY sort",
        &[id.into()],
    )? {
        let mut book = book.into_iter();
        let code = book.next().unwrap_or(Value::Null);
        let usfm = String::from_utf8(blob(book.next().unwrap_or(Value::Null)))
            .map_err(|_| Error::NotUtf8(code.text().unwrap_or_default().to_owned()))?;
        let fields: Vec<Option<String>> = db
            .rows(
                "SELECT fields FROM items WHERE resource = ?1 AND book = ?2 ORDER BY body_start",
                &[id.into(), code.clone()],
            )?
            .iter()
            .map(|row| text(&row[0]))
            .collect();
        let Some(code) = key(&code) else { continue };
        books.push(Book {
            book: code,
            usfm,
            fields: if fields.iter().all(Option::is_none) {
                Vec::new()
            } else {
                fields
            },
        });
    }
    let mut articles = Vec::new();
    for article in db.rows(
        "SELECT key, title, usfm, fields FROM articles WHERE resource = ?1 ORDER BY article",
        &[id.into()],
    )? {
        let key_value = text(&article[0]).unwrap_or_default();
        let mut found = Article {
            title: text(&article[1]).unwrap_or_default(),
            fields: text(&article[3]),
            usfm: String::from_utf8(blob(article[2].clone()))
                .map_err(|_| Error::NotUtf8(key_value.clone()))?,
            key: key_value,
            refs: Vec::new(),
            further: Vec::new(),
        };
        for r in db.rows(
            "SELECT kind, book, chapter, verse, to_chapter, to_verse FROM article_refs
             WHERE resource = ?1 AND article = ?2 ORDER BY rowid",
            &[id.into(), found.key.as_str().into()],
        )? {
            let Some(book) = key(&r[1]) else { continue };
            let reference = crate::read::notes::reference(
                book,
                (small(&r[2]), small(&r[3])),
                (small(&r[4]), small(&r[5])),
            );
            match r[0].text() {
                Some("refs") => found.refs.push(reference),
                _ => found.further.push(reference),
            }
        }
        articles.push(found);
    }
    Ok(Parts {
        title: text(&row[2]),
        language: text(&row[3]),
        direction: text(&row[4]),
        copyright: text(&row[5]),
        books,
        articles,
        ..Parts::default()
    })
}

/// Views and triggers, then the FTS5 tables (their shadows go with them), then the rest, children first.
fn drop_all(db: &dyn Driver) -> Result<(), Error> {
    let named = |sql: &str| -> Result<Vec<String>, Error> {
        Ok(db
            .rows(sql, &[])?
            .iter()
            .filter_map(|row| text(&row[0]))
            .collect())
    };
    for view in named("SELECT name FROM sqlite_master WHERE type = 'view'")? {
        db.script(&format!("DROP VIEW IF EXISTS \"{view}\""))?;
    }
    for trigger in named("SELECT name FROM sqlite_master WHERE type = 'trigger'")? {
        db.script(&format!("DROP TRIGGER IF EXISTS \"{trigger}\""))?;
    }
    for table in named(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND sql LIKE 'CREATE VIRTUAL TABLE%'",
    )? {
        db.script(&format!("DROP TABLE IF EXISTS \"{table}\""))?;
    }
    db.script("PRAGMA defer_foreign_keys = ON")?;
    for table in named(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY rowid DESC",
    )? {
        db.script(&format!("DROP TABLE IF EXISTS \"{table}\""))?;
    }
    Ok(())
}
