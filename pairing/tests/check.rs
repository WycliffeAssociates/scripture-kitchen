//! The check's contract on the planted text: the same findings, stems,
//! pieces and coverage list on every target.

mod synth;

/// The second line `examples/digest.rs` prints natively and under
/// wasm32-wasip1 (Node's WASI). A change here is a change in findings, stems,
/// pieces or the coverage list: say why in the commit.
#[test]
fn findings_are_the_same_bits_on_every_target() {
    assert_eq!(format!("{:016x}", synth::check_digest()), "5e73797699168b9e");
}
