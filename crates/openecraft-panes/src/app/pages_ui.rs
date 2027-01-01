//! Plot frames and page templates (tabs of the forms window), the "save page as
//! template" dialog and the files of document pages.

use super::edit_copy;
use crate::session::Session;
use openecraft_core::document::Document;
use openecraft_core::engine::{FieldValue, Op, TypedOp};
use openecraft_core::frame::{self, Labels, Paper, PlotFrame};
use openecraft_core::model::PageKind;
use openecraft_core::ops;
use openecraft_core::page_templates::{self, PageTemplate};
use egui::{vec2, Color32, RichText, Sense};
use openecraft_i18n::{tr, tr_fmt};
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::table::{Column, Table, wrapped_cell_height};
use openecraft_ui::ui_kit::{card, card_column, toolbar};
use openecraft_ui::row_menu::{self, Offered};

#[derive(Default)]
pub struct PagesUi {
    /// Name of the frame shown in the plot frame tab.
    pub frame: String,
    /// New name of the edited frame.
    pub rename: String,
    /// Name entered in the "save page as template" dialog (open while set).
    pub template_name: Option<String>,
    /// The template being copied and the name of the copy as typed (a row below the templates).
    pub copy_template: Option<(String, String)>,
    /// Document page that gets the next loaded file; `None`: a new page.
    pub replace_document: Option<usize>,
}

impl PagesUi {
    /// Asks for the name of a template made of the current page.
    pub fn open_save_template(&mut self, session: &Session) {
        let pg = &session.prj.pages[session.page];
        let name = if pg.description.is_empty() { tr("My page").to_string() } else { pg.description.clone() };
        self.template_name = Some(name);
    }
}

pub enum TemplateAction {
    Import,
    Export,
}

/// A click of the plot frames or page templates tab, or a file for a document page, run by [`pages_step`] as one
/// undo step named by its command. None runs a command's step, as in the forms pane: the tabs work with the sheets
/// plugin switched off, and on the pages of old files, whose ids repeat, where a command's step is refused. Saving and
/// deleting a template use the core functions of the sheets commands (`page_templates::save` / `remove`); the
/// default frame and the frame delete do what those commands do; copy, rename, template insert and the documents
/// exist only in the pane.
#[derive(Clone, Debug)]
pub enum Step {
    /// An editable copy of the frame `from` named `name`.
    CopyFrame { from: String, name: String },
    /// The frame of that name becomes the frame of the pages that choose none.
    DefaultFrame(String),
    /// Deletes the project's frame of the row `index` named so (by its name when the frames changed since).
    DeleteFrame(usize, String),
    /// Renames the project's frame of the row `index` named `old`; the pages, page templates (also those of the
    /// standards), a pin and the project default that chose it follow.
    RenameFrame { index: usize, old: String, new: String },
    /// A new page from the template at the page index `at`.
    InsertTemplate(Box<PageTemplate>, usize),
    /// Saves the template, replacing the project's one of its name.
    SaveTemplate(Box<PageTemplate>),
    DeleteTemplate(String),
    /// A copy of the template `from` (a built-in one too) as the project's template `name`.
    CopyTemplate { from: String, name: String },
    /// Puts the built-in layout of the cover sheet (page index) on the page as items to edit.
    EditCover(usize),
    /// A file for the document page `replace` (when it still is one), otherwise a new document page after `after`.
    Document { replace: Option<usize>, after: usize, name: String, bytes: Vec<u8> },
}

/// Runs the click `step` as one undo step, an edit still open committed first. Gives the index of a page it added.
pub fn pages_step(session: &mut Session, step: Step) -> Result<Option<usize>, String> {
    let mut added = None;
    match step {
        Step::CopyFrame { from, name } => edit_copy(session, "copy_frame", |prj| {
            let f = PlotFrame { name, ..frame::find(prj, &from) };
            prj.forms.frames.push(f);
            Ok(())
        })?,
        Step::DefaultFrame(name) => edit_copy(session, "set_default_frame", |prj| {
            prj.forms.default_frame = name;
            Ok(())
        })?,
        Step::DeleteFrame(i, name) => edit_copy(session, "delete_frame", |prj| {
            prj.refuse_shadowed("plot_frame", &name)?;
            if let Some(i) = frame_row(prj, i, &name) {
                prj.forms.frames.remove(i);
                prj.drop_general_pin("plot_frame", &name);
            }
            Ok(())
        })?,
        Step::RenameFrame { index, old, new } => edit_copy(session, "rename_frame", |prj| {
            prj.refuse_shadowed("plot_frame", &old)?;
            prj.refuse_shadowed("plot_frame", &new)?;
            let Some(i) = frame_row(prj, index, &old) else { return Ok(()) };
            for pg in prj.pages.iter_mut().filter(|p| p.frame == old) {
                pg.frame.clone_from(&new);
            }
            // A standard that has a frame `old` of its own keeps its templates as they are.
            let standards = prj.standards.libraries.values_mut().filter(|l| !l.plot_frame.iter().any(|f| f.name == old)).flat_map(|l| l.page_template.iter_mut());
            for t in prj.page_templates.iter_mut().chain(standards).filter(|t| t.frame == old) {
                t.frame.clone_from(&new);
            }
            if prj.standards.pins.get("plot_frame").and_then(|p| p.get(&old)).is_some_and(|s| s == openecraft_core::model::standards::GENERAL) {
                let pins = prj.standards.pins.entry("plot_frame".into()).or_default();
                pins.remove(&old);
                pins.insert(new.clone(), openecraft_core::model::standards::GENERAL.into());
            }
            if prj.forms.default_frame == old {
                prj.forms.default_frame.clone_from(&new);
            }
            prj.forms.frames[i].name = new;
            Ok(())
        })?,
        Step::InsertTemplate(t, at) => edit_copy(session, "insert_page_template", |prj| {
            added = Some(page_templates::insert(prj, &t, at.min(prj.pages.len())));
            Ok(())
        })?,
        Step::SaveTemplate(t) => edit_copy(session, "save_page_template", |prj| page_templates::save(prj, *t))?,
        Step::DeleteTemplate(name) => edit_copy(session, "delete_page_template", |prj| page_templates::remove(prj, &name).map(|_| ()))?,
        Step::CopyTemplate { from, name } => edit_copy(session, "copy_page_template", |prj| {
            let t = openecraft_core::cover::copy_template(prj, &from, &name)?;
            page_templates::save(prj, t)
        })?,
        Step::EditCover(page) => edit_copy(session, "edit_cover_layout", |prj| openecraft_core::cover::edit_layout(prj, page).map(|_| ()))?,
        Step::Document { replace, after, name, bytes } => match replace.filter(|&i| session.prj.pages.get(i).is_some_and(|p| p.kind == PageKind::Document)) {
            Some(i) => edit_copy(session, "replace_document", |prj| {
                *prj.pages[i].graphics_mut().document_mut() = Some(Document::new(&name, &bytes));
                Ok(())
            })?,
            None => edit_copy(session, "add_document_page", |prj| {
                added = Some(ops::add_document_page(prj, after.min(prj.pages.len().saturating_sub(1)), &name, &bytes));
                Ok(())
            })?,
        },
    }
    Ok(added)
}

/// The row `i` of the project's frames when it still holds the frame `name`, otherwise the first frame of that name.
fn frame_row(prj: &openecraft_core::model::Project, i: usize, name: &str) -> Option<usize> {
    prj.forms.frames.get(i).is_some_and(|f| f.name == name).then_some(i).or_else(|| prj.forms.frames.iter().position(|f| f.name == name))
}

/// The project's frame of the row `i` as the controls leave it `after`, as an edit that stays open while the user
/// types or drags; the editor commits it when its main window sees no gesture.
pub fn open_frame(session: &mut Session, i: usize, after: PlotFrame) -> Result<(), String> {
    let forms = &session.prj.forms;
    if forms.frames.get(i).is_none_or(|f| f.same(&after)) {
        return Ok(());
    }
    session.prj.refuse_shadowed("plot_frame", &forms.frames[i].name)?;
    let mut next = forms.clone();
    next.frames[i] = after;
    // Made from the project's own field: the op fits.
    let op = TypedOp::set_field(FieldValue::forms(forms.clone()), FieldValue::forms(next));
    session.apply_ops(vec![Op::Typed(op)]).map_err(|e| e.to_string())
}

/// The selected frame, including authored artwork and live page fields.
pub fn frame_preview(ui: &mut egui::Ui, f: &PlotFrame, prj: &openecraft_core::model::Project, page_i: usize) {
    let (w, h) = f.size();
    let k = (220.0 / w).min(160.0 / h);
    let (resp, painter) = ui.allocate_painter(vec2(w * k + 4.0, h * k + 4.0), Sense::hover());
    let o = resp.rect.min + vec2(2.0, 2.0);
    painter.rect_filled(egui::Rect::from_min_size(o, vec2(w*k,h*k)), 0.0, Color32::WHITE);
    let pal = crate::editor::Palette::with_sheet(false, openecraft_canvas::env::Sheet::White);
    let mut draw = crate::editor::EguiDraw { painter: &painter, origin: o, zoom: k, pal: &pal, force: None, mirror: None, textures: None, links: Vec::new() };
    openecraft_core::render::draw_plot_frame(&mut draw, prj, page_i, f);
    let stroke = egui::Stroke::new(1.0, pal.highlight);
    for r in area_rects(f) {
        painter.rect_stroke(egui::Rect::from_min_max(o + r.min.to_vec2() * k, o + r.max.to_vec2() * k), 0.0, stroke, egui::StrokeKind::Inside);
    }
}

/// A click in the path areas of the frame tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Areas {
    /// The even columns and rows become path areas to change one by one.
    Free,
    /// Back to the even columns and rows.
    Even,
    /// A column (`true`) or row after the last one, of its size.
    Add(bool),
    /// Removes column (`true`) or row `i`; the last one removed: the even ones again.
    Remove(bool, usize),
}

/// Runs the click `e` on the path areas of `f`; the dialog then writes `f` through [`open_frame`].
pub fn edit_areas(f: &mut PlotFrame, e: Areas) {
    match e {
        Areas::Free => {
            if f.column_areas.is_empty() {
                f.column_areas = (0..f.column_count()).map(|i| f.column_span(i).into()).collect();
            }
            if f.row_areas.is_empty() {
                f.row_areas = (0..f.row_count()).map(|i| f.row_span(i).into()).collect();
            }
        }
        Areas::Even => {
            f.column_areas.clear();
            f.row_areas.clear();
        }
        Areas::Add(columns) => {
            let areas = if columns { &mut f.column_areas } else { &mut f.row_areas };
            if let Some(&[at, size]) = areas.last() {
                areas.push([at + size, size]);
            }
        }
        Areas::Remove(columns, i) => {
            let areas = if columns { &mut f.column_areas } else { &mut f.row_areas };
            if i < areas.len() {
                areas.remove(i);
            }
        }
    }
}

/// The path areas of `f` in paper mm, columns first, each over the height or width of the drawing area; none for
/// the even grid.
pub fn area_rects(f: &PlotFrame) -> Vec<egui::Rect> {
    let a = f.area();
    let columns = f.column_areas.iter().map(|&[x, w]| egui::Rect::from_min_size(egui::pos2(x, a.min.y), vec2(w, a.height())));
    let rows = f.row_areas.iter().map(|&[y, h]| egui::Rect::from_min_size(egui::pos2(a.min.x, y), vec2(a.width(), h)));
    columns.chain(rows).collect()
}

/// The table of the path areas of `f`: start and size per column and row, or the button that makes the even ones
/// free. Gives the click on a button.
pub fn areas_ui(ui: &mut egui::Ui, f: &mut PlotFrame) -> Option<Areas> {
    let mut click = None;
    if f.column_areas.is_empty() && f.row_areas.is_empty() {
        ui.horizontal(|ui| {
            ui.label(tr("Even columns and rows"));
            if ui.button(tr("Set one by one")).on_hover_text(tr("Path areas with their own position and size, e.g. for a freely drawn frame")).clicked() {
                click = Some(Areas::Free);
            }
        });
        return click;
    }
    for (columns, title, id) in [(true, tr("Columns: left edge / width (mm)"), "frame_column_areas"), (false, tr("Rows: top edge / height (mm)"), "frame_row_areas")] {
        ui.label(title);
        let areas = if columns { &mut f.column_areas } else { &mut f.row_areas };
        if areas.is_empty() && ui.button(tr("Set one by one")).clicked() {
            click = Some(Areas::Free);
        }
        egui::Grid::new(id).num_columns(4).spacing([6.0, 2.0]).show(ui, |ui| {
            for (i, [at, size]) in areas.iter_mut().enumerate() {
                let menu = row_menu::begin(ui, ("area", &f.name, columns, row_menu::content(&(&*at, &*size))));
                ui.label(format!("{}", i + 1));
                ui.add(egui::DragValue::new(at).range(0.0..=5000.0).clamp_existing_to_range(false).speed(0.5));
                ui.add(egui::DragValue::new(size).range(0.1..=5000.0).clamp_existing_to_range(false).speed(0.5));
                if icons::button(ui, Icon::Delete, tr("Delete")).clicked() {
                    click = Some(Areas::Remove(columns, i));
                }
                ui.end_row();
                menu.end(ui);
            }
        });
        if !areas.is_empty() && ui.add(egui::Button::new(if columns { tr("Add column") } else { tr("Add row") })).clicked() {
            click = Some(Areas::Add(columns));
        }
    }
    if ui.button(tr("Even")).on_hover_text(tr("Back to the even columns and rows")).clicked() {
        click = Some(Areas::Even);
    }
    click
}

/// Rows of the plot frames in a list to choose from, by paper size and orientation, the item number of a
/// shipped frame on the right; gives the name of the one clicked.
pub fn frame_choices(ui: &mut egui::Ui, prj: &openecraft_core::model::Project, selected: &str, label: impl Fn(&str) -> String) -> Option<String> {
    let mut clicked = None;
    for group in openecraft_core::item_numbers::plot_frames(prj) {
        ui.weak(format!("{} – {}", group.paper.name(), if group.landscape { tr("Landscape") } else { tr("Portrait") }));
        for (name, number) in group.frames {
            let mut row = egui::Button::selectable(name == selected, label(&name));
            if let Some(number) = number {
                row = row.right_text(RichText::new(number.to_string()).weak());
            }
            if ui.add(row).clicked() {
                clicked = Some(name);
            }
        }
    }
    clicked
}

/// The plot frames; gives why edits and clicks were refused.
#[allow(clippy::too_many_lines)]
pub fn frame_tab(session: &mut Session, pu: &mut PagesUi, ui: &mut egui::Ui) -> Vec<String> {
    let names = frame::names(&session.prj);
    let prj = &*session.prj;
    let mut step = None;
    if !names.contains(&pu.frame) {
        pu.frame = frame::page_frame_name(prj, session.page).to_string();
        pu.rename = pu.frame.clone();
    }
    let default = if prj.forms.default_frame.is_empty() { frame::DEFAULT.to_string() } else { prj.forms.default_frame.clone() };
    // The project's own frame, editable while no standard shadows it.
    let shadowed = prj.shadowed("plot_frame", &pu.frame).map(str::to_string);
    let custom = prj.forms.frames.iter().position(|f| f.name == pu.frame).filter(|_| shadowed.is_none());
    let title_blocks = openecraft_core::forms::names(prj);
    toolbar(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Plot frame"));
            egui::ComboBox::from_id_salt("frame_sel").selected_text(frame::display_name(&pu.frame)).width(200.0).show_ui(ui, |ui| {
                let label = |n: &str| match prj.shadowed("plot_frame", n) {
                    Some(standard) => tr_fmt!("{} (standard {})", frame::display_name(n), standard),
                    None if frame::is_builtin(n) && prj.library_plot_frame(n).is_none() => tr_fmt!("{} (built-in)", frame::display_name(n)),
                    None => frame::display_name(n),
                };
                if let Some(n) = frame_choices(ui, prj, &pu.frame, label) {
                    pu.rename = n.clone();
                    pu.frame = n;
                }
            });
            if ui.button(tr("Copy as new")).on_hover_text(tr("Editable copy of this plot frame")).clicked() {
                let mut name = tr_fmt!("{} (copy)", frame::display_name(&pu.frame));
                while names.contains(&name) {
                    name.push('+');
                }
                step = Some(Step::CopyFrame { from: pu.frame.clone(), name });
            }
            let is_default = pu.frame == default;
            if ui.add_enabled(!is_default, egui::Button::new(tr("Use as project default"))).on_hover_text(tr("Frame of all pages that do not choose one")).clicked() {
                step = Some(Step::DefaultFrame(pu.frame.clone()));
            }
            if let Some(i) = custom {
                let used = prj.pages.iter().filter(|p| p.frame == pu.frame).count();
                if ui.add_enabled(used == 0 && !is_default, egui::Button::new(tr("Delete"))).on_hover_text(tr("Only frames no page uses can be deleted")).clicked() {
                    step = Some(Step::DeleteFrame(i, pu.frame.clone()));
                }
            }
        });
    });
    if step.is_some() {
        return frame_step(session, pu, step).into_iter().collect();
    }
    ui.add_space(4.0);
    ui.weak(tr_fmt!("Project default: {}", frame::display_name(&default)));
    if let Some(standard) = &shadowed {
        ui.weak(tr_fmt!("From the standard {}: copy it to change it", standard));
    }
    ui.add_space(4.0);
    let mut f = frame::find(prj, &pu.frame);
    let used = prj.pages.iter().enumerate().filter(|(i, _)| frame::page_frame_name(prj, *i) == pu.frame).count();
    let mut areas = None;
    egui::ScrollArea::vertical().id_salt("frame_scroll").auto_shrink([false, false]).show(ui, |ui| {
        egui::ScrollArea::horizontal().id_salt("frame_scroll_h").auto_shrink([false, true]).show(ui, |ui| {
            ui.horizontal_top(|ui| {
                card_column(ui, 460.0, |ui| {
                    ui.add_enabled_ui(custom.is_some(), |ui| {
                        egui::Grid::new("frame_props").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                            ui.label(tr("Name"));
                            ui.horizontal(|ui| {
                                ui.add(openecraft_ui::ui_kit::text_field(ui, &mut pu.rename, 160.0));
                                let new = pu.rename.trim().to_string();
                                let ok = !new.is_empty() && new != f.name && !names.contains(&new);
                                if ui.add_enabled(ok, egui::Button::new(tr("Rename"))).on_hover_text(tr("Pages and templates using the frame follow")).clicked() {
                                    if let Some(index) = custom {
                                        step = Some(Step::RenameFrame { index, old: f.name.clone(), new });
                                    }
                                }
                            });
                            ui.end_row();
                            ui.label(tr("Paper"));
                            egui::ComboBox::from_id_salt("frame_paper").selected_text(f.paper.name()).show_ui(ui, |ui| {
                                for paper in Paper::ALL {
                                    ui.selectable_value(&mut f.paper, paper, paper.name());
                                }
                            });
                            ui.end_row();
                            if f.paper == Paper::Custom {
                                ui.label(tr("Width / height (mm)"));
                                ui.horizontal(|ui| {
                                    ui.add(egui::DragValue::new(&mut f.custom[0]).range(50.0..=5000.0).clamp_existing_to_range(false));
                                    ui.add(egui::DragValue::new(&mut f.custom[1]).range(50.0..=5000.0).clamp_existing_to_range(false));
                                });
                            } else {
                                ui.label(tr("Orientation"));
                                ui.horizontal(|ui| {
                                    ui.radio_value(&mut f.landscape, true, tr("Landscape"));
                                    ui.radio_value(&mut f.landscape, false, tr("Portrait"));
                                });
                            }
                            ui.end_row();
                            ui.label(tr("Border distance (mm)"));
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(&mut f.margin).range(0.0..=50.0).clamp_existing_to_range(false).speed(0.5)).on_hover_text(tr("Left and right"));
                                let mut y = f.margin_y.unwrap_or(f.margin);
                                if ui.add(egui::DragValue::new(&mut y).range(0.0..=50.0).clamp_existing_to_range(false).speed(0.5)).on_hover_text(tr("Top and bottom")).changed() {
                                    f.set_margin_y(Some(y));
                                }
                            });
                            ui.end_row();
                            ui.label(if f.artwork.is_empty() {tr("Show generated frame")} else {tr("Show frame artwork")});
                            ui.checkbox(&mut f.visible, "");
                            ui.end_row();
                            ui.label(tr("Column / row strips"));
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut f.strips, "");
                                let mut row = f.row_strip.unwrap_or(f.strip);
                                let size = |value| egui::DragValue::new(value).range(2.0..=20.0).clamp_existing_to_range(false).speed(0.5).suffix(" mm");
                                ui.add_enabled(f.strips, size(&mut f.strip)).on_hover_text(tr("Height of the column strip"));
                                if ui.add_enabled(f.strips, size(&mut row)).on_hover_text(tr("Width of the row strip")).changed() {
                                    f.set_row_strip(Some(row));
                                }
                            });
                            ui.end_row();
                            ui.label("");
                            ui.add_enabled_ui(f.strips, |ui| {
                                ui.checkbox(&mut f.right_strip, tr("Row labels also on the right"));
                                ui.checkbox(&mut f.bottom_strip, tr("Column labels also at the bottom"));
                            });
                            ui.end_row();
                            ui.label(tr("Columns / rows"));
                            ui.horizontal(|ui| {
                                ui.add_enabled(f.column_areas.is_empty(), egui::DragValue::new(&mut f.columns).range(1..=60).clamp_existing_to_range(false));
                                ui.add_enabled(f.row_areas.is_empty(), egui::DragValue::new(&mut f.rows).range(1..=40).clamp_existing_to_range(false));
                            });
                            ui.end_row();
                            ui.label(tr("Path areas"));
                            ui.vertical(|ui| areas = areas_ui(ui, &mut f));
                            ui.end_row();
                            for (label, value, id_source) in [(tr("Column labels"), &mut f.column_labels, "col_labels"), (tr("Row labels"), &mut f.row_labels, "row_labels")] {
                                ui.label(label);
                                egui::ComboBox::from_id_salt(id_source).selected_text(value.title()).show_ui(ui, |ui| {
                                    for l in [Labels::Numbers, Labels::ZeroBasedNumbers, Labels::Letters] {
                                        ui.selectable_value(value, l, l.title());
                                    }
                                });
                                ui.end_row();
                            }
                            ui.label(tr("Ladder rungs"));
                            // One below the other: a grid does not make room for a row that wraps.
                            ui.vertical(|ui| {
                                let mut on = f.ladder.is_some();
                                let r = ui.checkbox(&mut on, tr("Number the rows as rungs"));
                                r.on_hover_text(tr("A ladder diagram after NFPA 79: one ladder per column, its rows numbered down the first column, then down the next; cross references and device numbers name the rung"));
                                if on != f.ladder.is_some() {
                                    f.ladder = on.then(frame::Ladder::default);
                                }
                                if let Some(l) = f.ladder.as_mut() {
                                    ui.horizontal(|ui| {
                                        ui.label(tr("First rung"));
                                        ui.add(egui::DragValue::new(&mut l.first).range(0..=1).clamp_existing_to_range(false));
                                    });
                                    ui.checkbox(&mut l.page_prefix, tr("After the page (page 20: 2001)"));
                                }
                            });
                            ui.end_row();
                            ui.label(tr("Column numbering"));
                            egui::ComboBox::from_id_salt("col_numbering").selected_text(f.column_numbering.title()).width(180.0).show_ui(ui, |ui| {
                                for n in frame::ColumnNumbering::all() {
                                    ui.selectable_value(&mut f.column_numbering, n, n.title());
                                }
                            })
                            .response
                            .on_hover_text(tr("Whether the columns start again on every page or continue over the pages of the project or of the same structure"));
                            ui.end_row();
                            ui.label(tr("Title block"));
                            let shown = if f.title_block.is_empty() { tr("(project default)").to_string() } else { f.title_block.clone() };
                            egui::ComboBox::from_id_salt("frame_tb").selected_text(shown).width(180.0).show_ui(ui, |ui| {
                                ui.selectable_value(&mut f.title_block, String::new(), tr("(project default)"));
                                for n in &title_blocks {
                                    ui.selectable_value(&mut f.title_block, n.clone(), n);
                                }
                            })
                            .response
                            .on_hover_text(tr("Title block of the pages with this frame that choose none, e.g. a narrower one for A4 portrait"));
                            ui.end_row();
                            ui.label(tr("Title block height (mm)"));
                            ui.add(egui::DragValue::new(&mut f.title_height).range(0.0..=100.0).clamp_existing_to_range(false).speed(0.5))
                                .on_hover_text(tr("Height reserved for the title block on a 400 mm wide border; 0: the standard 32 mm"));
                            ui.end_row();
                        });
                    });
                    if custom.is_none() {
                        ui.weak(tr("Built-in frames cannot be changed; copy one to adapt it."));
                    }
                });
                card_column(ui, 260.0, |ui| {
                    frame_preview(ui, &f, prj, session.page);
                    if !f.artwork.is_empty() {
                        ui.label(tr_fmt!("Frame artwork: {} primitives", f.artwork.len()));
                    }
                    ui.label(RichText::new(f.summary()).strong());
                    let a = f.area();
                    ui.label(tr_fmt!("Drawing area {} x {} mm, column width {} mm", format!("{:.0}", a.width()), format!("{:.0}", a.height()), format!("{:.1}", f.column_width())));
                    if !f.column_areas.is_empty() || !f.row_areas.is_empty() {
                        ui.label(tr_fmt!("Path areas: {} columns, {} rows", f.column_count(), f.row_count()));
                    }
                    ui.label(tr_fmt!("Used by {} pages", used));
                });
            });
        });
    });
    if let Some(a) = areas {
        edit_areas(&mut f, a);
    }
    // The values first: a rename is a step of its own after them.
    let mut errors: Vec<String> = custom.and_then(|i| open_frame(session, i, f).err()).into_iter().collect();
    errors.extend(frame_step(session, pu, step));
    errors
}

/// Runs the click of the plot frame tab, if any; the tab follows the frame it made, renamed or deleted.
/// Gives why it was refused.
pub fn frame_step(session: &mut Session, pu: &mut PagesUi, step: Option<Step>) -> Option<String> {
    let step = step?;
    let shown = match &step {
        Step::CopyFrame { name, .. } | Step::RenameFrame { new: name, .. } => Some(name.clone()),
        Step::DeleteFrame(..) => Some(String::new()),
        _ => None,
    };
    match pages_step(session, step) {
        Ok(_) => {
            if let Some(name) = shown {
                pu.frame.clone_from(&name);
                pu.rename = name;
            }
            None
        }
        Err(e) => Some(e),
    }
}

/// What the page templates tab asks the window to do.
#[derive(Default)]
pub struct TemplatesOut {
    pub notice: Option<String>,
    pub errors: Vec<String>,
    /// The template to insert as a page after the current one.
    pub insert: Option<PageTemplate>,
    pub action: Option<TemplateAction>,
}

#[allow(clippy::too_many_lines)]
pub fn template_tab(session: &mut Session, pu: &mut PagesUi, ui: &mut egui::Ui) -> TemplatesOut {
    let mut out = TemplatesOut::default();
    let mut remove = None;
    let mut step = None;
    toolbar(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Save current page as template…")).clicked() {
                pu.open_save_template(session);
            }
            let page = session.page;
            let pg = &session.prj.pages[page];
            if pg.kind == openecraft_core::model::PageKind::Cover && !openecraft_core::cover::own_layout(&session.prj, pg) {
                let hover = tr("Puts the title, the description and the box of the current cover sheet on the page as texts and a rectangle to move, change or delete; their values stay special texts that follow the project");
                if ui.button(tr("Edit cover sheet layout")).on_hover_text(hover).clicked() {
                    step = Some(Step::EditCover(page));
                }
            }
            if ui.button(tr("Import…")).on_hover_text(tr("Page templates (JSON) from another project")).clicked() {
                out.action = Some(TemplateAction::Import);
            }
            if ui.add_enabled(!session.prj.page_templates.is_empty(), egui::Button::new(tr("Export…"))).on_hover_text(tr("The project's own page templates as a file")).clicked() {
                out.action = Some(TemplateAction::Export);
            }
        });
    });
    ui.add_space(4.0);
    ui.weak(tr("A template sets the page type, plot frame, title block, structure and description of a new page and places its content."));
    ui.add_space(6.0);
    card(ui, |ui| {
        let all = page_templates::all(&session.prj);
        let cols = [
            Column::new("name", tr("Name")),
            Column::new("kind", tr("Page type")),
            Column::new("frame", tr("Plot frame")),
            Column::new("description", tr("Description")),
            Column::new("content", tr("Content")),
            Column::new("actions", "").fixed(190.0),
        ];
        let mut table = Table::new(ui, "page_templates", &cols);
        let meta: Vec<_> = all.iter().map(|t| {
            let standard = session.prj.shadowed("page_template", &t.name).map(str::to_string);
            let own = standard.is_none() && session.prj.page_templates.iter().any(|x| x.name == t.name);
            let base_name = page_templates::display_name(&t.name);
            let display = match &standard {
                Some(s) => tr_fmt!("{} (standard {})", base_name, s),
                None if own => base_name.clone(),
                None => tr_fmt!("{} (built-in)", base_name),
            };
            let kind_txt = t.kind.label();
            let frame_txt = if t.frame.is_empty() { tr("(project default)").to_string() } else { frame::display_name(&t.frame) };
            let n = (t.content.symbols.len() + t.content.wires.len() + t.content.texts.len() + t.content.shapes.len()).to_string();
            (standard, own, base_name, display, kind_txt, frame_txt, n)
        }).collect();
        if table.fit_all_requested() {
            table.fit_all_content(ui, |col| -> Vec<&str> {
                match col {
                    0 => meta.iter().take(500).map(|m| m.3.as_str()).collect(),
                    1 => meta.iter().take(500).map(|m| m.4.as_str()).collect(),
                    2 => meta.iter().take(500).map(|m| m.5.as_str()).collect(),
                    3 => all.iter().take(500).map(|t| t.description.as_str()).collect(),
                    4 => meta.iter().take(500).map(|m| m.6.as_str()).collect(),
                    _ => Vec::new(),
                }
            });
        } else if let Some(col) = table.auto_size_column() {
            match col {
                0 => table.fit_content(ui, col, meta.iter().map(|m| m.3.as_str())),
                1 => table.fit_content(ui, col, meta.iter().map(|m| m.4.as_str())),
                2 => table.fit_content(ui, col, meta.iter().map(|m| m.5.as_str())),
                3 => table.fit_content(ui, col, all.iter().map(|t| t.description.as_str())),
                4 => table.fit_content(ui, col, meta.iter().map(|m| m.6.as_str())),
                _ => {}
            }
        }
        let mut order: Vec<usize> = (0..all.len()).collect();
        if let Some(sort) = table.sort() {
            order.sort_by(|&a, &b| {
                let cell = |i: usize| match sort.column {
                    0 => meta[i].3.as_str(),
                    1 => meta[i].4.as_str(),
                    2 => meta[i].5.as_str(),
                    3 => all[i].description.as_str(),
                    4 => meta[i].6.as_str(),
                    _ => "",
                };
                sort.compare(cell(a), cell(b))
            });
        }
        let wrap = table.wrap();
        table.hold_order(ui, &mut order);
        table.show_wrapped(ui, order.len(), |ui, widths, base_height| {
            let font = egui::TextStyle::Body.resolve(ui.style());
            order.iter().map(|&i| {
                [meta[i].3.as_str(), meta[i].4.as_str(), meta[i].5.as_str(), all[i].description.as_str(), meta[i].6.as_str()]
                    .iter()
                    .enumerate()
                    .fold(base_height, |h, (c, txt)| {
                        let Some(&w) = widths.get(c) else { return h };
                        h.max(wrapped_cell_height(ui, txt, &font, w))
                    })
            }).collect()
        }, |_, _| {}, |row_ui, mut row| {
            let i = order[row.index()];
            let t = &all[i];
            let (ref standard, own, ref name, ref display, ref kind_txt, ref frame_txt, ref n) = meta[i];
            let menu = row_menu::begin(row_ui, ("template", &t.name));
            let cell_label = |ui: &mut egui::Ui, rt: RichText, tip: &str| {
                let label = if wrap { egui::Label::new(rt).wrap() } else { egui::Label::new(rt).truncate() };
                ui.add(label).on_hover_text(tip);
            };
            row.col(|ui| {
                let rt = if standard.is_none() && own { RichText::new(display).strong() } else { RichText::new(display) };
                cell_label(ui, rt, display);
            });
            row.col(|ui| cell_label(ui, RichText::new(kind_txt), kind_txt));
            row.col(|ui| cell_label(ui, RichText::new(frame_txt), frame_txt));
            row.col(|ui| cell_label(ui, RichText::new(&t.description), &t.description));
            row.col(|ui| cell_label(ui, RichText::new(n), n));
            row.col(|ui| {
                ui.horizontal(|ui| {
                    if ui.button(tr("Insert page")).on_hover_text(tr("New page after the current one")).offered(tr("Insert page")).clicked() {
                        out.insert = Some(t.clone());
                    }
                    let copy_hover = if t.kind == openecraft_core::model::PageKind::Cover { tr("A template of the project to change; a cover sheet gets its layout as texts and a box to edit") } else { tr("A template of the project to change") };
                    if icons::button(ui, Icon::Copy, copy_hover).clicked() {
                        pu.copy_template = Some((t.name.clone(), tr_fmt!("{} (copy)", name)));
                    }
                    if own && icons::button(ui, Icon::Delete, tr("Delete")).clicked() {
                        remove = Some(t.name.clone());
                    }
                });
            });
            menu.end_at(row_ui, &[row.response().rect]);
        });
    });
    if let Some((from, mut name)) = pu.copy_template.take() {
        let mut keep = true;
        ui.horizontal(|ui| {
            ui.label(tr_fmt!("Copy of {} named", page_templates::display_name(&from)));
            let r = ui.add(openecraft_ui::ui_kit::text_field(ui, &mut name, 200.0));
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if ui.add_enabled(!name.trim().is_empty(), egui::Button::new(tr("Copy"))).clicked() || (enter && !name.trim().is_empty()) {
                step = Some(Step::CopyTemplate { from: from.clone(), name: name.trim().to_string() });
                keep = false;
            }
            if ui.button(tr("Cancel")).clicked() {
                keep = false;
            }
        });
        if keep {
            pu.copy_template = Some((from, name));
        }
    }
    if let Some(step) = step {
        let done = match &step {
            Step::CopyTemplate { name, .. } => tr_fmt!("Page template {} saved", name),
            _ => tr("The cover sheet has its own layout now").to_string(),
        };
        match pages_step(session, step) {
            Ok(_) => out.notice = Some(done),
            Err(e) => out.errors.push(e),
        }
    }
    if let Some(name) = remove {
        out.errors.extend(pages_step(session, Step::DeleteTemplate(name)).err());
    }
    out
}
