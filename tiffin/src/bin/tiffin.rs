//! ```text
//! tiffin install lib.sqlite eng-asv_usfm.zip --id en_asv
//! tiffin passage lib.sqlite en_asv "MAT 4:1-11; MRK 1:12-13; LUK 4:1-13" --html
//! tiffin search lib.sqlite en_asv Melchizedek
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

use tiffin::notes::{self, Scope};
use tiffin::{Action, Container, Filter, Found, Library, Preset, RefKind, Show, Value};
use usage_rs::{Cli, Subcommands};

const EXAMPLES: &str = "Examples:
  tiffin install lib.sqlite eng-asv_usfm.zip --id en_asv
  tiffin passage lib.sqlite en_asv \"MAT 4:1-11; MRK 1:12-13; LUK 4:1-13\" --html
  tiffin words lib.sqlite en_ult \"JHN 3:16\"
  tiffin passage lib.sqlite en_asv \"PSA 23\" --text
  tiffin search lib.sqlite en_asv \"order of Melchizedek\"
  tiffin sql lib.sqlite \"SELECT book, chapter, verse FROM v2_verse_search WHERE search MATCH 'Melchizedek'\"
  tiffin notes lib.sqlite tyndale \"GEN 1:5\" --markdown
  tiffin article lib.sqlite tyndale --at \"GEN 12\"";

/// Bibles, notes and articles in an app's SQLite library: install Bibles, read
/// passages, notes and articles, search, query the views. Notes install with tiffin-prep.
#[derive(Cli)]
#[usage(bin = "tiffin", version = "0.1.0", after_help = EXAMPLES)]
struct Args {
    #[usage(subcommand)]
    command: Command,
}

#[derive(Subcommands)]
enum Command {
    /// Add a resource to the library, or replace it: a Burrito folder or zip,
    /// or a folder of USFM books.
    #[usage(
        after_long_help = "Without --sha, a zip's sha256 is its file's; a folder's is over its sorted files (path, NUL, length, bytes).\n\nExample:\n  tiffin install lib.sqlite examples.bsb --id en_bsb"
    )]
    Install {
        /// The library file; created if missing.
        library: PathBuf,
        /// A folder or a zip.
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
        after_long_help = "References are the machine spelling (reference::parse): MAT 4:1-11; MRK 1:12-13.\nA piece this Bible lacks is reported on stderr.\n\nExample:\n  tiffin passage lib.sqlite en_asv \"MAT 4:1-11; LUK 4:1-13\" --html --no-notes"
    )]
    Passage {
        library: PathBuf,
        /// The resource id.
        id: String,
        /// MAT 4:1-11; LUK 4:1-13
        references: String,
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
        after_long_help = "The query is FTS5's: words, \"a phrase\", prefix*, AND OR NOT.\n\nExample:\n  tiffin search lib.sqlite en_asv \"order of Melchizedek\" --limit 5"
    )]
    Search {
        library: PathBuf,
        /// The resource id.
        id: String,
        query: String,
        /// How many verses; 20 if not given.
        #[usage(long)]
        limit: Option<u32>,
    },
    /// Print the notes touching each reference, the resource's contents, or a search's best notes.
    #[usage(
        after_long_help = "Each note prints as a header line (place, id, heading, fields) and its body; a search prints the words around each hit unless a format is asked for.\n\nExamples:\n  tiffin notes lib.sqlite tyndale \"GEN 1:5\" --markdown\n  tiffin notes lib.sqlite en_tn --contents\n  tiffin notes lib.sqlite en_tn --search \"Melchizedek\" --text"
    )]
    Notes {
        library: PathBuf,
        /// The resource id.
        id: String,
        /// GEN 1:5; GEN 0 is the book intro, GEN 1 the chapter's notes.
        references: Option<String>,
        /// Every book, chapter intro, title and verse that has notes, with how many.
        #[usage(long)]
        contents: bool,
        /// FTS5 over headings and bodies: the 20 best.
        #[usage(long)]
        search: Option<String>,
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
        after_long_help = "Example:\n  tiffin export lib.sqlite en_tn en_tn.sqlite.gz\n  tiffin install other.sqlite en_tn.sqlite.gz --id en_tn"
    )]
    Export {
        library: PathBuf,
        /// The resource id.
        id: String,
        /// Output path (.pack or .sqlite.gz).
        out: PathBuf,
    },
    /// Run one statement that reads, tab-separated with a header row.
    #[usage(
        after_long_help = "Plain views, readable by any SQLite: v1_resources, v1_files, v1_contents, v1_article_refs, v2_verses, v2_verse_search, v2_notes, v2_note_search, v2_articles, v2_article_search.\nBodies, through the tiffin_ functions registered here: tiffin_verses, tiffin_notes, tiffin_articles.\nFunctions: tiffin_inflate, tiffin_slice, tiffin_text (a preset: 'all' the default, 'reader', 'structure'), tiffin_markdown, tiffin_html, tiffin_snippet.\n\nExamples:\n  tiffin sql lib.sqlite \"SELECT book, chapter, verse FROM v2_verse_search WHERE search MATCH 'Melchizedek' ORDER BY rank\"\n  tiffin sql lib.sqlite \"SELECT usfm FROM tiffin_verses WHERE resource = 'en_asv' AND book = 'PSA' AND chapter = 110 AND verse = 4\""
    )]
    Sql {
        library: PathBuf,
        /// A SELECT; a statement that writes is refused.
        select: String,
    },
}

fn main() -> ExitCode {
    match run(Args::parse().command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("tiffin: {error}");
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
            html,
            blocks,
            usj,
            no_verses,
            no_notes,
            no_headings,
            notes,
            headings,
        } => {
            let switch = |on: bool, off: bool| match (on, off) {
                (true, _) => Some(true),
                (_, true) => Some(false),
                _ => None,
            };
            let text = text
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
            if [usfm, text.is_some(), html, blocks, usj]
                .iter()
                .filter(|on| **on)
                .count()
                > 1
            {
                return Err("pick one of --usfm, --text, --html, --blocks, --usj".into());
            }
            let library = open(&library, false)?;
            let bible = library.bible(&id).map_err(|e| e.to_string())?;
            let passage = bible.passage_str(&references).map_err(|e| e.to_string())?;
            let show = Show {
                verses: !no_verses,
                notes: !no_notes,
                headings: !no_headings,
                ..Show::default()
            };
            for piece in &passage.pieces {
                if piece.found != Found::Whole {
                    eprintln!(
                        "{}: {:?}",
                        reference::format(&[piece.reference]),
                        piece.found
                    );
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
        }
        Command::Search {
            library,
            id,
            query,
            limit,
        } => {
            let library = open(&library, false)?;
            let bible = library.bible(&id).map_err(|e| e.to_string())?;
            for verse in bible
                .search(&query, limit.unwrap_or(20))
                .map_err(|e| e.to_string())?
            {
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
            markdown,
            html,
            text,
            usfm,
        } => {
            let picked = markdown || html || text.is_some() || usfm;
            let render = Render::pick(markdown, html, text, usfm)?;
            let library = open(&library, false)?;
            let notes = library.notes(&id).map_err(|e| e.to_string())?;
            if contents {
                for entry in notes.contents().map_err(|e| e.to_string())? {
                    let place = place(entry.book, entry.scope, entry.chapter, entry.verse, None);
                    println!("{place}\t{}", entry.notes);
                }
                return Ok(());
            }
            let found = match (&search, references) {
                (Some(query), None) => notes.search(query, 20),
                (None, Some(references)) => notes.at_str(&references),
                _ => return Err("give references, --contents or --search".into()),
            }
            .map_err(|e| e.to_string())?;
            for note in found {
                let mut head = format!(
                    "## {}",
                    place(note.book, note.scope, note.chapter, note.verse, note.to)
                );
                for value in [&note.id, &note.heading, &note.fields]
                    .into_iter()
                    .flatten()
                {
                    head.push_str(&format!("  {value}"));
                }
                let body = match &search {
                    Some(query) if !picked => note.snippet(query),
                    _ => render.body(&note.usfm),
                };
                println!("{head}\n{body}\n");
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
        Command::Sql { library, select } => {
            let (columns, rows) = open(&library, false)?
                .select(&select)
                .map_err(|e| e.to_string())?;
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
    }
    Ok(())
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
