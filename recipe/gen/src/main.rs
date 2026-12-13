//! ```text
//! recipe-gen                          recipe/fixtures/*.tsv + tipnr.txt → recipe/fixtures/{nt,ot}{,.full}.recipe
//! recipe-gen fixtures <dir>           the same packs into <dir>
//! recipe-gen packs <src> <out>        fetch.sh's downloads in <src> → <out>/{nt,ot}{,.full}.recipe, with stats
//! ```
//!
//! Every build reads each full pack back against the TSV, cell by cell, and its
//! slim columns against the slim pack's.

mod pack;
mod sources;
mod tipnr;
mod tsv;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use recipe::{Field, Recipe, Testament};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/..");

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let run = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => fixtures(&Path::new(ROOT).join("fixtures")),
        ["fixtures", dir] => fixtures(Path::new(dir)),
        ["packs", src, out] => packs(Path::new(src), Path::new(out)),
        _ => Err("usage: recipe-gen [fixtures <dir> | packs <src> <out>]".to_owned()),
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
    for (testament, path, name, full_name, macula) in [
        (
            Testament::New,
            &inputs.greek,
            "nt.recipe",
            "nt.full.recipe",
            greek,
        ),
        (
            Testament::Old,
            &inputs.hebrew,
            "ot.recipe",
            "ot.full.recipe",
            hebrew,
        ),
    ] {
        let licences = [macula.clone(), tipnr_licence.clone()];
        let text = read(path)?;
        let cols = tsv::columns(testament);
        let rows = tsv::read(&text, cols)?;
        let (bytes, stats) = pack::build(testament, cols, &rows, &tipnr, &licences, false)?;
        let pack = Recipe::open(&bytes).map_err(|e| format!("{name} does not open: {e}"))?;
        let (full_bytes, full_stats) =
            pack::build(testament, cols, &rows, &tipnr, &licences, true)?;
        let full =
            Recipe::open(&full_bytes).map_err(|e| format!("{full_name} does not open: {e}"))?;
        let cells = check_full(&pack, &full, cols, &rows, &full_stats.order)
            .map_err(|e| format!("{full_name}: {e}"))?;
        write(&out.join(name), &bytes)?;
        write(&out.join(full_name), &full_bytes)?;
        if report {
            print_stats(name, bytes.len(), &pack, &stats);
            println!(
                "{full_name}: {} bytes; {cells} cells read back equal to the TSV's NFC",
                full_bytes.len()
            );
            for (column, values, width, changed) in &full_stats.columns {
                println!(
                    "  {column:>16}: {values:>6} values, {width} B in its tuple, {changed} rows changed by NFC"
                );
            }
            for (members, tuples, width, sparse, present) in &full_stats.groups {
                let ids = if *sparse {
                    format!("sparse, {present} tokens")
                } else {
                    "dense".to_owned()
                };
                println!("  group {members}: {tuples} tuples, {width} B ids, {ids}");
            }
            let view = full.full().expect("a full pack");
            for verse in ["JHN 1:1", "GEN 1:1"] {
                if let Some(text) = recipe::VerseId::parse(verse).and_then(|v| view.verse_text(v)) {
                    println!("  {verse}: {text}");
                }
            }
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

/// Every full cell against the TSV's NFC and every slim read against the slim
/// pack's; the number of cells compared.
fn check_full(
    slim: &Recipe,
    full: &Recipe,
    cols: &tsv::Columns,
    rows: &[tsv::Row],
    order: &[usize],
) -> Result<usize, String> {
    if slim.has_full() || slim.full().is_some() {
        return Err("the slim pack has full columns".to_owned());
    }
    let view = full.full().ok_or("no full columns")?;
    let fields: Vec<Field> = cols
        .full
        .iter()
        .map(|name| Field::from_name(name).ok_or(format!("no Field for {name}")))
        .collect::<Result<_, _>>()?;
    if view.fields().ne(cols.full.iter().copied()) {
        return Err("columns out of order".to_owned());
    }
    let (sm, fm) = (slim.meta(), full.meta());
    if sm != fm || slim.verse_ids().ne(full.verse_ids()) || slim.dimensions().ne(full.dimensions())
    {
        return Err("meta, verses or dimensions differ from the slim pack's".to_owned());
    }
    let ids_equal = |n: usize, same: &dyn Fn(u16) -> bool| (0..n as u16).all(same);
    if !ids_equal(sm.lemmas, &|i| slim.lemma(i) == full.lemma(i))
        || !ids_equal(sm.morphs, &|i| slim.morph(i) == full.morph(i))
        || !ids_equal(sm.entities, &|i| slim.entity(i) == full.entity(i))
    {
        return Err("a lemma, morph or entity differs from the slim pack's".to_owned());
    }
    let mut cells = 0;
    for (t, &at) in order.iter().enumerate() {
        let t = t as u32;
        let row = &rows[at];
        if slim.token(t) != full.token(t) {
            return Err(format!("token {t} differs from the slim pack's"));
        }
        for (field, value) in fields.iter().zip(&row.full) {
            if view.get(t, *field) != Some(pack::nfc(value).as_str()) {
                return Err(format!("{}: {} is not {value:?}", row.id, field.name()));
            }
            cells += 1;
        }
        if view.get(t, Field::Type) != Some(row.kind) {
            return Err(format!("{}: type is not {:?}", row.id, row.kind));
        }
    }
    if view.get(order.len() as u32, Field::Text).is_some() {
        return Err("a cell past the last token".to_owned());
    }
    Ok(cells)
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
