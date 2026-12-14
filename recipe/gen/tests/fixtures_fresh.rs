//! The committed fixture packs are what recipe-gen builds now; run `cargo run -p
//! recipe-gen` to rebuild them.

use std::path::Path;
use std::process::Command;

use recipe::{Field, Recipe};
use unicode_normalization::UnicodeNormalization;

#[test]
fn committed_fixture_packs_match_a_fresh_build() {
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("recipe-fixtures");
    let status = Command::new(env!("CARGO_BIN_EXE_recipe-gen"))
        .arg("fixtures")
        .arg(&out)
        .status()
        .unwrap();
    assert!(status.success());
    let committed = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures");
    for name in ["nt.recipe", "ot.recipe", "nt.full.recipe", "ot.full.recipe"] {
        let fresh = std::fs::read(out.join(name)).unwrap();
        let kept = std::fs::read(committed.join(name)).unwrap();
        assert!(
            fresh == kept,
            "fixtures/{name} is stale: run `cargo run -p recipe-gen`"
        );
    }
}

#[test]
fn fetch_sh_reads_every_source() {
    let toml = include_str!("../../data/sources.toml");
    for key in ["macula-greek", "macula-hebrew", "tipnr"] {
        let at = toml.find(&format!("[{key}]")).unwrap();
        let section = toml[at..].split("\n[").next().unwrap();
        for field in [
            "url = ",
            "file = ",
            "sha256 = ",
            "attribution = ",
            "commit = ",
        ] {
            assert!(section.contains(field), "[{key}] has no {field}");
        }
    }
    let manifests = [
        (
            "macula-greek-lowfat",
            include_str!("../../data/lowfat-greek.sha256"),
            27,
        ),
        (
            "macula-hebrew-lowfat",
            include_str!("../../data/lowfat-hebrew.sha256"),
            929,
        ),
    ];
    for (key, manifest, files) in manifests {
        let at = toml.find(&format!("[{key}]")).unwrap();
        let section = toml[at..].split("\n[").next().unwrap();
        for field in [
            "base = ",
            "dir = ",
            "manifest = ",
            "attribution = ",
            "commit = ",
        ] {
            assert!(section.contains(field), "[{key}] has no {field}");
        }
        assert_eq!(manifest.lines().count(), files, "{key}");
        assert!(
            manifest
                .lines()
                .all(|l| l.len() > 66 && l.as_bytes()[64] == b' ')
        );
    }
}

#[test]
fn every_full_fixture_cell_is_its_tsv_value_in_nfc() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures");
    for (tsv, pack) in [
        ("macula-greek.tsv", "nt.full.recipe"),
        ("macula-hebrew.tsv", "ot.full.recipe"),
    ] {
        let text = std::fs::read_to_string(fixtures.join(tsv)).unwrap();
        let bytes = std::fs::read(fixtures.join(pack)).unwrap();
        let full = Recipe::open(&bytes).unwrap().full().unwrap();
        let mut lines = text.lines();
        let head: Vec<&str> = lines.next().unwrap().split('\t').collect();
        let mut cells = 0;
        for (t, line) in lines.enumerate() {
            let row: Vec<&str> = line.split('\t').collect();
            for (at, name) in head.iter().enumerate() {
                let Some(field) = Field::from_name(name) else {
                    continue;
                };
                let want: String = row.get(at).copied().unwrap_or("").nfc().collect();
                assert_eq!(
                    full.get(t as u32, field),
                    Some(want.as_str()),
                    "{pack} {t} {name}"
                );
                cells += 1;
            }
        }
        assert!(cells > 1000, "{pack}: {cells} cells");
    }
}
