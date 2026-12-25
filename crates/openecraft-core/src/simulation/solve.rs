//! The linear equations of a group of nodes: the sum of the currents leaving every
//! node is zero. Solved by elimination with pivoting; the groups are small (the nodes
//! between the known potentials), so the matrix is kept dense.

use super::phasor::Phasor;

pub(super) struct System {
    n: usize,
    a: Vec<Phasor>,
    b: Vec<Phasor>,
}

impl System {
    pub(super) fn new(n: usize) -> System {
        System { n, a: vec![Phasor::ZERO; n * n], b: vec![Phasor::ZERO; n] }
    }

    /// Adds `y · V(col)` to the currents leaving node `row`.
    pub(super) fn add(&mut self, row: usize, col: usize, y: Phasor) {
        self.a[row * self.n + col] += y;
    }

    /// A current fed into node `row`.
    pub(super) fn feed(&mut self, row: usize, i: Phasor) {
        self.b[row] += i;
    }

    /// The voltages of the nodes. A node no equation determines stays at zero.
    pub(super) fn solve(mut self) -> Vec<Phasor> {
        let n = self.n;
        let mut free = vec![false; n];
        for (k, undetermined) in free.iter_mut().enumerate() {
            let pivot = (k..n).max_by(|&i, &j| self.a[i * n + k].abs().total_cmp(&self.a[j * n + k].abs())).unwrap_or(k);
            if self.a[pivot * n + k].abs() < 1e-30 {
                *undetermined = true;
                continue;
            }
            if pivot != k {
                for c in 0..n {
                    self.a.swap(k * n + c, pivot * n + c);
                }
                self.b.swap(k, pivot);
            }
            let inv = self.a[k * n + k].recip();
            // A group of a potential over many pages has hundreds of nodes, each joined to a few:
            // only the columns the pivot row has are eliminated. Every zero here is +0 (made by
            // `add` from +0 and kept by `-=`), and x - f·(+0) is x for any x, so this is exact.
            let cols: Vec<usize> = (k..n).filter(|&c| !self.a[k * n + c].is_zero()).collect();
            for r in k + 1..n {
                let f = self.a[r * n + k] * inv;
                if f.is_zero() {
                    continue;
                }
                for &c in &cols {
                    let v = self.a[k * n + c];
                    self.a[r * n + c] -= f * v;
                }
                let v = self.b[k];
                self.b[r] -= f * v;
            }
        }
        let mut x = vec![Phasor::ZERO; n];
        for k in (0..n).rev() {
            if free[k] {
                continue;
            }
            let mut sum = self.b[k];
            for (c, v) in x.iter().enumerate().skip(k + 1) {
                sum -= self.a[k * n + c] * *v;
            }
            x[k] = sum / self.a[k * n + k];
        }
        x
    }
}

#[cfg(test)]
mod tests;
