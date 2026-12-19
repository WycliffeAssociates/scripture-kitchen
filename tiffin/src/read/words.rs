//! The original-language words a Bible's USFM aligns or tags, read from the
//! stored book; the stored USFM is the source of truth and the library keeps
//! only an index of which verses hold which Strong's numbers and lemmas.
//!
//! ```text
//! \zaln-s |x-strong="G23160" x-lemma="θεός" x-morph="Gr,N,,,,,NMS," x-occurrence="1"
//!   x-occurrences="1" x-content="Θεὸς"\*\w God|x-occurrence="1" x-occurrences="1"\w*\zaln-e\*
//!     → Word { strong: "G2316", lemma: "θεός", content: "Θεὸς", occurrence: 1, text: "God",
//!              targets: [1] }            "For God so…": God is the verse text's word 1 under words/1
//! \w Βίβλος|lemma="βίβλος" strong="G09760" x-morph="Gr,N,,,,,NFS,"\w*     an original's own word
//!     → Word { strong: "G0976", content: "Βίβλος", occurrence: 1, position: Some(1), … }
//! strong_key("b:H7225") → "H7225", ("G00250") → "G0025", ("H1254A") → "H1254a"
//! index_text([θεός G2316, …]) → "g2316 l…": what word_text holds for a verse (l + a hash of the lemma's key)
//! ```
//!
//! Targets are word indexes, from 0, under mise's `words/1` over the verse's
//! reader text exactly as `Verse::text` gives it (whitespace collapsed, escapes
//! undone; a psalm title's, which is a heading, with headings kept), so the API does not depend on where alignments are kept: inline
//! `\zaln` today, an alignment pack later. [`targets`] turns them into byte
//! ranges in the book and UTF-16 ranges in the verse text. An original word
//! aligned to English in two places (`would … perish`) is one word with two
//! targets. A twl quote finds its words exactly when the
//! original verse's order is known (an original's own words, WA's
//! `x-ognt-sort`, or an original-language Bible given alongside), else by the
//! nearest alignment, marked `exact: false`. Words compare by surface form,
//! case included, as `x-occurrence` counts them; a quote found only under
//! `fold_lemma/1`'s loose fold (every mark gone, lowercase: OpenGNT
//! capitalises and accents where UGNT does not) is also `exact: false`.
//! Lemmas compare, index and look up by `fold_lemma/1`'s key, so θεὸς and
//! θεός, or a cantillated and a plain Hebrew lemma, are one; the library
//! records `words/1 fold_lemma/1` and reindexes when either changes.

use core::ops::Range;

use mise::books::BookKey;
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;
use usfm_onion::{Token, TokenKind, lex};

use crate::notes::Link;

/// One original-language word at a verse and the target words it is aligned to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    pub book: BookKey,
    pub chapter: u16,
    pub verse: u16,
    /// Its order among the verse's words as the Bible gives them: alignment
    /// order in a translation, text order in an original.
    pub seq: u16,
    /// Readings recorded on this word in an amalgamated text.
    pub apparatus: Option<Box<crate::Apparatus>>,
    /// The Strong's number as a key: `G0025`, `H7225`, `H1254a`.
    pub strong: Option<String>,
    pub lemma: Option<String>,
    pub morph: Option<String>,
    /// The original word as written in the verse.
    pub content: String,
    /// Which of the verse's words with this content it is, from 1.
    pub occurrence: u16,
    pub occurrences: u16,
    /// Its place in the original verse when the Bible records it.
    pub position: Option<u32>,
    /// The verse text's words it is aligned to (its own in an original),
    /// counted from 0 under `words/1`.
    pub targets: Vec<u16>,
    /// The target words, as the verse text has them.
    pub text: String,
}

/// One target word: its index, where it sits in the book and in the verse text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub word: u16,
    pub text: String,
    /// Bytes in the book.
    pub bytes: Range<u32>,
    /// UTF-16 code units in the verse text.
    pub utf16: Range<u32>,
}

/// The words a twl quote names at its verse; `exact` when the original
/// verse's order said which.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match {
    pub words: Vec<Word>,
    pub exact: bool,
}

type Attrs = Vec<(String, String)>;

struct Raw {
    apparatus: Option<Box<crate::Apparatus>>,
    at: u32,
    strong: Option<String>,
    lemma: Option<String>,
    morph: Option<String>,
    content: String,
    occurrence: u16,
    occurrences: u16,
    position: Option<u32>,
    /// A `\w` of its own (outside `\zaln`), tagged with a Strong's or lemma.
    own: bool,
    /// An own word in Greek or Hebrew script: an original-language Bible's.
    original: bool,
    targets: Vec<Range<u32>>,
}

/// Greek or Hebrew script (Aramaic is written in Hebrew's): an original's word.
fn original_script(c: char) -> bool {
    matches!(c, '\u{370}'..='\u{3ff}' | '\u{1f00}'..='\u{1fff}' | '\u{590}'..='\u{5ff}' | '\u{fb1d}'..='\u{fb4f}')
}

/// `b:H7225` → `H7225`; `G00250` (UGNT's fifth digit) → `G0025`; `G25` → `G0025`;
/// `H1254A` → `H1254a`.
pub fn strong_key(strong: &str) -> Option<String> {
    let bare = strong.trim().rsplit(':').next()?;
    let letter = bare.chars().next()?.to_ascii_uppercase();
    if !matches!(letter, 'G' | 'H') {
        return None;
    }
    let rest = &bare[1..];
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let suffix = &rest[digits..];
    if digits == 0 || !suffix.chars().all(|c| c.is_ascii_alphabetic()) || suffix.len() > 1 {
        return None;
    }
    let mut number = &rest[..digits];
    if letter == 'G' && digits == 5 {
        number = &number[..4];
    }
    let number: u32 = number.parse().ok()?;
    Some(format!(
        "{letter}{number:04}{}",
        suffix.to_ascii_lowercase()
    ))
}

/// The words of `source`, a stretch of a book starting at byte `base`, in order.
fn raws(source: &str, tokens: &[Token], base: u32) -> Vec<Raw> {
    let bytes = source.as_bytes();
    let span = |t: &Token| &source[t.start as usize..t.end() as usize];
    let attrs_after = |at: usize| -> Attrs {
        match tokens.get(at + 1) {
            Some(next) if next.kind() == TokenKind::AttrList => {
                usfm_onion::attributes::attrs(bytes, next)
                    .filter_map(|event| match event {
                        usfm_onion::attributes::AttrEvent::Attr(attr) => Some((
                            String::from_utf8_lossy(attr.name).into_owned(),
                            String::from_utf8_lossy(attr.value).into_owned(),
                        )),
                        _ => None,
                    })
                    .collect()
            }
            _ => Vec::new(),
        }
    };
    let mut out: Vec<Raw> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let mut word: Option<(u32, String, Attrs)> = None;
    for (at, token) in tokens.iter().enumerate() {
        let name = span(token).trim_end();
        match token.kind() {
            TokenKind::Milestone { end: false } if name == "\\zaln-s" => {
                let attrs = attrs_after(at);
                let get = |key: &str| {
                    attrs
                        .iter()
                        .find(|(name, _)| name == key)
                        .map(|(_, value)| value.clone())
                        .filter(|value| !value.is_empty())
                };
                let number = |key: &str| get(key).and_then(|n| n.parse().ok()).unwrap_or(0);
                out.push(Raw {
                    apparatus: None,
                    at: base + token.start,
                    strong: get("x-strong").as_deref().and_then(strong_key),
                    lemma: get("x-lemma").map(|l| l.nfc().collect()),
                    morph: get("x-morph"),
                    content: get("x-content").unwrap_or_default(),
                    occurrence: number("x-occurrence"),
                    occurrences: number("x-occurrences"),
                    position: get("x-ognt-sort").and_then(|n| n.parse().ok()),
                    own: false,
                    original: false,
                    targets: Vec::new(),
                });
                open.push(out.len() - 1);
            }
            TokenKind::Milestone { end: true } if name == "\\zaln-e" => {
                open.pop();
            }
            TokenKind::Marker { .. } if matches!(name, "\\w" | "\\+w") => {
                word = Some((token.start, String::new(), attrs_after_w(tokens, at, bytes)));
            }
            TokenKind::Text => {
                if let Some((_, text, _)) = &mut word {
                    text.push_str(span(token));
                }
            }
            TokenKind::ClosingMarker { .. } if matches!(name, "\\w*" | "\\+w*") => {
                let Some((start, text, attrs)) = word.take() else {
                    continue;
                };
                let range = base + start..base + token.end();
                let text = text.trim().to_owned();
                if open.is_empty() {
                    let get = |key: &str| {
                        attrs
                            .iter()
                            .find(|(name, _)| name == key)
                            .map(|(_, value)| value.clone())
                            .filter(|value| !value.is_empty())
                    };
                    let escaped = get("x-step-escaped").is_some();
                    let decode = |s: String| {
                        if escaped {
                            super::unescape(&s.replace("&#124;", "|").replace("&#92;", "\\"))
                        } else {
                            s
                        }
                    };
                    let text = crate::text::unescape(text);
                    let strong = get("strong").map(decode).as_deref().and_then(strong_key);
                    let lemma = get("lemma")
                        .map(decode)
                        .map(|l| l.nfc().collect::<String>());
                    let apparatus = get("x-apparatus")
                        .as_deref()
                        .and_then(crate::Apparatus::parse)
                        .map(Box::new);
                    if strong.is_none()
                        && lemma.is_none()
                        && apparatus.is_none()
                        && get("x-step-word").is_none()
                        && !escaped
                    {
                        continue;
                    }
                    out.push(Raw {
                        apparatus,
                        at: range.start,
                        strong,
                        lemma,
                        morph: get("x-morph").map(decode),
                        content: text.clone(),
                        occurrence: 0,
                        occurrences: 0,
                        position: None,
                        own: true,
                        original: text.chars().any(original_script),
                        targets: vec![range],
                    });
                    continue;
                }
                for &raw in &open {
                    let raw = &mut out[raw];
                    match raw.targets.last_mut() {
                        Some(last)
                            if source
                                [(last.end - base) as usize..(range.start - base) as usize]
                                .trim()
                                .is_empty() =>
                        {
                            last.end = range.end;
                        }
                        _ => raw.targets.push(range.clone()),
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// A `\w`'s attributes: the list before its closing marker.
fn attrs_after_w(tokens: &[Token], at: usize, bytes: &[u8]) -> Attrs {
    tokens[at + 1..]
        .iter()
        .take_while(|t| !matches!(t.kind(), TokenKind::ClosingMarker { .. }))
        .filter(|t| t.kind() == TokenKind::AttrList)
        .flat_map(|t| usfm_onion::attributes::attrs(bytes, t))
        .filter_map(|event| match event {
            usfm_onion::attributes::AttrEvent::Attr(attr) => Some((
                String::from_utf8_lossy(attr.name).into_owned(),
                String::from_utf8_lossy(attr.value).into_owned(),
            )),
            _ => None,
        })
        .collect()
}

/// One verse's raws as words: an original word's pieces joined, an original's
/// occurrences counted.
fn verse(
    raws: Vec<Raw>,
    book: BookKey,
    chapter: u16,
    verse: u16,
    text: Option<&VerseText>,
) -> Vec<Word> {
    let locate = |ranges: &[Range<u32>]| -> Vec<u16> {
        let Some(text) = text else {
            return Vec::new();
        };
        let mut out: Vec<u16> = Vec::new();
        for range in ranges {
            for n in text.words_in(range) {
                if !out.contains(&n) {
                    out.push(n);
                }
            }
        }
        out
    };
    let mut words: Vec<Word> = Vec::new();
    for raw in raws {
        if !raw.own
            && let Some(word) = words
                .iter_mut()
                .find(|w| w.content == raw.content && w.occurrence == raw.occurrence)
        {
            for n in locate(&raw.targets) {
                if !word.targets.contains(&n) {
                    word.targets.push(n);
                }
            }
            word.text = text.map(|t| t.join(&word.targets)).unwrap_or_default();
            continue;
        }
        let targets = locate(&raw.targets);
        words.push(Word {
            book,
            chapter,
            verse,
            seq: u16::try_from(words.len() + 1).unwrap_or(u16::MAX),
            apparatus: raw.apparatus,
            strong: raw.strong,
            lemma: raw.lemma,
            morph: raw.morph,
            content: raw.content,
            occurrence: raw.occurrence,
            occurrences: raw.occurrences,
            position: raw.position,
            text: text.map(|t| t.join(&targets)).unwrap_or_default(),
            targets,
        });
        if raw.original {
            let word = words.last_mut().expect("pushed");
            word.position = Some(u32::from(word.seq));
        }
    }
    let keys: Vec<String> = words.iter().map(|w| key(&w.content)).collect();
    for at in 0..words.len() {
        if words[at].occurrence == 0 {
            let same = |k: &String| *k == keys[at];
            words[at].occurrence = keys[..=at].iter().filter(|k| same(k)).count() as u16;
            words[at].occurrences = keys.iter().filter(|k| same(k)).count() as u16;
        }
    }
    words
}

/// The words of each tile (a verse's `opening..end`) of a whole book.
pub(crate) fn tiles(
    usfm: &str,
    tokens: &[Token],
    tiles: &[(Range<u32>, BookKey, u16, u16)],
) -> Vec<Vec<Word>> {
    let mut all = raws(usfm, tokens, 0).into_iter().peekable();
    let mut out = Vec::with_capacity(tiles.len());
    let mut order: Vec<usize> = (0..tiles.len()).collect();
    order.sort_by_key(|&n| tiles[n].0.start);
    let mut found: Vec<Option<Vec<Word>>> = (0..tiles.len()).map(|_| None).collect();
    for n in order {
        let (range, book, chapter, verse_number) = &tiles[n];
        while all.peek().is_some_and(|raw| raw.at < range.start) {
            all.next();
        }
        let mut here = Vec::new();
        while let Some(raw) = all.next_if(|raw| raw.at < range.end) {
            here.push(raw);
        }
        found[n] = Some(verse(here, *book, *chapter, *verse_number, None));
    }
    out.extend(found.into_iter().map(Option::unwrap_or_default));
    out
}

/// The words of one verse's USFM (a toc tile: `opening..end`).
pub(crate) fn at(usfm: &str, book: BookKey, chapter: u16, verse_number: u16) -> Vec<Word> {
    let tokens = lex(usfm);
    let text = VerseText::new(usfm, &tokens);
    verse(
        raws(usfm, &tokens, 0),
        book,
        chapter,
        verse_number,
        Some(&text),
    )
}

/// Where each of a word's targets sits; `base` the tile's first byte in the book.
pub(crate) fn targets(usfm: &str, base: u32, word: &Word) -> Vec<Target> {
    let tokens = lex(usfm);
    let text = VerseText::new(usfm, &tokens);
    word.targets
        .iter()
        .filter_map(|&n| {
            let range = text.words.get(usize::from(n))?.clone();
            let utf16 = |at: u32| text.text()[..at as usize].encode_utf16().count() as u32;
            let bytes = text.source(&range);
            Some(Target {
                word: n,
                text: text.text()[range.start as usize..range.end as usize].to_owned(),
                bytes: base + bytes.start..base + bytes.end,
                utf16: utf16(range.start)..utf16(range.end),
            })
        })
        .collect()
}

/// A tile's words under `words/1`, counted over the verse's reader text as
/// `Verse::text` gives it: `tiffin::text` with the reader preset, whitespace
/// collapsed and escapes undone. A psalm title, a heading to that preset, is
/// counted over the reader text with headings kept.
struct VerseText {
    mask: usfm_onion::Mask,
    collapsed: crate::text::Collapsed,
    words: Vec<Range<u32>>,
}

impl VerseText {
    fn new(usfm: &str, tokens: &[Token]) -> VerseText {
        let title = !tokens.iter().any(|t| {
            matches!(t.kind(), TokenKind::Marker { .. })
                && usfm[t.start as usize..t.end() as usize].trim_end() == "\\v"
        });
        let filter = if title {
            crate::Preset::Reader.with(None, Some(true))
        } else {
            crate::Preset::Reader.filter()
        };
        let cst = usfm_onion::cst::build(tokens);
        let mask = usfm_onion::mask(usfm.as_bytes(), tokens, &cst, &filter);
        let collapsed = crate::text::collapse(&mask.text(usfm.as_bytes()));
        let mut words = Vec::new();
        mise::words::for_each_word(&collapsed.text, |start, end| words.push(start..end));
        VerseText {
            mask,
            collapsed,
            words,
        }
    }

    fn text(&self) -> &str {
        &self.collapsed.text
    }

    /// The words a stretch of the tile's source covers.
    fn words_in(&self, source: &Range<u32>) -> Vec<u16> {
        let Some(range) = self.mask.project_source(source.clone()) else {
            return Vec::new();
        };
        let to = &self.collapsed.to_text;
        let (start, end) = (to[range.start as usize], to[range.end as usize]);
        (0..self.words.len())
            .filter(|&n| self.words[n].start < end && self.words[n].end > start)
            .map(|n| n as u16)
            .collect()
    }

    /// A word's bytes in the tile's source.
    fn source(&self, word: &Range<u32>) -> Range<u32> {
        let from = &self.collapsed.from_text;
        let first = from[word.start as usize].0;
        let last = from[word.end as usize - 1].1;
        self.mask.to_source(first)..self.mask.to_source(last - 1) + 1
    }

    fn join(&self, targets: &[u16]) -> String {
        let mut sorted = targets.to_vec();
        sorted.sort_unstable();
        sorted
            .iter()
            .filter_map(|&n| self.words.get(usize::from(n)))
            .map(|r| &self.text()[r.start as usize..r.end as usize])
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// What the word index holds for a verse: each Strong's key, then each lemma's token.
pub(crate) fn index_text(words: &[Word]) -> Option<String> {
    let mut tokens: Vec<String> = Vec::new();
    for word in words {
        for token in [
            word.strong.as_deref().map(str::to_ascii_lowercase),
            word.lemma.as_deref().map(lemma_token),
        ]
        .into_iter()
        .flatten()
        {
            if !tokens.contains(&token) {
                tokens.push(token);
            }
        }
    }
    (!tokens.is_empty()).then(|| tokens.join(" "))
}

/// The rules the word index is built by; a library built by others reindexes.
#[cfg(feature = "sqlite")]
pub(crate) fn rules() -> String {
    format!("{} {}", mise::words::VERSION, mise::lemma::VERSION)
}

/// A lemma as compared: `fold_lemma/1`'s key (θεὸς and θεός meet, cantillation
/// goes; points, breathings and case stay).
pub(crate) fn lemma_key(lemma: &str) -> String {
    mise::lemma::fold_lemma(lemma.trim(), mise::lemma::Fold::Key).into_owned()
}

/// A lemma as one ASCII token: FTS5 splits pointed Hebrew, and `detail = none`
/// has no phrases. Hits are checked against the parsed words.
pub(crate) fn lemma_token(lemma: &str) -> String {
    let hash = Sha256::digest(lemma_key(lemma).as_bytes());
    let hex: String = hash[..5].iter().map(|b| format!("{b:02x}")).collect();
    format!("l{hex}")
}

/// The index token a concordance key looks up, and whether a word answers it.
pub(crate) fn key_token(key: &str) -> String {
    match strong_key(key) {
        Some(strong) => strong.to_ascii_lowercase(),
        None => lemma_token(key),
    }
}

pub(crate) fn answers(word: &Word, key: &str) -> bool {
    match strong_key(key) {
        Some(strong) => word.strong.as_deref() == Some(strong.as_str()),
        None => word.lemma.as_deref().map(lemma_key) == Some(lemma_key(key)),
    }
}

/// A word compared across texts: NFC, its edge punctuation (maqaf, `’`, `,`) gone.
fn key(word: &str) -> String {
    let nfc: String = word.nfc().collect();
    nfc.trim_matches(|c: char| !(c.is_alphanumeric() || is_mark(c) || c == '\u{2060}'))
        .to_owned()
}

fn is_mark(c: char) -> bool {
    matches!(c,
        '\u{300}'..='\u{36f}' | '\u{591}'..='\u{5bd}' | '\u{5bf}' | '\u{5c1}'..='\u{5c2}'
            | '\u{5c4}'..='\u{5c5}' | '\u{5c7}')
}

/// `אֶת־הָאָרֶץ & …` → [[אֶת, הָאָרֶץ], […]]: a twl quote's parts and their words.
fn quote_parts(quote: &str) -> Vec<Vec<String>> {
    quote
        .split('&')
        .map(|part| {
            part.split(|c: char| c.is_whitespace() || c == '\u{5be}')
                .map(key)
                .filter(|w| !w.is_empty())
                .collect::<Vec<_>>()
        })
        .filter(|part| !part.is_empty())
        .collect()
}

/// The words `link`'s quote names among a verse's `aligned` words; `original`
/// is the original-language Bible's words at the verse when there is one.
pub(crate) fn link_words(link: &Link, aligned: &[Word], original: Option<&[Word]>) -> Vec<Match> {
    let Some(quote) = &link.quote else {
        return Vec::new();
    };
    let parts = quote_parts(quote);
    if parts.is_empty() {
        return Vec::new();
    }
    let occurrence = link.occurrence.unwrap_or(1);
    let aligned: Vec<Word> = aligned
        .iter()
        .filter(|w| w.content.chars().any(original_script))
        .cloned()
        .collect();
    let aligned = aligned.as_slice();
    let order: Option<Vec<(String, Option<&Word>)>> =
        if !aligned.is_empty() && aligned.iter().all(|w| w.position.is_some()) {
            let mut sorted: Vec<&Word> = aligned.iter().collect();
            sorted.sort_by_key(|w| w.position);
            Some(
                sorted
                    .into_iter()
                    .map(|w| (key(&w.content), Some(w)))
                    .collect(),
            )
        } else {
            original.filter(|o| !o.is_empty()).map(|words| {
                let keys: Vec<String> = words
                    .iter()
                    .filter(|w| !w.content.is_empty())
                    .map(|w| key(&w.content))
                    .collect();
                keys.iter()
                    .enumerate()
                    .map(|(at, k)| {
                        let n = keys[..=at].iter().filter(|o| *o == k).count() as u16;
                        let word = aligned
                            .iter()
                            .find(|w| key(&w.content) == *k && w.occurrence == n);
                        (k.clone(), word)
                    })
                    .collect()
            })
        };
    if let Some(order) = order {
        let mut exact = true;
        let mut found = places(&order, &parts);
        if found.is_empty() {
            let loose = |w: &str| mise::lemma::fold_lemma(w, mise::lemma::Fold::Loose).into_owned();
            let folded: Vec<(String, Option<&Word>)> =
                order.iter().map(|(k, w)| (loose(k), *w)).collect();
            let parts: Vec<Vec<String>> = parts
                .iter()
                .map(|part| part.iter().map(|w| loose(w)).collect())
                .collect();
            found = places(&folded, &parts);
            exact = false;
        }
        let chosen: Vec<&Vec<usize>> = match occurrence {
            -1 => found.iter().collect(),
            n if n >= 1 => found.get(n as usize - 1).into_iter().collect(),
            _ => Vec::new(),
        };
        return chosen
            .into_iter()
            .map(|at| Match {
                words: at.iter().filter_map(|&i| order[i].1.cloned()).collect(),
                exact,
            })
            .filter(|m| !m.words.is_empty())
            .collect();
    }
    nearest(aligned, &parts, occurrence)
}

/// Where in the original order the quote's parts fall, each part's words in a
/// row and each part after the one before: every such place, in order.
fn places(order: &[(String, Option<&Word>)], parts: &[Vec<String>]) -> Vec<Vec<usize>> {
    let at = |part: &[String], from: usize| {
        (from..order.len()).find(|&start| {
            start + part.len() <= order.len()
                && part
                    .iter()
                    .enumerate()
                    .all(|(n, w)| order[start + n].0 == *w)
        })
    };
    let mut out = Vec::new();
    let mut start = 0;
    while let Some(first) = at(&parts[0], start) {
        let mut found: Vec<usize> = (first..first + parts[0].len()).collect();
        let mut next = first + parts[0].len();
        let mut whole = true;
        for part in &parts[1..] {
            match at(part, next) {
                Some(begin) => {
                    found.extend(begin..begin + part.len());
                    next = begin + part.len();
                }
                None => {
                    whole = false;
                    break;
                }
            }
        }
        if whole {
            out.push(found);
        }
        start = first + 1;
    }
    out
}

/// Without the original order: the quote's rarest word by the occurrence, each
/// other word the one aligned nearest it. Exact only for a one-word quote.
fn nearest(aligned: &[Word], parts: &[Vec<String>], occurrence: i32) -> Vec<Match> {
    let words: Vec<&String> = parts.iter().flatten().collect();
    let candidates: Vec<Vec<&Word>> = words
        .iter()
        .map(|w| aligned.iter().filter(|a| key(&a.content) == **w).collect())
        .collect();
    if candidates.iter().any(Vec::is_empty) {
        return Vec::new();
    }
    let anchor = (0..words.len())
        .min_by_key(|&n| candidates[n].len())
        .expect("a quote has a word");
    let mut anchors: Vec<&Word> = candidates[anchor].clone();
    anchors.sort_by_key(|w| w.occurrence);
    let chosen: Vec<&Word> = match occurrence {
        -1 => anchors,
        n if n >= 1 => anchors
            .into_iter()
            .filter(|w| i32::from(w.occurrence) == n)
            .collect(),
        _ => Vec::new(),
    };
    chosen
        .into_iter()
        .map(|fixed| {
            let mut found: Vec<Word> = Vec::new();
            for (n, options) in candidates.iter().enumerate() {
                let word = if n == anchor {
                    fixed
                } else {
                    options
                        .iter()
                        .min_by_key(|w| w.seq.abs_diff(fixed.seq))
                        .copied()
                        .expect("not empty")
                };
                if !found.contains(word) {
                    found.push(word.clone());
                }
            }
            Match {
                words: found,
                exact: words.len() == 1,
            }
        })
        .collect()
}

/// Words as `tiffin_words` returns them: a JSON array, targets as word indexes.
pub fn json(words: &[Word]) -> String {
    let mut out = String::from("[");
    for (n, word) in words.iter().enumerate() {
        if n > 0 {
            out.push(',');
        }
        out.push('{');
        let mut field = |name: &str, value: String| {
            if !out.ends_with('{') {
                out.push(',');
            }
            out.push_str(&format!("\"{name}\":{value}"));
        };
        field("seq", word.seq.to_string());
        for (name, value) in [
            ("strong", &word.strong),
            ("lemma", &word.lemma),
            ("morph", &word.morph),
        ] {
            if let Some(value) = value {
                field(name, quoted(value));
            }
        }
        if let Some(a) = &word.apparatus {
            let readings = a
                .readings
                .iter()
                .map(|r| {
                    let editions = r
                        .editions
                        .iter()
                        .map(|e| quoted(e))
                        .collect::<Vec<_>>()
                        .join(",");
                    format!(
                        r#"{{"kind":"{}","text":{},"editions":[{editions}]}}"#,
                        r.kind.name(),
                        quoted(&r.text)
                    )
                })
                .collect::<Vec<_>>()
                .join(",");
            field(
                "apparatus",
                format!(
                    r#"{{"source":{},"readings":[{readings}]}}"#,
                    quoted(&a.source)
                ),
            );
        }
        field("content", quoted(&word.content));
        field("occurrence", word.occurrence.to_string());
        field("occurrences", word.occurrences.to_string());
        if let Some(position) = word.position {
            field("position", position.to_string());
        }
        field("text", quoted(&word.text));
        let targets: Vec<String> = word.targets.iter().map(u16::to_string).collect();
        field("targets", format!("[{}]", targets.join(",")));
        out.push('}');
    }
    out.push(']');
    out
}

fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strongs_numbers_have_one_key() {
        for (written, key) in [
            ("G25", Some("G0025")),
            ("G0025", Some("G0025")),
            ("G00250", Some("G0025")),
            ("b:H7225", Some("H7225")),
            ("c:d:H0776", Some("H0776")),
            ("H1254a", Some("H1254a")),
            ("g2316", Some("G2316")),
            ("θεός", None),
            ("G", None),
            ("H12ab", None),
        ] {
            assert_eq!(strong_key(written).as_deref(), key, "{written}");
        }
    }

    #[test]
    fn a_quote_splits_at_spaces_maqaf_and_ampersands() {
        assert_eq!(
            quote_parts("אֶת־הָ\u{2060}אָ֖רֶץ & Θεοῦ, Πατρός"),
            [
                vec!["אֶת".to_owned(), "הָ\u{2060}אָ֖רֶץ".nfc().collect::<String>()],
                vec!["Θεοῦ".to_owned(), "Πατρός".to_owned()],
            ]
        );
    }
}
