//! An address to its place in one text: found, missing or ambiguous.
//!
//! ```text
//! \c 1\n\p\n\v 1-2 a b\n\v 3 c     LUK 1:2  → Found 8..19, opening 5, covers LUK 1:1-2
//! \c 1\n\q1 \v 1 a\n\q2 b \v 2 c  LUK 1:2  → Found 22..28, opening 22, para 16..19 (`\q2`)
//! \c 1\n\p\n\v 1,3 a\n\v 4 b       LUK 1:2  → Missing verse, within 0..24
//! \c 3\n\p a\n\c 3\n\p b\n         LUK 3    → Ambiguous [0..10, 10..20]
//! ```
//!
//! The rules, one example each, and where they depart from Sefer's: `resolve.md`.

use core::ops::Range;

pub use mise::address::{Address, Point, Segment};

use crate::extensions::Extensions;
use crate::toc::{ChapterRow, TitleRow, Toc, VerseAnchor, VerseMember};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    Found {
        span: Range<u32>,
        /// Where the run of openers before the first `\v` starts; `span.start`
        /// mid-paragraph and for every answer that is not a verse.
        opening: u32,
        /// What the span is: `LUK 1:1-2` when `LUK 1:2` landed in a bridge.
        covers: Address,
        /// A segment found as its whole verse, because the text does not divide it.
        coarser: bool,
        /// The paragraph marker open at `span.start` when the span starts
        /// mid-paragraph: `\q2` for `\q2 b \v 2 c`.
        para: Option<Range<u32>>,
    },
    Missing {
        missing: Missing,
        /// The chapter a missing verse would be in.
        within: Option<Range<u32>>,
    },
    Ambiguous(Vec<Candidate>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    Intro,
    Chapter,
    Verse,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub span: Range<u32>,
    pub opening: u32,
    pub para: Option<Range<u32>>,
}

impl Toc {
    /// `source` is the text this `Toc` was built from.
    pub fn resolve(&self, source: &str, address: &Address) -> Resolution {
        self.resolve_with(source, address, &crate::extensions::current())
    }

    /// [`resolve`](Self::resolve) for a text lexed by `ext`. `ext` is no
    /// longer read: the `Toc` was built from tokens lexed with it and already
    /// holds each verse's opening. Kept so callers need not change.
    pub fn resolve_with(&self, source: &str, address: &Address, _ext: &Extensions) -> Resolution {
        match address {
            Address::Verses { from, to } => self
                .verses_span(source, from, to)
                .unwrap_or_else(|refusal| refusal),
            _ => self.resolve_rows(address).expect("not a verse address"),
        }
    }

    /// The answer the chapter rows alone give, for a holder of the `Toc`
    /// without its text: a book, an intro or chapters. `None` for verses,
    /// which need the text's segment letters.
    pub fn resolve_rows(&self, address: &Address) -> Option<Resolution> {
        let answer = match address {
            Address::Book => {
                let end = self.chapters.last().map_or(0, |row| row.end);
                Ok(found(0..end, Address::Book, false))
            }
            Address::Intro => {
                let front = &self.chapters[0];
                if front.end <= front.start {
                    Err(missing(Missing::Intro, None))
                } else {
                    Ok(found(front.span(), Address::Intro, false))
                }
            }
            Address::Chapters { from, to } => self.chapters_span(*from, *to, address),
            Address::Verses { .. } => return None,
        };
        Some(answer.unwrap_or_else(|refusal| refusal))
    }

    fn chapters_span(&self, from: u16, to: u16, address: &Address) -> Answer {
        let first = self.one_chapter(from)?.span();
        let last = self.one_chapter(to)?.span();
        let span = first.start.min(last.start)..first.end.max(last.end);
        Ok(found(span, *address, false))
    }

    fn verses_span(&self, source: &str, from: &Point, to: &Point) -> Answer {
        let (first, first_coarser) = self.one_verse(source, from)?;
        let (last, last_coarser) = self.one_verse(source, to)?;
        let span = first.start.min(last.start)..first.end.max(last.end);
        let covered = self.addresses_covering(source, &span);
        let covers = match (covered.first(), covered.last()) {
            (Some(Address::Verses { .. }), Some(Address::Verses { .. })) => {
                let mut ends: Option<(Point, Point)> = None;
                for one in &covered {
                    let Address::Verses { from, to } = one else {
                        continue;
                    };
                    ends = Some(match ends {
                        None => (*from, *to),
                        Some((low, high)) => (
                            if from < &low { *from } else { low },
                            if to.cmp_ends(&high).is_gt() {
                                *to
                            } else {
                                high
                            },
                        ),
                    });
                }
                let (from, to) = ends.expect("two verse addresses were covered");
                Address::Verses { from, to }
            }
            _ => Address::Verses {
                from: *from,
                to: *to,
            },
        };
        Ok(Resolution::Found {
            opening: self.opening(span.start),
            para: self.open_para(span.start),
            span,
            covers,
            coarser: first_coarser || last_coarser,
        })
    }

    /// The one chapter row numbered `number`; row 0 is the front matter and
    /// never answers for a number.
    fn one_chapter(&self, number: u16) -> Result<&ChapterRow, Resolution> {
        let mut rows = self.chapters[1..].iter().filter(|row| row.number == number);
        let Some(only) = rows.next() else {
            return Err(missing(Missing::Chapter, None));
        };
        if rows.next().is_none() {
            return Ok(only);
        }
        Err(Resolution::Ambiguous(
            self.chapters[1..]
                .iter()
                .filter(|row| row.number == number)
                .map(|row| Candidate {
                    span: row.span(),
                    opening: row.start,
                    para: None,
                })
                .collect(),
        ))
    }

    /// Where one point is: the one unit covering it, or, for a whole verse the
    /// text divides into segments, its first segment to its last.
    fn one_verse(&self, source: &str, point: &Point) -> Result<(Range<u32>, bool), Resolution> {
        let chapter = self.one_chapter(point.chapter)?;
        if point.verse == 0 {
            return self.title(chapter, point);
        }
        let mut whole = Vec::new();
        let mut parts = Vec::new();
        let mut coarser = false;
        for (verse, span) in self.verse_units(chapter) {
            if verse.first == 0 {
                continue;
            }
            match self.meet_verse(source.as_bytes(), verse, point) {
                Meet::None => {}
                Meet::Part => parts.push((verse, span)),
                Meet::Whole => whole.push(span),
                Meet::Coarser => {
                    whole.push(span);
                    coarser = true;
                }
            }
        }
        let ambiguous = |spans: Vec<Range<u32>>| {
            Resolution::Ambiguous(
                spans
                    .into_iter()
                    .map(|span| Candidate {
                        opening: self.opening(span.start),
                        para: self.open_para(span.start),
                        span,
                    })
                    .collect(),
            )
        };
        match (whole.len(), parts.len()) {
            (1, 0) => Ok((whole.remove(0), coarser)),
            (0, 0) => Err(missing(Missing::Verse, Some(chapter.span()))),
            (0, _) => {
                if self.parts_overlap(source.as_bytes(), &parts, point) {
                    return Err(ambiguous(parts.into_iter().map(|(_, span)| span).collect()));
                }
                let from = parts.iter().map(|(_, span)| span.start).min();
                let to = parts.iter().map(|(_, span)| span.end).max();
                Ok((from.unwrap_or(0)..to.unwrap_or(0), false))
            }
            _ => {
                let mut spans = whole;
                spans.extend(parts.into_iter().map(|(_, span)| span));
                spans.sort_by_key(|span| span.start);
                Err(ambiguous(spans))
            }
        }
    }

    /// Verse 0: the chapter's title (`\d` before its first verse), as SRS
    /// spells it (`PSA 7:0`). A segment of it is the whole title, coarser.
    fn title(&self, chapter: &ChapterRow, point: &Point) -> Result<(Range<u32>, bool), Resolution> {
        let rows = || self.titles_in(chapter);
        match rows().count() {
            0 => Err(missing(Missing::Verse, Some(chapter.span()))),
            1 => Ok((rows().next().expect("one").span(), point.segment.is_some())),
            _ => Err(Resolution::Ambiguous(
                rows()
                    .map(|title| Candidate {
                        span: title.span(),
                        opening: title.start,
                        para: None,
                    })
                    .collect(),
            )),
        }
    }

    /// The title rows inside one chapter row, so a reopened chapter's titles
    /// stay with their own row.
    fn titles_in<'t>(&'t self, chapter: &'t ChapterRow) -> impl Iterator<Item = &'t TitleRow> + 't {
        self.titles
            .iter()
            .filter(move |title| chapter.span().contains(&title.at))
    }

    /// Whether two units' parts of one whole verse share a place: `\v 3a` and
    /// `\v 3a-3b` both hold 3a.
    fn parts_overlap(
        &self,
        source: &[u8],
        parts: &[(&VerseAnchor, Range<u32>)],
        point: &Point,
    ) -> bool {
        let pieces: Vec<(usize, Piece)> = parts
            .iter()
            .enumerate()
            .flat_map(|(unit, (verse, _))| {
                self.members_of(verse)
                    .iter()
                    .filter(move |member| meet(source, member, point) == Meet::Part)
                    .map(move |member| (unit, piece(source, member, point.verse)))
            })
            .collect();
        pieces.iter().enumerate().any(|(at, (unit, one))| {
            pieces[..at]
                .iter()
                .any(|(other_unit, other)| other_unit != unit && one.overlaps(other))
        })
    }

    /// Each verse of one chapter row with its span: its `\v` to the next
    /// verse's tile (`start`), or the row's end. A heading before the next
    /// verse is that verse's, so it is not in this span.
    fn verse_units<'t>(
        &'t self,
        chapter: &'t ChapterRow,
    ) -> impl Iterator<Item = (&'t VerseAnchor, Range<u32>)> + 't {
        let low = self.verses.partition_point(|v| v.at < chapter.start);
        let high = self.verses.partition_point(|v| v.at < chapter.end);
        let verses = &self.verses[low..high];
        verses.iter().enumerate().map(move |(at, verse)| {
            let end = verses.get(at + 1).map_or(chapter.end, |next| next.start);
            (verse, verse.at..end)
        })
    }

    /// The best any of a verse's members does: one covering the point wins.
    fn meet_verse(&self, source: &[u8], verse: &VerseAnchor, point: &Point) -> Meet {
        let members = self.members_of(verse);
        if members.is_empty() {
            if point.verse < verse.first || point.verse > verse.last {
                return Meet::None;
            }
            return if point.segment.is_none() {
                Meet::Whole
            } else {
                Meet::Coarser
            };
        }
        let mut best = Meet::None;
        for member in members {
            match meet(source, member, point) {
                Meet::Whole => return Meet::Whole,
                Meet::None => {}
                other => best = other,
            }
        }
        best
    }

    /// The place at a source byte, as the address every other crate speaks,
    /// with the book as written: the introduction, a chapter's head, its title
    /// (verse 0, the same bytes `resolve` finds for `PSA 7:0`), or the verse
    /// whose tile holds the byte, parts included (`3a`). The inverse of
    /// `resolve`, and total as [`locate`](Self::locate) is.
    ///
    /// `source` is the text this `Toc` was built from: a part's letter is read
    /// from it.
    pub fn address_at(&self, source: &str, src_byte: u32) -> (mise::books::BookKey, Address) {
        let book = mise::books::BookKey::new(self.book);
        let row = self.chapter_row(src_byte);
        if row == 0 {
            return (book, Address::Intro);
        }
        let chapter = &self.chapters[row];
        if let Some(verse) = self.verse_at(src_byte) {
            return (book, self.unit_address(source.as_bytes(), chapter, verse));
        }
        let in_title = self
            .titles_in(chapter)
            .any(|title| (title.start..title.end).contains(&src_byte));
        let address = if in_title {
            let zero = Point::verse(chapter.number, 0);
            Address::Verses {
                from: zero,
                to: zero,
            }
        } else {
            Address::Chapters {
                from: chapter.number,
                to: chapter.number,
            }
        };
        (book, address)
    }

    /// Every place in the book, in order, each with the address
    /// [`Toc::address_at`] answers inside it: the introduction, then per
    /// chapter row its head (`\c` to the first tile), its titles (verse 0)
    /// and its verses' tiles. `opening..to` tile the text: each place's `to`
    /// is the next one's `opening`, so a heading is in the place it
    /// introduces. `from` is the place's own marker (`\c`, `\d`, `\v`).
    pub fn places(&self, source: &str) -> Vec<Place> {
        let mut out = Vec::new();
        let front = &self.chapters[0];
        if front.end > front.start {
            out.push(Place {
                address: Address::Intro,
                from: front.start,
                to: front.end,
                opening: front.start,
            });
        }
        for chapter in &self.chapters[1..] {
            let titles: Vec<&TitleRow> = self.titles_in(chapter).collect();
            let verses: Vec<(&VerseAnchor, Range<u32>)> = self.verse_units(chapter).collect();
            let first_verse = verses.first().map(|(verse, _)| verse.start);
            let first = titles.first().map(|title| title.start).or(first_verse);
            out.push(Place {
                address: Address::Chapters {
                    from: chapter.number,
                    to: chapter.number,
                },
                from: chapter.start,
                to: first.unwrap_or(chapter.end),
                opening: chapter.start,
            });
            let zero = Point::verse(chapter.number, 0);
            for (at, title) in titles.iter().enumerate() {
                let next = titles.get(at + 1).map(|next| next.start).or(first_verse);
                out.push(Place {
                    address: Address::Verses {
                        from: zero,
                        to: zero,
                    },
                    from: title.at,
                    to: next.unwrap_or(chapter.end),
                    opening: title.start,
                });
            }
            for (verse, span) in verses {
                out.push(Place {
                    address: self.unit_address(source.as_bytes(), chapter, verse),
                    from: verse.at,
                    to: span.end,
                    opening: verse.start,
                });
            }
        }
        out
    }

    /// The address one verse unit names: its hull for a bridge or a list, its
    /// segments' first start and last end for a segmented one.
    fn unit_address(&self, source: &[u8], chapter: &ChapterRow, verse: &VerseAnchor) -> Address {
        if chapter.number == 0 {
            return Address::Book;
        }
        if verse.first == 0 {
            return Address::Chapters {
                from: chapter.number,
                to: chapter.number,
            };
        }
        let members = self.members_of(verse);
        if members.is_empty() {
            return Address::Verses {
                from: Point::verse(chapter.number, verse.first),
                to: Point::verse(chapter.number, verse.last),
            };
        }
        let place = |number: u16, start: u32, end: u32| Point {
            chapter: chapter.number,
            verse: number,
            // A segment that isn't one lowercase letter (`12ab`) reads as the
            // whole verse here: degrade, never repair.
            segment: segment(source, start, end).and_then(Segment::parse),
        };
        let mut from: Option<Point> = None;
        let mut to: Option<Point> = None;
        for member in members {
            let start = place(
                member.from,
                member.from_segment_start,
                member.from_segment_end,
            );
            let end = place(member.to, member.to_segment_start, member.to_segment_end);
            if from.as_ref().is_none_or(|low| &start < low) {
                from = Some(start);
            }
            if to.as_ref().is_none_or(|high| end.cmp_ends(high).is_gt()) {
                to = Some(end);
            }
        }
        Address::Verses {
            from: from.expect("a verse with members"),
            to: to.expect("a verse with members"),
        }
    }

    /// The address of every unit a span touches, in source order: the
    /// intro, a chapter's head before its first verse, and each verse.
    fn addresses_covering(&self, source: &str, span: &Range<u32>) -> Vec<Address> {
        let touches = |unit: &Range<u32>| unit.end > span.start && unit.start < span.end;
        let mut out = Vec::new();
        for (row, chapter) in self.chapters.iter().enumerate() {
            if !touches(&chapter.span()) {
                continue;
            }
            let mut verses = self.verse_units(chapter).peekable();
            let first_verse = verses.peek().map_or(chapter.end, |(verse, _)| verse.start);
            let head_end = self
                .titles_in(chapter)
                .next()
                .map_or(first_verse, |title| title.start.min(first_verse));
            if touches(&(chapter.start..head_end)) {
                out.push(match (row, chapter.number) {
                    (0, _) => Address::Intro,
                    (_, 0) => Address::Book,
                    (_, number) => Address::Chapters {
                        from: number,
                        to: number,
                    },
                });
            }
            for title in self.titles_in(chapter) {
                if touches(&(title.start..title.end)) {
                    let zero = Point::verse(chapter.number, 0);
                    out.push(Address::Verses {
                        from: zero,
                        to: zero,
                    });
                }
            }
            for (verse, unit) in verses {
                if touches(&(verse.start..unit.end)) {
                    out.push(self.unit_address(source.as_bytes(), chapter, verse));
                }
            }
        }
        out
    }

    /// Where the tile of the verse whose `\v` is at `at` starts: the run of
    /// openers before it, which the `Toc` walked when it was built. A title's
    /// `\d` opens at its own tile the same way. `at` for anything else.
    fn opening(&self, at: u32) -> u32 {
        let row = self.verses.partition_point(|v| v.at < at);
        if let Some(verse) = self.verses.get(row).filter(|verse| verse.at == at) {
            return verse.start;
        }
        self.titles
            .iter()
            .find(|title| title.at == at)
            .map_or(at, |title| title.start)
    }
}

/// One place in a book's order ([`Toc::places`]): what it is, its own
/// marker (`from`), where its tile opens, and where the next place's opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub address: Address,
    pub from: u32,
    pub to: u32,
    pub opening: u32,
}

type Answer = Result<Resolution, Resolution>;

fn found(span: Range<u32>, covers: Address, coarser: bool) -> Resolution {
    Resolution::Found {
        opening: span.start,
        span,
        covers,
        coarser,
        para: None,
    }
}

fn missing(missing: Missing, within: Option<Range<u32>>) -> Resolution {
    Resolution::Missing { missing, within }
}

/// How one member meets one point of the same chapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Meet {
    /// It covers the point entirely.
    Whole,
    /// The point is a whole verse and the member only some of it: `3a` for 3.
    Part,
    /// The point is a segment and the member its whole verse.
    Coarser,
    None,
}

fn meet(source: &[u8], member: &VerseMember, point: &Point) -> Meet {
    let verse = point.verse;
    if verse < member.from || verse > member.to {
        return Meet::None;
    }
    let from_segment = segment(source, member.from_segment_start, member.from_segment_end)
        .filter(|_| verse == member.from);
    let to_segment = segment(source, member.to_segment_start, member.to_segment_end)
        .filter(|_| verse == member.to);
    let cut = from_segment.is_some() || to_segment.is_some();
    let asked_letter = point.segment.map(|segment| [segment.byte()]);
    let Some(asked) = asked_letter.as_ref().map(|letter| &letter[..]) else {
        return if cut { Meet::Part } else { Meet::Whole };
    };
    if from_segment.is_some_and(|low| asked < low) || to_segment.is_some_and(|high| asked > high) {
        return Meet::None;
    }
    if cut { Meet::Whole } else { Meet::Coarser }
}

/// What one member holds of a whole verse it cuts, as segment bounds; `None`
/// is the verse's open end on that side.
struct Piece<'s> {
    low: Option<&'s [u8]>,
    high: Option<&'s [u8]>,
}

impl Piece<'_> {
    fn overlaps(&self, other: &Piece<'_>) -> bool {
        let at_most = |low: Option<&[u8]>, high: Option<&[u8]>| match (low, high) {
            (Some(low), Some(high)) => low <= high,
            _ => true,
        };
        at_most(self.low, other.high) && at_most(other.low, self.high)
    }
}

fn piece<'s>(source: &'s [u8], member: &VerseMember, verse: u16) -> Piece<'s> {
    Piece {
        low: segment(source, member.from_segment_start, member.from_segment_end)
            .filter(|_| verse == member.from),
        high: segment(source, member.to_segment_start, member.to_segment_end)
            .filter(|_| verse == member.to),
    }
}

/// A member's segment letters, `None` when none is written.
fn segment(source: &[u8], start: u32, end: u32) -> Option<&[u8]> {
    (end > start).then(|| &source[start as usize..end as usize])
}
