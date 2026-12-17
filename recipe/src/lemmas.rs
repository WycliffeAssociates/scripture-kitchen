use std::sync::Arc;

use mise::lemma::{Fold, fold_lemma};

use crate::Recipe;

/// Every lemma id but the NULL, by its spelling's fold: sorted distinct keys,
/// each with its ids ascending.
#[derive(Debug)]
pub(crate) struct LemmaKeys {
    keys: Vec<Box<str>>,
    ends: Vec<u32>,
    ids: Vec<u16>,
}

impl LemmaKeys {
    fn build(pack: &Recipe<'_>, fold: Fold) -> LemmaKeys {
        let mut pairs: Vec<(Box<str>, u16)> = (1..pack.lemmas)
            .filter_map(|id| u16::try_from(id).ok())
            .map(|id| {
                let lemma = pack.lemma(id).expect("an id below the count").lemma;
                (fold_lemma(lemma, fold).into(), id)
            })
            .collect();
        pairs.sort_unstable();
        let mut index = LemmaKeys {
            keys: Vec::new(),
            ends: Vec::new(),
            ids: Vec::with_capacity(pairs.len()),
        };
        for (key, id) in pairs {
            if index.keys.last() != Some(&key) {
                index.keys.push(key);
                index.ends.push(index.ids.len() as u32);
            }
            index.ids.push(id);
            *index.ends.last_mut().expect("a key was pushed") = index.ids.len() as u32;
        }
        index
    }

    fn get(&self, key: &str) -> &[u16] {
        match self.keys.binary_search_by(|probe| (**probe).cmp(key)) {
            Ok(at) => {
                let from = if at == 0 { 0 } else { self.ends[at - 1] };
                &self.ids[from as usize..self.ends[at] as usize]
            }
            Err(_) => &[],
        }
    }
}

impl<'a> Recipe<'a> {
    /// Every lemma id whose spelling folds to `spelling`'s fold, ascending.
    /// The first call at a fold level folds the lemma table once and keeps
    /// the index in this handle.
    pub fn lemma_ids(&self, spelling: &str, fold: Fold) -> &[u16] {
        let slot = match fold {
            Fold::None => 0,
            Fold::Key => 1,
            Fold::Loose => 2,
        };
        self.lemma_keys[slot]
            .get_or_init(|| Arc::new(LemmaKeys::build(self, fold)))
            .get(&fold_lemma(spelling, fold))
    }

    /// The lemma id `spelling` names at [`Fold::Key`], when exactly one does.
    pub fn lemma_id(&self, spelling: &str) -> Option<u16> {
        match self.lemma_ids(spelling, Fold::Key) {
            [id] => Some(*id),
            _ => None,
        }
    }

    /// Every lemma id `query` meets at [`Fold::Loose`]: a search, not a lookup.
    pub fn lemmas_like(&self, query: &str) -> &[u16] {
        self.lemma_ids(query, Fold::Loose)
    }
}
