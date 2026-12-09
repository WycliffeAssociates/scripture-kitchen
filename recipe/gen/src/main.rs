//! ```text
//! recipe-gen                          recipe/fixtures/*.tsv + tipnr.txt → recipe/fixtures/{nt,ot}.recipe
//! recipe-gen fixtures <dir>           the same packs into <dir>
//! recipe-gen packs <src> <out>        fetch.sh's downloads in <src> → <out>/{nt,ot}.recipe, with stats
//! recipe-gen psrc <nt.recipe> <src>   compares the NT pack with a PSRC0001 file
//! ```

mod pack;
mod psrc;
mod sources;
mod tipnr;
mod tsv;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use recipe::{Recipe, Testament};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/..");

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let run = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => fixtures(&Path::new(ROOT).join("fixtures")),
        ["fixtures", dir] => fixtures(Path::new(dir)),
        ["packs", src, out] => packs(Path::new(src), Path::new(out)),
        ["psrc", pack, src] => psrc::compare(Path::new(pack), Path::new(src)),
        _ => Err("usage: recipe-gen [fixtures <dir> | packs <src> <out> | psrc <nt.recipe> <greek_nt.src>]".to_owned()),
    };
    match run {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("recipe-gen: {e}");
            ExitCode::FAILURE
        }
    }
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
}

fn licences() -> Result<Vec<sources::Source>, String> {
    sources::read(&read(&Path::new(ROOT).join("data/sources.toml"))?)
}

struct Inputs {
    greek: PathBuf,
    hebrew: PathBuf,
    tipnr: PathBuf,
    licences: [String; 3],
}

fn build(inputs: &Inputs, out: &Path, report: bool) -> Result<(), String> {
    let tipnr = tipnr::read(&read(&inputs.tipnr)?)?;
    let [greek, hebrew, tipnr_licence] = &inputs.licences;
    for (testament, path, name, macula) in [
        (Testament::New, &inputs.greek, "nt.recipe", greek),
        (Testament::Old, &inputs.hebrew, "ot.recipe", hebrew),
    ] {
        let licences = [macula.clone(), tipnr_licence.clone()];
        let text = read(path)?;
        let rows = tsv::read(&text, tsv::columns(testament))?;
        let (bytes, stats) =
            pack::build(testament, tsv::columns(testament), &rows, &tipnr, &licences)?;
        let pack = Recipe::open(&bytes).map_err(|e| format!("{name} does not open: {e}"))?;
        write(&out.join(name), &bytes)?;
        if report {
            print_stats(name, bytes.len(), &pack, &stats);
        }
    }
    if report {
        println!(
            "TIPNR: {} entities, {} references, {} with no org verse",
            tipnr.entities.len(),
            tipnr.references,
            tipnr.unmapped.len()
        );
    }
    Ok(())
}

fn print_stats(name: &str, size: usize, pack: &Recipe, stats: &pack::Stats) {
    let m = pack.meta();
    println!(
        "{name}: {size} bytes, {} tokens, {} verses, {} lemmas, {} morphs, {} entities",
        m.tokens, m.verses, m.lemmas, m.morphs, m.entities
    );
    let unmatched: usize = stats.unmatched.values().sum();
    println!(
        "  name tokens {}: {} matched, {} ambiguous, {} unmatched{}",
        stats.name_tokens,
        stats.matched,
        stats.ambiguous,
        unmatched,
        if stats.reordered {
            "; verses reordered"
        } else {
            ""
        }
    );
    println!(
        "  gentilic tokens {}; lemmas grouped under another id {}",
        stats.gentilic_tokens, stats.grouped_lemmas
    );
    let mut top: Vec<(&u16, &usize)> = stats.unmatched.iter().collect();
    top.sort_by_key(|(id, n)| (std::cmp::Reverse(**n), **id));
    for (id, n) in top.into_iter().take(15) {
        if let Some(l) = pack.lemma(*id) {
            println!("    {n:>5}  {} {} ({})", l.strong, l.lemma, l.gloss);
        }
    }
}

fn fixtures(out: &Path) -> Result<(), String> {
    let dir = Path::new(ROOT).join("fixtures");
    let sources = licences()?;
    let inputs = Inputs {
        greek: dir.join("macula-greek.tsv"),
        hebrew: dir.join("macula-hebrew.tsv"),
        tipnr: dir.join("tipnr.txt"),
        licences: [
            sources::find(&sources, "macula-greek")?.licence()?,
            sources::find(&sources, "macula-hebrew")?.licence()?,
            "Synthetic records in TIPNR's format, written for these tests.".to_owned(),
        ],
    };
    build(&inputs, out, false)
}

fn packs(src: &Path, out: &Path) -> Result<(), String> {
    let sources = licences()?;
    let file = |key: &str| -> Result<PathBuf, String> {
        Ok(src.join(sources::find(&sources, key)?.get("file")?))
    };
    let inputs = Inputs {
        greek: file("macula-greek")?,
        hebrew: file("macula-hebrew")?,
        tipnr: file("tipnr")?,
        licences: [
            sources::find(&sources, "macula-greek")?.licence()?,
            sources::find(&sources, "macula-hebrew")?.licence()?,
            sources::find(&sources, "tipnr")?.licence()?,
        ],
    };
    build(&inputs, out, true)
}
