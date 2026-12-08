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
                source: src.iter().map(|&lemma| SourceWord { lemma, content: lemma > 5 }).collect(),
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

/// Every link and confidence bit after a fixed build and 40 saves, as one
/// FNV-1a digest: the same on every target.
pub fn digest() -> u64 {
    let text = corpus(400, 300, 7);
    let inputs: Vec<pairing::UnitInput> =
        text.iter().map(|v| pairing::UnitInput { key: v.key, source: &v.source, target: &v.target, pinned: &[] }).collect();
    let mut fl = pairing::FastLoop::build(&inputs, pairing::Opts::default());
    let mut r = Rng(11);
    for _ in 0..40 {
        let v = &text[r.below(text.len() as u64) as usize];
        let t = edit(&v.target, 2, 300, &mut r);
        fl.update(&pairing::UnitInput { key: v.key, source: &v.source, target: &t, pinned: &[] });
    }
    // FNV-1a over (key, source, target, conf bits) in key order.
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mut eat = |x: u64| {
        for b in x.to_le_bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    let mut units: Vec<&pairing::Unit> = fl.units().collect();
    units.sort_by_key(|u| u.key);
    for u in units {
        for l in &u.links {
            eat(((u.key as u64) << 32) | ((l.source as u64) << 16) | l.target as u64);
            eat(l.conf.to_bits() as u64);
        }
    }
    h
}
