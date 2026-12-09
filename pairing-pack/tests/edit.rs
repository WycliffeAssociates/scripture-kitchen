//! The write side over a small hand-made pack: overlays, reading through
//! them, `compact` and `replace_chapter`.

use pairing_pack::*;

fn words(s: &str) -> Vec<String> {
    s.split(' ').map(str::to_string).collect()
}

const VERSES: [(&str, &str, &str); 5] = [
    (
        "MAT 1:1",
        "Βίβλος γενέσεως Ἰησοῦ",
        "the book of the genealogy of jesus",
    ),
    ("MAT 1:2", "Ἀβραὰμ ἐγέννησεν", "abraham fathered"),
    ("MAT 2:1", "τοῦ δὲ Ἰησοῦ", "now jesus"),
    ("MAT 2:2", "λέγοντες ποῦ", "saying where"),
    ("MRK 1:1", "Ἀρχὴ", "beginning"),
];

fn v(r: &str) -> VerseRef {
    VerseRef::parse(r).unwrap()
}

fn p(src: u16, tgt: u16, q: u8) -> Link {
    Link {
        src: SourceId::word(src + 1),
        tgt: Some(tgt),
        status: Status::Proposed,
        conf: Some(q),
    }
}
fn vet(src: u16, tgt: u16) -> Link {
    Link {
        src: SourceId::word(src + 1),
        tgt: Some(tgt),
        status: Status::Vetted,
        conf: None,
    }
}
fn none(src: u16, status: Status) -> Link {
    Link {
        src: SourceId::word(src + 1),
        tgt: None,
        status,
        conf: None,
    }
}

fn meta() -> Meta {
    Meta {
        words_source: "srctext/0".into(),
        words_target: WORDS_VERSION.into(),
        model: "test-model".into(),
        versification: "eng".into(),
    }
}

fn texts(changed: Option<(&str, &str)>) -> Texts {
    VERSES
        .iter()
        .map(|&(r, s, g)| {
            let g = match changed {
                Some((c, new)) if c == r => new,
                _ => g,
            };
            (v(r), (words(s), words(g)))
        })
        .collect()
}

fn rows(t: &Texts) -> Vec<Row> {
    let links = |r: &str| match r {
        "MAT 1:1" => vec![p(0, 1, 230), p(1, 4, 250), p(2, 6, 255)],
        "MAT 1:2" => vec![p(0, 0, 255), p(1, 1, 100)],
        "MAT 2:1" => vec![p(2, 1, 200)],
        "MAT 2:2" => vec![p(0, 0, 120), p(1, 1, 254)],
        _ => vec![p(0, 0, 240)],
    };
    let mut out: Vec<Row> = t
        .iter()
        .map(|(verse, (s, g))| Row {
            verse: *verse,
            src_hash: verse_hash(s),
            tgt_hash: verse_hash(g),
            links: links(&verse.to_string()),
        })
        .collect();
    out.sort_by_key(|r| r.verse.sort_key());
    out
}

/// An edit over the verse's current words.
fn edit(t: &Texts, r: &str, links: Vec<Link>) -> Row {
    let (s, g) = &t[&v(r)];
    Row {
        verse: v(r),
        src_hash: verse_hash(s),
        tgt_hash: verse_hash(g),
        links,
    }
}

fn overlay(t: &Texts) -> Overlay {
    let mut o = Overlay::new(OverlayMeta {
        base: None,
        corpus: "test".into(),
        source: "SBLGNT".into(),
        target: "TEST".into(),
    });
    // MAT 1:1: word 0 vetted to 0 and 1 (was p 0-1); word 1 cleared.
    o.push(edit(
        t,
        "MAT 1:1",
        vec![vet(0, 0), vet(0, 1), none(1, Status::Cleared)],
    ))
    .unwrap();
    // MAT 2:1: word 0 vetted as linking to nothing; word 2 a provisional link.
    o.push(edit(
        t,
        "MAT 2:1",
        vec![none(0, Status::VettedNone), p(2, 1, 237)],
    ))
    .unwrap();
    // MAT 1:2 edited, then withdrawn.
    o.push(edit(t, "MAT 1:2", vec![vet(1, 0)])).unwrap();
    o.push(edit(t, "MAT 1:2", vec![])).unwrap();
    // MAT 2:2: written twice, the later wins.
    o.push(edit(t, "MAT 2:2", vec![vet(0, 1)])).unwrap();
    o.push(edit(t, "MAT 2:2", vec![vet(0, 0)])).unwrap();
    o
}

#[test]
fn overlay_round_trips_through_bytes() {
    let t = texts(None);
    let mut o = overlay(&t);
    o.meta.base = Some([7; 16]);
    let b = o.to_bytes().unwrap();
    let back = Overlay::parse(&b).unwrap();
    assert_eq!(back, o);
    assert_eq!(back.log().len(), 6, "the log keeps every record");
    let latest: Vec<String> = back.latest().iter().map(|e| e.verse.to_string()).collect();
    assert_eq!(
        latest,
        ["MAT 1:1", "MAT 2:1", "MAT 2:2"],
        "withdrawn MAT 1:2 left out"
    );
    assert_eq!(
        back.get(v("MAT 2:2")).unwrap().links,
        [vet(0, 0)],
        "the last write wins"
    );
    // Appending a record's bytes to a file is the same as pushing it.
    let rec = edit(&t, "MRK 1:1", vec![vet(0, 0)]);
    let mut appended = b.clone();
    appended.extend(Overlay::record_bytes(&rec).unwrap());
    o.push(rec).unwrap();
    assert_eq!(Overlay::parse(&appended).unwrap(), o);
    // A truncated record and a bad edit are refused.
    assert!(Overlay::parse(&appended[..appended.len() - 1]).is_err());
    assert!(
        o.push(edit(
            &t,
            "MAT 1:1",
            vec![none(0, Status::VettedNone), vet(0, 1)]
        ))
        .is_err()
    );
    assert!(
        o.push(edit(&t, "MAT 1:1", vec![vet(0, 1), vet(0, 1)]))
            .is_err()
    );
}

#[test]
fn overlay_round_trips_pairing_align() {
    let t = texts(None);
    let h = |r: &str| {
        let (s, g) = &t[&v(r)];
        (hex(&verse_hash(s)), hex(&verse_hash(g)))
    };
    let (s1, g1) = h("MAT 1:1");
    let (s2, g2) = h("MAT 2:1");
    let c = serde_json_number(237.0 / 255.0);
    let text = format!(
        "{{\"format\":\"pairing-align/1\",\"corpus\":\"test\",\"source\":\"SBLGNT\",\"target\":\"TEST\",\"exported\":\"2026-10-20T00:00:00.000Z\"}}\n\
         {{\"ref\":\"MAT 1:1\",\"src\":\"{s1}\",\"trg\":\"{g1}\",\"links\":[[\"1\",0,\"v\"],[\"1\",1,\"v\"],[\"3\",6,\"p\"]]}}\n\
         {{\"ref\":\"MAT 2:1\",\"src\":\"{s2}\",\"trg\":\"{g2}\",\"links\":[[\"3\",1,\"p\",{c}]],\"none\":[\"1\"]}}\n"
    );
    let o = Overlay::from_pairing_align(&text).unwrap();
    assert_eq!(o.meta.corpus, "test");
    assert_eq!(
        o.get(v("MAT 2:1")).unwrap().links,
        [none(0, Status::VettedNone), p(2, 1, 237)]
    );
    let back = Overlay::parse(&o.to_bytes().unwrap()).unwrap();
    assert_eq!(
        back.to_pairing_align("2026-10-20T00:00:00.000Z"),
        text,
        "export, overlay bytes, export"
    );

    // An editor confidence off the 256 levels comes back as its level; a
    // cleared word has no pairing-align/0 spelling and is left out.
    let raw = text.replace(&c, "0.93");
    let o = Overlay::from_pairing_align(&raw).unwrap();
    assert_eq!(o.get(v("MAT 2:1")).unwrap().links[1].conf, Some(237));
    let mut cleared = o.clone();
    cleared
        .push(edit(&t, "MRK 1:1", vec![none(0, Status::Cleared)]))
        .unwrap();
    assert_eq!(cleared.to_pairing_align("x"), o.to_pairing_align("x"));
    assert!(Overlay::from_pairing_align("{\"format\":\"other\"}\n").is_err());
}

fn serde_json_number(x: f64) -> String {
    // What serde_json prints for an f64: the shortest round-trip form, as JS does.
    format!("{x:?}")
}

#[test]
fn reads_through_an_overlay_and_reports_stale_verses() {
    let t = texts(None);
    let pack = write(&meta(), rows(&t)).unwrap();
    let o = overlay(&t);
    let mut r = Reader::open(MemSource(pack.clone())).unwrap();
    let a = r.read_overlaid("MAT 1", &o).unwrap();
    assert_eq!(a.edited, [v("MAT 1:1")]);
    assert!(a.stale.is_empty());
    // word 0 now 0 and 1 vetted, word 1 cleared (no links), word 2 kept.
    assert_eq!(a.rows[0].links, [vet(0, 0), vet(0, 1), p(2, 6, 255)]);
    assert_eq!(
        a.rows[1].links,
        rows(&t)[1].links,
        "withdrawn edit: the pack's links"
    );
    // A word address filters after the merge: w1 is target 0, only linked by the edit.
    let w = r.read_overlaid("MAT 1:1 w1", &o).unwrap();
    assert_eq!(w.rows[0].links, [vet(0, 0)]);
    let x = r.read_overlaid("MAT 2:1", &o).unwrap();
    assert_eq!(x.rows[0].links, [none(0, Status::VettedNone), p(2, 1, 237)]);

    // MAT 1:1's English changes and the pack is rebuilt over it: the edit,
    // made over the old words, is stale and the new pack's row comes back as is.
    let t2 = texts(Some((
        "MAT 1:1",
        "the record of the genealogy of jesus christ",
    )));
    let pack2 = write(&meta(), rows(&t2)).unwrap();
    let mut r2 = Reader::open(MemSource(pack2.clone())).unwrap();
    let a2 = r2.read_overlaid("MAT 1", &o).unwrap();
    assert_eq!(a2.stale, [v("MAT 1:1")]);
    assert!(a2.edited.is_empty());
    assert_eq!(a2.rows[0], rows(&t2)[0]);
    let c = compact(&pack2, &o).unwrap();
    assert_eq!(c.stale, [v("MAT 1:1")]);
    assert_eq!(c.merged, [v("MAT 2:1"), v("MAT 2:2")]);
}

#[test]
fn compact_equals_a_fresh_write_of_the_merged_links() {
    let t = texts(None);
    let pack = write(&meta(), rows(&t)).unwrap();
    let mut o = overlay(&t);
    let luk = Row {
        verse: v("LUK 1:1"),
        ..edit(&t, "MRK 1:1", vec![vet(0, 0)])
    };
    o.push(luk).unwrap();
    let c = compact(&pack, &o).unwrap();
    assert_eq!(c.merged, [v("MAT 1:1"), v("MAT 2:1"), v("MAT 2:2")]);
    assert_eq!(c.orphans, [v("LUK 1:1")]);

    let merged: Vec<Row> = rows(&t)
        .into_iter()
        .map(|r| match o.get(r.verse) {
            Some(e) => merge(&r, e),
            None => r,
        })
        .collect();
    let fresh = write(&meta(), merged.clone()).unwrap();
    let (a, b) = (
        Index::parse(&c.pack).unwrap(),
        Index::parse(&fresh).unwrap(),
    );
    // The body is byte-identical; the index differs only by the parent id at its end.
    assert_eq!(
        &c.pack[a.head_len as usize..],
        &fresh[b.head_len as usize..]
    );
    assert_eq!(
        &c.pack[64..a.head_len as usize - 16],
        &fresh[64..][..b.head_len as usize - 64]
    );
    assert_eq!(a.meta, b.meta);
    assert_eq!(
        a.lineage,
        Lineage {
            generation: 1,
            parent: Some(pack_id(&pack).unwrap())
        }
    );
    assert_eq!(b.lineage, Lineage::default());
    let ok = validate(&c.pack, Some(&t), &[]);
    assert!(ok.ok(), "{:?}", ok.errors);
    let mut r = Reader::open(MemSource(c.pack.clone())).unwrap();
    assert_eq!(r.read("MAT").unwrap().rows, merged[..4]);

    // Compacting again counts up and points at the first compact.
    let c2 = compact(&c.pack, &Overlay::default()).unwrap();
    let i2 = Index::parse(&c2.pack).unwrap();
    assert_eq!(
        i2.lineage,
        Lineage {
            generation: 2,
            parent: Some(pack_id(&c.pack).unwrap())
        }
    );
    assert_eq!(
        &c2.pack[i2.head_len as usize..],
        &c.pack[a.head_len as usize..]
    );
    // A corrupted pack is refused.
    let mut bad = pack.clone();
    *bad.last_mut().unwrap() ^= 1;
    assert!(compact(&bad, &o).is_err());
}

fn chapter_bytes(pack: &[u8]) -> Vec<(String, Vec<u8>)> {
    let i = Index::parse(pack).unwrap();
    i.books
        .iter()
        .flat_map(|b| {
            b.chapters.iter().map(move |c| {
                (
                    format!("{} {}", b.key, c.number),
                    pack[c.range.start as usize..c.range.end as usize].to_vec(),
                )
            })
        })
        .collect()
}

#[test]
fn replace_chapter_leaves_every_other_chapter_byte_identical() {
    let t = texts(None);
    let pack = write(&meta(), rows(&t)).unwrap();
    let before = chapter_bytes(&pack);

    // Sefer saves MAT 2 whole, every word of both verses vetted.
    let new = vec![
        edit(&t, "MAT 2:2", vec![vet(0, 0), vet(1, 1)]),
        edit(&t, "MAT 2:1", vec![vet(0, 0), vet(1, 1), vet(2, 1)]),
    ];
    let out = replace_chapter(&pack, "MAT 2", new.clone()).unwrap();
    let ok = validate(&out, Some(&t), &[]);
    assert!(ok.ok(), "{:?}", ok.errors);
    let after = chapter_bytes(&out);
    assert_eq!(after.len(), before.len());
    for ((k, a), (k2, b)) in before.iter().zip(&after) {
        assert_eq!(k, k2);
        if k != "MAT 2" {
            assert_eq!(a, b, "{k} moved but must not change");
        }
    }
    let mut r = Reader::open(MemSource(out.clone())).unwrap();
    assert_eq!(
        r.read("MAT 2:1").unwrap().rows[0].links,
        [vet(0, 0), vet(1, 1), vet(2, 1)]
    );
    let i = Index::parse(&out).unwrap();
    assert_eq!(
        i.lineage,
        Lineage {
            generation: 1,
            parent: Some(pack_id(&pack).unwrap())
        }
    );
    assert_ne!(
        i.books[0].chapters[1].range,
        Index::parse(&pack).unwrap().books[0].chapters[1].range
    );

    // The same through compact (the edits name every linked word, so nothing
    // of the pack's rows survives): one shared writer.
    let mut o = Overlay::default();
    for e in new {
        o.push(e).unwrap();
    }
    let c = compact(&pack, &o).unwrap();
    assert_eq!(
        &c.pack[64..],
        &out[64..],
        "compact and replace_chapter build the same pack"
    );

    // A new chapter goes in BCV order; no rows removes one; rows must be in the chapter.
    let ins = replace_chapter(
        &out,
        "MAT 3",
        vec![Row {
            verse: v("MAT 3:1"),
            ..edit(&t, "MAT 2:1", vec![])
        }],
    )
    .unwrap();
    let keys: Vec<String> = chapter_bytes(&ins).into_iter().map(|(k, _)| k).collect();
    assert_eq!(keys, ["MAT 1", "MAT 2", "MAT 3", "MRK 1"]);
    assert!(validate(&ins, None, &[]).ok());
    let del = replace_chapter(&ins, "MRK 1", vec![]).unwrap();
    assert_eq!(chapter_bytes(&del).len(), 3);
    assert!(validate(&del, None, &[]).ok());
    assert_eq!(Index::parse(&del).unwrap().lineage.generation, 3);
    assert!(replace_chapter(&pack, "MAT 1", vec![edit(&t, "MAT 2:1", vec![])]).is_err());
    assert!(replace_chapter(&pack, "MAT 1:1", vec![]).is_err());
}

#[test]
fn packs_refuse_cleared_entries() {
    let t = texts(None);
    let mut rs = rows(&t);
    rs[0].links.push(none(0, Status::Cleared));
    assert!(write(&meta(), rs.clone()).is_err());
    let pack = write(&meta(), rows(&t)).unwrap();
    assert!(replace_chapter(&pack, "MAT 1", rs[..2].to_vec()).is_err());
}
