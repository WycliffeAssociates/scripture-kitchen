//! The FTS5 queries a shelf matches, as FTS5 does over unicode61 words.
//!
//! ```text
//! bread wine                  → both words (AND is implicit)
//! bread OR wine               → either
//! light NOT darkness          → the first without the second
//! "let there be"  let + there → the words in a row
//! firm*  "let there b*"       → a prefix (on a phrase, its last word)
//! (light OR darkness) NOT evening
//! NEAR(a b)  text:light  ^in  → Error::Query: a shelf doesn't approximate them
//! ```
//!
//! NOT binds tightest, then AND, then OR, as in FTS5. A query matches a row
//! when it matches its columns together; a phrase must lie in one column.

use crate::Error;
use crate::snippet::{fold, tokens};

pub(crate) struct Query(Node);

enum Node {
    Phrase(Vec<(String, bool)>),
    And(Box<Node>, Box<Node>),
    Or(Box<Node>, Box<Node>),
    Not(Box<Node>, Box<Node>),
}

#[derive(PartialEq)]
enum Token {
    Open,
    Close,
    And,
    Or,
    Not,
    Plus,
    Star,
    Words(String),
}

impl Query {
    pub(crate) fn parse(query: &str) -> Result<Query, Error> {
        let tokens = lex(query)?;
        let mut at = 0;
        let node = or(&tokens, &mut at)?;
        if at < tokens.len() {
            return Err(Error::Query(format!("unexpected text in {query:?}")));
        }
        Ok(Query(node))
    }

    /// Whether the query matches a row whose columns are these texts.
    pub(crate) fn matches(&self, columns: &[&str]) -> bool {
        let columns: Vec<Vec<String>> = columns
            .iter()
            .map(|text| {
                tokens(text)
                    .into_iter()
                    .map(|span| fold(&text[span]))
                    .collect()
            })
            .collect();
        self.0.matches(&columns)
    }
}

impl Node {
    fn matches(&self, columns: &[Vec<String>]) -> bool {
        match self {
            Node::Phrase(terms) => {
                !terms.is_empty()
                    && columns.iter().any(|words| {
                        words.windows(terms.len()).any(|run| {
                            run.iter().zip(terms).all(|(word, (term, prefix))| {
                                if *prefix {
                                    word.starts_with(term.as_str())
                                } else {
                                    word == term
                                }
                            })
                        })
                    })
            }
            Node::And(a, b) => a.matches(columns) && b.matches(columns),
            Node::Or(a, b) => a.matches(columns) || b.matches(columns),
            Node::Not(a, b) => a.matches(columns) && !b.matches(columns),
        }
    }
}

fn lex(query: &str) -> Result<Vec<Token>, Error> {
    let unsupported = |what: &str| Err(Error::Query(format!("{what} is not matched on a shelf")));
    let mut out = Vec::new();
    let mut chars = query.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        match c {
            c if c.is_whitespace() => {}
            '(' => out.push(Token::Open),
            ')' => out.push(Token::Close),
            '+' => out.push(Token::Plus),
            '*' => out.push(Token::Star),
            '"' => {
                let mut text = String::new();
                loop {
                    match chars.next() {
                        Some((_, '"')) if chars.peek().is_some_and(|(_, c)| *c == '"') => {
                            chars.next();
                            text.push('"');
                        }
                        Some((_, '"')) => break,
                        Some((_, c)) => text.push(c),
                        None => return Err(Error::Query(format!("unclosed \" in {query:?}"))),
                    }
                }
                out.push(Token::Words(text));
            }
            '^' => return unsupported("^"),
            '{' | ':' => return unsupported("a column filter"),
            c if bare(c) => {
                let mut end = at + c.len_utf8();
                while let Some(&(next, c)) = chars.peek() {
                    if !bare(c) {
                        break;
                    }
                    end = next + c.len_utf8();
                    chars.next();
                }
                let word = &query[at..end];
                if chars.peek().is_some_and(|(_, c)| *c == ':') {
                    return unsupported("a column filter");
                }
                out.push(match word {
                    "AND" => Token::And,
                    "OR" => Token::Or,
                    "NOT" => Token::Not,
                    "NEAR"
                        if chars
                            .clone()
                            .find(|(_, c)| !c.is_whitespace())
                            .is_some_and(|(_, c)| c == '(') =>
                    {
                        return unsupported("NEAR");
                    }
                    word => Token::Words(word.to_owned()),
                });
            }
            c => {
                return Err(Error::Query(format!(
                    "{c:?} in {query:?} is not a query character"
                )));
            }
        }
    }
    Ok(out)
}

/// FTS5's bareword characters.
fn bare(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '\u{1a}' || !c.is_ascii()
}

fn or(tokens: &[Token], at: &mut usize) -> Result<Node, Error> {
    let mut node = and(tokens, at)?;
    while tokens.get(*at) == Some(&Token::Or) {
        *at += 1;
        node = Node::Or(Box::new(node), Box::new(and(tokens, at)?));
    }
    Ok(node)
}

fn and(tokens: &[Token], at: &mut usize) -> Result<Node, Error> {
    let mut node = not(tokens, at)?;
    loop {
        match tokens.get(*at) {
            Some(Token::And) => *at += 1,
            Some(Token::Open | Token::Words(_)) => {}
            _ => return Ok(node),
        }
        node = Node::And(Box::new(node), Box::new(not(tokens, at)?));
    }
}

fn not(tokens: &[Token], at: &mut usize) -> Result<Node, Error> {
    let mut node = primary(tokens, at)?;
    while tokens.get(*at) == Some(&Token::Not) {
        *at += 1;
        node = Node::Not(Box::new(node), Box::new(primary(tokens, at)?));
    }
    Ok(node)
}

fn primary(tokens: &[Token], at: &mut usize) -> Result<Node, Error> {
    match tokens.get(*at) {
        Some(Token::Open) => {
            *at += 1;
            let node = or(tokens, at)?;
            if tokens.get(*at) != Some(&Token::Close) {
                return Err(Error::Query("unclosed (".into()));
            }
            *at += 1;
            Ok(node)
        }
        Some(Token::Words(_)) => {
            let mut terms = Vec::new();
            loop {
                let Some(Token::Words(text)) = tokens.get(*at) else {
                    return Err(Error::Query("+ wants a phrase after it".into()));
                };
                *at += 1;
                terms.extend(tokens_of(text));
                if tokens.get(*at) == Some(&Token::Star) {
                    *at += 1;
                    if let Some(last) = terms.last_mut() {
                        last.1 = true;
                    }
                }
                if tokens.get(*at) != Some(&Token::Plus) {
                    return Ok(Node::Phrase(terms));
                }
                *at += 1;
            }
        }
        _ => Err(Error::Query("a phrase or ( was expected".into())),
    }
}

fn tokens_of(text: &str) -> Vec<(String, bool)> {
    tokens(text)
        .into_iter()
        .map(|span| (fold(&text[span]), false))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hits(query: &str, columns: &[&str]) -> bool {
        Query::parse(query).unwrap().matches(columns)
    }

    #[test]
    fn not_binds_tightest_then_and_then_or() {
        assert!(hits("a OR b c", &["a"]));
        assert!(!hits("a OR b c", &["b"]));
        assert!(hits("a b NOT c", &["a b"]));
        assert!(!hits("a b NOT c", &["a b c"]));
        assert!(hits("(a OR b) NOT c", &["b"]));
    }

    #[test]
    fn a_phrase_lies_in_one_column_and_terms_may_span_columns() {
        assert!(hits("grace peace", &["Grace", "and peace"]));
        assert!(!hits("\"grace and\"", &["Grace", "and peace"]));
        assert!(hits("grace + and", &["grace and peace"]));
        assert!(hits("\"gra\"*", &["Grâce"]));
        assert!(hits("elohim", &["Elōhim"]));
    }

    #[test]
    fn what_a_shelf_does_not_approximate_is_an_error() {
        for query in [
            "NEAR(a b)",
            "text:a",
            "{text}: a",
            "^a",
            "a-b",
            "\"a",
            "(a",
            "a OR",
        ] {
            assert!(
                matches!(Query::parse(query), Err(Error::Query(_))),
                "{query}"
            );
        }
        assert!(hits("near", &["near"]));
    }
}
