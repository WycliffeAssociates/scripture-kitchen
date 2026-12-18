use super::*;

fn key(code: &str) -> BookKey {
    BookKey::new(code.as_bytes().try_into().expect("three bytes"))
}

fn problem_name(problem: Problem) -> &'static str {
    problem.as_str()
}

/// `fixtures/cite.json`: Sefer's cases, and ours where we depart.
#[test]
fn the_shared_cases() {
    let fixture: serde_json::Value =
        serde_json::from_str(include_str!("../../fixtures/cite.json")).expect("json");
    let mut catalogue = Catalogue::new(&[]);
    for (code, names) in fixture["catalogue"]["names"].as_object().expect("names") {
        for name in names.as_array().expect("list") {
            catalogue.name(key(code), name.as_str().expect("name"));
        }
    }
    for word in fixture["catalogue"]["intro"].as_array().expect("intro") {
        catalogue.intro_word(word.as_str().expect("word"));
    }
    let cases = fixture["cases"].as_array().expect("cases");
    for case in cases {
        let text = case["text"].as_str().expect("text");
        let grammar = match case["grammar"].as_str() {
            Some("prose") => Grammar::Prose,
            _ => Grammar::Navigation,
        };
        let held: Vec<BookKey> = case["held"]
            .as_array()
            .map(|held| {
                held.iter()
                    .map(|b| key(b.as_str().expect("code")))
                    .collect()
            })
            .unwrap_or_default();
        let got = cite(text, &catalogue, grammar, &held);
        match (case["refs"].as_array(), got) {
            (Some(want), Ok(cited)) => {
                let want: Vec<&str> = want.iter().map(|r| r.as_str().expect("ref")).collect();
                let got: Vec<String> = cited.refs.iter().map(ToString::to_string).collect();
                assert_eq!(got, want, "{text:?}");
                if let Some(assumed) = case["assumed"].as_array() {
                    let want: Vec<&str> = assumed.iter().map(|a| a.as_str().expect("a")).collect();
                    let got: Vec<String> = cited
                        .assumed
                        .iter()
                        .map(|a| match a {
                            Assumption::Prefix { book, .. } => format!("prefix:{book}"),
                            Assumption::CommaIsColon => "comma".to_string(),
                        })
                        .collect();
                    assert_eq!(got, want, "{text:?} assumed");
                }
            }
            (None, Err(error)) => {
                let want = case["problem"].as_str().expect("problem");
                assert_eq!(problem_name(error.problem), want, "{text:?}");
                if let Some(word) = case["word"].as_str() {
                    assert_eq!(error.word.as_deref(), Some(word), "{text:?} word");
                }
            }
            (want, got) => panic!("{text:?}: wanted {want:?}, got {got:?}"),
        }
    }
    assert_eq!(cases.len(), 73);
}

#[test]
fn the_english_catalogue_reads_the_shared_cases_too() {
    // Sefer's own catalogue is English, codes and what it adds: no locale.
    let mut catalogue = Catalogue::english();
    catalogue.name(key("LUK"), "Lucas").name(key("MAT"), "Mt");
    let read = |text| {
        cite(text, &catalogue, Grammar::Navigation, &[])
            .map(|cited| crate::format(&cited.refs))
            .map_err(|e| e.problem)
    };
    assert_eq!(read("Lucas 3:1"), Ok("LUK 3:1".to_string()));
    assert_eq!(read("1 John 2:3"), Ok("1JN 2:3".to_string()));
    assert_eq!(read("Song of Solomon 2"), Ok("SNG 2".to_string()));
    assert_eq!(read("Mt 5:3"), Ok("MAT 5:3".to_string()));
    assert_eq!(read("Mateo 5:3"), Err(Problem::UnknownBook));
}

#[test]
fn a_gateway_language_names_a_book() {
    let catalogue = Catalogue::new(&["es-419", "fr"]);
    let read = |text| {
        cite(text, &catalogue, Grammar::Prose, &[])
            .map(|cited| crate::format(&cited.refs))
            .map_err(|e| e.problem)
    };
    assert_eq!(
        read("Mateo 5:3-7; 6:1"),
        Ok("MAT 5:3-7; MAT 6:1".to_string())
    );
    assert_eq!(read("Matthieu 5:3"), Ok("MAT 5:3".to_string()));
    assert_eq!(read("Éxodo 20"), Ok("EXO 20".to_string()));
    // Without the locale, the Spanish name is no book.
    let english = Catalogue::new(&[]);
    assert_eq!(
        cite("Mateo 5:3", &english, Grammar::Prose, &[]).map_err(|e| e.problem),
        Err(Problem::UnknownBook)
    );
}

#[test]
fn a_filter_lists_every_book_a_word_could_mean() {
    let catalogue = Catalogue::new(&[]);
    let john = catalogue.books_matching(citation_words("john 3:16"));
    for code in ["JHN", "1JN", "2JN", "3JN"] {
        assert!(john.contains(&key(code)), "{code} in {john:?}");
    }
    assert_eq!(citation_words("1 John 3:2; 4:1"), "1 John");
    assert!(catalogue.books_matching("").is_empty());
}

#[test]
fn a_filter_offers_peripherals_only_when_listed_or_asked() {
    let english = Catalogue::english();
    let codes = |catalogue: &Catalogue, word: &str| {
        catalogue
            .books_matching(word)
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
    };
    // Malachi, Matthew, Mark, then the deuterocanon's Maccabees and Manasseh:
    // no FRT, BAK, OTH, INT or XXA–XXG.
    assert_eq!(
        codes(&english, "ma"),
        ["MAL", "MAT", "MRK", "1MA", "2MA", "3MA", "4MA", "MAN"]
    );
    for hidden in ["FRT", "BAK", "OTH", "INT", "XXA"] {
        assert!(
            !codes(&english, "ma").contains(&hidden.to_string()),
            "{hidden}"
        );
        assert!(
            !codes(&english, &hidden.to_lowercase()).contains(&hidden.to_string()),
            "{hidden} by its code"
        );
    }
    // The deuterocanon is offered.
    assert!(codes(&english, "tob").contains(&"TOB".to_string()));
    // A held peripheral is offered; reading still knows them all.
    let mut held = Catalogue::english();
    held.book(key("FRT"));
    assert_eq!(codes(&held, "frt"), ["FRT"]);
    assert!(cite("FRT 1", &english, Grammar::Prose, &[]).is_ok());
    let mut all = Catalogue::english();
    all.offer_all();
    assert!(codes(&all, "xxa").contains(&"XXA".to_string()));
}

#[test]
fn show_writes_for_a_person() {
    let refs = crate::parse("MAT 5:3-7; MAT 0; MAT; LUK 11:2a-3; MAT 2-4").unwrap();
    let names = ["Mateo", "Mateo", "Mateo", "Lucas", "Mateo"];
    let shown: Vec<String> = refs
        .iter()
        .zip(names)
        .map(|(r, name)| show(r, name, "introducción"))
        .collect();
    assert_eq!(
        shown,
        [
            "Mateo 5:3-7",
            "Mateo introducción",
            "Mateo",
            "Lucas 11:2a-3",
            "Mateo 2-4"
        ]
    );
    let name = canon::name(key("MAT"), &["fr"], canon::Form::Short)
        .unwrap()
        .text;
    assert_eq!(show(&refs[0], name, "introduction"), "Matthieu 5:3-7");
}

#[test]
fn a_citation_reads_back_as_a_reference() {
    let catalogue = Catalogue::new(&[]);
    for text in [
        "Romans 9:1-18; 11:13-36",
        "Jude 3",
        "Psalm 7:0",
        "Luke intro",
        "Genesis",
    ] {
        let cited = cite(text, &catalogue, Grammar::Prose, &[]).unwrap();
        let spelled = crate::format(&cited.refs);
        assert_eq!(
            crate::parse(&spelled).unwrap(),
            cited.refs,
            "{text} as {spelled}"
        );
    }
}

/// Each citation as it was written and as it was read.
fn found(text: &str, catalogue: &Catalogue) -> Vec<(String, String)> {
    find_citations(text, catalogue)
        .into_iter()
        .map(|(range, cited)| {
            assert!(cited.assumed.is_empty());
            (text[range].to_string(), crate::format(&cited.refs))
        })
        .collect()
}

#[track_caller]
fn finds(text: &str, want: &[(&str, &str)]) {
    let want: Vec<(String, String)> = want
        .iter()
        .map(|(written, read)| (written.to_string(), read.to_string()))
        .collect();
    assert_eq!(found(text, &Catalogue::new(&[])), want, "{text:?}");
}

#[test]
fn running_prose_gives_each_citation_and_where_it_is() {
    let text = "see Rom 1:1, cf. 2 Tim 1:1-2";
    let ranges: Vec<_> = find_citations(text, &Catalogue::english())
        .into_iter()
        .map(|(range, _)| range)
        .collect();
    assert_eq!(ranges, [4..11, 17..28]);
    finds(
        text,
        &[("Rom 1:1", "ROM 1:1"), ("2 Tim 1:1-2", "2TI 1:1-2")],
    );
    finds(
        "See Rom 1:1, cf. 2 Tim 1:1-2 and Titus 3:7; Jn 3:16 too. Romans 8 as well.",
        &[
            ("Rom 1:1", "ROM 1:1"),
            ("2 Tim 1:1-2", "2TI 1:1-2"),
            ("Titus 3:7", "TIT 3:7"),
            ("Jn 3:16", "JHN 3:16"),
            ("Romans 8", "ROM 8"),
        ],
    );
    finds("Acts 2", &[("Acts 2", "ACT 2")]);
    finds(
        "In Song of Songs 2:1 and 1Cor 13",
        &[("Song of Songs 2:1", "SNG 2:1"), ("1Cor 13", "1CO 13")],
    );
    finds(
        "(Rom. 8:28ff.) and Jude 3",
        &[("Rom. 8:28", "ROM 8:28"), ("Jude 3", "JUD 1:3")],
    );
    finds(
        "'John 3:16a', _Mk 1.2–3_",
        &[("John 3:16a", "JHN 3:16a"), ("Mk 1.2–3", "MRK 1:2-3")],
    );
}

#[test]
fn a_list_is_one_citation_until_another_book() {
    finds(
        "Rom 1:1, 5; 2:3",
        &[("Rom 1:1, 5; 2:3", "ROM 1:1; ROM 1:5; ROM 2:3")],
    );
    finds("Rom 8, 9; 12.", &[("Rom 8, 9; 12", "ROM 8; ROM 9; ROM 12")]);
    finds("Ps 119,120", &[("Ps 119,120", "PSA 119; PSA 120")]);
    finds(
        "Rom 1:1, 2 Tim 1:1; 1 Cor 2",
        &[
            ("Rom 1:1", "ROM 1:1"),
            ("2 Tim 1:1", "2TI 1:1"),
            ("1 Cor 2", "1CO 2"),
        ],
    );
    finds("Rom 5-2 Cor 3", &[("Rom 5", "ROM 5"), ("2 Cor 3", "2CO 3")]);
    finds("Rom 1-2 Cor 3", &[("Rom 1", "ROM 1"), ("2 Cor 3", "2CO 3")]);
    // Not a list: a count, a word, a range that runs backwards.
    finds("In Acts 2, 3 thousand believed", &[("Acts 2", "ACT 2")]);
    finds("Rom 1:1; 3 others", &[("Rom 1:1", "ROM 1:1")]);
    finds("Rom 1:1 and 3", &[("Rom 1:1", "ROM 1:1")]);
    finds("Rom 8:5-2", &[("Rom 8:5", "ROM 8:5")]);
    finds("Rom 1:1,\n5 men", &[("Rom 1:1", "ROM 1:1")]);
}

#[test]
fn words_and_counts_are_not_citations() {
    for text in [
        "I will mark 2 items",
        "romans 8:28 and 1 cor 13:4",
        "Read chapter 3 and Chapter 4.",
        "I am 5 and it Is 3 now",
        "Rom 1:1ab or Rom 3rd",
        "Acts 40, Acts 2,000 and Mark 2%",
        "Acts 0",
        "Act 2 of Hamlet, Sir 5",
        "PR 12 fixes it",
        "We saw John. 3 men came.",
        "Pss 1-2",
        "INT 5 and GLO 2",
        "non-Mark 2 and Romans",
        "John\n3:16",
        "John\t2",
        "Luke 3:16:20",
        "Hezekiah 3:1",
    ] {
        finds(text, &[]);
    }
    finds("3:1 John 4:2", &[("John 4:2", "JHN 4:2")]);
    finds("1. John 3:16", &[("John 3:16", "JHN 3:16")]);
}

#[test]
fn a_word_first_opening_a_sentence_needs_a_verse_or_the_phrases_end() {
    for text in [
        "Numbers 3 and 4 were missing.",
        "Done. Numbers 3 and 4 were missing.",
        "- \"Mark 2 items",
        "Note: Job 3 failed",
    ] {
        finds(text, &[]);
    }
    finds("Numbers 3:4 says", &[("Numbers 3:4", "NUM 3:4")]);
    finds("Mark 2.", &[("Mark 2", "MRK 2")]);
    finds("in Numbers 3 and 4", &[("Numbers 3", "NUM 3")]);
    finds("cf. Mark 2 here", &[("Mark 2", "MRK 2")]);
    finds("Acts 2 describes it", &[("Acts 2", "ACT 2")]);
    finds("2 Kings 4 tells", &[("2 Kings 4", "2KI 4")]);
}

#[test]
fn a_catalogues_languages_are_found_in_prose() {
    let catalogue = Catalogue::new(&["es-419", "hi", "hbo", "grc"]);
    for (text, written, read) in [
        (
            "véase Éxodo 20:3, 5.",
            "Éxodo 20:3, 5",
            "EXO 20:3; EXO 20:5",
        ),
        ("(उत्पत्ति 1:1)", "उत्पत्ति 1:1", "GEN 1:1"),
        ("ראה שמואל ב 7:12", "שמואל ב 7:12", "2SA 7:12"),
        ("ἐν ΚΑΤΑ ΙΩΑΝΝΗΝ 1:1", "ΚΑΤΑ ΙΩΑΝΝΗΝ 1:1", "JHN 1:1"),
    ] {
        let want = [(written.to_string(), read.to_string())];
        assert_eq!(found(text, &catalogue), want, "{text}");
    }
}

#[test]
fn one_finder_reads_many_texts_as_find_citations_does() {
    let catalogue = Catalogue::english();
    let finder = Finder::new(&catalogue);
    for text in [
        "see Rom 1:1",
        "no citation here",
        "Genesis 13 General Notes",
        "1 Chronicles 4:41, 43; 5:26",
    ] {
        assert_eq!(
            finder.find(text),
            find_citations(text, &catalogue),
            "{text:?}"
        );
    }
}
