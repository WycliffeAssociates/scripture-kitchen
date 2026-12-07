use super::*;
use crate::BookKey;
use crate::pass::{ChapterInput, ChapterKey, ChapterObs, ChapterPass};
use crate::substrate::Substrate;

fn aggregate(chapters: &[&str]) -> BookAggregate {
    let rows: Vec<_> = chapters
        .iter()
        .enumerate()
        .map(|(at, text)| {
            Substrate.map(ChapterInput {
                text,
                verses: &[],
                key: ChapterKey::new(BookKey::new(*b"MRK"), at as u16 + 1),
            })
        })
        .collect();
    let mut start = 0u32;
    let obs: Vec<ChapterObs<_>> = rows
        .iter()
        .zip(chapters)
        .map(|(obs, text)| {
            let at = start;
            start += text.len() as u32;
            ChapterObs { start: at, obs }
        })
        .collect();
    Substrate.fold(&obs)
}

/// Each finding as `(group, placement, [(member, count, books)])`.
type Found = Vec<(&'static str, &'static str, Vec<(String, u32, Vec<u16>)>)>;

fn found(books: &[&[&str]]) -> Found {
    let aggregates: Vec<BookAggregate> = books.iter().map(|book| aggregate(book)).collect();
    let corpus: Vec<&BookAggregate> = aggregates.iter().collect();
    mixed_quotes(&corpus)
        .into_iter()
        .map(|finding| {
            let ProjectKey::MixedQuotes { group, placement } = finding.key;
            (
                group.name(),
                placement.name(),
                finding
                    .members
                    .iter()
                    .map(|member| {
                        (
                            member.atoms.iter().collect(),
                            member.count,
                            member.books.iter().map(|book| book.get()).collect(),
                        )
                    })
                    .collect(),
            )
        })
        .collect()
}

fn member(atoms: &str, count: u32, books: &[u16]) -> (String, u32, Vec<u16>) {
    (atoms.to_string(), count, books.to_vec())
}

#[test]
fn three_curly_quotes_among_straight_ones_are_named_with_their_books() {
    assert_eq!(
        found(&[
            &["He said, \"Go.\" She said, \"Come.\""],
            &["He said, \u{201c}Go.\u{201d}"],
        ]),
        [(
            "Double",
            "Edge",
            vec![
                member("\"", 4, &[0]),
                member("\u{201c}", 1, &[1]),
                member("\u{201d}", 1, &[1]),
            ]
        )]
    );
}

#[test]
fn inside_a_word_and_at_its_edge_are_compared_apart() {
    assert_eq!(
        found(&[&["don't won't can\u{2019}t 'Go,' he said."]]),
        [(
            "Single",
            "Inside",
            vec![member("'", 2, &[0]), member("\u{2019}", 1, &[0])]
        )]
    );
    assert_eq!(
        found(&[&["don't 'Go,' \u{2018}Come.\u{2019}"]]),
        [(
            "Single",
            "Edge",
            vec![
                member("'", 2, &[0]),
                member("\u{2018}", 1, &[0]),
                member("\u{2019}", 1, &[0]),
            ]
        )]
    );
}

#[test]
fn two_apostrophes_typed_for_a_double_quote_are_a_double_member() {
    assert_eq!(
        found(&[&["''Mwe,'' he said, \"Go.\" ba'ana"]]),
        [(
            "Double",
            "Edge",
            vec![member("\"", 2, &[0]), member("''", 2, &[0])]
        )]
    );
}

#[test]
fn a_modifier_letter_apostrophe_is_a_letter_and_no_quote() {
    assert!(found(&[&["don\u{2bc}t can\u{2019}t"]]).is_empty());
}

#[test]
fn curly_quotes_opening_and_closing_are_one_style() {
    assert!(found(&[&["\u{201c}Go,\u{201d} he said, \u{2018}now.\u{2019}"]]).is_empty());
    assert_eq!(
        found(&[&["\u{201c}Go,\u{201d} he said. \"Now.\""]]),
        [(
            "Double",
            "Edge",
            vec![
                member("\"", 2, &[0]),
                member("\u{201c}", 1, &[0]),
                member("\u{201d}", 1, &[0]),
            ]
        )]
    );
}

#[test]
fn a_project_with_one_member_at_each_placement_is_silent() {
    assert!(found(&[&["\"Go,\" he said. don't"], &["\"Come.\""]]).is_empty());
}

#[test]
fn chapters_compose_to_the_whole_book() {
    let whole = found(&[&["\"Go.\" ", "\u{201c}Come.\u{201d} don't"]]);
    assert_eq!(whole, found(&[&["\"Go.\" \u{201c}Come.\u{201d} don't"]]));
    assert_eq!(whole.len(), 1);
}

#[test]
fn each_group_is_its_confusables_skeleton() {
    let members = |group| {
        (0..=0x10FFFF)
            .filter_map(char::from_u32)
            .filter(|c| QuoteGroup::of(*c) == Some(group))
            .map(|c| format!("{:04X}", c as u32))
            .collect::<Vec<_>>()
            .join(" ")
    };
    assert_eq!(
        members(QuoteGroup::Single),
        "0027 0060 00B4 02F4 0384 055A 055D 05F3 1FBD 1FBF 1FEF 1FFD 1FFE 2018 2019 201B 2032 2035 FF07 FF40"
    );
    assert_eq!(
        members(QuoteGroup::Double),
        "0022 02DD 02F6 05F4 1CD3 201C 201D 201F 2033 2036 3003 FF02"
    );
}
