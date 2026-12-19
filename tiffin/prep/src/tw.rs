//! Translation Words: one markdown article per word, and the links that send a
//! word or verse to one.
//!
//! ```text
//! bible/kt/grace.md                        Article { key: "kt/grace", title: "grace",
//!   # grace                                  fields: {"strongs":["H2580",…,"G5485"],"forms":["grace","gracious"],
//!   ## Related Ideas: generous, gracious              "related":["generous","gracious"]},
//!   ## Bible References:                     refs: [ACT 4:33, GEN 43:28-29, …],
//!   * [Genesis 43:28-29](rc://en/tn/help/gen/43/28)    usfm: "\s1 Related Ideas:\n\p generous…\n
//!   ## Word Data: * Strong's: H2580, G5485          \li1 \ref Genesis 43:28-29|loc="GEN 43:28-29"\ref*…" }
//!   ## Forms Found in the English ULB: grace, gracious
//! [Canaan](../names/canaan.md)             \jmp Canaan|href="article:names/canaan"\jmp*
//! [[rc://en/tw/dict/bible/kt/god]]         \jmp god|href="article:kt/god"\jmp*
//! bible/config.yaml  aaron: occurrences: - rc://en/ulb/book/luk/01/05
//!                                          Link { LUK 1:5, article: "names/aaron", quote: None }
//! twl_JHN.tsv  3:16  az74  keyterm  ὁ Θεὸς  1  rc://*/tw/dict/bible/kt/god
//!                                          Link { JHN 3:16, id: "az74", quote: "ὁ Θεὸς", occurrence: 1,
//!                                                 article: "kt/god" }
//! ```
//!
//! Word Data and Forms go to `fields` only; every other section stays in the
//! body. A link to an article the resource lacks stays an `rc://` `\jmp`.

use std::collections::{BTreeMap, BTreeSet};

use mise::books::BookKey;
use reference::{Address, Point, Reference};
use tiffin::notes::{Article, Link};

use super::md::{self, Block, Source};
use super::{Error, Finding, Sink, out};

const TW: [&str; 2] = ["rc://*/tw/dict/bible/", "rc://en/tw/dict/bible/"];

/// Every `bible/<category>/<word>.md` of a container, and its config's verse lists.
pub(crate) fn articles(
    files: &[(String, Vec<u8>)],
    sink: &mut Sink,
) -> Result<(Vec<Article>, Vec<Link>), Error> {
    let mut articles = Vec::new();
    for (path, bytes) in files {
        let Some(key) = path
            .strip_prefix("bible/")
            .and_then(|rest| rest.strip_suffix(".md"))
            .filter(|key| key.split('/').count() == 2)
        else {
            continue;
        };
        let text = std::str::from_utf8(bytes).map_err(|_| Error::NotUtf8(path.clone()))?;
        sink.source_bytes += bytes.len();
        articles.push(article(key, path, text, sink));
    }
    articles.sort_by(|a, b| a.key.cmp(&b.key));
    let keys: Vec<String> = articles.iter().map(|a| a.key.clone()).collect();
    let words = Words::new(&keys);
    for article in &mut articles {
        let category = article.key.split('/').next().unwrap_or_default().to_owned();
        let path = format!("bible/{}.md", article.key);
        article.usfm = local_links(&article.usfm, &words, &category, &path, sink);
    }
    let links = match files.iter().find(|(path, _)| path == "bible/config.yaml") {
        Some((path, bytes)) => {
            let text = std::str::from_utf8(bytes).map_err(|_| Error::NotUtf8(path.clone()))?;
            sink.source_bytes += bytes.len();
            occurrences(text, &words, sink)
        }
        None => Vec::new(),
    };
    Ok((articles, links))
}

fn article(key: &str, path: &str, text: &str, sink: &mut Sink) -> Article {
    let mut title = key.rsplit('/').next().unwrap_or(key).to_owned();
    let mut sections: Vec<(String, String)> = vec![(String::new(), String::new())];
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("## ") {
            let name = name.trim().trim_end_matches('#').trim().to_owned();
            sections.push((name, String::new()));
        } else if let Some(name) = line.strip_prefix("# ") {
            title = name.trim().to_owned();
        } else if let Some((_, body)) = sections.last_mut() {
            body.push_str(line);
            body.push('\n');
        }
    }
    let mut strongs = String::new();
    let mut forms = String::new();
    let mut related = String::new();
    let mut refs = Vec::new();
    let mut markdown = String::new();
    for (name, body) in &sections {
        let plain = name.trim_end_matches(':').trim().to_ascii_lowercase();
        if plain == "word data" {
            strongs = body
                .lines()
                .filter_map(|l| l.split_once("Strong's:").map(|(_, s)| s.trim()))
                .collect::<Vec<_>>()
                .join(", ");
            continue;
        }
        if plain.starts_with("forms found") {
            forms = squeeze(body);
            continue;
        }
        if plain.starts_with("related") {
            related = squeeze(body);
        }
        if plain.starts_with("bible reference") {
            refs = references(body);
        }
        if !name.is_empty() {
            markdown.push_str(&format!("## {name}\n"));
        }
        markdown.push_str(&rewrite(body));
        markdown.push('\n');
    }
    let blocks = md::blocks(
        &markdown,
        &Source {
            path,
            base: "tw/word/article.md",
            cite: None,
        },
        sink,
    );
    let mut usfm = String::new();
    body(&blocks, &mut usfm);
    Article {
        key: key.to_owned(),
        title,
        usfm,
        refs,
        further: Vec::new(),
        fields: out::json_lists(&[
            ("strongs", list(&strongs)),
            ("forms", list(&forms)),
            ("related", list(&related)),
        ]),
    }
}

/// `## Name` → `\s1`, deeper → `\s2`, paragraphs `\p`, lists `\li1`…
fn body(blocks: &[Block], out: &mut String) {
    for block in blocks {
        let marker = match block {
            Block::Heading(level, _) if *level <= 2 => "s1",
            Block::Heading(..) => "s2",
            Block::Para(_) => "p",
            Block::Item(depth, _) => {
                ["li1", "li2", "li3", "li4"][usize::from((*depth).clamp(1, 4) - 1)]
            }
        };
        out::line(out, marker, block.content());
    }
}

/// Link targets md resolves: a tN help link → `../../gen/43/28.md` (a `\ref`),
/// a sibling article → its `rc://` tW link (a `\jmp`, made local later).
fn rewrite(markdown: &str) -> String {
    let mut out = String::with_capacity(markdown.len());
    let mut rest = markdown;
    while let Some(at) = rest.find("](") {
        out.push_str(&rest[..at + 2]);
        rest = &rest[at + 2..];
        let Some(end) = rest.find(')') else { break };
        let dest = &rest[..end];
        out.push_str(&target(dest).unwrap_or_else(|| dest.to_owned()));
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

fn target(dest: &str) -> Option<String> {
    if let Some(help) = ["rc://*/tn/help/", "rc://en/tn/help/"]
        .iter()
        .find_map(|p| dest.strip_prefix(p))
    {
        return Some(format!("../../{help}.md"));
    }
    if dest.contains("://") {
        return None;
    }
    let file = dest.strip_suffix(".md")?;
    let parts: Vec<&str> = file
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    let (category, word) = match parts[..] {
        ["..", category, word] => (category, word),
        [word] => ("", word),
        _ => return None,
    };
    Some(if category.is_empty() {
        format!("{}{word}", TW[0])
    } else {
        format!("{}{category}/{word}", TW[0])
    })
}

/// `href="rc://*/tw/dict/bible/kt/god"` → `href="article:kt/god"` when the
/// resource has `kt/god`; a sibling link with no category gets the one it is in.
fn local_links(usfm: &str, words: &Words, category: &str, path: &str, sink: &mut Sink) -> String {
    let mut out = usfm.to_owned();
    let mut reported = BTreeSet::new();
    for prefix in TW {
        let from = format!("href=\"{prefix}");
        let mut at = 0;
        while let Some(found) = out[at..].find(&from) {
            let start = at + found;
            let rest = &out[start + from.len()..];
            let Some(end) = rest.find('"') else { break };
            let link = rest[..end].trim_start_matches('/');
            let key = if link.contains('/') {
                words.key(link)
            } else {
                let found = words.of(link);
                words.key(&format!("{category}/{link}")).or_else(|| {
                    if found.len() > 1 && reported.insert(link.to_owned()) {
                        sink.findings
                            .push(Finding::new("ambiguous-link", path, link));
                    }
                    (found.len() == 1).then(|| found[0])
                })
            };
            match key {
                Some(key) => {
                    let replacement = format!("href=\"article:{key}");
                    out.replace_range(start..start + from.len() + end, &replacement);
                    at = start + replacement.len();
                }
                None => at = start + from.len(),
            }
        }
    }
    out
}

/// `* [Genesis 43:28-29](../../gen/43/28.md)` → GEN 43:28-29: the target's
/// verse, to the range the text names.
fn references(body: &str) -> Vec<Reference> {
    let mut out = Vec::new();
    for line in body.lines() {
        let Some((text, dest)) = line.split_once("](").map(|(t, d)| {
            (
                t.rsplit('[').next().unwrap_or(t),
                d.split(')').next().unwrap_or(d),
            )
        }) else {
            continue;
        };
        let Some(help) = ["rc://*/tn/help/", "rc://en/tn/help/"]
            .iter()
            .find_map(|p| dest.strip_prefix(p))
        else {
            continue;
        };
        let mut parts = help.split('/');
        let (Some(book), Some(chapter), Some(verse)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let Some(book) = mise::books::upper3(book.as_bytes()).map(BookKey::new) else {
            continue;
        };
        let (Ok(chapter), Ok(verse)) = (chapter.parse::<u16>(), verse.parse::<u16>()) else {
            continue;
        };
        let from = Point::verse(chapter, verse);
        let tail = text.rsplit(' ').next().unwrap_or("");
        let to = match tail.split_once('-').map(|(_, t)| t) {
            Some(t) => match t.split_once(':') {
                Some((c, v)) => c
                    .parse()
                    .ok()
                    .zip(v.parse().ok())
                    .map(|(c, v)| Point::verse(c, v)),
                None => t.parse().ok().map(|v| Point::verse(chapter, v)),
            },
            None => None,
        }
        .filter(|to| *to >= from)
        .unwrap_or(from);
        out.push(Reference {
            book,
            address: Address::Verses { from, to },
        });
    }
    out
}

/// `aaron:\n  occurrences:\n  - rc://en/ulb/book/luk/01/05` → a verse link per line.
fn occurrences(yaml: &str, words: &Words, sink: &mut Sink) -> Vec<Link> {
    let mut out = Vec::new();
    let mut reported = BTreeSet::new();
    let mut word: Option<&str> = None;
    let mut in_occurrences = false;
    for line in yaml.lines() {
        if !line.starts_with(' ') && !line.starts_with('-') {
            word = line
                .strip_suffix(':')
                .map(|w| w.trim().trim_matches(['\'', '"']));
            in_occurrences = false;
            continue;
        }
        let trimmed = line.trim();
        if trimmed.ends_with(':') {
            in_occurrences = trimmed == "occurrences:";
            continue;
        }
        let (Some(word), true) = (word, in_occurrences) else {
            continue;
        };
        let Some(rc) = trimmed.strip_prefix("- ") else {
            continue;
        };
        let found = words.of(word);
        let [key] = found[..] else {
            if found.is_empty() {
                sink.findings
                    .push(Finding::new("unresolved-link", "bible/config.yaml", word));
            } else if reported.insert(word) {
                sink.findings
                    .push(Finding::new("ambiguous-link", "bible/config.yaml", word));
            }
            continue;
        };
        let mut parts = rc.rsplit('/');
        let (Some(verse), Some(chapter), Some(book)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let (Some(book), Ok(chapter), Ok(verse)) = (
            mise::books::upper3(book.as_bytes()).map(BookKey::new),
            chapter.parse(),
            verse.parse(),
        ) else {
            sink.findings
                .push(Finding::new("bad-bref", "bible/config.yaml", rc));
            continue;
        };
        out.push(Link {
            book,
            chapter,
            verse,
            id: None,
            tags: None,
            quote: None,
            occurrence: None,
            article: key.clone(),
        });
    }
    out
}

/// The keys by their word after the category: `beast` → [kt/beast, other/beast].
struct Words<'k>(BTreeMap<&'k str, Vec<&'k String>>);

impl<'k> Words<'k> {
    fn new(keys: &'k [String]) -> Words<'k> {
        let mut words: BTreeMap<&str, Vec<&String>> = BTreeMap::new();
        for key in keys {
            words
                .entry(key.rsplit('/').next().unwrap_or(key))
                .or_default()
                .push(key);
        }
        Words(words)
    }

    fn of(&self, word: &str) -> &[&'k String] {
        self.0.get(word).map_or(&[], Vec::as_slice)
    }

    fn key(&self, key: &str) -> Option<&'k String> {
        self.of(key.rsplit('/').next().unwrap_or(key))
            .iter()
            .copied()
            .find(|k| k.as_str() == key)
    }
}

/// One `twl_BOOK.tsv`: Reference, ID, Tags, OrigWords, Occurrence, TWLink.
pub(crate) fn links(book: BookKey, path: &str, text: &str, sink: &mut Sink) -> Vec<Link> {
    let mut out = Vec::new();
    for line in text.lines().skip(1) {
        let cells: Vec<&str> = line.split('\t').collect();
        let [reference, id, tags, quote, occurrence, link, ..] = cells[..] else {
            if !line.trim().is_empty() {
                sink.findings.push(Finding::new("bad-row", path, line));
            }
            continue;
        };
        let article = TW
            .iter()
            .find_map(|p| link.strip_prefix(p))
            .map(str::to_owned);
        let place = reference.split_once(':').and_then(|(c, v)| {
            let verse = match v {
                "front" => 0,
                v => v.split(['-', ',']).next()?.parse::<u16>().ok()?,
            };
            Some((c.parse::<u16>().ok()?, verse))
        });
        let (Some(article), Some((chapter, verse))) = (article, place) else {
            sink.findings.push(Finding::new("bad-row", path, line));
            continue;
        };
        let text = |s: &str| Some(s.trim().to_owned()).filter(|s| !s.is_empty());
        let occurrence = text(occurrence).and_then(|o| {
            let n = o.parse::<i32>().ok().filter(|&n| n >= -1);
            if n.is_none() {
                sink.findings
                    .push(Finding::new("bad-occurrence", path, line));
            }
            n
        });
        out.push(Link {
            book,
            chapter,
            verse,
            id: text(id),
            tags: text(tags),
            quote: text(quote),
            occurrence,
            article,
        });
    }
    out
}

fn list(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

fn squeeze(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys() -> Vec<String> {
        ["kt/beast", "other/beast", "other/lion"]
            .map(str::to_owned)
            .to_vec()
    }

    #[test]
    fn a_bare_sibling_link_is_the_word_in_its_own_category() {
        let usfm = "\\p \\jmp beast|href=\"rc://*/tw/dict/bible/beast\"\\jmp*\n";
        let mut sink = Sink::default();
        assert_eq!(
            local_links(
                usfm,
                &Words::new(&keys()),
                "other",
                "bible/other/lion.md",
                &mut sink
            ),
            "\\p \\jmp beast|href=\"article:other/beast\"\\jmp*\n"
        );
        let mut sink = Sink::default();
        let from_names = local_links(
            usfm,
            &Words::new(&keys()),
            "names",
            "bible/names/x.md",
            &mut sink,
        );
        assert!(
            from_names.contains("rc://*/tw/dict/bible/beast"),
            "{from_names}"
        );
        assert_eq!(sink.findings[0].kind, "ambiguous-link");
    }

    #[test]
    fn a_config_word_two_categories_have_is_a_finding_not_a_guess() {
        let yaml = "---\nbeast:\n  occurrences:\n  - rc://en/ulb/book/rev/13/01\nlion:\n  occurrences:\n  - rc://en/ulb/book/rev/05/05\n";
        let mut sink = Sink::default();
        let links = occurrences(yaml, &Words::new(&keys()), &mut sink);
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].article, "other/lion");
        assert_eq!(sink.findings[0].kind, "ambiguous-link");
    }

    #[test]
    fn an_ambiguous_word_is_one_finding_however_often_it_is_used() {
        let yaml = "---\nbeast:\n  occurrences:\n  - rc://en/ulb/book/rev/13/01\n  - rc://en/ulb/book/rev/13/02\n";
        let mut sink = Sink::default();
        assert!(occurrences(yaml, &Words::new(&keys()), &mut sink).is_empty());
        assert_eq!(sink.findings.len(), 1);
        let usfm = "\\jmp a|href=\"rc://*/tw/dict/bible/beast\"\\jmp* \\jmp b|href=\"rc://*/tw/dict/bible/beast\"\\jmp*";
        let mut sink = Sink::default();
        local_links(
            usfm,
            &Words::new(&keys()),
            "names",
            "bible/names/x.md",
            &mut sink,
        );
        assert_eq!(sink.findings.len(), 1);
    }

    #[test]
    fn a_twl_occurrence_of_minus_one_is_every_one_and_a_bad_one_is_a_finding() {
        let tsv = "Reference\tID\tTags\tOrigWords\tOccurrence\tTWLink\n\
                   3:16\taz74\tkeyterm\tὁ Θεὸς\t-1\trc://*/tw/dict/bible/kt/god\n\
                   3:16\taz75\tkeyterm\tκόσμον\tx\trc://*/tw/dict/bible/kt/world\n";
        let jhn = BookKey::new(*b"JHN");
        let mut sink = Sink::default();
        let links = links(jhn, "twl_JHN.tsv", tsv, &mut sink);
        assert_eq!(links[0].occurrence, Some(-1));
        assert_eq!(links[1].occurrence, None);
        assert_eq!(sink.findings.len(), 1);
        assert_eq!(sink.findings[0].kind, "bad-occurrence");
    }
}
