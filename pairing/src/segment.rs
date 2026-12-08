//! Word pieces for the check: a Unigram language model's segmentation united
//! with affixes learned from the alignment.
//!
//! ```text
//! let uni = Unigram::train(&types, UnigramOpts { vocab: 2580, ..UnigramOpts::default() });   a Bemba draft's 24,147 types
//! uni.segment("abakumwikata")       → ["aba", "kumwikata"]
//! let aff = Affixes::learn(linked_forms_per_lemma, AffixOpts::default());   461 prefixes, 162 suffixes
//! aff.segment("abakumwikata")       → ["abaku", "mwi", "kat", "a"]   up to 2 prefixes and 3 suffixes, longest first
//! union(&u, &a)                     → ["aba", "kumwikata", "abaku", "mwi", "kat", "a"]
//! ```
//!
//! Both count in letters with their marks ([`spelling::clusters`]), so no
//! piece splits a letter from its vowel sign or virama.
//!
//! `Unigram` is SentencePiece's trainer as Hugging Face's `tokenizers` 0.23
//! writes it: seeds are the text's characters and every repeated substring
//! (an internal node of the suffix tree) up to `max_piece` letters, scored
//! frequency × length; then EM with the Bayesian digamma M step, two passes
//! per round, each round pruning to `shrinking` of the pieces by the loss
//! in likelihood without them, until 1.1 × `vocab` remain; the final model
//! keeps every character. Words are trained in sorted order on one thread,
//! with [`crate::num`]'s `exp` and `ln`, so every target gets the same
//! pieces. A word holding a letter the model lacks stays whole.
//!
//! `Affixes`: every pair of distinct forms one lemma links to that share a
//! beginning of at least `stem` letters proposes the two remainders as
//! suffixes, and a shared ending the two beginnings as prefixes, each once
//! per lemma; affixes of up to `max_affix` letters proposed by `min_lemmas`
//! lemmas are the language's.

use crate::num;
use crate::spelling;
use rustc_hash::{FxHashMap, FxHashSet};

/// A word's pieces: `a`'s, then those of `b` it lacks.
pub fn union(a: &[String], b: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(a.len() + b.len());
    for p in a.iter().chain(b) {
        if !out.contains(p) {
            out.push(p.clone());
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnigramOpts {
    /// Pieces in the final model, the unknown piece included.
    pub vocab: usize,
    /// Longest piece, in letters.
    pub max_piece: usize,
    /// Each round keeps this share of the pieces.
    pub shrinking: f64,
    /// EM passes per round.
    pub sub_iters: usize,
    pub seed_size: usize,
}

impl Default for UnigramOpts {
    /// `vocab` is a placeholder: size it to the text ([`UnigramOpts::for_types`]).
    fn default() -> Self {
        Self { vocab: 8000, max_piece: 16, shrinking: 0.75, sub_iters: 2, seed_size: 1_000_000 }
    }
}

impl UnigramOpts {
    /// One piece per 8 word types: on four draft histories, with the
    /// affixes, it found the most later-filled missing renderings of
    /// 0.06–0.33 pieces per type, and more than sizing to Morfessor's morphs.
    pub fn for_types(types: usize) -> Self {
        Self { vocab: (types / 8).max(64), ..Self::default() }
    }
}

/// Letter ids from 1; 0 separates words in the seed text.
#[derive(Debug, Clone, Default)]
struct Alphabet {
    ids: FxHashMap<String, u32>,
}

impl Alphabet {
    fn encode(&mut self, w: &str) -> Vec<u32> {
        spelling::clusters(w)
            .into_iter()
            .map(|c| {
                let n = self.ids.len() as u32 + 1;
                *self.ids.entry(c.to_owned()).or_insert(n)
            })
            .collect()
    }

    fn lookup(&self, w: &str) -> Option<Vec<u32>> {
        spelling::clusters(w).into_iter().map(|c| self.ids.get(c).copied()).collect()
    }
}

/// Prefix search over pieces of letter ids.
#[derive(Debug, Clone)]
struct Trie {
    nodes: Vec<(FxHashMap<u32, u32>, Option<u32>)>,
}

impl Trie {
    fn new<'a>(pieces: impl Iterator<Item = (u32, &'a [u32])>) -> Self {
        let mut t = Self { nodes: vec![(FxHashMap::default(), None)] };
        for (id, p) in pieces {
            if p.is_empty() {
                continue;
            }
            let mut at = 0usize;
            for &c in p {
                let next = t.nodes.len() as u32;
                let child = *t.nodes[at].0.entry(c).or_insert(next);
                if child == next {
                    t.nodes.push((FxHashMap::default(), None));
                }
                at = child as usize;
            }
            t.nodes[at].1 = Some(id);
        }
        t
    }

    /// Pieces that begin `s`, shortest first: (piece id, length).
    fn prefixes(&self, s: &[u32], out: &mut Vec<(u32, usize)>) {
        out.clear();
        let mut at = 0usize;
        for (k, c) in s.iter().enumerate() {
            match self.nodes[at].0.get(c) {
                Some(&n) => at = n as usize,
                None => return,
            }
            if let Some(id) = self.nodes[at].1 {
                out.push((id, k + 1));
            }
        }
    }
}

/// Pieces and scores; piece 0 is the unknown piece.
#[derive(Debug, Clone)]
struct Model {
    pieces: Vec<(Vec<u32>, f64)>,
    trie: Trie,
    min_score: f64,
}

const UNK_PENALTY: f64 = 10.0;

impl Model {
    fn new(pieces: Vec<(Vec<u32>, f64)>) -> Self {
        let trie = Trie::new(pieces.iter().enumerate().skip(1).map(|(i, (p, _))| (i as u32, p.as_slice())));
        // NaN (the training unknown) never compares lower
        let min_score = pieces.iter().map(|p| p.1).fold(f64::INFINITY, |m, s| if s < m { s } else { m });
        Self { pieces, trie, min_score }
    }

    fn lattice(&self, s: &[u32], buf: &mut Vec<(u32, usize)>) -> Lattice {
        let mut l = Lattice::new(s.len());
        let unk = self.min_score - UNK_PENALTY;
        for pos in 0..s.len() {
            self.trie.prefixes(&s[pos..], buf);
            let mut single = false;
            for &(id, n) in buf.iter() {
                l.insert(pos, n, self.pieces[id as usize].1, id);
                single |= n == 1;
            }
            if !single {
                l.insert(pos, 1, unk, 0);
            }
        }
        l
    }
}

struct Node {
    piece: u32,
    pos: usize,
    len: usize,
    score: f64,
}

/// Every piece at every position; node 0 begins, node 1 ends.
struct Lattice {
    nodes: Vec<Node>,
    begin: Vec<Vec<usize>>,
    end: Vec<Vec<usize>>,
}

const BOS: u32 = u32::MAX - 1;
const EOS: u32 = u32::MAX;

fn log_sum_exp(x: f64, y: f64, first: bool) -> f64 {
    if first {
        return y;
    }
    let (lo, hi) = if x > y { (y, x) } else { (x, y) };
    if hi > lo + 50.0 { hi } else { hi + num::ln(num::exp(lo - hi) + 1.0) }
}

impl Lattice {
    fn new(len: usize) -> Self {
        let mut l = Self {
            nodes: vec![Node { piece: BOS, pos: 0, len: 0, score: 0.0 }, Node { piece: EOS, pos: len, len: 0, score: 0.0 }],
            begin: vec![Vec::new(); len + 1],
            end: vec![Vec::new(); len + 1],
        };
        l.begin[len].push(1);
        l.end[0].push(0);
        l
    }

    fn insert(&mut self, pos: usize, len: usize, score: f64, piece: u32) {
        let id = self.nodes.len();
        self.nodes.push(Node { piece, pos, len, score });
        self.begin[pos].push(id);
        self.end[pos + len].push(id);
    }

    /// The best path's score and nodes, leaving out node `skip`. Ties go to
    /// the piece that begins earlier.
    fn viterbi(&self, skip: Option<usize>) -> Option<(f64, Vec<usize>)> {
        let n = self.begin.len() - 1;
        let mut score = vec![0.0f64; self.nodes.len()];
        let mut prev = vec![usize::MAX; self.nodes.len()];
        let mut reached = vec![false; self.nodes.len()];
        reached[0] = true;
        for pos in 0..=n {
            for &r in &self.begin[pos] {
                if Some(r) == skip {
                    continue;
                }
                let mut best: Option<(f64, usize)> = None;
                for &l in self.end[pos].iter().filter(|&&l| reached[l] && Some(l) != skip) {
                    let s = score[l] + self.nodes[r].score;
                    if best.is_none_or(|(b, _)| s > b) {
                        best = Some((s, l));
                    }
                }
                if let Some((s, l)) = best {
                    score[r] = s;
                    prev[r] = l;
                    reached[r] = true;
                }
            }
        }
        if !reached[1] {
            return None;
        }
        let mut path = Vec::new();
        let mut at = prev[1];
        while at != 0 {
            path.push(at);
            at = prev[at];
        }
        path.reverse();
        Some((score[1], path))
    }

    /// Adds `freq` × each node's posterior to `expected`; returns the log
    /// marginal.
    fn marginal(&self, freq: f64, expected: &mut [f64]) -> f64 {
        let n = self.begin.len() - 1;
        let mut alpha = vec![0.0f64; self.nodes.len()];
        let mut beta = vec![0.0f64; self.nodes.len()];
        for pos in 0..=n {
            for &r in &self.begin[pos] {
                for (k, &l) in self.end[pos].iter().enumerate() {
                    alpha[r] = log_sum_exp(alpha[r], self.nodes[l].score + alpha[l], k == 0);
                }
            }
        }
        for pos in (0..=n).rev() {
            for &l in &self.end[pos] {
                for (k, &r) in self.begin[pos].iter().enumerate() {
                    beta[l] = log_sum_exp(beta[l], self.nodes[r].score + beta[r], k == 0);
                }
            }
        }
        let z = alpha[1];
        for pos in 0..n {
            for &i in &self.begin[pos] {
                let node = &self.nodes[i];
                expected[node.piece as usize] += freq * num::exp(alpha[i] + node.score + beta[i] - z);
            }
        }
        freq * z
    }
}

/// HF's digamma: recurrence up to 7, then the asymptotic series.
fn digamma(mut x: f64) -> f64 {
    let mut r = 0.0;
    while x < 7.0 {
        r -= 1.0 / x;
        x += 1.0;
    }
    x -= 0.5;
    let xx = 1.0 / x;
    let xx2 = xx * xx;
    let xx4 = xx2 * xx2;
    r + num::ln(x) + (1.0 / 24.0) * xx2 - 7.0 / 960.0 * xx4 + (31.0 / 8064.0) * xx4 * xx2 - (127.0 / 30720.0) * xx4 * xx4
}

/// Suffix array by prefix doubling.
fn suffix_array(s: &[u32]) -> Vec<usize> {
    let n = s.len();
    let mut sa: Vec<usize> = (0..n).collect();
    let mut rank: Vec<u64> = s.iter().map(|&c| c as u64).collect();
    let mut tmp = vec![0u64; n];
    let mut k = 1;
    loop {
        let key = |i: usize| (rank[i], if i + k < n { rank[i + k] + 1 } else { 0 });
        sa.sort_unstable_by_key(|&i| key(i));
        tmp[sa[0]] = 0;
        for w in 1..n {
            tmp[sa[w]] = tmp[sa[w - 1]] + u64::from(key(sa[w - 1]) != key(sa[w]));
        }
        std::mem::swap(&mut rank, &mut tmp);
        if rank[sa[n - 1]] as usize == n - 1 || k >= n {
            return sa;
        }
        k *= 2;
    }
}

/// Internal nodes of the suffix tree: (start, length, occurrences) of every
/// substring that repeats and is followed by two different letters.
fn repeats(s: &[u32]) -> Vec<(usize, usize, usize)> {
    let n = s.len();
    if n == 0 {
        return Vec::new();
    }
    let sa = suffix_array(s);
    let mut inv = vec![0usize; n];
    for (i, &p) in sa.iter().enumerate() {
        inv[p] = i;
    }
    // lcp[i] = common prefix of suffixes sa[i - 1] and sa[i] (Kasai)
    let mut lcp = vec![0usize; n + 1];
    let mut h = 0usize;
    for p in 0..n {
        if inv[p] > 0 {
            let q = sa[inv[p] - 1];
            while p + h < n && q + h < n && s[p + h] == s[q + h] {
                h += 1;
            }
            lcp[inv[p]] = h;
            h = h.saturating_sub(1);
        } else {
            h = 0;
        }
    }
    let mut out = Vec::new();
    let mut stack: Vec<(usize, usize)> = vec![(0, 0)];
    for (i, &cur) in lcp.iter().enumerate().skip(1) {
        let mut lb = i - 1;
        while let Some(&(depth, b)) = stack.last()
            && cur < depth
        {
            stack.pop();
            out.push((sa[b], depth, i - b));
            lb = b;
        }
        if stack.last().is_none_or(|&(d, _)| cur > d) {
            stack.push((cur, lb));
        }
    }
    out
}

pub struct Unigram {
    alphabet: Alphabet,
    model: Model,
}

impl Unigram {
    /// Trains on the distinct words of `types`, each counted once.
    pub fn train(types: &[&str], o: UnigramOpts) -> Self {
        let mut types: Vec<&str> = types.iter().copied().filter(|w| !w.is_empty()).collect();
        types.sort_unstable();
        types.dedup();
        let mut alphabet = Alphabet::default();
        let words: Vec<Vec<u32>> = types.iter().map(|w| alphabet.encode(w)).collect();

        let mut pieces: Vec<(Vec<u32>, f64)> = vec![(Vec::new(), f64::NAN)];
        pieces.extend(seeds(&words, &o));
        let required: Vec<u32> = (1..=alphabet.ids.len() as u32).collect();
        let vocab = o.vocab.max(required.len() + 1);
        let desired = vocab * 11 / 10;
        let mut model = Model::new(pieces.clone());
        let mut buf = Vec::new();
        loop {
            for _ in 0..o.sub_iters {
                let mut expected = vec![0.0f64; model.pieces.len()];
                for w in &words {
                    model.lattice(w, &mut buf).marginal(1.0, &mut expected);
                }
                pieces = m_step(&pieces, &expected);
                model = Model::new(pieces.clone());
            }
            if pieces.len() <= desired {
                break;
            }
            pieces = prune(&model, &pieces, &words, desired, o.shrinking);
            model = Model::new(pieces.clone());
        }
        Self { model: finalize(&model, &required, vocab), alphabet }
    }

    /// The word's pieces; the word whole when it holds a letter the model
    /// does not know.
    pub fn segment(&self, w: &str) -> Vec<String> {
        let whole = || vec![w.to_owned()];
        let Some(s) = self.alphabet.lookup(w) else { return whole() };
        if s.is_empty() {
            return whole();
        }
        let mut buf = Vec::new();
        let l = self.model.lattice(&s, &mut buf);
        let Some((_, path)) = l.viterbi(None) else { return whole() };
        if path.iter().any(|&i| l.nodes[i].piece == 0) {
            return whole();
        }
        let letters = spelling::clusters(w);
        path.iter().map(|&i| letters[l.nodes[i].pos..l.nodes[i].pos + l.nodes[i].len].concat()).collect()
    }

    pub fn len(&self) -> usize {
        self.model.pieces.len()
    }

    pub fn is_empty(&self) -> bool {
        self.model.pieces.is_empty()
    }
}

fn seeds(words: &[Vec<u32>], o: &UnigramOpts) -> Vec<(Vec<u32>, f64)> {
    let mut flat: Vec<u32> = Vec::new();
    let mut chars: FxHashMap<u32, u32> = FxHashMap::default();
    for w in words {
        flat.extend_from_slice(w);
        flat.push(0);
        for &c in w {
            *chars.entry(c).or_insert(0) += 1;
        }
    }
    let mut by_count: Vec<(u32, u32)> = chars.into_iter().map(|(c, n)| (n, c)).collect();
    by_count.sort_unstable_by(|a, b| b.cmp(a));
    let mut subs: Vec<(u32, &[u32])> = repeats(&flat)
        .into_iter()
        .filter(|&(_, len, _)| len > 1 && len <= o.max_piece)
        .map(|(at, len, freq)| (freq as u32 * len as u32, &flat[at..at + len]))
        .filter(|(_, s)| !s.contains(&0))
        .collect();
    subs.sort_unstable_by(|a, b| b.cmp(a));
    let mut out: Vec<(Vec<u32>, f64)> = by_count.into_iter().map(|(n, c)| (vec![c], n as f64)).collect();
    for (score, s) in subs {
        if out.len() >= o.seed_size {
            break;
        }
        out.push((s.to_vec(), score as f64));
    }
    let sum: f64 = out.iter().map(|p| p.1).sum();
    let logsum = num::ln(sum);
    for p in &mut out {
        p.1 = num::ln(p.1) - logsum;
    }
    out
}

fn m_step(pieces: &[(Vec<u32>, f64)], expected: &[f64]) -> Vec<(Vec<u32>, f64)> {
    let mut kept: Vec<(Vec<u32>, f64)> = Vec::with_capacity(pieces.len());
    let mut sum = 0.0;
    for (i, ((p, _), &f)) in pieces.iter().zip(expected).enumerate() {
        if i == 0 {
            kept.push((p.clone(), f64::NAN));
            continue;
        }
        if f < 0.5 {
            continue;
        }
        kept.push((p.clone(), f));
        sum += f;
    }
    let logsum = digamma(sum);
    kept.into_iter().map(|(p, c)| (p, digamma(c) - logsum)).collect()
}

fn prune(
    model: &Model,
    pieces: &[(Vec<u32>, f64)],
    words: &[Vec<u32>],
    desired: usize,
    shrinking: f64,
) -> Vec<(Vec<u32>, f64)> {
    let n = pieces.len();
    let mut always_keep = vec![true; n];
    let mut alternatives: Vec<Vec<u32>> = vec![Vec::new(); n];
    let mut buf = Vec::new();
    // how each piece resegments without itself: its second-best path
    for (id, (p, _)) in pieces.iter().enumerate().skip(1) {
        let l = model.lattice(p, &mut buf);
        let Some(whole) = l.begin[0].iter().copied().find(|&i| l.nodes[i].len == p.len()) else { continue };
        let Some((alt, path)) = l.viterbi(Some(whole)) else { continue };
        if alt > l.nodes[whole].score {
            always_keep[id] = false;
        } else {
            alternatives[id] = path.iter().map(|&i| l.nodes[i].piece).collect();
        }
    }
    let mut freq = vec![0.0f64; n];
    let mut inverted: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (k, w) in words.iter().enumerate() {
        let l = model.lattice(w, &mut buf);
        if let Some((_, path)) = l.viterbi(None) {
            for i in path {
                let id = l.nodes[i].piece as usize;
                freq[id] += 1.0;
                inverted[id].push(k);
            }
        }
    }
    let vsum = words.len() as f64;
    let sum: f64 = freq.iter().sum();
    let logsum = num::ln(sum);
    let mut candidates: Vec<(usize, f64)> = Vec::new();
    let mut kept: Vec<(Vec<u32>, f64)> = vec![pieces[0].clone()];
    for (id, p) in pieces.iter().enumerate().skip(1) {
        if freq[id] == 0.0 && !always_keep[id] {
            continue;
        }
        if alternatives[id].is_empty() {
            kept.push(p.clone());
            continue;
        }
        let f = inverted[id].len() as f64;
        if f == 0.0 {
            continue;
        }
        let f = f / vsum;
        let logprob = num::ln(freq[id]) - logsum;
        // HF scales by the number of pieces, not of alternatives
        let logsum_alt = num::ln(sum + freq[id] * (n - 1) as f64);
        let logprob_alt: f64 = alternatives[id].iter().map(|&a| num::ln(freq[a as usize] + freq[id]) - logsum_alt).sum();
        candidates.push((id, f * (logprob - logprob_alt)));
    }
    let size = desired.max((n as f64 * shrinking) as usize);
    candidates.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    for (id, _) in candidates {
        if kept.len() == size {
            break;
        }
        kept.push(pieces[id].clone());
    }
    kept
}

/// Every letter, then the trained pieces in model order up to `vocab`, best
/// score first.
fn finalize(model: &Model, required: &[u32], vocab: usize) -> Model {
    let scores: FxHashMap<&[u32], f64> = model.pieces.iter().skip(1).map(|(p, s)| (p.as_slice(), *s)).collect();
    let mut inserted: FxHashSet<Vec<u32>> = FxHashSet::default();
    let mut out: Vec<(Vec<u32>, f64)> = Vec::new();
    let mut penalty = 0.0;
    for &c in required {
        let s = match scores.get([c].as_slice()) {
            Some(&s) => s,
            None => {
                let s = model.min_score + penalty;
                penalty += 0.0001;
                s
            }
        };
        inserted.insert(vec![c]);
        out.push((vec![c], s));
    }
    for (p, s) in model.pieces.iter().skip(1) {
        if !inserted.insert(p.clone()) {
            continue;
        }
        out.push((p.clone(), if s.is_nan() { 0.0 } else { *s }));
        if out.len() == vocab - 1 {
            break;
        }
    }
    out.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let mut pieces = vec![(Vec::new(), 0.0)];
    pieces.extend(out);
    Model::new(pieces)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AffixOpts {
    /// Lemmas that must propose an affix.
    pub min_lemmas: u32,
    /// Letters two forms must share, and a stripped word must keep.
    pub stem: usize,
    pub max_affix: usize,
    pub max_prefixes: usize,
    pub max_suffixes: usize,
}

impl Default for AffixOpts {
    fn default() -> Self {
        Self { min_lemmas: 5, stem: 3, max_affix: 5, max_prefixes: 2, max_suffixes: 3 }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Affixes {
    pub prefixes: FxHashSet<String>,
    pub suffixes: FxHashSet<String>,
    pub opts: AffixOpts,
}

impl Affixes {
    /// From each lemma's distinct linked forms ([`crate::check::linked_forms`]).
    pub fn learn<'a, L, F>(lemmas: L, o: AffixOpts) -> Self
    where
        L: IntoIterator<Item = F>,
        F: IntoIterator<Item = &'a str>,
    {
        let (mut suf, mut pre): (FxHashMap<String, u32>, FxHashMap<String, u32>) = Default::default();
        for forms in lemmas {
            let mut cl: Vec<Vec<&str>> = forms.into_iter().map(spelling::clusters).collect();
            cl.sort_unstable();
            cl.dedup();
            let (mut ss, mut ps): (FxHashSet<String>, FxHashSet<String>) = Default::default();
            for i in 0..cl.len() {
                for j in i + 1..cl.len() {
                    let (x, y) = (&cl[i], &cl[j]);
                    let k = x.iter().zip(y.iter()).take_while(|(a, b)| a == b).count();
                    if k >= o.stem {
                        for r in [&x[k..], &y[k..]] {
                            if !r.is_empty() && r.len() <= o.max_affix {
                                ss.insert(r.concat());
                            }
                        }
                    }
                    let k = x.iter().rev().zip(y.iter().rev()).take_while(|(a, b)| a == b).count();
                    if k >= o.stem {
                        for r in [&x[..x.len() - k], &y[..y.len() - k]] {
                            if !r.is_empty() && r.len() <= o.max_affix {
                                ps.insert(r.concat());
                            }
                        }
                    }
                }
            }
            for s in ss {
                *suf.entry(s).or_insert(0) += 1;
            }
            for p in ps {
                *pre.entry(p).or_insert(0) += 1;
            }
        }
        let keep = |m: FxHashMap<String, u32>| m.into_iter().filter(|&(_, n)| n >= o.min_lemmas).map(|(a, _)| a).collect();
        Self { prefixes: keep(pre), suffixes: keep(suf), opts: o }
    }

    /// Prefixes, the rest, suffixes: the longest known affix first, each
    /// leaving at least `stem` letters.
    pub fn segment(&self, w: &str) -> Vec<String> {
        let o = &self.opts;
        let mut cl = spelling::clusters(w);
        let mut head: Vec<String> = Vec::new();
        let mut tail: Vec<String> = Vec::new();
        for _ in 0..o.max_prefixes {
            let top = o.max_affix.min(cl.len().saturating_sub(o.stem));
            let Some(n) = (1..=top).rev().find(|&n| self.prefixes.contains(&cl[..n].concat())) else { break };
            head.push(cl[..n].concat());
            cl.drain(..n);
        }
        for _ in 0..o.max_suffixes {
            let top = o.max_affix.min(cl.len().saturating_sub(o.stem));
            let Some(n) = (1..=top).rev().find(|&n| self.suffixes.contains(&cl[cl.len() - n..].concat())) else { break };
            tail.insert(0, cl[cl.len() - n..].concat());
            cl.truncate(cl.len() - n);
        }
        head.push(cl.concat());
        head.extend(tail);
        head
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEMS: [&str; 8] = ["lemb", "pemp", "tamp", "konk", "sung", "fwal", "bomb", "lim"];

    /// Every stem with each of four prefixes and four endings.
    fn types() -> Vec<String> {
        let mut out = Vec::new();
        for s in STEMS {
            for p in ["", "ba", "aba", "uku"] {
                for e in ["a", "ile", "ela", "eshe"] {
                    out.push(format!("{p}{s}{e}"));
                }
            }
        }
        out
    }

    #[test]
    fn unigram_splits_off_what_repeats_and_is_deterministic() {
        let t = types();
        let ws: Vec<&str> = t.iter().map(String::as_str).collect();
        let o = UnigramOpts { vocab: 40, ..UnigramOpts::default() };
        let (a, b) = (Unigram::train(&ws, o), Unigram::train(&ws, o));
        let seg: Vec<Vec<String>> = ws.iter().map(|w| a.segment(w)).collect();
        assert_eq!(seg, ws.iter().map(|w| b.segment(w)).collect::<Vec<_>>());
        for (w, s) in ws.iter().zip(&seg) {
            assert_eq!(s.concat(), *w);
        }
        assert!(seg.iter().filter(|s| s.len() > 1).count() > ws.len() / 2, "{seg:?}");
        // a letter it never saw keeps the word whole
        assert_eq!(a.segment("bazemba"), ["bazemba"]);
    }

    #[test]
    fn unigram_never_splits_a_letter_from_its_marks() {
        let ws = ["नमस्ते", "नमस्कार", "स्तेन", "मस्त", "कार", "नम"];
        let u = Unigram::train(&ws, UnigramOpts { vocab: 12, ..UnigramOpts::default() });
        for w in ws {
            for p in u.segment(w) {
                assert!(!p.starts_with(spelling::is_mark), "{w}: {p}");
            }
        }
    }

    #[test]
    fn affixes_come_from_forms_of_one_lemma() {
        let forms: Vec<Vec<String>> =
            STEMS.iter().map(|s| ["ba", "uku"].iter().flat_map(|p| ["a", "ile"].map(|e| format!("{p}{s}{e}"))).collect()).collect();
        let aff = Affixes::learn(forms.iter().map(|f| f.iter().map(String::as_str)), AffixOpts::default());
        let mut pre: Vec<&str> = aff.prefixes.iter().map(String::as_str).collect();
        let mut suf: Vec<&str> = aff.suffixes.iter().map(String::as_str).collect();
        pre.sort_unstable();
        suf.sort_unstable();
        assert_eq!((pre, suf), (vec!["ba", "uku"], vec!["a", "ile"]));
        assert_eq!(aff.segment("ukusungile"), ["uku", "sung", "ile"]);
        // at least three letters stay
        assert_eq!(aff.segment("bala"), ["bal", "a"]);
        assert_eq!(aff.segment("ile"), ["ile"]);
        assert_eq!(union(&aff.segment("basunga"), &["basung".into(), "a".into()]), ["ba", "sung", "a", "basung"]);
    }
}
