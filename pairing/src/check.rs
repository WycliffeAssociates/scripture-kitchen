//! The consistency check: from a project's links, each lemma's usual
//! renderings, the verses that lack them, and the names spelt off their
//! usual spelling. Every finding is a count with its population, never a
//! verdict.
//!
//! ```text
//! check(&verses, &Inputs { forms, stems, pieces, names, gateway_lacks, others }, &CheckOpts::default())
//!   → [NearMiss { lemma: θεός, unit: ACT 21:20, word: "lsa", usual: "lesa", carried: 1092, of: 1121 },
//!      Missing  { lemma: θεός, unit: TIT 1:7, carried: 1092, of: 1121 },
//!      Name     { lemma: Ἰησοῦς, unit: JHN 18:15, word: "yesy", usual: "yesu", count: 792, of: 855 }]
//!                                                  a Bemba draft, eflomal links
//! ```
//!
//! Each source word keeps one link: the most confident, ties to the target
//! word rarest in the project, then the earlier one. A lemma's usual forms
//! are words it links to confidently at least `min_form_count` times and in
//! `min_form_share` of its links; its usual pieces likewise from the words'
//! pieces, kept only when `piece_spec` of the project's tokens holding the
//! piece link to it. A word carries the lemma when it is a usual form, holds
//! a usual piece, or holds the lemma's letter stem.
//!
//! A lemma is checkable in at least `min_verses` verses when the carrying
//! verses are at least `min_agree` of the others: one missing rendering
//! cannot switch its own check off. A verse that lacks it is a `NearMiss`
//! when a word there is within the edit budget of a form that carries it
//! elsewhere (and passes the gates), else `Missing`. With `guard`, a verse
//! carried only through the stem by a rare word that is a near spelling of a
//! usual form is a `NearMiss` too. The gates: the word is rare and the form
//! common (`gate_freq`), and they do not differ by an affix that alternates
//! across `gate_affix` stems or only in Arabic vowel signs.
//!
//! Priors from other texts drop a `Missing` the caller's evidence explains:
//! the gateway lacks its rendering of the lemma in that verse too, or at
//! least `others_share` of three or more other translations do.
//!
//! Names: for a proper-name lemma, a word linked to it that is rare (at most
//! twice), 4+ letters, not a usual spelling (3+ links and 20% of them), not
//! an affixed form of one, and within the edit budget of one.

use crate::fastloop::{Link, SourceWord};
use crate::spelling::{self, Alternations};
use rustc_hash::{FxHashMap, FxHashSet};

/// One verse as the check reads it: a stable key, the source words, the
/// target word ids (indices into [`Inputs::forms`]) and the links.
#[derive(Debug, Clone, Copy)]
pub struct Verse<'a> {
    pub key: u32,
    pub source: &'a [SourceWord],
    pub words: &'a [u32],
    pub links: &'a [Link],
}

/// What carries a lemma besides its usual forms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Carry {
    /// Usual forms only.
    Forms,
    /// And the lemma's letter stem.
    Stem,
    /// And the lemma's usual pieces.
    Pieces,
    /// And both.
    StemPieces,
}

/// Switches and thresholds. Defaults are the lab's recommended settings
/// (findings v2 with the segmenter): links at confidence 1, stem and pieces,
/// guard, both gates, names, both priors.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CheckOpts {
    /// Read each link's confidence; off counts every link as 1.
    pub read_conf: bool,
    pub carry: Carry,
    pub guard: bool,
    /// A near miss's word occurs at most this often and its form at least 3×
    /// as often; 0 turns the gate off.
    pub gate_freq: u32,
    /// No near miss across an affix alternating in this many stems, or
    /// differing only in Arabic vowel signs; 0 turns the gate off.
    pub gate_affix: u32,
    pub names: bool,
    /// Drop a `Missing` the gateway also lacks ([`Inputs::gateway_lacks`]).
    pub gateway: bool,
    /// Drop a `Missing` at least this share of other translations also lack
    /// ([`Inputs::others`]); 0 turns the prior off.
    pub others_share: f64,
    /// A usual piece needs this share of the project's tokens holding it
    /// linked to the lemma.
    pub piece_spec: f64,
    pub min_verses: usize,
    pub min_agree: f64,
    pub min_conf: f32,
    pub min_form_count: u32,
    pub min_form_share: f64,
}

impl Default for CheckOpts {
    fn default() -> Self {
        Self {
            read_conf: false,
            carry: Carry::StemPieces,
            guard: true,
            gate_freq: 2,
            gate_affix: 3,
            names: true,
            gateway: true,
            others_share: 0.4,
            piece_spec: 0.4,
            min_verses: 5,
            min_agree: 0.85,
            min_conf: 0.7,
            min_form_count: 2,
            min_form_share: 0.10,
        }
    }
}

/// What the check reads beside the verses. Lemma and unit keys are the
/// verses' own.
#[derive(Debug, Clone, Copy)]
pub struct Inputs<'a> {
    /// Word id → its form, one id per distinct form.
    pub forms: &'a [&'a str],
    /// Lemma → letter stem ([`crate::stems`]), for lemmas with a confident
    /// link only ([`linked_forms`]'s keys): a stem for a lemma the aligner
    /// never links surely makes it checkable on the weakest evidence.
    pub stems: &'a FxHashMap<u32, String>,
    /// Word id → its pieces ([`crate::segment`]); a word with none, or past
    /// the end, is one piece.
    pub pieces: &'a [Vec<String>],
    /// Proper-name lemmas, for the names lane.
    pub names: &'a FxHashSet<u32>,
    /// (lemma, unit) where the gateway lacks its rendering of the lemma.
    pub gateway_lacks: &'a FxHashSet<(u32, u32)>,
    /// (lemma, unit) → (other translations lacking it there, translations
    /// that can check the lemma).
    pub others: &'a FxHashMap<(u32, u32), (u32, u32)>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Finding {
    /// The verse lacks the lemma's rendering, or carries it only through a
    /// rare look-alike, and `word` is a near spelling of `usual`.
    NearMiss { lemma: u32, unit: u32, word: u32, usual: u32, carried: u32, of: u32 },
    /// The verse has the lemma and none of its renderings.
    Missing { lemma: u32, unit: u32, carried: u32, of: u32 },
    /// `word`, linked to a proper name, is a near spelling of its usual
    /// spelling `usual`, which has `count` of the name's `of` links.
    Name { lemma: u32, unit: u32, word: u32, usual: u32, count: u32, of: u32 },
}

/// Per verse, per source word: its one link (target index, confidence).
pub fn one_links(verses: &[Verse], freq: &[u32], read_conf: bool) -> Vec<Vec<Option<(u32, f32)>>> {
    verses
        .iter()
        .map(|v| {
            let mut row: Vec<Option<(u32, f32)>> = vec![None; v.source.len()];
            for l in in_range(v) {
                let c = if read_conf { l.conf } else { 1.0 };
                let better = match row[l.source as usize] {
                    None => true,
                    Some((t, bc)) => {
                        let (fw, fb) = (freq[v.words[l.target as usize] as usize], freq[v.words[t as usize] as usize]);
                        c > bc || (c == bc && (fw < fb || (fw == fb && l.target < t)))
                    }
                };
                if better {
                    row[l.source as usize] = Some((l.target, c));
                }
            }
            row
        })
        .collect()
}

fn in_range<'a>(v: &'a Verse) -> impl Iterator<Item = &'a Link> {
    let (m, n) = (v.source.len() as u32, v.words.len() as u32);
    v.links.iter().filter(move |l| l.source < m && l.target < n)
}

/// Occurrences of each word id across the verses.
pub fn frequencies(verses: &[Verse], n_forms: usize) -> Vec<u32> {
    let mut freq = vec![0u32; n_forms];
    for v in verses {
        for &w in v.words {
            freq[w as usize] += 1;
        }
    }
    freq
}

/// Per content lemma, the words its one link reaches at `min_conf` or above:
/// what [`crate::segment::Affixes::learn`] reads.
pub fn linked_forms(verses: &[Verse], n_forms: usize, opts: &CheckOpts) -> FxHashMap<u32, FxHashSet<u32>> {
    let freq = frequencies(verses, n_forms);
    let one = one_links(verses, &freq, opts.read_conf);
    let mut out: FxHashMap<u32, FxHashSet<u32>> = FxHashMap::default();
    for (v, row) in verses.iter().zip(&one) {
        for (w, l) in v.source.iter().zip(row) {
            if let Some((t, c)) = *l
                && w.content
                && c >= opts.min_conf
            {
                out.entry(w.lemma).or_default().insert(v.words[t as usize]);
            }
        }
    }
    out
}

struct Ctx<'a> {
    verses: &'a [Verse<'a>],
    inp: &'a Inputs<'a>,
    o: &'a CheckOpts,
    chars: Vec<Vec<char>>,
    freq: Vec<u32>,
    /// Word id → interned piece ids.
    pieces: Vec<Vec<u32>>,
    rend: FxHashMap<u32, FxHashSet<u32>>,
    prend: FxHashMap<u32, FxHashSet<u32>>,
    alt: Option<Alternations>,
}

impl Ctx<'_> {
    fn use_stem(&self) -> bool {
        matches!(self.o.carry, Carry::Stem | Carry::StemPieces)
    }

    fn use_pieces(&self) -> bool {
        matches!(self.o.carry, Carry::Pieces | Carry::StemPieces)
    }

    fn carries(&self, lemma: u32, w: u32) -> bool {
        if self.rend.get(&lemma).is_some_and(|r| r.contains(&w)) {
            return true;
        }
        if self.use_pieces()
            && let Some(p) = self.prend.get(&lemma)
            && !p.is_empty()
            && self.pieces[w as usize].iter().any(|m| p.contains(m))
        {
            return true;
        }
        self.use_stem() && self.inp.stems.get(&lemma).is_some_and(|s| self.inp.forms[w as usize].contains(s.as_str()))
    }

    fn near(&self, w: u32, f: u32) -> bool {
        spelling::near(&self.chars[w as usize], &self.chars[f as usize])
    }

    fn inflected(&self, w: u32, f: u32) -> bool {
        let (a, b) = (&self.chars[w as usize], &self.chars[f as usize]);
        self.alt.as_ref().is_some_and(|alt| alt.strength(a, b) >= self.o.gate_affix)
            || spelling::unharakat(a) == spelling::unharakat(b)
    }

    fn gates(&self, w: u32, f: u32) -> bool {
        let (fw, ff) = (self.freq[w as usize], self.freq[f as usize]);
        if self.o.gate_freq > 0 && !(fw <= self.o.gate_freq && ff >= 3 * fw) {
            return false;
        }
        !(self.o.gate_affix > 0 && self.inflected(w, f))
    }
}

pub fn check(verses: &[Verse], inp: &Inputs, o: &CheckOpts) -> Vec<Finding> {
    let n_forms = inp.forms.len();
    let freq = frequencies(verses, n_forms);
    let chars: Vec<Vec<char>> = inp.forms.iter().map(|f| f.chars().collect()).collect();
    // first appearance: the tie-break among forms
    let mut rank = vec![u32::MAX; n_forms];
    let mut next = 0;
    for v in verses {
        for &w in v.words {
            if rank[w as usize] == u32::MAX {
                rank[w as usize] = next;
                next += 1;
            }
        }
    }
    let one = one_links(verses, &freq, o.read_conf);
    let sure = |v: &Verse, s: usize, l: &Option<(u32, f32)>| -> Option<u32> {
        l.filter(|&(_, c)| v.source[s].content && c >= o.min_conf).map(|(t, _)| v.words[t as usize])
    };

    let mut sure_forms: FxHashMap<u32, FxHashMap<u32, u32>> = FxHashMap::default();
    for (v, row) in verses.iter().zip(&one) {
        for (s, l) in row.iter().enumerate() {
            if let Some(w) = sure(v, s, l) {
                *sure_forms.entry(v.source[s].lemma).or_default().entry(w).or_insert(0) += 1;
            }
        }
    }
    let rend: FxHashMap<u32, FxHashSet<u32>> = sure_forms
        .into_iter()
        .map(|(lemma, forms)| {
            let tot: u32 = forms.values().sum();
            let kept =
                forms.into_iter().filter(|&(_, n)| usual(n, tot, o)).map(|(w, _)| w).collect::<FxHashSet<u32>>();
            (lemma, kept)
        })
        .collect();

    // pieces, interned by string so one piece is one id whichever word holds it
    let mut piece_ids: FxHashMap<&str, u32> = FxHashMap::default();
    let mut piece_strs: Vec<&str> = Vec::new();
    let mut pieces: Vec<Vec<u32>> = Vec::with_capacity(n_forms);
    for w in 0..n_forms {
        let whole = [inp.forms[w]];
        let ps: Vec<&str> = match inp.pieces.get(w) {
            Some(ps) if !ps.is_empty() => ps.iter().map(String::as_str).collect(),
            _ => whole.to_vec(),
        };
        let mut ids: Vec<u32> = ps
            .into_iter()
            .map(|p| {
                *piece_ids.entry(p).or_insert_with(|| {
                    piece_strs.push(p);
                    piece_strs.len() as u32 - 1
                })
            })
            .collect();
        ids.sort_unstable();
        ids.dedup();
        pieces.push(ids);
    }
    let prend = if matches!(o.carry, Carry::Pieces | Carry::StemPieces) {
        let mut held = vec![0u64; piece_strs.len()];
        for (w, ps) in pieces.iter().enumerate() {
            for &m in ps {
                held[m as usize] += freq[w] as u64;
            }
        }
        let long: Vec<bool> = piece_strs.iter().map(|p| spelling::base_len(p) >= 2).collect();
        let mut linked: FxHashMap<u32, FxHashMap<u32, u32>> = FxHashMap::default();
        let mut links: FxHashMap<u32, u32> = FxHashMap::default();
        for (v, row) in verses.iter().zip(&one) {
            for (s, l) in row.iter().enumerate() {
                if let Some(w) = sure(v, s, l) {
                    let lemma = v.source[s].lemma;
                    *links.entry(lemma).or_insert(0) += 1;
                    for &m in pieces[w as usize].iter().filter(|&&m| long[m as usize]) {
                        *linked.entry(lemma).or_default().entry(m).or_insert(0) += 1;
                    }
                }
            }
        }
        linked
            .into_iter()
            .map(|(lemma, ms)| {
                let nl = links[&lemma];
                let kept = ms
                    .into_iter()
                    .filter(|&(m, n)| usual(n, nl, o) && n as f64 >= o.piece_spec * held[m as usize] as f64)
                    .map(|(m, _)| m)
                    .collect::<FxHashSet<u32>>();
                (lemma, kept)
            })
            .collect()
    } else {
        FxHashMap::default()
    };

    let alt = (o.gate_affix > 0).then(|| {
        Alternations::learn(chars.iter().enumerate().filter(|&(w, _)| freq[w] > 0).map(|(_, c)| c.as_slice()))
    });
    let cx = Ctx { verses, inp, o, chars, freq, pieces, rend, prend, alt };

    // verses per lemma, in verse order
    let mut by_lemma: FxHashMap<u32, Vec<usize>> = FxHashMap::default();
    for (k, v) in verses.iter().enumerate() {
        let mut seen = FxHashSet::default();
        for w in v.source.iter().filter(|w| w.content) {
            if seen.insert(w.lemma) {
                by_lemma.entry(w.lemma).or_default().push(k);
            }
        }
    }
    let mut lemmas: Vec<u32> = by_lemma.keys().copied().collect();
    lemmas.sort_unstable();

    let mut out = Vec::new();
    for lemma in lemmas {
        let vs = &by_lemma[&lemma];
        let has_rend = cx.rend.get(&lemma).is_some_and(|r| !r.is_empty());
        let has_pieces = cx.prend.get(&lemma).is_some_and(|r| !r.is_empty());
        if vs.len() < o.min_verses || !(has_rend || (cx.use_stem() && inp.stems.contains_key(&lemma)) || has_pieces) {
            continue;
        }
        let has: Vec<bool> = vs.iter().map(|&k| verses[k].words.iter().any(|&w| cx.carries(lemma, w))).collect();
        let carried = has.iter().filter(|&&h| h).count() as u32;
        if (carried as f64) < o.min_agree * (vs.len() - 1) as f64 {
            continue;
        }
        let of = vs.len() as u32;
        // forms that carry it anywhere, most used first, for the near misses
        let mut counts: FxHashMap<u32, u32> = FxHashMap::default();
        for (&k, _) in vs.iter().zip(&has).filter(|(_, h)| **h) {
            for &w in verses[k].words.iter().filter(|&&w| cx.carries(lemma, w)) {
                *counts.entry(w).or_insert(0) += 1;
            }
        }
        let mut forms: Vec<(u32, u32)> = counts.into_iter().filter(|&(_, n)| n >= 2).collect();
        forms.sort_unstable_by_key(|&(w, n)| (std::cmp::Reverse(n), rank[w as usize]));
        forms.truncate(20);
        let empty = FxHashSet::default();
        let r = cx.rend.get(&lemma).unwrap_or(&empty);
        for (&k, &h) in vs.iter().zip(&has) {
            let v = &verses[k];
            let hit = if h {
                if !(o.guard && cx.use_stem()) {
                    continue;
                }
                let carriers: Vec<u32> = v.words.iter().copied().filter(|&w| cx.carries(lemma, w)).collect();
                if carriers.iter().any(|w| r.contains(w)) {
                    continue;
                }
                let hit = v.words.iter().filter(|&&w| carriers.contains(&w) && cx.freq[w as usize] <= 2).find_map(|&w| {
                    forms.iter().find(|&&(f, _)| r.contains(&f) && cx.near(w, f) && cx.gates(w, f)).map(|&(f, _)| (w, f))
                });
                if hit.is_none() {
                    continue;
                }
                hit
            } else {
                v.words.iter().find_map(|&w| {
                    forms.iter().find(|&&(f, _)| cx.near(w, f) && cx.gates(w, f)).map(|&(f, _)| (w, f))
                })
            };
            out.push(match hit {
                Some((word, usual)) => Finding::NearMiss { lemma, unit: v.key, word, usual, carried, of },
                None => Finding::Missing { lemma, unit: v.key, carried, of },
            });
        }
    }
    out.retain(|f| match *f {
        Finding::Missing { lemma, unit, .. } => !explained(lemma, unit, inp, o),
        _ => true,
    });
    if o.names {
        out.extend(names_lane(&cx));
    }
    out
}

fn usual(n: u32, tot: u32, o: &CheckOpts) -> bool {
    n >= o.min_form_count && n as f64 >= o.min_form_share * tot as f64
}

fn explained(lemma: u32, unit: u32, inp: &Inputs, o: &CheckOpts) -> bool {
    if o.gateway && inp.gateway_lacks.contains(&(lemma, unit)) {
        return true;
    }
    o.others_share > 0.0
        && inp
            .others
            .get(&(lemma, unit))
            .is_some_and(|&(lack, n)| n >= 3 && lack as f64 / n as f64 >= o.others_share)
}

fn names_lane(cx: &Ctx) -> Vec<Finding> {
    let names = cx.inp.names;
    // per name, its linked words in order of first link, with counts
    let mut spellings: FxHashMap<u32, Vec<(u32, u32)>> = FxHashMap::default();
    let mut targets: Vec<u32> = Vec::new();
    for v in cx.verses {
        for (s, w) in v.source.iter().enumerate() {
            if !names.contains(&w.lemma) {
                continue;
            }
            linked_targets(v, s as u32, &mut targets);
            let sp = spellings.entry(w.lemma).or_default();
            for &t in &targets {
                let word = v.words[t as usize];
                match sp.iter_mut().find(|(x, _)| *x == word) {
                    Some((_, n)) => *n += 1,
                    None => sp.push((word, 1)),
                }
            }
        }
    }
    let usual: FxHashMap<u32, Vec<u32>> = spellings
        .iter()
        .map(|(&l, sp)| {
            let tot: u32 = sp.iter().map(|x| x.1).sum();
            (l, sp.iter().filter(|&&(_, n)| n >= 3 && n as f64 >= 0.2 * tot as f64).map(|x| x.0).collect())
        })
        .collect();
    let mut out = Vec::new();
    let mut seen: FxHashSet<(u32, u32, u32)> = FxHashSet::default();
    for v in cx.verses {
        for (s, sw) in v.source.iter().enumerate() {
            let Some(us) = usual.get(&sw.lemma).filter(|u| !u.is_empty()) else { continue };
            linked_targets(v, s as u32, &mut targets);
            targets.sort_unstable();
            for &t in &targets {
                let w = v.words[t as usize];
                let wc = &cx.chars[w as usize];
                if us.contains(&w) || cx.freq[w as usize] > 2 || wc.len() < 4 {
                    continue;
                }
                let (ws, sp) = (cx.inp.forms[w as usize], &spellings[&sw.lemma]);
                for &f in us {
                    let fs = cx.inp.forms[f as usize];
                    if fs.contains(ws) || ws.contains(fs) {
                        continue;
                    }
                    if cx.o.gate_affix > 0 && cx.inflected(w, f) {
                        continue;
                    }
                    if cx.near(w, f) && seen.insert((sw.lemma, v.key, w)) {
                        let count = sp.iter().find(|x| x.0 == f).map_or(0, |x| x.1);
                        let of = sp.iter().map(|x| x.1).sum();
                        out.push(Finding::Name { lemma: sw.lemma, unit: v.key, word: w, usual: f, count, of });
                        break;
                    }
                }
            }
        }
    }
    out
}

/// The distinct target indices source word `s` links to, in the order the
/// lab's names lane counted them (CPython's iteration order of a small set of
/// ints; ascending whenever the indices stay under 8).
fn linked_targets(v: &Verse, s: u32, out: &mut Vec<u32>) {
    out.clear();
    out.extend(in_range(v).filter(|l| l.source == s).map(|l| l.target));
    *out = int_set_order(out);
}

/// CPython 3's set of non-negative ints: open addressing from slot `x & mask`
/// with 9 linear probes where the table allows, then `i = 5i + 1 + perturb`;
/// grows ×4 once 3/5 full. Iteration walks the slots.
fn int_set_order(xs: &[u32]) -> Vec<u32> {
    const PROBES: usize = 9;
    fn place(table: &mut [Option<u32>], x: u32) -> bool {
        let mask = table.len() - 1;
        let (mut i, mut perturb) = (x as usize & mask, x as usize);
        loop {
            let probes = if i + PROBES <= mask { PROBES } else { 0 };
            for slot in &mut table[i..=i + probes] {
                match *slot {
                    None => {
                        *slot = Some(x);
                        return true;
                    }
                    Some(y) if y == x => return false,
                    Some(_) => {}
                }
            }
            perturb >>= 5;
            i = (i * 5 + 1 + perturb) & mask;
        }
    }
    let mut table: Vec<Option<u32>> = vec![None; 8];
    let mut used = 0usize;
    for &x in xs {
        if place(&mut table, x) {
            used += 1;
            if used * 5 >= (table.len() - 1) * 3 {
                let mut size = 8;
                while size <= used * 4 {
                    size <<= 1;
                }
                let old = std::mem::replace(&mut table, vec![None; size]);
                for y in old.into_iter().flatten() {
                    place(&mut table, y);
                }
            }
        }
    }
    table.into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fastloop::Origin;

    #[test]
    fn small_int_sets_iterate_as_cpython_does() {
        assert_eq!(int_set_order(&[3, 1, 2]), [1, 2, 3]);
        assert_eq!(int_set_order(&[7, 9]), [9, 7]);
        assert_eq!(int_set_order(&[9, 1]), [9, 1]);
        assert_eq!(int_set_order(&[1, 9, 1]), [1, 9]);
        // 1 collides with 33; the fifth int grows the table and 1 lands after 4
        assert_eq!(int_set_order(&[33, 1, 2, 3, 4]), [33, 2, 3, 4, 1]);
        assert_eq!(int_set_order(&[40, 8, 16, 0, 24, 32]), [0, 32, 40, 8, 16, 24]);
    }

    fn link(source: u32, target: u32) -> Link {
        Link { source, target, conf: 1.0, origin: Origin::Cold }
    }

    /// Lemma 1 is rendered "yesu" in nine verses, "yesuu" in one and nothing
    /// in one; lemma 2, a name and no content word, is spelt "abrahamu", once
    /// "abrahamo".
    #[test]
    fn finds_a_near_miss_a_missing_rendering_and_a_name() {
        let forms = ["", "yesu", "yesuu", "na", "abrahamu", "abrahamo"];
        let src = [SourceWord { id: 1, lemma: 1, content: true }, SourceWord { id: 2, lemma: 2, content: false }];
        let mut words: Vec<Vec<u32>> = vec![vec![1, 3, 4]; 9];
        words.push(vec![2, 3, 4]);
        words.push(vec![3, 5]);
        let links: Vec<Vec<Link>> = words
            .iter()
            .map(|w| match w.len() {
                3 => vec![link(0, 0), link(1, 2)],
                _ => vec![link(1, 1)],
            })
            .collect();
        let verses: Vec<Verse> = words
            .iter()
            .zip(&links)
            .enumerate()
            .map(|(k, (w, l))| Verse { key: k as u32 * 10, source: &src, words: w, links: l })
            .collect();
        let names: FxHashSet<u32> = [2].into_iter().collect();
        let (stems, gw, others) = (FxHashMap::default(), FxHashSet::default(), FxHashMap::default());
        let inp = Inputs { forms: &forms, stems: &stems, pieces: &[], names: &names, gateway_lacks: &gw, others: &others };
        let got = check(&verses, &inp, &CheckOpts::default());
        assert_eq!(
            got,
            [
                Finding::NearMiss { lemma: 1, unit: 90, word: 2, usual: 1, carried: 9, of: 11 },
                Finding::Missing { lemma: 1, unit: 100, carried: 9, of: 11 },
                Finding::Name { lemma: 2, unit: 100, word: 5, usual: 4, count: 10, of: 11 },
            ]
        );
        // the gateway lacks lemma 1 in verse 100 too: no finding there
        let gw: FxHashSet<(u32, u32)> = [(1, 100)].into_iter().collect();
        let inp = Inputs { gateway_lacks: &gw, ..inp };
        assert_eq!(check(&verses, &inp, &CheckOpts::default()).len(), 2);
    }
}
