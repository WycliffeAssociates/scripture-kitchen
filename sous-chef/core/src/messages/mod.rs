//! Why a finding fired, as data: the Rust twin of galley's `sous-messages.ts`,
//! `sous-groups.ts` and `sous-identity.ts`, the same ids, parameters, queries
//! and identities, value for value. Guide: `messages.md`.
//!
//! ```text
//! describe(&finding, published.pattern(digest.pattern()), &MessageContext {
//!     site_text: Some("Moses, Moses"), book_count: 66, ..MessageContext::default()
//! })?
//!   → Message { id: "convention.doubled.separated",
//!               params: { word: "Moses", text: "Moses, Moses", count: 1, total: 895, … },
//!               queries: [Literal { purpose: This, needle: "Moses, Moses", … }] }
//! message.to_json()
//!   → {"id":"convention.doubled.separated","params":{"word":"Moses",…},"queries":[…]}
//! render(&message, &Catalog::parse(EN)?, Tags::Strip)
//!   → ("“Moses” is written twice with only punctuation between here (“Moses, Moses”).",
//!      "The project does this nowhere else; “Moses” appears 895 times.")
//! ```
//!
//! `to_json` writes exactly what `JSON.stringify` writes for the TypeScript's
//! message, key order included; `galley/tests/messages_goldens.rs` holds the
//! two equal over real publications.

mod describe;
mod groups;
mod identity;
mod json;
mod render;
mod tables;
mod unicode;

pub use describe::{
    BookName, MarkBefore, MessageContext, MessageError, PatternBooks, books_by_pattern, describe,
    describe_project, mark_before,
};
pub use groups::{Classified, GROUPS, SCOPES, classify, classify_diagnostic, group_message_id};
pub use identity::{
    IDENTITY_VERSION, IdentityError, SiteContext, diagnostic_identity_of,
    diagnostic_subject_identity, hygiene_subject_identity, identity_of, ordinal_of,
    pattern_identity, project_identity, site_identity_of,
};
pub use render::{
    Catalog, CatalogError, Node, NumberStyle, Tags, english_plural, format_number, parse_icu,
    render,
};
pub use unicode::{bracket_pair, code_point_of, kind_of, name_of};

/// One parameter value: the TypeScript's `string | number | boolean`.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Str(String),
    Num(f64),
    Bool(bool),
}

impl Value {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(text) => Some(text),
            _ => None,
        }
    }

    pub fn as_num(&self) -> Option<f64> {
        match self {
            Self::Num(number) => Some(*number),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(flag) => Some(*flag),
            _ => None,
        }
    }
}

impl From<&str> for Value {
    fn from(text: &str) -> Self {
        Self::Str(text.to_owned())
    }
}

impl From<String> for Value {
    fn from(text: String) -> Self {
        Self::Str(text)
    }
}

impl From<bool> for Value {
    fn from(flag: bool) -> Self {
        Self::Bool(flag)
    }
}

impl From<u32> for Value {
    fn from(number: u32) -> Self {
        Self::Num(f64::from(number))
    }
}

impl From<usize> for Value {
    fn from(number: usize) -> Self {
        Self::Num(number as f64)
    }
}

impl From<f64> for Value {
    fn from(number: f64) -> Self {
        Self::Num(number)
    }
}

/// Parameters in the order the TypeScript object holds its keys: setting a
/// name already present replaces its value where it stands.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Params(Vec<(&'static str, Value)>);

impl Params {
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.0
            .iter()
            .find_map(|(key, value)| (*key == name).then_some(value))
    }

    pub fn iter(&self) -> impl Iterator<Item = (&'static str, &Value)> {
        self.0.iter().map(|(key, value)| (*key, value))
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn set(&mut self, name: &'static str, value: impl Into<Value>) {
        let value = value.into();
        match self.0.iter_mut().find(|(key, _)| *key == name) {
            Some(slot) => slot.1 = value,
            None => self.0.push((name, value)),
        }
    }
}

/// Which occurrences a query finds: the finding's own form, what the reader
/// might write instead, or the usual comparison the details name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    This,
    Alternative,
    Others,
}

impl Purpose {
    pub const fn name(self) -> &'static str {
        match self {
            Self::This => "this",
            Self::Alternative => "alternative",
            Self::Others => "others",
        }
    }
}

/// One piece of a regex query's shape: exact text, or any character of a
/// class (`letter`, `space`, `digit`, `punctuation`, `capital`, `lowercase`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryPart {
    Text(String),
    Class(&'static str),
}

/// A search a consumer may run to show every occurrence behind a message: a
/// literal for galley's `findAll`, or a JavaScript `u`-flag regex source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Query {
    Literal {
        purpose: Purpose,
        needle: String,
        case_sensitive: bool,
        whole_word: bool,
    },
    Regex {
        purpose: Purpose,
        source: String,
        shape: Vec<QueryPart>,
    },
}

/// One message id, its parameters, and its queries.
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub id: &'static str,
    pub params: Params,
    pub queries: Vec<Query>,
}

impl Message {
    /// `JSON.stringify` of the TypeScript's message for the same finding.
    pub fn to_json(&self) -> String {
        let mut out = String::new();
        json::message(&mut out, self);
        out
    }
}

/// A string as `JSON.stringify` writes it.
pub fn json_string(text: &str) -> String {
    let mut out = String::new();
    json::string(&mut out, text);
    out
}

/// A number as `JSON.stringify` writes it.
pub fn json_number(value: f64) -> String {
    let mut out = String::new();
    json::number(&mut out, value);
    out
}
