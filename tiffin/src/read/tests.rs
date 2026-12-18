use mise::books::BookKey;

use super::check::check;
use super::*;
use crate::notes;

fn genesis() -> BookKey {
    canon::parse_book("GEN").unwrap()
}

fn tyndale(items: &str) -> Read {
    let xml = format!(
        "<items release=\"1.25\">\n<item name=\"x\" typename=\"StudyNote\" product=\"TyndaleOpenStudyNotes\"></item>\n{items}</items>"
    );
    read(&Container::new(vec![(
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
    let usfm = &read.books[0].usfm;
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
    assert!(read.books[0].usfm.contains("\\p a b\n"));
}

#[test]
fn check_finds_an_unpaired_milestone_and_an_unknown_x_attribute() {
    let head = "\\id GEN\n\\c 1\n\\p \\v 1\n";
    assert_eq!(
        check(&format!("{head}\\zitem-s\\*\n\\p a\n\\zitem-e\\*\n")),
        vec![]
    );
    let what = |usfm: &str| -> Vec<String> {
        check(&format!("{head}{usfm}"))
            .into_iter()
            .map(|p| p.what)
            .collect()
    };
    assert_eq!(what("\\zitem-s\\*\n\\p a\n"), ["unpaired \\zitem-s"]);
    assert_eq!(
        what("\\zitem-s\\*\n\\p a\n\\zitem-e\\*\n\\zitem-e\\*\n"),
        ["unpaired \\zitem-e"]
    );
    assert_eq!(
        what("\\zitem-s |x-set=\"StudyNote\"\\*\n\\p a\n\\zitem-e\\*\n"),
        ["x-set on \\zitem-s is not in the vocabulary"]
    );
    assert_eq!(
        what("\\zitem-s\\*\n\\p a \\zfoo b\\zfoo*\n\\zitem-e\\*\n"),
        [
            "\\zfoo is not in the vocabulary",
            "\\zfoo is not in the vocabulary"
        ]
    );
    assert_eq!(
        what("\\zitem-s\\*\n\\zitem-e\\*\n\\p \\v 1\n\\zitem-s\\*\n\\zitem-e\\*\n"),
        ["\\v 1 does not ascend"]
    );
    assert_eq!(
        what("\\zitem-s\\*\n\\zitem-e\\*\n\\p \\v 2-3\n\\zitem-s\\*\n\\zitem-e\\*\n"),
        ["\\v 2-3 is a bridge"]
    );
    assert_eq!(
        what("\\zitem-s\\*\n\\zitem-e\\*\n\\p \\v 2\n\\p \\v 3\n\\zitem-s\\*\n\\zitem-e\\*\n"),
        ["\\v 2 has no item"]
    );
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
fn bodies_render_as_markdown_html_and_text() {
    let body = "\\zh Head\n\\p A \\bd b\\bd* \\zq q \\+nd Lord\\+nd*\\zq* \\jmp m|href=\"rc://x/y\"\\jmp* \\ref 1:2|loc=\"GEN 1:2\"\\ref*.\n\\li1 one\n\\li2 two\n";
    assert_eq!(
        notes::markdown(body),
        "# Head\n\nA **b** *q Lord* [m](rc://x/y) [1:2](<GEN 1:2>).\n\n- one\n  - two"
    );
    assert_eq!(notes::text(body), "Head A b q Lord m 1:2. one two");
    let html = notes::html(body);
    assert!(html.contains("<a class=\"usfm-ref\""), "{html}");
}

#[test]
fn tyndale_book_ids_take_its_own_spellings_only_for_items() {
    assert_eq!(
        tyndale::osis_for_test("Gen.1.3-13", false).as_deref(),
        Some("GEN 1:3-13")
    );
    assert_eq!(
        tyndale::osis_for_test("Gen.1.1-2.3", false).as_deref(),
        Some("GEN 1:1-2:3")
    );
    assert_eq!(tyndale::osis_for_test("Gen.1.3-2", false), None);
    assert_eq!(tyndale::osis_for_test("Pr.8.22-31", false), None);
    assert_eq!(
        tyndale::osis_for_test("Pr.8.22-31", true).as_deref(),
        Some("PRO 8:22-31")
    );
    assert_eq!(
        tyndale::osis_for_test("IIIJn.1.2", true).as_deref(),
        Some("3JN 1:2")
    );
    assert_eq!(
        tyndale::osis_for_test("IThes.1.2", true).as_deref(),
        Some("1TH 1:2")
    );
}
