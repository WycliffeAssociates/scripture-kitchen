//! ```text
//! let nt = Recipe::open(&bytes)?;
//! nt.verse(VerseId::parse("LUK 3:36")?)
//!   → … Token { index: 32216, lemma: 1546, class: "noun", name: true, entity: Some(2195) } …
//! nt.lemma(1546)  → Lemma { strong: "3575", gloss: "Noah", lemma: "Νῶε", count: 8 }
//! nt.entity(2195) → Entity { ustrong: "H5146", name: "Noah", dstrongs: ["H5146", "G3575"] }
//! ```
//!
//! Layout, build and sources: README.md.

pub mod layout;
mod verse;

use core::fmt;

pub use layout::Testament;
use layout::*;
pub use verse::VerseId;

/// A pack, borrowed: opening checks every bound and code once, and nothing is
/// copied.
#[derive(Debug, Clone, Copy)]
pub struct Recipe<'a> {
    bytes: &'a [u8],
    sections: [(usize, usize); SECTION_COUNT],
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Token<'a> {
    pub index: u32,
    pub lemma: u16,
    pub morph: u16,
    pub class: &'a str,
    pub role: &'a str,
    pub content: bool,
    pub name: bool,
    pub entity: Option<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lemma<'a> {
    pub strong: &'a str,
    pub gloss: &'a str,
    pub lemma: &'a str,
    pub count: u32,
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
        if bytes[AT_FILE_BYTES + 4..HEADER_BYTES]
            .iter()
            .any(|b| *b != 0)
        {
            return Err(header("reserved bytes are not zero"));
        }
        let mut sections = [(0, 0); SECTION_COUNT];
        let mut cursor = BODY_START;
        for (at, section) in Section::ALL.iter().enumerate() {
            let offset = u32_at(bytes, HEADER_BYTES + 8 * at);
            let len = u32_at(bytes, HEADER_BYTES + 8 * at + 4);
            let start = align(cursor);
            if offset != start
                || offset + len > bytes.len()
                || bytes[cursor..start].iter().any(|b| *b != 0)
            {
                return Err(OpenError::Section {
                    section: section.name(),
                    problem: "does not follow the section before it",
                });
            }
            sections[at] = (offset, len);
            cursor = offset + len;
        }
        if cursor != bytes.len() {
            return Err(header("the sections do not end at the end of the file"));
        }
        let pack = Recipe {
            bytes,
            sections,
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
        };
        pack.validate()?;
        Ok(pack)
    }

    fn section(&self, section: Section) -> &'a [u8] {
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
            (Section::Licences, STR_BYTES * self.licences),
            (Section::Codes, STR_BYTES * codes),
            (Section::Lemmas, LEMMA_BYTES * self.lemmas),
            (Section::Morphs, morph_bytes(self.dims) * self.morphs),
            (Section::Verses, 4 * self.verses),
            (Section::Starts, 4 * (self.verses + 1)),
            (Section::LemmaColumn, 2 * self.tokens),
            (Section::MorphColumn, 2 * self.tokens),
            (Section::ClassRole, self.tokens),
            (Section::Flags, self.tokens),
            (Section::Names, NAME_BYTES * self.names),
            (Section::Entities, ENTITY_BYTES * self.entities),
        ];
        for (section, len) in lengths {
            if self.section(section).len() != len {
                return Err(bad(section, "a length its counts do not give"));
            }
        }
        let dstrongs = self.section(Section::Dstrongs);
        if !dstrongs.len().is_multiple_of(STR_BYTES) || self.lemmas == 0 {
            return Err(bad(Section::Dstrongs, "a partial string"));
        }

        let strings = self.section(Section::Strings);
        let str_ok = |b: &[u8], at: usize| {
            let (offset, len) = (u32_at(b, at), u32_at(b, at + 4));
            strings
                .get(offset..offset + len)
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

        let morphs = self.section(Section::Morphs);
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
            if first + count > dstrongs.len() / STR_BYTES {
                return Err(bad(Section::Entities, "dStrongs outside their section"));
            }
        }

        let ids = self.section(Section::Verses);
        if !(1..self.verses).all(|i| u32_at(ids, 4 * (i - 1)) < u32_at(ids, 4 * i)) {
            return Err(bad(Section::Verses, "verse ids not ascending"));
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
        let (class_role, flags) = (
            self.section(Section::ClassRole),
            self.section(Section::Flags),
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
            if flags[t] & !(FLAG_CONTENT | FLAG_NAME) != 0 {
                return Err(bad(Section::Flags, "a reserved bit set"));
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
    pub fn verse(&self, id: VerseId) -> Option<impl Iterator<Item = Token<'a>> + 'a> {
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
        let at = lo;
        let starts = self.section(Section::Starts);
        let pack = *self;
        Some((u32_at(starts, 4 * at)..u32_at(starts, 4 * at + 4)).map(move |t| pack.token_at(t)))
    }

    pub fn verse_of(&self, index: u32) -> Option<VerseId> {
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
        Some(VerseId(u32_at(self.section(Section::Verses), 4 * lo) as u32))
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
            entity: if flags & FLAG_NAME == 0 {
                None
            } else {
                self.entity_of(t)
            },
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
