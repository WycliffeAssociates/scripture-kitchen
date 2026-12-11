//! The fast loop: a project's verses, their links, and the HMM that fills the
//! words a save changed, without a rebuild.
//!
//! ```text
//! let mut fl = FastLoop::build(&inputs, Opts::default());   words/1 target words; the HMM with fertility and annealing, gdfa start, union fills
//! let mut fl = FastLoop::build(&inputs, Opts::model2_posterior());   the earlier recipe: posterior start and fills, no fertility
//! fl.update(&input)   → Saved { carried: 14, filled: 3, dropped_vetted: 1 }
//! fl.remove(key)
//! fl.pin(key, pins)   host-supplied links (vetted, or a new cold pass) replace the verse's
//! fl.edits_since_build()                                       the host rebuilds when drift matters
//! ```
//!
//! Start links, per verse: the pinned links the host passes (vetted, else the
//! cold pass), else Model 2's links (grow-diag-final-and of each direction's
//! best, or with [`Opts::model2_posterior`] posterior ≥ τ). A save keeps every link
//! whose target word survived the edit (matched by a longest common
//! subsequence of the old and new words) and fills only the words the edit
//! introduced, from the HMM. Pinned links are never replaced by fills; a
//! vetted link whose word was edited away is dropped and counted.
//!
//! Units are opaque here: a key, source words (an id, a lemma id from 1 and
//! up) and the target text. Pairing verses, versification and the text itself
//! are the host's. The host names a pinned link's source by the word's id, so
//! a pack's or overlay's links go in as they are stored (a MACULA source as
//! `pairing_pack::SourceId::to_u32`); the links the loop hands back index the
//! verse's source words, whose ids say which word each is.

use crate::extract::{best_fwd, best_rev, best_union, links_at};
use crate::hmm::{HmmOpts, HmmState, Links};
use crate::ibm::{self, Aligner, TrainOpts};
use crate::sym;
use rustc_hash::FxHashMap;

/// One source word: the host's id for it, a lemma id (1 and up; 0 is NULL) and
/// whether it is a content word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceWord {
    /// Unique within the verse; what a [`Pin`] names. For a MACULA source,
    /// `pairing_pack::SourceId::to_u32`.
    pub id: u32,
    pub lemma: u32,
    pub content: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Origin {
    /// Confirmed by the team.
    Vetted,
    /// From the trained aligner's server pass.
    Cold,
    /// Filled by this crate's HMM.
    Fast,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Link {
    /// Index into the verse's source words.
    pub source: u32,
    /// Index into the verse's words/1 target words.
    pub target: u32,
    pub conf: f32,
    pub origin: Origin,
}

/// A link the host pins: its source by [`SourceWord::id`], its target by index
/// into the verse's words/1 target words.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pin {
    pub source: u32,
    pub target: u32,
    pub conf: f32,
    pub origin: Origin,
}

/// One verse as the host gives it.
#[derive(Debug, Clone, Copy)]
pub struct UnitInput<'a> {
    pub key: u32,
    pub source: &'a [SourceWord],
    pub target: &'a str,
    /// Vetted or cold-pass links; empty for none. A pin whose source id is not
    /// in the verse, or whose target is past its words, is left out.
    pub pinned: &'a [Pin],
}

/// One verse as the loop holds it.
#[derive(Debug, Clone, PartialEq)]
pub struct Unit {
    pub key: u32,
    pub source: Vec<SourceWord>,
    /// Target word ids (folded words/1 words) and their byte ranges in the text.
    pub words: Vec<u32>,
    pub spans: Vec<(u32, u32)>,
    /// Sorted by (source, target).
    pub links: Vec<Link>,
}

#[derive(Debug, Clone)]
pub struct Opts {
    pub hmm: HmmOpts,
    /// Link threshold on forward × reverse posterior, for Model 2's start and the fills.
    pub tau: f32,
    pub model2_iters: usize,
    /// Model 2's links a verse with nothing pinned starts the HMM from.
    pub start: Start,
    /// The HMM links a verse is filled with.
    pub fill: Fill,
}

impl Default for Opts {
    /// The HMM with fertility and annealing, started from Model 2's
    /// grow-diag-final-and links, filling with the union of each direction's
    /// best links: the cold aligner `hmm::cold`'s union, kept current.
    fn default() -> Self {
        Self { hmm: HmmOpts::best(), tau: 0.1, model2_iters: 5, start: Start::Gdfa, fill: Fill::Union }
    }
}

impl Opts {
    /// The earlier default: the HMM without fertility or annealing, started
    /// from Model 2's links at forward × reverse posterior ≥ τ and filling at
    /// the same cut. Cheaper per save (2.1–2.7 ms against 2.9–3.6), weaker
    /// links on three of four texts (lab finding 69).
    pub fn model2_posterior() -> Self {
        Self { hmm: HmmOpts::default(), start: Start::Posterior, fill: Fill::Posterior, ..Self::default() }
    }
}

/// Which of Model 2's links start the HMM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// Forward × reverse posterior ≥ τ.
    Posterior,
    /// grow-diag-final-and of each direction's best links.
    Gdfa,
}

/// Which HMM links fill a verse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fill {
    /// Forward × reverse posterior ≥ τ.
    Posterior,
    /// The union of each direction's best links, each with the larger of its
    /// forward and reverse posterior as confidence ([`crate::extract::best_union`]).
    Union,
}

/// What one save did to a verse's links.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Saved {
    pub carried: u32,
    pub filled: u32,
    pub dropped_vetted: u32,
}

/// Strings to dense ids; id 0 is the NULL word.
#[derive(Debug, Clone)]
pub struct Vocab {
    ids: FxHashMap<String, u32>,
    strs: Vec<String>,
}

impl Default for Vocab {
    fn default() -> Self {
        let mut v = Self { ids: FxHashMap::default(), strs: Vec::new() };
        v.id("");
        v
    }
}

impl Vocab {
    pub fn id(&mut self, s: &str) -> u32 {
        if let Some(&i) = self.ids.get(s) {
            return i;
        }
        let i = self.strs.len() as u32;
        self.ids.insert(s.to_owned(), i);
        self.strs.push(s.to_owned());
        i
    }

    pub fn word(&self, id: u32) -> &str {
        &self.strs[id as usize]
    }

    pub fn len(&self) -> usize {
        self.strs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.strs.len() <= 1
    }
}

/// words/1 words of `text` as folded ids, with their byte spans.
fn words(vocab: &mut Vocab, text: &str) -> (Vec<u32>, Vec<(u32, u32)>) {
    let mut spans = Vec::new();
    mise::words::for_each_word(text, |a, b| spans.push((a, b)));
    let mut buf = String::new();
    let ids = spans
        .iter()
        .map(|&(a, b)| {
            buf.clear();
            buf.extend(text[a as usize..b as usize].chars().map(mise::words::fold));
            vocab.id(&buf)
        })
        .collect();
    (ids, spans)
}

fn lemmas(src: &[SourceWord]) -> Vec<u32> {
    src.iter().map(|w| w.lemma).collect()
}

fn sorted(mut v: Vec<Link>) -> Vec<Link> {
    v.sort_by_key(|l| (l.source, l.target));
    v
}

/// For each old position, its new position if the word survived: a longest
/// common subsequence, ties to the earliest match.
fn survivors(old: &[u32], new: &[u32]) -> Vec<Option<u32>> {
    let (a, b) = (old.len(), new.len());
    let mut d = vec![0u16; (a + 1) * (b + 1)];
    for i in (0..a).rev() {
        for j in (0..b).rev() {
            d[i * (b + 1) + j] = if old[i] == new[j] {
                d[(i + 1) * (b + 1) + j + 1] + 1
            } else {
                d[(i + 1) * (b + 1) + j].max(d[i * (b + 1) + j + 1])
            };
        }
    }
    let mut out = vec![None; a];
    let (mut i, mut j) = (0, 0);
    while i < a && j < b {
        if old[i] == new[j] {
            out[i] = Some(j as u32);
            i += 1;
            j += 1;
        } else if d[(i + 1) * (b + 1) + j] >= d[i * (b + 1) + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

#[derive(Debug, Clone)]
pub struct FastLoop {
    pub opts: Opts,
    pub vocab: Vocab,
    /// Slot `k` is HMM verse `k`; a removed verse leaves `None`.
    units: Vec<Option<Unit>>,
    index: FxHashMap<u32, usize>,
    state: HmmState,
    edits_since_build: u32,
}

impl FastLoop {
    pub fn build(inputs: &[UnitInput], opts: Opts) -> Self {
        let mut vocab = Vocab::default();
        let mut units: Vec<Unit> = inputs
            .iter()
            .map(|u| {
                let (words, spans) = words(&mut vocab, u.target);
                Unit { key: u.key, source: u.source.to_vec(), words, spans, links: Vec::new() }
            })
            .collect();
        let verses: Vec<(Vec<u32>, Vec<u32>)> = units.iter().map(|u| (lemmas(&u.source), u.words.clone())).collect();
        let fallback = if inputs.iter().any(|u| u.pinned.is_empty()) {
            match opts.start {
                Start::Posterior => model2_links(&verses, vocab.len(), &opts),
                Start::Gdfa => model2_gdfa(&verses, vocab.len(), &opts),
            }
        } else {
            vec![Vec::new(); verses.len()]
        };
        let start: Links = inputs
            .iter()
            .zip(&units)
            .zip(fallback)
            .map(|((input, u), fb)| {
                if input.pinned.is_empty() {
                    fb
                } else {
                    placed(input.pinned, u).iter().map(|l| (l.source as usize, l.target as usize)).collect()
                }
            })
            .collect();
        let state = HmmState::build(&verses, &opts.hmm, &start);
        for ((u, input), (s, t)) in units.iter_mut().zip(inputs).zip(&verses) {
            u.links = if input.pinned.is_empty() {
                fills(&state, s, t, &opts, |_| true)
            } else {
                sorted(placed(input.pinned, u))
            };
        }
        let index = units.iter().enumerate().map(|(i, u)| (u.key, i)).collect();
        Self { opts, vocab, units: units.into_iter().map(Some).collect(), index, state, edits_since_build: 0 }
    }

    /// Replaces (or adds) one verse. Unchanged words and source cost one compare.
    pub fn update(&mut self, input: &UnitInput) -> Saved {
        let (words, spans) = words(&mut self.vocab, input.target);
        let at = self.index.get(&input.key).copied();
        let old = at.and_then(|k| self.units[k].take());
        if let (Some(k), Some(o)) = (at, &old)
            && o.words == words
            && o.source == input.source
            && input.pinned.is_empty()
        {
            self.units[k] = Some(Unit { spans, ..o.clone() });
            return Saved::default();
        }
        let k = at.unwrap_or(self.units.len());
        let src = lemmas(input.source);
        self.state.set(k, &src, &words);
        let mut unit = Unit { key: input.key, source: input.source.to_vec(), words, spans, links: Vec::new() };
        let mut saved = Saved::default();
        if !input.pinned.is_empty() {
            unit.links = sorted(placed(input.pinned, &unit));
        } else {
            let mut keep = Vec::new();
            let mut fresh = vec![true; unit.words.len()];
            if let Some(o) = &old {
                let map = if o.source == unit.source { survivors(&o.words, &unit.words) } else { vec![None; o.words.len()] };
                // A surviving word keeps its links, or stays unlinked: the
                // pass that made them chose that.
                for &j in map.iter().flatten() {
                    fresh[j as usize] = false;
                }
                for l in &o.links {
                    match map[l.target as usize] {
                        Some(j) => keep.push(Link { target: j, ..*l }),
                        None if l.origin == Origin::Vetted => saved.dropped_vetted += 1,
                        None => {}
                    }
                }
            }
            saved.carried = keep.len() as u32;
            let filled = fills(&self.state, &src, &unit.words, &self.opts, |j| fresh[j as usize]);
            saved.filled = filled.len() as u32;
            keep.extend(filled);
            unit.links = sorted(keep);
        }
        if at.is_none() {
            self.index.insert(unit.key, k);
            self.units.push(None);
        }
        self.units[k] = Some(unit);
        self.edits_since_build += 1;
        saved
    }

    pub fn remove(&mut self, key: u32) {
        let Some(k) = self.index.remove(&key) else {
            return;
        };
        self.state.set(k, &[], &[]);
        self.units[k] = None;
        self.edits_since_build += 1;
    }

    /// Replaces a verse's links with the host's (vetted, or a new cold pass)
    /// and returns how many pins were left out: a source id not in the verse,
    /// or a target past its words (all of them when the key is unknown). The
    /// HMM's counts are the verse's text, so they do not change.
    pub fn pin(&mut self, key: u32, pins: &[Pin]) -> usize {
        let Some(u) = self.index.get(&key).and_then(|&k| self.units[k].as_mut()) else {
            return pins.len();
        };
        let l = placed(pins, u);
        let left_out = pins.len() - l.len();
        u.links = sorted(l);
        left_out
    }

    pub fn unit(&self, key: u32) -> Option<&Unit> {
        self.index.get(&key).and_then(|&k| self.units[k].as_ref())
    }

    pub fn units(&self) -> impl Iterator<Item = &Unit> {
        self.units.iter().flatten()
    }

    pub fn edits_since_build(&self) -> u32 {
        self.edits_since_build
    }
}

/// The pins that land in the verse, as links indexing its source words.
fn placed(pins: &[Pin], u: &Unit) -> Vec<Link> {
    let n = u.words.len() as u32;
    pins.iter()
        .filter(|p| p.target < n)
        .filter_map(|p| {
            let i = u.source.iter().position(|s| s.id == p.source)?;
            Some(Link { source: i as u32, target: p.target, conf: p.conf, origin: p.origin })
        })
        .collect()
}

/// HMM links of one verse, as `opts.fill` says, whose target passes `want`.
fn fills(state: &HmmState, src: &[u32], trg: &[u32], opts: &Opts, want: impl Fn(u32) -> bool) -> Vec<Link> {
    let ((pf, nf), (pr, nr)) = state.posteriors(src, trg);
    let (m, n) = (src.len(), trg.len());
    let links = match opts.fill {
        Fill::Posterior => links_at(&pf, &pr, m, n, opts.tau),
        Fill::Union => best_union(&pf, &nf, &pr, &nr, m, n),
    };
    links
        .into_iter()
        .filter(|&(_, j, _)| want(j))
        .map(|(i, j, c)| Link { source: i, target: j, conf: c, origin: Origin::Fast })
        .collect()
}

/// Model 2 trained both ways, and each verse's (forward, reverse) posteriors.
#[allow(clippy::type_complexity)]
fn model2_posteriors(verses: &[(Vec<u32>, Vec<u32>)], n_trg: usize, opts: &Opts) -> impl Iterator<Item = ((Vec<f64>, Vec<f64>), (Vec<f64>, Vec<f64>))> {
    let n_src = verses.iter().flat_map(|(s, _)| s.iter()).map(|&e| e as usize + 1).max().unwrap_or(1);
    let fp: Vec<(&[u32], &[u32])> = verses.iter().map(|(s, t)| (s.as_slice(), t.as_slice())).collect();
    let rp: Vec<(&[u32], &[u32])> = verses.iter().map(|(s, t)| (t.as_slice(), s.as_slice())).collect();
    let o = TrainOpts { aligner: Aligner::Model2, iters: opts.model2_iters, ..TrainOpts::default() };
    let fwd = ibm::train(&fp, n_src, n_trg, o);
    let rev = ibm::train(&rp, n_trg, n_src, o);
    verses.iter().map(move |(s, t)| (fwd.posterior(s, t), rev.posterior(t, s)))
}

/// Model 2 both ways, then posterior ≥ τ links per verse: the start for
/// verses with no pinned links.
pub fn model2_links(verses: &[(Vec<u32>, Vec<u32>)], n_trg: usize, opts: &Opts) -> Links {
    model2_posteriors(verses, n_trg, opts)
        .zip(verses)
        .map(|(((pf, _), (pr, _)), (s, t))| {
            links_at(&pf, &pr, s.len(), t.len(), opts.tau).into_iter().map(|(i, j, _)| (i as usize, j as usize)).collect()
        })
        .collect()
}

/// Model 2 both ways, then grow-diag-final-and of each direction's best links
/// per verse: the default start.
pub fn model2_gdfa(verses: &[(Vec<u32>, Vec<u32>)], n_trg: usize, opts: &Opts) -> Links {
    model2_posteriors(verses, n_trg, opts)
        .zip(verses)
        .map(|(((pf, nf), (pr, nr)), (s, t))| {
            let (m, n) = (s.len(), t.len());
            let pairs = |v: Vec<(u32, u32, f32)>| v.into_iter().map(|(i, j, _)| (i, j)).collect::<Vec<_>>();
            sym::grow_diag_final_and(&pairs(best_fwd(&pf, &nf, m, n)), &pairs(best_rev(&pr, &nr, m, n)))
                .into_iter()
                .map(|(i, j)| (i as usize, j as usize))
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survivors_follow_the_longest_common_subsequence() {
        assert_eq!(survivors(&[1, 2, 3, 4], &[1, 9, 3, 4, 5]), [Some(0), None, Some(2), Some(3)]);
        assert_eq!(survivors(&[1, 2], &[]), [None, None]);
        assert_eq!(survivors(&[], &[1]), Vec::<Option<u32>>::new());
    }
}
