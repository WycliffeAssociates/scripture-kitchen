//! A general setting moves only the findings of codes whose `settingsOf`
//! lists it, so it cannot silently leave one out.
//!
//! ```text
//! every channel on, en_ulb + two refs   → findings and patterns by code
//! support_floor 1, 2, 40                → only codes opening support_floor may move
//! word_support_floor 1, 2, 400          → only convention.Casing and .LetterRun may move
//! ```
//!
//! Instrument: VOLUME, `testData/exampleCorpora/en_ulb`, republished under
//! each setting from one resident handle.

use std::collections::BTreeMap;

use sous_core::{Brigade, CorpusSnapshot, FindingKind, JudgingConfig, finding_codes};
use usfm_galley::sous::Expediter;
use usfm_galley::sous::settings::{SousSettings, settings_of_code};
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

/// Every finding and pattern, by its code. A convention row is its place and
/// its pattern, not the pattern's index, which moves when another row does.
fn by_code(sous: &mut Expediter<Brigade>, config: JudgingConfig) -> BTreeMap<String, Vec<String>> {
    sous.set_config(((), config, config));
    let bytes = sous.publish().expect("a publication");
    let snapshot = CorpusSnapshot::open(&bytes).expect("a corpus buffer");
    let patterns = snapshot.patterns().expect("a pattern table");
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for pattern in &patterns {
        out.entry(format!("convention.{}", pattern.channel.name()))
            .or_default()
            .push(format!("{pattern:?}"));
    }
    for index in 0..snapshot.len() {
        let book = snapshot
            .book(sous_core::BookIndex::new(index).expect("a listed book"))
            .expect("a listed book");
        for row in 0..book.len() {
            let finding = book.at(row).expect("a readable row");
            let place = (index, finding.from(), finding.to());
            let (code, row) = match finding.kind() {
                FindingKind::Hygiene(hygiene) => (
                    format!("hygiene.{}", hygiene.class().name()),
                    format!("{finding:?}"),
                ),
                FindingKind::Presence(presence) => (
                    format!("presence.{}", presence.kind().name()),
                    format!("{finding:?}"),
                ),
                FindingKind::SourceCopy(_) => ("sourceCopy".to_owned(), format!("{finding:?}")),
                FindingKind::LengthProportionality(_) => {
                    ("lengthProportionality".to_owned(), format!("{finding:?}"))
                }
                FindingKind::Convention(convention) => {
                    let pattern = &patterns[usize::from(convention.pattern().get())];
                    (
                        format!("convention.{}", pattern.channel.name()),
                        format!("{place:?} {pattern:?}"),
                    )
                }
            };
            out.entry(code).or_default().push(row);
        }
    }
    let codes: Vec<String> = finding_codes().into_iter().map(|code| code.code).collect();
    for code in out.keys() {
        assert!(codes.contains(code), "{code} is no finding code");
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

fn readers(key: &str) -> Vec<String> {
    finding_codes()
        .into_iter()
        .filter(|code| settings_of_code(code).contains(&key))
        .map(|code| code.code)
        .collect()
}

#[test]
fn a_general_setting_moves_only_the_codes_that_open_it() {
    let mut sous = resident();
    let base = by_code(&mut sous, every_check_on());
    assert!(
        base.len() > 12,
        "the corpus holds findings of most codes: {:?}",
        base.iter().map(|(k, v)| (k, v.len())).collect::<Vec<_>>()
    );
    for (key, values) in [
        ("support_floor", [1, 2, 40]),
        ("word_support_floor", [1, 2, 400]),
    ] {
        let readers = readers(key);
        let mut any = false;
        for value in values {
            let after = by_code(&mut sous, moved(key, value));
            for code in base.keys().chain(after.keys()) {
                let same = base.get(code) == after.get(code);
                any |= !same;
                assert!(
                    same || readers.contains(code),
                    "{key} = {value} moves {code}'s findings; settingsOf({code}) must open it"
                );
            }
        }
        assert!(
            any,
            "moving {key} moved nothing; the fixtures no longer test it"
        );
    }
}
