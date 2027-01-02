use super::*;
use crate::model::revision::{Revision, Snapshot};
use crate::model::{Page, PageKind, TextItem};
use std::sync::Arc;

fn all(_: &str) -> bool {
    true
}

fn symbol(key: &str) -> crate::model::symlib::UserSymbol {
    crate::model::symlib::UserSymbol { key: key.into(), name: key.into(), ..Default::default() }
}

fn property(key: &str, counter: u64) -> properties::PropDef {
    properties::PropDef { id: crate::model::properties::PropId(counter), key: key.into(), name: format!("Name of {key}"), ..Default::default() }
}

/// A project with one item of every kind judged, `<kind> own`, and one of every kind used by hand.
fn stocked() -> Project {
    let mut prj = Project::default();
    prj.symbols.push(symbol("user:own"));
    prj.forms.title_blocks.push(crate::model::forms::Form { name: "Own block".into(), items: Vec::new() });
    prj.forms.frames.push(frame::PlotFrame { name: "Own frame".into(), ..Default::default() });
    prj.forms.schemes.push(crate::model::forms::ReportScheme { name: "Own rows".into(), kind: crate::model::ReportId::new("parts_list"), form: Default::default() });
    prj.property_db.functions.push(functions::FunctionDef { key: "own_function".into(), ..Default::default() });
    prj.property_db.properties.push(property("own_property", 77_001));
    prj.property_db.replacements.push(properties::ReplacementTable { name: "Own table".into(), ..Default::default() });
    prj.layers.push(crate::model::graphics::Layer::new("Own layer"));
    prj.electrical.rule_sets.push(crate::model::rules::RuleSet { name: "Own rules".into(), ..Default::default() });
    prj.marking.schemes.push(marking::Scheme { name: "Own labels".into(), ..Default::default() });
    prj.page_types.push(page_types::PageType { key: "own_type".into(), base: "schematic".into(), ..Default::default() });
    prj.check_settings.schemes.push(crate::model::checks::CheckScheme { id: "check-id".into(), name: "Own checks".into(), ..Default::default() });
    prj.revision_marking.styles.push(crate::model::revision_style::RevisionStyle { name: "Own style".into(), ..Default::default() });
    prj.revision_marking.index_schemes.push(crate::model::revision_index::IndexScheme { name: "Own index".into(), ..Default::default() });
    prj.preplanning.definitions.push(crate::model::preplanning::SegmentDefinition { key: "own_segment".into(), ..Default::default() });
    prj.layout.macros.push(crate::model::panel::PanelMacro { name: "Own assembly".into(), ..Default::default() });
    prj.component_classes.push(crate::model::macros::Macro { name: "Own component".into(), ..Default::default() }.into());
    prj.page_templates.push(crate::model::page_templates::PageTemplate { name: "Own page".into(), ..Default::default() });
    prj.forms.reports.insert(crate::model::ReportId::new("cable_list"), Default::default());
    prj.forms.report_defs.push(crate::model::forms::ReportDef { name: "own_report".into(), ..Default::default() });
    prj.forms.view_defs.push(crate::model::forms::ViewDef { name: "own_view".into(), ..Default::default() });
    prj.integration.import_schemes.push(crate::model::integration::ImportScheme { name: "Own import".into(), ..Default::default() });
    prj.integration.export_profiles.push(crate::model::integration::ExportProfile { name: "Own export".into(), ..Default::default() });
    prj.scripts.push(crate::model::scripts::Script { name: "own_script".into(), ..Default::default() });
    prj.designation_schemes.push(crate::model::designation_schemes::DesignationScheme { name: "Own designation".into(), ..Default::default() });
    prj.member_numberings.push(crate::model::member_numbering::MemberNumbering { name: "Own numbering".into(), ..Default::default() });
    prj.parts_import_schemes.push(crate::model::parts_import_scheme::PartsImportScheme { name: "Own parts import".into(), ..Default::default() });
    prj.comparison_schemes.push(crate::model::comparison::ComparisonScheme { name: "Own comparison".into(), ..Default::default() });
    prj.scheme_bundles.bundles.push(crate::model::workflow_bundle::WorkflowBundle { name: "Own bundle".into(), ..Default::default() });
    prj.macro_update_schemes.push(crate::model::macro_box::MacroUpdateScheme { name: "Drives".into(), ..Default::default() });
    prj
}

/// A schematic page that names an item in one of its texts.
fn page_with(text: &str) -> Page {
    let mut page = Page::new(1, "1", "", PageKind::Schematic);
    page.texts.push(TextItem { text: text.into(), ..Default::default() });
    page
}

/// Every kind of library item is judged, used by hand or left to another command: a new kind fails here.
#[test]
fn every_kind_of_library_item_has_its_place() {
    let mut kinds: Vec<&str> = JUDGED.iter().chain(&BY_HAND).chain(&ELSEWHERE).copied().collect();
    let mut known = crate::model::standards::KINDS.to_vec();
    kinds.sort_unstable();
    known.sort_unstable();
    assert_eq!(kinds, known);
    let listed: HashSet<&str> = items(&stocked()).unwrap().iter().map(|i| i.kind).collect();
    assert!(JUDGED.iter().chain(&BY_HAND).all(|k| listed.contains(k)), "{listed:?}");
    assert!(JUDGED.iter().chain(&BY_HAND).all(|k| title(k) != title("")));
}

#[test]
fn unused_items_of_every_judged_kind_go_and_those_used_by_hand_are_named() {
    let mut prj = stocked();
    let before = prj.clone();
    let p = plan(&prj, &all).unwrap();
    assert_eq!(prj, before);
    assert_eq!(p.remove.keys().copied().collect::<HashSet<_>>(), JUDGED.into_iter().collect());
    assert_eq!(p.remove["report_scheme"], ["parts_list/Own rows"]);
    assert_eq!(p.unjudged.keys().copied().collect::<HashSet<_>>(), BY_HAND.into_iter().map(|k| (k, Reason::ByHand)).collect());
    assert!(p.kept.is_empty());
    assert_eq!(remove(&mut prj, &all).unwrap(), p);
    let left = items(&prj).unwrap();
    assert!(left.len() == BY_HAND.len() && left.iter().all(|i| BY_HAND.contains(&i.kind)));
    assert_eq!(remove(&mut prj, &all).unwrap().count(), 0);
}

/// Whatever names an item keeps it: here a text of a page, by the key or the ID in it.
#[test]
fn an_item_a_text_names_stays() {
    let stock = stocked();
    for item in items(&stock).unwrap().iter().filter(|i| JUDGED.contains(&i.kind)) {
        for name in &item.names {
            for text in [name.clone(), format!("see \"{}\"!", name.to_uppercase())] {
                let mut prj = stock.clone();
                prj.pages.push(page_with(&text));
                let p = plan(&prj, &all).unwrap();
                assert!(!p.remove.contains_key(item.kind), "{} by {text}", item.kind);
                assert!(p.count() >= JUDGED.len() - 2, "{text}: {:?}", p.remove);
            }
        }
    }
}

/// A bundle is used by hand, so the schemes it names stay with it.
#[test]
fn a_scheme_only_a_workflow_bundle_names_stays() {
    let mut prj = stocked();
    let schemes = [("check_scheme", "Own checks"), ("revision_style", "Own style"), ("labeling_scheme", "Own labels"), ("revision_index_scheme", "Own index")];
    prj.scheme_bundles.bundles[0].schemes = schemes.map(|(kind, name)| (kind.to_string(), prj.scheme_named(kind, name).unwrap())).into();
    let p = plan(&prj, &all).unwrap();
    assert!(schemes.iter().all(|(kind, _)| !p.remove.contains_key(kind)) && p.remove.len() == JUDGED.len() - schemes.len(), "{:?}", p.remove);
}

#[test]
fn what_the_project_chooses_or_places_stays() {
    let mut prj = stocked();
    let mut page = page_with("");
    page.frame = "Own frame".into();
    page.symbols.push(crate::model::SymbolInst { sym: "user:own@2".into(), ..Default::default() });
    prj.pages.push(page);
    prj.forms.default_title_block = "Own block".into();
    prj.marking.scheme = "Own labels".into();
    prj.check_settings.scheme_id = "check-id".into();
    prj.revision_marking.style = prj.library_id("revision_style", "Own style");
    prj.revision_marking.index_scheme = prj.library_id("revision_index_scheme", "Own index");
    prj.electrical.rule_sets[0].active = true;
    prj.default_layers.text = "Own layer".into();
    prj.property_rows.set(0, prj.property_db.properties[0].id, 0, Some(crate::model::prop_value::PropValue::Text("x".into())));
    prj.report_blocks.push(crate::model::report_blocks::ReportBlock { scheme: "Own rows".into(), ..Default::default() });
    let p = plan(&prj, &all).unwrap();
    assert_eq!(p.remove.keys().copied().collect::<Vec<_>>(), ["function_definition", "page_type", "segment_definition", "table"]);
}

#[test]
fn items_named_by_other_items_follow_them() {
    let mut prj = Project::default();
    // A chain: the property of a page reads a table in its format; another reads one nobody uses.
    let mut used = property("shown", 77_001);
    used.format.text = "replace(voltage, \"Used table\")".into();
    let mut idle = property("idle", 77_002);
    idle.format.text = "replace(voltage, \"Idle table\")".into();
    prj.property_db.properties.extend([used, idle]);
    for name in ["Used table", "Idle table"] {
        prj.property_db.replacements.push(properties::ReplacementTable { name: name.into(), ..Default::default() });
    }
    prj.pages.push(page_with("{shown}"));
    let p = plan(&prj, &all).unwrap();
    assert_eq!((p.remove["property"].clone(), p.remove["table"].clone()), (vec!["idle".to_string()], vec!["Idle table".to_string()]));
    // A kind left out stays, and with it what it names.
    let p = plan(&prj, &|kind| kind == "table").unwrap();
    assert!(p.remove.is_empty(), "{:?}", p.remove);
    // Two that only name each other go together.
    let mut prj = Project::default();
    let (mut a, mut b) = (property("one_side", 77_001), property("other_side", 77_002));
    a.format.text = "other_side".into();
    b.format.text = "one_side".into();
    prj.property_db.properties.extend([a, b]);
    assert_eq!(plan(&prj, &all).unwrap().count(), 2);
}

/// A format writes a quote or a backslash in a name with an escape, and a line break before one.
#[test]
fn a_name_written_with_escapes_counts() {
    for (name, text) in [("12\" table", r#"replace(voltage, "12\" table")"#), (r"A\B", r#"replace(voltage, "A\\B")"#), ("Plain", r#"voltage + "\nPlain""#)] {
        let mut prj = Project::default();
        prj.property_db.replacements.push(properties::ReplacementTable { name: name.into(), ..Default::default() });
        assert_eq!(plan(&prj, &all).unwrap().count(), 1);
        prj.pages.push(page_with(text));
        assert_eq!(plan(&prj, &all).unwrap().count(), 0, "{text}");
    }
}

#[test]
fn what_an_item_used_by_hand_names_stays() {
    let mut prj = stocked();
    prj.page_templates[0].frame = "Own frame".into();
    let args = serde_json::json!({ "symbol": "user:own" }).as_object().unwrap().clone();
    prj.scripts[0].steps.push(crate::model::scripts::Step { command: "place_symbol".into(), args, ..Default::default() });
    let p = plan(&prj, &all).unwrap();
    assert!(!p.remove.contains_key("plot_frame") && !p.remove.contains_key("symbol"));
    assert!(p.unjudged.contains_key(&("script", Reason::ByHand)));
}

#[test]
fn an_item_in_place_of_a_built_in_one_stays_and_is_named() {
    let mut prj = Project::default();
    prj.marking.schemes.push(marking::Scheme { name: marking::STANDARD.into(), ..Default::default() });
    prj.page_types.push(page_types::builtin("schematic").unwrap());
    let p = plan(&prj, &all).unwrap();
    assert_eq!(p.count(), 0);
    assert!(p.unjudged.contains_key(&("labeling_scheme", Reason::ReplacesBuiltin)));
}

#[test]
fn what_a_revision_or_its_project_shows_stays_and_is_listed() {
    let shown = |r: Revision| {
        let mut prj = stocked();
        prj.revisions.push(r);
        plan(&prj, &all).unwrap()
    };
    let page = || {
        let mut page = page_with("");
        page.frame = "Own frame".into();
        page
    };
    let p = shown(Revision { name: "A".into(), pages: Snapshot(Arc::new(vec![page()].into())), ..Default::default() });
    assert_eq!(p.kept["plot_frame"], ["Own frame"]);
    assert_eq!((p.kept.len(), p.remove.contains_key("plot_frame")), (1, false));
    // The project of a checkpoint holds the same items: having them there is no use of them.
    let mut old = stocked();
    old.pages.push(page());
    let p = shown(Revision { name: "B".into(), project: crate::model::compare::Stored(Arc::new(old)), ..Default::default() });
    assert_eq!((p.kept.len(), p.kept["plot_frame"].clone()), (1, vec!["Own frame".to_string()]));
    assert_eq!(p.remove.len(), JUDGED.len() - 1);
}

#[test]
fn pins_and_items_of_other_standards_keep_what_they_name() {
    let mut prj = stocked();
    prj.standards.order = vec!["acme".into()];
    prj.standards.pins.entry("plot_frame".into()).or_default().insert("Own frame".into(), "general".into());
    let theirs = frame::PlotFrame { name: "Acme frame".into(), title_block: "Own block".into(), ..Default::default() };
    prj.standards.libraries.entry("acme".into()).or_default().plot_frame.push(theirs);
    let done = remove(&mut prj, &all).unwrap();
    assert!(!done.remove.contains_key("plot_frame") && !done.remove.contains_key("title_block"));
    // The unused item of the other standard is not the project's to remove.
    assert_eq!(prj.standards.libraries["acme"].plot_frame.len(), 1);
}

#[test]
fn a_name_counts_as_a_word_of_its_own() {
    assert!(holds("replace(x, \"pe\")", "pe", false) && holds("a-pe", "pe", false) && holds("(a) b", "(a)", false));
    assert!(!holds("type", "pe", false) && !holds("pe_2", "pe", false));
    assert!(!holds("user:motor-2", "user:motor", true) && holds("user:motor@2", "user:motor", true));
}

/// The demo and the examples lose nothing they show: the pages draw as before.
#[test]
fn the_examples_draw_as_before() {
    for prj in std::iter::once(crate::sample::demo_project()).chain(crate::sample::EXAMPLES.iter().map(|e| (e.build)())) {
        let mut less = prj.clone();
        let done = remove(&mut less, &all).unwrap();
        assert_eq!(less.pages, prj.pages);
        for page in &less.pages {
            assert!(page.symbols.iter().all(|s| prj.symbol(&s.sym).is_none() || less.symbol(&s.sym).is_some()), "{}: {done:?}", prj.info.name);
        }
        for i in 0..prj.pages.len() {
            assert_eq!(frame::of_page(&less, i), frame::of_page(&prj, i));
            assert_eq!(forms::title_block(&less, i), forms::title_block(&prj, i));
        }
    }
}

/// A part names a symbol of the project by a function, as its own symbol or as that on installation plans.
#[test]
fn a_symbol_only_a_part_names_stays() {
    use crate::parts::{FunctionTemplate, Part};
    let key = || "user:own".to_string();
    let function = Part { functions: vec![FunctionTemplate { symbol: key(), ..Default::default() }], ..Default::default() };
    for part in [function, Part { symbol: key(), ..Default::default() }, Part { plan_symbol: key(), ..Default::default() }] {
        let mut prj = stocked();
        prj.parts.push(Part { number: "T.P".into(), ..part });
        assert!(!remove(&mut prj, &all).unwrap().remove.contains_key("symbol"));
        assert_eq!(prj.symbols.len(), 1);
    }
}
