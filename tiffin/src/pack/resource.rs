//! Portable resource rows. The directory carries USFM, the metadata block
//! carries everything else needed to rebuild the local indexes.

use super::{Kind, META, Reader, Scheme, Section, bad};
use crate::{
    Container, Error,
    notes::{Article, Book, Lexeme, Link, Parts, Sense},
    read::{lexicon::from_place, notes::reference},
};
use mise::books::BookKey;
use std::collections::BTreeMap;

type Field = Option<String>;
type Info = (Field, Field, Field, Field, Field, bool);
type ArticleRow = (String, String, String, Field);
type RefRow = (String, bool, String, u16, u16, u16, u16);
type LinkRow = (String, u16, u16, Field, Field, Field, Option<i32>, String);
type SenseRow = (
    u64,
    String,
    Field,
    Field,
    Vec<String>,
    Field,
    Vec<String>,
    Vec<i64>,
);
pub(crate) type Metadata = (
    Info,
    Vec<(String, String)>,
    Vec<(String, Vec<u8>)>,
    BTreeMap<String, Vec<Field>>,
    Vec<ArticleRow>,
    Vec<RefRow>,
    Vec<LinkRow>,
    Vec<(Field, String, String)>,
    Vec<SenseRow>,
);

pub(crate) struct Unpacked {
    pub bible: Option<Container>,
    pub parts: Parts,
    pub has_notes: bool,
    pub scheme: Field,
}
pub(crate) fn code(s: &str) -> Result<BookKey, Error> {
    mise::books::upper3(s.as_bytes())
        .filter(|b| mise::books::is_book_code(b))
        .map(BookKey::new)
        .ok_or_else(|| bad("book code"))
}
pub(crate) fn unpack(bytes: &[u8]) -> Result<Unpacked, Error> {
    let mut reader = Reader::open(bytes)?;
    reader.verify()?;
    if reader.kind() != Kind::Resource || reader.scheme() != Scheme::Bcv {
        return Err(bad("expected resource"));
    }
    let meta = reader.read(&META)?;
    let (
        (title, language, direction, copyright, scheme, has_notes),
        paths,
        mut files,
        mut fields,
        articles,
        refs,
        links,
        lexemes,
        senses,
    ): Metadata = serde_json::from_slice(&meta).map_err(|e| bad(&e.to_string()))?;
    let mut parts = Parts {
        title,
        language,
        direction,
        copyright,
        ..Parts::default()
    };
    let mut books = BTreeMap::<_, Vec<u8>>::new();
    for key in reader.keys().cloned().collect::<Vec<_>>() {
        if key.section != Section::Metadata {
            let book = code(&key.path[0])?.as_bytes();
            books
                .entry((key.section, book))
                .or_default()
                .extend(reader.read(&key)?);
        }
    }
    let has_bible = !paths.is_empty();
    for (book, path) in paths {
        files.push((
            path,
            books
                .remove(&(Section::Bible, code(&book)?.as_bytes()))
                .ok_or_else(|| bad("missing book"))?,
        ));
    }
    for ((section, key), raw) in books {
        if section != Section::Notes || !has_notes {
            return Err(bad("unexpected book"));
        }
        let book = code(std::str::from_utf8(&key).map_err(|_| bad("book code"))?)?;
        parts.books.push(Book {
            book,
            usfm: String::from_utf8(raw).map_err(|_| bad("notes UTF-8"))?,
            fields: fields.remove(&book.to_string()).unwrap_or_default(),
        });
    }
    let mut by_key = BTreeMap::new();
    for (key, title, usfm, fields) in articles {
        by_key.insert(key.clone(), parts.articles.len());
        parts.articles.push(Article {
            key,
            title,
            usfm,
            fields,
            refs: vec![],
            further: vec![],
        });
    }
    for (key, further, book, c, v, end, last) in refs {
        let a = &mut parts.articles[*by_key.get(&key).ok_or_else(|| bad("article reference"))?];
        let list = if further { &mut a.further } else { &mut a.refs };
        list.push(reference(code(&book)?, (c, v), (end, last)));
    }
    for (book, chapter, verse, id, tags, quote, occurrence, article) in links {
        parts.links.push(Link {
            book: code(&book)?,
            chapter,
            verse,
            id,
            tags,
            quote,
            occurrence,
            article,
        });
    }
    for (strong, lemma, article) in lexemes {
        parts.lexemes.push(Lexeme {
            strong,
            lemma,
            article,
        })
    }
    for (id, article, code, part_of_speech, glosses, definition, domains, places) in senses {
        let refs = places
            .into_iter()
            .map(|p| from_place(p).ok_or_else(|| bad("sense reference")))
            .collect::<Result<_, _>>()?;
        parts.senses.push(Sense {
            id,
            article,
            code,
            part_of_speech,
            glosses,
            definition,
            domains,
            refs,
        });
    }
    if !has_bible && !has_notes {
        return Err(bad("empty resource"));
    }
    Ok(Unpacked {
        bible: has_bible.then(|| Container::new(files)),
        parts,
        has_notes,
        scheme,
    })
}
