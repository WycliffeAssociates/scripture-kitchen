//! A general setting moves only the findings of the checks `general_reads`
//! lists for it, so `settingsOf` cannot silently leave one out.
//!
//! ```text
//! every channel on, en_ulb + two refs   → findings by check
//! support_floor 1, 2, 40                → only ExactNeighbor … SentenceSpacing may move
//! word_support_floor 1, 2, 400          → only Casing and LetterRun may move
//! ```
//!
//! Instrument: VOLUME, `testData/exampleCorpora/en_ulb`, republished under
//! each setting from one resident handle.

use std::collections::BTreeMap;

use sous_core::{Brigade, CorpusSnapshot, FindingKind, JudgingConfig, finding_codes};
use usfm_galley::sous::Expediter;
use usfm_galley::sous::settings::{SousSettings, general_reads};
use usfm_galley::{Retain, Role};

const REFERENCES: [(&str, &str); 2] = [
    ("ref/RUT.usfm", include_str!("fixtures/sous/ref/RUT.usfm")),
    ("ref/JON.usfm", include_str!("fixtures/sous/ref/JON.usfm")),
];

fn every_check_on() -> JudgingConfig {
    let mut config = JudgingConfig::default();
    let mut settings = SousSettings::from(&config);
    settings.pooled_neighbor = true;
    settings.word_length = true;
    settings.doubled_separated = true;
    settings.source_copy = true;
    settings.apply(&mut config);
    config
}

fn resident() -> Expediter<Brigade> {
    let dir = format!(
        "{}/../testData/exampleCorpora/en_ulb",
        env!("CARGO_MANIFEST_DIR")
    );
    let mut paths: Vec<_> = std::fs::read_dir(&dir)
        .unwrap_or_else(|error| panic!("{dir}: {error}"))
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "usfm")
        })
        .collect();
    paths.sort();
    assert_eq!(paths.len(), 66, "{dir} is a whole-Bible corpus");
    let mut sous = Expediter::new(Brigade::default(), 1 << 30);
    for path in &paths {
        let text = std::fs::read_to_string(path).unwrap();
        sous.update(path.to_string_lossy().into_owned(), Role::Target, &text)
            .expect("a target");
    }
    for (id, text) in REFERENCES {
        sous.update_with(id, Role::Reference, Retain::ProductsOnly, text)
            .expect("a reference");
    }
    sous
}

/// Each check's findings, by its name; codes with no check are left out.
fn by_check(
    sous: &mut Expediter<Brigade>,
    config: JudgingConfig,
) -> BTreeMap<&'static str, Vec<String>> {
    sous.set_config(((), config, config));
    let bytes = sous.publish().expect("a publication");
    let snapshot = CorpusSnapshot::open(&bytes).expect("a corpus buffer");
    let codes = finding_codes();
    let check_of = |code: String| {
        codes
            .iter()
            .find(|c| c.code == code)
            .and_then(|c| c.check)
            .map(|check| check.name())
    };
    let mut out: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
    for pattern in snapshot.patterns().expect("a pattern table") {
        out.entry(pattern.channel.name())
            .or_default()
            .push(format!("{pattern:?}"));
    }
    for index in 0..snapshot.len() {
        let book = snapshot
            .book(sous_core::BookIndex::new(index).expect("a listed book"))
            .expect("a listed book");
        for row in 0..book.len() {
            let finding = book.at(row).expect("a readable row");
            let check = match finding.kind() {
                FindingKind::Hygiene(hygiene) => {
                    check_of(format!("hygiene.{}", hygiene.class().name()))
                }
                FindingKind::Presence(_) => Some("Presence"),
                FindingKind::SourceCopy(_) => Some("SourceCopy"),
                FindingKind::LengthProportionality(_) => Some("LengthProportionality"),
                FindingKind::Convention(_) => None,
            };
            if let Some(check) = check {
                out.entry(check).or_default().push(format!("{finding:?}"));
            }
        }
    }
    out
}

fn moved(key: &str, value: u32) -> JudgingConfig {
    let mut config = every_check_on();
    let mut settings = SousSettings::from(&config);
    match key {
        "support_floor" => settings.support_floor = value,
        "word_support_floor" => settings.word_support_floor = value,
        _ => unreachable!("{key} is no general setting"),
    }
    settings.apply(&mut config);
    config
}

fn readers(key: &str) -> Vec<&'static str> {
    sous_core::Check::ALL
        .into_iter()
        .filter(|check| general_reads(*check).contains(&key))
        .map(sous_core::Check::name)
        .collect()
}

#[test]
fn a_general_setting_moves_only_the_checks_that_read_it() {
    let mut sous = resident();
    let base = by_check(&mut sous, every_check_on());
    assert!(
        base.len() > 8,
        "the fixtures hold findings of most checks: {:?}",
        base.iter().map(|(k, v)| (k, v.len())).collect::<Vec<_>>()
    );
    for (key, values) in [
        ("support_floor", [1, 2, 40]),
        ("word_support_floor", [1, 2, 400]),
    ] {
        let readers = readers(key);
        let mut any = false;
        for value in values {
            let after = by_check(&mut sous, moved(key, value));
            for check in base.keys().chain(after.keys()) {
                let same = base.get(check) == after.get(check);
                any |= !same;
                assert!(
                    same || readers.contains(check),
                    "{key} = {value} moves {check}'s findings; add it to general_reads"
                );
            }
        }
        assert!(
            any,
            "moving {key} moved nothing; the fixtures no longer test it"
        );
    }
}
