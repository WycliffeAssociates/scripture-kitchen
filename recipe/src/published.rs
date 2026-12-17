//! ```text
//! published().tag     → "original-recipe-v1"       published().schema → 3
//! published().file("nt.full.recipe")?.url()
//!   → "https://github.com/WycliffeAssociates/scripture-kitchen/releases/download/original-recipe-v1/nt.full.recipe.gz"
//! file.check_download(&gz)  → Ok(()) | Err(CheckError::Size { .. } | CheckError::Sha256 { .. })
//! file.check(&unzipped)     → the same, against the pack itself
//! published().file("NOTICE")?.url() → …/original-recipe-v1/NOTICE   not zipped: check_download is check
//! ```
//!
//! A pack ships gzipped; recipe reads no gzip, so the consumer unzips.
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
    pub gz: Option<Gz>,
}

/// A file's gzip, the bytes the release carries for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gz {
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

    /// `SHA256SUMS` as the release carries it: `sha256  download name` a line.
    pub fn sha256sums(&self) -> String {
        self.files
            .iter()
            .map(|file| {
                let (_, sha256) = file.download();
                format!("{sha256}  {}\n", file.download_name())
            })
            .collect()
    }
}

impl PublishedFile {
    /// `name`, or `name.gz` when the release carries it zipped.
    pub fn download_name(&self) -> String {
        match self.gz {
            Some(_) => format!("{}.gz", self.name),
            None => self.name.to_owned(),
        }
    }

    pub fn url(&self) -> String {
        format!("{RELEASES}/{}/{}", self.tag, self.download_name())
    }

    /// The file itself, unzipped.
    pub fn check(&self, bytes: &[u8]) -> Result<(), CheckError> {
        check(bytes, self.bytes, self.sha256)
    }

    /// What [`url`](Self::url) gives, before unzipping.
    pub fn check_download(&self, bytes: &[u8]) -> Result<(), CheckError> {
        let (expected_bytes, expected_sha256) = self.download();
        check(bytes, expected_bytes, expected_sha256)
    }

    fn download(&self) -> (u64, &'static str) {
        match self.gz {
            Some(gz) => (gz.bytes, gz.sha256),
            None => (self.bytes, self.sha256),
        }
    }
}

fn check(
    bytes: &[u8],
    expected_bytes: u64,
    expected_sha256: &'static str,
) -> Result<(), CheckError> {
    if bytes.len() as u64 != expected_bytes {
        return Err(CheckError::Size {
            expected: expected_bytes,
            actual: bytes.len() as u64,
        });
    }
    let actual = sha256(bytes);
    if actual != expected_sha256 {
        return Err(CheckError::Sha256 {
            expected: expected_sha256,
            actual,
        });
    }
    Ok(())
}

fn parse(text: &'static str) -> Published {
    let mut tag = None;
    let mut schema = None;
    let mut rows: Vec<[Option<&'static str>; 5]> = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "[[file]]" {
            rows.push([None; 5]);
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
            (Some(row), "gz_bytes") => row[3] = Some(value),
            (Some(row), "gz_sha256") => row[4] = Some(value),
            _ => panic!("published.toml: `{key}` is out of place"),
        }
    }
    let tag = tag.expect("published.toml names a tag");
    let files = rows
        .into_iter()
        .map(|[name, bytes, sha256, gz_bytes, gz_sha256]| PublishedFile {
            tag,
            name: name.expect("a published file has a name"),
            bytes: bytes
                .and_then(|bytes| bytes.parse().ok())
                .expect("a published file has a byte count"),
            sha256: sha256.expect("a published file has a sha256"),
            gz: match (gz_bytes, gz_sha256) {
                (None, None) => None,
                (Some(bytes), Some(sha256)) => Some(Gz {
                    bytes: bytes.parse().expect("gz_bytes is a count"),
                    sha256,
                }),
                _ => panic!("published.toml: gz_bytes and gz_sha256 come together"),
            },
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
