use super::*;
use openecraft_api::Plugins;
use openecraft_core::geom::p;
use openecraft_core::symbols::Func;

/// A page with two coils of -K1 wired at their upper connection points, a potential and a device box.
fn project() -> Project {
    let mut prj = Project::new_default();
    let mut page = Page::new(prj.new_id(), "1", "", PageKind::Schematic);
    for (x, sym, tag, label) in [(60.0, "coil", "-K1", ""), (120.0, "coil", "-K1", ""), (180.0, "pot_24", "", "+24V")] {
        page.symbols.push(SymbolInst { id: prj.new_id(), sym: sym.into(), pos: p(x, 100.0), tag: tag.into(), label: label.into(), pins: vec!["A1".into(), "A2".into()], ..Default::default() });
    }
    page.symbols.push(SymbolInst { id: prj.new_id(), sym: openecraft_core::symbols::DEVICE_BOX.into(), pos: p(240.0, 100.0), tag: "-K2".into(), ..Default::default() });
    let a1 = prj.symbol("coil").unwrap().pin_world(0, p(60.0, 100.0), 0, false);
    page.wires.push(Wire { id: prj.new_id(), a: a1 - p(0.0, 20.0), b: a1, ..Default::default() });
    prj.pages = vec![page].into();
    prj
}

fn ids(prj: &Project) -> Vec<u64> {
    prj.pages[0].symbols.iter().map(|s| s.id).collect()
}

#[test]
fn the_picker_offers_the_symbols_that_fit_those_of_the_category_first() {
    let prj = project();
    let all = ids(&prj);
    let picker = Picker::new(&prj, 0, &[all[0]].into()).unwrap();
    assert_eq!((picker.current.as_deref(), picker.pins, picker.tag.as_str()), (Some("coil"), Some(2), "-K1"));
    assert!(picker.choices.iter().all(|c| c.key != "coil"), "the symbol drawn is no choice");
    assert!(picker.choices.iter().any(|c| c.key == "coil_on"));
    // Symbols that name nets or have no tag are not offered for a device.
    assert!(picker.choices.iter().all(|c| prj.symbol(&c.key).is_some_and(|d| d.func.has_tag()) && c.key != openecraft_core::symbols::DEVICE_BOX));
    let first_other = picker.choices.iter().position(|c| c.category != picker.choices[0].category).unwrap();
    assert!(picker.choices[first_other..].iter().all(|c| c.category != prj.symbol("coil").unwrap().category), "the coils come first");
    assert_eq!(picker.title(), "Replace the symbol of -K1");
}

#[test]
fn the_search_and_the_connection_points_filter_the_choices() {
    let prj = project();
    let all = ids(&prj);
    let mut picker = Picker::new(&prj, 0, &[all[0], all[1]].into()).unwrap();
    assert!(picker.same_pins);
    assert!(picker.shown().iter().all(|c| c.pins == 2));
    (picker.same_pins, picker.same_category) = (false, false);
    assert!(picker.shown().iter().any(|c| c.pins < 2), "fewer connection points when the filter is off");
    assert!(picker.choices.iter().all(|c| c.pins <= 2), "more are never offered");
    picker.query = "coil_o?".into();
    let keys: Vec<&str> = picker.shown().iter().map(|c| c.key.as_str()).collect();
    assert!(keys.contains(&"coil_on") && keys.contains(&"coil_off"), "{keys:?}");
    picker.query = "nothing like it".into();
    assert!(picker.shown().is_empty());
    assert_eq!(picker.title(), "Replace the symbol of 2 symbols of -K1");
}

#[test]
fn the_note_says_what_happens_at_the_connection_points() {
    let prj = project();
    let picker = Picker::new(&prj, 0, &[ids(&prj)[0]].into()).unwrap();
    let choice = |pins| Choice { key: "x".into(), name: "x", category: Category::Coils, letter: String::new(), pins, same_category: true };
    assert_eq!(picker.pins_note(&choice(2)), None);
    assert!(picker.pins_note(&choice(1)).unwrap().contains("stay open"));
}

#[test]
fn nothing_to_replace_is_refused() {
    let prj = project();
    let all = ids(&prj);
    assert!(Picker::new(&prj, 0, &Default::default()).is_err());
    // A device box is not exchanged.
    assert!(targets(&prj, 0, &[all[3]].into()).is_empty());
    assert!(Picker::new(&prj, 0, &[all[3]].into()).is_err());
    // A potential only for another potential.
    let picker = Picker::new(&prj, 0, &[all[2]].into()).unwrap();
    assert!(picker.choices.iter().all(|c| prj.symbol(&c.key).unwrap().func == Func::Potential));
}

#[test]
fn the_selected_symbols_are_replaced_in_one_undo_step() {
    let prj = project();
    let all = ids(&prj);
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(prj, None);
    let picker = Picker::new(&session.prj, 0, &[all[0], all[1]].into()).unwrap();
    let (before, steps) = (Project::clone(&session.prj), session.history.undo_steps());
    assert_eq!(replace_step(&mut session, &plugins, &picker, "coil_on").unwrap(), 2);
    let after = Project::clone(&session.prj);
    assert!(after.pages[0].symbols[..2].iter().all(|s| s.sym == "coil_on" && s.tag == "-K1"));
    assert_eq!(session.history.undo_steps(), steps + 1, "one undo step");
    session.undo();
    assert_eq!(Project::clone(&session.prj), before);
    session.redo();
    assert_eq!(Project::clone(&session.prj), after);
    // A symbol gone meanwhile refuses the picker that still names it, and nothing changes.
    let gone = Picker { ids: vec![all[0], 999_999], ..picker };
    assert!(replace_step(&mut session, &plugins, &gone, "coil").is_err());
    assert_eq!(Project::clone(&session.prj), after);
}

/// Two editable pages with coils (page 0 also a potential, page 1 also a coil_off), a released page with a coil and
/// an editable page 3 with a coil held by another user and a generated cover page with a coil. Gives the coil ids: `[page0_a, page0_b, page1, released]`.
fn project_across_pages() -> (Project, [u64; 4]) {
    let mut prj = Project::new_default();
    let mut page0 = Page::new(prj.new_id(), "1", "", PageKind::Schematic);
    let a = prj.new_id();
    page0.symbols.push(SymbolInst { id: a, sym: "coil".into(), pos: p(60.0, 100.0), tag: "-K1".into(), ..Default::default() });
    let b = prj.new_id();
    page0.symbols.push(SymbolInst { id: b, sym: "coil".into(), pos: p(120.0, 100.0), tag: "-K2".into(), ..Default::default() });
    page0.symbols.push(SymbolInst { id: prj.new_id(), sym: "pot_24".into(), pos: p(180.0, 100.0), label: "+24V".into(), ..Default::default() });
    let mut page1 = Page::new(prj.new_id(), "2", "", PageKind::Schematic);
    let c = prj.new_id();
    page1.symbols.push(SymbolInst { id: c, sym: "coil".into(), pos: p(60.0, 100.0), tag: "-K3".into(), ..Default::default() });
    page1.symbols.push(SymbolInst { id: prj.new_id(), sym: "coil_off".into(), pos: p(120.0, 100.0), tag: "-K4".into(), ..Default::default() });
    let mut released = Page::new(prj.new_id(), "3", "", PageKind::Schematic);
    released.locked = true;
    let r = prj.new_id();
    released.symbols.push(SymbolInst { id: r, sym: "coil".into(), pos: p(60.0, 100.0), tag: "-K5".into(), ..Default::default() });
    let mut held = Page::new(prj.new_id(), "4", "", PageKind::Schematic);
    held.symbols.push(SymbolInst { id: prj.new_id(), sym: "coil".into(), pos: p(60.0, 100.0), tag: "-K6".into(), ..Default::default() });
    let mut cover = Page::new(prj.new_id(), "5", "", PageKind::Cover);
    cover.symbols.push(SymbolInst { id: prj.new_id(), sym: "coil".into(), pos: p(60.0, 100.0), tag: "-K7".into(), ..Default::default() });
    prj.pages = vec![page0, page1, released, held, cover].into();
    (prj, [a, b, c, r])
}

#[test]
fn replacing_all_replaces_every_placement_of_the_symbol_type_in_one_undo_step() {
    let (prj, ids) = project_across_pages();
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(prj, None);
    let picker = Picker::new(&session.prj, 0, &[ids[0]].into()).unwrap();
    let held = BTreeSet::from([session.prj.pages[3].id]);
    let (before, steps) = (Project::clone(&session.prj), session.history.undo_steps());
    let (done, _) = replace_all_step(&mut session, &plugins, &picker, "coil_on", &held, &[]).unwrap();
    assert_eq!(done, ReplacedAll { replaced: 3, released: 1, generated: 1, held: 1 });
    let syms = |prj: &Project| -> Vec<Vec<String>> { prj.pages.iter().map(|pg| pg.symbols.iter().map(|s| s.sym.clone()).collect()).collect() };
    assert_eq!(
        syms(&session.prj),
        [
            vec!["coil_on".to_string(), "coil_on".to_string(), "pot_24".to_string()],
            vec!["coil_on".to_string(), "coil_off".to_string()],
            vec!["coil".to_string()],
            vec!["coil".to_string()],
            vec!["coil".to_string()],
        ]
    );
    assert_eq!(session.prj.pages[0].symbols[0].tag, "-K1", "the device data stays");
    assert_eq!(
        replaced_all_message("Timer coil, on-delay", &done, None),
        "Symbols replaced by Timer coil, on-delay: 3\n1 on released pages were left as they are\n1 on generated pages were left as they are\n1 on pages locked by other users were left as they are"
    );
    assert_eq!(session.history.undo_steps(), steps + 1, "one undo step for all pages");
    let after = Project::clone(&session.prj);
    session.undo();
    assert_eq!(Project::clone(&session.prj), before);
    session.redo();
    assert_eq!(Project::clone(&session.prj), after);
}

#[test]
fn replacing_all_keeps_the_scale_of_each_placement() {
    use openecraft_core::model::symlib::{UserPin, UserSymbol};
    let pins = || vec![UserPin { pos: p(0.0, -20.0), ..Default::default() }, UserPin { pos: p(0.0, 20.0), ..Default::default() }];
    let mut prj = Project::new_default();
    for key in ["user:old", "user:new"] {
        prj.symbols.push(UserSymbol { key: key.into(), name: key.into(), func: Func::Main { mirror: true }, pins: pins(), ..Default::default() });
    }
    let mut page = Page::new(prj.new_id(), "1", "", PageKind::Schematic);
    page.symbols.push(SymbolInst { id: prj.new_id(), sym: "user:old@0.5".into(), tag: "-K1".into(), ..Default::default() });
    page.symbols.push(SymbolInst { id: prj.new_id(), sym: "user:old".into(), tag: "-K2".into(), ..Default::default() });
    let first = page.symbols[0].id;
    prj.pages = vec![page].into();
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(prj, None);
    let picker = Picker::new(&session.prj, 0, &[first].into()).unwrap();
    assert!(picker.choices.iter().any(|c| c.key == "user:new"));
    let (done, _) = replace_all_step(&mut session, &plugins, &picker, "user:new", &Default::default(), &[]).unwrap();
    assert_eq!(done.replaced, 2);
    let syms: Vec<&str> = session.prj.pages[0].symbols.iter().map(|s| s.sym.as_str()).collect();
    assert_eq!(syms, ["user:new@0.5", "user:new"]);
}

#[test]
fn replacing_all_refuses_without_editable_placements_or_a_single_symbol_type() {
    let plugins = Plugins::new(Vec::<String>::new());
    // Only a released page holds the symbol.
    let mut prj = Project::new_default();
    let mut page = Page::new(prj.new_id(), "1", "", PageKind::Schematic);
    page.locked = true;
    page.symbols.push(SymbolInst { id: prj.new_id(), sym: "coil".into(), tag: "-K1".into(), ..Default::default() });
    let id = page.symbols[0].id;
    prj.pages = vec![page].into();
    let mut session = Session::new(prj, None);
    let before = Project::clone(&session.prj);
    let picker = Picker::new(&session.prj, 0, &[id].into()).unwrap();
    let err = replace_all_step(&mut session, &plugins, &picker, "coil_on", &Default::default(), &[]).unwrap_err();
    assert!(err.contains("released pages"), "{err}");
    assert_eq!(Project::clone(&session.prj), before);
    // Only a page held by another user.
    let mut session = Session::new(project(), None);
    let before = Project::clone(&session.prj);
    let held_id = session.prj.pages[0].symbols[0].id;
    let held_picker = Picker::new(&session.prj, 0, &[held_id].into()).unwrap();
    let held = BTreeSet::from([session.prj.pages[0].id]);
    let err = replace_all_step(&mut session, &plugins, &held_picker, "coil_on", &held, &[]).unwrap_err();
    assert!(err.contains("locked by other users"), "{err}");
    assert_eq!(Project::clone(&session.prj), before);

    // Selections of different symbols and a selection gone meanwhile are refused.
    let (prj, ids) = project_across_pages();
    let mut session = Session::new(prj, None);
    let before = Project::clone(&session.prj);
    let picker = Picker::new(&session.prj, 0, &[ids[0]].into()).unwrap();
    let mixed = Picker { current: None, ..picker };
    assert!(replace_all_step(&mut session, &plugins, &mixed, "coil_on", &Default::default(), &[]).is_err());
    assert_eq!(Project::clone(&session.prj), before);
    let picker = Picker::new(&session.prj, 0, &[ids[0]].into()).unwrap();
    let gone = Picker { ids: vec![ids[0], 999_999], ..picker };
    assert!(replace_all_step(&mut session, &plugins, &gone, "coil_on", &Default::default(), &[]).is_err());
    assert_eq!(Project::clone(&session.prj), before);
}

#[test]
fn the_count_of_all_placements_follows_the_project_and_the_held_pages() {
    let (prj, ids) = project_across_pages();
    let mut session = Session::new(prj, None);
    let mut picker = Picker::new(&session.prj, 0, &[ids[0]].into()).unwrap();
    let none = BTreeSet::new();
    let generation = session.prj.generation();
    assert_eq!(picker.count_all(&session.prj, generation, &none, &[]), 4, "pages 1, 2 and 4; not the released and the cover page");
    let held = BTreeSet::from([session.prj.pages[3].id]);
    assert_eq!(picker.count_all(&session.prj, generation, &held, &[]), 3);
    let plugins = Plugins::new(Vec::<String>::new());
    let one = Picker::new(&session.prj, 1, &[ids[2]].into()).unwrap();
    replace_step(&mut session, &plugins, &one, "coil_on").unwrap();
    assert_eq!(picker.count_all(&session.prj, generation, &held, &[]), 3, "counted once per generation");
    assert_eq!(picker.count_all(&session.prj, session.prj.generation(), &held, &[]), 2);
    let mixed = &mut Picker { current: None, ..Picker::new(&session.prj, 0, &[ids[0]].into()).unwrap() };
    assert_eq!(mixed.count_all(&session.prj, session.prj.generation(), &held, &[]), 0);
}

/// Holds the pages named `name` for a branch, as the project keeps them then.
fn hold(prj: &mut Project, name: &str) {
    use openecraft_core::{collab::held, forms::{ReportRoot, ViewDef}};
    prj.sync_device_ids();
    prj.forms.view_defs.push(ViewDef { name: "Kept".into(), root: ReportRoot::Page, filter: format!("page.name = \"{name}\""), working_section: true, ..Default::default() });
    let limit = held::take(prj, "sub", "Kept").unwrap();
    held::hold(&mut prj.subprojects, limit);
}

#[test]
fn replacing_all_leaves_out_what_a_section_keeps_and_says_why() {
    let (mut prj, ids) = project_across_pages();
    hold(&mut prj, "2");
    let plugins = Plugins::new(Vec::<String>::new());
    let mut session = Session::new(prj, None);
    let sections = [session.read_only()];
    // Page 4 is locked by another user besides.
    let mut held = sections[0].shut_pages(&session.prj);
    held.insert(session.prj.pages[3].id);
    let mut picker = Picker::new(&session.prj, 0, &[ids[0]].into()).unwrap();
    assert_eq!(picker.count_all(&session.prj, session.prj.generation(), &held, &sections), 2);
    let told = picker.outside.clone().unwrap();
    assert!(told.label().starts_with("1 on pages that working sections keep") && told.label().contains("Kept (sub)"), "{}", told.label());
    let steps = session.history.undo_steps();
    let (done, outside) = replace_all_step(&mut session, &plugins, &picker, "coil_on", &held, &sections).unwrap();
    assert_eq!((done.replaced, done.held, session.history.undo_steps()), (2, 2, steps + 1));
    let text = replaced_all_message("X", &done, outside.as_ref());
    assert!(text.contains("1 on pages locked by other users") && text.contains("1 on pages that working sections keep"), "{text}");
    assert_eq!(session.prj.pages[1].symbols[0].sym, "coil");
    // Nothing else left to replace: refused with the reason.
    let picker = Picker::new(&session.prj, 1, &[ids[2]].into()).unwrap();
    session.prj.test_edit().pages.retain(|p| p.name != "3");
    let err = replace_all_step(&mut session, &plugins, &picker, "coil_on", &held, &sections).unwrap_err();
    assert!(err.contains("Kept (sub)"), "{err}");
}

#[test]
fn a_symbol_is_exchanged_for_one_of_its_function_category_and_back() {
    let mut prj = project();
    let mut old = openecraft_core::symlib::from_def(openecraft_core::symbols::builtin("coil").unwrap(), &prj.symbols);
    old.retired = true;
    let retired = old.key.clone();
    prj.symbols.push(old);
    let id = ids(&prj)[0];
    prj.pages[0].symbols[0].sym = retired.clone();
    let mut session = Session::new(prj, None);
    let plugins = Plugins::new(Vec::<String>::new());
    let before = Project::clone(&session.prj);
    let mut picker = Picker::new(&session.prj, 0, &[id].into()).unwrap();
    assert!(picker.same_category && picker.same_pins);
    let coils = |p: &Picker| p.shown().iter().any(|c| c.key == "coil_on") && !p.shown().iter().any(|c| c.key == "heater");
    assert!(coils(&picker), "the copy is of the category of the symbol it copies");
    picker.same_category = false;
    assert!(picker.shown().iter().any(|c| c.key == "heater"));
    replace_step(&mut session, &plugins, &picker, "coil").unwrap();
    // The way back: undo, or the command by the key; the picker does not offer the retired symbol again.
    let back = Picker::new(&session.prj, 0, &[id].into()).unwrap();
    assert!(back.choices.iter().all(|c| c.key != retired));
    assert_eq!(replace_step(&mut session, &plugins, &back, &retired).unwrap(), 1);
    assert_eq!(session.prj.pages[0].symbols[0].sym, retired);
    session.undo();
    session.undo();
    assert_eq!(Project::clone(&session.prj), before);
}

#[test]
fn a_symbol_with_fewer_points_leaves_its_wire_open_until_the_exchange_is_undone() {
    use openecraft_core::symlib::{UserPin, UserSymbol};
    let mut prj = project();
    prj.symbols.push(UserSymbol { key: "user:one".into(), name: "One".into(), pins: vec![UserPin { label: "A1".into(), pos: p(0.0, -8.0), ..Default::default() }], ..Default::default() });
    let a2 = prj.symbol("coil").unwrap().pin_world(1, p(60.0, 100.0), 0, false);
    let id = prj.new_id();
    prj.pages[0].wires.push(Wire { id, a: a2, b: a2 + p(0.0, 20.0), ..Default::default() });
    let mut session = Session::new(prj, None);
    let plugins = Plugins::new(Vec::<String>::new());
    let before = Project::clone(&session.prj);
    let mut picker = Picker::new(&session.prj, 0, &[ids(&before)[0]].into()).unwrap();
    assert!(picker.shown().iter().all(|c| c.key != "user:one"), "only as many points at first");
    picker.same_pins = false;
    let one = picker.shown().into_iter().find(|c| c.key == "user:one").unwrap().clone();
    assert!(picker.pins_note(&one).unwrap().contains("stay open: 1"));
    replace_step(&mut session, &plugins, &picker, "user:one").unwrap();
    assert_eq!(session.prj.pages[0].symbols[0].pins.len(), 1);
    assert!(session.prj.pages[0].wires.iter().any(|w| w.id == id && w.a.same(a2)), "the wire stays where it was, open");
    session.undo();
    assert_eq!(Project::clone(&session.prj), before);
}
