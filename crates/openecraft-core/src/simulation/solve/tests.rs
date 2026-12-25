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

/// The elimination over every column, as before the columns of the pivot row were picked.
fn dense(mut s: System) -> Vec<Phasor> {
    let n = s.n;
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

#[test]
fn a_sparse_group_is_solved_to_the_bit_as_over_every_column() {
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
    let bits = |v: Vec<Phasor>| v.into_iter().map(|p| (p.re.to_bits(), p.im.to_bits())).collect::<Vec<_>>();
    assert_eq!(bits(build().solve()), bits(dense(build())));
}
