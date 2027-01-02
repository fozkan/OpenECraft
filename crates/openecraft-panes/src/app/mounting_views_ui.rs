//! The settings of the views of a mounting layout page in the Properties pane: the list of its views, a view, a
//! dimension of a view and what the page writes. Settings › Mounting layout shows the defaults of the page too.

use super::drawing_ui::color_button;
use openecraft_core::model::{Decimals, DimEnd, DimKind, DimLook, DimRef, DimSide, DimUnit, FaceView, Gap, MountingDefaults, OverallDim, Page, PageKind, Project, TagOrientation};
use openecraft_core::panel::{EnclosureExt, Face};
use openecraft_core::render::{self, face_dims, face_views};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::table::{Column, Table};
use openecraft_ui::ui_kit::fold_group;

/// The width of the box of a setting, and of one of two beside each other.
pub(super) const BOX: f32 = 168.0;
pub(super) const HALF: f32 = 80.0;

/// What the card of a view asks the pane to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Delete,
    /// Selects a dimension of the view.
    Dimension(DimRef),
    /// The page takes the settings of the view or the dimension for all.
    Default,
    /// All views or dimensions selected are to have the settings shown.
    All,
}

/// Where a setting that is not set comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Above {
    Page,
    Program,
}

/// The sizes offered for a length on the page in mm.
struct Sizes<'a> {
    presets: &'static [f32],
    range: std::ops::RangeInclusive<f32>,
    /// A value that is no length, with its name.
    special: Option<(f32, &'a str)>,
    tip: &'a str,
}

const TEXT_SIZES: &[f32] = &[1.8, 2.5, 3.5, 5.0, 7.0];
const LEAST_SIZES: &[f32] = &[1.0, 1.3, 1.8, 2.0, 2.5];
const LINE_DISTANCES: &[f32] = &[4.0, 6.0, 8.0, 10.0, 15.0];
const PLATE_SIZES: &[f32] = &[1.3, 1.6, 2.0, 2.5, 3.5];
const END_SIZES: &[f32] = &[1.5, 2.0, 2.5, 3.5, 5.0];
const GAPS: &[f32] = &[5.0, 10.0, 15.0, 20.0, 30.0];

/// The text of a box: strong what was set by hand.
fn boxed(text: &str, own: bool) -> egui::RichText {
    let text = egui::RichText::new(text);
    if own { text.strong() } else { text }
}

impl Above {
    /// The choice that leaves the setting to the level above, which has `value`.
    fn text(self, value: &str) -> String {
        match self {
            Above::Page => tr_fmt!("Page default ({})", value),
            Above::Program => tr_fmt!("Program default ({})", value),
        }
    }

    /// Chooses the setting `own` among `choices`, or leaves it to the level above, which has `value`.
    fn choice<T: PartialEq + Copy>(self, ui: &mut egui::Ui, id: &str, width: f32, own: &mut Option<T>, value: T, choices: &[(T, &str)]) -> egui::Response {
        let name = |v: T| choices.iter().find(|(c, _)| *c == v).map_or("", |(_, name)| *name);
        let shown = boxed(name(own.unwrap_or(value)), own.is_some());
        let shown = egui::ComboBox::from_id_salt(id).width(width).truncate().selected_text(shown).show_ui(ui, |ui| {
            ui.selectable_value(own, None, self.text(name(value)));
            for (v, name) in choices {
                ui.selectable_value(own, Some(*v), *name);
            }
        });
        shown.response
    }

    /// A length as [`Above::choice`]: among the sizes offered, or typed.
    fn size(self, ui: &mut egui::Ui, id: &str, width: f32, own: &mut Option<f32>, value: f32, of: &Sizes) {
        // What a drag starts from where there is no length yet; no value typed equals it.
        const START: f32 = 10.001;
        let special = |v: f32| of.special.filter(|(s, _)| *s == v).map(|(_, name)| name);
        let text = |v: f32| special(v).map_or_else(|| format!("{v} mm"), str::to_string);
        let now = own.unwrap_or(value);
        let combo = egui::ComboBox::from_id_salt(id).width(width).truncate().selected_text(boxed(&text(now), own.is_some()));
        let shown = combo.close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show_ui(ui, |ui| {
            let mut chosen = None;
            if ui.selectable_label(own.is_none(), self.text(&text(value))).clicked() {
                chosen = Some(None);
            }
            if let Some((v, name)) = of.special {
                if ui.selectable_label(*own == Some(v), name).clicked() {
                    chosen = Some(Some(v));
                }
            }
            ui.separator();
            ui.horizontal(|ui| {
                for v in of.presets {
                    if ui.selectable_label(*own == Some(*v), v.to_string()).clicked() {
                        chosen = Some(Some(*v));
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label(tr("Custom"));
                let none = special(now).is_some();
                let mut v = if none { START } else { now };
                let mut field = egui::DragValue::new(&mut v).speed(0.1).range(of.range.clone()).clamp_existing_to_range(false).max_decimals(1).update_while_editing(false);
                field = if none { field.custom_formatter(|_, _| String::new()) } else { field.suffix(" mm") };
                if ui.add_sized([64.0, ui.spacing().interact_size.y], field).changed() {
                    *own = Some((v * 10.0).round() / 10.0);
                }
            });
            if let Some(v) = chosen {
                *own = v;
                ui.close();
            }
        });
        shown.response.on_hover_text(of.tip);
    }
}

/// What a mounting layout page writes and where its legend stands.
#[derive(Clone, Debug, PartialEq)]
pub struct PageShows {
    pub hide_enclosure_info: bool,
    pub hide_scale: bool,
    pub legend_at: Option<[f32; 2]>,
    pub defaults: MountingDefaults,
}

impl PageShows {
    pub fn of(pg: &Page) -> PageShows {
        PageShows { hide_enclosure_info: pg.hide_enclosure_info, hide_scale: pg.hide_scale, legend_at: pg.tag_legend_at, defaults: pg.mounting_defaults.clone() }
    }

    pub fn of_model(pg: &Page) -> PageShows {
        PageShows { hide_enclosure_info: pg.hide_enclosure_info, hide_scale: pg.hide_scale, legend_at: pg.tag_legend_at, defaults: pg.model.defaults.clone() }
    }
}

pub(super) fn mm<'a>(v: &'a mut f32, name: &str) -> egui::DragValue<'a> {
    egui::DragValue::new(v).speed(1.0).max_decimals(1).prefix(name).suffix(" mm").update_while_editing(false)
}

/// The place of view `i`, which then stands apart from the gaps of its group.
fn place(ui: &mut egui::Ui, page: &MountingDefaults, views: &mut [FaceView], i: usize, names: [&str; 2]) {
    let mut at = views[i].at;
    let changed = [0, 1].map(|axis| ui.add(mm(&mut at[axis], names[axis])).changed());
    if changed.contains(&true) {
        FaceView::move_alone(page, views, i, at);
    }
}

fn scale(ui: &mut egui::Ui, prj: &Project, kind: PageKind, page: &MountingDefaults, views: &mut [FaceView], i: usize) {
    let mut scale = views[i].scale;
    if ui.add(egui::DragValue::new(&mut scale).speed(0.1).range(0.1..=1000.0).clamp_existing_to_range(false).max_decimals(1).prefix("1 : ").update_while_editing(false)).changed() {
        face_views::scale_to(prj, kind, page, views, i, scale);
    }
}

/// The rows of a group of settings: names of one width, so that the boxes of all groups stand below each other.
pub(super) fn rows(ui: &mut egui::Ui, id: &str, body: impl FnOnce(&mut egui::Ui)) {
    egui::Grid::new(id).num_columns(2).min_col_width(96.0).show(ui, body);
}

/// The settings of view `i` of the mounting layout page `pg`; what the user asks for beside them.
pub fn view_card(ui: &mut egui::Ui, prj: &Project, pg: &Page, views: &mut [FaceView], i: usize, count: usize) -> Option<Ask> {
    let mut ask = None;
    let (kind, page) = (pg.kind, &pg.mounting_defaults);
    let found = render::view_enclosure(prj, kind, &views[i]);
    let title = found.map_or_else(|| tr("Enclosure not found").to_string(), |e| format!("{} ({})", e.face_title(views[i].face), e.name));
    let several = count > 1;
    let title = if several { tr_fmt!("{} views selected", count) } else { title };
    header(ui, &title, tr("Delete view (Del)"), &mut ask);
    if several && for_all(ui, tr("Gives all of them the title, visibility, tags, gaps and overall dimensions shown here")) {
        ask = Some(Ask::All);
    }
    let before = views[i].clone();
    fold_group(ui, "mountview", tr("View"), &format!("1 : {}", views[i].scale), false, true, |ui| view_rows(ui, prj, kind, page, views, i, several));
    // What the view shows has another size now: the gaps of its group are kept.
    if views[i].face != before.face || views[i].enclosure != before.enclosure {
        let first = FaceView::group(views, i)[0];
        face_views::arrange(prj, kind, page, views, i, first);
    }
    let Some(e) = render::view_enclosure(prj, kind, &views[i]) else { return ask };
    let above = page.applied(&FaceView::default());
    let summary = title_name(views[i].title.as_deref().or(page.title.as_deref()));
    fold_group(ui, "mounttitle", tr("Title"), &summary, views[i].title.is_some() || views[i].title_height.is_some() || views[i].below_height.is_some() || views[i].title_color.is_some(), true, |ui| {
        rows(ui, "mounttitlerows", |ui| {
            let mut own = views[i].title.take();
            name(ui, &mut own, page.title.as_deref(), Above::Page, &|format| face_views::title_example(prj, pg, views, i, format));
            views[i].title = own;
            name_height(ui, &mut views[i].title_height, &above, Above::Page);
            description(ui, &mut views[i]);
            below_height(ui, &mut views[i].below_height, &above, Above::Page);
            title_color(ui, &mut views[i].title_color, above.title_color);
        });
    });
    let v = &mut views[i];
    fold_group(ui, "mountvisibility", tr("Visibility"), "", false, true, |ui| visibility(ui, v, &above));
    if FaceView::group(views, i).len() > 1 {
        let now = views[i].gaps;
        let mut own = now;
        let summary = gap_summary(page.applied(&views[i]).gaps);
        fold_group(ui, "mountgaps", tr("Group"), &summary, now != [None; 2], false, |ui| {
            rows(ui, "mountgaprows", |ui| gaps(ui, &mut own, above.gaps, Above::Page));
        });
        if own != now {
            face_views::set_gaps(prj, kind, page, views, i, own);
        }
    }
    let shown = page.applied(&views[i]);
    let v = &mut views[i];
    let plates = v.region.is_some() && !v.hide_plates;
    if (!v.hide_tags || plates) && !v.hide_devices {
        let own = v.tag_height.is_some() || v.tag_min.is_some() || v.tag_orientation.is_some() || v.tag_background.is_some() || v.plate_height.is_some();
        fold_group(ui, "mounttags", tr("Tags"), &tag_summary(&shown), own, false, |ui| {
            rows(ui, "mounttagrows", |ui| {
                if !v.hide_tags {
                    tags(ui, Tags { height: &mut v.tag_height, least: &mut v.tag_min, orientation: &mut v.tag_orientation, background: &mut v.tag_background }, &above, Above::Page, true);
                }
                if plates {
                    plate_height(ui, &mut v.plate_height, &above, Above::Page);
                }
            });
        });
    }
    if v.overall {
        let own = [&v.overall_width, &v.overall_height].iter().any(|o| o.side.is_some() || o.offset.is_some());
        fold_group(ui, "mountoverall", tr("Overall dimensions"), &overall_summary(&shown), own, false, |ui| {
            rows(ui, "mountoverallrows", |ui| overalls(ui, &mut v.overall_width, &mut v.overall_height, &above, Above::Page));
        });
    }
    if !v.dims.is_empty() && !several {
        let count = v.dims.len().to_string();
        fold_group(ui, "mountdims", tr("Dimensions"), &count, false, false, |ui| dimensions(ui, v, &mut ask));
    }
    if v.region.is_some() && !several {
        fold_group(ui, "mountcrop", tr("Crop"), &v.detail.clone(), false, false, |ui| crop(ui, e, v));
    }
    // What the page would take is what the view sets itself.
    if !several && page.takes_from(&views[i]) && default_button(ui, tr("The name, gaps, tag settings and places of the overall dimensions this view sets become those of all views of the page")) {
        ask = Some(Ask::Default);
    }
    ask
}

/// What the card of several views or dimensions says of them; whether all are to have what it shows.
pub(super) fn for_all(ui: &mut egui::Ui, tip: &str) -> bool {
    ui.weak(tr("Shows the one clicked last; a change applies to all of them"));
    ui.button(tr("Apply to all")).on_hover_text(tip).clicked()
}

/// Gives the other views selected what changed in view `n` since `before`; without one all its settings.
pub fn give_to_views(prj: &Project, pg: &Page, views: &mut [FaceView], n: usize, others: &[(usize, Option<DimRef>)], before: Option<&FaceView>) {
    let (kind, page, of) = (pg.kind, &pg.mounting_defaults, views[n].clone());
    for (i, _) in others.iter().copied() {
        views[i].take_settings(&of, before);
        if before.is_none_or(|b| b.gaps != of.gaps) && FaceView::group(views, i).len() > 1 && views[i].gaps != of.gaps {
            face_views::set_gaps(prj, kind, page, views, i, of.gaps);
        }
        let Some(before) = before else { continue };
        if before.scale != of.scale && views[i].scale != of.scale {
            face_views::scale_to(prj, kind, page, views, i, of.scale);
        }
        if before.independent != of.independent && views[i].independent != of.independent {
            face_views::set_independent(prj, kind, page, views, i, of.independent);
        }
    }
}

/// Gives the other dimensions selected what changed in dimension `dim` of view `n` since `before`; without one its style.
pub fn give_to_dimensions(views: &mut [FaceView], (n, dim): (usize, DimRef), others: &[(usize, Option<DimRef>)], before: Option<&FaceView>) {
    let mut of = views[n].clone();
    let mut before = before.cloned();
    for (i, other) in others.iter().filter_map(|(i, other)| Some((*i, (*other)?))) {
        views[i].take_dim_settings(other, &mut of, dim, before.as_mut());
    }
}

/// The title of a card with the button that deletes what it shows.
pub(super) fn header(ui: &mut egui::Ui, title: &str, delete: &str, ask: &mut Option<Ask>) {
    let clicked = openecraft_ui::ui_kit::card_header_with(ui, title, |ui| openecraft_ui::icons::button(ui, openecraft_ui::icons::Icon::Delete, delete).clicked());
    if clicked {
        *ask = Some(Ask::Delete);
    }
}

fn view_rows(ui: &mut egui::Ui, prj: &Project, kind: PageKind, page: &MountingDefaults, views: &mut [FaceView], i: usize, several: bool) {
    let all = &prj.layout.enclosures;
    rows(ui, "mountviewrows", |ui| {
        let now = render::view_enclosure(prj, kind, &views[i]);
        if !several && (all.len() > 1 || now.is_none()) {
            ui.label(tr("Enclosure"));
            let mut chosen = now.map(|e| e.id);
            egui::ComboBox::from_id_salt("mountenclosure").width(BOX).truncate().selected_text(now.map_or(tr("Enclosure not found"), |e| e.name.as_str())).show_ui(ui, |ui| {
                for e in all {
                    ui.selectable_value(&mut chosen, Some(e.id), e.name.as_str());
                }
            });
            if let Some(e) = all.iter().find(|e| Some(e.id) == chosen && now.is_none_or(|n| n.id != e.id)) {
                FaceView::show_enclosure(views, i, Some(e.id).filter(|id| Some(*id) != kind.enclosure()), &e.faces());
            }
            ui.end_row();
        }
        let Some(e) = render::view_enclosure(prj, kind, &views[i]) else { return };
        if !several {
            ui.label(tr("Face"));
            let mut face = views[i].face;
            egui::ComboBox::from_id_salt("mountface").width(BOX).truncate().selected_text(e.face_title(face)).show_ui(ui, |ui| {
                for f in e.faces() {
                    ui.selectable_value(&mut face, f, e.face_title(f));
                }
            });
            if face != views[i].face {
                let enclosure = views[i].enclosure;
                views[i].show(enclosure, face);
            }
            ui.end_row();
        }
        ui.label(tr("Scale"));
        scale(ui, prj, kind, page, views, i);
        ui.end_row();
        if several {
            return;
        }
        ui.label(tr("Position"));
        ui.horizontal(|ui| place(ui, page, views, i, ["x ", "y "]));
        ui.end_row();
    });
    let mut independent = views[i].independent;
    if ui.checkbox(&mut independent, tr("Independent")).on_hover_text(tr("The views of an enclosure are dragged together and have one scale and enclosure; this one stands for itself")).changed() {
        face_views::set_independent(prj, kind, page, views, i, independent);
    }
}

pub(super) fn default_button(ui: &mut egui::Ui, tip: &str) -> bool {
    ui.button(tr("Use as page default")).on_hover_text(tip).clicked()
}

pub(super) const DEFAULT: &str = "{default}";
pub(super) const FIELDS: &str = "{default}, {view}, {enclosure}, {scale}";

/// The names offered above a view, with their formats.
fn title_choices() -> [(&'static str, &'static str); 5] {
    [(tr("Automatic"), DEFAULT), (tr("Face name"), "{view}"), (tr("Enclosure and face name"), "{enclosure} - {view}"), (tr("Face name and scale"), "{view} - {scale}"), (tr("No title"), "")]
}

pub(super) fn title_name(format: Option<&str>) -> String {
    let format = format.unwrap_or(DEFAULT);
    title_choices().iter().find(|(_, f)| *f == format).map_or(format, |(name, _)| *name).to_string()
}

/// The name above a view, typed or chosen, or left to the level above, which has `value`; `example`: what a format makes
/// of it.
pub(super) fn name(ui: &mut egui::Ui, own: &mut Option<String>, value: Option<&str>, above: Above, example: &dyn Fn(&str) -> String) {
    ui.label(tr("View name"));
    let shown = title_name(own.as_deref().or(value));
    let combo = egui::ComboBox::from_id_salt("mountname").width(BOX).truncate().selected_text(boxed(&shown, own.is_some()));
    let tip = tr_fmt!("Written above the view; these fields are filled in: {}", FIELDS);
    let shown = combo.close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show_ui(ui, |ui| {
        if ui.selectable_label(own.is_none(), above.text(&title_name(value))).clicked() {
            *own = None;
            ui.close();
        }
        for (name, format) in title_choices() {
            ui.horizontal(|ui| {
                if ui.selectable_label(own.as_deref() == Some(format), name).clicked() {
                    *own = Some(format.to_string());
                    ui.close();
                }
                ui.weak(example(format));
            });
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(tr("Custom"));
            let mut text = own.as_deref().or(value).unwrap_or(DEFAULT).to_string();
            if ui.add(egui::TextEdit::singleline(&mut text).id_salt("mountnametext").desired_width(170.0)).on_hover_text(&tip).changed() {
                *own = Some(text);
            }
        });
    });
    shown.response.on_hover_text(&tip);
    ui.end_row();
}

fn description(ui: &mut egui::Ui, v: &mut FaceView) {
    ui.label(tr("Description"));
    let field = egui::TextEdit::singleline(&mut v.title_below).id_salt("mountbelow").desired_width(BOX);
    ui.add(field).on_hover_text(tr_fmt!("Written below the view; these fields are filled in: {}", FIELDS));
    ui.end_row();
}

pub(super) fn name_height(ui: &mut egui::Ui, own: &mut Option<f32>, value: &FaceView, above: Above) {
    ui.label(tr("Name height"));
    let tip = tr("Text height of the name above the view on the page; Automatic: made to fit the view");
    above.size(ui, "mountnameheight", BOX, own, value.title_height.unwrap_or_default(), &Sizes { presets: TEXT_SIZES, range: 0.5..=20.0, special: Some((0.0, tr("Automatic"))), tip });
    ui.end_row();
}

pub(super) fn below_height(ui: &mut egui::Ui, own: &mut Option<f32>, value: &FaceView, above: Above) {
    ui.label(tr("Description height"));
    let tip = tr("Text height of the description below the view on the page");
    above.size(ui, "mountbelowheight", BOX, own, value.below_height.unwrap_or(MountingDefaults::BELOW_HEIGHT), &Sizes { presets: TEXT_SIZES, range: 0.5..=20.0, special: None, tip });
    ui.end_row();
}

/// The colour of the name and of the description.
pub(super) fn title_color(ui: &mut egui::Ui, own: &mut Option<[u8; 3]>, value: Option<[u8; 3]>) {
    ui.label(tr("Colour"));
    color_button(ui, own, value);
    ui.end_row();
}

pub(super) fn plate_height(ui: &mut egui::Ui, own: &mut Option<f32>, value: &FaceView, above: Above) {
    ui.label(tr("Legend plates"));
    let tip = tr("Text height of the legend plates under the devices on the page");
    above.size(ui, "mountplateheight", BOX, own, value.plate_height.unwrap_or(MountingDefaults::PLATE_HEIGHT), &Sizes { presets: PLATE_SIZES, range: 0.5..=20.0, special: None, tip });
    ui.end_row();
}

/// What the view shows.
fn visibility(ui: &mut egui::Ui, v: &mut FaceView, above: &FaceView) {
    let hidden = |ui: &mut egui::Ui, hidden: &mut bool, text: &str, tip: &str| {
        let mut shown = !*hidden;
        let r = ui.checkbox(&mut shown, text);
        if !tip.is_empty() {
            r.on_hover_text(tip);
        }
        *hidden = !shown;
    };
    egui::Grid::new("mountvisible").num_columns(2).spacing([16.0, 4.0]).show(ui, |ui| {
        hidden(ui, &mut v.hide_devices, tr("Devices"), "");
        hidden(ui, &mut v.hide_tags, tr("Tags"), "");
        ui.end_row();
        hidden(ui, &mut v.hide_profiles, tr("Rails and ducts"), "");
        ui.add_enabled_ui(!v.hide_tags && !v.hide_devices, |ui| {
            hidden(ui, &mut v.own_tags, tr("Legend"), tr("Devices too small for their tag show a number, listed in a legend at the right; off: they show the tag itself, made to fit"));
        });
        ui.end_row();
        let none = v.overall_width.side.or(above.overall_width.side) == Some(DimSide::None) && v.overall_height.side.or(above.overall_height.side) == Some(DimSide::None);
        let mut shown = v.overall && !none;
        if ui.checkbox(&mut shown, tr("Overall dimensions")).on_hover_text(tr("The width and height of what the view shows dimensioned")).changed() {
            v.overall = shown;
            if none {
                (v.overall_width.side, v.overall_height.side) = (Some(DimSide::Near), Some(DimSide::Near));
            }
        }
        if v.face == Face::Plate {
            ui.checkbox(&mut v.door_outline, tr("Door outline")).on_hover_text(tr("The door and its devices dashed over the mounting plate"));
        } else if v.face == Face::Door {
            ui.checkbox(&mut v.door_inside, tr("Inside")).on_hover_text(tr("The inside of the door, mirrored, with its cable ducts shown solid"));
        }
        ui.end_row();
        // Only a part of a face is large enough for them.
        if v.region.is_some() && !(v.face == Face::Door && v.door_inside) {
            ui.add_enabled_ui(!v.hide_devices, |ui| {
                hidden(ui, &mut v.hide_plates, tr("Legend plates"), tr("The labels under the devices with their property Legend plate text"));
            });
            ui.end_row();
        }
    });
}

/// How the device tags are written.
pub(super) struct Tags<'a> {
    pub(super) height: &'a mut Option<f32>,
    pub(super) least: &'a mut Option<f32>,
    pub(super) orientation: &'a mut Option<TagOrientation>,
    pub(super) background: &'a mut Option<bool>,
}

fn orientations() -> [(TagOrientation, &'static str); 3] {
    [(TagOrientation::Automatic, tr("Automatic")), (TagOrientation::Horizontal, tr("Horizontal")), (TagOrientation::Vertical, tr("Vertical"))]
}

fn backgrounds() -> [(bool, &'static str); 2] {
    [(false, tr("Transparent")), (true, tr("Filled"))]
}

/// A length on the page as its box shows it.
fn size_text(v: Option<f32>, special: &str) -> String {
    v.filter(|v| *v > 0.0).map_or_else(|| special.to_string(), |v| format!("{v} mm"))
}

pub(super) fn tag_summary_of(height: Option<f32>, orientation: Option<TagOrientation>) -> String {
    let turn = orientations().into_iter().find(|(o, _)| Some(*o) == orientation).map_or("", |(_, name)| name);
    format!("{}, {turn}", size_text(height, tr("Automatic")))
}

fn tag_summary(v: &FaceView) -> String {
    tag_summary_of(v.tag_height, v.tag_orientation)
}

/// The settings of the device tags; `value`: those of the level above.
pub(super) fn tags(ui: &mut egui::Ui, own: Tags, value: &FaceView, above: Above, default_bg: bool) {
    ui.label(tr("Height"));
    let tip = tr("Text height of the device tags on the page; Automatic: by the size of the device");
    above.size(ui, "mounttagheight", BOX, own.height, value.tag_height.unwrap_or_default(), &Sizes { presets: TEXT_SIZES, range: 0.5..=20.0, special: Some((0.0, tr("Automatic"))), tip });
    ui.end_row();
    ui.label(tr("Smallest height"));
    let tip = tr("A tag that does not fit its device is made as small as this before a number takes its place");
    above.size(ui, "mounttagleast", BOX, own.least, value.tag_min.unwrap_or(MountingDefaults::TAG_MIN), &Sizes { presets: LEAST_SIZES, range: 0.5..=20.0, special: None, tip });
    ui.end_row();
    ui.label(tr("Orientation"));
    let r = above.choice(ui, "mounttagturn", BOX, own.orientation, value.tag_orientation.unwrap_or_default(), &orientations());
    r.on_hover_text(tr("Automatic: horizontal where the tag fits its device, else vertical, else a number of the legend"));
    ui.end_row();
    ui.label(tr("Tag background"));
    let r = above.choice(ui, "mounttagbg", BOX, own.background, value.tag_background.unwrap_or(default_bg), &backgrounds());
    r.on_hover_text(tr("Transparent: tag text directly over the device; Filled: white plate behind the tag"));
    ui.end_row();
}

pub(super) fn gap_summary(gaps: [Option<Gap>; 2]) -> String {
    let text = |gap: Option<Gap>| match gap {
        Some(Gap::Mm(mm)) => format!("{mm} mm"),
        _ => tr("As placed").to_string(),
    };
    format!("{} / {}", text(gaps[0]), text(gaps[1]))
}

/// The room between the views of an enclosure; `value`: that of the level above.
pub(super) fn gaps(ui: &mut egui::Ui, own: &mut [Option<Gap>; 2], value: [Option<Gap>; 2], above: Above) {
    let tip = tr("Room between the views of the enclosure on the page, the same at every scale; As placed: they stand where they were put");
    for (axis, (name, id)) in [(tr("Horizontal gap"), "mountgapx"), (tr("Vertical gap"), "mountgapy")].into_iter().enumerate() {
        ui.label(name);
        let mut mm = own[axis].map(f32::from);
        let of = Sizes { presets: GAPS, range: 0.0..=1000.0, special: Some((f32::from(Gap::Placed), tr("As placed"))), tip };
        above.size(ui, id, BOX, &mut mm, value[axis].unwrap_or_default().into(), &of);
        own[axis] = mm.map(Gap::from);
        ui.end_row();
    }
}

/// The names of the sides of the overall width and height.
pub(super) fn sides() -> [[&'static str; 2]; 2] {
    [[tr("Bottom"), tr("Top")], [tr("Left"), tr("Right")]]
}

pub(super) fn overall_summary_of(w: &OverallDim, h: &OverallDim) -> String {
    let side = |of: &OverallDim, names: [&'static str; 2]| match of.side {
        Some(DimSide::Far) => names[1],
        Some(DimSide::None) => tr("None"),
        _ => names[0],
    };
    let [width, height] = sides();
    format!("{}, {}", side(w, width), side(h, height))
}

fn overall_summary(v: &FaceView) -> String {
    overall_summary_of(&v.overall_width, &v.overall_height)
}

/// The side and the distance of an overall dimension beside each other; `value`: those of the level above.
pub(super) fn overall(ui: &mut egui::Ui, title: &str, id: &str, own: &mut OverallDim, value: &OverallDim, above: Above, names: [&str; 2]) {
    ui.label(title);
    ui.horizontal(|ui| {
        let choices = [(DimSide::Near, names[0]), (DimSide::Far, names[1]), (DimSide::None, tr("None"))];
        let side = value.side.unwrap_or_default();
        above.choice(ui, id, HALF, &mut own.side, side, &choices).on_hover_text(tr("Side of the view the dimension stands at"));
        if own.side.unwrap_or(side) != DimSide::None {
            let of = Sizes { presets: LINE_DISTANCES, range: 0.0..=200.0, special: None, tip: tr("Distance of the dimension line on the page") };
            above.size(ui, &format!("{id}offset"), HALF, &mut own.offset, value.offset.unwrap_or(OverallDim::OFFSET), &of);
        }
    });
    ui.end_row();
}

pub(super) fn overalls(ui: &mut egui::Ui, width: &mut OverallDim, height: &mut OverallDim, value: &FaceView, above: Above) {
    let names = sides();
    overall(ui, tr("Width"), "mountwidth", width, &value.overall_width, above, names[0]);
    overall(ui, tr("Height"), "mountheight", height, &value.overall_height, above, names[1]);
}

fn units() -> [(DimUnit, &'static str); 5] {
    DimUnit::ALL.map(|u| (u, if u == DimUnit::None { tr("No unit") } else { u.symbol() }))
}

pub fn line_end_title(end: DimEnd) -> &'static str {
    line_ends().into_iter().find(|(e, _)| *e == end).map_or("", |(_, title)| title)
}

fn line_ends() -> [(DimEnd, &'static str); 6] {
    DimEnd::ALL.map(|e| {
        let name = match e {
            DimEnd::Filled => tr("Filled arrow"),
            DimEnd::Closed => tr("Closed arrow"),
            DimEnd::Open => tr("Open arrow"),
            DimEnd::Oblique => tr("Oblique stroke"),
            DimEnd::Dot => tr("Dot"),
            DimEnd::None => tr("None"),
        };
        (e, name)
    })
}

fn look_summary(look: &DimLook) -> String {
    let unit = units().into_iter().find(|(u, _)| *u == look.unit.unwrap_or_default()).map_or("", |(_, name)| name);
    format!("{}, {unit}", size_text(look.height, tr("Automatic")))
}

/// The look of dimensions in rows of a grid but for their text; `value`: that of the level above.
fn look(ui: &mut egui::Ui, own: &mut DimLook, value: &DimLook, above: Above) {
    ui.label(tr("Text height"));
    let of = Sizes { presets: TEXT_SIZES, range: 0.5..=20.0, special: Some((0.0, tr("Automatic"))), tip: tr("Text height on the page; Automatic: the usual one") };
    above.size(ui, "mountdimheight", BOX, &mut own.height, value.height.unwrap_or_default(), &of);
    ui.end_row();
    ui.label(tr("Decimals"));
    let mut places = vec![(Decimals::Auto, tr("Automatic"))];
    places.extend(["0", "1", "2", "3"].into_iter().enumerate().map(|(n, name)| (Decimals::Places(n as u8), name)));
    above.choice(ui, "mountdimdecimals", BOX, &mut own.decimals, value.decimals.unwrap_or_default(), &places);
    ui.end_row();
    ui.label(tr("Unit"));
    above.choice(ui, "mountdimunit", BOX, &mut own.unit, value.unit.unwrap_or_default(), &units());
    ui.end_row();
    ui.label(tr("Line end"));
    let end = value.end.unwrap_or_default();
    above.choice(ui, "mountdimend", BOX, &mut own.end, end, &line_ends());
    ui.end_row();
    if own.end.unwrap_or(end) != DimEnd::None {
        ui.label(tr("Line end size"));
        let of = Sizes { presets: END_SIZES, range: 0.5..=20.0, special: None, tip: tr("Length of the arrows or strokes on the page; arrows that do not fit stand outside") };
        above.size(ui, "mountdimendsize", BOX, &mut own.end_size, value.end_size.unwrap_or(DimLook::END_SIZE), &of);
        ui.end_row();
    }
    ui.label(tr("Colour"));
    color_button(ui, &mut own.color, value.color);
    ui.end_row();
}

/// What the views and dimensions of a page take without a setting of their own.
pub fn defaults_editor(ui: &mut egui::Ui, own: &mut MountingDefaults, open: bool) {
    defaults_editor_for(ui, own, open, false);
}

pub fn defaults_editor_for(ui: &mut egui::Ui, own: &mut MountingDefaults, open: bool, is_model: bool) {
    let mut value = MountingDefaults::default().applied(&FaceView::default());
    value.tag_background = Some(!is_model);
    let shown = own.applied(&FaceView::default());
    let above = Above::Program;
    let summary = format!("{}, {}", title_name(own.title.as_deref()), gap_summary(shown.gaps));
    fold_group(ui, "mountdefaultviews", tr("Default: views"), &summary, own.title.is_some() || own.title_height.is_some() || own.below_height.is_some() || own.title_color.is_some() || own.gaps != [None; 2], open, |ui| {
        rows(ui, "mountdefaultviewrows", |ui| {
            name(ui, &mut own.title, None, above, &|_| String::new());
            name_height(ui, &mut own.title_height, &value, above);
            below_height(ui, &mut own.below_height, &value, above);
            title_color(ui, &mut own.title_color, value.title_color);
            gaps(ui, &mut own.gaps, value.gaps, above);
        });
    });
    let set = own.tag_height.is_some() || own.tag_min.is_some() || own.tag_orientation.is_some() || own.tag_background.is_some() || own.plate_height.is_some();
    fold_group(ui, "mountdefaulttags", tr("Default: tags"), &tag_summary(&shown), set, open, |ui| {
        rows(ui, "mountdefaulttagrows", |ui| {
            tags(ui, Tags { height: &mut own.tag_height, least: &mut own.tag_min, orientation: &mut own.tag_orientation, background: &mut own.tag_background }, &value, above, !is_model);
            plate_height(ui, &mut own.plate_height, &value, above);
        });
    });
    let set = own.overall_width != OverallDim::default() || own.overall_height != OverallDim::default();
    fold_group(ui, "mountdefaultoverall", tr("Default: overall dimensions"), &overall_summary(&shown), set, open, |ui| {
        rows(ui, "mountdefaultoverallrows", |ui| overalls(ui, &mut own.overall_width, &mut own.overall_height, &value, above));
    });
    let summary = look_summary(&own.look);
    fold_group(ui, "mountdefaultlook", tr("Default: dimension style"), &summary, own.look != DimLook::default(), open, |ui| {
        rows(ui, "mountdefaultlookrows", |ui| look(ui, &mut own.look, &DimLook::default(), above));
    });
}

/// The part of the face the view shows.
fn crop(ui: &mut egui::Ui, e: &openecraft_core::panel::Enclosure, v: &mut FaceView) {
    let Some([x, y, w, h]) = &mut v.region else { return };
    let (fw, fh) = e.view_size(v.face);
    rows(ui, "mountcroprows", |ui| {
        ui.label(tr("Position")).on_hover_text(tr("Measured in real mm from the top left corner of the face"));
        ui.horizontal(|ui| {
            ui.add(mm(x, "x ").range(0.0..=(fw - 1.0).max(0.0)));
            ui.add(mm(y, "y ").range(0.0..=(fh - 1.0).max(0.0)));
        });
        ui.end_row();
        ui.label(tr("Size"));
        ui.horizontal(|ui| {
            ui.add(mm(w, "").range(1.0..=fw.max(1.0))).on_hover_text(tr("Width"));
            ui.add(mm(h, "").range(1.0..=fh.max(1.0))).on_hover_text(tr("Height"));
        });
        ui.end_row();
        ui.label(tr("Detail letter"));
        ui.add(egui::TextEdit::singleline(&mut v.detail).id_salt("mountdetail").desired_width(40.0)).on_hover_text(tr("Frames the region with this letter in the other views of the face; empty: no frame"));
        ui.end_row();
    });
    if ui.button(tr("Remove crop")).on_hover_text(tr("The view shows the whole face again")).clicked() {
        v.region = None;
        v.detail.clear();
    }
}

/// The dimensions the view has of its own.
fn dimensions(ui: &mut egui::Ui, v: &mut FaceView, ask: &mut Option<Ask>) {
    let mut gone = None;
    for (n, dim) in v.dims.iter().enumerate() {
        ui.horizontal(|ui| {
            if ui.selectable_label(false, format!("{:.1} mm", face_dims::length(dim))).on_hover_text(tr("Shows the settings of the dimension")).clicked() {
                *ask = Some(Ask::Dimension(DimRef::Own(n)));
            }
            if openecraft_ui::icons::button(ui, openecraft_ui::icons::Icon::Delete, tr("Delete dimension")).clicked() {
                gone = Some(n);
            }
        });
    }
    if let Some(n) = gone {
        v.remove_dim(DimRef::Own(n));
    }
}

/// Shared dimension card body for both mounting layout and 3D model view dimensions.
pub(super) fn dimension_card_for(
    ui: &mut egui::Ui,
    page: &MountingDefaults,
    overall_width: &mut OverallDim,
    overall_height: &mut OverallDim,
    dims: &mut [openecraft_core::model::FaceDim],
    which: DimRef,
    count: usize,
) -> Option<Ask> {
    let mut ask = None;
    let title = match which {
        DimRef::Width => tr("Overall width"),
        DimRef::Height => tr("Overall height"),
        DimRef::Own(_) => tr("Dimension"),
    };
    let several = count > 1;
    let title = if several { tr_fmt!("{} dimensions selected", count) } else { title.to_string() };
    header(ui, &title, tr("Delete dimension (Del)"), &mut ask);
    if several && for_all(ui, tr("Gives all of them the style shown here")) {
        ask = Some(Ask::All);
    }
    let above = page.applied(&FaceView::default());
    fold_group(ui, "mountdimension", tr("Dimension"), "", false, true, |ui| {
        rows(ui, "mountdimensionrows", |ui| {
            let [width, height] = sides();
            match which {
                DimRef::Width => overall(ui, tr("Side"), "mountwidth", overall_width, &above.overall_width, Above::Page, width),
                DimRef::Height => overall(ui, tr("Side"), "mountheight", overall_height, &above.overall_height, Above::Page, height),
                DimRef::Own(n) => {
                    let Some(dim) = dims.get_mut(n) else { return };
                    if !several {
                        ui.label(tr("Direction"));
                        let kinds = [(DimKind::Horizontal, tr("Horizontal")), (DimKind::Vertical, tr("Vertical")), (DimKind::Aligned, tr("Aligned"))];
                        let now = kinds.iter().find(|(kind, _)| *kind == dim.kind).map_or("", |(_, name)| *name);
                        egui::ComboBox::from_id_salt("mountdimkind").width(BOX).selected_text(now).show_ui(ui, |ui| {
                            for (kind, name) in kinds {
                                let mut turned = dim.clone();
                                turned.kind = kind;
                                ui.add_enabled_ui(face_dims::length(&turned) > 0.0, |ui| ui.selectable_value(&mut dim.kind, kind, name));
                            }
                        });
                        ui.end_row();
                    }
                    ui.label(tr("Distance"));
                    ui.add(egui::DragValue::new(&mut dim.offset).speed(0.5).max_decimals(1).suffix(" mm").update_while_editing(false)).on_hover_text(tr("Distance of the dimension line on the page"));
                    ui.end_row();
                    if !several {
                        ui.label(tr("Length"));
                        ui.label(format!("{:.1} mm", face_dims::length(dim)));
                        ui.end_row();
                    }
                }
            }
            let own = match which {
                DimRef::Width => Some(&mut overall_width.look),
                DimRef::Height => Some(&mut overall_height.look),
                DimRef::Own(n) => dims.get_mut(n).map(|d| &mut d.look),
            };
            let Some(own) = own else { return };
            ui.label(tr("Text"));
            ui.add(egui::TextEdit::singleline(&mut own.text).id_salt("mountdimtext").desired_width(BOX)).on_hover_text(tr("Shown instead of the length; empty: the length"));
            ui.end_row();
        });
    });
    let own = match which {
        DimRef::Width => Some(&mut overall_width.look),
        DimRef::Height => Some(&mut overall_height.look),
        DimRef::Own(n) => dims.get_mut(n).map(|d| &mut d.look),
    };
    let Some(own) = own else { return ask };
    let set = |l: &DimLook| *l != DimLook { text: l.text.clone(), ..DimLook::default() };
    let shown = DimLook { height: own.height.or(page.look.height), unit: own.unit.or(page.look.unit), ..DimLook::default() };
    fold_group(ui, "mountdimstyle", tr("Style"), &look_summary(&shown), set(own), true, |ui| {
        rows(ui, "mountdimstylerows", |ui| look(ui, own, &page.look, Above::Page));
    });
    if !several && set(own) && default_button(ui, tr("The style this dimension sets becomes that of all dimensions of the page")) {
        ask = Some(Ask::Default);
    }
    ask
}

/// The settings of a dimension of a view; what the user asks for beside them.
pub fn dimension_card(ui: &mut egui::Ui, page: &MountingDefaults, v: &mut FaceView, which: DimRef, count: usize) -> Option<Ask> {
    dimension_card_for(ui, page, &mut v.overall_width, &mut v.overall_height, &mut v.dims, which, count)
}

/// The faces a view can be added of, the enclosure of the page first; what was chosen: enclosure, face and door inside.
pub fn add_view_menu(ui: &mut egui::Ui, prj: &Project, kind: PageKind) -> Option<(u64, Face, bool)> {
    let mut all: Vec<_> = prj.layout.enclosures.iter().collect();
    all.sort_by_key(|e| Some(e.id) != kind.enclosure());
    let several = all.len() > 1;
    let mut add = None;
    for e in all {
        let mut entries = |ui: &mut egui::Ui| {
            for face in e.faces() {
                if ui.button(e.face_title(face)).clicked() {
                    add = Some((e.id, face, false));
                    ui.close();
                }
                if face == Face::Door && ui.button(tr("Door (inside)")).clicked() {
                    add = Some((e.id, Face::Door, true));
                    ui.close();
                }
            }
        };
        if several {
            ui.menu_button(e.name.as_str(), entries);
        } else {
            entries(ui);
        }
    }
    add
}

/// The views of a mounting layout page with their place and scale, to change them; the view clicked.
pub fn view_list(ui: &mut egui::Ui, prj: &Project, pg: &Page, views: &mut [FaceView]) -> Option<usize> {
    let (kind, page) = (pg.kind, &pg.mounting_defaults);
    let mut clicked = None;
    let cols = [
        Column::new("view", tr("View")),
        Column::new("x", "x"),
        Column::new("y", "y"),
        Column::new("scale", tr("Scale")),
    ];
    let mut table = Table::new(ui, "mountviews", &cols).max_height(240.0);
    let names: Vec<String> = (0..views.len()).map(|i| {
        let e = render::view_enclosure(prj, kind, &views[i]);
        let mut name = e.map_or_else(|| tr("Enclosure not found").to_string(), |e| {
            let face = if views[i].face == Face::Door && views[i].door_inside { tr("Door (inside)").to_string() } else { e.face_title(views[i].face) };
            format!("{} {face}", e.name)
        });
        if !views[i].detail.is_empty() {
            name = format!("{} - {name}", views[i].detail);
        }
        name
    }).collect();
    let xs: Vec<String> = views.iter().map(|v| format!("{:.1}", v.at[0])).collect();
    let ys: Vec<String> = views.iter().map(|v| format!("{:.1}", v.at[1])).collect();
    let scales: Vec<String> = views.iter().map(|v| format!("{:.1}", v.scale)).collect();
    if table.fit_all_requested() {
        table.fit_all_content(ui, |col| -> Vec<&str> {
            match col {
                0 => names.iter().take(500).map(String::as_str).collect(),
                1 => xs.iter().take(500).map(String::as_str).collect(),
                2 => ys.iter().take(500).map(String::as_str).collect(),
                _ => scales.iter().take(500).map(String::as_str).collect(),
            }
        });
    } else if let Some(col) = table.auto_size_column() {
        match col {
            0 => table.fit_content(ui, col, names.iter().map(String::as_str)),
            1 => table.fit_content(ui, col, xs.iter().map(String::as_str)),
            2 => table.fit_content(ui, col, ys.iter().map(String::as_str)),
            _ => table.fit_content(ui, col, scales.iter().map(String::as_str)),
        }
    }
    let mut order: Vec<usize> = (0..views.len()).collect();
    if let Some(sort) = table.sort() {
        order.sort_by(|&a, &b| {
            let cell = |i: usize| match sort.column {
                0 => names[i].as_str(),
                1 => xs[i].as_str(),
                2 => ys[i].as_str(),
                _ => scales[i].as_str(),
            };
            sort.compare(cell(a), cell(b))
        });
    }
    table.hold_order(ui, &mut order);
    table.show(ui, order.len(), |_, _| {}, |_, mut row| {
        let i = order[row.index()];
        row.col(|ui| {
            if ui.selectable_label(false, &names[i]).on_hover_text(&names[i]).clicked() {
                clicked = Some(i);
            }
        });
        let mut at = views[i].at;
        let mut moved = false;
        row.col(|ui| {
            ui.push_id(i, |ui| {
                moved |= ui.add(mm(&mut at[0], "")).changed();
            });
        });
        row.col(|ui| {
            ui.push_id(i, |ui| {
                moved |= ui.add(mm(&mut at[1], "")).changed();
            });
        });
        if moved {
            FaceView::move_alone(page, views, i, at);
        }
        row.col(|ui| {
            ui.push_id(i, |ui| {
                scale(ui, prj, kind, page, views, i);
            });
        });
    });
    clicked
}

/// [`page_options`] on the page `pg` itself, whose views follow its gaps.
pub fn page_settings(ui: &mut egui::Ui, prj: &Project, pg: &mut Page, application: &MountingDefaults) {
    let before = PageShows::of(pg);
    let mut shows = before.clone();
    page_options(ui, &mut shows, application);
    if shows.defaults.gaps != before.defaults.gaps {
        face_views::arrange_all(prj, pg.kind, &shows.defaults, &mut pg.mounting_views);
    }
    (pg.hide_enclosure_info, pg.hide_scale, pg.tag_legend_at) = (shows.hide_enclosure_info, shows.hide_scale, shows.legend_at);
    pg.mounting_defaults = shows.defaults;
}

/// What the page writes, where its legend stands and what its views take from it; `application`: what new pages get.
pub fn page_options(ui: &mut egui::Ui, shows: &mut PageShows, application: &MountingDefaults) {
    page_options_for(ui, shows, application, false);
}

pub(super) fn page_options_for(ui: &mut egui::Ui, shows: &mut PageShows, application: &MountingDefaults, is_model: bool) {
    fold_group(ui, "mountpage", tr("Page"), "", false, true, |ui| {
        let texts = [
            (&mut shows.hide_enclosure_info, tr("Enclosure info"), tr("The line at the bottom with the name, part and size of the enclosures")),
            (&mut shows.hide_scale, tr("Show scale"), tr("Writes the scale of the views on the page")),
        ];
        for (hidden, text, tip) in texts {
            let mut shown = !*hidden;
            ui.checkbox(&mut shown, text).on_hover_text(tip);
            *hidden = !shown;
        }
        if shows.legend_at.is_some() && ui.button(tr("Legend at the right")).on_hover_text(tr("The legend of the numbers stands at the right edge again")).clicked() {
            shows.legend_at = None;
        }
    });
    defaults_editor_for(ui, &mut shows.defaults, false, is_model);
    ui.horizontal_wrapped(|ui| {
        let tip = if is_model {
            tr("Takes the defaults of new model view pages from Settings › Model view")
        } else {
            tr("Takes the defaults of new mounting layout pages from Settings › Mounting layout")
        };
        if ui.add_enabled(shows.defaults != *application, egui::Button::new(tr("Apply application defaults"))).on_hover_text(tip).clicked() {
            shows.defaults = application.clone();
        }
        let tip = tr("The page has the defaults of the program again");
        if ui.add_enabled(shows.defaults != MountingDefaults::default(), egui::Button::new(tr("Reset"))).on_hover_text(tip).clicked() {
            shows.defaults = MountingDefaults::default();
        }
    });
}
