use core::fmt;

use mise::books::{BOOK_CODES, BookKey, canonical_rank};

/// One `org` verse as a sortable `u32`, `rank << 16 | chapter << 8 | verse`, the
/// encoding PSRC0001 uses; only a book in the spec's table, chapter 1–255 and verse 1–255.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VerseId(pub(crate) u32);

impl VerseId {
    pub fn new(book: BookKey, chapter: u16, verse: u16) -> Option<VerseId> {
        let rank = canonical_rank(book);
        (rank < BOOK_CODES.len() && (1..256).contains(&chapter) && (1..256).contains(&verse))
            .then(|| VerseId(((rank as u32) << 16) | (u32::from(chapter) << 8) | u32::from(verse)))
    }

    pub fn from_u32(raw: u32) -> Option<VerseId> {
        let (rank, chapter, verse) = (raw >> 16, (raw >> 8) & 0xFF, raw & 0xFF);
        ((rank as usize) < BOOK_CODES.len() && chapter != 0 && verse != 0).then_some(VerseId(raw))
    }

    pub fn get(self) -> u32 {
        self.0
    }

    /// `"MRK 2:17"` → its id.
    pub fn parse(text: &str) -> Option<VerseId> {
        let (book, cv) = text.trim().split_once(' ')?;
        let (chapter, verse) = cv.split_once(':')?;
        let code: [u8; 3] = book.as_bytes().try_into().ok()?;
        VerseId::new(
            BookKey::new(code),
            chapter.parse().ok()?,
            verse.parse().ok()?,
        )
    }

    pub fn book(self) -> BookKey {
        BookKey::new(*BOOK_CODES[(self.0 >> 16) as usize])
    }

    pub fn chapter(self) -> u16 {
        ((self.0 >> 8) & 0xFF) as u16
    }

    pub fn verse(self) -> u16 {
        (self.0 & 0xFF) as u16
    }
}

impl fmt::Display for VerseId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}:{}", self.book(), self.chapter(), self.verse())
    }
}

impl TryFrom<canon::Verse> for VerseId {
    type Error = canon::Verse;

    fn try_from(v: canon::Verse) -> Result<VerseId, canon::Verse> {
        VerseId::new(v.book, v.chapter, v.verse).ok_or(v)
    }
}

impl From<VerseId> for canon::Verse {
    fn from(id: VerseId) -> canon::Verse {
        canon::Verse::new(id.book(), id.chapter(), id.verse())
    }
}
