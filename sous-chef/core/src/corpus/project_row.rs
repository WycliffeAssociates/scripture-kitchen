//! Encodes and decodes one project entry behind the terminal section. Layout:
//! codec/README.md.
//!
//! ```text
//! MixedQuotes { Double, Edge }, '"' 4 in [0], '“' 1 in [1]
//!   → 00 · 11 · 02 · 00
//!     04 00 00 00 · 01 · 00 · 01 00 · 22 00 00 00 · 00 00 · 00 00
//!     01 00 00 00 · 01 · 00 · 01 00 · 1c 20 00 00 · 01 00 · 00 00
//! ```

use super::*;
use crate::project::{ProjectFinding, ProjectKey, ProjectMember};

pub(super) fn entry_len(project: &ProjectFinding) -> usize {
    PROJECT_ENTRY_BYTES + project.members.iter().map(member_len).sum::<usize>()
}

fn member_len(member: &ProjectMember) -> usize {
    PROJECT_MEMBER_BYTES + 4 * member.atoms.len() + padded_books(member.books.len())
}

const fn padded_books(books: usize) -> usize {
    (2 * books).div_ceil(SECTION_ALIGNMENT) * SECTION_ALIGNMENT
}

pub(super) fn encode_project(project: &ProjectFinding, out: &mut Vec<u8>) {
    out.push(project.key.kind());
    out.push(project.key.key());
    out.push(project.members.len() as u8);
    out.push(0);
    for member in &project.members {
        out.extend_from_slice(&member.count.to_le_bytes());
        out.push(member.atoms.len() as u8);
        out.push(0);
        out.extend_from_slice(&(member.books.len() as u16).to_le_bytes());
        for atom in &member.atoms {
            out.extend_from_slice(&(*atom as u32).to_le_bytes());
        }
        for book in &member.books {
            out.extend_from_slice(&book.get().to_le_bytes());
        }
        out.resize(
            out.len() + padded_books(member.books.len()) - 2 * member.books.len(),
            0,
        );
    }
}

/// One entry at `at` and where the next begins.
pub(super) fn decode_project(
    bytes: &[u8],
    at: usize,
    entry: usize,
    book_count: usize,
) -> Result<(ProjectFinding, usize), CorpusWireError> {
    let bad = |field| CorpusWireError::InvalidProject { entry, field };
    let take = |from: usize, len: usize| {
        from.checked_add(len)
            .filter(|end| *end <= bytes.len())
            .ok_or(CorpusWireError::InvalidLength {
                actual: bytes.len(),
            })
    };
    let mut cursor = take(at, PROJECT_ENTRY_BYTES)?;
    let key = ProjectKey::from_bytes(
        bytes[at + PROJECT_KIND_OFFSET],
        bytes[at + PROJECT_KEY_OFFSET],
    )
    .ok_or(bad("key"))?;
    if bytes[at + PROJECT_MEMBER_COUNT_OFFSET + 1] != 0 {
        return Err(bad("pad"));
    }
    let count = usize::from(bytes[at + PROJECT_MEMBER_COUNT_OFFSET]);
    let mut members = Vec::with_capacity(count);
    for _ in 0..count {
        let start = cursor;
        cursor = take(cursor, PROJECT_MEMBER_BYTES)?;
        if bytes[start + PROJECT_MEMBER_ATOM_COUNT_OFFSET + 1] != 0 {
            return Err(bad("pad"));
        }
        let atoms = usize::from(bytes[start + PROJECT_MEMBER_ATOM_COUNT_OFFSET]);
        let books = usize::from(u16::from_le_bytes([
            bytes[start + PROJECT_MEMBER_BOOK_COUNT_OFFSET],
            bytes[start + PROJECT_MEMBER_BOOK_COUNT_OFFSET + 1],
        ]));
        let atom_start = cursor;
        cursor = take(cursor, 4 * atoms)?;
        let book_start = cursor;
        cursor = take(cursor, padded_books(books))?;
        let atoms = (0..atoms)
            .map(|index| char::from_u32(read_u32(bytes, atom_start + 4 * index)))
            .collect::<Option<Box<[char]>>>()
            .ok_or(bad("atoms"))?;
        let books: Box<[BookIndex]> = (0..books)
            .map(|index| {
                let at = book_start + 2 * index;
                BookIndex::new(usize::from(u16::from_le_bytes([bytes[at], bytes[at + 1]])))
                    .expect("a u16 is a book index")
            })
            .collect();
        if bytes[book_start + 2 * books.len()..cursor]
            .iter()
            .any(|byte| *byte != 0)
        {
            return Err(bad("pad"));
        }
        members.push(ProjectMember {
            atoms,
            count: read_u32(bytes, start + PROJECT_MEMBER_OCCURRENCES_OFFSET),
            books,
        });
    }
    let project = ProjectFinding {
        key,
        members: members.into_boxed_slice(),
    };
    validate(&project, entry, book_count)?;
    Ok((project, cursor))
}

/// What a typed entry can get wrong on its own; order across entries is
/// [`in_order`]'s.
pub(super) fn validate(
    project: &ProjectFinding,
    entry: usize,
    book_count: usize,
) -> Result<(), CorpusWireError> {
    let bad = |field| CorpusWireError::InvalidProject { entry, field };
    if project.members.len() > usize::from(u8::MAX) || project.key.styles(&project.members) < 2 {
        return Err(bad("members"));
    }
    for member in &project.members {
        if member.atoms.is_empty()
            || member.atoms.len() > PROJECT_MEMBER_ATOMS
            || !project.key.admits(&member.atoms)
        {
            return Err(bad("atoms"));
        }
        if member.count == 0 {
            return Err(bad("count"));
        }
        if member.books.is_empty()
            || member.books.len() > book_count
            || member.books.windows(2).any(|pair| pair[0] >= pair[1])
            || member
                .books
                .last()
                .is_some_and(|book| usize::from(book.get()) >= book_count)
        {
            return Err(bad("books"));
        }
    }
    if project.members.windows(2).any(|pair| {
        (core::cmp::Reverse(pair[0].count), &pair[0].atoms)
            >= (core::cmp::Reverse(pair[1].count), &pair[1].atoms)
    }) {
        return Err(bad("order"));
    }
    Ok(())
}

/// Entries ascend strictly by key, so a key appears once.
pub(super) fn in_order(
    last: Option<ProjectKey>,
    project: &ProjectFinding,
    entry: usize,
) -> Result<(), CorpusWireError> {
    match last {
        Some(last) if last >= project.key => Err(CorpusWireError::InvalidProject {
            entry,
            field: "order",
        }),
        _ => Ok(()),
    }
}
