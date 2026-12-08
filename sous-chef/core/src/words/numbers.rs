//! Number shapes: every number of two or more digits as a template.
//!
//! ```text
//! "1,000"   → "9,999"      "1000"  → "9999"      "007" → "099"
//! "1 000"   → "9 999"      "3:16"  → "16"'s "99" (and a lone 3)
//! "12 5"    → "99" and a lone 5: SpaceInNumber's site, not a shape
//! ```
//!
//! `9` is any decimal digit, `0` a leading zero, and a separator is itself.
//! Rule: rules/number-shapes.md.

use mise::unicode::Class;
use mise::words::class_of;
use rustc_hash::FxHashMap;

/// The longest template kept, in scalars: a project member's limit.
pub const TEMPLATE_MAX: usize = crate::corpus::PROJECT_MEMBER_ATOMS;

/// One open number: the template so far and the group being read.
#[derive(Default)]
struct Open {
    template: String,
    digits: u32,
    /// The current group's digits, and whether its first is a zero.
    group: u32,
    group_zero: bool,
    /// Where the current group starts in `template`.
    group_at: usize,
    /// The separator read after the last group, not yet followed by a digit.
    pending: Option<char>,
    /// The current group follows a space, so it must be three long.
    spaced: bool,
}

/// The scan's number state and the shapes it found.
#[derive(Default)]
pub(super) struct Numbers {
    open: Option<Open>,
    pub(super) shapes: FxHashMap<String, u32>,
}

impl Numbers {
    #[inline]
    pub(super) fn step(&mut self, scalar: char, class: Class) {
        if class.is_decimal_digit() {
            self.digit(scalar);
        } else if self.open.is_some() {
            let open = self.open.as_mut().expect("just checked");
            if open.pending.is_none() && is_separator(scalar, class) {
                self.end_group();
                if let Some(open) = self.open.as_mut() {
                    open.pending = Some(scalar);
                }
            } else {
                self.close();
            }
        }
    }

    fn digit(&mut self, scalar: char) {
        let zero = is_zero(scalar);
        let open = self.open.get_or_insert_with(Open::default);
        if let Some(separator) = open.pending.take() {
            open.spaced = class_of(separator).is_whitespace();
            open.template.push(separator);
            open.group = 0;
        }
        if open.group == 0 {
            open.group_at = open.template.len();
            open.group_zero = zero;
        }
        open.template
            .push(if open.digits == 0 && zero { '0' } else { '9' });
        open.digits += 1;
        open.group += 1;
    }

    /// A group after a space that is not three long was never part of the
    /// number before it: that number ends at the space and this one starts.
    fn end_group(&mut self) {
        let Some(open) = self.open.as_mut() else {
            return;
        };
        if !open.spaced || open.group == 3 {
            open.spaced = false;
            return;
        }
        let tail = open.group;
        let zero = open.group_zero;
        let mut head = core::mem::take(&mut open.template);
        head.truncate(open.group_at - open.template_separator_len(&head));
        let before = open.digits - tail;
        emit(&mut self.shapes, &head, before);
        let mut template = String::new();
        for at in 0..tail {
            template.push(if at == 0 && zero { '0' } else { '9' });
        }
        *open = Open {
            template,
            digits: tail,
            group: tail,
            group_zero: zero,
            group_at: 0,
            pending: None,
            spaced: false,
        };
    }

    /// Ends the open number; a separator with no digit after it is not part
    /// of it.
    pub(super) fn close(&mut self) {
        self.end_group();
        if let Some(open) = self.open.take() {
            emit(&mut self.shapes, &open.template, open.digits);
        }
    }
}

impl Open {
    /// The separator's bytes just before `group_at`.
    fn template_separator_len(&self, template: &str) -> usize {
        template[..self.group_at]
            .chars()
            .next_back()
            .map_or(0, char::len_utf8)
    }
}

fn emit(shapes: &mut FxHashMap<String, u32>, template: &str, digits: u32) {
    if digits >= 2 && template.chars().count() <= TEMPLATE_MAX {
        *shapes.entry(template.to_string()).or_default() += 1;
    }
}

/// `,` `.` `'` `’` or a space separator; never a line break or a tab.
pub fn is_number_separator(scalar: char) -> bool {
    is_separator(scalar, class_of(scalar))
}

fn is_separator(scalar: char, class: Class) -> bool {
    matches!(scalar, ',' | '.' | '\'' | '\u{2019}')
        || (class.is_whitespace()
            && !class.is_control()
            && !matches!(scalar, '\u{2028}' | '\u{2029}'))
}

/// Whether a decimal digit is zero. Unicode lays every decimal digit out in
/// runs of ten from zero, so the run's start fixes the value.
fn is_zero(scalar: char) -> bool {
    if scalar.is_ascii() {
        return scalar == '0';
    }
    let cp = scalar as u32;
    let mut start = cp;
    while start > 0
        && char::from_u32(start - 1).is_some_and(|before| class_of(before).is_decimal_digit())
    {
        start -= 1;
    }
    (cp - start).is_multiple_of(10)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shapes(text: &str) -> Vec<(String, u32)> {
        let mut numbers = Numbers::default();
        for scalar in text.chars() {
            numbers.step(scalar, class_of(scalar));
        }
        numbers.close();
        let mut out: Vec<(String, u32)> = numbers.shapes.into_iter().collect();
        out.sort();
        out
    }

    fn row(template: &str, count: u32) -> (String, u32) {
        (template.to_string(), count)
    }

    #[test]
    fn a_number_is_its_digit_groups_and_their_separators() {
        assert_eq!(
            shapes("1,000 men, 1000 sheep, 10,000 more and 1\u{a0}000"),
            [
                row("9,999", 1),
                row("99,999", 1),
                row("9999", 1),
                row("9\u{a0}999", 1)
            ]
        );
    }

    #[test]
    fn a_colon_or_a_hyphen_ends_a_number() {
        assert_eq!(shapes("John 3:16 and 1-12"), [row("99", 2)]);
    }

    #[test]
    fn a_leading_zero_is_its_own_placeholder() {
        assert_eq!(shapes("007 and ०७"), [row("09", 1), row("099", 1)]);
    }

    #[test]
    fn a_separator_with_no_digit_after_it_ends_the_number() {
        assert_eq!(shapes("in 12, and 34. Then 56's"), [row("99", 3)]);
    }

    #[test]
    fn a_space_before_a_group_not_three_long_splits_the_number() {
        assert_eq!(shapes("12 5 and 1 000 12"), [row("9 999", 1), row("99", 2)]);
    }
}
