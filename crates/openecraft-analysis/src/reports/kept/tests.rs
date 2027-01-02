use super::*;
use crate::reports::{builtin, step_table, Table};
use openecraft_core::analysis::{Analysis, QueryDb};
use openecraft_core::ext::Report;
use openecraft_core::geom::p;
use openecraft_core::model::{ReportKind, SymbolInst};
use openecraft_core::{ops, sample, strips};
use std::collections::BTreeSet;

const KINDS: [ReportKind; 2] = [ReportKind::TerminalDiagram, ReportKind::ConnectionList];

/// The queries of a project edited again and again, as a session has them.
struct Session {
    reports: Vec<Report>,
    cache: QueryDb,
    tables: Vec<Arc<Table>>,
}

impl Session {
    fn new() -> Session {
        Session { reports: builtin(), cache: QueryDb::default(), tables: Vec::new() }
    }

    fn analysis(&mut self, prj: &Project) -> Analysis {
        let mut an = self.cache.analyse(prj);
        an.set_reports(self.reports.iter().cloned());
        an
    }

    /// Both tables of `prj`, compared with those its functions make in full, and the strips and rows made for them. `beside`:
    /// outside the queries, as for a window.
    fn made(&mut self, prj: &Project, beside: bool, what: &str) -> (usize, usize) {
        let mut an = self.analysis(prj);
        MADE.with(|m| m.set((0, 0)));
        if beside {
            KINDS.iter().for_each(|k| an.make_report(prj, *k));
        }
        self.tables = KINDS.iter().map(|k| an.report(prj, *k).unwrap()).collect();
        let made = MADE.with(|m| m.get());
        for (kind, table) in KINDS.iter().zip(&self.tables) {
            assert!(**table == step_table(prj, &an, *kind), "{kind:?} is another table: {what}");
        }
        assert!(an.reports_undeclared().is_empty(), "{:?}", an.reports_undeclared());
        made
    }

    /// The strips and the rows of the connection list that name a device whose tag starts with `tag`, by their cells.
    fn naming(&self, tag: &str) -> (usize, usize) {
        let named = |cells: &[&String]| cells.iter().any(|c| c.contains(tag));
        let strips: BTreeSet<&String> = self.tables[0].rows.iter().filter(|r| named(&[&r[0], &r[4], &r[5], &r[11], &r[12]])).map(|r| &r[0]).collect();
        (strips.len(), self.tables[1].rows.iter().filter(|r| named(&[&r[2], &r[3]])).count())
    }
}

/// The page and the place of the first symbol that `want` takes, from the middle page on.
fn find(prj: &Project, want: impl Fn(&SymbolInst) -> bool) -> (usize, usize) {
    let on = |page: usize| prj.pages[page].symbols.iter().position(&want).map(|sym| (page, sym));
    (prj.pages.len() / 2..prj.pages.len()).find_map(on).expect("such a symbol")
}

/// Both reports after a new tag: a device without wires, one wired to a terminal, each with its data and without, and
/// outside the queries too.
#[test]
fn a_new_tag_makes_the_strips_and_the_rows_that_show_it_only() {
    let mut prj = sample::scale_project(40);
    let page = prj.pages.len() / 2;
    let free = prj.new_id();
    prj.pages[page].symbols.push(SymbolInst { id: free, sym: "coil".into(), tag: "-K986".into(), pos: p(500.0, 300.0), pins: vec!["A1".into(), "A2".into()], ..Default::default() });
    prj.normalize();
    let mut s = Session::new();
    let (all, rows) = s.made(&prj, false, "the project");
    assert!(all > 5 && rows > 20, "{all} strips, {rows} rows");
    assert_eq!(all, strips::strip_tags(&prj).len());

    // Nothing shows it.
    let set = |prj: &mut Project, id: u64, tag: &str| prj.pages[page].symbols.iter_mut().find(|s| s.id == id).unwrap().set_tag(tag);
    set(&mut prj, free, "-K987");
    assert_eq!(s.made(&prj, false, "a free symbol"), (0, 0));
    set(&mut prj, free, "-K988");
    assert_eq!(s.made(&prj, true, "a free symbol, beside the window"), (0, 0));
    prj.devices.entry("-K988".into()).or_default().description = "Coil".into();
    // The name table has it from now on, so that a rename takes the symbol with it.
    prj.normalize();
    assert_eq!(s.made(&prj, false, "its data"), (0, 0));
    // With its data and names, and moved within its place before.
    prj.pages[page].symbols.iter_mut().find(|s| s.id == free).unwrap().pos.x += 1.0;
    ops::rename_device(&mut prj, "-K988", "-K989");
    assert_eq!(prj.pages[page].symbols.last().unwrap().tag, "-K989");
    assert_eq!(s.made(&prj, false, "a free device renamed"), (0, 0));

    // The device at the end of a connection from a terminal, the one on the fewest strips.
    let an = s.analysis(&prj);
    let at = |p: openecraft_core::netlist::PinRef| prj.pages[p.page].symbols[p.sym].tag.as_str();
    let tags: HashSet<String> = strips::strip_tags(&prj).into_iter().collect();
    let ends = an.connections.iter().map(|c| (at(c.a), at(c.b))).filter(|(a, b)| a.starts_with("=C") && b.starts_with("=C"));
    let wired: BTreeSet<&str> = ends.filter(|(a, b)| tags.contains(*a) != tags.contains(*b)).map(|(a, b)| if tags.contains(a) { b } else { a }).collect();
    let tag = wired.into_iter().min_by_key(|t| s.naming(t)).expect("a device wired to a terminal").to_string();
    let (strips, rows_of) = s.naming(&tag);
    assert!(strips > 0 && strips < all / 2 && rows_of > 0 && rows_of < rows / 2, "{tag} is on {strips} strips and in {rows_of} rows");
    let supplies = openecraft_core::netlist::supply_connections(&prj, &an.netlist, &an.open, &an.connections).len();
    for (old, new, beside) in [(tag.as_str(), "-K990", false), ("-K990", "-K991", true)] {
        ops::rename_device(&mut prj, old, new);
        let made = s.made(&prj, beside, new);
        assert!(made.0 > 0 && made.0 <= strips && made.1 > 0 && made.1 <= rows_of + supplies, "{made:?} for {strips} strips and {rows_of} rows");
        assert!(s.naming(new).0 > 0, "{new} is shown");
    }

    // Data of one strip only.
    let strip = strips::strip_tags(&prj)[3].clone();
    prj.strips.entry(strip.clone()).or_default().spares += 2;
    assert_eq!(s.made(&prj, false, "spare terminals"), (1, 0));
    // Left out of the diagram and back in it.
    let shows = |s: &Session| s.tables[0].rows.iter().any(|r| r[0] == strip);
    prj.strips.entry(strip.clone()).or_default().left_out.insert(openecraft_core::model::StripReport::TerminalDiagram);
    assert_eq!((s.made(&prj, false, "left out"), shows(&s)), ((0, 0), false));
    prj.strips.entry(strip.clone()).or_default().left_out.clear();
    assert_eq!((s.made(&prj, false, "shown again"), shows(&s)), ((1, 0), true));
}

/// What is no new tag makes both in full, and nothing of a state before is taken for the project of now.
#[test]
fn another_edit_makes_the_tables_in_full() {
    let mut prj = sample::scale_project(12);
    let mut s = Session::new();
    let all = s.made(&prj, false, "the project");
    let (page, sym) = find(&prj, |s| !s.tag.is_empty());
    prj.pages[page].symbols[sym].function_text = "Another text".into();
    assert_eq!(s.made(&prj, false, "a function text"), all);
    prj.wire_defaults.color = "PK".into();
    s.made(&prj, false, "the colour of the wires");
    prj.pages[page].name = "901".into();
    assert_eq!(s.made(&prj, false, "the name of a page").0, all.0);
    // A new tag with another change on the page.
    prj.pages[page].symbols[sym].set_tag("-K990");
    prj.pages[page].symbols[sym].function_text = "Text".into();
    assert_eq!(s.made(&prj, false, "a tag and a text").0, strips::strip_tags(&prj).len());
}

/// A symbol that had no tag, a terminal that comes to another strip, to a new one and back, and a protective device with the
/// tag of another: each the same as in full.
#[test]
fn tags_that_change_the_strips_and_the_phases_give_the_tables_in_full() {
    let mut prj = sample::scale_project(12);
    let mut s = Session::new();
    s.made(&prj, false, "the project");
    let (page, terminal) = find(&prj, |x| strips::is_strip(&prj, &x.tag));
    let (own, other) = (prj.pages[page].symbols[terminal].tag.clone(), strips::strip_tags(&prj)[0].clone());
    for tag in ["-X990", other.as_str(), "", own.as_str()] {
        prj.pages[page].symbols[terminal].set_tag(tag);
        s.made(&prj, false, &format!("the terminal {own} is {tag}"));
    }
    let protective: Vec<(usize, usize)> = prj.pages.iter().enumerate().flat_map(|(page, pg)| (0..pg.symbols.len()).map(move |sym| (page, sym))).filter(|&(page, sym)| sizing::is_protective(&prj, &prj.pages[page].symbols[sym])).collect();
    assert!(protective.len() > 3);
    let first = prj.pages[protective[0].0].symbols[protective[0].1].tag.clone();
    for &(page, sym) in protective.iter().rev().take(4) {
        let own = prj.pages[page].symbols[sym].tag.clone();
        for tag in ["-F990", first.as_str(), own.as_str()] {
            prj.pages[page].symbols[sym].set_tag(tag);
            s.made(&prj, false, &format!("the device {own} is {tag}"));
        }
    }
}

/// Tags, data of devices and strips, small moves and names of devices in any order, on projects of every kind: after each
/// step both are the tables made in full.
#[test]
fn random_tags_give_the_tables_in_full() {
    let mut kept = 0;
    let examples = ["self_holding_relay", "star_delta_starter", "pump_station"].map(|key| sample::example(key).unwrap());
    for (n, mut prj) in examples.into_iter().chain([sample::demo_project(), sample::scale_project(12)]).enumerate() {
        let mut s = Session::new();
        let all = s.made(&prj, false, "before");
        let mut seed: u64 = 41 + n as u64;
        let mut next = |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n.max(1)
        };
        let tags: Vec<String> = prj.pages.iter().flat_map(|pg| &pg.symbols).map(|x| x.tag.clone()).filter(|t| !t.is_empty()).collect::<BTreeSet<_>>().into_iter().collect();
        for step in 0..40 {
            let places: Vec<(usize, usize)> = prj.pages.iter().enumerate().flat_map(|(page, pg)| pg.symbols.iter().enumerate().filter(|(_, x)| !x.tag.is_empty()).map(move |(sym, _)| (page, sym))).collect();
            let (page, sym) = places[next(places.len())];
            let own = prj.pages[page].symbols[sym].tag.clone();
            let tag = if next(2) == 0 { format!("-N{step}") } else { tags[next(tags.len())].clone() };
            let kind = next(8);
            match kind {
                0 => {
                    prj.normalize();
                    ops::rename_device(&mut prj, &own, &format!("-R{step}"));
                }
                1 => prj.devices.entry(own).or_default().description = format!("Device {step}"),
                2 => prj.strips.entry(own).or_default().external_below ^= true,
                3 => prj.pages[page].symbols[sym].pos.y += 2.0,
                4 => prj.pages[page].symbols[sym].sides_swapped ^= true,
                _ => prj.pages[page].symbols[sym].set_tag(tag),
            }
            // Now and then no table is asked for after an edit.
            if next(5) == 0 {
                s.analysis(&prj);
                continue;
            }
            let made = s.made(&prj, step % 2 == 0, &format!("project {n}, step {step}, edit {kind}"));
            kept += usize::from(made.0 < all.0 && made.1 < all.1);
        }
    }
    assert!(kept > 10, "{kept} steps kept a part of both tables");
}
