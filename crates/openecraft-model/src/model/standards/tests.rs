use super::*;
use serde_json::{json, Value};

/// The key of the test item of `kind`.
fn key_of(kind: &str) -> &'static str {
    match kind {
        "plot_style_table" => ONE,
        "report_form" => "device_list",
        "report_scheme" => "device_list/user:k",
        _ => "user:k",
    }
}

/// An element of a title block that shows `text`.
fn block_text(text: &str) -> Value {
    json!({ "type": "Text", "pos": { "x": 1.0, "y": 2.0 }, "text": text, "size": 2.0, "anchor": "Left" })
}

/// A library with one item of every kind a standard holds, `text` telling them apart.
fn library(text: &str) -> Library {
    let value = json!({
        "plot_frame": [{ "name": "user:k", "title_block": text }],
        "macro": [{ "name": "user:k", "description": text }],
        "page_template": [{ "name": "user:k", "description": text }],
        "plot_style_table": { "color_dependent": true, "styles": [] },
        "title_block": [{ "name": "user:k", "items": [block_text(text)] }],
        "report_form": { "device_list": { "title": text } },
        "report_scheme": [{ "name": "user:k", "kind": "device_list", "form": { "title": text } }],
        "report_definition": [{ "name": "user:k", "title": text }],
        "table": [{ "name": "user:k", "entries": [{ "value": "PE", "text": text }] }],
        "labeling_scheme": [{ "name": "user:k", "separator": text }],
        "import_scheme": [{ "name": "user:k", "system": text }],
        "export_profile": [{ "name": "user:k", "exporter": text }],
        "numbering_scheme": [{ "kind": "user:k", "segments": [{ "key": "a", "name": text }] }],
        "comparison_scheme": [{ "name": "user:k", "kinds": [{ "kind": "cable", "keys": [{ "format": text }] }] }],
        "member_numbering": [{ "name": "user:k", "rule": { "prefix": text } }],
        "designation_scheme": [{ "name": "user:k", "description": text }],
        "parts_import_scheme": [{ "name": "user:k", "prefix": text }],
        "property_scheme": [{ "name": "user:k", "description": text }],
        "check_scheme": [{ "name": "user:k", "description": text }],
        "revision_style": [{ "name": "user:k" }],
        "revision_index_scheme": [{ "name": "user:k" }],
        "symbol": [{ "key": "user:k", "name": text }],
        "component_class": [{ "name": "user:k", "description": text }],
        "workflow_bundle": [{ "name": "user:k", "description": text }],
        "macro_update_scheme": [{ "name": "user:k", "macros": [text] }],
    });
    serde_json::from_value(value).unwrap()
}

/// A project whose General has the items of `lib`.
fn with_general(lib: Library) -> Project {
    let mut prj = Project { page_templates: lib.page_template, plot_table: lib.plot_style_table, ..Default::default() };
    prj.forms.frames = lib.plot_frame;
    prj.forms.title_blocks = lib.title_block;
    prj.forms.reports = lib.report_form;
    prj.forms.schemes = lib.report_scheme;
    prj.forms.report_defs = lib.report_definition;
    prj.property_db.replacements = lib.table;
    prj.marking.schemes = lib.labeling_scheme;
    prj.integration.import_schemes = lib.import_scheme;
    prj.integration.export_profiles = lib.export_profile;
    prj.numbering_schemes = lib.numbering_scheme;
    prj.comparison_schemes = lib.comparison_scheme;
    prj.member_numberings = lib.member_numbering;
    prj.designation_schemes = lib.designation_scheme;
    prj.parts_import_schemes = lib.parts_import_scheme;
    prj.layout.macros = lib.macros;
    prj.property_db.schemes = lib.property_scheme;
    prj.check_settings.schemes = lib.check_scheme;
    prj.revision_marking.styles = lib.revision_style;
    prj.revision_marking.index_schemes = lib.revision_index_scheme;
    prj.symbols = lib.symbol;
    prj.component_classes = lib.component_class;
    prj.scheme_bundles.bundles = lib.workflow_bundle;
    prj.macro_update_schemes = lib.macro_update_scheme;
    prj
}

/// Every lookup gives the item of `standard`.
fn lookups_from(prj: &Project, standard: &str) {
    let s = prj.shelf(standard).unwrap();
    assert!(std::ptr::eq(prj.library_plot_frame("user:k").unwrap(), &s.plot_frame[0]));
    assert!(std::ptr::eq(prj.library_plot_table().unwrap(), s.plot_style_table.as_ref().unwrap()));
    assert!(std::ptr::eq(prj.library_title_block("user:k").unwrap(), &s.title_block[0]));
    let report = ReportId::new("device_list");
    assert!(std::ptr::eq(prj.library_report_form(report).unwrap(), &s.report_form[&report]));
    assert!(std::ptr::eq(prj.library_report_scheme(report, "user:k").unwrap(), &s.report_scheme[0]));
    assert!(std::ptr::eq(prj.library_report_definition("user:k").unwrap(), &s.report_definition[0]));
    assert!(std::ptr::eq(prj.library_table("user:k").unwrap(), &s.table[0]));
    assert!(std::ptr::eq(prj.library_import_scheme("user:k").unwrap(), &s.import_scheme[0]));
    assert!(std::ptr::eq(prj.library_export_profile("user:k").unwrap(), &s.export_profile[0]));
    assert!(std::ptr::eq(prj.library_numbering_scheme("user:k").unwrap(), &s.numbering_scheme[0]));
    assert!(std::ptr::eq(prj.library_comparison_scheme("user:k").unwrap(), &s.comparison_scheme[0]));
    assert!(std::ptr::eq(prj.library_member_numbering("user:k").unwrap(), &s.member_numbering[0]));
    assert!(std::ptr::eq(prj.library_designation_scheme("user:k").unwrap(), &s.designation_scheme[0]));
    assert!(std::ptr::eq(prj.library_parts_import_scheme("user:k").unwrap(), &s.parts_import_scheme[0]));
    assert!(std::ptr::eq(prj.library_component_class("user:k").unwrap(), &*s.component_class[0]));
    assert!(std::ptr::eq(prj.library_workflow_bundle("user:k").unwrap(), &s.workflow_bundle[0]));
    assert!(std::ptr::eq(prj.library_macro_update_scheme("user:k").unwrap(), &s.macro_update_scheme[0]));
    assert!(std::ptr::eq(prj.resolved_items("labeling_scheme", |s| s.labeling_scheme)[0], &s.labeling_scheme[0]));
    assert!(std::ptr::eq(prj.resolved_items("macro", |s| s.macros)[0], &s.macros[0]));
    assert!(std::ptr::eq(prj.resolved_items("page_template", |s| s.page_template)[0], &s.page_template[0]));
    assert!(std::ptr::eq(prj.own_symbols()[0], &s.symbol[0]));
    assert!(std::ptr::eq(crate::symlib::library_symbol(prj, "user:k").unwrap(), &s.symbol[0]));
    assert_eq!(prj.symbol("user:k").unwrap().name, s.symbol[0].name);
}

#[test]
fn lookups_follow_the_list_for_every_kind() {
    let mut prj = with_general(library("general"));
    prj.standards.libraries.insert("iec".into(), library("iec"));
    // IEC holds the items but is not in the list: General answers.
    for kind in HELD {
        assert_eq!(prj.resolve(kind, key_of(kind)).unwrap().standard, GENERAL, "{kind}");
    }
    lookups_from(&prj, GENERAL);

    prj.standards.order = vec!["iec".into()];
    for kind in HELD {
        assert_eq!(prj.resolve(kind, key_of(kind)), Some(Resolved { standard: "iec", pinned: false }), "{kind}");
        assert_eq!(prj.shadowed(kind, key_of(kind)), Some("iec"));
        assert!(prj.refuse_shadowed(kind, key_of(kind)).unwrap_err().contains("iec"));
    }
    lookups_from(&prj, "iec");
    assert_eq!(prj.resolved_items("plot_frame", |s| s.plot_frame).len(), 1);

    // A key only General has still resolves, and can be edited; one no standard has does not resolve.
    prj.forms.frames.push(serde_json::from_value(json!({ "name": "only-general" })).unwrap());
    assert_eq!(prj.resolve("plot_frame", "only-general").unwrap().standard, GENERAL);
    assert!(prj.refuse_shadowed("plot_frame", "only-general").is_ok());
    assert!(prj.resolve("plot_frame", "nowhere").is_none());
    assert!(prj.library_plot_frame("nowhere").is_none());

    // A kind with a list of its own: the frames come from General, the rest from IEC.
    prj.standards.kinds.insert("plot_frame".into(), vec![]);
    assert_eq!(prj.resolve("plot_frame", "user:k").unwrap().standard, GENERAL);
    assert_eq!(prj.resolve("macro", "user:k").unwrap().standard, "iec");
}

#[test]
fn kinds_a_standard_cannot_hold_are_kept_unused_and_written_back() {
    // A library of a newer version naming parts or layers: this version uses none of them,
    // nor finds a key of those kinds in a standard, but writes them back as they were.
    let value = json!({ "part": [{ "number": "K1" }], "layer": [{ "name": "user:k" }], "plot_frame": [{ "name": "F" }] });
    let lib: Library = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(lib.plot_frame.len(), 1);
    assert!(!Library { plot_frame: Vec::new(), ..lib.clone() }.is_empty(), "a library holding only unknown kinds is not dropped");
    let back = serde_json::to_value(&lib).unwrap();
    assert_eq!((&back["part"], &back["layer"]), (&value["part"], &value["layer"]));
    let mut prj = Project::default();
    prj.standards.libraries.insert("iec".into(), lib);
    prj.standards.order = vec!["iec".into()];
    for kind in KINDS.iter().filter(|k| !HELD.contains(k)) {
        assert!(prj.resolve(kind, "K1").is_none(), "{kind}");
        assert!(prj.resolve(kind, "user:k").is_none(), "{kind}");
        assert!(prj.shadowed(kind, "user:k").is_none(), "{kind}");
        assert!(prj.refuse_shadowed(kind, "user:k").is_ok(), "{kind}");
    }
    assert_eq!(prj.resolve("plot_frame", "F").unwrap().standard, "iec");
    assert!(HELD.iter().all(|k| KINDS.contains(k)));
}

#[test]
fn fields_and_kinds_of_a_newer_version_are_kept() {
    let value = json!({
        "order": ["iec"],
        "kinds": { "part": ["iec"] },
        "colours": { "iec": "blue" },
        "libraries": { "iec": { "plot_frame": [{ "name": "F" }], "layer": [{ "name": "user:k" }] } },
    });
    let standards: Standards = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(standards.libraries["iec"].plot_frame.len(), 1);
    let back = serde_json::to_value(&standards).unwrap();
    assert_eq!(back["colours"], value["colours"]);
    assert_eq!(back["kinds"], value["kinds"]);
    assert_eq!(back["libraries"]["iec"]["layer"], value["libraries"]["iec"]["layer"]);
    assert_eq!(serde_json::from_value::<Standards>(back).unwrap(), standards);
}

#[test]
fn the_first_standard_of_the_list_that_has_the_key_wins() {
    let mut prj = with_general(library("general"));
    prj.standards.libraries.insert("nfpa".into(), library("nfpa"));
    prj.standards.libraries.insert("acme".into(), Library { plot_frame: library("acme").plot_frame, ..Default::default() });
    prj.standards.order = vec!["acme".into(), "nfpa".into()];
    assert_eq!(prj.resolve("plot_frame", "user:k").unwrap().standard, "acme");
    assert_eq!(prj.resolve("macro", "user:k").unwrap().standard, "nfpa");
    assert_eq!(prj.library_plot_frame("user:k").unwrap().title_block, "acme");
    // The list of a kind: each key once, as it resolves.
    let macros = prj.resolved_items("macro", |s| s.macros);
    assert_eq!(macros.len(), 1);
    assert_eq!(macros[0].description, "nfpa");
    // Switching standards is editing the list: the frames resolve again at once.
    prj.standards.order = vec!["nfpa".into(), "acme".into()];
    assert_eq!(prj.library_plot_frame("user:k").unwrap().title_block, "nfpa");
    prj.standards.order.clear();
    assert_eq!(prj.library_plot_frame("user:k").unwrap().title_block, "general");
}

#[test]
fn generals_items_stay_as_they_are_while_no_standard_has_their_key() {
    let mut prj = with_general(library("general"));
    let twice: PanelMacro = serde_json::from_value(json!({ "name": "twice", "description": "first" })).unwrap();
    prj.layout.macros.push(twice.clone());
    prj.layout.macros.push(PanelMacro { description: "second".into(), ..twice });
    let iec_only: PanelMacro = serde_json::from_value(json!({ "name": "iec-only" })).unwrap();
    let mut iec = library("iec");
    iec.macros.push(iec_only);
    prj.standards.libraries.insert("iec".into(), iec);
    prj.standards.order = vec!["iec".into()];
    let names: Vec<(&str, &str)> = prj.resolved_items("macro", |s| s.macros).into_iter().map(|m| (m.name.as_str(), m.description.as_str())).collect();
    // user:k of IEC in General's place, both of General's "twice", then what IEC alone has.
    assert_eq!(names, [("user:k", "iec"), ("twice", "first"), ("twice", "second"), ("iec-only", "")]);
}

#[test]
fn a_pinned_item_stays_when_a_standard_in_front_gains_its_key() {
    let mut prj = with_general(library("general"));
    prj.standards.libraries.insert("nfpa".into(), library("nfpa"));
    prj.standards.order = vec!["acme".into(), "nfpa".into()];
    prj.standards.pins.entry("plot_frame".into()).or_default().insert("user:k".into(), "nfpa".into());
    prj.standards.pins.entry("macro".into()).or_default().insert("user:k".into(), GENERAL.into());
    assert_eq!(prj.resolve("plot_frame", "user:k"), Some(Resolved { standard: "nfpa", pinned: true }));
    // ACME, in front of NFPA, gains the same frame and macro: the pinned ones stay.
    prj.standards.libraries.insert("acme".into(), library("acme"));
    assert_eq!(prj.resolve("plot_frame", "user:k"), Some(Resolved { standard: "nfpa", pinned: true }));
    assert_eq!(prj.library_plot_frame("user:k").unwrap().title_block, "nfpa");
    assert_eq!(prj.resolved_items("macro", |s| s.macros)[0].description, "general");
    assert!(prj.refuse_shadowed("macro", "user:k").is_ok());
    // What is not pinned follows the list.
    assert_eq!(prj.resolved_items("page_template", |s| s.page_template)[0].description, "acme");
    // A pin to a standard that lost the item falls back to the list.
    prj.standards.libraries.get_mut("nfpa").unwrap().plot_frame.clear();
    assert_eq!(prj.resolve("plot_frame", "user:k"), Some(Resolved { standard: "acme", pinned: false }));
    assert_eq!(prj.library_plot_frame("user:k").unwrap().title_block, "acme");
}

#[test]
fn a_pin_to_a_standard_outside_the_list_counts_for_nothing() {
    let mut prj = with_general(library("general"));
    prj.standards.libraries.insert("nfpa".into(), library("nfpa"));
    prj.standards.libraries.insert("iec".into(), library("iec"));
    prj.standards.order = vec!["iec".into()];
    prj.standards.pins.entry("plot_frame".into()).or_default().insert("user:k".into(), "nfpa".into());
    // Every path gives the frame of IEC: the lookup and the list of frames.
    assert_eq!(prj.resolve("plot_frame", "user:k"), Some(Resolved { standard: "iec", pinned: false }));
    assert_eq!(prj.library_plot_frame("user:k").unwrap().title_block, "iec");
    assert_eq!(prj.resolved_items("plot_frame", |s| s.plot_frame)[0].title_block, "iec");
    assert_eq!(prj.standards.pin("plot_frame", "user:k"), None);
    // With NFPA in the list the pin counts again.
    prj.standards.order.push("nfpa".into());
    assert_eq!(prj.resolve("plot_frame", "user:k"), Some(Resolved { standard: "nfpa", pinned: true }));
    assert_eq!(prj.resolved_items("plot_frame", |s| s.plot_frame)[0].title_block, "nfpa");
}

#[test]
fn used_items_of_standards_further_down_are_listed() {
    let mut prj = with_general(library("general"));
    let frames = |names: &[&str]| -> Library { serde_json::from_value(json!({ "plot_frame": names.iter().map(|n| json!({ "name": n })).collect::<Vec<Value>>() })).unwrap() };
    prj.standards.libraries.insert("nfpa".into(), frames(&["A3"]));
    prj.standards.libraries.insert("iec".into(), frames(&["A3", "A4", "A5"]));
    prj.standards.order = vec!["nfpa".into(), "iec".into()];
    // Nothing used: nothing listed, though IEC's A4 and A5 come from further down.
    assert!(prj.lower_standard_items(&BTreeSet::new()).is_empty());
    let used: BTreeSet<(&str, String)> = [("plot_frame", "A4".to_string()), ("plot_frame", "A3".to_string()), ("plot_style_table", ONE.to_string())].into();
    // NFPA is the first with plot frames: the A4 of IEC is listed; the A3 of NFPA and the unused A5 not.
    assert_eq!(prj.lower_standard_items(&used), vec![Lower { kind: "plot_frame", key: "A4".into(), standard: "iec", first: "nfpa" }]);
    // Pinned on purpose: not listed.
    prj.standards.pins.entry("plot_frame".into()).or_default().insert("A4".into(), "iec".into());
    assert!(prj.lower_standard_items(&used).is_empty());
    // Pinned to General, which has no A4: the frame comes from IEC as the user chose, not listed either.
    prj.standards.pins.entry("plot_frame".into()).or_default().insert("A4".into(), GENERAL.into());
    assert_eq!(prj.resolve("plot_frame", "A4").unwrap().standard, "iec");
    assert!(prj.lower_standard_items(&used).is_empty());
    // A list without IEC: nothing comes from further down.
    prj.standards.pins.clear();
    prj.standards.order = vec!["nfpa".into()];
    assert!(prj.lower_standard_items(&used).is_empty());
}

#[test]
fn a_project_without_standards_loads_resolves_and_writes_as_before() {
    let mut prj = with_general(library("general"));
    let json = serde_json::to_value(&prj).unwrap();
    assert!(json.get("standards").is_none(), "General alone writes nothing");
    let back: Project = serde_json::from_value(json).unwrap();
    assert!(back.standards.is_default());
    assert_eq!(back.standards.list("plot_frame"), [GENERAL]);
    lookups_from(&back, GENERAL);
    // A list naming standards that hold nothing changes no lookup.
    prj.standards.order = vec!["iec".into()];
    lookups_from(&prj, GENERAL);
    // With items in a standard, they round-trip.
    prj.standards.libraries.insert("iec".into(), library("iec"));
    prj.standards.pins.entry("macro".into()).or_default().insert("user:k".into(), GENERAL.into());
    let back: Project = serde_json::from_value(serde_json::to_value(&prj).unwrap()).unwrap();
    assert_eq!(back.standards, prj.standards);
}

#[test]
fn names_of_standards_are_folder_names() {
    assert_eq!(Standards::name(" NFPA ").as_deref(), Some("nfpa"));
    assert_eq!(Standards::name("acme-2").as_deref(), Some("acme-2"));
    assert_eq!(Standards::name("iec.61346").as_deref(), Some("iec.61346"));
    assert_eq!(Standards::name("console").as_deref(), Some("console"));
    for bad in ["", " ", "a/b", "..", "a b", "iec.", ".iec", "con", "NUL", "aux.json", "com1", "lpt9.txt", "com\u{b9}", "lpt\u{b3}.txt", "\u{e9}t\u{e9}", "\u{212a}elvin"] {
        assert!(Standards::name(bad).is_none(), "{bad}");
    }
    let s = Standards { order: vec!["acme".into(), GENERAL.into(), "acme".into(), "iec".into()], ..Default::default() };
    assert_eq!(s.list("plot_frame"), ["acme", "iec", GENERAL]);
}

#[test]
fn the_kinds_are_those_of_the_library_files() {
    let kinds: Vec<&str> = Project::default().library_keys().iter().map(|(kind, _)| *kind).collect();
    assert_eq!(KINDS.to_vec(), kinds);
}

/// A project with one page placing the symbols `keys`, tagged `-1`, `-2` … in their order.
fn placing(keys: &[&str]) -> Project {
    let symbols = keys.iter().enumerate().map(|(i, k)| SymbolInst { id: i as u64 + 1, sym: k.to_string(), tag: format!("-{}", i + 1), ..Default::default() }).collect();
    Project { pages: vec![Page { id: 1, name: "1".into(), symbols, ..Default::default() }].into(), ..Default::default() }
}

fn has_circle(def: &crate::symbols::SymbolDef) -> bool {
    def.prims.iter().any(|q| matches!(q, crate::symbols::Prim::Circle { fill: false, color: None, .. }))
}

fn pins(def: &crate::symbols::SymbolDef) -> Vec<(crate::geom::P, &str)> {
    def.pins.iter().map(|p| (p.pos, p.label)).collect()
}

#[test]
fn switching_from_iec_to_ch_turns_every_terminal_square_and_keeps_its_connection_points() {
    let terminals = ["term", "term_pe", "term_n", "term_4"];
    let mut prj = placing(&[&terminals[..], &["coil", "no"]].concat());
    let before: Vec<_> = prj.pages[0].symbols.iter().map(|s| prj.symbol(&s.sym).unwrap()).collect();
    assert!(terminals.iter().all(|k| has_circle(&prj.symbol(k).unwrap())));
    prj.standards.kinds.insert("symbol".into(), vec!["ch".into()]);
    for (s, was) in prj.pages[0].symbols.iter().zip(&before) {
        let now = prj.symbol(&s.sym).unwrap();
        assert_eq!(pins(&now), pins(was), "{} keeps its connection points, so every wire stays connected", s.sym);
        if terminals.contains(&s.sym.as_str()) {
            assert!(!has_circle(&now), "{} is square", s.sym);
            assert_eq!(now.prims, crate::symbols::builtin(&format!("ch_{}", s.sym)).unwrap().prims, "drawn as the Swiss set drew it");
            assert_eq!(prj.symbol_standard(&s.sym), Some(Resolved { standard: "ch", pinned: false }));
        } else {
            assert_eq!(now.prims, was.prims, "{} has no Swiss drawing", s.sym);
            assert_eq!(prj.symbol_standard(&s.sym).unwrap().standard, "iec");
        }
    }
    assert!(prj.pages[0].symbols.iter().zip(&placing(&[&terminals[..], &["coil", "no"]].concat()).pages[0].symbols).all(|(a, b)| a == b), "no placed symbol changes");
    // The snapshot of the table sees the change, so views draw again.
    let table = prj.symbol_table();
    prj.standards.kinds.clear();
    assert!(!table.same_snapshot(&prj.symbol_table()));
    assert!(has_circle(&prj.symbol("term").unwrap()));
}

#[test]
fn nfpa_draws_the_iec_keys_of_its_twins_and_a_pin_takes_one_back() {
    let mut prj = placing(&["coil", "term"]);
    prj.standards.order = vec!["nfpa".into(), "iec".into()];
    assert_eq!(prj.symbol("coil").unwrap().prims, crate::symbols::builtin("nfpa_coil").unwrap().prims);
    assert_eq!(prj.symbol("term").unwrap().prims, crate::symbols::builtin("term").unwrap().prims, "IEC fills what NFPA lacks");
    prj.standards.pins.entry("symbol".into()).or_default().insert("coil".into(), "iec".into());
    assert_eq!(prj.symbol("coil").unwrap().prims, crate::symbols::builtin("coil").unwrap().prims);
    assert_eq!(prj.symbol_standard("coil"), Some(Resolved { standard: "iec", pinned: true }));
    // A pin to a standard outside the list counts for nothing.
    prj.standards.order = vec!["nfpa".into()];
    assert_eq!(prj.symbol("coil").unwrap().prims, crate::symbols::builtin("nfpa_coil").unwrap().prims);
}

/// Another standard's drawing of a key keeps the category of the key: the checks go by it (the
/// electro-fluid links count the solenoid coils of `Category::Coils`).
#[test]
fn a_drawing_of_another_standard_keeps_the_category_of_its_key() {
    let mut prj = Project::default();
    prj.standards.order = vec!["nfpa".into(), "ch".into()];
    let twins = crate::symbols::aliases().iter().filter(|a| a.standard == "nfpa").map(|a| (a.key, "nfpa"));
    for (key, standard) in twins.chain(["term", "term_pe", "term_n", "term_4"].map(|k| (k, "ch"))) {
        assert_eq!(prj.symbol_standard(key).unwrap().standard, standard, "{key}");
        assert_eq!(prj.symbol(key).unwrap().category, crate::symbols::builtin(key).unwrap().category, "{key}");
    }
    assert_eq!(prj.symbol("valve").unwrap().category, crate::symbols::Category::Coils);
    assert_eq!(prj.symbol("coil").unwrap().category, crate::symbols::Category::Coils);
    assert_eq!(crate::symbols::builtin("nfpa_coil").unwrap().category, crate::symbols::Category::Nfpa, "an alias keeps its own");
    assert_eq!(crate::symbols::builtin("ch_term").unwrap().category, crate::symbols::Category::Ch);
}

#[test]
fn a_project_saved_before_with_old_keys_draws_as_before() {
    for list in [vec![], vec!["nfpa".to_string()], vec!["ch".to_string(), "nfpa".to_string()]] {
        let mut prj = placing(&["gb_coil_km", "ch_term", "nfpa_no", "jis_lamp"]);
        prj.standards.order = list.clone();
        for s in &prj.pages[0].symbols {
            let old = crate::symbols::builtin(&s.sym).unwrap();
            let now = prj.symbol(&s.sym).unwrap();
            assert_eq!((now.key, &now.prims, now.letter, now.name), (old.key, &old.prims, old.letter, old.name), "{} with {list:?}", s.sym);
            assert!(prj.symbol_standard(&s.sym).unwrap().pinned, "an alias draws as if pinned");
        }
    }
    assert!(!has_circle(crate::symbols::builtin("ch_term").unwrap()));
    assert_eq!(crate::symbols::builtin("gb_coil_km").unwrap().prims, crate::symbols::builtin("coil").unwrap().prims);
}

#[test]
fn adopting_the_keys_of_a_standard_rewrites_a_project_of_one_set() {
    let mut prj = placing(&["ch_term", "ch_term_pe", "coil"]);
    let before: Vec<_> = prj.pages[0].symbols.iter().map(|s| prj.symbol(&s.sym).unwrap().prims.clone()).collect();
    let done = prj.adopt_standard_keys().unwrap();
    assert_eq!(done, BTreeMap::from([("ch_term".to_string(), 1), ("ch_term_pe".to_string(), 1)]));
    assert_eq!(prj.pages[0].symbols.iter().map(|s| s.sym.as_str()).collect::<Vec<_>>(), ["term", "term_pe", "coil"]);
    assert_eq!(prj.standards.list("symbol"), ["ch", GENERAL]);
    let after: Vec<_> = prj.pages[0].symbols.iter().map(|s| prj.symbol(&s.sym).unwrap().prims.clone()).collect();
    assert_eq!(after, before, "what the project shows stays");
    assert!(prj.adopt_standard_keys().unwrap().is_empty(), "nothing left to adopt");

    // GB draws as IEC: its keys are rewritten without a list.
    let mut gb = placing(&["gb_coil_km", "term"]);
    assert_eq!(gb.adopt_standard_keys().unwrap().len(), 1);
    assert!(gb.standards.is_default());
    assert_eq!(gb.pages[0].symbols[0].sym, "coil");
}

#[test]
fn adopting_the_keys_is_refused_for_a_mixed_project() {
    // A plain terminal beside a Swiss one would turn square.
    let mut prj = placing(&["ch_term", "term"]);
    let err = prj.adopt_standard_keys().unwrap_err();
    assert!(err.contains("1 -2") && !err.contains("1 -1"), "{err}");
    assert_eq!(prj.pages[0].symbols[0].sym, "ch_term", "nothing changed");
    assert!(prj.standards.is_default());
    // Keys of two standards.
    let mut prj = placing(&["ch_term", "nfpa_no"]);
    let err = prj.adopt_standard_keys().unwrap_err();
    assert!(err.contains("ch (1 -1)") && err.contains("nfpa (1 -2)"), "{err}");
}

#[test]
fn the_check_lists_an_iec_symbol_in_a_project_of_nfpa() {
    let mut prj = Project::default();
    let used: BTreeSet<(&'static str, String)> = ["coil", "term", "ch_term", "pid_pump"].iter().map(|k| ("symbol", k.to_string())).collect();
    assert!(prj.lower_standard_items(&used).is_empty(), "without a list");
    prj.standards.order = vec!["nfpa".into(), "iec".into()];
    let lower = prj.lower_standard_items(&used);
    assert_eq!(lower, [Lower { kind: "symbol", key: "term".into(), standard: "iec", first: "nfpa" }]);
    prj.standards.order = vec!["nfpa".into()];
    assert_eq!(prj.lower_standard_items(&used).len(), 1, "from a standard not in the list");
    prj.standards.pins.entry("symbol".into()).or_default().insert("term".into(), "iec".into());
    prj.standards.order = vec!["nfpa".into(), "iec".into()];
    assert!(prj.lower_standard_items(&used).is_empty(), "a pinned symbol is where it was put");
}

/// Checks that a project whose standard `acme` has the items of `library` keeps them on a save.
fn kept(what: &str, library: Value) {
    let mut acme = Project::default();
    acme.standards.libraries.insert("acme".into(), serde_json::from_value(library).unwrap());
    assert_eq!(Project::from_json(&acme.to_json()).unwrap().standards.libraries, acme.standards.libraries, "{what}");
}

/// A library with one page template of this content.
fn template(content: Value) -> Value {
    json!({ "page_template": [{ "name": "T", "content": content }] })
}

#[test]
fn the_items_of_a_standard_are_kept_on_a_save() {
    let when = json!({ "When": { "when": "usb", "draw": { "Circle": { "c": { "x": 0.0, "y": 0.0 }, "r": 1.0, "fill": false } } } });
    let held = [
        ("symbol with inputs", template(json!({ "symbol_defs": [{ "key": "user:s", "inputs": [{ "name": "usb" }] }] }))),
        ("symbol with a condition", template(json!({ "symbol_defs": [{ "key": "user:s", "prims": [when] }] }))),
        ("symbol with an item number", template(json!({ "symbol_defs": [{ "key": "user:s", "number": "1.10" }] }))),
        ("symbol placed with values", template(json!({ "symbols": [{ "id": 1, "sym": "inst_socket_outlet?outlets=3" }] }))),
        ("text changed at its symbol", template(json!({ "symbols": [{ "id": 1, "sym": "coil", "props": [{ "key": "device.description", "local": true }] }] }))),
        ("part variant", template(json!({ "parts": [{ "number": "B", "variant_of": "A" }] }))),
        ("address areas", template(json!({ "plc_cards": { "-K1": { "areas": [{ "start": 4, "size": 2 }] } } }))),
        ("racks", template(json!({ "plc_stations": [{ "name": "S", "racks": [{ "number": "0" }] }] }))),
        ("mounting pair", json!({ "macro": [{ "name": "M", "items": [{ "id": 1, "pair": { "handle": "start", "receiver": "start" } }] }] })),
        ("number point", template(json!({ "conn_defs": [{ "id": 1, "hidden": true, "number": "5" }] }))),
        ("further placement", template(json!({ "symbols": [{ "id": 2, "sym": "coil", "function": 1 }] }))),
        ("jumper link", template(json!({ "strips": { "-X1": { "links": [{ "a": { "symbol": 1 }, "b": { "symbol": 2 } }] } } }))),
        ("coupled plug", template(json!({ "plugs": { "-X1": { "mate": 7 } } }))),
        ("part reference", template(json!({ "devices": { "-K1": { "parts": [{ "number": "A" }] } } }))),
        ("region", template(json!({ "regions": [{ "id": 1 }] }))),
        ("condition in a frame", json!({ "plot_frame": [{ "name": "F", "artwork": [when] }] })),
    ];
    for (what, library) in held {
        kept(what, library);
    }
}

#[test]
fn every_held_kind_goes_through_the_one_table() {
    let mut sentences = BTreeSet::new();
    for kind in HELD {
        let key = key_of(kind);
        let lib = library("acme");
        let keys = lib.shelf().keys();
        assert_eq!(keys.iter().find(|(k, _)| *k == kind).map(|(_, keys)| keys.iter().map(|k| k.to_string()).collect::<Vec<_>>()), Some(vec![key.to_string()]), "{kind}: keys");
        assert!(lib.shelf().has(kind, key) && !lib.shelf().has(kind, "") && lib.shelf().holds(kind), "{kind}: has and holds");
        let item = lib.shelf().item(kind, key).unwrap().unwrap_or_else(|| panic!("{kind}: item"));
        assert_eq!(lib.shelf().item(kind, "nowhere").unwrap(), None, "{kind}");

        // The item alone in another standard, replaced, merged with one of the same key, taken out.
        let mut other = Library::default();
        other.put(kind, key, Some(item.clone())).unwrap();
        other.put(kind, key, Some(item.clone())).unwrap();
        assert_eq!(other.shelf().keys().iter().map(|(_, keys)| keys.len()).sum::<usize>(), 1, "{kind}: put replaces");
        assert_eq!(other.shelf().item(kind, key).unwrap(), Some(item), "{kind}: put and item");
        assert!(!other.is_empty(), "{kind}: is_empty");
        let (alone, mut merged) = (other.clone(), other.clone());
        merged.absorb(library("later"));
        assert_eq!(merged.shelf().item(kind, key).unwrap(), alone.shelf().item(kind, key).unwrap(), "{kind}: the first library wins");
        assert!(HELD.iter().all(|k| merged.shelf().holds(k)), "{kind}: the other kinds are taken");
        assert!(serde_json::to_value(&other).unwrap().get(kind).is_some(), "{kind}: the file names the field as the kind");
        other.put(kind, key, None).unwrap();
        assert!(other.is_empty(), "{kind}: taken out");

        let mut prj = Project::default();
        prj.standards.order = vec!["acme".into()];
        prj.standards.libraries.insert("acme".into(), alone);
        prj.standards.pins.entry(kind.into()).or_default().insert(key.into(), "acme".into());
        // Each kind has a sentence of its own.
        let refused = prj.refuse_shadowed(kind, key).unwrap_err();
        assert!(sentences.insert(refused.replace(key, "")), "{kind}: {refused}");
        prj.standards.kinds.insert(kind.into(), vec!["acme".into()]);
        prj.standards.forget(&[kind]);
        assert_eq!(prj.standards, Standards { order: vec!["acme".into()], ..Default::default() }, "{kind}: forget");
    }
    assert!(Library::default().put("part", "x", None).is_err());
    assert!(GENERAL_ONLY.iter().all(|k| KINDS.contains(k) && !Standards::holds_kind(k)));
}

#[test]
fn the_items_of_a_standard_keep_their_ids_through_a_rename() {
    let mut prj = Project::default();
    prj.standards.libraries.insert("acme".into(), library("a"));
    // A project read without IDs: the derived ones, which are not stored.
    let read = prj.clone();
    let derived = prj.standard_library_id("acme", "title_block", "user:k");
    assert_eq!(derived, Project::derived_standard_library_id("acme", "title_block", "user:k"));
    prj.follow_library_ids(&read);
    assert!(prj.standards.ids.is_empty());
    // Renamed, the item keeps it.
    let before = prj.clone();
    prj.standards.libraries.get_mut("acme").unwrap().title_block[0].name = "Client".into();
    prj.follow_library_ids(&before);
    assert_eq!(prj.standard_library_id("acme", "title_block", "Client"), derived);
    // The same items in another standard are other items, each with an ID of its own.
    let before = prj.clone();
    prj.standards.libraries.insert("iec".into(), library("i"));
    prj.follow_library_ids(&before);
    let new = prj.standard_library_id("iec", "title_block", "user:k");
    assert!(new != derived && new != Project::derived_standard_library_id("iec", "title_block", "user:k"));
    // The one item of a kind has the derived ID always.
    assert_eq!(prj.standard_library_id("iec", "plot_style_table", ONE), Project::derived_standard_library_id("iec", "plot_style_table", ONE));
    // Gone with the standard.
    let before = prj.clone();
    prj.standards.libraries.remove("iec");
    prj.follow_library_ids(&before);
    assert_eq!(prj.standards.ids.keys().collect::<Vec<_>>(), ["acme"]);
}

#[test]
fn the_ids_go_with_the_names_and_the_kinds_of_the_standards() {
    let mut prj = Project::default();
    prj.standards.libraries.insert("ACME".into(), library("a"));
    prj.standards.ids.insert("ACME".into(), BTreeMap::from([("title_block".to_string(), BTreeMap::from([("user:k".to_string(), "id-1".to_string())]))]));
    prj.standards.normalize_names();
    assert_eq!(prj.standard_library_id("acme", "title_block", "user:k"), "id-1");
    let mut other = Standards::default();
    other.take("acme", "title_block", &prj.standards);
    assert_eq!((other.libraries["acme"].title_block.len(), other.libraries["acme"].plot_frame.len(), &other.ids), (1, 0, &prj.standards.ids));
    prj.standards.forget(&["title_block"]);
    assert!(prj.standards.ids.is_empty());
    assert_eq!(Standards { order: vec!["b".into(), GENERAL.into()], kinds: BTreeMap::from([("macro".into(), vec!["c".into(), "b".into()])]), libraries: other.libraries, ..Default::default() }.named(), ["b", "c", "acme"]);
}

#[test]
fn a_reference_by_id_follows_the_list_and_back() {
    let mut prj = with_general(library("general"));
    prj.check_settings.schemes[0].id = "own".into();
    prj.standards.libraries.insert("acme".into(), library("acme"));
    for kind in ["property_scheme", "check_scheme", "revision_style", "revision_index_scheme"] {
        let id = prj.id_of_key(kind, "user:k").unwrap();
        assert_eq!(prj.key_of_id(kind, &id).as_deref(), Some("user:k"), "{kind}: General's ID");
        let theirs = prj.standard_library_id("acme", kind, "user:k");
        assert!(theirs != id && prj.key_of_id(kind, &theirs).as_deref() == Some("user:k"), "{kind}: the ID of the standard's item");
        assert_eq!((prj.key_of_id(kind, ""), prj.key_of_id(kind, "gone")), (None, None), "{kind}");
    }
    assert_eq!(prj.id_of_key("check_scheme", "user:k").as_deref(), Some("own"), "a check scheme of General holds its ID");
    let (style, index) = (prj.id_of_key("revision_style", "user:k").unwrap(), prj.id_of_key("revision_index_scheme", "user:k").unwrap());
    prj.choose_revision_style(&style).unwrap();
    prj.choose_revision_index_scheme(&index).unwrap();
    let from = |prj: &Project, standard: &str| {
        let shelf = prj.shelf(standard).unwrap();
        assert!(std::ptr::eq(prj.revision_style_by_id(&style).unwrap(), &shelf.revision_style[0]), "{standard}");
        assert!(std::ptr::eq(prj.revision_index_scheme_by_id(&index).unwrap(), &shelf.revision_index_scheme[0]), "{standard}");
        let arrangement = crate::props::scheme(prj, &prj.id_of_key("property_scheme", "user:k").unwrap()).unwrap();
        assert!(std::ptr::eq(arrangement, &shelf.property_scheme[0]), "{standard}");
    };
    from(&prj, GENERAL);
    prj.standards.order = vec!["acme".into()];
    from(&prj, "acme");
    // General's copy gone: the reference by its ID finds nothing, one by the ID of the standard's item does.
    let theirs = prj.standard_library_id("acme", "revision_style", "user:k");
    prj.revision_marking.styles.clear();
    assert!(prj.revision_style_by_id(&style).is_none());
    assert!(prj.revision_style_by_id(&theirs).is_some());
    prj.standards.order.clear();
    assert!(prj.revision_style_by_id(&theirs).is_none(), "no standard of the list has it");
}

#[test]
fn the_active_check_scheme_is_changed_only_in_general() {
    let mut prj = with_general(library("general"));
    prj.check_settings.schemes[0].id = "own".into();
    prj.standards.libraries.insert("acme".into(), library("acme"));
    prj.standards.order = vec!["acme".into()];
    // Chosen by the ID of the standard's item: read there, and refused to change.
    prj.check_settings.scheme_id = prj.standard_library_id("acme", "check_scheme", "user:k");
    assert_eq!(prj.checks().scheme.unwrap().description, "acme");
    assert!(prj.check_settings_mut().unwrap_err().contains("acme"));
    prj.standards.order.clear();
    prj.check_settings_mut().unwrap().set_enabled("wires", false);
    assert_eq!(prj.check_settings.schemes.len(), 1, "General's scheme of that name is changed, none is made");
    assert!(!prj.checks().is_enabled("wires"));
}

/// The shipped symbol `key` as a symbol a project holds under that key, with a circle of its own.
fn own_drawing(key: &str) -> crate::symlib::UserSymbol {
    let def = crate::symbols::builtin(key).unwrap();
    let circle = crate::symbols::Prim::Circle { c: crate::geom::p(0.0, 0.0), r: 1.25, fill: false, color: None, width: 0.0, dashed: Default::default(), paint: Default::default() };
    crate::symlib::UserSymbol { key: key.into(), prims: vec![circle], ..crate::symlib::from_def(def, &[]) }
}

#[test]
fn a_symbol_of_the_project_is_drawn_in_place_of_the_shipped_one() {
    let mut prj = placing(&["coil", "no"]);
    let plain = prj.clone();
    prj.standards.libraries.entry("acme".into()).or_default().symbol.push(own_drawing("coil"));
    assert_eq!(prj.symbol("coil").unwrap().prims, plain.symbol("coil").unwrap().prims, "no list names acme");
    let table = prj.symbol_table();
    prj.standards.order = vec!["acme".into(), "nfpa".into()];
    assert!(!table.same_snapshot(&prj.symbol_table()), "views draw again");
    assert_eq!(prj.symbol("coil").unwrap().prims.len(), 1);
    assert_eq!(prj.symbol("coil").unwrap().key, "coil");
    assert_eq!(prj.symbol_standard("coil"), Some(Resolved { standard: "acme", pinned: false }));
    assert_eq!(prj.symbol_standard("no").unwrap().standard, "nfpa", "the shipped standards fill what acme lacks");
    // Before a shipped standard of the list wins, and a pin decides.
    prj.standards.order = vec!["nfpa".into(), "acme".into()];
    assert_eq!(prj.symbol_standard("coil").unwrap().standard, "nfpa");
    assert_ne!(prj.symbol("coil").unwrap().prims.len(), 1);
    prj.standards.pins.entry("symbol".into()).or_default().insert("coil".into(), "acme".into());
    assert_eq!(prj.symbol_standard("coil"), Some(Resolved { standard: "acme", pinned: true }));
    assert_eq!(prj.symbol("coil").unwrap().prims.len(), 1);
    // The symbols kept are made again when one changes.
    let table = prj.symbol_table();
    prj.standards.libraries.get_mut("acme").unwrap().symbol[0].prims.clear();
    assert!(!table.same_snapshot(&prj.symbol_table()) && prj.symbol("coil").unwrap().prims.is_empty());
    assert_eq!(prj.pages[0].symbols[0].sym, plain.pages[0].symbols[0].sym, "no placed symbol changes");
}

/// Roadmap 3.7: the item number is the same in every library, so a standard's symbol needs no shipped key to be drawn.
#[test]
fn a_symbol_of_a_standard_is_found_by_its_item_number() {
    let numbered = |key: &str, of: &str| crate::symlib::UserSymbol { key: key.into(), number: crate::item_schemes::symbol_number(of).unwrap().to_string(), ..own_drawing(of) };
    let mut prj = placing(&["coil", "no"]);
    let plain = prj.clone();
    prj.standards.order = vec!["acme".into()];
    prj.standards.libraries.entry("acme".into()).or_default().symbol.push(numbered("user:relay", "coil"));
    let drawn = prj.symbol("coil").unwrap();
    assert_eq!((drawn.key, drawn.prims.len()), ("coil", 1), "under the key placed");
    assert_eq!(prj.symbol("user:relay").unwrap().key, "user:relay");
    assert_eq!(prj.symbol_standard("coil"), Some(Resolved { standard: "acme", pinned: false }));
    assert_eq!(crate::symlib::project_symbol(&prj, "coil").unwrap().key, "user:relay");
    assert_eq!(prj.symbol("no").unwrap().prims, plain.symbol("no").unwrap().prims, "another number");
    // A symbol with the key itself is the closer one.
    prj.standards.libraries.get_mut("acme").unwrap().symbol.push(crate::symlib::UserSymbol { prims: Vec::new(), ..own_drawing("coil") });
    assert!(prj.symbol("coil").unwrap().prims.is_empty());
    prj.standards.libraries.get_mut("acme").unwrap().symbol.pop();
    // Other connection points are told and refused as for a symbol of that key.
    prj.standards.libraries.get_mut("acme").unwrap().symbol[0].pins[0].pos.x += 2.5;
    assert!(crate::symlib::other_than_shipped(&prj).iter().any(|d| d.key == "coil" && d.points));
    assert!(crate::symlib::refuse_other_points(&plain, &prj).is_err());
    // The single-line symbol of the number is another drawing; General's own symbols stay what they are.
    prj.standards.libraries.get_mut("acme").unwrap().symbol[0].single_line = true;
    assert_eq!(prj.symbol("coil").unwrap().prims, plain.symbol("coil").unwrap().prims);
    let mut general = plain.clone();
    general.symbols.push(numbered("user:relay", "coil"));
    assert_eq!(general.symbol("coil").unwrap().prims, plain.symbol("coil").unwrap().prims);
}

#[test]
fn the_library_of_the_project_is_asked_before_the_shipped_standard_of_its_name() {
    let mut prj = placing(&["coil", "no"]);
    prj.standards.order = vec!["nfpa".into()];
    let shipped = prj.symbol("no").unwrap().prims.clone();
    prj.standards.libraries.entry("nfpa".into()).or_default().symbol.push(own_drawing("coil"));
    assert_eq!(prj.symbol("coil").unwrap().prims.len(), 1);
    assert_eq!(prj.symbol("no").unwrap().prims, shipped, "the others stay those shipped");
}

#[test]
fn what_an_own_symbol_changes_beside_the_drawing_is_told() {
    let with = |own: crate::symlib::UserSymbol| {
        let mut prj = placing(&["coil"]);
        prj.standards.order = vec!["acme".into()];
        prj.standards.libraries.entry("acme".into()).or_default().symbol.push(own);
        crate::symlib::other_than_shipped(&prj).into_iter().map(|d| (d.key, d.standard, d.points, d.function, d.connections)).collect::<Vec<_>>()
    };
    let told = |points, function, connections| vec![("coil".to_string(), "acme".to_string(), points, function, connections)];
    assert!(crate::symlib::other_than_shipped(&placing(&["coil"])).is_empty());
    assert!(with(own_drawing("coil")).is_empty(), "another drawing alone");
    let mut own = own_drawing("coil");
    own.pins[0].pos.x += 2.5;
    assert_eq!(with(own), told(true, false, false));
    let own = crate::symlib::UserSymbol { func: crate::symbols::Func::Auxiliary, ..own_drawing("coil") };
    assert_eq!(with(own), told(false, true, false));
    let own = crate::symlib::UserSymbol { bridges: vec![(1, 0)], ..own_drawing("coil") };
    assert_eq!(with(own), told(false, false, true));
    let mut own = own_drawing("coil");
    own.pins[1].internal = true;
    assert_eq!(with(own), told(false, false, true));
    let mut own = own_drawing("coil");
    own.pin_directions.insert(0, 1);
    assert_eq!(with(own), told(false, false, true));
    // All directions are what a point without any has.
    let mut own = own_drawing("coil");
    own.pin_directions.insert(0, 15);
    assert!(with(own).is_empty());
    // Only a junction can join with directions (`to_def`): beside its function that is told too.
    let own = crate::symlib::UserSymbol { func: crate::symbols::Func::Junction, directed_junction: true, ..own_drawing("coil") };
    assert_eq!(with(own), told(false, true, true));
    // A placed symbol keeps its designations by the order of the points: another order gives them to other points.
    let mut own = own_drawing("coil");
    own.pins.reverse();
    assert_eq!(with(own), told(true, false, false));
    // A symbol of the project under a key of its own replaces none.
    assert!(with(crate::symlib::UserSymbol { key: "user:coil".into(), func: crate::symbols::Func::Auxiliary, ..own_drawing("coil") }).is_empty());
}

#[test]
fn a_symbol_with_other_connection_points_is_refused_naming_them() {
    let before = placing(&["coil"]);
    let mut after = before.clone();
    after.standards.order = vec!["acme".into()];
    let mut own = own_drawing("coil");
    let moved = own.pins[0].label.clone();
    own.pins[0].pos.x += 2.5;
    after.standards.libraries.entry("acme".into()).or_default().symbol.push(own);
    let e = crate::symlib::refuse_other_points(&before, &after).unwrap_err();
    assert!(e.contains("coil") && e.contains(&moved), "{e}");
    // The same points in another order would swap the designations of the placed symbols.
    let mut own = own_drawing("coil");
    own.pins.reverse();
    after.standards.libraries.get_mut("acme").unwrap().symbol[0] = own;
    assert!(crate::symlib::refuse_other_points(&before, &after).unwrap_err().contains("coil"));
    after.standards.libraries.get_mut("acme").unwrap().symbol[0] = own_drawing("coil");
    crate::symlib::refuse_other_points(&before, &after).unwrap();
    crate::symlib::refuse_other_points(&after, &before).unwrap();
}
