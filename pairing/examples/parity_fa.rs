//! Parity with the lab's `lab align-fa`: the same parallel file in fast_align
//! form (`source words ||| target words`, one verse per line), Model 2's
//! posterior ≥ 0.1 links as the start, the HMM (3 passes, VB 0.001, p0 0.2)
//! both ways, posterior ≥ 0.1 links out. Then a timed editing session on the
//! fast loop's state: 100 saves, each swapping 5 words across one 25-verse
//! block for words from elsewhere.
//!
//! ```text
//! cargo run --release -p pairing --example parity_fa -- rv09.fa /tmp/rv09-ours
//!   → /tmp/rv09-ours-model2-post0.1.align, /tmp/rv09-ours-post0.1.align
//! ```

use pairing::extract::links_at;
use pairing::fastloop::model2_links;
use pairing::hmm::{self, HmmOpts, HmmState, Links};
use pairing::Opts;
use rustc_hash::FxHashMap;
use std::fmt::Write as _;
use std::time::Instant;

fn write(path: &str, links: &[Vec<(usize, usize)>]) {
    let mut s = String::new();
    for v in links {
        let line: Vec<String> = v.iter().map(|(i, j)| format!("{i}-{j}")).collect();
        let _ = writeln!(s, "{}", line.join(" "));
    }
    std::fs::write(path, s).expect("write");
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
    let o = HmmOpts::default();
    let t0 = Instant::now();
    let start = model2_links(&verses, tv.len() + 1, &Opts::model2_posterior());
    write(&format!("{stem}-model2-post0.1.align"), &start);
    let t1 = Instant::now();
    let fp: Vec<(&[u32], &[u32])> = verses.iter().map(|(s, t)| (s.as_slice(), t.as_slice())).collect();
    let rp: Vec<(&[u32], &[u32])> = verses.iter().map(|(s, t)| (t.as_slice(), s.as_slice())).collect();
    let sr: Links = start.iter().map(|v| v.iter().map(|&(i, j)| (j, i)).collect()).collect();
    let fwd = hmm::train(&fp, &o, Some(&start));
    let rev = hmm::train(&rp, &o, Some(&sr));
    let t2 = Instant::now();
    let out: Links = verses
        .iter()
        .map(|(s, t)| {
            let (pf, _) = fwd.posterior(s, t);
            let (pr, _) = rev.posterior(t, s);
            links_at(&pf, &pr, s.len(), t.len(), 0.1).into_iter().map(|(i, j, _)| (i as usize, j as usize)).collect()
        })
        .collect();
    write(&format!("{stem}-post0.1.align"), &out);
    println!(
        "{} verses: model 2 {:.2}s, HMM train {:.2}s, link {:.2}s",
        verses.len(),
        (t1 - t0).as_secs_f64(),
        (t2 - t1).as_secs_f64(),
        t2.elapsed().as_secs_f64()
    );

    // The fast loop's per-save cost.
    let t3 = Instant::now();
    let mut st = HmmState::build(&verses, &o, &start);
    let build = t3.elapsed();
    let mut rng = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng
    };
    let n = verses.len();
    let mut ids = verses.clone();
    let (mut tot, mut max, mut relink) = (0.0f64, 0.0f64, 0.0f64);
    for _ in 0..100 {
        let b0 = (next() % (n as u64 / 25)) as usize * 25;
        let mut changed: Vec<usize> = Vec::new();
        for _ in 0..5 {
            let i = b0 + (next() % 25) as usize;
            let d = (next() % n as u64) as usize;
            if i >= n || ids[i].1.is_empty() || verses[d].1.is_empty() {
                continue;
            }
            let a = (next() % ids[i].1.len() as u64) as usize;
            let w = verses[d].1[(next() % verses[d].1.len() as u64) as usize];
            ids[i].1[a] = w;
            if !changed.contains(&i) {
                changed.push(i);
            }
        }
        let t = Instant::now();
        for &i in &changed {
            st.set(i, &ids[i].0, &ids[i].1);
        }
        let d = t.elapsed().as_secs_f64() * 1e3;
        tot += d;
        max = max.max(d);
        let t = Instant::now();
        for (s, tg) in &ids[b0..(b0 + 25).min(n)] {
            let ((pf, _), (pr, _)) = st.posteriors(s, tg);
            let _ = links_at(&pf, &pr, s.len(), tg.len(), 0.1);
        }
        relink += t.elapsed().as_secs_f64() * 1e3;
    }
    println!(
        "fast loop: state build {:.2}s; 100 saves × 5 words: update mean {:.2} ms (max {:.2}), re-link 25 verses {:.2} ms",
        build.as_secs_f64(),
        tot / 100.0,
        max,
        relink / 100.0
    );
}
