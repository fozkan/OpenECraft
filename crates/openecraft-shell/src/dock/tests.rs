use super::*;

#[test]
fn the_default_trees_have_their_panes_once() {
    let tree = default_tree();
    for pane in [Pane::Page, Pane::Library, Pane::Properties, Pane::Navigator(LeftTab::Check)].into_iter().chain(NAVIGATORS) {
        assert!(find(&tree, pane).is_some(), "{pane:?}");
    }
    assert_eq!(active_tab(&default_tree()), Some(LeftTab::Pages));
    for w in Workspace::ALL {
        let tree = default_tree_for(w);
        let all = panes(&tree);
        assert!(!all.is_empty(), "{w:?}");
        for p in &all {
            assert_eq!(all.iter().filter(|q| *q == p).count(), 1, "{p:?} twice in {w:?}");
        }
        assert!(from_json(&to_json(&tree)).is_some(), "{w:?} can be saved and read");
    }
    assert!(find(&default_tree_for(Workspace::Panel), Pane::LayoutView).is_some());
    assert!(find(&default_tree_for(Workspace::Wiring), Pane::WiringWorkbench).is_some());
}

#[test]
fn every_pane_has_an_area_and_the_lists_are_complete() {
    let all = Pane::all();
    assert_eq!(all.len(), 1 + LeftTab::ALL.len() + 2 + 6 + ToolPane::ALL.len());
    for p in &all {
        assert_eq!(all.iter().filter(|q| *q == p).count(), 1, "{p:?}");
    }
    assert_eq!(Pane::Tool(ToolPane::Reports).area(), Area::Center);
    assert_eq!(Pane::Tool(ToolPane::Find).area(), Area::Right);
    assert_eq!(Pane::Navigator(LeftTab::Check).area(), Area::Bottom);
}

#[test]
fn showing_a_tab_activates_it_and_brings_closed_panes_back() {
    let mut tree = default_tree();
    show(&mut tree, Pane::Navigator(LeftTab::Devices));
    assert_eq!(active_tab(&tree), Some(LeftTab::Devices));

    close(&mut tree, Pane::Navigator(LeftTab::Review));
    close(&mut tree, Pane::Library);
    close(&mut tree, Pane::Page);
    assert!(find(&tree, Pane::Navigator(LeftTab::Review)).is_none());
    assert!(find(&tree, Pane::Library).is_none());
    assert!(find(&tree, Pane::Page).is_some(), "the only document cannot be closed");

    show(&mut tree, Pane::Navigator(LeftTab::Review));
    let review = find(&tree, Pane::Navigator(LeftTab::Review)).unwrap();
    let pages = find(&tree, Pane::Navigator(LeftTab::Pages)).unwrap();
    assert_eq!(tree.tiles.parent_of(review), tree.tiles.parent_of(pages), "back among the navigator tabs");
    assert_eq!(active_tab(&tree), Some(LeftTab::Review));
    show(&mut tree, Pane::Library);
    assert!(find(&tree, Pane::Library).is_some());
}

#[test]
fn tools_open_beside_the_page_which_never_closes() {
    let mut tree = default_tree();
    show(&mut tree, Pane::Tool(ToolPane::Reports));
    let reports = find(&tree, Pane::Tool(ToolPane::Reports)).unwrap();
    let page = find(&tree, Pane::Page).unwrap();
    assert_eq!(tree.tiles.parent_of(reports), tree.tiles.parent_of(page));
    assert!(visible(&tree).contains(&Pane::Tool(ToolPane::Reports)));
    assert!(!can_close(&tree, Pane::Page), "the page stays though another document is open");
    close(&mut tree, Pane::Page);
    assert!(find(&tree, Pane::Page).is_some());
    assert!(can_close(&tree, Pane::Tool(ToolPane::Reports)));
    assert!(!Pane::Page.has_close_button() && !Pane::Navigator(LeftTab::Cables).has_close_button());
    assert!(Pane::Library.has_close_button() && Pane::Tool(ToolPane::Reports).has_close_button());
    // The wiring workspace has no page: its last document stays.
    let wiring = default_tree_for(Workspace::Wiring);
    assert!(!can_close(&wiring, Pane::WiringWorkbench));
}

#[test]
fn every_pane_is_in_one_section_of_the_panes_menu() {
    let groups = menu_groups();
    let all: Vec<Pane> = groups.iter().flat_map(|(_, p)| p.iter().copied()).collect();
    for pane in Pane::all() {
        assert_eq!(all.iter().filter(|p| **p == pane).count(), 1, "{pane:?}");
    }
    assert_eq!(all.len(), Pane::all().len());
    // Short enough for a window 700 pixels high (about 20 pixels per entry).
    assert!(groups.len() <= 14);
    for (title, panes) in &groups {
        assert!(!panes.is_empty() && panes.len() <= 12, "{title}");
    }
}

#[test]
fn placement_and_floating_panes_belong_to_their_workspace() {
    let mut sides = Sides::default();
    let mut current = Side::default();
    current.placement.set(Pane::Tool(ToolPane::Cables), false);
    current.floating.push(Pane::Tool(ToolPane::Tables));
    sides.switch(Workspace::Schematic, Workspace::Panel, &mut current);
    assert_eq!(current, Side::default(), "nothing of the schematic workspace in the panel layout");
    current.floating.push(Pane::Tool(ToolPane::Parts));
    sides.switch(Workspace::Panel, Workspace::Schematic, &mut current);
    assert!(!current.placement.floats(Pane::Tool(ToolPane::Cables)));
    assert_eq!(current.floating, vec![Pane::Tool(ToolPane::Tables)]);
    // Reset layout resets the current workspace only.
    current = Side::default();
    sides.switch(Workspace::Schematic, Workspace::Panel, &mut current);
    assert_eq!(current.floating, vec![Pane::Tool(ToolPane::Parts)]);
    let json = serde_json::to_string(&sides).unwrap();
    let back: Sides = serde_json::from_str(&json).unwrap();
    assert_eq!(back.0.len(), sides.0.len());
}

#[test]
fn a_closed_navigator_comes_back_beside_the_page() {
    let mut tree = default_tree();
    for t in LeftTab::ALL {
        close(&mut tree, Pane::Navigator(t));
    }
    tree.simplify(&egui_tiles::SimplificationOptions { all_panes_must_have_tabs: true, ..Default::default() });
    show(&mut tree, Pane::Navigator(LeftTab::Devices));
    let devices = find(&tree, Pane::Navigator(LeftTab::Devices)).unwrap();
    let page = find(&tree, Pane::Page).unwrap();
    assert_eq!(tree.tiles.parent_of(devices), tree.tiles.parent_of(page));
}

#[test]
fn arrangements_are_saved_and_checked_when_read() {
    let mut tree = default_tree();
    close(&mut tree, Pane::Properties);
    let json = to_json(&tree);
    let back = from_json(&json).unwrap();
    assert!(find(&back, Pane::Properties).is_none());
    assert!(find(&back, Pane::Library).is_some());
    assert!(from_json("{").is_none());
    let mut no_document = default_tree();
    let page = find(&no_document, Pane::Page).unwrap();
    no_document.remove_recursively(page);
    assert!(from_json(&to_json(&no_document)).is_none());
    assert_eq!(LeftTab::from_key("plc"), Some(LeftTab::Plc));
}

#[test]
fn arrangements_saved_before_tools_were_panes_are_read() {
    // A tree of the earlier editor: navigator, page, library and properties.
    let mut tiles = Tiles::default();
    let nav = tabs(&mut tiles, &[Pane::Navigator(LeftTab::Pages)]);
    let page = tabs(&mut tiles, &[Pane::Page]);
    let side = tabs(&mut tiles, &[Pane::Library, Pane::Properties]);
    let root = linear(&mut tiles, LinearDir::Horizontal, &[(nav, 1.0), (page, 3.0), (side, 1.0)]);
    let old = Tree::new(egui::Id::unique("old"), root, tiles);
    assert!(from_json(&to_json(&old)).is_some());
}

#[test]
fn the_welcome_page_is_a_document_beside_the_page() {
    let welcome = Pane::Tool(ToolPane::Start);
    assert!(welcome.is_document() && !welcome.floats(), "it opens as a tab beside the page");
    let mut tree = default_tree();
    show(&mut tree, welcome);
    let read = from_json(&to_json(&tree)).expect("the arrangement is kept");
    assert!(find(&read, welcome).is_some(), "an arrangement keeps it");
    assert!(find(&read, Pane::Page).is_some());
    assert!(menu_groups().iter().any(|(_, panes)| panes.contains(&welcome)), "View › Panes lists it");
}

#[test]
fn tools_float_until_the_user_docks_them() {
    let mut placement = Placement::default();
    assert!(placement.floats(Pane::Tool(ToolPane::Cables)));
    assert!(placement.floats(Pane::Tool(ToolPane::Plugins)));
    for p in [Pane::Page, Pane::Library, Pane::Properties, Pane::Navigator(LeftTab::Devices), Pane::Tool(ToolPane::Find), Pane::Tool(ToolPane::Reports)] {
        assert!(!placement.floats(p), "{p:?} opens docked");
    }

    placement.set(Pane::Tool(ToolPane::Cables), false);
    placement.set(Pane::Navigator(LeftTab::Devices), true);
    assert!(!placement.floats(Pane::Tool(ToolPane::Cables)));
    assert!(placement.floats(Pane::Navigator(LeftTab::Devices)));

    placement.set(Pane::Tool(ToolPane::Cables), true);
    placement.set(Pane::Navigator(LeftTab::Devices), false);
    assert_eq!(placement, Placement::default(), "back to the defaults, nothing remembered");
}

#[test]
fn every_floating_tool_has_a_window_size() {
    for t in ToolPane::ALL.iter().copied().filter(|t| t.floats()) {
        let [w, h] = t.window_size();
        assert!(w >= 400.0 && h >= 300.0, "{t:?}");
    }
}

#[test]
fn long_page_tab_labels_end_with_an_ellipsis() {
    assert_eq!(truncate_label("3  Motors", 28), "3  Motors");
    let cut = truncate_label("2  Power supply conveyor motors", 28);
    assert_eq!(cut, "2  Power supply conveyor mo…");
    assert_eq!(cut.chars().count(), 28);
    assert_eq!(truncate_label("2  Power supply conveyor motor", 26), "2  Power supply conveyor…", "no space before the ellipsis");
}

#[test]
fn reports_open_large_enough_for_their_tables() {
    let [w, h] = ToolPane::Reports.window_size();
    assert!(w >= 900.0 && h >= 600.0, "report list and table side by side");
}

#[test]
fn the_document_worked_in_follows_the_tab_shown() {
    let mut tree = default_tree();
    let reports = Pane::Tool(ToolPane::Reports);
    show(&mut tree, reports);
    assert_eq!(shown_document(&tree, reports), reports);
    show(&mut tree, Pane::Page);
    assert_eq!(shown_document(&tree, reports), Pane::Page, "the reports tab is behind the page now");
    assert_eq!(shown_document(&tree, Pane::Page), Pane::Page);
}

#[test]
fn a_standard_workspace_comes_back_in_its_default_arrangement() {
    for w in Workspace::ALL {
        let mut tree = default_tree_for(w);
        let before = panes(&tree);
        close(&mut tree, before[0]);
        show(&mut tree, Pane::Tool(ToolPane::Reports));
        let mut side = Side::default();
        side.placement.set(Pane::Tool(ToolPane::Cables), !Pane::Tool(ToolPane::Cables).floats());
        side.floating.push(Pane::Tool(ToolPane::Parts));
        assert_ne!(panes(&tree), before);
        reset(w, &mut tree, &mut side);
        assert_eq!(panes(&tree), before, "{}", w.key());
        assert_eq!(side, Side::default());
    }
}

#[test]
fn a_closed_properties_pane_comes_back_beside_the_page() {
    // The connection symbol tools show the Properties pane again (#96).
    let mut tree = default_tree();
    close(&mut tree, Pane::Properties);
    assert!(!visible(&tree).contains(&Pane::Properties));
    show(&mut tree, Pane::Properties);
    let shown = visible(&tree);
    assert!(shown.contains(&Pane::Properties) && shown.contains(&Pane::Page), "{shown:?}");
    // Behind another tab it becomes the active one; the page stays.
    show(&mut tree, Pane::Library);
    show(&mut tree, Pane::Properties);
    let shown = visible(&tree);
    assert!(shown.contains(&Pane::Properties) && shown.contains(&Pane::Page), "{shown:?}");
}

#[test]
fn a_workspace_shows_its_main_document_again() {
    assert_eq!(main_document(Workspace::Schematic), Pane::Page);
    assert_eq!(main_document(Workspace::Panel), Pane::LayoutView);
    assert_eq!(main_document(Workspace::Wiring), Pane::WiringWorkbench);
    for w in Workspace::ALL {
        assert!(main_document(w).is_document(), "{w:?}");
    }
    // The page was left in front of the panel layout: choosing the workspace shows the layout.
    let mut tree = default_tree_for(Workspace::Panel);
    assert!(visible(&tree).contains(&Pane::LayoutView));
    show(&mut tree, Pane::Page);
    assert!(!visible(&tree).contains(&Pane::LayoutView));
    show(&mut tree, main_document(Workspace::Panel));
    assert!(visible(&tree).contains(&Pane::LayoutView) && !visible(&tree).contains(&Pane::Page));
}

#[test]
fn split_puts_a_tab_beside_its_tabs() {
    let mut tree = default_tree_for(Workspace::Panel);
    // The layout view and the page are tabs of one another.
    let parent = |tree: &Tree<Pane>, p| tree.tiles.parent_of(find(tree, p).unwrap());
    assert_eq!(parent(&tree, Pane::Page), parent(&tree, Pane::LayoutView));
    assert!(split(&mut tree, Pane::Page, LinearDir::Horizontal));
    assert_ne!(parent(&tree, Pane::Page), parent(&tree, Pane::LayoutView));
    let shown = visible(&tree);
    assert!(shown.contains(&Pane::Page) && shown.contains(&Pane::LayoutView), "both seen");
    let outer = tree.tiles.parent_of(parent(&tree, Pane::Page).unwrap()).unwrap();
    assert!(matches!(tree.tiles.get(outer), Some(Tile::Container(Container::Linear(l))) if l.dir == LinearDir::Horizontal));
    // Alone in its tabs: nothing to split.
    assert!(!split(&mut tree, Pane::Page, LinearDir::Vertical));
    assert!(!split(&mut tree, Pane::Tool(ToolPane::Reports), LinearDir::Vertical), "not in the tree");
    assert!(from_json(&to_json(&tree)).is_some());

    // Below: into the vertical split of the view and the messages.
    let mut tree = default_tree_for(Workspace::Panel);
    assert!(split(&mut tree, Pane::Page, LinearDir::Vertical));
    let outer = tree.tiles.parent_of(parent(&tree, Pane::Page).unwrap()).unwrap();
    assert_eq!(tree.tiles.parent_of(find(&tree, Pane::Navigator(LeftTab::Check)).unwrap()).and_then(|t| tree.tiles.parent_of(t)), Some(outer), "beside the messages");
}

#[test]
fn side_by_side_shows_two_documents_at_once() {
    let mut tree = default_tree_for(Workspace::Schematic);
    side_by_side(&mut tree, Pane::Page, Pane::LayoutView);
    let shown = visible(&tree);
    assert!(shown.contains(&Pane::Page) && shown.contains(&Pane::LayoutView));
    // Again: nothing changes.
    let before = to_json(&tree);
    side_by_side(&mut tree, Pane::Page, Pane::LayoutView);
    assert_eq!(panes(&tree).len(), panes(&from_json(&before).unwrap()).len());
}

#[test]
fn add_beside_puts_a_closed_pane_into_the_tabs_of_another() {
    let mut tree = default_tree_for(Workspace::Schematic);
    let tool = Pane::Tool(ToolPane::ALL[0]);
    assert!(find(&tree, tool).is_none());
    assert!(add_beside(&mut tree, Pane::Page, tool));
    let up = |p| tree.tiles.parent_of(find(&tree, p).unwrap());
    assert_eq!(up(tool), up(Pane::Page), "a tab of the page's tabs");
    assert!(visible(&tree).contains(&tool), "the new tab is active");
    // Open already or anchor missing: nothing changes.
    assert!(!add_beside(&mut tree, Pane::Page, tool));
    let mut closed = default_tree_for(Workspace::Schematic);
    close(&mut closed, Pane::Properties);
    assert!(!add_beside(&mut closed, Pane::Properties, tool));
}

/// Review of #427: a tool docked in the tree being drawn is not offered by Add pane,
/// although the app's dock is swapped out (`shown` is false for it).
#[test]
fn add_pane_leaves_out_the_panes_of_the_tree_drawn() {
    let mut tree = default_tree_for(Workspace::Schematic);
    let reports = Pane::Tool(ToolPane::Reports);
    assert!(add_beside(&mut tree, Pane::Page, reports));
    let offered = |groups: Vec<(&str, Vec<Pane>)>| groups.into_iter().flat_map(|(_, p)| p).collect::<Vec<_>>();
    let all = offered(closed_groups(&tree.tiles, |_| false));
    assert!(!all.contains(&reports), "docked in the tree drawn");
    assert!(!all.contains(&Pane::Page), "the page is never added");
    assert!(all.contains(&Pane::Tool(ToolPane::Cables)));
    // Shown elsewhere (floating or in a window of panes): left out too.
    let cables = Pane::Tool(ToolPane::Cables);
    assert!(!offered(closed_groups(&tree.tiles, |p| p == cables)).contains(&cables));
    // A section without closed panes is left out.
    assert!(closed_groups(&tree.tiles, |_| true).is_empty());
}

/// Review R14 (N13): the page properties open docked, a tab beside the properties at the right.
#[test]
fn page_properties_open_as_a_tab_at_the_right() {
    let pp = Pane::Tool(ToolPane::PageProperties);
    assert_eq!(pp.area(), Area::Right);
    assert!(!pp.is_document() && !pp.floats());
    assert_eq!(crate::commands::def(crate::commands::Cmd::PageProperties).pane, Some(pp));
    let mut tree = default_tree_for(Workspace::Schematic);
    show(&mut tree, pp);
    let id = find(&tree, pp).unwrap();
    let parent = tree.tiles.parent_of(id).unwrap();
    assert_eq!(tree.tiles.parent_of(find(&tree, Pane::Properties).unwrap()), Some(parent));
    let shown = visible(&tree);
    assert!(shown.contains(&pp) && shown.contains(&Pane::Navigator(LeftTab::Pages)), "{shown:?}");
}

#[test]
fn a_second_page_opens_beside_the_page_and_closes_again() {
    let mut tree = default_tree_for(Workspace::Schematic);
    let second = Pane::PageView(1);
    assert!(second.is_page() && Pane::Page.is_page() && !Pane::LayoutView.is_page());
    assert_eq!(second.area(), Area::Center);
    assert!(second.has_close_button());
    assert!(split_beside(&mut tree, Pane::Page, second, LinearDir::Horizontal));
    let shown = visible(&tree);
    assert!(shown.contains(&Pane::Page) && shown.contains(&second), "both pages seen: {shown:?}");
    let parent = |tree: &Tree<Pane>, p| tree.tiles.parent_of(find(tree, p).unwrap());
    assert_ne!(parent(&tree, Pane::Page), parent(&tree, second));
    let outer = tree.tiles.parent_of(parent(&tree, second).unwrap()).unwrap();
    assert!(matches!(tree.tiles.get(outer), Some(Tile::Container(Container::Linear(l))) if l.dir == LinearDir::Horizontal));
    // Open already: nothing changes; the arrangement is kept with it.
    assert!(!split_beside(&mut tree, Pane::Page, second, LinearDir::Vertical));
    let read = from_json(&to_json(&tree)).unwrap();
    assert!(find(&read, second).is_some());
    // Below the page, a third one.
    assert!(split_beside(&mut tree, Pane::Page, Pane::PageView(2), LinearDir::Vertical));
    assert!(visible(&tree).contains(&Pane::PageView(2)));
    // A second page closes; the page stays.
    assert!(can_close(&tree, second));
    close(&mut tree, second);
    assert!(find(&tree, second).is_none() && find(&tree, Pane::Page).is_some());
    // Add pane does not offer second pages: they are opened by their commands.
    assert!(closed_groups(&tree.tiles, |_| false).iter().all(|(_, panes)| !panes.iter().any(|p| matches!(p, Pane::PageView(_)))));
}

#[test]
fn the_windows_of_the_workspaces_not_shown_are_listed() {
    let mut sides = Sides::default();
    let mut current = Side::default();
    let mut main = default_tree_for(Workspace::Schematic);
    current.windows.open(&mut main, Pane::PageView(1));
    sides.switch(Workspace::Schematic, Workspace::Panel, &mut current);
    assert_eq!(sides.window_panes(), vec![Pane::PageView(1)], "its number stays taken");
    assert!(current.windows.is_empty());
}

#[test]
fn side_panes_hide_to_their_edge_and_come_back() {
    assert_eq!(Pane::Navigator(LeftTab::Devices).edge(), Some(Edge::Left));
    assert_eq!(Pane::Properties.edge(), Some(Edge::Right));
    assert_eq!(Pane::Navigator(LeftTab::Check).edge(), Some(Edge::Bottom));
    assert_eq!(Pane::Tool(ToolPane::Reports).edge(), None);
    let mut tree = default_tree();
    let mut hidden = Hidden::default();
    // Documents stay in the tree.
    assert!(!hidden.hide(&mut tree, Pane::Page));
    show(&mut tree, Pane::Tool(ToolPane::Reports));
    assert!(!hidden.hide(&mut tree, Pane::Tool(ToolPane::Reports)));
    assert!(!hidden.hide(&mut tree, Pane::Tool(ToolPane::Find)), "not in the tree");

    assert!(hidden.hide(&mut tree, Pane::Navigator(LeftTab::Devices)));
    assert!(hidden.hide(&mut tree, Pane::Properties));
    assert!(find(&tree, Pane::Navigator(LeftTab::Devices)).is_none());
    assert_eq!(hidden.on(Edge::Left), vec![Pane::Navigator(LeftTab::Devices)]);
    assert_eq!(hidden.on(Edge::Right), vec![Pane::Properties]);
    assert!(hidden.on(Edge::Bottom).is_empty());
    assert_eq!(hidden.last(), Some(Pane::Properties));
    assert_eq!(hidden.edge_of(Pane::Properties), Some(Edge::Right));

    // Hidden panes are not offered again as closed panes.
    let groups = closed_groups(&tree.tiles, |p| hidden.contains(p));
    assert!(!groups.iter().any(|(_, panes)| panes.contains(&Pane::Navigator(LeftTab::Devices)) || panes.contains(&Pane::Properties)));

    assert!(hidden.restore(&mut tree, Pane::Navigator(LeftTab::Devices)));
    assert!(!hidden.restore(&mut tree, Pane::Navigator(LeftTab::Devices)));
    let devices = find(&tree, Pane::Navigator(LeftTab::Devices)).unwrap();
    let pages = find(&tree, Pane::Navigator(LeftTab::Pages)).unwrap();
    assert_eq!(tree.tiles.parent_of(devices), tree.tiles.parent_of(pages), "back among the navigator tabs");

    // An arrangement that has the pane again drops it from the hidden ones.
    show(&mut tree, Pane::Properties);
    hidden.tidy(&tree);
    assert!(!hidden.contains(Pane::Properties));
}

#[test]
fn a_side_saved_before_edge_tabs_still_loads() {
    let windows = serde_json::to_value(crate::pane_windows::PaneWindows::default()).unwrap();
    let old = serde_json::json!({ "placement": { "docked": [{ "Tool": "Reports" }], "floated": [] }, "windows": windows });
    let side: Side = serde_json::from_value(old.clone()).unwrap();
    assert!(!side.placement.floats(Pane::Tool(ToolPane::Reports)));
    assert_eq!(side.hidden, Hidden::default());
    let sides: Sides = serde_json::from_value(serde_json::json!([["panel", old]])).unwrap();
    assert_eq!(sides.0.len(), 1);
    // And the new form keeps the hidden panes.
    let mut side = Side::default();
    let mut tree = default_tree();
    side.hidden.hide(&mut tree, Pane::Library);
    let back: Side = serde_json::from_str(&serde_json::to_string(&side).unwrap()).unwrap();
    assert_eq!(back.hidden.on(Edge::Right), vec![Pane::Library]);
}

#[test]
fn a_hidden_pane_shows_on_hover_and_hides_when_the_pointer_leaves() {
    let pane = Pane::Properties;
    let at = |now: f64| PeekInput { now, ..Default::default() };
    let mut peek = Peek::default();
    assert!(!peek.frame(at(0.0)));
    peek.frame(PeekInput { tab: Some(pane), ..at(0.0) });
    assert_eq!(peek.pane(), Some(pane));
    // Over the pane: it stays.
    peek.frame(PeekInput { inside: true, ..at(1.0) });
    assert!(peek.frame(at(1.1)), "waits before hiding");
    assert_eq!(peek.pane(), Some(pane));
    peek.frame(PeekInput { tab: Some(pane), ..at(1.2) });
    assert!(peek.frame(at(1.3)));
    assert!(!peek.frame(at(1.3 + Peek::DELAY)));
    assert_eq!(peek.pane(), None, "hidden again");

    // A menu of the pane keeps it.
    peek.frame(PeekInput { tab: Some(pane), ..at(2.0) });
    peek.frame(PeekInput { busy: true, ..at(3.0) });
    peek.frame(PeekInput { busy: true, ..at(9.0) });
    assert_eq!(peek.pane(), Some(pane));

    // A click on the tab keeps it until a click elsewhere; a second click hides it.
    let mut peek = Peek::default();
    peek.frame(PeekInput { clicked: Some(pane), ..at(0.0) });
    peek.frame(at(5.0));
    assert_eq!(peek.pane(), Some(pane));
    peek.frame(PeekInput { pressed: true, ..at(6.0) });
    assert_eq!(peek.pane(), None);
    peek.frame(PeekInput { clicked: Some(pane), ..at(7.0) });
    peek.frame(PeekInput { clicked: Some(pane), ..at(7.5) });
    assert_eq!(peek.pane(), None);
    // The pointer still on the tab does not show it again until it left the tab.
    peek.frame(PeekInput { tab: Some(pane), ..at(7.6) });
    assert_eq!(peek.pane(), None);
    peek.frame(at(7.7));
    peek.frame(PeekInput { tab: Some(pane), ..at(7.8) });
    assert_eq!(peek.pane(), Some(pane));
    peek.close();

    // Opened by a command: the pointer was never over it, it stays.
    peek.open(pane);
    peek.frame(at(10.0));
    peek.frame(at(20.0));
    assert_eq!(peek.pane(), Some(pane));
    // A click into a pane shown on hover keeps it.
    let mut peek = Peek::default();
    peek.frame(PeekInput { tab: Some(pane), ..at(0.0) });
    peek.frame(PeekInput { inside: true, pressed: true, ..at(0.5) });
    peek.frame(at(5.0));
    assert_eq!(peek.pane(), Some(pane));
}

#[test]
fn a_pane_moved_out_of_its_area_hides_to_the_edge_it_sat_at_and_docks_back_there() {
    let mut tree = default_tree();
    // The user dragged the properties among the navigator tabs on the left.
    close(&mut tree, Pane::Properties);
    assert!(add_beside(&mut tree, Pane::Navigator(LeftTab::Pages), Pane::Properties));
    assert_eq!(edge_at(&tree, Pane::Properties), Some(Edge::Left));
    let mut hidden = Hidden::default();
    assert!(hidden.hide(&mut tree, Pane::Properties));
    assert_eq!(hidden.edge_of(Pane::Properties), Some(Edge::Left));
    tree.simplify(&egui_tiles::SimplificationOptions { all_panes_must_have_tabs: true, ..Default::default() });
    assert!(hidden.restore(&mut tree, Pane::Properties));
    let props = find(&tree, Pane::Properties).unwrap();
    let pages = find(&tree, Pane::Navigator(LeftTab::Pages)).unwrap();
    assert_eq!(tree.tiles.parent_of(props), tree.tiles.parent_of(pages), "back among the navigator tabs");

    // Alone in its tabs: back below the Insert center, where it was.
    let mut tree = default_tree();
    assert_eq!(edge_at(&tree, Pane::Properties), Some(Edge::Right));
    assert!(hidden.hide(&mut tree, Pane::Properties));
    tree.simplify(&egui_tiles::SimplificationOptions { all_panes_must_have_tabs: true, ..Default::default() });
    assert!(hidden.restore(&mut tree, Pane::Properties));
    let props_tabs = tree.tiles.parent_of(find(&tree, Pane::Properties).unwrap()).unwrap();
    let library_tabs = tree.tiles.parent_of(find(&tree, Pane::Library).unwrap()).unwrap();
    let column = tree.tiles.parent_of(props_tabs).unwrap();
    assert_eq!(tree.tiles.parent_of(library_tabs), Some(column));
    match tree.tiles.get(column) {
        Some(Tile::Container(Container::Linear(l))) => {
            assert_eq!(l.dir, LinearDir::Vertical);
            assert_eq!(l.children, vec![library_tabs, props_tabs]);
        }
        other => panic!("{other:?}"),
    }

    // The place is gone: where it opens.
    let mut tree = default_tree();
    let mut hidden = Hidden::default();
    assert!(hidden.hide(&mut tree, Pane::Library), "it goes back above the properties");
    assert!(hidden.hide(&mut tree, Pane::Properties));
    assert!(hidden.restore(&mut tree, Pane::Library));
    assert!(find(&tree, Pane::Library).is_some());
    assert_eq!(edge_at(&tree, Pane::Library), Some(Edge::Right));
}

#[test]
fn a_hidden_pane_goes_above_the_windows_once_when_it_starts_to_show() {
    let pane = Pane::Properties;
    let at = |now: f64| PeekInput { now, ..Default::default() };
    let mut peek = Peek::default();
    assert!(!peek.take_raise());
    peek.frame(PeekInput { tab: Some(pane), ..at(0.0) });
    assert!(peek.take_raise());
    // Shown on: windows opened from it later stay above it.
    peek.frame(PeekInput { tab: Some(pane), ..at(0.1) });
    peek.frame(PeekInput { inside: true, ..at(0.2) });
    assert!(!peek.take_raise());
    // Another pane hovered, a click on a tab and a command raise it again.
    peek.frame(PeekInput { tab: Some(Pane::Library), ..at(0.3) });
    assert!(peek.take_raise());
    peek.frame(PeekInput { clicked: Some(Pane::Library), ..at(0.4) });
    assert!(peek.take_raise());
    peek.close();
    peek.open(pane);
    assert!(peek.take_raise());
    peek.close();
    assert!(!peek.take_raise());
}

#[test]
fn the_cycle_visits_every_open_pane_once_in_a_stable_order() {
    let mut tree = default_tree();
    let mut hidden = Hidden::default();
    assert!(hidden.hide(&mut tree, Pane::Properties));
    let mut windows = crate::pane_windows::PaneWindows::default();
    windows.open(&mut tree, Pane::Library).unwrap();
    let floating = [Pane::Tool(ToolPane::Reports)];
    let order = cycle_order(&tree, &floating, &windows, &hidden);

    // Every pane of the tree (inactive tabs too), the floating one, the window's, the hidden one.
    let mut expected = panes(&tree);
    expected.extend([Pane::Tool(ToolPane::Reports), Pane::Library, Pane::Properties]);
    assert_eq!(order, expected);
    assert!(order.contains(&Pane::Navigator(LeftTab::Review)), "a tab behind others");
    assert_eq!(cycle_order(&tree, &floating, &windows, &hidden), order, "stable");

    // Stepping from any pane visits all of them and comes back.
    let mut seen = Vec::new();
    let mut at = None;
    for _ in 0..order.len() {
        at = step(&order, at, true);
        seen.push(at.unwrap());
    }
    assert_eq!(seen, order);
    assert_eq!(step(&order, at, true), Some(order[0]), "round");
    assert_eq!(step(&order, Some(order[0]), false), order.last().copied());
    assert_eq!(step(&order, None, false), order.last().copied());
    assert_eq!(step(&[], None, true), None);

    // A pane twice (floating while still docked) is visited once.
    let twice = cycle_order(&tree, &[Pane::Page], &windows, &hidden);
    assert_eq!(twice.iter().filter(|p| **p == Pane::Page).count(), 1);
}

#[test]
fn the_tab_keys_switch_within_the_tab_group_of_the_pane() {
    let mut tree = default_tree();
    let nav: Vec<Pane> = NAVIGATORS.to_vec();
    assert_eq!(next_tab(&tree, nav[0], true), Some(nav[1]));
    assert_eq!(next_tab(&tree, nav[1], false), Some(nav[0]));
    assert_eq!(next_tab(&tree, nav[0], false), nav.last().copied(), "round");
    assert_eq!(next_tab(&tree, *nav.last().unwrap(), true), Some(nav[0]));
    assert_eq!(next_tab(&tree, Pane::Properties, true), None, "alone in its tabs");
    assert_eq!(next_tab(&tree, Pane::Tool(ToolPane::Reports), true), None, "not open");

    // A tool shown beside the page makes the page's tabs a group.
    show(&mut tree, Pane::Tool(ToolPane::Reports));
    assert_eq!(next_tab(&tree, Pane::Page, true), Some(Pane::Tool(ToolPane::Reports)));
    assert_eq!(next_tab(&tree, Pane::Tool(ToolPane::Reports), true), Some(Pane::Page));
}

#[test]
fn the_marker_cross_sits_in_the_middle_of_the_tabs() {
    let rect = egui::Rect::from_min_size(egui::pos2(100.0, 50.0), egui::vec2(400.0, 300.0));
    let cross = markers(rect);
    assert_eq!(cross.len(), 5);
    assert_eq!(marker_at(rect, rect.center()), Some(Marker::Center));
    let step = MARKER_SIZE + 4.0;
    assert_eq!(marker_at(rect, rect.center() + egui::vec2(-step, 0.0)), Some(Marker::Left));
    assert_eq!(marker_at(rect, rect.center() + egui::vec2(step, 0.0)), Some(Marker::Right));
    assert_eq!(marker_at(rect, rect.center() + egui::vec2(0.0, -step)), Some(Marker::Top));
    assert_eq!(marker_at(rect, rect.center() + egui::vec2(0.0, step)), Some(Marker::Bottom));
    assert_eq!(marker_at(rect, rect.min + egui::vec2(5.0, 5.0)), None, "beside the cross");
    for (_, r) in &cross {
        assert!(rect.contains_rect(*r));
    }
    assert!(markers(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(60.0, 300.0))).is_empty(), "too narrow");

    assert_eq!(marker_preview(rect, Marker::Left), egui::Rect::from_min_size(rect.min, egui::vec2(200.0, 300.0)));
    assert_eq!(marker_preview(rect, Marker::Bottom), egui::Rect::from_min_size(egui::pos2(100.0, 200.0), egui::vec2(400.0, 150.0)));
    assert_eq!(marker_preview(rect, Marker::Center), rect);
}

fn tabs_of(tree: &Tree<Pane>, pane: Pane) -> TileId {
    find(tree, pane).and_then(|id| tree.tiles.parent_of(id)).unwrap()
}

#[test]
fn a_pane_dropped_on_a_marker_docks_there() {
    let mut tree = default_tree();
    let props = find(&tree, Pane::Properties).unwrap();

    // Centre: a tab of the navigators, the one shown.
    let nav = tabs_of(&tree, NAVIGATORS[0]);
    assert!(dock_at(&mut tree, props, nav, Marker::Center));
    assert_eq!(tabs_of(&tree, Pane::Properties), nav);
    assert!(tree.active_tiles().contains(&props));
    assert_eq!(next_tab(&tree, Pane::Properties, true), Some(NAVIGATORS[0]), "last tab of the group");

    // A side: tabs of its own on the right of the page's tabs.
    let page = tabs_of(&tree, Pane::Page);
    assert!(dock_at(&mut tree, props, page, Marker::Right));
    let own = tabs_of(&tree, Pane::Properties);
    assert_ne!(own, page);
    let row = tree.tiles.parent_of(page).unwrap();
    let Some(Tile::Container(Container::Linear(l))) = tree.tiles.get(row) else { panic!("a row") };
    assert_eq!(l.dir, LinearDir::Horizontal);
    let at = |id| l.children.iter().position(|c| *c == id).unwrap();
    assert_eq!(at(own), at(page) + 1, "right of the page");

    // Below, and above: the tabs it is alone in go with it.
    assert!(dock_at(&mut tree, own, page, Marker::Top));
    assert_eq!(tabs_of(&tree, Pane::Properties), own);
    let col = tree.tiles.parent_of(page).unwrap();
    let Some(Tile::Container(Container::Linear(l))) = tree.tiles.get(col) else { panic!("a column") };
    assert_eq!((l.dir, l.children.iter().position(|c| *c == own)), (LinearDir::Vertical, Some(0)));

    tree.simplify(&egui_tiles::SimplificationOptions { all_panes_must_have_tabs: true, ..Default::default() });
    let all = panes(&tree);
    assert!(all.iter().all(|p| all.iter().filter(|q| *q == p).count() == 1), "every pane once");
    assert!(from_json(&to_json(&tree)).is_some());
}

#[test]
fn a_pane_does_not_dock_on_itself() {
    let mut tree = default_tree();
    let props = find(&tree, Pane::Properties).unwrap();
    let own = tabs_of(&tree, Pane::Properties);
    assert!(!dock_at(&mut tree, props, own, Marker::Left), "alone in these tabs");
    assert!(!dock_at(&mut tree, own, own, Marker::Center));
    let row = tree.tiles.parent_of(own).unwrap();
    assert!(!dock_at(&mut tree, row, own, Marker::Left), "tabs inside the dragged tile");
    let page = find(&tree, Pane::Page).unwrap();
    assert!(!dock_at(&mut tree, props, page, Marker::Left), "a pane, not tabs");
    assert_eq!(tabs_of(&tree, Pane::Properties), own, "unchanged");

    // A tab of a group docks beside its own group.
    let nav = tabs_of(&tree, NAVIGATORS[1]);
    let devices = find(&tree, NAVIGATORS[1]).unwrap();
    assert!(dock_at(&mut tree, devices, nav, Marker::Bottom));
    assert_ne!(tabs_of(&tree, NAVIGATORS[1]), nav);
    assert_eq!(tabs_of(&tree, NAVIGATORS[0]), nav);
}

/// Lays a tree out as the editor does, without its panes.
struct Plain;

impl egui_tiles::Behavior<Pane> for Plain {
    fn pane_ui(&mut self, _ui: &mut egui::Ui, _tile: TileId, _pane: &mut Pane) -> egui_tiles::UiResponse {
        egui_tiles::UiResponse::None
    }

    fn tab_title_for_pane(&mut self, _pane: &Pane) -> egui::WidgetText {
        "pane".into()
    }

    /// As the editor: every pane in tabs.
    fn simplification_options(&self) -> egui_tiles::SimplificationOptions {
        egui_tiles::SimplificationOptions { all_panes_must_have_tabs: true, ..Default::default() }
    }
}

#[test]
fn the_cross_shows_over_the_innermost_tabs_under_the_pointer() {
    let mut tree = default_tree();
    let ctx = egui::Context::default();
    let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0))), ..Default::default() };
    ctx.run_ui(input, |ui| tree.ui(&mut Plain, ui)).drop_without_applying_deltas();
    let page = tabs_of(&tree, Pane::Page);
    let props = find(&tree, Pane::Properties).unwrap();
    let rect = tree.tiles.rect(page).unwrap();
    assert_eq!(drop_target(&tree, props, rect.center()), Some(page));
    let own = tabs_of(&tree, Pane::Properties);
    let at = tree.tiles.rect(own).unwrap().center();
    assert_eq!(drop_target(&tree, props, at), None, "its own tabs, alone there");
    let page_tile = find(&tree, Pane::Page).unwrap();
    assert_eq!(drop_target(&tree, page_tile, at), Some(own), "another pane over them");
    assert_eq!(drop_target(&tree, props, egui::pos2(-10.0, -10.0)), None, "outside");
}

#[test]
fn full_page_editors_open_docked_and_auto_hide_side_panels() {
    for tool in [ToolPane::SymbolEditor, ToolPane::Forms, ToolPane::ReportDesigner] {
        assert!(tool.is_full_page_editor() && !tool.floats(), "{tool:?} opens docked");
    }
    for tool in [ToolPane::Reports, ToolPane::Tables, ToolPane::DataPortal] {
        assert!(!tool.floats(), "{tool:?} opens docked");
    }
    let mut tree = default_tree();
    let mut sides = SidePanels::default();
    let prefs = PanelAutoHide::default();
    let editor = Pane::Tool(ToolPane::SymbolEditor);

    // Initially schematic side panels and bottom panel are visible.
    assert!(sides.is_edge_visible(&tree, Edge::Left));
    assert!(sides.is_edge_visible(&tree, Edge::Right));
    assert!(sides.is_edge_visible(&tree, Edge::Bottom));

    // Opening Symbol editor hides both left and right side panels while keeping exact tree shares.
    show(&mut tree, editor);
    assert!(sides.sync(&mut tree, &prefs));
    assert!(visible(&tree).contains(&editor));
    assert!(!visible(&tree).contains(&Pane::Navigator(LeftTab::Pages)));
    assert!(!visible(&tree).contains(&Pane::Library));
    assert!(!visible(&tree).contains(&Pane::Properties));
    assert!(sides.is_edge_visible(&tree, Edge::Bottom), "bottom panel stays visible");

    // Persisting a layout while in full-page mode never saves side panels as invisible.
    let reloaded = from_json(&to_json(&tree)).unwrap();
    assert!(visible(&reloaded).contains(&Pane::Navigator(LeftTab::Pages)));
    assert!(visible(&reloaded).contains(&Pane::Properties));

    // Explicitly showing a side pane while in full-page mode reveals it without fighting back.
    show(&mut tree, Pane::Properties);
    sides.reveal_pane(&mut tree, Pane::Properties);
    assert!(visible(&tree).contains(&Pane::Properties));
    assert!(!sides.sync(&mut tree, &prefs));
    assert!(visible(&tree).contains(&Pane::Properties));

    // Switching back to the schematic page restores all remaining hidden side panels.
    show(&mut tree, Pane::Page);
    assert!(sides.sync(&mut tree, &prefs));
    assert!(visible(&tree).contains(&Pane::Navigator(LeftTab::Pages)));
    assert!(visible(&tree).contains(&Pane::Library));
    assert!(visible(&tree).contains(&Pane::Properties));
}

#[test]
fn non_canvas_docked_documents_auto_hide_right_panel_only() {
    let mut tree = default_tree();
    let mut sides = SidePanels::default();
    let prefs = PanelAutoHide::default();
    let reports = Pane::Tool(ToolPane::Reports);

    assert!(Pane::Page.uses_right_panel());
    assert!(Pane::LayoutView.uses_right_panel());
    assert!(reports.uses_left_panel() && !reports.uses_right_panel());
    assert!(Pane::Tool(ToolPane::ReportDesigner).uses_left_panel() && !Pane::Tool(ToolPane::ReportDesigner).uses_right_panel());
    assert!(!Pane::Tool(ToolPane::Tables).uses_left_panel() && !Pane::Tool(ToolPane::Tables).uses_right_panel());
    assert!(!Pane::Tool(ToolPane::DataPortal).uses_left_panel() && !Pane::Tool(ToolPane::DataPortal).uses_right_panel());
    assert!(Pane::Tool(ToolPane::Start).uses_left_panel() && !Pane::Tool(ToolPane::Start).uses_right_panel());

    // Opening docked Reports hides the right side panel while keeping the left navigators visible.
    show(&mut tree, reports);
    assert!(sides.sync(&mut tree, &prefs));
    assert!(visible(&tree).contains(&reports));
    assert!(visible(&tree).contains(&Pane::Navigator(LeftTab::Pages)));
    assert!(!visible(&tree).contains(&Pane::Library));
    assert!(!visible(&tree).contains(&Pane::Properties));

    // Toggling the right panel manually overrides auto-hide for this visit; toggling again returns to hidden.
    assert!(sides.toggle(&mut tree, Edge::Right));
    assert!(sides.is_edge_visible(&tree, Edge::Right));
    assert!(!sides.sync(&mut tree, &prefs));
    assert!(sides.toggle(&mut tree, Edge::Right));
    assert!(!sides.is_edge_visible(&tree, Edge::Right));
    assert!(!sides.is_manually_hidden(Edge::Right), "ending an auto-hide override does not pin it hidden on Page");

    // Returning to Page restores the right side panel automatically.
    show(&mut tree, Pane::Page);
    assert!(sides.sync(&mut tree, &prefs));
    assert!(visible(&tree).contains(&Pane::Library));
    assert!(visible(&tree).contains(&Pane::Properties));
}

#[test]
fn manual_side_panel_toggles_persist_across_document_switches_and_placement_remembers_user_override() {
    let mut tree = default_tree();
    let mut sides = SidePanels::default();
    let mut prefs = PanelAutoHide::default();

    // Manually hiding Left and Bottom on Page persists across visiting SymbolEditor and returning.
    assert!(sides.toggle(&mut tree, Edge::Left));
    assert!(sides.toggle(&mut tree, Edge::Bottom));
    assert!(!sides.is_edge_visible(&tree, Edge::Left));
    assert!(!sides.is_edge_visible(&tree, Edge::Bottom));
    show(&mut tree, Pane::Tool(ToolPane::SymbolEditor));
    sides.sync(&mut tree, &prefs);
    show(&mut tree, Pane::Page);
    sides.sync(&mut tree, &prefs);
    assert!(!sides.is_edge_visible(&tree, Edge::Left), "manual hide stays hidden on return");
    assert!(!sides.is_edge_visible(&tree, Edge::Bottom));
    assert!(sides.is_edge_visible(&tree, Edge::Right));

    // Toggling them back on restores visibility.
    assert!(sides.toggle(&mut tree, Edge::Left));
    assert!(sides.toggle(&mut tree, Edge::Bottom));
    assert!(sides.is_edge_visible(&tree, Edge::Left));
    assert!(sides.is_edge_visible(&tree, Edge::Bottom));

    // Full-page editors default to docked, while Placement persists a user float preference.
    let mut placement = Placement::default();
    let sym = Pane::Tool(ToolPane::SymbolEditor);
    assert!(!placement.floats(sym));
    placement.set(sym, true);
    let stored: Placement = serde_json::from_str(&serde_json::to_string(&placement).unwrap()).unwrap();
    assert!(stored.floats(sym));

    // Per-pane auto-hide overrides persist and clear when set back to default.
    let reports = Pane::Tool(ToolPane::Reports);
    assert!(!prefs.hides(reports, Edge::Left) && prefs.hides(reports, Edge::Right));
    prefs.set(reports, Edge::Left, true);
    prefs.set(reports, Edge::Right, false);
    let stored_prefs: PanelAutoHide = serde_json::from_str(&serde_json::to_string(&prefs).unwrap()).unwrap();
    assert!(stored_prefs.hides(reports, Edge::Left) && !stored_prefs.hides(reports, Edge::Right));
    show(&mut tree, reports);
    assert!(sides.sync(&mut tree, &stored_prefs));
    assert!(!sides.is_edge_visible(&tree, Edge::Left));
    assert!(sides.is_edge_visible(&tree, Edge::Right));
    prefs.set(reports, Edge::Left, false);
    prefs.set(reports, Edge::Right, true);
    assert_eq!(prefs, PanelAutoHide::default(), "back to defaults, nothing remembered");
}
