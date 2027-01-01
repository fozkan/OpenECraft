use super::*;

#[test]
fn every_place_of_a_device_has_an_entry_that_leads_there() {
    let prj = openecraft_core::sample::demo_project();
    let tag = prj.layout.enclosures.iter().flat_map(|e| &e.items).find(|i| !i.tag.is_empty() && prj.pages.iter().flat_map(|p| &p.symbols).filter(|s| s.tag == i.tag).count() > 1).expect("a placed device with several functions").tag.clone();
    let all = entries(&prj, &tag);
    let symbols: Vec<(usize, u64)> = prj.pages.iter().enumerate().flat_map(|(i, p)| p.symbols.iter().filter(|s| s.tag == tag).map(move |s| (i, s.id))).collect();
    let pages: Vec<(usize, u64)> = all.iter().filter_map(|(_, t)| if let Target::Page { page, id } = t { Some((*page, *id)) } else { None }).collect();
    assert_eq!(pages, symbols);
    let layout: Vec<bool> = all.iter().filter_map(|(_, t)| if let Target::Layout { three_d, .. } = t { Some(*three_d) } else { None }).collect();
    assert_eq!(layout, [false, true], "the item in both views");
    for (text, t) in &all {
        let name = match t {
            Target::Page { page, .. } => openecraft_core::structure::page_full_name(&prj.pages[*page]),
            Target::Layout { enclosure, .. } => prj.layout.enclosures[*enclosure].name.clone(),
        };
        assert!(text.starts_with(&name), "{text}");
    }
    let mut texts: Vec<&String> = all.iter().map(|e| &e.0).collect();
    texts.dedup();
    assert_eq!(texts.len(), all.len(), "told apart: {texts:?}");
    assert!(entries(&prj, "-NOPE1").is_empty());
}

#[test]
fn a_click_on_an_entry_gives_its_place() {
    use crate::app::testkit::{click, frame};
    let prj = openecraft_core::sample::demo_project();
    let ctx = egui::Context::default();
    let mut draw = |ui: &mut egui::Ui| go_to_menu(ui, &prj, "-K1", None);
    let all = entries(&prj, "-K1");
    assert!(all.len() > 1);
    assert_eq!(frame(&ctx, Vec::new(), &mut draw).0, None);
    for (text, target) in &all {
        assert_eq!(click(&ctx, text, egui::Modifiers::NONE, &mut draw), Some(*target), "{text}");
    }
}
