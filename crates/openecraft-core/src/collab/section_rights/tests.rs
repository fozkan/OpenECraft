use super::*;
use crate::collab::{merge, Grant, Owned, Subject};
use crate::geom::p;
use crate::model::prop_value::PropValue;
use crate::model::properties::PropId;
use crate::forms::{ReportRoot, ViewDef};
use crate::model::panel::{Enclosure, PanelItem};
use crate::model::wiring::WiringMark;
use crate::model::{CableDef, DeviceData, PageKind, TextItem};
use openecraft_parts::access::Entry;

pub(super) const A: u64 = 1;
pub(super) const A2: u64 = 2;
pub(super) const B: u64 = 9;

pub(super) fn symbol(id: u64, sym: &str, tag: &str) -> SymbolInst {
    SymbolInst { id, sym: sym.into(), tag: tag.into(), pos: p(id as f32 * 5.0, 50.0), ..Default::default() }
}

/// Two pages in cabinet A1 and one in B1. `-K1` has its coil on page 1 and a contact on page 9, `-K9` the other way
/// round; `-K2` is on page 1 alone. The cables `-W1` and `-W9` are on the pages 1 and 9.
pub(super) fn plant() -> Project {
    let mut prj = Project::default();
    prj.pages.clear();
    for (id, location) in [(A, "A1"), (A2, "A1"), (B, "B1")] {
        let mut page = Page::new(id, &id.to_string(), "", PageKind::Schematic);
        page.location = location.into();
        prj.pages.push(page);
    }
    prj.pages[0].symbols = vec![symbol(11, "coil", "-K1"), symbol(12, "no", "-K9"), symbol(13, "coil", "-K2")];
    prj.pages[2].symbols = vec![symbol(91, "coil", "-K9"), symbol(92, "no", "-K1")];
    for (page, id, tag) in [(0, 14, "-W1"), (2, 94, "-W9")] {
        prj.pages[page].cable_defs.push(CableDef { id, cable: tag.into(), ..Default::default() });
        prj.cables.push(Cable { id: id + 100, tag: tag.into(), ..Default::default() });
    }
    for tag in ["-K1", "-K2", "-K9"] {
        prj.devices.insert(tag.into(), DeviceData { description: "as built".into(), ..Default::default() });
    }
    prj.forms.view_defs = vec![section("Cabinet A", ReportRoot::Page, "page.location = \"A1\"")];
    prj.next_id = 1000;
    prj.normalize();
    prj
}

pub(super) fn section(name: &str, root: ReportRoot, filter: &str) -> ViewDef {
    ViewDef { name: name.into(), root, filter: filter.into(), working_section: true, ..Default::default() }
}

fn entry(scope: &str, rights: &[ProjectRight]) -> Entry<ProjectRight> {
    Entry { scope: scope.into(), rights: rights.iter().copied().collect(), deny: false }
}

const EDIT: [ProjectRight; 2] = [ProjectRight::EditPages, ProjectRight::EditProject];

fn rights(entries: &[Entry<ProjectRight>]) -> SectionRights {
    SectionRights::of(&Access { entries: entries.to_vec() }, "Plant").expect("a grant on a section")
}

/// Both edit rights on the section `name`.
fn on(name: &str) -> SectionRights {
    rights(&[entry("Plant", &[ProjectRight::View]), entry(&format!("Plant/{name}"), &EDIT)])
}

/// Judges what `edit` makes of `prj`, merged as the server merges a save.
fn judge(rights: &SectionRights, prj: &Project, edit: impl FnOnce(&mut Project)) -> Result<Project, String> {
    let mut mine = prj.clone();
    edit(&mut mine);
    mine.sync_device_ids();
    let mut merged = merge(prj, &mine, &Owned::all_but(&mine, &[]));
    rights.admit(prj, &mut merged).map(|()| merged)
}

fn allowed(prj: &Project, edit: impl FnOnce(&mut Project)) -> Project {
    judge(&on("Cabinet A"), prj, edit).unwrap()
}

/// The change is refused; the reason names `what`.
#[track_caller]
fn refused(rights: &SectionRights, prj: &Project, what: &str, edit: impl FnOnce(&mut Project)) {
    let reason = judge(rights, prj, edit).expect_err(what);
    assert!(reason.contains(what), "{what}: {reason}");
}

#[test]
fn the_objects_of_a_section_are_edited_as_by_everybody() {
    let prj = plant();
    allowed(&prj, |_| {});
    allowed(&prj, |p| {
        p.pages[0].description = "Motors".into();
        p.pages[0].texts.push(TextItem { id: 2001, ..Default::default() });
        p.pages[0].symbols[0].pos.x += 10.0;
        p.devices.get_mut("-K1").unwrap().description = "Main contactor".into();
        p.cables.iter_mut().find(|c| c.tag == "-W1").unwrap().length = 7.0;
        p.strips.insert("-K1".into(), Default::default());
    });
    // New objects on a page of the section, a new page in it.
    allowed(&prj, |p| {
        p.pages[1].symbols.push(symbol(2002, "coil", "-K3"));
        p.devices.insert("-K3".into(), DeviceData { description: "new".into(), ..Default::default() });
        p.pages[1].cable_defs.push(CableDef { id: 2003, cable: "-W3".into(), ..Default::default() });
        p.cables.push(Cable { id: 2004, tag: "-W3".into(), ..Default::default() });
        let mut page = Page::new(2005, "3", "", PageKind::Schematic);
        page.location = "A1".into();
        page.symbols.push(symbol(2006, "coil", "-K4"));
        p.pages.push(page);
    });
    // A device renamed with its contact on a page outside, one deleted with its data, a page deleted.
    let renamed = allowed(&prj, |p| crate::ops::rename_device(p, "-K1", "-K5"));
    assert_eq!((renamed.pages[2].symbols[1].tag.as_str(), renamed.device_id("-K5")), ("-K5", prj.device_id("-K1")));
    allowed(&prj, |p| {
        p.pages[0].symbols.retain(|s| s.tag != "-K2");
        p.devices.remove("-K2");
        p.pages.remove(1);
    });
}

#[test]
fn objects_outside_are_refused() {
    let (prj, me) = (plant(), on("Cabinet A"));
    refused(&me, &prj, "+B1", |p| p.pages[2].description = "mine".into());
    refused(&me, &prj, "+B1", |p| p.pages[2].texts.push(TextItem { id: 2001, ..Default::default() }));
    refused(&me, &prj, "-W9", |p| _ = p.pages[2].cable_defs.pop());
    refused(&me, &prj, "-K9", |p| p.devices.get_mut("-K9").unwrap().description = "mine".into());
    refused(&me, &prj, "-K9", |p| _ = p.devices.remove("-K9"));
    refused(&me, &prj, "-K9", |p| _ = p.strips.insert("-K9".into(), Default::default()));
    refused(&me, &prj, "-W9", |p| p.cables.iter_mut().find(|c| c.tag == "-W9").unwrap().length = 7.0);
    refused(&me, &prj, "-W9", |p| p.cables.retain(|c| c.tag != "-W9"));
    refused(&me, &prj, "+B1", |p| _ = p.pages.remove(2));
    // One change outside refuses the save, whatever else is in it.
    refused(&me, &prj, "+B1", |p| {
        p.pages[0].description = "mine".into();
        p.pages[2].description = "mine".into();
    });
}

#[test]
fn nothing_is_moved_into_or_out_of_the_section() {
    let (prj, me) = (plant(), on("Cabinet A"));
    refused(&me, &prj, "+B1", |p| p.pages[2].location = "A1".into());
    refused(&me, &prj, "+A1/1", |p| p.pages[0].location = "B1".into());
    let elsewhere = |p: &mut Project| {
        let mut page = Page::new(2001, "7", "", PageKind::Schematic);
        page.location = "B1".into();
        p.pages.push(page);
    };
    refused(&me, &prj, "+B1/7", elsewhere);
    // An item taken to another page, both ways.
    refused(&me, &prj, "-K2", |p| {
        let s = p.pages[0].symbols.pop().unwrap();
        p.pages[2].symbols.push(s);
    });
    refused(&me, &prj, "-K9", |p| {
        let s = p.pages[2].symbols.remove(0);
        p.pages[0].symbols.push(s);
    });
    // Between two sections that are both granted an object may go.
    let mut two = prj.clone();
    two.forms.view_defs.push(section("Cabinet B", ReportRoot::Page, "page.location = \"B1\""));
    let both = rights(&[entry("Plant/Cabinet A", &EDIT), entry("Plant/Cabinet B", &EDIT)]);
    judge(&both, &two, |p| p.pages[0].location = "B1".into()).unwrap();
    refused(&me, &two, "+A1/1", |p| p.pages[0].location = "B1".into());
}

#[test]
fn what_crosses_the_border_stays_with_its_device_or_cable() {
    let (prj, me) = (plant(), on("Cabinet A"));
    // The contact of a device outside is drawn on this page: its place is the page's, the device is not.
    allowed(&prj, |p| p.pages[0].symbols[1].pos.x += 10.0);
    refused(&me, &prj, "-K9", |p| p.pages[0].symbols[1].set_tag("-K2"));
    refused(&me, &prj, "-K9", |p| _ = p.pages[0].symbols.remove(1));
    refused(&me, &prj, "-K9", |p| p.pages[1].symbols.push(symbol(2001, "no", "-K9")));
    refused(&me, &prj, "-K9", |p| {
        p.pages[0].symbols[2].set_tag("-K9");
        p.devices.remove("-K2");
    });
    refused(&me, &prj, "-W9", |p| p.pages[1].cable_defs.push(CableDef { id: 2001, cable: "-W9".into(), ..Default::default() }));
    refused(&me, &prj, "-K9", |p| {
        let mut page = Page::new(2001, "3", "", PageKind::Schematic);
        page.location = "A1".into();
        page.symbols.push(symbol(2002, "no", "-K9"));
        p.pages.push(page);
    });
    // Drawn as a coil it would be the main function: the device would come into the section.
    refused(&me, &prj, "-K9", |p| p.pages[0].symbols[1].sym = "coil".into());
    // The contact of a device of the section on a page outside: its texts, not its place.
    allowed(&prj, |p| p.pages[2].symbols[1].function_text = "Motor on".into());
    refused(&me, &prj, "+B1", |p| p.pages[2].symbols[1].pos.x += 10.0);
    refused(&me, &prj, "+B1", |p| p.pages[2].symbols[1].sym = "nc".into());
    refused(&me, &prj, "+B1", |p| _ = p.pages[2].symbols.pop());
    // Without its coil the device would be one of the page outside; with its data left, one of no page.
    refused(&me, &prj, "-K1", |p| _ = p.pages[0].symbols.remove(0));
    refused(&me, &prj, "-K2", |p| _ = p.pages[0].symbols.remove(2));
}

#[test]
fn a_device_of_no_page_is_not_taken_by_placing_it() {
    let mut prj = plant();
    prj.devices.insert("-K50".into(), DeviceData { description: "planned".into(), ..Default::default() });
    prj.sync_device_ids();
    refused(&on("Cabinet A"), &prj, "-K50", |p| p.pages[0].symbols.push(symbol(2001, "coil", "-K50")));
    refused(&on("Cabinet A"), &prj, "-K50", |p| p.devices.get_mut("-K50").unwrap().description = "mine".into());
}

#[test]
fn data_of_the_whole_project_and_the_sections_are_refused() {
    let (prj, me) = (plant(), on("Cabinet A"));
    refused(&me, &prj, "info", |p| p.info.name = "mine".into());
    refused(&me, &prj, "parts", |p| p.parts.push(Default::default()));
    refused(&me, &prj, "wire_colors", |p| p.wire_colors = !p.wire_colors);
    refused(&me, &prj, "layout", |p| p.layout.enclosures.push(Default::default()));
    refused(&me, &prj, "forms", |p| p.forms.view_defs.push(ViewDef { name: "list".into(), ..Default::default() }));
    refused(&me, &prj, "pages", |p| p.pages.swap(0, 1));
    refused(&me, &prj, "structures", |p| {
        let s = &mut p.structures.segments[0];
        (s.defined, s.description) = (true, "mine".into());
    });
    // The filter, the name and a further section, alone or with the page it opens.
    let sections = "Working sections are changed only";
    refused(&me, &prj, sections, |p| p.forms.view_defs[0].filter.clear());
    refused(&me, &prj, sections, |p| {
        p.forms.view_defs[0].filter.clear();
        p.pages[2].description = "mine".into();
    });
    refused(&me, &prj, sections, |p| p.forms.view_defs[0].name = "Other".into());
    refused(&me, &prj, sections, |p| p.forms.view_defs[0].working_section = false);
    refused(&me, &prj, sections, |p| p.forms.view_defs.insert(0, section("Cabinet A", ReportRoot::Page, "")));
    // Review records need the right on the project.
    refused(&me, &prj, "Save reviews", |p| p.inspection.header.rev = 1);
    let reviewer = rights(&[entry("Plant", &[ProjectRight::Review]), entry("Plant/Cabinet A", &EDIT)]);
    judge(&reviewer, &prj, |p| p.inspection.header.rev = 1).unwrap();
}

/// The editor adds a cable gland with a new cable, in the layout of the whole project.
#[test]
fn the_glands_added_for_the_cables_of_the_section_are_allowed() {
    use crate::model::panel::Face;
    let (mut prj, me) = (plant(), on("Cabinet A"));
    prj.layout.enclosures.push(Enclosure { id: 500, ..Default::default() });
    let part = glands::gland_for(&prj, 10.0).unwrap();
    let add = |p: &mut Project, count: usize| (0..count).for_each(|_| _ = glands::put_into(p, 0, &part, Face::Bottom).unwrap());
    let after = allowed(&prj, |p| add(p, 1));
    assert_eq!(after.layout.enclosures[0].items.len(), 1);
    allowed(&prj, |p| add(p, 2));
    refused(&me, &prj, "layout", |p| add(p, 3));
    // Nothing else of the layout, not even beside them.
    refused(&me, &after, "layout", |p| p.layout.enclosures[0].items.clear());
    refused(&me, &after, "layout", |p| p.layout.enclosures[0].items[0].x += 5.0);
    refused(&me, &prj, "layout", |p| {
        add(p, 1);
        p.layout.enclosures[0].width += 100.0;
    });
    refused(&me, &prj, "layout", |p| {
        add(p, 1);
        p.layout.enclosures[0].items[0].w = 1.0;
    });
    prj.layout.auto_glands = false;
    refused(&me, &prj, "layout", |p| add(p, 1));
}

#[test]
fn a_section_that_is_gone_or_fails_allows_nothing() {
    let prj = plant();
    refused(&on("Cabinet C"), &prj, "Cabinet C", |p| p.pages[0].description = "mine".into());
    assert!(on("Cabinet C").may_lock(&prj, Target::Page(A)).is_err());
    assert!(on("Cabinet C").may_lock(&prj, Target::Project).is_err());
    let mut broken = prj.clone();
    broken.forms.view_defs[0].filter = "page.no_such_property = \"A1\"".into();
    refused(&on("Cabinet A"), &broken, "no_such_property", |p| p.pages[0].description = "mine".into());
    assert!(on("Cabinet A").may_lock(&broken, Target::Page(A)).is_err());
    // A view of the name that is no working section is none.
    let mut view = prj.clone();
    view.forms.view_defs[0].working_section = false;
    refused(&on("Cabinet A"), &view, "+A1/1", |p| p.pages[0].description = "mine".into());
}

#[test]
fn sections_of_devices_and_cables_leave_the_pages_alone() {
    let mut prj = plant();
    prj.forms.view_defs.push(section("Main", ReportRoot::Device, "device.tag = \"-K1\""));
    prj.forms.view_defs.push(section("Trunk", ReportRoot::Cable, "cable.tag = \"-W9\""));
    let main = on("Main");
    judge(&main, &prj, |p| {
        p.devices.get_mut("-K1").unwrap().description = "mine".into();
        p.pages[0].symbols[0].function_text = "Motor on".into();
    })
    .unwrap();
    refused(&main, &prj, "+A1/1", |p| p.pages[0].symbols[0].pos.x += 10.0);
    refused(&main, &prj, "+A1/1", |p| p.pages[0].description = "mine".into());
    refused(&main, &prj, "-K2", |p| p.devices.get_mut("-K2").unwrap().description = "mine".into());
    refused(&main, &prj, "-K7", |p| crate::ops::rename_device(p, "-K1", "-K7"));
    let trunk = on("Trunk");
    judge(&trunk, &prj, |p| p.cables.iter_mut().find(|c| c.tag == "-W9").unwrap().length = 7.0).unwrap();
    refused(&trunk, &prj, "-W1", |p| p.cables.iter_mut().find(|c| c.tag == "-W1").unwrap().length = 7.0);
    refused(&trunk, &prj, "(Trunk)", |p| _ = p.pages[2].cable_defs.pop());
    // A page is locked for what is on it.
    assert!(main.may_lock(&prj, Target::Page(A)).is_ok() && main.may_lock(&prj, Target::Page(A2)).is_err());
    assert!(trunk.may_lock(&prj, Target::Page(B)).is_ok() && trunk.may_lock(&prj, Target::Page(A)).is_err());
}

#[test]
fn a_right_on_the_whole_project_does_not_widen_the_one_on_a_section() {
    let prj = plant();
    // All pages, the data of the section only: a page is not taken into the section to reach its devices.
    let pages = rights(&[entry("Plant", &[ProjectRight::EditPages]), entry("Plant/Cabinet A", &[ProjectRight::EditProject])]);
    judge(&pages, &prj, |p| p.pages[2].description = "mine".into()).unwrap();
    refused(&pages, &prj, "+B1", |p| p.pages[2].location = "A1".into());
    refused(&pages, &prj, "-K9", |p| p.devices.get_mut("-K9").unwrap().description = "mine".into());
    // All data, the pages of the section only: the filter stays.
    let data = rights(&[entry("Plant", &[ProjectRight::EditProject]), entry("Plant/Cabinet A", &[ProjectRight::EditPages])]);
    judge(&data, &prj, |p| p.info.name = "mine".into()).unwrap();
    refused(&data, &prj, "Working sections", |p| p.forms.view_defs[0].filter.clear());
    refused(&data, &prj, "+B1", |p| p.pages[2].description = "mine".into());
    // One right of the two on the section, none of the other.
    let drawing = rights(&[entry("Plant/Cabinet A", &[ProjectRight::EditPages])]);
    judge(&drawing, &prj, |p| p.pages[0].description = "mine".into()).unwrap();
    refused(&drawing, &prj, "Edit project data", |p| p.devices.get_mut("-K1").unwrap().description = "mine".into());
    assert!(drawing.reaches(ProjectRight::EditPages) && !drawing.reaches(ProjectRight::EditProject) && !drawing.reaches(ProjectRight::View));
}

/// `-K9` has property values but no data row: the symbols, the name and the id are all there is to see of it.
#[test]
fn a_device_is_not_taken_into_the_section_under_another_tag() {
    let mut prj = plant();
    ["-K1", "-K9"].iter().for_each(|t| _ = prj.devices.remove(*t));
    let id = |tag: &str| prj.device_id(tag).unwrap();
    let mixed = rights(&[entry("Plant", &[ProjectRight::EditPages]), entry("Plant/Cabinet A", &[ProjectRight::EditProject])]);
    let retagged = |p: &mut Project, tag: &str| {
        p.pages[0].symbols[1].set_tag(tag);
        p.pages[2].symbols[0].set_tag(tag);
        let had = p.names.remove("-K9").unwrap();
        p.names.insert(tag.into(), had);
    };
    // Renamed where it is: the pages right gives it. Renamed and moved: it would come in.
    judge(&mixed, &prj, |p| retagged(p, "-K99")).unwrap();
    refused(&mixed, &prj, "-K9 would come into", |p| {
        retagged(p, "-K99");
        let coil = p.pages[2].symbols.remove(0);
        p.pages[1].symbols.push(coil);
    });
    // The other way round, and the ids of two devices swapped.
    refused(&mixed, &prj, "-K1 would leave", |p| {
        crate::ops::rename_device(p, "-K1", "-K5");
        let coil = p.pages[0].symbols.remove(0);
        p.pages[2].symbols.push(coil);
    });
    refused(&mixed, &prj, "the working sections", |p| {
        let (one, nine) = (id("-K1"), id("-K9"));
        ["-K1", "-K9"].iter().for_each(|t| _ = p.names.remove(*t));
        p.names.insert("-K1".into(), nine);
        p.names.insert("-K9".into(), one);
    });
}

#[test]
fn a_device_of_the_section_is_renamed_in_the_data_of_the_whole_project() {
    let mut prj = plant();
    let items = ["-K1", "-K9"].iter().zip(3001..).map(|(tag, id)| PanelItem { id, tag: tag.to_string(), ..Default::default() }).collect();
    prj.layout.enclosures.push(Enclosure { id: 3000, items, ..Default::default() });
    prj.wiring_marks.push(WiringMark { from: "-K1:13".into(), to: "-K9:A1".into(), ..Default::default() });
    prj.sync_device_ids();
    let me = on("Cabinet A");
    let rename = |p: &mut Project| crate::ops::rename_device(p, "-K1", "-K5");
    let saved = judge(&me, &prj, |p| {
        rename(p);
        p.devices.get_mut("-K5").unwrap().description = "Main contactor".into();
    })
    .unwrap();
    assert_eq!((saved.layout.enclosures[0].items[0].tag.as_str(), saved.wiring_marks[0].from.as_str()), ("-K5", "-K5:13"));
    // A chain of renames, as renumbering makes it.
    judge(&me, &prj, |p| {
        crate::ops::rename_device(p, "-K2", "-K3");
        crate::ops::rename_device(p, "-K1", "-K2");
    })
    .unwrap();
    // Nothing else of that data goes with a rename, and no other device.
    refused(&me, &prj, "layout", |p| {
        rename(p);
        p.layout.enclosures[0].items[1].x += 10.0;
    });
    refused(&me, &prj, "wiring_marks", |p| {
        rename(p);
        p.wiring_marks.clear();
    });
    refused(&me, &prj, "-K9", |p| crate::ops::rename_device(p, "-K9", "-K7"));
    refused(&me, &prj, "-K9", |p| {
        rename(p);
        crate::ops::rename_device(p, "-K9", "-K7");
    });
    // Both rights are needed: the symbols are the pages', the data row and the layout the project's.
    for one in EDIT {
        assert!(judge(&rights(&[entry("Plant/Cabinet A", &[one])]), &prj, rename).is_err(), "{one:?}");
    }
}

#[test]
fn property_values_belong_to_their_object_and_ids_are_not_taken() {
    let (prj, me) = (plant(), on("Cabinet A"));
    let set = |p: &mut Project, id: u64| p.property_rows.set(id, PropId(1), 0, Some(PropValue::Int(7)));
    let id = |tag: &str| prj.device_id(tag).unwrap();
    for own in [A, 11, id("-K1"), 114, 92] {
        allowed(&prj, |p| set(p, own));
    }
    for (other, what) in [(B, "+B1"), (91, "-K9"), (id("-K9"), "-K9"), (194, "-W9"), (0, "property_rows")] {
        refused(&me, &prj, what, |p| set(p, other));
    }
    // A new object under the id of another one would share its values.
    for taken in [id("-K9"), 194] {
        refused(&me, &prj, "names", |p| p.pages[0].symbols.push(symbol(taken, "coil", "-K3")));
    }
    assert!(judge(&me, &prj, |p| p.pages[0].symbols.push(symbol(91, "coil", "-K3"))).is_err());
    let mut forged = prj.clone();
    forged.pages[0].symbols.push(symbol(2001, "coil", "-K3"));
    forged.names.insert("-K3".into(), id("-K9"));
    assert!(me.admit(&prj, &mut forged).unwrap_err().contains("-K9"));
}

#[test]
fn counters_and_library_ids_of_a_limited_client_are_not_taken() {
    let prj = plant();
    let saved = allowed(&prj, |p| {
        p.pages[0].description = "mine".into();
        p.numbering.set_counter("devices", "", Some(9_000_000));
        p.library_ids.insert("form".into(), [("a".to_string(), "b".to_string())].into());
        p.client = 7;
    });
    assert_eq!((&saved.numbering, &saved.library_ids, saved.client), (&prj.numbering, &prj.library_ids, prj.client));
}

#[test]
fn grants_on_a_section_are_found_by_project_and_checked() {
    let of = |entries: &[Entry<ProjectRight>], project: &str| SectionRights::of(&Access { entries: entries.to_vec() }, project);
    assert_eq!(of(&[entry("*", &EDIT)], "Plant"), None, "nothing changes without a grant on a section");
    assert_eq!(of(&[entry("Plant 2/Cabinet A", &EDIT)], "Plant"), None);
    assert!(of(&[entry("Pl*/Cabinet A", &EDIT)], "Plant").unwrap().reaches(ProjectRight::EditPages));
    // The scope of a section is none of the project for every other right.
    let access = Access { entries: vec![entry("Plant/Cabinet A", ProjectRight::ALL)] };
    assert!(ProjectRight::ALL.iter().all(|r| !access.allows("Plant", *r) && !access.allows(super::super::SERVER, *r)));
    // Rights on the whole project are not limited by a further grant on a section.
    let whole = of(&[entry("Plant", &EDIT), entry("Plant/Cabinet A", &EDIT)], "Plant").unwrap();
    judge(&whole, &plant(), |p| p.info.name = "mine".into()).unwrap();
    // A denial wins, of the project as of a section.
    for scope in ["Plant", "Plant/Cabinet A"] {
        let denied = of(&[entry("Plant/Cabinet A", &EDIT), Entry { deny: true, ..entry(scope, &EDIT) }], "Plant").unwrap();
        assert!(!denied.reaches(ProjectRight::EditPages) && !denied.reaches(ProjectRight::EditProject), "{scope}");
        refused(&denied, &plant(), "Edit pages", |p| p.pages[0].description = "mine".into());
    }

    let grant = |role: &str, scope: &str, deny| Policy { grants: vec![Grant { deny, ..Grant::new(Subject::User("eva".into()), role, scope) }], ..Default::default() };
    assert_eq!(check_section_grants(&grant("editor", "Plant/Cabinet A", false)), Ok(()));
    assert_eq!(check_section_grants(&grant("viewer", "Plant", true)), Ok(()));
    for wrong in [grant("editor", "Plant/Cabinet A", true), grant("viewer", "Plant/Cabinet A", false), grant("editor", "Plant/", false), grant("editor", "/Cabinet A", false)] {
        assert!(check_section_grants(&wrong).is_err(), "{:?}", wrong.grants);
    }
}
