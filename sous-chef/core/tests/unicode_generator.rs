//! The generated Unicode tables are committed artifacts: a fresh run of
//! `gen-unicode` must reproduce them byte for byte.

use std::path::PathBuf;
use std::process::Command;

#[test]
fn a_second_generator_run_reproduces_the_committed_tables() {
    let scratch = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let table = scratch.join("regenerated-table.rs");
    let pools = scratch.join("regenerated-pools.rs");
    let kinds = scratch.join("regenerated-sous-unicode.ts");
    let names = scratch.join("regenerated-sous-unicode-names.ts");
    let messages = scratch.join("regenerated-message-tables.rs");
    let status = Command::new(env!("CARGO_BIN_EXE_gen-unicode"))
        .arg(&table)
        .arg(&pools)
        .arg(&kinds)
        .arg(&names)
        .arg(&messages)
        .status()
        .expect("the generator binary runs");
    assert!(status.success(), "gen-unicode exited with {status}");

    // The class table's home is `mise`; the pools stay with the rules that
    // read them; the message kinds and names ship in galley's package and
    // again beside the Rust message layer.
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    assert_reproduces(&table, &manifest.join("../../mise/src/unicode/table.rs"));
    assert_reproduces(&pools, &manifest.join("src/unicode/pools.rs"));
    assert_reproduces(&kinds, &manifest.join("../../galley/sous-unicode.ts"));
    assert_reproduces(&names, &manifest.join("../../galley/sous-unicode-names.ts"));
    assert_reproduces(&messages, &manifest.join("src/messages/tables.rs"));
}

#[test]
fn a_second_lemma_generator_run_reproduces_the_committed_table() {
    let table = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("regenerated-lemma-table.rs");
    let status = Command::new(env!("CARGO_BIN_EXE_gen-lemma"))
        .arg(&table)
        .status()
        .expect("the generator binary runs");
    assert!(status.success(), "gen-lemma exited with {status}");
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    assert_reproduced_by(
        &table,
        &manifest.join("../../mise/src/lemma/table.rs"),
        "gen-lemma",
    );
}

fn assert_reproduces(regenerated: &PathBuf, committed: &PathBuf) {
    assert_reproduced_by(regenerated, committed, "gen-unicode");
}

fn assert_reproduced_by(regenerated: &PathBuf, committed: &PathBuf, bin: &str) {
    let fresh = std::fs::read(regenerated).expect("the generator wrote its output");
    let held = std::fs::read(committed).unwrap_or_else(|error| {
        panic!("committed {} must be present: {error}", committed.display())
    });
    assert_eq!(
        fresh.len(),
        held.len(),
        "regenerated {} is {} bytes, committed is {}; run \
         `cargo run -p sous-core --bin {bin}`",
        committed.display(),
        fresh.len(),
        held.len(),
    );
    assert_eq!(
        fresh.iter().zip(&held).position(|(a, b)| a != b),
        None,
        "regenerated {} diverges; run `cargo run -p sous-core --bin {bin}`",
        committed.display(),
    );
}
