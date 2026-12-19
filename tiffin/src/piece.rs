//! One reference's answer and the ladder of outputs onion makes from it.
//!
//! ```text
//! MAT 4:1-11 in a book `\c 4\n\s1 The Temptation\n\p\n\v 1 Then…`
//!   span()   41MATBSB.usfm, bytes 9617..11420, the resource's sha
//!   usfm()   \id MAT\n\c 4\n\s1 The Temptation\n\p\n\v 1 Then…
//! PSA 1:2 in `\q1 \v 1 one\n\q2 two \v 2 three`
//!   usfm()   \id PSA\n\c 1\n\q2\n\v 2 three        the open line, reopened
//!   blocks() q2+: ⟨1:2⟩three                        continued, as in the book
//! ```

use core::ops::Range;

use reference::{Address, BookKey, Reference};
use usfm_onion::blocks::{Blocks, Show};
use usfm_onion::cst::{Cst, build};
use usfm_onion::{Action, Filter, Token, lex};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    Whole,
    /// Some of what was asked: the verses or chapters this text lacks.
    Partial {
        missing: Vec<Address>,
    },
    NoBook {
        book: BookKey,
    },
    NoChapter {
        chapter: u16,
    },
}

/// Where a piece is in the original: the file inside the container, its
/// bytes, and the sha256 the resource was installed with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub path: String,
    pub bytes: Range<u32>,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passage {
    pub pieces: Vec<Piece>,
}

/// Every output is empty when nothing was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub reference: Reference,
    pub found: Found,
    span: Option<Span>,
    usfm: String,
    body: Range<u32>,
}

impl Piece {
    pub(crate) fn missing(reference: Reference, found: Found) -> Piece {
        Piece {
            reference,
            found,
            span: None,
            usfm: String::new(),
            body: 0..0,
        }
    }

    /// `head` opens the book and chapter the slice is in, and reopens its paragraph.
    pub(crate) fn new(
        reference: Reference,
        found: Found,
        span: Span,
        head: &str,
        slice: &str,
    ) -> Piece {
        Piece {
            reference,
            found,
            span: Some(span),
            body: head.len() as u32..(head.len() + slice.len()) as u32,
            usfm: format!("{head}{slice}"),
        }
    }
}

impl Piece {
    pub fn span(&self) -> Option<&Span> {
        self.span.as_ref()
    }

    pub fn usfm(&self) -> &str {
        &self.usfm
    }

    pub fn text(&self, filter: &Filter) -> String {
        let (tokens, cst) = self.parse();
        let raw = usfm_onion::mask(self.usfm.as_bytes(), &tokens, &cst, filter)
            .text(self.usfm.as_bytes());
        if raw.contains('\\') && *filter == Filter::verse_text() {
            crate::text::unescape(raw)
        } else {
            raw
        }
    }

    pub fn blocks(&self, show: &Show) -> Blocks {
        let (tokens, cst) = self.parse();
        usfm_onion::blocks::blocks(&self.usfm, &tokens, &cst, self.body.clone(), None, show)
    }

    /// onion's html has no options, so what `show` hides is cut from the
    /// fragment first.
    pub fn html(&self, show: &Show) -> String {
        let (tokens, cst) = self.parse();
        let hide = hidden(show);
        if hide.is_empty() {
            return usfm_onion::html::html(self.usfm.as_bytes(), &tokens, &cst);
        }
        let mut keep = Filter::text();
        keep.kinds = [Action::Keep; usfm_onion::tables::schema::MarkerKind::COUNT];
        keep.unknowns = Action::Keep;
        keep.attr_lists = true;
        keep.markers = hide
            .iter()
            .map(|(name, action)| (name.to_string(), *action))
            .collect();
        let cut =
            usfm_onion::mask(self.usfm.as_bytes(), &tokens, &cst, &keep).text(self.usfm.as_bytes());
        let tokens = lex(&cut);
        usfm_onion::html::html(cut.as_bytes(), &tokens, &build(&tokens))
    }

    pub fn usj(&self) -> String {
        let (tokens, cst) = self.parse();
        usfm_onion::usj::usj(self.usfm.as_bytes(), &tokens, &cst)
    }

    fn parse(&self) -> (Vec<Token>, Cst) {
        let tokens = lex(&self.usfm);
        let cst = build(&tokens);
        (tokens, cst)
    }
}

fn hidden(show: &Show) -> Vec<(&'static str, Action)> {
    let mut out = Vec::new();
    if !show.verses {
        out.push(("v", Action::Remove));
    }
    if !show.headings {
        out.extend(
            crate::text::HEADINGS
                .iter()
                .map(|name| (*name, Action::Remove)),
        );
    }
    if !show.notes {
        out.extend([("f", Action::Remove), ("fe", Action::Remove)]);
    }
    if !show.xrefs {
        out.push(("x", Action::Remove));
    }
    if !show.words {
        out.extend([
            ("w", Action::Unwrap),
            ("zaln-s", Action::Remove),
            ("zaln-e", Action::Remove),
        ]);
    }
    out
}
