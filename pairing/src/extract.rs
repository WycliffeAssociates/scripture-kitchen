//! Links from a verse's two posteriors: every (source, target) pair whose
//! forward × reverse posterior is at least τ, or each direction's best.
//!
//! ```text
//! links_at(&fwd, &rev, m, n, 0.1)   → [(0, 0, 0.93), (1, 2, 0.41), …]   (source index, target index, confidence)
//! best_fwd(&fwd, &null, m, n)       → [(0, 0, 0.97), (2, 1, 0.66), …]   per target word, unless NULL wins
//! best_rev(&rev, &null, m, n)       → [(0, 0, 0.95), (1, 2, 0.58), …]   per source word, unless NULL wins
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
