//! An address in as a JS object, the answer out as JSON: the two halves of
//! [`crate::resolve`], and of galley's `Galley.resolve` and `resolveOf`.
//!
//! ```text
//! resolve(text, { kind: "verses", from: { chapter: 1, verse: 2 }, to: { chapter: 1, verse: 2 } })
//!   → {"found":{"from":8,"to":19,"opening":5,"covers":{…},"coarser":false}}
//! ```
//!
//! The JSON is `testData/resolve/cases.json`'s `expect`, in bytes unless the
//! caller asks for `utf16`. Errors are `String`s, as in [`crate::options`].

use mise::utf16::Utf16Table;
use serde_json::{Value, json};
use usfm_onion::resolve::{Address, Missing, Point, Resolution, Segment};
use wasm_bindgen::JsValue;

use crate::options::get;

/// Sefer's `Address` off a JS object. A `book` key is ignored: the book is the
/// caller's to match.
pub fn address(value: &JsValue) -> Result<Address, String> {
    let kind = get(Some(value), "kind").and_then(|kind| kind.as_string());
    match kind.as_deref() {
        Some("book") => Ok(Address::Book),
        Some("intro") => Ok(Address::Intro),
        Some("chapters") => Ok(Address::Chapters {
            from: number(value, "from", "chapter", 1)?,
            to: number(value, "to", "chapter", 1)?,
        }),
        Some("verses") => Ok(Address::Verses {
            from: point(value, "from")?,
            to: point(value, "to")?,
        }),
        _ => Err(
            "resolve: an address's kind is \"book\", \"intro\", \"chapters\" or \"verses\""
                .to_string(),
        ),
    }
}

fn point(value: &JsValue, end: &str) -> Result<Point, String> {
    let point =
        get(Some(value), end).ok_or_else(|| format!("resolve: a verses address needs {end}"))?;
    let segment = match get(Some(&point), "segment") {
        None => None,
        Some(segment) => Some(
            segment
                .as_string()
                .and_then(|segment| Segment::parse(segment.as_bytes()))
                .ok_or_else(|| "resolve: a segment is one lowercase letter".to_string())?,
        ),
    };
    Ok(Point {
        chapter: number(&point, "chapter", "chapter", 1)?,
        verse: number(&point, "verse", "verse", 0)?,
        segment,
    })
}

/// A chapter or verse number: a whole number from `low`, as the `Toc`'s u16
/// holds. A chapter is from 1; a verse is from 0, the chapter's title.
fn number(value: &JsValue, key: &str, what: &str, low: u16) -> Result<u16, String> {
    get(Some(value), key)
        .and_then(|n| n.as_f64())
        .filter(|n| n.fract() == 0.0 && *n >= f64::from(low) && *n <= f64::from(u16::MAX))
        .map(|n| n as u16)
        .ok_or_else(|| format!("resolve: {key} must be a {what} number from {low}"))
}

/// The answer as JSON, in UTF-16 code units when a `table` is given.
pub fn json(answer: &Resolution, table: Option<&Utf16Table>) -> String {
    let at = |byte: u32| table.map_or(byte, |table| table.to_utf16(byte));
    let value = match answer {
        Resolution::Found {
            span,
            opening,
            covers,
            coarser,
            para,
        } => {
            let mut found = json!({
                "from": at(span.start), "to": at(span.end), "opening": at(*opening),
                "covers": address_json(covers), "coarser": coarser,
            });
            if let Some(para) = para {
                found["para"] = json!({ "from": at(para.start), "to": at(para.end) });
            }
            json!({ "found": found })
        }
        Resolution::Missing { missing, within } => {
            let mut out = json!({ "missing": match missing {
                Missing::Intro => "intro",
                Missing::Chapter => "chapter",
                Missing::Verse => "verse",
            }});
            if let Some(within) = within {
                out["within"] = json!({ "from": at(within.start), "to": at(within.end) });
            }
            out
        }
        Resolution::Ambiguous(candidates) => json!({ "ambiguous": candidates
            .iter()
            .map(|c| {
                let mut one = json!({ "from": at(c.span.start), "to": at(c.span.end), "opening": at(c.opening) });
                if let Some(para) = &c.para {
                    one["para"] = json!({ "from": at(para.start), "to": at(para.end) });
                }
                one
            })
            .collect::<Vec<_>>() }),
    };
    value.to_string()
}

/// An address as the JSON `resolve` answers with: Sefer's `Address` shape,
/// without its book.
pub fn address_json(address: &Address) -> Value {
    let point = |point: &Point| {
        let mut out = json!({ "chapter": point.chapter, "verse": point.verse });
        if let Some(segment) = &point.segment {
            out["segment"] = json!(segment.to_string());
        }
        out
    };
    match address {
        Address::Book => json!({ "kind": "book" }),
        Address::Intro => json!({ "kind": "intro" }),
        Address::Chapters { from, to } => json!({ "kind": "chapters", "from": from, "to": to }),
        Address::Verses { from, to } => {
            json!({ "kind": "verses", "from": point(from), "to": point(to) })
        }
    }
}
