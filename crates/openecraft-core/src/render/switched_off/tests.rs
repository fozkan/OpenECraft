use super::*;
use crate::geom::{p, P};
use crate::model::{PageKind, SymbolInst, TextItem};
use crate::render::{draw_page, Anchor, Ink, VAnchor};
use crate::{analysis::Analysis, options};

/// The texts drawn.
#[derive(Default)]
struct Texts(Vec<String>);

impl Draw for Texts {
    fn line(&mut self, _: P, _: P, _: f32, _: Ink, _: bool) {}
    fn poly(&mut self, _: &[P], _: bool, _: f32, _: Ink, _: bool) {}
    fn circle(&mut self, _: P, _: f32, _: f32, _: Ink, _: bool) {}
    fn text(&mut self, _: P, text: &str, _: f32, _: Anchor, _: VAnchor, _: Ink) {
        self.0.push(text.into());
    }
}

/// A page with two motors in a structure box and a text; `-M2` and the text belong to the option.
fn project(active: bool) -> Project {
    let mut prj = Project::new_default();
    prj.pages.truncate(1);
    prj.pages[0].kind = PageKind::Schematic;
    let ids: Vec<u64> = (0..3).map(|_| prj.new_id()).collect();
    let motor = |id, tag: &str, x| SymbolInst { id, sym: "motor3_6".into(), tag: tag.into(), pos: p(x, 100.0), ..Default::default() };
    let id = prj.new_id();
    prj.pages[0].structure_boxes = vec![crate::model::structure::StructureBox { id, a: p(10.0, 10.0), b: p(210.0, 210.0), structure: crate::structure::Dt::parse("=A1"), ..Default::default() }];
    prj.pages[0].symbols = vec![motor(ids[0], "=A1-M1", 60.0), motor(ids[1], "=A1-M2", 120.0)];
    prj.pages[0].texts = vec![TextItem { id: ids[2], text: "Heating".into(), pos: p(20.0, 20.0), ..Default::default() }];
    options::define(&mut prj, "Heating", "", "").unwrap();
    options::assign(&mut prj, "Heating", &ids[1..]).unwrap();
    options::set_active(&mut prj, "Heating", active).unwrap();
    prj
}

#[test]
fn switched_off_items_are_drawn_beside_the_page_alone() {
    let prj = project(false);
    let view = SwitchedOff::of(&prj, 0).unwrap();
    let mut beside = Texts::default();
    view.draw(&mut beside);
    assert!(beside.0.iter().any(|t| t.contains("-M2")) && beside.0.iter().any(|t| t == "Heating"), "{:?}", beside.0);
    assert!(!beside.0.iter().any(|t| t.contains("=A1-M2")), "the box says =A1: {:?}", beside.0);
    let ids = |i: usize| prj.switched_off().nth(i).unwrap().id();
    assert!(view.holds(ids(0)) && view.holds(ids(1)) && !view.holds(prj.pages[0].structure_boxes[0].id));
    assert!(!beside.0.iter().any(|t| t.contains("-M1")), "what is in effect is drawn by the page");
    let an = Analysis::build(&prj);
    let mut page = Texts::default();
    draw_page(&mut page, &prj, &an.index, &an, 0, &Opts { screen: true, ..Default::default() });
    assert!(page.0.iter().any(|t| t.contains("-M1")) && !page.0.iter().any(|t| t.contains("-M2") || t == "Heating"), "{:?}", page.0);
}

#[test]
fn a_page_with_all_in_effect_has_none() {
    assert!(SwitchedOff::of(&project(true), 0).is_none());
    assert!(SwitchedOff::of(&project(false), 7).is_none());
}
