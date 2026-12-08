//! The committed fixture packs, built by recipe-gen from fixtures/*.tsv and the
//! synthetic fixtures/tipnr.txt.

use recipe::layout::{AT_SCHEMA, HEADER_BYTES};
use recipe::{OpenError, Recipe, Testament, VerseId};

const NT: &[u8] = include_bytes!("../fixtures/nt.recipe");
const OT: &[u8] = include_bytes!("../fixtures/ot.recipe");
const GREEK: &str = include_str!("../fixtures/macula-greek.tsv");
const HEBREW: &str = include_str!("../fixtures/macula-hebrew.tsv");

const NOAH: u16 = 0;
const NOAH_DAUGHTER_OF_ZELOPHEHAD: u16 = 1;
const LABAN: u16 = 2;
const DAVID: u16 = 4;

fn v(text: &str) -> VerseId {
    VerseId::parse(text).unwrap()
}

fn open(bytes: &[u8]) -> Recipe<'_> {
    Recipe::open(bytes).unwrap()
}

/// `(ref, strong, type)` per TSV row, in file order.
fn rows(tsv: &str, strong: &str) -> Vec<(String, String, String)> {
    let mut lines = tsv.lines();
    let head: Vec<&str> = lines.next().unwrap().split('\t').collect();
    let at = |name: &str| head.iter().position(|h| *h == name).unwrap();
    let (r, s, k) = (at("ref"), at(strong), at("type"));
    lines
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (
                f[r].split('!').next().unwrap().to_owned(),
                f[s].to_owned(),
                f[k].to_owned(),
            )
        })
        .collect()
}

#[test]
fn tokens_follow_the_tsv_rows_with_lemma_ids_by_first_occurrence() {
    for (bytes, tsv, strong) in [(NT, GREEK, "strong"), (OT, HEBREW, "strongnumberx")] {
        let pack = open(bytes);
        let rows = rows(tsv, strong);
        assert_eq!(pack.meta().tokens, rows.len());
        let mut first: Vec<&str> = Vec::new();
        for (index, (verse, strong, kind)) in rows.iter().enumerate() {
            let token = pack.token(index as u32).unwrap();
            assert_eq!(pack.verse_of(index as u32), Some(v(verse)));
            if !first.contains(&strong.as_str()) {
                first.push(strong);
            }
            let expected = first.iter().position(|s| s == strong).unwrap() + 1;
            assert_eq!(usize::from(token.lemma), expected, "row {index}");
            assert_eq!(pack.lemma(token.lemma).unwrap().strong, strong);
            assert_eq!(token.name, kind == "proper", "row {index}");
        }
        assert_eq!(pack.meta().lemmas, first.len() + 1);
    }
}

#[test]
fn lemma_zero_is_null_and_never_occurs() {
    let pack = open(NT);
    let null = pack.lemma(0).unwrap();
    assert_eq!(
        (null.strong, null.gloss, null.lemma, null.count),
        ("", "", "", 0)
    );
    assert!(pack.occurrences_of_lemma(0).is_empty());
}

#[test]
fn content_flags_mark_nouns_verbs_adjectives_adverbs_and_numerals() {
    let pack = open(NT);
    for token in (0..pack.meta().tokens as u32).filter_map(|t| pack.token(t)) {
        let content = matches!(token.class, "noun" | "verb" | "adj" | "adv" | "num");
        assert_eq!(token.content, content, "{token:?}");
    }
    let book = pack.verse(v("MAT 1:1")).unwrap().next().unwrap();
    assert_eq!((book.class, book.content, book.name), ("noun", true, false));
}

#[test]
fn noah_in_genesis_chronicles_and_luke_is_one_entity() {
    let (nt, ot) = (open(NT), open(OT));
    let noah = ot.entity(NOAH).unwrap();
    assert_eq!((noah.ustrong, noah.name), ("H5146", "Noah"));
    assert_eq!(noah.dstrongs, ["H5146", "G3575"]);
    assert_eq!(nt.entity(NOAH), Some(noah));
    assert_eq!(
        ot.occurrences_of_entity(NOAH),
        [v("GEN 5:29"), v("GEN 5:30"), v("GEN 5:32"), v("1CH 1:4")]
    );
    assert_eq!(nt.occurrences_of_entity(NOAH), [v("LUK 3:36")]);
    let both = ot
        .verse(v("GEN 5:32"))
        .unwrap()
        .filter(|t| t.entity == Some(NOAH))
        .count();
    assert_eq!(both, 2);
}

#[test]
fn noah_daughter_of_zelophehad_is_another_entity() {
    let ot = open(OT);
    assert_eq!(
        ot.entity(NOAH_DAUGHTER_OF_ZELOPHEHAD).unwrap().ustrong,
        "H5270"
    );
    let named: Vec<Option<u16>> = ot
        .verse(v("NUM 26:33"))
        .unwrap()
        .filter(|t| ot.lemma(t.lemma).unwrap().strong == "5270")
        .map(|t| t.entity)
        .collect();
    assert_eq!(named, [Some(NOAH_DAUGHTER_OF_ZELOPHEHAD)]);
}

#[test]
fn an_english_reference_lands_on_its_org_verse() {
    let ot = open(OT);
    assert!(ot.verse(v("GEN 31:55")).is_none());
    assert_eq!(ot.occurrences_of_entity(LABAN), [v("GEN 32:1")]);
    let labans = ot
        .verse(v("GEN 32:1"))
        .unwrap()
        .filter(|t| t.entity == Some(LABAN))
        .count();
    assert_eq!(labans, 2);
}

#[test]
fn a_name_tipnr_does_not_list_keeps_its_flag_and_no_entity() {
    let ot = open(OT);
    let shem = ot
        .verse(v("GEN 5:32"))
        .unwrap()
        .find(|t| ot.lemma(t.lemma).unwrap().strong == "8035")
        .unwrap();
    assert!(shem.name);
    assert_eq!(shem.entity, None);
}

#[test]
fn meta_morphs_and_licences() {
    let nt = open(NT);
    let m = nt.meta();
    assert_eq!(
        (m.testament, m.schema, m.versification),
        (Testament::New, 1, "org")
    );
    assert!(
        m.licences[0].starts_with("Contains data from MACULA Greek, © Biblica, Inc., CC BY 4.0.")
    );
    assert_eq!(
        m.licences[1],
        "Synthetic records in TIPNR's format, written for these tests."
    );
    let book = nt.verse(v("MAT 1:1")).unwrap().next().unwrap();
    let morph = nt.morph(book.morph).unwrap();
    assert_eq!(morph.tag, "N-NSF");
    assert_eq!(
        morph.dims,
        [
            ("number", "singular"),
            ("gender", "feminine"),
            ("case", "nominative")
        ]
    );
    assert_eq!(open(OT).meta().testament, Testament::Old);
    assert_eq!(
        nt.occurrences_of_entity(DAVID),
        [v("MAT 1:1"), v("MAT 1:6")]
    );
}

#[test]
fn a_bad_magic_schema_or_truncation_is_refused() {
    let mut bytes = NT.to_vec();
    bytes[0] = b'X';
    assert_eq!(Recipe::open(&bytes).unwrap_err(), OpenError::Magic);

    let mut bytes = NT.to_vec();
    bytes[AT_SCHEMA..AT_SCHEMA + 2].copy_from_slice(&2u16.to_le_bytes());
    let err = Recipe::open(&bytes).unwrap_err();
    assert_eq!(
        err,
        OpenError::Schema {
            found: 2,
            supported: 1
        }
    );
    assert_eq!(
        err.to_string(),
        "recipe pack schema 2; this reader reads schema 1"
    );

    assert!(Recipe::open(&NT[..NT.len() - 4]).is_err());
    assert!(Recipe::open(&NT[..HEADER_BYTES]).is_err());

    let mut bytes = NT.to_vec();
    let last_len = HEADER_BYTES + 8 * 14 + 4;
    bytes[last_len] = bytes[last_len].wrapping_add(4);
    assert!(matches!(
        Recipe::open(&bytes),
        Err(OpenError::Section { .. })
    ));
}
