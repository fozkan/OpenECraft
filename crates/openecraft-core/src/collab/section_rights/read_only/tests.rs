use super::super::tests::{plant, section, A, A2, B};
use super::*;
use crate::forms::ReportRoot;
use crate::model::panel::{Enclosure, PanelItem};
use crate::model::Wire;
use crate::netlist::Netlist;
use crate::tables::{self, TableKind};
use crate::{panel, plc, plugs, strips};
use openecraft_parts::access::Entry;

/// The plant with a wire of the cable `-W1` and one without a cable on page 9, which is outside "Cabinet A": `-W1` lies
/// between a device inside and one outside. `-K5` is placed nowhere; `-K1` and `-K9` are in the panel layout and have the
/// same part.
fn wired() -> Project {
    let mut prj = plant();
    prj.pages[2].wires = vec![Wire { id: 95, cable: "-W1".into(), ..Default::default() }, Wire { id: 96, ..Default::default() }];
    prj.devices.insert("-K5".into(), Default::default());
    prj.parts.push(crate::parts::Part { number: "R1".into(), ..Default::default() });
    for tag in ["-K1", "-K9"] {
        prj.devices.get_mut(tag).unwrap().parts.push(crate::parts::PartRef { number: "R1".into(), count: 1, ..Default::default() });
    }
    let item = |id: u64, tag: &str| PanelItem { id, tag: tag.into(), ..Default::default() };
    prj.layout.enclosures.push(Enclosure { id: 200, name: "A1".into(), items: vec![item(201, "-K1"), item(202, "-K9")], ..Default::default() });
    prj.normalize();
    prj.sync_device_ids();
    prj
}

fn held_by(prj: &mut Project, branch: &str, section: &str) {
    let limit = held::take(prj, branch, section).unwrap();
    held::hold(&mut prj.subprojects, limit);
}

/// The branch `a` of `prj` limited to "Cabinet A".
fn on_branch(mut prj: Project) -> Project {
    prj.subprojects.limit = Some(held::take(&prj, "a", "Cabinet A").unwrap());
    prj
}

/// The items of page `page` nothing of which may change.
fn shut(found: &ReadOnly, prj: &Project, page: usize) -> Vec<u64> {
    let p = &prj.pages[page];
    let ids = p.symbols.iter().map(|s| s.id).chain(p.wires.iter().map(|w| w.id)).chain(p.cable_defs.iter().map(|d| d.id));
    ids.filter(|id| found.item(p, *id).is_some()).collect()
}

fn texts(found: &ReadOnly, prj: &Project) -> Vec<u64> {
    prj.pages.iter().flat_map(|p| p.symbols.iter().filter(|s| found.texts(p.id, s).is_some())).map(|s| s.id).collect()
}

/// The answers are those of the guard: an edit of each kind is made and judged.
fn agrees(prj: &Project, found: &ReadOnly, refused: impl Fn(&Project) -> bool) {
    let check = |what: String, told: bool, edit: &dyn Fn(&mut Project)| {
        let mut next = prj.clone();
        edit(&mut next);
        next.sync_device_ids();
        assert_eq!(told, refused(&next), "{what}");
    };
    for (i, p) in prj.pages.iter().enumerate() {
        check(format!("draw on {}", p.id), found.page(p.id).is_some(), &|n| n.pages[i].wires.push(Wire { id: 9000, ..Default::default() }));
        // Told ahead only for what is on the page: that a device would leave the section with it the guard finds later.
        if found.keeps(p.id) {
            check(format!("delete {}", p.id), true, &|n| {
                n.pages.remove(i);
            });
        }
        for (k, s) in p.symbols.iter().enumerate() {
            check(format!("text of {}", s.id), found.texts(p.id, s).is_some(), &|n| n.pages[i].symbols[k].function_text = "new".into());
            check(format!("move {}", s.id), found.page(p.id).is_some(), &|n| n.pages[i].symbols[k].rot = 1);
        }
    }
    for tag in prj.device_tags() {
        check(format!("rename {tag}"), found.name(tag).is_some(), &|n| crate::ops::rename_device(n, tag, "-X77"));
    }
    for tag in prj.devices.keys() {
        check(format!("data of {tag}"), found.device(tag).is_some(), &|n| n.devices.get_mut(tag).unwrap().description = "new".into());
    }
    // Refused wherever it is drawn: a page may also decide the section of a device without a symbol or of a cable.
    let everywhere = |what: String, told: bool, edit: &dyn Fn(&mut Page)| {
        let refused_on = |p: &Page| {
            let mut next = prj.clone();
            next.pages.iter_mut().filter(|q| q.id == p.id).for_each(edit);
            next.sync_device_ids();
            refused(&next)
        };
        let mut open = prj.pages.iter().filter(|p| found.page(p.id).is_none()).peekable();
        if open.peek().is_some() {
            assert_eq!(told, open.all(refused_on), "{what}");
        }
    };
    for tag in prj.device_tags() {
        everywhere(format!("place {tag}"), found.symbols(tag).is_some(), &|p| p.symbols.push(SymbolInst { id: 9000, sym: "no".into(), tag: tag.into(), ..Default::default() }));
    }
    for c in &prj.cables {
        everywhere(format!("draw {}", c.tag), found.lines(&c.tag).is_some(), &|p| p.cable_defs.push(crate::model::CableDef { id: 9000, cable: c.tag.clone(), ..Default::default() }));
        check(format!("rename {}", c.tag), found.cable_name(&c.tag).is_some(), &|n| _ = crate::ops::rename_project_cable(n, c.id, "-W77").unwrap());
    }
    // Whatever the items of the layout are of, and whoever uses a part.
    check("the layout".into(), found.layout().is_some(), &|n| n.layout.enclosures[0].items[0].x += 10.0);
    check("a part".into(), found.parts().is_some(), &|n| n.parts[0].description = "new".into());
    check("PLC hardware".into(), found.plc().is_some(), &|n| n.plc.stations.push(Default::default()));
    check("a potential".into(), found.potentials().is_some(), &|n| n.potentials.push(Default::default()));
    check("an inspection result".into(), found.inspection().is_some(), &|n| n.inspection.header.inspector.push('x'));
    cells_agree(prj, found, &refused);
    lists_agree(prj, found, &check);
    for (i, c) in prj.cables.iter().enumerate() {
        check(format!("data of {}", c.tag), found.cable(&c.tag).is_some(), &|n| n.cables[i].cable_type = "new".into());
        check(format!("delete {}", c.tag), found.cable_row(&c.tag).is_some(), &|n| _ = crate::ops::remove_cable(n, i));
        check(format!("part of {}", c.tag), found.cable_part(&c.tag).is_some(), &|n| {
            n.cables[i].part = "P2".into();
            crate::ops::retarget_cable_part_references(n, &c.tag, &c.part, "P2");
        });
    }
}

/// What the panes of terminal strips, plugs and PLC cards change: made and judged.
fn lists_agree(prj: &Project, found: &ReadOnly, check: &impl Fn(String, bool, &dyn Fn(&mut Project))) {
    for strip in &strips::strip_tags(prj) {
        let list = strips::terminals(prj, strip);
        check(format!("spares of {strip}"), found.spares(prj, strip).is_some(), &|n| {
            panel::refitting(n, strip, |n| n.strips.entry(strip.clone()).or_default().spares += 1);
        });
        check(format!("jumper of {strip}"), found.device(strip).is_some(), &|n| strips::set_jumper(n, strip, &list[0].key, 7));
        if list.iter().any(|t| !prj.pages[t.page].symbols[t.sym].sort_key.is_empty()) {
            check(format!("sort {strip}"), found.sorts_strip(prj, strip, &list).is_some(), &|n| {
                n.strips.entry(strip.clone()).or_default();
                strips::set_order(n, strip, &[]);
            });
        }
        if !strips::renumbered(&list).is_empty() {
            check(format!("renumber {strip}"), found.renumbers(prj, &list).is_some(), &|n| _ = strips::renumber(n, strip));
        }
        for (i, (t, why)) in list.iter().zip(found.moves_terminals(prj, strip, &list)).enumerate() {
            for (terminal, before) in [true, false].iter().filter_map(|up| strips::step(prj, strip, i, *up)) {
                check(format!("move {terminal} of {strip}"), why.is_some(), &|n| strips::move_before(n, strip, &terminal, before.as_deref()).unwrap());
            }
            check(format!("designation of {}", t.id), found.terminal(prj, t).is_some(), &|n| strips::relabel(n, strip, t.page, t.sym, "77").unwrap());
            check(format!("level of {}", t.id), found.level(prj, &list, t).is_some(), &|n| strips::set_level(n, strip, t, 7).unwrap());
        }
    }
    for plug in &plugs::plug_tags(prj) {
        let pins = plugs::pins(prj, plug);
        let places: Vec<_> = pins.iter().map(|p| (p.page, p.sym)).collect();
        if pins.iter().any(|p| !prj.pages[p.page].symbols[p.sym].sort_key.is_empty()) {
            check(format!("sort {plug}"), found.sorts(prj, &places).is_some(), &|n| plugs::sort(n, plug));
        }
        let labels = plugs::designations(prj, plug);
        let units: Vec<usize> = pins.iter().map(|p| labels.iter().position(|l| *l == p.label).unwrap()).collect();
        let moves = found.moves(prj, &places, &units);
        for other in plugs::plug_tags(prj).iter().filter(|o| *o != plug) {
            check(format!("couple {plug} with {other}"), found.device(plug).or_else(|| found.device(other)).is_some(), &|n| plugs::couple(n, plug, other).unwrap());
        }
        for (i, label) in labels.iter().enumerate() {
            for (pin, before) in [true, false].iter().filter_map(|up| plugs::step(prj, plug, i, *up)) {
                check(format!("move {pin} of {plug}"), moves[units.iter().position(|u| labels[*u] == *label).unwrap()].is_some(), &|n| plugs::move_pin(n, plug, &pin, before.as_deref()).unwrap());
            }
        }
    }
    for st in &prj.plc.stations {
        check(format!("remove the station {}", st.name), found.station(prj, st.id).is_some(), &|n| crate::plc_hw::remove_station(n, &st.name));
        for r in &st.racks {
            check(format!("remove the rack {}", r.id), found.rack(prj, r.id).is_some(), &|n| {
                n.plc.stations.iter_mut().for_each(|s| s.racks.retain(|x| x.id != r.id));
                n.plc_cards.values_mut().filter(|c| c.rack == r.id).for_each(|c| c.rack = 0);
            });
        }
    }
    for card in &plc::cards(prj) {
        let mut next = prj.clone();
        if plc::readdress(&mut next, card) > 0 {
            check(format!("readdress {card}"), found.readdresses(prj, card).is_some(), &|n| _ = plc::readdress(n, card));
        }
        check(format!("start of {card}"), found.starts(prj, card).is_some(), &|n| {
            let mut data = n.plc_cards.get(card).cloned().unwrap_or_default();
            data.start_byte += 1;
            _ = plc::set_card(n, card, data);
        });
    }
    for p in plc::points(prj, &Netlist::build(prj, true)) {
        let (id, channel) = (p.id, p.channel_index);
        check(format!("address of {id} {channel:?}"), found.plc_point(prj, id, channel).is_some(), &|n| _ = plc::edit_point(n, &p, "I7.7", &p.symbolic, &p.function_text).unwrap());
        check(format!("symbolic of {id} {channel:?}"), found.plc_symbolic(prj, id, channel).is_some(), &|n| _ = plc::edit_point(n, &p, &p.address, "new", &p.function_text).unwrap());
    }
}

/// The values a cell of the table `kind` is given: where a value decides whether it is refused, several.
fn values(prj: &Project, kind: TableKind, column: usize) -> Vec<String> {
    let texts = |list: &[&str]| list.iter().map(|v| v.to_string()).collect::<Vec<_>>();
    match (kind, column) {
        (TableKind::Terminals, 0) => [texts(&["-Z7"]), strips::strip_tags(prj)].concat(),
        (TableKind::Connections, 6) => prj.cables.iter().map(|c| c.tag.clone()).chain([String::new()]).collect(),
        (TableKind::Connections, 7) => texts(&["1", "2", "7", ""]),
        (TableKind::Cables, 4) | (TableKind::Parts, 5) => texts(&["7"]),
        (TableKind::Parts, 6) => texts(&["24 V"]),
        (TableKind::Parts, 7) => texts(&["16 A"]),
        (TableKind::Parts, 11..=14) => texts(&["7", "8"]),
        (TableKind::Inspection, _) => texts(&["7", "OK"]),
        (TableKind::InspectionData, _) => texts(&["7", "TN-S", "2026-01-31", "OK"]),
        _ => texts(&["-Z7"]),
    }
}

/// Every cell of the tables: set to each of its [`values`] and judged. A cell is read only when all are refused, and what
/// [`ReadOnly::entry`] tells of a value is what the guard does.
fn cells_agree(prj: &Project, found: &ReadOnly, refused: &impl Fn(&Project) -> bool) {
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    let units = tables::ViewUnits::new();
    let mut differ = Vec::new();
    for kind in TableKind::ALL {
        let rows = tables::rows_in(prj, &nl, &open, kind, &units);
        assert!(!rows.is_empty() || !matches!(kind, TableKind::Devices | TableKind::Cables | TableKind::Pages | TableKind::Parts), "{kind:?}");
        let editable = kind.columns().iter().map(|c| c.editable).chain(tables::property_columns(prj, kind, &units).into_iter().map(|c| c.editable));
        for (column, _) in editable.enumerate().filter(|(_, editable)| *editable) {
            for row in &rows {
                if (kind, column) == (TableKind::Devices, 1) && !prj.pages.iter().any(|p| p.symbols.iter().any(|s| s.tag == row.key)) {
                    assert!(tables::set_cell(&mut prj.clone(), &open, kind, &row.key, column, "-Z7", &units).is_err(), "{} has no symbol for a function text", row.key);
                    continue;
                }
                let mut answers = Vec::new();
                for value in values(prj, kind, column) {
                    let mut next = prj.clone();
                    match tables::set_cell(&mut next, &open, kind, &row.key, column, &value, &units) {
                        Ok(true) => {}
                        // Not a value of this cell, or the one it has.
                        _ => continue,
                    }
                    next.sync_device_ids();
                    let refused = refused(&next);
                    if found.entry(prj, &open, kind, row, column, &value).is_some() != refused {
                        differ.push(format!("{kind:?} {} {column} {value:?}: refused {refused}", row.key));
                    }
                    answers.push(refused);
                }
                assert!(!answers.is_empty(), "{kind:?} {} {column}", row.key);
                if found.cell(prj, &open, kind, row, column).is_some() != answers.iter().all(|r| *r) {
                    differ.push(format!("{kind:?} {} {column}: {answers:?}", row.key));
                }
            }
        }
    }
    assert!(differ.is_empty(), "{differ:#?}");
}

#[test]
fn a_branch_shows_what_is_outside_its_section() {
    let prj = on_branch(wired());
    let found = held::read_only(&prj);
    assert_eq!((found.page(A), found.page(A2)), (None, None));
    let why = found.page(B).unwrap();
    assert!(why.contains('9') && why.contains("Cabinet A") && why.contains("branch"), "{why}");
    assert!(found.keeps(B) && !found.keeps(A2));
    // The contact of -K1 on page 9 keeps its texts, the wire of -W1 its cable; the rest of the page is closed.
    assert_eq!(shut(&found, &prj, 2), [91, 96, 94]);
    // A contact of the outside device on a page of the section: its texts may change there, its device not.
    assert_eq!(texts(&found, &prj), [91]);
    assert!(found.data_of(&prj.pages[0].symbols[1]).unwrap().contains("-K9"));
    agrees(&prj, &found, |next| held::refused(&prj, next, "edit").is_some());
}

#[test]
fn the_project_shows_what_branches_hold_until_they_give_it_back() {
    let mut prj = wired();
    assert_eq!(held::read_only(&prj), ReadOnly::default());
    prj.forms.view_defs.push(section("K9", ReportRoot::Device, "device.tag = \"-K9\""));
    held_by(&mut prj, "a", "Cabinet A");
    held_by(&mut prj, "b", "K9");
    let found = held::read_only(&prj);
    // Each reason names the one section and branch that holds the object.
    assert!(found.page(A).unwrap().contains("Cabinet A (a)") && !found.page(A).unwrap().contains("K9 (b)"));
    assert!(found.device("-K9").unwrap().contains("K9 (b)"));
    assert_eq!(found.page(B), None, "devices held on it do not close a page");
    assert!(found.keeps(B), "but it cannot be deleted with them");
    assert_eq!(texts(&found, &prj), [11, 12, 13, 91, 92]);
    agrees(&prj, &found, |next| held::refused(&prj, next, "edit").is_some());

    held::release(&mut prj.subprojects, "b");
    let found = held::read_only(&prj);
    assert_eq!(texts(&found, &prj), [11, 13, 92], "-K9 is the project's again, on the held page too");
    assert_eq!(shut(&found, &prj, 0), [11, 13, 14]);
    agrees(&prj, &found, |next| held::refused(&prj, next, "edit").is_some());
    held::release(&mut prj.subprojects, "a");
    assert_eq!(held::read_only(&prj), ReadOnly::default());
}

#[test]
fn rights_on_a_section_show_what_the_server_refuses() {
    let prj = wired();
    let of = |entries: &[(&str, &[ProjectRight])]| {
        let entries = entries.iter().map(|(scope, rights)| Entry { scope: scope.to_string(), rights: rights.iter().copied().collect(), deny: false }).collect();
        SectionRights::of(&Access { entries }, "Plant").unwrap()
    };
    let agrees = |rights: &SectionRights| {
        let found = rights.read_only(&prj);
        agrees(&prj, &found, |next| rights.admit(&prj, &mut next.clone()).is_err());
        found
    };
    let (pages, data) = (ProjectRight::EditPages, ProjectRight::EditProject);
    let found = agrees(&of(&[("Plant/Cabinet A", &[pages, data])]));
    assert!(found.page(B).unwrap().contains("Cabinet A") && found.page(A).is_none());
    assert!(found.keeps(B) && !found.keeps(A2));
    assert_eq!(shut(&found, &prj, 2), [91, 96, 94]);
    // The data of the whole project beside the pages of a section: the devices drawn outside stay editable.
    let found = agrees(&of(&[("Plant", &[data]), ("Plant/Cabinet A", &[pages])]));
    assert!(found.page(B).is_some() && found.device("-K9").is_none());
    assert_eq!(shut(&found, &prj, 2), Vec::<u64>::new());
    let whole = of(&[("Plant", &[pages, data]), ("Plant/Cabinet A", &[pages])]);
    assert_eq!(whole.read_only(&prj), ReadOnly::default());
    // Told to the editor as they are.
    let told = serde_json::to_string(&whole).unwrap();
    assert_eq!(serde_json::from_str::<SectionRights>(&told).unwrap(), whole);
}

#[test]
fn a_device_without_data_is_renamed_with_the_right_on_its_pages() {
    let mut prj = wired();
    ["-K1", "-K9"].iter().for_each(|tag| _ = prj.devices.remove(*tag));
    let placed = prj.clone();
    prj.layout.enclosures[0].items.iter_mut().for_each(|i| i.set_tag(""));
    let judged = |prj: &Project, pages: Option<&str>, data: Option<&str>| {
        let of = |s: Option<&str>| s.map(|s| if s.is_empty() { vec![] } else { vec![s.to_string()] });
        let rights = SectionRights { pages: of(pages), data: of(data), review: true };
        let found = rights.read_only(prj);
        agrees(prj, &found, |next| rights.admit(prj, &mut next.clone()).is_err());
        ["-K1", "-K2", "-K9"].map(|tag| found.name(tag).is_some())
    };
    let kept = |pages: Option<&str>, data: Option<&str>| judged(&prj, pages, data);
    // -K2 has data, which needs the other right.
    assert_eq!(kept(Some("Cabinet A"), Some("")), [false, true, true]);
    assert_eq!(kept(None, Some("Cabinet A")), [false; 3]);
    // The symbols are of the pages, whatever right there is on the data.
    assert_eq!(kept(Some("Cabinet A"), None), [false, false, true]);
    // An item in the panel layout is renamed with a device both rights hold, else it needs the right on the layout.
    assert_eq!(judged(&placed, Some("Cabinet A"), Some("")), [true, true, true]);
    assert_eq!(judged(&placed, None, Some("Cabinet A")), [false, false, true]);
}

#[test]
fn a_cable_drawn_or_named_elsewhere_is_not_deleted_and_keeps_its_part() {
    use crate::model::plc_hw::BusConnection;
    let judged = |prj: &Project, pages: Option<&str>, data: Option<&str>| {
        let of = |s: Option<&str>| s.map(|s| if s.is_empty() { vec![] } else { vec![s.to_string()] });
        let rights = SectionRights { pages: of(pages), data: of(data), review: true };
        let found = rights.read_only(prj);
        agrees(prj, &found, |next| rights.admit(prj, &mut next.clone()).is_err());
        [found.cable_name("-W1"), found.cable_row("-W1"), found.cable_part("-W1")].map(|why| why.is_some())
    };
    // -W1 belongs to the section; its wire on page 9 would lose it.
    let mut inside = wired();
    inside.pages[2].wires.remove(0);
    for (prj, kept) in [(wired(), true), (inside.clone(), false)] {
        let prj = on_branch(prj);
        let found = held::read_only(&prj);
        assert_eq!((found.cable("-W1"), found.cable_row("-W1").is_some()), (None, kept));
        agrees(&prj, &found, |next| held::refused(&prj, next, "edit").is_some());
    }
    // A bus connection is data of the whole project.
    let mut bus = inside;
    bus.plc.connections.push(BusConnection { cable: "-W1".into(), ..Default::default() });
    assert_eq!(judged(&bus, Some("Cabinet A"), Some("Cabinet A")), [true, true, false]);
    assert_eq!(judged(&bus, None, Some("")), [true; 3]);
    assert_eq!(judged(&bus, None, None), [false; 3]);
    // So are the field routes and the harnesses; a harness keeps the cable by its id, whatever its name.
    let mut field = bus.clone();
    field.plc.connections.clear();
    field.field.routes.push(crate::model::field::RouteDef { cable: "-W1".into(), ..Default::default() });
    assert_eq!(judged(&field, Some("Cabinet A"), Some("Cabinet A")), [true, true, false]);
    let mut harness = bus.clone();
    harness.plc.connections.clear();
    let line = harness.cables.iter().find(|c| c.tag == "-W1").unwrap().id;
    harness.harnesses.push(crate::model::harness::Harness { lines: vec![line], ..Default::default() });
    assert_eq!(judged(&harness, Some("Cabinet A"), Some("Cabinet A")), [false, true, false]);
    // A symbol of -W9 on page 9 names its part, which the right on the data alone does not change.
    let mut part = wired();
    let mut s = SymbolInst { id: 97, sym: "coil".into(), tag: "-W9".into(), ..Default::default() };
    s.values.set_cable("-W9");
    s.values.insert("function.part_number".into(), "P1".into());
    part.pages[2].symbols.push(s);
    part.cables.iter_mut().find(|c| c.tag == "-W9").unwrap().part = "P1".into();
    // -W8 is there as a symbol alone.
    part.cables.push(crate::model::Cable { id: 98, tag: "-W8".into(), ..Default::default() });
    let mut s = SymbolInst { id: 99, sym: "coil".into(), tag: "-W8".into(), ..Default::default() };
    s.values.set_cable("-W8");
    part.pages[2].symbols.push(s);
    let rights = SectionRights { pages: Some(vec!["Cabinet A".into()]), data: None, review: true };
    let found = rights.read_only(&part);
    assert!(found.cable("-W8").is_none() && found.cable_name("-W8").is_some() && found.cable_row("-W8").is_some());
    assert!(found.cable("-W9").is_none() && found.cable_part("-W9").unwrap().contains("Cabinet A"));
    agrees(&part, &found, |next| rights.admit(&part, &mut next.clone()).is_err());
}

#[test]
fn a_section_whose_filter_fails_shows_everything_read_only() {
    let mut prj = wired();
    prj.forms.view_defs[0].filter = "device.tag =".into();
    let rights = SectionRights { pages: Some(vec!["Cabinet A".into()]), data: None, review: true };
    let found = rights.read_only(&prj);
    assert!(found.page(A).is_some() && found.keeps(A) && found.device("-K1").is_some());
    assert_eq!(shut(&found, &prj, 2).len(), 5);
    assert!(found.texts(A, &prj.pages[0].symbols[0]).is_some());
}

/// [`wired`] with terminal strips, plugs, PLC cards and connections on the pages of "Cabinet A" and on page 9: `-X4`,
/// `-X1` and the plug `-XP1` are on both, `-X3` is inside, `-X2` outside; `-X4` is in the panel layout with its length.
fn engineered() -> Project {
    use crate::geom::p;
    use crate::model::plc_hw::ChannelBinding;
    use crate::model::ConnDef;
    let mut prj = wired();
    let mut place = |page: usize, id: u64, sym: &str, x: f32, tag: &str, label: &str, key: &str| {
        prj.pages[page].symbols.push(SymbolInst { id, sym: sym.into(), pos: p(x, 104.0), tag: tag.into(), label: label.into(), sort_key: key.into(), ..Default::default() });
    };
    let keys = crate::sort_key::spread(4);
    // The last terminal of -X1 has no key, all of -X4 have one; two of -X3 are drawn with one designation.
    for (page, id, tag, label, key) in [
        (0, 301, "-X1", "1", keys[0].as_str()), (0, 302, "-X1", "2", keys[1].as_str()), (2, 303, "-X1", "5", ""),
        (2, 311, "-X2", "1", ""), (2, 312, "-X2", "4", ""),
        (1, 321, "-X3", "1", &keys[0]), (1, 322, "-X3", "3", &keys[1]), (1, 323, "-X3", "3", &keys[2]),
        (0, 331, "-X4", "1", &keys[0]), (0, 332, "-X4", "2", &keys[1]), (2, 333, "-X4", "3", &keys[2]), (2, 334, "-X4", "6", &keys[3]),
    ] {
        place(page, id, "term", 40.0 + (id % 100) as f32 * 5.0, tag, label, key);
    }
    for (page, id, label, key) in [(0, 341, "1", &keys[0]), (0, 342, "2", &keys[1]), (2, 343, "3", &keys[2])] {
        place(page, id, "plug_f", 300.0 + (id % 10) as f32 * 10.0, "-XP1", label, key);
    }
    // Counterparts for it, one inside and one outside.
    place(1, 344, "plug_m", 380.0, "-XP2", "1", "");
    place(2, 345, "plug_m", 380.0, "-XP3", "3", "");
    for (page, id, tag, label) in [(0, 351, "-A5", "I0.0"), (0, 352, "-A5", "I0.1"), (2, 353, "-A5", "I0.2"), (1, 354, "-A7", "I4.0"), (2, 355, "-A8", "I8.0")] {
        place(page, id, "plc_in", 60.0 + (id % 10) as f32 * 15.0, tag, label, "");
    }
    place(0, 361, "intr", 20.0, "", "L+", "");
    place(2, 362, "intr", 20.0, "", "L+", "");
    // Channel 1 of the card -A6 is shown on both pages.
    let channel = |i: u16| crate::symbols::PlcChannelDef { key: format!("ch{i}"), index: i + 4, input: Some(true), ..Default::default() };
    prj.symbols.push(crate::symlib::UserSymbol { key: "user:card".into(), func: crate::symbols::Func::Plc, plc_channels: vec![channel(0), channel(1)], ..Default::default() });
    for (page, id) in [(0, 371), (2, 372)] {
        let mut s = SymbolInst { id, sym: "user:card".into(), tag: "-A6".into(), pos: p(250.0, 200.0), ..Default::default() };
        s.plc_bindings.insert(1, ChannelBinding { group: "a".into(), primary: page == 0, ..Default::default() });
        prj.pages[page].symbols.push(s);
    }
    // Connection points of the terminals: 4 mm above and below them.
    let wire = |id: u64, from: (f32, f32), to: (f32, f32), cable: &str| Wire { id, a: p(from.0, from.1), b: p(to.0, to.1), cable: cable.into(), ..Default::default() };
    let at = |id: u64| 40.0 + (id % 100) as f32 * 5.0;
    prj.pages[0].symbols.iter_mut().filter(|s| s.sym == "intr").for_each(|s| s.pos.y = 90.0);
    prj.pages[2].symbols.iter_mut().filter(|s| s.sym == "intr").for_each(|s| s.pos.y = 90.0);
    prj.pages[0].wires.extend([
        wire(401, (20.0, 90.0), (at(331), 100.0), ""),
        wire(402, (at(301), 108.0), (at(302), 108.0), ""),
        wire(403, (at(301), 100.0), (at(302), 100.0), "-W1"),
        wire(404, (at(331), 108.0), (at(332), 108.0), "-W9"),
    ]);
    prj.pages[1].wires.extend([wire(411, (at(321), 100.0), (at(322), 100.0), ""), wire(412, (at(321), 108.0), (at(322), 108.0), "-W9")]);
    prj.pages[2].wires.extend([
        wire(421, (20.0, 90.0), (at(333), 100.0), ""),
        wire(422, (at(311), 108.0), (at(312), 108.0), ""),
        wire(423, (at(311), 100.0), (at(312), 100.0), "-W1"),
        wire(424, (at(333), 108.0), (at(334), 108.0), "-W9"),
    ]);
    // Points placed by hand on wires of the connections 402 and 423.
    let middle = |a: u64, b: u64, y: f32| p((at(a) + at(b)) / 2.0, y);
    prj.pages[0].conn_defs.push(ConnDef { id: 431, pos: middle(301, 302, 108.0), line: 402, number: "5".into(), color: "BK".into(), ..Default::default() });
    prj.pages[2].conn_defs.push(ConnDef { id: 432, pos: middle(311, 312, 100.0), line: 423, cable: "-W1".into(), ..Default::default() });
    for tag in ["-X4", "-A5", "-A7", "-A8"] {
        prj.devices.insert(tag.into(), Default::default());
    }
    // The station S1 has the card -A7, S2 one inside and one outside.
    for (id, name) in [(501, "S1"), (503, "S2")] {
        let racks = vec![crate::plc_hw::Rack { id: id + 1, number: "0".into(), ..Default::default() }];
        prj.plc.stations.push(crate::plc_hw::Station { id, name: name.into(), racks, ..Default::default() });
    }
    for (card, station) in [("-A5", 503), ("-A7", 501), ("-A8", 503)] {
        prj.plc_cards.insert(card.into(), crate::model::PlcCard { station, rack: station + 1, ..Default::default() });
    }
    prj.cables.iter_mut().find(|c| c.tag == "-W9").unwrap().cores = "1 2".into();
    prj.next_id = 10_000;
    prj.normalize();
    let terminal = crate::parts::FunctionTemplate { kind: crate::parts::FnKind::Terminal, ..Default::default() };
    prj.parts.push(crate::parts::Part { number: "T1".into(), functions: vec![terminal], ..Default::default() });
    let w = strips::strip_length(&prj, "-X4");
    prj.layout.enclosures[0].items.push(PanelItem { id: 203, tag: "-X4".into(), part: "T1".into(), w, h: 40.0, ..Default::default() });
    prj.normalize();
    prj.sync_device_ids();
    assert!(panel::follows_blocks(&prj, "-X4") && !panel::follows_blocks(&prj, "-X1"));
    prj
}

#[test]
fn a_branch_shows_the_terminals_plugs_points_and_connections_it_may_not_change() {
    let prj = on_branch(engineered());
    let found = held::read_only(&prj);
    let list = strips::terminals(&prj, "-X4");
    let moves: Vec<bool> = found.moves_terminals(&prj, "-X4", &list).iter().map(Option::is_some).collect();
    assert_eq!(moves, [false, false, true, true], "the terminals on page 9 stay in their places");
    assert!(found.moves_terminals(&prj, "-X1", &strips::terminals(&prj, "-X1")).iter().all(Option::is_some), "one on page 9 has no key yet");
    assert!(found.starts(&prj, "-A7").is_none() && found.starts(&prj, "-A8").is_some());
    agrees(&prj, &found, |next| held::refused(&prj, next, "edit").is_some());
}

#[test]
fn the_project_shows_the_terminals_plugs_points_and_connections_branches_hold() {
    let mut prj = engineered();
    prj.forms.view_defs.push(section("X", ReportRoot::Device, "device.tag = \"-X4\" or device.tag = \"-A5\""));
    held_by(&mut prj, "b", "X");
    let found = held::read_only(&prj);
    agrees(&prj, &found, |next| held::refused(&prj, next, "edit").is_some());
    let mut prj = engineered();
    held_by(&mut prj, "a", "Cabinet A");
    let found = held::read_only(&prj);
    agrees(&prj, &found, |next| held::refused(&prj, next, "edit").is_some());
}

#[test]
fn rights_on_a_section_show_the_terminals_plugs_points_and_connections_the_server_refuses() {
    let prj = engineered();
    for (pages, data, review) in [(Some("Cabinet A"), Some("Cabinet A"), false), (Some("Cabinet A"), None, true), (None, Some("Cabinet A"), true), (Some("Cabinet A"), Some(""), false)] {
        let of = |s: Option<&str>| s.map(|s| if s.is_empty() { vec![] } else { vec![s.to_string()] });
        let rights = SectionRights { pages: of(pages), data: of(data), review };
        let found = rights.read_only(&prj);
        assert_eq!(found.inspection().is_some(), !review);
        agrees(&prj, &found, |next| rights.admit(&prj, &mut next.clone()).is_err());
    }
}

/// The circuits of the demo project: their results are data of the whole project, which a branch does not change.
#[test]
fn a_branch_shows_the_inspection_results_read_only() {
    let mut prj = crate::sample::demo_project();
    let first = prj.pages[0].name.clone();
    prj.forms.view_defs.push(section("First", ReportRoot::Page, &format!("page.name = \"{first}\"")));
    let limit = held::take(&prj, "a", "First").unwrap();
    prj.subprojects.limit = Some(limit);
    let found = held::read_only(&prj);
    let open = Netlist::build(&prj, false);
    let rows = tables::rows(&prj, &Netlist::build(&prj, true), &open, TableKind::Inspection);
    let remark = TableKind::Inspection.column("Remark").unwrap();
    let mut next = prj.clone();
    assert_eq!(tables::set_cell(&mut next, &open, TableKind::Inspection, &rows[0].key, remark, "x", &tables::ViewUnits::new()), Ok(true));
    assert_eq!(found.cell(&prj, &open, TableKind::Inspection, &rows[0], remark), held::refused(&prj, &next, "edit").as_deref());
    assert!(found.inspection().is_some());
}

/// Nothing is asked of the pages while no section limits the project.
#[test]
fn a_project_without_sections_keeps_nothing() {
    let prj = engineered();
    let found = held::read_only(&prj);
    assert!(found.is_empty());
    agrees(&prj, &found, |next| held::refused(&prj, next, "edit").is_some());
}

/// An outdated macro box is left out of an update exactly when the guard refuses the update of it alone.
#[test]
fn an_update_of_macro_boxes_leaves_out_the_kept_ones() {
    use crate::macro_boxes;
    use crate::macros::{from_selection, MacroKind, MacroLibrary};
    let mut prj = wired();
    let mut lib = MacroLibrary::default();
    // The coil of -K2 is shown a second time on the page outside.
    let again = SymbolInst { id: 99, function: 13, pos: crate::geom::p(200.0, 200.0), ..prj.pages[0].symbols[2].clone() };
    prj.pages[2].symbols.push(again);
    // One box around each symbol, all outdated.
    for page in [0, 2] {
        let items: Vec<u64> = prj.pages[page].symbols.iter().map(|s| s.id).collect();
        for id in items {
            let name = format!("Box {id}");
            let mut m = from_selection(&prj.pages[page], &[id].into(), &name);
            m.kind = MacroKind::Window;
            lib.upsert(m);
            prj.pages[page].macro_boxes.push(crate::model::macro_box::MacroBox { id: 2000 + id, name, items: vec![id], source: 1, ..Default::default() });
        }
    }
    prj.next_id = 5000;
    prj.normalize();
    // The core of a cable outside, and a wire of a harness, end at the coil of -K1: its new symbol gets a new id.
    let end = crate::model::connection::ConnectionKey::new((11, 0), (13, 0));
    let mut cored = prj.clone();
    let line = cored.cables.iter_mut().find(|c| c.tag == "-W9").unwrap();
    line.core_rows.push(crate::model::line::Core { id: 98, name: "1".into(), connection: Some(end), ..Default::default() });
    let mut harness = prj.clone();
    harness.harnesses.push(crate::model::harness::Harness { id: 97, tag: "-WH1".into(), wires: vec![end], ..Default::default() });
    // A macro that brings a part the project does not have.
    let mut parted = lib.clone();
    parted.macros.iter_mut().find(|m| m.name == "Box 11").unwrap().clip.parts.push(crate::parts::Part { number: "New".into(), ..Default::default() });
    let mut held = prj.clone();
    held.forms.view_defs.push(section("K9", ReportRoot::Device, "device.tag = \"-K9\""));
    held_by(&mut held, "b", "K9");
    let mut held_cable = cored.clone();
    held_cable.forms.view_defs.push(section("W9", ReportRoot::Cable, "cable.tag = \"-W9\""));
    held_by(&mut held_cable, "b", "W9");
    let on = |prj: &Project| on_branch(prj.clone());
    for (prj, lib, first) in [(on(&prj), &lib, false), (held, &lib, false), (on(&cored), &lib, true), (held_cable, &lib, true), (on(&harness), &lib, true), (on(&prj), &parted, true)] {
        let found = held::read_only(&prj);
        let (kept, told) = kept_boxes(&prj, lib, None, &[&found]);
        assert_eq!(kept.contains(&2011), first, "{kept:?}");
        assert_eq!(told.map(|t| t.0), Some(kept.len()));
        assert!(!kept.is_empty() && (first || kept.len() < 6), "{kept:?}");
        for (_, b) in macro_boxes::all(&prj) {
            let mut next = prj.clone();
            assert_eq!(macro_boxes::update_macro(&mut next, lib, Some(&b.name)).updated, 1);
            next.sync_device_ids();
            assert_eq!(kept.contains(&b.id), held::refused(&prj, &next, "edit").is_some(), "{}", b.name);
        }
        let mut next = prj.clone();
        let done = macro_boxes::update_except(&mut next, lib, None, &kept);
        next.sync_device_ids();
        assert_eq!((done.held, done.updated), (kept.len(), 6 - kept.len()));
        assert_eq!(held::refused(&prj, &next, "edit"), None);
    }
}

/// The project with a macro with a parameter around each symbol of the pages 1 and 9, which it keeps, and those macros.
fn with_parameters() -> (Project, crate::macros::MacroLibrary) {
    use crate::macros::{from_selection, MacroKind, MacroLibrary};
    let (mut prj, mut lib) = (wired(), MacroLibrary::default());
    for page in [0, 2] {
        for id in prj.pages[page].symbols.iter().map(|s| s.id).collect::<Vec<_>>() {
            let mut m = from_selection(&prj.pages[page], &[id].into(), &format!("Box {id}"));
            m.kind = MacroKind::Window;
            m.parameters = serde_json::from_value(serde_json::json!([{ "name": "size", "default": "1" }])).unwrap();
            crate::macro_boxes::record(&mut prj, page, &m, &Default::default(), &[id].into());
            lib.upsert(m);
        }
    }
    prj.sync_device_ids();
    (prj, lib)
}

/// A branch may not change the macros the project keeps, which are data of the whole project.
#[test]
fn a_branch_leaves_the_macros_the_project_keeps() {
    use crate::macro_boxes;
    let (prj, mut lib) = with_parameters();
    let update = |prj: &Project, lib: &crate::macros::MacroLibrary| {
        let (kept, told) = kept_boxes(prj, lib, None, &[&held::read_only(prj)]);
        let mut next = prj.clone();
        let done = macro_boxes::update_except(&mut next, lib, None, &kept);
        next.sync_device_ids();
        assert_eq!(held::refused(prj, &next, "edit"), None);
        (done.held, done.updated, told.map(|t| t.0), next.component_classes != prj.component_classes)
    };
    // A description changes no box.
    lib.macros[0].description = "Newer".into();
    assert_eq!(update(&prj, &lib), (0, 0, None, true));
    assert_eq!(update(&on_branch(prj.clone()), &lib), (0, 0, None, false));
    // One a standard of the project has is not taken from the library, so nothing is kept back.
    let mut acme = prj.clone();
    acme.standards.order = vec!["acme".into()];
    acme.standards.libraries.entry("acme".into()).or_default().component_class = prj.component_classes.clone();
    assert_eq!(kept_boxes(&on_branch(acme.clone()), &lib, None, &[&held::read_only(&on_branch(acme.clone()))]), Default::default());
    assert_eq!(update(&acme, &lib), (0, 0, None, false));
    lib.macros[0].clip.symbols[0].rot = 1;
    assert_eq!(update(&prj, &lib), (0, 1, None, true));
    assert_eq!(update(&on_branch(prj), &lib), (1, 0, Some(1), false));
}

/// An update brings the macros a configuration can contain, but not on a branch.
#[test]
fn a_branch_brings_no_macro_a_configuration_lacks() {
    use crate::macro_boxes;
    use crate::model::config::ConfigInstance;
    let (mut prj, lib) = with_parameters();
    let macro_name = lib.macros[0].name.clone();
    prj.component_classes.retain(|k| k.name != macro_name);
    prj.configuration.instances.push(ConfigInstance { id: 6000, name: "North".into(), macro_name: macro_name.clone(), ..Default::default() });
    for (prj, brought) in [(prj.clone(), true), (on_branch(prj), false)] {
        let (kept, _) = kept_boxes(&prj, &lib, None, &[&held::read_only(&prj)]);
        let mut next = prj.clone();
        macro_boxes::update_except(&mut next, &lib, None, &kept);
        assert_eq!(crate::macros::kept(&next, &macro_name).is_some(), brought);
        assert_eq!(held::refused(&prj, &next, "edit"), None);
    }
}

/// The macros of [`with_parameters`] change in place, so less is kept than when a box is drawn anew: again exactly what the
/// guard refuses.
#[test]
fn an_update_in_place_leaves_out_the_kept_boxes() {
    use crate::macro_boxes;
    use crate::macro_class::MacroClassExt;
    use crate::macros::Macro;
    use crate::model::macro_class::{Binding, ChildKind};
    let (mut prj, old) = with_parameters();
    // The coil of -K2 is shown a second time on the page outside.
    let again = SymbolInst { id: 999, function: 13, pos: crate::geom::p(200.0, 200.0), ..prj.pages[0].symbols[2].clone() };
    prj.pages[2].symbols.push(again);
    prj.next_id = 5000;
    prj.normalize();
    prj.sync_device_ids();
    let mut held = prj.clone();
    held_by(&mut held, "b", "Cabinet A");
    let mut held_device = prj.clone();
    held_device.forms.view_defs.push(section("K9", ReportRoot::Device, "device.tag = \"-K9\""));
    held_by(&mut held_device, "b", "K9");
    let bind = |m: &mut Macro, property: &str| {
        m.name_children();
        let child = m.children.iter().find(|(_, c)| c.kind == ChildKind::Symbol).unwrap().0.clone();
        m.bindings.push(Binding { child, property: property.into(), value: "\"new\"".into() });
    };
    let turned = |m: &mut Macro| m.clip.symbols[0].rot = 1;
    let described = |m: &mut Macro| bind(m, "device.description");
    let texts = |m: &mut Macro| m.clip.symbols[0].function_text = "new".into();
    let more = |m: &mut Macro| {
        let mut other = m.clip.symbols[0].clone();
        (other.id, other.tag, other.pos) = (70, "-K70".into(), crate::geom::p(300.0, 0.0));
        m.clip.symbols.push(other);
        m.name_children();
    };
    type Change<'a> = (&'a str, &'a dyn Fn(&mut Macro));
    let changes: [Change; 4] = [("turned", &turned), ("described", &described), ("texts", &texts), ("a symbol more", &more)];
    for (what, change) in changes {
        let mut lib = old.clone();
        lib.macros.iter_mut().for_each(change);
        for (scope, prj) in [("branch", on_branch(prj.clone())), ("held", held.clone()), ("held device", held_device.clone())] {
            // As the project has it once it took the macros elsewhere: a branch may not take them itself.
            let mut taken = prj.clone();
            lib.macros.iter().for_each(|m| crate::macros::keep(&mut taken, m));
            for (kept_new, prj) in [(false, &prj), (true, &taken)] {
                let found = held::read_only(prj);
                let (kept, told) = kept_boxes(prj, &lib, None, &[&found]);
                let boxes: Vec<u64> = macro_boxes::all(prj).iter().map(|(_, b)| b.id).collect();
                assert_eq!(told.map_or(0, |t| t.0), boxes.iter().filter(|id| kept.contains(id)).count());
                for (_, b) in macro_boxes::all(prj) {
                    let mut next = prj.clone();
                    assert_eq!(macro_boxes::update_macro(&mut next, &lib, Some(&b.name)).updated, 1);
                    next.sync_device_ids();
                    let refused = held::refused(prj, &next, "edit");
                    assert_eq!(kept.contains(&b.id), refused.is_some(), "{what}, {scope}, {kept_new}: {} {refused:?}", b.name);
                }
                let mut next = prj.clone();
                let done = macro_boxes::update_except(&mut next, &lib, None, &kept);
                next.sync_device_ids();
                assert_eq!(held::refused(prj, &next, "edit"), None, "{what}, {scope}, {kept_new}");
                assert_eq!(done.held + done.updated, boxes.len());
                let redrawn = |id: u64| prj.pages.iter().zip(&next.pages).any(|(a, b)| a != b && a.symbols.iter().any(|s| s.id == id));
                // Changed in place, the function shown on the page outside stays that function.
                if what == "turned" && scope == "branch" && kept_new {
                    assert!(redrawn(13) && next.pages[2] == prj.pages[2], "{kept:?}");
                }
            }
        }
    }
}

#[test]
fn a_file_read_into_a_table_is_accepted_without_the_kept_cells() {
    let prj = on_branch(engineered());
    let found = held::read_only(&prj);
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let keeps = |prj: &Project, row: &tables::Row, column: usize, value: &str| found.entry(prj, &open, TableKind::Terminals, row, column, value).map(str::to_string);
    let mut next = prj.clone();
    // A designation inside and one outside, a strip inside for a terminal inside and a strip outside for another.
    let file = "Key;Strip;Terminal\n301;-X1;9\n311;-X2;9\n321;-X4;1\n322;-X2;3\n";
    let done = tables::apply_file(&mut next, &nl, &open, TableKind::Terminals, file.as_bytes(), &keeps).unwrap();
    assert_eq!((done.changed, done.problems.len(), done.kept.as_ref().map(|k| k.0)), (2, 0, Some(2)), "{done:?}");
    next.sync_device_ids();
    assert_eq!(held::refused(&prj, &next, "edit"), None);
}

/// [`engineered`] with cores on the connections of `-W1`: the wire 403 has core 1, 2 and 3 are free, as is 1 of `-W9`.
fn cored() -> Project {
    let mut prj = engineered();
    prj.cables.iter_mut().find(|c| c.tag == "-W1").unwrap().cores = "1 2 3".into();
    let open = Netlist::build(&prj, false);
    assert_eq!(tables::set_cell(&mut prj, &open, TableKind::Connections, "403", 7, "1", &tables::ViewUnits::new()), Ok(true));
    prj
}

/// `prj` on a branch of "Cabinet A", and with that section and another held in the project.
fn limited(prj: &Project) -> [Project; 3] {
    let mut held = prj.clone();
    held_by(&mut held, "a", "Cabinet A");
    let mut cable = prj.clone();
    cable.forms.view_defs.push(section("W9", ReportRoot::Cable, "cable.tag = \"-W9\""));
    held_by(&mut cable, "b", "W9");
    [on_branch(prj.clone()), held, cable]
}

#[test]
fn the_cores_of_a_cable_are_told_as_they_are_refused() {
    let prj = cored();
    for prj in limited(&prj) {
        agrees(&prj, &held::read_only(&prj), |next| held::refused(&prj, next, "edit").is_some());
    }
    for (pages, data) in [(Some("Cabinet A"), None), (None, Some("Cabinet A")), (Some("Cabinet A"), Some(""))] {
        let of = |s: Option<&str>| s.map(|s| if s.is_empty() { vec![] } else { vec![s.to_string()] });
        let rights = SectionRights { pages: of(pages), data: of(data), review: true };
        agrees(&prj, &rights.read_only(&prj), |next| rights.admit(&prj, &mut next.clone()).is_err());
    }
}

/// A value refused in one row alone is left out of a change of many: the others are accepted as one.
#[test]
fn a_replacement_in_many_rows_leaves_out_those_its_value_is_refused_in() {
    let units = tables::ViewUnits::new();
    let mut kept = BTreeMap::new();
    for (at, prj) in limited(&cored()).into_iter().enumerate() {
        let found = held::read_only(&prj);
        let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
        for (kind, column, find, with) in [
            (TableKind::Connections, 6, "-W1", ""),
            (TableKind::Connections, 6, "", "-W9"),
            (TableKind::Connections, 7, "", "2"),
            (TableKind::Connections, 7, "", " 1 "),
            (TableKind::Terminals, 0, "", "-Z7"),
            (TableKind::Terminals, 0, "-X1", "-X2"),
            (TableKind::Devices, 2, "", "Text"),
        ] {
            let rows = tables::rows_in(&prj, &nl, &open, kind, &units);
            let mut next = prj.clone();
            let keeps = |prj: &Project, row: &tables::Row, column: usize, value: &str| found.entry(prj, &open, kind, row, column, value).map(str::to_string);
            let (done, _) = tables::replace(&mut next, &open, kind, &rows, column, find, with, &units, &keeps);
            next.sync_device_ids();
            assert_eq!(held::refused(&prj, &next, "edit"), None, "{at} {kind:?} {column} {find:?} {with:?}: {done:?}");
            kept.insert((at, kind.key(), column, with), (done.changed, done.kept.map_or(0, |k| k.0)));
        }
    }
    // On the branch -W1 is taken off inside; its wire on page 9 stays.
    let (changed, stays) = kept[&(0, "connections", 6, "")];
    assert!(changed > 0 && stays > 0, "{kept:?}");
}

/// The core of a file is one of the cable it names: where that cable is not entered, the core is not either.
#[test]
fn a_file_enters_no_core_or_designation_without_its_cable_or_strip() {
    let mut prj = cored();
    prj.cables.iter_mut().find(|c| c.tag == "-W9").unwrap().cores = "1 2 3".into();
    let [branch, _, cable] = limited(&prj);
    for (prj, kind, file) in [
        (&cable, TableKind::Connections, "Key;Cable;Core\n403;-W9;3\n"),
        (&cable, TableKind::Connections, "Key;Core;Cable\n403;3;-W9\n"),
        (&branch, TableKind::Terminals, "Key;Strip;Terminal\n302;-X2;9\n"),
    ] {
        let found = held::read_only(prj);
        let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
        let keeps = |prj: &Project, row: &tables::Row, column: usize, value: &str| found.entry(prj, &open, kind, row, column, value).map(str::to_string);
        let mut next = prj.clone();
        let done = tables::apply_file(&mut next, &nl, &open, kind, file.as_bytes(), &keeps).unwrap();
        assert_eq!((done.changed, done.problems.len(), done.kept.map(|k| k.0)), (0, 0, Some(2)), "{file}");
        assert!(next == *prj, "{file}");
    }
    // With the cable it is a core of that one, in whatever order the file has them.
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let keeps = |_: &Project, _: &tables::Row, _: usize, _: &str| None;
    let mut next = prj.clone();
    let done = tables::apply_file(&mut next, &nl, &open, TableKind::Connections, b"Key;Core;Cable\n403;3;-W9\n", &keeps).unwrap();
    assert_eq!((done.changed, done.kept), (2, None));
    let core = next.cables.iter().find(|c| c.tag == "-W9").unwrap().core_row("3").unwrap();
    assert!(core.connection.is_some());
}
