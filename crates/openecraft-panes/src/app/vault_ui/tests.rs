use super::*;

#[test]
fn the_chosen_export_keeps_its_name_as_title_when_it_is_no_longer_offered() {
    let offers = vec![Offer { what: What::Export("pdf".into()), title: "PDF".into(), name: "Plant.pdf".into() }];
    assert_eq!(offer_title(&offers, &What::Export("pdf".into())), "PDF");
    assert_eq!(offer_title(&offers, &What::Export("gone".into())), "gone");
    assert_eq!(offer_title(&offers, &What::Connector(99)), "");
    assert_eq!(name_of(&offers, &What::Export("gone".into())), "");
}

#[test]
fn the_menu_of_a_folder_opens_it_and_that_of_a_file_imports_it() {
    use crate::test_steps::{choose, row_menu};
    use openecraft_client::vault::Folder;
    let folder = |id: &str| Entry::Folder(Folder { id: id.into(), name: format!("Folder {id}"), full_name: format!("$/Folder {id}") });
    let file = |id: &str, name: &str| Entry::File(FileVersion { id: id.into(), name: name.into(), ..Default::default() });
    let mut vault = Vault::default();
    vault.signed_in = true;
    vault.entries = vec![folder("1"), folder("2"), file("3", "One.pdf"), file("4", "Two.pdf"), file("5", "Model.step")];
    vault.total = vault.entries.len();
    let (mut st, prj, db, ctx) = (VaultUi::default(), Project::default(), PartsDb::default(), egui::Context::default());
    let mut pane = |ui: &mut egui::Ui| vault_pane(&mut vault, &mut st, &prj, &db, &[], ui);
    assert!(row_menu(&ctx, "🗀 Folder 2", 0, &mut pane).iter().any(|t| t == tr("Open")));
    let asked: Vec<Action> = choose(&ctx, tr("Open"), &mut pane).into_iter().flatten().collect();
    assert!(matches!(&asked[..], [Action::Enter(id, _)] if id == "2"));
    assert!(row_menu(&ctx, "Two.pdf", 0, &mut pane).iter().any(|t| t == tr("Import")));
    let asked: Vec<Action> = choose(&ctx, tr("Import"), &mut pane).into_iter().flatten().collect();
    assert!(matches!(&asked[..], [Action::Import(file, _)] if file.id == "4"));
    // A model needs a part first.
    row_menu(&ctx, "Model.step", 0, &mut pane);
    assert!(choose(&ctx, tr("Import"), &mut pane).into_iter().flatten().next().is_none());
}
