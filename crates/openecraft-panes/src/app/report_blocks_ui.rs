//! Report blocks window: report pages generated together (report, scheme, one page
//! set per strip, plug, cable …), generating them again, and the output of report
//! pages into another project.

use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu::{self, Offered};
use openecraft_i18n::{tr, tr_fmt};
use super::edit_copy;
use crate::session::Session;
use openecraft_core::engine::{FieldValue, Op, TypedOp};
use openecraft_core::forms;
use openecraft_core::model::ReportId;
use openecraft_core::model::Project;
use openecraft_core::report_blocks::{self, BlockLevel, BlockNode, ReportBlock};
use openecraft_core::sections;

#[derive(Default)]
pub struct ReportBlocksUi {
    pub open: bool,
    pub selected: Option<usize>,
    /// Name being edited (applied when it is unique).
    pub name: String,
    /// The stored name `name` was made from, to refill it when the block's name changes under it (undo, import).
    pub name_from: String,
    /// Output only the pages of the selected block, otherwise all report pages.
    pub output_block: bool,
    /// Pages to output, until the target project is loaded.
    pub pending_output: Option<Vec<usize>>,
}

pub enum Action {
    Generate(usize),
    GenerateAll,
    Delete(usize),
    Detach(usize),
    GenerateLevel(LevelBlocks),
    DeleteLevel(LevelBlocks),
    Freeze(usize, bool),
    Follow(usize, bool),
    Output,
}

/// A click of the pane: one undo step each.
pub enum Step {
    /// A new block with the name.
    Add(String),
    /// Gives the block of the row and the name the new name.
    Rename(usize, String, String),
    /// Removes the block of the row and the name (the pages it generated stay).
    Delete(usize, String),
    /// Detaches the pages of the frozen block of the row and the name.
    Detach(usize, String),
    /// Deletes the blocks at and below the level with the pages they generated.
    DeleteLevel(LevelBlocks),
}

/// A level of the tree of the pane with the blocks it shows, the ones its buttons act on.
#[derive(Clone, Debug, PartialEq)]
pub struct LevelBlocks {
    /// `=A1+CAB1`.
    pub designation: String,
    pub names: Vec<String>,
}

/// What the pane asks of the app after drawing.
#[derive(Default)]
pub struct ReportBlocksOut {
    /// Message of a generation, or the reason it failed.
    pub notice: Option<Result<String, String>>,
    /// Generate the pages of all blocks again.
    pub generate_all: bool,
    /// Generate the pages of this block.
    pub generate: Option<usize>,
    /// Generate the pages of the blocks at and below this level.
    pub generate_level: Option<LevelBlocks>,
    /// Freeze this block (true) or let it follow its report again.
    pub freeze: Option<(usize, bool)>,
    /// Let this block follow the project (true) or not any more.
    pub follow: Option<(usize, bool)>,
    /// Ask for the project file to output the report pages to.
    pub output_target: bool,
}

#[allow(clippy::too_many_lines)]
/// Draws the pane; `reports` are the reports a block can generate, by id and title, `stale` says which blocks are out of
/// date ([`Session::outdated_blocks`]).
pub fn report_blocks_pane(session: &mut Session, st: &mut ReportBlocksUi, reports: &[(ReportId, String)], stale: &[bool], ui: &mut egui::Ui) -> ReportBlocksOut {
    let mut out = ReportBlocksOut::default();
    {
        let mut action = None;
        let mut steps = Vec::new();
        let title_of = |id: ReportId| reports.iter().find(|(k, _)| *k == id).map(|(_, t)| t.clone()).unwrap_or_else(|| id.title());
        let (blocks, new_name) = ui.scope(|ui| {
            let ru = &mut *st;
            let prj = &session.prj;
            let mut blocks = prj.report_blocks.clone();
            let mut new_name = None;
            openecraft_ui::ui_kit::toolbar(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if icons::text_button(ui, Icon::Plus, tr("New block")).clicked() {
                        let name = (1..).map(|i| tr_fmt!("Block {}", i)).find(|n| !blocks.iter().any(|b| &b.name == n)).unwrap_or_default();
                        steps.push(Step::Add(name));
                    }
                    let any = !blocks.is_empty();
                    if ui.add_enabled_ui(any, |ui| icons::text_button(ui, Icon::Rotate, tr("Generate all"))).inner.on_hover_text(tr("Generates the pages of all report blocks again")).clicked() {
                        action = Some(Action::GenerateAll);
                    }
                });
            });
            if ru.selected.is_some_and(|i| i >= blocks.len()) {
                ru.selected = None;
            }
            egui::Panel::bottom("report_blocks_output").frame(egui::Frame::NONE).show(ui, |ui| {
                ui.add_space(4.0);
                openecraft_ui::ui_kit::card(ui, |ui| {
                    openecraft_ui::ui_kit::card_header(ui, tr("Output to another project"));
                    ui.horizontal_wrapped(|ui| {
                        ui.radio_value(&mut ru.output_block, false, tr("All report pages"));
                        ui.add_enabled_ui(ru.selected.is_some(), |ui| ui.radio_value(&mut ru.output_block, true, tr("Pages of the selected block")));
                        if ui
                            .button(tr("Output to project…"))
                            .on_hover_text(tr("Copies the report pages as fixed pages into another project file; pages output from this project before are replaced"))
                            .clicked()
                        {
                            action = Some(Action::Output);
                        }
                    });
                });
            });
            egui::Panel::left("report_blocks_tree").resizable(true).default_size(240.0).min_size(140.0).frame(egui::Frame::NONE.inner_margin(egui::Margin { right: 6, ..Default::default() })).show(ui, |ui| {
                openecraft_ui::ui_kit::card(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("rbtree_scroll").auto_shrink([false, false]).show(ui, |ui| {
                        let tree = report_blocks::block_tree(prj, &BlockLevel::default());
                        level_rows(ui, prj, &tree, stale, ru, &mut action);
                        if blocks.is_empty() {
                            ui.weak(tr("A report block generates the pages of a report, e.g. one terminal diagram per strip, and updates them."));
                        }
                    });
                });
            });
            egui::CentralPanel::default().frame(egui::Frame::NONE.inner_margin(egui::Margin { left: 6, ..Default::default() })).show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt("rbdetail_scroll").auto_shrink([false, false]).show(ui, |ui| {
                    openecraft_ui::ui_kit::card(ui, |ui| {
                        let Some(i) = ru.selected else {
                            ui.weak(tr("Select a report block."));
                            return;
                        };
                        let schemes = forms::scheme_names(prj, blocks[i].kind);
                        let name_id = ui.make_persistent_id("rbname");
                        if ru.name.is_empty() || (ru.name_from != blocks[i].name && !ui.memory(|m| m.has_focus(name_id))) {
                            ru.name = blocks[i].name.clone();
                            ru.name_from = blocks[i].name.clone();
                        }
                        let mut rename = false;
                        egui::Grid::new("rblock").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                            let b = &mut blocks[i];
                            ui.label(tr("Name"));
                            rename = ui.add(egui::TextEdit::singleline(&mut ru.name).id(name_id).desired_width(240.0)).lost_focus();
                            ui.end_row();
                            ui.label(tr("Report"));
                            let kind = b.kind;
                            egui::ComboBox::from_id_salt("rbkind").selected_text(title_of(kind)).width(240.0).show_ui(ui, |ui| {
                                for (k, title) in reports {
                                    ui.selectable_value(&mut b.kind, *k, title);
                                }
                            });
                            if b.kind != kind {
                                b.scheme.clear();
                            }
                            ui.end_row();
                            ui.label(tr("Scheme"));
                            let standard = tr("Standard form of the report");
                            let current = if b.scheme.is_empty() { standard.to_string() } else { b.scheme.clone() };
                            egui::ComboBox::from_id_salt("rbscheme").selected_text(current).width(240.0).show_ui(ui, |ui| {
                                ui.selectable_value(&mut b.scheme, String::new(), standard);
                                for s in &schemes {
                                    let title = openecraft_canvas::with_standard(prj, "report_scheme", &openecraft_core::model::standards::scheme_key(b.kind, s), s.clone());
                                    ui.selectable_value(&mut b.scheme, s.clone(), title);
                                }
                            });
                            ui.end_row();
                            ui.label("");
                            ui.checkbox(&mut b.per_group, tr("New pages for every group (strip, plug, cable, device …)"));
                            ui.end_row();
                            ui.label("");
                            ui.add_enabled(b.per_group, egui::Checkbox::new(&mut b.empty_page, tr("A page without rows while no group has any"))).on_hover_text(tr("Without it, a report with no rows has no page. A block without groups always has one."));
                            ui.end_row();
                            ui.label(tr("Least rows of a group"));
                            ui.add_enabled(!b.per_group, egui::DragValue::new(&mut b.group_rows).range(0..=100).clamp_existing_to_range(false))
                                .on_hover_text(tr("Several groups on one page: a group starts on a page only where this many of its rows, or all of them, fit; 0: the rows run on whatever their group"));
                            ui.end_row();
                            ui.label("");
                            let mut auto = b.auto;
                            if ui.add_enabled(!b.frozen, egui::Checkbox::new(&mut auto, tr("Follows the project: pages added and removed with the rows"))).changed() {
                                action = Some(Action::Follow(i, auto));
                            }
                            ui.end_row();
                            ui.label(tr("Groups"));
                            ui.add_enabled(b.per_group, egui::TextEdit::singleline(&mut b.groups).hint_text(tr("all, or e.g. -X*, -W1")).desired_width(240.0));
                            ui.end_row();
                            ui.label(tr("Function"));
                            ui.add(openecraft_ui::ui_kit::text_field(ui, &mut b.function, 120.0).prefix("="));
                            ui.end_row();
                            ui.label(tr("Location"));
                            ui.add(openecraft_ui::ui_kit::text_field(ui, &mut b.location, 120.0).prefix("+"));
                            ui.end_row();
                            ui.label("");
                            ui.add_enabled(b.per_group, egui::Checkbox::new(&mut b.own_structure, tr("Pages in the structure of their group")))
                                .on_hover_text(tr("The pages of a group take the function and location of its device tag instead of those of the block"));
                            ui.end_row();
                            ui.label(tr("Page description"));
                            ui.add(egui::TextEdit::singleline(&mut b.description).hint_text(tr("automatic, or e.g. {report} {from} – {to}")).desired_width(240.0))
                                .on_hover_text(tr("Description of the generated pages; {report}, {group}, {from}, {to}, {page}, {pages} and column names in braces are replaced; empty: the title of the report with the group"));
                            ui.end_row();
                            ui.label(tr("Page numbers"));
                            numbering_ui(ui, &mut b.numbering);
                            ui.end_row();
                            ui.label(tr("Condition"));
                            ui.vertical(|ui| {
                                ui.add(egui::TextEdit::singleline(&mut b.condition).hint_text("project.name = \"…\"").desired_width(240.0))
                                    .on_hover_text(tr("Format of the project that says whether the block applies, e.g. project.name = \"Line 1\"; a block that does not apply has no pages; empty: it applies"));
                                match report_blocks::applies(prj, b) {
                                    Ok(true) => {}
                                    Ok(false) => drop(ui.weak(tr("Does not apply to this project"))),
                                    Err(e) => drop(ui.colored_label(ui.visuals().warn_fg_color, e)),
                                }
                            });
                            ui.end_row();
                            if !prj.sections.is_empty() {
                                ui.label(tr("Section"));
                                let first = tr("Section of its first page");
                                let current = if sections::get(prj, b.section).is_some() { sections::title(prj, b.section) } else { first.to_string() };
                                egui::ComboBox::from_id_salt("rbsection").selected_text(current).width(240.0).show_ui(ui, |ui| {
                                    ui.selectable_value(&mut b.section, 0, first);
                                    for (id, depth) in sections::tree(prj) {
                                        ui.selectable_value(&mut b.section, id, format!("{}{}", "    ".repeat(depth), sections::title(prj, id)));
                                    }
                                });
                                ui.end_row();
                            }
                        });
                        if rename {
                            if ru.name.trim() == blocks[i].name {
                                // Only spaces typed: nothing to rename.
                                ru.name = blocks[i].name.clone();
                            } else {
                                new_name = Some((i, blocks[i].name.clone(), ru.name.clone()));
                            }
                        }
                        // The table comes from the worker where there is one (nothing is shown until it is ready).
                        if let Some(table) = session.report(blocks[i].kind) {
                            let n = report_blocks::block_pages_of(prj, Some(&table), &blocks[i]).len();
                            ui.weak(tr_fmt!("Generates {} pages", n));
                        } else if session.report_pending(blocks[i].kind) {
                            ui.spinner();
                        }
                        let menu = row_menu::actions(ui, "report_block").named(&blocks[i].name);
                        ui.horizontal_wrapped(|ui| {
                            let frozen = blocks[i].frozen;
                            if ui.add_enabled_ui(!frozen, |ui| icons::text_button(ui, Icon::Rotate, tr("Generate"))).inner.on_hover_text(tr("Replaces the pages of this block")).clicked() {
                                action = Some(Action::Generate(i));
                            }
                            let mut now = frozen;
                            if ui.checkbox(&mut now, tr("Frozen")).on_hover_text(tr("The block is not generated again and its pages keep the content they show now")).offered_switch(tr("Frozen"), &mut now).changed() {
                                action = Some(Action::Freeze(i, now));
                            }
                            if ui.add_enabled(frozen, egui::Button::new(tr("Detach pages"))).on_hover_text(tr("The pages become pages of their own that keep their content; the block has none until it is unfrozen and generated")).offered(tr("Detach pages")).clicked() {
                                action = Some(Action::Detach(i));
                            }
                            if icons::text_button(ui, Icon::Delete, tr("Delete")).on_hover_text(tr("The pages it generated stay")).clicked() {
                                action = Some(Action::Delete(i));
                            }
                        });
                        menu.end_actions(ui.ctx());
                    });
                });
            });
            (blocks, new_name)
        })
        .inner;
        let refuse = |out: &mut ReportBlocksOut, error: String| {
            out.notice.get_or_insert(Err(error));
        };
        if let Err(error) = open_report_blocks(session, blocks.clone()) {
            refuse(&mut out, error);
        }
        if let Some((row, old, new)) = new_name {
            steps.push(Step::Rename(row, old, new));
        }
        match action {
            // The app generates them from the analysis of the project as it is now ([`App::generate_report_block`]).
            Some(Action::Generate(i)) => out.generate = Some(i),
            Some(Action::GenerateAll) => out.generate_all = true,
            Some(Action::Delete(i)) => steps.push(Step::Delete(i, blocks[i].name.clone())),
            Some(Action::Detach(i)) => steps.push(Step::Detach(i, blocks[i].name.clone())),
            Some(Action::Freeze(i, frozen)) => out.freeze = Some((i, frozen)),
            Some(Action::Follow(i, auto)) => out.follow = Some((i, auto)),
            Some(Action::GenerateLevel(level)) => out.generate_level = Some(level),
            Some(Action::DeleteLevel(level)) => steps.push(Step::DeleteLevel(level)),
            Some(Action::Output) => {
                let block = st.selected.filter(|_| st.output_block).map(|i| session.prj.report_blocks[i].name.clone());
                let pages = report_blocks::report_pages(&session.prj, block.as_deref());
                if pages.is_empty() {
                    out.notice = Some(Ok(tr("No report pages to output").to_string()));
                } else {
                    st.pending_output = Some(pages);
                    out.output_target = true;
                }
            }
            None => {}
        }
        for step in steps {
            let (added, deleted) = (matches!(step, Step::Add(..)), matches!(step, Step::Delete(..) | Step::DeleteLevel(..)));
            let renamed = if let Step::Rename(row, ..) = &step { Some(*row) } else { None };
            match report_blocks_step(session, step) {
                Ok(()) if deleted => st.selected = None,
                Ok(()) if added => {
                    st.selected = Some(session.prj.report_blocks.len() - 1);
                    st.name.clear();
                }
                Ok(()) => {}
                Err(error) => {
                    // A refused rename shows the name the block has.
                    if let Some(name) = renamed.and_then(|row| session.prj.report_blocks.get(row)).map(|b| b.name.clone()) {
                        st.name = name;
                    }
                    refuse(&mut out, error);
                }
            }
        }
        session.page = session.page.min(session.prj.pages.len() - 1);
    }
    out
}

/// The page numbering of a block.
fn numbering_ui(ui: &mut egui::Ui, numbering: &mut Option<report_blocks::BlockNumbering>) {
    ui.vertical(|ui| {
        let mut on = numbering.is_some();
        if ui.checkbox(&mut on, tr("Number the pages with every generation")).on_hover_text(tr("Without it, pages keep the names they have")).changed() {
            *numbering = on.then(Default::default);
        }
        let Some(n) = numbering else { return };
        ui.horizontal(|ui| {
            ui.label(tr("Offset"));
            ui.add(egui::DragValue::new(&mut n.offset).range(1..=10_000).clamp_existing_to_range(false)).on_hover_text(tr("Distance from the last page before the block; 1: the next number"));
            ui.label(tr("Next multiple of"));
            ui.add(egui::DragValue::new(&mut n.round).range(0..=10_000).clamp_existing_to_range(false)).on_hover_text(tr("Page 12 and an offset of 5 give 20 for 10; 0: any number"));
        });
        ui.checkbox(&mut n.every_group, tr("Offset for every group"));
        ui.checkbox(&mut n.subpages, tr("Further pages of a group as subpages (20.1, 20.2)"));
    });
}

/// Generates the pages of the block of the row `i` named `name` from `analysis` as one undo step; gives how many. A
/// block that is not at its row with its name any more, or pages that cannot be generated (locked), change nothing and
/// make no step.
pub fn generate_block(session: &mut Session, analysis: &openecraft_core::analysis::Analysis, i: usize, name: &str) -> Result<usize, String> {
    if session.prj.report_blocks.get(i).is_none_or(|b| b.name != name) {
        return Err(tr_fmt!("No report block {}", name));
    }
    let mut n = 0;
    edit_copy(session, "generate_report_block", |prj| {
        n = report_blocks::generate(prj, analysis, i)?;
        Ok(())
    })?;
    Ok(n)
}

/// Freezes the block of the row `i` named `name` with the content its pages show by `analysis`, or lets it follow its
/// report again, as one undo step.
pub fn freeze_block(session: &mut Session, analysis: &openecraft_core::analysis::Analysis, i: usize, name: &str, frozen: bool) -> Result<(), String> {
    if session.prj.report_blocks.get(i).is_none_or(|b| b.name != name) {
        return Err(tr_fmt!("No report block {}", name));
    }
    edit_copy(session, "set_report_block", |prj| report_blocks::set_frozen(prj, analysis, i, frozen))
}

/// Lets the block of the row `i` named `name` follow the project or not any more, as one undo step. Its pages are
/// generated with it, so that a block that stops following knows the report they are of.
pub fn follow_block(session: &mut Session, analysis: &openecraft_core::analysis::Analysis, i: usize, name: &str, auto: bool) -> Result<(), String> {
    if session.prj.report_blocks.get(i).is_none_or(|b| b.name != name) {
        return Err(tr_fmt!("No report block {}", name));
    }
    edit_copy(session, "set_report_block_pages", |prj| {
        prj.report_blocks[i].auto = auto;
        match report_blocks::generate(prj, analysis, i) {
            // Switched off all the same (a locked page): the pages stay as they are, without a hash to compare them with.
            Err(_) if !auto => prj.report_blocks[i].result.clear(),
            done => {
                done?;
            }
        }
        Ok(())
    })
}

/// The blocks and fixed pages of `node`, then its levels below, each with its actions: the
/// tree of the report blocks by structure level.
fn level_rows(ui: &mut egui::Ui, prj: &Project, node: &BlockNode, stale: &[bool], ru: &mut ReportBlocksUi, action: &mut Option<Action>) {
    for &i in &node.blocks {
        let b = &prj.report_blocks[i];
        let pages = report_blocks::report_pages(prj, Some(&b.name));
        let frozen = pages.iter().filter(|&&p| prj.pages[p].report.as_ref().is_some_and(|r| r.frozen.is_some())).count();
        let text = if frozen == 0 {
            tr_fmt!("{} – {} ({} pages)", b.name, b.kind.title(), pages.len())
        } else {
            tr_fmt!("{} – {} ({} pages, {} frozen)", b.name, b.kind.title(), pages.len(), frozen)
        };
        let clicked = ui.horizontal(|ui| {
            let clicked = ui.selectable_label(ru.selected == Some(i), text).opens("report_block", &b.name, ru.selected == Some(i)).clicked();
            if b.frozen {
                ui.weak(tr("Frozen"));
            } else if stale.get(i) == Some(&true) {
                ui.colored_label(ui.visuals().warn_fg_color, tr("Out of date")).on_hover_text(tr("The report has changed since its pages were generated"));
            }
            clicked
        });
        if clicked.inner {
            ru.selected = Some(i);
            ru.name.clear();
        }
    }
    for &p in &node.fixed {
        let page = &prj.pages[p];
        ui.weak(match &page.report {
            Some(r) if r.held => tr_fmt!("{} (frozen page)", page.name),
            Some(r) if r.is_output() => tr_fmt!("{} (fixed page from another project)", page.name),
            _ => tr_fmt!("{} (fixed page)", page.name),
        });
    }
    for child in &node.children {
        let menu = row_menu::begin(ui, ("level", child.level.designation()));
        let designation = child.level.designation();
        let id = ui.make_persistent_id(("rblevel", &designation));
        // The buttons act on the blocks shown below the level; a level of fixed pages only has none.
        let names: Vec<String> = child.subtree().into_iter().map(|i| prj.report_blocks[i].name.clone()).collect();
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, true)
            .show_header(ui, |ui| {
                ui.label(&designation);
                if names.is_empty() {
                    return;
                }
                let level = || LevelBlocks { designation: designation.clone(), names: names.clone() };
                if icons::button(ui, Icon::Rotate, tr("Generates the pages of the report blocks at and below this level again")).clicked() {
                    *action = Some(Action::GenerateLevel(level()));
                }
                if icons::button(ui, Icon::Delete, tr("Deletes the report blocks at and below this level with the pages they generated")).clicked() {
                    *action = Some(Action::DeleteLevel(level()));
                }
            })
            .body(|ui| level_rows(ui, prj, child, stale, ru, action));
        menu.end(ui);
    }
}

/// Generates the pages of the blocks of `level` from `analysis` as one undo step; gives what it did. Pages that
/// cannot be generated (locked) change nothing and make no step.
pub fn generate_level(session: &mut Session, analysis: &openecraft_core::analysis::Analysis, level: &LevelBlocks) -> Result<report_blocks::Generated, String> {
    let mut done = report_blocks::Generated::default();
    edit_copy(session, "update_report_level", |prj| {
        done = report_blocks::generate_blocks(prj, analysis, &level.names)?;
        Ok(())
    })?;
    Ok(done)
}

/// What the generation of the blocks of a level tells: the pages, and the blocks whose report is not there.
pub fn level_notice(designation: &str, done: &report_blocks::Generated) -> String {
    let pages: usize = done.blocks.iter().map(|(_, n)| n).sum();
    if done.skipped.is_empty() {
        tr_fmt!("Report blocks at {}: {} pages generated", designation, pages)
    } else {
        tr_fmt!("Report blocks at {}: {} pages generated; {} kept their pages, their report is not available", designation, pages, done.skipped.join(", "))
    }
}

/// Generates the pages of every report block again as one undo step; gives how many. When one block cannot be
/// generated nothing changes and no step is made. The analysis shown is read where it is of the project as it is now
/// and has the reports of the blocks; otherwise one is built here.
pub fn generate_all(session: &mut Session) -> Result<usize, String> {
    let mut n = 0;
    let has = |id: &ReportId| session.analysis.reports().iter().any(|r| r.name == id.as_str());
    if session.analysis_current() && session.analysis.id != 0 && session.prj.report_blocks.iter().all(|b| has(&b.kind)) {
        // The analysis is only read; it is moved out while the session commits.
        let analysis = std::mem::take(&mut session.analysis);
        let done = edit_copy(session, "generate_report_blocks", |prj| {
            n = report_blocks::generate_all_from(prj, &analysis)?;
            Ok(())
        });
        session.analysis = analysis;
        return done.map(|()| n);
    }
    // The reports of the plugins (with the code steps of report definitions), then those the analysis may not know yet.
    let known = session.analysis.reports().to_vec();
    edit_copy(session, "generate_report_blocks", |prj| {
        let mut reports = known;
        for r in openecraft_analysis::builtin_reports(prj) {
            if !reports.iter().any(|o| o.name == r.name) {
                reports.push(r);
            }
        }
        n = report_blocks::generate_all_with(prj, reports)?;
        Ok(())
    })?;
    Ok(n)
}

/// The report blocks `after` instead of the project's, as an edit that stays open while the user types or picks:
/// one undo step at the commit after the gesture.
pub fn open_report_blocks(session: &mut Session, after: Vec<ReportBlock>) -> Result<(), String> {
    if after == session.prj.report_blocks {
        return Ok(());
    }
    // Made from the project's own field: the op fits.
    let op = TypedOp::set_field(FieldValue::report_blocks(session.prj.report_blocks.clone()), FieldValue::report_blocks(after));
    session.apply_ops(vec![Op::Typed(op)]).map_err(|e| e.to_string())
}

/// Runs the click `step` as one undo step. A block that is not at its row with its name any more, or a name that is
/// empty or taken, is refused and changes nothing; a rename to the same name (spaces aside) is no step.
pub fn report_blocks_step(session: &mut Session, step: Step) -> Result<(), String> {
    let gone = || tr("The report block has changed").to_string();
    match step {
        Step::Add(name) => edit_copy(session, "edit_report_blocks", |prj| {
            if name.trim().is_empty() || prj.report_blocks.iter().any(|b| b.name == name) {
                return Err(tr("The name is empty or used by another report block").to_string());
            }
            let id = prj.new_id();
            prj.report_blocks.push(ReportBlock { id, name, ..Default::default() });
            Ok(())
        }),
        Step::Rename(row, old, new) => edit_copy(session, "rename_report_block", |prj| {
            if prj.report_blocks.get(row).is_none_or(|b| b.name != old) {
                return Err(gone());
            }
            let new = new.trim();
            if new == old {
                return Ok(());
            }
            if new.is_empty() || prj.report_blocks.iter().any(|b| b.name == new) {
                return Err(tr("The name is empty or used by another report block").to_string());
            }
            report_blocks::rename_block_at(prj, row, new);
            Ok(())
        }),
        Step::Delete(row, name) => edit_copy(session, "delete_report_block", |prj| {
            if prj.report_blocks.get(row).is_none_or(|b| b.name != name) {
                return Err(gone());
            }
            report_blocks::remove_block(prj, row);
            Ok(())
        }),
        Step::Detach(row, name) => edit_copy(session, "detach_report_pages", |prj| {
            if prj.report_blocks.get(row).is_none_or(|b| b.name != name) {
                return Err(gone());
            }
            report_blocks::detach_pages(prj, row).map(drop)
        }),
        Step::DeleteLevel(level) => edit_copy(session, "delete_report_level", |prj| report_blocks::delete_blocks(prj, &level.names).map(drop)),
    }
}
