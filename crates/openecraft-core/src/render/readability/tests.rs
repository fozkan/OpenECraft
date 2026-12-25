use super::*;

fn text(id: u64, pos: P, s: &str) -> TextItem {
    TextItem { id, pos, text: s.into(), size: 3.0, valign: VAnchor::Middle, ..Default::default() }
}

fn wire(id: u64, a: P, b: P) -> Wire {
    Wire { id, a, b, ..Default::default() }
}

fn coil(id: u64, tag: &str, pos: P) -> SymbolInst {
    SymbolInst { id, sym: "coil".into(), tag: tag.into(), pos, ..Default::default() }
}

fn found(prj: &Project) -> Vec<Finding> {
    let an = crate::analysis::Analysis::build(prj);
    findings(&drawn(prj, &an.index, &an.netlist, &an.open, 0), 0.0)
}

fn clashes(prj: &Project) -> Vec<(Clash, u64, u64)> {
    found(prj).iter().map(|f| (f.clash, f.item.0, f.other.0)).collect()
}

#[test]
fn texts_of_two_items_that_overlap_are_found_once_and_apart_they_are_not() {
    let mut prj = Project::default();
    prj.pages[0].texts = vec![text(1, p(50., 50.), "Feed 24 V"), text(2, p(55., 51.), "Feed 24 V DC")];
    let f = found(&prj);
    assert_eq!(f.len(), 1, "one finding for the pair, not one per text: {f:?}");
    assert_eq!((f[0].clash, f[0].item.0, f[0].other.0), (Clash::Text, 2, 1), "the text drawn later is the one found");
    assert!(f[0].other_text.is_some());
    // Below each other with a line of space they are read.
    prj.pages[0].texts[1].pos = p(55., 55.);
    assert!(clashes(&prj).is_empty());
    // Touching letters are still read: the box ends at the capitals, without descenders.
    prj.pages[0].texts[1].pos = p(50., 53.0);
    assert!(clashes(&prj).is_empty(), "{:?}", found(&prj));
}

#[test]
fn a_text_on_a_wire_is_found_and_one_beside_it_is_not() {
    let mut prj = Project::default();
    prj.pages[0].wires = vec![wire(1, p(20., 60.), p(120., 60.))];
    prj.pages[0].texts = vec![text(2, p(50., 60.), "Spare")];
    assert_eq!(clashes(&prj), [(Clash::Line, 2, 1)]);
    prj.pages[0].texts[0].pos = p(50., 56.);
    assert!(clashes(&prj).is_empty());
    // A vertical text crossing the wire.
    prj.pages[0].texts[0] = TextItem { angle: 90., ..text(2, p(50., 64.), "Spare") };
    assert_eq!(clashes(&prj), [(Clash::Line, 2, 1)]);
    // Turned along the wire, above it.
    prj.pages[0].texts[0] = TextItem { angle: 90., ..text(2, p(60., 30.), "Spare") };
    assert!(clashes(&prj).is_empty());
}

#[test]
fn a_text_on_the_graphics_of_a_symbol_is_found_with_the_symbol() {
    let mut prj = Project::default();
    prj.pages[0].symbols = vec![coil(1, "-K1", p(100., 100.))];
    let def = prj.symbol("coil").unwrap();
    let mid = prj.pages[0].symbols[0].bounds(&def).center();
    prj.pages[0].texts = vec![TextItem { align: Anchor::Center, ..text(2, mid, "ACROSS THE COIL") }];
    assert!(clashes(&prj).contains(&(Clash::Symbol, 2, 1)), "{:?}", clashes(&prj));
    // Beside the coil.
    prj.pages[0].texts[0].pos = mid + p(0., 30.);
    assert!(clashes(&prj).is_empty());
}

fn faults_of(prj: &Project, min_height: f32) -> Vec<(FaultKind, u64)> {
    faults_with(prj, min_height, 0.0)
}

fn faults_with(prj: &Project, min_height: f32, floor: f32) -> Vec<(FaultKind, u64)> {
    let an = crate::analysis::Analysis::build(prj);
    faults(&drawn(prj, &an.index, &an.netlist, &an.open, 0), &sheet(prj, 0), min_height, floor).iter().map(|f| (f.kind, f.item.0)).collect()
}

/// A page with the built-in A3 frame: border 10 to 410 and 10 to 287, strips 5 wide, title
/// block from y 255.
fn page_with(kind: PageKind, at: P) -> Project {
    let mut prj = Project::default();
    prj.pages[0].kind = kind;
    prj.pages[0].texts = vec![text(1, at, "Spare")];
    prj
}

#[test]
fn texts_closer_than_the_clearance_are_found_and_those_farther_apart_are_not() {
    let mut prj = Project::default();
    // The capitals of the size 3 are 3 high: 0.8 between the two texts.
    prj.pages[0].texts = vec![text(1, p(50., 50.), "Feed 24 V"), text(2, p(50., 53.8), "Feed 24 V DC")];
    let near = |prj: &Project, clearance: f32| {
        let an = crate::analysis::Analysis::build(prj);
        let f = findings(&drawn(prj, &an.index, &an.netlist, &an.open, 0), clearance);
        f.iter().map(|f| (f.clash, f.item.0, f.other.0)).collect::<Vec<_>>()
    };
    assert!(near(&prj, 0.0).is_empty());
    assert!(near(&prj, 0.7).is_empty());
    assert_eq!(near(&prj, 1.0), [(Clash::Near, 2, 1)]);
    // Two that overlap are found as that alone.
    prj.pages[0].texts[1].pos = p(55., 51.);
    assert_eq!(near(&prj, 1.0), [(Clash::Text, 2, 1)]);
}

#[test]
fn a_text_in_the_title_block_is_found_and_one_above_it_is_not() {
    assert!(faults_of(&page_with(PageKind::Schematic, p(200., 250.)), 0.0).is_empty());
    assert_eq!(faults_of(&page_with(PageKind::Schematic, p(200., 270.)), 0.0), [(FaultKind::TitleBlock, 1)]);
    // Halfway over its upper edge.
    assert_eq!(faults_of(&page_with(PageKind::Schematic, p(200., 255.)), 0.0), [(FaultKind::TitleBlock, 1)]);
    // A page without a title block is free down to the border.
    let mut prj = page_with(PageKind::Schematic, p(200., 270.));
    prj.pages[0].title_block = crate::forms::NONE.into();
    assert!(faults_of(&prj, 0.0).is_empty());
    prj.pages[0].texts[0].pos = p(200., 290.);
    assert_eq!(faults_of(&prj, 0.0), [(FaultKind::Outside, 1)]);
}

#[test]
fn a_text_outside_the_drawing_area_is_found_and_one_at_its_edge_is_not() {
    assert!(faults_of(&page_with(PageKind::Schematic, p(15., 100.)), 0.0).is_empty());
    // In the row strip, over the right border, beside the sheet.
    for at in [p(12., 100.), p(405., 100.), p(-40., 100.)] {
        assert_eq!(faults_of(&page_with(PageKind::Schematic, at), 0.0), [(FaultKind::Outside, 1)], "{at:?}");
    }
    // A graphics page has no strips.
    assert!(faults_of(&page_with(PageKind::Graphic, p(12., 100.)), 0.0).is_empty());
    assert_eq!(faults_of(&page_with(PageKind::Graphic, p(5., 100.)), 0.0), [(FaultKind::Outside, 1)]);
}

#[test]
fn a_hidden_frame_leaves_the_sheet_and_a_drawn_one_its_margins() {
    let mut prj = page_with(PageKind::Schematic, p(5., 290.));
    prj.forms.frames = vec![crate::frame::PlotFrame { name: "Own".into(), visible: false, ..Default::default() }];
    prj.pages[0].frame = "Own".into();
    assert!(faults_of(&prj, 0.0).is_empty());
    prj.pages[0].texts[0].pos = p(415., 290.);
    assert_eq!(faults_of(&prj, 0.0), [(FaultKind::Outside, 1)]);
    // Where a frame with a drawing of its own has its title block is not known.
    prj.forms.frames[0].visible = true;
    prj.forms.frames[0].artwork = vec![Prim::Circle { c: p(30., 30.), r: 5., fill: false, color: None, width: 0.0, dashed: false, paint: Default::default() }];
    prj.pages[0].texts[0].pos = p(200., 270.);
    assert!(faults_of(&prj, 0.0).is_empty());
    prj.pages[0].texts[0].pos = p(5., 270.);
    assert_eq!(faults_of(&prj, 0.0), [(FaultKind::Outside, 1)]);
}

#[test]
fn texts_below_the_minimum_are_found_once_per_item_with_the_smallest() {
    let mut prj = page_with(PageKind::Schematic, p(50., 50.));
    prj.pages[0].texts[0].size = 2.0;
    assert!(faults_of(&prj, 2.0).is_empty(), "as high as the minimum");
    assert!(faults_of(&prj, 0.0).is_empty(), "no minimum");
    assert_eq!(faults_of(&prj, 2.5), [(FaultKind::Small, 1)]);
    let one = |size: f32| DrawnText { owner: 1, symbol: true, graphic: false, text: "1".into(), at: p(100., 100.), angle: 0., size, local: R::from_points(p(0., -1.), p(1., 0.)) };
    let d = Drawn { texts: vec![one(1.4), one(1.0), one(1.2)], lines: Vec::new() };
    let area = Sheet { area: R::from_points(p(0., 0.), p(200., 200.)), title_block: None };
    assert_eq!(faults(&d, &area, 1.5, 0.0), [Fault { kind: FaultKind::Small, item: (1, true), text: 1 }]);
}

#[test]
fn a_text_below_the_floor_is_an_error_and_never_also_a_warning() {
    let mut prj = page_with(PageKind::Schematic, p(50., 50.));
    prj.pages[0].texts[0].size = 0.9;
    assert_eq!(faults_with(&prj, 1.8, 1.0), [(FaultKind::BelowFloor, 1)]);
    assert_eq!(faults_with(&prj, 1.8, 0.0), [(FaultKind::Small, 1)], "no floor");
    assert!(faults_with(&prj, 0.0, 0.0).is_empty());
    prj.pages[0].texts[0].size = 1.5;
    assert_eq!(faults_with(&prj, 1.8, 1.0), [(FaultKind::Small, 1)]);
    // A floor above the minimum wins.
    assert_eq!(faults_with(&prj, 1.2, 2.0), [(FaultKind::BelowFloor, 1)]);
    // Of the texts of one item the one under the floor is found, not a smaller warning.
    let one = |size: f32, graphic: bool| DrawnText { owner: 1, symbol: true, graphic, text: "1".into(), at: p(100., 100.), angle: 0., size, local: R::from_points(p(0., -1.), p(1., 0.)) };
    let area = Sheet { area: R::from_points(p(0., 0.), p(200., 200.)), title_block: None };
    let d = Drawn { texts: vec![one(1.5, false), one(0.8, true), one(0.6, false)], lines: Vec::new() };
    assert_eq!(faults(&d, &area, 1.8, 1.0), [Fault { kind: FaultKind::BelowFloor, item: (1, true), text: 2 }]);
}

#[test]
fn the_texts_of_the_graphics_of_a_symbol_are_held_to_the_floor_alone() {
    let mut prj = Project::default();
    prj.pages[0].symbols = vec![SymbolInst { id: 1, sym: "sl_mps".into(), tag: "-Q1".into(), pos: p(100., 100.), ..Default::default() }];
    let an = crate::analysis::Analysis::build(&prj);
    let d = drawn(&prj, &an.index, &an.netlist, &an.open, 0);
    let flag = |s: &str| d.texts.iter().find(|t| t.text == s).map(|t| t.graphic);
    assert_eq!((flag("I> θ>"), flag("-Q1")), (Some(true), Some(false)), "{:?}", d.texts);
    // Its qualifier is 1.4 high: under the minimum, over the floor.
    assert!(faults_with(&prj, 1.8, 1.0).is_empty(), "{:?}", faults_with(&prj, 1.8, 1.0));
    assert_eq!(faults_with(&prj, 1.8, 1.5), [(FaultKind::BelowFloor, 1)]);
}

#[test]
fn the_texts_of_one_item_never_count_against_it() {
    // A symbol's texts belong to it, its lines too.
    let mut prj = Project::default();
    prj.pages[0].symbols = vec![coil(1, "-K1", p(100., 100.))];
    let an = crate::analysis::Analysis::build(&prj);
    let d = drawn(&prj, &an.index, &an.netlist, &an.open, 0);
    assert!(d.texts.iter().any(|t| (t.owner, t.symbol, t.text.as_str()) == (1, true, "-K1")), "{:?}", d.texts);
    assert!(!d.lines.is_empty() && d.lines.iter().all(|l| (l.owner, l.symbol) == (1, true)));
    // A text on a line and on a text of its own item, then of another one.
    let label = d.texts.iter().find(|t| t.text == "-K1").unwrap().clone();
    let c = label.corners();
    let mut d = Drawn { texts: vec![label.clone(), DrawnText { at: label.at + p(0.5, 0.), ..label.clone() }], lines: vec![DrawnLine { owner: 1, symbol: true, a: c[0], b: c[2] }] };
    assert!(findings(&d, 0.0).is_empty());
    d.texts[1].owner = 7;
    d.lines[0].owner = 8;
    let f: Vec<(Clash, u64, u64)> = findings(&d, 0.0).iter().map(|f| (f.clash, f.item.0, f.other.0)).collect();
    assert_eq!(f, [(Clash::Text, 7, 1), (Clash::Symbol, 1, 8), (Clash::Symbol, 7, 8)]);
    // An item that is no symbol is another item than a symbol of the same id (ids of old files).
    d.texts[1].owner = 1;
    d.texts[1].symbol = false;
    d.lines.clear();
    let f: Vec<((u64, bool), (u64, bool))> = findings(&d, 0.0).iter().map(|f| (f.item, f.other)).collect();
    assert_eq!(f, [((1, false), (1, true))]);
    // A free text in a frame of its own, on lines that nearly touch.
    let mut prj = Project::default();
    prj.pages[0].texts = vec![TextItem { frame: true, ..text(1, p(50., 50.), "First line\nSecond line\nThird line") }];
    assert!(clashes(&prj).is_empty());
}

#[test]
fn the_box_of_a_text_is_as_wide_as_the_pdf_export_draws_it() {
    let mut prj = Project::default();
    prj.pages[0].texts = vec![text(1, p(50., 50.), "WWWW"), text(2, p(50., 60.), "iiii")];
    let an = crate::analysis::Analysis::build(&prj);
    let d = drawn(&prj, &an.index, &an.netlist, &an.open, 0);
    let width = |i: usize| d.texts[i].local.width();
    assert!((width(0) - text::drawn_width("WWWW", 3.0, false)).abs() < 1e-4);
    assert!(width(0) > 3.0 * width(1), "{} {}", width(0), width(1));
    // Anchored in the middle: from the baseline up to the capitals.
    assert!((d.texts[0].local.height() - 3.0 * CAP_HEIGHT).abs() < 1e-4);
}

#[test]
fn the_drawing_of_a_page_is_not_read() {
    // Shapes are graphics, which no check reads (plan 3.25): a page on disk loads no drawing for
    // the check, and a text on a drawn line is not found.
    let mut prj = Project::default();
    prj.pages[0].texts = vec![text(2, p(50., 60.), "Spare")];
    prj.pages[0].graphics_mut().shapes_mut().push(Shape { id: 1, kind: ShapeKind::Line, a: p(20., 60.), b: p(120., 60.), ..Default::default() });
    let an = crate::analysis::Analysis::build(&prj);
    let d = drawn(&prj, &an.index, &an.netlist, &an.open, 0);
    assert!(d.lines.iter().all(|l| l.owner != 1), "{:?}", d.lines);
    assert!(clashes(&prj).is_empty());
}

#[test]
fn the_texts_of_the_built_in_symbols_are_not_below_the_default_floor() {
    // Sizes are heights of the capitals (ISO 3098); the qualifiers are part of the graphics of
    // their symbols (IEC 60617), held to the floor, not to the minimum.
    let small: Vec<(&str, &str, f32)> = crate::symbols::library()
        .iter()
        .flat_map(|d| d.prims.iter().filter_map(move |p| match p {
            Prim::Text { text, size, .. } if *size < crate::settings::MIN_TEXT_HEIGHT_FLOOR_DEFAULT => Some((d.key, text.as_str(), *size)),
            _ => None,
        }))
        .collect();
    assert!(small.is_empty(), "{small:?}");
}

#[test]
fn a_mono_text_is_as_wide_as_courier_prints_it() {
    let plain = TextStyle::plain(2.0, Anchor::Left, VAnchor::Middle);
    let mono = TextStyle { font: crate::model::PropFont::Mono, ..plain };
    // Courier: 0.6 em a letter, the em 2 / 0.562 mm.
    assert!((line_width("ABCDE", &mono) - 5.0 * 0.6 * 2.0 / 0.562).abs() < 1e-4);
    assert!(line_width("ABCDE", &mono) > line_width("ABCDE", &plain));
}
