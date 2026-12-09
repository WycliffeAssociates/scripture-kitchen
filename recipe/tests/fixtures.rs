//! The committed fixture packs, built by recipe-gen from fixtures/*.tsv and the
//! synthetic fixtures/tipnr.txt.

use recipe::layout::{
    AT_FILE_BYTES, AT_LEMMAS, AT_SCHEMA, BODY_START, HEADER_BYTES, SECTION_COUNT, STR_BYTES,
    Section, align,
};
use recipe::{MaculaId, OpenError, Recipe, Testament, VerseId};

const NT: &[u8] = include_bytes!("../fixtures/nt.recipe");
const OT: &[u8] = include_bytes!("../fixtures/ot.recipe");
const GREEK: &str = include_str!("../fixtures/macula-greek.tsv");
const HEBREW: &str = include_str!("../fixtures/macula-hebrew.tsv");

const NOAH: u16 = 0;
const NOAH_DAUGHTER_OF_ZELOPHEHAD: u16 = 1;
const LABAN: u16 = 2;
const DAVID: u16 = 4;
const ABRAM: u16 = 5;
const LORD: u16 = 6;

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

fn column(tsv: &str, name: &str) -> Vec<String> {
    let mut lines = tsv.lines();
    let head: Vec<&str> = lines.next().unwrap().split('\t').collect();
    let at = head.iter().position(|h| *h == name).unwrap();
    lines
        .map(|l| l.split('\t').nth(at).unwrap_or("").to_owned())
        .collect()
}

#[test]
fn content_flags_mark_nouns_verbs_adjectives_adverbs_and_numerals() {
    let pack = open(NT);
    let ln = column(GREEK, "ln");
    for token in (0..pack.meta().tokens as u32).filter_map(|t| pack.token(t)) {
        let negation = ln[token.index as usize].starts_with("69.");
        let content = matches!(token.class, "noun" | "verb" | "adj" | "adv" | "num") && !negation;
        assert_eq!(token.content, content, "{token:?}");
    }
    let ot = open(OT);
    for (t, pos) in column(HEBREW, "pos").iter().enumerate() {
        let content = matches!(pos.as_str(), "noun" | "verb" | "adjective" | "adverb");
        assert_eq!(ot.token(t as u32).unwrap().content, content, "OT token {t}");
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
        (Testament::New, 3, "org")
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
    bytes[AT_SCHEMA..AT_SCHEMA + 2].copy_from_slice(&4u16.to_le_bytes());
    let err = Recipe::open(&bytes).unwrap_err();
    assert_eq!(
        err,
        OpenError::Schema {
            found: 4,
            supported: 3
        }
    );
    assert_eq!(
        err.to_string(),
        "recipe pack schema 4; this reader reads schema 3"
    );

    assert!(Recipe::open(&NT[..NT.len() - 4]).is_err());
    assert!(Recipe::open(&NT[..HEADER_BYTES]).is_err());

    let mut bytes = NT.to_vec();
    let last_len = HEADER_BYTES + 8 * (SECTION_COUNT - 1) + 4;
    bytes[last_len] = bytes[last_len].wrapping_add(4);
    assert!(matches!(
        Recipe::open(&bytes),
        Err(OpenError::Section { .. })
    ));
}

#[test]
fn a_token_claimed_by_a_lettered_and_an_unlettered_reference_gets_no_entity() {
    let nt = open(NT);
    assert_eq!(nt.entity(ABRAM).unwrap().name, "Abram");
    let abraham = nt
        .verse(v("MAT 1:2"))
        .unwrap()
        .find(|t| nt.lemma(t.lemma).unwrap().strong == "11")
        .unwrap();
    assert!(abraham.name);
    assert_eq!(abraham.entity, None);
    assert!(nt.occurrences_of_entity(ABRAM).is_empty());
}

#[test]
fn a_lettered_reference_into_a_merged_verse_loses_its_letter() {
    let ot = open(OT);
    let lord: Vec<Option<u16>> = ot
        .verse(v("PSA 13:6"))
        .unwrap()
        .filter(|t| t.name)
        .map(|t| t.entity)
        .collect();
    assert_eq!(lord, [Some(LORD)]);
}

fn section_at(bytes: &[u8], section: Section) -> (usize, usize) {
    let at = HEADER_BYTES + 8 * section as usize;
    let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
    (word(at), word(at + 4))
}

/// The pack with one section's bytes replaced and the sections laid out again.
fn with_section(bytes: &[u8], section: Section, content: &[u8]) -> Vec<u8> {
    let mut out = bytes[..BODY_START].to_vec();
    for s in 0..SECTION_COUNT {
        let (offset, len) = section_at(bytes, Section::ALL[s]);
        let body = if s == section as usize {
            content
        } else {
            &bytes[offset..offset + len]
        };
        out.resize(align(out.len()), 0);
        let at = HEADER_BYTES + 8 * s;
        let start = out.len() as u32;
        out[at..at + 4].copy_from_slice(&start.to_le_bytes());
        out[at + 4..at + 8].copy_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(body);
    }
    let total = out.len() as u32;
    out[AT_FILE_BYTES..AT_FILE_BYTES + 4].copy_from_slice(&total.to_le_bytes());
    out
}

fn problem(bytes: &[u8]) -> (&'static str, &'static str) {
    match Recipe::open(bytes) {
        Err(OpenError::Section { section, problem }) => (section, problem),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_relaid_fixture_still_opens() {
    let (offset, len) = section_at(NT, Section::Lemmas);
    assert_eq!(
        with_section(NT, Section::Lemmas, &NT[offset..offset + len]),
        NT
    );
}

#[test]
fn a_pack_without_the_null_lemma_is_refused() {
    let mut bytes = with_section(NT, Section::Lemmas, &[]);
    bytes[AT_LEMMAS..AT_LEMMAS + 4].copy_from_slice(&0u32.to_le_bytes());
    assert_eq!(problem(&bytes), ("lemmas", "no NULL lemma"));
}

#[test]
fn a_verse_id_past_the_book_table_is_refused() {
    let (offset, len) = section_at(NT, Section::Verses);
    let mut verses = NT[offset..offset + len].to_vec();
    let last = verses.len() - 4;
    verses[last..].copy_from_slice(&(120u32 << 16 | 1 << 8 | 1).to_le_bytes());
    let bytes = with_section(NT, Section::Verses, &verses);
    assert_eq!(
        problem(&bytes),
        ("verses", "a verse id outside the book table")
    );
}

#[test]
fn a_section_length_past_the_end_of_memory_is_refused() {
    let mut bytes = NT.to_vec();
    let at = HEADER_BYTES + 8 * Section::Dstrongs as usize + 4;
    bytes[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(problem(&bytes).0, "dstrongs");
}

#[test]
fn a_code_table_out_of_order_is_refused() {
    let (offset, len) = section_at(NT, Section::Codes);
    let mut codes = NT[offset..offset + len].to_vec();
    let (first, second) = codes.split_at_mut(STR_BYTES);
    first.swap_with_slice(&mut second[..STR_BYTES]);
    let bytes = with_section(NT, Section::Codes, &codes);
    assert_eq!(
        problem(&bytes),
        ("codes", "a code table not strictly ascending")
    );
}

#[test]
fn every_token_carries_its_macula_id_and_find_returns_it() {
    for (bytes, tsv) in [(NT, GREEK), (OT, HEBREW)] {
        let pack = open(bytes);
        let ids = column(tsv, "xml:id");
        for (t, id) in ids.iter().enumerate() {
            let token = pack.token(t as u32).unwrap();
            let (number, implied) = match id.strip_suffix('ה') {
                Some(number) => (number, true),
                None => (id.as_str(), false),
            };
            let word: u16 = number[9..12].parse().unwrap();
            let morpheme: u8 = number.get(12..13).map_or(0, |m| m.parse().unwrap());
            let want = MaculaId {
                word,
                morpheme,
                implied,
            };
            assert_eq!(token.macula, want, "{id}");
            let verse = pack.verse_of(t as u32).unwrap();
            assert_eq!(pack.find(verse, want), Some(t as u32), "{id}");
        }
    }
    let nt = open(NT);
    let noah = MaculaId {
        word: 8,
        morpheme: 0,
        implied: false,
    };
    assert_eq!(
        nt.find(v("LUK 3:36"), noah)
            .map(|t| nt.token(t).unwrap().entity.is_some()),
        Some(true)
    );
    assert_eq!(nt.find(v("LUK 3:36"), MaculaId { word: 99, ..noah }), None);
}
