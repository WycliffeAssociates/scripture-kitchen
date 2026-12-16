//! The space between two `\w` words is text in every view onion writes.
//!
//! ```text
//! \v 1 \w Then\w* \w was\w* \w Jesus\w*     html, usj, usx, blocks, text → "Then was Jesus"
//! \zaln-s …\*\w Then\w*\zaln-e\*\n\zaln-s …   aligned, one word per line → the same
//! ```

#![cfg(all(feature = "blocks", feature = "html", feature = "usj", feature = "usx"))]

use serde_json::Value;
use usfm_onion::blocks::{Inline, Show, blocks};
use usfm_onion::cst::build;
use usfm_onion::{Filter, lex, mask};

const TAGGED: &str = "\\id MAT\n\\c 4\n\\p\n\\v 1 \\w Then|strong=\"G5119\"\\w* \\w was|strong=\"G3588\"\\w* \\w Jesus|strong=\"G2424\"\\w*\n";

const ALIGNED: &str = concat!(
    "\\id MAT\n\\c 4\n\\p\n\\v 1 ",
    "\\zaln-s |x-strong=\"G5119\"\\*\\w Then\\w*\\zaln-e\\*\n",
    "\\zaln-s |x-strong=\"G3588\"\\*\\w was\\w*\\zaln-e\\*\n",
    "\\zaln-s |x-strong=\"G2424\"\\*\\w Jesus\\w*\\zaln-e\\*\n"
);

fn untagged(markup: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in markup.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

fn usj_text(value: &Value, out: &mut String) {
    match value {
        Value::String(text) => out.push_str(text),
        Value::Array(items) => items.iter().for_each(|item| usj_text(item, out)),
        Value::Object(fields) => {
            if let Some(content) = fields.get("content") {
                usj_text(content, out);
            }
        }
        _ => {}
    }
}

#[test]
fn three_words_keep_their_spaces_in_every_view() {
    for source in [TAGGED, ALIGNED] {
        let tokens = lex(source);
        let cst = build(&tokens);
        let bytes = source.as_bytes();

        let html = untagged(&usfm_onion::html::html(bytes, &tokens, &cst));
        assert!(html.contains("Then was Jesus"), "{html}");

        let usj: Value = serde_json::from_str(&usfm_onion::usj::usj(bytes, &tokens, &cst)).unwrap();
        let mut text = String::new();
        usj_text(&usj, &mut text);
        assert_eq!(text, "Then was Jesus");

        let usx = untagged(&usfm_onion::usx::usx(bytes, &tokens, &cst));
        assert!(usx.contains("Then was Jesus"), "{usx}");

        let mut said = String::new();
        let made = blocks(
            source,
            &tokens,
            &cst,
            0..source.len() as u32,
            None,
            &Show::default(),
        );
        for block in &made.blocks {
            if let usfm_onion::blocks::Block::Para { body, .. } = block {
                for inline in body {
                    match inline {
                        Inline::Word(word) => said.push_str(&word.surface),
                        Inline::Text { text } => said.push_str(text),
                        _ => {}
                    }
                }
            }
        }
        assert_eq!(said.trim(), "Then was Jesus");

        let text = mask(bytes, &tokens, &cst, &Filter::verse_text()).text(bytes);
        assert_eq!(
            text.split_whitespace().collect::<Vec<_>>().join(" "),
            "Then was Jesus"
        );
    }
}
