//! An HMM word aligner (Vogel, Ney and Tillmann 1996) with the NULL states of
//! Och and Ney (2003), trained by EM from a start set of links, and kept
//! current per verse without retraining.
//!
//! ```text
//! HmmState::build(&verses, &HmmOpts::default(), &start)   Model 1 seed, then the start links' counts, then 3 EM passes, both ways
//! state.set(k, src, trg)                                   verse k's counts subtracted, its new ones added, touched rows re-read
//! state.posteriors(src, trg)                               (forward P(a_j = i), reverse P(a_i = j)) for link extraction
//! ```
//!
//! A jump table c(i' − i), shared by all verses and normalised per verse
//! length, conditions each target word's source position on the previous
//! one's. A NULL state per source position remembers the last real position,
//! so a skipped word does not lose the thread. Everything is counts: each
//! verse's exact contribution is stored, so a save subtracts what that verse
//! really added. Parameters re-read after a save are the touched entries and
//! row totals only; the jump table is re-read whole.
//!
//! Sums never run in hash-map order and every `exp`/`ln` is [`crate::num`]'s,
//! so native and wasm32 builds give the same bits.

use crate::num;
use rustc_hash::{FxHashMap, FxHashSet};

const NULL: u32 = 0;
const UNSEEN: f64 = 1e-6;
/// A word with every option at 0 underflows the forward pass into NaN.
const FLOOR: f64 = 1e-12;

#[derive(Debug, Clone)]
pub struct HmmOpts {
    pub iters: usize,
    pub model1_iters: usize,
    /// Jumps beyond ±max_jump share one bucket each. Keep it above the longest
    /// verse: a shared bucket would over-weight long jumps in long verses.
    pub max_jump: i32,
    /// Probability of stepping into a NULL state.
    pub p0: f64,
    /// Variational Bayes prior on the lexicon (Riley & Gildea 2012); 0 is plain EM.
    pub vb: f64,
    /// Decay of the initial jump shape exp(−decay·|d − 1|).
    pub jump_decay: f64,
}

impl Default for HmmOpts {
    /// The fast loop's measured setting: 3 passes, VB 0.001, p0 0.2.
    fn default() -> Self {
        Self { iters: 3, model1_iters: 5, max_jump: 64, p0: 0.2, vb: 0.001, jump_decay: 0.5 }
    }
}

/// Links per verse in the forward orientation: (source index, target index).
pub type Links = Vec<Vec<(usize, usize)>>;

/// Counts c(e, f) and totals per e; t(f | e) = c / total, uniform before the
/// first pass. Under VB, entries hold exp ψ(c + α) and totals exp ψ(total + αv).
#[derive(Debug, Default, Clone)]
struct Lexicon {
    counts: FxHashMap<u64, f64>,
    totals: Vec<f64>,
}

#[inline]
fn key(e: u32, f: u32) -> u64 {
    ((e as u64) << 32) | f as u64
}

impl Lexicon {
    #[inline]
    fn t(&self, e: u32, f: u32) -> f64 {
        if self.totals.is_empty() {
            return 1.0;
        }
        match self.counts.get(&key(e, f)) {
            Some(&c) => {
                let tot = self.totals.get(e as usize).copied().unwrap_or(0.0);
                if tot > 0.0 { (c / tot).max(FLOOR) } else { UNSEEN }
            }
            None => UNSEEN,
        }
    }

    fn vb_normalize(&mut self, alpha: f64, v: usize) {
        for c in self.counts.values_mut() {
            *c = num::exp(num::digamma(*c + alpha));
        }
        for t in self.totals.iter_mut() {
            *t = num::exp(num::digamma(*t + alpha * v as f64));
        }
    }

    /// Add (sign 1) or remove (sign −1) another table's counts. Each entry
    /// and each total takes one addition, so map order cannot matter.
    fn merge(&mut self, o: &Lexicon, sign: f64) {
        for (k, &c) in &o.counts {
            let x = self.counts.entry(*k).or_insert(0.0);
            *x = (*x + sign * c).max(0.0);
        }
        if self.totals.len() < o.totals.len() {
            self.totals.resize(o.totals.len(), 0.0);
        }
        for (e, &t) in o.totals.iter().enumerate() {
            self.totals[e] = (self.totals[e] + sign * t).max(0.0);
        }
    }

    fn add(&mut self, e: u32, f: u32, c: f64) {
        if c <= 0.0 {
            return;
        }
        *self.counts.entry(key(e, f)).or_insert(0.0) += c;
        if self.totals.len() <= e as usize {
            self.totals.resize(e as usize + 1, 0.0);
        }
        self.totals[e as usize] += c;
    }
}

#[derive(Debug, Clone)]
pub struct HmmModel {
    lex: Lexicon,
    /// Jump weights for d in −max_jump..=max_jump, at index d + max_jump.
    jump: Vec<f64>,
    max_jump: i32,
    p0: f64,
}

/// Counts gathered in one E pass, or one verse's share of them.
#[derive(Debug, Default, Clone)]
struct Counts {
    lex: Lexicon,
    jump: Vec<f64>,
}

impl HmmModel {
    fn new(max_jump: i32, p0: f64, decay: f64) -> Self {
        // Favour a step of one forward, fall off either side.
        let jump = (-max_jump..=max_jump).map(|d| num::exp(-((d - 1).abs() as f64) * decay)).collect();
        Self { lex: Lexicon::default(), jump, max_jump, p0 }
    }

    #[inline]
    fn jump_w(&self, d: i32) -> f64 {
        self.jump[(d.clamp(-self.max_jump, self.max_jump) + self.max_jump) as usize]
    }

    /// Row-normalised transitions a[i * m + i'] over real positions.
    fn trans(&self, m: usize) -> Vec<f64> {
        let mut a = vec![0.0; m * m];
        for i in 0..m {
            let row = &mut a[i * m..(i + 1) * m];
            let mut z = 0.0;
            for (i2, x) in row.iter_mut().enumerate() {
                *x = self.jump_w(i2 as i32 - i as i32);
                z += *x;
            }
            for x in row.iter_mut() {
                *x /= z;
            }
        }
        a
    }

    /// Forward-backward over one verse: `P(a_j = i)` row-major `[i * n + j]`
    /// and the NULL mass per j; with `counts`, also the expected lexical and
    /// jump counts.
    fn forward_backward(&self, src: &[u32], trg: &[u32], counts: Option<&mut Counts>) -> (Vec<f64>, Vec<f64>) {
        let (m, n) = (src.len(), trg.len());
        if m == 0 || n == 0 {
            return (vec![0.0; m * n], vec![1.0; n]);
        }
        let a = self.trans(m);
        let (p0, p1) = (self.p0, 1.0 - self.p0);
        let emit = |i: usize, j: usize| self.lex.t(src[i], trg[j]);
        let emit_null = |j: usize| self.lex.t(NULL, trg[j]);
        // Scaled forward variables for real and NULL states, [j * m + i].
        let mut ar = vec![0.0; m * n];
        let mut an = vec![0.0; m * n];
        let mut scale = vec![0.0; n];
        let mut u = vec![0.0; m];
        for j in 0..n {
            let mut s = 0.0;
            if j == 0 {
                for i in 0..m {
                    ar[i] = p1 / m as f64 * emit(i, 0);
                    an[i] = p0 / m as f64 * emit_null(0);
                    s += ar[i] + an[i];
                }
            } else {
                for i in 0..m {
                    u[i] = ar[(j - 1) * m + i] + an[(j - 1) * m + i];
                }
                let en = emit_null(j);
                for i2 in 0..m {
                    let mut acc = 0.0;
                    for i in 0..m {
                        acc += u[i] * a[i * m + i2];
                    }
                    ar[j * m + i2] = p1 * emit(i2, j) * acc;
                    an[j * m + i2] = p0 * en * u[i2];
                    s += ar[j * m + i2] + an[j * m + i2];
                }
            }
            let s = s.max(1e-300);
            scale[j] = s;
            for i in 0..m {
                ar[j * m + i] /= s;
                an[j * m + i] /= s;
            }
        }
        // Backward variables depend only on the remembered position.
        let mut b = vec![0.0; m * n];
        for i in 0..m {
            b[(n - 1) * m + i] = 1.0;
        }
        let mut er = vec![0.0; m];
        for j in (0..n - 1).rev() {
            for i2 in 0..m {
                er[i2] = emit(i2, j + 1) * b[(j + 1) * m + i2];
            }
            let en = emit_null(j + 1);
            for i in 0..m {
                let mut acc = 0.0;
                for i2 in 0..m {
                    acc += a[i * m + i2] * er[i2];
                }
                b[j * m + i] = (p1 * acc + p0 * en * b[(j + 1) * m + i]) / scale[j + 1];
            }
        }
        let mut post = vec![0.0; m * n];
        let mut null = vec![0.0; n];
        for j in 0..n {
            for i in 0..m {
                post[i * n + j] = ar[j * m + i] * b[j * m + i];
                null[j] += an[j * m + i] * b[j * m + i];
            }
        }
        if let Some(c) = counts {
            for j in 0..n {
                for i in 0..m {
                    c.lex.add(src[i], trg[j], post[i * n + j]);
                }
                c.lex.add(NULL, trg[j], null[j]);
            }
            for j in 1..n {
                for i in 0..m {
                    u[i] = ar[(j - 1) * m + i] + an[(j - 1) * m + i];
                }
                for i2 in 0..m {
                    let e = p1 * emit(i2, j) * b[j * m + i2] / scale[j];
                    if e == 0.0 {
                        continue;
                    }
                    for i in 0..m {
                        let d = (i2 as i32 - i as i32).clamp(-self.max_jump, self.max_jump);
                        c.jump[(d + self.max_jump) as usize] += u[i] * a[i * m + i2] * e;
                    }
                }
            }
        }
        (post, null)
    }

    /// `P(a_j = i)` row-major `[i * n + j]`, and the NULL posterior per j.
    pub fn posterior(&self, src: &[u32], trg: &[u32]) -> (Vec<f64>, Vec<f64>) {
        self.forward_backward(src, trg, None)
    }
}

/// The M step: the counts become the parameters.
fn apply_counts(model: &mut HmmModel, c: Counts, o: &HmmOpts, v: usize) {
    model.lex = c.lex;
    if o.vb > 0.0 {
        model.lex.vb_normalize(o.vb, v);
    }
    // Light smoothing keeps unseen jumps possible.
    model.jump = c.jump.iter().map(|x| x + 0.1).collect();
}

/// Trains one direction on (source ids, target ids) pairs, 0 = NULL, from
/// `start` links in that orientation: Model 1 passes seed the lexicon, the
/// start links' counts replace it (every Model 1 pair kept possible at a small
/// weight), then EM.
pub fn train(pairs: &[(&[u32], &[u32])], o: &HmmOpts, start: Option<&Links>) -> HmmModel {
    let mut model = HmmModel::new(o.max_jump, o.p0, o.jump_decay);
    let v = vocab_size(pairs);
    for _ in 0..o.model1_iters {
        let mut c = Lexicon::default();
        for &(src, trg) in pairs {
            for &f in trg {
                let tn = model.lex.t(NULL, f);
                let z = tn + src.iter().map(|&e| model.lex.t(e, f)).sum::<f64>();
                for &e in src {
                    c.add(e, f, model.lex.t(e, f) / z);
                }
                c.add(NULL, f, tn / z);
            }
        }
        if o.vb > 0.0 {
            c.vb_normalize(o.vb, v);
        }
        model.lex = c;
    }
    if let Some(links) = start {
        seed_from_links(&mut model, pairs, links, o, v);
    }
    for _ in 0..o.iters {
        let mut c = Counts { lex: Lexicon::default(), jump: vec![0.0; model.jump.len()] };
        for &(src, trg) in pairs {
            model.forward_backward(src, trg, Some(&mut c));
        }
        apply_counts(&mut model, c, o, v);
    }
    model
}

fn vocab_size(pairs: &[(&[u32], &[u32])]) -> usize {
    pairs.iter().flat_map(|(_, t)| t.iter()).map(|&f| f as usize + 1).max().unwrap_or(1)
}

/// Replace the lexicon and jump table with counts from `links` (first link
/// per target word), keeping every Model 1 pair possible at a small weight.
fn seed_from_links(model: &mut HmmModel, pairs: &[(&[u32], &[u32])], links: &Links, o: &HmmOpts, v: usize) {
    let mut c = Counts { lex: Lexicon::default(), jump: vec![0.1; model.jump.len()] };
    for (ls, &(src, trg)) in links.iter().zip(pairs) {
        let mut by_t: Vec<Option<usize>> = vec![None; trg.len()];
        for &(i, j) in ls {
            if i < src.len() && j < trg.len() && by_t[j].is_none() {
                by_t[j] = Some(i);
            }
        }
        let mut prev: Option<usize> = None;
        for (j, at) in by_t.iter().enumerate() {
            match *at {
                Some(i) => {
                    c.lex.add(src[i], trg[j], 1.0);
                    if let Some(p) = prev {
                        let d = (i as i32 - p as i32).clamp(-model.max_jump, model.max_jump);
                        c.jump[(d + model.max_jump) as usize] += 1.0;
                    }
                    prev = Some(i);
                }
                None => c.lex.add(NULL, trg[j], 1.0),
            }
        }
    }
    // Sorted: each add also adds to its row's total.
    let mut m1: Vec<(u64, f64)> = model.lex.counts.iter().map(|(&k, &p)| (k, p)).collect();
    m1.sort_unstable_by_key(|&(k, _)| k);
    for (k, p) in m1 {
        let (e, f) = ((k >> 32) as u32, (k & 0xffff_ffff) as u32);
        c.lex.add(e, f, 0.01 * p / model.lex.totals.get(e as usize).copied().unwrap_or(1.0).max(1e-9));
    }
    if o.vb > 0.0 {
        c.lex.vb_normalize(o.vb, v);
    }
    model.lex = c.lex;
    model.jump = c.jump;
}

/// Both directions' parameters plus the raw expected counts they were
/// normalised from, and each verse's exact share, so a verse can be taken out
/// and put back without a rebuild.
#[derive(Debug, Clone)]
pub struct HmmState {
    pub fwd: HmmModel,
    pub rev: HmmModel,
    raw_f: Counts,
    raw_r: Counts,
    per_f: Vec<Counts>,
    per_r: Vec<Counts>,
    o: HmmOpts,
    /// Vocabulary sizes at build, for the VB denominators; fixed until a rebuild.
    vf: usize,
    vr: usize,
}

impl HmmState {
    /// `verses`: (source ids, target ids); `start`: links per verse,
    /// (source index, target index), possibly empty.
    pub fn build(verses: &[(Vec<u32>, Vec<u32>)], o: &HmmOpts, start: &Links) -> Self {
        let fp: Vec<(&[u32], &[u32])> = verses.iter().map(|(s, t)| (s.as_slice(), t.as_slice())).collect();
        let rp: Vec<(&[u32], &[u32])> = verses.iter().map(|(s, t)| (t.as_slice(), s.as_slice())).collect();
        let sr: Links = start.iter().map(|v| v.iter().map(|&(i, j)| (j, i)).collect()).collect();
        let fwd = train(&fp, o, Some(start));
        let rev = train(&rp, o, Some(&sr));
        let (vf, vr) = (vocab_size(&fp), vocab_size(&rp));
        let mut raw_f = Counts { jump: vec![0.0; fwd.jump.len()], ..Default::default() };
        let mut raw_r = Counts { jump: vec![0.0; rev.jump.len()], ..Default::default() };
        let (mut per_f, mut per_r) = (Vec::with_capacity(verses.len()), Vec::with_capacity(verses.len()));
        for (s, t) in verses {
            let (cf, cr) = Self::contrib(&fwd, &rev, s, t);
            fold(&mut raw_f, &cf, 1.0);
            fold(&mut raw_r, &cr, 1.0);
            per_f.push(cf);
            per_r.push(cr);
        }
        let mut st = Self { fwd, rev, raw_f, raw_r, per_f, per_r, o: o.clone(), vf, vr };
        apply_counts(&mut st.fwd, st.raw_f.clone(), &st.o, st.vf);
        apply_counts(&mut st.rev, st.raw_r.clone(), &st.o, st.vr);
        st
    }

    fn contrib(fwd: &HmmModel, rev: &HmmModel, s: &[u32], t: &[u32]) -> (Counts, Counts) {
        let mut cf = Counts { jump: vec![0.0; fwd.jump.len()], ..Default::default() };
        let mut cr = Counts { jump: vec![0.0; rev.jump.len()], ..Default::default() };
        fwd.forward_backward(s, t, Some(&mut cf));
        rev.forward_backward(t, s, Some(&mut cr));
        (cf, cr)
    }

    pub fn len(&self) -> usize {
        self.per_f.len()
    }

    pub fn is_empty(&self) -> bool {
        self.per_f.is_empty()
    }

    /// Replace verse `k` (or append it when `k == len()`): its old counts out,
    /// its counts under the current parameters in, then the touched entries,
    /// rows and the jump table re-read. An empty verse removes it.
    pub fn set(&mut self, k: usize, src: &[u32], trg: &[u32]) {
        let (cf, cr) = Self::contrib(&self.fwd, &self.rev, src, trg);
        if k == self.per_f.len() {
            self.per_f.push(Counts { jump: vec![0.0; cf.jump.len()], ..Default::default() });
            self.per_r.push(Counts { jump: vec![0.0; cr.jump.len()], ..Default::default() });
        }
        let touched = |a: &Counts, b: &Counts| -> Vec<u64> {
            let mut ks: Vec<u64> = a.lex.counts.keys().chain(b.lex.counts.keys()).copied().collect();
            ks.sort_unstable();
            ks.dedup();
            ks
        };
        let (kf, kr) = (touched(&self.per_f[k], &cf), touched(&self.per_r[k], &cr));
        fold(&mut self.raw_f, &self.per_f[k], -1.0);
        fold(&mut self.raw_r, &self.per_r[k], -1.0);
        fold(&mut self.raw_f, &cf, 1.0);
        fold(&mut self.raw_r, &cr, 1.0);
        self.per_f[k] = cf;
        self.per_r[k] = cr;
        reread_keys(&mut self.fwd, &self.raw_f, &kf, &self.o, self.vf);
        reread_keys(&mut self.rev, &self.raw_r, &kr, &self.o, self.vr);
    }

    /// (forward posteriors `[i * n + j]` with NULL per j, reverse posteriors
    /// `[j * m + i]` with NULL per i).
    #[allow(clippy::type_complexity)]
    pub fn posteriors(&self, src: &[u32], trg: &[u32]) -> ((Vec<f64>, Vec<f64>), (Vec<f64>, Vec<f64>)) {
        (self.fwd.posterior(src, trg), self.rev.posterior(trg, src))
    }
}

fn fold(raw: &mut Counts, c: &Counts, sign: f64) {
    raw.lex.merge(&c.lex, sign);
    for (x, y) in raw.jump.iter_mut().zip(&c.jump) {
        *x = (*x + sign * y).max(0.0);
    }
}

/// Refresh only the entries and row totals a save changed, plus the jump table.
fn reread_keys(model: &mut HmmModel, raw: &Counts, keys: &[u64], o: &HmmOpts, v: usize) {
    let mut rows: FxHashSet<u32> = FxHashSet::default();
    for &k in keys {
        rows.insert((k >> 32) as u32);
        let c = raw.lex.counts.get(&k).copied().unwrap_or(0.0);
        model.lex.counts.insert(k, if o.vb > 0.0 { num::exp(num::digamma(c + o.vb)) } else { c });
    }
    for e in rows {
        let tot = raw.lex.totals.get(e as usize).copied().unwrap_or(0.0);
        if model.lex.totals.len() <= e as usize {
            model.lex.totals.resize(e as usize + 1, 0.0);
        }
        model.lex.totals[e as usize] = if o.vb > 0.0 { num::exp(num::digamma(tot + o.vb * v as f64)) } else { tot };
    }
    model.jump = raw.jump.iter().map(|x| x + 0.1).collect();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn posteriors_sum_to_one_and_learn_a_toy_pairing() {
        let s = [1u32, 2, 3];
        let t = [1u32, 2, 3];
        let (s2, t2) = ([2u32, 1, 3], [2u32, 1, 3]);
        let mut pairs: Vec<(&[u32], &[u32])> = vec![(&s[..], &t[..]); 5];
        pairs.push((&s2[..], &t2[..]));
        let m = train(&pairs, &HmmOpts { vb: 0.0, iters: 5, ..HmmOpts::default() }, None);
        let (p, null) = m.posterior(&s, &t);
        for j in 0..3 {
            let col: f64 = (0..3).map(|i| p[i * 3 + j]).sum::<f64>() + null[j];
            assert!((col - 1.0).abs() < 1e-9, "column {j} sums to {col}");
            let best = (0..3).max_by(|&a, &b| p[a * 3 + j].total_cmp(&p[b * 3 + j])).unwrap();
            assert_eq!(best, j);
        }
    }

    #[test]
    fn setting_a_verse_back_restores_the_counts() {
        let v: Vec<(Vec<u32>, Vec<u32>)> =
            vec![(vec![1, 2], vec![1, 2]), (vec![2, 3], vec![2, 3]), (vec![1, 3], vec![1, 3]), (vec![3], vec![3])];
        let start: Links = vec![vec![(0, 0), (1, 1)], vec![], vec![(0, 0)], vec![]];
        let mut st = HmmState::build(&v, &HmmOpts::default(), &start);
        let before = st.raw_f.lex.counts.clone();
        st.set(1, &[2, 3], &[3, 2]);
        st.set(1, &[2, 3], &[2, 3]);
        for (k, c) in &before {
            let now = st.raw_f.lex.counts.get(k).copied().unwrap_or(0.0);
            assert!((now - c).abs() < 1e-2, "{k:x}: {c} became {now}");
        }
    }
}
