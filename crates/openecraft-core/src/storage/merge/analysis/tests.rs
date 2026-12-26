use super::*;
use crate::geom::p;
use crate::model::structure::Aspect;
use crate::model::{Cable, CableDef, Project, SymbolInst};
use crate::objectid::{self, Client};
use crate::sample::demo_project;
use crate::storage::merge::{merge_files, Side};
use crate::storage::split;

/// The demo and a branch of it for each of two working copies.
fn branches() -> (Project, Project, Project) {
    let mut base = demo_project();
    base.sync_device_ids();
    let branch = |client: u16| {
        let mut prj = base.clone();
        prj.client = client;
        prj
    };
    let (ours, theirs) = (branch(1), branch(2));
    (base, ours, theirs)
}

fn files(prj: &Project) -> Files {
    let mut prj = prj.clone();
    prj.sync_device_ids();
    split(&prj).unwrap()
}

/// Places a contactor on the page `page`, with the next free tag when `tag` is empty.
fn contactor(prj: &mut Project, page: usize, tag: &str) -> u64 {
    let tag = if tag.is_empty() { prj.allocate_tag("", "K") } else { tag.to_string() };
    let id = prj.new_id();
    prj.pages[page].symbols.push(SymbolInst { id, sym: "main3".into(), pos: p(200.0, 200.0), tag, ..Default::default() });
    prj.sync_device_ids();
    id
}

fn kinds(findings: &[Finding]) -> Vec<(&str, &Kind)> {
    findings.iter().map(|f| (f.place.as_str(), &f.kind)).collect()
}

/// The conflicts among the findings as [`merge_files`] writes them.
fn conflicts(findings: &[Finding]) -> Vec<String> {
    let conflict = |f: &&Finding| matches!(&f.kind, Kind::Change(change) if change.is_conflict());
    findings.iter().filter(conflict).map(|f| format!("{}: {}", f.file, f.place)).collect()
}

fn tag_findings(findings: &[Finding]) -> Vec<(&str, Vec<u64>, Vec<u64>)> {
    findings
        .iter()
        .filter_map(|f| match &f.kind {
            Kind::Tag { tag, ours, theirs, .. } => Some((tag.as_str(), ours.clone(), theirs.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn contactors_both_branches_insert_under_one_tag_are_reported() {
    let (mut base, _, _) = branches();
    while base.next_tag("", "K") != "-K5" {
        contactor(&mut base, 1, "");
    }
    // Given automatically on both, and typed on both: the files do not tell them apart.
    for tag in ["", "-K5"] {
        let (mut ours, mut theirs) = (base.clone(), base.clone());
        (ours.client, theirs.client) = (1, 2);
        contactor(&mut ours, 1, tag);
        contactor(&mut theirs, 2, tag);
        assert!(ours.names["-K5"] != ours.names["-K4"] && ours.names["-K5"] != theirs.names["-K5"]);
        let findings = analyse(&files(&base), &files(&ours), &files(&theirs));
        assert_eq!(tag_findings(&findings), [("-K5", vec![ours.names["-K5"]], vec![theirs.names["-K5"]])], "{findings:?}");
        assert!(conflicts(&findings).is_empty(), "the merge driver sees no conflict: {findings:?}");
        // Other tags: nothing.
        let mut other = base.clone();
        other.client = 2;
        contactor(&mut other, 2, "-K77");
        assert!(tag_findings(&analyse(&files(&base), &files(&ours), &files(&other))).is_empty());
    }
}

#[test]
fn a_tag_given_by_a_rename_clashes_with_a_new_device() {
    let (base, mut ours, mut theirs) = branches();
    contactor(&mut ours, 1, "-K77");
    let id = theirs.names["-Q1"];
    theirs.names.remove("-Q1");
    theirs.names.insert("-K77".into(), id);
    for symbol in theirs.pages.iter_mut().flat_map(|pg| &mut pg.symbols).filter(|s| s.tag == "-Q1") {
        symbol.set_tag("-K77");
    }
    let findings = analyse(&files(&base), &files(&ours), &files(&theirs));
    assert_eq!(tag_findings(&findings), [("-K77", vec![ours.names["-K77"]], vec![id])], "{findings:?}");
}

#[test]
fn a_tag_one_branch_deleted_and_used_again_clashes_with_a_new_contact_of_the_other() {
    let (mut base, _, _) = branches();
    let old = contactor(&mut base, 1, "-K77");
    let line = |id: u64| CableDef { id, cable: "-W77".into(), ..Default::default() };
    base.cables.push(Cable { id: 7700, tag: "-W77".into(), ..Default::default() });
    base.pages[1].cable_defs.push(line(7701));
    let (mut ours, theirs) = (base.clone(), base.clone());
    let mut theirs = Project { client: 2, ..theirs };
    ours.client = 1;
    ours.pages[1].symbols.retain(|s| s.id != old);
    ours.pages[1].cable_defs.retain(|c| c.id != 7701);
    ours.cables.retain(|c| c.id != 7700);
    ours.sync_device_ids();
    contactor(&mut ours, 1, "-K77");
    let cable = ours.new_id();
    ours.cables.push(Cable { id: cable, tag: "-W77".into(), ..Default::default() });
    let (was, new) = (base.names["-K77"], ours.names["-K77"]);
    assert_ne!(was, new);
    // Theirs only kept the device and the cable, or moved the contact: nothing of theirs joins the new ones.
    assert!(tag_findings(&analyse(&files(&base), &files(&ours), &files(&theirs))).is_empty());
    let mut moved = theirs.clone();
    moved.pages[1].symbols.iter_mut().find(|s| s.id == old).unwrap().pos.x += 10.0;
    assert!(tag_findings(&analyse(&files(&base), &files(&ours), &files(&moved))).is_empty());
    // A further contact and a further line on another page.
    contactor(&mut theirs, 2, "-K77");
    let id = theirs.new_id();
    theirs.pages[2].cable_defs.push(line(id));
    let findings = analyse(&files(&base), &files(&ours), &files(&theirs));
    assert!(conflicts(&findings).is_empty(), "{findings:?}");
    assert_eq!(tag_findings(&findings), [("-K77", vec![new], vec![was]), ("-W77", vec![cable], vec![7700])]);
    let findings = analyse(&files(&base), &files(&theirs), &files(&ours));
    assert_eq!(tag_findings(&findings), [("-K77", vec![was], vec![new]), ("-W77", vec![7700], vec![cable])]);
}

#[test]
fn a_tag_whose_name_row_loses_its_id_to_another_device_is_a_clash() {
    // Two branches without working copies: the first new device of each has the same id.
    let (base, _, _) = branches();
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    contactor(&mut ours, 1, "-K90");
    contactor(&mut ours, 1, "-K77");
    contactor(&mut theirs, 2, "-K77");
    let (mine, other) = (ours.names["-K77"], theirs.names["-K77"]);
    assert_eq!(ours.names["-K90"], other);
    assert_eq!(tag_findings(&analyse(&files(&base), &files(&ours), &files(&theirs))), [("-K77", vec![mine], vec![other])]);
    assert_eq!(tag_findings(&analyse(&files(&base), &files(&theirs), &files(&ours))), [("-K77", vec![other], vec![mine])]);
}

#[test]
fn a_tag_given_by_a_renamed_level_names_the_device_of_each_side() {
    let (mut base, _, _) = branches();
    // Holds the row of the level.
    contactor(&mut base, 1, "+XA-K1");
    let (mut renamed, mut added) = (base.clone(), base.clone());
    (renamed.client, added.client) = (1, 2);
    crate::ops::rename_level(&mut renamed, Aspect::Location, "XA", "XB").unwrap();
    contactor(&mut renamed, 1, "+XB-K9");
    contactor(&mut added, 2, "+XA-K9");
    let (new, old) = (renamed.names["+XB-K9"], added.names["+XA-K9"]);
    let findings = analyse(&files(&base), &files(&renamed), &files(&added));
    assert_eq!(tag_findings(&findings), [("+XB-K9", vec![new], vec![old])], "{findings:?}");
    let findings = analyse(&files(&base), &files(&added), &files(&renamed));
    assert_eq!(tag_findings(&findings), [("+XB-K9", vec![old], vec![new])], "{findings:?}");
}

#[test]
fn devices_made_with_one_id_on_both_branches_clash_unless_one_was_taken_over() {
    // Two branches of a project without working copies count on from the same id.
    let (base, _, _) = branches();
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    contactor(&mut ours, 1, "-K77");
    contactor(&mut theirs, 2, "-K77");
    let id = ours.names["-K77"];
    assert_eq!(theirs.names["-K77"], id);
    assert_eq!(tag_findings(&analyse(&files(&base), &files(&ours), &files(&theirs))), [("-K77", vec![id], vec![id])]);
    // The device of ours, taken over by theirs, with a further contact there.
    let mut taken = ours.clone();
    contactor(&mut taken, 2, "-K77");
    assert!(tag_findings(&analyse(&files(&base), &files(&ours), &files(&taken))).is_empty());
}

#[test]
fn edits_of_one_property_one_object_and_a_deleted_object_are_told_apart() {
    let (base, _, _) = branches();
    let (page, id) = (format!("pages/{}.json", base.pages[1].id), base.pages[1].symbols[5].id);
    let place = format!("symbols[{id}]");
    let edited = |edit: &dyn Fn(&mut SymbolInst)| {
        let mut prj = base.clone();
        edit(&mut prj.pages[1].symbols[5]);
        split(&prj).unwrap()
    };
    let moved = edited(&|s| s.pos.x += 10.0);
    let far = edited(&|s| s.pos.x += 20.0);
    let turned = edited(&|s| s.rot += 1);
    let mut gone = base.clone();
    gone.pages[1].symbols.remove(5);
    let gone = split(&gone).unwrap();
    let base = split(&base).unwrap();
    let one = |ours: &Files, theirs: &Files| {
        let found = analyse(&base, ours, theirs);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].file, page);
        (found[0].place.clone(), found[0].kind.clone())
    };
    assert_eq!(one(&moved, &far), (format!("{place}.pos"), Kind::Change(Change::Value)));
    assert_eq!(one(&moved, &turned), (place.clone(), Kind::Change(Change::Object)));
    assert_eq!(one(&moved, &gone), (place.clone(), Kind::Change(Change::Deleted(Side::Theirs))));
    assert_eq!(one(&gone, &moved), (place, Kind::Change(Change::Deleted(Side::Ours))));
    // The page deleted.
    let mut without = base.clone();
    without.remove(&page);
    assert_eq!(one(&without, &moved), ("modify/delete".into(), Kind::Change(Change::Deleted(Side::Ours))));
    // The same edit on both sides, and one side alone.
    assert!(analyse(&base, &moved, &moved).is_empty());
    assert!(analyse(&base, &base, &moved).is_empty());
}

#[test]
fn independent_edits_are_no_finding() {
    let (base, mut ours, mut theirs) = branches();
    // Different symbols of one page, a page's own name on one side, different cables of one
    // file, new devices of different tags.
    ours.pages[1].symbols[4].pos.x += 10.0;
    ours.pages[1].description = "Ours".into();
    theirs.pages[1].symbols[5].pos.x += 10.0;
    contactor(&mut ours, 1, "-K77");
    contactor(&mut theirs, 1, "-K78");
    for (prj, tag) in [(&mut ours, "-W91"), (&mut theirs, "-W92")] {
        let id = prj.new_id();
        prj.cables.push(Cable { id, tag: tag.into(), ..Default::default() });
    }
    assert_eq!(kinds(&analyse(&files(&base), &files(&ours), &files(&theirs))), []);
    // The name of the page on one side and its description on the other: one object.
    theirs.pages[1].name = "2a".into();
    let findings = analyse(&files(&base), &files(&ours), &files(&theirs));
    assert_eq!(kinds(&findings), [("/", &Kind::Change(Change::Object))]);
}

#[test]
fn a_client_number_two_copies_took_is_a_clash() {
    let (base, mut ours, mut theirs) = branches();
    for (prj, computer) in [(&mut ours, "aa"), (&mut theirs, "bb")] {
        prj.clients.0.push(Client { number: 12, name: "working copy".into(), computer: computer.into() });
    }
    let findings = analyse(&files(&base), &files(&ours), &files(&theirs));
    let clash = Kind::Client { number: 12, ours: "aa".into(), theirs: "bb".into() };
    assert_eq!(findings, [Finding { file: "data/clients/12.json".into(), place: "/".into(), kind: clash }]);
    assert_eq!(kinds(&analyse(&files(&base), &files(&ours), &files(&ours))), []);
}

#[test]
fn another_format_and_a_newer_one_are_reported() {
    let index = |format: u32, name: &str| Files::from([("project.json".to_string(), format!(r#"{{"layout":{},"pages":[],"project":{{"format":{format},"info":{{"name":"{name}"}}}}}}"#, crate::storage::LAYOUT).into_bytes())]);
    let (old, new) = (crate::model::DATED_FORMAT, crate::model::NEWEST_FORMAT);
    assert!(old < new);
    let (base, upgraded) = (index(old.number(), "A"), index(new.number(), "A"));
    // One side upgraded, the other did not touch the index: git runs no driver.
    let differ = Kind::Format { ours: old, theirs: new };
    assert_eq!(kinds(&analyse(&base, &base, &upgraded)), [("project.format", &differ)]);
    // A format this version does not know, whether the driver runs or not.
    let newer = index((new + 1).number(), "B");
    for ours in [base.clone(), index(old.number(), "C")] {
        let findings = analyse(&base, &ours, &newer);
        assert!(matches!(&kinds(&findings)[..], [("/", Kind::Change(Change::Refused(message))), ("project.format", Kind::Format { .. })] if message.contains(&(new + 1).to_string())), "{findings:?}");
    }
}

/// Numbers that look random and are the same in every run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % n as u64) as usize
    }
}

/// A few edits of the kinds that meet in the same files and objects.
fn edit(prj: &mut Project, dice: &mut Dice) {
    for _ in 0..=dice.roll(5) {
        let page = 1 + dice.roll(2);
        // The first symbols only, so that both sides often take the same one.
        let at = dice.roll(4);
        let n = dice.roll(3);
        match dice.roll(12) {
            0 | 1 => prj.pages[page].symbols[at].pos.x += 1.0 + n as f32,
            2 => prj.pages[page].symbols[at].rot = n as u8,
            3 => prj.pages[page].symbols[at].set_tag(format!("-Z{n}")),
            4 if prj.pages[page].symbols.len() > 8 => {
                prj.pages[page].symbols.remove(at);
            }
            5 | 6 => {
                contactor(prj, page, "");
                prj.pages[page].symbols.last_mut().unwrap().pos.x += 10.0 * n as f32;
            }
            7 => prj.pages[page].description = format!("Text {n}"),
            8 => prj.pages[page].name = format!("{page}{n}"),
            9 => prj.info.name = format!("Name {n}"),
            10 => prj.cables[n].description = format!("Cable {at}"),
            11 if at == 0 => {
                prj.cables.remove(0);
                prj.cables.push(Cable { id: objectid::make(0, 9000 + n as u64), tag: format!("-W9{n}"), ..Default::default() });
            }
            _ => prj.devices.entry("-Q1".into()).or_default().description = format!("Device {n}"),
        }
    }
}

#[test]
fn every_conflict_of_the_merge_is_listed_in_generated_cases() {
    let (mut base, _, _) = branches();
    for n in 1..=6 {
        base.cables.push(Cable { id: objectid::make(0, 8000 + n), tag: format!("-W8{n}"), ..Default::default() });
    }
    let base_files = files(&base);
    let mut dice = Dice(31);
    let mut seen = [0; 5];
    for case in 0..150 {
        let (mut ours, mut theirs) = (base.clone(), base.clone());
        // Also branches of a project without working copies, which give the same ids.
        (ours.client, theirs.client) = if case % 2 == 0 { (0, 0) } else { (1, 2) };
        edit(&mut ours, &mut dice);
        edit(&mut theirs, &mut dice);
        let (mut ours, mut theirs) = (files(&ours), files(&theirs));
        if case % 5 == 0 {
            // A page removed on one side.
            let page = format!("pages/{}.json", base.pages[1].id);
            [&mut ours, &mut theirs][dice.roll(2)].remove(&page);
        }
        let findings = analyse(&base_files, &ours, &theirs);
        let (_, reported) = merge_files(&base_files, &ours, &theirs);
        assert_eq!(conflicts(&findings), reported, "case {case}");
        for finding in &findings {
            match &finding.kind {
                Kind::Change(Change::Value) => seen[0] += 1,
                Kind::Change(Change::SameId) => seen[1] += 1,
                Kind::Change(Change::Deleted(_)) => seen[2] += 1,
                Kind::Change(Change::Object) => seen[3] += 1,
                Kind::Tag { .. } => seen[4] += 1,
                other => panic!("case {case}: {other:?}"),
            }
        }
    }
    assert!(seen.iter().all(|n| *n >= 5), "every kind is in the cases: {seen:?}");
}
