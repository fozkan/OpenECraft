use super::*;

fn close(a: Phasor, re: f64, im: f64) -> bool {
    (a.re - re).abs() < 1e-9 && (a.im - im).abs() < 1e-9
}

#[test]
fn a_voltage_divider_is_solved() {
    // 10 V behind 1 Ω into node 0, 1 Ω to node 1, 2 Ω from node 1 to earth.
    let mut s = System::new(2);
    let g = Phasor::real(1.0);
    s.add(0, 0, g);
    s.feed(0, Phasor::real(10.0));
    s.add(0, 0, g);
    s.add(0, 1, -g);
    s.add(1, 1, g);
    s.add(1, 0, -g);
    s.add(1, 1, Phasor::real(0.5));
    let v = s.solve();
    assert!(close(v[0], 7.5, 0.0), "{:?}", v[0]);
    assert!(close(v[1], 5.0, 0.0), "{:?}", v[1]);
}

#[test]
fn impedances_turn_the_phase() {
    // 1 A into a node with 1 Ω in parallel to an inductance of 1 Ω.
    let mut s = System::new(1);
    s.add(0, 0, Phasor::real(1.0));
    s.add(0, 0, Phasor::new(0.0, 1.0).recip());
    s.feed(0, Phasor::real(1.0));
    let v = s.solve();
    assert!(close(v[0], 0.5, 0.5), "{:?}", v[0]);
    assert!((v[0].angle() - 45.0).abs() < 1e-9);
}

#[test]
fn rows_are_exchanged_for_a_zero_on_the_diagonal() {
    // V1 = 3 and V0 + V1 = 5, with the equations in the order that starts with a zero.
    let mut s = System::new(2);
    s.add(0, 1, Phasor::real(1.0));
    s.feed(0, Phasor::real(3.0));
    s.add(1, 0, Phasor::real(1.0));
    s.add(1, 1, Phasor::real(1.0));
    s.feed(1, Phasor::real(5.0));
    let v = s.solve();
    assert!(close(v[0], 2.0, 0.0) && close(v[1], 3.0, 0.0), "{v:?}");
}

#[test]
fn a_node_without_an_equation_stays_at_zero() {
    let mut s = System::new(2);
    s.add(0, 0, Phasor::real(2.0));
    s.feed(0, Phasor::real(4.0));
    let v = s.solve();
    assert!(close(v[0], 2.0, 0.0) && close(v[1], 0.0, 0.0), "{v:?}");
}

/// The equations of `s` as a dense matrix, the way they were kept before.
struct Dense {
    a: Vec<Phasor>,
    b: Vec<Phasor>,
}

/// The elimination of the dense matrix over every column, as before the columns of the pivot
/// row were picked and the matrix was kept sparse.
fn dense(s: System) -> Vec<Phasor> {
    let n = s.n;
    let mut a = vec![Phasor::ZERO; n * n];
    for (r, row) in s.rows.iter().enumerate() {
        for (&c, &v) in row {
            a[r * n + c] = v;
        }
    }
    let mut s = Dense { a, b: s.b };
    let mut free = vec![false; n];
    for (k, undetermined) in free.iter_mut().enumerate() {
        let pivot = (k..n).max_by(|&i, &j| s.a[i * n + k].abs().total_cmp(&s.a[j * n + k].abs())).unwrap_or(k);
        if s.a[pivot * n + k].abs() < 1e-30 {
            *undetermined = true;
            continue;
        }
        if pivot != k {
            for c in 0..n {
                s.a.swap(k * n + c, pivot * n + c);
            }
            s.b.swap(k, pivot);
        }
        let inv = s.a[k * n + k].recip();
        for r in k + 1..n {
            let f = s.a[r * n + k] * inv;
            if f.is_zero() {
                continue;
            }
            for c in k..n {
                let v = s.a[k * n + c];
                s.a[r * n + c] -= f * v;
            }
            let v = s.b[k];
            s.b[r] -= f * v;
        }
    }
    let mut x = vec![Phasor::ZERO; n];
    for k in (0..n).rev() {
        if free[k] {
            continue;
        }
        let mut sum = s.b[k];
        for (c, v) in x.iter().enumerate().skip(k + 1) {
            sum -= s.a[k * n + c] * *v;
        }
        x[k] = sum / s.a[k * n + k];
    }
    x
}

/// The voltages agree to rounding: the order of elimination differs. These groups are as badly
/// conditioned as a circuit (leaks of 1e-9, links of 1e6), so the rounding shows in the seventh digit.
fn same(a: Vec<Phasor>, b: Vec<Phasor>) {
    assert_eq!(a.len(), b.len());
    for (i, (x, y)) in a.iter().zip(&b).enumerate() {
        assert!((*x - *y).abs() <= 1e-6 * (1.0 + y.abs()), "node {i}: {x:?} against {y:?}");
    }
}

#[test]
fn a_sparse_group_is_solved_as_over_every_column() {
    // A ladder of 60 nodes with impedances, some links across and a node no equation determines.
    let build = || {
        let mut s = System::new(61);
        for i in 0..59 {
            let y = Phasor::new(1.0 / (1.0 + i as f64 % 7.0), -0.3 * (i % 3) as f64);
            s.add(i, i, y);
            s.add(i, i + 1, -y);
            s.add(i + 1, i + 1, y);
            s.add(i + 1, i, -y);
        }
        for (a, b) in [(3, 40), (10, 55), (22, 7)] {
            let y = Phasor::real(0.25);
            s.add(a, a, y);
            s.add(a, b, -y);
            s.add(b, b, y);
            s.add(b, a, -y);
        }
        s.add(0, 0, Phasor::real(1e-9));
        s.feed(0, Phasor::new(24.0, -3.0));
        s.feed(30, Phasor::real(-2.0));
        s
    };
    same(build().solve(), dense(build()));
}

#[test]
fn a_large_group_with_exchanged_rows_is_solved_as_dense() {
    // A potential over many pages: 400 nodes in a ring with spurs, the equations added in an
    // order that leaves zeros and small values on the diagonal (rows exchanged), entries that
    // cancel to zero and a node no equation determines.
    let n = 404;
    let build = || {
        let mut s = System::new(n);
        let join = |s: &mut System, a: usize, b: usize, y: Phasor| {
            s.add(b, a, -y);
            s.add(a, b, -y);
            s.add(b, b, y);
            s.add(a, a, y);
        };
        for i in 0..400 {
            let y = Phasor::new(1.0 / (1.0 + (i * 13 % 11) as f64), 0.1 * (i % 5) as f64 - 0.2);
            join(&mut s, i, (i + 1) % 400, y);
        }
        for i in (0..400).step_by(17) {
            join(&mut s, i, (i * 7 + 3) % 400, Phasor::real(1e6));
        }
        // Equal conductances that cancel, and a row whose pivot is tiny.
        s.add(5, 9, Phasor::real(2.0));
        s.add(5, 9, Phasor::real(-2.0));
        s.add(100, 100, Phasor::real(1e-12));
        for i in (0..400).step_by(41) {
            s.feed(i, Phasor::new(230.0 - i as f64, (i % 7) as f64));
        }
        s.add(399, 399, Phasor::real(1e-9));
        // Node 401 has no entry on its diagonal: its row changes place with the one of 402.
        s.add(401, 402, Phasor::real(1.0));
        s.feed(401, Phasor::real(3.0));
        s.add(402, 401, Phasor::real(1.0));
        s.add(402, 402, Phasor::real(1.0));
        s.add(402, 403, Phasor::real(0.5));
        s.add(403, 403, Phasor::real(2.0));
        join(&mut s, 403, 0, Phasor::real(0.75));
        s
    };
    let solved = build().solve();
    assert!(solved.iter().take(400).any(|v| !v.is_zero()));
    assert_eq!(solved[400], Phasor::ZERO);
    same(solved, dense(build()));
}

#[test]
fn a_potential_joined_to_thousands_of_nodes_fills_no_matrix() {
    // A potential (node 0, first in the order of the nodes) fed through a resistance, with 3,000
    // loads to earth behind a contact each: eliminated first, it would join all of them.
    let n = 6001;
    let mut s = System::new(n);
    s.add(0, 0, Phasor::real(10.0));
    s.feed(0, Phasor::real(2300.0));
    for i in 0..3000 {
        let (contact, load) = (1 + 2 * i, 2 + 2 * i);
        let y = Phasor::real(1e3);
        s.add(0, 0, y);
        s.add(0, contact, -y);
        s.add(contact, contact, y);
        s.add(contact, 0, -y);
        let g = Phasor::real(1.0 / (100.0 + i as f64));
        s.add(contact, contact, g);
        s.add(contact, load, -g);
        s.add(load, load, g);
        s.add(load, contact, -g);
        s.add(load, load, Phasor::real(0.01));
    }
    let (mut ordered, _) = s.ordered();
    let written: usize = ordered.rows.iter().map(BTreeMap::len).sum();
    let v = ordered.eliminate();
    assert!(v.iter().all(|v| v.re > 0.0 && v.re < 230.0), "{:?}", &v[..3]);
    let after: usize = ordered.rows.iter().map(BTreeMap::len).sum();
    assert!(after < 2 * written, "{written} entries became {after}");
}
