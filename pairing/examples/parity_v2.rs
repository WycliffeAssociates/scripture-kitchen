//! Parity with the lab's findings v2 check (`scripts/findings_v2.py`) on its
//! draft-history corpora, setting "+ Unigram + affixes" (Hebrew: stems
//! only, the lab has no segmentation there), then this crate's own stems and
//! segmenter against the lab's files, and the coverage list against
//! `scripts/verse_alert.py`'s.
//!
//! ```text
//! cd ~/projects/pairing-lab
//! tools/venv-binaryalign/bin/python <worktree>/pairing/examples/parity_v2.py /tmp/v2 heart-bem-draft heart-pnb-draft
//! cargo run --release -p pairing --example parity_v2 -- ~/projects/pairing-lab /tmp/v2 heart-bem-draft heart-pnb-draft
//!   heart-bem-draft eflomal: python 1051, rust 1051, equal
//!   …
//! PARITY_SET=ot tools/venv-binaryalign/bin/python <worktree>/pairing/examples/parity_v2.py /tmp/v2ot heart-itz-draft heart-pid-draft
//! cargo run --release -p pairing --example parity_v2 -- ~/projects/pairing-lab /tmp/v2ot heart-itz-draft heart-pid-draft
//! ```
//!
//! Source words come from the recipe packs (`target/recipe/{nt,ot}.recipe`,
//! or `RECIPE_NT`, `RECIPE_OT`): content flags per token (Hebrew: the lab's,
//! from MACULA's part of speech), and name flags for the second names run.
//! Lemmas are keyed by the lab's lemma strings, whose mapping to recipe lemma
//! ids is checked one to one. Links, the lab's seg file and its stems
//! (`rend.tsv`) are read as the lab read them; the priors are the Python
//! side's dump. The recipe-keyed run is the host's keying: Greek ids merged
//! by lemma, Hebrew ids as they are.

use pairing::check::{self, Carry, CheckOpts, Finding, Inputs, Verse};
use pairing::coverage::{CoverageOpts, coverage};
use pairing::fastloop::{Link, Origin, SourceWord};
use pairing::segment::{self, AffixOpts, Affixes, Unigram, UnigramOpts};
use pairing::stems::{self, StemOpts, StemVerse};
use recipe::{Recipe, VerseId};
use rustc_hash::{FxHashMap, FxHashSet};
use std::path::{Path, PathBuf};

const ALIGNERS: [(&str, &str); 3] = [
    ("eflomal", "{c}.eflomal-grow-diag-final-and.align"),
    ("comp", "{c}.comp-{gw}-gdfa+eflint.align"),
    ("head", "{c}.head-d43multi.align"),
];

fn lines(p: &Path) -> Vec<String> {
    let s = std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    s.split('\n').map(str::to_owned).collect::<Vec<_>>().split_last().map(|(_, a)| a.to_vec()).unwrap_or_default()
}

fn read_seg(p: &Path) -> FxHashMap<String, Vec<String>> {
    lines(p)
        .into_iter()
        .map(|l| {
            let (w, ms) = l.split_once('\t').unwrap_or((&l, ""));
            (w.to_owned(), ms.split_whitespace().map(str::to_owned).collect())
        })
        .collect()
}

/// Interns strings from 1; 0 stays empty.
#[derive(Default)]
struct Ids {
    ids: FxHashMap<String, u32>,
    strs: Vec<String>,
}

impl Ids {
    fn new() -> Self {
        let mut i = Self::default();
        i.id("");
        i
    }
    fn id(&mut self, s: &str) -> u32 {
        if let Some(&i) = self.ids.get(s) {
            return i;
        }
        self.strs.push(s.to_owned());
        self.ids.insert(s.to_owned(), self.strs.len() as u32 - 1);
        self.strs.len() as u32 - 1
    }
}

struct Corpus {
    keys: Vec<String>,
    lemmas: Ids,
    words: Ids,
    source: Vec<Vec<SourceWord>>,
    target: Vec<Vec<u32>>,
    /// Lemmas with a token MACULA types proper, per recipe.
    recipe_names: FxHashSet<u32>,
    /// The source keyed by recipe lemma ids, and recipe's name lemmas.
    by_recipe: Vec<Vec<SourceWord>>,
    recipe_name_ids: FxHashSet<u32>,
}

/// MACULA Hebrew id → recipe token index: recipe's tokens are MACULA's rows
/// in order, verse by verse (`org`).
fn macula_ids(lab: &Path, ot: &Recipe) -> FxHashMap<String, u32> {
    let rows = lines(&lab.join("data/raw/macula-hebrew/macula-hebrew.tsv"));
    let mut by_verse: Vec<(&str, Vec<&str>)> = Vec::new();
    for r in &rows[1..] {
        let mut f = r.split('\t');
        let (id, verse) = (f.next().expect("xml:id"), f.next().expect("ref").split('!').next().expect("ref"));
        match by_verse.last_mut() {
            Some((v, ids)) if *v == verse => ids.push(id),
            _ => by_verse.push((verse, vec![id])),
        }
    }
    let (mut out, mut off) = (FxHashMap::default(), 0);
    for (v, ids) in by_verse {
        let toks: Vec<recipe::Token> =
            VerseId::parse(v).and_then(|v| ot.verse(v)).map(|t| t.collect()).unwrap_or_default();
        if toks.len() == ids.len() {
            out.extend(ids.iter().zip(&toks).map(|(i, t)| (i.to_string(), t.index)));
        } else {
            off += 1;
        }
    }
    println!("  MACULA Hebrew → recipe: {} ids, {off} verses whose token count differs (left unmatched)", out.len());
    out
}

/// `content`: findings_v2's content flags, one 0/1 string per verse, used
/// in place of recipe's on the lab-keyed source (Hebrew).
fn load(lab: &Path, c: &str, nt: &Recipe, content: Option<&[String]>) -> Corpus {
    let d = lab.join("data/derived");
    let keys = lines(&d.join(format!("{c}.keys")));
    // an OT line is keyed in English versification; its tokens are those of one Hebrew verse
    let heb_ids =
        d.join(format!("{c}.srcids")).exists().then(|| (lines(&d.join(format!("{c}.srcids"))), macula_ids(lab, nt)));
    let src = lines(&d.join(format!("{c}.src")));
    let trg = lines(&d.join(format!("{c}.trg")));
    assert_eq!((keys.len(), src.len()), (trg.len(), trg.len()));
    let (mut lemmas, mut words) = (Ids::new(), Ids::new());
    let mut recipe_names = FxHashSet::default();
    let (mut to_recipe, mut from_recipe): (FxHashMap<u32, FxHashSet<u16>>, FxHashMap<u16, FxHashSet<u32>>) =
        Default::default();
    let (mut matched, mut unmatched) = (0, 0);
    let mut source = Vec::new();
    let mut by_recipe = Vec::new();
    let mut recipe_name_ids = FxHashSet::default();
    // The check keys on the lemma. Greek recipe ids are Strong's numbers, and
    // old Strong's numbers some inflected forms apart (εἰμί has 17), so ids
    // with the same MACULA lemma share one key: the first such id. Hebrew
    // keeps recipe's ids: there one pointed lemma is several homonyms
    // (MERGE_HEBREW=1 merges them too, to measure that).
    let merge = heb_ids.is_none() || std::env::var_os("MERGE_HEBREW").is_some();
    let mut first_of: FxHashMap<&str, u32> = FxHashMap::default();
    let key_of: Vec<u32> = (0..=u16::MAX)
        .map_while(|id| {
            nt.lemma(id).map(|l| if merge { *first_of.entry(l.lemma).or_insert(id as u32) } else { id as u32 })
        })
        .collect();
    for (n, (k, s)) in keys.iter().zip(&src).enumerate() {
        let toks: Vec<&str> = s.split_whitespace().collect();
        // lab token → recipe token. Greek: the same index when the counts agree.
        // Hebrew: through the token's MACULA id (`<c>.srcids`), since WLCM's
        // token order is not always MACULA's, and recipe keeps the article
        // MACULA implies in a prefixed preposition (לַ), which WLCM leaves out.
        let rt: Vec<Option<recipe::Token>> = match &heb_ids {
            None => {
                let rv: Vec<recipe::Token> =
                    VerseId::parse(k).and_then(|v| nt.verse(v)).map(|t| t.collect()).unwrap_or_default();
                match rv.len() == toks.len() {
                    true => rv.into_iter().map(Some).collect(),
                    false => vec![None; toks.len()],
                }
            }
            Some((ids, at)) => {
                let row: Vec<&str> = ids[n].split_whitespace().collect();
                assert_eq!(row.len(), toks.len(), "{c} line {n}: srcids");
                row.iter().map(|x| at.get(*x).and_then(|&i| nt.token(i))).collect()
            }
        };
        let ok = rt.iter().all(Option::is_some);
        if ok {
            matched += 1
        } else {
            unmatched += 1
        }
        let flags = content.map(|c| c[n].as_bytes());
        source.push(
            toks.iter()
                .enumerate()
                .map(|(i, t)| {
                    let lemma = lemmas.id(t);
                    if let (true, Some(r)) = (ok, &rt[i]) {
                        to_recipe.entry(lemma).or_default().insert(r.lemma);
                        from_recipe.entry(r.lemma).or_default().insert(lemma);
                        if r.name {
                            recipe_names.insert(lemma);
                        }
                    }
                    let content = match flags {
                        Some(f) => f[i] == b'1',
                        None => rt[i].as_ref().is_some_and(|r| r.content),
                    };
                    SourceWord { lemma, content }
                })
                .collect::<Vec<_>>(),
        );
        by_recipe.push(
            toks.iter()
                .zip(&rt)
                .map(|(t, r)| match r {
                    Some(r) => {
                        let lemma = key_of[r.lemma as usize];
                        if r.name {
                            recipe_name_ids.insert(lemma);
                        }
                        SourceWord { lemma, content: r.content }
                    }
                    None => SourceWord { lemma: 1 << 20 | lemmas.ids[*t], content: false },
                })
                .collect::<Vec<_>>(),
        );
    }
    let split = to_recipe.values().filter(|s| s.len() > 1).count();
    let merged = from_recipe.values().filter(|s| s.len() > 1).count();
    println!(
        "{c}: {} verses, {matched} with all their tokens in recipe's, {unmatched} without (no content flag where unmatched); lemma strings → recipe ids: {} lemmas, {split} map to 2+ ids, {merged} ids take 2+ strings",
        keys.len(),
        to_recipe.len()
    );
    let target = trg.iter().map(|t| t.split_whitespace().map(|w| words.id(&w.to_lowercase())).collect()).collect();
    Corpus { keys, lemmas, words, source, target, recipe_names, by_recipe, recipe_name_ids }
}

fn read_links(p: &Path) -> Vec<Vec<Link>> {
    lines(p)
        .iter()
        .map(|l| {
            l.split_whitespace()
                .map(|tok| {
                    let (pair, conf) = tok.split_once(':').unwrap_or((tok, "1"));
                    let (s, t) = pair.split_once(['-', '?']).expect("s-t");
                    Link {
                        source: s.parse().expect("s"),
                        target: t.parse().expect("t"),
                        conf: conf.parse().expect("conf"),
                        origin: Origin::Cold,
                    }
                })
                .collect()
        })
        .collect()
}

fn read_stems(p: &Path, lemmas: &Ids) -> FxHashMap<u32, String> {
    lines(p)
        .iter()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.len() == 4 && !f[3].is_empty()).then(|| (lemmas.ids.get(f[0]).copied(), f[3].to_owned()))
        })
        .filter_map(|(l, s)| Some((l?, s)))
        .collect()
}

/// The rows findings_v2 writes: type, lemma, verse, word, usual, carried, of.
fn rows(fs: &[Finding], c: &Corpus) -> Vec<String> {
    let (l, k, w) =
        (|i: u32| &c.lemmas.strs[i as usize], |u: u32| &c.keys[u as usize], |i: u32| &c.words.strs[i as usize]);
    let mut out: Vec<String> = fs
        .iter()
        .map(|f| match *f {
            Finding::NearMiss { lemma, unit, word, usual, carried, of } => {
                format!("near_miss\t{}\t{}\t{}\t{}\t{carried}\t{of}", l(lemma), k(unit), w(word), w(usual))
            }
            Finding::Missing { lemma, unit, carried, of } => {
                format!("missing\t{}\t{}\t\t\t{carried}\t{of}", l(lemma), k(unit))
            }
            Finding::Name { lemma, unit, word, usual, count, of } => {
                format!("name\t{}\t{}\t{}\t{}\t{count}\t{of}", l(lemma), k(unit), w(word), w(usual))
            }
        })
        .collect();
    out.sort();
    out
}

fn rows_recipe(fs: &[Finding]) -> Vec<String> {
    fs.iter()
        .map(|f| match f {
            Finding::NearMiss { .. } => "near_miss",
            Finding::Missing { .. } => "missing",
            Finding::Name { .. } => "name",
        })
        .map(str::to_owned)
        .collect()
}

fn counts(rs: &[String]) -> String {
    let mut c: std::collections::BTreeMap<&str, usize> = Default::default();
    for r in rs {
        *c.entry(r.split('\t').next().unwrap_or("")).or_insert(0) += 1;
    }
    c.iter().map(|(k, v)| format!("{k} {v}")).collect::<Vec<_>>().join(", ")
}

fn diff<'a>(a: &'a [String], b: &'a [String]) -> (Vec<&'a String>, Vec<&'a String>) {
    let (sa, sb): (FxHashSet<&String>, FxHashSet<&String>) = (a.iter().collect(), b.iter().collect());
    (a.iter().filter(|x| !sb.contains(x)).collect(), b.iter().filter(|x| !sa.contains(x)).collect())
}

/// The v1 crate's target words: letters, marks and digits joined across an
/// inner apostrophe or hyphen, lowercased. Its stems were found on these.
fn v1_words(text: &str) -> Vec<String> {
    fn word_char(c: char) -> bool {
        if c.is_alphanumeric() || c == '_' {
            return true;
        }
        if c.is_ascii() || c.is_whitespace() {
            return false;
        }
        !matches!(c as u32,
            0x00A0..=0x00BF | 0x00D7 | 0x00F7 | 0x037E | 0x0387 | 0x0589..=0x058A | 0x05BE | 0x05C0 | 0x05C3
            | 0x05C6 | 0x05F3..=0x05F4 | 0x060C..=0x060D | 0x061B..=0x061F | 0x066A..=0x066D | 0x06D4
            | 0x0964..=0x0965 | 0x0970 | 0x0E4F | 0x0E5A..=0x0E5B | 0x104A..=0x104F | 0x1360..=0x1368
            | 0x166D..=0x166E | 0x17D4..=0x17DA | 0x2000..=0x206F | 0x2E00..=0x2E7F | 0x3000..=0x303F
            | 0xFE30..=0xFE4F | 0xFF01..=0xFF0F | 0xFF1A..=0xFF20 | 0xFF3B..=0xFF40 | 0xFF5B..=0xFF65)
    }
    let mut out = Vec::new();
    let mut it = text.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        if !word_char(c) {
            continue;
        }
        let mut end = i + c.len_utf8();
        loop {
            match it.peek() {
                Some(&(j, d)) if word_char(d) => {
                    end = j + d.len_utf8();
                    it.next();
                }
                Some(&(_, '\'' | '’' | '-' | 'ʼ')) => {
                    let mut ahead = it.clone();
                    ahead.next();
                    if ahead.peek().is_some_and(|&(_, e)| word_char(e)) {
                        it.next();
                    } else {
                        break;
                    }
                }
                _ => break,
            }
        }
        out.push(text[i..end].to_lowercase());
    }
    out
}

/// Stems as the lab's v1 driver found them: verses with text, its words.
fn v1_stems(lab: &Path, c: &str, source: &[Vec<SourceWord>]) -> FxHashMap<u32, String> {
    let trg = lines(&lab.join(format!("data/derived/{c}.trg")));
    let mut vocab = Ids::new();
    let scope: Vec<usize> = (0..trg.len()).filter(|&i| !trg[i].trim().is_empty()).collect();
    let words: Vec<Vec<u32>> = scope.iter().map(|&i| v1_words(&trg[i]).iter().map(|w| vocab.id(w)).collect()).collect();
    let src: Vec<Vec<u32>> = scope.iter().map(|&i| source[i].iter().map(|w| w.lemma).collect()).collect();
    let content: Vec<Vec<bool>> = scope.iter().map(|&i| source[i].iter().map(|w| w.content).collect()).collect();
    let n_src = src.iter().flatten().map(|&l| l as usize + 1).max().unwrap_or(1);
    let verses: Vec<StemVerse> =
        src.iter().zip(&words).zip(&content).map(|((s, w), c)| (s.as_slice(), w.as_slice(), c.as_slice())).collect();
    let forms: Vec<&str> = vocab.strs.iter().map(String::as_str).collect();
    stems::find(&forms, &verses, n_src, StemOpts::default())
}

fn verses_of<'a>(c: &'a Corpus, links: &'a [Vec<Link>]) -> Vec<Verse<'a>> {
    (0..c.keys.len())
        .map(|i| Verse {
            key: i as u32,
            source: &c.source[i],
            words: &c.target[i],
            links: links.get(i).map_or(&[], Vec::as_slice),
        })
        .collect()
}

/// `pairing::coverage` against verse_alert.py's, ranked: same verses, same
/// order, the same share bit for bit.
fn coverage_parity(verses: &[Verse], c: &Corpus, py: &Path) -> bool {
    let ours: Vec<(String, Option<f64>)> = coverage(verses, &CoverageOpts::default())
        .iter()
        .map(|v| (c.keys[v.key as usize].clone(), v.any_link.then(|| v.share())))
        .collect();
    let theirs: Vec<(String, Option<f64>)> = lines(py)
        .iter()
        .map(|l| {
            let (k, x) = l.split_once('\t').expect("key, coverage");
            (k.to_owned(), (x != "none").then(|| x.parse().expect("coverage")))
        })
        .collect();
    let unlinked = theirs.iter().filter(|(_, x)| x.is_none()).count();
    let first = ours.iter().zip(&theirs).position(|(a, b)| a != b);
    let equal = ours.len() == theirs.len() && first.is_none();
    println!(
        "    coverage: python {} verses ({unlinked} with no link), rust {}, {}",
        theirs.len(),
        ours.len(),
        match (equal, first) {
            (true, _) => "equal in order".to_owned(),
            (false, Some(i)) => format!("DIFFER at rank {i}: rust {:?}, python {:?}", ours[i], theirs[i]),
            (false, None) => "DIFFER in length".to_owned(),
        }
    );
    equal
}

fn agreement(ours: &FxHashMap<String, Vec<String>>, lab: &FxHashMap<String, Vec<String>>) -> String {
    let same = lab.iter().filter(|(w, ms)| ours.get(*w).is_some_and(|o| o == *ms)).count();
    format!("{same}/{} words identical ({:.1}%)", lab.len(), 100.0 * same as f64 / lab.len().max(1) as f64)
}

/// Unigram at the lab's vocabulary (Morfessor's distinct morphs) ∪ affixes
/// from eflomal links, each against the lab's files; the union as pieces.
fn own_segmenter(
    d: &Path,
    c: &str,
    corpus: &Corpus,
    lab_seg: &FxHashMap<String, Vec<String>>,
    opts: &CheckOpts,
) -> Vec<Vec<String>> {
    let forms: Vec<&str> = corpus.words.strs.iter().map(String::as_str).collect();
    let morf = read_seg(&d.join(format!("morph/{c}.seg.tsv")));
    let vocab = morf.values().flatten().collect::<FxHashSet<_>>().len();
    let mut types: Vec<&str> = corpus.words.strs[1..].iter().map(String::as_str).collect();
    types.sort_unstable();
    let t0 = std::time::Instant::now();
    let uni = Unigram::train(&types, UnigramOpts { vocab, ..UnigramOpts::default() });
    let t_uni = t0.elapsed().as_secs_f64();
    let eflinks = read_links(&d.join(format!("{c}.eflomal-grow-diag-final-and.align")));
    let linked = check::linked_forms(&verses_of(corpus, &eflinks), forms.len(), opts);
    let mut lemma_order: Vec<&u32> = linked.keys().collect();
    lemma_order.sort_unstable();
    let aff =
        Affixes::learn(lemma_order.iter().map(|l| linked[*l].iter().map(|&w| forms[w as usize])), AffixOpts::default());
    let (mut own_uni, mut own_aff, mut own_union) = (FxHashMap::default(), FxHashMap::default(), FxHashMap::default());
    for w in &types {
        let (u, a) = (uni.segment(w), aff.segment(w));
        own_union.insert(w.to_string(), segment::union(&u, &a));
        own_uni.insert(w.to_string(), u);
        own_aff.insert(w.to_string(), a);
    }
    println!(
        "  segmenter: Unigram {} pieces in {t_uni:.1}s, unigram {}; affixes ({} prefixes, {} suffixes) {}; union {}",
        uni.len(),
        agreement(&own_uni, &read_seg(&d.join(format!("morph/{c}-unigram.seg.tsv")))),
        aff.prefixes.len(),
        aff.suffixes.len(),
        agreement(&own_aff, &read_seg(&d.join(format!("morph/{c}-align.seg.tsv")))),
        agreement(&own_union, lab_seg),
    );
    corpus.words.strs.iter().map(|w| own_union.get(w).cloned().unwrap_or_default()).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (lab, dump) = (PathBuf::from(&args[1]), PathBuf::from(&args[2]));
    let read = |var: &str, name: &str| {
        let p = std::env::var(var)
            .map(PathBuf::from)
            .unwrap_or_else(|_| Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/recipe").join(name));
        std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
    };
    let (nt_bytes, ot_bytes) = (read("RECIPE_NT", "nt.recipe"), read("RECIPE_OT", "ot.recipe"));
    let (nt, ot) = (Recipe::open(&nt_bytes).expect("NT pack"), Recipe::open(&ot_bytes).expect("OT pack"));
    let mut all_equal = true;
    for c in &args[3..] {
        let d = lab.join("data/derived");
        // Hebrew: the lab has no segmentation of the OT drafts, so stems without pieces
        let hebrew = d.join(format!("{c}.srcids")).exists();
        let opts = match hebrew {
            true => CheckOpts { carry: Carry::Stem, ..CheckOpts::default() },
            false => CheckOpts::default(),
        };
        let py_content = lines(&dump.join(c).join("content.txt"));
        let corpus = load(&lab, c, if hebrew { &ot } else { &nt }, hebrew.then_some(py_content.as_slice()));
        let key_of: FxHashMap<&str, u32> =
            corpus.keys.iter().enumerate().map(|(i, k)| (k.as_str(), i as u32)).collect();
        let pair = |l: &str, v: &str| Some((*corpus.lemmas.ids.get(l)?, *key_of.get(v)?));
        let gw: FxHashSet<(u32, u32)> = lines(&dump.join("gw.tsv"))
            .iter()
            .filter_map(|l| l.split_once('\t').and_then(|(a, b)| pair(a, b)))
            .collect();
        let others: FxHashMap<(u32, u32), (u32, u32)> = lines(&dump.join("mp.tsv"))
            .iter()
            .filter_map(|l| {
                let f: Vec<&str> = l.split('\t').collect();
                Some((pair(f[0], f[1])?, (f[2].parse().ok()?, f[3].parse().ok()?)))
            })
            .collect();
        let names: FxHashSet<u32> = lines(&dump.join(c).join("names.txt"))
            .iter()
            .filter_map(|l| corpus.lemmas.ids.get(l.as_str()).copied())
            .collect();
        // recipe's content flags against findings_v2's, on the tokens matched to recipe's
        let (mut content_diff, mut content_of) = (0, 0);
        for (r, p) in corpus.by_recipe.iter().zip(&py_content) {
            for (w, f) in r.iter().zip(p.bytes()).filter(|(w, _)| w.lemma < 1 << 20) {
                content_of += 1;
                content_diff += usize::from(w.content != (f == b'1'));
            }
        }
        let (only_py, only_recipe) =
            (names.difference(&corpus.recipe_names).count(), corpus.recipe_names.difference(&names).count());
        println!(
            "  recipe's content flags differ from findings_v2's on {content_diff} of {content_of} matched tokens; names: findings_v2 {}, recipe {} ({only_py} only findings_v2's, {only_recipe} only recipe's)",
            names.len(),
            corpus.recipe_names.len()
        );
        let forms: Vec<&str> = corpus.words.strs.iter().map(String::as_str).collect();
        let lab_seg = match hebrew {
            true => FxHashMap::default(),
            false => read_seg(&d.join(format!("morph/{c}-uniaff.seg.tsv"))),
        };
        let pieces_of = |seg: &FxHashMap<String, Vec<String>>| -> Vec<Vec<String>> {
            corpus.words.strs.iter().map(|w| seg.get(w).cloned().unwrap_or_default()).collect()
        };
        let lab_pieces = pieces_of(&lab_seg);

        let own_pieces = if hebrew { Vec::new() } else { own_segmenter(&d, c, &corpus, &lab_seg, &opts) };
        let py_flagged: Vec<Vec<SourceWord>> = corpus
            .by_recipe
            .iter()
            .zip(&py_content)
            .map(|(r, p)| r.iter().zip(p.bytes()).map(|(w, f)| SourceWord { content: f == b'1', ..*w }).collect())
            .collect();
        let own_stems_all = v1_stems(&lab, c, &corpus.source);
        let recipe_stems = v1_stems(&lab, c, &corpus.by_recipe);
        // a prior on (lab lemma, verse) is on the recipe lemmas of that verse's tokens with the lab lemma
        let to_recipe = |pairs: &mut dyn Iterator<Item = (u32, u32)>| -> Vec<((u32, u32), (u32, u32))> {
            pairs
                .flat_map(|(l, v)| {
                    let (lab_src, rec) = (&corpus.source[v as usize], &corpus.by_recipe[v as usize]);
                    let mut ids: Vec<u32> =
                        lab_src.iter().zip(rec).filter(|(a, _)| a.lemma == l).map(|(_, b)| b.lemma).collect();
                    ids.sort_unstable();
                    ids.dedup();
                    ids.into_iter().map(move |r| ((l, v), (r, v)))
                })
                .collect()
        };
        let gw_r: FxHashSet<(u32, u32)> = to_recipe(&mut gw.iter().copied()).into_iter().map(|(_, r)| r).collect();
        let others_r: FxHashMap<(u32, u32), (u32, u32)> =
            to_recipe(&mut others.keys().copied()).into_iter().map(|(k, r)| (r, others[&k])).collect();

        for (a, pat) in ALIGNERS {
            // the composition goes through the gateway: the ULB, or the Spanish ULB for the OT
            let lp = d.join(pat.replace("{c}", c).replace("{gw}", if hebrew { "es419ot" } else { "ulb" }));
            let py_path = dump.join(c).join(format!("{a}.tsv"));
            if !py_path.exists() {
                continue;
            }
            let links = read_links(&lp);
            let verses = verses_of(&corpus, &links);
            let st = read_stems(&d.join(format!("heart/findings/{c}/full-on-best/{a}.rend.tsv")), &corpus.lemmas);
            let inp = Inputs {
                forms: &forms,
                stems: &st,
                pieces: &lab_pieces,
                names: &names,
                gateway_lacks: &gw,
                others: &others,
            };
            let t0 = std::time::Instant::now();
            let ours = rows(&check::check(&verses, &inp, &opts), &corpus);
            let secs = t0.elapsed().as_secs_f64();
            let mut py = lines(&py_path);
            py.sort();
            let (only_ours, only_py) = diff(&ours, &py);
            let equal = ours == py;
            all_equal &= equal;
            println!(
                "  {a}: python {} [{}], rust {} in {secs:.2}s, {}",
                py.len(),
                counts(&py),
                ours.len(),
                if equal {
                    "equal".to_owned()
                } else {
                    format!("DIFFER: only rust {only_ours:?}, only python {only_py:?}")
                }
            );
            let cov_equal = coverage_parity(&verses, &corpus, &dump.join(c).join(format!("{a}.cov.tsv")));
            all_equal &= cov_equal;
            // stems: ours (v1's words, restricted to the lemmas the file lists) against the file
            let same = st.iter().filter(|(l, s)| own_stems_all.get(l) == Some(s)).count();
            let own_st: FxHashMap<u32, String> =
                own_stems_all.iter().filter(|(l, _)| st.contains_key(l)).map(|(l, s)| (*l, s.clone())).collect();
            let variants: [(&str, Inputs); 4] = [
                ("recipe's names", Inputs { names: &corpus.recipe_names, ..inp }),
                ("own pieces", Inputs { pieces: &own_pieces, ..inp }),
                ("own stems", Inputs { stems: &own_st, ..inp }),
                ("own stems on every lemma", Inputs { stems: &own_stems_all, ..inp }),
            ];
            let mut moved = Vec::new();
            for (what, v) in variants {
                let r = rows(&check::check(&verses, &v, &opts), &corpus);
                let (x, y) = diff(&r, &ours);
                moved.push(format!("{what}: [{}] (+{} −{})", counts(&r), x.len(), y.len()));
            }
            println!("    stems {same}/{} as the lab's; {}", st.len(), moved.join("; "));
            // keyed on recipe's lemma ids: own stems (on lemmas with a confident link), own pieces, recipe's names
            let rverses: Vec<Verse> = (0..corpus.keys.len())
                .map(|i| Verse {
                    key: i as u32,
                    source: &corpus.by_recipe[i],
                    words: &corpus.target[i],
                    links: &links[i],
                })
                .collect();
            let sure = check::linked_forms(&rverses, forms.len(), &opts);
            let rst: FxHashMap<u32, String> =
                recipe_stems.iter().filter(|(l, _)| sure.contains_key(l)).map(|(l, s)| (*l, s.clone())).collect();
            let rinp = Inputs {
                stems: &rst,
                pieces: &own_pieces,
                names: &corpus.recipe_name_ids,
                gateway_lacks: &gw_r,
                others: &others_r,
                ..inp
            };
            let rf = check::check(&rverses, &rinp, &opts);
            let units = |fs: &[Finding]| -> FxHashSet<(u8, u32)> {
                fs.iter()
                    .map(|f| match *f {
                        Finding::NearMiss { unit, .. } => (0, unit),
                        Finding::Missing { unit, .. } => (1, unit),
                        Finding::Name { unit, .. } => (2, unit),
                    })
                    .collect()
            };
            let lab_units = units(&check::check(&verses, &inp, &opts));
            let r_units = units(&rf);
            // the same with findings_v2's content flags: what recipe's flags move
            let pverses: Vec<Verse> =
                rverses.iter().zip(&py_flagged).map(|(v, s)| Verse { source: s.as_slice(), ..*v }).collect();
            let p_units = units(&check::check(&pverses, &rinp, &opts));
            println!(
                "    recipe-keyed, all own: [{}]; (kind, verse) pairs shared with the lab-keyed run {}/{} (lab-keyed {}); with findings_v2's content flags {}/{}",
                counts(&rows_recipe(&rf)),
                r_units.intersection(&lab_units).count(),
                r_units.len(),
                lab_units.len(),
                p_units.intersection(&lab_units).count(),
                p_units.len(),
            );
        }
    }
    println!("{}", if all_equal { "ALL EQUAL" } else { "NOT ALL EQUAL" });
}
