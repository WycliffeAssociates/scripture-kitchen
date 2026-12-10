//! `sous --typos` scans each frequent word's one-edit neighbourhood for rare
//! words. It shipped scanning each rare word's neighbourhood for frequent
//! words instead; edit distance is symmetric, so both must give the same
//! groups. This holds them equal over the committed 8-corpus tier, under the
//! default config and with every filter off.

use rayon::prelude::*;
use sous_core::typos::{
    TypoConfig, WordCounts, WordEntry, typo_candidates, typo_candidates_from_rare_side,
};
use sous_core::words::{Form, for_each_word};

const TIER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../corpora/");
const FILES: [&str; 8] = [
    "WA-en-ulb.txt",
    "amh.txt",
    "francl.txt",
    "grcsr.txt",
    "hin2017.txt",
    "nya.txt",
    "spaRV1909.txt",
    "swhulb.txt",
];

fn word_counts(raw: &str) -> WordCounts {
    let mut slots = rustc_hash::FxHashMap::<String, usize>::default();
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

#[test]
fn both_scan_directions_give_the_same_groups_on_the_tier() {
    let unfiltered = TypoConfig {
        min_scalars: 0,
        skip_title: false,
        shared_first: false,
        ..TypoConfig::default()
    };
    FILES.par_iter().for_each(|file| {
        let raw = std::fs::read_to_string(format!("{TIER}{file}")).expect("tier corpus");
        let words = word_counts(&raw);
        for config in [TypoConfig::default(), unfiltered] {
            let from_frequent = typo_candidates(&words, &config);
            assert!(!from_frequent.is_empty(), "{file}: no groups at all");
            assert_eq!(
                from_frequent,
                typo_candidates_from_rare_side(&words, &config),
                "{file} {config:?}"
            );
        }
    });
}
