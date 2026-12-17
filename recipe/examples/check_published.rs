//! ```text
//! cargo run --release -p recipe --example check_published -- dist
//!   ok nt.recipe.gz  https://github.com/WycliffeAssociates/scripture-kitchen/releases/download/original-recipe-v1/nt.recipe.gz
//!   …
//!   ok NOTICE  …
//! ```
//!
//! Every download `data/published.toml` names (`nt.recipe.gz`, `NOTICE`), found in the first
//! directory that has it and checked with `PublishedFile::check_download`, as a consumer checks
//! one. The unzipped packs are `recipe-gen gz`'s check.

use std::path::Path;

use recipe::published;

fn main() {
    let dirs: Vec<String> = std::env::args().skip(1).collect();
    let mut failed = false;
    for file in &published().files {
        let Some(path) = dirs
            .iter()
            .map(|dir| Path::new(dir).join(file.download_name()))
            .find(|path| path.is_file())
        else {
            println!("missing {}", file.download_name());
            failed = true;
            continue;
        };
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        match file.check_download(&bytes) {
            Ok(()) => println!("ok {}  {}", file.download_name(), file.url()),
            Err(error) => {
                println!("{}: {error}", file.download_name());
                failed = true;
            }
        }
    }
    if failed {
        std::process::exit(1);
    }
}
