use super::*;
use crate::analysis::Analysis;
use crate::model::wiring::WireLabel;

/// A coil `-K1` (id 7) with a placed description that has no value, and a wire (id 9) with a
/// colour label and a core label without a core.
fn sample() -> Project {
    let mut prj = Project::default();
    let mut coil = SymbolInst { id: 7, sym: "coil".into(), pos: p(100.0, 100.0), tag: "-K1".into(), pins: vec!["A1".into(), "A2".into()], ..Default::default() };
    crate::props::add(&prj.symbol_table(), &mut coil, "device.description");
    prj.pages[0].symbols.push(coil);
    let labels = vec![WireLabel { kind: WireLabelKind::Color, ..Default::default() }, WireLabel { kind: WireLabelKind::Core, along: 0.25, ..Default::default() }];
    prj.pages[0].wires.push(Wire { id: 9, a: p(40.0, 60.0), b: p(90.0, 60.0), color: "BU".into(), labels, ..Default::default() });
    prj.fix_next_id();
    prj
}

fn all(prj: &Project, owners: &[u64]) -> Vec<TextField> {
    let an = Analysis::build(prj);
    fields(prj, &an.index, (&an.netlist, &an.open), 0, &owners.iter().copied().collect(), &[])
}

#[test]
fn the_fields_of_a_symbol_and_a_wire_include_the_empty_ones_with_their_names() {
    let prj = sample();
    let f = all(&prj, &[7, 9]);
    let keys: Vec<(u64, FieldKey)> = f.iter().map(|f| (f.owner, f.key)).collect();
    for want in [(7, FieldKey::Tag), (7, FieldKey::Prop(0)), (7, FieldKey::Pin(0)), (7, FieldKey::Pin(1)), (9, FieldKey::Label(0)), (9, FieldKey::Label(1))] {
        assert!(keys.contains(&want), "{want:?} in {keys:?}");
    }
    let desc = f.iter().find(|f| f.key == FieldKey::Prop(0)).unwrap();
    assert!(desc.empty && !desc.name.is_empty() && desc.bounds.width() > 0.0, "{desc:?}");
    let core = f.iter().find(|f| f.key == FieldKey::Label(1)).unwrap();
    assert!(core.empty);
    assert_eq!(f.iter().find(|f| f.key == FieldKey::Label(0)).unwrap().text, "BU");
    assert!(all(&prj, &[7]).iter().all(|f| f.owner == 7), "only the fields of the objects asked for");
}

#[test]
fn fields_come_in_reading_order() {
    let f = all(&sample(), &[7, 9]);
    for w in f.windows(2) {
        let row = |f: &TextField| (f.bounds.min.y / 2.0).floor();
        assert!(row(&w[0]) < row(&w[1]) || (row(&w[0]) == row(&w[1]) && w[0].bounds.min.x <= w[1].bounds.min.x), "{:?} before {:?}", w[0].key, w[1].key);
    }
}

#[test]
fn a_wire_label_and_a_tag_are_moved_from_their_origin() {
    let mut prj = sample();
    let idx = Index::build(&prj);
    let o = origin(&prj, &idx, 0, 9, FieldKey::Label(0), &[]);
    place(&mut prj, &idx, 0, 9, FieldKey::Label(0), o, p(4.0, -2.0));
    assert_eq!(prj.pages[0].wires[0].labels[0].offset, WireLabel::default().offset + p(4.0, -2.0));
    let o = origin(&prj, &idx, 0, 7, FieldKey::Tag, &[]);
    place(&mut prj, &idx, 0, 7, FieldKey::Tag, o, p(-10.0, 0.0));
    assert_eq!(prj.pages[0].symbols[0].tag_offset, Some(o.offset + p(-10.0, 0.0)));
    assert!(reset(&mut prj, 0, 7, FieldKey::Tag));
    assert_eq!(prj.pages[0].symbols[0].tag_offset, None);
    assert!(reset(&mut prj, 0, 9, FieldKey::Label(0)));
    assert_eq!(prj.pages[0].wires[0].labels[0].offset, WireLabel::default().offset);
    assert!(!reset(&mut prj, 0, 9, FieldKey::Label(0)), "nothing left to reset");
}

#[test]
fn a_field_is_turned_sized_and_given_a_width_where_its_form_keeps_it() {
    let mut prj = sample();
    let f = Format { angle: Some(450.0), size: Some(3.0), bold: Some(true), width: Some(8.0), ..Format::default() };
    assert!(set_format(&mut prj, 0, 9, FieldKey::Label(0), &f));
    let l = &prj.pages[0].wires[0].labels[0];
    assert_eq!((l.angle, l.size, l.text.bold, l.width), (90.0, 3.0, true, 8.0));
    assert!(set_format(&mut prj, 0, 7, FieldKey::Prop(0), &f));
    let pp = &prj.pages[0].symbols[0].props[0];
    assert_eq!((pp.format.angle, pp.size, pp.text.bold, pp.fit.width), (90.0, 3.0, true, 8.0));
    // The designations of a symbol share one arrangement entry: turned together.
    assert!(set_format(&mut prj, 0, 7, FieldKey::Pin(1), &Format { angle: Some(90.0), ..Format::default() }));
    assert_eq!(prj.pages[0].symbols[0].pin_text.as_ref().map(|a| a.angle), Some(90.0));
    assert_eq!(format_of(&prj, 0, 7, FieldKey::Pin(0)).angle, Some(90.0));
    // The tag block too, with its alignment.
    let tag = Format { anchor: Some(Anchor::Center), ..f.clone() };
    assert!(set_format(&mut prj, 0, 7, FieldKey::Tag, &tag));
    let t = prj.pages[0].symbols[0].tag_text.clone().unwrap();
    assert_eq!((t.angle, t.size, t.text.bold, t.width, t.anchor), (90.0, 3.0, true, 8.0, Some(Anchor::Center)));
    assert_eq!(format_of(&prj, 0, 7, FieldKey::Tag).angle, Some(90.0));
    assert!(reset(&mut prj, 0, 7, FieldKey::Tag));
    assert!(prj.pages[0].symbols[0].tag_text.is_none());
}

#[test]
fn a_tag_block_set_by_hand_is_drawn_turned_sized_aligned_and_wrapped_an_untouched_one_is_not_written() {
    let mut prj = sample();
    assert!(!serde_json::to_string(&prj.pages[0].symbols[0]).unwrap().contains("tag_text"));
    let corners = |prj: &Project| all(prj, &[7]).into_iter().find(|f| f.key == FieldKey::Tag).unwrap().corners;
    let before = corners(&prj);
    set_format(&mut prj, 0, 7, FieldKey::Tag, &Format { size: Some(5.0), ..Format::default() });
    let big = corners(&prj);
    assert!(big[0].dist(big[3]) > before[0].dist(before[3]) * 1.5, "{before:?} {big:?}");
    set_format(&mut prj, 0, 7, FieldKey::Tag, &Format { angle: Some(90.0), ..Format::default() });
    let turned = corners(&prj);
    assert!((turned[1].x - turned[0].x).abs() < 1e-3, "the top edge stands upright: {turned:?}");
    assert!(serde_json::to_string(&prj.pages[0].symbols[0]).unwrap().contains("tag_text"));
}

#[test]
fn discard_takes_fields_back_to_how_they_were_when_text_mode_began_reset_to_the_automatic_place() {
    let mut prj = sample();
    let snap = Snapshot::take(&prj, 0, &BTreeSet::from([7]));
    assert!(!snap.changed(&prj, 0, 7, FieldKey::Tag));
    // Moved, turned and formatted.
    let idx = Index::build(&prj);
    place(&mut prj, &idx, 0, 7, FieldKey::Tag, Origin::default(), p(5.0, 5.0));
    set_format(&mut prj, 0, 7, FieldKey::Tag, &Format { angle: Some(30.0), bold: Some(true), ..Format::default() });
    set_format(&mut prj, 0, 7, FieldKey::Prop(0), &Format { size: Some(4.0), ..Format::default() });
    assert!(snap.changed(&prj, 0, 7, FieldKey::Tag) && snap.changed(&prj, 0, 7, FieldKey::Prop(0)));
    assert!(snap.discard(&mut prj, 0, 7, FieldKey::Tag));
    assert!(prj.pages[0].symbols[0].tag_offset.is_none() && prj.pages[0].symbols[0].tag_text.is_none());
    assert!(snap.changed(&prj, 0, 7, FieldKey::Prop(0)), "only the field asked for");
    assert!(snap.discard(&mut prj, 0, 7, FieldKey::Prop(0)));
    assert!(!snap.discard(&mut prj, 0, 7, FieldKey::Prop(0)), "nothing left to discard");

    // An object added later is kept as it was then: Discard goes back there, Reset further.
    let mut snap = snap;
    let label = |prj: &Project| prj.pages[0].wires[0].labels[0].clone();
    let idx = Index::build(&prj);
    place(&mut prj, &idx, 0, 9, FieldKey::Label(0), Origin { offset: p(0.0, -3.0), side: None }, p(10.0, 0.0));
    let added = label(&prj);
    snap.add(&prj, 0, &BTreeSet::from([7, 9]));
    set_format(&mut prj, 0, 9, FieldKey::Label(0), &Format { angle: Some(90.0), ..Format::default() });
    assert!(snap.discard(&mut prj, 0, 9, FieldKey::Label(0)));
    assert_eq!(label(&prj), added);
    assert!(reset(&mut prj, 0, 9, FieldKey::Label(0)));
    assert_ne!(label(&prj), added);
}

#[test]
fn text_typed_into_an_empty_field_goes_to_its_value() {
    let mut prj = sample();
    assert!(takes_text(&prj, 0, 9, FieldKey::Label(1)));
    set_text(&mut prj, 0, 9, FieldKey::Label(1), "BN").unwrap();
    assert_eq!(prj.pages[0].wires[0].core, "BN");
    assert!(takes_text(&prj, 0, 7, FieldKey::Prop(0)));
    set_text(&mut prj, 0, 7, FieldKey::Prop(0), "Pump on").unwrap();
    assert_eq!(value_of(&prj, 0, 7, FieldKey::Prop(0)), "Pump on");
    let f = all(&prj, &[7]);
    assert!(f.iter().any(|f| f.key == FieldKey::Prop(0) && !f.empty && f.text == "Pump on"), "{f:?}");
    assert!(!takes_text(&prj, 0, 7, FieldKey::Tag));
    assert!(set_text(&mut prj, 0, 7, FieldKey::Tag, "x").is_err());
}

#[test]
fn a_wire_label_dropped_near_another_wire_of_its_connection_moves_to_it_and_stays_where_it_was_dropped() {
    let mut prj = Project::default();
    let label = WireLabel { kind: WireLabelKind::Color, ..Default::default() };
    // One connection of three wires around two corners, and a wire of another connection that
    // starts at a junction.
    prj.pages[0].wires.push(Wire { id: 1, a: p(20.0, 20.0), b: p(60.0, 20.0), color: "BU".into(), labels: vec![label], ..Default::default() });
    prj.pages[0].wires.push(Wire { id: 2, a: p(60.0, 20.0), b: p(60.0, 80.0), ..Default::default() });
    prj.pages[0].wires.push(Wire { id: 3, a: p(60.0, 80.0), b: p(100.0, 80.0), ..Default::default() });
    prj.pages[0].wires.push(Wire { id: 4, a: p(100.0, 80.0), b: p(100.0, 120.0), ..Default::default() });
    prj.pages[0].junctions.push(Junction::new(JunctionKind::Tee, p(100.0, 80.0)));
    prj.fix_next_id();
    assert_eq!(connection_wires(&prj, 0, 1), vec![1, 2, 3], "the junction ends the connection");
    // The label dragged next to the vertical wire.
    prj.pages[0].wires[0].labels[0].offset = p(42.0, 30.0);
    let at = prj.pages[0].wires[0].labels[0].position(&prj.pages[0].wires[0]);
    assert_eq!(label_segment(&prj, 0, 1, at), Some((2, p(60.0, 50.0))));
    assert_eq!(reattach_label(&mut prj, 0, 1, 0), Some((2, 0)));
    assert!(prj.pages[0].wires[0].labels.is_empty());
    let moved = &prj.pages[0].wires[1].labels[0];
    assert_eq!((moved.along, moved.kind), (0.5, WireLabelKind::Color));
    assert_eq!(moved.position(&prj.pages[0].wires[1]), at, "the text stays where it was dropped");
    // Near its own wire again: it stays on it, at its middle.
    assert_eq!(reattach_label(&mut prj, 0, 2, 0), Some((2, 0)));
    // A bent wire is left out.
    prj.pages[0].wires[2].bend = Some([p(0.0, 10.0), p(0.0, 10.0)]);
    assert_eq!(label_segment(&prj, 0, 2, p(80.0, 82.0)).map(|s| s.0), Some(2));
}

/// `q` lies in the quadrilateral `c` (either way round), `tol` mm outside counting as in.
fn in_frame(c: &[P; 4], q: P, tol: f32) -> bool {
    (0..4).all(|i| {
        let (a, b) = (c[i], c[(i + 1) % 4]);
        let len = a.dist(b).max(1e-6);
        let side = ((b.x - a.x) * (q.y - a.y) - (b.y - a.y) * (q.x - a.x)) / len;
        // Corners are clockwise on the page (y down) as they read: inside is to the right.
        side >= -tol
    }) || (0..4).all(|i| {
        let (a, b) = (c[i], c[(i + 1) % 4]);
        let len = a.dist(b).max(1e-6);
        ((b.x - a.x) * (q.y - a.y) - (b.y - a.y) * (q.x - a.x)) / len <= tol
    })
}

/// The drawn texts of `owners` (as the renderer measures them) that no frame of their owner
/// encloses.
fn unframed(prj: &Project, owners: &[u64]) -> Vec<String> {
    let an = Analysis::build(prj);
    let drawn = render::readability::drawn(prj, &an.index, &an.netlist, &an.open, 0);
    let frames = all(prj, owners);
    drawn
        .texts
        .iter()
        .filter(|t| owners.contains(&t.owner) && !t.graphic)
        .filter(|t| !frames.iter().filter(|f| f.owner == t.owner).any(|f| t.corners().iter().all(|q| in_frame(&f.corners, *q, 0.05))))
        .map(|t| format!("{:?} at {:?} turned {}: {:?}", t.text, t.at, t.angle, t.corners()))
        .collect()
}

#[test]
fn every_frame_encloses_its_drawn_text_upright_and_turned() {
    let mut prj = sample();
    set_text(&mut prj, 0, 7, FieldKey::Prop(0), "Main pump drive").unwrap();
    prj.pages[0].symbols[0].function_text = "Pump on".into();
    for angle in [0.0, 90.0] {
        let keys: Vec<(u64, FieldKey)> = all(&prj, &[7, 9]).iter().map(|f| (f.owner, f.key)).collect();
        for (owner, key) in keys {
            set_format(&mut prj, 0, owner, key, &Format { angle: Some(angle), ..Format::default() });
        }
        let missing = unframed(&prj, &[7, 9]);
        assert!(missing.is_empty(), "at {angle}°: {missing:#?}");
        // A box narrower than a word and italic letters: still enclosed.
        let narrow = Format { width: Some(4.0), italic: Some(true), ..Format::default() };
        set_format(&mut prj, 0, 7, FieldKey::Tag, &narrow);
        set_format(&mut prj, 0, 7, FieldKey::Prop(0), &narrow);
        let missing = unframed(&prj, &[7, 9]);
        assert!(missing.is_empty(), "narrow at {angle}°: {missing:#?}");
        for key in [FieldKey::Tag, FieldKey::Prop(0)] {
            set_format(&mut prj, 0, 7, key, &Format { width: Some(0.0), italic: Some(false), ..Format::default() });
        }
    }
}

#[test]
fn every_field_of_a_symbol_or_wire_has_a_name_for_the_command_line() {
    let prj = sample();
    let f = page_fields(&prj, 0, None);
    assert!(f.iter().any(|f| f.owner == 7) && f.iter().any(|f| f.owner == 9), "every object of the page");
    for f in &f {
        assert_eq!(FieldKey::parse(&f.key.id()), Some(f.key), "{:?}", f.key);
    }
    for k in [FieldKey::Intr(IntrText::Label), FieldKey::Intr(IntrText::Xref), FieldKey::ContactImage, FieldKey::Symbol(1), FieldKey::OnlyPin, FieldKey::Core(CoreText::Core), FieldKey::Core(CoreText::Cable)] {
        assert_eq!(FieldKey::parse(&k.id()), Some(k));
    }
    assert_eq!(FieldKey::parse(" prop: 2 "), Some(FieldKey::Prop(2)));
    for bad in ["", "prop", "tag:1", "pin:x", "label:-1", "item_label", "element"] {
        assert_eq!(FieldKey::parse(bad), None, "{bad}");
    }
}

#[test]
fn move_by_moves_a_field_from_where_it_is_now() {
    let mut prj = sample();
    let from = origin(&prj, &Index::build(&prj), 0, 7, FieldKey::Tag, &[]);
    move_by(&mut prj, 0, 7, FieldKey::Tag, p(8.0, -4.0));
    assert_eq!(prj.pages[0].symbols[0].tag_offset, Some(from.offset + p(8.0, -4.0)));
    // Then from its place set by hand.
    let before = page_fields(&prj, 0, None).into_iter().find(|f| f.owner == 7 && f.key == FieldKey::Tag).unwrap();
    move_by(&mut prj, 0, 7, FieldKey::Tag, p(4.0, 0.0));
    let after = page_fields(&prj, 0, None).into_iter().find(|f| f.owner == 7 && f.key == FieldKey::Tag).unwrap();
    let d = after.bounds.min - before.bounds.min;
    assert!((d.x - 4.0).abs() < 1e-3 && d.y.abs() < 1e-3, "{d:?}");
    move_by(&mut prj, 0, 9, FieldKey::Label(0), p(0.0, 4.0));
    assert_eq!(prj.pages[0].wires[0].labels[0].offset, WireLabel::default().offset + p(0.0, 4.0));
}

/// The baselines of the texts of page 0 as the exports draw them.
fn drawn_baselines(prj: &Project) -> Vec<(String, (P, f32))> {
    use crate::render::{Draw, Ink};
    #[derive(Default)]
    struct Rec(Vec<(String, (P, f32))>);
    impl Draw for Rec {
        fn line(&mut self, _: P, _: P, _: f32, _: Ink, _: bool) {}
        fn poly(&mut self, _: &[P], _: bool, _: f32, _: Ink, _: bool) {}
        fn circle(&mut self, _: P, _: f32, _: f32, _: Ink, _: bool) {}
        fn text(&mut self, pos: P, text: &str, size: f32, h: Anchor, v: VAnchor, ink: Ink) {
            self.styled_text(pos, text, &TextStyle::plain(size, h, v), ink);
        }
        fn styled_text(&mut self, pos: P, shown: &str, style: &TextStyle, _: Ink) {
            self.0.push((shown.to_string(), baseline_of(pos, style)));
        }
    }
    let an = Analysis::build(prj);
    let mut rec = Rec::default();
    render::draw_page(&mut rec, prj, &an.index, &an, 0, &render::Opts::default());
    rec.0
}

/// The baseline of a field is that of the text drawn, not taken from the frame: texts of every
/// kind and height brought onto one grid line stand on one line.
#[test]
fn the_baseline_of_every_kind_of_field_is_the_one_its_text_is_drawn_on() {
    let mut prj = sample();
    prj.pages[0].symbols[0].values.insert("device.description".into(), "Pump".into());
    prj.pages[0].symbols.push(SymbolInst { id: 20, sym: "no".into(), pos: p(180.0, 100.0), tag: "-K1".into(), pins: vec!["13".into(), "14".into()], ..Default::default() });
    prj.pages[0].symbols.push(SymbolInst { id: 21, sym: "intr".into(), pos: p(200.0, 40.0), label: "L1".into(), ..Default::default() });
    prj.pages[0].wires.push(Wire { id: 22, a: p(40.0, 160.0), b: p(120.0, 160.0), cable: "-W1".into(), core: "1".into(), ..Default::default() });
    prj.fix_next_id();
    let check = |prj: &Project, want: &[FieldKey]| {
        let an = Analysis::build(prj);
        let cores = render::core_labels(prj, 0);
        let f = fields(prj, &an.index, (&an.netlist, &an.open), 0, &BTreeSet::from([7, 9, 20, 21, 22]), &cores);
        let drawn = drawn_baselines(prj);
        for k in want {
            assert!(f.iter().any(|f| f.key == *k && !f.empty), "{k:?} in {:?}", f.iter().map(|f| (f.key, f.empty)).collect::<Vec<_>>());
        }
        for f in f.iter().filter(|f| !f.empty) {
            assert!(drawn.iter().any(|(_, (q, a))| q.dist(f.baseline) < 0.002 && *a == f.angle), "{:?} {:?} at {:?} in {drawn:?}", f.key, f.text, f.baseline);
        }
    };
    let kinds = [FieldKey::Tag, FieldKey::Pin(0), FieldKey::ContactImage, FieldKey::Intr(IntrText::Label), FieldKey::Label(0), FieldKey::Core(CoreText::Core), FieldKey::Core(CoreText::Cable)];
    check(&prj, &kinds);
    // Turned and in another height and alignment.
    for (id, key) in [(7, FieldKey::Tag), (7, FieldKey::Pin(0)), (7, FieldKey::Prop(0)), (21, FieldKey::Intr(IntrText::Label)), (9, FieldKey::Label(0))] {
        set_format(&mut prj, 0, id, key, &Format { angle: Some(90.0), size: Some(4.0), anchor: Some(Anchor::Center), ..Format::default() });
    }
    check(&prj, &kinds);
}

/// Two terminals side by side, far enough apart that each shows its strip tag.
fn terminals() -> Project {
    let mut prj = Project::default();
    for (id, x, label) in [(7, 60.0, "71"), (8, 140.0, "72")] {
        prj.pages[0].symbols.push(SymbolInst { id, sym: "term".into(), pos: p(x, 100.0), tag: "-X1".into(), label: label.into(), pins: vec!["1".into(), "2".into()], ..Default::default() });
    }
    prj.fix_next_id();
    prj
}

/// The field of the graphics of `owner` that shows `text`.
fn graphic(prj: &Project, owner: u64, text: &str) -> TextField {
    let all = page_fields(prj, 0, None);
    all.iter().find(|f| f.owner == owner && matches!(f.key, FieldKey::Symbol(_)) && f.text == text).cloned().unwrap_or_else(|| panic!("{text} of {owner} in {:?}", all.iter().map(|f| (f.owner, f.key, &f.text)).collect::<Vec<_>>()))
}

#[test]
fn a_text_of_the_symbol_graphics_is_moved_at_one_placed_symbol_only() {
    let mut prj = terminals();
    let before = serde_json::to_string(&prj.pages[0].symbols).unwrap();
    assert!(!before.contains("user_defined"), "nothing is written where nothing is set");
    let (one, two) = (graphic(&prj, 7, "71"), graphic(&prj, 8, "72"));
    move_by(&mut prj, 0, 7, one.key, p(8.0, -4.0));
    let now = graphic(&prj, 7, "71");
    assert!((now.baseline - one.baseline).dist(p(8.0, -4.0)) < 1e-3, "{:?} -> {:?}", one.baseline, now.baseline);
    assert_eq!(graphic(&prj, 8, "72"), two, "the other terminal keeps the place its symbol gives");
    // Drawn there, once, by every export.
    let drawn: Vec<_> = drawn_baselines(&prj).into_iter().filter(|(t, _)| t == "71").collect();
    assert_eq!(drawn.len(), 1, "{drawn:?}");
    assert!(drawn[0].1 .0.dist(now.baseline) < 1e-3, "{drawn:?}");
    // It still shows what the device says, and is kept with the project.
    prj.pages[0].symbols[0].label = "712".into();
    let mut back = prj.clone();
    back.pages[0].symbols = serde_json::from_str(&serde_json::to_string(&prj.pages[0].symbols).unwrap()).unwrap();
    assert_eq!(graphic(&back, 7, "712").baseline, now.baseline);
    // Reset takes it out again.
    back.pages[0].symbols[0].label = "71".into();
    assert!(reset(&mut back, 0, 7, one.key));
    assert_eq!(serde_json::to_string(&back.pages[0].symbols).unwrap(), before);
}

#[test]
fn only_the_settings_changed_at_the_placed_symbol_are_user_defined() {
    let mut prj = terminals();
    let key = graphic(&prj, 7, "71").key;
    let snap = Snapshot::take(&prj, 0, &BTreeSet::from([7]));
    let usual = format_of(&prj, 0, 7, key);
    assert!(set_format(&mut prj, 0, 7, key, &Format { size: Some(5.0), ..Format::default() }));
    let texts = &prj.pages[0].symbols[0].user_defined.texts;
    assert_eq!(texts.get("LABEL"), Some(&TextSettings { size: Some(5.0), ..Default::default() }), "{texts:?}");
    assert_eq!(format_of(&prj, 0, 7, key), Format { size: Some(5.0), ..usual });
    assert!(snap.changed(&prj, 0, 7, key) && snap.discard(&mut prj, 0, 7, key));
    assert!(prj.pages[0].symbols[0].user_defined.is_empty());
}

#[test]
fn a_text_of_the_symbol_graphics_moves_along_the_page_and_turns_with_its_symbol() {
    for (rot, mirror) in [(0, false), (1, false), (2, true), (3, true)] {
        let mut prj = terminals();
        (prj.pages[0].symbols[0].rot, prj.pages[0].symbols[0].mirror) = (rot, mirror);
        let was = graphic(&prj, 7, "71");
        move_by(&mut prj, 0, 7, was.key, p(8.0, -4.0));
        let now = graphic(&prj, 7, "71");
        assert!((now.baseline - was.baseline).dist(p(8.0, -4.0)) < 1e-3, "{rot} {mirror}: {:?} -> {:?}", was.baseline, now.baseline);
        let drawn = drawn_baselines(&prj);
        assert!(drawn.iter().any(|(t, (q, a))| t == "71" && q.dist(now.baseline) < 1e-3 && *a == now.angle), "{rot} {mirror}: {drawn:?}");
    }
}

/// Moved or not, every text of the graphics of every shipped symbol is framed where it is drawn.
#[test]
fn every_text_of_the_graphics_of_the_shipped_symbols_is_found_where_it_is_drawn() {
    let mut checked = 0;
    for def in crate::symbols::library().iter().filter(|d| d.prims.iter().any(|q| matches!(q, crate::symbols::Prim::Field { .. }))) {
        for rot in 0..4 {
            let mut prj = Project::default();
            prj.pages[0].symbols.push(SymbolInst { id: 7, sym: def.key.to_string(), pos: p(200.0, 140.0), rot, tag: "-X1".into(), label: "L77".into(), function_text: "Pump".into(), ..Default::default() });
            prj.fix_next_id();
            for moved in [false, true] {
                let found: Vec<TextField> = page_fields(&prj, 0, None).into_iter().filter(|f| matches!(f.key, FieldKey::Symbol(_))).collect();
                let drawn = drawn_baselines(&prj);
                for f in found.iter().filter(|f| !f.empty) {
                    let first = f.text.lines().next().unwrap_or_default();
                    assert!(drawn.iter().any(|(t, (q, _))| t == first && q.dist(f.baseline) < 0.01), "{} turned {rot}, moved {moved}: {first} at {:?} not in {drawn:?}", def.key, f.baseline);
                    checked += 1;
                }
                for f in &found {
                    move_by(&mut prj, 0, 7, f.key, p(12.0, 8.0));
                }
            }
        }
    }
    assert!(checked > 100, "{checked}");
}

/// Taken back by hand to what the symbol gives, a text is not user defined any more once the work
/// on it ends: setting by setting, and without a trace once the last one is back.
#[test]
fn a_text_taken_back_to_what_its_symbol_gives_is_not_user_defined_any_more() {
    for (rot, mirror) in [(0, false), (1, false), (2, true)] {
        let mut prj = terminals();
        (prj.pages[0].symbols[0].rot, prj.pages[0].symbols[0].mirror) = (rot, mirror);
        let before = prj.pages[0].symbols.clone();
        let owners = BTreeSet::from([7]);
        let key = graphic(&prj, 7, "71").key;
        let usual = format_of(&prj, 0, 7, key);
        // Taken hold of and let go where it is.
        move_by(&mut prj, 0, 7, key, P::default());
        assert!(!prj.pages[0].symbols[0].user_defined.is_empty() && has_given(&prj, &owners), "kept while it is worked on");
        drop_given(&mut prj, &owners);
        assert_eq!(prj.pages[0].symbols, before);
        move_by(&mut prj, 0, 7, key, p(8.0, -4.0));
        set_format(&mut prj, 0, 7, key, &Format { size: Some(5.0), angle: Some(30.0), bold: Some(true), ..Format::default() });
        assert!(!has_given(&prj, &owners));
        move_by(&mut prj, 0, 7, key, p(-8.0, 4.0));
        let drawn = drawn_baselines(&prj);
        drop_given(&mut prj, &owners);
        assert_eq!(drawn_baselines(&prj), drawn, "nothing is drawn differently");
        let set = prj.pages[0].symbols[0].user_defined.texts["LABEL"].clone();
        assert_eq!(set, TextSettings { size: Some(5.0), angle: Some(30.0), bold: Some(true), ..Default::default() }, "the place is as given again, the rest stays");
        set_format(&mut prj, 0, 7, key, &Format { size: usual.size, angle: usual.angle, bold: usual.bold, ..Format::default() });
        drop_given(&mut prj, &owners);
        assert_eq!(prj.pages[0].symbols, before, "{rot} {mirror}");
    }
}

#[test]
fn the_settings_of_the_texts_of_one_symbol_are_copied_to_the_others_of_its_kind() {
    let mut prj = terminals();
    let other = SymbolInst { id: 9, sym: "lamp".into(), pos: p(220.0, 100.0), tag: "-P1".into(), ..Default::default() };
    prj.pages[0].symbols.push(other.clone());
    prj.fix_next_id();
    let key = graphic(&prj, 7, "71").key;
    move_by(&mut prj, 0, 7, key, p(8.0, -4.0));
    set_format(&mut prj, 0, 7, key, &Format { size: Some(5.0), ..Format::default() });
    move_by(&mut prj, 0, 7, FieldKey::Tag, p(-12.0, 6.0));
    // What is set at the other one is replaced.
    set_format(&mut prj, 0, 8, key, &Format { bold: Some(true), ..Format::default() });
    assert_eq!(copy_settings(&mut prj, 0, 7, &BTreeSet::from([7, 8, 9])), 1, "the lamp is something else");
    let [a, b, c] = prj.pages[0].symbols.as_slice() else { panic!() };
    assert_eq!((&a.user_defined, a.tag_offset, &a.tag_text), (&b.user_defined, b.tag_offset, &b.tag_text));
    assert_eq!((b.label.as_str(), b.tag.as_str(), b.pos), ("72", "-X1", p(140.0, 100.0)), "what it is stays");
    assert_eq!(*c, other);
    let at = |prj: &Project, id, t| graphic(prj, id, t).baseline - prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap().pos;
    assert!(at(&prj, 7, "71").dist(at(&prj, 8, "72")) < 1e-3);
    // A symbol without a setting of its own takes the others back to the default.
    let plain = terminals();
    prj.pages[0].symbols[0] = plain.pages[0].symbols[0].clone();
    copy_settings(&mut prj, 0, 7, &BTreeSet::from([8]));
    assert_eq!(prj.pages[0].symbols[1], plain.pages[0].symbols[1]);
}

#[test]
fn a_symbol_drawn_to_a_size_takes_no_settings_of_texts_of_the_graphics() {
    let mut prj = terminals();
    prj.pages[0].symbols[1].size = Some(p(20.0, 10.0));
    let key = graphic(&prj, 7, "71").key;
    move_by(&mut prj, 0, 7, key, p(8.0, -4.0));
    assert_eq!(copy_settings(&mut prj, 0, 7, &BTreeSet::from([8])), 0);
    assert!(prj.pages[0].symbols[1].user_defined.is_empty(), "it has none of these texts to set them back");
}

#[test]
fn copied_places_go_along_with_the_orientation_of_the_symbol() {
    for (rot, mirror) in [(1, false), (2, false), (3, true), (0, true)] {
        let mut prj = terminals();
        // Lamps, whose tag is a block of its own; the same texts, so that their middles can be compared.
        prj.pages[0].symbols.iter_mut().for_each(|s| (s.sym, s.label) = ("lamp".into(), String::new()));
        (prj.pages[0].symbols[1].rot, prj.pages[0].symbols[1].mirror) = (rot, mirror);
        move_by(&mut prj, 0, 7, FieldKey::Tag, p(-12.0, 6.0));
        copy_settings(&mut prj, 0, 7, &BTreeSet::from([8]));
        let middle = |id: u64| {
            let s = prj.pages[0].symbols.iter().find(|s| s.id == id).unwrap();
            let f = page_fields(&prj, 0, Some(&BTreeSet::from([id]))).into_iter().find(|f| f.key == FieldKey::Tag).unwrap();
            (f.bounds.center() - s.pos).untransform(s.rot, s.mirror)
        };
        assert!(middle(7).dist(middle(8)) < 0.05, "{rot} {mirror}: {:?} {:?}", middle(7), middle(8));
        assert_eq!(prj.pages[0].symbols[1].tag_text, prj.pages[0].symbols[0].tag_text, "read as before");
    }
}

#[test]
fn a_text_moved_or_formatted_at_a_symbol_of_a_scheme_is_marked_user_defined() {
    let mut prj = sample();
    let idx = Index::build(&prj);
    let local = |prj: &Project| prj.pages[0].symbols[0].props[0].local;
    place(&mut prj, &idx, 0, 7, FieldKey::Prop(0), Origin::default(), p(2.0, 0.0));
    assert!(!local(&prj), "no scheme: nothing to keep apart from");
    prj.pages[0].symbols[0].scheme = "standard".into();
    place(&mut prj, &idx, 0, 7, FieldKey::Prop(0), Origin::default(), p(2.0, 0.0));
    assert!(!local(&prj), "it stays where it was");
    place(&mut prj, &idx, 0, 7, FieldKey::Prop(0), Origin::default(), p(4.0, 0.0));
    assert!(local(&prj));
    prj.pages[0].symbols[0].props[0].local = false;
    let bigger = Format { size: Some(4.0), ..Format::default() };
    assert!(set_format(&mut prj, 0, 7, FieldKey::Prop(0), &bigger) && local(&prj));
    prj.pages[0].symbols[0].props[0].local = false;
    assert!(!set_format(&mut prj, 0, 7, FieldKey::Prop(0), &bigger) && !local(&prj), "nothing to change");
}

#[test]
fn a_text_that_takes_the_settings_of_another_symbol_is_marked_by_its_own_scheme() {
    // The scheme of the source, whether its text is marked, the scheme of the target, the mark it gets.
    for (from, marked, to, want) in [("a", false, "a", false), ("a", true, "a", true), ("a", false, "b", true), ("", false, "b", true), ("a", true, "", false)] {
        let mut prj = terminals();
        let table = prj.symbol_table();
        for (s, scheme) in prj.pages[0].symbols.iter_mut().zip([from, to]) {
            crate::props::add(&table, s, "device.description");
            s.scheme = scheme.into();
        }
        prj.pages[0].symbols[0].props[0].local = marked;
        assert_eq!(copy_settings(&mut prj, 0, 7, &BTreeSet::from([8])), 0);
        assert_eq!(prj.pages[0].symbols[1].props[0].local, want, "{from} {marked} {to}");
    }
}

/// [`terminals`] with the texts of a scheme `Twice` that places the description twice.
fn described_twice() -> Project {
    let mut prj = terminals();
    let entries = [3.0, 9.0].map(|y| PlacedProp { key: "device.description".into(), offset: p(0.0, y), ..Default::default() }).to_vec();
    crate::props::define_scheme(&mut prj, crate::props::Scheme { name: "Twice".into(), entries, ..Default::default() }).unwrap();
    assert_eq!(crate::props::apply_to(&mut prj, "Twice", &[7, 8]), Ok(2));
    prj
}

#[test]
fn both_texts_of_a_property_stay_when_one_is_moved_and_the_scheme_placed_again() {
    let mut prj = described_twice();
    let idx = Index::build(&prj);
    let from = origin(&prj, &idx, 0, 7, FieldKey::Prop(0), &[]);
    place(&mut prj, &idx, 0, 7, FieldKey::Prop(0), from, p(4.0, 0.0));
    let places = |prj: &Project| prj.pages[0].symbols[0].props.iter().map(|pp| pp.offset).collect::<Vec<_>>();
    let moved = places(&prj);
    crate::props::reapply(&mut prj, "Twice");
    assert_eq!(places(&prj), moved);
    assert!(prj.pages[0].symbols[0].props.iter().all(|pp| pp.local));
}

#[test]
fn the_second_text_of_a_property_is_reset_to_the_second_entry_of_its_scheme() {
    let mut prj = described_twice();
    let idx = Index::build(&prj);
    let before = prj.pages[0].symbols[0].props.clone();
    let from = origin(&prj, &idx, 0, 7, FieldKey::Prop(1), &[]);
    place(&mut prj, &idx, 0, 7, FieldKey::Prop(1), from, p(4.0, 0.0));
    assert!(reset(&mut prj, 0, 7, FieldKey::Prop(1)));
    assert_eq!(prj.pages[0].symbols[0].props, before);
    // One more than the scheme places has no entry: it stays.
    let extra = PlacedProp { offset: p(0.0, 20.0), local: true, ..before[1].clone() };
    prj.pages[0].symbols[0].props.push(extra);
    assert!(!reset(&mut prj, 0, 7, FieldKey::Prop(2)));
}

#[test]
fn copied_settings_go_from_each_text_of_a_property_to_the_one_of_the_same_rank() {
    let mut prj = described_twice();
    for (pp, size) in prj.pages[0].symbols[0].props.iter_mut().zip([4.0, 5.0]) {
        pp.size = size;
    }
    let sizes = |prj: &Project| prj.pages[0].symbols[1].props.iter().map(|pp| (pp.size, pp.offset.y)).collect::<Vec<_>>();
    let ys: Vec<f32> = sizes(&prj).iter().map(|x| x.1).collect();
    copy_settings(&mut prj, 0, 7, &BTreeSet::from([8]));
    assert_eq!(sizes(&prj), [(4.0, ys[0]), (5.0, ys[1])]);
    // A text the other symbol has no counterpart of goes nowhere.
    prj.pages[0].symbols[1].props.truncate(1);
    copy_settings(&mut prj, 0, 7, &BTreeSet::from([8]));
    assert_eq!(sizes(&prj), [(4.0, ys[0])]);
}

/// One symbol `sym` (id 7) with the tag `-X1` and the label `77` in the orientation given.
fn placed(sym: &str, rot: u8, mirror: bool) -> Project {
    let mut prj = Project::default();
    prj.pages[0].symbols.push(SymbolInst { id: 7, sym: sym.into(), pos: p(100.0, 100.0), rot, mirror, tag: "-X1".into(), label: "77".into(), ..Default::default() });
    prj.fix_next_id();
    prj
}

/// The tag and the label drawn, each once: the anchor point of its line and its alignment.
fn tag_and_label_drawn(prj: &Project) -> [(P, f32); 2] {
    let drawn = drawn_baselines(prj);
    ["-X1", "77"].map(|text| {
        let at: Vec<_> = drawn.iter().filter(|(t, _)| t == text).collect();
        assert_eq!(at.len(), 1, "{text} once in {drawn:?}");
        at[0].1
    })
}

const FIELD_SYMBOLS: [&str; 5] = ["term", "plc_in", "plc_out", "plc_ai", "plug_m"];
const TURNS: [(u8, bool); 5] = [(0, false), (1, false), (2, true), (3, false), (3, true)];

#[test]
fn a_tag_and_a_label_in_fields_are_drawn_where_they_were_placed_whatever_the_orientation() {
    for sym in FIELD_SYMBOLS {
        for (rot, mirror) in TURNS {
            let mut prj = placed(sym, rot, mirror);
            let given = tag_and_label_drawn(&prj);
            let s = &mut prj.pages[0].symbols[0];
            s.tag_offset = Some(p(-20.0, -12.0));
            s.label_place = Some(TextPlace { offset: p(14.0, 9.0), anchor: Anchor::Right, angle: 90.0 });
            let [tag, label] = tag_and_label_drawn(&prj);
            // The offset is on the page and is the top left corner of the tag, as at a coil.
            let size = format_of(&prj, 0, 7, graphic(&prj, 7, "-X1").key).size.unwrap();
            let want = baseline_of(p(80.0, 88.0 + size * 0.675), &TextStyle::plain(size, Anchor::Left, VAnchor::Middle)).0;
            assert!(tag.0.dist(want) < 1e-3 && tag.1 == 0.0, "{sym} {rot} {mirror}: {tag:?} {want:?}");
            let f = format_of(&prj, 0, 7, graphic(&prj, 7, "77").key);
            assert_eq!((f.anchor, f.angle), (Some(Anchor::Right), Some(90.0)));
            let style = TextStyle { angle: 90.0, ..TextStyle::plain(f.size.unwrap(), Anchor::Right, VAnchor::Middle) };
            assert!(label.0.dist(baseline_of(p(114.0, 109.0), &style).0) < 1e-3, "{sym} {rot} {mirror}: {label:?}");
            // Found where they are drawn, and taken back to the fields of the symbol.
            assert!(graphic(&prj, 7, "-X1").baseline.dist(tag.0) < 1e-3 && graphic(&prj, 7, "77").baseline.dist(label.0) < 1e-3);
            assert_eq!(reset_places(&mut prj, 0, &BTreeSet::from([7])), 1);
            assert_eq!(tag_and_label_drawn(&prj), given, "{sym} {rot} {mirror}");
            assert_eq!(prj.pages[0].symbols, placed(sym, rot, mirror).pages[0].symbols);
            assert_eq!(reset_places(&mut prj, 0, &BTreeSet::from([7])), 0, "nothing left");
        }
    }
}

#[test]
fn a_placed_tag_and_label_are_moved_where_they_are_kept_reset_and_discarded() {
    for (rot, mirror) in TURNS {
        let mut prj = placed("term", rot, mirror);
        let plain = prj.pages[0].symbols.clone();
        let place_of_label = TextPlace { offset: p(14.0, 9.0), anchor: Anchor::Center, angle: 0.0 };
        let s = &mut prj.pages[0].symbols[0];
        (s.tag_offset, s.label_place) = (Some(p(-20.0, -12.0)), Some(place_of_label));
        let before = tag_and_label_drawn(&prj);
        let snap = Snapshot::take(&prj, 0, &BTreeSet::from([7]));
        let (tag, label) = (graphic(&prj, 7, "-X1").key, graphic(&prj, 7, "77").key);
        for key in [tag, label] {
            move_by(&mut prj, 0, 7, key, p(4.0, -2.0));
            assert!(snap.changed(&prj, 0, 7, key));
        }
        let s = &prj.pages[0].symbols[0];
        assert!(s.tag_offset.unwrap().dist(p(-16.0, -14.0)) < 1e-3 && s.label_place.unwrap().offset.dist(p(18.0, 7.0)) < 1e-3, "{s:?}");
        assert!(s.user_defined.is_empty(), "one place each: {:?}", s.user_defined);
        // A height of its own leaves the text at its place.
        let at = graphic(&prj, 7, "-X1").baseline;
        set_format(&mut prj, 0, 7, tag, &Format { bold: Some(true), ..Format::default() });
        assert!(graphic(&prj, 7, "-X1").baseline.dist(at) < 1e-3);
        for key in [tag, label] {
            assert!(snap.discard(&mut prj, 0, 7, key));
        }
        let now = tag_and_label_drawn(&prj);
        assert!(now[0].0.dist(before[0].0) < 1e-3 && now[1].0.dist(before[1].0) < 1e-3, "{now:?} {before:?}");
        for key in [tag, label] {
            assert!(reset(&mut prj, 0, 7, key));
            assert!(snap.discard(&mut prj, 0, 7, key), "back after a reset too");
            assert!(reset(&mut prj, 0, 7, key));
        }
        assert_eq!(prj.pages[0].symbols, plain);
    }
}

/// The tag block of a PLC point with a function text is placed alone, as it always was: the pages
/// drawn so keep their look.
#[test]
fn a_placed_block_with_a_function_text_leaves_the_tag_in_its_field() {
    let mut prj = placed("plc_in", 0, false);
    prj.pages[0].symbols[0].function_text = "Start".into();
    let given = tag_and_label_drawn(&prj);
    prj.pages[0].symbols[0].tag_offset = Some(p(20.0, -12.0));
    assert_eq!(tag_and_label_drawn(&prj), given);
    let text = drawn_baselines(&prj).into_iter().find(|(t, _)| t == "Start").unwrap().1 .0;
    let want = baseline_of(p(120.0, 88.0 + 2.0 * 0.675), &TextStyle::plain(2.0, Anchor::Left, VAnchor::Middle)).0;
    assert!(text.dist(want) < 1e-3, "{text:?} {want:?}");
    // The tag is still moved by itself.
    let tag = graphic(&prj, 7, "-X1").key;
    move_by(&mut prj, 0, 7, tag, p(5.0, 5.0));
    assert!(tag_and_label_drawn(&prj)[0].0.dist(given[0].0 + p(5.0, 5.0)) < 1e-3);
    assert_eq!(prj.pages[0].symbols[0].tag_offset, Some(p(20.0, -12.0)));
}

/// The block with the function text was moved, then the text is taken away: the tag does not jump
/// to where the block was.
#[test]
fn a_tag_stays_in_its_field_when_the_function_text_of_a_moved_block_is_cleared() {
    let mut prj = placed("plc_in", 0, false);
    prj.pages[0].symbols[0].function_text = "Start".into();
    let (given, plain) = (tag_and_label_drawn(&prj), prj.pages[0].symbols.clone());
    move_by(&mut prj, 0, 7, FieldKey::Tag, p(20.0, -12.0));
    drop_given(&mut prj, &BTreeSet::from([7]));
    prj.pages[0].symbols[0].function_text.clear();
    let now = tag_and_label_drawn(&prj);
    assert!(now[0].0.dist(given[0].0) < 1e-3, "{now:?} {given:?}");
    prj.pages[0].symbols[0].function_text = "Start".into();
    assert!(reset(&mut prj, 0, 7, FieldKey::Tag));
    assert_eq!(prj.pages[0].symbols, plain, "without a trace");
}

/// A PLC point whose tag block holds only the cross reference to its card.
#[test]
fn the_cross_reference_of_a_plc_point_follows_below_its_placed_tag_and_is_dragged_alone() {
    let mut prj = placed("plc_in", 0, false);
    let id = prj.new_id();
    prj.pages.push(Page::new(id, "2", "", PageKind::Schematic));
    prj.pages[1].symbols.push(SymbolInst { id: 50, sym: "plcbox_di8".into(), pos: p(100.0, 100.0), tag: "-X1".into(), ..Default::default() });
    prj.fix_next_id();
    let block = |prj: &Project| page_fields(prj, 0, None).into_iter().find(|f| f.key == FieldKey::Tag).expect("the cross reference");
    let (given, was) = (tag_and_label_drawn(&prj), block(&prj));
    let plain = prj.pages[0].symbols.clone();
    // Dragged alone: the tag stays in its field.
    move_by(&mut prj, 0, 7, FieldKey::Tag, p(-10.0, 4.0));
    let now = tag_and_label_drawn(&prj);
    assert!(now[0].0.dist(given[0].0) < 1e-3, "{now:?} {given:?}");
    assert!((block(&prj).bounds.min - was.bounds.min).dist(p(-10.0, 4.0)) < 0.01, "{:?} {:?}", was.bounds, block(&prj).bounds);
    drop_given(&mut prj, &BTreeSet::from([7]));
    assert_eq!(tag_and_label_drawn(&prj), now, "the end of text mode draws nothing differently");
    assert!(reset(&mut prj, 0, 7, FieldKey::Tag));
    assert_eq!(prj.pages[0].symbols, plain, "without a trace");
    // Placed by the offset alone, the tag is the first line and the reference the next.
    prj.pages[0].symbols[0].tag_offset = Some(p(-20.0, -12.0));
    let (tag, reference) = (graphic(&prj, 7, "-X1"), block(&prj));
    assert!((tag.baseline.x - 80.0).abs() < 1e-3 && (reference.baseline.x - 80.0).abs() < 1e-3);
    assert!(reference.baseline.y > tag.baseline.y + 1.8, "{:?} {:?}", tag.baseline, reference.baseline);
}

#[test]
fn copied_settings_take_a_placed_tag_to_the_same_side_of_a_turned_symbol() {
    let mut prj = placed("term", 0, false);
    prj.pages[0].symbols[0].tag_offset = Some(p(-20.0, -12.0));
    prj.pages[0].symbols.push(SymbolInst { id: 8, sym: "term".into(), pos: p(200.0, 100.0), rot: 1, tag: "-X1".into(), label: "78".into(), ..Default::default() });
    prj.fix_next_id();
    let from = graphic(&prj, 7, "-X1").bounds.center() - p(100.0, 100.0);
    assert_eq!(copy_settings(&mut prj, 0, 7, &BTreeSet::from([8])), 0);
    let to = graphic(&prj, 8, "-X1").bounds.center() - p(200.0, 100.0);
    assert!(to.dist(from.transform(1, false)) < 0.01, "{from:?} {to:?}");
}

/// A further placement keeps no function text of its own: that of its function decides.
#[test]
fn the_function_text_of_a_further_placement_leaves_its_tag_in_the_field() {
    let mut prj = placed("plc_in", 0, false);
    prj.pages[0].symbols[0].function_text = "Level high".into();
    let mut more = prj.pages[0].symbols[0].clone();
    (more.id, more.function, more.pos) = (8, 7, p(200.0, 100.0));
    more.function_text.clear();
    prj.pages[0].symbols.push(more);
    prj.fix_next_id();
    assert!(prj.pages[0].symbols[1].is_placement());
    let was = graphic(&prj, 8, "-X1").bounds;
    let tags = |prj: &Project| drawn_baselines(prj).into_iter().filter(|(t, _)| t == "-X1").collect::<Vec<_>>();
    let drawn = tags(&prj);
    assert_eq!(drawn.len(), 2);
    prj.pages[0].symbols[1].tag_offset = Some(p(-30.0, 12.0));
    assert_eq!(tags(&prj), drawn);
    assert_eq!(graphic(&prj, 8, "-X1").bounds, was);
}

/// The offsets the demo and the examples hold place tag blocks only: their pages look as before.
#[test]
fn no_text_of_the_demo_and_the_examples_is_placed_anew() {
    let projects = std::iter::once(crate::sample::demo_project()).chain(crate::sample::EXAMPLES.iter().map(|e| (e.build)()));
    for prj in projects {
        for (i, page) in prj.pages.iter().enumerate() {
            for s in page.symbols.iter().filter(|s| s.tag_offset.is_some() || s.label_place.is_some()) {
                let Some(def) = prj.symbol(&s.sym) else { continue };
                let moved = render::symbol_fields::symbol_fields(&prj, i, &def, s).into_iter().find(|f| f.by_hand);
                assert!(moved.is_none(), "{} on page {}: {moved:?}", s.tag, page.name);
            }
        }
    }
}

#[test]
fn the_name_of_a_point_with_a_type_is_dragged_from_where_it_is_drawn() {
    let mut prj = sample();
    let point = SymbolInst { id: 21, sym: crate::interruption::POINT.into(), pos: p(60.0, 100.0), rot: 3, label: "L1".into(), pins: vec![String::new()], ..Default::default() };
    prj.pages[0].symbols.push(point);
    prj.fix_next_id();
    crate::interruption::set_direction(&mut prj, 0, 21, Some(true));
    let point = |prj: &Project| prj.pages[0].symbols.iter().find(|s| s.id == 21).unwrap().clone();
    let drawn = render::interruption_places(crate::interruption::point_def(true).unwrap(), &point(&prj)).0;
    let an = Analysis::build(&prj);
    let key = FieldKey::Intr(IntrText::Label);
    let from = origin(&prj, &an.index, 0, 21, key, &[]);
    assert_eq!(from.offset, drawn.offset);
    place(&mut prj, &an.index, 0, 21, key, from, p(1.0, 0.0));
    assert_eq!(point(&prj).label_place.map(|t| (t.offset, t.anchor)), Some((drawn.offset + p(1.0, 0.0), drawn.anchor)));
}

#[test]
fn the_texts_of_a_cable_definition_line_are_one_field() {
    let mut prj = sample();
    prj.cables.push(Cable { id: 20, tag: "-W1".into(), cable_type: "NYM-J".into(), ..Default::default() });
    prj.pages[0].cable_defs.push(CableDef { id: 21, a: p(60.0, 50.0), b: p(60.0, 70.0), cable: "-W1".into(), ..Default::default() });
    prj.fix_next_id();
    let at = |prj: &Project| page_fields(prj, 0, None).into_iter().find(|f| f.owner == 21).unwrap();
    let before = at(&prj);
    assert_eq!((before.key, before.text.as_str()), (FieldKey::CableDef, "-W1\nNYM-J"));
    assert_eq!(FieldKey::parse(&before.key.id()), Some(FieldKey::CableDef));
    let snapshot = Snapshot::take(&prj, 0, &[21].into());
    move_by(&mut prj, 0, 21, FieldKey::CableDef, p(8.0, -4.0));
    move_by(&mut prj, 0, 21, FieldKey::CableDef, p(4.0, 0.0));
    let def = &prj.pages[0].cable_defs[0];
    assert_eq!((def.a, def.b, def.text_offset), (p(60.0, 50.0), p(60.0, 70.0), p(12.0, -4.0)), "the line stays");
    assert!((at(&prj).bounds.min - before.bounds.min).dist(p(12.0, -4.0)) < 1e-3);
    let moved = prj.clone();
    assert!(reset(&mut prj, 0, 21, FieldKey::CableDef) && !reset(&mut prj, 0, 21, FieldKey::CableDef));
    assert_eq!(at(&prj).bounds, before.bounds);
    prj = moved;
    assert!(snapshot.changed(&prj, 0, 21, FieldKey::CableDef) && snapshot.discard(&mut prj, 0, 21, FieldKey::CableDef));
    assert_eq!(prj.pages[0].cable_defs[0].text_offset, P::default());
}
