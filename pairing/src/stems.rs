//! Greek-found stems: Model 1 aligns each source lemma to every 3–5 letter
//! window of the verse's words (word edges marked `^` `$`); a lemma's stem is
//! the window it links to most, when that holds at least half its links and
//! is a full window long.
//!
//! ```text
//! πειράζω  →  windows of "kumjaribu", "alijaribiwa", "mnajaribu", …  →  "jaribu"
//! ```
//!
//! The defaults (3 passes, counts under 0.05 dropped after each, forward
//! links only) are the lab's v1 crate's, whose stems the check was measured
//! with.

use crate::ibm::{self, Aligner, TrainOpts};
use crate::spelling;
use rustc_hash::FxHashMap;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StemOpts {
    pub iters: usize,
    /// Drop window counts below this after every pass.
    pub prune_each: f32,
    /// Window lengths, inclusive; also the shortest stem kept.
    pub windows: (usize, usize),
    /// Count windows in letters with their marks instead of code points.
    pub graphemes: bool,
}

impl Default for StemOpts {
    fn default() -> Self {
        Self { iters: 3, prune_each: 0.05, windows: (3, 5), graphemes: false }
    }
}

/// One verse: source lemma ids, target word ids, content flags.
pub type StemVerse<'a> = (&'a [u32], &'a [u32], &'a [bool]);

/// The units windows are counted in.
fn units(w: &str, graphemes: bool) -> Vec<&str> {
    if graphemes {
        return spelling::clusters(w);
    }
    w.char_indices().map(|(i, c)| &w[i..i + c.len_utf8()]).collect()
}

/// Lemma → stem. `forms[w]` is word id `w`'s form; lemma ids are below `n_src`.
pub fn find(forms: &[&str], verses: &[StemVerse], n_src: usize, so: StemOpts) -> FxHashMap<u32, String> {
    let (wmin, wmax) = so.windows;
    let mut ids: FxHashMap<String, u32> = FxHashMap::default();
    let mut strs: Vec<String> = Vec::new();
    let mut id = |s: String| -> u32 {
        if let Some(&i) = ids.get(&s) {
            return i;
        }
        let i = strs.len() as u32;
        ids.insert(s.clone(), i);
        strs.push(s);
        i
    };
    id(String::new());
    let per_word: Vec<Vec<u32>> = forms
        .iter()
        .map(|w| {
            let edged = format!("^{w}$");
            let c = units(&edged, so.graphemes);
            let mut ps: Vec<u32> = Vec::new();
            for n in wmin..=wmax {
                for i in 0..c.len().saturating_sub(n - 1) {
                    ps.push(id(c[i..i + n].concat()));
                }
            }
            if ps.is_empty() {
                ps.push(id(c.concat()));
            }
            ps.sort_unstable();
            ps.dedup();
            ps
        })
        .collect();
    let verse_pieces: Vec<Vec<u32>> =
        verses.iter().map(|(_, ws, _)| ws.iter().flat_map(|&w| per_word[w as usize].iter().copied()).collect()).collect();
    let pairs: Vec<(&[u32], &[u32])> = verses.iter().zip(&verse_pieces).map(|((s, _, _), p)| (*s, p.as_slice())).collect();
    let o = TrainOpts { aligner: Aligner::Model1, iters: so.iters, prune_each: so.prune_each, prune_final: 0.01 };
    let fwd = ibm::train(&pairs, n_src, strs.len(), o);
    let mut content = vec![false; n_src];
    for (s, _, c) in verses {
        for (&l, &c) in s.iter().zip(c.iter()) {
            content[l as usize] |= c;
        }
    }
    let mut found: FxHashMap<u32, FxHashMap<u32, u32>> = FxHashMap::default();
    let mut lk = Vec::new();
    for (src, ps) in &pairs {
        if ps.is_empty() {
            continue;
        }
        ibm::best_forward(&fwd, src, ps, &mut lk);
        for (&l, &(j, _)) in src.iter().zip(&lk) {
            if content[l as usize] {
                *found.entry(l).or_default().entry(ps[j as usize]).or_insert(0) += 1;
            }
        }
    }
    let mut stem = FxHashMap::default();
    for (l, cnt) in found {
        let total: u32 = cnt.values().sum();
        let Some((&p, &k)) = cnt.iter().max_by_key(|&(&p, &k)| (k, std::cmp::Reverse(p))) else { continue };
        let core = strs[p as usize].trim_matches(|c| c == '^' || c == '$');
        if units(core, so.graphemes).len() >= wmin && k as f64 >= 0.5 * total as f64 {
            stem.insert(l, core.to_owned());
        }
    }
    stem
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lemma_takes_the_window_its_words_share() {
        let forms = ["", "kumjaribu", "alijaribiwa", "mnajaribu", "na", "yesu"];
        let v: Vec<(Vec<u32>, Vec<u32>, Vec<bool>)> = vec![
            (vec![1, 2], vec![1, 4], vec![true, false]),
            (vec![1], vec![2], vec![true]),
            (vec![1, 3], vec![3, 5], vec![true, true]),
            (vec![2, 3], vec![4, 5], vec![false, true]),
            (vec![3], vec![5], vec![true]),
        ];
        let verses: Vec<StemVerse> = v.iter().map(|(a, b, c)| (a.as_slice(), b.as_slice(), c.as_slice())).collect();
        let st = find(&forms, &verses, 4, StemOpts::default());
        assert_eq!(st.get(&1).map(String::as_str), Some("jar"), "{st:?}");
        // no content occurrence, no stem
        assert!(!st.contains_key(&2));
    }
}
