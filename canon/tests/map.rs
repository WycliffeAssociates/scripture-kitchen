//! `fixtures/map.json`: where a verse of one scheme is under another. The
//! expected answers were written by an independent prototype of the same
//! rules (no TypeScript runs these yet: `map` reaches TypeScript through
//! galley's wasm, plan step 7).

use canon::{BookKey, Mapped, Verse, map, scheme};
use serde_json::Value;

fn verse(text: &str) -> Verse {
    let (book, rest) = text.split_once(' ').expect("BBB c:v");
    let (chapter, number) = rest.split_once(':').expect("c:v");
    let (number, part) = match number.strip_suffix(|c: char| c.is_ascii_lowercase()) {
        Some(digits) => (digits, number.chars().last()),
        None => (number, None),
    };
    let bytes: [u8; 3] = book.as_bytes().try_into().expect("a three-byte code");
    Verse {
        part,
        ..Verse::new(
            BookKey::new(bytes),
            chapter.parse().unwrap(),
            number.parse().unwrap(),
        )
    }
}

fn expected(value: &Value) -> Mapped {
    match value {
        Value::String(s) if s == "same" => Mapped::Same,
        Value::String(s) if s == "absent" => Mapped::Absent,
        Value::Object(o) => {
            let (kind, target) = o.iter().next().expect("one key");
            match kind.as_str() {
                "moved" => Mapped::Moved(verse(target.as_str().unwrap())),
                "merged" => Mapped::Merged(verse(target.as_str().unwrap())),
                "split" => Mapped::Split(
                    target
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|t| verse(t.as_str().unwrap()))
                        .collect(),
                ),
                other => panic!("unknown kind {other}"),
            }
        }
        other => panic!("unknown mapped {other}"),
    }
}

#[test]
fn map_cases() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/map.json");
    let all: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("fixtures exist")).unwrap();
    for row in all["map"].as_array().unwrap() {
        let from = scheme(row["from"].as_str().unwrap()).unwrap();
        let to = scheme(row["to"].as_str().unwrap()).unwrap();
        let text = row["verse"].as_str().unwrap();
        assert_eq!(
            map(from, to, verse(text)),
            expected(&row["mapped"]),
            "map({}, {}, {text})",
            from.name(),
            to.name()
        );
    }
}

#[test]
fn to_org_and_from_org_are_map_through_org() {
    let eng = scheme("eng").unwrap();
    let org = scheme("org").unwrap();
    let v = verse("GEN 31:55");
    assert_eq!(eng.to_org(v), map(eng, org, v));
    assert_eq!(eng.from_org(verse("GEN 32:1")), Mapped::Moved(v));
}

#[test]
fn moves_are_sparse_and_name_real_rows() {
    let eng = scheme("eng").unwrap();
    let moves: Vec<_> = eng.moves().collect();
    assert!(moves.contains(&(verse("GEN 31:55"), verse("GEN 32:1"))));
    assert!(moves.contains(&(verse("PSA 3:0"), verse("PSA 3:1"))));
    assert!(
        !moves
            .iter()
            .any(|(from, _)| from.book == BookKey::new(*b"MAT"))
    );
    assert_eq!(scheme("org").unwrap().moves().count(), 0);
}

/// The Septuagint's chapters that tell the Hebrew's in another order: each
/// verse of them goes where the same text is.
#[test]
fn lxx_reorderings_reach_the_hebrew_verse() {
    let lxx = scheme("lxx").unwrap();
    let org = scheme("org").unwrap();
    for (here, there) in [
        ("1KI 20:5", "1KI 21:5"),   // Jezebel asks Ahab why he won't eat
        ("1KI 21:5", "1KI 20:5"),   // Ben-Hadad's messengers return
        ("1KI 7:1", "1KI 7:13"),    // Solomon sends for Hiram
        ("1KI 7:39", "1KI 7:2"),    // the House of the Forest of Lebanon
        ("NUM 1:24", "NUM 1:26"),   // Judah
        ("NUM 1:36", "NUM 1:24"),   // Gad
        ("NUM 26:24", "NUM 26:15"), // Gad
        ("NUM 26:28", "NUM 26:44"), // Asher
        ("EXO 36:24", "EXO 39:17"), // the cords go on the breastpiece's rings
        ("EXO 36:30", "EXO 39:23"), // the robe's collar
        ("EXO 36:38", "EXO 39:31"), // the plate's blue cord
        ("EXO 37:3", "EXO 36:35"),  // the veil
        ("EXO 37:7", "EXO 38:9"),   // the court
        ("EXO 38:25", "EXO 37:29"), // the anointing oil
        ("EXO 39:5", "EXO 38:28"),  // the silver hooks
        ("EXO 39:12", "EXO 39:1"),  // garments of the blue and purple left over
        ("EXO 39:16", "EXO 39:37"), // the lampstand is brought
        ("EXO 39:23", "EXO 39:43"), // Moses blesses them
        ("EZK 7:3", "EZK 7:6"),     // the end has come
        ("EZK 7:7", "EZK 7:3"),     // now the end is upon you
    ] {
        assert_eq!(
            map(lxx, org, verse(here)),
            Mapped::Moved(verse(there)),
            "{here}"
        );
        assert_eq!(
            map(org, lxx, verse(there)),
            Mapped::Moved(verse(here)),
            "{there}"
        );
    }
    // The LXX tells the finishing of Solomon's house twice; MT 7:1 is both.
    assert_eq!(
        map(org, lxx, verse("1KI 7:1")),
        Mapped::Split(vec![verse("1KI 7:38"), verse("1KI 7:50")])
    );
    assert_eq!(
        map(lxx, org, verse("NUM 26:1")),
        Mapped::Split(vec![verse("NUM 25:19"), verse("NUM 26:1")])
    );
}

/// In the passages the LXX only reorders, every `org` verse has one LXX
/// verse. 1KI 7 lacks two in Greek: MT 7:22 and 7:31.
#[test]
fn lxx_reorderings_cover_the_chapters() {
    let lxx = scheme("lxx").unwrap();
    let org = scheme("org").unwrap();
    for (book, chapters, missing) in [
        (*b"1KI", &[7u16, 20, 21][..], &["1KI 7:22", "1KI 7:31"][..]),
        (*b"NUM", &[1, 26], &[]),
        (*b"EZK", &[7], &[]),
    ] {
        let units = canon::pairs(org, lxx, BookKey::new(book));
        let alone: Vec<String> = units
            .iter()
            .filter(|unit| unit.there.is_empty())
            .flat_map(|unit| &unit.here)
            .filter(|v| chapters.contains(&v.chapter))
            .map(Verse::to_string)
            .collect();
        assert_eq!(alone, missing);
    }
}

/// The `lxx` rows over Exodus 36-39 send no two verses to one Hebrew verse,
/// and none past its chapter's end.
#[test]
fn lxx_exodus_rows_are_one_to_one() {
    let org = scheme("org").unwrap();
    let mut seen = std::collections::BTreeSet::new();
    for (from, to) in scheme("lxx").unwrap().moves() {
        if from.book == BookKey::new(*b"EXO") && (36..=39).contains(&from.chapter) {
            assert!(org.has_verse(to), "{from} goes to {to}");
            assert!(seen.insert(to.to_string()), "{from} shares {to}");
        }
    }
}

#[test]
fn a_verse_shows_with_its_part() {
    assert_eq!(verse("ESG 4:17c").to_string(), "ESG 4:17c");
    assert_eq!(verse("GEN 1:1").to_string(), "GEN 1:1");
}
