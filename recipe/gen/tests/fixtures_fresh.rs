//! The committed fixture packs are what recipe-gen builds now; run `cargo run -p
//! recipe-gen` to rebuild them.

use std::path::Path;
use std::process::Command;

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
    for name in ["nt.recipe", "ot.recipe"] {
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
}
