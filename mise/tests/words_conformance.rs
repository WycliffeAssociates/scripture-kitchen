//! `words/conformance.tsv` is the reference answer for `words/1`, and this
//! implementation gives it.
//!
//! ```text
//! for every case:
//!     for_each_word(text)  == utf8 spans
//!     the same in UTF-16   == utf16 spans
//!     each word folded     == folded
//! ```
//!
//! The file is what another implementation (a TypeScript port, a Python
//! script) checks itself against. `WORDS_BLESS=1` rewrites the three answer
//! columns from this implementation, keeping each case's note and text; do
//! that only for new cases, since a changed answer is `words/2`.

use std::fmt::Write as _;
use std::path::Path;

use mise::words::{fold, for_each_word, is_word_glue};

const FILE: &str = "words/conformance.tsv";

struct Answer {
    utf8: String,
    utf16: String,
    folded: String,
}

fn answer(text: &str) -> Answer {
    let mut spans = Vec::new();
    for_each_word(text, |from, to| spans.push((from as usize, to as usize)));
    let utf16_at = |byte: usize| text[..byte].encode_utf16().count();
    let join = |spans: Vec<String>| spans.join(" ");
    Answer {
        utf8: join(spans.iter().map(|(f, t)| format!("{f}..{t}")).collect()),
        utf16: join(
            spans
                .iter()
                .map(|&(f, t)| format!("{}..{}", utf16_at(f), utf16_at(t)))
                .collect(),
        ),
        folded: join(
            spans
                .iter()
                .map(|&(f, t)| escape(&text[f..t].chars().map(fold).collect::<String>()))
                .collect(),
        ),
    }
}

/// `\\ \t \n \r` and `\u{HEX}` back to their scalars.
fn unescape(field: &str) -> String {
    let mut out = String::new();
    let mut chars = field.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('u') => {
                assert_eq!(chars.next(), Some('{'), "\\u{{ in {field:?}");
                let hex: String = chars.by_ref().take_while(|&c| c != '}').collect();
                let scalar = u32::from_str_radix(&hex, 16)
                    .ok()
                    .and_then(char::from_u32)
                    .unwrap_or_else(|| panic!("bad \\u{{{hex}}} in {field:?}"));
                out.push(scalar);
            }
            other => panic!("unknown escape \\{other:?} in {field:?}"),
        }
    }
    out
}

/// The scalars a reader would not see written literally: word glue, format
/// characters, and whitespace other than the space.
fn escape(word: &str) -> String {
    let mut out = String::new();
    for c in word.chars() {
        let format = mise::unicode::class_of(c).is_format();
        if c == '\\' {
            out.push_str("\\\\");
        } else if is_word_glue(c) || format || (c.is_whitespace() && c != ' ') {
            write!(out, "\\u{{{:x}}}", c as u32).unwrap();
        } else {
            out.push(c);
        }
    }
    out
}

#[test]
fn the_reference_answers_hold() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(FILE);
    let file = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{FILE} must be present: {error}"));
    let bless = std::env::var_os("WORDS_BLESS").is_some();
    let mut out = String::new();
    let mut cases = 0;
    let mut header = true;
    for line in file.lines() {
        if line.starts_with('#') {
            writeln!(out, "{line}").unwrap();
            continue;
        }
        if header {
            assert_eq!(
                line, "note\ttext\tutf8\tutf16\tfolded",
                "{FILE}: the header"
            );
            writeln!(out, "{line}").unwrap();
            header = false;
            continue;
        }
        // Trailing empty columns (no words) may lose their tabs to an editor.
        let mut fields: Vec<&str> = line.split('\t').collect();
        assert!(fields.len() <= 5, "{FILE}: five columns in {line:?}");
        fields.resize(5, "");
        let (note, text) = (fields[0], unescape(fields[1]));
        let got = answer(&text);
        cases += 1;
        if bless {
            writeln!(
                out,
                "{note}\t{}\t{}\t{}\t{}",
                fields[1], got.utf8, got.utf16, got.folded
            )
            .unwrap();
            continue;
        }
        assert_eq!(fields[2], got.utf8, "{note}: utf8 spans");
        assert_eq!(fields[3], got.utf16, "{note}: utf16 spans");
        let folded: Vec<String> = fields[4].split(' ').map(unescape).collect();
        let want: Vec<String> = got.folded.split(' ').map(unescape).collect();
        assert_eq!(folded, want, "{note}: folded words");
    }
    assert!(cases >= 39, "{FILE} holds its cases: {cases}");
    if bless {
        std::fs::write(&path, out).unwrap();
    }
}
