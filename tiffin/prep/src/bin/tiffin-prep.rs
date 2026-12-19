//! ```text
//! tiffin-prep lib.sqlite ~/corpora/en_tn --id en_tn
//!   → en_tn: 66 books, 72254 items, 0 articles, sha256 …; findings: link-text-chapter 18, other-link 1
//! tiffin-prep lib.sqlite "Tyndale Open Study Notes" --id tyndale --findings
//! ```

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;

use tiffin::{Container, Library};
use usage_rs::Cli;

const EXAMPLES: &str = "Examples:
  tiffin-prep lib.sqlite en_tn --id en_tn
  tiffin-prep lib.sqlite \"Tyndale Open Study Notes\" --id tyndale --findings
  tiffin notes lib.sqlite tyndale \"GEN 1:5\"";

/// Convert a notes resource (uW TSV, markdown folders, Tyndale XML) and install
/// it into an app's SQLite library, replacing what the id held before.
#[derive(Cli)]
#[usage(bin = "tiffin-prep", version = "0.1.0", after_help = EXAMPLES)]
struct Args {
    /// The library file; created if missing.
    library: PathBuf,
    /// The resource's folder or zip.
    path: PathBuf,
    /// The resource id readers ask for: en_tn.
    #[usage(long)]
    id: String,
    /// The sha256 the listing gave, in hex; the install stops if it differs.
    #[usage(long)]
    sha: Option<String>,
    /// Print every finding, not just how many of each kind.
    #[usage(long)]
    findings: bool,
}

fn main() -> ExitCode {
    match run(Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("tiffin-prep: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Args) -> Result<(), String> {
    let (container, found) = if args.path.is_dir() {
        let container = Container::read(&args.path).map_err(|e| e.to_string())?;
        let sha = container.sha256();
        (container, sha)
    } else {
        let bytes =
            std::fs::read(&args.path).map_err(|e| format!("{}: {e}", args.path.display()))?;
        (
            Container::zip(&bytes).map_err(|e| e.to_string())?,
            tiffin::sha256(&bytes),
        )
    };
    if let Some(sha) = args.sha.filter(|sha| !sha.eq_ignore_ascii_case(&found)) {
        return Err(tiffin::Error::Sha256 {
            expected: sha,
            found,
        }
        .to_string());
    }
    let conn = tiffin::rusqlite::Connection::open(&args.library)
        .map_err(|e| format!("{}: {e}", args.library.display()))?;
    let library = Library::open(conn).map_err(|e| e.to_string())?;
    if let Some(step) = tiffin_prep::amalgamated(&container).map_err(|e| e.to_string())? {
        let installed = library
            .install(&args.id, &step.bible, &found)
            .map_err(|e| e.to_string())?;
        if args.findings {
            for f in &step.findings {
                eprintln!("{}\t{}\t{}", f.kind, f.path, f.detail);
            }
        }
        println!(
            "{}: {} books, {} words, {} apparatus entries, {} findings, sha256 {found}",
            args.id,
            installed.books.len(),
            step.words,
            step.variants,
            step.findings.len()
        );
        return Ok(());
    }
    if let Some(aligned) = tiffin_prep::aligned(&container).map_err(|e| e.to_string())? {
        let installed = library
            .install(&args.id, &Container::new(aligned.files), &found)
            .map_err(|e| e.to_string())?;
        if args.findings {
            for f in &aligned.findings {
                eprintln!("{}\t{}\t{}", f.kind, f.path, f.detail);
            }
        }
        println!(
            "{}: {} aligned books, {} of {} English pieces placed, sha256 {found}",
            args.id,
            installed.books.len(),
            aligned.placed,
            aligned.pieces
        );
        return Ok(());
    }
    let prepared = tiffin_prep::prepare(&container).map_err(|e| e.to_string())?;
    let installed = library
        .install_notes(&args.id, &prepared.notes, &found)
        .map_err(|e| e.to_string())?;
    let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
    for finding in &prepared.findings {
        *kinds.entry(finding.kind).or_default() += 1;
        if args.findings {
            eprintln!("{}\t{}\t{}", finding.kind, finding.path, finding.detail);
        }
    }
    let kinds: Vec<String> = kinds.iter().map(|(k, n)| format!("{k} {n}")).collect();
    println!(
        "{}: {} books, {} items, {} articles, {} links, sha256 {found}; findings: {}",
        args.id,
        installed.books.len(),
        installed.items,
        installed.articles,
        installed.links,
        if kinds.is_empty() {
            "none".to_owned()
        } else {
            kinds.join(", ")
        }
    );
    Ok(())
}
