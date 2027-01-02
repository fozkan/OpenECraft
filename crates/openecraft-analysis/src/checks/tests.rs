use super::*;
use openecraft_core::checks::*;

#[test]
fn a_removed_function_part_is_reported_at_its_symbol() {
    let mut prj = Project::default();
    let mut s = openecraft_core::model::SymbolInst { id: 900, sym: "coil".into(), tag: "-K1".into(), ..Default::default() };
    s.values.insert("function.part_number".into(), "OLD.PART".into());
    prj.pages[0].symbols.push(s);
    let issues = check_function_parts(&prj);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].severity, Severity::Error);
    assert!(issues[0].message().contains("OLD.PART"));
    prj.devices.entry("-K1".into()).or_default().parts.push(openecraft_core::model::PartRef { number: "OLD.PART".into(), count: 1, total:false, ..Default::default() });
    assert!(check_function_parts(&prj).is_empty());
}
use openecraft_core::sample::demo_project;

#[test]
fn part_numbers_that_differ_only_in_case_are_reported_once_per_group() {
    let part = |number: &str| openecraft_core::model::Part { number: number.into(), ..Default::default() };
    let mut prj = demo_project();
    let check = builtin().into_iter().find(|c| c.name == "part_number_case").expect("registered");
    let run = |prj: &Project| (check.run)(prj, &openecraft_core::analysis::Analysis::build(prj)).unwrap();
    assert!(run(&prj).is_empty());
    prj.parts.extend(["SIE.3RT2015", "Sie.3rt2015", "PX.A-1", "PX.A-2", "SIE.3RT2015", "px.a-1", "Ü.1", "ü.1", "STRASSE-1", "Straße-1"].map(part));
    let issues = run(&prj);
    let messages: Vec<String> = issues.iter().map(|i| i.message()).collect();
    assert_eq!(issues.len(), 4, "{messages:?}");
    assert!(issues.iter().all(|i| i.severity == Severity::Warning && i.target.is_none()));
    assert!(messages[0].contains("SIE.3RT2015, Sie.3rt2015") && !messages[0].contains("SIE.3RT2015, Sie.3rt2015, SIE"), "{}", messages[0]);
    assert!(messages[1].contains("PX.A-1, px.a-1") && !messages[1].contains("A-2"), "{}", messages[1]);
    assert!(messages[2].contains("Ü.1, ü.1"), "{}", messages[2]);
    assert!(messages[3].contains("STRASSE-1, Straße-1"), "{}", messages[3]);
    prj.parts.retain(|p| !["Sie.3rt2015", "px.a-1", "ü.1", "Straße-1"].contains(&p.number.as_str()));
    assert!(run(&prj).is_empty());
}

#[test]
fn values_at_levels_no_longer_allowed_are_reported_with_the_fix_that_removes_them() {
    use openecraft_core::properties::{define, set_project_default, ObjectClass, PropDef};
    let mut prj = Project::default();
    let d = PropDef { key: "user.zone".into(), name: "Zone".into(), class: ObjectClass::Device, ..Default::default() };
    define(&mut prj, d.clone()).unwrap();
    set_project_default(&mut prj, "user.zone", "P").unwrap();
    let check = builtin().into_iter().find(|c| c.name == "values_at_disallowed_levels").expect("registered");
    assert_eq!(check.trade, "", "a check of the property definitions runs under a scheme of any trade");
    let run = |prj: &Project| (check.run)(prj, &openecraft_core::analysis::Analysis::build(prj)).unwrap();
    assert!(run(&prj).is_empty(), "the project level is allowed");
    define(&mut prj, PropDef { override_levels: vec!["object".into()], ..d }).unwrap();
    let issues = run(&prj);
    assert_eq!(issues.len(), 1);
    assert_eq!((issues[0].severity, issues[0].message()), (Severity::Warning, "user.zone keeps values for the project that its definition no longer allows (1 in all)".to_string()));
    let fix = issues[0].fix.as_ref().expect("a quick fix");
    assert_eq!((fix.command.as_str(), &fix.args), ("remove_disallowed_values", &serde_json::json!({})));
    openecraft_core::properties::remove_disallowed_values(&mut prj);
    assert!(run(&prj).is_empty());
}

#[test]
fn the_expensive_formats_check_fires_above_its_limit_only() {
    use openecraft_core::block_format::EXPENSIVE_STEPS;
    use openecraft_core::properties::{define, FormatDef, Group, ObjectClass, PropDef};
    let block = |key: &str, items: usize| PropDef {
        key: key.into(),
        name: key.into(),
        class: ObjectClass::Device,
        group: Group::User,
        override_levels: vec!["library".into()],
        format: FormatDef { text: format!("join(\",\", {})", vec!["1"; items].join(", ")), ..Default::default() },
        ..Default::default()
    };
    let mut prj = Project::default();
    define(&mut prj, block("user.cheap", 100)).unwrap();
    assert!(check_expensive_formats(&prj.property_db).is_empty());
    define(&mut prj, block("user.dear", EXPENSIVE_STEPS as usize)).unwrap();
    let issues = check_expensive_formats(&prj.property_db);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].severity, Severity::Warning);
    assert!(issues[0].message().contains("user.dear"), "{}", issues[0].message());
    // It is a registered check of the built-in list.
    let check = builtin().into_iter().find(|c| c.name == "expensive_formats").expect("registered");
    let an = openecraft_core::analysis::Analysis::build(&prj);
    assert_eq!((check.run)(&prj, &an).unwrap().len(), 1);
    // A format of a quarter of the limit is not flagged.
    let mut prj = Project::default();
    define(&mut prj, block("user.cheap", EXPENSIVE_STEPS as usize / 4)).unwrap();
    assert!(check_expensive_formats(&prj.property_db).is_empty());
}

#[test]
fn built_in_checks_have_unique_snake_case_names() {
    let checks = builtin();
    let mut names = std::collections::HashSet::new();
    for c in &checks {
        assert!(c.name.chars().all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_'), "{}", c.name);
        assert!(names.insert(c.name.clone()), "duplicate check {}", c.name);
        assert!(!c.title.is_empty());
    }
    assert!(checks.len() > 20);
}

#[test]
fn build_leaves_the_issues_to_the_checks() {
    let prj = demo_project();
    assert!(Analysis::build(&prj).issues.is_empty());
    let an = crate::checked_analysis(&prj);
    assert_eq!(an.issues.len(), run_builtin(&prj, &an).len());
    assert!(an.issues.windows(2).all(|w| w[0].severity <= w[1].severity), "sorted by severity");
}

#[test]
fn check_schemes_are_exchanged_without_the_accepted_messages() {
    let mut a = openecraft_core::sample::demo_project();
    a.check_settings.disabled.push("cables".into());
    a.check_settings.levels.insert("devices.abc123".into(), openecraft_core::model::checks::Level::Info);
    a.check_settings.accepted.push(openecraft_core::model::checks::Accepted { id: "x".into(), message: "m".into(), ..Default::default() });
    let json = scheme_json(&a);
    assert!(!json.contains("accepted"));
    let mut b = openecraft_core::sample::demo_project();
    b.check_settings.accepted.push(openecraft_core::model::checks::Accepted { id: "y".into(), ..Default::default() });
    apply_scheme(&mut b, &json).unwrap();
    assert_eq!(b.checks().disabled_checks(), vec!["cables".to_string()]);
    assert_eq!(b.checks().message_levels().len(), 1);
    assert_eq!(b.check_settings.accepted.len(), 1, "own acceptances stay");
    assert!(apply_scheme(&mut b, "[1, 2]").is_err());
}

/// Regression: a project file or any other JSON object was taken as an empty scheme
/// and switched every check on again.
#[test]
fn other_json_objects_are_no_check_scheme() {
    let mut prj = openecraft_core::sample::demo_project();
    prj.check_settings.disabled.push("cables".into());
    let project_file = serde_json::to_string(&openecraft_core::sample::demo_project()).unwrap();
    for json in [project_file.as_str(), r#"{"name": "x"}"#, "5"] {
        let err = apply_scheme(&mut prj, json).unwrap_err();
        assert!(err.contains("Not a check scheme"), "{err}");
    }
    assert_eq!(prj.checks().disabled_checks(), vec!["cables".to_string()], "unchanged");
    apply_scheme(&mut prj, "{}").unwrap();
    assert!(prj.checks().disabled_checks().is_empty(), "an empty scheme switches every check on");
}

#[test]
fn a_wire_ending_in_empty_space_is_reported() {
    let mut prj = demo_project();
    let open = |prj: &Project| {
        let an = crate::checked_analysis(prj);
        run_builtin(prj, &an).iter().filter(|i| i.message().starts_with("Wire ends open")).count()
    };
    assert_eq!(open(&prj), 0);
    let pi = prj.pages.iter().position(|p| p.kind == PageKind::Schematic && !p.wires.is_empty()).unwrap();
    let id = prj.new_id();
    prj.pages[pi].wires.push(Wire { id, a: openecraft_core::geom::p(300.0, 200.0), b: openecraft_core::geom::p(320.0, 200.0), ..Default::default() });
    assert_eq!(open(&prj), 2, "both ends of a lone wire");
    let an = crate::checked_analysis(&prj);
    let issue = run_builtin(&prj, &an).into_iter().find(|i| i.message().starts_with("Wire ends open")).unwrap();
    assert_eq!(issue.severity, Severity::Warning);
    assert_eq!(issue.target, Some((pi, id)));
}

#[test]
fn poles_drawn_one_by_one_are_one_device() {
    let mut prj = demo_project();
    let twice = |prj: &Project| {
        let idx = openecraft_core::index::Index::build(prj);
        let nl = openecraft_core::netlist::Netlist::build(prj, true);
        check(prj, &idx, &nl).iter().filter(|i| i.message().starts_with("=") || i.message().contains("main function placed")).map(|i| i.message()).collect::<Vec<_>>()
    };
    assert!(twice(&prj).is_empty());
    // A second breaker -F1: its part has one breaker function.
    let pi = prj.pages.iter().position(|p| p.symbols.iter().any(|s| s.tag == "-F1")).unwrap();
    let mut second = prj.pages[pi].symbols.iter().find(|s| s.tag == "-F1").unwrap().clone();
    second.id = prj.new_id();
    second.pos = openecraft_core::geom::p(360.0, 200.0);
    prj.pages[pi].symbols.push(second);
    assert_eq!(twice(&prj), ["-F1: main function placed 2 times"]);
    // Two breakers in the parts of -F1: two poles of one device.
    prj.devices.get_mut("-F1").unwrap().parts[0].count = 2;
    assert!(twice(&prj).is_empty());
    // Not when the second is of another kind.
    prj.pages[pi].symbols.last_mut().unwrap().sym = "fuse".into();
    assert_eq!(twice(&prj), ["-F1: main function placed 2 times"]);
}

#[test]
fn a_duct_too_small_for_its_wires_is_an_error() {
    let mut prj = Project::default();
    let mut e = openecraft_core::panel::Enclosure { name: "+A".into(), ..Default::default() };
    e.items.push(openecraft_core::panel::PanelItem { id: 7, kind: openecraft_core::panel::ItemKind::Duct, x: 0.0, y: 0.0, w: 400.0, h: 40.0, d: 60.0, ..Default::default() });
    prj.layout.enclosures.push(e);
    let fill = |diameters: Vec<f32>| openecraft_core::panel::DuctFill { enclosure: 0, duct: 7, capacity: 2400.0, percent: 10.0, from: 0.0, to: 100.0, wires: diameters.len(), total_wires: diameters.len(), diameters };
    // Two 28.7 mm wires on top of each other need 57.6 mm, the duct is 55.5 deep inside.
    let issues = check_duct_fill(&prj, &[fill(vec![28.7, 28.7])]);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].severity, Severity::Error);
    assert!(issues[0].message().starts_with("+A: cable duct at ") && issues[0].message().contains("its 2 wires cannot be routed"), "{}", issues[0].message());
    assert!(check_duct_fill(&prj, &[fill(vec![28.7])]).is_empty());
}

#[test]
fn wires_a_clamp_does_not_take_are_reported() {
    let mut prj = demo_project();
    let an = crate::checked_analysis(&prj);
    assert!(builtin().iter().any(|c| c.name == "clamp_wires"));
    assert!(check_clamp_wires(&prj, &an.connections).is_empty(), "the catalog parts give no limits");
    // A device end of a connection whose device has a part.
    let end = an
        .connections
        .iter()
        .flat_map(|c| [c.a, c.b])
        .find(|e| {
            let s = &prj.pages[e.page].symbols[e.sym];
            let named = s.pins.get(e.pin).is_some_and(|p| !p.is_empty());
            named && prj.symbol(&s.sym).is_some_and(|d| d.func.has_tag() && d.func != Func::Terminal) && !openecraft_core::parts::device_parts(&prj, None, &s.tag).is_empty()
        })
        .unwrap();
    let s = prj.pages[end.page].symbols[end.sym].clone();
    let pin = s.pins[end.pin].clone();
    let mut part = openecraft_core::parts::device_parts(&prj, None, &s.tag)[0].clone().into_owned();
    part.connection_points = vec![openecraft_parts::ConnectionPoint { pin: pin.clone(), min_cross_section: 0.5, max_cross_section: 2.5, max_wires: 1, ..Default::default() }];
    prj.parts.retain(|p| p.number != part.number);
    prj.parts.push(part);
    // Three wires at the point: one fits, one too thick, one too thin.
    let far = an.connections.iter().flat_map(|c| [c.a, c.b]).find(|e| clamp_at(&prj, *e).is_none()).unwrap();
    let wire = |cs: &str| openecraft_core::netlist::Connection { a: end, b: far, cross_section: cs.into(), ..an.connections[0].clone() };
    let issues: Vec<String> = check_clamp_wires(&prj, &[wire("1.5"), wire("4 mm²"), wire("0,25")]).iter().map(|i| i.message()).collect();
    let at = format!("{}:{pin}", s.tag);
    assert_eq!(
        issues,
        [
            format!("{at}: 3 wires end there, the connection point takes 1"),
            format!("{at}: a wire of 4 mm² is thicker than the connection point takes (at most 2.5 mm²)"),
            format!("{at}: a wire of 0.25 mm² is thinner than the connection point takes (at least 0.5 mm²)"),
        ]
    );
    assert!(check_clamp_wires(&prj, &[wire("1.5")]).is_empty());
}

/// #2413: the limits of the part of the strip were checked at a terminal with a part of its own.
#[test]
fn the_clamps_of_a_terminal_are_those_of_its_own_part() {
    use openecraft_core::strips::{own_parts, terminals};
    let mut prj = demo_project();
    let mut part = openecraft_core::strips::terminal_part(&prj, "-X1", false).unwrap().into_owned();
    part.number = "OWN.TB".into();
    part.connection_points = ["1", "2"].map(|pin| openecraft_parts::ConnectionPoint { pin: pin.into(), max_wires: 1, ..Default::default() }).into();
    prj.parts.push(part);
    let list = terminals(&prj, "-X1");
    own_parts::set_part(&mut prj, &Default::default(), "-X1", Some(&[list[1].id]), Some("OWN.TB")).unwrap();
    let limited = |t: &openecraft_core::strips::Terminal| clamp_at(&prj, PinRef { page: t.page, sym: t.sym, pin: 0 }).is_some();
    assert_eq!(list.iter().map(limited).collect::<Vec<_>>(), [false, true, false, false]);
    // Terminal 3 on the block of terminal 2 has the part of that block.
    let upper = &mut prj.pages[list[2].page].symbols[list[2].sym];
    (upper.level, upper.block) = (Some(2), list[1].id);
    let limited = |t: &openecraft_core::strips::Terminal| clamp_at(&prj, PinRef { page: t.page, sym: t.sym, pin: 0 }).is_some();
    assert_eq!(list.iter().map(limited).collect::<Vec<_>>(), [false, true, true, false]);
}

#[test]
fn wire_ends_without_a_fitting_ferrule_are_reported() {
    let mut prj = openecraft_core::sample::demo_project();
    let an = crate::checked_analysis(&prj);
    assert!(!an.wiring.is_empty());
    assert!(check_ferrule_sizes(&prj, &an.ends, &an.wiring).is_empty());
    // AWG and in-between sizes take the next larger ferrule: nothing to report.
    let mut wiring = an.wiring.clone();
    wiring[0].cross_section = "14 AWG".into();
    wiring[1].cross_section = "2.08 mm²".into();
    assert!(check_ferrule_sizes(&prj, &an.ends, &wiring).is_empty());
    // Larger than the largest ferrule: both ends of the wire.
    wiring[0].cross_section = "185 mm²".into();
    let issues = check_ferrule_sizes(&prj, &an.ends, &wiring);
    assert_eq!(issues.len(), 2, "{issues:?}");
    assert!(issues[0].message().contains("185 mm²") && issues[0].message().contains(&wiring[0].from), "{}", issues[0].message());
    // Without ferrules there is nothing missing.
    prj.layout.ferrules = false;
    assert!(check_ferrule_sizes(&prj, &an.ends, &wiring).is_empty());
}

/// -X1:1 drawn on levels 1, 2 and 3 of one block (levels on the symbols).
fn stacked_terminals() -> Project {
    let mut prj = demo_project();
    let first = openecraft_core::strips::terminals(&prj, "-X1")[0].clone();
    for (dx, level) in [(200.0, 2), (240.0, 3)] {
        let mut sym = prj.pages[first.page].symbols[first.sym].clone();
        sym.id = prj.new_id();
        sym.pos.x += dx;
        sym.level = Some(level);
        prj.pages[first.page].symbols.push(sym);
    }
    prj
}

#[test]
fn the_levels_of_one_block_are_no_designation_used_twice() {
    let prj = stacked_terminals();
    let an = crate::checked_analysis(&prj);
    // Only the copies' own connection points are open (they have no wires).
    let messages: Vec<String> = an.issues.iter().filter(|i| i.severity != Severity::Info).map(|i| i.message()).filter(|m| !m.starts_with("Open connection point -X1:1@")).collect();
    let plain: Vec<String> = crate::checked_analysis(&demo_project()).issues.iter().filter(|i| i.severity != Severity::Info).map(|i| i.message()).collect();
    assert_eq!(messages, plain, "a stacked block adds no warning");
    // The same key twice is reported.
    let mut twice = stacked_terminals();
    let top = openecraft_core::strips::terminals(&twice, "-X1").into_iter().find(|t| t.key == "1@3").unwrap();
    let mut copy = twice.pages[top.page].symbols[top.sym].clone();
    copy.id = twice.new_id();
    copy.pos.x += 40.0;
    twice.pages[top.page].symbols.push(copy);
    let an = crate::checked_analysis(&twice);
    assert!(an.issues.iter().any(|i| i.message().contains("designation '1@3' used more than once")));
}

#[test]
fn the_clamps_of_two_levels_are_apart() {
    let mut prj = stacked_terminals();
    let mut part = openecraft_core::strips::terminal_part(&prj, "-X1", false).unwrap().into_owned();
    part.connection_points = vec![openecraft_parts::ConnectionPoint { pin: "1".into(), min_cross_section: 0.5, max_cross_section: 2.5, max_wires: 1, ..Default::default() }];
    prj.parts.retain(|p| p.number != part.number);
    prj.parts.push(part);
    let an = crate::checked_analysis(&prj);
    let ends: Vec<PinRef> = openecraft_core::strips::terminals(&prj, "-X1").into_iter().filter(|t| t.label == "1").take(2).map(|t| PinRef { page: t.page, sym: t.sym, pin: 0 }).collect();
    let far = an.connections.iter().flat_map(|c| [c.a, c.b]).find(|e| clamp_at(&prj, *e).is_none()).unwrap();
    let wire = |a| openecraft_core::netlist::Connection { a, b: far, cross_section: "1.5".into(), ..an.connections[0].clone() };
    // One wire at level 1 and one at level 2: each clamp takes one.
    assert!(check_clamp_wires(&prj, &[wire(ends[0]), wire(ends[1])]).is_empty());
    assert_eq!(clamp_at(&prj, ends[1]).unwrap().0, "-X1:1@2 (1)");
}

/// The clamps of a terminal go by the place of their connection points: a terminal with
/// two clamps a side (term_4) has pins 0 and 1 at the top (side 1) and 2 and 3 at the
/// bottom (side 2), named 1.1, 1.2, 2.1, 2.2; a plain terminal has sides 1 and 2.
#[test]
fn terminal_clamps_go_by_the_place_of_their_pins() {
    let prj = openecraft_core::sample::demo_project();
    let four = prj.symbol("term_4").unwrap();
    assert_eq!((0..4).map(|p| terminal_side(&four, p)).collect::<Vec<_>>(), [1, 1, 2, 2]);
    assert_eq!((0..4).map(|p| clamp_name(&four, p)).collect::<Vec<_>>(), ["1.1", "1.2", "2.1", "2.2"]);
    let two = prj.symbol("term").unwrap();
    assert_eq!((0..2).map(|p| clamp_name(&two, p)).collect::<Vec<_>>(), ["1", "2"]);
}

/// A device with an accessory whose number holds a placeholder the template does not define: it fits none of the
/// device's parts.
fn with_a_loose_accessory(prj: &mut Project) {
    let number = "ZZ.ACC-{size}";
    prj.parts.push(openecraft_core::parts::Part { number: number.into(), accessory: true, ..Default::default() });
    prj.devices.entry("-ZZ-F1".into()).or_default().parts.push(openecraft_core::model::PartRef { number: number.into(), count: 1, total: false, ..Default::default() });
}

/// A device whose part lacks the accessory it requires (roadmap 2.22).
fn with_a_missing_required_accessory(prj: &mut Project) {
    use openecraft_core::parts::Part;
    prj.parts.push(Part { number: "ZZ.K".into(), required_accessories: vec!["ZZ.AUX".into()], ..Default::default() });
    prj.parts.push(Part { number: "ZZ.AUX".into(), accessory: true, fits: vec!["ZZ.K".into()], ..Default::default() });
    let id = prj.new_id();
    prj.devices.entry("-ZZ-K1".into()).or_default().parts.push(openecraft_core::model::PartRef { number: "ZZ.K".into(), id, ..Default::default() });
}

/// A circuit breaker in the device list alone (roadmap 2.16).
fn with_a_breaker_without_a_symbol(prj: &mut Project) {
    let part = openecraft_core::model::PartRef { number: "GEN.MPS-2.5-4A".into(), count: 1, ..Default::default() };
    prj.devices.entry("-ZZ-Q1".into()).or_default().parts.push(part);
}

fn with_its_symbol_placed(prj: &mut Project) {
    let mut symbol = SymbolInst { id: prj.new_id(), sym: "cb3".into(), ..Default::default() };
    symbol.set_tag("-ZZ-Q1");
    let page = prj.pages.iter().position(|p| prj.analysed(p)).unwrap();
    prj.pages[page].symbols.push(symbol);
}

/// Switched-off content counts for no check (roadmap 2.23): the device is listed again.
fn with_its_symbol_switched_off(prj: &mut Project) {
    use openecraft_core::options;
    let id = prj.pages.iter().flat_map(|p| &p.symbols).find(|s| s.tag == "-ZZ-Q1").unwrap().id;
    options::define(prj, "ZZ", "", "").unwrap();
    options::assign(prj, "ZZ", &[id]).unwrap();
    options::set_active(prj, "ZZ", false).unwrap();
}

/// The template defines the placeholder of [`with_a_loose_accessory`]: the accessory is not reported.
fn with_the_placeholder_defined(prj: &mut Project) {
    prj.template.parameters.push(openecraft_core::model::project_template::TemplateParameter { name: "size".into(), ..Default::default() });
}

/// The pins of the plug `-X11`, as (page, symbol).
fn pins_of_x11(prj: &Project) -> Vec<(usize, usize)> {
    prj.pages.iter().enumerate().flat_map(|(pi, p)| p.symbols.iter().enumerate().filter(|(_, s)| s.tag == "-X11").map(move |(si, _)| (pi, si))).collect()
}

fn with_a_pin_placed_twice(prj: &mut Project) {
    let (pi, si) = pins_of_x11(prj)[0];
    let mut pin = prj.pages[pi].symbols[si].clone();
    pin.id = prj.new_id();
    prj.pages[pi].symbols.push(pin);
}

fn with_a_pin_the_part_lacks(prj: &mut Project) {
    let (pi, si) = pins_of_x11(prj)[1];
    prj.pages[pi].symbols[si].label = "99".into();
}

/// The first busbar system with the bars 30 mm apart instead of 60: the devices on it do not fit.
fn with_busbars_apart(prj: &mut Project) {
    let bar = prj.layout.enclosures.iter_mut().flat_map(|e| e.items.iter_mut()).find(|i| i.kind == openecraft_core::panel::ItemKind::Busbar).unwrap();
    (bar.y, bar.h) = (bar.y + 30.0, 90.0);
}

fn with_separated_cabinets(prj: &mut Project) {
    prj.layout.enclosures.iter_mut().for_each(|e| e.separation = Some(openecraft_core::model::panel::Separation::Form4b));
}

/// Four partitions in the cabinets: their temperature rise cannot be calculated.
fn with_partitioned_cabinets(prj: &mut Project) {
    prj.layout.enclosures.iter_mut().for_each(|e| e.climate.partitions = 4);
}

fn with_a_supply_that_is_too_small(prj: &mut Project) {
    prj.electrical.supply.rated_current = 0.1;
}

/// A motor whose device is set to more than its circuit carries.
fn with_a_motor_set_to_900_a(prj: &mut Project) {
    let motor = |s: &&SymbolInst| !s.tag.is_empty() && openecraft_core::functions::kind_of(prj, s) == Some(openecraft_core::parts::FnKind::Motor3);
    let tag = prj.pages.iter().flat_map(|pg| &pg.symbols).find(motor).unwrap().tag.clone();
    openecraft_core::properties::set(prj, &openecraft_core::properties::Object::Device(tag), "device.rated_current", "900 A").unwrap();
}

/// A circuit breaker without function templates behind an auxiliary contact that is the main part of the device.
fn with_an_auxiliary_contact_as_the_main_part_of_a_breaker(prj: &mut Project) {
    let breaker = |s: &&SymbolInst| !s.tag.is_empty() && openecraft_core::functions::kind_of(prj, s) == Some(openecraft_core::parts::FnKind::Breaker1);
    let tag = prj.pages.iter().flat_map(|pg| &pg.symbols).find(breaker).unwrap().tag.clone();
    let part = openecraft_core::sizing::device_parts(prj, &tag)[0].clone().into_owned();
    prj.parts.retain(|p| p.number != part.number);
    prj.parts.push(openecraft_parts::Part { functions: Vec::new(), ..part });
    prj.parts.push(openecraft_parts::Part { number: "AUX".into(), ..Default::default() });
    let id = prj.new_id();
    let rows = &mut prj.devices.get_mut(&tag).unwrap().parts;
    rows.insert(0, openecraft_parts::PartRef { number: "AUX".into(), id, count: 1, ..Default::default() });
    rows[1].role = openecraft_parts::PartRole::Further;
}

/// The same device with the roles the other way round, the order of its parts kept.
fn with_the_breaker_as_the_main_part(prj: &mut Project) {
    let device = prj.devices.values_mut().find(|d| d.parts.first().is_some_and(|r| r.number == "AUX")).unwrap();
    (device.parts[0].role, device.parts[1].role) = (openecraft_parts::PartRole::Further, openecraft_parts::PartRole::Main);
}

/// Every assembly rated 1 A: more flows in than it is rated for.
fn with_assemblies_rated_1_a(prj: &mut Project) {
    prj.layout.enclosures.iter_mut().for_each(|e| e.ratings.current = 1.0);
}

/// The busbar systems of the project's parts without their short-circuit withstand data.
fn with_busbars_without_withstand_data(prj: &mut Project) {
    for p in prj.parts.iter_mut().filter(|p| p.number.starts_with("GEN.BB-")) {
        p.tech_data = p.tech_data.lines().filter(|l| !l.contains("withstand")).collect::<Vec<_>>().join("\n");
    }
}

/// An active customer rule set that wants a surge protective device and a part no device has.
fn with_a_strict_rule_set(prj: &mut Project) {
    use openecraft_core::rules::{Check, Level, LimitOverrides, Op, RuleSet, Scope};
    prj.electrical.rule_sets.push(RuleSet {
        id: "zz".into(),
        name: "ZZ".into(),
        active: true,
        limits: LimitOverrides { surge_protection: Some(true), ..Default::default() },
        checks: vec![Check::new(Scope::Device, &[("tag", Op::NotEmpty, "")], ("part", Op::Equals, "ZZ.NONE"), Level::Info, "Devices must have the part ZZ.NONE")],
        ..Default::default()
    });
}

/// A connection point of a device's part that takes no wire thinner than 100 mm².
fn with_a_clamp_for_thick_wires(prj: &mut Project) {
    let an = Analysis::build(prj);
    let (tag, pin) = an
        .connections
        .iter()
        .flat_map(|c| [c.a, c.b])
        .find_map(|e| {
            let s = &prj.pages[e.page].symbols[e.sym];
            let pin = s.pins.get(e.pin).filter(|p| !p.is_empty())?;
            let device = prj.symbol(&s.sym).is_some_and(|d| d.func.has_tag() && !matches!(d.func, Func::Terminal | Func::Potential | Func::Interruption));
            (device && !openecraft_core::parts::device_parts(prj, None, &s.tag).is_empty()).then(|| (s.tag.clone(), pin.clone()))
        })
        .expect("a device end with a part");
    let mut part = openecraft_core::parts::device_parts(prj, None, &tag)[0].clone().into_owned();
    part.connection_points = vec![openecraft_parts::ConnectionPoint { pin, min_cross_section: 100.0, ..Default::default() }];
    prj.parts.retain(|p| p.number != part.number);
    prj.parts.push(part);
}

fn with_a_potential_defined_twice(prj: &mut Project) {
    let def = openecraft_core::model::potentials::PotentialDef { name: "ZZ".into(), ..Default::default() };
    prj.potentials.extend([def.clone(), def]);
}

/// Examples with what none has for the checks of the busbars, the separation, the temperature rise, the plugs, the
/// connectors, the accessories, the assembly ratings and the busbar ratings.
fn with_what_the_checks_of_the_layout_and_the_plugs_find() -> Vec<(String, Project)> {
    let mut cabinets = openecraft_core::sample::example("building_services").unwrap();
    [with_busbars_apart, with_separated_cabinets, with_partitioned_cabinets].iter().for_each(|edit| edit(&mut cabinets));
    let mut distribution = openecraft_core::sample::example("industrial_main_distribution").unwrap();
    [with_assemblies_rated_1_a, with_busbars_without_withstand_data].iter().for_each(|edit| edit(&mut distribution));
    let mut plugs = openecraft_core::sample::example("connector_handling").unwrap();
    let built = plugs.clone();
    [with_a_pin_placed_twice, with_a_pin_the_part_lacks, with_a_loose_accessory].iter().for_each(|edit| edit(&mut plugs));
    // As an edit step: the core of the connection the second pin splits goes back onto its wire.
    openecraft_core::line::follow(&mut plugs, &built, None);
    vec![
        ("building services with busbars apart and separated, partitioned cabinets".into(), cabinets),
        ("connector handling with a pin twice, a pin the part lacks and a loose accessory".into(), plugs),
        ("industrial main distribution with assemblies rated 1 A and busbars without withstand data".into(), distribution),
    ]
}

#[test]
fn the_checks_of_the_layout_the_plugs_and_the_loads_are_kept_by_an_unrelated_edit_and_run_again_after_an_edit_of_what_they_read() {
    use openecraft_core::sample::{demo_project, example};
    // Each check with a project that has none of its issues and the edits of what it reads that make them, one after the
    // other. The cases run side by side: each analysis of building_services takes seconds.
    let cases: Vec<Case> = vec![
        ("accessories", demo_project, vec![with_a_loose_accessory, with_the_placeholder_defined]),
        ("required_accessories", demo_project, vec![with_a_missing_required_accessory]),
        ("main_functions", demo_project, vec![with_a_breaker_without_a_symbol, with_its_symbol_placed, with_its_symbol_switched_off]),
        ("busbars", || example("building_services").unwrap(), vec![with_busbars_apart]),
        ("potentials", demo_project, vec![with_a_potential_defined_twice]),
        ("plugs", || example("connector_handling").unwrap(), vec![with_a_pin_placed_twice]),
        ("connectors", || example("connector_handling").unwrap(), vec![with_a_pin_the_part_lacks]),
        ("temperature_rise", || example("building_services").unwrap(), vec![with_partitioned_cabinets]),
        ("separation", || example("building_services").unwrap(), vec![with_separated_cabinets]),
        ("loads", || example("star_delta_starter").unwrap(), vec![with_a_supply_that_is_too_small, with_a_motor_set_to_900_a]),
        ("short_circuit", demo_project, vec![with_an_auxiliary_contact_as_the_main_part_of_a_breaker, with_the_breaker_as_the_main_part]),
    ];
    openecraft_core::parallel::par_map(&cases, |&(name, project, ref edits)| {
        let mut prj = project();
        let all = builtin();
        let check = all.iter().find(|c| c.name == name).unwrap();
        assert!(matches!(&check.reads, openecraft_core::ext::Reads::Declared(d) if !d.areas.is_empty()), "{name} declares its areas");
        let mut cache = openecraft_core::analysis::QueryDb::default();
        let first = ask(&mut cache, check, &prj);
        let ran = cache.checks_mut().recomputed();
        // The project info, the revisions, the report blocks and the counter of ids are not read.
        prj.info.name.push('x');
        prj.revisions.push(Default::default());
        prj.report_blocks.push(Default::default());
        prj.next_id += 10;
        assert_eq!(ask(&mut cache, check, &prj), first, "{name}");
        assert_eq!(cache.checks_mut().recomputed(), ran, "{name}: nothing it reads changed");
        let (mut before, mut ran) = (first, ran);
        for edit in edits {
            edit(&mut prj);
            let found = ask(&mut cache, check, &prj);
            assert_ne!(found, before, "{name}: the edit changes its issues");
            assert_eq!(cache.checks_mut().recomputed(), ran + 1, "{name}: computed again");
            (before, ran) = (found, ran + 1);
        }
    });
}

/// The functions of the checks that declare their areas, on the whole project (as they ran when they read
/// everything).
fn on_the_whole_project(name: &str, prj: &Project, an: &Analysis) -> Vec<Issue> {
    match name {
        "devices" => check(prj, &an.index, &an.netlist),
        "jumpered_open_points" => open_points(prj, &an.netlist, true),
        "accessories" => check_accessories(prj, &an.index),
        "required_accessories" => check_required_accessories(prj, &an.index),
        "main_functions" => check_main_functions(prj, &an.index),
        "busbars" => openecraft_core::panel::busbars::problems(prj, &an.netlist),
        "potentials" => check_potentials(prj, &an.netlist, &an.open),
        "plugs" => openecraft_core::plugs::problems(prj).into_iter().map(|(message, target)| Issue::plain(Severity::Warning, message, target)).collect(),
        "connectors" => openecraft_core::pinout::problems(prj, &an.connections),
        "temperature_rise" => openecraft_core::climate::rise::problems(prj),
        "separation" => openecraft_core::panel::separation::problems(prj, &an.netlist),
        "loads" => openecraft_core::loads::problems(prj, &an.netlist),
        "motor_rotation" => check_motor_rotation(prj, &an.netlist),
        "cable_sizing" => openecraft_core::sizing::problems(prj, &an.netlist, &an.open, &an.connections, &openecraft_core::shortcircuit::rated_bars(prj, &an.netlist)),
        "short_circuit" => openecraft_core::shortcircuit::problems(prj, &an.netlist, &an.connections),
        "terminal_clamps" => check_terminal_clamps(prj, &an.connections, &an.ends),
        "installation" => openecraft_core::installation::problems(prj, &an.netlist, &an.connections, Some(&|k: &str| an.routing.routed_length(k))),
        "assembly_ratings" => openecraft_core::assembly::problems(prj, &an.netlist, &an.connections),
        "busbar_ratings" => openecraft_core::shortcircuit::busbar_problems(prj, &an.netlist, &an.connections, &openecraft_core::shortcircuit::busbar_systems(prj, &an.netlist)),
        "emc" => openecraft_core::emc::problems(prj, &an.netlist, &an.connections),
        "rule_sets" => openecraft_core::rules::problems(prj, &an.netlist, &an.connections),
        "clamp_wires" => check_clamp_wires(prj, &an.connections),
        "single_line" => openecraft_core::singleline::problems(prj, &an.index, &an.netlist).into_iter().map(|(severity, message, target)| Issue::plain(severity, message, target)).collect(),
        "twin_ferrules" => check_twin_ferrules(prj, &an.ends),
        "open_wire_ends" => check_open_wire_ends(prj, &an.open),
        "orphan_definition_point" => check_orphan_points(prj),
        "cable_cores" => check_cable_cores(prj, &an.open, &an.connections),
        "core_count_mismatch" => check_core_count(prj),
        "cable_voltage" => openecraft_core::cable_voltage::problems(prj, &an.connections),
        "conflicting_definition_points" => [openecraft_core::conndef::conflicts(prj, &an.open), openecraft_core::conndef::drawn_plans(prj, &an.connections)].concat(),
        "wiring_order" => [openecraft_core::panel::shorten::unordered(prj, &an.open, &an.connections), openecraft_core::conndef::changed_released(prj, &an.open)].concat(),
        "fluid_and_process" => check_fluid_and_process(prj, &an.index, &an.open, &an.routing),
        "structure" => {
            let mut v: Vec<Issue> = openecraft_core::structure::problems(prj).into_iter().map(|message| Issue::plain(Severity::Warning, message, None)).collect();
            v.extend(openecraft_core::structure_boxes::problems(prj));
            v
        }
        "tag_adoption" => openecraft_core::adoption::problems(prj),
        "wires" => check_wires(prj, &an.netlist, &an.open, &an.connections),
        "terminal_strips_and_plc" => check_strips_and_plc(prj, &an.netlist),
        "letter_codes" => openecraft_core::letter_codes::problems(prj),
        "plc_hardware" => openecraft_core::plc_hw::problems(prj),
        "knx" => openecraft_core::knx::problems(prj),
        "page_numbers" => check_page_numbers(prj),
        "bill_numbers" => check_bill_numbers(prj, &an.index, an, &an.ends),
        "monitored_parts" => crate::monitored::problems(prj, &an.index, an, &an.ends),
        "open_tags" => check_open_tags(prj),
        "interruption_directions" => check_interruption_directions(prj, &an.index),
        "symbol_inputs" => openecraft_core::symbol_inputs::problems(prj),
        "route_rules" => openecraft_core::routing3d::manual::rule_problems(prj, an),
        "door_crossings" => openecraft_core::panel::crossings::problems(prj),
        "drilling_data" => openecraft_core::panel::drilling_problems(prj),
        "readability" => check_readability(prj, &an.index, &an.netlist, &an.open),
        "mounting_pages" => check_layout(prj),
        "duct_fill" => check_duct_fill(prj, &an.duct_fill),
        "climate" => check_climate(prj),
        "connection_symbols" => openecraft_core::netlist::junctions::problems(prj, &an.open),
        "continuous_connections" => openecraft_core::netlist::junctions::idle_passages(prj),
        "cable_definitions" => openecraft_core::cabledef::problems(prj),
        "safety" => openecraft_core::safety::problems(prj),
        "wiring_marks" => check_wiring_marks(prj, &an.wiring),
        "ferrule_sizes" => check_ferrule_sizes(prj, &an.ends, &an.wiring),
        "preplanning" => openecraft_core::preplanning::issues(prj, &an.index, openecraft_core::settings::max_planning_level(prj)),
        "field_wiring" => an.field.issues.clone(),
        "buildings" => openecraft_core::panel::buildings::problems(prj),
        "grid_operator" => openecraft_core::grid::problems(prj),
        "routing_3d" => check_routing(&an.routing),
        "harnesses" => check_harnesses(prj, an),
        "moved_lines" => check_moved_lines(prj),
        "part_properties" => super::parts::check_properties(prj),
        "numbers_not_finite" => check_numbers(prj),
        _ => unreachable!("{name}"),
    }
}

/// The demo with what no example has: twin ferrules chosen at a terminal with two wires, wires and cables too thin
/// and too long, an identifier of the structure management that is not defined, a PCT loop without an instrument, a
/// wire that ends open in the middle of a page whose frame is of the project, two notes on each other, a cable defined twice and a core of it that carries a connection not drawn, a jumper on a
/// terminal that is not placed, a device of a letter-code class that does not exist and a PLC station on a bus system
/// that does not exist (so the PLC cards on the pages are not assigned to a station), a page with the name of
/// another and interruption points running from page to page, the first of them set to incoming, a routing rule
/// for a wire that does not exist, a crossing of a door leaf that does not exist and a net of three coils without the
/// device the wiring rule puts first.
fn odd_demo() -> Project {
    let mut odd = demo_project();
    odd.parts.push(openecraft_core::model::Part { number: "ODD.1".into(), width: -1.0, weight: f32::INFINITY, ..Default::default() });
    let an = Analysis::build(&odd);
    let at = an.ends.points().find(|p| an.ends.wires_at(p).len() == 2).expect("a point with two wires").to_string();
    odd.layout.ferrules = true;
    // One part has a position number in the bill of materials, the others have none.
    odd.bill_numbers.numbers.insert(odd.parts[0].number.clone(), 1);
    // A part the project does not use.
    odd.monitored_parts.push(openecraft_core::model::monitored::MonitoredPart { part: "NOT.USED".into(), allowed: 1, ..Default::default() });
    odd.cables.push(openecraft_core::model::Cable { id: 999_003, tag: "-W99?".into(), ..Default::default() });
    odd.wire_settings.wiring_rules.0.push(openecraft_core::model::wiring_rules::WiringRule { first: "-ZZ*".into(), ..Default::default() });
    let applies_to = openecraft_core::routing3d::RuleTarget::Route("-K99:1|-K99:2".into());
    odd.layout.route_rules.push(openecraft_core::routing3d::RouteRule { id: 999_001, applies_to, ..Default::default() });
    // Screwed onto the plate, without a part that says where.
    odd.layout.enclosures[0].items.push(openecraft_core::panel::PanelItem { id: 999_003, tag: "-ZZ1".into(), x: 10.0, y: 10.0, w: 40.0, h: 40.0, ..Default::default() });
    odd.layout.enclosures[0].door_crossings.push(openecraft_core::routing3d::DoorCrossing { id: 999_002, name: "C1".into(), leaf: 9, ..Default::default() });
    let to = an.ends.wires_at(&at)[0].0.clone();
    openecraft_core::production::set_termination(&mut odd, &at, &to, Some(openecraft_core::production::Termination::TwinFerrule));
    odd.pages.iter_mut().flat_map(|p| p.wires.iter_mut()).for_each(|w| w.cross_section = "0.5 mm²".into());
    odd.cables.iter_mut().for_each(|c| (c.cross_section, c.length) = ("0.5 mm²".into(), 5000.0));
    odd.structures.define(openecraft_core::model::structure::Aspect::Function, "ZZ", "Defined");
    let mut unknown_class = openecraft_core::model::DeviceData::default();
    unknown_class.values.insert(openecraft_core::letter_codes::DEVICE_CLASS.into(), "no_such_class".into());
    odd.devices.insert("=UNDEFINED-K99".into(), unknown_class);
    // A KNX actuator without a KNX power supply.
    odd.parts.extend(openecraft_parts::default_catalog().into_iter().filter(|p| p.number == "GEN.KNX-SA-4-16A"));
    let knx = openecraft_core::model::PartRef { number: "GEN.KNX-SA-4-16A".into(), count: 1, ..Default::default() };
    odd.devices.insert("-K98".into(), openecraft_core::model::DeviceData { parts: vec![knx], ..Default::default() });
    odd.pct_loops.push(openecraft_core::model::process::PctLoop { name: "999".into(), ..Default::default() });
    let page = odd.pages.iter().position(|p| p.kind == PageKind::Schematic).expect("a schematic");
    let id = odd.new_id();
    let open = openecraft_core::model::Wire { id, a: openecraft_core::geom::P { x: 200.0, y: 271.0 }, b: openecraft_core::geom::P { x: 208.0, y: 271.0 }, ..Default::default() };
    odd.pages[page].wires.push(open);
    // A definition point on no wire.
    let point = odd.new_id();
    odd.pages[page].conn_defs.push(openecraft_core::model::ConnDef { id: point, pos: openecraft_core::geom::P { x: 2.0, y: 2.0 }, ..Default::default() });
    // Two points on one wire that contradict each other.
    for (x, color) in [(202.0, "BU"), (206.0, "RD")] {
        let point = odd.new_id();
        odd.pages[page].conn_defs.push(openecraft_core::model::ConnDef { id: point, pos: openecraft_core::geom::P { x, y: 271.0 }, line: id, t: (x - 200.0) / 8.0, color: color.into(), ..Default::default() });
    }
    let mut frame = openecraft_core::frame::of_page(&odd, page);
    (frame.name, frame.columns) = ("Odd".into(), 4);
    openecraft_core::frame::set(&mut odd, frame).expect("the frame of the project");
    odd.pages[page].frame = "Odd".into();
    // Three coils on one net, on a page of their own.
    let mut coils = openecraft_core::testkit::Kit::new();
    coils.prj.next_id = 999_100;
    let ids = [60.0, 80.0, 100.0].map(|x| coils.sym("coil", x, 80.0, &format!("-K9{x}"), ""));
    coils.wire_at((ids[0], 0), (ids[1], 0));
    coils.wire_at((ids[1], 0), (ids[2], 0));
    let mut own = coils.prj.pages[0].clone();
    (own.id, own.name) = (odd.new_id(), "Coils".into());
    odd.pages.push(own);
    let twice = odd.cables[0].clone();
    odd.cables.push(twice);
    // A cable with a core more than its part names.
    odd.parts.push(openecraft_core::parts::Part { number: "ODD.CBL".into(), group: "Cables".into(), tech_data: "Cores: 1 2".into(), ..Default::default() });
    let id = odd.new_id();
    odd.cables.push(openecraft_core::model::Cable { id, tag: "-W98".into(), cores: "1 2 3".into(), part: "ODD.CBL".into(), ..Default::default() });
    // A core that carries a connection not drawn.
    let core = odd.new_id();
    let name = odd.cables[0].core_list()[0].clone();
    odd.cables[0].core_rows.push(openecraft_core::model::line::Core { id: core, name, connection: "999999:0-999998:0".parse().ok(), ..Default::default() });
    let strip = openecraft_core::strips::strip_tags(&odd).into_iter().next().expect("a terminal strip");
    odd.strips.entry(strip).or_default().links.push(openecraft_core::model::JumperLink::new(999_999, 999_998, Default::default()));
    odd.plc.stations.push(openecraft_core::model::plc_hw::Station { name: "ZZ-PLC".into(), network_name: "NO-SUCH-BUS".into(), ..Default::default() });
    let last = odd.pages.len() - 1;
    odd.pages[last].name = odd.pages[0].name.clone();
    odd.xref.interruptions = InterruptionMode::Chain;
    let first = odd.pages.iter_mut().flat_map(|p| p.symbols.iter_mut()).find(|s| s.sym == "intr" && s.label == "24V").expect("an interruption point 24V");
    first.values.insert(openecraft_core::references::DIRECTION_PROPERTY.into(), "Incoming".into());
    for dx in [0.0, 4.0] {
        let id = odd.new_id();
        odd.pages[page].texts.push(openecraft_core::model::TextItem { id, pos: openecraft_core::geom::P { x: 150.0 + dx, y: 240.0 }, text: "Overlapping note".into(), ..Default::default() });
    }
    // A terminal that adopts its tag, with nothing in the search direction.
    openecraft_core::settings::set(&mut odd, openecraft_core::settings::SEARCH_DIRECTION, "Left").expect("a setting");
    let id = odd.new_id();
    odd.pages[page].symbols.push(openecraft_core::model::SymbolInst { id, sym: "term".into(), tag: "-X98".into(), label: "1".into(), adopted: true, pos: openecraft_core::geom::P { x: 4.0, y: 4.0 }, ..Default::default() });
    // A placed symbol without the value one of its inputs needs.
    let input = openecraft_core::symlib::SymbolInput { name: "usb".into(), ..Default::default() };
    odd.symbols.push(openecraft_core::symlib::UserSymbol { key: "user:odd".into(), name: "Odd".into(), inputs: vec![input], ..Default::default() });
    let id = odd.new_id();
    odd.pages[page].symbols.push(openecraft_core::model::SymbolInst { id, sym: "user:odd".into(), pos: openecraft_core::geom::P { x: 180.0, y: 200.0 }, ..Default::default() });
    // Two phases exchanged at a motor.
    odd.pages.iter_mut().flat_map(|p| p.symbols.iter_mut()).find(|s| s.tag == "-M1").expect("the motor -M1").pins.swap(0, 1);
    with_a_missing_required_accessory(&mut odd);
    with_a_strict_rule_set(&mut odd);
    with_a_clamp_for_thick_wires(&mut odd);
    odd
}

/// The examples, the projects of [`with_what_the_checks_of_the_layout_and_the_plugs_find`] (bars apart, separated and
/// partitioned cabinets, a pin placed twice, a pin the part lacks and a loose accessory), the demo, a small benchmark
/// project and the demo with what no example has.
fn projects() -> Vec<(String, Project)> {
    let mut all: Vec<(String, Project)> = openecraft_core::sample::EXAMPLES.iter().map(|e| (e.key.to_string(), (e.build)())).collect();
    all.extend(with_what_the_checks_of_the_layout_and_the_plugs_find());
    all.push(("demo".into(), demo_project()));
    all.push(("benchmark".into(), openecraft_core::sample::bench_project(30, 1)));
    all.push(("demo with what no example has".into(), odd_demo()));
    let mut last = demo_project();
    LAST_CHECKS.iter().for_each(|(_, edit)| edit(&mut last));
    all.push(("demo with what the last checks find".into(), last));
    all
}

/// Plan 2.29, PR 2: synced, every sample holds core rows equal to the cores of its wires, and they are no finding.
#[test]
fn the_core_rows_of_the_samples_equal_the_cores_of_their_wires() {
    for (key, mut prj) in projects().into_iter().filter(|(key, _)| key != "demo with what no example has") {
        // The samples changed after they were built had no edit to sync their rows.
        openecraft_core::line::sync(&mut prj);
        let an = Analysis::build(&prj);
        let mut wires: BTreeMap<(String, String), BTreeSet<connection::ConnectionKey>> = BTreeMap::new();
        for c in an.connections.iter().filter(|c| prj.cable(&c.cable).is_some_and(|cable| cable.core_list().contains(&c.core))) {
            wires.entry((c.cable.clone(), c.core.clone())).or_default().insert(c.key);
        }
        let rows: BTreeMap<(String, String), connection::ConnectionKey> = prj.cables.iter().flat_map(|c| c.core_rows.iter().filter_map(move |r| r.connection.map(|k| ((c.tag.clone(), r.name.clone()), k)))).collect();
        assert_eq!(rows.keys().collect::<Vec<_>>(), wires.keys().collect::<Vec<_>>(), "{key}");
        for (core, k) in &rows {
            assert!(wires[core].contains(k), "{key}: {core:?}");
        }
        assert_eq!(check_cable_cores(&prj, &an.open, &an.connections), [], "{key}");
    }
}

/// `prj` with the core each wire shows in `connections` on the wire again, as files before PR 3b-2 held it.
fn fielded(prj: &Project, connections: &[openecraft_core::netlist::Connection]) -> Project {
    let mut fielded = prj.clone();
    let cores: BTreeMap<(usize, u64), (String, String)> = openecraft_core::netlist::wire_cores(connections).into_iter().map(|(w, (c, k))| (w, (c.to_string(), k.to_string()))).collect();
    for (pi, pg) in fielded.pages.iter_mut().enumerate() {
        for w in pg.wires.iter_mut().filter(|w| !w.cable.is_empty() && w.core.is_empty()) {
            if let Some((_, core)) = cores.get(&(pi, w.id)).filter(|(cable, _)| *cable == w.cable) {
                w.core = core.clone();
            }
        }
    }
    fielded
}

/// Plan 2.29, PR 3: on every sample the connections read from the core rows are those read from the wires,
/// and so is the wires check (PR 3b).
#[test]
fn the_connections_read_from_the_core_rows_equal_those_read_from_the_wires() {
    let mut carried = 0;
    for (key, mut prj) in projects().into_iter().filter(|(key, _)| key != "demo with what no example has") {
        openecraft_core::line::sync(&mut prj);
        let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
        let connections = openecraft_core::netlist::connections(&prj, &nl, &open);
        // PR 3b-2: a wire whose core went onto its row gets it back for the wires' reading.
        let fielded = fielded(&prj, &connections);
        let wires = openecraft_core::netlist::connections_of(&fielded, &nl, &open, |_| true);
        assert_eq!(connections, wires, "{key}");
        carried += openecraft_core::model::line::carried(&prj.cables, |_, _, _| true).len();
        // PR 3b: the readers of the cores of the wires read them through the connections, the
        // cored ones enough; without any they read the wires' own.
        let cored = openecraft_core::netlist::cored(&prj, &nl, &open);
        assert_eq!(openecraft_core::netlist::wire_cores(&cored), openecraft_core::netlist::wire_cores(&connections), "{key}");
        assert_eq!(check_wires(&prj, &nl, &open, &connections), check_wires(&fielded, &nl, &open, &[]), "{key}");
        assert_eq!(openecraft_core::pinout::problems(&prj, &cored), openecraft_core::pinout::problems(&fielded, &[]), "{key}");
        // A pin-out shows the core of the wire at the pin, and now that of its connection where a
        // plain wire runs from the pin to the core.
        for plug in openecraft_core::plugs::plug_tags(&prj) {
            let [read, own] = [&cored[..], &[]].map(|c| openecraft_core::pinout::pinout(&prj, &plug, &nl, &open, c));
            for (r, o) in read.pins.iter().zip(&own.pins).flat_map(|(r, o)| [(&r.pin, &o.pin), (&r.socket, &o.socket)]) {
                assert!(o.core.is_empty() || o.core == r.core, "{key}: {plug} {} {}", o.core, r.core);
            }
        }
    }
    assert!(carried > 0);
}

/// Speed 1.1: what reads the cables or the wires of one page at a time takes the connections of
/// fewer nets and the same values as the connections of the whole project gives them.
#[test]
fn the_connections_of_some_nets_are_those_of_the_whole_project() {
    for (key, mut prj) in projects() {
        openecraft_core::line::sync(&mut prj);
        let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
        let all = openecraft_core::netlist::connections(&prj, &nl, &open);
        let cabled = |c: &[openecraft_core::netlist::Connection]| c.iter().filter(|c| !c.cable.is_empty()).cloned().collect::<Vec<_>>();
        assert_eq!(cabled(&openecraft_core::netlist::cored(&prj, &nl, &open)), cabled(&all), "{key}");
        let some = openecraft_core::netlist::cored_and(&prj, &nl, &open, |i| i % 3 == 0);
        let mut rest = all.iter();
        assert!(some.iter().all(|c| rest.any(|a| a == c)), "{key}: a connection of the nets taken differs or is out of order");
        let numbers = openecraft_core::wirenum::wire_numbers_by_page(&prj, &open);
        let cored = openecraft_core::netlist::CoredPages::new(&prj, &nl, &open);
        let drawn = openecraft_core::wirenum::numbers_drawn_by_page(&prj, &open);
        for (pi, numbers) in numbers.iter().enumerate() {
            assert_eq!(drawn[pi], openecraft_core::wirenum::numbers_drawn(&prj, &open, pi), "{key} page {pi}: numbered once for all pages");
            assert_eq!(cored.on_page(pi), openecraft_core::netlist::cored_on_page(&prj, &nl, &open, pi), "{key} page {pi}: read with the reads of the project found once");
            assert_eq!(*numbers, openecraft_core::wirenum::wire_numbers(&prj, &open, Some(pi)), "{key} page {pi}");
            let before = all.iter().filter(|c| c.wires.iter().any(|w| w.0 == pi)).cloned().collect::<Vec<_>>();
            let page = openecraft_core::netlist::cored_on_page(&prj, &nl, &open, pi);
            assert_eq!(openecraft_core::netlist::wire_cores_on_page(&page, pi), openecraft_core::netlist::wire_cores_on_page(&before, pi), "{key} page {pi}");
        }
    }
}

/// Plan 2.29, PR 3b-2: every sample read as a file with the cores on its wires (as written before)
/// moves them onto the rows and shows the same connections, core labels, wire colours and findings;
/// saved, it holds no core on a wire the rows read and saves again the same.
#[test]
fn the_samples_load_the_same_with_the_cores_of_their_wires_on_the_rows() {
    let mut cleared = 0;
    for (key, prj) in projects().into_iter().filter(|(key, _)| key != "demo with what no example has") {
        let old = fielded(&prj, &Analysis::build(&prj).connections);
        let mut moved = openecraft_core::model::Project::from_json(&old.to_json()).unwrap();
        openecraft_core::line::migrate(&mut moved);
        let cored = |p: &openecraft_core::model::Project| p.pages.iter().flat_map(|pg| &pg.wires).filter(|w| !w.core.is_empty()).count();
        cleared += cored(&old) - cored(&moved);
        let (a, b) = (Analysis::build(&prj), Analysis::build(&moved));
        assert_eq!(a.connections, b.connections, "{key}");
        let shown = |p: &openecraft_core::model::Project, an: &Analysis| -> Vec<(String, String)> {
            let cores = openecraft_core::netlist::wire_cores(&an.connections);
            p.pages.iter().enumerate().flat_map(|(pi, pg)| pg.wires.iter().map(move |w| (pi, pg, w))).map(|(pi, pg, w)| {
                let (cable, core) = openecraft_core::render::shown_core(pg, pi, &cores, w);
                (cable.to_string(), core.to_string())
            }).collect()
        };
        assert_eq!(shown(&prj, &a), shown(&moved, &b), "{key}");
        let colors = |p: &openecraft_core::model::Project, an: &Analysis| openecraft_core::potentials::wire_colors(p, &an.netlist, &an.open, None).into_iter().collect::<BTreeMap<_, _>>();
        assert_eq!(colors(&prj, &a), colors(&moved, &b), "{key}");
        let findings = |p: &openecraft_core::model::Project, an: &Analysis| run_builtin(p, an).into_iter().map(|i| i.message()).collect::<Vec<_>>();
        assert_eq!(findings(&prj, &a), findings(&moved, &b), "{key}");
        let saved = moved.to_json();
        let mut again = openecraft_core::model::Project::from_json(&saved).unwrap();
        openecraft_core::line::migrate(&mut again);
        assert_eq!(again.to_json(), saved, "{key}");
    }
    assert!(cleared > 0);
}

/// A project as a file written before the shield rows holds it (plan 2.29, PR 3c): every
/// cable gets the `shielded` and `shield_ends` of such a file, in turns its type's shield
/// switched, ends at the first or second end only, both, or nothing; and the project with
/// the rows they are read as.
fn shield_fielded(prj: &Project) -> (String, Project) {
    use openecraft_core::model::routing3d::ShieldEnds;
    // Read as a file, so that the ids the rows take are those a load gives.
    let mut rows = Project::from_json(&prj.to_json()).unwrap();
    let mut file: serde_json::Value = serde_json::from_str(&prj.to_json()).unwrap();
    for (i, c) in rows.cables.iter().enumerate() {
        let json = &mut file["cables"][i];
        let (shielded, ends) = match i % 4 {
            0 => (Some(!c.is_shielded()), ShieldEnds::Both),
            1 => (None, ShieldEnds::First),
            2 => (Some(true), ShieldEnds::Second),
            _ => (None, ShieldEnds::Both),
        };
        if let Some(on) = shielded {
            json["shielded"] = on.into();
        }
        if !ends.is_both() {
            json["shield_ends"] = serde_json::to_value(ends).unwrap();
        }
    }
    // What the migration gives them, by the setters, ids in the same order.
    for i in 0..rows.cables.len() {
        let mut c = std::mem::take(&mut rows.cables[i]);
        let json = &file["cables"][i];
        if let Some(on) = json.get("shielded").and_then(serde_json::Value::as_bool) {
            c.set_shielded(on, || rows.new_id());
        }
        if let Some(ends) = json.get("shield_ends").map(|e| serde_json::from_value::<ShieldEnds>(e.clone()).unwrap()) {
            c.set_shield_ends(ends, || rows.new_id());
        }
        rows.cables[i] = c;
    }
    (file.to_string(), rows)
}

/// Plan 2.29, PR 3c: every sample read as a file with the shields of its cables in `shielded` and
/// `shield_ends` (as written before) moves them onto the shield rows and reads the same: each
/// cable shielded and connected at the same ends, the same findings; saved, it writes no such
/// field and saves again the same. A sample whose file has none of them loads unchanged.
#[test]
fn the_samples_load_the_same_with_the_shields_of_their_cables_on_the_rows() {
    let mut moved_any = 0;
    for (key, prj) in projects().into_iter().filter(|(key, _)| key != "demo with what no example has") {
        // The rows of the cores may still move on a load (a pin placed twice); the shields may not.
        let shields = |p: &Project| p.cables.iter().map(|c| (c.tag.clone(), c.shields.clone(), c.extra.clone())).collect::<Vec<_>>();
        let mut plain = openecraft_core::model::Project::from_json(&prj.to_json()).unwrap();
        openecraft_core::line::migrate(&mut plain);
        assert_eq!(shields(&plain), shields(&prj), "{key}");
        let (old, rows) = shield_fielded(&prj);
        let mut moved = openecraft_core::model::Project::from_json(&old).unwrap();
        openecraft_core::line::migrate(&mut moved);
        let read = |p: &Project| p.cables.iter().map(|c| (c.tag.clone(), c.is_shielded(), c.shield_ends())).collect::<Vec<_>>();
        assert_eq!(read(&moved), read(&rows), "{key}");
        moved_any += moved.cables.iter().filter(|c| !c.shields.is_empty()).count();
        let findings = |p: &Project| run_builtin(p, &Analysis::build(p)).into_iter().map(|i| i.message()).collect::<Vec<_>>();
        assert_eq!(findings(&moved), findings(&rows), "{key}");
        assert_eq!(shields(&moved), shields(&rows), "{key}");
        let saved = moved.to_json();
        assert!(!saved.contains("\"shielded\"") && !saved.contains("\"shield_ends\""), "{key}");
        let mut again = openecraft_core::model::Project::from_json(&saved).unwrap();
        openecraft_core::line::migrate(&mut again);
        assert_eq!(again.to_json(), saved, "{key}");
    }
    assert!(moved_any > 0);
}

#[test]
fn the_checks_that_declare_their_areas_find_what_they_found_on_the_whole_project() {
    let declared: Vec<Check> = builtin().into_iter().filter(|c| matches!(&c.reads, openecraft_core::ext::Reads::Declared(d) if !d.areas.is_empty())).collect();
    let names: Vec<&str> = declared.iter().map(|c| c.name.as_str()).collect();
    for name in ["open_tags", "cable_sizing", "short_circuit", "terminal_clamps", "installation", "assembly_ratings", "busbar_ratings", "emc", "rule_sets", "clamp_wires", "twin_ferrules", "structure", "devices", "single_line", "fluid_and_process", "open_wire_ends", "wires", "terminal_strips_and_plc", "letter_codes", "plc_hardware", "accessories", "required_accessories", "main_functions", "busbars", "potentials", "plugs", "connectors", "temperature_rise", "separation", "loads", "page_numbers", "bill_numbers", "monitored_parts", "interruption_directions", "readability", "orphan_definition_point", "conflicting_definition_points", "cable_cores", "core_count_mismatch", "symbol_inputs", "mounting_pages", "duct_fill", "climate", "connection_symbols", "cable_definitions", "safety", "wiring_marks", "ferrule_sizes", "preplanning", "field_wiring", "buildings", "grid_operator", "routing_3d", "harnesses", "moved_lines"] {
        assert!(names.contains(&name), "{name} declares its areas");
    }
    let mut found: BTreeMap<String, usize> = BTreeMap::new();
    for (key, prj) in projects() {
        let an = Analysis::build(&prj);
        let mut queries = openecraft_core::ext::CheckQueries::default();
        for c in &declared {
            let whole = on_the_whole_project(&c.name, &prj, &an);
            assert_eq!((c.run)(&prj, &an).unwrap(), whole, "{} on {key}", c.name);
            assert_eq!(queries.issues(c, &prj, &an).unwrap(), whole, "{} on {key}, as a query", c.name);
            *found.entry(c.name.clone()).or_default() += whole.len();
        }
        assert!(queries.undeclared().is_empty(), "{key}: {:?}", queries.undeclared());
    }
    // Equal because both found nothing would prove nothing.
    let none: Vec<&str> = declared.iter().filter(|c| found[&c.name] == 0).map(|c| c.name.as_str()).collect();
    assert!(none.is_empty(), "these find nothing in any of the projects: {none:?}");
}

/// An edit of a project.
type Edit = fn(&mut Project);

/// The checks that were the last to read everything, each with an edit of what it reads that changes its issues.
const LAST_CHECKS: [(&str, Edit); 16] = [
    ("harnesses", |prj| {
        let id = prj.new_id();
        prj.harnesses.push(openecraft_core::model::harness::Harness { id, tag: "-WH99".into(), ..Default::default() });
    }),
    ("mounting_pages", |prj| {
        let id = prj.new_id();
        prj.pages.push(Page::new(id, "M99", "", PageKind::Mounting(999_999)));
    }),
    ("duct_fill", |prj| prj.layout.duct_fill_limit = 0.5),
    ("climate", |prj| prj.layout.enclosures.iter_mut().for_each(|e| e.climate.inside_max = e.climate.ambient_max)),
    ("connection_symbols", |prj| {
        let id = prj.new_id();
        let page = prj.pages.iter().position(|p| p.kind == PageKind::Schematic).expect("a schematic");
        prj.pages[page].junctions.push(openecraft_core::model::Junction { id, pos: openecraft_core::geom::p(4.0, 4.0), ..Default::default() });
    }),
    // Only a splice lets a conductor through at pairs of its connection points.
    ("continuous_connections", |prj| {
        let contactor = prj.pages.iter_mut().flat_map(|p| p.symbols.iter_mut()).find(|s| s.sym == "coil").expect("a coil");
        contactor.values.insert("function.continuous_points".into(), "A1:A2".into());
    }),
    ("cable_definitions", |prj| {
        let id = prj.new_id();
        let page = prj.pages.iter().position(|p| p.kind == PageKind::Schematic).expect("a schematic");
        prj.pages[page].cable_defs.push(openecraft_core::model::CableDef { id, cable: "-W999".into(), ..Default::default() });
    }),
    ("safety", |prj| prj.electrical.safety.push(openecraft_core::model::safety::SafetyFunction { name: "ZZ stop".into(), ..Default::default() })),
    ("wiring_marks", |prj| prj.wiring_marks.push(openecraft_core::model::wiring::WiringMark { from: "-K99:1".into(), to: "-K99:2".into(), ..Default::default() })),
    ("ferrule_sizes", |prj| {
        prj.layout.ferrules = true;
        prj.pages.iter_mut().flat_map(|p| p.wires.iter_mut()).for_each(|w| w.cross_section = "400 mm²".into());
    }),
    ("preplanning", |prj| {
        let id = prj.new_id();
        prj.preplanning.segments.push(openecraft_core::model::preplanning::Segment { id, name: "ZZ".into(), level: 99, ..Default::default() });
    }),
    ("field_wiring", |prj| prj.field.places.push(openecraft_core::model::field::Place { tag: "+ZZ".into(), node: 999_999, ..Default::default() })),
    ("buildings", |prj| {
        for _ in 0..2 {
            let id = prj.new_id();
            prj.layout.buildings.push(openecraft_core::panel::Building { id, name: "+ZZ".into(), ..Default::default() });
        }
    }),
    ("grid_operator", |prj| (prj.grid.country, prj.grid.operator) = ("DE".into(), "zz_no_such_operator".into())),
    ("routing_3d", |prj| prj.layout.frozen.push(openecraft_core::model::routing3d::FrozenRoute { key: "-W999".into(), length: 100.0, ..Default::default() })),
    ("moved_lines", |prj| {
        let id = prj.new_id();
        let page = prj.pages.iter().position(|p| p.kind == PageKind::Schematic).expect("a schematic");
        let (a, b) = (openecraft_core::geom::p(200.0, 271.0), openecraft_core::geom::p(208.0, 271.0));
        prj.pages[page].wires.push(openecraft_core::model::Wire { id, a, b, ..Default::default() });
        prj.pages[page].moved_lines.push(openecraft_core::model::MovedLine { wire: id, at: a, ..Default::default() });
    }),
];

#[test]
fn pairs_of_a_splice_that_let_no_conductor_through_are_reported() {
    use openecraft_core::geom::p;
    let check = builtin().into_iter().find(|c| c.name == "continuous_connections").unwrap();
    let found = |pairs: &str| {
        let mut prj = Project::new_default();
        let id = prj.new_id();
        let pins = prj.symbol("splice_4").unwrap().pins.iter().map(|pin| pin.label.to_string()).collect();
        let mut s = SymbolInst { id, sym: "splice_4".into(), tag: "-X7".into(), pos: p(80.0, 80.0), pins, ..Default::default() };
        s.values.insert("function.continuous_points".into(), pairs.into());
        prj.pages[0].symbols.push(s);
        let an = Analysis::build(&prj);
        (check.run)(&prj, &an).unwrap().iter().map(|i| i.message()).collect::<Vec<_>>()
    };
    for fine in ["", "1:2", "1:2 3:4", "4:1"] {
        assert!(found(fine).is_empty(), "{fine}");
    }
    // A point the splice lacks, one in two pairs, one with itself, and no pair at all.
    for (pairs, idle) in [("1:9", "1:9"), ("1:2 2:3", "2:3"), ("1:1 3:4", "1:1"), ("12 1:9", "12 1:9")] {
        let messages = found(pairs);
        assert_eq!(messages.len(), 1, "{pairs}");
        assert!(messages[0].contains("-X7") && messages[0].contains(&format!(" {idle},")), "{pairs}: {}", messages[0]);
    }
}

/// A conductor that goes into a transformer and does not come out again is an open connection point.
#[test]
fn a_conductor_that_ends_in_a_transformer_it_passes_through_is_an_open_point() {
    use openecraft_core::geom::p;
    let check = builtin().into_iter().find(|c| c.name == "devices").unwrap();
    let mut prj = Project::new_default();
    let id = prj.new_id();
    let def = prj.symbol("ct").unwrap();
    let pins: Vec<String> = def.pins.iter().map(|pin| pin.label.to_string()).collect();
    let mut s = SymbolInst { id, sym: "ct".into(), tag: "-T1".into(), pos: p(80.0, 80.0), pins: pins.clone(), ..Default::default() };
    s.values.insert("function.conductor_passes".into(), "true".into());
    assert!(s.conductor_passes());
    let a = def.pin_world(0, s.pos, s.rot, s.mirror);
    prj.pages[0].symbols.push(s);
    let wire = prj.new_id();
    prj.pages[0].wires.push(openecraft_core::model::Wire { id: wire, a, b: p(a.x, a.y - 20.0), ..Default::default() });
    let an = Analysis::build(&prj);
    let open: Vec<String> = (check.run)(&prj, &an).unwrap().iter().map(|i| i.message()).filter(|m| m.starts_with("Open connection point")).collect();
    assert!(open.iter().any(|m| m.contains(&format!("-T1:{}", pins[1]))), "{open:?}");
    assert!(!open.iter().any(|m| m.contains(&format!("-T1:{} ", pins[0]))), "{open:?}");
}

#[test]
fn the_last_checks_that_read_everything_are_kept_by_an_unrelated_edit_and_run_again_after_an_edit_of_what_they_read() {
    let all = builtin();
    for (name, edit) in LAST_CHECKS {
        let check = all.iter().find(|c| c.name == name).unwrap();
        let mut prj = demo_project();
        let mut cache = openecraft_core::analysis::QueryDb::default();
        let first = ask(&mut cache, check, &prj);
        let ran = cache.checks_mut().recomputed();
        // The title, the revisions, the report blocks and the counter of ids are not read; only the information
        // is, by the checks that take a setting or a rule of the project from it.
        if !["preplanning", "grid_operator"].contains(&name) {
            prj.info.name.push('x');
        }
        prj.revisions.push(Default::default());
        prj.report_blocks.push(Default::default());
        prj.next_id += 10;
        assert_eq!(ask(&mut cache, check, &prj), first, "{name}");
        assert_eq!(cache.checks_mut().recomputed(), ran, "{name}: nothing it reads changed");
        edit(&mut prj);
        assert_ne!(ask(&mut cache, check, &prj), first, "{name}: the edit changes its issues");
        assert_eq!(cache.checks_mut().recomputed(), ran + 1, "{name}");
    }
}

/// The highest planning level is a setting: of the project, or of this computer, which no area holds.
#[test]
fn the_preplanning_check_follows_the_highest_level_of_the_project_and_of_this_computer() {
    use openecraft_core::settings::{self, Levels, MAX_PLANNING_LEVEL};
    let check = builtin().into_iter().find(|c| c.name == "preplanning").unwrap();
    let mut prj = demo_project();
    let id = prj.new_id();
    prj.preplanning.segments.push(openecraft_core::model::preplanning::Segment { id, name: "ZZ".into(), level: 2, ..Default::default() });
    let mut cache = openecraft_core::analysis::QueryDb::default();
    let mut found = |prj: &Project, user: &str| {
        let user = if user.is_empty() { Default::default() } else { [(MAX_PLANNING_LEVEL.to_string(), user.to_string())].into() };
        settings::with_levels(Levels { user, ..Default::default() }, || ask(&mut cache, &check, prj).len())
    };
    let plain = found(&prj, "");
    assert_eq!(found(&prj, "1"), plain + 1);
    assert_eq!(found(&prj, ""), plain);
    settings::set(&mut prj, MAX_PLANNING_LEVEL, "1").unwrap();
    assert_eq!(found(&prj, ""), plain + 1);
}
/// A check, the project it runs on and the edits of what it reads.
type Case = (&'static str, fn() -> Project, Vec<Edit>);

/// The issues of `check` in `prj` analysed with `cache`, through the queries of the cache, with no undeclared read.
fn ask(cache: &mut openecraft_core::analysis::QueryDb, check: &Check, prj: &Project) -> Vec<Issue> {
    let an = cache.analyse(prj);
    let found = cache.checks_mut().issues(check, prj, &an).unwrap();
    assert!(cache.checks_mut().undeclared().is_empty(), "{:?}", cache.checks_mut().undeclared());
    assert_eq!(found, on_the_whole_project(&check.name, prj, &an), "{}: as on the whole project", check.name);
    found
}

#[test]
fn the_wiring_checks_are_kept_by_an_unrelated_edit_and_run_again_after_an_edit_of_what_they_read() {
    // Each check with an edit of an area it reads that changes its issues.
    let edits: [(&str, Edit); 3] = [
        ("wires", |prj| {
            let twice = prj.cables[0].clone();
            prj.cables.push(twice);
        }),
        ("terminal_strips_and_plc", |prj| {
            let strip = openecraft_core::strips::strip_tags(prj).into_iter().next().expect("a terminal strip");
            prj.strips.entry(strip).or_default().links.push(openecraft_core::model::JumperLink::new(999_999, 999_998, Default::default()));
        }),
        ("letter_codes", |prj| {
            let tag = prj.pages.iter().flat_map(|p| &p.symbols).find(|s| !s.tag.is_empty()).expect("a device").tag.clone();
            prj.devices.entry(tag).or_default().values.insert(openecraft_core::letter_codes::DEVICE_CLASS.into(), "no_such_class".into());
        }),
    ];
    for (name, edit) in edits {
        let check = builtin().into_iter().find(|c| c.name == name).unwrap();
        let mut prj = demo_project();
        let mut cache = openecraft_core::analysis::QueryDb::default();
        let first = ask(&mut cache, &check, &prj);
        let ran = cache.checks_mut().recomputed();
        // The project info, the revisions, the report blocks and the counter of ids are not read.
        prj.info.name.push('x');
        prj.revisions.push(Default::default());
        prj.report_blocks.push(Default::default());
        prj.next_id += 10;
        assert_eq!(ask(&mut cache, &check, &prj), first, "{name}");
        assert_eq!(cache.checks_mut().recomputed(), ran, "{name}: nothing it reads changed");
        edit(&mut prj);
        assert_ne!(ask(&mut cache, &check, &prj), first, "{name}: the edit changes its issues");
        assert_eq!(cache.checks_mut().recomputed(), ran + 1, "{name}");
    }
}

/// A wire taken away changes the pages and the netlist at once (no edit changes the netlist alone): the checks
/// run again and find what they find on the whole project (`ask`).
#[test]
fn the_wiring_checks_run_again_after_a_wire_is_taken_away_and_find_what_the_whole_project_has() {
    let mut prj = demo_project();
    let checks: Vec<Check> = builtin().into_iter().filter(|c| ["wires", "terminal_strips_and_plc", "letter_codes"].contains(&c.name.as_str())).collect();
    assert_eq!(checks.len(), 3);
    let mut cache = openecraft_core::analysis::QueryDb::default();
    for c in &checks {
        ask(&mut cache, c, &prj);
    }
    let ran = cache.checks_mut().recomputed();
    let page = prj.pages.iter().position(|p| p.wires.len() > 1).expect("a page with wires");
    prj.pages[page].wires.pop();
    for c in &checks {
        ask(&mut cache, c, &prj);
    }
    assert_eq!(cache.checks_mut().recomputed(), ran + checks.len());
}

#[test]
fn the_plc_hardware_check_is_kept_by_an_unrelated_edit_and_runs_again_after_an_edit_of_the_plc() {
    let check = builtin().into_iter().find(|c| c.name == "plc_hardware").unwrap();
    let mut prj = demo_project();
    let mut cache = openecraft_core::analysis::QueryDb::default();
    let first = ask(&mut cache, &check, &prj);
    let ran = cache.checks_mut().recomputed();
    // The project info, the revisions, the report blocks and the counter of ids are not read.
    prj.info.name.push('x');
    prj.revisions.push(Default::default());
    prj.report_blocks.push(Default::default());
    prj.next_id += 10;
    assert_eq!(ask(&mut cache, &check, &prj), first);
    assert_eq!(cache.checks_mut().recomputed(), ran, "nothing it reads changed");
    // Two stations of one name.
    let station = openecraft_core::model::plc_hw::Station { name: "ZZ-PLC".into(), ..Default::default() };
    prj.plc.stations.extend([station.clone(), station]);
    assert_ne!(ask(&mut cache, &check, &prj), first, "the edit changes its issues");
    assert_eq!(cache.checks_mut().recomputed(), ran + 1);
}

#[test]
fn the_plc_hardware_check_follows_a_plc_card_placed_on_a_page() {
    // With a station, a PLC card on a page that is assigned to none is reported: the pages are read.
    let check = builtin().into_iter().find(|c| c.name == "plc_hardware").unwrap();
    let mut prj = demo_project();
    let id = prj.new_id();
    prj.plc.stations.push(openecraft_core::model::plc_hw::Station { id, name: "ZZ-PLC".into(), ..Default::default() });
    prj.plc_cards.values_mut().for_each(|c| c.station = id);
    let mut cache = openecraft_core::analysis::QueryDb::default();
    let first = ask(&mut cache, &check, &prj);
    let ran = cache.checks_mut().recomputed();
    let cards = openecraft_core::plc::cards(&prj);
    let (page, at) = prj.pages.iter().enumerate().find_map(|(pi, p)| p.symbols.iter().position(|s| cards.contains(&s.tag)).map(|si| (pi, si))).expect("a PLC card on a page");
    let mut card = prj.pages[page].symbols[at].clone();
    (card.id, card.tag) = (prj.next_id + 1000, "=ZZ-A99".into());
    prj.pages[page].symbols.push(card);
    let found = ask(&mut cache, &check, &prj);
    assert_ne!(found, first);
    assert!(found.iter().any(|i| i.message().contains("=ZZ-A99")), "{found:?}");
    assert_eq!(cache.checks_mut().recomputed(), ran + 1);
}

#[test]
fn a_makers_enclosure_model_of_another_size_is_reported() {
    // A maker's enclosure of 400 × 500 × 200 mm whose 3D model is 600 mm high.
    let mut prj = Project::default();
    let mut part = openecraft_core::parts::Part { number: "MAKER.BOX".into(), width: 400.0, height: 500.0, depth: 200.0, ..Default::default() };
    part.tech_data = "Enclosure system: compact".into();
    let mut mesh = openecraft_core::parts::Mesh3d::default();
    for tri in openecraft_core::parts::vec3::box_triangles([0.0; 3], [400.0, 600.0, 200.0]) {
        let base = mesh.vertices.len() as u32;
        mesh.vertices.extend(tri);
        mesh.triangles.push([base, base + 1, base + 2]);
    }
    part.model_3d = Some(mesh.into());
    prj.parts.push(part);
    let e = panel::new_enclosure(&mut prj, "MAKER.BOX", "+BOX");
    prj.layout.enclosures.push(e);
    let issues = check_enclosure_models(&prj);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].severity, Severity::Warning);
    assert_eq!(issues[0].message(), "+BOX: the 3D model of MAKER.BOX is 400 x 600 x 200 mm, the enclosure 400 x 500 x 200 mm: it is not used, the 3D view shows plain walls");
    prj.layout.enclosures[0].height = 600.0;
    assert!(check_enclosure_models(&prj).is_empty());
    assert!(builtin().iter().any(|c| c.name == "enclosure_models"));
}

#[test]
fn the_declared_fluid_and_process_check_gives_the_issues_of_the_full_project() {
    use openecraft_core::analysis::QueryDb;
    let check = builtin().into_iter().find(|c| c.name == "fluid_and_process").unwrap();
    let mut projects = vec![demo_project(), openecraft_core::sample::bench_project(30, 1)];
    projects.extend(openecraft_core::sample::EXAMPLES.iter().map(|e| (e.build)()));
    let mut found = 0;
    for mut prj in projects {
        // A loop without an instrument and a link to a fluid device that is not drawn: issues in every project.
        prj.pct_loops.push(openecraft_core::model::process::PctLoop { name: "999".into(), ..Default::default() });
        prj.fluid.links.insert("-QM999".into(), vec!["-MB999".into()]);
        let mut cache = QueryDb::default();
        let an = cache.analyse(&prj);
        let full = check_fluid_and_process(&prj, &an.index, &an.open, &an.routing);
        assert_eq!(cache.checks_mut().issues(&check, &prj, &an).unwrap(), full, "{}", prj.info.name);
        assert!(cache.checks_mut().undeclared().is_empty(), "{:?}", cache.checks_mut().undeclared());
        found += full.len();
    }
    assert!(found > 0);
}

#[test]
fn a_foreign_key_of_a_deleted_object_is_reported() {
    let mut prj = Project::default();
    let page = prj.pages[0].id;
    prj.foreign_keys.put("eplan", "P1", Some(page));
    assert!(foreign_keys_without_object(&prj).is_empty());
    prj.foreign_keys.put("eplan", "P9", Some(999_999));
    let keys = foreign_keys_without_object(&prj);
    assert_eq!(keys, [("eplan".to_string(), "P9".to_string(), 999_999)]);
    let issues = check_foreign_keys(&keys);
    assert_eq!(issues.len(), 1);
    assert!(issues[0].message().contains("P9"));
}

#[test]
fn a_page_name_used_twice_is_reported_once_by_its_full_name() {
    use openecraft_core::model::structure::PageNumbers;
    let check = builtin().into_iter().find(|c| c.name == "page_numbers").expect("registered");
    let run = |prj: &Project| (check.run)(prj, &Analysis::build(prj)).unwrap();
    let mut prj = demo_project();
    assert!(run(&prj).is_empty());
    prj.pages[2].name = prj.pages[1].name.clone();
    let issues = run(&prj);
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!((issues[0].severity, issues[0].target), (Severity::Warning, Some((2, 0))));
    assert!(issues[0].message().contains(&prj.pages[1].name), "{}", issues[0].message());
    // Pages of different designations may share a number, whichever way the numbers count: cross references show
    // the designation where it differs.
    for numbers in [PageNumbers::PerSection, PageNumbers::PerDesignation] {
        prj.structures.page_numbers = numbers;
        prj.pages[2].designation.insert("document".into(), "EFS".into());
        prj.pages[1].designation.insert("document".into(), "EMA".into());
        assert!(run(&prj).is_empty(), "{numbers:?}");
        prj.pages[1].designation.insert("document".into(), "EFS".into());
        let issues = run(&prj);
        assert_eq!(issues.len(), 1, "{numbers:?}: {issues:?}");
        assert!(issues[0].message().contains("&EFS/"), "{}", issues[0].message());
    }
    // The verification leaves it to the check: one finding, and a project with it still passes.
    let found = openecraft_core::verify::verify_data(&prj);
    assert!(found.findings.iter().all(|f| !f.message.contains("used more than once")), "{:?}", found.findings);
    assert!(found.passed(), "{:?}", found.findings);
}

/// Pages `1`, `2`, … each with interruption points `24V` set to the directions given (`true` outgoing), from page to
/// page.
fn chain(pages: &[&[bool]]) -> Project {
    let mut prj = Project::default();
    prj.xref.interruptions = InterruptionMode::Chain;
    prj.pages.truncate(1);
    for (i, dirs) in pages.iter().enumerate() {
        if i > 0 {
            let id = prj.new_id();
            prj.pages.push(Page::new(id, "1", "", openecraft_core::model::PageKind::Schematic));
        }
        prj.pages[i].name = (i + 1).to_string();
        for (j, out) in dirs.iter().enumerate() {
            let id = prj.new_id();
            let mut s = SymbolInst { id, sym: "intr".into(), label: "24V".into(), pos: openecraft_core::geom::P { x: 40.0 + 40.0 * j as f32, y: 40.0 }, ..Default::default() };
            s.values.insert(openecraft_core::references::DIRECTION_PROPERTY.into(), if *out { "Outgoing" } else { "Incoming" }.into());
            prj.pages[i].symbols.push(s);
        }
    }
    prj
}

#[test]
fn a_star_source_ends_the_rules_of_the_chain_and_needs_another_point() {
    let source = |prj: &mut Project, page: usize| _ = prj.pages[page].symbols[0].values.insert(openecraft_core::references::STAR_PROPERTY.into(), "true".into());
    let found = |prj: &Project| -> Vec<String> { run_builtin(prj, &Analysis::build(prj)).iter().map(|i| i.message()).filter(|m| m.contains("'24V'")).collect() };
    let mut prj = chain(&[&[false], &[false]]);
    assert!(!found(&prj).is_empty());
    source(&mut prj, 1);
    assert_eq!(found(&prj), Vec::<String>::new());
    source(&mut prj, 0);
    assert_eq!(found(&prj), ["Interruption point '24V' has no counterpart"; 2]);
}

#[test]
fn interruption_points_against_their_direction_are_reported_from_page_to_page_only() {
    let check = builtin().into_iter().find(|c| c.name == "interruption_directions").expect("registered");
    let run = |prj: &Project| -> Vec<String> { (check.run)(prj, &Analysis::build(prj)).unwrap().iter().map(|i| i.message()).collect() };
    assert!(run(&chain(&[&[true], &[false, true], &[false]])).is_empty());
    let found = run(&chain(&[&[false], &[false]]));
    assert_eq!(found, ["Interruption point '24V' is set to incoming, but no earlier page has a point of its name"]);
    let found = run(&chain(&[&[true], &[true, true], &[false]]));
    assert_eq!(found, ["Interruption point '24V' goes on at page 2, where no point of its name comes in"]);
    let found = run(&chain(&[&[true], &[false, false], &[false]]));
    assert_eq!(found, ["Interruption point '24V' comes from page 2, where no point of its name goes out"]);
    let found = run(&chain(&[&[true], &[true]]));
    assert_eq!(found, ["Interruption point '24V' is set to outgoing, but no later page has a point of its name"]);
    // The first page goes on and the last comes in whatever their arrows, also as the page a point refers to: a first
    // point drawn incoming (its arrow to the left) without a direction set is no conflict for the next page.
    let mut drawn = chain(&[&[true], &[false, true], &[false]]);
    let first = &mut drawn.pages[0].symbols[0];
    first.values.clear();
    first.rot = 1;
    let at = openecraft_core::index::Loc { page: 0, sym_id: first.id, pos: first.pos };
    assert!(!openecraft_core::index::outgoing(&drawn, &at), "drawn incoming");
    assert!(run(&drawn).is_empty());
    // The directions count only from page to page; on one page the points refer to each other.
    let mut all = chain(&[&[false], &[false]]);
    all.xref.interruptions = InterruptionMode::All;
    assert!(run(&all).is_empty());
    assert!(run(&chain(&[&[false, false]])).is_empty());
    // The issues point at the interruption point.
    let prj = chain(&[&[false], &[false]]);
    let issues = (check.run)(&prj, &Analysis::build(&prj)).unwrap();
    assert!(!issues.is_empty() && issues.iter().all(|i| i.severity == Severity::Warning && i.target.is_some_and(|(p, id)| prj.pages[p].symbols.iter().any(|s| s.id == id))), "{issues:?}");
}

/// Roadmap F15.7, class 022: a placed symbol whose name resolves to no symbol is an error of the check `devices`.
#[test]
fn a_symbol_that_resolves_to_no_symbol_is_an_error() {
    let check = builtin().into_iter().find(|c| c.name == "devices").expect("registered");
    let unknown = |prj: &Project| -> Vec<Issue> { (check.run)(prj, &Analysis::build(prj)).unwrap().into_iter().filter(|i| i.message().starts_with("Unknown symbol")).collect() };
    let mut prj = demo_project();
    assert!(unknown(&prj).is_empty());
    let id = prj.new_id();
    prj.pages[1].symbols.push(SymbolInst { id, sym: "no_such_symbol".into(), ..Default::default() });
    let found = unknown(&prj);
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].severity, found[0].target), (Severity::Error, Some((1, id))));
}

#[test]
fn the_examples_and_the_demo_are_readable() {
    let mut all: Vec<(String, Project)> = openecraft_core::sample::EXAMPLES.iter().map(|e| (e.key.to_string(), (e.build)())).collect();
    all.push(("demo".into(), demo_project()));
    let mut problems = Vec::new();
    for (key, prj) in all {
        let an = Analysis::build(&prj);
        for i in check_readability(&prj, &an.index, &an.netlist, &an.open) {
            problems.push(format!("{key} page {}: {}", i.target.map_or(0, |t| t.0 + 1), i.message()));
        }
    }
    assert!(problems.is_empty(), "{} findings:\n{}", problems.len(), problems.join("\n"));
}

#[test]
fn readability_finds_on_the_parts_it_declares_what_it_finds_on_the_whole_project() {
    // The examples with the texts of their interruption points in their automatic places
    // beside them, not along the conductor: names and cross references run into the next point.
    let check = builtin().into_iter().find(|c| c.name == "readability").unwrap();
    let mut found = 0;
    for e in openecraft_core::sample::EXAMPLES.iter().take(14) {
        let mut prj = (e.build)();
        prj.pages.iter_mut().flat_map(|p| p.symbols.iter_mut()).filter(|s| s.sym == "intr").for_each(|s| (s.text_along, s.label_place, s.xref_place) = (false, None, None));
        let an = Analysis::build(&prj);
        let whole = check_readability(&prj, &an.index, &an.netlist, &an.open);
        assert_eq!((check.run)(&prj, &an).unwrap(), whole, "{}", e.key);
        found += whole.len();
    }
    assert!(found > 0);
}

#[test]
fn readability_warns_once_per_item_and_message_on_each_page() {
    // Three notes in a row, each on the ones before: the third runs into two texts of the
    // same name and is warned once. The same row on a second page is warned there too.
    let mut prj = Project::default();
    for dx in [0.0, 2.0, 4.0] {
        let id = prj.new_id();
        prj.pages[0].texts.push(openecraft_core::model::TextItem { id, pos: openecraft_core::geom::P { x: 150.0 + dx, y: 240.0 }, text: "Note".into(), ..Default::default() });
    }
    let page = prj.pages[0].clone();
    prj.pages.push(page);
    let an = Analysis::build(&prj);
    let issues = check_readability(&prj, &an.index, &an.netlist, &an.open);
    let ids: Vec<u64> = prj.pages[0].texts.iter().map(|t| t.id).collect();
    let targets: Vec<Option<(usize, u64)>> = issues.iter().map(|i| i.target).collect();
    assert_eq!(targets, [Some((0, ids[1])), Some((0, ids[2])), Some((1, ids[1])), Some((1, ids[2]))], "{issues:?}");
    assert!(issues.iter().all(|i| i.message() == "A text of \"Note\" overlaps a text of \"Note\""), "{issues:?}");
}

#[test]
fn readability_warns_of_texts_off_the_drawing_area_too_small_or_too_close() {
    use openecraft_core::{geom::P, settings};
    let mut prj = Project::default();
    for (x, y, size, text) in [(200.0, 100.0, 3.0, "Read"), (200.0, 265.0, 3.0, "Low"), (200.0, 2.0, 3.0, "High"), (200.0, 150.0, 1.2, "Tiny"), (200.0, 103.5, 3.0, "Below")] {
        let id = prj.new_id();
        prj.pages[0].texts.push(TextItem { id, pos: P { x, y }, text: text.into(), size, ..Default::default() });
    }
    let messages = |prj: &Project| {
        let an = Analysis::build(prj);
        check_readability(prj, &an.index, &an.netlist, &an.open).iter().map(|i| i.message()).collect::<Vec<_>>()
    };
    let placed = ["A text of \"Low\" runs into the title block", "A text of \"High\" leaves the drawing area"];
    assert_eq!(messages(&prj), [placed[0], placed[1], "A text of \"Tiny\" is 1.2 mm high, less than 1.8 mm"]);
    settings::set(&mut prj, settings::MIN_TEXT_HEIGHT, "0").unwrap();
    settings::set(&mut prj, settings::TEXT_CLEARANCE, "1").unwrap();
    assert_eq!(messages(&prj), ["A text of \"Below\" is closer than 1 mm to a text of \"Read\"", placed[0], placed[1]]);
    // Below the least height an error, with the minimum switched off too.
    prj.pages[0].texts.iter_mut().find(|t| t.text == "Tiny").unwrap().size = 0.8;
    let an = Analysis::build(&prj);
    let tiny: Vec<Issue> = check_readability(&prj, &an.index, &an.netlist, &an.open).into_iter().filter(|i| i.message().contains("Tiny")).collect();
    assert_eq!(tiny.len(), 1, "{tiny:?}");
    assert_eq!((tiny[0].severity, tiny[0].message()), (Severity::Error, "A text of \"Tiny\" is 0.8 mm high, less than the least height of 1 mm".to_string()));
}

/// A check with an entry per page finds on each page what its whole run finds there (roadmap
/// F15.3): two texts on each other on a page of the demo.
#[test]
fn the_entries_per_page_find_what_the_whole_checks_find_on_each_page() {
    let mut prj = demo_project();
    let page = prj.pages.iter().position(|pg| pg.kind == PageKind::Schematic).unwrap();
    for (dx, text) in [(0.0, "First note"), (4.0, "Second note")] {
        let id = prj.new_id();
        prj.pages[page].texts.push(TextItem { id, pos: openecraft_core::geom::P { x: 150.0 + dx, y: 240.0 }, text: text.into(), ..Default::default() });
    }
    let an = openecraft_core::analysis::Analysis::build(&prj);
    let paged: Vec<Check> = builtin().into_iter().filter(|c| c.pages.is_some()).collect();
    assert!(paged.iter().any(|c| c.name == "readability"));
    for c in paged {
        assert_eq!(c.scope, openecraft_core::ext::Scope::Local, "{}", c.name);
        let whole: Vec<Issue> = (c.run)(&prj, &an).unwrap().into_iter().filter(|i| i.target.is_some()).collect();
        let one = c.pages.as_ref().unwrap();
        let by_page: Vec<Issue> = (0..prj.pages.len()).flat_map(|p| one(&prj, &an, &[p]).unwrap()).collect();
        assert_eq!(by_page, whole, "{}", c.name);
        let all: Vec<usize> = (0..prj.pages.len()).collect();
        assert_eq!(one(&prj, &an, &all).unwrap(), whole, "{} on all pages at once", c.name);
        assert!(!whole.is_empty() || c.name != "readability");
    }
}

/// Roadmap 2.34 PR 2: the findings about a device name it by its object and a discriminator of their own, so a
/// finding accepted stays accepted after the device is renamed and moved, though its message names the new tag and place.
#[test]
fn an_accepted_finding_stays_accepted_after_its_device_is_renamed_and_moved() {
    let mut prj = Project::default();
    let id = prj.new_id();
    prj.pages[0].symbols.push(openecraft_core::model::SymbolInst { id, sym: "coil".into(), tag: "-K1".into(), pos: openecraft_core::geom::P { x: 100.0, y: 100.0 }, ..Default::default() });
    let about = |prj: &Project| run_builtin(prj, &Analysis::build(prj)).into_iter().filter(|i| i.target.is_some_and(|t| t.1 == id)).collect::<Vec<_>>();
    let found = about(&prj);
    assert!(found.iter().any(|i| i.key() == Some("Open connection point {} ({})")) && found.iter().any(|i| i.key() == Some("{}: no part assigned")), "{found:?}");
    for i in &found {
        accept(&mut prj, i, true, "", "", "");
    }
    let s = &mut prj.pages[0].symbols[0];
    (s.tag, s.pos) = ("-K2".into(), openecraft_core::geom::P { x: 160.0, y: 120.0 });
    let after = about(&prj);
    assert_eq!(after.len(), found.len());
    assert!(after.iter().all(|i| i.accepted), "{:?}", after.iter().filter(|i| !i.accepted).map(Issue::message).collect::<Vec<_>>());
    assert!(after.iter().any(|i| i.message().contains("-K2")), "the messages name the device as it is now");
}

/// #1150: with `reopen_changed` an accepted message comes back as open once its text changes (the device renamed),
/// and stays accepted while it says the same; switched off it stays accepted as before. The hover tells what it said.
#[test]
fn an_accepted_message_comes_back_when_its_text_changes_if_the_project_asks() {
    let mut prj = Project::default();
    prj.check_settings.reopen_changed = true;
    let id = prj.new_id();
    prj.pages[0].symbols.push(openecraft_core::model::SymbolInst { id, sym: "coil".into(), tag: "-K1".into(), pos: openecraft_core::geom::P { x: 100.0, y: 100.0 }, ..Default::default() });
    let about = |prj: &Project| run_builtin(prj, &Analysis::build(prj)).into_iter().filter(|i| i.target.is_some_and(|t| t.1 == id) && i.key() == Some("{}: no part assigned")).collect::<Vec<_>>();
    let found = about(&prj);
    assert_eq!(found.len(), 1);
    accept(&mut prj, &found[0], true, "fed from outside", "nils", "2026-12-19");
    assert!(!prj.check_settings.accepted[0].content.is_empty(), "the acceptance records what the message said");
    prj.pages[0].symbols[0].pos = openecraft_core::geom::P { x: 160.0, y: 120.0 };
    assert!(about(&prj)[0].accepted, "moved: the message says the same");
    prj.pages[0].symbols[0].tag = "-K2".into();
    let renamed = about(&prj);
    assert!(!renamed[0].accepted, "renamed: the message comes back");
    let stored = acceptance(&prj.check_settings, &renamed[0]).expect("the acceptance is still found by its key");
    assert_eq!((stored.user.as_str(), stored.note.as_str()), ("nils", "fed from outside"));
    prj.check_settings.reopen_changed = false;
    assert!(about(&prj)[0].accepted, "switched off: the acceptance holds after the rename (2.34)");
    // An acceptance of an earlier version knows no text: it holds.
    prj.check_settings.reopen_changed = true;
    prj.check_settings.accepted[0].content.clear();
    assert!(about(&prj)[0].accepted);
}

/// The open ends of a wire are told apart by which end they are, not by their order: an accepted one stays accepted
/// when the other end of its wire gets connected.
#[test]
fn an_accepted_open_wire_end_stays_accepted_when_the_other_end_is_connected() {
    let mut prj = demo_project();
    let pi = prj.pages.iter().position(|p| p.kind == PageKind::Schematic && !p.wires.is_empty()).unwrap();
    let id = prj.new_id();
    prj.pages[pi].wires.push(Wire { id, a: openecraft_core::geom::p(300.0, 200.0), b: openecraft_core::geom::p(320.0, 200.0), ..Default::default() });
    let ends = |prj: &Project| check_open_wire_ends(prj, &openecraft_core::netlist::Netlist::build(prj, false)).into_iter().filter(|i| i.target == Some((pi, id))).collect::<Vec<_>>();
    let found = ends(&prj);
    assert_eq!(found.len(), 2, "both ends of a lone wire");
    assert_ne!(found[0].finding_key(), found[1].finding_key());
    let b = found.iter().find(|i| i.discriminator.as_deref() == Some("b")).expect("end b");
    accept(&mut prj, b, true, "", "", "");
    let other = prj.new_id();
    prj.pages[pi].wires.push(Wire { id: other, a: openecraft_core::geom::p(300.0, 200.0), b: openecraft_core::geom::p(300.0, 220.0), ..Default::default() });
    let after = apply_settings(&prj, ends(&prj));
    assert_eq!(after.len(), 1, "end a is connected");
    assert!(after[0].accepted, "end b keeps its key");
}

/// The mounting marks, the climate and the harnesses name their objects instead of keying by their names and translated
/// texts: an accepted finding stays accepted after a rename and in another language.
#[test]
fn findings_of_enclosures_items_and_harnesses_stay_accepted_after_a_rename_and_in_another_language() {
    use openecraft_i18n::{with_lang, Lang};
    let mut prj = Project::default();
    let item = openecraft_core::panel::PanelItem { id: 2, kind: openecraft_core::panel::ItemKind::Device, tag: "-K1".into(), x: 10.0, ..Default::default() };
    prj.layout.enclosures.push(openecraft_core::panel::Enclosure { id: 1, name: "+A".into(), items: vec![item], ..Default::default() });
    prj.mounting_marks.push(openecraft_core::mounting::MountingMark { item: 2, mark: openecraft_core::model::wiring::Mark::Done, note: String::new(), x: 0.0, y: 0.0, part: String::new() });
    prj.harnesses.push(openecraft_core::model::harness::Harness { id: 3, tag: "=A1-WH1".into(), ..Default::default() });
    let found = |prj: &Project| {
        let an = Analysis::build(prj);
        let mut v = check_mounting_marks(prj);
        v.extend(check_harnesses(prj, &an).into_iter().filter(|i| i.key() == Some("Harness {} has no wires")));
        v
    };
    let before = with_lang(Lang::En, || found(&prj));
    assert_eq!(before.len(), 2, "{before:?}");
    for i in &before {
        accept(&mut prj, i, true, "", "", "");
    }
    prj.layout.enclosures[0].name = "+B".into();
    prj.layout.enclosures[0].items[0].tag = "-K2".into();
    prj.harnesses[0].tag = "=A1-WH2".into();
    for lang in [Lang::En, Lang::De] {
        let after = apply_settings(&prj, with_lang(lang, || found(&prj)));
        assert_eq!(after.len(), 2);
        assert!(after.iter().all(|i| i.accepted), "{lang:?}: {:?}", after.iter().filter(|i| !i.accepted).map(Issue::message).collect::<Vec<_>>());
    }
}

/// Roadmap 2.34 PR 2: every finding whose key changed with its discriminator or its objects is still accepted by the key
/// earlier versions stored, is not listed as stale, and gets its new key once; on every example, the demo and the demo
/// with what no example has.
#[test]
fn findings_accepted_by_their_former_keys_stay_accepted_and_get_their_new_keys() {
    let mut changed = 0;
    for (name, mut prj) in projects().into_iter().filter(|(name, _)| name != "benchmark") {
        // The accepted messages are no part of the analysis: one build serves every run.
        let an = Analysis::build(&prj);
        let issues = run_builtin(&prj, &an);
        let former: Vec<String> = issues.iter().filter_map(Issue::former_key).collect();
        changed += former.len();
        prj.check_settings.accepted = former.iter().map(|id| openecraft_core::model::checks::Accepted { id: id.clone(), ..Default::default() }).collect();
        let issues = run_builtin(&prj, &an);
        let missed: Vec<String> = issues.iter().filter(|i| i.former_key().is_some() && !i.accepted).map(Issue::message).collect();
        assert!(missed.is_empty(), "{name}: {missed:?}");
        assert!(stale_accepted(&prj, &issues).is_empty(), "{name}");
        follow_former_keys(&mut prj, &issues);
        let keys: BTreeSet<String> = issues.iter().filter(|i| i.former_key().is_some()).map(Issue::finding_key).collect();
        let stored: BTreeSet<String> = prj.check_settings.accepted.iter().map(|a| a.id.clone()).collect();
        assert_eq!(stored, keys, "{name}");
        assert!(former.is_empty() || prj.file_format() >= openecraft_core::model::DATED_FORMAT, "{name}");
        let again = run_builtin(&prj, &an);
        assert!(again.iter().filter(|i| i.former_key().is_some()).all(|i| i.accepted), "{name}");
        assert_eq!(follow_former_keys(&mut prj, &again), 0, "{name}: once");
    }
    assert!(changed > 10, "the projects have findings whose key changed: {changed}");
}

#[test]
fn cable_cores_report_stale_rows_keys_and_shields_and_a_connection_carried_twice() {
    let mut prj = demo_project();
    prj.normalize();
    // Without the rows the demo takes from its wires: the rows below are all there are.
    prj.cables.iter_mut().for_each(|c| c.core_rows.clear());
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let connections = openecraft_core::netlist::connections(&prj, &nl, &open);
    let key = connections[0].key;
    let c = prj.cables.iter_mut().find(|c| c.tag == "-W1").unwrap();
    let names = c.core_list();
    c.core_row_mut(&names[0], || 90001).unwrap().connection = Some(key);
    c.shields.push(line::Shield { id: 90002, extent: line::ShieldExtent::Group, cores: vec![90001], ..Default::default() });
    assert!(check_cable_cores(&prj, &open, &connections).is_empty());
    let c = prj.cables.iter_mut().find(|c| c.tag == "-W1").unwrap();
    c.core_row_mut(&names[1], || 90003).unwrap().connection = Some(key);
    c.core_rows.push(line::Core { id: 90004, name: "ZZ".into(), connection: Some("999:0-998:0".parse().unwrap()), ..Default::default() });
    c.shields[0].cores.push(90004);
    let found: Vec<String> = check_cable_cores(&prj, &open, &connections).iter().map(|i| i.message()).collect();
    assert_eq!(found.len(), 4, "{found:?}");
    assert!(found.iter().any(|m| m.contains("is carried by 2 cores")) && found.iter().any(|m| m.contains("is not drawn")), "{found:?}");
}

#[test]
fn a_pair_of_one_core_is_reported() {
    let mut prj = demo_project();
    prj.normalize();
    let open = Netlist::build(&prj, false);
    let connections = openecraft_core::netlist::connections(&prj, &Netlist::build(&prj, true), &open);
    let before = check_cable_cores(&prj, &open, &connections).len();
    let mut found = |pairs: &str| {
        prj.cables.iter_mut().find(|c| c.tag == "-W1").unwrap().core_pairs = pairs.into();
        check_cable_cores(&prj, &open, &connections).iter().map(|i| i.message()).skip_while(|m| !m.contains("pair")).collect::<Vec<_>>()
    };
    assert!(found("1 1").is_empty());
    let alone = found("1 1 2");
    assert_eq!(alone.len(), 1, "{alone:?}");
    assert!(alone[0].starts_with("-W1: pair 2 has only the core "), "{alone:?}");
    assert_eq!(before, check_cable_cores(&demo_project(), &open, &connections).len());
}

/// Plan 2.29, PR 4: a core of a hose line carries a hose, one of a cable an electrical connection; a core on
/// a connection of the other medium is reported, not as one that is not drawn.
#[test]
fn cable_cores_report_a_core_on_a_connection_of_another_medium() {
    let mut prj = (openecraft_core::sample::EXAMPLES.iter().find(|e| e.key == "pneumatic_press").unwrap().build)();
    prj.normalize();
    let (nl, open) = (Netlist::build(&prj, true), Netlist::build(&prj, false));
    let connections = openecraft_core::netlist::connections(&prj, &nl, &open);
    let (hose, wire) = (openecraft_core::fluid::hose_keys(&prj, &open)[0], connections[0].key);
    assert!(check_cable_cores(&prj, &open, &connections).is_empty());
    prj.cables.push(Cable { id: 90010, tag: "-H1".into(), cores: "1 2".into(), media: line::LineMedia::Hose, ..Default::default() });
    prj.cables.push(Cable { id: 90011, tag: "-W90".into(), cores: "1".into(), ..Default::default() });
    let n = prj.cables.len();
    prj.cables[n - 2].core_row_mut("1", || 90012).unwrap().connection = Some(hose);
    assert!(check_cable_cores(&prj, &open, &connections).is_empty(), "a hose on a hose line");
    prj.cables[n - 2].core_row_mut("2", || 90013).unwrap().connection = Some(wire);
    prj.cables.last_mut().unwrap().core_row_mut("1", || 90014).unwrap().connection = Some(hose);
    let found: Vec<String> = check_cable_cores(&prj, &open, &connections).iter().map(|i| i.message()).collect();
    assert_eq!(found.iter().filter(|m| m.contains("of another medium than the line")).count(), 2, "{found:?}");
    assert!(!found.iter().any(|m| m.contains("is not drawn")), "{found:?}");
}

/// Plan 2.29, PR 5: a cable with another number of cores than its part names is reported, one without
/// a part or whose part names no cores is not.
#[test]
fn a_cable_with_other_cores_than_its_part_is_reported() {
    let mut prj = demo_project();
    assert!(check_core_count(&prj).is_empty());
    prj.parts.push(openecraft_core::parts::Part { number: "TWO".into(), group: "Cables".into(), tech_data: "Cores: BN BU".into(), ..Default::default() });
    prj.parts.push(openecraft_core::parts::Part { number: "BARE".into(), group: "Cables".into(), ..Default::default() });
    let c = prj.cables.iter_mut().find(|c| c.tag == "-W1").unwrap();
    (c.part, c.cores) = ("TWO".into(), "BN BU GNYE".into());
    let found: Vec<String> = check_core_count(&prj).iter().map(|i| i.message()).collect();
    assert_eq!(found, ["-W1: 3 cores, its part TWO has 2"]);
    prj.cables.iter_mut().find(|c| c.tag == "-W1").unwrap().part = "BARE".into();
    assert!(check_core_count(&prj).is_empty());
}

#[test]
fn connection_points_used_by_two_functions_of_a_device_are_reported() {
    let mut prj = demo_project();
    let shared = |prj: &Project| {
        let idx = openecraft_core::index::Index::build(prj);
        let nl = openecraft_core::netlist::Netlist::build(prj, true);
        check(prj, &idx, &nl).into_iter().filter(|i| i.message().contains("connection points") || i.message().contains("main function placed")).collect::<Vec<_>>()
    };
    assert!(shared(&prj).is_empty(), "{:?}", shared(&prj).iter().map(Issue::message).collect::<Vec<_>>());
    // A contact of a device, and a schematic page it is not on.
    let idx = openecraft_core::index::Index::build(&prj);
    let (tag, at) = idx.sorted_tags().into_iter().find_map(|t| idx.devices[t].auxs.iter().find(|l| prj.pages[l.page].symbols.iter().any(|s| s.id == l.sym_id && s.pins.iter().all(|p| !p.is_empty()))).map(|l| (t.clone(), *l))).unwrap();
    let contact = prj.pages[at.page].symbols.iter().find(|s| s.id == at.sym_id).unwrap().clone();
    let other = prj.pages.iter().position(|p| p.kind == PageKind::Schematic && prj.analysed(p) && !p.symbols.iter().any(|s| s.tag == tag)).unwrap();
    let mut second = SymbolInst { id: prj.new_id(), pos: openecraft_core::geom::p(380.0, 60.0), ..contact.clone() };
    // A further placement of the contact: no message.
    second.function = contact.id;
    second.label.clear();
    prj.pages[other].symbols.push(second.clone());
    assert!(shared(&prj).is_empty(), "{:?}", shared(&prj).iter().map(Issue::message).collect::<Vec<_>>());
    // A second function with the same connection points: one error at the later page.
    prj.pages[other].symbols.pop();
    second.function = 0;
    second.label = contact.label.clone();
    prj.pages[other].symbols.push(second.clone());
    let found = shared(&prj);
    let (first, last) = if other < at.page { (other, at.page) } else { (at.page, other) };
    let text = format!("{tag}: connection points {} used by 2 functions (pages {}, {})", contact.pins.join("/"), prj.pages[first].name, prj.pages[last].name);
    assert_eq!(found.iter().map(Issue::message).collect::<Vec<_>>(), [text]);
    assert_eq!(found[0].severity, Severity::Error);
    assert_eq!(found[0].target.map(|t| t.0), Some(last));
    // The quick fix makes the new drawing, the one without wires, the pair cross-reference of the contact.
    let fix = found[0].fix.clone().expect("a quick fix");
    assert_eq!((fix.command.as_str(), &fix.args), ("link_placement", &serde_json::json!({ "id": second.id, "function": contact.id })));
    assert_eq!(fix.title(), format!("Make the drawing on page {} a pair cross-reference of the function on page {}", prj.pages[other].name, prj.pages[at.page].name));
    let mut fixed = prj.clone();
    openecraft_core::placements::link(&mut fixed, second.id, contact.id).unwrap();
    assert!(shared(&fixed).is_empty(), "{:?}", shared(&fixed).iter().map(Issue::message).collect::<Vec<_>>());
    // Drawn single-line beside the multi-line contact: another representation, no message.
    let single = openecraft_core::symbols::library().iter().find(|d| d.category == openecraft_core::symbols::Category::SingleLine && d.func.has_tag()).unwrap().key.to_string();
    prj.pages[other].symbols.last_mut().unwrap().sym = single;
    assert!(shared(&prj).is_empty(), "{:?}", shared(&prj).iter().map(Issue::message).collect::<Vec<_>>());
    // A main function drawn twice keeps its own message only.
    prj.pages[other].symbols.pop();
    let pi = prj.pages.iter().position(|p| p.symbols.iter().any(|s| s.tag == "-F1")).unwrap();
    let mut main = prj.pages[pi].symbols.iter().find(|s| s.tag == "-F1").unwrap().clone();
    main.id = prj.new_id();
    main.pos = openecraft_core::geom::p(360.0, 200.0);
    prj.pages[pi].symbols.push(main);
    let found = shared(&prj);
    assert_eq!(found.iter().map(Issue::message).collect::<Vec<_>>(), ["-F1: main function placed 2 times"]);
    assert_eq!(found[0].fix.as_ref().map(|f| f.command.as_str()), Some("link_placement"), "the same quick fix");
}

#[test]
fn two_kinds_of_contact_with_the_same_connection_points_get_no_quick_fix() {
    let mut prj = demo_project();
    let contact = prj.pages.iter().flat_map(|pg| &pg.symbols).find(|s| s.sym == "no" && s.pins == ["13", "14"]).unwrap().clone();
    let other = prj.pages.iter().position(|p| p.kind == PageKind::Schematic && prj.analysed(p) && !p.symbols.iter().any(|s| s.tag == contact.tag)).unwrap();
    // A normally closed contact with the designations of the normally open one: no pair cross-reference, no further placement.
    let nc = SymbolInst { id: prj.new_id(), sym: "nc".into(), pos: openecraft_core::geom::p(380.0, 60.0), ..contact.clone() };
    prj.pages[other].symbols.push(nc.clone());
    let idx = openecraft_core::index::Index::build(&prj);
    let nl = openecraft_core::netlist::Netlist::build(&prj, true);
    let found: Vec<Issue> = check(&prj, &idx, &nl).into_iter().filter(|i| i.message().contains("connection points 13/14")).collect();
    assert_eq!(found.len(), 1, "{:?}", found.iter().map(Issue::message).collect::<Vec<_>>());
    assert!(found[0].fix.is_none(), "link_placement refuses it: {:?}", found[0].fix);
    assert!(!openecraft_core::placements::can_link(&prj, nc.id, contact.id) && !openecraft_core::placements::can_link(&prj, contact.id, nc.id));
}

/// Roadmap 2.22, decision 9: a part without the accessory it requires is reported until the
/// accessory accompanies it.
#[test]
fn a_part_without_its_required_accessory_is_reported() {
    use openecraft_core::parts::PartRole;
    let mut prj = demo_project();
    let report = |prj: &Project| check_required_accessories(prj, &openecraft_core::index::Index::build(prj)).iter().map(Issue::message).collect::<Vec<_>>();
    assert!(report(&prj).is_empty(), "{:?}", report(&prj));
    with_a_missing_required_accessory(&mut prj);
    assert_eq!(report(&prj), ["-ZZ-K1: part ZZ.K lacks its required accessory ZZ.AUX"]);
    let id = prj.devices["-ZZ-K1"].parts[0].id;
    let aux = openecraft_core::model::PartRef { number: "ZZ.AUX".into(), id: prj.new_id(), role: PartRole::Accessory, accessory_of: id, ..Default::default() };
    prj.devices.entry("-ZZ-K1".into()).or_default().parts.push(aux);
    assert!(report(&prj).is_empty());
    // Of a list to choose from any one, reported by the name of the list (roadmap F13.4).
    let mut list = openecraft_core::parts::accessory::new_list("LIST.1".into(), "Contacts");
    list.components.push(openecraft_core::parts::Component { number: "ZZ.OTHER".into(), quantity: 1.0 });
    prj.parts.push(list);
    prj.parts.iter_mut().find(|p| p.number == "ZZ.K").unwrap().required_accessories = vec!["LIST.1".into()];
    assert_eq!(report(&prj), ["-ZZ-K1: part ZZ.K lacks an accessory of the list Contacts"]);
    prj.parts.last_mut().unwrap().components.push(openecraft_core::parts::Component { number: "ZZ.AUX".into(), quantity: 1.0 });
    assert!(report(&prj).is_empty());
}

/// Roadmap 2.22 PR 4: every part on the way of an assembly that contains itself is reported; a
/// part that only leads into it is not.
#[test]
fn an_assembly_that_contains_itself_is_reported() {
    use openecraft_core::parts::{Component, Part};
    let mut prj = demo_project();
    let check = builtin().into_iter().find(|c| c.name == "assembly_cycle").unwrap();
    let report = |prj: &Project| (check.run)(prj, &Analysis::build(prj)).unwrap().iter().map(Issue::message).collect::<Vec<_>>();
    assert!(report(&prj).is_empty(), "{:?}", report(&prj));
    let part = |number: &str, of: &str| Part { number: number.into(), components: vec![Component { number: of.into(), quantity: 1.0 }], ..Default::default() };
    prj.parts.extend([part("ZZ.A", "ZZ.B"), part("ZZ.B", "ZZ.A"), part("ZZ.LEAD", "ZZ.A")]);
    assert_eq!(report(&prj), ["Part ZZ.A contains itself: ZZ.A > ZZ.B > ZZ.A", "Part ZZ.B contains itself: ZZ.B > ZZ.A > ZZ.B"]);
}

#[test]
fn the_connection_checks_are_kept_by_an_edit_of_what_they_do_not_read() {
    for name in ["cable_sizing", "short_circuit", "terminal_clamps", "installation", "assembly_ratings", "busbar_ratings", "emc", "rule_sets", "clamp_wires"] {
        let check = builtin().into_iter().find(|c| c.name == name).unwrap();
        let mut prj = demo_project();
        let mut cache = openecraft_core::analysis::QueryDb::default();
        let first = ask(&mut cache, &check, &prj);
        let ran = cache.checks_mut().recomputed();
        // The project info (but by the rule sets), the revisions, the report blocks and the counter of ids are not read.
        if name != "rule_sets" {
            prj.info.name.push('x');
        }
        prj.revisions.push(Default::default());
        prj.report_blocks.push(Default::default());
        prj.next_id += 10;
        assert_eq!(ask(&mut cache, &check, &prj), first, "{name}");
        assert_eq!(cache.checks_mut().recomputed(), ran, "{name}: nothing it reads changed");
    }
}

/// Roadmap 2.22: a variant contains the components of its base.
#[test]
fn an_assembly_that_contains_itself_through_the_base_of_a_variant_is_reported() {
    use openecraft_core::parts::{Component, Part};
    let mut prj = demo_project();
    let check = builtin().into_iter().find(|c| c.name == "assembly_cycle").unwrap();
    let report = |prj: &Project| (check.run)(prj, &Analysis::build(prj)).unwrap().iter().map(Issue::message).collect::<Vec<_>>();
    let part = |number: &str, of: &str| Part { number: number.into(), components: vec![Component { number: of.into(), quantity: 1.0 }], ..Default::default() };
    prj.parts.extend([part("ZZ.A", "ZZ.B"), part("ZZ.C", "ZZ.A"), Part { number: "ZZ.B".into(), variant_of: "ZZ.C".into(), ..Default::default() }]);
    assert_eq!(report(&prj), ["Part ZZ.A contains itself: ZZ.A > ZZ.B > ZZ.A", "Part ZZ.B contains itself: ZZ.B > ZZ.A > ZZ.B"]);
}

/// Roadmap 2.22 PR 5: every part on the way of a variant that is its own base is reported.
#[test]
fn a_variant_that_is_its_own_base_is_reported() {
    use openecraft_core::parts::Part;
    let mut prj = demo_project();
    let check = builtin().into_iter().find(|c| c.name == "variant_cycle").unwrap();
    let report = |prj: &Project| (check.run)(prj, &Analysis::build(prj)).unwrap().iter().map(Issue::message).collect::<Vec<_>>();
    assert!(report(&prj).is_empty(), "{:?}", report(&prj));
    let part = |number: &str, of: &str| Part { number: number.into(), variant_of: of.into(), ..Default::default() };
    prj.parts.extend([part("ZZ.A", "ZZ.B"), part("ZZ.B", "ZZ.A"), part("ZZ.LEAD", "ZZ.A")]);
    assert_eq!(report(&prj), ["Part ZZ.A is a variant of itself: ZZ.A > ZZ.B > ZZ.A", "Part ZZ.B is a variant of itself: ZZ.B > ZZ.A > ZZ.B"]);
}

/// Plan 4.7, PR 3: path areas that overlap, lie outside the border or have no size are reported, on the first page
/// that uses the frame; the built-in frames and the examples have none.
#[test]
fn path_areas_of_a_plot_frame_that_overlap_lie_outside_or_have_no_size_are_reported() {
    let check = builtin().into_iter().find(|c| c.name == "plot_frame_areas").expect("registered");
    let run = |prj: &Project| (check.run)(prj, &Analysis::build(prj)).unwrap();
    for (key, prj) in projects() {
        assert!(run(&prj).is_empty(), "{key}");
    }
    let mut prj = demo_project();
    let mut frame = openecraft_core::frame::of_page(&prj, 1);
    frame.name = "Free".into();
    // The even grid written as areas is no finding.
    frame.column_areas = (0..frame.column_count()).map(|i| { let (x, w) = frame.column_span(i); [x, w] }).collect();
    frame.row_areas = (0..frame.row_count()).map(|i| { let (y, h) = frame.row_span(i); [y, h] }).collect();
    openecraft_core::frame::set(&mut prj, frame.clone()).unwrap();
    prj.pages[1].frame = "Free".into();
    assert!(run(&prj).is_empty(), "{:?}", run(&prj));
    let b = frame.border();
    frame.column_areas[1][0] -= 5.0;
    frame.column_areas[2][1] = 0.0;
    frame.row_areas[0][0] = b.min.y - 10.0;
    openecraft_core::frame::set(&mut prj, frame).unwrap();
    let issues = run(&prj);
    let messages: Vec<String> = issues.iter().map(|i| i.message()).collect();
    assert_eq!(messages, ["Plot frame Free: columns 1 and 2 overlap", "Plot frame Free: column 3 has no width", "Plot frame Free: row A lies outside the border"], "{messages:?}");
    assert!(issues.iter().all(|i| (i.severity, i.target) == (Severity::Warning, Some((1, 0)))), "{issues:?}");
}

#[test]
fn every_built_in_check_has_its_trade_and_fluid_power_is_no_electrical_check() {
    let checks = builtin();
    let trade = |name: &str| checks.iter().find(|c| c.name == name).expect("registered").trade.as_str();
    assert_eq!((trade("devices"), trade("fluid_and_process"), trade("installation"), trade("duct_fill"), trade("page_numbers")), ("electrical", "fluid", "installation", "mechanical", ""));
    assert_eq!(trade("plot_frame_areas"), "", "plot frames are shared by all trades");
    assert_eq!(trade("symbol_inputs"), "", "symbols of every trade can have inputs");
    assert_eq!(trade("macro_values"), "", "macros of every trade can have parameters");
    assert!(checks.iter().all(|c| c.trade == trade_of(&c.name)));
}

/// Roadmap 2.16: the devices of the examples without a placed main function are those of the panel layout alone, and
/// the strips, plugs, PLC cards and meter bars among them are not listed.
#[test]
fn the_examples_list_only_devices_that_are_in_the_panel_layout_alone() {
    let mut found: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let demo = ("demo", demo_project as fn() -> Project);
    for (key, build) in openecraft_core::sample::EXAMPLES.iter().map(|e| (e.key, e.build)).chain([demo]) {
        let prj = build();
        let issues = check_main_functions(&prj, &Index::build(&prj));
        assert!(issues.iter().all(|i| i.severity == Severity::Info), "{key}");
        if !issues.is_empty() {
            found.insert(key, issues.iter().map(|i| i.message()).collect());
        }
    }
    assert_eq!(found["office_building"], ["=PV-T1: main function not placed"]);
    assert_eq!(found["office_installation_plans"], ["=PV-T1: main function not placed"]);
    assert_eq!(found["office_lighting"].len(), 20, "the luminaires of the lighting calculation");
    assert_eq!(found.len(), 3, "{found:?}");
}

#[test]
fn the_standards_name_a_symbol_once_for_all_values_it_is_placed_with() {
    let mut prj = Project::default();
    for (id, sym) in [(1, "inst_socket_outlet"), (2, "inst_socket_outlet?outlets=2"), (3, "inst_socket_outlet?outlets=3@2")] {
        prj.pages[0].symbols.push(openecraft_core::model::SymbolInst { id, sym: sym.into(), ..Default::default() });
    }
    let symbols: Vec<String> = used_library_keys(&prj).into_iter().filter(|(kind, _)| *kind == "symbol").map(|(_, key)| key).collect();
    assert_eq!(symbols, ["inst_socket_outlet"]);
}

#[test]
fn the_standards_name_a_macro_of_a_box_from_further_down_the_list() {
    use openecraft_core::model::{macro_box::MacroBox, macros::Macro};
    let mut prj = Project::default();
    for (standard, name) in [("acme", "Lamp"), ("iec", "Motor"), ("iec", "Pump")] {
        prj.standards.order.push(standard.into());
        prj.standards.libraries.entry(standard.into()).or_default().component_class.push(Macro { name: name.into(), ..Default::default() }.into());
    }
    prj.standards.order.dedup();
    prj.pages[0].macro_boxes = ["Lamp", "Motor", "Unknown"].map(|name| MacroBox { name: name.into(), ..Default::default() }).into();
    let told: Vec<String> = check_standards(&prj, &used_library_keys(&prj)).iter().map(|i| i.message()).collect();
    assert_eq!(told, ["Macro Motor comes from standard iec, further down the list than acme"]);
}

/// Plan 2.29, PR 3b: a wire of a cable takes the core of the row that carries its connection.
#[test]
fn a_wire_whose_connection_a_core_row_carries_has_a_core() {
    let mut prj = demo_project();
    let an = Analysis::build(&prj);
    let alone = |c: &openecraft_core::netlist::Connection| an.connections.iter().filter(|o| o.wires.iter().any(|w| c.wires.contains(w))).count() == 1;
    let c = an.connections.iter().find(|c| c.cable.is_empty() && !c.wires.is_empty() && alone(c)).unwrap();
    let ((page, wire), key) = (c.wires[0], c.key);
    let id = prj.new_id();
    prj.cables.push(openecraft_core::model::Cable { id, tag: "-W90".into(), cores: "1 2".into(), ..Default::default() });
    prj.pages[page].wires.iter_mut().find(|w| w.id == wire).unwrap().set_cable("-W90");
    let without = |prj: &Project| {
        let an = Analysis::build(prj);
        check_wires(prj, &an.netlist, &an.open, &an.connections).iter().filter(|i| i.message() == "-W90: wire without core designation").count()
    };
    assert_eq!(without(&prj), 1);
    prj.cables.last_mut().unwrap().core_row_mut("2", || id + 1).unwrap().connection = Some(key);
    assert_eq!(without(&prj), 0);
}

#[test]
fn a_record_that_names_a_deleted_object_is_reported() {
    let mut prj = Project::new_default();
    let page = prj.pages[0].id;
    prj.record_kinds.insert("probe.point".into(), serde_json::from_value(serde_json::json!({ "title": "Measuring point", "fields": { "page": { "type": "object" }, "count": { "type": "number" } } })).unwrap());
    prj.records.insert(77, serde_json::from_value(serde_json::json!({ "kind": "probe.point", "fields": { "page": page, "count": 987_654 } })).unwrap());
    assert!(records_without_object(&prj).is_empty());
    prj.pages.remove(0);
    let issues = check_record_references(&records_without_object(&prj));
    assert_eq!(issues.len(), 1);
    assert!(issues[0].message().contains("Measuring point"), "{}", issues[0].message());
}

/// The one list of the checks whose findings only a person accepts (`signoff::SAFETY_CHECKS`) follows the registry: every
/// check that runs the functional safety, the short-circuit calculation or the ratings against it is on it, and so is one
/// whose name or title says it. The registry has no mark of its own to hang it on.
#[test]
fn the_safety_checks_are_all_on_the_list_of_the_sign_offs() {
    use openecraft_core::signoff::{SAFETY_CHECKS, SAFETY_TRADE};
    let source = include_str!("../checks.rs").replace("\r\n", "\n");
    let body = &source[source.find("pub fn builtin()").unwrap()..];
    let body = &body[..body.find("\n}\n").unwrap()];
    let checks = builtin();
    let place = |name: &str| ["reading(", "Check::declared("].iter().find_map(|f| body.find(&format!("{f}\"{name}\"")));
    let mut starts: Vec<usize> = checks.iter().filter_map(|c| place(&c.name)).collect();
    starts.sort_unstable();
    let mut found = Vec::new();
    for c in &checks {
        let entry = place(&c.name).map_or("", |at| &body[at..starts.iter().copied().find(|s| *s > at).unwrap_or(body.len())]);
        let runs = ["::safety::", "::shortcircuit::", "::assembly::"].iter().any(|m| entry.contains(m)) || c.name == openecraft_core::signoff::NUMBERS;
        let said = format!("{} {}", c.name, c.title).to_lowercase();
        if runs || ["safety", "short circuit", "short_circuit", "short-circuit", "sccr"].iter().any(|w| said.contains(w)) {
            found.push(c.name.as_str());
        }
    }
    found.sort_unstable();
    let mut listed = SAFETY_CHECKS.to_vec();
    listed.sort_unstable();
    assert_eq!(found, listed, "add the check to openecraft_core::signoff::SAFETY_CHECKS");
    // The numbers are of no trade: every scheme runs them.
    assert!(SAFETY_CHECKS.iter().all(|c| trade_of(c) == if *c == openecraft_core::signoff::NUMBERS { "" } else { SAFETY_TRADE }));
}

/// The "done when" of roadmap F04.5.
#[test]
fn a_device_box_with_corners_and_points_entered_with_their_device_passes_the_checks() {
    use openecraft_core::device_boxes;
    use openecraft_core::geom::p;
    use openecraft_core::model::Wire;
    let mut prj = Project::default();
    prj.pages[0].scale = 0.5;
    let mut ids = Vec::new();
    for x in [0.0, 120.0] {
        let outline = [p(40.0, 40.0), p(80.0, 40.0), p(80.0, 60.0), p(120.0, 60.0), p(120.0, 100.0), p(40.0, 100.0)].map(|q| q + p(x, 0.0));
        let id = device_boxes::add_outline_box(&mut prj, 0, &outline, "", "Control module").unwrap();
        device_boxes::set_scale_texts(&mut prj, 0, id, true).unwrap();
        let tag = prj.pages[0].symbols.last().unwrap().tag.clone();
        for (dx, name) in [(92.0, "L"), (100.0, "N")] {
            let at = p(x + dx, 60.0);
            let (device, designation) = device_boxes::entered_point(&prj, 0, at, &format!("{tag}:{name}")).unwrap();
            ids.push(device_boxes::place_point(&mut prj, 0, at, 0, &device, &designation).unwrap());
        }
    }
    for (x, y) in [(92.0, 20.0), (100.0, 28.0)] {
        let id = prj.new_id();
        prj.pages[0].wires.push(Wire { id, a: p(x, 56.0), b: p(x, y), ..Default::default() });
        let id = prj.new_id();
        prj.pages[0].wires.push(Wire { id, a: p(x, y), b: p(x + 120.0, y), ..Default::default() });
        let id = prj.new_id();
        prj.pages[0].wires.push(Wire { id, a: p(x + 120.0, y), b: p(x + 120.0, 56.0), ..Default::default() });
    }
    let found = |prj: &Project| -> Vec<String> { crate::checked_analysis(prj).issues.iter().filter(|i| i.severity != Severity::Info).map(|i| i.message()).collect() };
    assert!(found(&prj).is_empty(), "{:?}", found(&prj));
    // Texts drawn half as large are measured as drawn: too small to read.
    prj.pages[0].scale = 2.0;
    let small = found(&prj);
    assert!(small.len() == 2 && small.iter().all(|m| m.contains("mm high")), "{small:?}");
    let at = |id: &u64| prj.pages[0].symbols.iter().position(|s| s.id == *id).unwrap();
    let names: Vec<String> = ids.iter().map(|id| openecraft_core::netlist::pin_designation(&prj, openecraft_core::netlist::PinRef { page: 0, sym: at(id), pin: 0 })).collect();
    assert_eq!(names, ["-A1:L", "-A1:N", "-A2:L", "-A2:N"]);
}

/// The messages of the errors of the checks with these names.
fn errors_of(prj: &Project, names: &[&str]) -> Vec<String> {
    let an = openecraft_core::analysis::Analysis::build(prj);
    let checks = builtin().into_iter().filter(|c| names.contains(&c.name.as_str()));
    checks.flat_map(|c| (c.run)(prj, &an).unwrap()).filter(|i| i.severity == Severity::Error).map(|i| i.message()).collect()
}

#[test]
fn a_wire_between_the_interruption_points_of_two_potentials_is_a_short_circuit() {
    let joined = |a: (&str, &str), b: (&str, &str)| {
        let mut k = openecraft_core::testkit::Kit::new();
        let (a, b) = (k.sym(a.0, 100.0, 100.0, "", a.1), k.sym(b.0, 140.0, 100.0, "", b.1));
        k.wire((a, ""), (b, ""));
        k.prj
    };
    let prj = joined(("intr", "+24V"), ("intr", "0V"));
    assert_eq!(errors_of(&prj, &["devices"]), ["Short circuit between potentials +24V / 0V"]);
    let an = openecraft_core::analysis::Analysis::build(&prj);
    let list = crate::reports::table(&prj, &an, openecraft_core::model::ReportKind::PotentialList);
    assert_eq!(list.rows.iter().map(|r| r[0].as_str()).collect::<Vec<_>>(), ["+24V / 0V"]);
    assert_eq!(errors_of(&joined(("pot_24", ""), ("pot_0v", "")), &["devices"]), ["Short circuit between potentials +24V / 0V"]);
    assert!(errors_of(&joined(("intr", "START"), ("intr", "STOP")), &["devices"]).is_empty());
    assert!(errors_of(&joined(("pot_0v", ""), ("pot_pe", "")), &["devices"]).is_empty());
}

#[test]
fn n_joined_with_pe_is_a_warning() {
    let mut k = openecraft_core::testkit::Kit::new();
    let (n, pe) = (k.sym("pot_n", 100.0, 100.0, "", "N"), k.sym("pot_pe", 140.0, 100.0, "", "PE"));
    k.wire((n, ""), (pe, ""));
    let an = openecraft_core::analysis::Analysis::build(&k.prj);
    let check = builtin().into_iter().find(|c| c.name == "devices").unwrap();
    let found: Vec<_> = (check.run)(&k.prj, &an).unwrap().into_iter().filter(|i| i.message().contains("are joined")).map(|i| (i.severity, i.message())).collect();
    assert_eq!(found, [(Severity::Warning, "The potentials N and PE are joined: check that this is intended".to_string())]);
}

/// #2686: right for a grounded supply, a mistake for one that is meant to be ungrounded.
#[test]
fn the_minus_joined_with_pe_is_a_note() {
    let mut k = openecraft_core::testkit::Kit::new();
    let (minus, pe) = (k.sym("pot_0v", 100.0, 100.0, "", ""), k.sym("pot_pe", 140.0, 100.0, "", ""));
    k.wire((minus, ""), (pe, ""));
    let an = openecraft_core::analysis::Analysis::build(&k.prj);
    let check = builtin().into_iter().find(|c| c.name == "devices").unwrap();
    let found: Vec<_> = (check.run)(&k.prj, &an).unwrap().into_iter().filter(|i| i.message().contains("joined")).map(|i| (i.severity, i.message())).collect();
    assert_eq!(found, [(Severity::Info, "0V is joined with PE: the supply is grounded".to_string())]);
}

#[test]
fn a_short_circuit_of_two_phases_adds_no_cross_section_errors() {
    use openecraft_core::parts::FnKind;
    let mut k = openecraft_core::testkit::Kit::new();
    let (l1, l2) = (k.sym("pot_l1", 60.0, 24.0, "", ""), k.sym("pot_l2", 60.0, 40.0, "", ""));
    let q1 = k.sym("mps3", 100.0, 80.0, "-Q1", "");
    let m1 = k.sym("motor3", 100.0, 120.0, "-M1", "");
    k.wire((l1, ""), (q1, "1"));
    k.wire((l2, ""), (q1, "3"));
    let load = k.wire((q1, "2"), (m1, "U1"));
    k.wire((q1, "4"), (m1, "V1"));
    k.part("-Q1", FnKind::MotorProtection, "1 2 3 4 5 6", |p| p.current = "10 A".into());
    assert!(errors_of(&k.prj, &["devices", "cable_sizing"]).is_empty());
    k.wire((l1, ""), (l2, ""));
    assert_eq!(errors_of(&k.prj, &["devices", "cable_sizing"]), ["Short circuit between potentials L1 / L2"]);
    // A cross-section set on the wire is still checked.
    k.prj.pages[0].wires.iter_mut().find(|w| w.id == load).unwrap().cross_section = "0.75 mm²".into();
    let errors = errors_of(&k.prj, &["cable_sizing"]);
    assert!(errors.len() == 1 && errors[0].starts_with("Cross-section 0.75 mm² carries "), "{errors:?}");
}

fn define_potential(prj: &mut Project, name: &str, kind: openecraft_core::model::potentials::PotentialKind, voltage: &str) {
    prj.potentials.push(openecraft_core::model::potentials::PotentialDef { name: name.into(), kind, voltage: voltage.into(), ..Default::default() });
}

#[test]
fn the_default_cross_section_of_a_common_net_is_checked() {
    use openecraft_core::parts::FnKind;
    let mut k = openecraft_core::testkit::Kit::new();
    define_potential(&mut k.prj, "2L1", openecraft_core::model::potentials::PotentialKind::L, "400 V AC");
    let (a, b) = (k.sym("pot_l1", 60.0, 24.0, "", "L1"), k.sym("pot_l1", 60.0, 40.0, "", "2L1"));
    let q1 = k.sym("mps3", 100.0, 80.0, "-Q1", "");
    let m1 = k.sym("motor3", 100.0, 120.0, "-M1", "");
    k.wire((a, ""), (q1, "1"));
    k.wire((a, ""), (b, ""));
    k.wire((q1, "2"), (m1, "U1"));
    k.part("-Q1", FnKind::MotorProtection, "1 2 3 4 5 6", |p| p.current = "10 A".into());
    let errors = errors_of(&k.prj, &["devices", "cable_sizing"]);
    assert!(errors.len() == 1 && errors[0].starts_with("Cross-section 0.75 mm² carries "), "{errors:?}");
}

#[test]
fn the_colour_of_a_common_net_is_checked_where_its_potentials_tell_it() {
    use openecraft_core::model::potentials::PotentialKind;
    let errors = |a: &str, b: &str, color: &str| {
        let mut k = openecraft_core::testkit::Kit::new();
        define_potential(&mut k.prj, "PEN", PotentialKind::Pe, "");
        define_potential(&mut k.prj, "0V_T2", PotentialKind::DcMinus, "24 V DC");
        let (a, b) = (k.sym("pot_pe", 60.0, 40.0, "", a), k.sym("pot_pe", 100.0, 40.0, "", b));
        let w = k.wire((a, ""), (b, ""));
        k.prj.pages[0].wires.iter_mut().find(|x| x.id == w).unwrap().color = color.into();
        errors_of(&k.prj, &["devices", "potentials"])
    };
    assert_eq!(errors("PE", "PEN", "BK"), ["Protective conductor PE / PEN with wire colour BK (must be GNYE)"]);
    assert!(errors("PE", "PEN", "GNYE").is_empty());
    assert!(errors("PE", "PEN", "").is_empty());
    assert_eq!(errors("0V", "0V_T2", "GNYE"), ["Wire colour GNYE is reserved for protective conductors (0V / 0V_T2)"]);
    // The blue wires of an earthed 0V and of an N on PE are no protective conductors.
    for (a, b, color) in [("0V", "PE", "BU"), ("0V", "PE", "GNYE"), ("N", "PE", "BU"), ("N", "PE", "GNYE")] {
        assert!(errors(a, b, color).is_empty(), "{a} {b} {color}");
    }
}

#[test]
fn a_terminal_part_no_terminal_uses_is_reported() {
    let mut prj = Project::default();
    for i in 0..3 {
        let id = prj.new_id();
        prj.pages[0].symbols.push(openecraft_core::model::SymbolInst { id, sym: "term".into(), tag: "-X1".into(), label: (i + 1).to_string(), pos: openecraft_core::geom::p(40.0 + 10.0 * i as f32, 100.0), ..Default::default() });
    }
    let found = |prj: &Project| -> Vec<String> { check_strips_and_plc(prj, &Netlist::build(prj, true)).into_iter().map(|i| i.message()).filter(|m| m.contains("bill of materials")).collect() };
    for number in ["GEN.TB-2.5", "GEN.TB-35"] {
        assert!(found(&prj).is_empty());
        prj.devices.entry("-X1".into()).or_default().parts.push(openecraft_core::parts::PartRef { number: number.into(), count: 1, ..Default::default() });
    }
    assert_eq!(found(&prj), ["-X1: no terminal uses part GEN.TB-35, it is missing from the bill of materials"]);
    prj.devices.get_mut("-X1").unwrap().parts[1].total = true;
    assert!(found(&prj).is_empty());
}

/// A number too large for its field in a file never passes for a value: the file is refused, or the number is told by the
/// check for such numbers, or only what is drawn depends on it. For every number field the demo project and a rule of the
/// routing have.
#[test]
fn a_number_too_large_in_a_file_never_passes_a_check() {
    use openecraft_core::model::routing3d::{ControlPoint, RouteRule, RouteStep, RuleTarget};
    use serde_json::Value;
    fn numbers(v: &Value, pointer: String, field: String, found: &mut std::collections::BTreeMap<String, String>) {
        match v {
            Value::Array(list) => list.iter().enumerate().for_each(|(i, v)| numbers(v, format!("{pointer}/{i}"), field.clone(), found)),
            Value::Object(map) => map.iter().for_each(|(key, v)| numbers(v, format!("{pointer}/{}", key.replace('~', "~0").replace('/', "~1")), format!("{field}.{key}"), found)),
            Value::Number(_) => _ = found.entry(field).or_insert(pointer),
            _ => {}
        }
    }
    let mut prj = demo_project();
    prj.layout.route_rules.push(RouteRule { id: 1, applies_to: RuleTarget::Cables, steps: vec![RouteStep::Point { point: ControlPoint { enclosure: 1, at: [1.5, 2.5, 3.5], ..Default::default() } }], ..Default::default() });
    let json: Value = serde_json::from_str(&prj.to_json()).unwrap();
    let mut found = Default::default();
    numbers(&json, String::new(), String::new(), &mut found);
    assert!(found.len() > 100, "{}", found.len());
    let check = builtin().into_iter().find(|c| c.name == "numbers_not_finite").unwrap();
    let (mut told, mut drawn) = (0, 0);
    for (field, pointer) in &found {
        let mut json = json.clone();
        *json.pointer_mut(pointer).unwrap() = serde_json::json!(1e39);
        let Ok((read, notes)) = Project::read_json_told(&json.to_string()) else { continue };
        if openecraft_core::finite::first_not_finite(&read).is_none() {
            continue;
        }
        assert_eq!(notes.len(), 1, "{field}: told on opening");
        if !(check.run)(&read, &openecraft_core::analysis::Analysis::build(&read)).unwrap().is_empty() {
            told += 1;
        } else {
            assert!(field.starts_with(".parts.model_"), "{field} passes in silence");
            drawn += 1;
        }
    }
    assert!(told > 0 && drawn > 0, "{told} told, {drawn} drawn");
}

/// A value nobody could tell when a project was rescued never lets a check pass in silence: each field a copy may leave open
/// gives a finding that names it, for as long as nothing is entered.
#[test]
fn a_value_left_unknown_in_a_rescue_copy_is_a_finding() {
    use openecraft_core::model::unreadable::copy::Rule;
    let mut prj = demo_project();
    prj.electrical.supply.ik_min = 900.0;
    prj.electrical.supply.transformer = Some(openecraft_core::model::electrical::Transformer { losses: 3000.0, ..Default::default() });
    prj.electrical.coordination = vec![openecraft_core::model::electrical::Coordination { selectivity: 1000.0, backup: 1000.0, ..Default::default() }];
    prj.pages[1].wires[0].length = 2.0;
    prj.cables[0].diameter = 9.0;
    prj.parts[0].mounting_data.power_loss = 4000.0;
    prj.parts[0].connection_points = vec![openecraft_core::parts::ConnectionPoint { pin: "1".into(), min_cross_section: 1.0, max_cross_section: 4.0, ..Default::default() }];
    type Field = fn(&mut Project) -> &mut f32;
    let odd: [(&str, Field); 10] = [
        ("electrical.supply.ik_min", |p| &mut p.electrical.supply.ik_min),
        ("electrical.supply.transformer.losses", |p| &mut p.electrical.supply.transformer.as_mut().unwrap().losses),
        ("electrical.coordination[0].selectivity", |p| &mut p.electrical.coordination[0].selectivity),
        ("electrical.coordination[0].backup", |p| &mut p.electrical.coordination[0].backup),
        ("cables[0].diameter", |p| &mut p.cables[0].diameter),
        ("cables[0].length", |p| &mut p.cables[0].length),
        ("pages[1].wires[0].length", |p| &mut p.pages[1].wires[0].length),
        ("parts[0].mounting_data.power_loss", |p| &mut p.parts[0].mounting_data.power_loss),
        ("parts[0].connection_points[0].min_cross_section", |p| &mut p.parts[0].connection_points[0].min_cross_section),
        ("parts[0].connection_points[0].max_cross_section", |p| &mut p.parts[0].connection_points[0].max_cross_section),
    ];
    let check = builtin().into_iter().find(|c| c.name == "numbers_not_finite").unwrap();
    let found = |prj: &Project| (check.run)(prj, &openecraft_core::analysis::Analysis::build(prj)).unwrap().iter().map(|i| i.message()).collect::<Vec<_>>();
    assert!(found(&prj).is_empty());
    for (path, field) in odd {
        let mut lost = prj.clone();
        *field(&mut lost) = f32::NAN;
        let rescue = openecraft_core::rescue::Rescue::of_project(&lost).unwrap().unwrap();
        assert!(rescue.missing().iter().all(|m| m.rule == Rule::Unknown) && rescue.asked()[0].path == path, "{:?}", rescue.missing());
        let (mut copy, _) = rescue.copy(&[(path.to_string(), None)].into(), "Ann", "").unwrap();
        let issues = found(&copy);
        assert!(issues.len() == 1 && issues[0].contains(path), "{path}: {issues:?}, {:?}", copy.check_settings.unknown_values);
        *field(&mut copy) = 5.0;
        assert!(found(&copy).is_empty(), "{path} entered");
    }
}

#[test]
fn a_configuration_whose_pages_are_outdated_or_whose_rules_fail_is_found() {
    use openecraft_core::config::instances::generate;
    use openecraft_core::macro_class::instances::{create, set_values};
    let mut prj = Project::new_default();
    let lib = serde_json::from_value(serde_json::json!({ "macros": [
        { "name": "Station", "parameters": [{ "name": "pumps", "kind": "number", "default": "2" }], "components": [{ "key": "pump", "macro": "Pump", "count": "12 / pumps", "values": { "number": "index" } }] },
        { "name": "Pump", "kind": "Page", "clip": { "texts": [{ "id": 1, "text": "{number}", "size": 2.5 }] } }
    ] }));
    let id = create(&mut prj, &lib.unwrap(), "North", "Station").unwrap();
    let check = builtin().into_iter().find(|c| c.name == "configurations").unwrap();
    let found = |prj: &Project| (check.run)(prj, &Analysis::build(prj)).unwrap();
    let give = |prj: &mut Project, pumps: &str| set_values(prj, id, &[("pumps".to_string(), Some(pumps.to_string()))].into(), &Default::default()).unwrap();
    assert_eq!(found(&prj)[0].message(), "Configuration North: its pages are outdated (missing: 6, to change: 0, without a component: 0)");
    generate(&mut prj, id).unwrap();
    assert!(found(&prj).is_empty());
    give(&mut prj, "3");
    let issues = found(&prj);
    assert_eq!((issues.len(), issues[0].severity, issues[0].message().as_str()), (1, Severity::Warning, "Configuration North: its pages are outdated (missing: 0, to change: 0, without a component: 2)"));
    generate(&mut prj, id).unwrap();
    give(&mut prj, "0");
    let issues = found(&prj);
    assert_eq!((issues.len(), issues[0].severity), (1, Severity::Error));
    assert!(issues[0].message().starts_with("Configuration North: component pump fails: "), "{}", issues[0].message());
    // A kept macro is part of what the check reads.
    give(&mut prj, "3");
    assert!(found(&prj).is_empty());
    prj.component_classes.retain(|m| m.name != "Pump");
    assert!(found(&prj).iter().all(|i| i.severity == Severity::Error) && !found(&prj).is_empty());
}

#[test]
fn a_view_of_an_enclosure_that_is_gone_is_reported_on_its_mounting_layout_page() {
    let mut prj = demo_project();
    let page = prj.pages.iter().position(|p| matches!(p.kind, PageKind::Mounting(_))).unwrap();
    let found = |prj: &Project| check_layout(prj).iter().filter(|i| i.message().ends_with("its enclosure no longer exists")).count();
    prj.pages[page].mounting_views = vec![FaceView::default()];
    assert_eq!(found(&prj), 0);
    prj.pages[page].mounting_views.push(FaceView { enclosure: Some(u64::MAX), ..FaceView::default() });
    assert_eq!(found(&prj), 1);
}

/// Issue #2749: the shield of -W1 wired to PE is no device, core or load, and only what is missing is reported.
#[test]
fn a_wired_shield_point_brings_no_findings_and_an_open_one_is_reported() {
    use openecraft_core::{geom::p, model::{routing3d::ShieldEnds, Wire}, ops, shield_point, symbols::CABLE_SHIELD};
    let mut prj = demo_project();
    prj.normalize();
    // Where the texts of the sheet run into each other is not looked at.
    let found = |prj: &Project| {
        let mut v: Vec<String> = crate::checked_analysis(prj).issues.iter().map(|i| i.message()).filter(|m| !m.starts_with("A text of")).collect();
        v.sort();
        v
    };
    let devices = |prj: &Project| crate::checked_analysis(prj).index.sorted_tags().iter().map(|t| t.to_string()).collect::<Vec<String>>();
    let cable = prj.cables.iter().position(|c| c.tag == "-W1").unwrap();
    let id = prj.new_id();
    prj.cables[cable].shields.push(line::Shield { id, ends: ShieldEnds::First, ..Default::default() });
    prj.normalize();
    let (before, tags) = (found(&prj), devices(&prj));
    // Beside -X1:PE, from which the PE core of the cable goes to the motor.
    let (at, earth) = (p(100.0, 148.0), p(84.0, 148.0));
    let def = prj.symbol(CABLE_SHIELD).unwrap();
    let s = ops::new_symbol(&mut prj, 1, &Default::default(), &def, at - def.pins[0].pos, 0, false);
    let point = s.id;
    prj.pages[1].symbols.push(s);
    assert!(found(&prj).iter().any(|m| m.contains("no cable is chosen")), "{:?}", found(&prj));
    shield_point::choose(&mut prj, point, "-W1", None).unwrap();
    assert!(found(&prj).iter().any(|m| m.contains("Open connection point -W1:SH")), "{:?}", found(&prj));
    let wire = prj.new_id();
    prj.pages[1].wires.push(Wire { id: wire, a: at, b: earth, ..Default::default() });
    prj.normalize();
    let (clamp, rest): (Vec<String>, Vec<String>) = found(&prj).into_iter().partition(|m| m.contains("2 wires at one clamp"));
    assert_eq!((clamp.len(), rest), (1, before), "the core and the shield share the lower clamp of -X1:PE");
    assert_eq!(devices(&prj), tags);
}
