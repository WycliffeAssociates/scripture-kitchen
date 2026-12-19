//! A prebuilt: one resource's rows as a schema 3 library with empty search
//! indexes, gzipped. Installing one copies rows instead of reading USFM.
//!
//! ```text
//! export(lib, "en_tn", "en_tn.sqlite.gz")   → en_tn's rows, VACUUMed, gzip -9
//! install_zip("en_tn", gz, sha)              → sha256 checked, gunzipped, schema checked, ATTACHed;
//!                                              rows copied (toc, item, article ids moved past the
//!                                              library's), search indexes filled from the chunks
//! install_zip("x", gz of schema 2, sha)      → Err(PrebuiltSchema { found: 2 }): install the zip instead
//! ```

use std::path::{Path, PathBuf};

use usfm_onion::Filter;

use super::store::{self, Part};
use super::{Driver, Installed, SCHEMA_VERSION};
use crate::sql::Value;
use crate::{Error, notes as body};

const SQLITE: &[u8] = b"SQLite format 3\0";

/// Each table a resource has rows in: its resource column and its own id, when
/// it has one. `sense_refs` has neither: its `key` is a sense's, shifted with it.
const TABLES: [(&str, &str, Option<&str>); 14] = [
    ("resources", "id", None),
    ("books", "resource", None),
    ("chunks", "resource", None),
    ("toc", "resource", Some("id")),
    ("files", "resource", None),
    ("notes", "resource", None),
    ("items", "resource", Some("item")),
    ("contents", "resource", None),
    ("word_links", "resource", None),
    ("articles", "resource", Some("article")),
    ("article_refs", "resource", None),
    ("lexemes", "resource", None),
    ("senses", "resource", Some("key")),
    ("sense_refs", "", None),
];

/// gzip's magic, or SQLite's header.
pub(super) fn is_prebuilt(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x1f, 0x8b]) || bytes.starts_with(SQLITE)
}

pub(super) fn export(db: &dyn Driver, id: &str, out: &Path) -> Result<(), Error> {
    if db
        .rows("SELECT 1 FROM resources WHERE id = ?1", &[id.into()])?
        .is_empty()
    {
        return Err(Error::NoResource(id.to_owned()));
    }
    let scratch = Scratch::new()?;
    drop(super::Library::open(open(&scratch.0)?)?);
    attach(db, &scratch.0)?;
    let copied = (|| {
        for (table, resource, _) in TABLES {
            let filter = if table == "sense_refs" {
                "key IN (SELECT key FROM main.senses WHERE resource = ?1)".to_owned()
            } else {
                format!("{resource} = ?1")
            };
            db.run(
                &format!("INSERT INTO prebuilt.{table} SELECT * FROM main.{table} WHERE {filter}"),
                &[id.into()],
            )?;
        }
        Ok(())
    })();
    db.script("DETACH DATABASE prebuilt")?;
    copied?;
    open(&scratch.0)?
        .execute_batch("PRAGMA auto_vacuum = NONE; VACUUM")
        .map_err(|e| Error::Sql(e.to_string()))?;
    let bytes = std::fs::read(&scratch.0).map_err(|e| Error::Io(e.to_string()))?;
    std::fs::write(out, gzip(&bytes)).map_err(|e| Error::Io(format!("{}: {e}", out.display())))
}

/// `bytes` is a checked prebuilt (gzipped or not); installs it as `id` in one transaction.
pub(super) fn install(
    library: &super::Library,
    id: &str,
    bytes: &[u8],
    sha256: &str,
    limits: crate::Limits,
) -> Result<Installed, Error> {
    let raw = if bytes.starts_with(SQLITE) {
        if bytes.len() > limits.total {
            return Err(Error::TooLarge("prebuilt database"));
        }
        bytes.to_vec()
    } else {
        gunzip(bytes, limits.total)?
    };
    if !raw.starts_with(SQLITE) {
        return Err(Error::Prebuilt("not a SQLite file".into()));
    }
    let scratch = Scratch::new()?;
    std::fs::write(&scratch.0, &raw).map_err(|e| Error::Io(e.to_string()))?;
    let db = library.db.as_ref();
    attach(db, &scratch.0)?;
    let done = (|| {
        let found = db
            .rows(
                "SELECT value FROM prebuilt.tiffin WHERE key = 'schema'",
                &[],
            )
            .ok()
            .and_then(|rows| rows.first().and_then(|row| row[0].text()?.parse().ok()))
            .unwrap_or(0);
        if found != SCHEMA_VERSION {
            return Err(Error::PrebuiltSchema { found });
        }
        let resources = db.rows("SELECT count(*) FROM prebuilt.resources", &[])?;
        if resources.first().and_then(|row| row[0].int()) != Some(1) {
            return Err(Error::Prebuilt(
                "a prebuilt holds exactly one resource".into(),
            ));
        }
        library.transaction(|db| copy(db, id, sha256))?;
        Ok(())
    })();
    db.script("DETACH DATABASE prebuilt")?;
    done?;
    let strings = |sql: &str| -> Result<Vec<String>, Error> {
        Ok(db
            .rows(sql, &[id.into()])?
            .iter()
            .filter_map(|row| row[0].text().map(str::to_owned))
            .collect())
    };
    Ok(Installed {
        books: strings("SELECT book FROM books WHERE resource = ?1 ORDER BY book")?
            .iter()
            .filter_map(|code| mise::books::upper3(code.as_bytes()))
            .map(reference::BookKey::new)
            .collect(),
        files: strings("SELECT path FROM files WHERE resource = ?1 ORDER BY path")?,
        skipped: Vec::new(),
    })
}

fn copy(db: &dyn Driver, id: &str, sha256: &str) -> Result<(), Error> {
    let params: [Value; 2] = [id.into(), sha256.into()];
    super::delete_resource(db, id)?;
    let mut hashless = false;
    let mut sense_shift = 0;
    for (table, resource, own) in TABLES {
        let columns: Vec<String> = db
            .rows(&format!("PRAGMA prebuilt.table_info({table})"), &[])?
            .iter()
            .filter_map(|row| row[1].text().map(str::to_owned))
            .collect();
        if columns.is_empty() {
            continue;
        }
        hashless |= table == "resources" && !columns.iter().any(|c| c == "notes_sha256");
        let shift = match own {
            Some(own) => db
                .rows(
                    &format!("SELECT coalesce(max({own}), 0) FROM main.{table}"),
                    &[],
                )?
                .first()
                .and_then(|row| row[0].int())
                .unwrap_or(0),
            None => 0,
        };
        if table == "senses" {
            sense_shift = shift;
        }
        let select: Vec<String> = columns
            .iter()
            .map(|column| match column.as_str() {
                c if c == resource => "?1".to_owned(),
                "sha256" if table == "resources" => "?2".to_owned(),
                "notes_sha256" if table == "resources" => {
                    "iif(notes_sha256 IS NULL, NULL, ?2)".to_owned()
                }
                c if Some(c) == own => format!("{c} + {shift}"),
                "key" if table == "sense_refs" => format!("key + {sense_shift}"),
                c => c.to_owned(),
            })
            .collect();
        db.run(
            &format!(
                "INSERT INTO main.{table} ({}) SELECT {} FROM prebuilt.{table}",
                columns.join(", "),
                select.join(", ")
            ),
            &params[..match table {
                "resources" => 2,
                "sense_refs" => 0,
                _ => 1,
            }],
        )?;
    }
    if hashless {
        db.run(
            "UPDATE resources SET notes_sha256 = ?2 WHERE id = ?1
               AND NOT EXISTS (SELECT 1 FROM books WHERE resource = ?1)
               AND EXISTS (SELECT 1 FROM notes WHERE resource = ?1
                           UNION ALL SELECT 1 FROM articles WHERE resource = ?1
                           UNION ALL SELECT 1 FROM word_links WHERE resource = ?1)",
            &params,
        )?;
    }
    index(db, id)
}

/// The search and word indexes for `id`, from what its chunks and articles hold.
pub(super) fn index(db: &dyn Driver, id: &str) -> Result<(), Error> {
    index_words(db, id)?;
    let text = |value: &Value| value.text().unwrap_or_default().to_owned();
    for row in db.rows("SELECT book FROM books WHERE resource = ?1", &[id.into()])? {
        let code = text(&row[0]);
        let usfm = book(db, id, Part::Bible, &code)?;
        let verses = db.rows(
            "SELECT id, span_start, span_end FROM toc WHERE resource = ?1 AND book = ?2 AND kind = 'verse'",
            &[id.into(), code.as_str().into()],
        )?;
        let spans: Vec<_> = verses
            .iter()
            .map(|row| super::offset(&row[1])..super::offset(&row[2]))
            .collect();
        for (row, words) in verses.iter().zip(super::verse_words(&usfm, &spans)) {
            db.run(
                "INSERT INTO verse_text (rowid, text) VALUES (?1, ?2)",
                &[row[0].clone(), Value::Text(words)],
            )?;
        }
    }
    let all = Filter::text();
    for row in db.rows("SELECT book FROM notes WHERE resource = ?1", &[id.into()])? {
        let code = text(&row[0]);
        let usfm = book(db, id, Part::Notes, &code)?;
        for item in db.rows(
            "SELECT item, heading, body_start, body_end FROM items WHERE resource = ?1 AND book = ?2",
            &[id.into(), code.as_str().into()],
        )? {
            let body = usfm
                .get(super::offset(&item[2]) as usize..super::offset(&item[3]) as usize)
                .unwrap_or_default();
            db.run(
                "INSERT INTO note_text (rowid, heading, text) VALUES (?1, ?2, ?3)",
                &[item[0].clone(), item[1].clone(), Value::Text(crate::text(body, &all))],
            )?;
        }
    }
    for mut row in db.rows(
        "SELECT article, title, body FROM articles WHERE resource = ?1",
        &[id.into()],
    )? {
        let deflated = core::mem::replace(&mut row[2], Value::Null)
            .into_blob()
            .unwrap_or_default();
        let usfm = String::from_utf8(store::inflate(&deflated)?)
            .map_err(|_| Error::NotUtf8(text(&row[1])))?;
        db.run(
            "INSERT INTO article_text (rowid, title, text) VALUES (?1, ?2, ?3)",
            &[
                row[0].clone(),
                row[1].clone(),
                Value::Text(body::text(&usfm)),
            ],
        )?;
    }
    Ok(())
}

fn book(db: &dyn Driver, id: &str, part: Part, code: &str) -> Result<String, Error> {
    let mut out = Vec::new();
    for mut row in db.rows(
        "SELECT data FROM chunks WHERE resource = ?1 AND part = ?2 AND book = ?3 ORDER BY chunk",
        &[id.into(), part.name().into(), code.into()],
    )? {
        let data = core::mem::replace(&mut row[0], Value::Null)
            .into_blob()
            .unwrap_or_default();
        out.extend(store::inflate(&data)?);
    }
    String::from_utf8(out).map_err(|_| Error::NotUtf8(code.to_owned()))
}

fn attach(db: &dyn Driver, path: &Path) -> Result<(), Error> {
    db.run(
        "ATTACH DATABASE ?1 AS prebuilt",
        &[path.to_string_lossy().as_ref().into()],
    )
}

fn open(path: &Path) -> Result<rusqlite::Connection, Error> {
    rusqlite::Connection::open(path).map_err(|e| Error::Sql(e.to_string()))
}

/// A file in the temp folder, gone when this is.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Scratch, Error> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        let path = std::env::temp_dir().join(format!(
            "tiffin-prebuilt-{}-{nanos}-{}.sqlite",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_file(&path);
        Ok(Scratch(path))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 2, 0xff];
    out.extend(miniz_oxide::deflate::compress_to_vec(bytes, 9));
    out.extend(crc32(bytes).to_le_bytes());
    out.extend((bytes.len() as u32).to_le_bytes());
    out
}

fn gunzip(bytes: &[u8], total: usize) -> Result<Vec<u8>, Error> {
    let bad = |what: &str| Error::Prebuilt(format!("gzip: {what}"));
    if bytes.len() < 18 || bytes[..3] != [0x1f, 0x8b, 8] {
        return Err(bad("not gzip"));
    }
    let flags = bytes[3];
    let end = bytes.len() - 8;
    let header = || bad("header");
    let mut at = 10;
    if flags & 4 != 0 {
        let extra = bytes.get(at..at + 2).ok_or_else(header)?;
        at += 2 + usize::from(u16::from_le_bytes([extra[0], extra[1]]));
    }
    for flag in [8, 16] {
        if flags & flag != 0 {
            at += bytes
                .get(at..end)
                .and_then(|field| field.iter().position(|b| *b == 0))
                .ok_or_else(header)?
                + 1;
        }
    }
    if flags & 2 != 0 {
        at += 2;
    }
    if at > end {
        return Err(header());
    }
    let trailer =
        |from: usize| u32::from_le_bytes(bytes[from..from + 4].try_into().unwrap_or([0; 4]));
    let size = trailer(end + 4) as usize;
    if size > total {
        return Err(Error::TooLarge("prebuilt database"));
    }
    let out =
        miniz_oxide::inflate::decompress_to_vec_with_limit(&bytes[at..end], size).map_err(|e| {
            if e.status == miniz_oxide::inflate::TINFLStatus::HasMoreOutput {
                Error::TooLarge("gzip exceeds declared size")
            } else {
                bad("deflate")
            }
        })?;
    if trailer(end) != crc32(&out) || trailer(end + 4) != out.len() as u32 {
        return Err(bad("checksum"));
    }
    Ok(out)
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & (!(crc & 1)).wrapping_add(1));
        }
    }
    !crc
}

/// word_text for `id`'s Bible: each verse's words parsed from its stored book.
pub(super) fn index_words(db: &dyn Driver, id: &str) -> Result<(), Error> {
    for row in db.rows("SELECT book FROM books WHERE resource = ?1", &[id.into()])? {
        let code = row[0].text().unwrap_or_default().to_owned();
        let Some(key) = mise::books::upper3(code.as_bytes()).map(reference::BookKey::new) else {
            continue;
        };
        let usfm = book(db, id, Part::Bible, &code)?;
        let verses = db.rows(
            "SELECT id, opening, span_end, chapter, verse FROM toc
             WHERE resource = ?1 AND book = ?2 AND kind IN ('title', 'verse')",
            &[id.into(), code.as_str().into()],
        )?;
        let tiles: Vec<_> = verses
            .iter()
            .map(|row| {
                (
                    super::offset(&row[1])..super::offset(&row[2]),
                    key,
                    super::small(&row[3]),
                    super::small(&row[4]),
                )
            })
            .collect();
        let tokens = usfm_onion::lex(&usfm);
        for (row, words) in verses
            .iter()
            .zip(crate::read::words::tiles(&usfm, &tokens, &tiles))
        {
            if let Some(words) = crate::read::words::index_text(&words) {
                db.run(
                    "INSERT INTO word_text (rowid, words) VALUES (?1, ?2)",
                    &[row[0].clone(), Value::Text(words)],
                )?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn install_respects_custom_input_and_database_limits() {
        let lib = crate::Library::open(rusqlite::Connection::open_in_memory().unwrap()).unwrap();
        for bytes in [SQLITE.to_vec(), gzip(SQLITE)] {
            for limits in [
                crate::Limits {
                    input: bytes.len() - 1,
                    ..Default::default()
                },
                crate::Limits {
                    total: SQLITE.len() - 1,
                    ..Default::default()
                },
            ] {
                assert!(matches!(
                    lib.install_zip_within("x", &bytes, &crate::sha256(&bytes), limits),
                    Err(Error::TooLarge(_))
                ));
            }
        }
    }

    #[test]
    fn oversized_gzip_claim_is_refused_before_inflation() {
        let mut data = gzip(b"tiny");
        let size = data.len() - 4;
        data[size..].copy_from_slice(&(513u32 << 20).to_le_bytes());
        assert!(matches!(
            gunzip(&data, crate::Limits::default().total),
            Err(Error::TooLarge(_))
        ));
        data[size..].copy_from_slice(&1u32.to_le_bytes());
        assert!(matches!(
            gunzip(&data, crate::Limits::default().total),
            Err(Error::TooLarge(_))
        ));
    }
}
