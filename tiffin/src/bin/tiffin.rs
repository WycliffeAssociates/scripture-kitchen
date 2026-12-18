//! ```text
//! tiffin install lib.sqlite eng-asv_usfm.zip --id en_asv
//! tiffin passage lib.sqlite en_asv "MAT 4:1-11; MRK 1:12-13; LUK 4:1-13" --html
//! tiffin sql lib.sqlite "SELECT book, chapter, verse FROM v1_verses WHERE text MATCH 'Melchizedek'"
//! ```

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use tiffin::{Container, Filter, Found, Library, Show, Value};
use usage_rs::{Cli, Subcommands};

const EXAMPLES: &str = "Examples:
  tiffin install lib.sqlite eng-asv_usfm.zip --id en_asv
  tiffin passage lib.sqlite en_asv \"MAT 4:1-11; MRK 1:12-13; LUK 4:1-13\" --html
  tiffin passage lib.sqlite en_asv \"PSA 23\" --text
  tiffin sql lib.sqlite \"SELECT * FROM v1_verses WHERE text MATCH 'Melchizedek'\"";

/// Bibles in an app's SQLite library: install them, read passages, query the v1_ views.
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
        /// Verse text through onion's mask: no notes, headings or verse numbers.
        #[usage(long)]
        text: bool,
        /// An HTML fragment.
        #[usage(long)]
        html: bool,
        /// onion's blocks, as JSON.
        #[usage(long)]
        blocks: bool,
        /// USJ.
        #[usage(long)]
        usj: bool,
        /// Hide verse numbers (html, blocks).
        #[usage(long)]
        no_verses: bool,
        /// Hide footnotes (html, blocks).
        #[usage(long)]
        no_notes: bool,
        /// Hide headings (html, blocks).
        #[usage(long)]
        no_headings: bool,
    },
    /// Run one statement that reads, tab-separated with a header row.
    #[usage(
        after_long_help = "Readers use the v1_ views: v1_resources, v1_verses, v1_files.\n\nExample:\n  tiffin sql lib.sqlite \"SELECT * FROM v1_verses WHERE text MATCH 'Melchizedek'\""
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
        } => {
            if [usfm, text, html, blocks, usj]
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
                let out = if text {
                    piece.text(&Filter::verse_text())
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
