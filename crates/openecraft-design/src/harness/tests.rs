use super::*;
use crate::model::{Page, PageKind, SymbolInst};

/// [`keep_assigned`] trying every pair of points, nearest first, as before the pairs were found by name.
fn every_pair(prj: &Project, assigned: &HashMap<ConnectionKey, String>, pins: Vec<PinRef>) -> Vec<PinRef> {
    let n = pins.len();
    fn root(group: &mut [usize], mut i: usize) -> usize {
        while group[i] != i {
            i = group[i];
        }
        i
    }
    let mut links: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut group: Vec<usize> = (0..n).collect();
    for d in 1..n {
        for i in 0..n - d {
            let j = i + d;
            if links[i].len() < 2 && links[j].len() < 2 && assigned.contains_key(&crate::netlist::connection_key(prj, pins[i], pins[j])) {
                let (ri, rj) = (root(&mut group, i), root(&mut group, j));
                if ri != rj {
                    group[ri] = rj;
                    links[i].push(j);
                    links[j].push(i);
                }
            }
        }
    }
    let mut done = vec![false; n];
    let mut out = Vec::new();
    for s in 0..n {
        if done[s] {
            continue;
        }
        let mut path = vec![s];
        let mut k = 0;
        while k < path.len() {
            for &m in &links[path[k]] {
                if !path.contains(&m) {
                    path.push(m);
                }
            }
            k += 1;
        }
        let mut cur = path.iter().copied().filter(|&m| links[m].len() < 2).min().unwrap_or(s);
        loop {
            done[cur] = true;
            out.push(pins[cur]);
            match links[cur].iter().copied().find(|&m| !done[m]) {
                Some(m) => cur = m,
                None => break,
            }
        }
    }
    out
}

#[test]
fn the_points_assigned_to_a_harness_keep_together_as_when_every_pair_was_tried() {
    let mut prj = Project::default();
    prj.pages.push(Page::new(1, "1", "", PageKind::Schematic));
    // Twelve coils, two of them twice (the same name at two points), coil 1 of every pin.
    for (i, tag) in ["-K1", "-K2", "-K3", "-K4", "-K5", "-K6", "-K7", "-K8", "-K2", "-K9", "-K10", "-K5"].iter().enumerate() {
        prj.pages[0].symbols.push(SymbolInst { id: 10 + i as u64, sym: "coil".into(), tag: tag.to_string(), ..Default::default() });
    }
    let pins: Vec<PinRef> = (0..12).map(|sym| PinRef { page: 0, sym, pin: 0 }).collect();
    let pair = |a: usize, b: usize| (crate::netlist::connection_key(&prj, pins[a], pins[b]), "W1".to_string());
    for assigned in [
        HashMap::from([pair(0, 3), pair(3, 7), pair(1, 2)]),
        HashMap::from([pair(1, 4), pair(4, 9), pair(9, 10), pair(0, 11), pair(2, 6)]),
        HashMap::from([pair(5, 6), pair(6, 7), pair(7, 5), pair(1, 8)]),
        HashMap::from([pair(0, 1)]),
    ] {
        let kept = keep_assigned(&prj, &assigned, pins.clone());
        assert_eq!(kept, every_pair(&prj, &assigned, pins.clone()), "{assigned:?}");
    }
}
