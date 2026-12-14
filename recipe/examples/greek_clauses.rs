//! Two clause queries over the NT full pack, in plain Rust over the tree handles.
//!
//! ```text
//! cargo run --release -p recipe --example greek_clauses -- target/recipe/nt.full.recipe
//! ```

use std::collections::BTreeMap;

use recipe::{Node, Recipe, Word};

fn main() {
    let path = std::env::args().nth(1).expect("a full NT pack path");
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let nt = Recipe::open(&bytes).unwrap();
    let tree = nt.tree().expect("a pack with trees");
    let at = |n: &Node| nt.word(n.span().0).unwrap().verse().to_string();

    println!("ἵνα clauses by the mood and tense of their verbs");
    let mut kinds: BTreeMap<&str, Vec<Node>> = BTreeMap::new();
    let words = (0..nt.meta().tokens as u32).filter_map(|t| nt.word(t));
    for hina in words.filter(|w| w.lemma_is("ἵνα")) {
        let Some(clause) = hina.node() else { continue };
        let verbs: Vec<Word> = clause
            .words()
            .filter(|w| w.index() > hina.index() && is_verb(w) && verb_of(*w, clause))
            .collect();
        let kind = if verbs
            .iter()
            .any(|v| v.is("mood", "subjunctive") && v.is("tense", "aorist"))
        {
            "aorist subjunctive"
        } else if verbs.iter().any(|v| v.is("mood", "subjunctive")) {
            "other subjunctive"
        } else if verbs.is_empty() {
            "no verb"
        } else {
            "no subjunctive"
        };
        kinds.entry(kind).or_default().push(clause);
    }
    for (kind, clauses) in &kinds {
        let refs: Vec<String> = clauses.iter().take(4).map(&at).collect();
        println!("  {:>5}  {kind:<20} {}", clauses.len(), refs.join(", "));
    }

    println!("participle clauses before their clause's main verb");
    let finite = ["indicative", "imperative", "subjunctive", "optative"];
    let mut found: Vec<(Node, Node, Word)> = Vec::new();
    for clause in tree.nodes().filter(|n| n.class() == Some("cl")) {
        let Some(verb) = clause
            .own_words()
            .find(|w| finite.iter().any(|m| w.is("mood", m)))
        else {
            continue;
        };
        let participles = clause
            .children()
            .filter(|c| c.class() == Some("cl") && c.span().1 < verb.index())
            .filter(|c| c.own_words().any(|w| w.is("mood", "participle")));
        found.extend(participles.map(|p| (clause, p, verb)));
    }
    let mut clauses: Vec<Node> = found.iter().map(|(c, ..)| *c).collect();
    clauses.dedup();
    let refs: Vec<String> = clauses.iter().take(6).map(&at).collect();
    println!(
        "  {} participle clauses before the main verb of {} clauses: {}",
        found.len(),
        clauses.len(),
        refs.join(", ")
    );
    for (_, participle, verb) in found.iter().take(3) {
        println!(
            "  {}  {} … {}",
            at(participle),
            text(participle),
            verb.text().unwrap()
        );
    }
}

fn is_verb(word: &Word) -> bool {
    word.token().class == "verb"
}

/// No group between the word and the clause has a verb of its own.
fn verb_of(word: Word, clause: Node) -> bool {
    word.ancestors()
        .take_while(|n| *n != clause)
        .skip(1)
        .all(|n| !n.own_words().any(|w| is_verb(&w)))
}

fn text(node: &Node) -> String {
    let mut words: Vec<Word> = node.words().collect();
    words.sort_by_key(|w| w.index());
    words
        .iter()
        .filter_map(|w| w.text())
        .collect::<Vec<_>>()
        .join(" ")
}
