//! Symmetrisation of a forward and a reverse alignment of one verse, as
//! fast_align's `atools -c` runs it (Koehn, Och and Marcu 2003): same pass
//! order, same in-pass grid updates, so the output equals atools' link for
//! link.
//!
//! ```text
//! fwd [0-0 1-1 3-3]   rev [0-0 1-2]
//! union                  → [0-0 1-1 1-2 3-3]
//! intersect              → [0-0]
//! grow_diag_final_and    → [0-0 1-1 1-2 3-3]   1-1 and 1-2 grow from 0-0; 3-3 is final-and's
//! ```
//!
//! Links are (source index, target index), both alignments in the same
//! orientation; every result is sorted and free of duplicates.

pub type Pair = (u32, u32);

fn sorted(v: impl IntoIterator<Item = Pair>) -> Vec<Pair> {
    let mut v: Vec<Pair> = v.into_iter().collect();
    v.sort_unstable();
    v.dedup();
    v
}

pub fn union(a: &[Pair], b: &[Pair]) -> Vec<Pair> {
    sorted(a.iter().chain(b).copied())
}

pub fn intersect(a: &[Pair], b: &[Pair]) -> Vec<Pair> {
    let b = sorted(b.iter().copied());
    sorted(a.iter().copied().filter(|x| b.binary_search(x).is_ok()))
}

/// A dense grid over one verse.
struct Grid {
    w: usize,
    h: usize,
    cell: Vec<bool>,
}

impl Grid {
    fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            cell: vec![false; w * h],
        }
    }
    fn at(&self, i: usize, j: usize) -> bool {
        self.cell[i * self.h + j]
    }
    /// False off the grid.
    fn safe(&self, i: isize, j: isize) -> bool {
        i >= 0
            && j >= 0
            && (i as usize) < self.w
            && (j as usize) < self.h
            && self.at(i as usize, j as usize)
    }
}

/// Start from the intersection; then, in passes until nothing changes, visit
/// the remaining union points in (i, j) order and add each that has an
/// aligned neighbour (eight directions) and at least one end unaligned, the
/// grid updating as it goes; then add the forward points whose ends are both
/// unaligned, in order, then the reverse's.
pub fn grow_diag_final_and(a: &[Pair], b: &[Pair]) -> Vec<Pair> {
    let w = a
        .iter()
        .chain(b)
        .map(|l| l.0 as usize + 1)
        .max()
        .unwrap_or(1);
    let h = a
        .iter()
        .chain(b)
        .map(|l| l.1 as usize + 1)
        .max()
        .unwrap_or(1);
    let (a, b) = (sorted(a.iter().copied()), sorted(b.iter().copied()));
    let (mut ga, mut gb) = (Grid::new(w, h), Grid::new(w, h));
    for &(i, j) in &a {
        ga.cell[i as usize * h + j as usize] = true;
    }
    for &(i, j) in &b {
        gb.cell[i as usize * h + j as usize] = true;
    }
    let mut res = Grid::new(w, h);
    let (mut ia, mut ja) = (vec![false; w], vec![false; h]);
    let align = |res: &mut Grid, ia: &mut [bool], ja: &mut [bool], i: usize, j: usize| {
        res.cell[i * h + j] = true;
        ia[i] = true;
        ja[j] = true;
    };
    for i in 0..w {
        for j in 0..h {
            if ga.at(i, j) && gb.at(i, j) {
                align(&mut res, &mut ia, &mut ja, i, j);
            }
        }
    }
    const NEIGHBOURS: [(isize, isize); 8] = [
        (1, 0),
        (-1, 0),
        (0, 1),
        (0, -1),
        (1, 1),
        (-1, 1),
        (1, -1),
        (-1, -1),
    ];
    let mut p: Vec<(usize, usize)> = Vec::new();
    for i in 0..w {
        for j in 0..h {
            if (ga.at(i, j) || gb.at(i, j)) && !res.at(i, j) {
                p.push((i, j));
            }
        }
    }
    loop {
        let mut added = vec![false; p.len()];
        let mut any = false;
        for (k, &(i, j)) in p.iter().enumerate() {
            let one_unaligned = !(ia[i] && ja[j]);
            if one_unaligned
                && NEIGHBOURS
                    .iter()
                    .any(|&(di, dj)| res.safe(i as isize + di, j as isize + dj))
            {
                align(&mut res, &mut ia, &mut ja, i, j);
                added[k] = true;
                any = true;
            }
        }
        if !any {
            break;
        }
        p = p
            .into_iter()
            .zip(added)
            .filter(|(_, x)| !x)
            .map(|(l, _)| l)
            .collect();
    }
    for side in [&a, &b] {
        for &(i, j) in side {
            let (i, j) = (i as usize, j as usize);
            if !res.at(i, j) && !ia[i] && !ja[j] {
                align(&mut res, &mut ia, &mut ja, i, j);
            }
        }
    }
    let mut out = Vec::new();
    for i in 0..w {
        for j in 0..h {
            if res.at(i, j) {
                out.push((i as u32, j as u32));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn union_and_intersect_are_sorted_sets() {
        let a = [(2, 1), (0, 0), (0, 0)];
        let b = [(1, 1), (0, 0)];
        assert_eq!(union(&a, &b), [(0, 0), (1, 1), (2, 1)]);
        assert_eq!(intersect(&a, &b), [(0, 0)]);
        assert_eq!(union(&[], &[]), []);
    }

    #[test]
    fn gdfa_grows_from_the_intersection_through_neighbours() {
        // 1-1 is a diagonal neighbour of 0-0 with both ends free; 1-2 then
        // neighbours 1-1 with target 2 free; 3-3 touches nothing and comes in
        // at final-and, both its ends unaligned.
        assert_eq!(
            grow_diag_final_and(&[(0, 0), (1, 1), (3, 3)], &[(0, 0), (1, 2)]),
            [(0, 0), (1, 1), (1, 2), (3, 3)]
        );
    }

    #[test]
    fn gdfa_final_and_needs_both_ends_free() {
        // 2-0 has no aligned neighbour and its target is taken.
        assert_eq!(grow_diag_final_and(&[(0, 0), (2, 0)], &[(0, 0)]), [(0, 0)]);
        // No agreement: forward points first, then reverse points still free.
        assert_eq!(
            grow_diag_final_and(&[(0, 0), (1, 1)], &[(0, 1), (2, 2)]),
            [(0, 0), (1, 1), (2, 2)]
        );
    }

    #[test]
    fn growth_order_follows_the_grid_within_a_pass() {
        // 0-1 goes in first (target 1 free), then 1-0 (source 1 free); 1-1
        // then has both ends aligned and stays out.
        assert_eq!(
            grow_diag_final_and(&[(0, 0), (0, 1), (1, 1)], &[(0, 0), (1, 0)]),
            [(0, 0), (0, 1), (1, 0)]
        );
    }
}
