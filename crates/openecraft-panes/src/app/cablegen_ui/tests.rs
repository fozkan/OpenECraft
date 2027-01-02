use super::*;
use openecraft_api::Plugins;

fn session() -> (Session, Plugins) {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut s = Session::new(openecraft_core::sample::demo_project(), None);
    // An opened project is analysed beside the window.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while !s.analysis_current() || s.analysis.connections.is_empty() {
        s.refresh(&plugins, false);
        assert!(std::time::Instant::now() < until, "the project is analysed");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    (s, plugins)
}

/// The arguments the dialog sends make what its preview shows.
#[test]
fn the_command_does_what_the_preview_shows() {
    let (mut s, plugins) = session();
    let device = s.analysis.connections.iter().find(|c| c.cable.is_empty() && c.joint.is_empty() && s.prj.pages[c.a.page].symbols[c.a.sym].tag != s.prj.pages[c.b.page].symbols[c.b.sym].tag).map(|c| (c.a.page, c.a.sym)).unwrap();
    s.page = device.0;
    let selected = selected_devices(&s, &BTreeSet::from([s.prj.pages[device.0].symbols[device.1].id]));
    assert_eq!(selected.len(), 1);
    for range in [Range::Selection, Range::Project, Range::Page] {
        let mut dialog = CableGen { range, ..Default::default() };
        let shown = dialog.preview(&s, &selected).unwrap().clone();
        let command = plugins.command("generate_lines").unwrap();
        let mut prj = s.prj.clone();
        let made = plugins.run(command, &mut prj, dialog.args(&s, &selected).as_object().unwrap()).unwrap();
        let tags = |v: &Value| v["cables"].as_array().unwrap().iter().map(|c| c["cable"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(tags(&made), shown.cables.iter().filter(|c| c.changed).map(|c| c.tag.clone()).collect::<Vec<_>>(), "{range:?}");
        assert!(range != Range::Selection || !shown.cables.is_empty());
    }
}
