//! Parity with the lab's `lab hmm-cold`: the same parallel file in fast_align
//! form (`source words ||| target words`, one verse per line, as `lab
//! hmm-cold --fa` writes it), Model 2's grow-diag-final-and links as the
//! start, the HMM with `HmmOpts::best()` both ways, each direction's best
//! links symmetrised. Also the fast loop's state built with the same options,
//! linked by union. Every file is the lab's Pharaoh form, so `cmp` decides.
//!
//! ```text
//! cargo run --release -p pairing --example parity_hmm -- rv09.fa /tmp/rv09-ours
//!   → /tmp/rv09-ours-{start,fwd,rev,union,intersect,grow-diag-final-and,state-union}.align
//! ```

use pairing::extract::{best_fwd, best_rev};
use pairing::fastloop::model2_gdfa;
use pairing::hmm::{self, HmmOpts, HmmState};
use pairing::{Opts, sym};
use rustc_hash::FxHashMap;
use std::fmt::Write as _;
use std::time::Instant;

/// One line per verse: `i-j`, or `i-j:conf` to four places below 1.
fn write(path: &str, verses: &[Vec<(u32, u32, f32)>]) {
    let mut s = String::new();
    for v in verses {
        let line: Vec<String> = v
            .iter()
            .map(|&(i, j, c)| {
                if c >= 1.0 {
                    format!("{i}-{j}")
                } else {
                    format!("{i}-{j}:{c:.4}")
                }
            })
            .collect();
        let _ = writeln!(s, "{}", line.join(" "));
    }
    std::fs::write(path, s).expect("write");
}

fn plain(v: Vec<(u32, u32)>) -> Vec<(u32, u32, f32)> {
    v.into_iter().map(|(i, j)| (i, j, 1.0)).collect()
}

fn pairs(v: &[(u32, u32, f32)]) -> Vec<(u32, u32)> {
    v.iter().map(|&(i, j, _)| (i, j)).collect()
}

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
        let s = a.split_whitespace().map(|w| id(&mut sv, w)).collect();
        let t = b.split_whitespace().map(|w| id(&mut tv, w)).collect();
        verses.push((s, t));
    }
    let o = HmmOpts::best();
    let t0 = Instant::now();
    let start = model2_gdfa(&verses, tv.len() + 1, &Opts::default());
    write(
        &format!("{stem}-start.align"),
        &start
            .iter()
            .map(|v| v.iter().map(|&(i, j)| (i as u32, j as u32, 1.0)).collect())
            .collect::<Vec<_>>(),
    );
    let t1 = Instant::now();
    let c = hmm::cold(&verses, &o, &start);
    let t2 = Instant::now();
    write(&format!("{stem}-fwd.align"), &c.fwd);
    write(&format!("{stem}-rev.align"), &c.rev);
    for (name, how) in [
        (
            "union",
            sym::union as fn(&[sym::Pair], &[sym::Pair]) -> Vec<sym::Pair>,
        ),
        ("intersect", sym::intersect),
        ("grow-diag-final-and", sym::grow_diag_final_and),
    ] {
        let out: Vec<_> = c
            .fwd
            .iter()
            .zip(&c.rev)
            .map(|(f, r)| plain(how(&pairs(f), &pairs(r))))
            .collect();
        write(&format!("{stem}-{name}.align"), &out);
    }
    let t3 = Instant::now();
    let st = HmmState::build(&verses, &o, &start);
    let t4 = Instant::now();
    let out: Vec<_> = verses
        .iter()
        .map(|(s, t)| {
            let ((pf, nf), (pr, nr)) = st.posteriors(s, t);
            let (f, r) = (
                best_fwd(&pf, &nf, s.len(), t.len()),
                best_rev(&pr, &nr, s.len(), t.len()),
            );
            plain(sym::union(&pairs(&f), &pairs(&r)))
        })
        .collect();
    write(&format!("{stem}-state-union.align"), &out);
    println!(
        "{} verses: Model 2 + gdfa {:.2}s, HMM cold {:.2}s, state build {:.2}s, state link {:.2}s",
        verses.len(),
        (t1 - t0).as_secs_f64(),
        (t2 - t1).as_secs_f64(),
        (t4 - t3).as_secs_f64(),
        t4.elapsed().as_secs_f64()
    );
}
