//! THE USJ ORACLE: every `<validated>pass</validated>` case in `testData/`
//! with a `origin.json`, compared as `serde_json::Value == Value`.
//!
//! ```text
//! testData/basic/minimal/origin.usfm  --lex--> --cst::build--> --usj()-->
//!     {"type":"USJ","version":"3.1","content":[…]}   ==   origin.json
//! ```
//!
//! testData is the COMMITTEE'S data, so the comparison is EXACT: no text
//! normalizer, no key-order munging beyond what `Value ==` already forgives. A
//! divergence is reported as the first JSON path that differs
//! (`content[3].content[0].marker`).
//!
//! `<validated>fail</validated>` cases stay out — that is where usfm-grammar's
//! `unmatched` damage shapes live, and our answer to damage is lint.
//!
//! Instrument: SHAPES — `testData/usfmtc`, the committee's weird-shape encoder.
//! Absent bytes are a loud failure, never a silent skip.

#![cfg(feature = "usj")]

use std::path::{Path, PathBuf};

use rayon::prelude::*;
use serde_json::Value;

use usfm_onion::{cst, lex, usj::usj};

/// The cases this pin does NOT claim, matched by path suffix. A case may only
/// leave the pin if its reason fits on ONE line, in one of three categories:
/// **ERRATUM** (the fixture states something its source bytes do not),
/// **PURPOSEFUL** (the fixtures contradict each other and we follow the
/// majority), **OPEN** (awaiting a ruling — currently none).
const EXCLUDED: &[(&str, &str)] = &[
    // ---- ERRATUM: the fixture disagrees with its own origin.usfm ----------
    (
        "biblica/CrossRefWithPipe",
        "ERRATUM: phantom trailing space — the source ends at `the ground,` with no newline (EOF is a block seam)",
    ),
    (
        "specExamples/table",
        "ERRATUM: a cell keeps the raw newline + line indent (`…Zurishaddai\\n        `) that every other fixture folds",
    ),
    (
        "specExamples/extended/contentCatogories1",
        "ERRATUM: literal newlines inside a note's text where the corpus otherwise collapses them to one space",
    ),
    (
        "special-cases/empty-attributes",
        "ERRATUM: invents a trailing space on `\\w ആകാശവും|lemma=…` content, and dumps a raw attribute list into another `\\w`'s content",
    ),
    (
        "biblica/PublishingVersesWithFormatting",
        "ERRATUM: `code` is `XXA` where the source says `\\id MAT` (and the description is kept verbatim)",
    ),
    (
        "advanced/complex",
        "ERRATUM: reads `\\k Book: \\k*` without its content space (minority of one) and omits every chapter/verse sid",
    ),
    (
        "advanced/footnote-structures",
        "ERRATUM: omits every chapter/verse sid the rest of the corpus carries",
    ),
    (
        "specExamples/footnote",
        "ERRATUM: invents a leading space on the `\\fv*\\ft As the scripture` seam that its own origin.xml does not carry (the `\\fv` graft itself now matches)",
    ),
    (
        "usfmjsTests/usfmBodyTestD",
        "ERRATUM: reads `\\fqa … \\fv 8\\fv* tail` as three note-level siblings where its OWN origin.xml nests both the `\\fv` and the tail inside `\\fqa`",
    ),
    (
        "special-cases/figure_with_quotes_in_desc",
        "ERRATUM: unescapes `alt=\"He said: \\\"…\\\"\"` — USFM defines no escapes, so `\\\"` lexes as a marker (src/attributes.rs's stated law)",
    ),
    // ---- PURPOSEFUL: the fixtures contradict, we follow the majority ------
    //
    // Unknown-marker pop-all recovery: `\s5` occurs 299 times in 21
    // validated-pass fixtures; 19 read our way, and the two that do not read it
    // two DIFFERENT ways.
    (
        "usfmjsTests/luk_quotes",
        "PURPOSEFUL: wants `\\s5` to swallow the following `\\v 17` text; 299 sibling `\\s5` occurrences want our reading, so pop-all recovery stands",
    ),
    (
        "usfmjsTests/usfm-body-testF",
        "PURPOSEFUL: wants `\\s5` inside `\\esb` to leave the sidebar open (and NOT swallow, unlike luk_quotes); pop-all recovery stands",
    ),
    (
        "specExamples/milestone",
        "PURPOSEFUL: wants the row-0 milestone `\\zms\\*` to leave `\\q1` open; also carries the literal-newline erratum (`answer ...\\n  `)",
    ),
    // Delimiter space at a seam: a space on either side of a marker seam
    // serializes to the same USFM, so USJ has two truthful spellings and the
    // fixtures use both. We fold the delimiter, which is the majority reading.
    (
        "usfmjsTests/isa_inline_quotes",
        "PURPOSEFUL: puts the `\\fqa men \\ft ,` seam space at the START of the `\\ft` content; we fold it as the delimiter",
    ),
    (
        "usfmjsTests/isa_verse_span",
        "PURPOSEFUL: same seam space, same folded delimiter — either side serializes identically",
    ),
    (
        "usfmjsTests/misc_footnotes",
        "PURPOSEFUL: same seam space, same folded delimiter — either side serializes identically",
    ),
    (
        "usfmjsTests/pro_quotes",
        "PURPOSEFUL: same seam space, same folded delimiter — either side serializes identically",
    ),
    (
        "usfmjsTests/tit_1_12_footnote",
        "PURPOSEFUL: same seam space, same folded delimiter — either side serializes identically",
    ),
    (
        "usfmjsTests/isa_footnote",
        "PURPOSEFUL: the seam space on the OTHER side — kept as a trailing space on `\\fqa`'s content, where we fold it",
    ),
    (
        "paratextTests/WordlistMarkerMissingFromGlossaryCitationForms",
        "PURPOSEFUL: invents a space at the `definition\\v 2` seam, where the source has none",
    ),
];

/// ERRATUM, forgiven narrowly: these fixtures drop the whitespace between two
/// words (`\w a\w* \w b\w*`, `\w a\w* \f …\f*` → no `" "`) that their source
/// has and their own origin.xml keeps. Only a `" "` with a word (char, note or
/// figure) on each side, milestones skipped, is removed before the exact
/// comparison, so a space at a line's edge or a second space in one gap still
/// fails; each listed fixture must have one.
const SPACE_BETWEEN_SPANS: &[&str] = &[
    "paratextTests/CharStyleClosedAndReopened",
    "paratextTests/FootnoteConsistencyCheck",
    "samples-from-wild/rv2",
    "samples-from-wild/rv3",
    "specExamples/cross-ref",
    "special-cases/IRV9",
    "special-cases/nesting",
    "usfmjsTests/57-TIT.greek",
    "usfmjsTests/57-TIT.partial",
    "usfmjsTests/acts-1-20.aligned",
    "usfmjsTests/acts_1_11.aligned",
    "usfmjsTests/acts_1_4.aligned",
    "usfmjsTests/acts_1_milestone",
    "usfmjsTests/acts_8-37-ugnt-footnote",
    "usfmjsTests/greek",
    "usfmjsTests/greek.oldformat",
    "usfmjsTests/heb-12-27.grc",
    "usfmjsTests/heb1-1_multi_alignment",
    "usfmjsTests/hebrew_words",
    "usfmjsTests/hebrew_words.oldformat",
    "usfmjsTests/mat-4-6",
    "usfmjsTests/mat-4-6.whitespace",
    "usfmjsTests/nb",
    "usfmjsTests/tit1-1_alignment",
    "usfmjsTests/tit1-1_alignment_strongs",
    "usfmjsTests/tit_1_12",
    "usfmjsTests/tit_1_12.alignment",
    "usfmjsTests/tit_1_12.oldformat",
    "usfmjsTests/tit_1_12.word.not.at.line.start",
    "usfmjsTests/tit_1_12_new_line",
    "usfmjsTests/tw_words",
    "usfmjsTests/tw_words_chunk",
];

#[test]
fn usj_matches_every_validated_pass_fixture() {
    let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../testData/usfmtc"));
    assert!(root.is_dir(), "no testData/usfmtc/");

    let mut cases = Vec::new();
    collect(root, &mut cases);
    cases.sort();
    // PINNED so the pin cannot shrink quietly: 207 validated-pass cases with an
    // `origin.json`, 20 of them excluded above. A new fixture or a mistyped
    // exclusion suffix moves this number and must be read.
    assert_eq!(
        cases.len(),
        187,
        "testData/usfmtc/ yielded {} claimable cases, expected 187 (207 validated-pass minus {} excluded)",
        cases.len(),
        EXCLUDED.len()
    );

    let results: Vec<Result<(), String>> = cases.par_iter().map(|case| check(case)).collect();

    let mut failures: Vec<&String> = Vec::new();
    for result in &results {
        if let Err(story) = result {
            failures.push(story);
        }
    }
    let passed = results.len() - failures.len();
    eprintln!(
        "usj corpus: {passed}/{} fixtures match ({} excluded)",
        results.len(),
        EXCLUDED.len()
    );
    if !failures.is_empty() {
        let mut report = String::new();
        for story in &failures {
            report.push_str(story);
            report.push('\n');
        }
        panic!(
            "{}/{} fixtures diverge:\n{report}",
            failures.len(),
            results.len()
        );
    }
}

/// The aligned `oldformat` fixtures put every `\zaln-s`, `\w` and `\zaln-e`
/// on its own line and are not validated, so the oracle never reads them.
/// Over every `origin.usfm`, validated or not, a whitespace-only item is
/// allowed only as the one space between two words.
#[test]
fn every_lone_space_sits_between_two_words() {
    let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../testData/usfmtc"));
    let mut sources = Vec::new();
    every_source(root, &mut sources);
    assert!(
        sources.len() >= 260,
        "only {} origin.usfm files",
        sources.len()
    );
    let stray: Vec<String> = sources
        .par_iter()
        .filter_map(|path| {
            let source = std::fs::read(path).ok()?;
            let text = std::str::from_utf8(&source).ok()?;
            let tokens = lex(text);
            let cst = cst::build(&tokens);
            let mut ours: Value = serde_json::from_str(&usj(&source, &tokens, &cst)).ok()?;
            drop_spaces_between_spans(&mut ours);
            lone_space(&ours).map(|at| format!("{}: {at}", path.display()))
        })
        .collect();
    assert!(stray.is_empty(), "{}", stray.join("\n"));
}

fn every_source(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            every_source(&path, out);
        } else if path.file_name().is_some_and(|name| name == "origin.usfm") {
            out.push(path);
        }
    }
}

/// The first whitespace-only string item left, with what is around it.
fn lone_space(value: &Value) -> Option<String> {
    match value {
        Value::Array(items) => items.iter().enumerate().find_map(|(at, item)| {
            if item.as_str().is_some_and(|text| text.trim().is_empty()) {
                let around = &items[at.saturating_sub(1)..(at + 2).min(items.len())];
                return Some(brief(&Value::Array(around.to_vec())));
            }
            lone_space(item)
        }),
        Value::Object(fields) => fields.values().find_map(lone_space),
        _ => None,
    }
}

/// Every directory holding `metadata.xml` + `origin.json` + `origin.usfm`
/// whose metadata CONTAINS `<validated>pass</validated>` — a plain string
/// search, deliberately no XML parser for one flag.
fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, out);
        }
    }
    let metadata = dir.join("metadata.xml");
    if !dir.join("origin.json").is_file() || !dir.join("origin.usfm").is_file() {
        return;
    }
    let Ok(metadata) = std::fs::read_to_string(&metadata) else {
        return;
    };
    if !metadata.contains("<validated>pass</validated>") {
        return;
    }
    if EXCLUDED
        .iter()
        .any(|(suffix, _)| dir.to_string_lossy().ends_with(suffix))
    {
        return;
    }
    out.push(dir.to_path_buf());
}

fn check(case: &Path) -> Result<(), String> {
    let source = std::fs::read(case.join("origin.usfm")).expect("readable origin.usfm");
    let expected_bytes = std::fs::read(case.join("origin.json")).expect("readable origin.json");

    let tokens = lex(std::str::from_utf8(&source).expect("utf-8 origin.usfm"));
    let cst = cst::build(&tokens);
    let ours = usj(&source, &tokens, &cst);

    let expected: Value = serde_json::from_slice(&expected_bytes)
        .map_err(|error| format!("{}: fixture is not JSON: {error}", case.display()))?;
    let actual: Value = serde_json::from_str(&ours).map_err(|error| {
        format!(
            "{}: OUR output is not JSON: {error}\n{ours}",
            case.display()
        )
    })?;

    let mut actual = actual;
    if SPACE_BETWEEN_SPANS
        .iter()
        .any(|suffix| case.to_string_lossy().ends_with(suffix))
        && drop_spaces_between_spans(&mut actual) == 0
    {
        return Err(format!(
            "{}: listed in SPACE_BETWEEN_SPANS but has no space between spans",
            case.display()
        ));
    }
    if actual == expected {
        return Ok(());
    }
    let path = first_divergence("", &actual, &expected)
        .unwrap_or_else(|| "<equal by walk but not by ==>".to_string());
    Err(format!("{}: {path}", case.display()))
}

/// Removes every `" "` item that sits between two words; how many.
fn drop_spaces_between_spans(value: &mut Value) -> usize {
    let mut dropped = 0;
    match value {
        Value::Array(items) => {
            let mut at = 0;
            while at < items.len() {
                if items[at] == " "
                    && word_beside(items[..at].iter().rev())
                    && word_beside(items[at + 1..].iter())
                {
                    items.remove(at);
                    dropped += 1;
                } else {
                    at += 1;
                }
            }
            for item in items {
                dropped += drop_spaces_between_spans(item);
            }
        }
        Value::Object(fields) => {
            for field in fields.values_mut() {
                dropped += drop_spaces_between_spans(field);
            }
        }
        _ => {}
    }
    dropped
}

/// The first item past any milestones is a char (or `ref`), note or figure.
fn word_beside<'a>(mut items: impl Iterator<Item = &'a Value>) -> bool {
    let word = items.find(|item| item.get("type").and_then(Value::as_str) != Some("ms"));
    matches!(
        word.and_then(|item| item.get("type"))
            .and_then(Value::as_str),
        Some("char" | "ref" | "note" | "figure")
    )
}

/// The first path at which two values differ, in a shape a reader can paste
/// into a fixture: `content[3].content[0].marker`.
fn first_divergence(at: &str, ours: &Value, theirs: &Value) -> Option<String> {
    match (ours, theirs) {
        (Value::Array(ours), Value::Array(theirs)) => {
            for (index, (a, b)) in ours.iter().zip(theirs).enumerate() {
                if let Some(found) = first_divergence(&format!("{at}[{index}]"), a, b) {
                    return Some(found);
                }
            }
            if ours.len() != theirs.len() {
                return Some(format!(
                    "{at}: {} items, fixture has {}\n  ours:    {}\n  fixture: {}",
                    ours.len(),
                    theirs.len(),
                    brief(&Value::Array(ours.clone())),
                    brief(&Value::Array(theirs.clone()))
                ));
            }
            None
        }
        (Value::Object(ours), Value::Object(theirs)) => {
            // Keys in FIXTURE order first, so a missing key reads as missing
            // rather than as the next surviving key's mismatch.
            for (key, b) in theirs {
                match ours.get(key) {
                    Some(a) => {
                        if let Some(found) = first_divergence(&format!("{at}.{key}"), a, b) {
                            return Some(found);
                        }
                    }
                    None => return Some(format!("{at}.{key}: MISSING (fixture has {})", brief(b))),
                }
            }
            for (key, a) in ours {
                if !theirs.contains_key(key) {
                    return Some(format!("{at}.{key}: EXTRA (ours has {})", brief(a)));
                }
            }
            None
        }
        _ if ours == theirs => None,
        _ => Some(format!(
            "{at}\n  ours:    {}\n  fixture: {}",
            brief(ours),
            brief(theirs)
        )),
    }
}

/// A value, truncated — a whole subtree in a failure line hides the finding.
fn brief(value: &Value) -> String {
    let text = value.to_string();
    match text.char_indices().nth(160) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text,
    }
}
