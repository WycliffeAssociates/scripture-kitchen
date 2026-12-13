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
    pub const ALL: [Field; 22] = [
        Field::Text,
        Field::After,
        Field::Normalized,
        Field::Transliteration,
        Field::Lemma,
        Field::English,
        Field::Gloss,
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

pub(crate) fn uint(b: &[u8], at: usize, width: usize) -> usize {
    match width {
        0 => 0,
        1 => usize::from(b[at]),
        2 => usize::from(u16_at(b, at)),
        3 => usize::from(u16_at(b, at)) | usize::from(b[at + 2]) << 16,
        _ => u32_at(b, at),
    }
}

pub(crate) fn word(b: &[u8], at: usize, w: usize) -> u64 {
    let at = at + 8 * w;
    u64::from_le_bytes(b[at..at + 8].try_into().expect("eight bytes"))
}

pub(crate) struct GroupRecord {
    pub columns: usize,
    pub tuples: usize,
    pub stride: usize,
    pub tuples_at: usize,
    pub width: usize,
    pub sparse: bool,
    pub present: usize,
    pub ids_at: usize,
    pub bitmap_at: usize,
    pub rank_at: usize,
}

pub(crate) struct FieldRecord {
    pub group: usize,
    pub offset: usize,
    pub first: usize,
    pub count: usize,
    pub width: usize,
    pub region: usize,
}

impl<'a> Recipe<'a> {
    pub(crate) fn group(&self, g: usize) -> GroupRecord {
        let r = &self.section(Section::Groups)[g * GROUP_BYTES..];
        let at = |i: usize| u32_at(r, 4 * i);
        GroupRecord {
            columns: at(0),
            tuples: at(1),
            stride: at(2),
            tuples_at: at(3),
            width: at(4),
            sparse: at(5) != 0,
            present: at(6),
            ids_at: at(7),
            bitmap_at: at(8),
            rank_at: at(9),
        }
    }

    pub(crate) fn field(&self, f: usize) -> FieldRecord {
        let r = &self.section(Section::Fields)[f * FIELD_BYTES + STR_BYTES..];
        let at = |i: usize| u32_at(r, 4 * i);
        FieldRecord {
            group: at(0),
            offset: at(1),
            first: at(2),
            count: at(3),
            width: at(4),
            region: at(5),
        }
    }

    /// The group's tuple id for token `t`: 0, the all-empty tuple, where a sparse
    /// group's bitmap has no bit; otherwise the id at the token's rank.
    fn tuple_of(&self, group: &GroupRecord, t: usize) -> usize {
        let cells = self.section(Section::Cells);
        let at = if group.sparse {
            let (w, bit) = (t / 64, 1u64 << (t % 64));
            let here = word(cells, group.bitmap_at, w);
            if here & bit == 0 {
                return 0;
            }
            let block = t / RANK_BLOCK;
            let before = (block * RANK_BLOCK / 64..w)
                .map(|k| word(cells, group.bitmap_at, k).count_ones() as usize)
                .sum::<usize>();
            u32_at(cells, group.rank_at + 4 * block)
                + before
                + (here & (bit - 1)).count_ones() as usize
        } else {
            t
        };
        uint(cells, group.ids_at + at * group.width, group.width)
    }

    fn value(&self, field: &FieldRecord, v: usize) -> &'a str {
        let ends = self.section(Section::Values);
        let from = if v == 0 {
            0
        } else {
            u32_at(ends, 4 * (field.first + v - 1))
        };
        let to = u32_at(ends, 4 * (field.first + v));
        let strings = self.section(Section::Strings);
        core::str::from_utf8(&strings[field.region + from..field.region + to])
            .expect("checked on open")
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
        let record = self.pack.field(f);
        let group = self.pack.group(record.group);
        let id = self.pack.tuple_of(&group, t);
        let v = if group.stride == 0 {
            id
        } else {
            let tuples = self.pack.section(Section::Tuples);
            uint(
                tuples,
                group.tuples_at + id * group.stride + record.offset,
                record.width,
            )
        };
        Some(self.pack.value(&record, v))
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
