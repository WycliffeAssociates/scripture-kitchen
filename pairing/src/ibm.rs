//! IBM Model 1 and Model 2 in the fast_align form (Dyer et al. 2013), over
//! `u32` ids with 0 as the NULL word, trained by EM. The HMM's fallback
//! start: a verse with no vetted or cold-pass links starts from these.
//!
//! ```text
//! Model 1:  p(f | verse)  ∝  Σ_i t(f | e_i)                     every source word alike
//! Model 2:  p(a_j = i)    =  (1 - p0) · exp(λ·h) / Z,  h = -|i/m - j/n|,  p(NULL) = p0
//!           λ (the diagonal tension) is re-fit after each pass so the prior's
//!           mean |i/m - j/n| matches the posterior's.
//! ```
//!
//! Counts are keyed `e << 32 | f`. Sums run in verse order, never in map
//! order, so the result does not depend on the hasher's pointer width.

use crate::num;
use rustc_hash::FxHashMap;

pub const NULL: u32 = 0;
/// Model 2's fixed NULL prior.
pub const P0: f64 = 0.08;
const UNSEEN: f64 = 1e-6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aligner {
    Model1,
    Model2,
}

#[derive(Debug, Clone, Copy)]
pub struct TrainOpts {
    pub aligner: Aligner,
    pub iters: usize,
    /// Drop counts below this after every pass (0 keeps all until the end).
    pub prune_each: f32,
    /// Drop counts below this when training ends.
    pub prune_final: f32,
}

impl Default for TrainOpts {
    fn default() -> Self {
        Self { aligner: Aligner::Model2, iters: 5, prune_each: 0.0, prune_final: 0.01 }
    }
}

/// Expected counts c(e, f) and per-source totals; t(f | e) = c / total.
#[derive(Debug, Clone, Default)]
pub struct Model {
    pub counts: FxHashMap<u64, f32>,
    pub totals: Vec<f32>,
    /// Model 2's learned tension; 0 for Model 1.
    pub tension: f64,
    pub aligner: Option<Aligner>,
}

#[inline]
pub(crate) fn key(e: u32, f: u32) -> u64 {
    ((e as u64) << 32) | f as u64
}

impl Model {
    #[inline]
    pub fn t(&self, e: u32, f: u32) -> f64 {
        match self.counts.get(&key(e, f)) {
            Some(&c) => {
                let tot = self.totals.get(e as usize).copied().unwrap_or(0.0);
                if tot > 0.0 { (c / tot) as f64 } else { UNSEEN }
            }
            None => UNSEEN,
        }
    }

    /// Prior weights of source positions 0..m for target position j of n, and
    /// the NULL weight. Model 1: all 1.
    fn prior(&self, m: usize, n: usize, j: usize, out: &mut Vec<f64>) -> f64 {
        match self.aligner {
            Some(Aligner::Model2) => {
                diag_prior(m, n, j, self.tension, out);
                for x in out.iter_mut() {
                    *x *= 1.0 - P0;
                }
                P0
            }
            _ => {
                out.clear();
                out.resize(m, 1.0);
                1.0
            }
        }
    }

    /// `P(a_j = i)` row-major `[i * n + j]`, and the NULL posterior per j.
    pub fn posterior(&self, src: &[u32], trg: &[u32]) -> (Vec<f64>, Vec<f64>) {
        let (m, n) = (src.len(), trg.len());
        let mut post = vec![0.0; m * n];
        let mut null = vec![0.0; n];
        let mut pr = Vec::new();
        for (j, &f) in trg.iter().enumerate() {
            let w0 = self.prior(m, n, j, &mut pr);
            let z0 = w0 * self.t(NULL, f);
            let mut z = z0;
            for (i, &e) in src.iter().enumerate() {
                let x = pr[i] * self.t(e, f);
                post[i * n + j] = x;
                z += x;
            }
            let z = z.max(1e-300);
            for i in 0..m {
                post[i * n + j] /= z;
            }
            null[j] = z0 / z;
        }
        (post, null)
    }
}

/// Diagonal prior over source positions 0..m for target position j of n,
/// normalised to 1. exp(λ·h) is geometric in i on each side of the diagonal,
/// so a row costs two exp() calls and m multiplies.
pub fn diag_prior(m: usize, n: usize, j: usize, lambda: f64, out: &mut Vec<f64>) {
    out.clear();
    out.resize(m, 0.0);
    if m == 0 {
        return;
    }
    let tj = (j as f64 + 1.0) / n as f64;
    let r = num::exp(-lambda / m as f64);
    let i0 = ((tj * m as f64).floor() as isize - 1).min(m as isize - 1);
    if i0 >= 0 {
        let mut v = num::exp(lambda * ((i0 as f64 + 1.0) / m as f64 - tj));
        for i in (0..=i0 as usize).rev() {
            out[i] = v;
            v *= r;
        }
    }
    let first = (i0 + 1) as usize;
    if first < m {
        let mut v = num::exp(-lambda * ((first as f64 + 1.0) / m as f64 - tj));
        for x in out[first..].iter_mut() {
            *x = v;
            v *= r;
        }
    }
    let z: f64 = out.iter().sum::<f64>().max(1e-300);
    for x in out.iter_mut() {
        *x /= z;
    }
}

fn mean_h(shapes: &[((u32, u32), u32)], lambda: f64) -> f64 {
    let (mut s, mut w) = (0.0, 0.0);
    let mut pr = Vec::new();
    for &((m, n), c) in shapes {
        let (m, n) = (m as usize, n as usize);
        for j in 0..n {
            diag_prior(m, n, j, lambda, &mut pr);
            let tj = (j as f64 + 1.0) / n as f64;
            s += c as f64
                * pr.iter()
                    .enumerate()
                    .map(|(i, p)| p * -(((i as f64 + 1.0) / m as f64) - tj).abs())
                    .sum::<f64>();
            w += c as f64;
        }
    }
    s / w.max(1e-12)
}

fn fit_tension(shapes: &[((u32, u32), u32)], target: f64) -> f64 {
    let (mut lo, mut hi) = (0.01f64, 100.0f64);
    for _ in 0..20 {
        let mid = (lo * hi).sqrt();
        if mean_h(shapes, mid) < target { lo = mid } else { hi = mid }
    }
    (lo * hi).sqrt()
}

/// Trains t(f | e) on (source ids, target ids) verse pairs. Ids must be below
/// `n_src` / `n_trg`; 0 is NULL on both sides and must not occur in a verse.
pub fn train(pairs: &[(&[u32], &[u32])], n_src: usize, n_trg: usize, o: TrainOpts) -> Model {
    // Occurrences grouped by target word: a target word's E step normalises
    // over its own verse, so each word's counts are summed in verse order.
    let mut at: Vec<Vec<(u32, u16)>> = vec![Vec::new(); n_trg];
    let mut shape_counts: FxHashMap<(u32, u32), u32> = FxHashMap::default();
    for (k, (es, fs)) in pairs.iter().enumerate() {
        for (j, &f) in fs.iter().enumerate() {
            at[f as usize].push((k as u32, j as u16));
        }
        if !es.is_empty() && !fs.is_empty() {
            *shape_counts.entry((es.len() as u32, fs.len() as u32)).or_insert(0) += 1;
        }
    }
    let mut shapes: Vec<((u32, u32), u32)> = shape_counts.into_iter().collect();
    shapes.sort_unstable();
    let mut counts: FxHashMap<u64, f32> = FxHashMap::default();
    let mut model = Model {
        counts: FxHashMap::default(),
        totals: vec![0.0; n_src],
        tension: if o.aligner == Aligner::Model1 { 0.0 } else { 4.0 },
        aligner: Some(o.aligner),
    };
    for it in 0..o.iters {
        let t = |e: u32, f: u32| -> f64 {
            if it == 0 {
                return 1.0;
            }
            match counts.get(&key(e, f)) {
                Some(&c) if model.totals[e as usize] > 0.0 => (c / model.totals[e as usize]) as f64,
                _ => UNSEEN,
            }
        };
        let mut c: FxHashMap<u64, f32> = FxHashMap::default();
        let mut tot = vec![0.0f32; n_src];
        let (mut p, mut pr) = (Vec::new(), Vec::new());
        let (mut emp, mut mass) = (0.0f64, 0.0f64);
        for (f, occ) in at.iter().enumerate() {
            let f = f as u32;
            for &(k, j) in occ {
                let (es, fs) = pairs[k as usize];
                let (m, n, j) = (es.len(), fs.len(), j as usize);
                let w0 = model.prior(m, n, j, &mut pr);
                p.clear();
                p.extend(es.iter().zip(&pr).map(|(&e, &q)| q * t(e, f)));
                p.push(w0 * t(NULL, f));
                let z: f64 = p.iter().sum::<f64>().max(1e-300);
                let tj = (j as f64 + 1.0) / n as f64;
                for (i, (&e, &pe)) in es.iter().chain(std::iter::once(&NULL)).zip(&p).enumerate() {
                    let x = pe / z;
                    if i < m {
                        emp += x * -(((i as f64 + 1.0) / m as f64) - tj).abs();
                        mass += x;
                    }
                    *c.entry(key(e, f)).or_insert(0.0) += x as f32;
                    tot[e as usize] += x as f32;
                }
            }
        }
        if o.prune_each > 0.0 {
            c.retain(|_, v| *v >= o.prune_each);
        }
        counts = c;
        model.totals = tot;
        if o.aligner == Aligner::Model2 {
            model.tension = fit_tension(&shapes, emp / mass.max(1e-12));
        }
    }
    model.counts = counts.into_iter().filter(|(_, v)| *v >= o.prune_final).collect();
    model
}

/// For each source position, the target position its forward posterior
/// favours most, with that posterior: stem finding's one-way link.
pub fn best_forward(fwd: &Model, src: &[u32], trg: &[u32], out: &mut Vec<(u32, f32)>) {
    out.clear();
    let z: Vec<f64> = trg.iter().map(|&f| fwd.t(NULL, f) + src.iter().map(|&e| fwd.t(e, f)).sum::<f64>()).collect();
    for &e in src {
        let mut best = (0u32, -1.0f64);
        for (j, &f) in trg.iter().enumerate() {
            let c = fwd.t(e, f) / z[j].max(1e-300);
            if c > best.1 {
                best = (j as u32, c);
            }
        }
        out.push((best.0, best.1 as f32));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geometric_prior_matches_direct_exp() {
        let mut pr = Vec::new();
        for (m, n) in [(1, 1), (3, 7), (17, 23), (40, 11)] {
            for j in 0..n {
                for l in [0.5, 4.0, 13.0, 60.0] {
                    diag_prior(m, n, j, l, &mut pr);
                    let tj = (j as f64 + 1.0) / n as f64;
                    let d: Vec<f64> =
                        (0..m).map(|i| (l * -(((i as f64 + 1.0) / m as f64) - tj).abs()).exp()).collect();
                    let z: f64 = d.iter().sum();
                    for (a, b) in pr.iter().zip(d) {
                        assert!((a - b / z).abs() < 1e-12);
                    }
                }
            }
        }
    }

    #[test]
    fn learns_a_toy_lexicon_with_either_aligner() {
        // source 1 "house" -> target 1, 2 "the" -> 2, 3 "small" -> 3
        let v: [(&[u32], &[u32]); 4] = [(&[2, 1], &[2, 1]), (&[2, 3, 1], &[2, 3, 1]), (&[3], &[3]), (&[2], &[2])];
        for aligner in [Aligner::Model1, Aligner::Model2] {
            let fwd = train(&v, 4, 4, TrainOpts { aligner, iters: 8, ..TrainOpts::default() });
            assert!(fwd.t(1, 1) > fwd.t(1, 2), "{aligner:?}");
            let (post, _) = fwd.posterior(&[2, 3, 1], &[2, 3, 1]);
            for j in 0..3 {
                let best = (0..3).max_by(|&a, &b| post[a * 3 + j].total_cmp(&post[b * 3 + j])).unwrap();
                assert_eq!(best, j, "{aligner:?}");
            }
        }
    }
}
