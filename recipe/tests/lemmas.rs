//! Lemma lookups by spelling over the committed fixture packs.

use recipe::{Fold, Recipe};

const NT: &[u8] = include_bytes!("../fixtures/nt.recipe");
const OT: &[u8] = include_bytes!("../fixtures/ot.recipe");

fn id_of(pack: &Recipe<'_>, lemma: &str) -> u16 {
    (1..pack.meta().lemmas as u16)
        .find(|&id| pack.lemma(id).unwrap().lemma == lemma)
        .unwrap_or_else(|| panic!("{lemma} is in the fixture"))
}

#[test]
fn a_greek_lemma_is_found_however_it_is_spelled() {
    let nt = Recipe::open(NT).unwrap();
    let begat = id_of(&nt, "γεννάω");
    for spelling in ["γεννάω", "γεννὰω", "γενν\u{1F71}ω", "γεννα\u{301}ω"] {
        assert_eq!(nt.lemma_id(spelling), Some(begat), "{spelling}");
    }
    assert_eq!(nt.lemma_ids("γεννάω", Fold::None), [begat]);
    assert!(nt.lemma_ids("Γεννάω", Fold::None).is_empty());
    assert_eq!(nt.lemma_id("Γεννάω"), None);
    assert_eq!(nt.lemmas_like("γενναω"), [begat]);
    assert_eq!(nt.lemmas_like("Γεννάω"), [begat]);
    assert_eq!(nt.lemma_id("λόγος"), None);
    assert!(nt.lemmas_like("λογος").is_empty());
}

#[test]
fn a_hebrew_lemma_is_found_without_its_points_only_loosely() {
    let ot = Recipe::open(OT).unwrap();
    let noah = id_of(&ot, "נֹחַ");
    assert_eq!(ot.lemma_id("נֹחַ"), Some(noah));
    assert_eq!(ot.lemma_id("נֹ֖חַ"), Some(noah));
    assert_eq!(ot.lemma_id("נח"), None);
    assert!(ot.lemmas_like("נח").contains(&noah));
}

#[test]
fn every_lemma_finds_itself_at_every_fold() {
    for bytes in [NT, OT] {
        let pack = Recipe::open(bytes).unwrap();
        for id in 1..pack.meta().lemmas as u16 {
            let lemma = pack.lemma(id).unwrap().lemma;
            for fold in [Fold::None, Fold::Key, Fold::Loose] {
                let ids = pack.lemma_ids(lemma, fold);
                assert!(ids.contains(&id), "{lemma} at {fold:?}: {ids:?}");
                assert!(ids.is_sorted(), "{lemma} at {fold:?}: {ids:?}");
            }
        }
        assert!(pack.lemma_ids("", Fold::Key).is_empty());
    }
}

#[test]
fn a_clone_looks_up_alike() {
    let nt = Recipe::open(NT).unwrap();
    let begat = nt.lemma_id("γεννάω");
    assert_eq!(nt.clone().lemma_id("γεννάω"), begat);
}
