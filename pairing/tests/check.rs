//! The check's contract on the planted text: the same findings, stems and
//! pieces on every target.

mod synth;

/// The second line `examples/digest.rs` prints natively and under
/// wasm32-wasip1 (Node's WASI). A change here is a change in findings, stems
/// or pieces: say why in the commit.
#[test]
fn findings_are_the_same_bits_on_every_target() {
    assert_eq!(format!("{:016x}", synth::check_digest()), "cc1868c34b6919c7");
}
