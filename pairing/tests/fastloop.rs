//! The fast loop's contract: same bits on every target, pinned links kept,
//! only edited words filled, and saves that stay close to a cold rebuild.

mod synth;

use pairing::{FastLoop, Link, Opts, Origin, Pin, Saved, SourceWord, UnitInput};
use std::collections::BTreeSet;

fn inputs(text: &[synth::Verse]) -> Vec<UnitInput<'_>> {
    text.iter().map(|v| UnitInput { key: v.key, source: &v.source, target: &v.target, pinned: &[] }).collect()
}

/// The digests `examples/digest.rs` prints natively and under wasm32-wasip1
/// (Node's WASI). A change here is a change in links: say why in the commit.
#[test]
fn links_are_the_same_bits_on_every_target() {
    assert_eq!(format!("{:016x}", synth::digest()), "c7a14fe2e1e88223");
    assert_eq!(format!("{:016x}", synth::digest_model2_posterior()), "8c705b5d92427ad0");
}

#[test]
fn an_unchanged_save_costs_nothing_and_changes_nothing() {
    let text = synth::corpus(120, 80, 3);
    let mut fl = FastLoop::build(&inputs(&text), Opts::default());
    let before = fl.unit(5).cloned();
    assert_eq!(fl.update(&inputs(&text)[5]), Saved::default());
    assert_eq!(fl.unit(5).cloned(), before);
    assert_eq!(fl.edits_since_build(), 0);
}

#[test]
fn pinned_links_survive_an_edit_and_only_new_words_are_filled() {
    let text = synth::corpus(120, 80, 3);
    let mut ins = inputs(&text);
    let v = &text[10];
    let n = v.target.split(' ').count() as u32;
    // Pin every source word to its own position where it exists, vetted.
    let pins: Vec<Link> = (0..v.source.len() as u32)
        .filter(|&i| i < n)
        .map(|i| Link { source: i, target: i, conf: 1.0, origin: Origin::Vetted })
        .collect();
    let by_id: Vec<Pin> = pins
        .iter()
        .map(|l| Pin { source: v.source[l.source as usize].id, target: l.target, conf: l.conf, origin: l.origin })
        .collect();
    ins[10].pinned = &by_id;
    let mut fl = FastLoop::build(&ins, Opts::default());
    assert_eq!(fl.unit(10).unwrap().links, pins);

    // Append a word: every pinned link survives untouched, the new word is
    // the only one that may be filled.
    let edited = format!("{} w3", v.target);
    let saved = fl.update(&UnitInput { key: 10, source: &v.source, target: &edited, pinned: &[] });
    let u = fl.unit(10).unwrap();
    assert_eq!(saved.carried as usize, pins.len());
    assert_eq!(saved.dropped_vetted, 0);
    for p in &pins {
        assert!(u.links.contains(p), "{p:?} lost");
    }
    for l in u.links.iter().filter(|l| l.origin == Origin::Fast) {
        assert_eq!(l.target, n, "a fill landed on an old word: {l:?}");
    }

    // Replace the first word: its vetted link goes, counted.
    let mut words: Vec<&str> = edited.split(' ').collect();
    words[0] = "zz";
    let edited = words.join(" ");
    let saved = fl.update(&UnitInput { key: 10, source: &v.source, target: &edited, pinned: &[] });
    assert_eq!(saved.dropped_vetted, 1);
    assert!(!fl.unit(10).unwrap().links.iter().any(|l| l.target == 0 && l.origin == Origin::Vetted));
}

#[test]
fn pins_name_their_source_by_id_and_those_that_miss_are_counted() {
    let text = synth::corpus(120, 80, 3);
    let mut fl = FastLoop::build(&inputs(&text), Opts::default());
    // Ids as a host packs MACULA sources: not positions, not in order.
    let src = [
        SourceWord { id: 3 << 8, lemma: 1, content: true },
        SourceWord { id: 1 << 8 | 1 << 1, lemma: 2, content: false },
        SourceWord { id: 7 << 8, lemma: 3, content: true },
    ];
    fl.update(&UnitInput { key: 9001, source: &src, target: "w1 w2 w3", pinned: &[] });
    let pin = |source, target| Pin { source, target, conf: 1.0, origin: Origin::Vetted };
    // The third names no source word here; the fourth's target is past the words.
    let left_out = fl.pin(9001, &[pin(7 << 8, 0), pin(3 << 8, 2), pin(5 << 8, 1), pin(1 << 8 | 1 << 1, 9)]);
    assert_eq!(left_out, 2);
    let link = |source, target| Link { source, target, conf: 1.0, origin: Origin::Vetted };
    assert_eq!(fl.unit(9001).unwrap().links, [link(0, 2), link(2, 0)]);
    assert_eq!(fl.pin(4242, &[pin(3 << 8, 0)]), 1, "an unknown verse places nothing");
}

#[test]
fn a_new_verse_is_added_and_a_removed_one_is_gone() {
    let text = synth::corpus(120, 80, 3);
    let mut fl = FastLoop::build(&inputs(&text), Opts::default());
    let src = [SourceWord { id: 0, lemma: 1, content: true }, SourceWord { id: 1, lemma: 2, content: true }];
    fl.update(&UnitInput { key: 9000, source: &src, target: "w1 w2", pinned: &[] });
    let u = fl.unit(9000).unwrap();
    assert_eq!(u.spans, [(0, 2), (3, 5)]);
    assert!(u.links.iter().all(|l| l.origin == Origin::Fast));
    fl.remove(9000);
    fl.remove(3);
    assert!(fl.unit(9000).is_none() && fl.unit(3).is_none());
    assert_eq!(fl.units().count(), 120 - 1);
}

/// After many saves, the loop's links stay close to a cold rebuild of the
/// edited text. Unedited verses keep their build-time links (the host
/// re-links on rebuild), so drift there is the parameters'. Measured: 93.4%
/// of all links and 85.0% on the edited verses equal the rebuild's, after
/// 200 saves of 2 random words each on 400 verses (40% of the text touched).
#[test]
fn saves_stay_close_to_a_cold_rebuild() {
    let (all, on_edited) = drift(Opts::default());
    assert!(all >= 0.92, "all verses {all:.4}");
    assert!(on_edited >= 0.82, "edited verses {on_edited:.4}");
}

/// The same session with `Opts::model2_posterior()`. Measured: 95.0% of all
/// links and 88.6% on the 159 edited verses.
#[test]
fn saves_stay_close_to_a_cold_rebuild_with_the_posterior_recipe() {
    let (all, on_edited) = drift(Opts::model2_posterior());
    assert!(all >= 0.93, "all verses {all:.4}");
    assert!(on_edited >= 0.85, "edited verses {on_edited:.4}");
}

/// Links equal to a cold rebuild's after 200 saves: (all verses, edited verses).
fn drift(opts: Opts) -> (f64, f64) {
    let lemmas = 200;
    let mut text = synth::corpus(400, lemmas, 21);
    let mut fl = FastLoop::build(&inputs(&text), opts.clone());
    let mut r = synth::Rng(5);
    let mut edited = BTreeSet::new();
    for _ in 0..200 {
        let k = r.below(text.len() as u64) as usize;
        text[k].target = synth::edit(&text[k].target, 2, lemmas, &mut r);
        let v = &text[k];
        fl.update(&UnitInput { key: v.key, source: &v.source, target: &v.target, pinned: &[] });
        edited.insert(v.key);
    }
    let cold = FastLoop::build(&inputs(&text), opts);
    let agree = |keys: &mut dyn Iterator<Item = u32>| {
        let (mut same, mut all) = (0, 0);
        for k in keys {
            let a: BTreeSet<(u32, u32)> = fl.unit(k).unwrap().links.iter().map(|l| (l.source, l.target)).collect();
            let b: BTreeSet<(u32, u32)> = cold.unit(k).unwrap().links.iter().map(|l| (l.source, l.target)).collect();
            same += a.intersection(&b).count();
            all += a.len().max(b.len());
        }
        same as f64 / all.max(1) as f64
    };
    let all = agree(&mut text.iter().map(|v| v.key));
    let on_edited = agree(&mut edited.iter().copied());
    eprintln!("{} verses edited; links equal to a cold rebuild: {:.2}% all, {:.2}% edited", edited.len(), all * 100.0, on_edited * 100.0);
    (all, on_edited)
}
