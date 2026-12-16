//! Slots as USFM.
//!
//! ```text
//! 3:0  (heading)        \c 3
//! 3:1  Title, text      \d \w A Psalm|strong="H4210"\w* …
//!                       \p
//!                       \v 1 \w Lord|strong="H3068"\w*, …
//! 2:46 …, Part('a'), …  \v 46 …
//!                       \v 46a …
//! 4:1  Break, text      \p
//!                       \v 1 …
//! ```

use canon::BookKey;
use usfm_onion::{Names, UsfmWriter};

use crate::places::Place;
use crate::slot::{Entry, Kind, Leaf, Mark, Note, Role, Slot, Word};

/// One book of one text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Book {
    pub code: BookKey,
    /// 1 for the main text, 2 for the second of a book printed in two.
    pub text: u8,
    pub usfm: String,
}

pub(crate) fn book(
    code: BookKey,
    text: u8,
    id: &str,
    label: Option<&str>,
    slots: &[(Place, Slot)],
) -> String {
    let name = canon::book(code).map_or_else(|| code.to_string(), |b| b.english.to_owned());
    let label = label.map(|label| format!(" ({label})")).unwrap_or_default();
    let long = format!("{name}{label}");
    let names = Names {
        h: &name,
        toc1: &long,
        toc2: &name,
        toc3: &code.to_string(),
        mt1: &long,
    };
    let mut pen = Pen::new(UsfmWriter::new_with_id(
        code,
        &format!("{id}{label}"),
        &names,
    ));
    let mut chapter = 0;
    for (place, slot) in slots {
        let Some(entries) = slot.in_text(text) else {
            continue;
        };
        let mut title = Role::Title;
        if place.verse == 0 {
            if place.chapter <= 1 {
                pen.line("ip", &entries, Role::Body);
            } else if !has(&entries, Role::Title) {
                title = Role::Body;
            }
        }
        if place.chapter != chapter {
            chapter = place.chapter;
            pen.chapter(chapter);
        }
        if chapter == 0 {
            pen.line("ip", &entries, title);
            continue;
        }
        pen.line("d", &entries, title);
        pen.line("qa", &entries, Role::Acrostic);
        if place.verse > 0 {
            pen.verses(place.verse, &entries);
        }
        pen.line("cls", &entries, Role::Colophon);
    }
    pen.writer.finish()
}

pub(crate) fn verse(number: u16, slot: &Slot, text: u8) -> Option<String> {
    let mut pen = Pen::new(UsfmWriter::fragment());
    pen.paragraph = true;
    pen.verses(number, &slot.in_text(text)?);
    let usfm = pen.writer.finish();
    let from = usfm.find("\\v ")?;
    Some(usfm[from..].trim_end().to_owned())
}

fn has(entries: &[&Entry], role: Role) -> bool {
    entries.iter().any(|e| e.role == role && e.is_content())
}

/// What is open and what is owed on one level: the line's text, or a note's.
#[derive(Debug, Default)]
struct Level {
    marks: Vec<Mark>,
    /// Text has been written.
    started: bool,
    /// A space is owed before the next text.
    gap: bool,
    /// The word the last text was in.
    word: Option<u32>,
}

/// Writes entries, opening and closing markers as the markup around them changes.
struct Pen {
    writer: UsfmWriter,
    /// Whether a `\p` is open for a verse to go on in.
    paragraph: bool,
    /// A paragraph break is owed before the next verse text.
    broken: bool,
    line: Level,
    note: Option<(Note, Level)>,
}

/// Every marker this crate writes is one onion's table allows where it is written.
const ALLOWED: &str = "a marker the writer allows here";

impl Pen {
    fn new(writer: UsfmWriter) -> Pen {
        Pen {
            writer,
            paragraph: false,
            broken: false,
            line: Level::default(),
            note: None,
        }
    }

    fn chapter(&mut self, number: u16) {
        self.writer.chapter(number.into());
        self.paragraph = false;
    }

    /// The writer has started a paragraph or a verse, which closed everything.
    fn restart(&mut self) {
        self.line = Level::default();
        self.note = None;
    }

    /// Writes the entries in a role as a paragraph, unless there is nothing to write.
    fn line(&mut self, marker: &str, entries: &[&Entry], role: Role) {
        if !has(entries, role) {
            return;
        }
        self.writer.paragraph_as(marker).expect(ALLOWED);
        self.restart();
        self.paragraph = false;
        for entry in entries.iter().filter(|e| e.role == role) {
            self.entry(entry);
        }
    }

    fn paragraph(&mut self) {
        self.writer.paragraph();
        self.restart();
        self.paragraph = true;
        self.broken = false;
    }

    fn verses(&mut self, number: u16, entries: &[&Entry]) {
        let body: Vec<&Entry> = entries
            .iter()
            .copied()
            .filter(|e| e.role == Role::Body)
            .collect();
        for part in body.chunk_by(|_, next| !matches!(next.leaf, Leaf::Part(_))) {
            let text = part.iter().position(|e| e.is_content());
            let lead = &part[..text.unwrap_or(part.len())];
            self.broken |= lead.iter().any(|e| e.leaf == Leaf::Break);
            let designator = match (part.first().map(|e| &e.leaf), text) {
                (Some(Leaf::Part(letter)), _) => format!("{number}{letter}"),
                (_, Some(_)) => number.to_string(),
                _ => continue,
            };
            if self.broken || !self.paragraph {
                self.paragraph();
            }
            self.writer.verse(&designator);
            self.restart();
            for entry in &part[lead.len()..] {
                if entry.leaf == Leaf::Break {
                    self.broken = true;
                    continue;
                }
                if self.broken && entry.is_content() {
                    self.paragraph();
                }
                self.entry(entry);
            }
        }
    }

    fn entry(&mut self, entry: &Entry) {
        let Leaf::Text(text) = &entry.leaf else {
            return;
        };
        if self.note.as_ref().map(|(note, _)| note.id) != entry.note.as_ref().map(|n| n.id)
            && self.note.take().is_some()
        {
            self.writer.end_note();
        }
        let Some(to) = &entry.note else {
            self.line.text(&mut self.writer, &entry.marks, text);
            return;
        };
        if text.trim().is_empty() && self.note.is_none() {
            return;
        }
        let (note, level) = self.note.get_or_insert_with(|| {
            self.line.mark(&mut self.writer, &entry.marks);
            self.line.started = true;
            self.writer
                .note(to.marker, &to.caller, to.part)
                .expect(ALLOWED);
            (to.clone(), Level::default())
        });
        if note.part != to.part && !text.trim().is_empty() {
            level.mark(&mut self.writer, &[]);
            level.space(&mut self.writer);
            self.writer.part(to.part).expect(ALLOWED);
            note.part = to.part;
        }
        level.text(&mut self.writer, &to.marks, text);
    }
}

impl Level {
    /// Writes text inside `marks`, a run of white space as one space.
    fn text(&mut self, writer: &mut UsfmWriter, marks: &[Mark], text: &str) {
        let words: Vec<&str> = text.split_whitespace().collect();
        self.gap |= text.starts_with(char::is_whitespace);
        if words.is_empty() {
            return;
        }
        let word = marks
            .iter()
            .rfind(|m| matches!(m.kind, Kind::Word(_)))
            .map(|m| m.id);
        // Two words with nothing between them are still two words.
        self.gap |= word.is_some() && self.word.is_some() && word != self.word;
        self.mark(writer, marks);
        self.space(writer);
        writer.text(&words.join(" "));
        self.started = true;
        self.word = word;
        self.gap = text.ends_with(char::is_whitespace);
    }

    fn space(&mut self, writer: &mut UsfmWriter) {
        if self.gap && self.started {
            writer.text(" ");
        }
        self.gap = false;
    }

    /// Closes what `marks` doesn't hold and opens what it adds.
    fn mark(&mut self, writer: &mut UsfmWriter, marks: &[Mark]) {
        let same = self
            .marks
            .iter()
            .zip(marks)
            .take_while(|(a, b)| a.id == b.id)
            .count();
        for _ in same..self.marks.len() {
            writer.close();
        }
        if same < marks.len() {
            self.space(writer);
        }
        for mark in &marks[same..] {
            match &mark.kind {
                Kind::Span(marker) => writer.open(marker).expect(ALLOWED),
                Kind::Word(word) => open_word(writer, word),
            }
        }
        self.marks = marks.to_vec();
    }
}

/// `\w …|lemma="αρχη" strong="G746" x-morph="N1-DSF"\w*`.
fn open_word(writer: &mut UsfmWriter, word: &Word) {
    let strong = (!word.strong.is_empty()).then(|| word.strong.join(","));
    let attributes: Vec<(&str, &str)> = [
        ("lemma", &word.lemma),
        ("strong", &strong),
        ("x-morph", &word.morph),
    ]
    .into_iter()
    .filter_map(|(name, value)| Some((name, value.as_deref()?)))
    .collect();
    writer.open_word(&attributes).expect(ALLOWED);
}
