//! The data release manifest, `data/published.toml`, and the sha256 that checks it.

use recipe::layout::SCHEMA;
use recipe::{CheckError, published, sha256};

#[test]
fn sha256_gives_the_fips_vectors() {
    assert_eq!(
        sha256(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
    assert_eq!(
        sha256(&vec![b'a'; 1_000_000]),
        "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
    );
    for len in [55, 56, 63, 64, 65, 119, 120] {
        assert_eq!(sha256(&vec![0; len]).len(), 64);
    }
}

#[test]
fn the_manifest_names_this_readers_schema_and_every_file() {
    let release = published();
    assert!(
        release.tag.starts_with("original-recipe-v"),
        "{}",
        release.tag
    );
    assert_eq!(release.schema, SCHEMA);
    let names: Vec<&str> = release.files.iter().map(|file| file.name).collect();
    assert_eq!(
        names,
        [
            "nt.recipe",
            "ot.recipe",
            "nt.full.recipe",
            "ot.full.recipe",
            "NOTICE"
        ]
    );
    for file in &release.files {
        assert_eq!(file.sha256.len(), 64, "{}", file.name);
        assert!(
            file.sha256
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        );
    }
    let base = format!(
        "https://github.com/WycliffeAssociates/scripture-kitchen/releases/download/{}",
        release.tag
    );
    for file in &release.files {
        let zipped = file.name.ends_with(".recipe");
        assert_eq!(file.gz.is_some(), zipped, "{}", file.name);
        if let Some(gz) = file.gz {
            assert_eq!(gz.sha256.len(), 64, "{}", file.name);
            assert!(gz.bytes < file.bytes, "{}", file.name);
        }
    }
    assert_eq!(
        release.file("nt.full.recipe").unwrap().url(),
        format!("{base}/nt.full.recipe.gz")
    );
    assert_eq!(
        release.file("NOTICE").unwrap().url(),
        format!("{base}/NOTICE")
    );
    assert!(release.file("nt.recipe.gz").is_none());
    let sums = release.sha256sums();
    assert_eq!(sums.lines().count(), release.files.len());
    assert!(
        sums.lines()
            .any(|line| line.ends_with("  ot.full.recipe.gz"))
    );
    assert!(sums.lines().any(|line| line.ends_with("  NOTICE")));
}

#[test]
fn the_committed_notice_is_the_one_the_release_carries() {
    let notice = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/NOTICE")).unwrap();
    let file = published().file("NOTICE").unwrap();
    assert_eq!(file.check(&notice), Ok(()));
    assert_eq!(file.check_download(&notice), Ok(()));

    let mut changed = notice.clone();
    changed[0] ^= 1;
    assert!(matches!(
        file.check(&changed),
        Err(CheckError::Sha256 { .. })
    ));
    assert_eq!(
        file.check(&notice[1..]),
        Err(CheckError::Size {
            expected: notice.len() as u64,
            actual: notice.len() as u64 - 1
        })
    );
}
