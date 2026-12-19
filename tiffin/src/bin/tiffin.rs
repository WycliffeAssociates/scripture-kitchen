//! ```text
//! tiffin install lib.sqlite eng-asv_usfm.zip --id en_asv
//! tiffin passage lib.sqlite en_asv "MAT 4:1-11; MRK 1:12-13; LUK 4:1-13" --html
//! tiffin search lib.sqlite en_asv Melchizedek
//! tiffin list lib.sqlite
//! tiffin book lib.sqlite en_asv JUD
//! tiffin sql lib.sqlite "SELECT book, chapter, verse, tiffin_text(usfm, 'structure') FROM tiffin_verses WHERE book = 'PSA' AND chapter = 110"
//! tiffin notes lib.sqlite tyndale "GEN 1:5" --markdown
//! tiffin notes lib.sqlite tyndale --contents
//! tiffin notes lib.sqlite tyndale --search Melchizedek
//! tiffin article lib.sqlite tyndale AdamAndEve --markdown
//! tiffin article lib.sqlite tyndale --at "GEN 12"
//! tiffin export lib.sqlite en_tn en_tn.sqlite.gz
//! ```

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use reference::{Address, BookKey, Point, Reference};
use tiffin::notes::{self, Scope};
use tiffin::{Action, Container, Filter, Found, Library, Note, Preset, RefKind, Show, Value};
use usage_rs::{Cli, Subcommands};

const EXAMPLES: &str = "Examples:
  tiffin install lib.sqlite eng-asv_usfm.zip --id en_asv
  tiffin passage lib.sqlite en_asv \"MAT 4:1-11; MRK 1:12-13; LUK 4:1-13\" --html
  tiffin words lib.sqlite en_ult \"JHN 3:16\"
  tiffin passage lib.sqlite en_asv John 3:16-18 --verses
  tiffin passage lib.sqlite en_asv \"PSA 23\" --text
  tiffin search lib.sqlite en_asv born-again
  tiffin list lib.sqlite
  tiffin book lib.sqlite en_asv JUD
  tiffin sql lib.sqlite \"SELECT * FROM readme\"
  tiffin sql lib.sqlite \"SELECT book, chapter, verse FROM v2_verse_search WHERE search MATCH 'Melchizedek'\"
  tiffin notes lib.sqlite tyndale \"GEN 1:5\" --markdown
  tiffin article lib.sqlite tyndale --at \"GEN 12\"";

/// Bibles, notes and articles in an app's SQLite library: install Bibles, read
/// passages, notes and articles, search, query the views. Notes install with tiffin-prep.
#[derive(Cli)]
#[usage(bin = "tiffin", version, after_help = EXAMPLES)]
struct Args {
    #[usage(subcommand)]
    command: Command,
}

#[derive(Subcommands)]
enum Command {
    /// Install a folder, zip, chapter pack or SQLite prebuilt.
    #[usage(
        after_long_help = "Without --sha, hash the whole file or the folder’s sorted files (path, NUL, length, bytes).\n\nExample:\n  tiffin install lib.sqlite examples.bsb --id en_bsb"
    )]
    Install {
        /// The library file; created if missing.
        library: PathBuf,
        /// A folder, zip, .pack or .sqlite.gz file.
        path: PathBuf,
        /// The resource id readers ask for: en_asv.
        #[usage(long)]
        id: String,
        /// The sha256 the listing gave, in hex; the install stops if it differs.
        #[usage(long)]
        sha: Option<String>,
    },
    /// Print the passages a reference list names, one piece per reference
    /// (USFM unless another format is asked for).
    #[usage(
        after_long_help = "References: MAT 4:1-11; MRK 1:12-13, or as a person writes them: John 3:16, Jn 3.16.\nWhat this Bible lacks is reported on stderr, and the exit is 1.\n\nExample:\n  tiffin passage lib.sqlite en_asv \"MAT 4:1-11; LUK 4:1-13\" --html --no-notes"
    )]
    Passage {
        library: PathBuf,
        /// The resource id.
        id: String,
        /// MAT 4:1-11; LUK 4:1-13, or John 3:16
        references: Vec<String>,
        /// The standalone USFM fragment (the default).
        #[usage(long)]
        usfm: bool,
        /// Text through a preset: reader (the default: no notes, headings or verse numbers),
        /// all (every word) or structure (the \\c \\p \\v skeleton).
        #[usage(
            long,
            require_equals,
            default_missing = "reader",
            choices("reader", "all", "structure")
        )]
        text: Option<String>,
        /// One line per verse: JHN 3:16, a tab, its text (reader, or --text's preset).
        #[usage(long)]
        verses: bool,
        /// An HTML fragment.
        #[usage(long)]
        html: bool,
        /// onion's blocks, as JSON.
        #[usage(long)]
        blocks: bool,
        /// USJ.
        #[usage(long)]
        usj: bool,
        /// Hide verse numbers.
        #[usage(long)]
        no_verses: bool,
        /// Hide footnotes.
        #[usage(long)]
        no_notes: bool,
        /// Hide headings.
        #[usage(long)]
        no_headings: bool,
        /// Footnotes back in on top of --text=reader.
        #[usage(long, conflicts = "--no-notes")]
        notes: bool,
        /// Headings back in on top of --text=reader.
        #[usage(long, conflicts = "--no-headings")]
        headings: bool,
    },
    /// Show each aligned span with its original word, UBS glosses and tW links.
    #[usage(
        after_long_help = "Uses en_twl, en_tw and either ugnt + ubs_gnt or uhb + ubs_hb. An asterisk marks fallback glosses, ~ an approximate link, ? a missing article."
    )]
    Words {
        library: PathBuf,
        id: String,
        references: String,
        /// Print an array of spans with zero-based word offsets.
        #[usage(long)]
        json: bool,
    },
    /// Print the verses a search finds, best first, each with the words around its hit.
    #[usage(
        after_long_help = "The words are plain words, all of them found: born-again, can't. --fts takes FTS5's own syntax: \"a phrase\", prefix*, AND OR NOT.\nOn a notes resource, searches the notes.\n\nExample:\n  tiffin search lib.sqlite en_asv order of Melchizedek --limit 5"
    )]
    Search {
        library: PathBuf,
        /// The resource id.
        id: String,
        query: Vec<String>,
        /// How many verses; 20 if not given.
        #[usage(long)]
        limit: Option<String>,
        /// The query is FTS5 syntax, passed as is.
        #[usage(long)]
        fts: bool,
    },
    /// Print the notes touching each reference, the resource's contents, or a search's best notes.
    #[usage(
        after_long_help = "Each note prints as a header line (place, id, quote, heading, fields) and its body; a search prints the words around each hit unless a format is asked for.\n\nExamples:\n  tiffin notes lib.sqlite tyndale \"GEN 1:5\" --markdown\n  tiffin notes lib.sqlite en_tn --contents\n  tiffin notes lib.sqlite en_tn --search \"Melchizedek\" --text"
    )]
    Notes {
        library: PathBuf,
        /// The resource id.
        id: String,
        /// GEN 1:5; GEN 0 is the book intro, GEN 1 the chapter's notes.
        references: Vec<String>,
        /// Every book, chapter intro, title and verse that has notes, with how many.
        #[usage(long)]
        contents: bool,
        /// Plain words over headings and bodies, best first.
        #[usage(long)]
        search: Option<String>,
        /// The query is FTS5 syntax, passed as is.
        #[usage(long)]
        fts: bool,
        /// How many search hits; 20 if not given.
        #[usage(long)]
        limit: Option<String>,
        /// The body as markdown (the default).
        #[usage(long)]
        markdown: bool,
        /// The body as an HTML fragment.
        #[usage(long)]
        html: bool,
        /// The body's words through a preset: all (the default), reader or structure.
        #[usage(
            long,
            require_equals,
            default_missing = "all",
            choices("reader", "all", "structure")
        )]
        text: Option<String>,
        /// The body as stored.
        #[usage(long)]
        usfm: bool,
    },
    /// Print an article, the articles touching a passage, or every article's key and title.
    #[usage(
        after_long_help = "Examples:\n  tiffin article lib.sqlite tyndale AdamAndEve --markdown\n  tiffin article lib.sqlite tyndale --at \"GEN 12\"\n  tiffin article lib.sqlite tyndale"
    )]
    Article {
        library: PathBuf,
        /// The resource id.
        id: String,
        /// The article's key: AdamAndEve.
        key: Option<String>,
        /// The articles about these passages, then those that send a reader there.
        #[usage(long)]
        at: Option<String>,
        /// The body as markdown (the default).
        #[usage(long)]
        markdown: bool,
        /// The body as an HTML fragment.
        #[usage(long)]
        html: bool,
        /// The body's words through a preset: all (the default), reader or structure.
        #[usage(
            long,
            require_equals,
            default_missing = "all",
            choices("reader", "all", "structure")
        )]
        text: Option<String>,
        /// The body as stored.
        #[usage(long)]
        usfm: bool,
    },
    /// Write one resource as a chapter pack (.pack) or a gzipped SQLite library,
    /// without search entries. `tiffin install` takes it like a zip.
    #[usage(
        after_long_help = "Example:\n  tiffin export lib.sqlite en_tn en_tn.pack\n  tiffin install other.sqlite en_tn.pack --id en_tn"
    )]
    Export {
        library: PathBuf,
        /// The resource id.
        id: String,
        /// Output path (.pack or .sqlite.gz).
        out: PathBuf,
    },
    /// List the installed resources: id, kind, title, language, books.
    List { library: PathBuf },
    /// Print one book of a Bible as its USFM.
    #[usage(after_long_help = "Example:\n  tiffin book lib.sqlite en_asv JUD")]
    Book {
        library: PathBuf,
        /// The resource id.
        id: String,
        /// JUD, or Jude.
        book: Vec<String>,
    },
    /// Run one statement that reads, tab-separated with a header row.
    #[usage(
        after_long_help = "Plain views, readable by any SQLite: v1_resources, v1_books, v1_files, v1_contents, v1_article_refs, v2_verses, v2_verse_search, v2_notes, v2_note_search, v2_articles, v2_article_search.\nBodies, through the tiffin_ functions registered here: tiffin_books, tiffin_verses, tiffin_notes, tiffin_articles.\nFunctions: tiffin_inflate, tiffin_slice, tiffin_text (a preset: 'all' the default, 'reader', 'structure'), tiffin_markdown, tiffin_html, tiffin_snippet.\n\nExamples:\n  tiffin sql lib.sqlite \"SELECT * FROM readme\"\n  tiffin sql lib.sqlite \"SELECT book, chapter, verse FROM v2_verse_search WHERE search MATCH 'Melchizedek' ORDER BY rank\"\n  tiffin sql lib.sqlite \"SELECT usfm FROM tiffin_verses WHERE resource = 'en_asv' AND book = 'PSA' AND chapter = 110 AND verse = 4\""
    )]
    Sql {
        library: PathBuf,
        /// A SELECT; a statement that writes is refused.
        select: Vec<String>,
        /// An array of row objects, nulls as null.
        #[usage(long)]
        json: bool,
    },
}

fn main() -> ExitCode {
    match run(Args::parse().command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            if !error.is_empty() {
                eprintln!("tiffin: {error}");
            }
            ExitCode::FAILURE
        }
    }
}

fn open(path: &Path, create: bool) -> Result<Library, String> {
    use rusqlite::OpenFlags;
    let mut flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    if create {
        flags |= OpenFlags::SQLITE_OPEN_CREATE;
    }
    let conn = rusqlite::Connection::open_with_flags(path, flags)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Library::open(conn).map_err(|e| e.to_string())
}

fn run(command: Command) -> Result<(), String> {
    match command {
        Command::Install {
            library,
            path,
            id,
            sha,
        } => {
            let library = open(&library, true)?;
            let (installed, sha) = if path.is_dir() {
                let container = Container::read(&path).map_err(|e| e.to_string())?;
                let found = container.sha256();
                if let Some(sha) = sha.filter(|sha| !sha.eq_ignore_ascii_case(&found)) {
                    return Err(tiffin::Error::Sha256 {
                        expected: sha,
                        found,
                    }
                    .to_string());
                }
                (library.install(&id, &container, &found), found)
            } else {
                let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                let sha = sha.unwrap_or_else(|| tiffin::sha256(&bytes));
                (
                    library.install_zip(&id, &bytes, &sha),
                    sha.to_ascii_lowercase(),
                )
            };
            let installed = installed.map_err(|e| e.to_string())?;
            println!(
                "{id}: {} books, {} files, sha256 {sha}",
                installed.books.len(),
                installed.files.len()
            );
            for skipped in installed.skipped {
                eprintln!("skipped {skipped}: no book code in its \\id");
            }
        }
        Command::Words {
            library,
            id,
            references,
            json,
        } => {
            let lib = open(&library, false)?;
            let rows = study(&lib, &id, &references).map_err(|e| e.to_string())?;
            print_words(&rows, json);
        }
        Command::Passage {
            library,
            id,
            references,
            usfm,
            text,
            verses,
            html,
            blocks,
            usj,
            no_verses,
            no_notes,
            no_headings,
            notes,
            headings,
        } => {
            let (references, text) = preset_word(references, text);
            let switch = |on: bool, off: bool| match (on, off) {
                (true, _) => Some(true),
                (_, true) => Some(false),
                _ => None,
            };
            let picked = text.is_some();
            let text = text
                .or_else(|| verses.then(|| "reader".to_owned()))
                .map(|name| name.parse::<Preset>())
                .transpose()?
                .map(|preset| {
                    let mut filter =
                        preset.with(switch(notes, no_notes), switch(headings, no_headings));
                    if no_verses {
                        filter.markers.push(("v".into(), Action::Remove));
                    }
                    filter
                });
            if [usfm, picked || verses, html, blocks, usj]
                .iter()
                .filter(|on| **on)
                .count()
                > 1
            {
                return Err("pick one of --usfm, --text, --verses, --html, --blocks, --usj".into());
            }
            let library = open(&library, false)?;
            let bible = library.bible(&id).map_err(|e| e.to_string())?;
            let passage = bible
                .passage(&refs(&references.join(" "))?)
                .map_err(|e| e.to_string())?;
            let show = Show {
                verses: !no_verses,
                notes: !no_notes,
                headings: !no_headings,
                ..Show::default()
            };
            let mut lacks = Vec::new();
            for piece in &passage.pieces {
                lacks.extend(lacking(&library, &id, piece)?);
                if piece.usfm().is_empty() {
                    continue;
                }
                if let (true, Some(filter)) = (verses, &text) {
                    for (label, verse) in verse_refs(&library, &id, &piece.reference)? {
                        let usfm = bible.passage(&[verse]).map_err(|e| e.to_string())?;
                        let words = tiffin::text(usfm.pieces[0].usfm(), filter);
                        let words: Vec<&str> = words.split_whitespace().collect();
                        println!("{label}\t{}", words.join(" "));
                    }
                    continue;
                }
                let out = if let Some(filter) = &text {
                    tiffin::text(piece.usfm(), filter)
                } else if html {
                    piece.html(&show)
                } else if blocks {
                    serde_json::to_string_pretty(&piece.blocks(&show)).map_err(|e| e.to_string())?
                } else if usj {
                    piece.usj()
                } else {
                    piece.usfm().to_owned()
                };
                println!("{out}");
            }
            if !lacks.is_empty() {
                return Err(lacks.join("\ntiffin: "));
            }
        }
        Command::Search {
            library,
            id,
            query,
            limit,
            fts,
        } => {
            let limit = limit_of(limit)?;
            let query = fts_query(&query.join(" "), fts)?;
            let library = open(&library, false)?;
            let bible = match library.bible(&id) {
                Err(tiffin::Error::NoPart { part: "bible", .. }) => {
                    let notes = library.notes(&id).map_err(|e| e.to_string())?;
                    let found = notes.search(&query, limit).map_err(|e| e.to_string())?;
                    print_notes(&found, Some(&query), None);
                    return Ok(());
                }
                bible => bible.map_err(|e| e.to_string())?,
            };
            let found = bible.search(&query, limit).map_err(|e| e.to_string())?;
            if found.is_empty() {
                eprintln!("no matches");
            }
            for verse in found {
                let to = if verse.verse_end > verse.verse {
                    format!("-{}", verse.verse_end)
                } else {
                    String::new()
                };
                println!(
                    "{} {}:{}{to}\t{}",
                    verse.book,
                    verse.chapter,
                    verse.verse,
                    verse.snippet(&query)
                );
            }
        }
        Command::Notes {
            library,
            id,
            references,
            contents,
            search,
            fts,
            limit,
            markdown,
            html,
            text,
            usfm,
        } => {
            let (references, text) = preset_word(references, text);
            let picked = markdown || html || text.is_some() || usfm;
            let render = Render::pick(markdown, html, text, usfm)?;
            let limit = limit_of(limit)?;
            let library = open(&library, false)?;
            let notes = library.notes(&id).map_err(|e| e.to_string())?;
            if contents {
                for entry in notes.contents().map_err(|e| e.to_string())? {
                    let place = place(entry.book, entry.scope, entry.chapter, entry.verse, None);
                    println!("{place}\t{}", entry.notes);
                }
                return Ok(());
            }
            match (search, references.is_empty()) {
                (Some(query), true) => {
                    let query = fts_query(&query, fts)?;
                    let found = notes.search(&query, limit).map_err(|e| e.to_string())?;
                    print_notes(&found, Some(&query), picked.then_some(&render));
                }
                (None, false) => {
                    let mut found = Vec::new();
                    for r in refs(&references.join(" "))? {
                        found.extend(notes.at(&r).map_err(|e| e.to_string())?);
                    }
                    print_notes(&found, None, Some(&render));
                }
                _ => return Err("give references, --contents or --search".into()),
            }
        }
        Command::Article {
            library,
            id,
            key,
            at,
            markdown,
            html,
            text,
            usfm,
        } => {
            let render = Render::pick(markdown, html, text, usfm)?;
            let library = open(&library, false)?;
            let notes = library.notes(&id).map_err(|e| e.to_string())?;
            match (key, at) {
                (Some(key), None) => {
                    let article = notes
                        .article(&key)
                        .map_err(|e| e.to_string())?
                        .ok_or_else(|| format!("{id} has no article {key}"))?;
                    println!(
                        "# {}\nrefs: {}\nfurther: {}\n\n{}",
                        article.title,
                        reference::format(&article.refs),
                        reference::format(&article.further),
                        render.body(&article.usfm)
                    );
                }
                (None, Some(at)) => {
                    for listing in notes.articles_at_str(&at).map_err(|e| e.to_string())? {
                        let kind = match listing.kind {
                            RefKind::Refs => "refs",
                            RefKind::Further => "further",
                        };
                        println!("{}\t{}\t{kind}", listing.key, listing.title);
                    }
                }
                (None, None) => {
                    for (key, title) in notes.articles().map_err(|e| e.to_string())? {
                        println!("{key}\t{title}");
                    }
                }
                (Some(_), Some(_)) => return Err("give a key or --at, not both".into()),
            }
        }
        Command::Export { library, id, out } => {
            let library = open(&library, false)?;
            library.export(&id, &out).map_err(|e| e.to_string())?;
            let size = std::fs::metadata(&out).map_err(|e| e.to_string())?.len();
            println!(
                "{id} → {}: {size} bytes, sha256 {}",
                out.display(),
                tiffin::sha256(&std::fs::read(&out).map_err(|e| e.to_string())?)
            );
        }
        Command::Sql {
            library,
            select,
            json,
        } => {
            let (columns, rows) = open(&library, false)?
                .select(&select.join(" "))
                .map_err(|e| e.to_string())?;
            if json {
                let rows: Vec<String> = rows
                    .into_iter()
                    .map(|row| {
                        let cells: Vec<String> = columns
                            .iter()
                            .zip(row.into_iter().map(json_value))
                            .map(|(column, value)| {
                                format!("{}: {value}", serde_json::json!(column))
                            })
                            .collect();
                        format!("  {{{}}}", cells.join(", "))
                    })
                    .collect();
                println!("[\n{}\n]", rows.join(",\n"));
                return Ok(());
            }
            println!("{}", columns.join("\t"));
            for row in rows {
                let cells: Vec<String> = row
                    .into_iter()
                    .map(|value| match value {
                        Value::Null => "NULL".into(),
                        Value::Int(n) => n.to_string(),
                        Value::Real(x) => x.to_string(),
                        Value::Text(text) => text.replace('\n', "\\n"),
                        Value::Blob(bytes) => format!("<{} bytes>", bytes.len()),
                    })
                    .collect();
                println!("{}", cells.join("\t"));
            }
        }
        Command::List { library } => {
            let (_, rows) = open(&library, false)?
                .select(
                    "SELECT r.id, r.kind, r.title, r.language,
                        CASE r.kind WHEN 'bible' THEN (SELECT count(*) FROM books AS b WHERE b.resource = r.id)
                        ELSE (SELECT count(*) FROM notes AS n WHERE n.resource = r.id) END
                     FROM v1_resources AS r ORDER BY r.id",
                )
                .map_err(|e| e.to_string())?;
            println!("id\tkind\ttitle\tlanguage\tbooks");
            for row in rows {
                let cells: Vec<String> = row
                    .into_iter()
                    .map(|value| match value {
                        Value::Int(n) => n.to_string(),
                        Value::Text(text) => text,
                        _ => String::new(),
                    })
                    .collect();
                println!("{}", cells.join("\t"));
            }
        }
        Command::Book { library, id, book } => {
            let named = book.join(" ");
            let key = match refs(&named)?.as_slice() {
                [
                    Reference {
                        book,
                        address: Address::Book,
                    },
                ] => *book,
                _ => return Err(format!("can't read book '{named}'")),
            };
            let library = open(&library, false)?;
            let usfm = library
                .bible(&id)
                .and_then(|bible| bible.book_usfm(key))
                .map_err(|e| e.to_string())?
                .ok_or_else(|| format!("{id} has no {key}"))?;
            print!("{usfm}");
            if !usfm.ends_with('\n') {
                println!();
            }
        }
    }
    Ok(())
}

/// `--text reader` as well as `--text=reader`: the flag takes its value only
/// with `=`, so a preset's name lands among the positionals.
fn preset_word(words: Vec<String>, text: Option<String>) -> (Vec<String>, Option<String>) {
    let Some(mut text) = text else {
        return (words, None);
    };
    let mut rest = Vec::new();
    for word in words {
        if ["reader", "all", "structure"].contains(&word.as_str()) {
            text = word;
        } else {
            rest.push(word);
        }
    }
    (rest, Some(text))
}

/// The machine spelling first, then what a person writes: John 3:16, Jn 3.16.
fn refs(text: &str) -> Result<Vec<Reference>, String> {
    if text.trim().is_empty() {
        return Err("give a reference".into());
    }
    reference::parse(text)
        .or_else(|_| {
            let catalogue = reference::Catalogue::english();
            reference::cite(text, &catalogue, reference::Grammar::Navigation, &[]).map(|c| c.refs)
        })
        .map_err(|_| format!("can't read reference '{text}'"))
}

fn limit_of(limit: Option<String>) -> Result<u32, String> {
    limit.map_or(Ok(20), |text| {
        text.parse()
            .map_err(|_| format!("--limit wants a number, not '{text}'"))
    })
}

fn fts_query(text: &str, fts: bool) -> Result<String, String> {
    let query = if fts {
        text.trim().to_owned()
    } else {
        tiffin::plain_query(text)
    };
    if query.is_empty() {
        return Err("nothing to search for".into());
    }
    Ok(query)
}

fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// Each verse of the chapter, its last verse number.
fn chapter_ends(library: &Library, id: &str, book: BookKey) -> Result<Vec<(u16, u16)>, String> {
    let (_, rows) = library
        .select(&format!(
            "SELECT chapter, max(max(verse, verse_end)) FROM v2_verses
             WHERE resource = {} AND book = {} GROUP BY chapter ORDER BY chapter",
            quoted(id),
            quoted(&book.to_string())
        ))
        .map_err(|e| e.to_string())?;
    Ok(rows
        .iter()
        .map(|row| (small(&row[0]), small(&row[1])))
        .collect())
}

fn small(value: &Value) -> u16 {
    match value {
        Value::Int(n) => u16::try_from(*n).unwrap_or(0),
        _ => 0,
    }
}

/// What the Bible lacks of a piece, as sentences: `en_asv has no verse JHN 3:37 (JHN 3 ends at 36)`.
fn lacking(library: &Library, id: &str, piece: &tiffin::Piece) -> Result<Vec<String>, String> {
    let book = piece.reference.book;
    let missing = match &piece.found {
        Found::Whole => return Ok(Vec::new()),
        Found::NoBook { book } => return Ok(vec![format!("{id} has no {book}")]),
        Found::NoChapter { chapter } => vec![Address::Chapters {
            from: *chapter,
            to: *chapter,
        }],
        Found::Partial { missing } => missing.clone(),
    };
    let ends = chapter_ends(library, id, book)?;
    let chapters = ends.last().map_or(0, |(chapter, _)| *chapter);
    Ok(missing
        .into_iter()
        .map(|address| {
            let named = reference::format(&[Reference { book, address }]);
            match address {
                Address::Verses { from, to } => {
                    let what = if from == to { "verse" } else { "verses" };
                    match ends.iter().find(|(chapter, _)| *chapter == from.chapter) {
                        Some((chapter, last)) => {
                            format!("{id} has no {what} {named} ({book} {chapter} ends at {last})")
                        }
                        None => {
                            format!("{id} has no {what} {named} ({book} has {chapters} chapters)")
                        }
                    }
                }
                _ => format!("{id} has no {named} ({book} has {chapters} chapters)"),
            }
        })
        .collect())
}

/// Each verse the reference covers, labelled `JHN 3:16` or `JHN 3:16-17` for a bridge.
fn verse_refs(
    library: &Library,
    id: &str,
    reference: &Reference,
) -> Result<Vec<(String, Reference)>, String> {
    let book = reference.book;
    let (_, rows) = library
        .select(&format!(
            "SELECT chapter, verse, verse_end FROM v2_verses
             WHERE resource = {} AND book = {} ORDER BY chapter, verse",
            quoted(id),
            quoted(&book.to_string())
        ))
        .map_err(|e| e.to_string())?;
    let within = |chapter: u16, verse: u16, end: u16| match reference.address {
        Address::Book => true,
        Address::Intro => false,
        Address::Chapters { from, to } => (from..=to).contains(&chapter),
        Address::Verses { from, to } => {
            (chapter, end) >= (from.chapter, from.verse)
                && (chapter, verse) <= (to.chapter, to.verse)
        }
    };
    Ok(rows
        .iter()
        .map(|row| (small(&row[0]), small(&row[1]), small(&row[2])))
        .filter(|(chapter, verse, end)| within(*chapter, *verse, (*end).max(*verse)))
        .map(|(chapter, verse, end)| {
            let label = if end > verse {
                format!("{book} {chapter}:{verse}-{end}")
            } else {
                format!("{book} {chapter}:{verse}")
            };
            let address = Address::Verses {
                from: Point::verse(chapter, verse),
                to: Point::verse(chapter, end.max(verse)),
            };
            (label, Reference { book, address })
        })
        .collect())
}

fn json_value(value: Value) -> serde_json::Value {
    match value {
        Value::Null => serde_json::Value::Null,
        Value::Int(n) => n.into(),
        Value::Real(x) => x.into(),
        Value::Text(text) => text.into(),
        Value::Blob(bytes) => bytes
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
            .into(),
    }
}

/// `## JHN 1:1  b8tx  “ὁ λόγος” occurrence 2  {"Status":"draft"}`, then the body:
/// the words around a search's hit unless a format was asked for.
fn print_notes(found: &[Note], search: Option<&str>, render: Option<&Render>) {
    if found.is_empty() && search.is_some() {
        eprintln!("no matches");
    }
    for note in found {
        let mut head = format!(
            "## {}",
            place(note.book, note.scope, note.chapter, note.verse, note.to)
        );
        if let Some(id) = &note.id {
            head.push_str(&format!("  {id}"));
        }
        if let Some(quote) = &note.quote {
            head.push_str(&format!("  “{quote}”"));
            if let Some(n) = note.occurrence.as_deref().filter(|n| *n != "1") {
                head.push_str(&format!(" occurrence {n}"));
            }
        }
        for value in [&note.heading, &note.fields].into_iter().flatten() {
            head.push_str(&format!("  {value}"));
        }
        let body = match (search, render) {
            (_, Some(render)) => render.body(&note.usfm),
            (Some(query), None) => note.snippet(query),
            (None, None) => Render::Markdown.body(&note.usfm),
        };
        println!("{head}\n{body}\n");
    }
}

/// `GEN intro`, `GEN 1 intro`, `PSA 3 title`, `GEN 1:3-5`, `GEN 1:1-2:3`.
fn place(
    book: reference::BookKey,
    scope: Scope,
    chapter: u16,
    verse: u16,
    to: Option<(u16, u16)>,
) -> String {
    let to = to.map_or(String::new(), |(c, v)| {
        if c == chapter {
            format!("-{v}")
        } else {
            format!("-{c}:{v}")
        }
    });
    match scope {
        Scope::BookIntro => format!("{book} intro"),
        Scope::ChapterIntro => format!("{book} {chapter} intro"),
        Scope::Verse if verse == 0 => format!("{book} {chapter} title"),
        Scope::Verse => format!("{book} {chapter}:{verse}{to}"),
    }
}

#[derive(Clone)]
enum Render {
    Markdown,
    Html,
    Text(Filter),
    Usfm,
}

impl Render {
    fn pick(
        markdown: bool,
        html: bool,
        text: Option<String>,
        usfm: bool,
    ) -> Result<Render, String> {
        let text = text.map(|name| name.parse::<Preset>()).transpose()?;
        match (markdown, html, text, usfm) {
            (_, false, None, false) => Ok(Render::Markdown),
            (false, true, None, false) => Ok(Render::Html),
            (false, false, Some(preset), false) => Ok(Render::Text(preset.filter())),
            (false, false, None, true) => Ok(Render::Usfm),
            _ => Err("pick one of --markdown, --html, --text, --usfm".into()),
        }
    }

    fn body(&self, usfm: &str) -> String {
        match self {
            Render::Markdown => notes::markdown(usfm),
            Render::Html => notes::html(usfm),
            Render::Text(filter) => tiffin::text(usfm, filter),
            Render::Usfm => usfm.trim_end().to_owned(),
        }
    }
}

fn study(lib: &Library, id: &str, refs: &str) -> Result<Vec<tiffin::WordStudy>, tiffin::Error> {
    let bible = lib.bible(id)?;
    let links = lib.notes("en_twl")?;
    let articles = lib.notes("en_tw")?;
    let mut rows = Vec::new();
    for r in reference::parse(refs).map_err(tiffin::Error::Reference)? {
        let (original, lexicon) = if mise::books::canonical_rank(r.book) < 39 {
            ("uhb", "ubs_hb")
        } else {
            ("ugnt", "ubs_gnt")
        };
        rows.extend(bible.study_at(
            &r,
            &lib.bible(original)?,
            &lib.notes(lexicon)?,
            &links,
            &articles,
        )?);
    }
    Ok(rows)
}

fn print_words(rows: &[tiffin::WordStudy], json: bool) {
    use serde_json::json;
    if json {
        let data: Vec<_> = rows
            .iter()
            .map(|row| {
                let w = &row.word;
                let articles: Vec<_> = row
                    .articles
                    .iter()
                    .map(|a| {
                        json!({
                            "key": a.key, "title": a.title, "exact": a.exact
                        })
                    })
                    .collect();
                json!({
                    "book": w.book.to_string(), "chapter": w.chapter, "verse": w.verse,
                    "seq": w.seq, "occurrence": w.occurrence, "span": row.span, "text": row.text,
                    "content": w.content, "lemma": w.lemma, "strong": w.strong, "morph": w.morph,
                    "glosses": row.glosses, "cited": row.cited, "articles": articles
                })
            })
            .collect();
        println!("{}", serde_json::Value::Array(data));
        return;
    }
    println!("Verse\tSpan\tOriginal\tLemma\tStrong's\tMorph\tGlosses\ttW");
    for row in rows {
        println!("{row}");
    }
}
