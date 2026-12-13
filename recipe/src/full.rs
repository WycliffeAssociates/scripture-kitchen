//! ```text
//! let full = nt.full()?;                          None on a slim pack
//! JHN 1:1 word 5:
//! full.text(i)  → Some("λόγος")    full.after(i)   → Some(",")
//! full.gloss(i) → Some("Word")     full.english(i) → Some("word")
//! full.get(i, Field::Ln)           → Some("33.100")
//! full.get(i, Field::Sdbh)         → None: a Hebrew column
//! full.verse_text(JHN 1:1)         → Some("Ἐν ἀρχῇ ἦν ὁ λόγος, καὶ ὁ λόγος ἦν πρὸς τὸν θεόν, καὶ θεὸς ἦν ὁ λόγος.")
//! ```

use crate::layout::*;
use crate::{Recipe, Testament, VerseId, u16_at, u32_at};

/// A MACULA TSV column a full pack keeps beside the slim ones, named as the TSV names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Field {
    Text,
    After,
    Normalized,
    Transliteration,
    Lemma,
    English,
    Gloss,
    Mandarin,
    Type,
    Domain,
    Ln,
    SenseNumber,
    Greek,
    GreekStrong,
    LexDomain,
    ContextualDomain,
    CoreDomain,
    Sdbh,
    Extends,
    Frame,
    SubjRef,
    Referent,
    ParticipantRef,
}

impl Field {
    pub const ALL: [Field; 23] = [
        Field::Text,
        Field::After,
        Field::Normalized,
        Field::Transliteration,
        Field::Lemma,
        Field::English,
        Field::Gloss,
        Field::Mandarin,
        Field::Type,
        Field::Domain,
        Field::Ln,
        Field::SenseNumber,
        Field::Greek,
        Field::GreekStrong,
        Field::LexDomain,
        Field::ContextualDomain,
        Field::CoreDomain,
        Field::Sdbh,
        Field::Extends,
        Field::Frame,
        Field::SubjRef,
        Field::Referent,
        Field::ParticipantRef,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Field::Text => "text",
            Field::After => "after",
            Field::Normalized => "normalized",
            Field::Transliteration => "transliteration",
            Field::Lemma => "lemma",
            Field::English => "english",
            Field::Gloss => "gloss",
            Field::Mandarin => "mandarin",
            Field::Type => "type",
            Field::Domain => "domain",
            Field::Ln => "ln",
            Field::SenseNumber => "sensenumber",
            Field::Greek => "greek",
            Field::GreekStrong => "greekstrong",
            Field::LexDomain => "lexdomain",
            Field::ContextualDomain => "contextualdomain",
            Field::CoreDomain => "coredomain",
            Field::Sdbh => "sdbh",
            Field::Extends => "extends",
            Field::Frame => "frame",
            Field::SubjRef => "subjref",
            Field::Referent => "referent",
            Field::ParticipantRef => "participantref",
        }
    }

    pub fn from_name(name: &str) -> Option<Field> {
        Field::ALL.into_iter().find(|f| f.name() == name)
    }
}

pub(crate) const NO_FIELD: u8 = u8::MAX;

/// The full columns of a pack, borrowed.
#[derive(Debug, Clone, Copy)]
pub struct Full<'a> {
    pub(crate) pack: Recipe<'a>,
}

pub(crate) fn cell(cells: &[u8], width: usize, token: usize) -> usize {
    match width {
        0 => 0,
        1 => usize::from(cells[token]),
        2 => usize::from(u16_at(cells, 2 * token)),
        _ => u32_at(cells, 4 * token),
    }
}

impl<'a> Full<'a> {
    /// The pack's column names, in pack order.
    pub fn fields(&self) -> impl Iterator<Item = &'a str> + 'a {
        let pack = self.pack;
        (0..pack.fields).map(move |f| pack.str_in(Section::Fields, f * FIELD_BYTES))
    }

    /// The token's value, `""` where MACULA leaves it empty; `None` past the last
    /// token or for a column this testament's TSV does not have. Hebrew's `type`
    /// is the morph's dimension of that name, so the slim columns hold it.
    pub fn get(&self, index: u32, field: Field) -> Option<&'a str> {
        let t = index as usize;
        if t >= self.pack.tokens {
            return None;
        }
        if field == Field::Type && self.pack.testament == Testament::Old {
            return self.dimension(t, "type");
        }
        let f = usize::from(self.pack.field_at[field as usize]);
        if f == usize::from(NO_FIELD) {
            return None;
        }
        let record = &self.pack.section(Section::Fields)[f * FIELD_BYTES..];
        let (first, width, at) = (
            u32_at(record, STR_BYTES),
            u32_at(record, STR_BYTES + 8),
            u32_at(record, STR_BYTES + 12),
        );
        let value = cell(&self.pack.section(Section::Cells)[at..], width, t);
        Some(
            self.pack
                .str_in(Section::Values, STR_BYTES * (first + value)),
        )
    }

    fn dimension(&self, t: usize, name: &str) -> Option<&'a str> {
        let d = self.pack.dimensions().position(|d| d == name)?;
        let morph = usize::from(u16_at(self.pack.section(Section::MorphColumn), 2 * t));
        let code =
            self.pack.section(Section::Morphs)[morph * morph_bytes(self.pack.dims) + STR_BYTES + d];
        Some(self.pack.code(TABLE_FIRST_DIM + d, usize::from(code)))
    }

    /// The word as written, NFC; an implied article is `""`.
    pub fn text(&self, index: u32) -> Option<&'a str> {
        self.get(index, Field::Text)
    }

    /// What follows the token: a space, punctuation, maqaf, sof pasuq, or `""`
    /// inside a Hebrew word.
    pub fn after(&self, index: u32) -> Option<&'a str> {
        self.get(index, Field::After)
    }

    /// MACULA's contextual gloss.
    pub fn gloss(&self, index: u32) -> Option<&'a str> {
        self.get(index, Field::Gloss)
    }

    pub fn english(&self, index: u32) -> Option<&'a str> {
        self.get(index, Field::English)
    }

    /// This token's lemma as MACULA spells it, NFC, which can differ from its
    /// lemma id's (`Μαριάμ` under `Μαρία`, unpointed `הלך` under `הָלַךְ`).
    pub fn lemma(&self, index: u32) -> Option<&'a str> {
        self.get(index, Field::Lemma)
    }

    /// The verse as text: each token's text and after, and a space between two
    /// MACULA words whose after ends in neither whitespace nor a maqaf. MACULA Greek
    /// writes `,` where the text has `, `, and 831 Hebrew words end in `""`.
    pub fn verse_text(&self, verse: VerseId) -> Option<String> {
        let mut out = String::new();
        let mut tokens = self.pack.verse(verse)?.peekable();
        while let Some(token) = tokens.next() {
            let (text, after) = (self.text(token.index)?, self.after(token.index)?);
            out.push_str(text);
            out.push_str(after);
            let spaced = after.ends_with(char::is_whitespace) || after.ends_with('־');
            if !spaced
                && tokens
                    .peek()
                    .is_some_and(|next| next.macula.word != token.macula.word)
            {
                out.push(' ');
            }
        }
        Some(out)
    }
}
