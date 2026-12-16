//! One slot's OSIS as words, text and breaks.
//!
//! ```text
//! <w lemma="strong:G0976" morph="packard:N1-DSF">ἀρχῇ</w>,   Word { ἀρχῇ, G976, N1-DSF }, Text(",")
//! <seg type="x-variant" subType="x-2">…</seg>                 the same, in text 2 only
//! <milestone type="x-p" marker="(46.a)"/>                     Part('a')
//! ```

use crate::osis::{Piece, pieces};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Word {
    pub surface: String,
    pub lemma: Option<String>,
    pub strong: Vec<String>,
    pub morph: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Event {
    Word(Word),
    Text(String),
    /// A joined verse's next part: `a` of `46a`.
    Part(char),
}

/// Where in its slot an event is printed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    Body,
    /// A psalm's title.
    Title,
    /// An acrostic's letter.
    Acrostic,
    /// An epistle's subscription.
    Colophon,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    /// The text it belongs to; `None` is both.
    variant: Option<u8>,
    role: Role,
    event: Event,
}

#[derive(Debug, Default)]
pub(crate) struct Slot {
    entries: Vec<Entry>,
}

impl Slot {
    pub fn parse(fragment: &str) -> Slot {
        let mut slot = Slot::default();
        let mut variant = None;
        let mut segs: Vec<bool> = Vec::new();
        let mut divs: Vec<bool> = Vec::new();
        let mut notes = 0usize;
        let mut title: Option<(usize, Role, bool)> = None;
        let mut word: Option<Word> = None;
        for piece in pieces(fragment) {
            let role = match title {
                Some((_, role, _)) => role,
                None if divs.contains(&true) => Role::Colophon,
                None => Role::Body,
            };
            let kind = piece.attr("type");
            let event = match &piece {
                Piece::Open {
                    name, empty: true, ..
                } => match name.as_str() {
                    "milestone" if kind == Some("x-p") => {
                        piece.attr("marker").and_then(part_letter).map(Event::Part)
                    }
                    "lb" => Some(Event::Text(" ".to_owned())),
                    _ => None,
                },
                Piece::Open { name, .. } => {
                    match name.as_str() {
                        "note" => notes += 1,
                        "seg" => {
                            segs.push(kind == Some("x-variant"));
                            if kind == Some("x-variant") {
                                let second = piece.attr("subType") == Some("x-2");
                                variant = Some(if second { 2 } else { 1 });
                            }
                        }
                        "div" => divs.push(kind == Some("colophon")),
                        "title" => {
                            let role = match kind {
                                Some("acrostic") => Role::Acrostic,
                                _ => Role::Title,
                            };
                            let scripture = piece.attr("canonical") == Some("true");
                            title = Some((slot.entries.len(), role, scripture));
                        }
                        "w" if notes == 0 => word = Some(Word::from(&piece)),
                        _ => {}
                    }
                    None
                }
                Piece::Close { name } => match name.as_str() {
                    "note" => {
                        notes = notes.saturating_sub(1);
                        None
                    }
                    "seg" => {
                        if segs.pop() == Some(true) {
                            variant = None;
                        }
                        None
                    }
                    "div" => {
                        divs.pop();
                        None
                    }
                    "title" => {
                        // "CHAPTER 1." is the printer's; a title with tagged words is the text's.
                        if let Some((from, _, false)) = title.take()
                            && !slot.entries[from..]
                                .iter()
                                .any(|e| matches!(e.event, Event::Word(_)))
                        {
                            slot.entries.truncate(from);
                        }
                        None
                    }
                    "w" => word.take().and_then(Word::closed).map(Event::Word),
                    _ => None,
                },
                Piece::Text(_) if notes > 0 => None,
                Piece::Text(text) => match word.as_mut() {
                    Some(word) => {
                        word.surface.push_str(text);
                        None
                    }
                    None => Some(Event::Text(text.clone())),
                },
            };
            if let Some(event) = event {
                slot.entries.push(Entry {
                    variant,
                    role,
                    event,
                });
            }
        }
        slot
    }

    pub fn is_empty(&self) -> bool {
        self.entries
            .iter()
            .all(|e| matches!(&e.event, Event::Text(text) if text.trim().is_empty()))
    }

    pub fn has_variant(&self, text: u8) -> bool {
        self.entries.iter().any(|e| e.variant == Some(text))
    }

    /// The slot's events in `text`. A slot with variant segments is only in the texts it has a
    /// segment for.
    pub fn in_text(&self, text: u8) -> Option<Vec<(Role, &Event)>> {
        if self.entries.iter().any(|e| e.variant.is_some()) && !self.has_variant(text) {
            return None;
        }
        Some(
            self.entries
                .iter()
                .filter(|e| e.variant.is_none_or(|v| v == text))
                .map(|e| (e.role, &e.event))
                .collect(),
        )
    }
}

impl Word {
    fn from(piece: &Piece) -> Word {
        let mut word = Word::default();
        let mut lemma = Vec::new();
        for part in piece.attr("lemma").unwrap_or("").split_whitespace() {
            match part.strip_prefix("strong:") {
                Some(number) => word.strong.push(unpad(number)),
                None => lemma.push(value(part)),
            }
        }
        word.lemma = (!lemma.is_empty()).then(|| lemma.join(" "));
        word.morph = piece
            .attr("morph")
            .map(|m| {
                m.split_whitespace()
                    .map(value)
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .filter(|m| !m.is_empty());
        word
    }

    fn closed(mut self) -> Option<Word> {
        self.surface = self
            .surface
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        (!self.surface.is_empty()).then_some(self)
    }
}

/// `packard:N1-DSF` → `N1-DSF`.
fn value(part: &str) -> &str {
    part.split_once(':').map_or(part, |(_, value)| value)
}

/// `G0976` → `G976`.
fn unpad(number: &str) -> String {
    let digits = number.trim_start_matches(|c: char| !c.is_ascii_digit());
    let prefix = &number[..number.len() - digits.len()];
    let trimmed = digits.trim_start_matches('0');
    let zero = trimmed.is_empty() && !digits.is_empty();
    format!("{prefix}{}", if zero { "0" } else { trimmed })
}

/// `(46.a)` → `a`.
fn part_letter(marker: &str) -> Option<char> {
    let (_, letter) = marker.trim_matches(['(', ')']).rsplit_once('.')?;
    let mut chars = letter.chars();
    let first = chars.next().filter(char::is_ascii_lowercase)?;
    chars.next().is_none().then_some(first)
}
