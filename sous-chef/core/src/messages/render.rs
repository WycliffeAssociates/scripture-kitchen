//! A catalog's ICU MessageFormat strings, parsed and rendered in English as
//! `intl-messageformat` renders them with `en` and the tags given.
//!
//! ```text
//! {count, plural, =1 {Once.} other {# times.}}   count 2165     → "2,165 times."
//! {rate, number, ::percent .#}                    rate 0.0123    → "1.2%"
//! {count}                                         count 2165     → "2165"
//! <g>{glyph}</g>                                  Tags::Keep     → "<g>—</g>"
//!                                                 Tags::Strip    → "—"
//! ```
//!
//! A number argument formats as `Intl.NumberFormat("en-US", style)` does: the
//! shortest digits that round-trip, rounded half away from zero, grouped by
//! threes. A plain `{name}` is `String(value)`, as `intl-messageformat`
//! writes it, with no grouping.

use std::collections::BTreeMap;

use super::{Message, Value};

/// One piece of a parsed ICU message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Text(String),
    /// `{name}`, or `{name, kind}` and `{name, kind, style}`.
    Arg {
        name: String,
        kind: Option<String>,
        style: Option<String>,
    },
    /// `#`, the number of the plural it stands in.
    Pound,
    /// `<g>…</g>`.
    Glyph(Vec<Node>),
    Choice {
        name: String,
        plural: bool,
        branches: Vec<(String, Vec<Node>)>,
    },
}

/// An ICU message as a tree, refusing unbalanced braces or tags, a tag other
/// than `<g>`, and a `select` or `plural` with no `other` or a selector twice.
pub fn parse_icu(text: &str) -> Result<Vec<Node>, String> {
    let mut icu = Icu {
        text: text.as_bytes(),
        at: 0,
    };
    let nodes = icu.message(false)?;
    if icu.at != icu.text.len() {
        return Err(format!("a stray `}}` at byte {}", icu.at));
    }
    Ok(nodes)
}

struct Icu<'a> {
    text: &'a [u8],
    at: usize,
}

impl Icu<'_> {
    /// Text, tags and arguments up to an unmatched `}`, the `</g>` that
    /// closes `in_tag`, or the end. A tag opened in a branch closes in it, as
    /// `intl-messageformat` requires.
    fn message(&mut self, in_tag: bool) -> Result<Vec<Node>, String> {
        let mut nodes = Vec::new();
        let mut text = Vec::new();
        let flush = |text: &mut Vec<u8>, nodes: &mut Vec<Node>| {
            if !text.is_empty() {
                let run = String::from_utf8(std::mem::take(text)).expect("split at ASCII");
                nodes.push(Node::Text(run));
            }
        };
        while let Some(&byte) = self.text.get(self.at) {
            let rest = &self.text[self.at..];
            match byte {
                b'}' => break,
                b'{' => {
                    flush(&mut text, &mut nodes);
                    self.at += 1;
                    nodes.push(self.argument()?);
                }
                b'#' => {
                    flush(&mut text, &mut nodes);
                    self.at += 1;
                    nodes.push(Node::Pound);
                }
                b'<' if rest.starts_with(b"</g>") => {
                    if !in_tag {
                        return Err(format!("a `</g>` with no `<g>` at byte {}", self.at));
                    }
                    flush(&mut text, &mut nodes);
                    self.at += 4;
                    return Ok(nodes);
                }
                b'<' if rest.starts_with(b"<g>") => {
                    flush(&mut text, &mut nodes);
                    self.at += 3;
                    nodes.push(Node::Glyph(self.message(true)?));
                }
                b'<' => return Err(format!("a tag other than `<g>` at byte {}", self.at)),
                // `'{` quotes a brace and `'<` a tag; the catalog needs neither.
                b'\'' if matches!(rest.get(1), Some(b'{' | b'}' | b'<' | b'#' | b'\'')) => {
                    return Err("a quoted brace, tag or apostrophe".into());
                }
                _ => {
                    text.push(byte);
                    self.at += 1;
                }
            }
        }
        if in_tag {
            return Err(format!("a `<g>` never closed before byte {}", self.at));
        }
        flush(&mut text, &mut nodes);
        Ok(nodes)
    }

    fn word(&mut self) -> String {
        while self.text.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
        let start = self.at;
        while self
            .text
            .get(self.at)
            .is_some_and(|b| !b",{}".contains(b) && !b.is_ascii_whitespace())
        {
            self.at += 1;
        }
        let word = String::from_utf8_lossy(&self.text[start..self.at]).into_owned();
        while self.text.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
        word
    }

    fn eat(&mut self, byte: u8) -> Result<(), String> {
        if self.text.get(self.at) == Some(&byte) {
            self.at += 1;
            Ok(())
        } else {
            Err(format!("expected `{}` at byte {}", byte as char, self.at))
        }
    }

    /// After a `{`: `name`, `name, type`, `name, type, style`, or a
    /// `select`/`plural` with its branches, through the closing `}`.
    fn argument(&mut self) -> Result<Node, String> {
        let name = self.word();
        if name.is_empty() {
            return Err(format!("an argument with no name at byte {}", self.at));
        }
        if self.text.get(self.at) == Some(&b'}') {
            self.at += 1;
            return Ok(Node::Arg {
                name,
                kind: None,
                style: None,
            });
        }
        self.eat(b',')?;
        let kind = self.word();
        match kind.as_str() {
            "select" | "plural" | "selectordinal" => {
                self.eat(b',')?;
                let mut branches: Vec<(String, Vec<Node>)> = Vec::new();
                loop {
                    let selector = self.word();
                    if selector.is_empty() {
                        break;
                    }
                    if selector.starts_with("offset:") {
                        return Err(format!("`{name}` has an offset"));
                    }
                    if branches.iter().any(|(s, _)| *s == selector) {
                        return Err(format!("`{name}` names `{selector}` twice"));
                    }
                    self.eat(b'{')?;
                    let branch = self.message(false)?;
                    self.eat(b'}')?;
                    branches.push((selector, branch));
                }
                if !branches.iter().any(|(s, _)| s == "other") {
                    return Err(format!("`{name}` has no `other` branch"));
                }
                self.eat(b'}')?;
                Ok(Node::Choice {
                    name,
                    plural: kind != "select",
                    branches,
                })
            }
            "number" | "date" | "time" => {
                let style = if self.text.get(self.at) == Some(&b',') {
                    self.at += 1;
                    let start = self.at;
                    while self.text.get(self.at).is_some_and(|b| *b != b'}') {
                        self.at += 1;
                    }
                    let style = String::from_utf8_lossy(&self.text[start..self.at]);
                    Some(style.trim().to_owned())
                } else {
                    None
                };
                self.eat(b'}')?;
                Ok(Node::Arg {
                    name,
                    kind: Some(kind),
                    style,
                })
            }
            other => Err(format!("`{name}` has an unknown type `{other}`")),
        }
    }
}

/// Whether a rendered `<g>` keeps its tags around the glyph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tags {
    Keep,
    Strip,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogError {
    /// The JSON is not one object of `{ headline, details }` string pairs.
    Shape(String),
    /// An entry's string does not parse as ICU MessageFormat.
    Icu {
        id: String,
        tier: &'static str,
        why: String,
    },
    /// The message's id has no entry.
    UnknownId(String),
    /// A string reads a parameter the message does not carry, or formats it
    /// in a way this renderer does not do.
    Render {
        id: String,
        tier: &'static str,
        why: String,
    },
}

impl std::fmt::Display for CatalogError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Shape(why) => write!(f, "the catalog: {why}"),
            Self::Icu { id, tier, why } => write!(f, "{id} {tier}: {why}"),
            Self::UnknownId(id) => write!(f, "no catalog entry for {id}"),
            Self::Render { id, tier, why } => write!(f, "{id} {tier}: {why}"),
        }
    }
}

impl std::error::Error for CatalogError {}

/// A parsed catalog: one headline and one details string per id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Catalog {
    entries: BTreeMap<String, Entry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    text: [String; 2],
    nodes: [Vec<Node>; 2],
}

const TIERS: [&str; 2] = ["headline", "details"];

impl Catalog {
    /// `sous-messages.en.json`'s shape: a flat object of `{ "headline",
    /// "details" }` objects, nothing else in an entry.
    pub fn parse(json: &str) -> Result<Self, CatalogError> {
        let mut chars = json.trim().chars().peekable();
        let Json::Obj(entries) = value(&mut chars)? else {
            return Err(CatalogError::Shape("the catalog is one object".into()));
        };
        let mut out = BTreeMap::new();
        for (id, entry) in entries {
            let Json::Obj(mut tiers) = entry else {
                return Err(CatalogError::Shape(format!(
                    "{id} is not a {{ headline, details }} object"
                )));
            };
            let mut take = |tier: &'static str| match tiers.remove(tier) {
                Some(Json::Str(text)) => {
                    let nodes = parse_icu(&text).map_err(|why| CatalogError::Icu {
                        id: id.clone(),
                        tier,
                        why,
                    })?;
                    Ok((text, nodes))
                }
                _ => Err(CatalogError::Shape(format!("{id} has no {tier} string"))),
            };
            let (headline, headline_nodes) = take("headline")?;
            let (details, details_nodes) = take("details")?;
            if !tiers.is_empty() {
                return Err(CatalogError::Shape(format!(
                    "{id} has keys beside headline and details"
                )));
            }
            out.insert(
                id,
                Entry {
                    text: [headline, details],
                    nodes: [headline_nodes, details_nodes],
                },
            );
        }
        Ok(Self { entries: out })
    }

    /// Every id with its headline and details as written, by id.
    pub fn entries(&self) -> impl Iterator<Item = (&str, [&str; 2])> {
        self.entries.iter().map(|(id, entry)| {
            (
                id.as_str(),
                [entry.text[0].as_str(), entry.text[1].as_str()],
            )
        })
    }

    /// One id's headline and details, parsed.
    pub fn nodes(&self, id: &str) -> Option<[&[Node]; 2]> {
        self.entries
            .get(id)
            .map(|entry| [entry.nodes[0].as_slice(), entry.nodes[1].as_slice()])
    }
}

/// The message's headline and details in English.
pub fn render(
    message: &Message,
    catalog: &Catalog,
    tags: Tags,
) -> Result<(String, String), CatalogError> {
    let [headline, details] = catalog
        .nodes(message.id)
        .ok_or_else(|| CatalogError::UnknownId(message.id.to_owned()))?;
    let tier = |at: usize, nodes: &[Node]| {
        let mut out = String::new();
        write(&mut out, nodes, message, None, tags).map_err(|why| CatalogError::Render {
            id: message.id.to_owned(),
            tier: TIERS[at],
            why,
        })?;
        Ok::<_, CatalogError>(out)
    };
    Ok((tier(0, headline)?, tier(1, details)?))
}

fn param<'m>(message: &'m Message, name: &str) -> Result<&'m Value, String> {
    message
        .params
        .get(name)
        .ok_or_else(|| format!("no parameter `{name}`"))
}

/// `String(value)`, and `''` for `false`, as `intl-messageformat` writes a
/// plain argument.
fn plain(value: &Value) -> String {
    match value {
        Value::Str(text) => text.clone(),
        Value::Num(n) => {
            let mut out = String::new();
            super::json::number(&mut out, *n);
            out
        }
        Value::Bool(true) => "true".to_owned(),
        Value::Bool(false) => String::new(),
    }
}

fn write(
    out: &mut String,
    nodes: &[Node],
    message: &Message,
    pound: Option<f64>,
    tags: Tags,
) -> Result<(), String> {
    for node in nodes {
        match node {
            Node::Text(text) => out.push_str(text),
            Node::Pound => match pound {
                Some(n) => out.push_str(&format_number(n, &NumberStyle::DECIMAL)),
                None => out.push('#'),
            },
            Node::Glyph(inner) => {
                if tags == Tags::Keep {
                    out.push_str("<g>");
                }
                write(out, inner, message, pound, tags)?;
                if tags == Tags::Keep {
                    out.push_str("</g>");
                }
            }
            Node::Arg { name, kind, style } => {
                let value = param(message, name)?;
                match kind.as_deref() {
                    None => out.push_str(&plain(value)),
                    Some("number") => {
                        let style = NumberStyle::parse(style.as_deref())?;
                        let n = value
                            .as_num()
                            .ok_or_else(|| format!("`{name}` is no number"))?;
                        out.push_str(&format_number(n, &style));
                    }
                    Some(other) => return Err(format!("`{name}` is a {other}, never rendered")),
                }
            }
            Node::Choice {
                name,
                plural,
                branches,
            } => {
                let value = param(message, name)?;
                let branch = |selector: &str| {
                    branches
                        .iter()
                        .find_map(|(s, branch)| (s == selector).then_some(branch))
                };
                let other = branch("other").expect("the parser requires `other`");
                if *plural {
                    let n = value
                        .as_num()
                        .ok_or_else(|| format!("`{name}` is no number"))?;
                    let exact = branch(&format!("={}", plain(value)));
                    let chosen = exact.or_else(|| branch(english_plural(n))).unwrap_or(other);
                    write(out, chosen, message, Some(n), tags)?;
                } else {
                    write(
                        out,
                        branch(&plain(value)).unwrap_or(other),
                        message,
                        pound,
                        tags,
                    )?;
                }
            }
        }
    }
    Ok(())
}

/// `Intl.PluralRules("en").select`: `one` for a number that shows as 1 with
/// no fraction digits.
pub fn english_plural(n: f64) -> &'static str {
    if format_number(n.abs(), &NumberStyle::DECIMAL) == "1" {
        "one"
    } else {
        "other"
    }
}

/// An `Intl.NumberFormat` style the catalog asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NumberStyle {
    pub percent: bool,
    pub min_fraction: usize,
    pub max_fraction: usize,
}

impl NumberStyle {
    pub const DECIMAL: Self = Self {
        percent: false,
        min_fraction: 0,
        max_fraction: 3,
    };

    /// `{n, number}`, `percent`, `integer`, or a `::` skeleton of `percent`
    /// and one fraction stem (`.#`, `.00`, `.0#`).
    pub fn parse(style: Option<&str>) -> Result<Self, String> {
        let Some(style) = style else {
            return Ok(Self::DECIMAL);
        };
        match style {
            "percent" => {
                return Ok(Self {
                    percent: true,
                    min_fraction: 0,
                    max_fraction: 0,
                });
            }
            "integer" => {
                return Ok(Self {
                    percent: false,
                    min_fraction: 0,
                    max_fraction: 0,
                });
            }
            _ => {}
        }
        let skeleton = style
            .strip_prefix("::")
            .ok_or_else(|| format!("the number style `{style}`"))?;
        let mut out = Self::DECIMAL;
        let mut fraction = None;
        for stem in skeleton.split_whitespace() {
            if stem == "percent" {
                out.percent = true;
            } else if let Some(digits) = stem.strip_prefix('.')
                && !digits.is_empty()
                && digits.trim_start_matches('0').chars().all(|c| c == '#')
            {
                let min = digits.len() - digits.trim_start_matches('0').len();
                fraction = Some((min, digits.len()));
            } else {
                return Err(format!("the number skeleton stem `{stem}`"));
            }
        }
        match fraction {
            Some((min, max)) => (out.min_fraction, out.max_fraction) = (min, max),
            None if out.percent => out.max_fraction = 0,
            None => {}
        }
        Ok(out)
    }
}

/// `Intl.NumberFormat("en-US", style).format(n)`.
pub fn format_number(n: f64, style: &NumberStyle) -> String {
    if n.is_nan() {
        return "NaN".to_owned();
    }
    let sign = if n.is_sign_negative() { "-" } else { "" };
    if n.is_infinite() {
        return format!("{sign}∞{}", if style.percent { "%" } else { "" });
    }
    let (mut digits, mut point) = if n == 0.0 {
        (vec![0u8], 1i32)
    } else {
        let scientific = format!("{:e}", n.abs());
        let (mantissa, exponent) = scientific.split_once('e').expect("an exponent");
        let digits = mantissa
            .bytes()
            .filter(u8::is_ascii_digit)
            .map(|b| b - b'0')
            .collect();
        (digits, exponent.parse::<i32>().expect("an exponent") + 1)
    };
    if style.percent {
        point += 2;
    }
    if point <= 0 {
        let mut padded = vec![0u8; (1 - point) as usize];
        padded.extend(&digits);
        digits = padded;
        point = 1;
    }
    while digits.len() < point as usize {
        digits.push(0);
    }
    let mut point = point as usize;
    let keep = point + style.max_fraction;
    if digits.len() > keep {
        let up = digits[keep] >= 5;
        digits.truncate(keep);
        if up {
            match digits.iter().rposition(|d| *d != 9) {
                Some(at) => {
                    digits[at] += 1;
                    digits[at + 1..].fill(0);
                }
                None => {
                    digits.fill(0);
                    digits.insert(0, 1);
                    point += 1;
                }
            }
        }
    }
    let (whole, fraction) = digits.split_at(point);
    let mut fraction = fraction.to_vec();
    while fraction.len() > style.min_fraction && fraction.last() == Some(&0) {
        fraction.pop();
    }
    while fraction.len() < style.min_fraction {
        fraction.push(0);
    }
    let whole: String = whole.iter().map(|d| char::from(b'0' + d)).collect();
    let whole = whole.trim_start_matches('0');
    let whole = if whole.is_empty() { "0" } else { whole };
    let mut grouped = String::new();
    for (at, c) in whole.chars().enumerate() {
        if at > 0 && (whole.len() - at) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(c);
    }
    let mut out = format!("{sign}{grouped}");
    if !fraction.is_empty() {
        out.push('.');
        out.extend(fraction.iter().map(|d| char::from(b'0' + d)));
    }
    if style.percent {
        out.push('%');
    }
    out
}

/// A JSON value as the catalog uses them: a string, or an object of values.
enum Json {
    Str(String),
    Obj(BTreeMap<String, Json>),
}

type Chars<'a> = std::iter::Peekable<std::str::Chars<'a>>;

fn skip(chars: &mut Chars<'_>) {
    while chars
        .next_if(|c| c.is_whitespace() || *c == ',' || *c == ':')
        .is_some()
    {}
}

fn hex4(chars: &mut Chars<'_>) -> Result<u32, CatalogError> {
    let hex: String = chars.by_ref().take(4).collect();
    u32::from_str_radix(&hex, 16).map_err(|_| CatalogError::Shape(format!("the escape \\u{hex}")))
}

fn string(chars: &mut Chars<'_>) -> Result<String, CatalogError> {
    if chars.next() != Some('"') {
        return Err(CatalogError::Shape("a key or value is no string".into()));
    }
    let mut s = String::new();
    loop {
        match chars
            .next()
            .ok_or_else(|| CatalogError::Shape("an unterminated string".into()))?
        {
            '"' => return Ok(s),
            '\\' => match chars
                .next()
                .ok_or_else(|| CatalogError::Shape("an unterminated escape".into()))?
            {
                'n' => s.push('\n'),
                't' => s.push('\t'),
                'r' => s.push('\r'),
                'b' => s.push('\u{8}'),
                'f' => s.push('\u{c}'),
                'u' => {
                    let mut unit = hex4(chars)?;
                    if (0xd800..0xdc00).contains(&unit)
                        && chars.next() == Some('\\')
                        && chars.next() == Some('u')
                    {
                        let low = hex4(chars)?;
                        unit =
                            0x10000 + ((unit - 0xd800) << 10) + (low.wrapping_sub(0xdc00) & 0x3ff);
                    }
                    s.push(
                        char::from_u32(unit)
                            .ok_or_else(|| CatalogError::Shape("a lone surrogate".into()))?,
                    );
                }
                other => s.push(other),
            },
            c => s.push(c),
        }
    }
}

fn value(chars: &mut Chars<'_>) -> Result<Json, CatalogError> {
    if chars.next_if_eq(&'{').is_none() {
        return string(chars).map(Json::Str);
    }
    let mut out = BTreeMap::new();
    loop {
        skip(chars);
        if chars.next_if_eq(&'}').is_some() {
            return Ok(Json::Obj(out));
        }
        let key = string(chars)?;
        skip(chars);
        let inner = value(chars)?;
        if out.insert(key.clone(), inner).is_some() {
            return Err(CatalogError::Shape(format!("{key} appears twice")));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::messages::Params;

    fn styled(style: &str) -> NumberStyle {
        NumberStyle::parse(Some(style)).unwrap()
    }

    #[test]
    fn numbers_format_as_en_us_intl_does() {
        let decimal = NumberStyle::DECIMAL;
        let cases = [
            (0.0, decimal, "0"),
            (2165.0, decimal, "2,165"),
            (1234567.0, decimal, "1,234,567"),
            (999.9996, decimal, "1,000"),
            (1.005, styled("::.##"), "1.01"),
            (3.45703125, styled("::.#"), "3.5"),
            (0.25, styled("::.#"), "0.3"),
            (0.0123, styled("percent"), "1%"),
            (0.005, styled("percent"), "1%"),
            (0.0123, styled("::percent .#"), "1.2%"),
            (0.9999, styled("::percent .#"), "100%"),
            (1.0, styled("::percent .#"), "100%"),
            (12.0, styled("::.00"), "12.00"),
            (-0.0, decimal, "-0"),
            (-2.5, styled("integer"), "-3"),
            (1e21, decimal, "1,000,000,000,000,000,000,000"),
            (0.0000004, decimal, "0"),
        ];
        for (n, style, want) in cases {
            assert_eq!(format_number(n, &style), want, "{n} {style:?}");
        }
    }

    #[test]
    fn a_message_renders_its_choices_numbers_and_tags() {
        let catalog = Catalog::parse(
            r#"{ "x": { "headline": "<g>{glyph}</g> {n, plural, =0 {never} =1 {once} other {# times, {rate, number, ::percent .#}}}.",
                        "details": "{flag, select, true {Yes {n}.} other {No.}} {kind, select, dash {A dash.} other {Other.}}" } }"#,
        )
        .unwrap();
        let mut params = Params::default();
        params.set("glyph", "—");
        params.set("n", 2165u32);
        params.set("rate", 0.0123);
        params.set("flag", true);
        params.set("kind", "dash");
        let message = Message {
            id: "x",
            params,
            queries: Vec::new(),
        };
        let (headline, details) = render(&message, &catalog, Tags::Keep).unwrap();
        assert_eq!(headline, "<g>—</g> 2,165 times, 1.2%.");
        assert_eq!(details, "Yes 2165. A dash.");
        let mut once = message.clone();
        once.params.set("n", 1u32);
        once.params.set("flag", false);
        once.params.set("kind", "quote");
        let (headline, details) = render(&once, &catalog, Tags::Strip).unwrap();
        assert_eq!(headline, "— once.");
        assert_eq!(details, "No. Other.");
        once.params.set("n", 0u32);
        assert_eq!(render(&once, &catalog, Tags::Strip).unwrap().0, "— never.");
        let unknown = Message { id: "y", ..message };
        assert!(matches!(
            render(&unknown, &catalog, Tags::Keep),
            Err(CatalogError::UnknownId(_))
        ));
    }
}
