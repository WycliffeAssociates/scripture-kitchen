//! ```text
//! <sentence><p>…</p>
//!   <wg class="cl" rule="S-V-O"><wg class="np" role="s"><w xml:id="n40001002001" …>…</w></wg>…</wg>
//! </sentence>
//!   → Sentence { items: [Node(XNode { compound: false, attrs: [("class", "cl"), ("rule", "S-V-O")],
//!                                     items: [Node(XNode { attrs: [("class", "np"), ("role", "s")], items: [Word(row)] }), …] })] }
//! ```
//!
//! A `<c>` is a node too (`compound`). `<p>`, milestones and text are skipped: the words
//! come from the TSV, matched by `xml:id`.

use std::collections::BTreeMap;

pub enum Item {
    Node(XNode),
    /// The TSV row of a `<w>`.
    Word(usize),
}

pub struct XNode {
    pub compound: bool,
    pub attrs: Vec<(String, String)>,
    pub items: Vec<Item>,
}

pub struct Sentence {
    pub items: Vec<Item>,
}

fn decode(raw: &str) -> Result<String, String> {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(at) = rest.find(['&', '\t', '\n', '\r']) {
        out.push_str(&rest[..at]);
        if !rest[at..].starts_with('&') {
            out.push(' ');
            rest = &rest[at + 1..];
            continue;
        }
        let end = rest[at..]
            .find(';')
            .ok_or_else(|| format!("an unended entity in {raw:?}"))?;
        let name = &rest[at + 1..at + end];
        let c = match name {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => name
                .strip_prefix("#x")
                .map(|h| u32::from_str_radix(h, 16))
                .or_else(|| name.strip_prefix('#').map(str::parse::<u32>))
                .and_then(Result::ok)
                .and_then(char::from_u32)
                .ok_or_else(|| format!("an unknown entity &{name};"))?,
        };
        out.push(c);
        rest = &rest[at + end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

fn attributes(mut inner: &str) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    loop {
        inner = inner.trim_start();
        if inner.is_empty() {
            return Ok(out);
        }
        let eq = inner
            .find('=')
            .ok_or_else(|| format!("an attribute without a value: {inner:?}"))?;
        let name = inner[..eq].trim();
        let rest = inner[eq + 1..].trim_start();
        let quote = rest.chars().next().filter(|q| *q == '"' || *q == '\'');
        let quote = quote.ok_or_else(|| format!("an unquoted attribute {name}"))?;
        let close = rest[1..]
            .find(quote)
            .ok_or_else(|| format!("an unended attribute {name}"))?;
        out.push((name.to_owned(), decode(&rest[1..1 + close])?));
        inner = &rest[close + 2..];
    }
}

/// The end of the tag starting at `start` (`<`), past quoted `>`s.
fn tag_end(text: &str, start: usize) -> Option<usize> {
    let mut quote = None;
    for (i, b) in text.as_bytes()[start..].iter().enumerate() {
        match (quote, b) {
            (None, b'"' | b'\'') => quote = Some(*b),
            (Some(q), _) if q == *b => quote = None,
            (None, b'>') => return Some(start + i),
            _ => {}
        }
    }
    None
}

pub fn read(
    text: &str,
    rows: &BTreeMap<&str, usize>,
    out: &mut Vec<Sentence>,
) -> Result<(), String> {
    let mut sentence: Option<Vec<Item>> = None;
    let mut open: Vec<XNode> = Vec::new();
    let mut at = 0;
    let attach = |item: Item, open: &mut Vec<XNode>, sentence: &mut Option<Vec<Item>>| match open
        .last_mut()
    {
        Some(node) => node.items.push(item),
        None => sentence.as_mut().expect("checked open").push(item),
    };
    while let Some(off) = text[at..].find('<') {
        let start = at + off;
        let skip = [("<?", "?>"), ("<!--", "-->"), ("<!", ">")]
            .into_iter()
            .find(|(open, _)| text[start..].starts_with(open));
        if let Some((_, close)) = skip {
            let end = text[start..].find(close).ok_or("an unended declaration")?;
            at = start + end + close.len();
            continue;
        }
        let end = tag_end(text, start).ok_or("an unended tag")?;
        let inner = &text[start + 1..end];
        at = end + 1;
        if let Some(name) = inner.strip_prefix('/') {
            match name.trim() {
                "sentence" => {
                    if !open.is_empty() {
                        return Err("a sentence ends inside a word group".to_owned());
                    }
                    let items = sentence.take().ok_or("a sentence ends that never began")?;
                    out.push(Sentence { items });
                }
                "wg" | "c" => {
                    let node = open.pop().ok_or("a word group ends that never began")?;
                    attach(Item::Node(node), &mut open, &mut sentence);
                }
                _ => {}
            }
            continue;
        }
        let (inner, closed) = match inner.strip_suffix('/') {
            Some(inner) => (inner, true),
            None => (inner, false),
        };
        let name_end = inner.find(char::is_whitespace).unwrap_or(inner.len());
        let name = &inner[..name_end];
        match name {
            "sentence" => {
                if sentence.is_some() {
                    return Err("a sentence inside a sentence".to_owned());
                }
                sentence = Some(Vec::new());
                if closed {
                    out.push(Sentence {
                        items: sentence.take().unwrap_or_default(),
                    });
                }
            }
            "wg" | "c" | "w" if sentence.is_none() => {
                return Err(format!("a <{name}> outside any sentence"));
            }
            "wg" | "c" => {
                let node = XNode {
                    compound: name == "c",
                    attrs: attributes(&inner[name_end..])?,
                    items: Vec::new(),
                };
                if closed {
                    attach(Item::Node(node), &mut open, &mut sentence);
                } else {
                    open.push(node);
                }
            }
            "w" => {
                let attrs = attributes(&inner[name_end..])?;
                let id = attrs
                    .iter()
                    .find(|(n, _)| n == "xml:id")
                    .map(|(_, v)| v.as_str())
                    .ok_or("a <w> without an xml:id")?;
                let row = *rows
                    .get(id)
                    .ok_or_else(|| format!("<w> {id} is no TSV row"))?;
                attach(Item::Word(row), &mut open, &mut sentence);
            }
            _ => {}
        }
    }
    if sentence.is_some() || !open.is_empty() {
        return Err("the file ends inside a sentence".to_owned());
    }
    Ok(())
}

fn first(items: &[Item], token: &[u32]) -> u32 {
    items
        .iter()
        .map(|item| match item {
            Item::Word(row) => token[*row],
            Item::Node(node) => first(&node.items, token),
        })
        .min()
        .unwrap_or(u32::MAX)
}

/// The sentence as `Trees::bracketed` writes it, built from the XML alone.
pub fn bracketed(sentence: &Sentence, token: &[u32]) -> String {
    let mut out = String::from("[S");
    bracket_items(&sentence.items, token, &mut out);
    out.push(']');
    out
}

fn bracket_items(items: &[Item], token: &[u32], out: &mut String) {
    let mut keyed: Vec<(u32, &Item)> = items
        .iter()
        .map(|item| match item {
            Item::Word(row) => (token[*row], item),
            Item::Node(node) => (first(&node.items, token), item),
        })
        .collect();
    keyed.sort_by_key(|(key, _)| *key);
    for (key, item) in keyed {
        out.push(' ');
        match item {
            Item::Word(_) => out.push_str(&key.to_string()),
            Item::Node(node) => {
                let attr = |name: &str| {
                    node.attrs
                        .iter()
                        .find(|(n, _)| n == name)
                        .map_or(String::new(), |(_, v)| crate::pack::nfc(v))
                };
                out.push('[');
                out.push_str(&if node.compound {
                    "c".to_owned()
                } else {
                    attr("class")
                });
                for (mark, name) in [(':', "role"), ('/', "rule")] {
                    let value = attr(name);
                    if !value.is_empty() {
                        out.push(mark);
                        out.push_str(&value);
                    }
                }
                bracket_items(&node.items, token, out);
                out.push(']');
            }
        }
    }
}
