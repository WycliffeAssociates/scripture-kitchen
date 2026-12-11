//! Word alignment's fast loop: links between a translation's words and its
//! source's, kept current on every save without a GPU, and the consistency
//! check that reads them.
//!
//! ```text
//! let mut fl = FastLoop::build(&inputs, Opts::default());   the HMM with fertility and annealing, from Model 2's gdfa links where nothing is pinned
//! let mut fl = FastLoop::build(&inputs, Opts::model2_posterior());   the earlier recipe: Model 2's posterior links, the plain HMM
//! hmm::cold(&verses, &HmmOpts::best(), &start).union         the same HMM cold, as a one-shot aligner
//! fl.update(&input)   → Saved { carried, filled, dropped_vetted }     2–8 ms a save on an NT
//! fl.unit(key)        → Unit { words, spans, links: [Link { source, target, conf, origin }] }
//! stems::find(…), Unigram::train(…), Affixes::learn(…)     a lemma's letter stem, word pieces
//! check(&verses, &inputs, &CheckOpts::default())  → [NearMiss | Missing | Name]   0.1–0.2 s on an NT
//! ```
//!
//! The trained aligner's server pass and the team's vetted links arrive as
//! pinned links and stay verbatim; the HMM fills only the words an edit
//! introduced. Target words are `words/1` (`mise::words`), folded. Source
//! words are opaque lemma ids. Deterministic: native and wasm32 builds give
//! the same links, because sums never run in hash-map order and `exp`/`ln`/
//! `pow` are [`num`]'s own.

pub mod check;
pub mod coverage;
pub mod extract;
pub mod fastloop;
pub mod hmm;
pub mod ibm;
pub mod num;
pub mod segment;
pub mod spelling;
pub mod stems;
pub mod sym;

pub use check::{Carry, CheckOpts, Finding, Inputs, Verse, check};
pub use coverage::{CoverageOpts, Covered, coverage};
pub use fastloop::{FastLoop, Fill, Link, Opts, Origin, Pin, Saved, SourceWord, Start, Unit, UnitInput};
pub use hmm::{Cold, HmmOpts, HmmState};
