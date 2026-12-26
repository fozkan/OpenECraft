//! Engineering windows: macros, terminal strips, PLC overview and marking.

use openecraft_ui::icons::{self, Icon};
use openecraft_i18n::{tr, tr_fmt};
use crate::editor::{EguiDraw, Palette};
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::macros::Macro;
use openecraft_core::properties::PropDef;
use openecraft_core::model::*;
use openecraft_core::ops::Clip;
use openecraft_core::render::{self, Draw, Ink};
use openecraft_core::marking::{self, Category, Column, Scheme};
use openecraft_core::{plc, strips, symbols};
use egui::{vec2, RichText};
use std::collections::BTreeMap;

pub mod steps;
use steps::{Open, Step};

#[derive(Default)]
pub struct EngineeringUi {
    pub show_macros: bool,
    pub macro_filter: String,
    /// The macro list as the tree of the Insert center (`insert_center::macro_tree`).
    pub macro_tree: crate::insert_center::CatalogCache,
    /// Name of the selected macro.
    pub macro_sel: Option<String>,
    /// Placeholder values for the next insertion.
    pub macro_values: BTreeMap<String, String>,
    /// Macro waiting for its name (save dialog) and the variant to save it as.
    pub saving: Option<Macro>,
    /// Macro to insert once the question about its missing property definitions is answered.
    pub accepting: Option<(Macro, Vec<PropDef>)>,
    pub saving_variant: String,
    /// Variant of the selected macro.
    pub macro_variant: String,
    pub show_strips: bool,
    pub show_potentials: bool,
    pub strip: String,
    /// The tag typed for a new terminal strip (New terminal strip dialog).
    pub new_strip: Option<String>,
    pub show_plc: bool,
    pub card: String,
    pub show_revisions: bool,
    pub show_marking: bool,
}

pub enum MacroAction {
    Insert(usize),
    Delete(usize),
    DeleteVariant(usize, String),
    Export,
    Import,
    /// The outdated boxes of the macro given, of every macro without one.
    UpdateBoxes(Option<String>),
    GotoBox(usize, u64),
    SaveBox(steps::BoxAt),
    RemoveBox(steps::BoxAt),
}

/// Scaled drawing of a macro's items.
pub fn clip_preview(ui: &mut egui::Ui, prj: &Project, clip: &Clip, size: egui::Vec2) {
    let (resp, painter) = ui.allocate_painter(size, egui::Sense::hover());
    let pal = Palette::new(ui.visuals().dark_mode);
    painter.rect_filled(resp.rect, 4.0, pal.paper);
    let b = clip.drawing_bounds().expand(4.0);
    if !b.is_valid() {
        return;
    }
    let zoom = ((size.x - 8.0) / b.width()).min((size.y - 8.0) / b.height()).min(4.0);
    let origin = resp.rect.center() - vec2(b.center().x, b.center().y) * zoom;
    let mut d = EguiDraw { painter: &painter, origin, zoom, pal: &pal, force: None, mirror: None, textures: None, links: Vec::new() };
    for w in &clip.wires {
        d.line(w.a, w.b, render::WIRE_W, Ink::Wire, false);
    }
    for s in &clip.shapes {
        render::draw_shape(&mut d, s, Ink::Line);
    }
    for s in &clip.symbols {
        if let Some(def) = clip.symbol(prj,&s.sym) {
            render::draw_symbol(&mut d, &def, s, Ink::Line);
        }
    }
    for t in &clip.texts {
        d.text(t.pos, t.text.lines().next().unwrap_or(""), t.size, symbols::Anchor::Left, render::VAnchor::Middle, Ink::Text);
    }
}

/// A click of the scheme editor, run as one undo step ([`steps::Step::Scheme`]).
#[derive(Clone, Debug, PartialEq)]
pub enum SchemeClick {
    /// The scheme of this name is used for the export.
    Select(String),
    /// A new project scheme (a copy of the selected one), selected.
    Copy(Scheme),
    /// The project scheme of this name is removed.
    Remove(String),
    /// The project scheme as it was drawn and as the click left it (separator, options, markers, columns).
    Set(Scheme, Scheme),
    /// A column of the scheme (by its code) moved before another one (none: to the end).
    Move { scheme: String, column: String, before: Option<String> },
}

/// Why the clicks of the scheme editor that run the commands of the wiring plugin are unavailable.
pub fn wiring_off() -> &'static str {
    tr("The plugin of wiring is switched off")
}

/// Choice of the labeling scheme and editing of the project's own schemes, drawn on `s`, a copy of the project's
/// settings: the name typed is written into `s` (an open edit), every click is handed back to run as a step. A scheme
/// of a standard is shown read only.
/// `commands`: the commands of the wiring plugin are there; the clicks that run them are greyed out otherwise.
#[allow(clippy::too_many_lines)]
pub fn scheme_editor(ui: &mut egui::Ui, prj: &Project, s: &mut marking::Settings, commands: bool) -> Option<SchemeClick> {
    let all = marking::schemes(prj);
    let current = marking::scheme(prj, None).unwrap_or_default();
    let title = |name: &str| prj.shadowed("labeling_scheme", name).map_or_else(|| name.to_string(), |standard| tr_fmt!("{} (standard {})", name, standard));
    let shadowed = prj.shadowed("labeling_scheme", &current.name);
    let mut click = None;
    ui.horizontal(|ui| {
        let combo = ui
            .add_enabled_ui(commands, |ui| {
                egui::ComboBox::from_id_salt("marking_scheme").width(260.0).selected_text(title(&current.name)).show_ui(ui, |ui| {
                    for x in &all {
                        if ui.selectable_label(x.name == current.name, title(&x.name)).clicked() && x.name != current.name {
                            click = Some(SchemeClick::Select(x.name.clone()));
                        }
                    }
                })
            })
            .inner
            .response;
        combo.on_disabled_hover_text(wiring_off());
        if ui.add_enabled(commands, egui::Button::new(tr("Copy"))).on_hover_text(tr("New project scheme from the selected one")).on_disabled_hover_text(wiring_off()).clicked() {
            let mut name = tr_fmt!("{} (copy)", current.name);
            while all.iter().any(|x| x.name == name) {
                name.push('+');
            }
            click = Some(SchemeClick::Copy(Scheme { name, ..current.clone() }));
        }
        let own = shadowed.is_none() && s.schemes.iter().any(|x| x.name == current.name);
        if own && ui.add_enabled(commands, egui::Button::new(tr("Remove"))).on_disabled_hover_text(wiring_off()).clicked() {
            click = Some(SchemeClick::Remove(current.name.clone()));
        }
    });
    let Some(x) = s.schemes.iter_mut().find(|x| shadowed.is_none() && x.name == current.name) else {
        let cols: Vec<&str> = current.columns.iter().map(|c| c.title()).collect();
        ui.weak(tr_fmt!("Columns: {}", cols.join(", ")));
        match shadowed {
            Some(standard) => ui.colored_label(crate::style::lock(), tr_fmt!("The labeling scheme comes from the standard {}: copy it to change it", standard)),
            None => ui.weak(tr("Built-in scheme: copy it to change it.")),
        };
        return click;
    };
    let old_name = x.name.clone();
    // The clicks change a copy, handed back with the scheme as drawn.
    let before = x.clone();
    let mut after = x.clone();
    egui::Grid::new("marking_scheme_grid").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
        ui.label(tr("Name"));
        ui.text_edit_singleline(&mut x.name);
        ui.end_row();
        ui.label(tr("Separator"));
        ui.horizontal(|ui| {
            for (sep, title) in [(";", tr("Semicolon")), (",", tr("Comma")), ("\t", tr("Tab"))] {
                if ui.add_enabled(commands, egui::Button::selectable(after.separator == sep, title)).on_disabled_hover_text(wiring_off()).clicked() {
                    after.separator = sep.into();
                }
            }
        });
        ui.end_row();
        ui.label(tr("Options"));
        ui.horizontal(|ui| {
            ui.add_enabled(commands, egui::Checkbox::new(&mut after.header, tr("Header row"))).on_disabled_hover_text(wiring_off());
            ui.add_enabled(commands, egui::Checkbox::new(&mut after.one_row_per_label, tr("One row per label"))).on_disabled_hover_text(wiring_off());
            ui.checkbox(&mut after.bom, tr("Byte order mark"));
        });
        ui.end_row();
        ui.label(tr("Markers"));
        ui.horizontal(|ui| {
            for c in Category::ALL {
                let mut on = after.categories.is_empty() || after.categories.contains(&c);
                if ui.add_enabled(commands, egui::Checkbox::new(&mut on, c.title())).on_disabled_hover_text(wiring_off()).changed() {
                    if after.categories.is_empty() {
                        after.categories = Category::ALL.to_vec();
                    }
                    after.categories.retain(|k| *k != c);
                    if on {
                        after.categories.push(c);
                        after.categories.sort();
                    }
                    if after.categories.len() == Category::ALL.len() {
                        after.categories.clear();
                    }
                }
            }
        });
        ui.end_row();
        ui.label(tr("Columns"));
        ui.horizontal_wrapped(|ui| {
            let mut remove = None;
            let mut step = None;
            let n = before.columns.len();
            for (i, c) in before.columns.iter().enumerate() {
                ui.group(|ui| {
                    if ui.add_enabled_ui(commands && i > 0, |ui| icons::button(ui, Icon::ChevronLeft, tr("Move left"))).inner.on_disabled_hover_text(wiring_off()).clicked() {
                        step = Some((i, true));
                    }
                    ui.label(c.title());
                    if ui.add_enabled_ui(commands && i + 1 < n, |ui| icons::button(ui, Icon::ChevronRight, tr("Move right"))).inner.on_disabled_hover_text(wiring_off()).clicked() {
                        step = Some((i, false));
                    }
                    if n > 1 && ui.add_enabled_ui(commands, |ui| icons::button(ui, Icon::Close, tr("Remove"))).inner.on_disabled_hover_text(wiring_off()).clicked() {
                        remove = Some(i);
                    }
                });
            }
            // Moved by the command, so the step is typed.
            let codes: Vec<String> = before.columns.iter().map(|c| c.code().to_string()).collect();
            if let Some((column, to)) = step.and_then(|(i, up)| openecraft_core::model::list_step(&codes, i, up)) {
                click = Some(SchemeClick::Move { scheme: before.name.clone(), column, before: to });
            }
            if let Some(i) = remove {
                after.columns.remove(i);
            }
            ui.add_enabled_ui(commands, |ui| {
                ui.menu_button("+", |ui| {
                    let missing: Vec<Column> = Column::ALL.into_iter().filter(|c| !before.columns.contains(c)).collect();
                    for c in missing {
                        if ui.button(c.title()).clicked() {
                            after.columns.push(c);
                        }
                    }
                })
            });
        });
        ui.end_row();
    });
    if after != before {
        click = Some(SchemeClick::Set(before, after));
    }
    // A name stored with blanks around it (an old file) stays as it is until the user renames the scheme.
    let new_name = x.name.trim().to_string();
    if new_name != old_name.trim() {
        if new_name.is_empty() || all.iter().any(|y| y.name == new_name && y.name != old_name && !marking::is_builtin(&y.name)) {
            x.name = old_name;
        } else {
            x.name = new_name.clone();
            if s.scheme == old_name || s.scheme == old_name.trim() || s.scheme.is_empty() {
                s.scheme = new_name;
            }
        }
    }
    click
}

/// A field for the level of a terminal (1 to 9) that hands the new level over only when
/// dragging stops or the field is left, not at every step; a stored level out of range is
/// shown as it is, not clamped.
pub fn level_field(ui: &mut egui::Ui, id: egui::Id, current: u8) -> (egui::Response, Option<u8>) {
    let mut level = ui.data(|d| d.get_temp::<u8>(id)).unwrap_or(current);
    let field = ui.add(egui::DragValue::new(&mut level).range(1..=strips::MAX_LEVEL).clamp_existing_to_range(false));
    if field.changed() {
        ui.data_mut(|d| d.insert_temp(id, level));
    }
    let mut done = None;
    if !field.dragged() && !field.has_focus() {
        if let Some(l) = ui.data(|d| d.get_temp::<u8>(id)) {
            ui.data_mut(|d| d.remove::<u8>(id));
            done = (l != current).then_some(l);
        }
    }
    (field, done)
}

/// The number field of a terminal: a new number without `@` is handed over at every key,
/// as before; one with `@` (a key such as `3@2` being typed, or the key of a terminal
/// with a level of its own) only with Enter or when the field is left, and Escape gives
/// it up. The text being typed is kept under `slot` for terminal `id`; `slot` is an id
/// without the scope of a parent (`egui::Id::unique`), the same wherever the field is drawn,
/// so that [`pending_number`] finds a text whose field went away.
pub fn number_field(ui: &mut egui::Ui, slot: egui::Id, id: u64, current: &str, width: f32) -> Option<String> {
    let typed: Option<(u64, String)> = ui.data(|d| d.get_temp(slot));
    let mut text = typed.filter(|(t, _)| *t == id).map_or_else(|| current.to_string(), |(_, text)| text);
    let field = ui.add_sized([width, ui.spacing().interact_size.y], egui::TextEdit::singleline(&mut text));
    let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
    // Only the field of `id` clears what is kept for `id`.
    let mine = ui.data(|d| d.get_temp::<(u64, String)>(slot)).is_some_and(|(t, _)| t == id);
    if !text.contains('@') && !current.contains('@') {
        if mine {
            ui.data_mut(|d| d.remove::<(u64, String)>(slot));
        }
        return (text != current).then_some(text);
    }
    if field.lost_focus() || !field.has_focus() {
        if mine {
            ui.data_mut(|d| d.remove::<(u64, String)>(slot));
        }
        return (field.lost_focus() && !escape && text != current).then_some(text);
    }
    if field.changed() {
        ui.data_mut(|d| d.insert_temp(slot, (id, text)));
    }
    None
}

/// A number typed into the field under `slot` of a terminal whose field is no longer
/// shown (the selection or the strip changed before Enter): handed over once, so that it
/// is not lost.
pub fn pending_number(ui: &mut egui::Ui, slot: egui::Id, shown: impl Fn(u64) -> bool) -> Option<(u64, String)> {
    let typed: (u64, String) = ui.data(|d| d.get_temp(slot))?;
    if shown(typed.0) {
        return None;
    }
    ui.data_mut(|d| d.remove::<(u64, String)>(slot));
    Some(typed)
}

/// Hands a number typed for terminal symbol `id` over as the terminal strip window does:
/// a key with a level through the checked step, any other as a new designation.
pub fn commit_number(prj: &mut Project, id: u64, text: &str) -> Result<(), String> {
    let Some((page, sym, tag)) = prj.pages.iter().enumerate().find_map(|(pi, pg)| pg.symbols.iter().position(|s| s.id == id).map(|si| (pi, si, pg.symbols[si].tag.clone()))) else {
        return Ok(());
    };
    if strips::parse_key(text).1.is_some() {
        openecraft_core::panel::set_terminal_key(prj, &tag, id, text).map(|_| ())
    } else {
        openecraft_core::panel::relabel_terminal(prj, &tag, page, sym, text)
    }
}

/// What the Terminal strips pane asks of the editor after drawing.
#[derive(Default)]
pub struct StripsOut {
    /// Why what was typed was refused.
    pub errors: Vec<String>,
    /// The clicks, one undo step each.
    pub steps: Vec<Step>,
    /// The dialog of a new terminal strip is to be opened.
    pub new_strip: bool,
    /// The page and the terminal to show.
    pub jump: Option<(usize, u64)>,
}

/// The Terminal strips pane: what was typed or dragged becomes an open edit, the clicks are given back.
/// `can_add`: a new terminal strip may be made now.
#[allow(clippy::too_many_lines)]
pub fn strips_pane(session: &mut Session, plugins: &Plugins, st: &mut EngineeringUi, can_add: bool, ui: &mut egui::Ui) -> StripsOut {
    let mut out = StripsOut::default();
    let tags = strips::strip_tags(&session.prj);
    if !tags.contains(&st.strip) {
        st.strip = tags.first().cloned().unwrap_or_default();
    }
    let strip = st.strip.clone();
    // A number left typed in a strip shown before goes to its terminal first.
    if let Some((id, text)) = pending_number(ui, egui::Id::unique("strip_number"), |id| strips::terminals(&session.prj, &strip).iter().any(|t| t.id == id)) {
        out.errors.extend(steps::number_terminal(session, id, &text).err());
    }
    let rows = strips::rows(&session.prj, &strip, &session.analysis.netlist, &session.analysis.open);
    let layout = strips::strip_layout(&session.prj, &strip);
    let jumpers = strips::strip_jumpers(&session.prj, &strip);
    let level_problems = strips::level_problems(&session.prj, &strip);
    let data = session.prj.strips.get(&strip).cloned().unwrap_or_default();
    let commands = steps::terminals_on(plugins);
    let off = steps::terminals_off();
    let mut spares = data.spares;
    // Typing and dragging stay open; the clicks are steps.
    let mut opens: Vec<Open> = Vec::new();
    ui.scope(|ui| {
        if tags.is_empty() {
            ui.weak(tr("No terminal strips: place terminals in a schematic first."));
            out.new_strip = ui.add_enabled(can_add, egui::Button::new(tr("New terminal strip…"))).clicked();
            return;
        }
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Strip"));
                egui::ComboBox::from_id_salt("strip").selected_text(&strip).show_ui(ui, |ui| {
                    for t in &tags {
                        ui.selectable_value(&mut st.strip, t.clone(), t);
                    }
                    ui.separator();
                    out.new_strip = ui.add_enabled(can_add, egui::Button::new(tr("New terminal strip…"))).clicked();
                });
                ui.separator();
                ui.label(tr("Spare terminals"));
                ui.add(egui::DragValue::new(&mut spares).range(0..=strips::MAX_SPARES).clamp_existing_to_range(false));
                ui.separator();
                if ui.add_enabled(commands, egui::Button::new(tr("Renumber 1 … n"))).on_hover_text(tr("In strip order; PE and other non-numeric terminals keep their designation")).on_disabled_hover_text(&off).clicked() {
                    out.steps.push(Step::Renumber(strip.clone()));
                }
                if ui.add_enabled(commands, egui::Button::new(tr("Sort by designation"))).on_disabled_hover_text(&off).clicked() {
                    out.steps.push(Step::Sort(strip.clone()));
                }
                ui.separator();
                let mut auto = !data.manual_accessories;
                if ui
                    .add_enabled(commands, egui::Checkbox::new(&mut auto, tr("Automatic accessories")))
                    .on_hover_text(tr("End brackets and end plates from the tech data of the terminal parts (End bracket, End plate)"))
                    .on_disabled_hover_text(&off)
                    .changed()
                {
                    out.steps.push(Step::Accessories { strip: strip.clone(), automatic: auto });
                }
                let mut rail = data.pe_rail;
                if ui
                    .add_enabled(commands, egui::Checkbox::new(&mut rail, tr("PE over the mounting rail")))
                    .on_hover_text(tr("The PE terminals contact the mounting rail: connected with each other and with those of the other such strips of the board"))
                    .on_disabled_hover_text(&off)
                    .changed()
                {
                    out.steps.push(Step::PeRail { strip: strip.clone(), on: rail });
                }
                let mut same = data.same_number;
                if ui
                    .add_enabled(commands, egui::Checkbox::new(&mut same, tr("Same wire number on both sides")))
                    .on_hover_text(tr("Feed-through terminals: the wires on both sides of a terminal get the same wire number when the connections are numbered"))
                    .on_disabled_hover_text(&off)
                    .changed()
                {
                    out.steps.push(Step::SameNumber { strip: strip.clone(), on: same });
                }
            });
        });
        openecraft_ui::ui_kit::card(ui, |ui| {
            egui::CollapsingHeader::new(RichText::new(tr("Strip on the rail")).strong()).id_salt("strip_layout").default_open(true).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for e in &layout {
                        let text = RichText::new(e.kind.title()).monospace();
                        let accessory = matches!(e.kind, strips::ElementKind::EndBracket | strips::ElementKind::EndPlate);
                        let label = if accessory { ui.label(text.weak()) } else { ui.label(text) };
                        if !e.part.is_empty() {
                            label.on_hover_text(format!("{} – {:.1} mm", e.part, e.width));
                        }
                    }
                    ui.separator();
                    ui.label(tr_fmt!("{} mm", format!("{:.1}", layout.iter().map(|e| e.width).sum::<f32>())));
                });
                let accessories = layout.iter().any(|e| matches!(e.kind, strips::ElementKind::EndBracket | strips::ElementKind::EndPlate));
                if !data.manual_accessories && !accessories && !layout.is_empty() {
                    ui.weak(tr("The terminal parts name no end brackets or end plates (tech data End bracket, End plate)."));
                }
                for j in &jumpers {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(tr_fmt!("Jumper {}", j.number));
                        let mut kind = j.kind;
                        let combo = ui
                            .add_enabled_ui(commands, |ui| {
                                egui::ComboBox::from_id_salt(("jkind", j.number)).selected_text(strips::jumper_kind_title(kind)).show_ui(ui, |ui| {
                                    for k in JumperKind::ALL {
                                        ui.selectable_value(&mut kind, k, strips::jumper_kind_title(k));
                                    }
                                })
                            })
                            .inner
                            .response;
                        combo.on_disabled_hover_text(&off);
                        if kind != j.kind {
                            out.steps.push(Step::JumperKind { strip: strip.clone(), jumper: j.number, kind });
                        }
                        ui.label(RichText::new(if j.part.is_empty() { "–" } else { &j.part }).monospace());
                        ui.label(j.length_text());
                        ui.label(j.span_text());
                        if !j.broken.is_empty() {
                            ui.label(j.broken_text());
                        }
                        if let Some(problem) = j.problem_text(&strip) {
                            ui.colored_label(crate::style::lock(), problem);
                        }
                    });
                }
            });
            for problem in &level_problems {
                ui.colored_label(crate::style::lock(), problem);
            }
            ui.weak(tr("Terminals with the same jumper number are bridged (same potential). Spare terminals are counted in the bill of materials."));
        });
        ui.add_space(4.0);
        egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
            egui::Grid::new("strip").striped(true).num_columns(9).spacing([10.0, 4.0]).show(ui, |ui| {
                for h in ["", tr("Terminal"), tr("Level"), tr("Jumper"), tr("External (top)"), tr("Internal (bottom)"), tr("Potential"), tr("Function text"), tr("Location")] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                let placed = rows.iter().filter(|r| r.terminal.is_some()).count();
                for (i, r) in rows.iter().enumerate() {
                    let Some(t) = &r.terminal else {
                        ui.label("");
                        ui.weak(&r.label);
                        ui.label("");
                        ui.label("");
                        ui.weak(tr("spare"));
                        ui.end_row();
                        continue;
                    };
                    let mut moved = None;
                    ui.horizontal(|ui| {
                        if ui.add_enabled_ui(commands && i > 0, |ui| icons::button(ui, Icon::ChevronUp, tr("Move up"))).inner.on_disabled_hover_text(&off).clicked() {
                            moved = Some(true);
                        }
                        if ui.add_enabled_ui(commands && i + 1 < placed, |ui| icons::button(ui, Icon::ChevronDown, tr("Move down"))).inner.on_disabled_hover_text(&off).clicked() {
                            moved = Some(false);
                        }
                    });
                    // Moving through the command, so the step is typed; the designations as they are.
                    if let Some((terminal, before)) = moved.and_then(|up| strips::step(&session.prj, &strip, i, up)) {
                        out.steps.push(Step::Move { strip: strip.clone(), terminal, before });
                    }
                    // A new designation as the window always gave it, at every key; a typed key with a
                    // level (`3@2`) with Enter, through the checked step.
                    if let Some(label) = number_field(ui, egui::Id::unique("strip_number"), t.id, &r.label, 50.0) {
                        if strips::parse_key(&label).1.is_some() {
                            out.steps.push(Step::Key { strip: strip.clone(), id: t.id, key: label });
                        } else {
                            opens.push(Open::Relabel { strip: strip.clone(), page: t.page, sym: t.sym, id: t.id, label });
                        }
                    }
                    let (field, level) = level_field(ui, ui.make_persistent_id(("strip_level", t.id)), r.level);
                    field.on_hover_text(tr("Level of a multi-level terminal: upper levels sit on the block of the terminal before, or on the block of their designation where a terminal of it has its level on the symbol"));
                    if let Some(level) = level {
                        out.steps.push(Step::Level { strip: strip.clone(), terminal: t.clone(), level });
                    }
                    // Jumpers know the terminal by its key (`designation@level` on a level of its symbol).
                    let mut j = r.jumper;
                    if ui.add(egui::DragValue::new(&mut j).range(0..=99).clamp_existing_to_range(false)).on_hover_text(tr("0 = no jumper")).changed() {
                        opens.push(Open::Jumper { strip: strip.clone(), key: t.key.clone(), jumper: j });
                    }
                    ui.label(&r.external);
                    ui.label(&r.internal);
                    ui.label(&r.potential);
                    ui.label(&r.function_text);
                    if ui.link(&r.location).clicked() {
                        out.jump = Some((t.page, t.id));
                    }
                    ui.end_row();
                }
            });
        });
    });
    if spares != data.spares {
        opens.insert(0, Open::Spares { strip: strip.clone(), spares });
    }
    for open in opens {
        out.errors.extend(steps::open_edit(session, open).err());
    }
    out
}

/// What the PLC overview pane asks of the editor after drawing.
#[derive(Default)]
pub struct PlcOverviewOut {
    /// Why the data typed for the card was refused.
    pub error: Option<String>,
    /// Why what was typed for the points was refused (a released page): notes, not errors.
    pub notes: Vec<String>,
    /// The click that changes the project, one undo step.
    pub step: Option<Step>,
    /// The symbol table to save (CSV).
    pub csv: Option<String>,
    /// A symbol table is to be opened.
    pub import: bool,
    /// The page and the object to show.
    pub jump: Option<(usize, u64)>,
    /// The point to show in every view.
    pub probe: Option<plc::Point>,
}

/// The PLC overview pane: what was typed becomes an open edit, the clicks are given back.
pub fn plc_overview_pane(session: &mut Session, plugins: &Plugins, st: &mut EngineeringUi, ui: &mut egui::Ui) -> PlcOverviewOut {
    let mut out = PlcOverviewOut::default();
    let cards = plc::cards(&session.prj);
    if !st.card.is_empty() && !cards.contains(&st.card) {
        st.card.clear();
    }
    let card = st.card.clone();
    let points: Vec<plc::Point> =
        plc::points(&session.prj, &session.analysis.netlist).into_iter().filter(|p| card.is_empty() || p.card == card).collect();
    // Addresses used more than once, with the message of the check.
    let mut duplicates = std::collections::HashMap::new();
    for (addr, list) in plc::duplicate_addresses(&session.prj, &session.analysis.netlist) {
        let mut used: Vec<&str> = list.iter().map(|p| p.card.as_str()).collect();
        used.dedup();
        let message = if used.len() > 1 { tr_fmt!("PLC address {} used on several cards: {}", addr, used.join(", ")) } else { tr_fmt!("PLC address {} used {} times on card {}", addr, list.len(), used[0]) };
        for p in &list {
            duplicates.insert((p.id, p.channel_index), message.clone());
        }
    }
    let mut data = session.prj.plc_cards.get(&card).cloned().unwrap_or_default();
    let before = data.clone();
    let station = session.prj.plc.station_by_id(data.station).cloned();
    let (mut readdress, mut export) = (false, false);
    let mut edits: Vec<(plc::Point, String, String, String)> = Vec::new();
    ui.scope(|ui| {
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Card"));
                egui::ComboBox::from_id_salt("plccard").selected_text(if card.is_empty() { tr("all cards") } else { &card }).show_ui(ui, |ui| {
                    ui.selectable_value(&mut st.card, String::new(), tr("all cards"));
                    for c in &cards {
                        ui.selectable_value(&mut st.card, c.clone(), c);
                    }
                });
                ui.separator();
                export = icons::text_button(ui, Icon::Download, tr("Export symbol table (CSV)…")).on_hover_text(tr("Name; Data Type; Logical Address; Comment – for PLC programming tools")).clicked();
                out.import = icons::text_button(ui, Icon::Upload, tr("Import symbol table…")).on_hover_text(tr("Takes the comments as function texts (matched by address)")).clicked();
            });
        });
        if !card.is_empty() {
            openecraft_ui::ui_kit::card(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(tr("Start byte"));
                    ui.add(egui::DragValue::new(&mut data.start_byte).range(0..=65535).clamp_existing_to_range(false));
                    ui.label(tr("Rack"));
                    // A card on a station picks one of its racks, one without station keeps a number.
                    match &station {
                        Some(station) => {
                            super::plc_ui::rack_combo(ui, "plccardrack", &mut data.rack, station);
                            if data.rack != before.rack {
                                data.rack_number.clear();
                            }
                        }
                        None => _ = ui.add(egui::TextEdit::singleline(&mut data.rack_number).desired_width(40.0)),
                    }
                    ui.label(tr("Slot"));
                    ui.add(egui::TextEdit::singleline(&mut data.slot).desired_width(40.0));
                    ui.label(tr("Description"));
                    ui.add(openecraft_ui::ui_kit::text_field(ui, &mut data.description, 180.0));
                    readdress = ui
                        .add_enabled(steps::plc_on(plugins), egui::Button::new(tr("Readdress card")))
                        .on_hover_text(tr("Consecutive addresses from the start byte, in schematic order"))
                        .on_disabled_hover_text(steps::plc_off())
                        .clicked();
                });
            });
            ui.add_space(4.0);
        }
        egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
            egui::Grid::new("plcpoints").striped(true).num_columns(9).spacing([10.0, 4.0]).show(ui, |ui| {
                for h in [tr("Card"), tr("Channel"), tr("Terminal"), tr("Address"), tr("Type"), tr("Symbolic address"), tr("Function text"), tr("Connected to"), tr("Location")] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                // One cell per widget: a scope (push_id) would put the whole row into
                // one cell. The ids follow the point, so a row keeps the focus when
                // its new address sorts it elsewhere.
                let shown = session.probe.shown(&session.prj, &session.analysis, session.page, &[], &points);
                for p in &points {
                    let key = (p.id, p.channel_index);
                    let probed = shown.plc.contains(&(p.page, p.id, p.channel_index));
                    if ui.selectable_label(probed, &p.card).clicked() {
                        out.probe = Some(p.clone());
                    }
                    ui.label(&p.channel);
                    ui.label(&p.terminal);
                    let mut addr = p.address.clone();
                    let mut edit = egui::TextEdit::singleline(&mut addr).id_salt(("plcaddr", key));
                    if duplicates.contains_key(&key) {
                        edit = edit.text_color(ui.visuals().error_fg_color);
                    }
                    let r = ui.add_sized([70.0, ui.spacing().interact_size.y], edit);
                    if let Some(message) = duplicates.get(&key) {
                        r.on_hover_text(message);
                    }
                    ui.label(p.io_kind());
                    let mut symbolic = p.symbolic.clone();
                    ui.add_sized([160.0, ui.spacing().interact_size.y], egui::TextEdit::singleline(&mut symbolic).id_salt(("plcsym", key)));
                    let mut text = p.function_text.clone();
                    ui.add_sized([200.0, ui.spacing().interact_size.y], egui::TextEdit::singleline(&mut text).id_salt(("plctext", key)));
                    if addr != p.address || text != p.function_text || symbolic != p.symbolic {
                        edits.push((p.clone(), addr, symbolic, text));
                    }
                    ui.label(&p.connected);
                    if ui.link(&p.location).clicked() {
                        out.jump = Some((p.page, p.id));
                    }
                    ui.end_row();
                }
            });
            if points.is_empty() {
                ui.weak(tr("No PLC inputs / outputs placed."));
            }
        });
    });
    if data != before {
        out.error = super::plc_ui::open_card(session, &card, data).err();
    }
    for (point, address, symbolic, comment) in edits {
        out.notes.extend(steps::open_edit(session, Open::PlcPoint { point, address, symbolic, comment }).err());
    }
    if readdress {
        out.step = Some(Step::Readdress(card));
    }
    if export {
        session.analysis_now(plugins);
        out.csv = Some(plc::symbol_table(&session.prj, &session.analysis.netlist));
    }
    out
}
