//! `cargo run -p sword --example books -- <root> <module> <out-dir>`: a module's books as
//! `.usfm` files, a book's second text as `<code>.2.usfm`.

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
    for side in [Side::Ot, Side::Nt] {
        for book in module.testament(side)?.books(name, |_, _| None) {
            let second = if book.text == 2 { ".2" } else { "" };
            let file = format!("{}{second}.usfm", book.code);
            std::fs::write(Path::new(out).join(file), book.usfm)?;
        }
    }
    Ok(())
}
