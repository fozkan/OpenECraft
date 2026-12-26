use super::super::tests::Pane;
use super::*;
use openecraft_core::sample::demo_project;
use openecraft_core::store::ProjectFolder;
use openecraft_git::setup::Program;
use openecraft_jobs::Work;
use std::sync::Mutex;

/// Draws the dialog a few times and clicks `click`, if any; what it opens, and whether `text` was there.
fn draw(st: &mut CloneUi, click: &str, text: &str) -> (Option<(PathBuf, String)>, bool) {
    let ctx = egui::Context::default();
    let (mut opens, mut shown, mut at) = (None, false, None);
    for step in 0..6 {
        let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        let events = match (at, step) {
            (Some(pos), 3) => vec![egui::Event::PointerMoved(pos), button(pos, true)],
            (Some(pos), 4) => vec![button(pos, false)],
            _ => Vec::new(),
        };
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000., 700.))), events, ..Default::default() };
        let mut full = ctx.run_ui(input, |ui| opens = opens.take().or(st.ui(ui)));
        let find = |text: &str| {
            let mut found = Vec::new();
            full.shapes.iter().for_each(|c| super::super::tests::find(&c.shape, text, &mut found));
            found.first().copied()
        };
        if step == 2 && !click.is_empty() {
            at = Some(find(click).expect("the button is there"));
        }
        shown = find(text).is_some();
        full.textures_delta.clear();
    }
    (opens, shown)
}

/// A dialog for clones into a new folder beside the project of the pane.
fn dialog(p: &Pane) -> CloneUi {
    let parent = p.folder().with_file_name("clones");
    std::fs::create_dir_all(&parent).unwrap();
    CloneUi { open: true, parent: parent.display().to_string(), ..Default::default() }
}

#[test]
fn a_password_is_taken_out_of_the_field_and_not_shown() {
    let p = Pane::new("clone-secret");
    let mut st = dialog(&p);
    st.address = "https://me:secret@example.com/plant.git".into();
    let (opens, shown) = draw(&mut st, "Clone", "https://example.com/plant.git");
    assert!(opens.is_none() && shown && st.address == "https://example.com/plant.git" && !st.busy());
    assert_eq!(st.result, Some(Err(Refused::SignIn.text().into())));
    st.address = "ext::sh -c touch% ran".into();
    draw(&mut st, "Clone", "");
    assert_eq!(st.result, Some(Err(Refused::Unknown.text().into())));
    // The name of a folder that is there.
    st.address = "https://example.com/plant.git".into();
    std::fs::create_dir(p.folder().with_file_name("clones").join("plant")).unwrap();
    draw(&mut st, "Clone", "");
    assert!(matches!(&st.result, Some(Err(e)) if e.contains("is there already")) && !st.busy(), "{:?}", st.result);
}

#[test]
fn the_project_of_a_clone_is_opened_and_its_set_up_offered() {
    let mut p = Pane::new("clone-one");
    if !p.commit() {
        return;
    }
    let mut st = dialog(&p);
    st.start(Address::of_folder(&p.folder()));
    let (project, text) = draw(&mut st, "", "").0.expect("the one project");
    let folder = p.folder().with_file_name("clones").join("plant");
    assert!(project.starts_with(&folder) && text.contains("Cloned into") && st.opening.as_ref() == Some(&project) && st.address.is_empty());
    let loaded = ProjectFolder::open(&project).unwrap().load().unwrap().project;
    p.s.replace(loaded, Some(project.display().to_string()), None);
    p.st.program = Some(Program::named("/opt/openecraft-cli"));
    assert!(p.shows("The merge driver and the hooks of OpenECraft are not registered in this repository on this computer:") && p.shows("Set up the repository"));
}

#[test]
fn several_projects_are_to_choose_from_and_none_is_said() {
    let p = Pane::new("clone-many");
    if !p.commit() {
        return;
    }
    let (inner, first) = (p.folder().join("second"), std::fs::read_dir(p.folder()).unwrap().flatten().map(|e| e.path()).find(|e| openecraft_core::store::layout::is_manifest(e)).unwrap());
    ProjectFolder::create(&inner, &demo_project()).unwrap();
    p.git(&["add", "-A"]);
    p.git(&["commit", "-q", "-m", "second"]);
    let mut st = dialog(&p);
    st.start(Address::of_folder(&p.folder()));
    let name = first.file_name().unwrap().to_str().unwrap();
    let (opens, _) = draw(&mut st, name, "");
    assert_eq!(opens.unwrap().0, p.folder().with_file_name("clones").join("plant").join(name));
    p.git(&["rm", "-q", "-r", "--cached", "."]);
    p.git(&["commit", "-q", "--allow-empty", "-m", "none"]);
    st.name = "none".into();
    st.start(Address::of_folder(&p.folder()));
    let (opens, shown) = draw(&mut st, "", "There is no project folder and no split project in it. The folder stays as it is");
    assert!(opens.is_none() && shown);
}

#[test]
fn a_clone_is_cancelled_by_the_button() {
    let p = Pane::new("clone-cancel");
    if !p.commit() {
        return;
    }
    let queue: Arc<Mutex<Vec<Work>>> = Arc::default();
    let q = queue.clone();
    let mut st = dialog(&p);
    st.runner = Some(Runner::new(move |work| q.lock().unwrap().push(work), || {}));
    st.start(Address::of_folder(&p.folder()));
    assert!(draw(&mut st, "Cancel", "Cloning the repository").1 && st.busy());
    let work = queue.lock().unwrap().pop().unwrap();
    work();
    assert!(draw(&mut st, "", "").0.is_none() && st.result == Some(Err("Cancelled".into())));
    assert!(!p.folder().with_file_name("clones").join("plant").exists());
}
