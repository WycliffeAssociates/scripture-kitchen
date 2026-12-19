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
        let text = std::str::from_utf8(bytes).map_err(|_| Error::NotUtf8(path.clone()))?;
        for line in text.lines() {
            let Some((id, _)) = line.split_once('\t') else {
                continue;
            };
            if id.as_bytes().get(3) != Some(&b'.') || !id.contains('#') {
                continue;
            }
            let cols: Vec<_> = line.split('\t').map(str::trim).collect();
            let Some((code, chapter, verse, kind)) = address(id)
                .filter(|_| cols.len() >= 8 && (nt || cols[1].is_empty() || cols.len() >= 12))
            else {
                findings.push(Finding::new("step-row", path, id));
                continue;
            };
            let tagged = if nt {
                greek_word(&cols)
            } else {
                hebrew_word(&cols, kind)
            };
            let Some(word) = tagged.filter(|w| {
                ![w.strong, w.lemma, w.morph, &w.text]
                    .iter()
                    .any(|v| v.contains(['"', '|', '\\']))
            }) else {
                findings.push(Finding::new("step-word", path, id));
                continue;
            };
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
            write!(book.usfm, " \\w {}|", word.text).unwrap();
            if !word.lemma.is_empty() {
                write!(
                    book.usfm,
                    "lemma=\"{}\" strong=\"{}\" x-morph=\"{}\"",
                    word.lemma, word.strong, word.morph
                )
                .unwrap();
            }
            if !word.readings.is_empty() {
                let apparatus = Apparatus {
                    source: id.into(),
                    readings: word.readings,
                };
                if !word.lemma.is_empty() {
                    book.usfm.push(' ');
                }
                write!(book.usfm, "x-apparatus=\"{}\"", apparatus.attribute()).unwrap();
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
    let (title, lang, direction) = match (greek, hebrew) {
        (true, true) => ("TAGNT and TAHOT", "mul", "ltr"),
        (true, false) => ("TAGNT", "grc", "ltr"),
        _ => ("TAHOT", "hbo", "rtl"),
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
    let (number, kind) = tail.split_once('=')?;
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
    readings: Vec<Reading>,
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

fn greek_word<'a>(c: &[&'a str]) -> Option<Tagged<'a>> {
    let (strong, morph) = c[3].split_once('=')?;
    let lemma = c[4].split(['=', ',']).next()?;
    let text = c[1]
        .split_once(" (")?
        .0
        .trim_end_matches(['.', ',', '·', '·', ';', '!', '?'])
        .to_owned();
    let mut readings = Vec::new();
    if c[5] != "NA28+NA27+Tyn+SBL+WH+Treg+TR+Byz" || !c[6].is_empty() || !c[7].is_empty() {
        readings.push(Reading {
            kind: ReadingKind::Base,
            text: text.clone(),
            editions: editions(c[5]),
        });
        for alt in c[6].split('¦').map(str::trim).filter(|s| !s.is_empty()) {
            let (word, rest) = alt.split_once(" (")?;
            let (_, support) = rest.rsplit_once(" in: ")?;
            readings.push(Reading {
                kind: ReadingKind::Variant,
                text: word.into(),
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
                text: word.trim().into(),
                editions: support,
            });
        }
        readings.retain(|r| !r.editions.is_empty());
    }
    Some(Tagged {
        text,
        lemma,
        strong,
        morph,
        readings,
    })
}

fn hebrew(text: &str) -> String {
    text.split("\\ ")
        .next()
        .unwrap_or("")
        .replace(['/', '\\'], "")
        .trim_end_matches(['׃', '־', '׀'])
        .to_owned()
}

fn witnesses(s: &str) -> Vec<String> {
    s.chars()
        .filter(char::is_ascii_alphabetic)
        .map(|c| c.to_string())
        .collect()
}

fn hebrew_word<'a>(c: &[&'a str], kind: &str) -> Option<Tagged<'a>> {
    // UHB marks morpheme boundaries with a word joiner.
    let text = hebrew(&c[1].replace('/', "\u{2060}"));
    let (strong, lemma) = if c[1].is_empty() {
        ("", "")
    } else {
        let mut root = c[11].split_once('{')?.1.split('=');
        (root.next()?.split('#').next()?, root.next()?)
    };
    let mut readings = Vec::new();
    if kind != "L" || !c[6].is_empty() || !c[7].is_empty() {
        readings.push(Reading {
            kind: ReadingKind::Base,
            text: text.clone(),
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
    Some(Tagged {
        text,
        lemma,
        strong,
        morph: c[5],
        readings,
    })
}
