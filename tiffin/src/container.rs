//! A resource as files: a folder or a zip, read into paths and bytes.
//!
//! ```text
//! Container::read("en_bsb/")          → [("41MATBSB.usfm", …), ("metadata.json", …), …]
//! Container::read("eng-asv_usfm.zip") → [("41-MATeng-asv.usfm", …), …]
//! Container::zip(bytes) of "asv/…"    → the shared top folder is dropped: "41-MATeng-asv.usfm"
//! ```

use std::path::Path;

use sha2::{Digest, Sha256};

use crate::Error;

/// The manifest's rights, then the attribution its LICENSE.md asks for:
/// `CC BY-SA 4.0. Original work available at https://door43.org/.`
pub fn copyright(rights: Option<&str>, licence: Option<&[u8]>) -> Option<String> {
    let attribution = licence
        .and_then(|bytes| std::str::from_utf8(bytes).ok())
        .and_then(|text| {
            let (_, rest) = text.split_once("attribute the work as follows:")?;
            let rest = rest.trim_start();
            let quoted = rest.strip_prefix(['“', '"'])?;
            let line = quoted.lines().next()?;
            let (preferred, fallback) = if rest.starts_with('“') {
                ('”', '"')
            } else {
                ('"', '”')
            };
            let end = line
                .find(preferred)
                .or_else(|| line.find(fallback))
                .unwrap_or(line.len());
            Some(line[..end].trim().to_owned())
        });
    let normalized = |s: &str| {
        s.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    match (rights.map(str::trim).filter(|r| !r.is_empty()), attribution) {
        (Some(rights), Some(line)) if normalized(rights).contains(&normalized(&line)) => {
            Some(rights.to_owned())
        }
        (Some(rights), Some(line)) => Some(format!("{}. {line}", rights.trim_end_matches('.'))),
        (rights, line) => rights.map(str::to_owned).or(line),
    }
}

/// Lowercase hex.
pub fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn hex(digest: &[u8]) -> String {
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Container {
    /// `/`-separated, relative to the container's root, sorted.
    pub files: Vec<(String, Vec<u8>)>,
}

impl Container {
    /// Manifest rights or Settings.xml copyright, with the licence attribution.
    pub fn copyright(&self) -> Option<String> {
        crate::read::About::read(self).copyright
    }

    pub fn new(mut files: Vec<(String, Vec<u8>)>) -> Container {
        files.retain(|(path, _)| !path.ends_with('/') && !hidden(path));
        files.sort_by(|a, b| a.0.cmp(&b.0));
        let top = files
            .first()
            .and_then(|(path, _)| path.split_once('/'))
            .map(|(top, _)| top);
        if let Some(top) = top.map(|top| format!("{top}/"))
            && files.iter().all(|(path, _)| path.starts_with(&top))
        {
            for (path, _) in &mut files {
                path.drain(..top.len());
            }
        }
        Container { files }
    }

    /// A folder's sha256: over its sorted files, each as path, NUL, length
    /// (u64 LE), bytes. A zip's is [`sha256`] of the file.
    pub fn sha256(&self) -> String {
        let mut hash = Sha256::new();
        for (name, bytes) in &self.files {
            hash.update(name.as_bytes());
            hash.update([0]);
            hash.update((bytes.len() as u64).to_le_bytes());
            hash.update(bytes);
        }
        hex(&hash.finalize())
    }

    /// A folder, or a file read as a zip.
    pub fn read(path: &Path) -> Result<Container, Error> {
        if path.is_dir() {
            let mut files = Vec::new();
            walk(path, "", &mut files)?;
            Ok(Container::new(files))
        } else {
            Container::zip(
                &std::fs::read(path).map_err(|e| Error::Io(format!("{}: {e}", path.display())))?,
            )
        }
    }

    pub fn zip(bytes: &[u8]) -> Result<Container, Error> {
        let at = |offset: usize, len: usize| {
            bytes
                .get(offset..offset + len)
                .ok_or(Error::Zip("truncated"))
        };
        let u16_at =
            |offset: usize| at(offset, 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize);
        let u32_at = |offset: usize| {
            at(offset, 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
        };
        let end = (0..bytes.len().saturating_sub(21))
            .rev()
            .find(|&i| bytes[i..].starts_with(b"PK\x05\x06"))
            .ok_or(Error::Zip("no end of central directory"))?;
        let count = u16_at(end + 10)?;
        let mut entry = u32_at(end + 16)?;
        if count == 0xFFFF || entry == 0xFFFF_FFFF {
            return Err(Error::Zip("zip64 is not read"));
        }
        let mut files = Vec::with_capacity(count);
        for _ in 0..count {
            if at(entry, 4)? != b"PK\x01\x02" {
                return Err(Error::Zip("bad central directory entry"));
            }
            let method = u16_at(entry + 10)?;
            let size = u32_at(entry + 20)?;
            let name_len = u16_at(entry + 28)?;
            let skip = name_len + u16_at(entry + 30)? + u16_at(entry + 32)?;
            let local = u32_at(entry + 42)?;
            let name = String::from_utf8_lossy(at(entry + 46, name_len)?).into_owned();
            entry += 46 + skip;
            if at(local, 4)? != b"PK\x03\x04" {
                return Err(Error::Zip("bad local header"));
            }
            let data = at(local + 30 + u16_at(local + 26)? + u16_at(local + 28)?, size)?;
            let content = match method {
                0 => data.to_vec(),
                8 => miniz_oxide::inflate::decompress_to_vec(data)
                    .map_err(|_| Error::Zip("bad deflate stream"))?,
                _ => return Err(Error::Zip("only stored and deflated entries are read")),
            };
            files.push((name, content));
        }
        Ok(Container::new(files))
    }
}

fn hidden(path: &str) -> bool {
    path.split('/')
        .any(|part| part.starts_with('.') || part == "__MACOSX")
}

fn walk(dir: &Path, prefix: &str, out: &mut Vec<(String, Vec<u8>)>) -> Result<(), Error> {
    let io = |e: std::io::Error| Error::Io(format!("{}: {e}", dir.display()));
    for entry in std::fs::read_dir(dir).map_err(io)? {
        let entry = entry.map_err(io)?;
        let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
        if hidden(&name) {
            continue;
        }
        if entry.file_type().map_err(io)?.is_dir() {
            walk(&entry.path(), &format!("{name}/"), out)?;
        } else {
            out.push((name, std::fs::read(entry.path()).map_err(io)?));
        }
    }
    Ok(())
}
