use super::super::testkit;
use super::*;
use openecraft_api::Plugins;
use openecraft_core::model::{Page, PageKind, TextItem};

struct Kit {
    ctx: egui::Context,
    session: Session,
    st: PagePreviewUi,
    marks: PageMarks,
}

impl Kit {
    /// `n` pages with the ids from 1, analysed as the window has them.
    fn new(n: u64) -> Kit {
        let pages = (1..=n).map(|n| Page::new(n, &n.to_string(), &format!("Sheet {n};"), PageKind::Schematic)).collect::<Vec<_>>().into();
        let mut kit = Kit { ctx: egui::Context::default(), session: Session::new(Project { pages, ..Default::default() }, None), st: PagePreviewUi::default(), marks: PageMarks::default() };
        kit.refresh();
        kit
    }

    fn refresh(&mut self) {
        let plugins = Plugins::new(Vec::<String>::new());
        self.session.wait_opened(&plugins);
        self.session.refresh(&plugins, false);
    }

    /// One frame: the texts drawn.
    fn frame(&mut self) -> Vec<String> {
        let Kit { ctx, session, st, marks, .. } = self;
        testkit::frame(ctx, Vec::new(), &mut |ui| page_preview_pane(session, st, marks, 1, ui)).1.into_iter().map(|t| t.0).collect()
    }

    fn click(&mut self, text: &str, modifiers: egui::Modifiers) -> PageAction {
        let Kit { ctx, session, st, marks, .. } = self;
        testkit::click(ctx, text, modifiers, &mut |ui| page_preview_pane(session, st, marks, 1, ui))
    }

    /// Frames until every picture on screen is of the project as it is now.
    fn drawn(&mut self) {
        for _ in 0..2000 {
            self.refresh();
            self.frame();
            let now = (self.session.prj.generation(), self.session.analysis.id);
            let done = |s: &State| (s.of.0, s.of.1) == now && s.source.is_none() && self.st.pictures.values().all(|p| p.of == s.of);
            if self.session.analysis_current() && self.st.job.is_none() && self.st.state.as_ref().is_some_and(done) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the pictures are not drawn");
    }

    fn drawing(&self, page: u64) -> u64 {
        self.st.pictures[&page].drawing.expect("a picture")
    }
}

#[test]
fn the_tiles_are_the_pages_marked_and_stay_when_one_is_opened() {
    let mut kit = Kit::new(5);
    assert!(!kit.frame().iter().any(|t| t.contains("Sheet")), "nothing is marked");
    kit.marks.follow(1);
    kit.marks.click(3, 1, 1, &[0, 1, 2, 3, 4], true, false);
    let texts = kit.frame();
    let shown = |n: usize| texts.iter().any(|t| t.contains(&format!("Sheet {n};")));
    assert_eq!([1, 2, 3, 4, 5].map(shown), [false, true, false, true, false]);
    assert_eq!(kit.st.pages, [2, 4]);
    kit.marks = PageMarks::default();
    kit.frame();
    assert_eq!(kit.st.pages, [2, 4], "opening a page forgets the marks, not the tiles");
    kit.st.show(vec![5, 1, 99], &kit.marks);
    let texts = kit.frame();
    assert_eq!(texts.iter().filter(|t| t.contains("Sheet")).count(), 2, "a page that is gone has no tile");
}

#[test]
fn a_click_marks_a_page_and_a_double_click_opens_it() {
    let mut kit = Kit::new(4);
    kit.st.show(vec![1, 2, 3, 4], &kit.marks);
    assert!(matches!(kit.click("Sheet 3;", egui::Modifiers::NONE), PageAction::None));
    assert_eq!(kit.marks.marked().collect::<Vec<_>>(), [2]);
    kit.click("Sheet 1;", egui::Modifiers::COMMAND);
    assert_eq!(kit.marks.marked().collect::<Vec<_>>(), [0, 2]);
    kit.click("Sheet 4;", egui::Modifiers::NONE);
    kit.click("Sheet 2;", egui::Modifiers::SHIFT);
    assert_eq!(kit.marks.marked().collect::<Vec<_>>(), [1, 2, 3]);
    assert_eq!(kit.st.pages, [1, 2, 3, 4], "the tiles stay");

    let Kit { ctx, session, st, marks, .. } = &mut kit;
    let mut frame = |events| testkit::frame(ctx, events, &mut |ui| page_preview_pane(session, st, marks, 1, ui));
    let pos = frame(Vec::new()).1.iter().find(|t| t.0.contains("Sheet 2;")).unwrap().1.center();
    frame(vec![egui::Event::PointerMoved(pos)]);
    let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    let action = frame(vec![button(true), button(false), button(true), button(false)]).0;
    assert!(matches!(action, PageAction::Goto(1)));
}

/// 1,000 pages selected: only the tiles on screen get pictures.
#[test]
fn pictures_are_drawn_for_the_tiles_on_screen_only() {
    let mut kit = Kit::new(1000);
    kit.st.show((1..=1000).collect(), &kit.marks);
    kit.drawn();
    assert!((3..40).contains(&kit.st.pictures.len()), "{} pictures", kit.st.pictures.len());
    assert!(kit.st.pictures.values().all(|p| p.image.is_ok()));
    assert!(!kit.st.pictures.contains_key(&1000));
}

#[test]
fn a_picture_is_kept_until_its_page_draws_something_else() {
    let mut kit = Kit::new(2);
    kit.st.show(vec![1, 2], &kit.marks);
    kit.drawn();
    let (drawings, textures) = ([1, 2].map(|p| kit.drawing(p)), |kit: &Kit| [1, 2].map(|p| kit.st.pictures[&p].image.as_ref().unwrap().id()));
    let before = textures(&kit);
    kit.session.prj.test_edit().pages[1].texts.push(TextItem { id: 900, text: "New".into(), pos: openecraft_core::geom::p(100.0, 100.0), ..Default::default() });
    // The pane waits for the end of a step.
    kit.session.commit(true);
    kit.drawn();
    let after = textures(&kit);
    assert_eq!((kit.drawing(1), after[0]), (drawings[0], before[0]), "the page that did not change keeps its picture");
    assert!(kit.drawing(2) != drawings[1] && after[1] != before[1]);
}
