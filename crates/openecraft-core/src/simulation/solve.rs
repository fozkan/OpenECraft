//! The linear equations of a group of nodes: the sum of the currents leaving every
//! node is zero. Solved by elimination with pivoting. A group of a potential over many
//! pages has thousands of nodes, each joined to a few, so the matrix is kept sparse: a
//! row holds the columns it has, a column the rows that have it.

use super::phasor::Phasor;
use std::collections::BTreeMap;

pub(super) struct System {
    n: usize,
    /// The entries of every equation (by the row it was added as) by column. An entry
    /// never written is +0, as it would be in a dense matrix.
    rows: Vec<BTreeMap<usize, Phasor>>,
    /// The rows with an entry in every column (an entry is never taken out).
    cols: Vec<Vec<usize>>,
    b: Vec<Phasor>,
}

impl System {
    pub(super) fn new(n: usize) -> System {
        System { n, rows: vec![BTreeMap::new(); n], cols: vec![Vec::new(); n], b: vec![Phasor::ZERO; n] }
    }

    fn entry(&mut self, row: usize, col: usize) -> &mut Phasor {
        let cols = &mut self.cols;
        self.rows[row].entry(col).or_insert_with(|| {
            cols[col].push(row);
            Phasor::ZERO
        })
    }

    /// Adds `y · V(col)` to the currents leaving node `row`.
    pub(super) fn add(&mut self, row: usize, col: usize, y: Phasor) {
        *self.entry(row, col) += y;
    }

    /// A current fed into node `row`.
    pub(super) fn feed(&mut self, row: usize, i: Phasor) {
        self.b[row] += i;
    }

    /// The voltages of the nodes. A node no equation determines stays at zero.
    ///
    /// The nodes with the fewest neighbours are eliminated first and those of a potential
    /// joined to thousands last: in the order of the nodes, eliminating a potential early
    /// joins all its neighbours to each other and fills the whole matrix. The result is that
    /// of the dense elimination to rounding, not to the bit.
    pub(super) fn solve(self) -> Vec<Phasor> {
        let (mut ordered, rank) = self.ordered();
        let x = ordered.eliminate();
        (0..rank.len()).map(|i| x[rank[i]]).collect()
    }

    /// The same equations with the nodes in the order of elimination, and the place of
    /// every node in it.
    fn ordered(self) -> (System, Vec<usize>) {
        let n = self.n;
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by_key(|&i| (self.rows[i].len(), i));
        let mut rank = vec![0; n];
        for (j, &i) in order.iter().enumerate() {
            rank[i] = j;
        }
        let mut ordered = System::new(n);
        for (r, row) in self.rows.iter().enumerate() {
            for (&c, &v) in row {
                ordered.add(rank[r], rank[c], v);
            }
            ordered.b[rank[r]] = self.b[r];
        }
        (ordered, rank)
    }

    /// Elimination with pivoting (the largest in its column, the last of equals) in the order
    /// of the nodes. An entry not written is +0, and x - f·(+0) is x for any x, so the
    /// entries the pivot row lacks are left out.
    fn eliminate(&mut self) -> Vec<Phasor> {
        let n = self.n;
        // The row at every position and the position of every row: rows change places, columns do not.
        let mut at: Vec<usize> = (0..n).collect();
        let mut pos: Vec<usize> = (0..n).collect();
        let mut free = vec![false; n];
        let mut pivot_cols: Vec<(usize, Phasor)> = Vec::new();
        let mut below: Vec<usize> = Vec::new();
        for (k, undetermined) in free.iter_mut().enumerate() {
            below.clear();
            below.extend(self.cols[k].iter().copied().filter(|&r| pos[r] >= k));
            let mut best: Option<(f64, usize)> = None;
            for &r in &below {
                let v = self.rows[r].get(&k).copied().unwrap_or(Phasor::ZERO).abs();
                if best.is_none_or(|(bv, br)| v.total_cmp(&bv).then(pos[r].cmp(&pos[br])).is_gt()) {
                    best = Some((v, r));
                }
            }
            // As in a dense matrix, where every row without an entry has a pivot of 0.
            let Some((_, pivot)) = best.filter(|(v, _)| v.partial_cmp(&1e-30) != Some(std::cmp::Ordering::Less)) else {
                *undetermined = true;
                continue;
            };
            let other = at[k];
            if pivot != other {
                let p = pos[pivot];
                at.swap(k, p);
                pos[pivot] = k;
                pos[other] = p;
            }
            let row = &self.rows[pivot];
            let inv = row[&k].recip();
            pivot_cols.clear();
            pivot_cols.extend(row.range(k..).filter(|(_, v)| !v.is_zero()).map(|(&c, &v)| (c, v)));
            let bk = self.b[pivot];
            for &r in below.iter().filter(|&&r| r != pivot) {
                let f = self.rows[r].get(&k).copied().unwrap_or(Phasor::ZERO) * inv;
                if f.is_zero() {
                    continue;
                }
                for &(c, v) in &pivot_cols {
                    *self.entry(r, c) -= f * v;
                }
                self.b[r] -= f * bk;
            }
        }
        let mut x = vec![Phasor::ZERO; n];
        for k in (0..n).rev() {
            if free[k] {
                continue;
            }
            let row = &self.rows[at[k]];
            let mut sum = self.b[at[k]];
            for (&c, &v) in row.range(k + 1..) {
                sum -= v * x[c];
            }
            x[k] = sum / row[&k];
        }
        x
    }
}

#[cfg(test)]
mod tests;
