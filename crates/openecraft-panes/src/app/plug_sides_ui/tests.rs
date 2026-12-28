use super::super::strips_pane::StripsPane;
use super::super::testkit::click;
use super::*;

/// `-X10` with ten sockets and `-X2` with two pins, none of them placed.
fn session() -> (Session, Plugins) {
    let mut session = Session::new(Project::default(), None);
    let plugins = Plugins::new(Vec::<String>::new());
    for (plug, side, pins) in [("-X10", "female", "1,2,3,4,5,6,7,8,9,10"), ("-X2", "male", "1,PE")] {
        for (name, args) in [("define_plug", serde_json::json!({ "plug": plug, "side": side })), ("add_plug_pins", serde_json::json!({ "plug": plug, "pins": pins }))] {
            super::super::plugins_ui::run_named(&mut session, &plugins, name, args).unwrap();
        }
    }
    session.refresh(&plugins, false);
    (session, plugins)
}

/// The lines listed, the pin to place (symbol, tag, designation) and how many views were evaluated.
type Seen = (Vec<String>, Option<(&'static str, String, String)>, usize);

fn listed(pane: &StripsPane) -> Vec<String> {
    pane.sides.groups.iter().flat_map(|g| &g.1.sides).map(|s| format!("{}:{}", s.row.plug, s.row.label)).collect()
}

#[test]
fn the_list_is_filtered_and_sorted_and_an_idle_frame_evaluates_nothing() {
    let (mut s, plugins) = session();
    let (ctx, views) = (egui::Context::default(), PaneViews::default());
    let mut pane = StripsPane::default();
    pane.as_list = true;
    let mut draw = |ui: &mut egui::Ui| {
        pane.update(&mut s, &plugins, &views);
        let out = pane.ui(ui, &s, true, &[]);
        (listed(&pane), out.places.place.map(|p| (p.symbol, p.tag, p.label)), s.views_evaluated())
    };
    let frame = |draw: &mut dyn FnMut(&mut egui::Ui) -> Seen| super::super::testkit::frame(&ctx, Vec::new(), draw).0;
    frame(&mut draw);
    let (all, _, evaluated) = frame(&mut draw);
    assert_eq!((all.len(), all[0].as_str(), all[11].as_str()), (12, "-X2:1", "-X10:10"), "in plug order");
    assert_eq!(frame(&mut draw).2, evaluated);
    // A click on a header sorts, another one turns the order round.
    let by_pin = click(&ctx, "Pin", egui::Modifiers::NONE, &mut draw).0;
    assert_eq!((by_pin[0].as_str(), by_pin[1].as_str(), by_pin[11].as_str()), ("-X2:1", "-X10:1", "-X2:PE"));
    assert_eq!(click(&ctx, "Pin", egui::Modifiers::NONE, &mut draw).0[0], "-X2:PE");
    // A side without a symbol is placed from its line.
    assert_eq!(click(&ctx, "PE", egui::Modifiers::NONE, &mut draw).1, Some(("plug_m", "-X2".to_string(), "PE".to_string())));

    pane.sides.inputs.insert("text".into(), "pe".into());
    for _ in 0..2 {
        super::super::testkit::frame(&ctx, Vec::new(), &mut |ui| {
            pane.update(&mut s, &plugins, &views);
            pane.ui(ui, &s, true, &[]);
        });
    }
    assert_eq!(listed(&pane), ["-X2:PE"]);
}

/// A view of the project keeps the columns it is given; the shipped view and a working section stay as they are.
#[test]
fn columns_are_stored_with_a_view_of_the_project() {
    let (mut s, plugins) = session();
    let def = PaneViews::default().shown(&plugins, &s.prj, ReportRoot::PlugSide);
    let column = |format: &str| ReportColumn { header: format.to_string().into(), format: format.into(), ..Default::default() };
    let own = pane_views::set_columns(&mut s, &plugins, &def, vec![column("plug.pin")]).unwrap();
    let rev = s.history.rev;
    let copy = plugins.view_of(&s.prj, &own).unwrap();
    assert_eq!(pane_views::set_columns(&mut s, &plugins, &copy, vec![column("plug.pin"), column("device.tag")]).unwrap(), own);
    assert_eq!(s.history.rev, rev + 1);
    let columns = columns_of(&plugins.view_of(&s.prj, &own).unwrap());
    assert_eq!(columns.len(), 2);
    s.refresh(&plugins, false);
    let lines = Lines::new(&s.prj, &columns, &openecraft_view::side_rows(&s.prj, &s.analysis, "-X2"));
    assert_eq!(lines.cells, [["1", "-X2"], ["PE", "-X2"]], "a property of the plug as a column");
    let section = ViewDef { name: "section".into(), working_section: true, ..def };
    s.edit(openecraft_core::engine::Origin::Editor, "test", |prj| prj.forms.view_defs.push(section.clone()));
    let name = pane_views::set_columns(&mut s, &plugins, &section, vec![column("plug.pin")]).unwrap();
    assert!(name != "section" && !plugins.view_of(&s.prj, &name).unwrap().working_section);
}
