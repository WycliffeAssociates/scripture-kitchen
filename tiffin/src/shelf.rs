//! A library in memory: the same reads as [`crate::Library`], no SQLite.
//!
//! ```text
//! let mut shelf = Shelf::new();
//! shelf.add("en_ulb", &Container::read(dir)?, sha)?;                 → Installed { books: [GEN, …] }
//! shelf.add_notes("en_tn", &prepared.notes, sha)?;                   Parts, as install_notes takes them
//! shelf.bible("en_ulb")?.passage_str("MAT 14:13-21; MRK 6:30-44")?   → the same Passage the library gives
//! shelf.notes("en_tn")?.at_str("MAT 14:13-21")?                      → the same Notes
//! shelf.notes("en_tn")?.search("loaves", 20)?                        a scan in book order, not FTS5's rank
//! ```
//!
//! Books are parsed by onion once, at `add`; notes are taken as converted
//! (tiffin-prep converts, the shelf stores). Bytes stay whole: nothing deflates.

use core::ops::Range;
use std::collections::BTreeMap;

use mise::books::{BookKey, canonical_rank};
use reference::Reference;

use crate::notes::{self, Article, Item, Lexeme, Link, Parts, Sense};
use crate::query::Query;
use crate::read::lexicon::{self, Key, LexiconEntry};
use crate::read::notes::{
    Entry, Listing, Note, NotesInstalled, RefKind, bounds, reference, scope_name, scope_of, touches,
};
use crate::read::words::{self, Match, Target, Word};
use crate::read::{self, Book, Installed, Resource, Row, Rows, Shelved, Staged, Verse, verse_text};
use crate::{Container, Error, Passage};

#[derive(Default)]
pub struct Shelf {
    resources: BTreeMap<String, Resource>,
    bibles: BTreeMap<String, BTreeMap<String, Book>>,
    notes: BTreeMap<String, Held>,
}

#[derive(Default)]
struct Held {
    books: Vec<NotesBook>,
    articles: Vec<Article>,
    links: Vec<Link>,
    lexemes: Vec<Lexeme>,
    senses: Vec<Sense>,
}

struct NotesBook {
    book: BookKey,
    usfm: String,
    items: Vec<Item>,
    fields: Vec<Option<String>>,
}

pub struct Bible<'s> {
    resource: &'s Resource,
    books: &'s BTreeMap<String, Book>,
}

pub struct Notes<'s> {
    id: &'s str,
    held: &'s Held,
}

impl Shelf {
    pub fn new() -> Shelf {
        Shelf::default()
    }

    /// A container's USFM books, as [`crate::Library::install`] reads them;
    /// a Bible already under the id is replaced.
    pub fn add(
        &mut self,
        id: &str,
        container: &Container,
        sha256: &str,
    ) -> Result<Installed, Error> {
        let staged = Staged::read(container)?;
        let about = &staged.about;
        let has_notes = self.notes.contains_key(id);
        let resource = self.resource(id);
        let keep = |old: &mut Option<String>, new: Option<String>| {
            if !(has_notes && old.is_some()) {
                *old = new;
            }
        };
        keep(&mut resource.title, about.title.clone());
        keep(&mut resource.language, about.language.clone());
        keep(&mut resource.direction, about.direction.map(str::to_owned));
        keep(&mut resource.copyright, about.copyright.clone());
        resource.versification = about.versification.map(str::to_owned);
        resource.sha256 = sha256.to_owned();
        let installed = Installed {
            books: staged.books.iter().map(|book| book.code).collect(),
            files: staged.files.iter().map(|(path, _)| path.clone()).collect(),
            skipped: staged.skipped,
        };
        let books = staged
            .books
            .into_iter()
            .map(|book| (book.code_str(), book))
            .collect();
        self.bibles.insert(id.to_owned(), books);
        Ok(installed)
    }

    /// Notes, articles and links, checked as [`crate::Library::install_notes`]
    /// checks them; notes already under the id are replaced.
    pub fn add_notes(
        &mut self,
        id: &str,
        parts: &Parts,
        sha256: &str,
    ) -> Result<NotesInstalled, Error> {
        let problems = notes::problems(parts);
        if !problems.is_empty() {
            return Err(Error::Notes(problems));
        }
        let has_bible = self.bibles.contains_key(id);
        let resource = self.resource(id);
        let keep = |old: &mut Option<String>, new: &Option<String>| {
            if !(has_bible && old.is_some()) {
                *old = new.clone();
            }
        };
        keep(&mut resource.title, &parts.title);
        keep(&mut resource.language, &parts.language);
        keep(&mut resource.direction, &parts.direction);
        keep(&mut resource.copyright, &parts.copyright);
        if !has_bible {
            resource.sha256 = sha256.to_owned();
        }
        resource.notes_sha256 = Some(sha256.to_owned());
        let mut books: Vec<NotesBook> = parts
            .books
            .iter()
            .map(|book| NotesBook {
                book: book.book,
                usfm: book.usfm.clone(),
                items: notes::items(&book.usfm),
                fields: book.fields.clone(),
            })
            .collect();
        books.sort_by_key(|book| canonical_rank(book.book));
        let installed = NotesInstalled {
            books: parts.books.iter().map(|b| b.book).collect(),
            items: books.iter().map(|b| b.items.len()).sum(),
            articles: parts.articles.len(),
            links: parts.links.len(),
        };
        self.notes.insert(
            id.to_owned(),
            Held {
                books,
                articles: parts.articles.clone(),
                links: parts.links.clone(),
                lexemes: parts.lexemes.clone(),
                senses: parts.senses.clone(),
            },
        );
        Ok(installed)
    }

    /// Replace both parts together after checking the pack and its contents.
    pub fn add_pack(&mut self, id: &str, bytes: &[u8]) -> Result<(), Error> {
        let data = crate::pack::unpack(bytes)?;
        let sha = crate::sha256(bytes);
        let mut next = Shelf::new();
        if let Some(b) = data.bible {
            next.add(id, &b, &sha)?;
        }
        if data.has_notes {
            next.add_notes(id, &data.parts, &sha)?;
        }
        let r = next.resource(id);
        r.title = data.parts.title;
        r.language = data.parts.language;
        r.direction = data.parts.direction;
        r.copyright = data.parts.copyright;
        r.versification = data.scheme;
        self.bibles.remove(id);
        self.notes.remove(id);
        self.resources.append(&mut next.resources);
        self.bibles.append(&mut next.bibles);
        self.notes.append(&mut next.notes);
        Ok(())
    }

    fn resource(&mut self, id: &str) -> &mut Resource {
        self.resources
            .entry(id.to_owned())
            .or_insert_with(|| Resource {
                id: id.to_owned(),
                title: None,
                language: None,
                direction: None,
                versification: None,
                copyright: None,
                sha256: String::new(),
                notes_sha256: None,
            })
    }

    pub fn resources(&self) -> Vec<Resource> {
        self.resources.values().cloned().collect()
    }

    pub fn bible(&self, id: &str) -> Result<Bible<'_>, Error> {
        let resource = self
            .resources
            .get(id)
            .ok_or_else(|| Error::NoResource(id.to_owned()))?;
        let books = self.bibles.get(id).ok_or_else(|| Error::NoPart {
            id: id.to_owned(),
            part: "bible",
        })?;
        Ok(Bible { resource, books })
    }

    pub fn notes(&self, id: &str) -> Result<Notes<'_>, Error> {
        let (id, _) = self
            .resources
            .get_key_value(id)
            .ok_or_else(|| Error::NoResource(id.to_owned()))?;
        let held = self
            .notes
            .get(id)
            .filter(|held| {
                !(held.books.is_empty() && held.articles.is_empty() && held.links.is_empty())
            })
            .ok_or_else(|| Error::NoPart {
                id: id.clone(),
                part: "notes",
            })?;
        Ok(Notes { id, held })
    }
}

impl Bible<'_> {
    pub fn resource(&self) -> &Resource {
        self.resource
    }

    pub fn passage_str(&self, references: &str) -> Result<Passage, Error> {
        self.passage(&reference::parse(references).map_err(Error::Reference)?)
    }

    pub fn passage(&self, references: &[Reference]) -> Result<Passage, Error> {
        let pieces = references
            .iter()
            .map(|reference| read::piece(self, *reference))
            .collect::<Result<_, _>>()?;
        Ok(Passage { pieces })
    }

    /// The original-language words each verse of the reference aligns or tags.
    pub fn words_at(&self, reference: &Reference) -> Result<Vec<Word>, Error> {
        read::aligned_at(self, *reference)
    }

    pub fn words_at_str(&self, references: &str) -> Result<Vec<Word>, Error> {
        let mut out = Vec::new();
        for reference in reference::parse(references).map_err(Error::Reference)? {
            out.extend(self.words_at(&reference)?);
        }
        Ok(out)
    }

    /// Words with recorded readings, in verse and word order.
    pub fn variants_at(&self, reference: &Reference) -> Result<Vec<Word>, Error> {
        let mut words = self.words_at(reference)?;
        words.retain(|w| w.apparatus.is_some());
        Ok(words)
    }

    /// Readings at a one-based Word::seq within the verse.
    pub fn variants_at_word(
        &self,
        book: reference::BookKey,
        chapter: u16,
        verse: u16,
        seq: u16,
    ) -> Result<Option<crate::Apparatus>, Error> {
        read::variants_at_word(self, book, chapter, verse, seq)
    }

    /// Translation spans with the original text's word order, lexicon glosses
    /// and translation word links resolved against the supplied articles.
    pub fn study_at(
        &self,
        reference: &Reference,
        original: &Bible<'_>,
        lexicon: &Notes<'_>,
        links: &Notes<'_>,
        articles: &Notes<'_>,
    ) -> Result<Vec<crate::WordStudy>, Error> {
        let words = self.words_at(reference)?;
        let source = read::study::original_words(
            reference,
            &words,
            self.resource().versification.as_deref(),
            original.resource().versification.as_deref(),
            |r| original.words_at(r),
        )?;
        read::study::study(
            &words,
            &source,
            &links.links_at(reference)?,
            |w| lexicon.entries_for_in(w, self.resource().versification.as_deref()),
            |key| articles.article(key),
        )
    }

    /// Where a word's targets sit: bytes in the book, UTF-16 in the verse text.
    pub fn targets(&self, word: &Word) -> Result<Vec<Target>, Error> {
        read::targets_of(self, word)
    }

    /// Up to `limit` words a Strong's number or a lemma names, in canon order.
    pub fn concordance(&self, key: &str, limit: u32) -> Result<Vec<Word>, Error> {
        read::concordance(self, key, limit)
    }

    /// The words a twl link's quote names at its verse; `original` the
    /// original-language Bible's words there, when there is one.
    pub fn link_words(&self, link: &Link, original: Option<&[Word]>) -> Result<Vec<Match>, Error> {
        let aligned = self.words_at(&read::verse_of(link))?;
        Ok(words::link_words(link, &aligned, original))
    }

    /// Verses the query names a word of, in canon order (no rank); up to `limit`.
    pub fn search(&self, query: &str, limit: u32) -> Result<Vec<Verse>, Error> {
        let query = Query::parse(query)?;
        let mut books: Vec<&Book> = self.books.values().collect();
        books.sort_by_key(|book| canonical_rank(book.code));
        let mut out = Vec::new();
        if limit == 0 {
            return Ok(out);
        }
        for book in books {
            for place in book.places.iter().filter(|p| p.kind == "verse") {
                let Some(words) = &place.text else { continue };
                if !query.matches(&[words]) {
                    continue;
                }
                let usfm = self.slice(&book.code_str(), place.span.clone())?;
                out.push(Verse {
                    book: book.code,
                    chapter: place.chapter,
                    verse: place.verse.unwrap_or(0),
                    verse_end: place.verse_end.unwrap_or(0),
                    text: verse_text(&usfm),
                    usfm,
                });
                if out.len() >= limit as usize {
                    return Ok(out);
                }
            }
        }
        Ok(out)
    }
}

impl Shelved for Bible<'_> {
    fn sha256(&self) -> &str {
        &self.resource.sha256
    }

    fn book(&self, code: &str) -> Result<Option<(String, u32)>, Error> {
        Ok(self
            .books
            .get(code)
            .map(|book| (book.path.clone(), book.bytes.len() as u32)))
    }

    fn rows(&self, code: &str, rows: Rows) -> Result<Vec<Row>, Error> {
        let Some(book) = self.books.get(code) else {
            return Ok(Vec::new());
        };
        let mut found: Vec<Row> = book
            .places
            .iter()
            .map(|place| place.row())
            .filter(|row| rows.keeps(row))
            .collect();
        found.sort_by_key(|row| row.opening);
        Ok(found)
    }

    fn last_verse(&self, code: &str, chapter: u16) -> Result<u16, Error> {
        Ok(self.books.get(code).map_or(0, |book| {
            book.places
                .iter()
                .filter(|p| p.chapter == chapter)
                .filter_map(|p| p.verse_end)
                .max()
                .unwrap_or(0)
        }))
    }

    fn slice(&self, code: &str, bytes: Range<u32>) -> Result<String, Error> {
        let Some(book) = self.books.get(code) else {
            return Ok(String::new());
        };
        let range = bytes.start as usize..(bytes.end as usize).min(book.bytes.len());
        String::from_utf8(book.bytes[range].to_vec()).map_err(|_| Error::NotUtf8(book.path.clone()))
    }

    fn word_verses(&self, token: &str) -> Result<Vec<(String, Row)>, Error> {
        Ok(self
            .books
            .iter()
            .flat_map(|(code, book)| {
                book.places
                    .iter()
                    .filter(|place| {
                        place
                            .words
                            .as_deref()
                            .is_some_and(|words| words.split(' ').any(|t| t == token))
                    })
                    .map(|place| (code.clone(), place.row()))
            })
            .collect())
    }
}

impl Notes<'_> {
    pub fn id(&self) -> &str {
        self.id
    }

    fn note(book: &NotesBook, at: usize) -> Note {
        let item = &book.items[at];
        let to = item.to.unwrap_or((item.chapter, item.verse));
        Note {
            book: book.book,
            scope: item.scope,
            chapter: item.chapter,
            verse: item.verse,
            to: (to > (item.chapter, item.verse)).then_some(to),
            id: item.id.clone(),
            quote: item.quote.clone(),
            occurrence: item.occurrence.clone(),
            support: item.support.clone(),
            heading: item.heading.clone(),
            fields: book.fields.get(at).cloned().flatten(),
            usfm: book.usfm[item.body.clone()].to_owned(),
        }
    }

    /// The same notes [`crate::Notes::at`] gives, in book order.
    pub fn at(&self, reference: &Reference) -> Result<Vec<Note>, Error> {
        let Some(book) = self.held.books.iter().find(|b| b.book == reference.book) else {
            return Ok(Vec::new());
        };
        Ok((0..book.items.len())
            .filter(|&at| {
                let item = &book.items[at];
                let from = (item.chapter, item.verse);
                let scope = scope_name(item.scope, item.verse);
                touches(reference, scope, from, item.to.unwrap_or(from))
            })
            .map(|at| Notes::note(book, at))
            .collect())
    }

    pub fn at_str(&self, references: &str) -> Result<Vec<Note>, Error> {
        let mut out = Vec::new();
        for reference in reference::parse(references).map_err(Error::Reference)? {
            out.extend(self.at(&reference)?);
        }
        Ok(out)
    }

    pub fn contents(&self) -> Result<Vec<Entry>, Error> {
        let mut out = Vec::new();
        for book in &self.held.books {
            let mut counts: BTreeMap<(u16, u8, u16), u32> = BTreeMap::new();
            for item in &book.items {
                let place = match scope_name(item.scope, item.verse) {
                    "intro" => 0,
                    "chapter" => 1,
                    _ => 2,
                };
                *counts.entry((item.chapter, place, item.verse)).or_default() += 1;
            }
            out.extend(
                counts
                    .into_iter()
                    .map(|((chapter, place, verse), notes)| Entry {
                        book: book.book,
                        scope: scope_of(["intro", "chapter", "verse"][usize::from(place)]),
                        chapter,
                        verse,
                        notes,
                    }),
            );
        }
        Ok(out)
    }

    /// Notes whose heading or body the query names a word of, in book order
    /// (no rank); up to `limit`.
    pub fn search(&self, query: &str, limit: u32) -> Result<Vec<Note>, Error> {
        let query = Query::parse(query)?;
        let mut out = Vec::new();
        if limit == 0 {
            return Ok(out);
        }
        for book in &self.held.books {
            for at in 0..book.items.len() {
                let note = Notes::note(book, at);
                if query.matches(&[note.heading.as_deref().unwrap_or(""), &note.text()]) {
                    out.push(note);
                    if out.len() >= limit as usize {
                        return Ok(out);
                    }
                }
            }
        }
        Ok(out)
    }

    /// The article as the library reads it back: refs normalised through their bounds.
    pub fn article(&self, key: &str) -> Result<Option<Article>, Error> {
        let normal = |refs: &[Reference]| -> Vec<Reference> {
            refs.iter()
                .filter_map(|r| bounds(r).map(|(from, to)| reference(r.book, from, to)))
                .collect()
        };
        Ok(self
            .held
            .articles
            .iter()
            .find(|a| a.key == key)
            .map(|a| Article {
                refs: normal(&a.refs),
                further: normal(&a.further),
                ..a.clone()
            }))
    }

    pub fn articles(&self) -> Result<Vec<(String, String)>, Error> {
        let mut out: Vec<(String, String)> = self
            .held
            .articles
            .iter()
            .map(|a| (a.key.clone(), a.title.clone()))
            .collect();
        out.sort_by(|a, b| (&a.1, &a.0).cmp(&(&b.1, &b.0)));
        Ok(out)
    }

    pub fn articles_at(&self, reference: &Reference) -> Result<Vec<Listing>, Error> {
        let Some((from, to)) = bounds(reference) else {
            return Ok(Vec::new());
        };
        let touching = |refs: &[Reference]| {
            refs.iter().any(|r| {
                r.book == reference.book
                    && bounds(r).is_some_and(|(low, high)| low <= to && high >= from)
            })
        };
        let mut out: Vec<Listing> = self
            .held
            .articles
            .iter()
            .filter_map(|a| {
                let kind = if touching(&a.refs) {
                    RefKind::Refs
                } else if touching(&a.further) {
                    RefKind::Further
                } else {
                    return None;
                };
                Some(Listing {
                    key: a.key.clone(),
                    title: a.title.clone(),
                    kind,
                })
            })
            .collect();
        out.sort_by(|a, b| {
            (a.kind != RefKind::Refs, &a.title).cmp(&(b.kind != RefKind::Refs, &b.title))
        });
        Ok(out)
    }

    pub fn articles_at_str(&self, references: &str) -> Result<Vec<Listing>, Error> {
        let mut out: Vec<Listing> = Vec::new();
        for reference in reference::parse(references).map_err(Error::Reference)? {
            for listing in self.articles_at(&reference)? {
                if !out.iter().any(|l| l.key == listing.key) {
                    out.push(listing);
                }
            }
        }
        Ok(out)
    }

    pub fn links_at(&self, reference: &Reference) -> Result<Vec<Link>, Error> {
        let Some((from, to)) = bounds(reference) else {
            return Ok(Vec::new());
        };
        let mut out: Vec<Link> = self
            .held
            .links
            .iter()
            .filter(|l| l.book == reference.book && (from..=to).contains(&(l.chapter, l.verse)))
            .cloned()
            .collect();
        out.sort_by_key(|l| (l.chapter, l.verse));
        Ok(out)
    }

    pub fn links_at_str(&self, references: &str) -> Result<Vec<Link>, Error> {
        let mut out = Vec::new();
        for reference in reference::parse(references).map_err(Error::Reference)? {
            out.extend(self.links_at(&reference)?);
        }
        Ok(out)
    }

    pub fn links_to(&self, article: &str) -> Result<Vec<Link>, Error> {
        let mut out: Vec<Link> = self
            .held
            .links
            .iter()
            .filter(|l| l.article == article)
            .cloned()
            .collect();
        out.sort_by_key(|l| (canonical_rank(l.book), l.chapter, l.verse));
        Ok(out)
    }

    /// The same entries [`crate::Notes::entries`] gives.
    pub fn entries(&self, key: &str) -> Result<Vec<LexiconEntry>, Error> {
        Ok(lexicon::finish(self.lookup(&lexicon::key_of(key), &[])))
    }

    /// The same entries [`crate::Notes::entries_for`] gives.
    pub fn entries_for(&self, word: &Word) -> Result<Vec<LexiconEntry>, Error> {
        self.entries_for_in(word, None)
    }

    /// [`Self::entries_for`] for a word whose Bible numbers verses by
    /// `versification` (a canon scheme: `eng`, `org`, `ulb`, …).
    pub fn entries_for_in(
        &self,
        word: &Word,
        versification: Option<&str>,
    ) -> Result<Vec<LexiconEntry>, Error> {
        let at = lexicon::places_of(word, versification);
        for key in lexicon::keys_for(word) {
            let found = self.lookup(&key, &at);
            if !found.is_empty() {
                return Ok(lexicon::finish(found));
            }
        }
        Ok(Vec::new())
    }

    /// The same verses [`crate::Notes::sense_refs`] gives.
    pub fn sense_refs(&self, sense: u64) -> Result<Vec<notes::VerseRef>, Error> {
        Ok(lexicon::in_order(
            self.held
                .senses
                .iter()
                .filter(|s| s.id == sense)
                .flat_map(|s| s.refs.iter().copied())
                .collect(),
        ))
    }

    fn lookup(&self, key: &Key, at: &[notes::VerseRef]) -> Vec<LexiconEntry> {
        self.held
            .lexemes
            .iter()
            .filter(|l| match key {
                Key::Strong(strong) => l.strong.as_deref() == Some(strong.as_str()),
                Key::Lemma(lemma) => l.lemma == *lemma,
            })
            .filter_map(|l| {
                let article = self.held.articles.iter().find(|a| a.key == l.article)?;
                let senses: Vec<&Sense> = self
                    .held
                    .senses
                    .iter()
                    .filter(|s| s.article == article.key)
                    .collect();
                Some(LexiconEntry {
                    article: article.key.clone(),
                    title: article.title.clone(),
                    here: senses
                        .iter()
                        .filter(|s| at.iter().any(|at| s.refs.contains(at)))
                        .map(|s| s.id)
                        .collect(),
                    senses: senses
                        .into_iter()
                        .map(|s| Sense {
                            refs: Vec::new(),
                            ..s.clone()
                        })
                        .collect(),
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slice_of_a_book_the_bible_lacks_is_empty_as_in_the_library() {
        let usfm = b"\\id TIT\n\\c 1\n\\v 1 Paul\n".to_vec();
        let mut shelf = Shelf::new();
        shelf
            .add(
                "bible",
                &Container::new(vec![("TIT.usfm".into(), usfm)]),
                "0",
            )
            .unwrap();
        let bible = shelf.bible("bible").unwrap();
        assert_eq!(bible.slice("EXO", 0..10).unwrap(), "");
        assert!(bible.slice("TIT", 0..7).unwrap().starts_with("\\id TIT"));
    }
}
