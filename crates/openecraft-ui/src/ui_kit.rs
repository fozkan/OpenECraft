//! Cards, chips, toolbars, segmented tabs and table headers shared by the panes and dialogs of
//! the editor, the parts manager and the website, drawn with the tones of [`crate::style`].

use egui::{Color32, CornerRadius, Frame, Margin, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use crate::icons::{self, Icon};
use openecraft_i18n::tr;
use crate::style::{self, Level};

/// Elevated tonal card with a 1 px border and calm inner spacing.
pub fn card<R>(ui: &mut Ui, body: impl FnOnce(&mut Ui) -> R) -> R {
    let s = style::tones(ui.visuals());
    let margin = style::card_margin(ui.spacing());
    Frame::new()
        .fill(s.card)
        .stroke(Stroke::new(1.0, s.card_border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(margin)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            // Not below the density of the shell (`style::Density`).
            let gap = ui.spacing().item_spacing.y.max(6.0);
            ui.spacing_mut().item_spacing.y = gap;
            let v = ui.visuals_mut();
            let r = CornerRadius::same(5);
            v.widgets.inactive.corner_radius = r;
            v.widgets.hovered.corner_radius = r;
            v.widgets.active.corner_radius = r;
            v.widgets.open.corner_radius = r;
            body(ui)
        })
        .inner
}

/// A [`card`] `width` wide, for cards side by side: in a row a card alone takes the whole width
/// and lays its contents out as the row does.
pub fn card_column<R>(ui: &mut Ui, width: f32, body: impl FnOnce(&mut Ui) -> R) -> R {
    ui.vertical(|ui| {
        ui.set_width(width);
        card(ui, body)
    })
    .inner
}

/// Bold section title at the top of a tonal card.
pub fn card_header(ui: &mut Ui, title: &str) {
    ui.label(RichText::new(title).strong());
}

/// Bold section title on the left with a right-aligned action inside a card header.
pub fn card_header_with<R>(ui: &mut Ui, title: &str, right: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).strong());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), right).inner
    })
    .inner
}

/// A part of a card that folds; whether it is open is remembered. Closed, its header shows `summary`, strong with `own`:
/// something in it was set by hand.
pub fn fold_group(ui: &mut Ui, id: &str, title: &str, summary: &str, own: bool, open: bool, body: impl FnOnce(&mut Ui)) {
    let id = ui.make_persistent_id(id);
    let state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, open);
    let closed = !state.is_open();
    let mut clicked = false;
    let mut header = state.show_header(ui, |ui| {
        clicked = ui.add(egui::Label::new(RichText::new(title).strong()).selectable(false).sense(Sense::click())).clicked();
        if closed && !summary.is_empty() {
            let text = if own { RichText::new(summary).strong() } else { RichText::new(summary).weak() };
            clicked |= ui.add(egui::Label::new(text).selectable(false).truncate().sense(Sense::click())).clicked();
        }
    });
    if clicked {
        header.toggle();
    }
    header.body_unindented(|ui| {
        body(ui);
        ui.add_space(4.0);
    });
}

/// Hero identity card: vector icon in a soft tinted box, title, subtitle and optional tag chip.
pub fn identity_header<R>(
    ui: &mut Ui,
    icon: Icon,
    title: &str,
    subtitle: &str,
    tag: Option<&str>,
    extra: impl FnOnce(&mut Ui) -> R,
) -> R {
    let s = style::tones(ui.visuals());
    card(ui, |ui| {
        ui.horizontal(|ui| {
            let side = ui.spacing().interact_size.y + 8.0;
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
            ui.painter().rect_filled(rect, CornerRadius::same(6), s.accent_soft);
            icons::paint(ui.painter(), rect.shrink(side * 3.0 / 14.0), icon, s.accent_fg);
            ui.add_space(2.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(RichText::new(title).strong());
                if !subtitle.is_empty() {
                    ui.label(RichText::new(subtitle).small().weak());
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let r = extra(ui);
                if let Some(tag) = tag.filter(|t| !t.is_empty()) {
                    chip_mono(ui, tag);
                }
                r
            })
            .inner
        })
        .inner
    })
}

/// Pill chip for monospace identifiers such as device tags or page paths.
pub fn chip_mono(ui: &mut Ui, text: &str) {
    let s = style::tones(ui.visuals());
    Frame::new()
        .fill(s.chip_bg)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).small().monospace().strong().color(s.chip_text));
        });
}

/// Subtle pill chip for short status badges.
pub fn chip(ui: &mut Ui, text: &str) {
    let s = style::tones(ui.visuals());
    Frame::new()
        .fill(s.accent_soft)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(7, 1))
        .show(ui, |ui| {
            ui.label(RichText::new(text).small().color(s.accent_fg));
        });
}

/// Soft tonal filter chip with a subtle 1 px accent border while active.
pub fn severity_chip(ui: &mut Ui, level: Level, text: &str, active: bool) -> egui::Response {
    let dark = ui.visuals().dark_mode;
    let s = style::tones(ui.visuals());
    let c = style::colors(dark);
    let (bg, fg) = match level {
        Level::Error => (s.error_bg, c.error),
        Level::Warning => (s.warning_bg, c.warning),
        Level::Ok => (s.ok_bg, c.ok),
        Level::Info => (s.chip_bg, s.chip_text),
    };
    let fill = if active { bg } else { Color32::TRANSPARENT };
    let text_color = if active { fg } else { ui.visuals().text_color() };
    let stroke = if active { Stroke::new(1.0, fg) } else { Stroke::new(1.0, s.card_border) };
    let btn = egui::Button::new(RichText::new(text).small().color(text_color))
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(10));
    ui.add(btn)
}

/// Segmented pill tab bar with horizontal scroll fallback in narrow panes.
pub fn segmented_tabs<T: Copy + PartialEq>(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    tabs: &[(T, &str)],
    active: &mut T,
) {
    let tabs: Vec<(T, &str, &str)> = tabs.iter().map(|&(val, title)| (val, title, "")).collect();
    segmented_tabs_with_tips(ui, id_salt, &tabs, active);
}

/// [`segmented_tabs`] with the tooltip of each tab (empty: none).
pub fn segmented_tabs_with_tips<T: Copy + PartialEq>(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    tabs: &[(T, &str, &str)],
    active: &mut T,
) {
    let s = style::tones(ui.visuals());
    let normal = ui.visuals().text_color();
    Frame::new()
        .fill(s.header)
        .corner_radius(CornerRadius::same(7))
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            egui::ScrollArea::horizontal()
                .id_salt(id_salt)
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        let padding = ui.spacing().button_padding.max(Vec2::new(8.0, 3.0));
                        ui.spacing_mut().button_padding = padding;
                        for &(val, title, tip) in tabs {
                            let selected = *active == val;
                            let text = if selected {
                                RichText::new(title).small().strong().color(s.tab_active_fg)
                            } else {
                                RichText::new(title).small().color(normal)
                            };
                            let fill = if selected { s.tab_active_bg } else { Color32::TRANSPARENT };
                            let btn = egui::Button::new(text)
                                .fill(fill)
                                .stroke(Stroke::NONE)
                                .corner_radius(CornerRadius::same(5));
                            let enabled = ui.is_enabled();
                            let mut r = ui.add(btn);
                            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, selected, title));
                            if !tip.is_empty() {
                                r = r.on_hover_text(tip);
                            }
                            if r.clicked() {
                                *active = val;
                            }
                        }
                    });
                });
        });
}

/// Subtle tonal top toolbar container for list/table panes.
pub fn toolbar<R>(ui: &mut Ui, body: impl FnOnce(&mut Ui) -> R) -> R {
    let s = style::tones(ui.visuals());
    let margin = style::toolbar_margin(ui.spacing());
    let r = Frame::new()
        .fill(s.card)
        .stroke(Stroke::new(1.0, s.card_border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(margin)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            body(ui)
        })
        .inner;
    ui.add_space(ui.spacing().item_spacing.y);
    r
}

/// A row of one line filled from the right: the buttons at its end first, then what takes the
/// rest of the width. A right-to-left layout of its own would be as high as the space left.
pub fn row_from_right<R>(ui: &mut Ui, body: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), body).inner).inner
}

/// A table as a grid whose first row is a [`table_header`]: that row on the `header` surface,
/// every other row below it on `row_alt`.
pub fn table(id_salt: impl std::hash::Hash + std::fmt::Debug) -> egui::Grid {
    egui::Grid::new(id_salt).with_row_color(|row, style| {
        let s = style::tones(&style.visuals);
        match row {
            0 => Some(s.header),
            r if r % 2 == 0 => Some(s.row_alt),
            _ => None,
        }
    })
}

/// The header row of a [`table`], one title per column (empty: none), as high as a row of the
/// density (`interact_size.y`). Ends the row; returns the rect of its cells.
pub fn table_header(ui: &mut Ui, titles: &[&str]) -> egui::Rect {
    let h = ui.spacing().interact_size.y;
    let font = egui::TextStyle::Body.resolve(ui.style());
    let color = ui.visuals().strong_text_color();
    let mut row = egui::Rect::NOTHING;
    for &title in titles {
        let g = ui.painter().layout_no_wrap(title.to_string(), font.clone(), color);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(g.size().x, h.max(g.size().y)), Sense::hover());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ColumnHeader, true, title));
        ui.painter().galley(egui::pos2(rect.left(), rect.center().y - g.size().y / 2.0), g, color);
        row = row.union(rect);
    }
    ui.end_row();
    row
}

/// Floating dialog frame with a crisp border and soft elevation.
pub fn floating_frame(style: &egui::Style) -> Frame {
    let v = &style.visuals;
    let s = style::tones(v);
    let shadow = if v.dark_mode {
        egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(150) }
    } else {
        egui::Shadow { offset: [0, 6], blur: 20, spread: 0, color: Color32::from_black_alpha(45) }
    };
    Frame::window(style)
        .fill(v.panel_fill)
        .stroke(Stroke::new(1.0, s.card_border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(10))
        .shadow(shadow)
}

/// Hairline horizontal divider inside a card.
pub fn hairline(ui: &mut Ui) {
    let s = style::tones(ui.visuals());
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), Sense::hover());
    let y = rect.center().y;
    ui.painter().line_segment([egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)], Stroke::new(1.0, s.card_border));
}

/// Compact clickable summary button that expands a detail block below.
pub fn collapse_toggle(ui: &mut Ui, id: egui::Id, summary: &str, badge: &str, highlight_badge: bool) -> bool {
    let mut open: bool = ui.data_mut(|d| d.get_temp(id)).unwrap_or(false);
    let s = style::tones(ui.visuals());
    let h = ui.spacing().interact_size.y.max(22.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width().max(120.0), h), Sense::click());
    if resp.clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_temp(id, open));
    }
    let enabled = ui.is_enabled();
    resp.widget_info(|| egui::WidgetInfo::selected(egui::accesskit::Role::DisclosureTriangle, enabled, open, summary));
    // Also the look while the keyboard is on it.
    let look = *ui.style().interact(&resp);
    ui.painter().rect_filled(rect, CornerRadius::same(5), look.weak_bg_fill);
    ui.painter().rect_stroke(rect, CornerRadius::same(5), look.bg_stroke, StrokeKind::Inside);
    let icon = if open { Icon::ChevronDown } else { Icon::ChevronRight };
    let icon_rect = egui::Rect::from_min_size(egui::pos2(rect.left() + 6.0, rect.center().y - 6.0), Vec2::splat(12.0));
    icons::paint(ui.painter(), icon_rect, icon, ui.visuals().weak_text_color());
    let font = egui::TextStyle::Body.resolve(ui.style());
    let text_color = if highlight_badge { ui.visuals().text_color() } else { ui.visuals().weak_text_color() };
    ui.painter().text(egui::pos2(rect.left() + 22.0, rect.center().y), egui::Align2::LEFT_CENTER, summary, font.clone(), text_color);
    if !badge.is_empty() {
        let small = egui::TextStyle::Small.resolve(ui.style());
        let (bg, fg) = if highlight_badge { (s.chip_bg, s.chip_text) } else { (s.accent_soft, s.accent_fg) };
        let g = ui.painter().layout_no_wrap(badge.to_string(), small, fg);
        let bw = g.size().x + 12.0;
        let bh = (g.size().y + 2.0).min(rect.height() - 4.0);
        let brect = egui::Rect::from_min_size(egui::pos2(rect.right() - bw - 4.0, rect.center().y - bh / 2.0), Vec2::new(bw, bh));
        ui.painter().rect_filled(brect, CornerRadius::same(8), bg);
        ui.painter().galley(egui::pos2(brect.left() + 6.0, brect.center().y - g.size().y / 2.0), g, fg);
    }
    open
}

/// The widest a single-line text field grows to show its text ([`field_width`]), px.
pub const FIELD_MAX_WIDTH: f32 = 480.0;

/// The width of a single-line text field that shows `text` whole: at least `min`, growing with
/// the text up to [`FIELD_MAX_WIDTH`] (or `min` when that is wider) and the room left.
pub fn field_width(ui: &Ui, text: &str, min: f32) -> f32 {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let text_width = ui.fonts_mut(|f| f.layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER).size().x);
    // The margin of the field and room for the cursor behind the last character.
    let wanted = text_width + 2.0 * ui.spacing().button_padding.x + 12.0;
    let max = FIELD_MAX_WIDTH.min(ui.available_width()).max(min);
    wanted.clamp(min, max)
}

/// A single-line text field at least `min` wide that grows with its text ([`field_width`]).
pub fn text_field<'t>(ui: &Ui, text: &'t mut String, min: f32) -> egui::TextEdit<'t> {
    let width = field_width(ui, text, min);
    egui::TextEdit::singleline(text).desired_width(width)
}

/// The colours the menu of [`color_button`] offers: greys, then strong colours.
const COLORS: [[u8; 3]; 12] = [
    [0, 0, 0], [96, 96, 96], [160, 160, 160], [255, 255, 255], [200, 30, 30], [235, 120, 0],
    [240, 200, 0], [0, 140, 60], [0, 160, 180], [0, 80, 200], [120, 50, 170], [130, 80, 40],
];

/// A button with the colour of an item and its name. Its menu has "Default" (none: the item is drawn in `default`), a
/// small palette and the colour picker. Gives whether the colour changed.
pub fn color_button(ui: &mut Ui, color: &mut Option<[u8; 3]>, default: Color32) -> bool {
    paint_button(ui, None, None, color, (default, tr("Default")), false)
}

/// A [`color_button`] for an outline or a fill, whose menu also has "None" when `drawn` is given: it is not drawn then.
/// Any colour draws it again. `locked` says why "None" cannot be chosen now. `varies`: it stands for several items with
/// different colours; then every choice counts as a change, also the one of the colour it is given. `default`: the colour
/// without one of its own and what the menu calls it.
pub fn paint_button(ui: &mut Ui, drawn: Option<&mut bool>, locked: Option<&str>, color: &mut Option<[u8; 3]>, (default, default_name): (Color32, &str), varies: bool) -> bool {
    let rgb = |c: [u8; 3]| Color32::from_rgb(c[0], c[1], c[2]);
    let swatch = |ui: &Ui, rect: egui::Rect, fill: Color32| {
        ui.painter().rect(rect, 2.0, fill, ui.visuals().widgets.noninteractive.fg_stroke, StrokeKind::Inside);
    };
    let can_be_none = drawn.is_some();
    let mut always = true;
    let drawn = drawn.unwrap_or(&mut always);
    let before = (*drawn, *color);
    let mut picked = false;
    let name = match color {
        _ if varies => tr("(several)").to_string(),
        _ if !*drawn => tr("None").to_string(),
        None => default_name.to_string(),
        Some([r, g, b]) => format!("#{r:02X}{g:02X}{b:02X}"),
    };
    let size = Vec2::splat(12.0);
    // The room of the swatch is part of the text.
    let button = ui.add(egui::Button::new((egui::Atom::custom(egui::IdSalt::new("swatch"), size), name.as_str())).min_size(Vec2::new(96.0, 0.0)));
    let at = egui::pos2(button.rect.left() + ui.spacing().button_padding.x + size.x / 2.0, button.rect.center().y);
    let rect = egui::Rect::from_center_size(at, size);
    if varies {
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "?", egui::FontId::proportional(12.0), ui.visuals().text_color());
    } else if *drawn {
        swatch(ui, rect, color.map_or(default, rgb));
    } else {
        swatch(ui, rect, Color32::TRANSPARENT);
        let (cross, stroke) = (rect.shrink(3.0), Stroke::new(1.0, ui.visuals().weak_text_color()));
        ui.painter().line_segment([cross.left_bottom(), cross.right_top()], stroke);
        ui.painter().line_segment([cross.left_top(), cross.right_bottom()], stroke);
    }
    egui::Popup::menu(&button).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        if can_be_none {
            let none = ui.add_enabled(locked.is_none(), egui::Button::selectable(!varies && !*drawn, tr("None")));
            if none.on_disabled_hover_text(locked.unwrap_or_default()).clicked() {
                *drawn = false;
                picked = true;
                ui.close();
            }
        }
        if ui.selectable_label(!varies && *drawn && color.is_none(), default_name).clicked() {
            (*drawn, *color) = (true, None);
            picked = true;
            ui.close();
        }
        for row in COLORS.chunks(6) {
            ui.horizontal(|ui| {
                for &c in row {
                    let (rect, response) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
                    swatch(ui, rect, rgb(c));
                    if (!varies && *drawn && *color == Some(c)) || response.hovered() {
                        ui.painter().rect_stroke(rect, 2.0, Stroke::new(2.0, ui.visuals().selection.bg_fill), StrokeKind::Outside);
                    }
                    if response.clicked() {
                        (*drawn, *color) = (true, Some(c));
                        picked = true;
                        ui.close();
                    }
                }
            });
        }
        ui.collapsing(tr("Custom"), |ui| {
            let mut picked = color.map_or(default, rgb);
            if egui::color_picker::color_picker_color32(ui, &mut picked, egui::color_picker::Alpha::Opaque) {
                (*drawn, *color) = (true, Some([picked.r(), picked.g(), picked.b()]));
            }
        });
    });
    (varies && picked) || (*drawn, *color) != before
}

/// The line widths of ISO 128 the menu of [`width_button`] offers, mm.
const LINE_WIDTHS: [f32; 9] = [0.13, 0.18, 0.25, 0.35, 0.5, 0.7, 1.0, 1.4, 2.0];

/// A button with the line width of an item (mm). Its menu has the default (0: the item is drawn that wide) by its name, the usual
/// widths with a line of each and a field for any other. Gives whether the width changed; `varies` as in [`paint_button`].
pub fn width_button(ui: &mut Ui, width: &mut f32, (default, default_name): (f32, &str), varies: bool) -> bool {
    let sample = |ui: &Ui, right: f32, y: f32, w: f32| {
        // 1 mm is 4 px here, so that the usual widths differ.
        ui.painter().hline(right - 36.0..=right, y, Stroke::new((w * 4.0).clamp(0.5, 8.0), ui.visuals().text_color()));
    };
    let before = *width;
    let mut picked = false;
    let name = if varies { tr("(several)").to_string() } else if *width > 0.0 { format!("{width} mm") } else { default_name.to_string() };
    let button = ui.add(egui::Button::new(name).right_text("").min_size(Vec2::new(124.0, 0.0)));
    if !varies {
        sample(ui, button.rect.right() - 8.0, button.rect.center().y, if *width > 0.0 { *width } else { default });
    }
    egui::Popup::menu(&button).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.set_min_width(140.0);
        if ui.selectable_label(!varies && *width <= 0.0, format!("{default_name} ({default} mm)")).clicked() {
            *width = 0.0;
            picked = true;
            ui.close();
        }
        for w in LINE_WIDTHS {
            let row = ui.selectable_label(!varies && *width == w, format!("{w} mm"));
            sample(ui, row.rect.right() - 8.0, row.rect.center().y, w);
            if row.clicked() {
                *width = w;
                picked = true;
                ui.close();
            }
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(tr("Custom"));
            let mut own = if *width > 0.0 { *width } else { default };
            if ui.add(egui::DragValue::new(&mut own).speed(0.05).range(0.01..=10.0).clamp_existing_to_range(false).max_decimals(2).suffix(" mm")).changed() {
                *width = own;
            }
        });
    });
    (varies && picked) || *width != before
}

/// A button with the line type of an item, one of `types`: its name and its pattern in mm (strokes positive, gaps
/// negative, a dot 0; empty: solid). The button and each row of its menu show a line of the type. Gives whether another
/// one was chosen; `varies` as in [`paint_button`].
pub fn line_type_button(ui: &mut Ui, chosen: &mut usize, types: &[(String, &[f32])], varies: bool) -> bool {
    let sample = |ui: &Ui, right: f32, y: f32, pattern: &[f32]| {
        // Two patterns of the longest type fit; 1 mm is 4 px as in [`width_button`].
        let (left, stroke) = (right - 80.0, Stroke::new(1.5, ui.visuals().text_color()));
        if !pattern.iter().any(|v| *v < 0.0) {
            ui.painter().hline(left..=right, y, stroke);
            return;
        }
        let mut x = left;
        for v in pattern.iter().cycle() {
            if x >= right {
                break;
            }
            let length = if *v == 0.0 { 1.5 } else { v.abs() * 4.0 };
            if *v >= 0.0 {
                ui.painter().hline(x..=(x + length).min(right), y, stroke);
            }
            x += length;
        }
    };
    let before = *chosen;
    let mut picked = false;
    let Some((name, pattern)) = types.get(*chosen) else { return false };
    let button = ui.add(egui::Button::new(if varies { tr("(several)") } else { name.as_str() }).right_text("").min_size(Vec2::new(190.0, 0.0)));
    if !varies {
        sample(ui, button.rect.right() - 8.0, button.rect.center().y, pattern);
    }
    egui::Popup::menu(&button).show(|ui| {
        ui.set_min_width(206.0);
        for (i, (name, pattern)) in types.iter().enumerate() {
            let row = ui.selectable_label(!varies && *chosen == i, name);
            sample(ui, row.rect.right() - 8.0, row.rect.center().y, pattern);
            if row.clicked() {
                *chosen = i;
                picked = true;
                ui.close();
            }
        }
    });
    (varies && picked) || *chosen != before
}

#[cfg(test)]
mod tests;
