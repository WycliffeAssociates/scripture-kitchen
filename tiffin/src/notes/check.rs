//! What onion's lint can't see in a notes book.
//!
//! ```text
//! \p \v 1 \zitem-s\* … \zitem-e\*            → []
//! \p \v 1 \zitem-s\* …                       → [unpaired \zitem-s]
//! \zitem-s |x-set="StudyNote"\*              → [x-set is not in the vocabulary]
//! \zfoo x                                    → [\zfoo is not in the vocabulary]
//! \p \v 3 … \p \v 2 …                        → [\v 2 does not ascend]
//! \p \v 1-2                                  → [\v 1-2 is a bridge]
//! \p \v 4 \p \v 5 \zitem-s\* …               → [\v 4 has no item]
//! \c 3 \zitem-s\* … \zitem-e\* \p \v 1 …     → []  an item before the first \v is the title's, verse 0
//! \ip … \zitem-s\* …                        → [\zitem-s outside a chapter]
//! ```

use usfm_onion::TokenKind;
use usfm_onion::attributes::{AttrEvent, attrs};

use crate::notes;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// Byte offset of the token at fault.
    pub at: usize,
    pub what: String,
}

pub fn check(usfm: &str) -> Vec<Problem> {
    let parsed = notes::parse(usfm);
    let source = usfm.as_bytes();
    let tokens = &parsed.tokens;
    let vocabulary = notes::markers();
    let mut problems = Vec::new();
    let mut problem = |at: u32, what: String| {
        problems.push(Problem {
            at: at as usize,
            what,
        })
    };
    let mut open: Option<u32> = None;
    let mut chapter = 0u32;
    let mut verse: Option<(u32, u32)> = None;
    let mut verse_items = 0;
    let mut owner: Option<(String, bool)> = None;
    let mut pending: Option<&str> = None;
    for token in tokens {
        let span = &usfm[token.start as usize..token.end() as usize];
        match token.kind() {
            TokenKind::Marker { .. }
            | TokenKind::ClosingMarker { .. }
            | TokenKind::Milestone { .. } => {
                let name = notes::marker_name(span);
                let milestone = matches!(token.kind(), TokenKind::Milestone { .. });
                let base = if milestone {
                    name.trim_end_matches("-s").trim_end_matches("-e")
                } else {
                    name
                };
                if base.starts_with('z') {
                    match vocabulary.iter().find(|m| m.name == base) {
                        None => problem(token.start, format!("\\{name} is not in the vocabulary")),
                        Some(m) if (m.name == "zitem") != milestone => problem(
                            token.start,
                            format!("\\{name} is spelled as the wrong kind"),
                        ),
                        Some(_) => {}
                    }
                }
                let end = matches!(token.kind(), TokenKind::Milestone { end: true });
                owner = Some((name.to_owned(), end));
                if milestone && base == "zitem" {
                    match (end, open) {
                        (false, Some(at)) => problem(at, "unpaired \\zitem-s".into()),
                        (true, None) => problem(token.start, "unpaired \\zitem-e".into()),
                        _ => {}
                    }
                    if end {
                        open = None;
                    } else {
                        open = Some(token.start);
                        if verse.is_none() && chapter == 0 {
                            problem(token.start, "\\zitem-s outside a chapter".into());
                        }
                        verse_items += 1;
                    }
                }
                if matches!(token.kind(), TokenKind::Marker { .. }) && (name == "c" || name == "v")
                {
                    if let Some(at) = open.take() {
                        problem(at, "unpaired \\zitem-s".into());
                    }
                    close_verse(verse, verse_items, &mut problem);
                    verse_items = 0;
                    pending = Some(if name == "c" { "c" } else { "v" });
                    if name == "c" {
                        verse = None;
                    }
                }
            }
            TokenKind::Designator => {
                let number = span.trim();
                match pending.take() {
                    Some("c") => match number.parse::<u32>() {
                        Ok(n) if n > chapter => chapter = n,
                        _ => problem(token.start, format!("\\c {number} does not ascend")),
                    },
                    Some(_) => {
                        let previous = verse.map_or(0, |(_, n)| n);
                        match number.parse::<u32>() {
                            Ok(n) if n > previous || (n == 0 && verse.is_none()) => {
                                verse = Some((token.start, n))
                            }
                            Ok(n) => {
                                problem(token.start, format!("\\v {n} does not ascend"));
                                verse = Some((token.start, n));
                            }
                            Err(_) => {
                                problem(token.start, format!("\\v {number} is a bridge"));
                                verse = Some((token.start, previous + 1));
                            }
                        }
                    }
                    None => {}
                }
            }
            TokenKind::AttrList => {
                let Some((name, end)) = &owner else { continue };
                for event in attrs(source, token) {
                    let AttrEvent::Attr(attr) = event else {
                        continue;
                    };
                    let key = String::from_utf8_lossy(attr.name);
                    let allowed = name.starts_with("zitem")
                        && !end
                        && vocabulary
                            .iter()
                            .any(|m| m.name == "zitem" && m.attributes.iter().any(|a| *a == key));
                    if (key.starts_with("x-") || name.starts_with("zitem")) && !allowed {
                        problem(
                            attr.name_span.start,
                            format!("{key} on \\{name} is not in the vocabulary"),
                        );
                    }
                }
            }
            _ => {}
        }
    }
    if let Some(at) = open {
        problem(at, "unpaired \\zitem-s".into());
    }
    close_verse(verse, verse_items, &mut problem);
    problems
}

fn close_verse(verse: Option<(u32, u32)>, items: u32, problem: &mut dyn FnMut(u32, String)) {
    if let Some((at, n)) = verse
        && items == 0
    {
        problem(at, format!("\\v {n} has no item"));
    }
}
