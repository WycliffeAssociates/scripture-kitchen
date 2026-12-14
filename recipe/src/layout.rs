//! ```text
//! 0     header         64 B: magic, schema, testament, dims, versification, counts
//! 64    section table  16 × (offset u32, length u32)
//! 192   sections       in `Section` order, each at a multiple of 4, zero-padded between
//!
//! a full pack: header word 48 = 12, the table grows by `Section::FULL`
//! 64    section table  28 × (offset u32, length u32)
//! 288   sections       the slim sixteen, then the token columns, the tree, the node
//!                      columns and the edges
//! ```

pub const MAGIC: [u8; 8] = *b"RECIPE\0\0";
pub const SCHEMA: u16 = 3;
pub const HEADER_BYTES: usize = 64;
pub const SECTION_COUNT: usize = Section::ALL.len();
pub const BODY_START: usize = HEADER_BYTES + 8 * SECTION_COUNT;
pub const FULL_SECTION_COUNT: usize = Section::FULL.len();
pub const FULL_BODY_START: usize = HEADER_BYTES + 8 * (SECTION_COUNT + FULL_SECTION_COUNT);

pub const AT_SCHEMA: usize = 8;
pub const AT_TESTAMENT: usize = 10;
pub const AT_DIMS: usize = 11;
pub const AT_VERSIFICATION: usize = 12;
pub const AT_TOKENS: usize = 16;
pub const AT_VERSES: usize = 20;
pub const AT_LEMMAS: usize = 24;
pub const AT_MORPHS: usize = 28;
pub const AT_ENTITIES: usize = 32;
pub const AT_NAMES: usize = 36;
pub const AT_LICENCES: usize = 40;
pub const AT_FILE_BYTES: usize = 44;
/// 0 in a slim pack; `FULL_SECTION_COUNT` in a full one.
pub const AT_FULL_SECTIONS: usize = 48;

/// A string as `(offset u32, length u32)` into the strings section.
pub const STR_BYTES: usize = 8;
/// Strong's, gloss, lemma, the occurrence count, then the group u16 and a zero u16.
pub const LEMMA_BYTES: usize = 3 * STR_BYTES + 8;
/// uStrong, name, then the first dStrong and how many.
pub const ENTITY_BYTES: usize = 2 * STR_BYTES + 8;
/// Token index u32, entity u16, pad u16.
pub const NAME_BYTES: usize = 8;
/// Column name, group, byte offset in the group's tuple, first value, value count,
/// width in the tuple (0–4), strings offset of the column's values.
pub const FIELD_BYTES: usize = STR_BYTES + 24;
/// Columns, tuples, tuple stride, tuples offset, id width (0–4), sparse (0 or 1),
/// present tokens, ids offset, bitmap offset, rank offset.
pub const GROUP_BYTES: usize = 40;
/// A sparse group's rank section holds the present tokens before every block of
/// this many tokens, then the total.
pub const RANK_BLOCK: usize = 512;

/// The tree section starts with nodes u32, sentences u32, then (width u32, offset u32)
/// per `TreeColumn`, offsets from the section's start.
pub const TREE_HEAD_BYTES: usize = 8 + 8 * TreeColumn::ALL.len();
pub const NODE_COMPOUND: usize = 1;
pub const NODE_DISCONTINUOUS: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeColumn {
    /// Sentences + 1: each sentence's first token, then the token count.
    SentenceToken,
    /// Sentences + 1: each sentence's first node, then the node count.
    SentenceNode,
    /// Per node: the node less its parent; 0 for a sentence's root.
    Parent,
    /// Per node: one past its last descendant, less the node.
    End,
    /// Per node: its first token in text order.
    First,
    /// Per node: its last token less its first.
    Last,
    /// Per node: where its words start in `Leaves`.
    LeafStart,
    /// Per node: how many words it holds, at any depth.
    LeafCount,
    /// Per node: `NODE_COMPOUND` (a `<c>`), `NODE_DISCONTINUOUS`.
    Flags,
    /// Per token: its word group, plus 1; 0 when it sits right under the sentence.
    NodeOf,
    /// Per token: the tokens in tree order, each sentence's within its own range.
    Leaves,
}

impl TreeColumn {
    pub const ALL: [TreeColumn; 11] = [
        TreeColumn::SentenceToken,
        TreeColumn::SentenceNode,
        TreeColumn::Parent,
        TreeColumn::End,
        TreeColumn::First,
        TreeColumn::Last,
        TreeColumn::LeafStart,
        TreeColumn::LeafCount,
        TreeColumn::Flags,
        TreeColumn::NodeOf,
        TreeColumn::Leaves,
    ];
}

/// The edges section: edges u32, kinds u32, (width u32, offset u32) for from, kind
/// and to + 1 (0 when the id names no token), then the kinds as `Str`s.
pub const EDGE_HEAD_BYTES: usize = 8 + 8 * 3;

/// The tag, then one code per dimension, padded to 4.
pub const fn morph_bytes(dims: usize) -> usize {
    STR_BYTES + align(dims)
}

pub const fn align(n: usize) -> usize {
    n.div_ceil(4) * 4
}

pub const FLAG_CONTENT: u8 = 1;
pub const FLAG_NAME: u8 = 2;
pub const FLAG_GENTILIC: u8 = 4;

/// The MACULA column: `word << 4 | morpheme << 1 | implied`.
pub const MACULA_WORD_SHIFT: u16 = 4;
pub const MACULA_MORPHEME_SHIFT: u16 = 1;
pub const MACULA_MORPHEME_MASK: u16 = 0b111;
pub const MACULA_IMPLIED: u16 = 1;

/// Code tables, in the tables section's order: class, role, dimension names,
/// then each dimension's values.
pub const TABLE_CLASS: usize = 0;
pub const TABLE_ROLE: usize = 1;
pub const TABLE_DIMS: usize = 2;
pub const TABLE_FIRST_DIM: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Strings,
    Licences,
    Tables,
    Codes,
    Lemmas,
    Morphs,
    Verses,
    Starts,
    LemmaColumn,
    MorphColumn,
    ClassRole,
    Flags,
    MaculaColumn,
    Names,
    Entities,
    Dstrongs,
    Fields,
    Groups,
    Tuples,
    Cells,
    Values,
    Tree,
    NodeFields,
    NodeGroups,
    NodeTuples,
    NodeCells,
    NodeValues,
    Edges,
}

impl Section {
    pub const ALL: [Section; 16] = [
        Section::Strings,
        Section::Licences,
        Section::Tables,
        Section::Codes,
        Section::Lemmas,
        Section::Morphs,
        Section::Verses,
        Section::Starts,
        Section::LemmaColumn,
        Section::MorphColumn,
        Section::ClassRole,
        Section::Flags,
        Section::MaculaColumn,
        Section::Names,
        Section::Entities,
        Section::Dstrongs,
    ];

    pub const FULL: [Section; 12] = [
        Section::Fields,
        Section::Groups,
        Section::Tuples,
        Section::Cells,
        Section::Values,
        Section::Tree,
        Section::NodeFields,
        Section::NodeGroups,
        Section::NodeTuples,
        Section::NodeCells,
        Section::NodeValues,
        Section::Edges,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Section::Strings => "strings",
            Section::Licences => "licences",
            Section::Tables => "tables",
            Section::Codes => "codes",
            Section::Lemmas => "lemmas",
            Section::Morphs => "morphs",
            Section::Verses => "verses",
            Section::Starts => "starts",
            Section::LemmaColumn => "lemma column",
            Section::MorphColumn => "morph column",
            Section::ClassRole => "class/role column",
            Section::Flags => "flags column",
            Section::MaculaColumn => "MACULA column",
            Section::Names => "names",
            Section::Entities => "entities",
            Section::Dstrongs => "dstrongs",
            Section::Fields => "fields",
            Section::Groups => "groups",
            Section::Tuples => "tuples",
            Section::Cells => "cells",
            Section::Values => "values",
            Section::Tree => "tree",
            Section::NodeFields => "node fields",
            Section::NodeGroups => "node groups",
            Section::NodeTuples => "node tuples",
            Section::NodeCells => "node cells",
            Section::NodeValues => "node values",
            Section::Edges => "edges",
        }
    }
}

/// The five sections one table of string columns uses: token columns or node columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColumnSet {
    pub fields: Section,
    pub groups: Section,
    pub tuples: Section,
    pub cells: Section,
    pub values: Section,
}

pub const TOKEN_COLUMNS: ColumnSet = ColumnSet {
    fields: Section::Fields,
    groups: Section::Groups,
    tuples: Section::Tuples,
    cells: Section::Cells,
    values: Section::Values,
};

pub const NODE_COLUMNS: ColumnSet = ColumnSet {
    fields: Section::NodeFields,
    groups: Section::NodeGroups,
    tuples: Section::NodeTuples,
    cells: Section::NodeCells,
    values: Section::NodeValues,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Testament {
    Old = 0,
    New = 1,
}
