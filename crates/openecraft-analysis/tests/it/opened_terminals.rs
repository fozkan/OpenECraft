//! Opened terminals (roadmap F08.8): the panes, the exports and the reports of one thing agree, and nothing is named or
//! numbered anew.

use openecraft_analysis::builtin_analysis;
use openecraft_core::analysis::Analysis;
use openecraft_core::model::{Project, ReportKind};
use openecraft_core::netlist::Netlist;
use openecraft_core::symbols::Func;
use openecraft_core::tables::{self, TableKind};
use openecraft_core::{plc, sample, wirenum};
use openecraft_view::{plc_points, plug_contacts, plug_sides, PlcPoint};
use std::collections::BTreeSet;

/// `prj` with every terminal of its schematic open.
fn opened(prj: &Project) -> Project {
    let mut out = prj.clone();
    let feeds: Vec<(usize, usize)> = prj
        .pages
        .iter()
        .enumerate()
        .flat_map(|(pi, p)| p.symbols.iter().enumerate().map(move |(si, s)| (pi, si, s)))
        .filter(|(_, _, s)| prj.symbol(&s.sym).is_some_and(|d| d.func == Func::Terminal))
        .map(|(pi, si, _)| (pi, si))
        .collect();
    for (pi, si) in feeds {
        out.pages[pi].symbols[si].opened = true;
    }
    out
}

/// The PLC points with what they are connected to: of the pane, of the table and of the report.
fn points(prj: &Project, an: &Analysis) -> [BTreeSet<(String, String, String)>; 3] {
    let pane = plc_points(prj, an).into_iter().filter_map(|(p, _)| match p {
        PlcPoint::Placed(p) => Some((p.card, p.address, p.connected)),
        PlcPoint::Free(_) | PlcPoint::Card(_) => None,
    });
    let row = |card: &String, address: &String, connected: &String| (card.clone(), address.clone(), connected.clone());
    let table = tables::rows(prj, &an.netlist, &an.open, TableKind::Plc).into_iter().map(|r| row(&r.cells[0], &r.cells[1], &r.cells[4]));
    let report = an.report(prj, ReportKind::PlcAssignment).unwrap().rows.clone().into_iter().map(|r| row(&r[0], &r[1], &r[4]));
    [pane.collect(), table.collect(), report.collect()]
}

/// The potentials of the pins of the plugs: of the table and of the report, and those the sides of the pane have.
fn pins(prj: &Project, an: &Analysis) -> [BTreeSet<(String, String, String)>; 2] {
    let table = tables::rows(prj, &an.netlist, &an.open, TableKind::Plugs).into_iter().map(|r| (r.cells[0].clone(), r.cells[1].clone(), r.cells[5].clone()));
    // The report lists the pins without a symbol too.
    let report = an.report(prj, ReportKind::PlugDiagram).unwrap().rows.clone().into_iter().map(|r| (r[0].clone(), r[1].clone(), r[4].clone()));
    let table: BTreeSet<_> = table.collect();
    let report = report.filter(|r| table.iter().any(|t| (&t.0, &t.1) == (&r.0, &r.1))).collect();
    [table, report]
}

#[test]
fn panes_tables_and_reports_agree_and_no_name_or_number_changes() {
    let (mut points_differ, mut pins_differ, mut nets_part) = (false, false, false);
    let examples = sample::EXAMPLES.iter().map(|e| (e.key, (e.build)()));
    for (key, closed) in std::iter::once(("demo", sample::demo_project())).chain(examples) {
        let prj = opened(&closed);
        let (before, an) = (builtin_analysis(&closed), builtin_analysis(&prj));
        let [pane, table, report] = points(&prj, &an);
        assert_eq!(pane, table, "{key}");
        assert_eq!(pane, report, "{key}");
        points_differ |= pane != points(&closed, &before)[0];
        let [table, report] = pins(&prj, &an);
        assert_eq!(table, report, "{key}");
        for side in plug_sides(&prj, &an, |_| true).into_iter().filter(|s| !s.row.potential.is_empty()) {
            assert!(table.contains(&(side.row.plug.clone(), side.row.label.clone(), side.row.potential.clone())), "{key}: {}", side.title());
        }
        pins_differ |= table != pins(&closed, &before)[0];
        assert_eq!(plug_contacts(&prj, &an).len(), plug_contacts(&closed, &before).len(), "{key}");
        // The connections keep their numbers and data; the lists give them the potentials of the report.
        let shown = openecraft_core::netlist::connections_as_drawn(&prj, &an.connections);
        let data = |c: &openecraft_core::netlist::Connection| (c.key, c.number.clone(), c.color.clone(), c.cross_section.clone(), c.cable.clone(), c.core.clone());
        assert_eq!(shown.iter().map(data).collect::<Vec<_>>(), before.connections.iter().map(data).collect::<Vec<_>>(), "{key}");
        nets_part |= shown.iter().zip(before.connections.iter()).any(|(a, b)| a.potential != b.potential);
        let units = |prj: &Project, an: &Analysis| openecraft_view::wire_units(prj, an).into_iter().map(|u| (u.points, u.number)).collect::<Vec<_>>();
        assert_eq!(units(&prj, &an), units(&closed, &before), "{key}");
        assert_eq!(wirenum::wire_numbers(&prj, &an.open, None), wirenum::wire_numbers(&closed, &before.open, None), "{key}");
        // What a PLC tool gets.
        for export in [plc::symbol_table, plc::global_variables, plc::rockwell_tags, plc::step7_sdf, plc::mitsubishi_comments, plc::twincat_gvl, plc::schneider_xsy, plc::plcnext_xml] as [fn(&Project, &Netlist) -> String; 8] {
            assert_eq!(export(&prj, &an.netlist), export(&closed, &before.netlist), "{key}");
        }
        assert_eq!(plc::tia_tags(&prj, &an.netlist), plc::tia_tags(&closed, &before.netlist), "{key}");
    }
    // The examples have what the comparison is about.
    assert!(points_differ && pins_differ && nets_part, "{points_differ} {pins_differ} {nets_part}");
}

/// With one wire number on both sides of its terminals a strip is numbered the same whether they are open or not.
#[test]
fn the_next_numbering_does_not_part_an_opened_terminal() {
    let mut closed = sample::demo_project();
    for strip in openecraft_core::strips::strip_tags(&closed) {
        closed.strips.entry(strip).or_default().same_number = true;
    }
    let numbered = |mut prj: Project| {
        let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
        let joined = wirenum::through(&prj, &wirenum::units(&prj, &open)).len();
        wirenum::renumber(&mut prj, &open, &nl, true);
        (joined, wirenum::wire_numbers(&prj, &open, None))
    };
    let (was, is) = (numbered(closed.clone()), numbered(opened(&closed)));
    assert!(was.0 > 0, "a terminal joins two connections");
    assert_eq!(was, is);
}
