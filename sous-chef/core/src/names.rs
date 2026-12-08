//! An on-request reviewer action, not a channel: spellings of one name.
//!
//! ```text
//! name_groups(Bemba, source: en_ulb)
//!   → Aaroni 207   Aroni 139 confirmed · Aarone 16 confirmed · Aaron 10 confirmed
//!   → Aramu 152    Abramu 55 dropped · Adamu 19 dropped
//! ```
//!
//! See `names.md`.

use rustc_hash::{FxHashMap, FxHashSet};

use crate::alignment::{Crosswalk, pair_keys, pair_keys_across};
use crate::judge::{JudgingConfig, TerminalTable};
use crate::source_copy::word_hash;
use crate::substrate::{FollowCounts, FollowKey};
use crate::words::{Before, Form, for_each_word};
use crate::{BookKey, ProjectedBook, Verse, VerseKey};

/// Plain knobs: nothing here is judged or published.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NameConfig {
    /// A word is a likely name when at least this share of its free cased
    /// occurrences are Title, in basis points.
    pub share_bp: u32,
    /// A likely name needs this many free Title occurrences.
    pub min_free: u32,
    /// A target spelling shorter than this is never compared.
    pub min_scalars: usize,
    /// Two spellings at least this long may be two edits apart.
    pub long_at: usize,
    /// Verse references kept per spelling.
    pub max_refs: usize,
}

impl Default for NameConfig {
    fn default() -> Self {
        Self {
            share_bp: 9_000,
            min_free: 1,
            min_scalars: 4,
            long_at: 8,
            max_refs: 3,
        }
    }
}

/// One spelling a target writes as a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spelling {
    /// Case-folded.
    pub text: String,
    /// The first Title occurrence as written.
    pub shown: String,
    pub count: u32,
    pub refs: Vec<String>,
    /// `(book slot, verse ordinal)` of every occurrence, ascending.
    verses: Vec<(u32, u32)>,
}

/// Every likely name of a target corpus, with where each occurs.
#[derive(Debug, Clone, Default)]
pub struct TargetNames {
    pub spellings: Vec<Spelling>,
    books: Vec<(BookKey, Box<[VerseKey]>)>,
}

#[derive(Default)]
struct WordTally {
    text: String,
    shown: Option<String>,
    count: u32,
    refs: Vec<String>,
    verses: Vec<(u32, u32)>,
}

/// One walk's counts: every word's occurrences by what stood before it, and
/// the handoffs a terminal table learns from.
#[derive(Default)]
struct Walk {
    index: FxHashMap<String, usize>,
    words: Vec<WordTally>,
    before: FxHashMap<(usize, Before), [u32; 2]>,
    follows: FxHashMap<FollowKey, [u32; 3]>,
}

impl Walk {
    fn book(
        &mut self,
        slot: u32,
        book: &impl ProjectedBook,
        verses: &[Verse],
        max_refs: usize,
        mut seen: impl FnMut(usize, Form, Option<usize>),
    ) {
        let text = book.text();
        let key = book.key();
        for_each_word(text, verses, |word| {
            let written = &text[word.from as usize..word.to as usize];
            let folded: String = written.chars().map(fold).collect();
            let at = match self.index.get(&folded) {
                Some(&at) => at,
                None => {
                    self.index.insert(folded.clone(), self.words.len());
                    self.words.push(WordTally {
                        text: folded,
                        ..WordTally::default()
                    });
                    self.words.len() - 1
                }
            };
            let ordinal = verses
                .partition_point(|verse| verse.text().from() <= word.from)
                .checked_sub(1);
            let tally = &mut self.words[at];
            tally.count += 1;
            if word.form == Form::Title && tally.shown.is_none() {
                tally.shown = Some(written.to_string());
            }
            if let Some(ordinal) = ordinal {
                let entry = (slot, ordinal as u32);
                if tally.verses.last() != Some(&entry) {
                    tally.verses.push(entry);
                    if tally.refs.len() < max_refs
                        && let Some(verse) = word.verse
                    {
                        tally.refs.push(format!("{key} {verse}"));
                    }
                }
            }
            let cased = word.form != Form::Uncased;
            let counts = self.before.entry((at, word.before)).or_default();
            counts[0] += u32::from(word.form == Form::Title);
            counts[1] += u32::from(cased);
            if let Before::Glyph(glyph) = word.before {
                let case = match word.form {
                    Form::Uncased => 2,
                    Form::Lower => 1,
                    Form::Title | Form::Upper => 0,
                    Form::Mixed => {
                        usize::from(!written.chars().next().is_some_and(char::is_uppercase))
                    }
                };
                self.follows.entry(glyph).or_default()[case] += 1;
            }
            seen(at, word.form, ordinal);
        });
    }

    fn table(&self) -> TerminalTable {
        let mut follows: Vec<(FollowKey, FollowCounts)> = self
            .follows
            .iter()
            .map(|(key, counts)| (*key, FollowCounts::new(*counts)))
            .collect();
        follows.sort_unstable_by_key(|entry| entry.0);
        let config = JudgingConfig::default();
        TerminalTable::learn(&follows, &config.shared, &config.casing)
    }

    /// `(title, cased)` in free positions, per word.
    fn free(&self, table: &TerminalTable) -> Vec<(u32, u32)> {
        let mut out = vec![(0, 0); self.words.len()];
        for ((at, before), [title, cased]) in &self.before {
            if before.is_free(table) {
                out[*at].0 += title;
                out[*at].1 += cased;
            }
        }
        out
    }
}

fn fold(scalar: char) -> char {
    scalar.to_lowercase().next().unwrap_or(scalar)
}

fn is_name(title: u32, cased: u32, config: &NameConfig) -> bool {
    title >= config.min_free
        && u64::from(title) * 10_000 >= u64::from(config.share_bp) * u64::from(cased)
}

impl TargetNames {
    /// One walk over every book, then the corpus's own terminal table decides
    /// which positions are free.
    pub fn of<B: ProjectedBook>(books: &[B], config: &NameConfig) -> Self {
        let mut walk = Walk::default();
        let mut keys = Vec::with_capacity(books.len());
        for (slot, book) in books.iter().enumerate() {
            let verses: Vec<Verse> = book.verses().collect();
            walk.book(slot as u32, book, &verses, config.max_refs, |_, _, _| {});
            keys.push((book.key(), verses.iter().map(|verse| verse.key()).collect()));
        }
        let free = walk.free(&walk.table());
        let spellings = walk
            .words
            .into_iter()
            .zip(free)
            .filter(|(word, (title, cased))| {
                is_name(*title, *cased, config) && word.text.chars().count() >= config.min_scalars
            })
            .map(|(word, _)| Spelling {
                shown: word.shown.unwrap_or_else(|| word.text.clone()),
                text: word.text,
                count: word.count,
                refs: word.refs,
                verses: word.verses,
            })
            .collect();
        Self {
            spellings,
            books: keys,
        }
    }
}

/// One reference book's likely-name lane: per verse, the hashes of the words
/// it writes Title, less those the book writes lowercase where the capital is
/// free (`The`, `And`).
///
/// Index-aligned with [`crate::source_lengths`] over the same book.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceNames {
    hashes: Box<[u32]>,
    spans: Box<[(u32, u32)]>,
    /// `(hash, free Title, free cased)` of every word in `hashes`, ascending.
    tally: Box<[(u32, u32, u32)]>,
}

impl SourceNames {
    pub fn of(book: &impl ProjectedBook) -> Self {
        let verses: Vec<Verse> = book.verses().collect();
        let mut walk = Walk::default();
        let mut seen: Vec<(usize, usize)> = Vec::new();
        walk.book(0, book, &verses, 0, |at, form, ordinal| {
            if form == Form::Title
                && let Some(ordinal) = ordinal
            {
                seen.push((at, ordinal));
            }
        });
        let free = walk.free(&walk.table());
        let hash: Vec<u32> = walk
            .words
            .iter()
            .map(|word| word_hash(&word.text))
            .collect();
        let config = NameConfig::default();
        let mut per_verse: Vec<Vec<u32>> = vec![Vec::new(); verses.len()];
        let mut kept: FxHashSet<usize> = FxHashSet::default();
        for (at, ordinal) in seen {
            let (title, cased) = free[at];
            if cased == 0 || is_name(title, cased, &config) {
                per_verse[ordinal].push(hash[at]);
                kept.insert(at);
            }
        }
        let mut hashes = Vec::new();
        let mut spans = Vec::with_capacity(verses.len());
        for mut verse in per_verse {
            verse.sort_unstable();
            verse.dedup();
            spans.push((hashes.len() as u32, verse.len() as u32));
            hashes.extend(verse);
        }
        let mut tally: Vec<(u32, u32, u32)> = kept
            .into_iter()
            .map(|at| (hash[at], free[at].0, free[at].1))
            .collect();
        tally.sort_unstable();
        Self {
            hashes: hashes.into(),
            spans: spans.into(),
            tally: tally.into(),
        }
    }

    pub fn verse(&self, index: usize) -> &[u32] {
        self.spans.get(index).map_or(&[], |&(start, len)| {
            &self.hashes[start as usize..(start + len) as usize]
        })
    }

    pub fn len(&self) -> usize {
        self.spans.len()
    }

    pub fn is_empty(&self) -> bool {
        self.spans.is_empty()
    }

    /// Inline size plus the three lanes.
    pub fn resident_bytes(&self) -> usize {
        size_of::<Self>()
            + size_of_val(&*self.hashes)
            + size_of_val(&*self.spans)
            + size_of_val(&*self.tally)
    }
}

/// One reference book beside the target book of the same key.
pub struct NameSource<'a> {
    pub book: BookKey,
    /// Index-aligned with `names`.
    pub verses: &'a [VerseKey],
    pub names: &'a SourceNames,
    pub crosswalk: Option<&'a dyn Crosswalk>,
}

/// What the source says about a variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Verdict {
    /// The variant's verses and the head's name the same source name most.
    Confirmed,
    /// They name different source names most: two people, not two spellings.
    Dropped,
    /// No source, an uncased one, or no source name in one spelling's verses.
    Unconfirmed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameVariant {
    pub spelling: Spelling,
    pub distance: u8,
    pub verdict: Verdict,
}

/// The commonest spelling and every likely name within reach of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameGroup {
    pub head: Spelling,
    pub variants: Vec<NameVariant>,
}

/// Spellings one edit apart, or two when both are long, grouped under the
/// commonest; each variant judged against `sources` when there are any.
///
/// Groups are ordered by head count descending, then text; variants by count
/// descending, then text.
pub fn name_groups(
    target: &TargetNames,
    sources: &[NameSource<'_>],
    config: &NameConfig,
) -> Vec<NameGroup> {
    let spellings = &target.spellings;
    let mut order: Vec<usize> = (0..spellings.len()).collect();
    order.sort_by(|&a, &b| {
        spellings[b]
            .count
            .cmp(&spellings[a].count)
            .then_with(|| spellings[a].text.cmp(&spellings[b].text))
    });
    let mut rank = vec![0; spellings.len()];
    for (at, &index) in order.iter().enumerate() {
        rank[index] = at;
    }
    let texts: Vec<&str> = spellings
        .iter()
        .map(|spelling| spelling.text.as_str())
        .collect();
    let mut near: Vec<Vec<(usize, u8)>> = vec![Vec::new(); spellings.len()];
    for (a, b, distance) in neighbours(&texts, config) {
        near[a].push((b, distance));
        near[b].push((a, distance));
    }
    let mut head_of: Vec<Option<(usize, u8)>> = vec![None; spellings.len()];
    let mut is_head = vec![false; spellings.len()];
    for &index in &order {
        let joined = near[index]
            .iter()
            .filter(|(other, _)| is_head[*other])
            .min_by_key(|(other, _)| rank[*other])
            .copied();
        match joined {
            Some(head) => head_of[index] = Some(head),
            None => is_head[index] = true,
        }
    }
    let judge = Judge::new(target, sources, config);
    let mut groups: Vec<(usize, Vec<NameVariant>)> = Vec::new();
    let mut slot: FxHashMap<usize, usize> = FxHashMap::default();
    for &index in &order {
        let Some((head, distance)) = head_of[index] else {
            continue;
        };
        let at = *slot.entry(head).or_insert_with(|| {
            groups.push((head, Vec::new()));
            groups.len() - 1
        });
        groups[at].1.push(NameVariant {
            spelling: spellings[index].clone(),
            distance,
            verdict: judge.verdict(&spellings[head], &spellings[index]),
        });
    }
    groups.sort_by_key(|(head, _)| rank[*head]);
    groups
        .into_iter()
        .map(|(head, variants)| NameGroup {
            head: spellings[head].clone(),
            variants,
        })
        .collect()
}

/// One target book's source verses: `(start, len)` into `rows` per target
/// verse.
struct Paired<'a> {
    spans: Vec<(u32, u32)>,
    rows: Vec<u32>,
    names: &'a SourceNames,
}

/// Every source name a target verse pairs with, per target book slot.
struct Judge<'a> {
    paired: Vec<Option<Paired<'a>>>,
    names: FxHashSet<u32>,
}

impl<'a> Judge<'a> {
    fn new(target: &TargetNames, sources: &[NameSource<'a>], config: &NameConfig) -> Self {
        let mut totals: FxHashMap<u32, (u32, u32)> = FxHashMap::default();
        for source in sources {
            for &(hash, title, cased) in source.names.tally.iter() {
                let total = totals.entry(hash).or_default();
                total.0 += title;
                total.1 += cased;
            }
        }
        let names = totals
            .into_iter()
            .filter(|(_, (title, cased))| is_name(*title, *cased, config))
            .map(|(hash, _)| hash)
            .collect();
        let paired = target
            .books
            .iter()
            .map(|(book, keys)| {
                let source = sources.iter().find(|source| source.book == *book)?;
                let mut spans = vec![(0, 0); keys.len()];
                let mut flat: Vec<u32> = Vec::new();
                let mut unit = |_: VerseKey, left: &[usize], right: &[usize]| {
                    for &at in left {
                        let start = flat.len() as u32;
                        flat.extend(right.iter().map(|&row| row as u32));
                        spans[at] = (start, flat.len() as u32 - start);
                    }
                };
                let mut facts = Vec::new();
                match source.crosswalk {
                    None => pair_keys(*book, keys, source.verses, &mut unit, &mut facts),
                    Some(walk) => {
                        pair_keys_across(*book, keys, source.verses, walk, &mut unit, &mut facts)
                    }
                }
                Some(Paired {
                    spans,
                    rows: flat,
                    names: source.names,
                })
            })
            .collect();
        Self { paired, names }
    }

    /// The source names most often in this spelling's paired verses, each
    /// counted once per target verse.
    fn top(&self, spelling: &Spelling) -> Vec<u32> {
        let mut counts: FxHashMap<u32, u32> = FxHashMap::default();
        let mut verse: Vec<u32> = Vec::new();
        for &(book, ordinal) in &spelling.verses {
            let Some(Some(Paired { spans, rows, names })) = self.paired.get(book as usize) else {
                continue;
            };
            let (start, len) = spans[ordinal as usize];
            verse.clear();
            for &row in &rows[start as usize..(start + len) as usize] {
                verse.extend(
                    names
                        .verse(row as usize)
                        .iter()
                        .filter(|hash| self.names.contains(hash)),
                );
            }
            verse.sort_unstable();
            verse.dedup();
            for hash in &verse {
                *counts.entry(*hash).or_default() += 1;
            }
        }
        let most = counts.values().copied().max().unwrap_or(0);
        let mut top: Vec<u32> = counts
            .into_iter()
            .filter(|(_, count)| *count == most)
            .map(|(hash, _)| hash)
            .collect();
        top.sort_unstable();
        top
    }

    fn verdict(&self, head: &Spelling, variant: &Spelling) -> Verdict {
        if self.names.is_empty() {
            return Verdict::Unconfirmed;
        }
        let (head, variant) = (self.top(head), self.top(variant));
        if head.is_empty() || variant.is_empty() {
            Verdict::Unconfirmed
        } else if head.iter().any(|hash| variant.binary_search(hash).is_ok()) {
            Verdict::Confirmed
        } else {
            Verdict::Dropped
        }
    }
}

/// Every pair of `texts` within reach: `(a, b, distance)` with `a < b`,
/// ascending. One edit apart always; two when both hold `long_at` scalars.
pub fn neighbours(texts: &[&str], config: &NameConfig) -> Vec<(usize, usize, u8)> {
    let chars: Vec<Vec<char>> = texts.iter().map(|text| text.chars().collect()).collect();
    let reach = |word: &[char]| if word.len() >= config.long_at { 2 } else { 1 };
    let mut keys: FxHashMap<Vec<char>, Vec<usize>> = FxHashMap::default();
    let mut scratch: FxHashSet<Vec<char>> = FxHashSet::default();
    for (index, word) in chars.iter().enumerate() {
        scratch.clear();
        deletes(word, reach(word), &mut scratch);
        for key in scratch.drain() {
            keys.entry(key).or_default().push(index);
        }
    }
    let mut out: FxHashSet<(usize, usize)> = FxHashSet::default();
    for indices in keys.values() {
        for (n, &a) in indices.iter().enumerate() {
            for &b in &indices[n + 1..] {
                out.insert((a.min(b), a.max(b)));
            }
        }
    }
    let mut pairs: Vec<(usize, usize, u8)> = out
        .into_iter()
        .filter_map(|(a, b)| {
            let limit = reach(&chars[a]).min(reach(&chars[b]));
            osa_within(&chars[a], &chars[b], limit).map(|distance| (a, b, distance))
        })
        .collect();
    pairs.sort_unstable();
    pairs
}

/// `word` with up to `depth` scalars deleted, itself included.
fn deletes(word: &[char], depth: usize, out: &mut FxHashSet<Vec<char>>) {
    if !out.insert(word.to_vec()) || depth == 0 {
        return;
    }
    for at in 0..word.len() {
        let mut shorter = word.to_vec();
        shorter.remove(at);
        deletes(&shorter, depth - 1, out);
    }
}

/// Optimal string alignment distance when it is at most `limit`, and not 0.
pub fn osa_within(a: &[char], b: &[char], limit: usize) -> Option<u8> {
    if a.len().abs_diff(b.len()) > limit || a == b {
        return None;
    }
    let width = b.len() + 1;
    let mut rows = vec![0usize; 3 * width];
    for (column, cell) in rows[width..2 * width].iter_mut().enumerate() {
        *cell = column;
    }
    for i in 1..=a.len() {
        let (before, rest) = rows.split_at_mut(width);
        let (previous, current) = rest.split_at_mut(width);
        current[0] = i;
        let mut least = current[0];
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut cell = (previous[j] + 1)
                .min(current[j - 1] + 1)
                .min(previous[j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                cell = cell.min(before[j - 2] + 1);
            }
            current[j] = cell;
            least = least.min(cell);
        }
        if least > limit {
            return None;
        }
        rows.rotate_left(width);
    }
    let distance = rows[width + b.len()];
    (distance <= limit).then_some(distance as u8)
}

#[cfg(test)]
mod tests;
