//! A small hand-made pack through every reader and the validator.

use pairing_pack::*;

fn words(s: &str) -> Vec<String> {
    s.split(' ').map(str::to_string).collect()
}

fn texts() -> Texts {
    let mut t = Texts::default();
    for (r, src, tgt) in [
        ("MAT 1:1", "Βίβλος γενέσεως", "the book of genealogy"),
        ("MAT 1:2", "Ἀβραὰμ ἐγέννησεν", "abraham fathered"),
        ("MAT 2:1", "τοῦ δὲ Ἰησοῦ", "now jesus"),
        ("MRK 1:1", "Ἀρχὴ", "beginning"),
    ] {
        t.insert(VerseRef::parse(r).unwrap(), (words(src), words(tgt)));
    }
    t
}

fn link(src: u16, tgt: u16, conf: f32) -> Link {
    Link {
        src: SourceId::word(src + 1),
        tgt: Some(tgt),
        status: Status::Proposed,
        conf: Some(quantise(conf)),
    }
}

fn pack() -> Vec<u8> {
    let t = texts();
    let links = |r: &str| match r {
        "MAT 1:1" => vec![link(0, 0, 0.9), link(0, 1, 0.99), link(1, 3, 0.7)],
        "MAT 1:2" => vec![
            link(0, 0, 1.0),
            Link {
                src: SourceId::word(2),
                tgt: Some(1),
                status: Status::Vetted,
                conf: None,
            },
        ],
        "MAT 2:1" => vec![
            Link {
                src: SourceId::word(1),
                tgt: None,
                status: Status::VettedNone,
                conf: None,
            },
            link(2, 1, 0.6),
        ],
        _ => vec![link(0, 0, 0.95)],
    };
    // Deliberately out of BCV order: the writer sorts.
    let rows = t
        .iter()
        .map(|(v, (s, g))| Row {
            verse: *v,
            src_hash: verse_hash(s),
            tgt_hash: verse_hash(g),
            links: links(&v.to_string()),
        })
        .collect();
    let meta = Meta {
        words_source: "srctext/0".into(),
        words_target: WORDS_VERSION.into(),
        model: "test".into(),
        versification: "eng".into(),
    };
    write(&meta, rows).unwrap()
}

#[test]
fn every_source_answers_the_same() {
    let p = pack();
    let path = std::env::temp_dir().join(format!("pairing-pack-test-{}.word-alignment", std::process::id()));
    std::fs::write(&path, &p).unwrap();
    let mut mem = Reader::open(MemSource(p.clone())).unwrap();
    let mut file = Reader::open(FileSource(std::fs::File::open(&path).unwrap())).unwrap();
    let q = p.clone();
    let mut fetched = 0usize;
    let mut func = Reader::open(FnSource(|o: u64, n: usize| {
        fetched += n;
        Ok(q[o as usize..o as usize + n].to_vec())
    }))
    .unwrap();
    for a in ["MAT", "MAT 1", "MAT 1:2", "MAT 1:1 w4", "MRK 1:1"] {
        let m = mem.read(a).unwrap();
        assert_eq!(m, file.read(a).unwrap(), "{a}");
        assert_eq!(m, func.read(a).unwrap(), "{a}");
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn reads_by_address() {
    let mut r = Reader::open(MemSource(pack())).unwrap();
    assert_eq!(r.index.meta.model, "test");
    let book = r.read("MAT").unwrap();
    assert_eq!(book.rows.len(), 3);
    let ch = r.read("MAT 1").unwrap();
    assert_eq!(
        ch.rows.iter().map(|r| r.verse.verse).collect::<Vec<_>>(),
        [1, 2]
    );
    assert!(ch.bytes_read < book.bytes_read);
    let v = r.read("MAT 1:1").unwrap();
    assert_eq!(v.rows.len(), 1);
    assert_eq!(v.rows[0].links.len(), 3);
    assert_eq!(v.bytes_read, ch.bytes_read, "a verse costs its chapter");
    // w4 = target word 4 = index 3, "genealogy", linked from source 1.
    let w = r.read("MAT 1:1 w4").unwrap();
    assert_eq!(w.rows[0].links, [link(1, 3, 0.7)]);
    let x = r.read("MAT 2:1").unwrap();
    assert_eq!(x.rows[0].links[0].status, Status::VettedNone);
    for bad in ["LUK 1", "MAT 3", "MAT 1:9", "MAT 1:1 w"] {
        assert!(r.read(bad).is_err(), "{bad}");
    }
}

#[test]
fn validates_good_and_catches_bad() {
    let p = pack();
    let t = texts();
    let ok = validate(&p, Some(&t), &[]);
    assert!(ok.ok(), "{:?}", ok.errors);
    assert_eq!((ok.verses, ok.links), (4, 8));

    let mut flipped = p.clone();
    *flipped.last_mut().unwrap() ^= 1;
    assert!(
        validate(&flipped, None, &[])
            .errors
            .iter()
            .any(|e| e.contains("body checksum"))
    );

    let mut magic = p.clone();
    magic[0] = b'X';
    assert!(!validate(&magic, None, &[]).ok());

    let mut index = p.clone();
    index[70] ^= 1;
    assert!(
        validate(&index, None, &[])
            .errors
            .iter()
            .any(|e| e.contains("index checksum"))
    );

    assert!(!validate(&p[..p.len() - 1], None, &[]).ok());

    let mut short = t.clone();
    short
        .get_mut(&VerseRef::parse("MAT 1:1").unwrap())
        .unwrap()
        .1
        .pop();
    let r = validate(&p, Some(&short), &[]);
    assert!(r.errors.iter().any(|e| e.contains("target hash")));
    assert!(r.errors.iter().any(|e| e.contains("outside")));
}

/// Sources are checked against recipe's fixture packs: a MACULA word or
/// morpheme the verse has passes, one it lacks is named.
#[test]
fn sources_are_checked_against_the_recipe_packs() {
    let nt = recipe::Recipe::open(include_bytes!("../../recipe/fixtures/nt.recipe")).unwrap();
    let ot = recipe::Recipe::open(include_bytes!("../../recipe/fixtures/ot.recipe")).unwrap();
    let row = |r: &str, srcs: &[SourceId]| Row {
        verse: VerseRef::parse(r).unwrap(),
        src_hash: [0; 8],
        tgt_hash: [0; 8],
        links: srcs
            .iter()
            .map(|&src| Link {
                src,
                tgt: Some(0),
                status: Status::Proposed,
                conf: None,
            })
            .collect(),
    };
    let meta = Meta {
        words_source: SOURCE_SCHEME.into(),
        words_target: WORDS_VERSION.into(),
        model: "test".into(),
        versification: "org".into(),
    };
    let good = write(
        &meta,
        vec![
            row(
                "GEN 5:28",
                &[SourceId::morpheme(1, 1), SourceId::morpheme(4, 2)],
            ),
            row("MAT 1:1", &[SourceId::word(1), SourceId::word(4)]),
        ],
    )
    .unwrap();
    let r = validate(&good, None, &[nt, ot]);
    assert!(r.ok(), "{:?}", r.errors);
    let bad = write(
        &meta,
        vec![
            row("GEN 5:28", &[SourceId::morpheme(2, 2)]),
            row("MAT 1:1", &[SourceId::word(999)]),
        ],
    )
    .unwrap();
    let r = validate(&bad, None, &[nt, ot]);
    assert_eq!(
        r.errors,
        [
            "GEN 5:28: source word 2.2 is not in the verse",
            "MAT 1:1: source word 999 is not in the verse"
        ]
    );
}
