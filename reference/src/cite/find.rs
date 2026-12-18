//! Citations in running prose, each with its byte range.
//!
//! ```text
//! "see Rom 1:1, cf. 2 Tim 1:1-2"   -> Rom 1:1 | 2 Tim 1:1-2
//! "Rom 1:1, 5; 2:3"                -> one: ROM 1:1, ROM 1:5, ROM 2:3
//! "Acts 2 and Rom. 8:28ff."        -> Acts 2 | Rom. 8:28
//! "I will mark 2 items"            -> none
//! "Numbers 3 and 4 were missing"   -> none; "in Numbers 3 and 4" -> Numbers 3
//! ```
//!
//! The rules, and what each costs: `find.md`.

use std::collections::BTreeMap;
use std::ops::Range;

use super::{Catalogue, Cited, read_items, tokenize};
use crate::{Address, BookKey, Reference};

/// English words first: opening a sentence, a bare chapter after one is prose.
const WORDS: [&str; 6] = ["job", "judges", "mark", "numbers", "song", "wisdom"];
/// Codes that are words when not in capitals: `Act 2`, `Sir 5`.
const CODE_WORDS: [&str; 3] = ["act", "pro", "sir"];
/// Abbreviations whose period ends no sentence.
const LEADS: [&str; 8] = ["cf", "e.g", "i.e", "viz", "vs", "esp", "ff", "v"];

/// Every citation in running prose, in order, with the bytes it covers.
///
/// Books are the catalogue's whole names, never prefixes, so `assumed` is
/// always empty. Markup is prose here: a caller skips its own code and links.
/// Many short texts: build one [`Finder`] and call [`Finder::find`].
pub fn find_citations(text: &str, catalogue: &Catalogue) -> Vec<(Range<usize>, Cited)> {
    Finder::new(catalogue).find(text)
}

/// [`find_citations`] with the catalogue's names indexed once.
pub struct Finder<'c> {
    names: Names<'c>,
}

impl<'c> Finder<'c> {
    pub fn new(catalogue: &'c Catalogue) -> Finder<'c> {
        Finder {
            names: Names::new(catalogue),
        }
    }

    pub fn find(&self, text: &str) -> Vec<(Range<usize>, Cited)> {
        let names = &self.names;
        let mut out = Vec::new();
        let mut at = 0;
        while let Some(c) = text[at..].chars().next() {
            if c.is_alphanumeric()
                && starts_word(&text[..at])
                && let Some(head) = names.head(text, at)
                && let Some((end, refs)) = names.numbers(text, &head)
            {
                out.push((
                    at..end,
                    Cited {
                        refs,
                        assumed: Vec::new(),
                    },
                ));
                at = end;
                continue;
            }
            at += c.len_utf8();
        }
        out
    }
}

/// A book's name with a number after it.
struct Head {
    book: BookKey,
    /// Where the first number starts.
    numbers: usize,
    /// The name can't carry a bare chapter here: `Act 2`, `John. 3`.
    needs_verse: bool,
    /// A word first, opening a sentence: a bare chapter must end the phrase.
    doubtful: bool,
}

struct Names<'c> {
    books: BTreeMap<&'c str, BookKey>,
    /// Words in the longest name.
    longest: usize,
}

impl<'c> Names<'c> {
    fn new(catalogue: &'c Catalogue) -> Names<'c> {
        let mut books = BTreeMap::new();
        let mut longest = 0;
        for (book, names) in &catalogue.books {
            if !catalogue.offers(*book) {
                continue;
            }
            for name in names {
                books.entry(name.as_str()).or_insert(*book);
                longest = longest.max(name.split(' ').count());
            }
        }
        Names { books, longest }
    }

    /// The name starting at `at`, if a number follows it.
    fn head(&self, text: &str, at: usize) -> Option<Head> {
        let first = text[at..].chars().next()?;
        let numbered = first.is_ascii_digit();
        // `3:1 Sam 2`: the 1 is a verse.
        if numbered && after_number(text, at) {
            return None;
        }
        let mut name = String::new();
        let mut words = 0;
        let mut dotted;
        let mut next = at;
        loop {
            let rest = &text[next..];
            let word = &rest[..rest.find(|c| !in_word(c)).unwrap_or(rest.len())];
            let lone_digit = words == 0 && word.len() == 1 && numbered;
            if word.is_empty() || (word.starts_with(|c: char| c.is_ascii_digit()) && words > 0) {
                return None;
            }
            let letter = word.chars().find(|c| c.is_alphabetic());
            if name.chars().all(|c| !c.is_alphabetic()) && letter.is_some_and(char::is_lowercase) {
                return None;
            }
            if letter.is_none() && !lone_digit {
                return None;
            }
            let bare = word.trim_end_matches('.');
            dotted = bare.len() < word.len();
            if words > 0 {
                name.push(' ');
            }
            name.push_str(bare);
            words += 1;
            let after = next + word.len();
            let gap = blank(&text[after..]);
            if gap == 0 {
                return None;
            }
            next = after + gap;
            if !lone_digit && text[next..].starts_with(|c: char| c.is_ascii_digit()) {
                break;
            }
            // A book's number may stand apart from its name.
            if words >= self.longest + usize::from(numbered) {
                return None;
            }
        }
        let folded = canon::fold(&name);
        let book = *self.books.get(folded.as_str())?;
        let code = book.to_string();
        let is_code = name == code;
        // SBL's `Pss` is Psalms; the code is the Psalms of Solomon.
        if !is_code && folded == "pss" && code == "PSS" {
            return None;
        }
        let initials = name.len() == 2 && name.bytes().all(|b| b.is_ascii_uppercase());
        let whole = canon::book(book).is_some_and(|row| canon::fold(row.english) == folded);
        Some(Head {
            book,
            numbers: next,
            needs_verse: !is_code
                && (initials || CODE_WORDS.contains(&folded.as_str()) || (dotted && whole)),
            doubtful: WORDS.contains(&folded.as_str()) && opens_sentence(text, at),
        })
    }

    /// The numbers after a name, as far as they read, and where they end.
    fn numbers(&self, text: &str, head: &Head) -> Option<(usize, Vec<Reference>)> {
        let (first, mut end, mut refs) = self.item(text, head, head.numbers, head.numbers)?;
        let mut has_verse = first.has_verse;
        if !has_verse {
            let rest = &text[end..];
            let rest = &rest[blank(rest)..];
            let stops =
                rest.is_empty() || rest.starts_with(['\n', '\r', '.', ';', '!', '?', ')', ']']);
            if head.needs_verse
                || (head.doubtful && !stops)
                || !plausible(refs.last()?)
                || thousands(&text[end..], head.book)
            {
                return None;
            }
        }
        // Where the group since the last `;` starts: its commas share a chapter.
        let mut group = head.numbers;
        let mut earlier: Vec<Reference> = Vec::new();
        let mut done = first.done;
        while !done {
            let Some(separator @ (',' | ';')) = text[end..].chars().next() else {
                break;
            };
            let next = end + 1 + blank(&text[end + 1..]);
            if self.head(text, next).is_some() {
                break;
            }
            let from = if separator == ';' { next } else { group };
            let Some((item, item_end, read)) = self.item(text, head, from, next) else {
                break;
            };
            let is_verse = item.has_verse || (separator == ',' && has_verse);
            if !is_verse && !(read.last().is_some_and(plausible) && ends_number(&text[item_end..]))
            {
                break;
            }
            if separator == ';' {
                earlier.append(&mut refs);
                group = next;
            }
            has_verse = is_verse;
            refs = read;
            end = item_end;
            done = item.done;
        }
        earlier.append(&mut refs);
        Some((end, earlier))
    }

    /// The item at `at`, read with its group from `group`. A range whose end
    /// doesn't read is its start.
    fn item(
        &self,
        text: &str,
        head: &Head,
        group: usize,
        at: usize,
    ) -> Option<(Item, usize, Vec<Reference>)> {
        let start = number(text, at)?;
        let read = |end: usize| {
            let mut refs = Vec::new();
            read_items(head.book, &tokenize(&text[group..end]).ok()?, &mut refs).ok()?;
            (end > at && !refs.iter().any(|r| r.address == Address::Intro)).then_some(refs)
        };
        let dash = text[start.end..]
            .chars()
            .next()
            .filter(|c| !start.done && matches!(c, '-' | '–'));
        if let Some(dash) = dash {
            let to = start.end + dash.len_utf8();
            if self.head(text, to).is_none()
                && let Some(item) = number(text, to)
                && let Some(refs) = read(item.end)
                && (start.has_verse || item.has_verse || refs.last().is_some_and(plausible))
            {
                let has_verse = start.has_verse || item.has_verse;
                return Some((Item { has_verse, ..item }, item.end, refs));
            }
        }
        read(start.end).map(|refs| (start, start.end, refs))
    }
}

#[derive(Debug, Clone, Copy)]
struct Item {
    end: usize,
    has_verse: bool,
    /// `f` or `ff` closed it: nothing continues.
    done: bool,
}

/// `3`, `3:16`, `3.16`, `3:16a`, and `3:16ff` less its `ff`; `None` when the
/// number runs into something else: `3rd`, `3%`, `3/4`, `3:16:20`.
fn number(text: &str, at: usize) -> Option<Item> {
    let digits = |at: usize| {
        let count = text[at..].bytes().take_while(u8::is_ascii_digit).count();
        (count > 0).then_some(at + count)
    };
    let mut end = digits(at)?;
    let mut has_verse = false;
    if text[end..].starts_with([':', '.'])
        && let Some(verse) = digits(end + 1)
    {
        end = verse;
        has_verse = true;
    }
    let rest = &text[end..];
    let letters = &rest[..rest
        .find(|c: char| !c.is_alphanumeric())
        .unwrap_or(rest.len())];
    let done = matches!(letters, "f" | "ff");
    let after = end + letters.len();
    if letters.chars().count() > 1 && !done {
        return None;
    }
    let mut next = text[after..].chars();
    let runs_on = match next.next() {
        Some('%') => true,
        Some('_') => next.next().is_some_and(char::is_alphanumeric),
        Some(':' | '/' | '.') => next.next().is_some_and(|c| c.is_ascii_digit()),
        _ => false,
    };
    (!runs_on).then_some(Item {
        end: if done { end } else { after },
        has_verse,
        done,
    })
}

/// A character a book's name can hold. Beyond ASCII, anything but spaces and
/// punctuation, so a script's combining signs stay in their word.
fn in_word(c: char) -> bool {
    match c {
        '.' | '-' | '\'' | '’' | '_' => true,
        _ if c.is_ascii() => c.is_ascii_alphanumeric(),
        '\u{A0}'..='\u{BF}'
        | '\u{2000}'..='\u{206F}'
        | '\u{3000}'..='\u{303F}'
        | '\u{0964}'
        | '\u{0965}'
        | '\u{060C}'
        | '\u{061B}'
        | '\u{FF01}'..='\u{FF0F}' => false,
        _ => !c.is_whitespace(),
    }
}

/// Whether a word can start after `before`: a mark inside a word doesn't end
/// it (`non-Mark`), one opening a word does (`'Mark`, `_Mark`), and so does a
/// number's dash (`Rom 5-2 Cor 3`).
fn starts_word(before: &str) -> bool {
    if let Some(before) = before.strip_suffix('-')
        && before.ends_with(|c: char| c.is_ascii_digit())
    {
        return true;
    }
    let marks = ['.', '-', '\'', '’', '_'];
    let last = |text: &str| text.chars().next_back().is_some_and(in_word);
    !last(before.trim_end_matches(marks))
}

/// Bytes of space up to a word on this line; a tab is a table's next column.
fn blank(text: &str) -> usize {
    text.find(|c: char| !c.is_whitespace() || matches!(c, '\n' | '\r' | '\t'))
        .unwrap_or(text.len())
}

fn after_number(text: &str, at: usize) -> bool {
    let mut before = text[..at].chars().rev();
    matches!(before.next(), Some(':' | '.')) && before.next().is_some_and(|c| c.is_ascii_digit())
}

/// Whether some scheme has a bare number's chapters, or, in a one-chapter
/// book, its verses.
fn plausible(reference: &Reference) -> bool {
    let most = |count: &dyn Fn(&canon::Scheme) -> Option<u16>| {
        canon::schemes().iter().filter_map(count).max()
    };
    let (last, limit) = match reference.address {
        Address::Chapters { to, .. } => (to, most(&|s| s.chapters(reference.book))),
        Address::Verses { to, .. } => (
            to.verse,
            most(&|s| s.last_verse(reference.book, to.chapter)),
        ),
        Address::Book | Address::Intro => return false,
    };
    limit.is_none_or(|limit| last <= limit)
}

/// `,000` after a chapter: `Acts 2,000`, though `Ps 119,120` is a list.
fn thousands(rest: &str, book: BookKey) -> bool {
    let Some(rest) = rest.strip_prefix(',') else {
        return false;
    };
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    digits == 3
        && rest[..3].parse().is_ok_and(|n: u16| {
            n == 0
                || !plausible(&Reference {
                    book,
                    address: Address::Chapters { from: n, to: n },
                })
        })
}

/// Whether a number is a list's, not a count's: no word follows, or `and`/`or`.
fn ends_number(rest: &str) -> bool {
    let rest = &rest[blank(rest)..];
    let word = &rest[..rest
        .find(|c: char| !c.is_alphabetic())
        .unwrap_or(rest.len())];
    matches!(word, "" | "and" | "or")
}

/// Whether `at` is where a sentence starts: after `.`, `!`, `?` or `:`, or
/// with nothing but marks (a bullet, a quote) before it on its line.
fn opens_sentence(text: &str, at: usize) -> bool {
    let line = text[..at].rfind('\n').map_or(0, |newline| newline + 1);
    let before = &text[line..at];
    if !before.contains(char::is_alphanumeric) {
        return true;
    }
    let before = before.trim_end_matches(|c: char| {
        c.is_whitespace() || matches!(c, '"' | '\'' | '“' | '‘' | '(' | '[' | '*')
    });
    if let Some(before) = before.strip_suffix('.') {
        let start = before
            .rfind(|c: char| !(c.is_alphanumeric() || c == '.'))
            .map_or(0, |at| {
                at + before[at..].chars().next().map_or(0, char::len_utf8)
            });
        return !LEADS.contains(&before[start..].to_lowercase().as_str());
    }
    before.ends_with(['!', '?', ':'])
}
