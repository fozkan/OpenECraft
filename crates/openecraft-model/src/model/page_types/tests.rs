use super::*;

#[test]
fn every_page_kind_has_a_built_in_type_and_only_schematics_are_analysed() {
    let kinds = [PageKind::Schematic, PageKind::Cover, PageKind::Report(crate::model::ReportId::new("x")), PageKind::Mounting(1), PageKind::Drilling(1), PageKind::Overview, PageKind::Graphic, PageKind::Document, PageKind::InstallationPlan(1), PageKind::Model(1)];
    let prj = Project::default();
    for kind in kinds {
        let page = Page { kind, ..Default::default() };
        let t = prj.page_type(&page);
        assert_eq!(t.key, key_of(kind));
        assert_eq!(t.analysed, kind == PageKind::Schematic, "{kind:?}");
        assert_eq!(prj.analysed(&page), t.analysed);
    }
    assert_eq!(BUILTIN.len(), kinds.len());
}

#[test]
fn a_page_takes_its_behaviour_from_its_type() {
    let draft = PageType { key: "draft".into(), name: "Draft".into(), base: "schematic".into(), ..Default::default() };
    let mut prj = Project { page_types: vec![draft], ..Default::default() };
    let mut page = Page { kind: PageKind::Schematic, type_key: "draft".into(), ..Default::default() };
    assert!(!prj.analysed(&page), "a draft schematic is not analysed");
    assert_eq!(prj.page_type(&page).title(), "Draft");
    // A type of another base does not apply: the page keeps the built-in type of its kind.
    page.kind = PageKind::Overview;
    assert_eq!(prj.page_type(&page).key, "overview");
    // A project type with the key of a built-in type takes its place.
    page.kind = PageKind::Overview;
    page.type_key.clear();
    prj.page_types.push(PageType { key: "overview".into(), name: "Overview".into(), analysed: true, ..Default::default() });
    assert!(prj.analysed(&page));
    assert_eq!(prj.page_types_for(PageKind::Schematic).iter().map(|t| t.key.as_str()).collect::<Vec<_>>(), ["schematic", "draft"]);
    let text = serde_json::to_string(&prj.page_types[0]).unwrap();
    assert_eq!(text, r#"{"key":"draft","name":"Draft","base":"schematic"}"#);
}

/// #2756: a cover sheet is changed like a graphics page once it has a layout of its own.
#[test]
fn a_cover_sheet_with_its_own_layout_can_be_edited() {
    let mut prj = Project { pages: vec![Page::new(1, "1", "", PageKind::Cover), Page::new(2, "2", "", PageKind::Graphic), Page::new(3, "3", "", PageKind::Mounting(1))].into(), ..Default::default() };
    let editable = |prj: &Project| prj.pages.iter().map(|pg| prj.page_editable(pg)).collect::<Vec<_>>();
    assert_eq!(editable(&prj), [false, true, false]);
    assert!(prj.built_in_cover_hint(&prj.pages[0]).unwrap().contains("edit_cover_layout"));
    assert_eq!(prj.built_in_cover_hint(&prj.pages[2]), None, "the hint is for cover sheets");
    crate::properties::set(&mut prj, &crate::properties::Object::Page(1), COVER_LAYOUT, OWN_LAYOUT).unwrap();
    assert_eq!(editable(&prj), [true, true, false]);
    assert_eq!(prj.editable_pages(), std::collections::HashSet::from([1, 2]));
    assert_eq!(prj.built_in_cover_hint(&prj.pages[0]), None);
    prj.pages[0].locked = true;
    assert!(prj.drawn_by_hand(&prj.pages[0]) && !prj.page_editable(&prj.pages[0]), "released");
    // A page just made from a template, or read from an older file, has the value in its map.
    let mut old = Page::new(4, "4", "", PageKind::Cover);
    old.values.extend([(COVER_LAYOUT.to_string(), OWN_LAYOUT.to_string())]);
    prj.pages.push(old);
    assert!(prj.page_editable(&prj.pages[3]));
}
