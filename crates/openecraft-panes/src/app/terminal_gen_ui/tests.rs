use super::*;
use openecraft_api::Plugins;
use openecraft_core::strips;

/// The settings of the dialog give the command what the dialog lists.
#[test]
fn the_command_makes_the_terminals_the_dialog_lists() {
    let plugins = Plugins::new(Vec::<String>::new());
    let mut prj = openecraft_core::sample::demo_project();
    let dialog = GenerateUi { designations: "31, 31a".into(), count: 3, ..GenerateUi::new("-X1") };
    let listed = terminal_gen::plan(&prj, "-X1", &Pattern::read(&dialog.designations, dialog.count, dialog.single).unwrap()).unwrap();
    let made = plugins.run(plugins.command("generate_terminals").unwrap(), &mut prj, dialog.args().as_object().unwrap()).unwrap();
    assert_eq!(made["generated"], json!(listed));
    assert_eq!(strips::unplaced_terminals(&prj, "-X1").len(), 6);
}
