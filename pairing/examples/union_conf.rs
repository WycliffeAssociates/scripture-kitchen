//! The cold aligner's union with three confidences, for the kitchen's check
//! (which counts a link toward a rendering only at `min_conf` 0.7): the larger
//! of the forward and reverse posterior (what `Cold::union` and the fast
//! loop's union fills carry), their product, and none (every link 1). Input
//! as for `parity_hmm`; output in the lab's Pharaoh form, `i-j:conf`.
//!
//! ```text
//! cargo run --release -p pairing --example union_conf -- bsb.fa /tmp/bsb
//!   → /tmp/bsb-union-{max,prod,none}.align
//! ```

use pairing::extract::best_union;
use pairing::fastloop::model2_gdfa;
use pairing::hmm::{self, HmmOpts, Links};
use pairing::Opts;
use rustc_hash::FxHashMap;
use std::fmt::Write as _;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (fa, stem) = (&args[1], &args[2]);
    let raw = std::fs::read_to_string(fa).expect("read");
    let (mut sv, mut tv): (FxHashMap<String, u32>, FxHashMap<String, u32>) = Default::default();
    let mut verses: Vec<(Vec<u32>, Vec<u32>)> = Vec::new();
    for line in raw.lines() {
        let (a, b) = line.split_once("|||").expect("|||");
        let id = |v: &mut FxHashMap<String, u32>, w: &str| {
            let n = v.len() as u32 + 1;
            *v.entry(w.to_owned()).or_insert(n)
        };
        verses.push((a.split_whitespace().map(|w| id(&mut sv, w)).collect(), b.split_whitespace().map(|w| id(&mut tv, w)).collect()));
    }
    let start = model2_gdfa(&verses, tv.len() + 1, &Opts::default());
    // As `hmm::cold` trains: one pass more than a state's own.
    let o = HmmOpts::best();
    let o = HmmOpts { iters: o.iters + 1, ..o };
    let fp: Vec<(&[u32], &[u32])> = verses.iter().map(|(s, t)| (s.as_slice(), t.as_slice())).collect();
    let rp: Vec<(&[u32], &[u32])> = verses.iter().map(|(s, t)| (t.as_slice(), s.as_slice())).collect();
    let sr: Links = start.iter().map(|v| v.iter().map(|&(i, j)| (j, i)).collect()).collect();
    let fwd = hmm::train(&fp, &o, Some(&start));
    let rev = hmm::train(&rp, &o, Some(&sr));
    let (mut max, mut prod, mut none) = (String::new(), String::new(), String::new());
    for (s, t) in &verses {
        let (m, n) = (s.len(), t.len());
        let (pf, nf) = fwd.posterior(s, t);
        let (pr, nr) = rev.posterior(t, s);
        let u = best_union(&pf, &nf, &pr, &nr, m, n);
        let line = |f: &dyn Fn(u32, u32, f32) -> String| u.iter().map(|&(i, j, c)| f(i, j, c)).collect::<Vec<_>>().join(" ");
        let _ = writeln!(max, "{}", line(&|i, j, c| format!("{i}-{j}:{c:.4}")));
        let _ = writeln!(
            prod,
            "{}",
            line(&|i, j, _| format!("{i}-{j}:{:.4}", pf[i as usize * n + j as usize] * pr[j as usize * m + i as usize]))
        );
        let _ = writeln!(none, "{}", line(&|i, j, _| format!("{i}-{j}")));
    }
    for (name, s) in [("max", max), ("prod", prod), ("none", none)] {
        std::fs::write(format!("{stem}-union-{name}.align"), s).expect("write");
    }
    println!("{} verses", verses.len());
}
