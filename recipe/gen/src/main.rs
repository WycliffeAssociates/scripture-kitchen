//! ```text
//! recipe-gen                          recipe/fixtures/*.tsv + tipnr.txt → recipe/fixtures/{nt,ot}{,.full}.recipe
//! recipe-gen fixtures <dir>           the same packs into <dir>
//! recipe-gen packs <src> <out>        fetch.sh's downloads in <src> → <out>/{nt,ot}{,.full}.recipe, with stats
//! recipe-gen gz <dir>                 <dir>/{nt,ot}{,.full}.recipe → .gz beside each, the same bytes on every machine
//! ```
//!
//! Every build reads each full pack back against the TSV, cell by cell, and its
//! slim columns against the slim pack's.

mod gz;
mod lowfat;
mod pack;
mod sources;
mod tipnr;
mod tsv;

use std::collections::BTreeMap;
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
        ["gz", dir] => gz::packs(Path::new(dir)),
        _ => Err("usage: recipe-gen [fixtures <dir> | packs <src> <out> | gz <dir>]".to_owned()),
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
    /// Lowfat XML files per testament, and the line full packs add to `licences`.
    lowfat: [(Vec<PathBuf>, String); 2],
}

fn build(inputs: &Inputs, out: &Path, report: bool) -> Result<(), String> {
    let tipnr = tipnr::read(&read(&inputs.tipnr)?)?;
    let [greek, hebrew, tipnr_licence] = &inputs.licences;
    let [greek_lowfat, hebrew_lowfat] = &inputs.lowfat;
    for (testament, path, name, full_name, macula, (lowfat_files, lowfat_licence)) in [
        (
            Testament::New,
            &inputs.greek,
            "nt.recipe",
            "nt.full.recipe",
            greek,
            greek_lowfat,
        ),
        (
            Testament::Old,
            &inputs.hebrew,
            "ot.recipe",
            "ot.full.recipe",
            hebrew,
            hebrew_lowfat,
        ),
    ] {
        let licences = [macula.clone(), tipnr_licence.clone()];
        let text = read(path)?;
        let cols = tsv::columns(testament);
        let rows = tsv::read(&text, cols)?;
        let (bytes, stats) = pack::build(testament, cols, &rows, &tipnr, &licences, None)?;
        let pack = Recipe::open(&bytes).map_err(|e| format!("{name} does not open: {e}"))?;
        let ids: BTreeMap<&str, usize> =
            rows.iter().enumerate().map(|(at, r)| (r.id, at)).collect();
        let mut sentences = Vec::new();
        for file in lowfat_files {
            lowfat::read(&read(file)?, &ids, &mut sentences)
                .map_err(|e| format!("{}: {e}", file.display()))?;
        }
        let full_licences = [
            licences[0].clone(),
            licences[1].clone(),
            lowfat_licence.clone(),
        ];
        let (full_bytes, full_stats) = pack::build(
            testament,
            cols,
            &rows,
            &tipnr,
            &full_licences,
            Some(&sentences),
        )?;
        let full =
            Recipe::open(&full_bytes).map_err(|e| format!("{full_name} does not open: {e}"))?;
        let cells = check_full(&pack, &full, cols, &rows, &full_stats.order)
            .map_err(|e| format!("{full_name}: {e}"))?;
        check_trees(&full, &full_stats).map_err(|e| format!("{full_name}: {e}"))?;
        write(&out.join(name), &bytes)?;
        write(&out.join(full_name), &full_bytes)?;
        if report {
            print_stats(name, bytes.len(), &pack, &stats);
            println!(
                "{full_name}: {} bytes; {cells} cells read back equal to the TSV's NFC",
                full_bytes.len()
            );
            for (column, values, width, changed) in &full_stats.tokens.columns {
                println!(
                    "  {column:>16}: {values:>6} values, {width} B in its tuple, {changed} rows changed by NFC"
                );
            }
            for (members, tuples, width, sparse, present) in full_stats
                .tokens
                .groups
                .iter()
                .chain(&full_stats.nodes.groups)
            {
                let ids = if *sparse {
                    format!("sparse, {present} tokens")
                } else {
                    "dense".to_owned()
                };
                println!("  group {members}: {tuples} tuples, {width} B ids, {ids}");
            }
            let t = &full_stats.trees;
            println!(
                "  trees: {} sentences, {} nodes ({} compounds, {} discontinuous), {} words right under a sentence; every sentence's bracketed tree equal to the XML's",
                t.sentences, t.nodes, t.compounds, t.discontinuous, t.under_sentence
            );
            for (kind, (resolved, unresolved)) in &t.edges {
                println!("  edges {kind}: {resolved} resolved, {unresolved} naming no token");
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
    let (sm, mut fm) = (slim.meta(), full.meta());
    if !fm.licences.starts_with(&sm.licences) {
        return Err("licences that do not start with the slim pack's".to_owned());
    }
    fm.licences.truncate(sm.licences.len());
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

/// Every sentence's bracketed tree against the XML's, and the edge count.
fn check_trees(full: &Recipe, stats: &pack::Stats) -> Result<(), String> {
    let tree = full.tree().ok_or("no trees")?;
    if tree.sentence_count() as usize != stats.brackets.len() {
        return Err("a sentence count unlike the XML's".to_owned());
    }
    let differ = tree
        .sentences()
        .filter(|s| s.bracketed() != stats.brackets[s.index() as usize])
        .count();
    if differ != 0 {
        return Err(format!("{differ} sentences read back unlike the XML"));
    }
    let edges: usize = (0..full.meta().tokens as u32)
        .filter_map(|t| full.word(t))
        .map(|w| w.edges().count())
        .sum();
    let parsed: usize = stats.trees.edges.values().map(|(a, b)| a + b).sum();
    if edges != parsed {
        return Err(format!("{edges} edges read back, {parsed} parsed"));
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
        lowfat: [
            (
                vec![dir.join("lowfat-greek.xml")],
                sources::find(&sources, "macula-greek-lowfat")?.licence()?,
            ),
            (
                vec![dir.join("lowfat-hebrew.xml")],
                sources::find(&sources, "macula-hebrew-lowfat")?.licence()?,
            ),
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
        lowfat: [
            lowfat_inputs(src, &sources, "macula-greek-lowfat")?,
            lowfat_inputs(src, &sources, "macula-hebrew-lowfat")?,
        ],
    };
    build(&inputs, out, true)
}

/// The manifest's files under `<src>/<dir>`, in manifest order.
fn lowfat_inputs(
    src: &Path,
    sources: &[sources::Source],
    key: &str,
) -> Result<(Vec<PathBuf>, String), String> {
    let source = sources::find(sources, key)?;
    let dir = src.join(source.get("dir")?);
    let manifest = read(&Path::new(ROOT).join("data").join(source.get("manifest")?))?;
    let files = manifest
        .lines()
        .filter_map(|l| l.split_whitespace().nth(1))
        .map(|f| dir.join(f))
        .collect();
    Ok((files, source.licence()?))
}
