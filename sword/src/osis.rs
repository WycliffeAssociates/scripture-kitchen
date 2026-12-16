//! A slot's OSIS as a flat run of tags and text.
//!
//! ```text
//! <w lemma="strong:G1722">ἐν</w> <milestone type="x-p"/>
//!   -> Open { w, [(lemma, strong:G1722)] }, Text("ἐν"), Close { w }, Text(" "), Open { milestone, empty }
//! ```
//!
//! A slot is a fragment (a chapter opens in one and closes in another), so nesting is never
//! checked. A tag the slot cuts off is dropped.

/// One piece of a fragment. Names, attributes and text are unescaped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    /// `<w lemma="…">`; `empty` for `<milestone …/>`.
    Open {
        name: String,
        attrs: Vec<(String, String)>,
        empty: bool,
    },
    Close {
        name: String,
    },
    Text(String),
}

impl Piece {
    /// The value of `key` on an opening tag.
    pub fn attr(&self, key: &str) -> Option<&str> {
        match self {
            Piece::Open { attrs, .. } => attrs
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.as_str()),
            _ => None,
        }
    }
}

pub fn pieces(fragment: &str) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut rest = fragment;
    while !rest.is_empty() {
        let Some(lt) = rest.find('<') else {
            out.push(Piece::Text(unescape(rest)));
            break;
        };
        if lt > 0 {
            out.push(Piece::Text(unescape(&rest[..lt])));
        }
        let Some(gt) = rest[lt..].find('>') else {
            break;
        };
        out.push(tag(&rest[lt + 1..lt + gt]));
        rest = &rest[lt + gt + 1..];
    }
    out
}

fn tag(inside: &str) -> Piece {
    if let Some(name) = inside.strip_prefix('/') {
        return Piece::Close {
            name: name.trim().to_owned(),
        };
    }
    let empty = inside.ends_with('/');
    let inside = inside.trim_end_matches('/');
    let (name, mut rest) = inside
        .split_once(char::is_whitespace)
        .unwrap_or((inside, ""));
    let mut attrs = Vec::new();
    while let Some(eq) = rest.find('=') {
        let key = rest[..eq].trim().to_owned();
        let after = rest[eq + 1..].trim_start();
        let Some(quote) = after.chars().next().filter(|c| *c == '"' || *c == '\'') else {
            break;
        };
        let Some(end) = after[1..].find(quote) else {
            break;
        };
        attrs.push((key, unescape(&after[1..1 + end])));
        rest = &after[end + 2..];
    }
    Piece::Open {
        name: name.to_owned(),
        attrs,
        empty,
    }
}

fn unescape(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_is_an_open_its_text_and_a_close() {
        let p =
            pieces(r#"<w lemma="strong:G1722" morph="packard:P">ἐν</w> <milestone type="x-p"/>"#);
        assert_eq!(p.len(), 5);
        assert_eq!(p[0].attr("lemma"), Some("strong:G1722"));
        assert_eq!(p[1], Piece::Text("ἐν".into()));
        assert_eq!(p[2], Piece::Close { name: "w".into() });
        assert!(matches!(&p[4], Piece::Open { name, empty: true, .. } if name == "milestone"));
    }

    #[test]
    fn entities_are_unescaped() {
        assert_eq!(pieces("a &amp; b"), vec![Piece::Text("a & b".into())]);
    }
}
