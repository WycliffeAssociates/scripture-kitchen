//! A whole module, built in a temp directory: `.conf`, blocks, index, headings, two texts.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use miniz_oxide::deflate::compress_to_vec_zlib;
use sword::{Error, Module, Side};

const GEN: canon::BookKey = canon::BookKey::new(*b"GEN");
const DAG: canon::BookKey = canon::BookKey::new(*b"DAG");
const CONF: &str = "[Tiny]\nDataPath=./modules/texts/ztext/tiny/\nModDrv=zText\nSourceType=OSIS\nEncoding=UTF-8\nCompressType=ZIP\nVersification=LXX\n";

struct Root(PathBuf);

impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Installs `slots` as the Old Testament of a module, `per_block` to a block.
fn install(conf: &str, slots: &[String], per_block: usize) -> Root {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let at = NEXT.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("sword-{}-{at}", std::process::id()));
    let data = root.join("modules/texts/ztext/tiny");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(root.join("mods.d")).unwrap();
    std::fs::write(root.join("mods.d/tiny.conf"), conf).unwrap();
    let (mut bzs, mut bzv, mut bzz) = (Vec::new(), Vec::new(), Vec::new());
    for (block, slots) in slots.chunks(per_block).enumerate() {
        let mut text = Vec::new();
        for slot in slots {
            bzv.extend((block as u32).to_le_bytes());
            bzv.extend((text.len() as u32).to_le_bytes());
            bzv.extend((slot.len() as u16).to_le_bytes());
            text.extend(slot.as_bytes());
        }
        let packed = compress_to_vec_zlib(&text, 6);
        for n in [bzz.len(), packed.len(), text.len()] {
            bzs.extend((n as u32).to_le_bytes());
        }
        bzz.extend(packed);
    }
    for (ext, bytes) in [("bzs", bzs), ("bzv", bzv), ("bzz", bzz)] {
        std::fs::write(data.join(format!("ot.{ext}")), bytes).unwrap();
    }
    Root(root)
}

fn open(root: &Root) -> Module {
    Module::open(Path::new(&root.0), "tiny").unwrap()
}

fn strings(slots: &[&str]) -> Vec<String> {
    slots.iter().map(|s| (*s).to_owned()).collect()
}

const HEAD: [&str; 4] = [
    "",
    r#"<milestone type="x-importer"/>"#,
    r#"<div osisID="Gen" sID="g" type="book"/> <title type="main">GENESIS</title>"#,
    r#"<chapter osisID="Gen.1" sID="c1"/><title type="chapter">CHAPTER 1.</title>"#,
];

#[test]
fn a_module_reads_as_usfm_numbered_by_its_headings() {
    let mut slots = strings(&HEAD);
    slots.extend(strings(&[
        r#"<w lemma="strong:G0746 lemma.TR:αρχη" morph="packard:N1-DSF" xlit="betacode:X">ἀρχῇ</w>, <transChange type="added">is</transChange><note>Or, <w>x</w></note>"#,
        r#"<w lemma="strong:H0853 strong:H01254">one</w> &amp; <milestone type="x-p" marker="(2.a)"/> <w>two</w>"#,
        r#"<chapter osisID="Gen.1" eID="c1"/>"#,
        "",
        r#"<chapter osisID="Gen.2" sID="c2"/>"#,
        r#"<title type="psalm" canonical="true">A song</title><w>three</w><chapter osisID="Gen.2" eID="c2"/>"#,
        r#"<div osisID="Dan" sID="d" type="book"/>"#,
        r#"<chapter osisID="Dan.1" sID="c3"/>"#,
        r#"<w>both</w>"#,
        r#"<seg type="x-variant" subType="x-1"><w>old</w></seg> <seg type="x-variant" subType="x-2"><w>new</w></seg>"#,
        r#"<seg type="x-variant" subType="x-2"><w>only</w></seg>"#,
    ]));
    let root = install(CONF, &slots, 4);
    let ot = open(&root).testament(Side::Ot).unwrap();
    let books = ot.books("Tiny", |code, text| {
        (code == DAG).then(|| format!("text {text}"))
    });
    let usfm: Vec<&str> = books.iter().map(|b| b.usfm.as_str()).collect();
    assert_eq!(
        usfm,
        [
            r#"\id GEN Tiny
\usfm 3.1
\h Genesis
\toc1 Genesis
\toc2 Genesis
\toc3 GEN
\mt1 Genesis
\c 1
\p
\v 1 \w ἀρχῇ|lemma="αρχη" strong="G746" x-morph="N1-DSF"\w*, \add is\add*\f + \ft Or, \+w x\+w*\f*
\v 2 \w one|strong="H853,H1254"\w* &
\v 2a \w two\w*
\c 2
\d A song
\p
\v 1 \w three\w*
"#,
            r#"\id DAG Tiny (text 1)
\usfm 3.1
\h Daniel (Greek)
\toc1 Daniel (Greek) (text 1)
\toc2 Daniel (Greek)
\toc3 DAG
\mt1 Daniel (Greek) (text 1)
\c 1
\p
\v 1 \w both\w*
\v 2 \w old\w*
"#,
            r#"\id DAG Tiny (text 2)
\usfm 3.1
\h Daniel (Greek)
\toc1 Daniel (Greek) (text 2)
\toc2 Daniel (Greek)
\toc3 DAG
\mt1 Daniel (Greek) (text 2)
\c 1
\p
\v 1 \w both\w*
\v 2 \w new\w*
\v 3 \w only\w*
"#,
        ]
    );
    assert_eq!(
        ot.verse(GEN, 1, 2).as_deref(),
        Some("\\v 2 \\w one|strong=\"H853,H1254\"\\w* &\n\\v 2a \\w two\\w*")
    );
    assert_eq!(ot.verse(GEN, 1, 3), None);
}

#[test]
fn a_slot_past_64k_is_read_whole() {
    let long = format!("{}<w>end</w>", "<seg/>".repeat(12_000));
    assert!(long.len() > 1 << 16);
    for follows in [&["<w>next</w>"][..], &[]] {
        let mut slots = strings(&HEAD);
        slots.push(long.clone());
        slots.extend(strings(follows));
        let root = install(CONF, &slots, 100);
        let ot = open(&root).testament(Side::Ot).unwrap();
        assert_eq!(ot.verse(GEN, 1, 1).as_deref(), Some("\\v 1 \\w end\\w*"));
    }
}

#[test]
fn a_module_without_headings_is_numbered_by_a_scheme_of_its_size() {
    let rut = canon::BookKey::new(*b"RUT");
    let eng = canon::scheme("eng").unwrap();
    let mut slots = vec![String::new(); 2 + 1 + 4 + 85];
    slots[4] = "<w>first</w>".to_owned();
    *slots.last_mut().unwrap() = "<w>last</w>".to_owned();
    let root = install(CONF, &slots, 100);
    let module = open(&root);
    assert!(matches!(module.testament(Side::Ot), Err(Error::NoHeadings)));
    let ot = module.testament_by(Side::Ot, eng, &[rut]).unwrap();
    assert_eq!(ot.verse(rut, 1, 1).as_deref(), Some("\\v 1 \\w first\\w*"));
    assert_eq!(ot.verse(rut, 4, 22).as_deref(), Some("\\v 22 \\w last\\w*"));
    assert!(matches!(
        module.testament_by(Side::Ot, eng, &[GEN]),
        Err(Error::SlotCount { .. })
    ));
}

#[test]
fn what_cannot_be_placed_is_refused() {
    let head = strings(&HEAD);
    let cases: [(&[&str], &str); 3] = [
        (
            &[r#"<chapter osisID="Gen.1" eID="c1"/>"#, "stray"],
            "slot 5 follows no chapter heading",
        ),
        (
            &["one", r#"<chapter osisID="Gen.3" sID="c3"/>"#],
            "slot 5 follows no chapter heading",
        ),
        (
            &[r#"<div osisID="Nope" type="book" sID="n"/>"#],
            "unknown OSIS book \"Nope\"",
        ),
    ];
    for (more, want) in cases {
        let mut slots = head.clone();
        slots.extend(strings(more));
        let root = install(CONF, &slots, 100);
        let error = open(&root).testament(Side::Ot).unwrap_err();
        assert_eq!(error.to_string(), want);
    }
}

#[test]
fn other_module_kinds_are_refused_by_key() {
    let slots = strings(&HEAD);
    for (from, to, want) in [
        ("ModDrv=zText", "ModDrv=RawText", "ModDrv=RawText"),
        ("SourceType=OSIS", "SourceType=GBF", "SourceType=GBF"),
        ("Encoding=UTF-8\n", "", "Encoding=Latin-1"),
        ("CompressType=ZIP", "CompressType=LZSS", "CompressType=LZSS"),
        (
            "ModDrv=zText\n",
            "ModDrv=zText\nCipherKey=\n",
            "CipherKey=(locked)",
        ),
    ] {
        let root = install(&CONF.replace(from, to), &slots, 100);
        let error = open(&root).testament(Side::Ot).unwrap_err();
        assert_eq!(error.to_string(), format!("{want} is not supported"));
    }
    let root = install(&CONF.replace("./modules", "../modules"), &slots, 100);
    let error = Module::open(&root.0, "Tiny").unwrap_err();
    assert!(error.to_string().starts_with("DataPath="), "{error}");
    assert!(matches!(
        Module::open(&root.0, "Other"),
        Err(Error::NoModule(_))
    ));
}

#[test]
fn damaged_files_are_errors() {
    let mut slots = strings(&HEAD);
    slots.push("<w>word</w>".to_owned());
    for ext in ["bzs", "bzv", "bzz"] {
        let root = install(CONF, &slots, 100);
        let path = root.0.join(format!("modules/texts/ztext/tiny/ot.{ext}"));
        let bytes = std::fs::read(&path).unwrap();
        std::fs::write(&path, &bytes[..bytes.len() - 1]).unwrap();
        let error = open(&root).testament(Side::Ot).unwrap_err();
        assert!(matches!(error, Error::Corrupt(_)), "{ext}: {error}");
    }
}

/// What Genesis 1 becomes after its `\\c 1` line, the book linted clean.
#[track_caller]
fn chapter_one(verses: &[&str]) -> String {
    let mut slots = strings(&HEAD);
    slots.extend(strings(verses));
    let root = install(CONF, &slots, 100);
    let books = open(&root)
        .testament(Side::Ot)
        .unwrap()
        .books("Tiny", |_, _| None);
    let usfm = &books[0].usfm;
    let tokens = usfm_onion::lex(usfm);
    let cst = usfm_onion::cst::build(&tokens);
    let report = usfm_onion::lint::lint(usfm.as_bytes(), &tokens, &cst);
    assert_eq!(report.observations, vec![], "{usfm}");
    usfm.split_once("\\c 1\n").unwrap().1.to_owned()
}

#[track_caller]
fn becomes(osis: &str, usfm: &str) {
    assert_eq!(
        chapter_one(&[osis]),
        format!("\\p\n\\v 1 {usfm}\n"),
        "{osis}"
    );
}

#[test]
fn added_words_are_add() {
    becomes(
        r#"<w>it</w> <transChange type="added">was <w lemma="strong:H1">so</w></transChange>."#,
        r#"\w it\w* \add was \+w so|strong="H1"\+w*\add*."#,
    );
    becomes(
        r#"a <transChange type="tenseChange">b</transChange>"#,
        "a b",
    );
}

#[test]
fn the_divine_name_is_nd_inside_its_word_or_out() {
    becomes(
        r#"<w lemma="strong:H03068">the <divineName>Lord</divineName></w> <divineName>God</divineName>"#,
        r#"\w the \+nd Lord\+nd*|strong="H3068"\w* \nd God\nd*"#,
    );
}

#[test]
fn words_of_jesus_are_wj() {
    becomes(
        r#"He said, <q marker="" who="Jesus"><w>Suffer</w> <transChange type="added">it</transChange></q>."#,
        r"He said, \wj \+w Suffer\+w* \+add it\+add*\wj*.",
    );
    becomes(r#"<q who="Peter">Lo</q>, a"#, "Lo, a");
}

#[test]
fn a_quotation_in_milestones_goes_on_into_the_next_verse() {
    assert_eq!(
        chapter_one(&[
            r#"He said, <q sID="q1" who="Jesus" marker="“"/>Go"#,
            r#"and come"#,
            r#"back<q eID="q1" marker="”"/> now."#,
        ]),
        "\\p\n\\v 1 He said, \\wj “Go\\wj*\n\\v 2 \\wj and come\\wj*\n\\v 3 \\wj back”\\wj* now.\n"
    );
}

#[test]
fn a_note_is_a_footnote_in_parts() {
    becomes(
        r#"dark.<note type="study"><catchWord>the light…</catchWord>: Heb. <rdg type="x-literal">by (or, <rdg type="alternate">for</rdg>) the <divineName>Lord</divineName></rdg>, etc.</note> <w>And</w>"#,
        r"dark.\f + \fq the light…\ft : Heb. \fqa by (or, for) the \+nd Lord\+nd*\ft , etc.\f* \w And\w*",
    );
    becomes(
        r#"<q who="Jesus">a<note n="b"><reference type="annotateRef">1:1</reference> Or, <w>x</w></note> c</q>"#,
        r"\wj a\f b \fr 1:1 \ft Or, \+w x\+w*\f* c\wj*",
    );
}

#[test]
fn a_cross_reference_note_is_x() {
    becomes(
        r#"a<note type="crossReference" n="too long"><reference type="annotateRef">1:1</reference> <reference osisRef="John.1.1">Jn 1:1</reference>; Heb 11:3</note>"#,
        r"a\x + \xo 1:1 \xt Jn 1:1; Heb 11:3\x*",
    );
}

#[test]
fn a_pilcrow_starts_a_paragraph() {
    assert_eq!(
        chapter_one(&[
            r#"<milestone marker="¶" type="x-p"/><w>a</w>"#,
            "b",
            r#"<q who="Jesus"><milestone type="x-p"/>c <milestone type="x-p"/>d</q>"#,
            r#"e<milestone type="x-p"/>"#,
            "f",
        ]),
        "\\p\n\\v 1 \\w a\\w*\n\\v 2 b\n\\p\n\\v 3 \\wj c\\wj*\n\\p \\wj d\\wj*\n\\v 4 e\n\\p\n\\v 5 f\n"
    );
}

#[test]
fn titles_and_colophons_keep_their_markup() {
    let inside = r#"<w>A</w> <transChange type="added">Psalm</transChange><note>or, <divineName>x</divineName></note>"#;
    let written = r"\w A\w* \add Psalm\add*\f + \ft or, \+nd x\+nd*\f*";
    assert_eq!(
        chapter_one(&[&format!(
            r#"<title type="psalm" canonical="true">{inside}</title><title type="acrostic" canonical="true">{inside}</title><q who="Jesus">v</q><div type="colophon">{inside}</div>"#
        )]),
        format!("\\d {written}\n\\qa {written}\n\\p\n\\v 1 \\wj v\\wj*\n\\cls {written}\n")
    );
    becomes(r#"<title type="section">A heading</title>a"#, "a");
}

#[test]
fn what_usfm_has_no_marker_for_is_plain_text() {
    becomes(
        r#"<inscription><w>HOLINESS</w></inscription> <foreign xml:lang="hbo">א</foreign> a|b <w lemma="strong:G1"/>c"#,
        r"\w HOLINESS\w* א a\|b c",
    );
}
