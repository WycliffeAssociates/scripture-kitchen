//! The lowfat trees in the committed full fixture packs: MAT 1:1–6, LUK 3:36 and JHN 3:16
//! from fixtures/lowfat-greek.xml, GEN 5:28–32, GEN 32:1, NUM 26:33, 1CH 1:4 and PSA 13:6
//! from fixtures/lowfat-hebrew.xml.

use recipe::layout::{GROUP_BYTES, HEADER_BYTES, STR_BYTES, Section, TreeColumn};
use recipe::{Arg, MaculaId, OpenError, Recipe, VerseId};

const NT: &[u8] = include_bytes!("../fixtures/nt.recipe");
const NT_FULL: &[u8] = include_bytes!("../fixtures/nt.full.recipe");
const OT_FULL: &[u8] = include_bytes!("../fixtures/ot.full.recipe");

fn v(text: &str) -> VerseId {
    VerseId::parse(text).unwrap()
}

fn open(bytes: &[u8]) -> Recipe<'_> {
    Recipe::open(bytes).unwrap()
}

fn indices<'a>(words: impl Iterator<Item = recipe::Word<'a>>) -> Vec<u32> {
    words.map(|w| w.index()).collect()
}

#[test]
fn mat_1_2_to_6_is_one_sentence_of_clauses_that_leave_out_their_de() {
    let nt = open(NT_FULL);
    let tree = nt.tree().unwrap();
    assert_eq!((tree.sentence_count(), tree.node_count()), (5, 226));
    let s = nt
        .verse(v("MAT 1:2"))
        .unwrap()
        .sentences()
        .collect::<Vec<_>>();
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].tokens(), 8..90);
    let verses: Vec<String> = s[0].verses().map(|v| v.to_string()).collect();
    assert_eq!(
        verses,
        ["MAT 1:2", "MAT 1:3", "MAT 1:4", "MAT 1:5", "MAT 1:6"]
    );
    assert_eq!(tree.sentences_of(v("MAT 1:6")), Some(1..3));
    assert_eq!(tree.nodes_in(1), Some(7..61));

    let de = nt.word(13).unwrap();
    assert_eq!(de.text(), Some("δὲ"));
    let isaak = nt.word(12).unwrap();
    let clause = isaak.node().unwrap();
    assert_eq!(clause.index(), 11);
    assert_eq!((clause.class(), clause.rule()), (Some("cl"), Some("S-V-O")));
    assert!(clause.is_discontinuous());
    assert_eq!(indices(clause.words()), [12, 14, 15, 16]);
    assert_eq!(clause.span(), (12, 16));
    assert_eq!(clause.pieces().collect::<Vec<_>>(), [12..13, 14..17]);
    let around = de.node().unwrap();
    assert_eq!(around, clause.parent().unwrap());
    assert_eq!(around.class(), None);
    assert_eq!(indices(around.own_words()), [13]);
    assert!(around.contains(clause) && !clause.contains(around));
    assert_eq!(clause.sentence(), s[0]);
    assert_eq!(de.ancestors().count(), 2);

    let object = clause.children().find(|c| c.role() == Some("o")).unwrap();
    assert_eq!(indices(object.words()), [15, 16]);
    assert_eq!(object.rule(), Some("DetNP"));
    assert_eq!(object.attr("articular"), Some("true"));
    assert_eq!(object.attr("junction"), None);
}

#[test]
fn frames_and_referents_resolve_to_words() {
    let nt = open(NT_FULL);
    let begat = nt.word(9).unwrap();
    assert!(begat.lemma_is("γεννάω") && begat.is("tense", "aorist"));
    let args: Vec<(Arg, u32)> = begat
        .args()
        .into_iter()
        .map(|(a, w)| (a, w.index()))
        .collect();
    assert_eq!(args, [(Arg::A0, 8), (Arg::A1, 11)]);
    assert_eq!(nt.word(25).unwrap().referent().map(|w| w.index()), Some(21));
    assert_eq!(begat.subject(), None);

    let ot = open(OT_FULL);
    let begot = ot.word(11).unwrap();
    assert_eq!(begot.subject().map(|w| w.index()), Some(2));
    assert_eq!(
        begot
            .args()
            .into_iter()
            .map(|(a, w)| (a, w.index()))
            .collect::<Vec<_>>(),
        [(Arg::AA, 2), (Arg::A0, 12)]
    );
    let ani = ot.word(148).unwrap();
    assert_eq!(ani.verse(), v("PSA 13:6"));
    assert_eq!(
        ani.edges()
            .map(|(k, w)| (k, w.is_some()))
            .collect::<Vec<_>>(),
        [("participantref", false)]
    );
    assert_eq!(ani.referent(), None);
}

#[test]
fn theos_is_the_giver_and_the_lover_in_jhn_3_16() {
    let nt = open(NT_FULL);
    let word = |n| {
        let id = MaculaId {
            word: n,
            morpheme: 0,
            implied: false,
        };
        nt.word(nt.find(v("JHN 3:16"), id).unwrap()).unwrap()
    };
    let (loved, theos, son, gave, him) = (word(3), word(5), word(10), word(13), word(19));
    assert_eq!(theos.text(), Some("θεὸς"));
    assert_eq!(theos.arg_of(), [(Arg::A0, loved), (Arg::A0, gave)]);
    assert_eq!(theos.subject_of(), [gave]);
    assert_eq!(
        theos.incoming().collect::<Vec<_>>(),
        [("A0", loved), ("A0", gave), ("subjref", gave)]
    );
    assert_eq!(him.mentions(), [son, him]);
    assert_eq!(son.mentions(), [son, him]);
    assert_eq!(gave.mentions(), [gave]);
}

#[test]
fn hebrew_mentions_gather_every_pronoun_for_lemech() {
    let ot = open(OT_FULL);
    for from in [2, 23, 26, 31] {
        let mentions = ot.word(from).unwrap().mentions();
        assert_eq!(indices(mentions.into_iter()), [2, 23, 26, 31]);
    }
}

/// The NT fixture with its two `referent`s naming each other, and their tokens.
fn referents_in_a_loop() -> (Vec<u8>, [u32; 2]) {
    let nt = open(NT_FULL);
    let edges = section_at(NT_FULL, Section::Edges);
    let column = |c: usize| {
        (
            word_at(NT_FULL, edges + 8 + 8 * c),
            edges + word_at(NT_FULL, edges + 12 + 8 * c),
        )
    };
    let mut at = 0;
    let mut referents = Vec::new();
    for t in 0..nt.meta().tokens as u32 {
        for (kind, _) in nt.word(t).unwrap().edges() {
            if kind == "referent" {
                referents.push((at, t));
            }
            at += 1;
        }
    }
    let [(i, a), (j, b)] = referents[..] else {
        panic!("{referents:?}")
    };
    let mut bytes = NT_FULL.to_vec();
    let (width, to) = column(2);
    for (edge, target) in [(i, b), (j, a)] {
        let cell = to + edge * width;
        bytes[cell..cell + width].copy_from_slice(&(target + 1).to_le_bytes()[..width]);
    }
    (bytes, [a, b])
}

#[test]
fn mentions_end_on_a_loop_of_referents() {
    let (bytes, pair) = referents_in_a_loop();
    let nt = open(&bytes);
    for t in pair {
        assert_eq!(
            indices(nt.word(t).unwrap().mentions().into_iter()),
            pair.to_vec()
        );
    }
}

#[test]
fn incoming_edges_are_the_outgoing_ones_turned_round() {
    for pack in [open(NT_FULL), open(OT_FULL)] {
        let words = || (0..pack.meta().tokens as u32).map(|t| pack.word(t).unwrap());
        let mut total = 0;
        for word in words() {
            let mut scan = Vec::new();
            for from in words() {
                for (kind, to) in from.edges() {
                    if to == Some(word) {
                        scan.push((kind, from));
                    }
                }
            }
            total += scan.len();
            assert_eq!(word.incoming().collect::<Vec<_>>(), scan);
            let args = words()
                .flat_map(|from| {
                    from.args()
                        .into_iter()
                        .map(move |(arg, to)| (arg, from, to))
                })
                .filter(|(_, _, to)| *to == word)
                .map(|(arg, from, _)| (arg, from));
            assert!(word.arg_of().into_iter().eq(args));
            for from in words().filter(|w| w.subject() == Some(word)) {
                assert!(word.subject_of().contains(&from));
            }
            if let Some(antecedent) = word.referent() {
                assert!(word.mentions().contains(&antecedent));
            }
            assert!(word.mentions().contains(&word));
        }
        assert!(total > 20, "{total} edges");
    }
}

#[test]
fn hebrew_heads_follow_one_marked_child_down_to_one_word() {
    let ot = open(OT_FULL);
    let tree = ot.tree().unwrap();
    let heads: Vec<(u32, u32)> = tree
        .nodes()
        .filter_map(|n| Some((n.index(), n.head()?.index())))
        .collect();
    assert_eq!(
        heads,
        [
            (11, 20),
            (12, 20),
            (46, 74),
            (69, 112),
            (80, 130),
            (82, 130)
        ]
    );
    assert!(tree.node(12).unwrap().is_head());
    let nt = open(NT_FULL);
    assert!(nt.tree().unwrap().nodes().all(|n| !n.is_head()));
}

#[test]
fn every_node_reads_back_consistently_and_its_anchor_finds_it() {
    for pack in [open(NT_FULL), open(OT_FULL)] {
        let tree = pack.tree().unwrap();
        assert_eq!(tree.nodes().count() as u32, tree.node_count());
        for node in tree.nodes() {
            let mut words = indices(node.words());
            words.sort_unstable();
            assert_eq!(node.span(), (words[0], words[words.len() - 1]));
            let pieces: Vec<u32> = node.pieces().flatten().collect();
            assert_eq!(pieces, words);
            assert_eq!(node.is_discontinuous(), node.pieces().count() > 1);
            assert!(
                tree.nodes_in(node.sentence().index())
                    .unwrap()
                    .contains(&node.index())
            );
            for child in node.children() {
                assert_eq!(child.parent(), Some(node));
            }
            assert_eq!(
                node.descendants().count(),
                node.children()
                    .map(|c| 1 + c.descendants().count())
                    .sum::<usize>()
            );
            let found = tree.node_for(&node.anchor()).unwrap();
            assert!(found.contains(node) || node.contains(found));
            assert!(
                found
                    .children()
                    .all(|c| c.words().len() < found.words().len())
            );
            assert_eq!(found.words().len(), node.words().len());
        }
        for verse in pack.verse_ids() {
            let range = tree.sentences_of(verse).unwrap();
            for token in pack.verse(verse).unwrap().map(|t| t.index) {
                let word = pack.word(token).unwrap();
                assert!(range.contains(&word.sentence().unwrap().index()));
                if let Some(node) = tree.node_of(token) {
                    assert!(node.own_words().any(|w| w == word));
                }
            }
        }
        for id in 0..=pack.meta().lemmas as u16 {
            let scan: Vec<u32> = (0..pack.meta().tokens as u32)
                .filter(|t| pack.token(*t).unwrap().lemma == id)
                .collect();
            assert!(pack.tokens_of_lemma(id).eq(scan));
        }
    }
}

#[test]
fn node_for_is_none_across_sentences_and_a_slim_pack_has_no_trees() {
    let nt = open(NT_FULL);
    let tree = nt.tree().unwrap();
    let a = nt.word(0).unwrap();
    let b = nt.word(8).unwrap();
    assert_eq!(
        tree.node_for(&[(a.verse(), a.macula()), (b.verse(), b.macula())]),
        None
    );
    assert_eq!(tree.node_for(&[]), None);

    let slim = open(NT);
    assert!(slim.tree().is_none());
    let word = slim.word(9).unwrap();
    assert!(word.node().is_none() && word.sentence().is_none() && word.args().is_empty());
    assert_eq!(word.incoming().count(), 0);
    assert_eq!(word.mentions(), [word]);
    assert_eq!(slim.verse(v("MAT 1:2")).unwrap().sentences().count(), 0);
    assert_eq!(word.lemma(), "γεννάω");
}

fn section_at(bytes: &[u8], section: Section) -> usize {
    word_at(bytes, HEADER_BYTES + 8 * section as usize)
}

fn word_at(bytes: &[u8], at: usize) -> usize {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
}

fn problem(bytes: &[u8]) -> (&'static str, &'static str) {
    match Recipe::open(bytes) {
        Err(OpenError::Section { section, problem }) => (section, problem),
        other => panic!("{other:?}"),
    }
}

/// Writes `value` into row `row` of a tree column of the NT full fixture.
fn tree_patched(c: TreeColumn, row: usize, value: usize) -> Vec<u8> {
    let tree = section_at(NT_FULL, Section::Tree);
    let width = word_at(NT_FULL, tree + 8 + 8 * c as usize);
    let at = tree + word_at(NT_FULL, tree + 12 + 8 * c as usize) + row * width;
    let mut bytes = NT_FULL.to_vec();
    bytes[at..at + width].copy_from_slice(&(value as u32).to_le_bytes()[..width]);
    bytes
}

#[test]
fn a_corrupt_tree_section_is_refused() {
    let tree = |problem| ("tree", problem);
    let bytes = tree_patched(TreeColumn::Parent, 12, 2);
    assert_eq!(
        problem(&bytes),
        tree("a parent that is not the enclosing node")
    );
    let bytes = tree_patched(TreeColumn::Flags, 0, 4);
    assert_eq!(problem(&bytes), tree("a reserved flag set"));
    let bytes = tree_patched(TreeColumn::Leaves, 1, 0);
    assert_eq!(
        problem(&bytes),
        tree("leaves that are not the sentence's tokens once each")
    );
    let bytes = tree_patched(TreeColumn::First, 11, 13);
    assert_eq!(
        problem(&bytes),
        tree("a span or word count its leaves do not give")
    );
    let bytes = tree_patched(TreeColumn::NodeOf, 13, 1);
    assert_eq!(
        problem(&bytes),
        tree("a token whose node is outside its sentence")
    );
    let bytes = tree_patched(TreeColumn::End, 6, 2);
    assert_eq!(problem(&bytes), tree("a subtree past its sentence"));

    let at = section_at(NT_FULL, Section::Tree) + 12 + 8 * TreeColumn::Leaves as usize;
    let mut bytes = NT_FULL.to_vec();
    bytes[at] += 4;
    assert_eq!(
        problem(&bytes),
        tree("a column out of order or out of range")
    );
}

#[test]
fn a_corrupt_edge_or_node_group_section_is_refused() {
    let edges = section_at(NT_FULL, Section::Edges);
    let mut bytes = NT_FULL.to_vec();
    let (a, b) = (edges + 32, edges + 32 + STR_BYTES);
    let (first, second) = (bytes[a..b].to_vec(), bytes[b..b + STR_BYTES].to_vec());
    bytes[a..b].copy_from_slice(&second);
    bytes[b..b + STR_BYTES].copy_from_slice(&first);
    assert_eq!(
        problem(&bytes),
        ("edges", "kinds that are not strictly ascending strings")
    );

    let (width, at) = (word_at(NT_FULL, edges + 24), word_at(NT_FULL, edges + 28));
    let mut bytes = NT_FULL.to_vec();
    bytes[edges + at..edges + at + width].fill(0xFF);
    assert_eq!(
        problem(&bytes),
        ("edges", "an edge out of order or out of range")
    );

    let (width, at) = (word_at(NT_FULL, edges + 8), word_at(NT_FULL, edges + 12));
    let mut bytes = NT_FULL.to_vec();
    bytes[edges + at..edges + at + width].fill(0xFF);
    assert_eq!(
        problem(&bytes),
        ("edges", "an edge out of order or out of range")
    );

    let groups = section_at(NT_FULL, Section::NodeGroups);
    let mut bytes = NT_FULL.to_vec();
    bytes[groups + 16..groups + 20].copy_from_slice(&5u32.to_le_bytes());
    assert_eq!(
        problem(&bytes),
        ("node groups", "a group out of order or out of range")
    );
    assert_eq!(GROUP_BYTES, 40);
}
