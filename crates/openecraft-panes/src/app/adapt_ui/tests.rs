use super::*;
use openecraft_core::sample::demo_project;

fn state() -> (AdaptPages, Project) {
    let mut target = demo_project();
    target.structures.aspects = vec![Aspect::Location];
    let mut source = demo_project();
    source.pages.iter_mut().for_each(|p| p.function = "A1".into());
    let chosen: Vec<usize> = (0..source.pages.len()).filter(|&i| !source.pages[i].symbols.is_empty() && transfer::copies(source.pages[i].kind)).take(2).collect();
    (AdaptPages::new(source, chosen, Some("source".into()), &target), target)
}

fn at_end(prj: &Project, generation: u64) -> Target<'_> {
    Target { prj, generation, at: prj.pages.len() }
}

#[test]
fn the_dialog_starts_without_the_aspects_the_target_does_not_use_and_can_go_back() {
    let (mut state, target) = state();
    assert!(state.rows.iter().all(|r| r.structure.function.is_empty()));
    state.plan(at_end(&target, 1), || None);
    assert_eq!(state.error(), None);
    assert!(state.preview().pages.iter().all(|p| !p.to.contains('=') && p.from.contains('=')), "{:?}", state.preview().pages);
    state.reset();
    assert!(state.adapt().is_plain());
    assert_eq!(state.rows[0].structure.function, "A1");
}

#[test]
fn the_preview_follows_the_changes_and_stays_while_something_is_wrong() {
    let (mut state, target) = state();
    state.rows[0].name = "900".into();
    state.plan(at_end(&target, 1), || None);
    assert_eq!((state.error(), state.preview().pages[0].name.as_str()), (None, "900"));
    state.rows[1].name = "900".into();
    state.plan(at_end(&target, 1), || None);
    assert!(state.error().is_some() && !state.preview().tags.is_empty(), "two copies of one name");
    state.rows[1].name.clear();
    let tag = state.preview().tags[0].0.clone();
    state.tags.insert(tag.clone(), "+NEW-K999".into());
    state.plan(at_end(&target, 1), || None);
    assert!(state.preview().tags.contains(&(tag, "+NEW-K999".into())));
}

#[test]
fn a_preview_is_that_of_one_state_of_the_project_and_the_changes() {
    let (mut state, target) = state();
    state.plan(at_end(&target, 1), || None);
    assert!(state.is_current(at_end(&target, 1)) && !state.is_current(at_end(&target, 2)));
    state.rows[0].description = "Other".into();
    assert!(!state.is_current(at_end(&target, 1)));
}

#[test]
fn drawing_the_dialog_changes_nothing() {
    let (mut state, target) = state();
    let rows = state.rows.clone();
    let ctx = egui::Context::default();
    for _ in 0..2 {
        ctx.run_ui(egui::RawInput::default(), |ui| assert_eq!(state.ui(ui, at_end(&target, 1), || None), None)).textures_delta.clear();
    }
    assert_eq!(state.rows, rows);
}

#[test]
fn pages_of_another_project_are_foreign_also_without_a_folder() {
    let (source, target) = (demo_project(), demo_project());
    assert!(AdaptPages::new(source.clone(), vec![1], None, &target).folders(None).is_none());
    assert!(AdaptPages::new(source, vec![1], None, &target).of_another_project().folders(None).is_some());
}
