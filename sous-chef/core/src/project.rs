//! Findings about the whole project rather than a place in it.
//!
//! ```text
//! mixed_quotes(en_ulb)
//!   → MixedQuotes { Double, Edge }   '"' 12,046 in 62 books · '”' 5 in 2 · '“' 3 in 2
//!   → MixedQuotes { Single, Inside } ''' 2,933 in 64 books · '’' 2 in LEV, JOS
//! ```
//!
//! Rule: rules/mixed-quotes.md. Wire: codec/README.md, "The project section".

use std::collections::BTreeMap;

use crate::BookIndex;
use crate::substrate::{BookAggregate, Facing, OuterClass, ScalarKey};
use crate::unicode::{Pool, is_directionless_quote, lookalike_of, pool_of};

/// One `confusables.txt` skeleton of quote marks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum QuoteGroup {
    /// `'` and every mark Unicode draws like it: `‘ ’ ‛ ´ ′ ＇ …`
    Single = 0,
    /// `"`, every mark Unicode draws like `''`, and a typed `''`: `“ ” ‟ ″ ＂ …`
    Double = 1,
}

impl QuoteGroup {
    pub const ALL: [Self; 2] = [Self::Single, Self::Double];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Single => "Single",
            Self::Double => "Double",
        }
    }

    /// The group a mark's skeleton puts it in.
    pub fn of(c: char) -> Option<Self> {
        let skeleton = lookalike_of(c)?;
        if Some(skeleton) == lookalike_of('\'') {
            Some(Self::Single)
        } else if Some(skeleton) == lookalike_of('"') {
            Some(Self::Double)
        } else {
            None
        }
    }
}

/// Where a quote mark stands against the word it touches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum QuotePlacement {
    /// A letter on both sides: `don't`, `ng'ombe`.
    Inside = 0,
    /// Anywhere else.
    Edge = 1,
}

impl QuotePlacement {
    pub const ALL: [Self; 2] = [Self::Inside, Self::Edge];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Inside => "Inside",
            Self::Edge => "Edge",
        }
    }
}

/// What a project finding compares; the wire's kind and key bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProjectKey {
    MixedQuotes {
        group: QuoteGroup,
        placement: QuotePlacement,
    },
}

impl ProjectKey {
    pub const KIND_NAMES: [&'static str; 1] = ["MixedQuotes"];

    pub const fn kind(self) -> u8 {
        match self {
            Self::MixedQuotes { .. } => 0,
        }
    }

    pub const fn key(self) -> u8 {
        match self {
            Self::MixedQuotes { group, placement } => (group as u8) << 4 | placement as u8,
        }
    }

    pub fn from_bytes(kind: u8, key: u8) -> Option<Self> {
        match kind {
            0 => Some(Self::MixedQuotes {
                group: *QuoteGroup::ALL.get(usize::from(key >> 4))?,
                placement: *QuotePlacement::ALL.get(usize::from(key & 0x0F))?,
            }),
            _ => None,
        }
    }

    /// How many conventions the members spell: every curly quote of a group
    /// (`‘ ’ ‛`, `“ ” ‟`) is one, since a text that opens with one closes
    /// with another, and every other member is its own.
    pub fn styles(self, members: &[ProjectMember]) -> usize {
        let curly = |atoms: &[char]| matches!(atoms, [one] if pool_of(*one) == Pool::Quote && !is_directionless_quote(*one));
        let curlies = members.iter().filter(|member| curly(&member.atoms)).count();
        members.len() - curlies + usize::from(curlies > 0)
    }

    /// Whether `atoms` may be a member of this finding.
    pub fn admits(self, atoms: &[char]) -> bool {
        match self {
            Self::MixedQuotes { group, .. } => match atoms {
                [one] => QuoteGroup::of(*one) == Some(group),
                ['\'', '\''] => group == QuoteGroup::Double,
                _ => false,
            },
        }
    }
}

/// One of the competing spellings: its scalars, how often, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectMember {
    pub atoms: Box<[char]>,
    pub count: u32,
    /// Ascending, and never empty.
    pub books: Box<[BookIndex]>,
}

/// One fact about the project, with every member it compares: commonest
/// first, a tie by atoms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectFinding {
    pub key: ProjectKey,
    pub members: Box<[ProjectMember]>,
}

const APOSTROPHE: ScalarKey = ScalarKey::of('\'');

/// One finding per group and placement where members of two or more
/// [styles](ProjectKey::styles) occur.
pub fn mixed_quotes(corpus: &[&BookAggregate]) -> Vec<ProjectFinding> {
    let mut seen: BTreeMap<(ProjectKey, Vec<char>), (u64, Vec<BookIndex>)> = BTreeMap::new();
    for (index, book) in corpus.iter().enumerate() {
        let book_index = BookIndex::new(index).expect("a corpus indexes every book");
        for ((key, atoms), count) in book_quotes(book) {
            if count <= 0 {
                continue;
            }
            let entry = seen.entry((key, atoms)).or_default();
            entry.0 += count as u64;
            entry.1.push(book_index);
        }
    }
    let mut out: Vec<ProjectFinding> = Vec::new();
    for ((key, atoms), (count, books)) in seen {
        let member = ProjectMember {
            atoms: atoms.into_boxed_slice(),
            count: u32::try_from(count).unwrap_or(u32::MAX),
            books: books.into_boxed_slice(),
        };
        match out.last_mut() {
            Some(last) if last.key == key => {
                let mut members = core::mem::take(&mut last.members).into_vec();
                members.push(member);
                last.members = members.into_boxed_slice();
            }
            _ => out.push(ProjectFinding {
                key,
                members: Box::new([member]),
            }),
        }
    }
    out.retain(|finding| finding.key.styles(&finding.members) >= 2);
    for finding in &mut out {
        finding
            .members
            .sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.atoms.cmp(&b.atoms)));
    }
    out
}

/// One book's quote marks by group, placement and member.
///
/// A single mark's placement is its pair triple's; a run of exactly two `'`
/// is one `''`, inside a word only when it is the whole run and a letter
/// stands on each side, and its two `'` leave the single count.
fn book_quotes(book: &BookAggregate) -> BTreeMap<(ProjectKey, Vec<char>), i64> {
    let mut out: BTreeMap<(ProjectKey, Vec<char>), i64> = BTreeMap::new();
    for (pair, count) in book.pairs() {
        let Some(scalar) = pair.scalar().scalar() else {
            continue;
        };
        let Some(group) = QuoteGroup::of(scalar) else {
            continue;
        };
        let placement = if pair.prev() == OuterClass::Letter && pair.next() == OuterClass::Letter {
            QuotePlacement::Inside
        } else {
            QuotePlacement::Edge
        };
        *out.entry((ProjectKey::MixedQuotes { group, placement }, vec![scalar]))
            .or_default() += i64::from(*count);
    }
    for (atoms, facing, count) in book.faced_runs() {
        let doubles = atoms
            .chunk_by(|a, b| a == b)
            .filter(|stretch| *stretch == [APOSTROPHE, APOSTROPHE])
            .count();
        if doubles == 0 {
            continue;
        }
        let placement = if atoms.len() == 2 && facing == Some(Facing::Inside) {
            QuotePlacement::Inside
        } else {
            QuotePlacement::Edge
        };
        let count = i64::from(count);
        let doubles = doubles as i64;
        *out.entry((
            ProjectKey::MixedQuotes {
                group: QuoteGroup::Double,
                placement,
            },
            vec!['\'', '\''],
        ))
        .or_default() += doubles * count;
        *out.entry((
            ProjectKey::MixedQuotes {
                group: QuoteGroup::Single,
                placement: QuotePlacement::Edge,
            },
            vec!['\''],
        ))
        .or_default() -= 2 * doubles * count;
    }
    out
}

#[cfg(test)]
mod tests;
