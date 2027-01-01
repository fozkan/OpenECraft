//! Integration window: exchange with ERP, PDM, PLM, ECAD, MCAD, procurement and
//! wiring machines through the connectors of the integration layer. Imports are shown
//! as a list of changes (conflicts unchecked) and the checked ones are taken over.

use super::{edit_copy, plugins_ui};
use crate::session::Session;
use openecraft_api::Plugins;
use openecraft_core::analysis::Analysis;
use openecraft_core::engine::{FieldValue, Op, TypedOp};
use openecraft_core::model::Project;
use egui::RichText;
use openecraft_i18n::{tr, tr_fmt};
use openecraft_integration::integration::{self, Change, Connector, Direction, Field, Preview, Profile, CONNECTORS};
use openecraft_ui::icons::{self, Icon};
use openecraft_ui::row_menu::{self, Offered};
use openecraft_ui::table::{Column, Table, wrapped_cell_height};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Exchange,
    Profiles,
    Linked,
    Log,
}

/// A file of another system that was read.
pub struct Import {
    pub connector: usize,
    pub name: String,
    pub text: String,
    pub mapping: BTreeMap<String, String>,
    pub preview: Result<Preview, String>,
    /// History revision the preview was computed for.
    pub rev: u64,
    pub checked: BTreeSet<usize>,
}

#[derive(Default)]
pub struct IntegrationUi {
    pub open: bool,
    pub tab: Tab,
    pub connector: usize,
    /// Profile whose column mapping imports use, empty for none.
    pub profile: String,
    pub import: Option<Import>,
    pub new_profile: String,
}

pub enum Action {
    Export,
    ExportExchange,
    Import,
    Apply,
    Discard,
    AddProfile,
    RemoveProfile(usize, String),
}

/// A click of the Integration pane that changes the project.
pub enum Step {
    /// Writes the file for the connector: the values of the export become the baseline of later imports and the
    /// exchange is logged.
    Export(&'static Connector, String),
    /// Takes the changes of an import over (checked conflicts overwrite) on the date.
    Apply(&'static Connector, Vec<Change>, String),
    /// A profile of the name for the connector, without a mapping.
    AddProfile(String, &'static str),
    /// Removes the profile in the row, if it still has the name.
    RemoveProfile(usize, String),
}

/// What a [`Step`] gives back.
#[derive(Debug, PartialEq)]
pub enum Done {
    Nothing,
    /// The text of the file an export wrote.
    Text(String),
    /// The number of values an import took over.
    Count(usize),
}

/// Runs `f` on a copy of the project with the analysis the connectors read, as one undo step named `command` (an edit
/// still open is committed first). The analysis is made from the project as the step finds it; it is moved out of the
/// session while the step runs, so the copy `edit_copy` makes is the only one.
fn edit_with_analysis<R>(session: &mut Session, plugins: &Plugins, command: &str, f: impl FnOnce(&mut Project, &Analysis) -> R) -> Result<R, String> {
    if session.has_open_ops() {
        session.commit(true);
    }
    session.analysis_now(plugins);
    let analysis = std::mem::take(&mut session.analysis);
    let mut done = None;
    let result = edit_copy(session, command, |prj| {
        done = Some(f(prj, &analysis));
        Ok(())
    });
    session.analysis = analysis;
    result?;
    done.ok_or_else(|| "the step did not run".to_string())
}

/// Runs the click `step` as one undo step. Adding a profile runs the command `set_integration_profile` of the integration
/// plugin, which gives an error, and changes nothing, when the plugin is switched off; the others have no command that
/// does exactly this (the command trims names and removes by name) and are steps of the pane, addressing the row.
pub fn integration_step(session: &mut Session, plugins: &Plugins, step: Step) -> Result<Done, String> {
    match step {
        Step::Export(c, date) => edit_with_analysis(session, plugins, "export_integration", |prj, an| integration::export(prj, an, c, &date)).map(Done::Text),
        Step::Apply(c, changes, date) => edit_with_analysis(session, plugins, "import_integration", |prj, an| integration::apply(prj, an, c, &changes, true, &date)).map(Done::Count),
        Step::AddProfile(name, connector) => {
            let name = name.trim();
            if name.is_empty() || session.prj.integration.profile(name).is_some() {
                return Err(tr("A profile needs a name that no other profile has").to_string());
            }
            plugins_ui::run_named(session, plugins, "set_integration_profile", json!({ "name": name, "connector": connector })).map(|_| Done::Nothing)
        }
        Step::RemoveProfile(row, name) => edit_copy(session, "remove_integration_profile", |prj| {
            if prj.integration.profiles.get(row).is_none_or(|p| p.name != name) {
                return Err(tr("The profile is not there any more").to_string());
            }
            prj.integration.profiles.remove(row);
            Ok(())
        })
        .map(|_| Done::Nothing),
    }
}

/// The profile in `row` as `edited` (its mapping typed), as an edit that stays open while the user types: one undo step
/// at the commit after the gesture. The row must still hold the profile of that name and connector.
pub fn open_profile(session: &mut Session, row: usize, edited: Profile) -> Result<(), String> {
    let before = session.prj.integration.clone();
    let Some(old) = before.profiles.get(row) else { return Err(tr("The profile is not there any more").to_string()) };
    if old == &edited {
        return Ok(());
    }
    if (&old.name, &old.connector) != (&edited.name, &edited.connector) {
        return Err(tr("The profile is not there any more").to_string());
    }
    let mut after = before.clone();
    after.profiles[row] = edited;
    let op = TypedOp::set_field(FieldValue::integration(before), FieldValue::integration(after));
    session.apply_ops(vec![Op::Typed(op)]).map_err(|e| e.to_string())
}

/// What a frame of the Integration pane asks of the window: the clicks that read or write files, and the error of a
/// typed column name that could not be written.
#[derive(Default)]
pub struct IntegrationOut {
    pub actions: Vec<Action>,
    pub error: Option<String>,
}

/// The Integration pane: connector, profile, the review of an import, the profiles, the linked data and the log. It
/// writes only the typing of a column name ([`open_profile`]); the clicks are given back.
pub fn integration_pane(session: &mut Session, plugins: &Plugins, st: &mut IntegrationUi, ui: &mut egui::Ui) -> IntegrationOut {
    refresh_preview(session, st);
    let mut out = IntegrationOut::default();
    ui.scope(|ui| {
        openecraft_ui::ui_kit::toolbar(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Connector"));
                let c = &CONNECTORS[st.connector.min(CONNECTORS.len() - 1)];
                let combo_w = (ui.available_width() - 90.0).clamp(160.0, 320.0);
                egui::ComboBox::from_id_salt("integration_connector").width(combo_w).selected_text(format!("{} – {}", c.system.title(), tr(c.title))).show_ui(ui, |ui| {
                    for (i, c) in CONNECTORS.iter().enumerate() {
                        ui.selectable_value(&mut st.connector, i, format!("{} – {}", c.system.title(), tr(c.title)));
                    }
                });
                ui.label(tr("Profile"));
                let profiles: Vec<String> = session.prj.integration.profiles.iter().filter(|p| p.connector == c.id).map(|p| p.name.clone()).collect();
                if !profiles.contains(&st.profile) {
                    st.profile.clear();
                }
                egui::ComboBox::from_id_salt("integration_profile").width(140.0).selected_text(if st.profile.is_empty() { tr("(standard columns)") } else { st.profile.as_str() }).show_ui(ui, |ui| {
                    ui.selectable_value(&mut st.profile, String::new(), tr("(standard columns)"));
                    for p in &profiles {
                        ui.selectable_value(&mut st.profile, p.clone(), p);
                    }
                });
            });
            let c = &CONNECTORS[st.connector.min(CONNECTORS.len() - 1)];
            ui.label(RichText::new(tr(c.help)).weak());
            ui.horizontal_wrapped(|ui| {
                if icons::text_button(ui, Icon::Download, tr("Export…")).on_hover_text(tr("Write the file for the other system; later imports detect conflicts against this export")).clicked() {
                    out.actions.push(Action::Export);
                }
                if icons::text_button(ui, Icon::Upload, tr("Import…")).on_hover_text(tr("Read a file of the other system (CSV or JSON) and review the changes")).clicked() {
                    out.actions.push(Action::Import);
                }
                ui.separator();
                if icons::text_button(ui, Icon::Download, tr("Neutral exchange file…")).on_hover_text(tr("Items, devices, placements, connections, wires and documents in one JSON file for systems without a connector")).clicked() {
                    out.actions.push(Action::ExportExchange);
                }
            });
        });
        openecraft_ui::ui_kit::segmented_tabs(
            ui,
            "integration_tabs",
            &[
                (Tab::Exchange, tr("Import changes")),
                (Tab::Profiles, tr("Profiles")),
                (Tab::Linked, tr("Linked data")),
                (Tab::Log, tr("Exchange log")),
            ],
            &mut st.tab,
        );
        ui.add_space(6.0);
        match st.tab {
            Tab::Exchange => changes(&session.prj, st, ui, &mut out.actions),
            Tab::Profiles => out.error = profiles(session, plugins, st, ui, &mut out.actions),
            Tab::Linked => linked(&session.prj, ui),
            Tab::Log => log(&session.prj, ui),
        }
    });
    out
}

/// Reads the import under review again when the project changed since its preview.
fn refresh_preview(session: &Session, st: &mut IntegrationUi) {
    let rev = session.history.rev;
    let Some(imp) = &mut st.import else { return };
    if imp.rev == rev {
        return;
    }
    imp.preview = integration::import(&session.prj, &session.analysis, &CONNECTORS[imp.connector], &imp.text, &imp.mapping);
    imp.rev = rev;
    imp.checked = match &imp.preview {
        Ok(p) => (0..p.changes.len()).filter(|&i| !p.changes[i].conflict).collect(),
        Err(_) => BTreeSet::new(),
    };
}

fn changes(prj: &Project, st: &mut IntegrationUi, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    let Some(imp) = &mut st.import else {
        ui.label(tr("Import a file of another system to see what it changes in the project."));
        return;
    };
    let c = &CONNECTORS[imp.connector];
    ui.label(RichText::new(format!("{} – {}", imp.name, tr(c.title))).strong());
    let p = match &imp.preview {
        Ok(p) => p,
        Err(e) => {
            ui.colored_label(ui.visuals().error_fg_color, tr_fmt!("Import failed: {}", e));
            if ui.button(tr("Discard")).clicked() {
                actions.push(Action::Discard);
            }
            return;
        }
    };
    ui.label(tr_fmt!("{} records, {} changes, {} conflicts, {} not found in the project", p.records, p.changes.len(), p.conflicts(), p.unmatched.len()));
    if !p.unmatched.is_empty() {
        ui.label(RichText::new(tr_fmt!("Not found: {}", p.unmatched.join(", "))).weak());
    }
    ui.horizontal(|ui| {
        if ui.add_enabled(!imp.checked.is_empty(), egui::Button::new(tr_fmt!("Take over {} changes", imp.checked.len()))).clicked() {
            actions.push(Action::Apply);
        }
        if ui.button(tr("Check all")).clicked() {
            imp.checked = (0..p.changes.len()).collect();
        }
        if ui.button(tr("Check none")).clicked() {
            imp.checked.clear();
        }
        if ui.button(tr("Discard")).clicked() {
            actions.push(Action::Discard);
        }
    });
    if p.conflicts() > 0 {
        ui.colored_label(ui.visuals().warn_fg_color, tr("⚠ Conflicts: changed in the project and in the other system since the last export; checked conflicts are overwritten"));
    }
    let cols = [
        Column::new("select", "").fixed(28.0),
        Column::new("object", tr("Object")),
        Column::new("field", tr("Field")),
        Column::new("old", tr("In the project")),
        Column::new("new", tr("Imported")),
        Column::new("conflict", "").fixed(84.0),
    ];
    let mut table = Table::new(ui, "integration_changes", &cols);
    let objs: Vec<String> = p.changes.iter().map(|ch| {
        let key = if ch.key.is_empty() { prj.info.name.clone() } else { ch.key.replace('|', " – ") };
        format!("{} {}", ch.target.title(), key)
    }).collect();
    if table.fit_all_requested() {
        table.fit_all_content(ui, |col| -> Vec<&str> {
            match col {
                1 => objs.iter().take(500).map(String::as_str).collect(),
                2 => p.changes.iter().take(500).map(|ch| ch.field.title()).collect(),
                3 => p.changes.iter().take(500).map(|ch| ch.old.as_str()).collect(),
                4 => p.changes.iter().take(500).map(|ch| ch.new.as_str()).collect(),
                _ => Vec::new(),
            }
        });
    } else if let Some(col) = table.auto_size_column() {
        match col {
            1 => table.fit_content(ui, col, objs.iter().map(String::as_str)),
            2 => table.fit_content(ui, col, p.changes.iter().map(|ch| ch.field.title())),
            3 => table.fit_content(ui, col, p.changes.iter().map(|ch| ch.old.as_str())),
            4 => table.fit_content(ui, col, p.changes.iter().map(|ch| ch.new.as_str())),
            _ => {}
        }
    }
    let mut order: Vec<usize> = (0..p.changes.len()).collect();
    if let Some(sort) = table.sort() {
        order.sort_by(|&a, &b| {
            let cell = |i: usize| match sort.column {
                1 => objs[i].as_str(),
                2 => p.changes[i].field.title(),
                3 => p.changes[i].old.as_str(),
                4 => p.changes[i].new.as_str(),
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
            let ch = &p.changes[i];
            [(1, objs[i].as_str()), (2, ch.field.title()), (3, ch.old.as_str()), (4, ch.new.as_str())].into_iter().fold(base_height, |h, (c, txt)| {
                let Some(&w) = widths.get(c) else { return h };
                h.max(wrapped_cell_height(ui, txt, &font, w))
            })
        }).collect()
    }, |_, _| {}, |row_ui, mut row| {
        let i = order[row.index()];
        let ch = &p.changes[i];
        let menu = row_menu::begin(row_ui, ("change", row_menu::content(ch)));
        let cell_label = |ui: &mut egui::Ui, rt: RichText, tip: &str| {
            let label = if wrap { egui::Label::new(rt).wrap() } else { egui::Label::new(rt).truncate() };
            ui.add(label).on_hover_text(tip);
        };
        row.col(|ui| {
            let mut on = imp.checked.contains(&i);
            if ui.checkbox(&mut on, "").offered_switch(tr("Select"), &mut on).changed() {
                if on {
                    imp.checked.insert(i);
                } else {
                    imp.checked.remove(&i);
                }
            }
        });
        row.col(|ui| cell_label(ui, RichText::new(&objs[i]), &objs[i]));
        row.col(|ui| cell_label(ui, RichText::new(ch.field.title()), ch.field.title()));
        row.col(|ui| cell_label(ui, RichText::new(&ch.old), &ch.old));
        row.col(|ui| cell_label(ui, RichText::new(&ch.new).color(crate::style::changed()), &ch.new));
        row.col(|ui| {
            if ch.conflict {
                ui.colored_label(ui.visuals().warn_fg_color, tr("⚠ conflict"));
            }
        });
        menu.end_at(row_ui, &[row.response().rect]);
    });
}

/// The profiles tab; gives the error of a typed column name that could not be written.
fn profiles(session: &mut Session, plugins: &Plugins, st: &mut IntegrationUi, ui: &mut egui::Ui, actions: &mut Vec<Action>) -> Option<String> {
    openecraft_ui::ui_kit::card(ui, |ui| {
        ui.label(RichText::new(tr("A profile maps the neutral fields to the column names of a particular system (e.g. MATNR for the ERP number in SAP). Without a mapping, common names in English and German are recognized.")).weak());
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::TextEdit::singleline(&mut st.new_profile).hint_text(tr("Profile name")).desired_width(160.0));
            let name = st.new_profile.trim();
            let can_add = plugins.command("set_integration_profile").is_some();
            let ok = can_add && !name.is_empty() && session.prj.integration.profile(name).is_none();
            let mut add = ui.add_enabled(ok, egui::Button::new(tr("Add profile for this connector")));
            if !can_add {
                add = add.on_disabled_hover_text(tr("The plugin of integration is switched off"));
            }
            if add.clicked() {
                actions.push(Action::AddProfile);
            }
        });
    });
    ui.add_space(6.0);
    // Typing a column name edits the copy `edited`, committed once when the typing ends (see `open_profile`).
    let mut changed: Option<(usize, Profile)> = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        for (pi, p) in session.prj.integration.profiles.iter().enumerate() {
            let menu = row_menu::begin(ui, ("profile", row_menu::content(p)));
            let title = integration::connector(&p.connector).map(|c| tr(c.title)).unwrap_or_default();
            let shown = egui::CollapsingHeader::new(RichText::new(format!("{} – {}", p.name, title)).strong()).id_salt(("integration_profile", pi)).show(ui, |ui| {
                let accepts: Vec<Field> = integration::connector(&p.connector).map(|c| c.accepts.to_vec()).unwrap_or_default();
                let mut edited = p.clone();
                egui::Grid::new(("integration_mapping", pi)).num_columns(2).show(ui, |ui| {
                    for f in Field::ALL {
                        let mut col = edited.mapping.get(f.code()).cloned().unwrap_or_default();
                        let label = if accepts.contains(&f) { RichText::new(f.title()).strong() } else { RichText::new(f.title()) };
                        ui.label(label).on_hover_text(f.code());
                        if ui.add(egui::TextEdit::singleline(&mut col).hint_text(f.code()).desired_width(180.0)).changed() {
                            if col.trim().is_empty() {
                                edited.mapping.remove(f.code());
                            } else {
                                edited.mapping.insert(f.code().to_string(), col);
                            }
                        }
                        ui.end_row();
                    }
                });
                if edited != *p {
                    changed = Some((pi, edited));
                }
                if ui.button(tr("Remove profile")).offered(tr("Remove profile")).clicked() {
                    actions.push(Action::RemoveProfile(pi, p.name.clone()));
                }
            });
            // The entry of the button in the body, which is not drawn while the profile is closed.
            if shown.body_returned.is_none() && shown.header_response.chosen(tr("Remove profile")) {
                actions.push(Action::RemoveProfile(pi, p.name.clone()));
            }
            menu.end(ui);
        }
    });
    let (i, p) = changed?;
    open_profile(session, i, p).err()
}

fn linked(prj: &Project, ui: &mut egui::Ui) {
    let i = &prj.integration;
    if i.items.is_empty() && i.page_links.is_empty() && i.documents.is_empty() && i.project.is_default() {
        ui.label(tr("No data of other systems imported yet."));
        return;
    }
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        if !i.items.is_empty() {
            ui.label(RichText::new(tr("Parts")).strong());
            let fields = [Field::PartNumber, Field::ErpNumber, Field::ItemId, Field::Revision, Field::Lifecycle, Field::Stock, Field::LeadTime, Field::OrderStatus, Field::Ordered, Field::Delivery];
            let cols: Vec<Column> = fields.iter().map(|f| Column::new(f.code(), f.title())).collect();
            let num = |v: Option<f32>| v.map(integration::fmt_number).unwrap_or_default();
            let rows: Vec<([String; 10], bool)> = i.items.iter().map(|(part, l)| {
                let blocked = integration::blocked_state(&l.lifecycle);
                let lc = if blocked { format!("⚠ {}", l.lifecycle) } else { l.lifecycle.clone() };
                ([part.clone(), l.erp_number.clone(), l.item_id.clone(), l.revision.clone(), lc, num(l.stock), l.lead_time.map(|d| d.to_string()).unwrap_or_default(), l.order_status.clone(), num(l.ordered), l.delivery.clone()], blocked)
            }).collect();
            let mut table = Table::new(ui, "integration_items", &cols).max_height(280.0);
            if table.fit_all_requested() {
                table.fit_all_content(ui, |col| -> Vec<&str> {
                    rows.iter().take(500).map(|(r, _)| r[col].as_str()).collect()
                });
            } else if let Some(col) = table.auto_size_column() {
                table.fit_content(ui, col, rows.iter().map(|(r, _)| r[col].as_str()));
            }
            let mut order: Vec<usize> = (0..rows.len()).collect();
            if let Some(sort) = table.sort() {
                order.sort_by(|&a, &b| sort.compare(&rows[a].0[sort.column], &rows[b].0[sort.column]));
            }
            let wrap = table.wrap();
            table.hold_order(ui, &mut order);
            table.show_wrapped(ui, order.len(), |ui, widths, base_height| {
                let font = egui::TextStyle::Body.resolve(ui.style());
                order.iter().map(|&idx| {
                    rows[idx].0.iter().enumerate().fold(base_height, |h, (c, txt)| {
                        let Some(&w) = widths.get(c) else { return h };
                        h.max(wrapped_cell_height(ui, txt, &font, w))
                    })
                }).collect()
            }, |_, _| {}, |_, mut row| {
                let (ref cells, blocked) = rows[order[row.index()]];
                for (c, txt) in cells.iter().enumerate() {
                    row.col(|ui| {
                        let rt = if c == 4 && blocked { RichText::new(txt).color(ui.visuals().warn_fg_color) } else { RichText::new(txt) };
                        let label = if wrap { egui::Label::new(rt).wrap() } else { egui::Label::new(rt).truncate() };
                        ui.add(label).on_hover_text(txt);
                    });
                }
            });
            ui.add_space(8.0);
        }
        if !i.page_links.is_empty() || !i.documents.is_empty() || !i.project.is_default() {
            ui.label(RichText::new(tr("Documents")).strong());
            let project = (prj.info.name.clone(), &i.project);
            // Pages in project order, then the links of older files that belong to no page.
            let pages = prj.pages.iter().zip(i.links_of_pages(&prj.pages)).filter_map(|(p, d)| d.map(|d| (openecraft_core::structure::page_full_name(p), d)));
            let unplaced = i.unplaced_links(&prj.pages).into_iter().map(|(k, v, why)| {
                let name = match why {
                    integration::Unplaced::NoPage => tr_fmt!("{} (no page)", k),
                    integration::Unplaced::SeveralPages => tr_fmt!("{} (several pages)", k),
                    integration::Unplaced::Replaced => tr_fmt!("{} (older link)", k),
                };
                (name, v)
            });
            let docs: Vec<[String; 4]> = std::iter::once(project)
                .chain(pages)
                .chain(unplaced)
                .filter(|(_, d)| !d.is_default())
                .map(|(name, d)| [name, d.number.clone(), d.revision.clone(), d.state.clone()])
                .collect();
            let cols = [
                Column::new("doc", Field::Document.title()),
                Column::new("num", Field::DocumentNumber.title()),
                Column::new("rev", Field::Revision.title()),
                Column::new("state", Field::State.title()),
            ];
            let mut table = Table::new(ui, "integration_docs", &cols).max_height(260.0);
            if table.fit_all_requested() {
                table.fit_all_content(ui, |col| -> Vec<&str> {
                    docs.iter().take(500).map(|d| d[col].as_str()).collect()
                });
            } else if let Some(col) = table.auto_size_column() {
                table.fit_content(ui, col, docs.iter().map(|d| d[col].as_str()));
            }
            let mut order: Vec<usize> = (0..docs.len()).collect();
            if let Some(sort) = table.sort() {
                order.sort_by(|&a, &b| sort.compare(&docs[a][sort.column], &docs[b][sort.column]));
            }
            let wrap = table.wrap();
            table.hold_order(ui, &mut order);
            table.show_wrapped(ui, order.len(), |ui, widths, base_height| {
                let font = egui::TextStyle::Body.resolve(ui.style());
                order.iter().map(|&idx| {
                    docs[idx].iter().enumerate().fold(base_height, |h, (c, txt)| {
                        let Some(&w) = widths.get(c) else { return h };
                        h.max(wrapped_cell_height(ui, txt, &font, w))
                    })
                }).collect()
            }, |_, _| {}, |_, mut row| {
                let cells = &docs[order[row.index()]];
                for txt in cells {
                    row.col(|ui| {
                        let label = if wrap { egui::Label::new(txt).wrap() } else { egui::Label::new(txt).truncate() };
                        ui.add(label).on_hover_text(txt);
                    });
                }
            });
        }
    });
}

fn log(prj: &Project, ui: &mut egui::Ui) {
    let log = &prj.integration.log;
    if log.is_empty() {
        ui.label(tr("Nothing exchanged yet."));
        return;
    }
    let cols = [
        Column::new("date", tr("Date")),
        Column::new("connector", tr("Connector")),
        Column::new("direction", tr("Direction")),
        Column::new("count", tr("Count")),
        Column::new("conflicts", tr("Conflicts")),
    ];
    let rows: Vec<[String; 5]> = log.iter().rev().map(|e| [
        e.date.clone(),
        integration::connector(&e.connector).map(|c| c.system.title()).unwrap_or(e.connector.as_str()).to_string(),
        match e.direction { Direction::Export => tr("Export"), Direction::Import => tr("Import") }.to_string(),
        e.count.to_string(),
        if e.conflicts > 0 { e.conflicts.to_string() } else { String::new() },
    ]).collect();
    let mut table = Table::new(ui, "integration_log", &cols);
    if table.fit_all_requested() {
        table.fit_all_content(ui, |col| -> Vec<&str> {
            rows.iter().take(500).map(|r| r[col].as_str()).collect()
        });
    } else if let Some(col) = table.auto_size_column() {
        table.fit_content(ui, col, rows.iter().map(|r| r[col].as_str()));
    }
    let mut order: Vec<usize> = (0..rows.len()).collect();
    if let Some(sort) = table.sort() {
        order.sort_by(|&a, &b| sort.compare(&rows[a][sort.column], &rows[b][sort.column]));
    }
    let wrap = table.wrap();
    table.hold_order(ui, &mut order);
    table.show_wrapped(ui, order.len(), |ui, widths, base_height| {
        let font = egui::TextStyle::Body.resolve(ui.style());
        order.iter().map(|&idx| {
            rows[idx].iter().enumerate().fold(base_height, |h, (c, txt)| {
                let Some(&w) = widths.get(c) else { return h };
                h.max(wrapped_cell_height(ui, txt, &font, w))
            })
        }).collect()
    }, |_, _| {}, |_, mut row| {
        let cells = &rows[order[row.index()]];
        for txt in cells {
            row.col(|ui| {
                let label = if wrap { egui::Label::new(txt).wrap() } else { egui::Label::new(txt).truncate() };
                ui.add(label).on_hover_text(txt);
            });
        }
    });
}
