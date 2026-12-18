//! The one writer every reader fills: a book of items, laid out by address.
//!
//! ```text
//! item(1, 3, to (1, 13), [x-id t4gv])   \c 1
//! item(1, 3, -, [])                      \p \v 3
//! item(1, 1, to (2, 3), [])              \zitem-s |x-id="t4gv" x-to="13"\*
//!                                        …
//!                                        \zitem-e\*
//!                                        \zitem-s\*
//!                                        …
//! ```
//!
//! Verses come out ascending and never bridged; items at one verse keep the
//! order they were added in. Verse 0 is the chapter's title: its items follow
//! the chapter intro, before the first `\v`:
//!
//! ```text
//! item(3, 0, -, [])                      \c 3
//! item(3, 1, -, [])
//!                                        \zitem-s\*
//!                                        …
//!                                        \zitem-e\*
//!                                        \p \v 1
//! ```
//!
//! Text goes through [`text`], attribute values through [`attr_value`]:
//!
//! ```text
//! a\b  ~  x|y  http://   →  a\\b  \~  x\|y  http:\//
//! say "hi"  (an attribute value)  →  say ″hi″   a value has no escape for `"`
//! ```

use std::collections::BTreeMap;

use mise::books::BookKey;
use tiffin::notes::{self, Book, Scope};

use super::Finding;

#[derive(Debug, Default)]
pub(crate) struct BookOut {
    pub(crate) intro: String,
    /// The book intro's fields, a JSON object.
    pub(crate) intro_fields: Option<String>,
    pub(crate) chapters: BTreeMap<u16, ChapterOut>,
}

#[derive(Debug, Default)]
pub(crate) struct ChapterOut {
    pub(crate) intro: String,
    verses: BTreeMap<u16, Vec<ItemOut>>,
}

#[derive(Debug)]
struct ItemOut {
    attrs: Vec<(&'static str, String)>,
    body: String,
    fields: Option<String>,
}

/// Where an item's range ends, when past the verse it starts at.
pub(crate) type To = Option<(u16, u16)>;

impl BookOut {
    pub(crate) fn chapter(&mut self, chapter: u16) -> &mut ChapterOut {
        self.chapters.entry(chapter).or_default()
    }

    pub(crate) fn item(
        &mut self,
        chapter: u16,
        verse: u16,
        to: To,
        mut attrs: Vec<(&'static str, String)>,
        body: String,
        fields: Option<String>,
    ) {
        attrs.retain(|(_, value)| !value.is_empty());
        if let Some((to_chapter, to_verse)) = to
            && (to_chapter, to_verse) > (chapter, verse)
        {
            let to = if to_chapter == chapter {
                to_verse.to_string()
            } else {
                format!("{to_chapter}:{to_verse}")
            };
            attrs.push(("x-to", to));
        }
        self.chapter(chapter)
            .verses
            .entry(verse)
            .or_default()
            .push(ItemOut {
                attrs,
                body,
                fields,
            });
    }

    /// The book written, its fields lined up with [`notes::items`]: the
    /// intro's, none for a chapter intro, then each item's in the order written.
    pub(crate) fn finish(&self, book: BookKey, title: &str) -> Book {
        let usfm = self.write(book, title);
        let mut written = self
            .chapters
            .values()
            .flat_map(|ch| ch.verses.values().flatten())
            .map(|item| item.fields.clone());
        let mut fields: Vec<Option<String>> = notes::items(&usfm)
            .iter()
            .map(|item| match item.scope {
                Scope::BookIntro => self.intro_fields.clone(),
                Scope::ChapterIntro => None,
                Scope::Verse => written.next().flatten(),
            })
            .collect();
        if fields.iter().all(Option::is_none) {
            fields.clear();
        }
        Book { book, usfm, fields }
    }

    fn write(&self, book: BookKey, title: &str) -> String {
        let name = canon::book(book).map_or("", |b| b.english);
        let mut out = format!("\\id {book} {title}\n\\usfm 3.1\n\\h {name}\n");
        out.push_str(&self.intro);
        for (chapter, ch) in &self.chapters {
            out.push_str(&format!("\\c {chapter}\n"));
            out.push_str(&ch.intro);
            for (verse, items) in &ch.verses {
                if *verse > 0 {
                    out.push_str(&format!("\\p \\v {verse}\n"));
                }
                for item in items {
                    out.push_str("\\zitem-s");
                    for (i, (name, value)) in item.attrs.iter().enumerate() {
                        out.push_str(if i == 0 { " |" } else { " " });
                        out.push_str(&format!("{name}=\"{value}\""));
                    }
                    out.push_str("\\*\n");
                    out.push_str(&item.body);
                    out.push_str("\\zitem-e\\*\n");
                }
            }
        }
        out
    }
}

/// Text USFM would read as markup, escaped with USFM 3.1's text escapes.
pub(crate) fn text(out: &mut String, text: &str) {
    let mut prev = '\0';
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '~' => out.push_str("\\~"),
            '|' => out.push_str("\\|"),
            '/' if prev == '/' => {
                out.pop();
                out.push_str("\\//");
            }
            '\n' | '\r' | '\t' => out.push(' '),
            c => out.push(c),
        }
        prev = c;
    }
}

/// A value inside `name="…"`. USFM gives values no escapes, so a `"` becomes
/// `″` and a `\` or `|` is dropped; each is a finding.
pub(crate) fn attr_value(value: &str, path: &str, findings: &mut Vec<Finding>) -> String {
    let value = value.trim();
    if value.contains(['"', '\\', '|']) {
        findings.push(Finding::new("attribute-escape", path, value));
    }
    value
        .replace('"', "″")
        .replace(['\\', '|'], "")
        .replace(['\n', '\r', '\t'], " ")
}

/// One paragraph line: `\p text\n`; nothing for an empty paragraph.
pub(crate) fn line(out: &mut String, marker: &str, content: &str) {
    let content = content.trim();
    if content.is_empty() && marker != "esbe" {
        return;
    }
    out.push('\\');
    out.push_str(marker);
    if !content.is_empty() {
        out.push(' ');
        out.push_str(content);
    }
    out.push('\n');
}

/// A JSON object of string values, `None` when every value is empty:
/// `[("Tags", "keyterm")]` → `{"Tags":"keyterm"}`.
pub(crate) fn json(pairs: &[(&str, &str)]) -> Option<String> {
    let mut out = String::from("{");
    for (name, value) in pairs.iter().filter(|(_, value)| !value.is_empty()) {
        if out.len() > 1 {
            out.push(',');
        }
        quoted(name, &mut out);
        out.push(':');
        quoted(value, &mut out);
    }
    out.push('}');
    (out.len() > 2).then_some(out)
}

/// `[("forms", ["grace", "gracious"]), ("related", [])]` → `{"forms":["grace","gracious"]}`.
pub(crate) fn json_lists(pairs: &[(&str, Vec<String>)]) -> Option<String> {
    let mut out = String::from("{");
    for (name, values) in pairs.iter().filter(|(_, values)| !values.is_empty()) {
        if out.len() > 1 {
            out.push(',');
        }
        quoted(name, &mut out);
        out.push_str(":[");
        for (i, value) in values.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            quoted(value, &mut out);
        }
        out.push(']');
    }
    out.push('}');
    (out.len() > 2).then_some(out)
}

fn quoted(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}
