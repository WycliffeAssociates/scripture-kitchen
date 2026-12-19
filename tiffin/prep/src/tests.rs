use mise::books::BookKey;
use reference::cite::Finder;

use tiffin::notes;

use super::*;

fn genesis() -> BookKey {
    canon::parse_book("GEN").unwrap()
}

fn tyndale(items: &str) -> Prepared {
    let xml = format!(
        "<items release=\"1.25\">\n<item name=\"x\" typename=\"StudyNote\" product=\"TyndaleOpenStudyNotes\"></item>\n{items}</items>"
    );
    prepare(&Container::new(vec![(
        "StudyNotes.xml".into(),
        xml.into_bytes(),
    )]))
    .unwrap()
}

#[test]
fn a_chunk_runs_to_the_next_file_and_the_last_to_the_chapters_end() {
    let verses = [1, 2, 3, 27, 28, 30, 31];
    let ends = markdown::ends(genesis(), 1, &verses);
    assert_eq!(ends[4], (28, Some(29)));
    assert_eq!(ends[6], (31, Some(31)));
    assert_eq!(ends[0], (1, Some(1)));
}

#[test]
fn the_header_row_picks_the_tsv() {
    use tsv::Variant;
    assert_eq!(
        tsv::variant("Reference\tID\tTags\tSupportReference\tQuote\tOccurrence\tNote"),
        Some(Variant::Notes7)
    );
    assert_eq!(
        tsv::variant("Reference\tID\tTags\tQuote\tOccurrence\tQuestion\tResponse\r"),
        Some(Variant::Questions7)
    );
    assert_eq!(
        tsv::variant(
            "Book\tChapter\tVerse\tID\tSupportReference\tOrigQuote\tOccurrence\tGLQuote\tOccurrenceNote"
        ),
        Some(Variant::Notes9)
    );
    let mut sink = Sink::default();
    let error = tsv::read(genesis(), "t", "x.tsv", "Ref\tNote\n1:1\tx\n", &mut sink).unwrap_err();
    assert!(matches!(error, Error::Header { .. }));
}

#[test]
fn a_tyndale_note_across_chapters_ends_with_chapter_and_verse() {
    let read = tyndale(
        "<item name=\"Gen.1.1-2.3\" typename=\"StudyNote\" product=\"TyndaleOpenStudyNotes\"><body><p class=\"sn-text\">a</p></body></item>\n",
    );
    let usfm = &read.notes.books[0].usfm;
    assert!(
        usfm.contains("\\p \\v 1\n\\zitem-s |x-to=\"2:3\"\\*\n\\p a\n"),
        "{usfm}"
    );
    assert_eq!(notes::items(usfm)[0].to, Some((2, 3)));
}

#[test]
fn an_unknown_tyndale_class_is_a_finding_and_keeps_its_text() {
    let read = tyndale(
        "<item name=\"Gen.1.1\" typename=\"StudyNote\" product=\"TyndaleOpenStudyNotes\"><body><p class=\"sn-new\">a <span class=\"odd\">b</span></p></body></item>\n",
    );
    let kinds: Vec<(&str, &str)> = read
        .findings
        .iter()
        .map(|f| (f.kind, f.detail.as_str()))
        .collect();
    assert_eq!(
        kinds,
        [
            ("bad-item-name", "x"),
            ("unknown-class", "p.sn-new"),
            ("unknown-class", "span.odd")
        ]
    );
    assert!(read.notes.books[0].usfm.contains("\\p a b\n"));
}

#[test]
fn relative_links_resolve_against_the_notes_own_path() {
    use md::resolve;
    assert_eq!(
        resolve("gen/01/28.md", "../01/22.md").as_deref(),
        Some("GEN 1:22")
    );
    assert_eq!(
        resolve("gen/01/01.md", "../../psa/033/006.md").as_deref(),
        Some("PSA 33:6")
    );
    assert_eq!(
        resolve("gen/01/intro.md", "../02/intro.md").as_deref(),
        Some("GEN 2")
    );
    assert_eq!(
        resolve("gen/01/intro.md", "../front/intro.md").as_deref(),
        Some("GEN 0")
    );
    assert_eq!(
        resolve("gen/01/intro.md", "./01.md").as_deref(),
        Some("GEN 1:1")
    );
    assert_eq!(resolve("gen/01/01.md", "../../../ta/man/x.md"), None);
}

#[test]
fn text_that_reads_as_markup_is_escaped_and_comes_back() {
    let mut out = String::new();
    out::text(&mut out, r"a\b ~ x|y http://z");
    assert_eq!(out, r"a\\b \~ x\|y http:\//z");
    let body = format!("\\p {out}\n");
    assert_eq!(notes::text(&body), r"a\b ~ x|y http://z");
    assert_eq!(notes::markdown(&body), r"a\b ~ x|y http://z");
    let html = notes::html(&body);
    assert!(html.contains("a\\b ~ x|y http://z"), "{html}");
    assert!(
        notes::lint(&format!("\\id GEN\n\\c 1\n{body}"))
            .observations
            .is_empty()
    );
}

#[test]
fn tyndale_book_ids_take_its_own_spellings_and_titles_only_for_items() {
    let osis = tyndale::osis_for_test;
    assert_eq!(osis("Gen.1.3-13", false).as_deref(), Some("GEN 1:3-13"));
    assert_eq!(osis("Gen.1.1-2.3", false).as_deref(), Some("GEN 1:1-2:3"));
    assert_eq!(osis("Gen.1.3-2", false), None);
    assert_eq!(osis("Pr.8.22-31", false).as_deref(), Some("PRO 8:22-31"));
    assert_eq!(osis("IIIJn.1.2", false).as_deref(), Some("3JN 1:2"));
    assert_eq!(osis("IThes.1.2", false).as_deref(), Some("1TH 1:2"));
    assert_eq!(osis("Ps.7.title", false), None);
    assert_eq!(osis("Ps.7.title", true).as_deref(), Some("PSA 7:0"));
    for (alias, id) in tyndale::ALIASES {
        assert_eq!(canon::book_from_osis(alias), None, "{alias} needs no alias");
        assert!(canon::book_from_osis(id).is_some(), "{id}");
    }
}

#[test]
fn a_psalm_title_note_is_an_item_at_verse_0_before_the_first_verse() {
    let read = tyndale(
        "<item name=\"Ps.7.title\" typename=\"StudyNote\" product=\"TyndaleOpenStudyNotes\"><body><p class=\"sn-text\"><span class=\"sn-excerpt\">Cush</span> was hostile.</p></body></item>\n<item name=\"Ps.7.1\" typename=\"StudyNote\" product=\"TyndaleOpenStudyNotes\"><body><p class=\"sn-text\">Refuge.</p></body></item>\n",
    );
    let usfm = &read.notes.books[0].usfm;
    assert!(
        usfm.contains(
            "\\c 7\n\\zitem-s\\*\n\\p \\zq Cush\\zq* was hostile.\n\\zitem-e\\*\n\\p \\v 1\n"
        ),
        "{usfm}"
    );
    assert!(read.findings.iter().all(|f| f.kind == "bad-item-name"));
    let items = notes::items(usfm);
    let at: Vec<(notes::Scope, u16, u16)> = items
        .iter()
        .map(|i| (i.scope, i.chapter, i.verse))
        .collect();
    assert_eq!(
        at,
        [(notes::Scope::Verse, 7, 0), (notes::Scope::Verse, 7, 1)]
    );
    assert_eq!(
        notes::text(&usfm[items[0].body.clone()]),
        "Cush was hostile."
    );
    assert!(notes::lint(usfm).observations.is_empty(), "{usfm}");
    assert_eq!(tiffin::notes::check::check(usfm), vec![]);
}

#[test]
fn a_link_to_a_chunk_takes_the_range_its_text_names_in_the_same_book() {
    let catalogue = reference::Catalogue::english();
    let finder = Finder::new(&catalogue);
    let mut sink = Sink::default();
    let loc = |markdown: &str, base: &str, sink: &mut Sink| -> String {
        let blocks = md::blocks(
            markdown,
            &md::Source {
                path: "x.md",
                base,
                cite: Some(&finder),
            },
            sink,
        );
        let text = blocks[0].content();
        let at = text.find("loc=\"").unwrap() + 5;
        text[at..at + text[at..].find('"').unwrap()].to_owned()
    };
    let base = "gen/05/01.md";
    assert_eq!(
        loc("[1:22–25](../01/22.md)", base, &mut sink),
        "GEN 1:22-25"
    );
    assert_eq!(
        loc("[Genesis 1:23](../01/22.md)", base, &mut sink),
        "GEN 1:23"
    );
    assert_eq!(
        loc("[Exodus 3:1](../01/22.md)", base, &mut sink),
        "GEN 1:22"
    );
    assert_eq!(loc("[the note](../01/22.md)", base, &mut sink), "GEN 1:22");
    assert_eq!(loc("[1:22](../01/22.md)", base, &mut sink), "GEN 1:22");
    assert_eq!(loc("[>>](../06/intro.md)", base, &mut sink), "GEN 6");
    assert_eq!(sink.link_ranges, 2);
    assert!(sink.findings.is_empty(), "{:?}", sink.findings);
    assert_eq!(
        loc("[Song of Songs 1:13](./12.md)", "sng/05/01.md", &mut sink),
        "SNG 1:13"
    );
    assert_eq!(sink.findings[0].kind, "link-text-chapter");
}

#[test]
fn a_tsv_tags_column_is_kept_as_the_items_fields() {
    let mut sink = Sink::default();
    let tsv = "Reference\tID\tTags\tSupportReference\tQuote\tOccurrence\tNote\n\
               front:intro\tab12\t\t\t\t0\t# Genesis\n\
               1:1\tcd34\tkeyterm\t\tא\t1\tA \"key\" term.\n\
               1:2\tef56\t\t\t\t0\tPlain.\n";
    let book = tsv::read(genesis(), "t", "tn_GEN.tsv", tsv, &mut sink).unwrap();
    assert_eq!(
        book.fields,
        [None, Some("{\"Tags\":\"keyterm\"}".to_owned()), None]
    );
    assert!(sink.findings.is_empty(), "{:?}", sink.findings);
    assert_eq!(
        out::json(&[("a", "say \"hi\"\\"), ("b", ""), ("c", "\n")]).as_deref(),
        Some("{\"a\":\"say \\\"hi\\\"\\\\\",\"c\":\"\\u000a\"}")
    );
    assert_eq!(out::json(&[("a", "")]), None);
}

#[test]
fn tsv_columns_past_a_known_header_are_kept_as_fields_in_file_order() {
    let mut sink = Sink::default();
    let tsv = "Reference\tID\tTags\tSupportReference\tQuote\tOccurrence\tNote\tMaculaIds\tDistilled\tStatus\n\
               1:1\tcd34\tkeyterm\t\tἘν\t1\tHis note.\tn43001001001 n43001001002\tShort.\tdraft\n\
               1:2\tef56\t\t\t\t0\tPlain.\t\t\treviewed\n\
               1:3\tgh78\t\t\t\t0\tShort row.\n";
    let book = tsv::read(genesis(), "t", "tn_GEN.tsv", tsv, &mut sink).unwrap();
    assert_eq!(
        book.fields,
        [
            Some("{\"Tags\":\"keyterm\",\"MaculaIds\":\"n43001001001 n43001001002\",\"Distilled\":\"Short.\",\"Status\":\"draft\"}".to_owned()),
            Some("{\"Status\":\"reviewed\"}".to_owned()),
            None,
        ]
    );
    assert!(sink.findings.is_empty(), "{:?}", sink.findings);
    assert!(book.usfm.contains("His note."), "{}", book.usfm);
    assert!(!book.usfm.contains("Short."), "{}", book.usfm);

    let base = "Reference\tID\tTags\tSupportReference\tQuote\tOccurrence\tNote";
    assert_eq!(
        tsv::variant(&format!("{base}\tStatus")),
        Some(tsv::Variant::Notes7)
    );
    for refused in ["\t\tStatus", "\tTags", "\tStatus\tStatus", "\t Note"] {
        let header = format!("{base}{refused}\n");
        let error = tsv::read(genesis(), "t", "x.tsv", &header, &mut sink).unwrap_err();
        assert!(matches!(error, Error::Header { .. }), "{refused:?}");
    }
}

#[test]
fn a_tyndale_item_link_resolves_inside_the_resource_or_stays_text() {
    let read = tyndale(
        "<item name=\"Gen.1.1\" typename=\"StudyNote\" product=\"TyndaleOpenStudyNotes\"><body><p class=\"sn-text\">\
         <a href=\"?item=Gen.2.4_StudyNote_Filament\">2:4</a> \
         <a href=\"?item=ISamIntro_BookIntro_Filament\">1 Samuel</a> \
         <a href=\"?item=Gen_BookIntro_ISB\">Genesis</a> \
         <a href=\"?item=Nobody_ThemeNote_Filament\">Nobody</a></p></body></item>\n",
    );
    let usfm = &read.notes.books[0].usfm;
    assert!(
        usfm.contains("\\p \\ref 2:4|loc=\"GEN 2:4\"\\ref* \\ref 1 Samuel|loc=\"1SA 0\"\\ref* \\ref Genesis|loc=\"GEN 0\"\\ref* Nobody\n"),
        "{usfm}"
    );
    let kinds: Vec<&str> = read.findings.iter().map(|f| f.kind).collect();
    assert_eq!(kinds, ["bad-item-name", "unresolved-item-link"]);
    assert_eq!(
        read.notes.books[0].fields,
        [Some("{\"typename\":\"StudyNote\"}".to_owned())]
    );
}

#[test]
fn a_tyndale_bref_with_an_en_dash_or_a_colon_still_reads() {
    let osis = tyndale::osis_for_test;
    assert_eq!(
        osis("Gen.49.33–50.13", false).as_deref(),
        Some("GEN 49:33-50:13")
    );
    assert_eq!(
        osis("Exod.3.1-4:17", false).as_deref(),
        Some("EXO 3:1-4:17")
    );
    assert_eq!(
        osis("Neh.11.1--13.31", false).as_deref(),
        Some("NEH 11:1-13:31")
    );
    assert_eq!(
        osis("Deut.31:30-32.44", false).as_deref(),
        Some("DEU 31:30-32:44")
    );
}

#[test]
fn copyright_joins_rights_and_attribution_with_one_full_stop() {
    let licence =
        br#"You must attribute the work as follows: "Original work by Wycliffe Associates.""#;
    let joined = "CC BY-SA 4.0. Original work by Wycliffe Associates.";
    assert_eq!(
        tiffin::copyright(Some("CC BY-SA 4.0."), Some(licence)).as_deref(),
        Some(joined)
    );
    assert_eq!(
        tiffin::copyright(Some("CC BY-SA 4.0"), Some(licence)).as_deref(),
        Some(joined)
    );
}

#[test]
fn a_tsv_notes_literal_backslash_n_starts_a_new_paragraph() {
    let mut sink = Sink::default();
    let tsv = "Reference\tID\tTags\tSupportReference\tQuote\tOccurrence\tNote\n\
               1:1\tkq7m\t\t\t\t0\tWhere Scripture begins.\\nἀρχῇ has no article.\n\
               1:2\tef56\t\t\t\t0\tTwo:\\n\\nbreaks.\\n* a\\n* b\n";
    let book = tsv::read(genesis(), "t", "tn_GEN.tsv", tsv, &mut sink).unwrap();
    assert!(sink.findings.is_empty(), "{:?}", sink.findings);
    let items = notes::items(&book.usfm);
    let bodies: Vec<String> = items
        .iter()
        .map(|item| notes::markdown(&book.usfm[item.body.clone()]))
        .collect();
    assert_eq!(
        bodies,
        [
            "Where Scripture begins.\n\nἀρχῇ has no article.",
            "Two:\n\nbreaks.\n\n- a\n- b",
        ]
    );
}
