//! ```text
//! let nt = Recipe::open(&bytes)?;
//! nt.verse(VerseId::parse("LUK 3:36")?)
//!   → … Token { index: 32216, lemma: 1546, class: "noun", name: true, entity: Some(2195),
//!               macula: MaculaId { word: 8, morpheme: 0, implied: false } } …
//! nt.find(LUK 3:36, MaculaId { word: 8, .. })  → Some(32216)
//! nt.lemma(1546)  → Lemma { strong: "3575", gloss: "Noah", lemma: "Νῶε", count: 8, group: 1546 }
//! nt.entity(2195) → Entity { ustrong: "H5146", name: "Noah", dstrongs: ["H5146", "G3575"] }
//! nt.lemma_id("Νῶε") → Some(1546)    nt.lemmas_like("νωε") → [1546]
//! nt.full()?.verse_text(JHN 1:1) → "Ἐν ἀρχῇ ἦν ὁ λόγος, καὶ ὁ λόγος ἦν πρὸς τὸν θεόν, …"
//! ```
//!
//! Layout, build and sources: README.md.

mod full;
pub mod layout;
mod lemmas;
mod published;
mod sha256;
mod tree;
mod verse;

use core::fmt;
use std::sync::{Arc, OnceLock};

use full::NO_FIELD;
pub use full::{Field, Full};
pub use layout::Testament;
use layout::*;
pub use mise::lemma::{Fold, fold_lemma};
pub use published::{CheckError, Gz, Published, PublishedFile, published};
pub use sha256::sha256;
pub use tree::{Arg, Node, Sentence, Tree, Word};
pub use verse::VerseId;

/// A pack, borrowed: opening checks every bound and code once, and nothing is
/// copied.
#[derive(Debug, Clone)]
pub struct Recipe<'a> {
    bytes: &'a [u8],
    sections: [(usize, usize); SECTION_COUNT + FULL_SECTION_COUNT],
    full: bool,
    fields: usize,
    groups: usize,
    nodes: usize,
    sentences: usize,
    node_fields: usize,
    edges: usize,
    field_at: [u8; Field::ALL.len()],
    tree_at: [(u8, u32); TreeColumn::ALL.len()],
    named: [u8; tree::NodeAttr::ALL.len()],
    testament: Testament,
    versification: &'a str,
    dims: usize,
    tokens: usize,
    verses: usize,
    lemmas: usize,
    morphs: usize,
    entities: usize,
    names: usize,
    licences: usize,
    incoming: OnceLock<Arc<tree::Incoming>>,
    lemma_keys: [OnceLock<Arc<lemmas::LemmaKeys>>; 3],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Meta<'a> {
    pub testament: Testament,
    pub schema: u16,
    pub versification: &'a str,
    pub licences: Vec<&'a str>,
    pub tokens: usize,
    pub verses: usize,
    pub lemmas: usize,
    pub morphs: usize,
    pub entities: usize,
}

/// A verse's tokens: an iterator, and `sentences()` on a pack with trees.
#[derive(Debug, Clone)]
pub struct Verse<'a> {
    pack: &'a Recipe<'a>,
    pub id: VerseId,
    pub tokens: core::ops::Range<u32>,
    next: u32,
}

impl<'a> Iterator for Verse<'a> {
    type Item = Token<'a>;

    fn next(&mut self) -> Option<Token<'a>> {
        (self.next < self.tokens.end).then(|| {
            self.next += 1;
            self.pack.token_at(self.next as usize - 1)
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Token<'a> {
    pub index: u32,
    pub lemma: u16,
    pub morph: u16,
    pub class: &'a str,
    pub role: &'a str,
    pub content: bool,
    pub name: bool,
    pub gentilic: bool,
    pub entity: Option<u16>,
    pub macula: MaculaId,
}

/// The token's MACULA `xml:id` within its verse, stable across recipe and
/// MACULA versions: `n40001001003` → word 3; `o010010050031ה` → word 3,
/// morpheme 1, implied (the article a prefixed preposition carries). Greek has
/// no morphemes: 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MaculaId {
    pub word: u16,
    pub morpheme: u8,
    pub implied: bool,
}

impl MaculaId {
    const fn from_code(code: u16) -> Self {
        Self {
            word: code >> MACULA_WORD_SHIFT,
            morpheme: ((code >> MACULA_MORPHEME_SHIFT) & MACULA_MORPHEME_MASK) as u8,
            implied: code & MACULA_IMPLIED != 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lemma<'a> {
    pub strong: &'a str,
    pub gloss: &'a str,
    pub lemma: &'a str,
    pub count: u32,
    /// The lowest id counted as the same word: Greek ids sharing this NFC
    /// lemma; a Hebrew id is its own group.
    pub group: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Morph<'a> {
    pub tag: &'a str,
    /// Each dimension the token has, as (column, value).
    pub dims: Vec<(&'a str, &'a str)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entity<'a> {
    pub ustrong: &'a str,
    pub name: &'a str,
    pub dstrongs: Vec<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenError {
    Magic,
    Schema {
        found: u16,
        supported: u16,
    },
    Length {
        stated: usize,
        actual: usize,
    },
    Section {
        section: &'static str,
        problem: &'static str,
    },
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OpenError::Magic => f.write_str("not a recipe pack: the magic is not RECIPE"),
            OpenError::Schema { found, supported } => write!(
                f,
                "recipe pack schema {found}; this reader reads schema {supported}"
            ),
            OpenError::Length { stated, actual } => {
                write!(f, "recipe pack of {actual} bytes; it should be {stated}")
            }
            OpenError::Section { section, problem } => {
                write!(f, "recipe pack {section}: {problem}")
            }
        }
    }
}

impl std::error::Error for OpenError {}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32_at(b: &[u8], at: usize) -> usize {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as usize
}

impl<'a> Recipe<'a> {
    pub fn open(bytes: &'a [u8]) -> Result<Recipe<'a>, OpenError> {
        if bytes.len() < BODY_START {
            return Err(OpenError::Length {
                stated: BODY_START,
                actual: bytes.len(),
            });
        }
        if bytes[..8] != MAGIC {
            return Err(OpenError::Magic);
        }
        let schema = u16_at(bytes, AT_SCHEMA);
        if schema != SCHEMA {
            return Err(OpenError::Schema {
                found: schema,
                supported: SCHEMA,
            });
        }
        let stated = u32_at(bytes, AT_FILE_BYTES);
        if stated != bytes.len() {
            return Err(OpenError::Length {
                stated,
                actual: bytes.len(),
            });
        }
        let header = |problem| OpenError::Section {
            section: "header",
            problem,
        };
        let testament = match bytes[AT_TESTAMENT] {
            0 => Testament::Old,
            1 => Testament::New,
            _ => return Err(header("an unknown testament")),
        };
        let tag = &bytes[AT_VERSIFICATION..AT_VERSIFICATION + 4];
        let end = tag.iter().position(|b| *b == 0).unwrap_or(4);
        let versification = core::str::from_utf8(&tag[..end])
            .ok()
            .filter(|v| !v.is_empty() && tag[end..].iter().all(|b| *b == 0))
            .ok_or(header("a bad versification tag"))?;
        if bytes[AT_FULL_SECTIONS + 4..HEADER_BYTES]
            .iter()
            .any(|b| *b != 0)
        {
            return Err(header("reserved bytes are not zero"));
        }
        let full = match u32_at(bytes, AT_FULL_SECTIONS) {
            0 => false,
            FULL_SECTION_COUNT => true,
            _ => {
                return Err(header(
                    "a full pack of another layout; rebuild it with this recipe-gen",
                ));
            }
        };
        let (count, body) = if full {
            (SECTION_COUNT + FULL_SECTION_COUNT, FULL_BODY_START)
        } else {
            (SECTION_COUNT, BODY_START)
        };
        if bytes.len() < body {
            return Err(OpenError::Length {
                stated: body,
                actual: bytes.len(),
            });
        }
        let mut sections = [(0, 0); SECTION_COUNT + FULL_SECTION_COUNT];
        let mut cursor = body;
        let all = Section::ALL.iter().chain(&Section::FULL).take(count);
        for (at, section) in all.enumerate() {
            let offset = u32_at(bytes, HEADER_BYTES + 8 * at);
            let len = u32_at(bytes, HEADER_BYTES + 8 * at + 4);
            let start = align(cursor);
            let end = offset.checked_add(len).filter(|end| *end <= bytes.len());
            if offset != start || end.is_none() || bytes[cursor..start].iter().any(|b| *b != 0) {
                return Err(OpenError::Section {
                    section: section.name(),
                    problem: "does not follow the section before it",
                });
            }
            sections[at] = (offset, len);
            cursor = end.unwrap_or(offset);
        }
        if cursor != bytes.len() {
            return Err(header("the sections do not end at the end of the file"));
        }
        let mut pack = Recipe {
            bytes,
            sections,
            full,
            fields: 0,
            groups: 0,
            nodes: 0,
            sentences: 0,
            node_fields: 0,
            edges: 0,
            field_at: [NO_FIELD; Field::ALL.len()],
            tree_at: [(0, 0); TreeColumn::ALL.len()],
            named: [u8::MAX; tree::NodeAttr::ALL.len()],
            testament,
            versification,
            dims: usize::from(bytes[AT_DIMS]),
            tokens: u32_at(bytes, AT_TOKENS),
            verses: u32_at(bytes, AT_VERSES),
            lemmas: u32_at(bytes, AT_LEMMAS),
            morphs: u32_at(bytes, AT_MORPHS),
            entities: u32_at(bytes, AT_ENTITIES),
            names: u32_at(bytes, AT_NAMES),
            licences: u32_at(bytes, AT_LICENCES),
            incoming: OnceLock::new(),
            lemma_keys: Default::default(),
        };
        pack.validate()?;
        if full {
            pack.validate_full()?;
        }
        Ok(pack)
    }

    pub(crate) fn section(&self, section: Section) -> &'a [u8] {
        let (offset, len) = self.sections[section as usize];
        &self.bytes[offset..offset + len]
    }

    fn validate(&self) -> Result<(), OpenError> {
        let bad = |section: Section, problem| OpenError::Section {
            section: section.name(),
            problem,
        };
        let tables = 1 + TABLE_FIRST_DIM + self.dims;
        let table = self.section(Section::Tables);
        if table.len() != 4 * tables {
            return Err(bad(Section::Tables, "the wrong length for its dimensions"));
        }
        let starts: Vec<usize> = (0..tables).map(|t| u32_at(table, 4 * t)).collect();
        if starts[0] != 0 || !starts.is_sorted() {
            return Err(bad(Section::Tables, "starts out of order"));
        }
        let codes = starts[tables - 1];
        if starts[TABLE_CLASS + 1] - starts[TABLE_CLASS] > 16
            || starts[TABLE_ROLE + 1] - starts[TABLE_ROLE] > 16
            || starts[TABLE_DIMS + 1] - starts[TABLE_DIMS] != self.dims
        {
            return Err(bad(Section::Tables, "a code table of the wrong size"));
        }
        let lengths = [
            (Section::Licences, STR_BYTES, self.licences),
            (Section::Codes, STR_BYTES, codes),
            (Section::Lemmas, LEMMA_BYTES, self.lemmas),
            (Section::Morphs, morph_bytes(self.dims), self.morphs),
            (Section::Verses, 4, self.verses),
            (Section::Starts, 4, self.verses.saturating_add(1)),
            (Section::LemmaColumn, 2, self.tokens),
            (Section::MorphColumn, 2, self.tokens),
            (Section::ClassRole, 1, self.tokens),
            (Section::Flags, 1, self.tokens),
            (Section::MaculaColumn, 2, self.tokens),
            (Section::Names, NAME_BYTES, self.names),
            (Section::Entities, ENTITY_BYTES, self.entities),
        ];
        for (section, stride, count) in lengths {
            if stride.checked_mul(count) != Some(self.section(section).len()) {
                return Err(bad(section, "a length its counts do not give"));
            }
        }
        if self.lemmas == 0 {
            return Err(bad(Section::Lemmas, "no NULL lemma"));
        }
        let lemmas = self.section(Section::Lemmas);
        let group_of = |id: usize| usize::from(u16_at(lemmas, id * LEMMA_BYTES + 28));
        for id in 0..self.lemmas {
            let group = group_of(id);
            if group > id
                || group_of(group) != group
                || (id != 0 && group == 0)
                || u16_at(lemmas, id * LEMMA_BYTES + 30) != 0
            {
                return Err(bad(Section::Lemmas, "a group that is not a lemma's own"));
            }
        }
        let dstrongs = self.section(Section::Dstrongs);
        if !dstrongs.len().is_multiple_of(STR_BYTES) {
            return Err(bad(Section::Dstrongs, "a partial string"));
        }

        let strings = self.section(Section::Strings);
        let str_ok = |b: &[u8], at: usize| {
            let (offset, len) = (u32_at(b, at), u32_at(b, at + 4));
            offset
                .checked_add(len)
                .and_then(|end| strings.get(offset..end))
                .is_some_and(|s| core::str::from_utf8(s).is_ok())
        };
        let all_ok = |section: Section, stride: usize, fields: &[usize]| {
            let b = self.section(section);
            (0..b.len() / stride).all(|i| fields.iter().all(|f| str_ok(b, i * stride + f)))
        };
        for (section, stride, fields) in [
            (Section::Licences, STR_BYTES, &[0][..]),
            (Section::Codes, STR_BYTES, &[0]),
            (Section::Lemmas, LEMMA_BYTES, &[0, 8, 16]),
            (Section::Morphs, morph_bytes(self.dims), &[0]),
            (Section::Entities, ENTITY_BYTES, &[0, 8]),
            (Section::Dstrongs, STR_BYTES, &[0]),
        ] {
            if !all_ok(section, stride, fields) {
                return Err(bad(section, "a string outside the strings section"));
            }
        }

        let sorted = [TABLE_CLASS, TABLE_ROLE]
            .into_iter()
            .chain((0..self.dims).map(|d| TABLE_FIRST_DIM + d));
        for t in sorted {
            let ascending = (1..self.table_len(t)).all(|c| self.code(t, c - 1) < self.code(t, c));
            if !ascending {
                return Err(bad(Section::Codes, "a code table not strictly ascending"));
            }
        }

        let morphs = self.section(Section::Morphs);
        let stride = morph_bytes(self.dims);
        if (0..self.morphs).any(|m| {
            morphs[m * stride + STR_BYTES + self.dims..(m + 1) * stride]
                .iter()
                .any(|b| *b != 0)
        }) {
            return Err(bad(Section::Morphs, "padding that is not zero"));
        }
        for m in 0..self.morphs {
            for d in 0..self.dims {
                let code = usize::from(morphs[m * morph_bytes(self.dims) + STR_BYTES + d]);
                let t = TABLE_FIRST_DIM + d;
                if code >= starts[t + 1] - starts[t] {
                    return Err(bad(Section::Morphs, "a dimension code outside its table"));
                }
            }
        }
        let entities = self.section(Section::Entities);
        for e in 0..self.entities {
            let first = u32_at(entities, e * ENTITY_BYTES + 16);
            let count = u32_at(entities, e * ENTITY_BYTES + 20);
            if first
                .checked_add(count)
                .is_none_or(|end| end > dstrongs.len() / STR_BYTES)
            {
                return Err(bad(Section::Entities, "dStrongs outside their section"));
            }
        }

        let ids = self.section(Section::Verses);
        if !(1..self.verses).all(|i| u32_at(ids, 4 * (i - 1)) < u32_at(ids, 4 * i)) {
            return Err(bad(Section::Verses, "verse ids not ascending"));
        }
        if !(0..self.verses).all(|i| VerseId::from_u32(u32_at(ids, 4 * i) as u32).is_some()) {
            return Err(bad(Section::Verses, "a verse id outside the book table"));
        }
        let firsts = self.section(Section::Starts);
        if u32_at(firsts, 0) != 0
            || u32_at(firsts, 4 * self.verses) != self.tokens
            || !(1..=self.verses).all(|i| u32_at(firsts, 4 * (i - 1)) <= u32_at(firsts, 4 * i))
        {
            return Err(bad(Section::Starts, "token starts out of order"));
        }

        let (lemma, morph) = (
            self.section(Section::LemmaColumn),
            self.section(Section::MorphColumn),
        );
        let (class_role, flags, macula) = (
            self.section(Section::ClassRole),
            self.section(Section::Flags),
            self.section(Section::MaculaColumn),
        );
        let classes = starts[TABLE_CLASS + 1] - starts[TABLE_CLASS];
        let roles = starts[TABLE_ROLE + 1] - starts[TABLE_ROLE];
        for t in 0..self.tokens {
            let l = usize::from(u16_at(lemma, 2 * t));
            if l == 0 || l >= self.lemmas || usize::from(u16_at(morph, 2 * t)) >= self.morphs {
                return Err(bad(
                    Section::LemmaColumn,
                    "a lemma or morph id outside its table",
                ));
            }
            if usize::from(class_role[t] & 0xF) >= classes
                || usize::from(class_role[t] >> 4) >= roles
            {
                return Err(bad(Section::ClassRole, "a code outside its table"));
            }
            if flags[t] & !(FLAG_CONTENT | FLAG_NAME | FLAG_GENTILIC) != 0 {
                return Err(bad(Section::Flags, "a reserved bit set"));
            }
            let id = MaculaId::from_code(u16_at(macula, 2 * t));
            let morphemes_ok = match self.testament {
                Testament::New => id.morpheme == 0 && !id.implied,
                Testament::Old => id.morpheme != 0,
            };
            if id.word == 0 || !morphemes_ok {
                return Err(bad(
                    Section::MaculaColumn,
                    "an id with no word or the wrong morpheme",
                ));
            }
        }

        let names = self.section(Section::Names);
        let mut last = None;
        for n in 0..self.names {
            let token = u32_at(names, n * NAME_BYTES);
            let entity = usize::from(u16_at(names, n * NAME_BYTES + 4));
            if last.is_some_and(|last| token <= last)
                || token >= self.tokens
                || flags[token] & FLAG_NAME == 0
                || entity >= self.entities
                || u16_at(names, n * NAME_BYTES + 6) != 0
            {
                return Err(bad(Section::Names, "a row out of order or out of range"));
            }
            last = Some(token);
        }
        Ok(())
    }

    fn str_ok(&self, b: &[u8], at: usize) -> bool {
        let strings = self.section(Section::Strings);
        let (offset, len) = (u32_at(b, at), u32_at(b, at + 4));
        offset
            .checked_add(len)
            .and_then(|end| strings.get(offset..end))
            .is_some_and(|s| core::str::from_utf8(s).is_ok())
    }

    /// The column set's field and group counts, every record and value checked.
    fn validate_columns(&self, set: ColumnSet, rows: usize) -> Result<(usize, usize), OpenError> {
        let bad = |section: Section, problem| OpenError::Section {
            section: section.name(),
            problem,
        };
        let (fields, groups, tuples, cells, ends) = (
            self.section(set.fields),
            self.section(set.groups),
            self.section(set.tuples),
            self.section(set.cells),
            self.section(set.values),
        );
        if !fields.len().is_multiple_of(FIELD_BYTES)
            || !groups.len().is_multiple_of(GROUP_BYTES)
            || !ends.len().is_multiple_of(4)
        {
            return Err(bad(set.fields, "a partial record"));
        }
        let (nfields, ngroups) = (fields.len() / FIELD_BYTES, groups.len() / GROUP_BYTES);
        if nfields >= usize::from(NO_FIELD) {
            return Err(bad(set.fields, "over 254 columns"));
        }
        let fits = |width: usize, count: usize| {
            width <= 4 && count >= 1 && (width == 4 || count <= 1 << (8 * width))
        };
        let (mut at_tuples, mut at_cells) = (0, 0);
        for g in 0..ngroups {
            let group = self.group(set, g);
            let bad_group = Err(bad(set.groups, "a group out of order or out of range"));
            let tuples_end = group
                .tuples
                .checked_mul(group.stride)
                .and_then(|n| n.checked_add(group.tuples_at))
                .filter(|end| *end <= tuples.len());
            if group.columns == 0
                || !fits(group.width, group.tuples)
                || (group.columns == 1) != (group.stride == 0)
                || group.tuples_at != align(at_tuples)
                || tuples_end.is_none()
            {
                return bad_group;
            }
            if tuples[at_tuples..group.tuples_at].iter().any(|b| *b != 0) {
                return Err(bad(set.tuples, "padding that is not zero"));
            }
            at_tuples = tuples_end.unwrap_or(0);
            let (bitmap, rank) = if group.sparse {
                (8 * rows.div_ceil(64), 4 * (rows.div_ceil(RANK_BLOCK) + 1))
            } else {
                (0, 0)
            };
            let ids_end = group
                .present
                .checked_mul(group.width)
                .and_then(|n| n.checked_add(group.ids_at))
                .filter(|end| *end <= cells.len());
            if group.bitmap_at != align(at_cells)
                || group.rank_at != group.bitmap_at + bitmap
                || group.ids_at != group.rank_at + rank
                || group.present > rows
                || (!group.sparse && group.present != rows)
                || ids_end.is_none()
            {
                return bad_group;
            }
            if cells[at_cells..group.bitmap_at].iter().any(|b| *b != 0) {
                return Err(bad(set.cells, "padding that is not zero"));
            }
            at_cells = ids_end.unwrap_or(0);
            if group.sparse {
                let word = |w: usize| full::word(cells, group.bitmap_at, w);
                let words = rows.div_ceil(64);
                let tail = rows % 64;
                if tail != 0 && word(words - 1) >> tail != 0 {
                    return Err(bad(set.cells, "a bitmap bit past the last token"));
                }
                let mut before = 0;
                for block in 0..=rows.div_ceil(RANK_BLOCK) {
                    if u32_at(cells, group.rank_at + 4 * block) != before {
                        return Err(bad(set.cells, "a rank its bitmap does not give"));
                    }
                    let blocks =
                        block * RANK_BLOCK / 64..((block + 1) * RANK_BLOCK / 64).min(words);
                    before += blocks.map(|w| word(w).count_ones() as usize).sum::<usize>();
                }
                if before != group.present {
                    return Err(bad(set.cells, "a rank its bitmap does not give"));
                }
            }
            let floor = usize::from(group.sparse);
            if (0..group.present).any(|i| {
                let id = full::uint(cells, group.ids_at + i * group.width, group.width);
                id < floor || id >= group.tuples
            }) {
                return Err(bad(set.cells, "an id outside its group"));
            }
        }
        if at_tuples != tuples.len() || at_cells != cells.len() {
            return Err(bad(set.groups, "groups that do not cover their sections"));
        }

        let strings = self.section(Section::Strings);
        let mut next_value = 0;
        let mut members = vec![(0, 0); ngroups];
        for f in 0..nfields {
            if !self.str_ok(fields, f * FIELD_BYTES) {
                return Err(bad(set.fields, "a string outside the strings section"));
            }
            let field = self.field(set, f);
            let in_range = field.group < ngroups
                && field.first == next_value
                && field.count >= 1
                && field
                    .first
                    .checked_add(field.count)
                    .is_some_and(|n| n <= ends.len() / 4);
            if !in_range {
                return Err(bad(set.fields, "a column out of order or out of range"));
            }
            next_value = field.first + field.count;
            let group = self.group(set, field.group);
            let (count, offset) = &mut members[field.group];
            let placed = if group.stride == 0 {
                field.width == 0 && field.offset == 0 && group.tuples == field.count
            } else {
                field.offset == *offset && fits(field.width, field.count)
            };
            if !placed {
                return Err(bad(set.fields, "a column out of place in its group"));
            }
            *count += 1;
            *offset += field.width;
            let mut last: Option<&[u8]> = None;
            for v in 0..field.count {
                let (from, to) = (
                    if v == 0 {
                        0
                    } else {
                        u32_at(ends, 4 * (field.first + v - 1))
                    },
                    u32_at(ends, 4 * (field.first + v)),
                );
                let value = field
                    .region
                    .checked_add(to)
                    .filter(|_| from <= to)
                    .and_then(|end| strings.get(field.region + from..end))
                    .filter(|b| core::str::from_utf8(b).is_ok());
                let ordered = match (last, value) {
                    (None, Some(b)) => b.is_empty(),
                    (Some(prev), Some(b)) => prev < b,
                    _ => false,
                };
                if !ordered {
                    return Err(bad(
                        set.values,
                        "a column's values not \"\" then strictly ascending",
                    ));
                }
                last = value;
            }
            if group.stride != 0 {
                let member = |id: usize| {
                    full::uint(
                        tuples,
                        group.tuples_at + id * group.stride + field.offset,
                        field.width,
                    )
                };
                if member(0) != 0 || (0..group.tuples).any(|id| member(id) >= field.count) {
                    return Err(bad(set.tuples, "a member outside its values"));
                }
            }
            let name = self.str_in(set.fields, f * FIELD_BYTES);
            if (0..f).any(|g| self.str_in(set.fields, g * FIELD_BYTES) == name) {
                return Err(bad(set.fields, "a column named twice"));
            }
        }
        let covered = (0..ngroups).all(|g| {
            let group = self.group(set, g);
            members[g] == (group.columns, group.stride)
        });
        if next_value != ends.len() / 4 || !covered {
            return Err(bad(set.fields, "columns that do not cover their groups"));
        }
        Ok((nfields, ngroups))
    }

    fn validate_full(&mut self) -> Result<(), OpenError> {
        (self.fields, self.groups) = self.validate_columns(TOKEN_COLUMNS, self.tokens)?;
        for f in 0..self.fields {
            if let Some(known) = Field::from_name(self.str_in(Section::Fields, f * FIELD_BYTES)) {
                self.field_at[known as usize] = f as u8;
            }
        }
        self.validate_tree()?;
        (self.node_fields, _) = self.validate_columns(NODE_COLUMNS, self.nodes)?;
        self.name_node_attrs();
        self.validate_edges()
    }

    /// The full columns; `None` on a slim pack.
    pub fn full(&self) -> Option<Full<'a>> {
        self.full.then(|| Full {
            pack: Recipe {
                incoming: OnceLock::new(),
                lemma_keys: Default::default(),
                ..*self
            },
        })
    }

    pub fn has_full(&self) -> bool {
        self.full
    }

    fn str_in(&self, section: Section, at: usize) -> &'a str {
        let b = self.section(section);
        let (offset, len) = (u32_at(b, at), u32_at(b, at + 4));
        let strings = self.section(Section::Strings);
        core::str::from_utf8(&strings[offset..offset + len]).expect("checked on open")
    }

    fn code(&self, table: usize, index: usize) -> &'a str {
        let start = u32_at(self.section(Section::Tables), 4 * table);
        self.str_in(Section::Codes, STR_BYTES * (start + index))
    }

    fn table_len(&self, table: usize) -> usize {
        let t = self.section(Section::Tables);
        u32_at(t, 4 * table + 4) - u32_at(t, 4 * table)
    }

    pub fn meta(&self) -> Meta<'a> {
        Meta {
            testament: self.testament,
            schema: SCHEMA,
            versification: self.versification,
            licences: (0..self.licences)
                .map(|i| self.str_in(Section::Licences, STR_BYTES * i))
                .collect(),
            tokens: self.tokens,
            verses: self.verses,
            lemmas: self.lemmas,
            morphs: self.morphs,
            entities: self.entities,
        }
    }

    pub fn verse_ids(&self) -> impl Iterator<Item = VerseId> + 'a {
        let ids = self.section(Section::Verses);
        (0..self.verses).map(move |i| VerseId(u32_at(ids, 4 * i) as u32))
    }

    /// The verse's tokens in text order; `None` if the pack has no such verse.
    pub fn verse(&self, id: VerseId) -> Option<Verse<'_>> {
        let ids = self.section(Section::Verses);
        let want = id.0 as usize;
        let (mut lo, mut hi) = (0, self.verses);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if u32_at(ids, 4 * mid) < want {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        if lo == self.verses || u32_at(ids, 4 * lo) != want {
            return None;
        }
        let starts = self.section(Section::Starts);
        let tokens = u32_at(starts, 4 * lo) as u32..u32_at(starts, 4 * lo + 4) as u32;
        Some(Verse {
            pack: self,
            id,
            next: tokens.start,
            tokens,
        })
    }

    /// The morph's value for a dimension, `None` when it has none or no such dimension.
    pub fn morph_dim(&self, morph: u16, dimension: &str) -> Option<&'a str> {
        let d = self.dimensions().position(|d| d == dimension)?;
        let at = usize::from(morph) * morph_bytes(self.dims) + STR_BYTES + d;
        let code = *self.section(Section::Morphs).get(at)?;
        Some(self.code(TABLE_FIRST_DIM + d, usize::from(code))).filter(|v| !v.is_empty())
    }

    /// The token MACULA names `id` in `verse`, as a link's source is checked.
    pub fn find(&self, verse: VerseId, id: MaculaId) -> Option<u32> {
        self.verse(verse)?
            .find(|token| token.macula == id)
            .map(|token| token.index)
    }

    pub fn verse_of(&self, index: u32) -> Option<VerseId> {
        let row = self.verse_row(index)?;
        Some(VerseId(
            u32_at(self.section(Section::Verses), 4 * row) as u32
        ))
    }

    /// The token indices with this lemma id, ascending: a scan of the lemma column.
    pub fn tokens_of_lemma(&self, id: u16) -> impl Iterator<Item = u32> + 'a {
        let column = self.section(Section::LemmaColumn);
        let tokens = self.tokens;
        let want = id.to_le_bytes();
        column[..2 * tokens]
            .chunks_exact(2)
            .enumerate()
            .filter(move |(_, c)| *c == want)
            .map(|(t, _)| t as u32)
    }

    pub(crate) fn verse_row(&self, index: u32) -> Option<usize> {
        let index = index as usize;
        if index >= self.tokens {
            return None;
        }
        let starts = self.section(Section::Starts);
        let (mut lo, mut hi) = (0, self.verses);
        while lo + 1 < hi {
            let mid = (lo + hi) / 2;
            if u32_at(starts, 4 * mid) <= index {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        Some(lo)
    }

    pub fn token(&self, index: u32) -> Option<Token<'a>> {
        ((index as usize) < self.tokens).then(|| self.token_at(index as usize))
    }

    fn token_at(&self, t: usize) -> Token<'a> {
        let class_role = self.section(Section::ClassRole)[t];
        let flags = self.section(Section::Flags)[t];
        Token {
            index: t as u32,
            lemma: u16_at(self.section(Section::LemmaColumn), 2 * t),
            morph: u16_at(self.section(Section::MorphColumn), 2 * t),
            class: self.code(TABLE_CLASS, usize::from(class_role & 0xF)),
            role: self.code(TABLE_ROLE, usize::from(class_role >> 4)),
            content: flags & FLAG_CONTENT != 0,
            name: flags & FLAG_NAME != 0,
            gentilic: flags & FLAG_GENTILIC != 0,
            entity: if flags & FLAG_NAME == 0 {
                None
            } else {
                self.entity_of(t)
            },
            macula: MaculaId::from_code(u16_at(self.section(Section::MaculaColumn), 2 * t)),
        }
    }

    fn entity_of(&self, t: usize) -> Option<u16> {
        let names = self.section(Section::Names);
        let (mut lo, mut hi) = (0, self.names);
        while lo < hi {
            let mid = (lo + hi) / 2;
            match u32_at(names, mid * NAME_BYTES).cmp(&t) {
                core::cmp::Ordering::Less => lo = mid + 1,
                core::cmp::Ordering::Greater => hi = mid,
                core::cmp::Ordering::Equal => return Some(u16_at(names, mid * NAME_BYTES + 4)),
            }
        }
        None
    }

    /// Lemma 0 is the NULL an aligner links to; it never occurs.
    pub fn lemma(&self, id: u16) -> Option<Lemma<'a>> {
        let at = usize::from(id) * LEMMA_BYTES;
        (usize::from(id) < self.lemmas).then(|| Lemma {
            strong: self.str_in(Section::Lemmas, at),
            gloss: self.str_in(Section::Lemmas, at + 8),
            lemma: self.str_in(Section::Lemmas, at + 16),
            count: u32_at(self.section(Section::Lemmas), at + 24) as u32,
            group: u16_at(self.section(Section::Lemmas), at + 28),
        })
    }

    pub fn morph(&self, id: u16) -> Option<Morph<'a>> {
        let stride = morph_bytes(self.dims);
        let at = usize::from(id) * stride;
        (usize::from(id) < self.morphs).then(|| {
            let codes = &self.section(Section::Morphs)[at + STR_BYTES..at + STR_BYTES + self.dims];
            Morph {
                tag: self.str_in(Section::Morphs, at),
                dims: codes
                    .iter()
                    .enumerate()
                    .map(|(d, code)| {
                        (
                            self.code(TABLE_DIMS, d),
                            self.code(TABLE_FIRST_DIM + d, usize::from(*code)),
                        )
                    })
                    .filter(|(_, value)| !value.is_empty())
                    .collect(),
            }
        })
    }

    pub fn dimensions(&self) -> impl Iterator<Item = &'a str> + '_ {
        (0..self.table_len(TABLE_DIMS)).map(|d| self.code(TABLE_DIMS, d))
    }

    pub fn entity(&self, id: u16) -> Option<Entity<'a>> {
        let at = usize::from(id) * ENTITY_BYTES;
        (usize::from(id) < self.entities).then(|| {
            let entities = self.section(Section::Entities);
            let first = u32_at(entities, at + 16);
            let count = u32_at(entities, at + 20);
            Entity {
                ustrong: self.str_in(Section::Entities, at),
                name: self.str_in(Section::Entities, at + 8),
                dstrongs: (first..first + count)
                    .map(|d| self.str_in(Section::Dstrongs, STR_BYTES * d))
                    .collect(),
            }
        })
    }

    /// The verses lemma `id` occurs in, ascending; a scan of the lemma column.
    pub fn occurrences_of_lemma(&self, id: u16) -> Vec<VerseId> {
        let lemma = self.section(Section::LemmaColumn);
        let tokens = (0..self.tokens).filter(|t| u16_at(lemma, 2 * t) == id);
        self.verses_of(tokens)
    }

    /// The verses any lemma of group `group` occurs in, ascending; a scan.
    pub fn occurrences_of_group(&self, group: u16) -> Vec<VerseId> {
        let column = self.section(Section::LemmaColumn);
        let lemmas = self.section(Section::Lemmas);
        let tokens = (0..self.tokens).filter(|t| {
            let id = usize::from(u16_at(column, 2 * t));
            u16_at(lemmas, id * LEMMA_BYTES + 28) == group
        });
        self.verses_of(tokens)
    }

    /// The verses entity `id` is named in, ascending; a scan of the names.
    pub fn occurrences_of_entity(&self, id: u16) -> Vec<VerseId> {
        let names = self.section(Section::Names);
        let tokens = (0..self.names)
            .filter(|n| u16_at(names, n * NAME_BYTES + 4) == id)
            .map(|n| u32_at(names, n * NAME_BYTES));
        self.verses_of(tokens)
    }

    fn verses_of(&self, tokens: impl Iterator<Item = usize>) -> Vec<VerseId> {
        let mut out: Vec<VerseId> = tokens.filter_map(|t| self.verse_of(t as u32)).collect();
        out.dedup();
        out
    }
}
