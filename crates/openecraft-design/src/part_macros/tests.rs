use super::*;
use crate::macros::MacroRepresentation;
use crate::model::panel::{PanelItem, PanelMacro};
use crate::model::SymbolInst;

fn window() -> Macro {
    let symbols = vec![SymbolInst { id: 1, sym: "coil".into(), tag: "-K1".into(), ..Default::default() }];
    Macro { clip: Clip { symbols, ..Default::default() }, ..Default::default() }
}

#[test]
fn the_macro_of_a_part_gives_its_device_the_part_as_it_is_now() {
    let mut part = Part { number: "P".into(), description: "old".into(), ..Default::default() };
    let mut m = window();
    let other = Part { number: "Q".into(), native_macro: Some(serde_json::json!({}).into()), ..Default::default() };
    m.clip.parts = vec![part.clone(), other];
    set(&mut part, Some(m)).unwrap();
    // The part itself and the macros of others are not in it.
    let stored = part.native_macro.clone().unwrap();
    assert_eq!((stored["name"].as_str(), stored["clip"]["parts"].as_array().unwrap().len()), (Some("P"), 1));
    assert!(stored["clip"]["parts"][0].get("native_macro").is_none());
    part.description = "new".into();
    let clip = of_part(&part).unwrap().clip;
    assert_eq!(clip.devices["-K1"].parts[0].number, "P");
    assert_eq!(clip.parts.iter().map(|p| p.description.as_str()).collect::<Vec<_>>(), ["", "new"]);
    set(&mut part, None).unwrap();
    assert!(of_part(&part).is_none());
    part.native_macro = Some(serde_json::json!({ "clip": 3 }).into());
    assert!(of_part(&part).is_none(), "one that cannot be read is none");
}

#[test]
fn a_macro_that_does_not_fit_the_part_is_refused() {
    let mut part = Part { number: "P".into(), ..Default::default() };
    assert!(set(&mut part, Some(Macro::default())).is_err());
    assert!(set(&mut part, Some(Macro { kind: MacroKind::Page, ..window() })).is_err());
    let panel = |number: &str| {
        let items = vec![PanelItem { id: 1, part: number.into(), ..Default::default() }];
        MacroRepresentation { kind: PANEL_2D.into(), panel: Some(PanelMacro { items, ..Default::default() }), ..Default::default() }
    };
    assert!(set(&mut part, Some(Macro { representations: vec![panel("Q")], ..window() })).is_err());
    assert_eq!(part.native_macro, None);
    // A 3D macro alone draws nothing on a page.
    set(&mut part, Some(Macro { representations: vec![panel("P")], ..Default::default() })).unwrap();
    let prj = Project { parts: vec![part.clone()], ..Default::default() };
    assert!(schematic(&prj, &PartsDb::default(), "P").is_none() && of_part(&part).is_some());
}

#[test]
fn a_variant_stands_for_its_base_in_the_macro_it_inherits() {
    let mut base = Part { number: "P".into(), ..Default::default() };
    let mut m = window();
    m.clip.devices.entry("-K1".into()).or_default().parts.push(PartRef { number: "P".into(), count: 1, ..Default::default() });
    let items = vec![PanelItem { id: 1, part: "P".into(), ..Default::default() }, PanelItem { id: 2, part: "A".into(), ..Default::default() }];
    m.representations.push(MacroRepresentation { kind: PANEL_2D.into(), panel: Some(PanelMacro { items, ..Default::default() }), ..Default::default() });
    set(&mut base, Some(m)).unwrap();
    let prj = Project { parts: vec![base, Part { number: "V".into(), variant_of: "P".into(), ..Default::default() }], ..Default::default() };
    let m = of_part(&parts::find_part(&prj, None, "V").unwrap()).unwrap();
    assert_eq!(m.clip.devices["-K1"].parts.iter().map(|r| r.number.as_str()).collect::<Vec<_>>(), ["V"]);
    assert_eq!(m.panel(&Default::default()).unwrap().items.iter().map(|i| i.part.as_str()).collect::<Vec<_>>(), ["V", "A"]);
}

#[test]
fn what_the_part_consists_of_comes_with_its_macro() {
    let mut part = Part { number: "P".into(), required_accessories: vec!["A".into()], ..Default::default() };
    part.components = vec![parts::Component { number: "C".into(), quantity: 2.0 }];
    set(&mut part, Some(window())).unwrap();
    let db = PartsDb::new(vec![part, Part { number: "C".into(), ..Default::default() }]);
    // The accessory is a part of the project alone.
    let prj = Project { parts: vec![Part { number: "A".into(), accessory: true, ..Default::default() }], ..Default::default() };
    let clip = schematic(&prj, &db, "P").unwrap().clip;
    assert_eq!(clip.devices["-K1"].parts.iter().map(|r| r.number.as_str()).collect::<Vec<_>>(), ["P", "A"]);
    assert!(["P", "C"].iter().all(|n| clip.parts.iter().any(|p| p.number == *n)), "the bill reads the components from the project");
}

#[test]
fn as_many_items_are_billed_with_the_device_as_it_has() {
    use crate::model::panel::{Enclosure, Face, ItemKind};
    let item = |id, kind, part: &str| PanelItem { id, kind, part: part.into(), w: 10.0, h: 10.0, d: 10.0, x: 20.0 * id as f32, ..Default::default() };
    let items = vec![item(1, ItemKind::Device, "P"), item(2, ItemKind::Accessory, "A"), item(3, ItemKind::Accessory, "A"), item(4, ItemKind::Device, "P")];
    let representations = vec![MacroRepresentation { kind: PANEL_2D.into(), panel: Some(PanelMacro { items, ..Default::default() }), ..Default::default() }];
    let mut part = Part { number: "P".into(), width: 10.0, height: 10.0, depth: 10.0, ..Default::default() };
    // The part of an accessory comes with the macro.
    let clip = Clip { parts: vec![Part { number: "A".into(), accessory: true, ..Default::default() }], ..Default::default() };
    set(&mut part, Some(Macro { clip, representations, ..Default::default() })).unwrap();
    let mut prj = Project { parts: vec![part], ..Default::default() };
    let row = |number: &str| PartRef { number: number.into(), count: 1, ..Default::default() };
    prj.devices.entry("-K1".into()).or_default().parts = vec![row("P"), row("A")];
    prj.layout.enclosures.push(Enclosure { width: 600.0, height: 800.0, depth: 300.0, ..Default::default() });
    let id = panel::place_device_on(&mut prj, 0, "-K1", crate::geom::p(100.0, 100.0), Face::Plate).unwrap();
    let ids = place_panel_items(&mut prj, 0, id);
    let billed: Vec<_> = ids.iter().map(|id| prj.layout.enclosures[0].item(*id).unwrap()).map(|i| (i.part.as_str(), !i.bom_excluded)).collect();
    assert_eq!(billed, [("A", false), ("A", true), ("P", true)]);
    assert!(prj.parts.iter().any(|p| p.number == "A"));
}
