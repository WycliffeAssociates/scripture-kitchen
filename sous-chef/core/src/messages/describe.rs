//! `describe`, `describeProject`, `markBefore` and `booksByPattern`.
//!
//! ```text
//! mark_before("them; He", 6)      → Some(MarkBefore { glyph: ';', quoted: false, bracketed: false })
//! mark_before("said, \"Name", 7)  → Some(MarkBefore { glyph: ',', quoted: true,  bracketed: false })
//! mark_before("said \"Go", 6)     → None
//! books_by_pattern(books).get(7)  → [22, 23]     // ISA and JER hold its sites
//! ```
//!
//! Offsets are bytes into the text the span names, where the TypeScript's are
//! UTF-16 units; the walk and the answers are the same.

use rustc_hash::FxHashMap;

use super::unicode::{code_point_of, is, is_word, kind_of, name_of};
use super::{Message, Params, Purpose, Query, QueryPart};
use crate::project::{ProjectFinding, ProjectKey, QuotePlacement};
use crate::substrate::{Facing, OuterClass, ScalarKey};
use crate::unicode::{Pool, closes, is_directionless_quote};
use crate::words::Form;
use crate::{
    Anchor, Cluster, FindingKind, HygieneClass, HygieneDigest, PackedFinding, Pattern,
    PatternIndex, PatternKey, Placement, PresenceKind, Side, TerminalCount, Usual,
};

/// Books a spread names instead of counting.
const NAMED_BOOKS: u8 = 2;
const LETTER_RUN_MAX: u8 = 8;

/// A book's display name by its position in the publication.
pub type BookName<'a> = &'a dyn Fn(usize) -> String;

/// What a message needs beyond the finding and its pattern; the
/// TypeScript's `MessageContext`.
#[derive(Clone, Copy, Default)]
pub struct MessageContext<'a> {
    /// The finding's own text, sliced from its span.
    pub site_text: Option<&'a str>,
    /// Books in the publication.
    pub book_count: usize,
    pub book_name: Option<BookName<'a>>,
    /// Without it only a one-book spread is named.
    pub pattern_books: Option<&'a PatternBooks>,
    /// `mark_before(text, finding.from())` over the consumer's own text.
    pub before: Option<MarkBefore>,
    /// The publication's terminal table, where `before` is looked up.
    pub terminals: Option<&'a [TerminalCount]>,
    /// The publication's cluster table; a `RunShape` row reads its own.
    pub clusters: &'a [Cluster],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageError {
    /// A convention finding names a pattern the caller did not pass.
    MissingPattern,
}

impl std::fmt::Display for MessageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a Convention finding needs its pattern to be described")
    }
}

impl std::error::Error for MessageError {}

/// The mark a word is handed off from, and what stands between them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarkBefore {
    pub glyph: char,
    pub quoted: bool,
    pub bracketed: bool,
}

/// The mark before byte `at` by the engine's ride rule: white space is
/// skipped, a quote rides and sets `quoted`, a closing bracket rides and sets
/// `bracketed`, an opening bracket rides and marks nothing; a letter, a digit,
/// a combining mark or the start of the text first means no mark.
pub fn mark_before(text: &str, at: usize) -> Option<MarkBefore> {
    let (mut quoted, mut bracketed) = (false, false);
    for c in text[..at].chars().rev() {
        match kind_of(c as u32) {
            "space" => continue,
            "quote" => quoted = true,
            "bracket" => bracketed |= closes(c),
            "letter" | "digit" => return None,
            _ if is(c, "M") => return None,
            _ => {
                return Some(MarkBefore {
                    glyph: c,
                    quoted,
                    bracketed,
                });
            }
        }
    }
    None
}

/// The books whose findings name each pattern, ascending.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PatternBooks(FxHashMap<u16, Vec<usize>>);

impl PatternBooks {
    pub fn get(&self, pattern: PatternIndex) -> &[usize] {
        self.0.get(&pattern.get()).map_or(&[], Vec::as_slice)
    }
}

/// One pass over every book's findings, in publication order.
pub fn books_by_pattern<'a>(books: impl IntoIterator<Item = &'a [PackedFinding]>) -> PatternBooks {
    let mut out: FxHashMap<u16, Vec<usize>> = FxHashMap::default();
    for (index, findings) in books.into_iter().enumerate() {
        for finding in findings {
            let FindingKind::Convention(digest) = finding.kind() else {
                continue;
            };
            let held = out.entry(digest.pattern().get()).or_default();
            if held.last() != Some(&index) {
                held.push(index);
            }
        }
    }
    PatternBooks(out)
}

fn before_context(before: MarkBefore) -> &'static str {
    match (before.quoted, before.bracketed) {
        (true, true) => "both",
        (true, false) => "quoted",
        (false, true) => "bracketed",
        (false, false) => "bare",
    }
}

/// The reader refuses `Edge` on every row that names a class it touches.
fn touch(outer: OuterClass) -> &'static str {
    match outer {
        OuterClass::Letter => "letter",
        OuterClass::Space => "space",
        OuterClass::Digit => "digit",
        OuterClass::Nonletter | OuterClass::Edge => "punctuation",
    }
}

fn facing_name(facing: Option<Facing>) -> &'static str {
    match facing {
        None => "none",
        Some(Facing::Opening) => "opening",
        Some(Facing::Closing) => "closing",
        Some(Facing::Inside) => "inside",
        Some(Facing::Unknown) => "unknown",
    }
}

fn known(facing: Option<Facing>) -> bool {
    matches!(facing, Some(Facing::Opening | Facing::Closing))
}

fn form(form: Form) -> &'static str {
    match form {
        Form::Lower => "lowercase",
        Form::Title => "capitalized",
        Form::Upper => "allCaps",
        Form::Mixed | Form::Uncased => "mixed",
    }
}

fn pool_name(pool: Pool) -> &'static str {
    match pool {
        Pool::Quote => "quote",
        Pool::Bracket => "bracket",
        Pool::Dash => "dash",
        Pool::Terminal => "sentenceEnd",
        Pool::Separator => "separator",
        Pool::Digit => "digit",
        Pool::Symbol => "symbol",
        Pool::Other => "other",
    }
}

fn hygiene_name(class: HygieneClass) -> &'static str {
    use HygieneClass::*;
    match class {
        C0Control | C1Control => "control",
        Delete => "delete",
        ReplacementChar => "replacement",
        StrayCarriageReturn => "carriageReturn",
        StrandedBackslash => "backslash",
        ConflictMarker => "conflict",
        FreeCombiningMark => "combiningMark",
        MisplacedFormat => "format",
        NoBreakSpace => "noBreakSpace",
        Noncharacter => "noncharacter",
        DoubleSpace => "doubleSpace",
        DoubleSpaceAfterSentence => "doubleSpaceAfterSentence",
        DigitInWord => "digitInWord",
        DigitBeforeCapital => "digitBeforeCapital",
        SpaceInNumber => "spaceInNumber",
        HeldShift => "heldShift",
        UnclosedBracket => "unclosedBracket",
        UnopenedBracket => "unopenedBracket",
    }
}

fn hygiene_id(name: &str) -> &'static str {
    match name {
        "control" => "hygiene.control",
        "delete" => "hygiene.delete",
        "replacement" => "hygiene.replacement",
        "carriageReturn" => "hygiene.carriageReturn",
        "backslash" => "hygiene.backslash",
        "conflict" => "hygiene.conflict",
        "combiningMark" => "hygiene.combiningMark",
        "format" => "hygiene.format",
        "noBreakSpace" => "hygiene.noBreakSpace",
        "noncharacter" => "hygiene.noncharacter",
        "doubleSpace" => "hygiene.doubleSpace",
        "doubleSpaceAfterSentence" => "hygiene.doubleSpaceAfterSentence",
        "digitInWord" => "hygiene.digitInWord",
        "digitBeforeCapital" => "hygiene.digitBeforeCapital",
        "spaceInNumber" => "hygiene.spaceInNumber",
        "heldShift" => "hygiene.heldShift",
        "unclosedBracket" => "hygiene.unclosedBracket",
        "unopenedBracket" => "hygiene.unopenedBracket",
        _ => "hygiene.unidentified",
    }
}

fn where_name(placement: Placement) -> &'static str {
    match placement {
        Placement::BesideSpace => "space",
        Placement::AtEdge => "edge",
        Placement::BetweenLetters => "letters",
        Placement::BesidePunctuation => "punctuation",
        Placement::Alone => "alone",
        Placement::Other => "other",
    }
}

/// The fix table: `sous-messages.md`, "Hygiene fixes".
fn hygiene_action(digest: HygieneDigest) -> &'static str {
    use HygieneClass::*;
    use Placement::*;
    let site = digest.site();
    match (digest.class(), site.placement()) {
        (C0Control | Delete | Noncharacter, _) => "remove",
        (NoBreakSpace | MisplacedFormat | DoubleSpace | DoubleSpaceAfterSentence, _)
            if site.lone_is_silent() =>
        {
            "keepOne"
        }
        (NoBreakSpace, BesideSpace | AtEdge | Alone) => "remove",
        (MisplacedFormat, BesideSpace | BesidePunctuation | AtEdge | Alone) => "remove",
        _ => "none",
    }
}

/// A scalar of the class, for a run whose span is wider on both sides.
fn member(class: HygieneClass, c: char) -> bool {
    use HygieneClass::*;
    let scalar = c as u32;
    match class {
        C0Control => scalar < 0x20,
        Delete => scalar == 0x7f,
        C1Control => (0x80..=0x9f).contains(&scalar),
        ReplacementChar => scalar == 0xfffd,
        StrayCarriageReturn => scalar == 0x0d,
        StrandedBackslash => scalar == 0x5c,
        ConflictMarker => false,
        FreeCombiningMark => is(c, "M"),
        MisplacedFormat => is(c, "Cf"),
        NoBreakSpace => scalar == 0xa0,
        Noncharacter => (0xfdd0..=0xfdef).contains(&scalar) || scalar & 0xfffe == 0xfffe,
        DoubleSpace | DoubleSpaceAfterSentence => scalar == 0x20,
        DigitInWord | DigitBeforeCapital => is(c, "Nd"),
        SpaceInNumber => is(c, "Zs"),
        HeldShift => is(c, "Lu") || is(c, "Lt"),
        UnclosedBracket => is(c, "Ps"),
        UnopenedBracket => is(c, "Pe"),
    }
}

/// The run's first scalar in the site's text; a marker line names none.
fn hygiene_scalar(digest: HygieneDigest, site: &str) -> Option<char> {
    let scalars: Vec<char> = site.chars().collect();
    let class = digest.class();
    if class == HygieneClass::ConflictMarker {
        return None;
    }
    match digest.site().anchor() {
        Anchor::AtEnd => {
            let run = digest.run() as usize;
            scalars.get(scalars.len().saturating_sub(run)).copied()
        }
        Anchor::Neither => scalars.iter().copied().find(|c| member(class, *c)),
        Anchor::Exact | Anchor::AtStart => scalars.first().copied(),
    }
}

fn hygiene(digest: HygieneDigest, site: &str) -> Message {
    let scalar = hygiene_scalar(digest, site);
    let name = scalar.and_then(|c| name_of(c as u32));
    let class = hygiene_name(digest.class());
    let shown = match class {
        "control" | "delete" | "format" => Some(name.is_some()),
        "combiningMark" | "noncharacter" | "noBreakSpace" => Some(scalar.is_some()),
        _ => None,
    };
    let mut params = Params::default();
    params.set("class", class);
    params.set("run", digest.run());
    params.set("atLeast", digest.saturated());
    params.set("where", where_name(digest.site().placement()));
    params.set("charName", name.unwrap_or(""));
    params.set(
        "charCode",
        scalar.map_or_else(String::new, |c| code_point_of(c as u32)),
    );
    params.set("fix", hygiene_action(digest));
    Message {
        id: if shown.unwrap_or(true) {
            hygiene_id(class)
        } else {
            "hygiene.unidentified"
        },
        params,
        queries: Vec::new(),
    }
}

/// `describe`: one finding as one message. A convention finding needs its
/// pattern, the row its digest names.
pub fn describe(
    finding: &PackedFinding,
    pattern: Option<&Pattern>,
    context: &MessageContext<'_>,
) -> Result<Message, MessageError> {
    let site = context.site_text.unwrap_or("");
    let mut params = Params::default();
    let id = match finding.kind() {
        FindingKind::Hygiene(digest) => return Ok(hygiene(digest, site)),
        FindingKind::Presence(digest) => {
            params.set("keys", digest.keys());
            params.set("atLeast", digest.saturated());
            match digest.kind() {
                PresenceKind::Missing => "presence.missing",
                PresenceKind::Extra => "presence.extra",
                PresenceKind::Empty => "presence.empty",
            }
        }
        FindingKind::SourceCopy(digest) => {
            params.set("run", digest.run());
            params.set("eligible", digest.eligible());
            "sourceCopy"
        }
        FindingKind::LengthProportionality(digest) => {
            let book = digest.book_scope().map(|d| d.as_f64());
            let project = digest.project_scope().map(|d| d.as_f64());
            let in_book = match (book, project) {
                (Some(book), Some(project)) => book.abs() > project.abs(),
                (Some(_), None) => true,
                (None, _) => false,
            };
            let deviation = if in_book { book } else { project }.unwrap_or(0.0);
            params.set("deviation", deviation.abs());
            params.set("inBook", in_book);
            if deviation < 0.0 {
                "length.short"
            } else {
                "length.long"
            }
        }
        FindingKind::Convention(digest) => {
            let pattern = pattern.ok_or(MessageError::MissingPattern)?;
            let clusters: Vec<&Cluster> = context
                .clusters
                .iter()
                .filter(|cluster| cluster.pattern == digest.pattern())
                .collect();
            return Ok(convention(
                finding,
                digest.pattern(),
                pattern,
                &clusters,
                site,
                context,
            ));
        }
    };
    Ok(Message {
        id,
        params,
        queries: Vec::new(),
    })
}

fn glyph_text(glyph: ScalarKey) -> String {
    if glyph.is_digits() {
        "0–9".to_owned()
    } else {
        scalar_text(glyph)
    }
}

fn scalar_text(key: ScalarKey) -> String {
    key.scalar().map(String::from).unwrap_or_default()
}

/// A `Glyph` parameter's kind, name and code point, from its first scalar;
/// `other` and empty strings for no mark.
fn about(
    params: &mut Params,
    kind: &'static str,
    name: &'static str,
    code: &'static str,
    text: &str,
) {
    match text.chars().next() {
        None => {
            params.set(kind, "other");
            params.set(name, "");
            params.set(code, "");
        }
        Some(c) => {
            params.set(kind, kind_of(c as u32));
            params.set(name, name_of(c as u32).unwrap_or(""));
            params.set(code, code_point_of(c as u32));
        }
    }
}

macro_rules! about {
    ($params:expr, $prefix:literal, $text:expr) => {
        about(
            $params,
            concat!($prefix, "Kind"),
            concat!($prefix, "Name"),
            concat!($prefix, "Code"),
            $text,
        )
    };
}

/// The first word of a site: letters, marks and digits, through inner
/// apostrophes.
fn first_word(text: &str) -> &str {
    let word_run = |from: usize| {
        text[from..]
            .char_indices()
            .find(|(_, c)| !is_word(*c))
            .map_or(text.len(), |(at, _)| from + at)
    };
    let mut end = word_run(0);
    if end == 0 {
        return "";
    }
    while let Some(c) = text[end..].chars().next() {
        if c != '\'' && c != '’' {
            break;
        }
        let after = end + c.len_utf8();
        let next = word_run(after);
        if next == after {
            break;
        }
        end = next;
    }
    &text[..end]
}

fn spelled(word: &str, casing: Form) -> String {
    let lower = word.to_lowercase();
    match casing {
        Form::Lower => lower,
        Form::Upper => word.to_uppercase(),
        Form::Title => {
            let mut chars = lower.chars();
            chars.next().map_or_else(String::new, |first| {
                first.to_uppercase().chain(chars).collect()
            })
        }
        Form::Mixed | Form::Uncased => String::new(),
    }
}

/// The recurring cluster to compare a site with: the same marks in another
/// order, else the most common other group, and whether it is a reordering.
fn usual_cluster<'c>(clusters: &[&'c Cluster], site: &str) -> (Option<&'c Cluster>, bool) {
    let marks = |atoms: &mut dyn Iterator<Item = char>| {
        let mut sorted: Vec<char> = atoms.collect();
        sorted.sort_unstable();
        sorted
    };
    let site_marks = marks(&mut site.chars());
    let recurring: Vec<&Cluster> = clusters
        .iter()
        .copied()
        .filter(|cluster| cluster.recurring && cluster_text(cluster) != site)
        .collect();
    let reordered = recurring.iter().copied().find(|cluster| {
        marks(&mut cluster.atoms.iter().filter_map(|atom| atom.scalar())) == site_marks
    });
    match reordered {
        Some(cluster) => (Some(cluster), true),
        None => (recurring.first().copied(), false),
    }
}

fn cluster_text(cluster: &Cluster) -> String {
    cluster
        .atoms
        .iter()
        .filter_map(|atom| atom.scalar())
        .collect()
}

fn literal(
    purpose: Purpose,
    needle: &str,
    case_sensitive: bool,
    whole_word: bool,
) -> Option<Query> {
    (!needle.is_empty()).then(|| Query::Literal {
        purpose,
        needle: needle.to_owned(),
        case_sensitive,
        whole_word,
    })
}

fn query(purpose: Purpose, needle: &str) -> Option<Query> {
    literal(purpose, needle, true, false)
}

fn regex(purpose: Purpose, source: String, shape: Vec<QueryPart>) -> Query {
    Query::Regex {
        purpose,
        source,
        shape,
    }
}

fn text(part: &str) -> QueryPart {
    QueryPart::Text(part.to_owned())
}

/// Text as regex source: every syntax character escaped, an invisible one as
/// `\u{…}`, so it matches only itself.
fn escaped(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if "^$\\.*+?()[]{}|/".contains(c) {
            out.push('\\');
            out.push(c);
        } else if ["L", "M", "N", "P", "S"].iter().any(|class| is(c, class)) {
            out.push(c);
        } else {
            out.push_str(&format!("\\u{{{:x}}}", c as u32));
        }
    }
    out
}

const OPEN: &str = "\\p{Ps}";
const QUOTE: &str = "\\p{Pi}\\p{Pf}\"'＂＇";
const CLOSE: &str = "\\p{Pe}";
const LOWER: &str = "\\p{Lowercase}";
const CAPITAL: &str = "[\\p{Uppercase}\\p{Lt}]";
const WORD_CHAR: &str = "[\\p{L}\\p{M}\\p{N}]";
const SPACE: &str = "[^\\S\\n\\v\\f\\r\\u{85}\\u{2028}\\u{2029}]";

/// What stands between a mark and the next word in each handoff context.
fn ride(context: &str) -> String {
    let (q, o, c) = (QUOTE, OPEN, CLOSE);
    let bare = format!("[\\s{o}]*");
    match context {
        "quoted" => format!("{bare}[{q}][\\s{o}{q}]*"),
        "bracketed" => format!("{bare}[{c}][\\s{o}{c}]*"),
        "both" => format!("{bare}(?:[{q}][\\s{o}{q}]*[{c}]|[{c}][\\s{o}{c}]*[{q}])[\\s{o}{q}{c}]*"),
        _ => bare,
    }
}

/// A word whole and in exactly this spelling: `\b` is ASCII-only, so the end
/// is a Unicode lookahead.
fn word_source(word: &str) -> String {
    format!("{}(?!{WORD_CHAR})", escaped(word))
}

fn class_source(outer: OuterClass) -> Option<&'static str> {
    match outer {
        OuterClass::Letter => Some("\\p{Alphabetic}"),
        OuterClass::Digit => Some("\\p{Nd}"),
        OuterClass::Space => Some(SPACE),
        OuterClass::Nonletter => Some("[^\\p{Alphabetic}\\p{Nd}\\s]"),
        OuterClass::Edge => None,
    }
}

/// The glyph beside a class, as the row names it and as usual.
fn beside(
    glyph: &str,
    mark: &QueryPart,
    side: Side,
    outer: OuterClass,
    usual: Option<OuterClass>,
) -> Vec<Query> {
    let touching = |purpose: Purpose, touched: Option<OuterClass>| -> Option<Query> {
        let touched = touched?;
        let other = class_source(touched)?;
        let part = QueryPart::Class(touch(touched));
        Some(if side == Side::Prev {
            regex(purpose, format!("{other}{glyph}"), vec![part, mark.clone()])
        } else {
            regex(purpose, format!("{glyph}{other}"), vec![mark.clone(), part])
        })
    };
    let mut out: Vec<Query> = touching(Purpose::This, Some(outer)).into_iter().collect();
    if usual != Some(outer) {
        out.extend(touching(Purpose::Others, usual));
    }
    out
}

/// A placement row searches only a site that holds its neighbour too.
fn placed(site: &str) -> Option<Query> {
    if site.chars().nth(1).is_some() {
        query(Purpose::This, site)
    } else {
        None
    }
}

/// A word after the mark in one handoff context: the site's word as
/// written, the same word in the usual form, any word in the other case.
fn after_mark(
    mark: &QueryPart,
    context: &str,
    word: &str,
    usual_word: &str,
    lower: bool,
) -> Vec<Query> {
    let head = match mark {
        QueryPart::Text(t) => format!("{}{}", escaped(t), ride(context)),
        QueryPart::Class(_) => format!("\\p{{Nd}}{}", ride(context)),
    };
    let mut out = Vec::new();
    if !word.is_empty() {
        out.push(regex(
            Purpose::This,
            format!("{head}{}", word_source(word)),
            vec![mark.clone(), text(word)],
        ));
    }
    if !usual_word.is_empty() {
        out.push(regex(
            Purpose::Alternative,
            format!("{head}{}", word_source(usual_word)),
            vec![mark.clone(), text(usual_word)],
        ));
    }
    out.push(regex(
        Purpose::Others,
        format!("{head}{}", if lower { CAPITAL } else { LOWER }),
        vec![
            mark.clone(),
            QueryPart::Class(if lower { "capital" } else { "lowercase" }),
        ],
    ));
    out
}

/// A word with no mark before it: the site's word as written, then in the
/// usual form.
fn after_word(word: &str, usual_word: &str) -> Vec<Query> {
    let head = format!("(?<=(?:^|{WORD_CHAR})[\\s{OPEN}{CLOSE}{QUOTE}]*)(?<!{WORD_CHAR})");
    let mut out = Vec::new();
    if !word.is_empty() {
        out.push(regex(
            Purpose::This,
            format!("{head}{}", word_source(word)),
            vec![text(word)],
        ));
    }
    if !usual_word.is_empty() {
        out.push(regex(
            Purpose::Alternative,
            format!("{head}{}", word_source(usual_word)),
            vec![text(usual_word)],
        ));
    }
    out
}

/// How often, against what, and where: books are named when there are few.
fn spread(
    params: &mut Params,
    finding: &PackedFinding,
    index: PatternIndex,
    pattern: &Pattern,
    context: &MessageContext<'_>,
) {
    let mut named: &[usize] = &[];
    let own = [usize::from(finding.book_idx().get())];
    if let Some(_name) = context.book_name
        && pattern.books <= NAMED_BOOKS
    {
        let listed = context
            .pattern_books
            .map_or(&[][..], |books| books.get(index));
        if pattern.books == 1 {
            named = &own;
        } else if listed.len() == usize::from(pattern.books) {
            named = listed;
        }
    }
    let book = |at: usize| match (named.get(at), context.book_name) {
        (Some(&index), Some(name)) => name(index),
        _ => String::new(),
    };
    params.set("count", pattern.numerator);
    params.set("total", pattern.denominator);
    params.set("books", u32::from(pattern.books));
    params.set("bookTotal", context.book_count);
    params.set("namedBooks", named.len());
    params.set("book1", book(0));
    params.set("book2", book(1));
}

fn convention(
    finding: &PackedFinding,
    index: PatternIndex,
    pattern: &Pattern,
    clusters: &[&Cluster],
    site: &str,
    context: &MessageContext<'_>,
) -> Message {
    let digit = pattern.glyph.is_digits();
    let glyph = if digit && !site.is_empty() {
        site.to_owned()
    } else {
        glyph_text(pattern.glyph)
    };
    let glyph_source = if digit {
        "\\p{Nd}".to_owned()
    } else {
        escaped(&glyph)
    };
    let glyph_part = if digit {
        QueryPart::Class("digit")
    } else {
        text(&glyph)
    };
    let unnamed_digit = digit && site.is_empty();
    let mut params = Params::default();
    let mut queries: Vec<Query> = Vec::new();
    let usual = pattern.usual;
    let id = match pattern.key {
        PatternKey::Placement {
            side: Side::Both, ..
        } => {
            params.set("glyph", glyph.as_str());
            about!(
                &mut params,
                "glyph",
                if unnamed_digit { "" } else { &glyph }
            );
            if digit {
                params.set("glyphKind", "digit");
            }
            params.set("digit", digit);
            spread(&mut params, finding, index, pattern, context);
            queries.push(regex(
                Purpose::This,
                format!("\\p{{L}}{glyph_source}\\p{{L}}"),
                vec![
                    QueryPart::Class("letter"),
                    glyph_part,
                    QueryPart::Class("letter"),
                ],
            ));
            "convention.placement.inside"
        }
        PatternKey::Placement { side, class } => {
            let usual_class = match usual {
                Usual::Placement { class, .. } => Some(class),
                _ => None,
            };
            params.set("glyph", glyph.as_str());
            about!(
                &mut params,
                "glyph",
                if unnamed_digit { "" } else { &glyph }
            );
            if digit {
                params.set("glyphKind", "digit");
            }
            params.set("neighbor", touch(class));
            spread(&mut params, finding, index, pattern, context);
            params.set("usual", touch(usual_class.unwrap_or(class)));
            params.set(
                "usualCount",
                match usual {
                    Usual::Placement { count, .. } => count,
                    _ => 0,
                },
            );
            queries.extend(placed(site));
            queries.extend(beside(&glyph_source, &glyph_part, side, class, usual_class));
            match (side, digit) {
                (Side::Prev, false) => "convention.placement.follows",
                (Side::Prev, true) => "convention.placement.follows.digit",
                (_, false) => "convention.placement.precedes",
                (_, true) => "convention.placement.precedes.digit",
            }
        }
        PatternKey::BookRate { side, class, book } => {
            let (baseline_bp, other_books) = match usual {
                Usual::BookRate { baseline_bp, books } => (baseline_bp, books),
                _ => (0, 0),
            };
            let book = usize::from(book.get());
            params.set("glyph", glyph.as_str());
            about!(
                &mut params,
                "glyph",
                if unnamed_digit { "" } else { &glyph }
            );
            if digit {
                params.set("glyphKind", "digit");
            }
            params.set("digit", digit);
            params.set("neighbor", touch(class));
            params.set("count", pattern.numerator);
            params.set("total", pattern.denominator);
            params.set("rate", f64::from(pattern.share_bp) / 10000.0);
            params.set(
                "book",
                context
                    .book_name
                    .map_or_else(|| (book + 1).to_string(), |name| name(book)),
            );
            params.set("baseline", f64::from(baseline_bp) / 10000.0);
            params.set("otherBooks", other_books);
            queries.extend(placed(site));
            queries.extend(beside(&glyph_source, &glyph_part, side, class, None));
            if side == Side::Prev {
                "convention.bookRate.follows"
            } else {
                "convention.bookRate.precedes"
            }
        }
        PatternKey::ExactNeighbor(neighbor_key) => {
            let neighbor = scalar_text(neighbor_key);
            let (reversed, follower, usual_count, facing) = match usual {
                Usual::ExactNeighbor {
                    neighbor,
                    count,
                    reversed,
                    facing,
                } => (
                    if neighbor_key == pattern.glyph {
                        0
                    } else {
                        reversed
                    },
                    scalar_text(neighbor),
                    count,
                    facing,
                ),
                _ => (0, String::new(), 0, None),
            };
            let directionless = [pattern.glyph, neighbor_key]
                .iter()
                .any(|key| key.scalar().is_some_and(is_directionless_quote));
            let swapped =
                (!directionless || known(facing)) && reversed >= pattern.numerator && reversed >= 5;
            let pair = format!("{glyph}{neighbor}");
            let reversed_pair = format!("{neighbor}{glyph}");
            params.set("glyph", glyph.as_str());
            about!(&mut params, "glyph", &glyph);
            params.set("neighbor", neighbor.as_str());
            about!(&mut params, "neighbor", &neighbor);
            params.set("pair", pair.as_str());
            params.set("reversedPair", reversed_pair.as_str());
            spread(&mut params, finding, index, pattern, context);
            params.set("usual", follower.as_str());
            about!(&mut params, "usual", &follower);
            params.set("usualCount", usual_count);
            params.set("reversed", reversed);
            params.set("facing", facing_name(facing));
            queries.extend(query(Purpose::This, &pair));
            if reversed > 0 {
                queries.extend(query(Purpose::Alternative, &reversed_pair));
            }
            if !follower.is_empty() {
                queries.extend(query(Purpose::Others, &format!("{glyph}{follower}")));
            }
            if swapped {
                "convention.exactNeighbor.swapped"
            } else if reversed > 0 {
                "convention.exactNeighbor.alsoReversed"
            } else {
                "convention.exactNeighbor"
            }
        }
        PatternKey::PooledNeighbor(pool) => {
            params.set("glyph", glyph.as_str());
            about!(&mut params, "glyph", &glyph);
            params.set("pool", pool_name(pool));
            spread(&mut params, finding, index, pattern, context);
            queries.extend(query(Purpose::This, site));
            "convention.pooledNeighbor"
        }
        PatternKey::RunShape { .. } => {
            let exact = clusters
                .iter()
                .copied()
                .find(|cluster| cluster_text(cluster) == site);
            let (common, reordered) = usual_cluster(clusters, site);
            let shape = match usual {
                Usual::RunShape { bucket, count, .. } => Some((bucket, count)),
                _ => None,
            };
            let swap = reordered
                && common.is_some_and(|common| {
                    let directionless = common
                        .atoms
                        .iter()
                        .any(|atom| atom.scalar().is_some_and(is_directionless_quote));
                    !directionless
                        || (known(common.facing)
                            && exact.is_some_and(|exact| exact.facing == common.facing))
                });
            let common_text = common.map(cluster_text).unwrap_or_default();
            params.set("glyph", glyph.as_str());
            about!(&mut params, "glyph", &glyph);
            params.set("cluster", site);
            params.set("clusterCount", exact.map_or(0, |exact| exact.count));
            spread(&mut params, finding, index, pattern, context);
            params.set("usualCluster", common_text.as_str());
            params.set("usualClusterCount", common.map_or(0, |common| common.count));
            params.set(
                "usualSize",
                shape.map_or(1, |(bucket, _)| u32::from(bucket)),
            );
            params.set("usualShapeCount", shape.map_or(0, |(_, count)| count));
            params.set(
                "facing",
                facing_name(common.and_then(|common| common.facing)),
            );
            queries.extend(query(Purpose::This, site));
            queries.extend(query(
                if reordered {
                    Purpose::Alternative
                } else {
                    Purpose::Others
                },
                &common_text,
            ));
            if swap {
                "convention.runShape.swapped"
            } else if common.is_none() {
                "convention.runShape"
            } else if reordered {
                "convention.runShape.reordered"
            } else {
                "convention.runShape.common"
            }
        }
        PatternKey::Rarity => {
            let (other, usual_count, lookalike) = match usual {
                Usual::Rarity {
                    glyph,
                    count,
                    lookalike,
                } => (glyph, count, lookalike),
                _ => (None, 0, false),
            };
            let usual_text = other.map(glyph_text).unwrap_or_default();
            params.set("glyph", glyph.as_str());
            about!(&mut params, "glyph", &glyph);
            spread(&mut params, finding, index, pattern, context);
            params.set("hasUsual", other.is_some());
            params.set("usual", usual_text.as_str());
            about!(&mut params, "usual", &usual_text);
            params.set("usualCount", usual_count);
            params.set(
                "named",
                name_of(pattern.glyph.raw()).is_some()
                    && other.is_some_and(|other| name_of(other.raw()).is_some()),
            );
            queries.extend(query(Purpose::This, &glyph));
            queries.extend(query(
                if lookalike {
                    Purpose::Alternative
                } else {
                    Purpose::Others
                },
                &usual_text,
            ));
            if lookalike {
                "convention.rarity.lookalike"
            } else {
                "convention.rarity"
            }
        }
        PatternKey::Casing { form: key_form, .. } => {
            let (usual_form, usual_count) = match usual {
                Usual::Casing { form, count } => (form, count),
                _ => (Form::Lower, 0),
            };
            let usual_word = if site.is_empty() {
                String::new()
            } else {
                spelled(site, usual_form)
            };
            let before = context.before;
            let after = before.and_then(|before| terminal(context.terminals?, before));
            let before_text = before.map(|b| String::from(b.glyph)).unwrap_or_default();
            params.set("word", site);
            params.set("form", form(key_form));
            params.set("usualForm", form(usual_form));
            params.set("usualWord", usual_word.as_str());
            params.set("usualCount", usual_count);
            params.set("before", before_text.as_str());
            about!(&mut params, "before", &before_text);
            params.set("beforeContext", before.map_or("bare", before_context));
            params.set(
                "beforeLower",
                after.map_or(0, |after| after.cased - after.upper),
            );
            params.set("beforeCased", after.map_or(0, |after| after.cased));
            spread(&mut params, finding, index, pattern, context);
            queries = match before {
                None => after_word(site, &usual_word),
                Some(before) => after_mark(
                    &text(&before_text),
                    before_context(before),
                    site,
                    &usual_word,
                    key_form == Form::Lower,
                ),
            };
            if after.is_none() {
                "convention.casing"
            } else {
                "convention.casing.afterMark"
            }
        }
        PatternKey::WordLength { .. } => {
            params.set("word", site);
            params.set("count", pattern.numerator);
            queries.extend(literal(Purpose::This, site, false, true));
            "convention.wordLength"
        }
        PatternKey::Doubled { separated, .. } => {
            params.set("word", first_word(site));
            params.set("text", site);
            spread(&mut params, finding, index, pattern, context);
            queries.extend(literal(Purpose::This, site, false, true));
            if separated {
                "convention.doubled.separated"
            } else {
                "convention.doubled.bare"
            }
        }
        PatternKey::LetterRun { length } => {
            let letter = glyph_text(pattern.glyph);
            let run = letter.repeat(usize::from(length));
            params.set("letter", letter.as_str());
            about!(&mut params, "letter", &letter);
            params.set("length", u32::from(length));
            params.set("atLeast", length == LETTER_RUN_MAX);
            params.set("run", run.as_str());
            params.set("word", site);
            params.set("count", pattern.numerator);
            params.set("total", pattern.denominator);
            queries.extend(literal(Purpose::This, &run, false, false));
            "convention.letterRun"
        }
        PatternKey::SentenceStart => {
            let usual_word = if site.is_empty() {
                String::new()
            } else {
                spelled(site, Form::Title)
            };
            params.set("glyph", glyph.as_str());
            about!(&mut params, "glyph", &glyph);
            params.set("word", site);
            params.set("usualWord", usual_word.as_str());
            spread(&mut params, finding, index, pattern, context);
            params.set("upper", pattern.denominator - pattern.numerator);
            queries = after_mark(&glyph_part, "bare", site, &usual_word, true);
            "convention.sentenceStart"
        }
    };
    Message {
        id,
        params,
        queries,
    }
}

fn terminal(terminals: &[TerminalCount], before: MarkBefore) -> Option<TerminalCount> {
    let context = usize::from(before.quoted) | usize::from(before.bracketed) << 1;
    let key = crate::FollowKey::in_context(ScalarKey::of(before.glyph), context);
    terminals.iter().copied().find(|count| count.key == key)
}

/// A number template as a number a reader recognizes: each `9` the next of
/// 1 2 3 … 9 0 1, a leading `0` kept: `9,999 → 1,234`, `099 → 012`.
fn number_sample(template: &str) -> String {
    let mut next = 0u32;
    template
        .chars()
        .map(|c| {
            if c == '9' {
                next += 1;
                char::from_digit(next % 10, 10).expect("a digit")
            } else {
                c
            }
        })
        .collect()
}

/// Every number of one template, with no digit group joined on either side.
fn number_query(purpose: Purpose, template: &str) -> Query {
    let source: String = template
        .chars()
        .map(|c| match c {
            '9' => "\\p{Nd}".to_owned(),
            '0' => "0".to_owned(),
            c => escaped(&c.to_string()),
        })
        .collect();
    let shape = template
        .chars()
        .map(|c| {
            if c == '9' {
                QueryPart::Class("digit")
            } else {
                QueryPart::Text(c.to_string())
            }
        })
        .collect();
    regex(
        purpose,
        format!("(?<!\\p{{Nd}}[,.'’\\p{{Zs}}]?){source}(?![,.'’\\p{{Zs}}]?\\p{{Nd}})"),
        shape,
    )
}

/// `describeProject`: the commonest member against the next, how many more
/// there are, and a search for every member but the commonest.
pub fn describe_project(project: &ProjectFinding, context: &MessageContext<'_>) -> Message {
    let members = &project.members;
    let (usual, other, rest) = (&members[0], &members[1], &members[2..]);
    let usual_text: String = usual.atoms.iter().collect();
    let other_text: String = other.atoms.iter().collect();
    let named: Vec<String> = match context.book_name {
        Some(name) if other.books.len() <= usize::from(NAMED_BOOKS) => other
            .books
            .iter()
            .map(|book| name(usize::from(book.get())))
            .collect(),
        _ => Vec::new(),
    };
    let mut params = Params::default();
    let mut queries = Vec::new();
    let tail = |params: &mut Params| {
        params.set("otherBooks", other.books.len());
        params.set("bookTotal", context.book_count);
        params.set("namedBooks", named.len());
        params.set("book1", named.first().cloned().unwrap_or_default());
        params.set("book2", named.get(1).cloned().unwrap_or_default());
        params.set("rest", rest.len());
    };
    let id = match project.key {
        ProjectKey::NumberShapes { digits } => {
            params.set("digits", u32::from(digits));
            params.set("usual", number_sample(&usual_text));
            params.set("usualCount", usual.count);
            params.set("other", number_sample(&other_text));
            params.set("otherCount", other.count);
            tail(&mut params);
            for member in &members[1..] {
                let member: String = member.atoms.iter().collect();
                queries.push(number_query(Purpose::This, &member));
            }
            queries.push(number_query(Purpose::Others, &usual_text));
            "project.numberShapes"
        }
        ProjectKey::MixedQuotes { placement, .. } => {
            let inside = placement == QuotePlacement::Inside;
            let search = |purpose: Purpose, member: &str| -> Option<Query> {
                if inside {
                    Some(regex(
                        purpose,
                        format!("\\p{{L}}{}\\p{{L}}", escaped(member)),
                        vec![
                            QueryPart::Class("letter"),
                            text(member),
                            QueryPart::Class("letter"),
                        ],
                    ))
                } else {
                    query(purpose, member)
                }
            };
            params.set("inWord", inside);
            params.set("usual", usual_text.as_str());
            about!(&mut params, "usual", &usual_text);
            params.set("usualCount", usual.count);
            params.set("other", other_text.as_str());
            about!(&mut params, "other", &other_text);
            params.set("otherCount", other.count);
            tail(&mut params);
            for member in &members[1..] {
                let member: String = member.atoms.iter().collect();
                queries.extend(search(Purpose::This, &member));
            }
            queries.extend(search(Purpose::Others, &usual_text));
            "project.mixedQuotes"
        }
    };
    Message {
        id,
        params,
        queries,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mark_before_follows_the_ride_rule() {
        let mark =
            |text: &str, at: usize| mark_before(text, at).map(|m| (m.glyph, m.quoted, m.bracketed));
        assert_eq!(mark("them; He", 6), Some((';', false, false)));
        assert_eq!(mark("said, \"Name", 7), Some((',', true, false)));
        assert_eq!(mark("forever.) to", 10), Some(('.', false, true)));
        assert_eq!(mark("one. (Two", 6), Some(('.', false, false)));
        assert_eq!(mark("said \"Go", 6), None);
        assert_eq!(mark("e\u{301} Go", 4), None);
        assert_eq!(mark("  Go", 2), None);
    }

    #[test]
    fn first_word_runs_through_inner_apostrophes() {
        assert_eq!(first_word("Moses, Moses"), "Moses");
        assert_eq!(first_word("don't don't"), "don't");
        assert_eq!(first_word("L’Or’ x"), "L’Or");
        assert_eq!(first_word("'tis"), "");
    }

    #[test]
    fn spelled_and_samples_and_escapes() {
        assert_eq!(spelled("ΟΔΟΣ", Form::Lower), "οδος");
        assert_eq!(spelled("straße", Form::Upper), "STRASSE");
        assert_eq!(spelled("ǆungla", Form::Title), "Ǆungla");
        assert_eq!(spelled("word", Form::Mixed), "");
        assert_eq!(number_sample("9,999"), "1,234");
        assert_eq!(number_sample("99 999"), "12 345");
        assert_eq!(number_sample("099"), "012");
        assert_eq!(number_sample("9999999999"), "1234567890");
        assert_eq!(escaped("a.b\u{200c}—"), "a\\.b\\u{200c}—");
    }
}
