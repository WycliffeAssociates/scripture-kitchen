//! `God` → ὁ and Θεὸς, both linked to kt/god by the quote ὁ Θεὸς.
//! `would … perish` → two spans of the same word, each with its glosses and links.

use super::words::link_words;
use crate::notes::{Article, Link};
use crate::{Error, LexiconEntry, Word};

/// One contiguous target span of one original word, in translation order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordStudy {
    pub word: Word,
    /// Zero-based words/1 indexes in the verse, end exclusive.
    pub span: std::ops::Range<u32>,
    pub text: String,
    pub glosses: Vec<String>,
    /// Empty for a first-sense fallback or an absent entry.
    pub cited: Vec<u64>,
    pub articles: Vec<WordArticle>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordArticle {
    pub key: String,
    /// None when the linked key is absent from this dictionary.
    pub title: Option<String>,
    pub exact: bool,
}

pub(crate) fn study(
    words: &[Word],
    original: &[Word],
    links: &[Link],
    entries: impl Fn(&Word) -> Result<Vec<LexiconEntry>, Error>,
    article: impl Fn(&str) -> Result<Option<Article>, Error>,
) -> Result<Vec<WordStudy>, Error> {
    let mut sources = std::collections::BTreeMap::new();
    for verse in original.chunk_by(|a, b| (a.chapter, a.verse) == (b.chapter, b.verse)) {
        sources.insert((verse[0].chapter, verse[0].verse), verse);
    }
    let mut by_verse = std::collections::BTreeMap::new();
    for link in links {
        by_verse
            .entry((link.chapter, link.verse))
            .or_insert_with(Vec::new)
            .push(link);
    }
    let mut rows = Vec::new();
    for verse in words.chunk_by(|a, b| (a.chapter, a.verse) == (b.chapter, b.verse)) {
        let at = (verse[0].chapter, verse[0].verse);
        let start = rows.len();
        let mut articles = vec![Vec::new(); verse.len()];
        for link in by_verse.get(&at).into_iter().flatten() {
            let matches = link_words(link, verse, sources.get(&at).copied());
            if matches.is_empty() {
                continue;
            }
            let title = article(&link.article)?.map(|a| a.title);
            for found in matches {
                for word in found.words {
                    let list = &mut articles[usize::from(word.seq - 1)];
                    let item = WordArticle {
                        key: link.article.clone(),
                        title: title.clone(),
                        exact: found.exact,
                    };
                    if !list.contains(&item) {
                        list.push(item);
                    }
                }
            }
        }
        for (word, articles) in verse.iter().zip(articles) {
            if word.targets.is_empty() {
                continue;
            }
            let entries = entries(word)?;
            let mut glosses = Vec::new();
            let mut cited = Vec::new();
            for entry in &entries {
                for sense in entry.senses.iter().filter(|s| entry.here.contains(&s.id)) {
                    cited.push(sense.id);
                    glosses.extend(sense.glosses.iter().cloned());
                }
            }
            if cited.is_empty()
                && let Some(first) = entries.first().and_then(|e| e.senses.first())
            {
                glosses.clone_from(&first.glosses);
            }
            let mut targets = word.targets.clone();
            targets.sort_unstable();
            let mut text = word.text.split(' ');
            for run in targets.chunk_by(|a, b| a.checked_add(1) == Some(*b)) {
                rows.push(WordStudy {
                    word: word.clone(),
                    span: u32::from(run[0])..u32::from(run[run.len() - 1]) + 1,
                    text: text.by_ref().take(run.len()).collect::<Vec<_>>().join(" "),
                    glosses: glosses.clone(),
                    cited: cited.clone(),
                    articles: articles.clone(),
                });
            }
        }
        rows[start..].sort_by_key(|r| r.span.start);
    }
    Ok(rows)
}

/// One tab-separated row. A star marks fallback glosses, a tilde an
/// approximate match and a question mark a missing article.
impl std::fmt::Display for WordStudy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let w = &self.word;
        let mut gloss = self.glosses.join(", ");
        if self.cited.is_empty() && !gloss.is_empty() {
            gloss.insert(0, '*');
        }
        let links = self
            .articles
            .iter()
            .map(|a| {
                format!(
                    "{}{}{}",
                    if a.exact { "" } else { "~" },
                    a.key,
                    if a.title.is_some() { "" } else { "?" }
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        write!(
            f,
            "{} {}:{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            w.book,
            w.chapter,
            w.verse,
            self.text,
            w.content,
            w.lemma.as_deref().unwrap_or("-"),
            w.strong.as_deref().unwrap_or("-"),
            w.morph.as_deref().unwrap_or("-"),
            if gloss.is_empty() { "-" } else { &gloss },
            if links.is_empty() { "-" } else { &links }
        )
    }
}
