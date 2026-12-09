//! The verse hash of `pairing-align/1` (the rule `/0` had): SHA-256 over the
//! verse's words joined by U+001F, first 8 bytes (16 hex).

use sha2::{Digest, Sha256};

pub fn verse_hash<S: AsRef<str>>(words: &[S]) -> [u8; 8] {
    let mut h = Sha256::new();
    for (i, w) in words.iter().enumerate() {
        if i > 0 {
            h.update([0x1f]);
        }
        h.update(w.as_ref().as_bytes());
    }
    let d = h.finalize();
    d[..8].try_into().unwrap()
}

pub fn hex(h: &[u8]) -> String {
    h.iter().map(|b| format!("{b:02x}")).collect()
}

/// 16 hex digits back to a verse hash.
pub fn unhex(s: &str) -> Option<[u8; 8]> {
    if s.len() != 16 || !s.is_ascii() {
        return None;
    }
    let mut out = [0u8; 8];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_is_sha256_of_nothing() {
        assert_eq!(hex(&verse_hash::<&str>(&[])), "e3b0c44298fc1c14");
    }

    #[test]
    fn joins_with_unit_separator() {
        // sha256("a\x1fb") computed independently (printf 'a\037b' | sha256sum).
        assert_eq!(hex(&verse_hash(&["a", "b"])), "f04cdced9736a69d");
    }
}
