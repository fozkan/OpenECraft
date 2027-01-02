use super::*;
use crate::engine::{ClientId, Op, Origin, Txn};
use crate::fsys::MemoryFs;
use crate::geom::p;
use crate::model::{Page, PageKind, SymbolInst, Wire};
use crate::storage::{join, merge::merge_files, split};
use crate::store::journal_history::{read, record_run};
use std::path::Path;

/// A project with two pages and one numbered connection, and a branch of it for each of two working copies.
fn branches() -> (Project, Project, Project) {
    let mut base = Project::new_default();
    while base.pages.len() < 2 {
        let id = base.new_id();
        base.pages.push(Page::new(id, "2", "", PageKind::Schematic));
    }
    connect(&mut base, 0, 40.0);
    number(&mut base);
    let branch = |client: u16| {
        let mut prj = base.clone();
        prj.client = client;
        prj
    };
    let (ours, theirs) = (branch(1), branch(2));
    (base, ours, theirs)
}

/// Places two coils on the page `page` and connects their first connection points; the wire.
fn connect(prj: &mut Project, page: usize, x: f32) -> u64 {
    let ends = [x, x + 60.0].map(|x| {
        let tag = prj.allocate_tag("", "K");
        let id = prj.new_id();
        let pos = p(x, 100.0);
        prj.pages[page].symbols.push(SymbolInst { id, sym: "coil".into(), pos, tag, ..Default::default() });
        prj.symbol("coil").unwrap().pin_world(0, pos, 0, false)
    });
    let id = prj.new_id();
    prj.pages[page].wires.push(Wire { id, a: ends[0], b: ends[1], ..Default::default() });
    prj.sync_device_ids();
    id
}

fn number(prj: &mut Project) {
    let (open, bridged) = (Netlist::build(prj, false), Netlist::build(prj, true));
    wirenum::renumber(prj, &open, &bridged, false);
}

fn type_number(prj: &mut Project, wire: u64, number: &str) {
    let net = Netlist::build(prj, false).net_of_wire(wire).unwrap().clone();
    wirenum::set(prj, &net, number, true);
}

fn merged(base: &Project, ours: &Project, theirs: &Project) -> Project {
    let files = [base, ours, theirs].map(|prj| split(prj).unwrap());
    let (files, conflicts) = merge_files(&files[0], &files[1], &files[2]);
    assert_eq!(conflicts, Vec::<String>::new());
    join(&files).unwrap().0
}

fn wire_clashes(base: &Project, ours: &Project, theirs: &Project) -> Vec<WireClash> {
    wires(&merged(base, ours, theirs), ours, theirs)
}

#[test]
fn a_wire_number_both_sides_give_to_a_new_connection_is_a_clash() {
    let (base, ours, theirs) = branches();
    for automatic in [[true, true], [true, false], [false, true], [false, false]] {
        let (mut ours, mut theirs) = (ours.clone(), theirs.clone());
        let ids = [(&mut ours, 0), (&mut theirs, 1)].map(|(prj, page)| {
            let wire = connect(prj, page, 200.0);
            if automatic[page] {
                number(prj);
            } else {
                type_number(prj, wire, "2");
            }
            wire
        });
        let clash = Clash { number: "2".into(), ours: vec![ids[0]], theirs: vec![ids[1]] };
        assert_eq!(wire_clashes(&base, &ours, &theirs), [WireClash { clash, automatic }]);
        // One side alone, and another number on the other side: nothing.
        assert_eq!(wire_clashes(&base, &ours, &base), []);
        type_number(&mut theirs, ids[1], "7");
        assert_eq!(wire_clashes(&base, &ours, &theirs), []);
    }
}

#[test]
fn a_connection_both_sides_number_alike_and_numbers_shared_on_purpose_are_no_clash() {
    let (base, mut ours, mut theirs) = branches();
    let wire = base.pages[0].wires[0].id;
    for prj in [&mut ours, &mut theirs] {
        type_number(prj, wire, "9");
    }
    assert_eq!(wire_clashes(&base, &ours, &theirs), []);
    // A format without a counter gives all connections of a page and colour one number.
    let (mut base, ..) = branches();
    base.wire_numbering.scheme = NumberScheme::Format;
    base.wire_numbering.format = "W".into();
    let (mut ours, mut theirs) = (Project { client: 1, ..base.clone() }, Project { client: 2, ..base.clone() });
    let ids = [(&mut ours, 0), (&mut theirs, 1)].map(|(prj, page)| {
        let wire = connect(prj, page, 200.0);
        number(prj);
        wire
    });
    assert!(merged(&base, &ours, &theirs).pages.iter().flat_map(|pg| &pg.conn_defs).filter(|c| c.number == "W").count() >= 2);
    assert_eq!(wire_clashes(&base, &ours, &theirs), []);
    // Typed by hand: the number of the format is shared too, another one is not.
    for (typed, clashes) in [("W", 0), ("77", 1)] {
        type_number(&mut ours, ids[0], typed);
        type_number(&mut theirs, ids[1], typed);
        let found = wire_clashes(&base, &ours, &theirs);
        assert_eq!(found.len(), clashes, "{typed}: {found:?}");
        assert!(found.iter().all(|c| c.clash == Clash { number: "77".into(), ours: vec![ids[0]], theirs: vec![ids[1]] } && c.automatic == [false, false]), "{found:?}");
    }
}

#[test]
fn a_page_number_both_sides_give_to_a_new_page_is_a_clash() {
    let (base, mut ours, mut theirs) = branches();
    let add = |prj: &mut Project, name: &str| {
        let id = prj.new_id();
        prj.pages.push(Page::new(id, name, "", PageKind::Schematic));
        id
    };
    let ids = [add(&mut ours, "7"), add(&mut theirs, "7")];
    add(&mut theirs, "8");
    assert_eq!(pages(&merged(&base, &ours, &theirs), &ours, &theirs), [Clash { number: "7".into(), ours: vec![ids[0]], theirs: vec![ids[1]] }]);
    // The same number in another function is another page number.
    theirs.pages.iter_mut().find(|pg| pg.id == ids[1]).unwrap().function = "A2".into();
    assert_eq!(pages(&merged(&base, &ours, &theirs), &ours, &theirs), []);
}

#[test]
fn a_page_number_that_a_renamed_level_gives_only_in_the_merge_is_a_clash() {
    use crate::structure::Aspect;
    let (mut base, ..) = branches();
    let add = |prj: &mut Project, name: &str, function: &str| {
        let id = prj.new_id();
        let mut page = Page::new(id, name, "", PageKind::Schematic);
        page.function = function.into();
        prj.pages.push(page);
        prj.normalize();
        id
    };
    let old = add(&mut base, "1", "A1");
    let (mut ours, mut theirs) = (Project { client: 1, ..base.clone() }, Project { client: 2, ..base.clone() });
    crate::ops::rename_level(&mut ours, Aspect::Function, "A1", "A2").unwrap();
    let ids = [add(&mut ours, "7", "A2"), add(&mut theirs, "7", "A1")];
    let clash = |number: &str, ours: u64, theirs: u64| Clash { number: number.into(), ours: vec![ours], theirs: vec![theirs] };
    assert_eq!(pages(&merged(&base, &ours, &theirs), &ours, &theirs), [clash("=A2/7", ids[0], ids[1])]);
    assert_eq!(pages(&merged(&base, &theirs, &ours), &theirs, &ours), [clash("=A2/7", ids[1], ids[0])]);
    // A page both have, which gets the number by the level of one side and the page name of the other.
    theirs.pages.retain(|pg| pg.id != ids[1]);
    theirs.pages.iter_mut().find(|pg| pg.id == old).unwrap().name = "7".into();
    assert_eq!(pages(&merged(&base, &ours, &theirs), &ours, &theirs), [clash("=A2/7", ids[0], old)]);
}

fn allocate(tag: &str) -> TypedOp {
    TypedOp::Allocate { group: DEVICE.into(), scope: "-K{n}".into(), value: tag.into(), before: Some(5), after: Some(6) }
}

fn device(tag: &str, before: Option<u64>, after: Option<u64>) -> TypedOp {
    TypedOp::DeviceId { tag: tag.into(), before, after }
}

#[test]
fn a_tag_is_automatic_when_its_last_holder_got_it_by_an_allocation_since_the_base() {
    let (fs, dir) = (MemoryFs::default(), Path::new("/plant"));
    let run = |command: &str, ops: Vec<TypedOp>| {
        let txn = Txn::new(ClientId(1), Origin::Cli, command, 0, ops.into_iter().map(Op::Typed).collect());
        record_run(&fs, dir, 1, "cli-a", "", &[txn], 1_796_256_000_000).unwrap();
    };
    run("place_symbol", vec![allocate("-K1"), device("-K1", None, Some(1))]);
    let base = read(&fs, dir);
    let tags = || automatic_tags(&base, &read(&fs, dir)).into_iter().collect::<Vec<_>>();
    assert!(tags().is_empty(), "the lines of the base do not count");
    run("place_symbol", vec![allocate("-K5"), device("-K5", None, Some(5))]);
    run("place_symbol", vec![device("-K6", None, Some(6))]);
    assert_eq!(tags(), ["-K5"], "a tag without the mark is typed");
    // Taken back, then typed.
    run("undo", vec![device("-K5", Some(5), None), allocate("-K5")]);
    assert!(tags().is_empty());
    run("place_symbol", vec![device("-K5", None, Some(7))]);
    assert!(tags().is_empty());
    // An automatic tag renamed away, and one given to a cable that is typed again.
    run("place_symbol", vec![allocate("-K8"), device("-K8", None, Some(8))]);
    run("rename_device", vec![TypedOp::RenameDevice { id: 8, before: "-K8".into(), after: "-K9".into() }]);
    assert!(tags().is_empty());
    let cables = |tags: &[&str]| FieldValue::cables(tags.iter().map(|tag| crate::model::Cable { tag: tag.to_string(), ..Default::default() }).collect());
    run("add_cable", vec![allocate("-W1"), TypedOp::set_field(cables(&[]), cables(&["-W1"]))]);
    assert_eq!(tags(), ["-W1"]);
    run("add_cable", vec![TypedOp::set_field(cables(&["-W1"]), cables(&["-W1", "-W2"]))]);
    assert_eq!(tags(), ["-W1"], "another cable leaves it as it is");
    run("edit", vec![TypedOp::set_field(cables(&["-W1", "-W2"]), cables(&["-W2"]))]);
    run("edit", vec![TypedOp::set_field(cables(&["-W2"]), cables(&["-W1", "-W2"]))]);
    assert!(tags().is_empty());
}

/// Every connection gets the same text, which a subcounter tells apart: where it starts again on every page, the numbers
/// the two sides give on two pages are equal on purpose.
#[test]
fn numbers_with_a_subcounter_clash_in_its_scope_only() {
    use crate::model::designation_schemes::{NumberGroup, SubCounter, SubScope};
    let (mut base, ..) = branches();
    let id = base.new_id();
    base.pages.push(Page::new(id, "3", "", PageKind::Schematic));
    base.sync_device_ids();
    for (scope, clashes) in [(SubScope::Project, 1), (SubScope::Page, 0)] {
        let sub = Some(SubCounter { scope, ..Default::default() });
        base.wire_numbering.groups = vec![NumberGroup { scheme: NumberScheme::Format, format: "N".into(), sub, ..Default::default() }];
        number(&mut base);
        let (mut ours, mut theirs) = (Project { client: 1, ..base.clone() }, Project { client: 2, ..base.clone() });
        for (prj, page) in [(&mut ours, 1), (&mut theirs, 2)] {
            connect(prj, page, 200.0);
            number(prj);
        }
        assert_eq!(wire_clashes(&base, &ours, &theirs).len(), clashes, "{scope:?}");
    }
}
