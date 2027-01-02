use super::*;
use crate::analysis::Analysis;
use crate::sample::demo_project;

/// The demo with numbered wires, its markers and its analysis.
fn demo() -> (Project, Analysis) {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    crate::wirenum::renumber(&mut prj, &an.open, &an.netlist, true);
    let an = Analysis::build(&prj);
    (prj, an)
}

fn of(markers: &[Marker], category: Category) -> Vec<&Marker> {
    markers.iter().filter(|m| m.category == category).collect()
}

/// Issue #2342: the bill of materials counts the marker material without making the markers.
#[test]
fn the_material_is_counted_as_the_markers_give_it() {
    let mut projects = vec![("demo", demo().0)];
    projects.extend(crate::sample::EXAMPLES.iter().map(|e| (e.key, (e.build)())));
    let mut kinds = 0;
    for (name, mut prj) in projects {
        if let Some(strip) = crate::strips::strip_tags(&prj).into_iter().next() {
            prj.strips.entry(strip).or_default().spares = 2;
        }
        // Tags without a device name: one is only the location of its enclosure.
        if let Some(e) = prj.layout.enclosures.first_mut() {
            e.name = "+CAB1".into();
        }
        for (i, tag) in ["+CAB1", "Q", ""].into_iter().enumerate() {
            let mut s = crate::model::SymbolInst { id: prj.new_id(), sym: "coil".into(), pos: crate::geom::p(900.0 + 40.0 * i as f32, 900.0), ..Default::default() };
            s.set_tag(tag);
            prj.pages[0].symbols.push(s);
        }
        prj.sync_device_ids();
        let an = Analysis::build(&prj);
        for (wire_text, door) in [(WireText::Number, "M.DOOR"), (WireText::Destination, "M.DEVICE"), (WireText::Number, "")] {
            prj.marking.wire_text = wire_text;
            prj.marking.device_material = "M.DEVICE".into();
            prj.marking.door_material = door.into();
            let markers: BTreeMap<String, u32> = material(&markers(&prj, &an.index, &an.connections)).into_iter().collect();
            assert_eq!(material_counts(&prj, &an.index, &an.connections), markers, "{name}, {door}");
            kinds = kinds.max(markers.len());
        }
    }
    assert!(kinds >= 5, "devices, doors, terminals, wires and cables in one project");
}

#[test]
fn devices_get_markers_door_devices_legend_plates() {
    let (prj, an) = demo();
    let markers = markers(&prj, &an.index, &an.connections);
    let devices = of(&markers, Category::Device);
    let strips = crate::strips::strip_tags(&prj);
    assert_eq!(devices.len(), Index::build(&prj).devices.len() - strips.len());
    let k1 = devices.iter().find(|m| m.group == "-K1").unwrap();
    assert_eq!((k1.text.as_str(), k1.material.as_str(), k1.enclosure.as_str()), ("-K1", "GEN.MARK-DEV", "+CAB1"));
    let s1 = devices.iter().find(|m| m.group == "-S1").unwrap();
    assert_eq!(s1.material, "GEN.MARK-LEG", "door device");
    let m1 = devices.iter().find(|m| m.group == "-M1").unwrap();
    assert_eq!(m1.enclosure, "", "field device");
}

#[test]
fn terminal_markers_in_rail_order() {
    let (mut prj, _) = demo();
    prj.strips.entry("-X1".into()).or_default().spares = 1;
    let markers = markers(&prj, &Index::build(&prj), &[]);
    let texts: Vec<&str> = of(&markers, Category::Terminal).iter().map(|m| m.text.as_str()).collect();
    assert_eq!(texts, ["-X1", "1", "2", "3", "PE", "4"]);
}

#[test]
fn wire_markers_by_number_or_destination() {
    let (mut prj, an) = demo();
    let wires: Vec<&Connection> = an.connections.iter().filter(|c| c.cable.is_empty()).collect();
    assert!(!wires.is_empty() && wires.iter().all(|c| !c.number.is_empty()));
    let markers = markers(&prj, &an.index, &an.connections);
    let numbers = of(&markers, Category::Wire);
    assert_eq!(numbers.len(), wires.len(), "one entry per connection");
    assert!(numbers.iter().all(|m| m.count == 2 && m.material == "GEN.MARK-WIRE"));
    // Cable cores are marked by their cable.
    assert!(an.connections.iter().any(|c| !c.cable.is_empty()));
    let cables = of(&markers, Category::Cable);
    assert!(cables.iter().any(|m| m.text == "-W1" && m.count == 2));

    prj.marking.wire_text = WireText::Destination;
    let destination = super::markers(&prj, &an.index, &an.connections);
    let ends = of(&destination, Category::Wire);
    assert_eq!(ends.len(), 2 * wires.len());
    let c = wires[0];
    let (from, to) = (pin_designation(&prj, c.a), pin_designation(&prj, c.b));
    assert_eq!((ends[0].text.as_str(), ends[1].text.as_str()), (to.as_str(), from.as_str()), "each end shows the other one");
}

#[test]
fn csv_grouped_by_material() {
    let m = |category, material: &str, text: &str| Marker { category, material: material.into(), text: text.into(), count: 1, enclosure: "+CAB1".into(), group: "g".into(), part: PartData::default() };
    let markers = [m(Category::Device, "DEV", "-K1"), m(Category::Wire, "WIRE", "1;2"), m(Category::Device, "DEV", "-K2")];
    let csv = csv(&markers);
    assert!(csv.starts_with("\u{feff}Material;Category;Text;Count;Enclosure;Group\n"));
    let rows: Vec<&str> = csv.lines().skip(1).collect();
    assert_eq!(rows, ["DEV;device;-K1;1;+CAB1;g", "DEV;device;-K2;1;+CAB1;g", "WIRE;wire;\"1;2\";1;+CAB1;g"]);
    assert_eq!(material(&markers), [("DEV".to_string(), 2), ("WIRE".to_string(), 1)]);
}

#[test]
fn settings_are_stored_only_when_changed() {
    let mut prj = demo_project();
    assert!(!prj.to_json().contains("\"marking\""));
    prj.marking.wire_text = WireText::Destination;
    prj.marking.wire_material = "OWN.WIRE".into();
    let back = Project::from_json(&prj.to_json()).unwrap();
    assert_eq!(back.marking, prj.marking);
}

#[test]
fn standard_scheme_keeps_the_csv_layout() {
    let (prj, an) = demo();
    let markers = markers(&prj, &an.index, &an.connections);
    let csv = csv(&markers);
    assert!(csv.starts_with("\u{feff}Material;Category;Text;Count;Enclosure;Group\n"));
    assert_eq!(text(&markers, &scheme(&prj, None).unwrap()), csv);
}

#[test]
fn schemes_choose_columns_rows_and_markers() {
    let (prj, an) = demo();
    let markers = markers(&prj, &an.index, &an.connections);
    let labels: u32 = markers.iter().filter(|m| m.category == Category::Wire).map(|m| m.count).sum();
    let s = Scheme { name: "Wires".into(), columns: vec![Column::Number, Column::Text], separator: "\t".into(), header: false, bom: false, one_row_per_label: true, categories: vec![Category::Wire] };
    let rows = rows(&markers, &s);
    assert_eq!(rows.len() as u32, labels, "one row per printed label");
    assert_eq!(rows[0][0], "1");
    assert_eq!(rows.last().unwrap()[0], labels.to_string());
    let out = text(&markers, &s);
    assert!(!out.starts_with('\u{feff}'));
    assert!(out.lines().all(|l| l.split('\t').count() == 2));
}

#[test]
fn project_schemes_replace_builtin_ones_of_the_same_name() {
    let mut prj = Project::default();
    let n = schemes(&prj).len();
    prj.marking.schemes.push(Scheme { name: "Brady".into(), columns: vec![Column::Text], ..Scheme::default() });
    prj.marking.schemes.push(Scheme { name: "Own".into(), ..Scheme::default() });
    let all = schemes(&prj);
    assert_eq!(all.len(), n + 1);
    assert_eq!(all.iter().find(|s| s.name == "Brady").unwrap().columns, vec![Column::Text]);
    assert!(scheme(&prj, Some("Missing")).is_none());
    prj.marking.scheme = "Own".into();
    assert_eq!(scheme(&prj, None).unwrap().name, "Own");
    assert!(is_builtin("Partex") && !is_builtin("Own"));
}

#[test]
fn cells_with_the_separator_are_quoted() {
    let m = vec![Marker { category: Category::Wire, material: "A,B".into(), text: "x".into(), count: 1, enclosure: String::new(), group: String::new(), part: PartData::default() }];
    let s = Scheme { columns: vec![Column::Material, Column::Text], separator: ",".into(), header: false, bom: false, ..Scheme::default() };
    assert_eq!(text(&m, &s), "\"A,B\",x\n");
    let xlsx = xlsx(&m, &s);
    assert_eq!(crate::xlsx::read(&xlsx).unwrap()[0].1[0], ["A,B", "x"]);
}

#[test]
fn columns_and_categories_parse_their_codes() {
    assert!(Column::ALL.iter().all(|c| Column::parse(c.code()) == Some(*c)));
    assert_eq!(Column::parse("text"), Some(Column::Text));
    assert!(Category::ALL.iter().all(|c| Category::parse(c.code()) == Some(*c)));
    assert_eq!(Category::parse("plug"), None);
}

#[test]
fn a_moved_marking_column_changes_the_export_order() {
    let (prj, an) = demo();
    let markers = markers(&prj, &an.index, &an.connections);
    let mut s = Scheme { name: "Own".into(), columns: vec![Column::Material, Column::Text, Column::Count], ..Scheme::default() };
    move_column(&mut s, Column::Count, Some(Column::Material)).unwrap();
    assert_eq!(s.columns, vec![Column::Count, Column::Material, Column::Text]);
    assert!(text(&markers, &s).trim_start_matches('\u{feff}').starts_with("Count;Material;Text\n"));
    move_column(&mut s, Column::Count, None).unwrap();
    assert_eq!(s.columns, vec![Column::Material, Column::Text, Column::Count]);
}

#[test]
fn move_column_refuses_a_column_not_in_the_scheme() {
    let mut s = Scheme { name: "Own".into(), columns: vec![Column::Material, Column::Text], ..Scheme::default() };
    assert!(move_column(&mut s, Column::Group, None).is_err());
    assert!(move_column(&mut s, Column::Text, Some(Column::Group)).is_err());
    assert_eq!(s.columns, vec![Column::Material, Column::Text]);
}

#[test]
fn the_index_of_the_analysis_gives_the_markers_of_a_fresh_index() {
    for prj in std::iter::once(demo().0).chain(crate::sample::EXAMPLES.iter().map(|e| (e.build)())) {
        let an = Analysis::build(&prj);
        assert_eq!(markers(&prj, &an.index, &an.connections), markers(&prj, &Index::build(&prj), &an.connections));
    }
}

#[test]
fn marking_files_take_the_columns_of_a_standard() {
    let (mut prj, an) = demo();
    let scheme = |columns: Vec<Column>| Scheme { name: "House".into(), columns, ..Scheme::default() };
    prj.marking.schemes.push(scheme(vec![Column::Text]));
    prj.marking.scheme = "House".into();
    prj.standards.libraries.entry("acme".into()).or_default().labeling_scheme.push(scheme(vec![Column::Text, Column::Count]));
    let columns = |prj: &Project| super::scheme(prj, None).unwrap().columns;
    assert_eq!(columns(&prj), [Column::Text]);
    prj.standards.order = vec!["acme".into()];
    assert_eq!(columns(&prj), [Column::Text, Column::Count]);
    assert_eq!(schemes(&prj).iter().filter(|s| s.name == "House").count(), 1);

    let export = crate::exporters::builtin().into_iter().find(|e| e.name == "marking").unwrap();
    let args = serde_json::Map::new();
    let text = (export.run)(&prj, &an, &crate::params::Args(&args)).unwrap().text().unwrap();
    assert_eq!(text.trim_start_matches('\u{feff}').lines().next().unwrap().split(';').count(), 2, "{text}");
}

/// [`markers`] as it was before issue #2342, which went through all pages for every strip.
fn markers_before(prj: &Project, idx: &Index, conns: &[Connection]) -> Vec<Marker> {
    let s = &prj.marking;
    let strip_tags = strips::strip_tags(prj);
    let mut out = Vec::new();
    let mut push = |category, material: &str, text: String, count, enclosure: &str, group: &str| {
        if !text.is_empty() {
            out.push(Marker { category, material: material.into(), text, count, enclosure: enclosure.into(), group: group.into(), part: PartData::default() });
        }
    };
    for tag in idx.sorted_tags().into_iter().filter(|t| !strip_tags.contains(t)) {
        let (enclosure, door) = placement(prj, tag);
        let material = if door { &s.door_material } else { &s.device_material };
        push(Category::Device, material, marked_tag(tag, &enclosure), 1, &enclosure, tag);
    }
    for strip in &strip_tags {
        let (enclosure, _) = placement(prj, strip);
        push(Category::Terminal, &s.terminal_material, marked_tag(strip, &enclosure), 1, &enclosure, strip);
        for e in strips::strip_layout(prj, strip) {
            if let ElementKind::Terminal(label) | ElementKind::Spare(label) = e.kind {
                push(Category::Terminal, &s.terminal_material, label, 1, &enclosure, strip);
            }
        }
    }
    for c in conns.iter().filter(|c| c.cable.is_empty() && c.joint.is_empty()) {
        let (from, to) = (pin_designation(prj, c.a), pin_designation(prj, c.b));
        let (enclosure, _) = placement(prj, &prj.pages[c.a.page].symbols[c.a.sym].tag);
        match s.wire_text {
            WireText::Number => push(Category::Wire, &s.wire_material, c.number.clone(), 2, &enclosure, &c.number),
            WireText::Destination => {
                let group = format!("{from} – {to}");
                push(Category::Wire, &s.wire_material, to.clone(), 1, &enclosure, &group);
                push(Category::Wire, &s.wire_material, from.clone(), 1, &enclosure, &group);
            }
        }
    }
    for c in &prj.cables {
        push(Category::Cable, &s.cable_material, c.tag.clone(), 2, "", &c.tag);
    }
    out
}

fn drawn_connections(prj: &Project) -> Vec<Connection> {
    use crate::netlist::{connections, Netlist};
    connections(prj, &Netlist::build(prj, true), &Netlist::build(prj, false))
}

#[test]
fn the_markers_are_those_before_on_the_examples() {
    let examples = crate::sample::EXAMPLES.iter().map(|e| (e.key, (e.build)()));
    for (name, prj) in examples.chain([("scale", crate::sample::scale_project(40))]) {
        let (idx, conns) = (Index::build(&prj), drawn_connections(&prj));
        // (The part of what is marked came later.)
        let now: Vec<Marker> = markers(&prj, &idx, &conns).into_iter().map(|m| Marker { part: PartData::default(), ..m }).collect();
        assert_eq!(now, markers_before(&prj, &idx, &conns), "{name}");
    }
}

/// Issue #2342: the bill of materials counts the markers, so every strip cost it a walk through all pages.
#[test]
fn the_markers_go_through_the_pages_as_often_for_many_strips_as_for_few() {
    let walks = |pages: usize| {
        let prj = crate::sample::scale_project(pages);
        let (idx, conns) = (Index::build(&prj), drawn_connections(&prj));
        let before = strips::walks();
        assert!(!markers(&prj, &idx, &conns).is_empty());
        (strips::strip_tags(&prj).len(), strips::walks() - before)
    };
    let ((few, small), (many, large)) = (walks(12), walks(48));
    assert!(many > 2 * few, "{few} and {many} strips");
    assert_eq!((small, large), (2, 2));
}

#[test]
fn a_label_shows_the_part_of_what_it_marks() {
    use crate::parts::Part;
    let (mut prj, an) = demo();
    let own = |number: &str| Part { number: number.into(), type_number: format!("T-{number}"), order_number: format!("O-{number}"), manufacturer: "Maker".into(), description: format!("About {number}"), ..Default::default() };
    prj.parts.extend(["CABLE-1"].map(own));
    prj.cables[0].part = "CABLE-1".into();
    prj.cables[1..].iter_mut().for_each(|c| c.part = "NOT-KNOWN".into());
    let markers = markers(&prj, &an.index, &an.connections);
    let part = |c: Category, group: &str, text: &str| markers.iter().find(|m| m.category == c && m.group == group && (text.is_empty() || m.text == text)).unwrap().part.clone();

    let k1 = part(Category::Device, "-K1", "");
    let main = crate::parts::main_part(&prj, None, "-K1").unwrap();
    let data = crate::parts::find_part(&prj, None, main).unwrap();
    assert!(!k1.type_number.is_empty() && !k1.description.is_empty());
    assert_eq!((k1.number.as_str(), &k1.type_number, &k1.order_number, &k1.manufacturer, &k1.description), (main, &data.type_number, &data.order_number, &data.manufacturer, &data.description));
    // The terminals of a strip differ in their parts; its own marker has none.
    let (terminal, pe) = (part(Category::Terminal, "-X1", "1"), part(Category::Terminal, "-X1", "PE"));
    assert!(!terminal.number.is_empty() && !pe.number.is_empty() && terminal != pe);
    assert_eq!(part(Category::Terminal, "-X1", "-X1"), PartData::default());
    assert_eq!(part(Category::Cable, &prj.cables[0].tag, "").order_number, "O-CABLE-1");
    // Without data of the part only its number is known, without a part nothing.
    if let Some(c) = prj.cables.get(1) {
        assert_eq!(part(Category::Cable, &c.tag, ""), PartData { number: "NOT-KNOWN".into(), ..Default::default() });
    }
    assert!(markers.iter().filter(|m| m.category == Category::Wire).all(|m| m.part == PartData::default()));

    let scheme = Scheme { columns: vec![Column::Text, Column::PartNumber, Column::Manufacturer, Column::Description], categories: vec![Category::Cable], ..Default::default() };
    let written = rows(&markers, &scheme);
    assert_eq!(written[0], ["Text", "PartNumber", "Manufacturer", "Description"]);
    assert_eq!(written[1], [prj.cables[0].tag.as_str(), "CABLE-1", "Maker", "About CABLE-1"]);
    assert!(Column::ALL.into_iter().all(|c| Column::parse(c.code()) == Some(c)));
}
