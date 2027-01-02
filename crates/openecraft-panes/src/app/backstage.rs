//! The backstage view behind the File tab: a left column of pages and commands (new,
//! open, save, import, export, print, info, settings, help, quit) and the page chosen on
//! the right, over the whole window. Esc or the arrow at the top goes back to the
//! workspace.

use super::*;
use openecraft_ui::table::{Column, Table};

/// An entry of the backstage's left column: `selected` is the page shown, `highlighted`
/// the entry Up and Down moved to (Enter opens it); its access character `key` at the right, if it has one.
pub fn backstage_entry(ui: &mut egui::Ui, icon: Icon, title: &str, key: Option<char>, selected: bool, highlighted: bool) -> egui::Response {
    let h = crate::style::list_row(ui.spacing());
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), egui::Sense::click());
    let enabled = ui.is_enabled();
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, selected, title));
    let v = ui.visuals();
    if selected {
        ui.painter().rect_filled(rect, 3.0, v.selection.bg_fill);
    } else if resp.hovered() || highlighted {
        ui.painter().rect_filled(rect, 3.0, v.widgets.hovered.weak_bg_fill);
    }
    if highlighted || resp.has_focus() {
        ui.painter().rect_stroke(rect.shrink(1.0), 3.0, v.selection.stroke, egui::StrokeKind::Inside);
    }
    let color = if enabled { v.text_color() } else { v.weak_text_color() };
    icons::paint(ui.painter(), egui::Rect::from_center_size(egui::pos2(rect.min.x + 17.0, rect.center().y), egui::Vec2::splat(18.0)), icon, color);
    let font = egui::TextStyle::Button.resolve(ui.style());
    ui.painter().text(egui::pos2(rect.min.x + 34.0, rect.center().y), egui::Align2::LEFT_CENTER, title, font.clone(), color);
    if let Some(key) = key {
        ui.painter().text(egui::pos2(rect.max.x - 10.0, rect.center().y), egui::Align2::RIGHT_CENTER, key, font, v.weak_text_color());
    }
    resp
}

/// What a row of the recent projects was asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowAction {
    Open,
    Pin,
    Forget,
}

/// A row of the recent projects drawn: pointed at, and what was clicked.
pub struct Row {
    pub hovered: bool,
    pub action: Option<RowAction>,
}

/// A recent project as a row of File › Open: its name large, where it is below, the day
/// on the right with the buttons to pin it and to take it from the list.
pub fn recent_row(ui: &mut egui::Ui, r: &crate::recent::Recent, marked: bool) -> Row {
    let h = crate::style::large_row(ui.spacing());
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), h), egui::Sense::click());
    let name = crate::io::short_name(&r.path);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    let v = ui.visuals();
    if resp.hovered() || marked {
        ui.painter().rect_filled(rect, 3.0, v.widgets.hovered.weak_bg_fill);
    }
    if resp.has_focus() {
        ui.painter().rect_stroke(rect.shrink(1.0), 3.0, v.selection.stroke, egui::StrokeKind::Inside);
    }
    let painter = ui.painter();
    icons::paint(painter, egui::Rect::from_center_size(egui::pos2(rect.min.x + 19.0, rect.center().y), egui::Vec2::splat(22.0)), Icon::File, v.selection.stroke.color);
    let text_x = rect.min.x + 40.0;
    let right = rect.max.x - 64.0;
    let body = egui::TextStyle::Body.resolve(ui.style());
    let small = egui::FontId::proportional(body.size - 1.0);
    let title = egui::FontId::proportional(body.size + 2.0);
    let clip = egui::Rect::from_x_y_ranges(text_x..=right - 4.0, rect.y_range());
    painter.with_clip_rect(clip).text(egui::pos2(text_x, rect.center().y - 9.0), egui::Align2::LEFT_CENTER, name, title, v.strong_text_color());
    let date = painter.text(egui::pos2(right, rect.center().y + 10.0), egui::Align2::RIGHT_CENTER, &r.date, small.clone(), v.weak_text_color());
    let path_clip = egui::Rect::from_x_y_ranges(text_x..=date.left() - 12.0, rect.y_range());
    painter.with_clip_rect(path_clip).text(egui::pos2(text_x, rect.center().y + 10.0), egui::Align2::LEFT_CENTER, &r.path, small, v.weak_text_color());
    let mut action = resp.clicked().then_some(RowAction::Open);
    // The buttons are drawn on top: their clicks win over the row's.
    let button = |ui: &mut egui::Ui, x: f32, icon: Icon, tip: &str| {
        let at = egui::Rect::from_center_size(egui::pos2(x, rect.center().y), egui::Vec2::splat(22.0));
        ui.put(at, |ui: &mut egui::Ui| icons::button(ui, icon, tip))
    };
    let (pin_icon, pin_tip) = if r.pinned { (Icon::StarFilled, tr("Unpin from the top of the list")) } else { (Icon::Star, tr("Pin to the top of the list")) };
    if (r.pinned || resp.hovered() || marked) && button(ui, rect.max.x - 46.0, pin_icon, pin_tip).clicked() {
        action = Some(RowAction::Pin);
    }
    if (resp.hovered() || marked) && button(ui, rect.max.x - 18.0, Icon::Close, tr("Remove from the list")).clicked() {
        action = Some(RowAction::Forget);
    }
    Row { hovered: resp.hovered(), action }
}

/// The icon of an export: what it puts out.
pub fn export_icon(e: &openecraft_api::Exporter) -> Icon {
    let name: &str = e.name.as_ref();
    match e.extension.to_ascii_lowercase().as_str() {
        _ if name.starts_with("plc") || name == "aml" => Icon::Plc,
        _ if name.starts_with("harness") || name.starts_with("kbl") || name == "nailboard" => Icon::Harness,
        _ if name.starts_with("marking") => Icon::Marking,
        _ if name.starts_with("preplanning") => Icon::Preplanning,
        _ if name == "png_zip" || name == "svg_zip" => Icon::Image,
        _ if matches!(name, "pdf_zip" | "pdf_documents") => Icon::Print,
        _ if name == "dxf_zip" || name == "dwg_zip" => Icon::Line,
        _ if name == "dictionary" => Icon::Languages,
        _ if name == "device_tags" => Icon::Device,
        _ if name == "manufacturing_package" || name == "cnc_programs" || name.starts_with("copper_bar") => Icon::Drill,
        "pdf" | "html" => Icon::Print,
        "svg" | "png" | "jpg" | "bmp" | "gif" | "tiff" => Icon::Image,
        "dxf" | "dwg" | "vsdx" => Icon::Line,
        "gltf" | "stp" | "igs" | "ifc" | "jt" | "x_t" | "sc" => Icon::Cube,
        "csv" | "xlsx" => Icon::Table,
        _ => Icon::Upload,
    }
}

/// An entry of the export page: icon, title and the file type.
pub fn export_entry(ui: &mut egui::Ui, icon: Icon, title: &str, extension: &str) -> egui::Response {
    let size = egui::vec2(330.0, crate::style::large_row(ui.spacing()));
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
    let v = ui.visuals();
    let stroke = if resp.hovered() { v.widgets.hovered.bg_stroke } else { v.widgets.noninteractive.bg_stroke };
    ui.painter().rect(rect, 6.0, v.faint_bg_color, stroke, egui::StrokeKind::Inside);
    icons::paint(ui.painter(), egui::Rect::from_center_size(egui::pos2(rect.min.x + 22.0, rect.center().y), egui::Vec2::splat(24.0)), icon, v.text_color());
    let ext = ui.painter().layout_no_wrap(format!(".{extension}"), egui::TextStyle::Small.resolve(ui.style()), v.weak_text_color());
    let galley = ui.painter().layout(title.to_string(), egui::TextStyle::Small.resolve(ui.style()), v.text_color(), size.x - 60.0 - ext.size().x);
    ui.painter().galley(egui::pos2(rect.min.x + 42.0, rect.center().y - galley.size().y / 2.0), galley, v.text_color());
    ui.painter().galley(egui::pos2(rect.max.x - 8.0 - ext.size().x, rect.center().y - ext.size().y / 2.0), ext, v.weak_text_color());
    resp
}

/// A large square tile with an icon and a title (the templates of File › New).
pub fn tile(ui: &mut egui::Ui, icon: Icon, title: &str) -> egui::Response {
    let size = egui::vec2(120.0, 92.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
    let v = ui.visuals();
    let stroke = if resp.hovered() { v.widgets.hovered.bg_stroke } else { v.widgets.noninteractive.bg_stroke };
    ui.painter().rect(rect, 6.0, v.faint_bg_color, stroke, egui::StrokeKind::Inside);
    icons::paint(ui.painter(), egui::Rect::from_center_size(egui::pos2(rect.center().x, rect.min.y + 32.0), egui::Vec2::splat(32.0)), icon, v.text_color());
    let galley = ui.painter().layout(title.to_string(), egui::TextStyle::Small.resolve(ui.style()), v.text_color(), size.x - 10.0);
    ui.painter().galley(egui::pos2(rect.center().x - galley.size().x / 2.0, rect.min.y + 56.0), galley, v.text_color());
    resp
}

/// The links and facts below the commands of File › Help: the manual, the system information and the plugins. `facts`: the
/// system information as shown; `copied`: as it is copied, in English for the support. `true`: the bug report is to open.
pub fn help_facts(ui: &mut egui::Ui, facts: &[(&str, String)], copied: &str, plugins: &[openecraft_api::Loaded]) -> bool {
    let heading = |ui: &mut egui::Ui, title: &str| {
        ui.add_space(16.0);
        ui.label(RichText::new(title).strong());
        ui.add_space(4.0);
    };
    heading(ui, tr("Manual and support"));
    let manual = crate::manual::pages().first().map_or(crate::manual::SITE.to_string(), |p| p.address());
    ui.hyperlink_to(tr("Manual on the website"), manual);
    let report = ui.link(tr("Report a bug or ask for support")).clicked();
    ui.hyperlink_to(tr("Ask other users on Discord"), openecraft_ui::bug_report::DISCORD_URL);
    heading(ui, tr("System information"));
    egui::Grid::new("backstage_system").num_columns(2).spacing([16.0, 4.0]).show(ui, |ui| {
        for (name, value) in facts {
            ui.label(RichText::new(*name).strong());
            ui.label(value);
            ui.end_row();
        }
    });
    if icons::text_button(ui, Icon::Copy, tr("Copy the system information")).clicked() {
        ui.ctx().copy_text(copied.to_string());
    }
    heading(ui, tr("Installed plugins"));
    // Those of the program after the others, which are the ones to look for.
    let (own, external): (Vec<_>, Vec<_>) = plugins.iter().partition(|p| matches!(p.origin, openecraft_api::Origin::BuiltIn));
    if external.is_empty() {
        ui.weak(tr("No plugins besides those of the program."));
    }
    for (id, title, list) in [("external", None, &external), ("own", Some(tr_fmt!("Plugins of the program ({})", own.len())), &own)] {
        if list.is_empty() {
            continue;
        }
        let table = |ui: &mut egui::Ui| {
            let cols = [Column::new("plugin", tr("Plugin")), Column::new("version", tr("Version")), Column::new("status", tr("Status"))];
            let mut tbl = Table::new(ui, ("backstage_plugins", id), &cols).max_height(240.0).scrolled();
            let rows: Vec<_> = list
                .iter()
                .map(|p| {
                    (
                        openecraft_api::params::text(&p.info.name),
                        openecraft_api::params::text(&p.info.description),
                        p.info.version.as_str(),
                        if p.enabled { "" } else { tr("Disabled") },
                    )
                })
                .collect();
            if tbl.fit_all_requested() {
                tbl.fit_all_content(ui, |col| -> Vec<&str> {
                    match col {
                        0 => rows.iter().take(500).map(|r| r.0).collect(),
                        1 => rows.iter().take(500).map(|r| r.2).collect(),
                        _ => rows.iter().take(500).map(|r| r.3).collect(),
                    }
                });
            } else if let Some(col) = tbl.auto_size_column() {
                match col {
                    0 => tbl.fit_content(ui, col, rows.iter().map(|r| r.0)),
                    1 => tbl.fit_content(ui, col, rows.iter().map(|r| r.2)),
                    _ => tbl.fit_content(ui, col, rows.iter().map(|r| r.3)),
                }
            }
            let mut order: Vec<usize> = (0..rows.len()).collect();
            if let Some(sort) = tbl.sort() {
                order.sort_by(|&a, &b| {
                    let cell = |i: usize| match sort.column {
                        0 => rows[i].0,
                        1 => rows[i].2,
                        _ => rows[i].3,
                    };
                    sort.compare(cell(a), cell(b))
                });
            }
            tbl.show(ui, order.len(), |_, _| {}, |_, mut row| {
                let r = &rows[order[row.index()]];
                row.col(|ui| {
                    ui.label(r.0).on_hover_text(r.1);
                });
                row.col(|ui| {
                    ui.label(r.2);
                });
                row.col(|ui| {
                    ui.weak(r.3);
                });
            });
        };
        match title {
            Some(title) => drop(egui::CollapsingHeader::new(title).id_salt(id).show(ui, table)),
            None => table(ui),
        }
    }
    report
}

#[cfg(test)]
mod tests;
