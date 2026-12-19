//! What a notes resource installs: its books, its articles, and what the
//! library says about it. `tiffin-prep` fills one; `Library::install_notes` takes it.
//!
//! ```text
//! Parts { title: "Tyndale Open Study Notes", language: "en", links: [],
//!         books:    [Book { book: GEN, usfm: "\id GEN …", fields: [None, Some({"typename":"StudyNote"}), …] }],
//!         articles: [Article { key: "AdamAndEve", title: "Adam and Eve", usfm: "\p Adam was …",
//!                              refs: [GEN 2:7-4:2], further: [GEN 1:26-31, …] }] }
//!
//! problems(&parts)   → []                                       every book and body passes check and lint
//!                    → [Problem { at: "GEN", what: "unpaired \zitem-s" }]
//!                    → [Problem { at: "AdamAndEve", what: "article:Eve names no article" }]
//! ```
//!
//! A lexicon is articles plus the ways in and the senses:
//!
//! ```text
//! Parts { articles: [Article { key: "002321000000000", title: "θεός", usfm: "\s1 1. God (12.1)\n\p …" }],
//!         lexemes:  [Lexeme { strong: Some("G2316"), lemma: "θεός", article: "002321000000000" }],
//!         senses:   [Sense { id: 2321001001000, article: "002321000000000", code: Some("12.1"),
//!                            glosses: ["God"], domains: ["Supernatural Beings and Powers"],
//!                            refs: [MAT 1:23, …] }, …] }
//! ```
//!
//! `fields` holds one JSON object or `None` per [`super::items`] of the book,
//! in order (empty: none for any): what the source has that the vocabulary
//! doesn't. An article body is checked as a chapter intro is: `\s1 \p \m \li1`.
//! A `\jmp …|href="article:Key"` must name an article of the same parts.

use mise::books::BookKey;
use reference::Reference;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Parts {
    pub title: Option<String>,
    pub language: Option<String>,
    pub direction: Option<String>,
    pub copyright: Option<String>,
    pub books: Vec<Book>,
    pub articles: Vec<Article>,
    pub links: Vec<Link>,
    pub lexemes: Vec<Lexeme>,
    pub senses: Vec<Sense>,
}

/// A way into a lexicon: a Strong's number (as [`crate::strong_key`] gives
/// it, no letter suffix) or a lemma (`mise::lemma::fold_lemma`'s key) to the
/// article that defines it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lexeme {
    pub strong: Option<String>,
    pub lemma: String,
    pub article: String,
}

/// One meaning of a lexicon article and the verses that use the word so.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sense {
    /// The source's id for the sense, unique in the resource.
    pub id: u64,
    pub article: String,
    pub code: Option<String>,
    pub part_of_speech: Option<String>,
    pub glosses: Vec<String>,
    pub definition: Option<String>,
    pub domains: Vec<String>,
    pub refs: Vec<VerseRef>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VerseRef {
    pub book: BookKey,
    pub chapter: u16,
    pub verse: u16,
}

impl VerseRef {
    /// Canon order.
    pub fn rank(&self) -> (usize, u16, u16) {
        (
            mise::books::canonical_rank(self.book),
            self.chapter,
            self.verse,
        )
    }
}

/// A word or verse sent to an article by key: a twl row (`quote` and
/// `occurrence` say which word, -1 every one) or a tW's verse list (both
/// `None`). The key may name an article of another resource.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub book: BookKey,
    pub chapter: u16,
    pub verse: u16,
    pub id: Option<String>,
    pub tags: Option<String>,
    pub quote: Option<String>,
    pub occurrence: Option<i32>,
    pub article: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Book {
    pub book: BookKey,
    pub usfm: String,
    pub fields: Vec<Option<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Article {
    pub key: String,
    pub title: String,
    /// A body: `\s1 \p \m \li1 …`, rendered by [`super::markdown`], [`super::html`], [`super::text`].
    pub usfm: String,
    /// The passages it is about.
    pub refs: Vec<Reference>,
    /// The passages it sends a reader to.
    pub further: Vec<Reference>,
    pub fields: Option<String>,
}

impl Article {
    pub fn markdown(&self) -> String {
        super::markdown(&self.usfm)
    }

    pub fn html(&self) -> String {
        super::html(&self.usfm)
    }

    pub fn text(&self) -> String {
        super::text(&self.usfm)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// The book code or the article's key.
    pub at: String,
    pub what: String,
}

/// The article keys a body links to with `href="article:Key"`.
pub fn article_links(usfm: &str) -> Vec<&str> {
    usfm.match_indices("href=\"article:")
        .filter_map(|(at, found)| {
            let rest = &usfm[at + found.len()..];
            rest.find('"').map(|end| &rest[..end])
        })
        .collect()
}

/// What stops an install: tiffin's check and lint over every book and body,
/// fields that don't line up with the items, and links to missing articles.
pub fn problems(parts: &Parts) -> Vec<Problem> {
    let mut out = Vec::new();
    let mut problem = |at: &str, what: String| {
        out.push(Problem {
            at: at.to_owned(),
            what,
        })
    };
    let keys: Vec<&str> = parts.articles.iter().map(|a| a.key.as_str()).collect();
    for (i, book) in parts.books.iter().enumerate() {
        let at = book.book.to_string();
        if parts.books[..i].iter().any(|b| b.book == book.book) {
            problem(&at, "the book is in the parts twice".into());
        }
        for p in super::check::check(&book.usfm) {
            problem(&at, format!("{} at byte {}", p.what, p.at));
        }
        for o in super::lint(&book.usfm).observations {
            problem(&at, format!("lint {}", o.code.row().name));
        }
        let items = super::items(&book.usfm).len();
        if !book.fields.is_empty() && book.fields.len() != items {
            problem(
                &at,
                format!("{} fields for {items} items", book.fields.len()),
            );
        }
        for key in article_links(&book.usfm) {
            if !keys.contains(&key) {
                problem(&at, format!("article:{key} names no article"));
            }
        }
    }
    for (i, article) in parts.articles.iter().enumerate() {
        let at = article.key.as_str();
        if keys[..i].contains(&at) {
            problem(at, "the key is in the parts twice".into());
        }
        let usfm = format!("\\id GEN\n\\c 1\n{}", article.usfm);
        let head = usfm.len() - article.usfm.len();
        for p in super::check::check(&usfm) {
            problem(
                at,
                format!("{} at byte {}", p.what, p.at.saturating_sub(head)),
            );
        }
        if usfm.contains("\\zitem") || usfm.contains("\\v ") {
            problem(at, "an article body has no items or verses".into());
        }
        for o in super::lint(&usfm).observations {
            problem(at, format!("lint {}", o.code.row().name));
        }
        for key in article_links(&article.usfm) {
            if !keys.contains(&key) {
                problem(at, format!("article:{key} names no article"));
            }
        }
    }
    for lexeme in &parts.lexemes {
        if !keys.contains(&lexeme.article.as_str()) {
            problem(
                &lexeme.lemma,
                format!("lexeme names no article {}", lexeme.article),
            );
        }
    }
    for (i, sense) in parts.senses.iter().enumerate() {
        let at = sense.id.to_string();
        if !keys.contains(&sense.article.as_str()) {
            problem(&at, format!("sense names no article {}", sense.article));
        }
        if parts.senses[..i].iter().any(|s| s.id == sense.id) {
            problem(&at, "the sense is in the parts twice".into());
        }
    }
    for link in &parts.links {
        if link.article.is_empty() {
            let at = format!("{} {}:{}", link.book, link.chapter, link.verse);
            problem(&at, "a link names no article".into());
        }
    }
    out
}
