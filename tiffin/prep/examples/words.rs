//! ```text
//! cargo run --release -p tiffin-prep --example words -- DATA "JHN 3:16; GEN 1:1"
//! JHN 3:16  God  Θεὸς  θεός  G2316  Gr,N,,,,,NMS,  God  kt/god
//! ```

use std::path::PathBuf;
use tiffin::{Container, Shelf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let root = PathBuf::from(args.next().expect("words DATA REFS"));
    let refs = args.next().expect("words DATA REFS");
    let mut shelf = Shelf::new();
    for (id, dir) in [
        ("en_ult", "en_ult"),
        ("ugnt", "el-x-koine_ugnt"),
        ("uhb", "hbo_uhb"),
    ] {
        let source = Container::read(&root.join(dir))?;
        shelf.add(id, &source, &source.sha256())?;
    }
    for (id, dir) in [
        ("ubs_gnt", "ubs/greek"),
        ("ubs_hb", "ubs/hebrew"),
        ("en_tw", "en_tw"),
        ("en_twl", "en_twl"),
    ] {
        let source = Container::read(&root.join(dir))?;
        let prepared = tiffin_prep::prepare(&source)?;
        shelf.add_notes(id, &prepared.notes, &source.sha256())?;
    }
    let bible = shelf.bible("en_ult")?;
    let links = shelf.notes("en_twl")?;
    let articles = shelf.notes("en_tw")?;
    for r in reference::parse(&refs).map_err(tiffin::Error::Reference)? {
        let (original, lexicon) = if mise::books::canonical_rank(r.book) < 39 {
            ("uhb", "ubs_hb")
        } else {
            ("ugnt", "ubs_gnt")
        };
        for row in bible.study_at(
            &r,
            &shelf.bible(original)?,
            &shelf.notes(lexicon)?,
            &links,
            &articles,
        )? {
            println!("{row}");
        }
    }
    Ok(())
}
