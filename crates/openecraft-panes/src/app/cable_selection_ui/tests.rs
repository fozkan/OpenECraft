use super::*;
use openecraft_api::Plugins;

/// The run gives the parts of the preview.
#[test]
fn the_commands_do_what_the_dialog_shows() {
    let plugins = Plugins::new(Vec::<String>::new());
    let run = |prj: &mut openecraft_core::model::Project, name: &str, args: Value| plugins.run(plugins.command(name).unwrap(), prj, args.as_object().unwrap()).unwrap();
    let mut prj = openecraft_core::sample::demo_project();
    let list = [("GEN.CBL-7G1.0", 300.0), ("GEN.CBL-NYY-12X2.5", 0.0)].map(|(part, max_voltage)| CableChoice { part: part.into(), max_voltage }).to_vec();
    let set = CableSelection { list, spares: 1, spares_from: 2 };
    set_selection(&mut prj, &PartsDb::default(), set);
    let mut s = Session::new(prj, None);
    // An opened project is analysed beside the window.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while !s.analysis_current() || s.analysis.connections.is_empty() {
        s.refresh(&plugins, false);
        assert!(std::time::Instant::now() < until, "the project is analysed");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let mut dialog = CablePartSelection { manual: true, ..Default::default() };
    let shown: Vec<(String, Option<String>)> = dialog.preview(&s).unwrap().iter().map(|c| (c.tag.clone(), c.found.as_ref().map(|f| f.part.number.clone()))).collect();
    assert!(shown.iter().any(|c| c.1.is_some()));
    let mut prj = s.prj.clone();
    run(&mut prj, "select_cable_parts", dialog.args());
    for (tag, part) in shown {
        let cable = prj.cable(&tag).unwrap();
        assert_eq!(part.unwrap_or_else(|| s.prj.cable(&tag).unwrap().part.clone()), cable.part);
    }
}
