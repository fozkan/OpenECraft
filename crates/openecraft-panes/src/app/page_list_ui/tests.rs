use super::super::testkit;
use super::*;
use openecraft_core::model::{Page, PageKind};

/// The list of a project in a pane of its own.
struct Kit {
    ctx: egui::Context,
    plugins: Plugins,
    session: Session,
    def: ViewDef,
    marks: PageMarks,
    list: PageListUi,
    env: PagesEnv<'static>,
}

impl Kit {
    fn new(prj: Project) -> Kit {
        Kit {
            ctx: egui::Context::default(),
            plugins: Plugins::new(Vec::<String>::new()),
            session: Session::new(prj, None),
            def: openecraft_view::shipped().into_iter().find(|v| v.name == "page_list").unwrap(),
            marks: PageMarks::default(),
            list: PageListUi::default(),
            env: PagesEnv { area: None, filter: None, scroll: false, limits: Default::default(), view_only: false, copy_targets: Vec::new(), can_paste: false, hide_switched_off: false, stamp: 0 },
        }
    }

    /// One frame: what the pane asks for and the texts drawn.
    fn frame(&mut self, events: Vec<egui::Event>) -> (PagesOut, Vec<(String, egui::Rect)>) {
        let Kit { ctx, plugins, session, def, marks, list, env } = self;
        testkit::frame(ctx, events, &mut |ui| page_list_pane(session, plugins, def.clone(), marks, list, env, ui))
    }

    /// Clicks the text `text` `times` times within one frame: what the pane asks for then.
    fn press(&mut self, text: &str, times: usize, modifiers: egui::Modifiers) -> PagesOut {
        self.frame(Vec::new());
        let (_, texts) = self.frame(Vec::new());
        let pos = texts.iter().find(|(t, _)| t == text).unwrap_or_else(|| panic!("no {text}")).1.center();
        self.frame(vec![egui::Event::PointerMoved(pos), egui::Event::ModifiersChanged(modifiers)]);
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers };
        self.frame((0..times).flat_map(|_| [button(true), button(false)]).collect()).0
    }

    fn key(&mut self, key: egui::Key) -> PagesOut {
        self.frame(vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE }]).0
    }

    /// The descriptions of the pages in the rows drawn.
    fn sheets(&mut self) -> Vec<String> {
        self.frame(Vec::new());
        self.frame(Vec::new()).1.into_iter().map(|t| t.0).filter(|t| t.starts_with("Sheet")).collect()
    }

    fn description(&self, i: usize) -> &str {
        &self.session.prj.pages[i].description
    }
}

/// Four pages, each with a room of a property the user defined.
fn project() -> Project {
    let pages = (1..=4).map(|n| Page::new(n, &n.to_string(), &format!("Sheet {n}"), PageKind::Schematic)).collect::<Vec<_>>().into();
    let mut prj = Project { pages, ..Default::default() };
    properties::define(&mut prj, PropDef { key: "user.room".into(), name: "Room".into(), class: ObjectClass::Page, ..Default::default() }).unwrap();
    for (page, room) in [(1, "R10"), (2, "R9"), (3, "R2"), (4, "R1")] {
        properties::set(&mut prj, &Object::Page(page), "user.room", room).unwrap();
    }
    prj
}

#[test]
fn the_list_shows_any_property_of_a_page_and_sorts_by_it() {
    let mut prj = project();
    let def = ViewDef { name: "rooms".into(), root: openecraft_core::forms::ReportRoot::Page, columns: vec![ReportColumn { format: "user.room".into(), ..Default::default() }], ..Default::default() };
    prj.forms.view_defs.push(def.clone());
    let mut kit = Kit { def, ..Kit::new(prj) };
    let texts: Vec<String> = kit.frame(Vec::new()).1.into_iter().map(|t| t.0).collect();
    for text in ["Room", "R10", "R9", "R2", "R1"] {
        assert!(texts.iter().any(|t| t == text), "{text} is not among {texts:?}");
    }
    let prj: &Project = &kit.session.prj;
    let mut sorted = |descending| kit.list.ordered(prj, &kit.def, vec![0, 1, 2, 3], Some(Sort { column: 1, descending }));
    assert_eq!(sorted(false), [3, 2, 1, 0], "numbers in texts count as numbers");
    assert_eq!(sorted(true), [0, 1, 2, 3]);
}

/// A list of many pages reads the cells on screen, and those once.
#[test]
fn the_cells_are_read_for_the_rows_on_screen_until_the_project_changes() {
    let mut kit = Kit::new(openecraft_core::sample::bench_project(300, 1));
    let read = || READ.with(|n| n.get());
    let columns = kit.def.columns.len();
    kit.frame(Vec::new());
    kit.frame(Vec::new());
    let first = read();
    assert!((1..columns * 60).contains(&first), "{first} cells read");
    kit.frame(Vec::new());
    assert_eq!(read(), first, "kept");
    let page = kit.session.prj.pages[0].id;
    set_cell(&mut kit.session, page, "page.description", "Changed").unwrap();
    let (_, texts) = kit.frame(Vec::new());
    assert!(texts.iter().any(|t| t.0 == "Changed"));
    assert!((1..columns * 60).contains(&(read() - first)));
}

#[test]
fn a_click_opens_the_page_and_ctrl_marks_it_as_in_the_tree() {
    let mut kit = Kit::new(project());
    assert!(matches!(kit.press("Sheet 3", 1, egui::Modifiers::COMMAND).action, PageAction::Mark(2, false)));
    assert!(kit.marks.is_marked(2) && !kit.marks.is_marked(1));
    assert!(matches!(kit.press("Sheet 3", 1, egui::Modifiers::NONE).action, PageAction::Goto(2)));
    assert!(!kit.marks.is_marked(2));
}

#[test]
fn a_description_typed_into_its_cell_is_one_undo_step() {
    let mut kit = Kit::new(project());
    let rev = kit.session.history.rev;
    kit.press("Sheet 3", 2, egui::Modifiers::NONE);
    kit.frame(Vec::new());
    kit.frame(vec![egui::Event::Text("!".into())]);
    kit.frame(vec![egui::Event::Text("?".into())]);
    assert_eq!((kit.description(2), kit.session.history.rev), ("Sheet 3", rev), "changed when the field is left");
    assert!(kit.key(egui::Key::Enter).error.is_none());
    assert_eq!((kit.description(2), kit.session.history.rev), ("Sheet 3!?", rev + 1));
    kit.session.undo();
    assert_eq!(kit.description(2), "Sheet 3");

    kit.press("Sheet 2", 2, egui::Modifiers::NONE);
    kit.frame(Vec::new());
    kit.frame(vec![egui::Event::Text("!".into())]);
    kit.key(egui::Key::Escape);
    kit.frame(Vec::new());
    assert!(kit.list.edit.is_none());
    assert_eq!(kit.description(1), "Sheet 2", "Esc gives up");
}

#[test]
fn released_pages_and_projects_only_viewed_are_not_edited() {
    let mut prj = project();
    prj.pages[2].locked = true;
    let mut kit = Kit::new(prj);
    let rev = kit.session.history.rev;
    assert!(set_cell(&mut kit.session, 3, "page.description", "New").is_err());
    assert!(set_cell(&mut kit.session, 3, "page.function", "M1").is_err());
    assert!(matches!(kit.press("Sheet 3", 2, egui::Modifiers::NONE).action, PageAction::Properties(2)));
    assert!(kit.list.edit.is_none());
    kit.env.view_only = true;
    assert!(matches!(kit.press("Sheet 2", 2, egui::Modifiers::NONE).action, PageAction::Properties(1)));
    assert!(kit.list.edit.is_none());
    assert_eq!(kit.session.history.rev, rev);
}

#[test]
fn a_cell_changes_the_structure_and_the_properties_of_the_user() {
    let mut kit = Kit::new(project());
    let rev = kit.session.history.rev;
    set_cell(&mut kit.session, 2, "page.function", "M1").unwrap();
    set_cell(&mut kit.session, 2, "user.room", "R7").unwrap();
    assert_eq!(kit.session.history.rev, rev + 2);
    assert_eq!(kit.session.prj.pages[1].function, "M1");
    assert_eq!(properties::get(&kit.session.prj, &Object::Page(2), "user.room"), "R7");
    kit.session.undo();
    kit.session.undo();
    assert_eq!(kit.session.prj.pages[1].function, "");
    assert_eq!(properties::get(&kit.session.prj, &Object::Page(2), "user.room"), "R9");
    assert!(set_cell(&mut kit.session, 2, "page.name", "").is_err(), "a page keeps a number");
    set_cell(&mut kit.session, 99, "page.description", "gone").unwrap();
}

#[test]
fn only_properties_a_page_can_change_are_edited() {
    let prj = project();
    for key in ["page.name", "page.description", "page.function", "page.note", "page.supplementary[3]", "user.room"] {
        assert!(editable(&prj, key).is_some(), "{key}");
    }
    for key in ["page.type", "page.released", "page.designation", "device.tag", "page.name & \"x\"", ""] {
        assert!(editable(&prj, key).is_none(), "{key}");
    }
}

#[test]
fn a_list_opened_for_some_pages_shows_only_these_until_all_are_asked_for() {
    let mut kit = Kit::new(project());
    kit.list.list_only(Some([2, 4].into()));
    assert_eq!(kit.sheets(), ["Sheet 2", "Sheet 4"], "not the page open either");
    kit.env.filter = Some(std::sync::Arc::new([1, 4].into()));
    assert_eq!(kit.sheets(), ["Sheet 4"], "the page filter still counts");
    kit.env.filter = None;
    kit.press("Show all pages", 1, egui::Modifiers::NONE);
    assert!(kit.list.only().is_none());
    assert_eq!(kit.sheets(), ["Sheet 1", "Sheet 2", "Sheet 3", "Sheet 4"]);
}

#[test]
fn the_page_filter_limits_the_list_to_its_pages_and_the_one_open() {
    let mut kit = Kit::new(project());
    assert_eq!(kit.sheets(), ["Sheet 1", "Sheet 2", "Sheet 3", "Sheet 4"]);
    kit.env.filter = Some(std::sync::Arc::new([2, 4].into()));
    assert_eq!(kit.sheets(), ["Sheet 1", "Sheet 2", "Sheet 4"]);
    kit.session.page = 3;
    assert_eq!(kit.sheets(), ["Sheet 2", "Sheet 4"]);
}
