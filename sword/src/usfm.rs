//! Slots as USFM.
//!
//! ```text
//! 3:0  (heading)        \c 3
//! 3:1  Title, words     \d \w A Psalm|strong="H4210"\w* …
//!                       \p
//!                       \v 1 \w Lord|strong="H3068"\w*, …
//! 2:46 …, Part('a'), …  \v 46 …
//!                       \v 46a …
//! ```

use canon::BookKey;

use crate::places::Place;
use crate::slot::{Event, Role, Slot, Word};

/// One book of one text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Book {
    pub code: BookKey,
    /// 1 for the main text, 2 for the second of a book printed in two.
    pub text: u8,
    pub usfm: String,
}

type Events<'a> = [(Role, &'a Event)];

pub(crate) fn book(
    code: BookKey,
    text: u8,
    id: &str,
    label: Option<&str>,
    slots: &[(Place, Slot)],
) -> String {
    let name = canon::book(code).map_or_else(|| code.to_string(), |b| b.english.to_owned());
    let label = label.map(|label| format!(" ({label})")).unwrap_or_default();
    let id = format!("{code} {id}");
    let id = id.trim_end();
    let mut out = format!(
        "\\id {id}{label}\n\\usfm 3.1\n\\h {name}\n\\toc1 {name}{label}\n\\toc2 {name}\n\\toc3 {code}\n\\mt1 {name}{label}\n"
    );
    let mut chapter = 0;
    let mut paragraph = false;
    for (place, slot) in slots {
        let Some(events) = slot.in_text(text) else {
            continue;
        };
        let mut title = run(&events, |role| role == Role::Title);
        let body = run(&events, |role| role == Role::Body);
        if place.verse == 0 {
            if place.chapter <= 1 {
                line(&mut out, "ip", &body);
            } else if title.is_empty() {
                title = body;
            }
        }
        if place.chapter != chapter {
            chapter = place.chapter;
            out.push_str(&format!("\\c {chapter}\n"));
            paragraph = false;
        }
        if chapter == 0 {
            line(&mut out, "ip", &title);
            continue;
        }
        paragraph &= !line(&mut out, "d", &title);
        let letter = run(&events, |role| role == Role::Acrostic);
        paragraph &= !line(&mut out, "qa", &letter);
        if !paragraph {
            out.push_str("\\p\n");
            paragraph = true;
        }
        if place.verse > 0 {
            out.extend(verse_lines(place.verse, &events));
        }
        let colophon = run(&events, |role| role == Role::Colophon);
        paragraph &= !line(&mut out, "cls", &colophon);
    }
    out
}

pub(crate) fn verse(number: u16, slot: &Slot, text: u8) -> Option<String> {
    let lines = verse_lines(number, &slot.in_text(text)?);
    (!lines.is_empty()).then(|| lines.concat().trim_end().to_owned())
}

fn verse_lines(number: u16, events: &Events) -> Vec<String> {
    let is_part = |event: &Event| matches!(event, Event::Part(_));
    let mut lines = Vec::new();
    for events in events.chunk_by(|_, (_, next)| !is_part(next)) {
        let content = run(events, |role| role == Role::Body);
        let part = match events[0].1 {
            Event::Part(letter) => letter.to_string(),
            _ if content.is_empty() => continue,
            _ => String::new(),
        };
        lines.push(
            format!("\\v {number}{part} {content}")
                .trim_end()
                .to_owned()
                + "\n",
        );
    }
    lines
}

/// Writes a paragraph unless it is empty; whether it did.
fn line(out: &mut String, marker: &str, content: &str) -> bool {
    if !content.is_empty() {
        out.push_str(&format!("\\{marker} {content}\n"));
    }
    !content.is_empty()
}

/// The events in some roles as one line of words and text.
fn run(events: &Events, wanted: impl Fn(Role) -> bool) -> String {
    let mut out = String::new();
    let mut after_word = false;
    for (_, event) in events.iter().filter(|(role, _)| wanted(*role)) {
        match event {
            Event::Word(word) => {
                if after_word {
                    out.push(' ');
                }
                out.push_str(&word_usfm(word));
            }
            Event::Text(text) => out.push_str(&text.replace('\\', "")),
            Event::Part(_) => {}
        }
        after_word = matches!(event, Event::Word(_));
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `\w ἀρχῇ|strong="G976" x-morph="N1-DSF"\w*`.
fn word_usfm(word: &Word) -> String {
    let clean = |text: &str| text.replace(['\\', '|', '"'], "");
    let strong = (!word.strong.is_empty()).then(|| word.strong.join(","));
    let attrs: Vec<String> = [
        ("lemma", &word.lemma),
        ("strong", &strong),
        ("x-morph", &word.morph),
    ]
    .into_iter()
    .filter_map(|(key, value)| Some(format!("{key}=\"{}\"", clean(value.as_ref()?))))
    .collect();
    let bar = if attrs.is_empty() { "" } else { "|" };
    format!("\\w {}{bar}{}\\w*", clean(&word.surface), attrs.join(" "))
}
