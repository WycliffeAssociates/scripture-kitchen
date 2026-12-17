//! ```text
//! cargo run --release -p recipe --example lemma_keys -- target/recipe/nt.recipe target/recipe/ot.recipe
//!   nt.recipe None: 5440 lemmas, 5337 keys, 58 keys hold 161 ids
//!   nt.recipe Key: 5440 lemmas, 5328 keys, 65 keys hold 177 ids
//!     9 keys join two or more spellings:
//!       3186 Γάζα 1048 "Gaza" group 3186 | 3189 γάζα 1047 "treasury" group 3189
//!       1678 στέφανος 4735 "crown" group 1678 | 3101 Στέφανος 4736 "stephen" group 3101
//!       …                                             every one a capital: a name and a word
//!   nt.recipe Loose: 5440 lemmas, 5317 keys, 74 keys hold 197 ids
//!   ot.recipe None: 9370 lemmas, 7993 keys, 1049 keys hold 2426 ids
//!   ot.recipe Key:  the same: MACULA's Hebrew lemmas are NFC, with no cantillation
//!   ot.recipe Loose: 9370 lemmas, 6243 keys, 1682 keys hold 4809 ids
//! ```
//!
//! Every lemma of a pack folded at each `Fold`, how many keys hold more than one id (at `None`,
//! MACULA's own same-spelling ids), and at `Key` the keys that join different spellings: two
//! MACULA lemmas the fold calls one.

use recipe::{Fold, Recipe, fold_lemma};

fn main() {
    for path in std::env::args().skip(1) {
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let pack = Recipe::open(&bytes).unwrap();
        let lemmas = pack.meta().lemmas as u16;
        let name = path.rsplit('/').next().unwrap_or(&path);
        for fold in [Fold::None, Fold::Key, Fold::Loose] {
            let mut keys: Vec<(String, u16)> = (1..lemmas)
                .map(|id| {
                    (
                        fold_lemma(pack.lemma(id).unwrap().lemma, fold).into_owned(),
                        id,
                    )
                })
                .collect();
            keys.sort();
            let mut shared: Vec<(&str, Vec<u16>)> = Vec::new();
            let mut distinct = 0;
            for (i, (key, id)) in keys.iter().enumerate() {
                if i > 0 && keys[i - 1].0 == *key {
                    let last = shared.last_mut().filter(|(k, _)| k == key);
                    match last {
                        Some((_, ids)) => ids.push(*id),
                        None => shared.push((key, vec![keys[i - 1].1, *id])),
                    }
                } else {
                    distinct += 1;
                }
            }
            let ids: usize = shared.iter().map(|(_, ids)| ids.len()).sum();
            println!(
                "{name} {fold:?}: {} lemmas, {distinct} keys, {} keys hold {ids} ids",
                lemmas - 1,
                shared.len()
            );
            if fold != Fold::Key {
                continue;
            }
            let joined: Vec<&Vec<u16>> = shared
                .iter()
                .map(|(_, ids)| ids)
                .filter(|ids| {
                    let mut spellings: Vec<&str> = ids
                        .iter()
                        .map(|&id| pack.lemma(id).unwrap().lemma)
                        .collect();
                    spellings.sort_unstable();
                    spellings.dedup();
                    spellings.len() > 1
                })
                .collect();
            println!("    {} keys join two or more spellings:", joined.len());
            for ids in joined {
                let rows: Vec<String> = ids
                    .iter()
                    .map(|&id| {
                        let lemma = pack.lemma(id).unwrap();
                        format!(
                            "{id} {} {} {:?} group {}",
                            lemma.lemma, lemma.strong, lemma.gloss, lemma.group
                        )
                    })
                    .collect();
                println!("      {}", rows.join(" | "));
            }
        }
    }
}
