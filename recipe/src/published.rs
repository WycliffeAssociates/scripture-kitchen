//! ```text
//! published().tag     → "original-recipe-v1"       published().schema → 3
//! published().file("nt.full.recipe")?.url()
//!   → "https://github.com/WycliffeAssociates/scripture-kitchen/releases/download/original-recipe-v1/nt.full.recipe"
//! file.check(&downloaded) → Ok(()) | Err(CheckError::Size { .. } | CheckError::Sha256 { .. })
//! ```
//!
//! `data/published.toml`, compiled in: the data release this reader's packs
//! come from, so a consumer downloads and checks without hard-coding.

use core::fmt;
use std::sync::OnceLock;

use crate::sha256;

const MANIFEST: &str = include_str!("../data/published.toml");
const RELEASES: &str = "https://github.com/WycliffeAssociates/scripture-kitchen/releases/download";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Published {
    pub tag: &'static str,
    pub schema: u16,
    pub files: Vec<PublishedFile>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PublishedFile {
    pub tag: &'static str,
    pub name: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckError {
    Size {
        expected: u64,
        actual: u64,
    },
    Sha256 {
        expected: &'static str,
        actual: String,
    },
}

impl fmt::Display for CheckError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CheckError::Size { expected, actual } => {
                write!(f, "{actual} bytes; the release says {expected}")
            }
            CheckError::Sha256 { expected, actual } => {
                write!(f, "sha256 {actual}; the release says {expected}")
            }
        }
    }
}

impl std::error::Error for CheckError {}

pub fn published() -> &'static Published {
    static PUBLISHED: OnceLock<Published> = OnceLock::new();
    PUBLISHED.get_or_init(|| parse(MANIFEST))
}

impl Published {
    pub fn file(&self, name: &str) -> Option<&PublishedFile> {
        self.files.iter().find(|file| file.name == name)
    }

    /// `SHA256SUMS` as the release carries it: `sha256  name` a line.
    pub fn sha256sums(&self) -> String {
        self.files
            .iter()
            .map(|file| format!("{}  {}\n", file.sha256, file.name))
            .collect()
    }
}

impl PublishedFile {
    pub fn url(&self) -> String {
        format!("{RELEASES}/{}/{}", self.tag, self.name)
    }

    pub fn check(&self, bytes: &[u8]) -> Result<(), CheckError> {
        if bytes.len() as u64 != self.bytes {
            return Err(CheckError::Size {
                expected: self.bytes,
                actual: bytes.len() as u64,
            });
        }
        let actual = sha256(bytes);
        if actual != self.sha256 {
            return Err(CheckError::Sha256 {
                expected: self.sha256,
                actual,
            });
        }
        Ok(())
    }
}

fn parse(text: &'static str) -> Published {
    let mut tag = None;
    let mut schema = None;
    let mut rows: Vec<[Option<&'static str>; 3]> = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "[[file]]" {
            rows.push([None; 3]);
            continue;
        }
        let (key, value) = line
            .split_once(" = ")
            .unwrap_or_else(|| panic!("published.toml: `{line}` is no `key = value`"));
        let value = value.trim_matches('"');
        match (rows.last_mut(), key) {
            (None, "tag") => tag = Some(value),
            (None, "schema") => schema = Some(value),
            (Some(row), "name") => row[0] = Some(value),
            (Some(row), "bytes") => row[1] = Some(value),
            (Some(row), "sha256") => row[2] = Some(value),
            _ => panic!("published.toml: `{key}` is out of place"),
        }
    }
    let tag = tag.expect("published.toml names a tag");
    let files = rows
        .into_iter()
        .map(|[name, bytes, sha256]| PublishedFile {
            tag,
            name: name.expect("a published file has a name"),
            bytes: bytes
                .and_then(|bytes| bytes.parse().ok())
                .expect("a published file has a byte count"),
            sha256: sha256.expect("a published file has a sha256"),
        })
        .collect();
    Published {
        tag,
        schema: schema
            .and_then(|schema| schema.parse().ok())
            .expect("published.toml names a schema"),
        files,
    }
}
