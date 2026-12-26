use super::super::tests::{plant, section, A, A2, B};
use super::*;
use crate::forms::ReportRoot;
use crate::model::Wire;
use openecraft_parts::access::Entry;

/// The plant with a wire of the cable `-W1` and one without a cable on page 9, which is outside "Cabinet A".
fn wired() -> Project {
    let mut prj = plant();
    prj.pages[2].wires = vec![Wire { id: 95, cable: "-W1".into(), ..Default::default() }, Wire { id: 96, ..Default::default() }];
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
        check(format!("rename {tag}"), found.keeps_name(tag), &|n| crate::ops::rename_device(n, tag, "-X77"));
    }
    for tag in prj.devices.keys() {
        check(format!("data of {tag}"), found.device(tag).is_some(), &|n| n.devices.get_mut(tag).unwrap().description = "new".into());
    }
    for (i, c) in prj.cables.iter().enumerate() {
        check(format!("data of {}", c.tag), found.cable(&c.tag).is_some(), &|n| n.cables[i].cable_type = "new".into());
    }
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
    let kept = |pages: Option<&str>, data: Option<&str>| {
        let of = |s: Option<&str>| s.map(|s| if s.is_empty() { vec![] } else { vec![s.to_string()] });
        let rights = SectionRights { pages: of(pages), data: of(data), review: true };
        let found = rights.read_only(&prj);
        agrees(&prj, &found, |next| rights.admit(&prj, &mut next.clone()).is_err());
        ["-K1", "-K2", "-K9"].map(|tag| found.keeps_name(tag))
    };
    // -K2 has data, which needs the other right.
    assert_eq!(kept(Some("Cabinet A"), Some("")), [false, true, true]);
    assert_eq!(kept(None, Some("Cabinet A")), [false; 3]);
    // The symbols are of the pages, whatever right there is on the data.
    assert_eq!(kept(Some("Cabinet A"), None), [false, false, true]);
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
