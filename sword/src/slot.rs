//! One slot's OSIS as text, each piece with the markup around it.
//!
//! ```text
//! <w lemma="strong:H03068">the <divineName>Lord</divineName></w>,
//!   ->  "the " in [w]   "Lord" in [w, nd]   ","
//! <q who="Jesus">Go<note>Or, <rdg>Come</rdg></note></q>
//!   ->  "Go" in [wj]   "Or, " in [wj] note f, part ft   "Come" in [wj] note f, part fqa
//! <seg type="x-variant" subType="x-2">…</seg>      the same, in text 2 only
//! <milestone type="x-p" marker="(46.a)"/>           Part('a')
//! <milestone type="x-p" marker="¶"/>                Break
//! ```

use std::sync::Arc;

use crate::osis::{Piece, pieces};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Word {
    pub lemma: Option<String>,
    pub strong: Vec<String>,
    pub morph: Option<String>,
}

/// One opening of a USFM character marker; `id` tells two in a row apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Mark {
    pub id: u32,
    pub kind: Kind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Kind {
    Word(Arc<Word>),
    /// `add`, `wj`, `nd`.
    Span(&'static str),
}

/// The note a piece of text is in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Note {
    pub id: u32,
    /// `f` or `x`.
    pub marker: &'static str,
    pub caller: String,
    pub part: &'static str,
    pub marks: Vec<Mark>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Leaf {
    Text(String),
    /// A joined verse's next part: `a` of `46a`.
    Part(char),
    /// A paragraph begins.
    Break,
}

/// Where in its slot a piece is printed.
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
pub(crate) struct Entry {
    /// The text it belongs to; `None` is both.
    variant: Option<u8>,
    pub role: Role,
    pub marks: Vec<Mark>,
    pub note: Option<Note>,
    pub leaf: Leaf,
}

impl Entry {
    /// Whether a reader would see it.
    pub fn is_content(&self) -> bool {
        matches!(&self.leaf, Leaf::Text(text) if !text.trim().is_empty())
    }
}

/// What an open element does to the text inside it.
#[derive(Debug, Clone)]
enum Effect {
    Nothing,
    Mark(Mark),
    Note {
        id: u32,
        marker: &'static str,
        caller: String,
    },
    /// A note's part, in a footnote and in a cross-reference.
    Part {
        f: &'static str,
        x: &'static str,
    },
    Variant(u8),
    Role(Role),
    Title {
        from: usize,
        role: Role,
        canonical: bool,
    },
}

#[derive(Debug, Clone)]
struct Open {
    name: String,
    /// The `sID` of a milestone that opens a span.
    sid: Option<String>,
    effect: Effect,
}

/// Reads slots in order. A quotation a slot leaves open goes on in the next.
#[derive(Debug, Default)]
pub(crate) struct Reader {
    open: Vec<Open>,
    ids: u32,
}

impl Reader {
    /// Ends every quotation, for a new book.
    pub fn reset(&mut self) {
        self.open.clear();
    }

    pub fn slot(&mut self, fragment: &str) -> Slot {
        let mut slot = Slot::default();
        for piece in pieces(fragment) {
            match &piece {
                Piece::Text(text) => self.leaf(&mut slot, Leaf::Text(text.clone())),
                Piece::Open {
                    name, empty: true, ..
                } => self.point(&mut slot, name, &piece),
                Piece::Open { name, .. } => {
                    let effect = self.effect(&slot, name, &piece);
                    self.open.push(Open {
                        name: name.clone(),
                        sid: None,
                        effect,
                    });
                    self.quote_mark(&mut slot, name, &piece);
                }
                Piece::Close { name } => {
                    let at = self
                        .open
                        .iter()
                        .rposition(|open| open.sid.is_none() && open.name == *name);
                    if let Some(Effect::Title {
                        from,
                        canonical: false,
                        ..
                    }) = at.map(|at| self.open.remove(at).effect)
                    {
                        slot.drop_untagged(from);
                    }
                }
            }
        }
        self.open.retain(|open| open.name == "q");
        slot
    }

    /// A tag with no content of its own.
    fn point(&mut self, slot: &mut Slot, name: &str, piece: &Piece) {
        match name {
            "lb" => self.leaf(slot, Leaf::Text(" ".to_owned())),
            "milestone" if piece.attr("type") == Some("x-p") => {
                let marker = piece.attr("marker").unwrap_or("");
                match part_letter(marker) {
                    Some(letter) => self.leaf(slot, Leaf::Part(letter)),
                    None if matches!(marker, "" | "¶") => self.leaf(slot, Leaf::Break),
                    None => {}
                }
            }
            "q" if piece.attr("sID").is_some() => {
                let effect = self.effect(slot, name, piece);
                self.open.push(Open {
                    name: name.to_owned(),
                    sid: piece.attr("sID").map(str::to_owned),
                    effect,
                });
                self.quote_mark(slot, name, piece);
            }
            "q" if piece.attr("eID").is_some() => {
                self.quote_mark(slot, name, piece);
                let eid = piece.attr("eID");
                self.open.retain(|open| open.sid.as_deref() != eid);
            }
            _ => {}
        }
    }

    /// The quotation mark a `q` tag prints where it stands; `marker=""` prints none.
    fn quote_mark(&self, slot: &mut Slot, name: &str, piece: &Piece) {
        if let Some(marker) = piece
            .attr("marker")
            .filter(|m| name == "q" && !m.is_empty())
        {
            self.leaf(slot, Leaf::Text(marker.to_owned()));
        }
    }

    fn effect(&mut self, slot: &Slot, name: &str, piece: &Piece) -> Effect {
        self.ids += 1;
        let id = self.ids;
        let span = |marker| {
            Effect::Mark(Mark {
                id,
                kind: Kind::Span(marker),
            })
        };
        let kind = piece.attr("type");
        match (name, kind) {
            ("w", _) => Effect::Mark(Mark {
                id,
                kind: Kind::Word(Arc::new(Word::from(piece))),
            }),
            ("transChange", Some("added" | "amplified")) => span("add"),
            ("divineName", _) => span("nd"),
            ("q", _) if piece.attr("who") == Some("Jesus") => span("wj"),
            ("note", _) => Effect::Note {
                id,
                marker: if kind == Some("crossReference") {
                    "x"
                } else {
                    "f"
                },
                caller: piece
                    .attr("n")
                    .filter(|n| is_caller(n))
                    .unwrap_or("+")
                    .to_owned(),
            },
            ("catchWord", _) => Effect::Part { f: "fq", x: "xq" },
            ("rdg", _) => Effect::Part { f: "fqa", x: "xt" },
            ("reference", Some("annotateRef")) => Effect::Part { f: "fr", x: "xo" },
            ("seg", Some("x-variant")) => {
                let second = piece.attr("subType") == Some("x-2");
                Effect::Variant(if second { 2 } else { 1 })
            }
            ("div", Some("colophon")) => Effect::Role(Role::Colophon),
            ("title", _) => Effect::Title {
                from: slot.entries.len(),
                role: match kind {
                    Some("acrostic") => Role::Acrostic,
                    _ => Role::Title,
                },
                canonical: piece.attr("canonical") == Some("true"),
            },
            _ => Effect::Nothing,
        }
    }

    fn leaf(&self, slot: &mut Slot, leaf: Leaf) {
        let mut entry = Entry {
            variant: None,
            role: Role::Body,
            marks: Vec::new(),
            note: None,
            leaf,
        };
        for open in &self.open {
            match &open.effect {
                Effect::Nothing => {}
                Effect::Mark(mark) => match &mut entry.note {
                    Some(note) => note.marks.push(mark.clone()),
                    None => entry.marks.push(mark.clone()),
                },
                Effect::Note { id, marker, caller } => {
                    entry.note = Some(Note {
                        id: *id,
                        marker,
                        caller: caller.clone(),
                        part: if *marker == "x" { "xt" } else { "ft" },
                        marks: Vec::new(),
                    });
                }
                Effect::Part { f, x } => {
                    if let Some(note) = &mut entry.note {
                        note.part = if note.marker == "x" { x } else { f };
                    }
                }
                Effect::Variant(text) => entry.variant = Some(*text),
                Effect::Role(role) | Effect::Title { role, .. } => entry.role = *role,
            }
        }
        slot.entries.push(entry);
    }
}

#[derive(Debug, Default)]
pub(crate) struct Slot {
    entries: Vec<Entry>,
}

impl Slot {
    pub fn is_empty(&self) -> bool {
        !self
            .entries
            .iter()
            .any(|e| e.is_content() || matches!(e.leaf, Leaf::Part(_)))
    }

    pub fn has_variant(&self, text: u8) -> bool {
        self.entries.iter().any(|e| e.variant == Some(text))
    }

    /// The slot's pieces in `text`. A slot with variant segments is only in the texts it has a
    /// segment for.
    pub fn in_text(&self, text: u8) -> Option<Vec<&Entry>> {
        if self.entries.iter().any(|e| e.variant.is_some()) && !self.has_variant(text) {
            return None;
        }
        Some(
            self.entries
                .iter()
                .filter(|e| e.variant.is_none_or(|v| v == text))
                .collect(),
        )
    }

    /// "CHAPTER 1." is the printer's; a title with tagged words is the text's.
    fn drop_untagged(&mut self, from: usize) {
        let tagged = self.entries[from..]
            .iter()
            .any(|e| e.marks.iter().any(|m| matches!(m.kind, Kind::Word(_))));
        if !tagged {
            self.entries.truncate(from);
        }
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
}

/// What USFM and onion's lint take as a note caller.
fn is_caller(n: &str) -> bool {
    (1..=3).contains(&n.len()) && !n.contains(|c: char| c.is_whitespace() || c == '\\' || c == '|')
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
