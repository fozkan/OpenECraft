//! The menu *Go to* (F11.5): every place a device appears, on the pages and in the panel layout, each a
//! click away.

use openecraft_core::cross_select::placements::{placements, Container};
use openecraft_core::model::Project;
use openecraft_i18n::tr;

/// Where an entry leads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// The symbol `id` on the page `page`.
    Page { page: usize, id: u64 },
    /// The item `id` of the enclosure `enclosure`, in the 3D view or the 2D view.
    Layout { enclosure: usize, id: u64, three_d: bool },
}

fn title(key: &str) -> &'static str {
    match key {
        "graphics" => tr("Graphics"),
        "preplanning" => tr("Pre-planning"),
        "topology" => tr("Topology"),
        "panel_2d" => tr("Panel layout"),
        "layout_3d" => tr("3D view"),
        "multi_line" => tr("Multi-line"),
        "single_line" => tr("Single-line"),
        "pair_cross_reference" => tr("Pair cross-reference"),
        "overview" => tr("Overview"),
        "pid" => tr("P&I diagram"),
        "fluid" => tr("Fluid power"),
        _ => tr("Functional"),
    }
}

/// The places of the device `tag` in page order, then those in the panel layout, as the menu names them.
pub fn entries(prj: &Project, tag: &str) -> Vec<(String, Target)> {
    let found = placements(prj, tag).into_iter().map(|p| match p.container {
        Container::Page(page) => {
            let pg = &prj.pages[page];
            let place = format!("{}   {}", openecraft_core::structure::page_full_name(pg), openecraft_core::frame::reference(prj, page, openecraft_core::geom::p(p.x, p.y)));
            let what = pg.symbols.iter().find(|s| s.id == p.id).map(|s| {
                let name = prj.symbol(&s.sym).map(|d| tr(d.name).to_string()).unwrap_or_default();
                if s.label.is_empty() { name } else { format!("{name} {}", s.label) }
            });
            (format!("{place}   {} · {}", title(p.ty.key), what.unwrap_or_default()), Target::Page { page, id: p.id })
        }
        Container::Enclosure(enclosure) => {
            let three_d = p.ty.key == "layout_3d";
            (format!("{}   {}", prj.layout.enclosures[enclosure].name, title(p.ty.key)), Target::Layout { enclosure, id: p.id, three_d })
        }
    });
    found.collect()
}

/// The entries as buttons; `here`: the place shown now, which is marked. Gives the one clicked.
pub fn go_to_menu(ui: &mut egui::Ui, prj: &Project, tag: &str, here: Option<Target>) -> Option<Target> {
    let mut out = None;
    ui.strong(tag);
    egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
        for (text, target) in entries(prj, tag) {
            if ui.selectable_label(here == Some(target), text).clicked() {
                out = Some(target);
                ui.close();
            }
        }
    });
    out
}

#[cfg(test)]
mod tests;
