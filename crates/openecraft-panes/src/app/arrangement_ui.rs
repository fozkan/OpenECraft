//! The settings of a placed property (its arrangement), grouped as in the architecture:
//! text, format, text box, alignment box, value and unit, position.

use openecraft_core::model::*;
use openecraft_i18n::{tr, tr_fmt};

/// What the settings of one text can refer to.
pub struct Context<'a> {
    /// Keys of the other placed properties of the symbol (to dock to).
    pub others: &'a [String],
    /// Names of the layers of the project.
    pub layers: &'a [String],
    /// Language codes of the project, the source language first.
    pub languages: &'a [String],
    /// Connection points of the symbol.
    pub pins: usize,
}

pub fn pick<T: Copy + PartialEq>(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, value: &mut T, options: &[(T, String)]) {
    let shown = options.iter().find(|o| o.0 == *value).map(|o| o.1.clone()).unwrap_or_default();
    egui::ComboBox::from_id_salt(id).selected_text(shown).width(110.0).show_ui(ui, |ui| {
        for (v, name) in options {
            ui.selectable_value(value, *v, name);
        }
    });
}

pub fn number(ui: &mut egui::Ui, value: &mut f32, range: std::ops::RangeInclusive<f32>, suffix: &str) {
    ui.add(egui::DragValue::new(value).range(range).clamp_existing_to_range(false).speed(0.1).suffix(suffix));
}

/// The settings of the placed property `i`, in groups the user opens as needed.
pub fn settings(ui: &mut egui::Ui, i: usize, title: &str, pp: &mut PlacedProp, cx: &Context) {
    let id = |name: &str| ("arrangement", i, name.to_string());
    egui::CollapsingHeader::new(tr_fmt!("Arrangement of {}", title)).id_salt(id("all")).show(ui, |ui| {
        egui::CollapsingHeader::new(tr("Text")).id_salt(id("text")).show(ui, |ui| {
            text_rows(ui, &i.to_string(), &mut pp.text, cx.layers, Some(&mut pp.name));
        });
        egui::CollapsingHeader::new(tr("Format")).id_salt(id("format")).show(ui, |ui| {
            egui::Grid::new(id("format grid")).num_columns(2).show(ui, |ui| {
                ui.label(tr("Alignment"));
                ui.horizontal(|ui| {
                    let v = [
                        (PropVAlign::Top, tr("Top").to_string()),
                        (PropVAlign::Middle, tr("Middle").to_string()),
                        (PropVAlign::Baseline, tr("Baseline").to_string()),
                        (PropVAlign::Bottom, tr("Bottom").to_string()),
                    ];
                    pick(ui, id("valign"), &mut pp.format.valign, &v);
                    super::properties_ui::anchor_combo(ui, id("anchor"), &mut pp.anchor);
                });
                ui.end_row();
                ui.label(tr("Angle"));
                number(ui, &mut pp.format.angle, -360.0..=360.0, "\u{b0}");
                ui.end_row();
                ui.label(tr("Line spacing"));
                number(ui, &mut pp.format.line_spacing, 0.1..=10.0, "");
                ui.end_row();
                ui.label(tr("Gap between docked texts"));
                number(ui, &mut pp.format.dock_gap, 0.0..=100.0, " mm");
                ui.end_row();
                ui.label(tr("Languages"));
                languages(ui, id("languages"), &mut pp.format.languages, cx.languages);
                ui.end_row();
            });
        });
        egui::CollapsingHeader::new(tr("Text box")).id_salt(id("box")).show(ui, |ui| {
            egui::Grid::new(id("box grid")).num_columns(2).show(ui, |ui| {
                ui.label(tr("Size"));
                let sizes = [(PropBoxSize::Project, tr("Project margin").to_string()), (PropBoxSize::Fitted, tr("Fitted to the text").to_string())];
                pick(ui, id("box size"), &mut pp.text_box.size, &sizes);
                ui.end_row();
                ui.label(tr("Frame"));
                ui.horizontal(|ui| {
                    ui.checkbox(&mut pp.text_box.frame, tr("Frame"));
                    ui.checkbox(&mut pp.text_box.fill, tr("Fill"));
                    ui.checkbox(&mut pp.text_box.leader, tr("Leader line"));
                });
                ui.end_row();
            });
        });
        egui::CollapsingHeader::new(tr("Alignment box")).id_salt(id("fit")).show(ui, |ui| {
            egui::Grid::new(id("fit grid")).num_columns(2).show(ui, |ui| {
                ui.label(tr("Width"));
                number(ui, &mut pp.fit.width, 0.0..=1000.0, " mm");
                ui.end_row();
                ui.label(tr("Height"));
                number(ui, &mut pp.fit.height, 0.0..=1000.0, " mm");
                ui.end_row();
                ui.label("");
                ui.vertical(|ui| {
                    ui.checkbox(&mut pp.fit.join_lines, tr("Remove line breaks"));
                    ui.checkbox(&mut pp.fit.no_hyphen, tr("No hyphenation"));
                    ui.checkbox(&mut pp.fit.shrink, tr("Shrink to fit"));
                });
                ui.end_row();
            });
        });
        egui::CollapsingHeader::new(tr("Value and unit")).id_salt(id("value")).show(ui, |ui| {
            egui::Grid::new(id("value grid")).num_columns(2).show(ui, |ui| {
                ui.label(tr("Unit"));
                ui.add(egui::TextEdit::singleline(&mut pp.value.unit).hint_text(tr("(unit of the property)")).desired_width(110.0));
                ui.end_row();
                ui.label(tr("Decimal places"));
                ui.horizontal(|ui| {
                    let mut set = pp.value.decimals.is_some();
                    if ui.checkbox(&mut set, "").changed() {
                        pp.value.decimals = set.then_some(2);
                    }
                    if let Some(n) = pp.value.decimals.as_mut() {
                        ui.add(egui::DragValue::new(n).range(0..=12).clamp_existing_to_range(false));
                    }
                });
                ui.end_row();
                ui.label("");
                ui.checkbox(&mut pp.value.blank_zero, tr("Zero as blank"));
                ui.end_row();
                ui.label(tr("Date format"));
                let dates = [
                    (DateFormat::Iso, tr("Year-month-day").to_string()),
                    (DateFormat::Dmy, tr("Day.month.year").to_string()),
                    (DateFormat::Mdy, tr("Month/day/year").to_string()),
                ];
                pick(ui, id("date"), &mut pp.value.date, &dates);
                ui.end_row();
            });
        });
        position_group(ui, i, pp, cx);
    });
}

/// The rows of the text settings (font, width factor, style, colour, layer, visibility)
/// of a text, which `scope` tells from the others of the page; `name` is the "property
/// name shown" flag of a placed property.
pub fn text_rows(ui: &mut egui::Ui, scope: &str, text: &mut PropText, layers: &[String], name: Option<&mut bool>) {
    let id = |what: &str| ("arrangement text", scope.to_string(), what.to_string());
    egui::Grid::new(id("grid")).num_columns(2).show(ui, |ui| {
        ui.label(tr("Font"));
        let fonts = [(PropFont::Default, tr("Default").to_string()), (PropFont::Mono, tr("Monospace").to_string())];
        pick(ui, id("font"), &mut text.font, &fonts);
        ui.end_row();
        ui.label(tr("Width factor"));
        number(ui, &mut text.width_factor, WIDTH_FACTOR, "");
        ui.end_row();
        ui.label(tr("Style"));
        ui.horizontal(|ui| {
            ui.checkbox(&mut text.bold, tr("Bold"));
            ui.checkbox(&mut text.italic, tr("Italic"));
            ui.checkbox(&mut text.underline, tr("Underline"));
        });
        ui.end_row();
        ui.label(tr("Colour"));
        ui.horizontal(|ui| {
            let mut own = text.color.is_some();
            if ui.checkbox(&mut own, tr("Own colour")).changed() {
                text.color = own.then_some([0, 0, 0]);
            }
            if let Some(c) = text.color.as_mut() {
                ui.color_edit_button_srgb(c);
            }
        });
        ui.end_row();
        ui.label(tr("Layer"));
        let mut options: Vec<(String, String)> = vec![(String::new(), tr("(none)").to_string())];
        options.extend(layers.iter().map(|l| (l.clone(), l.clone())));
        let shown = options.iter().find(|o| o.0 == text.layer).map_or_else(|| text.layer.clone(), |o| o.1.clone());
        egui::ComboBox::from_id_salt(id("layer")).selected_text(shown).width(110.0).show_ui(ui, |ui| {
            for (v, name) in &options {
                ui.selectable_value(&mut text.layer, v.clone(), name);
            }
        });
        ui.end_row();
        ui.label(tr("Visibility"));
        ui.horizontal(|ui| {
            let mut shown = !text.hidden;
            if ui.checkbox(&mut shown, tr("Visible")).changed() {
                text.hidden = !shown;
            }
            if let Some(name) = name {
                ui.checkbox(name, tr("Property name shown"));
            }
        });
        ui.end_row();
    });
}

/// The entry of a text the symbol draws itself (the connection point designations or the
/// contact image): none draws it as without an arrangement. The contact image cannot be
/// turned (`turnable`).
pub fn arranged(ui: &mut egui::Ui, id: &str, title: &str, entry: &mut Option<ArrangedText>, turnable: bool, layers: &[String]) {
    let key = |name: &str| ("arranged", id.to_string(), name.to_string());
    egui::CollapsingHeader::new(title).id_salt(key("all")).default_open(entry.is_some()).show(ui, |ui| {
        let mut own = entry.is_some();
        if ui.checkbox(&mut own, tr("Own arrangement")).changed() {
            *entry = own.then(ArrangedText::default);
        }
        let Some(at) = entry.as_mut() else { return };
        egui::Grid::new(key("grid")).num_columns(2).show(ui, |ui| {
            ui.label(tr("Size"));
            number(ui, &mut at.size, 0.0..=10.0, " mm");
            ui.end_row();
            if turnable {
                ui.label(tr("Angle"));
                number(ui, &mut at.angle, -360.0..=360.0, "\u{b0}");
                ui.end_row();
            }
            ui.label(tr("Offset"));
            ui.horizontal(|ui| {
                number(ui, &mut at.offset.x, -500.0..=500.0, " mm");
                number(ui, &mut at.offset.y, -500.0..=500.0, " mm");
            });
            ui.end_row();
        });
        text_rows(ui, id, &mut at.text, layers, None);
    });
}

pub fn position_group(ui: &mut egui::Ui, i: usize, pp: &mut PlacedProp, cx: &Context) {
    let id = |name: &str| ("arrangement", i, name.to_string());
    egui::CollapsingHeader::new(tr("Position")).id_salt(id("position")).show(ui, |ui| {
        egui::Grid::new(id("position grid")).num_columns(2).show(ui, |ui| {
            ui.label(tr("Docked to"));
            let was_docked = pp.position.dock.is_some();
            docking(ui, i, &mut pp.position.dock, cx.others);
            if !was_docked && pp.position.dock.is_some() {
                pp.offset = openecraft_core::geom::p(0.0, 0.0);
            }
            ui.end_row();
            ui.label(tr("Centred docked texts"));
            ui.add(egui::DragValue::new(&mut pp.position.centring).range(0..=3).clamp_existing_to_range(false));
            ui.end_row();
            ui.label(tr("Base point"));
            base_point(ui, id("base"), &mut pp.position.base, cx.pins);
            ui.end_row();
            ui.label(tr("Offset"));
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut pp.offset.x).speed(0.1).suffix(" mm"));
                ui.add(egui::DragValue::new(&mut pp.offset.y).speed(0.1).suffix(" mm"));
            });
            ui.end_row();
            ui.label("");
            ui.vertical(|ui| {
                ui.checkbox(&mut pp.position.x_from_column, tr("X from the column of the page path"));
                ui.checkbox(&mut pp.position.y_from_row, tr("Y from the row of the page path"));
            });
            ui.end_row();
        });
    });
}

/// The languages a text can be limited to, with their titles: `codes` are those of the project.
pub fn language_options(codes: &[String]) -> Vec<(PropLanguages, String)> {
    use openecraft_core::translation::{DIALOG, DISPLAY};
    let mut options: Vec<(PropLanguages, String)> = vec![
        (PropLanguages::Source, tr("Project languages").to_string()),
        (PropLanguages::Stacked, tr("Stacked").to_string()),
        (PropLanguages::SideBySide, tr("Side by side").to_string()),
        (PropLanguages::Neutral, tr("Language-neutral").to_string()),
    ];
    options.extend(codes.iter().map(|c| (PropLanguages::One(c.clone()), c.clone())));
    options.push((PropLanguages::One(DIALOG.into()), tr("Language of the user interface").to_string()));
    options.extend(DISPLAY.iter().zip(1..).map(|(d, n)| (PropLanguages::One(d.to_string()), tr_fmt!("Display language {}", n))));
    options
}

/// The choice of the languages of a text.
pub fn languages(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, value: &mut PropLanguages, codes: &[String]) {
    let options = language_options(codes);
    let shown = options.iter().find(|o| o.0 == *value).map_or_else(String::new, |o| o.1.clone());
    egui::ComboBox::from_id_salt(id).selected_text(shown).width(130.0).show_ui(ui, |ui| {
        for (v, name) in &options {
            ui.selectable_value(value, v.clone(), name);
        }
    });
}

pub fn docking(ui: &mut egui::Ui, i: usize, dock: &mut Option<Dock>, others: &[String]) {
    ui.horizontal(|ui| {
        let shown = dock.as_ref().map_or_else(|| tr("(not docked)").to_string(), |d| d.to.clone());
        egui::ComboBox::from_id_salt(("arrangement", i, "dock")).selected_text(shown).width(130.0).show_ui(ui, |ui| {
            if ui.selectable_label(dock.is_none(), tr("(not docked)")).clicked() {
                *dock = None;
            }
            for key in others {
                if ui.selectable_label(dock.as_ref().is_some_and(|d| d.to == *key), key).clicked() {
                    let side = dock.as_ref().map_or(DockSide::Below, |d| d.side);
                    *dock = Some(Dock { to: key.clone(), side });
                }
            }
        });
        if let Some(d) = dock.as_mut() {
            let sides = [
                (DockSide::Above, tr("Above").to_string()),
                (DockSide::Below, tr("Below").to_string()),
                (DockSide::Left, tr("Left").to_string()),
                (DockSide::Right, tr("Right").to_string()),
            ];
            pick(ui, ("arrangement", i, "dock side"), &mut d.side, &sides);
        }
    });
}

pub fn base_point(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, base: &mut PropBase, pins: usize) {
    let mut options = vec![(PropBase::Insertion, tr("Insertion point").to_string()), (PropBase::Centre, tr("Middle of the symbol").to_string())];
    options.extend((0..pins).map(|k| (PropBase::Pin(k), tr_fmt!("Connection point {}", k + 1))));
    let shown = options.iter().find(|o| o.0 == *base).map_or_else(String::new, |o| o.1.clone());
    egui::ComboBox::from_id_salt(id).selected_text(shown).width(130.0).show_ui(ui, |ui| {
        for (v, name) in &options {
            ui.selectable_value(base, *v, name);
        }
    });
}
