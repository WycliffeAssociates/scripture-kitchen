//! Builds the fast loop on the planted test text, applies 40 saves, and
//! prints a 64-bit digest of every link and confidence bit (default options,
//! then `Opts::model2_posterior()`), then one of the check's findings, stems
//! and pieces on the second loop's links. Run natively and under
//! wasm32 (WASI); the outputs must match.
//!
//! ```text
//! cargo run --release -p pairing --example digest
//! cargo build --release -p pairing --example digest --target wasm32-wasip1
//!   node --no-warnings -e '…WASI…' target/wasm32-wasip1/release/examples/digest.wasm
//! ```

#[path = "../tests/synth/mod.rs"]
mod synth;

fn main() {
    println!("{:016x}", synth::digest());
    println!("{:016x}", synth::digest_model2_posterior());
    println!("{:016x}", synth::check_digest());
}
