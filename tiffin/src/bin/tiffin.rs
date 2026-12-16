//! ```text
//! tiffin install <library> <path> --id <id> [--sha <hex>]
//! tiffin passage <library> <id> "<refs>" --usfm|--text|--html|--blocks|--usj [--no-verses] [--no-notes] [--no-headings]
//! tiffin sql <library> "<select …>"
//! ```
//!
//! Without `--sha`: a zip's sha256, or a folder's over its sorted files (path, NUL, length, bytes).

use std::path::Path;
use std::process::ExitCode;

use sha2::{Digest, Sha256};
use tiffin::{Container, Filter, Found, Library, Show, Value};

const USAGE: &str = "usage:
  tiffin install <library> <path> --id <id> [--sha <hex>]
  tiffin passage <library> <id> \"<refs>\" --usfm|--text|--html|--blocks|--usj [--no-verses] [--no-notes] [--no-headings]
  tiffin sql <library> \"<select ...>\"";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let (flags, positional): (Vec<&String>, Vec<&String>) =
        args.iter().partition(|arg| arg.starts_with("--"));
    let value = |name: &str| {
        args.iter()
            .position(|arg| arg == name)
            .and_then(|at| args.get(at + 1))
            .cloned()
    };
    let flagged = |name: &str| flags.iter().any(|flag| *flag == name);
    let positional: Vec<&str> = positional
        .iter()
        .map(|arg| arg.as_str())
        .filter(|arg| {
            Some(*arg) != value("--id").as_deref() && Some(*arg) != value("--sha").as_deref()
        })
        .collect();
    let open = |path: &str, create: bool| {
        use rusqlite::OpenFlags;
        let mut flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        if create {
            flags |= OpenFlags::SQLITE_OPEN_CREATE;
        }
        let conn = rusqlite::Connection::open_with_flags(path, flags)
            .map_err(|e| format!("{path}: {e}"))?;
        Library::open(conn).map_err(|e| e.to_string())
    };
    match positional.as_slice() {
        ["install", library, path] => {
            let id = value("--id").ok_or("install needs --id")?;
            let container = Container::read(Path::new(path)).map_err(|e| e.to_string())?;
            let sha = match value("--sha") {
                Some(sha) => sha,
                None => sha256(Path::new(path), &container)?,
            };
            let installed = open(library, true)?
                .install(&id, &container, &sha)
                .map_err(|e| e.to_string())?;
            println!(
                "{id}: {} books, {} files, sha256 {sha}",
                installed.books.len(),
                installed.files.len()
            );
            for skipped in installed.skipped {
                eprintln!("skipped {skipped}: no book code in its \\id");
            }
            Ok(())
        }
        ["passage", library, id, refs] => {
            let library = open(library, false)?;
            let bible = library.bible(id).map_err(|e| e.to_string())?;
            let passage = bible.passage_str(refs).map_err(|e| e.to_string())?;
            let show = Show {
                verses: !flagged("--no-verses"),
                notes: !flagged("--no-notes"),
                headings: !flagged("--no-headings"),
                ..Show::default()
            };
            for piece in &passage.pieces {
                let label = reference::format(&[piece.reference]);
                if piece.found != Found::Whole {
                    eprintln!("{label}: {:?}", piece.found);
                }
                let out = if flagged("--text") {
                    piece.text(&Filter::verse_text())
                } else if flagged("--html") {
                    piece.html(&show)
                } else if flagged("--blocks") {
                    serde_json::to_string_pretty(&piece.blocks(&show)).map_err(|e| e.to_string())?
                } else if flagged("--usj") {
                    piece.usj()
                } else {
                    piece.usfm().to_owned()
                };
                println!("{out}");
            }
            Ok(())
        }
        ["sql", library, select] => {
            let (columns, rows) = open(library, false)?
                .select(select)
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
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}

fn sha256(path: &Path, container: &Container) -> Result<String, String> {
    let mut hash = Sha256::new();
    if path.is_dir() {
        for (name, bytes) in &container.files {
            hash.update(name.as_bytes());
            hash.update([0]);
            hash.update((bytes.len() as u64).to_le_bytes());
            hash.update(bytes);
        }
    } else {
        hash.update(std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?);
    }
    Ok(hash
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}
