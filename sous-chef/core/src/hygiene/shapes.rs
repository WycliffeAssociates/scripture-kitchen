use mise::unicode::Class;
use mise::words::{class_of, fold};

use super::HygieneFinding;
use crate::HygieneClass;

/// Lu, or Lt: a letter that folds and is neither case.
fn capital(scalar: char, class: Class) -> bool {
    class.is_uppercase()
        || (class.is_alphabetic() && !class.is_lowercase() && fold(scalar) != scalar)
}

/// Every digit-run and held-Shift finding inside the word `text[from..to]`.
pub(crate) fn in_word(text: &str, from: u32, to: u32, out: &mut Vec<HygieneFinding>) {
    let scalars: Vec<(usize, char, Class)> = text[from as usize..to as usize]
        .char_indices()
        .map(|(at, scalar)| (from as usize + at, scalar, class_of(scalar)))
        .filter(|(_, _, class)| !class.is_glue())
        .collect();
    held_shift(text, &scalars, out);
    digit_runs(text, &scalars, out);
}

fn held_shift(text: &str, scalars: &[(usize, char, Class)], out: &mut Vec<HygieneFinding>) {
    if let [(first, a, a_class), (second, b, b_class), (_, _, c), ..] = *scalars
        && capital(a, a_class)
        && capital(b, b_class)
        && c.is_lowercase()
    {
        out.push(HygieneFinding::sited(
            text,
            HygieneClass::HeldShift,
            first,
            second + b.len_utf8(),
        ));
    }
}

fn digit_runs(text: &str, scalars: &[(usize, char, Class)], out: &mut Vec<HygieneFinding>) {
    let digit = |at: usize| scalars.get(at).is_some_and(|s| s.2.is_decimal_digit());
    let letter = |at: usize| scalars.get(at).is_some_and(|s| s.2.is_alphabetic());
    let mut at = 0;
    while at < scalars.len() {
        if !digit(at) {
            at += 1;
            continue;
        }
        let start = at;
        while digit(at) {
            at += 1;
        }
        let class = if start > 0 && letter(start - 1) && letter(at) {
            HygieneClass::DigitInWord
        } else if start == 0
            && scalars
                .get(at)
                .is_some_and(|&(_, scalar, class)| capital(scalar, class))
            && letter(at + 1)
        {
            HygieneClass::DigitBeforeCapital
        } else {
            continue;
        };
        let (last, scalar, _) = scalars[at - 1];
        out.push(HygieneFinding::sited(
            text,
            class,
            scalars[start].0,
            last + scalar.len_utf8(),
        ));
    }
}

/// The one space scalar `text[from..to]` between two digit runs, when the
/// second run, `digits` long, cannot be a thousands group.
pub(crate) fn space_in_number(
    text: &str,
    from: u32,
    to: u32,
    digits: u32,
) -> Option<HygieneFinding> {
    let mut gap = text[from as usize..to as usize].chars();
    let space = gap.next()?;
    let class = class_of(space);
    (gap.next().is_none()
        && class.is_whitespace()
        && !class.is_control()
        && !matches!(space, '\u{2028}' | '\u{2029}')
        && digits != 3)
        .then(|| {
            HygieneFinding::sited(
                text,
                HygieneClass::SpaceInNumber,
                from as usize,
                to as usize,
            )
        })
}

#[cfg(test)]
mod tests {
    use crate::words::walk::walk;
    use crate::{HygieneClass, Placement, TextRange, Verse, VerseKey};

    fn sites<'a>(text: &'a str, verses: &[Verse]) -> Vec<(HygieneClass, &'a str)> {
        walk(text, verses)
            .hygiene()
            .iter()
            .map(|site| {
                let span = site.span();
                (
                    site.class(),
                    &text[span.from() as usize..span.to() as usize],
                )
            })
            .collect()
    }

    fn fired(text: &str) -> Vec<(HygieneClass, &str)> {
        sites(text, &[])
    }

    fn verse(first: u16, from: u32, to: u32) -> Verse {
        Verse::new(
            VerseKey::new(1, first, first).unwrap(),
            TextRange::new(from, to).unwrap(),
        )
    }

    #[test]
    fn a_digit_between_two_letters_of_a_word_fires_on_the_digits() {
        assert_eq!(
            fired("ukuti temibe3le Elamu0uku na ab12cd"),
            [
                (HygieneClass::DigitInWord, "3"),
                (HygieneClass::DigitInWord, "0"),
                (HygieneClass::DigitInWord, "12"),
            ]
        );
    }

    #[test]
    fn a_digit_at_either_end_of_a_word_is_not_inside_it() {
        assert!(fired("3rd 1st 2e 1er ab12 12 345 a-3").is_empty());
    }

    #[test]
    fn a_superscript_tone_digit_is_glue_and_not_a_digit() {
        assert!(fired("s\u{e1}a\u{b3}o coon\u{b2}\u{b9}la").is_empty());
    }

    #[test]
    fn a_number_run_into_a_capitalized_word_fires_on_the_number() {
        assert_eq!(
            fired("na 7Kwali 33Pa (51Kanshi"),
            [
                (HygieneClass::DigitBeforeCapital, "7"),
                (HygieneClass::DigitBeforeCapital, "33"),
                (HygieneClass::DigitBeforeCapital, "51"),
            ]
        );
    }

    #[test]
    fn a_number_before_a_lowercase_ending_or_a_lone_capital_is_silent() {
        assert!(fired("1st 2e 1er 2nd 3K 4 Kwali").is_empty());
    }

    #[test]
    fn a_number_inside_a_word_before_a_capital_is_a_digit_in_a_word() {
        assert_eq!(fired("a7Kwali"), [(HygieneClass::DigitInWord, "7")]);
    }

    #[test]
    fn a_space_before_a_group_not_three_digits_long_fires_on_the_space() {
        assert_eq!(
            fired("1 23, 12 5, 1 2345, 12\u{a0}5, 12\u{202f}50"),
            [
                (HygieneClass::SpaceInNumber, " "),
                (HygieneClass::SpaceInNumber, " "),
                (HygieneClass::SpaceInNumber, " "),
                (HygieneClass::SpaceInNumber, "\u{a0}"),
                (HygieneClass::SpaceInNumber, "\u{202f}"),
            ]
        );
    }

    #[test]
    fn a_thousands_group_two_spaces_or_a_line_break_is_silent() {
        assert!(fired("1 000, 12 000 000, 12\u{2009}000").is_empty());
        assert!(fired("12  5, 12\n5, 12\t5, 12, 5, 12 5th").is_empty());
    }

    #[test]
    fn two_capitals_then_a_lowercase_letter_fire_on_the_capitals() {
        assert_eq!(
            fired("YAwe MOse ILyo IJsland LOi IGe"),
            [
                (HygieneClass::HeldShift, "YA"),
                (HygieneClass::HeldShift, "MO"),
                (HygieneClass::HeldShift, "IL"),
                (HygieneClass::HeldShift, "IJ"),
                (HygieneClass::HeldShift, "LO"),
                (HygieneClass::HeldShift, "IG"),
            ]
        );
    }

    #[test]
    fn all_caps_title_and_mcdonald_shapes_are_silent() {
        assert!(fired("LORD Lord McDonald MOSes lORd O'NEal \u{5d0}\u{5d1}\u{5d2}").is_empty());
    }

    #[test]
    fn three_capitals_before_a_suffix_and_a_two_capital_word_are_silent() {
        assert!(fired("DILAVAule IESUle LORDs IJ OK").is_empty());
    }

    #[test]
    fn a_held_shift_span_takes_the_mark_riding_the_second_capital() {
        assert_eq!(
            fired("YA\u{301}we"),
            [(HygieneClass::HeldShift, "YA\u{301}")]
        );
    }

    #[test]
    fn a_site_reaching_across_a_verse_edge_is_silent() {
        let text = "na 12 5 Kwa7Kwali";
        let verses = [verse(1, 0, 6), verse(2, 6, 11), verse(3, 11, 17)];
        assert!(sites(text, &verses).is_empty());
        assert_eq!(
            sites("na 7Kwali", &[verse(7, 3, 9)]),
            [(HygieneClass::DigitBeforeCapital, "7")]
        );
    }

    #[test]
    fn each_site_reads_its_placement_from_its_neighbours() {
        let row = walk("ab3cd 7Kwali 12 5 YAwe", &[]);
        let placements: Vec<Placement> = row
            .hygiene()
            .iter()
            .map(|site| site.site().placement())
            .collect();
        assert_eq!(
            placements,
            [
                Placement::BetweenLetters,
                Placement::BesideSpace,
                Placement::Other,
                Placement::BesideSpace,
            ]
        );
    }
}
