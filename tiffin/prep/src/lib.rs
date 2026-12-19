//! Notes, questions and study notes, converted into tiffin's notes format: one
//! USFM book per Bible book.
//!
//! ```text
//! manifest.yaml, Translation Notes, ./tn_GEN.tsv     → tsv: 7-column notes
//! manifest.yaml, Translation Questions, ./tq_GEN.tsv → tsv: 7-column questions
//! manifest.yaml, Translation Notes, ./en_tn_01-GEN.tsv → tsv: 9-column notes
//! manifest.yaml, Translation Notes, ./gen            → markdown: gen/01/01.md …
//! manifest.yaml, Translation Words, bible/kt/grace.md → tw: articles and verse links
//! manifest.yaml, TSV Translation Words Links, ./twl_JHN.tsv → tw: word links
//! StudyNotes.xml with <items release=…> and product="TyndaleOpenStudyNotes"
//!                                                     → tyndale
//! JSON/UBSGreekNTDic-v1.1-en.JSON, README.md         → ubs: a lexicon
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
mod tagged;
mod tsv;
mod tw;
mod tyndale;
mod ubs;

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
    Json {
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
            Error::Xml { path, message } | Error::Json { path, message } => {
                write!(f, "{path}: {message}")
            }
        }
    }
}

impl std::error::Error for Error {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Notes,
    Questions,
}

/// An aligned Bible tiffin-prep made: USFM files for `Library::install`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aligned {
    pub files: Vec<(String, Vec<u8>)>,
    pub findings: Vec<Finding>,
    /// English pieces the source tags, and how many were found in the verse text.
    pub pieces: usize,
    pub placed: usize,
}

/// The aligned Bible's resource row: WA ships no licence file; ULB and
/// OpenGNT are both CC BY-SA 4.0, so the tagging is too (share-alike).
const TAGGED_MANIFEST: &str = "dublin_core:
  conformsto: 'rc0.2'
  format: 'text/usfm3'
  identifier: 'ulb-tagged'
  language:
    direction: 'ltr'
    identifier: 'en'
    title: 'English'
  rights: 'CC BY-SA 4.0. Unlocked Literal Bible and its tagging by Wycliffe Associates; Greek from OpenGNT (Eliran Wong, CC BY-SA 4.0)'
  title: 'Unlocked Literal Bible, tagged to OpenGNT'
  type: 'bundle'
projects:
";

/// WA's tagged ULB (`44-JHN.xml` …) as USFM 3 with `\zaln` alignment;
/// `None` when the container holds none.
pub fn aligned(container: &Container) -> Result<Option<Aligned>, Error> {
    let mut out = Aligned {
        files: Vec::new(),
        findings: Vec::new(),
        pieces: 0,
        placed: 0,
    };
    for (path, bytes) in &container.files {
        if !path.ends_with(".xml") || !tagged::is_tagged(bytes) {
            continue;
        }
        let text = std::str::from_utf8(bytes).map_err(|_| Error::NotUtf8(path.clone()))?;
        let book = tagged::convert(path, text, &mut out.findings)?;
        out.pieces += book.pieces;
        out.placed += book.placed;
        let name = path
            .rsplit('/')
            .next()
            .unwrap_or(path)
            .replace(".xml", ".usfm");
        out.files.push((name, book.usfm.into_bytes()));
    }
    if out.files.is_empty() {
        return Ok(None);
    }
    let mut manifest = String::from(TAGGED_MANIFEST);
    for (path, _) in &out.files {
        manifest.push_str(&format!("- path: './{path}'\n"));
    }
    out.files
        .push(("manifest.yaml".into(), manifest.into_bytes()));
    Ok(Some(out))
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
        if let Some((path, language)) = ubs::find(&container.files) {
            let mut parts = ubs::read(&container.files, path, &language, sink)?;
            let readme = file("README.md")
                .and_then(|b| std::str::from_utf8(b).ok())
                .unwrap_or_default();
            parts.title = readme
                .lines()
                .find_map(|l| l.strip_prefix("# "))
                .map(|t| t.trim().to_owned())
                .or_else(|| Some("UBS Dictionary".to_owned()));
            let line = readme
                .lines()
                .map(str::trim)
                .find(|l| l.starts_with('(') && l.contains('©'))
                .map(|l| {
                    l.trim_start_matches('(')
                        .trim_end_matches(')')
                        .trim()
                        .to_owned()
                })
                .unwrap_or_else(|| "© United Bible Societies".to_owned());
            parts.copyright = Some(format!("CC BY-SA 4.0. {line}"));
            parts.language = Some(language);
            parts.direction = Some("ltr".to_owned());
            return Ok(parts);
        }
        return Err(unsupported(None));
    };
    let manifest = bento::read(name, file(name).unwrap_or_default())
        .manifest
        .ok_or_else(|| unsupported(None))?;
    let subject = manifest.kind.subject.clone();
    let title = manifest
        .name
        .get("en")
        .or_else(|| manifest.name.values().next())
        .cloned()
        .unwrap_or_default();
    let about = |books, articles, links| Parts {
        title: Some(title.clone()),
        language: Some(manifest.language.tag.clone()).filter(|tag| !tag.is_empty()),
        direction: (!manifest.language.tag.is_empty()).then(|| {
            match manifest.language.direction {
                bento::Direction::Ltr => "ltr",
                bento::Direction::Rtl => "rtl",
            }
            .to_owned()
        }),
        copyright: copyright(manifest.rights.as_deref(), file("LICENSE.md")),
        books,
        articles,
        links,
        ..Parts::default()
    };
    match subject.as_deref() {
        Some("Translation Words") => {
            let (articles, links) = tw::articles(&container.files, sink)?;
            if articles.is_empty() {
                return Err(unsupported(subject));
            }
            return Ok(about(Vec::new(), articles, links));
        }
        Some("TSV Translation Words Links") => {
            let mut links = Vec::new();
            for entry in &manifest.books {
                let Some(path) = entry.path.as_deref() else {
                    continue;
                };
                let path = path.trim_start_matches("./");
                let Some(bytes) = file(path) else { continue };
                let text =
                    std::str::from_utf8(bytes).map_err(|_| Error::NotUtf8(path.to_owned()))?;
                sink.source_bytes += bytes.len();
                links.extend(tw::links(entry.book, path, text, sink));
            }
            if links.is_empty() {
                return Err(unsupported(subject));
            }
            return Ok(about(Vec::new(), Vec::new(), links));
        }
        _ => {}
    }
    let kind = match subject.as_deref() {
        Some("Translation Notes") => Kind::Notes,
        Some("Translation Questions") => Kind::Questions,
        _ => return Err(unsupported(subject)),
    };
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
    Ok(about(out, Vec::new(), Vec::new()))
}

/// The manifest's rights, then the attribution its LICENSE.md asks for:
/// `CC BY-SA 4.0. Original work available at https://door43.org/.`
fn copyright(rights: Option<&str>, licence: Option<&[u8]>) -> Option<String> {
    let attribution = licence
        .and_then(|bytes| std::str::from_utf8(bytes).ok())
        .and_then(|text| {
            let (_, rest) = text.split_once("attribute the work as follows:")?;
            let quoted = rest.trim_start().strip_prefix('"')?;
            Some(quoted.split('"').next()?.trim().to_owned())
        });
    match (rights.map(str::trim).filter(|r| !r.is_empty()), attribution) {
        (Some(rights), Some(line)) => Some(format!("{}. {line}", rights.trim_end_matches('.'))),
        (rights, line) => rights.map(str::to_owned).or(line),
    }
}

/// The last verse of a chapter, for a range that runs to the chapter's end.
pub(crate) fn last_verse(book: BookKey, chapter: u16) -> Option<u16> {
    ["eng", "org"]
        .into_iter()
        .find_map(|name| canon::scheme(name)?.last_verse(book, chapter))
}

#[cfg(test)]
mod tests;
