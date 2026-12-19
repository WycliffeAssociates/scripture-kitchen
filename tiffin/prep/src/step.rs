//! ```text
//! Jhn.1.18#07=N(K)O  θεὸς (theos)  …  NA28+NA27+SBL+WH+Treg  υἱός … in: Tyn+TR+Byz
//! → \w θεὸς|lemma="θεός" strong="G2316" x-morph="N-NSM-T" x-apparatus="…"\w*
//! Gen.9.21#07=Q(K) → Q אָהֳלֽוֹ, K אָהֳלֹה, L אָהֳלֹֽה
//! ```

use std::collections::BTreeMap;
use std::fmt::Write;

use tiffin::{Apparatus, Container, Reading, ReadingKind};

use crate::{Error, Finding};

pub struct Amalgamated {
    pub bible: Container,
    pub words: usize,
    pub variants: usize,
    pub findings: Vec<Finding>,
}

const RIGHTS: &str = "CC BY 4.0. Tyndale House, Cambridge and STEPBible.org. https://STEPBible.github.io/STEPBible-Data/ Adapted to USFM with word readings, without translations or notes.";

#[derive(Default)]
struct Book {
    usfm: String,
    place: Option<(u16, u16)>,
}

/// Convert STEP's word rows. Interlinear blocks repeat the same text.
pub fn amalgamated(container: &Container) -> Result<Option<Amalgamated>, Error> {
    let mut books = BTreeMap::<String, Book>::new();
    let mut findings = Vec::new();
    let mut words = 0;
    let mut variants = 0;
    let mut greek = false;
    let mut hebrew = false;
    for (path, bytes) in &container.files {
        if path.starts_with("Older Formats/") {
            continue;
        }
        let name = path.rsplit('/').next().unwrap_or(path);
        if !name.ends_with(".txt") || !(name.starts_with("TAGNT") || name.starts_with("TAHOT")) {
            continue;
        }
        let nt = name.starts_with("TAGNT");
        greek |= nt;
        hebrew |= !nt;
        if greek && hebrew {
            return Err(Error::MixedStep);
        }
        let text = std::str::from_utf8(bytes).map_err(|_| Error::NotUtf8(path.clone()))?;
        for line in text.lines() {
            let id = line.split('\t').next().unwrap_or_default().trim();
            if id.as_bytes().get(3) != Some(&b'.') || !id.contains('#') {
                continue;
            }
            let Some((code, chapter, verse, kind)) = address(id) else {
                findings.push(Finding::new("step-row", path, id));
                continue;
            };
            let mut cols: Vec<_> = line.split('\t').map(str::trim).collect();
            let short = cols.len() < if nt { 8 } else { 12 };
            cols.resize(12, "");
            let mut word = if nt {
                greek_word(&cols)
            } else {
                hebrew_word(&cols, kind)
            };
            let escaped = [word.strong, word.lemma, word.morph]
                .iter()
                .any(|s| s.contains(['"', '|', '\\']));
            let incomplete = short
                || word.text.is_empty()
                || word.strong.is_empty()
                || word.lemma.is_empty()
                || word.morph.is_empty()
                || (nt
                    && (!cols[1].contains(" (") || !cols[3].contains('=') || cols[5].is_empty()));
            if escaped || incomplete || word.readings.is_none() {
                findings.push(Finding::new("step-word", path, id));
                let has_alternate = cols[6..8].iter().any(|s| !s.is_empty());
                if escaped || (nt && cols[5].is_empty()) || (word.text.is_empty() && !has_alternate)
                {
                    word.readings = None;
                }
            }
            let book = books.entry(code.clone()).or_default();
            if book.place.is_none() {
                writeln!(
                    book.usfm,
                    "\\id {code} STEPBible.org\n\\usfm 3.0\n\\h {code}"
                )
                .unwrap();
            }
            if book.place.map(|p| p.0) != Some(chapter) {
                write!(book.usfm, "\n\\c {chapter}").unwrap();
            }
            if book.place != Some((chapter, verse)) {
                if verse == 0 {
                    book.usfm.push_str("\n\\d");
                } else {
                    write!(book.usfm, "\n\\p \\v {verse}").unwrap();
                }
                book.place = Some((chapter, verse));
            }
            let encode = |s: &str| {
                if escaped {
                    s.replace('&', "&amp;")
                        .replace('"', "&quot;")
                        .replace('|', "&#124;")
                        .replace('\\', "&#92;")
                } else {
                    s.to_owned()
                }
            };
            write!(
                book.usfm,
                " \\w {}",
                word.text.replace('\\', "\\\\").replace('|', "\\|")
            )
            .unwrap();
            let mut sep = '|';
            let mut attr = |name: &str, value: &str| {
                if !value.is_empty() {
                    write!(book.usfm, "{sep}{name}=\"{value}\"").unwrap();
                    sep = ' ';
                }
            };
            for (key, value) in [
                ("lemma", word.lemma),
                ("strong", word.strong),
                ("x-morph", word.morph),
            ] {
                attr(key, &encode(value));
            }
            if word.text.is_empty() || (word.strong.is_empty() && word.lemma.is_empty()) {
                attr("x-step-word", "1");
            }
            if escaped {
                attr("x-step-escaped", "1");
            }
            if let Some(readings) = word.readings.filter(|r| !r.is_empty()) {
                attr(
                    "x-apparatus",
                    &Apparatus {
                        source: id.into(),
                        readings,
                    }
                    .attribute(),
                );
                variants += 1;
            }
            book.usfm.push_str("\\w*");
            words += 1;
        }
    }
    if !greek && !hebrew {
        return Ok(None);
    }
    if books.is_empty() {
        return Err(Error::Unsupported {
            subject: Some("STEP".into()),
            paths: container.files.iter().map(|(p, _)| p.clone()).collect(),
        });
    }
    let (title, lang, direction) = if greek {
        ("TAGNT", "grc", "ltr")
    } else {
        ("TAHOT", "hbo", "rtl")
    };
    let mut manifest = format!(
        "dublin_core:\n  conformsto: 'rc0.2'\n  format: 'text/usfm3'\n  identifier: 'step'\n  language:\n    direction: '{direction}'\n    identifier: '{lang}'\n    title: '{lang}'\n  rights: '{RIGHTS}'\n  title: 'STEPBible {title}'\n  type: 'bundle'\nprojects:\n"
    );
    let mut files = Vec::new();
    for (code, mut book) in books {
        writeln!(manifest, "- path: './{code}.usfm'").unwrap();
        book.usfm.push('\n');
        files.push((format!("{code}.usfm"), book.usfm.into_bytes()));
    }
    files.push(("manifest.yaml".into(), manifest.into_bytes()));
    Ok(Some(Amalgamated {
        bible: Container::new(files),
        words,
        variants,
        findings,
    }))
}

fn address(id: &str) -> Option<(String, u16, u16, &str)> {
    let (place, tail) = id.split_once('#')?;
    let (number, kind) = tail.split_once('=').unwrap_or((tail, ""));
    number.parse::<u16>().ok()?;
    let mut parts = place.split(['.', '(', '[', '{']);
    let code = parts.next()?.to_ascii_uppercase();
    if !mise::books::BOOK_CODES
        .iter()
        .any(|b| b.as_slice() == code.as_bytes())
    {
        return None;
    }
    Some((
        code,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        kind,
    ))
}

struct Tagged<'a> {
    text: String,
    lemma: &'a str,
    strong: &'a str,
    morph: &'a str,
    readings: Option<Vec<Reading>>,
}

fn editions(list: &str) -> Vec<String> {
    list.split('+')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

fn siglum(s: &str) -> &str {
    s.split(['«', '»']).next().unwrap_or(s)
}

fn greek(text: &str) -> String {
    text.trim()
        .trim_end_matches(['.', ',', '·', '·', ';', '!', '?'])
        .to_owned()
}

fn greek_word<'a>(c: &[&'a str]) -> Tagged<'a> {
    let (strong, morph) = c[3].split_once('=').unwrap_or((c[3], ""));
    let lemma = c[4].split(['=', ',']).next().unwrap_or_default();
    let text = greek(c[1].split_once(" (").map_or(c[1], |p| p.0));
    let readings = greek_readings(c, &text);
    Tagged {
        text,
        lemma,
        strong,
        morph,
        readings,
    }
}

fn greek_readings(c: &[&str], text: &str) -> Option<Vec<Reading>> {
    let mut readings = Vec::new();
    if c[5] != "NA28+NA27+Tyn+SBL+WH+Treg+TR+Byz" || !c[6].is_empty() || !c[7].is_empty() {
        readings.push(Reading {
            kind: ReadingKind::Base,
            text: text.to_owned(),
            editions: editions(c[5]),
        });
        for alt in c[6].split('¦').map(str::trim).filter(|s| !s.is_empty()) {
            let (word, rest) = alt.split_once(" (")?;
            let (_, support) = rest.rsplit_once(" in: ")?;
            readings.push(Reading {
                kind: ReadingKind::Variant,
                text: greek(word),
                editions: editions(support),
            });
        }
        for alt in c[7].split(';').map(str::trim).filter(|s| !s.is_empty()) {
            let (support, word) = alt.split_once(':')?;
            let support = editions(support);
            // The edition list includes witnesses whose spelling is given separately.
            for reading in &mut readings {
                reading
                    .editions
                    .retain(|e| !support.iter().any(|s| siglum(s) == siglum(e)));
            }
            readings.push(Reading {
                kind: ReadingKind::Spelling,
                text: greek(word),
                editions: support,
            });
        }
        readings.retain(|r| r.kind == ReadingKind::Base || !r.editions.is_empty());
    }
    Some(readings)
}

fn hebrew(text: &str) -> String {
    text.split("\\ ")
        .next()
        .unwrap_or("")
        .replace('/', "\u{2060}")
        .replace('\\', "")
        .trim_end_matches(['׃', '־', '׀'])
        .to_owned()
}

fn witnesses(s: &str) -> Vec<String> {
    s.chars()
        .filter(char::is_ascii_alphabetic)
        .map(|c| c.to_string())
        .collect()
}

fn hebrew_word<'a>(c: &[&'a str], kind: &str) -> Tagged<'a> {
    let text = hebrew(c[1]);
    let mut root = c[11]
        .split_once('{')
        .and_then(|(_, s)| s.split_once('}'))
        .map_or("", |p| p.0)
        .split('=');
    let strong = root
        .next()
        .unwrap_or_default()
        .split('#')
        .next()
        .unwrap_or_default();
    let lemma = root.next().unwrap_or_default();
    let readings = hebrew_readings(c, kind, &text);
    Tagged {
        text,
        lemma,
        strong,
        morph: c[5],
        readings,
    }
}

fn hebrew_readings(c: &[&str], kind: &str, text: &str) -> Option<Vec<Reading>> {
    let mut readings = Vec::new();
    if kind != "L" || !c[6].is_empty() || !c[7].is_empty() {
        readings.push(Reading {
            kind: ReadingKind::Base,
            text: text.to_owned(),
            editions: witnesses(kind.split('(').next()?),
        });
        for alt in c[6].split('¦').map(str::trim).filter(|s| !s.is_empty()) {
            let (support, rest) = alt.split_once('=')?;
            let word = rest.split_once(" (")?.1.split_once(')')?.0;
            readings.push(Reading {
                kind: ReadingKind::Variant,
                text: hebrew(word),
                editions: witnesses(support),
            });
        }
        for alt in c[7]
            .split([';', '¦'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let (support, word) = alt.split_once('=')?;
            readings.push(Reading {
                kind: ReadingKind::Spelling,
                text: hebrew(word.trim()),
                editions: witnesses(support),
            });
        }
    }
    readings.retain(|r| r.kind == ReadingKind::Base || !r.editions.is_empty());
    Some(readings)
}
