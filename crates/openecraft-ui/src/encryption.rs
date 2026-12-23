//! The switch of Require encryption (`openecraft_client::encryption`), shown under
//! Advanced in the settings of the editor and the parts manager.

use openecraft_i18n::tr;

/// The check box of Require encryption; a change takes effect at once.
pub fn switch(ui: &mut egui::Ui, on: &mut bool) {
    let r = ui.checkbox(on, tr("Require encryption")).on_hover_text(tr("Plain http:// goes only to this computer; every other server is reached over https://"));
    if r.changed() {
        openecraft_client::encryption::set_required(*on);
    }
    if !*on {
        ui.colored_label(ui.visuals().warn_fg_color, tr("Passwords, tokens and projects cross the network unencrypted to http:// servers. Only for tests and closed lab networks."));
    }
}
