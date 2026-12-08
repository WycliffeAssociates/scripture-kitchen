//! What the check asks of two spellings: how far apart they are, whether one
//! is an inflection of the other, and where a word's letters begin and end.
//!
//! ```text
//! osa("iejuj", "lejuj")            1      a swap counts one edit
//! budget("yesu") / budget("heserone")   1 / 2   edits a near miss may take
//! near("yesuu", "yesu")            true
//! alt.strength("houses", "house")  stems taking both "s" and "" at the end
//! unharakat("كِتَابُ")                "كتاب"   Arabic without its optional vowel signs
//! clusters("नमस्ते")                 ["न", "म", "स्", "ते"]   a letter and its marks
//! ```
//!
//! Lengths and edits are counted in code points, as the lab measured them.

use rustc_hash::FxHashMap;

/// Mn, Mc or Me.
pub fn is_mark(c: char) -> bool {
    mise::unicode::class_of(c).is_mark()
}

/// Letters that are not combining marks.
pub fn base_len(w: &str) -> usize {
    w.chars().filter(|&c| !is_mark(c)).count()
}

/// A letter with the marks and joiners (ZWNJ, ZWJ) after it.
pub fn clusters(w: &str) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    let mut start = 0;
    for (i, c) in w.char_indices() {
        if i > 0 && !(is_mark(c) || c == '\u{200C}' || c == '\u{200D}') {
            out.push(&w[start..i]);
            start = i;
        }
    }
    if !w.is_empty() {
        out.push(&w[start..]);
    }
    out
}

/// Optimal string alignment distance: insert, delete, substitute or swap two
/// neighbours, each one edit.
pub fn osa(a: &[char], b: &[char]) -> usize {
    let (n, m) = (a.len(), b.len());
    let mut prev2 = vec![0usize; m + 1];
    let mut prev: Vec<usize> = (0..=m).collect();
    let mut cur = vec![0usize; m + 1];
    for i in 1..=n {
        cur[0] = i;
        for j in 1..=m {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut x = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                x = x.min(prev2[j - 2] + 1);
            }
            cur[j] = x;
        }
        std::mem::swap(&mut prev2, &mut prev);
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[m]
}

/// Edits a near miss of a form of this many letters may take: none under 4
/// (too many accidental neighbours), 1 up to 7, 2 from 8.
pub fn budget(len: usize) -> usize {
    match len {
        0..=3 => 0,
        4..=7 => 1,
        _ => 2,
    }
}

/// Is `w` a near spelling of the usual form `f`, and not `f` itself?
pub fn near(w: &[char], f: &[char]) -> bool {
    let b = budget(f.len());
    w != f && b > 0 && w.len().abs_diff(f.len()) <= b && osa(w, f) <= b
}

/// The word without Arabic harakat (U+064B–U+065F) or the superscript alef
/// (U+0670): two spellings that differ only there are one word.
pub fn unharakat(w: &[char]) -> Vec<char> {
    w.iter().copied().filter(|&c| !matches!(c, '\u{064B}'..='\u{065F}' | '\u{0670}')).collect()
}

/// A text's affix alternations: for each pair of endings (and of beginnings)
/// of up to 3 letters, how many stems of 3+ letters take both among the
/// project's words. A typo makes one stem, never three.
#[derive(Debug, Clone, Default)]
pub struct Alternations {
    end: FxHashMap<(Vec<char>, Vec<char>), u32>,
    start: FxHashMap<(Vec<char>, Vec<char>), u32>,
}

impl Alternations {
    /// From every distinct word of the text.
    pub fn learn<'a>(words: impl IntoIterator<Item = &'a [char]>) -> Self {
        let words: Vec<&[char]> = words.into_iter().collect();
        let rev: Vec<Vec<char>> = words.iter().map(|w| w.iter().rev().copied().collect()).collect();
        Self { end: table(words.iter().copied()), start: table(rev.iter().map(Vec::as_slice)) }
    }

    /// Stems behind the strongest ending or beginning `a` and `b` differ by.
    pub fn strength(&self, a: &[char], b: &[char]) -> u32 {
        let ra: Vec<char> = a.iter().rev().copied().collect();
        let rb: Vec<char> = b.iter().rev().copied().collect();
        pair(a, b, &self.end).max(pair(&ra, &rb, &self.start))
    }
}

fn table<'a>(words: impl Iterator<Item = &'a [char]>) -> FxHashMap<(Vec<char>, Vec<char>), u32> {
    let mut buckets: FxHashMap<&[char], Vec<&[char]>> = FxHashMap::default();
    for w in words {
        for k in 0..4 {
            if w.len() >= k + 3 {
                let (stem, end) = w.split_at(w.len() - k);
                buckets.entry(stem).or_default().push(end);
            }
        }
    }
    let mut cnt: FxHashMap<(Vec<char>, Vec<char>), u32> = FxHashMap::default();
    for ends in buckets.values_mut() {
        ends.sort_unstable();
        ends.dedup();
        for i in 0..ends.len() {
            for j in i + 1..ends.len() {
                *cnt.entry((ends[i].to_vec(), ends[j].to_vec())).or_insert(0) += 1;
            }
        }
    }
    cnt
}

fn pair(a: &[char], b: &[char], table: &FxHashMap<(Vec<char>, Vec<char>), u32>) -> u32 {
    let n = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let mut best = 0;
    for back in 0..3 {
        if n < back + 3 {
            break;
        }
        let (x, y) = (&a[n - back..], &b[n - back..]);
        if x.len() > 3 || y.len() > 3 {
            continue;
        }
        let k = if x <= y { (x.to_vec(), y.to_vec()) } else { (y.to_vec(), x.to_vec()) };
        best = best.max(table.get(&k).copied().unwrap_or(0));
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(s: &str) -> Vec<char> {
        s.chars().collect()
    }

    #[test]
    fn edit_distance_counts_a_swap_as_one() {
        assert_eq!(osa(&c("iejuj"), &c("lejuj")), 1);
        assert_eq!(osa(&c("faith"), &c("fiath")), 1);
        assert_eq!(osa(&c("abc"), &c("xyz")), 3);
        assert_eq!(osa(&c(""), &c("ab")), 2);
        assert_eq!((budget(3), budget(5), budget(9)), (0, 1, 2));
        assert!(near(&c("yesuu"), &c("yesu")));
        assert!(!near(&c("yesu"), &c("yesu")));
        assert!(!near(&c("abd"), &c("abc")));
    }

    #[test]
    fn alternations_count_stems_not_words() {
        let ws: Vec<Vec<char>> = ["house", "houses", "horse", "horses", "cat", "cats", "dog", "dogs", "kitten"]
            .iter()
            .map(|w| c(w))
            .collect();
        let alt = Alternations::learn(ws.iter().map(Vec::as_slice));
        // "s" against "" after house, horse, cat and dog
        assert_eq!(alt.strength(&c("houses"), &c("house")), 4);
        assert_eq!(alt.strength(&c("kittens"), &c("kitten")), 4);
        assert_eq!(alt.strength(&c("kitten"), &c("kitter")), 0);
    }

    #[test]
    fn clusters_keep_marks_with_their_letter() {
        assert_eq!(clusters("नमस्ते"), ["न", "म", "स्", "ते"]);
        assert_eq!(clusters("e\u{301}a"), ["e\u{301}", "a"]);
        assert_eq!(clusters(""), Vec::<&str>::new());
        assert_eq!(base_len("स्ते"), 2);
        assert_eq!(unharakat(&c("كِتَابُ")), c("كتاب"));
    }
}
