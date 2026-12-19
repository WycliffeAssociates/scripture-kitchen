//! USFM to text through one of three presets, the same in Rust, the CLI and SQL.
//!
//! ```text
//! reader      Filter::verse_text   the words a reader reads: no notes, headings or intros
//! all         Filter::text         every word, notes and headings included
//! structure   Filter::structure    the \c \p \v skeleton, no words
//!
//! text("\\s1 Temptation\n\\p \\v 1 Then Jesus\\f + \\ft Or led\\f* was led", Preset::Reader.filter())
//!   → "Then Jesus was led"
//! Preset::Reader.with(Some(true), None)    → … "Then Jesus Or led was led"       notes back in
//! Preset::Reader.with(None, Some(true))    → "Temptation Then Jesus was led"     headings back in
//! Preset::All.with(Some(false), None)      → "Temptation Then Jesus was led"
//! ```
//!
//! Bibles default to reader; note and article bodies to all (reader keeps only
//! verse text, and a body has none).

use core::fmt;
use core::str::FromStr;

use usfm_onion::{Action, Filter, TextRule, mask};

use crate::notes;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preset {
    Reader,
    All,
    Structure,
}

pub(crate) const HEADINGS: &[&str] = &[
    "s", "s1", "s2", "s3", "s4", "ms", "ms1", "ms2", "ms3", "mr", "r", "sr", "sp", "d", "qa",
];

const NOTES: &[&str] = &["f", "fe"];

impl Preset {
    pub fn name(self) -> &'static str {
        match self {
            Preset::Reader => "reader",
            Preset::All => "all",
            Preset::Structure => "structure",
        }
    }

    pub fn filter(self) -> Filter {
        match self {
            Preset::Reader => Filter::verse_text(),
            Preset::All => Filter::text(),
            Preset::Structure => Filter::structure(),
        }
    }

    /// The preset with footnotes and headings turned on or off; `None` leaves
    /// the preset's own. On reader, headings on keeps every paragraph's words,
    /// in a verse or not.
    pub fn with(self, notes: Option<bool>, headings: Option<bool>) -> Filter {
        let mut filter = self.filter();
        let kept = if self == Preset::Structure {
            Action::Keep
        } else {
            Action::Unwrap
        };
        let mut set = |names: &[&str], action: Action| {
            filter
                .markers
                .extend(names.iter().map(|name| ((*name).to_owned(), action)));
        };
        match notes {
            Some(true) if self != Preset::All => set(NOTES, kept),
            Some(false) => set(NOTES, Action::Remove),
            _ => {}
        }
        match headings {
            Some(false) => set(HEADINGS, Action::Remove),
            Some(true) if self == Preset::Reader => filter.text = TextRule::All,
            _ => {}
        }
        filter
    }
}

impl FromStr for Preset {
    type Err = String;

    fn from_str(name: &str) -> Result<Preset, String> {
        match name {
            "reader" => Ok(Preset::Reader),
            "all" => Ok(Preset::All),
            "structure" => Ok(Preset::Structure),
            _ => Err(format!("{name}: a text preset is reader, all or structure")),
        }
    }
}

impl fmt::Display for Preset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// What `filter` keeps of `usfm`: words on one line, escapes undone; a
/// skeleton (no text kept) keeps its lines.
pub fn text(usfm: &str, filter: &Filter) -> String {
    let parsed = notes::parse(usfm);
    let kept =
        mask(usfm.as_bytes(), &parsed.tokens, &parsed.cst, filter).spaced_text(usfm.as_bytes());
    if filter.text == TextRule::None {
        return kept
            .lines()
            .map(str::trim_end)
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
    }
    collapse(&kept).text
}

/// Masked text as [`text`] gives it, with the way back: each masked byte's
/// offset in `text`, and each `text` byte's masked bytes.
pub(crate) struct Collapsed {
    pub(crate) text: String,
    pub(crate) to_text: Vec<u32>,
    pub(crate) from_text: Vec<(u32, u32)>,
}

/// Unescape USFM content without changing its line breaks.
pub(crate) fn unescape(raw: String) -> String {
    if !raw.contains('\\') {
        return raw;
    }
    let mut chars = raw.chars().peekable();
    let mut out = String::with_capacity(raw.len());
    while let Some(c) = chars.next() {
        if c == '\\'
            && let Some(next) = chars.next_if(|ch| matches!(ch, '\\' | '~' | '/' | '|'))
        {
            out.push(next);
        } else {
            out.push(c);
        }
    }
    out
}

/// Whitespace runs to one space, none at the ends; `\\ \~ \/ \|` undone.
pub(crate) fn collapse(raw: &str) -> Collapsed {
    let mut text = String::with_capacity(raw.len());
    let mut to_text = vec![0; raw.len() + 1];
    let mut from_text = Vec::with_capacity(raw.len());
    let mut pending = false;
    let mut chars = raw.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if c.is_whitespace() {
            to_text[at..at + c.len_utf8()].fill(text.len() as u32);
            pending = !text.is_empty();
            continue;
        }
        if pending {
            text.push(' ');
            from_text.push((at as u32, at as u32));
            pending = false;
        }
        let (shown, end) = match chars.peek() {
            Some(&(next_at, next)) if c == '\\' && matches!(next, '\\' | '~' | '/' | '|') => {
                chars.next();
                (next, next_at + next.len_utf8())
            }
            _ => (c, at + c.len_utf8()),
        };
        to_text[at..end].fill(text.len() as u32);
        for _ in 0..shown.len_utf8() {
            from_text.push((at as u32, end as u32));
        }
        text.push(shown);
    }
    to_text[raw.len()] = text.len() as u32;
    Collapsed {
        text,
        to_text,
        from_text,
    }
}
