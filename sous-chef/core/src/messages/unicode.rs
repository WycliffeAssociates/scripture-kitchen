//! What a scalar is, in the words a message uses: `sous-unicode.ts` and
//! `sous-unicode-names.ts` over the same generated rows, and the
//! `General_Category` tests the TypeScript writes as `\p{…}`.
//!
//! ```text
//! kind_of(0x2014)       → "dash"        kind_of(0x2a) → "other"
//! name_of(0x2013)       → Some("en dash")
//! code_point_of(0x2013) → "U+2013"
//! bracket_pair(')')     → Some("()")
//! ```

use super::tables::{CATEGORIES, CATEGORY_NAMES, KIND_NAMES, KIND_RANGES, NAMES};

/// `kindOf`: one of `MARK_KINDS`, `other` for a scalar no range holds.
pub fn kind_of(scalar: u32) -> &'static str {
    let at = KIND_RANGES.binary_search_by(|&(lo, hi, _)| {
        if scalar < lo {
            std::cmp::Ordering::Greater
        } else if scalar > hi {
            std::cmp::Ordering::Less
        } else {
            std::cmp::Ordering::Equal
        }
    });
    at.map_or("other", |at| KIND_NAMES[usize::from(KIND_RANGES[at].2)])
}

/// `nameOf`: the lowercased Unicode name of a punctuation mark, symbol,
/// format character, control or separator; `None` for anything else.
pub fn name_of(scalar: u32) -> Option<&'static str> {
    NAMES
        .binary_search_by_key(&scalar, |row| row.0)
        .ok()
        .map(|at| NAMES[at].1)
}

/// `codePointOf`: `U+` and at least four uppercase hex digits.
pub fn code_point_of(scalar: u32) -> String {
    format!("U+{scalar:04X}")
}

/// `bracketPair`: the pair a bracket belongs to, opener first.
pub fn bracket_pair(c: char) -> Option<String> {
    let (pair, _) = crate::unicode::bracket_of(c)?;
    let (open, close) = crate::unicode::bracket_pair(pair);
    Some([open, close].iter().collect())
}

/// The scalar's two-letter `General_Category`; `Cn` for an unassigned one.
pub(super) fn category(c: char) -> &'static str {
    let scalar = c as u32;
    let at = CATEGORIES.binary_search_by(|&(lo, hi, _)| {
        if scalar < lo {
            std::cmp::Ordering::Greater
        } else if scalar > hi {
            std::cmp::Ordering::Less
        } else {
            std::cmp::Ordering::Equal
        }
    });
    at.map_or("Cn", |at| CATEGORY_NAMES[usize::from(CATEGORIES[at].2)])
}

/// `\p{X}` for a one-letter major class or a two-letter category.
pub(super) fn is(c: char, class: &str) -> bool {
    category(c).starts_with(class)
}

/// `[\p{L}\p{M}\p{N}]`.
pub(super) fn is_word(c: char) -> bool {
    matches!(category(c).as_bytes()[0], b'L' | b'M' | b'N')
}

/// JavaScript's `\s`: `WhiteSpace` and `LineTerminator`, which take U+FEFF
/// and leave out U+0085, unlike `White_Space`.
pub(super) fn is_js_space(c: char) -> bool {
    c == '\u{feff}' || (c != '\u{85}' && c.is_whitespace())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_names_and_codes_read_the_generated_rows() {
        assert_eq!(kind_of(0x27), "quote");
        assert_eq!(kind_of(0x29), "bracket");
        assert_eq!(kind_of(0x2014), "dash");
        assert_eq!(kind_of(0x3f), "sentenceEnd");
        assert_eq!(kind_of(0x2c), "separator");
        assert_eq!(kind_of(0xa9), "symbol");
        assert_eq!(kind_of(0x61), "letter");
        assert_eq!(kind_of(0x2a), "other");
        assert_eq!(name_of(0x2013), Some("en dash"));
        assert_eq!(name_of(0x0), Some("null"));
        assert_eq!(name_of(0xa0), Some("no-break space"));
        assert_eq!(name_of(0x61), None);
        assert_eq!(code_point_of(0x2013), "U+2013");
        assert_eq!(code_point_of(0xa0), "U+00A0");
        assert_eq!(code_point_of(0x1f600), "U+1F600");
        assert_eq!(bracket_pair(')').as_deref(), Some("()"));
        assert_eq!(bracket_pair('\u{300d}'), None);
    }

    #[test]
    fn categories_answer_the_typescript_property_tests() {
        assert_eq!(category('A'), "Lu");
        assert_eq!(category('\u{1c5}'), "Lt");
        assert_eq!(category('\u{301}'), "Mn");
        assert_eq!(category('\u{200c}'), "Cf");
        assert_eq!(category('\u{3000}'), "Zs");
        assert_eq!(category('\u{378}'), "Cn");
        assert!(is('\u{965}', "P"));
        assert!(is_word('\u{1369}'));
        assert!(is_js_space('\u{feff}') && !is_js_space('\u{85}'));
    }
}
