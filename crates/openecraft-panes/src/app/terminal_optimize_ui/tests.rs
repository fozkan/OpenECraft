use super::*;
use openecraft_core::parts::{FnKind, FunctionTemplate, Part};
use openecraft_core::{geom::p, placement_ops};

/// The settings of the dialog reach the command, and what it leaves out is told.
#[test]
fn the_dialog_runs_the_command_with_its_settings() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut prj = openecraft_core::sample::demo_project();
    prj.parts.push(Part { number: "ACME.2".into(), group: "Terminals".into(), functions: vec![FunctionTemplate::new(FnKind::Terminal, "a b")], ..Default::default() });
    let t = strips::terminals(&prj, "-X1").remove(0);
    let symbol = prj.pages[t.page].symbols[t.sym].sym.clone();
    placement_ops::place(&mut prj, t.id, t.page, &symbol, p(20.0, 20.0), 0, false).unwrap();
    let mut dialog = OptimizeUi::new(&prj, "-X1", Vec::new());
    let run = |prj: &mut Project, dialog: &OptimizeUi| plugins.run(plugins.command("optimize_terminals").unwrap(), prj, dialog.args().as_object().unwrap()).unwrap();
    dialog.points = 1;
    dialog.keep_designations = false;
    let answer = run(&mut prj.clone(), &dialog);
    assert!(answer["optimized"].as_array().is_some_and(|a| a.len() + answer["left_out"].as_array().unwrap().len() == 1), "{answer}");
    dialog.parts[0] = "ACME.2".into();
    dialog.keep_designations = true;
    // What it lists is what the run does, and listing it changes nothing.
    let before = serde_json::to_value(&prj.pages).unwrap();
    let listed = changes(dialog.look(&prj, 1, &plugins).as_ref().unwrap());
    assert_eq!(serde_json::to_value(&prj.pages).unwrap(), before);
    assert!(!listed.is_empty());
    let answer = run(&mut prj, &dialog);
    assert_eq!((&answer["optimized"][0]["id"], left_out(&answer)), (&json!(t.id), None));
    assert_eq!(changes(&answer), listed);
    // The same settings are asked again only for another state of the project.
    assert_eq!(changes(dialog.look(&prj, 1, &plugins).as_ref().unwrap()), listed);
    assert!(changes(dialog.look(&prj, 2, &plugins).as_ref().unwrap()).is_empty());
    assert_eq!(prj.pages[t.page].symbols[t.sym].values.get("function.part_number").map(String::as_str), Some("ACME.2"));
    // An open terminal is not optimised.
    prj.pages[t.page].symbols[t.sym].opened = true;
    assert!(left_out(&run(&mut prj, &dialog)).is_some());
}
