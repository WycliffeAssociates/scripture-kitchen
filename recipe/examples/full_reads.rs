//! ```text
//! cargo run --release -p recipe --example full_reads -- target/recipe/ot.full.recipe
//!   ot.full.recipe: open 9.1 ms; get 8,566,398 cells 61.2 ms (7.1 ns a cell); verse_text 23,213 verses 48.0 ms
//! ```

use std::time::Instant;

use recipe::{Field, Recipe};

fn main() {
    let path = std::env::args().nth(1).expect("a full pack path");
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let start = Instant::now();
    let pack = Recipe::open(&bytes).unwrap();
    let opened = start.elapsed();
    let full = pack.full().expect("a full pack");
    let fields: Vec<Field> = full.fields().filter_map(Field::from_name).collect();
    let tokens = pack.meta().tokens as u32;
    let start = Instant::now();
    let mut bytes_read = 0usize;
    for t in 0..tokens {
        for field in &fields {
            bytes_read += full.get(t, *field).map_or(0, str::len);
        }
    }
    let got = start.elapsed();
    let cells = tokens as usize * fields.len();
    let start = Instant::now();
    let mut verses = 0;
    for verse in pack.verse_ids() {
        bytes_read += full.verse_text(verse).map_or(0, |t| t.len());
        verses += 1;
    }
    let rendered = start.elapsed();
    println!(
        "{path}: open {:.1} ms; get {cells} cells {:.1} ms ({:.1} ns a cell); verse_text {verses} verses {:.1} ms; {bytes_read} bytes",
        opened.as_secs_f64() * 1e3,
        got.as_secs_f64() * 1e3,
        got.as_secs_f64() * 1e9 / cells as f64,
        rendered.as_secs_f64() * 1e3,
    );
}
