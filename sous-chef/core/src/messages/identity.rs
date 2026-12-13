//! Stable identities for a finding, its pattern and its place: the persisted
//! strings of `sous-identity.ts`, byte for byte.
//!
//! ```text
//! pattern_identity(&pattern, None)            → "v1:p:Placement:2014:next:Digit"
//! identity_of(&finding, Some(&pattern), &SiteContext { verse_ref: "EXO 38:26", site_text: "—", ordinal: 0 }, None)
//!                                             → "v1:f:p:Placement:2014:next:Digit:EXO 38%3A26:—:0"
//! site_identity_of(&site)                     → "v1:s:EXO 38%3A26:—:0"
//! ordinal_of("a a, a", "a", 5)                → 2
//! hygiene_subject_identity(&unopened, ")")    → Some("v1:hs:Bracket:()")
//! diagnostic_subject_identity("unknown-marker", "\\zqq", None)
//!                                             → Some("v1:os:unknown-marker:zqq")
//! ```
//!
//! Fields are `:`-separated, and every field is escaped: `%`, `:` and the C0
//! controls and DEL become `%XX`.

use super::describe::BookName;
use super::unicode::{bracket_pair, is_js_space};
use crate::project::{ProjectFinding, ProjectKey};
use crate::{FindingKind, HygieneClass, PackedFinding, Pattern, PatternKey};

pub const IDENTITY_VERSION: &str = "v1";

/// Where a finding sits, as only the consumer knows it.
#[derive(Debug, Clone, Copy)]
pub struct SiteContext<'a> {
    /// The verse, as the consumer names it: `"GEN 1:2"`.
    pub verse_ref: &'a str,
    /// The finding's own text: its span sliced from the book's text.
    pub site_text: &'a str,
    /// How many identical `site_text`s start earlier in the same verse.
    pub ordinal: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdentityError {
    /// A convention finding's identity needs its pattern.
    MissingPattern,
    /// A `BookRate` pattern's identity needs the books' stable keys.
    MissingBookKey,
}

impl std::fmt::Display for IdentityError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::MissingPattern => "a Convention finding needs its pattern for an identity",
            Self::MissingBookKey => "a BookRate pattern's identity needs a book key",
        })
    }
}

impl std::error::Error for IdentityError {}

fn escape(field: &str) -> String {
    let mut out = String::with_capacity(field.len());
    for c in field.chars() {
        if c == '%' || c == ':' || (c as u32) < 0x20 || c == '\u{7f}' {
            out.push_str(&format!("%{:02X}", c as u32));
        } else {
            out.push(c);
        }
    }
    out
}

fn scalar(glyph: crate::substrate::ScalarKey) -> String {
    if glyph.is_digits() {
        "digit".to_owned()
    } else {
        format!("{:x}", glyph.raw())
    }
}

fn hash(value: u64) -> String {
    format!("{value:016x}")
}

fn pattern_fields(
    pattern: &Pattern,
    book_key: Option<BookName<'_>>,
) -> Result<Vec<String>, IdentityError> {
    let glyph = scalar(pattern.glyph);
    let kind = pattern.channel.name().to_owned();
    Ok(match pattern.key {
        PatternKey::ExactNeighbor(neighbor) => vec![kind, glyph, format!("{:x}", neighbor.raw())],
        PatternKey::PooledNeighbor(pool) => vec![kind, glyph, pool.name().to_owned()],
        PatternKey::RunShape { pure, bucket } => vec![
            kind,
            glyph,
            if pure { "pure" } else { "mixed" }.to_owned(),
            bucket.to_string(),
        ],
        PatternKey::Placement { side, class } => {
            vec![kind, glyph, side.name().to_owned(), class.name().to_owned()]
        }
        PatternKey::Rarity | PatternKey::SentenceStart => vec![kind, glyph],
        PatternKey::LetterRun { length } => vec![kind, glyph, length.to_string()],
        PatternKey::Casing { hash: h, form } => vec![kind, hash(h), form.name().to_owned()],
        PatternKey::WordLength { hash: h, .. } => vec![kind, hash(h)],
        PatternKey::Doubled { hash: h, separated } => vec![
            kind,
            hash(h),
            if separated { "separated" } else { "bare" }.to_owned(),
        ],
        PatternKey::BookRate { side, class, book } => {
            let key = book_key.ok_or(IdentityError::MissingBookKey)?;
            vec![
                kind,
                glyph,
                side.name().to_owned(),
                class.name().to_owned(),
                escape(&key(usize::from(book.get()))),
            ]
        }
    })
}

/// What a pattern claims, never how strongly. `book_key` names a book by
/// its position, for a `BookRate` row.
pub fn pattern_identity(
    pattern: &Pattern,
    book_key: Option<BookName<'_>>,
) -> Result<String, IdentityError> {
    let mut fields = vec![IDENTITY_VERSION.to_owned(), "p".to_owned()];
    fields.extend(pattern_fields(pattern, book_key)?);
    Ok(fields.join(":"))
}

fn site_fields(site: &SiteContext<'_>) -> [String; 3] {
    [
        escape(site.verse_ref),
        escape(site.site_text),
        site.ordinal.to_string(),
    ]
}

/// This finding here: its pattern's fields (or its kind's code) and its place.
pub fn identity_of(
    finding: &PackedFinding,
    pattern: Option<&Pattern>,
    site: &SiteContext<'_>,
    book_key: Option<BookName<'_>>,
) -> Result<String, IdentityError> {
    let code: Vec<String> = match finding.kind() {
        FindingKind::Convention(_) => {
            let pattern = pattern.ok_or(IdentityError::MissingPattern)?;
            let mut code = vec!["p".to_owned()];
            code.extend(pattern_fields(pattern, book_key)?);
            code
        }
        FindingKind::Hygiene(digest) => vec!["hygiene".into(), digest.class().name().into()],
        FindingKind::Presence(digest) => vec!["presence".into(), digest.kind().name().into()],
        FindingKind::SourceCopy(_) => vec!["sourceCopy".into()],
        FindingKind::LengthProportionality(_) => vec!["length".into()],
    };
    let mut fields = vec![IDENTITY_VERSION.to_owned(), "f".to_owned()];
    fields.extend(code);
    fields.extend(site_fields(site));
    Ok(fields.join(":"))
}

/// This text here, whatever flags it.
pub fn site_identity_of(site: &SiteContext<'_>) -> String {
    let [verse, text, ordinal] = site_fields(site);
    [IDENTITY_VERSION, "s", &verse, &text, &ordinal].join(":")
}

/// How many times `site_text` starts in `verse_text` before byte `at`,
/// overlapping starts included.
pub fn ordinal_of(verse_text: &str, site_text: &str, at: usize) -> usize {
    if site_text.is_empty() {
        return 0;
    }
    let finder = memchr::memmem::Finder::new(site_text.as_bytes());
    let bytes = verse_text.as_bytes();
    let mut count = 0;
    let mut from = 0;
    while let Some(found) = finder.find(&bytes[from..]).map(|found| from + found) {
        if found >= at {
            break;
        }
        count += 1;
        from = found + 1;
    }
    count
}

/// A project finding's identity: its kind and key.
pub fn project_identity(project: &ProjectFinding) -> String {
    match project.key {
        ProjectKey::NumberShapes { digits } => format!("{IDENTITY_VERSION}:pn:{digits}"),
        ProjectKey::MixedQuotes { group, placement } => format!(
            "{IDENTITY_VERSION}:pq:{}:{}",
            group.name(),
            placement.name().to_lowercase()
        ),
    }
}

/// What a hygiene finding is about, anywhere: a held Shift by its two
/// capitals, an unmatched bracket by its pair. Every other class has none.
pub fn hygiene_subject_identity(finding: &PackedFinding, site_text: &str) -> Option<String> {
    let FindingKind::Hygiene(digest) = finding.kind() else {
        return None;
    };
    match digest.class() {
        HygieneClass::HeldShift => Some(format!(
            "{IDENTITY_VERSION}:hs:HeldShift:{}",
            escape(site_text)
        )),
        HygieneClass::UnclosedBracket | HygieneClass::UnopenedBracket => {
            let pair = site_text.chars().find_map(bracket_pair)?;
            Some(format!("{IDENTITY_VERSION}:hs:Bracket:{}", escape(&pair)))
        }
        _ => None,
    }
}

/// This onion diagnostic here: its name and its place.
pub fn diagnostic_identity_of(name: &str, site: &SiteContext<'_>) -> String {
    let [verse, text, ordinal] = site_fields(site);
    [
        IDENTITY_VERSION,
        "o",
        &escape(name),
        &verse,
        &text,
        &ordinal,
    ]
    .join(":")
}

/// `\zqq`, `\+zqq` → `zqq`.
fn marker_name(text: &str) -> Option<&str> {
    let run = |rest: &str| {
        let end = rest
            .char_indices()
            .find(|(_, c)| is_js_space(*c) || matches!(c, '\\' | '*' | '|'))
            .map_or(rest.len(), |(at, _)| at);
        rest[..end].to_owned()
    };
    let rest = text.strip_prefix('\\')?;
    let name = match rest.strip_prefix('+').map(run) {
        Some(name) if !name.is_empty() => &rest[1..1 + name.len()],
        _ => &rest[..run(rest).len()],
    };
    (!name.is_empty()).then_some(name)
}

/// The one attribute a list names outside the user namespace:
/// `|nope="x"` → `nope`; a bare value or two candidates name none.
fn unknown_attribute(list: &str) -> Option<String> {
    let mut unquoted = String::new();
    let mut rest = list;
    while let Some(open) = rest.find('"') {
        match rest[open + 1..].find('"') {
            Some(close) => {
                unquoted.push_str(&rest[..open]);
                rest = &rest[open + 1 + close + 1..];
            }
            None => break,
        }
    }
    unquoted.push_str(rest);
    let name_char = |c: char| !is_js_space(c) && c != '|' && c != '=';
    let chars: Vec<(usize, char)> = unquoted.char_indices().collect();
    let mut names = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        if !name_char(chars[at].1) {
            at += 1;
            continue;
        }
        let start = at;
        while at < chars.len() && name_char(chars[at].1) {
            at += 1;
        }
        let mut probe = at;
        while probe < chars.len() && is_js_space(chars[probe].1) {
            probe += 1;
        }
        if probe < chars.len() && chars[probe].1 == '=' {
            let end = chars.get(at).map_or(unquoted.len(), |(byte, _)| *byte);
            names.push(unquoted[chars[start].0..end].to_owned());
            at = probe + 1;
        } else {
            at = start + 1;
        }
    }
    names.retain(|name| !name.starts_with("x-") && !name.starts_with("z-"));
    (names.len() == 1).then(|| names.remove(0))
}

/// What an onion diagnostic is about, anywhere: an unknown or deprecated
/// marker by its name, an unknown attribute by its marker and name.
/// `second_text` is the diagnostic's second span's text.
pub fn diagnostic_subject_identity(
    name: &str,
    site_text: &str,
    second_text: Option<&str>,
) -> Option<String> {
    let fields: Vec<String> = match name {
        "unknown-marker" | "deprecated-marker" => vec![marker_name(site_text)?.to_owned()],
        "attr-unknown-name" => {
            let marker = marker_name(second_text?)?;
            vec![marker.to_owned(), unknown_attribute(site_text)?]
        }
        _ => return None,
    };
    let mut out = vec![IDENTITY_VERSION.to_owned(), "os".to_owned(), escape(name)];
    out.extend(fields.iter().map(|field| escape(field)));
    Some(out.join(":"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinals_count_earlier_overlapping_starts() {
        assert_eq!(ordinal_of("a a, a", "a", 0), 0);
        assert_eq!(ordinal_of("a a, a", "a", 5), 2);
        assert_eq!(ordinal_of("aaa", "aa", 1), 1);
        assert_eq!(ordinal_of("aaa", "", 3), 0);
    }

    #[test]
    fn fields_escape_percent_colon_and_controls() {
        assert_eq!(escape("GEN 1:2 %\u{1}\u{7f}é"), "GEN 1%3A2 %25%01%7Fé");
    }

    #[test]
    fn diagnostic_subjects_read_the_marker_and_the_one_attribute() {
        let subject = |name, text, second| diagnostic_subject_identity(name, text, second);
        assert_eq!(
            subject("unknown-marker", "\\zqq", None).as_deref(),
            Some("v1:os:unknown-marker:zqq")
        );
        assert_eq!(
            subject("unknown-marker", "\\+zqq*", None).as_deref(),
            Some("v1:os:unknown-marker:zqq")
        );
        assert_eq!(
            subject("deprecated-marker", "\\pro ", None).as_deref(),
            Some("v1:os:deprecated-marker:pro")
        );
        assert_eq!(
            subject("attr-unknown-name", "|nope=\"x\"", Some("\\w")).as_deref(),
            Some("v1:os:attr-unknown-name:w:nope")
        );
        assert_eq!(
            subject("attr-unknown-name", "|lemma=\"x\" gloss=\"y\"", Some("\\w")),
            None
        );
        assert_eq!(subject("attr-unknown-name", "| bare", Some("\\add")), None);
        assert_eq!(
            subject("attr-unknown-name", "|x-a=\"1\" b = \"a:b\"", Some("\\w")).as_deref(),
            Some("v1:os:attr-unknown-name:w:b")
        );
        assert_eq!(subject("verse-gap", "\\v 3", None), None);
        assert_eq!(
            subject("unknown-marker", "\\+", None).as_deref(),
            Some("v1:os:unknown-marker:+")
        );
        assert_eq!(subject("unknown-marker", "\\ x", None), None);
        assert_eq!(
            diagnostic_identity_of(
                "unknown-marker",
                &SiteContext {
                    verse_ref: "GEN 1:1",
                    site_text: "\\zqq",
                    ordinal: 1
                }
            ),
            "v1:o:unknown-marker:GEN 1%3A1:\\zqq:1"
        );
    }
}
