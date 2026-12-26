use super::*;
use crate::geom::{p, P};
use crate::model::allocation::DeviceTags;
use crate::model::{Page, PageKind, SymbolInst, Wire};
use crate::storage::{merge::merge_files, split};

const ENTRY: &str = crate::storage::INDEX;

/// A project with two pages, and a branch of it for each of two working copies.
fn branches(base: &mut Project) -> [Project; 2] {
    while base.pages.len() < 2 {
        let id = base.new_id();
        base.pages.push(Page::new(id, "2", "", PageKind::Schematic));
    }
    base.sync_device_ids();
    [1, 2].map(|client| Project { client, ..base.clone() })
}

fn place(prj: &mut Project, page: usize, x: f32) -> P {
    let pos = p(x, 100.0);
    let tag = prj.allocate_device_tag(Some((page, pos)), "", "K");
    let id = prj.new_id();
    prj.pages[page].symbols.push(SymbolInst { id, sym: "coil".into(), pos, tag, ..Default::default() });
    prj.sync_device_ids();
    prj.symbol("coil").unwrap().pin_world(0, pos, 0, false)
}

/// Connects two new coils on the page `page`, numbered automatically or with `number`; the wire.
fn connect(prj: &mut Project, page: usize, x: f32, number: Option<&str>) -> u64 {
    let [a, b] = [x, x + 60.0].map(|x| place(prj, page, x));
    let id = prj.new_id();
    prj.pages[page].wires.push(Wire { id, a, b, ..Default::default() });
    let (open, bridged) = (Netlist::build(prj, false), Netlist::build(prj, true));
    match number {
        Some(number) => wirenum::set(prj, &wirenum::unit_of_wire(prj, &open, id).unwrap(), number, true),
        None => _ = wirenum::renumber(prj, &open, &bridged, false),
    }
    id
}

fn merged(base: &Project, ours: &Project, theirs: &Project) -> Files {
    let [base, ours, theirs] = [base, ours, theirs].map(|prj| split(prj).unwrap());
    let (files, conflicts) = merge_files(&base, &ours, &theirs);
    assert_eq!(conflicts, Vec::<String>::new());
    files
}

fn open(files: &Files) -> Project {
    layout::read_files(ENTRY, files).unwrap()
}

fn number(prj: &Project, wire: u64) -> String {
    wirenum::wire_numbers(prj, &Netlist::build(prj, false), None).remove(&wire).unwrap_or_default()
}

/// The device the change request of `side` names in `prj`.
fn named_by<'a>(prj: &'a Project, side: &Project) -> &'a str {
    prj.review.requests.iter().find(|r| r.id == side.review.requests[1].id).unwrap().devices[0].as_str()
}

#[test]
fn a_device_of_the_incoming_side_gets_the_next_tag_with_all_that_names_it() {
    let mut base = Project::new_default();
    let id = base.new_id();
    base.review.requests.push(crate::model::review::ChangeRequest { id, ..Default::default() });
    let mut sides = branches(&mut base);
    for (page, prj) in sides.iter_mut().enumerate() {
        place(prj, page, 100.0);
        prj.devices.entry("-K1".into()).or_default().description = format!("of side {page}");
        let id = prj.new_id();
        prj.review.requests.push(crate::model::review::ChangeRequest { id, devices: vec!["-K1".into()], ..Default::default() });
        prj.bind_devices();
    }
    // Reading joins the two devices to the lower id, which is once ours and once theirs.
    for [mine, other] in [[0, 1], [1, 0]] {
        let (ours, theirs) = (&sides[mine], &sides[other]);
        let files = merged(&base, ours, theirs);
        let id = theirs.device_id("-K1").unwrap();
        assert_eq!(state(&files, Kind::Device, "-K1", &[ours.device_id("-K1").unwrap()], &[id]), State::Open);
        let before = open(&files);
        let mut prj = before.clone();
        let again = tags_again(&mut prj, ENTRY, &files, [ours, theirs], &[Incoming { kind: Kind::Device, id, tag: "-K1".into() }]).unwrap();
        assert_eq!(again, [Again { id, from: "-K1".into(), to: "-K2".into() }]);
        assert_eq!([prj.device_id("-K1"), prj.device_id("-K2")], [ours.device_id("-K1"), Some(id)]);
        assert_eq!([mine, other].map(|page| prj.pages[page].symbols[0].tag.as_str()), ["-K1", "-K2"]);
        assert_eq!(["-K1", "-K2"].map(|tag| prj.devices[tag].description.clone()), [mine, other].map(|page| format!("of side {page}")));
        assert_eq!([mine, other].map(|page| named_by(&prj, &sides[page])), ["-K1", "-K2"], "beside the pages");
        assert!(prj.refs_agree() == (true, true, true, true) && prj.side_refs_agree());
        assert_eq!(prj.next_tag("", "K"), "-K3");
        let given: Vec<&str> = prj.numbering.given.iter().map(|g| g.value.as_str()).collect();
        assert_eq!(given, ["-K2"], "marked as given automatically");
        // Written and read again it stays; its ops make it again and take it back.
        let ops: Vec<Op> = engine::diff(&before, &prj).into_iter().map(Op::Typed).collect();
        let mut redone = before.clone();
        redone.apply_step(&ops).unwrap();
        assert!(redone == prj && redone.refs_agree() == (true, true, true, true));
        let after = split(&prj).unwrap();
        assert_eq!(state(&after, Kind::Device, "-K1", &[ours.device_id("-K1").unwrap()], &[id]), State::Settled);
        assert_eq!(open(&after).device_id("-K2"), Some(id));
        prj.apply_step(&ops.iter().rev().map(Op::inverse).collect::<Vec<_>>()).unwrap();
        assert!(prj == before && prj.refs_agree() == (true, true, true, true));
        // Saved as it was read the two are one device.
        assert_eq!(state(&split(&before).unwrap(), Kind::Device, "-K1", &[ours.device_id("-K1").unwrap()], &[id]), State::Joined);
    }
}

#[test]
fn a_cable_and_a_harness_of_the_incoming_side_get_the_next_tag_too() {
    let mut base = Project::new_default();
    let mut sides = branches(&mut base);
    let mut ids = Vec::new();
    for (page, prj) in sides.iter_mut().enumerate() {
        let wire = connect(prj, page, 100.0, Some(&format!("N{page}")));
        assert_eq!(ops::add_cable(prj, ""), "-W1");
        prj.pages[page].wires[0].cable = "-W1".into();
        let (id, tag) = (prj.new_id(), prj.allocate_tag("", "WH"));
        prj.harnesses.push(crate::model::harness::Harness { id, tag, ..Default::default() });
        prj.bind_devices();
        ids.push([prj.cables[0].id, id, wire]);
    }
    // The tag names the cable of the lower id on reading, which is once ours and once theirs.
    for [mine, other] in [[0, 1], [1, 0]] {
        let (ours, theirs) = (&sides[mine], &sides[other]);
        let files = merged(&base, ours, theirs);
        let before = open(&files);
        let mut prj = before.clone();
        let incoming = [(Kind::Cable, ids[other][0], "-W1"), (Kind::Harness, ids[other][1], "-WH1")].map(|(kind, id, tag)| Incoming { kind, id, tag: tag.into() });
        let again = tags_again(&mut prj, ENTRY, &files, [ours, theirs], &incoming).unwrap();
        assert_eq!(again.iter().map(|a| a.to.as_str()).collect::<Vec<_>>(), ["-W2", "-WH2"]);
        for (side, [cable, harness]) in [(mine, ["-W1", "-WH1"]), (other, ["-W2", "-WH2"])] {
            assert_eq!(prj.cables.iter().find(|c| c.id == ids[side][0]).unwrap().tag, cable);
            assert_eq!(prj.harnesses.iter().find(|h| h.id == ids[side][1]).unwrap().tag, harness);
            let wire = prj.pages[side].wires.iter().find(|w| w.id == ids[side][2]).unwrap();
            assert_eq!((wire.cable.as_str(), wire.cable_ref.id()), (cable, Some(ids[side][0])));
        }
        let mut undone = prj.clone();
        undone.apply_step(&engine::diff(&before, &prj).into_iter().rev().map(|op| Op::Typed(op.inverse())).collect::<Vec<_>>()).unwrap();
        assert!(undone == before && undone.refs_agree() == (true, true, true, true));
    }
}

#[test]
fn what_names_an_incoming_object_by_its_text_goes_with_it() {
    let mut base = Project::new_default();
    // A cable both sides have; the incoming side alone names its new device in it.
    ops::add_cable(&mut base, "");
    let shared = base.cables[0].id;
    let mut sides = branches(&mut base);
    let mut ids = Vec::new();
    for (page, prj) in sides.iter_mut().enumerate() {
        place(prj, page, 100.0);
        place(prj, page, 200.0);
        assert_eq!(ops::add_cable(prj, ""), "-W2");
        prj.put_cable_value("-W2", "cable.source", "-K1");
        prj.put_device_value("-K2", "device.material_owner", "-K1");
        prj.put_device_value("-K2", "device.driven_by", "-K1");
        let id = prj.new_id();
        let values = [("function.cable".to_string(), "-W2".to_string())].into();
        prj.pages[page].symbols.push(SymbolInst { id, sym: "coil".into(), pos: p(300.0, 100.0), tag: "-W2".into(), values, ..Default::default() });
        prj.sync_device_ids();
        ids.push([prj.cables[1].id, id]);
    }
    sides[1].put_cable_value("-W1", "cable.target", "-K1");
    let (ours, theirs) = (&sides[0], &sides[1]);
    let files = merged(&base, ours, theirs);
    let mut prj = open(&files);
    let mut incoming: Vec<Incoming> = ["-K1", "-K2", "-W2"].map(|tag| Incoming { kind: Kind::Device, id: theirs.device_id(tag).unwrap(), tag: tag.into() }).into();
    incoming.push(Incoming { kind: Kind::Cable, id: ids[1][0], tag: "-W2".into() });
    let again = tags_again(&mut prj, ENTRY, &files, [ours, theirs], &incoming).unwrap();
    let new = |id: u64| again.iter().find(|a| a.id == id).unwrap().to.as_str();
    assert_eq!(incoming.iter().map(|o| new(o.id)).collect::<Vec<_>>(), ["-K3", "-K4", "-W3", "-W3"], "the row of the cable symbol goes with the cable");
    for (side, [device, other, cable]) in [["-K1", "-K2", "-W2"], ["-K3", "-K4", "-W3"]].into_iter().enumerate() {
        let symbol = prj.pages[side].symbols.iter().find(|s| s.id == ids[side][1]).unwrap();
        assert_eq!((symbol.tag.as_str(), symbol.values.cable(), symbol.cable_ref.id()), (cable, cable, Some(ids[side][0])));
        assert_eq!(prj.device_id(cable), sides[side].device_id("-W2"));
        assert_eq!(prj.cable(cable).unwrap().own(&prj, "cable.source").as_deref(), Some(device));
        assert_eq!(["device.material_owner", "device.driven_by"].map(|key| prj.device_own(other, key).unwrap().into_owned()), [device, device]);
    }
    let target = prj.cables.iter().find(|c| c.id == shared).unwrap().own(&prj, "cable.target");
    assert_eq!(target.as_deref(), Some("-K3"), "the incoming side wrote it");
    assert!(prj.refs_agree() == (true, true, true, true) && prj.side_refs_agree());
}

#[test]
fn what_is_protected_keeps_its_value_and_the_others_get_theirs() {
    use crate::model::protection::Source;
    let mut base = Project::new_default();
    // Theirs places a coil on each page and connects two on each; the second page is protected.
    let [mut ours, mut theirs] = branches(&mut base);
    connect(&mut ours, 0, 40.0, None);
    let first = connect(&mut ours, 0, 200.0, None);
    let open_wire = connect(&mut theirs, 0, 400.0, None);
    let kept_wire = connect(&mut theirs, 1, 400.0, None);
    assert_eq!([number(&ours, first), number(&theirs, kept_wire)], ["2", "2"]);
    theirs.protection.objects.insert(theirs.pages[1].id, Source::Manual);
    let files = merged(&base, &ours, &theirs);
    let mut prj = open(&files);
    let before = prj.clone();
    let incoming: Vec<Incoming> = (1..=4).map(|n| format!("-K{n}")).map(|tag| Incoming { kind: Kind::Device, id: theirs.device_id(&tag).unwrap(), tag }).collect();
    let again = tags_again(&mut prj, ENTRY, &files, [&ours, &theirs], &incoming).unwrap();
    assert_eq!(again.iter().map(|a| [a.from.as_str(), a.to.as_str()]).collect::<Vec<_>>(), [["-K1", "-K5"], ["-K2", "-K6"]]);
    let again = wires_again(&mut prj, &ours, &theirs).unwrap();
    assert_eq!(again, [Again { id: open_wire, from: "1".into(), to: "3".into() }]);
    assert_eq!(protection::refused(&before, &prj, "merge_renumber"), None);
}

#[test]
fn a_new_tag_follows_the_format_and_the_place_and_a_released_page_keeps_its_own() {
    let mut base = Project { device_tags: DeviceTags { by_format: true, format: "letter & page & \".\" & n".into(), ..Default::default() }, ..Project::new_default() };
    let mut sides = branches(&mut base);
    let name = sides[0].pages[0].name.clone();
    for prj in &mut sides {
        place(prj, 0, 100.0);
    }
    let (tag, next) = (format!("-K{name}.1"), format!("-K{name}.2"));
    let incoming = [Incoming { kind: Kind::Device, id: sides[1].device_id(&tag).unwrap(), tag: tag.clone() }];
    for locked in [false, true] {
        let files = merged(&base, &sides[0], &sides[1]);
        let mut prj = open(&files);
        prj.pages[0].locked = locked;
        let files = if locked {
            let mut sides = sides.clone();
            sides[1].pages[0].locked = true;
            merged(&base, &sides[0], &sides[1])
        } else {
            files
        };
        let again = tags_again(&mut prj, ENTRY, &files, [&sides[0], &sides[1]], &incoming).unwrap();
        assert_eq!(again.iter().map(|a| a.to.as_str()).collect::<Vec<_>>(), if locked { vec![] } else { vec![next.as_str()] });
    }
}

#[test]
fn only_automatic_wire_numbers_of_the_incoming_side_are_given_again() {
    for (typed, released, new) in [([false, false], false, "3"), ([true, false], false, "3"), ([false, true], false, "2"), ([false, false], true, "2")] {
        let mut base = Project::new_default();
        branches(&mut base);
        let first = connect(&mut base, 0, 40.0, None);
        let [mut ours, mut theirs] = branches(&mut base);
        let mine = connect(&mut ours, 0, 200.0, typed[0].then_some("2"));
        let other = connect(&mut theirs, 1, 200.0, typed[1].then_some("2"));
        theirs.pages[1].locked = released;
        let mut prj = open(&merged(&base, &ours, &theirs));
        let again = wires_again(&mut prj, &ours, &theirs).unwrap();
        assert_eq!(again.len(), usize::from(new == "3"), "{typed:?} {released}");
        assert_eq!([first, mine, other].map(|wire| number(&prj, wire)), ["1", "2", new], "{typed:?} {released}");
        assert_eq!(wires(&prj, &ours, &theirs).is_empty(), new == "3");
    }
}

#[test]
fn a_connection_that_goes_on_through_a_terminal_to_a_released_page_keeps_its_number() {
    for released in [false, true] {
        let mut base = Project::new_default();
        base.strips.entry("-X1".into()).or_default().same_number = true;
        let [mut ours, mut theirs] = branches(&mut base);
        connect(&mut ours, 0, 40.0, None);
        // From a coil through a terminal of the first page to a coil of the second one.
        let [a, b] = [0, 1].map(|page| place(&mut theirs, page, 300.0));
        let mut symbol = |page: usize, sym: &str, tag: &str, label: &str, pin: usize| {
            let (id, pos) = (theirs.new_id(), p(400.0, 100.0 + 40.0 * f32::from(u8::from(sym == "intr"))));
            theirs.pages[page].symbols.push(SymbolInst { id, sym: sym.into(), tag: tag.into(), label: label.into(), pos, ..Default::default() });
            theirs.symbol(sym).unwrap().pin_world(pin, pos, 0, false)
        };
        let ends = [symbol(0, "term", "-X1", "1", 0), symbol(0, "intr", "", "A", 0), symbol(1, "intr", "", "A", 0)];
        let below = theirs.symbol("term").unwrap().pin_world(1, p(400.0, 100.0), 0, false);
        let wires: Vec<u64> = [(0, a, ends[0]), (0, below, ends[1]), (1, ends[2], b)]
            .map(|(page, a, b)| {
                let id = theirs.new_id();
                theirs.pages[page].wires.push(Wire { id, a, b, ..Default::default() });
                id
            })
            .into();
        theirs.sync_device_ids();
        let (net, bridged) = (Netlist::build(&theirs, false), Netlist::build(&theirs, true));
        wirenum::renumber(&mut theirs, &net, &bridged, false);
        assert_eq!([0, 1, 2].map(|i| number(&theirs, wires[i])), ["1", "1", "1"]);
        assert_ne!(net.net_of_wire(wires[0]).unwrap().wires, net.net_of_wire(wires[1]).unwrap().wires, "two connections");
        theirs.pages[1].locked = released;
        let mut prj = open(&merged(&base, &ours, &theirs));
        let again = wires_again(&mut prj, &ours, &theirs).unwrap();
        assert_eq!(again.len(), usize::from(!released));
        let new = if released { "1" } else { "2" };
        assert_eq!([0, 1, 2].map(|i| number(&prj, wires[i])), [new; 3]);
    }
}
