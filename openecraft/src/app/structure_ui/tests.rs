use super::*;
// uses of the module
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::model::Project;
use openecraft_core::page_tree::Level;
use openecraft_core::structure::{Dt, PageAspectKind, PageNumbers, WorkArea, PAGE_ASPECTS};

fn project(session: &Session) -> Project {
    Project::clone(&session.prj)
}

/// Runs `f`, checks that it wrote one undo step that takes the project back exactly, and redoes it.
fn one_step<R>(session: &mut Session, f: impl FnOnce(&mut Session) -> R) -> R {
    let before = project(session);
    let rev = session.history.rev;
    let r = f(session);
    let after = project(session);
    assert_ne!(after, before, "the step changed the project");
    assert_eq!(session.history.rev, rev + 1, "one undo step");
    session.undo();
    assert_eq!(project(session), before);
    session.redo();
    assert_eq!(project(session), after);
    r
}

/// The demo with the functions A1 and A2 on its first pages and the document kind EFS on the first, which no page
/// aspect of the structures defines.
fn demo() -> Project {
    let mut prj = openecraft_core::sample::demo_project();
    prj.pages[0].function = "A1".into();
    prj.pages[1].function = "A2".into();
    prj.pages[0].designation.insert("document".into(), "EFS".into());
    prj
}

fn session() -> Session {
    Session::new(demo(), None)
}

fn plugins() -> Plugins {
    Plugins::new(Vec::<String>::new())
}

fn document() -> &'static PageAspectKind {
    &PAGE_ASPECTS[0]
}

fn step(session: &mut Session, step: Step) -> Result<Option<String>, String> {
    structure_step(session, &plugins(), step)
}

#[test]
fn drawing_the_pane_writes_nothing() {
    let ctx = egui::Context::default();
    let mut prj = demo();
    prj.structures.define(Aspect::Function, "A1", "Feed");
    prj.structures.work_areas.push(WorkArea { name: "Cabinet".into(), filter: Dt::default() });
    assert!(prj.structures.page_aspect("document").is_none());
    let mut session = Session::new(prj, None);
    let mut st = StructureUi::default();
    let (before, rev) = (project(&session), session.history.rev);
    for _ in 0..2 {
        ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200., 900.))), ..Default::default() }, |ui| {
            let out = structure_pane(&mut session, &plugins(), &mut st, ui);
            assert!(out.error.is_none() && out.action.is_none());
        })
        .drop_without_applying_deltas();
        session.commit(true);
    }
    assert_eq!(session.history.rev, rev);
    assert_eq!(project(&session), before);
}

#[test]
fn typing_is_one_step_when_it_ends() {
    let mut session = session();
    session.edit_typed(openecraft_core::engine::Origin::Editor, "define_structure", |prj| {
        let mut next = prj.clone();
        next.structures.define(Aspect::Function, "A1", "");
        next.structures.work_areas.push(WorkArea { name: "Cabinet".into(), filter: Dt::default() });
        Ok(openecraft_core::engine::diff(prj, &next))
    })
    .unwrap();
    let (before, rev) = (project(&session), session.history.rev);
    // Keystroke by keystroke, as the frames of the pane give them.
    for text in ["F", "Fe", "Fee", "Feed"] {
        let mut s = session.prj.structures.clone();
        s.segments.iter_mut().find(|e| e.defined && e.identifier == "A1").unwrap().description = text.into();
        *s.work_areas[0].filter.get_mut(Aspect::Function) = format!("A{}", text.len());
        s.page_aspect_mut("document").scheme = text.into();
        open_structures(&mut session, s).unwrap();
    }
    assert_eq!(session.history.rev, rev, "nothing committed while typing");
    assert!(session.commit(true));
    assert_eq!(session.history.rev, rev + 1);
    assert_eq!(session.prj.structures.entry(Aspect::Function, "A1").unwrap().description, "Feed");
    assert_eq!(session.prj.structures.work_areas[0].filter.get(Aspect::Function), "A4");
    session.undo();
    assert_eq!(project(&session), before);
    // Unchanged structures open nothing.
    let same = session.prj.structures.clone();
    open_structures(&mut session, same).unwrap();
    assert!(!session.has_open_ops());
}

#[test]
fn every_click_is_one_step() {
    let mut session = session();
    let kind = document();
    let clicks = vec![
        Step::Define(Aspect::Function, "Z9".into(), "Zone".into()),
        Step::Define(Aspect::Function, "Z9".into(), "Zone 9".into()),
        Step::Remove(Aspect::Function, "Z9".into()),
        Step::Aspects(vec![Aspect::Function, Aspect::Location, Aspect::Product]),
        Step::PageAspect(kind, true),
        Step::DefineCode(kind, "EFS".into(), "Circuit diagrams".into()),
        Step::DefineCode(kind, "EMA".into(), String::new()),
        Step::MoveCode(kind, "EMA".into(), Some("EFS".into())),
        Step::RemoveCode(kind, "EMA".into()),
        Step::PageTree(vec![Level::Aspect(Aspect::Function), Level::Page(kind)]),
        Step::PageNumbers(PageNumbers::PerDesignation),
        Step::AddWorkArea,
        Step::AddWorkArea,
        Step::Letters(letter_codes::builtin().into_iter().next()),
        Step::Letters(None),
        Step::PageAspect(kind, false),
        Step::Template(0),
    ];
    for click in clicks {
        one_step(&mut session, |s| step(s, click)).unwrap();
    }
    let s = &session.prj.structures;
    assert!(s.entry(Aspect::Function, "Z9").is_none());
    assert_eq!(s.work_areas.len(), 2);
    assert_ne!(s.work_areas[0].name, s.work_areas[1].name);
    assert_eq!(s.page_tree, ["function", "document"]);
    assert_eq!(s.page_numbers, PageNumbers::PerDesignation);
    assert!(s.letters.is_none());
}

#[test]
fn a_click_commits_the_typing_before_it_as_a_step_of_its_own() {
    let mut session = session();
    let mut s = session.prj.structures.clone();
    s.page_aspect_mut("document").scheme = "IEC 61355-1".into();
    open_structures(&mut session, s).unwrap();
    let rev = session.history.rev;
    step(&mut session, Step::DefineCode(document(), "EFS".into(), String::new())).unwrap();
    assert_eq!(session.history.rev, rev + 2);
    session.undo();
    assert_eq!(session.prj.structures.page_aspect("document").unwrap().scheme, "IEC 61355-1");
    assert!(session.prj.structures.code("document", "EFS").is_none());
}

#[test]
fn work_areas_sharing_a_name_are_told_apart_by_their_row() {
    let mut prj = demo();
    let area = |f: &str| {
        let mut filter = Dt::default();
        *filter.get_mut(Aspect::Function) = f.into();
        WorkArea { name: "Same".into(), filter }
    };
    prj.structures.work_areas = vec![area("A1"), area("A2")];
    let mut session = Session::new(prj, None);
    one_step(&mut session, |s| step(s, Step::DeleteWorkArea(1, "Same".into()))).unwrap();
    assert_eq!(session.prj.structures.work_areas.iter().map(|w| w.filter.get(Aspect::Function)).collect::<Vec<_>>(), ["A1"]);
    // A row that is gone: the work area of the name.
    one_step(&mut session, |s| step(s, Step::DeleteWorkArea(5, "Same".into()))).unwrap();
    assert!(session.prj.structures.work_areas.is_empty());
}

#[test]
fn renames_are_one_step_and_a_refused_one_changes_nothing() {
    let mut session = session();
    let text = one_step(&mut session, |s| step(s, Step::Rename(Aspect::Function, "A1".into(), "B1".into()))).unwrap();
    assert!(text.is_some());
    assert_eq!(session.prj.pages[0].function, "B1");
    one_step(&mut session, |s| step(s, Step::RenameCode(document(), "EFS".into(), "EFX".into()))).unwrap();
    assert_eq!(document().of(&session.prj.pages[0]), "EFX");
    let (before, rev) = (project(&session), session.history.rev);
    assert!(step(&mut session, Step::RenameCode(document(), "EFX".into(), "E F!".into())).is_err());
    assert_eq!(project(&session), before);
    assert_eq!(session.history.rev, rev);
}

#[test]
fn converting_the_letter_codes_is_one_step() {
    let mut session = session();
    let scheme = letter_codes::builtin().into_iter().find(|s| {
        let mut prj = project(&session);
        prj.structures.letters = Some(letter_codes::stored(s));
        !letter_codes::problems(&prj).is_empty()
    });
    let scheme = scheme.expect("a scheme the demo's tags do not fit");
    step(&mut session, Step::Letters(Some(scheme.clone()))).unwrap();
    let text = one_step(&mut session, |s| step(s, Step::ConvertLetters(scheme))).unwrap();
    assert!(text.is_some());
    assert!(letter_codes::problems(&session.prj).is_empty());
}

#[test]
fn the_commands_of_the_structure_plugin_are_one_step_each() {
    let mut session = session();
    one_step(&mut session, |s| step(s, Step::DefineUsed)).unwrap();
    assert!(session.prj.structures.entry(Aspect::Function, "A1").is_some());
    assert!(session.prj.structures.entry(Aspect::Function, "A2").is_some());
    one_step(&mut session, |s| step(s, Step::Move(Aspect::Function, "A2".into(), Some("A1".into())))).unwrap();
    assert_eq!(session.prj.structures.identifier_order().cmp(Aspect::Function, "A2", "A1"), std::cmp::Ordering::Less);
    step(&mut session, Step::Define(Aspect::Function, "Z9".into(), String::new())).unwrap();
    one_step(&mut session, |s| step(s, Step::RemoveUnused)).unwrap();
    assert!(session.prj.structures.entry(Aspect::Function, "Z9").is_none());
    let class = letter_codes::classes(&session.prj)[0].0.clone();
    one_step(&mut session, |s| step(s, Step::LetterCode(class.clone(), "XY".into()))).unwrap();
    assert_eq!(letter_codes::scheme(&session.prj).unwrap().codes.get(&class).map(String::as_str), Some("XY"));
    // An empty code takes the code away again.
    one_step(&mut session, |s| step(s, Step::LetterCode(class.clone(), String::new()))).unwrap();
    assert!(letter_codes::scheme(&session.prj).is_none_or(|s| !s.codes.contains_key(&class)));
}

#[test]
fn the_commands_with_the_structure_plugin_switched_off_are_refused_and_change_nothing() {
    let mut plugins = plugins();
    plugins.set_enabled("structure", false);
    assert!(plugins.command("tidy_structure").is_none());
    let mut session = session();
    let (before, rev) = (project(&session), session.history.rev);
    let kind = document();
    let clicks = [
        Step::DefineUsed,
        Step::RemoveUnused,
        Step::Move(Aspect::Function, "A2".into(), None),
        Step::LetterCode("relay".into(), "KF".into()),
        Step::Define(Aspect::Function, "Z9".into(), String::new()),
        Step::Remove(Aspect::Function, "A1".into()),
        Step::DefineCode(kind, "EFS".into(), String::new()),
        Step::RemoveCode(kind, "EFS".into()),
        Step::MoveCode(kind, "EMA".into(), Some("EFS".into())),
        Step::Aspects(vec![Aspect::Function]),
        Step::PageAspect(kind, true),
        Step::PageTree(vec![Level::Aspect(Aspect::Function)]),
        Step::PageNumbers(PageNumbers::PerDesignation),
        Step::AddWorkArea,
    ];
    for click in clicks {
        assert!(structure_step(&mut session, &plugins, click).is_err());
    }
    assert_eq!(project(&session), before);
    assert_eq!(session.history.rev, rev);
}

#[test]
fn a_loaded_template_is_one_step() {
    let mut session = session();
    let mut file = openecraft_core::structure::Structures::default();
    file.define(Aspect::Function, "T1", "From the file");
    file.work_areas.push(WorkArea { name: "Loaded".into(), filter: Dt::default() });
    let text = one_step(&mut session, |s| step(s, Step::MergeTemplate(Box::new(file)))).unwrap();
    assert!(text.is_some());
    assert_eq!(session.prj.structures.entry(Aspect::Function, "T1").unwrap().description, "From the file");
    assert!(session.prj.structures.work_area("Loaded").is_some());
}

#[test]
fn switching_a_page_aspect_keeps_the_aspects_and_switching_aspects_keeps_the_page_aspects() {
    let mut session = session();
    let kind = document();
    one_step(&mut session, |s| step(s, Step::PageAspect(kind, true))).unwrap();
    assert!(session.prj.structures.aspects.is_empty(), "no aspects stored: still function and location");
    one_step(&mut session, |s| step(s, Step::Aspects(vec![Aspect::Function, Aspect::Product]))).unwrap();
    assert!(session.prj.structures.page_aspect("document").is_some());
    assert_eq!(session.prj.structures.aspects, [Aspect::Function, Aspect::Product]);
    one_step(&mut session, |s| step(s, Step::PageAspect(kind, false))).unwrap();
    assert!(session.prj.structures.page_aspect("document").is_none());
    assert_eq!(session.prj.structures.aspects, [Aspect::Function, Aspect::Product]);
}

#[test]
fn a_click_is_given_back_and_writes_nothing_itself() {
    let ctx = egui::Context::default();
    let mut session = session();
    let mut st = StructureUi::default();
    let before = project(&session);
    let mut clicked = |text: &str| super::super::test_steps::click(&ctx, text, |ui| structure_pane(&mut session, &plugins(), &mut st, ui)).action;
    assert!(matches!(clicked(tr("Load template…")), Some(Action::LoadTemplate)));
    assert!(matches!(clicked(tr("Save as template…")), Some(Action::SaveTemplate)));
    assert!(matches!(clicked(tr("Apply template")), Some(Action::Edit(Step::Template(0)))));
    assert_eq!(project(&session), before);
}
