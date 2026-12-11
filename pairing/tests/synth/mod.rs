//! A planted parallel text for tests: each source lemma has one or two target
//! forms, verses keep source order with some neighbours swapped, and function
//! words with no source come and go. Seeded xorshift, so every run and every
//! target gets the same text.

#![allow(dead_code)]

use pairing::SourceWord;

pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

pub struct Verse {
    pub key: u32,
    pub source: Vec<SourceWord>,
    pub target: String,
}

/// The form a lemma takes, `variant` 0 or 1.
pub fn form(lemma: u32, variant: u64) -> String {
    if variant == 0 { format!("w{lemma}") } else { format!("w{lemma}s") }
}

pub fn corpus(verses: usize, lemmas: u64, seed: u64) -> Vec<Verse> {
    let mut r = Rng(seed);
    (0..verses)
        .map(|k| {
            let len = 4 + r.below(14) as usize;
            // Zipf-like: small lemma ids are common.
            let src: Vec<u32> = (0..len)
                .map(|_| {
                    let a = r.below(lemmas) + 1;
                    let b = r.below(lemmas) + 1;
                    a.min(b) as u32
                })
                .collect();
            let mut words: Vec<String> = src.iter().map(|&l| form(l, if l % 3 == 0 { r.below(2) } else { 0 })).collect();
            for i in 1..words.len() {
                if r.below(6) == 0 {
                    words.swap(i - 1, i);
                }
            }
            if r.below(2) == 0 {
                let at = r.below(words.len() as u64 + 1) as usize;
                words.insert(at, ["na", "ya", "ku"][r.below(3) as usize].to_owned());
            }
            Verse {
                key: k as u32,
                source: src.iter().enumerate().map(|(i, &lemma)| SourceWord { id: i as u32, lemma, content: lemma > 5 }).collect(),
                target: words.join(" "),
            }
        })
        .collect()
}

/// `n` words of a verse replaced by forms of random lemmas.
pub fn edit(v: &str, n: usize, lemmas: u64, r: &mut Rng) -> String {
    let mut words: Vec<String> = v.split(' ').map(str::to_owned).collect();
    for _ in 0..n {
        let i = r.below(words.len() as u64) as usize;
        words[i] = form(r.below(lemmas) as u32 + 1, 0);
    }
    words.join(" ")
}

/// The planted text's fast loop after a fixed build and 40 saves.
pub fn edited() -> (Vec<Verse>, pairing::FastLoop) {
    edited_with(pairing::Opts::default())
}

pub fn edited_with(opts: pairing::Opts) -> (Vec<Verse>, pairing::FastLoop) {
    let text = corpus(400, 300, 7);
    let inputs: Vec<pairing::UnitInput> =
        text.iter().map(|v| pairing::UnitInput { key: v.key, source: &v.source, target: &v.target, pinned: &[] }).collect();
    let mut fl = pairing::FastLoop::build(&inputs, opts);
    let mut r = Rng(11);
    for _ in 0..40 {
        let v = &text[r.below(text.len() as u64) as usize];
        let t = edit(&v.target, 2, 300, &mut r);
        fl.update(&pairing::UnitInput { key: v.key, source: &v.source, target: &t, pinned: &[] });
    }
    (text, fl)
}

/// FNV-1a over 64-bit words.
pub struct Fnv(pub u64);

impl Fnv {
    pub fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
    pub fn eat(&mut self, x: u64) {
        for b in x.to_le_bytes() {
            self.0 ^= b as u64;
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }
}

/// Every link and confidence bit after a fixed build and 40 saves, as one
/// FNV-1a digest: the same on every target.
pub fn digest() -> u64 {
    links_digest(&edited().1)
}

/// The same with `Opts::model2_posterior()`: the plain HMM, Model 2's
/// posterior start and posterior fills.
pub fn digest_model2_posterior() -> u64 {
    links_digest(&edited_with(pairing::Opts::model2_posterior()).1)
}

fn links_digest(fl: &pairing::FastLoop) -> u64 {
    // (key, source, target, conf bits) in key order
    let mut h = Fnv::new();
    let mut units: Vec<&pairing::Unit> = fl.units().collect();
    units.sort_by_key(|u| u.key);
    for u in units {
        for l in &u.links {
            h.eat(((u.key as u64) << 32) | ((l.source as u64) << 16) | l.target as u64);
            h.eat(l.conf.to_bits() as u64);
        }
    }
    h.0
}

/// The check on the `Opts::model2_posterior()` loop's links (kept so the
/// check's digest does not move with the aligner's), with this crate's stems
/// and pieces (Unigram united with affixes): every finding and every piece,
/// digested.
pub fn check_digest() -> u64 {
    use pairing::check::{self, CheckOpts, Inputs, Verse as CheckVerse};
    use pairing::segment::{self, AffixOpts, Affixes, Unigram, UnigramOpts};
    use rustc_hash::{FxHashMap, FxHashSet};
    let (text, mut fl) = edited_with(pairing::Opts::model2_posterior());
    // a typo in every 25th verse: the third letter of a 4-letter form becomes another
    for v in text.iter().step_by(25) {
        let typo = (b'a' + (v.key % 26) as u8) as char;
        let words: Vec<String> = v
            .target
            .split(' ')
            .enumerate()
            .map(|(i, w)| if i == 1 && w.len() >= 4 { format!("{}{typo}{}", &w[..2], &w[3..]) } else { w.to_owned() })
            .collect();
        fl.update(&pairing::UnitInput { key: v.key, source: &v.source, target: &words.join(" "), pinned: &[] });
    }
    let forms: Vec<&str> = (0..fl.vocab.len() as u32).map(|w| fl.vocab.word(w)).collect();
    let mut units: Vec<&pairing::Unit> = fl.units().collect();
    units.sort_by_key(|u| u.key);
    let verses: Vec<CheckVerse> =
        units.iter().map(|u| CheckVerse { key: u.key, source: &u.source, words: &u.words, links: &u.links }).collect();
    let src: Vec<Vec<u32>> = units.iter().map(|u| u.source.iter().map(|w| w.lemma).collect()).collect();
    let content: Vec<Vec<bool>> = units.iter().map(|u| u.source.iter().map(|w| w.content).collect()).collect();
    let sv: Vec<pairing::stems::StemVerse> =
        units.iter().enumerate().map(|(i, u)| (src[i].as_slice(), u.words.as_slice(), content[i].as_slice())).collect();
    let stems = pairing::stems::find(&forms, &sv, 301, pairing::stems::StemOpts::default());
    let o = CheckOpts::default();
    let types: Vec<&str> = forms[1..].to_vec();
    let uni = Unigram::train(&types, UnigramOpts { vocab: 120, ..UnigramOpts::default() });
    let linked = check::linked_forms(&verses, forms.len(), &o);
    let mut lemmas: Vec<&u32> = linked.keys().collect();
    lemmas.sort_unstable();
    let aff = Affixes::learn(
        lemmas.iter().map(|l| {
            let mut f: Vec<&str> = linked[*l].iter().map(|&w| forms[w as usize]).collect();
            f.sort_unstable();
            f
        }),
        AffixOpts { min_lemmas: 2, stem: 2, ..AffixOpts::default() },
    );
    let pieces: Vec<Vec<String>> = forms.iter().map(|w| segment::union(&uni.segment(w), &aff.segment(w))).collect();
    let names: FxHashSet<u32> = (1..=300).filter(|l| l % 7 == 0).collect();
    let gw: FxHashSet<(u32, u32)> = units
        .iter()
        .flat_map(|u| u.source.iter().map(move |w| (w.lemma, u.key)))
        .filter(|(l, k)| (l + k) % 5 == 0)
        .collect();
    let others: FxHashMap<(u32, u32), (u32, u32)> = units
        .iter()
        .flat_map(|u| u.source.iter().map(move |w| ((w.lemma, u.key), ((w.lemma + u.key) % 4, 4))))
        .collect();
    let inp = Inputs { forms: &forms, stems: &stems, pieces: &pieces, names: &names, gateway_lacks: &gw, others: &others };
    let findings = check::check(&verses, &inp, &o);
    let mut h = Fnv::new();
    for p in pieces.iter().flatten() {
        for b in p.bytes() {
            h.eat(b as u64);
        }
        h.eat(u64::MAX);
    }
    for (l, s) in {
        let mut v: Vec<_> = stems.iter().collect();
        v.sort_unstable();
        v
    } {
        h.eat(*l as u64);
        for b in s.bytes() {
            h.eat(b as u64);
        }
    }
    for f in &findings {
        let (kind, a, b, c, d, e, g) = match *f {
            pairing::Finding::NearMiss { lemma, unit, word, usual, carried, of } => (0, lemma, unit, word, usual, carried, of),
            pairing::Finding::Missing { lemma, unit, carried, of } => (1, lemma, unit, 0, 0, carried, of),
            pairing::Finding::Name { lemma, unit, word, usual, count, of } => (2, lemma, unit, word, usual, count, of),
        };
        for x in [kind, a, b, c, d, e, g] {
            h.eat(x as u64);
        }
    }
    h.eat(findings.len() as u64);
    let ranked = pairing::coverage(&verses, &pairing::CoverageOpts::default());
    for c in &ranked {
        for x in [c.key, c.linked, c.content, c.any_link as u32] {
            h.eat(x as u64);
        }
    }
    h.eat(ranked.len() as u64);
    h.0
}
