//! ```text
//! nt.recipe + greek_nt.src (PSRC0001)  →  "PSRC parity: 5441 lemma strings, 7939 verse ids, 7940 verse starts … agree"
//! ```
//!
//! PSRC0001: magic, u32 lemmas, verses, words, string bytes; u32 × (lemmas + 1)
//! string offsets; strings; u32 verse ids; u32 × (verses + 1) starts;
//! (u16 lemma, u8 flags) × words.

use std::path::Path;

use recipe::Recipe;
use unicode_normalization::UnicodeNormalization;

fn u32_at(b: &[u8], at: usize) -> usize {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as usize
}

pub fn compare(pack: &Path, src: &Path) -> Result<(), String> {
    let bytes = std::fs::read(pack).map_err(|e| format!("{}: {e}", pack.display()))?;
    let p = std::fs::read(src).map_err(|e| format!("{}: {e}", src.display()))?;
    let pack = Recipe::open(&bytes).map_err(|e| e.to_string())?;
    if p.len() < 24 || &p[..8] != b"PSRC0001" {
        return Err("not a PSRC0001 file".to_owned());
    }
    let (lemmas, verses, words, string_bytes) = (
        u32_at(&p, 8),
        u32_at(&p, 12),
        u32_at(&p, 16),
        u32_at(&p, 20),
    );
    let offsets = 24;
    let strings = offsets + 4 * (lemmas + 1);
    let ids = strings + string_bytes;
    let starts = ids + 4 * verses;
    let tokens = starts + 4 * (verses + 1);
    if p.len() != tokens + 3 * words {
        return Err("PSRC0001 sections do not add up".to_owned());
    }
    let m = pack.meta();
    let mut problems = Vec::new();
    if (m.lemmas, m.verses, m.tokens) != (lemmas, verses, words) {
        problems.push(format!(
            "counts: pack {} lemmas {} verses {} tokens; PSRC {lemmas} {verses} {words}",
            m.lemmas, m.verses, m.tokens
        ));
    }
    for id in 0..lemmas.min(m.lemmas) {
        let text =
            &p[strings + u32_at(&p, offsets + 4 * id)..strings + u32_at(&p, offsets + 4 * id + 4)];
        let ours = pack
            .lemma(id as u16)
            .map(|l| {
                if id == 0 {
                    String::new()
                } else {
                    format!("{}\t{}\t{}", l.strong, l.gloss, l.lemma)
                }
            })
            .unwrap_or_default();
        let theirs: String = String::from_utf8_lossy(text).nfc().collect();
        if ours != theirs {
            problems.push(format!(
                "lemma {id}: pack {ours:?}; PSRC {theirs:?}"
            ));
        }
    }
    for (at, id) in pack.verse_ids().enumerate().take(verses) {
        if id.get() as usize != u32_at(&p, ids + 4 * at) {
            problems.push(format!(
                "verse {at}: pack {id}; PSRC id {}",
                u32_at(&p, ids + 4 * at)
            ));
        }
    }
    let mut first = Vec::with_capacity(verses + 1);
    first.extend(pack.verse_ids().take(verses).map(|id| {
        pack.verse(id)
            .and_then(|mut t| t.next())
            .map_or(m.tokens, |t| t.index as usize)
    }));
    first.push(m.tokens);
    for (at, ours) in first.iter().enumerate().take(verses + 1) {
        let theirs = u32_at(&p, starts + 4 * at);
        if *ours != theirs {
            problems.push(format!("start {at}: pack {ours}; PSRC {theirs}"));
        }
    }
    let mut dropped: std::collections::BTreeMap<u16, usize> = Default::default();
    for w in 0..words.min(m.tokens) {
        let token = pack.token(w as u32).expect("in range");
        let lemma = u16::from_le_bytes([p[tokens + 3 * w], p[tokens + 3 * w + 1]]);
        let content = p[tokens + 3 * w + 2] & 1 == 1;
        if token.lemma == lemma && content && !token.content {
            *dropped.entry(lemma).or_insert(0) += 1;
            continue;
        }
        if (token.lemma, token.content) != (lemma, content) {
            problems.push(format!(
                "token {w}: pack lemma {} content {}; PSRC {lemma} {content}",
                token.lemma, token.content
            ));
        }
    }
    if problems.is_empty() {
        let total: usize = dropped.values().sum();
        println!(
            "PSRC parity: {lemmas} lemma strings (NFC), {verses} verse ids, {} verse starts \
             (the last the token count) and {words} token lemmas agree; content flags agree \
             but for {total} tokens PSRC counts as content and recipe does not (negation, \
             affirmation):",
            verses + 1
        );
        let mut top: Vec<(&u16, &usize)> = dropped.iter().collect();
        top.sort_by_key(|(id, n)| (std::cmp::Reverse(**n), **id));
        for (id, n) in top.into_iter().take(12) {
            if let Some(l) = pack.lemma(*id) {
                println!("    {n:>5}  {} {} ({})", l.strong, l.lemma, l.gloss);
            }
        }
        return Ok(());
    }
    for problem in problems.iter().take(20) {
        eprintln!("{problem}");
    }
    Err(format!("PSRC parity: {} differences", problems.len()))
}
