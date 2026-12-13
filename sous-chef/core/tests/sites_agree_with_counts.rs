//! Instrument: VOLUME. The site rescan against the counts it materializes.
//!
//! For every book and every firing pattern, the number of matching occurrences
//! `sites::locate` finds equals that book's own count for the pattern's key —
//! the number the substrate walk put there. This is the roadmap's Stage 3 gate
//! "current-text site rescan agrees with the pattern counts it materializes",
//! and it is not a second walk: the rescan reports its own occurrences and the
//! aggregate answers from the lanes.
//!
//! The default sweep is synthetic and fast. The ignored one runs the same
//! equality over the committed corpus tier, where real glue, combining
//! sequences, and chapter seams are.

use sous_core::judge::{Channel, Explained, Pattern, PatternIndex, PatternKey, Side};
use sous_core::sites;
use sous_core::substrate::{
    BookAggregate, Case, Edge, Facing, FollowKey, OuterClass, RUN_BUCKETS, ScalarKey, fold_book,
};
use sous_core::unicode::pool_of;
use sous_core::{
    BookIndex, BookKey, Chapter, ChapterObs, ChapterPass, Corpus, Findings, JudgingConfig,
    ProjectedBook, Substrate, TextRange, Verse, VerseKey, analyze_with, for_each_chapter,
};

const TIER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../corpora/");
const FILES: [&str; 8] = [
    "WA-en-ulb.txt",
    "amh.txt",
    "francl.txt",
    "grcsr.txt",
    "hin2017.txt",
    "nya.txt",
    "spaRV1909.txt",
    "swhulb.txt",
];

// ── The harness ─────────────────────────────────────────────────────────

struct Book {
    key: BookKey,
    text: String,
    chapters: Vec<Chapter>,
    verses: Vec<Verse>,
}

impl ProjectedBook for Book {
    fn key(&self) -> BookKey {
        self.key
    }

    fn text(&self) -> &str {
        &self.text
    }

    fn chapters(&self) -> impl Iterator<Item = Chapter> {
        self.chapters.iter().copied()
    }

    fn verses(&self) -> impl Iterator<Item = Verse> {
        self.verses.iter().copied()
    }
}

/// One book from its chapter texts, joined in order with no gap.
fn book(key: BookKey, texts: &[String]) -> Book {
    let mut text = String::new();
    let mut chapters = Vec::new();
    let mut verses = Vec::new();
    for (index, chapter) in texts.iter().enumerate() {
        let number = index as u16 + 1;
        let from = text.len() as u32;
        text.push_str(chapter);
        let span = TextRange::new(from, text.len() as u32).expect("a chapter grows forward");
        chapters.push(Chapter::new(number, span).expect("chapters are numbered from one"));
        verses.push(Verse::new(
            VerseKey::new(number, 1, 1).expect("a verse key is well formed"),
            span,
        ));
    }
    Book {
        key,
        text,
        chapters,
        verses,
    }
}

/// The fold product of one book, mapped chapter by chapter as a host would.
fn aggregate(book: &Book) -> BookAggregate {
    let mut rows = Vec::new();
    for_each_chapter(book, |start, input| {
        rows.push((start, Substrate.map(input)))
    });
    let view: Vec<ChapterObs<_>> = rows
        .iter()
        .map(|(start, obs)| ChapterObs { start: *start, obs })
        .collect();
    fold_book(&view, &mut Edge::default())
}

/// What the walk counted for one pattern's key in one book, less what
/// `explained` leaves to a finer row — the same unit `sites::locate_counted`
/// reports.
fn counted(at: BookIndex, book: &BookAggregate, pattern: &Pattern, explained: &Explained) -> u64 {
    let glyph = pattern.glyph;
    match pattern.key {
        // The halves the judge counted: lone marks with a letter each side,
        // and mixed runs between letters that end in the glyph.
        PatternKey::Placement {
            side: Side::Both,
            class,
        } => {
            let inside = explained.inside(glyph);
            let lone: u64 = book
                .pairs()
                .iter()
                .filter(|(key, _)| {
                    inside.lone
                        && key.scalar() == glyph
                        && key.prev() == class
                        && key.next() == class
                })
                .map(|(_, count)| u64::from(*count))
                .sum();
            let runs: u64 = book
                .faced_runs()
                .filter(|(atoms, facing, _)| {
                    inside.runs
                        && *facing == Some(Facing::Inside)
                        && atoms.last() == Some(&glyph)
                        && atoms.iter().any(|atom| *atom != atoms[0])
                })
                .map(|(_, _, count)| u64::from(count))
                .sum();
            lone + runs
        }
        PatternKey::Placement { side, class } => {
            let occurrences: u64 = book
                .pairs()
                .iter()
                .filter(|(key, _)| key.scalar() == glyph)
                .filter(|(key, _)| match side {
                    Side::Prev => key.prev() == class,
                    Side::Next => key.next() == class,
                    Side::Both => unreachable!("matched above"),
                })
                .map(|(_, count)| u64::from(*count))
                .sum();
            let judged: u64 = book
                .runs()
                .map(|(atoms, count)| {
                    let pairs = atoms
                        .windows(2)
                        .filter(|pair| explained.leads(pair[0]))
                        .filter(|pair| match side {
                            Side::Prev => pair[1] == glyph,
                            Side::Next => pair[0] == glyph,
                            Side::Both => unreachable!("matched above"),
                        })
                        .count() as u64;
                    pairs * u64::from(count)
                })
                .sum();
            if class == OuterClass::Nonletter {
                occurrences - judged
            } else {
                occurrences
            }
        }
        PatternKey::RunShape { pure, bucket } => book
            .runs()
            .filter(|(atoms, _)| atoms.contains(&glyph))
            .filter(|(atoms, _)| {
                (
                    atoms.iter().all(|atom| *atom == glyph),
                    atoms.len().min(RUN_BUCKETS) as u8,
                ) == (pure, bucket)
            })
            .filter(|(atoms, _)| !explained.recurs(atoms.iter().copied()))
            .map(|(_, count)| u64::from(count))
            .sum(),
        PatternKey::ExactNeighbor(neighbor) => book
            .runs()
            .map(|(atoms, count)| {
                let pairs = atoms
                    .windows(2)
                    .filter(|pair| pair[0] == glyph && pair[1] == neighbor)
                    .count() as u64;
                pairs * u64::from(count)
            })
            .sum(),
        PatternKey::PooledNeighbor(pool) => book
            .runs()
            .map(|(atoms, count)| {
                let pairs = atoms
                    .windows(2)
                    .filter(|pair| {
                        pair[0] == glyph
                            && pair[1].scalar().is_some_and(|next| pool_of(next) == pool)
                    })
                    .count() as u64;
                pairs * u64::from(count)
            })
            .sum(),
        PatternKey::Rarity => book
            .scalars()
            .iter()
            .find(|(key, _)| *key == glyph)
            .map_or(0, |(_, count)| u64::from(*count)),
        // Raw, in the one book the row names and nowhere else.
        PatternKey::BookRate { book: named, .. } if named != at => 0,
        PatternKey::BookRate { side, class, .. } => book
            .pairs()
            .iter()
            .filter(|(key, _)| key.scalar() == glyph)
            .filter(|(key, _)| match side {
                Side::Prev => key.prev() == class,
                Side::Next => key.next() == class,
                Side::Both => unreachable!("a BookRate row names one side"),
            })
            .map(|(_, count)| u64::from(*count))
            .sum(),
        // The bare lowercase handoffs of this glyph, the one context a
        // sentence-start row judges.
        PatternKey::SentenceStart => book
            .follows()
            .iter()
            .find(|(key, _)| *key == FollowKey::new(glyph, false))
            .map_or(0, |(_, counts)| u64::from(counts.get(Case::Lower))),
        // A word hash is not a glyph: `tests/casing_agree_with_counts.rs`.
        PatternKey::Casing { .. }
        | PatternKey::WordLength { .. }
        | PatternKey::Doubled { .. }
        | PatternKey::LetterRun { .. } => 0,
    }
}

/// Judges the corpus, then compares every book's rescan against its own
/// counts, and every row's numerator against its sites summed over books.
/// Returns `(books, patterns compared, occurrences compared)`.
fn agree(books: &[Book], config: &JudgingConfig) -> (usize, usize, u64) {
    let corpus = Corpus::try_new(books).expect("a synthetic corpus is valid");
    let findings = analyze_with(&corpus, &Substrate, config);
    let patterns = findings.patterns().to_vec();
    let explained = findings.explained();
    let mut compared = 0;
    let mut occurrences = 0;
    let mut sited = vec![0u64; patterns.len()];

    for (index, projected) in corpus.iter() {
        let counts = aggregate(&books[index.get() as usize]);
        let mut set = Vec::new();
        sites::firing(index, &counts, &patterns, explained, &mut set);
        let table: Vec<(PatternIndex, Pattern)> = set
            .iter()
            .map(|&at| (at, patterns[usize::from(at.get())]))
            .collect();
        let chapters: Vec<Chapter> = projected.chapters().collect();
        let (mut found, mut tally) = (Vec::new(), Vec::new());
        sites::locate_counted(
            projected.text(),
            &chapters,
            &table,
            explained,
            &mut found,
            &mut tally,
        );

        // Every row whose glyph the book holds, what firing named before it
        // read the book's own numerator: the narrower set places the same rows.
        let held: Vec<(PatternIndex, Pattern)> = PatternIndex::over(&patterns)
            .filter(|(_, pattern)| !pattern.channel.judged_by_words())
            .filter(|(_, pattern)| match pattern.key {
                PatternKey::BookRate { book, .. } => book == index,
                _ => true,
            })
            .filter(|(_, pattern)| {
                counts
                    .scalars()
                    .iter()
                    .any(|(key, _)| *key == pattern.glyph)
            })
            .map(|(at, pattern)| (at, *pattern))
            .collect();
        let mut by_glyph = Vec::new();
        sites::locate(projected.text(), &chapters, &held, explained, &mut by_glyph);
        assert_eq!(
            found,
            by_glyph,
            "book {}: the narrower firing set places the same sites",
            books[index.get() as usize].key
        );

        for ((at, pattern), rescanned) in table.iter().zip(&tally) {
            sited[usize::from(at.get())] += rescanned;
            let walked = counted(index, &counts, pattern, explained);
            assert_eq!(
                *rescanned,
                walked,
                "book {} pattern[{}] {:?} {:?} on {:?}",
                books[index.get() as usize].key,
                at.get(),
                pattern.channel,
                pattern.key,
                pattern.glyph.scalar(),
            );
            compared += 1;
            occurrences += walked;
        }
        // A pattern the book's counts do not hold has nothing to find.
        for pattern in &patterns {
            if !table.iter().any(|(_, held)| held == pattern) {
                assert_eq!(
                    counted(index, &counts, pattern, explained),
                    0,
                    "an absent glyph counts zero"
                );
            }
        }
    }
    for (pattern, sited) in patterns.iter().zip(&sited) {
        if !pattern.channel.judged_by_words() {
            assert_eq!(*sited, u64::from(pattern.numerator), "{pattern:?}");
        }
    }
    (books.len(), compared, occurrences)
}

// ── The synthetic sweep ─────────────────────────────────────────────────

/// The alphabets a generated chapter mixes: letters, spaces, digits in two
/// scripts, punctuation, and glue that rides a base.
const POOL: [&str; 6] = [
    "abcdefghijklmnopqrstuvwxyzABCDE",
    "     \n\t",
    "0123456789\u{966}\u{967}\u{968}",
    ",.;:!?\"'()[]\u{2014}\u{201c}\u{201d}\u{ab}\u{bb}\u{964}",
    "\u{301}\u{94d}\u{200d}",
    "zq\u{1e9e}\u{60}~\u{2020}",
];

/// A generated corpus: `books` books of `chapters` chapters each, every
/// chapter a mix drawn from `POOL`.
fn generated(seed: u64, books: usize, chapters: usize, chapter_len: usize) -> Vec<Book> {
    let mut state = seed | 1;
    let mut next = move || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (state >> 33) as usize
    };
    let mut out = Vec::new();
    for index in 0..books {
        let mut texts = Vec::new();
        for _ in 0..chapters {
            let mut text = String::new();
            while text.chars().count() < chapter_len {
                // Weighted so letters and spaces dominate, as real text does.
                let lane = match next() % 16 {
                    0..=7 => 0,
                    8..=11 => 1,
                    12 => 2,
                    13 => 3,
                    14 => 4,
                    _ => 5,
                };
                let alphabet: Vec<char> = POOL[lane].chars().collect();
                text.push(alphabet[next() % alphabet.len()]);
            }
            texts.push(text);
        }
        let key = BookKey::new([
            b'A' + (index / 26) as u8 % 26,
            b'A' + index as u8 % 26,
            b'A',
        ]);
        if index == 0 {
            // One rare nonletter and one rare letter, absent from POOL, so the
            // roster has something to say and its sites have somewhere to be.
            texts[0].push_str(" wo\u{2e2e}rd \u{225}nd ");
        }
        out.push(book(key, &texts));
    }
    out
}

/// A low support floor so a channel is entitled on a small input and the sweep
/// exercises every rung rather than abstaining through most of them. Two, not
/// one: at one every run recurs and every leader is entitled, so `RunShape`
/// and in-run `Placement` could never fire.
fn permissive() -> JudgingConfig {
    let mut config = JudgingConfig::default();
    config.shared.floor = 2;
    config.rarity.floor = 5;
    config.rarity.letters = sous_core::LetterRoster::Always;
    config.channels = sous_core::Channels {
        pooled_neighbor: true,
        ..sous_core::Channels::default()
    };
    config
}

#[test]
fn the_rescan_agrees_with_the_counts_over_a_synthetic_sweep() {
    let mut patterns = 0;
    for seed in 1..=12u64 {
        let books = generated(seed, 3, 4, 400);
        let (_, compared, _) = agree(&books, &permissive());
        patterns += compared;
    }
    assert!(
        patterns > 500,
        "the sweep must actually judge something: {patterns} comparisons"
    );
}

/// Every channel has to be reached over the same seeds, or the sweep above
/// proves nothing about the ones it missed.
#[test]
fn the_synthetic_sweep_reaches_every_channel_and_both_placement_sides() {
    let mut seen: Vec<(Channel, Option<Side>)> = Vec::new();
    for seed in 1..=12u64 {
        let books = generated(seed, 3, 4, 400);
        let corpus = Corpus::try_new(&books).unwrap();
        let findings: Findings = analyze_with(&corpus, &Substrate, &permissive());
        for row in findings.patterns() {
            let side = match row.key {
                PatternKey::Placement { side, .. } => Some(side),
                _ => None,
            };
            if !seen.contains(&(row.channel, side)) {
                seen.push((row.channel, side));
            }
            // A book edge is never a convention.
            assert!(
                !matches!(
                    row.key,
                    PatternKey::Placement {
                        class: OuterClass::Edge,
                        ..
                    }
                ),
                "an edge fired a placement pattern"
            );
        }
    }
    for channel in [
        Channel::ExactNeighbor,
        Channel::PooledNeighbor,
        Channel::RunShape,
        Channel::Rarity,
    ] {
        assert!(
            seen.contains(&(channel, None)),
            "no {channel:?} pattern fired"
        );
    }
    for side in [Side::Prev, Side::Next, Side::Both] {
        assert!(
            seen.contains(&(Channel::Placement, Some(side))),
            "no placement on {side:?}"
        );
    }
}

/// A book-rate row sites its own book's occurrences and no other's, so its
/// sites summed over books are its numerator.
#[test]
fn a_book_rate_row_is_sited_in_its_own_book_only() {
    let mut books: Vec<Book> = (0..5)
        .map(|at| {
            let key = BookKey::new([b'A', b'A' + at as u8, b'A']);
            book(key, &[format!("{}a ,b", "a, b ".repeat(199))])
        })
        .collect();
    books[2] = book(
        BookKey::new(*b"ACA"),
        &[format!("{}{}", "a, b ".repeat(80), "a ,b ".repeat(120))],
    );
    let corpus = Corpus::try_new(&books).expect("a synthetic corpus is valid");
    let findings = analyze_with(&corpus, &Substrate, &JudgingConfig::default());
    // `, prev=Space` and `, next=Letter`, both in the third book.
    let named: Vec<u16> = findings
        .patterns()
        .iter()
        .filter_map(|row| match row.key {
            PatternKey::BookRate { book, .. } => Some(book.get()),
            _ => None,
        })
        .collect();
    assert_eq!(named, vec![2, 2]);
    agree(&books, &JudgingConfig::default());
}

/// A joint row's halves are sited as counted: lone marks and runs between
/// letters, across books and across a chapter seam a run never straddles.
#[test]
fn a_joint_row_with_runs_is_sited_as_counted() {
    let speech = "\"Go home,\" he said, \"Come now.\" ".repeat(150);
    let books = vec![
        book(
            BookKey::new(*b"GEN"),
            &[
                format!("{speech}abc\"def mbu,\"Sinjila the,"),
                format!("\"Word {speech}"),
            ],
        ),
        book(BookKey::new(*b"EXO"), &[format!("{speech}a?\"b c.\"d")]),
    ];
    let corpus = Corpus::try_new(&books).expect("a synthetic corpus is valid");
    let findings = analyze_with(&corpus, &Substrate, &JudgingConfig::default());
    let joint = findings
        .patterns()
        .iter()
        .find(|row| {
            row.key
                == PatternKey::Placement {
                    side: Side::Both,
                    class: OuterClass::Letter,
                }
        })
        .expect("the joint row");
    assert_eq!((joint.numerator, joint.books), (3, 2));
    agree(&books, &JudgingConfig::default());
}

/// The pooled digit lane is judged and sited too. A digit breaks a run and
/// joins none, so placement is the one channel that can still name it.
#[test]
fn the_pooled_digit_lane_is_judged_and_sited() {
    let books = vec![book(
        BookKey::new(*b"MRK"),
        &[format!("{}b1,c", "a1 ".repeat(200))],
    )];
    let corpus = Corpus::try_new(&books).expect("a synthetic corpus is valid");
    let findings: Findings = analyze_with(&corpus, &Substrate, &JudgingConfig::default());
    let pooled: Vec<_> = findings
        .patterns()
        .iter()
        .filter(|row| row.glyph == ScalarKey::DIGITS)
        .map(|row| (row.channel, row.key, row.numerator, row.denominator))
        .collect();
    assert_eq!(
        pooled,
        vec![(
            Channel::Placement,
            PatternKey::Placement {
                side: Side::Next,
                class: OuterClass::Nonletter,
            },
            1,
            201
        )],
        "the one digit a comma follows, against two hundred that a space does"
    );
    agree(&books, &JudgingConfig::default());
}

// ── The tier ────────────────────────────────────────────────────────────

/// One corpus's vref lines as books of chapter texts.
fn group(raw: &str) -> Vec<(BookKey, Vec<String>)> {
    let mut books: Vec<(BookKey, Vec<String>)> = Vec::new();
    let mut seen: Option<(String, u32)> = None;
    for line in raw.lines() {
        let Some((address, text)) = line.split_once('\t') else {
            continue;
        };
        let mut parts = address.split_whitespace();
        let (Some(code), Some(cv)) = (parts.next(), parts.next()) else {
            continue;
        };
        let Some(chapter) = cv.split_once(':').and_then(|(c, _)| c.parse::<u32>().ok()) else {
            continue;
        };
        let bytes: [u8; 3] = code.as_bytes()[..3].try_into().expect("a three-byte code");
        if seen.as_ref().map(|(held, _)| held.as_str()) != Some(code) {
            books.push((BookKey::new(bytes), Vec::new()));
        }
        let chapters = &mut books.last_mut().expect("just pushed").1;
        if seen.as_ref() != Some(&(code.to_string(), chapter)) {
            chapters.push(String::new());
        }
        let held = chapters.last_mut().expect("just pushed");
        if !held.is_empty() {
            held.push(' ');
        }
        held.push_str(text);
        seen = Some((code.to_string(), chapter));
    }
    books
}

#[test]
#[ignore = "only proof that the cursor's prev/next/run semantics equal the walk's on real scripts' glue and combining sequences, every chapter of the 8-corpus tier"]
fn the_rescan_agrees_with_the_counts_over_the_tier() {
    for name in FILES {
        let path = format!("{TIER}{name}");
        let raw = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("test-tier corpus {path} must be present: {error}"));
        let books: Vec<Book> = group(&raw)
            .iter()
            .filter(|(_, chapters)| !chapters.is_empty())
            .map(|(key, chapters)| book(*key, chapters))
            .collect();
        assert!(!books.is_empty(), "{name} holds books");
        let (count, compared, occurrences) = agree(&books, &JudgingConfig::default());
        println!("{name}: {count} books, {compared} patterns, {occurrences} occurrences");
    }
}
