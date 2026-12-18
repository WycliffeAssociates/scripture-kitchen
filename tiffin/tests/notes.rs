//! The notes format on its own: the check, and bodies back out.

use tiffin::notes;
use tiffin::notes::check::check;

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
fn a_list_item_that_starts_with_its_number_renders_as_a_numbered_item() {
    let body = "\\ili1 1. From the Creation\n\\ili2 The account of Adam\n\\ili1 12. The Patriarchs\n\\ili2 Abraham\n\\li1 one\n\\li2 two\n";
    assert_eq!(
        notes::markdown(body),
        "1. From the Creation\n   - The account of Adam\n12. The Patriarchs\n    - Abraham\n- one\n  - two"
    );
}

#[test]
fn an_item_before_the_first_verse_is_the_titles_and_follows_the_chapter_intro() {
    let usfm = "\\id PSA\n\\c 3\n\\s1 Psalm 3 notes\n\\p About the psalm.\n\\zitem-s\\*\n\\p The title.\n\\zitem-e\\*\n\\p \\v 1\n\\zitem-s\\*\n\\p One.\n\\zitem-e\\*\n";
    assert_eq!(check(usfm), vec![]);
    assert!(notes::lint(usfm).observations.is_empty());
    let items = notes::items(usfm);
    let shape: Vec<_> = items
        .iter()
        .map(|i| (i.scope, i.verse, notes::text(&usfm[i.body.clone()])))
        .collect();
    assert_eq!(
        shape,
        [
            (
                notes::Scope::ChapterIntro,
                0,
                "Psalm 3 notes About the psalm.".into()
            ),
            (notes::Scope::Verse, 0, "The title.".into()),
            (notes::Scope::Verse, 1, "One.".into()),
        ]
    );
    let what: Vec<String> = check("\\id PSA\n\\ip a\n\\zitem-s\\*\n\\zitem-e\\*\n")
        .into_iter()
        .map(|p| p.what)
        .collect();
    assert_eq!(what, ["\\zitem-s outside a chapter"]);
}
