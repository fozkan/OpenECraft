use super::super::tests::{plant, section, symbol, A, A2, B};
use super::*;
use crate::branch::{Branch, Side};
use crate::forms::ReportRoot;
use crate::geom::p;
use crate::model::{CableDef, Page, PageKind, Part, TextItem, Wire};
use crate::ops::rename_device;
use std::collections::BTreeMap;

/// The plant with the section "Cabinet A" held by the branch `a`, and that branch.
fn handed_out() -> (Project, Branch) {
    let mut main = plant();
    let branch = branch(&mut main, "a", "Cabinet A").unwrap();
    (main, branch)
}

/// The branch `name` of `main` limited to `section`, held by the project.
fn branch(main: &mut Project, name: &str, section: &str) -> Result<Branch, String> {
    let limit = take(main, name, section)?;
    let mut b = Branch::fork(name, main, main.held_sections().count() as u64 * (1 << 25));
    b.base.subprojects.limit = Some(limit.clone());
    b.leave_ids(main);
    hold(&mut main.subprojects, limit);
    Ok(b)
}

/// Edits `prj` as a step of the command `edit`, held to the guard.
fn step(prj: &mut Project, edit: impl FnOnce(&mut Project)) -> Result<(), String> {
    let mut next = prj.clone();
    edit(&mut next);
    next.sync_device_ids();
    refused(prj, &next, "edit").map_or(Ok(()), Err)?;
    *prj = next;
    Ok(())
}

/// Edits the branch without the guard, for the check of its merge.
fn change(b: &mut Branch, main: &Project, edit: impl FnOnce(&mut Project)) {
    let mut head = b.head(main).unwrap();
    edit(&mut head);
    head.sync_device_ids();
    b.record(&head);
}

fn merge(b: &Branch, main: &Project) -> Result<Project, String> {
    let merged = b.merge(main, &BTreeMap::new()).map_err(|c| c.into_iter().map(|c| c.file + &c.place).collect::<Vec<_>>().join(", "))?;
    refused(main, &merged, "branch_merge").map_or(Ok(merged), Err)
}

#[track_caller]
fn names(result: Result<impl Sized, String>, what: &str) {
    let e = result.err().expect(what);
    assert!(e.contains(what), "{what}: {e}");
}

fn page(prj: &mut Project, id: u64) -> &mut Page {
    prj.pages.iter_mut().find(|p| p.id == id).unwrap()
}

#[test]
fn a_subproject_merges_back_with_only_its_section_changed() {
    let (mut main, mut b) = handed_out();
    change(&mut b, &main, |p| {
        page(p, A).description = "Motors".into();
        p.devices.get_mut("-K1").unwrap().description = "Main contactor".into();
    });
    step(&mut main, |p| page(p, B).description = "Pumps".into()).unwrap();
    let merged = merge(&b, &main).unwrap();
    assert_eq!((merged.pages[0].description.as_str(), merged.pages[2].description.as_str()), ("Motors", "Pumps"));
    assert_eq!(merged.devices["-K1"].description, "Main contactor");
    assert_eq!((&merged.pages[1..], &merged.devices["-K9"], &merged.cables), (&main.pages[1..], &main.devices["-K9"], &main.cables));
    assert!(merged.subprojects.is_empty(), "the section is given back");
}

#[test]
fn a_merge_refuses_what_is_outside_the_section() {
    type Edit = fn(&mut Project);
    let outside: [(&str, Edit); 5] = [
        ("9", |p| page(p, B).texts.push(TextItem { id: 5001, ..Default::default() })),
        ("-K9", |p| p.devices.get_mut("-K9").unwrap().description = "x".into()),
        ("parts", |p| p.parts.push(Part { number: "X1".into(), ..Default::default() })),
        ("info", |p| p.info.company = "x".into()),
        ("forms", |p| p.forms.view_defs[0].filter = String::new()),
    ];
    for (what, edit) in outside {
        let (main, mut b) = handed_out();
        let mut head = b.project().unwrap();
        names(step(&mut head, edit), what);
        change(&mut b, &main, edit);
        names(merge(&b, &main), what);
        names(merge(&b, &main), "Cabinet A");
    }
}

#[test]
fn the_project_leaves_a_held_section_as_it_is() {
    let (mut main, _) = handed_out();
    names(step(&mut main, |p| page(p, A).description = "x".into()), "Cabinet A (a)");
    names(step(&mut main, |p| page(p, A).symbols[1].pos = p_at(7.0)), "Cabinet A (a)");
    names(step(&mut main, |p| p.devices.get_mut("-K1").unwrap().description = "x".into()), "-K1");
    names(step(&mut main, |p| rename_device(p, "-K2", "-K22")), "-K2");
    names(step(&mut main, |p| p.pages.retain(|pg| pg.id != A2)), "2");
    names(step(&mut main, |p| p.cables.retain(|c| c.tag != "-W1")), "-W1");
    names(step(&mut main, |p| page(p, B).symbols[1].function_text = "x".into()), "-K1");
    names(step(&mut main, |p| p.subprojects.held.clear()), "Only making, merging");
    // Everything else goes on: other pages, a contact of a held device drawn there, the data of the whole project, and a
    // device outside keeps its name on the held pages too.
    step(&mut main, |p| page(p, B).symbols[1].pos = p_at(7.0)).unwrap();
    step(&mut main, |p| p.info.company = "x".into()).unwrap();
    step(&mut main, |p| p.pages.push(Page::new(3000, "30", "", PageKind::Schematic))).unwrap();
    step(&mut main, |p| rename_device(p, "-K9", "-K90")).unwrap();
    assert_eq!(page(&mut main, A).symbols[1].tag, "-K90");
}

fn p_at(x: f32) -> crate::geom::P {
    p(x, 7.0)
}

#[test]
fn new_objects_belong_to_the_subproject_when_its_section_selects_them() {
    let (main, mut b) = handed_out();
    let mut head = b.head(&main).unwrap();
    let (id, on_page) = (head.new_id(), head.new_id());
    let new_page = |location: &str| {
        let mut pg = Page::new(id, "3", "", PageKind::Schematic);
        pg.location = location.into();
        pg
    };
    names(step(&mut head, |p| p.pages.push(new_page("B1"))), "3");
    step(&mut head, |p| p.pages.push(new_page("A1"))).unwrap();
    step(&mut head, |p| page(p, id).symbols.push(symbol(on_page, "coil", "-K3"))).unwrap();
    step(&mut head, |p| page(p, id).description = "New".into()).unwrap();
    names(step(&mut head, |p| page(p, id).location = "B1".into()), "3");
    b.record(&head);
    let merged = merge(&b, &main).unwrap();
    assert!(merged.pages.iter().any(|p| p.id == id && p.symbols[0].tag == "-K3"));
}

/// The objects are those the section held when the branch was made: a page that leaves its filter stays the branch's.
#[test]
fn the_objects_are_fixed_when_the_branch_is_made() {
    let (mut main, mut b) = handed_out();
    let mut head = b.head(&main).unwrap();
    step(&mut head, |p| page(p, A2).location = "C1".into()).unwrap();
    step(&mut head, |p| page(p, A2).description = "Moved".into()).unwrap();
    b.record(&head);
    // The definition changes or goes meanwhile: neither what is held nor what may merge changes.
    step(&mut main, |p| p.forms.view_defs[0].filter = "page.location = \"B1\"".into()).unwrap();
    names(step(&mut main, |p| page(p, A).description = "x".into()), "Cabinet A (a)");
    step(&mut main, |p| page(p, B).description = "Pumps".into()).unwrap();
    step(&mut main, |p| p.forms.view_defs.clear()).unwrap();
    let merged = merge(&b, &main).unwrap();
    assert_eq!((merged.pages[1].description.as_str(), merged.pages[2].description.as_str()), ("Moved", "Pumps"));
    assert!(merged.forms.view_defs.is_empty());
}

/// What is made on a page of the subproject stays its own when the page leaves the filter: what every step allowed merges.
#[test]
fn new_objects_stay_inside_when_their_page_leaves_the_filter() {
    let (main, mut b) = handed_out();
    let mut head = b.head(&main).unwrap();
    let (coil, contact, cable) = (head.new_id(), head.new_id(), head.new_id());
    step(&mut head, |p| page(p, A2).symbols.push(symbol(coil, "coil", "-K3"))).unwrap();
    step(&mut head, |p| page(p, A2).location = "C1".into()).unwrap();
    step(&mut head, |p| rename_device(p, "-K3", "-K4")).unwrap();
    step(&mut head, |p| page(p, A).symbols.push(symbol(contact, "no", "-K4"))).unwrap();
    step(&mut head, |p| page(p, A2).cable_defs.push(CableDef { id: cable, cable: "-W4".into(), ..Default::default() })).unwrap();
    names(step(&mut head, |p| page(p, A2).symbols.push(symbol(9000, "no", "-K9"))), "-K9");
    b.record(&head);
    let merged = merge(&b, &main).unwrap();
    assert_eq!((merged.pages[1].symbols[0].tag.as_str(), merged.pages[1].cable_defs[0].cable.as_str()), ("-K4", "-W4"));
}

/// Only the project tells which sections are held: a branch made meanwhile goes on after the release there.
#[test]
fn a_branch_made_while_a_section_is_held_has_no_record_of_it() {
    let (main, _) = handed_out();
    let mut whole = Branch::fork("w", &main, 1 << 30);
    let mut head = whole.head(&main).unwrap();
    assert_eq!(head.held_sections().count(), 0);
    step(&mut head, |p| page(p, A).description = "x".into()).unwrap();
    whole.record(&head);
    names(merge(&whole, &main), "Cabinet A (a)");
    let mut released = main.clone();
    release(&mut released.subprojects, "a");
    assert_eq!(merge(&whole, &released).unwrap().pages[0].description, "x");
}

#[test]
fn tags_renamed_and_given_on_both_sides() {
    // A rename in the subproject reaches the contact outside.
    let (mut main, mut b) = handed_out();
    let mut head = b.head(&main).unwrap();
    step(&mut head, |p| rename_device(p, "-K1", "-K5")).unwrap();
    // The next number: the counter is data of the project, but no reason to refuse.
    step(&mut head, |p| {
        let tag = p.next_tag("", "K");
        p.numbering.set_counter("device", "K", Some(50));
        let id = p.new_id();
        page(p, A).symbols.push(symbol(id, "coil", &tag));
    }).unwrap();
    b.record(&head);
    let given = page(&mut head, A).symbols.last().unwrap().tag.clone();
    let merged = merge(&b, &main).unwrap();
    assert_eq!((merged.pages[0].symbols[0].tag.as_str(), merged.pages[2].symbols[1].tag.as_str()), ("-K5", "-K5"));
    assert_eq!(merged.numbering, main.numbering, "the counters stay the project's");
    assert_ne!(merged.next_tag("", "K"), given, "and go on past what the subproject gave");
    // The project gave the same tag to a device of its own meanwhile.
    step(&mut main, |p| {
        let id = p.new_id();
        page(p, B).symbols.push(symbol(id, "coil", &given));
    }).unwrap();
    names(merge(&b, &main), &given);
}

#[test]
fn connections_across_the_border_are_drawn_on_both_sides() {
    let (mut main, mut b) = handed_out();
    // A wire to the contact of the outside device -K9 on the page of the section, and one to the contact of -K1 on page 9.
    change(&mut b, &main, |p| page(p, A).wires.push(Wire { id: 5001, ..Default::default() }));
    step(&mut main, |p| page(p, B).wires.push(Wire { id: 3001, ..Default::default() })).unwrap();
    let merged = merge(&b, &main).unwrap();
    assert_eq!((merged.pages[0].wires.len(), merged.pages[2].wires.len()), (1, 1));
    names(step(&mut b.project().unwrap(), |p| page(p, B).wires.push(Wire { id: 5002, ..Default::default() })), "9");
    names(step(&mut main, |p| page(p, A).wires.push(Wire { id: 3002, ..Default::default() })), "Cabinet A (a)");
}

#[test]
fn sections_that_share_an_object_are_not_held_twice() {
    let (mut main, _) = handed_out();
    main.forms.view_defs.push(section("K1", ReportRoot::Device, "device.tag = \"-K1\""));
    main.forms.view_defs.push(section("B1", ReportRoot::Page, "page.location = \"B1\""));
    main.forms.view_defs.push(section("None", ReportRoot::Page, "page.location = \"Z\""));
    names(branch(&mut main, "k", "K1"), "-K1");
    names(branch(&mut main, "n", "None"), "None");
    names(branch(&mut main, "n", "Gone"), "Gone");
    // Two apart are held beside each other, and each merges.
    let mut b1 = branch(&mut main, "b", "B1").unwrap();
    change(&mut b1, &main, |p| page(p, B).description = "Pumps".into());
    let merged = merge(&b1, &main).unwrap();
    assert_eq!(merged.pages[2].description, "Pumps");
    assert_eq!(merged.held_sections().map(|h| h.branch.as_str()).collect::<Vec<_>>(), ["a"]);
}

#[test]
fn a_released_section_is_the_projects_again_and_its_branch_still_merges() {
    let (mut main, mut b) = handed_out();
    change(&mut b, &main, |p| page(p, A).description = "Branch".into());
    release(&mut main.subprojects, "a");
    step(&mut main, |p| page(p, A2).description = "Main".into()).unwrap();
    let merged = merge(&b, &main).unwrap();
    assert_eq!((merged.pages[0].description.as_str(), merged.pages[1].description.as_str()), ("Branch", "Main"));
    // A value both changed is a conflict, as with every branch.
    step(&mut main, |p| page(p, A).description = "Main".into()).unwrap();
    let conflicts = b.merge(&main, &BTreeMap::new()).unwrap_err();
    let take: BTreeMap<_, _> = conflicts.into_iter().map(|c| (c.file, Side::Theirs)).collect();
    assert_eq!(b.merge(&main, &take).unwrap().pages[0].description, "Branch");
    // Held by another branch since: its merge is refused.
    branch(&mut main, "c", "Cabinet A").unwrap();
    let merged = b.merge(&main, &take).unwrap();
    assert!(refused(&main, &merged, "branch_merge").unwrap().contains("Cabinet A (c)"));
}

/// Another branch that changed the held section does not merge past the one that holds it.
#[test]
fn a_whole_branch_does_not_change_a_held_section() {
    let mut main = plant();
    let mut whole = Branch::fork("w", &main, 0);
    let limit = take(&main, "a", "Cabinet A").unwrap();
    hold(&mut main.subprojects, limit);
    change(&mut whole, &main, |p| page(p, A).description = "x".into());
    names(merge(&whole, &main), "Cabinet A (a)");
    change(&mut whole, &main, |p| {
        page(p, A).description = String::new();
        page(p, B).description = "x".into();
    });
    assert_eq!(merge(&whole, &main).unwrap().held_sections().count(), 1);
}

#[test]
fn a_copy_with_an_id_of_its_own_holds_nothing() {
    let (mut main, b) = handed_out();
    let mut head = b.project().unwrap();
    (main.info.id, head.info.id) = ("copy".into(), "copy".into());
    step(&mut main, |p| page(p, A).description = "x".into()).unwrap();
    step(&mut head, |p| page(p, B).description = "x".into()).unwrap();
}

/// The branch `b` after it took over `main`, with the side `side` in every file with conflicts, and the conflicts.
fn updated(b: &Branch, main: &mut Project, side: Side) -> (Branch, Vec<String>) {
    let above = b.ids_end();
    let (next, places) = match b.update(main, &BTreeMap::new(), above) {
        Ok(next) => (next, Vec::new()),
        Err(list) => {
            let take = list.iter().map(|c| (c.file.clone(), side)).collect();
            (b.update(main, &take, above).unwrap(), list.into_iter().map(|c| c.place).collect())
        }
    };
    let next = next.expect("the project changed");
    next.leave_ids(main);
    (next, places)
}

fn nothing_new(b: &Branch, main: &Project) -> bool {
    b.update(main, &BTreeMap::new(), 0).unwrap().is_none()
}

#[test]
fn an_update_takes_what_is_outside_and_the_merge_brings_the_section_alone() {
    let (mut main, mut b) = handed_out();
    assert!(nothing_new(&b, &main), "the hold is no change");
    change(&mut b, &main, |p| page(p, A).description = "Motors".into());
    assert!(nothing_new(&b, &main), "a change of the branch is none of the project");
    step(&mut main, |p| page(p, B).description = "Pumps".into()).unwrap();
    step(&mut main, |p| p.info.company = "x".into()).unwrap();
    step(&mut main, |p| rename_device(p, "-K9", "-K90")).unwrap();
    let (b, conflicts) = updated(&b, &mut main, Side::Ours);
    assert!(conflicts.is_empty(), "{conflicts:?}");
    let head = b.project().unwrap();
    assert_eq!((head.pages[0].description.as_str(), head.pages[0].symbols[1].tag.as_str()), ("Motors", "-K90"));
    assert_eq!((&head.pages[1..], &head.devices, &head.info), (&main.pages[1..], &main.devices, &main.info));
    assert_eq!(b.changes().unwrap().len(), 1, "the review shows the branch's own change alone: {:?}", b.changes());
    assert!(nothing_new(&b, &main));
    // Another round, then the merge.
    step(&mut main, |p| page(p, B).description = "Pumps 2".into()).unwrap();
    let (mut b, _) = updated(&b, &mut main, Side::Ours);
    names(step(&mut b.project().unwrap(), |p| page(p, B).description = "x".into()), "9");
    change(&mut b, &main, |p| page(p, A2).description = "Lights".into());
    let merged = merge(&b, &main).unwrap();
    let found: Vec<&str> = merged.pages.iter().map(|p| p.description.as_str()).collect();
    assert_eq!(found, ["Motors", "Lights", "Pumps 2"]);
    assert_eq!((&merged.info, merged.subprojects.is_empty()), (&main.info, true));
}

/// A section the project took back: the value both changed is decided once.
#[test]
fn a_conflict_decided_in_an_update_does_not_come_back() {
    for (side, kept) in [(Side::Ours, "Main"), (Side::Theirs, "Branch")] {
        let (mut main, mut b) = handed_out();
        change(&mut b, &main, |p| page(p, A).description = "Branch".into());
        release(&mut main.subprojects, "a");
        // Another branch held it since, and is merged.
        let mut other = branch(&mut main, "c", "Cabinet A").unwrap();
        change(&mut other, &main, |p| {
            page(p, A).description = "Main".into();
            page(p, A).symbols[2].pos = p_at(9.0);
        });
        let mut main = merge(&other, &main).unwrap();
        let (b, conflicts) = updated(&b, &mut main, side);
        assert_eq!(conflicts.len(), 1, "{conflicts:?}");
        let head = b.project().unwrap();
        assert_eq!((head.pages[0].description.as_str(), head.pages[0].symbols[2].pos), (kept, p_at(9.0)));
        assert!(nothing_new(&b, &main));
        assert_eq!(merge(&b, &main).unwrap().pages[0].description, kept);
    }
}

/// What the project adds to a section, or moves into it, is not held for the branch: it stays the project's.
#[test]
fn what_the_section_selects_since_is_not_the_branchs() {
    let (mut main, mut b) = handed_out();
    let mut own = 0;
    change(&mut b, &main, |p| {
        let mut new = Page::new(p.new_id(), "3", "", PageKind::Schematic);
        new.location = "A1".into();
        (own, new.symbols) = (new.id, vec![symbol(p.new_id(), "coil", "-K3")]);
        p.pages.push(new);
    });
    step(&mut main, |p| page(p, B).location = "A1".into()).unwrap();
    step(&mut main, |p| {
        let mut new = Page::new(3000, "30", "", PageKind::Schematic);
        new.location = "A1".into();
        new.symbols.push(symbol(3001, "coil", "-K30"));
        p.pages.push(new);
    }).unwrap();
    let (mut b, _) = updated(&b, &mut main, Side::Ours);
    let mut head = b.head(&main).unwrap();
    for id in [B, 3000] {
        names(step(&mut head, |p| page(p, id).description = "x".into()), "Cabinet A");
    }
    names(step(&mut head, |p| p.devices.entry("-K30".into()).or_default().description = "x".into()), "-K30");
    let shown = read_only(&head);
    assert_eq!([A, own, B, 3000].map(|id| shown.page(id).is_some()), [false, false, true, true]);
    step(&mut head, |p| page(p, A).description = "Motors".into()).unwrap();
    step(&mut head, |p| page(p, own).description = "Own".into()).unwrap();
    b.record(&head);
    // The filter changes and goes: what the branch has stays its own, and new objects go on its pages.
    step(&mut main, |p| p.forms.view_defs[0].filter = "page.location = \"C1\"".into()).unwrap();
    let (b, _) = updated(&b, &mut main, Side::Ours);
    step(&mut main, |p| p.forms.view_defs.clear()).unwrap();
    let (mut b, _) = updated(&b, &mut main, Side::Ours);
    let mut head = b.head(&main).unwrap();
    let id = head.new_id();
    step(&mut head, |p| page(p, own).symbols.push(symbol(id, "coil", "-K4"))).unwrap();
    names(step(&mut head, |p| page(p, B).description = "x".into()), "9");
    b.record(&head);
    let merged = merge(&b, &main).unwrap();
    let there = merged.pages.iter().find(|p| p.id == own).unwrap();
    assert_eq!((there.description.as_str(), there.symbols.len(), merged.pages[0].description.as_str()), ("Own", 2, "Motors"));
}

#[test]
fn objects_deleted_on_one_side_of_an_update() {
    // Outside, and on the branch.
    let (mut main, mut b) = handed_out();
    change(&mut b, &main, |p| p.pages.retain(|pg| pg.id != A2));
    step(&mut main, |p| p.pages.push(Page::new(3000, "30", "", PageKind::Schematic))).unwrap();
    let (mut b, _) = updated(&b, &mut main, Side::Ours);
    step(&mut main, |p| p.pages.retain(|pg| pg.id != 3000)).unwrap();
    change(&mut b, &main, |p| page(p, A).description = "Motors".into());
    let (b, conflicts) = updated(&b, &mut main, Side::Ours);
    let ids = |p: &Project| p.pages.iter().map(|p| p.id).collect::<Vec<_>>();
    assert_eq!((ids(&b.project().unwrap()), conflicts.len()), (vec![A, B], 0));
    assert_eq!(ids(&merge(&b, &main).unwrap()), [A, B]);
    // In the section taken back: deleted there and changed here is a conflict.
    for (side, kept) in [(Side::Ours, false), (Side::Theirs, true)] {
        let (mut main, mut b) = handed_out();
        change(&mut b, &main, |p| page(p, A2).description = "Branch".into());
        release(&mut main.subprojects, "a");
        step(&mut main, |p| p.pages.retain(|pg| pg.id != A2)).unwrap();
        let (b, conflicts) = updated(&b, &mut main, side);
        assert!(conflicts.iter().any(|c| c == "modify/delete"), "{conflicts:?}");
        assert!(nothing_new(&b, &main));
        assert_eq!(ids(&b.project().unwrap()).contains(&A2), kept);
        assert_eq!(ids(&merge(&b, &main).unwrap()).contains(&A2), kept);
    }
}

/// The next tag of the counter goes to a device on both sides: the update names it, and goes on once one is renamed.
#[test]
fn a_tag_given_on_both_sides_stops_the_update_until_one_is_renamed() {
    let (mut main, mut b) = handed_out();
    let add = |p: &mut Project, on: u64| {
        let (id, tag) = (p.new_id(), p.next_tag("", "K"));
        page(p, on).symbols.push(symbol(id, "coil", &tag));
        tag
    };
    let mut given = String::new();
    change(&mut b, &main, |p| given = add(p, A));
    step(&mut main, |p| assert_eq!(add(p, B), given)).unwrap();
    let refused = b.update(&main, &BTreeMap::new(), 0).unwrap_err();
    assert!(refused.iter().any(|c| c.file.is_empty() && c.place.contains(&given)), "{refused:?}");
    change(&mut b, &main, |p| rename_device(p, &given, "-K77"));
    let (mut b, _) = updated(&b, &mut main, Side::Ours);
    change(&mut b, &main, |p| assert!(![given.as_str(), "-K77"].contains(&add(p, A).as_str()), "the counter goes on past both"));
    let merged = merge(&b, &main).unwrap();
    assert!(["-K77", given.as_str()].iter().all(|tag| merged.names.contains_key(*tag)));
}

#[test]
fn only_an_update_brings_what_is_outside_and_what_the_project_protected() {
    let (mut main, mut b) = handed_out();
    change(&mut b, &main, |p| page(p, A).description = "Motors".into());
    page(&mut main, B).description = "Pumps".into();
    main.protection.objects.insert(B, Default::default());
    main.info.id = "other".into();
    let head = b.project().unwrap();
    let (b, _) = updated(&b, &mut main, Side::Ours);
    let after = b.project().unwrap();
    assert!(refused(&head, &after, "edit").is_some());
    assert_eq!(refused(&head, &after, BRANCH_UPDATE), None);
    assert_eq!(crate::model::protection::refused(&head, &after, BRANCH_UPDATE), None);
    assert!(after.branch_limit().is_some(), "limited under the new id of the project too");
}
