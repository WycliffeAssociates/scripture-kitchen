//! A search hit shown in its words, computed from the text: the index stores none.
//!
//! ```text
//! snippet("Then Melchizedek king of Salem brought out bread", "melchizedek", 4)
//!   → "Then [Melchizedek] king of Salem…"
//! snippet(text, "\"order of melchizedek\"", 12)   → "…priest forever in the [order of Melchizedek]"
//! snippet(text, "bread OR wine", 12)              → the first word either names, in [ ]
//! snippet(text, "melch*", 12)                     → a prefix matches: "[Melchizedek]"
//!
//! plain_query("born-again can't")   → "\"born again\" \"can t\""   each word FTS5 sees, quoted
//! plain_query("NOT (x")             → "\"NOT\" \"x\""               no operators: plain words
//! ```
//!
//! Words are FTS5's unicode61 words: runs of letters and digits, compared
//! lowercased with Latin diacritics removed (`Elōhim` is `elohim`, `θεός`
//! keeps its accent, `ς` is `σ`); a combining mark U+0300–U+036F inside a word
//! is dropped.
//! Operators (`AND OR NOT NEAR`), column filters and `^` are skipped.

use unicode_normalization::UnicodeNormalization;

/// Up to `words` words around the first word the query names, the hit
/// bracketed; the text's first words when it names none.
pub fn snippet(text: &str, query: &str, words: usize) -> String {
    shown(text, query, words).0
}

/// [`snippet`] when the query names a word of the text.
pub fn snippet_hit(text: &str, query: &str, words: usize) -> Option<String> {
    let (out, hit) = shown(text, query, words);
    hit.then_some(out)
}

/// What a person typed as an FTS5 query of plain words: each
/// whitespace-separated piece a quoted phrase of its words, all of them ANDed.
pub fn plain_query(text: &str) -> String {
    text.split_whitespace()
        .map(|piece| {
            tokens(piece)
                .into_iter()
                .map(|word| &piece[word])
                .collect::<Vec<_>>()
                .join(" ")
        })
        .filter(|phrase| !phrase.is_empty())
        .map(|phrase| format!("\"{phrase}\""))
        .collect::<Vec<_>>()
        .join(" ")
}

fn shown(text: &str, query: &str, words: usize) -> (String, bool) {
    let spans = tokens(text);
    let phrases = phrases(query);
    let mut hit: Option<(usize, usize)> = None;
    'find: for at in 0..spans.len() {
        for phrase in &phrases {
            if phrase.is_empty() || at + phrase.len() > spans.len() {
                continue;
            }
            if phrase.iter().enumerate().all(|(n, term)| {
                let word = fold(&text[spans[at + n].clone()]);
                match term.strip_suffix('*') {
                    Some(prefix) => word.starts_with(prefix),
                    None => word == *term,
                }
            }) {
                hit = Some((at, at + phrase.len()));
                break 'find;
            }
        }
    }
    let (from, to) = hit.unwrap_or((0, 0));
    let before = words.saturating_sub(to - from) / 2;
    let first = from.saturating_sub(before);
    let last = (first + words.max(to - from)).min(spans.len());
    if spans.is_empty() {
        return (String::new(), false);
    }
    let mut out = String::new();
    if first > 0 {
        out.push('…');
    }
    let start = spans[first].start;
    let end = spans[last.max(first + 1) - 1].end;
    let mut cursor = start;
    if hit.is_some() {
        out.push_str(&text[cursor..spans[from].start]);
        out.push('[');
        out.push_str(&text[spans[from].start..spans[to - 1].end]);
        out.push(']');
        cursor = spans[to - 1].end;
    }
    out.push_str(&text[cursor..end.max(cursor)]);
    out.extend(text[end..].chars().take_while(|c| {
        !c.is_whitespace()
            && !c.is_alphanumeric()
            && !matches!(c, '(' | '[' | '{' | '“' | '‘' | '«')
    }));
    if last < spans.len() {
        out.push('…');
    }
    (out, hit.is_some())
}

pub(crate) fn tokens(text: &str) -> Vec<core::ops::Range<usize>> {
    let mut out = Vec::new();
    let mut start = None;
    for (at, c) in text.char_indices() {
        match (
            c.is_alphanumeric() || (start.is_some() && is_diacritic(c)),
            start,
        ) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                out.push(from..at);
                start = None;
            }
            _ => {}
        }
    }
    if let Some(from) = start {
        out.push(from..text.len());
    }
    out
}

pub(crate) fn fold(word: &str) -> String {
    let mut out = String::with_capacity(word.len());
    for c in word.chars().flat_map(char::to_lowercase) {
        if is_latin(c) {
            let mut parts = core::iter::once(c).nfd();
            out.extend(parts.next());
            out.extend(parts.filter(|c| !is_diacritic(*c)));
        } else if !is_diacritic(c) {
            out.push(if c == 'ς' { 'σ' } else { c });
        }
    }
    out
}

fn is_diacritic(c: char) -> bool {
    ('\u{300}'..='\u{36f}').contains(&c)
}

fn is_latin(c: char) -> bool {
    matches!(c, '\u{c0}'..='\u{24f}' | '\u{1e00}'..='\u{1eff}')
}

/// `"order of melchizedek" bread*` → [[order, of, melchizedek], [bread*]].
fn phrases(query: &str) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    for (n, part) in query.split('"').enumerate() {
        let terms: Vec<String> = part
            .split(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | '^' | '+'))
            .filter(|t| !t.is_empty() && !matches!(*t, "AND" | "OR" | "NOT" | "NEAR"))
            .map(|t| t.rsplit(':').next().unwrap_or(t))
            .map(|t| {
                let star = t.ends_with('*');
                let word: String = t.chars().filter(|c| c.is_alphanumeric()).collect();
                if star {
                    format!("{}*", fold(&word))
                } else {
                    fold(&word)
                }
            })
            .filter(|t| !t.is_empty() && t != "*")
            .collect();
        if n % 2 == 1 {
            out.push(terms);
        } else {
            out.extend(terms.into_iter().map(|t| vec![t]));
        }
    }
    out
}
