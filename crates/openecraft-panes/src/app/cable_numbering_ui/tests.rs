use super::*;
use openecraft_api::Plugins;

/// The command gives the tags the dialog shows, from the settings chosen in it.
#[test]
fn the_command_gives_the_tags_of_the_preview() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut s = Session::new(openecraft_core::sample::demo_project(), None);
    // An opened project is analysed beside the window.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while !s.analysis_current() || s.analysis.connections.is_empty() {
        s.refresh(&plugins, false);
        assert!(std::time::Instant::now() < until, "the project is analysed");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let mut dialog = CableNumbering::default();
    dialog.options.start = 21;
    dialog.options.by_ends = true;
    let shown: Vec<Value> = dialog.preview(&s).unwrap().renamed.iter().map(|(_, old, new)| json!({ "cable": old, "tag": new })).collect();
    assert!(!shown.is_empty());
    let mut prj = s.prj.clone();
    let made = plugins.run(plugins.command("number_cables").unwrap(), &mut prj, args(&dialog.options).as_object().unwrap()).unwrap();
    assert_eq!(made["renamed"], json!(shown));
    assert!(prj.cables.iter().any(|c| c.tag.ends_with("W21")));
}
