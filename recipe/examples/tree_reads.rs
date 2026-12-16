//! Times the tree reads over a full pack.
//!
//! ```text
//! cargo run --release -p recipe --example tree_reads -- target/recipe/nt.full.recipe
//! ```

use std::hint::black_box;
use std::time::{Duration, Instant};

use recipe::Recipe;

fn timed<T>(f: impl FnOnce() -> T) -> (T, Duration) {
    let start = Instant::now();
    let out = black_box(f());
    (out, start.elapsed())
}

fn main() {
    let path = std::env::args().nth(1).expect("a full pack path");
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let (pack, open) = timed(|| Recipe::open(&bytes).unwrap());
    let tree = pack.tree().expect("a pack with trees");
    let (nodes, tokens) = (tree.node_count() as usize, pack.meta().tokens);
    println!(
        "{path}: open {open:.1?}; {} sentences, {nodes} nodes",
        tree.sentence_count()
    );
    let per = |d: Duration, n: usize| d.as_nanos() as f64 / n as f64;

    let (n, d) = timed(|| {
        tree.nodes()
            .map(|n| {
                let fields = [n.class(), n.role(), n.rule(), n.clause_type()];
                let up = n.parent().map_or(0, |p| p.index());
                fields.iter().flatten().map(|s| s.len()).sum::<usize>()
                    + up as usize
                    + n.span().1 as usize
                    + n.is_discontinuous() as usize
            })
            .sum::<usize>()
    });
    println!(
        "  class role rule clause_type parent span flag, every node: {d:.1?} ({:.0} ns a node) [{n}]",
        per(d, nodes)
    );
    let (n, d) = timed(|| {
        tree.nodes()
            .map(|n| n.words().map(|w| w.index() as usize).sum::<usize>())
            .sum::<usize>()
    });
    let leaves: usize = tree.nodes().map(|n| n.words().len()).sum();
    println!(
        "  words() of every node, {leaves} words: {d:.1?} ({:.1} ns a word) [{n}]",
        per(d, leaves)
    );
    let (n, d) = timed(|| tree.nodes().map(|n| n.children().count()).sum::<usize>());
    println!("  children() of every node: {d:.1?} [{n}]");
    let (n, d) = timed(|| {
        (0..tokens as u32)
            .filter_map(|t| tree.node_of(t))
            .map(|n| n.index() as usize)
            .sum::<usize>()
    });
    println!(
        "  node_of every token: {d:.1?} ({:.1} ns a token) [{n}]",
        per(d, tokens)
    );
    let (n, d) = timed(|| {
        (0..tokens as u32)
            .filter_map(|t| pack.word(t)?.ancestors().last())
            .count()
    });
    println!(
        "  ancestors() to the root from every token: {d:.1?} ({:.0} ns a token) [{n}]",
        per(d, tokens)
    );
    let verses: Vec<_> = pack.verse_ids().collect();
    let (n, d) = timed(|| {
        verses
            .iter()
            .filter_map(|v| tree.sentences_of(*v))
            .map(|r| r.len())
            .sum::<usize>()
    });
    println!(
        "  sentences_of every verse: {d:.1?} ({:.0} ns a verse) [{n}]",
        per(d, verses.len())
    );
    let (n, d) = timed(|| tree.sentences().map(|s| s.verses().count()).sum::<usize>());
    println!("  verses() of every sentence: {d:.1?} [{n}]");
    let (n, d) = timed(|| {
        (0..tokens as u32)
            .filter_map(|t| pack.word(t))
            .map(|w| w.edges().count())
            .sum::<usize>()
    });
    println!("  edges() of every token: {d:.1?} [{n} edges]");

    let (n, d) = timed(|| pack.word(0).map_or(0, |w| w.incoming().count()));
    println!("  the first incoming(), which builds the index: {d:.1?} [{n}]");
    let (n, d) = timed(|| {
        (0..tokens as u32)
            .filter_map(|t| pack.word(t))
            .map(|w| w.incoming().count())
            .sum::<usize>()
    });
    println!("  incoming() of every token: {d:.1?} [{n} edges]");
    let (n, d) = timed(|| {
        (0..tokens as u32)
            .filter_map(|t| pack.word(t))
            .map(|w| w.mentions().len())
            .max()
    });
    println!("  mentions() of every token: {d:.1?} [longest {n:?}]");

    let anchors: Vec<_> = tree.nodes().map(|n| n.anchor()).collect();
    let anchored: usize = anchors.iter().map(Vec::len).sum();
    let (found, d) = timed(|| {
        anchors
            .iter()
            .filter_map(|a| tree.node_for(a))
            .collect::<Vec<_>>()
    });
    println!(
        "  node_for every node's anchor, {anchored} words: {d:.1?} ({:.0} ns a node)",
        per(d, nodes)
    );
    let lower = tree.nodes().zip(&found).filter(|(n, f)| n != *f).count();
    println!("  {lower} nodes have a child with the same words, so their anchor finds the child");

    let lemmas = pack.meta().lemmas as u16;
    let (n, d) = timed(|| {
        (0..lemmas)
            .map(|l| pack.tokens_of_lemma(l).count())
            .sum::<usize>()
    });
    println!(
        "  tokens_of_lemma for all {lemmas} lemmas: {d:.1?} ({:.0} µs a lemma) [{n}]",
        per(d, lemmas as usize) / 1000.0
    );

    let heads = tree.nodes().filter(|n| n.head().is_some()).count();
    let marked = tree.nodes().filter(|n| n.is_head()).count();
    let pieces: usize = tree
        .nodes()
        .filter(|n| n.is_discontinuous())
        .map(|n| n.pieces().count())
        .sum();
    let discontinuous = tree.nodes().filter(|n| n.is_discontinuous()).count();
    println!(
        "  head(): {heads} nodes resolve to a word; {marked} carry head; {discontinuous} discontinuous nodes in {pieces} pieces"
    );
}
