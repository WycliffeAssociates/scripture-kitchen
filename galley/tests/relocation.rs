//! Instrument: VOLUME. Which books a keystroke rescans for sites, over the
//! committed 66-book en_ulb.
//!
//! A row that enters or leaves the pattern table moves every book's firing
//! set read, and each book then rescans only if its own counts hold part of
//! a row's numerator. "and1" in Genesis is a digit after a letter, a new
//! placement row on the pooled digit key every book with a number holds;
//! before firing read the book's own count, 25 books rescanned for it.

use sous_core::Brigade;
use usfm_galley::Role;
use usfm_galley::sous::Expediter;

fn en_ulb() -> Vec<(String, String)> {
    let dir = format!(
        "{}/../testData/exampleCorpora/en_ulb",
        env!("CARGO_MANIFEST_DIR")
    );
    let mut paths: Vec<_> = std::fs::read_dir(&dir)
        .unwrap_or_else(|error| panic!("{dir}: {error}"))
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "usfm")
        })
        .collect();
    paths.sort();
    let books: Vec<_> = paths
        .iter()
        .map(|path| {
            (
                path.file_name().unwrap().to_string_lossy().into_owned(),
                std::fs::read_to_string(path).unwrap(),
            )
        })
        .collect();
    assert_eq!(books.len(), 66, "{dir} is a whole-Bible corpus");
    books
}

fn registered(books: &[(String, String)]) -> Expediter<Brigade> {
    let mut sous = Expediter::new(Brigade::default(), 64 << 20);
    for (id, text) in books {
        sous.update(id.as_str(), Role::Target, text).unwrap();
    }
    sous
}

#[test]
fn a_new_row_rescans_only_the_books_that_count_it() {
    let mut books = en_ulb();
    let mut sous = registered(&books);
    sous.publish().unwrap();

    books[0].1 = books[0].1.replacen("\\v 3 ", "\\v 3 and1 ", 1);
    sous.update(books[0].0.as_str(), Role::Target, &books[0].1)
        .unwrap();
    let published = sous.publish().unwrap();
    assert_eq!(
        sous.last_firing_walks(),
        66,
        "the table moved, so every set is read"
    );
    assert_eq!(
        sous.last_located(),
        1,
        "and only Genesis counts the new row"
    );
    assert_eq!(
        published,
        registered(&books).publish().unwrap(),
        "and the bytes are the cold ones"
    );
}
