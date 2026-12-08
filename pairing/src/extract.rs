//! Links from a verse's two posteriors: every (source, target) pair whose
//! forward × reverse posterior is at least τ.
//!
//! ```text
//! links_at(&fwd, &rev, m, n, 0.1)   → [(0, 0, 0.93), (1, 2, 0.41), …]   (source index, target index, confidence)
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
