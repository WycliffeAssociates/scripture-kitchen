//! A citation is a short sequence of exact strings. Canonical decimal
//! segments below 128 fit in one byte. Leading zeroes remain significant.

use super::{Section, bad};
use crate::Error;

#[derive(Default, Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Scheme {
    #[default]
    Bcv = 1,
    Cts = 2,
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct Key {
    pub section: Section,
    pub path: Vec<String>,
}

impl Key {
    pub fn new(section: Section, path: &[&str]) -> Self {
        Self {
            section,
            path: path.iter().map(|s| s.to_string()).collect(),
        }
    }
    pub(crate) fn bcv(section: Section, book: [u8; 3], number: u32) -> Self {
        Self {
            section,
            path: vec![
                String::from_utf8_lossy(&book).into_owned(),
                number.to_string(),
            ],
        }
    }
    pub(crate) fn encode(&self, out: &mut Vec<u8>, label: Option<&str>) -> Result<(), Error> {
        if self.path.len() > 15 {
            return Err(bad("citation depth"));
        }
        let extra = label.filter(|&s| self.path.last().map(String::as_str) != Some(s));
        if self
            .path
            .iter()
            .map(String::as_str)
            .chain(extra)
            .any(|s| s.len() > 127)
        {
            return Err(bad("citation segment length"));
        }
        out.push(
            self.section as u8
                | ((self.path.len() as u8) << 3)
                | if extra.is_some() { 128 } else { 0 },
        );
        for s in self.path.iter().map(String::as_str).chain(extra) {
            if let Ok(n) = s.parse::<u8>()
                && n < 128
                && n.to_string() == s
            {
                out.push(128 | n);
            } else {
                out.push(s.len() as u8);
                out.extend(s.as_bytes());
            }
        }
        Ok(())
    }

    pub(crate) fn decode(index: &mut &[u8]) -> Result<(Self, Option<String>), Error> {
        let flags = take(index, 1)?[0];
        let section = match flags & 7 {
            0 => Section::Metadata,
            1 => Section::Bible,
            2 => Section::Notes,
            3 => Section::Alignment,
            4 => Section::Text,
            _ => return Err(bad("section")),
        };
        let mut path = vec![];
        for _ in 0..((flags >> 3) & 15) {
            path.push(segment(index)?)
        }
        let label = if flags & 128 != 0 {
            Some(segment(index)?)
        } else {
            path.last().cloned()
        };
        Ok((Self { section, path }, label))
    }

    pub(crate) fn valid(&self, scheme: Scheme) -> bool {
        if self.section == Section::Metadata {
            return self.path.is_empty();
        }
        if self.path.is_empty() || self.path.iter().any(String::is_empty) {
            return false;
        }
        match scheme {
            Scheme::Cts => self.section == Section::Text,
            Scheme::Bcv => {
                self.section != Section::Text
                    && self.path.len() == 2
                    && mise::books::is_book_code(self.path[0].as_bytes())
                    && self.path[1]
                        .parse::<u32>()
                        .is_ok_and(|n| n.to_string() == self.path[1])
            }
        }
    }
}

pub(super) fn take<'a>(bytes: &mut &'a [u8], n: usize) -> Result<&'a [u8], Error> {
    let (head, tail) = bytes
        .split_at_checked(n)
        .ok_or_else(|| bad("short index"))?;
    *bytes = tail;
    Ok(head)
}
fn segment(bytes: &mut &[u8]) -> Result<String, Error> {
    let tag = take(bytes, 1)?[0];
    if tag >= 128 {
        return Ok((tag & 127).to_string());
    }
    std::str::from_utf8(take(bytes, tag as usize)?)
        .map(str::to_owned)
        .map_err(|_| bad("citation UTF-8"))
}
