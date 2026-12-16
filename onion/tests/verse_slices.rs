//! A verse read alone: resolve's tile cut out of the book, made standalone,
//! renders as it does inside the book. SHAPES, over one aligned book.
//!
//! ```text
//! \c 1\n\q1 \v 1 a\n\q2 b \v 2 c      MRK 1:2 → \id MRK\n\c 1\n\q2\n\v 2 c
//!                                     prefix: the book, the chapter, the open para
//! ```
//!
//! A store that keeps books whole and slices verses by these offsets (tiffin)
//! renders each slice with onion on its own, never the book.

#![cfg(all(feature = "blocks", feature = "html"))]

use std::ops::Range;

use usfm_onion::blocks::{Show, blocks};
use usfm_onion::cst::{build, build_chunk};
use usfm_onion::html::html;
use usfm_onion::resolve::{Address, Point, Resolution};
use usfm_onion::{lex, toc};

struct Slice {
    usfm: String,
    body: Range<u32>,
}

fn standalone(
    source: &str,
    book: &str,
    chapter: u16,
    from: u32,
    to: u32,
    para: Option<Range<u32>>,
) -> Slice {
    let mut usfm = format!("\\id {book}\n\\c {chapter}\n");
    if let Some(para) = para {
        usfm.push_str(&source[para.start as usize..para.end as usize]);
        usfm.push('\n');
    }
    let start = usfm.len() as u32;
    usfm.push_str(&source[from as usize..to as usize]);
    Slice {
        body: start..usfm.len() as u32,
        usfm,
    }
}

fn verse(chapter: u16, verse: u16) -> Address {
    Address::Verses {
        from: Point::verse(chapter, verse),
        to: Point::verse(chapter, verse),
    }
}

fn found(source: &str, address: &Address) -> (Range<u32>, u32, Option<Range<u32>>) {
    let tokens = lex(source);
    match toc(source.as_bytes(), &tokens).resolve(source, address) {
        Resolution::Found {
            span,
            opening,
            para,
            ..
        } => (span, opening, para),
        other => panic!("{address:?}: {other:?}"),
    }
}

#[test]
fn every_verse_of_an_aligned_book_renders_alone_as_in_the_book() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../testData/exampleCorpora/en_ult-fixtures/42-MRK.usfm"
    );
    let source = std::fs::read_to_string(path).expect(path);
    let tokens = lex(&source);
    let cst = build(&tokens);
    let toc = toc(source.as_bytes(), &tokens);
    let show = Show::default();
    let mut verses = 0;
    let mut tiled = 0;
    for place in toc.places(&source) {
        let Address::Verses { from, .. } = place.address else {
            continue;
        };
        let Resolution::Found {
            span,
            opening,
            para,
            ..
        } = toc.resolve(&source, &place.address)
        else {
            panic!("{:?} does not resolve", place.address);
        };
        assert_eq!((opening, span.end), (place.opening, place.to));
        tiled += place.to - place.opening;

        let slice = standalone(
            &source,
            "MRK",
            from.chapter,
            opening,
            span.end,
            para.clone(),
        );
        assert_eq!(
            &slice.usfm[slice.body.start as usize..],
            &source[opening as usize..span.end as usize]
        );
        let alone = lex(&slice.usfm);
        let chunk = build_chunk(&alone, true);
        assert!(!chunk.open_at_end);
        assert_eq!(chunk.cst, build(&alone));

        let in_book = blocks(&source, &tokens, &cst, opening..span.end, para, &show);
        let by_itself = blocks(
            &slice.usfm,
            &alone,
            &chunk.cst,
            slice.body.clone(),
            None,
            &show,
        );
        assert_eq!(by_itself, in_book, "{:?}", place.address);
        let sid = format!("data-sid=\"MRK {}:{}\"", from.chapter, from.verse);
        assert!(html(slice.usfm.as_bytes(), &alone, &chunk.cst).contains(&sid));
        verses += 1;
    }
    assert!(verses > 600, "{verses}");
    assert!(tiled > source.len() as u32 * 9 / 10);
}

#[test]
fn a_poetry_verse_reopens_its_line() {
    let source = "\\id PSA\n\\c 1\n\\q1 \\v 1 one\n\\q2 two \\v 2 three\n";
    let (span, opening, para) = found(source, &verse(1, 2));
    let slice = standalone(source, "PSA", 1, opening, span.end, para);
    assert_eq!(slice.usfm, "\\id PSA\n\\c 1\n\\q2\n\\v 2 three\n");
}

#[test]
fn an_alignment_across_a_verse_break_ungroups_the_far_words_alone_and_in_the_book() {
    let source = concat!(
        "\\id MRK\n\\c 1\n\\p\n",
        "\\v 1 \\zaln-s |x-strong=\"G1\"\\*\\w a\\w* \\v 2 \\w b\\w*\\zaln-e\\* c\n",
        "\\v 3 d\n"
    );
    let tokens = lex(source);
    let cst = build(&tokens);
    let show = Show::default();
    let mut groups = Vec::new();
    for v in 1..=3 {
        let (span, opening, para) = found(source, &verse(1, v));
        let slice = standalone(source, "MRK", 1, opening, span.end, para.clone());
        let alone = lex(&slice.usfm);
        let chunk = build_chunk(&alone, true);
        assert!(!chunk.open_at_end);
        let in_book = blocks(source, &tokens, &cst, opening..span.end, para, &show);
        let by_itself = blocks(&slice.usfm, &alone, &chunk.cst, slice.body, None, &show);
        assert_eq!(by_itself, in_book, "1:{v}");
        groups.push(by_itself.groups.len());
    }
    assert_eq!(groups, [1, 0, 0]);
    let whole = blocks(source, &tokens, &cst, 0..source.len() as u32, None, &show);
    assert_eq!(whole.groups[0].words, [0, 1]);
}
