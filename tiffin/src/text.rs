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
    notes::unescape(&kept.split_whitespace().collect::<Vec<_>>().join(" "))
}
