//! The three publications the wasm wall and the JS reader are held to.
//!
//! ```text
//! cold   GEN RUT JON + ref/RUT ref/JON  →  goldens/sous/cold.bin
//! edit   GEN replaced by GEN-edited     →  goldens/sous/edit.bin
//! settings  casing off, the two dials moved →  goldens/sous/knobs.bin
//! ```
//!
//! Native is the pin. `galley/tests/wasm_wall.rs` drives the same three steps
//! through the `Galley` handle and `galley/tests/sous_conformance.mjs` drives
//! them through `pkg-node`; all three compare against these bytes, so the
//! claim "the wall changes nothing" is one comparison and not three.
//!
//! Instrument: SHAPES — five hand-written fixtures, `include_str!`d, chosen so
//! the published bytes hold a row of every wire code. Absent bytes are a
//! COMPILE error, never a silent skip.
//!
//! `UPDATE_GOLDENS=1 cargo test -p usfm_galley --test sous_goldens` rewrites
//! the three files and fails, saying so: regenerating is never a passing test.

use std::path::PathBuf;

use sous_core::{Brigade, CorpusSnapshot, FindingKind, JudgingConfig};
use usfm_galley::sous::Expediter;
use usfm_galley::{Retain, Role};

/// The rebuildable ceiling; the whole fixture corpus is 15 KB, so it never bites.
const BUDGET: usize = 1 << 20;

pub const GEN: &str = include_str!("fixtures/sous/GEN.usfm");
pub const GEN_EDITED: &str = include_str!("fixtures/sous/GEN-edited.usfm");
pub const RUT: &str = include_str!("fixtures/sous/RUT.usfm");
pub const JON: &str = include_str!("fixtures/sous/JON.usfm");
pub const RUT_REF: &str = include_str!("fixtures/sous/ref/RUT.usfm");
pub const JON_REF: &str = include_str!("fixtures/sous/ref/JON.usfm");

/// The declared sources, registered twice in `publications`: once cold, and
/// again after the settings turn the source-copy lane on.
const REFERENCES: [(&str, &str); 2] = [("ref/RUT.usfm", RUT_REF), ("ref/JON.usfm", JON_REF)];

pub const COLD: &[u8] = include_bytes!("goldens/sous/cold.bin");
pub const EDIT: &[u8] = include_bytes!("goldens/sous/edit.bin");
pub const KNOBS: &[u8] = include_bytes!("goldens/sous/knobs.bin");

/// The settings `knobs.bin` is published under, in one place so the wasm wall and
/// the JS script move with it.
pub fn moved_knobs() -> JudgingConfig {
    let mut config = JudgingConfig::default();
    config.channels.casing = false;
    config.sentence_start.upper_bp = 9_990;
    config.lengths.proportionality.z_short = 2.0;
    // The one lane that ships off: the settings publication is where a code-3
    // row lives, because the default publication has none by design.
    config.lengths.source_copy.enabled = true;
    config
}

/// The three publications, in order, from one resident coordinator.
fn publications() -> [Vec<u8>; 3] {
    let mut sous = Expediter::new(Brigade::default(), BUDGET);
    for (id, text) in [
        ("books/GEN.usfm", GEN),
        ("books/RUT.usfm", RUT),
        ("books/JON.usfm", JON),
    ] {
        sous.update(id, Role::Target, text).expect("a target");
    }
    for (id, text) in REFERENCES {
        sous.update_with(id, Role::Reference, Retain::ProductsOnly, text)
            .expect("a reference");
    }
    let cold = sous.publish().expect("the cold publication");

    sous.update("books/GEN.usfm", Role::Target, GEN_EDITED)
        .expect("the keystroke");
    let edit = sous.publish().expect("the edit publication");

    let moved = moved_knobs();
    sous.set_config(((), moved, moved));
    // Turning the source-copy lane on does not conjure a word lane onto a
    // reference registered without one. The publication says so out loud, and
    // the host re-sends the text — which is what a consumer has to do too
    // (`galley/src/pantry.md`).
    sous.publish().expect("the lane on, the lanes missing");
    assert_eq!(
        sous.last_wordless_references(),
        2,
        "both references were registered before the lane was on"
    );
    for (id, text) in REFERENCES {
        sous.update_with(id, Role::Reference, Retain::ProductsOnly, text)
            .expect("a reference");
    }
    let settings = sous.publish().expect("the settings publication");

    [cold, edit, settings]
}

fn goldens_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/goldens/sous")
}

#[test]
fn the_three_publications_equal_their_goldens() {
    let published = publications();
    let named: [(&str, &[u8]); 3] = [("cold", COLD), ("edit", EDIT), ("knobs", KNOBS)];

    if std::env::var_os("UPDATE_GOLDENS").is_some() {
        for ((name, _), bytes) in named.iter().zip(&published) {
            let path = goldens_dir().join(format!("{name}.bin"));
            std::fs::write(&path, bytes).expect("the goldens directory is writable");
        }
        panic!("UPDATE_GOLDENS rewrote the three goldens; rerun without it to test them");
    }

    for ((name, golden), bytes) in named.iter().zip(&published) {
        assert_eq!(
            bytes.as_slice(),
            *golden,
            "{name}.bin: the publication differs from its golden"
        );
    }
    assert_ne!(COLD, EDIT, "one changed word moves the publication");
    assert_ne!(EDIT, KNOBS, "moving a knob moves the publication");
}

#[test]
fn the_cold_golden_holds_a_row_of_every_wire_code_that_ships_on() {
    let snapshot = CorpusSnapshot::open(COLD).expect("cold.bin is a corpus buffer");
    let (mut lengths, mut hygiene, mut conventions, mut presence, mut copies) = (0, 0, 0, 0, 0);
    for index in 0..snapshot.len() {
        let book = snapshot
            .book(sous_core::BookIndex::new(index).expect("a listed book"))
            .expect("a listed book");
        for row in 0..book.len() {
            match book.at(row).expect("a readable row").kind() {
                FindingKind::LengthProportionality(_) => lengths += 1,
                FindingKind::Hygiene(_) => hygiene += 1,
                FindingKind::Convention(_) => conventions += 1,
                FindingKind::SourceCopy(_) => copies += 1,
                FindingKind::Presence(_) => presence += 1,
            }
        }
    }
    assert!(lengths > 0, "no length row: the RUT pairing went quiet");
    assert!(
        hygiene > 0,
        "no hygiene row: the NBSP in GEN 1:3 went quiet"
    );
    assert!(
        conventions > 0,
        "no convention row: the glyph lanes went quiet"
    );
    assert!(
        presence > 0,
        "no presence row: ref/RUT 2:11 found a target counterpart"
    );
    assert_eq!(copies, 0, "the source-copy lane ships off");
    assert_eq!(
        snapshot
            .projects()
            .expect("a readable project section")
            .iter()
            .map(|project| project.key)
            .collect::<Vec<_>>(),
        [
            sous_core::ProjectKey::MixedQuotes {
                group: sous_core::QuoteGroup::Single,
                placement: sous_core::QuotePlacement::Inside,
            },
            sous_core::ProjectKey::NumberShapes { digits: 4 },
        ],
        "GEN's two straight apostrophes among the curly ones, or its 5000, went quiet"
    );
}

/// The lane the defaults leave off: the settings publication turns it on, so
/// wire code 3 is published somewhere the wall and the JS reader both see.
#[test]
fn the_knobs_golden_holds_the_source_copy_rows() {
    let snapshot = CorpusSnapshot::open(KNOBS).expect("knobs.bin is a corpus buffer");
    let mut copies = 0;
    for index in 0..snapshot.len() {
        let book = snapshot
            .book(sous_core::BookIndex::new(index).expect("a listed book"))
            .expect("a listed book");
        for row in 0..book.len() {
            if matches!(
                book.at(row).expect("a readable row").kind(),
                FindingKind::SourceCopy(_)
            ) {
                copies += 1;
            }
        }
    }
    assert!(
        copies > 0,
        "no source-copy row: RUT stopped sharing runs with ref/RUT"
    );
}

/// The settings golden earns its name: the casing channel is off in it, so no row
/// may resolve to a `Casing` pattern.
#[test]
fn the_knobs_golden_publishes_no_casing_row() {
    let cold = CorpusSnapshot::open(COLD).expect("cold.bin is a corpus buffer");
    let settings = CorpusSnapshot::open(KNOBS).expect("knobs.bin is a corpus buffer");
    let casing = |snapshot: &CorpusSnapshot<'_>| {
        snapshot
            .patterns()
            .expect("a readable pattern table")
            .iter()
            .filter(|pattern| pattern.channel == sous_core::Channel::Casing)
            .count()
    };
    assert_eq!(casing(&cold), 1, "the fixture's one casing pattern");
    assert_eq!(
        casing(&settings),
        0,
        "casing is off in the settings publication"
    );
}

/// The judge names each pattern once. A resident host resolves a cached row's
/// content — glyph, channel, key — back to a table position, so a table that
/// held one identity twice would replay one book's rows under another's index
/// with nothing to notice.
#[test]
fn no_published_table_names_one_pattern_twice() {
    for (name, buffer) in [("cold", COLD), ("edit", EDIT), ("knobs", KNOBS)] {
        let snapshot = CorpusSnapshot::open(buffer).expect("a corpus buffer");
        let patterns = snapshot.patterns().expect("a readable pattern table");
        assert!(!patterns.is_empty(), "{name}.bin publishes a table");
        let mut seen = rustc_hash::FxHashSet::default();
        for pattern in &patterns {
            assert!(
                seen.insert((pattern.glyph, pattern.channel, pattern.key)),
                "{name}.bin names {:?} {:?} twice",
                pattern.channel,
                pattern.key
            );
        }
    }
}

/// A reference that keeps its text keeps the projection with it, and the
/// pinned tier counts both — which is what the pin below stays still for.
#[test]
fn a_reference_with_text_costs_more_than_a_lengths_only_one() {
    let resident = |retain| {
        let mut sous = Expediter::new(Brigade::default(), BUDGET);
        sous.update_with("ref/RUT.usfm", Role::Reference, retain, RUT_REF)
            .expect("a reference");
        sous.resident_bytes()
    };
    let lengths = resident(Retain::ProductsOnly);
    let kept = resident(Retain::Text);
    assert!(
        kept > lengths + RUT_REF.len(),
        "the text is {} bytes and the projection rides with it: {kept} vs {lengths}",
        RUT_REF.len()
    );
}

/// The residency pin: the same three publications, with what the caches hold
/// after each one written down. A refactor that moves a byte between owners
/// moves this number, so "nothing observable changed" is a comparison and not
/// a claim.
#[test]
fn resident_bytes_is_pinned_across_the_three_publications() {
    let mut sous = Expediter::new(Brigade::default(), BUDGET);
    for (id, text) in [
        ("books/GEN.usfm", GEN),
        ("books/RUT.usfm", RUT),
        ("books/JON.usfm", JON),
    ] {
        sous.update(id, Role::Target, text).expect("a target");
    }
    for (id, text) in REFERENCES {
        sous.update_with(id, Role::Reference, Retain::ProductsOnly, text)
            .expect("a reference");
    }
    sous.publish().expect("the cold publication");
    let cold = sous.resident_bytes();

    sous.update("books/GEN.usfm", Role::Target, GEN_EDITED)
        .expect("the keystroke");
    sous.publish().expect("the edit publication");
    let edit = sous.resident_bytes();

    let moved = moved_knobs();
    sous.set_config(((), moved, moved));
    sous.publish().expect("the lane on, the lanes missing");
    for (id, text) in REFERENCES {
        sous.update_with(id, Role::Reference, Retain::ProductsOnly, text)
            .expect("a reference");
    }
    sous.publish().expect("the settings publication");
    let settings = sous.resident_bytes();

    assert_eq!(
        [cold, edit, settings],
        [105_146, 113_200, 120_292],
        "resident bytes moved: cold, edit, settings"
    );
}
