//! ```text
//! cargo run --release -p recipe --example check_published -- target/recipe recipe
//!   ok nt.recipe  https://github.com/WycliffeAssociates/scripture-kitchen/releases/download/original-recipe-v1/nt.recipe
//!   …
//!   ok NOTICE     …
//! ```
//!
//! Every file `data/published.toml` names, found in the first directory that has it and checked
//! with `PublishedFile::check`, as a consumer checks a download.

use std::path::Path;

use recipe::published;

fn main() {
    let dirs: Vec<String> = std::env::args().skip(1).collect();
    let mut failed = false;
    for file in &published().files {
        let Some(path) = dirs
            .iter()
            .map(|dir| Path::new(dir).join(file.name))
            .find(|path| path.is_file())
        else {
            println!("missing {}", file.name);
            failed = true;
            continue;
        };
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        match file.check(&bytes) {
            Ok(()) => println!("ok {}  {}", file.name, file.url()),
            Err(error) => {
                println!("{}: {error}", file.name);
                failed = true;
            }
        }
    }
    if failed {
        std::process::exit(1);
    }
}
