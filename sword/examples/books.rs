//! `cargo run -p sword --example books -- <root> <module> <out-dir>`: a module's books as
//! `.usfm` files, a book's second text as `<code>.2.usfm`, and onion's diagnostics on them.

use std::collections::BTreeMap;
use std::error::Error;
use std::path::Path;

use sword::{Module, Side};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [root, name, out] = args.as_slice() else {
        return Err("usage: books <root> <module> <out-dir>".into());
    };
    let module = Module::open(Path::new(root), name)?;
    std::fs::create_dir_all(out)?;
    let (mut books, mut found) = (0, BTreeMap::new());
    for side in [Side::Ot, Side::Nt] {
        for book in module.testament(side)?.books(name, |_, _| None) {
            let second = if book.text == 2 { ".2" } else { "" };
            let file = format!("{}{second}.usfm", book.code);
            let tokens = usfm_onion::lex(&book.usfm);
            let cst = usfm_onion::cst::build(&tokens);
            let report = usfm_onion::lint::lint(book.usfm.as_bytes(), &tokens, &cst);
            for observation in &report.observations {
                *found.entry(observation.code.row().name).or_insert(0) += 1;
            }
            books += 1;
            std::fs::write(Path::new(out).join(file), book.usfm)?;
        }
    }
    println!("{books} books, {} diagnostics", found.values().sum::<i32>());
    for (code, count) in found {
        println!("{count:6} {code}");
    }
    Ok(())
}
