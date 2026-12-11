//! Links from a verse's two posteriors: every (source, target) pair whose
//! forward × reverse posterior is at least τ, each direction's best, or the
//! union of the two.
//!
//! ```text
//! links_at(&fwd, &rev, m, n, 0.1)   → [(0, 0, 0.93), (1, 2, 0.41), …]   (source index, target index, confidence)
//! best_fwd(&fwd, &null, m, n)       → [(0, 0, 0.97), (2, 1, 0.66), …]   per target word, unless NULL wins
//! best_rev(&rev, &null, m, n)       → [(0, 0, 0.95), (1, 2, 0.58), …]   per source word, unless NULL wins
//! best_union(&fwd, &fnull, &rev, &rnull, m, n)  → [(0, 0, 0.97), …]     both, confidence the larger posterior
//! ```

/// `fwd`: `P(a_j = i)` row-major `[i * n + j]`; `rev`: `P(a_i = j)` row-major
/// `[j * m + i]`.
pub fn links_at(fwd: &[f64], rev: &[f64], m: usize, n: usize, tau: f32) -> Vec<(u32, u32, f32)> {
    let mut v = Vec::new();
    for i in 0..m {
        for j in 0..n {
            let c = (fwd[i * n + j] * rev[j * m + i]) as f32;
            if c >= tau {
                v.push((i as u32, j as u32, c));
            }
        }
    }
    v
}

/// Per target word, its most probable source word unless NULL is likelier:
/// (source index, target index, posterior), in target order. `fwd` as for
/// [`links_at`], `null` the NULL posterior per target word. Ties go to the
/// first source word.
pub fn best_fwd(fwd: &[f64], null: &[f64], m: usize, n: usize) -> Vec<(u32, u32, f32)> {
    let mut v = Vec::new();
    if m == 0 {
        return v;
    }
    for j in 0..n {
        let mut best = (0, -1.0f64);
        for i in 0..m {
            if fwd[i * n + j] > best.1 {
                best = (i, fwd[i * n + j]);
            }
        }
        if best.1 > null[j] {
            v.push((best.0 as u32, j as u32, best.1 as f32));
        }
    }
    v
}

/// Per source word, its most probable target word under the reverse model
/// unless NULL is likelier, in source order and the forward orientation.
/// `rev` as for [`links_at`], `null` the NULL posterior per source word.
pub fn best_rev(rev: &[f64], null: &[f64], m: usize, n: usize) -> Vec<(u32, u32, f32)> {
    let mut v = Vec::new();
    if n == 0 {
        return v;
    }
    for i in 0..m {
        let mut best = (0, -1.0f64);
        for j in 0..n {
            if rev[j * m + i] > best.1 {
                best = (j, rev[j * m + i]);
            }
        }
        if best.1 > null[i] {
            v.push((i as u32, best.0 as u32, best.1 as f32));
        }
    }
    v
}

/// The union of [`best_fwd`] and [`best_rev`], in (source, target) order, each
/// link with the larger of its forward and reverse posterior as confidence. A
/// link only one direction chose keeps that direction's certainty: the
/// product would put most such links under the check's `min_conf` (0.7).
pub fn best_union(fwd: &[f64], fnull: &[f64], rev: &[f64], rnull: &[f64], m: usize, n: usize) -> Vec<(u32, u32, f32)> {
    let pairs = |v: Vec<(u32, u32, f32)>| v.into_iter().map(|(i, j, _)| (i, j)).collect::<Vec<_>>();
    crate::sym::union(&pairs(best_fwd(fwd, fnull, m, n)), &pairs(best_rev(rev, rnull, m, n)))
        .into_iter()
        .map(|(i, j)| {
            let (i_, j_) = (i as usize, j as usize);
            (i, j, fwd[i_ * n + j_].max(rev[j_ * m + i_]) as f32)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_union_link_carries_the_larger_posterior() {
        // Two source words, two target words. Forward picks (0, 0) and (0, 1);
        // reverse picks (0, 0) and (1, 1).
        let fwd = [0.9, 0.6, 0.05, 0.3];
        let rev = [0.8, 0.1, 0.2, 0.75];
        let null = [0.05, 0.05];
        let u = best_union(&fwd, &null, &rev, &null, 2, 2);
        assert_eq!(u, [(0, 0, 0.9), (0, 1, 0.6), (1, 1, 0.75)]);
    }
}
