//! Sous's reading of a scalar: the G2 neighbour pools and the grapheme-safe
//! atom rule, over `mise::unicode`'s classification bits.
//!
//! ```text
//! pool_of('\u{964}')                        → Terminal   // danda
//! atoms::widen_to_atoms("qx\u{0301}", 2..4)  → 1..4       // the mark keeps its base
//! ```
//!
//! The bits themselves — `Class`, `class_of`, the two index paths — are
//! `mise::unicode`, the leaf both engines share. What stays here is what only
//! Sous means: the charter's pools, invariant 6's atoms, and the pinned-UCD
//! drift gates over both halves. Bit table, generator, index paths, and gates:
//! README.md.

pub mod atoms;
mod pools;
#[cfg(test)]
mod tests;

/// The classifier itself, re-exported: `substrate::is_nonletter`, `atoms`, and
/// `pool_of` all speak in `Class`, so a caller of those needs the type and the
/// lookup without reaching past sous-core for them. Everything else the
/// classifier owns — the bits, `is_glue`, the two index paths — is
/// `mise::unicode` and only there.
pub use mise::unicode::{Class, class_of};

/// The G2 neighbour category of one scalar: eight pools, first match wins.
///
/// ```text
/// pool_of('\u{ab}')   → Quote      // «, a Quotation_Mark before it is Pi
/// pool_of('\u{964}')  → Terminal   // danda, Sentence_Terminal
/// pool_of('\u{60c}')  → Separator  // Arabic comma, Terminal_Punctuation only
/// pool_of('\u{2212}') → Dash       // MINUS SIGN is Sm, and a Dash first
/// ```
///
/// The precedence is `Quotation_Mark` → [`Pool::Quote`]; GC `Ps | Pe | Pi |
/// Pf` → [`Pool::Bracket`]; `Dash` → [`Pool::Dash`]; `Sentence_Terminal` →
/// [`Pool::Terminal`]; `Terminal_Punctuation` → [`Pool::Separator`]; `Nd` →
/// [`Pool::Digit`]; the `SYMBOL` bit → [`Pool::Symbol`]; else [`Pool::Other`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Pool {
    Quote = 0,
    Bracket = 1,
    Dash = 2,
    Terminal = 3,
    Separator = 4,
    /// A digit is not a run atom, so this never occurs as an in-run
    /// neighbour. It is here so `pool_of` is total over every scalar.
    Digit = 5,
    Symbol = 6,
    Other = 7,
}

impl Pool {
    pub const ALL: [Self; 8] = [
        Self::Quote,
        Self::Bracket,
        Self::Dash,
        Self::Terminal,
        Self::Separator,
        Self::Digit,
        Self::Symbol,
        Self::Other,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Quote => "Quote",
            Self::Bracket => "Bracket",
            Self::Dash => "Dash",
            Self::Terminal => "Terminal",
            Self::Separator => "Separator",
            Self::Digit => "Digit",
            Self::Symbol => "Symbol",
            Self::Other => "Other",
        }
    }

    /// `None` for a discriminant past the table.
    pub const fn from_raw(raw: u8) -> Option<Self> {
        match raw {
            0 => Some(Self::Quote),
            1 => Some(Self::Bracket),
            2 => Some(Self::Dash),
            3 => Some(Self::Terminal),
            4 => Some(Self::Separator),
            5 => Some(Self::Digit),
            6 => Some(Self::Symbol),
            7 => Some(Self::Other),
            _ => None,
        }
    }
}

/// One scalar's pool, off the generated table with two bit shortcuts.
///
/// `Nd` and a bare `S*` need no rows: no scalar carrying one of the four
/// pinned punctuation properties is a digit, so `Digit` may answer before the
/// search, and `Symbol` is the last pool before `Other`, so it answers only
/// where no row claimed the scalar first.
pub fn pool_of(c: char) -> Pool {
    let class = class_of(c);
    if class.is_decimal_digit() {
        return Pool::Digit;
    }
    match pools::POOLS.binary_search_by_key(&(c as u32), |row| row.0) {
        Ok(at) => pools::POOLS[at].1,
        Err(_) if class.is_symbol() => Pool::Symbol,
        Err(_) => Pool::Other,
    }
}

/// Whether a scalar is a bracket that closes: general category `Pe` within
/// [`Pool::Bracket`].
///
/// ```text
/// closes(')')         → true
/// closes('(')         → false
/// closes('\u{300D}')  → false   // 」 is Pe, but pools as a quote
/// ```
pub fn closes(c: char) -> bool {
    pools::CLOSERS.binary_search(&(c as u32)).is_ok()
}

/// A `Bidi_Paired_Bracket` scalar's pair, by position in [`bracket_pair`]'s
/// table, and whether it opens.
///
/// ```text
/// bracket_of('(')         → Some((0, true))
/// bracket_of(')')         → Some((0, false))
/// bracket_of('\u{201C}')  → None    // a quote is no bracket
/// ```
pub fn bracket_of(c: char) -> Option<(u8, bool)> {
    if c.is_ascii() && !matches!(c, '(' | ')' | '[' | ']' | '{' | '}') {
        return None;
    }
    let at = pools::BRACKETS
        .binary_search_by_key(&(c as u32), |row| row.0)
        .ok()?;
    let (_, pair, opens) = pools::BRACKETS[at];
    Some((pair, opens))
}

/// A pair's opener and closer.
pub fn bracket_pair(pair: u8) -> (char, char) {
    let (open, close) = pools::BRACKET_PAIRS[usize::from(pair)];
    (
        char::from_u32(open).expect("a pair is two scalars"),
        char::from_u32(close).expect("a pair is two scalars"),
    )
}

/// Whether a scalar is a quotation mark that does not say whether it opens or
/// closes: general category `Po` within [`Pool::Quote`], where the curly and
/// angle quotes are `Pi`, `Pf`, `Ps` or `Pe`.
///
/// ```text
/// is_directionless_quote('"')        → true
/// is_directionless_quote('\u{FF07}') → true    // fullwidth apostrophe
/// is_directionless_quote('\u{201D}') → false   // ” is Pf
/// ```
pub fn is_directionless_quote(c: char) -> bool {
    pools::DIRECTIONLESS.binary_search(&(c as u32)).is_ok()
}

/// Every directionless quote, ascending; the generated reader carries the same
/// list.
pub fn directionless_quotes() -> &'static [u32] {
    pools::DIRECTIONLESS
}

/// The `confusables.txt` skeleton a punctuation or symbol scalar shares with
/// another, as an id; `None` for a letter, a digit, or a mark nothing else is
/// drawn like.
///
/// ```text
/// lookalike_of('\u{2019}') == lookalike_of('\'')      // ’ and '
/// lookalike_of('\u{201C}') == lookalike_of('"')       // “ and ", both ''
/// lookalike_of('\u{2013}') == lookalike_of('-')       // – and -
/// lookalike_of('\u{2014}') != lookalike_of('\u{2013}')  // — is not –
/// ```
pub fn lookalike_of(c: char) -> Option<u16> {
    let at = pools::LOOKALIKES
        .binary_search_by_key(&(c as u32), |row| row.0)
        .ok()?;
    Some(pools::LOOKALIKES[at].1)
}

/// Two different scalars `confusables.txt` draws alike.
pub fn look_alike(a: char, b: char) -> bool {
    a != b && lookalike_of(a).is_some_and(|skeleton| lookalike_of(b) == Some(skeleton))
}
