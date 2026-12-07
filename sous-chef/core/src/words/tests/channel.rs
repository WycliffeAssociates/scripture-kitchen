//! The casing and word-length channels over the folded rows.

use super::*;

#[test]
fn the_minority_form_of_a_word_in_free_positions_fires() {
    let mut text = "and David went ".repeat(40);
    text.push_str("and david went and david went");
    let patterns = judged(&[book(b"MRK", text)], &loose());
    let casing: Vec<_> = patterns
        .iter()
        .map(|row| (row.word_hash(), row.key, row.numerator, row.denominator))
        .collect();
    assert_eq!(
        casing,
        vec![(
            Some(hash_of("david")),
            PatternKey::Casing {
                hash: hash_of("david"),
                form: Form::Lower
            },
            2,
            42
        )]
    );
    assert_eq!(patterns[0].channel, Channel::Casing);
    assert_eq!(patterns[0].glyph, crate::ScalarKey::NONE);
    assert_eq!(patterns[0].share_bp, 476);
}

/// A word common in both forms is convention, not a slip, so bivariance
/// needs no rule of its own.
#[test]
fn a_bivariant_word_fires_nothing() {
    let text = "and David went and david went ".repeat(20);
    assert!(judged(&[book(b"MRK", text)], &loose()).is_empty());
}

/// Forty `The`s stand where this corpus's own `.` puts a capital, so they are
/// not evidence: the one `The` that chose it is, against forty free `the`s.
/// Counting the forced forty would make the row 41/81 and fire nothing.
#[test]
fn a_forced_position_is_not_evidence() {
    let text = "The word. ".repeat(40) + &"and the word ".repeat(40) + "and The word";
    let patterns = judged(&[book(b"MRK", text)], &loose());
    assert_eq!(patterns.len(), 1);
    assert_eq!(
        patterns[0].key,
        PatternKey::Casing {
            hash: hash_of("the"),
            form: Form::Title
        }
    );
    assert_eq!((patterns[0].numerator, patterns[0].denominator), (1, 41));
}

/// A corpus whose `.` capitalizes one time in six: at or under
/// `terminal_lower_share_bp` nothing is forced there, so the `The`s after it
/// and the forty `the`s are one bivariant word.
#[test]
fn a_glyph_this_corpus_does_not_capitalize_after_leaves_its_words_free() {
    let text = "The word. ".repeat(8) + &"and the word. ".repeat(40) + "and The word";
    let findings = analyzed(&[book(b"MRK", text)], &loose());
    let table = findings.terminals().expect("the substrate published one");
    assert!(table.frees(bare('.')));
    assert!(
        !findings.patterns().iter().any(|row| row.channel.is_word()),
        "{:?}",
        findings.patterns()
    );
}

/// `.` capitalizes half the time: mixed, so neither its forty `The`s nor its
/// forty `the`s are evidence. Free, the forty-one Titles would be ordinary;
/// left out, the one stray `The` stands against two hundred free `the`s.
#[test]
fn a_mixed_glyph_leaves_the_words_after_it_unjudged() {
    let text = "The word. ".repeat(40)
        + &"the word. ".repeat(40)
        + &"and the word ".repeat(200)
        + "and The word";
    let findings = analyzed(&[book(b"MRK", text)], &loose());
    let table = findings.terminals().expect("the substrate published one");
    assert!(table.is_mixed(bare('.')) && !table.forces(bare('.')));
    let rows: Vec<(u32, u32)> = findings
        .patterns()
        .iter()
        .filter(|row| row.word_hash() == Some(hash_of("the")))
        .map(|row| (row.numerator, row.denominator))
        .collect();
    assert_eq!(rows, vec![(1, 201)]);
    assert!(
        !findings
            .patterns()
            .iter()
            .any(|row| row.channel == Channel::SentenceStart),
        "a mixed glyph is far under sentence_start_upper_bp"
    );
}

/// `he said, "Name it."` in a corpus that opens speech with a capital: `, "`
/// forces on its own counts while the bare comma does not, so the two
/// `Name`s are the punctuation's and not the word's.
#[test]
fn a_capital_after_a_comma_and_a_quote_is_forced_where_speech_opens_with_one() {
    let text = "and name it, and go. ".repeat(40)
        + &"he said, \"Go now.\" ".repeat(10)
        + "he said, \"Name it.\" he said, \"Name it.\"";
    let findings = analyzed(&[book(b"MRK", text)], &loose());
    let table = findings.terminals().expect("the substrate published one");
    assert!(table.forces(quoted(',')));
    assert!(!table.forces(bare(',')));
    assert!(
        !findings
            .patterns()
            .iter()
            .any(|row| row.word_hash() == Some(hash_of("name"))),
        "{:?}",
        findings.patterns()
    );
}

/// The same `Name`s where speech opens in lowercase: `, "` hands off a capital
/// 2 times in 12, forces nothing, and the capitals are judged.
#[test]
fn a_capital_after_a_comma_and_a_quote_stays_free_where_speech_opens_lowercase() {
    let text = "and name it, and go. ".repeat(40)
        + &"he said, \"go now.\" ".repeat(10)
        + "he said, \"Name it.\" he said, \"Name it.\"";
    let findings = analyzed(&[book(b"MRK", text)], &loose());
    assert!(!findings.terminals().unwrap().forces(quoted(',')));
    let name: Vec<_> = findings
        .patterns()
        .iter()
        .filter(|row| row.word_hash() == Some(hash_of("name")))
        .map(|row| (row.key, row.numerator, row.denominator))
        .collect();
    assert_eq!(
        name,
        vec![(
            PatternKey::Casing {
                hash: hash_of("name"),
                form: Form::Title
            },
            2,
            42
        )]
    );
}

#[test]
fn a_word_under_the_support_floor_abstains() {
    let mut quiet = loose();
    quiet.words.floor = 100;
    let text = "and David went ".repeat(40) + "and david went";
    assert!(judged(&[book(b"MRK", text.clone())], &quiet).is_empty());
    assert_eq!(judged(&[book(b"MRK", text)], &loose()).len(), 1);
}

#[test]
fn an_uncased_corpus_emits_nothing_and_the_channel_switches_off() {
    let hebrew = "\u{5d0}\u{5d1}\u{5d2} \u{5d3}\u{5d4}\u{5d5} ".repeat(40);
    assert!(judged(&[book(b"MRK", hebrew)], &loose()).is_empty());

    let mut off = loose();
    off.channels = Channels {
        casing: false,
        ..Channels::default()
    };
    off.rarity.letters = LetterRoster::Never;
    let text = "and David went ".repeat(40) + "and david went";
    assert!(judged(&[book(b"MRK", text)], &off).is_empty());
}

/// The word channels read the terminal table out of the sink, so a pass that
/// judges words with no substrate beside it abstains rather than invent a
/// forced rule of its own.
#[test]
fn words_alone_abstain_because_nothing_published_a_terminal_table() {
    let text = "and David went ".repeat(40) + "and david went and david went";
    let books = [book(b"MRK", text)];
    let corpus = Corpus::try_new(&books).unwrap();
    let alone = analyze_with(&corpus, &Words, &loose());
    assert!(alone.terminals().is_none());
    assert!(alone.patterns().is_empty());
    assert_eq!(judged(&books, &loose()).len(), 1);
}

/// Dispersion is a count of the books holding part of the numerator, the same
/// claim the substrate's rows make.
#[test]
fn a_casing_row_names_the_books_its_numerator_came_from() {
    let books = [
        book(b"MRK", "and David went ".repeat(30)),
        book(
            b"GEN",
            "and David went ".repeat(30) + "and david went and david went",
        ),
    ];
    let patterns = judged(&books, &loose());
    assert_eq!(patterns.len(), 1);
    assert_eq!(patterns[0].books, 1, "only GEN holds a lowercase david");
    assert_eq!((patterns[0].numerator, patterns[0].denominator), (2, 62));
}

/// The rescan places what the counts decided, and only in free positions.
#[test]
fn locate_sites_every_free_occurrence_the_numerator_counted() {
    // This corpus capitalizes after `.`, so the forty `David`s the stop put
    // there are sited nowhere; the two that chose it are.
    let text = "David went and david went. ".repeat(40) + "and David rose and David rose";
    let books = [book(b"MRK", text)];
    let findings = analyzed(&books, &loose());
    let pattern = *findings
        .patterns()
        .iter()
        .find(|row| row.channel == Channel::Casing)
        .expect("one casing row");
    assert_eq!((pattern.numerator, pattern.denominator), (2, 42));
    assert_eq!(
        sited(&books, &findings, Reasons::CASING),
        vec!["David", "David"]
    );
    let table = findings.terminals().expect("the substrate published one");
    assert!(table.forces(bare('.')));
    assert_eq!(free_in(&fold(&[&books[0].text]), &pattern, table), 2);
}

/// A held Shift is hygiene's, so the casing row on the same word steps aside;
/// another mixed spelling of it still fires.
#[test]
fn a_held_shift_is_left_to_hygiene_and_no_casing_row_counts_it() {
    let held = "and Lesa went ".repeat(40) + "and LEsa went and LEsa went";
    assert!(judged(&[book(b"MRK", held)], &loose()).is_empty());
    let mixed = "and Lesa went ".repeat(40) + "and LeSa went and LeSa went";
    let patterns = judged(&[book(b"MRK", mixed)], &loose());
    assert_eq!(
        patterns
            .iter()
            .map(|row| (row.key, row.numerator, row.denominator))
            .collect::<Vec<_>>(),
        [(
            PatternKey::Casing {
                hash: hash_of("lesa"),
                form: Form::Mixed
            },
            2,
            42
        )]
    );
}

// -- The word length channel --------------------------------------------

/// A rare word standing four deviations past the corpus's own mean, sited on
/// its every occurrence: length is a property of the word, not of a position.
/// A long word the corpus keeps using is its vocabulary and stays quiet.
#[test]
fn a_rare_word_far_longer_than_the_corpus_fires_on_its_length() {
    let mut long = JudgingConfig {
        channels: Channels {
            casing: false,
            word_length: true,
            ..Channels::default()
        },
        ..JudgingConfig::default()
    };
    long.word_length.max_uses = 3;
    let text = "and the cat sat ".repeat(60)
        + &"zyxwvutsrqponmlkjihg ".repeat(4)
        + "abcdefghijklmnopqrst abcdefghijklmnopqrst abcdefghijklmnopqrst";
    let books = [book(b"MRK", text)];
    let findings = analyzed(&books, &long);
    let rows: Vec<_> = findings
        .patterns()
        .iter()
        .filter(|row| row.channel == Channel::WordLength)
        .collect();
    assert_eq!(rows.len(), 1);
    let PatternKey::WordLength { hash, sigma } = rows[0].key else {
        panic!("a length key")
    };
    assert_eq!(hash, hash_of("abcdefghijklmnopqrst"));
    assert!(sigma >= 4, "{sigma} deviations above the mean");
    assert_eq!(rows[0].numerator, 3);
    assert_eq!(rows[0].books, 1);
    assert_eq!(
        sited(&books, &findings, Reasons::WORD_LENGTH),
        vec![
            "abcdefghijklmnopqrst",
            "abcdefghijklmnopqrst",
            "abcdefghijklmnopqrst"
        ]
    );
}

/// The shipped ladder, on a corpus big enough for it: a form under three
/// basis points of its own word's free positions.
#[test]
fn the_shipped_word_ladder_is_a_tenth_of_the_glyph_ladder() {
    let shipped = JudgingConfig::default();
    assert_eq!(shipped.words.floor, 20);
    assert_eq!(shipped.words.bands.steps, Staircase::WORD_STEPS);
    assert!(shipped.channels.casing);
    for (word, glyph) in shipped
        .words
        .bands
        .steps
        .iter()
        .zip(Staircase::DEFAULT_STEPS)
    {
        assert_eq!(word.share_bp * 10, glyph.share_bp);
    }

    // 20,000 free `David` against one `david`: under the last rung's 3 bp.
    let text = "and David went. ".repeat(20_000) + "and david went";
    let patterns = judged(&[book(b"MRK", text)], &shipped);
    assert_eq!(patterns.len(), 1);
    assert_eq!(patterns[0].numerator, 1);
    assert_eq!(patterns[0].band, Some(4));
}

/// A fractional ceiling: 1.5 deviations names what 2 would not.
#[test]
fn the_length_ceiling_takes_a_fraction() {
    let mut long = JudgingConfig {
        channels: Channels {
            casing: false,
            word_length: true,
            ..Channels::default()
        },
        ..JudgingConfig::default()
    };
    let text = "an ox ".repeat(30) + &"elephant ".repeat(4) + "caterpillar";
    let books = [book(b"MRK", text)];
    let mut count = |sigma: f32| {
        long.word_length.sigma = sigma;
        analyzed(&books, &long)
            .patterns()
            .iter()
            .filter(|row| row.channel == Channel::WordLength)
            .count()
    };
    assert_eq!(count(1.5), 1);
    assert_eq!(count(5.0), 0);
}

// -- Lowercase slips in a name --------------------------------------------

/// One `paul` against 300 `Paul`: a third of a percent, over the 0.3% rung,
/// so only the slip rule names it.
#[test]
fn one_lowercase_slip_in_a_name_fires_under_the_share_rung() {
    let shipped = JudgingConfig::default();
    let text = "and Paul went. ".repeat(300) + "and paul went";
    let patterns = judged(&[book(b"MRK", text)], &shipped);
    assert_eq!(patterns.len(), 1);
    assert_eq!(patterns[0].numerator, 1);
    let mut off = shipped;
    off.casing.slip_max = 0;
    let again = "and Paul went. ".repeat(300) + "and paul went";
    assert!(judged(&[book(b"MRK", again)], &off).is_empty());
}

/// The slip rule runs one way: a capital in an ordinary word (`Glory`) is
/// often deliberate, and a name used under twenty times is too thin.
#[test]
fn the_slip_rule_spares_capitals_and_thin_names() {
    let shipped = JudgingConfig::default();
    let capital = "and glory went. ".repeat(300) + "and Glory went";
    assert!(judged(&[book(b"MRK", capital)], &shipped).is_empty());
    let thin = "and Titus went. ".repeat(19) + "and titus went";
    assert!(judged(&[book(b"MRK", thin)], &shipped).is_empty());
}

/// All-caps uses are never named by default: an inscription is set that way.
#[test]
fn all_caps_uses_are_left_alone_unless_asked() {
    let shipped = JudgingConfig::default();
    let text = "and Jesus went. ".repeat(2_000) + "and JESUS went";
    assert!(judged(&[book(b"MRK", text.clone())], &shipped).is_empty());
    let mut strict = shipped;
    strict.casing.ignore_upper = false;
    assert_eq!(judged(&[book(b"MRK", text)], &strict).len(), 1);
}

/// Off by default: names and loanwords are this tail, and they are not slips.
#[test]
fn the_length_channel_ships_off() {
    assert!(!JudgingConfig::default().channels.word_length);
    let text = "and the cat sat ".repeat(60) + "abcdefghijklmnopqrst abcdefghijklmnopqrst";
    assert!(
        judged(&[book(b"MRK", text)], &loose())
            .iter()
            .all(|row| row.channel != Channel::WordLength)
    );
}
