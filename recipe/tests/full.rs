//! The committed full fixture packs, built by recipe-gen from the same fixtures/*.tsv as
//! the slim ones.

use recipe::layout::{AT_FULL_SECTIONS, FIELD_BYTES, HEADER_BYTES, STR_BYTES, Section};
use recipe::{Field, MaculaId, OpenError, Recipe, VerseId};

const NT: &[u8] = include_bytes!("../fixtures/nt.recipe");
const OT: &[u8] = include_bytes!("../fixtures/ot.recipe");
const NT_FULL: &[u8] = include_bytes!("../fixtures/nt.full.recipe");
const OT_FULL: &[u8] = include_bytes!("../fixtures/ot.full.recipe");

fn v(text: &str) -> VerseId {
    VerseId::parse(text).unwrap()
}

fn open(bytes: &[u8]) -> Recipe<'_> {
    Recipe::open(bytes).unwrap()
}

fn word(word: u16) -> MaculaId {
    MaculaId {
        word,
        morpheme: 0,
        implied: false,
    }
}

#[test]
fn a_slim_pack_has_no_full_columns_and_reads_as_the_full_packs_slim_columns() {
    for (slim, full) in [(open(NT), open(NT_FULL)), (open(OT), open(OT_FULL))] {
        assert!(!slim.has_full() && slim.full().is_none());
        assert!(full.has_full());
        let m = slim.meta();
        assert_eq!(m, full.meta());
        assert!(slim.verse_ids().eq(full.verse_ids()));
        assert!(slim.dimensions().eq(full.dimensions()));
        for t in 0..=m.tokens as u32 {
            assert_eq!(slim.token(t), full.token(t));
            assert_eq!(slim.verse_of(t), full.verse_of(t));
            if let (Some(token), Some(verse)) = (slim.token(t), slim.verse_of(t)) {
                assert_eq!(full.find(verse, token.macula), Some(t));
            }
        }
        for id in 0..=m.lemmas as u16 {
            assert_eq!(slim.lemma(id), full.lemma(id));
            assert_eq!(slim.occurrences_of_lemma(id), full.occurrences_of_lemma(id));
            assert_eq!(slim.occurrences_of_group(id), full.occurrences_of_group(id));
        }
        for id in 0..=m.morphs as u16 {
            assert_eq!(slim.morph(id), full.morph(id));
        }
        for id in 0..=m.entities as u16 {
            assert_eq!(slim.entity(id), full.entity(id));
            assert_eq!(
                slim.occurrences_of_entity(id),
                full.occurrences_of_entity(id)
            );
        }
    }
}

#[test]
fn each_testament_keeps_the_columns_its_tsv_has() {
    let nt = open(NT_FULL).full().unwrap();
    assert!(nt.fields().eq([
        "text",
        "after",
        "normalized",
        "lemma",
        "english",
        "gloss",
        "mandarin",
        "type",
        "domain",
        "ln",
        "frame",
        "subjref",
        "referent",
    ]));
    let ot = open(OT_FULL).full().unwrap();
    assert!(ot.fields().eq([
        "text",
        "after",
        "transliteration",
        "lemma",
        "english",
        "gloss",
        "mandarin",
        "sensenumber",
        "greek",
        "greekstrong",
        "lexdomain",
        "contextualdomain",
        "coredomain",
        "sdbh",
        "extends",
        "frame",
        "subjref",
        "participantref",
    ]));
    for field in Field::ALL {
        assert_eq!(Field::from_name(field.name()), Some(field));
    }
}

#[test]
fn mat_1_1_word_by_word() {
    let pack = open(NT_FULL);
    let full = pack.full().unwrap();
    let book = pack.find(v("MAT 1:1"), word(1)).unwrap();
    assert_eq!(full.text(book), Some("Βίβλος"));
    assert_eq!(full.after(book), Some(" "));
    assert_eq!(full.gloss(book), Some("[The] book"));
    assert_eq!(full.english(book), Some("book"));
    assert_eq!(full.lemma(book), Some("βίβλος"));
    let get = |field| full.get(book, field);
    assert_eq!(get(Field::Normalized), Some("Βίβλος"));
    assert_eq!(get(Field::Mandarin), Some("谱"));
    assert_eq!(get(Field::Type), Some("common"));
    assert_eq!(get(Field::Domain), Some("033005"));
    assert_eq!(get(Field::Ln), Some("33.38"));
    assert_eq!(get(Field::Frame), Some(""));
    assert_eq!(get(Field::Transliteration), None);
    assert_eq!(get(Field::Sdbh), None);
    assert_eq!(full.get(pack.meta().tokens as u32, Field::Text), None);
    assert_eq!(
        full.verse_text(v("MAT 1:1")).unwrap(),
        "Βίβλος γενέσεως Ἰησοῦ χριστοῦ υἱοῦ Δαυὶδ υἱοῦ Ἀβραάμ."
    );
    let genealogy = pack.find(v("MAT 1:1"), word(2)).unwrap();
    assert_eq!(full.get(genealogy, Field::Ln), Some("10.24 33.19"));
}

#[test]
fn greek_punctuation_has_no_space_after_it_until_the_verse_is_rendered() {
    let pack = open(NT_FULL);
    let full = pack.full().unwrap();
    let isaac = pack.find(v("MAT 1:2"), word(4)).unwrap();
    assert_eq!(
        (full.text(isaac), full.after(isaac)),
        (Some("Ἰσαάκ"), Some(","))
    );
    assert!(
        full.verse_text(v("MAT 1:2"))
            .unwrap()
            .starts_with("Ἀβραὰμ ἐγέννησεν τὸν Ἰσαάκ, Ἰσαὰκ δὲ ἐγέννησεν τὸν Ἰακώβ, ")
    );
    assert_eq!(
        full.verse_text(v("LUK 3:36")).unwrap(),
        "τοῦ Καϊνὰμ τοῦ Ἀρφαξὰδ τοῦ Σὴμ τοῦ Νῶε τοῦ Λάμεχ "
    );
    assert_eq!(pack.verse(v("JHN 1:1")).map(|_| ()), None);
    assert_eq!(full.verse_text(v("JHN 1:1")), None);
}

#[test]
fn frames_and_referents_name_macula_words() {
    let pack = open(NT_FULL);
    let full = pack.full().unwrap();
    let begot = pack.find(v("MAT 1:2"), word(2)).unwrap();
    assert_eq!(
        full.get(begot, Field::Frame),
        Some("A0:n40001002001 A1:n40001002004")
    );
    let his = pack.find(v("MAT 1:2"), word(18)).unwrap();
    assert_eq!(full.get(his, Field::Referent), Some("n40001002014"));
}

#[test]
fn gen_32_1_keeps_its_morphemes_and_the_implied_article() {
    let pack = open(OT_FULL);
    let full = pack.full().unwrap();
    let at = |morpheme, implied| {
        let id = MaculaId {
            word: 3,
            morpheme,
            implied,
        };
        pack.find(v("GEN 32:1"), id).unwrap()
    };
    let (prep, article, noun) = (at(1, false), at(1, true), at(2, false));
    assert_eq!((prep + 1, article + 1), (article, noun));
    assert_eq!(full.text(prep), Some("בַּ"));
    assert_eq!(full.after(prep), Some(""));
    assert_eq!(full.get(prep, Field::Greek), Some("τὸ"));
    assert_eq!(full.text(article), Some(""));
    assert_eq!(full.get(article, Field::Transliteration), Some("–"));
    assert_eq!(full.gloss(article), Some("the"));
    assert_eq!(full.get(article, Field::Type), Some("definite article"));
    assert_eq!(full.text(noun), Some("בֹּ֗קֶר"));
    assert_eq!(full.after(noun), Some(" "));
    assert_eq!(full.lemma(noun), Some("בֹּקֶר"));
    let get = |field| full.get(noun, field);
    assert_eq!(get(Field::Gloss), Some("morning"));
    assert_eq!(get(Field::Transliteration), Some("bōqer"));
    assert_eq!(get(Field::SenseNumber), Some("1"));
    assert_eq!(get(Field::Greek), Some("πρωὶ"));
    assert_eq!(get(Field::GreekStrong), Some("5459"));
    assert_eq!(get(Field::LexDomain), Some("002002002010"));
    assert_eq!(get(Field::CoreDomain), Some("180 100"));
    assert_eq!(get(Field::Sdbh), Some("001149001001000"));
    assert_eq!(get(Field::Type), Some("common"));
    assert_eq!(get(Field::ContextualDomain), Some(""));
    assert_eq!(get(Field::Extends), Some(""));
    assert_eq!(get(Field::Ln), None);
    assert_eq!(
        full.verse_text(v("GEN 32:1")).unwrap(),
        "וַיַּשְׁכֵּ֨ם לָבָ֜ן בַּבֹּ֗קֶר וַיְנַשֵּׁ֧ק לְבָנָ֛יו וְלִבְנוֹתָ֖יו וַיְבָ֣רֶךְ אֶתְהֶ֑ם וַיֵּ֛לֶךְ וַיָּ֥שָׁב לָבָ֖ן לִמְקֹמֽוֹ׃"
    );
}

#[test]
fn a_hebrew_word_joins_its_morphemes_and_a_maqaf_but_not_the_next_word() {
    let pack = open(OT_FULL);
    let full = pack.full().unwrap();
    let lived = pack
        .find(
            v("GEN 5:28"),
            MaculaId {
                word: 1,
                morpheme: 2,
                implied: false,
            },
        )
        .unwrap();
    assert_eq!(full.after(lived), Some("־"));
    assert_eq!(full.get(lived, Field::Frame), Some("A0:010050280021;"));
    assert!(
        full.verse_text(v("GEN 5:28"))
            .unwrap()
            .starts_with("וַֽיְחִי־לֶ֕מֶךְ שְׁתַּ֧יִם")
    );
    let tokens: Vec<_> = pack.verse(v("PSA 13:6")).unwrap().collect();
    let unspaced = tokens
        .windows(2)
        .filter(|pair| pair[0].macula.word != pair[1].macula.word)
        .filter(|pair| full.after(pair[0].index) == Some(""))
        .count();
    assert_eq!(unspaced, 1);
    assert!(
        full.verse_text(v("PSA 13:6"))
            .unwrap()
            .contains("בִּֽישׁוּעָ֫תֶ֥ךָ אָשִׁ֥ירָה")
    );
}

fn section_at(bytes: &[u8], section: Section) -> (usize, usize) {
    let at = HEADER_BYTES + 8 * section as usize;
    let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
    (word(at), word(at + 4))
}

fn problem(bytes: &[u8]) -> (&'static str, &'static str) {
    match Recipe::open(bytes) {
        Err(OpenError::Section { section, problem }) => (section, problem),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_full_pack_with_a_bad_count_or_cell_is_refused() {
    let mut bytes = NT_FULL.to_vec();
    bytes[AT_FULL_SECTIONS] = 2;
    assert_eq!(problem(&bytes), ("header", "reserved bytes are not zero"));

    let (fields, _) = section_at(NT_FULL, Section::Fields);
    let (cells, _) = section_at(NT_FULL, Section::Cells);
    let after = fields + FIELD_BYTES;
    let word = |at: usize| u32::from_le_bytes(NT_FULL[at..at + 4].try_into().unwrap()) as usize;
    assert_eq!(word(after + STR_BYTES + 8), 1, "after is one byte a token");
    let mut bytes = NT_FULL.to_vec();
    bytes[cells + word(after + STR_BYTES + 12)] = 0xFF;
    assert_eq!(problem(&bytes), ("cells", "a value outside its column"));

    let mut bytes = NT_FULL.to_vec();
    bytes[after + STR_BYTES + 8] = 3;
    assert_eq!(
        problem(&bytes),
        ("fields", "a column out of order or out of range")
    );

    assert!(Recipe::open(&NT_FULL[..NT_FULL.len() - 4]).is_err());
}
