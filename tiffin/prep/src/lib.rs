//! Notes, questions and study notes, converted into tiffin's notes format: one
//! USFM book per Bible book.
//!
//! ```text
//! manifest.yaml, Translation Notes, ./tn_GEN.tsv     → tsv: 7-column notes
//! manifest.yaml, Translation Questions, ./tq_GEN.tsv → tsv: 7-column questions
//! manifest.yaml, Translation Notes, ./en_tn_01-GEN.tsv → tsv: 9-column notes
//! manifest.yaml, Translation Notes, ./gen            → markdown: gen/01/01.md …
//! StudyNotes.xml with <items release=…> and product="TyndaleOpenStudyNotes"
//!                                                     → tyndale
//! anything else                                      → Err(Unsupported { subject, paths })
//! ```
//!
//! Each book comes out as:
//!
//! ```text
//! \id GEN unfoldingWord® Translation Notes
//! \usfm 3.1
//! \h Genesis
//! \imt1 Introduction to Genesis             the book intro
//! \c 1
//! \s1 Genesis 1 Chapter Introduction        the chapter intro
//! \p \v 1
//! \zitem-s |x-id="uiu4" x-quote="בְּ⁠רֵאשִׁ֖ית" x-occurrence="1" x-support="rc://*/ta/man/translate/figs-abstractnouns"\*
//! \p Some languages must use a verb (\bd began\bd*) …
//! \zitem-e\*
//! ```
//! Profiles.xml and ThemeNotes.xml beside Tyndale's StudyNotes.xml are its articles:
//!
//! ```text
//! <item name="AdamAndEve" typename="Profile">   Article { key: "AdamAndEve", title: "Adam and Eve",
//!   <refs>Gen.2.7-4.2</refs>                              refs: [GEN 2:7-4:2], further: [GEN 1:26-31, …],
//!   <p class="profile-body-fl">Adam was …                usfm: "\m Adam was …\n…" }
//! ```
//!
//! Readers are pure: bytes in, USFM and findings out. Every book they write
//! passes [`tiffin::notes::lint`] and [`tiffin::notes::check::check`].

mod markdown;
mod md;
mod out;
mod tsv;
mod tyndale;

use mise::books::BookKey;
use reference::Catalogue;
use reference::cite::Finder;

use tiffin::Container;
use tiffin::notes::Parts;

/// One thing a reader could not carry into the USFM, or carried with a change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// `table`, `html`, `unknown-class`, `unresolved-link`, `bad-bref`, …
    pub kind: &'static str,
    pub path: String,
    pub detail: String,
}

impl Finding {
    pub(crate) fn new(kind: &'static str, path: &str, detail: &str) -> Finding {
        Finding {
            kind,
            path: path.to_owned(),
            detail: detail.chars().take(120).collect(),
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Sink {
    pub(crate) findings: Vec<Finding>,
    pub(crate) citations: usize,
    pub(crate) bare_references: usize,
    pub(crate) link_ranges: usize,
    pub(crate) source_bytes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prepared {
    /// What `Library::install_notes` takes: the books, the articles, the title.
    pub notes: Parts,
    pub findings: Vec<Finding>,
    /// Citations `reference::cite::Finder` turned into `\ref`s.
    pub citations: usize,
    /// `1:6`-shaped references left as text: they name no book.
    pub bare_references: usize,
    /// Links to a chunk whose `loc` is the range their text names.
    pub link_ranges: usize,
    /// The bytes of the files the reader took text from.
    pub source_bytes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Unsupported {
        subject: Option<String>,
        paths: Vec<String>,
    },
    /// A TSV whose header row is none of the three known ones.
    Header {
        path: String,
        header: String,
    },
    NotUtf8(String),
    Xml {
        path: String,
        message: String,
    },
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Error::Unsupported { subject, paths } => write!(
                f,
                "no notes reader for subject {} with files {}",
                subject.as_deref().unwrap_or("(none)"),
                paths.join(", ")
            ),
            Error::Header { path, header } => write!(f, "{path}: unknown TSV header {header}"),
            Error::NotUtf8(path) => write!(f, "{path} is not UTF-8"),
            Error::Xml { path, message } => write!(f, "{path}: {message}"),
        }
    }
}

impl std::error::Error for Error {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Notes,
    Questions,
}

/// Converts every book a container holds.
pub fn prepare(container: &Container) -> Result<Prepared, Error> {
    let mut sink = Sink::default();
    let notes = parts(container, &mut sink)?;
    Ok(Prepared {
        notes,
        findings: sink.findings,
        citations: sink.citations,
        bare_references: sink.bare_references,
        link_ranges: sink.link_ranges,
        source_bytes: sink.source_bytes,
    })
}

fn parts(container: &Container, sink: &mut Sink) -> Result<Parts, Error> {
    let root: Vec<&str> = container
        .files
        .iter()
        .map(|(path, _)| path.as_str())
        .filter(|path| !path.contains('/'))
        .collect();
    let unsupported = |subject: Option<String>| Error::Unsupported {
        subject,
        paths: root.iter().map(|p| (*p).to_owned()).collect(),
    };
    let file = |name: &str| {
        container
            .files
            .iter()
            .find(|(path, _)| path == name)
            .map(|(_, bytes)| bytes.as_slice())
    };
    let Some((name, _)) = bento::find(&root) else {
        if let Some(bytes) = file("StudyNotes.xml")
            && tyndale::is_tyndale(bytes)
        {
            return tyndale::read(container, sink);
        }
        return Err(unsupported(None));
    };
    let manifest = bento::read(name, file(name).unwrap_or_default())
        .manifest
        .ok_or_else(|| unsupported(None))?;
    let subject = manifest.kind.subject.clone();
    let kind = match subject.as_deref() {
        Some("Translation Notes") => Kind::Notes,
        Some("Translation Questions") => Kind::Questions,
        _ => return Err(unsupported(subject)),
    };
    let title = manifest
        .name
        .get("en")
        .or_else(|| manifest.name.values().next())
        .cloned()
        .unwrap_or_default();
    static ENGLISH: std::sync::OnceLock<Catalogue> = std::sync::OnceLock::new();
    let finder =
        (kind == Kind::Notes).then(|| Finder::new(ENGLISH.get_or_init(Catalogue::english)));
    let mut out = Vec::new();
    for entry in &manifest.books {
        let Some(path) = entry.path.as_deref() else {
            continue;
        };
        let path = path.trim_start_matches("./").trim_end_matches('/');
        let usfm = if let Some(bytes) = file(path) {
            let text = std::str::from_utf8(bytes).map_err(|_| Error::NotUtf8(path.to_owned()))?;
            sink.source_bytes += bytes.len();
            tsv::read(entry.book, &title, path, text, sink)?
        } else {
            let folder = format!("{path}/");
            let files: Vec<(&str, &[u8])> = container
                .files
                .iter()
                .filter_map(|(p, b)| Some((p.strip_prefix(&folder)?, b.as_slice())))
                .collect();
            if files.is_empty() {
                continue;
            }
            sink.source_bytes += files.iter().map(|(_, b)| b.len()).sum::<usize>();
            markdown::read(
                entry.book,
                &title,
                kind,
                path,
                &files,
                finder.as_ref(),
                sink,
            )?
        };
        out.push(usfm);
    }
    if out.is_empty() {
        return Err(unsupported(subject));
    }
    Ok(Parts {
        title: Some(title),
        language: Some(manifest.language.tag.clone()).filter(|tag| !tag.is_empty()),
        direction: (!manifest.language.tag.is_empty()).then(|| {
            match manifest.language.direction {
                bento::Direction::Ltr => "ltr",
                bento::Direction::Rtl => "rtl",
            }
            .to_owned()
        }),
        copyright: manifest.rights.clone(),
        books: out,
        articles: Vec::new(),
        links: Vec::new(),
    })
}

/// The last verse of a chapter, for a range that runs to the chapter's end.
pub(crate) fn last_verse(book: BookKey, chapter: u16) -> Option<u16> {
    ["eng", "org"]
        .into_iter()
        .find_map(|name| canon::scheme(name)?.last_verse(book, chapter))
}

#[cfg(test)]
mod tests;
