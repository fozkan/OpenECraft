use super::*;
use super::device_list::device_list;
use openecraft_core::production::Ends;
use openecraft_core::sample::demo_project;

#[test]
fn the_table_of_contents_shows_the_levels_of_the_page_tree() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let plain = table(&prj, &an, ReportKind::TableOfContents);
    assert_eq!(plain.headers.len(), 4);
    prj.pages[1].designation.insert("document".into(), "EFS".into());
    let t = table(&prj, &Analysis::build(&prj), ReportKind::TableOfContents);
    assert_eq!(t.header_texts(), ["Page", "Document kind", "Description", "Type", "Devices"]);
    assert_eq!((t.rows[0][1].as_str(), t.rows[1][1].as_str()), ("", "EFS"));
    prj.structures.page_tree = vec!["location".into(), "document".into()];
    let t = table(&prj, &Analysis::build(&prj), ReportKind::TableOfContents);
    assert_eq!(t.header_texts()[..3], ["Page", "Location", "Document kind"]);
}

#[test]
fn the_device_list_shows_own_types_and_further_designations() {
    use openecraft_core::structure::{FURTHER_DESIGNATIONS, TYPE_DESIGNATION};
    let mut prj = demo_project();
    let plain = table(&prj, &Analysis::build(&prj), ReportKind::DeviceList);
    assert!(!plain.header_texts().contains(&"Type designation (%)"));
    let tag = plain.rows[0][0].clone();
    let values = &mut prj.devices.entry(tag).or_default().values;
    values.insert(TYPE_DESIGNATION.into(), "CON-1".into());
    values.insert(FURTHER_DESIGNATIONS.into(), "=B2-K5\n=C3".into());
    let t = table(&prj, &Analysis::build(&prj), ReportKind::DeviceList);
    assert_eq!(t.header_texts().len(), plain.header_texts().len() + 2);
    let (ty, further) = (t.header_texts().iter().position(|h| *h == "Type designation (%)").unwrap(), t.header_texts().iter().position(|h| *h == "Further reference designations").unwrap());
    assert_eq!((t.rows[0][ty].as_str(), t.rows[0][further].as_str()), ("%CON-1", "=B2-K5, =C3"));
}

#[test]
fn the_device_list_shows_the_order_data_of_every_part_of_a_device() {
    use openecraft_core::parts::{Part, PartRef};
    let mut prj = demo_project();
    for p in &mut prj.parts {
        (p.manufacturer, p.type_number, p.order_number) = (String::new(), String::new(), String::new());
    }
    let plain = table(&prj, &Analysis::build(&prj), ReportKind::DeviceList);
    assert!(plain.column("Manufacturer").is_none() && plain.column("Order number").is_none(), "no column without values");
    let tag = plain.rows[0][0].clone();
    prj.parts.push(Part { number: "ACME.1".into(), manufacturer: "ACME".into(), type_number: "A-1".into(), order_number: "100-1".into(), description: "Main part".into(), ..Default::default() });
    prj.parts.push(Part { number: "ACME.2".into(), manufacturer: "ACME".into(), order_number: "100-2".into(), description: "Auxiliary block".into(), ..Default::default() });
    let data = prj.devices.entry(tag.clone()).or_default();
    data.description.clear();
    data.parts = vec![PartRef { number: "ACME.1".into(), count: 1, total: false, ..Default::default() }, PartRef { number: "ACME.2".into(), count: 2, total: false, ..Default::default() }];
    let t = table(&prj, &Analysis::build(&prj), ReportKind::DeviceList);
    let col = |h: &str| t.column(h).unwrap();
    assert_eq!(t.header_texts()[5..9], ["Part number", "Manufacturer", "Type number", "Order number"]);
    let rows: Vec<&Vec<String>> = t.rows.iter().filter(|r| r[0] == tag).collect();
    assert_eq!(rows.len(), 2, "one row per part");
    let cells = |r: &Vec<String>, hs: &[&str]| hs.iter().map(|h| r[col(h)].clone()).collect::<Vec<_>>();
    let order = ["Part number", "Manufacturer", "Type number", "Order number", "Description"];
    assert_eq!(cells(rows[0], &order), ["ACME.1", "ACME", "A-1", "100-1", "Main part"]);
    assert_eq!(cells(rows[1], &order), ["2× ACME.2", "ACME", "", "100-2", "Auxiliary block"]);
    assert!(!rows[0][col("Location")].is_empty() && rows[1][col("Location")].is_empty(), "the device's own values only in its first row");
    assert_eq!(t.targets.len(), t.rows.len());
}

#[test]
fn the_panel_legend_shows_the_order_data_of_the_parts() {
    let mut prj = demo_project();
    let item = prj.layout.enclosures[0].items.iter().find(|i| i.kind == openecraft_core::panel::ItemKind::Device).unwrap().clone();
    let part = prj.parts.iter_mut().find(|p| p.number == item.part).expect("project part of a placed device");
    (part.manufacturer, part.order_number) = ("ACME".into(), "100-1".into());
    let t = table(&prj, &Analysis::build(&prj), ReportKind::PanelLegend);
    assert_eq!(t.header_texts()[4], "Part number");
    let row = t.rows.iter().find(|r| r[2] == item.tag && r[4] == item.part).unwrap();
    assert_eq!((row[t.column("Manufacturer").unwrap()].as_str(), row[t.column("Order number").unwrap()].as_str()), ("ACME", "100-1"));
}

#[test]
fn metered_cable_unknown_lengths_keep_partial_material_totals_uncertain() {
    use openecraft_core::parts::Part;
    let mut prj=Project::default();
    prj.marking.cable_material.clear();
    prj.parts.push(Part {number:"BULK".into(),quantity_unit:"m".into(),price:2.,..Default::default()});
    prj.parts.push(Part {number:"UNKNOWN".into(),quantity_unit:"m".into(),price:4.,..Default::default()});
    prj.parts.push(Part {number:"PIECE".into(),quantity_unit:"pcs".into(),price:3.,..Default::default()});
    prj.cables=vec![Cable {id:1,tag:"-W1".into(),part:"BULK".into(),length:2.5,..Default::default()},
        Cable {id:2,tag:"-W2".into(),part:"BULK".into(),..Default::default()},
        Cable {id:3,tag:"-W3".into(),part:"UNKNOWN".into(),..Default::default()},
        Cable {id:4,tag:"-W4".into(),part:"PIECE".into(),..Default::default()}];
    let table=bom(&prj, &Index::build(&prj), &Analysis::default(), &Ends::default());
    let bulk=table.rows.iter().find(|r|r[3]=="BULK").unwrap();
    assert_eq!((bulk[1].as_str(),bulk[2].as_str(),bulk[9].as_str()),("2.50 + ?","m","5.00 + ?"));
    assert!(bulk[7].contains("-W1") && bulk[7].contains("-W2"));
    let unknown=table.rows.iter().find(|r|r[3]=="UNKNOWN").unwrap();
    assert_eq!((unknown[1].as_str(),unknown[9].as_str()),("?","?"));
    let piece=table.rows.iter().find(|r|r[3]=="PIECE").unwrap();
    assert_eq!((piece[1].as_str(),piece[9].as_str()),("1","3.00"));
    assert_eq!(table.rows.last().unwrap()[9],"8.00 + ?");
    prj.cables[1].length=1.5;prj.cables[2].length=3.;
    let table=bom(&prj, &Index::build(&prj), &Analysis::default(), &Ends::default());
    assert_eq!(table.rows.iter().find(|r|r[3]=="BULK").unwrap()[1],"4");
    assert_eq!(table.rows.last().unwrap()[9],"23.00");
}

#[test]
fn bill_of_materials_sums_each_currency_apart() {
    use openecraft_core::parts::Part;
    let mut prj=Project::default();
    prj.marking.cable_material.clear();
    prj.parts.push(Part {number:"EUR-A".into(),price:8.7,..Default::default()});
    prj.parts.push(Part {number:"EUR-B".into(),price:0.16,..Default::default()});
    prj.parts.push(Part {number:"USD-A".into(),price:10.,currency:"USD".into(),..Default::default()});
    prj.parts.push(Part {number:"FREE".into(),currency:"CHF".into(),..Default::default()});
    prj.cables=["EUR-A","EUR-B","USD-A","FREE"].iter().enumerate()
        .map(|(i,p)|Cable {id:i as u64+1,tag:format!("-W{}",i+1),part:p.to_string(),..Default::default()}).collect();
    let table=bom(&prj, &Index::build(&prj), &Analysis::default(), &Ends::default());
    let sums:Vec<&str>=table.rows.iter().filter(|r|r[6]=="Sum").map(|r|r[9].as_str()).collect();
    assert_eq!(sums,["8.86 EUR","10.00 USD"]);
    prj.cables.retain(|c|c.part!="USD-A");
    let table=bom(&prj, &Index::build(&prj), &Analysis::default(), &Ends::default());
    let sums:Vec<&str>=table.rows.iter().filter(|r|r[6]=="Sum").map(|r|r[9].as_str()).collect();
    assert_eq!(sums,["8.86"]);
}

#[test]
fn metered_cable_length_check_names_unknown_cables_and_accepts_configured_lengths() {
    let mut prj=Project::default();
    prj.cables.push(Cable {id:1,tag:"-W1".into(),part:"GEN.CBL-4G1.5".into(),..Default::default()});
    let check=crate::checks::builtin().into_iter().find(|c|c.name=="wires").unwrap();
    let issues=(check.run)(&prj,&Analysis::build(&prj)).unwrap();
    assert!(issues.iter().any(|i|i.message().contains("-W1: cable length is missing") && i.severity==Severity::Warning));
    let table=bom(&prj, &Index::build(&prj), &Analysis::default(), &Ends::default());
    assert_eq!(table.rows.iter().find(|r|r[3]=="GEN.CBL-4G1.5").unwrap()[1],"?");
    prj.cables[0].length=25.;
    assert!(!(check.run)(&prj,&Analysis::build(&prj)).unwrap().iter().any(|i|i.message().contains("length is missing")));
    let reopened:Project=serde_json::from_str(&serde_json::to_string(&prj).unwrap()).unwrap();
    assert_eq!(material_quantity(&reopened,"GEN.CBL-4G1.5"),25.);
}

fn material_quantity(prj:&Project,number:&str)->f32 {
    bom(prj, &Index::build(prj), &Analysis::default(), &Ends::default()).rows.iter().find(|r|r[3]==number).map(|r|r[1].parse().unwrap()).unwrap_or(0.)
}

#[test]
fn cabinet_only_device_material_is_independent_of_additional_articles() {
    use openecraft_core::parts::{Part,PartRef};use openecraft_core::panel::{Enclosure,PanelItem,ItemKind};
    let mut prj=Project::default();prj.layout.hardware=false;
    prj.parts.push(Part {number:"GLAND".into(),..Default::default()});
    prj.devices.entry("-S1".into()).or_default().parts.push(PartRef {number:"GLAND".into(),count:1,total:false, ..Default::default()});
    prj.layout.enclosures.push(Enclosure {no_implicit_plate:true,items:vec![PanelItem {id:1,kind:ItemKind::Device,
        tag:"-S1".into(),part:"GLAND".into(),single_part:true,w:20.,h:30.,..Default::default()}],..Default::default()});
    assert_eq!(material_quantity(&prj,"GLAND"),1.);
    prj.devices.get_mut("-S1").unwrap().parts.push(PartRef {number:"GLAND".into(),count:0,total:true, ..Default::default()});
    assert_eq!(material_quantity(&prj,"GLAND"),1.);
    prj.devices.get_mut("-S1").unwrap().parts.pop();assert_eq!(material_quantity(&prj,"GLAND"),1.);
    let mut duplicate=prj.layout.enclosures[0].items[0].clone();duplicate.id=2;
    prj.layout.enclosures[0].items.push(duplicate);assert_eq!(material_quantity(&prj,"GLAND"),1.,"duplicate views are one logical device");
}

#[test]
fn cabinet_terminals_and_new_schematic_terminals_share_one_primary_quantity() {
    let mut prj=demo_project();prj.layout.hardware=false;
    let number=openecraft_core::strips::terminal_part(&prj,"-X1",false).unwrap().number.clone();
    let terminal=openecraft_core::strips::terminals(&prj,"-X1").into_iter().find(|t|t.label=="1").unwrap();
    let mut symbol=prj.pages[terminal.page].symbols[terminal.sym].clone();
    let before=material_quantity(&prj,&number);
    let mut item=prj.layout.find_device("-X1").unwrap().1.clone();item.single_part=true;item.terminal="1".into();
    prj.layout.enclosures[0].items.retain(|i|i.tag!="-X1");prj.layout.enclosures[0].items.push(item.clone());
    assert_eq!(material_quantity(&prj,&number),before,"schematic and cabinet terminal must collapse");
    item.id=prj.new_id();item.terminal="99".into();prj.layout.enclosures[0].items.push(item.clone());
    item.id=prj.new_id();prj.layout.enclosures[0].items.push(item);
    assert_eq!(material_quantity(&prj,&number),before+1.,"one undrawn terminal despite duplicate physical views");
    symbol.id=prj.new_id();symbol.label="99".into();prj.pages[terminal.page].symbols.push(symbol);
    assert_eq!(material_quantity(&prj,&number),before+1.,"drawing the cabinet terminal must not add a second piece");
}

#[test]
fn excluded_physical_duplicates_keep_geometry_and_material_owner_counts() {
    use openecraft_core::parts::{Part,PartRef};use openecraft_core::panel::{Enclosure,PanelItem,ItemKind};
    let mut prj=Project::default();prj.layout.hardware=false;
    prj.parts.push(Part {number:"END".into(),..Default::default()});
    prj.devices.entry("-X1".into()).or_default().parts.push(PartRef {number:"END".into(),count:2,total:true, ..Default::default()});
    let child=prj.devices.entry("-X1_1".into()).or_default();
    child.parts.push(PartRef {number:"END".into(),count:1,total:false, ..Default::default()});
    child.values.insert("device.material_owner".into(),"-X1".into());
    child.values.insert("device.exclude_from_bom".into(),"true".into());
    prj.layout.enclosures.push(Enclosure {no_implicit_plate:true,items:vec![PanelItem {id:1,kind:ItemKind::Accessory,
        tag:"-X1_1".into(),owner_device:"-X1".into(),bom_excluded:true,part:"END".into(),w:20.,h:30.,..Default::default()}],..Default::default()});
    assert_eq!(material_quantity(&prj,"END"),2.);
    prj.devices.get_mut("-X1_1").unwrap().values.remove("device.exclude_from_bom");
    assert_eq!(material_quantity(&prj,"END"),3.,"placement exclusion must not suppress the logical assignment");
    prj.layout.enclosures[0].items[0].bom_excluded=false;
    assert_eq!(material_quantity(&prj,"END"),3.,"one physical primary must replace its logical primary");
    prj.devices.get_mut("-X1").unwrap().values.insert("device.exclude_from_bom".into(),"true".into());
    assert_eq!(material_quantity(&prj,"END"),1.);
    let reopened=Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(reopened.layout.enclosures[0].items[0].owner_device,"-X1");
    assert_eq!(reopened.layout.enclosures[0].items[0].w,20.);
    assert_eq!(material_quantity(&reopened,"END"),1.);
}

#[test]
fn literal_terminal_extras_do_not_multiply_with_the_strip_and_new_terminals_still_count() {
    let mut prj=demo_project();prj.layout.hardware=false;
    let number=openecraft_core::strips::terminal_part(&prj,"-X1",false).unwrap().number.clone();
    let before=material_quantity(&prj,&number);
    prj.devices.get_mut("-X1").unwrap().parts.push(openecraft_core::parts::PartRef {number:number.clone(),count:2,total:true, ..Default::default()});
    assert_eq!(material_quantity(&prj,&number),before+2.);
    let terminal=openecraft_core::strips::terminals(&prj,"-X1").into_iter().find(|t|t.label=="1").unwrap();
    let mut symbol=prj.pages[terminal.page].symbols[terminal.sym].clone();symbol.id=prj.new_id();symbol.label="99".into();
    prj.pages[terminal.page].symbols.push(symbol);
    assert_eq!(material_quantity(&prj,&number),before+3.);
    let reopened=Project::from_json(&prj.to_json()).unwrap();
    assert!(reopened.devices["-X1"].parts.last().unwrap().total);
    assert_eq!(material_quantity(&reopened,&number),before+3.);
}

#[test]
fn physical_primary_articles_count_once_and_literal_only_devices_and_zero_quantities_are_retained() {
    use openecraft_core::parts::{Part,PartRef};use openecraft_core::panel::{Enclosure,EnclosureKind,PanelItem,ItemKind};
    let mut prj=Project::default();prj.layout.hardware=false;
    prj.parts.extend([Part {number:"BODY".into(),..Default::default()},Part {number:"PLATE".into(),..Default::default()},Part {number:"EXTRA".into(),..Default::default()},Part {number:"ZERO".into(),..Default::default()}]);
    for (tag,part) in [("-U1","BODY"),("-U2","PLATE")] {
        prj.devices.entry(tag.into()).or_default().parts.extend([PartRef {number:part.into(),count:1,total:false, ..Default::default()},PartRef {number:part.into(),count:3,total:true, ..Default::default()}]);
    }
    prj.devices.entry("-OnlyMaterial".into()).or_default().parts.push(PartRef {number:"EXTRA".into(),count:4,total:true, ..Default::default()});
    prj.devices.entry("-OnlyMaterial".into()).or_default().parts.push(PartRef {number:"ZERO".into(),count:0,total:true, ..Default::default()});
    prj.layout.enclosures.push(Enclosure {device_tag:"-U1".into(),part:"BODY".into(),no_implicit_plate:true,
        items:vec![PanelItem {id:1,kind:ItemKind::MountingPlate,tag:"-U2".into(),part:"PLATE".into(),w:300.,h:400.,d:2.,..Default::default()}],..Default::default()});
    assert_eq!(material_quantity(&prj,"BODY"),4.);assert_eq!(material_quantity(&prj,"PLATE"),4.);
    assert_eq!(material_quantity(&prj,"EXTRA"),4.);assert_eq!(material_quantity(&prj,"ZERO"),0.);
    prj.layout.enclosures[0].kind=EnclosureKind::Assembly;prj.layout.enclosures[0].part.clear();
    assert_eq!(material_quantity(&prj,"BODY"),4.,"unplaced primary plus literal extras remain counted when no body owns the article");
}

fn row<'a>(t: &'a Table, first: &str) -> Vec<&'a Vec<String>> {
    t.rows.iter().filter(|r| r[0] == first).collect()
}

#[test]
fn cable_reports_of_the_demo() {
    let prj = demo_project();
    let an = crate::checked_analysis(&prj);
    let overview = &an.report(&prj, ReportKind::CableOverview).unwrap();
    let w1 = row(overview, "-W1");
    assert_eq!(w1.len(), 1);
    assert_eq!(w1[0][2], "4/4");
    assert_eq!((w1[0][4].as_str(), w1[0][5].as_str(), w1[0][6].as_str()), ("15", "-X1", "-M1"));

    let diagram = &an.report(&prj, ReportKind::CableDiagram).unwrap();
    let cores: Vec<(&str, &str, &str)> = row(diagram, "-W1").iter().map(|r| (r[1].as_str(), r[2].as_str(), r[3].as_str())).collect();
    assert_eq!(cores, vec![("BN", "-X1:1", "-M1:U1"), ("BK", "-X1:2", "-M1:V1"), ("GY", "-X1:3", "-M1:W1"), ("GNYE", "-X1:PE", "-M1:PE")]);
    assert!(row(diagram, "-W1").iter().all(|r| !r[5].is_empty()), "wire numbers");

    // Connection list: wire numbers and cable cores, terminal sides apart.
    let conns = &an.report(&prj, ReportKind::ConnectionList).unwrap();
    let motor = conns.rows.iter().find(|r| r[3] == "-M1:U1").unwrap();
    assert_eq!((motor[2].as_str(), motor[7].as_str(), motor[8].as_str()), ("-X1:1", "-W1", "BN"));
    assert!(conns.rows.iter().all(|r| !r[0].is_empty()), "every connection is numbered");
    assert!(conns.rows.iter().all(|r| r[2] != r[3]), "no connection from a terminal to itself");

    // The cable is in the bill of materials by length.
    let bom = &an.report(&prj, ReportKind::BillOfMaterials).unwrap();
    let cable = bom.rows.iter().find(|r| r[3] == "GEN.CBL-4G1.5").unwrap();
    assert_eq!((cable[1].as_str(), cable[2].as_str(), cable[7].as_str()), ("15", "m", "-W1"));
}

/// F09.10: the lengths of cables in feet, in the reports of cables only; a definition copied from a shipped one keeps
/// the metres its own header names.
#[test]
fn cable_reports_give_the_lengths_in_the_unit_of_the_project() {
    let mut prj = demo_project();
    let metres = crate::checked_analysis(&prj);
    prj.wire_settings.cable_length_unit = CableLengthUnit::Foot;
    let feet = crate::checked_analysis(&prj);
    for (kind, header, want) in [
        (ReportKind::CableOverview, "Length (ft)", "49.2"),
        (ReportKind::CableConnections, "Length (ft)", "49.2"),
        (ReportKind::CableSizing, "Length (ft)", "49.2"),
    ] {
        let t = feet.report(&prj, kind).unwrap();
        let c = t.header_keys().iter().position(|h| *h == header).unwrap_or_else(|| panic!("{kind:?}"));
        let of_w1 = row(&t, "-W1");
        assert!(!of_w1.is_empty() && of_w1.iter().all(|r| r[c] == want), "{kind:?}: {of_w1:?}");
        assert_eq!(t.column("Length (m)"), Some(c), "a form made with metres finds it");
        assert_eq!(*t, table(&prj, &feet, kind), "{kind:?}: the same as its direct run");
        let before = metres.report(&prj, kind).unwrap();
        for (now, was) in t.rows.iter().zip(&before.rows) {
            assert!(now.iter().zip(was).enumerate().all(|(i, (a, b))| i == c || a == b), "{kind:?}: only the length changes");
        }
    }
    let own = crate::report_def::run(&prj, &feet, &crate::report_def::shipped(ReportKind::CableConnections)).unwrap();
    assert_eq!((own.headers[2].as_ref(), own.rows.iter().find(|r| r[0] == "-W1").unwrap()[2].as_str()), ("Length (m)", "15"));
    let bom = feet.report(&prj, ReportKind::BillOfMaterials).unwrap();
    assert!(bom.rows.iter().any(|r| r[1] == "15" && r[2] == "m"), "the bill of materials keeps the unit of the part");
}

/// F09.10: what is typed in feet is shown as typed, and no length stays none.
#[test]
fn a_length_entered_in_feet_is_shown_as_it_was_typed() {
    let ft = CableLengthUnit::Foot;
    for typed in [0.5, 1.0, 41.0, 100.0, 328.1, 5000.0] {
        assert_eq!(ft.from_metres(ft.to_metres(typed)), typed);
        assert_eq!(ft.text(ft.to_metres(typed)), typed.to_string());
    }
    assert_eq!((ft.text(0.0), CableLengthUnit::Metre.text(0.0), ft.text(f32::NAN)), Default::default());
    assert_eq!(CableLengthUnit::Metre.text(12.345), "12.345");
}

fn messages(prj: &Project) -> Vec<String> {
    crate::checked_analysis(prj).issues.into_iter().map(|i| i.message()).collect()
}

fn find<'a>(msgs: &'a [String], part: &str) -> Option<&'a String> {
    msgs.iter().find(|m| m.contains(part))
}

#[test]
fn cable_assignments_are_checked() {
    let mut prj = demo_project();
    let page = prj.pages.iter().position(|p| p.name == "2").unwrap();
    let cabled: Vec<usize> = prj.pages[page].wires.iter().enumerate().filter(|(_, w)| w.cable == "-W1").map(|(i, _)| i).collect();
    // Same core on two connections, a core the cable does not have, an unknown cable; the core
    // rows follow as after an edit step (the check reads the cores through them).
    let before = prj.clone();
    prj.pages[page].wires[cabled[1]].core = "BN".into();
    prj.pages[page].wires[cabled[2]].core = "RD".into();
    prj.pages[page].wires[cabled[3]].cable = "-W7".into();
    openecraft_core::line::follow(&mut prj, &before, None);
    let msgs = messages(&prj);
    assert!(find(&msgs, "-W1: core BN used for 2 connections").is_some(), "{msgs:#?}");
    assert!(find(&msgs, "core RD is not a core of the cable").is_some(), "{msgs:#?}");
    assert!(find(&msgs, "unknown cable -W7").is_some(), "{msgs:#?}");
    prj.cables.push(prj.cables[0].clone());
    assert!(find(&messages(&prj), "Cable -W1 defined 2 times").is_some());
}

#[test]
fn wire_numbers_and_tags_are_checked() {
    let mut prj = demo_project();
    let open = Netlist::build(&prj, false);
    let bridged = Netlist::build(&prj, true);
    let numbered: Vec<&openecraft_core::netlist::Net> = open.nets.iter().filter(|n| n.wires.len() > 1 && !n.pins.is_empty()).collect();
    // Two numbers in one connection
    let (pi, id) = numbered[0].wires[0];
    let pos = prj.pages[pi].wires.iter().find(|w| w.id == id).unwrap().point_at(0.5);
    let point = ConnDef { id: prj.new_id(), pos, line: id, t: 0.5, hidden: true, number: "X99".into(), ..Default::default() };
    prj.pages[pi].conn_defs.push(point);
    assert!(find(&messages(&prj), "Different wire numbers in one connection").is_some());
    // The same number on two potentials
    let pot = |n: &openecraft_core::netlist::Net| {
        let p = n.pins[0];
        bridged.pin_net[&(prj.pages[p.page].symbols[p.sym].id, p.pin)]
    };
    let other = open.nets.iter().find(|n| !n.wires.is_empty() && !n.pins.is_empty() && pot(n) != pot(numbered[1])).unwrap().clone();
    let number = openecraft_core::wirenum::number_of(&prj, numbered[1]);
    openecraft_core::wirenum::set(&mut prj, &other, &number, true);
    assert!(find(&messages(&prj), &format!("Wire number {number} is used for 2 different potentials")).is_some());
    // A tag without device name
    prj.pages[2].symbols[0].tag = "=A1".into();
    assert!(find(&messages(&prj), "=A1: device tag without device name").is_some());
}

#[test]
fn mounting_pages_without_enclosure_are_reported() {
    let mut prj = demo_project();
    assert!(find(&messages(&prj), "no longer exists").is_none());
    prj.layout.enclosures.clear();
    let msgs = messages(&prj);
    let page = prj.pages.iter().find(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    assert_eq!(find(&msgs, "no longer exists").unwrap(), &format!("Page {}: its enclosure no longer exists", page.name));
}


#[test]
fn assemblies_list_their_components_in_the_bom() {
    let mut prj = demo_project();
    let number = prj.devices.values().find_map(|d| d.parts.first().map(|r| r.number.clone())).unwrap();
    let comp = |n: &str, q: f32| openecraft_core::parts::Component { number: n.into(), quantity: q };
    let part = prj.parts.iter_mut().find(|p| p.number == number).unwrap();
    part.components = vec![comp("GEN.SCREW-M4", 4.0)];
    let an = crate::checked_analysis(&prj);
    let bom = an.report(&prj, ReportKind::BillOfMaterials).unwrap();
    let main = bom.rows.iter().position(|r| r[3] == number).unwrap();
    let sub = &bom.rows[main + 1];
    assert_eq!(sub[0], format!("{}.1", bom.rows[main][0]));
    assert_eq!(sub[3], "GEN.SCREW-M4");
    let qty: f32 = bom.rows[main][1].parse().unwrap();
    assert_eq!(sub[1].parse::<f32>().unwrap(), qty * 4.0);
    assert_eq!(sub[7], format!("in {number}"));
}

#[test]
fn the_inspection_reports_are_found_by_their_standards() {
    let found = |q: &str| -> Vec<String> { builtin().into_iter().filter(|r| r.matches(openecraft_core::params::text(&r.title), q)).map(|r| r.name).collect() };
    let inspection = ["inspection", "inspection_summary", "inspection_sources"];
    for q in ["VDE 0100 600", "DIN VDE 0100-600", "vde 0100-600", "IEC 60364-6", "60364-6", "Prüfprotokoll", "BS 7671"] {
        assert_eq!(found(q), inspection, "{q:?}");
    }
    assert_eq!(found("VDE 0100-410"), ["short_circuit"]);
    assert!(found("ISO 13849").contains(&"safety_functions".to_string()));
    assert_eq!(found("").len(), ReportKind::ALL.len());
}

#[test]
fn the_drilling_pattern_lists_every_hole_and_cutout_from_the_bottom_left() {
    let mut prj = demo_project();
    let e = prj.layout.enclosures[0].clone();
    let at = {
        let n = prj.pages.len();
        openecraft_core::ops::add_page(&mut prj, PageKind::Drilling(e.id), n)
    };
    let an = crate::builtin_analysis(&prj);
    let t = table(&prj, &an, ReportKind::DrillingPattern);
    let faces = openecraft_core::production::drilling(&e, &prj);
    let features: usize = faces.iter().map(|f| f.features.len()).sum();
    let kinds: usize = faces.iter().map(|f| f.kinds.len()).sum();
    assert_eq!(t.rows.len(), features + kinds, "a row per hole and cutout, one per kind with its count");
    // The rows jump to the drilling pattern page.
    assert!(t.targets.iter().flatten().all(|(pg, _)| *pg == at) && t.targets.iter().flatten().count() == features);
    // The dimensions as the NC data: from the bottom left corner, y up.
    let csv = openecraft_core::production::nc_csv(&prj, 0, openecraft_core::panel::Face::Plate);
    let plate = &faces[0];
    assert_eq!(plate.face, openecraft_core::panel::Face::Plate);
    let first = &plate.features[0];
    let row = t.rows.iter().find(|r| r[3] == openecraft_core::production::dim(first.x) && r[4] == openecraft_core::production::dim(first.y)).expect("the first hole");
    assert_eq!(row[2], "A");
    assert!(csv.contains(&format!(";{:.1};{:.1};", first.x, first.y)), "{csv}");
    // The rails screwed into M5 tapped holes.
    assert!(t.rows.iter().any(|r| r[5] == "Ø4.2" && r[6] == "M5" && r[7] == openecraft_core::panel::Fastening::Tapped.title()));
    assert!(crate::reports::builtin().iter().any(|r| r.name == "drilling_pattern"));
}

#[test]
fn the_cutout_legend_lists_every_cutout_with_its_shape_place_and_size() {
    use openecraft_core::model::panel::CutoutShape;
    use openecraft_core::panel::{Face, ItemKind, PanelItem};
    let mut prj = demo_project();
    let first = prj.layout.enclosures[0].id * 1000;
    let e = &mut prj.layout.enclosures[0];
    let height = openecraft_core::panel::Sheet::from(Face::Plate).size(e).1;
    let item = |id: u64, x: f32, w: f32, h: f32| PanelItem { id: first + id, kind: ItemKind::Cutout, face: Face::Plate, x, y: 100.0, w, h, ..Default::default() };
    let mut turned = item(1, 50.0, 60.0, 20.0);
    turned.cutout.radius = 4.0;
    turned.cutout.angle = 30.0;
    let mut round = item(2, 150.0, 22.5, 22.5);
    round.set_cutout_shape(None);
    let mut slot = item(3, 200.0, 40.0, 10.0);
    slot.set_cutout_shape(Some(CutoutShape::Slot));
    let mut octagon = item(4, 300.0, 40.0, 40.0);
    octagon.cutout.shape = CutoutShape::Octagon;
    // A square with half its side as the radius is a circle, whatever its turn.
    let mut full = item(5, 400.0, 30.0, 30.0);
    (full.cutout.radius, full.cutout.angle) = (15.0, 30.0);
    let mut free = item(6, 450.0, 40.0, 20.0);
    free.cutout.shape = CutoutShape::Free;
    free.outline = vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];
    e.items.extend([turned, round, slot, octagon, full, free]);
    let an = crate::builtin_analysis(&prj);
    let t = table(&prj, &an, ReportKind::CutoutLegend);
    let openings: usize = prj.layout.enclosures.iter().flat_map(|e| openecraft_core::production::sheets(e).into_iter().map(|s| openecraft_core::production::sheet_openings(e, &prj, s).len())).sum();
    assert_eq!(t.rows.len(), openings, "a row per cutout, no holes and no sums");
    let row = |x: &str| t.rows.iter().find(|r| r[1] == openecraft_core::panel::Sheet::from(Face::Plate).front_title(&prj.layout.enclosures[0]) && r[4] == x).unwrap_or_else(|| panic!("{x}: {:?}", t.rows));
    let y = |h: f32| openecraft_core::production::dim(height - 100.0 - h / 2.0);
    assert_eq!(row("80")[3..10], ["Rectangular", "80", &y(20.0), "60", "20", "4", "30"], "the middle from the bottom left corner, the size before the turn");
    assert_eq!(row("161.3")[3..10], ["Round", "161.3", &y(22.5), "22.5", "22.5", "", ""]);
    assert_eq!(row("220")[3..10], ["Slotted hole", "220", &y(10.0), "40", "10", "5", ""]);
    assert_eq!(row("320")[3..10], ["Octagon", "320", &y(40.0), "40", "40", "", ""]);
    assert_eq!(row("415")[3..10], ["Round", "415", &y(30.0), "30", "30", "", ""]);
    assert_eq!(row("470")[3..10], ["Free outline", "470", &y(20.0), "40", "20", "", ""]);
    // The letters are those of the drilling pattern.
    let pattern = table(&prj, &an, ReportKind::DrillingPattern);
    for r in &t.rows {
        assert!(pattern.rows.iter().any(|p| p[..3] == r[..3] && p[3..5] == r[4..6]), "{r:?}");
    }
    assert!(crate::reports::builtin().iter().any(|r| r.name == "cutout_legend"));
    prj.layout.enclosures.clear();
    assert!(table(&prj, &crate::builtin_analysis(&prj), ReportKind::CutoutLegend).rows.is_empty());
}

#[test]
fn the_device_list_shows_a_defined_quantity_in_the_unit_asked() {
    use openecraft_core::properties::{self, DataType, Group, Object, ObjectClass, PropDef};
    let mut prj = demo_project();
    let def = PropDef { key: "user.drive_power".into(), name: "Drive power".into(), class: ObjectClass::Device, group: Group::Drive, ty: DataType::Quantity, unit_group: "power".into(), unit: "kW".into(), ..Default::default() };
    properties::define(&mut prj, def).unwrap();
    properties::set(&mut prj, &Object::Device("-K1".into()), "user.drive_power", "5,5 kW").unwrap();
    let an = Analysis::build(&prj);
    let at = |t: &Table| (t.column("Drive power").unwrap(), t.rows.iter().position(|r| r[0] == "-K1").unwrap());
    let t = table(&prj, &an, ReportKind::DeviceList);
    let (c, r) = at(&t);
    assert_eq!(t.rows[r][c], "5.5 kW");
    assert!(t.rows.iter().all(|row| row.len() == t.headers.len()));
    let with_property = t.headers.len();
    let w: openecraft_core::tables::ViewUnits = [("user.drive_power".to_string(), "W".to_string())].into();
    let t = device_list_in(&prj, &an, &w);
    let (c, r) = at(&t);
    assert_eq!(t.rows[r][c], "5500 W");
    let plain = Analysis::build(&demo_project());
    // Without the property one column less (the columns of the parts' order data stay).
    assert_eq!(table(&demo_project(), &plain, ReportKind::DeviceList).headers.len(), with_property - 1);
}

/// Board +UV1: main switch -Q0, surge protective device -F9 (type 2), residual
/// current device -Q1 (40 A, 30 mA) feeding -F1 (B16, a socket outlet through cable -W1),
/// the spare -F2 and the arc fault detection device -F4, and a staircase timer -K1
/// shown by its property; board +UV2 with -F3 (hidden by its property) and the RCBO -F5
/// straight from L1; a switch -Q9 of a room on the mains.
fn boards() -> openecraft_core::testkit::Kit {
    use openecraft_core::parts::FnKind;
    let mut k = openecraft_core::testkit::Kit::new();
    let l1 = k.sym("pot_l1", 100.0, 20.0, "", "L1");
    let q0 = k.sym("disc3", 40.0, 60.0, "+UV1-Q0", "");
    let f9 = k.sym("spd", 70.0, 60.0, "+UV1-F9", "");
    let q1 = k.sym("rcd4", 100.0, 40.0, "+UV1-Q1", "");
    let f1 = k.sym("cb1", 100.0, 80.0, "+UV1-F1", "");
    let f2 = k.sym("cb1", 140.0, 80.0, "+UV1-F2", "");
    let f4 = k.sym("cb1", 180.0, 80.0, "+UV1-F4", "");
    k.sym("coil", 220.0, 80.0, "+UV1-K1", "");
    let x1 = k.sym("socket", 100.0, 140.0, "+R1-XD1", "");
    let f3 = k.sym("cb1", 300.0, 40.0, "+UV2-F3", "");
    let f5 = k.sym("cb1", 340.0, 40.0, "+UV2-F5", "");
    let q9 = k.sym("disc3", 400.0, 60.0, "+R1-Q9", "");
    for (sym, pin) in [(q0, "1"), (f9, "L"), (q1, "1"), (f3, "1"), (f5, "1"), (q9, "1")] {
        k.wire((l1, ""), (sym, pin));
    }
    for f in [f1, f2, f4] {
        k.wire((q1, "2"), (f, "1"));
    }
    let socket = k.prj.symbol("socket").unwrap().pins[0].label.to_string();
    k.core((f1, "2"), (x1, &socket), "+UV1-W1", "1");
    k.cable("+UV1-W1", "1 2 3", "1.5 mm\u{b2}", 12.0);
    k.prj.cables.last_mut().unwrap().cable_type = "NYM-J 3x1.5".into();
    // A second socket outlet behind the first: its cable does not leave the board.
    let x2 = k.sym("socket", 60.0, 180.0, "+R1-XD2", "");
    k.core((x1, &socket), (x2, &socket), "+R1-W2", "1");
    k.cable("+R1-W2", "1 2 3", "1.5 mm\u{b2}", 4.0);
    k.part("+UV1-Q1", FnKind::ResidualCurrent, "1 3 5 N 2 4 6 N'", |p| {
        p.current = "40 A".into();
        p.tech_data = "Rated residual current: 30 mA".into();
    });
    for t in ["+UV1-F1", "+UV1-F2", "+UV2-F3", "+UV2-F5"] {
        k.part(t, FnKind::Breaker1, "1 2", |p| p.current = "16 A".into());
    }
    // The AFDD: a breaker whose part says it detects arc faults.
    k.part("+UV1-F4", FnKind::Breaker1, "1 2", |p| {
        p.current = "16 A".into();
        p.tech_data = "Arc fault detection: yes".into();
    });
    k.part("+UV1-K1", FnKind::Coil, "A1 A2", |_| {});
    // The RCBO: a breaker with a residual current function.
    let rcbo = k.prj.parts.iter_mut().find(|p| p.number.contains("UV2-F5")).unwrap();
    rcbo.functions.push(openecraft_core::parts::FunctionTemplate::new(FnKind::ResidualCurrent, "1 2"));
    let device = |t: &str| openecraft_core::properties::Object::Device(t.into());
    openecraft_core::properties::set(&mut k.prj, &device("+UV1-F9"), "device.spd_type", "Type 2").unwrap();
    openecraft_core::properties::set(&mut k.prj, &device("+UV1-K1"), "device.board_overview", "Show").unwrap();
    openecraft_core::properties::set(&mut k.prj, &device("+UV2-F3"), "device.board_overview", "Hide").unwrap();
    let page = &mut k.prj.pages[0];
    page.symbols.iter_mut().find(|s| s.tag == "+UV1-F1").unwrap().function_text = "Kitchen sockets".into();
    k
}

#[test]
fn board_overview_lists_the_devices_of_each_board() {
    let k = boards();
    let an = crate::checked_analysis(&k.prj);
    let t = an.report(&k.prj, ReportKind::BoardOverview).unwrap();
    assert!(t.rows.iter().all(|r| r.len() == t.headers.len()));
    let devices: Vec<(&str, &str)> = t.rows.iter().map(|r| (r[0].as_str(), r[1].as_str())).collect();
    assert_eq!(
        devices,
        [("+UV1", "+UV1-Q0"), ("+UV1", "+UV1-F9"), ("+UV1", "+UV1-Q1"), ("+UV1", "+UV1-F1"), ("+UV1", "+UV1-F2"), ("+UV1", "+UV1-F4"), ("+UV1", "+UV1-K1"), ("+UV2", "+UV2-F5")]
    );
    let row = |tag: &str| t.rows.iter().find(|r| r[1] == tag).unwrap();
    let kind = |tag: &str| row(tag)[2].clone();
    assert_eq!(kind("+UV1-Q0"), "Main switch");
    assert_eq!(kind("+UV1-F9"), "Surge protective device");
    assert_eq!(kind("+UV1-Q1"), "Residual current device");
    assert_eq!(kind("+UV1-F1"), "Circuit breaker");
    assert_eq!(kind("+UV1-F4"), "Arc fault detection device");
    assert_eq!(kind("+UV1-K1"), "Coil");
    assert_eq!(kind("+UV2-F5"), "RCBO");
    assert_eq!(row("+UV1-Q1")[3], "40 A RCD 30 mA");
    assert_eq!(row("+UV1-F9")[3], "Type 2");
    let f1 = row("+UV1-F1");
    assert!(f1[3].ends_with("16 A"), "{f1:?}");
    assert_eq!((f1[4].as_str(), f1[5].as_str(), f1[6].as_str()), ("L1", "+UV1-Q1", "Kitchen sockets"));
    assert_eq!(f1[8], "+UV1-W1 NYM-J 3x1.5", "only the cable leaving the board");
    assert!(!f1[9].is_empty(), "where it is drawn");
    // The spare breaker and the one without residual current device.
    assert_eq!(row("+UV1-F2")[6], "Spare");
    assert_eq!(row("+UV2-F5")[5], "");
    assert!(t.targets.iter().all(|t| t.is_some()), "every row jumps to its device");
    // Found by the words of practice.
    assert!(keywords(ReportKind::BoardOverview).contains(&"Panel schedule"));
}

/// An RCBO drawn with its own symbol is one without a residual current function in
/// its part; it protects its own circuit, so no other device is named for it.
#[test]
fn board_overview_names_an_rcbo_by_its_symbol() {
    use openecraft_core::parts::FnKind;
    let mut k = openecraft_core::testkit::Kit::new();
    let l1 = k.sym("pot_l1", 100.0, 20.0, "", "L1");
    let f1 = k.sym("rcbo1n", 100.0, 40.0, "+UV1-F1", "");
    k.wire((l1, ""), (f1, "1"));
    k.part("+UV1-F1", FnKind::Breaker2, "1 N 2 N'", |p| p.current = "16 A".into());
    let t = crate::checked_analysis(&k.prj).report(&k.prj, ReportKind::BoardOverview).unwrap();
    let row = t.rows.iter().find(|r| r[1] == "+UV1-F1").unwrap();
    assert_eq!((row[2].as_str(), row[5].as_str()), ("RCBO", ""));
}

/// So is a symbol of the user with the function definition of an RCBO.
#[test]
fn board_overview_names_an_rcbo_by_the_definition_of_a_user_symbol() {
    use openecraft_core::parts::FnKind;
    let mut k = openecraft_core::testkit::Kit::new();
    let own = openecraft_core::symlib::from_def(&k.prj.symbol("rcbo2").unwrap(), &k.prj.symbols);
    let key = own.key.clone();
    k.prj.symbols.extend([own]);
    let l1 = k.sym("pot_l1", 100.0, 20.0, "", "L1");
    let f1 = k.sym(&key, 100.0, 40.0, "+UV1-F1", "");
    k.wire((l1, ""), (f1, "1"));
    k.part("+UV1-F1", FnKind::Breaker2, "1 3 2 4", |p| p.current = "16 A".into());
    for (def, kind) in [("fn.cb2", "Circuit breaker"), ("fn.rcbo2", "RCBO")] {
        openecraft_core::functions::assign(&mut k.prj, f1, def).unwrap();
        let t = crate::checked_analysis(&k.prj).report(&k.prj, ReportKind::BoardOverview).unwrap();
        assert_eq!(t.rows.iter().find(|r| r[1] == "+UV1-F1").unwrap()[2], kind, "{def}");
    }
}

/// The part says what the board overview shows: its tech data `Arc fault detection: yes`
/// (or its description for parts without it) and `Distribution board overview: Show |
/// Hide`, which the device property overrides.
#[test]
fn board_overview_takes_afdd_and_listing_from_the_part() {
    let mut k = boards();
    let f1 = k.prj.parts.iter_mut().find(|p| p.number.contains("UV1-F1")).unwrap();
    f1.description = "AFDD with circuit breaker".into();
    // A protective device its part leaves out.
    let f2 = k.prj.parts.iter_mut().find(|p| p.number.contains("UV1-F2")).unwrap();
    f2.tech_data = format!("{}: Hide", crate::reports::electrical_reports::BOARD_OVERVIEW_DATA);
    let t = crate::checked_analysis(&k.prj).report(&k.prj, ReportKind::BoardOverview).unwrap();
    assert_eq!(t.rows.iter().find(|r| r[1] == "+UV1-F1").unwrap()[2], "Arc fault detection device", "named in the description");
    assert!(!t.rows.iter().any(|r| r[1] == "+UV1-F2"), "hidden by its part");
    // The device property wins over the part.
    openecraft_core::properties::set(&mut k.prj, &openecraft_core::properties::Object::Device("+UV1-F2".into()), "device.board_overview", "Show").unwrap();
    let t = crate::checked_analysis(&k.prj).report(&k.prj, ReportKind::BoardOverview).unwrap();
    assert_eq!(t.rows.iter().find(|r| r[1] == "+UV1-F2").unwrap()[2], "Circuit breaker", "shown by the device, no AFDD");
    // `Arc fault detection: no` wins over the description.
    let f1 = k.prj.parts.iter_mut().find(|p| p.number.contains("UV1-F1")).unwrap();
    f1.tech_data = "Arc fault detection: no".into();
    let t = crate::checked_analysis(&k.prj).report(&k.prj, ReportKind::BoardOverview).unwrap();
    assert_eq!(t.rows.iter().find(|r| r[1] == "+UV1-F1").unwrap()[2], "Circuit breaker");
}

/// The board of a protective device is the cabinet it is placed in.
#[test]
fn board_overview_takes_the_board_from_the_layout() {
    let prj = openecraft_core::sample::example("electrical_room").unwrap();
    let an = crate::checked_analysis(&prj);
    let t = an.report(&prj, ReportKind::BoardOverview).unwrap();
    assert!(!t.rows.is_empty());
    for r in &t.rows {
        if let Some(ei) = openecraft_core::installation::board_of(&prj, &r[1]) {
            assert_eq!(r[0], prj.layout.enclosures[ei].name, "{r:?}");
        }
    }
    assert!(t.rows.iter().any(|r| openecraft_core::installation::board_of(&prj, &r[1]).is_some()), "{:?}", t.rows);
}

/// Only the cables leaving the board: not those between the devices of the rooms.
#[test]
fn board_overview_names_the_cables_leaving_the_board() {
    use openecraft_core::installation::{Circuit, Kind, Leg, SchematicDevice};
    let leg = |from: &str, to: &str, cable: &str| Leg { from: from.into(), to: to.into(), cable: cable.into(), cable_type: "NYM-J 3x1.5".into(), mm2: 1.5, length: None, routed: false };
    let device = |tag: &str| SchematicDevice { tag: tag.into(), kind: Kind::Socket, text: String::new(), part: None, placed: None };
    let c = Circuit {
        breaker: "-F1".into(),
        text: String::new(),
        rated: 16.0,
        characteristic: "B".into(),
        three_phase: false,
        board: None,
        devices: vec![device("-XD1"), device("-XD2")],
        legs: vec![leg("-X1", "-XD1", "-W1"), leg("-XD1", "-XD2", "-W2")],
        page: None,
    };
    let prj = Project::default();
    let turned = openecraft_core::sizing::fed_at_even(&prj, &openecraft_core::netlist::Netlist::build(&prj, true));
    assert_eq!(electrical_reports::outgoing_cables(&prj, &[], &turned, "-F1", Some(&c)), ["-W1 NYM-J 3x1.5"]);
}

/// The devices below the residual current device they are fed from, and what a breaker
/// without function text feeds.
#[test]
fn board_overview_is_a_tree_with_the_texts_of_what_is_fed() {
    let mut k = boards();
    k.prj.pages[0].symbols.iter_mut().find(|s| s.tag == "+UV1-F1").unwrap().function_text.clear();
    let an = crate::checked_analysis(&k.prj);
    let t = an.report(&k.prj, ReportKind::BoardOverview).unwrap();
    assert_eq!(t.tree_column, Some(1));
    let depth = |tag: &str| t.depth[t.rows.iter().position(|r| r[1] == tag).unwrap()];
    assert_eq!((depth("+UV1-Q1"), depth("+UV1-F1"), depth("+UV1-F2"), depth("+UV1-F4")), (0, 1, 1, 1));
    assert_eq!((depth("+UV1-Q0"), depth("+UV2-F5")), (0, 0));
    let f1 = t.rows.iter().find(|r| r[1] == "+UV1-F1").unwrap();
    assert_eq!(f1[6], "Socket outlet: +R1-XD1, +R1-XD2", "{f1:?}");
    assert_eq!(electrical_reports::tag_ranges(&["-XD1", "-XD2", "-XD3", "-XD5", "-XD6", "-E1"]), "-XD1 – -XD3, -XD5, -XD6, -E1");
    // As a page shows it: the tags shortened, the tree only when asked for.
    let view = openecraft_core::model::report_blocks::ReportView { tree: true, tag_parts: Some(TagParts { product: true, ..TagParts::NONE }), ..Default::default() };
    let mut page = Page::new(k.prj.new_id(), "R", "", PageKind::Report(ReportKind::BoardOverview.into()));
    page.report = Some(openecraft_core::report_blocks::ReportPart { view, ..Default::default() });
    k.prj.pages.push(page);
    let shown = openecraft_core::report_blocks::page_table(&k.prj, &an, k.prj.pages.len() - 1).unwrap();
    let row = |tag: &str| shown.rows[t.rows.iter().position(|r| r[1] == tag).unwrap()].clone();
    assert_eq!(row("+UV1-F1")[1], "-F1");
    assert_eq!(row("+UV1-F1")[5], "-Q1", "the residual current device column is shortened too");
    assert_eq!(shown.depth, t.depth);
    assert!(openecraft_core::report_blocks::view_table(&t, &Default::default()).tree_column.is_none(), "no tree unless asked for");
    assert_eq!(row("+UV1-Q1")[0], "+UV1", "the board column is no tag column");
}

/// A switch on the mains with the location of a board but placed in a room (a light
/// switch beside the board) is none of the board.
#[test]
fn board_overview_leaves_out_switches_of_rooms() {
    use openecraft_core::parts::FnKind;
    let mut k = boards();
    let q = k.sym("disc3", 440.0, 60.0, "+UV1-Q8", "");
    let l1 = k.prj.pages[0].symbols.iter().find(|s| s.label == "L1").unwrap().id;
    k.wire((l1, ""), (q, "1"));
    k.part("+UV1-Q8", FnKind::Disconnector3, "1 3 5 2 4 6", |_| {});
    let an = crate::checked_analysis(&k.prj);
    assert!(an.report(&k.prj, ReportKind::BoardOverview).unwrap().rows.iter().any(|r| r[1] == "+UV1-Q8"), "not placed: of the board of its location");
    let room = openecraft_core::panel::buildings::add_room(&mut k.prj, "+R1", None).unwrap();
    openecraft_core::panel::place_device_on(&mut k.prj, room, "+UV1-Q8", openecraft_core::geom::p(200.0, 200.0), openecraft_core::panel::Face::Wall(0)).unwrap();
    let an = crate::checked_analysis(&k.prj);
    assert!(!an.report(&k.prj, ReportKind::BoardOverview).unwrap().rows.iter().any(|r| r[1] == "+UV1-Q8"));
}

/// An L terminal behind a circuit breaker has no named potential: the terminal diagram
/// takes its conductor from the pole of the breaker it is wired to (review R13).
#[test]
fn terminals_behind_a_breaker_name_their_outer_conductor() {
    let mut k = boards();
    let x = k.sym("term", 140.0, 120.0, "+UV1-X1", "1");
    let f2 = k.prj.pages[0].symbols.iter().find(|s| s.tag == "+UV1-F2").unwrap().id;
    k.wire((f2, "2"), (x, ""));
    let t = crate::checked_analysis(&k.prj).report(&k.prj, ReportKind::TerminalDiagram).unwrap();
    let row = t.rows.iter().find(|r| r[0] == "+UV1-X1" && r[1] == "1").expect("terminal row");
    assert_eq!(row[10], "L1", "{row:?}");
}

#[test]
fn a_load_calculation_without_loads_shows_no_negative_zero() {
    let prj = Project::default();
    let t = table(&prj, &Analysis::build(&prj), ReportKind::LoadCalculation);
    let installed = t.rows.iter().find(|r| r[0] == "Installed").unwrap();
    assert_eq!(installed[4..6], ["0.00", "0.00"]);
    assert!(t.rows.iter().flatten().all(|c| !c.starts_with("-0")), "{:?}", t.rows);
    let c = openecraft_core::loads::calculate(&prj, &openecraft_core::netlist::Netlist::build(&prj, true));
    assert!(c.installed.0.is_sign_positive() && c.demand.is_sign_positive());
}

#[test]
fn the_bom_shows_the_part_data_its_forms_name() {
    use openecraft_core::forms::{self, ReportForm, ReportScheme};
    let mut prj = demo_project();
    let plain = crate::checked_analysis(&prj).report(&prj, ReportKind::BillOfMaterials).unwrap();
    assert_eq!(plain.headers.len(), 10);
    let number = prj.devices.values().find_map(|d| d.parts.first().map(|r| r.number.clone())).unwrap();
    let part = prj.parts.iter_mut().find(|p| p.number == number).unwrap();
    part.identifier = "12345678".into();
    part.supplier = "Wholesaler".into();
    // The names of the issue (the field, order number and supplier in German) and an unknown one.
    let columns = ["Pos", "identifier", "Bestellnummer", "Lieferant", "Lagerort"].map(String::from).to_vec();
    let form = ReportForm { columns, ..Default::default() };
    prj.forms.schemes.push(ReportScheme { name: "ERP".into(), kind: ReportKind::BillOfMaterials.into(), form: form.clone() });
    let bom = crate::checked_analysis(&prj).report(&prj, ReportKind::BillOfMaterials).unwrap();
    assert_eq!(bom.header_keys()[10..], ["Identifying letter", "Order number", "Supplier"]);
    assert_eq!(bom.on_demand, [10, 11, 12]);
    assert!(bom.rows.iter().all(|r| r.len() == bom.headers.len()), "every row, also the sums, has the cells");
    let row = bom.rows.iter().find(|r| r[3] == number).unwrap();
    assert_eq!((row[10].as_str(), row[12].as_str()), ("12345678", "Wholesaler"));
    // The standard form does not show them, the scheme only them and the columns it names.
    assert_eq!(forms::report_columns(None, &bom), (0..10).collect::<Vec<_>>());
    assert_eq!(forms::report_columns(Some(&form), &bom), [0, 10, 11, 12]);
    assert_eq!(forms::unknown_columns(&form, &bom), ["Lagerort"]);
    // "Artikelnummer" is the German name of its own part number column.
    assert_eq!(forms::find_column(&bom.headers, "Artikelnummer"), Some(3));
}

/// The number of a definition point on a second potential is found although no wire has it.
#[test]
fn a_number_of_a_point_is_checked_against_the_other_potentials() {
    let mut prj = demo_project();
    let (open, bridged) = (Netlist::build(&prj, false), Netlist::build(&prj, true));
    let pot = |n: &openecraft_core::netlist::Net| {
        let p = n.pins[0];
        bridged.pin_net[&(prj.pages[p.page].symbols[p.sym].id, p.pin)]
    };
    let mut nets = open.nets.iter().filter(|n| !n.wires.is_empty() && !n.pins.is_empty());
    let first = nets.next().unwrap().clone();
    let other = nets.find(|n| pot(n) != pot(&first)).unwrap().clone();
    let (pi, line) = other.wires[0];
    openecraft_core::wirenum::set(&mut prj, &first, "Q77", true);
    assert!(find(&messages(&prj), "Wire number Q77 is used").is_none());
    let w = prj.pages[pi].wires.iter().find(|w| w.id == line).unwrap();
    let (pos, id) = (w.point_at(0.5), prj.next_id + 1);
    let mut cd = openecraft_core::model::ConnDef { id, pos, line, number: "Q77".into(), ..Default::default() };
    cd.bind(&prj.pages[pi].wires);
    prj.pages[pi].conn_defs.push(cd);
    assert!(find(&messages(&prj), "Wire number Q77 is used for 2 different potentials").is_some());
}


/// The lines of the bill of materials as they were gathered before the bill of parts (roadmap 2.22
/// PR 4): the device material per tag with `strips::device_parts`, the other material, and the
/// components of each line with `assembly_components` of its whole quantity.
fn bom_groups_before_the_bill_of_parts(prj: &Project, an: &Analysis) -> BTreeMap<String, BomGroup> {
    let (idx, conns) = (&an.index, &an.connections);
    let mut groups: BTreeMap<String, BomGroup> = BTreeMap::new();
    let physical: BTreeSet<(&str, &str)> = prj.layout.enclosures.iter().flat_map(|e| {
        std::iter::once((e.device_tag.as_str(), e.part.as_str())).filter(|_| !e.is_assembly() && !e.is_room() && !e.bom_excluded && !openecraft_core::parts::excluded_from_bom(prj, &e.device_tag))
            .chain(e.items.iter().filter(|i| i.kind != panel::ItemKind::Device && !i.bom_excluded && !openecraft_core::parts::excluded_from_bom(prj, &i.tag)).map(|i| (i.tag.as_str(), i.part.as_str())))
    }).filter(|(tag, part)| !tag.is_empty() && !part.is_empty()).collect();
    let mut tags = idx.sorted_tags();
    tags.extend(prj.devices.iter().filter(|(tag, d)| !idx.devices.contains_key(*tag) && openecraft_core::parts::is_material_device(prj, tag, d)).map(|(tag, _)| tag));
    tags.extend(panel::material_tags(prj));
    tags.sort();
    tags.dedup();
    tags.sort_by(|a, b| openecraft_core::model::natural_cmp(a, b));
    let empty = openecraft_core::index::DeviceEntry::default();
    let mut add = |part: String, qty: f32, used: &mut dyn Iterator<Item = String>, once: bool| {
        let g = groups.entry(part).or_default();
        g.qty += qty;
        for u in used {
            if !once || !g.used.contains(&u) {
                g.used.push(u);
            }
        }
    };
    for tag in tags {
        let Some(data) = prj.devices.get(tag) else { continue };
        if openecraft_core::parts::excluded_from_bom(prj, tag) || data.parts.is_empty() {
            continue;
        }
        let dev = idx.devices.get(tag).unwrap_or(&empty);
        let terminals = dev.others.iter().filter(|l| prj.pages[l.page].symbols.iter().find(|s| s.id == l.sym_id).and_then(|s| prj.symbol(&s.sym)).map(|d| d.func == Func::Terminal).unwrap_or(false)).count();
        for (part, qty) in openecraft_core::strips::device_parts(prj, tag, dev.mains.is_empty() && terminals > 0, &|n| physical.contains(&(tag.as_str(), n))) {
            add(part, qty, &mut std::iter::once(tag.clone()), true);
        }
    }
    let catalog = openecraft_core::parts::catalog();
    // The material of the harnesses came later (roadmap 2.42); no example has a part for one.
    let ends = openecraft_core::production::Ends::new(prj, conns);
    let mut taken = openecraft_core::production::Taken::default();
    for h in &prj.harnesses {
        assert!(h.part.is_empty());
        for l in openecraft_core::harness::material::lines(prj, an, &ends, h, &mut taken) {
            add(l.part, l.quantity, &mut std::iter::once(h.tag.clone()), false);
        }
    }
    for c in prj.cables.iter().filter(|c| !c.part.is_empty()) {
        let metered = prj.parts.iter().chain(catalog.iter()).find(|p| p.number == c.part).is_some_and(|p| p.quantity_unit == "m");
        let qty = if c.length.is_finite() && c.length > 0.0 { c.length } else if metered { 0.0 } else { 1.0 };
        add(c.part.clone(), qty, &mut std::iter::once(c.tag.clone()), false);
    }
    for (part, qty, used) in openecraft_core::field::material(prj).into_iter().chain(panel::layout_material(prj)) {
        add(part, qty, &mut used.into_iter(), false);
    }
    for (part, n) in openecraft_core::production::terminal_material_beside(prj, &ends, &an.wiring, taken) {
        add(part, n as f32, &mut std::iter::once("wiring".to_string()), false);
    }
    for (part, n) in openecraft_core::marking::material(&openecraft_core::marking::markers(prj, idx, conns)) {
        add(part, n as f32, &mut std::iter::once("marking".to_string()), false);
    }
    for (part, g) in groups.iter_mut() {
        g.components = openecraft_core::parts::assembly_components(prj, part, g.qty);
    }
    groups
}

/// Roadmap 2.22 PR 4: the bill of materials takes its device material and the components of its
/// assemblies from the bill of parts, and gives the demo and every example the lines it gave.
#[test]
fn the_bill_of_parts_keeps_the_bom_of_the_demo_and_every_example() {
    let mut projects = vec![("demo".to_string(), demo_project())];
    projects.extend(openecraft_core::sample::EXAMPLES.iter().map(|e| (e.key.to_string(), (e.build)())));
    std::thread::scope(|s| {
        let runs: Vec<_> = projects.iter().map(|(key, prj)| s.spawn(move || {
            let an = Analysis::build(prj);
            let close = |a: f32, b: f32| (a - b).abs() <= 1e-3 * a.abs().max(1.0);
            let (now, before) = (bom_groups(prj, &an.index, &an, &an.ends), bom_groups_before_the_bill_of_parts(prj, &an));
            assert_eq!(now.keys().collect::<Vec<_>>(), before.keys().collect::<Vec<_>>(), "{key}: lines");
            for (part, (n, b)) in now.iter().map(|(p, n)| (p, (n, &before[p]))) {
                assert!(close(n.qty, b.qty) && n.used == b.used, "{key}: {part} {n:?} != {b:?}");
                let names = |g: &BomGroup| g.components.iter().map(|c| c.0.clone()).collect::<Vec<_>>();
                assert_eq!(names(n), names(b), "{key}: components of {part}");
                assert!(n.components.iter().zip(&b.components).all(|(x, y)| close(x.1, y.1)), "{key}: {part} {n:?} != {b:?}");
            }
        })).collect();
        for r in runs {
            r.join().unwrap();
        }
    });
}

/// Roadmap 2.22 PR 4: an assembly of a device lists its components below its line, at any depth,
/// with the quantities of all the devices that use it.
#[test]
fn the_components_of_an_assembly_come_from_the_bill_of_parts() {
    use openecraft_core::bill::{bill_of_parts, Scope};
    use openecraft_core::parts::{Component, Part, PartRef};
    let mut prj = Project::default();
    let part = |number: &str, of: &[(&str, f32)]| Part { number: number.into(), components: of.iter().map(|(n, q)| Component { number: n.to_string(), quantity: *q }).collect(), ..Default::default() };
    prj.parts.extend([part("T.ASM", &[("T.SUB", 2.0)]), part("T.SUB", &[("T.SCREW", 4.0)]), part("T.SCREW", &[])]);
    for (tag, count) in [("-K1", 1), ("-K2", 2)] {
        let id = prj.new_id();
        prj.devices.entry(tag.into()).or_default().parts.push(PartRef { number: "T.ASM".into(), count, total: true, id, ..Default::default() });
    }
    prj.sync_device_ids();
    let idx = Index::build(&prj);
    let rows = bill_of_parts(&prj, &idx, Scope::Project);
    let k2: Vec<(&str, &str, f32, usize)> = rows.iter().filter(|r| r.tag == "-K2").map(|r| (r.tag.as_str(), r.part.as_str(), r.quantity, r.within.len())).collect();
    assert_eq!(k2, [("-K2", "T.ASM", 2.0, 0), ("-K2", "T.SUB", 4.0, 1), ("-K2", "T.SCREW", 16.0, 2)]);
    assert!(rows.iter().all(|r| r.device == prj.devices.id_of(&r.tag).unwrap() && r.device != 0 && r.row == prj.devices[&r.tag].parts[0].id));
    assert_eq!(bill_of_parts(&prj, &idx, Scope::Devices(&["-K1".to_string()])).len(), 3);
    assert_eq!(openecraft_core::bill::totals(&rows), [("T.ASM".to_string(), 3.0), ("T.SUB".into(), 6.0), ("T.SCREW".into(), 24.0)]);
    let t = bom(&prj, &idx, &Analysis::default(), &Ends::default());
    let lines: Vec<[&str; 3]> = t.rows.iter().take(3).map(|r| [r[0].as_str(), r[1].as_str(), r[3].as_str()]).collect();
    assert_eq!(lines, [["1", "3", "T.ASM"], ["1.1", "6", "T.SUB"], ["1.2", "24", "T.SCREW"]]);
    assert_eq!(t.rows[0][7], "-K1, -K2");
}

/// Roadmap 2.22 PR 5: a variant that stores only what differs shows its base's data in the bill of
/// materials and the device list, and its own where it sets a field.
#[test]
fn a_variant_shows_the_data_of_its_base_in_the_reports() {
    use openecraft_core::parts::{Part, PartRef};
    let mut prj = Project::default();
    prj.parts.push(Part { number: "T.BASE".into(), manufacturer: "Maker".into(), type_number: "C-9".into(), description: "Contactor".into(), price: 12.5, ..Default::default() });
    prj.parts.push(Part { number: "T.24V".into(), variant_of: "T.BASE".into(), description: "Contactor 24 V".into(), ..Default::default() });
    let id = prj.new_id();
    prj.devices.entry("-K1".into()).or_default().parts.push(PartRef { number: "T.24V".into(), count: 1, total: true, id, ..Default::default() });
    prj.sync_device_ids();
    let t = bom(&prj, &Index::build(&prj), &Analysis::default(), &Ends::default());
    let line = t.rows.iter().find(|r| r[3] == "T.24V").unwrap();
    assert_eq!([line[4].as_str(), line[5].as_str(), line[6].as_str(), line[9].as_str()], ["C-9", "Maker", "Contactor 24 V", "12.50"]);
}

/// Roadmap 4.4: the bill of materials in the language of the project and the currency chosen for it.
#[test]
fn the_bom_shows_the_chosen_currency_and_never_another_price() {
    use openecraft_core::parts::{ListPrice, Part};
    let list = |price, price_unit| BTreeMap::from([("CHF".to_string(), ListPrice { price, price_unit })]);
    let mut prj = Project::default();
    prj.marking.cable_material.clear();
    prj.languages.source = "de".into();
    prj.parts.push(Part { number: "A".into(), description: "Cable".into(), descriptions: BTreeMap::from([("de".to_string(), "Kabel".to_string())]), price: 8.0, prices: list(90.0, 10), ..Default::default() });
    prj.parts.push(Part { number: "B".into(), price: 5.0, ..Default::default() });
    prj.cables = ["A", "B"].iter().enumerate().map(|(i, p)| Cable { id: i as u64 + 1, tag: format!("-W{}", i + 1), part: p.to_string(), ..Default::default() }).collect();
    let rows = |prj: &Project| bom(prj, &Index::build(prj), &Analysis::default(), &Ends::default()).rows;
    assert!(rows(&prj).iter().any(|r| r[3] == "A" && r[9] == "8.00"), "each part in its own currency");
    prj.info.properties.insert(openecraft_core::settings::PART_CURRENCY.into(), "chf".into());
    let chf = rows(&prj);
    let row = |n: &str| chf.iter().find(|r| r[3] == n).unwrap().clone();
    assert!(row("A").contains(&"Kabel".to_string()), "{:?}", row("A"));
    assert_eq!((row("A")[9].as_str(), row("B")[8].as_str(), row("B")[9].as_str()), ("9.00", "? CHF", "?"));
    assert!(chf.last().unwrap()[9].starts_with("9.00") && chf.last().unwrap()[9].contains('?'), "{:?}", chf.last());
    assert!(chf.iter().flatten().all(|c| c != "5.00" && c != "8.00"));
    // A part the project lacks has no price in it either, and none in another currency.
    prj.parts.pop();
    assert!(rows(&prj).iter().any(|r| r[3] == "B" && r[8] == "? CHF") && rows(&prj).iter().flatten().all(|c| !c.contains("EUR")));
}

/// The bill of parts as it was before issue #2342, which went through all pages for every strip with parts.
fn bill_before(prj: &Project, idx: &Index, scope: openecraft_core::bill::Scope) -> Vec<openecraft_core::bill::BillRow> {
    use openecraft_core::bill::{BillRow, Scope};
    use openecraft_core::parts;
    let physical: BTreeSet<(&str, &str)> = prj.layout.enclosures.iter().flat_map(|e| {
        std::iter::once((e.device_tag.as_str(), e.part.as_str())).filter(|_| !e.is_assembly() && !e.is_room() && !e.bom_excluded && !parts::excluded_from_bom(prj, &e.device_tag))
            .chain(e.items.iter().filter(|i| i.kind != panel::ItemKind::Device && !i.bom_excluded && !parts::excluded_from_bom(prj, &i.tag)).map(|i| (i.tag.as_str(), i.part.as_str())))
    }).filter(|(tag, part)| !tag.is_empty() && !part.is_empty()).collect();
    let mut tags = idx.sorted_tags();
    tags.extend(prj.devices.iter().filter(|(tag, d)| !idx.devices.contains_key(*tag) && parts::is_material_device(prj, tag, d)).map(|(tag, _)| tag));
    tags.extend(panel::material_tags(prj));
    tags.extend(prj.plugs.iter().filter(|(_, d)| d.definition.is_some()).filter_map(|(t, _)| prj.devices.get_key_value(t)).map(|(t, _)| t));
    tags.sort();
    tags.dedup();
    tags.sort_by(|a, b| openecraft_core::model::natural_cmp(a, b));
    if let Scope::Devices(only) = scope {
        tags.retain(|t| only.contains(t));
    }
    let empty = openecraft_core::index::DeviceEntry::default();
    let mut out = Vec::new();
    for tag in tags {
        let Some(data) = prj.devices.get(tag) else { continue };
        if data.parts.is_empty() || parts::excluded_from_bom(prj, tag) {
            continue;
        }
        let dev = idx.devices.get(tag).unwrap_or(&empty);
        let terminal = |l: &openecraft_core::index::Loc| prj.pages[l.page].symbols.iter().find(|s| s.id == l.sym_id).and_then(|s| prj.symbol(&s.sym)).is_some_and(|d| d.func == Func::Terminal);
        let strip = dev.mains.is_empty() && dev.others.iter().any(terminal);
        let device = prj.devices.id_of(tag).unwrap_or(0);
        for (row, part, quantity) in openecraft_core::strips::device_part_rows(prj, tag, strip, &|n| physical.contains(&(tag.as_str(), n))) {
            let components = parts::assembly_rows(prj, &part, quantity);
            out.push(BillRow { device, tag: tag.clone(), row, part, quantity, within: Vec::new() });
            out.extend(components.into_iter().map(|(within, part, quantity)| BillRow { device, tag: tag.clone(), row, part, quantity, within }));
        }
    }
    out
}

/// The benchmark project with the parts of the demo's strip -X1 on every strip: its copies have no device data.
fn strips_with_parts(pages: usize) -> Project {
    let mut prj = openecraft_core::sample::scale_project(pages);
    let parts = prj.devices["-X1"].parts.clone();
    assert!(!parts.is_empty(), "-X1 has parts");
    for strip in openecraft_core::strips::strip_tags(&prj) {
        prj.devices.entry(strip).or_default().parts = parts.clone();
    }
    prj.sync_device_ids();
    prj
}

#[test]
fn the_bill_of_parts_is_the_one_before_on_the_examples() {
    use openecraft_core::bill::{bill_of_parts, Scope};
    let examples = openecraft_core::sample::EXAMPLES.iter().map(|e| (e.key, (e.build)()));
    for (name, prj) in examples.chain([("scale", strips_with_parts(40))]) {
        let idx = Index::build(&prj);
        assert_eq!(bill_of_parts(&prj, &idx, Scope::Project), bill_before(&prj, &idx, Scope::Project), "{name}");
        let some: Vec<String> = idx.sorted_tags().into_iter().step_by(3).cloned().collect();
        assert_eq!(bill_of_parts(&prj, &idx, Scope::Devices(&some)), bill_before(&prj, &idx, Scope::Devices(&some)), "{name}: some devices");
    }
}

/// Issue #2342: every strip with parts went through all pages.
#[test]
fn the_bill_of_parts_goes_through_the_pages_as_often_for_many_strips_as_for_few() {
    use openecraft_core::bill::{bill_of_parts, Scope};
    let walks = |pages: usize| {
        let prj = strips_with_parts(pages);
        let idx = Index::build(&prj);
        let before = openecraft_core::strips::walks();
        assert!(!bill_of_parts(&prj, &idx, Scope::Project).is_empty());
        (openecraft_core::strips::strip_tags(&prj).len(), openecraft_core::strips::walks() - before)
    };
    let ((few, small), (many, large)) = (walks(12), walks(48));
    assert!(many > 2 * few, "{few} and {many} strips");
    assert_eq!((small, large), (2, 2));
}

/// The device list as it was before issue #2342, which looked for every device without data on all pages.
fn device_list_before(prj: &Project, idx: &Index, units: &openecraft_core::tables::ViewUnits) -> Table {
    use openecraft_core::structure::{FURTHER_DESIGNATIONS, TYPE_DESIGNATION};
    let has = |key: &str| prj.devices.keys().any(|tag| prj.device_own(tag, key).is_some_and(|v| !v.trim().is_empty()));
    let (typed, further) = (has(TYPE_DESIGNATION), has(FURTHER_DESIGNATIONS));
    let mut cols = vec![
        (tr_const!("Device tag"), 1.2),
        (tr_const!("Main function"), 2.0),
        (tr_const!("Function text"), 2.0),
        (tr_const!("Location"), 1.0),
        (tr_const!("Aux. functions"), 1.6),
        (tr_const!("Part number"), 1.6),
    ];
    let listed = || idx.sorted_tags().into_iter().filter_map(|tag| prj.devices.get(tag)).flat_map(|d| &d.parts).filter_map(|r| openecraft_core::parts::find_part(prj, None, &r.number));
    let part_cols: Vec<_> = PART_COLUMNS.iter().filter(|c| listed().any(|p| !(c.2)(&p).trim().is_empty())).collect();
    cols.extend(part_cols.iter().map(|c| (c.0, c.1)));
    if typed {
        cols.push((tr_const!("Type designation (%)"), 1.6));
    }
    if further {
        cols.push((tr_const!("Further reference designations"), 2.0));
    }
    cols.push((tr_const!("Description"), 3.0));
    let mut t = Table::with_widths(&cols);
    t.device_link_columns = vec![0];
    t.other_tag_columns = vec![0];
    // A column per property defined for devices, a quantity in the unit asked for.
    let props = openecraft_core::tables::property_columns(prj, openecraft_core::tables::TableKind::Devices, units);
    for c in &props {
        t.headers.push(c.name.clone().into());
        t.widths.push(1.2);
    }
    let _kept = (!props.is_empty()).then(|| openecraft_core::properties::keep_device_symbols(prj));
    for tag in idx.sorted_tags() {
        let dev = &idx.devices[tag];
        let first = dev.mains.first().or(dev.others.first()).or(dev.auxs.first()).or(dev.overviews.first()).copied();
        let Some(loc) = first else { continue };
        let inst = prj.pages[loc.page].symbols.iter().find(|s| s.id == loc.sym_id);
        let (name, ftext) = inst
            .map(|s| (openecraft_core::properties::main_function_text(prj, s, dev.mains.len(), dev.others.len()), openecraft_core::text::function_text(prj, loc.page, s).to_string()))
            .unwrap_or_default();
        let data = prj.devices.get(tag).cloned().unwrap_or_default();
        // One row per part: the device's own values in the first, the tag in every row
        // (forms leave it blank in the further rows with `blank_repeats`).
        let refs: Vec<Option<&openecraft_core::model::PartRef>> = if data.parts.is_empty() { vec![None] } else { data.parts.iter().map(Some).collect() };
        for (i, r) in refs.into_iter().enumerate() {
            let part = r.and_then(|r| openecraft_core::parts::find_part(prj, None, &r.number));
            let number = r.map(|r| if r.pieces() > 1 { format!("{}× {}", r.pieces(), r.number) } else { r.number.clone() }).unwrap_or_default();
            let part_desc = part.as_ref().map(|p| p.description_in(&prj.languages.source).to_string()).unwrap_or_default();
            let mut row = if i == 0 {
                vec![tag.clone(), name.clone(), ftext.replace('\n', " "), loc_str(prj, loc.page, loc.pos), dev.auxs.len().to_string(), number]
            } else {
                vec![tag.clone(), String::new(), String::new(), String::new(), String::new(), number]
            };
            row.extend(part_cols.iter().map(|c| part.as_deref().map(|p| (c.2)(p).to_string()).unwrap_or_default()));
            if typed {
                row.push(if i == 0 { openecraft_core::structure::type_designation(prj, tag).unwrap_or_default() } else { String::new() });
            }
            if further {
                row.push(if i == 0 { openecraft_core::structure::further_designations(prj, tag).join(", ") } else { String::new() });
            }
            row.push(if i == 0 && !data.description.is_empty() { data.description.clone() } else { part_desc });
            if i == 0 {
                let obj = openecraft_core::tables::object_of(prj, openecraft_core::tables::TableKind::Devices, tag);
                row.extend(props.iter().map(|c| obj.as_ref().map(|o| openecraft_core::tables::property_cell(prj, o, c)).unwrap_or_default()));
            } else {
                row.resize(row.len() + props.len(), String::new());
            }
            t.push(row, Some((loc.page, loc.sym_id)));
        }
    }
    t
}

/// The device list of `prj` made directly and through the queries, both compared with the one before.
fn same_device_list(prj: &Project, name: &str) -> Table {
    let an = crate::builtin_analysis(prj);
    let units = openecraft_core::tables::ViewUnits::new();
    let before = device_list_before(prj, &an.index, &units);
    assert_eq!(device_list(prj, &an.index, &units), before, "{name}");
    assert_eq!(*an.report(prj, ReportKind::DeviceList).expect("report"), before, "{name}: through the queries");
    before
}

#[test]
fn the_device_list_is_the_one_before_on_the_examples() {
    for e in openecraft_core::sample::EXAMPLES {
        same_device_list(&(e.build)(), e.key);
    }
    assert!(same_device_list(&openecraft_core::sample::scale_project(40), "scale").rows.len() > 100);
}

/// What the examples do not have together: devices without data beside property columns, a part of several devices, a part
/// the project lacks, one of the catalog, a variant, and columns that count over the project.
#[test]
fn the_device_list_is_the_one_before_on_a_special_project() {
    use openecraft_core::parts::PartRef;
    use openecraft_core::properties::{self, Object, ObjectClass, PropDef};
    let mut prj = demo_project();
    let page = prj.pages.iter().position(|p| p.symbols.len() > 5).expect("a schematic page");
    for (i, (sym, tag)) in [("coil", "-K20"), ("no", "-K20"), ("coil", "-K3"), ("no", "-K100"), ("term", "-X9"), ("coil", "-K03")].into_iter().enumerate() {
        let id = prj.new_id();
        prj.pages[page].symbols.push(SymbolInst { id, sym: sym.into(), tag: tag.into(), pos: openecraft_core::geom::p(30.0 + 50.0 * i as f32, 200.0), ..Default::default() });
    }
    prj.parts.push(Part { number: "T.BASE".into(), manufacturer: "Maker".into(), type_number: "C-9".into(), order_number: " ".into(), description: "Contactor".into(), ..Default::default() });
    prj.parts.push(Part { number: "T.24V".into(), variant_of: "T.BASE".into(), description: "Contactor 24 V".into(), ..Default::default() });
    let stored: BTreeSet<String> = prj.parts.iter().map(|p| p.number.clone()).collect();
    let shipped = openecraft_core::parts::catalog().iter().find(|p| !stored.contains(&p.number)).expect("a part of the catalog alone").number.clone();
    for (tag, numbers) in [("-K20", vec!["T.24V", "T.MISSING", "T.24V"]), ("-K3", vec!["T.24V", shipped.as_str()])] {
        prj.devices.entry(tag.into()).or_default().parts = numbers.into_iter().map(|n| PartRef { number: n.into(), count: 2, ..Default::default() }).collect();
    }
    prj.sync_device_ids();
    let t = same_device_list(&prj, "no properties");
    let row = |t: &Table, tag: &str| t.rows.iter().filter(|r| r[0] == tag).cloned().collect::<Vec<_>>();
    assert_eq!((row(&t, "-K20").len(), row(&t, "-K3").len(), row(&t, "-K100").len(), row(&t, "-X9").len()), (3, 2, 1, 1));
    assert_eq!(row(&t, "-K20")[0][t.column("Manufacturer").unwrap()], "Maker");

    // The columns count on over the pages, so a location depends on the pages before it.
    let plain = row(&t, "-K100")[0][3].clone();
    let frame = openecraft_core::frame::PlotFrame { name: "Paths".into(), column_numbering: openecraft_core::frame::ColumnNumbering::Project, ..Default::default() };
    openecraft_core::frame::set(&mut prj, frame).unwrap();
    prj.pages.iter_mut().for_each(|p| p.frame = "Paths".into());
    // A schematic page before it.
    let first = prj.pages.iter().position(|p| p.kind == PageKind::Schematic).unwrap();
    let mut copy = prj.pages[first].clone();
    (copy.id, copy.name) = (prj.new_id(), "0".into());
    copy.symbols.clear();
    prj.pages.insert(0, copy);
    let t = same_device_list(&prj, "columns over the project");
    assert_ne!(row(&t, "-K100")[0][3], plain);

    // A property of the devices: also of those without data, whose value is the default.
    let def = PropDef { key: "user.room".into(), name: "Room".into(), class: ObjectClass::Device, default: "Hall".into(), ..Default::default() };
    properties::define(&mut prj, def).unwrap();
    properties::set(&mut prj, &Object::Device("-K3".into()), "user.room", "Cellar").unwrap();
    let t = same_device_list(&prj, "a property");
    let room = t.column("Room").unwrap();
    assert_eq!((row(&t, "-K3")[0][room].as_str(), row(&t, "-K3")[1][room].as_str(), row(&t, "-K100")[0][room].as_str()), ("Cellar", "", "Hall"));
}

/// Issue #2342: the list after an edit is the one a full build gives, and only the devices the edit can have changed get
/// new rows.
#[test]
fn the_device_list_after_an_edit_makes_the_rows_of_the_changed_devices_only() {
    use super::device_list::{following, Kept, MADE};
    type Edit = (&'static str, bool, fn(&mut Project, usize, usize));
    let mut prj = openecraft_core::sample::scale_project(40);
    prj.sync_device_ids();
    let idx = Index::build(&prj);
    let (page, at) = (20..prj.pages.len())
        .find_map(|page| prj.pages[page].symbols.iter().position(|s| idx.devices.get(&s.tag).is_some_and(|d| d.mains.iter().any(|l| l.sym_id == s.id))).map(|at| (page, at)))
        .expect("a page with a device");
    let mut kept: Option<Kept> = None;
    let mut list = |prj: &Project, name: &str| {
        let idx = Index::build(prj);
        // As the reports get it (`Area::Rest`): without the counter of new ids, which a new tag raises.
        let rest = Project { pages: Default::default(), next_id: 0, ..prj.clone() };
        let before = MADE.get();
        let (table, now) = following(prj, &idx, Arc::new(rest), kept.take());
        let made = MADE.get() - before;
        kept = now;
        assert_eq!(table, device_list(prj, &idx, &openecraft_core::tables::ViewUnits::new()), "{name}");
        (made, idx.devices.len())
    };
    let (first, all) = list(&prj, "first");
    assert!(first > 100 && all >= first);
    assert_eq!(list(&prj, "nothing changed").0, 0);
    // With `true` only devices of the page or the one named get new rows.
    let edits: [Edit; 9] = [
        ("retagged", true, |prj, page, at| {
            prj.pages[page].symbols[at].set_tag("-K90001");
            prj.sync_device_ids();
        }),
        ("with data", true, |prj, page, at| {
            let tag = prj.pages[page].symbols[at].tag.clone();
            prj.devices.entry(tag).or_default().description = "Described".into();
        }),
        ("retagged to a device there is", true, |prj, page, at| {
            let tag = prj.pages[0].symbols.iter().map(|s| s.tag.clone()).find(|t| !t.is_empty()).unwrap_or("-K1".into());
            prj.pages[page].symbols[at].set_tag(tag);
            prj.sync_device_ids();
        }),
        ("and back", true, |prj, page, at| {
            prj.pages[page].symbols[at].set_tag("-K2");
            prj.sync_device_ids();
        }),
        ("moved", true, |prj, page, at| prj.pages[page].symbols[at].pos.x += 60.0),
        ("function text", true, |prj, page, at| prj.pages[page].symbols[at].function_text = "Pump".into()),
        ("removed", true, |prj, page, at| drop(prj.pages[page].symbols.remove(at))),
        ("page renamed", false, |prj, page, _| prj.pages[page].name = "999".into()),
        ("page removed", false, |prj, page, _| drop(prj.pages.remove(page))),
    ];
    for (name, few, edit) in edits {
        edit(&mut prj, page, at);
        let (made, all) = list(&prj, name);
        assert!(if few { made < all / 4 } else { made > all / 2 }, "{name}: {made} of {all}");
    }
}

/// Issue #2342: every device without data was looked for on all pages.
#[test]
fn the_device_list_goes_through_the_pages_for_no_device() {
    let prj = openecraft_core::sample::scale_project(40);
    let idx = Index::build(&prj);
    let units = openecraft_core::tables::ViewUnits::new();
    let walks = |list: &dyn Fn() -> Table| {
        let before = openecraft_core::properties::walks();
        assert!(!list().rows.is_empty());
        openecraft_core::properties::walks() - before
    };
    assert!(walks(&|| device_list_before(&prj, &idx, &units)) > 100, "the list before");
    assert_eq!(walks(&|| device_list(&prj, &idx, &units)), 0);
}

/// A device is named once at a part it has several times, whatever stands between, and again at the next device.
#[test]
fn the_bill_of_materials_names_a_device_once_for_each_part() {
    use openecraft_core::parts::PartRef;
    let mut prj = Project::default();
    prj.parts.extend(["T.A", "T.B"].map(|n| Part { number: n.into(), ..Default::default() }));
    for (tag, numbers) in [("-K10", vec!["T.A"]), ("-K2", vec!["T.A", "T.B", "T.A"]), ("-K1", vec!["T.B", "T.A"])] {
        let parts = numbers.into_iter().map(|n| PartRef { number: n.into(), count: 1, total: true, id: prj.new_id(), ..Default::default() }).collect();
        prj.devices.entry(tag.into()).or_default().parts = parts;
    }
    prj.sync_device_ids();
    let an = Analysis::build(&prj);
    let groups = bom_groups(&prj, &an.index, &an, &an.ends);
    assert_eq!((groups["T.A"].qty, groups["T.A"].used.join(" ")), (4.0, "-K1 -K2 -K10".to_string()));
    assert_eq!((groups["T.B"].qty, groups["T.B"].used.join(" ")), (2.0, "-K1 -K2".to_string()));
}
