//! Before/after timing for `sous --typos`' scan direction over the 8-corpus
//! tier: each rare word's neighbourhood looked up among frequent words (the
//! shipped route until 0.1.29) against each frequent word's neighbourhood
//! looked up among rare words (now). Default `TypoConfig`; the word table is
//! built the way the CLI builds it, outside the timed region.
//!
//! ```text
//! cargo run -p sous-core --release --example typo_directions
//! corpus      words   rare  frequent  alphabet  variants rare→  variants freq→  serial before  after  parallel before  after
//! ```

use std::time::{Duration, Instant};

use rayon::prelude::*;
use rustc_hash::FxHashMap;
use sous_core::typos::{
    TypoConfig, WordCounts, WordEntry, WordIndex, alphabet_of, frequent_word_candidates,
    is_frequent_target, is_rare_candidate, rare_word_candidates,
};
use sous_core::words::{Form, for_each_word};

const CORPORA: [&str; 8] = [
    "WA-en-ulb",
    "amh",
    "francl",
    "grcsr",
    "hin2017",
    "nya",
    "spaRV1909",
    "swhulb",
];
const RUNS: usize = 5;

fn word_counts(raw: &str) -> WordCounts {
    let mut slots = FxHashMap::<String, usize>::default();
    let mut words: Vec<WordEntry> = Vec::new();
    for text in raw
        .lines()
        .filter_map(|line| line.split_once('\t').map(|(_, t)| t))
    {
        for_each_word(text, &[], |occurrence| {
            let folded: String = text[occurrence.from as usize..occurrence.to as usize]
                .chars()
                .map(|scalar| scalar.to_lowercase().next().unwrap_or(scalar))
                .collect();
            let slot = *slots.entry(folded.clone()).or_insert_with(|| {
                words.push(WordEntry {
                    text: folded,
                    count: 0,
                    title_seen: false,
                    refs: Vec::new(),
                });
                words.len() - 1
            });
            words[slot].count += 1;
            words[slot].title_seen |= occurrence.form == Form::Title;
        });
    }
    WordCounts { words }
}

/// One-edit neighbourhood size over an alphabet of `a`, before filters.
fn variants(word: &str, a: usize) -> usize {
    let n = word.chars().count();
    n + (n + 1) * a + n * a.saturating_sub(1) + n.saturating_sub(1)
}

/// Median of `RUNS` timings of `f`, in milliseconds.
fn median_ms(mut f: impl FnMut() -> usize) -> (f64, usize) {
    let mut times: Vec<Duration> = Vec::new();
    let mut pairs = 0;
    for _ in 0..RUNS {
        let started = Instant::now();
        pairs = f();
        times.push(started.elapsed());
    }
    times.sort();
    (times[RUNS / 2].as_secs_f64() * 1000.0, pairs)
}

fn main() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../corpora/");
    let config = TypoConfig::default();
    println!(
        "| corpus | words | rare | frequent | alphabet | variants before | variants after | pairs | serial before ms | serial after ms | parallel before ms | parallel after ms |"
    );
    println!("|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|");
    for name in CORPORA {
        let raw = std::fs::read_to_string(format!("{dir}{name}.txt")).expect("tier corpus");
        let words = word_counts(&raw);
        let alphabet = alphabet_of(&words);
        let index = WordIndex::build(&words);
        let rare: Vec<&WordEntry> = words
            .words
            .iter()
            .filter(|w| is_rare_candidate(w, &config))
            .collect();
        let frequent: Vec<&WordEntry> = words
            .words
            .iter()
            .filter(|w| is_frequent_target(w, &config))
            .collect();
        let a = alphabet.len();
        let before_variants: usize = rare.iter().map(|w| variants(&w.text, a)).sum();
        let after_variants: usize = frequent.iter().map(|w| variants(&w.text, a)).sum();

        let before =
            |w: &&WordEntry| rare_word_candidates(w, &words, &index, &alphabet, &config).len();
        let after =
            |w: &&WordEntry| frequent_word_candidates(w, &words, &index, &alphabet, &config).len();
        let (serial_before, pairs_before) = median_ms(|| rare.iter().map(before).sum());
        let (serial_after, pairs_after) = median_ms(|| frequent.iter().map(after).sum());
        let (parallel_before, _) = median_ms(|| rare.par_iter().map(before).sum());
        let (parallel_after, _) = median_ms(|| frequent.par_iter().map(after).sum());
        assert_eq!(
            pairs_before, pairs_after,
            "{name}: the two directions disagree"
        );

        println!(
            "| {name} | {} | {} | {} | {a} | {before_variants} | {after_variants} | {pairs_after} | {serial_before:.1} | {serial_after:.2} | {parallel_before:.1} | {parallel_after:.2} |",
            words.words.len(),
            rare.len(),
            frequent.len(),
        );
    }
}
