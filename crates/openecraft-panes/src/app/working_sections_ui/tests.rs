use super::*;
use openecraft_core::sample::demo_project;

/// The pane, drawn and clicked.
struct Pane {
    ctx: egui::Context,
    s: Session,
    st: WorkingSectionsUi,
    plugins: Plugins,
    view_only: bool,
    now: f64,
}

fn find_text(shape: &egui::Shape, text: &str, at: &mut Vec<egui::Pos2>) {
    match shape {
        egui::Shape::Text(t) if t.galley.text() == text => at.push(t.pos + t.galley.rect.center().to_vec2()),
        egui::Shape::Vec(v) => v.iter().for_each(|s| find_text(s, text, at)),
        _ => {}
    }
}

impl Pane {
    fn new() -> Pane {
        Pane { ctx: egui::Context::default(), s: Session::new(demo_project(), None), st: Default::default(), plugins: Plugins::new(Vec::<String>::new()), view_only: false, now: 0.0 }
    }

    /// Draws a frame and gives where `text` is shown.
    fn frame(&mut self, events: Vec<egui::Event>, text: &str) -> Vec<egui::Pos2> {
        self.now += 0.01;
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000., 700.))), time: Some(self.now), events, ..Default::default() };
        let mut full = self.ctx.clone().run_ui(input, |ui| working_sections_pane(&mut self.s, &mut self.st, &self.plugins, 0, self.view_only, ui));
        let mut at = Vec::new();
        full.shapes.iter().for_each(|c| find_text(&c.shape, text, &mut at));
        full.textures_delta.clear();
        at
    }

    /// Draws until both lists are those of the project and the draft.
    fn settle(&mut self) {
        for _ in 0..2000 {
            self.frame(Vec::new(), "");
            let edit = &self.st.edits[&0];
            let made = |made: Option<&Of>, wanted: Option<&(Of, f64)>| made.is_some() && made == wanted.map(|(of, _)| of);
            if made(edit.sections.made.as_ref().map(|m| &m.0), edit.sections.wanted.as_ref()) && made(edit.preview.made.as_ref().map(|m| &m.0), edit.preview.wanted.as_ref()) {
                return;
            }
            self.now += PAUSE;
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("the lists were not made");
    }

    /// Clicks the first `text` of the pane.
    fn click(&mut self, text: &str) {
        self.settle();
        let pos = *self.frame(Vec::new(), text).first().unwrap_or_else(|| panic!("{text} is in the pane"));
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        self.frame(vec![egui::Event::PointerMoved(pos), button(true)], text);
        self.frame(vec![button(false)], text);
    }

    fn edit(&mut self) -> &mut Edit {
        self.st.edit_of(0, &self.s.prj)
    }

    /// Saves a new section in the pane.
    fn add(&mut self, name: &str, root: ReportRoot, filter: &str) {
        self.click("New");
        let draft = ViewDef { name: name.into(), root, filter: filter.into(), working_section: true, ..Default::default() };
        self.edit().draft = draft;
        self.click("Save");
        assert_eq!(self.edit().error, None);
    }

    fn listed(&mut self) -> Value {
        self.settle();
        self.edit().sections.result().unwrap().clone().unwrap()
    }

    fn steps(&mut self) -> usize {
        let mut steps = 0;
        while self.s.can_undo() {
            self.s.undo();
            steps += 1;
        }
        steps
    }
}

#[test]
fn a_section_is_made_changed_and_deleted_as_one_undo_step_each() {
    let mut p = Pane::new();
    p.add("contactor", ReportRoot::Device, "device.tag = \"-K1\"");
    assert_eq!(find(&p.s.prj, "contactor").unwrap().root, ReportRoot::Device);
    p.edit().draft.title = "Contactor".into();
    p.click("Save");
    assert_eq!(find(&p.s.prj, "contactor").unwrap().title, "Contactor");
    p.click("Delete");
    assert!(all(&p.s.prj).next().is_none());
    p.s.undo();
    assert_eq!(find(&p.s.prj, "contactor").unwrap().title, "Contactor");
    p.s.undo();
    assert_eq!(find(&p.s.prj, "contactor").unwrap().title, "");
    p.s.undo();
    assert!(all(&p.s.prj).next().is_none() && !p.s.can_undo());
}

#[test]
fn the_table_shows_the_objects_and_overlaps_and_the_preview_the_objects_of_the_one_picked() {
    let mut p = Pane::new();
    let pages = p.s.prj.pages.len();
    let first = p.s.prj.pages[0].name.clone();
    p.add("every_page", ReportRoot::Page, "");
    p.add("first_page", ReportRoot::Page, &format!("page.name = \"{first}\""));
    let all = p.listed();
    assert_eq!((&all[0]["count"], &all[1]["count"]), (&json!(pages), &json!(1)));
    assert!(!p.frame(Vec::new(), "every_page (1)").is_empty() && !p.frame(Vec::new(), "first_page (1)").is_empty(), "{all}");
    assert_eq!(p.edit().preview.result().unwrap(), &Ok(vec![first]));
    p.click("every_page");
    p.settle();
    assert_eq!(p.edit().from, "every_page");
    assert_eq!(p.edit().preview.result().unwrap().as_ref().unwrap().len(), pages);
}

#[test]
fn a_filter_that_fails_is_told_in_the_preview_and_one_that_does_not_parse_is_not_saved() {
    let mut p = Pane::new();
    p.settle();
    p.edit().draft.filter = "page.name &".into();
    p.settle();
    let told = p.edit().preview.result().unwrap().clone().unwrap_err();
    assert!(!p.frame(Vec::new(), &told).is_empty(), "{told}");
    p.click("Save");
    assert_eq!(p.edit().error, Some(told));
    assert!(all(&p.s.prj).next().is_none() && !p.s.can_undo());
    // One that fails at an object is stored (it depends on the data) and told in the table too.
    p.edit().draft.filter = "1 / 0".into();
    p.click("Save");
    let all = p.listed();
    let told = p.edit().preview.result().unwrap().clone().unwrap_err();
    assert!(told.starts_with("The filter of the working section section_1 fails at Page"), "{told}");
    assert_eq!(all[0]["error"], json!(told));
}

#[test]
fn nothing_is_evaluated_again_until_the_project_or_the_filter_changes() {
    let mut p = Pane::new();
    p.settle();
    let idle = |p: &mut Pane| {
        p.now += 1.0;
        p.frame(Vec::new(), "");
        let edit = p.edit();
        (edit.sections.job.is_none(), edit.preview.job.is_none())
    };
    assert_eq!(idle(&mut p), (true, true));
    p.edit().draft.title = "Other".into();
    assert_eq!(idle(&mut p), (true, true), "the title selects nothing");
    p.edit().draft.filter = "false".into();
    p.frame(Vec::new(), "");
    assert_eq!(idle(&mut p), (true, false), "the filter is only the preview's");
    p.settle();
    run_named(&mut p.s, &p.plugins, "define_working_section", json!({ "name": "by_command" })).unwrap();
    p.frame(Vec::new(), "");
    assert_eq!(idle(&mut p), (false, false));
}

#[test]
fn a_draft_with_changes_is_kept_when_the_project_changes_and_asked_about() {
    let mut p = Pane::new();
    p.add("mine", ReportRoot::Page, "");
    let define = |p: &mut Pane, title: &str| run_named(&mut p.s, &p.plugins, "define_working_section", json!({ "name": "mine", "title": title })).unwrap();
    define(&mut p, "Elsewhere");
    p.settle();
    assert_eq!(p.edit().draft.title, "Elsewhere", "without changes it follows the project");
    p.edit().draft.title = "Here".into();
    define(&mut p, "Again");
    p.settle();
    assert!(p.edit().outside && p.edit().draft.title == "Here");
    p.click("New");
    assert!(p.edit().ask.as_deref() == Some("") && p.edit().from == "mine");
    p.click("Discard");
    assert!(p.edit().from.is_empty() && p.edit().draft.name == "section_1");
    // A new one does not replace the one of its name.
    p.edit().draft.name = "mine".into();
    p.click("Save");
    assert_eq!(p.edit().error.as_deref(), Some("There is already a working section named mine"));
    assert_eq!(find(&p.s.prj, "mine").unwrap().title, "Again");
}

#[test]
fn a_new_section_undone_is_kept_as_a_draft_and_redone() {
    let mut p = Pane::new();
    p.add("mine", ReportRoot::Page, "false");
    p.s.undo();
    p.settle();
    assert!(p.edit().from.is_empty() && p.edit().changed() && p.edit().draft.filter == "false");
    p.s.redo();
    p.settle();
    assert!(p.edit().from == "mine" && !p.edit().changed());
}

#[test]
fn a_project_only_viewed_is_not_changed() {
    let mut p = Pane::new();
    p.add("mine", ReportRoot::Page, "");
    p.view_only = true;
    p.edit().draft.title = "Other".into();
    for button in ["Save", "Delete", "New"] {
        p.click(button);
    }
    assert!(p.edit().from == "mine" && find(&p.s.prj, "mine").unwrap().title.is_empty());
    assert_eq!(p.steps(), 1);
}
