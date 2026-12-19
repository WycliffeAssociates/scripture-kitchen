//! UBS's open dictionaries (Greek NT 1.1, Hebrew 0.9.4, JSON) as a lexicon:
//! an article per entry, its Strong's numbers and lemma as lexemes, its
//! meanings as senses with their verses.
//!
//! ```text
//! { "MainId": "002321000000000", "Lemma": "θεός", "StrongCodes": ["G2316"],
//!   "BaseForms": [{ "PartsOfSpeech": ["noun, m."], "LEXMeanings": [{
//!     "LEXID": "002321001001000", "LEXEntryCode": "12.1",
//!     "LEXDomains": [{ "Domain": "Supernatural Beings and Powers" }], "LEXSubDomains": […],
//!     "LEXSenses": [{ "DefinitionShort": "the one supreme supernatural being …",
//!                     "Glosses": ["God"], "Comments": "…" }],
//!     "LEXReferences": ["04000102300044", …] }] }] }
//!   → Article { key: "002321000000000", title: "θεός",
//!               usfm: "\m θεός, noun, m.\n\s1 1. God (12.1)\n\p the one supreme …\n…" }
//!     Lexeme { strong: Some("G2316"), lemma: "θεός", article: "002321000000000" }
//!     Sense { id: 2321001001000, code: Some("12.1"), part_of_speech: Some("noun, m."),
//!             glosses: ["God"], domains: ["Supernatural Beings and Powers", "Supernatural Beings"],
//!             refs: [MAT 1:23, …] }
//! ```
//!
//! A reference is `BBBCCCVVV` then the word (Greek `WWWWW`, Hebrew `SSWWW`),
//! books 1–66 in canon order; the verse is kept, the word number is not. An
//! Aramaic `A` number is Strong's `H` number, and a bare one takes the
//! dictionary's letter; a compound name's `H0410+H1285` is a finding. Inline codes: `{L:text<SDBG:lemma…>}`
//! a link to the entry for the lemma, `{S:ref}` a verse, `{N:001}` a note's
//! call `[1]`, `{D:93.405}` and `{A:NIV}` their text. The JSON file chosen is
//! `UBS…Dic-v…-<language>.JSON`, English when the folder holds several.

use std::collections::BTreeMap;

use mise::books::BookKey;
use serde_json::Value;
use tiffin::notes::{Article, Lexeme, Parts, Sense, VerseRef};
use unicode_normalization::UnicodeNormalization;

use crate::out;
use crate::{Error, Finding, Sink};

const BOOKS: [&str; 66] = [
    "GEN", "EXO", "LEV", "NUM", "DEU", "JOS", "JDG", "RUT", "1SA", "2SA", "1KI", "2KI", "1CH",
    "2CH", "EZR", "NEH", "EST", "JOB", "PSA", "PRO", "ECC", "SNG", "ISA", "JER", "LAM", "EZK",
    "DAN", "HOS", "JOL", "AMO", "OBA", "JON", "MIC", "NAM", "HAB", "ZEP", "HAG", "ZEC", "MAL",
    "MAT", "MRK", "LUK", "JHN", "ACT", "ROM", "1CO", "2CO", "GAL", "EPH", "PHP", "COL", "1TH",
    "2TH", "1TI", "2TI", "TIT", "PHM", "HEB", "JAS", "1PE", "2PE", "1JN", "2JN", "3JN", "JUD",
    "REV",
];

/// The dictionary file a container holds, as (path, language).
pub(crate) fn find(files: &[(String, Vec<u8>)]) -> Option<(&str, String)> {
    let mut found: Vec<(&str, String)> = files
        .iter()
        .filter_map(|(path, _)| {
            let name = path.rsplit('/').next()?;
            let stem = name
                .strip_suffix(".JSON")
                .or_else(|| name.strip_suffix(".json"))?;
            if !name.starts_with("UBS") {
                return None;
            }
            let (_, rest) = stem.split_once("Dic-v")?;
            let (_, language) = rest.split_once('-')?;
            Some((path.as_str(), language.to_owned()))
        })
        .collect();
    found.sort_by_key(|(_, language)| language != "en");
    found.into_iter().next()
}

pub(crate) fn read(
    files: &[(String, Vec<u8>)],
    path: &str,
    language: &str,
    sink: &mut Sink,
) -> Result<Parts, Error> {
    let bytes = files
        .iter()
        .find(|(p, _)| p == path)
        .map(|(_, b)| b.as_slice())
        .unwrap_or_default();
    sink.source_bytes += bytes.len();
    let entries: Vec<Value> = serde_json::from_slice(bytes).map_err(|e| Error::Json {
        path: path.to_owned(),
        message: e.to_string(),
    })?;
    let mut lemmas: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for entry in &entries {
        if let (Some(key), Some(lemma)) = (str_at(entry, "MainId"), str_at(entry, "Lemma")) {
            lemmas.entry(fold(lemma)).or_default().push(key.to_owned());
        }
    }
    let letter = if path.contains("Hebrew") { "H" } else { "G" };
    let mut parts = Parts::default();
    for entry in &entries {
        let (Some(key), Some(lemma)) = (str_at(entry, "MainId"), str_at(entry, "Lemma")) else {
            sink.findings
                .push(Finding::new("entry-without-id", path, &entry.to_string()));
            continue;
        };
        let lemma = nfc(lemma);
        let strongs = strings_at(entry, "StrongCodes");
        let mut keys: Vec<Option<String>> = strongs
            .iter()
            .filter(|s| !s.is_empty())
            .filter_map(|s| {
                let written = if s.starts_with(|c: char| c.is_ascii_digit()) {
                    format!("{letter}{s}")
                } else {
                    s.replacen('A', "H", 1)
                };
                let strong = tiffin::strong_key(&written).map(|k| {
                    k.trim_end_matches(|c: char| c.is_ascii_alphabetic())
                        .to_owned()
                });
                if strong.is_none() {
                    sink.findings
                        .push(Finding::new("bad-strong", path, &format!("{key}: {s}")));
                }
                strong.map(Some)
            })
            .collect();
        let mut seen = Vec::new();
        keys.retain(|k| {
            let first = !seen.contains(k);
            seen.push(k.clone());
            first
        });
        if keys.is_empty() {
            keys.push(None);
        }
        for strong in keys {
            parts.lexemes.push(Lexeme {
                strong,
                lemma: fold(&lemma),
                article: key.to_owned(),
            });
        }
        let ctx = Ctx {
            lemmas: &lemmas,
            path,
            key,
        };
        let mut usfm = String::new();
        let mut number = 0;
        for base in list_at(entry, "BaseForms") {
            let part_of_speech = strings_at(base, "PartsOfSpeech").join(", ");
            let mut head = lemma.clone();
            if !part_of_speech.is_empty() {
                head.push_str(", ");
                head.push_str(&part_of_speech);
            }
            let mut line = String::new();
            out::text(&mut line, &head);
            out::line(&mut usfm, "m", &line);
            for meaning in list_at(base, "LEXMeanings") {
                let Some(id) = str_at(meaning, "LEXID").and_then(|id| id.parse::<u64>().ok())
                else {
                    sink.findings
                        .push(Finding::new("sense-without-id", path, key));
                    continue;
                };
                number += 1;
                let sense = list_at(meaning, "LEXSenses")
                    .into_iter()
                    .find(|s| str_at(s, "LanguageCode").is_none_or(|l| l == language));
                let glosses: Vec<String> = sense
                    .map(|s| strings_at(s, "Glosses"))
                    .unwrap_or_default()
                    .iter()
                    .map(|g| ctx.plain(g))
                    .filter(|g| !g.is_empty())
                    .collect();
                let definition = sense
                    .and_then(|s| str_at(s, "DefinitionShort"))
                    .filter(|d| !d.trim().is_empty());
                let code = str_at(meaning, "LEXEntryCode")
                    .map(str::trim)
                    .filter(|c| !c.is_empty());
                let domains: Vec<String> = ["LEXDomains", "LEXSubDomains"]
                    .iter()
                    .flat_map(|field| list_at(meaning, field))
                    .filter_map(|d| str_at(d, "Domain"))
                    .map(|d| d.trim().to_owned())
                    .filter(|d| !d.is_empty())
                    .collect();
                let mut refs = Vec::new();
                for written in strings_at(meaning, "LEXReferences") {
                    match verse(&written) {
                        Some(v) => refs.push(v),
                        None => sink.findings.push(Finding::new(
                            "bad-reference",
                            path,
                            &format!("{key}: {written}"),
                        )),
                    }
                }
                let mut heading = format!("{number}. {}", glosses.join("; "));
                if let Some(code) = code {
                    heading.push_str(&format!(" ({code})"));
                }
                let mut line = String::new();
                out::text(&mut line, heading.trim());
                out::line(&mut usfm, "s1", &line);
                if let Some(definition) = definition {
                    out::line(&mut usfm, "p", &ctx.usfm(definition));
                }
                if let Some(long) = sense
                    .and_then(|s| str_at(s, "DefinitionLong"))
                    .filter(|d| !d.trim().is_empty())
                {
                    out::line(&mut usfm, "p", &ctx.usfm(long));
                }
                if !domains.is_empty() {
                    let mut line = String::new();
                    out::text(&mut line, &domains.join(" › "));
                    out::line(&mut usfm, "m", &line);
                }
                if let Some(comments) = sense
                    .and_then(|s| str_at(s, "Comments"))
                    .filter(|c| !c.trim().is_empty())
                {
                    out::line(&mut usfm, "p", &ctx.usfm(comments));
                }
                parts.senses.push(Sense {
                    id,
                    article: key.to_owned(),
                    code: code.map(str::to_owned),
                    part_of_speech: Some(part_of_speech.clone()).filter(|p| !p.is_empty()),
                    glosses,
                    definition: definition.map(|d| ctx.plain(d)),
                    domains,
                    refs,
                });
            }
        }
        let notes = list_at(entry, "Notes");
        if !notes.is_empty() {
            out::line(&mut usfm, "s1", "Notes");
            for note in notes {
                let Some(content) = str_at(note, "Content") else {
                    continue;
                };
                let call = note.get("Caller").and_then(Value::as_u64).unwrap_or(0);
                let mut cited: Vec<String> = strings_at(note, "References")
                    .iter()
                    .filter_map(|r| verse(r))
                    .map(|v| {
                        format!(
                            "\\ref {0} {1}:{2}|loc=\"{0} {1}:{2}\"\\ref*",
                            v.book, v.chapter, v.verse
                        )
                    })
                    .collect();
                cited.dedup();
                let mut line = format!("[{call}] {}", ctx.usfm(content));
                if !cited.is_empty() {
                    line.push_str(&format!(" ({})", cited.join(", ")));
                }
                out::line(&mut usfm, "li1", &line);
            }
        }
        let fields = serde_json::json!({ "strongs": strongs }).to_string();
        parts.articles.push(Article {
            key: key.to_owned(),
            title: lemma,
            usfm,
            refs: Vec::new(),
            further: Vec::new(),
            fields: Some(fields),
        });
    }
    Ok(parts)
}

struct Ctx<'a> {
    lemmas: &'a BTreeMap<String, Vec<String>>,
    path: &'a str,
    key: &'a str,
}

impl Ctx<'_> {
    /// The text with inline codes as plain text: `{L:x<…>}` → x, `{S:…}` → `ACT 16:22`.
    fn plain(&self, text: &str) -> String {
        let mut out = String::new();
        codes(text, |piece| match piece {
            Piece::Text(t) => out.push_str(t),
            Piece::Code(kind, value) => out.push_str(&shown(kind, value)),
        });
        out.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// The text as USFM: a lemma link a `\jmp` to its entry, a verse a `\ref`.
    fn usfm(&self, text: &str) -> String {
        let mut usfm = String::new();
        codes(text, |piece| match piece {
            Piece::Text(t) => out::text(&mut usfm, t),
            Piece::Code('L', value) => {
                let (shown, target) = value.split_once('<').unwrap_or((value, ""));
                let lemma = target
                    .trim_end_matches('>')
                    .split(':')
                    .nth(1)
                    .map(fold)
                    .unwrap_or_default();
                let mut text = String::new();
                out::text(&mut text, shown);
                match self.lemmas.get(&lemma).map(Vec::as_slice) {
                    Some([key]) if key != self.key => {
                        usfm.push_str(&format!("\\jmp {text}|href=\"article:{key}\"\\jmp*"));
                    }
                    _ => usfm.push_str(&text),
                }
            }
            Piece::Code('S', value) => match verse(value) {
                Some(v) => usfm.push_str(&format!(
                    "\\ref {0} {1}:{2}|loc=\"{0} {1}:{2}\"\\ref*",
                    v.book, v.chapter, v.verse
                )),
                None => out::text(&mut usfm, value),
            },
            Piece::Code(kind, value) => out::text(&mut usfm, &shown(kind, value)),
        });
        let _ = self.path;
        usfm.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

enum Piece<'t> {
    Text(&'t str),
    Code(char, &'t str),
}

/// Splits `text` at `{X:…}` codes; an unclosed or unknown one is text.
fn codes<'t>(text: &'t str, mut each: impl FnMut(Piece<'t>)) {
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let code = rest[open + 1..].chars().next();
        let closed = rest[open..].find('}').map(|c| open + c);
        match (code, closed) {
            (Some(kind @ ('L' | 'S' | 'N' | 'D' | 'A')), Some(close))
                if rest[open + 1..].get(1..2) == Some(":") =>
            {
                each(Piece::Text(&rest[..open]));
                each(Piece::Code(kind, &rest[open + 3..close]));
                rest = &rest[close + 1..];
            }
            _ => {
                each(Piece::Text(&rest[..=open]));
                rest = &rest[open + 1..];
            }
        }
    }
    each(Piece::Text(rest));
}

fn shown(kind: char, value: &str) -> String {
    match kind {
        'L' => value.split('<').next().unwrap_or(value).to_owned(),
        'S' => verse(value).map_or_else(
            || value.to_owned(),
            |v| format!("{} {}:{}", v.book, v.chapter, v.verse),
        ),
        'N' => format!("[{}]", value.trim_start_matches('0')),
        _ => value.to_owned(),
    }
}

/// `04300301600012` → JHN 3:16; anything after the 14 digits is dropped.
fn verse(written: &str) -> Option<VerseRef> {
    let digits = written.get(..14)?;
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let book: usize = digits[..3].parse().ok()?;
    let code = BOOKS.get(book.checked_sub(1)?)?;
    Some(VerseRef {
        book: BookKey::new(mise::books::upper3(code.as_bytes())?),
        chapter: digits[3..6].parse().ok()?,
        verse: digits[6..9].parse().ok()?,
    })
}

fn nfc(text: &str) -> String {
    text.trim().nfc().collect()
}

fn fold(text: &str) -> String {
    mise::lemma::fold_lemma(text.trim(), mise::lemma::Fold::Key).into_owned()
}

fn str_at<'v>(value: &'v Value, key: &str) -> Option<&'v str> {
    value.get(key)?.as_str()
}

fn list_at<'v>(value: &'v Value, key: &str) -> Vec<&'v Value> {
    value
        .get(key)
        .and_then(Value::as_array)
        .map(|items| items.iter().collect())
        .unwrap_or_default()
}

fn strings_at(value: &Value, key: &str) -> Vec<String> {
    list_at(value, key)
        .into_iter()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strongs_numbers_are_one_lexeme_each_and_senses_number_without_gaps() {
        let json = r#"[{"MainId": "000001000000000", "Lemma": "ἄλφα",
            "StrongCodes": ["G0001", "G0002", "G00010"],
            "BaseForms": [{"PartsOfSpeech": ["noun"], "LEXMeanings": [
                {"LEXSenses": [{"Glosses": ["lost"]}]},
                {"LEXID": "000001001001000", "LEXSenses": [{"Glosses": ["first"]}]},
                {"LEXID": "000001001002000", "LEXSenses": [{"Glosses": ["second"]}]}]}]}]"#;
        let files = vec![(
            "UBSGreekNTDic-v1.1-en.JSON".to_owned(),
            json.as_bytes().to_vec(),
        )];
        let mut sink = Sink::default();
        let parts = read(&files, &files[0].0, "en", &mut sink).unwrap();
        let strongs: Vec<_> = parts.lexemes.iter().map(|l| l.strong.as_deref()).collect();
        assert_eq!(strongs, [Some("G0001"), Some("G0002")]);
        let usfm = &parts.articles[0].usfm;
        assert!(usfm.contains("\\s1 1. first\n"), "{usfm}");
        assert!(usfm.contains("\\s1 2. second\n"), "{usfm}");
        assert_eq!(sink.findings.len(), 1);
    }

    #[test]
    fn a_ubs_reference_is_a_verse() {
        let v = verse("04300301600012{N:001}").unwrap();
        assert_eq!(
            (v.book.to_string(), v.chapter, v.verse),
            ("JHN".into(), 3, 16)
        );
        assert_eq!(verse("06700100100002"), None);
        assert_eq!(verse("0430030"), None);
    }

    #[test]
    fn inline_codes_read_as_text_or_usfm() {
        let lemmas = BTreeMap::from([(fold("υἱός"), vec!["004321000000000".to_owned()])]);
        let ctx = Ctx {
            lemmas: &lemmas,
            path: "x",
            key: "002321000000000",
        };
        let text = "compare {L:υἱός<SDBG:υἱός:000004>} and {L:λόγος<SDBG:λόγος:000000>} at {S:04300301600012}{N:001} {A:NIV} {x}";
        assert_eq!(
            ctx.plain(text),
            "compare υἱός and λόγος at JHN 3:16[1] NIV {x}"
        );
        assert_eq!(
            ctx.usfm(text),
            "compare \\jmp υἱός|href=\"article:004321000000000\"\\jmp* and λόγος at \\ref JHN 3:16|loc=\"JHN 3:16\"\\ref*[1] NIV {x}"
        );
    }
}
