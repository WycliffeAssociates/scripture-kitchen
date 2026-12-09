//! `pairing-align/1` (the editor's export) in and out of
//! an [`Overlay`]. A source word is its MACULA id in the verse as a string
//! (`"3"`, Hebrew `"3.1"`, an implied article `"3.1h"`; [`SourceId`]), a
//! target word its 0-based index; `/0` named sources by the lab's position. A record's `links` are `v` and `p` entries, `none` its `x`
//! entries. Two things do not carry over: a `p` confidence is stored as the
//! pack's byte, so 0.93 comes back as 237/255 = 0.9294…, and a cleared word
//! (`-`) has no spelling in `pairing-align/1`, so export leaves it out (as the
//! editor does).

use serde_json::{Value, json};

use crate::address::VerseRef;
use crate::edit::{Overlay, OverlayMeta};
use crate::hash::{hex, unhex};
use crate::pack::{Link, Row, SourceId, Status, quantise};
use crate::{Error, Result};

pub const FORMAT: &str = "pairing-align/1";

fn bad(line: usize, what: &str) -> Error {
    Error::Format(format!("{FORMAT} line {line}: {what}"))
}

fn source(v: &Value, line: usize) -> Result<SourceId> {
    v.as_str()
        .ok_or_else(|| bad(line, "a source word is not a string"))?
        .parse()
        .map_err(|e: Error| bad(line, &e.to_string()))
}

fn index(v: &Value, line: usize) -> Result<u16> {
    v.as_u64()
        .and_then(|n| u16::try_from(n).ok())
        .ok_or_else(|| bad(line, "a word index is not a small whole number"))
}

impl Overlay {
    /// Reads an export: the header line, then one verse per line. A verse
    /// given twice keeps the later line, as the log does.
    pub fn from_pairing_align(text: &str) -> Result<Overlay> {
        let mut lines = text
            .lines()
            .enumerate()
            .filter(|(_, l)| !l.trim().is_empty());
        let (_, head) = lines.next().ok_or_else(|| bad(1, "empty"))?;
        let head: Value = serde_json::from_str(head).map_err(|e| bad(1, &e.to_string()))?;
        if head["format"] != FORMAT {
            return Err(bad(1, "the header's format is not pairing-align/1"));
        }
        let s = |k: &str| head[k].as_str().unwrap_or_default().to_string();
        let mut o = Overlay::new(OverlayMeta {
            base: None,
            corpus: s("corpus"),
            source: s("source"),
            target: s("target"),
        });
        for (n, l) in lines {
            let line = n + 1;
            let r: Value = serde_json::from_str(l).map_err(|e| bad(line, &e.to_string()))?;
            let verse = VerseRef::parse(r["ref"].as_str().ok_or_else(|| bad(line, "no ref"))?)?;
            let hash = |k: &str| {
                r[k].as_str()
                    .and_then(unhex)
                    .ok_or_else(|| bad(line, &format!("{k} is not 16 hex digits")))
            };
            let mut links = Vec::new();
            for l in r["links"].as_array().into_iter().flatten() {
                let a = l
                    .as_array()
                    .ok_or_else(|| bad(line, "a link is not an array"))?;
                let at = |k: usize| a.get(k).unwrap_or(&Value::Null);
                let (src, tgt) = (source(at(0), line)?, index(at(1), line)?);
                let (status, conf) = match (a.get(2).and_then(Value::as_str), a.get(3)) {
                    (Some("v"), None) => (Status::Vetted, None),
                    (Some("p"), None) => (Status::Proposed, None),
                    (Some("p"), Some(c)) => {
                        let c = c
                            .as_f64()
                            .ok_or_else(|| bad(line, "a confidence is not a number"))?;
                        (Status::Proposed, Some(quantise(c as f32)))
                    }
                    _ => {
                        return Err(bad(
                            line,
                            "a link is not [s, t, \"v\"] or [s, t, \"p\", c?]",
                        ));
                    }
                };
                links.push(Link {
                    src,
                    tgt: Some(tgt),
                    status,
                    conf,
                });
            }
            for s in r["none"].as_array().into_iter().flatten() {
                links.push(Link {
                    src: source(s, line)?,
                    tgt: None,
                    status: Status::VettedNone,
                    conf: None,
                });
            }
            o.push(Row {
                verse,
                src_hash: hash("src")?,
                tgt_hash: hash("trg")?,
                links,
            })?;
        }
        Ok(o)
    }

    /// Writes the edits in force as an export, `exported` the header's time stamp.
    pub fn to_pairing_align(&self, exported: &str) -> String {
        let m = &self.meta;
        // Built by hand to keep the editor's key order.
        let mut out = format!(
            "{{\"format\":{},\"corpus\":{},\"source\":{},\"target\":{},\"exported\":{}}}\n",
            json!(FORMAT),
            json!(m.corpus),
            json!(m.source),
            json!(m.target),
            json!(exported)
        );
        for e in self.latest() {
            let mut links = Vec::new();
            let mut none = Vec::new();
            for l in &e.links {
                match (l.status, l.tgt, l.conf) {
                    (Status::Vetted, Some(t), _) => links.push(json!([l.src.to_string(), t, "v"])),
                    (Status::Proposed, Some(t), None) => {
                        links.push(json!([l.src.to_string(), t, "p"]))
                    }
                    (Status::Proposed, Some(t), Some(q)) => {
                        links.push(json!([l.src.to_string(), t, "p", f64::from(q) / 255.0]))
                    }
                    (Status::VettedNone, ..) => none.push(l.src.to_string()),
                    _ => {}
                }
            }
            if links.is_empty() && none.is_empty() {
                continue;
            }
            out.push_str(&format!(
                "{{\"ref\":{},\"src\":{},\"trg\":{},\"links\":{}",
                json!(e.verse.to_string()),
                json!(hex(&e.src_hash)),
                json!(hex(&e.tgt_hash)),
                Value::Array(links)
            ));
            if !none.is_empty() {
                out.push_str(&format!(",\"none\":{}", json!(none)));
            }
            out.push_str("}\n");
        }
        out
    }
}
