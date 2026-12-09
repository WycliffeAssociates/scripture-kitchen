//! BCV addresses: `MAT`, `MAT 1`, `MAT 1:3`, `MAT 1:3 w4`.
//!
//! `wN` is 1-based and names a word of the TARGET verse (the text `tokenize`
//! splits); links are stored 0-based, so `w4` is target index 3.

use mise::books::{BookKey, canonical_rank};

use crate::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VerseRef {
    pub book: BookKey,
    pub chapter: u16,
    pub verse: u16,
}

impl VerseRef {
    /// BCV order: canonical book rank, then chapter, then verse.
    pub fn sort_key(&self) -> (usize, [u8; 3], u16, u16) {
        (
            canonical_rank(self.book),
            self.book.as_bytes(),
            self.chapter,
            self.verse,
        )
    }

    /// `MAT 1:3`.
    pub fn parse(s: &str) -> Result<Self> {
        match Address::parse(s)? {
            Address {
                book,
                chapter: Some(chapter),
                verse: Some(verse),
                word: None,
            } => Ok(VerseRef {
                book,
                chapter,
                verse,
            }),
            _ => Err(Error::Address(format!("{s:?} is not a verse"))),
        }
    }
}

/// BCV order, [`VerseRef::sort_key`].
impl Ord for VerseRef {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.sort_key().cmp(&other.sort_key())
    }
}

impl PartialOrd for VerseRef {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl std::fmt::Display for VerseRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {}:{}", self.book, self.chapter, self.verse)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Address {
    pub book: BookKey,
    pub chapter: Option<u16>,
    pub verse: Option<u16>,
    /// 0-based target word index (the address spells it 1-based).
    pub word: Option<u16>,
}

impl Address {
    pub fn parse(s: &str) -> Result<Self> {
        let bad = || {
            Error::Address(format!(
                "{s:?}: expected BOOK, BOOK C, BOOK C:V or BOOK C:V wN"
            ))
        };
        let mut parts = s.split_whitespace();
        let book = parts.next().ok_or_else(bad)?;
        let book: [u8; 3] = book.as_bytes().try_into().map_err(|_| bad())?;
        let book = BookKey::new(book.map(|b| b.to_ascii_uppercase()));
        let mut a = Address {
            book,
            chapter: None,
            verse: None,
            word: None,
        };
        if let Some(cv) = parts.next() {
            let (c, v) = match cv.split_once(':') {
                Some((c, v)) => (c, Some(v)),
                None => (cv, None),
            };
            a.chapter = Some(c.parse().map_err(|_| bad())?);
            a.verse = v.map(|v| v.parse()).transpose().map_err(|_| bad())?;
        }
        if let Some(w) = parts.next() {
            let n: u16 = w
                .strip_prefix('w')
                .and_then(|n| n.parse().ok())
                .ok_or_else(bad)?;
            if n == 0 || a.verse.is_none() {
                return Err(bad());
            }
            a.word = Some(n - 1);
        }
        if parts.next().is_some() {
            return Err(bad());
        }
        Ok(a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_four_shapes() {
        let mat = BookKey::new(*b"MAT");
        assert_eq!(
            Address::parse("MAT").unwrap(),
            Address {
                book: mat,
                chapter: None,
                verse: None,
                word: None
            }
        );
        assert_eq!(Address::parse("mat 1").unwrap().chapter, Some(1));
        assert_eq!(Address::parse("MAT 1:3").unwrap().verse, Some(3));
        assert_eq!(Address::parse("MAT 1:3 w4").unwrap().word, Some(3));
        for bad in [
            "",
            "MATT 1",
            "MAT 1 w2",
            "MAT 1:3 w0",
            "MAT x:1",
            "MAT 1:3 w4 z",
        ] {
            assert!(Address::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn bcv_order_is_canonical() {
        let r = |s| VerseRef::parse(s).unwrap().sort_key();
        assert!(r("MAT 28:20") < r("MRK 1:1"));
        assert!(r("REV 1:1") > r("JUD 1:25"));
        assert!(r("MAT 1:9") < r("MAT 1:10"));
    }
}
