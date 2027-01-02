use super::*;
use crate::geom::p;
use crate::graphics::Layer;
use crate::model::frame::PlotFrame;
use crate::model::forms::Form;
use crate::sample::demo_project;
use crate::symlib::UserSymbol;

/// A copy between projects whose folders are not known.
fn copy_pages(from: &Project, pages: &[u64], to: &mut Project, at: usize) -> Result<Copied, String> {
    copy_pages_between(from, pages, to, at, Folders::default())
}

fn user_symbol(key: &str, name: &str) -> UserSymbol {
    UserSymbol { key: key.into(), name: name.into(), ..Default::default() }
}

/// The demo project with a page that uses a symbol both projects define, one only it
/// defines, a frame and a title block of its own and a text on a layer of its own.
fn source() -> (Project, u64) {
    let mut src = demo_project();
    src.symbols.push(user_symbol("user:shared", "Source drawing"));
    src.symbols.push(user_symbol("user:only_source", "Only in the source"));
    src.forms.frames.push(PlotFrame { name: "Source frame".into(), title_block: "Source block".into(), ..Default::default() });
    src.forms.frames.push(PlotFrame { name: "Both frame".into(), columns: 4, ..Default::default() });
    src.forms.title_blocks.push(Form { name: "Source block".into(), items: Vec::new() });
    src.layers.push(Layer { name: "Notes".into(), ..Default::default() });
    let i = src.pages.iter().position(|pg| pg.kind == PageKind::Schematic && !pg.symbols.is_empty()).unwrap();
    let (a, b, t) = (src.new_id(), src.new_id(), src.new_id());
    let pg = &mut src.pages[i];
    pg.frame = "Source frame".into();
    pg.symbols.push(SymbolInst { id: a, sym: "user:shared".into(), pos: p(300.0, 40.0), ..Default::default() });
    pg.symbols.push(SymbolInst { id: b, sym: "user:only_source".into(), pos: p(320.0, 40.0), ..Default::default() });
    pg.texts.push(TextItem { id: t, pos: p(300.0, 60.0), text: "note".into(), layer: "Notes".into(), ..Default::default() });
    let id = pg.id;
    (src, id)
}

/// A project of another standard: its own drawing of `user:shared` and its own
/// `Both frame`.
fn target() -> Project {
    let mut to = Project::new_default();
    to.symbols.push(user_symbol("user:shared", "Target drawing"));
    to.forms.frames.push(PlotFrame { name: "Both frame".into(), columns: 12, ..Default::default() });
    to
}

fn ids_of(pg: &Page) -> Vec<u64> {
    std::iter::once(pg.id).chain(crate::options::item_ids(pg)).collect()
}

#[test]
fn a_copied_page_gets_new_ids_and_the_targets_standard_and_the_source_is_unchanged() {
    let (src, page) = source();
    let before = src.clone();
    let mut to = target();
    let used: BTreeSet<u64> = to.object_ids().into_iter().collect();
    let first = to.next_id;
    let original = src.pages.iter().find(|pg| pg.id == page).unwrap().clone();

    let end = to.pages.len();
    let r = copy_pages(&src, &[page], &mut to, end).unwrap();
    assert_eq!(src, before, "the source is unchanged");
    assert_eq!(r.pages.len(), 1);
    let pg = to.pages.iter().find(|pg| pg.id == r.pages[0]).unwrap();

    // New ids of the target: none was in use there, every one from its counter.
    let ids = ids_of(pg);
    let automatic = original.conn_defs.iter().filter(|c| c.hidden && !c.fixes_number()).count();
    assert_eq!(ids.len(), ids_of(&original).len() - automatic, "the points of automatic numbers stay behind");
    assert!(ids.iter().all(|id| !used.contains(id) && crate::objectid::counter_of(*id) >= first));
    let all = to.object_ids();
    assert_eq!(all.len(), all.iter().collect::<BTreeSet<_>>().len(), "no id twice in the target");
    assert_eq!(pg.symbols.len(), original.symbols.len());
    assert_eq!(pg.wires.len(), original.wires.len());

    // The target's drawing of `user:shared` is kept and used; no second copy of it.
    let shared: Vec<&UserSymbol> = to.symbols.iter().filter(|s| s.key.starts_with("user:shared")).collect();
    assert_eq!(shared.len(), 1);
    assert_eq!(shared[0].name, "Target drawing");
    assert!(pg.symbols.iter().any(|s| s.sym == "user:shared"));
    assert_eq!(to.symbol("user:shared").unwrap().name, "Target drawing");
    assert!(!r.symbols.contains(&"user:shared".to_string()));
}

#[test]
fn a_copied_terminal_stands_on_the_copy_of_its_block_or_on_none() {
    let (mut src, page) = source();
    let i = src.pages.iter().position(|pg| pg.id == page).unwrap();
    let other = src.pages.iter().position(|pg| pg.id != page && pg.kind == PageKind::Schematic).unwrap();
    let (away, base, on_copied, on_away) = (src.new_id(), src.new_id(), src.new_id(), src.new_id());
    let term = |id: u64, label: &str, level: Option<u8>, block: u64| SymbolInst { id, sym: "user:shared".into(), tag: "-X9".into(), label: label.into(), level, block, ..Default::default() };
    src.pages[other].symbols.push(term(away, "1", None, 0));
    src.pages[i].symbols.push(term(base, "2", None, 0));
    src.pages[i].symbols.push(term(on_copied, "2+", Some(2), base));
    src.pages[i].symbols.push(term(on_away, "1+", Some(2), away));
    let mut to = target();
    let r = copy_pages(&src, &[page], &mut to, 1).unwrap();
    let pg = to.pages.iter().find(|pg| pg.id == r.pages[0]).unwrap();
    let by_label = |l: &str| pg.symbols.iter().find(|s| s.tag == "-X9" && s.label == l).unwrap();
    assert_eq!(by_label("2+").block, by_label("2").id);
    assert_eq!(by_label("1+").block, 0, "its block stayed in the source");
}

#[test]
fn definitions_the_target_lacks_come_with_the_page() {
    let (mut src, page) = source();
    src.symbols.move_symbol("user:only_source", Some("user:shared")).unwrap();
    let mut to = target();
    let r = copy_pages(&src, &[page], &mut to, 1).unwrap();
    assert!(to.symbols.iter().all(|s| s.sort_key.is_empty()), "a place of the source says nothing here");
    // A symbol only the source has.
    assert_eq!(r.symbols, vec!["user:only_source".to_string()]);
    assert_eq!(to.symbol("user:only_source").unwrap().name, "Only in the source");
    // The frame and the title block it names, and the layer of the text.
    assert_eq!(r.frames, vec!["Source frame".to_string()]);
    assert_eq!(r.title_blocks, vec!["Source block".to_string()]);
    assert_eq!(r.layers, vec!["Notes".to_string()]);
    assert!(to.forms.title_blocks.iter().any(|f| f.name == "Source block"));
    // The parts of the devices on the page, which the empty target lacked.
    assert!(!r.parts.is_empty());
    assert!(r.parts.iter().all(|n| to.parts.iter().any(|p| &p.number == n)));
    assert!(to.pages.iter().any(|pg| pg.id == r.pages[0] && pg.frame == "Source frame"));

    // A frame of the same name in the target stays the target's.
    let mut src = src;
    let i = src.pages.iter().position(|pg| pg.id == page).unwrap();
    src.pages[i].frame = "Both frame".into();
    let mut to = target();
    let r = copy_pages(&src, &[page], &mut to, 1).unwrap();
    assert!(r.frames.is_empty());
    assert_eq!(to.forms.frames.iter().filter(|f| f.name == "Both frame").map(|f| f.columns).collect::<Vec<_>>(), vec![12]);
}

#[test]
fn the_line_types_of_shapes_and_copied_layers_come_with_the_page() {
    use crate::graphics::LineTypeDef;
    let (mut src, page) = source();
    let def = |name: &str, dash: f32| LineTypeDef { name: name.into(), pattern: vec![dash, -1.0], ..Default::default() };
    src.line_types = vec![def("Of a shape", 3.0), def("Of a layer", 4.0), def("In both", 5.0), def("Not used", 6.0)];
    let mut layer = Layer::new("Drawn");
    layer.set_line_type("Of a layer", &src.line_types);
    src.layers.push(layer);
    let i = src.pages.iter().position(|pg| pg.id == page).unwrap();
    for name in ["Of a shape", "In both", "dotted"] {
        let mut s = Shape { id: src.new_id(), b: p(40.0, 0.0), layer: "Drawn".into(), ..Default::default() };
        crate::graphics::set_shape_line_type(&mut s, name, &src.line_types);
        src.pages[i].graphics_mut().shapes_mut().push(s);
    }
    let mut to = target();
    to.line_types = vec![def("In both", 9.0)];
    let r = copy_pages(&src, &[page], &mut to, 1).unwrap();
    assert_eq!(r.line_types, ["Of a layer", "Of a shape"]);
    assert_eq!(to.line_types, [def("In both", 9.0), def("Of a layer", 4.0), def("Of a shape", 3.0)], "the target's own stays");
}

#[test]
fn a_frame_a_standard_of_the_source_holds_comes_with_the_page() {
    let (mut src, page) = source();
    let i = src.pages.iter().position(|pg| pg.id == page).unwrap();
    src.pages[i].frame = "Client frame".into();
    let frame = PlotFrame { name: "Client frame".into(), columns: 6, ..Default::default() };
    src.standards.libraries.insert("acme".into(), crate::model::standards::Library { plot_frame: vec![frame], ..Default::default() });
    src.standards.order = vec!["acme".into()];
    let mut to = target();
    let r = copy_pages(&src, &[page], &mut to, 1).unwrap();
    assert_eq!(r.frames, vec!["Client frame".to_string()]);
    assert_eq!(crate::frame::find(&to, "Client frame").columns, 6);
}

#[test]
fn a_symbol_only_a_standard_of_the_source_holds_comes_with_the_page() {
    let (mut src, page) = source();
    let at = src.symbols.iter().position(|s| s.key == "user:only_source").unwrap();
    let own = src.symbols.remove(at);
    src.standards.libraries.entry("acme".into()).or_default().symbol.push(own.clone());
    src.standards.order = vec!["acme".into()];
    let mut to = target();
    let r = copy_pages(&src, &[page], &mut to, 1).unwrap();
    assert!(r.symbols.contains(&own.key), "{:?}", r.symbols);
    assert_eq!(to.symbol(&own.key).unwrap().name, own.name);
}

/// Roadmap F08.5: the part of an area of a terminal strip is named by its main terminal alone.
#[test]
fn the_part_of_an_area_comes_with_the_page() {
    let mut src = demo_project();
    let t = crate::strips::terminals(&src, "-X1").remove(1);
    crate::strips::areas::set_part(&mut src, "-X1", t.id, "GEN.TB-DISC-4").unwrap();
    let page = src.pages[t.page].id;
    let mut to = Project::default();
    let r = copy_pages(&src, &[page], &mut to, 1).unwrap();
    assert!(r.parts.contains(&"GEN.TB-DISC-4".to_string()));
    assert!(to.parts.iter().any(|p| p.number == "GEN.TB-DISC-4"));
}

#[test]
fn a_part_of_the_target_stays_the_targets() {
    let (src, page) = source();
    let mut to = target();
    let i = src.pages.iter().position(|pg| pg.id == page).unwrap();
    let used: BTreeSet<&str> = src.pages[i].symbols.iter().filter_map(|s| src.devices.get(&s.tag)).flat_map(|d| d.parts.iter().map(|p| p.number.as_str())).collect();
    let number = used.iter().next().expect("the page has a device with a part").to_string();
    let mut own = src.parts.iter().find(|p| p.number == number).unwrap().clone();
    own.description = "The target's own".into();
    to.parts.push(own);
    let r = copy_pages(&src, &[page], &mut to, 1).unwrap();
    assert!(!r.parts.contains(&number));
    let kept: Vec<&Part> = to.parts.iter().filter(|p| p.number == number).collect();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].description, "The target's own");
}

#[test]
fn copied_pages_keep_their_names_unless_taken_and_are_not_released() {
    let (mut src, page) = source();
    let i = src.pages.iter().position(|pg| pg.id == page).unwrap();
    src.pages[i].locked = true;
    let name = src.pages[i].name.clone();
    let mut to = target();
    let r = copy_pages(&src, &[page, page], &mut to, 0).unwrap();
    assert_eq!(r.pages.len(), 2);
    assert_eq!(to.pages[0].name, name);
    assert_ne!(to.pages[1].name, name);
    assert!(to.pages[..2].iter().all(|pg| !pg.locked));
    assert_eq!(to.pages[..2].iter().map(|pg| pg.id).collect::<Vec<_>>(), r.pages);
    // Only the copy that got a new number is marked, under the id it has here.
    let marks: Vec<_> = to.numbering.given.iter().filter(|g| g.group == crate::allocation::PAGE).map(|g| (g.scope.clone(), g.value.clone())).collect();
    assert_eq!(marks, [(to.pages[1].id.to_string(), to.pages[1].name.clone())]);
    assert_ne!(to.pages[1].id, page);
}

#[test]
fn pages_of_the_panel_layout_stay_in_their_project() {
    let src = demo_project();
    let mounting = src.pages.iter().find(|pg| matches!(pg.kind, PageKind::Mounting(_))).unwrap().id;
    let mut to = target();
    let before = to.clone();
    assert!(copy_pages(&src, &[mounting], &mut to, 0).is_err());
    assert!(copy_pages(&src, &[], &mut to, 0).is_err());
    assert!(copy_pages(&src, &[u64::MAX], &mut to, 0).is_err());
    assert_eq!(to, before);
}

#[test]
fn copied_objects_get_new_ids_and_free_tags_in_the_target() {
    let (src, page) = source();
    let before = src.clone();
    // The target already has the devices of the page: the copies get new numbers.
    let mut to = src.clone();
    let i = src.pages.iter().position(|pg| pg.id == page).unwrap();
    let coil = src.pages[i].symbols.iter().find(|s| !s.tag.is_empty() && src.symbol(&s.sym).is_some_and(|d| matches!(d.func, crate::symbols::Func::Main { .. }))).unwrap();
    let sel: BTreeSet<u64> = [coil.id].into();
    let target_page = to.pages[i].id;
    let taken: BTreeSet<String> = to.all_tags().into_iter().chain(to.unplaced_tags().map(String::from)).collect();
    let r = copy_objects(&src, page, &sel, &mut to, target_page, Some(p(200.0, 200.0))).unwrap();
    assert_eq!(src, before);
    assert_eq!(r.objects.len(), 1);
    let new = to.pages[i].symbols.iter().find(|s| r.objects.contains(&s.id)).unwrap();
    assert!(!src.object_ids().contains(&new.id));
    assert_ne!(new.tag, coil.tag);
    assert!(!taken.contains(&new.tag), "{} was used in the target", new.tag);
    assert!(r.symbols.is_empty(), "the target has every definition");

    // Nothing chosen, or a released target page.
    assert!(copy_objects(&src, page, &BTreeSet::new(), &mut to, target_page, None).is_err());
    to.pages[i].locked = true;
    assert!(copy_objects(&src, page, &sel, &mut to, target_page, None).is_err());
}

/// A project with a coil -K1 on page 1 and its contact on page 2, and a cable -W1 whose
/// cores run on both pages.
fn across_pages() -> (Project, [u64; 2]) {
    let mut src = Project::new_default();
    let p2 = src.new_id();
    src.pages.push(Page::new(p2, "2", "Contacts", PageKind::Schematic));
    let (a, b) = (src.new_id(), src.new_id());
    src.pages[0].symbols.push(SymbolInst { id: a, sym: "coil".into(), tag: "-K1".into(), pos: p(40.0, 40.0), ..Default::default() });
    src.pages[1].symbols.push(SymbolInst { id: b, sym: "no".into(), tag: "-K1".into(), label: "13".into(), pos: p(40.0, 40.0), ..Default::default() });
    let cable = src.new_id();
    src.cables.push(Cable { id: cable, tag: "-W1".into(), cores: "BN BK".into(), ..Default::default() });
    for (k, core) in [(0, "BN"), (1, "BK")] {
        let w = src.new_id();
        src.pages[k].wires.push(Wire { id: w, a: p(60.0, 40.0), b: p(80.0, 40.0), cable: "-W1".into(), core: core.into(), ..Default::default() });
    }
    let ids = [src.pages[0].id, p2];
    (src, ids)
}

fn tags_on(prj: &Project, pages: &[u64]) -> Vec<String> {
    prj.pages.iter().filter(|p| pages.contains(&p.id)).flat_map(|p| p.symbols.iter().map(|s| s.tag.clone())).collect()
}

fn cables_on(prj: &Project, pages: &[u64]) -> Vec<String> {
    prj.pages.iter().filter(|p| pages.contains(&p.id)).flat_map(|p| p.wires.iter().map(|w| w.cable.clone())).collect()
}

#[test]
fn a_device_and_a_cable_across_copied_pages_keep_one_tag() {
    // Into an empty target: the tags stay as they are, and the cable is there once.
    let (src, pages) = across_pages();
    let mut to = Project::new_default();
    let r = copy_pages(&src, &pages, &mut to, 1).unwrap();
    assert_eq!(tags_on(&to, &r.pages), ["-K1", "-K1"]);
    assert_eq!(cables_on(&to, &r.pages), ["-W1", "-W1"]);
    assert_eq!(to.cables.iter().filter(|c| c.tag == "-W1").count(), 1);
    assert!(r.renamed.is_empty());
    let contact = to.pages.iter().find(|p| p.id == r.pages[1]).unwrap().symbols[0].label.clone();
    assert_eq!(contact, "13", "the designation of the contact stays");

    // Into a target that has -K1 and -W1: both pages take the same new tags.
    let mut to = Project::new_default();
    let (id, c) = (to.new_id(), to.new_id());
    to.pages[0].symbols.push(SymbolInst { id, sym: "coil".into(), tag: "-K1".into(), ..Default::default() });
    to.cables.push(Cable { id: c, tag: "-W1".into(), ..Default::default() });
    let r = copy_pages(&src, &pages, &mut to, 1).unwrap();
    let tags = tags_on(&to, &r.pages);
    assert_eq!(tags[0], tags[1]);
    assert_ne!(tags[0], "-K1");
    let cables = cables_on(&to, &r.pages);
    assert_eq!(cables[0], cables[1]);
    assert_ne!(cables[0], "-W1");
    assert_eq!(to.cables.iter().filter(|c| c.tag == cables[0]).count(), 1);
    assert_eq!(r.renamed.len(), 2);
    // The target's own -K1 is untouched.
    assert_eq!(to.pages[0].symbols[0].tag, "-K1");
}

#[test]
fn a_copied_page_takes_a_name_of_the_section_it_lands_in() {
    // An unsectioned page into a section: its number there.
    let (src, page) = source();
    let local = src.pages.iter().find(|p| p.id == page).unwrap().name.clone();
    let mut to = target();
    let s = crate::sections::add(&mut to, 0, "Main");
    to.pages[0].section = s;
    to.pages[0].name = "1.1".into();
    let r = copy_pages(&src, &[page], &mut to, 1).unwrap();
    let pg = to.pages.iter().find(|p| p.id == r.pages[0]).unwrap();
    assert_eq!(pg.section, s);
    assert_eq!(pg.name, format!("1.{local}"));

    // A page of a section into a project without sections: its number alone.
    let mut src = Project::new_default();
    let s = crate::sections::add(&mut src, 0, "Second");
    src.pages[0].section = s;
    src.pages[0].name = "1.4".into();
    let mut to = target();
    let r = copy_pages(&src, &[src.pages[0].id], &mut to, 1).unwrap();
    assert_eq!(to.pages.iter().find(|p| p.id == r.pages[0]).unwrap().name, "4");
}

#[test]
fn a_report_scheme_is_found_by_its_kind_and_name() {
    use crate::model::forms::ReportScheme;
    let terminals: ReportId = crate::model::ReportKind::TerminalDiagram.into();
    let devices: ReportId = crate::model::ReportKind::DeviceList.into();
    let mut src = Project::new_default();
    src.forms.schemes.push(ReportScheme { name: "Workshop".into(), kind: devices, form: Default::default() });
    src.forms.schemes.push(ReportScheme { name: "Workshop".into(), kind: terminals, form: Default::default() });
    let id = src.new_id();
    let mut pg = Page::new(id, "2", "Terminals", PageKind::Report(terminals));
    pg.report = Some(crate::model::report_blocks::ReportPart { scheme: "Workshop".into(), ..Default::default() });
    src.pages.push(pg);
    // The target has a scheme of that name for another report only.
    let mut to = Project::new_default();
    to.forms.schemes.push(ReportScheme { name: "Workshop".into(), kind: devices, form: Default::default() });
    let r = copy_pages(&src, &[id], &mut to, 1).unwrap();
    assert_eq!(r.schemes, ["Workshop"]);
    assert!(to.forms.schemes.iter().any(|s| s.name == "Workshop" && s.kind == terminals));
    assert_eq!(to.forms.schemes.len(), 2);
}

#[test]
fn a_copied_report_page_brings_its_definition() {
    use crate::model::forms::ReportDef;
    let mut src = Project::new_default();
    let def = |title: &str| ReportDef { name: "parts_by_number".into(), title: title.into(), ..Default::default() };
    src.forms.report_defs = vec![def("Parts"), ReportDef { name: "unused".into(), ..Default::default() }];
    let id = src.new_id();
    src.pages.push(Page::new(id, "2", "Parts", PageKind::Report(ReportId::new("parts_by_number"))));
    let mut to = Project::new_default();
    let r = copy_pages(&src, &[id], &mut to, 1).unwrap();
    assert_eq!((r.report_defs.as_slice(), r.definitions()), (["parts_by_number".to_string()].as_slice(), 1));
    assert_eq!(to.forms.report_defs, [def("Parts")]);
    // The definition of that name the target has stays.
    let mut to = Project::new_default();
    to.forms.report_defs = vec![def("Own")];
    assert!(copy_pages(&src, &[id], &mut to, 1).unwrap().report_defs.is_empty());
    assert_eq!(to.forms.report_defs, [def("Own")]);
}

#[test]
fn property_rows_of_copied_symbols_and_devices_come_along() {
    use crate::properties::{self, DataType, Object, ObjectClass, PropDef};
    let define = |prj: &mut Project| {
        properties::define(prj, PropDef { key: "user.note".into(), name: "Note".into(), class: ObjectClass::Function, ty: DataType::Text, ..Default::default() }).unwrap();
        properties::define(prj, PropDef { key: "user.supplier".into(), name: "Supplier".into(), class: ObjectClass::Device, ty: DataType::Text, ..Default::default() }).unwrap();
    };
    let (mut src, pages) = across_pages();
    define(&mut src);
    src.sync_device_ids();
    let coil = src.pages[0].symbols[0].id;
    properties::set(&mut src, &Object::Function(coil), "user.note", "row of the symbol").unwrap();
    properties::set(&mut src, &Object::Device("-K1".into()), "user.supplier", "X").unwrap();
    assert!(!src.property_rows.is_empty());
    let text = |prj: &Project, object: u64, key: &str| properties::row_texts(prj, object).into_iter().find(|(k, _)| k == key).map(|(_, v)| v);

    // A page.
    let mut to = Project::new_default();
    define(&mut to);
    let r = copy_pages(&src, &pages[..1], &mut to, 1).unwrap();
    let new = to.pages.iter().find(|p| p.id == r.pages[0]).unwrap().symbols[0].id;
    assert_eq!(text(&to, new, "user.note").as_deref(), Some("row of the symbol"));
    assert_eq!(text(&to, to.device_id("-K1").unwrap(), "user.supplier").as_deref(), Some("X"));

    // Objects.
    let mut to = Project::new_default();
    define(&mut to);
    let onto = to.pages[0].id;
    let r = copy_objects(&src, pages[0], &[coil].into(), &mut to, onto, None).unwrap();
    let new = *r.objects.iter().next().unwrap();
    assert_eq!(text(&to, new, "user.note").as_deref(), Some("row of the symbol"));
    let tag = to.pages[0].symbols.iter().find(|s| s.id == new).unwrap().tag.clone();
    assert_eq!(text(&to, to.device_id(&tag).unwrap(), "user.supplier").as_deref(), Some("X"));
}

#[test]
fn objects_go_onto_drawing_pages_only() {
    let (src, pages) = across_pages();
    let mut to = Project::new_default();
    let id = to.new_id();
    to.pages.push(Page::new(id, "2", "Parts list", PageKind::Report(crate::model::ReportKind::BillOfMaterials.into())));
    let sel: BTreeSet<u64> = [src.pages[0].symbols[0].id].into();
    let before = to.clone();
    assert!(copy_objects(&src, pages[0], &sel, &mut to, id, None).is_err());
    assert_eq!(to, before);
}

#[test]
fn layers_of_placed_property_texts_come_along_and_relative_reference_paths_are_dropped() {
    let (mut src, pages) = across_pages();
    src.layers.push(Layer { name: "Internal".into(), print: false, ..Default::default() });
    let mut prop = PlacedProp::default();
    prop.text.layer = "Internal".into();
    src.pages[0].symbols[0].props.push(prop);
    src.layers.push(Layer { name: "Tags".into(), ..Default::default() });
    let mut tag = crate::model::TagText::default();
    tag.text.layer = "Tags".into();
    src.pages[0].symbols[0].tag_text = Some(tag);
    let (a, b) = (src.new_id(), src.new_id());
    src.pages[0].graphics_mut().ref_drawings_mut().push(RefDrawing { id: a, path: "plans/floor.dxf".into(), ..Default::default() });
    src.pages[0].graphics_mut().ref_drawings_mut().push(RefDrawing { id: b, path: "/shared/plans/floor.dxf".into(), ..Default::default() });
    let mut to = Project::new_default();
    let r = copy_pages(&src, &pages[..1], &mut to, 1).unwrap();
    let mut layers = r.layers.clone();
    layers.sort();
    assert_eq!(layers, ["Internal", "Tags"]);
    let pg = to.pages.iter().find(|p| p.id == r.pages[0]).unwrap();
    let paths: Vec<&str> = pg.graphics().ref_drawings().iter().map(|r| r.path.as_str()).collect();
    assert_eq!(paths, ["", "/shared/plans/floor.dxf"]);
    assert_eq!(r.unlinked, ["plans/floor.dxf"]);
}

#[test]
fn relative_reference_paths_are_rebased_when_both_folders_are_known() {
    let (mut src, pages) = across_pages();
    for path in ["../architect/a.dwg", "refs/b.dwg"] {
        let id = src.new_id();
        src.pages[0].graphics_mut().ref_drawings_mut().push(RefDrawing { id, path: path.into(), ..Default::default() });
    }
    let mut to = Project::new_default();
    let folders = Folders { from: Some(Path::new("/work/src")), to: Some(Path::new("/work/dst")) };
    let r = copy_pages_between(&src, &pages[..1], &mut to, 1, folders).unwrap();
    let pg = to.pages.iter().find(|p| p.id == r.pages[0]).unwrap();
    let paths: Vec<&str> = pg.graphics().ref_drawings().iter().map(|r| r.path.as_str()).collect();
    assert_eq!(paths, ["../architect/a.dwg", "../src/refs/b.dwg"]);
    assert!(r.unlinked.is_empty());
}

#[test]
fn a_new_tag_names_no_device_or_cable_of_a_source_page_not_copied() {
    // -K1 and -W1 on page 1, -K3 and -W3 on page 2; only page 1 is copied.
    let (mut src, pages) = across_pages();
    src.pages[1].symbols[0].tag = "-K3".into();
    src.pages[1].wires[0].cable = "-W3".into();
    src.cables[0].cores = "BN".into();
    let w3 = src.new_id();
    src.cables.push(Cable { id: w3, tag: "-W3".into(), cores: "BK BU".into(), ..Default::default() });
    src.devices.insert("-K1".into(), DeviceData { description: "Coil of page 1".into(), ..Default::default() });
    src.devices.insert("-K3".into(), DeviceData { description: "Coil of page 2".into(), ..Default::default() });
    // The target has -K1, -K2, -W1 and -W2: the next free ones would be -K3 and -W3.
    let mut to = Project::new_default();
    for tag in ["-K1", "-K2"] {
        let id = to.new_id();
        to.pages[0].symbols.push(SymbolInst { id, sym: "coil".into(), tag: tag.into(), ..Default::default() });
    }
    for tag in ["-W1", "-W2"] {
        let id = to.new_id();
        to.cables.push(Cable { id, tag: tag.into(), ..Default::default() });
    }
    let r = copy_pages(&src, &pages[..1], &mut to, 1).unwrap();
    let tag = tags_on(&to, &r.pages)[0].clone();
    assert!(!["-K1", "-K2", "-K3"].contains(&tag.as_str()), "{tag}");
    assert_eq!(to.devices[&tag].description, "Coil of page 1");
    let cable = cables_on(&to, &r.pages)[0].clone();
    assert!(!["-W1", "-W2", "-W3"].contains(&cable.as_str()), "{cable}");
    assert_eq!(to.cables.iter().filter(|c| c.tag == cable).map(|c| c.cores.as_str()).collect::<Vec<_>>(), ["BN"]);
    assert!(!to.cables.iter().any(|c| c.tag == "-W3"), "the cable of page 2 stays out");
    assert_eq!(r.renamed, [("-K1".to_string(), tag), ("-W1".to_string(), cable)]);
}

#[test]
fn with_page_numbers_per_designation_a_copy_takes_a_free_name_of_its_designation() {
    use crate::model::structure::PageNumbers;
    let mut to = Project::new_default();
    to.structures.page_numbers = PageNumbers::PerDesignation;
    to.pages[0].function = "A1".into();
    for name in ["2", "3"] {
        let id = to.new_id();
        let mut pg = Page::new(id, name, "", PageKind::Schematic);
        pg.function = "A1".into();
        to.pages.push(pg);
    }
    let mut src = Project::new_default();
    src.pages[0].name = "2".into();
    src.pages[0].function = "A1".into();
    let id = src.new_id();
    let mut b = Page::new(id, "2", "", PageKind::Schematic);
    b.function = "B1".into();
    src.pages.push(b);
    let r = copy_pages(&src, &[src.pages[0].id, id], &mut to, 3).unwrap();
    let full: Vec<(String, String)> = to.pages.iter().map(|p| (p.function.clone(), p.name.clone())).collect();
    let copies: Vec<&(String, String)> = r.pages.iter().map(|id| &full[to.pages.iter().position(|p| p.id == *id).unwrap()]).collect();
    // =A1/2 is taken: the next of =A1; =B1/2 is free.
    assert_eq!(copies, [&("A1".to_string(), "4".to_string()), &("B1".to_string(), "2".to_string())]);
    let distinct: BTreeSet<&(String, String)> = full.iter().collect();
    assert_eq!(distinct.len(), full.len(), "no full page name twice");
}

#[test]
fn a_plc_card_joins_no_other_station_of_the_same_name() {
    use crate::model::plc_hw::Station;
    let (mut src, pages) = across_pages();
    src.pages[0].symbols[0].tag = "-A2".into();
    src.plc.stations.push(Station { id: 5, name: "S1".into(), address: "192.168.0.10".into(), ..Default::default() });
    src.plc_cards.insert("-A2".into(), PlcCard { station: 5, slot: "3".into(), ..Default::default() });
    // Another S1 in the target: the source's comes along under a free name.
    let mut to = Project::new_default();
    to.plc.stations.push(Station { id: 5, name: "S1".into(), address: "10.0.0.1".into(), ..Default::default() });
    let r = copy_pages(&src, &pages[..1], &mut to, 1).unwrap();
    let card = to.plc_cards.values().next().unwrap();
    assert_eq!(to.plc.station_name(card.station), "S1 2", "never the target's station of the source's ID");
    assert_eq!(to.plc.stations.iter().map(|s| (s.name.as_str(), s.address.as_str())).collect::<Vec<_>>(), [("S1", "10.0.0.1"), ("S1 2", "192.168.0.10")]);
    assert!(r.renamed.contains(&("S1".to_string(), "S1 2".to_string())));
    // The same station in the target: the card joins it.
    let mut to = Project::new_default();
    to.plc.stations.push(src.plc.stations[0].clone());
    copy_pages(&src, &pages[..1], &mut to, 1).unwrap();
    assert_eq!(to.plc.station_name(to.plc_cards.values().next().unwrap().station), "S1");
    assert_eq!(to.plc.stations.len(), 1);
}

#[test]
fn content_of_options_keeps_its_option_and_is_refused_where_that_is_switched_the_other_way() {
    use crate::options;
    let (mut src, pages) = across_pages();
    let coil = src.pages[0].symbols[0].id;
    options::define(&mut src, "Heater", "", "").unwrap();
    options::assign(&mut src, "Heater", &[coil]).unwrap();

    // Active: the copy belongs to the option in the target too.
    let mut to = Project::new_default();
    let r = copy_pages(&src, &pages[..1], &mut to, 1).unwrap();
    let new = to.pages.iter().find(|p| p.id == r.pages[0]).unwrap().symbols[0].id;
    assert_eq!(to.model_options.option_of(new).map(|o| o.name.as_str()), Some("Heater"));
    assert_eq!(r.options, ["Heater"]);
    // Into a target whose option of that name is switched off: refused.
    let mut to = Project::new_default();
    options::define(&mut to, "Heater", "", "").unwrap();
    options::set_active(&mut to, "Heater", false).unwrap();
    let before = to.clone();
    assert!(copy_pages(&src, &pages[..1], &mut to, 1).is_err());
    assert_eq!(to, before);

    // Switched off in the source: the coil comes along switched off.
    options::set_active(&mut src, "Heater", false).unwrap();
    let mut to = Project::new_default();
    let r = copy_pages(&src, &pages[..1], &mut to, 1).unwrap();
    let copy = to.pages.iter().find(|p| p.id == r.pages[0]).unwrap();
    assert_eq!((copy.symbols.len(), copy.switched_off_items().len()), (src.pages[0].symbols.len(), 1));
    assert!(!to.model_options.get("Heater").unwrap().active);
    // The target shows the option: the hidden coil would come into effect there.
    let mut to = Project::new_default();
    options::define(&mut to, "Heater", "", "").unwrap();
    let before = to.clone();
    let e = copy_pages(&src, &pages[..1], &mut to, 1).unwrap_err();
    assert!(e.contains("Heater"), "{e}");
    assert_eq!(to, before);
}

#[test]
fn a_relative_project_folder_is_taken_from_the_current_folder_before_rebasing() {
    let (mut src, pages) = across_pages();
    let id = src.new_id();
    src.pages[0].graphics_mut().ref_drawings_mut().push(RefDrawing { id, path: "refs/b.dwg".into(), ..Default::default() });
    let cwd = std::env::current_dir().unwrap();
    let paths = |folders: Folders| {
        let mut to = Project::new_default();
        let r = copy_pages_between(&src, &pages[..1], &mut to, 1, folders).unwrap();
        assert!(r.unlinked.is_empty());
        to.pages.iter().find(|p| p.id == r.pages[0]).unwrap().graphics().ref_drawings()[0].path.clone()
    };
    // The source opened as `src.oec` (its folder ""), the target by its absolute path.
    let dst = cwd.join("dst");
    assert_eq!(paths(Folders { from: Some(Path::new("")), to: Some(&dst) }), "../refs/b.dwg");
    // The source by its absolute path, the target as `dst/main.oec`.
    let from = cwd.join("src");
    assert_eq!(paths(Folders { from: Some(&from), to: Some(Path::new("dst")) }), "../src/refs/b.dwg");
    // A target without a folder keeps the absolute path of the file.
    let full = cwd.join("src").join("refs").join("b.dwg").to_string_lossy().replace('\\', "/");
    assert_eq!(paths(Folders { from: Some(&from), to: None }), full);
}

#[test]
fn copied_objects_follow_the_option_rules_of_pages() {
    use crate::options;
    let (mut src, pages) = across_pages();
    let coil = src.pages[0].symbols[0].id;
    options::define(&mut src, "Heater", "", "").unwrap();
    options::assign(&mut src, "Heater", &[coil]).unwrap();
    let sel: BTreeSet<u64> = [coil].into();
    // The copy joins a copy of the option.
    let mut to = Project::new_default();
    let onto = to.pages[0].id;
    let r = copy_objects(&src, pages[0], &sel, &mut to, onto, None).unwrap();
    let new = *r.objects.iter().next().unwrap();
    assert_eq!(to.model_options.option_of(new).map(|o| o.name.as_str()), Some("Heater"));
    assert_eq!(r.options, ["Heater"]);
    // The target's option of that name is switched off: refused.
    let mut to = Project::new_default();
    options::define(&mut to, "Heater", "", "").unwrap();
    options::set_active(&mut to, "Heater", false).unwrap();
    let before = to.clone();
    let onto = to.pages[0].id;
    let e = copy_objects(&src, pages[0], &sel, &mut to, onto, None).unwrap_err();
    assert!(e.contains("Heater"), "{e}");
    assert_eq!(to, before);
}

#[test]
fn copied_objects_put_their_cards_on_the_racks_of_the_copied_station() {
    use crate::model::plc_hw::{Rack, Station};
    let (mut src, pages) = across_pages();
    src.pages[0].symbols[0].tag = "-A2".into();
    let racks = vec![Rack { id: 9, number: "1".into(), slots: 8, ..Default::default() }];
    src.plc.stations.push(Station { id: 5, name: "S1".into(), racks, ..Default::default() });
    src.plc_cards.insert("-A2".into(), PlcCard { station: 5, rack: 9, slot: "3".into(), ..Default::default() });
    let sel: BTreeSet<u64> = [src.pages[0].symbols[0].id].into();
    let mut to = Project::new_default();
    let onto = to.pages[0].id;
    copy_objects(&src, pages[0], &sel, &mut to, onto, None).unwrap();
    let st = to.plc.station("S1").unwrap();
    assert!(st.racks.iter().all(|r| r.id != 0), "the copied racks have IDs of the target");
    assert_eq!(st.racks.iter().map(|r| (r.number.as_str(), r.slots)).collect::<Vec<_>>(), [("1", 8)]);
    let card = &to.plc_cards["-A2"];
    assert_eq!((card.rack, card.rack_number.as_str()), (st.racks[0].id, ""), "the card is on the copied rack");
}

#[test]
fn copied_objects_follow_the_station_rules_of_pages_and_report_their_new_tags() {
    use crate::model::plc_hw::Station;
    let (mut src, pages) = across_pages();
    src.pages[0].symbols[0].tag = "-A2".into();
    src.plc.stations.push(Station { id: 5, name: "S1".into(), address: "192.168.0.10".into(), ..Default::default() });
    src.plc_cards.insert("-A2".into(), PlcCard { station: 5, slot: "3".into(), ..Default::default() });
    let sel: BTreeSet<u64> = [src.pages[0].symbols[0].id].into();
    let mut to = Project::new_default();
    to.plc.stations.push(Station { id: 5, name: "S1".into(), address: "10.0.0.1".into(), ..Default::default() });
    let onto = to.pages[0].id;
    let r = copy_objects(&src, pages[0], &sel, &mut to, onto, None).unwrap();
    assert_eq!(to.plc.station_name(to.plc_cards["-A2"].station), "S1 2");
    assert_eq!(to.plc.stations.iter().map(|s| (s.name.as_str(), s.address.as_str())).collect::<Vec<_>>(), [("S1", "10.0.0.1"), ("S1 2", "192.168.0.10")]);
    assert!(r.renamed.contains(&("S1".to_string(), "S1 2".to_string())));

    // A tag the target uses: the copy's new tag is reported.
    let (src, pages) = across_pages();
    let mut to = Project::new_default();
    let id = to.new_id();
    to.pages[0].symbols.push(SymbolInst { id, sym: "coil".into(), tag: "-K1".into(), ..Default::default() });
    let onto = to.pages[0].id;
    let r = copy_objects(&src, pages[0], &[src.pages[0].symbols[0].id].into(), &mut to, onto, Some(p(200.0, 200.0))).unwrap();
    let new = to.pages[0].symbols.iter().find(|s| r.objects.contains(&s.id)).unwrap().tag.clone();
    assert_ne!(new, "-K1");
    assert_eq!(r.renamed, [("-K1".to_string(), new)]);
}

#[test]
fn an_option_condition_with_a_configurator_option_the_target_lacks_is_dropped_and_reported() {
    use crate::model::config::ConfigOption;
    use crate::options;
    let (mut src, pages) = across_pages();
    for (name, value) in [("VARIANT", "big"), ("HEAT", "yes")] {
        src.configuration.options.push(ConfigOption { name: name.into(), value: value.into(), ..Default::default() });
    }
    let coil = src.pages[0].symbols[0].id;
    options::define(&mut src, "Heater", "", "VARIANT=big & HEAT=yes").unwrap();
    options::assign(&mut src, "Heater", &[coil]).unwrap();
    // The first clause does not hold in the target, the second names an option it lacks.
    let mut to = Project::new_default();
    to.configuration.options.push(ConfigOption { name: "VARIANT".into(), value: "small".into(), ..Default::default() });
    let r = copy_pages(&src, &pages[..1], &mut to, 1).unwrap();
    assert_eq!(to.model_options.get("Heater").unwrap().condition, "");
    assert_eq!(r.unconditioned, ["Heater"]);
    assert!(options::by_conditions(&to).is_ok(), "the target's conditions still switch");
    // Every name known and the condition holding: it is kept.
    to.configuration.options[0].value = "big".into();
    to.configuration.options.push(ConfigOption { name: "HEAT".into(), value: "yes".into(), ..Default::default() });
    let mut to2 = to.clone();
    to2.model_options.options.clear();
    let r = copy_pages(&src, &pages[..1], &mut to2, 1).unwrap();
    assert_eq!(to2.model_options.get("Heater").unwrap().condition, "VARIANT=big & HEAT=yes");
    assert!(r.unconditioned.is_empty());
}

#[test]
fn a_copied_station_brings_its_bus_system_and_controller_and_no_head_of_the_target() {
    use crate::model::plc_hw::{BusSystem, Station};
    let (mut src, pages) = across_pages();
    src.pages[0].symbols[0].tag = "-A2".into();
    src.plc.networks.push(BusSystem { id: 7, name: "PN1".into(), subnet: "192.168.0.0".into(), ..Default::default() });
    src.plc.stations.push(Station { id: 3, name: "CPU1".into(), bus: 7, address: "192.168.0.1".into(), ..Default::default() });
    src.plc.stations.push(Station { id: 4, name: "ET1".into(), bus: 7, controller: 3, tag: "-A9".into(), address: "192.168.0.20".into(), ..Default::default() });
    src.plc_cards.insert("-A2".into(), PlcCard { station: 4, ..Default::default() });
    // The target has another CPU1 and a device -A9 of its own.
    let mut to = Project::new_default();
    to.plc.stations.push(Station { id: 4, name: "CPU1".into(), address: "10.0.0.1".into(), ..Default::default() });
    to.devices.insert("-A9".into(), DeviceData { description: "The target's own".into(), ..Default::default() });
    let r = copy_pages(&src, &pages[..1], &mut to, 1).unwrap();
    assert_eq!(r.networks, ["PN1"]);
    assert!(to.plc.network("PN1").is_some());
    let et = to.plc.stations.iter().find(|s| s.name == "ET1").unwrap();
    assert_eq!(to.plc.bus_name(et.bus), "PN1", "the station refers to the copy of its bus system");
    assert_eq!(to.plc.station_name(et.controller), "CPU1 2", "the controller came along under a free name");
    assert_eq!(et.tag, "", "the target's -A9 is no head of it");
    assert_eq!(to.plc.stations.iter().find(|s| s.name == "CPU1 2").unwrap().address, "192.168.0.1");
    assert!(r.definitions() >= 1);
}

#[test]
fn cards_of_one_station_copied_one_after_the_other_join_one_station() {
    use crate::model::plc_hw::Station;
    let (mut src, pages) = across_pages();
    src.pages[0].symbols[0].tag = "-A2".into();
    src.pages[1].symbols[0].tag = "-A3".into();
    src.plc.stations.push(Station { id: 5, name: "PLC".into(), address: "192.168.0.10".into(), ..Default::default() });
    for tag in ["-A2", "-A3"] {
        src.plc_cards.insert(tag.into(), PlcCard { station: 5, ..Default::default() });
    }
    let mut to = Project::new_default();
    to.plc.stations.push(Station { id: 5, name: "PLC".into(), address: "10.0.0.1".into(), ..Default::default() });
    copy_pages(&src, &pages[..1], &mut to, 1).unwrap();
    let r = copy_pages(&src, &pages[1..], &mut to, 2).unwrap();
    assert_eq!(to.plc.stations.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["PLC", "PLC 2"]);
    assert_eq!(to.plc.station_name(to.plc_cards["-A2"].station), "PLC 2");
    assert_eq!(to.plc.station_name(to.plc_cards["-A3"].station), "PLC 2");
    assert!(r.renamed.contains(&("PLC".to_string(), "PLC 2".to_string())));
}

#[test]
fn a_macro_with_parameters_comes_along_with_its_box_unless_the_target_has_its_own() {
    use crate::model::{macro_box::MacroBox, macros::Macro};
    let (mut src, pages) = across_pages();
    let item = src.pages[0].symbols[0].id;
    let id = src.new_id();
    src.pages[0].macro_boxes.push(MacroBox { id, name: "Motor".into(), items: vec![item], ..Default::default() });
    let class = |text: &str| -> Macro { serde_json::from_value(serde_json::json!({"name": "Motor", "description": text, "parameters": [{"name": "power"}]})).unwrap() };
    src.component_classes.push(class("source").into());
    let mut to = Project::new_default();
    let copied = copy_pages(&src, &pages[..1], &mut to, 1).unwrap();
    assert_eq!((copied.macros, &to.component_classes), (vec!["Motor".to_string()], &src.component_classes));
    let mut to = Project::new_default();
    to.component_classes.push(class("own").into());
    let copied = copy_pages(&src, &pages[..1], &mut to, 1).unwrap();
    assert!(copied.macros.is_empty());
    assert_eq!(to.component_classes[0].description, "own");

    // Of a standard of the source: that one comes along, into General, unless a standard of the target has its own.
    src.standards.order = vec!["acme".into()];
    src.standards.libraries.entry("acme".into()).or_default().component_class.push(class("acme").into());
    let mut to = Project::new_default();
    let copied = copy_pages(&src, &pages[..1], &mut to, 1).unwrap();
    assert_eq!((copied.macros, to.component_classes[0].description.as_str()), (vec!["Motor".to_string()], "acme"));
    let mut to = Project::new_default();
    to.standards = src.standards.clone();
    let copied = copy_pages(&src, &pages[..1], &mut to, 1).unwrap();
    assert!(copied.macros.is_empty() && to.component_classes.is_empty());
}

#[test]
fn window_macro_boxes_and_open_line_ends_come_along_with_the_new_ids() {
    use crate::model::macro_box::MacroBox;
    let (mut src, pages) = across_pages();
    let (coil, wire) = (src.pages[0].symbols[0].id, src.pages[0].wires[0].id);
    let b = src.new_id();
    src.pages[0].macro_boxes.push(MacroBox { id: b, name: "Motor".into(), variant: "B".into(), items: vec![coil, u64::MAX], ..Default::default() });
    src.pages[0].moved_lines.push(MovedLine { wire, at: p(60.0, 40.0), symbol: coil, point: 2 });
    src.pages[0].moved_lines.push(MovedLine { wire, at: p(60.0, 40.0), symbol: u64::MAX, point: 2 });
    src.pages[0].moved_lines.push(MovedLine { wire: u64::MAX, at: p(0.0, 0.0), ..Default::default() });
    let mut to = Project::new_default();
    let r = copy_pages(&src, &pages[..1], &mut to, 1).unwrap();
    let pg = to.pages.iter().find(|p| p.id == r.pages[0]).unwrap();
    assert_eq!(pg.macro_boxes.len(), 1);
    let mb = &pg.macro_boxes[0];
    assert_eq!((mb.name.as_str(), mb.variant.as_str()), ("Motor", "B"));
    assert_eq!(mb.items, [pg.symbols[0].id]);
    assert_ne!(mb.id, b);
    // The new ids of both; a symbol that is not on the page is no connection point of the copy.
    let line = MovedLine { wire: pg.wires[0].id, at: p(60.0, 40.0), symbol: pg.symbols[0].id, point: 2 };
    assert_eq!(pg.moved_lines, [line, MovedLine { symbol: 0, point: 0, ..line }]);
}

#[test]
fn property_definitions_the_target_lacks_come_with_the_values_that_use_them() {
    use crate::properties::{self, DataType, Object, ObjectClass, PropDef};
    let (mut src, pages) = across_pages();
    properties::define(&mut src, PropDef { key: "user.note".into(), name: "Note".into(), class: ObjectClass::Function, ty: DataType::Text, ..Default::default() }).unwrap();
    properties::define(&mut src, PropDef { key: "user.supplier".into(), name: "Supplier".into(), class: ObjectClass::Device, ty: DataType::Text, ..Default::default() }).unwrap();
    properties::define(&mut src, PropDef { key: "user.unused".into(), name: "Unused".into(), class: ObjectClass::Device, ty: DataType::Text, ..Default::default() }).unwrap();
    src.sync_device_ids();
    let coil = src.pages[0].symbols[0].id;
    properties::set(&mut src, &Object::Function(coil), "user.note", "row of the symbol").unwrap();
    properties::set(&mut src, &Object::Device("-K1".into()), "user.supplier", "X").unwrap();
    let text = |prj: &Project, object: u64, key: &str| properties::row_texts(prj, object).into_iter().find(|(k, _)| k == key).map(|(_, v)| v);
    let mut to = Project::new_default();
    let r = copy_pages(&src, &pages[..1], &mut to, 1).unwrap();
    let mut keys = r.properties.clone();
    keys.sort();
    assert_eq!(keys, ["user.note", "user.supplier"]);
    assert!(!to.property_db.properties.iter().any(|d| d.key == "user.unused"));
    let new = to.pages.iter().find(|p| p.id == r.pages[0]).unwrap().symbols[0].id;
    assert_eq!(text(&to, new, "user.note").as_deref(), Some("row of the symbol"));
    assert_eq!(text(&to, to.device_id("-K1").unwrap(), "user.supplier").as_deref(), Some("X"));
    // Objects too.
    let mut to = Project::new_default();
    let onto = to.pages[0].id;
    let r = copy_objects(&src, pages[0], &[coil].into(), &mut to, onto, None).unwrap();
    assert!(r.properties.contains(&"user.note".to_string()));
    let new = *r.objects.iter().next().unwrap();
    assert_eq!(text(&to, new, "user.note").as_deref(), Some("row of the symbol"));
}

#[test]
fn duplicated_pages_get_free_names_and_new_tags_that_refer_to_each_other() {
    let (mut prj, _) = across_pages();
    let part = prj.parts.first().map(|p| p.number.clone()).unwrap_or_else(|| "P-1".into());
    prj.devices.entry("-K1".into()).or_default().parts.push(PartRef { number: part.clone(), ..Default::default() });
    let names: Vec<String> = prj.pages.iter().map(|p| p.name.clone()).collect();
    let r = duplicate_pages(&mut prj, &[0, 1], None).unwrap();
    assert_eq!(prj.pages.len(), 4);
    assert_eq!(r.pages, vec![prj.pages[2].id, prj.pages[3].id]);
    // Free page names, the originals unchanged.
    assert_eq!(prj.pages[..2].iter().map(|p| p.name.clone()).collect::<Vec<_>>(), names);
    let all: BTreeSet<String> = prj.pages.iter().map(|p| p.name.clone()).collect();
    assert_eq!(all.len(), 4, "{all:?}");
    // The coil and its contact on the copies share a new tag, the cable too.
    let (coil, contact) = (&prj.pages[2].symbols[0].tag, &prj.pages[3].symbols[0].tag);
    assert_eq!(coil, contact);
    assert_ne!(coil, "-K1");
    assert!(coil.starts_with("-K"), "{coil}");
    assert_eq!(prj.pages[0].symbols[0].tag, "-K1");
    let cables: BTreeSet<&String> = prj.pages[2..].iter().flat_map(|p| p.wires.iter().map(|w| &w.cable)).collect();
    assert_eq!(cables.len(), 1);
    assert!(!cables.contains(&"-W1".to_string()));
    assert!(prj.cables.iter().any(|c| cables.contains(&c.tag) && c.cores == "BN BK"));
    // Both tags are marked as given automatically (#1476).
    let given: Vec<&String> = prj.numbering.given.iter().map(|g| &g.value).collect();
    assert!(given.contains(&coil) && cables.iter().all(|c| given.contains(c)), "{given:?}");
    // The device of the copies keeps its part.
    assert_eq!(prj.devices[coil].parts.iter().map(|p| p.number.clone()).collect::<Vec<_>>(), vec![part]);
    let ids = prj.object_ids();
    assert_eq!(ids.len(), ids.iter().collect::<BTreeSet<_>>().len(), "no id twice");
}

#[test]
fn pages_of_old_projects_are_duplicated_by_their_place() {
    let mut prj = Project::new_default();
    for d in ["second", "third"] {
        prj.pages.push(Page::new(0, "1", d, PageKind::Schematic));
    }
    for pg in &mut prj.pages {
        pg.id = 0;
        pg.name = "1".into();
    }
    let r = duplicate_pages(&mut prj, &[2], Some(3)).unwrap();
    assert_eq!(r.pages.len(), 1);
    assert_eq!(prj.pages[3].description, "third");
    assert_ne!(prj.pages[3].id, 0);
    assert!(prj.pages[3].name != "1");
    assert!(duplicate_pages(&mut prj, &[9], Some(0)).is_err());
    assert!(duplicate_pages(&mut prj, &[], None).is_err());
}

#[test]
fn duplicated_pages_keep_the_links_of_their_reference_drawings() {
    let mut prj = Project::new_default();
    let id = prj.new_id();
    prj.pages[0].graphics_mut().ref_drawings_mut().push(RefDrawing { id, path: "plans/floor.dxf".into(), ..Default::default() });
    let r = duplicate_pages(&mut prj, &[0], None).unwrap();
    assert!(r.unlinked.is_empty());
    assert_eq!(prj.pages[1].graphics().ref_drawings()[0].path, "plans/floor.dxf");
}

/// Fixed wire numbers the project uses already are not duplicated: they would name two
/// potentials (as with pasted objects); into a project without them they stay.
#[test]
fn duplicated_pages_drop_the_fixed_wire_numbers_the_project_uses() {
    let (mut prj, _) = across_pages();
    let line = prj.pages[0].wires[0].id;
    crate::conndef::set_number(&mut prj, &[(0, line)], "W7", true);
    let id = prj.new_id();
    prj.pages[0].conn_defs.push(ConnDef { id, pos: p(65.0, 40.0), number: "W7".into(), ..Default::default() });
    prj.pages[0].bind_points();
    let source = prj.clone();
    duplicate_pages(&mut prj, &[0], None).unwrap();
    let numbers = |pg: &Page| pg.conn_defs.iter().map(|c| (c.number.clone(), c.hidden)).collect::<Vec<_>>();
    assert_eq!(numbers(&prj.pages[1]), [(String::new(), false)], "the point placed for the number stays behind");
    assert_eq!(numbers(&prj.pages[0]), [("W7".into(), true), ("W7".into(), false)]);
    let mut to = Project::new_default();
    let r = copy_pages(&source, &[source.pages[0].id], &mut to, 1).unwrap();
    let pg = to.pages.iter().find(|p| p.id == r.pages[0]).unwrap();
    assert_eq!(numbers(pg), [("W7".into(), true), ("W7".into(), false)]);
}

/// A definition point of a duplicated page is bound to the copy of its line.
#[test]
fn duplicated_definition_points_are_bound_to_the_copies_of_their_lines() {
    let (mut prj, _) = across_pages();
    let mut c = ConnDef { id: prj.new_id(), pos: p(60.0, 40.0), ..Default::default() };
    c.bind(&prj.pages[0].wires);
    let line = c.line;
    assert_ne!(line, 0);
    prj.pages[0].conn_defs.push(c);
    duplicate_pages(&mut prj, &[0], None).unwrap();
    let i = prj.pages[0].wires.iter().position(|w| w.id == line).unwrap();
    assert_ne!(prj.pages[1].wires[i].id, line);
    assert_eq!(prj.pages[1].conn_defs[0].line, prj.pages[1].wires[i].id);
}

#[test]
fn connection_classes_the_target_lacks_come_with_their_wires() {
    use crate::potentials::ConnectionClass;
    let (mut src, page) = source();
    let i = src.pages.iter().position(|pg| pg.id == page).unwrap();
    src.connection_classes.push(ConnectionClass { name: "Safety".into(), color: "RD".into(), ..Default::default() });
    src.connection_classes.push(ConnectionClass { name: "Shared".into(), color: "WH".into(), ..Default::default() });
    let (a, b) = (src.pages[i].wires[0].id, src.pages[i].wires[1].id);
    src.pages[i].wires[0].class = "Safety".into();
    src.pages[i].wires[1].class = "Shared".into();
    // The target has its own class of one name: it keeps it.
    let mut to = target();
    to.connection_classes.push(ConnectionClass { name: "Shared".into(), color: "BU".into(), ..Default::default() });
    let r = copy_pages(&src, &[page], &mut to, 1).unwrap();
    assert_eq!(r.connection_classes, ["Safety"]);
    assert_eq!(to.connection_class("Safety").unwrap().color, "RD");
    assert_eq!(to.connection_class("Shared").unwrap().color, "BU");
    assert_eq!(to.connection_classes.len(), 2);
    // Objects copied onto a page bring theirs too.
    let mut to = target();
    let target_page = to.new_id();
    to.pages.push(Page::new(target_page, "1", "", PageKind::Schematic));
    let r = copy_objects(&src, page, &[a, b].into(), &mut to, target_page, Some(p(200.0, 200.0))).unwrap();
    let mut names = r.connection_classes.clone();
    names.sort();
    assert_eq!(names, ["Safety", "Shared"]);
}

#[test]
fn a_page_type_the_target_lacks_comes_with_its_page() {
    use crate::model::page_types::PageType;
    let (mut src, page) = source();
    src.page_types.push(PageType { key: "draft".into(), name: "Draft".into(), base: "schematic".into(), ..Default::default() });
    src.pages.iter_mut().find(|pg| pg.id == page).unwrap().type_key = "draft".into();
    let mut to = target();
    let r = copy_pages(&src, &[page], &mut to, 1).unwrap();
    assert_eq!(r.page_types, ["draft"]);
    let copy = to.pages.iter().find(|pg| pg.id == r.pages[0]).unwrap();
    assert!(!to.analysed(copy), "a draft page stays out of the target's netlist");
    // The target has the type now: a further copy takes it.
    let r = copy_pages(&src, &[page], &mut to, 2).unwrap();
    assert!(r.page_types.is_empty());
    assert_eq!(to.page_types.len(), 1);
}

/// Regression: a connection planned between copied symbols is planned between the copies; one to a
/// symbol that stays behind stays too.
#[test]
fn a_planned_connection_is_copied_with_both_its_symbols() {
    use crate::model::connection::PinKey;
    let (mut src, pages) = across_pages();
    let [a, b] = [0, 1].map(|i| src.pages[i].symbols[0].id);
    let id = src.new_id();
    src.pages[0].conn_defs.push(ConnDef { id, from: Some(PinKey(a, 0)), to: Some(PinKey(b, 1)), ..Default::default() });
    let mut to = Project::new_default();
    let r = copy_pages(&src, &pages, &mut to, 1).unwrap();
    let [one, two] = [0, 1].map(|i| to.pages.iter().find(|p| p.id == r.pages[i]).unwrap());
    assert_eq!(one.conn_defs[0].planned(), Some((PinKey(one.symbols[0].id, 0), PinKey(two.symbols[0].id, 1))));
    let r = copy_pages(&src, &pages[..1], &mut to, 1).unwrap();
    let alone = to.pages.iter().find(|p| p.id == r.pages[0]).unwrap();
    assert!(alone.conn_defs.is_empty());
    assert!(crate::conndef::orphans(&to).is_empty());
}

/// The source with the part of a device of `page` made a variant of a base part only the
/// source has, which gives it its manufacturer (roadmap 2.22); the number of the variant.
fn with_variant(src: &mut Project, page: u64) -> String {
    let i = src.pages.iter().position(|pg| pg.id == page).unwrap();
    let number = src.pages[i].symbols.iter().filter_map(|s| src.devices.get(&s.tag)).flat_map(|d| d.parts.iter().map(|p| p.number.clone())).next().expect("the page has a device with a part");
    src.parts.push(Part { number: "T.BASE".into(), manufacturer: "Base maker".into(), ..Default::default() });
    let part = src.parts.iter_mut().find(|p| p.number == number).unwrap();
    part.variant_of = "T.BASE".into();
    part.manufacturer.clear();
    number
}

#[test]
fn a_copied_page_brings_the_bases_of_its_variant_parts() {
    let (mut src, page) = source();
    let number = with_variant(&mut src, page);
    let mut to = target();
    let r = copy_pages(&src, &[page], &mut to, 1).unwrap();
    assert!(r.parts.contains(&number) && r.parts.contains(&"T.BASE".to_string()), "{:?}", r.parts);
    assert_eq!(crate::parts::find_part(&to, None, &number).unwrap().manufacturer, "Base maker");
    assert!(to.parts.iter().find(|p| p.number == number).unwrap().manufacturer.is_empty(), "the variant stays as it is stored");
    // A target that has the variant but not its base gets the base.
    let mut to = target();
    to.parts.push(src.parts.iter().find(|p| p.number == number).unwrap().clone());
    let r = copy_pages(&src, &[page], &mut to, 1).unwrap();
    assert!(r.parts.contains(&"T.BASE".to_string()) && !r.parts.contains(&number), "{:?}", r.parts);
    assert_eq!(crate::parts::find_part(&to, None, &number).unwrap().manufacturer, "Base maker");
}

#[test]
fn copied_objects_bring_the_bases_of_their_variant_parts() {
    let (mut src, page) = source();
    let number = with_variant(&mut src, page);
    let mut to = Project::new_default();
    let target_page = to.pages.iter().find(|pg| pg.kind == PageKind::Schematic).unwrap().id;
    let i = src.pages.iter().position(|pg| pg.id == page).unwrap();
    let sel: BTreeSet<u64> = src.pages[i].symbols.iter().filter(|s| src.devices.get(&s.tag).is_some_and(|d| d.parts.iter().any(|p| p.number == number))).map(|s| s.id).collect();
    let r = copy_objects(&src, page, &sel, &mut to, target_page, Some(p(200.0, 200.0))).unwrap();
    assert!(r.parts.contains(&"T.BASE".to_string()), "{:?}", r.parts);
    assert_eq!(crate::parts::find_part(&to, None, &number).unwrap().manufacturer, "Base maker");
}

/// Regression: a duplicated cable gets new ids for its core rows and shields, and its cores carry the
/// connections between the copies, not those of the originals.
#[test]
fn copied_cables_get_new_row_ids_and_carry_the_connections_of_the_copies() {
    use crate::model::connection::ConnectionKey;
    use crate::model::line::{Shield, ShieldExtent};
    let (mut prj, _) = across_pages();
    let [a, b] = [0, 1].map(|i| prj.pages[i].symbols[0].id);
    let key = ConnectionKey::new((a, 0), (b, 1));
    let (row, spare, shield) = (prj.new_id(), prj.new_id(), prj.new_id());
    let w1 = prj.cables.iter_mut().find(|c| c.tag == "-W1").unwrap();
    w1.core_row_mut("BN", || row).unwrap().connection = Some(key);
    w1.core_row_mut("BK", || spare).unwrap().connection = Some(ConnectionKey::new((a, 1), (999_999, 0)));
    w1.shields.push(Shield { id: shield, extent: ShieldExtent::Group, cores: vec![row], ..Default::default() });
    let r = duplicate_pages(&mut prj, &[0, 1], None).unwrap();
    let ids = prj.object_ids();
    assert_eq!(ids.len(), ids.iter().collect::<BTreeSet<_>>().len(), "no id twice");
    let [one, two] = [0, 1].map(|i| prj.pages.iter().find(|p| p.id == r.pages[i]).unwrap());
    let copy = prj.cables.iter().find(|c| c.tag == one.wires[0].cable).unwrap();
    assert_ne!(copy.tag, "-W1");
    assert_eq!(copy.core_row("BN").and_then(|c| c.connection), Some(ConnectionKey::new((one.symbols[0].id, 0), (two.symbols[0].id, 1))));
    assert_eq!(copy.core_row("BK").and_then(|c| c.connection), None, "an end not copied frees the core");
    assert_eq!(copy.shields[0].cores, vec![copy.core_row("BN").unwrap().id]);
    assert!(prj.cable("-W1").unwrap().core_of(key).is_some(), "the original keeps its connection");
}

#[test]
fn the_rows_of_a_frozen_report_page_lead_nowhere_in_another_project() {
    use crate::model::report_blocks::{PageTable, ReportPart};
    let mut src = demo_project();
    let (first, id) = (src.pages[0].id, src.new_id());
    let mut page = Page::new(id, "R", "", PageKind::Report(ReportKind::DeviceList.into()));
    let table = PageTable { rows: vec![vec!["-K1".into()]], links: vec![Some([first, 0])], ..Default::default() };
    page.report = Some(ReportPart { block: "List".into(), held: true, frozen: Some(table), ..Default::default() });
    src.pages.push(page);
    let copy = |prj: &Project, id: u64| prj.pages.iter().find(|p| p.id == id).unwrap().report.clone().unwrap();
    // The other project has a page of the same id.
    let mut to = demo_project();
    assert!(to.pages.iter().any(|p| p.id == first));
    let r = copy_pages(&src, &[id], &mut to, 1).unwrap();
    let part = copy(&to, r.pages[0]);
    assert!(!part.held && part.block.is_empty() && part.frozen.is_some_and(|f| f.links.is_empty() && f.rows.len() == 1));
    // In the same project the rows lead where they did.
    let at = src.pages.len() - 1;
    let r = duplicate_pages(&mut src, &[at], None).unwrap();
    assert_eq!(copy(&src, r.pages[0]).frozen.unwrap().links, [Some([first, 0])]);
}

#[test]
fn a_report_page_takes_the_definition_and_scheme_its_standards_find() {
    use crate::model::forms::{ReportDef, ReportForm, ReportScheme};
    use crate::model::report_blocks::ReportPart;
    use crate::model::{PageKind, ReportId};
    let (mut src, _) = source();
    let kind = ReportId::new("own_list");
    let scheme = |title: &str| ReportScheme { name: "Short".into(), kind, form: ReportForm { title: title.into(), ..Default::default() } };
    let def = |title: &str| ReportDef { name: "own_list".into(), title: title.into(), ..Default::default() };
    let id = src.new_id();
    let mut page = Page::new(id, "R1", "Own", PageKind::Report(kind));
    page.report = Some(ReportPart { scheme: "Short".into(), ..Default::default() });
    src.pages.push(page);
    (src.forms.schemes, src.forms.report_defs) = (vec![scheme("general")], vec![def("general")]);
    let acme = src.standards.libraries.entry("acme".into()).or_default();
    (acme.report_scheme, acme.report_definition) = (vec![scheme("acme")], vec![def("acme")]);
    src.standards.order = vec!["acme".into()];
    let mut to = target();
    let r = copy_pages(&src, &[id], &mut to, 1).unwrap();
    assert_eq!((r.schemes, r.report_defs), (vec!["Short".to_string()], vec!["own_list".to_string()]));
    assert_eq!((&to.forms.schemes, &to.forms.report_defs), (&vec![scheme("acme")], &vec![def("acme")]));
    // A target whose own standard has them gets no copies its standard would shadow.
    let mut to = target();
    let client = to.standards.libraries.entry("client".into()).or_default();
    (client.report_scheme, client.report_definition) = (vec![scheme("client")], vec![def("client")]);
    to.standards.order = vec!["client".into()];
    let r = copy_pages(&src, &[id], &mut to, 1).unwrap();
    assert!(r.schemes.is_empty() && r.report_defs.is_empty() && to.forms.schemes.is_empty() && to.forms.report_defs.is_empty());
}

#[test]
fn a_title_block_is_copied_and_looked_for_through_the_standards() {
    let (mut src, page) = source();
    // The source draws the page with the block of its standard, not with General's.
    let line = crate::forms::FormItem::line(p(0.0, 0.0), p(9.0, 0.0), 0.5);
    let acme = Form { name: "Source block".into(), items: vec![line] };
    src.standards.libraries.entry("acme".into()).or_default().title_block.push(acme.clone());
    src.standards.order = vec!["acme".into()];
    let mut to = target();
    let r = copy_pages(&src, &[page], &mut to, 1).unwrap();
    assert_eq!(r.title_blocks, ["Source block"]);
    assert_eq!(to.forms.title_blocks, [acme]);
    // A target whose own standard has one of the name gets no copy its standard would shadow.
    let mut to = target();
    to.standards.libraries.entry("client".into()).or_default().title_block.push(Form { name: "Source block".into(), items: Vec::new() });
    to.standards.order = vec!["client".into()];
    let r = copy_pages(&src, &[page], &mut to, 1).unwrap();
    assert!(r.title_blocks.is_empty() && to.forms.title_blocks.is_empty());
}

#[test]
fn objects_dragged_into_another_project_are_moved_by_as_much_on_the_grid() {
    let (src, page) = source();
    let sel: BTreeSet<u64> = src.pages.iter().find(|x| x.id == page).unwrap().symbols.iter().map(|s| s.id).collect();
    let pos = |prj: &Project, ids: &BTreeSet<u64>| -> Vec<crate::geom::P> { prj.pages.iter().flat_map(|x| &x.symbols).filter(|s| ids.contains(&s.id)).map(|s| s.pos).collect() };
    let mut to = target();
    let onto = to.pages[0].id;
    let r = copy_objects_by(&src, page, &sel, &mut to, onto, p(20.0, -12.0)).unwrap();
    let (from, moved) = (pos(&src, &sel), pos(&to, &r.objects));
    assert!(!from.is_empty() && from.len() == moved.len());
    assert!(from.iter().zip(&moved).all(|(a, b)| (*a + p(20.0, -12.0)).same(*b)), "{from:?} {moved:?}");
    assert!(takes_objects(&to, &to.pages[0]).is_ok());
    to.pages[0].locked = true;
    assert_eq!(copy_objects_by(&src, page, &sel, &mut to, onto, p(0.0, 0.0)).unwrap_err(), takes_objects(&to, &to.pages[0]).unwrap_err());
}

/// A page copied into another project brings the definition of its plug with it; where the tag is
/// that of a plug without a placed pin there, the copy is a plug of its own.
#[test]
fn a_copied_page_brings_the_definition_of_its_plug() {
    use crate::plugs::{add_pins, define, definition, Definition};
    let mut src = Project::default();
    define(&mut src, "-X90", Definition::default()).unwrap();
    add_pins(&mut src, "-X90", &["1".into(), "2".into()], None).unwrap();
    let id = src.new_id();
    src.pages[0].symbols.push(SymbolInst { id, sym: "plug_pair".into(), tag: "-X90".into(), label: "1".into(), ..Default::default() });
    src.sync_device_ids();
    let page = src.pages[0].id;
    let mut free = Project::default();
    copy_pages(&src, &[page], &mut free, 1).unwrap();
    assert_eq!(definition(&free, "-X90"), definition(&src, "-X90"));
    let mut taken = Project::default();
    define(&mut taken, "-X90", Definition::default()).unwrap();
    copy_pages(&src, &[page], &mut taken, 1).unwrap();
    assert_eq!(definition(&taken, "-X90").unwrap().pins.len(), 0);
    let copy = taken.pages[1].symbols[0].tag.clone();
    assert_ne!(copy, "-X90");
    assert_eq!(definition(&taken, &copy), definition(&src, "-X90"));
}

#[test]
fn devices_nested_in_a_device_follow_its_new_tag_into_the_target() {
    let mut src = Project::new_default();
    for tag in ["-A1", "-A1-K1", "-A2-K1"] {
        let id = src.new_id();
        src.pages[0].symbols.push(SymbolInst { id, sym: "coil".into(), tag: tag.into(), pos: p(40.0, 40.0), ..Default::default() });
    }
    let page = src.pages[0].id;
    let mut to = Project::new_default();
    // The target has the outer device only, then the nested one alone too.
    let id = to.new_id();
    to.pages[0].symbols.push(SymbolInst { id, sym: "coil".into(), tag: "-A1".into(), ..Default::default() });
    let r = copy_pages(&src, &[page], &mut to, 1).unwrap();
    assert_eq!(tags_on(&to, &r.pages), ["-A3", "-A3-K1", "-A2-K1"], "a tag of the source is no new one");
    let r = copy_pages(&src, &[page], &mut to, 1).unwrap();
    assert_eq!(tags_on(&to, &r.pages), ["-A4", "-A4-K1", "-A2-K2"]);
}


/// #2756: a cover sheet takes objects once it has a layout of its own, and says before how it gets one.
#[test]
fn objects_are_copied_onto_a_cover_sheet_with_its_own_layout() {
    let (src, page) = source();
    let sel: BTreeSet<u64> = src.pages.iter().find(|x| x.id == page).unwrap().symbols.iter().map(|s| s.id).collect();
    let mut to = crate::sample::demo_project();
    let cover = to.pages[0].id;
    let why = copy_objects(&src, page, &sel, &mut to, cover, None).unwrap_err();
    assert!(why.contains("edit_cover_layout"), "{why}");
    crate::cover::edit_layout(&mut to, 0).unwrap();
    let copied = copy_objects(&src, page, &sel, &mut to, cover, None).unwrap();
    assert!(!copied.objects.is_empty() && to.pages[0].symbols.len() == sel.len());
}

/// A cable shield symbol of the shield `shield` of the cable `tag`.
fn shield_point(id: u64, tag: &str, shield: u64) -> SymbolInst {
    let mut s = SymbolInst { id, sym: crate::symbols::CABLE_SHIELD.into(), pins: vec!["SH".into()], ..Default::default() };
    s.set_shield(tag, shield);
    s
}

#[test]
fn a_copied_shield_point_has_the_shield_of_the_copied_cable() {
    use crate::model::line::Shield;
    let (mut prj, _) = across_pages();
    let (shield, point) = (prj.new_id(), prj.new_id());
    prj.cables.iter_mut().find(|c| c.tag == "-W1").unwrap().shields.push(Shield { id: shield, ..Default::default() });
    prj.pages[0].symbols.push(shield_point(point, "-W1", shield));
    prj.bind_devices();
    let of = |prj: &Project, page: u64| prj.pages.iter().find(|p| p.id == page).unwrap().symbols.iter().find(|s| s.is_shield_point()).cloned().unwrap();
    let r = duplicate_pages(&mut prj, &[0], None).unwrap();
    let copy = of(&prj, r.pages[0]);
    assert_ne!((copy.tag.as_str(), copy.shield), ("-W1", shield));
    assert_eq!(prj.cable(&copy.tag).unwrap().shields[0].id, copy.shield);
    // Into another project, in which a cable of its own has the id of the shield.
    let mut to = Project::default();
    to.cables.push(Cable { id: shield + 1, tag: "-W1".into(), shields: vec![Shield { id: shield, ..Default::default() }], ..Default::default() });
    to.fix_next_id();
    let r = copy_pages(&prj, &[prj.pages[0].id], &mut to, 1).unwrap();
    let copy = of(&to, r.pages[0]);
    assert_ne!(copy.shield, shield);
    assert!(to.cable(&copy.tag).unwrap().shields.iter().any(|s| s.id == copy.shield), "{}", copy.tag);
}

/// A wiring order copied with its page names the copies, without the connection points on a page that is not copied.
#[test]
fn a_copied_wiring_order_leaves_out_what_is_not_copied() {
    use crate::model::connection::PinKey;
    let (mut src, pages) = across_pages();
    let [a, far] = [0, 1].map(|i| src.pages[i].symbols[0].id);
    let id = src.new_id();
    src.pages[0].conn_defs.push(ConnDef { id, order: vec![PinKey(far, 0), PinKey(a, 1)], ..Default::default() });
    let mut to = Project::new_default();
    let r = copy_pages(&src, &pages[..1], &mut to, 1).unwrap();
    let alone = to.pages.iter().find(|p| p.id == r.pages[0]).unwrap();
    assert_eq!(alone.conn_defs[0].order, [PinKey(alone.symbols[0].id, 1)]);
}
