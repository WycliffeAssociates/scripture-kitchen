//! An HMM word aligner (Vogel, Ney and Tillmann 1996) with the NULL states of
//! Och and Ney (2003), trained by EM from a start set of links, and kept
//! current per verse without retraining.
//!
//! ```text
//! HmmState::build(&verses, &HmmOpts::default(), &start)   Model 1 seed, then the start links' counts, then 3 EM passes, both ways
//! HmmState::build(&verses, &HmmOpts::best(), &start)      the same with fertility and annealing
//! state.set(k, src, trg)                                   verse k's counts subtracted, its new ones added, touched rows re-read
//! state.posteriors(src, trg)                               (forward P(a_j = i), reverse P(a_i = j)) for link extraction
//! cold(&verses, &HmmOpts::best(), &start)                  → Cold { fwd, rev, union }: each direction's best links per verse, and their union
//! ```
//!
//! A jump table c(i' − i), shared by all verses and normalised per verse
//! length, conditions each target word's source position on the previous
//! one's. A NULL state per source position remembers the last real position,
//! so a skipped word does not lose the thread. Everything is counts: each
//! verse's exact contribution is stored, sparse, so a save subtracts what that
//! verse really added. Parameters re-read after a save are the touched entries
//! and row totals only; the jump table is re-read whole.
//!
//! Fertility, when on, is a distribution per source word over how many target
//! words it takes (0 to 8 or more), kept as expected counts like the lexicon
//! and applied in the E-step by one round of mean field: each emission is
//! weighted by exp E[log F(φ + 1) − log F(φ)] over the other target words'
//! choices. Annealing raises the E-step's joint to β, rising from `anneal` to
//! 1 over the first `anneal_iters` passes (Ueda and Nakano 1998).
//!
//! Sums never run in hash-map order and every `exp`/`ln`/`pow` is
//! [`crate::num`]'s, so native and wasm32 builds give the same bits.

use crate::extract::{best_fwd, best_rev, best_union};
use crate::num;
use rustc_hash::FxHashMap;

const NULL: u32 = 0;
const UNSEEN: f64 = 1e-6;
/// A word with every option at 0 underflows the forward pass into NaN.
const FLOOR: f64 = 1e-12;
/// Fertility buckets 0..FERT_K, the last holding FERT_K or more.
const FERT_K: usize = 8;
const K1: usize = FERT_K + 1;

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
    /// Fertility: pseudo-counts pulling each source word's distribution toward
    /// the pooled one; 0 is off.
    pub fert: f64,
    /// HMM passes before fertility is first estimated and applied.
    pub fert_start: usize,
    /// Mean-field rounds per verse: each is one more forward-backward.
    pub fert_rounds: usize,
    /// The E-step's starting power on the joint; 1 is off.
    pub anneal: f64,
    /// Passes over which the power rises linearly to 1.
    pub anneal_iters: usize,
}

impl Default for HmmOpts {
    /// The fast loop's first setting: 3 passes, VB 0.001, p0 0.2, from Model
    /// 2's posterior links.
    fn default() -> Self {
        Self {
            iters: 3,
            model1_iters: 5,
            max_jump: 64,
            p0: 0.2,
            vb: 0.001,
            jump_decay: 0.5,
            fert: 0.0,
            fert_start: 2,
            fert_rounds: 1,
            anneal: 1.0,
            anneal_iters: 0,
        }
    }
}

impl HmmOpts {
    /// The cold aligner's setting, from Model 2's grow-diag-final-and links:
    /// fertility from the second pass, annealing 0.3 → 1 over the first two.
    /// A state's own E-step is its fourth pass; [`cold`] trains four.
    pub fn best() -> Self {
        Self { fert: 1.0, fert_start: 2, fert_rounds: 1, anneal: 0.3, anneal_iters: 2, ..Self::default() }
    }

    /// The annealing power for HMM pass `it`.
    fn beta(&self, it: usize) -> f64 {
        if self.anneal >= 1.0 || self.anneal_iters == 0 || it >= self.anneal_iters {
            return 1.0;
        }
        self.anneal + (1.0 - self.anneal) * it as f64 / self.anneal_iters as f64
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
    /// Per source word, the expected number of times it took k target words,
    /// k in 0..=FERT_K, stride K1; empty is off. F(k) for a word is its row
    /// plus `fert_prior` pseudo-counts spread as `fert_pool`.
    fert_counts: Vec<f64>,
    fert_pool: Vec<f64>,
    fert_prior: f64,
    /// The gains of a word with no row: the pooled distribution's.
    fert_pool_gain: [f64; K1],
    fert_rounds: usize,
    /// The power on the joint this pass (1 = plain EM).
    beta: f64,
}

/// Counts gathered in one E pass, or one verse's share of them.
#[derive(Debug, Default, Clone)]
struct Counts {
    lex: Lexicon,
    jump: Vec<f64>,
    want_fert: bool,
    /// Expected fertility per source word, stride K1.
    fert: Vec<f64>,
    /// One fertility row per source position instead (a verse's share).
    fert_by_verse: bool,
    fert_rows: Vec<(u32, [f64; K1])>,
}

impl HmmModel {
    fn new(max_jump: i32, p0: f64, decay: f64) -> Self {
        // Favour a step of one forward, fall off either side.
        let jump = (-max_jump..=max_jump).map(|d| num::exp(-((d - 1).abs() as f64) * decay)).collect();
        Self {
            lex: Lexicon::default(),
            jump,
            max_jump,
            p0,
            fert_counts: Vec::new(),
            fert_pool: Vec::new(),
            fert_prior: 0.0,
            fert_pool_gain: [0.0; K1],
            fert_rounds: 1,
            beta: 1.0,
        }
    }

    #[inline]
    fn jump_w(&self, d: i32) -> f64 {
        self.jump[(d.clamp(-self.max_jump, self.max_jump) + self.max_jump) as usize]
    }

    #[inline]
    fn pw(&self, x: f64) -> f64 {
        if self.beta == 1.0 { x } else { num::pow(x, self.beta) }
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
        if self.beta != 1.0 {
            for x in a.iter_mut() {
                *x = self.pw(*x);
            }
        }
        a
    }

    /// Forward-backward over one verse: `P(a_j = i)` row-major `[i * n + j]`
    /// and the NULL mass per j; with `counts`, also the expected lexical and
    /// jump counts, and each position's fertility when wanted. With a
    /// fertility table, `fert_rounds` passes first set the mean-field weights.
    fn forward_backward(&self, src: &[u32], trg: &[u32], mut counts: Option<&mut Counts>) -> (Vec<f64>, Vec<f64>) {
        let (m, n) = (src.len(), trg.len());
        let want_fert = counts.as_ref().is_some_and(|c| c.want_fert) && m > 0 && n > 0;
        let mut w = None;
        if !self.fert_counts.is_empty() && m > 0 && n > 0 {
            for _ in 0..self.fert_rounds {
                let (post, _) = self.fb_core(src, trg, w.as_deref(), None);
                w = Some(self.fertility_weights(src, &post, n));
            }
        }
        let r = self.fb_core(src, trg, w.as_deref(), counts.as_deref_mut());
        if want_fert && let Some(c) = counts {
            fert_count(c, src, &r.0, n);
        }
        r
    }

    fn fb_core(&self, src: &[u32], trg: &[u32], w: Option<&[f64]>, counts: Option<&mut Counts>) -> (Vec<f64>, Vec<f64>) {
        let (m, n) = (src.len(), trg.len());
        if m == 0 || n == 0 {
            return (vec![0.0; m * n], vec![1.0; n]);
        }
        let a = self.trans(m);
        let (p0, p1) = (self.pw(self.p0), self.pw(1.0 - self.p0));
        let mut em = vec![0.0; m * n];
        for i in 0..m {
            for j in 0..n {
                em[i * n + j] = self.pw(self.lex.t(src[i], trg[j])) * w.map_or(1.0, |w| w[i * n + j]);
            }
        }
        let emn: Vec<f64> = trg.iter().map(|&f| self.pw(self.lex.t(NULL, f))).collect();
        let emit = |i: usize, j: usize| em[i * n + j];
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
                    an[i] = p0 / m as f64 * emn[0];
                    s += ar[i] + an[i];
                }
            } else {
                for i in 0..m {
                    u[i] = ar[(j - 1) * m + i] + an[(j - 1) * m + i];
                }
                let en = emn[j];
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
            let en = emn[j + 1];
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

    /// log F(k + 1) − log F(k) for source word `e`, or the pooled gains for a
    /// word with no row.
    fn gain(&self, e: u32) -> [f64; K1] {
        let o = e as usize * K1;
        if o + K1 > self.fert_counts.len() {
            return self.fert_pool_gain;
        }
        let row = &self.fert_counts[o..o + K1];
        let tot: f64 = row.iter().sum();
        let mut f = [0.0; K1];
        for k in 0..K1 {
            f[k] = (row[k] + self.fert_prior * self.fert_pool[k]) / (tot + self.fert_prior);
        }
        fert_gain_of(&f)
    }

    fn set_fert(&mut self, counts: Vec<f64>, prior: f64) {
        self.fert_pool = fert_pool(&counts);
        self.fert_pool_gain = fert_gain_of(&self.fert_pool);
        self.fert_counts = counts;
        self.fert_prior = prior;
    }

    /// Mean-field emission weights w[i * n + j]: exp E[log F(φ + 1) − log
    /// F(φ)] for target j choosing position i, φ the number of the other
    /// target words choosing i (a Poisson-binomial, from prefix and suffix
    /// distributions). NULL is unweighted.
    fn fertility_weights(&self, src: &[u32], post: &[f64], n: usize) -> Vec<f64> {
        let m = src.len();
        let mut w = vec![1.0; m * n];
        let mut pre = vec![0.0; (n + 1) * K1];
        let mut suf = vec![0.0; (n + 1) * K1];
        let mut h = [0.0; K1];
        for i in 0..m {
            let g = self.gain(src[i]);
            pb_prefix(&post[i * n..(i + 1) * n], &mut pre, false);
            pb_prefix(&post[i * n..(i + 1) * n], &mut suf, true);
            for j in 0..n {
                // pre[j]: targets before j; suf[n − 1 − j]: targets after j.
                let (pa, sb) = (&pre[j * K1..(j + 1) * K1], &suf[(n - 1 - j) * K1..(n - j) * K1]);
                for (a, ha) in h.iter_mut().enumerate() {
                    *ha = (0..K1).map(|b| sb[b] * g[(a + b).min(FERT_K)]).sum();
                }
                let x: f64 = (0..K1).map(|a| pa[a] * h[a]).sum();
                w[i * n + j] = num::exp(x.clamp(-30.0, 30.0));
            }
        }
        w
    }
}

/// Poisson-binomial count distributions over a row of probabilities q:
/// out[t * K1 ..] is the distribution of how many of the first t (with `rev`,
/// the last t) succeed, the last bucket holding FERT_K or more.
fn pb_prefix(q: &[f64], out: &mut [f64], rev: bool) {
    let n = q.len();
    out[..K1].fill(0.0);
    out[0] = 1.0;
    for t in 0..n {
        let p = if rev { q[n - 1 - t] } else { q[t] }.clamp(0.0, 1.0);
        let (old, new) = out.split_at_mut((t + 1) * K1);
        let old = &old[t * K1..];
        let new = &mut new[..K1];
        new[0] = old[0] * (1.0 - p);
        for k in 1..FERT_K {
            new[k] = old[k] * (1.0 - p) + old[k - 1] * p;
        }
        new[FERT_K] = old[FERT_K] + old[FERT_K - 1] * p;
    }
}

/// Add each source position's fertility distribution under `post`.
fn fert_count(c: &mut Counts, src: &[u32], post: &[f64], n: usize) {
    let mut buf = vec![0.0; (n + 1) * K1];
    for (i, &e) in src.iter().enumerate() {
        pb_prefix(&post[i * n..(i + 1) * n], &mut buf, false);
        let mut row = [0.0; K1];
        row.copy_from_slice(&buf[n * K1..(n + 1) * K1]);
        if c.fert_by_verse {
            c.fert_rows.push((e, row));
            continue;
        }
        let o = e as usize * K1;
        if c.fert.len() < o + K1 {
            c.fert.resize(o + K1, 0.0);
        }
        for (x, y) in c.fert[o..o + K1].iter_mut().zip(row) {
            *x += y;
        }
    }
}

/// The pooled fertility distribution over every source word's counts.
fn fert_pool(c: &[f64]) -> Vec<f64> {
    let mut pool = vec![1e-6; K1];
    for row in c.chunks_exact(K1) {
        for (p, x) in pool.iter_mut().zip(row) {
            *p += x;
        }
    }
    let z: f64 = pool.iter().sum();
    pool.iter_mut().for_each(|x| *x /= z);
    pool
}

/// log F(k + 1) − log F(k) for k < FERT_K, the last bucket repeating.
fn fert_gain_of(f: &[f64]) -> [f64; K1] {
    let mut g = [0.0; K1];
    for k in 0..FERT_K {
        g[k] = num::ln(f[k + 1].max(1e-9)) - num::ln(f[k].max(1e-9));
    }
    g[FERT_K] = g[FERT_K - 1];
    g
}

/// The M step: the counts become the parameters. `it` is the pass just run
/// (`usize::MAX` for a state's re-read, past any start).
fn apply_counts(model: &mut HmmModel, c: Counts, o: &HmmOpts, it: usize, v: usize) {
    model.lex = c.lex;
    if o.vb > 0.0 {
        model.lex.vb_normalize(o.vb, v);
    }
    // Light smoothing keeps unseen jumps possible.
    model.jump = c.jump.iter().map(|x| x + 0.1).collect();
    if o.fert > 0.0 && !c.fert.is_empty() && it.saturating_add(1) >= o.fert_start {
        model.set_fert(c.fert, o.fert);
    }
}

/// Trains one direction on (source ids, target ids) pairs, 0 = NULL, from
/// `start` links in that orientation: Model 1 passes seed the lexicon, the
/// start links' counts replace it (every Model 1 pair kept possible at a small
/// weight), then EM.
pub fn train(pairs: &[(&[u32], &[u32])], o: &HmmOpts, start: Option<&Links>) -> HmmModel {
    let mut model = HmmModel::new(o.max_jump, o.p0, o.jump_decay);
    model.fert_rounds = o.fert_rounds;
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
    for it in 0..o.iters {
        model.beta = o.beta(it);
        let mut c = Counts { jump: vec![0.0; model.jump.len()], want_fert: o.fert > 0.0, ..Default::default() };
        for &(src, trg) in pairs {
            model.forward_backward(src, trg, Some(&mut c));
        }
        apply_counts(&mut model, c, o, it, v);
    }
    model.beta = 1.0;
    model
}

fn vocab_size(pairs: &[(&[u32], &[u32])]) -> usize {
    pairs.iter().flat_map(|(_, t)| t.iter()).map(|&f| f as usize + 1).max().unwrap_or(1)
}

/// Replace the lexicon and jump table with counts from `links` (first link
/// per target word), keeping every Model 1 pair possible at a small weight.
fn seed_from_links(model: &mut HmmModel, pairs: &[(&[u32], &[u32])], links: &Links, o: &HmmOpts, v: usize) {
    let mut c = Counts { jump: vec![0.1; model.jump.len()], ..Default::default() };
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

/// Each direction's best links per verse, from a cold training run, as
/// (source index, target index, posterior), both in the forward orientation.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cold {
    /// Per target word, its most probable source word unless NULL wins.
    pub fwd: Vec<Vec<(u32, u32, f32)>>,
    /// Per source word, its most probable target word under the reverse
    /// model unless NULL wins.
    pub rev: Vec<Vec<(u32, u32, f32)>>,
    /// The two's union, each link with the larger of its forward and reverse
    /// posterior: the cold aligner's output, as the fast loop's union fills
    /// carry it.
    pub union: Vec<Vec<(u32, u32, f32)>>,
}

/// Both directions trained cold from `start` (links per verse, forward
/// orientation) for `o.iters + 1` passes, as many as a built state's
/// parameters have seen, and each direction's best links per verse with
/// their union. Other symmetrisations: [`crate::sym`] on `fwd` and `rev`.
pub fn cold(verses: &[(Vec<u32>, Vec<u32>)], o: &HmmOpts, start: &Links) -> Cold {
    let fp: Vec<(&[u32], &[u32])> = verses.iter().map(|(s, t)| (s.as_slice(), t.as_slice())).collect();
    let rp: Vec<(&[u32], &[u32])> = verses.iter().map(|(s, t)| (t.as_slice(), s.as_slice())).collect();
    let sr: Links = start.iter().map(|v| v.iter().map(|&(i, j)| (j, i)).collect()).collect();
    let o = HmmOpts { iters: o.iters + 1, ..o.clone() };
    let fwd = train(&fp, &o, Some(start));
    let rev = train(&rp, &o, Some(&sr));
    let mut out = Cold::default();
    for (s, t) in verses {
        let (pf, nf) = fwd.posterior(s, t);
        let (pr, nr) = rev.posterior(t, s);
        out.fwd.push(best_fwd(&pf, &nf, s.len(), t.len()));
        out.rev.push(best_rev(&pr, &nr, s.len(), t.len()));
        out.union.push(best_union(&pf, &nf, &pr, &nr, s.len(), t.len()));
    }
    out
}

/// One verse's exact share of the E-step counts, kept sparse: only the
/// entries, rows and jump buckets it touched. Folding it in or out adds the
/// same values to the same entries as the dense counts it came from would.
#[derive(Debug, Default, Clone)]
struct VerseCounts {
    /// (e << 32 | f, count), sorted by key.
    lex: Vec<(u64, f64)>,
    /// (e, row total) for each row the verse added to.
    totals: Vec<(u32, f64)>,
    /// (jump bucket, count) for each nonzero bucket.
    jump: Vec<(u16, f64)>,
    /// Expected fertility per source position.
    fert_rows: Vec<(u32, [f64; K1])>,
}

impl VerseCounts {
    fn of(c: Counts) -> Self {
        let mut lex: Vec<(u64, f64)> = c.lex.counts.into_iter().collect();
        lex.sort_unstable_by_key(|&(k, _)| k);
        let totals = c.lex.totals.iter().enumerate().filter(|&(_, &t)| t != 0.0).map(|(e, &t)| (e as u32, t)).collect();
        let jump = c.jump.iter().enumerate().filter(|&(_, &x)| x != 0.0).map(|(d, &x)| (d as u16, x)).collect();
        Self { lex, totals, jump, fert_rows: c.fert_rows }
    }
}

/// Add (sign 1) or take out (sign −1) one verse's counts. Each entry, row
/// total and bucket takes one addition, so order cannot matter.
fn fold(raw: &mut Counts, c: &VerseCounts, sign: f64) {
    for &(k, v) in &c.lex {
        let x = raw.lex.counts.entry(k).or_insert(0.0);
        *x = (*x + sign * v).max(0.0);
    }
    if let Some(&(e, _)) = c.totals.last()
        && raw.lex.totals.len() <= e as usize
    {
        raw.lex.totals.resize(e as usize + 1, 0.0);
    }
    for &(e, t) in &c.totals {
        let x = &mut raw.lex.totals[e as usize];
        *x = (*x + sign * t).max(0.0);
    }
    for &(d, y) in &c.jump {
        let x = &mut raw.jump[d as usize];
        *x = (*x + sign * y).max(0.0);
    }
    for (e, row) in &c.fert_rows {
        let o = *e as usize * K1;
        if raw.fert.len() < o + K1 {
            raw.fert.resize(o + K1, 0.0);
        }
        for (x, y) in raw.fert[o..o + K1].iter_mut().zip(row) {
            *x = (*x + sign * y).max(0.0);
        }
    }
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
    per_f: Vec<VerseCounts>,
    per_r: Vec<VerseCounts>,
    o: HmmOpts,
    /// Target and source ids seen, plus one: the VB denominators' vocabulary.
    /// It grows with a new word and never shrinks.
    vf: usize,
    vr: usize,
}

impl HmmState {
    /// `verses`: (source ids, target ids); `start`: links per verse,
    /// (source index, target index), possibly empty. Trains `o.iters` passes,
    /// then one more E-step verse by verse collects the stored shares.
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
            let (cf, cr) = Self::contrib(&fwd, &rev, s, t, o.fert > 0.0);
            fold(&mut raw_f, &cf, 1.0);
            fold(&mut raw_r, &cr, 1.0);
            per_f.push(cf);
            per_r.push(cr);
        }
        let mut st = Self { fwd, rev, raw_f, raw_r, per_f, per_r, o: o.clone(), vf, vr };
        st.reread();
        st
    }

    fn contrib(fwd: &HmmModel, rev: &HmmModel, s: &[u32], t: &[u32], want_fert: bool) -> (VerseCounts, VerseCounts) {
        let mut cf = Counts { jump: vec![0.0; fwd.jump.len()], want_fert, fert_by_verse: true, ..Default::default() };
        let mut cr = Counts { jump: vec![0.0; rev.jump.len()], want_fert, fert_by_verse: true, ..Default::default() };
        fwd.forward_backward(s, t, Some(&mut cf));
        rev.forward_backward(t, s, Some(&mut cr));
        (VerseCounts::of(cf), VerseCounts::of(cr))
    }

    fn reread(&mut self) {
        apply_counts(&mut self.fwd, self.raw_f.clone(), &self.o, usize::MAX, self.vf);
        apply_counts(&mut self.rev, self.raw_r.clone(), &self.o, usize::MAX, self.vr);
    }

    pub fn len(&self) -> usize {
        self.per_f.len()
    }

    pub fn is_empty(&self) -> bool {
        self.per_f.is_empty()
    }

    /// (target, source) vocabulary sizes the VB denominators use.
    pub fn vocab(&self) -> (usize, usize) {
        (self.vf, self.vr)
    }

    /// Replace verse `k` (or append it when `k == len()`): its old counts out,
    /// its counts under the current parameters in, then the touched entries,
    /// rows, fertility rows and the jump table re-read. An empty verse removes
    /// it. An id past the vocabulary is a new word: its entries arrive with
    /// its counts, and the vocabulary grows, which under VB re-reads every row
    /// total (the denominator counts the vocabulary).
    pub fn set(&mut self, k: usize, src: &[u32], trg: &[u32]) {
        let (cf, cr) = Self::contrib(&self.fwd, &self.rev, src, trg, self.o.fert > 0.0);
        if k == self.per_f.len() {
            self.per_f.push(VerseCounts::default());
            self.per_r.push(VerseCounts::default());
        }
        let vf = trg.iter().map(|&f| f as usize + 1).fold(self.vf, usize::max);
        let vr = src.iter().map(|&e| e as usize + 1).fold(self.vr, usize::max);
        let all_rows = (vf != self.vf && self.o.vb > 0.0, vr != self.vr && self.o.vb > 0.0);
        (self.vf, self.vr) = (vf, vr);
        let (tf, tr) = (Touched::of(&self.per_f[k], &cf), Touched::of(&self.per_r[k], &cr));
        fold(&mut self.raw_f, &self.per_f[k], -1.0);
        fold(&mut self.raw_r, &self.per_r[k], -1.0);
        fold(&mut self.raw_f, &cf, 1.0);
        fold(&mut self.raw_r, &cr, 1.0);
        self.per_f[k] = cf;
        self.per_r[k] = cr;
        reread_keys(&mut self.fwd, &self.raw_f, &tf, all_rows.0, &self.o, self.vf);
        reread_keys(&mut self.rev, &self.raw_r, &tr, all_rows.1, &self.o, self.vr);
    }

    /// (forward posteriors `[i * n + j]` with NULL per j, reverse posteriors
    /// `[j * m + i]` with NULL per i).
    #[allow(clippy::type_complexity)]
    pub fn posteriors(&self, src: &[u32], trg: &[u32]) -> ((Vec<f64>, Vec<f64>), (Vec<f64>, Vec<f64>)) {
        (self.fwd.posterior(src, trg), self.rev.posterior(trg, src))
    }
}

/// What a save touched in one direction: lexicon entries, their rows and the
/// fertility rows, each sorted and unique.
struct Touched {
    keys: Vec<u64>,
    rows: Vec<u32>,
    fert: Vec<u32>,
}

impl Touched {
    fn of(a: &VerseCounts, b: &VerseCounts) -> Self {
        let mut keys: Vec<u64> = a.lex.iter().chain(&b.lex).map(|&(k, _)| k).collect();
        keys.sort_unstable();
        keys.dedup();
        let mut rows: Vec<u32> = keys.iter().map(|&k| (k >> 32) as u32).collect();
        rows.dedup();
        let mut fert: Vec<u32> = a.fert_rows.iter().chain(&b.fert_rows).map(|r| r.0).collect();
        fert.sort_unstable();
        fert.dedup();
        Self { keys, rows, fert }
    }
}

/// Refresh only what a save changed: its entries and row totals (every row
/// total with `all_rows`), its fertility rows and the pooled distribution,
/// and the jump table; each exactly as a full re-read would.
fn reread_keys(model: &mut HmmModel, raw: &Counts, t: &Touched, all_rows: bool, o: &HmmOpts, v: usize) {
    let vb = |c: f64, a: f64| if o.vb > 0.0 { num::exp(num::digamma(c + a)) } else { c };
    for &k in &t.keys {
        let c = raw.lex.counts.get(&k).copied().unwrap_or(0.0);
        model.lex.counts.insert(k, vb(c, o.vb));
    }
    if all_rows {
        model.lex.totals.clear();
        model.lex.totals.extend(raw.lex.totals.iter().map(|&x| vb(x, o.vb * v as f64)));
    }
    for &e in &t.rows {
        let tot = raw.lex.totals.get(e as usize).copied().unwrap_or(0.0);
        if model.lex.totals.len() <= e as usize {
            model.lex.totals.resize(e as usize + 1, 0.0);
        }
        model.lex.totals[e as usize] = vb(tot, o.vb * v as f64);
    }
    model.jump = raw.jump.iter().map(|x| x + 0.1).collect();
    if !model.fert_counts.is_empty() {
        if model.fert_counts.len() < raw.fert.len() {
            model.fert_counts.resize(raw.fert.len(), 0.0);
        }
        for &e in &t.fert {
            let o = e as usize * K1;
            if o + K1 <= raw.fert.len() {
                model.fert_counts[o..o + K1].copy_from_slice(&raw.fert[o..o + K1]);
            }
        }
        model.fert_pool = fert_pool(&model.fert_counts);
        model.fert_pool_gain = fert_gain_of(&model.fert_pool);
    }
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

    #[test]
    fn poisson_binomial_buckets_match_the_binomial() {
        let q = [0.5; 4];
        let mut out = vec![0.0; (q.len() + 1) * K1];
        pb_prefix(&q, &mut out, false);
        let last = &out[4 * K1..5 * K1];
        let want = [1.0, 4.0, 6.0, 4.0, 1.0].map(|x| x / 16.0);
        for k in 0..5 {
            assert!((last[k] - want[k]).abs() < 1e-12, "k={k}: {}", last[k]);
        }
        assert!((last.iter().sum::<f64>() - 1.0).abs() < 1e-12);
    }

    /// Every ordered triple of distinct words from five, word for word, plus
    /// one-to-two verses so fertility has something to learn.
    fn triples() -> Vec<(Vec<u32>, Vec<u32>)> {
        let mut ids = Vec::new();
        for a in 1..=5u32 {
            for b in 1..=5u32 {
                for c in 1..=5u32 {
                    if a != b && b != c && a != c {
                        ids.push((vec![a, b, c], vec![a, b, c]));
                        if a == 1 {
                            ids.push((vec![a, b], vec![a, 6, b]));
                        }
                    }
                }
            }
        }
        ids
    }

    fn small_best() -> HmmOpts {
        HmmOpts { fert_start: 1, anneal: 0.5, anneal_iters: 1, iters: 2, ..HmmOpts::best() }
    }

    fn diagonal(ids: &[(Vec<u32>, Vec<u32>)]) -> Links {
        ids.iter().map(|(s, _)| (0..s.len()).map(|i| (i, i)).collect()).collect()
    }

    #[test]
    fn fertility_and_annealing_still_learn_the_toy_pairing() {
        let ids = triples();
        let c = cold(&ids, &small_best(), &diagonal(&ids));
        for (v, (s, _)) in c.fwd.iter().zip(&ids).filter(|(_, (s, _))| s.len() == 3) {
            let got: Vec<(u32, u32)> = v.iter().map(|l| (l.0, l.1)).collect();
            assert_eq!(got, (0..s.len() as u32).map(|i| (i, i)).collect::<Vec<_>>());
        }
        assert_eq!(cold(&ids, &small_best(), &diagonal(&ids)), c, "deterministic");
    }

    /// The summed counts equal the stored shares, and the incremental re-read
    /// equals a full one from the same counts.
    fn assert_matches_full_reread(st: &HmmState, words: u32) {
        for (raw, per) in [(&st.raw_f, &st.per_f), (&st.raw_r, &st.per_r)] {
            let mut sum = Counts { jump: vec![0.0; raw.jump.len()], ..Default::default() };
            for c in per {
                fold(&mut sum, c, 1.0);
            }
            for (x, y) in sum.fert.iter().zip(&raw.fert) {
                assert!((x - y).abs() < 1e-9, "fertility {x} vs {y}");
            }
            for (k, &c) in &raw.lex.counts {
                assert!((sum.lex.counts.get(k).copied().unwrap_or(0.0) - c).abs() < 1e-9);
            }
        }
        let mut full = st.clone();
        full.reread();
        for (a, b) in [(&st.fwd, &full.fwd), (&st.rev, &full.rev)] {
            assert_eq!(a.fert_counts, b.fert_counts);
            assert_eq!(a.fert_pool, b.fert_pool);
            assert_eq!(a.jump, b.jump);
            for e in 0..words {
                assert_eq!(a.gain(e), b.gain(e));
                for f in 0..words {
                    assert_eq!(a.lex.t(e, f), b.lex.t(e, f), "t({f} | {e})");
                }
            }
        }
    }

    #[test]
    fn a_save_with_fertility_matches_a_full_reread() {
        let ids = triples();
        let mut st = HmmState::build(&ids, &small_best(), &diagonal(&ids));
        assert!(!st.fwd.fert_counts.is_empty() && !st.rev.fert_counts.is_empty());
        st.set(3, &ids[3].0, &[2, 6, 6]);
        st.set(10, &ids[10].0, &[5, 4]);
        assert_matches_full_reread(&st, 8);
    }

    #[test]
    fn new_words_grow_the_vocabulary_and_still_match_a_full_reread() {
        let ids = triples();
        let mut st = HmmState::build(&ids, &small_best(), &diagonal(&ids));
        assert_eq!(st.vocab(), (7, 6));
        st.set(2, &ids[2].0, &[9, 2, 3]);
        assert_eq!(st.vocab(), (10, 6));
        st.set(7, &[7, 2], &[9, 2]);
        let n = st.len();
        st.set(n, &[8, 1], &[11, 1]);
        assert_eq!((st.vocab(), st.len()), ((12, 9), n + 1));
        assert_matches_full_reread(&st, 13);
        // Taken out again, a new word's entries fall to zero but stay.
        st.set(2, &ids[2].0, &ids[2].1);
        st.set(7, &ids[7].0, &ids[7].1);
        st.set(n, &[], &[]);
        assert_eq!(st.vocab(), (12, 9));
        assert!(st.raw_f.lex.counts.iter().filter(|(k, _)| **k & 0xffff_ffff == 9).all(|(_, &c)| c < 1e-12));
        assert_matches_full_reread(&st, 13);
    }
}
