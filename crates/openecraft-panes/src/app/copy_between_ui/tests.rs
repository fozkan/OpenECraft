use super::*;
use openecraft_core::forms::{ReportRoot, ViewDef};
use openecraft_core::sample::demo_project;

fn project(id: u32, prj: &Project) -> OpenProject<'_> {
    OpenProject { id, name: format!("Project {id}"), prj, generation: u64::from(id), page: 0 }
}

/// The source with every page ticked.
fn state(source: &Project) -> CopyBetween {
    let mut state = CopyBetween::new(Some(1), 0);
    state.ticked = source.pages.iter().map(|p| p.id).collect();
    state
}

fn draw(ctx: &egui::Context, state: &mut CopyBetween, open: &[OpenProject]) -> Option<Action> {
    let mut action = None;
    ctx.run_ui(egui::RawInput::default(), |ui| action = state.ui(ui, open)).textures_delta.clear();
    action
}

#[test]
fn only_the_listed_pages_that_can_be_copied_are_chosen() {
    let mut source = demo_project();
    source.pages[1].description = "Feeder of the annex".into();
    let mut state = state(&source);
    let all = state.chosen(&source);
    assert!(all.contains(&1) && all.len() < source.pages.len(), "the pages of the panel layout stay");
    assert!(all.iter().all(|&i| transfer::copies(source.pages[i].kind)));
    state.text = " of the ANNEX ".into();
    assert_eq!(state.chosen(&source), [1], "a ticked page that is hidden is not copied");
}

#[test]
fn a_working_section_of_the_source_limits_the_pages() {
    let mut source = demo_project();
    source.pages[1].description = "kept".into();
    source.forms.view_defs.push(ViewDef { name: "some".into(), root: ReportRoot::Page, filter: "page.description = \"kept\"".into(), working_section: true, ..Default::default() });
    let target = demo_project();
    let open = [project(0, &target), project(1, &source)];
    let mut state = state(&source);
    state.filter = PageFilter::new("some".into());
    let ctx = egui::Context::default();
    for _ in 0..500 {
        assert_eq!(draw(&ctx, &mut state, &open), None);
        if state.filter.kept().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(state.chosen(&source), [1]);
}

#[test]
fn the_window_closes_without_its_target_and_forgets_a_source_that_is_gone() {
    let (source, target) = (demo_project(), demo_project());
    let ctx = egui::Context::default();
    let mut state = state(&source);
    assert!(state.uses(0) && state.uses(1) && !state.uses(2));
    assert_eq!(draw(&ctx, &mut state, &[project(0, &target), project(1, &source)]), None);
    assert_eq!((state.source(), state.chosen(&source).is_empty()), (Some(Source::Open(1)), false));
    assert_eq!(draw(&ctx, &mut state, &[project(0, &target)]), None);
    assert!(state.source().is_none() && state.ticked.is_empty());
    assert_eq!(draw(&ctx, &mut state, &[project(1, &source)]), Some(Action::Close));
}

#[test]
fn a_project_file_becomes_the_source_with_nothing_ticked() {
    let (source, target) = (demo_project(), demo_project());
    let mut state = state(&source);
    state.set_file(FileSource { name: "plant.oec".into(), folder: None, prj: source });
    assert_eq!(state.source(), Some(Source::File));
    assert!(state.ticked.is_empty() && !state.uses(1));
    assert_eq!(draw(&egui::Context::default(), &mut state, &[project(0, &target)]), None);
}
