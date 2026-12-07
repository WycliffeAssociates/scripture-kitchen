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
            let ProjectKey::MixedQuotes { group, placement } = finding.key else {
                unreachable!("mixed_quotes finds quotes")
            };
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
fn a_modifier_apostrophe_joins_single_inside_a_word_and_never_at_its_edge() {
    assert_eq!(
        found(&[&["Daʼud Moʼab Hawaiʻi kingʼs can\u{2019}t"]]),
        [(
            "Single",
            "Inside",
            vec![
                member("\u{2bc}", 3, &[0]),
                member("\u{2bb}", 1, &[0]),
                member("\u{2019}", 1, &[0])
            ]
        )],
        "inside a word all three do the apostrophe's job"
    );
    assert!(
        found(&[&["ʼamen 'Go' saʼ 'now'"]]).is_empty(),
        "at an edge ʼ is a glottal stop beside quotes, never compared"
    );
}

#[test]
fn a_modifier_apostrophe_across_a_chapter_seam_counts_as_the_whole_book_does() {
    for split in [
        &["Moʼ", "ab can\u{2019}t"][..],
        &["Mo", "ʼab can\u{2019}t"],
        &["Mo", "ʼ", "ab can\u{2019}t"],
    ] {
        assert_eq!(
            found(&[split]),
            found(&[&["Moʼab can\u{2019}t"]]),
            "{split:?}"
        );
    }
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

/// `[(template, count, books)]`.
type Members = Vec<(String, u32, Vec<u16>)>;

/// Each number-shape finding as `(digits, [(template, count, books)])`.
/// A lane of templates and counts, as one book carries it.
type Lane = Box<[(Box<str>, u32)]>;

fn shapes(books: &[&str]) -> Vec<(u8, Members)> {
    let rows: Vec<_> = books
        .iter()
        .map(|text| crate::words::walk::walk(text, &[]))
        .collect();
    let lanes: Vec<Lane> = rows.iter().map(|row| row.numbers().into()).collect();
    number_shapes(
        lanes.iter().map(|lane| &**lane),
        crate::JudgingConfig::default().shared,
    )
    .into_iter()
    .map(|finding| {
        let ProjectKey::NumberShapes { digits } = finding.key else {
            unreachable!("number_shapes finds numbers")
        };
        let members = finding
            .members
            .iter()
            .map(|member| {
                (
                    member.atoms.iter().collect(),
                    member.count,
                    member.books.iter().map(|book| book.get()).collect(),
                )
            })
            .collect();
        (digits, members)
    })
    .collect()
}

fn shape(template: &str, count: u32, books: &[u16]) -> (String, u32, Vec<u16>) {
    (template.to_string(), count, books.to_vec())
}

#[test]
fn a_number_written_bare_among_grouped_ones_of_its_length_fires() {
    let grouped = "1,000 2,000 3,000 4,000 5,000 ";
    assert_eq!(
        shapes(&[grouped, &format!("{grouped}6,000 7,000 8,000 1000")]),
        [(4, vec![shape("9,999", 13, &[0, 1]), shape("9999", 1, &[1])])]
    );
}

#[test]
fn numbers_of_different_lengths_are_never_compared() {
    assert!(shapes(&["10,000 20,000 30,000 40,000 50,000 1000 2000 3000 4000 5000"]).is_empty());
}

#[test]
fn a_space_grouped_convention_alone_is_silent() {
    assert!(shapes(&["1 000 2 000 3 000 4 000 5 000 6 000 12 5"]).is_empty());
}

#[test]
fn a_zero_padded_number_among_unpadded_ones_fires() {
    assert_eq!(
        shapes(&["100, 200, 300, 400, 500, 600, 700, 800, 900 and 007"]),
        [(3, vec![shape("999", 9, &[0]), shape("099", 1, &[0])])]
    );
}

#[test]
fn a_chapter_and_verse_is_two_numbers_and_no_four_digit_one() {
    assert!(shapes(&["1000 2000 3000 4000 5000 6000 7000 8000 9000 3:16 12:34"]).is_empty());
}

#[test]
fn a_digit_count_below_the_support_floor_is_silent() {
    assert!(shapes(&["1,000 2,000 3,000 1000"]).is_empty());
}
