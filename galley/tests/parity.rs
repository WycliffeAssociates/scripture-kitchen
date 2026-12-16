//! `docs/parity.md` names every export of the shipped wasm packages: a new
//! door changes a `.d.ts`, and this fails until the table says so.
//!
//! ```text
//! galley/pkg-web/usfm_galley.d.ts          export function find(…)   → "find" listed
//! galley/pkg-web/usfm_galley.d.ts Galley   class Galley { find(…) }  → "find" listed
//! ```

use std::collections::BTreeSet;
use std::path::Path;

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/.."))
}

fn exported(dts: &str, class: Option<&str>) -> BTreeSet<String> {
    match class {
        None => dts
            .lines()
            .filter_map(|line| {
                let rest = line
                    .strip_prefix("export function ")
                    .or_else(|| line.strip_prefix("export class "))?;
                Some(
                    rest.split(|c: char| !c.is_alphanumeric() && c != '_')
                        .next()?
                        .to_owned(),
                )
            })
            .collect(),
        Some(class) => {
            let open = format!("export class {class} {{");
            let body = &dts[dts.find(&open).expect("the class") + open.len()..];
            let body = &body[..body.find("\n}").expect("the class closes")];
            body.lines()
                .filter_map(|line| {
                    let line = line.trim_start();
                    let name = line.split('(').next()?;
                    (line.contains('(') && name.chars().all(|c| c.is_alphanumeric() || c == '_'))
                        .then(|| name.to_owned())
                })
                .filter(|name| !name.is_empty())
                .collect()
        }
    }
}

#[test]
fn the_parity_table_lists_every_wasm_export() {
    let doc = std::fs::read_to_string(root().join("docs/parity.md")).expect("docs/parity.md");
    let pins: Vec<(&str, Option<&str>, BTreeSet<String>)> = doc
        .split("```text\n")
        .skip(1)
        .filter_map(|block| {
            let block = block.split("```").next()?;
            let mut lines = block.lines();
            let mut head = lines.next()?.split_whitespace();
            let path = head.next()?;
            let class = head.next();
            let names = lines
                .flat_map(str::split_whitespace)
                .map(str::to_owned)
                .collect();
            Some((path, class, names))
        })
        .collect();
    assert_eq!(pins.len(), 6, "{pins:?}");
    for (path, class, listed) in pins {
        let dts = std::fs::read_to_string(root().join(path)).expect(path);
        let shipped = exported(&dts, class);
        assert_eq!(
            shipped, listed,
            "{path} {class:?}: shipped vs docs/parity.md"
        );
    }
}
