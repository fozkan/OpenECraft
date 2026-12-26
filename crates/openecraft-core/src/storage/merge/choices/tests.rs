use super::*;
use crate::model::{Cable, Project};
use crate::sample::demo_project;
use crate::storage::merge::merge_files;
use crate::storage::{file_check, join, split};

/// The files both sides changed or one deleted, as git leaves them unmerged when no driver merges them.
fn unmerged(base: &Files, ours: &Files, theirs: &Files) -> BTreeSet<String> {
    let changed = |side: &Files| base.keys().chain(side.keys()).filter(|name| base.get(*name) != side.get(*name)).cloned().collect::<BTreeSet<_>>();
    changed(ours).intersection(&changed(theirs)).filter(|name| ours.get(*name) != theirs.get(*name)).cloned().collect()
}

/// The merge of three projects with the sides `taken`, by the end of their place: what is left in conflict and the project.
fn merged(base: &Project, ours: &Project, theirs: &Project, side: Option<Side>) -> (Vec<Conflict>, Project, Files) {
    let [base, ours, theirs] = [base, ours, theirs].map(|prj| split(prj).unwrap());
    let names = unmerged(&base, &ours, &theirs);
    let found = resolve(&base, &ours, &theirs, &names, &Choices::new()).conflicts;
    let taken: Choices = side.map(|side| found.iter().map(|c| ((c.file.clone(), c.place.clone()), side)).collect()).unwrap_or_default();
    let again = resolve(&base, &ours, &theirs, &names, &taken);
    assert_eq!(again.conflicts, found, "the choices change no conflict");
    // git merges what only one side changed.
    let mut files = merge_files(&base, &ours, &theirs).0;
    for (name, content) in again.files {
        match content {
            Some(content) => _ = files.insert(name, content),
            None => _ = files.remove(&name),
        }
    }
    let back = bring_back(&files, [&base, &ours, &theirs], &found, &taken);
    files.extend(back);
    let mut prj = join(&files).unwrap().0;
    prj.normalize();
    (found, prj, files)
}

#[test]
fn a_side_is_taken_for_one_property_and_both_edits_stay() {
    let base = demo_project();
    let (mut ours, mut theirs) = (base.clone(), base.clone());
    ours.pages.iter_mut().nth(1).unwrap().name = "Ours".into();
    theirs.pages.iter_mut().nth(1).unwrap().name = "Theirs".into();
    ours.pages.iter_mut().nth(1).unwrap().description = "Edited here".into();
    theirs.pages.iter_mut().nth(1).unwrap().symbols[0].pos.x += 40.0;
    let x = theirs.pages[1].symbols[0].pos.x;
    for (side, name) in [(None, "Ours"), (Some(Side::Ours), "Ours"), (Some(Side::Theirs), "Theirs")] {
        let (found, prj, _) = merged(&base, &ours, &theirs, side);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!((found[0].change.clone(), found[0].free), (Change::Value, true));
        assert_eq!(found[0].values, [base.pages[1].name.clone(), "Ours".into(), "Theirs".into()].map(Some));
        assert_eq!((prj.pages[1].name.as_str(), prj.pages[1].description.as_str(), prj.pages[1].symbols[0].pos.x), (name, "Edited here", x));
    }
}

#[test]
fn an_object_deleted_on_one_side_stays_or_goes() {
    let base = demo_project();
    let id = base.pages[1].symbols[0].id;
    let mut deleted = base.clone();
    deleted.pages.iter_mut().nth(1).unwrap().symbols.remove(0);
    let mut changed = base.clone();
    changed.pages.iter_mut().nth(1).unwrap().symbols[0].pos.x += 40.0;
    let there = |prj: &Project| prj.pages[1].symbols.iter().find(|s| s.id == id).map(|s| s.pos.x);
    let x = changed.pages[1].symbols[0].pos.x;
    let (found, prj, _) = merged(&base, &changed, &deleted, Some(Side::Ours));
    assert!(found.len() == 1 && found[0].change == Change::Deleted(Side::Theirs) && found[0].values[1].is_some() && found[0].values[2].is_none(), "{found:?}");
    assert_eq!(there(&prj), Some(x));
    assert_eq!(there(&merged(&base, &changed, &deleted, Some(Side::Theirs)).1), None);
    let (found, prj, _) = merged(&base, &deleted, &changed, Some(Side::Theirs));
    assert!(found.len() == 1 && found[0].change == Change::Deleted(Side::Ours), "{found:?}");
    assert_eq!(there(&prj), Some(x));
    assert_eq!(there(&merged(&base, &deleted, &changed, Some(Side::Ours)).1), None);
}

#[test]
fn a_page_deleted_on_one_side_stays_or_goes_with_its_drawing() {
    use crate::model::Shape;
    let mut base = demo_project();
    let line = base.new_id();
    base.pages.iter_mut().next().unwrap().graphics_mut().shapes_mut().push(Shape { id: line, ..Default::default() });
    let id = base.pages[0].id;
    let mut deleted = base.clone();
    deleted.pages.remove(0);
    // Only the drawing changed: git names the graphics file alone.
    let mut changed = base.clone();
    let second = changed.new_id();
    changed.pages.iter_mut().next().unwrap().graphics_mut().shapes_mut().push(Shape { id: second, ..Default::default() });
    for (ours, theirs, kept) in [(&changed, &deleted, Side::Ours), (&deleted, &changed, Side::Theirs)] {
        let (found, prj, files) = merged(&base, ours, theirs, Some(kept));
        assert!(found.len() == 1 && found[0].place == WHOLE_FILE && found[0].file == format!("pages/{id}.json"), "{found:?}");
        // The drawing is all that changed: it is shown.
        let shown = &found[0].values[if kept == Side::Ours { 1 } else { 2 }];
        assert!(shown.as_ref().unwrap().contains(&second.to_string()) && !found[0].values[0].as_ref().unwrap().contains(&second.to_string()), "{found:?}");
        assert_eq!(prj.pages[0].id, id, "at its place");
        let page = prj.pages.iter().find(|pg| pg.id == id).expect("kept");
        assert_eq!(page.graphics().shapes().len(), 2);
        assert!(!file_check::check(&files, || None).iter().any(|f| f.file.starts_with("pages/")));
        let other = if kept == Side::Ours { Side::Theirs } else { Side::Ours };
        let (_, prj, files) = merged(&base, ours, theirs, Some(other));
        assert!(prj.pages.iter().all(|pg| pg.id != id) && !files.keys().any(|name| name.starts_with(&format!("pages/{id}."))));
    }
}

/// What the deletion took from other files comes back with an object that stays, and only that.
#[test]
fn a_kept_page_and_object_get_back_what_the_deletion_took_elsewhere() {
    let mut base = demo_project();
    let page = base.pages[1].id;
    let (own, at) = (base.new_id(), base.pages[0].id);
    let mut symbol = base.pages[1].symbols[0].clone();
    (symbol.id, symbol.tag) = (own, "+NEW-K77".into());
    base.pages.iter_mut().next().unwrap().symbols.push(symbol);
    base.pages.iter_mut().nth(1).unwrap().location = "ONLY".into();
    base.devices.entry("+NEW-K77".into()).or_default().description = "Pump".into();
    base.normalize();
    let device = base.device_id("+NEW-K77").unwrap();
    let prop = crate::schema::builtin_by_name("device.note").map(|d| d.id).unwrap();
    let value = |text: &str| Some(crate::model::prop_value::PropValue::Text(text.into()));
    let kept_values = [page, own, device];
    for id in kept_values {
        base.property_rows.set(id, prop, 0, value("Mine"));
    }
    // A value of another object that the deleting side took away stays away.
    let other = base.pages[2].id;
    base.property_rows.set(other, prop, 0, value("Old"));
    let mut deleted = base.clone();
    deleted.pages.iter_mut().next().unwrap().symbols.retain(|s| s.id != own);
    deleted.pages.remove(1);
    deleted.devices.remove("+NEW-K77");
    deleted.property_rows.remove_where(|id| id == other);
    deleted.normalize();
    assert!(kept_values.iter().all(|id| !deleted.property_rows.has_object(*id)) && !deleted.structures.segments.iter().any(|s| s.identifier == "ONLY"));
    let mut changed = base.clone();
    changed.pages.iter_mut().nth(1).unwrap().description = "Changed".into();
    changed.pages.iter_mut().next().unwrap().symbols.iter_mut().filter(|s| s.id == own).for_each(|s| s.pos.x += 40.0);
    for (ours, theirs, kept) in [(&changed, &deleted, Side::Ours), (&deleted, &changed, Side::Theirs)] {
        let (found, prj, files) = merged(&base, ours, theirs, Some(kept));
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!((prj.pages[0].id, prj.pages[1].id, prj.pages[1].location.as_str()), (at, page, "ONLY"));
        assert_eq!((prj.device_id("+NEW-K77"), prj.devices.get("+NEW-K77").map(|d| d.description.as_str())), (Some(device), Some("Pump")));
        assert!(kept_values.iter().all(|id| prj.property_rows.get(*id, prop, 0).is_some()), "{kept_values:?}");
        assert!(!prj.property_rows.has_object(other));
        assert!(file_check::check(&files, || None).is_empty(), "{:?}", file_check::check(&files, || None));
        let gone = if kept == Side::Ours { Side::Theirs } else { Side::Ours };
        let (_, prj, _) = merged(&base, ours, theirs, Some(gone));
        assert!(prj.device_id("+NEW-K77").is_none() && kept_values.iter().all(|id| !prj.property_rows.has_object(*id)));
    }
}

#[test]
fn a_file_of_records_one_side_emptied_is_merged_record_by_record() {
    let mut base = demo_project();
    base.cables.clear();
    let ids = [base.new_id(), base.new_id()];
    base.cables = ids.iter().enumerate().map(|(i, id)| Cable { id: *id, tag: format!("-W{}", i + 90), ..Default::default() }).collect();
    let mut emptied = base.clone();
    emptied.cables.clear();
    let mut changed = base.clone();
    changed.cables[0].length = 12.0;
    let (found, prj, _) = merged(&base, &emptied, &changed, Some(Side::Theirs));
    let cables = found.iter().filter(|c| c.file.starts_with("data/cables/")).collect::<Vec<_>>();
    assert!(cables.len() == 1 && cables[0].change == Change::Deleted(Side::Ours), "{found:?}");
    assert_eq!(prj.cables.iter().map(|c| c.id).collect::<Vec<_>>(), [ids[0]], "the other one was only deleted");
    let (_, prj, files) = merged(&base, &emptied, &changed, Some(Side::Ours));
    assert!(prj.cables.is_empty() && !files.keys().any(|name| name.starts_with("data/cables/") && !name.ends_with("order.json")), "{:?}", files.keys());
}

#[test]
fn a_file_that_cannot_be_merged_is_refused_and_keeps_ours() {
    let files = |text: &str| Files::from([("pages/1.json".to_string(), text.as_bytes().to_vec())]);
    let names = BTreeSet::from(["pages/1.json".to_string()]);
    let found = resolve(&files("{}"), &files("{\"id\": 1}"), &files("<<<<<<<"), &names, &Choices::new());
    assert!(matches!(&found.conflicts[..], [Conflict { change: Change::Refused(_), free: false, .. }]), "{found:?}");
    assert_eq!(found.files["pages/1.json"].as_deref(), Some(&b"{\"id\": 1}"[..]));
    // Under one path only one side has it: a rename git saw.
    let found = resolve(&Files::new(), &files("{}"), &Files::new(), &names, &Choices::new());
    assert!(matches!(&found.conflicts[..], [Conflict { change: Change::Refused(_), .. }]));
}
