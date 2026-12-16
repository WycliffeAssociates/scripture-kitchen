//! zText: verse slots in zlib blocks.
//!
//! ```text
//! ot.bzs  blocks  12 bytes each: offset in .bzz, packed size, unpacked size   u32 u32 u32 LE
//! ot.bzv  slots   10 bytes each: block, offset in the unpacked block, size    u32 u32 u16 LE
//! ot.bzz  the packed blocks
//! ```
//!
//! A slot's size is stored modulo 65,536; the next slot's offset gives back what it lost.

use std::collections::BTreeSet;
use std::path::Path;

use miniz_oxide::inflate::decompress_to_vec_zlib_with_limit;

use crate::Error;

/// Every slot's text in slot order, `""` for an empty one. `stem` is `ot` or `nt`.
pub fn read(dir: &Path, stem: &str) -> Result<Vec<String>, Error> {
    let file = |ext: &str| {
        let path = dir.join(format!("{stem}.{ext}"));
        std::fs::read(&path).map_err(|e| Error::Io(path, e))
    };
    slots(&file("bzs")?, &file("bzv")?, &file("bzz")?)
}

fn slots(blocks: &[u8], index: &[u8], packed: &[u8]) -> Result<Vec<String>, Error> {
    if !blocks.len().is_multiple_of(12) || !index.len().is_multiple_of(10) {
        return Err(bad("an index file ends inside a record"));
    }
    let blocks: Vec<&[u8]> = blocks.chunks_exact(12).collect();
    let mut unpacked: Vec<Option<Vec<u8>>> = vec![None; blocks.len()];
    let index: Vec<(usize, usize, usize)> = index
        .chunks_exact(10)
        .map(|s| {
            let size = usize::from(u16::from_le_bytes([s[8], s[9]]));
            (le32(s, 0), le32(s, 4), size)
        })
        .collect();
    let starts: BTreeSet<(usize, usize)> = index
        .iter()
        .filter(|(.., size)| *size > 0)
        .map(|(block, offset, _)| (*block, *offset))
        .collect();
    let mut out = Vec::with_capacity(index.len());
    for (block, offset, size) in index {
        if size == 0 {
            out.push(String::new());
            continue;
        }
        let held = unpacked
            .get_mut(block)
            .ok_or_else(|| bad(&format!("a slot names block {block} of {}", blocks.len())))?;
        let bytes = match held {
            Some(bytes) => bytes,
            None => {
                let at = le32(blocks[block], 0);
                let zlib = packed
                    .get(at..at + le32(blocks[block], 4))
                    .ok_or_else(|| bad(&format!("block {block} runs past the data file")))?;
                let bytes = decompress_to_vec_zlib_with_limit(zlib, le32(blocks[block], 8))
                    .map_err(|e| bad(&format!("block {block}: {e}")))?;
                held.insert(bytes)
            }
        };
        let next = starts
            .range((block, offset + 1)..(block + 1, 0))
            .next()
            .map_or(bytes.len(), |(_, next)| *next);
        let lost = next.saturating_sub(offset + size);
        let size = if lost.is_multiple_of(1 << 16) {
            size + lost
        } else {
            size
        };
        let text = bytes
            .get(offset..offset + size)
            .ok_or_else(|| bad(&format!("a slot runs past block {block}")))?;
        let text =
            std::str::from_utf8(text).map_err(|e| bad(&format!("slot {}: {e}", out.len())))?;
        out.push(text.to_owned());
    }
    Ok(out)
}

fn le32(record: &[u8], at: usize) -> usize {
    u32::from_le_bytes([record[at], record[at + 1], record[at + 2], record[at + 3]]) as usize
}

fn bad(message: &str) -> Error {
    Error::Corrupt(message.to_owned())
}
