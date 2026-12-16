//! ```text
//! let tree = nt.tree()?;                     None on a slim pack
//! let hina = nt.word(nt.find(JHN 3:16, MaculaId { word: 14, .. })?)?;    ἵνα, token 50589
//! let clause = hina.node()?;                 Node(36869): class "cl", role "adv", rule "sub-CL"
//! clause.span()          → (50589, 50600)    first and last token, text order
//! clause.words()         → 12 words in tree order, exact when clause.is_discontinuous()
//! clause.pieces()        → [50589..50601]    MAT 1:2's Ἰσαὰκ δὲ ἐγέννησεν…: [12..13, 14..17]
//! clause.children()      → [Node(36870): cl CLaCL]      clause.parent() → Node(36865)
//! hina.ancestors()       → 5 nodes, nearest first, to the sentence's top group
//! clause.anchor()        → [(JHN 3:16, 14), (JHN 3:16, 15), …]   store this, not 36869
//! tree.node_for(&anchor) → Some(Node(36869))
//! nt.word(50588)?.args() → [(A0, θεὸς), (A1, υἱὸν)]      ἔδωκεν; .subject() → θεὸς
//! nt.word(50594)?.referent() → υἱὸν                       αὐτὸν
//! nt.word(50580)?.arg_of()   → [(A0, ἠγάπησεν), (A0, ἔδωκεν)]   θεὸς
//! nt.verse(MAT 1:2)?.sentences() → one sentence, whose .verses() are MAT 1:2 … MAT 1:6
//! ```
//!
//! Node and sentence indices are this pack's: a newer MACULA or recipe can number them
//! otherwise. Store `node.anchor()` and find the node again with `tree.node_for`.

use core::fmt;
use core::ops::Range;
use std::collections::BTreeSet;
use std::sync::Arc;

use crate::full::uint;
use crate::layout::*;
use crate::{MaculaId, Morph, OpenError, Recipe, Token, Verse, VerseId, u32_at};

/// The sentences, word groups and resolved references of a full pack.
#[derive(Clone, Copy)]
pub struct Tree<'a> {
    pack: &'a Recipe<'a>,
}

/// One lowfat sentence: a run of tokens, crossing verse boundaries freely.
#[derive(Clone, Copy)]
pub struct Sentence<'a> {
    pack: &'a Recipe<'a>,
    index: u32,
}

/// A word group (`<wg>`) or compound name (`<c>`).
#[derive(Clone, Copy)]
pub struct Node<'a> {
    pack: &'a Recipe<'a>,
    index: u32,
}

/// A token: its slim data on any pack; its group, sentence and references on a pack
/// with trees.
#[derive(Clone, Copy)]
pub struct Word<'a> {
    pack: &'a Recipe<'a>,
    index: u32,
}

/// The edges by the token they name: token `t`'s are `edges[starts[t]..starts[t + 1]]`.
#[derive(Debug)]
pub(crate) struct Incoming {
    starts: Vec<u32>,
    edges: Vec<u32>,
}

const REFERENT: [&str; 2] = ["referent", "participantref"];

#[derive(Clone, Copy)]
pub(crate) enum NodeAttr {
    Class,
    Role,
    Rule,
    ClauseType,
    Head,
}

impl NodeAttr {
    pub(crate) const ALL: [NodeAttr; 5] = [
        NodeAttr::Class,
        NodeAttr::Role,
        NodeAttr::Rule,
        NodeAttr::ClauseType,
        NodeAttr::Head,
    ];

    fn names(self) -> &'static [&'static str] {
        match self {
            NodeAttr::Class => &["class"],
            NodeAttr::Role => &["role"],
            NodeAttr::Rule => &["rule"],
            NodeAttr::ClauseType => &["clauseType", "clausetype"],
            NodeAttr::Head => &["head"],
        }
    }
}

/// A frame argument as MACULA labels it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Arg {
    A0,
    A1,
    A2,
    AA,
    AA2,
}

impl Arg {
    pub fn from_name(name: &str) -> Option<Arg> {
        match name {
            "A0" => Some(Arg::A0),
            "A1" => Some(Arg::A1),
            "A2" => Some(Arg::A2),
            "AA" => Some(Arg::AA),
            "AA2" => Some(Arg::AA2),
            _ => None,
        }
    }
}

macro_rules! handle {
    ($name:ident) => {
        impl PartialEq for $name<'_> {
            fn eq(&self, other: &Self) -> bool {
                self.index == other.index && core::ptr::eq(self.pack.bytes, other.pack.bytes)
            }
        }
        impl Eq for $name<'_> {}
        impl fmt::Debug for $name<'_> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}({})", stringify!($name), self.index)
            }
        }
    };
}
handle!(Sentence);
handle!(Node);
handle!(Word);

impl fmt::Debug for Tree<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Tree({} sentences, {} nodes)",
            self.pack.sentences, self.pack.nodes
        )
    }
}

fn decode(bytes: &[u8], rows: usize, width: usize) -> Vec<u32> {
    match width {
        0 => vec![0; rows],
        1 => bytes.iter().map(|b| u32::from(*b)).collect(),
        2 => bytes
            .chunks_exact(2)
            .map(|c| u32::from(u16::from_le_bytes([c[0], c[1]])))
            .collect(),
        3 => bytes
            .chunks_exact(3)
            .map(|c| u32::from_le_bytes([c[0], c[1], c[2], 0]))
            .collect(),
        _ => bytes
            .chunks_exact(4)
            .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect(),
    }
}

impl<'a> Recipe<'a> {
    /// The sentences and word groups; `None` on a pack without trees.
    pub fn tree(&self) -> Option<Tree<'_>> {
        self.full.then_some(Tree { pack: self })
    }

    /// The token as a handle into the trees and token data.
    pub fn word(&self, index: u32) -> Option<Word<'_>> {
        ((index as usize) < self.tokens).then_some(Word { pack: self, index })
    }

    fn tree_column(&self, c: TreeColumn) -> (usize, usize) {
        let (width, at) = self.tree_at[c as usize];
        (usize::from(width), at as usize)
    }

    pub(crate) fn tv(&self, c: TreeColumn, i: usize) -> usize {
        let (width, at) = self.tree_column(c);
        uint(self.section(Section::Tree), at + i * width, width)
    }

    fn edge_v(&self, c: usize, i: usize) -> usize {
        let e = self.section(Section::Edges);
        let (width, at) = (u32_at(e, 8 + 8 * c), u32_at(e, 12 + 8 * c));
        uint(e, at + i * width, width)
    }

    pub(crate) fn validate_tree(&mut self) -> Result<(), OpenError> {
        let bad = |problem| OpenError::Section {
            section: Section::Tree.name(),
            problem,
        };
        let t = self.section(Section::Tree);
        if t.len() < TREE_HEAD_BYTES {
            return Err(bad("no room for its head"));
        }
        let (nodes, sentences, tokens) = (u32_at(t, 0), u32_at(t, 4), self.tokens);
        for c in TreeColumn::ALL {
            let (width, at) = (
                u32_at(t, 8 + 8 * c as usize),
                u32_at(t, 12 + 8 * c as usize),
            );
            if width > 4 || at > t.len() {
                return Err(bad("a column out of order or out of range"));
            }
            self.tree_at[c as usize] = (width as u8, at as u32);
        }
        let mut cursor = TREE_HEAD_BYTES;
        for c in TreeColumn::ALL {
            let rows = match c {
                TreeColumn::SentenceToken | TreeColumn::SentenceNode => sentences.checked_add(1),
                TreeColumn::NodeOf | TreeColumn::Leaves => Some(tokens),
                _ => Some(nodes),
            };
            let (width, at) = self.tree_column(c);
            let end = rows
                .and_then(|r| r.checked_mul(width))
                .and_then(|n| n.checked_add(at))
                .filter(|end| *end <= t.len());
            if width > 4 || at != align(cursor) || end.is_none() {
                return Err(bad("a column out of order or out of range"));
            }
            if t[cursor..at].iter().any(|b| *b != 0) {
                return Err(bad("padding that is not zero"));
            }
            cursor = end.unwrap_or(at);
        }
        if cursor != t.len() {
            return Err(bad("columns that do not cover the section"));
        }
        (self.nodes, self.sentences) = (nodes, sentences);
        let columns: Vec<Vec<u32>> = TreeColumn::ALL
            .iter()
            .map(|c| {
                let (width, at) = self.tree_column(*c);
                let rows = match c {
                    TreeColumn::SentenceToken | TreeColumn::SentenceNode => sentences + 1,
                    TreeColumn::NodeOf | TreeColumn::Leaves => tokens,
                    _ => nodes,
                };
                decode(&t[at..at + rows * width], rows, width)
            })
            .collect();
        let v = |c: TreeColumn, i: usize| columns[c as usize][i] as usize;
        let (st, sn) = (TreeColumn::SentenceToken, TreeColumn::SentenceNode);
        if v(st, 0) != 0
            || v(sn, 0) != 0
            || v(st, sentences) != tokens
            || v(sn, sentences) != nodes
            || !(1..=sentences).all(|s| v(st, s - 1) < v(st, s) && v(sn, s - 1) <= v(sn, s))
        {
            return Err(bad("sentences that do not tile the tokens and nodes"));
        }
        let mut stack: Vec<usize> = Vec::new();
        let mut seen = vec![false; tokens];
        let mut words: Vec<usize> = Vec::new();
        for s in 0..sentences {
            let (a, b) = (v(st, s), v(st, s + 1));
            let (na, nb) = (v(sn, s), v(sn, s + 1));
            let end = |n: usize| n + v(TreeColumn::End, n);
            stack.clear();
            for n in na..nb {
                let (up, ends) = (v(TreeColumn::Parent, n), v(TreeColumn::End, n));
                if ends == 0 || end(n) > nb {
                    return Err(bad("a subtree past its sentence"));
                }
                while stack.last().is_some_and(|top| end(*top) <= n) {
                    stack.pop();
                }
                let nested = match stack.last() {
                    None => up == 0,
                    Some(top) => up != 0 && n - up == *top && end(n) <= end(*top),
                };
                if !nested {
                    return Err(bad("a parent that is not the enclosing node"));
                }
                stack.push(n);
                let (start, count) = (v(TreeColumn::LeafStart, n), v(TreeColumn::LeafCount, n));
                if start < a || count == 0 || start + count > b {
                    return Err(bad("words outside the node's sentence"));
                }
                if v(TreeColumn::Flags, n) & !(NODE_COMPOUND | NODE_DISCONTINUOUS) != 0 {
                    return Err(bad("a reserved flag set"));
                }
            }
            for i in a..b {
                let token = v(TreeColumn::Leaves, i);
                if token < a || token >= b || seen[token] {
                    return Err(bad("leaves that are not the sentence's tokens once each"));
                }
                seen[token] = true;
                let node = v(TreeColumn::NodeOf, i);
                if node != 0 && !(na..nb).contains(&(node - 1)) {
                    return Err(bad("a token whose node is outside its sentence"));
                }
            }
            words.clear();
            words.resize(nb - na, 0);
            for i in a..b {
                let node = v(TreeColumn::NodeOf, i);
                if node != 0 {
                    words[node - 1 - na] += 1;
                }
            }
            for n in (na..nb).rev() {
                let up = v(TreeColumn::Parent, n);
                if up != 0 {
                    words[n - up - na] += words[n - na];
                }
            }
            let leaf_end = |n: usize| v(TreeColumn::LeafStart, n) + v(TreeColumn::LeafCount, n);
            let (mut next, mut low, mut high) = (na, vec![usize::MAX; nb - na], vec![0; nb - na]);
            stack.clear();
            for i in a..b {
                while stack.last().is_some_and(|top| leaf_end(*top) <= i) {
                    stack.pop();
                }
                while next < nb && v(TreeColumn::LeafStart, next) == i {
                    let up = v(TreeColumn::Parent, next);
                    let nested = match stack.last() {
                        None => up == 0,
                        Some(top) => {
                            up != 0 && next - up == *top && leaf_end(next) <= leaf_end(*top)
                        }
                    };
                    if !nested {
                        return Err(bad("a leaf outside its node's subtree"));
                    }
                    stack.push(next);
                    next += 1;
                }
                let token = v(TreeColumn::Leaves, i);
                if v(TreeColumn::NodeOf, token) != stack.last().map_or(0, |top| top + 1) {
                    return Err(bad("a leaf outside its node's subtree"));
                }
                if let Some(top) = stack.last() {
                    (low[top - na], high[top - na]) =
                        (low[top - na].min(token), high[top - na].max(token));
                }
            }
            if next != nb {
                return Err(bad("a leaf outside its node's subtree"));
            }
            for n in (na..nb).rev() {
                let up = v(TreeColumn::Parent, n);
                if up != 0 {
                    let p = n - up - na;
                    (low[p], high[p]) = (low[p].min(low[n - na]), high[p].max(high[n - na]));
                }
            }
            for n in na..nb {
                let (count, low, high) = (v(TreeColumn::LeafCount, n), low[n - na], high[n - na]);
                let first = v(TreeColumn::First, n);
                let discontinuous = high - low + 1 != count;
                if words[n - na] != count
                    || first != low
                    || first + v(TreeColumn::Last, n) != high
                    || (v(TreeColumn::Flags, n) & NODE_DISCONTINUOUS != 0) != discontinuous
                {
                    return Err(bad("a span or word count its leaves do not give"));
                }
            }
        }
        Ok(())
    }

    pub(crate) fn validate_edges(&mut self) -> Result<(), OpenError> {
        let bad = |problem| OpenError::Section {
            section: Section::Edges.name(),
            problem,
        };
        let e = self.section(Section::Edges);
        if e.len() < EDGE_HEAD_BYTES {
            return Err(bad("no room for its head"));
        }
        let (edges, kinds) = (u32_at(e, 0), u32_at(e, 4));
        let mut cursor = kinds
            .checked_mul(STR_BYTES)
            .and_then(|n| n.checked_add(EDGE_HEAD_BYTES))
            .filter(|end| *end <= e.len())
            .ok_or(bad("kinds outside the section"))?;
        let kind = |k: usize| self.str_in(Section::Edges, EDGE_HEAD_BYTES + STR_BYTES * k);
        if (0..kinds).any(|k| !self.str_ok(e, EDGE_HEAD_BYTES + STR_BYTES * k))
            || !(1..kinds).all(|k| kind(k - 1) < kind(k))
        {
            return Err(bad("kinds that are not strictly ascending strings"));
        }
        for c in 0..3 {
            let (width, at) = (u32_at(e, 8 + 8 * c), u32_at(e, 12 + 8 * c));
            let end = edges
                .checked_mul(width)
                .and_then(|n| n.checked_add(at))
                .filter(|end| *end <= e.len());
            if width > 4
                || at != align(cursor)
                || end.is_none()
                || e[cursor..at].iter().any(|b| *b != 0)
            {
                return Err(bad("a column out of order or out of range"));
            }
            cursor = end.unwrap_or(at);
        }
        if cursor != e.len() {
            return Err(bad("columns that do not cover the section"));
        }
        self.edges = edges;
        let in_range = (0..edges).all(|i| {
            let from = self.edge_v(0, i);
            from < self.tokens
                && (i == 0 || self.edge_v(0, i - 1) <= from)
                && self.edge_v(1, i) < kinds
                && self.edge_v(2, i) <= self.tokens
        });
        if !in_range {
            return Err(bad("an edge out of order or out of range"));
        }
        Ok(())
    }
}

impl<'a> Recipe<'a> {
    fn n(&self, c: TreeColumn, n: u32) -> u32 {
        self.tv(c, n as usize) as u32
    }

    fn end_of(&self, n: u32) -> u32 {
        n + self.n(TreeColumn::End, n)
    }

    fn sentence_at(&self, token: u32) -> u32 {
        let (mut lo, mut hi) = (0, self.sentences);
        while lo + 1 < hi {
            let mid = (lo + hi) / 2;
            if self.tv(TreeColumn::SentenceToken, mid) <= token as usize {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        lo as u32
    }

    fn node_attr(&self, n: u32, name: &str) -> Option<&'a str> {
        let f = (0..self.node_fields)
            .find(|f| self.str_in(Section::NodeFields, f * FIELD_BYTES) == name)?;
        self.node_cell(f, n)
    }

    fn node_cell(&self, f: usize, n: u32) -> Option<&'a str> {
        Some(self.cell(NODE_COLUMNS, f, n as usize)).filter(|v| !v.is_empty())
    }

    fn named(&self, a: NodeAttr, n: u32) -> Option<&'a str> {
        let f = self.named[a as usize];
        (f != u8::MAX)
            .then(|| self.node_cell(usize::from(f), n))
            .flatten()
    }

    pub(crate) fn name_node_attrs(&mut self) {
        for a in NodeAttr::ALL {
            let f = (0..self.node_fields).find(|f| {
                a.names()
                    .contains(&self.str_in(Section::NodeFields, f * FIELD_BYTES))
            });
            self.named[a as usize] = f.map_or(u8::MAX, |f| f as u8);
        }
    }

    /// The edges out of a token: (kind, token it names, or `None` when the id names none).
    fn edges_of(&'a self, token: u32) -> impl Iterator<Item = (&'a str, Option<u32>)> + 'a {
        let pack = self;
        let from = token as usize;
        let (mut lo, mut hi) = (0, pack.edges);
        while lo < hi {
            let mid = (lo + hi) / 2;
            if pack.edge_v(0, mid) < from {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        (lo..pack.edges)
            .take_while(move |i| pack.edge_v(0, *i) == from)
            .map(move |i| {
                let to = pack.edge_v(2, i);
                (pack.edge_kind(i), (to != 0).then(|| to as u32 - 1))
            })
    }

    fn edge_kind(&self, i: usize) -> &'a str {
        let kind = self.edge_v(1, i);
        self.str_in(Section::Edges, EDGE_HEAD_BYTES + STR_BYTES * kind)
    }

    /// Built on the first call, then kept in this handle.
    fn incoming_index(&self) -> &Incoming {
        self.incoming.get_or_init(|| {
            let to: Vec<usize> = (0..self.edges).map(|i| self.edge_v(2, i)).collect();
            let mut starts = vec![0; self.tokens + 1];
            for &t in to.iter().filter(|t| **t != 0) {
                starts[t] += 1;
            }
            for t in 1..starts.len() {
                starts[t] += starts[t - 1];
            }
            let mut next = starts.clone();
            let mut edges = vec![0; starts[self.tokens] as usize];
            for (i, &t) in to.iter().enumerate().filter(|(_, t)| **t != 0) {
                edges[next[t - 1] as usize] = i as u32;
                next[t - 1] += 1;
            }
            Arc::new(Incoming { starts, edges })
        })
    }
}

impl<'a> Tree<'a> {
    pub fn node_count(&self) -> u32 {
        self.pack.nodes as u32
    }

    pub fn sentence_count(&self) -> u32 {
        self.pack.sentences as u32
    }

    /// The group right above the token, O(1); `None` when it sits right under its sentence.
    pub fn node_of(&self, token: u32) -> Option<Node<'a>> {
        self.pack.word(token)?.node()
    }

    /// The sentence holding the token.
    pub fn sentence_of(&self, token: u32) -> Option<Sentence<'a>> {
        self.pack.word(token)?.sentence()
    }

    /// A sentence's nodes: a contiguous preorder range.
    pub fn nodes_in(&self, sentence: u32) -> Option<Range<u32>> {
        Some(self.sentence(sentence)?.node_range())
    }

    /// The sentences with a word in the verse: a contiguous range.
    pub fn sentences_of(&self, verse: VerseId) -> Option<Range<u32>> {
        Some(self.pack.verse(verse)?.sentence_range())
    }

    pub fn sentences(&self) -> impl Iterator<Item = Sentence<'a>> + 'a {
        let pack = self.pack;
        (0..pack.sentences as u32).map(move |index| Sentence { pack, index })
    }

    /// Every node in preorder: a sentence's, then the next sentence's.
    pub fn nodes(&self) -> impl Iterator<Item = Node<'a>> + 'a {
        let pack = self.pack;
        (0..pack.nodes as u32).map(move |index| Node { pack, index })
    }

    pub fn sentence(&self, index: u32) -> Option<Sentence<'a>> {
        ((index as usize) < self.pack.sentences).then_some(Sentence {
            pack: self.pack,
            index,
        })
    }

    pub fn node(&self, index: u32) -> Option<Node<'a>> {
        ((index as usize) < self.pack.nodes).then_some(Node {
            pack: self.pack,
            index,
        })
    }

    /// The smallest node holding every one of the words: the node whose words are
    /// exactly those when one exists, otherwise the least one around them. A group whose
    /// only content is one child group has its child's words; the child is returned. `None` when
    /// an id names no word, the words are in different sentences, or one sits right
    /// under its sentence.
    pub fn node_for(&self, anchor: &[(VerseId, MaculaId)]) -> Option<Node<'a>> {
        let words = anchor
            .iter()
            .map(|(verse, id)| self.pack.find(*verse, *id).and_then(|t| self.pack.word(t)))
            .collect::<Option<Vec<Word>>>()?;
        let first = words.first()?;
        let mut ancestors = first.ancestors();
        ancestors.find(|node| {
            words
                .iter()
                .all(|w| w.node().is_some_and(|n| node.contains(n)))
        })
    }

    /// The lowfat attribute names the nodes carry, in pack order.
    pub fn attrs(&self) -> impl Iterator<Item = &'a str> + 'a {
        let pack = self.pack;
        (0..pack.node_fields).map(move |f| pack.str_in(Section::NodeFields, f * FIELD_BYTES))
    }
}

impl<'a> Verse<'a> {
    /// The sentences with a word in the verse; none on a pack without trees.
    pub fn sentences(&self) -> impl Iterator<Item = Sentence<'a>> + 'a {
        let pack = self.pack;
        self.sentence_range()
            .map(move |index| Sentence { pack, index })
    }

    fn sentence_range(&self) -> Range<u32> {
        if self.pack.full && !self.tokens.is_empty() {
            self.pack.sentence_at(self.tokens.start)..self.pack.sentence_at(self.tokens.end - 1) + 1
        } else {
            0..0
        }
    }
}

impl<'a> Sentence<'a> {
    pub fn index(&self) -> u32 {
        self.index
    }

    pub fn tokens(&self) -> Range<u32> {
        let at = |s| self.pack.tv(TreeColumn::SentenceToken, s) as u32;
        at(self.index as usize)..at(self.index as usize + 1)
    }

    /// Its words in text order.
    pub fn words(&self) -> impl Iterator<Item = Word<'a>> + 'a {
        let pack = self.pack;
        self.tokens().map(move |index| Word { pack, index })
    }

    /// Its top word groups, in order.
    pub fn roots(&self) -> impl Iterator<Item = Node<'a>> + 'a {
        let pack = self.pack;
        let nodes = self.node_range();
        let mut next = nodes.start;
        core::iter::from_fn(move || {
            (next < nodes.end).then(|| {
                let index = next;
                next = pack.end_of(index);
                Node { pack, index }
            })
        })
    }

    pub fn nodes(&self) -> impl Iterator<Item = Node<'a>> + 'a {
        let pack = self.pack;
        self.node_range().map(move |index| Node { pack, index })
    }

    fn node_range(&self) -> Range<u32> {
        let at = |s| self.pack.tv(TreeColumn::SentenceNode, s) as u32;
        at(self.index as usize)..at(self.index as usize + 1)
    }

    /// The verses it has words in, ascending.
    pub fn verses(&self) -> impl Iterator<Item = VerseId> + 'a {
        let pack = self.pack;
        let tokens = self.tokens();
        let rows = match (pack.verse_row(tokens.start), pack.verse_row(tokens.end - 1)) {
            (Some(first), Some(last)) => first..last + 1,
            _ => 0..0,
        };
        let (ids, starts) = (pack.section(Section::Verses), pack.section(Section::Starts));
        rows.filter(move |r| u32_at(starts, 4 * r) < u32_at(starts, 4 * r + 4))
            .map(move |r| VerseId(u32_at(ids, 4 * r) as u32))
    }

    /// The sentence as a bracketed tree: `[label child …]`, a label being the class
    /// (`c` for a compound), `:role` and `/rule` when set, and children, word groups and
    /// token indices, in order of their first token.
    pub fn bracketed(&self) -> String {
        let mut items: Vec<(u32, Option<Node>)> =
            self.roots().map(|n| (n.span().0, Some(n))).collect();
        items.extend(
            self.words()
                .filter(|w| w.node().is_none())
                .map(|w| (w.index, None)),
        );
        let mut out = String::from("[S");
        bracket(items, &mut out);
        out.push(']');
        out
    }
}

fn bracket(mut items: Vec<(u32, Option<Node>)>, out: &mut String) {
    items.sort_unstable_by_key(|(key, _)| *key);
    for (key, node) in items {
        out.push(' ');
        let Some(n) = node else {
            out.push_str(&key.to_string());
            continue;
        };
        out.push('[');
        out.push_str(if n.is_compound() {
            "c"
        } else {
            n.class().unwrap_or("")
        });
        for (mark, value) in [(':', n.role()), ('/', n.rule())] {
            if let Some(value) = value {
                out.push(mark);
                out.push_str(value);
            }
        }
        let mut inner: Vec<(u32, Option<Node>)> =
            n.children().map(|c| (c.span().0, Some(c))).collect();
        inner.extend(n.own_words().map(|w| (w.index, None)));
        bracket(inner, out);
        out.push(']');
    }
}

impl<'a> Node<'a> {
    pub fn index(&self) -> u32 {
        self.index
    }

    fn at(&self, c: TreeColumn) -> u32 {
        self.pack.n(c, self.index)
    }

    pub fn parent(&self) -> Option<Node<'a>> {
        let up = self.at(TreeColumn::Parent);
        (up != 0).then(|| Node {
            pack: self.pack,
            index: self.index - up,
        })
    }

    pub fn children(&self) -> impl Iterator<Item = Node<'a>> + 'a {
        let pack = self.pack;
        let end = pack.end_of(self.index);
        let mut next = self.index + 1;
        core::iter::from_fn(move || {
            (next < end).then(|| {
                let index = next;
                next = pack.end_of(index);
                Node { pack, index }
            })
        })
    }

    /// Every node below it, in preorder.
    pub fn descendants(&self) -> impl Iterator<Item = Node<'a>> + 'a {
        let pack = self.pack;
        (self.index + 1..pack.end_of(self.index)).map(move |index| Node { pack, index })
    }

    /// Its words at any depth, in tree order.
    pub fn words(&self) -> impl ExactSizeIterator<Item = Word<'a>> + 'a {
        let pack = self.pack;
        let start = self.at(TreeColumn::LeafStart);
        (start..start + self.at(TreeColumn::LeafCount)).map(move |i| Word {
            pack,
            index: pack.n(TreeColumn::Leaves, i),
        })
    }

    /// The words right under it, in tree order.
    pub fn own_words(&self) -> impl Iterator<Item = Word<'a>> + 'a {
        let me = *self;
        self.words().filter(move |w| w.node() == Some(me))
    }

    /// Its words as maximal runs of consecutive tokens, in text order; one run unless
    /// it is discontinuous.
    pub fn pieces(&self) -> impl Iterator<Item = Range<u32>> + 'a {
        let (first, last) = self.span();
        let mut runs = Vec::new();
        if !self.is_discontinuous() {
            runs.push(first..last + 1);
            return runs.into_iter();
        }
        let mut tokens: Vec<u32> = self.words().map(|w| w.index).collect();
        tokens.sort_unstable();
        let mut start = first;
        for pair in tokens.windows(2) {
            if pair[1] != pair[0] + 1 {
                runs.push(start..pair[0] + 1);
                start = pair[1];
            }
        }
        runs.push(start..last + 1);
        runs.into_iter()
    }

    /// Its first and last token in text order.
    pub fn span(&self) -> (u32, u32) {
        let first = self.at(TreeColumn::First);
        (first, first + self.at(TreeColumn::Last))
    }

    /// `other` is this node or below it.
    pub fn contains(&self, other: Node) -> bool {
        self.index <= other.index && other.index < self.pack.end_of(self.index)
    }

    /// Its words are not every token from its first to its last.
    pub fn is_discontinuous(&self) -> bool {
        self.at(TreeColumn::Flags) as usize & NODE_DISCONTINUOUS != 0
    }

    /// A `<c>`: words MACULA joins into one name (`תּוּבַל קַיִן`); it has no class.
    pub fn is_compound(&self) -> bool {
        self.at(TreeColumn::Flags) as usize & NODE_COMPOUND != 0
    }

    pub fn sentence(&self) -> Sentence<'a> {
        Sentence {
            pack: self.pack,
            index: self.pack.sentence_at(self.span().0),
        }
    }

    /// `cl`, `np`, `pp`, `vp`, `adjp`, `advp`, …
    pub fn class(&self) -> Option<&'a str> {
        self.pack.named(NodeAttr::Class, self.index)
    }

    /// Its role in its clause: `s`, `o`, `v`, `adv`, `p`, `io`, …
    pub fn role(&self) -> Option<&'a str> {
        self.pack.named(NodeAttr::Role, self.index)
    }

    /// The rule that built it: `S-V-O`, `sub-CL`, `DetNP`, `PrepNp`, …
    pub fn rule(&self) -> Option<&'a str> {
        self.pack.named(NodeAttr::Rule, self.index)
    }

    /// Greek `clauseType` (`nominalized`, 4,354 nodes), Hebrew `clausetype`
    /// (`nominalized-clause`, 2,231).
    pub fn clause_type(&self) -> Option<&'a str> {
        self.pack.named(NodeAttr::ClauseType, self.index)
    }

    /// Any lowfat attribute by name (`articular`, `junction`, `predication`, `type`, …);
    /// `None` where it is unset.
    pub fn attr(&self, name: &str) -> Option<&'a str> {
        self.pack.node_attr(self.index, name)
    }

    /// Hebrew's `head="true"`, which marks 0 to 5 of a group's child groups.
    pub fn is_head(&self) -> bool {
        self.pack.named(NodeAttr::Head, self.index).is_some()
    }

    /// The head word where lowfat marks one: following the one child group marked
    /// `head` down to a group of a single word. Greek marks no heads, so `None`.
    pub fn head(&self) -> Option<Word<'a>> {
        let mut node = *self;
        loop {
            let mut heads = node.children().filter(Node::is_head);
            match (heads.next(), heads.next()) {
                (Some(only), None) => node = only,
                _ => break,
            }
        }
        let mut words = node.words();
        (words.len() == 1).then(|| words.next()).flatten()
    }

    /// Its words' ids, in text order: what to store to find the node again.
    pub fn anchor(&self) -> Vec<(VerseId, MaculaId)> {
        let mut words: Vec<Word> = self.words().collect();
        words.sort_unstable_by_key(|w| w.index);
        words.iter().map(|w| (w.verse(), w.macula())).collect()
    }
}

impl<'a> Word<'a> {
    pub fn index(&self) -> u32 {
        self.index
    }

    pub fn token(&self) -> Token<'a> {
        self.pack.token_at(self.index as usize)
    }

    pub fn verse(&self) -> VerseId {
        self.pack
            .verse_of(self.index)
            .expect("a word's token is in a verse")
    }

    pub fn macula(&self) -> MaculaId {
        self.token().macula
    }

    /// Its lemma id's lemma, NFC.
    pub fn lemma(&self) -> &'a str {
        self.pack.lemma(self.token().lemma).map_or("", |l| l.lemma)
    }

    /// `lemma == self.lemma()`; pass NFC.
    pub fn lemma_is(&self, lemma: &str) -> bool {
        self.lemma() == lemma
    }

    pub fn morph(&self) -> Morph<'a> {
        self.pack
            .morph(self.token().morph)
            .expect("checked on open")
    }

    /// The morph dimension's value: `is("mood", "subjunctive")`.
    pub fn is(&self, dimension: &str, value: &str) -> bool {
        self.pack.morph_dim(self.token().morph, dimension) == Some(value)
    }

    /// The token's surface text; `None` on a slim pack.
    pub fn text(&self) -> Option<&'a str> {
        self.pack.full().and_then(|full| full.text(self.index))
    }

    /// The word group right above it; `None` without trees or when it sits right under
    /// its sentence.
    pub fn node(&self) -> Option<Node<'a>> {
        if !self.pack.full {
            return None;
        }
        let n = self.pack.n(TreeColumn::NodeOf, self.index);
        (n != 0).then(|| Node {
            pack: self.pack,
            index: n - 1,
        })
    }

    /// Its groups from the nearest up to the sentence's root.
    pub fn ancestors(&self) -> impl Iterator<Item = Node<'a>> + 'a {
        let mut next = self.node();
        core::iter::from_fn(move || {
            let here = next?;
            next = here.parent();
            Some(here)
        })
    }

    pub fn sentence(&self) -> Option<Sentence<'a>> {
        self.pack.full.then(|| Sentence {
            pack: self.pack,
            index: self.pack.sentence_at(self.index),
        })
    }

    /// Its frame's arguments that name a token, in MACULA's order. An id naming no
    /// token (`n00000000000`, a missing morpheme) is left out; the `frame` column keeps it.
    pub fn args(&self) -> Vec<(Arg, Word<'a>)> {
        self.edges()
            .filter_map(|(kind, to)| Some((Arg::from_name(kind)?, to?)))
            .collect()
    }

    /// The first token its `subjref` names.
    pub fn subject(&self) -> Option<Word<'a>> {
        self.first_edge(&["subjref"])
    }

    /// The first token its `referent` (Greek) or `participantref` (Hebrew) names.
    pub fn referent(&self) -> Option<Word<'a>> {
        self.first_edge(&REFERENT)
    }

    /// Every edge out of it, as stored: (kind, the word it names or `None` when its id
    /// names none). Kinds are `A0`…`AA2` from `frame`, `subjref`, `referent`,
    /// `participantref`.
    pub fn edges(&self) -> impl Iterator<Item = (&'a str, Option<Word<'a>>)> + 'a {
        let pack = self.pack;
        let index = self.index;
        pack.full
            .then(move || pack.edges_of(index))
            .into_iter()
            .flatten()
            .map(move |(kind, to)| (kind, to.map(|index| Word { pack, index })))
    }

    /// Every edge into it: (kind, the word it comes from), in text order. Kinds are those
    /// of `edges`.
    pub fn incoming(&self) -> impl Iterator<Item = (&'a str, Word<'a>)> + 'a {
        let pack = self.pack;
        let edges = if pack.full {
            let index = pack.incoming_index();
            let t = self.index as usize;
            &index.edges[index.starts[t] as usize..index.starts[t + 1] as usize]
        } else {
            &[]
        };
        edges.iter().map(move |&i| {
            let index = pack.edge_v(0, i as usize) as u32;
            (pack.edge_kind(i as usize), Word { pack, index })
        })
    }

    /// The words whose frames name it, each with the argument it fills, in text order.
    pub fn arg_of(&self) -> Vec<(Arg, Word<'a>)> {
        self.incoming()
            .filter_map(|(kind, from)| Some((Arg::from_name(kind)?, from)))
            .collect()
    }

    /// The words whose `subjref` names it, in text order.
    pub fn subject_of(&self) -> Vec<Word<'a>> {
        self.incoming()
            .filter_map(|(kind, from)| (kind == "subjref").then_some(from))
            .collect()
    }

    /// Every word for the same participant, in text order: the root its `referent`s lead
    /// to, and each word whose referents lead there.
    pub fn mentions(&self) -> Vec<Word<'a>> {
        let mut chain = vec![*self];
        let mut root = *self;
        while let Some(next) = root.referent().filter(|next| !chain.contains(next)) {
            chain.push(next);
            root = next;
        }
        let mut seen = BTreeSet::from([root.index]);
        let mut found = vec![root];
        let mut at = 0;
        while let Some(word) = found.get(at).copied() {
            at += 1;
            found.extend(
                word.incoming()
                    .filter(|(kind, from)| REFERENT.contains(kind) && seen.insert(from.index))
                    .map(|(_, from)| from),
            );
        }
        found.sort_unstable_by_key(|w| w.index);
        found
    }

    fn first_edge(&self, kinds: &[&str]) -> Option<Word<'a>> {
        self.edges()
            .find(|(kind, to)| kinds.contains(kind) && to.is_some())
            .and_then(|(_, to)| to)
    }
}
