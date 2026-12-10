//! The segmenter at several Unigram sizes, written as the lab's seg files so
//! its draft-history scoring (`scripts/heart_findings.py`, HEART_MORPH=3)
//! can compare them: Unigram at `ratio` pieces per word type ∪ the affixes
//! learned from the draft's eflomal links, as the check's host builds them.
//!
//! ```text
//! cargo run --release -p pairing --example segment_sweep -- ~/projects/pairing-lab 0.06,0.08,0.125 heart-bem-draft heart-bil-draft
//!   heart-bem-draft: 24147 types; affixes (461 prefixes, 162 suffixes), 24147/24147 words as the lab's align.seg.tsv
//!     0.125: Unigram 3018 pieces in 2.9s → data/derived/morph/heart-bem-draft-cr0125.seg.tsv
//! ```
//!
//! Content flags come from the recipe NT pack (`target/recipe/nt.recipe`, or
//! `RECIPE_NT`), lemmas are the lab's strings, words its lowercased tokens.

use pairing::check::{self, CheckOpts, Verse};
use pairing::fastloop::{Link, Origin, SourceWord};
use pairing::segment::{self, AffixOpts, Affixes, Unigram, UnigramOpts};
use recipe::{Recipe, VerseId};
use rustc_hash::FxHashMap;
use std::io::Write;
use std::path::{Path, PathBuf};

fn lines(p: &Path) -> Vec<String> {
    let s = std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    let mut v: Vec<String> = s.split('\n').map(str::to_owned).collect();
    v.pop();
    v
}

fn intern(ids: &mut FxHashMap<String, u32>, strs: &mut Vec<String>, s: &str) -> u32 {
    *ids.entry(s.to_owned()).or_insert_with(|| {
        strs.push(s.to_owned());
        strs.len() as u32 - 1
    })
}

fn read_links(p: &Path) -> Vec<Vec<Link>> {
    lines(p)
        .iter()
        .map(|l| {
            l.split_whitespace()
                .map(|tok| {
                    let (pair, conf) = tok.split_once(':').unwrap_or((tok, "1"));
                    let (s, t) = pair.split_once(['-', '?']).expect("s-t");
                    let (source, target) = (s.parse().expect("s"), t.parse().expect("t"));
                    Link { source, target, conf: conf.parse().expect("conf"), origin: Origin::Cold }
                })
                .collect()
        })
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let lab = PathBuf::from(&args[1]);
    let ratios: Vec<&str> = args[2].split(',').collect();
    let pack = std::env::var("RECIPE_NT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/recipe/nt.recipe"));
    let bytes = std::fs::read(&pack).unwrap_or_else(|e| panic!("{}: {e}", pack.display()));
    let nt = Recipe::open(&bytes).expect("NT pack");
    let d = lab.join("data/derived");
    for c in &args[3..] {
        let (keys, src, trg) = (
            lines(&d.join(format!("{c}.keys"))),
            lines(&d.join(format!("{c}.src"))),
            lines(&d.join(format!("{c}.trg"))),
        );
        let (mut lemma_ids, mut lemmas) = (FxHashMap::default(), vec![String::new()]);
        let (mut word_ids, mut words) = (FxHashMap::default(), vec![String::new()]);
        lemma_ids.insert(String::new(), 0);
        word_ids.insert(String::new(), 0);
        let mut source = Vec::new();
        let mut target = Vec::new();
        for ((k, s), t) in keys.iter().zip(&src).zip(&trg) {
            let toks: Vec<&str> = s.split_whitespace().collect();
            let rv: Vec<recipe::Token> =
                VerseId::parse(k).and_then(|v| nt.verse(v)).map(|t| t.collect()).unwrap_or_default();
            let ok = rv.len() == toks.len();
            source.push(
                toks.iter()
                    .enumerate()
                    .map(|(i, t)| SourceWord {
                        id: i as u32,
                        lemma: intern(&mut lemma_ids, &mut lemmas, t),
                        content: ok && rv[i].content,
                    })
                    .collect::<Vec<_>>(),
            );
            target.push(
                t.split_whitespace().map(|w| intern(&mut word_ids, &mut words, &w.to_lowercase())).collect::<Vec<_>>(),
            );
        }
        let forms: Vec<&str> = words.iter().map(String::as_str).collect();
        let links = read_links(&d.join(format!("{c}.eflomal-grow-diag-final-and.align")));
        let verses: Vec<Verse> = (0..keys.len())
            .map(|i| Verse { key: i as u32, source: &source[i], words: &target[i], links: &links[i] })
            .collect();
        let linked = check::linked_forms(&verses, forms.len(), &CheckOpts::default());
        let mut order: Vec<&u32> = linked.keys().collect();
        order.sort_unstable();
        let aff =
            Affixes::learn(order.iter().map(|l| linked[*l].iter().map(|&w| forms[w as usize])), AffixOpts::default());
        let mut types: Vec<&str> = forms[1..].to_vec();
        types.sort_unstable();
        let lab_aff: FxHashMap<String, String> = lines(&d.join(format!("morph/{c}-align.seg.tsv")))
            .into_iter()
            .map(|l| {
                let (w, ms) = l.split_once('\t').unwrap_or((&l, ""));
                (w.to_owned(), ms.to_owned())
            })
            .collect();
        let same = types.iter().filter(|w| lab_aff.get(**w).is_some_and(|ms| *ms == aff.segment(w).join(" "))).count();
        println!(
            "{c}: {} types; affixes ({} prefixes, {} suffixes), {same}/{} words as the lab's align.seg.tsv",
            types.len(),
            aff.prefixes.len(),
            aff.suffixes.len(),
            lab_aff.len()
        );
        for r in &ratios {
            let ratio: f64 = r.parse().expect("ratio");
            let vocab = (types.len() as f64 * ratio) as usize; // 0.125 is `UnigramOpts::for_types`
            let t0 = std::time::Instant::now();
            let uni = Unigram::train(&types, UnigramOpts { vocab, ..UnigramOpts::default() });
            let secs = t0.elapsed().as_secs_f64();
            let tag = format!("cr{}", r.replace('.', ""));
            let out = d.join(format!("morph/{c}-{tag}.seg.tsv"));
            let mut f = std::io::BufWriter::new(std::fs::File::create(&out).expect("seg file"));
            for w in &types {
                writeln!(f, "{w}\t{}", segment::union(&uni.segment(w), &aff.segment(w)).join(" ")).expect("write");
            }
            println!("  {r}: Unigram {} pieces in {secs:.1}s → {}", uni.len(), out.display());
        }
    }
}
