//! `testData/blocks/cases.json`, run against `blocks::blocks`: each case a USFM
//! snippet, the span to walk, and the blocks as one line each.
//!
//! ```text
//! p: ⟨1:1⟩a              a paragraph; `p+:` when it opened before the span
//! # s1: Title            a heading
//! [wj Come.]             a character span
//! (f + [ft Or b.])       a note: f, x or fe, then its caller
//! {and strong=G1 @0}     a word, its attributes, its group
//! ```

#![cfg(feature = "blocks")]

use serde_json::Value;
use usfm_onion::blocks::{Block, Blocks, Caller, Inline, NoteKind, Show, blocks};
use usfm_onion::cst::build;
use usfm_onion::resolve::{Address, Point, Resolution};
use usfm_onion::{lex, toc};

fn point(text: &str) -> Point {
    let (chapter, verse) = text.split_once(':').expect("chapter:verse");
    Point::verse(
        chapter.parse().expect("chapter"),
        verse.parse().expect("verse"),
    )
}

fn inlines(body: &[Inline]) -> String {
    let mut out = String::new();
    for inline in body {
        match inline {
            Inline::Text { text } => out.push_str(text),
            Inline::Char { style, body } => out.push_str(&format!("[{style} {}]", inlines(body))),
            Inline::Verse { chapter, verse } => out.push_str(&format!("⟨{chapter}:{verse}⟩")),
            Inline::Note { kind, caller, body } => {
                let kind = match kind {
                    NoteKind::Footnote => "f",
                    NoteKind::Xref => "x",
                    NoteKind::Endnote => "fe",
                };
                let caller = match caller {
                    Caller::Auto => "+",
                    Caller::Hidden => "-",
                    Caller::Given(given) => given,
                };
                out.push_str(&format!("({kind} {caller} {})", inlines(body)));
            }
            Inline::Break => out.push_str("//"),
            Inline::Word(word) => {
                let mut parts = vec![word.surface.clone()];
                for (name, value) in [
                    ("lemma", &word.lemma),
                    ("strong", &word.strong),
                    ("morph", &word.morph),
                ] {
                    if let Some(value) = value {
                        parts.push(format!("{name}={value}"));
                    }
                }
                parts.extend(
                    word.attrs
                        .iter()
                        .map(|(name, value)| format!("{name}={value}")),
                );
                if let Some(group) = word.group {
                    parts.push(format!("@{group}"));
                }
                out.push_str(&format!("{{{}}}", parts.join(" ")));
            }
        }
    }
    out
}

fn lines(blocks: &[Block], indent: &str, out: &mut Vec<String>) {
    for block in blocks {
        let line = match block {
            Block::Book { code, name } => format!("{indent}book {code} {name}"),
            Block::Chapter {
                number,
                label: None,
            } => format!("{indent}chapter {number}"),
            Block::Chapter {
                number,
                label: Some(label),
            } => {
                format!("{indent}chapter {number} \"{label}\"")
            }
            Block::Para {
                style,
                continued,
                body,
            } => {
                let more = if *continued { "+" } else { "" };
                format!("{indent}{style}{more}: {}", inlines(body))
            }
            Block::Heading { style, body } => format!("{indent}# {style}: {}", inlines(body)),
            Block::Table { columns, rows } => {
                let rows: Vec<String> = rows
                    .iter()
                    .map(|row| {
                        let cells: Vec<String> = row
                            .iter()
                            .map(|cell| {
                                let head = if cell.head { "*" } else { "" };
                                let align = match cell.align {
                                    usfm_onion::blocks::Align::Start => "",
                                    usfm_onion::blocks::Align::Center => "^",
                                    usfm_onion::blocks::Align::End => ">",
                                };
                                let span = if cell.span > 1 {
                                    format!("~{}", cell.span)
                                } else {
                                    String::new()
                                };
                                format!("{head}{align}{span}{}", inlines(&cell.body))
                            })
                            .collect();
                        format!("[{}]", cells.join("|"))
                    })
                    .collect();
                format!("{indent}table {columns}: {}", rows.join(" "))
            }
            Block::Sidebar { body } => {
                out.push(format!("{indent}sidebar {{"));
                lines(body, &format!("{indent}  "), out);
                format!("{indent}}}")
            }
            Block::Figure {
                src,
                caption,
                reference,
                alt,
                copy,
            } => format!(
                "{indent}fig src={src} caption=\"{}\" ref={reference} alt=\"{alt}\" copy=\"{copy}\"",
                inlines(caption)
            ),
        };
        out.push(line);
    }
}

fn groups(walked: &Blocks) -> Vec<String> {
    walked
        .groups
        .iter()
        .map(|group| {
            let source: Vec<String> = group
                .source
                .iter()
                .map(|attrs| {
                    let pairs: Vec<String> = attrs
                        .iter()
                        .map(|(name, value)| format!("{name}={value}"))
                        .collect();
                    pairs.join(" ")
                })
                .collect();
            let words: Vec<String> = group.words.iter().map(u32::to_string).collect();
            format!("g{} {} → {}", group.id, source.join(" + "), words.join(" "))
        })
        .collect()
}

fn walk(case: &Value) -> Blocks {
    let usfm = case["usfm"].as_str().expect("usfm");
    let tokens = lex(usfm);
    let cst = build(&tokens);
    let needle = |key: &str| {
        case.get(key).map(|needle| {
            let needle = needle.as_str().expect("a needle");
            usfm.find(needle)
                .unwrap_or_else(|| panic!("{needle} is in the usfm")) as u32
        })
    };
    let (span, para) = match case.get("ref") {
        Some(reference) => {
            let reference = reference.as_str().expect("ref");
            let (from, to) = reference.split_once('-').unwrap_or((reference, reference));
            let address = Address::Verses {
                from: point(from),
                to: point(to),
            };
            let Resolution::Found {
                span,
                opening,
                para,
                ..
            } = toc(usfm.as_bytes(), &tokens).resolve(usfm, &address)
            else {
                panic!("{reference} is found");
            };
            (opening..span.end, para)
        }
        None => {
            let from = needle("from").unwrap_or(0);
            let to = needle("to").unwrap_or(usfm.len() as u32);
            let para = needle("para").map(|at| {
                let name = usfm[at as usize..]
                    .find(char::is_whitespace)
                    .expect("a marker");
                at..at + name as u32
            });
            (from..to, para)
        }
    };
    let mut show = Show::default();
    for part in case
        .get("hide")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        match part.as_str().expect("a part") {
            "verses" => show.verses = false,
            "headings" => show.headings = false,
            "notes" => show.notes = false,
            "xrefs" => show.xrefs = false,
            "words" => show.words = false,
            other => panic!("no part {other}"),
        }
    }
    blocks(usfm, &tokens, &cst, span, para, &show)
}

#[test]
fn every_case_walks_as_recorded() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../testData/blocks/cases.json");
    let text = std::fs::read_to_string(path).expect("testData/blocks/cases.json");
    let cases: Vec<Value> = serde_json::from_str(&text).expect("cases.json parses");
    assert!(cases.len() > 20, "cases.json holds the rule cases");
    let mut failures = Vec::new();
    for case in &cases {
        let name = case["name"].as_str().expect("name");
        let walked = walk(case);
        let mut got = Vec::new();
        lines(&walked.blocks, "", &mut got);
        let want: Vec<String> =
            serde_json::from_value(case["expect"].clone()).expect("expect lines");
        if got != want {
            failures.push(format!("{name}\n  want {want:#?}\n  got  {got:#?}"));
        }
        let want: Vec<String> = case.get("groups").map_or_else(Vec::new, |groups| {
            serde_json::from_value(groups.clone()).expect("group lines")
        });
        let got = groups(&walked);
        if got != want {
            failures.push(format!(
                "{name} (groups)\n  want {want:#?}\n  got  {got:#?}"
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "{} cases differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[cfg(feature = "serde")]
#[test]
fn blocks_round_trip_through_json() {
    let case = serde_json::json!({
        "usfm": "\\id MAT\n\\c 4\n\\p\n\\v 6 \\zaln-s |x-strong=\"G25320\"\\*\\w and|x-occurrence=\"1\"\\w*\\zaln-e\\*\\f - \\ft b\\f*\n",
    });
    let walked = walk(&case);
    let json = serde_json::to_value(&walked).expect("blocks serialize");
    assert_eq!(json["blocks"][2]["type"], "para");
    assert_eq!(json["blocks"][2]["body"][1]["type"], "word");
    assert_eq!(json["blocks"][2]["body"][1]["group"], 0);
    assert_eq!(json["blocks"][2]["body"][2]["caller"], "hidden");
    let back: Blocks = serde_json::from_value(json).expect("blocks deserialize");
    assert_eq!(back, walked);
}
